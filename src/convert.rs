//! Between values and the types of the caller's program.

use crate::check::Types;
use crate::error::{Error, Expected};
use crate::value::Value;
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

/// What can be the value of a variable, or what a function gives.
///
/// Numbers, booleans, text, lists of these and [`Value`] itself are. An integer that is too large for an
/// [`Int`](Value::Int) becomes a float, as it does when an expression writes it. `None` and `()` are
/// [`Empty`](Value::Empty).
///
/// Implement it for a type of your own to use it in a map of variables:
///
/// ```
/// use quickexpr::{ToValue, Value};
/// use std::collections::HashMap;
///
/// struct Cents(i64);
///
/// impl ToValue for Cents {
///     fn to_value(&self) -> Value<'_> {
///         Value::Float(self.0 as f64 / 100.0)
///     }
/// }
///
/// let prices = HashMap::from([("lamp", Cents(1250)), ("bulb", Cents(150))]);
/// assert_eq!(quickexpr::eval_with("lamp + 2 * bulb", &prices)?, Value::Float(15.5));
/// # Ok::<(), quickexpr::Error>(())
/// ```
pub trait ToValue {
    /// The value, which borrows its text where it can.
    fn to_value(&self) -> Value<'_>;

    /// The value on its own. Text that is owned is moved into it.
    fn into_value(self) -> Value<'static>
    where
        Self: Sized,
    {
        self.to_value().into_owned()
    }

    /// The types that the value can have, for [`Compiler::check`](crate::Compiler::check). A type of your own that says
    /// nothing can have any.
    fn gives() -> Types
    where
        Self: Sized,
    {
        Types::ANY
    }
}

/// What a value can be turned into: the arguments of a function that is made with
/// [`Function::typed`](crate::Function::typed).
///
/// A float takes an integer too, and an `Option` takes nothing, `()`. Anything else has to be of the type.
///
/// ```
/// use quickexpr::{Error, FromValue, Value};
///
/// struct Celsius(f64);
///
/// impl FromValue for Celsius {
///     fn from_value(value: &Value<'_>) -> Result<Self, Error> {
///         match value.as_number()? {
///             degrees if degrees >= -273.15 => Ok(Celsius(degrees)),
///             _ => Err("colder than there is".into()),
///         }
///     }
/// }
/// assert_eq!(Celsius::from_value(&Value::Int(21))?.0, 21.0);
/// # Ok::<(), Error>(())
/// ```
pub trait FromValue: Sized {
    /// Take the value, or say what was wanted.
    fn from_value(value: &Value<'_>) -> Result<Self, Error>;

    /// The types of value that it can be made from, for [`Compiler::check`](crate::Compiler::check). A type of your own
    /// that says nothing can take any.
    fn takes() -> Types {
        Types::ANY
    }
}

impl ToValue for Value<'_> {
    fn to_value(&self) -> Value<'_> {
        self.borrowed()
    }
    fn into_value(self) -> Value<'static> {
        self.into_owned()
    }
}

impl FromValue for Value<'static> {
    fn from_value(value: &Value<'_>) -> Result<Self, Error> {
        Ok(value.clone().into_owned())
    }
}

/// Types that are a value as they are.
macro_rules! plain {
    ($($type:ty: $variant:ident, $as:ident, $gives:ident, $takes:ident;)*) => {$(
        impl ToValue for $type {
            #[inline]
            fn to_value(&self) -> Value<'_> {
                Value::$variant(*self)
            }
            fn gives() -> Types {
                Types::$gives
            }
        }
        impl FromValue for $type {
            #[inline]
            fn from_value(value: &Value<'_>) -> Result<Self, Error> {
                value.$as()
            }
            fn takes() -> Types {
                Types::$takes
            }
        }
        impl TryFrom<Value<'_>> for $type {
            type Error = Error;
            fn try_from(value: Value<'_>) -> Result<Self, Error> {
                value.$as()
            }
        }
    )*};
}

plain! {
    i64: Int, as_int, INT, INT;
    f64: Float, as_number, FLOAT, NUMBER;
    bool: Boolean, as_bool, BOOLEAN, BOOLEAN;
}

/// The other integers.
macro_rules! integers {
    ($($type:ty)*) => {$(
        impl ToValue for $type {
            #[inline]
            fn to_value(&self) -> Value<'_> {
                match i64::try_from(*self) {
                    Ok(int) => Value::Int(int),
                    Err(_) => Value::Float(*self as f64),
                }
            }
            fn gives() -> Types {
                match i64::try_from(<$type>::MAX) {
                    Ok(_) => Types::INT,
                    Err(_) => Types::NUMBER,
                }
            }
        }
        impl FromValue for $type {
            fn from_value(value: &Value<'_>) -> Result<Self, Error> {
                let int = value.as_int()?;
                int.try_into().map_err(|_| concat!("the number does not fit into ", stringify!($type)).into())
            }
            fn takes() -> Types {
                Types::INT
            }
        }
    )*};
}

integers!(i8 i16 i32 i128 isize u8 u16 u32 u64 u128 usize);

impl ToValue for f32 {
    fn to_value(&self) -> Value<'_> {
        Value::Float((*self).into())
    }
    fn gives() -> Types {
        Types::FLOAT
    }
}

impl FromValue for f32 {
    fn from_value(value: &Value<'_>) -> Result<Self, Error> {
        Ok(value.as_number()? as f32)
    }
    fn takes() -> Types {
        Types::NUMBER
    }
}

impl ToValue for str {
    #[inline]
    fn to_value(&self) -> Value<'_> {
        self.into()
    }
}

impl ToValue for String {
    #[inline]
    fn to_value(&self) -> Value<'_> {
        self.as_str().into()
    }
    fn into_value(self) -> Value<'static> {
        self.into()
    }
    fn gives() -> Types {
        Types::STRING
    }
}

impl FromValue for String {
    fn from_value(value: &Value<'_>) -> Result<Self, Error> {
        value.as_str().map(str::to_string)
    }
    fn takes() -> Types {
        Types::STRING
    }
}

impl TryFrom<Value<'_>> for String {
    type Error = Error;
    fn try_from(value: Value<'_>) -> Result<Self, Error> {
        match value {
            Value::String(text) => Ok(text.into_owned()),
            other => Err(Error::expected(Expected::String, &other)),
        }
    }
}

impl<'a> TryFrom<Value<'a>> for Vec<Value<'a>> {
    type Error = Error;
    fn try_from(value: Value<'a>) -> Result<Self, Error> {
        match value {
            Value::Tuple(values) => Ok(values),
            other => Err(Error::expected(Expected::Tuple, &other)),
        }
    }
}

impl ToValue for Cow<'_, str> {
    fn to_value(&self) -> Value<'_> {
        self.as_ref().into()
    }
    fn into_value(self) -> Value<'static> {
        self.into_owned().into()
    }
    fn gives() -> Types {
        Types::STRING
    }
}

impl ToValue for char {
    fn to_value(&self) -> Value<'_> {
        self.to_string().into()
    }
    fn gives() -> Types {
        Types::STRING
    }
}

impl ToValue for () {
    fn to_value(&self) -> Value<'_> {
        Value::Empty
    }
    fn gives() -> Types {
        Types::EMPTY
    }
}

impl FromValue for () {
    fn from_value(value: &Value<'_>) -> Result<Self, Error> {
        value.as_empty()
    }
    fn takes() -> Types {
        Types::EMPTY
    }
}

impl<T: ToValue> ToValue for Option<T> {
    fn to_value(&self) -> Value<'_> {
        self.as_ref().map_or(Value::Empty, T::to_value)
    }
    fn into_value(self) -> Value<'static> {
        self.map_or(Value::Empty, T::into_value)
    }
    fn gives() -> Types {
        T::gives() | Types::EMPTY
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(value: &Value<'_>) -> Result<Self, Error> {
        match value {
            Value::Empty => Ok(None),
            value => T::from_value(value).map(Some),
        }
    }
    fn takes() -> Types {
        T::takes() | Types::EMPTY
    }
}

impl<T: ToValue> ToValue for [T] {
    fn to_value(&self) -> Value<'_> {
        Value::Tuple(self.iter().map(T::to_value).collect())
    }
}

impl<T: ToValue, const N: usize> ToValue for [T; N] {
    fn to_value(&self) -> Value<'_> {
        self.as_slice().to_value()
    }
    fn into_value(self) -> Value<'static> {
        Value::Tuple(self.into_iter().map(T::into_value).collect())
    }
    fn gives() -> Types {
        Types::TUPLE
    }
}

impl<T: ToValue> ToValue for Vec<T> {
    fn to_value(&self) -> Value<'_> {
        self.as_slice().to_value()
    }
    fn into_value(self) -> Value<'static> {
        Value::Tuple(self.into_iter().map(T::into_value).collect())
    }
    fn gives() -> Types {
        Types::TUPLE
    }
}

impl<T: FromValue> FromValue for Vec<T> {
    fn from_value(value: &Value<'_>) -> Result<Self, Error> {
        value.as_tuple()?.iter().map(T::from_value).collect()
    }
    fn takes() -> Types {
        Types::TUPLE
    }
}

/// What points to something that has a value.
macro_rules! pointers {
    ($($pointer:ty)*) => {$(
        impl<T: ToValue + ?Sized> ToValue for $pointer {
            #[inline]
            fn to_value(&self) -> Value<'_> {
                (**self).to_value()
            }
        }
    )*};
}

pointers!(Box<T> Rc<T> Arc<T>);

/// Each kind of reference by itself: only what has a size can say which types it gives.
macro_rules! references {
    ($(($($of:tt)*) $type:ty: $gives:expr;)*) => {$(
        impl<$($of)*> ToValue for &$type {
            #[inline]
            fn to_value(&self) -> Value<'_> {
                (**self).to_value()
            }
            fn gives() -> Types {
                $gives
            }
        }
    )*};
}

references! {
    (T: ToValue) T: T::gives();
    () str: Types::STRING;
    (T: ToValue) [T]: Types::TUPLE;
    () (dyn ToValue + '_): Types::ANY;
}

impl From<Vec<Value<'static>>> for Value<'static> {
    fn from(values: Vec<Value<'static>>) -> Self {
        Value::Tuple(values)
    }
}

impl From<()> for Value<'_> {
    fn from(_: ()) -> Self {
        Value::Empty
    }
}
