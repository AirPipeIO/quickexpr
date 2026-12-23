# quickexpr and evalexpr

```bash
cargo test --release --features regex   # the same answers as evalexpr 11.3.1
cargo bench                             # the speed of both, in about ten seconds
cargo bench --features regex            # the speed of regular expressions
cd latest && cargo bench                # the same benchmark with evalexpr 14.0.0
```

| Geometric means | evalexpr 14.0.0 | evalexpr 11.3.1 |
|---|---|---|
| Evaluating | 4.2x faster | 4.3x faster |
| Evaluating, without `contains` | 3.4x faster | 3.4x faster |
| Compiling | 1.4x faster | 1.4x faster |

14.0.0 was the latest version in December 2026. 11.3.1 is the last one under the MIT licence, and the
one whose language this crate has. The tests give evalexpr a `min` and a `max` without its mistake with
floats too large for an integer, and `tests/pinned.rs` keeps what its own give.

## Against evalexpr 14.0.0

### Evaluate

The expression is compiled once by both, and every evaluation is given new values.

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 154 ns | 101 ns | 42 ns | 2.4x |
| `plan == "pro"` | 160 ns | 101 ns | 41 ns | 2.5x |
| `price * qty` | 209 ns | 106 ns | 42 ns | 2.5x |
| `round(price * 1.1 * 100) / 100` | 327 ns | 282 ns | 68 ns | 4.1x |
| `role == "admin" \|\| role == "editor" && owner` | 366 ns | 241 ns | 72 ns | 3.4x |
| `contains(("free", "pro", "team"), plan)` | 1,188 ns | 1,153 ns | 46 ns | 25.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 280 ns | 226 ns | 83 ns | 2.7x |
| `total = price * qty; total > 100 && total < 500` | 640 ns | 461 ns | 120 ns | 3.9x |
| 150 operands, 4 variables, `+ - * /` | 14,356 ns | 11,670 ns | 1,499 ns | 7.8x |

### Compile

From the text to what is kept and evaluated.

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 519 ns | 520 ns | 1.0x |
| `plan == "pro"` | 558 ns | 549 ns | 1.0x |
| `price * qty` | 673 ns | 488 ns | 1.4x |
| `round(price * 1.1 * 100) / 100` | 1,749 ns | 1,130 ns | 1.5x |
| `role == "admin" \|\| role == "editor" && owner` | 1,852 ns | 1,253 ns | 1.5x |
| `contains(("free", "pro", "team"), plan)` | 1,938 ns | 1,628 ns | 1.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 1,398 ns | 945 ns | 1.5x |
| `total = price * qty; total > 100 && total < 500` | 2,985 ns | 1,819 ns | 1.6x |
| 150 operands, 4 variables, `+ - * /` | 63,224 ns | 28,827 ns | 2.2x |
| evalexpr's benchmark: 300 small expressions | 273,916 ns | 215,706 ns | 1.3x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 292,201 ns | 239,579 ns | 1.2x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 280,516 ns | 156,863 ns | 1.8x |

### Regular expressions

With each crate's feature for them. They are not in the means above: evalexpr compiles the pattern at
every evaluation, and quickexpr compiles one that is written in the expression once, with it. A pattern
that comes from a value is compiled at every evaluation by both.

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 14,584 ns | 14,641 ns | 79 ns | 184x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 60,671 ns | 60,084 ns | 197 ns | 305x |

## Against evalexpr 11.3.1

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 155 ns | 104 ns | 39 ns | 2.6x |
| `plan == "pro"` | 157 ns | 101 ns | 40 ns | 2.5x |
| `price * qty` | 209 ns | 106 ns | 43 ns | 2.5x |
| `round(price * 1.1 * 100) / 100` | 329 ns | 283 ns | 69 ns | 4.1x |
| `role == "admin" \|\| role == "editor" && owner` | 360 ns | 244 ns | 72 ns | 3.4x |
| `contains(("free", "pro", "team"), plan)` | 1,125 ns | 1,068 ns | 45 ns | 23.6x |
| `str::to_lowercase(email) == "ada@example.com"` | 279 ns | 222 ns | 81 ns | 2.7x |
| `total = price * qty; total > 100 && total < 500` | 619 ns | 477 ns | 120 ns | 4.0x |
| 150 operands, 4 variables, `+ - * /` | 14,457 ns | 11,939 ns | 1,503 ns | 7.9x |

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 533 ns | 525 ns | 1.0x |
| `plan == "pro"` | 570 ns | 570 ns | 1.0x |
| `price * qty` | 699 ns | 486 ns | 1.4x |
| `round(price * 1.1 * 100) / 100` | 1,707 ns | 1,126 ns | 1.5x |
| `role == "admin" \|\| role == "editor" && owner` | 1,802 ns | 1,220 ns | 1.5x |
| `contains(("free", "pro", "team"), plan)` | 1,934 ns | 1,650 ns | 1.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 1,377 ns | 931 ns | 1.5x |
| `total = price * qty; total > 100 && total < 500` | 2,877 ns | 1,854 ns | 1.6x |
| 150 operands, 4 variables, `+ - * /` | 61,042 ns | 28,490 ns | 2.1x |
| evalexpr's benchmark: 300 small expressions | 262,699 ns | 220,389 ns | 1.2x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 275,008 ns | 151,471 ns | 1.8x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 274,299 ns | 156,848 ns | 1.7x |

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 14,815 ns | 14,718 ns | 79 ns | 186x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 60,811 ns | 60,411 ns | 207 ns | 292x |

## What drives the numbers

"Faster" compares with the faster of the two evalexpr columns:

- `HashMapContext` is what evalexpr provides. Setting a value takes an owned name each time.
- The context by hand is ours, in `benches/speed.rs`. It keeps the values in a list and writes over
  them in place, which is the fastest way we found to use evalexpr.

Some expressions gain more than others:

- The list in `contains` is constant. quickexpr builds it once, when it compiles, and evalexpr builds
  it at each evaluation.
- An expression made only of constants is worked out once by quickexpr, when it compiles. evalexpr's
  own evaluation benchmarks are all of that kind, so they are left out: evaluating them in quickexpr
  would only return the kept answer.
- Very short expressions take both about the same time to compile.
- Compiling 3,900 characters takes quickexpr 350 KB of memory for a moment. In some runs the C library
  gives that back to the system after each compile and fetches it again, and then the chain takes about
  240,000 ns and is 1.2x faster. Otherwise it takes about 155,000 ns and is 1.8x faster. It was 240,000 ns
  in three of the ten runs.

The last three rows of the compile tables follow the shapes of evalexpr 11.3.1's own parsing
benchmarks, with our generator. The originals are 100,000 characters long. These stop at 3,900,
because quickexpr refuses more than 4096 characters outside strings.

## How it was measured

One core of an AMD EPYC 9J14, on an otherwise idle virtual machine with Ubuntu 24.04, built with
Rust 1.100.1 in release mode. A time is the median of 150 samples of at least a millisecond, taken
from each crate in turn. Both must give the same answers before anything is timed.

Each version was run five times, in turn, and the tables are the middle run. The mean for evaluating
was 4.2x in all five runs with 14.0.0, and between 4.2x and 4.4x in the five with 11.3.1.

## The licence of evalexpr 12 and later

They are AGPL-3.0. Only the benchmark in `latest/` is built with one: this directory and the crate
never depend on it. It uses the version's public interface, and nothing is copied from it. If you
build it, do not distribute the program.
