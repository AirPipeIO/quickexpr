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
| `age >= 18` | 150 ns | 101 ns | 41 ns | 2.5x |
| `plan == "pro"` | 162 ns | 100 ns | 40 ns | 2.5x |
| `price * qty` | 208 ns | 109 ns | 42 ns | 2.6x |
| `round(price * 1.1 * 100) / 100` | 326 ns | 275 ns | 68 ns | 4.0x |
| `role == "admin" \|\| role == "editor" && owner` | 363 ns | 240 ns | 71 ns | 3.4x |
| `contains(("free", "pro", "team"), plan)` | 1,116 ns | 1,062 ns | 46 ns | 23.1x |
| `str::to_lowercase(email) == "ada@example.com"` | 271 ns | 216 ns | 82 ns | 2.7x |
| `total = price * qty; total > 100 && total < 500` | 617 ns | 467 ns | 118 ns | 3.9x |
| 150 operands, 4 variables, `+ - * /` | 14,384 ns | 11,733 ns | 1,502 ns | 7.8x |

### Compile

From the text to what is kept and evaluated.

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 521 ns | 508 ns | 1.0x |
| `plan == "pro"` | 545 ns | 542 ns | 1.0x |
| `price * qty` | 675 ns | 472 ns | 1.4x |
| `round(price * 1.1 * 100) / 100` | 1,696 ns | 1,100 ns | 1.5x |
| `role == "admin" \|\| role == "editor" && owner` | 1,781 ns | 1,183 ns | 1.5x |
| `contains(("free", "pro", "team"), plan)` | 1,906 ns | 1,603 ns | 1.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 1,350 ns | 907 ns | 1.5x |
| `total = price * qty; total > 100 && total < 500` | 2,896 ns | 1,762 ns | 1.6x |
| 150 operands, 4 variables, `+ - * /` | 59,618 ns | 28,057 ns | 2.1x |
| evalexpr's benchmark: 300 small expressions | 254,549 ns | 214,561 ns | 1.2x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 279,587 ns | 150,228 ns | 1.9x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 277,774 ns | 157,321 ns | 1.8x |

### Regular expressions

With each crate's feature for them. They are not in the means above: evalexpr compiles the pattern at
every evaluation, and quickexpr compiles one that is written in the expression once, with it. A pattern
that comes from a value is compiled at every evaluation by both.

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 14,915 ns | 14,779 ns | 79 ns | 187x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 59,216 ns | 58,762 ns | 195 ns | 300x |

## Against evalexpr 11.3.1

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 154 ns | 106 ns | 40 ns | 2.7x |
| `plan == "pro"` | 156 ns | 103 ns | 40 ns | 2.6x |
| `price * qty` | 209 ns | 107 ns | 43 ns | 2.5x |
| `round(price * 1.1 * 100) / 100` | 328 ns | 279 ns | 68 ns | 4.1x |
| `role == "admin" \|\| role == "editor" && owner` | 362 ns | 244 ns | 72 ns | 3.4x |
| `contains(("free", "pro", "team"), plan)` | 1,122 ns | 1,065 ns | 45 ns | 23.7x |
| `str::to_lowercase(email) == "ada@example.com"` | 272 ns | 223 ns | 81 ns | 2.7x |
| `total = price * qty; total > 100 && total < 500` | 622 ns | 466 ns | 119 ns | 3.9x |
| 150 operands, 4 variables, `+ - * /` | 14,438 ns | 11,925 ns | 1,510 ns | 7.9x |

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 534 ns | 521 ns | 1.0x |
| `plan == "pro"` | 583 ns | 561 ns | 1.0x |
| `price * qty` | 707 ns | 488 ns | 1.4x |
| `round(price * 1.1 * 100) / 100` | 1,737 ns | 1,147 ns | 1.5x |
| `role == "admin" \|\| role == "editor" && owner` | 1,794 ns | 1,202 ns | 1.5x |
| `contains(("free", "pro", "team"), plan)` | 1,956 ns | 1,627 ns | 1.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 1,374 ns | 931 ns | 1.5x |
| `total = price * qty; total > 100 && total < 500` | 2,920 ns | 1,805 ns | 1.6x |
| 150 operands, 4 variables, `+ - * /` | 61,246 ns | 28,268 ns | 2.2x |
| evalexpr's benchmark: 300 small expressions | 254,522 ns | 225,632 ns | 1.1x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 301,686 ns | 156,956 ns | 1.9x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 278,681 ns | 158,509 ns | 1.8x |

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 14,894 ns | 14,746 ns | 78 ns | 188x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 59,585 ns | 59,042 ns | 205 ns | 288x |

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

The last three rows of the compile tables follow the shapes of evalexpr 11.3.1's own parsing
benchmarks, with our generator. The originals are 100,000 characters long. These stop at 3,900,
because quickexpr refuses more than 4096 characters outside strings.

## How it was measured

One core of an AMD EPYC 9J14, on an otherwise idle virtual machine with Ubuntu 24.04, built with
Rust 1.100.1 in release mode. A time is the median of 150 samples of at least a millisecond, taken
from each crate in turn. Both must give the same answers before anything is timed.

Each version was run five times, in turn, and the tables are the middle run. The mean for evaluating
was between 4.2x and 4.3x in the five runs with 14.0.0, and between 4.2x and 4.3x in the five with 11.3.1.

## The licence of evalexpr 12 and later

They are AGPL-3.0. Only the benchmark in `latest/` is built with one: this directory and the crate
never depend on it. It uses the version's public interface, and nothing is copied from it. If you
build it, do not distribute the program.
