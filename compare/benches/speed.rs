//! quickexpr against evalexpr: 11.3.1 in this package, and the latest version in `latest/`, which
//! builds this same file. Run it with `cargo bench` in either; it takes about ten seconds.
//!
//! - **Evaluate**: the expression is compiled once, by both. Each evaluation is given its values
//!   again, which change every time. evalexpr is measured in two ways: with its own
//!   `HashMapContext`, and with a context written by hand that keeps the values in a list and
//!   writes over them in place, the fastest we could make it. The comparison is with the faster.
//! - **Compile**: from the text to what is kept and evaluated.
//!
//! - **Regular expressions**, with `cargo bench --features regex`, which measures nothing else.
//!
//! No evaluated expression is made of constants only: quickexpr works those out when it compiles,
//! so evaluating them would measure nothing. Both crates must give the same answers before
//! anything is timed. A time is the median of many short samples, taken from each in turn.

use evalexpr::{Context, ContextWithMutableVariables, EvalexprError, EvalexprResult, HashMapContext, Node};
use quickexpr::{Compiler, Expr};
use quickexpr_compare::Rng;
use std::fmt::Write;
use std::hint::black_box;
use std::time::{Duration, Instant};

type Theirs = evalexpr::Value;
type Ours<'a> = quickexpr::Value<'a>;

#[cfg(not(feature = "latest"))]
const VERSION: &str = "11.3.1";
#[cfg(feature = "latest")]
const VERSION: &str = "14.0.0";

const SAMPLES: usize = 150;
const SAMPLE: Duration = Duration::from_micros(1000);

#[derive(Clone, Copy)]
enum Val {
    I(i64),
    F(f64),
    S(&'static str),
    B(bool),
}
use Val::*;

impl Val {
    fn theirs(self) -> Theirs {
        match self {
            I(i) => Theirs::Int(i),
            F(f) => Theirs::Float(f),
            S(s) => Theirs::String(s.to_string()),
            B(b) => Theirs::Boolean(b),
        }
    }
    fn ours(self) -> Ours<'static> {
        match self {
            I(i) => Ours::Int(i),
            F(f) => Ours::Float(f),
            S(s) => Ours::from(s),
            B(b) => Ours::Boolean(b),
        }
    }
}

struct Case {
    label: String,
    text: String,
    names: Vec<&'static str>,
    /// Two sets of values, given in turn.
    values: [Vec<Val>; 2],
}

fn case<const N: usize>(text: &str, names: [&'static str; N], first: [Val; N], second: [Val; N]) -> Case {
    Case { label: format!("`{text}`"), text: text.into(), names: names.into(), values: [first.into(), second.into()] }
}

/// The values in a list, found by comparing names: with a handful of them, faster than hashing.
struct ByHand {
    names: Vec<String>,
    values: Vec<Theirs>,
}

impl ByHand {
    fn give(&mut self, i: usize, value: Val) {
        match (&mut self.values[i], value) {
            (Theirs::String(kept), S(s)) => {
                kept.clear();
                kept.push_str(s);
            }
            (kept, value) => *kept = value.theirs(),
        }
    }
}

impl Context for ByHand {
    #[cfg(feature = "latest")]
    type NumericTypes = evalexpr::DefaultNumericTypes;

    fn get_value(&self, name: &str) -> Option<&Theirs> {
        self.names.iter().position(|n| n == name).map(|i| &self.values[i])
    }
    fn call_function(&self, name: &str, _: &Theirs) -> EvalexprResult<Theirs> {
        Err(EvalexprError::FunctionIdentifierNotFound(name.to_string()))
    }
    fn are_builtin_functions_disabled(&self) -> bool {
        false
    }
    fn set_builtin_functions_disabled(&mut self, _: bool) -> EvalexprResult<()> {
        Ok(())
    }
}

impl ContextWithMutableVariables for ByHand {
    fn set_value(&mut self, name: String, value: Theirs) -> EvalexprResult<()> {
        match self.names.iter().position(|n| *n == name) {
            Some(i) => self.values[i] = value,
            None => {
                self.names.push(name);
                self.values.push(value);
            }
        }
        Ok(())
    }
}

fn parse(text: &str) -> Node {
    evalexpr::build_operator_tree(text).unwrap()
}

/// Median nanoseconds of one call of each closure, their samples taken in turn.
fn time<const N: usize>(mut calls: [&mut dyn FnMut(usize); N]) -> [f64; N] {
    let sample = |call: &mut dyn FnMut(usize), n: usize| {
        let start = Instant::now();
        (0..n).for_each(&mut *call);
        start.elapsed()
    };
    let mut counts = [1; N];
    for (call, n) in calls.iter_mut().zip(&mut counts) {
        while sample(*call, *n) < SAMPLE {
            *n *= 2;
        }
    }
    let mut times: [Vec<f64>; N] = std::array::from_fn(|_| Vec::with_capacity(SAMPLES));
    for _ in 0..SAMPLES {
        for ((call, n), times) in calls.iter_mut().zip(counts).zip(&mut times) {
            times.push(sample(*call, n).as_nanos() as f64 / n as f64);
        }
    }
    times.map(|mut t| {
        t.sort_by(f64::total_cmp);
        t[t.len() / 2]
    })
}

fn row(label: &str, theirs: &[f64], ours: f64) -> f64 {
    let ratio = theirs.iter().copied().fold(f64::INFINITY, f64::min) / ours;
    let mut line = format!("| {} |", label.replace('|', "\\|"));
    for t in theirs.iter().chain([&ours]) {
        write!(line, " {t:.0} ns |").unwrap();
    }
    println!("{line} {ratio:.1}x |");
    ratio
}

fn geometric_mean(ratios: &[f64]) -> f64 {
    (ratios.iter().map(|r| r.ln()).sum::<f64>() / ratios.len() as f64).exp()
}

fn evaluate(case: &Case) -> f64 {
    const MOST: usize = 4;
    let tree = parse(&case.text);
    let expr: Expr = Compiler::new().names(&case.names).compile(&case.text).unwrap();
    let assigns = case.text.contains("= ") && case.text.contains(';');
    let n = case.names.len();
    assert!(n <= MOST);

    let mut map = HashMapContext::new();
    let mut with_map = |i: usize| -> Theirs {
        for (name, value) in case.names.iter().zip(&case.values[i % 2]) {
            map.set_value(name.to_string(), black_box(*value).theirs()).unwrap();
        }
        match assigns {
            true => tree.eval_with_context_mut(&mut map).unwrap(),
            false => tree.eval_with_context(&map).unwrap(),
        }
    };
    let mut list =
        ByHand { names: case.names.iter().map(|n| n.to_string()).collect(), values: case.values[0].iter().map(|v| v.theirs()).collect() };
    let mut by_hand = |i: usize| -> Theirs {
        for (at, value) in case.values[i % 2].iter().enumerate() {
            list.give(at, black_box(*value));
        }
        match assigns {
            true => tree.eval_with_context_mut(&mut list).unwrap(),
            false => tree.eval_with_context(&list).unwrap(),
        }
    };
    let slots = |i: usize| -> [Ours<'static>; MOST] {
        let values = &case.values[i % 2];
        std::array::from_fn(|at| values.get(at).map_or(Ours::Empty, |v| black_box(*v).ours()))
    };

    for i in 0..4 {
        let want = format!("{:?}", with_map(i));
        assert_eq!(format!("{:?}", by_hand(i)), want, "{}", case.text);
        let ours = match expr.eval(&slots(i)[..n]).unwrap().into_owned() {
            Ours::String(s) => format!("String({s:?})"),
            other => format!("{other:?}"),
        };
        assert_eq!(ours, want, "{}", case.text);
    }

    let [map, list, ours] = time([&mut |i| drop(black_box(with_map(i))), &mut |i| drop(black_box(by_hand(i))), &mut |i| {
        drop(black_box(expr.eval(&slots(i)[..n])))
    }]);
    row(&case.label, &[map, list], ours)
}

fn compile(label: &str, texts: &[String], names: &[&str]) -> f64 {
    for text in texts {
        parse(text);
        Compiler::new().names(names).compile(text).unwrap();
    }
    let [theirs, ours] = time([&mut |_| texts.iter().for_each(|t| drop(black_box(parse(black_box(t))))), &mut |_| {
        texts.iter().for_each(|t| drop(black_box(Compiler::new().names(names).compile(black_box(t)).unwrap())))
    }]);
    row(label, &[theirs], ours)
}

/// The shapes of evalexpr's own benchmarks: operands joined by operators, with uneven spaces.
fn arithmetic(rng: &mut Rng, len: usize, operands: &[&str], operators: &[&str]) -> String {
    let mut text = rng.pick(operands).to_string();
    while text.len() < len {
        for part in [&[" ", "", "", "  "][..], operators, &[" ", "", "", "  "], operands] {
            text.push_str(rng.pick(part));
        }
    }
    text
}

/// With the feature, only what it adds: the other tables are for the crates as they are by default.
fn main() {
    if cfg!(feature = "regex") {
        return regular_expressions();
    }
    let everyday = [
        case("age >= 18", ["age"], [I(21)], [I(12)]),
        case("plan == \"pro\"", ["plan"], [S("pro")], [S("free")]),
        case("price * qty", ["price", "qty"], [F(12.5), I(3)], [F(8.95), I(2)]),
        case("round(price * 1.1 * 100) / 100", ["price"], [F(22.99)], [F(8.95)]),
        case("role == \"admin\" || role == \"editor\" && owner", ["role", "owner"], [S("editor"), B(true)], [S("viewer"), B(false)]),
        case("contains((\"free\", \"pro\", \"team\"), plan)", ["plan"], [S("team")], [S("none")]),
        case("str::to_lowercase(email) == \"ada@example.com\"", ["email"], [S("Ada@Example.com")], [S("bob@example.com")]),
        case("total = price * qty; total > 100 && total < 500", ["price", "qty"], [F(60.0), I(2)], [F(8.95), I(2)]),
    ];
    let mut rng = Rng::new(15);
    let long = Case {
        label: "150 operands, 4 variables, `+ - * /`".into(),
        text: arithmetic(&mut rng, 520, &["a", "b", "c", "d"], &["+", "-", "*", "/"]),
        names: vec!["a", "b", "c", "d"],
        values: [vec![F(1.5), F(2.25), F(0.75), F(3.5)], vec![F(4.0), F(1.25), F(2.5), F(0.5)]],
    };
    let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let cpu = cpu.lines().find_map(|l| l.strip_prefix("model name")).map_or("", |l| l.trim_start_matches(['\t', ' ', ':']));
    println!("quickexpr and evalexpr {VERSION} on {cpu}\n");

    println!(
        "| Evaluate, compiled once | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |\n|---|---|---|---|---|"
    );
    let mut ratios: Vec<f64> = everyday.iter().map(evaluate).collect();
    ratios.push(evaluate(&long));
    // The list in `contains` is constant, so quickexpr builds it once, when it compiles.
    let constant = everyday.iter().position(|c| c.text.starts_with("contains")).unwrap();
    let mean = geometric_mean(&ratios);
    ratios.remove(constant);
    println!("\nGeometric mean, against the faster evalexpr: {mean:.1}x, and {:.1}x without `contains`\n", geometric_mean(&ratios));

    println!("| Compile | evalexpr | quickexpr | Faster |\n|---|---|---|---|");
    let mut ratios: Vec<f64> = everyday.iter().map(|c| compile(&c.label, std::slice::from_ref(&c.text), &c.names)).collect();
    ratios.push(compile(&long.label, std::slice::from_ref(&long.text), &long.names));
    let numbers: Vec<String> = (1..=100).map(|n| n.to_string()).collect();
    let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
    let operators = ["+", "-", "*", "/", "%", "^"];
    let small: Vec<String> = (0..300).map(|_| arithmetic(&mut rng, 10, &numbers, &operators)).collect();
    let chain = small.join("; ").chars().take(3900).collect::<String>();
    let chain = chain[..chain.rfind(';').unwrap()].to_string();
    ratios.push(compile("evalexpr's benchmark: 300 small expressions", &small, &[]));
    ratios.push(compile("evalexpr's benchmark: a chain of them, 3,900 characters", &[chain], &[]));
    ratios.push(compile(
        "evalexpr's benchmark: one deep expression, 3,900 characters",
        &[arithmetic(&mut rng, 3900, &numbers, &operators)],
        &[],
    ));
    println!("\nGeometric mean: {:.1}x", geometric_mean(&ratios));
}

fn regular_expressions() {
    println!(
        "| Regular expressions | evalexpr, `HashMapContext` | evalexpr, context by hand | quickexpr | Faster |\n|---|---|---|---|---|"
    );
    let email = r#"str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")"#;
    evaluate(&case(email, ["email"], [S("ada@example.com")], [S("ada at example.com")]));
    let digits = r#"str::regex_replace(text, "[0-9]{4,}", "****")"#;
    evaluate(&case(digits, ["text"], [S("card 4111111111111111, order 1042")], [S("no numbers in this one")]));
}
