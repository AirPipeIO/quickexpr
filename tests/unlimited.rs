//! Without limits: time and memory grow with the text and not faster, and the stack does not grow.

use quickexpr::{Compiler, Error, Value, Variables};
use std::time::{Duration, Instant};

const COMPILER: Compiler = Compiler::evalexpr_11();

fn shapes(n: usize) -> Vec<(&'static str, String)> {
    let around = |open: &str, inside: &str, close: &str| format!("{}{inside}{}", open.repeat(n), close.repeat(n));
    vec![
        ("brackets", around("(", "1", ")")),
        ("brackets that stay open", "(".repeat(n)),
        ("brackets that were never open", ")".repeat(n)),
        ("minus signs", around("-", "1", "")),
        ("nots", around("!", "true", "")),
        ("a sum", around("1 + ", "1", "")),
        ("a sum with brackets on the left", around("(", "1", " + 1)")),
        ("a sum with brackets on the right", around("(1 + ", "1", ")")),
        ("a power", around("1 ^ ", "1", "")),
        ("operators that hold tighter each time", around("a || b && 1 == 2 + 3 * ", "4", "")),
        ("assignments", around("a = ", "1", "")),
        ("assignments while others wait", around("b + (a = b + ", "1", ")")),
        ("ands while others wait", around("b + (c && b + ", "1", ")")),
        ("a chain of assignments", around("a = 1; ", "a", "")),
        ("assignments to many names", (0..n).map(|i| format!("a{i} = {i}; ")).collect()),
        ("many names that are read", (0..n).map(|i| format!("b{i} + ")).collect::<String>() + "1"),
        ("one name", around("x * ", "x", "")),
        ("calls", around("floor(", "1.5", ")")),
        ("calls without brackets", around("floor ", "1.5", "")),
        ("calls of unknown functions", around("f(", "1", ")")),
        ("a list", around("1, ", "1", "")),
        ("commas", ",".repeat(n)),
        ("semicolons", ";".repeat(n)),
        ("a chain of lists", around("1, 2; ", "3", "")),
        ("lists in lists", around("(1, ", "1", ")")),
        ("strings", around("\"a\" + ", "\"b\"", "")),
        ("strings of a hundred characters", around(&format!("\"{}\" + ", "a".repeat(100)), "\"b\"", "")),
        ("comments", around("/**/ ", "1", "")),
        ("names with comments in them", around("a/**/", "b", "")),
        ("a long name", "a".repeat(n)),
        ("a long number", "1".repeat(n)),
        ("ifs", around("if(true, 1, ", "2", ")")),
        ("comparisons of strings", around("s == \"a\" || ", "false", "")),
    ]
}

fn on_small_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| std::thread::Builder::new().stack_size(2 << 20).spawn_scoped(scope, f).unwrap().join().unwrap())
}

/// Compile and evaluate in all ways, and drop everything.
fn run(text: &str) {
    for compiler in [COMPILER, COMPILER.short_circuit(), COMPILER.names(&["x", "s"]).locate_errors(), COMPILER.square_brackets().strict()] {
        let Ok(expr) = compiler.compile(text) else { continue };
        let slots = [1.into(), "a".into()];
        let _ = expr.eval(&slots);
        let _ = expr.eval_floats(&[1.0, 2.0]);
        let _ = expr.eval_mut(&mut Variables::from([("x", 1), ("s", 2)]));
        assert!(expr.identifiers().len() <= text.len());
    }
}

#[test]
fn time_grows_with_the_length() {
    let time = |text: &str| {
        // The fastest of some, since other tests run beside this one.
        (0..3)
            .map(|_| {
                let start = Instant::now();
                on_small_stack(|| run(text));
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    let mut slow = Vec::new();
    for ((what, short), (_, long)) in shapes(500).into_iter().zip(shapes(8_000)) {
        let (short, long) = (time(&short), time(&long));
        // Sixteen times the text.
        if long > short * 16 * 4 + Duration::from_millis(20) {
            slow.push(format!("{what}: {short:?}, and {long:?} for 16 times the text"));
        }
    }
    assert!(slow.is_empty(), "{slow:#?}");
}

#[test]
fn values_are_right() {
    let eval = |text: &str| on_small_stack(|| COMPILER.compile(text).and_then(|expr| expr.eval(&[]).map(Value::into_owned)));
    for (what, text) in shapes(20_000) {
        let expected = match what {
            "brackets" | "minus signs" => Value::Int(1),
            "a power" => Value::Float(1.0),
            "a sum" | "a sum with brackets on the left" | "a sum with brackets on the right" => Value::Int(20_001),
            "nots" => Value::Boolean(true),
            "a chain of assignments" | "comments" | "ifs" => Value::Int(1),
            "strings" => Value::from("a".repeat(20_000) + "b"),
            "calls" | "calls without brackets" => Value::Float(1.0),
            "assignments to many names" => Value::Empty,
            _ => continue,
        };
        assert!(eval(&text) == Ok(expected), "{what}");
    }
}

#[test]
fn lists_in_lists_end() {
    let lists = |n: usize| "(1, ".repeat(n) + "1" + &")".repeat(n);
    on_small_stack(|| {
        assert!(COMPILER.compile(&lists(9_999)).unwrap().eval(&[]).is_ok());
        assert_eq!(COMPILER.compile(&lists(10_001)).unwrap().eval(&[]), Err(Error::TooNested(10_000)));
        let mut variables = Variables::from([("a", vec![1])]);
        let deeper = COMPILER.max_nesting(300).compile("a = (a, 1)").unwrap();
        let error = (0..400).find_map(|_| deeper.eval_mut(&mut variables).err());
        assert_eq!(error, Some(Error::TooNested(300)));
    });
}

#[test]
fn memory_that_is_held_ends() {
    let doubling = "a = \"0123456789\"; ".to_string() + &"a += a; ".repeat(60) + "len a";
    let compiler = COMPILER.max_held_bytes(100 << 20);
    assert_eq!(compiler.compile(&doubling).unwrap().eval(&[]), Err(Error::TooLarge(100 << 20)));
    // What is gone does not count: this builds 400 MB, 40 kB at a time.
    let text = "len(a + a); ".repeat(10_000) + "1";
    let variables = Variables::from([("a", "x".repeat(20_000))]);
    assert_eq!(compiler.max_held_bytes(100_000).compile(&text).unwrap().eval_with(&variables), Ok(Value::Int(1)));
}

/// The lists that `into_owned` finds deep inside others come back to their places.
#[test]
fn deep_lists_stay_as_they_are() {
    /// A list whose first member goes on so deep, with others beside it that are as deep or less.
    fn list(depth: u64, random: &mut u64) -> Value<'static> {
        let mut value = Value::Tuple(Vec::new());
        for level in 0..depth {
            *random ^= *random << 13;
            *random ^= *random >> 7;
            *random ^= *random << 17;
            let beside = match *random % 7 {
                0 => Value::Tuple(Vec::new()),
                1 => Value::Tuple(vec![Value::Int(level as i64), "in".into()]),
                2 if level < 40 => value.clone(),
                3 => Value::Empty,
                4 => format!("text {level}").into(),
                _ => Value::Int(level as i64),
            };
            value = Value::Tuple(match *random >> 60 {
                0..=6 => vec![value, beside],
                7..=13 => vec![beside, value],
                14 => vec![beside.clone(), value, beside],
                _ => vec![value],
            });
        }
        value
    }
    let mut random = 88_172_645_463_325_252;
    for depth in (0..140).chain([300]) {
        for _ in 0..4 {
            let value = list(depth, &mut random);
            assert_eq!(value.clone().into_owned(), value, "{depth}");
        }
    }
    // Not as deep as a value may be: `clone` and `==` take more of the stack than dropping it does.
    let mut deep = Value::Int(1);
    for level in 0..1000 {
        deep = Value::Tuple(vec![Value::Int(level), deep]);
    }
    assert_eq!(deep.clone().into_owned(), deep);
}
