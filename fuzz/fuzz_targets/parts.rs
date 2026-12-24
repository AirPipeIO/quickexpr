//! Slots anywhere between texts, also inside strings. What is in a value never changes what the expression is.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::Part;
use quickexpr_fuzz::{check_error, compiler, Any};

fuzz_target!(|input: (u32, [Any; 4], Vec<Result<&str, u8>>)| {
    let (bits, slots, pieces) = input;
    let parts: Vec<_> = pieces
        .iter()
        .map(|piece| match piece {
            Ok(text) => Part::Text(text),
            Err(slot) => Part::Slot(usize::from(slot % 6)),
        })
        .collect();
    let text: String = pieces.iter().filter_map(|piece| piece.as_ref().ok().copied()).collect();
    match compiler(bits).compile_parts(&parts) {
        Err(error) => check_error(&error, &text),
        Ok(expr) => {
            assert_eq!(expr.text(), text);
            let slots = slots.each_ref().map(Any::value);
            if let Err(error) = expr.eval(&slots) {
                check_error(&error, &text);
            }
            for term in expr.syntax().root().iter() {
                assert!(text.contains(term.text()));
            }
            drop(expr.identifiers());
        }
    }
});
