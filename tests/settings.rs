//! What each setting of a compiler changes, and that nothing else changes with it.

use quickexpr::{Compiler, Error, Expected, Expr, Function, Part, Value, MAX_OPERATORS};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn s(text: &str) -> Value<'_> {
    text.into()
}
fn list<'a>(values: &[Value<'a>]) -> Value<'a> {
    Value::Tuple(values.to_vec())
}

/// The result as text: a value by Debug, an error in its own words.
fn answer(compiler: Compiler<'_>, text: &str, slots: &[Value<'_>]) -> String {
    let result = compiler.compile(text).and_then(|e| e.eval(slots).map(Value::into_owned));
    result.map_or_else(|e| e.to_string(), |v| format!("{v:?}"))
}

/// Each expression with the setting, and that it gives something else without it.
fn differ(with: Compiler<'_>, without: Compiler<'_>, slots: &[Value<'_>], cases: &[(&str, &str)]) {
    for (text, want) in cases {
        assert_eq!(answer(with, text, slots), *want, "{text}");
        assert_ne!(answer(without, text, slots), *want, "{text} without the setting");
    }
}

/// Each expression gives the same with the setting and without it.
fn agree(with: Compiler<'_>, without: Compiler<'_>, slots: &[Value<'_>], cases: &[(&str, &str)]) {
    for (text, want) in cases {
        assert_eq!(answer(with, text, slots), *want, "{text}");
        assert_eq!(answer(without, text, slots), *want, "{text} without the setting");
    }
}

// ------------------------------------------------------------------------------------------------

#[test]
fn float_division() {
    let plain = Compiler::new().names(&["a", "b"]);
    let slots = [Value::Int(1), Value::Int(4)];
    differ(
        plain.float_division(),
        plain,
        &slots,
        &[
            ("1 / 16", "Float(0.0625)"),
            ("a / b", "Float(0.25)"),
            ("a / b * b", "Float(1.0)"),
            ("6 / 3", "Float(2.0)"),
            ("1 / 0", "Float(inf)"),
            ("-1 / 0", "Float(-inf)"),
            ("0 / 0 == 0 / 0", "Boolean(false)"),
            ("x = 7.0; x /= 2 / 4; x", "Float(14.0)"),
            // A variable keeps its type, so an integer cannot be divided in place.
            ("x = 7; x /= 2; x", "Expected a Value::Int, but got Float(3.5)."),
        ],
    );
    agree(
        plain.float_division(),
        plain,
        &slots,
        &[
            ("7 % 4", "Int(3)"),
            ("7 % 0", "Error modulating 7 % 0"),
            ("7.0 / 2", "Float(3.5)"),
            ("7 * 2", "Int(14)"),
            ("7 / \"2\"", "Expected a Value::Float or Value::Int, but got String(\"2\")."),
        ],
    );
}

#[test]
fn short_circuit() {
    let plain = Compiler::new().names(&["yes", "no", "zero", "text"]);
    let slots = [Value::Boolean(true), Value::Boolean(false), Value::Int(0), s("a")];
    differ(
        plain.short_circuit(),
        plain,
        &slots,
        &[
            ("true || a", "Boolean(true)"),
            ("false && 1 / 0 == 1", "Boolean(false)"),
            ("yes || nope(1)", "Boolean(true)"),
            ("no && a", "Boolean(false)"),
            ("no && 1", "Boolean(false)"),
            ("no && text", "Boolean(false)"),
            ("yes || text", "Boolean(true)"),
            ("zero != 0 && 10 / zero > 1", "Boolean(false)"),
            ("zero == 0 || 10 / zero > 1", "Boolean(true)"),
            ("no && a || yes", "Boolean(true)"),
            ("(no && a, yes || a, 3)", "Tuple([Boolean(false), Boolean(true), Int(3)])"),
            ("if(zero == 0, 0, 10 / zero)", "Int(0)"),
            ("if(true, 1, 1 / 0)", "Int(1)"),
            ("if(no, 1 / 0, text + \"b\") + \"c\"", "String(\"abc\")"),
            ("if((yes, 1, a))", "Int(1)"),
            ("if(no, a, if(yes, 2, a)) + if(yes, 1, a)", "Int(3)"),
            // What is skipped assigns nothing.
            ("n = 1; no && (n = 2) == (); n", "Int(1)"),
            ("n = 1; if(yes, 0, n = 2); n", "Int(1)"),
            ("no && a; 5", "Int(5)"),
            // `a &&= b` is `a = a && b`.
            ("n = false; n &&= 1 / 0 == 1; n", "Boolean(false)"),
            ("n = true; n ||= a; n", "Boolean(true)"),
        ],
    );
    agree(
        plain.short_circuit(),
        plain,
        &slots,
        &[
            ("yes && no", "Boolean(false)"),
            ("yes && 1 > 0", "Boolean(true)"),
            ("no || zero == 0", "Boolean(true)"),
            ("no || zero != 0", "Boolean(false)"),
            ("true && yes", "Boolean(true)"),
            ("yes && true", "Boolean(true)"),
            // What is evaluated must be a boolean.
            ("yes && 1", "Expected a Value::Boolean, but got Int(1)."),
            ("yes && zero + 1", "Expected a Value::Boolean, but got Int(1)."),
            ("true && zero + 1", "Expected a Value::Boolean, but got Int(1)."),
            ("zero && yes", "Expected a Value::Boolean, but got Int(0)."),
            ("if(zero, 1, 2)", "Expected a Value::Boolean, but got Int(0)."),
            ("if(1, 1, 2 + 3)", "Expected a Value::Boolean, but got Int(1)."),
            ("yes && 10 / zero > 1", "Error dividing 10 / 0"),
            ("if(yes, 10 / zero, 1)", "Error dividing 10 / 0"),
            ("if(no, 1, a)", "Variable identifier is not bound to anything by context: \"a\"."),
            ("yes &&", "An operator expected 2 arguments, but got 1."),
            ("if(yes, 1)", "Expected a Value::Tuple of length 3, but got Tuple([Boolean(true), Int(1)])."),
            ("if yes", "Expected a Value::Tuple, but got Boolean(true)."),
            ("if(yes, -1, 2)", "Int(-1)"),
            ("if(no, (1, 2), ())", "Empty"),
            ("n = true; n &&= 3 > 2; n", "Boolean(true)"),
            ("n = true; n &&= 3", "Expected a Value::Boolean, but got Int(3)."),
            ("n &&= true", "Variable identifier is not bound to anything by context: \"n\"."),
            ("(\"n\" + \"\") = true; (\"n\" + \"\") &&= false; n", "Boolean(false)"),
        ],
    );
    assert_eq!(answer(plain.short_circuit().read_only(), "no && (n = 1) == ()", &slots), "Boolean(false)");
    assert_eq!(answer(plain.short_circuit().read_only(), "yes && (n = 1) == ()", &slots), "Cannot manipulate context");
}

#[test]
fn square_brackets() {
    let plain = Compiler::new().names(&["a", "rows", "i"]);
    let rows = list(&[list(&[s("Ada"), 36.into()]), list(&[s("Grace"), 85.into()])]);
    let slots = [list(&[10.into(), 20.into(), s("x")]), rows, Value::Int(1)];
    let nothing = "Tried to access a tuple or string at an invalid index";
    differ(
        plain.square_brackets(),
        plain,
        &slots,
        &[
            ("a[0]", "Int(10)"),
            ("a [ 2 ]", "String(\"x\")"),
            ("(1, 2, 3)[1]", "Int(2)"),
            ("rows[1][0]", "String(\"Grace\")"),
            ("rows[i][i - 1] + \"!\"", "String(\"Grace!\")"),
            ("(rows[1])[1]", "Int(85)"),
            ("a[a[0] - 9]", "Int(20)"),
            // Tighter than every operator and than a call without brackets.
            ("-a[0]", "Int(-10)"),
            ("a[0] ^ 2", "Float(100.0)"),
            ("2 * a[0] + a[1]", "Int(40)"),
            ("a[0] < a[1] && a[1] > a[0]", "Boolean(true)"),
            ("len a[2]", "Int(1)"),
            ("typeof a[0]", "String(\"int\")"),
            ("typeof len a[2]", "String(\"int\")"),
            // After a call with brackets, a member of what it gives.
            ("if(true, a, 0)[1]", "Int(20)"),
            ("-if(true, a, 0)[1]", "Int(-20)"),
            ("typeof if(true, a, 0)[1]", "String(\"int\")"),
            ("if(true, rows, 0)[1][0]", "String(\"Grace\")"),
            // Lists of any length.
            ("[1, 2]", "Tuple([Int(1), Int(2)])"),
            ("[1]", "Tuple([Int(1)])"),
            ("[]", "Tuple([])"),
            ("[ ]", "Tuple([])"),
            ("[1,]", "Tuple([Int(1)])"),
            ("[1, 2,]", "Tuple([Int(1), Int(2)])"),
            ("[()]", "Tuple([Empty])"),
            ("[1, ()]", "Tuple([Int(1), Empty])"),
            ("[(1, 2)]", "Tuple([Tuple([Int(1), Int(2)])])"),
            ("[[1], [], [2, 3]]", "Tuple([Tuple([Int(1)]), Tuple([]), Tuple([Int(2), Int(3)])])"),
            ("[1, 2, 3][2]", "Int(3)"),
            ("[[7]][0][0]", "Int(7)"),
            ("[a[0] + 1, i]", "Tuple([Int(11), Int(1)])"),
            ("[n = 1; n + 1]", "Tuple([Int(2)])"),
            ("[1, 2] == (1, 2)", "Boolean(true)"),
            ("len([1, 2, 3])", "Int(3)"),
            ("len([])", "Int(0)"),
            ("max([3])", "Int(3)"),
            ("contains([1], 1)", "Boolean(true)"),
            ("x = [1, 2]; x[1]", "Int(2)"),
            ("(x = [1, 2]; x)[1]", "Int(2)"),
            // What does not work, and why.
            ("a[3]", nothing),
            ("a[-1]", nothing),
            ("[1][1]", nothing),
            ("rows[0][2]", nothing),
            ("a[\"0\"]", "Expected a Value::Int, but got String(\"0\")."),
            ("a[0.0]", "Expected a Value::Int, but got Float(0.0)."),
            ("a[]", "Expected a Value::Int, but got Empty."),
            ("i[0]", "Expected a Value::Tuple, but got Int(1)."),
            ("\"abc\"[0]", "Expected a Value::Tuple, but got String(\"abc\")."),
            ("a[2][0]", "Expected a Value::Tuple, but got String(\"x\")."),
            ("[1][0][0]", "Expected a Value::Tuple, but got Int(1)."),
            ("|| a[][0]", "An operator expected 2 arguments, but got 1."),
            ("1 + len(|| a[][0])", "An operator expected 2 arguments, but got 1."),
            ("a[0", "Found an unmatched square bracket."),
            ("[1, 2", "Found an unmatched square bracket."),
            ("a]", "Found an unmatched square bracket."),
            ("]", "Found an unmatched square bracket."),
            ("(1]", "Found an unmatched square bracket."),
            ("([1)]", "Found an unmatched closing parenthesis ')'."),
            ("a[0] = 1", "Cannot assign to a member of a list."),
            ("a[0] += 1", "Cannot assign to a member of a list."),
            ("a[0] 1", "Tried to append a node to a leaf node."),
            ("a[0] b", "Tried to append a node to a leaf node."),
        ],
    );
    // Without the setting they are part of a name, as in evalexpr.
    let named = Compiler::new().names(&["a[0]", "[x]"]);
    assert_eq!(answer(named, "a[0] + [x]", &[1.into(), 2.into()]), "Int(3)");
    // In a string and in a comment they are neither.
    assert_eq!(answer(plain.square_brackets(), "\"[\" + \"]\" /* [ */ // [", &slots), "String(\"[]\")");
    // They count as brackets do.
    let deep = |n: usize| "[".repeat(n) + &"]".repeat(n);
    assert!(plain.square_brackets().compile(&deep(MAX_OPERATORS)).is_ok());
    assert_eq!(plain.square_brackets().compile(&deep(MAX_OPERATORS + 1)).unwrap_err(), Error::TooManyOperators(MAX_OPERATORS));
}

/// A member of a value that is only read is borrowed, not copied, however large the list is.
#[test]
fn reading_a_member_builds_nothing() {
    let large = [list(&vec![s("0123456789"); 100_000])];
    let member = Compiler::new().names(&["a"]).square_brackets().max_built_bytes(0).compile("a[99999]").unwrap();
    assert_eq!(member.eval(&large), Ok(s("0123456789")));
    let nested = [list(&[large[0].clone()])];
    let member = Compiler::new().names(&["a"]).square_brackets().max_built_bytes(0).compile("a[0][5]").unwrap();
    assert!(matches!(member.eval(&nested), Ok(Value::String(std::borrow::Cow::Borrowed("0123456789")))));
}

/// What is copied, by a member that is a list, by a function of the caller's or by a variable, counts, and
/// what is skipped does not.
#[test]
fn what_settings_build_is_bounded() {
    let functions = [Function::new("fill", |n| Ok("x".repeat(n.as_int()? as usize).into()))];
    let compiler = Compiler::new().names(&["a", "yes"]).functions(&functions).square_brackets().short_circuit().max_built_bytes(1000);
    let eval = |text: &str, a: Value<'static>| compiler.compile(text).unwrap().eval(&[a, true.into()]).map(Value::into_owned);
    let lists = |n: usize| list(&[list(&vec![Value::Int(1); n])]);
    assert_eq!(eval("a[0] == ()", lists(10)), Ok(false.into()));
    assert_eq!(eval("a[0] == ()", lists(1000)), Err(Error::TooLarge(1000)));
    assert_eq!(eval("fill(a) == ()", 1000.into()), Ok(false.into()));
    assert_eq!(eval("fill(a) == ()", 1001.into()), Err(Error::TooLarge(1000)));
    let text = || Value::from("x".repeat(600));
    assert_eq!(eval("a = a + \"\"; if(yes, 1, a)", text()), Ok(1.into()));
    assert_eq!(eval("a = a + \"\"; if(yes, a, 1) == 1", text()), Err(Error::TooLarge(1000)));
}

#[test]
fn untyped_variables() {
    let plain = Compiler::new().names(&["a"]);
    let slots = [Value::Int(1)];
    differ(
        plain.untyped_variables(),
        plain,
        &slots,
        &[
            ("x = 1; x = \"a\"; x", "String(\"a\")"),
            ("x = (); x = 5; x", "Int(5)"),
            ("a = \"text\"; a", "String(\"text\")"),
            ("x = 1; x += 0.5; x", "Float(1.5)"),
            ("(\"x\" + \"\") = 1; (\"x\" + \"\") = true; x", "Boolean(true)"),
            ("(\"x\" + \"y\") = 1; (\"x\" + \"y\") = true; (\"x\" + \"y\") &&= false; 2", "Int(2)"),
        ],
    );
    agree(
        plain.untyped_variables(),
        plain,
        &slots,
        &[("x = 1; x = 2; x", "Int(2)"), ("a += \"b\"", "The operator Add was called with a wrong combination of types: [Int, String]")],
    );
}

#[test]
fn strict() {
    let plain = Compiler::new().names(&["price", "a.b"]);
    let name = |n: &str| Error::UnknownVariable(n.into());
    let number = |n: &str| Error::InvalidNumber(n.into());
    let arithmetic = |operator, left, right| Error::Arithmetic { operator, left, right };
    for (text, error) in [
        ("pirce * 2", name("pirce")),
        ("price > 1 && b", name("b")),
        ("price > 1 || true || b", name("b")),
        ("nope(1)", Error::UnknownFunction("nope".into())),
        ("if(true, 1, nope(1))", Error::UnknownFunction("nope".into())),
        ("price * 1_000", number("1_000")),
        ("0X1f", number("0X1f")),
        ("0x8000000000000000", number("0x8000000000000000")),
        ("1.2.3", number("1.2.3")),
        (".5.", number(".5.")),
        ("2e", number("2e")),
        ("price *", Error::MissingOperand { expected: 2, actual: 1 }),
        ("!", Error::MissingOperand { expected: 1, actual: 0 }),
        ("+ 5", Error::MissingOperand { expected: 2, actual: 1 }),
        ("1 / 0", arithmetic('/', 1, 0)),
        ("price + (1 / 0)", arithmetic('/', 1, 0)),
        ("\"a\" * 2", Error::Expected { expected: Expected::Number, actual: Box::new(s("a")) }),
        // Read before anything gives it a value.
        ("x + 1; x = 2", name("x")),
        ("x += 1", name("x")),
        ("x = x", name("x")),
        ("x = 1; y = x + z; y", name("z")),
    ] {
        assert_eq!(plain.strict().compile(text).unwrap_err(), error, "{text}");
        // Without the setting they are all errors of the evaluation.
        assert!(plain.compile(text).unwrap().eval(&[1.into(), 2.into()]).is_err(), "{text}");
    }
    assert_eq!(plain.strict().read_only().compile("x = 1; x").unwrap_err(), Error::ReadOnly);
    for text in [
        "price * 2",
        "a.b + 0x1f",
        "x = 1; x += price; x",
        "price = 2; price",
        "len(str::from(price))",
        "(\"x\" + \"\") = 1; x",
        "x = 1; x = x + 1; x",
    ] {
        assert!(plain.strict().compile(text).unwrap().eval(&[1.into(), 2.into()]).is_ok(), "{text}");
    }
    // What depends on the values stays an error of the evaluation.
    let e = plain.strict().compile("1 / price").unwrap();
    assert_eq!((e.eval(&[1.into(), 2.into()]), e.eval(&[0.into(), 2.into()])), (Ok(Value::Int(1)), Err(arithmetic('/', 1, 0))));

    // With `short_circuit`, a name is still wrong where it is not reached, and a value may be right.
    let lazy = plain.short_circuit().strict();
    assert_eq!(lazy.compile("true || b").unwrap_err(), name("b"));
    assert_eq!(lazy.compile("price > 1 || b").unwrap_err(), name("b"));
    assert_eq!(lazy.compile("if(true, 1, 2 *)").unwrap_err(), Error::MissingOperand { expected: 2, actual: 1 });
    assert_eq!(lazy.compile("if(price > 1, x, 0); x = 1").unwrap_err(), name("x"));
    let e = lazy.compile("if(price > 1, 1 / 0, 5)").unwrap();
    assert_eq!((e.eval(&[1.into(), 2.into()]), e.eval(&[2.into(), 2.into()])), (Ok(Value::Int(5)), Err(arithmetic('/', 1, 0))));
    // Assigned in one branch and read after both: whether it is there depends on the values.
    let e = lazy.compile("if(price > 1, x = 7, 0); x").unwrap();
    assert_eq!((e.eval(&[1.into(), 2.into()]), e.eval(&[2.into(), 2.into()])), (Err(name("x")), Ok(Value::Int(7))));
}

/// The expression without the marks `«»`, and where they were.
fn marked(text: &str) -> (String, Option<std::ops::Range<usize>>) {
    let start = text.find('«');
    let end = text.find('»').map(|end| end - '«'.len_utf8());
    (text.replace(['«', '»'], ""), start.zip(end).map(|(start, end)| start..end))
}

#[test]
fn locate_errors() {
    let plain = Compiler::new().names(&["price", "name", "yes"]).square_brackets().short_circuit();
    let slots = [Value::Int(5), s("Ada"), Value::Boolean(true)];
    for text in [
        // Text that does not compile.
        "1 + «\"open»",
        "2 * «(»1 + 3",
        "(1, «(»2",
        "((1, 2), «(»3, 4",
        "1 + 2«)»",
        "1 «/* x»",
        "price > 1 «&» 2",
        "price > 1 «|»x",
        "\"a«\\q»b\"",
        "\"é«\\é»\"",
        "\"ab«\\»",
        "1 «2»",
        "«price name» + 1",
        "(1) «(2)»",
        "price«[»1",
        "price«]»",
        "price[0] «=» 1",
        "1 + («]»",
        // Parts that always fail.
        "1 + «1 / 0» * 2",
        "price + «zz» * 2",
        "price + «nope(1, 2)»",
        "price + «nope»",
        "«price *»",
        "é = 1; é + «ü»",
        // Values that do not fit.
        "1 + «name * 2» - 3",
        "«price - 5 + name»",
        "1 + «price / (price - 5)»",
        "(1 + «price % 0») * 2",
        "price + 1; «name && true»; 3",
        "len(name) + «len(price)»",
        "min(1, 2) + «min(1, name)»",
        "«math::sqrt(name)» > 2",
        "x = 1; «x = name»; x",
        "x = 1; «x += name»; x",
        "1 + «name[0]»",
        "1 + «[1, 2][price]»",
        "1 + «(1, 2) /* in */ [price] /* after */ [0]»",
        "price >= 5 && 1 < «-name»",
        "if(price > 1, «price / 0», 3)",
        "yes && «1 / 0» == 1",
        "yes && («zz»)",
        "«if(price, price + 1, 2)»",
        "na/* c */me + «na/* c */me * 2»",
        "// one\n «price +\n  name» -\n 2",
    ] {
        let (text, place) = marked(text);
        let plainly = plain.compile(&text).and_then(|e| e.eval(&slots).map(Value::into_owned)).unwrap_err();
        let located = plain.locate_errors().compile(&text).and_then(|e| e.eval(&slots).map(Value::into_owned)).unwrap_err();
        assert_eq!(plainly.position(), None);
        assert_eq!(located.position(), place, "{text}: {located}");
        let place = place.unwrap();
        assert_eq!(located.to_string(), format!("{plainly} (at {}..{})", place.start, place.end));
        assert_eq!(located.without_position(), plainly);
    }
}

#[test]
fn where_the_limits_are_passed() {
    let compiler = Compiler::new().locate_errors().max_operators(3).max_code_len(8);
    for text in ["1+2+3+4«+»5", "a.b.c.d.«e»", "        «1»", "\"aaaaaaaaaaaaa\"+123456«7»8"] {
        let (text, place) = marked(text);
        assert_eq!(compiler.compile(&text).unwrap_err().position(), place, "{text}");
    }
}

/// Slots take no room, so a place in the parts is a place in their texts joined.
#[test]
fn places_in_parts() {
    let parts = [Part::Text("1 + "), Part::Slot(0), Part::Text(" * 2 + "), Part::Slot(1), Part::Text(" ")];
    let e = Compiler::new().locate_errors().compile_parts(&parts).unwrap();
    assert_eq!(e.eval(&[s("a"), 1.into()]).unwrap_err().position(), Some(4..8));
    assert_eq!(e.eval(&[1.into(), s("a")]).unwrap_err().position(), Some(0..11));
    assert_eq!(e.eval(&[1.into()]), Err(Error::MissingSlot(1)), "it is about no part of the text");
}

#[test]
fn functions() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let functions = [
        Function::new("shown", |argument| Ok(format!("{argument:?}").into())),
        Function::new("twice", |argument| Ok(Value::Int(argument.as_int()? * 2))),
        Function::new("add", |argument| {
            let [a, b] = argument.as_array()?;
            Ok(Value::Int(a.as_int()? + b.as_int()?))
        }),
        Function::new("fail", |_| Err("on purpose".into())),
        Function::new("count", move |_| Ok(Value::Int(counted.fetch_add(1, Ordering::Relaxed) as i64))),
        Function::new("fill", |n| Ok("x".repeat(n.as_int()? as usize).into())),
        Function::new("len", |_| Ok(Value::Int(-1))),
        Function::new("same", |_| Ok(Value::Int(1))),
        Function::new("same", |_| Ok(Value::Int(2))),
    ];
    let compiler = Compiler::new().names(&["a"]).functions(&functions);
    let slots = [list(&[1.into(), s("b")])];
    differ(
        compiler,
        Compiler::new().names(&["a"]),
        &slots,
        &[
            // What it is given is what a function of the language would be.
            ("shown(1)", "String(\"Int(1)\")"),
            ("shown 1", "String(\"Int(1)\")"),
            ("shown()", "String(\"Empty\")"),
            ("shown(1, 2.5)", "String(\"Tuple([Int(1), Float(2.5)])\")"),
            ("shown((1, 2))", "String(\"Tuple([Int(1), Int(2)])\")"),
            ("shown(a)", "String(\"Tuple([Int(1), String(\\\"b\\\")])\")"),
            ("twice(twice 3) + 1", "Int(13)"),
            ("-twice 3 ^ 2", "Float(-36.0)"),
            ("add(1, twice(2))", "Int(5)"),
            ("add(1)", "Expected a Value::Tuple, but got Int(1)."),
            ("add(1, 2, 3)", "Expected a Value::Tuple of length 2, but got Tuple([Int(1), Int(2), Int(3)])."),
            ("twice(\"a\")", "Expected a Value::Int, but got String(\"a\")."),
            ("1 + fail()", "Error: on purpose"),
            // It takes the place of one of the language, and the last of two with one name counts.
            ("len(\"abc\")", "Int(-1)"),
            ("same()", "Int(2)"),
        ],
    );
    assert_eq!(answer(compiler, "twice", &slots), "Variable identifier is not bound to anything by context: \"twice\".");

    // Called at each evaluation, once for each time it is written, in order.
    let e = compiler.compile("(count(), count(), 5)").unwrap();
    let three = |a: i64| Ok(list(&[a.into(), (a + 1).into(), 5.into()]));
    assert_eq!((e.eval(&slots), e.clone().eval(&slots)), (three(0), three(2)));
    // And not where the evaluation does not get to.
    let e = compiler.short_circuit().compile("a == () && count() == 0").unwrap();
    assert_eq!(e.eval(&slots), Ok(Value::Boolean(false)));
    assert_eq!(calls.load(Ordering::Relaxed), 4);

    // What it makes counts as built.
    let e = compiler.max_built_bytes(100).compile("len(fill(60) + fill(a))").unwrap();
    assert_eq!(e.eval(&[1000.into()]), Err(Error::TooLarge(100)));
    assert_eq!(format!("{:?}", functions[1]), "Function(\"twice\")");

    // The compiled expression keeps what it needs, and threads can share it.
    let e = compiler.compile("twice(a) + 1").unwrap();
    drop(functions);
    std::thread::scope(|threads| {
        for n in 0..4 {
            let e = &e;
            threads.spawn(move || assert_eq!(e.eval(&[Value::Int(n)]), Ok(Value::Int(2 * n + 1))));
        }
    });
}

#[test]
fn a_function_named_if_is_not_the_languages() {
    let functions = [Function::new("if", |argument| Ok(Value::Int(argument.as_tuple()?.len() as i64)))];
    let compiler = Compiler::new().functions(&functions).short_circuit();
    assert_eq!(answer(compiler, "if(1, 2, 3)", &[]), "Int(3)");
    assert_eq!(answer(compiler, "if(true, 2, 1 / 0)", &[]), "Error dividing 1 / 0");
}

// ------------------------------------------------------------------------------------------------

#[test]
fn limits_can_be_raised_and_lowered() {
    let sum = |n: usize| "1+".repeat(n) + "1";
    let compiler = Compiler::new().max_operators(20_000).max_code_len(50_000);
    assert_eq!(compiler.compile(&sum(20_000)).unwrap().eval(&[]), Ok(Value::Int(20_001)));
    assert_eq!(compiler.compile(&sum(20_001)).unwrap_err(), Error::TooManyOperators(20_000));
    assert_eq!(compiler.compile(&"1".repeat(50_001)).unwrap_err(), Error::TooLong(50_000));
    let small = Compiler::new().max_operators(2).max_code_len(6).max_built_bytes(10);
    assert!(small.compile("1 + 2").is_ok());
    assert_eq!(
        small.compile("1+2+3+4").unwrap_err().to_string(),
        "the expression is nested too deeply: more than 2 brackets and operators"
    );
    assert_eq!(small.compile("1 + 2 ").unwrap().eval(&[]), Ok(Value::Int(3)));
    assert_eq!(small.compile("1 + 2  ").unwrap_err().to_string(), "the expression is too long: more than 6 characters outside its strings");
    let twice = Compiler::new().names(&["a"]).max_built_bytes(10).compile("a + a").unwrap();
    assert_eq!(twice.eval(&[s("abcde")]), Ok(s("abcdeabcde")));
    assert_eq!(twice.eval(&[s("abcdef")]).unwrap_err().to_string(), "the expression builds more than 10 bytes of strings and lists");
    let unlimited = Compiler::new().max_operators(usize::MAX).max_code_len(usize::MAX).max_built_bytes(usize::MAX);
    assert_eq!(unlimited.compile(&sum(5_000)).unwrap().eval(&[]), Ok(Value::Int(5_001)));
}

/// With as many operators as wanted, lists could be put inside each other until dropping them takes
/// more stack than there is. The threads have 2 MiB, which has to be enough in a debug build too.
#[test]
fn lists_inside_lists_are_bounded() {
    let eval = move |text: String| {
        let run = move || {
            let functions = [Function::new("one", |v| Ok(Value::Tuple(vec![v.clone().into_owned()])))];
            let compiler = Compiler::new().functions(&functions).square_brackets().max_operators(usize::MAX).max_code_len(usize::MAX);
            let e = compiler.compile(&text)?;
            let value = e.eval(&[])?;
            assert_eq!(value.clone(), value);
            Ok::<_, Error>(value.into_owned().to_string().len())
        };
        // What the main thread has on Windows, where a debug build also takes the most for each list.
        std::thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap()
    };
    let nested = |n: usize| "[".repeat(n) + &"]".repeat(n);
    assert_eq!(eval(nested(256)), Ok(512));
    assert_eq!(eval("one ".repeat(256) + "()"), Ok(514));
    for text in [
        nested(257),
        nested(200_000),
        format!("a = 1; {}a", "a = (a, 1); ".repeat(5_000)).replace("a = 1;", "a = (1, 1);"),
        format!("{}1{}", "(1, ".repeat(5_000), ")".repeat(5_000)),
        format!("a = [1]; {}a", "a = [[a]]; ".repeat(5_000)),
        // The caller's functions can put one in another too.
        "one ".repeat(5_000) + "1",
        format!("[{}()]", "one ".repeat(256)),
        format!("a = [1]; {}a", "a = [one(a)]; ".repeat(200)),
    ] {
        assert_eq!(eval(text), Err(Error::TooDeep));
    }
    // The limits on operators and length allow more than this too, without any setting.
    let plain = |n: usize| {
        let run = move || Expr::new(&("(1, ".repeat(n) + "1" + &")".repeat(n)))?.eval(&[]).map(|v| v.to_string().len());
        std::thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap()
    };
    assert_eq!(plain(256), Ok(256 * 5 + 1));
    assert_eq!(plain(257), Err(Error::TooDeep));
    // Many lists beside each other are no problem.
    assert_eq!(eval(format!("[{}]", "[1],".repeat(5_000))).map(|n| n > 5_000), Ok(true));
}

#[test]
fn the_smallest_and_largest() {
    let compiler = Compiler::new().names(&["a"]);
    let eval = |text: &str, a: Value<'static>| compiler.compile(text).unwrap().eval(&[a]).map(Value::into_owned);
    for (text, want) in [
        // evalexpr 11.3.1 gives the largest integer for these two, and the smallest for the next.
        ("min(1e19, 2e19)", Value::Float(1e19)),
        ("min(inf, inf)", Value::Float(f64::INFINITY)),
        ("max(-1e19, -2e19)", Value::Float(-1e19)),
        ("min(a, 2e19)", Value::Float(1e19)),
        ("min(1e19, 5)", Value::Int(5)),
        ("max(-1e19, 5)", Value::Int(5)),
        ("min(nan, 5)", Value::Int(5)),
        ("min(5, nan, 2.0)", Value::Float(2.0)),
        ("max(1e19, 9223372036854775807)", Value::Float(1e19)),
        ("min(1e19, 9223372036854775807)", Value::Int(i64::MAX)),
    ] {
        assert_eq!(eval(text, Value::Float(1e19)), Ok(want), "{text}");
    }
    assert!(eval("max(nan, nan)", 1.into()).unwrap().as_float().unwrap().is_nan());
    let e = eval("min(a)", Value::Tuple(vec![])).unwrap_err();
    assert_eq!(e.to_string(), "Expected a Value::Tuple that is not empty, but got Tuple([]).");
}

/// No setting is on by itself, and one that is not used costs a plain expression nothing it can see.
#[test]
fn settings_do_not_change_plain_expressions() {
    let functions = [Function::new("mine", |_| Ok(Value::Empty))];
    let names = ["a", "b"];
    let plain = Compiler::new().names(&names);
    let all = plain.functions(&functions).float_division().short_circuit().square_brackets().untyped_variables().strict().locate_errors();
    for text in
        ["a + b * 2", "a > b || a < b", "if(a > b, a, b)", "x = a; x += b; x", "min(a, b) + len(\"ab\")", "(a, b, \"x\")", "a / 2.0"]
    {
        let (one, two) = (plain.compile(text).unwrap(), all.compile(text).unwrap());
        assert_eq!(one.eval(&[3.into(), 4.into()]), two.eval(&[3.into(), 4.into()]), "{text}");
    }
    assert!(Expr::new("a[0]").is_ok());
}

#[test]
fn join_values() {
    let plain = Compiler::new().names(&["n", "text"]);
    let joins = plain.join_values();
    let slots = [Value::Int(7), "é".into()];
    differ(
        joins,
        plain,
        &slots,
        &[
            ("\"n-\" + 1", "String(\"n-1\")"),
            ("1 + \"-n\"", "String(\"1-n\")"),
            ("text + n", "String(\"é7\")"),
            ("n + text + n + 1.5 + true", "String(\"7é71.5true\")"),
            ("text + (1, \"a\") + ()", "String(\"é(1, \\\"a\\\")()\")"),
            ("s = \"\"; s += n; s += 1; s", "String(\"71\")"),
            ("(\"a\" + 1) = 2; a1", "Int(2)"),
            ("len(\"\" + 1000)", "Int(4)"),
        ],
    );
    agree(
        joins,
        plain,
        &slots,
        &[
            ("1 + 2", "Int(3)"),
            ("text + text", "String(\"éé\")"),
            ("true + 1", "Expected a Value::Number or a Value::String, but got Boolean(true)."),
            ("\"a\" - 1", "Expected a Value::Float or Value::Int, but got String(\"a\")."),
        ],
    );
    // A variable keeps its type.
    assert_eq!(answer(joins, "s = 1; s += \"a\"; s", &slots), "Expected a Value::Int, but got String(\"1a\").");
    // What is joined counts.
    let long = "x".repeat(600);
    let limited = joins.max_built_bytes(1000).compile("text + n + text").unwrap();
    assert_eq!(limited.eval(&[1.into(), long.as_str().into()]), Err(Error::TooLarge(1000)));
    assert!(joins.strict().compile("\"a\" + 1").is_ok());
    assert!(plain.strict().compile("\"a\" + 1").is_err());
}

#[test]
fn characters() {
    let plain = Compiler::new().names(&["text"]);
    let characters = plain.characters();
    let slots = ["naïve 日本".into()];
    differ(
        characters,
        plain,
        &slots,
        &[
            ("len(text)", "Int(8)"),
            ("len \"é\"", "Int(1)"),
            ("str::substring(text, 3)", "String(\"ve 日本\")"),
            ("str::substring(text, 2, 3)", "String(\"ï\")"),
            ("str::substring(text, 6, 8)", "String(\"日本\")"),
            ("str::substring(text, 8)", "String(\"\")"),
            ("str::substring(text + \"!\", 7)", "String(\"本!\")"),
            ("str::substring(\"é\", 0, 1)", "String(\"é\")"),
            ("a = (text, 7, 8); str::substring a", "String(\"本\")"),
        ],
    );
    let outside = "Tried to access a tuple or string at an invalid index";
    agree(
        characters,
        plain,
        &slots,
        &[
            ("len(\"abc\")", "Int(3)"),
            ("len((1, 2))", "Int(2)"),
            ("str::substring(\"abc\", 1, 2)", "String(\"b\")"),
            ("str::substring(\"abc\", 3)", "String(\"\")"),
            ("str::substring(\"abc\", 4)", outside),
            ("str::substring(\"abc\", 1, 4)", outside),
            ("str::substring(\"abc\", 2, 1)", outside),
            ("str::substring(\"abc\", -1)", outside),
            ("len(1)", "Expected one of [String, Tuple], but got Int(1)."),
            ("str::substring(1, 2)", "Expected a Value::String, but got Int(1)."),
        ],
    );
}

#[test]
fn rust_numbers() {
    let plain = Compiler::new();
    let rust = plain.rust_numbers();
    differ(
        rust,
        plain,
        &[],
        &[
            ("1_000", "Int(1000)"),
            ("1_000.5", "Float(1000.5)"),
            ("1_0e1_0", "Float(100000000000.0)"),
            ("1_0e-1_0", "Float(1e-9)"),
            ("0b1010", "Int(10)"),
            ("0b1111_0000", "Int(240)"),
            ("0o17", "Int(15)"),
            ("0xff_ff", "Int(65535)"),
            ("-1_0", "Int(-10)"),
            ("99_999_999_999_999_999_999", "Float(1e20)"),
            ("1_000/**/_000", "Int(1000000)"),
        ],
    );
    agree(
        rust,
        plain,
        &[],
        &[
            ("0xff", "Int(255)"),
            ("1e3", "Float(1000.0)"),
            ("1e-3", "Float(0.001)"),
            ("0b12", "Variable identifier is not bound to anything by context: \"0b12\"."),
            ("0b", "Variable identifier is not bound to anything by context: \"0b\"."),
            ("0o8", "Variable identifier is not bound to anything by context: \"0o8\"."),
            ("_1", "Variable identifier is not bound to anything by context: \"_1\"."),
        ],
    );
    // They are no names then.
    assert!(rust.compile("1_000 + 0b1").unwrap().identifiers().is_empty());
    assert_eq!(plain.compile("1_000 + 0b1").unwrap().identifiers().len(), 2);
    assert_eq!(rust.strict().compile("1_000").unwrap().eval(&[]), Ok(1000.into()));
}

#[test]
fn constants() {
    let constants = [("pi", Value::Float(3.25)), ("plans", list(&[s("free"), s("pro")])), ("a", Value::Int(1)), ("pi", Value::Float(3.5))];
    let plain = Compiler::new().names(&["a", "b"]);
    let with = plain.constants(&constants);
    let slots = [Value::Int(7), Value::Int(8)];
    let read_only = Error::ReadOnly.to_string();
    differ(
        with,
        plain,
        &slots,
        &[
            ("pi", "Float(3.5)"),
            ("2 * pi * b", "Float(56.0)"),
            ("contains(plans, \"pro\") && !contains(plans, \"x\")", "Boolean(true)"),
            ("x = pi; x += 1; x + pi", "Float(8.0)"),
            ("if(b > 1, pi, 0)", "Float(3.5)"),
            ("pi = 1", &read_only),
            ("pi += 1; pi", &read_only),
            ("\"pi\" = 1", &read_only),
            ("(\"p\" + \"i\") = 1", &read_only),
            ("(\"x\" + \"y\") = pi; xy", "Float(3.5)"),
        ],
    );
    // A slot of the same name goes first.
    agree(with, plain, &slots, &[("a", "Int(7)"), ("a = 2; a", "Int(2)"), ("a + b", "Int(15)"), ("(\"\" + \"a\") = 3; a", "Int(3)")]);
    assert!(with.strict().compile("pi * r").is_err());
    assert!(with.strict().compile("pi * b").is_ok());
    assert!(with.strict().compile("pi = 1").is_err());
    assert_eq!(answer(with.short_circuit(), "b > 1 && pi > 3 || plans == ()", &slots), "Boolean(true)");
    // It is not asked for.
    let expr = with.compile("pi + c").unwrap();
    assert_eq!(Compiler::new().constants(&constants).compile("pi + c").unwrap().eval_with(&[("c", 1.0), ("pi", 0.0)]), Ok(4.5.into()));
    assert_eq!(expr.identifiers().len(), 2);
}

#[test]
fn short_names() {
    let plain = Compiler::new();
    let short = plain.short_names();
    differ(
        short,
        plain,
        &[],
        &[
            ("sqrt(16)", "Float(4.0)"),
            ("abs(-2) + abs(1.5)", "Float(3.5)"),
            ("to_uppercase(\"a\") + trim(\" b \")", "String(\"Ab\")"),
            ("substring(\"abc\", 1)", "String(\"bc\")"),
            ("len(from(12))", "Int(2)"),
            ("is_nan(sqrt(-1))", "Boolean(true)"),
        ],
    );
    let [sqr, len] = ["sqr", "math::len"].map(|name| Error::UnknownFunction(name.into()).to_string());
    agree(short, plain, &[], &[("math::sqrt(16) + len(\"a\")", "Float(5.0)"), ("sqr(1)", &sqr), ("math::len(\"\")", &len)]);
    let few = short.builtins(&["math::sqrt", "abs"]).strict();
    assert!(few.compile("sqrt(1) + math::sqrt(1) + abs(1)").is_ok());
    assert!(few.compile("math::abs(1)").is_err());
    assert!(few.compile("cos(1)").is_err());
    let functions = [Function::new("sqrt", |_| Ok(Value::Int(0)))];
    assert_eq!(answer(short.functions(&functions), "sqrt(16)", &[]), "Int(0)");
}

#[test]
fn errors_show_their_place() {
    let compiler = Compiler::new().locate_errors().names(&["a"]);
    let shown = |text: &str| {
        let error = compiler.strict().compile(text).unwrap_err();
        let shown = error.show(text).to_string();
        let (first, rest) = shown.split_once('\n').unwrap();
        assert_eq!(first, error.clone().without_position().to_string());
        rest.to_string()
    };
    assert_eq!(shown("1 + b"), "  |\n1 | 1 + b\n  |     ^");
    assert_eq!(shown("a = 1;\r\n\t\"é\" + (b)\r\n; 3"), "  |\n2 | \t\"é\" + (b)\n  | \t       ^");
    assert_eq!(shown("a * (1 +\n 2"), "  |\n1 | a * (1 +\n  |     ^");
    assert_eq!(shown("a + (true\n+ 1)"), "  |\n1 | a + (true\n  |      ^^^^");
    let text = format!("{}b{}", "\n".repeat(120), " + 1".repeat(100));
    let shown = shown(&text);
    assert!(shown.starts_with("    |\n121 | b + 1 + 1") && shown.ends_with(" + ...\n    | ^"), "{shown}");
    let text = format!("{}b", "1 + ".repeat(100));
    let error = compiler.strict().compile(&text).unwrap_err();
    let line = error.show(&text).to_string();
    let lines: Vec<_> = line.lines().skip(2).map(|line| line.chars().count()).collect();
    assert_eq!(lines[0], lines[1], "{line}");
    assert!(line.contains("| ...") && line.ends_with('^') && lines[0] < 80, "{line}");
    // With another text, or without a place, there is nothing to show.
    assert_eq!(error.show("1").to_string(), error.clone().without_position().to_string());
    assert_eq!(Error::ReadOnly.show("1").to_string(), Error::ReadOnly.to_string());
}

/// The value of an `if` whose test is known takes its place, and is one value there however it is written.
#[test]
fn a_known_if_as_an_argument() {
    let slots = [Value::from(vec![Value::from(vec![Value::Int(5), Value::Int(6)]), Value::Int(7)])];
    let plain = Compiler::new().names(&["a"]).constants(&[("yes", Value::Boolean(true))]).square_brackets();
    for text in [
        "len(if(true, (\"ab\", \"c\"), 0))",
        "len(if(1 < 2, (\"ab\", \"c\"), 0))",
        "len(if(yes, ((\"ab\", \"c\")), 0))",
        "len((if(true, if(false, 0, (1, 2, 3)), 0)))",
        "str::from(if(true, (1, 2), 0))",
        "(7, str::from(if(true, (1, 2), 0)))",
        "max(if(true, (1, 2), 0), 3)",
        "max(if(true, (1, 2), 0))",
        "len(if(true, str::from((1, 2)), 0))",
        "if(true, a[0], 0)[1]",
        "if(true, (a[0]), 0)[1]",
        "a[if(true, a[0], 0)[1] - 6]",
    ] {
        let answer =
            |compiler: Compiler| format!("{:?}", compiler.compile(text).and_then(|expr| expr.eval(&slots).map(|value| value.into_owned())));
        assert_eq!(answer(plain.short_circuit()), answer(plain), "{text}");
    }
}

/// What an `if` gives is as good as its sides: one that ends in `&&` or `||` says nothing about the other.
#[test]
fn an_if_on_the_right_of_and_or() {
    let slots = [Value::Boolean(true), Value::Boolean(false), Value::Int(0)];
    let compiler = Compiler::new().names(&["t", "f", "x"]).short_circuit();
    for (text, expected) in [
        ("t && if(t, 5, f || !f)", "Expected a Value::Boolean, but got Int(5)."),
        ("f || if(t, \"yes\", t && !f)", "Expected a Value::Boolean, but got String(\"yes\")."),
        ("t && if(t, (1, 2), f || x == 0)", "Expected a Value::Boolean, but got Tuple([Int(1), Int(2)])."),
        ("t && if(f, f || !f, x + 5)", "Expected a Value::Boolean, but got Int(5)."),
        ("t && if(t, if(t, 5, f || !f), f || !f)", "Expected a Value::Boolean, but got Int(5)."),
        ("t && if(t, f || !f, f || !f)", "Boolean(true)"),
        ("t && if(f, 5, f || !f)", "Boolean(true)"),
    ] {
        assert_eq!(answer(compiler, text, &slots), expected, "{text}");
    }
}
