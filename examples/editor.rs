//! What an editor of rules needs: every mistake it can find before a rule is saved, and where it is.

use quickexpr::{Compiler, Function, Value};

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
        println!("{}\n", rules.compile(text).expect_err("each of these is wrong").show(text));
    }

    println!("Found when it is evaluated:\n");
    let values = ["sofa".into(), Value::Float(12.5), Value::Int(4)];
    for text in ["qty > 1 && stock(product) >= qty", "[0.05, 0.1][qty] * price", "price > 10 && product > 5"] {
        let result = rules.compile(text).and_then(|rule| rule.eval(&values).map(Value::into_owned));
        println!("{}\n", result.expect_err("each of these fails").show(text));
    }

    let text = "if(qty == 0, 0, price / qty)";
    println!("Nothing wrong: {text} is {}", rules.compile(text).unwrap().eval(&values).unwrap());
}
