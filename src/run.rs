//! Evaluates a [`Program`].
//!
//! The loop over the steps works on [`Cell`]s alone, and is all that most expressions need. At a step that
//! makes a string or a list, or that asks the caller for something, it stops, a [`Frame`] does that step,
//! and the loop goes on.

use crate::builtin::Kind;
use crate::cell::{self, Cell, Few, Registers, Tag, View};
use crate::decimal;
use crate::error::{Error, Expected};
use crate::floats::Floats;
use crate::frame::{Frame, Host, Nobody};
use crate::ops::{case_is, compare, contains, contains_any, refused, Extreme};
use crate::program::{Code, Constants, Input, Program, Step};
use crate::token::Binary;
use crate::tree::Unary;
use crate::value::Value;
use crate::values::{spare, Kept, Values};

/// What a step on numbers and booleans gives, as an `Option<Cell>`. The other steps are for the caller of
/// this: one `match` takes one jump, where a function for the numbers would take a second.
macro_rules! numbers {
    ($step:expr, $a:expr, $b:expr, { $($code:pat $(if $guard:expr)? => $done:expr,)* }) => {
        match $step.code {
            $($code $(if $guard)? => $done,)*
            Code::Add => cell::binary(Binary::Add, $a, $b),
            Code::Sub => cell::binary(Binary::Sub, $a, $b),
            Code::Mul => cell::binary(Binary::Mul, $a, $b),
            Code::Div => cell::binary(Binary::Div, $a, $b),
            Code::Rem => cell::binary(Binary::Rem, $a, $b),
            Code::Pow => cell::binary(Binary::Pow, $a, $b),
            Code::Gt => cell::binary(Binary::Gt, $a, $b),
            Code::Lt => cell::binary(Binary::Lt, $a, $b),
            Code::Ge => cell::binary(Binary::Ge, $a, $b),
            Code::Le => cell::binary(Binary::Le, $a, $b),
            Code::And => cell::binary(Binary::And, $a, $b),
            Code::Or => cell::binary(Binary::Or, $a, $b),
            Code::FloatDiv => cell::binary(Binary::FloatDiv, $a, $b),
            Code::AndThen => cell::binary(Binary::AndThen, $a, $b),
            Code::OrElse => cell::binary(Binary::OrElse, $a, $b),
            Code::DecimalAdd => decimal::cells(Binary::DecimalAdd, $a, $b),
            Code::DecimalSub => decimal::cells(Binary::DecimalSub, $a, $b),
            Code::DecimalMul => decimal::cells(Binary::DecimalMul, $a, $b),
            Code::DecimalDiv => decimal::cells(Binary::DecimalDiv, $a, $b),
            Code::DecimalRem => decimal::cells(Binary::DecimalRem, $a, $b),
            Code::DecimalPow => decimal::cells(Binary::DecimalPow, $a, $b),
            Code::DecimalFloatDiv => decimal::cells(Binary::DecimalFloatDiv, $a, $b),
            Code::Neg => cell::unary(Unary::Neg, $a),
            Code::Not => cell::unary(Unary::Not, $a),
            Code::Copy if $a.tag != Tag::Kept => Some($a),
            Code::Call => match $step.function.kind() {
                Kind::Float(f) if $a.is_number() => Some(Cell::float(f($a.number()))),
                _ => None,
            },
            Code::CallTwo => match $step.function.kind() {
                Kind::Floats(f) if $a.is_number() && $b.is_number() => Some(Cell::float(f($a.number(), $b.number()))),
                _ => None,
            },
            _ => None,
        }
    };
}

/// Programs that need no more registers than this keep them on the stack.
const SOME: usize = 64;

impl Program {
    /// Evaluate with nothing but the slots.
    #[inline]
    pub(crate) fn run<'a>(&'a self, slots: &'a [Value<'a>]) -> Result<Value<'a>, Error> {
        let Constants::Few(registers) = &self.constants else { return self.run_large(slots) };
        if slots.len() < self.needs {
            return Err(self.missing(slots.len()));
        }
        let mut registers = registers.clone();
        self.start(slots, &mut registers);
        let stop = self.steps(0, slots, None, &mut registers);
        self.end(slots, stop, registers.view())
    }

    #[inline(never)]
    fn run_large<'a>(&'a self, slots: &'a [Value<'a>]) -> Result<Value<'a>, Error> {
        if slots.len() < self.needs || self.registers > SOME {
            return self.run_with(slots, &mut Nobody);
        }
        let mut registers = Few::<SOME>::new();
        self.start(slots, &mut registers);
        self.start_constants(&mut registers.view());
        let stop = self.steps(0, slots, None, &mut registers);
        self.end(slots, stop, registers.view())
    }

    /// The value that an evaluation ended with. Most end with the first round of steps.
    #[inline(always)]
    fn end<'a>(&'a self, slots: &'a [Value<'a>], stop: Result<Cell, usize>, registers: View<'_>) -> Result<Value<'a>, Error> {
        if let Ok(end) = stop {
            if let Some(value) = end.scalar() {
                return Ok(value);
            }
        }
        self.go_on(Frame::new(self, slots, &mut Nobody), slots, stop, registers)
    }

    /// Evaluate to a boolean.
    #[inline]
    pub(crate) fn run_to_bool(&self, slots: &[Value<'_>]) -> Result<bool, Error> {
        self.run(slots)?.as_bool()
    }

    /// Evaluate with slots that are all floats, to a number.
    #[inline]
    pub(crate) fn run_floats(&self, slots: &[f64]) -> Result<f64, Error> {
        match self.floats.get_or_init(|| Floats::new(self).map(Box::new)) {
            Some(floats) if slots.len() >= self.needs => Ok(floats.run(slots)),
            _ => self.run_floats_as_values(slots),
        }
    }

    /// Evaluate with a column of floats for each slot, to a number for each row.
    pub(crate) fn run_columns(&self, columns: &[&[f64]], results: &mut [f64]) -> Result<(), Error> {
        if columns.len() < self.needs {
            return Err(self.missing(columns.len()));
        }
        let short = self.reads().find(|slot| columns[*slot].len() != results.len());
        if let Some(slot) = short {
            return Err(Error::ColumnLength { slot, expected: results.len(), actual: columns[slot].len() });
        }
        if let Some(floats) = self.floats.get_or_init(|| Floats::new(self).map(Box::new)) {
            if floats.is_even() {
                floats.columns(columns, results);
                return Ok(());
            }
        }
        let mut slots = vec![0.0; columns.len()];
        for (row, result) in results.iter_mut().enumerate() {
            for (slot, column) in slots.iter_mut().zip(columns) {
                // Of a column that is not read any length will do.
                *slot = column.get(row).copied().unwrap_or(0.0);
            }
            *result = self.run_floats(&slots)?;
        }
        Ok(())
    }

    #[inline(never)]
    fn run_floats_as_values(&self, slots: &[f64]) -> Result<f64, Error> {
        let slots: Vec<_> = slots.iter().map(|slot| Value::Float(*slot)).collect();
        self.run(&slots)?.as_number()
    }

    /// Evaluate with a host.
    pub(crate) fn run_with<'a>(&'a self, slots: &'a [Value<'a>], host: &mut dyn Host<'a>) -> Result<Value<'a>, Error> {
        if slots.len() < self.needs {
            return Err(self.missing(slots.len()));
        }
        if let Constants::Few(registers) = &self.constants {
            return self.run_host(slots, registers.clone(), host);
        }
        let mut registers = Few::<SOME>::new();
        let (mut tags, mut bits);
        let mut registers = match self.registers <= SOME {
            true => registers.view(),
            false => {
                (tags, bits) = (vec![Tag::Unset; self.registers], vec![0; self.registers]);
                View { tags: &mut tags, bits: &mut bits }
            }
        };
        self.start_constants(&mut registers);
        self.run_host(slots, registers, host)
    }

    #[inline(always)]
    fn run_host<'a>(&'a self, slots: &'a [Value<'a>], mut registers: impl Registers, host: &mut dyn Host<'a>) -> Result<Value<'a>, Error> {
        self.start(slots, &mut registers);
        let mut frame = Frame::new(self, slots, host);
        let first = frame.ask(&mut registers.view());
        let stop = self.steps(first, slots, Some(&frame.kept), &mut registers);
        if let Ok(end) = stop {
            if let (Some(value), true) = (end.scalar(), frame.is_done()) {
                return Ok(value);
            }
        }
        self.go_on(frame, slots, stop, registers.view())
    }

    /// Do the steps that make strings and lists or that ask the host, and between them the others as before.
    /// `stop` says how far the evaluation came without this.
    #[inline(never)]
    fn go_on<'a>(
        &'a self,
        mut frame: Frame<'a, '_>,
        slots: &'a [Value<'a>],
        mut stop: Result<Cell, usize>,
        mut registers: View<'_>,
    ) -> Result<Value<'a>, Error> {
        let (at, result) = loop {
            let at = match stop {
                Ok(end) => break (self.steps.len(), frame.take(end)),
                Err(at) => at,
            };
            let step = self.steps[at];
            match frame.step(step, &mut registers) {
                Ok(cell) => registers.set(step.to, cell),
                Err(error) => break (at, Err(error)),
            }
            stop = self.steps(at + 1, slots, Some(&frame.kept), &mut registers);
        };
        frame.hand_over(&registers);
        result.map_err(|error| self.locate(at, error))
    }

    /// An error of the step at this place, with its place if it is to have one.
    #[cold]
    fn locate(&self, at: usize, error: Error) -> Error {
        match self.extra.as_ref().and_then(|extra| extra.spans.get(at)) {
            Some(span) => span.locate(error),
            None => error,
        }
    }

    /// The first slot that is read and not there.
    #[cold]
    fn missing(&self, given: usize) -> Error {
        Error::MissingSlot(self.reads().find(|slot| *slot >= given).unwrap_or(given))
    }

    /// Fill the registers of the slots.
    #[inline(always)]
    fn start(&self, slots: &[Value<'_>], registers: &mut impl Registers) {
        for &Input { slot, to } in &self.inputs {
            registers.set(to, Cell::of(&slots[slot as usize], Tag::Slot, slot as usize));
        }
    }

    /// Fill the registers of the constants.
    pub(crate) fn start_constants(&self, registers: &mut View<'_>) {
        for (at, cell) in self.loaded() {
            registers.set(at as u32, cell);
        }
    }

    /// Do the steps from number `at` on, up to the first that this cannot do, or that fails.
    #[inline(always)]
    fn steps<'a>(
        &self,
        mut at: usize,
        slots: &[Value<'a>],
        kept: Option<&Kept<'a>>,
        registers: &mut impl Registers,
    ) -> Result<Cell, usize> {
        while let Some(step) = self.steps.get(at) {
            at += 1;
            let (a, b) = (registers.get(step.a), registers.get(step.b));
            let done = numbers!(step, a, b, {
                Code::Eq => cell::binary(Binary::Eq, a, b).or_else(|| Some(Cell::boolean(self.same(slots, kept, a, b)))),
                Code::Ne => cell::binary(Binary::Ne, a, b).or_else(|| Some(Cell::boolean(!self.same(slots, kept, a, b)))),
                Code::Unless | Code::IfFalse | Code::IfTrue if a.tag == Tag::Boolean => {
                    if (a.bits != 0) == (step.code == Code::IfTrue) {
                        at = step.b as usize;
                        if step.code != Code::Unless {
                            registers.set(step.to, a);
                        }
                    }
                    continue;
                },
                Code::Jump => {
                    at = step.b as usize;
                    continue;
                },
                Code::Contains => self.contains(slots, kept, a, b),
                Code::CaseIs => self.case_is(slots, kept, step, a, b),
                Code::CaseIsNot => self.case_is(slots, kept, step, a, b).map(|is| Cell::boolean(is.bits == 0)),
                Code::Load if registers.get(step.to).is_set() => continue,
                Code::Slot => Some(self.slot(slots, step.b)),
                Code::Constant => Some(self.constant(step.b)),
            });
            let cell = match done {
                Some(cell) => cell,
                None if step.code.makes() => return Err(at - 1),
                None => match self.other(slots, kept, at - 1, &registers.view()) {
                    Some(cell) => cell,
                    None => return Err(at - 1),
                },
            };
            registers.set(step.to, cell);
        }
        Ok(registers.get(self.end))
    }

    /// Whether two strings or lists are the same.
    #[inline(never)]
    fn same<'a>(&self, slots: &[Value<'a>], kept: Option<&Kept<'a>>, a: Cell, b: Cell) -> bool {
        Values { slots, texts: &self.texts, kept }.same(a, b)
    }

    /// Whether a string is in a list. `None` for other values.
    #[inline(never)]
    fn contains<'a>(&self, slots: &[Value<'a>], kept: Option<&Kept<'a>>, a: Cell, b: Cell) -> Option<Cell> {
        let values = Values { slots, texts: &self.texts, kept };
        if let Some((list, members)) = self.members(a) {
            let mut spare = spare();
            let value = values.get(b, &mut spare);
            return (!matches!(value, Value::Tuple(_) | Value::Empty)).then(|| Cell::boolean(members.has(list, value)));
        }
        match (values.get(a, &mut spare()), values.get(b, &mut spare())) {
            (Value::Tuple(list), Value::String(text)) => {
                Some(Cell::boolean(list.iter().any(|member| matches!(member, Value::String(member) if member == text))))
            }
            _ => None,
        }
    }

    /// Whether a string in the other case is another one. `None` for other values.
    #[inline(never)]
    fn case_is<'a>(&self, slots: &[Value<'a>], kept: Option<&Kept<'a>>, step: &Step, a: Cell, b: Cell) -> Option<Cell> {
        let values = Values { slots, texts: &self.texts, kept };
        let (first, second) = (&mut spare(), &mut spare());
        let (Value::String(text), Value::String(other)) = (values.get(a, first), values.get(b, second)) else { return None };
        Some(Cell::boolean(case_is(step.function, text, other)))
    }

    pub(crate) fn slot(&self, slots: &[Value<'_>], slot: u32) -> Cell {
        Cell::of(&slots[slot as usize], Tag::Slot, slot as usize)
    }

    pub(crate) fn constant(&self, at: u32) -> Cell {
        match &self.constants {
            Constants::Many(all, _) => all[at as usize],
            Constants::Few(_) => Cell::EMPTY,
        }
    }

    /// Do a step that is not only about numbers, unless it makes something. One that fails is done again by
    /// a [`Frame`], which says why.
    #[inline(never)]
    fn other<'a>(&self, slots: &[Value<'a>], kept: Option<&Kept<'a>>, at: usize, registers: &View<'_>) -> Option<Cell> {
        let step = self.steps[at];
        let values = Values { slots, texts: &self.texts, kept };
        easy(self, step, registers.get(step.a), registers.get(step.b), values, registers).ok().flatten()
    }
}

/// What a step on numbers and booleans gives. `None` for any other, and for every error.
pub(crate) fn quick(step: &Step, a: Cell, b: Cell) -> Option<Cell> {
    numbers!(step, a, b, {
        Code::Eq => cell::binary(Binary::Eq, a, b),
        Code::Ne => cell::binary(Binary::Ne, a, b),
    })
}

/// What a step gives that reads strings and lists and makes none. `None` for one that makes any.
#[inline(never)]
pub(crate) fn easy(
    program: &Program,
    step: Step,
    a: Cell,
    b: Cell,
    values: Values<'_, '_>,
    registers: &View<'_>,
) -> Result<Option<Cell>, Error> {
    let (first, second) = (&mut spare(), &mut spare());
    if step.code.makes() {
        return Ok(None);
    }
    if let Some(operator) = step.code.operator().map(Binary::plain) {
        let (l, r) = (values.get(a, first), values.get(b, second));
        return match (operator, l, r) {
            (Binary::Eq, ..) => Ok(Some(Cell::boolean(values.same(a, b)))),
            (Binary::Ne, ..) => Ok(Some(Cell::boolean(!values.same(a, b)))),
            (Binary::Add, Value::String(_), Value::String(_)) => Ok(None),
            (Binary::Add, Value::String(_), _) | (Binary::Add, _, Value::String(_)) if program.setup.joins => Ok(None),
            _ => compare(operator, l, r).map(|yes| Some(Cell::boolean(yes))).ok_or_else(|| refused(operator, l, r)),
        };
    }
    let wrong = |expected, cell| Err(Error::expected(expected, values.get(cell, &mut spare())));
    Ok(Some(match step.code {
        Code::Neg if a.tag == Tag::Int => return Err(Error::Negation(a.bits as i64)),
        Code::Neg => return wrong(Expected::Number, a),
        Code::Not | Code::Unless | Code::IfFalse | Code::IfTrue => return wrong(Expected::Boolean, a),
        Code::Call => match (step.function.kind(), values.get(a, first)) {
            (Kind::Float(_), v) => return Err(Error::expected(Expected::Number, v)),
            (Kind::Test(f), v) => Cell::boolean(f(v.as_number()?)),
            (Kind::Abs, Value::Float(v)) => Cell::float(v.abs()),
            (Kind::Abs, Value::Int(v)) => Cell::int(v.wrapping_abs()),
            (Kind::BitNot, v) => Cell::int(!v.as_int()?),
            (Kind::Len, Value::String(s)) => Cell::int(s.len() as i64),
            (Kind::LenOfCharacters, Value::String(s)) => Cell::int(s.chars().count() as i64),
            (Kind::Len | Kind::LenOfCharacters, Value::Tuple(t)) => Cell::int(t.len() as i64),
            _ => return Ok(None),
        },
        #[cfg(feature = "regex")]
        Code::Matches => Cell::boolean(program.extra().patterns[step.b as usize].is_match(values.get(a, first).as_str()?)),
        Code::Contains => Cell::boolean(contains(values.get(a, first), values.get(b, second))?),
        Code::CaseIs | Code::CaseIsNot => {
            let text = values.get(a, first).as_str()?;
            let is = matches!(values.get(b, second), Value::String(other) if case_is(step.function, text, other));
            Cell::boolean(is == (step.code == Code::CaseIs))
        }
        Code::CallTwo => {
            let (l, r) = (values.get(a, first), values.get(b, second));
            match step.function.kind() {
                Kind::Floats(f) => Cell::float(f(l.as_number()?, r.as_number()?)),
                Kind::Ints(f) => Cell::int(f(l.as_int()?, r.as_int()?)),
                Kind::ContainsAny => Cell::boolean(contains_any(l, r, program.members(a))?),
                function @ (Kind::Min | Kind::Max | Kind::IntegerMin | Kind::IntegerMax) => {
                    let mut extreme = Extreme::new(function);
                    extreme.add(a, values)?;
                    extreme.add(b, values)?;
                    extreme.end()?
                }
                _ => return Ok(None),
            }
        }
        Code::CallMany => {
            let many = program.many(step);
            match (step.function.kind(), many) {
                (function @ (Kind::Min | Kind::Max | Kind::IntegerMin | Kind::IntegerMax), _) => {
                    let mut extreme = Extreme::new(function);
                    for operand in many {
                        extreme.add(registers.get(*operand), values)?;
                    }
                    extreme.end()?
                }
                (Kind::If, [test, yes, no]) => {
                    let chosen = if values.get(registers.get(*test), first).as_bool()? { yes } else { no };
                    let chosen = registers.get(*chosen);
                    if chosen.tag == Tag::Kept {
                        return Ok(None);
                    }
                    chosen
                }
                _ => return Ok(None),
            }
        }
        Code::Index => {
            let mut operands = program.many(step).iter().map(|operand| registers.get(*operand));
            let mut member = values.get(operands.next().unwrap_or(Cell::EMPTY), first);
            for index in operands {
                let list = member.as_tuple()?;
                let index = values.get(index, &mut spare()).as_int()?;
                member = usize::try_from(index).ok().and_then(|index| list.get(index)).ok_or(Error::OutOfBounds)?;
            }
            match Cell::of(member, Tag::Unset, 0) {
                // A string or a list needs a place of its own.
                Cell { tag: Tag::Unset, .. } => return Ok(None),
                cell => cell,
            }
        }
        Code::Slot => program.slot(values.slots, step.b),
        Code::Constant => program.constant(step.b),
        Code::Load | Code::Assign => {
            let old = registers.get(step.to);
            match step.code {
                Code::Load if old.is_set() => old,
                Code::Assign if values.kept.is_some_and(|kept| kept.through) => return Ok(None),
                // A variable keeps its type.
                Code::Assign
                    if a.tag != Tag::Kept
                        && (old.tag == Tag::Unset || program.setup.untyped || old.tag == a.tag && a.scalar().is_some()) =>
                {
                    a
                }
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    }))
}
