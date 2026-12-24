//! Evaluates the steps of [`Floats`] for many rows: each step for a block of rows at a time, which the processor
//! does several of at once.

use crate::builtin::Kind;
use crate::cell::power;
use crate::decimal;
use crate::floats::{Floats, Work};
use crate::program::operator;
use crate::token::Binary;

/// Rows of one block. A register for them is half a kilobyte, so that those of a formula stay in the nearest cache.
const ROWS: usize = 64;

type Lane = [f64; ROWS];

/// The value of a yes or no.
#[inline(always)]
fn yes(yes: bool) -> f64 {
    f64::from(u8::from(yes))
}

#[inline(always)]
fn one(to: &mut Lane, a: &Lane, f: impl Fn(f64) -> f64) {
    for (to, a) in to.iter_mut().zip(a) {
        *to = f(*a);
    }
}

#[inline(always)]
fn two(to: &mut Lane, a: &Lane, b: &Lane, f: impl Fn(f64, f64) -> f64) {
    for ((to, a), b) in to.iter_mut().zip(a).zip(b) {
        *to = f(*a, *b);
    }
}

impl Floats {
    /// Whether every row takes the same steps.
    pub(crate) fn is_even(&self) -> bool {
        !self.steps.iter().any(|step| step.work.is_jump())
    }

    /// Evaluate for each row of the columns, which are as long as `results`. There is one for each slot that is read.
    pub(crate) fn columns(&self, columns: &[&[f64]], results: &mut [f64]) {
        let mut registers: Vec<Box<Lane>> = self.start.iter().map(|start| Box::new([*start; ROWS])).collect();
        // What a step writes, which then changes places with the register that it is for.
        let mut to: Box<Lane> = Box::new([0.0; ROWS]);
        for (block, results) in results.chunks_mut(ROWS).enumerate() {
            let rows = results.len();
            for input in &self.inputs {
                let column = &columns[input.slot as usize][block * ROWS..][..rows];
                registers[input.to as usize][..rows].copy_from_slice(column);
            }
            // The register that the step before wrote.
            let mut last = 0;
            for step in &self.steps {
                let register = |at: u32| &*registers[at as usize];
                let to_ = &mut *to;
                let (a, b) = (step.a, step.b);
                match step.work {
                    Work::Add => two(to_, register(a), register(b), |a, b| a + b),
                    Work::Sub => two(to_, register(a), register(b), |a, b| a - b),
                    Work::Mul => two(to_, register(a), register(b), |a, b| a * b),
                    Work::Div => two(to_, register(a), register(b), |a, b| a / b),
                    Work::LastAdd => two(to_, register(last), register(b), |a, b| a + b),
                    Work::LastSub => two(to_, register(last), register(b), |a, b| a - b),
                    Work::LastMul => two(to_, register(last), register(b), |a, b| a * b),
                    Work::LastDiv => two(to_, register(last), register(b), |a, b| a / b),
                    Work::SubLast => two(to_, register(a), register(last), |a, b| a - b),
                    Work::DivLast => two(to_, register(a), register(last), |a, b| a / b),
                    Work::Rem => two(to_, register(a), register(b), |a, b| a % b),
                    // The square is one multiplication, unless that is not what `powf` gives.
                    Work::Pow => two(to_, register(a), register(b), power),
                    Work::Decimal => {
                        let operator = operator(step.no).unwrap_or(Binary::DecimalAdd);
                        two(to_, register(a), register(b), |a, b| decimal::floats(operator, a, b));
                    }
                    Work::Neg => one(to_, register(a), |a| -a),
                    Work::Eq => two(to_, register(a), register(b), |a, b| yes(a == b)),
                    Work::Ne => two(to_, register(a), register(b), |a, b| yes(a != b)),
                    Work::Gt => two(to_, register(a), register(b), |a, b| yes(a > b)),
                    Work::Lt => two(to_, register(a), register(b), |a, b| yes(a < b)),
                    Work::Ge => two(to_, register(a), register(b), |a, b| yes(a >= b)),
                    Work::Le => two(to_, register(a), register(b), |a, b| yes(a <= b)),
                    Work::And => two(to_, register(a), register(b), |a, b| a * b),
                    Work::Or => two(to_, register(a), register(b), |a, b| yes(a + b != 0.0)),
                    Work::Not => one(to_, register(a), |a| 1.0 - a),
                    Work::Copy => one(to_, register(a), |a| a),
                    Work::Abs => one(to_, register(a), f64::abs),
                    Work::Min => two(to_, register(a), register(b), f64::min),
                    Work::Max => two(to_, register(a), register(b), f64::max),
                    Work::Call => {
                        if let Kind::Float(f) = step.function.kind() {
                            one(to_, register(a), f);
                        }
                    }
                    Work::Test => {
                        if let Kind::Test(f) = step.function.kind() {
                            one(to_, register(a), |a| yes(f(a)));
                        }
                    }
                    Work::CallTwo => {
                        if let Kind::Floats(f) = step.function.kind() {
                            two(to_, register(a), register(b), f);
                        }
                    }
                    Work::If => {
                        let (test, no) = (register(a), register(step.no.into()));
                        two(to_, register(b), no, |yes, _| yes);
                        for ((to, test), no) in to_.iter_mut().zip(test).zip(no) {
                            *to = if *test != 0.0 { *to } else { *no };
                        }
                    }
                    // There are none: see `is_even`.
                    Work::IfFalse | Work::IfTrue | Work::Unless | Work::Jump => {}
                }
                std::mem::swap(&mut to, &mut registers[step.to as usize]);
                last = step.to;
            }
            results.copy_from_slice(&registers[self.end as usize][..rows]);
        }
    }
}
