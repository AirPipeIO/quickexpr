//! The regular expression functions against evalexpr 11.3.1's: generated texts, patterns and
//! replacements, as constants of the expression and as values.

#![cfg(feature = "regex")]

use evalexpr::{ContextWithMutableVariables, HashMapContext};
use quickexpr::Compiler;
use quickexpr_compare::Rng;

const TEXT: &[&str] = &["a", "b", "ab", "1", "42", " ", "-", "$", "$1", "é", "日本", "A", "_", "\n", "\"", "\\", "}"];
const PATTERN: &[&str] = &[
    "a",
    "b",
    "é",
    "本",
    "1",
    " ",
    r"\d",
    r"\w",
    r"\W",
    r"\s",
    r"\b",
    ".",
    "[ab]",
    "[^a]",
    "[é-本]",
    "(a)",
    "(b*)",
    "(?P<n>[a-z]+)",
    "(?:ab)",
    "(?i)",
    "(?s)",
    "|",
    "*",
    "+",
    "?",
    "*?",
    "{2}",
    "{0,1}",
    "^",
    "$",
    "(",
    ")",
    "[",
    r"\$",
    r"\\",
    r"\p{Han}",
    "(?P<n>",
    "x{1000}",
];
const WITH: &[&str] = &[
    "x",
    "é",
    "$",
    "$$",
    "$0",
    "$1",
    "$2",
    "$n",
    "$nx",
    "${n}",
    "${1}",
    "${1",
    "${",
    "}",
    "{",
    "${}",
    "$é",
    " ",
    "_",
    "$99999999999999999999",
];

fn some(rng: &mut Rng, from: &[&str], most: usize) -> String {
    (0..rng.below(most + 1)).map(|_| *rng.pick(from)).collect()
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[test]
fn generated() {
    let n: u64 = std::env::var("CASES").map_or(60_000, |n| n.parse().unwrap());
    let counts = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|at| scope.spawn(move || compare(n / 4 * at..n / 4 * (at + 1)))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).fold([0; 3], |sum, more| [0, 1, 2].map(|i| sum[i] + more[i]))
    });
    println!("{n} cases: {} match, {} replaced, {} invalid", counts[0], counts[1], counts[2]);
    assert!(counts.iter().all(|count| *count > n as usize / 10));
}

/// How many match, are replaced and are invalid.
fn compare(seeds: std::ops::Range<u64>) -> [usize; 3] {
    let names = ["text", "pattern", "with"];
    let (mut matched, mut replaced, mut invalid) = (0, 0, 0);
    for seed in seeds {
        let rng = &mut Rng::new(seed);
        let values = [some(rng, TEXT, 8), some(rng, PATTERN, 4), some(rng, WITH, 4)];
        let mut context = HashMapContext::new();
        for (name, value) in names.iter().zip(&values) {
            context.set_value(name.to_string(), value.as_str().into()).unwrap();
        }
        let slots = values.each_ref().map(|v| v.as_str().into());
        let [text, pattern, with] = values.each_ref().map(|v| quoted(v));
        for (arguments, constant) in
            [("text, pattern", format!("text, {pattern}")), ("text, pattern, with", format!("{text}, {pattern}, {with}"))]
        {
            let function = if arguments.ends_with("with") { "str::regex_replace" } else { "str::regex_matches" };
            let theirs = match evalexpr::eval_with_context(&format!("{function}({arguments})"), &context) {
                Ok(evalexpr::Value::Boolean(found)) => {
                    matched += usize::from(found);
                    found.to_string()
                }
                Ok(evalexpr::Value::String(new)) => {
                    replaced += usize::from(new != values[0]);
                    format!("{new:?}")
                }
                Ok(other) => panic!("{other:?}"),
                Err(e) => {
                    invalid += 1;
                    e.to_string()
                }
            };
            for expression in
                [format!("{function}({arguments})"), format!("{function}({constant})"), format!("a = ({arguments}); {function} a")]
            {
                let ours = Compiler::new().names(&names).compile(&expression).unwrap();
                let ours = match ours.eval(&slots) {
                    Ok(quickexpr::Value::String(new)) => format!("{new:?}"),
                    Ok(other) => other.to_string(),
                    Err(e) => e.to_string(),
                };
                assert_eq!(ours, theirs, "seed {seed}: {expression} with {values:?}");
            }
        }
    }
    [matched, replaced, invalid]
}
