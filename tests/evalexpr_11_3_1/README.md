# evalexpr's tests

`cases.rs` holds the language tests of evalexpr 11.3.1 (`tests/integration.rs`, MIT licence, see
`LICENSE`). They have 596 assertions:

| Assertions | What they check | Here |
|---|---|---|
| 448 | An expression's value or error | Ported: 334 cases and 5 results of the platform's maths library |
| 26 | Functions written in Rust and added to a context | Left out: there is no such thing here |
| 2 | Built-in functions switched off | Left out, likewise |
| 1 | A long expression, to within a rounding error | Ported |
| 119 | The Rust interface: conversions, iterators, contexts | Left out |

448 become 339 because upstream repeats many of them through each of its `eval_*` functions, which
differ only in where the variables come from. An assertion that relied on an earlier one's variables
reads them by name instead.

Where upstream only asked for some error, the case holds the text of the error.
`compare/tests/pinned.rs` checks every case against the published crate.
