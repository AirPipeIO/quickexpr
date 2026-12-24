//! `Expr::syntax`: what the terms of an expression are, and that together they are all of it.

#[path = "common/times.rs"]
mod times;

use quickexpr::{Compiler, Expr, Function, Part, Syntax, Term, TermKind, Value, Variables};
use times::times;

/// Kind and operands, as text.
fn shape(term: Term<'_>) -> String {
    let kind = match term.kind() {
        TermKind::Value(value) => return format!("{value:?}"),
        TermKind::Name(name) => return name.into(),
        TermKind::Target(name) => return format!("&{name}"),
        TermKind::Slot(slot) => return format!("${slot}"),
        TermKind::Unary(operator) | TermKind::Binary(operator) | TermKind::Assign(operator) => operator.to_string(),
        TermKind::Call(name) => name.to_string(),
        kind => format!("{kind:?}"),
    };
    let operands: Vec<_> = term.operands().map(shape).collect();
    format!("{kind}({})", operands.join(" "))
}

fn of(text: &str) -> String {
    shape(Expr::new(text).unwrap().syntax().root())
}

#[test]
fn terms() {
    assert_eq!(of(""), "Empty");
    assert_eq!(of("(())"), "Empty");
    assert_eq!(of("((a))"), "a");
    assert_eq!(of("1 + 2.5 * -a"), "+(Int(1) *(Float(2.5) -(a)))");
    assert_eq!(of("(1 + a) * !true"), "*(+(Int(1) a) !(Boolean(true)))");
    assert_eq!(of("a <= b && c != \"x\\\"\" || d"), "||(&&(<=(a b) !=(c String(\"x\\\"\"))) d)");
    assert_eq!(of("2 ^ 3 ^ 2"), "^(^(Int(2) Int(3)) Int(2))");
    assert_eq!(of("a = b = 1; (c, (1, 2))"), "Chain(=(&a =(&b Int(1))) List(c List(Int(1) Int(2))))");
    assert_eq!(Expr::new("(1, a, )").unwrap().syntax().root().text(), "1, a,");
    // Only `=` goes from right to left.
    assert_eq!(of("a = b += 1"), "+=(=(&a &b) Int(1))");
    // What gives the name of what is assigned to can be read from a variable, too.
    assert_eq!(of("(a) = 1; \"b\" = 2"), "Chain(=(a Int(1)) =(String(\"b\") Int(2)))");
    assert_eq!(
        of("f(); f(1); f 1; f(1, 2); f((1, 2)); f((1, 2), 3)"),
        "Chain(f() f(Int(1)) f(Int(1)) f(Int(1) Int(2)) f(Int(1) Int(2)) f(List(Int(1) Int(2)) Int(3)))"
    );
    // The language allows a bracket that is not closed before a `;`. Nothing in it is left out.
    assert_eq!(of("1; (f(a, 2; 3"), "Chain(Int(1) Empty Chain(Unclosed(f() List(a Int(2)) Int(3))))");
    // Too few operands are an error only when they are needed.
    assert_eq!(of("2 *"), "*(Int(2))");
}

#[test]
fn square_brackets() {
    let compiler = Compiler::new().square_brackets().rust_numbers();
    let of = |text: &str| shape(compiler.compile(text).unwrap().syntax().root());
    assert_eq!(of("a[1_0][0b1]"), "Index(Index(a Int(10)) Int(1))");
    assert_eq!(of("f([]); f([1]); f([1, 2]); a [1]"), "Chain(f(List()) f(List(Int(1))) f(Int(1) Int(2)) Index(a Int(1)))");
    let expr = compiler.compile("a + [ 1, 2 ][0] + ([3])[0]").unwrap();
    let texts: Vec<_> = expr.syntax().root().iter().map(|term| term.text().to_string()).collect();
    assert_eq!(
        texts,
        ["a + [ 1, 2 ][0] + ([3])[0]", "a + [ 1, 2 ][0]", "a", "[ 1, 2 ][0]", "[ 1, 2 ]", "1", "2", "0", "([3])[0]", "[3]", "3", "0"]
    );
}

#[test]
fn slots() {
    let parts = [Part::Slot(1), Part::Text(" == \"é \\\\"), Part::Slot(0), Part::Slot(2), Part::Text("!\" + (b)")];
    let syntax = Compiler::new().names(&["b"]).compile_parts(&parts).unwrap().syntax();
    assert_eq!(shape(syntax.root()), "==($1 +(Template(String(\"é \\\\\") $0 $2 String(\"!\")) b))");
    // A name is a name, also when it has a slot.
    let template = syntax.root().iter().find(|term| term.kind() == TermKind::Template).unwrap();
    assert_eq!(template.text(), "\"é \\\\!\"");
    assert_eq!(template.operands().next().unwrap().text(), "é \\\\");
}

#[test]
fn positions() {
    let text = "max( price*2 , (a) ) /* b */ - ( c+d )";
    let expr = Expr::new(text).unwrap();
    let syntax = expr.syntax();
    let texts: Vec<_> = syntax.root().iter().map(Term::text).collect();
    assert_eq!(texts, [text, "max( price*2 , (a) )", "price*2", "price", "2", "a", "c+d", "c", "d"]);
    let [max, sum] = [0, 1].map(|at| syntax.root().operands().nth(at).unwrap());
    assert_eq!((max.position(), sum.position()), (0..20, 33..36));
    assert_eq!(syntax.root().operands().len(), 2);
    assert_eq!(syntax.root().operands().next_back().unwrap().text(), "c+d");
    assert_eq!(format!("{:?}", sum.operands().next().unwrap()), "Term { kind: Name(\"c\"), text: \"c\" }");
}

#[test]
fn a_long_one_takes_no_stack() {
    let n = 100_000;
    let deep = "-(".repeat(n) + "a" + &")".repeat(n);
    let work = move || {
        let syntax: Syntax = Compiler::evalexpr_11().compile(&deep).unwrap().syntax();
        assert_eq!(syntax.root().iter().count(), n + 1);
        assert_eq!(syntax.root().iter().last().unwrap().text(), "a");
    };
    std::thread::Builder::new().stack_size(256 << 10).spawn(work).unwrap().join().unwrap();
}

/// The same expression with brackets around everything, or `None` if an operator has not as many operands as it
/// takes: there is no way to write that in brackets.
fn written(term: Term<'_>, square: bool) -> Option<String> {
    let operands = term.operands().map(|term| written(term, square)).collect::<Option<Vec<_>>>();
    Some(match (term.kind(), operands.as_deref()) {
        (TermKind::Value(Value::Float(float)), _) => format!("{float:?}").replace("NaN", "nan"),
        (TermKind::Value(Value::String(text)), _) => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
        (TermKind::Value(value), _) => value.to_string(),
        (TermKind::Name(name), _) => name.into(),
        (TermKind::Assign(operator), _) if term.operands().len() == 2 => {
            let [to, value] = [0, 1].map(|at| term.operands().nth(at).unwrap());
            let to = match to.kind() {
                TermKind::Target(name) => name.to_string(),
                _ => format!("({})", written(to, square)?),
            };
            format!("({to} {operator} {})", written(value, square)?)
        }
        (TermKind::Unary(operator), Some([value])) => format!("({operator}{value})"),
        (TermKind::Binary(operator), Some([left, right])) => format!("({left} {operator} {right})"),
        // One that lacks its argument looks like one of nothing.
        (TermKind::Call(_), Some([])) if !term.text().ends_with(')') => return None,
        (TermKind::Call(name), Some(arguments)) => format!("{name}({})", arguments.join(", ")),
        (TermKind::List, Some(members)) if square => format!("[{}]", members.join(", ")),
        (TermKind::List, Some(members)) if members.len() > 1 => format!("({})", members.join(", ")),
        (TermKind::Index, Some([list, index])) => format!("({list})[{index}]"),
        (TermKind::Chain, Some(members)) if members.len() > 1 => format!("({})", members.join("; ")),
        _ => return None,
    })
}

#[test]
fn an_expression_written_from_its_terms_is_the_same() {
    const PIECES: [&str; 58] = [
        "a",
        "b",
        "c",
        "d.e",
        "x",
        "y",
        "inf",
        "nan",
        "1",
        "2",
        "0.5",
        "1e30",
        "3",
        "true",
        "false",
        "\"s\"",
        "\"\"",
        "\"\\\\ \\\"\"",
        "1",
        "a",
        "b",
        "a",
        "(",
        "(",
        "(",
        ")",
        ")",
        ")",
        ",",
        ",",
        "+",
        "-",
        "*",
        "/",
        "%",
        "^",
        "==",
        "!=",
        "<",
        ">=",
        "&&",
        "||",
        "!",
        " ",
        "min(",
        "f(",
        "f ",
        "len(",
        "if(true,",
        "/**/",
        ";",
        "=",
        "a =",
        "b +=",
        "[",
        "]",
        "]",
        "()",
    ];
    const OPERATORS: [&str; 18] = ["+", "-", "*", "/", "%", "^", "==", "!=", "<", ">", "<=", ">=", "&&", "||", "=", "+=", ";", ","];
    let functions = [Function::new("f", |v| Ok(v.clone().into_owned()))];
    let plain = Compiler::new().functions(&functions);
    let compilers = [(plain, false), (plain.square_brackets().untyped_variables(), true), (plain.short_circuit(), false)];
    let mut random = 88_172_645_463_325_252u64;
    let mut below = |n: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        ((random >> 11) % n as u64) as usize
    };
    let times = times(40_000, 1_000_000);
    let (mut same, mut parts, mut dependent) = (0, 0, 0);
    for turn in 0..times {
        let mut text = String::new();
        for at in 0..1 + below(9) {
            if turn % 2 == 0 {
                text += PIECES[below(PIECES.len())];
                continue;
            }
            // A value, an operator, and so on, with brackets that mostly match.
            if at > 0 {
                text += OPERATORS[below(OPERATORS.len())];
            }
            for _ in 0..below(3) {
                text += ["(", "-", "!", "min(", "f(", "f((", "[", "a = ("][below(8)];
            }
            text += PIECES[below(22)];
            for _ in 0..below(3) {
                text += [")", ")", "]", "[0]"][below(4)];
            }
        }
        for (compiler, square) in compilers {
            let Ok(expr) = compiler.compile(&text) else { continue };
            let syntax = expr.syntax();
            let Some(full) = written(syntax.root(), square) else { continue };
            let limits = compiler.max_operators(usize::MAX);
            let again = limits.compile(&full).unwrap_or_else(|error| panic!("{text}, {full}: {error}"));
            let run = |expr: &Expr| {
                let mut variables = Variables::from([("a", Value::from(7)), ("c", "a".into()), ("d.e", vec![1.into(), 2.0.into()].into())]);
                let result = expr.eval_mut(&mut variables).map(Value::into_owned);
                format!("{result:?} {variables:?}")
            };
            assert_eq!(run(&expr), run(&again), "{text}, {full}");
            assert_eq!(shape(syntax.root()), shape(again.syntax().root()), "{text}, {full}");
            same += 1;
            // Each part of the text is that term when it stands alone. A few things can be written only after an operator,
            // such as `"x" ()`, where the value goes into the empty brackets.
            // And the missing index in `a[]` is an empty list there, and a `-` that comes first takes one value.
            let missing = |term: &Term<'_>| term.kind() == TermKind::Value(&Value::Empty) && term.text().starts_with('[');
            let minus = |term: &Term<'_>| term.kind() == TermKind::Binary("-") && term.text().starts_with('-');
            let depends = |term: &Term<'_>| matches!(term.kind(), TermKind::Target(_)) || missing(term) || minus(term);
            for term in syntax.root().iter().filter(|term| !depends(term)) {
                match compiler.compile(term.text()) {
                    Ok(alone) => assert_eq!(shape(alone.syntax().root()), shape(term), "{text}, {term:?}"),
                    Err(_) => dependent += 1,
                }
                parts += 1;
            }
        }
    }
    assert!(same > times / 4 && parts > times / 2 && dependent < parts / 100, "{same}, {parts} and {dependent}");
}
