//! ir <case> <eval|compile|once> <n>: every case of the README's tables, for callgrind
use quickexpr::{Compiler, Value};
use std::hint::black_box;
#[derive(Clone, Copy)] enum V { I(i64), F(f64), S(&'static str), B(bool) } use V::*;
struct Rng(u64);
impl Rng { fn below(&mut self, n: usize) -> usize { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize % n } fn pick<'a>(&mut self, x: &[&'a str]) -> &'a str { x[self.below(x.len())] } }
fn arithmetic(r: &mut Rng, len: usize, a: &[&str], o: &[&str]) -> String { let mut t = r.pick(a).to_string(); while t.len() < len { for p in [&[" ", "", "", "  "][..], o, &[" ", "", "", "  "], a] { t.push_str(r.pick(p)); } } t }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = Rng(15 * 7919 + 1);
    let long = arithmetic(&mut r, 520, &["a", "b", "c", "d"], &["+", "-", "*", "/"]);
    let nums: Vec<String> = (1..=100).map(|n| n.to_string()).collect(); let nums: Vec<&str> = nums.iter().map(|s| s.as_str()).collect();
    let ops = ["+", "-", "*", "/", "%", "^"];
    let small: Vec<String> = (0..300).map(|_| arithmetic(&mut r, 10, &nums, &ops)).collect();
    let chain: String = small.join("; ").chars().take(3900).collect(); let chain = chain[..chain.rfind(';').unwrap()].to_string();
    let deep = arithmetic(&mut r, 3900, &nums, &ops);
    let cases: Vec<(&str, Vec<String>, Vec<&str>, Vec<V>)> = vec![
        ("cmp", vec!["age >= 18".into()], vec!["age"], vec![I(21)]),
        ("eqs", vec!["plan == \"pro\"".into()], vec!["plan"], vec![S("pro")]),
        ("mul", vec!["price * qty".into()], vec!["price", "qty"], vec![F(12.5), I(3)]),
        ("round", vec!["round(price * 1.1 * 100) / 100".into()], vec!["price"], vec![F(22.99)]),
        ("roles", vec!["role == \"admin\" || role == \"editor\" && owner".into()], vec!["role", "owner"], vec![S("editor"), B(true)]),
        ("contains", vec!["contains((\"free\", \"pro\", \"team\"), plan)".into()], vec!["plan"], vec![S("team")]),
        ("lower", vec!["str::to_lowercase(email) == \"ada@example.com\"".into()], vec!["email"], vec![S("Ada@Example.com")]),
        ("total", vec!["total = price * qty; total > 100 && total < 500".into()], vec!["price", "qty"], vec![F(60.0), I(2)]),
        ("long", vec![long], vec!["a", "b", "c", "d"], vec![F(1.5), F(2.25), F(0.75), F(3.5)]),
        ("small300", small, vec![], vec![]),
        ("chain", vec![chain], vec![], vec![]),
        ("deep", vec![deep], vec![], vec![]),
        ("match", vec![r#"str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")"#.into()], vec!["email"], vec![S("ada@example.com")]),
        ("replace", vec![r#"str::regex_replace(text, "[0-9]{4,}", "****")"#.into()], vec!["text"], vec![S("card 4111111111111111, order 1042")]),
    ];
    if a.len() < 4 { for c in &cases { println!("{}", c.0); } return; }
    let c = cases.iter().find(|c| c.0 == a[1]).unwrap(); let n: usize = a[3].parse().unwrap();
    let v = |v: V| match v { I(i) => Value::Int(i), F(f) => Value::Float(f), S(s) => Value::from(s), B(b) => Value::Boolean(b) };
    let make = |t: &str| Compiler::new().names(&c.2).compile(black_box(t)).unwrap();
    match a[2].as_str() {
        "compile" => for _ in 0..n { for t in &c.1 { black_box(make(t)); } },
        "eval" => { let e: Vec<_> = c.1.iter().map(|t| make(t)).collect(); for _ in 0..n { for e in &e {
            match c.3.as_slice() { [] => { black_box(e.eval(&[]).ok()); } [x] => { black_box(e.eval(&[v(black_box(*x))]).unwrap()); } [x, y] => { black_box(e.eval(&[v(black_box(*x)), v(black_box(*y))]).unwrap()); }
              [x, y, z, w] => { black_box(e.eval(&[v(black_box(*x)), v(black_box(*y)), v(black_box(*z)), v(black_box(*w))]).unwrap()); } _ => unreachable!() } } } }
        _ => for _ in 0..n { for t in &c.1 { let e = make(t); let vals: Vec<Value> = c.3.iter().map(|x| v(*x)).collect(); black_box(e.eval(&vals).ok()); } },
    }
}
