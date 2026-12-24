//! What `Compiler::check` says of the types is so in an evaluation with values of these types.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::{Types, Value};
use quickexpr_fuzz::{check_error, compiler, Any, NAMES};

fuzz_target!(|input: (u32, [Any; 4], &str)| {
    let (bits, values, text) = input;
    let compiler = compiler(bits);
    let Ok(expr) = compiler.compile(text) else { return };
    let values = values.each_ref().map(Any::value);
    let place = |name: &str| NAMES.iter().position(|one| *one == name);
    let checked = compiler.check(text, |name| place(name).map(|at| Types::from(values[at].type_of())));
    let by_name = |name: &str| -> Option<&Value<'_>> { place(name).map(|at| &values[at]) };
    let result = expr.eval_slots_with(&values, &by_name);
    match (&checked, &result) {
        (Ok(types), Ok(value)) => assert!(types.can_be(value.type_of().into()), "{types} and {value:?}"),
        // An evaluation that skips what it does not need may not get to the mistake.
        (Err(error), Ok(value)) if bits >> 2 & 1 == 0 => panic!("{error} and {value:?}"),
        _ => {}
    }
    if let Err(error) = checked {
        check_error(&error, text);
    }
});
