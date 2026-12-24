use crate::check::Types;
use crate::value::{Type, Value};
use crate::MAX_NESTING;
use std::fmt;
use std::ops::Range;

/// Why an expression did not compile or evaluate. The text of each is evalexpr 11.3.1's, word for
/// word, where evalexpr has the error.
///
/// ```
/// use quickexpr::{Error, Expr};
///
/// // Malformed text does not compile.
/// assert_eq!(Expr::new("(1 + 2").unwrap_err(), Error::UnmatchedOpening);
///
/// // The rest is an error of the evaluation that meets it.
/// let e = Expr::new("7 / 0")?.eval(&[]).unwrap_err();
/// assert_eq!(e, Error::Arithmetic { operator: '/', left: 7, right: 0 });
/// assert_eq!(e.to_string(), "Error dividing 7 / 0");
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// More than this many brackets and operators: [`MAX_OPERATORS`](crate::MAX_OPERATORS), or what the
    /// compiler was given.
    TooManyOperators(usize),
    /// More than this many characters outside strings and comments: [`MAX_CODE_LEN`](crate::MAX_CODE_LEN),
    /// or what the compiler was given.
    TooLong(usize),
    /// The evaluation built more than this many bytes of strings and lists:
    /// [`MAX_BUILT_BYTES`](crate::MAX_BUILT_BYTES), or what the compiler was given.
    TooLarge(usize),
    /// The evaluation put more than 256 lists inside each other, which is [`MAX_NESTING`](crate::MAX_NESTING).
    TooDeep,
    /// The evaluation put more than this many lists inside each other, which is what the compiler was given
    /// with [`max_nesting`](crate::Compiler::max_nesting).
    TooNested(usize),
    /// The expression reads a slot that the evaluation gave no value for. Checked before anything
    /// is evaluated.
    MissingSlot(usize),
    /// A column for [`eval_columns`](crate::Expr::eval_columns) that has not one value for each result.
    ColumnLength {
        /// The slot that it is for.
        slot: usize,
        /// The number of results.
        expected: usize,
        /// The number of its values.
        actual: usize,
    },

    /// A `(` that is never closed.
    UnmatchedOpening,
    /// A `)` that closes nothing, or a `;` after a list that is not in brackets.
    UnmatchedClosing,
    /// A string that is never closed.
    UnmatchedQuote,
    /// A `/*` that is never closed.
    UnmatchedComment,
    /// A `\` in a string before anything but `"` and `\`, or at the end of the expression.
    IllegalEscape(Option<char>),
    /// A single `&` or `|`, and what follows it.
    PartialOperator {
        /// The `&` or `|`.
        first: char,
        /// What follows it, if anything does.
        second: Option<Box<str>>,
    },
    /// Brackets next to a value with no operator between them.
    MissingOperator,
    /// Two values with no operator between them.
    MisplacedValue,
    /// A `[` or `]` without the other. Only with
    /// [`square_brackets`](crate::Compiler::square_brackets).
    UnmatchedSquareBracket,
    /// An assignment to a member of a list: `a[0] = 1`. Only with
    /// [`square_brackets`](crate::Compiler::square_brackets).
    NotAssignable,
    /// A word that starts as a number does and is not one: `1_000`. Only from a
    /// [`strict`](crate::Compiler::strict) compiler; it is an unknown variable otherwise.
    InvalidNumber(Box<str>),

    /// A new name for [`Compiler::rename`](crate::Compiler::rename) that an expression cannot use as one.
    InvalidName(Box<str>),

    /// An operator without all of its operands.
    MissingOperand {
        /// How many it takes.
        expected: usize,
        /// How many it has.
        actual: usize,
    },
    /// A name that nothing gave a value.
    UnknownVariable(Box<str>),
    /// A call of a function that does not exist.
    UnknownFunction(Box<str>),
    /// A value of the wrong type.
    Expected {
        /// What was wanted.
        expected: Expected,
        /// A copy of what was there.
        actual: Box<Value<'static>>,
    },
    /// A value whose type can never be right, from [`check`](crate::Compiler::check).
    WrongType {
        /// What was wanted.
        expected: Expected,
        /// What it can be.
        actual: Types,
    },
    /// A string added to a number.
    MixedTypes(Type, Type),
    /// Integer overflow, or division by zero. The operator is one of `+-*/%`.
    Arithmetic {
        /// The operator's character.
        operator: char,
        /// The integer on its left.
        left: i64,
        /// The integer on its right.
        right: i64,
    },
    /// The smallest integer, negated.
    Negation(i64),
    /// A substring that is not inside the string, or that cuts a character, or a member that a list does
    /// not have.
    OutOfBounds,
    /// A pattern that is not a regular expression, or that takes more than 10 MiB compiled. Only with the `regex`
    /// feature.
    InvalidRegex {
        /// The pattern.
        regex: Box<str>,
        /// What is wrong with it.
        message: Box<str>,
    },
    /// An assignment in an expression compiled with [`read_only`](crate::Compiler::read_only).
    ReadOnly,
    /// An error of a [`Function`](crate::Function) of the caller's, in its own words.
    Message(Box<str>),
    /// Any other error, and where in the text it is. Only from a compiler that was asked to
    /// [`locate_errors`](crate::Compiler::locate_errors).
    At {
        /// What is wrong.
        error: Box<Error>,
        /// The bytes of the text it is about. Slots take no room, so for an expression in
        /// [`Part`](crate::Part)s this counts through the texts as if they were one.
        position: Range<usize>,
    },
}

/// What an operator or a function takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Expected {
    /// A string.
    String,
    /// An integer.
    Int,
    /// A float.
    Float,
    /// A boolean.
    Boolean,
    /// A list.
    Tuple,
    /// A list with a value in it.
    FilledTuple,
    /// Nothing.
    Empty,
    /// An integer or a float.
    Number,
    /// An integer, a float or a string.
    NumberOrString,
    /// A string or a list.
    StringOrTuple,
    /// Anything but a list and nothing.
    Scalar,
    /// A list with this many values.
    TupleOf {
        /// The fewest it may have.
        min: u8,
        /// The most it may have.
        max: u8,
    },
    /// Any of these.
    OneOf(Types),
}

/// A result has to say whether it is a value or an error in a place of its own. An error that fits
/// beside a value's first byte would share that byte, and every step's value would then be copied in
/// pieces that do not match how it was written, which the processor waits for: a long expression took
/// 1.6 times as long.
const _: () = assert!(std::mem::size_of::<Result<Value<'_>, Error>>() > std::mem::size_of::<Value<'_>>());

impl Error {
    #[cold]
    pub(crate) fn expected(expected: Expected, actual: &Value<'_>) -> Self {
        Error::Expected { expected, actual: Box::new(actual.clone().into_owned()) }
    }

    /// Where in the text the error is, in bytes, if the compiler was asked to
    /// [`locate_errors`](crate::Compiler::locate_errors).
    ///
    /// For an evaluation it is the smallest part of the expression that fails by itself. An error that is
    /// about no part, such as a [missing slot](Error::MissingSlot), has no position.
    pub fn position(&self) -> Option<Range<usize>> {
        match self {
            Error::At { position, .. } => Some(position.clone()),
            _ => None,
        }
    }

    /// The error itself, if it is in an [`Error::At`].
    ///
    /// ```
    /// use quickexpr::{Compiler, Error};
    ///
    /// let error = Compiler::new().locate_errors().compile("2 * (1 + 3").unwrap_err();
    /// assert_eq!(error.position(), Some(4..5));
    /// assert_eq!(error.without_position(), Error::UnmatchedOpening);
    /// ```
    pub fn without_position(self) -> Self {
        match self {
            Error::At { error, .. } => *error,
            error => error,
        }
    }

    /// The error with the line of the expression that it is about, and that part of the line underlined. An error
    /// without a [position](Self::position) is shown alone.
    ///
    /// ```
    /// use quickexpr::Compiler;
    ///
    /// let text = "price * (100 - discount) / 100";
    /// let error = Compiler::new().names(&["price"]).strict().locate_errors().compile(text).unwrap_err();
    /// assert_eq!(error.show(text).to_string(), "\
    /// Variable identifier is not bound to anything by context: \"discount\".
    ///   |
    /// 1 | price * (100 - discount) / 100
    ///   |                ^^^^^^^^");
    /// ```
    pub fn show<'e>(&'e self, text: &'e str) -> impl fmt::Display + 'e {
        Shown { error: self, text }
    }
}

/// See [`Error::show`].
struct Shown<'e> {
    error: &'e Error,
    text: &'e str,
}

/// Of a line that is longer than this only what is around the error is shown.
const LINE: usize = 120;

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = match self.error {
            Error::At { error, position } => {
                write!(f, "{error}")?;
                // For another text than the error's there may be no such place.
                self.text.get(..position.start).zip(self.text.get(position.clone())).zip(self.text.get(position.end..))
            }
            error => return error.fmt(f),
        };
        let Some(((before, part), after)) = place else { return Ok(()) };
        let number = 1 + before.matches('\n').count();
        let before = before.rsplit('\n').next().unwrap_or_default();
        // A part of more than one line is underlined to the end of its first.
        let after = if part.contains('\n') { "" } else { after.split('\n').next().unwrap_or_default() };
        let part = part.split('\n').next().unwrap_or_default().trim_end_matches('\r');
        let length = before.chars().count();
        let skipped = if length > LINE / 2 { length - LINE / 2 } else { 0 };
        let before: String = before.chars().skip(skipped).collect();
        let start = if skipped > 0 { "..." } else { "" };
        let part: String = part.chars().take(LINE).collect();
        let rest = LINE.saturating_sub(before.chars().count() + part.chars().count());
        let end = if after.chars().count() > rest { "..." } else { "" };
        let after: String = after.trim_end_matches('\r').chars().take(rest).collect();
        let margin = " ".repeat(number.to_string().len());
        // Tabs are as wide below the line as in it.
        let indent: String = before.chars().map(|c| if c == '\t' { c } else { ' ' }).collect();
        let line = "^".repeat(part.chars().count().max(1));
        write!(f, "\n{margin} |\n{number} | {start}{before}{part}{after}{end}\n{margin} | {}{indent}{line}", " ".repeat(start.len()))
    }
}

/// An error of a caller's function: `Err("no such currency".into())`.
impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Error::Message(message.into())
    }
}
impl From<String> for Error {
    fn from(message: String) -> Self {
        Error::Message(message.into())
    }
}

/// A stretch of the text, in bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    /// What has no place in the text. Joined with a place, it is that place.
    pub(crate) const NONE: Self = Self { start: usize::MAX, end: 0 };

    pub(crate) fn join(self, other: Self) -> Self {
        Self { start: self.start.min(other.start), end: self.end.max(other.end) }
    }

    pub(crate) fn is_none(self) -> bool {
        self.start > self.end
    }

    pub(crate) fn locate(self, error: Error) -> Error {
        if self.is_none() || matches!(error, Error::At { .. }) {
            return error;
        }
        Error::At { error: Box::new(error), position: self.start..self.end }
    }
}

impl fmt::Display for Expected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Expected::String => "a Value::String",
            Expected::Int => "a Value::Int",
            Expected::Float => "a Value::Float",
            Expected::Boolean => "a Value::Boolean",
            Expected::Tuple => "a Value::Tuple",
            Expected::FilledTuple => "a Value::Tuple that is not empty",
            Expected::Empty => "a Value::Empty",
            Expected::Number => "a Value::Float or Value::Int",
            Expected::NumberOrString => "a Value::Number or a Value::String",
            Expected::StringOrTuple => "one of [String, Tuple]",
            Expected::Scalar => "one of [String, Int, Float, Boolean]",
            Expected::TupleOf { min, max } if min == max => return write!(f, "a Value::Tuple of length {min}"),
            Expected::TupleOf { min, max } => return write!(f, "a Value::Tuple of length {min} to {max}"),
            Expected::OneOf(types) => return write!(f, "{types}"),
        })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooManyOperators(max) => {
                write!(f, "the expression is nested too deeply: more than {max} brackets and operators")
            }
            Error::TooLong(max) => {
                write!(f, "the expression is too long: more than {max} characters outside its strings")
            }
            Error::TooLarge(max) if *max > 0 && max % (1 << 20) == 0 => {
                write!(f, "the expression builds more than {} MiB of strings and lists", max >> 20)
            }
            Error::TooLarge(max) => write!(f, "the expression builds more than {max} bytes of strings and lists"),
            Error::TooDeep => Error::TooNested(MAX_NESTING).fmt(f),
            Error::TooNested(max) => write!(f, "the expression puts more than {max} lists inside each other"),
            Error::MissingSlot(slot) => write!(f, "no value was given for slot {slot}"),
            Error::ColumnLength { slot, expected, actual } => {
                write!(f, "the column for slot {slot} has {actual} values where {expected} were expected")
            }
            Error::UnmatchedOpening => f.write_str("Found an unmatched opening parenthesis '('."),
            Error::UnmatchedClosing => f.write_str("Found an unmatched closing parenthesis ')'."),
            Error::UnmatchedQuote => f.write_str("Found an unmatched double quote '\"'"),
            Error::UnmatchedComment => f.write_str("Error: unmatched inline comment"),
            Error::IllegalEscape(Some(c)) => write!(f, "Illegal escape sequence: \\{c}"),
            Error::IllegalEscape(None) => f.write_str("Illegal escape sequence: \\"),
            Error::PartialOperator { first, second: Some(second) } => {
                write!(f, "Found a partial token '{first}' that should not be followed by '{second}'.")
            }
            Error::PartialOperator { first, second: None } => {
                write!(f, "Found a partial token '{first}' that should be followed by another partial token.")
            }
            Error::MissingOperator => f.write_str(
                "Found an opening parenthesis that is preceded by something that does not take any arguments on \
                 the right, or found a closing parenthesis that is succeeded by something that does not take any \
                 arguments on the left.",
            ),
            Error::MisplacedValue => f.write_str("Tried to append a node to a leaf node."),
            Error::UnmatchedSquareBracket => f.write_str("Found an unmatched square bracket."),
            Error::NotAssignable => f.write_str("Cannot assign to a member of a list."),
            Error::InvalidNumber(word) => write!(f, "Not a number: {word:?}."),
            Error::InvalidName(name) => write!(f, "Not a name: {name:?}."),
            Error::MissingOperand { expected, actual } => {
                write!(f, "An operator expected {expected} arguments, but got {actual}.")
            }
            Error::UnknownVariable(name) => {
                write!(f, "Variable identifier is not bound to anything by context: {name:?}.")
            }
            Error::UnknownFunction(name) => {
                write!(f, "Function identifier is not bound to anything by context: {name:?}.")
            }
            Error::Expected { expected, actual } => write!(f, "Expected {expected}, but got {actual:?}."),
            Error::WrongType { expected, actual } => write!(f, "Expected {expected}, but the type is {actual}."),
            Error::MixedTypes(left, right) => {
                write!(f, "The operator Add was called with a wrong combination of types: [{left:?}, {right:?}]")
            }
            Error::Arithmetic { operator, left, right } => {
                let verb = match operator {
                    '+' => "adding",
                    '-' => "subtracting",
                    '*' => "multiplying",
                    '/' => "dividing",
                    _ => "modulating",
                };
                write!(f, "Error {verb} {left} {operator} {right}")
            }
            Error::Negation(value) => write!(f, "Error negating -{value}"),
            Error::OutOfBounds => f.write_str("Tried to access a tuple or string at an invalid index"),
            Error::InvalidRegex { regex, message } => write!(f, "Regular expression {regex:?} is invalid: {message:?}"),
            Error::ReadOnly => f.write_str("Cannot manipulate context"),
            Error::Message(message) => write!(f, "Error: {message}"),
            Error::At { error, position } => write!(f, "{error} (at {}..{})", position.start, position.end),
        }
    }
}

impl std::error::Error for Error {}
