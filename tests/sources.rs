//! Values by name, and assignments that stay.

#[path = "common/times.rs"]
mod times;

use quickexpr::{eval_mut, eval_with, Compiler, Error, Expr, FromValue, Source, Store, Term, TermKind, ToValue, Value, Variables};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use times::times;

#[test]
fn everything_that_is_a_source() {
    let text = "a + b * 2";
    let is = |value: Value<'_>| assert_eq!(value, Value::Int(7));
    is(eval_with(text, &[("a", 1), ("b", 3)]).unwrap());
    is(eval_with(text, &vec![("a".to_string(), 1u8), ("b".to_string(), 3)]).unwrap());
    is(eval_with(text, [("a", 1i64), ("b", 3)].as_slice()).unwrap());
    is(eval_with(text, &HashMap::from([("a", 1), ("b", 3)])).unwrap());
    is(eval_with(text, &HashMap::from([(Arc::<str>::from("a"), Value::Int(1)), ("b".into(), Value::Int(3))])).unwrap());
    is(eval_with(text, &BTreeMap::from([("a".to_string(), 1), ("b".to_string(), 3)])).unwrap());
    is(eval_with(text, &Variables::from([("a", 1), ("b", 3)])).unwrap());
    is(eval_with(text, &|name: &str| name.bytes().next().map(|b| (b - b'a') * 2 + 1)).unwrap());
    is(eval_with(text, &(&[("a", 1)], &(&(), &[("a", 100), ("b", 3)]))).unwrap());
    let any: Box<dyn Source> = Box::new(Variables::from([("a", 1), ("b", 3)]));
    is(eval_with(text, &*any).unwrap());
    assert_eq!(eval_with(text, &()), Err(Error::UnknownVariable("a".into())));
}

#[test]
fn only_what_is_reached_is_looked_up() {
    let asked = RefCell::new(Vec::new());
    let source = |name: &str| {
        asked.borrow_mut().push(name.to_string());
        (name != "missing").then_some(name.len() as i64)
    };
    let expr = Compiler::new().short_circuit().compile("a > 5 && missing; if(bb == 2, ccc, missing)").unwrap();
    assert_eq!(expr.eval_with(&source), Ok(Value::Int(3)));
    assert_eq!(*asked.borrow(), ["a", "bb", "ccc"]);
}

#[test]
fn results_borrow_from_the_source() {
    let expr = Expr::new("text").unwrap();
    let source = Variables::from([("text", "a long text that nobody copies")]);
    let Value::String(text) = expr.eval_with(&source).unwrap() else { panic!() };
    assert_eq!(text.as_ptr(), source["text"].as_str().unwrap().as_ptr());
}

#[test]
fn what_is_assigned_with_a_source_that_is_not_changed_is_gone() {
    let source = Variables::from([("a", 1)]);
    let expr = Expr::new("a += 1; b = a; (a, b)").unwrap();
    for _ in 0..2 {
        assert_eq!(expr.eval_with(&source), Ok(vec![Value::Int(2), Value::Int(2)].into()));
    }
    assert_eq!(source, Variables::from([("a", 1)]));
}

#[test]
fn slots_and_a_source() {
    let expr = Compiler::new().names(&["a"]).compile("a + b").unwrap();
    assert_eq!(expr.eval_slots_with(&[1.into()], &[("a", 100), ("b", 2)]), Ok(Value::Int(3)));
    assert_eq!(expr.eval_slots_with(&[], &[("a", 100), ("b", 2)]), Err(Error::MissingSlot(0)));
}

#[test]
fn assignments_stay() {
    fn check(store: &mut impl Store, after: impl Store) {
        assert_eq!(eval_mut("a = 1; b = \"x\"; b += \"y\"; (\"c\" + \"d\") = (a, b)", store), Ok(Value::Empty));
        for name in ["a", "b", "cd", "e"] {
            assert_eq!(store.get(name), after.get(name), "{name}");
        }
    }
    let pairs = || {
        let list = Value::Tuple(vec![1.into(), "xy".into()]);
        [("a", Value::Int(1)), ("b", "xy".into()), ("cd", list)]
    };
    check(&mut Variables::new(), Variables::from(pairs()));
    check(&mut HashMap::<String, Value>::new(), pairs().map(|(k, v)| (k.to_string(), v)).into_iter().collect::<HashMap<_, _>>());
    check(&mut BTreeMap::<Box<str>, Value>::new(), pairs().map(|(k, v)| (k.into(), v)).into_iter().collect::<BTreeMap<Box<str>, _>>());
}

#[test]
fn assignments_before_an_error_stay() {
    let mut variables = Variables::from([("a", 1)]);
    assert!(eval_mut("a = 2; b = 3; a = 1 / 0; b = 4", &mut variables).is_err());
    assert_eq!(variables, Variables::from([("a", 2), ("b", 3)]));
}

#[test]
fn a_variable_keeps_its_type_between_evaluations() {
    let mut variables = Variables::from([("a", 1)]);
    let error = eval_mut("a = 2.5", &mut variables).unwrap_err();
    assert_eq!(error.to_string(), "Expected a Value::Int, but got Float(2.5).");
    Compiler::new().untyped_variables().compile("a = 2.5").unwrap().eval_mut(&mut variables).unwrap();
    assert_eq!(variables["a"], Value::Float(2.5));
    // The program can do what an expression cannot.
    assert_eq!(variables.insert("a", "text"), Some(Value::Float(2.5)));
}

/// A name that a comment interrupts is in the text only in parts, and one that is made during the evaluation not at all.
#[test]
fn names_that_are_not_in_the_text() {
    let variables = Variables::from([("price", 5), ("größe", 7), ("qty", 3)]);
    let text = "pri/* the */ce * gr/**/öße + price - qty + unk/**/nown";
    let compiler = Compiler::new();
    for compiler in [compiler, compiler.short_circuit(), compiler.locate_errors(), compiler.max_built_bytes(1 << 20)] {
        let expr = compiler.compile(text.trim_end_matches(" + unk/**/nown")).unwrap();
        assert_eq!(expr.clone().eval_with(&variables), Ok(Value::Int(37)));
        let missing = compiler.compile(text).unwrap().eval_with(&variables).unwrap_err();
        assert!(missing.to_string().contains("\"unknown\""), "{missing}");

        let mut store = variables.clone();
        let expr = compiler.compile("t/**/otal = pri//\nce; tot/**/al += 1; \"q\" + \"ty\" = 9; total + qt/**/y").unwrap();
        assert_eq!(expr.eval_mut(&mut store), Ok(Value::Int(15)));
        assert_eq!((&store["total"], &store["qty"]), (&Value::Int(6), &Value::Int(9)));

        // The same for a store that is asked again after each assignment.
        let mut meter = Meter { level: 1.0, history: Vec::new() };
        let expr = compiler.compile("l/**/evel = le/**/vel + 25; level; lev/**/el - 1").unwrap();
        assert_eq!(expr.eval_mut(&mut meter), Ok(Value::Float(9.0)));

        // A compiler's names are variables too if any name may be assigned to.
        let names = ["not in the text", "", "a"];
        let expr = compiler.names(&names).compile("\"a\" + \"\" += 1; \"\" = 5; a").unwrap();
        assert_eq!(expr.eval(&[0.into(), 1.into(), 2.into()]), Ok(Value::Int(3)));
    }
}

#[test]
fn any_number_of_names() {
    for n in [1, 3, 4, 5, 15, 16, 17, 18, 100, 1000] {
        let names: Vec<_> = (0..n).map(|n| format!("n{n}")).collect();
        let values: Variables = names.iter().zip(1i64..).map(|(name, value)| (name.as_str(), value)).collect();
        // Each is read twice.
        let text = format!("{} + {}", names.join(" + "), names.join(" + "));
        let compiler = Compiler::new().max_operators(usize::MAX).max_code_len(usize::MAX);
        let sum = n * (n + 1);
        assert_eq!(compiler.compile(&text).unwrap().eval_with(&values), Ok(Value::Int(sum)), "{n}");
        // And assigned to.
        let text = format!("{}; {text}", names.iter().map(|name| format!("{name} += 1")).collect::<Vec<_>>().join(";"));
        let mut store = values.clone();
        assert_eq!(compiler.compile(&text).unwrap().eval_mut(&mut store), Ok(Value::Int(sum + 2 * n)), "{n}");
        assert_eq!(store[&names[n as usize - 1]], Value::Int(n + 1));
    }
}

/// A store with rules of its own.
struct Meter {
    level: f64,
    history: Vec<f64>,
}

impl Source for Meter {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        match name {
            "level" => Ok(Some(self.level.into())),
            "history" => Ok(Some(self.history.to_value())),
            "broken" => Err("the meter is broken".into()),
            _ => Ok(None),
        }
    }
    fn call(&self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'_>>, Error> {
        match name {
            "above" => Ok(Some((self.level > argument.as_number()?).into())),
            _ => Ok(None),
        }
    }
}

impl Store for Meter {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        match name {
            "level" => {
                self.level = value.as_number()?.clamp(0.0, 10.0);
                self.history.push(self.level);
            }
            _ => return Err(format!("{name} cannot be changed").into()),
        }
        Ok(())
    }
}

#[test]
fn a_store_of_ones_own() {
    let mut meter = Meter { level: 1.0, history: Vec::new() };
    assert_eq!(eval_mut("level = 25.0; level", &mut meter), Ok(Value::Float(10.0)));
    assert_eq!(eval_mut("above 9.5", &mut meter), Ok(Value::Boolean(true)));
    assert_eq!(eval_with("above(1) && above 11", &meter), Ok(Value::Boolean(false)));
    assert_eq!(eval_with("below 1", &meter), Err(Error::UnknownFunction("below".into())));
    assert_eq!(eval_mut("level = 2.0; level = 0.5; history", &mut meter), Ok(Value::Tuple([10.0, 2.0, 0.5].map(Value::Float).into())));
    // A list is copied only for an expression that may change it.
    meter.history = vec![0.0; 1000];
    let compiler = Compiler::new().max_built_bytes(1000);
    assert_eq!(compiler.compile("len(history)").unwrap().eval_mut(&mut meter), Ok(Value::Int(1000)));
    assert_eq!(compiler.compile("level = 1.0; len(history)").unwrap().eval_mut(&mut meter), Err(Error::TooLarge(1000)));
    assert_eq!(eval_mut("other = 1", &mut meter), Err(Error::Message("other cannot be changed".into())));
    assert_eq!(eval_with("1 + broken", &meter), Err(Error::Message("the meter is broken".into())));
    let located = Compiler::new().locate_errors().compile("1 + broken").unwrap();
    assert_eq!(located.eval_with(&meter).unwrap_err().position(), Some(4..10));
}

#[test]
fn values_both_ways() {
    fn both<T: ToValue + FromValue + PartialEq + std::fmt::Debug + Clone>(rust: T, value: Value<'_>) {
        assert_eq!(rust.to_value(), value);
        assert_eq!(rust.clone().into_value(), value);
        assert_eq!(T::from_value(&value), Ok(rust));
    }
    both(1u8, Value::Int(1));
    both(-1i128, Value::Int(-1));
    both(u32::MAX, Value::Int(u32::MAX.into()));
    both(0.5f32, Value::Float(0.5));
    both(2.5, Value::Float(2.5));
    both(true, Value::Boolean(true));
    both("text".to_string(), "text".into());
    both((), Value::Empty);
    both(None::<i64>, Value::Empty);
    both(Some(3i64), Value::Int(3));
    both(vec![vec![1i64], vec![]], Value::Tuple(vec![vec![Value::Int(1)].into(), vec![].into()]));
    both(Value::Float(1.0), Value::Float(1.0));
    // As an expression reads it.
    assert_eq!(u64::MAX.to_value(), quickexpr::eval(&u64::MAX.to_string()).unwrap());
    assert_eq!(['a', 'b'].to_value(), Value::Tuple(vec!["a".into(), "b".into()]));

    assert_eq!(f64::from_value(&Value::Int(3)), Ok(3.0));
    assert_eq!(u8::from_value(&Value::Int(300)), Err("the number does not fit into u8".into()));
    assert!(i64::from_value(&Value::Float(3.0)).is_err());
    assert_eq!(i64::try_from(Value::Int(3)), Ok(3));
    assert_eq!(String::try_from(Value::from("a")), Ok("a".to_string()));
    assert!(String::try_from(Value::Empty).is_err());
    assert_eq!(Vec::try_from(Value::Tuple(vec![1.into()])), Ok(vec![Value::Int(1)]));
}

#[test]
fn a_collection_like_others() {
    let mut variables: Variables = [("b", 2), ("a", 1)].into_iter().collect();
    variables.extend([("c".to_string(), "text")]);
    assert_eq!(variables.len(), 3);
    assert_eq!(variables.iter().map(|(name, _)| name).collect::<Vec<_>>(), ["a", "b", "c"]);
    assert_eq!(variables.get("d"), None);
    assert_eq!(variables.remove("c"), Some("text".into()));
    assert_eq!(variables.into_iter().next(), Some(("a".to_string(), Value::Int(1))));
}

/// A source can read names that are numbers written in a way of its own.
#[test]
fn names_that_are_numbers() {
    let hex = |name: &str| i64::from_str_radix(name.strip_prefix('$')?, 16).ok();
    assert_eq!(quickexpr::eval_with("$fd + $0a", &hex), Ok(Value::Int(263)));
    assert_eq!(quickexpr::eval_with("$fx", &hex), Err(Error::UnknownVariable("$fx".into())));
}

/// A store in which setting one name changes another, so every name has to be read when its turn comes, and not before.
#[derive(Clone, Debug, PartialEq)]
struct Linked([Value<'static>; 4]);

const LINKED: [&str; 4] = ["a", "b", "c", "d"];

impl Source for Linked {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(LINKED.iter().position(|one| *one == name).map(|at| self.0[at].to_value()))
    }
}

impl Store for Linked {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        let at = LINKED.iter().position(|one| *one == name).ok_or("no such name")?;
        if let (Value::Int(int), Value::Int(next)) = (&value, &self.0[(at + 1) % 4]) {
            self.0[(at + 1) % 4] = Value::Int((next + int) % 1000);
        }
        self.0[at] = value;
        Ok(())
    }
}

/// What the language says, one term after the other.
fn plainly(term: Term<'_>, store: &mut Linked, short: bool) -> Result<Value<'static>, Error> {
    let operands: Vec<Term> = term.operands().collect();
    let combine = |operator: &str, left: Value<'static>, right: Value<'static>| {
        let (names, values) = (["left", "right"], [left, right]);
        let step = Compiler::new().names(&names).compile(&format!("left {operator} right"))?;
        step.eval(&values).map(Value::into_owned)
    };
    match term.kind() {
        TermKind::Value(value) => Ok(value.clone()),
        TermKind::Name(name) => store.get(name)?.map(Value::into_owned).ok_or_else(|| Error::UnknownVariable(name.into())),
        TermKind::Binary(operator @ ("&&" | "||")) if short => {
            let left = plainly(operands[0], store, short)?;
            match left.as_bool()? == (operator == "||") {
                true => Ok(left),
                false => plainly(operands[1], store, short)?.as_bool().map(Value::Boolean),
            }
        }
        TermKind::Call("if") if short => {
            let test = plainly(operands[0], store, short)?.as_bool()?;
            plainly(operands[if test { 1 } else { 2 }], store, short)
        }
        TermKind::Assign(operator) => {
            // The name comes first when it has to be worked out.
            let name = match operands[0].kind() {
                TermKind::Target(name) => name.to_string(),
                _ => plainly(operands[0], store, short)?.as_str()?.to_string(),
            };
            let mut value = plainly(operands[1], store, short)?;
            let old = store.get(&name)?.map(Value::into_owned);
            if operator != "=" {
                let old = old.clone().ok_or_else(|| Error::UnknownVariable(name.as_str().into()))?;
                value = combine(operator.trim_end_matches('='), old, value)?;
            }
            if old.is_some_and(|old| old.type_of() != value.type_of()) {
                return Err("another type".into());
            }
            store.set(&name, value).map(|()| Value::Empty)
        }
        kind => {
            let values = operands.into_iter().map(|term| plainly(term, store, short)).collect::<Result<Vec<_>, _>>()?;
            match (kind, <[_; 2]>::try_from(values.clone())) {
                (TermKind::Binary(operator), Ok([left, right])) => combine(operator, left, right),
                (TermKind::Chain, _) => Ok(values.last().cloned().unwrap_or(Value::Empty)),
                (TermKind::List, _) => Ok(Value::Tuple(values)),
                (TermKind::Call("if"), _) => Ok(values[if values[0].as_bool()? { 1 } else { 2 }].clone()),
                (TermKind::Call(name), _) => {
                    let call = Compiler::new().names(&["all"]).compile(&format!("{name}(all)"))?;
                    call.eval(&[Value::Tuple(values)]).map(Value::into_owned)
                }
                (kind, _) => panic!("{kind:?}"),
            }
        }
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % n
    }

    fn number(&mut self, depth: u32) -> String {
        let name = LINKED[self.below(4) as usize];
        if depth == 0 {
            return if self.below(4) == 0 { self.below(9).to_string() } else { name.into() };
        }
        let next = depth - 1;
        match self.below(12) {
            0..=2 => name.into(),
            3 | 4 => format!("({} + {})", self.number(next), self.number(next)),
            5 => format!("({}; {})", self.assignment(next), self.number(next)),
            6 => format!("({}; {}; {})", self.assignment(next), self.assignment(next), self.number(next)),
            7 => format!("max({}, {})", self.number(next), self.number(next)),
            8 => format!("if({}, {}, {})", self.test(next), self.number(next), self.number(next)),
            9 => format!("len(\"x\", {}, {})", self.number(next), self.number(next)),
            10 => format!("({} * {} % 97)", self.number(next), self.number(next)),
            _ => format!("min({}, {}, {})", self.number(next), self.number(next), self.number(next)),
        }
    }

    fn test(&mut self, depth: u32) -> String {
        let next = depth.saturating_sub(1);
        match self.below(if depth == 0 { 2 } else { 6 }) {
            0 => format!("{} > {}", self.number(next), self.number(next)),
            1 => format!("{} == {}", self.number(next), self.number(next)),
            2 => format!("({} && {})", self.test(next), self.test(next)),
            3 => format!("({} || {})", self.test(next), self.test(next)),
            4 => format!("({}; {})", self.assignment(next), self.test(next)),
            _ => format!("({}, {}) == ({}, {})", self.number(next), self.number(next), self.number(next), self.number(next)),
        }
    }

    fn assignment(&mut self, depth: u32) -> String {
        let name = LINKED[self.below(4) as usize];
        let value = if self.below(40) == 0 { self.test(depth) } else { self.number(depth) };
        match self.below(9) {
            0 => format!("(\"{name}\") = {value}"),
            1 => format!("(\"\" + \"{name}\") += {value}"),
            2 | 3 => format!("{name} += {value}"),
            _ => format!("{name} = {value}"),
        }
    }
}

#[test]
fn every_name_is_read_when_its_turn_comes() {
    let mut random = Random(88_172_645_463_325_252);
    let settings = [Compiler::new(), Compiler::new().short_circuit(), Compiler::new().short_circuit().locate_errors()];
    let mut good = 0;
    let times = times(10_000, 100_000);
    for turn in 0..times {
        let depth = 1 + (turn % 3) as u32;
        let mut text = random.number(depth);
        for _ in 0..random.below(4) {
            text = format!("{}; {text}", if random.below(3) == 0 { random.test(depth) } else { random.assignment(depth) });
        }
        for (at, compiler) in settings.iter().enumerate() {
            let expr = compiler.compile(&text).unwrap();
            let start = Linked([1, 2, 30, 400].map(Value::Int));
            let (mut store, mut plain) = (start.clone(), start);
            let result = expr.eval_mut(&mut store).map(Value::into_owned);
            let expected = plainly(expr.syntax().root(), &mut plain, at > 0);
            assert_eq!(result.is_ok(), expected.is_ok(), "{text}: {result:?}, {expected:?}");
            if let (Ok(result), Ok(expected)) = (result, expected) {
                assert_eq!(result, expected, "{text}");
                good += 1;
            }
            assert_eq!(store, plain, "{text}");
        }
    }
    assert!(good > times, "only {good}");
}
