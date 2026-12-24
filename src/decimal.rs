//! Arithmetic on floats that gives what paper gives: see [`Compiler::decimal`](crate::Compiler::decimal).
//!
//! A float that somebody wrote as `0.1` is the nearest there is to a tenth, and not a tenth. So the operands are
//! taken as the decimal numbers they were written as, which is certain up to 15 digits, the result is worked out in
//! integers, and the float nearest to it is what the operation gives.

use crate::cell::{power, Cell, Tag};
use crate::token::Binary;

/// Up to here a power of ten is a float exactly.
const PLACES: usize = 22;

const TENS: [f64; PLACES + 1] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// `digits / 10^places`, with no more than 15 digits and [`PLACES`] places.
#[derive(Clone, Copy)]
struct Decimal {
    digits: i64,
    places: u32,
}

impl Decimal {
    /// The decimal number of up to 15 digits that this float is the nearest to. There is one at most. None for zero,
    /// which has a sign.
    fn of(float: f64) -> Option<Self> {
        for (places, ten) in (0..).zip(TENS) {
            let digits = (float * ten).round();
            // Also ends at `inf` and `nan`.
            if !(digits.abs() < 1e15) {
                return None;
            }
            // Both are exact, so this is the float nearest to the decimal number.
            if digits != 0.0 && digits / ten == float {
                return Some(Self { digits: digits as i64, places });
            }
        }
        None
    }

    /// The digits with more places.
    fn with_places(self, places: u32) -> i128 {
        i128::from(self.digits) * ten(places - self.places)
    }
}

/// Up to `10^38`.
fn ten(exponent: u32) -> i128 {
    10i128.pow(exponent)
}

/// A float that is this integer, if there is one.
fn exact(n: i128) -> Option<f64> {
    let float = n as f64;
    (float as i128 == n).then_some(float)
}

/// The float nearest to `n / 10^places`.
fn nearest(n: i128, places: u32) -> f64 {
    match (exact(n), TENS.get(places as usize)) {
        // One division of two exact floats is rounded once.
        (Some(n), Some(ten)) => n / ten,
        _ => read(n, places),
    }
}

/// The same for any number of digits.
#[cold]
fn read(n: i128, places: u32) -> f64 {
    let mut text = Text::new();
    text.integer(n);
    text.exponent(-i64::from(places))
}

/// The float nearest to `n / by`. Neither is over `10^37`.
fn quotient(n: i128, by: i128) -> f64 {
    match (exact(n), exact(by)) {
        (Some(n), Some(by)) => n / by,
        _ => divide(n, by),
    }
}

/// The same by hand, to 60 digits. The quotient of two such integers is never so near to the middle of two floats
/// that more digits would be needed to see on which side it is.
#[cold]
fn divide(n: i128, by: i128) -> f64 {
    let negative = (n < 0) != (by < 0);
    let (n, by) = (n.abs(), by.abs());
    let mut text = Text::new();
    if negative {
        text.push(b'-');
    }
    text.integer(n / by);
    let mut rest = n % by;
    let (mut places, mut digits) = (0, u32::from(n >= by));
    while rest != 0 && digits < 60 {
        rest *= 10;
        let digit = (rest / by) as u8;
        rest %= by;
        text.push(b'0' + digit);
        places += 1;
        digits += u32::from(digits > 0 || digit > 0);
    }
    // More digits follow.
    if rest != 0 {
        text.push(b'1');
        places += 1;
    }
    text.exponent(-places)
}

/// A number as text, on the stack.
struct Text {
    bytes: [u8; Self::MOST],
    len: usize,
}

impl Text {
    /// A sign, 38 digits, then 37 zeros, 60 digits and one more, and an exponent.
    const MOST: usize = 160;

    fn new() -> Self {
        Self { bytes: [0; Self::MOST], len: 0 }
    }

    fn push(&mut self, byte: u8) {
        if let Some(place) = self.bytes.get_mut(self.len) {
            *place = byte;
            self.len += 1;
        }
    }

    fn integer(&mut self, n: i128) {
        use std::fmt::Write;
        let _ = write!(self, "{n}");
    }

    /// The number, times ten to the power of this.
    fn exponent(mut self, exponent: i64) -> f64 {
        use std::fmt::Write;
        let _ = write!(self, "e{exponent}");
        std::str::from_utf8(&self.bytes[..self.len]).ok().and_then(|text| text.parse().ok()).unwrap_or(f64::NAN)
    }
}

impl std::fmt::Write for Text {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        text.bytes().for_each(|byte| self.push(byte));
        Ok(())
    }
}

/// What an operator gives for two floats that are decimal numbers.
fn decimal(operator: Binary, l: f64, r: f64) -> Option<f64> {
    let l = Decimal::of(l)?;
    if operator == Binary::DecimalPow {
        return raise(l, r);
    }
    let r = Decimal::of(r)?;
    let places = l.places.max(r.places);
    Some(match operator {
        Binary::DecimalMul => nearest(i128::from(l.digits) * i128::from(r.digits), l.places + r.places),
        Binary::DecimalDiv | Binary::DecimalFloatDiv => {
            // Only the places that one has more than the other count.
            let least = l.places.min(r.places);
            quotient(i128::from(l.digits) * ten(r.places - least), i128::from(r.digits) * ten(l.places - least))
        }
        _ => {
            let (l, r) = (l.with_places(places), r.with_places(places));
            match operator {
                Binary::DecimalAdd => nearest(l + r, places),
                Binary::DecimalSub => nearest(l - r, places),
                // The sign of nothing is that of the first operand.
                Binary::DecimalRem if l % r == 0 && l < 0 => -0.0,
                Binary::DecimalRem => nearest(l % r, places),
                _ => return None,
            }
        }
    })
}

/// A power with an integer that is small enough to be worked out.
fn raise(base: Decimal, exponent: f64) -> Option<f64> {
    let n = exponent as i32;
    if f64::from(n) != exponent {
        return None;
    }
    let times = n.unsigned_abs();
    let (digits, places) = (i128::from(base.digits).checked_pow(times)?, base.places.checked_mul(times)?);
    if n >= 0 {
        return Some(nearest(digits, places));
    }
    (places <= 37 && digits.unsigned_abs() <= ten(37).unsigned_abs()).then(|| quotient(ten(places), digits))
}

/// What an operator gives for two floats, as decimal numbers if they are ones.
#[inline(never)]
pub(crate) fn floats(operator: Binary, l: f64, r: f64) -> f64 {
    decimal(operator, l, r).unwrap_or_else(|| match operator {
        Binary::DecimalAdd => l + r,
        Binary::DecimalSub => l - r,
        Binary::DecimalMul => l * r,
        Binary::DecimalRem => l % r,
        Binary::DecimalPow => power(l, r),
        _ => l / r,
    })
}

/// What an operator gives for two cells, unless it is an error or they are no numbers. Two integers give an integer
/// as before.
#[inline(never)]
pub(crate) fn cells(operator: Binary, l: Cell, r: Cell) -> Option<Cell> {
    let ints = l.tag == Tag::Int && r.tag == Tag::Int;
    if ints && !matches!(operator, Binary::DecimalPow | Binary::DecimalFloatDiv) {
        return crate::cell::binary(operator.plain(), l, r);
    }
    (l.is_number() && r.is_number()).then(|| Cell::float(floats(operator, l.number(), r.number())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What long division gives, digit by digit, against the float nearest to the exact quotient.
    #[test]
    fn division_by_hand_is_the_division() {
        let mut n = 1u64;
        for _ in 0..20_000 {
            // Two of 53 bits, which a float has exactly.
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let (a, b) = ((n >> 11) as i128, (n.rotate_left(23) >> 20) as i128 + 1);
            assert_eq!(divide(a, b), a as f64 / b as f64, "{a} / {b}");
            assert_eq!(divide(-a, b), -(a as f64) / b as f64, "-{a} / {b}");
            assert_eq!(read(a, 9), a as f64 / 1e9, "{a} / 1e9");
        }
    }
}
