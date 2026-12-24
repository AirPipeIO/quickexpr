# Contributing

```bash
cargo fmt
cargo clippy --all-targets --all-features
cargo test
cargo test --all-features
cd compare && cargo test --release --features regex
```

- **The language stays as it is.** With `Compiler::evalexpr_11()` an expression gives what evalexpr 11.3.1 gives,
  down to the text of an error. `compare/` checks that. A change to a result is a new setting that is off by default,
  and needs an issue first.
- **A setting that is off costs nothing.** What it needs goes into the steps when an expression is
  compiled.
- **Nothing from evalexpr 12 or later.** Those versions are AGPL-3.0. Do not take code, tests or
  expressions from them, and please do not port from memory if you have worked on them.
- **No dependencies by default and no `unsafe`** in the crate. Something that needs a dependency is a
  feature.
- **Speed is part of the crate.** For a change to `src/`, run `cargo bench` in `compare/` before and
  after, on an idle machine, and put both tables in the pull request.
- **The API is this crate's own.** What evalexpr's can do has to be possible, and MIGRATING.md shows how, but nothing
  here copies its shape.
- **An example in LANGUAGE.md is a test.** `tests/docs.rs` evaluates each one, and fails when a function
  is missing from the page.

## Releasing

1. Set the version in `Cargo.toml`, and give it a heading with the date in `CHANGELOG.md`. A change that
   breaks programs using the crate takes the next `0.x`, anything else the next `0.x.y`. CI checks that.
2. Merge it, and push a tag for it: `git tag v0.1.1 && git push origin v0.1.1`.

The Release workflow runs every test again, publishes to crates.io and makes the GitHub release.

## Licence

Contributions are under the same licence as the crate, Apache-2.0.
