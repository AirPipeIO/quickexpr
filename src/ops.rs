//! The operators and functions as far as they are about values and nothing else.

use crate::builtin::{Builtin, Kind};
use crate::cell::{Cell, Tag};
use crate::error::{Error, Expected};
use crate::members::Members;
use crate::token::Binary;
use crate::value::{Type, Value};
use crate::values::{spare, Values};
use std::borrow::Cow;
use std::cmp::Ordering;

/// An assignment gives a variable no value of another type than it has.
pub(crate) fn keeps_type(old: Type, value: &Value<'_>) -> Result<(), Error> {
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

pub(crate) fn is_number(v: &Value<'_>) -> bool {
    matches!(v, Value::Int(_) | Value::Float(_))
}

/// Compare two strings; anything else is `None`.
pub(crate) fn compare(operator: Binary, l: &Value<'_>, r: &Value<'_>) -> Option<bool> {
    let (Value::String(l), Value::String(r)) = (l, r) else { return None };
    match (operator, l.cmp(r)) {
        (Binary::Gt, order) => Some(order == Ordering::Greater),
        (Binary::Lt, order) => Some(order == Ordering::Less),
        (Binary::Ge, order) => Some(order != Ordering::Less),
        (Binary::Le, order) => Some(order != Ordering::Greater),
        _ => None,
    }
}

/// The first of two operands that is neither a number nor a string.
fn neither(l: &Value<'_>, r: &Value<'_>) -> Option<Error> {
    let bad = [l, r].into_iter().find(|v| !is_number(v) && !matches!(v, Value::String(_)))?;
    Some(Error::expected(Expected::NumberOrString, bad))
}

/// Why an operator does not take these two values, or what it gives does not fit.
#[cold]
pub(crate) fn refused(operator: Binary, l: &Value<'_>, r: &Value<'_>) -> Error {
    let arithmetic = |sign: char| match (l, r) {
        (Value::Int(left), Value::Int(right)) => Error::Arithmetic { operator: sign, left: *left, right: *right },
        _ => wrong(Expected::Number, is_number, l, r),
    };
    match operator.plain() {
        Binary::Add if !(is_number(l) && is_number(r)) => not_added(l, r),
        Binary::Add => arithmetic('+'),
        Binary::Sub => arithmetic('-'),
        Binary::Mul => arithmetic('*'),
        Binary::Div => arithmetic('/'),
        Binary::Rem => arithmetic('%'),
        Binary::FloatDiv | Binary::Pow => wrong(Expected::Number, is_number, l, r),
        Binary::And | Binary::Or | Binary::AndThen | Binary::OrElse => {
            wrong(Expected::Boolean, |v| matches!(v, Value::Boolean(_)), l, r)
        }
        _ => not_compared(l, r),
    }
}

/// The error of the first of two operands that is not what was expected.
fn wrong(expected: Expected, is: impl Fn(&Value<'_>) -> bool, l: &Value<'_>, r: &Value<'_>) -> Error {
    Error::expected(expected, if is(l) { r } else { l })
}

fn not_added(l: &Value<'_>, r: &Value<'_>) -> Error {
    neither(l, r).unwrap_or(Error::MixedTypes(l.type_of(), r.type_of()))
}

fn not_compared(l: &Value<'_>, r: &Value<'_>) -> Error {
    neither(l, r).unwrap_or_else(|| Error::expected(Expected::Number, if is_number(l) { r } else { l }))
}

/// The smallest or largest of some numbers.
pub(crate) struct Extreme {
    function: Kind,
    int: Option<i64>,
    float: Option<f64>,
}

impl Extreme {
    /// evalexpr 11.3.1 starts from the largest integer (for `max`, the smallest) as if it were in the list,
    /// and gives that one for `min(1e19, 2e19)` and for an empty list.
    pub(crate) fn new(function: Kind) -> Self {
        let int = match function {
            Kind::IntegerMin => Some(i64::MAX),
            Kind::IntegerMax => Some(i64::MIN),
            _ => None,
        };
        Self { function, int, float: None }
    }

    fn is_smallest(&self) -> bool {
        matches!(self.function, Kind::Min | Kind::IntegerMin)
    }

    /// Count a number in.
    pub(crate) fn add(&mut self, cell: Cell, values: Values<'_, '_>) -> Result<(), Error> {
        if !cell.is_number() {
            return Err(Error::expected(Expected::Number, values.get(cell, &mut spare())));
        }
        let smallest = self.is_smallest();
        match cell.tag {
            Tag::Int => {
                let v = cell.bits as i64;
                self.int = Some(self.int.map_or(v, |int| if smallest { int.min(v) } else { int.max(v) }));
            }
            _ => {
                let v = cell.number();
                self.float = Some(self.float.map_or(v, |float| if smallest { float.min(v) } else { float.max(v) }));
            }
        }
        Ok(())
    }

    /// An integer and a float that are equal give the float, and `nan` only comes of nothing else.
    pub(crate) fn end(self) -> Result<Cell, Error> {
        match (self.int, self.float) {
            (Some(int), Some(float)) => {
                let of_int = float.is_nan() || if self.is_smallest() { (int as f64) < float } else { (int as f64) > float };
                Ok(if of_int { Cell::int(int) } else { Cell::float(float) })
            }
            (Some(int), None) => Ok(Cell::int(int)),
            (None, Some(float)) => Ok(Cell::float(float)),
            (None, None) => Err(Error::expected(Expected::FilledTuple, &Value::Tuple(Vec::new()))),
        }
    }
}

fn scalar<'v, 'a>(v: &'v Value<'a>) -> Result<&'v Value<'a>, Error> {
    match v {
        Value::Tuple(_) | Value::Empty => Err(Error::expected(Expected::Scalar, v)),
        v => Ok(v),
    }
}

pub(crate) fn contains(list: &Value<'_>, value: &Value<'_>) -> Result<bool, Error> {
    let list = list.as_tuple()?;
    let value = scalar(value)?;
    Ok(list.iter().any(|v| v.is(value)))
}

/// Whether any of some values is in a list, which may come with a way to find its members.
pub(crate) fn contains_any(list: &Value<'_>, values: &Value<'_>, members: Option<(&[Value<'_>], &Members)>) -> Result<bool, Error> {
    let list = list.as_tuple()?;
    let has = |value: &Value<'_>| match members {
        Some((list, members)) => members.has(list, value),
        None => list.iter().any(|v| v.is(value)),
    };
    let mut found = false;
    for value in values.as_tuple()? {
        let value = scalar(value)?;
        found = found || has(value);
    }
    Ok(found)
}

/// The bytes a substring covers, by its first byte and the one after its last, or by those characters. The caller still
/// has to check that they cut no character.
pub(crate) fn substring(
    text: &Value<'_>,
    start: &Value<'_>,
    end: Option<&Value<'_>>,
    characters: bool,
) -> Result<std::ops::Range<usize>, Error> {
    let index = |v: &Value<'_>| usize::try_from(v.as_int()?).map_err(|_| Error::OutOfBounds);
    let text = text.as_str()?;
    let (start, end) = (index(start)?, end.map(index).transpose()?);
    if !characters {
        return Ok(start..end.unwrap_or(text.len()));
    }
    // The end of the text is a place too.
    let places = || text.char_indices().map(|(at, _)| at).chain([text.len()]);
    let start = places().nth(start).ok_or(Error::OutOfBounds)?;
    let end = end.map_or(Some(text.len()), |end| places().nth(end)).ok_or(Error::OutOfBounds)?;
    Ok(start..end)
}

/// A part of a text, which may cut no character.
pub(crate) fn slice<'a>(text: Cow<'a, str>, range: std::ops::Range<usize>) -> Result<Value<'a>, Error> {
    match text {
        Cow::Borrowed(text) => text.get(range).map(Value::from),
        Cow::Owned(text) => text.get(range).map(|part| part.to_string().into()),
    }
    .ok_or(Error::OutOfBounds)
}

/// Whether a text in lower case, or in upper case, is another text.
pub(crate) fn case_is(function: Builtin, text: &str, other: &str) -> bool {
    let lower = function == Builtin::Lowercase;
    if text.is_ascii() {
        let change = |c: &u8| if lower { c.to_ascii_lowercase() } else { c.to_ascii_uppercase() };
        return text.len() == other.len() && text.bytes().map(|c| change(&c)).eq(other.bytes());
    }
    other == if lower { text.to_lowercase() } else { text.to_uppercase() }
}
