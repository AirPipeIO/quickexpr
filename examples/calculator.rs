//! A calculator: `cargo run --example calculator -- "2 + 3"`, or without an expression to be asked for one after
//! the other. What one assigns is there for the next.

use quickexpr::{Compiler, Error, Value, Variables};
use std::io::{stdin, stdout, BufRead, Write};

const CONSTANTS: [(&str, Value<'static>); 2] =
    [("pi", Value::Float(std::f64::consts::PI)), ("e", Value::Float(std::f64::consts::E))];
const CALCULATOR: Compiler =
    Compiler::new().constants(&CONSTANTS).short_names().float_division().decimal().rust_numbers().untyped_variables().locate_errors();

/// The answer as text, or the mistake with a mark under it.
fn answer(text: &str, variables: &mut Variables) -> Result<String, String> {
    let evaluate = |variables| CALCULATOR.compile(text)?.eval_mut(variables).map(Value::into_owned);
    match evaluate(variables) {
        Ok(value) => {
            let answer = value.to_text().into_owned();
            // The last answer, as calculators have it.
            variables.insert("ans", value);
            Ok(answer)
        }
        Err(error) => Err(Error::show(&error, text).to_string()),
    }
}

fn main() -> std::io::Result<()> {
    let mut variables = Variables::new();
    let text = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if !text.is_empty() {
        match answer(&text, &mut variables) {
            Ok(answer) => println!("{answer}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let mut lines = stdin().lock().lines();
    loop {
        print!("> ");
        stdout().flush()?;
        let Some(line) = lines.next() else { break };
        match answer(&line?, &mut variables) {
            Ok(answer) => println!("{answer}"),
            Err(error) => println!("{error}"),
        }
    }
    println!();
    Ok(())
}
