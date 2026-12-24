//! Where an evaluation gets the values of names, and puts them.

use crate::convert::ToValue;
use crate::error::Error;
use crate::frame::{Assigned, Host, Keeps};
use crate::value::{Type, Value};
use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasher, Hash};

/// Where an evaluation finds the values of names, for [`Expr::eval_with`](crate::Expr::eval_with).
///
/// [`Variables`](crate::Variables) is one, and so are maps, lists of pairs, and closures that take a name and
/// give an `Option`. Two of them together are one that looks in the first and then in the second:
///
/// ```
/// use quickexpr::Value;
///
/// let order = [("price", 12.5), ("qty", 3.0)];
/// let shipping = |name: &str| (name == "shipping").then_some(4);
/// let total = quickexpr::eval_with("price * qty + shipping", &(&order, &shipping))?;
/// assert_eq!(total, Value::Float(41.5));
/// # Ok::<(), quickexpr::Error>(())
/// ```
///
/// Only names that the evaluation reaches are looked up. Implement it for a type of your own to give it
/// functions as well, or to fail with an error of your own:
///
/// ```
/// use quickexpr::{Error, Source, ToValue, Value};
///
/// struct Sheet {
///     cells: Vec<(String, f64)>,
/// }
///
/// impl Source for Sheet {
///     fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
///         Ok(self.cells.iter().find(|(cell, _)| cell == name).map(|(_, number)| number.to_value()))
///     }
///
///     fn call(&self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'_>>, Error> {
///         match name {
///             "sum" => argument.as_tuple()?.iter().map(Value::as_number).sum::<Result<f64, _>>().map(|sum| Some(sum.into())),
///             _ => Ok(None),
///         }
///     }
/// }
///
/// let sheet = Sheet { cells: vec![("A1".into(), 2.0), ("A2".into(), 3.0)] };
/// assert_eq!(quickexpr::eval_with("sum(A1, A2, 5) / 2", &sheet)?, Value::Float(5.0));
/// # Ok::<(), Error>(())
/// ```
pub trait Source {
    /// The value of a name, or `None` if it has none.
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error>;

    /// Call a function, or give `None` if there is none of this name.
    ///
    /// The argument is one value: a list if the call has more than one. Only names that are no function of the
    /// language and none of [`Compiler::functions`](crate::Compiler::functions) get here. See
    /// [`Compiler::builtins`](crate::Compiler::builtins) for a way to take one of the language's place.
    fn call(&self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'_>>, Error> {
        let _ = (name, argument);
        Ok(None)
    }
}

/// Where an evaluation puts what is assigned, for [`Expr::eval_mut`](crate::Expr::eval_mut).
///
/// [`Variables`](crate::Variables) is one, and so are maps from text to [`Value`].
pub trait Store: Source {
    /// Give a name a value. That it keeps its type was seen to before, unless the compiler has
    /// [`untyped_variables`](crate::Compiler::untyped_variables).
    ///
    /// The evaluation reads this name again, and any other that it reads after this, so it sees what became of them.
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error>;

    /// Whether every name can be set, and gives the value it was given last. Then an evaluation need not copy what
    /// it reads, and sets each name once, at its end or at its error.
    fn is_plain(&self) -> bool {
        false
    }
}

/// No names.
impl Source for () {
    fn get(&self, _: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(None)
    }
}

/// A closure that gives a value for a name.
impl<F: Fn(&str) -> Option<V>, V: ToValue> Source for F {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(self(name).map(V::into_value))
    }
}

/// The first, and what is not there from the second.
impl<A: Source + ?Sized, B: Source + ?Sized> Source for (&A, &B) {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        match self.0.get(name)? {
            None => self.1.get(name),
            found => Ok(found),
        }
    }
    fn call(&self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'_>>, Error> {
        match self.0.call(name, argument)? {
            None => self.1.call(name, argument),
            found => Ok(found),
        }
    }
}

/// Pairs of a name and a value. Of two with one name, the first.
impl<K: AsRef<str>, V: ToValue> Source for [(K, V)] {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(self.iter().find(|(key, _)| key.as_ref() == name).map(|(_, value)| value.to_value()))
    }
}

impl<K: AsRef<str>, V: ToValue, const N: usize> Source for [(K, V); N] {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Source::get(self.as_slice(), name)
    }
}

impl<K: AsRef<str>, V: ToValue> Source for Vec<(K, V)> {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Source::get(self.as_slice(), name)
    }
}

impl<K: Borrow<str> + Hash + Eq, V: ToValue, S: BuildHasher> Source for HashMap<K, V, S> {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(HashMap::get(self, name).map(V::to_value))
    }
}

impl<K: Borrow<str> + Ord, V: ToValue> Source for BTreeMap<K, V> {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(BTreeMap::get(self, name).map(V::to_value))
    }
}

impl<K: Borrow<str> + Hash + Eq + for<'n> From<&'n str>, S: BuildHasher> Store for HashMap<K, Value<'static>, S> {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        match self.get_mut(name) {
            Some(place) => *place = value,
            None => drop(self.insert(name.into(), value)),
        }
        Ok(())
    }
    fn is_plain(&self) -> bool {
        true
    }
}

impl<K: Borrow<str> + Ord + for<'n> From<&'n str>> Store for BTreeMap<K, Value<'static>> {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        match self.get_mut(name) {
            Some(place) => *place = value,
            None => drop(self.insert(name.into(), value)),
        }
        Ok(())
    }
    fn is_plain(&self) -> bool {
        true
    }
}

/// An evaluation's view of a source.
pub(crate) struct Reader<'a, S: ?Sized>(pub &'a S);

impl<'a, S: Source + ?Sized> Host<'a> for Reader<'a, S> {
    fn get(&mut self, name: &str) -> Result<Option<Value<'a>>, Error> {
        self.0.get(name)
    }
    fn set(&mut self, _: &str, _: Value<'static>) -> Result<(), Error> {
        Ok(())
    }
    fn keeps(&self) -> Keeps {
        Keeps::Nothing
    }
    fn call(&mut self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'a>>, Error> {
        self.0.call(name, argument)
    }
}

/// An evaluation's view of a store that is changed when the evaluation is over.
pub(crate) struct Collector<'a, S: ?Sized> {
    pub store: &'a S,
    /// Most expressions assign to one variable. The others are in a list, which takes memory of its own.
    pub first: Option<(Assigned, Value<'a>)>,
    pub more: Vec<(Assigned, Value<'a>)>,
}

impl<'a, S: Store + ?Sized> Host<'a> for Collector<'a, S> {
    fn get(&mut self, name: &str) -> Result<Option<Value<'a>>, Error> {
        self.store.get(name)
    }
    fn set(&mut self, _: &str, _: Value<'static>) -> Result<(), Error> {
        Ok(())
    }
    fn keeps(&self) -> Keeps {
        Keeps::AtEnd
    }
    fn hand_over(&mut self, variable: Assigned, value: Value<'a>) {
        match self.first {
            None => self.first = Some((variable, value)),
            Some(_) => self.more.push((variable, value)),
        }
    }
    fn call(&mut self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'a>>, Error> {
        self.store.call(name, argument)
    }
}

/// An evaluation's view of a store, which it can change. So it gets copies.
pub(crate) struct Writer<'s, S: ?Sized>(pub &'s mut S);

impl<'a, S: Store + ?Sized> Host<'a> for Writer<'_, S> {
    fn get(&mut self, name: &str) -> Result<Option<Value<'a>>, Error> {
        Ok(self.0.get(name)?.map(Value::into_owned))
    }
    fn type_of(&mut self, name: &str) -> Result<Option<Type>, Error> {
        Ok(self.0.get(name)?.map(|value| value.type_of()))
    }
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        self.0.set(name, value)
    }
    fn keeps(&self) -> Keeps {
        Keeps::AtOnce
    }
    fn call(&mut self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'a>>, Error> {
        Ok(self.0.call(name, argument)?.map(Value::into_owned))
    }
}
