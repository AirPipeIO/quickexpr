//! evalexpr 11.3.1 gives every answer quickexpr's tests expect of it, so the ported cases say what
//! upstream says and not what somebody typed.

#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../tests/evalexpr_11_3_1/cases.rs"]
mod evalexpr_cases;
#[path = "../../tests/language/cases.rs"]
mod language_cases;

use common::{Case, Group, Kind, Lit};
use evalexpr::{ContextWithMutableVariables, HashMapContext, Value};

fn value(l: &Lit) -> Value {
    match l {
        Lit::Int(i) => Value::Int(*i),
        Lit::Float(f) => Value::Float(*f),
        Lit::Bool(b) => Value::Boolean(*b),
        Lit::Str(s) => Value::String(s.to_string()),
        Lit::Tuple(t) => Value::Tuple(t.iter().map(value).collect()),
        Lit::Empty => Value::Empty,
    }
}

fn context(names: &[(&str, Lit)]) -> HashMapContext {
    let mut c = HashMapContext::new();
    for (n, v) in names {
        c.set_value(n.to_string(), value(v)).unwrap();
    }
    c
}

/// What evalexpr answers, as the type the case asks for. `Err(None)` when it panics.
fn answer(c: &Case, read_only: bool) -> Result<Value, Option<String>> {
    let run = std::panic::catch_unwind(|| {
        let mut context = context(c.names);
        let v =
            if read_only { evalexpr::eval_with_context(c.expr, &context)? } else { evalexpr::eval_with_context_mut(c.expr, &mut context)? };
        Ok(match c.kind {
            Kind::Any => v,
            Kind::String => v.as_string()?.into(),
            Kind::Int => v.as_int()?.into(),
            Kind::Float => v.as_float()?.into(),
            Kind::Number => v.as_number()?.into(),
            Kind::Bool => v.as_boolean()?.into(),
            Kind::Tuple => v.as_tuple()?.into(),
            Kind::Empty => v.as_empty()?.into(),
        })
    });
    match run {
        Ok(r) => r.map_err(|e: evalexpr::EvalexprError| Some(e.to_string())),
        Err(_) => Err(None),
    }
}

/// How many cases there are, and the ones evalexpr answers differently.
fn check(groups: &[Group], read_only: bool) -> (usize, Vec<String>) {
    let (mut n, mut wrong) = (0, Vec::new());
    for (group, cases) in groups {
        for c in *cases {
            n += 1;
            let got = answer(c, read_only);
            let want = c.want.as_ref().map(value).map_err(|e| Some(e.to_string()));
            // By Debug, which tells 0.0 from -0.0.
            if format!("{got:?}") != format!("{want:?}") {
                wrong.push(format!("{group}: {:?}\n    pinned   {want:?}\n    evalexpr {got:?}", c.expr));
            }
        }
    }
    (n, wrong)
}

fn assert_all(what: &str, (n, wrong): (usize, Vec<String>)) {
    println!("{what}: {n} cases, {} differ", wrong.len());
    assert!(n > 0 && wrong.is_empty(), "{} of {n} differ:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_ported_cases_are_evalexprs_answers() {
    assert_all("ported", check(evalexpr_cases::GROUPS, false));
    for (e, want) in evalexpr_cases::platform_floats() {
        assert_eq!(evalexpr::eval(e), Ok(Value::Float(want)), "{e}");
    }
    let mut c = context(evalexpr_cases::LONG_EXPRESSION_NAMES);
    let got = evalexpr::eval_float_with_context_mut(evalexpr_cases::LONG_EXPRESSION, &mut c).unwrap();
    assert!((got - evalexpr_cases::long_expression_result()).abs() < 1e-12, "{got}");
}

#[test]
fn the_language_cases_are_evalexprs_answers() {
    if cfg!(debug_assertions) {
        panic!("run with --release: the published crate panics on integer overflow in a debug build");
    }
    assert_all("language", check(language_cases::GROUPS, false));
    assert_all("read only", check(&[("read_only", language_cases::READ_ONLY)], true));
}

#[test]
fn evalexpr_gives_an_integer_that_is_not_in_the_list() {
    for c in language_cases::LARGEST {
        let started_from = if c.expr.starts_with("min") { i64::MAX } else { i64::MIN };
        assert_eq!(answer(c, false), Ok(Value::Int(started_from)), "{}", c.expr);
    }
}

#[test]
fn evalexpr_panics_where_quickexpr_must_not() {
    for c in language_cases::NOT_AS_EVALEXPR {
        assert_eq!(answer(c, false), Err(None), "{}", c.expr);
    }
}
