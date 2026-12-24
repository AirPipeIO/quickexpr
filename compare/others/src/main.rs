//! others <engine> <case> <eval|compile|build> [n]   (n iterations; without n: time per iteration)
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Count;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        let now = LIVE.fetch_add(l.size(), Relaxed) + l.size();
        PEAK.fetch_max(now, Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        System.dealloc(p, l)
    }
}
#[cfg(feature = "count")]
#[global_allocator]
static A: Count = Count;

#[derive(Clone, Copy, Debug)]
enum V { I(i64), F(f64), S(&'static str) }
use V::*;

struct Case { name: &'static str, text: String, names: &'static [&'static str], values: [Vec<V>; 2], number: bool }

fn cases() -> Vec<Case> {
    let c = |name, text: &str, names, a: &[V], b: &[V], number| Case { name, text: text.into(), names, values: [a.to_vec(), b.to_vec()], number };
    let mut long = String::from("a");
    let ops = ["+", "-", "*", "/"]; let vars = ["a", "b", "c", "d"];
    let mut x = 12345u64;
    for _ in 0..149 { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); long += &format!(" {} {}", ops[(x >> 33) as usize % 4], vars[(x >> 40) as usize % 4]); }
    vec![
        c("tiny", "x * 2 + 1", &["x"], &[F(3.5)], &[F(4.25)], true),
        c("four", "(a + b) * c - d / 2", &["a", "b", "c", "d"], &[F(1.5), F(2.25), F(0.75), F(3.5)], &[F(4.0), F(1.25), F(2.5), F(0.5)], true),
        c("hypot", "SQRT(x^2 + y^2)", &["x", "y"], &[F(3.0), F(4.0)], &[F(5.0), F(12.0)], true),
        c("long", &long, &["a", "b", "c", "d"], &[F(1.5), F(2.25), F(0.75), F(3.5)], &[F(4.0), F(1.25), F(2.5), F(0.5)], true),
        c("ints", "price * qty + 5", &["price", "qty"], &[I(12), I(3)], &[I(8), I(2)], true),
        c("cmp", "age >= 18", &["age"], &[I(21)], &[I(12)], false),
        c("rule", "age >= 18 && country == \"AU\"", &["age", "country"], &[I(21), S("AU")], &[I(33), S("NZ")], false),
        c("roles", "role == \"admin\" || role == \"editor\" || role == \"owner\"", &["role"], &[S("editor")], &[S("viewer")], false),
    ]
}

type Run<'a> = Box<dyn FnMut(usize) -> f64 + 'a>;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let all = cases();
    let case = all.iter().find(|c| c.name == a[2]).expect("case");
    let n: Option<usize> = a.get(4).map(|n| n.parse().unwrap());
    // The numbers as those crates take them that have no other values.
    let numbers: [[f64; 4]; 2] = std::array::from_fn(|i| std::array::from_fn(|k| match case.values[i].get(k) { Some(I(v)) => *v as f64, Some(F(v)) => *v, _ => 0.0 }));
    let sq = |s: &str| case.text.replace("SQRT", s);
    match a[1].as_str() {
        "quickexpr" => {
            use quickexpr::{Compiler, Value};
            let text = sq("math::sqrt");
            let make = || Compiler::new().names(case.names).compile(black_box(&text)).unwrap();
            let e = make();
            let get = |v: Value| match v { Value::Float(f) => f, Value::Int(i) => i as f64, Value::Boolean(b) => b as u8 as f64, _ => f64::NAN };
            let compile = &mut || { black_box(make()); };
            // The values are made for each evaluation, as a program would that has them as its own types.
            let float = |i: usize, k: usize| match case.values[i & 1][k] { F(f) => f, _ => 0.0 };
            let floats: [[f64; 4]; 2] = std::array::from_fn(|i| std::array::from_fn(|k| if k < case.names.len() { float(i, k) } else { 0.0 }));
            let int = |i: usize, k: usize| match case.values[i][k] { I(v) => v, _ => 0 };
            let text = |i: usize, k: usize| match case.values[i][k] { S(v) => v, _ => "" };
            match case.values[0][..] {
                [F(_)] => go(&a[3], n, compile, &mut |i| { let v = black_box(&floats[i & 1]); get(e.eval(&[Value::Float(v[0])]).unwrap()) }),
                [F(_), F(_)] => go(&a[3], n, compile, &mut |i| { let v = black_box(&floats[i & 1]); get(e.eval(&[Value::Float(v[0]), Value::Float(v[1])]).unwrap()) }),
                [F(_), F(_), F(_), F(_)] => go(&a[3], n, compile, &mut |i| {
                    let v = black_box(&floats[i & 1]);
                    get(e.eval(&[Value::Float(v[0]), Value::Float(v[1]), Value::Float(v[2]), Value::Float(v[3])]).unwrap())
                }),
                [I(_)] => { let v = [int(0, 0), int(1, 0)]; go(&a[3], n, compile, &mut |i| get(e.eval(&[Value::Int(black_box(v[i & 1]))]).unwrap())) }
                [I(_), I(_)] => {
                    let v = [[int(0, 0), int(0, 1)], [int(1, 0), int(1, 1)]];
                    go(&a[3], n, compile, &mut |i| { let v = black_box(&v[i & 1]); get(e.eval(&[Value::Int(v[0]), Value::Int(v[1])]).unwrap()) })
                }
                [I(_), S(_)] => {
                    let v = [(int(0, 0), text(0, 1)), (int(1, 0), text(1, 1))];
                    go(&a[3], n, compile, &mut |i| { let v = black_box(&v[i & 1]); get(e.eval(&[Value::Int(v.0), v.1.into()]).unwrap()) })
                }
                [S(_)] => { let v = [text(0, 0), text(1, 0)]; go(&a[3], n, compile, &mut |i| get(e.eval(&[black_box(v[i & 1]).into()]).unwrap())) }
                _ => unreachable!(),
            }
        }
        "quickexpr-map" => {
            use quickexpr::{Expr, Value, Variables};
            let text = sq("math::sqrt");
            let make = || Expr::new(black_box(&text)).unwrap();
            let e = make();
            let v = |v: V| match v { I(i) => Value::Int(i), F(f) => Value::Float(f), S(s) => Value::from(s) };
            let sources: [Variables; 2] = std::array::from_fn(|i| case.names.iter().zip(&case.values[i]).map(|(k, x)| (*k, v(*x))).collect());
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                match e.eval_with(black_box(&sources[i & 1])).unwrap() { Value::Float(f) => f, Value::Int(i) => i as f64, Value::Boolean(b) => b as u8 as f64, _ => f64::NAN }
            });
        }
        "quickexpr-floats" => {
            if !case.number { return println!("-"); }
            let text = sq("math::sqrt");
            let make = || quickexpr::Compiler::new().names(case.names).compile(black_box(&text)).unwrap();
            let e = make();
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| e.eval_floats(&black_box(&numbers[i & 1])[..case.names.len()]).unwrap());
        }
        // A thousand rows at a time: the time of one evaluation is that of so many.
        "quickexpr-columns" => {
            if !case.number { return println!("-"); }
            let text = sq("math::sqrt");
            let make = || quickexpr::Compiler::new().names(case.names).compile(black_box(&text)).unwrap();
            let e = make();
            let columns: Vec<Vec<f64>> = (0..case.names.len()).map(|slot| (0..1000).map(|row| numbers[row & 1][slot]).collect()).collect();
            let columns: Vec<&[f64]> = columns.iter().map(|column| &column[..]).collect();
            let mut results = vec![0.0; 1000];
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                e.eval_columns(black_box(&columns), black_box(&mut results)).unwrap();
                results[i & 1]
            });
        }
        "evalexpr" => {
            use evalexpr::*;
            let text = sq("math::sqrt");
            let make = || build_operator_tree(black_box(&text)).unwrap();
            let e = make();
            let v = |v: V| match v { I(i) => Value::Int(i), F(f) => Value::Float(f), S(s) => Value::from(s) };
            let mut ctx = HashMapContext::new();
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                for (k, x) in case.names.iter().zip(&case.values[i & 1]) { ctx.set_value(k.to_string(), v(black_box(*x))).unwrap(); }
                match e.eval_with_context(&ctx).unwrap() { Value::Float(f) => f, Value::Int(i) => i as f64, Value::Boolean(b) => b as u8 as f64, _ => f64::NAN }
            });
        }
        "fasteval" | "fasteval-unsafe" => {
            use fasteval::{Compiler, Evaler};
            if !case.number { return println!("-"); }
            let text = sq("sqrt").replace("sqrt(x^2 + y^2)", "(x^2 + y^2)^0.5");
            let parser = fasteval::Parser::new();
            if a[1] == "fasteval" {
                let mut slab = fasteval::Slab::new();
                let c = parser.parse(&text, &mut slab.ps).unwrap().from(&slab.ps).compile(&slab.ps, &mut slab.cs);
                go(&a[3], n, &mut || {
                    let mut slab = fasteval::Slab::new();
                    black_box(parser.parse(black_box(&text), &mut slab.ps).unwrap().from(&slab.ps).compile(&slab.ps, &mut slab.cs));
                }, &mut |i| {
                    let slots = black_box(&numbers[i & 1]);
                    let mut ns = |name: &str, _: Vec<f64>| -> Option<f64> { case.names.iter().position(|n| *n == name).map(|i| slots[i]) };
                    (|| -> Result<f64, fasteval::Error> { Ok(fasteval::eval_compiled!(c, &slab, &mut ns)) })().unwrap()
                });
            } else {
                let cells: [std::cell::Cell<f64>; 4] = Default::default();
                let mut slab = fasteval::Slab::new();
                for (k, name) in case.names.iter().enumerate() { unsafe { slab.ps.add_unsafe_var(name.to_string(), &*cells[k].as_ptr()) } }
                let c = parser.parse(&text, &mut slab.ps).unwrap().from(&slab.ps).compile(&slab.ps, &mut slab.cs);
                go(&a[3], n, &mut || {
                    let mut slab = fasteval::Slab::new();
                    for (k, name) in case.names.iter().enumerate() { unsafe { slab.ps.add_unsafe_var(name.to_string(), &*cells[k].as_ptr()) } }
                    black_box(parser.parse(black_box(&text), &mut slab.ps).unwrap().from(&slab.ps).compile(&slab.ps, &mut slab.cs));
                }, &mut |i| {
                    for (c, x) in cells.iter().zip(&black_box(&numbers[i & 1])[..case.names.len()]) { c.set(*x); }
                    (|| -> Result<f64, fasteval::Error> { Ok(fasteval::eval_compiled!(c, &slab, &mut fasteval::EmptyNamespace)) })().unwrap()
                });
            }
        }
        "meval" => {
            if !case.number { return println!("-"); }
            let text = sq("sqrt");
            let make = || black_box(&text).parse::<meval::Expr>().unwrap();
            let e = make();
            // Its fastest: a context that is a list of pairs would hash, so bind.
            let bound: Run = match case.names {
                [x] => { let g = e.bind(x).unwrap(); Box::new(move |i| g(black_box(&numbers[i & 1])[0])) }
                [x, y] => { let g = e.bind2(x, y).unwrap(); Box::new(move |i| { let v = black_box(&numbers[i & 1]); g(v[0], v[1]) }) }
                [x, y, z, w] => { let g = e.bind4(x, y, z, w).unwrap(); Box::new(move |i| { let v = black_box(&numbers[i & 1]); g(v[0], v[1], v[2], v[3]) }) }
                _ => unreachable!(),
            };
            let mut bound = bound;
            go(&a[3], n, &mut || { black_box(make()); }, &mut bound);
        }
        "exmex" => {
            use exmex::prelude::*;
            if !case.number { return println!("-"); }
            let text = sq("sqrt");
            let make = || exmex::parse::<f64>(black_box(&text)).unwrap();
            let e = make();
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                e.eval(&black_box(&numbers[i & 1])[..case.names.len()]).unwrap()
            });
        }
        "rhai" => {
            use rhai::{Dynamic, Engine, OptimizationLevel, Scope};
            let mut engine = Engine::new();
            engine.set_optimization_level(OptimizationLevel::Full);
            let text = if case.name == "hypot" { "sqrt(x*x + y*y)".to_string() } else { sq("sqrt") };
            let make = || engine.compile_expression(black_box(&text)).unwrap();
            let e = make();
            let v = |v: V| match v { I(i) => Dynamic::from_int(i), F(f) => Dynamic::from_float(f), S(s) => Dynamic::from(s) };
            let mut scope = Scope::new();
            for (k, x) in case.names.iter().zip(&case.values[0]) { scope.push_dynamic(*k, v(*x)); }
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                for (k, x) in case.names.iter().zip(&case.values[i & 1]) { scope.set_value(*k, v(black_box(*x))); }
                let d: Dynamic = engine.eval_ast_with_scope(&mut scope, &e).unwrap();
                d.as_float().or_else(|_| d.as_int().map(|i| i as f64)).or_else(|_| d.as_bool().map(|b| b as u8 as f64)).unwrap()
            });
        }
        "cel" => {
            use cel::{Context, Program, Value};
            if case.name == "hypot" { return println!("-"); }
            let text = case.text.replace(" 2", " 2.0").replace("+ 1", "+ 1.0");
            let make = || Program::compile(black_box(&text)).unwrap();
            let e = make();
            let v = |v: V| match v { I(i) => Value::Int(i), F(f) => Value::Float(f), S(s) => Value::String(s.to_string().into()) };
            let base = Context::default();
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                let mut ctx = base.new_inner_scope();
                for (k, x) in case.names.iter().zip(&case.values[i & 1]) { ctx.add_variable_from_value(*k, v(black_box(*x))); }
                match e.execute(&ctx).unwrap() { Value::Float(f) => f, Value::Int(i) => i as f64, Value::Bool(b) => b as u8 as f64, _ => f64::NAN }
            });
        }
        "zen" => {
            use zen_expression::{compile_expression, variable::Variable, vm::VM};
            let text = if case.name == "hypot" { "(x^2 + y^2)^0.5".to_string() } else { case.text.replace("&&", "and").replace("||", "or") };
            let make = || compile_expression(black_box(&text)).unwrap();
            let e = make();
            let _ = &e;
            let j = |v: V| match v { I(i) => serde_json::json!(i), F(f) => serde_json::json!(f), S(s) => serde_json::json!(s) };
            let ctxs: Vec<Variable> = case.values.iter().map(|vals| {
                let m: serde_json::Map<String, serde_json::Value> = case.names.iter().zip(vals).map(|(k, x)| (k.to_string(), j(*x))).collect();
                serde_json::Value::Object(m).into()
            }).collect();
            let mut vm = VM::new();
            // Its context is made beforehand, which the others do in the loop.
            go(&a[3], n, &mut || { black_box(make()); }, &mut |i| {
                match e.evaluate_with(ctxs[i & 1].clone(), &mut vm).unwrap() { Variable::Bool(b) => b as u8 as f64, Variable::Number(n) => { black_box(n); 0.0 } _ => f64::NAN }
            });
        }
        _ => panic!("engine"),
    }
}

fn go(what: &str, n: Option<usize>, compile: &mut dyn FnMut(), eval: &mut dyn FnMut(usize) -> f64) {
    if what == "answers" { return println!("{:?} {:?}", eval(0), eval(1)); }
    if what == "memory" {
        let (a, l) = (ALLOCS.load(Relaxed), LIVE.load(Relaxed)); PEAK.store(l, Relaxed);
        compile();
        println!("compile: {} allocations, peak {}", ALLOCS.load(Relaxed) - a, PEAK.load(Relaxed) - l);
        for i in 0..4 { eval(i); }
        let (a, l) = (ALLOCS.load(Relaxed), LIVE.load(Relaxed)); PEAK.store(l, Relaxed);
        eval(0);
        println!("eval: {} allocations, peak {}", ALLOCS.load(Relaxed) - a, PEAK.load(Relaxed) - l);
        return;
    }
    let mut f = |i: usize| if what == "compile" { compile() } else { black_box(eval(i)); };
    match n {
        Some(n) => (0..n).for_each(&mut f),
        None => {
            let mut k = 1;
            while { let t = Instant::now(); (0..k).for_each(&mut f); t.elapsed().as_micros() < 2000 } { k *= 2; }
            let mut times: Vec<f64> = (0..40).map(|_| { let t = Instant::now(); (0..k).for_each(&mut f); t.elapsed().as_nanos() as f64 / k as f64 }).collect();
            times.sort_by(f64::total_cmp);
            println!("{:.1}", times[times.len() / 2]);
        }
    }
}
