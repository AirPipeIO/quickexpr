//! The answers of evalexpr 11.3.1, with `Compiler::evalexpr_11`.
#![no_main]

use evalexpr::{ContextWithMutableVariables, HashMapContext, IterateVariablesContext, Value as Theirs};
use libfuzzer_sys::fuzz_target;
use quickexpr::{Compiler, Error, Value, Variables};
use quickexpr_fuzz::{Any, NAMES};

fn theirs(value: &Value<'_>) -> Theirs {
    match value {
        Value::String(text) => Theirs::String(text.to_string()),
        Value::Float(float) => Theirs::Float(*float),
        Value::Int(int) => Theirs::Int(*int),
        Value::Boolean(boolean) => Theirs::Boolean(*boolean),
        Value::Tuple(list) => Theirs::Tuple(list.iter().map(theirs).collect()),
        Value::Empty => Theirs::Empty,
    }
}

fuzz_target!(|input: ([Any; 4], &str)| {
    let (slots, text) = input;
    // It takes stack for each bracket, and here every function takes more of it than usual.
    if text.len() > 400 {
        return;
    }
    let mut variables: Variables = NAMES.into_iter().zip(slots.each_ref().map(Any::value)).collect();
    let mut context = HashMapContext::new();
    for (name, value) in &variables {
        context.set_value(name.into(), theirs(value)).unwrap();
    }
    let ours =
        Compiler::evalexpr_11().max_held_bytes(1 << 20).compile(text).and_then(|expr| expr.eval_mut(&mut variables).map(Value::into_owned));
    // It has no limit on memory, and a substring that cuts a character ends the program.
    if matches!(ours, Err(Error::TooLarge(_) | Error::OutOfBounds)) {
        return;
    }
    let ours = ours.map(|value| format!("{:?}", theirs(&value))).map_err(|error| error.to_string());
    let expected = evalexpr::eval_with_context_mut(text, &mut context);
    assert_eq!(ours, expected.map(|value| format!("{value:?}")).map_err(|error| error.to_string()), "{text}");
    let mut kept: Vec<_> = context.iter_variables().map(|(name, value)| format!("{name} {value:?}")).collect();
    kept.sort_unstable();
    let mut ours: Vec<_> = variables.iter().map(|(name, value)| format!("{name} {:?}", theirs(value))).collect();
    ours.sort_unstable();
    assert_eq!(ours, kept, "{text}");
});
