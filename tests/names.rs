//! Which names an expression has, other names for them, and which there are.

use quickexpr::{Compiler, Error, Expr, Function, Part, Role, Value};

fn names(expr: &Expr) -> Vec<(String, Role, &str)> {
    let text = expr.text();
    expr.identifiers().into_iter().map(|i| (i.name, i.role, text.get(i.position).unwrap())).collect()
}

#[test]
fn every_role() {
    use Role::*;
    let expr = Expr::new("a = b; c += 1; min(a, c) + len \"x\" - f a + true + 0x1f + 1e3 + inf + g()").unwrap();
    let all: Vec<_> = names(&expr).into_iter().map(|(name, role, _)| (name, role)).collect();
    let is = [
        ("a", Assign),
        ("b", Read),
        ("c", Assign),
        ("min", Call),
        ("a", Read),
        ("c", Read),
        ("len", Call),
        ("f", Call),
        ("a", Read),
        ("g", Call),
    ];
    assert_eq!(all, is.map(|(name, role)| (name.to_string(), role)));
}

#[test]
fn names_with_comments_in_them_and_brackets() {
    let expr = Expr::new("pri/* the */ce + a[0]").unwrap();
    assert_eq!(names(&expr), [("price".into(), Role::Read, "pri/* the */ce"), ("a[0]".into(), Role::Read, "a[0]")]);
    let expr = Compiler::new().square_brackets().compile("a[b][\"c\"]").unwrap();
    assert_eq!(names(&expr).len(), 2);
}

#[test]
fn names_around_slots() {
    let parts = [Part::Text("a + "), Part::Slot(0), Part::Text(" + \"b "), Part::Slot(1), Part::Text("\" + c")];
    let expr = Compiler::new().compile_parts(&parts).unwrap();
    assert_eq!(names(&expr), [("a".into(), Role::Read, "a"), ("c".into(), Role::Read, "c")]);
}

#[test]
fn an_expression_that_always_fails_has_names_too() {
    let expr = Expr::new("1 / 0 + a + len b").unwrap();
    assert_eq!(expr.identifiers()[0].name, "a");
}

#[test]
fn renaming() {
    let compiler = Compiler::new();
    let rename = |text: &str, to: &'static str| compiler.rename(text, |_| Some(to.into()));
    assert_eq!(rename("a", "b"), Ok("b".into()));
    assert_eq!(rename(" a/**/b + \"a\" // a\n * é", "x.y"), Ok(" x.y + \"a\" // a\n * x.y".into()));
    assert_eq!(rename("1 + 2", "b"), Ok("1 + 2".into()));
    for not in ["", " ", "a b", " a", "a ", "1", "0x1", "true", "a+", "\"a\"", "a/**/b", "a//", "inf", "(a)"] {
        assert_eq!(rename("a", not), Err(Error::InvalidName(not.into())), "{not:?}");
    }
    assert_eq!(rename("a + \"", "b"), Err(Error::UnmatchedQuote));
    assert_eq!(rename("a", "b[0]"), Ok("b[0]".into()));
    assert!(compiler.square_brackets().rename("a", |_| Some("b[0]".into())).is_err());
}

#[test]
fn functions_of_the_language_that_are_off() {
    let text = "if(max(1, 2) > 1, len(\"a\"), 0)";
    let all = Compiler::new().short_circuit();
    assert_eq!(all.compile(text).unwrap().eval(&[]), Ok(Value::Int(1)));
    for (builtins, missing) in [(&["max", "len"][..], "if"), (&["if", "len"], "max"), (&["max", "if"], "len"), (&[], "max")] {
        let some = all.builtins(builtins);
        let error = Error::UnknownFunction(missing.into());
        assert_eq!(some.compile(text).unwrap().eval(&[]).unwrap_err(), error);
        assert_eq!(
            some.strict().compile(text).unwrap_err(),
            Error::UnknownFunction(if missing == "max" && builtins.is_empty() { "if" } else { missing }.into())
        );
    }
    // One of the caller's in its place, at compile time or at each evaluation.
    let functions = [Function::typed("max", |a: i64, b: i64| a * 10 + b)];
    let some = Compiler::new().builtins(&[]).functions(&functions);
    assert_eq!(some.compile("max(1, 2)").unwrap().eval(&[]), Ok(Value::Int(12)));
}

#[test]
fn functions_of_typed_arguments() {
    let functions = [
        Function::typed("none", || 1),
        Function::typed("one", |a: Option<i64>| a.unwrap_or(-1)),
        Function::typed("any", |a: &Value<'_>| a.to_string()),
        Function::typed("text", |a: &str, b: String, c: &str| format!("{a}{b}{c}")),
        Function::typed("eight", |a: u8, b: i8, c: u16, d: i16, e: u32, f: i32, g: u64, h: f32| {
            f64::from(a) + f64::from(b) + f64::from(c) + f64::from(d) + f64::from(e) + f64::from(f) + g as f64 + f64::from(h)
        }),
        Function::typed("check", |a: i64| -> Result<bool, Error> {
            if a > 0 {
                Ok(true)
            } else {
                Err(Error::OutOfBounds)
            }
        }),
        Function::typed("nothing", |_: bool| ()),
        Function::typed("list", |list: Vec<Vec<i64>>| list.concat()),
        Function::typed("len", str::len),
    ];
    let eval = |text: &str| {
        Compiler::new().functions(&functions).compile(text).unwrap().eval(&[]).map(Value::into_owned).map_err(|e| e.to_string())
    };
    assert_eq!(eval("none()"), Ok(1.into()));
    assert_eq!(eval("none(1)"), Err("Expected a Value::Empty, but got Int(1).".into()));
    assert_eq!(eval("(one(), one(5))"), Ok(vec![(-1).into(), 5.into()].into()));
    assert_eq!(eval("any(1, \"a\")"), Ok("(1, \"a\")".into()));
    assert_eq!(eval("text(\"a\", \"b\", \"c\")"), Ok("abc".into()));
    assert_eq!(
        eval("text(\"a\", \"b\")"),
        Err("Expected a Value::Tuple of length 3, but got Tuple([String(\"a\"), String(\"b\")]).".into())
    );
    assert_eq!(eval("eight(1, 2, 3, 4, 5, 6, 7, 8)"), Ok(36.0.into()));
    assert_eq!(eval("eight(256, 2, 3, 4, 5, 6, 7, 8)"), Err("Error: the number does not fit into u8".into()));
    assert_eq!(eval("check(1)"), Ok(true.into()));
    assert_eq!(eval("check(0)"), Err(Error::OutOfBounds.to_string()));
    assert_eq!(eval("nothing(true)"), Ok(Value::Empty));
    assert_eq!(eval("list((1, 2), (3, 4))"), Ok(vec![1.into(), 2.into(), 3.into(), 4.into()].into()));
    assert_eq!(eval("len(\"abc\")"), Ok(3.into()));
}
