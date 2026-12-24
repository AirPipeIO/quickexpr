//! Evaluates the steps that make strings and lists, or that ask the caller for something.

use crate::builtin::Kind;
use crate::cell::{Cell, Registers, Tag, View};
use crate::error::{Error, Expected};
use crate::ops::{contains, contains_any, keeps_type, slice, substring, Extreme};
#[cfg(feature = "regex")]
use crate::pattern;
use crate::program::{AllVariables, Code, Named, Program, Setup, Step, Whose};
use crate::run::{easy, quick};
use crate::value::{nests, Type, Value};
use crate::values::{spare, Kept, Values};
use std::borrow::Cow;

/// What an evaluation asks its caller for.
pub(crate) trait Host<'a> {
    /// The value of a variable.
    fn get(&mut self, name: &str) -> Result<Option<Value<'a>>, Error>;
    /// The type of that value.
    fn type_of(&mut self, name: &str) -> Result<Option<Type>, Error> {
        Ok(self.get(name)?.map(|value| value.type_of()))
    }
    /// Give a variable a value.
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error>;
    /// What becomes of what is assigned.
    fn keeps(&self) -> Keeps;
    /// Take what a variable has at the end, or at an error.
    fn hand_over(&mut self, variable: Assigned, value: Value<'a>) {
        let _ = (variable, value);
    }
    /// Call a function, if there is one of this name.
    fn call(&mut self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'a>>, Error>;
}

/// What becomes of an evaluation's assignments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keeps {
    /// They are gone when the evaluation ends, and there are no values but the slots to begin with.
    NoValues,
    /// They are gone when the evaluation ends.
    Nothing,
    /// The host gets each with [`Host::set`], and is asked again for the value.
    AtOnce,
    /// The host gets the last to each variable with [`Host::hand_over`].
    AtEnd,
}

/// What was assigned to.
pub(crate) enum Assigned {
    /// The variable of this number.
    Variable(usize),
    /// One whose name is not in the expression.
    Name(Box<str>),
}

/// The caller of an evaluation that has only slots.
pub(crate) struct Nobody;

impl<'a> Host<'a> for Nobody {
    fn get(&mut self, _: &str) -> Result<Option<Value<'a>>, Error> {
        Ok(None)
    }
    fn set(&mut self, _: &str, _: Value<'static>) -> Result<(), Error> {
        Ok(())
    }
    fn keeps(&self) -> Keeps {
        Keeps::NoValues
    }
    fn call(&mut self, _: &str, _: &Value<'_>) -> Result<Option<Value<'a>>, Error> {
        Ok(None)
    }
}

/// Do one step whose operands are all constants, for the compiler: those of `program`, which has nothing
/// else. They have the registers from number one, and the step writes the first.
pub(crate) fn fold(step: Step, program: &Program) -> Result<Value<'static>, Error> {
    let (mut tags, mut bits) = (vec![Tag::Unset; program.registers as usize], vec![0; program.registers as usize]);
    let registers = &mut View { tags: &mut tags, bits: &mut bits };
    program.start(&[], registers);
    let mut nobody = Nobody;
    let mut frame = Frame::new(program, &[], &mut nobody);
    let cell = frame.step(step, registers)?;
    frame.take(cell).map(Value::into_owned)
}

/// Names and their values.
type Others<'a> = Vec<(Box<str>, Value<'a>)>;

/// What an evaluation needs for strings and lists.
pub(crate) struct Frame<'a, 'h> {
    program: &'a Program,
    variables: AllVariables<'a>,
    slots: &'a [Value<'a>],
    pub kept: Kept<'a>,
    /// Variables whose names are not in the expression: `("a" + "b") = 1`.
    others: Option<Box<Others<'a>>>,
    /// The bytes of strings and lists that were built.
    built: usize,
    /// How many may be before the limits have to be looked at.
    room: usize,
    /// The bytes of the values that the host gave.
    given: usize,
    /// The bytes of the values that the host keeps from this evaluation.
    stored: usize,
    host: &'h mut dyn Host<'a>,
}

impl<'a, 'h> Frame<'a, 'h> {
    #[inline(never)]
    pub(crate) fn new(program: &'a Program, slots: &'a [Value<'a>], host: &'h mut dyn Host<'a>) -> Self {
        Self::new_here(program, slots, host)
    }

    /// The same, for where every evaluation comes by.
    #[inline(always)]
    pub(crate) fn new_here(program: &'a Program, slots: &'a [Value<'a>], host: &'h mut dyn Host<'a>) -> Self {
        let Setup { max_built, max_held, .. } = program.setup();
        let kept = Kept::new(host.keeps() == Keeps::AtOnce);
        let variables = program.variables();
        Self { program, variables, slots, kept, others: None, built: 0, room: max_built.min(max_held), given: 0, stored: 0, host }
    }

    fn values(&self) -> Values<'_, 'a> {
        Values { slots: self.slots, texts: &self.program.texts, kept: Some(&self.kept) }
    }

    /// Ask the host for the variables that are needed in any case. The others wait for the step that needs them,
    /// and so does what goes wrong here. Gives the first step that is left to do.
    pub(crate) fn ask(&mut self, registers: &mut View<'_>) -> usize {
        let program = self.program;
        if self.variables.is_empty() || self.host.keeps() == Keeps::NoValues {
            return 0;
        }
        let mut first = 0;
        for (at, step) in program.steps.iter().enumerate() {
            match step.code {
                // What the store has after this may be another value.
                Code::Assign | Code::AssignNamed if self.kept.through => break,
                Code::Assign if program.setup().untyped => {}
                Code::Load | Code::Assign => {
                    let Ok(cell) = self.start(step.to, registers) else { continue };
                    registers.set(step.to, cell);
                    if at == first && step.code == Code::Load && cell.is_set() {
                        first += 1;
                    }
                }
                Code::Unless | Code::IfFalse | Code::IfTrue | Code::Fail => break,
                _ => {}
            }
        }
        first
    }

    /// Drop this. Most evaluations have made nothing, and it takes longer to drop that than to see it.
    #[inline(always)]
    pub(crate) fn finish(self) {
        let Self { kept, others, .. } = self;
        if kept.is_free() {
            std::mem::forget(kept);
        }
        if others.is_none() {
            std::mem::forget(others);
        }
    }

    /// Whether the host needs nothing at the end.
    pub(crate) fn is_done(&self) -> bool {
        self.host.keeps() != Keeps::AtEnd
    }

    /// Give the host what was assigned.
    pub(crate) fn hand_over(&mut self, registers: &View<'_>) {
        if self.is_done() {
            return;
        }
        let program = self.program;
        for (at, variable) in self.variables.iter().enumerate() {
            let cell = registers.get(at as u32);
            if variable.kind != Whose::Assigned || !cell.is_set() {
                continue;
            }
            let value = match cell.tag {
                Tag::Kept => self.kept.take(at as u32),
                Tag::Slot => self.slots[cell.bits as usize].borrowed(),
                Tag::Constant => program.texts[cell.bits as usize].borrowed(),
                _ => cell.scalar().unwrap_or(Value::Empty),
            };
            self.host.hand_over(Assigned::Variable(at), value);
        }
        for (name, value) in self.others.take().into_iter().flat_map(|others| *others) {
            self.host.hand_over(Assigned::Name(name), value);
        }
    }

    /// Do a step that is no jump.
    pub(crate) fn step(&mut self, step: Step, registers: &mut View<'_>) -> Result<Cell, Error> {
        let (a, b) = (registers.get(step.a), registers.get(step.b));
        match step.code {
            Code::Load => self.load(step.to, registers),
            Code::LoadAgain => self.load_again(step.to, registers),
            Code::Assign => self.assign(step.to, a, registers),
            _ => self.work(step, a, b, registers),
        }
    }

    fn work(&mut self, step: Step, a: Cell, b: Cell, registers: &mut View<'_>) -> Result<Cell, Error> {
        if step.code.makes() {
            return self.other(step, a, b, registers);
        }
        if let Some(cell) = quick(&step, a, b) {
            return Ok(cell);
        }
        match easy(self.program, step, a, b, self.values(), registers)? {
            Some(cell) => Ok(cell),
            None => self.other(step, a, b, registers),
        }
    }

    fn others(&self) -> &[(Box<str>, Value<'a>)] {
        self.others.as_deref().map_or(&[], |others| others)
    }

    #[inline(never)]
    fn name(&self, variable: u32) -> &'a str {
        self.program.name(self.variables.place(variable))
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
        let Setup { max_built, max_held, .. } = self.program.setup();
        if self.built > max_built {
            return Err(Error::TooLarge(max_built));
        }
        let kept = self.kept.iter().chain(self.others.iter().flat_map(|others| others.iter()).map(|(_, value)| value));
        let held = kept.fold(self.stored, |n, value| n.saturating_add(value.clone_size()));
        // An expression that uses each value once for each time it is written holds no more than that.
        let given = self.program.reads().fold(self.given, |n, slot| n.saturating_add(self.slots[slot].size()));
        match max_held.saturating_add(given).checked_sub(held.saturating_add(bytes)) {
            Some(left) => {
                self.room = max_built.min(self.built.saturating_add(left));
                Ok(())
            }
            None => Err(Error::TooLarge(max_held)),
        }
    }

    /// Keep a value for a register, and give the cell for it.
    fn put(&mut self, to: u32, value: Value<'a>) -> Cell {
        let cell = Cell::of(&value, Tag::Kept, to as usize);
        if cell.tag == Tag::Kept {
            self.kept.put(to, value, || self.program.written());
        }
        cell
    }

    /// The value itself: out of its register, or borrowed from where it is.
    pub(crate) fn take(&mut self, cell: Cell) -> Result<Value<'a>, Error> {
        let at = cell.bits as usize;
        let kept: &'a Value<'a> = match cell.tag {
            Tag::Slot => &self.slots[at],
            Tag::Constant => &self.program.texts[at],
            // A variable keeps its value, unless this is the only time that it is read.
            Tag::Kept if self.is_variable(cell) && !self.is_last(at) => {
                self.charge(self.kept.get(at as u32).clone_size())?;
                return Ok(self.kept.get(at as u32).clone());
            }
            Tag::Kept => return Ok(self.kept.take(at as u32)),
            _ => return Ok(cell.scalar().unwrap_or(Value::Empty)),
        };
        if let Value::Tuple(_) = kept {
            self.charge(kept.clone_size())?;
        }
        Ok(kept.borrowed())
    }

    /// Whether nothing but the step that takes it now needs the value of a variable.
    fn is_last(&self, variable: usize) -> bool {
        self.variables.get(variable as u32).kind == Whose::AskedOnce
    }

    /// Whether the value of a cell is one that a variable has, and not only the step that takes it.
    fn is_variable(&self, cell: Cell) -> bool {
        cell.tag == Tag::Kept && self.program.is_variable(cell.bits as u32)
    }

    /// Any step that makes a string or a list, or asks the host.
    fn other(&mut self, step: Step, a: Cell, b: Cell, registers: &mut View<'_>) -> Result<Cell, Error> {
        let program = self.program;
        let value = match step.code {
            Code::Copy => self.take(a)?,
            Code::Make => self.make(step.function.kind(), a)?,
            Code::Call => {
                let argument = self.take(a)?;
                self.call(step.function.kind(), argument)?
            }
            Code::CallTwo => self.call_many(step, &[step.a, step.b], registers)?,
            Code::CallMany => self.call_many(step, program.many(step), registers)?,
            #[cfg(feature = "regex")]
            Code::Replace => self.regex(Some(program.pattern(step.b)), program.many(step), registers)?,
            Code::Custom => {
                let value = program.rare().functions[step.b as usize].call(self.values().get(a, &mut spare()))?;
                self.admit(value)?
            }
            Code::Late => {
                let name = &*program.rare().late[step.b as usize];
                // Not by `values`, since the host is called with it.
                let values = Values { slots: self.slots, texts: &program.texts, kept: Some(&self.kept) };
                let value = self.host.call(name, values.get(a, &mut spare()))?;
                self.admit(value.ok_or_else(|| Error::UnknownFunction(name.into()))?)?
            }
            Code::Tuple => self.tuple(program.many(step), registers)?,
            Code::Join => self.join(program.many(step), registers)?,
            Code::Index => self.index(program.many(step), registers)?,
            Code::AssignNamed => {
                self.assign_named(step, registers)?;
                Value::Empty
            }
            Code::Fail => return Err(program.rare().failures[step.b as usize].clone()),
            // What is left is a string and what is added to it, or it to that.
            _ => self.concat(a, b)?,
        };
        Ok(self.put(step.to, value))
    }

    /// Whether a value of someone else's fits into the limits.
    fn admit(&mut self, value: Value<'a>) -> Result<Value<'a>, Error> {
        self.given = self.given.saturating_add(value.size());
        self.charge(value.clone_size())?;
        match &value {
            Value::Tuple(values) if nests(values, self.program.setup().max_nesting as usize) => Err(self.program.setup().too_deep()),
            _ => Ok(value),
        }
    }

    /// The value that the host has for a name.
    fn host_value(&mut self, name: &str) -> Result<Option<Value<'a>>, Error> {
        let value = self.host.get(name)?;
        if let Some(value @ (Value::String(_) | Value::Tuple(_))) = &value {
            self.admit_text(value)?;
        }
        Ok(value)
    }

    /// Count a string or a list of the host's.
    fn admit_text(&mut self, value: &Value<'_>) -> Result<(), Error> {
        self.given = self.given.saturating_add(value.size());
        // It gives what it may change as a copy.
        match self.kept.through {
            true => self.charge(value.clone_size()),
            false => Ok(()),
        }
    }

    /// The member of a list that is a string or a list itself. That there is one was seen before.
    fn index(&mut self, many: &[u32], registers: &View<'_>) -> Result<Value<'a>, Error> {
        let Some((list, indexes)) = many.split_first() else { return Ok(Value::Empty) };
        let list = registers.get(*list);
        let mut indexes = indexes.iter().map(|index| registers.get(*index).bits as usize);
        fn member<'v, 'b>(list: &'v Value<'b>, mut indexes: impl Iterator<Item = usize>) -> Result<&'v Value<'b>, Error> {
            indexes.try_fold(list, |list, at| list.as_tuple()?.get(at).ok_or(Error::OutOfBounds))
        }
        let kept: &'a Value<'a> = match list.tag {
            Tag::Slot => &self.slots[list.bits as usize],
            Tag::Constant => &self.program.texts[list.bits as usize],
            Tag::Kept if self.is_variable(list) => {
                let member = member(self.kept.get(list.bits as u32), indexes)?;
                let (size, member) = (member.clone_size(), member.clone());
                self.charge(size)?;
                return Ok(member);
            }
            _ => {
                // A list that this evaluation made: the member leaves it.
                let mut value = self.kept.take(list.bits as u32);
                return indexes
                    .try_fold(&mut value, |list, at| match list {
                        Value::Tuple(list) => list.get_mut(at).ok_or(Error::OutOfBounds),
                        other => Err(Error::expected(Expected::Tuple, other)),
                    })
                    .map(|member| std::mem::replace(member, Value::Empty));
            }
        };
        let member = member(kept, indexes)?;
        self.charge(member.clone_size())?;
        Ok(member.borrowed())
    }

    /// One text after the other.
    fn concat(&mut self, left: Cell, right: Cell) -> Result<Value<'a>, Error> {
        let mut spare = spare();
        let added = text_size(self.values().get(right, &mut spare));
        // Text that this evaluation made, and that no variable has, grows in place.
        let is_made = left.tag == Tag::Kept && !self.is_variable(left);
        let mut text = match self.values().get(left, &mut spare) {
            Value::String(Cow::Owned(_)) if is_made => {
                self.charge(added)?;
                match self.take(left)? {
                    Value::String(text) => text.into_owned(),
                    _ => String::new(),
                }
            }
            text => {
                let size = text_size(text).saturating_add(added);
                self.charge(size)?;
                let mut text = String::with_capacity(size);
                push_text(&mut text, self.values().get(left, &mut spare));
                text
            }
        };
        push_text(&mut text, self.values().get(right, &mut spare));
        Ok(text.into())
    }

    fn tuple(&mut self, many: &[u32], registers: &View<'_>) -> Result<Value<'a>, Error> {
        let list = self.arguments(many, registers)?;
        let setup = self.program.setup();
        match &list {
            Value::Tuple(values) if setup.deep && nests(values, setup.max_nesting as usize) => Err(setup.too_deep()),
            _ => Ok(list),
        }
    }

    /// The list that a function of the language is given. It is gone when that returns, and no list of the
    /// expression.
    fn arguments(&mut self, many: &[u32], registers: &View<'_>) -> Result<Value<'a>, Error> {
        self.charge(many.len().saturating_mul(std::mem::size_of::<Value>()))?;
        let mut values = Vec::with_capacity(many.len());
        for operand in many {
            values.push(self.take(registers.get(*operand))?);
        }
        Ok(Value::Tuple(values))
    }

    fn join(&mut self, many: &[u32], registers: &View<'_>) -> Result<Value<'a>, Error> {
        if let [one] = many {
            return Ok(Value::String(self.take(registers.get(*one))?.into_text()));
        }
        let mut spare = spare();
        let mut size = 0usize;
        for operand in many {
            size = size.saturating_add(text_size(self.values().get(registers.get(*operand), &mut spare)));
        }
        self.charge(size)?;
        let mut text = String::with_capacity(size);
        for operand in many {
            push_text(&mut text, self.values().get(registers.get(*operand), &mut spare));
        }
        Ok(text.into())
    }

    /// Make sure that a variable has a value: from an assignment, from its slot, or from the host.
    fn load(&mut self, variable: u32, registers: &View<'_>) -> Result<Cell, Error> {
        match self.start(variable, registers)? {
            cell if !cell.is_set() => Err(Error::UnknownVariable(self.name(variable).into())),
            cell => Ok(cell),
        }
    }

    /// The same for one whose value the host may have changed.
    fn load_again(&mut self, variable: u32, registers: &mut View<'_>) -> Result<Cell, Error> {
        registers.set(variable, Cell::ASK);
        self.load(variable, registers)
    }

    /// Whether the host gets what is assigned to a variable at once. One that has a slot is this evaluation's own.
    fn is_told(&self, variable: u32) -> bool {
        self.kept.through && self.variables.get(variable).kind != Whose::Slot
    }

    /// The value of a variable, which is the host's if it was not assigned to yet.
    fn start(&mut self, variable: u32, registers: &View<'_>) -> Result<Cell, Error> {
        let cell = registers.get(variable);
        if cell.tag != Tag::Ask {
            return Ok(cell);
        }
        let name = self.program.name(self.variables.place(variable));
        let Some(value) = self.host.get(name)? else { return Ok(Cell::UNSET) };
        let cell = Cell::of(&value, Tag::Kept, variable as usize);
        if cell.is_scalar() {
            // There is nothing in it to drop.
            std::mem::forget(value);
            return Ok(cell);
        }
        self.admit_text(&value)?;
        self.kept.put(variable, value, || self.program.written());
        Ok(cell)
    }

    fn assign(&mut self, variable: u32, value: Cell, registers: &View<'_>) -> Result<Cell, Error> {
        let through = self.is_told(variable);
        if through && !self.program.setup().untyped {
            if let Some(old) = self.host.type_of(self.name(variable))? {
                keeps_type(old, self.values().get(value, &mut spare()))?;
            }
        } else if !self.program.setup().untyped {
            let old = self.start(variable, registers)?;
            if old.is_set() {
                let mut spare = spare();
                let old = self.values().get(old, &mut spare).type_of();
                keeps_type(old, self.values().get(value, &mut spare))?;
            }
        }
        if through {
            // What it had before is gone.
            let old = self.values().get(registers.get(variable), &mut spare()).size();
            self.stored = self.stored.saturating_sub(old);
            let value = self.take(value)?;
            let value = self.store(self.name(variable), value)?;
            return Ok(self.put(variable, value));
        }
        if value.tag != Tag::Kept {
            return Ok(value);
        }
        let value = self.take(value)?;
        Ok(self.put(variable, value))
    }

    fn assign_named(&mut self, step: Step, registers: &mut View<'_>) -> Result<(), Error> {
        let program = self.program;
        let Named { operator, name, value } = program.rare().named[step.b as usize];
        let (name, value) = (registers.get(name), registers.get(value));
        let name: Box<str> = self.values().get(name, &mut spare()).as_str()?.into();
        if program.rare().fixed.contains(&name) {
            return Err(Error::ReadOnly);
        }
        // `old += value` works on the old value, in the register of this step.
        let variable = (0..program.named() as u32).find(|variable| self.name(*variable) == &*name);
        let known = self.others().iter().position(|(other, _)| *other == name);
        let value = match operator {
            None => value,
            Some(operator) => {
                let old = match (variable, known) {
                    (Some(variable), _) if self.is_told(variable) => self.load_again(variable, registers)?,
                    (Some(variable), _) => self.load(variable, registers)?,
                    (_, Some(known)) => {
                        let old = self.others()[known].1.clone();
                        self.charge(old.clone_size())?;
                        self.put(step.to, old)
                    }
                    _ => match self.host_value(&name)? {
                        Some(old) => self.put(step.to, old),
                        None => return Err(Error::UnknownVariable(name)),
                    },
                };
                self.work(Step { code: operator.into(), ..step }, old, value, registers)?
            }
        };
        if let Some(variable) = variable {
            let cell = self.assign(variable, value, registers)?;
            // The compiler does not know that it was read here.
            registers.set(variable, if self.is_told(variable) { Cell::ASK } else { cell });
            return Ok(());
        }
        let value = self.take(value)?;
        let old = match known {
            Some(known) => Some(self.others()[known].1.type_of()),
            None => self.host_value(&name)?.map(|old| old.type_of()),
        };
        if let (Some(old), false) = (old, program.setup().untyped) {
            keeps_type(old, &value)?;
        }
        if self.kept.through {
            return self.store(&name, value).map(drop);
        }
        let others = self.others.get_or_insert_with(Box::default);
        match known {
            Some(known) => others[known].1 = value,
            None => others.push((name, value)),
        }
        Ok(())
    }

    /// A call that [`easy`] left.
    fn call_many(&mut self, step: Step, many: &[u32], registers: &View<'_>) -> Result<Value<'a>, Error> {
        match (step.function.kind(), many) {
            (Kind::If, [test, yes, no]) => {
                let chosen = if registers.get(*test).bits != 0 { yes } else { no };
                self.take(registers.get(*chosen))
            }
            (function @ (Kind::Substring | Kind::SubstringOfCharacters), [text, range @ ..]) if matches!(range.len(), 1 | 2) => {
                let (mut first, mut second, mut third) = (spare(), spare(), spare());
                let values = self.values();
                let end = range.get(1).map(|end| values.get(registers.get(*end), &mut third));
                let text = registers.get(*text);
                let start = registers.get(range[0]);
                let characters = matches!(function, Kind::SubstringOfCharacters);
                let range = substring(values.get(text, &mut first), values.get(start, &mut second), end, characters)?;
                slice(self.take(text)?.into_text(), range)
            }
            #[cfg(feature = "regex")]
            (Kind::RegexMatches, [_, _]) | (Kind::RegexReplace, [_, _, _]) => self.regex(None, many, registers),
            // The rest take one value, or not this many: give them the list itself.
            (function, _) => {
                let argument = self.arguments(many, registers)?;
                self.call(function, argument)
            }
        }
    }

    /// Call a function that makes a string.
    fn make(&mut self, function: Kind, argument: Cell) -> Result<Value<'a>, Error> {
        let mut spare = spare();
        let size = |this: &Self, spare| this.values().get(argument, spare).as_str().map(str::len);
        match function {
            Kind::Lowercase => {
                self.charge(size(self, &mut spare)?)?;
                Ok(self.values().get(argument, &mut spare).as_str()?.to_lowercase().into())
            }
            Kind::Uppercase => {
                self.charge(size(self, &mut spare)?)?;
                Ok(self.values().get(argument, &mut spare).as_str()?.to_uppercase().into())
            }
            function => {
                let argument = self.take(argument)?;
                self.call(function, argument)
            }
        }
    }

    fn call(&mut self, function: Kind, argument: Value<'a>) -> Result<Value<'a>, Error> {
        let v = &argument;
        Ok(match function {
            Kind::Float(f) => Value::Float(f(v.as_number()?)),
            Kind::Test(f) => Value::Boolean(f(v.as_number()?)),
            Kind::Floats(f) => {
                let [a, b] = v.as_array()?;
                Value::Float(f(a.as_number()?, b.as_number()?))
            }
            Kind::Ints(f) => {
                let [a, b] = v.as_array()?;
                Value::Int(f(a.as_int()?, b.as_int()?))
            }
            Kind::BitNot => Value::Int(!v.as_int()?),
            Kind::Abs => return Err(Error::expected(Expected::Number, v)),
            Kind::TypeOf => Value::String(Cow::Borrowed(match v.type_of() {
                Type::String => "string",
                Type::Float => "float",
                Type::Int => "int",
                Type::Boolean => "boolean",
                Type::Tuple => "tuple",
                Type::Empty => "empty",
            })),
            Kind::Min | Kind::Max | Kind::IntegerMin | Kind::IntegerMax => {
                let mut extreme = Extreme::new(function);
                for v in v.as_tuple()? {
                    v.as_number()?;
                    extreme.add(Cell::of(v, Tag::Kept, 0), self.values())?;
                }
                extreme.end()?.scalar().unwrap_or(Value::Empty)
            }
            Kind::If => {
                let [condition, yes, no] = v.as_array()?;
                let chosen = if condition.as_bool()? { yes } else { no };
                self.charge(chosen.clone_size())?;
                chosen.clone()
            }
            Kind::Contains => {
                let [list, value] = v.as_array()?;
                contains(list, value)?.into()
            }
            Kind::ContainsAny => {
                let [list, values] = v.as_array()?;
                contains_any(list, values, None)?.into()
            }
            Kind::Len | Kind::LenOfCharacters => match v {
                Value::String(s) if matches!(function, Kind::LenOfCharacters) => Value::Int(s.chars().count() as i64),
                Value::String(s) => Value::Int(s.len() as i64),
                Value::Tuple(t) => Value::Int(t.len() as i64),
                v => return Err(Error::expected(Expected::StringOrTuple, v)),
            },
            Kind::Lowercase => {
                let text = v.as_str()?;
                self.charge(text.len())?;
                text.to_lowercase().into()
            }
            Kind::Uppercase => {
                let text = v.as_str()?;
                self.charge(text.len())?;
                text.to_uppercase().into()
            }
            Kind::Trim => match argument {
                Value::String(Cow::Borrowed(s)) => Value::String(Cow::Borrowed(s.trim())),
                v => {
                    let text = v.as_str()?.trim();
                    self.charge(text.len())?;
                    text.to_string().into()
                }
            },
            Kind::Text => {
                self.charge(argument.clone_size())?;
                Value::String(argument.into_text())
            }
            Kind::Substring | Kind::SubstringOfCharacters => {
                let (list, takes) = (v.as_tuple()?, Expected::TupleOf { min: 2, max: 3 });
                let (text, start, end) = match list {
                    [text, start] => (text, start, None),
                    [text, start, end] => (text, start, Some(end)),
                    _ => return Err(Error::expected(takes, v)),
                };
                let range = substring(text, start, end, matches!(function, Kind::SubstringOfCharacters))?;
                self.charge(text.clone_size())?;
                slice(text.clone().into_text(), range)?
            }
            #[cfg(feature = "regex")]
            Kind::RegexMatches | Kind::RegexReplace => {
                let (text, pattern, with) = match function {
                    Kind::RegexMatches => v.as_array().map(|[text, pattern]| (text, pattern, None))?,
                    _ => v.as_array().map(|[text, pattern, with]| (text, pattern, Some(with)))?,
                };
                let (answer, built) = pattern::apply(None, text, pattern, with, self.pattern_room())?;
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
            Kind::Random => {
                v.as_empty()?;
                Value::Float(rand::random())
            }
        })
    }

    #[cfg(feature = "regex")]
    fn pattern_room(&self) -> pattern::Room {
        let Setup { max_built, max_held, .. } = self.program.setup();
        pattern::Room { left: max_built.saturating_sub(self.built).min(max_held), max: max_built.min(max_held) }
    }

    /// Match two arguments, or replace with three. The pattern is compiled here unless it is given.
    #[cfg(feature = "regex")]
    fn regex(&mut self, compiled: Option<&regex::Regex>, many: &[u32], registers: &View<'_>) -> Result<Value<'a>, Error> {
        let mut spares = [spare(), spare(), spare()];
        let mut arguments = [None; 3];
        for ((argument, spare), operand) in arguments.iter_mut().zip(&mut spares).zip(many) {
            *argument = Some(self.values().get(registers.get(*operand), spare));
        }
        let [Some(text), Some(pattern), with] = arguments else { return Ok(Value::Empty) };
        let (answer, built) = pattern::apply(compiled, text, pattern, with, self.pattern_room())?;
        self.charge(built)?;
        match answer {
            Some(value) => Ok(value),
            None => self.take(registers.get(many[0])),
        }
    }

    /// Give a variable that the host keeps a value, and get what it has then.
    fn store(&mut self, name: &str, value: Value<'a>) -> Result<Value<'a>, Error> {
        // Text that is borrowed is copied for it.
        let size = value.size();
        self.charge(size - value.clone_size().min(size))?;
        self.stored = self.stored.saturating_add(size);
        self.host.set(name, value.into_owned())?;
        self.host_value(name)?.ok_or_else(|| Error::UnknownVariable(name.into()))
    }
}

/// About as many bytes as the text of a value has, and exactly as many as a string has.
fn text_size(value: &Value<'_>) -> usize {
    match value {
        Value::String(text) => text.len(),
        other => other.clone_size(),
    }
}

/// Add the text of a value.
fn push_text(text: &mut String, value: &Value<'_>) {
    use std::fmt::Write;
    match value {
        Value::String(more) => text.push_str(more),
        other => drop(write!(text, "{other}")),
    }
}
