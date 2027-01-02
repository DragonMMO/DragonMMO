//! The tune panel: changes numbers of the ontology while the game runs. F8 opens it. Which numbers there are, their ranges
//! and what they mean comes from the schema, through the generated `knobs.rs`. Nothing here is saved by itself: Enter
//! writes all changes to a file, and `uv run dragon-ontology apply` puts them into the data.

use std::fmt::Write;
use std::path::Path;

use defs::Definitions;
use render::{Line, Tile};

use super::knobs::GROUPS;
use crate::tuning::{Action, ClientDefinitions};

/// What the schema says about a field.
pub struct About {
    pub unit: &'static str,
    pub least: f64,
    pub most: f64,
    /// Whether it has no fractions, and whether Rust keeps it with 32 bits.
    pub whole: bool,
    pub short: bool,
    pub help: &'static str,
    /// What happens with more of it.
    pub more: &'static str,
}

/// A number that can change.
pub struct Knob {
    /// Where it is inside its entry, as in the data.
    pub field: &'static str,
    pub about: &'static About,
    pub get: fn(&Definitions, &ClientDefinitions) -> f64,
    pub set: fn(&mut Definitions, &mut ClientDefinitions, f64),
}

/// All numbers of one entry.
pub struct Group {
    pub entry: &'static str,
    pub knobs: &'static [Knob],
}

impl About {
    /// How far one press goes: a round number, about a hundredth of what there is.
    fn step(&self) -> f64 {
        if self.whole {
            return ((self.most - self.least) / 200.0).round().max(1.0);
        }
        let rough = (self.most - self.least).min(8.0 * self.most.abs().max(self.least.abs())) / 200.0;
        let ten = 10f64.powf(rough.log10().floor());
        [1.0, 2.0, 5.0].into_iter().map(|times| times * ten).rfind(|step| *step <= rough).unwrap_or(ten)
    }

    /// The number with as many digits as it needs.
    fn written(&self, value: f64) -> String {
        if self.unit == "yes or no" {
            return if value > 0.5 { "true" } else { "false" }.into();
        }
        if self.whole {
            return format!("{value:.0}");
        }
        let text = if self.short { format!("{}", value as f32) } else { format!("{value}") };
        if text.contains('.') { text } else { text + ".0" }
    }

    /// Some steps farther, on a multiple of the step, and never beyond the range of the schema.
    fn moved(&self, value: f64, steps: f64) -> f64 {
        let step = self.step();
        let digits = (-step.log10().floor()).max(0.0) as i32 + 1;
        let round = 10f64.powi(digits);
        (((value + steps * step) / step).round() * step * round).round().clamp(self.least * round, self.most * round) / round
    }
}

/// The panel, and the numbers as they are in the data.
pub struct Panel {
    pub open: bool,
    group: usize,
    knob: usize,
    before: (Definitions, ClientDefinitions),
}

impl Panel {
    /// The same place in the panel, with other numbers in the data.
    pub fn renewed(&self, game: &Definitions, client: &ClientDefinitions) -> Self {
        Self { before: (game.clone(), client.clone()), ..*self }
    }

    pub fn new(game: &Definitions, client: &ClientDefinitions) -> Self {
        Self { open: false, group: 0, knob: 0, before: (game.clone(), client.clone()) }
    }

    fn knob(&self) -> &'static Knob {
        &GROUPS[self.group].knobs[self.knob]
    }

    /// Does what a key means. Says whether a number has changed.
    pub fn act(&mut self, action: Action, fast: bool, game: &mut Definitions, client: &mut ClientDefinitions) -> bool {
        let (groups, knobs) = (GROUPS.len(), GROUPS[self.group].knobs.len());
        let knob = self.knob();
        match action {
            Action::TuneUp => self.knob = (self.knob + knobs - 1) % knobs,
            Action::TuneDown => self.knob = (self.knob + 1) % knobs,
            Action::TuneBefore => (self.group, self.knob) = ((self.group + groups - 1) % groups, 0),
            Action::TuneNext => (self.group, self.knob) = ((self.group + 1) % groups, 0),
            Action::TuneLess | Action::TuneMore => {
                let old = (knob.get)(game, client);
                let steps = if action == Action::TuneMore { 1.0 } else { -1.0 } * if fast { 10.0 } else { 1.0 };
                (knob.set)(game, client, knob.about.moved(old, steps));
                return (knob.get)(game, client) != old;
            }
            Action::TuneBack => {
                (knob.set)(game, client, (knob.get)(&self.before.0, &self.before.1));
                return true;
            }
            _ => {}
        }
        false
    }

    /// All numbers that are no longer as in the data: the entry, the field and the value.
    pub fn changes(&self, game: &Definitions, client: &ClientDefinitions) -> Vec<(&'static str, &'static str, String)> {
        let changed = |knob: &&Knob| (knob.get)(game, client) != (knob.get)(&self.before.0, &self.before.1);
        let all = GROUPS.iter().flat_map(|group| group.knobs.iter().filter(changed).map(move |knob| (group.entry, knob)));
        all.map(|(entry, knob)| (entry, knob.field, knob.about.written((knob.get)(game, client)))).collect()
    }

    /// Writes the changes to a file. Gives how many there are.
    pub fn export(&self, path: &Path, game: &Definitions, client: &ClientDefinitions) -> std::io::Result<usize> {
        let changes = self.changes(game, client);
        let mut text = String::from("{\"changes\": [");
        for (i, (entry, field, value)) in changes.iter().enumerate() {
            let comma = if i > 0 { "," } else { "" };
            write!(text, "{comma}\n  {{\"entry\": \"{entry}\", \"field\": \"{field}\", \"value\": {value}}}")
                .expect("text can always grow");
        }
        std::fs::write(path, text + "\n]}\n")?;
        Ok(changes.len())
    }

    /// For a picture of so many pixels.
    pub fn draw(&self, game: &Definitions, client: &ClientDefinitions, [width, height]: [f32; 2]) -> (Vec<Tile>, Vec<Line>) {
        const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
        const DIM: [f32; 4] = [0.62, 0.62, 0.60, 0.95];
        const AMBER: [f32; 4] = [1.0, 0.462, 0.027, 1.0];
        const ROWS: usize = 14;
        let size = (height / 62.0).max(13.0).round();
        let (wide, x) = ((46.0 * size).min(0.94 * width), size);
        let (group, chosen) = (&GROUPS[self.group], self.knob());
        let mut lines = Vec::new();
        let mut y = size;
        let mut add = |text: String, dx: f32, color: [f32; 4], down: f32| {
            lines.push(Line { at: [x + dx, y], size, color, middle: false, moves: false, text });
            y += down * size;
        };
        let changes = self.changes(game, client).len();
        add(format!("{}   {} of {}, {changes} changed", group.entry, self.group + 1, GROUPS.len()), size, AMBER, 1.7);
        let first = self.knob.saturating_sub(ROWS / 2).min(group.knobs.len().saturating_sub(ROWS));
        for (i, knob) in group.knobs.iter().enumerate().skip(first).take(ROWS) {
            let (now, was) = ((knob.get)(game, client), (knob.get)(&self.before.0, &self.before.1));
            let color = if i == self.knob { WHITE } else { DIM };
            let was = if now == was { String::new() } else { format!("   was {}", knob.about.written(was)) };
            add(format!("{} {}", if i == self.knob { ">" } else { "  " }, knob.field), size, color, 0.0);
            add(format!("{}{was}", knob.about.written(now)), 25.0 * size, if was.is_empty() { color } else { AMBER }, 1.35);
        }
        add(String::new(), size, DIM, 0.4);
        for line in wrapped(chosen.about.help, (wide / (0.52 * size)) as usize) {
            add(line, size, WHITE, 1.3);
        }
        if !chosen.about.more.is_empty() {
            for line in wrapped(&format!("With more of it, {}.", chosen.about.more), (wide / (0.52 * size)) as usize) {
                add(line, size, WHITE, 1.3);
            }
        }
        add(
            format!(
                "{}, from {} to {}",
                chosen.about.unit,
                chosen.about.written(chosen.about.least),
                chosen.about.written(chosen.about.most)
            ),
            size,
            DIM,
            1.6,
        );
        add("Arrows choose and change, Shift faster, Page Up and Down other numbers".into(), size, DIM, 1.3);
        add("Backspace as in the data, Enter export, F8 close".into(), size, DIM, 1.6);
        (vec![Tile::plate([x, 0.5 * size, wide, y], 0.4 * size, [0.008, 0.010, 0.009, 0.9])], lines)
    }
}

/// Text in lines of so many letters.
fn wrapped(text: &str, most: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there is always one");
        if !line.is_empty() && line.len() + word.len() >= most {
            lines.push(word.into());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read() -> (Definitions, ClientDefinitions) {
        let data = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        (Definitions::read(data).unwrap(), ClientDefinitions::read(data).unwrap())
    }

    #[test]
    fn every_number_can_go_to_both_ends_of_its_range_and_back() {
        let (mut game, mut client) = read();
        let before = (game.clone(), client.clone());
        for knob in GROUPS.iter().flat_map(|group| group.knobs) {
            let old = (knob.get)(&game, &client);
            assert!(
                knob.about.least < knob.about.most && (knob.about.least - 1e-6..=knob.about.most + 1e-6).contains(&old),
                "{}: {old}",
                knob.field
            );
            for (steps, end) in [(1e6, knob.about.most), (-1e6, knob.about.least)] {
                (knob.set)(&mut game, &mut client, knob.about.moved(old, steps));
                let now = (knob.get)(&game, &client);
                assert!((now - end).abs() <= 1e-5 * end.abs().max(1.0), "{}: {now} and not {end}", knob.field);
            }
            let one = knob.about.moved(old, 1.0);
            assert!(one > old || old == knob.about.most, "{}: a press does nothing from {old}", knob.field);
            (knob.set)(&mut game, &mut client, old);
        }
        assert!(before == (game, client), "a number didn't come back");
    }

    type Knobs = Vec<(&'static Knob, f64)>;

    /// Every number at both of its ends, and all numbers of a definition there at once.
    #[test]
    fn no_number_breaks_the_game() {
        let mut cases: Vec<(String, Knobs)> = Vec::new();
        for Group { entry, knobs } in GROUPS {
            for most in [false, true] {
                let end = |knob: &'static Knob| (knob, if most { knob.about.most } else { knob.about.least });
                cases.extend(knobs.iter().map(|knob| (format!("{entry}.{} = {}", knob.field, end(knob).1), vec![end(knob)])));
                cases.push((format!("{entry} with all at the {}", if most { "most" } else { "least" }), knobs.iter().map(end).collect()));
            }
        }
        play(&cases);
    }

    /// Two numbers of one definition may meet where one alone does no harm, such as where something begins and where it ends.
    #[test]
    #[ignore = "takes minutes. Run it after a change to a formula or to a range"]
    fn no_two_numbers_break_the_game() {
        let mut cases: Vec<(String, Knobs)> = Vec::new();
        for Group { entry, knobs } in GROUPS {
            for (i, one) in knobs.iter().enumerate() {
                for other in &knobs[i + 1..] {
                    for [a, b] in [
                        [one.about.least, other.about.least],
                        [one.about.most, other.about.most],
                        [one.about.least, other.about.most],
                        [one.about.most, other.about.least],
                    ] {
                        cases.push((format!("{entry}.{} = {a} and {} = {b}", one.field, other.field), vec![(one, a), (other, b)]));
                    }
                }
            }
        }
        play(&cases);
    }

    /// A dragon that climbs, breathes fire and swipes at another one, hovers, dives at a flock and goes for a sheep, two others
    /// that fight each other over a shoal, and one that drinks at the shore beside that. High above, one holds on to the back
    /// of another one, bites it, rakes it and is shaken off, and a third one throws balls of fire at them. All that with other
    /// numbers in each case. They may ruin the game, but they must never stop it, or leave something in a save that is no
    /// number.
    fn play(cases: &[(String, Knobs)]) {
        use crate::abilities::{Rules, states};
        use crate::arrow::{Arrow, Target};
        use crate::duel::Duel;
        use crate::eye::{Eye, Followed};
        use crate::game::Throws;
        use crate::hints::Hints;
        use crate::hotbar::Hotbar;
        use crate::marks::Marks;
        use crate::pools::Pools;
        use crate::throw::{Aim, Sees};
        use dragon_core::PlayerId;
        use flight::Limb;
        use glam::{DVec3, Vec3};
        use protocol::{Command, Order, Steer};
        use rayon::prelude::*;
        use sim::{Land, Reflexes, Simulation};

        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
        let island = std::sync::Arc::new(world::island::Island::load(&assets.join("island")).unwrap());
        let mind = Reflexes(std::sync::Arc::new(flight::Mind::load(assets.join("data/flight.mind")).unwrap()));
        let (game, client) = read();
        let trunks = world::trunks::Trunks::new(&island, &world::nature::Nature::new(&game));
        let land = Land { island: island.clone(), trunks: std::sync::Arc::new(trunks) };
        let send = |command| Order { player: PlayerId(1), command };
        let aim = |x: f32, y: f32| Command::Steer(Steer { aim: Vec3::new(x, y, -1.0).normalize(), ahead: 1.0, ..Default::default() });
        let new = || Simulation::new(land.clone(), mind.clone(), game.clone());
        let begin = || {
            let mut simulation = new();
            // Beside a herd, wherever the luck of this world puts it.
            let flock = sim::pasture::all(&land, &game, 0)[0].at;
            let at = DVec3::new(flock.x, 0.0, flock.y + 45.0);
            let high = f64::from(island.height(at.x, at.z)) + 14.0;
            // The fight has gone on for a while by then, so both do all that one does in a fight.
            let other = |player, command| Order { player: PlayerId(player), command };
            let shoal = &game.shoals[0];
            let over = |x: f64, z: f64, high: f64| DVec3::new(x, f64::from(island.height(x, z)) + high, z);
            let dry = |x: &f64| island.water(*x, shoal.shoal_south).is_none();
            let shore = (0..400).map(|i| shoal.shoal_east - 0.5 * f64::from(i)).find(dry).unwrap();
            simulation.step(&[
                other(2, Command::Join),
                other(2, Command::Move(over(shoal.shoal_east, shoal.shoal_south, 60.0))),
                other(2, Command::Auto(true)),
                other(3, Command::Join),
                other(3, Command::SetMass(flight::anatomy::HATCHLING)),
                other(3, Command::Move(over(shore - 1.5, shoal.shoal_south, 0.5))),
                other(3, Command::Steer(Steer { aim: Vec3::X, ..Default::default() })),
            ]);
            simulation.step(&[other(2, Command::Duel(Some(0.5 * flight::anatomy::ADULT)))]);
            (0..720).for_each(|_| simulation.step(&[]));
            simulation.step(&[other(3, Command::Hunt(true))]);
            let sky = over(shoal.shoal_east, shoal.shoal_south, 250.0);
            let ahead = |ahead: f32| Command::Steer(Steer { aim: Vec3::NEG_Z, ahead, ..Default::default() });
            (4..7).for_each(|player| simulation.step(&[other(player, Command::Join)]));
            // They fly for a while, and then start again from their places, as fast as they are by then.
            for tick in 0..180 {
                for (player, along, aside) in [(4, 0.0, 0.0), (5, 14.0, 0.0), (6, -8.0, 26.0)] {
                    if tick % 170 == 0 {
                        simulation.step(&[other(player, Command::Move(sky + DVec3::new(aside, 0.0, -along))), other(player, ahead(0.55))]);
                    }
                }
                simulation.step(&[]);
            }
            for tick in 0..60 * 12 {
                let now = simulation.snapshot();
                let [Some(on), Some(under)] = [4, 5].map(|player| now.of(PlayerId(player))) else { panic!("nobody is there") };
                if on.fight.clinch.is_some() {
                    break;
                }
                assert!(tick < 60 * 11, "it never gets hold of the other one");
                let to = (under.pose.position - on.pose.position).as_vec3() + Vec3::new(0.0, 2.6, 1.0);
                let chase = Steer { aim: to.normalize(), ahead: 1.0, burst: true, ..Default::default() };
                simulation.step(&[other(4, Command::Hunt(true)), other(4, Command::Steer(chase))]);
            }
            simulation.step(&[other(4, ahead(0.6))]);
            (0..90).for_each(|_| simulation.step(&[]));
            simulation.step(&[send(Command::Join), send(Command::Move(at.with_y(high))), send(aim(0.0, 0.0))]);
            simulation.step(&[other(7, Command::Join), other(7, Command::Move(at.with_y(high + 20.0))), other(7, aim(0.0, 0.0))]);
            (0..30).for_each(|_| simulation.step(&[]));
            // Another one is right in front of the first one, so fire and claws have somebody to hit.
            let near = simulation.snapshot().of(PlayerId(1)).map(|me| me.pose.position + (me.pose.ahead() * 7.0).as_dvec3()).unwrap();
            simulation.step(&[other(7, Command::Move(near))]);
            // A ball of fire is on its way, and another one grows.
            let to = simulation.snapshot().of(PlayerId(5)).map(|under| under.pose.position);
            (0..30).for_each(|_| simulation.step(&[other(6, Command::Fireball(to))]));
            simulation.save()
        };
        let save = begin();
        let wrong: Vec<String> = cases
            .par_iter()
            .map_init(new, |simulation, (name, knobs)| {
                let (mut game, mut client) = (game.clone(), client.clone());
                knobs.iter().for_each(|(knob, end)| (knob.set)(&mut game, &mut client, *end));
                let (feel, aiming) = (client.camera_feel, game.aiming);
                let play = std::panic::AssertUnwindSafe(|| {
                    simulation.load(&save);
                    let numbers = game.clone();
                    simulation.tune(game);
                    let mut eye = Eye::new(feel, aiming, 0.0);
                    let (mut hints, mut marks) = (Hints::new(&client, &numbers), Marks::new(client.herd_mark, &numbers.creatures));
                    let (mut bar, mut pools, mut arrow) = (Hotbar::new(&client), Pools::new(client.herd_mark), Arrow::default());
                    let (mut duel, rules) = (Duel::new(client.hint_times), Rules::of(&client, &numbers));
                    duel.call(true, false);
                    eye.wheel(3.0);
                    eye.wheel(-1.0);
                    let (mut wrestles, mut ring) = (Eye::new(feel, aiming, 0.0), Aim::default());
                    let throws = Throws { rules: &numbers.fireball, creatures: &numbers.creatures, land: &land };
                    let mut said = String::new();
                    let other = |player, command| Order { player: PlayerId(player), command };
                    for tick in 0..100 {
                        let mut orders = match tick {
                            0 => {
                                vec![send(aim(0.1, 0.8)), other(7, aim(0.1, 0.8)), send(Command::Breathe(true)), send(Command::Swipe(true))]
                            }
                            25 => vec![send(Command::Steer(Steer { aim: Vec3::NEG_Z, ..Default::default() }))],
                            60 => vec![send(aim(0.0, -0.3)), send(Command::Hunt(true))],
                            _ => vec![],
                        };
                        // It throws what it has, and charges the next one.
                        orders.push(other(6, Command::Fireball(ring.place().filter(|_| !(20..40).contains(&tick)))));
                        match tick {
                            10 => orders.push(other(4, Command::Bite(true))),
                            12 => orders.push(other(4, Command::Swipe(true))),
                            50 | 70 => orders.push(other(5, Command::Snap(Vec3::X))),
                            _ => {}
                        }
                        simulation.step(&orders);
                        let now = simulation.snapshot();
                        let followed = Followed::new(now.of(PlayerId(1)));
                        // As if it caught something, first with a paw and then with the jaws.
                        let held = [None, Some((Limb::Right, false)), None, Some((Limb::Jaws, true))][tick / 25];
                        eye.follow(now.animals.first().map(|sheep| sheep.middle(&numbers.creatures)), &followed, 1.0 / 60.0);
                        eye.glance(held, &followed, 1.0 / 60.0);
                        let camera = eye.look(&followed, &island, 1.0 / 60.0);
                        hints.follow(now.of(PlayerId(1)), &now, tick > 60, 1.0 / 60.0);
                        marks.follow(now.of(PlayerId(1)), &now, &camera, 16.0 / 9.0, |_| false, 1.0 / 60.0);
                        let size = [1600.0, 900.0];
                        // What is no number stays that way, so not every tick has to look.
                        let looks = tick % 5 == 4;
                        let (signs, words) = marks.draw(&camera, size);
                        let signs: Vec<_> = signs.iter().map(|sign| (sign.at, sign.size, sign.color, sign.share)).collect();
                        let levels = client.sound_mix;
                        // What the one sees who fights, and the one who drinks.
                        let [fights, drinks] = [2, 3].map(|player| now.of(PlayerId(player)));
                        let foe = Duel::foe(fights, &now);
                        duel.follow(fights, foe, 1.0 / 60.0);
                        eye.watch(foe.map(|foe| foe.pose.position), duel.shake);
                        if tick == 40 {
                            eye.look_around(true);
                            eye.hit(Vec3::new(0.6, 0.8, 0.0), 1.0);
                        }
                        arrow.follow(&camera, 16.0 / 9.0, Target::new(fights, foe), 1.0 / 60.0);
                        pools.follow(drinks, |_| false, 1.0 / 60.0);
                        let (mut there, mut told) = (Vec::new(), duel.lines(size, 700.0));
                        pools.draw(&camera, size, &mut there, &mut told);
                        let slots = fights.map(|me| (me, states(&rules, &client.hotbar_slots, me, &now, None, 1.0)));
                        bar.follow(slots.as_ref(), 1.0 / 60.0);
                        bar.draw(size, slots.as_ref(), Some([800.0, 850.0]));
                        let there: Vec<_> = there.iter().chain(&bar.signs).map(|sign| (sign.at, sign.size, sign.color)).collect();
                        // What the one sees who holds another one, and the one who throws.
                        let [holds, hurls] = [4, 6].map(|player| now.of(PlayerId(player)));
                        let followed = Followed::new(holds);
                        wrestles.wrestle(holds, &now, 1.0 / 60.0);
                        wrestles.glance(None, &followed, 1.0 / 60.0);
                        let over = wrestles.over();
                        let both = wrestles.look(&followed, &island, 1.0 / 60.0);
                        let behind =
                            render::Camera { eye: hurls.map_or(both.eye, |me| me.pose.position + DVec3::new(0.0, 4.0, 22.0)), ..both };
                        ring.follow(hurls.map(|me| Sees { camera: &behind, over, me, shown: &now, throws }), 1.0 / 60.0);
                        let aims: Vec<_> =
                            ring.draw(&behind, size).iter().map(|sign| (sign.at, sign.size, sign.color, sign.share)).collect();
                        if !looks {
                            continue;
                        }
                        said = format!("{now:?} {} {} {} {}", camera.eye, camera.yaw, camera.pitch, camera.view);
                        said += &format!("{signs:?} {words:?} {:?} {levels:?}", hints.lines(size, 700.0));
                        said += &format!("{there:?} {told:?} {:?} {:?}", bar.tiles, bar.lines);
                        said += &format!("{aims:?} {} {} {} {}", both.eye, both.yaw, both.pitch, both.view);
                        if said.contains("NaN") || said.contains("inf") {
                            return said;
                        }
                    }
                    said + &format!("{:?}", simulation.save())
                });
                match std::panic::catch_unwind(play) {
                    Ok(said) if said.contains("NaN") || said.contains("inf") => Some(format!("{name} gives what is no number")),
                    Ok(_) => None,
                    Err(_) => {
                        *simulation = new();
                        Some(format!("{name} stops the game"))
                    }
                }
            })
            .flatten()
            .collect();
        assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn changes_are_exported_as_the_data_has_them() {
        let (mut game, mut client) = read();
        let mut panel = Panel::new(&game, &client);
        while GROUPS[panel.group].entry != "TheDiet" {
            panel.act(Action::TuneNext, false, &mut game, &mut client);
        }
        assert!(panel.act(Action::TuneMore, true, &mut game, &mut client));
        let path = std::env::temp_dir().join(format!("dragon-tuned-{}.json", std::process::id()));
        assert_eq!(panel.export(&path, &game, &client).unwrap(), 1);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let wanted = format!("\"entry\": \"TheDiet\", \"field\": \"fullBellyMinutes\", \"value\": {:?}", game.diet.full_belly_minutes);
        assert!(text.contains(&wanted), "{text}");
        assert!(panel.act(Action::TuneBack, false, &mut game, &mut client));
        assert!(panel.changes(&game, &client).is_empty());
    }

    #[test]
    fn it_fits_on_a_small_screen() {
        let (game, client) = read();
        let mut panel = Panel::new(&game, &client);
        for (group, one) in GROUPS.iter().enumerate() {
            panel.group = group;
            for size in [[1280.0, 720.0], [3840.0, 2160.0]] {
                let (tiles, lines) = panel.draw(&game, &client, size);
                assert!(tiles.len() == 1 && lines.iter().all(|line| line.at[1] + line.size < size[1]), "{}", one.entry);
            }
        }
    }

    #[test]
    #[ignore = "writes a GPU preview to the path in TUNE_PREVIEW"]
    fn preview_beside_the_meadow() {
        use crate::eye::{Eye, Followed};
        use render::{Frame, Quality, Renderer};
        let mut game = crate::game::Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let mut panel = Panel::new(&game.numbers, &game.defs);
        while GROUPS[panel.group].entry != "Temperament_SkittishHerd" {
            panel.group += 1;
        }
        panel.knob = 11;
        let (mut numbers, mut client) = (game.numbers.clone(), game.defs.clone());
        panel.act(Action::TuneMore, true, &mut numbers, &mut client);
        game.tune(numbers);
        let size = [1600, 900];
        let mut renderer = Renderer::for_pictures(size, &game.assets, &game.scene, Quality::High.into()).unwrap();
        let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.6);
        for _ in 0..40 {
            let shown = game.pass(1.0 / 60.0);
            let dragons = game.dragons(1.0 / 60.0, &shown);
            let camera = eye.look(&Followed::new(game.me(&shown)), &game.scene.island, 1.0 / 60.0);
            let (tiles, lines) = panel.draw(&game.numbers, &game.defs, size.map(|n| n as f32));
            let (weather, time) = (&game.weather, shown.time);
            let frame = Frame {
                camera,
                hour: 11.0,
                time,
                weather,
                dragons: &dragons,
                animals: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &lines,
            };
            renderer.draw_with_tiles(&frame, &tiles);
        }
        let ([w, h], bytes) = renderer.picture();
        let path = std::env::var_os("TUNE_PREVIEW").expect("choose a destination for the preview PNG");
        let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}
