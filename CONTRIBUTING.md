# Contributing

```bash
cargo fmt
cargo clippy --all-targets --all-features
cargo test
cargo test --all-features
cd compare && cargo test --release --features regex
```

- **The language stays as it is.** Without settings an expression gives what evalexpr 11.3.1 gives, down
  to the text of an error. `compare/` checks that, and the README lists the exceptions. A change to a
  result is a new setting that is off by default, and needs an issue first.
- **A setting that is off costs nothing.** What it needs goes into the steps when an expression is
  compiled.
- **Nothing from evalexpr 12 or later.** Those versions are AGPL-3.0. Do not take code, tests or
  expressions from them, and please do not port from memory if you have worked on them.
- **No dependencies by default and no `unsafe`** in the crate. Something that needs a dependency is a
  feature.
- **Speed is part of the crate.** For a change to `src/`, run `cargo bench` in `compare/` before and
  after, on an idle machine, and put both tables in the pull request.
- **An example in LANGUAGE.md is a test.** `tests/docs.rs` evaluates each one, and fails when a function
  is missing from the page.

Contributions are under the same licence as the crate, Apache-2.0.
