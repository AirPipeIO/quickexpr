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
        Self { name: name.into().into(), call: Arc::new(call) }
    }

    /// The name that expressions call it by.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn call(&self, argument: &Value<'_>) -> Result<Value<'static>, Error> {
        (self.call)(argument)
    }
}

impl fmt::Debug for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Function").field(&self.name).finish()
    }
}
