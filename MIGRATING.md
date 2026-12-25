# From evalexpr 11

The expressions stay as they are: `Compiler::evalexpr_11()` gives the values and the error messages that evalexpr
11 gives. What changes is the Rust around them. This page has, for every public item of evalexpr 11, what to write
in its place. Every example on it is a test of this crate.

- [The change most programs need](#the-change-most-programs-need)
- [The same answers](#the-same-answers)
- [Evaluating](#evaluating)
- [Variables](#variables)
- [Functions](#functions)
- [Looking into an expression](#looking-into-an-expression)
- [Values](#values)
- [Errors](#errors)
- [Serde](#serde)
- [What was asked for in evalexpr](#what-was-asked-for-in-evalexpr)
- [Other](#other)

## The change most programs need

With evalexpr 11, a rule that is checked for many orders:

```text
let rule = build_operator_tree(r#"plan == "pro" && total > limit"#)?;
for order in &orders {
    let mut context = HashMapContext::new();
    context.set_value("plan".into(), order.plan.clone().into())?;
    context.set_value("total".into(), order.total.into())?;
    context.set_value("limit".into(), 100.into())?;
    if rule.eval_boolean_with_context(&context)? { /* ... */ }
}
```

With quickexpr the names are given once, when the rule is compiled, and each evaluation gets the values in the same
order. Nothing is copied and there is no map to fill:

```rust
use quickexpr::{Compiler, Value};
# struct Order { plan: String, total: f64 }
# let orders = [Order { plan: "pro".into(), total: 120.0 }];

let rule = Compiler::evalexpr_11()
    .names(&["plan", "total"])
    .constants(&[("limit", Value::Int(100))])
    .compile(r#"plan == "pro" && total > limit"#)?;
for order in &orders {
    if rule.eval_bool(&[order.plan.as_str().into(), order.total.into()])? { /* ... */ }
}
# Ok::<(), quickexpr::Error>(())
```

When the names are not known while compiling, or the values come from somewhere else, there is
[`eval_with`](#variables), which looks them up.

## The same answers

`Compiler::evalexpr_11()` is a `Compiler` like any other, so other settings can be added to it. It differs from
`Compiler::new()`, which `Expr::new` and `quickexpr::eval` use, in two things:

- It hardly has limits: text of any length, up to 1 GiB of strings and lists at one time, and 2,000 lists inside
  each other. `Compiler::new()` stops earlier, so use that for expressions from strangers.
- `min` and `max` start from the largest and the smallest integer, as in evalexpr. In `Compiler::new()` they look
  only at the values they are given, which matters for floats beyond ±9.2e18 and for an empty list.

Two things are errors with both that are none in evalexpr: `str::substring` in the middle of a character, and an
evaluation that goes over the limits. `max_nesting` and `max_held_bytes` raise those.

```rust
use quickexpr::{Compiler, Expr, Value};

let text = "max(-1.0e30, -2.0e30)";
assert_eq!(Compiler::evalexpr_11().compile(text)?.eval(&[])?, Value::Int(i64::MIN));
assert_eq!(Expr::new(text)?.eval(&[])?, Value::Float(-1.0e30));
# Ok::<(), quickexpr::Error>(())
```

The examples from here on use `Compiler::new()` and `Expr::new`, which are shorter to read.

## Evaluating

| evalexpr 11 | quickexpr |
|---|---|
| `eval(text)` | `quickexpr::eval(text)` |
| `eval_with_context(text, &context)` | `quickexpr::eval_with(text, &variables)` |
| `eval_with_context_mut(text, &mut context)` | `quickexpr::eval_mut(text, &mut variables)` |
| `build_operator_tree(text)` | `Expr::new(text)`, or `compile(text)` of a `Compiler` |
| `node.eval()` | `expr.eval(&[])` |
| `node.eval_with_context(&context)` | `expr.eval_with(&variables)` |
| `node.eval_with_context_mut(&mut context)` | `expr.eval_mut(&mut variables)` |
| `eval_boolean…` | `.as_bool()?` after any of these, or `expr.eval_bool(&values)` |
| `eval_int…`, `eval_float…`, `eval_number…` | `.as_int()?`, `.as_float()?`, `.as_number()?` |
| `eval_string…`, `eval_tuple…`, `eval_empty…` | `.as_str()?`, `.as_tuple()?`, `.as_empty()?` |

```rust
use quickexpr::{Expr, Variables};

assert_eq!(quickexpr::eval("6 * 7")?.as_int()?, 42);

let mut variables = Variables::from([("a", 2)]);
assert_eq!(quickexpr::eval_with("a * 1.5", &variables)?.as_number()?, 3.0);

let expr = Expr::new("b = a + 1; a < b")?;
assert!(expr.eval_mut(&mut variables)?.as_bool()?);
assert_eq!(variables["b"].as_int()?, 3);
# Ok::<(), quickexpr::Error>(())
```

`eval_with_context` refuses an assignment, as its context cannot change. Here an assignment can be used within one
evaluation and is gone after it, unless the compiler is `read_only`:

```rust
use quickexpr::{Compiler, Error, Expr, Variables};

let variables = Variables::from([("a", 2)]);
assert_eq!(Expr::new("b = a * a; b + 1")?.eval_with(&variables)?.as_int()?, 5);
let reads = Compiler::new().read_only().compile("b = a * a; b + 1")?;
assert_eq!(reads.eval_with(&variables), Err(Error::ReadOnly));
# Ok::<(), Error>(())
```

## Variables

| evalexpr 11 | quickexpr |
|---|---|
| `HashMapContext` | `Variables`, or a map or list of your own: anything that is a `Source` |
| `context_map! { "a" => 1, "b" => "x" }` | `Variables::from([("a", Value::from(1)), ("b", "x".into())])` |
| `math_consts_context!(PI, E)` | `Compiler::constants`, see below |
| `context.set_value("a".into(), 1.into())` | `variables.insert("a", 1)` |
| `context.get_value("a")` | `variables.get("a")`, or `variables["a"]` |
| `iter_variables()`, `iter_variable_names()` | `for (name, value) in &variables` |
| `clear_variables()`, `clear()` | `variables.clear()` |
| `EmptyContextWithBuiltinFunctions` | `expr.eval(&[])` |
| `EmptyContext` | the same, with `Compiler::builtins(&[])` |
| a type of yours that is a `Context` | the same type as a `Source` |
| `ContextWithMutableVariables` | `Store` |

`insert` takes a value of any type, where `set_value` refuses one of another type than the variable has. An
expression that assigns another type is refused as in evalexpr.

Maps, lists of pairs and closures can be used as they are, and two sources together. Their values are numbers, strings
or any other type that is `ToValue`. It takes the place of `impl From<YourType> for Value`:

```rust
use quickexpr::{Expr, ToValue, Value};
use std::collections::HashMap;

let price = Expr::new("price * qty + shipping")?;
let order = HashMap::from([("price", 2.5), ("qty", 4.0)]);
let defaults = [("shipping", 5)];
assert_eq!(price.eval_with(&(&order, &defaults))?, Value::Float(15.0));

let length = |name: &str| Some(name.len());
assert_eq!(Expr::new("abc + de")?.eval_with(&length)?, Value::Int(5));

enum Field {
    Number(f64),
    Text(String),
}

impl ToValue for Field {
    fn to_value(&self) -> Value<'_> {
        match self {
            Field::Number(number) => Value::Float(*number),
            Field::Text(text) => text.as_str().into(),
        }
    }
}

let row = HashMap::from([("first".to_string(), Field::Text("Ada".into())), ("age".to_string(), Field::Number(36.0))]);
assert_eq!(quickexpr::eval_with("first + \" is \" + str::from(age)", &row)?.as_str()?, "Ada is 36");
# Ok::<(), quickexpr::Error>(())
```

A type of your own gives the values of the names that an evaluation asks for, and an error of its own when it has to:

```rust
use quickexpr::{Error, Expr, Source, Store, Value};

struct Registers([i64; 4]);

fn number(name: &str) -> Option<usize> {
    name.strip_prefix('r')?.parse().ok().filter(|n| *n < 4)
}

impl Source for Registers {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(number(name).map(|n| self.0[n].into()))
    }
}

// Only for a type that expressions can assign to.
impl Store for Registers {
    fn set(&mut self, name: &str, value: Value<'static>) -> Result<(), Error> {
        let n = number(name).ok_or("no such register")?;
        self.0[n] = value.as_int()?;
        Ok(())
    }
}

let mut registers = Registers([1, 2, 0, 0]);
Expr::new("r2 = r0 + r1; r3 = r2 * 10")?.eval_mut(&mut registers)?;
assert_eq!(registers.0, [1, 2, 3, 30]);
assert_eq!(Expr::new("r9 = 1")?.eval_mut(&mut registers), Err("no such register".into()));
# Ok::<(), Error>(())
```

Constants are part of the compiled expression, and an expression cannot assign to them:

```rust
use quickexpr::{Compiler, Value};
use std::f64::consts::{E, PI};

let constants = [("PI", Value::Float(PI)), ("E", Value::Float(E))];
let half = Compiler::new().constants(&constants).compile("PI / 2")?;
assert_eq!(half.eval(&[])?.as_number()?, PI / 2.0);
# Ok::<(), quickexpr::Error>(())
```

## Functions

| evalexpr 11 | quickexpr |
|---|---|
| `context.set_function("f".into(), Function::new(call))` | `Compiler::functions(&[Function::new("f", call)])` |
| `clear_functions()`, `clear()` | another `Compiler` |
| `Context::call_function` | `Source::call` |
| `set_builtin_functions_disabled(true)` | `Compiler::builtins(&[])`, or the names of those to keep |
| `are_builtin_functions_disabled()` | none: it is a setting of the compiler, which the program knows |
| `GetFunctionContext::get_function` | none: keep the `Function`s, `function.name()` says which is which |

Functions belong to the compiler, so the name of a function is looked up once. The closure gets one value, as in
evalexpr. `Function::typed` takes the arguments apart and checks them:

```rust
use quickexpr::{Compiler, Function, Value};

let functions = [
    Function::new("double", |argument| Ok(Value::Int(argument.as_int()? * 2))),
    Function::new("area", |argument| {
        let [width, height] = argument.as_array()?;
        Ok(Value::Float(width.as_number()? * height.as_number()?))
    }),
    Function::typed("starts_with", |text: &str, start: &str| text.starts_with(start)),
];
let compiler = Compiler::new().functions(&functions);
assert_eq!(compiler.compile("area(double(2), 1.5)")?.eval(&[])?, Value::Float(6.0));
assert_eq!(compiler.compile(r#"starts_with("quickexpr", "quick")"#)?.eval(&[])?, Value::Boolean(true));
# Ok::<(), quickexpr::Error>(())
```

Functions that are known only when the expression is evaluated come from the source of the evaluation:

```rust
use quickexpr::{Error, Source, Value};

struct Plugins;

impl Source for Plugins {
    fn get(&self, _: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(None)
    }
    fn call(&self, name: &str, argument: &Value<'_>) -> Result<Option<Value<'_>>, Error> {
        match name {
            "shout" => Ok(Some(argument.as_str()?.to_uppercase().into())),
            _ => Ok(None),
        }
    }
}

assert_eq!(quickexpr::eval_with(r#"shout "hey""#, &Plugins)?.as_str()?, "HEY");
# Ok::<(), Error>(())
```

## Looking into an expression

| evalexpr 11 | quickexpr |
|---|---|
| `iter_identifiers()` | `expr.identifiers()` |
| `iter_variable_identifiers()` | those of `Role::Read` and `Role::Assign` |
| `iter_read_variable_identifiers()`, `iter_write_variable_identifiers()` | `Role::Read`, `Role::Assign` |
| `iter_function_identifiers()` | `Role::Call` |
| `iter_identifiers_mut()` and its like | `Compiler::rename` |
| `node.operator()`, `node.children()` | `term.kind()`, `term.operands()` of `expr.syntax()` |
| `node.iter()` | `expr.syntax().root().iter()` |
| `operator_mut()`, `children_mut()`, `iter_operators_mut()` | write the text anew from `expr.syntax()`, see below |
| `Operator`, `PartialToken` | `TermKind` |
| `format!("{node}")` | `expr.text()`, or `{:#?}` of a term |

`identifiers` says where in the text each name is, too:

```rust
use quickexpr::{Compiler, Expr, Role};

let text = "total = price * qty; max(total, 5)";
let names = |role| -> Vec<String> {
    let all = Expr::new(text).unwrap().identifiers();
    all.into_iter().filter(|identifier| identifier.role == role).map(|identifier| identifier.name).collect()
};
assert_eq!(names(Role::Read), ["price", "qty", "total"]);
assert_eq!(names(Role::Assign), ["total"]);
assert_eq!(names(Role::Call), ["max"]);

let renamed = Compiler::new().rename(text, |identifier| (identifier.name == "qty").then(|| "amount".into()))?;
assert_eq!(renamed, "total = price * amount; max(total, 5)");
# Ok::<(), quickexpr::Error>(())
```

`syntax` gives the operators, calls and values as a tree to walk through. This one refuses what is not on a list, and
writes `^` as a call of another function:

```rust
use quickexpr::{Expr, Term, TermKind};

fn rewrite(term: Term<'_>) -> Result<String, String> {
    let operands = term.operands().map(rewrite).collect::<Result<Vec<_>, _>>()?;
    match (term.kind(), &*operands) {
        (TermKind::Value(_) | TermKind::Name(_), _) => Ok(term.text().into()),
        (TermKind::Binary("^"), [base, exponent]) => Ok(format!("power({base}, {exponent})")),
        (TermKind::Unary(operator), [value]) => Ok(format!("{operator}({value})")),
        (TermKind::Binary(operator), [left, right]) => Ok(format!("({left} {operator} {right})")),
        (TermKind::Call(name @ ("min" | "max")), arguments) => Ok(format!("{name}({})", arguments.join(", "))),
        _ => Err(format!("not allowed: {}", term.text())),
    }
}

assert_eq!(rewrite(Expr::new("2 * max(x, 1) ^ 2")?.syntax().root()).unwrap(), "(2 * power(max(x, 1), 2))");
assert_eq!(rewrite(Expr::new("1 + len(x)")?.syntax().root()), Err("not allowed: len(x)".into()));
# Ok::<(), quickexpr::Error>(())
```

## Values

| evalexpr 11 | quickexpr |
|---|---|
| `Value::String(String)` | `Value::String(Cow<str>)`: `Value::from("text")` borrows, `Value::from(string)` takes it |
| `Value::Float`, `Int`, `Boolean`, `Tuple`, `Empty` | the same |
| `ValueType::from(&value)` | `value.type_of()`, a `Type` |
| `is_int()`, `is_string()` and so on | `matches!(value, Value::Int(_))`, or `value.type_of() == Type::Int` |
| `is_number()` | `value.as_number().is_ok()` |
| `as_int()`, `as_float()`, `as_number()`, `as_empty()` | the same |
| `as_boolean()` | `as_bool()` |
| `as_string()` | `as_str()`, which copies nothing; `String::try_from(value)` takes the text out |
| `as_tuple()` | the same, without a copy; `Vec::try_from(value)` takes the values out |
| `as_fixed_len_tuple(2)` | `as_array::<2>()` |
| `as_ranged_len_tuple(1..=3)` | `match value.as_tuple()? { [a] => …, [a, rest @ ..] => …, … }` |
| `str_from()` | `value.to_text()` |
| `i64::try_from(value)`, `f64::try_from(value)` and so on | the same, but `f64` takes an integer too; `value.as_float()` does not |
| `IntType`, `FloatType`, `TupleType`, `EmptyType` | `i64`, `f64`, `Vec<Value>`, `()` |
| `EMPTY_VALUE` | `Value::Empty` |

A result can borrow from the expression and from the values that it was evaluated with. `into_owned` makes one that
lives on its own, a `Value<'static>`:

```rust
use quickexpr::{Compiler, Type, Value};

let first = Compiler::new().names(&["names"]).compile("if(len(names) > 1, names, \"nobody\")")?;
let kept: Value<'static> = {
    let names = [Value::from(vec!["Ada".into(), "Grace".into()])];
    first.eval(&names)?.into_owned()
};
assert_eq!(kept.type_of(), Type::Tuple);
let [ada, grace] = kept.as_array()?;
assert_eq!((ada.as_str()?, grace.to_text()), ("Ada", "Grace".into()));
# Ok::<(), quickexpr::Error>(())
```

## Errors

The text of an error is the same, word for word. The type is `Error`, and results are plain `Result`s.

| `EvalexprError::…` | `Error::…` |
|---|---|
| `WrongOperatorArgumentAmount { expected, actual }` | `MissingOperand { expected, actual }` |
| `ExpectedString { actual }` and the others of its kind | `Expected { expected: Expected::String, actual }` |
| `ExpectedFixedLengthTuple`, `ExpectedRangedLengthTuple` | `Expected { expected: Expected::TupleOf { min, max }, .. }` |
| `TypeError { expected, actual }` | `Expected { .. }` |
| `WrongTypeCombination { .. }` | `MixedTypes(left, right)` |
| `VariableIdentifierNotFound(name)` | `UnknownVariable(name)` |
| `FunctionIdentifierNotFound(name)` | `UnknownFunction(name)` |
| `AdditionError { augend, addend }`, `SubtractionError`, `MultiplicationError`, `DivisionError`, `ModulationError` | `Arithmetic { operator, left, right }` |
| `NegationError { argument }` | `Negation(value)` |
| `UnmatchedLBrace`, `UnmatchedRBrace`, `UnmatchedDoubleQuote` | `UnmatchedOpening`, `UnmatchedClosing`, `UnmatchedQuote` |
| `MissingOperatorOutsideOfBrace` | `MissingOperator` |
| `AppendedToLeafNode` | `MisplacedValue` |
| `UnmatchedPartialToken { first, second }` | `PartialOperator { first, second }` |
| `IllegalEscapeSequence(text)` | `IllegalEscape(character)` |
| `InvalidRegex { regex, message }` | the same |
| `ContextNotMutable` | `ReadOnly` |
| `OutOfBoundsAccess` | `OutOfBounds` |
| `CustomMessage(text)` | `Message(text)` |
| `WrongFunctionArgumentAmount`, `expect_function_argument_amount` | `as_array`, or `Function::typed`, sees to it |
| `PrecedenceViolation`, `BuiltinFunctionsCannotBeEnabled`, `BuiltinFunctionsCannotBeDisabled` | none: they cannot happen |

The constructors `EvalexprError::expected_int(value)` and its like are not needed: `value.as_int()?` gives that error.
For one of its own, a function returns text:

```rust
use quickexpr::{Compiler, Error, Function, Value};

let functions = [Function::new("root", |argument| match argument.as_number()? {
    x if x < 0.0 => Err(format!("no root of {x}").into()),
    x => Ok(Value::Float(x.sqrt())),
})];
let root = Compiler::new().functions(&functions).names(&["x"]).compile("root(x)")?;
assert_eq!(root.eval(&[Value::Int(-4)]), Err(Error::Message("no root of -4".into())));
assert_eq!(root.eval(&["4".into()]).unwrap_err().to_string(), "Expected a Value::Float or Value::Int, but got String(\"4\").");
# Ok::<(), Error>(())
```

With `Compiler::locate_errors` an error also says where it is, and `error.show(text)` underlines it.

## Serde

The feature `serde_support` is `serde` here. An `Expr` is read from its text, as a `Node` is, and can be written too.
For one with names and settings, `Compiler` is a `DeserializeSeed`: its documentation has an example.

`Value` and `Variables` are written as the data they hold, `{"a": 5, "b": [1, "x"]}`, where evalexpr writes
`{"variables": {"a": {"Int": 5}}, "without_builtin_functions": false}`. To read data that evalexpr wrote:

```rust
# #[cfg(feature = "serde")] {
use quickexpr::{Value, Variables};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
enum OldValue {
    String(String),
    Float(f64),
    Int(i64),
    Boolean(bool),
    Tuple(Vec<OldValue>),
    Empty,
}

#[derive(Deserialize)]
struct OldContext {
    variables: HashMap<String, OldValue>,
}

fn value(old: OldValue) -> Value<'static> {
    match old {
        OldValue::String(text) => text.into(),
        OldValue::Float(float) => float.into(),
        OldValue::Int(int) => int.into(),
        OldValue::Boolean(boolean) => boolean.into(),
        OldValue::Tuple(values) => values.into_iter().map(value).collect::<Vec<_>>().into(),
        OldValue::Empty => Value::Empty,
    }
}

let json = r#"{"variables": {"a": {"Int": 5}, "b": {"Tuple": [{"String": "x"}, "Empty"]}}, "without_builtin_functions": false}"#;
let old: OldContext = serde_json::from_str(json)?;
let variables: Variables = old.variables.into_iter().map(|(name, old)| (name, value(old))).collect();
assert_eq!(serde_json::to_string(&variables)?, r#"{"a":5,"b":["x",null]}"#);
# }
# Ok::<(), serde_json::Error>(())
```

## What was asked for in evalexpr

Requests from the issues and pull requests of evalexpr, with their own examples where they have one. Those that change
what an expression gives are settings of the `Compiler`, off by default, so `Compiler::evalexpr_11()` alone still
answers as evalexpr 11 does. [LANGUAGE.md](LANGUAGE.md#settings) has more examples of each setting.

| Asked for | Here |
|---|---|
| Regular expressions that are compiled once ([#184][184]) | always, for a pattern that is written in the expression |
| Values that are computed when they are read ([#104][104], [#162][162]) | a `Source` returns a `Value`, borrowed or not |
| `min(1e19, 2e19)` is `1e19` ([#207][207]) | `Compiler::new()`; not in `evalexpr_11()` |
| `1 / 4` is `0.25` ([#125][125], [#168][168]) | `float_division` |
| `0.1 + 0.2` is `0.3` ([#115][115]) | `decimal` |
| `true \|\| a` without a value for `a` ([#155][155]) | `short_circuit` |
| The members of a tuple, and tuples of one ([#99][99], [#154][154], [#57][57]) | `square_brackets` |
| `a.b` for a field of a field ([#117][117]) | `Variables::from_serialize`, feature `serde` |
| Text and numbers joined by `+` ([#42][42]) | `join_values` |
| A variable that is assigned another type ([#67][67], [#165][165]) | `untyped_variables` |
| Only some of the built-in functions ([#112][112]) | `builtins` |
| `1x` reported as a wrong number, not as an unknown name ([#134][134]) | `strict` |
| An expression written out with its structure visible ([#137][137]) | `Expr::syntax`, as [above](#looking-into-an-expression) |

Settings can be put together:

```rust
use quickexpr::{Compiler, Value};

let compiler = Compiler::evalexpr_11().float_division().decimal().short_circuit().join_values();
let eval = |text: &str| compiler.compile(text)?.eval(&[]).map(Value::into_owned);
assert_eq!(eval("1 / 4")?, Value::Float(0.25));
assert_eq!(eval("0.1 + 0.2")?, Value::Float(0.3));
assert_eq!(eval("true || a")?, Value::Boolean(true));
assert_eq!(quickexpr::eval("min(1e19, 2e19)")?, Value::Float(1e19));
assert_eq!(eval(r#""order " + 7"#)?.as_str()?, "order 7");
# Ok::<(), quickexpr::Error>(())
```

`decimal` calculates with an `f64` as with the decimal number that is written, which is exact for up to 15 digits.
There is no number type to choose.

Members of a tuple are counted from 0, and a list in square brackets has any length:

```rust
use quickexpr::{Compiler, Value};

let compiler = Compiler::evalexpr_11().square_brackets();
assert_eq!(compiler.compile("(1, 2, 3, 4)[3]")?.eval(&[])?, Value::Int(4));
assert_eq!(compiler.compile("rows = [[1, 2], [3, 4]]; rows[1][0]")?.eval(&[])?, Value::Int(3));
assert_eq!(compiler.compile("len([7])")?.eval(&[])?, Value::Int(1));
# Ok::<(), quickexpr::Error>(())
```

The rows of a table, each as the variables of an expression, with no map to fill and columns that are computed only
when the expression reads them:

```rust
use quickexpr::{Error, Expr, Source, Value};

struct Row<'a> {
    name: &'a str,
    cents: i64,
}

impl Source for Row<'_> {
    fn get(&self, name: &str) -> Result<Option<Value<'_>>, Error> {
        Ok(match name {
            "name" => Some(self.name.into()),
            "price" => Some((self.cents as f64 / 100.0).into()),
            _ => None,
        })
    }
}

let rule = Expr::new(r#"price > 10 && name != "test""#)?;
let table = [Row { name: "pen", cents: 250 }, Row { name: "bag", cents: 4900 }, Row { name: "test", cents: 9900 }];
let mut found = Vec::new();
for row in &table {
    if rule.eval_with(row)?.as_bool()? {
        found.push(row.name);
    }
}
assert_eq!(found, ["bag"]);
# Ok::<(), Error>(())
```

Data with fields inside each other, from anything that serde can write:

```rust
# #[cfg(feature = "serde")] {
use quickexpr::{Value, Variables};

let variables = Variables::from_serialize(&serde_json::json!({ "a": { "b": 4 }, "tags": ["x", "y"] }))?;
assert_eq!(quickexpr::eval_with("a.b + len(tags)", &variables)?, Value::Int(6));
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

A variable whose type changes, a choice of functions, and an error before any evaluation:

```rust
use quickexpr::Compiler;

let untyped = Compiler::evalexpr_11().untyped_variables();
assert_eq!(untyped.compile(r#"light = (); light = "on"; light"#)?.eval(&[])?.as_str()?, "on");

let few = Compiler::evalexpr_11().builtins(&["min", "max"]);
assert!(few.compile("max(1, 2)")?.eval(&[]).is_ok());
assert!(few.compile("len(\"abc\")")?.eval(&[]).is_err());

let strict = Compiler::evalexpr_11().strict();
assert_eq!(strict.compile("2 * 1x").unwrap_err().to_string(), "Not a number: \"1x\".");
# Ok::<(), quickexpr::Error>(())
```

[42]: https://github.com/ISibboI/evalexpr/issues/42
[57]: https://github.com/ISibboI/evalexpr/issues/57
[67]: https://github.com/ISibboI/evalexpr/issues/67
[99]: https://github.com/ISibboI/evalexpr/issues/99
[104]: https://github.com/ISibboI/evalexpr/pull/104
[112]: https://github.com/ISibboI/evalexpr/issues/112
[115]: https://github.com/ISibboI/evalexpr/issues/115
[117]: https://github.com/ISibboI/evalexpr/issues/117
[125]: https://github.com/ISibboI/evalexpr/issues/125
[134]: https://github.com/ISibboI/evalexpr/issues/134
[137]: https://github.com/ISibboI/evalexpr/pull/137
[154]: https://github.com/ISibboI/evalexpr/issues/154
[155]: https://github.com/ISibboI/evalexpr/issues/155
[162]: https://github.com/ISibboI/evalexpr/issues/162
[165]: https://github.com/ISibboI/evalexpr/pull/165
[168]: https://github.com/ISibboI/evalexpr/issues/168
[184]: https://github.com/ISibboI/evalexpr/issues/184
[207]: https://github.com/ISibboI/evalexpr/pull/207

## Other

| evalexpr 11 | quickexpr |
|---|---|
| feature `regex_support` | `regex` |
| feature `rand` | `rand` |
| feature `serde_support` | `serde` |
| `evalexpr '2 + 3'` on the command line | `cargo run --example calculator` in this repository |
