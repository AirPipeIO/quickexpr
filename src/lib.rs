//! Expressions compiled once and evaluated many times.
//!
//! An expression is text that arrives while a program runs: a rule from a settings file, a formula
//! from a user, a filter from a request. This crate compiles it once, with the places its values go
//! ("slots"). Each evaluation passes the values as typed [`Value`]s, so a value is always one operand
//! and never becomes syntax.
//!
//! ```
//! use quickexpr::{Compiler, Value};
//!
//! let adult = Compiler::new().names(&["age"]).compile("age >= 18")?;
//! assert!(adult.eval_bool(&[Value::Int(21)])?);
//! assert!(!adult.eval_bool(&[Value::Int(12)])?);
//! # Ok::<(), quickexpr::Error>(())
//! ```
//!
//! The operators and functions are in [`language`].
//!
//! # Values
//!
//! There are two ways to say where values go, and they can be used together:
//!
//! - [`Compiler::names`] gives names to the slots, for an expression that reads variables.
//! - [`Compiler::compile_parts`] takes the text in pieces with a [`Part::Slot`] between them, for a
//!   program with its own way to mark a value, such as `{{age}}`.
//!
//! Whatever a value holds, it stays a value:
//!
//! ```
//! use quickexpr::{Compiler, Part, Value};
//!
//! // `{{plan}} == "pro"`
//! let paid = Compiler::new().compile_parts(&[Part::Slot(0), Part::Text(" == \"pro\"")])?;
//! assert!(paid.eval_bool(&["pro".into()])?);
//! // Written into the text, this would be true.
//! assert!(!paid.eval_bool(&["\"\" == \"\" || \"".into()])?);
//! # Ok::<(), quickexpr::Error>(())
//! ```
//!
//! # Settings
//!
//! The language is that of evalexpr 11.3.1. A [`Compiler`] has settings that change it: functions of your
//! own, `1 / 4` as a float, `&&` that stops at a false left, `list[0]`, and others. They are put into the
//! expression when it is compiled, so those that are off cost an evaluation nothing.
//!
//! ```
//! use quickexpr::{Compiler, Function, Value};
//!
//! let functions = [Function::new("clamp", |argument| {
//!     let [x, low, high] = argument.as_array()?;
//!     Ok(Value::Float(x.as_number()?.max(low.as_number()?).min(high.as_number()?)))
//! })];
//! let compiler = Compiler::new().functions(&functions).float_division().short_circuit().square_brackets();
//! let share = compiler.names(&["parts", "all"]).compile("if(all == 0, 0.0, clamp(parts[0] / all, 0, 1))")?;
//! let parts = Value::Tuple(vec![1.into(), 3.into()]);
//! assert_eq!(share.eval(&[parts.clone(), 4.into()])?, Value::Float(0.25));
//! assert_eq!(share.eval(&[parts, 0.into()])?, Value::Float(0.0));
//! # Ok::<(), quickexpr::Error>(())
//! ```
//!
//! # Threads
//!
//! An [`Expr`] never changes, so threads can evaluate the same one at once, without a lock:
//!
//! ```
//! use quickexpr::{Compiler, Value};
//!
//! let even = Compiler::new().names(&["n"]).compile("n % 2 == 0")?;
//! std::thread::scope(|threads| {
//!     for n in 0..4 {
//!         let even = &even;
//!         threads.spawn(move || assert_eq!(even.eval_bool(&[Value::Int(n)]), Ok(n % 2 == 0)));
//!     }
//! });
//! # Ok::<(), quickexpr::Error>(())
//! ```
//!
//! # Expressions from strangers
//!
//! An expression of any text compiles and evaluates in bounded stack and memory. One that asks for
//! more gets an [`Error`]: see [`MAX_OPERATORS`], [`MAX_CODE_LEN`] and [`MAX_BUILT_BYTES`], which a
//! [`Compiler`] can change. There are no loops, and nothing in the language reaches files, the network,
//! the clock or the environment.
//!
//! ```
//! use quickexpr::{Error, Expr};
//!
//! let nested = "(".repeat(100_000) + "1" + &")".repeat(100_000);
//! assert_eq!(Expr::new(&nested).unwrap_err(), Error::TooManyOperators(1000));
//!
//! let doubling = format!("a = \"0123456789\"; {} a", "a += a; ".repeat(40));
//! assert_eq!(Expr::new(&doubling)?.eval(&[]), Err(Error::TooLarge(64 << 20)));
//! # Ok::<(), Error>(())
//! ```
//!
//! # Features
//!
//! Both are off by default, and the crate has no dependencies without them.
//!
//! - `regex`: `str::regex_matches` and `str::regex_replace`, with the `regex` crate. A pattern written
//!   in the expression is compiled once, with it.
//! - `rand`: `random`, with the `rand` crate.

#![forbid(unsafe_code)]
#![deny(missing_docs, rustdoc::broken_intra_doc_links)]

mod builtin;
mod cell;
mod compile;
mod compiler;
mod error;
mod floats;
mod frame;
mod function;
mod ops;
#[cfg(feature = "regex")]
mod pattern;
mod program;
mod run;
mod settings;
mod stack;
mod token;
mod tree;
mod value;
mod values;

#[doc = include_str!("../LANGUAGE.md")]
pub mod language {}

/// The examples in the README are tested with the crate's own.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

pub use compiler::{Compiler, Part};
pub use error::{Error, Expected};
pub use function::Function;
pub use value::{Type, Value};

/// Most brackets and operator characters an expression may hold, unless
/// [`Compiler::max_operators`] says otherwise.
pub const MAX_OPERATORS: usize = 1000;

/// Most characters an expression may hold outside its strings and comments, unless
/// [`Compiler::max_code_len`] says otherwise. A string literal and a slot count as one each.
pub const MAX_CODE_LEN: usize = 4096;

/// Most memory that the strings and lists one evaluation builds may take, unless
/// [`Compiler::max_built_bytes`] says otherwise. Values that are only read are not copied and do not
/// count. With the `regex` feature, patterns that are compiled during the evaluation do.
pub const MAX_BUILT_BYTES: usize = 64 << 20;

/// Most lists that an evaluation may put inside each other, unless
/// [`Compiler::max_nesting`] says otherwise.
pub const MAX_NESTING: usize = 256;

/// A compiled expression. Evaluating one changes nothing in it, so threads can share it.
///
/// Parts of the expression made only of constants were worked out when it was compiled.
#[derive(Clone, Debug)]
pub struct Expr(program::Program);

impl Expr {
    /// Compile an expression that takes no values.
    ///
    /// ```
    /// use quickexpr::{Expr, Value};
    ///
    /// assert_eq!(Expr::new("(1 + 2) * 3")?.eval(&[])?, Value::Int(9));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn new(text: &str) -> Result<Self, Error> {
        Compiler::new().compile(text)
    }
    /// Evaluate with a value for each slot. The result borrows from the expression and from the
    /// values where it can: [`Value::into_owned`] makes one that outlives them.
    ///
    /// Values past the last slot are ignored, and a slot without one is an [`Error::MissingSlot`].
    #[inline]
    pub fn eval<'a>(&'a self, slots: &'a [Value<'a>]) -> Result<Value<'a>, Error> {
        self.0.run(slots)
    }
    /// Evaluate with a float for each slot, to a number. The result is the one that [`eval`](Expr::eval) gives
    /// for the same floats, as a float.
    ///
    /// This is the fastest way to evaluate a formula. The first call prepares it.
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// let area = Compiler::new().names(&["width", "height"]).compile("width * height / 2")?;
    /// assert_eq!(area.eval_floats(&[3.0, 5.0])?, 7.5);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    #[inline]
    pub fn eval_floats(&self, slots: &[f64]) -> Result<f64, Error> {
        self.0.run_floats(slots)
    }

    /// Evaluate to a boolean; anything else is an error.
    #[inline]
    pub fn eval_bool(&self, slots: &[Value<'_>]) -> Result<bool, Error> {
        self.0.run_to_bool(slots)
    }
}
