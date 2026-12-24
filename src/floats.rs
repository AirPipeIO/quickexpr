//! Expressions evaluated with nothing but floats.
//!
//! When every slot is a float, the type of every value in an expression is known before it is evaluated:
//! most steps then need no look at the types, and cannot fail. [`Floats::new`] makes such steps out of the
//! usual ones, or finds that the expression has something else in it, such as a string.

use crate::builtin::{Builtin, Kind};
use crate::cell::{power, Cell, Tag};
use crate::decimal;
use crate::program::{operator, Code, Input, Program};
use crate::token::Binary;

/// As many registers as this are kept on the stack.
const FEW: usize = 16;
const SOME: usize = 64;

/// What is known about the value in a register. All of them are kept as floats, a boolean as 0 or 1.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Float,
    /// An integer that a float has exactly.
    Int,
    /// One of the two: which one depends on the slots.
    Number,
    Boolean,
    /// No value yet.
    Unset,
    /// Any other, or perhaps none.
    Other,
}

use Type::{Boolean, Float, Int, Number, Other, Unset};

impl Type {
    fn is_number(self) -> bool {
        matches!(self, Float | Int | Number)
    }

    /// What a register has where two ways to get there meet.
    fn or(self, other: Type) -> Type {
        match (self, other) {
            (a, b) if a == b => a,
            (a, b) if a.is_number() && b.is_number() => Number,
            _ => Other,
        }
    }
}

/// What a step does. `last` is the result of the step before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Work {
    Add,
    Sub,
    Mul,
    Div,
    /// `last` is the first operand, and `b` the second,
    LastAdd,
    LastSub,
    LastMul,
    LastDiv,
    /// or `a` is the first and `last` the second.
    SubLast,
    DivLast,
    Rem,
    Pow,
    /// The operator with the number `no`.
    Decimal,
    Neg,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    And,
    Or,
    Not,
    Copy,
    /// A function of `a`, or of `a` and `b`.
    Call,
    CallTwo,
    Test,
    Abs,
    Min,
    Max,
    /// `b` if `a` is true, and otherwise `no`.
    If,
    /// Go on at `b` if `a` is false, or true, with that in `to`.
    IfFalse,
    IfTrue,
    /// Go on at `b` if `a` is false.
    Unless,
    Jump,
}

impl Work {
    pub(crate) fn is_jump(self) -> bool {
        matches!(self, Work::IfFalse | Work::IfTrue | Work::Unless | Work::Jump)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub to: u32,
    pub a: u32,
    pub b: u32,
    pub no: u16,
    pub work: Work,
    pub function: Builtin,
}

/// An expression on floats.
#[derive(Clone, Debug)]
pub(crate) struct Floats {
    pub steps: Box<[Step]>,
    /// The registers as they start, but for the slots.
    pub start: Box<[f64]>,
    /// The same if there are only a few.
    few: Option<[f64; FEW]>,
    pub inputs: Box<[Input]>,
    pub end: u32,
}

impl Floats {
    /// The steps of a program for slots that are all floats.
    pub(crate) fn new(program: &Program) -> Option<Self> {
        let (inputs, constants) = program.loads();
        let mut inputs = inputs.collect::<Vec<_>>();
        let mut types = vec![Unset; program.registers as usize];
        let mut start = vec![0.0; program.registers as usize];
        for input in &inputs {
            types[input.to as usize] = Float;
        }
        for (to, cell) in constants {
            if let Some(constant) = constant(cell) {
                (start[to as usize], types[to as usize]) = constant;
            }
        }
        let mut steps = Vec::with_capacity(program.steps.len());
        // Where the steps are that others go on at, and what the registers have there.
        let mut places = Vec::with_capacity(program.steps.len() + 1);
        let mut joins: Vec<(u32, Vec<Type>)> = Vec::new();
        let mut reached = true;
        for (at, step) in program.steps.iter().enumerate() {
            places.push(steps.len() as u32);
            let mut joined = false;
            joins.retain(|(target, there)| {
                if *target as usize == at {
                    joined = true;
                    let merged = types.iter().zip(there).map(|(here, there)| if reached { here.or(*there) } else { *there });
                    types = merged.collect();
                    reached = true;
                }
                *target as usize != at
            });
            let (a, b, to) = (step.a, step.b, step.to as usize);
            let is = |register: u32| types.get(register as usize).copied().unwrap_or(Other);
            let both = |of: Type| (is(a) == of && is(b) == of).then_some(());
            let numbers = || (is(a).is_number() && is(b).is_number()).then_some(());
            // An integer with an integer gives one, or an error.
            let arithmetic = || (is(a).is_number() && is(b).is_number() && (is(a) == Float || is(b) == Float)).then_some(());
            // The step before leaves its result, unless this one can be reached without it.
            let last = |register: u32| !joined && matches!(steps.last(), Some(Step { to, work, .. }) if *to == register && !work.is_jump());
            let add = |work: Work, a: u32, b: u32| Step { to: step.to, a, b, no: 0, work, function: step.function };
            let commutes = |work: Work, with: Work| match (last(a), last(b)) {
                (true, _) => (with, a, b),
                (_, true) => (with, b, a),
                _ => (work, a, b),
            };
            let ordered = |work: Work, first: Work, second: Work| match (last(a), last(b)) {
                (true, _) => (first, a, b),
                (_, true) => (second, a, b),
                _ => (work, a, b),
            };
            let ((work, a, b), of) = match step.code {
                Code::Add => (arithmetic().map(|()| commutes(Work::Add, Work::LastAdd))?, Float),
                Code::Mul => (arithmetic().map(|()| commutes(Work::Mul, Work::LastMul))?, Float),
                Code::Sub => (arithmetic().map(|()| ordered(Work::Sub, Work::LastSub, Work::SubLast))?, Float),
                Code::Div => (arithmetic().map(|()| ordered(Work::Div, Work::LastDiv, Work::DivLast))?, Float),
                Code::Rem => (arithmetic().map(|()| (Work::Rem, a, b))?, Float),
                Code::FloatDiv => (numbers().map(|()| ordered(Work::Div, Work::LastDiv, Work::DivLast))?, Float),
                Code::Pow => (numbers().map(|()| (Work::Pow, a, b))?, Float),
                code if code.operator().is_some_and(|operator| operator != operator.plain()) => {
                    match code {
                        Code::DecimalPow | Code::DecimalFloatDiv => numbers()?,
                        _ => arithmetic()?,
                    }
                    types[to] = Float;
                    steps.push(Step { no: code as u16, ..add(Work::Decimal, a, b) });
                    continue;
                }
                // Values of two types are never equal, which is not worth a step here.
                Code::Eq | Code::Ne => {
                    both(Float).or_else(|| both(Boolean)).or_else(|| both(Int))?;
                    ((if step.code == Code::Eq { Work::Eq } else { Work::Ne }, a, b), Boolean)
                }
                Code::Gt => (numbers().map(|()| (Work::Gt, a, b))?, Boolean),
                Code::Lt => (numbers().map(|()| (Work::Lt, a, b))?, Boolean),
                Code::Ge => (numbers().map(|()| (Work::Ge, a, b))?, Boolean),
                Code::Le => (numbers().map(|()| (Work::Le, a, b))?, Boolean),
                Code::And | Code::AndThen => (both(Boolean).map(|()| (Work::And, a, b))?, Boolean),
                Code::Or | Code::OrElse => (both(Boolean).map(|()| (Work::Or, a, b))?, Boolean),
                Code::Not if is(a) == Boolean => ((Work::Not, a, b), Boolean),
                Code::Neg if matches!(is(a), Float) => ((Work::Neg, a, b), Float),
                Code::Copy | Code::Assign if !matches!(is(a), Other | Unset) => ((Work::Copy, a, b), is(a)),
                Code::Load if !matches!(is(step.to), Other | Unset) => ((Work::Copy, step.to, 0), is(step.to)),
                // These are for parts that may be skipped, which is not worth it here.
                Code::Slot => {
                    inputs.push(Input { slot: step.b, to: start.len() as u32 });
                    start.push(0.0);
                    ((Work::Copy, start.len() as u32 - 1, 0), Float)
                }
                Code::Constant => {
                    let (value, of) = constant(program.constant(step.b))?;
                    start.push(value);
                    ((Work::Copy, start.len() as u32 - 1, 0), of)
                }
                Code::Call => match step.function.kind() {
                    Kind::Float(_) if is(a).is_number() => ((Work::Call, a, b), Float),
                    Kind::Test(_) if is(a).is_number() => ((Work::Test, a, b), Boolean),
                    Kind::Abs if is(a).is_number() => ((Work::Abs, a, b), is(a)),
                    _ => return None,
                },
                Code::CallTwo => match step.function.kind() {
                    Kind::Floats(_) => (numbers().map(|()| (Work::CallTwo, a, b))?, Float),
                    // An integer and a float that are equal give the float, which `min` does not know.
                    Kind::Min => (both(Float).map(|()| (Work::Min, a, b))?, Float),
                    Kind::Max => (both(Float).map(|()| (Work::Max, a, b))?, Float),
                    _ => return None,
                },
                Code::CallMany if step.function == Builtin::If => {
                    let [test, yes, no] = *program.many(*step) else { return None };
                    let of = is(yes).or(is(no));
                    if is(test) != Boolean || matches!(of, Other | Unset) {
                        return None;
                    }
                    types[to] = of;
                    steps.push(Step { no: no.try_into().ok()?, ..add(Work::If, test, yes) });
                    continue;
                }
                Code::IfFalse | Code::IfTrue | Code::Unless if is(a) == Boolean => {
                    let work = match step.code {
                        Code::IfFalse => Work::IfFalse,
                        Code::IfTrue => Work::IfTrue,
                        _ => Work::Unless,
                    };
                    let mut there = types.clone();
                    if work != Work::Unless {
                        there[to] = Boolean;
                    }
                    joins.push((b, there));
                    steps.push(add(work, a, b));
                    continue;
                }
                Code::Jump => {
                    joins.push((b, types.clone()));
                    steps.push(add(Work::Jump, a, b));
                    reached = false;
                    continue;
                }
                _ => return None,
            };
            // A variable keeps its type, which has to be certain.
            let keeps = types[to] == Unset || types[to] == of && matches!(of, Float | Int | Boolean);
            if step.code == Code::Assign && !program.setup().untyped && !keeps {
                return None;
            }
            steps.push(add(work, a, b));
            types[to] = of;
        }
        places.push(steps.len() as u32);
        for (target, there) in joins {
            debug_assert_eq!(target as usize, program.steps.len());
            types = types.iter().zip(&there).map(|(here, there)| if reached { here.or(*there) } else { *there }).collect();
            reached = true;
        }
        for step in &mut steps {
            if step.work.is_jump() {
                step.b = places[step.b as usize];
            }
        }
        if !types[program.result() as usize].is_number() {
            return None;
        }
        let few = (start.len() <= FEW).then(|| std::array::from_fn(|at| start.as_slice().get(at).copied().unwrap_or(0.0)));
        Some(Self { steps: steps.into(), start: start.into(), few, inputs: inputs.into(), end: program.result() })
    }

    /// Evaluate. There is a float for each slot that the expression reads.
    #[inline]
    pub(crate) fn run(&self, slots: &[f64]) -> f64 {
        match &self.few {
            Some(few) => self.steps(slots, Bank(*few)),
            None => self.run_large(slots),
        }
    }

    #[inline(never)]
    fn run_large(&self, slots: &[f64]) -> f64 {
        if self.start.len() > SOME {
            return self.steps(slots, self.start.to_vec());
        }
        let mut bank = [0.0; SOME];
        bank[..self.start.len()].copy_from_slice(&self.start);
        self.steps(slots, Bank(bank))
    }

    #[inline(always)]
    fn steps(&self, slots: &[f64], mut registers: impl Registers) -> f64 {
        for input in &self.inputs {
            registers.set(input.to, slots[input.slot as usize]);
        }
        let mut last = 0.0;
        let mut at = 0;
        while let Some(step) = self.steps.get(at) {
            at += 1;
            let (a, b) = (registers.get(step.a), registers.get(step.b));
            let yes = |yes: bool| yes as u8 as f64;
            last = match step.work {
                Work::Add => a + b,
                Work::Sub => a - b,
                Work::Mul => a * b,
                Work::Div => a / b,
                Work::LastAdd => last + b,
                Work::LastSub => last - b,
                Work::LastMul => last * b,
                Work::LastDiv => last / b,
                Work::SubLast => a - last,
                Work::DivLast => a / last,
                Work::Rem => a % b,
                Work::Pow => power(a, b),
                Work::Decimal => decimal::floats(operator(step.no).unwrap_or(Binary::DecimalAdd), a, b),
                Work::Neg => -a,
                Work::Eq => yes(a == b),
                Work::Ne => yes(a != b),
                Work::Gt => yes(a > b),
                Work::Lt => yes(a < b),
                Work::Ge => yes(a >= b),
                Work::Le => yes(a <= b),
                Work::And => a * b,
                Work::Or => yes(a + b != 0.0),
                Work::Not => 1.0 - a,
                Work::Copy => a,
                Work::Abs => a.abs(),
                Work::Min => a.min(b),
                Work::Max => a.max(b),
                Work::Call => match step.function.kind() {
                    Kind::Float(f) => f(a),
                    _ => a,
                },
                Work::Test => match step.function.kind() {
                    Kind::Test(f) => yes(f(a)),
                    _ => a,
                },
                Work::CallTwo => match step.function.kind() {
                    Kind::Floats(f) => f(a, b),
                    _ => a,
                },
                Work::If if a != 0.0 => b,
                Work::If => registers.get(step.no as u32),
                Work::IfFalse | Work::IfTrue | Work::Unless => {
                    if (a != 0.0) == (step.work == Work::IfTrue) {
                        at = step.b as usize;
                    }
                    if step.work == Work::Unless {
                        continue;
                    }
                    a
                }
                Work::Jump => {
                    at = step.b as usize;
                    continue;
                }
            };
            registers.set(step.to, last);
        }
        registers.get(self.end)
    }
}

/// The number or boolean of a cell as a float, unless a float cannot say it.
fn constant(cell: Cell) -> Option<(f64, Type)> {
    let int = cell.bits as i64;
    match cell.tag {
        Tag::Float => Some((f64::from_bits(cell.bits), Float)),
        Tag::Int if int.unsigned_abs() <= 1 << 53 => Some((int as f64, Int)),
        Tag::Boolean => Some((cell.bits as f64, Boolean)),
        _ => None,
    }
}

trait Registers {
    fn get(&self, at: u32) -> f64;
    fn set(&mut self, at: u32, value: f64);
}

/// As many registers as a power of two: see [`Few`](crate::cell::Few).
struct Bank<const N: usize>([f64; N]);

impl<const N: usize> Registers for Bank<N> {
    #[inline(always)]
    fn get(&self, at: u32) -> f64 {
        self.0[at as usize & (N - 1)]
    }
    #[inline(always)]
    fn set(&mut self, at: u32, value: f64) {
        self.0[at as usize & (N - 1)] = value;
    }
}

impl Registers for Vec<f64> {
    fn get(&self, at: u32) -> f64 {
        // A jump has the number of a step where others have a register.
        self.as_slice().get(at as usize).copied().unwrap_or(0.0)
    }
    fn set(&mut self, at: u32, value: f64) {
        self[at as usize] = value;
    }
}
