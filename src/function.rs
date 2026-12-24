use crate::check::Types;
use crate::convert::{FromValue, ToValue};
use crate::error::Error;
use crate::value::Value;
use std::fmt;
use std::sync::Arc;

type Call = dyn Fn(&Value<'_>) -> Result<Value<'static>, Error> + Send + Sync;

/// A function written in Rust, for [`Compiler::functions`](crate::Compiler::functions).
///
/// ```
/// use quickexpr::{Compiler, Function, Value};
///
/// let functions = [Function::new("with_tax", |argument| {
///     let [price, rate] = argument.as_array()?;
///     Ok(Value::Float(price.as_number()? * (1.0 + rate.as_number()?)))
/// })];
/// let total = Compiler::new().functions(&functions).names(&["price"]).compile("with_tax(price, 0.5) + 1")?;
/// assert_eq!(total.eval(&[Value::Int(10)])?, Value::Float(16.0));
/// # Ok::<(), quickexpr::Error>(())
/// ```
#[derive(Clone)]
pub struct Function {
    name: Arc<str>,
    call: Arc<Call>,
    /// The types of its arguments, if they are known, and what it gives.
    takes: Option<Arc<[Types]>>,
    gives: Types,
}

impl Function {
    /// A function and the name that expressions call it by.
    ///
    /// It gets one value, as the functions of the language do: `f(x)` gives it `x`, `f(x, y)` a list of
    /// two, which [`Value::as_array`] takes apart, and `f()` gives it [`Value::Empty`]. For an error of
    /// its own it can return text: `Err("no such currency".into())`.
    ///
    /// It is called at every evaluation that reaches it, also when its argument is a constant.
    ///
    /// A function can be an expression too:
    ///
    /// ```
    /// use quickexpr::{Compiler, Function, Value};
    ///
    /// let square = Compiler::new().names(&["x"]).compile("x * x")?;
    /// let functions = [Function::new("square", move |x| square.eval(&[x.clone()]).map(Value::into_owned))];
    /// let sum = Compiler::new().functions(&functions).compile("square(3) + square(4)")?;
    /// assert_eq!(sum.eval(&[])?, Value::Int(25));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn new(name: impl Into<String>, call: impl Fn(&Value<'_>) -> Result<Value<'static>, Error> + Send + Sync + 'static) -> Self {
        Self { name: name.into().into(), call: Arc::new(call), takes: None, gives: Types::ANY }
    }

    /// A function of typed arguments, up to eight of them, and the name that expressions call it by.
    ///
    /// An argument of the wrong type, or one too many or too few, is an error of the evaluation. The types are
    /// those that are [`FromValue`](crate::FromValue), and `&str` and `&Value`, which copy nothing. A `Vec`
    /// as the only argument takes any number of them, from two on. The result is anything that is
    /// [`ToValue`](crate::ToValue), or a `Result` of it, whose error can be text.
    ///
    /// ```
    /// use quickexpr::{Compiler, Function};
    ///
    /// let functions = [
    ///     Function::typed("with_tax", |price: f64, rate: f64| price * (1.0 + rate)),
    ///     Function::typed("starts_with", |text: &str, start: &str| text.starts_with(start)),
    ///     Function::typed("mean", |numbers: Vec<f64>| numbers.iter().sum::<f64>() / numbers.len() as f64),
    ///     Function::typed("rate", |currency: &str| match currency {
    ///         "EUR" => Ok(1.25),
    ///         _ => Err("no such currency"),
    ///     }),
    /// ];
    /// let compiler = Compiler::new().functions(&functions);
    /// assert_eq!(compiler.compile("with_tax(10, 0.5) * rate \"EUR\"")?.eval(&[])?, 18.75.into());
    /// assert_eq!(compiler.compile("mean(1, 2, 6)")?.eval(&[])?, 3.0.into());
    ///
    /// let error = compiler.compile("starts_with(\"a\", 1)")?.eval(&[]).unwrap_err();
    /// assert_eq!(error.to_string(), "Expected a Value::String, but got Int(1).");
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn typed<Arguments>(name: impl Into<String>, call: impl TypedFunction<Arguments>) -> Self {
        let (takes, gives) = types_of(&call);
        Self { takes: Some(takes.into()), gives, ..Self::new(name, move |argument| call.call(argument)) }
    }

    /// The name that expressions call it by.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The types of its arguments, if it is a typed function.
    pub(crate) fn takes(&self) -> Option<&[Types]> {
        self.takes.as_deref()
    }

    pub(crate) fn gives(&self) -> Types {
        self.gives
    }

    pub(crate) fn call(&self, argument: &Value<'_>) -> Result<Value<'static>, Error> {
        (self.call)(argument)
    }
}

fn types_of<Arguments, F: TypedFunction<Arguments>>(_: &F) -> (Vec<Types>, Types) {
    (F::takes(), F::gives())
}

impl fmt::Debug for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Function").field(&self.name).finish()
    }
}

/// A function or closure that [`Function::typed`] takes. `Arguments` is a tuple of their types, which the
/// compiler finds.
pub trait TypedFunction<Arguments>: Send + Sync + 'static {
    /// Take the argument of a call apart, and call the function.
    fn call(&self, argument: &Value<'_>) -> Result<Value<'static>, Error>;
    /// The types that each argument can have.
    fn takes() -> Vec<Types>;
    /// The types that the result can have.
    fn gives() -> Types;
}

/// The type of an argument.
pub trait Argument {
    /// The same type, borrowed from a value.
    type Of<'v>;
    /// Take it from the value.
    fn of<'v>(value: &'v Value<'_>) -> Result<Self::Of<'v>, Error>;
    /// The types that it takes.
    fn takes() -> Types;
}

impl<T: FromValue> Argument for T {
    type Of<'v> = T;
    fn of<'v>(value: &'v Value<'_>) -> Result<T, Error> {
        T::from_value(value)
    }
    fn takes() -> Types {
        <T as FromValue>::takes()
    }
}

impl Argument for &'static str {
    type Of<'v> = &'v str;
    fn of<'v>(value: &'v Value<'_>) -> Result<&'v str, Error> {
        value.as_str()
    }
    fn takes() -> Types {
        Types::STRING
    }
}

impl Argument for &'static Value<'static> {
    type Of<'v> = &'v Value<'v>;
    fn of<'v>(value: &'v Value<'_>) -> Result<&'v Value<'v>, Error> {
        Ok(value)
    }
    fn takes() -> Types {
        Types::ANY
    }
}

/// What a function gives.
pub trait Outcome {
    /// The value, or the error.
    fn outcome(self) -> Result<Value<'static>, Error>;
    /// The types that the value can have.
    fn gives() -> Types;
}

impl<T: ToValue> Outcome for T {
    fn outcome(self) -> Result<Value<'static>, Error> {
        Ok(self.into_value())
    }
    fn gives() -> Types {
        <T as ToValue>::gives()
    }
}

impl<T: ToValue, E: Into<Error>> Outcome for Result<T, E> {
    fn outcome(self) -> Result<Value<'static>, Error> {
        self.map(T::into_value).map_err(E::into)
    }
    fn gives() -> Types {
        <T as ToValue>::gives()
    }
}

impl<F, R> TypedFunction<()> for F
where
    F: Fn() -> R + Send + Sync + 'static,
    R: Outcome,
{
    fn call(&self, argument: &Value<'_>) -> Result<Value<'static>, Error> {
        argument.as_empty()?;
        self().outcome()
    }
    fn takes() -> Vec<Types> {
        Vec::new()
    }
    fn gives() -> Types {
        R::gives()
    }
}

impl<F, R, A> TypedFunction<(A,)> for F
where
    F: Fn(A) -> R + for<'v> Fn(A::Of<'v>) -> R + Send + Sync + 'static,
    A: Argument,
    R: Outcome,
{
    fn call(&self, argument: &Value<'_>) -> Result<Value<'static>, Error> {
        self(A::of(argument)?).outcome()
    }
    fn takes() -> Vec<Types> {
        vec![A::takes()]
    }
    fn gives() -> Types {
        R::gives()
    }
}

macro_rules! typed {
    ($($type:ident $name:ident),*) => {
        impl<F, R, $($type),*> TypedFunction<($($type,)*)> for F
        where
            F: Fn($($type),*) -> R + for<'v> Fn($($type::Of<'v>),*) -> R + Send + Sync + 'static,
            $($type: Argument,)*
            R: Outcome,
        {
            fn call(&self, argument: &Value<'_>) -> Result<Value<'static>, Error> {
                let [$($name),*] = argument.as_array()?;
                self($($type::of($name)?),*).outcome()
            }
            fn takes() -> Vec<Types> {
                vec![$($type::takes()),*]
            }
            fn gives() -> Types {
                R::gives()
            }
        }
    };
}

typed!(A a, B b);
typed!(A a, B b, C c);
typed!(A a, B b, C c, D d);
typed!(A a, B b, C c, D d, E e);
typed!(A a, B b, C c, D d, E e, G g);
typed!(A a, B b, C c, D d, E e, G g, H h);
typed!(A a, B b, C c, D d, E e, G g, H h, I i);
