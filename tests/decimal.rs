//! `Compiler::decimal` against sums done on paper: integers and strings.

#[path = "common/times.rs"]
mod times;

use quickexpr::{Compiler, Value};
use times::times;

const DECIMAL: Compiler = Compiler::new().decimal().names(&["a", "b"]);

/// xorshift64*
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n
    }
    /// A number of up to so many digits, with some of them after the point.
    fn decimal(&mut self, digits: u32, places: u32) -> (i128, u32) {
        let digits = 1 + self.below(digits.into()) as u32;
        let n = 1 + self.below(10u64.pow(digits) - 1) as i128;
        (if self.below(3) == 0 { -n } else { n }, self.below(u64::from(places) + 1) as u32)
    }
}

/// The float nearest to `n / 10^places`, from Rust's own reading of text.
fn read(n: i128, places: u32) -> f64 {
    format!("{n}e-{places}").parse().unwrap()
}

/// The quotient to 100 digits after the point, and a last one that says whether there are more.
fn quotient(a: i128, b: i128) -> f64 {
    let sign = if (a < 0) == (b < 0) { "" } else { "-" };
    let (a, b) = (a.unsigned_abs(), b.unsigned_abs());
    let (mut text, mut rest) = (format!("{sign}{}.", a / b), a % b);
    for _ in 0..100 {
        text += &(rest * 10 / b).to_string();
        rest = rest * 10 % b;
    }
    text += if rest == 0 { "0" } else { "1" };
    text.parse().unwrap()
}

#[test]
fn as_on_paper() {
    let operators = ["+", "-", "*", "/", "%"].map(|o| (o, DECIMAL.compile(&format!("a {o} b")).unwrap()));
    let times = times(20_000, 300_000);
    let mut rng = Rng(20_261_224);
    for turn in 0..times {
        // Prices and rates, and then anything up to the limits.
        let (digits, places) = if turn % 2 == 0 { (6, 4) } else { (15, 18) };
        let ((a, i), (b, k)) = (rng.decimal(digits, places), rng.decimal(digits, places));
        let most = i.max(k);
        let (wide_a, wide_b) = (a * 10i128.pow(most - i), b * 10i128.pow(most - k));
        for (operator, expr) in &operators {
            let want = match *operator {
                "+" => read(wide_a + wide_b, most),
                "-" => read(wide_a - wide_b, most),
                "*" => read(a * b, i + k),
                "/" => quotient(wide_a, wide_b),
                _ => read(wide_a % wide_b, most),
            };
            let slots = [read(a, i), read(b, k)];
            let text = format!("{a}e-{i} {operator} {b}e-{k}");
            assert_eq!(expr.eval(&slots.map(Value::Float)), Ok(Value::Float(want)), "{text}");
            assert_eq!(expr.eval_floats(&slots), Ok(want), "{text}, floats");
        }
    }
}

#[test]
fn powers() {
    let expr = DECIMAL.compile("a ^ b").unwrap();
    for (base, exponent, want) in [
        (1.1, 2.0, 1.21),
        (1.1, 3.0, 1.331),
        (-0.3, 3.0, -0.027),
        (0.1, -1.0, 10.0),
        (0.1, 3.0, 0.001),
        (1.05, 10.0, 1.6288946267774414),
        (0.7, -2.0, 1.0 / 0.49),
        (2.0, 0.5, 2f64.sqrt()),
        (0.0, -1.0, f64::INFINITY),
        (1.5, 1e300, f64::INFINITY),
        (1.5, 0.0, 1.0),
    ] {
        assert_eq!(expr.eval_floats(&[base, exponent]), Ok(want), "{base} ^ {exponent}");
        assert_eq!(expr.eval(&[base.into(), exponent.into()]), Ok(want.into()), "{base} ^ {exponent}");
    }
}

/// What is no decimal number of up to 15 digits is calculated with as without the setting.
#[test]
fn other_floats_are_as_before() {
    let odd = [
        0.0,
        -0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        1e-30,
        1e300,
        1.0 / 3.0,
        std::f64::consts::PI,
        1234567890.1234567,
        9007199254740993.0,
    ];
    for operator in ["+", "-", "*", "/", "%"] {
        let text = format!("a {operator} b");
        let (with, without) = (DECIMAL.compile(&text).unwrap(), Compiler::new().names(&["a", "b"]).compile(&text).unwrap());
        for a in odd {
            for b in odd {
                let bits = [&with, &without].map(|expr| expr.eval_floats(&[a, b]).unwrap());
                // `nan` has more than one form.
                assert!(bits[0].to_bits() == bits[1].to_bits() || bits.iter().all(|f| f.is_nan()), "{a} {operator} {b}: {bits:?}");
            }
        }
    }
}

#[test]
fn everything_else_stays() {
    let eval = |text: &str| {
        Compiler::new().decimal().compile(text).and_then(|expr| expr.eval(&[]).map(Value::into_owned)).map_err(|e| e.to_string())
    };
    for (text, want) in [
        ("1 / 4", Value::Int(0)),
        ("7 % 4", Value::Int(3)),
        ("2 ^ 10", Value::Float(1024.0)),
        ("0.1 + 0.2 == 0.3", true.into()),
        ("0.3 - 0.1 == 0.2 && 1.1 * 3 == 3.3 && 0.3 / 0.1 == 3.0 && 0.3 % 0.1 == 0.0", true.into()),
        ("x = 0.1; x += 0.2; x *= 3; x", Value::Float(0.9)),
        ("(\"x\" + \"y\") = 0.1; xy += 0.2; xy", Value::Float(0.3)),
        ("\"a\" + \"b\"", "ab".into()),
        ("0.1 + 1", Value::Float(1.1)),
    ] {
        assert_eq!(eval(text), Ok(want), "{text}");
    }
    let plain =
        |text: &str| Compiler::new().compile(text).and_then(|expr| expr.eval(&[]).map(Value::into_owned)).map_err(|e| e.to_string());
    for text in ["1 / 0", "1 % 0", "\"a\" + 1", "\"a\" * 2", "true - 1", "2 ^ \"a\"", "9223372036854775807 + 1", "()+1.5"] {
        assert_eq!(eval(text), plain(text), "{text}");
        assert!(eval(text).is_err(), "{text}");
    }
    let divided = DECIMAL.float_division().compile("a / b").unwrap();
    assert_eq!(divided.eval(&[1.into(), 4.into()]), Ok(0.25.into()));
    assert_eq!(divided.eval(&[0.3.into(), 0.1.into()]), Ok(3.0.into()));
}
