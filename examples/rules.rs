//! Rules from a settings file, each compiled once, over many orders and on several threads.

use quickexpr::{Compiler, Error, Expr, Value};
use std::time::Instant;

const RULES: &str = r#"
large order     : total > 500
new and foreign : account_days < 7 && country != "AU"
throwaway email : contains(("mailinator.com", "example.org"), email_domain)
odd hours       : hour < 5 || hour >= 23
"#;

struct Order {
    total: f64,
    country: &'static str,
    email_domain: &'static str,
    account_days: i64,
    hour: i64,
}

/// The names a rule may read, in the order `values` gives them.
const NAMES: [&str; 5] = ["total", "country", "email_domain", "account_days", "hour"];

impl Order {
    fn values(&self) -> [Value<'_>; 5] {
        [self.total.into(), self.country.into(), self.email_domain.into(), self.account_days.into(), self.hour.into()]
    }
}

fn main() -> Result<(), Error> {
    let compiler = Compiler::new().names(&NAMES).read_only();
    let rules: Vec<(&str, Expr)> = RULES
        .lines()
        .filter_map(|line| line.split_once(" : "))
        .map(|(name, text)| Ok((name.trim(), compiler.compile(text)?)))
        .collect::<Result<_, Error>>()?;

    let orders: Vec<Order> = (0..200_000)
        .map(|i: i64| Order {
            total: (i * 7919 % 60_000) as f64 / 100.0,
            country: ["AU", "NZ", "DE"][i as usize % 3],
            email_domain: ["example.com", "mailinator.com", "example.net", "example.edu"][i as usize % 4],
            account_days: i % 400,
            hour: i % 24,
        })
        .collect();

    let start = Instant::now();
    let threads = 4;
    let counts = std::thread::scope(|scope| {
        let work: Vec<_> = orders
            .chunks(orders.len().div_ceil(threads))
            .map(|orders| {
                let rules = &rules;
                scope.spawn(move || -> Result<Vec<usize>, Error> {
                    let mut counts = vec![0; rules.len()];
                    for order in orders {
                        let values = order.values();
                        for ((_, rule), count) in rules.iter().zip(&mut counts) {
                            *count += usize::from(rule.eval_bool(&values)?);
                        }
                    }
                    Ok(counts)
                })
            })
            .collect();
        work.into_iter().map(|thread| thread.join().expect("no rule panics")).collect::<Result<Vec<_>, Error>>()
    })?;
    let took = start.elapsed();

    for (i, (name, _)) in rules.iter().enumerate() {
        println!("{name:16} {:6} orders", counts.iter().map(|c| c[i]).sum::<usize>());
    }
    println!("{} evaluations on {threads} threads in {took:.1?}", orders.len() * rules.len());
    Ok(())
}
