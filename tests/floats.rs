//! `Expr::eval_floats` gives what `Expr::eval` gives, and `Expr::eval_columns` gives that for each row.

#[path = "common/times.rs"]
mod times;

use quickexpr::{Compiler, Error, Value};
use times::times;

const NAMES: [&str; 4] = ["a", "b", "c", "d"];

/// Random numbers, the same each time.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as usize % n
    }

    fn one<'t>(&mut self, of: &[&'t str]) -> &'t str {
        of[self.below(of.len())]
    }

    fn number(&mut self, depth: usize) -> String {
        if depth == 0 {
            return match self.below(3) {
                0 => self.one(&["0", "1", "2", "3", "7", "0.5", "2.0", "1e3", "9007199254740993", "0.1"]).into(),
                _ => self.one(&NAMES).into(),
            };
        }
        let (d, e) = (self.below(depth), self.below(depth));
        match self.below(14) {
            0 => format!("-{}", self.number(d)),
            1 => {
                format!("{}({})", self.one(&["floor", "round", "ceil", "math::sqrt", "math::abs", "math::sin", "math::ln"]), self.number(d))
            }
            2 => format!("{}({}, {})", self.one(&["min", "max", "math::pow", "math::hypot"]), self.number(d), self.number(e)),
            3 => format!("if({}, {}, {})", self.boolean(d), self.number(e), self.number(d)),
            4 => format!("({})", self.number(d)),
            _ => format!("({} {} {})", self.number(d), self.one(&["+", "-", "*", "/", "%", "^", "+", "-", "*", "/"]), self.number(e)),
        }
    }

    fn boolean(&mut self, depth: usize) -> String {
        if depth == 0 {
            return format!("{} {} {}", self.number(0), self.one(&["<", ">", "<=", ">=", "==", "!="]), self.number(0));
        }
        let (d, e) = (self.below(depth), self.below(depth));
        match self.below(4) {
            0 => format!("!({})", self.boolean(d)),
            1 => format!("math::is_nan({})", self.number(d)),
            _ => format!("({} {} {})", self.boolean(d), self.one(&["&&", "||"]), self.boolean(e)),
        }
    }

    /// Some assignments and a number.
    fn chain(&mut self) -> String {
        let mut text = String::new();
        for _ in 0..self.below(4) {
            text += &match self.below(3) {
                0 => format!("x = {}; ", self.number(2)),
                1 => format!("{} {} {}; ", self.one(&NAMES), self.one(&["=", "+=", "*="]), self.number(2)),
                _ => format!("if({}, a = {}, b = {}); ", self.boolean(1), self.number(1), self.number(1)),
            };
        }
        text + &self.number(4)
    }
}

/// The two agree, which includes the kind of an error. Numbers are compared bit by bit but for `nan`.
fn check(text: &str, slots: &[f64]) -> bool {
    let Ok(expr) = Compiler::new().names(&NAMES).compile(text) else { return false };
    let values: Vec<Value> = slots.iter().map(|v| Value::Float(*v)).collect();
    let expected = expr.eval(&values).and_then(|value| value.as_number());
    let same = match (expr.eval_floats(slots), &expected) {
        (Ok(a), Ok(b)) => a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
        // By their text, since an error may have a `nan` in it.
        (Err(a), Err(b)) => format!("{a:?}") == format!("{b:?}"),
        _ => false,
    };
    assert!(same, "{text} with {slots:?}: {:?} instead of {expected:?}", expr.eval_floats(slots));
    expected.is_ok()
}

#[test]
fn floats_give_what_values_give() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let numbers = [0.0, -0.0, 1.0, -1.0, 2.5, 0.1, 3.0, 1e300, -1e300, 1e-300, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 7.75];
    let count = times(20_000, 400_000);
    let mut good = 0;
    for _ in 0..count {
        let text = random.chain();
        let slots = [(); 4].map(|()| numbers[random.below(numbers.len())]);
        good += check(&text, &slots) as usize;
    }
    assert!(good > count / 3, "only {good} of {count} give a number");
}

/// The same bit by bit, but for `nan`, and errors by their text.
fn same<T>(a: &Result<T, Error>, b: &Result<T, Error>, numbers: impl Fn(&T) -> Vec<f64>) -> bool {
    match (a, b) {
        (Ok(a), Ok(b)) => numbers(a).iter().zip(numbers(b)).all(|(a, b)| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()),
        (Err(a), Err(b)) => format!("{a:?}") == format!("{b:?}"),
        _ => false,
    }
}

#[test]
fn columns_give_what_each_row_gives() {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let numbers = [0.0, -0.0, 1.0, -1.0, 2.5, 0.1, 3.0, 1e300, -1e300, 1e-300, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 7.75];
    let count = times(4_000, 60_000);
    let plain = Compiler::new().names(&NAMES);
    let mut good = 0;
    for turn in 0..count {
        let text = random.chain();
        let compiler = [plain, plain.short_circuit(), plain.decimal(), plain.float_division()][turn % 4];
        let Ok(expr) = compiler.compile(&text) else { continue };
        let rows = [0, 1, 3, 63, 64, 65, 200][random.below(7)];
        let columns = NAMES.map(|_| (0..rows).map(|_| numbers[random.below(numbers.len())]).collect::<Vec<_>>());
        let expected: Result<Vec<f64>, Error> =
            (0..rows).map(|row| expr.eval_floats(&columns.each_ref().map(|column| column[row]))).collect();
        let mut results = vec![9.0; rows];
        let given = expr.eval_columns(&columns.each_ref().map(|column| &column[..]), &mut results).map(|()| results);
        assert!(same(&given, &expected, Vec::clone), "{text} with {columns:?}: {given:?} instead of {expected:?}");
        good += usize::from(given.is_ok());
    }
    assert!(good > count / 4, "only {good} of {count} give numbers");
}

#[test]
fn columns_have_to_be_there() {
    let expr = Compiler::new().names(&NAMES).compile("a + c").unwrap();
    let column = [1.0, 2.0, 3.0];
    let mut results = [0.0; 3];
    assert_eq!(expr.eval_columns(&[&column, &column], &mut results), Err(Error::MissingSlot(2)));
    let error = expr.eval_columns(&[&column, &column, &column[..2]], &mut results).unwrap_err();
    assert_eq!(error, Error::ColumnLength { slot: 2, expected: 3, actual: 2 });
    assert_eq!(error.to_string(), "the column for slot 2 has 2 values where 3 were expected");
    // One that is not read can be empty.
    assert_eq!(expr.eval_columns(&[&column, &[], &column], &mut results), Ok(()));
    assert_eq!(results, [2.0, 4.0, 6.0]);
    // The same where each row is evaluated by itself.
    let quick = Compiler::new().names(&NAMES).short_circuit().compile("if(a > 1, a + c, 0.5)").unwrap();
    assert_eq!(quick.eval_columns(&[&column, &[], &column], &mut results), Ok(()));
    assert_eq!(results, [0.5, 4.0, 6.0]);
    let none = Compiler::new().compile("1 + 2").unwrap();
    assert_eq!(none.eval_columns(&[], &mut results), Ok(()));
    assert_eq!(results, [3.0; 3]);
}

#[test]
fn what_floats_cannot_do_is_done_with_values() {
    let slots = [3.0, 4.0, 5.0, 6.0];
    for text in
        ["len(\"abc\") + a", "contains((1.0, 3.0), a)", "a == 3", "a", "\"text\"", "()", "a; ", "if(a == 3.0, \"x\", 1)", "x = 1; x = a"]
    {
        check(text, &slots);
    }
    let expr = Compiler::new().names(&NAMES).compile("a + d").unwrap();
    assert_eq!(expr.eval_floats(&slots), Ok(9.0));
    assert_eq!(expr.eval_floats(&slots[..2]), Err(Error::MissingSlot(3)));
    assert!(Compiler::new().names(&NAMES).compile("a > b").unwrap().eval_floats(&slots).is_err());
}

#[test]
fn many_registers() {
    // More slots and constants than are kept on the stack.
    let names: Vec<String> = (0..200).map(|n| format!("v{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let slots: Vec<f64> = (0..200).map(|n| n as f64 / 4.0).collect();
    for n in [3, 7, 12, 30, 60, 200] {
        let sum: Vec<String> = (0..n).map(|n| format!("v{n} * {n}.5")).collect();
        let text = sum.join(" + ");
        let expr = Compiler::new().names(&names).max_operators(10_000).compile(&text).unwrap();
        let expected: f64 = (0..n).map(|n| n as f64 / 4.0 * (n as f64 + 0.5)).sum();
        assert_eq!(expr.eval_floats(&slots), Ok(expected), "{n}");
    }
}

#[test]
fn a_square_is_what_powf_gives() {
    let mut random = Random(42);
    let expr = Compiler::new().names(&NAMES).compile("a ^ 2").unwrap();
    let count = times(200_000, 20_000_000);
    for _ in 0..count {
        let bits = (0..4).fold(0, |bits, _| bits << 16 | random.below(1 << 16) as u64);
        // Any float, and one between 1 and 4.
        for x in [f64::from_bits(bits), f64::from_bits(bits >> 11 | 0x3ff << 52), f64::from_bits(bits >> 11 | 0x400 << 52)] {
            let square = expr.eval_floats(&[x]).unwrap();
            assert!(square.to_bits() == x.powf(2.0).to_bits() || x.is_nan(), "{x:?} gives {square:?}, not {:?}", x.powf(2.0));
        }
    }
}
