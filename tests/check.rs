//! [`Compiler::check`]: what it finds is a mistake whatever the values are, and what it says of the result is so.

#[path = "common/times.rs"]
mod times;

use quickexpr::{Compiler, Error, Expected, FromValue, Function, Part, ToValue, Type, Types, Value, Variables};
use times::times;

/// The names of the tests: each has its type's first letter.
fn types(name: &str) -> Option<Types> {
    Some(match name {
        "i" => Types::INT,
        "f" => Types::FLOAT,
        "n" => Types::NUMBER,
        "s" => Types::STRING,
        "b" => Types::BOOLEAN,
        "t" => Types::TUPLE,
        "e" => Types::EMPTY,
        "any" => Types::ANY,
        "s.or.i" => Types::STRING | Types::INT,
        _ => return None,
    })
}

#[track_caller]
fn gives(compiler: Compiler<'_>, text: &str, expected: Types) {
    assert_eq!(compiler.check(text, types), Ok(expected), "{text}");
}

#[test]
fn the_type_of_the_result() {
    let plain = Compiler::new();
    for (text, expected) in [
        ("1", Types::INT),
        ("", Types::EMPTY),
        ("()", Types::EMPTY),
        ("i + i", Types::INT),
        ("i + f", Types::FLOAT),
        ("i + n", Types::NUMBER),
        ("f * n", Types::FLOAT),
        ("s + s", Types::STRING),
        ("any + any", Types::NUMBER | Types::STRING),
        ("any + s", Types::STRING),
        ("any + i", Types::NUMBER),
        ("any - any", Types::NUMBER),
        ("-any", Types::NUMBER),
        ("-i", Types::INT),
        ("i / 2", Types::INT),
        ("i ^ 2", Types::FLOAT),
        ("!any", Types::BOOLEAN),
        ("any && any", Types::BOOLEAN),
        ("t == 1", Types::BOOLEAN),
        ("s.or.i < 3", Types::BOOLEAN),
        ("if(b, i, s)", Types::INT | Types::STRING),
        ("if(b, i, s) == 3", Types::BOOLEAN),
        ("if any", Types::ANY),
        ("min(i, 2)", Types::INT),
        ("min(i, f)", Types::NUMBER),
        ("max t", Types::NUMBER),
        ("floor(i)", Types::FLOAT),
        ("math::abs(i)", Types::INT),
        ("math::atan2(i, f)", Types::FLOAT),
        ("math::is_nan(f)", Types::BOOLEAN),
        ("bitand(i, 1)", Types::INT),
        ("bitnot i", Types::INT),
        ("len(any)", Types::INT),
        ("typeof(e)", Types::STRING),
        ("str::from(t)", Types::STRING),
        ("str::trim(s)", Types::STRING),
        ("str::substring(s, 1)", Types::STRING),
        ("str::substring(s, i, 2)", Types::STRING),
        ("contains((1, 2), s.or.i)", Types::BOOLEAN),
        ("contains_any(t, any)", Types::BOOLEAN),
        ("(1, s)", Types::TUPLE),
        ("i; s", Types::STRING),
        ("i;", Types::EMPTY),
        ("i = 3", Types::EMPTY),
        ("x = 1; x", Types::INT),
        ("x = i; x *= 2; x + 0.5", Types::FLOAT),
        ("any = 1; any", Types::INT),
        ("s.or.i = 1; s.or.i", Types::INT),
    ] {
        gives(plain, text, expected);
    }
    gives(plain.float_division(), "i / 2", Types::FLOAT);
    gives(plain.join_values(), "i + s", Types::STRING);
    gives(plain.join_values(), "i + any", Types::NUMBER | Types::STRING);
    gives(plain.join_values(), "t + s", Types::STRING);
    gives(plain.short_names(), "sqrt(i)", Types::FLOAT);
    gives(plain.square_brackets(), "[i]", Types::TUPLE);
    gives(plain.square_brackets(), "t[i] + 1", Types::NUMBER);
    gives(plain.integer_min_max(), "min(f, f)", Types::NUMBER);
    gives(plain.untyped_variables(), "i = s; i", Types::STRING);
    gives(plain.untyped_variables().short_circuit(), "b && (i = s; true); i", Types::STRING | Types::INT);
    gives(plain.untyped_variables().short_circuit(), "if(b, i = s, ()); i", Types::STRING | Types::INT);
    gives(plain.constants(&[("rate", Value::Float(0.5))]), "i * rate", Types::FLOAT);
    // A name that is a slot too is the slot.
    let both = plain.constants(&[("i", Value::Float(0.5))]);
    gives(both, "i", Types::FLOAT);
    gives(both.names(&["i"]), "i = i + 1; i", Types::INT);
    gives(plain.late_names(&["later"]), "later + 1", Types::NUMBER);
    gives(plain.late_names(&["later"]), "later(1)", Types::ANY);
}

#[track_caller]
fn refuses(compiler: Compiler<'_>, text: &str, part: &str, expected: Error) {
    let error = compiler.check(text, types).unwrap_err();
    let position = error.position().unwrap_or_else(|| panic!("{text}: {error}"));
    assert_eq!((&text[position], error.without_position()), (part, expected), "{text}");
}

#[test]
fn what_can_never_be_right() {
    let plain = Compiler::new();
    let wrong = |expected, actual| Error::WrongType { expected, actual };
    for (text, part, error) in [
        ("i && b", "i", wrong(Expected::Boolean, Types::INT)),
        ("b || (i > 1 && s)", "s", wrong(Expected::Boolean, Types::STRING)),
        ("i + s", "s", wrong(Expected::Number, Types::STRING)),
        ("s + (i * 2)", "i * 2", wrong(Expected::String, Types::INT)),
        ("t + 1", "t", wrong(Expected::NumberOrString, Types::TUPLE)),
        ("i < s", "s", wrong(Expected::Number, Types::STRING)),
        ("-(s)", "s", wrong(Expected::Number, Types::STRING)),
        ("!n", "n", wrong(Expected::Boolean, Types::NUMBER)),
        ("if(i, 1, 2)", "i", wrong(Expected::Boolean, Types::INT)),
        ("str::trim(i) == s", "i", wrong(Expected::String, Types::INT)),
        ("min(i, s)", "s", wrong(Expected::Number, Types::STRING)),
        ("min(i)", "i", wrong(Expected::Tuple, Types::INT)),
        ("floor(1, 2)", "floor(1, 2)", wrong(Expected::Number, Types::TUPLE)),
        ("math::pow(2)", "math::pow(2)", Error::MissingOperand { expected: 2, actual: 1 }),
        ("contains(s, 1)", "s", wrong(Expected::Tuple, Types::STRING)),
        ("contains(t, (1, 2))", "1, 2", wrong(Expected::Scalar, Types::TUPLE)),
        ("1 + nothing", "nothing", Error::UnknownVariable("nothing".into())),
        ("i + nothing(1)", "nothing(1)", Error::UnknownFunction("nothing".into())),
        ("i = \"a\"", "\"a\"", wrong(Expected::Int, Types::STRING)),
        ("x = 1; x = true", "true", wrong(Expected::Int, Types::BOOLEAN)),
        ("i += 0.5", "0.5", wrong(Expected::Int, Types::FLOAT)),
        ("x += 1", "x", Error::UnknownVariable("x".into())),
        ("s.or.i - \"a\"", "\"a\"", wrong(Expected::Number, Types::STRING)),
        ("i *", "i *", Error::MissingOperand { expected: 2, actual: 1 }),
    ] {
        refuses(plain, text, part, error);
    }
    refuses(plain.square_brackets(), "t[s]", "s", wrong(Expected::Int, Types::STRING));
    refuses(plain.short_circuit(), "false && 1 + \"a\"", "\"a\"", wrong(Expected::Number, Types::STRING));
    refuses(plain.read_only(), "x = 1", "x = 1", Error::ReadOnly);
    let zero = Error::Arithmetic { operator: '/', left: 1, right: 0 };
    refuses(plain.strict(), "i > 1 && 1 / 0 == i", "1 / 0", zero);
    gives(plain, "i > 1 && 1 / 0 == i", Types::BOOLEAN);
    gives(plain.strict(), "i > 1 && s == \"a\"", Types::BOOLEAN);
    refuses(plain.strict(), "i + nothing", "nothing", Error::UnknownVariable("nothing".into()));
    // An error of the text itself.
    assert_eq!(plain.check("(1", types).unwrap_err().without_position(), Error::UnmatchedOpening);
    let error = plain.check("i && b", types).unwrap_err();
    assert_eq!(error.to_string(), "Expected a Value::Boolean, but the type is Int. (at 0..1)");
}

#[test]
fn functions_of_the_caller() {
    struct Celsius(f64);
    impl FromValue for Celsius {
        fn from_value(value: &Value<'_>) -> Result<Self, Error> {
            value.as_number().map(Celsius)
        }
        fn takes() -> Types {
            Types::NUMBER
        }
    }
    impl ToValue for Celsius {
        fn to_value(&self) -> Value<'_> {
            Value::Float(self.0)
        }
        fn gives() -> Types {
            Types::FLOAT
        }
    }
    let functions = [
        Function::typed("round_to", |value: f64, digits: u8| (value * f64::from(digits)).round()),
        Function::typed("size", |value: i64| if value > 9 { "large" } else { "small" }),
        Function::typed("find", |name: &str| (name == "a").then_some(1u64)),
        Function::typed("sum", |numbers: Vec<f64>| Ok::<f64, Error>(numbers.iter().sum())),
        Function::typed("now", || 12),
        Function::typed("warmer", |by: Celsius| Celsius(by.0 + 1.0)),
        Function::new("own", |v| Ok(v.clone().into_owned())),
    ];
    let compiler = Compiler::new().functions(&functions);
    gives(compiler, "round_to(i, 2)", Types::FLOAT);
    gives(compiler, "round_to(any, any)", Types::FLOAT);
    gives(compiler, "round_to any", Types::FLOAT);
    gives(compiler, "size(i) + s", Types::STRING);
    gives(compiler, "find(s)", Types::NUMBER | Types::EMPTY);
    gives(compiler, "sum(1, 2)", Types::FLOAT);
    gives(compiler, "now()", Types::INT);
    gives(compiler, "warmer(i)", Types::FLOAT);
    gives(compiler, "own(i, 2)", Types::ANY);
    let wrong = |expected, actual| Error::WrongType { expected, actual };
    refuses(compiler, "round_to(s, 2)", "s", wrong(Expected::Number, Types::STRING));
    refuses(compiler, "round_to(1)", "round_to(1)", Error::MissingOperand { expected: 2, actual: 1 });
    refuses(compiler, "size(f)", "f", wrong(Expected::Int, Types::FLOAT));
    refuses(compiler, "size(1, 2)", "size(1, 2)", wrong(Expected::Int, Types::TUPLE));
    refuses(compiler, "now(1)", "1", wrong(Expected::Empty, Types::INT));
    refuses(compiler, "warmer(s)", "s", wrong(Expected::Number, Types::STRING));
    refuses(compiler, "size(i) + 1", "1", wrong(Expected::String, Types::INT));
}

#[test]
fn slots() {
    let compiler = Compiler::new().names(&["i", "s"]);
    let check = |parts: &[Part<'_>]| compiler.check_parts(parts, types).map_err(Error::without_position);
    assert_eq!(check(&[Part::Slot(0), Part::Text(" * 2")]), Ok(Types::INT));
    assert_eq!(check(&[Part::Slot(1), Part::Text(" * 2")]), Err(Error::WrongType { expected: Expected::Number, actual: Types::STRING }));
    assert_eq!(check(&[Part::Slot(2), Part::Text(" * 2")]), Ok(Types::NUMBER));
    assert_eq!(check(&[Part::Text("\"a"), Part::Slot(0), Part::Text("\"")]), Ok(Types::STRING));
}

#[test]
fn sets_of_types() {
    assert_eq!(Types::ANY.to_string(), "any type");
    assert_eq!((Types::EMPTY | Types::INT).to_string(), "Int or Empty");
    assert_eq!(Types::NUMBER.iter().collect::<Vec<_>>(), [Type::Float, Type::Int]);
    assert!(Types::INT.is(Types::NUMBER) && !Types::NUMBER.is(Types::INT) && Types::NUMBER.can_be(Types::INT));
    for one in Types::ANY.iter() {
        assert_eq!(Types::from(one).iter().collect::<Vec<_>>(), [one]);
    }
}

#[test]
fn any_depth() {
    let n = 100_000;
    let text = format!("{}i{}", "-(".repeat(n), ")".repeat(n));
    let compiler = Compiler::evalexpr_11();
    let small = std::thread::Builder::new().stack_size(256 << 10);
    let checked = small.spawn(move || compiler.check(&text, types)).unwrap().join().unwrap();
    assert_eq!(checked, Ok(Types::INT));
}

#[test]
fn an_evaluation_agrees() {
    const NAMES: [&str; 9] = ["i", "f", "n", "s", "b", "t", "e", "any", "s.or.i"];
    const VALUES: [&str; 12] = ["1", "0", "2.5", "\"a\"", "\"\"", "true", "false", "()", "(1, \"a\")", "x", "y", "3"];
    const BINARY: [&str; 15] = ["+", "+", "-", "*", "/", "%", "^", "==", "!=", "<", ">=", "&&", "||", ", ", "; "];
    const CALLS: [&str; 22] = [
        "min",
        "max",
        "if",
        "if",
        "len",
        "typeof",
        "floor",
        "math::abs",
        "math::pow",
        "math::is_nan",
        "bitand",
        "bitnot",
        "contains",
        "contains_any",
        "str::trim",
        "str::from",
        "str::substring",
        "str::to_uppercase",
        "typed",
        "typed_list",
        "typed_option",
        "own",
    ];
    struct Random(u64);
    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            ((self.0 >> 11) % n as u64) as usize
        }
        fn expression(&mut self, depth: usize) -> String {
            if depth == 0 || self.below(4) == 0 {
                return match self.below(3) {
                    0 => VALUES[self.below(VALUES.len())].into(),
                    _ => NAMES[self.below(NAMES.len())].into(),
                };
            }
            match self.below(12) {
                0..=5 => {
                    let operator = BINARY[self.below(BINARY.len())];
                    format!("({} {operator} {})", self.expression(depth - 1), self.expression(depth - 1))
                }
                6 => format!("{}{}", ["-", "!"][self.below(2)], self.expression(depth - 1)),
                7 => {
                    let name = ["x", "y", NAMES[self.below(NAMES.len())]][self.below(3)];
                    let operator = ["=", "=", "+=", "*=", "&&="][self.below(5)];
                    format!("({name} {operator} {}; {})", self.expression(depth - 1), self.expression(depth - 1))
                }
                8 => format!("({})[{}]", self.expression(depth - 1), self.expression(depth - 1)),
                _ => {
                    let arguments: Vec<_> = (0..self.below(4)).map(|_| self.expression(depth - 1)).collect();
                    format!("{}({})", CALLS[self.below(CALLS.len())], arguments.join(", "))
                }
            }
        }
        fn value(&mut self, types: Types) -> Value<'static> {
            let types: Vec<Type> = types.iter().collect();
            match types[self.below(types.len())] {
                Type::Int => Value::Int([0, 1, 2, -7][self.below(4)]),
                Type::Float => Value::Float([0.0, 1.5, f64::NAN][self.below(3)]),
                Type::String => ["", "a", "b c"][self.below(3)].into(),
                Type::Boolean => Value::Boolean(self.below(2) == 0),
                Type::Tuple => match self.below(4) {
                    0 => Value::Tuple(Vec::new()),
                    1 => vec![Value::Boolean(true), 2.into(), "a".into()].into(),
                    2 => vec![Value::Int(1), Value::Float(2.5)].into(),
                    _ => vec!["a b".into(), Value::Int(1)].into(),
                },
                Type::Empty => Value::Empty,
            }
        }
    }
    let functions = [
        Function::typed("typed", |number: f64, text: &str| format!("{number}{text}")),
        Function::typed("typed_list", |numbers: Vec<i32>| numbers.len()),
        Function::typed("typed_option", |number: Option<u8>| number.map(f32::from)),
        Function::new("own", |v| Ok(v.clone().into_owned())),
    ];
    let plain = Compiler::new().functions(&functions).square_brackets();
    let compilers = [
        plain,
        plain.untyped_variables(),
        plain.join_values().float_division(),
        plain.integer_min_max().decimal().untyped_variables(),
        plain.short_circuit(),
        plain.short_circuit().untyped_variables(),
    ];
    let mut random = Random(88_172_645_463_325_252);
    let (mut right, mut refused, mut exact) = (0, 0, 0);
    for turn in 0..times(60_000, 1_500_000) {
        let compiler = compilers[turn % compilers.len()];
        let depth = 1 + random.below(4);
        let text = random.expression(depth);
        let Ok(expr) = compiler.compile(&text) else { continue };
        let checked = compiler.check(&text, types);
        for _ in 0..4 {
            let mut variables: Variables = NAMES.iter().map(|name| (*name, random.value(types(name).unwrap()))).collect();
            let given = format!("{text} with {variables:?}");
            match (&checked, expr.eval_mut(&mut variables)) {
                (Ok(types), Ok(value)) => {
                    assert!(types.can_be(value.type_of().into()), "{given}: {value:?}, not {types}");
                    right += 1;
                    exact += usize::from(types.iter().count() == 1);
                }
                // An evaluation may not get to the mistake.
                (Err(error), Ok(value)) => assert!(turn % compilers.len() >= 4, "{given}: {value:?}, not {error}"),
                (Err(_), Err(_)) => refused += 1,
                // It is about the values, or a list's members.
                (Ok(_), Err(_)) => {}
            }
        }
    }
    println!("{right} right, {exact} of them exact, {refused} refused");
    assert!(right > 1000 && exact > right / 2 && refused > 1000, "{right}, {exact}, {refused}");
}
