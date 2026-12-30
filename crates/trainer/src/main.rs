//! Teaches dragons to fly. Thousands of them try at once, and what went well is done more often.
//!
//! ```text
//! RUSTFLAGS="-C target-cpu=native" cargo run --release -p trainer -- learn 20   # goes on for 20 minutes
//! cargo run --release -p trainer -- exam                                       # prints how well they fly
//! ```
//!
//! It needs no graphics card. The result is `assets/data/flight.mind`. Whoever changes the body, the
//! muscles or the air in the `flight` crate has to let them learn again, but they build on what they know.

mod exam;
mod learn;
mod school;

use std::path::Path;

const RESULT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data/flight.mind");
/// All that is needed to go on learning. Without it they start as beginners.
const PROGRESS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/progress.bin");

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize| words.get(i).map_or("", String::as_str);
    match word(0) {
        "learn" => {
            let minutes: f32 = word(1).parse().unwrap_or(20.0);
            let progress = words.get(2).map_or(PROGRESS, String::as_str);
            let result = words.get(3).map_or(RESULT, String::as_str);
            learn::learn(minutes, Path::new(progress), Path::new(result));
        }
        "exam" => {
            let file = words.get(1).map_or(RESULT, String::as_str);
            let mind = std::fs::read(file).ok().and_then(|bytes| flight::Mind::read(&bytes)).expect("no mind to test");
            exam::exam(&mind);
        }
        _ => eprintln!("trainer learn [minutes] [progress file] [mind file] | trainer exam [mind file]"),
    }
}
