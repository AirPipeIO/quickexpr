//! The same values by name and in slots give the same result, and what is assigned is kept the same way by every kind
//! of store.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::{Error, Source, Store, ToValue, Value, Variables};
use quickexpr_fuzz::{check_same, compiler, Any, NAMES};
use std::collections::HashMap;

/// A store that is not said to be plain, so the evaluation has to tell it everything at once.
struct Told(HashMap<String, Value<'static>>);

impl Source for Told {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(self.0.get(name).map(ToValue::to_value))
    }
}

impl Store for Told {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        self.0.insert(name.into(), value);
        Ok(())
    }
}

fuzz_target!(|input: (u32, [Any; 4], &str)| {
    let (bits, slots, text) = input;
    // Without `strict`, which knows less about names, and without slots for the names.
    let compiler_ = compiler(bits & !(1 << 9 | 1 << 13));
    let Ok(expr) = compiler_.compile(text) else { return };
    let pairs = || NAMES.into_iter().zip(slots.each_ref().map(Any::value));
    let list: Vec<_> = pairs().collect();
    let result = expr.eval_with(&list);

    let mut variables: Variables = pairs().collect();
    check_same(&expr.eval_with(&variables), &result);
    let mut map: HashMap<String, _> = pairs().map(|(name, value)| (name.into(), value.into_owned())).collect();
    let mut told = Told(map.clone());
    let kept = expr.eval_mut(&mut variables).map(Value::into_owned);
    check_same(&expr.eval_mut(&mut map).map(Value::into_owned), &kept);
    // Its values are copied when anything is assigned, and that counts for the limits.
    let result = expr.eval_mut(&mut told).map(Value::into_owned);
    if matches!(result.as_ref().map_err(|error| error.clone().without_position()), Err(Error::TooLarge(_))) {
        return;
    }
    check_same(&result, &kept);
    let sorted = |map: HashMap<String, Value<'static>>| map.into_iter().collect::<Variables>();
    let shown = format!("{variables:?}");
    assert_eq!(shown, format!("{:?}", sorted(map)));
    assert_eq!(shown, format!("{:?}", sorted(told.0)));
});
