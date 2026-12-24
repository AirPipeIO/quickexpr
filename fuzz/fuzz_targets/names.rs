//! The names and the terms of an expression are where they are said to be, and together they are the expression.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::{Term, TermKind, Value};
use quickexpr_fuzz::compiler;

fn shape(term: Term<'_>, out: &mut String) {
    out.push_str(&format!("({:?}", term.kind()));
    term.operands().for_each(|term| shape(term, out));
    out.push(')');
}

fuzz_target!(|input: (u32, &str)| {
    let (bits, text) = input;
    // Not `strict`, for which a part alone can be a mistake.
    let compiler = compiler(bits & !(1 << 9));
    let Ok(expr) = compiler.compile(text) else { return };
    let identifiers = expr.identifiers();
    let same = compiler.rename(text, |identifier| Some(identifier.name.clone())).expect("each is a name");
    // A name with a comment in it is written without.
    if identifiers.iter().all(|identifier| text[identifier.position.clone()] == identifier.name) {
        assert_eq!(same, text);
    }
    if let Ok(renamed) = compiler.rename(text, |identifier| Some(format!("{}_{}", identifier.name, identifier.name.len()))) {
        let compiler = compiler.max_code_len(usize::MAX);
        let again = compiler.compile(&renamed).expect("other names change nothing about whether it compiles").identifiers();
        assert!(again.iter().zip(&identifiers).all(|(new, old)| new.role == old.role && new.name.starts_with(&old.name)));
        assert_eq!(again.len(), identifiers.len());
    }

    let syntax = expr.syntax();
    let mut names = 0;
    for term in syntax.root().iter() {
        names += usize::from(matches!(term.kind(), TermKind::Name(_) | TermKind::Target(_) | TermKind::Call(_)));
        assert_eq!(&text[term.position()], term.text());
        if matches!(term.kind(), TermKind::Target(_)) || text.len() > 200 {
            continue;
        }
        // An operator that lacks an operand, or has one that went into brackets, can be another one when it stands alone.
        let whole = |term: Term<'_>| match term.kind() {
            TermKind::Binary(_) | TermKind::Assign(_) | TermKind::Index => term.operands().len() == 2,
            TermKind::Unary(_) => term.operands().len() == 1,
            TermKind::Call(_) => term.operands().len() > 0 || term.text().ends_with(')'),
            TermKind::Value(Value::Empty) => !term.text().starts_with('['),
            _ => true,
        };
        // And what is assigned to is only a name to read without the operator that it belongs to.
        let target = |term: &Term<'_>| matches!(term.kind(), TermKind::Target(_));
        let assigns = term.iter().filter(|term| matches!(term.kind(), TermKind::Assign(_)));
        let assigned = assigns.filter(|term| term.operands().next().is_some_and(|to| target(&to))).count();
        if !term.iter().all(whole) || assigned != term.iter().filter(target).count() {
            continue;
        }
        let Ok(alone) = compiler.compile(term.text()) else { continue };
        let mut shapes = [String::new(), String::new()];
        shape(term, &mut shapes[0]);
        shape(alone.syntax().root(), &mut shapes[1]);
        assert_eq!(shapes[0], shapes[1], "{}", term.text());
    }
    assert_eq!(names, identifiers.len());
});
