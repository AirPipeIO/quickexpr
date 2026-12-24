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
| quickexpr | 53 | 73 | 60 | 1,258 | 46 | 36 | 69 | 94 |
| quickexpr, by name | 116 | 293 | 187 | 1,662 | 174 | 104 | 190 | 169 |
| quickexpr, floats | 16 | 23 | 24 | 427 | 17 | - | - | - |
| quickexpr, columns | 1.3 | 3.9 | 7.1 | 85 | 1.5 | - | - | - |
| evalexpr | 396 | 888 | 657 | 24,681 | 419 | 272 | 509 | 613 |
| fasteval | 25 | 92 | 139 | 5,812 | 40 | - | - | - |
| fasteval, `unsafe-vars` | 16 | 42 | 117 | 2,263 | 18 | - | - | - |
| meval | 33 | 72 | 111 | 3,128 | 41 | - | - | - |
| exmex | 33 | 44 | 99 | 1,964 | 33 | - | - | - |
| rhai | 281 | 614 | 783 | - | 334 | 216 | 427 | 467 |
| cel | 207 | 567 | - | 14,578 | 310 | 283 | 526 | 344 |
| zen-expression | 244 | 435 | 26,827 | 11,770 | 225 | 100 | 189 | 220 |

### Compile, in nanoseconds

| | tiny | four | hypot | long | ints | cmp | rule | roles |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| quickexpr | 486 | 854 | 710 | 22,911 | 525 | 413 | 793 | 1,113 |
| quickexpr, by name | 594 | 1,201 | 905 | 22,966 | 653 | 464 | 966 | 1,154 |
| evalexpr | 933 | 2,125 | 2,122 | 75,538 | 1,470 | 755 | 1,657 | 2,286 |
| fasteval | 637 | 1,087 | 971 | 46,390 | 737 | - | - | - |
| meval | 484 | 1,059 | 1,000 | 34,784 | 490 | - | - | - |
| exmex | 776 | 1,355 | 1,168 | 43,294 | 803 | - | - | - |
| rhai | 1,541 | 2,971 | 2,709 | - | 1,948 | 1,268 | 2,430 | 3,740 |
| cel | 17,711 | 33,772 | - | 741,236 | 16,576 | 11,749 | 24,647 | 39,247 |
| zen-expression | 731 | 1,344 | 1,173 | 33,603 | 701 | 442 | 984 | 1,589 |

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
| Evaluating | 6.6x faster | 6.6x faster |
| Evaluating, without `contains` | 5.7x faster | 5.7x faster |
| Compiling | 2.6x faster | 2.5x faster |

14.0.0 was the latest version in December 2026. 11.3.1 is the last one under the MIT licence, and the one whose language
this crate has. "Faster" compares with the faster of the two evalexpr columns:

- `HashMapContext` is what evalexpr provides. Setting a value takes an owned name each time.
- The context by hand is ours, in `benches/speed.rs`. It keeps the values in a list and writes over them in place, which
  is the fastest way we found to use evalexpr.

### Against evalexpr 14.0.0

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 287 ns | 192 ns | 48 ns | 4.0x |
| `plan == "pro"` | 345 ns | 230 ns | 76 ns | 3.0x |
| `price * qty` | 333 ns | 177 ns | 48 ns | 3.7x |
| `round(price * 1.1 * 100) / 100` | 520 ns | 453 ns | 65 ns | 7.0x |
| `role == "admin" \|\| role == "editor" && owner` | 593 ns | 399 ns | 93 ns | 4.3x |
| `contains(("free", "pro", "team"), plan)` | 1,598 ns | 1,524 ns | 66 ns | 23.2x |
| `str::to_lowercase(email) == "ada@example.com"` | 440 ns | 334 ns | 71 ns | 4.7x |
| `total = price * qty; total > 100 && total < 500` | 1,031 ns | 800 ns | 81 ns | 9.9x |
| 150 operands, 4 variables, `+ - * /` | 24,127 ns | 21,536 ns | 1,243 ns | 17.3x |

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 871 ns | 426 ns | 2.0x |
| `plan == "pro"` | 931 ns | 586 ns | 1.6x |
| `price * qty` | 1,093 ns | 486 ns | 2.2x |
| `round(price * 1.1 * 100) / 100` | 2,734 ns | 825 ns | 3.3x |
| `role == "admin" \|\| role == "editor" && owner` | 2,556 ns | 1,053 ns | 2.4x |
| `contains(("free", "pro", "team"), plan)` | 3,174 ns | 1,152 ns | 2.8x |
| `str::to_lowercase(email) == "ada@example.com"` | 2,289 ns | 747 ns | 3.1x |
| `total = price * qty; total > 100 && total < 500` | 4,723 ns | 2,199 ns | 2.1x |
| 150 operands, 4 variables, `+ - * /` | 109,347 ns | 26,837 ns | 4.1x |
| evalexpr's benchmark: 300 small expressions | 431,557 ns | 203,171 ns | 2.1x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 564,818 ns | 208,816 ns | 2.7x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 494,671 ns | 131,533 ns | 3.8x |

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 28,305 ns | 27,254 ns | 120 ns | 226x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 124,399 ns | 120,705 ns | 402 ns | 301x |

### Against evalexpr 11.3.1

| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `age >= 18` | 274 ns | 197 ns | 49 ns | 4.0x |
| `plan == "pro"` | 266 ns | 182 ns | 63 ns | 2.9x |
| `price * qty` | 373 ns | 201 ns | 54 ns | 3.7x |
| `round(price * 1.1 * 100) / 100` | 626 ns | 516 ns | 75 ns | 6.9x |
| `role == "admin" \|\| role == "editor" && owner` | 606 ns | 418 ns | 103 ns | 4.1x |
| `contains(("free", "pro", "team"), plan)` | 1,839 ns | 1,732 ns | 76 ns | 22.8x |
| `str::to_lowercase(email) == "ada@example.com"` | 533 ns | 460 ns | 94 ns | 4.9x |
| `total = price * qty; total > 100 && total < 500` | 1,006 ns | 809 ns | 81 ns | 10.0x |
| 150 operands, 4 variables, `+ - * /` | 24,255 ns | 22,043 ns | 1,237 ns | 17.8x |

| Compile | evalexpr | quickexpr | Faster |
|---|---|---|---|
| `age >= 18` | 1,000 ns | 517 ns | 1.9x |
| `plan == "pro"` | 1,009 ns | 694 ns | 1.5x |
| `price * qty` | 1,038 ns | 491 ns | 2.1x |
| `round(price * 1.1 * 100) / 100` | 2,997 ns | 933 ns | 3.2x |
| `role == "admin" \|\| role == "editor" && owner` | 2,790 ns | 1,085 ns | 2.6x |
| `contains(("free", "pro", "team"), plan)` | 3,126 ns | 1,121 ns | 2.8x |
| `str::to_lowercase(email) == "ada@example.com"` | 2,253 ns | 781 ns | 2.9x |
| `total = price * qty; total > 100 && total < 500` | 4,146 ns | 2,095 ns | 2.0x |
| 150 operands, 4 variables, `+ - * /` | 109,766 ns | 27,105 ns | 4.0x |
| evalexpr's benchmark: 300 small expressions | 439,262 ns | 198,915 ns | 2.2x |
| evalexpr's benchmark: a chain of them, 3,900 characters | 488,930 ns | 190,709 ns | 2.6x |
| evalexpr's benchmark: one deep expression, 3,900 characters | 413,344 ns | 128,795 ns | 3.2x |

| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |
|---|---|---|---|---|
| `str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")` | 26,976 ns | 25,736 ns | 111 ns | 231x |
| `str::regex_replace(text, "[0-9]{4,}", "****")` | 124,297 ns | 121,453 ns | 404 ns | 300x |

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

One core of an Intel Xeon E5-2699 v4, built with stable Rust in release mode, as `vm.sh` does it. The machine did
other work at the same time. A time against evalexpr is the median of 150 samples of at least a millisecond, taken from
both crates in turn. In the tables of all the crates it is the least of ten medians, one from each of ten passes over the
whole table. All must give the same answers, to twelve digits, before anything is timed.

Each version of evalexpr was run three times, and the tables are the middle run. The mean for evaluating was
6.6x to 6.7x with 14.0.0 and 6.6x in each run with 11.3.1.

`others/table.sh <program> eval instructions` counts instructions with valgrind instead, which gives the same number at
every run on one machine, whatever else that is doing. `instructions/run.sh` does so for changes to this crate.

## The licence of evalexpr 12 and later

They are AGPL-3.0. Only the benchmark in `latest/` is built with one: this directory and the crate never depend on it. It
uses the version's public interface, and nothing is copied from it. If you build it, do not distribute the program.
