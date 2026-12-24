//! Floats on their own and in columns give what they give as values.
#![no_main]

use libfuzzer_sys::fuzz_target;
use quickexpr::{Error, Value};
use quickexpr_fuzz::compiler;

fuzz_target!(|input: (u32, Vec<[f64; 4]>, &str)| {
    let (bits, rows, text) = input;
    let Ok(expr) = compiler(bits).compile(text) else { return };
    let one = |row: &[f64; 4]| -> Result<f64, Error> {
        let values = row.map(Value::Float);
        let result = expr.eval(&values).and_then(|value| value.as_number());
        let floats = expr.eval_floats(row);
        assert_eq!(format!("{floats:?}"), format!("{result:?}"));
        floats
    };
    let each: Vec<_> = rows.iter().map(one).collect();
    let columns: [Vec<f64>; 4] = [0, 1, 2, 3].map(|slot| rows.iter().map(|row| row[slot]).collect());
    let mut results = vec![0.0; rows.len()];
    let all = expr.eval_columns(&columns.each_ref().map(Vec::as_slice), &mut results);
    assert_eq!(all.is_ok(), each.iter().all(Result::is_ok), "{all:?}, {each:?}");
    if all.is_ok() {
        for (row, one) in results.iter().zip(&each) {
            assert_eq!(format!("{:?}", Ok::<_, Error>(row)), format!("{one:?}"));
        }
    }
});
