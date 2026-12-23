//! What expressions that ask for too much get: an error, soon, on a thread with a small stack.

use quickexpr::Expr;
use std::time::Instant;

fn main() {
    let hostile = [
        ("100,000 brackets", "(".repeat(100_000) + "1" + &")".repeat(100_000)),
        ("100,000 minus signs", "-".repeat(100_000) + "1"),
        ("a name of a million characters", "x".repeat(1_000_000)),
        ("a string doubled 60 times", format!("a = \"0123456789\"; {}len(a)", "a += a; ".repeat(60))),
        ("a list doubled 60 times", format!("a = (1, 2); {}len(a)", "a = (a, a); ".repeat(60))),
        ("half of a character", "str::substring(\"é\", 0, 1)".to_string()),
        ("the smallest integer divided by -1", "(-9223372036854775807 - 1) / -1".to_string()),
    ];
    let small_stack = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        for (name, text) in hostile {
            let start = Instant::now();
            let error = Expr::new(&text).and_then(|e| e.eval(&[]).map(|v| v.into_owned())).unwrap_err();
            println!("{name}: {error} ({:.1?})", start.elapsed());
        }
    });
    small_stack.expect("a thread starts").join().expect("nothing panics");
}
