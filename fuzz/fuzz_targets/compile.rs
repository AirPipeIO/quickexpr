//! Any text with any settings compiles or is an error, and so is evaluating it with any values.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::Value;
use quickexpr_fuzz::{check_error, check_same, compiler, Any};

fuzz_target!(|input: (u32, [Any; 4], &str)| {
    let (bits, slots, text) = input;
    let expr = match compiler(bits).compile(text) {
        Ok(expr) => expr,
        Err(error) => return check_error(&error, text),
    };
    assert_eq!(expr.text(), text);
    let slots = slots.each_ref().map(Any::value);
    let result = expr.eval(&slots);
    match &result {
        Err(error) => check_error(error, text),
        Ok(value) => drop((value.to_string(), format!("{value:?}"), value.to_text().len())),
    }
    // It has no memory of the first time. Owned values and too few of them change nothing else.
    let owned = slots.clone().map(Value::into_owned);
    check_same(&expr.clone().eval(&owned), &result);
    drop((expr.eval(&[]), expr.eval_bool(&slots), expr.eval_floats(&[0.5, -1.0, 2.0, 1e300])));
});
