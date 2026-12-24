//! One engine, one expression, and what to do with it:
//!
//! ```text
//! others <engine> <case> compile|eval         the time of one, in nanoseconds
//! others <engine> <case> compile|eval <n>     do it n times, for a profiler
//! others <engine> <case> memory               what is allocated, with the feature `count`
//! others <engine> <case> answers              the results for both sets of values
//! others                                      the engines and the cases
//! ```
//!
//! Every engine compiles once and is given new values for each evaluation, in the fastest way that it offers and we
//! found. `../table.sh` puts them all into a table.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

/// The names of the variables, and their values for the even and for the odd evaluations.
struct Case {
    name: &'static str,
    text: String,
    names: &'static [&'static str],
    values: [Values; 2],
}

/// Values as a program has them in its own types.
#[derive(Clone, Copy)]
enum Values {
    Floats([f64; 4]),
    Ints([i64; 2]),
    Int(i64),
    IntAndText(i64, &'static str),
    Text(&'static str),
}

/// One of them, for the engines that take a map of values.
#[derive(Clone, Copy)]
enum One {
    Int(i64),
    Float(f64),
    Text(&'static str),
}

impl Case {
    fn new(name: &'static str, text: &str, names: &'static [&'static str], first: Values, second: Values) -> Self {
        Case { name, text: text.into(), names, values: [first, second] }
    }

    /// The names with their values.
    fn pairs(&self, turn: usize) -> impl Iterator<Item = (&'static str, One)> {
        let all: Vec<One> = match self.values[turn & 1] {
            Values::Floats(floats) => floats.map(One::Float).to_vec(),
            Values::Ints(ints) => ints.map(One::Int).to_vec(),
            Values::Int(int) => vec![One::Int(int)],
            Values::IntAndText(int, text) => vec![One::Int(int), One::Text(text)],
            Values::Text(text) => vec![One::Text(text)],
        };
        self.names.iter().copied().zip(all)
    }

    /// The values as floats, for the engines that have nothing else. None for a case that is not about numbers.
    fn numbers(&self) -> Option<[[f64; 4]; 2]> {
        let floats = |values| match values {
            Values::Floats(floats) => Some(floats),
            Values::Ints([a, b]) => Some([a as f64, b as f64, 0.0, 0.0]),
            _ => None,
        };
        Some([floats(self.values[0])?, floats(self.values[1])?])
    }

    /// The text with this engine's name for the square root.
    fn with_root(&self, root: &str) -> String {
        self.text.replace("SQRT", root)
    }
}

fn cases() -> Vec<Case> {
    use Values::*;
    // 150 operands.
    let mut long = String::from("a");
    let mut seed = 12345u64;
    for _ in 0..149 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        long += [" + ", " - ", " * ", " / "][(seed >> 33) as usize % 4];
        long += ["a", "b", "c", "d"][(seed >> 40) as usize % 4];
    }
    let abcd = &["a", "b", "c", "d"];
    let [first, second] = [Floats([1.5, 2.25, 0.75, 3.5]), Floats([4.0, 1.25, 2.5, 0.5])];
    vec![
        Case::new("tiny", "x * 2 + 1", &["x"], Floats([3.5, 0.0, 0.0, 0.0]), Floats([4.25, 0.0, 0.0, 0.0])),
        Case::new("four", "(a + b) * c - d / 2", abcd, first, second),
        Case::new("hypot", "SQRT(x^2 + y^2)", &["x", "y"], Floats([3.0, 4.0, 0.0, 0.0]), Floats([5.0, 12.0, 0.0, 0.0])),
        Case::new("long", &long, abcd, first, second),
        Case::new("ints", "price * qty + 5", &["price", "qty"], Ints([12, 3]), Ints([8, 2])),
        Case::new("cmp", "age >= 18", &["age"], Int(21), Int(12)),
        Case::new("rule", "age >= 18 && country == \"AU\"", &["age", "country"], IntAndText(21, "AU"), IntAndText(33, "NZ")),
        Case::new("roles", "role == \"admin\" || role == \"editor\" || role == \"owner\"", &["role"], Text("editor"), Text("viewer")),
    ]
}

type Engine = fn(&Case, &Task);

const ENGINES: [(&str, Engine); 12] = [
    ("quickexpr", quickexpr_slots),
    ("quickexpr-names", quickexpr_names),
    ("quickexpr-floats", quickexpr_floats),
    ("quickexpr-columns", quickexpr_columns),
    ("evalexpr", evalexpr),
    ("fasteval", fasteval),
    ("fasteval-unsafe", fasteval_unsafe),
    ("meval", meval),
    ("exmex", exmex),
    ("rhai", rhai),
    ("cel", cel),
    ("zen", zen),
];

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let cases = cases();
    let [engine, case, what, times @ ..] = &arguments[..] else {
        println!("{}", ENGINES.map(|(name, _)| name).join(" "));
        println!("{}", cases.iter().map(|case| case.name).collect::<Vec<_>>().join(" "));
        return;
    };
    let (_, engine) = ENGINES.iter().find(|(name, _)| name == engine).expect("an engine");
    let case = cases.iter().find(|one| one.name == case).expect("a case");
    let times = times.first().map(|times| times.parse().expect("a number"));
    engine(case, &Task { what: what.clone(), times });
}

/// Values made for each evaluation, one for each slot.
fn quickexpr_slots(case: &Case, task: &Task) {
    use quickexpr::{Compiler, Value};
    let text = case.with_root("math::sqrt");
    let make = || Compiler::new().names(case.names).compile(black_box(&text)).unwrap();
    let expr = make();
    let number = |value: Value<'_>| match value {
        Value::Float(float) => float,
        Value::Int(int) => int as f64,
        Value::Boolean(boolean) => f64::from(u8::from(boolean)),
        _ => f64::NAN,
    };
    let float = Value::Float;
    match (case.values, case.names.len()) {
        ([Values::Floats(a), Values::Floats(b)], 1) => {
            let floats = [a, b];
            task.measure(make, |turn| {
                let [x, ..] = *black_box(&floats[turn & 1]);
                number(expr.eval(&[float(x)]).unwrap())
            });
        }
        ([Values::Floats(a), Values::Floats(b)], 2) => {
            let floats = [a, b];
            task.measure(make, |turn| {
                let [x, y, ..] = *black_box(&floats[turn & 1]);
                number(expr.eval(&[float(x), float(y)]).unwrap())
            });
        }
        ([Values::Floats(a), Values::Floats(b)], _) => {
            let floats = [a, b];
            task.measure(make, |turn| {
                let [a, b, c, d] = *black_box(&floats[turn & 1]);
                number(expr.eval(&[float(a), float(b), float(c), float(d)]).unwrap())
            });
        }
        ([Values::Ints(a), Values::Ints(b)], _) => {
            let ints = [a, b];
            task.measure(make, |turn| {
                let [x, y] = *black_box(&ints[turn & 1]);
                number(expr.eval(&[Value::Int(x), Value::Int(y)]).unwrap())
            });
        }
        ([Values::Int(a), Values::Int(b)], _) => {
            let ints = [a, b];
            task.measure(make, |turn| number(expr.eval(&[Value::Int(*black_box(&ints[turn & 1]))]).unwrap()));
        }
        ([Values::IntAndText(a, s), Values::IntAndText(b, t)], _) => {
            let values = [(a, s), (b, t)];
            task.measure(make, |turn| {
                let (int, text) = *black_box(&values[turn & 1]);
                number(expr.eval(&[Value::Int(int), text.into()]).unwrap())
            });
        }
        ([Values::Text(s), Values::Text(t)], _) => {
            let texts = [s, t];
            task.measure(make, |turn| number(expr.eval(&[(*black_box(&texts[turn & 1])).into()]).unwrap()));
        }
        _ => unreachable!("both values are of one kind"),
    }
}

/// Values looked up by name.
fn quickexpr_names(case: &Case, task: &Task) {
    use quickexpr::{Expr, Value, Variables};
    let text = case.with_root("math::sqrt");
    let make = || Expr::new(black_box(&text)).unwrap();
    let expr = make();
    let value = |one| match one {
        One::Int(int) => Value::Int(int),
        One::Float(float) => Value::Float(float),
        One::Text(text) => Value::from(text),
    };
    let variables = [0, 1].map(|turn| case.pairs(turn).map(|(name, one)| (name, value(one))).collect::<Variables>());
    task.measure(make, |turn| match expr.eval_with(black_box(&variables[turn & 1])).unwrap() {
        Value::Float(float) => float,
        Value::Int(int) => int as f64,
        Value::Boolean(boolean) => f64::from(u8::from(boolean)),
        _ => f64::NAN,
    });
}

/// Floats, and a float as the result.
fn quickexpr_floats(case: &Case, task: &Task) {
    let Some(numbers) = case.numbers() else { return };
    let text = case.with_root("math::sqrt");
    let make = || quickexpr::Compiler::new().names(case.names).compile(black_box(&text)).unwrap();
    let expr = make();
    task.measure(make, |turn| expr.eval_floats(&black_box(&numbers[turn & 1])[..case.names.len()]).unwrap());
}

/// A thousand rows at a time. What is measured is all of them.
fn quickexpr_columns(case: &Case, task: &Task) {
    let Some(numbers) = case.numbers() else { return };
    let text = case.with_root("math::sqrt");
    let make = || quickexpr::Compiler::new().names(case.names).compile(black_box(&text)).unwrap();
    let expr = make();
    let column = |slot| (0..1000).map(|row| numbers[row & 1][slot]).collect::<Vec<f64>>();
    let columns: Vec<_> = (0..case.names.len()).map(column).collect();
    let columns: Vec<_> = columns.iter().map(Vec::as_slice).collect();
    let mut results = vec![0.0; 1000];
    task.measure(make, |turn| {
        expr.eval_columns(black_box(&columns), black_box(&mut results)).unwrap();
        results[turn & 1]
    });
}

/// Its own context, whose values are set for each evaluation.
fn evalexpr(case: &Case, task: &Task) {
    use evalexpr::{build_operator_tree, ContextWithMutableVariables, HashMapContext, Value};
    let text = case.with_root("math::sqrt");
    let make = || build_operator_tree(black_box(&text)).unwrap();
    let tree = make();
    let pairs = [0, 1].map(|turn| case.pairs(turn).collect::<Vec<_>>());
    let mut context = HashMapContext::new();
    task.measure(make, |turn| {
        for (name, one) in black_box(&pairs[turn & 1]) {
            let value = match *one {
                One::Int(int) => Value::Int(int),
                One::Float(float) => Value::Float(float),
                One::Text(text) => Value::from(text),
            };
            context.set_value(name.to_string(), value).unwrap();
        }
        match tree.eval_with_context(&context).unwrap() {
            Value::Float(float) => float,
            Value::Int(int) => int as f64,
            Value::Boolean(boolean) => f64::from(u8::from(boolean)),
            _ => f64::NAN,
        }
    });
}

/// It has no function for the square root.
fn power(case: &Case) -> String {
    case.text.replace("SQRT(x^2 + y^2)", "(x^2 + y^2)^0.5")
}

/// Names answered by a closure.
fn fasteval(case: &Case, task: &Task) {
    use fasteval::{eval_compiled, Compiler, Evaler, Parser, Slab};
    let Some(numbers) = case.numbers() else { return };
    let text = power(case);
    let parser = Parser::new();
    let make = || {
        let mut slab = Slab::new();
        let parsed = parser.parse(black_box(&text), &mut slab.ps).unwrap();
        let compiled = parsed.from(&slab.ps).compile(&slab.ps, &mut slab.cs);
        (compiled, slab)
    };
    let (compiled, slab) = make();
    task.measure(make, |turn| {
        let values = black_box(&numbers[turn & 1]);
        let mut names = |name: &str, _: Vec<f64>| case.names.iter().position(|one| *one == name).map(|at| values[at]);
        let mut evaluate = || -> Result<f64, fasteval::Error> { Ok(eval_compiled!(compiled, &slab, &mut names)) };
        evaluate().unwrap()
    });
}

/// Values read through pointers, which its feature `unsafe-vars` is for.
fn fasteval_unsafe(case: &Case, task: &Task) {
    use fasteval::{eval_compiled, Compiler, EmptyNamespace, Evaler, Parser, Slab};
    let Some(numbers) = case.numbers() else { return };
    let text = power(case);
    let parser = Parser::new();
    let cells: [std::cell::Cell<f64>; 4] = Default::default();
    let make = || {
        let mut slab = Slab::new();
        for (name, cell) in case.names.iter().zip(&cells) {
            // The cells live longer than anything that is compiled here.
            unsafe { slab.ps.add_unsafe_var(name.to_string(), &*cell.as_ptr()) };
        }
        let parsed = parser.parse(black_box(&text), &mut slab.ps).unwrap();
        let compiled = parsed.from(&slab.ps).compile(&slab.ps, &mut slab.cs);
        (compiled, slab)
    };
    let (compiled, slab) = make();
    task.measure(make, |turn| {
        for (cell, value) in cells.iter().zip(&black_box(&numbers[turn & 1])[..case.names.len()]) {
            cell.set(*value);
        }
        let evaluate = || -> Result<f64, fasteval::Error> { Ok(eval_compiled!(compiled, &slab, &mut EmptyNamespace)) };
        evaluate().unwrap()
    });
}

/// Bound to its names, which is faster than a context.
fn meval(case: &Case, task: &Task) {
    let Some(numbers) = case.numbers() else { return };
    let text = case.with_root("sqrt");
    let make = || black_box(&text).parse::<meval::Expr>().unwrap();
    let expr = make();
    match *case.names {
        [x] => {
            let bound = expr.bind(x).unwrap();
            task.measure(make, |turn| bound(black_box(&numbers[turn & 1])[0]));
        }
        [x, y] => {
            let bound = expr.bind2(x, y).unwrap();
            task.measure(make, |turn| {
                let [x, y, ..] = *black_box(&numbers[turn & 1]);
                bound(x, y)
            });
        }
        [a, b, c, d] => {
            let bound = expr.bind4(a, b, c, d).unwrap();
            task.measure(make, |turn| {
                let [a, b, c, d] = *black_box(&numbers[turn & 1]);
                bound(a, b, c, d)
            });
        }
        _ => unreachable!("cases have one, two or four names"),
    }
}

fn exmex(case: &Case, task: &Task) {
    use exmex::Express;
    let Some(numbers) = case.numbers() else { return };
    let text = case.with_root("sqrt");
    let make = || exmex::parse::<f64>(black_box(&text)).unwrap();
    let expr = make();
    task.measure(make, |turn| expr.eval(&black_box(&numbers[turn & 1])[..case.names.len()]).unwrap());
}

/// With all its optimisations, and a scope whose values are changed in place.
fn rhai(case: &Case, task: &Task) {
    use rhai::{Dynamic, Engine, OptimizationLevel, Scope};
    let mut engine = Engine::new();
    engine.set_optimization_level(OptimizationLevel::Full);
    // Its operator for powers is another one.
    let text = case.text.replace("SQRT(x^2 + y^2)", "sqrt(x*x + y*y)");
    let Ok(ast) = engine.compile_expression(&text) else { return };
    let make = || engine.compile_expression(black_box(&text)).unwrap();
    let pairs = [0, 1].map(|turn| case.pairs(turn).collect::<Vec<_>>());
    let value = |one| match one {
        One::Int(int) => Dynamic::from_int(int),
        One::Float(float) => Dynamic::from_float(float),
        One::Text(text) => Dynamic::from(text),
    };
    let mut scope = Scope::new();
    for (name, one) in &pairs[0] {
        scope.push_dynamic(*name, value(*one));
    }
    task.measure(make, |turn| {
        for (name, one) in black_box(&pairs[turn & 1]) {
            scope.set_value(*name, value(*one));
        }
        let result: Dynamic = engine.eval_ast_with_scope(&mut scope, &ast).unwrap();
        let float = result.as_float().or_else(|_| result.as_int().map(|int| int as f64));
        float.or_else(|_| result.as_bool().map(|boolean| f64::from(u8::from(boolean)))).unwrap()
    });
}

/// A new scope for each evaluation, inside one that has the functions.
fn cel(case: &Case, task: &Task) {
    use cel::{Context, Program, Value};
    if case.name == "hypot" {
        return; // It has neither powers nor roots.
    }
    // It does not mix integers and floats.
    let text = case.text.replace(" 2", " 2.0").replace("+ 1", "+ 1.0");
    let make = || Program::compile(black_box(&text)).unwrap();
    let program = make();
    let pairs = [0, 1].map(|turn| case.pairs(turn).collect::<Vec<_>>());
    let functions = Context::default();
    task.measure(make, |turn| {
        let mut context = functions.new_inner_scope();
        for (name, one) in black_box(&pairs[turn & 1]) {
            let value = match *one {
                One::Int(int) => Value::Int(int),
                One::Float(float) => Value::Float(float),
                One::Text(text) => Value::String(text.to_string().into()),
            };
            context.add_variable_from_value(*name, value);
        }
        match program.execute(&context).unwrap() {
            Value::Float(float) => float,
            Value::Int(int) => int as f64,
            Value::Bool(boolean) => f64::from(u8::from(boolean)),
            _ => f64::NAN,
        }
    });
}

/// Its values are made beforehand, not for each evaluation, and shared by it.
fn zen(case: &Case, task: &Task) {
    use zen_expression::{compile_expression, variable::Variable, vm::VM};
    let text = power(case).replace("&&", "and").replace("||", "or");
    let make = || compile_expression(black_box(&text)).unwrap();
    let expr = make();
    let contexts = [0, 1].map(|turn| -> Variable {
        let value = |one| match one {
            One::Int(int) => serde_json::Value::from(int),
            One::Float(float) => serde_json::Value::from(float),
            One::Text(text) => serde_json::Value::from(text),
        };
        let map: serde_json::Map<_, _> = case.pairs(turn).map(|(name, one)| (name.to_string(), value(one))).collect();
        serde_json::Value::Object(map).into()
    });
    let mut vm = VM::new();
    task.measure(make, |turn| match expr.evaluate_with(contexts[turn & 1].clone(), &mut vm).unwrap() {
        Variable::Bool(boolean) => f64::from(u8::from(boolean)),
        Variable::Number(number) => number.to_string().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    });
}

/// What to measure.
struct Task {
    what: String,
    times: Option<usize>,
}

impl Task {
    /// `make` compiles, and `eval` evaluates with the first values or the second.
    fn measure<E>(&self, make: impl Fn() -> E, mut eval: impl FnMut(usize) -> f64) {
        match self.what.as_str() {
            "answers" => println!("{} {}", eval(0), eval(1)),
            "memory" => {
                (0..4).for_each(|turn| _ = black_box(eval(turn)));
                let compiling = allocated(|| drop(black_box(make())));
                let kept = allocated(|| std::mem::forget(black_box(make())));
                let evaluating = allocated(|| _ = black_box(eval(0)));
                // With what is not allocated: the compiled expression itself.
                let kept = kept.left + std::mem::size_of_val(&make());
                println!("{} {} {} {} {}", compiling.count, compiling.peak, kept, evaluating.count, evaluating.peak);
            }
            "compile" => self.time(|_| drop(black_box(make()))),
            _ => self.time(|turn| _ = black_box(eval(turn))),
        }
    }

    fn time(&self, mut one: impl FnMut(usize)) {
        if let Some(times) = self.times {
            return (0..times).for_each(one);
        }
        // Samples of two milliseconds and more, and of them the median.
        let mut sample = |n: usize| {
            let start = Instant::now();
            (0..n).for_each(&mut one);
            start.elapsed().as_nanos() as f64
        };
        let mut n = 1;
        while sample(n) < 2e6 {
            n *= 2;
        }
        let mut samples: Vec<f64> = (0..60).map(|_| sample(n) / n as f64).collect();
        samples.sort_by(f64::total_cmp);
        println!("{:.1}", samples[samples.len() / 2]);
    }
}

/// The system's allocator, which counts what goes through it.
#[cfg_attr(not(feature = "count"), allow(dead_code))]
struct Counting;

static COUNT: AtomicUsize = AtomicUsize::new(0);
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.fetch_add(1, Relaxed);
        PEAK.fetch_max(HELD.fetch_add(layout.size(), Relaxed) + layout.size(), Relaxed);
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Relaxed);
        System.dealloc(pointer, layout)
    }
}

#[cfg(feature = "count")]
#[global_allocator]
static ALLOCATOR: Counting = Counting;

struct Allocated {
    count: usize,
    /// The most bytes held at one time.
    peak: usize,
    /// The bytes that are not given back.
    left: usize,
}

fn allocated(work: impl FnOnce()) -> Allocated {
    let (count, held) = (COUNT.load(Relaxed), HELD.load(Relaxed));
    PEAK.store(held, Relaxed);
    work();
    Allocated { count: COUNT.load(Relaxed) - count, peak: PEAK.load(Relaxed) - held, left: HELD.load(Relaxed) - held }
}
