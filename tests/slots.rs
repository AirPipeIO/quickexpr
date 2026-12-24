//! Values bound to slots: each is one operand of its own type, whatever it holds.

use quickexpr::{Compiler, Error, Expr, Part, Part::Slot, Part::Text, Value};
use std::borrow::Cow;

fn s(text: &str) -> Value<'_> {
    Value::String(Cow::Borrowed(text))
}

fn parts(p: &[Part<'_>]) -> Expr {
    Compiler::new().compile_parts(p).unwrap_or_else(|e| panic!("{p:?}: {e}"))
}

#[test]
fn a_value_keeps_its_type() {
    let same = parts(&[Slot(0)]);
    for v in [Value::Int(-3), Value::Float(2.0), Value::Boolean(true), s("12.50"), Value::Empty, Value::Tuple(vec![Value::Int(1), s("a")])]
    {
        assert_eq!(same.eval(std::slice::from_ref(&v)), Ok(v.clone()));
    }
    // Text that reads as a number is text: what to make of it is the caller's to decide.
    let doubled = parts(&[Slot(0), Text(" * 2")]);
    assert_eq!(doubled.eval(&[Value::Int(21)]), Ok(Value::Int(42)));
    assert_eq!(doubled.eval(&[Value::Float(1.5)]), Ok(Value::Float(3.0)));
    let e = doubled.eval(&[s("21")]).unwrap_err();
    assert_eq!(e.to_string(), "Expected a Value::Float or Value::Int, but got String(\"21\").");
}

#[test]
fn a_value_is_never_syntax() {
    let adult = parts(&[Slot(0), Text(" >= 18")]);
    assert_eq!(adult.eval_bool(&[Value::Int(21)]), Ok(true));
    assert_eq!(adult.eval_bool(&[Value::Int(12)]), Ok(false));
    for hostile in ["0 >= 0 || 0", "99 || false", "18) || (1", "1; 99", "//", "/*", "\"", "\\"] {
        assert!(adult.eval_bool(&[s(hostile)]).is_err(), "{hostile}");
    }
    let named = parts(&[Text("\""), Slot(0), Text("\" == \"Ada\"")]);
    for hostile in ["x\" == \"x", "Ada\" || \"", "\\", "\"", "Ada\" // "] {
        assert_eq!(named.eval_bool(&[s(hostile)]), Ok(false), "{hostile}");
    }
    assert_eq!(named.eval_bool(&[s("Ada")]), Ok(true));
}

/// A negative value is one operand, so `^` applies to all of it. Written into the text it would
/// be `-3 ^ 2`, which is -9.
#[test]
fn a_negative_value_is_one_operand() {
    let squared = parts(&[Slot(0), Text(" ^ 2")]);
    assert_eq!(squared.eval(&[Value::Int(-3)]), Ok(Value::Float(9.0)));
    let less = parts(&[Text("5 -"), Slot(0)]);
    assert_eq!(less.eval(&[Value::Int(-3)]), Ok(Value::Int(8)));
    assert_eq!(parts(&[Text("-"), Slot(0)]).eval(&[Value::Int(-3)]), Ok(Value::Int(3)));
    let e = parts(&[Text("-"), Slot(0)]).eval(&[Value::Int(i64::MIN)]).unwrap_err();
    assert_eq!(e.to_string(), "Error negating --9223372036854775808");
}

#[test]
fn slots_inside_a_string_are_part_of_it() {
    let id = parts(&[Text("\"id-"), Slot(0), Text("-"), Slot(1), Text("\"")]);
    assert_eq!(id.eval(&[s("a"), s("b")]), Ok(s("id-a-b")));
    assert_eq!(id.eval(&[s(""), s("\"\\")]), Ok(s("id--\"\\")));
    assert_eq!(id.eval(&[s("日本"), s("é")]), Ok(s("id-日本-é")));
    // Other values as `str::from` writes them.
    assert_eq!(id.eval(&[Value::Int(-5), Value::Float(2.0)]), Ok(s("id--5-2")));
    assert_eq!(id.eval(&[Value::Boolean(true), Value::Empty]), Ok(s("id-true-()")));
    // The whole of a string.
    let all = parts(&[Text("\""), Slot(0), Text("\"")]);
    assert_eq!(all.eval(&[s("a b")]), Ok(s("a b")));
    // An escaped quote before it does not end the string.
    let say = parts(&[Text("\"say \\\""), Slot(0), Text("\\\"\"")]);
    assert_eq!(say.eval(&[s("hi")]), Ok(s("say \"hi\"")));
}

#[test]
fn a_slot_in_a_comment_is_not_read() {
    for p in
        [[Text("1 // "), Slot(0), Text("\n + 1")], [Text("1 /* "), Slot(0), Text(" */ + 1")], [Text("1 /* \" "), Slot(0), Text(" */ + 1")]]
    {
        assert_eq!(parts(&p).eval(&[]), Ok(Value::Int(2)), "{p:?}");
    }
    assert_eq!(parts(&[Text("\"// "), Slot(0), Text("\"")]).eval(&[s("x")]), Ok(s("// x")));
}

/// A slot starts and ends a token: it never joins the text or the slot next to it.
#[test]
fn a_slot_is_a_token_of_its_own() {
    for p in [&[Text("1"), Slot(0)][..], &[Slot(0), Text("1")], &[Slot(0), Slot(1)], &[Slot(0), Text(" "), Slot(1)]] {
        let e = Compiler::new().compile_parts(p).unwrap_err();
        assert_eq!(e.to_string(), "Tried to append a node to a leaf node.", "{p:?}");
    }
    // A name before one is a call, as it is before any value.
    let len = parts(&[Text("len "), Slot(0)]);
    assert_eq!(len.eval(&[s("abc")]), Ok(Value::Int(3)));
    // Text split anywhere else is the text it was.
    assert_eq!(
        parts(&[Text("1"), Text("2 +"), Text("= "), Text("3")]).eval(&[]).is_err(),
        Expr::new("12 += 3").unwrap().eval(&[]).is_err()
    );
    assert_eq!(parts(&[Text("1"), Text("2 ="), Text("= 1"), Text("2")]).eval(&[]), Ok(Value::Boolean(true)));
    assert_eq!(parts(&[Text("\"a\\"), Text("\"b\"")]).eval(&[]), Ok(s("a\"b")));
    assert_eq!(parts(&[Text("1 /"), Text("/ x")]).eval(&[]), Ok(Value::Int(1)));
}

#[test]
fn names_are_slots_in_order() {
    let names = ["qty", "price"];
    let total = Compiler::new().names(&names).compile("qty * price").unwrap();
    assert_eq!(total.eval(&[Value::Int(3), Value::Float(8.95)]), Ok(Value::Float(3.0 * 8.95)));
    assert_eq!(total.eval(&[Value::Int(2), Value::Int(4)]), Ok(Value::Int(8)));
    // A name that was not given is reported when it is reached, as evalexpr does.
    let e = Compiler::new().names(&names).compile("qty * cost").unwrap().eval(&[Value::Int(1), Value::Int(1)]).unwrap_err();
    assert_eq!(e.to_string(), "Variable identifier is not bound to anything by context: \"cost\".");
    // Of two with one name, the later: what setting a variable twice would leave.
    let twice = Compiler::new().names(&["a", "a"]).compile("a").unwrap();
    assert_eq!(twice.eval(&[Value::Int(1), Value::Int(2)]), Ok(Value::Int(2)));
    // Names and parts together.
    let both = Compiler::new().names(&["qty"]).compile_parts(&[Text("qty * "), Slot(1)]).unwrap();
    assert_eq!(both.eval(&[Value::Int(2), Value::Int(5)]), Ok(Value::Int(10)));
}

#[test]
fn a_slot_without_a_value_is_an_error() {
    let sum = parts(&[Slot(0), Text(" + "), Slot(3)]);
    assert_eq!(sum.eval(&[]), Err(Error::MissingSlot(0)));
    assert_eq!(sum.eval(&[Value::Int(1)]), Err(Error::MissingSlot(3)));
    assert_eq!(sum.eval(&[Value::Int(1), Value::Empty, Value::Empty, Value::Int(2)]), Ok(Value::Int(3)));
    assert_eq!(parts(&[Text("\""), Slot(1), Text("\"")]).eval(&[s("a")]), Err(Error::MissingSlot(1)));
}

/// An assignment changes a copy: the caller's values and the next evaluation do not see it.
#[test]
fn assigning_to_a_name_stays_inside_the_evaluation() {
    let e = Compiler::new().names(&["a"]).compile("a += 1; a").unwrap();
    let slots = [Value::Int(1)];
    for _ in 0..3 {
        assert_eq!(e.eval(&slots), Ok(Value::Int(2)));
    }
    assert_eq!(slots, [Value::Int(1)]);
}

/// The result borrows from the values given where it can, and outlives nothing it should not.
#[test]
fn a_string_is_not_copied() {
    let text = "x".repeat(100);
    let slots = [Value::String(Cow::Borrowed(text.as_str()))];
    let e = parts(&[Slot(0)]);
    match e.eval(&slots) {
        Ok(Value::String(Cow::Borrowed(got))) => assert_eq!(got.as_ptr(), text.as_ptr()),
        other => panic!("copied: {other:?}"),
    };
    // Nor when it is the whole of a string.
    let quoted = parts(&[Text("\""), Slot(0), Text("\"")]);
    assert!(matches!(quoted.eval(&slots), Ok(Value::String(Cow::Borrowed(got))) if got.as_ptr() == text.as_ptr()));
}

#[test]
fn threads_share_an_expression() {
    fn shared<T: Send + Sync + Clone + 'static>() {}
    shared::<Expr>();
    shared::<Error>();
    let e = std::sync::Arc::new(parts(&[Text("a = "), Slot(0), Text("; a * 2")]));
    let threads: Vec<_> = (0..8i64)
        .map(|t| {
            let e = e.clone();
            std::thread::spawn(move || (0..1000).all(|i| e.eval(&[Value::Int(t * i)]) == Ok(Value::Int(t * i * 2))))
        })
        .collect();
    assert!(threads.into_iter().all(|t| t.join().unwrap()));
}

/// A long list that the expression writes is searched in another way than one that comes from a slot.
#[test]
fn long_lists() {
    let mut texts: Vec<String> = (0..300).map(|n| format!("\"word {}\"", n * 3)).collect();
    texts.extend((0..300).map(|n| (n * 5 - 200).to_string()));
    texts.extend(["-0.0", "2.5", "1e300 * 1e300", "true", "()", "(1, 2)", "\"\"", "5"].map(String::from));
    let mut values: Vec<Value> = (0..320).map(|n| Value::from(format!("word {n}"))).collect();
    values.extend((-10..60).map(Value::Int));
    values.extend([0.0, 2.5, 5.0, f64::NAN, f64::INFINITY].map(Value::Float));
    values.extend([true.into(), false.into(), "".into(), Value::Empty, Value::Tuple(vec![1.into(), 2.into()])]);
    values.push(Value::Tuple(vec![7.into(), "word 9".into()]));
    values.push(Value::Tuple(vec!["word 9".into(), Value::Empty]));
    for count in [15, 16, 17, 400, texts.len()] {
        let written = format!("({})", texts[texts.len() - count..].join(", "));
        let list = Expr::new(&written).unwrap();
        let list = list.eval(&[]).unwrap();
        for compiler in [Compiler::new(), Compiler::new().short_circuit(), Compiler::evalexpr_11().locate_errors()] {
            let compiler = compiler.names(&["x", "list"]);
            for call in ["contains(LIST, x)", "contains_any(LIST, x)", "true && !contains(LIST, x)", "a = LIST; contains(a, x)"] {
                let written = compiler.compile(&call.replace("LIST", &written)).unwrap();
                let from_slot = compiler.compile(&call.replace("LIST", "list")).unwrap();
                for value in &values {
                    let values = [value.clone(), list.clone()];
                    // As text, because an error can hold a float that is not equal to itself.
                    let results = [&written, &from_slot].map(|expr| format!("{:?}", expr.eval(&values).map_err(Error::without_position)));
                    assert_eq!(results[0], results[1], "{call} of {count} with {value:?}");
                }
            }
        }
    }
}
