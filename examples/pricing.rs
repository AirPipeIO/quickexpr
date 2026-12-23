//! A price list where each product has its own formula.

use quickexpr::{Compiler, Error, Value};

const PRODUCTS: [(&str, &str); 3] = [
    ("sticker", "0.35 * qty"),
    // Cheaper by the box, but never under the minimum.
    ("poster", "each = if(qty >= 100, 1.80, 2.40); max(each * qty, 12.0)"),
    // By the square metre, with a fee for setting up.
    ("banner", "area = width * height / 10000; 25 + area * 38.5 * qty"),
];

fn main() -> Result<(), Error> {
    let names = ["qty", "width", "height"];
    println!("{:8} {:>5} {:>10}", "product", "qty", "price");
    for (product, formula) in PRODUCTS {
        // Rounded to cents, whatever the formula. The new line ends a comment, should it have one.
        let price = Compiler::new().names(&names).compile(&format!("price = ({formula}\n); round(price * 100) / 100"))?;
        for qty in [1, 10, 250] {
            let values = [Value::Int(qty), Value::Float(120.0), Value::Float(80.0)];
            println!("{product:8} {qty:5} {:10.2}", price.eval(&values)?.as_number()?);
        }
    }
    Ok(())
}
