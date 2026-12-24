//! Patterns, texts and replacements that come from values.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::{Compiler, Value};
use quickexpr_fuzz::check_same;

fuzz_target!(|input: (&str, &str, &str)| {
    let (text, pattern, with) = input;
    let compiler = Compiler::new().names(&["text", "pattern", "with"]).max_built_bytes(1 << 24);
    let slots = [text, pattern, with].map(Value::from);
    let quoted = pattern.replace('\\', "\\\\").replace('"', "\\\"");
    for (late, early) in [
        ("str::regex_matches(text, pattern)", format!("str::regex_matches(text, \"{quoted}\")")),
        ("str::regex_replace(text, pattern, with)", format!("str::regex_replace(text, \"{quoted}\", with)")),
    ] {
        let late = compiler.compile(late).unwrap();
        // Written in the expression it is compiled with it, and does the same.
        if let Ok(early) = compiler.max_code_len(usize::MAX).compile(&early) {
            check_same(&early.eval(&slots), &late.eval(&slots));
        }
    }
});
