# evalexpr's tests

evalexpr 11.3.1's own tests (`tests/integration.rs`, MIT licence, see `LICENSE`), all 596 assertions:

| Assertions | What they check | Here |
|---|---|---|
| 448 | An expression's value or error | `cases.rs`: 334 cases and 5 results of the platform's maths library |
| 1 | A long expression, to within a rounding error | `cases.rs` |
| 147 | The Rust interface: functions, contexts, iterators, conversions | `interface.rs`, with what this crate has for each |

448 become 339 because upstream repeats many of them through each of its `eval_*` functions, which
differ only in where the variables come from. An assertion that relied on an earlier one's variables
reads them by name instead. The tests of its features `regex_support`, `rand` and `serde` are in
`tests/regex.rs`, `tests/rand.rs` and `tests/serde.rs`.

Where upstream only asked for some error, the case holds the text of the error.
`compare/tests/pinned.rs` checks every case against the published crate.
