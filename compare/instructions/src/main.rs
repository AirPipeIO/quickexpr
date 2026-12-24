//! Compiles or evaluates one expression so many times, for a profiler. `run.sh` counts with it.
//!
//! ```text
//! instructions                                 the names of the expressions
//! instructions <case> compile|eval <times>
//! ```

use quickexpr::{Compiler, Expr, Value};
use std::hint::black_box;

/// The numbers of the benchmark in `../benches`, so that the same expressions come out.
struct Rng(u64);

impl Rng {
    fn pick<'a>(&mut self, all: &[&'a str]) -> &'a str {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        all[(self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize % all.len()]
    }

    fn arithmetic(&mut self, length: usize, operands: &[&str], operators: &[&str]) -> String {
        let spaces = [" ", "", "", "  "];
        let mut text = self.pick(operands).to_string();
        while text.len() < length {
            for part in [&spaces[..], operators, &spaces, operands] {
                text.push_str(self.pick(part));
            }
        }
        text
    }
}

/// A value as a program has it in its own types.
#[derive(Clone, Copy)]
enum One {
    Int(i64),
    Float(f64),
    Boolean(bool),
    Text(&'static str),
}

struct Case {
    name: &'static str,
    texts: Vec<String>,
    names: Vec<&'static str>,
    values: Vec<One>,
}

fn cases() -> Vec<Case> {
    use One::*;
    let mut rng = Rng(15 * 7919 + 1);
    let long = rng.arithmetic(520, &["a", "b", "c", "d"], &["+", "-", "*", "/"]);
    let numbers: Vec<String> = (1..=100).map(|number| number.to_string()).collect();
    let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
    let operators = ["+", "-", "*", "/", "%", "^"];
    let small: Vec<String> = (0..300).map(|_| rng.arithmetic(10, &numbers, &operators)).collect();
    let mut chain: String = small.join("; ").chars().take(3900).collect();
    chain.truncate(chain.rfind(';').unwrap_or_default());
    let deep = rng.arithmetic(3900, &numbers, &operators);

    let many = |name, texts, names: &[&'static str], values: &[One]| Case { name, texts, names: names.into(), values: values.into() };
    let one = |name, text: &str, names, values| many(name, vec![text.to_string()], names, values);
    vec![
        one("cmp", "age >= 18", &["age"], &[Int(21)]),
        one("eqs", "plan == \"pro\"", &["plan"], &[Text("pro")]),
        one("mul", "price * qty", &["price", "qty"], &[Float(12.5), Int(3)]),
        one("round", "round(price * 1.1 * 100) / 100", &["price"], &[Float(22.99)]),
        one("roles", "role == \"admin\" || role == \"editor\" && owner", &["role", "owner"], &[Text("editor"), Boolean(true)]),
        one("contains", "contains((\"free\", \"pro\", \"team\"), plan)", &["plan"], &[Text("team")]),
        one("lower", "str::to_lowercase(email) == \"ada@example.com\"", &["email"], &[Text("Ada@Example.com")]),
        one("total", "total = price * qty; total > 100 && total < 500", &["price", "qty"], &[Float(60.0), Int(2)]),
        one("long", &long, &["a", "b", "c", "d"], &[Float(1.5), Float(2.25), Float(0.75), Float(3.5)]),
        many("small300", small, &[], &[]),
        one("chain", &chain, &[], &[]),
        one("deep", &deep, &[], &[]),
        one("match", r#"str::regex_matches(email, "^[a-z0-9._-]+@[a-z0-9-]+[.][a-z.]+$")"#, &["email"], &[Text("ada@example.com")]),
        one("replace", r#"str::regex_replace(text, "[0-9]{4,}", "****")"#, &["text"], &[Text("card 4111111111111111, order 1042")]),
    ]
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let cases = cases();
    let [name, what, times] = &arguments[..] else {
        cases.iter().for_each(|case| println!("{}", case.name));
        return;
    };
    let case = cases.iter().find(|case| case.name == name).expect("the name of a case");
    let times = 0..times.parse().expect("a number");
    let compile = |text: &String| Compiler::new().names(&case.names).compile(black_box(text)).unwrap();
    if what == "compile" {
        return times.for_each(|_| case.texts.iter().for_each(|text| drop(black_box(compile(text)))));
    }
    let exprs: Vec<Expr> = case.texts.iter().map(compile).collect();
    // The values are made for each evaluation. Some of the expressions without variables are errors.
    let evaluate = |expr: &Expr| {
        let value = |slot: usize| match black_box(case.values[slot]) {
            One::Int(int) => Value::Int(int),
            One::Float(float) => Value::Float(float),
            One::Boolean(boolean) => Value::Boolean(boolean),
            One::Text(text) => text.into(),
        };
        match case.values.len() {
            0 => drop(black_box(expr.eval(&[]))),
            1 => drop(black_box(expr.eval(&[value(0)]))),
            2 => drop(black_box(expr.eval(&[value(0), value(1)]))),
            _ => drop(black_box(expr.eval(&[value(0), value(1), value(2), value(3)]))),
        }
    };
    times.for_each(|_| exprs.iter().for_each(evaluate));
}
