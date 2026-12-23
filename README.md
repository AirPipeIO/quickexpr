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
quickexpr = "0.1"
```

It is for expressions that arrive while a program runs: rules in a settings file, a customer's
pricing formula, a filter in a request. It is made by [Air Pipe](https://airpipe.io), the unified backend
for APIs, workflow automation and AI agents.

- **Compiled once.** Evaluating `age >= 18` takes 42 ns, and strings are borrowed, not copied. See
  [Speed](#speed).
- **Values stay values.** A slot holds one operand of one type, whatever text is in it.
- **Safe with expressions from strangers.** Size, stack and memory are bounded, and nothing in the
  language reaches files, the network, the clock or the environment.
- **A useful language.** Arithmetic, comparison, logic, strings, lists, variables and 49
  functions, and your own in Rust. See [LANGUAGE.md](LANGUAGE.md).
- **Says where a mistake is**, and can find most of them before anything is evaluated.
- **Familiar.** It is the language of evalexpr 11.3.1, with settings for
  [what its users have asked for](#improvements-on-evalexpr).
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

A function can also be an expression of its own, compiled once like any other:

```rust
use quickexpr::{Compiler, Function, Value};

let vat = Compiler::new().names(&["net"]).compile("net * 1.2")?;
let functions = [
    Function::new("vat", move |net| vat.eval(&[net.clone()]).map(Value::into_owned)),
    Function::new("rate", |currency| match currency.as_str()? {
        "EUR" => Ok(Value::Float(1.0)),
        "USD" => Ok(Value::Float(1.25)),
        _ => Err("no such currency".into()),
    }),
];
let total = Compiler::new().functions(&functions).names(&["price"]).compile(r#"vat(price) * rate("USD")"#)?;
assert_eq!(total.eval(&[Value::Int(10)])?, Value::Float(15.0));
# Ok::<(), quickexpr::Error>(())
```

### Say what is wrong, and where

```rust
use quickexpr::{Compiler, Value};

let compiler = Compiler::new().names(&["price", "qty"]).strict().locate_errors();

// A mistake that no values can make right is found when the expression is compiled.
let text = "price * qty * (1 - discont)";
let error = compiler.compile(text).unwrap_err();
assert_eq!(&text[error.position().unwrap()], "discont");

// What depends on the values is found when it is evaluated.
let text = "price > 100 || price / qty > 9";
let error = compiler.compile(text)?.eval(&[Value::Int(50), Value::Int(0)]).unwrap_err();
assert_eq!(&text[error.position().unwrap()], "price / qty");
assert_eq!(error.to_string(), "Error dividing 50 / 0 (at 15..26)");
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

```bash
cargo run --example rules
```

## Improvements on evalexpr

These are open in evalexpr's issue tracker in December 2026, and evalexpr 14.0.0 does not have them.

| | Issues | Here |
|---|---|---|
| Regular expressions compiled once, not at every evaluation | [#184](https://github.com/ISibboI/evalexpr/issues/184) | always |
| New values for each evaluation without filling a map, computed ones too | [#104](https://github.com/ISibboI/evalexpr/issues/104), [#162](https://github.com/ISibboI/evalexpr/issues/162) | always |
| A variable that has another type at the next evaluation | [#167](https://github.com/ISibboI/evalexpr/issues/167) | always |
| Functions looked up when the expression is compiled | [#77](https://github.com/ISibboI/evalexpr/issues/77) | always |
| `min(1e19, 2e19)` gives `1e19` and not `9223372036854775807` | [#207](https://github.com/ISibboI/evalexpr/issues/207) | always |
| `1 / 16` gives `0.0625` | [#125](https://github.com/ISibboI/evalexpr/issues/125), [#168](https://github.com/ISibboI/evalexpr/issues/168) | `float_division` |
| `true \|\| x` does not evaluate `x`, and `if` only the value it chooses | [#155](https://github.com/ISibboI/evalexpr/issues/155) | `short_circuit` |
| A member of a list: `list[0]` | [#99](https://github.com/ISibboI/evalexpr/issues/99), [#154](https://github.com/ISibboI/evalexpr/issues/154) | `square_brackets` |
| Lists of one value and of none: `[1]`, `[]` | [#56](https://github.com/ISibboI/evalexpr/issues/56), [#57](https://github.com/ISibboI/evalexpr/issues/57) | `square_brackets` |
| A variable that is assigned a value of another type | [#67](https://github.com/ISibboI/evalexpr/issues/67), [#165](https://github.com/ISibboI/evalexpr/issues/165) | `untyped_variables` |
| `1_000` is reported as a number that is wrong, not as an unknown name | [#134](https://github.com/ISibboI/evalexpr/issues/134) | `strict` |
| Errors that say where they are | [#36](https://github.com/ISibboI/evalexpr/issues/36) | `locate_errors` |

And beyond what was asked for:

- Evaluating is 4.2 times as fast and compiling 1.4 times. See [Speed](#speed).
- 100,000 nested brackets are an error. They overflow evalexpr's stack, which ends the process.
- Memory has a limit, so an expression that doubles a string 60 times is an error too.
- Text from a user can be a value without being escaped, also inside a string.
- The licence is Apache-2.0. evalexpr is AGPL-3.0 since version 12.

## Settings

Without them an expression gives what evalexpr 11.3.1 gives, apart from the few differences listed under
[Coming from evalexpr](#coming-from-evalexpr). Each setting is a method of `Compiler`, and
[LANGUAGE.md](LANGUAGE.md#settings) has examples.

| Setting | |
|---|---|
| `names` | the names an expression can read |
| `functions` | functions written in Rust |
| `read_only` | no assignments |
| `float_division` | dividing always gives a float |
| `short_circuit` | `&&`, `\|\|` and `if` evaluate only what they need |
| `square_brackets` | `list[0]`, and lists written `[1, 2]` |
| `untyped_variables` | a variable can change its type |
| `strict` | an expression that cannot work does not compile |
| `locate_errors` | errors say where in the text they are |
| `max_operators`, `max_code_len`, `max_built_bytes` | the [limits](#limits) |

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

Both are off by default. Without them, their functions do not exist.

| Feature | Adds | Depends on |
|---|---|---|
| `regex` | `str::regex_matches` and `str::regex_replace` | [regex](https://crates.io/crates/regex) |
| `rand` | `random` | [rand](https://crates.io/crates/rand) |

A pattern written in the expression is compiled once, with it. Memory stays bounded with either feature.
Time depends on more with `regex`: matching takes as long as the pattern times the text.

## Limits

An expression that goes over one of these gets an error, and the thread carries on.

| | Most | |
|---|---|---|
| `MAX_OPERATORS` | 1000 | brackets and operators in an expression |
| `MAX_CODE_LEN` | 4096 | characters outside strings and comments |
| `MAX_BUILT_BYTES` | 64 MiB | strings and lists that one evaluation builds; values that are only read do not count |
| with `regex` | 4096 bytes | a pattern, which may take 10 MiB compiled. Those compiled during an evaluation count in the row above. |

The first three are defaults, which a `Compiler` can raise or lower. The language has no loops, so the
size of an expression also bounds how many steps it takes. The stack is bounded whatever the limits are:
at most 256 lists can be inside each other.

## Speed

On one core of an AMD EPYC 9J14:

| | evalexpr 14.0.0 | quickexpr | Faster |
|---|---|---|---|
| Evaluate `age >= 18` | 101 ns | 42 ns | 2.4x |
| Evaluate `round(price * 1.1 * 100) / 100` | 282 ns | 68 ns | 4.1x |
| Evaluate `role == "admin" \|\| role == "editor" && owner` | 241 ns | 72 ns | 3.4x |
| Evaluate 150 operands with 4 variables | 11,670 ns | 1,499 ns | 7.8x |
| Match an email address with a regular expression | 14,641 ns | 79 ns | 184x |
| Compile `age >= 18` | 519 ns | 520 ns | 1.0x |
| Compile `round(price * 1.1 * 100) / 100` | 1,749 ns | 1,130 ns | 1.5x |

Over all the expressions measured, evaluating is 4.2 times as fast and compiling 1.4 times (geometric
means, without the regular expression). evalexpr also compiles once here, and is given its values in
the fastest way we found. Its regular expressions are compiled at every evaluation, and quickexpr's
once. [compare/](compare/README.md) has every number, the same tables for 11.3.1, and how it was
measured. To run it yourself:

```bash
cd compare/latest && cargo bench
```

## Coming from evalexpr

The language is that of [evalexpr](https://github.com/ISibboI/evalexpr) 11.3.1, with the same results
and the same error messages but for the differences below. The tests put a million generated expressions to
both.

| evalexpr 11 | quickexpr |
|---|---|
| `build_operator_tree(text)` | `Expr::new(text)` |
| `tree.eval()` | `expr.eval(&[])` |
| `tree.eval_boolean_with_context(&context)` | `expr.eval_bool(&values)` |
| `context.set_value("age".into(), 21.into())` | `Compiler::new().names(&["age"])` once, then `Value::Int(21)` in each evaluation |
| `eval_with_context` | `Compiler::new().read_only()` |
| `eval_with_context_mut` | the default, except that assignments are gone when the evaluation ends |
| `context.set_function("f".into(), Function::new(f))` | `Compiler::new().functions(&[Function::new("f", f)])` once |

`min` and `max` of floats too large for an integer give the right float, where evalexpr gives the largest
or the smallest integer. The other differences are errors where evalexpr does something else:

- a substring that cuts a character in half, where evalexpr panics;
- an expression over the limits on operators, length and lists inside each other, where evalexpr can
  overflow the stack;
- an evaluation or a pattern over the limits on memory, where evalexpr takes all there is;
- `min` and `max` of a list that is empty, where evalexpr gives an integer.

evalexpr's feature `regex_support` is `regex` here, and `rand` is `rand`.

## Tests

| Where | What |
|---|---|
| `tests/language.rs` | evalexpr's own tests, ported, and cases for what they leave open |
| `tests/settings.rs` | what each setting changes, and what it does not |
| `tests/settings_random.rs` | generated expressions, with an interpreter of its own to say what is right |
| `tests/slots.rs` | values in slots: types, hostile text, slots inside strings, threads |
| `tests/limits.rs` | the limits on size, on a 2 MiB stack |
| `tests/regex.rs`, `tests/rand.rs` | the two features, and what patterns and replacements may take |
| `tests/docs.rs` | every example in LANGUAGE.md |
| `compare/` | the same expressions put to evalexpr 11.3.1, pinned and generated |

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
