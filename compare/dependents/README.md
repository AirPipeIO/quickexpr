# Programs that use evalexpr

`move.py` moves four published crates over to quickexpr and runs their own tests with evalexpr and then with quickexpr.
It downloads them from crates.io, so none of their code is here; `moved/` has the numbers of the lines that change and
what takes their place, which is written by [MIGRATING.md](../../MIGRATING.md) alone.

| Crate | What it is | What it does with expressions |
|---|---|---|
| agent-guard-core 0.2.10 | a policy engine | conditions in a config that serde reads, checked for names and functions, evaluated with values |
| clasp-bridge 4.5.0 | a bridge between message protocols | formulas that change a message's value, with constants |
| laze 0.1.39 | a build system | expressions inside text, whose errors go through its own error type |
| lodviz_core 0.3.0 | data for charts | formulas over the rows of a table |

```bash
python3 -I compare/dependents/move.py /tmp/dependents
```

clasp-bridge links to ALSA on Linux, so building it needs `libasound2-dev` and `pkg-config`. The others need Rust alone.

`expressions.txt` has the expressions in the tests, examples and documents of 17 published crates.
`compare/tests/dependents.rs` puts each to both crates and compares the values and the error messages:

```bash
cd compare && cargo test --release --features regex --test dependents
```
