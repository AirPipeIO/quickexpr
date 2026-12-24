//! The language: evalexpr 11.3.1's own tests, ported, and the cases they leave open.

mod common;
#[path = "evalexpr_11_3_1/cases.rs"]
mod evalexpr_cases;
#[path = "evalexpr_11_3_1/interface.rs"]
mod evalexpr_interface;
#[path = "language/cases.rs"]
mod language_cases;
#[path = "common/run.rs"]
mod run;

use quickexpr::{Compiler, Expr, Value};
use run::assert_all;

#[test]
fn evalexprs_own_tests() {
    assert_all(evalexpr_cases::GROUPS, false);
}

#[test]
fn evalexprs_float_functions() {
    for (e, want) in evalexpr_cases::platform_floats() {
        assert_eq!(Expr::new(e).unwrap().eval(&[]), Ok(Value::Float(want)), "{e}");
    }
}

#[test]
fn evalexprs_long_expression() {
    let names = evalexpr_cases::LONG_EXPRESSION_NAMES;
    let by_name: Vec<&str> = names.iter().map(|n| n.0).collect();
    let slots: Vec<Value> = names.iter().map(|n| run::value(&n.1)).collect();
    let expr = Compiler::new().names(&by_name).compile(evalexpr_cases::LONG_EXPRESSION).unwrap();
    let got = expr.eval(&slots).unwrap().as_float().unwrap();
    assert!((got - evalexpr_cases::long_expression_result()).abs() < 1e-12, "{got}");
}

#[test]
fn language() {
    assert_all(language_cases::GROUPS, false);
}

#[test]
fn a_cut_character_is_an_error_not_a_panic() {
    assert_all(&[("not as evalexpr", language_cases::NOT_AS_EVALEXPR)], false);
}

#[test]
fn the_smallest_and_largest_float() {
    assert_all(&[("largest", language_cases::LARGEST)], false);
}

#[test]
fn read_only() {
    assert_all(&[("read only", language_cases::READ_ONLY)], true);
}

#[test]
#[cfg(not(any(feature = "regex", feature = "rand")))]
fn a_function_of_a_feature_that_is_off_does_not_exist() {
    assert_all(&[("without features", language_cases::WITHOUT_FEATURES)], false);
}
