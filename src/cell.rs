//! What an evaluation works on: two machine words for any value, and the registers that hold them.

use crate::token::Binary;
use crate::tree::Unary;
use crate::value::Value;

/// What a [`Cell`] holds. A number is what comes before `Boolean`, a string or a list what comes after
/// `Empty`, and what comes from `Unset` on is no value yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Tag {
    Float,
    Int,
    Boolean,
    Empty,
    /// The string or the list in the slot of this number,
    Slot,
    /// in the constant,
    Constant,
    /// or that this evaluation made or was given, and keeps for the register of this number.
    Kept,
    /// Nothing yet: a variable before its first value.
    Unset,
    /// The same, but the evaluation's caller may have a value for it.
    Ask,
}

/// A value, or where it is. `Empty` has any bits. The payload of every type is in the same place, so that a cell stays in two
/// registers of the processor from one step to the next.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cell {
    pub tag: Tag,
    pub bits: u64,
}

impl Tag {
    /// The one with the number that the lowest three bits are. No constant has another.
    #[inline(always)]
    pub(crate) fn of(bits: u32) -> Self {
        match bits & 7 {
            0 => Tag::Float,
            1 => Tag::Int,
            2 => Tag::Boolean,
            3 => Tag::Empty,
            4 => Tag::Slot,
            5 => Tag::Constant,
            6 => Tag::Kept,
            _ => Tag::Unset,
        }
    }
}

impl Cell {
    pub(crate) const EMPTY: Cell = Cell { tag: Tag::Empty, bits: 0 };
    pub(crate) const UNSET: Cell = Cell { tag: Tag::Unset, bits: 0 };
    pub(crate) const ASK: Cell = Cell { tag: Tag::Ask, bits: 0 };

    #[inline(always)]
    pub(crate) fn float(v: f64) -> Self {
        Self { tag: Tag::Float, bits: v.to_bits() }
    }

    #[inline(always)]
    pub(crate) fn int(v: i64) -> Self {
        Self { tag: Tag::Int, bits: v as u64 }
    }

    #[inline(always)]
    pub(crate) fn boolean(v: bool) -> Self {
        Self { tag: Tag::Boolean, bits: v as u64 }
    }

    /// The cell of a value that is number `at` in the place that `tag` says.
    #[inline(always)]
    pub(crate) fn of(value: &Value<'_>, tag: Tag, at: usize) -> Self {
        // Numbers first and one by one, which takes no jump through a table.
        if let Value::Float(v) = value {
            return Self::float(*v);
        }
        if let Value::Int(v) = value {
            return Self::int(*v);
        }
        Self::of_other(value, tag, at)
    }

    #[inline(never)]
    fn of_other(value: &Value<'_>, tag: Tag, at: usize) -> Self {
        match value {
            Value::Float(v) => Self::float(*v),
            Value::Int(v) => Self::int(*v),
            Value::Boolean(v) => Self::boolean(*v),
            Value::Empty => Self::EMPTY,
            Value::String(_) | Value::Tuple(_) => Self { tag, bits: at as u64 },
        }
    }

    /// The value, unless it is a string or a list.
    #[inline(always)]
    pub(crate) fn scalar(self) -> Option<Value<'static>> {
        // One by one, as in `of`.
        if self.tag == Tag::Float {
            return Some(Value::Float(f64::from_bits(self.bits)));
        }
        if self.tag == Tag::Int {
            return Some(Value::Int(self.bits as i64));
        }
        if self.tag == Tag::Boolean {
            return Some(Value::Boolean(self.bits != 0));
        }
        (self.tag == Tag::Empty).then_some(Value::Empty)
    }

    #[inline(always)]
    pub(crate) fn is_number(self) -> bool {
        self.tag as u8 <= Tag::Int as u8
    }

    #[inline(always)]
    pub(crate) fn is_scalar(self) -> bool {
        self.tag as u8 <= Tag::Empty as u8
    }

    /// Whether there is a value.
    #[inline(always)]
    pub(crate) fn is_set(self) -> bool {
        (self.tag as u8) < Tag::Unset as u8
    }

    /// A number as a float.
    #[inline(always)]
    pub(crate) fn number(self) -> f64 {
        match self.tag {
            Tag::Float => f64::from_bits(self.bits),
            _ => self.bits as i64 as f64,
        }
    }
}

/// What `x.powf(y)` gives, in a third of the time for a square.
#[inline(always)]
pub(crate) fn power(x: f64, y: f64) -> f64 {
    if y == 2.0 {
        return square(x).unwrap_or_else(|| x.powf(y));
    }
    x.powf(y)
}

/// The square, if it is certain that `powf` gives the same. A product is the float next to the exact square,
/// and `powf` is a few hundredths of a step further off at most. So the two can only differ where the exact
/// square is about halfway between two floats.
#[inline]
fn square(x: f64) -> Option<f64> {
    let square = x * x;
    // Where nothing below overflows or is lost.
    if !(1e-140..1e140).contains(&square) {
        return None;
    }
    // What the product left out, exactly: the square of `high + low`, less the product.
    let high = f64::from_bits(x.to_bits() & !((1 << 27) - 1));
    let low = x - high;
    let left_out = ((high * high - square) + 2.0 * high * low) + low * low;
    // The step from the product to the next float.
    let step = f64::from_bits(square.to_bits() & (0x7ff << 52)) * f64::EPSILON;
    (left_out.abs() < 0.4 * step).then_some(square)
}

/// An operator on two numbers. Two integers give an integer, unless it does not fit.
#[inline(always)]
fn arithmetic(l: Cell, r: Cell, ints: impl Fn(i64, i64) -> Option<i64>, floats: impl Fn(f64, f64) -> f64) -> Option<Cell> {
    if l.tag == Tag::Float && r.tag == Tag::Float {
        return Some(Cell::float(floats(f64::from_bits(l.bits), f64::from_bits(r.bits))));
    }
    if l.tag == Tag::Int && r.tag == Tag::Int {
        return ints(l.bits as i64, r.bits as i64).map(Cell::int);
    }
    numbers(l, r, floats)
}

#[inline(always)]
fn numbers(l: Cell, r: Cell, floats: impl Fn(f64, f64) -> f64) -> Option<Cell> {
    (l.is_number() && r.is_number()).then(|| Cell::float(floats(l.number(), r.number())))
}

#[inline(always)]
fn compare(l: Cell, r: Cell, ints: impl Fn(i64, i64) -> bool, floats: impl Fn(f64, f64) -> bool) -> Option<Cell> {
    if l.tag == Tag::Int && r.tag == Tag::Int {
        return Some(Cell::boolean(ints(l.bits as i64, r.bits as i64)));
    }
    (l.is_number() && r.is_number()).then(|| Cell::boolean(floats(l.number(), r.number())))
}

/// Whether two values have the same type and are the same, unless they are strings or lists.
#[inline(always)]
fn equal(l: Cell, r: Cell) -> Option<bool> {
    if l.tag == Tag::Float && r.tag == Tag::Float {
        return Some(f64::from_bits(l.bits) == f64::from_bits(r.bits));
    }
    match l.is_scalar() || r.is_scalar() {
        true => Some(l.tag == r.tag && (l.bits == r.bits || l.tag == Tag::Empty)),
        false => None,
    }
}

#[inline(always)]
fn logic(l: Cell, r: Cell, bits: impl Fn(u64, u64) -> u64) -> Option<Cell> {
    (l.tag == Tag::Boolean && r.tag == Tag::Boolean).then(|| Cell { tag: Tag::Boolean, bits: bits(l.bits, r.bits) })
}

/// What an operator gives, unless it is an error or needs strings or lists. Where the operator is known when
/// this is compiled, only its line is left.
#[inline(always)]
pub(crate) fn binary(operator: Binary, l: Cell, r: Cell) -> Option<Cell> {
    match operator {
        Binary::Add => arithmetic(l, r, i64::checked_add, |l, r| l + r),
        Binary::Sub => arithmetic(l, r, i64::checked_sub, |l, r| l - r),
        Binary::Mul => arithmetic(l, r, i64::checked_mul, |l, r| l * r),
        Binary::Div => arithmetic(l, r, i64::checked_div, |l, r| l / r),
        Binary::Rem => arithmetic(l, r, i64::checked_rem, |l, r| l % r),
        Binary::FloatDiv => numbers(l, r, |l, r| l / r),
        Binary::Pow => numbers(l, r, power),
        Binary::Eq => equal(l, r).map(Cell::boolean),
        Binary::Ne => equal(l, r).map(|equal| Cell::boolean(!equal)),
        Binary::Gt => compare(l, r, |l, r| l > r, |l, r| l > r),
        Binary::Lt => compare(l, r, |l, r| l < r, |l, r| l < r),
        Binary::Ge => compare(l, r, |l, r| l >= r, |l, r| l >= r),
        Binary::Le => compare(l, r, |l, r| l <= r, |l, r| l <= r),
        Binary::And => logic(l, r, |l, r| l & r),
        Binary::Or => logic(l, r, |l, r| l | r),
        // The right does not matter, whatever it is, when the left decides.
        Binary::AndThen if l.tag == Tag::Boolean && l.bits == 0 => Some(l),
        Binary::OrElse if l.tag == Tag::Boolean && l.bits != 0 => Some(l),
        Binary::AndThen | Binary::OrElse => (l.tag == Tag::Boolean && r.tag == Tag::Boolean).then_some(r),
        _ => crate::decimal::cells(operator, l, r),
    }
}

/// What an operator gives, unless it is an error.
#[inline(always)]
pub(crate) fn unary(operator: Unary, v: Cell) -> Option<Cell> {
    match (operator, v.tag) {
        (Unary::Not, Tag::Boolean) => Some(Cell::boolean(v.bits == 0)),
        (Unary::Neg, Tag::Float) => Some(Cell::float(-f64::from_bits(v.bits))),
        (Unary::Neg, Tag::Int) => (v.bits as i64).checked_neg().map(Cell::int),
        _ => None,
    }
}

/// The registers of an evaluation.
pub(crate) trait Registers {
    fn get(&self, at: u32) -> Cell;
    fn set(&mut self, at: u32, cell: Cell);
    fn view(&mut self) -> View<'_>;
}

/// However many registers there are.
pub(crate) struct View<'r> {
    pub tags: &'r mut [Tag],
    pub bits: &'r mut [u64],
}

impl Registers for View<'_> {
    /// What is in a register. A number that is none, since a step has something else there, gives nothing.
    #[inline]
    fn get(&self, at: u32) -> Cell {
        match (self.tags.get(at as usize), self.bits.get(at as usize)) {
            (Some(tag), Some(bits)) => Cell { tag: *tag, bits: *bits },
            _ => Cell::UNSET,
        }
    }

    #[inline]
    fn set(&mut self, at: u32, cell: Cell) {
        (self.tags[at as usize], self.bits[at as usize]) = (cell.tag, cell.bits);
    }

    fn view(&mut self) -> View<'_> {
        View { tags: self.tags, bits: self.bits }
    }
}

/// A few registers, on the stack. There are as many as a power of two, and a number past the last one,
/// which there never is, would be another one instead of a check at each step.
#[derive(Debug)]
pub(crate) struct Few<const N: usize> {
    tags: [Tag; N],
    bits: [u64; N],
}

impl<const N: usize> Few<N> {
    #[inline(always)]
    pub(crate) fn new() -> Self {
        const { assert!(N.is_power_of_two()) };
        Self { tags: [Tag::Unset; N], bits: [0; N] }
    }
}

impl<const N: usize> Clone for Few<N> {
    #[inline(always)]
    fn clone(&self) -> Self {
        Self { tags: self.tags, bits: self.bits }
    }
}

impl<const N: usize> Registers for Few<N> {
    #[inline(always)]
    fn get(&self, at: u32) -> Cell {
        let at = at as usize & (N - 1);
        Cell { tag: self.tags[at], bits: self.bits[at] }
    }

    #[inline(always)]
    fn set(&mut self, at: u32, cell: Cell) {
        let at = at as usize & (N - 1);
        (self.tags[at], self.bits[at]) = (cell.tag, cell.bits);
    }

    #[inline(always)]
    fn view(&mut self) -> View<'_> {
        View { tags: &mut self.tags, bits: &mut self.bits }
    }
}
