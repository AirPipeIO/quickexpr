//! What an editor of rules needs: every mistake it can find before a rule is saved, and where it is.

use quickexpr::{Compiler, Error, Function, Value};

/// The line of the text that has the error, with a mark under the part it is about.
fn show(text: &str, error: Error) {
    let place = error.position().unwrap_or(0..0);
    let start = text[..place.start].rfind('\n').map_or(0, |newline| newline + 1);
    let line = text[start..].lines().next().unwrap_or("");
    let before = text[start..place.start].chars().count();
    let marked = text[place].lines().next().unwrap_or("").chars().count().max(1);
    println!("  {line}\n  {}{} {}\n", " ".repeat(before), "^".repeat(marked), error.without_position());
}

fn main() {
    let functions = [Function::new("stock", |product| match product.as_str()? {
        "lamp" => Ok(Value::Int(3)),
        _ => Err("no such product".into()),
    })];
    let rules = Compiler::new()
        .names(&["product", "price", "qty"])
        .functions(&functions)
        .float_division()
        .short_circuit()
        .square_brackets()
        .strict()
        .locate_errors();

    println!("Found before the rule is saved:\n");
    for text in [
        "price * qty > 100 && (qty < 10",
        "pirce * qty > 100",
        "price * qty > 1_000",
        "price * qty >",
        "price > \"10\" * 2",
        "discount = 0.1;\ntotal = price * qty;\ntotal * (1 - discont)",
    ] {
        show(text, rules.compile(text).expect_err("each of these is wrong"));
    }

    println!("Found when it is evaluated:\n");
    let values = ["sofa".into(), Value::Float(12.5), Value::Int(4)];
    for text in ["qty > 1 && stock(product) >= qty", "[0.05, 0.1][qty] * price", "price > 10 && product > 5"] {
        show(text, rules.compile(text).and_then(|rule| rule.eval(&values).map(Value::into_owned)).expect_err("each of these fails"));
    }

    let text = "if(qty == 0, 0, price / qty)";
    println!("Nothing wrong: {text} is {}", rules.compile(text).unwrap().eval(&values).unwrap());
}
