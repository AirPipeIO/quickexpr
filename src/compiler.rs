use crate::error::{Error, Span};
use crate::function::Function;
use crate::value::Value;
use crate::{compile, Expr, MAX_BUILT_BYTES, MAX_CODE_LEN, MAX_NESTING, MAX_OPERATORS};

/// A piece of an expression, for a caller that already knows where its values go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part<'p> {
    /// The expression's own text.
    Text(&'p str),
    /// The value of this slot: an operand of its own, or, inside a string literal, text that is
    /// part of that string.
    Slot(usize),
}

/// How to compile an expression.
///
/// It only borrows its settings, so making one costs nothing. Compiling is the expensive part, and is
/// meant to happen once: keep the [`Expr`].
///
/// Without settings the language is that of evalexpr 11.3.1. Each setting changes one thing:
///
/// | Setting | |
/// |---|---|
/// | [`names`](Self::names) | names the expression may read |
/// | [`constants`](Self::constants) | names with a value that never changes |
/// | [`functions`](Self::functions) | functions written in Rust |
/// | [`builtins`](Self::builtins) | which functions of the language there are |
/// | [`short_names`](Self::short_names) | `sqrt` for `math::sqrt` |
/// | [`read_only`](Self::read_only) | no assignments |
/// | [`float_division`](Self::float_division) | `1 / 4` is `0.25` |
/// | [`short_circuit`](Self::short_circuit) | `&&`, `\|\|` and `if` evaluate only what they need |
/// | [`square_brackets`](Self::square_brackets) | `list[0]`, and lists written `[1, 2]` |
/// | [`decimal`](Self::decimal) | `0.1 + 0.2` is `0.3` |
/// | [`join_values`](Self::join_values) | `"n-" + 1` is `"n-1"` |
/// | [`characters`](Self::characters) | `len` and `str::substring` count characters |
/// | [`rust_numbers`](Self::rust_numbers) | `1_000`, `0b101` and `0o17` |
/// | [`untyped_variables`](Self::untyped_variables) | a variable can change its type |
/// | [`strict`](Self::strict) | an expression that cannot work is an error when it is compiled |
/// | [`late_names`](Self::late_names) | names a strict compiler lets pass, for a [`Source`](crate::Source) |
/// | [`locate_errors`](Self::locate_errors) | errors say where in the text they are |
/// | [`integer_min_max`](Self::integer_min_max) | `min` and `max` as evalexpr has them |
/// | [`max_operators`](Self::max_operators), [`max_code_len`](Self::max_code_len), [`max_built_bytes`](Self::max_built_bytes), [`max_held_bytes`](Self::max_held_bytes), [`max_nesting`](Self::max_nesting) | the limits |
#[derive(Clone, Copy, Debug)]
pub struct Compiler<'n> {
    pub(crate) names: &'n [&'n str],
    pub(crate) constants: &'n [(&'n str, Value<'n>)],
    pub(crate) functions: &'n [Function],
    pub(crate) builtins: Option<&'n [&'n str]>,
    pub(crate) short_names: bool,
    pub(crate) read_only: bool,
    pub(crate) late_names: &'n [&'n str],
    pub(crate) integer_min_max: bool,
    pub(crate) float_division: bool,
    pub(crate) short_circuit: bool,
    pub(crate) square_brackets: bool,
    pub(crate) decimal: bool,
    pub(crate) join_values: bool,
    pub(crate) characters: bool,
    pub(crate) rust_numbers: bool,
    pub(crate) untyped_variables: bool,
    pub(crate) strict: bool,
    pub(crate) locate_errors: bool,
    pub(crate) max_operators: usize,
    pub(crate) max_code_len: usize,
    pub(crate) max_built_bytes: usize,
    pub(crate) max_held_bytes: usize,
    pub(crate) max_nesting: usize,
}

impl Default for Compiler<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'n> Compiler<'n> {
    /// No names, and assignments allowed.
    ///
    /// All settings can be made in a constant:
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// const RULES: Compiler = Compiler::new().names(&["age", "plan"]).read_only().strict();
    /// let rule = RULES.compile("age >= 18 && plan == \"pro\"")?;
    /// assert!(rule.eval_bool(&[30.into(), "pro".into()])?);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn new() -> Self {
        Self {
            names: &[],
            constants: &[],
            functions: &[],
            builtins: None,
            short_names: false,
            read_only: false,
            late_names: &[],
            integer_min_max: false,
            float_division: false,
            short_circuit: false,
            square_brackets: false,
            decimal: false,
            join_values: false,
            characters: false,
            rust_numbers: false,
            untyped_variables: false,
            strict: false,
            locate_errors: false,
            max_operators: MAX_OPERATORS,
            max_code_len: MAX_CODE_LEN,
            max_built_bytes: MAX_BUILT_BYTES,
            max_held_bytes: usize::MAX,
            max_nesting: MAX_NESTING,
        }
    }

    /// The settings that give the answers of evalexpr 11, also where the defaults differ on purpose: `min` and
    /// `max` as in [`integer_min_max`](Self::integer_min_max), and hardly any limits. Text of any length compiles,
    /// an evaluation may hold 1 GiB of strings and lists at one time, and 2,000 lists inside each other.
    ///
    /// For expressions from strangers use [`new`](Self::new), or lower the limits.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error, Expr, Value};
    ///
    /// let sum = "1 + ".repeat(100_000) + "1";
    /// assert_eq!(Expr::new(&sum).unwrap_err(), Error::TooManyOperators(1000));
    /// assert_eq!(Compiler::evalexpr_11().compile(&sum)?.eval(&[])?, Value::Int(100_001));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn evalexpr_11() -> Self {
        Self::new()
            .integer_min_max()
            .max_operators(usize::MAX)
            .max_code_len(usize::MAX)
            .max_built_bytes(usize::MAX)
            .max_held_bytes(1 << 30)
            .max_nesting(2_000)
    }

    /// Names the expression may read: the first is slot 0, and so on. A name can have dots in it.
    ///
    /// A name in the expression that is neither here nor assigned before it is read is an
    /// [`Error::UnknownVariable`] when the evaluation reaches it, not when it is compiled, unless the
    /// compiler is [`strict`](Self::strict).
    ///
    /// ```
    /// use quickexpr::{Compiler, Value};
    ///
    /// let names = ["order.price", "order.qty"];
    /// let total = Compiler::new().names(&names).compile("order.price * order.qty")?;
    /// assert_eq!(total.eval(&[Value::Float(12.5), Value::Int(3)])?, Value::Float(37.5));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn names(self, names: &'n [&'n str]) -> Self {
        Self { names, ..self }
    }

    /// Names with a value that is known now, and is part of what is compiled: what can be worked out from it is worked
    /// out once. Assigning to one is an [`Error::ReadOnly`]. A name that is in [`names`](Self::names) too is a slot.
    ///
    /// ```
    /// use quickexpr::{Compiler, Value};
    ///
    /// let constants = [("pi", Value::Float(std::f64::consts::PI)), ("vat", Value::Float(0.2))];
    /// let area = Compiler::new().constants(&constants).names(&["r"]).compile("pi * r ^ 2")?;
    /// assert_eq!(area.eval_floats(&[1.0])?, std::f64::consts::PI);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn constants(self, constants: &'n [(&'n str, Value<'n>)]) -> Self {
        Self { constants, ..self }
    }

    /// Functions the expression may call, beside those of the language. One with the name of a function
    /// of the language takes its place. See [`Function`].
    ///
    /// ```
    /// use quickexpr::{Compiler, Function, Value};
    ///
    /// let functions = [Function::new("stock", |product| match product.as_str()? {
    ///     "lamp" => Ok(Value::Int(3)),
    ///     _ => Err("no such product".into()),
    /// })];
    /// let compiler = Compiler::new().functions(&functions);
    /// assert!(compiler.compile("stock(\"lamp\") > 0")?.eval_bool(&[])?);
    ///
    /// let error = compiler.compile("stock(\"sofa\") > 0")?.eval(&[]).unwrap_err();
    /// assert_eq!(error.to_string(), "Error: no such product");
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn functions(self, functions: &'n [Function]) -> Self {
        Self { functions, ..self }
    }

    /// The functions of the language that there are, in place of all of them. A call of another one is a call
    /// of a function that does not exist, unless [`functions`](Self::functions) or the
    /// [`Source`](crate::Source) of the evaluation has it.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let compiler = Compiler::new().builtins(&["min", "max"]).strict();
    /// assert_eq!(compiler.compile("max(1, 2)")?.eval(&[])?, 2.into());
    /// assert_eq!(compiler.compile("len(\"a\")").unwrap_err(), Error::UnknownFunction("len".into()));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn builtins(self, names: &'n [&'n str]) -> Self {
        Self { builtins: Some(names), ..self }
    }

    /// Let the functions whose names start with `math::` and `str::` be called without that too.
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// let distance = Compiler::new().short_names().names(&["x", "y"]).compile("sqrt(x ^ 2 + y ^ 2)")?;
    /// assert_eq!(distance.eval_floats(&[3.0, 4.0])?, 5.0);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn short_names(self) -> Self {
        Self { short_names: true, ..self }
    }

    /// Refuse assignments (`a = 1`) when they are evaluated.
    ///
    /// Assignments never reach the caller's values, with this or without it: they are gone when the
    /// evaluation ends. This is for a condition where `plan = "pro"` is a mistake for `==`.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let rule = Compiler::new().names(&["plan"]).read_only().compile("plan = \"pro\"")?;
    /// assert_eq!(rule.eval(&["free".into()]), Err(Error::ReadOnly));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn read_only(self) -> Self {
        Self { read_only: true, ..self }
    }

    /// Dividing always gives a float, also for two integers. Dividing by zero then gives `inf` or `nan`,
    /// as it does for floats. `%` stays as it is.
    ///
    /// ```
    /// use quickexpr::{Compiler, Expr, Value};
    ///
    /// assert_eq!(Expr::new("1 / 16")?.eval(&[])?, Value::Int(0));
    /// assert_eq!(Compiler::new().float_division().compile("1 / 16")?.eval(&[])?, Value::Float(0.0625));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn float_division(self) -> Self {
        Self { float_division: true, ..self }
    }

    /// Evaluate only what decides the result: the right of `&&` only after a true left, the right of `||`
    /// only after a false one, and only the chosen value of `if`. What is not evaluated cannot fail and
    /// assigns nothing.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error, Expr, Value};
    ///
    /// let text = "count != 0 && total / count > 10";
    /// let compiler = Compiler::new().names(&["total", "count"]);
    /// let values = [Value::Int(100), Value::Int(0)];
    /// assert!(matches!(compiler.compile(text)?.eval_bool(&values), Err(Error::Arithmetic { .. })));
    /// assert_eq!(compiler.short_circuit().compile(text)?.eval_bool(&values), Ok(false));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn short_circuit(self) -> Self {
        Self { short_circuit: true, ..self }
    }

    /// Give square brackets a meaning. After a value they read one member of a list, counted from 0:
    /// `list[0]`. Anywhere else they are a list, of any length: `[1, 2]`, `[1]`, `[]`.
    ///
    /// Without this they are part of names, as in evalexpr: `a[0]` is one name.
    ///
    /// ```
    /// use quickexpr::{Compiler, Value};
    ///
    /// let compiler = Compiler::new().square_brackets().names(&["rows", "n"]);
    /// let cell = compiler.compile("rows[n + 1][0]")?;
    /// let rows = Value::Tuple(vec![Value::Empty, Value::Tuple(vec!["Ada".into(), 36.into()])]);
    /// assert_eq!(cell.eval(&[rows, Value::Int(0)])?, "Ada".into());
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn square_brackets(self) -> Self {
        Self { square_brackets: true, ..self }
    }

    /// Calculate with floats as with decimal numbers: `0.1 + 0.2` is `0.3`, and `1.005 * 100` is `100.5`.
    ///
    /// `+`, `-`, `*`, `/`, `%`, and `^` with an integer, take each operand as the decimal number it was written as,
    /// and give the float nearest to the exact result. That is so for numbers of up to 15 digits, of them up to 22
    /// after the point; others are calculated with as they are without this. A result with more digits is rounded, as
    /// `1.0 / 3` is.
    ///
    /// Integers stay what they are. For prices, [`float_division`](Self::float_division) usually goes with it.
    ///
    /// ```
    /// use quickexpr::{Compiler, Expr, Value};
    ///
    /// assert_eq!(Expr::new("0.1 + 0.2")?.eval(&[])?, Value::Float(0.30000000000000004));
    /// let compiler = Compiler::new().decimal().names(&["price", "rate"]);
    /// let tax = compiler.compile("round(price * rate * 100) / 100")?;
    /// // Without the setting this is 0.14, as `2.9 * 0.05 * 100` is a little less than 14.5 then.
    /// assert_eq!(tax.eval(&[Value::Float(2.9), Value::Float(0.05)])?, Value::Float(0.15));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn decimal(self) -> Self {
        Self { decimal: true, ..self }
    }

    /// Let `+` join a string with a value of any other type, written as `str::from` writes it.
    ///
    /// ```
    /// use quickexpr::{Compiler, Expr};
    ///
    /// assert!(Expr::new("\"order \" + 7")?.eval(&[]).is_err());
    /// assert_eq!(Compiler::new().join_values().compile("\"order \" + 7")?.eval(&[])?, "order 7".into());
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn join_values(self) -> Self {
        Self { join_values: true, ..self }
    }

    /// Let `len` and `str::substring` count the characters of a string, not its bytes. A character is a [`char`].
    ///
    /// ```
    /// use quickexpr::{Compiler, Expr};
    ///
    /// let text = "len(\"naïve\")";
    /// assert_eq!(Expr::new(text)?.eval(&[])?, 6.into());
    /// assert_eq!(Compiler::new().characters().compile(text)?.eval(&[])?, 5.into());
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn characters(self) -> Self {
        Self { characters: true, ..self }
    }

    /// Read numbers as Rust writes them: `_` between digits, and integers in base two and eight, as well as
    /// sixteen: `1_000`, `0b101`, `0o17`, `0xff_ff`. Without this those are names.
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// let flags = Compiler::new().rust_numbers().names(&["flags"]).compile("bitand(flags, 0b0110_0000) != 0")?;
    /// assert!(flags.eval_bool(&[0x40.into()])?);
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn rust_numbers(self) -> Self {
        Self { rust_numbers: true, ..self }
    }

    /// Let an assignment give a variable a value of another type than it has.
    ///
    /// The values of the slots can be of another type at each evaluation with this or without it.
    ///
    /// ```
    /// use quickexpr::{Compiler, Expr, Value};
    ///
    /// let text = "id = 42; id = \"n-\" + str::from(id); id";
    /// assert!(Expr::new(text)?.eval(&[]).is_err());
    /// assert_eq!(Compiler::new().untyped_variables().compile(text)?.eval(&[])?, "n-42".into());
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn untyped_variables(self) -> Self {
        Self { untyped_variables: true, ..self }
    }

    /// Refuse to compile an expression that no values can make work: one with an unknown name or function,
    /// a number that is not one, an operator without its operands, or a part that fails at every
    /// evaluation, such as `"a" * 2`. Without this, those are errors of the evaluation that reaches them.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let compiler = Compiler::new().names(&["price"]).strict();
    /// assert_eq!(compiler.compile("pirce * 2").unwrap_err(), Error::UnknownVariable("pirce".into()));
    /// assert_eq!(compiler.compile("price * 1_000").unwrap_err(), Error::InvalidNumber("1_000".into()));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn strict(self) -> Self {
        Self { strict: true, ..self }
    }

    /// Names of variables and functions that a [`strict`](Self::strict) compiler lets pass, because the
    /// [`Source`](crate::Source) of the evaluation has them. Without `strict` any name is.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let compiler = Compiler::new().late_names(&["price", "qty"]).strict();
    /// let total = compiler.compile("price * qty")?;
    /// assert_eq!(total.eval_with(&[("price", 5), ("qty", 3)])?, 15.into());
    /// assert_eq!(compiler.compile("pirce * qty").unwrap_err(), Error::UnknownVariable("pirce".into()));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn late_names(self, names: &'n [&'n str]) -> Self {
        Self { late_names: names, ..self }
    }

    /// Let the largest and the smallest integer take part in `min` and `max`, as evalexpr does: it starts from
    /// them and looks for a larger or smaller value. So `max` of nothing but floats below the smallest integer
    /// gives that integer, and `max` of an empty list does too.
    ///
    /// ```
    /// use quickexpr::{Compiler, Expr, Value};
    ///
    /// let text = "max(-1.0e30, -2.0e30)";
    /// assert_eq!(Expr::new(text)?.eval(&[])?, Value::Float(-1.0e30));
    /// assert_eq!(Compiler::new().integer_min_max().compile(text)?.eval(&[])?, Value::Int(i64::MIN));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn integer_min_max(self) -> Self {
        Self { integer_min_max: true, ..self }
    }

    /// Make errors say where in the text they are, as an [`Error::At`]. It costs an evaluation that
    /// succeeds nothing.
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// let text = "price * (100 - discount) / 100";
    /// let price = Compiler::new().names(&["price", "discount"]).locate_errors().compile(text)?;
    /// let error = price.eval(&[20.into(), "10%".into()]).unwrap_err();
    /// assert_eq!(&text[error.position().unwrap()], "100 - discount");
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub const fn locate_errors(self) -> Self {
        Self { locate_errors: true, ..self }
    }

    /// The most brackets and operator characters an expression may hold, in place of [`MAX_OPERATORS`].
    ///
    /// Compiling takes time and memory in proportion to the length of the expression, and no more stack for a
    /// long one, whatever this is.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error, Expr, Value};
    ///
    /// let sum = "1 + ".repeat(5_000) + "1";
    /// assert_eq!(Expr::new(&sum).unwrap_err(), Error::TooManyOperators(1000));
    /// let compiler = Compiler::new().max_operators(5_000).max_code_len(20_001);
    /// assert_eq!(compiler.compile(&sum)?.eval(&[])?, Value::Int(5_001));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn max_operators(self, max_operators: usize) -> Self {
        Self { max_operators, ..self }
    }

    /// The most characters an expression may hold outside its strings and comments, in place of
    /// [`MAX_CODE_LEN`]. More than 2^30 is 2^30.
    pub const fn max_code_len(self, max_code_len: usize) -> Self {
        // Steps and values are counted in 32 bits.
        let most = 1 << 30;
        Self { max_code_len: if max_code_len < most { max_code_len } else { most }, ..self }
    }

    /// The most memory that the strings and lists one evaluation builds may take, in place of
    /// [`MAX_BUILT_BYTES`]. With `usize::MAX` there is no limit.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let twice = Compiler::new().names(&["a"]).max_built_bytes(1000).compile("a + a")?;
    /// assert_eq!(twice.eval(&["x".repeat(500).into()])?, "x".repeat(1000).into());
    /// assert_eq!(twice.eval(&["x".repeat(501).into()]), Err(Error::TooLarge(1000)));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn max_built_bytes(self, max_built_bytes: usize) -> Self {
        Self { max_built_bytes, ..self }
    }

    /// The most memory that the strings and lists of an evaluation may take at one time, beside what the
    /// values take that it was given. There is no limit without this, other than
    /// [`max_built_bytes`](Self::max_built_bytes), which counts everything that is built, also what is gone by
    /// then.
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let compiler = Compiler::new().max_built_bytes(usize::MAX).max_held_bytes(1000);
    /// let long = "x".repeat(400);
    /// let lengths = format!("len(\"{long}\" + \"!\") + ").repeat(100) + "0";
    /// assert_eq!(compiler.compile(&lengths)?.eval(&[])?, 40_100.into());
    /// assert_eq!(compiler.compile("a = \"0123456789\"; a += a; a += a; a += a; a += a; a += a; a += a; a += a")?.eval(&[]), Err(Error::TooLarge(1000)));
    /// # Ok::<(), Error>(())
    /// ```
    pub const fn max_held_bytes(self, max_held_bytes: usize) -> Self {
        Self { max_held_bytes, ..self }
    }

    /// The most lists that an evaluation may put inside each other, in place of
    /// [`MAX_NESTING`](crate::MAX_NESTING). More than `u32::MAX` is that.
    ///
    /// An evaluation takes no stack for them, but Rust does when it drops such a [`Value`](crate::Value): 50
    /// to 75 bytes for each list inside another in a release build, and 200 to 350 in a debug build. The main
    /// thread of a program has 1 MiB on Windows, and 8 MiB on Linux.
    pub const fn max_nesting(self, max_nesting: usize) -> Self {
        Self { max_nesting, ..self }
    }

    /// Compile an expression.
    ///
    /// Malformed text is an error here. What depends on the values, or on being reached, is an error
    /// of the evaluation: a wrong type, an unknown name, an operator without its operands. See
    /// [`strict`](Self::strict) to have more of them here.
    pub fn compile(&self, text: &str) -> Result<Expr, Error> {
        self.compile_parts(&[Part::Text(text)])
    }

    /// Compile an expression whose slots are already marked. Slots and names share one list: with
    /// two names, the first slot after them is 2.
    ///
    /// A slot outside a string is an operand of its own. A slot inside a string is part of the
    /// string:
    ///
    /// ```
    /// use quickexpr::{Compiler, Part::{Slot, Text}, Value};
    ///
    /// let greeting = Compiler::new().compile_parts(&[Text("\"Hello, "), Slot(0), Text("!\"")])?;
    /// assert_eq!(greeting.eval(&["Ada".into()])?, Value::from("Hello, Ada!"));
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn compile_parts(&self, parts: &[Part<'_>]) -> Result<Expr, Error> {
        match compile::compile(self, parts) {
            Ok(program) => Ok(Expr(program)),
            Err(error) => Err(error),
        }
    }

    /// The error, with its place if errors are to have one.
    #[cold]
    pub(crate) fn at(&self, span: Span, error: Error) -> Error {
        if self.locate_errors {
            span.locate(error)
        } else {
            error
        }
    }
}
