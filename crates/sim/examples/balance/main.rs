//! Plays the simulation without a window and measures how well the game is balanced, against targets from the ontology.
//!
//! ```text
//! cargo run --release -p sim --example balance -- <assets> [part of a name]
//! ```
//!
//! Simple players hunt, toast, burn, fly and dive with dragons of all ages, from many sides and at several herds. The
//! median of all tries counts, and the worst one is only there to see. It ends with an error if a target in
//! `ontology/data/tools.jsonld` is missed. The game is what it is: never bend a target to it without saying why.

mod measures;
#[path = "../../tests/pastures/mod.rs"]
mod pastures;
mod play;
mod targets;

use std::error::Error;
use std::path::Path;

use measures::{MEASURED, Value, less_is_better};
use play::World;
use targets::ToolDefinitions;

/// The middle one, or the mean of the two in the middle.
fn median(sorted: &[f32]) -> f32 {
    let half = sorted.len() / 2;
    if sorted.len() % 2 == 1 { sorted[half] } else { (sorted[half - 1] + sorted[half]) / 2.0 }
}

fn shown(value: f32) -> String {
    // What never happened within its time took forever.
    if value.is_infinite() { "never".into() } else { format!("{value:.2}") }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (assets, part) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [assets] => (assets, String::new()),
        [assets, part] => (assets, part.to_lowercase()),
        _ => return Err("balance <assets> [part of a name]".into()),
    };
    let tools = ToolDefinitions::read(&Path::new(assets).join("data"))?;
    let world = World::read(Path::new(assets), &tools)?;
    let targets = tools.balance_targets;
    let wanted = |name: String| name.to_lowercase().contains(&part);

    let runs = MEASURED.iter().filter(|(names, _)| names.iter().any(|name| wanted(format!("{name:?}"))));
    let mut values: Vec<Value> = std::thread::scope(|scope| {
        let runs: Vec<_> = runs.map(|(_, measure)| scope.spawn(|| measure(&world))).collect();
        runs.into_iter().flat_map(|run| run.join().expect("a measure panicked")).collect()
    });
    values.retain(|value| wanted(format!("{:?}", value.measure)));
    values.sort_by_key(|value| (value.measure, value.age));

    println!("{:<20} {:<10} {:>9} {:>9}  {:<20} ok", "measure", "age", "median", "worst", "target");
    let mut problems = Vec::new();
    if values.is_empty() {
        problems.push(format!("no measure has \"{part}\" in its name"));
    }
    // A target that nothing measures would look as if it were met.
    let measured: Vec<_> = values.iter().map(|value| (value.measure, value.age)).collect();
    let missing = targets.iter().filter(|one| wanted(format!("{:?}", one.measure)) && !measured.contains(&(one.measure, one.age)));
    problems.extend(missing.map(|one| format!("nothing measures {:?} for {:?}", one.measure, one.age)));
    for Value { measure, age, mut tries } in values {
        tries.sort_by(f32::total_cmp);
        let (value, worst) = (median(&tries), if less_is_better(measure) { tries[tries.len() - 1] } else { tries[0] });
        let name = age.map_or("-".into(), |age| format!("{age:?}"));
        let mut found = targets.iter().filter(|target| (target.measure, target.age) == (measure, age));
        let (said, ok) = match (found.next(), found.next()) {
            (Some(target), None) => {
                let ok = (target.least..=target.most).contains(&value);
                if !ok {
                    problems.push(format!("{measure:?} {name} is {}, and the target says: {}", shown(value), target.why));
                }
                (format!("{} to {}", target.least, target.most), ok)
            }
            (one, _) => {
                let count = if one.is_some() { "more than one target" } else { "no target" };
                problems.push(format!("{measure:?} {name} has {count}"));
                (count.into(), false)
            }
        };
        println!(
            "{:<20} {name:<10} {:>9} {:>9}  {said:<20} {}",
            format!("{measure:?}"),
            shown(value),
            shown(worst),
            if ok { "yes" } else { "NO" }
        );
    }
    if problems.is_empty() { Ok(()) } else { Err(format!("{} targets missed\n  {}", problems.len(), problems.join("\n  ")).into()) }
}
