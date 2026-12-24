//! Variables by name, and assignments that stay, in this crate and in evalexpr. Prints ns for each evaluation.
use std::hint::black_box;
use std::time::Instant;

fn time(mut f: impl FnMut()) -> f64 {
    let mut k = 1;
    while {
        let t = Instant::now();
        (0..k).for_each(|_| f());
        t.elapsed().as_micros() < 2000
    } {
        k *= 2;
    }
    let mut times: Vec<f64> = (0..40)
        .map(|_| {
            let t = Instant::now();
            (0..k).for_each(|_| f());
            t.elapsed().as_nanos() as f64 / k as f64
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn main() {
    use evalexpr::{ContextWithMutableVariables, Value as Old};
    use quickexpr::Value as New;
    let words: Vec<String> = (0..100).map(|n| format!("word number {n}")).collect();
    let nested = |depth: usize| {
        let (mut new, mut old) = (New::Int(1), Old::Int(1));
        for _ in 0..depth {
            new = New::Tuple(vec![new, New::Int(1)]);
            old = Old::Tuple(vec![old, Old::Int(1)]);
        }
        (new, old)
    };
    let list = |words: &[String]| {
        (New::Tuple(words.iter().map(|w| w.clone().into()).collect()), Old::Tuple(words.iter().map(|w| Old::from(w.as_str())).collect()))
    };
    let text = |n: usize| (New::from("x".repeat(n)), Old::from("x".repeat(n)));
    println!("{:<12}{:>12}{:>12}{:>12}{:>12}{:>12}{:>12}", "", "Variables", "HashMap", "evalexpr", "mut", "HashMap", "evalexpr");
    for (name, expr, values) in [
        ("sum", "price * qty + 5", vec![("price", (New::Int(12), Old::Int(12))), ("qty", (New::Int(3), Old::Int(3)))]),
        (
            "long names",
            "order.lines.price * order.lines.quantity + order.shipping.fee",
            vec![
                ("order.lines.price", (New::Int(12), Old::Int(12))),
                ("order.lines.quantity", (New::Int(3), Old::Int(3))),
                ("order.shipping.fee", (New::Int(3), Old::Int(3))),
            ],
        ),
        (
            "rule",
            "age >= 18 && country == \"AU\"",
            vec![("age", (New::Int(21), Old::Int(21))), ("country", (New::from("AU"), Old::from("AU")))],
        ),
        ("counter", "n += 1; n > 5", vec![("n", (New::Int(0), Old::Int(0)))]),
        ("total", "total = price * qty; total > 100", vec![("price", (New::Int(12), Old::Int(12))), ("qty", (New::Int(3), Old::Int(3)))]),
        ("text", "s = \"abc\"; s = s + \"d\"; s == t", vec![("s", text(3)), ("t", text(3))]),
        ("long text", "s == t", vec![("s", text(5000)), ("t", text(5000))]),
        ("copy text", "s = t", vec![("s", text(5000)), ("t", text(5000))]),
        ("list", "contains(words, \"word number 50\")", vec![("words", list(&words))]),
        ("copy list", "a = words", vec![("a", list(&words)), ("words", list(&words))]),
        ("deep", "a = (b, 1)", vec![("a", nested(100)), ("b", nested(100))]),
    ] {
        let new = quickexpr::Expr::new(expr).unwrap();
        let old = evalexpr::build_operator_tree(expr).unwrap();
        let mut variables: quickexpr::Variables = values.iter().map(|(k, v)| (*k, v.0.clone())).collect();
        let mut map: std::collections::HashMap<String, New<'static>> = values.iter().map(|(k, v)| (k.to_string(), v.0.clone())).collect();
        let mut context = evalexpr::HashMapContext::new();
        for (k, v) in &values {
            context.set_value(k.to_string(), v.1.clone()).unwrap();
        }
        assert_eq!(new.eval_mut(&mut variables).unwrap().to_string(), old.eval_with_context_mut(&mut context).unwrap().to_string());
        let changes = expr.contains(" = ") || expr.contains("+=");
        let row = [
            time(|| drop(black_box(new.eval_with(black_box(&variables)).unwrap()))),
            time(|| drop(black_box(new.eval_with(black_box(&map)).unwrap()))),
            if changes { f64::NAN } else { time(|| drop(black_box(old.eval_with_context(black_box(&context)).unwrap()))) },
            time(|| drop(black_box(new.eval_mut(black_box(&mut variables)).unwrap()))),
            time(|| drop(black_box(new.eval_mut(black_box(&mut map)).unwrap()))),
            time(|| drop(black_box(old.eval_with_context_mut(black_box(&mut context)).unwrap()))),
        ];
        println!("{name:<12}{}", row.map(|ns| if ns.is_nan() { format!("{:>12}", "-") } else { format!("{ns:>12.0}") }).concat());
    }
}
