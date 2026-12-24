//! How many cases a test with random ones takes.

/// So many in a debug and in a release build. `TIMES=0.05 cargo test` takes a twentieth of them, for a machine that is
/// emulated, and `TIMES=50` more.
pub fn times(debug: usize, release: usize) -> usize {
    let times = if cfg!(debug_assertions) { debug } else { release };
    std::env::var("TIMES").map_or(times, |part| (times as f64 * part.parse::<f64>().unwrap()) as usize)
}
