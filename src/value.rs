use crate::error::{Error, Expected};
use std::borrow::Cow;
use std::fmt;

/// A value: a literal, a slot's value, or a result.
///
/// Strings are borrowed where they can be, so passing one to an evaluation does not copy it.
/// `==` compares the type too, as it does in the language: `Int(1)` is not `Float(1.0)`.
///
/// ```
/// use quickexpr::Value;
///
/// assert_eq!(Value::from("pro").as_str(), Ok("pro"));
/// assert_eq!(Value::from(3).as_number(), Ok(3.0));
/// assert_eq!(Value::Tuple(vec![1.into(), "a".into()]).to_string(), "(1, \"a\")");
/// ```
#[derive(PartialEq)]
pub enum Value<'a> {
    /// Text.
    String(Cow<'a, str>),
    /// A 64-bit float.
    Float(f64),
    /// A signed 64-bit integer.
    Int(i64),
    /// `true` or `false`.
    Boolean(bool),
    /// A list, of any types.
    Tuple(Vec<Value<'a>>),
    /// Nothing: `()`, and what an assignment gives.
    Empty,
}

/// The type of a [`Value`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// [`Value::String`]
    String,
    /// [`Value::Float`]
    Float,
    /// [`Value::Int`]
    Int,
    /// [`Value::Boolean`]
    Boolean,
    /// [`Value::Tuple`]
    Tuple,
    /// [`Value::Empty`]
    Empty,
}

impl<'a> Value<'a> {
    /// Which type it is.
    pub fn type_of(&self) -> Type {
        match self {
            Value::String(_) => Type::String,
            Value::Float(_) => Type::Float,
            Value::Int(_) => Type::Int,
            Value::Boolean(_) => Type::Boolean,
            Value::Tuple(_) => Type::Tuple,
            Value::Empty => Type::Empty,
        }
    }

    /// The text of a string; anything else is an error.
    #[inline]
    pub fn as_str(&self) -> Result<&str, Error> {
        match self {
            Value::String(s) => Ok(s),
            v => Err(Error::expected(Expected::String, v)),
        }
    }

    /// An integer; anything else is an error, a float too.
    #[inline]
    pub fn as_int(&self) -> Result<i64, Error> {
        match self {
            Value::Int(i) => Ok(*i),
            v => Err(Error::expected(Expected::Int, v)),
        }
    }

    /// A float; anything else is an error, an integer too. See [`as_number`](Self::as_number).
    #[inline]
    pub fn as_float(&self) -> Result<f64, Error> {
        match self {
            Value::Float(f) => Ok(*f),
            v => Err(Error::expected(Expected::Float, v)),
        }
    }

    /// A float, or an integer as a float; anything else is an error.
    #[inline]
    pub fn as_number(&self) -> Result<f64, Error> {
        match self {
            Value::Float(f) => Ok(*f),
            Value::Int(i) => Ok(*i as f64),
            v => Err(Error::expected(Expected::Number, v)),
        }
    }

    /// A boolean; anything else is an error. No other type counts as true or false.
    #[inline]
    pub fn as_bool(&self) -> Result<bool, Error> {
        match self {
            Value::Boolean(b) => Ok(*b),
            v => Err(Error::expected(Expected::Boolean, v)),
        }
    }

    /// The values of a list; anything else is an error.
    #[inline]
    pub fn as_tuple(&self) -> Result<&[Value<'a>], Error> {
        match self {
            Value::Tuple(t) => Ok(t),
            v => Err(Error::expected(Expected::Tuple, v)),
        }
    }

    /// The values of a list that has exactly this many; anything else is an error.
    ///
    /// ```
    /// use quickexpr::Value;
    ///
    /// let point = Value::Tuple(vec![3.into(), 4.into()]);
    /// let [x, y] = point.as_array()?;
    /// assert_eq!(x.as_int()? + y.as_int()?, 7);
    /// assert!(point.as_array::<3>().is_err());
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    #[inline]
    pub fn as_array<const N: usize>(&self) -> Result<&[Value<'a>; N], Error> {
        let n = N.min(u8::MAX as usize) as u8;
        let takes = Expected::TupleOf { min: n, max: n };
        self.as_tuple()?.try_into().map_err(|_| Error::expected(takes, self))
    }

    /// Nothing; anything else is an error.
    #[inline]
    pub fn as_empty(&self) -> Result<(), Error> {
        match self {
            Value::Empty => Ok(()),
            v => Err(Error::expected(Expected::Empty, v)),
        }
    }

    /// The value as text, as `str::from` gives it: a string is itself, and has no quotes as it has when it is
    /// displayed.
    ///
    /// ```
    /// use quickexpr::Value;
    ///
    /// let name = Value::from("Ada");
    /// assert_eq!((name.to_text(), name.to_string()), ("Ada".into(), "\"Ada\"".into()));
    /// assert_eq!(Value::Float(0.5).to_text(), "0.5");
    /// ```
    pub fn to_text(&self) -> Cow<'_, str> {
        match self {
            Value::String(text) => Cow::Borrowed(text),
            other => Cow::Owned(other.to_string()),
        }
    }

    /// The same value, holding copies of any text it borrowed.
    pub fn into_owned(self) -> Value<'static> {
        let mut cut = Vec::new();
        let value = self.own(LEVELS, &mut cut);
        match cut.is_empty() {
            true => value,
            false => own_deep(value, cut),
        }
    }

    /// [`Value::into_owned`] for so many levels of lists. The lists in the last go into `cut`, and empty ones take their
    /// places.
    fn own(self, levels: usize, cut: &mut Vec<Vec<Value<'a>>>) -> Value<'static> {
        match self {
            Value::String(s) => Value::String(Cow::Owned(s.into_owned())),
            Value::Tuple(t) => match levels.checked_sub(1) {
                // This takes no memory: the values stay where they are.
                Some(levels) => Value::Tuple(t.into_iter().map(|value| value.own(levels, cut)).collect()),
                None => {
                    cut.push(t);
                    Value::Tuple(Vec::new())
                }
            },
            v => v.scalar(),
        }
    }

    /// Put lists into the places that [`Value::own`] left for them.
    fn fill(&mut self, levels: usize, lists: &mut impl Iterator<Item = Value<'static>>) {
        let Value::Tuple(t) = self else { return };
        match levels.checked_sub(1) {
            Some(levels) => t.iter_mut().for_each(|value| value.fill(levels, lists)),
            None => *self = lists.next().unwrap_or(Value::Empty),
        }
    }

    /// The same value, borrowing its text from this one.
    #[inline]
    pub(crate) fn borrowed(&'a self) -> Value<'a> {
        match self {
            Value::String(s) => Value::String(Cow::Borrowed(s)),
            Value::Tuple(t) => copy(t, |value| value.borrowed()),
            v => v.scalar(),
        }
    }

    /// The same value, if it is no string and no list.
    #[inline]
    fn scalar(&self) -> Value<'static> {
        match self {
            Value::Float(f) => Value::Float(*f),
            Value::Int(i) => Value::Int(*i),
            Value::Boolean(b) => Value::Boolean(*b),
            _ => Value::Empty,
        }
    }

    /// The bytes a clone of this value allocates.
    #[inline]
    pub(crate) fn clone_size(&self) -> usize {
        match self {
            Value::String(Cow::Owned(s)) => s.len(),
            Value::Tuple(t) => list_size(t, |s| if let Cow::Owned(s) = s { s.len() } else { 0 }),
            _ => 0,
        }
    }

    /// The bytes this value takes with all that it borrows.
    #[inline]
    pub(crate) fn size(&self) -> usize {
        match self {
            Value::String(s) => s.len(),
            Value::Tuple(t) => list_size(t, |s| s.len()),
            _ => 0,
        }
    }

    /// Whether two values are of the same type and the same. This is `==`, but does not recurse.
    #[inline]
    pub(crate) fn is(&self, other: &Value<'_>) -> bool {
        match (self, other) {
            (Value::String(l), Value::String(r)) => l == r,
            (Value::Float(l), Value::Float(r)) => l == r,
            (Value::Int(l), Value::Int(r)) => l == r,
            (Value::Boolean(l), Value::Boolean(r)) => l == r,
            (Value::Empty, Value::Empty) => true,
            (Value::Tuple(l), Value::Tuple(r)) => are(l, r),
            _ => false,
        }
    }

    /// The text of the value inside a string: a string as it is, anything else as displayed.
    pub(crate) fn into_text(self) -> Cow<'a, str> {
        match self {
            Value::String(s) => s,
            v => Cow::Owned(v.to_string()),
        }
    }
}

/// Whether any value of a list is a list. What follows does not recurse, since that would take stack for each
/// list inside another. There is a way without memory of its own for lists that have none.
fn has_list(list: &[Value<'_>]) -> bool {
    list.iter().any(|value| matches!(value, Value::Tuple(_)))
}

/// As many lists inside each other as recursion is certain to have the stack for.
const LEVELS: usize = 32;

/// The rest of [`Value::into_owned`]: `top` has empty lists in the places of those in `cut`.
fn own_deep(mut top: Value<'static>, mut cut: Vec<Vec<Value<'_>>>) -> Value<'static> {
    // Each list, and where those that were cut out of it begin. They come after all that were there before.
    let mut made = Vec::new();
    while let Some(list) = cut.get_mut(made.len()).map(std::mem::take) {
        let inner = cut.len();
        made.push((Value::Tuple(list).own(LEVELS, &mut cut), inner));
    }
    // So the last ones have none cut out, and each is whole before it goes into another.
    for at in (0..made.len()).rev() {
        let (outer, rest) = made.split_at_mut(at + 1);
        if let Some((value, inner)) = outer.last_mut() {
            let lists = rest.iter_mut().skip(*inner - at - 1);
            value.fill(LEVELS, &mut lists.map(|(list, _)| std::mem::replace(list, Value::Empty)));
        }
    }
    top.fill(LEVELS, &mut made.into_iter().map(|(list, _)| list));
    top
}

/// A copy of a list, its values made by `copy_one`, which is only given lists that have none in them.
fn copy<'v, 's, 'b>(list: &'v [Value<'s>], copy_one: impl Fn(&'v Value<'s>) -> Value<'b>) -> Value<'b> {
    if !has_list(list) {
        return Value::Tuple(list.iter().map(copy_one).collect());
    }
    let mut open = vec![(list.iter(), Vec::with_capacity(list.len()))];
    loop {
        let Some((rest, made)) = open.last_mut() else { return Value::Empty };
        match rest.next() {
            Some(Value::Tuple(inner)) if has_list(inner) => open.push((inner.iter(), Vec::with_capacity(inner.len()))),
            Some(value) => made.push(copy_one(value)),
            None => {
                let made = open.pop().map_or(Value::Empty, |(_, made)| Value::Tuple(made));
                match open.last_mut() {
                    Some((_, outer)) => outer.push(made),
                    None => return made,
                }
            }
        }
    }
}

fn list_size(list: &[Value<'_>], text: impl Fn(&Cow<'_, str>) -> usize) -> usize {
    let mut size = std::mem::size_of_val(list);
    let mut open = Vec::new();
    let mut rest = list.iter();
    loop {
        match rest.next() {
            Some(Value::String(s)) => size = size.saturating_add(text(s)),
            Some(Value::Tuple(inner)) => {
                size = size.saturating_add(std::mem::size_of_val(inner.as_slice()));
                open.push(std::mem::replace(&mut rest, inner.iter()));
            }
            Some(_) => {}
            None => match open.pop() {
                Some(outer) => rest = outer,
                None => return size,
            },
        }
    }
}

/// Whether two lists have the same values.
fn are(l: &[Value<'_>], r: &[Value<'_>]) -> bool {
    if l.len() != r.len() {
        return false;
    }
    let mut open = Vec::new();
    let mut rest = l.iter().zip(r);
    loop {
        match rest.next() {
            Some((Value::Tuple(l), Value::Tuple(r))) => {
                if l.len() != r.len() {
                    return false;
                }
                open.push(std::mem::replace(&mut rest, l.iter().zip(r)));
            }
            Some((l, r)) if l.is(r) => {}
            Some(_) => return false,
            None => match open.pop() {
                Some(outer) => rest = outer,
                None => return true,
            },
        }
    }
}

/// Whether a list with these values puts more than `most` lists inside each other.
pub(crate) fn nests(values: &[Value<'_>], most: usize) -> bool {
    if most == 0 || !has_list(values) {
        return most == 0;
    }
    // The lists that are looked into, one inside the other.
    let mut lists = vec![values.iter()];
    while let Some(list) = lists.last_mut() {
        match list.find(|value| matches!(value, Value::Tuple(_))) {
            Some(Value::Tuple(inner)) if lists.len() < most => lists.push(inner.iter()),
            Some(_) => return true,
            None => drop(lists.pop()),
        }
    }
    false
}

/// Write a list and those in it.
fn write_list<'v>(
    f: &mut fmt::Formatter<'_>,
    list: &'v [Value<'v>],
    [open, close]: [&str; 2],
    one: impl Fn(&Value<'v>, &mut fmt::Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
    f.write_str(open)?;
    let mut lists = Vec::new();
    let (mut rest, mut first) = (list.iter(), true);
    loop {
        let Some(value) = rest.next() else {
            f.write_str(close)?;
            match lists.pop() {
                Some(outer) => (rest, first) = (outer, false),
                None => return Ok(()),
            }
            continue;
        };
        if !std::mem::replace(&mut first, false) {
            f.write_str(", ")?;
        }
        match value {
            Value::Tuple(inner) => {
                f.write_str(open)?;
                lists.push(std::mem::replace(&mut rest, inner.iter()));
                first = true;
            }
            value => one(value, f)?,
        }
    }
}

impl Clone for Value<'_> {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Value::String(s) => Value::String(s.clone()),
            Value::Tuple(t) => copy(t, Value::clone),
            v => v.scalar(),
        }
    }
}

/// As the language writes values, except that quotes inside a string are not escaped.
impl fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::String(s) => write!(f, "\"{s}\""),
            Value::Float(v) => write!(f, "{v}"),
            Value::Int(v) => write!(f, "{v}"),
            Value::Boolean(v) => write!(f, "{v}"),
            Value::Tuple(t) => write_list(f, t, ["(", ")"], |value, f| write!(f, "{value}")),
            Value::Empty => f.write_str("()"),
        }
    }
}

/// As it is written in Rust. Of many lists inside each other, `{:#?}` puts no more than some on lines of their
/// own.
impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const SOME: usize = 32;
        match self {
            Value::String(v) => f.debug_tuple("String").field(v).finish(),
            Value::Float(v) => f.debug_tuple("Float").field(v).finish(),
            Value::Int(v) => f.debug_tuple("Int").field(v).finish(),
            Value::Boolean(v) => f.debug_tuple("Boolean").field(v).finish(),
            Value::Tuple(t) if nests(t, SOME) => write_list(f, t, ["Tuple([", "])"], |value, f| write!(f, "{value:?}")),
            Value::Tuple(t) => f.debug_tuple("Tuple").field(t).finish(),
            Value::Empty => f.write_str("Empty"),
        }
    }
}

impl<'a> From<&'a str> for Value<'a> {
    fn from(s: &'a str) -> Self {
        Value::String(Cow::Borrowed(s))
    }
}
impl From<String> for Value<'_> {
    fn from(s: String) -> Self {
        Value::String(Cow::Owned(s))
    }
}
impl From<i64> for Value<'_> {
    fn from(i: i64) -> Self {
        Value::Int(i)
    }
}
impl From<f64> for Value<'_> {
    fn from(f: f64) -> Self {
        Value::Float(f)
    }
}
impl From<bool> for Value<'_> {
    fn from(b: bool) -> Self {
        Value::Boolean(b)
    }
}
