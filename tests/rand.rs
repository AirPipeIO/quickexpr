//! The function of the `rand` feature. The first two tests are evalexpr 11.3.1's own
//! (`tests/rand.rs`, MIT licence, see `evalexpr_11_3_1/LICENSE`).
#![cfg(feature = "rand")]

use quickexpr::{Expr, Value};

fn eval(text: &str) -> Result<Value<'static>, quickexpr::Error> {
    Expr::new(text)?.eval(&[]).map(Value::into_owned)
}

#[test]
fn random() {
    for _ in 0..100 {
        for text in ["random() != random()", "0 <= random()", "random() <= 1"] {
            assert_eq!(eval(text), Ok(Value::Boolean(true)), "{text}");
        }
    }
}

#[test]
fn random_errors() {
    assert_eq!(eval("random(9)").unwrap_err().to_string(), "Expected a Value::Empty, but got Int(9).");
    assert!(eval("random(\"a\", \"b\")").is_err());
}

/// One compiled expression gives a new number each time: it is not worked out when compiled.
#[test]
fn a_new_number_at_each_evaluation() {
    for text in ["random()", "random ()", "random() * 100", "if(true, random(), 0)", "a = random(); a"] {
        let e = Expr::new(text).unwrap();
        let mut seen: Vec<f64> = (0..100).map(|_| e.eval(&[]).unwrap().as_float().unwrap()).collect();
        seen.sort_by(f64::total_cmp);
        seen.dedup();
        assert_eq!(seen.len(), 100, "{text}");
    }
}

#[test]
fn spread_over_zero_to_one() {
    let e = Expr::new("floor(random() * 10)").unwrap();
    let mut counts = [0; 10];
    for _ in 0..100_000 {
        counts[e.eval(&[]).unwrap().as_float().unwrap() as usize] += 1;
    }
    // Each within a tenth of its share: about ten standard deviations.
    assert!(counts.iter().all(|n| (9_000..11_000).contains(n)), "{counts:?}");
}
