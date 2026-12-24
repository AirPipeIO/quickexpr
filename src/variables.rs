use crate::convert::ToValue;
use crate::error::Error;
use crate::source::{Source, Store};
use crate::value::Value;
use std::collections::{btree_map, BTreeMap};
use std::ops::Index;

/// Names and their values, in the order of the names. An evaluation can read them with
/// [`Expr::eval_with`](crate::Expr::eval_with), and change them with [`Expr::eval_mut`](crate::Expr::eval_mut).
///
/// ```
/// use quickexpr::{Value, Variables};
///
/// let mut variables = Variables::from([("price", 12.5), ("qty", 3.0)]);
/// variables.insert("currency", "EUR");
///
/// quickexpr::eval_mut("total = price * qty; label = str::from(total) + \" \" + currency", &mut variables)?;
/// assert_eq!(variables["total"], Value::Float(37.5));
/// assert_eq!(variables["label"].as_str()?, "37.5 EUR");
/// # Ok::<(), quickexpr::Error>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variables {
    map: BTreeMap<Box<str>, Value<'static>>,
}

impl Variables {
    /// None yet.
    pub const fn new() -> Self {
        Self { map: BTreeMap::new() }
    }

    /// The value of a name.
    pub fn get(&self, name: &str) -> Option<&Value<'static>> {
        self.map.get(name)
    }

    /// Give a name a value, and get the one it had. The value can be of another type than that one.
    pub fn insert(&mut self, name: impl AsRef<str> + Into<Box<str>>, value: impl ToValue) -> Option<Value<'static>> {
        let value = value.into_value();
        match self.map.get_mut(name.as_ref()) {
            Some(place) => Some(std::mem::replace(place, value)),
            None => self.map.insert(name.into(), value),
        }
    }

    /// Take a name and its value away.
    pub fn remove(&mut self, name: &str) -> Option<Value<'static>> {
        self.map.remove(name)
    }

    /// Take all away.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The names and their values.
    pub fn iter(&self) -> Iter<'_> {
        Iter(self.map.iter())
    }
}

/// The names and values of [`Variables`], from [`Variables::iter`].
#[derive(Clone, Debug)]
pub struct Iter<'v>(btree_map::Iter<'v, Box<str>, Value<'static>>);

impl<'v> Iterator for Iter<'v> {
    type Item = (&'v str, &'v Value<'static>);
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(name, value)| (&**name, value))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for Iter<'_> {}

/// The names and values that were in [`Variables`].
#[derive(Debug)]
pub struct IntoIter(btree_map::IntoIter<Box<str>, Value<'static>>);

impl Iterator for IntoIter {
    type Item = (String, Value<'static>);
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(name, value)| (name.into(), value))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for IntoIter {}

impl<'v> IntoIterator for &'v Variables {
    type Item = (&'v str, &'v Value<'static>);
    type IntoIter = Iter<'v>;
    fn into_iter(self) -> Iter<'v> {
        self.iter()
    }
}

impl IntoIterator for Variables {
    type Item = (String, Value<'static>);
    type IntoIter = IntoIter;
    fn into_iter(self) -> IntoIter {
        IntoIter(self.map.into_iter())
    }
}

/// The value of a name that is there. Panics if it is not, as a map does.
impl Index<&str> for Variables {
    type Output = Value<'static>;
    fn index(&self, name: &str) -> &Value<'static> {
        &self.map[name]
    }
}

impl<K: AsRef<str> + Into<Box<str>>, V: ToValue> Extend<(K, V)> for Variables {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, pairs: I) {
        for (name, value) in pairs {
            self.insert(name, value);
        }
    }
}

impl<K: AsRef<str> + Into<Box<str>>, V: ToValue> FromIterator<(K, V)> for Variables {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(pairs: I) -> Self {
        let mut variables = Self::new();
        variables.extend(pairs);
        variables
    }
}

impl<K: AsRef<str> + Into<Box<str>>, V: ToValue, const N: usize> From<[(K, V); N]> for Variables {
    fn from(pairs: [(K, V); N]) -> Self {
        pairs.into_iter().collect()
    }
}

impl Source for Variables {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(self.map.get(name).map(Value::borrowed))
    }
}

impl Store for Variables {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        self.insert(name, value);
        Ok(())
    }
    fn is_plain(&self) -> bool {
        true
    }
}
