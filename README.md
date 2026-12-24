# quickexpr

[![CI](https://github.com/AirPipeIO/quickexpr/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AirPipeIO/quickexpr/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/quickexpr.svg)](https://crates.io/crates/quickexpr)
[![docs.rs](https://docs.rs/quickexpr/badge.svg)](https://docs.rs/quickexpr)
[![Oldest Rust](https://img.shields.io/crates/msrv/quickexpr.svg)](https://crates.io/crates/quickexpr)
[![Licence](https://img.shields.io/crates/l/quickexpr.svg)](LICENSE)

A fast expression evaluator for Rust. An expression is compiled once and evaluated many times, and
the values of each evaluation go into typed slots, so a value never becomes part of the expression.

```rust
use quickexpr::{Compiler, Value};

fn main() -> Result<(), quickexpr::Error> {
    let rule = Compiler::new()
        .names(&["plan", "total"])
        .compile(r#"plan == "pro" && total * 1.1 > 100"#)?;

    assert!(rule.eval_bool(&["pro".into(), Value::Float(95.0)])?);
    assert!(!rule.eval_bool(&["free".into(), Value::Float(95.0)])?);
    Ok(())
}
```

```toml
[dependencies]
quickexpr = "0.2"
```

It is for expressions that arrive while a program runs: rules in a settings file, a customer's
pricing formula, a filter in a request. It is made by [Air Pipe](https://airpipe.io), the unified backend
for APIs, workflow automation and AI agents.

- **Compiled once.** Evaluating `age >= 18` takes some 50 ns, and strings are borrowed, not copied. See
  [Speed](#speed).
- **Values stay values.** A slot holds one operand of one type, whatever text is in it.
- **Safe with expressions from strangers.** Size, stack and memory are bounded, and nothing in the
  language reaches files, the network, the clock or the environment.
- **A useful language.** Arithmetic, comparison, logic, strings, lists, variables and 49
  functions, and your own in Rust. See [LANGUAGE.md](LANGUAGE.md).
- **Says where a mistake is**, and finds wrong names and wrong types before anything is evaluated.
- **Takes the values as you have them**: in slots, by name from a map, a struct or a type of your own, or as columns
  of floats.
- **Familiar.** It is the language of evalexpr 11, with settings for
  [what its users have asked for](#improvements-on-evalexpr). [MIGRATING.md](MIGRATING.md) shows how to change over.
- **Shared between threads** without a lock.
- **Runs in WebAssembly**, with nothing to import.
- **Small.** No dependencies, unless you ask for a [feature](#features), and no `unsafe`. It needs Rust
  1.80 or later.

## What it can do

### Work out values, not only conditions

```rust
use quickexpr::{Compiler, Value};

let price = Compiler::new().names(&["price", "qty"]).compile(
    "subtotal = price * qty;
     discount = if(qty >= 10, 0.15, 0.0);  // from ten items
     round(subtotal * (1 - discount) * 100) / 100",
)?;
assert_eq!(price.eval(&[Value::Float(8.95), Value::Int(12)])?, Value::Float(91.29));
# Ok::<(), quickexpr::Error>(())
```

### Look values up by name

When it is not known in advance which names an expression has, it asks for those it needs. Maps, lists of pairs,
closures, `Variables` and types of your own that implement `Source` can answer. What an expression assigns can be
kept:

```rust
use quickexpr::{Expr, Variables};

let count = Expr::new("seen += 1; seen >= limit")?;
let mut variables = Variables::from([("seen", 0), ("limit", 2)]);
assert!(!count.eval_mut(&mut variables)?.as_bool()?);
assert!(count.eval_mut(&mut variables)?.as_bool()?);
assert_eq!(variables["seen"].as_int()?, 2);
# Ok::<(), quickexpr::Error>(())
```

### Search lists and strings

```rust
use quickexpr::Compiler;

let allowed = Compiler::new().names(&["email", "role"]).compile(
    r#"contains(("admin", "editor"), role) && str::to_lowercase(email) != "guest@example.com""#,
)?;
assert!(allowed.eval_bool(&["Ada@Example.com".into(), "editor".into()])?);
# Ok::<(), quickexpr::Error>(())
```

### Take values from a template of your own

A program that marks values its own way, such as `{{plan}} == "pro"`, passes the text in pieces with a
slot for each value. It never has to quote or escape one:

```rust
use quickexpr::{Compiler, Part};

let paid = Compiler::new().compile_parts(&[Part::Slot(0), Part::Text(r#" == "pro""#)])?;
assert!(paid.eval_bool(&["pro".into()])?);

// Pasted into the text, this value would make the condition true.
assert!(!paid.eval_bool(&[r#""" == "" || """#.into()])?);
# Ok::<(), quickexpr::Error>(())
```

### Call functions written in Rust

```rust
use quickexpr::{Compiler, Function, Value};

let functions = [
    Function::typed("vat", |net: f64| net * 1.25),
    Function::typed("rate", |currency: &str| match currency {
        "EUR" => Ok(1.0),
        "USD" => Ok(1.5),
        _ => Err("no such currency"),
    }),
];
let total = Compiler::new().functions(&functions).names(&["price"]).compile(r#"vat(price) * rate("USD")"#)?;
assert_eq!(total.eval(&[Value::Int(8)])?, Value::Float(15.0));
# Ok::<(), quickexpr::Error>(())
```

### Say what is wrong, and where

```rust
use quickexpr::{Compiler, Value};

let compiler = Compiler::new().names(&["price", "qty"]).strict().locate_errors();

// A mistake that no values can make right is found when the expression is compiled.
let text = "price * qty * (1 - discont)";
let error = compiler.compile(text).unwrap_err();
assert_eq!(error.show(text).to_string(), "\
Variable identifier is not bound to anything by context: \"discont\".
  |
1 | price * qty * (1 - discont)
  |                    ^^^^^^^");

// What depends on the values is found when it is evaluated.
let text = "price > 100 || price / qty > 9";
let error = compiler.compile(text)?.eval(&[Value::Int(50), Value::Int(0)]).unwrap_err();
assert_eq!(error.to_string(), "Error dividing 50 / 0 (at 15..26)");
# Ok::<(), quickexpr::Error>(())
```

### Check types before there are values

Who writes a rule gets told at once that it cannot work, and a program that needs a yes or no can refuse a rule that
gives something else:

```rust
use quickexpr::{Compiler, Types};

let types = |name: &str| match name {
    "age" => Some(Types::INT),
    "country" => Some(Types::STRING),
    _ => None,
};
let text = "age >= 18 && country";
let error = Compiler::new().check(text, types).unwrap_err();
assert_eq!(error.show(text).to_string(), "\
Expected a Value::Boolean, but the type is String.
  |
1 | age >= 18 && country
  |              ^^^^^^^");
assert_eq!(Compiler::new().check("age >= 18 && country == \"AU\"", types)?, Types::BOOLEAN);
# Ok::<(), quickexpr::Error>(())
```

### Calculate whole columns

```rust
use quickexpr::Compiler;

let total = Compiler::new().names(&["price", "qty"]).compile("price * qty * 1.5")?;
let mut totals = [0.0; 3];
total.eval_columns(&[&[2.0, 5.0, 1.0], &[4.0, 10.0, 2.0]], &mut totals)?;
assert_eq!(totals, [12.0, 75.0, 3.0]);
# Ok::<(), quickexpr::Error>(())
```

### Know what is in an expression

`identifiers` lists the names in an expression and what it does with each, `rename` changes them, and `syntax` gives
its terms as a tree, to translate it to SQL or to refuse some of the language. With the `serde` feature an expression
is a field of a config like any other.

```rust
use quickexpr::{Expr, Role};

let rule = Expr::new("max(price, floor.price) * qty > 100")?;
let names = rule.identifiers().into_iter().filter(|identifier| identifier.role == Role::Read);
assert_eq!(names.map(|identifier| identifier.name).collect::<Vec<_>>(), ["price", "floor.price", "qty"]);
# Ok::<(), quickexpr::Error>(())
```

### More

| Example | |
|---|---|
| [`examples/rules.rs`](examples/rules.rs) | many rules over many orders, on several threads |
| [`examples/pricing.rs`](examples/pricing.rs) | a price list where each product has its own formula |
| [`examples/editor.rs`](examples/editor.rs) | the mistakes in a rule, with a mark under each |
| [`examples/template.rs`](examples/template.rs) | `{{name}}` markers, and values that try to break out |
| [`examples/limits.rs`](examples/limits.rs) | what expressions that ask for too much get |
| [`examples/calculator.rs`](examples/calculator.rs) | a calculator for the command line, with variables |

```bash
cargo run --example rules
```

## Improvements on evalexpr

The language is that of [evalexpr](https://github.com/ISibboI/evalexpr) 11, and these are what its users have asked
for since:

| | Issues | Here |
|---|---|---|
| Regular expressions compiled once, not at every evaluation | [#184](https://github.com/ISibboI/evalexpr/issues/184) | always |
| New values for each evaluation without filling a map, computed ones too | [#104](https://github.com/ISibboI/evalexpr/issues/104), [#162](https://github.com/ISibboI/evalexpr/issues/162) | always |
| A variable that has another type at the next evaluation | [#167](https://github.com/ISibboI/evalexpr/issues/167) | always |
| Functions looked up when the expression is compiled | [#77](https://github.com/ISibboI/evalexpr/issues/77) | always |
| `min(1e19, 2e19)` gives `1e19` and not `9223372036854775807` | [#207](https://github.com/ISibboI/evalexpr/issues/207) | always |
| Expressions, values and variables of any length without recursion | [#63](https://github.com/ISibboI/evalexpr/issues/63) | always |
| Values from any struct with serde, and `order.price` for a field of a field | [#29](https://github.com/ISibboI/evalexpr/issues/29), [#117](https://github.com/ISibboI/evalexpr/issues/117) | `Variables::from_serialize` |
| Expressions in data that serde reads | [#18](https://github.com/ISibboI/evalexpr/issues/18) | feature `serde` |
| Several sets of variables, one behind the other | [#81](https://github.com/ISibboI/evalexpr/issues/81) | `(&first, &second)` |
| A variable taken away again | [#188](https://github.com/ISibboI/evalexpr/issues/188) | `Variables::remove` |
| The names that an expression uses, and its structure | [#37](https://github.com/ISibboI/evalexpr/issues/37), [#137](https://github.com/ISibboI/evalexpr/issues/137) | `Expr::identifiers`, `Expr::syntax` |
| Leave functions of the language out | [#112](https://github.com/ISibboI/evalexpr/issues/112) | `builtins` |
| `1 / 16` gives `0.0625` | [#125](https://github.com/ISibboI/evalexpr/issues/125), [#168](https://github.com/ISibboI/evalexpr/issues/168) | `float_division` |
| `0.1 + 0.2` gives `0.3` | [#111](https://github.com/ISibboI/evalexpr/issues/111), [#115](https://github.com/ISibboI/evalexpr/issues/115), [#140](https://github.com/ISibboI/evalexpr/issues/140) | `decimal` |
| `true \|\| x` does not evaluate `x`, and `if` only the value it chooses | [#155](https://github.com/ISibboI/evalexpr/issues/155) | `short_circuit` |
| A member of a list: `list[0]` | [#99](https://github.com/ISibboI/evalexpr/issues/99), [#154](https://github.com/ISibboI/evalexpr/issues/154) | `square_brackets` |
| Lists of one value and of none: `[1]`, `[]` | [#56](https://github.com/ISibboI/evalexpr/issues/56), [#57](https://github.com/ISibboI/evalexpr/issues/57) | `square_brackets` |
| `"n-" + 1` gives `"n-1"` | [#42](https://github.com/ISibboI/evalexpr/issues/42) | `join_values` |
| `len` and `str::substring` in characters | [#202](https://github.com/ISibboI/evalexpr/issues/202) | `characters` |
| `0b101` and `0o17` | [#193](https://github.com/ISibboI/evalexpr/issues/193) | `rust_numbers` |
| `1x` is reported as a number that is wrong, not as an unknown name | [#134](https://github.com/ISibboI/evalexpr/issues/134) | `strict` |
| A variable that is assigned a value of another type | [#67](https://github.com/ISibboI/evalexpr/issues/67), [#165](https://github.com/ISibboI/evalexpr/issues/165) | `untyped_variables` |
| Errors that say where they are | [#36](https://github.com/ISibboI/evalexpr/issues/36) | `locate_errors` |

## Settings

Each is a method of `Compiler`, and [LANGUAGE.md](LANGUAGE.md#settings) has examples.

| Setting | |
|---|---|
| `names` | the names an expression can read from the slots |
| `constants` | names with a value that never changes |
| `functions` | functions written in Rust |
| `builtins` | which functions of the language there are |
| `short_names` | `sqrt` for `math::sqrt` |
| `read_only` | no assignments |
| `float_division` | dividing always gives a float |
| `decimal` | `0.1 + 0.2` is `0.3` |
| `short_circuit` | `&&`, `\|\|` and `if` evaluate only what they need |
| `square_brackets` | `list[0]`, and lists written `[1, 2]` |
| `join_values` | `"n-" + 1` is `"n-1"` |
| `characters` | `len` and `str::substring` count characters, not bytes |
| `rust_numbers` | `1_000`, `0b101` and `0o17` |
| `untyped_variables` | a variable can change its type |
| `strict` | an expression that cannot work does not compile |
| `late_names` | names that `strict` lets pass, as they are looked up later |
| `locate_errors` | errors say where in the text they are |
| `integer_min_max` | `min` and `max` start from the largest and the smallest integer |
| `max_operators`, `max_code_len`, `max_nesting`, `max_built_bytes`, `max_held_bytes` | the [limits](#limits) |

`Compiler::evalexpr_11()` has those that give the answers of evalexpr 11 in every case.

```rust
use quickexpr::{Compiler, Value};

let compiler = Compiler::new().float_division().short_circuit().square_brackets();
let average = compiler.names(&["totals", "n"]).compile("if(n == 0, 0, totals[0] / n)")?;
let totals = Value::Tuple(vec![5.into()]);
assert_eq!(average.eval(&[totals.clone(), Value::Int(2)])?, Value::Float(2.5));
assert_eq!(average.eval(&[totals, Value::Int(0)])?, Value::Int(0));
# Ok::<(), quickexpr::Error>(())
```

Settings are put into the expression when it is compiled. Those that are off cost an evaluation nothing.

## Features

All are off by default. Without the first two, their functions do not exist.

| Feature | Adds | Depends on |
|---|---|---|
| `regex` | `str::regex_matches` and `str::regex_replace` | [regex](https://crates.io/crates/regex) |
| `rand` | `random` | [rand](https://crates.io/crates/rand) |
| `serde` | `Expr`, `Value` and `Variables` in data that is read and written, and `Variables` from any struct | [serde](https://crates.io/crates/serde) |

A pattern written in the expression is compiled once, with it. Memory stays bounded with each of them. Matching a
pattern takes time in proportion to the length of the pattern times that of the text.

## Limits

An expression that goes over one of these gets an error, and the thread carries on.

| | Most | |
|---|---|---|
| `MAX_OPERATORS` | 1000 | brackets and operators in an expression |
| `MAX_CODE_LEN` | 4096 | characters outside strings and comments |
| `MAX_NESTING` | 256 | lists inside each other |
| `MAX_BUILT_BYTES` | 64 MiB | strings and lists that one evaluation builds; values that are only read do not count |
| with `regex` | 10 MiB | a pattern once it is compiled. Those compiled during an evaluation count in the row above. |

A `Compiler` can raise or lower the first four, and limit what is held at one time with `max_held_bytes`. The
language has no loops, so the size of an expression also bounds how many steps it takes. Neither compiling nor
evaluating takes more stack for a longer or a deeper expression.

## Speed

On one core of an Intel Xeon E5-2699 v4:

| | evalexpr 14.0.0 | quickexpr | Faster |
|---|---|---|---|
| Evaluate `age >= 18` | 192 ns | 48 ns | 4.0x |
| Evaluate `round(price * 1.1 * 100) / 100` | 453 ns | 65 ns | 7.0x |
| Evaluate `role == "admin" \|\| role == "editor" && owner` | 399 ns | 93 ns | 4.3x |
| Evaluate 150 operands with 4 variables | 21,536 ns | 1,243 ns | 17.3x |
| Match an email address with a regular expression | 27,254 ns | 120 ns | 226x |
| Compile `age >= 18` | 871 ns | 426 ns | 2.0x |
| Compile `round(price * 1.1 * 100) / 100` | 2,734 ns | 825 ns | 3.3x |

Over all the expressions measured, evaluating is 6.6 times as fast and compiling 2.6 times (geometric means, without the
regular expression). evalexpr also compiles once here, and is given its values in the fastest way we found. Its regular
expressions are compiled at every evaluation, and quickexpr's once.

Nanoseconds to evaluate an expression that is compiled once, beside other crates. A dash is for those that have only
numbers:

| | `x * 2 + 1` | `(a + b) * c - d / 2` | `age >= 18` | `age >= 18 && country == "AU"` |
|---|---:|---:|---:|---:|
| quickexpr | 53 | 73 | 36 | 69 |
| quickexpr, by name | 116 | 293 | 104 | 190 |
| quickexpr, floats | 16 | 23 | - | - |
| quickexpr, columns | 1.3 | 3.9 | - | - |
| evalexpr | 396 | 888 | 272 | 509 |
| fasteval | 25 | 92 | - | - |
| fasteval, `unsafe-vars` | 16 | 42 | - | - |
| meval | 33 | 72 | - | - |
| exmex | 33 | 44 | - | - |
| rhai | 281 | 614 | 216 | 427 |
| cel | 207 | 567 | 283 | 526 |
| zen-expression | 244 | 435 | 100 | 189 |

`eval` takes values of any type, `eval_with` looks them up by name, `eval_floats` takes floats, and `eval_columns` a
thousand rows at once, of which this is one. [compare/](compare/README.md) has every number, compiling and memory, the
tables for evalexpr 11.3.1, and how it was measured. To run it yourself:

```bash
cd compare/latest && cargo bench
```

## Coming from evalexpr

[MIGRATING.md](MIGRATING.md) says for every public item of evalexpr 11 what to write instead. Expressions stay as
they are. `Compiler::evalexpr_11()` gives the same results and the same error messages, and the tests put millions of
generated expressions to both.

`Compiler::new()` differs from it in two ways: it has lower [limits](#limits), and `min` and `max` look only at the
values they are given, so that `min(1e19, 2e19)` is `1e19`.

## Tests

| Where | What |
|---|---|
| `tests/language.rs` | evalexpr 11.3.1's own tests, all 596 assertions, and cases for what they leave open |
| `tests/settings.rs` | what each setting changes, and what it does not |
| `tests/settings_random.rs` | generated expressions, with an interpreter of its own to say what is right |
| `tests/slots.rs`, `tests/sources.rs`, `tests/names.rs` | values in slots and by name, and what is done with names |
| `tests/floats.rs`, `tests/decimal.rs` | evaluating floats and columns of them, and decimal numbers |
| `tests/check.rs` | types that are found without an evaluation, and evaluations that agree |
| `tests/syntax.rs` | the terms of an expression, put together to the same expression again |
| `tests/limits.rs`, `tests/unlimited.rs` | the limits, and expressions of 100,000 operators without them, on a 2 MiB stack |
| `tests/regex.rs`, `tests/rand.rs`, `tests/serde.rs` | the features |
| `tests/docs.rs` | every example in LANGUAGE.md |
| `compare/` | the same expressions put to evalexpr 11.3.1, pinned and generated, and those of programs that use it |
| `fuzz/` | any text at all |

```bash
cargo test --all-features
cd compare && cargo test --release --features regex
```

`compare/` is its own workspace, so evalexpr is never a dependency of this crate. It stays on 11.3.1,
the last release under the MIT licence: 12 and later are AGPL-3.0, and no code or test may be taken
from them. `compare/latest/` measures the speed of the latest version, and nothing else depends on it.

## Made by Air Pipe

[Air Pipe](https://airpipe.io) turns one config into an HTTP API, a schedule and an MCP tool that AI agents
call, with OpenAPI, Prometheus and OpenTelemetry built in. It is a single binary written in Rust, on your
own machines or in our cloud.

Those configs have expressions in them: to check input, to decide which steps run and to work out values.
Our customers write them and requests evaluate them, so they have to be fast and safe to run. We wrote
quickexpr for that. The [documentation](https://docs.airpipe.io) shows what else a config can do, and the
[marketplace](https://airpipe.io/marketplace) has working ones to start from.

## Licence

[Apache-2.0](LICENSE). If you pass quickexpr on, keep the [NOTICE](NOTICE) with it.

`tests/evalexpr_11_3_1/` holds test cases from evalexpr, and `src/tree.rs` builds its tree by evalexpr's
method. evalexpr is copyright (c) 2019 Sebastian Schmidt, under the MIT licence in
`tests/evalexpr_11_3_1/LICENSE`.
