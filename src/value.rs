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
#[derive(Clone, Debug, PartialEq)]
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

    /// The same value, holding copies of any text it borrowed.
    pub fn into_owned(self) -> Value<'static> {
        match self {
            Value::String(s) => Value::String(Cow::Owned(s.into_owned())),
            Value::Float(f) => Value::Float(f),
            Value::Int(i) => Value::Int(i),
            Value::Boolean(b) => Value::Boolean(b),
            Value::Tuple(t) => Value::Tuple(t.into_iter().map(Value::into_owned).collect()),
            Value::Empty => Value::Empty,
        }
    }

    /// The same value, borrowing its text from this one.
    #[inline]
    pub(crate) fn borrowed(&'a self) -> Value<'a> {
        match self {
            Value::String(s) => Value::String(Cow::Borrowed(s)),
            Value::Float(f) => Value::Float(*f),
            Value::Int(i) => Value::Int(*i),
            Value::Boolean(b) => Value::Boolean(*b),
            Value::Tuple(t) => Value::Tuple(t.iter().map(Value::borrowed).collect()),
            Value::Empty => Value::Empty,
        }
    }

    /// The bytes a clone of this value allocates.
    pub(crate) fn clone_size(&self) -> usize {
        match self {
            Value::String(Cow::Owned(s)) => s.len(),
            Value::Tuple(t) => t.iter().fold(std::mem::size_of_val(t.as_slice()), |n, v| n.saturating_add(v.clone_size())),
            _ => 0,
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

/// As the language writes values, except that quotes inside a string are not escaped.
impl fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::String(s) => write!(f, "\"{s}\""),
            Value::Float(v) => write!(f, "{v}"),
            Value::Int(v) => write!(f, "{v}"),
            Value::Boolean(v) => write!(f, "{v}"),
            Value::Tuple(t) => {
                f.write_str("(")?;
                for (i, v) in t.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{v}")?;
                }
                f.write_str(")")
            }
            Value::Empty => f.write_str("()"),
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
