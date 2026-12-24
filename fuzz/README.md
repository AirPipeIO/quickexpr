# Fuzzing

One target for each way into the crate. Each needs the nightly toolchain and
[cargo-fuzz](https://crates.io/crates/cargo-fuzz):

```bash
cargo +nightly fuzz run compile -- -dict=fuzz/words.dict
```

| Target | What must be so |
|---|---|
| `compile` | any text, with any settings and values, gives a value or an error |
| `parts` | the same with slots between the texts and inside strings |
| `by_name` | values by name give what they give in slots, and every kind of store keeps the same |
| `names` | names and terms are where they are said to be, and are the expression when put together |
| `floats` | floats and columns of floats give what they give as values |
| `types` | results and mistakes are of the types that `Compiler::check` says |
| `json` | what is written with serde reads as the same |
| `patterns` | regular expressions from values, and the same ones written in the expression |
| `evalexpr` | the results, the messages and the variables of evalexpr 11.3.1 |

`words.dict` has the language's words and operators. What a run finds becomes a test of the crate.
