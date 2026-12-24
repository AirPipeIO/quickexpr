# quickexpr beside other crates

```bash
cargo test --release --features regex            # the same answers as evalexpr 11.3.1
python3 -I dependents/move.py /tmp/dependents    # the tests of four programs that use evalexpr, with quickexpr
cargo bench                                      # the speed of both, in about ten seconds
cargo bench --features regex                     # the speed of regular expressions
cd latest && cargo bench                         # the same benchmark with evalexpr 14.0.0
cd others && cargo build --release && ./table.sh target/release/quickexpr-others eval    # seven other crates
```

`./vm.sh build <folder>` puts all the programs into a folder that needs nothing installed, and `<folder>/vm.sh` prints
every table on this page in about five minutes.

## Other crates

Each compiles an expression once and is given new values for every evaluation, in the fastest way it offers and that we
found: [others/src/main.rs](others/src/main.rs) has them all. They are quickexpr 0.2.0, evalexpr 11.3.1, fasteval 0.2.4,
meval 0.2.0, exmex 0.22.0, rhai 1.27.0, cel 0.16.1 and zen-expression 2.1.8.

| | Expression |
|---|---|
| tiny | `x * 2 + 1` |
| four | `(a + b) * c - d / 2` |
| hypot | `math::sqrt(x^2 + y^2)`, or `^0.5` where there is no root |
| long | 150 operands with 4 variables |
| ints | `price * qty + 5` with integers, or floats where there are no others |
| cmp | `age >= 18` |
| rule | `age >= 18 && country == "AU"` |
| roles | `role == "admin" \|\| role == "editor" \|\| role == "owner"` |

### Evaluate, in nanoseconds

| | tiny | four | hypot | long | ints | cmp | rule | roles |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| quickexpr | 19 | 42 | 38 | 1,199 | 24 | 18 | 37 | 50 |
| quickexpr, by name | 78 | 182 | 117 | 1,508 | 108 | 73 | 108 | 97 |
| quickexpr, floats | 8.8 | 14 | 14 | 696 | 9.7 | - | - | - |
| quickexpr, columns | 0.8 | 2.0 | 4.3 | 44 | 0.9 | - | - | - |
| evalexpr | 221 | 519 | 389 | 14,174 | 263 | 158 | 319 | 373 |
| fasteval | 13 | 53 | 77 | 2,766 | 18 | - | - | - |
| fasteval, `unsafe-vars` | 8.2 | 20 | 67 | 1,144 | 9.0 | - | - | - |
| meval | 19 | 45 | 64 | 1,304 | 23 | - | - | - |
| exmex | 27 | 30 | 56 | 1,328 | 27 | - | - | - |
| rhai | 188 | 373 | 491 | - | 207 | 142 | 254 | 290 |
| cel | 137 | 400 | - | 9,637 | 192 | 173 | 303 | 219 |
| zen-expression | 175 | 297 | 7,884 | 7,238 | 161 | 63 | 118 | 147 |

### Compile, in nanoseconds

| | tiny | four | hypot | long | ints | cmp | rule | roles |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| quickexpr | 224 | 373 | 332 | 9,191 | 239 | 194 | 371 | 507 |
| quickexpr, by name | 256 | 494 | 396 | 9,303 | 296 | 221 | 452 | 562 |
| evalexpr | 599 | 1,306 | 1,191 | 48,281 | 758 | 440 | 977 | 1,470 |
| fasteval | 363 | 697 | 611 | 24,780 | 392 | - | - | - |
| meval | 253 | 639 | 583 | 18,983 | 268 | - | - | - |
| exmex | 469 | 741 | 657 | 12,412 | 490 | - | - | - |
| rhai | 1,000 | 1,780 | 1,689 | - | 1,107 | 790 | 1,506 | 2,265 |
| cel | 8,571 | 15,328 | - | 390,984 | 8,172 | 6,034 | 11,391 | 17,113 |
| zen-expression | 294 | 540 | 508 | 16,712 | 305 | 195 | 400 | 651 |

### Memory

Bytes a compiled expression keeps:

| | tiny | four | hypot | long | ints | cmp | rule | roles |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| quickexpr | 169 | 223 | 221 | 3,109 | 171 | 141 | 246 | 386 |
| quickexpr, by name | 193 | 295 | 261 | 3,181 | 211 | 165 | 286 | 410 |
| evalexpr | 729 | 1,404 | 1,412 | 33,806 | 736 | 507 | 964 | 1,428 |
| fasteval | 10,066 | 10,520 | 10,516 | 47,292 | 10,080 | - | - | - |
| meval | 225 | 388 | 350 | 12,134 | 232 | - | - | - |
| exmex | 2,018 | 2,639 | 2,025 | 85,297 | 2,031 | - | - | - |
| rhai | 840 | 1,520 | 1,520 | - | 928 | 632 | 1,000 | 1,296 |
| cel | 580 | 853 | - | 30,650 | 589 | 448 | 740 | 1,046 |
| zen-expression | 176 | 344 | 296 | 10,808 | 200 | 128 | 296 | 488 |

Allocations to compile:

| | tiny | four | hypot | long | ints | cmp | rule | roles |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| quickexpr | 3 | 3 | 3 | 7 | 3 | 3 | 6 | 8 |
| quickexpr, by name | 3 | 3 | 3 | 7 | 3 | 3 | 6 | 8 |
| evalexpr | 23 | 50 | 55 | 1,366 | 35 | 20 | 43 | 61 |
| fasteval | 16 | 32 | 25 | 711 | 18 | - | - | - |
| meval | 6 | 15 | 13 | 310 | 8 | - | - | - |
| exmex | 5 | 10 | 7 | 25 | 6 | - | - | - |
| rhai | 12 | 22 | 21 | - | 14 | 10 | 20 | 26 |
| cel | 369 | 652 | - | 13,774 | 351 | 271 | 496 | 740 |
| zen-expression | 7 | 12 | 10 | 168 | 8 | 5 | 9 | 14 |

Allocations to evaluate:

| | tiny | four | hypot | long | ints | cmp | rule | roles |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| quickexpr | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| quickexpr, by name | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| quickexpr, floats | 0 | 0 | 0 | 0 | 0 | - | - | - |
| quickexpr, columns | 6 | 9 | 8 | 8 | 6 | - | - | - |
| evalexpr | 4 | 10 | 9 | 154 | 5 | 3 | 9 | 14 |
| fasteval | 0 | 0 | 0 | 0 | 0 | - | - | - |
| fasteval, `unsafe-vars` | 0 | 0 | 0 | 0 | 0 | - | - | - |
| meval | 1 | 1 | 1 | 1 | 1 | - | - | - |
| exmex | 0 | 0 | 0 | 1 | 0 | - | - | - |
| rhai | 0 | 0 | 1 | - | 0 | 0 | 1 | 1 |
| cel | 5 | 13 | - | 158 | 7 | 9 | 13 | 5 |
| zen-expression | 1 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |

What drives these numbers:

- quickexpr's first row is `Expr::eval` with values of any type, the second `eval_with` with values looked up by name,
  the third `eval_floats`, and the fourth one row of a thousand with `eval_columns`, whose allocations are for all of them.
- fasteval's first row asks a closure for each name. The second reads the values through pointers, with its feature
  `unsafe-vars`.
- meval and exmex have numbers only, and are given a list of them.
- rhai keeps its scope and changes the values in it. cel makes a new scope for each evaluation. zen-expression is given a map
  that was made before, which is not in its time. It calculates with decimal numbers, which takes long for a root.
- rhai compiles no expression of 150 operands without other limits, and cel has neither powers nor roots.

## evalexpr

| Geometric means | evalexpr 14.0.0 | evalexpr 11.3.1 |
|---|---|---|
| Evaluating | 6.3x faster | 6.3x faster |
| Evaluating, without `contains` | 5.2x faster | 5.2x faster |
| Compiling | 3.0x faster | 3.0x faster |

14.0.0 was the latest version in December 2026. 11.3.1 is the last one under the MIT licence, and the one whose language
this crate has. "Faster" compares with the faster of the two evalexpr columns:

- `HashMapContext` is what evalexpr provides. Setting a value takes an owned name each time.
- The context by hand is ours, in `benches/speed.rs`. It keeps the values in a list and writes over them in place, which
  is the fastest way we found to use evalexpr.

### Against evalexpr 14.0.0

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 155 ns | 105 ns | 27 ns | 3.9x |
| `plan == "pro"` | 163 ns | 100 ns | 33 ns | 3.0x |
| `price * qty` | 208 ns | 108 ns | 28 ns | 3.9x |
| `round(price * 1.1 * 100) / 100` | 326 ns | 271 ns | 40 ns | 6.8x |
| `role == "admin" \|\| role == "editor" && owner` | 352 ns | 227 ns | 55 ns | 4.2x |
| `contains(("free", "pro", "team"), plan)` | 1,112 ns | 1,032 ns | 37 ns | 27.8x |
| `str::to_lowercase(email) == "ada@example.com"` | 269 ns | 206 ns | 42 ns | 5.0x |
| `total = price * qty; total > 100 && total < 500` | 609 ns | 453 ns | 52 ns | 8.8x |
| 150 operands, 4 variables, `+ - * /` | 14,245 ns | 11,419 ns | 1,216 ns | 9.4x |

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 513 ns | 217 ns | 2.4x |
| `plan == "pro"` | 531 ns | 305 ns | 1.7x |
| `price * qty` | 638 ns | 225 ns | 2.8x |
| `round(price * 1.1 * 100) / 100` | 1,639 ns | 404 ns | 4.1x |
| `role == "admin" \|\| role == "editor" && owner` | 1,555 ns | 503 ns | 3.1x |
| `contains(("free", "pro", "team"), plan)` | 1,903 ns | 638 ns | 3.0x |
| `str::to_lowercase(email) == "ada@example.com"` | 1,296 ns | 393 ns | 3.3x |
| `total = price * qty; total > 100 && total < 500` | 2,763 ns | 1,170 ns | 2.4x |
| 150 operands, 4 variables, `+ - * /` | 57,478 ns | 9,597 ns | 6.0x |
| evalexpr's benchmark: 300 small expressions | 257,964 ns | 99,998 ns | 2.6x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 283,388 ns | 108,628 ns | 2.6x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 268,528 ns | 59,891 ns | 4.5x |

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 14,787 ns | 14,553 ns | 73 ns | 199x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 58,254 ns | 57,829 ns | 221 ns | 262x |

### Against evalexpr 11.3.1

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 153 ns | 102 ns | 27 ns | 3.8x |
| `plan == "pro"` | 153 ns | 99 ns | 33 ns | 3.0x |
| `price * qty` | 204 ns | 105 ns | 28 ns | 3.8x |
| `round(price * 1.1 * 100) / 100` | 323 ns | 273 ns | 39 ns | 6.9x |
| `role == "admin" \|\| role == "editor" && owner` | 348 ns | 232 ns | 57 ns | 4.1x |
| `contains(("free", "pro", "team"), plan)` | 1,086 ns | 1,032 ns | 37 ns | 28.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 266 ns | 208 ns | 41 ns | 5.1x |
| `total = price * qty; total > 100 && total < 500` | 618 ns | 460 ns | 53 ns | 8.8x |
| 150 operands, 4 variables, `+ - * /` | 14,476 ns | 11,746 ns | 1,219 ns | 9.6x |

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 504 ns | 207 ns | 2.4x |
| `plan == "pro"` | 530 ns | 314 ns | 1.7x |
| `price * qty` | 630 ns | 216 ns | 2.9x |
| `round(price * 1.1 * 100) / 100` | 1,663 ns | 393 ns | 4.2x |
| `role == "admin" \|\| role == "editor" && owner` | 1,636 ns | 492 ns | 3.3x |
| `contains(("free", "pro", "team"), plan)` | 1,861 ns | 654 ns | 2.8x |
| `str::to_lowercase(email) == "ada@example.com"` | 1,282 ns | 397 ns | 3.2x |
| `total = price * qty; total > 100 && total < 500` | 2,733 ns | 1,162 ns | 2.4x |
| 150 operands, 4 variables, `+ - * /` | 56,655 ns | 9,644 ns | 5.9x |
| evalexpr's benchmark: 300 small expressions | 252,296 ns | 98,449 ns | 2.6x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 284,652 ns | 111,819 ns | 2.5x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 265,634 ns | 60,499 ns | 4.4x |

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 14,650 ns | 14,536 ns | 71 ns | 205x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 59,110 ns | 58,662 ns | 224 ns | 262x |

What drives these numbers:

- The list in `contains` is constant. quickexpr builds it once, when it compiles, and evalexpr builds it at each
  evaluation.
- evalexpr compiles a pattern at every evaluation, and quickexpr compiles one that is written in the expression once,
  with it. A pattern that comes from a value is compiled at every evaluation by both. Regular expressions are not in the
  means.
- An expression made only of constants is worked out once by quickexpr, when it compiles. evalexpr's own evaluation
  benchmarks are all of that kind, so they are left out: evaluating them in quickexpr would only return the kept answer.

The last three rows for compiling follow the shapes of evalexpr 11.3.1's own parsing benchmarks, with our generator. The
originals are 100,000 characters long. These stop at 3,900, because quickexpr refuses more than 4096 characters outside
strings unless it is told otherwise.

## How it was measured

One core of an AMD EPYC 9J14, built with stable Rust in release mode, as `vm.sh` does it. The machine did
other work at the same time. A time against evalexpr is the median of 150 samples of at least a millisecond, taken from
both crates in turn. In the tables of all the crates it is the least of ten medians, one from each of ten passes over the
whole table. All must give the same answers, to twelve digits, before anything is timed.

Each version of evalexpr was run three times, and the tables are the middle run. The mean for evaluating was
6.2x to 6.3x with 14.0.0 and 6.3x in each run with 11.3.1.

`others/table.sh <program> eval instructions` counts instructions with valgrind instead, which gives the same number at
every run on one machine, whatever else that is doing. `instructions/run.sh` does so for changes to this crate.

## The licence of evalexpr 12 and later

They are AGPL-3.0. Only the benchmark in `latest/` is built with one: this directory and the crate never depend on it. It
uses the version's public interface, and nothing is copied from it. If you build it, do not distribute the program.
