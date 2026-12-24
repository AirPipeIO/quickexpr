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
//! There are three ways to say where values go, and they can be used together:
//!
//! - [`Compiler::names`] gives names to the slots, for an expression that reads variables. Each evaluation passes the
//!   values in that order. This is the fastest.
//! - [`Expr::eval_with`] asks a [`Source`] for the names that the expression has, for a program that does not know them
//!   beforehand. [`Expr::eval_mut`] keeps what the expression assigns, too.
//! - [`Compiler::compile_parts`] takes the text in pieces with a [`Part::Slot`] between them, for a
//!   program with its own way to mark a value, such as `{{age}}`.
//!
//! For formulas over floats there are [`Expr::eval_floats`] and, for many rows at once, [`Expr::eval_columns`].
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
//! The language is that of evalexpr 11. A [`Compiler`] has settings that change it: functions of your
//! own, `1 / 4` as a float, `&&` that stops at a false left, `list[0]`, and others. They are put into the
//! expression when it is compiled, so those that are off cost an evaluation nothing.
//! [`Compiler::evalexpr_11`] gives the answers of evalexpr 11 also where this crate has others on purpose.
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
//! more gets an [`Error`]: see [`MAX_OPERATORS`], [`MAX_CODE_LEN`], [`MAX_NESTING`] and [`MAX_BUILT_BYTES`], which a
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
//! All are off by default, and the crate has no dependencies without them.
//!
//! - `regex`: `str::regex_matches` and `str::regex_replace`, with the `regex` crate. A pattern written
//!   in the expression is compiled once, with it.
//! - `rand`: `random`, with the `rand` crate.
//! - `serde`: an [`Expr`], a [`Value`] and [`Variables`] can be read and written, and
//!   `Variables::from_serialize` makes variables of the fields of any struct.

#![forbid(unsafe_code)]
#![deny(missing_docs, rustdoc::broken_intra_doc_links)]

mod builtin;
mod cell;
mod check;
mod columns;
mod compile;
mod compiler;
mod convert;
mod decimal;
mod direct;
mod error;
mod floats;
mod frame;
mod function;
mod identifier;
mod members;
mod ops;
#[cfg(feature = "regex")]
mod pattern;
mod program;
mod run;
#[cfg(feature = "serde")]
mod serde;
mod settings;
mod source;
mod stack;
mod syntax;
#[cfg(test)]
#[path = "../tests/common/times.rs"]
mod times;
mod token;
mod tree;
mod value;
mod values;
mod variables;

#[doc = include_str!("../LANGUAGE.md")]
pub mod language {}

/// The examples in the README are tested with the crate's own.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

/// And those in the guide for programs that use evalexpr.
#[cfg(doctest)]
#[doc = include_str!("../MIGRATING.md")]
struct Migrating;

pub use check::Types;
pub use compiler::{Compiler, Part};
pub use convert::{FromValue, ToValue};
pub use error::{Error, Expected};
pub use function::{Function, TypedFunction};
pub use identifier::{Identifier, Role};
pub use source::{Source, Store};
pub use syntax::{Syntax, Term, TermKind};
pub use value::{Type, Value};
pub use variables::Variables;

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

use frame::Assigned;
use source::{Collector, Reader, Writer};

/// Compile and evaluate an expression once. For one that is evaluated more often keep the [`Expr`].
///
/// ```
/// assert_eq!(quickexpr::eval("(1 + 2) * 3")?.as_int()?, 9);
/// # Ok::<(), quickexpr::Error>(())
/// ```
pub fn eval(text: &str) -> Result<Value<'static>, Error> {
    Expr::new(text)?.eval(&[]).map(Value::into_owned)
}

/// Compile and evaluate an expression once, with the values of a [`Source`]. See [`Expr::eval_with`].
///
/// ```
/// let greeting = quickexpr::eval_with("\"Hello, \" + name", &[("name", "Ada")])?;
/// assert_eq!(greeting.as_str()?, "Hello, Ada");
/// # Ok::<(), quickexpr::Error>(())
/// ```
pub fn eval_with<S: Source + ?Sized>(text: &str, source: &S) -> Result<Value<'static>, Error> {
    Expr::new(text)?.eval_with(source).map(Value::into_owned)
}

/// Compile and evaluate an expression once, and let it change the variables of a [`Store`]. See
/// [`Expr::eval_mut`].
///
/// ```
/// use quickexpr::Variables;
///
/// let mut variables = Variables::new();
/// quickexpr::eval_mut("width = 3; area = width ^ 2", &mut variables)?;
/// assert_eq!(quickexpr::eval_mut("area + 1", &mut variables)?.as_number()?, 10.0);
/// # Ok::<(), quickexpr::Error>(())
/// ```
pub fn eval_mut<S: Store + ?Sized>(text: &str, store: &mut S) -> Result<Value<'static>, Error> {
    Expr::new(text)?.eval_mut(store).map(Value::into_owned)
}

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

    /// The text that it was compiled from. The texts of an expression in [`Part`]s are one, without the slots.
    pub fn text(&self) -> &str {
        &self.0.text
    }

    /// The names in the expression, in the order they are written.
    ///
    /// ```
    /// use quickexpr::{Expr, Role};
    ///
    /// let expr = Expr::new("vat = 0.2; max(price * (1 + vat), 5)")?;
    /// let reads = expr.identifiers().into_iter().filter(|identifier| identifier.role == Role::Read);
    /// assert_eq!(reads.map(|identifier| identifier.name).collect::<Vec<_>>(), ["price", "vat"]);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn identifiers(&self) -> Vec<Identifier> {
        self.0.identifiers()
    }

    /// The expression as a tree of its operators, calls, names and values. See [`Syntax`].
    pub fn syntax(&self) -> Syntax {
        self.0.syntax()
    }

    /// Evaluate with a value for each slot. The result borrows from the expression and from the
    /// values where it can: [`Value::into_owned`] makes one that outlives them.
    ///
    /// Values past the last slot are ignored, and a slot without one is an [`Error::MissingSlot`].
    #[inline]
    pub fn eval<'a>(&'a self, slots: &'a [Value<'a>]) -> Result<Value<'a>, Error> {
        self.0.run(slots)
    }

    /// Evaluate with the values that a [`Source`] has for the names in the expression.
    ///
    /// Names that the compiler was given have slots, and are not looked up: see
    /// [`eval_slots_with`](Self::eval_slots_with). What the expression assigns is gone when the evaluation ends:
    /// see [`eval_mut`](Self::eval_mut).
    ///
    /// ```
    /// use quickexpr::{Expr, Value};
    /// use std::collections::HashMap;
    ///
    /// let total = Expr::new("order.price * order.qty")?;
    /// let order = HashMap::from([("order.price", 12.5), ("order.qty", 3.0)]);
    /// assert_eq!(total.eval_with(&order)?, Value::Float(37.5));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn eval_with<'a, S: Source + ?Sized>(&'a self, source: &'a S) -> Result<Value<'a>, Error> {
        self.0.run_with(&[], &mut Reader(source))
    }

    /// Evaluate with a value for each slot, and a [`Source`] for the names that have none.
    ///
    /// ```
    /// use quickexpr::{Compiler, Value};
    ///
    /// let limits = [("max.price", 100)];
    /// let rule = Compiler::new().names(&["price"]).compile("price <= max.price")?;
    /// assert_eq!(rule.eval_slots_with(&[Value::Int(80)], &limits)?, Value::Boolean(true));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn eval_slots_with<'a, S: Source + ?Sized>(&'a self, slots: &'a [Value<'a>], source: &'a S) -> Result<Value<'a>, Error> {
        self.0.run_with(slots, &mut Reader(source))
    }

    /// Evaluate, and let the expression change the variables of a [`Store`], such as
    /// [`Variables`]. An assignment is there at once: those before an error stay.
    ///
    /// ```
    /// use quickexpr::{Expr, Value, Variables};
    ///
    /// let count = Expr::new("seen += 1; seen > 2")?;
    /// let mut variables = Variables::from([("seen", 0)]);
    /// assert_eq!(count.eval_mut(&mut variables)?, Value::Boolean(false));
    /// assert_eq!(count.eval_mut(&mut variables)?, Value::Boolean(false));
    /// assert_eq!(count.eval_mut(&mut variables)?, Value::Boolean(true));
    /// assert_eq!(variables["seen"], Value::Int(3));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn eval_mut<S: Store + ?Sized>(&self, store: &mut S) -> Result<Value<'_>, Error> {
        if !store.is_plain() {
            // Nothing has to be copied to be read when nothing changes meanwhile.
            return match self.0.assigns() {
                true => self.0.asking().run_with(&[], &mut Writer(store)),
                false => self.0.run_with(&[], &mut Reader(&*store)).map(Value::into_owned),
            };
        }
        let mut collector = Collector { store: &*store, first: None, more: Vec::new() };
        let result = self.0.run_with(&[], &mut collector).map(Value::into_owned);
        // What borrows from the store is copied before the store changes.
        let Collector { first: Some((to, value)), more, .. } = collector else { return result };
        let value = value.into_owned();
        let more: Vec<_> = more.into_iter().map(|(to, value)| (to, value.into_owned())).collect();
        let mut set = |to: Assigned, value| match &to {
            Assigned::Variable(variable) => store.set(self.0.name(self.0.variables().place(*variable as u32)), value),
            Assigned::Name(name) => store.set(name, value),
        };
        set(to, value)?;
        for (to, value) in more {
            set(to, value)?;
        }
        result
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

    /// Evaluate for many rows at once: a column of floats for each slot, and a place for the result of each row, which
    /// is the one that [`eval_floats`](Expr::eval_floats) gives. For some hundred rows and more this takes a fraction
    /// of the time that evaluating them one by one does.
    ///
    /// Each column that the expression reads must be as long as `results`. After an error it is not said which results
    /// are there.
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// let total = Compiler::new().names(&["price", "qty"]).compile("if(qty >= 10, 0.9, 1.0) * price * qty")?;
    /// let mut totals = [0.0; 3];
    /// total.eval_columns(&[&[2.0, 5.0, 1.5], &[4.0, 10.0, 2.0]], &mut totals)?;
    /// assert_eq!(totals, [8.0, 45.0, 3.0]);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn eval_columns(&self, columns: &[&[f64]], results: &mut [f64]) -> Result<(), Error> {
        self.0.run_columns(columns, results)
    }

    /// Evaluate to a boolean; anything else is an error.
    #[inline]
    pub fn eval_bool(&self, slots: &[Value<'_>]) -> Result<bool, Error> {
        self.0.run_to_bool(slots)
    }
}
