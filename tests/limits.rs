//! The limits on brackets, operators and length, which keep an expression of any size from
//! overflowing the stack.

use quickexpr::{Compiler, Error, Expr, Part, Value, MAX_BUILT_BYTES, MAX_CODE_LEN, MAX_OPERATORS};

const TOO_DEEP: &str = "the expression is nested too deeply: more than 1000 brackets and operators";
const TOO_LONG: &str = "the expression is too long: more than 4096 characters outside its strings";

/// Run on a thread with Rust's default 2 MiB stack, so the limits leave room even in a debug
/// build.
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(2 * 1024 * 1024).spawn(f).unwrap().join().unwrap()
}

/// The error an expression is refused with, or `Ok` when it compiles. It is evaluated, copied and
/// dropped on the small stack too.
fn build(expr: String) -> Result<(), String> {
    on_small_stack(move || {
        let e = Expr::new(&expr).map_err(|e| e.to_string())?;
        let _ = e.clone().eval(&[]);
        let _ = format!("{e:?}");
        Ok(())
    })
}

fn refused(expr: String) -> bool {
    matches!(build(expr), Err(e) if e == TOO_DEEP || e == TOO_LONG)
}

#[test]
fn deep_expressions_are_refused_instead_of_overflowing() {
    let shapes = [
        ("200,000 nested brackets", format!("{}1{}", "(".repeat(200_000), ")".repeat(200_000))),
        ("200,000 unclosed brackets", "(".repeat(200_000)),
        ("50,000 minus signs", format!("{}1", "-".repeat(50_000))),
        ("50,000 nots", format!("{}true", "!".repeat(50_000))),
        ("200,000 additions", format!("{}1", "1+".repeat(200_000))),
        ("100,000 powers", format!("{}2", "2^".repeat(100_000))),
        ("100,000 assignments", format!("{}1", "a=".repeat(100_000))),
        ("100,000 calls", format!("{}1{}", "f(".repeat(100_000), ")".repeat(100_000))),
        ("100,000 lists in brackets", format!("{}1{}", "(1,".repeat(100_000), ")".repeat(100_000))),
    ];
    for (name, expr) in shapes {
        assert_eq!(build(expr), Err(TOO_DEEP.to_string()), "{name}");
    }
    assert_eq!(build("1".repeat(1_000_000)), Err(TOO_LONG.to_string()));
    assert!(matches!(Expr::new(&"(".repeat(2_000)), Err(Error::TooManyOperators(MAX_OPERATORS))));
    assert!(matches!(Expr::new(&"1".repeat(5_000)), Err(Error::TooLong(MAX_CODE_LEN))));
}

/// Calls without brackets nest with no operator between them, so only the length bounds them.
#[test]
fn calls_without_brackets_are_bounded_too() {
    let n = MAX_CODE_LEN / 2 - 1;
    assert_eq!(build(format!("{}1", "f ".repeat(n))), Ok(()));
    assert_eq!(build(format!("{}1", "f ".repeat(100_000))), Err(TOO_LONG.to_string()));
}

#[test]
fn the_limits_are_exact() {
    let n = MAX_OPERATORS;
    for expr in [
        format!("{}1{}", "(".repeat(n), ")".repeat(n)),
        format!("{}1", "-".repeat(n)),
        format!("{}true", "!".repeat(n)),
        format!("{}1", "1+".repeat(n)),
        format!("{}1", "2^".repeat(n)),
        format!("{}1", "a=".repeat(n)),
        format!("{}1", "1,".repeat(n)),
        format!("{}1", "1;".repeat(n)),
        format!("1{}", "==1".repeat(n / 2)),
    ] {
        assert_eq!(build(expr.clone()), Ok(()), "{}", &expr[..4]);
        assert!(refused(format!("-{expr}")), "one more: {}", &expr[..4]);
    }
    assert!(!refused("1".repeat(MAX_CODE_LEN)));
    assert_eq!(build("1".repeat(MAX_CODE_LEN + 1)), Err(TOO_LONG.to_string()));
    assert_eq!(build(format!("{}1", " ".repeat(MAX_CODE_LEN - 1))), Ok(()));
    assert_eq!(build(format!("{}1", " ".repeat(MAX_CODE_LEN))), Err(TOO_LONG.to_string()));
    // Characters, not bytes.
    assert_eq!(build("é".repeat(MAX_CODE_LEN)), Ok(()));
}

#[test]
fn the_deepest_expressions_evaluate() {
    let n = MAX_OPERATORS;
    let eval = |e: String| on_small_stack(move || Expr::new(&e).unwrap().eval(&[]).map(|v| format!("{v:?}")).map_err(|e| e.to_string()));
    assert_eq!(eval(format!("{}7{}", "(".repeat(n), ")".repeat(n))), Ok("Int(7)".into()));
    assert_eq!(eval(format!("{}7", "-".repeat(n))), Ok("Int(7)".into()));
    assert_eq!(eval(format!("{}1", "1+".repeat(n))), Ok("Int(1001)".into()));
    assert_eq!(eval(format!("{}1", "1;".repeat(n))), Ok("Int(1)".into()));
    // The innermost assignment makes `a` an integer, and the next gives it what that returned.
    let e = eval(format!("{}1", "a=".repeat(n)));
    assert_eq!(e, Err("Expected a Value::Int, but got Empty.".into()));
}

#[test]
fn strings_and_comments_are_not_code() {
    let over = MAX_OPERATORS + 1;
    let text = format!("\"{}\" != \"\"", "(-x) || ".repeat(100_000));
    assert_eq!(Expr::new(&text).unwrap().eval_bool(&[]), Ok(true));
    assert_eq!(build(format!("\"{}\" == \"\"", "x".repeat(1_000_000))), Ok(()));
    assert_eq!(build(format!("\"\\\"{}\" == \"\\\\\"", "(((".repeat(10_000))), Ok(()));
    assert!(refused(format!("\"\\\\\"{}", "(".repeat(over))), "the brackets after the string are code");
    assert_eq!(build(format!("1 // {}", "(".repeat(10_000))), Ok(()));
    assert_eq!(build(format!("/* {} */ 1", "(".repeat(10_000))), Ok(()));
    assert!(refused(format!("1 // x\n{}1", "(".repeat(over))));
    assert!(refused(format!("/* x */{}1", "-".repeat(over))));
    assert!(refused(format!("/* \" */{}1", "(".repeat(over))));
    assert!(refused(format!("// \"\n{}1", "(".repeat(over))));
}

#[test]
fn errors_are_reported_in_the_order_they_are_read() {
    let over = MAX_OPERATORS + 1;
    assert_eq!(build(format!("\"\\q\" {}", "(".repeat(over))), Err("Illegal escape sequence: \\q".to_string()));
    assert_eq!(build(format!("{}\"\\q\"", "(".repeat(over))), Err(TOO_DEEP.to_string()));
    assert_eq!(build(format!("{}\"open", "-".repeat(over))), Err(TOO_DEEP.to_string()));
}

/// The limits are the expression's. A value can be any size and changes nothing.
#[test]
fn a_value_does_not_count() {
    let e = Compiler::new().compile_parts(&[Part::Slot(0), Part::Text(" == 1")]).unwrap();
    let deep = "(".repeat(200_000);
    assert_eq!(e.eval_bool(&[Value::String(deep.as_str().into())]), Ok(false));
    // A slot is one character of code.
    let mut parts = vec![Part::Slot(0)];
    parts.resize(MAX_CODE_LEN + 1, Part::Slot(0));
    assert_eq!(Compiler::new().compile_parts(&parts).unwrap_err(), Error::TooLong(MAX_CODE_LEN));
}

/// Without this a few dozen characters could ask for all the memory there is. The steps are enough
/// to pass the limit and no more, so that a crate without it fails here and does not take the
/// machine's memory.
#[test]
fn what_an_evaluation_builds_is_bounded() {
    let double = |start: &str, step: &str, n: usize| Expr::new(&format!("a = {start}; {}len(a)", step.repeat(n))).unwrap();
    // How many times each may double before it has built 64 MiB, and a few more.
    for (start, step, steps) in [
        ("\"xxxxxxxx\"", "a += a; ", 25),
        ("\"xxxxxxxx\"", "a = a + a; ", 25),
        ("(1, 2)", "a = (a, a); ", 21),
        ("\"xxxxxxxx\"", "a = str::from((a, a)); ", 25),
        ("\"xxxxxxxx\"", "a = str::to_uppercase(a + a); ", 25),
        ("\"xxxxxxxx\"", "a = if(true, a + a, 0); ", 25),
    ] {
        assert_eq!(double(start, step, steps).eval(&[]), Err(Error::TooLarge(MAX_BUILT_BYTES)), "{step}");
        assert!(double(start, step, 10).eval(&[]).is_ok(), "{step}");
    }
    // One value used many times over, in and out of a string.
    let big = [Value::from("x".repeat(1 << 20))];
    for part in [&[Part::Slot(0), Part::Text(" + ")][..], &[Part::Text("\""), Part::Slot(0), Part::Slot(0), Part::Text("\" + ")]] {
        let mut parts = part.repeat(100);
        parts.push(Part::Text("\"\""));
        let e = Compiler::new().compile_parts(&parts).unwrap();
        assert_eq!(e.eval(&big), Err(Error::TooLarge(MAX_BUILT_BYTES)));
    }
    // All of it in one string.
    let mut parts = vec![Part::Slot(0); 102];
    (parts[0], parts[101]) = (Part::Text("\""), Part::Text("\""));
    let e = Compiler::new().compile_parts(&parts).unwrap();
    assert_eq!(e.eval(&big), Err(Error::TooLarge(MAX_BUILT_BYTES)));
    assert_eq!(Error::TooLarge(MAX_BUILT_BYTES).to_string(), "the expression builds more than 64 MiB of strings and lists");
}

/// Reading a value, of any size, builds nothing.
#[test]
fn a_large_value_can_be_read() {
    let big = [Value::from("x".repeat(MAX_BUILT_BYTES + 1))];
    let eval = |text: &str| Compiler::new().names(&["a"]).compile(text).unwrap().eval(&big).map(Value::into_owned);
    assert_eq!(eval("len(a) > 10 && a != \"\" && a == a"), Ok(Value::Boolean(true)));
    assert_eq!(eval("len(str::trim(a)) == len(if(true, a, 0))"), Ok(Value::Boolean(true)));
    assert_eq!(eval("str::substring(a, 0, 3)"), Ok(Value::from("xxx")));
    assert_eq!(eval("a + \"\""), Err(Error::TooLarge(MAX_BUILT_BYTES)));
}

/// The arguments of a call are no list inside another, whether the call is worked out when it is compiled or later.
#[test]
fn arguments_are_no_list() {
    let compiler = Compiler::new().names(&["list"]).max_nesting(1);
    let list = Value::Tuple(vec![1.into(), 2.into()]);
    for text in ["contains((1, 2), 2)", "contains(list, 2)", "if(true, (1, 2), 3) == list", "missing == 1 || contains((1, 2), 2)"] {
        let (expr, slots) = (compiler.compile(text).unwrap(), [list.clone()]);
        let result = expr.eval(&slots);
        assert_eq!(
            result,
            if text.contains("missing") { Err(Error::UnknownVariable("missing".into())) } else { Ok(true.into()) },
            "{text}"
        );
    }
    assert_eq!(compiler.compile("((list, 1), 1)").unwrap().eval(std::slice::from_ref(&list)), Err(Error::TooNested(1)));
}
