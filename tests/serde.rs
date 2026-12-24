#![cfg(feature = "serde")]
//! Expressions, values and variables in data that is read and written.

use quickexpr::{Compiler, Expr, Part, ToValue, Value, Variables};
use serde::{Deserialize, Serialize};
use serde_json::{from_str, to_string};
use std::collections::BTreeMap;

#[test]
fn values() {
    for (json, value) in [
        ("1", Value::Int(1)),
        ("-1", Value::Int(-1)),
        ("1.0", Value::Float(1.0)),
        ("true", Value::Boolean(true)),
        ("\"a\"", "a".into()),
        ("null", Value::Empty),
        ("[]", vec![].into()),
        ("[1,[\"a\",null]]", vec![Value::Int(1), vec!["a".into(), Value::Empty].into()].into()),
    ] {
        assert_eq!(from_str::<Value>(json).unwrap(), value);
        assert_eq!(to_string(&value).unwrap(), json);
    }
    assert_eq!(from_str::<Value>("18446744073709551615").unwrap(), Value::Float(18446744073709551615.0));
    let error = from_str::<Value>("[1, {\"a\": 1}]").unwrap_err().to_string();
    assert!(error.starts_with("invalid type: map, expected a number, a string, a boolean, a list or nothing"), "{error}");
}

#[test]
fn values_that_are_too_deep_are_an_error() {
    let deep = |n| (1..n).fold(Value::Tuple(vec![]), |value, _| Value::Tuple(vec![value]));
    assert!(to_string(&deep(256)).is_ok());
    assert!(to_string(&deep(257)).unwrap_err().to_string().contains("more than 256 lists"));
}

#[derive(Serialize, Deserialize)]
struct Rule {
    when: Expr,
    then: Expr,
    with: Variables,
}

#[test]
fn a_config() {
    let json = r#"{"when":"qty >= min.qty","then":"price * 0.5","with":{"min.qty":10}}"#;
    let rule: Rule = from_str(json).unwrap();
    let order = [("qty", 12.0), ("price", 3.0)];
    let source = (&order, &rule.with);
    assert_eq!(rule.when.eval_with(&source), Ok(Value::Boolean(true)));
    assert_eq!(rule.then.eval_with(&source), Ok(Value::Float(1.5)));
    assert_eq!(to_string(&rule).unwrap(), json);

    let error = from_str::<Expr>("\"(1 + 2\"").unwrap_err().to_string();
    assert!(error.starts_with("Found an unmatched opening parenthesis"), "{error}");
    assert!(from_str::<Expr>("1").unwrap_err().to_string().contains("expected an expression"));
    let slots = Compiler::new().compile_parts(&[Part::Slot(0), Part::Text(" + 1")]).unwrap();
    assert!(to_string(&slots).is_err());
}

#[test]
fn variables_from_maps_in_maps() {
    let json = r#"{"order": {"price": 5, "lines": [{"n": 1}, 2], "empty": {}, "tags": ["a", ["b"]]}, "x": null}"#;
    let variables: Variables = from_str(json).unwrap();
    assert_eq!(
        to_string(&variables).unwrap(),
        r#"{"order.lines.0.n":1,"order.lines.1":2,"order.price":5,"order.tags":["a",["b"]],"x":null}"#
    );
    assert!(from_str::<Variables>("[1]").is_err());
}

#[derive(Serialize)]
struct Everything<'a> {
    unit: (),
    tuple: (u8, char),
    newtype: Wrapped,
    none: Option<u8>,
    some: Option<f32>,
    text: &'a str,
    kinds: [Kind; 2],
    named: Kind,
    several: Kind,
    fields: Kind,
    keys: BTreeMap<u8, bool>,
    large: u64,
    ok: Result<i8, ()>,
}
#[derive(Serialize)]
struct Wrapped(i64);
#[derive(Serialize)]
enum Kind {
    Small,
    Large,
    Named(i32),
    Several(i32, i32),
    Fields { a: i32 },
}

#[test]
fn variables_from_any_type() {
    let everything = Everything {
        unit: (),
        tuple: (1, 'c'),
        newtype: Wrapped(7),
        none: None,
        some: Some(0.5),
        text: "text",
        kinds: [Kind::Small, Kind::Large],
        named: Kind::Named(1),
        several: Kind::Several(1, 2),
        fields: Kind::Fields { a: 3 },
        keys: BTreeMap::from([(1, true)]),
        large: u64::MAX,
        ok: Ok(1),
    };
    let expected: Variables = [
        ("unit", Value::Empty),
        ("tuple", vec![1.into(), "c".into()].into()),
        ("newtype", 7.into()),
        ("none", Value::Empty),
        ("some", 0.5.into()),
        ("text", "text".into()),
        ("kinds", ["Small", "Large"].into_value()),
        ("named.Named", 1.into()),
        ("several.Several", [1, 2].into_value()),
        ("fields.Fields.a", 3.into()),
        ("keys.1", true.into()),
        ("large", (u64::MAX as f64).into()),
        ("ok.Ok", 1.into()),
    ]
    .into_iter()
    .collect();
    assert_eq!(Variables::from_serialize(&everything), Ok(expected));
    assert!(Variables::from_serialize(&[1, 2]).is_err());
    assert!(Variables::from_serialize(&BTreeMap::from([(vec![1], 2)])).is_err());
}
