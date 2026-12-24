//! The functions of the `regex` feature. The first test holds evalexpr 11.3.1's own
//! (`tests/regex.rs`, MIT licence, see `evalexpr_11_3_1/LICENSE`).
#![cfg(feature = "regex")]

use quickexpr::{Compiler, Error, Expr, Value, MAX_BUILT_BYTES};
use std::time::{Duration, Instant};

/// Soon enough for what is bounded, also on a machine that is emulated and busy.
const SOON: Duration = Duration::from_secs(180);

fn eval(text: &str) -> Result<Value<'static>, Error> {
    Expr::new(text)?.eval(&[]).map(Value::into_owned)
}

fn with_x(text: &str, x: &str) -> Result<Value<'static>, Error> {
    Compiler::new().names(&["x"]).compile(text)?.eval(&[x.into()]).map(Value::into_owned)
}

#[test]
fn evalexprs_own() {
    assert_eq!(eval(r#"str::regex_matches("foobar", "[ob]{3}")"#), Ok(true.into()));
    assert_eq!(eval(r#"str::regex_matches("gazonk", "[ob]{3}")"#), Ok(false.into()));
    match eval(r#"str::regex_matches("foo", "[")"#) {
        Err(Error::InvalidRegex { regex, message }) => {
            assert_eq!(&*regex, "[");
            assert!(message.contains("unclosed character class"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(eval(r#"str::regex_replace("foobar", ".*?(o+)", "b$1")"#), Ok("boobar".into()));
    assert_eq!(eval(r#"str::regex_replace("foobar", ".*?(i+)", "b$1")"#), Ok("foobar".into()));
}

/// A pattern in the expression and one from a slot give the same.
#[test]
fn a_pattern_can_be_a_value() {
    let names = ["text", "pattern", "with"];
    let compiler = Compiler::new().names(&names);
    let matches = compiler.compile("str::regex_matches(text, pattern)").unwrap();
    let replace = compiler.compile("str::regex_replace(text, pattern, with)").unwrap();
    let values = |a, b, c| [Value::from(a), Value::from(b), Value::from(c)];
    assert_eq!(matches.eval(&values("ab12", r"\d+", "")), Ok(true.into()));
    assert_eq!(matches.eval(&values("ab", r"\d+", "")), Ok(false.into()));
    assert_eq!(replace.eval(&values("ab12cd3", r"\d+", "#")), Ok("ab#cd#".into()));
    assert_eq!(with_x(r##"str::regex_replace(x, "[0-9]+", "#")"##, "ab12cd3"), Ok("ab#cd#".into()));
    // And the whole argument.
    let list = Value::Tuple(vec!["ab12".into(), r"\d".into()]);
    assert_eq!(compiler.compile("str::regex_matches text").unwrap().eval(&[list, "".into(), "".into()]), Ok(true.into()));
}

#[test]
fn what_a_replacement_can_hold() {
    for (with, want) in [
        ("$2 $1", "Lovelace Ada"),
        ("${2}x$1", "LovelacexAda"),
        ("$2x", ""),
        ("$last, $first", "Lovelace, Ada"),
        ("$$1", "$1"),
        ("$9|${none}|", "||"),
        ("a$", "a$"),
        ("$ 1", "$ 1"),
        ("${1", "${1"),
        ("${}", ""),
        ("${a$1}", ""),
        ("$é", "$é"),
        ("$0$0", "Ada LovelaceAda Lovelace"),
    ] {
        let names = ["x", "with"];
        let e =
            Compiler::new().names(&names).compile(r#"str::regex_replace(x, "(?P<first>[A-Za-z]+) (?P<last>[A-Za-z]+)", with)"#).unwrap();
        assert_eq!(e.eval(&["Ada Lovelace".into(), with.into()]), Ok(want.into()), "{with}");
    }
    // Empty matches, and characters of more than one byte.
    assert_eq!(with_x(r#"str::regex_replace(x, "", "-")"#, "日本"), Ok("-日-本-".into()));
    assert_eq!(with_x(r#"str::regex_replace(x, "(b*)", "<$1>")"#, "abbc"), Ok("<>a<bb>c<>".into()));
}

/// The first argument of the wrong type is the one reported, before the pattern is looked at.
#[test]
fn errors() {
    let text = |e: Result<Value<'_>, Error>| e.unwrap_err().to_string();
    assert_eq!(text(eval(r#"str::regex_matches(1, "[")"#)), "Expected a Value::String, but got Int(1).");
    assert_eq!(text(eval(r#"str::regex_matches("a", 2)"#)), "Expected a Value::String, but got Int(2).");
    assert_eq!(text(eval(r#"str::regex_replace("a", "[", 3)"#)), "Expected a Value::String, but got Int(3).");
    assert_eq!(text(eval(r#"str::regex_matches("a")"#)), "Expected a Value::Tuple, but got String(\"a\").");
    assert_eq!(
        text(eval(r#"str::regex_matches("a", "b", "c")"#)),
        "Expected a Value::Tuple of length 2, but got Tuple([String(\"a\"), String(\"b\"), String(\"c\")])."
    );
    // An error where the call is reached, not when it is compiled.
    let e = Compiler::new().names(&["x"]).compile(r#"1 / 0; str::regex_matches(x, "[")"#).unwrap();
    assert_eq!(text(e.eval(&["a".into()])), "Error dividing 1 / 0");
    let e = with_x(r#"str::regex_matches(x, "(")"#, "a").unwrap_err();
    assert!(e.to_string().starts_with("Regular expression \"(\" is invalid: \"regex parse error"), "{e}");
}

/// Patterns in the expression are compiled with it, and not at each evaluation.
#[test]
fn a_constant_pattern_is_compiled_once() {
    let names = ["x", "pattern"];
    let pattern = r"^[\w.+-]+@[\w-]+\.[\w.-]+$";
    let constant = Compiler::new().names(&names).compile(&format!("str::regex_matches(x, \"{}\")", pattern.replace('\\', "\\\\"))).unwrap();
    let from_slot = Compiler::new().names(&names).compile("str::regex_matches(x, pattern)").unwrap();
    let values = [Value::from("ada@example.com"), Value::from(pattern)];
    let time = |e: &Expr| {
        let start = Instant::now();
        (0..200).for_each(|_| assert_eq!(e.eval_bool(&values), Ok(true)));
        start.elapsed()
    };
    let (constant, from_slot) = (time(&constant), time(&from_slot));
    assert!(constant * 10 < from_slot, "{constant:?} against {from_slot:?}");
}

/// What a replacement writes counts, and what it only reads does not.
#[test]
fn a_replacement_is_bounded() {
    let names = ["x", "with"];
    let e = Compiler::new().names(&names).compile(r#"len(str::regex_replace(x, "(?s)^(.).*$", with))"#).unwrap();
    let big = "a".repeat(MAX_BUILT_BYTES + 1);
    assert_eq!(e.eval(&[big.as_str().into(), "$1".into()]), Ok(1.into()));
    let half = "a".repeat(MAX_BUILT_BYTES / 2 + 1);
    assert_eq!(e.eval(&[half.as_str().into(), "$0".into()]), Ok((half.len() as i64).into()));
    assert_eq!(e.eval(&[half.as_str().into(), "$0$0".into()]), Err(Error::TooLarge(MAX_BUILT_BYTES)));
    // Many matches, and a long replacement that writes nothing.
    let every = Compiler::new().names(&names).compile(r#"str::regex_replace(x, "a{100}", with)"#).unwrap();
    let start = Instant::now();
    let (more, nothing) = ("b".repeat(300), "$none".repeat(1 << 20));
    assert_eq!(every.eval(&[half.as_str().into(), more.as_str().into()]), Err(Error::TooLarge(MAX_BUILT_BYTES)));
    assert_eq!(every.eval(&[half.as_str().into(), nothing.as_str().into()]), Err(Error::TooLarge(MAX_BUILT_BYTES)));
    // Each `${` without its `}` is not looked for to the end.
    let unclosed = "${".repeat(1 << 20);
    assert_eq!(with_x(&format!("str::regex_replace(\"a\", \"a\", \"{unclosed}\")"), ""), Ok(unclosed.as_str().into()));
    assert!(start.elapsed() < SOON, "{:?}", start.elapsed());
}

/// Patterns that ask for a lot: too long, too large compiled, nested too deep, or too many.
#[test]
fn patterns_are_bounded() {
    let matches = Compiler::new().names(&["x"]).compile(r#"str::regex_matches("a", x)"#).unwrap();
    let start = Instant::now();
    for pattern in
        [r"\w".repeat(2049), "x".repeat(1 << 20), r"(\w{1000}){1000}".into(), "(".repeat(4096), format!("(?i){}", r"\W".repeat(2046))]
    {
        let e = matches.eval(&[pattern.as_str().into()]).unwrap_err();
        assert!(matches!(e, Error::InvalidRegex { .. } | Error::TooLarge(_)), "{e:?}");
    }
    // One that is only long is fine.
    for pattern in ["x".repeat(50_000), "[a-z]".repeat(2_000), r"\s?".repeat(2_000)] {
        assert!(matches.eval(&[pattern.as_str().into()]).is_ok(), "{}", &pattern[..5]);
    }
    let unlimited = Compiler::evalexpr_11().names(&["x"]).compile(r#"str::regex_matches("a", x)"#).unwrap();
    let e = unlimited.eval(&[r"\w".repeat(2049).into()]).unwrap_err();
    assert!(e.to_string().contains("Compiled regex exceeds size limit"), "{e}");
    // Hundreds of large patterns in one expression: compiling it and evaluating it both end soon.
    for pattern in [r"\w{100}", r"(\w{1000}){1000}"] {
        let many = format!("str::regex_matches(x, \"{}\"); ", pattern.replace('\\', "\\\\")).repeat(120) + "1";
        assert!(with_x(&many, "a").is_err());
    }
    // The same number of small ones is fine.
    let many = r#"str::regex_matches(x, "^[a-z]+$") && "#.repeat(100) + "true";
    assert_eq!(with_x(&many, "abc"), Ok(true.into()));
    let many = "str::regex_matches(\"abc\", x) && ".repeat(100) + "true";
    assert_eq!(with_x(&many, "^[a-z]+$"), Ok(true.into()));
    assert!(start.elapsed() < SOON, "{:?}", start.elapsed());
}
