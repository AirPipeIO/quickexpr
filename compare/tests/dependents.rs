//! The expressions that published crates write for evalexpr, put to both. `dependents/` has them, and a script that runs
//! the tests of some of those crates with quickexpr in the place of evalexpr.

use evalexpr::{ContextWithMutableFunctions, ContextWithMutableVariables, HashMapContext};
use quickexpr::{Compiler, Function, Value, Variables};

const EXPRESSIONS: &str = include_str!("../dependents/expressions.txt");

/// A value of evalexpr's, for the same text.
fn theirs(value: &Value<'_>) -> evalexpr::Value {
    match value {
        Value::String(text) => evalexpr::Value::String(text.to_string()),
        Value::Float(float) => evalexpr::Value::Float(*float),
        Value::Int(int) => evalexpr::Value::Int(*int),
        Value::Boolean(boolean) => evalexpr::Value::Boolean(*boolean),
        Value::Tuple(list) => evalexpr::Value::Tuple(list.iter().map(theirs).collect()),
        Value::Empty => evalexpr::Value::Empty,
    }
}

#[test]
fn the_same_answers() {
    let (mut crates, mut expressions) = (0, 0);
    let (mut variables, mut functions, mut context) = (Variables::new(), Vec::new(), HashMapContext::new());
    for line in EXPRESSIONS.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if line.starts_with("== ") {
            crates += 1;
            (variables, functions, context) = (Variables::new(), Vec::new(), HashMapContext::new());
        } else if let Some(assignments) = line.strip_prefix("with ") {
            quickexpr::eval_mut(assignments, &mut variables).unwrap();
            for (name, value) in &variables {
                context.set_value(name.into(), theirs(value)).unwrap();
            }
        } else if let Some(names) = line.strip_prefix("functions ") {
            for name in names.split(' ') {
                functions.push(Function::new(name, |argument| Ok(argument.clone().into_owned())));
                context.set_function(name.into(), evalexpr::Function::new(|argument| Ok(argument.clone()))).unwrap();
            }
        } else {
            expressions += 1;
            let expected = evalexpr::eval_with_context_mut(line, &mut context.clone());
            let expected = expected.map(|value| format!("{value:?}")).map_err(|error| error.to_string());
            for compiler in [Compiler::evalexpr_11(), Compiler::new()] {
                let result = compiler.functions(&functions).compile(line).and_then(|expr| Ok(expr.eval_with(&variables)?.into_owned()));
                let result = result.map(|value| format!("{:?}", theirs(&value))).map_err(|error| error.to_string());
                assert_eq!(result, expected, "{line}");
            }
        }
    }
    println!("{expressions} expressions of {crates} crates");
    assert!(crates >= 17 && expressions >= 120, "{expressions} of {crates}");
}
