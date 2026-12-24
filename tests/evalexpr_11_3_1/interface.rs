//! What evalexpr 11.3.1's `tests/integration.rs` checks of its Rust interface, in the terms of ours: the same
//! abilities, and the same expressions, results and errors.
//!
//! evalexpr is copyright (c) 2019 Sebastian Schmidt, MIT licence: see `LICENSE` in this directory.

use quickexpr::{
    eval, eval_with, Compiler, Error, Expected, Expr, Function, Role, Source, Store, TermKind, Type, Value, Variables,
};

fn number(argument: &Value<'_>, int: fn(i64) -> i64, float: fn(f64) -> f64) -> Result<Value<'static>, Error> {
    match argument {
        Value::Int(value) => Ok(Value::Int(int(*value))),
        value => value.as_number().map(|value| Value::Float(float(value))),
    }
}

#[test]
fn functions() {
    let functions = [Function::new("sub2", |argument| number(argument, |v| v - 2, |v| v - 2.0))];
    let compiler = Compiler::new().functions(&functions);
    let variables = Variables::from([("five", 5)]);
    for (text, result) in [("sub2 5", 3), ("sub2(5)", 3), ("sub2 five", 3), ("sub2(five)", 3), ("sub2(3) + five", 6)] {
        assert_eq!(compiler.compile(text).unwrap().eval_with(&variables), Ok(Value::Int(result)), "{text}");
    }
}

#[test]
fn functions_of_many_arguments() {
    let functions = [
        Function::new("sub2", |argument| number(argument, |v| v - 2, |v| v - 2.0)),
        Function::new("avg", |argument| match argument.as_array()? {
            [Value::Int(a), Value::Int(b)] => Ok(Value::Int((a + b) / 2)),
            [a, b] => Ok(Value::Float((a.as_number()? + b.as_number()?) / 2.0)),
        }),
        Function::new("muladd", |argument| match argument.as_array()? {
            [Value::Int(a), Value::Int(b), Value::Int(c)] => Ok(Value::Int(a * b + c)),
            [a, b, c] => Ok(Value::Float(a.as_number()? * b.as_number()? + c.as_number()?)),
        }),
        Function::new("count", |argument| {
            Ok(Value::Int(match argument {
                Value::Tuple(list) => list.len() as i64,
                Value::Empty => 0,
                _ => 1,
            }))
        }),
        Function::typed("function_four", || 4),
    ];
    let compiler = Compiler::new().functions(&functions);
    for (text, result) in [
        ("avg(7, 5)", 6),
        ("avg(sub2 5, 5)", 4),
        ("sub2(avg(3, 6))", 2),
        ("sub2 avg(3, 6)", 2),
        ("muladd(3, 6, -4)", 14),
        ("count()", 0),
        ("count((1, 2, 3))", 3),
        ("count(3, 5.5, 2)", 3),
        ("count 5", 1),
        ("function_four()", 4),
    ] {
        assert_eq!(compiler.compile(text).unwrap().eval(&[]), Ok(Value::Int(result)), "{text}");
    }
}

/// Also after what has them was cloned.
#[test]
fn functions_that_capture() {
    let (three, four) = (3, 4);
    let functions = [
        Function::new("mult_3", move |argument| match argument {
            Value::Int(int) => Ok(Value::Int(int * three)),
            other => Ok(Value::Float(other.as_number()? * three as f64)),
        }),
        Function::typed("function_four", move || four),
    ];
    let variables = Variables::from([("variable_five", 5)]);
    let (functions_too, variables_too) = (functions.clone(), variables.clone());
    assert_eq!(format!("{functions:?} {variables:?}"), format!("{functions_too:?} {variables_too:?}"));
    assert_eq!(variables_too.get("variable_five"), Some(&Value::Int(5)));
    for functions in [functions, functions_too] {
        let compiler = Compiler::new().functions(&functions);
        for (text, result) in [("mult_3 2", 6), ("mult_3(3)", 9), ("mult_3(function_four())", 12)] {
            assert_eq!(compiler.compile(text).unwrap().clone().eval_with(&variables_too), Ok(Value::Int(result)), "{text}");
        }
    }
}

#[test]
fn builtin_functions_switched_off() {
    assert_eq!(eval_with("max(1,3)", &Variables::new()), Ok(Value::Int(3)));
    let none = Compiler::new().builtins(&[]);
    assert_eq!(none.compile("max(1,3)").unwrap().eval(&[]), Err(Error::UnknownFunction("max".into())));
}

#[test]
fn nothing_is_known() {
    assert_eq!(().get("abc"), Ok(None));
    assert_eq!(eval("abc()"), Err(Error::UnknownFunction("abc".into())));
}

#[test]
fn variables_keep_their_type() {
    let int = |actual: f64| Err(Error::Expected { expected: Expected::Int, actual: Box::new(Value::Float(actual)) });
    let mut variables = Variables::from([("a", Value::Int(5)), ("b", Value::Float(5.0))]);
    for (text, result) in [
        ("a = 4", Ok(Value::Empty)),
        ("a = 4.0", int(4.0)),
        ("a += 4.0", int(8.0)),
        ("a -= 4.0", int(0.0)),
        ("a *= 4.0", int(16.0)),
        ("a /= 4.0", int(1.0)),
        ("a %= 4.0", int(0.0)),
        ("a ^= 4.0", int(256.0)),
        ("b = 4.0", Ok(Value::Empty)),
        ("b = 4", Err(Error::Expected { expected: Expected::Float, actual: Box::new(Value::Int(4)) })),
        ("b += 4", Ok(Value::Empty)),
        ("b -= 4", Ok(Value::Empty)),
        ("b *= 4", Ok(Value::Empty)),
        ("b /= 4", Ok(Value::Empty)),
        ("b %= 4", Ok(Value::Empty)),
        ("b ^= 4", Ok(Value::Empty)),
    ] {
        assert_eq!(quickexpr::eval_mut(text, &mut variables), result, "{text}");
    }
}

#[test]
fn errors() {
    let wrong = |expected, actual: Value<'static>| Error::Expected { expected, actual: Box::new(actual) };
    assert_eq!(eval("a = true + \"4\""), Err(wrong(Expected::NumberOrString, true.into())));
    assert_eq!(eval("a = true && \"4\""), Err(wrong(Expected::Boolean, "4".into())));
    assert_eq!(eval("4").unwrap().as_tuple(), Err(wrong(Expected::Tuple, 4.into())));
    let two: Value = vec![4.into(), 5.into()].into();
    assert_eq!(two.as_array::<3>(), Err(wrong(Expected::TupleOf { min: 3, max: 3 }, two.clone())));
    assert_eq!(eval("4").unwrap().as_empty(), Err(wrong(Expected::Empty, 4.into())));
    assert_eq!(eval("&"), Err(Error::PartialOperator { first: '&', second: None }));
}

#[test]
fn identifiers() {
    let expr = Expr::new("writevar = 5 + 3 + fun(4) + var").unwrap();
    let names = |roles: &[Role]| -> Vec<String> {
        let identifiers = expr.identifiers().into_iter();
        identifiers.filter(|identifier| roles.contains(&identifier.role)).map(|identifier| identifier.name).collect()
    };
    let all: Vec<String> = expr.identifiers().into_iter().map(|identifier| identifier.name).collect();
    assert_eq!(all, ["writevar", "fun", "var"]);
    assert_eq!(names(&[Role::Read, Role::Assign]), ["writevar", "var"]);
    assert_eq!(names(&[Role::Read]), ["var"]);
    assert_eq!(names(&[Role::Assign]), ["writevar"]);
    assert_eq!(names(&[Role::Call]), ["fun"]);
}

#[test]
fn types_of_values() {
    let values: [Value; 6] = ["".into(), 0.0.into(), 0.into(), true.into(), Value::Tuple(Vec::new()), Value::Empty];
    let types = [Type::String, Type::Float, Type::Int, Type::Boolean, Type::Tuple, Type::Empty];
    for (value, of) in values.iter().zip(types) {
        assert_eq!(value.type_of(), of);
        assert_eq!(value.as_number().is_ok(), matches!(of, Type::Float | Type::Int));
        assert_eq!(value.as_empty().is_ok(), of == Type::Empty);
        let wrong = |expected| Error::Expected { expected, actual: Box::new(value.clone().into_owned()) };
        match of {
            Type::Float => assert_eq!(value.as_float(), Ok(0.0)),
            _ => assert_eq!(value.as_float(), Err(wrong(Expected::Float))),
        }
        match of {
            Type::Tuple => assert_eq!((value.as_tuple(), value.as_array::<0>()), (Ok(&[][..]), Ok(&[]))),
            _ => assert_eq!((value.as_tuple(), value.as_array::<0>()), (Err(wrong(Expected::Tuple)), Err(wrong(Expected::Tuple)))),
        }
        if of != Type::Empty {
            assert_eq!(value.as_empty(), Err(wrong(Expected::Empty)));
        }
    }
}

#[test]
fn values_into_the_types_of_rust() {
    let list = Value::Tuple(vec![Value::String("abc".into())]);
    let values: [Value; 6] = ["abc".into(), 1.3.into(), 13.into(), true.into(), list, Value::Empty];
    for (at, value) in values.iter().enumerate() {
        let one = |is: usize, expected| match at == is {
            true => Ok(()),
            false => Err(Error::Expected { expected, actual: Box::new(value.clone().into_owned()) }),
        };
        let v = || value.clone();
        assert_eq!(String::try_from(v()).map(|text| assert_eq!(text, "abc")), one(0, Expected::String));
        assert_eq!(v().as_float().map(|float| assert_eq!(float, 1.3)), one(1, Expected::Float));
        assert_eq!(i64::try_from(v()).map(|int| assert_eq!(int, 13)), one(2, Expected::Int));
        assert_eq!(bool::try_from(v()).map(|yes| assert!(yes)), one(3, Expected::Boolean));
        assert_eq!(Vec::try_from(v()).map(|list| assert_eq!(list, [Value::from("abc")])), one(4, Expected::Tuple));
        assert_eq!(v().as_empty(), one(5, Expected::Empty));
    }
}

#[test]
fn an_assignment_writes_a_name() {
    let expr = Expr::new("a = 1").unwrap();
    let mut variables = Variables::new();
    expr.eval_mut(&mut variables).unwrap();
    assert_eq!(variables.get("a"), Some(&Value::Int(1)));
    let syntax = expr.syntax();
    let kinds: Vec<TermKind> = syntax.root().iter().map(|term| term.kind()).collect();
    assert_eq!(kinds, [TermKind::Assign("="), TermKind::Target("a"), TermKind::Value(&Value::Int(1))]);
}

#[test]
fn variables_are_a_collection() {
    let mut variables = Variables::new();
    quickexpr::eval_mut("a = 5; b = 5.0", &mut variables).unwrap();
    let all: Vec<_> = variables.iter().map(|(name, value)| (name, value.clone())).collect();
    assert_eq!(all, [("a", 5.into()), ("b", 5.0.into())]);
    let names: Vec<_> = variables.iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["a", "b"]);

    // Functions are the compiler's, so clearing the variables leaves them.
    let functions = [Function::new("abc", |input| Ok(input.to_string().into()))];
    let compiler = Compiler::new().functions(&functions);
    variables.insert("abc", "def");
    variables.insert("five", 5);
    assert_eq!(compiler.compile("abc(five)").unwrap().eval_with(&variables), Ok("5".into()));
    variables.clear();
    assert_eq!((variables.get("abc"), variables.get("five")), (None, None));
    assert_eq!(compiler.compile("abc(5)").unwrap().eval_with(&variables), Ok("5".into()));
    assert_eq!(eval_with("abc(5)", &variables), Err(Error::UnknownFunction("abc".into())));
}

/// Where values are kept is up to the program, as in a context of its own.
#[test]
fn a_store_of_ones_own() {
    #[derive(Default)]
    struct One(Option<Value<'static>>);
    impl Source for One {
        fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
            Ok(self.0.clone().filter(|_| name == "a"))
        }
    }
    impl Store for One {
        fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
            match name {
                "a" => self.0 = Some(value),
                _ => return Err(Error::ReadOnly),
            }
            Ok(())
        }
    }
    let mut one = One::default();
    assert_eq!(quickexpr::eval_mut("a = 2 + 4 * 2; a", &mut one), Ok(10.into()));
    assert_eq!(quickexpr::eval_mut("b = 1", &mut one), Err(Error::ReadOnly));
}
