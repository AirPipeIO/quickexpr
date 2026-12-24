//! Which types the parts of an expression have, without evaluating it.

use crate::builtin::{Builtin, Kind};
use crate::compiler::{Compiler, Part};
use crate::error::{Error, Expected, Span};
use crate::identifier::identifiers;
use crate::syntax::{Syntax, Term, TermKind};
use crate::token::Source;
use crate::value::{Type, Value};
use std::collections::HashMap;
use std::fmt;
use std::ops::BitOr;

/// Some of the types that a value can have, for [`Compiler::check`].
///
/// ```
/// use quickexpr::{Type, Types};
///
/// const PRICE: Types = Types::NUMBER.or(Types::EMPTY);
/// assert!(PRICE.can_be(Types::INT) && !PRICE.can_be(Types::STRING));
/// assert!(PRICE.is(Types::ANY) && !PRICE.is(Types::NUMBER));
/// assert_eq!(Types::from(Type::Int) | Types::FLOAT, Types::NUMBER);
/// assert_eq!(PRICE.to_string(), "Float, Int or Empty");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Types(u8);

impl Types {
    /// A string.
    pub const STRING: Self = Self::of(Type::String);
    /// A float.
    pub const FLOAT: Self = Self::of(Type::Float);
    /// An integer.
    pub const INT: Self = Self::of(Type::Int);
    /// A boolean.
    pub const BOOLEAN: Self = Self::of(Type::Boolean);
    /// A list.
    pub const TUPLE: Self = Self::of(Type::Tuple);
    /// Nothing.
    pub const EMPTY: Self = Self::of(Type::Empty);
    /// An integer or a float.
    pub const NUMBER: Self = Self::INT.or(Self::FLOAT);
    /// Any type.
    pub const ANY: Self = Self::NUMBER.or(Self::STRING).or(Self::BOOLEAN).or(Self::TUPLE).or(Self::EMPTY);

    const NONE: Self = Self(0);
    const SCALAR: Self = Self::NUMBER.or(Self::STRING).or(Self::BOOLEAN);

    const fn of(one: Type) -> Self {
        Self(1 << one as u8)
    }

    /// These types and the others.
    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether a value of these types can be one of the others.
    pub const fn can_be(self, others: Self) -> bool {
        self.0 & others.0 != 0
    }

    /// Whether a value of these types is always one of the others.
    pub const fn is(self, others: Self) -> bool {
        self.0 & !others.0 == 0
    }

    /// Each of the types.
    pub fn iter(self) -> impl Iterator<Item = Type> {
        let all = [Type::String, Type::Float, Type::Int, Type::Boolean, Type::Tuple, Type::Empty];
        all.into_iter().filter(move |one| self.can_be(Self::of(*one)))
    }

    /// Those of these types that are among the others.
    fn among(self, others: Self) -> Self {
        Self(self.0 & others.0)
    }
}

impl From<Type> for Types {
    fn from(one: Type) -> Self {
        Self::of(one)
    }
}

impl BitOr for Types {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        self.or(other)
    }
}

impl fmt::Display for Types {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::ANY {
            return f.write_str("any type");
        }
        let count = self.iter().count();
        for (at, one) in self.iter().enumerate() {
            let before = match at {
                0 => "",
                at if at + 1 == count => " or ",
                _ => ", ",
            };
            write!(f, "{before}{one:?}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Types {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Types({self})")
    }
}

impl Compiler<'_> {
    /// Find mistakes that need the types of the variables, before there are any values, and the types that the result
    /// can have.
    ///
    /// `types` says what a variable can be, or `None` if there is none of that name. An error is about a part that fails
    /// whatever the values are, and says where it is. A part that an evaluation may skip counts as well, as in
    /// `false && 1 + "a"` with [`short_circuit`](Self::short_circuit). What depends on more than the types, such as a
    /// division by zero or a member that a list does not have, is not found here.
    ///
    /// The members of a list can be of any type. What a function of the caller's takes and gives is known if it was made
    /// with [`Function::typed`](crate::Function::typed). A [`strict`](Self::strict) compiler also refuses what it always
    /// does.
    ///
    /// ```
    /// use quickexpr::{Compiler, Types};
    ///
    /// let types = |name: &str| match name {
    ///     "age" => Some(Types::INT),
    ///     "country" => Some(Types::STRING),
    ///     _ => None,
    /// };
    /// let compiler = Compiler::new().names(&["age", "country"]);
    /// assert_eq!(compiler.check("age >= 18 && country == \"AU\"", types)?, Types::BOOLEAN);
    /// assert_eq!(compiler.check("if(age >= 18, age / 2, country)", types)?, Types::INT | Types::STRING);
    ///
    /// let text = "age >= 18 && country";
    /// let error = compiler.check(text, types).unwrap_err();
    /// assert_eq!(error.show(text).to_string(), "\
    /// Expected a Value::Boolean, but the type is String.
    ///   |
    /// 1 | age >= 18 && country
    ///   |              ^^^^^^^");
    /// # Ok::<(), quickexpr::Error>(())
    /// ```
    pub fn check(&self, text: &str, types: impl Fn(&str) -> Option<Types>) -> Result<Types, Error> {
        self.check_parts(&[Part::Text(text)], types)
    }

    /// The same for an expression in parts. The value of a slot can be what `types` says of its name in
    /// [`names`](Self::names), or anything if it has none.
    pub fn check_parts(&self, parts: &[Part<'_>], types: impl Fn(&str) -> Option<Types>) -> Result<Types, Error> {
        let compiler = self.locate_errors();
        let (mut text, mut slots) = (String::new(), Vec::new());
        let source = Source::new(parts, &mut text, &mut slots)?;
        // A strict compiler finds more mistakes, and has to be told of the variables for it.
        let names = if self.strict { identifiers(&compiler, source)? } else { Vec::new() };
        let known = names.iter().map(|identifier| identifier.name.as_str()).filter(|name| types(name).is_some());
        let known: Vec<&str> = known.chain(self.late_names.iter().copied()).collect();
        Compiler { late_names: &known, ..compiler }.compile_parts(parts)?;
        let syntax = Syntax::new(&compiler, source);
        let mut checker = Checker { compiler: &compiler, types, variables: HashMap::new(), skippable: 0, unnamed: false };
        checker.check(syntax.root())
    }
}

struct Checker<'c, F> {
    compiler: &'c Compiler<'c>,
    types: F,
    /// What the variables can be that were read or assigned so far.
    variables: HashMap<String, Types>,
    /// In how many operands that an evaluation may skip this is.
    skippable: usize,
    /// Whether there was an assignment to a name that is not known here, so that any variable can be anything.
    unnamed: bool,
}

/// A term whose operands are being looked at.
struct Open<'s> {
    term: Term<'s>,
    /// How many of the operands have been.
    done: usize,
    /// Where the types of its operands start.
    from: usize,
}

/// What is wrong, and with which operand if it is with one.
type Mistake = (Error, Option<usize>);

fn wrong(expected: Expected, actual: Types, operand: impl Into<Option<usize>>) -> Mistake {
    (Error::WrongType { expected, actual }, operand.into())
}

/// Those types of an operand that are expected.
fn take(types: Types, takes: Types, expected: Expected, operand: usize) -> Result<Types, Mistake> {
    match types.among(takes) {
        Types::NONE => Err(wrong(expected, types, operand)),
        some => Ok(some),
    }
}

impl<F: Fn(&str) -> Option<Types>> Checker<'_, F> {
    /// The operands of a term are looked at in the order in which an evaluation has their values. This does not
    /// recurse, as an expression can have any number of terms inside each other.
    fn check(&mut self, root: Term<'_>) -> Result<Types, Error> {
        let mut open = vec![Open { term: root, done: 0, from: 0 }];
        let mut types: Vec<Types> = Vec::new();
        while let Some(last) = open.last_mut() {
            let (term, done, from) = (last.term, last.done, last.from);
            if done > 0 && self.may_skip(term, done - 1) {
                self.skippable -= 1;
            }
            if let Some(operand) = term.operands().nth(done) {
                last.done += 1;
                if self.may_skip(term, done) {
                    self.skippable += 1;
                }
                open.push(Open { term: operand, done: 0, from: types.len() });
                continue;
            }
            let gives = self.term(term, &types[from..]).map_err(|(error, operand)| {
                let at = operand.and_then(|operand| term.operands().nth(operand)).unwrap_or(term).position();
                Span { start: at.start, end: at.end }.locate(error)
            })?;
            types.truncate(from);
            types.push(gives);
            open.pop();
        }
        Ok(types.pop().unwrap_or(Types::EMPTY))
    }

    /// Whether an evaluation may leave an operand out.
    fn may_skip(&self, term: Term<'_>, operand: usize) -> bool {
        self.compiler.short_circuit
            && match term.kind() {
                TermKind::Binary("&&" | "||") => operand == 1,
                TermKind::Call("if") => operand > 0 && term.operands().len() == 3,
                _ => false,
            }
    }

    /// The types of a term from those of its operands.
    fn term(&mut self, term: Term<'_>, operands: &[Types]) -> Result<Types, Mistake> {
        let count = |expected| match operands.len() == expected {
            true => Ok(()),
            false => Err((Error::MissingOperand { expected, actual: operands.len() }, None)),
        };
        match term.kind() {
            TermKind::Value(value) => Ok(value.type_of().into()),
            TermKind::Slot(slot) => {
                let named = self.compiler.names.get(slot).and_then(|name| (self.types)(name));
                Ok(named.unwrap_or(Types::ANY))
            }
            TermKind::Template => Ok(Types::STRING),
            TermKind::Name(name) => self.read(name).ok_or_else(|| (Error::UnknownVariable(name.into()), None)),
            // Its value is not asked for.
            TermKind::Target(_) => Ok(Types::STRING),
            TermKind::Unary(operator) => {
                count(1)?;
                match operator {
                    "-" => take(operands[0], Types::NUMBER, Expected::Number, 0),
                    _ => take(operands[0], Types::BOOLEAN, Expected::Boolean, 0),
                }
            }
            TermKind::Binary(operator) => {
                count(2)?;
                self.binary(operator, operands[0], operands[1])
            }
            TermKind::Assign(operator) => {
                count(2)?;
                self.assign(term, operator, operands)
            }
            TermKind::Call(name) => self.call(name, operands),
            TermKind::List => Ok(Types::TUPLE),
            TermKind::Index => {
                count(2)?;
                take(operands[0], Types::TUPLE, Expected::Tuple, 0)?;
                take(operands[1], Types::INT, Expected::Int, 1)?;
                Ok(Types::ANY)
            }
            TermKind::Chain => Ok(operands.last().copied().unwrap_or(Types::EMPTY)),
            TermKind::Unclosed => Ok(operands.first().copied().unwrap_or(Types::EMPTY)),
        }
    }

    /// The value of a name in the compiler's constants, if it is one of them and no slot.
    fn constant(&self, name: &str) -> Option<&Value<'_>> {
        let (_, value) = self.compiler.constants.iter().rfind(|(constant, _)| *constant == name)?;
        (!self.compiler.names.contains(&name)).then_some(value)
    }

    /// What a variable can be here. `None` if there is none of this name.
    fn read(&mut self, name: &str) -> Option<Types> {
        if let Some(value) = self.constant(name) {
            return Some(value.type_of().into());
        }
        if self.unnamed {
            return Some(Types::ANY);
        }
        if let Some(types) = self.variables.get(name) {
            return Some(*types);
        }
        let late = || self.compiler.late_names.contains(&name).then_some(Types::ANY);
        let types = (self.types)(name).or_else(late)?;
        self.variables.insert(name.into(), types);
        Some(types)
    }

    fn assign(&mut self, term: Term<'_>, operator: &str, operands: &[Types]) -> Result<Types, Mistake> {
        if self.compiler.read_only {
            return Err((Error::ReadOnly, None));
        }
        let target = term.operands().next().map(Term::kind);
        let name = match target {
            Some(TermKind::Target(name)) => Some(name),
            Some(TermKind::Value(Value::String(name))) => Some(&**name),
            _ => None,
        };
        take(operands[0], Types::STRING, Expected::String, 0)?;
        let Some(name) = name else {
            self.unnamed = true;
            return Ok(Types::EMPTY);
        };
        if self.constant(name).is_some() {
            return Err((Error::ReadOnly, None));
        }
        let old = self.read(name);
        let value = match (operator.trim_end_matches('='), old) {
            ("", _) => operands[1],
            (_, None) => return Err((Error::UnknownVariable(name.into()), Some(0))),
            (operator, Some(old)) => self.binary(operator, old, operands[1])?,
        };
        let new = match old {
            None => value,
            Some(old) if self.compiler.untyped_variables && self.skippable > 0 => old | value,
            Some(_) if self.compiler.untyped_variables => value,
            // The value has the type that the variable has already.
            Some(old) if value.can_be(old) => value.among(old),
            Some(old) => return Err(wrong(expected(old), value, 1)),
        };
        self.variables.insert(name.into(), new);
        Ok(Types::EMPTY)
    }

    fn binary(&self, operator: &str, left: Types, right: Types) -> Result<Types, Mistake> {
        let operands = [left, right];
        let both = |takes, expected| Ok((take(left, takes, expected, 0)?, take(right, takes, expected, 1)?));
        let numbers = |left: Types, right: Types| {
            let mut gives = Types::NONE;
            if left.can_be(Types::INT) && right.can_be(Types::INT) {
                gives = gives | Types::INT;
            }
            if left.can_be(Types::FLOAT) && right.can_be(Types::NUMBER) || left.can_be(Types::INT) && right.can_be(Types::FLOAT) {
                gives = gives | Types::FLOAT;
            }
            gives
        };
        match operator {
            "&&" | "||" => both(Types::BOOLEAN, Expected::Boolean).map(|_| Types::BOOLEAN),
            "==" | "!=" => Ok(Types::BOOLEAN),
            "^" => both(Types::NUMBER, Expected::Number).map(|_| Types::FLOAT),
            "/" if self.compiler.float_division => both(Types::NUMBER, Expected::Number).map(|_| Types::FLOAT),
            "-" | "*" | "/" | "%" => both(Types::NUMBER, Expected::Number).map(|(left, right)| numbers(left, right)),
            // Two numbers, or two strings.
            _ => {
                let joins = operator == "+" && self.compiler.join_values && operands.iter().any(|one| one.can_be(Types::STRING));
                let mut gives = numbers(left, right);
                if joins || operands.iter().all(|one| one.can_be(Types::STRING)) {
                    gives = gives | Types::STRING;
                }
                if gives == Types::NONE {
                    both(Types::NUMBER | Types::STRING, Expected::NumberOrString)?;
                    let expected = if left.can_be(Types::STRING) { Expected::String } else { Expected::Number };
                    return Err(wrong(expected, right, 1));
                }
                Ok(if operator == "+" { gives } else { Types::BOOLEAN })
            }
        }
    }

    fn call(&self, name: &str, arguments: &[Types]) -> Result<Types, Mistake> {
        // One argument is the value itself, and more are a list.
        let argument = match arguments {
            [] => Types::EMPTY,
            [one] => *one,
            _ => Types::TUPLE,
        };
        let one = |takes, expected| match arguments {
            [one] => take(*one, takes, expected, 0),
            _ => Some(argument.among(takes)).filter(|some| *some != Types::NONE).ok_or_else(|| wrong(expected, argument, None)),
        };
        // The members of the list. What is in one that a variable has is not known.
        let many = |takes: &[(Types, Expected)], fewest: usize| {
            let most = takes.len();
            match arguments {
                [list] if list.can_be(Types::TUPLE) => return Ok(vec![Types::ANY; most]),
                _ if !(fewest..=most).contains(&arguments.len()) => {
                    return Err((Error::MissingOperand { expected: most, actual: arguments.len() }, None));
                }
                _ => {}
            }
            let taken = arguments.iter().zip(takes).enumerate();
            taken.map(|(at, (types, (takes, expected)))| take(*types, *takes, *expected, at)).collect()
        };
        const NUMBER: (Types, Expected) = (Types::NUMBER, Expected::Number);
        const INT: (Types, Expected) = (Types::INT, Expected::Int);
        const STRING: (Types, Expected) = (Types::STRING, Expected::String);
        const TUPLE: (Types, Expected) = (Types::TUPLE, Expected::Tuple);
        const SCALAR: (Types, Expected) = (Types::SCALAR, Expected::Scalar);
        const BOOLEAN: (Types, Expected) = (Types::BOOLEAN, Expected::Boolean);
        const ANY: (Types, Expected) = (Types::ANY, Expected::Scalar);

        if let Some(function) = self.compiler.functions.iter().rfind(|function| function.name() == name) {
            match function.takes() {
                None => {}
                Some([]) => drop(one(Types::EMPTY, Expected::Empty)?),
                Some([takes]) => drop(one(*takes, expected(*takes))?),
                Some(takes) => {
                    let takes: Vec<_> = takes.iter().map(|takes| (*takes, expected(*takes))).collect();
                    many(&takes, takes.len())?;
                }
            }
            return Ok(function.gives());
        }
        let Some(function) = self.compiler.builtin(name) else {
            return match self.compiler.late_names.contains(&name) {
                true => Ok(Types::ANY),
                false => Err((Error::UnknownFunction(name.into()), None)),
            };
        };
        match function.kind() {
            Kind::Float(_) => one(NUMBER.0, NUMBER.1).map(|_| Types::FLOAT),
            Kind::Test(_) => one(NUMBER.0, NUMBER.1).map(|_| Types::BOOLEAN),
            Kind::Floats(_) => many(&[NUMBER, NUMBER], 2).map(|_| Types::FLOAT),
            Kind::Ints(_) => many(&[INT, INT], 2).map(|_| Types::INT),
            Kind::BitNot => one(INT.0, INT.1),
            Kind::Abs => one(NUMBER.0, NUMBER.1),
            Kind::TypeOf | Kind::Text => Ok(Types::STRING),
            Kind::Min | Kind::Max | Kind::IntegerMin | Kind::IntegerMax => {
                one(TUPLE.0, TUPLE.1)?;
                let integer = matches!(function, Builtin::IntegerMin | Builtin::IntegerMax);
                let mut gives = if integer { Types::INT } else { Types::NONE };
                match arguments {
                    [_] => gives = Types::NUMBER,
                    many => {
                        for (at, types) in many.iter().enumerate() {
                            gives = gives | take(*types, NUMBER.0, NUMBER.1, at)?;
                        }
                    }
                }
                Ok(gives)
            }
            Kind::If => many(&[BOOLEAN, ANY, ANY], 3).map(|taken| taken[1] | taken[2]),
            Kind::Contains => many(&[TUPLE, SCALAR], 2).map(|_| Types::BOOLEAN),
            Kind::ContainsAny => many(&[TUPLE, TUPLE], 2).map(|_| Types::BOOLEAN),
            Kind::Len | Kind::LenOfCharacters => one(Types::STRING | Types::TUPLE, Expected::StringOrTuple).map(|_| Types::INT),
            Kind::Lowercase | Kind::Uppercase | Kind::Trim => one(STRING.0, STRING.1),
            Kind::Substring | Kind::SubstringOfCharacters => many(&[STRING, INT, INT], 2).map(|_| Types::STRING),
            #[cfg(feature = "regex")]
            Kind::RegexMatches => many(&[STRING, STRING], 2).map(|_| Types::BOOLEAN),
            #[cfg(feature = "regex")]
            Kind::RegexReplace => many(&[STRING, STRING, STRING], 3).map(|_| Types::STRING),
            #[cfg(feature = "rand")]
            Kind::Random => one(Types::EMPTY, Expected::Empty).map(|_| Types::FLOAT),
        }
    }
}

/// How an error names what is wanted.
fn expected(types: Types) -> Expected {
    match types {
        Types::STRING => Expected::String,
        Types::FLOAT => Expected::Float,
        Types::INT => Expected::Int,
        Types::BOOLEAN => Expected::Boolean,
        Types::TUPLE => Expected::Tuple,
        Types::EMPTY => Expected::Empty,
        Types::NUMBER => Expected::Number,
        types => Expected::OneOf(types),
    }
}
