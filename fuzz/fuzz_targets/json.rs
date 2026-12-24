//! Any JSON is a value, variables or an expression, or an error, and what is written reads as the same.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::{Expr, Value, Variables};
use serde_json::{from_str, to_string};

fuzz_target!(|text: &str| {
    if let Ok(value) = from_str::<Value>(text) {
        let json = to_string(&value).unwrap();
        assert_eq!(to_string(&from_str::<Value>(&json).unwrap()).unwrap(), json);
    }
    if let Ok(variables) = from_str::<Variables>(text) {
        let json = to_string(&variables).unwrap();
        assert_eq!(to_string(&from_str::<Variables>(&json).unwrap()).unwrap(), json);
        assert_eq!(Variables::from_serialize(&variables).as_ref(), Ok(&variables));
    }
    if let Ok(expr) = from_str::<Expr>(text) {
        assert_eq!(from_str::<Expr>(&to_string(&expr).unwrap()).unwrap().text(), expr.text());
    }
});
