//! A compiled expression is a list of steps in the order they are evaluated. A step reads its
//! operands where they are (a constant, a slot, or a register an earlier step wrote) and writes
//! one register, so nothing is copied to be compared or calculated with and nothing recurses.

use crate::builtin::Builtin;
use crate::error::{Error, Expected, Span};
use crate::function::Function;
#[cfg(feature = "regex")]
use crate::pattern;
use crate::token::Binary;
use crate::tree::Unary;
use crate::value::{nests, Type, Value};
use crate::MAX_NESTING;
use std::borrow::Cow;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Operand {
    Constant(u32),
    Slot(u32),
    Register(u32),
}

/// The operands of a step that takes any number: a stretch of [`Program::operands`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Many {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Work {
    Unary(Unary, Operand),
    Binary(Binary, Operand, Operand),
    Call(Builtin, Operand),
    /// A call whose argument is written as a list, which is then never built.
    CallMany(Builtin, Many),
    /// The same for a regular expression that was compiled with the expression: which, and the
    /// arguments, two to match and three to replace.
    #[cfg(feature = "regex")]
    Pattern(u32, Many),
    /// A call of the caller's function at this place in [`Extra::functions`].
    Custom(u32, Operand),
    /// A call of a function that the evaluation's caller may have, by its name in [`Extra::late`].
    Late(u32, Operand),
    /// The value that the evaluation's caller has for a name in [`Extra::late`].
    Read(u32),
    Tuple(Many),
    /// The pieces of a string with slots in it.
    Join(Many),
    /// A list, and an index into it, into the member that is there, and so on.
    Index(Many),
    Load(u32),
    Copy(Operand),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Step {
    /// Work, and the register its result goes to.
    Work(Work, u32),
    /// `=`, or `+=` and its like, to a variable.
    Assign(Option<Binary>, u32, Operand),
    /// The same where the name is the value of an operand.
    AssignNamed(Option<Binary>, Operand, Operand),
    /// Go on at step `skip` unless the test is true.
    Unless { test: Operand, skip: u32 },
    /// If the test is `when`, that is the result, and it goes on at step `skip`.
    Decide { when: bool, test: Operand, to: u32, skip: u32 },
    /// Go on at this step. They only ever go forward.
    Jump(u32),
    /// End with this one of [`Extra::failures`].
    Fail(u32),
}

#[derive(Clone, Debug)]
pub(crate) enum End {
    /// The last step's result.
    Last(Work),
    Value(Operand),
}

/// A variable that the expression assigns to, and the slot it starts from.
#[derive(Clone, Debug)]
pub(crate) struct Variable {
    pub name: Box<str>,
    pub slot: Option<u32>,
    /// Whether anything before here can have given it a value, for the compiler.
    pub given: bool,
}

/// A name that only an evaluation can know.
#[derive(Clone, Debug)]
pub(crate) struct Late {
    pub name: Box<str>,
}

/// What few expressions have.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extra {
    /// The caller's functions, one for each call.
    pub functions: Vec<Function>,
    /// The names that are looked up at each evaluation, one for each time that they are.
    pub late: Vec<Late>,
    /// The errors of parts that always fail.
    pub failures: Vec<Error>,
    /// Where each step is in the text and then the end, if errors are to say it.
    pub spans: Vec<Span>,
    /// The regular expressions that are part of the expression.
    #[cfg(feature = "regex")]
    pub patterns: Vec<regex::Regex>,
}

impl Extra {
    pub(crate) fn is_empty(&self) -> bool {
        #[cfg(feature = "regex")]
        if !self.patterns.is_empty() {
            return false;
        }
        self.functions.is_empty() && self.late.is_empty() && self.failures.is_empty() && self.spans.is_empty()
    }
}

/// What an evaluation needs besides the steps and their operands.
#[derive(Clone, Debug)]
pub(crate) struct Setup {
    /// The most bytes of strings and lists that it may build in all.
    pub max_built: usize,
    /// The most of them that there may be at one time, beside what the values given take.
    pub max_held: usize,
    /// The most lists inside each other.
    pub max_nesting: usize,
    /// Whether an assignment can change a variable's type.
    pub untyped: bool,
    /// Whether the expression has enough lists, or gets values from others that may have them, to put more
    /// than `max_nesting` inside each other.
    pub deep: bool,
    pub extra: Option<Box<Extra>>,
}

/// The slots that are read, in the order they are read.
#[derive(Clone, Debug)]
pub(crate) enum Slots {
    Few([u32; Slots::FEW], u8),
    Many(Vec<u32>),
}

impl Default for Slots {
    fn default() -> Self {
        Slots::Few([0; Slots::FEW], 0)
    }
}

impl Slots {
    const FEW: usize = 6;

    pub(crate) fn push(&mut self, slot: u32) {
        match self {
            Slots::Few(few, n) if (*n as usize) < Self::FEW => {
                few[*n as usize] = slot;
                *n += 1;
            }
            Slots::Few(few, _) => {
                let mut many = few.to_vec();
                many.push(slot);
                *self = Slots::Many(many);
            }
            Slots::Many(many) => many.push(slot),
        }
    }

    pub(crate) fn as_slice(&self) -> &[u32] {
        match self {
            Slots::Few(few, n) => &few[..*n as usize],
            Slots::Many(many) => many,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Program {
    pub steps: Box<[Step]>,
    pub end: End,
    pub constants: Box<[Value<'static>]>,
    pub operands: Box<[Operand]>,
    pub variables: Box<[Variable]>,
    pub slots: Slots,
    /// How many slots an evaluation must give.
    pub needs: usize,
    pub registers: usize,
    pub setup: Setup,
}

/// Programs that need no more registers than this keep them on the stack.
const FEW: usize = 4;
const SOME: usize = 16;

/// What an evaluation asks its caller for.
pub(crate) trait Host<'a> {
    /// Whether it keeps what is assigned. If not, that is gone when the evaluation ends.
    const KEEPS: bool;
    /// The value of a variable.
    fn get(&mut self, name: &str) -> Result<Option<Value<'a>>, Error>;
    /// The type of a variable, and the bytes that its value takes. Only of one that keeps.
    fn look(&mut self, name: &str) -> Result<Option<(Type, usize)>, Error>;
    /// Give a variable a value. Only of one that keeps.
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error>;
    /// Call a function, if there is one of this name.
    fn call(&mut self, name: &str, argument: &Value<'_>) -> Option<Result<Value<'a>, Error>>;
}

/// The host of an evaluation that has all of its values in slots.
pub(crate) struct Nobody;

impl<'a> Host<'a> for Nobody {
    const KEEPS: bool = false;
    fn get(&mut self, _: &str) -> Result<Option<Value<'a>>, Error> {
        Ok(None)
    }
    fn look(&mut self, _: &str) -> Result<Option<(Type, usize)>, Error> {
        Ok(None)
    }
    fn set(&mut self, _: &str, _: Value<'static>) -> Result<(), Error> {
        Ok(())
    }
    fn call(&mut self, _: &str, _: &Value<'_>) -> Option<Result<Value<'a>, Error>> {
        None
    }
}

impl Program {
    #[inline]
    pub(crate) fn run<'a>(&'a self, slots: &'a [Value<'a>], host: impl Host<'a>) -> Result<Value<'a>, Error> {
        if slots.len() < self.needs {
            return Err(self.missing(slots.len()));
        }
        const { assert!(FEW < SOME) };
        match self.registers {
            0 => self.run_with(slots, host, &mut []),
            1..=FEW => self.run_with(slots, host, &mut [const { Value::Empty }; FEW]),
            5..=SOME => self.run_with(slots, host, &mut [const { Value::Empty }; SOME]),
            n => self.run_with(slots, host, &mut vec![Value::Empty; n]),
        }
    }

    #[cold]
    fn missing(&self, given: usize) -> Error {
        let missing = self.slots.as_slice().iter().find(|slot| **slot as usize >= given);
        Error::MissingSlot(missing.map_or(given, |slot| *slot as usize))
    }

    fn run_with<'a>(&'a self, slots: &'a [Value<'a>], host: impl Host<'a>, registers: &mut [Value<'a>]) -> Result<Value<'a>, Error> {
        let start = |v: &Variable| v.slot.map(|slot| slots[slot as usize].borrowed());
        // Most expressions have none, and an iterator over nothing still takes time.
        let variables = if self.variables.is_empty() { Vec::new() } else { self.variables.iter().map(start).collect() };
        let mut frame = Frame {
            constants: &self.constants,
            slots,
            operands: &self.operands,
            registers,
            variables,
            names: &self.variables,
            others: Vec::new(),
            built: 0,
            room: self.setup.room(),
            given: 0,
            kept: 0,
            reads: self.slots.as_slice(),
            setup: &self.setup,
            host,
        };
        let mut steps = self.steps.iter();
        if let Err(error) = self.steps(&mut frame, &mut steps) {
            return Err(self.locate(self.steps.len() - steps.len() - 1, error));
        }
        let last = match &self.end {
            End::Last(work) => frame.work(*work),
            End::Value(operand) => frame.take(*operand),
        };
        if last.is_err() && self.setup.extra.is_some() {
            return last.map_err(|error| self.locate(self.steps.len(), error));
        }
        last
    }

    /// Run the steps. When one fails, `left` says where that was. To find its place here would copy the
    /// result of every step once more, which is measurable.
    #[inline(always)]
    fn steps<'a, H: Host<'a>>(&'a self, frame: &mut Frame<'_, 'a, H>, left: &mut std::slice::Iter<'a, Step>) -> Result<(), Error> {
        while let Some(step) = left.next() {
            match *step {
                Step::Work(work, to) => {
                    let value = frame.work(work)?;
                    frame.registers[to as usize] = value;
                }
                Step::Assign(operator, variable, value) => frame.assign(operator, variable as usize, value)?,
                Step::AssignNamed(operator, name, value) => frame.assign_named(operator, name, value)?,
                Step::Unless { test, skip } => {
                    if !frame.get(test).as_bool()? {
                        *left = self.steps[skip as usize..].iter();
                    }
                }
                Step::Decide { when, test, to, skip } => {
                    if frame.get(test).as_bool()? == when {
                        frame.registers[to as usize] = Value::Boolean(when);
                        *left = self.steps[skip as usize..].iter();
                    }
                }
                Step::Jump(skip) => *left = self.steps[skip as usize..].iter(),
                Step::Fail(failure) => return Err(self.setup.extra().failures[failure as usize].clone()),
            }
        }
        Ok(())
    }

    /// An error of the step at this place, with its place if it is to have one.
    #[cold]
    fn locate(&self, at: usize, error: Error) -> Error {
        match self.setup.extra.as_ref().and_then(|extra| extra.spans.get(at)) {
            Some(span) => span.locate(error),
            None => error,
        }
    }
}

impl Setup {
    fn extra(&self) -> &Extra {
        self.extra.as_deref().expect("an expression with calls or failures has them")
    }

    /// How much can be built before the limits have to be looked at.
    fn room(&self) -> usize {
        self.max_built.min(self.max_held)
    }

    fn too_deep(&self) -> Error {
        match self.max_nesting {
            MAX_NESTING => Error::TooDeep,
            most => Error::TooNested(most),
        }
    }
}

/// Evaluate one step whose operands are all in `registers`, for the compiler.
pub(crate) fn fold(work: Work, operands: &[Operand], registers: &mut [Value<'static>], setup: &Setup) -> Result<Value<'static>, Error> {
    let mut frame = Frame {
        constants: &[],
        slots: &[],
        operands,
        registers,
        variables: Vec::new(),
        names: &[],
        others: Vec::new(),
        built: 0,
        room: setup.room(),
        given: 0,
        kept: 0,
        reads: &[],
        setup,
        host: Nobody,
    };
    frame.work(work).map(Value::into_owned)
}

struct Frame<'r, 'a, H> {
    constants: &'a [Value<'a>],
    slots: &'a [Value<'a>],
    operands: &'r [Operand],
    registers: &'r mut [Value<'a>],
    variables: Vec<Option<Value<'a>>>,
    names: &'r [Variable],
    /// Variables whose names are not in the expression: `("a" + "b") = 1`.
    others: Vec<(String, Value<'a>)>,
    /// The bytes of strings and lists that were built.
    built: usize,
    /// How many may be before the limits have to be looked at.
    room: usize,
    /// The bytes of the values that the host gave.
    given: usize,
    /// The bytes of the values that the host keeps from this evaluation.
    kept: usize,
    /// The slots that the expression reads.
    reads: &'r [u32],
    setup: &'r Setup,
    host: H,
}

impl<'a, H: Host<'a>> Frame<'_, 'a, H> {
    #[inline]
    fn get(&self, operand: Operand) -> &Value<'a> {
        match operand {
            Operand::Constant(i) => &self.constants[i as usize],
            Operand::Slot(i) => &self.slots[i as usize],
            Operand::Register(i) => &self.registers[i as usize],
        }
    }

    /// The value itself: out of its register, or borrowed from where it is.
    #[inline]
    fn take(&mut self, operand: Operand) -> Result<Value<'a>, Error> {
        let kept: &'a Value<'a> = match operand {
            Operand::Constant(i) => &self.constants[i as usize],
            Operand::Slot(i) => &self.slots[i as usize],
            Operand::Register(i) => return Ok(std::mem::replace(&mut self.registers[i as usize], Value::Empty)),
        };
        if let Value::Tuple(_) = kept {
            self.charge(kept.clone_size())?;
        }
        Ok(kept.borrowed())
    }

    fn many(&self, many: Many) -> &[Operand] {
        &self.operands[many.start as usize..][..many.len as usize]
    }

    /// Count memory about to be taken for strings and lists.
    fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.built = self.built.saturating_add(bytes);
        match self.built > self.room {
            true => self.make_room(bytes),
            false => Ok(()),
        }
    }

    /// Look at the limits, with this much memory about to be taken. What was built may be gone by now, so
    /// what is still held is counted.
    #[cold]
    fn make_room(&mut self, bytes: usize) -> Result<(), Error> {
        let Setup { max_built, max_held, .. } = *self.setup;
        if self.built > max_built {
            return Err(Error::TooLarge(max_built));
        }
        let kept = self.variables.iter().flatten().chain(self.others.iter().map(|(_, value)| value));
        let held = self.registers.iter().chain(kept).fold(self.kept, |n, value| n.saturating_add(value.clone_size()));
        // An expression that uses each value once for each time it is written holds no more than that.
        let given = self.reads.iter().fold(self.given, |n, slot| n.saturating_add(self.slots[*slot as usize].size()));
        match max_held.saturating_add(given).checked_sub(held.saturating_add(bytes)) {
            Some(left) => {
                self.room = max_built.min(self.built.saturating_add(left));
                Ok(())
            }
            None => Err(Error::TooLarge(max_held)),
        }
    }

    /// Whether a value of someone else's fits into the limits.
    fn admit(&mut self, value: Value<'a>) -> Result<Value<'a>, Error> {
        match &value {
            Value::Tuple(values) if nests(values, self.setup.max_nesting) => Err(self.setup.too_deep()),
            _ => Ok(value),
        }
    }

    #[inline]
    fn work(&mut self, work: Work) -> Result<Value<'a>, Error> {
        match work {
            Work::Binary(operator, left, right) => match (operator, self.get(left), self.get(right)) {
                (Binary::Add, Value::String(_), Value::String(_)) => self.concat(left, right),
                (_, l, r) => binary(operator, l, r),
            },
            Work::Unary(operator, operand) => unary(operator, self.get(operand)),
            Work::Call(function, operand) => self.call(function, operand),
            Work::CallMany(function, many) => self.call_many(function, many),
            #[cfg(feature = "regex")]
            Work::Pattern(pattern, many) => {
                let setup = self.setup;
                self.regex(Some(&setup.extra().patterns[pattern as usize]), many)
            }
            Work::Custom(function, argument) => self.custom(function, argument),
            Work::Late(function, argument) => self.late(function, argument),
            Work::Read(name) => self.read(name),
            Work::Tuple(many) => self.tuple(many),
            Work::Join(many) => self.join(many),
            Work::Index(many) => self.index(many),
            Work::Load(variable) => self.load(variable as usize),
            Work::Copy(operand) => self.take(operand),
        }
    }

    #[inline(never)]
    fn custom(&mut self, function: u32, argument: Operand) -> Result<Value<'a>, Error> {
        let value = self.setup.extra().functions[function as usize].call(self.get(argument))?;
        self.given = self.given.saturating_add(value.size());
        self.charge(value.clone_size())?;
        self.admit(value)
    }

    #[inline(never)]
    fn late(&mut self, function: u32, argument: Operand) -> Result<Value<'a>, Error> {
        let name = &self.setup.extra().late[function as usize].name;
        let argument = match argument {
            Operand::Constant(i) => &self.constants[i as usize],
            Operand::Slot(i) => &self.slots[i as usize],
            Operand::Register(i) => &self.registers[i as usize],
        };
        let value = self.host.call(name, argument).unwrap_or_else(|| Err(Error::UnknownFunction(name.clone())))?;
        self.given = self.given.saturating_add(value.size());
        self.charge(value.clone_size())?;
        self.admit(value)
    }

    fn read(&mut self, name: u32) -> Result<Value<'a>, Error> {
        let name = &self.setup.extra().late[name as usize].name;
        let value = self.host_value(name)?;
        value.ok_or_else(|| Error::UnknownVariable(name.clone()))
    }

    /// The value that the host has for a name.
    fn host_value(&mut self, name: &str) -> Result<Option<Value<'a>>, Error> {
        let value = self.host.get(name)?;
        if let Some(value @ (Value::String(_) | Value::Tuple(_))) = &value {
            self.given = self.given.saturating_add(value.size());
            // It gives what it may change as a copy.
            if H::KEEPS {
                self.charge(value.clone_size())?;
            }
        }
        Ok(value)
    }

    fn index(&mut self, many: Many) -> Result<Value<'a>, Error> {
        let (list, indexes) = (self.many(many)[0], 1..many.len as usize);
        let place = |this: &Self, i: usize| {
            let index = this.get(this.many(many)[i]).as_int()?;
            usize::try_from(index).map_err(|_| Error::OutOfBounds)
        };
        let kept: &'a Value<'a> = match list {
            Operand::Constant(i) => &self.constants[i as usize],
            Operand::Slot(i) => &self.slots[i as usize],
            Operand::Register(i) => {
                // A list that this evaluation made: the member leaves it.
                let mut value = std::mem::replace(&mut self.registers[i as usize], Value::Empty);
                for i in indexes {
                    let Value::Tuple(mut list) = value else { return Err(Error::expected(Expected::Tuple, &value)) };
                    let at = place(self, i)?;
                    if at >= list.len() {
                        return Err(Error::OutOfBounds);
                    }
                    value = list.swap_remove(at);
                }
                return Ok(value);
            }
        };
        let mut member = kept;
        for i in indexes {
            member = member.as_tuple()?.get(place(self, i)?).ok_or(Error::OutOfBounds)?;
        }
        self.charge(member.clone_size())?;
        Ok(member.borrowed())
    }

    fn concat(&mut self, left: Operand, right: Operand) -> Result<Value<'a>, Error> {
        let added = self.get(right).as_str()?.len();
        let mut text = match self.take(left)? {
            // Text that this evaluation made grows in place.
            Value::String(Cow::Owned(text)) => {
                self.charge(added)?;
                text
            }
            left => {
                let left = left.as_str()?;
                self.charge(left.len().saturating_add(added))?;
                let mut text = String::with_capacity(left.len() + added);
                text.push_str(left);
                text
            }
        };
        text.push_str(self.get(right).as_str()?);
        Ok(Value::String(Cow::Owned(text)))
    }

    fn tuple(&mut self, many: Many) -> Result<Value<'a>, Error> {
        self.charge(many.len as usize * std::mem::size_of::<Value>())?;
        let mut values = Vec::with_capacity(many.len as usize);
        for i in 0..many.len {
            values.push(self.take(self.operands[(many.start + i) as usize])?);
        }
        if (self.setup.deep || H::KEEPS) && nests(&values, self.setup.max_nesting) {
            return Err(self.setup.too_deep());
        }
        Ok(Value::Tuple(values))
    }

    fn join(&mut self, many: Many) -> Result<Value<'a>, Error> {
        if many.len == 1 {
            let text = self.take(self.operands[many.start as usize])?.into_text();
            return Ok(Value::String(text));
        }
        let size = self.many(many).iter().fold(0usize, |n, o| match self.get(*o) {
            Value::String(s) => n.saturating_add(s.len()),
            other => n.saturating_add(other.clone_size()),
        });
        self.charge(size)?;
        let mut text = String::with_capacity(size);
        for operand in self.many(many) {
            match self.get(*operand) {
                Value::String(s) => text.push_str(s),
                other => {
                    use std::fmt::Write;
                    let _ = write!(text, "{other}");
                }
            }
        }
        Ok(Value::String(Cow::Owned(text)))
    }

    /// Whether a variable is the host's: one that it keeps, and that has no slot.
    fn is_kept(&self, variable: usize) -> bool {
        H::KEEPS && self.names[variable].slot.is_none()
    }

    /// Get the value that a variable starts from, if it has none yet.
    fn start(&mut self, variable: usize) -> Result<(), Error> {
        if self.variables[variable].is_none() {
            let names = self.names;
            self.variables[variable] = self.host_value(&names[variable].name)?;
        }
        Ok(())
    }

    fn load(&mut self, variable: usize) -> Result<Value<'a>, Error> {
        let name = &self.names[variable].name;
        if self.is_kept(variable) {
            return self.host_value(name)?.ok_or_else(|| Error::UnknownVariable(name.clone()));
        }
        self.start(variable)?;
        match &self.variables[variable] {
            Some(value) => {
                let (value, size) = (value.clone(), value.clone_size());
                self.charge(size)?;
                Ok(value)
            }
            None => Err(Error::UnknownVariable(name.clone())),
        }
    }

    fn assign(&mut self, operator: Option<Binary>, variable: usize, value: Operand) -> Result<(), Error> {
        let name = &self.names[variable].name;
        if self.is_kept(variable) {
            return self.keep(operator, name, value);
        }
        self.start(variable)?;
        let value = match operator {
            None => self.take(value)?,
            Some(operator) => {
                let Some(old) = self.variables[variable].take() else {
                    return Err(Error::UnknownVariable(name.clone()));
                };
                let new = self.update(operator, &old, value)?;
                self.variables[variable] = Some(old);
                new
            }
        };
        store(&mut self.variables[variable], value, self.setup.untyped)
    }

    fn assign_named(&mut self, operator: Option<Binary>, name: Operand, value: Operand) -> Result<(), Error> {
        let name = self.get(name).as_str()?;
        if let Some(variable) = self.names.iter().position(|v| *v.name == *name) {
            return self.assign(operator, variable, value);
        }
        let name = name.to_string();
        if H::KEEPS {
            return self.keep(operator, &name, value);
        }
        let known = self.others.iter().position(|(other, _)| *other == name);
        let mut old = match known {
            Some(at) => Some(std::mem::replace(&mut self.others[at].1, Value::Empty)),
            None => self.host_value(&name)?,
        };
        let value = match (operator, &old) {
            (None, _) => self.take(value)?,
            (Some(operator), Some(old)) => self.update(operator, old, value)?,
            (Some(_), None) => return Err(Error::UnknownVariable(name.into())),
        };
        store(&mut old, value, self.setup.untyped)?;
        let value = old.unwrap_or(Value::Empty);
        match known {
            Some(at) => self.others[at].1 = value,
            None => self.others.push((name, value)),
        }
        Ok(())
    }

    /// Assign to a variable that the host keeps.
    fn keep(&mut self, operator: Option<Binary>, name: &str, value: Operand) -> Result<(), Error> {
        let value = match operator {
            None => self.take(value)?,
            Some(operator) => match self.host_value(name)? {
                Some(old) => self.update(operator, &old, value)?,
                None => return Err(Error::UnknownVariable(name.into())),
            },
        };
        let old = self.host.look(name)?;
        if let (Some((old, _)), false) = (old, self.setup.untyped) {
            keeps_type(old, &value)?;
        }
        // Text that is borrowed is copied for it.
        let size = value.size();
        self.charge(size - value.clone_size().min(size))?;
        self.kept = self.kept.saturating_sub(old.map_or(0, |(_, size)| size)).saturating_add(size);
        self.host.set(name, value.into_owned())
    }

    /// What `old += value` and its like make.
    fn update(&mut self, operator: Binary, old: &Value<'a>, value: Operand) -> Result<Value<'a>, Error> {
        match (operator, old, self.get(value)) {
            (Binary::Add, Value::String(left), Value::String(right)) => {
                let size = left.len().saturating_add(right.len());
                self.charge(size)?;
                let mut text = String::with_capacity(size);
                text.push_str(left);
                text.push_str(self.get(value).as_str()?);
                Ok(Value::String(Cow::Owned(text)))
            }
            (_, left, right) => binary(operator, left, right),
        }
    }

    fn call_many(&mut self, function: Builtin, many: Many) -> Result<Value<'a>, Error> {
        let operand = |i: u32| self.operands[(many.start + i) as usize];
        match (function, many.len) {
            (Builtin::Floats(f), 2) => {
                let (a, b) = (self.get(operand(0)).as_number()?, self.get(operand(1)).as_number()?);
                Ok(Value::Float(f(a, b)))
            }
            (Builtin::Ints(f), 2) => {
                let (a, b) = (self.get(operand(0)).as_int()?, self.get(operand(1)).as_int()?);
                Ok(Value::Int(f(a, b)))
            }
            (Builtin::Min | Builtin::Max, _) => extreme(function, self.many(many).iter().map(|o| self.get(*o))),
            (Builtin::IntegerMin | Builtin::IntegerMax, _) => integer_extreme(function, self.many(many).iter().map(|o| self.get(*o))),
            (Builtin::If, 3) => {
                let chosen = if self.get(operand(0)).as_bool()? { 1 } else { 2 };
                self.take(operand(chosen))
            }
            (Builtin::Contains, 2) => contains(self.get(operand(0)), self.get(operand(1))),
            (Builtin::ContainsAny, 2) => contains_any(self.get(operand(0)), self.get(operand(1))),
            (Builtin::Substring, 2 | 3) => {
                let end = if many.len == 3 { Some(self.get(operand(2))) } else { None };
                let range = substring(self.get(operand(0)), self.get(operand(1)), end)?;
                let text = self.take(operand(0))?.into_text();
                self.slice(text, range)
            }
            #[cfg(feature = "regex")]
            (Builtin::RegexMatches, 2) | (Builtin::RegexReplace, 3) => self.regex(None, many),
            // The rest take one value, or not this many: give them the list itself.
            _ => {
                let argument = self.tuple(many)?;
                self.call_value(function, argument)
            }
        }
    }

    #[inline]
    fn call(&mut self, function: Builtin, operand: Operand) -> Result<Value<'a>, Error> {
        match (function, self.get(operand)) {
            (Builtin::Float(f), v) => Ok(Value::Float(f(v.as_number()?))),
            (Builtin::Test(f), v) => Ok(Value::Boolean(f(v.as_number()?))),
            (Builtin::Abs, Value::Float(v)) => Ok(Value::Float(v.abs())),
            (Builtin::Abs, Value::Int(v)) => Ok(Value::Int(v.wrapping_abs())),
            (Builtin::Len, Value::String(s)) => Ok(Value::Int(s.len() as i64)),
            (Builtin::Len, Value::Tuple(t)) => Ok(Value::Int(t.len() as i64)),
            _ => {
                let argument = self.take(operand)?;
                self.call_value(function, argument)
            }
        }
    }

    fn call_value(&mut self, function: Builtin, argument: Value<'a>) -> Result<Value<'a>, Error> {
        let v = &argument;
        Ok(match function {
            Builtin::Float(f) => Value::Float(f(v.as_number()?)),
            Builtin::Test(f) => Value::Boolean(f(v.as_number()?)),
            Builtin::Floats(f) => {
                let [a, b] = v.as_array()?;
                Value::Float(f(a.as_number()?, b.as_number()?))
            }
            Builtin::Ints(f) => {
                let [a, b] = v.as_array()?;
                Value::Int(f(a.as_int()?, b.as_int()?))
            }
            Builtin::BitNot => Value::Int(!v.as_int()?),
            Builtin::Abs => match v {
                Value::Float(v) => Value::Float(v.abs()),
                Value::Int(v) => Value::Int(v.wrapping_abs()),
                v => return Err(Error::expected(Expected::Number, v)),
            },
            Builtin::TypeOf => Value::String(Cow::Borrowed(match v.type_of() {
                Type::String => "string",
                Type::Float => "float",
                Type::Int => "int",
                Type::Boolean => "boolean",
                Type::Tuple => "tuple",
                Type::Empty => "empty",
            })),
            Builtin::Min | Builtin::Max => extreme(function, v.as_tuple()?.iter())?,
            Builtin::IntegerMin | Builtin::IntegerMax => integer_extreme(function, v.as_tuple()?.iter())?,
            Builtin::If => {
                let [condition, yes, no] = v.as_array()?;
                let chosen = if condition.as_bool()? { yes } else { no };
                self.charge(chosen.clone_size())?;
                chosen.clone()
            }
            Builtin::Contains => {
                let [list, value] = v.as_array()?;
                contains(list, value)?
            }
            Builtin::ContainsAny => {
                let [list, values] = v.as_array()?;
                contains_any(list, values)?
            }
            Builtin::Len => match v {
                Value::String(s) => Value::Int(s.len() as i64),
                Value::Tuple(t) => Value::Int(t.len() as i64),
                v => return Err(Error::expected(Expected::StringOrTuple, v)),
            },
            Builtin::Lowercase => {
                let text = v.as_str()?;
                self.charge(text.len())?;
                text.to_lowercase().into()
            }
            Builtin::Uppercase => {
                let text = v.as_str()?;
                self.charge(text.len())?;
                text.to_uppercase().into()
            }
            Builtin::Trim => match argument {
                Value::String(Cow::Borrowed(s)) => Value::String(Cow::Borrowed(s.trim())),
                v => {
                    let text = v.as_str()?.trim();
                    self.charge(text.len())?;
                    text.to_string().into()
                }
            },
            Builtin::Text => {
                self.charge(argument.clone_size())?;
                Value::String(argument.into_text())
            }
            Builtin::Substring => {
                let (list, takes) = (v.as_tuple()?, Expected::TupleOf { min: 2, max: 3 });
                let (text, start, end) = match list {
                    [text, start] => (text, start, None),
                    [text, start, end] => (text, start, Some(end)),
                    _ => return Err(Error::expected(takes, v)),
                };
                let range = substring(text, start, end)?;
                self.charge(text.clone_size())?;
                self.slice(text.clone().into_text(), range)?
            }
            #[cfg(feature = "regex")]
            Builtin::RegexMatches | Builtin::RegexReplace => {
                let (text, pattern, with) = match function {
                    Builtin::RegexMatches => v.as_array().map(|[text, pattern]| (text, pattern, None))?,
                    _ => v.as_array().map(|[text, pattern, with]| (text, pattern, Some(with)))?,
                };
                let (answer, built) = pattern::apply(None, text, pattern, with, self.room())?;
                self.charge(built)?;
                match answer {
                    Some(value) => value,
                    None => {
                        self.charge(text.clone_size())?;
                        text.clone()
                    }
                }
            }
            #[cfg(feature = "rand")]
            Builtin::Random => {
                v.as_empty()?;
                Value::Float(rand::random())
            }
        })
    }

    #[cfg(feature = "regex")]
    fn room(&self) -> pattern::Room {
        pattern::Room { left: self.setup.max_built.saturating_sub(self.built), max: self.setup.max_built }
    }

    /// Match two arguments, or replace with three. The pattern is compiled here unless it is given.
    #[cfg(feature = "regex")]
    fn regex(&mut self, compiled: Option<&regex::Regex>, many: Many) -> Result<Value<'a>, Error> {
        let argument = |i: usize| self.get(self.many(many)[i]);
        let with = (many.len == 3).then(|| argument(2));
        let (answer, built) = pattern::apply(compiled, argument(0), argument(1), with, self.room())?;
        self.charge(built)?;
        match answer {
            Some(value) => Ok(value),
            None => self.take(self.many(many)[0]),
        }
    }

    fn slice(&mut self, text: Cow<'a, str>, range: std::ops::Range<usize>) -> Result<Value<'a>, Error> {
        match text {
            Cow::Borrowed(text) => text.get(range).map(Value::from),
            Cow::Owned(text) => text.get(range).map(|part| part.to_string().into()),
        }
        .ok_or(Error::OutOfBounds)
    }
}

/// An assignment gives a variable no value of another type than it has.
fn keeps_type(old: Type, value: &Value<'_>) -> Result<(), Error> {
    if old == value.type_of() {
        return Ok(());
    }
    let expected = match old {
        Type::String => Expected::String,
        Type::Float => Expected::Float,
        Type::Int => Expected::Int,
        Type::Boolean => Expected::Boolean,
        Type::Tuple => Expected::Tuple,
        Type::Empty => Expected::Empty,
    };
    Err(Error::expected(expected, value))
}

/// Give a variable a value. It keeps its type once it has one, unless it is `untyped`.
fn store<'a>(variable: &mut Option<Value<'a>>, value: Value<'a>, untyped: bool) -> Result<(), Error> {
    if let (Some(old), false) = (&variable, untyped) {
        keeps_type(old.type_of(), &value)?;
    }
    *variable = Some(value);
    Ok(())
}

#[inline]
fn unary(operator: Unary, v: &Value<'_>) -> Result<Value<'static>, Error> {
    match (operator, v) {
        (Unary::Not, v) => Ok(Value::Boolean(!v.as_bool()?)),
        (Unary::Neg, Value::Int(v)) => v.checked_neg().map(Value::Int).ok_or(Error::Negation(*v)),
        (Unary::Neg, v) => Ok(Value::Float(-v.as_number()?)),
    }
}

/// Any binary operator, but for adding two strings.
#[inline]
fn binary(operator: Binary, l: &Value<'_>, r: &Value<'_>) -> Result<Value<'static>, Error> {
    use Binary::*;
    let arithmetic = |sign: char, of_ints: fn(i64, i64) -> Option<i64>, of_floats: fn(f64, f64) -> f64| match (l, r) {
        (Value::Int(l), Value::Int(r)) => match of_ints(*l, *r) {
            Some(v) => Ok(Value::Int(v)),
            None => Err(Error::Arithmetic { operator: sign, left: *l, right: *r }),
        },
        _ => Ok(Value::Float(of_floats(l.as_number()?, r.as_number()?))),
    };
    match operator {
        Add if !(is_number(l) && is_number(r)) => Err(not_added(l, r)),
        Add => arithmetic('+', i64::checked_add, |l, r| l + r),
        Sub => arithmetic('-', i64::checked_sub, |l, r| l - r),
        Mul => arithmetic('*', i64::checked_mul, |l, r| l * r),
        Div => arithmetic('/', i64::checked_div, |l, r| l / r),
        FloatDiv => Ok(Value::Float(l.as_number()? / r.as_number()?)),
        Rem => arithmetic('%', i64::checked_rem, |l, r| l % r),
        Pow => Ok(Value::Float(l.as_number()?.powf(r.as_number()?))),
        Eq => Ok(Value::Boolean(l.is(r))),
        Ne => Ok(Value::Boolean(!l.is(r))),
        Gt => Ok(Value::Boolean(compare(l, r)? == Some(Ordering::Greater))),
        Lt => Ok(Value::Boolean(compare(l, r)? == Some(Ordering::Less))),
        Ge => Ok(Value::Boolean(matches!(compare(l, r)?, Some(Ordering::Greater | Ordering::Equal)))),
        Le => Ok(Value::Boolean(matches!(compare(l, r)?, Some(Ordering::Less | Ordering::Equal)))),
        // Both operands are looked at, whatever the first is.
        And => {
            let (l, r) = (l.as_bool()?, r.as_bool()?);
            Ok(Value::Boolean(l && r))
        }
        Or => {
            let (l, r) = (l.as_bool()?, r.as_bool()?);
            Ok(Value::Boolean(l || r))
        }
        AndThen => Ok(Value::Boolean(l.as_bool()? && r.as_bool()?)),
        OrElse => Ok(Value::Boolean(l.as_bool()? || r.as_bool()?)),
    }
}

fn is_number(v: &Value<'_>) -> bool {
    matches!(v, Value::Int(_) | Value::Float(_))
}

#[inline]
fn compare(l: &Value<'_>, r: &Value<'_>) -> Result<Option<Ordering>, Error> {
    match (l, r) {
        (Value::Int(l), Value::Int(r)) => Ok(Some(l.cmp(r))),
        (Value::String(l), Value::String(r)) => Ok(Some(l.cmp(r))),
        _ if is_number(l) && is_number(r) => Ok(l.as_number()?.partial_cmp(&r.as_number()?)),
        _ => Err(not_compared(l, r)),
    }
}

/// The first of two operands that is neither a number nor a string.
fn neither(l: &Value<'_>, r: &Value<'_>) -> Option<Error> {
    let bad = [l, r].into_iter().find(|v| !is_number(v) && !matches!(v, Value::String(_)))?;
    Some(Error::expected(Expected::NumberOrString, bad))
}

#[cold]
fn not_added(l: &Value<'_>, r: &Value<'_>) -> Error {
    neither(l, r).unwrap_or(Error::MixedTypes(l.type_of(), r.type_of()))
}

#[cold]
fn not_compared(l: &Value<'_>, r: &Value<'_>) -> Error {
    neither(l, r).unwrap_or_else(|| Error::expected(Expected::Number, if is_number(l) { r } else { l }))
}

/// The smallest or largest of some numbers. An integer and a float that are equal give the float, and
/// `nan` only comes of nothing else.
fn extreme<'v, 'a: 'v>(function: Builtin, values: impl Iterator<Item = &'v Value<'a>>) -> Result<Value<'static>, Error> {
    let smallest = matches!(function, Builtin::Min);
    let (mut int, mut float) = (None::<i64>, None::<f64>);
    for v in values {
        match v {
            Value::Int(v) => int = Some(int.map_or(*v, |int| if smallest { int.min(*v) } else { int.max(*v) })),
            Value::Float(v) => float = Some(float.map_or(*v, |float| if smallest { float.min(*v) } else { float.max(*v) })),
            v => return Err(Error::expected(Expected::Number, v)),
        }
    }
    match (int, float) {
        (Some(int), Some(float)) => {
            let of_int = float.is_nan() || if smallest { (int as f64) < float } else { (int as f64) > float };
            Ok(if of_int { Value::Int(int) } else { Value::Float(float) })
        }
        (Some(int), None) => Ok(Value::Int(int)),
        (None, Some(float)) => Ok(Value::Float(float)),
        (None, None) => Err(Error::expected(Expected::FilledTuple, &Value::Tuple(Vec::new()))),
    }
}

/// The same as evalexpr 11.3.1 has it, which starts from the largest integer (for `max`, the smallest) as if
/// it were in the list, and gives that one for `min(1e19, 2e19)` and for an empty list.
fn integer_extreme<'v, 'a: 'v>(function: Builtin, values: impl Iterator<Item = &'v Value<'a>>) -> Result<Value<'static>, Error> {
    let smallest = matches!(function, Builtin::IntegerMin);
    let (mut int, mut float) = if smallest { (i64::MAX, f64::INFINITY) } else { (i64::MIN, f64::NEG_INFINITY) };
    for v in values {
        match v {
            Value::Int(v) => int = if smallest { int.min(*v) } else { int.max(*v) },
            Value::Float(v) => float = if smallest { float.min(*v) } else { float.max(*v) },
            v => return Err(Error::expected(Expected::Number, v)),
        }
    }
    let of_int = if smallest { (int as f64) < float } else { (int as f64) > float };
    Ok(if of_int { Value::Int(int) } else { Value::Float(float) })
}

fn scalar<'v, 'a>(v: &'v Value<'a>) -> Result<&'v Value<'a>, Error> {
    match v {
        Value::Tuple(_) | Value::Empty => Err(Error::expected(Expected::Scalar, v)),
        v => Ok(v),
    }
}

fn contains(list: &Value<'_>, value: &Value<'_>) -> Result<Value<'static>, Error> {
    let list = list.as_tuple()?;
    let value = scalar(value)?;
    Ok(Value::Boolean(list.iter().any(|v| v.is(value))))
}

fn contains_any(list: &Value<'_>, values: &Value<'_>) -> Result<Value<'static>, Error> {
    let list = list.as_tuple()?;
    let mut found = false;
    for value in values.as_tuple()? {
        let value = scalar(value)?;
        found = found || list.iter().any(|v| v.is(value));
    }
    Ok(Value::Boolean(found))
}

/// The bytes a substring covers. The caller still has to check that they cut no character.
fn substring(text: &Value<'_>, start: &Value<'_>, end: Option<&Value<'_>>) -> Result<std::ops::Range<usize>, Error> {
    let index = |v: &Value<'_>| usize::try_from(v.as_int()?).map_err(|_| Error::OutOfBounds);
    let text = text.as_str()?;
    let start = index(start)?;
    let end = end.map_or(Ok(text.len()), index)?;
    Ok(start..end)
}
