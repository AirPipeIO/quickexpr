//! Values by name, and assignments that stay.

use quickexpr::{eval_mut, eval_with, Compiler, Error, Expr, FromValue, Source, Store, ToValue, Value, Variables};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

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

/// A store with rules of its own.
struct Meter {
    level: f64,
}

impl Source for Meter {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        match name {
            "level" => Ok(Some(self.level.into())),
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
            "level" => self.level = value.as_number()?.clamp(0.0, 10.0),
            _ => return Err(format!("{name} cannot be changed").into()),
        }
        Ok(())
    }
}

#[test]
fn a_store_of_ones_own() {
    let mut meter = Meter { level: 1.0 };
    assert_eq!(eval_mut("level = 25.0; level", &mut meter), Ok(Value::Float(10.0)));
    assert_eq!(eval_mut("above 9.5", &mut meter), Ok(Value::Boolean(true)));
    assert_eq!(eval_with("above(1) && above 11", &meter), Ok(Value::Boolean(false)));
    assert_eq!(eval_with("below 1", &meter), Err(Error::UnknownFunction("below".into())));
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
