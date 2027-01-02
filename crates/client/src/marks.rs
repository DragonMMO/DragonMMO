//! A symbol in the world above each herd of animals. When the dragon could grab one of them, the symbol goes to
//! that animal and turns into the key for it. All of this is the same for live and toasted animals.
//!
//! A herd here is what stands or lies close together, whichever pasture it comes from. So an animal that someone
//! dropped somewhere has a symbol of its own.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use defs::Creature;
use dragon_core::{EntityId, smoothstep};
use glam::{DVec3, Vec2, Vec3};
use protocol::{Animal, Dragon, Snapshot};
use render::{Camera, Line, Sign};

use crate::hints::{AMBER, WHITE};
use crate::symbols;
use crate::tuning::HerdMark;

/// Metres per second at which an animal on its own falls or rolls, and doesn't lie there.
const FALLS: f32 = 1.5; // fixed: slower than any fall, faster than coming to rest

/// Pixels on a screen that is 1080 high, and the fewest on a smaller one: the letter on the key, the word below it, and the
/// room between the animals and what is above it.
const LETTER: [f32; 2] = [22.0, 15.0]; // fixed: fits to the sizes of the symbol and the key
const WORD: [f32; 2] = [20.0, 13.0]; // fixed: fits to the sizes of the symbol and the key
const GAP: [f32; 2] = [8.0, 5.0]; // fixed: fits to the sizes of the symbol and the key

/// A symbol comes from a data file, and the sheet of letters knows it by its outline. There are few, and they stay.
fn kept(outline: &str) -> &'static str {
    static ALL: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = all.get(outline) {
        return known;
    }
    let new: &'static str = Box::leak(outline.into());
    all.insert(new);
    new
}

/// The symbol of one herd.
#[derive(Debug, Default)]
struct Mark {
    animals: Vec<EntityId>,
    /// What most of them are.
    creature: u32,
    /// The one that the dragon could grab, and seconds since that was so.
    prey: Option<EntityId>,
    rests: f32,
    /// Where it belongs, and how far from there it still is.
    at: DVec3,
    off: Vec3,
    /// How much of it is there, and how much of that is in view, from 0 to 1.
    share: f32,
    clear: f32,
    /// How far it has turned into a key, and whether the player holds that.
    key: f32,
    hunts: f32,
}

#[derive(Debug)]
pub struct Marks {
    rules: HerdMark,
    creatures: Vec<Creature>,
    /// The outline of each creature. See [`kept`].
    symbols: Vec<&'static str>,
    all: Vec<Mark>,
}

/// Where something is in the picture, from its middle to the right and down. The edges are at 1. `aspect` is the
/// width for a height of 1. What is behind the camera is nowhere.
// fixed: metres, so that what is beside the camera is nowhere
pub(crate) fn spot(camera: &Camera, aspect: f32, at: DVec3) -> Option<Vec2> {
    let to = camera.turn().inverse() * (at - camera.eye).as_vec3();
    let half = (0.5 * camera.view).tan();
    (to.z < -0.1).then(|| Vec2::new(to.x / (half * aspect), -to.y / half) / -to.z)
}

/// Pixels on a screen of this height.
// fixed: all sizes are for a screen that is 1080 high
fn pixels(height: f32, [wish, least]: [f32; 2]) -> f32 {
    (wish * height / 1080.0).max(least).round()
}

/// How far the middle of the key is above what it belongs to. The word is below it.
// fixed: how the parts of a symbol stand to each other
pub(crate) fn above(rules: &HerdMark, height: f32) -> f32 {
    1.45 * pixels(height, WORD) + 0.5 * pixels(height, [rules.key_size, rules.key_least])
}

/// The key, with what to do below it. It belongs to a place in the picture, and its own middle is higher. `on` is
/// 1 when the dragon already does that.
pub(crate) struct Key {
    pub at: [f32; 2],
    pub middle: f32,
    pub share: f32,
    pub on: f32,
    pub text: &'static str,
}

impl Key {
    // fixed: how the parts of a symbol stand to each other
    pub fn draw(&self, rules: &HerdMark, height: f32, signs: &mut Vec<Sign>, lines: &mut Vec<Line>) {
        let Self { at: [x, y], middle, share, on, text } = *self;
        let [side, letter, word] = [[rules.key_size, rules.key_least], LETTER, WORD].map(|size| pixels(height, size));
        let mix = |from: [f32; 3], to: [f32; 3], clear: f32| {
            let [r, g, b] = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * on);
            [r, g, b, clear * share]
        };
        let shapes = [(mix([0.0; 3], AMBER, 0.55 + 0.40 * on), symbols::PLATE), (mix(AMBER, AMBER, 0.95), symbols::RING)];
        let at = [x - 0.5 * side, middle - 0.5 * side];
        signs.extend(shapes.map(|(color, path)| Sign { at, size: side, color, share: 1.0, shadow: false, moves: true, turn: 0.0, path }));
        let mut line = |y: f32, size: f32, color: [f32; 4], text: &str| {
            lines.push(Line { at: [x, y], size, color, middle: true, moves: true, text: text.into() });
        };
        line(middle - 0.6 * letter, letter, mix(WHITE, [0.02, 0.015, 0.01], 0.95), "E");
        line(y - 1.2 * word, word, mix(WHITE, WHITE, 0.95 * (1.0 - on)), text);
    }
}

/// All animals that stand or lie on the ground, in herds. `old` says in which one an animal was before. Herds whose symbol is
/// gone at their distance from `eye` may be missing, or thousands of animals would take long.
fn herds<'a>(
    rules: &HerdMark,
    shown: &'a Snapshot,
    eye: DVec3,
    prey: Option<EntityId>,
    old: impl Fn(EntityId) -> Option<usize>,
) -> Vec<Vec<&'a Animal>> {
    let rests = |animal: &&Animal| {
        let still = |loose: protocol::animal::Loose| loose.held.is_none() && loose.velocity.length() < FALLS;
        // fixed: metres, more than a herd is wide, so that one is either complete or too far away
        let near = animal.position.distance(eye) < f64::from(rules.mark_gone) + 400.0;
        near && (Some(animal.id) == prey || animal.loose.is_none_or(still))
    };
    let mut left: Vec<_> = shown.animals.iter().filter(rests).map(|animal| (animal, old(animal.id))).collect();
    let mut all = Vec::new();
    while let Some(first) = left.pop() {
        let mut herd = vec![first];
        let mut next = 0;
        while let Some(&(one, was)) = herd.get(next) {
            let near = |(other, before): &(&Animal, Option<usize>)| {
                let far = if was.is_some() && was == *before { rules.herd_until } else { rules.herd_within };
                one.position.distance_squared(other.position) < far * far
            };
            let (with, without) = left.into_iter().partition::<Vec<_>, _>(near);
            herd.extend(with);
            left = without;
            next += 1;
        }
        all.push(herd.into_iter().map(|(animal, _)| animal).collect());
    }
    all
}

impl Marks {
    pub fn new(rules: HerdMark, creatures: &[Creature]) -> Self {
        let symbols = creatures.iter().map(|creature| creature.symbol.as_deref().map_or(symbols::DOT, kept)).collect();
        Self { rules, creatures: creatures.into(), symbols, all: Vec::new() }
    }

    /// Goes on with other numbers.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, rules: HerdMark, creatures: &[Creature]) {
        *self = Self { all: std::mem::take(&mut self.all), ..Self::new(rules, creatures) };
    }

    /// Lets time pass. `me` is the dragon of the player, if they look at the world through its camera. `hidden`
    /// says whether land is in front of a place.
    // fixed: how long symbols take to come, to go and to turn into a key
    pub fn follow(
        &mut self,
        me: Option<&Dragon>,
        shown: &Snapshot,
        camera: &Camera,
        aspect: f32,
        hidden: impl Fn(DVec3) -> bool,
        seconds: f32,
    ) {
        let Some(me) = me else {
            self.all.clear();
            return;
        };
        let near = |now: f32, aim: bool, time: f32| (now + if aim { seconds } else { -seconds } / time).clamp(0.0, 1.0);
        let mut herds = herds(&self.rules, shown, camera.eye, me.prey, |id| self.all.iter().position(|mark| mark.animals.contains(&id)));
        // The most animals keep the symbol when a herd splits up.
        herds.sort_by_key(|herd| std::cmp::Reverse(herd.len()));
        let mut old = std::mem::take(&mut self.all);
        for herd in herds {
            let shared = |mark: &Mark| herd.iter().filter(|animal| mark.animals.contains(&animal.id)).count();
            let known = (0..old.len()).map(|i| (shared(&old[i]), i)).filter(|(count, _)| *count > 0).max();
            let known = known.map(|(_, i)| old.swap_remove(i));
            let new = known.is_none();
            let mut mark = known.unwrap_or_default();

            // A key that nobody sees would only take the symbol away.
            let place = |animal: &Animal| {
                let size = f64::from(animal.body(&self.creatures).size);
                animal.middle(&self.creatures) + DVec3::Y * (self.rules.above_animal * size)
            };
            let seen =
                |animal: &Animal| spot(camera, aspect, place(animal)).is_some_and(|spot| spot.abs().cmplt(Vec2::new(0.95, 0.9)).all());
            let find = |id: Option<EntityId>| herd.iter().find(|animal| Some(animal.id) == id).copied().filter(|animal| seen(animal));
            let now = find(me.prey);
            mark.rests = if now.is_some() { 0.0 } else { mark.rests + seconds };
            let prey = now.or_else(|| find(mark.prey).filter(|_| mark.rests < self.rules.key_stays));
            let at = prey.map_or_else(
                || herd.iter().map(|animal| animal.position).sum::<DVec3>() / herd.len() as f64 + DVec3::Y * self.rules.above_herd,
                place,
            );
            // It never jumps, it goes there.
            let (animals, prey) = (herd.iter().map(|animal| animal.id).collect::<Vec<_>>(), prey.map(|animal| animal.id));
            let same = animals.len() == mark.animals.len() && animals.iter().all(|id| mark.animals.contains(id));
            if !new && (!same || prey != mark.prey) {
                mark.off += (mark.at - at).as_vec3();
            }
            (mark.at, mark.animals, mark.prey) = (at, animals, prey);

            let many = |creature: u32| herd.iter().filter(|animal| animal.creature == creature).count();
            // The one with the lowest number of those that are as many.
            let most = herd.iter().map(|animal| (many(animal.creature), std::cmp::Reverse(animal.creature))).max();
            mark.creature = most.map_or(mark.creature, |(_, creature)| creature.0);

            let clear = !hidden(at);
            mark.clear = if new { f32::from(clear) } else { near(mark.clear, clear, 0.35) };
            mark.share = near(mark.share, true, 0.35);
            mark.key = near(mark.key, prey.is_some(), 0.22);
            mark.hunts = near(mark.hunts, prey.is_some() && me.hunts, 0.12);
            self.all.push(mark);
        }
        // Nothing is left of these herds.
        for mut mark in old {
            mark.share = near(mark.share, false, 0.25);
            (mark.animals, mark.prey) = (Vec::new(), None);
            if mark.share > 0.0 {
                self.all.push(mark);
            }
        }
        for mark in &mut self.all {
            mark.off *= (-9.0 * seconds).exp();
        }
    }

    /// For a picture of so many pixels.
    // fixed: how the parts of a symbol stand to each other
    pub fn draw(&self, camera: &Camera, [width, height]: [f32; 2]) -> (Vec<Sign>, Vec<Line>) {
        let rules = &self.rules;
        let (mut signs, mut lines) = (Vec::new(), Vec::new());
        let [symbol, gap] = [[rules.symbol_size, rules.symbol_least], GAP].map(|size| pixels(height, size));
        for mark in &self.all {
            let at = mark.at + mark.off.as_dvec3();
            let Some(spot) = spot(camera, width / height, at) else { continue };
            let (x, y) = ((spot.x + 1.0) * 0.5 * width, (spot.y + 1.0) * 0.5 * height - gap);
            let [share, clear, key, on] = [mark.share, mark.clear, mark.key, mark.hunts].map(|share| smoothstep(0.0, 1.0, share));
            let far = smoothstep(rules.mark_gone, rules.mark_fades, at.distance(camera.eye) as f32);
            // The word is below the key, so that goes up a little.
            let middle = y - 0.5 * symbol + (0.5 * symbol - above(rules, height)) * key;
            let left = 0.95 * share * clear * far * (1.0 - key);
            if left > 0.0 {
                let [r, g, b] = WHITE;
                signs.push(Sign {
                    at: [x - 0.5 * symbol, middle - 0.5 * symbol],
                    size: symbol,
                    color: [r, g, b, left],
                    share: 1.0,
                    shadow: true,
                    moves: true,
                    turn: 0.0,
                    path: self.symbols.get(mark.creature as usize).copied().unwrap_or(symbols::DOT),
                });
            }
            let share = key * share;
            if share > 0.0 {
                Key { at: [x, y], middle, share, on, text: "HOLD TO GRAB" }.draw(rules, height, &mut signs, &mut lines);
            }
        }
        (signs, lines)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use defs::FormName;
    use dragon_core::TICK;
    use glam::Quat;
    use protocol::animal::{Doing, Loose};
    use protocol::{Command, Limb, Steer};

    use super::*;
    use crate::game::Game;

    const SIZE: [f32; 2] = [1920.0, 1080.0];
    const ASPECT: f32 = 16.0 / 9.0;
    const STEP: f32 = 1.0 / 60.0;

    /// Their numbers never change, see `ontology/creature-numbers.txt`.
    const SHEEP: u32 = 0;
    const DEER: u32 = 1;

    fn outline(creature: u32) -> &'static str {
        let all = defs::Definitions::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data")).unwrap().creatures;
        kept(all[creature as usize].symbol.as_deref().unwrap())
    }

    fn game() -> Game {
        Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()
    }

    fn camera() -> Camera {
        Camera { eye: DVec3::Y * 12.0, yaw: 0.0, pitch: -0.1, roll: 0.0, view: Camera::VIEW }
    }

    fn sheep(id: u64, x: f64, z: f64) -> Animal {
        Animal {
            id: EntityId(id),
            creature: SHEEP,
            form: FormName::Female,
            position: DVec3::new(x, 0.0, z),
            yaw: 0.0,
            pace: 0.0,
            doing: Doing::Graze,
            gaze: Vec3::ZERO,
            loose: None,
            toasted: 0.0,
        }
    }

    /// As it lies there after a good breath.
    fn toast(sheep: &mut Animal) {
        sheep.toasted = 1.0;
        sheep.loose = Some(Loose { turn: Quat::IDENTITY, velocity: Vec3::ZERO, held: None, alive: false, gone: 0.0 });
    }

    /// Twelve sheep in front of the camera, and the dragon of a player.
    fn world(game: &mut Game) -> Snapshot {
        let animals = (0..12).map(|i| sheep(100 + i, (i % 4) as f64 * 6.0 - 9.0, -80.0 - (i / 4) as f64 * 6.0)).collect();
        Snapshot { animals, ..game.pass(0.1) }
    }

    fn pass(marks: &mut Marks, game: &Game, shown: &Snapshot, seconds: f32) -> (Vec<Sign>, Vec<Line>) {
        for _ in 0..(seconds / STEP).round() as u32 {
            marks.follow(game.me(shown), shown, &camera(), ASPECT, |_| false, STEP);
        }
        marks.draw(&camera(), SIZE)
    }

    fn count(signs: &[Sign], path: &str) -> usize {
        signs.iter().filter(|sign| sign.path == path).count()
    }

    fn words(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    /// One flock has one symbol, and the key is only at a sheep that the dragon could grab. Live or toasted,
    /// all of it is the same.
    #[test]
    fn a_flock_has_a_symbol_that_becomes_the_key_for_live_and_toasted_sheep() {
        let mut game = game();
        let live = world(&mut game);
        let mut toasted = live.clone();
        toasted.animals.iter_mut().for_each(toast);
        let mut mixed = live.clone();
        mixed.animals.iter_mut().step_by(2).for_each(toast);
        let mut seen = Vec::new();
        for mut shown in [live, toasted, mixed] {
            let mut marks = Marks::new(game.defs.herd_mark, &game.numbers.creatures);
            let (signs, lines) = pass(&mut marks, &game, &shown, 1.0);
            assert_eq!((signs.len(), count(&signs, outline(SHEEP)), lines.len()), (1, 1, 0));
            let symbol = signs[0].at;
            shown.dragons[0].prey = Some(EntityId(103));
            let (signs, lines) = pass(&mut marks, &game, &shown, 1.0);
            assert_eq!((count(&signs, outline(SHEEP)), count(&signs, symbols::RING)), (0, 1));
            assert_eq!(words(&lines), ["E", "HOLD TO GRAB"]);
            // It is right above that sheep.
            let head = spot(&camera(), ASPECT, shown.animals[3].middle(&game.numbers.creatures)).unwrap();
            let [x, y] = [(head.x + 1.0) * 960.0, (head.y + 1.0) * 540.0];
            assert!((lines[0].at[0] - x).abs() < 2.0 && (15.0..90.0).contains(&(y - lines[0].at[1])), "{lines:?} {x} {y}");
            let key = lines[0].at;
            // While the dragon goes for it, nobody has to say so.
            shown.dragons[0].hunts = true;
            let (_, lines) = pass(&mut marks, &game, &shown, 0.5);
            assert!(lines.iter().all(|line| line.text == "E" || line.color[3] == 0.0));
            (shown.dragons[0].prey, shown.dragons[0].hunts) = (None, false);
            let (signs, lines) = pass(&mut marks, &game, &shown, 1.0);
            assert_eq!((count(&signs, outline(SHEEP)), signs.len(), lines.len()), (1, 1, 0));
            seen.push((symbol, key));
        }
        let off = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        // Those that lie are a little lower at most.
        assert!(seen.iter().all(|(symbol, key)| off(*symbol, seen[0].0) < 8.0 && off(*key, seen[0].1) < 8.0), "{seen:?}");
    }

    #[test]
    fn a_dropped_sheep_has_its_own_symbol_and_a_held_one_has_none() {
        let mut game = game();
        let mut shown = world(&mut game);
        let mut far = sheep(200, -60.0, -120.0);
        toast(&mut far);
        shown.animals.push(far);
        let mut marks = Marks::new(game.defs.herd_mark, &game.numbers.creatures);
        assert_eq!(pass(&mut marks, &game, &shown, 1.0).0.len(), 2);
        let me = shown.dragons[0].id;
        shown.animals[12].loose.as_mut().unwrap().held = Some((me, Limb::Right));
        assert_eq!(pass(&mut marks, &game, &shown, 1.0).0.len(), 1);
        // The last one of a flock takes the symbol with it.
        shown.animals.clear();
        assert!(pass(&mut marks, &game, &shown, 1.0).0.is_empty());
        // With the free camera there are none at all.
        let shown = world(&mut game);
        assert_eq!(pass(&mut marks, &game, &shown, 1.0).0.len(), 1);
        marks.follow(None, &shown, &camera(), ASPECT, |_| false, STEP);
        assert!(marks.draw(&camera(), SIZE).0.is_empty());
    }

    #[test]
    fn a_herd_of_deer_has_a_symbol_of_its_own() {
        let mut game = game();
        let mut shown = world(&mut game);
        shown.animals.truncate(5);
        shown.animals.iter_mut().for_each(|sheep| (sheep.creature, sheep.form) = (DEER, FormName::Male));
        let mut marks = Marks::new(game.defs.herd_mark, &game.numbers.creatures);
        let (signs, _) = pass(&mut marks, &game, &shown, 1.0);
        assert_eq!((signs.len(), count(&signs, outline(DEER))), (1, 1));
        shown.dragons[0].prey = Some(EntityId(103));
        let (signs, lines) = pass(&mut marks, &game, &shown, 1.0);
        assert_eq!((count(&signs, outline(DEER)), count(&signs, symbols::RING)), (0, 1));
        assert_eq!(words(&lines), ["E", "HOLD TO GRAB"]);
    }

    #[test]
    fn it_fades_far_away_and_behind_hills() {
        let mut game = game();
        let near = world(&mut game);
        let mut far = near.clone();
        far.animals.iter_mut().for_each(|sheep| sheep.position.z -= 100.0);
        assert!(pass(&mut Marks::new(game.defs.herd_mark, &game.numbers.creatures), &game, &far, 1.0).0.is_empty());
        let mut marks = Marks::new(game.defs.herd_mark, &game.numbers.creatures);
        assert_eq!(pass(&mut marks, &game, &near, 1.0).0.len(), 1);
        for _ in 0..60 {
            marks.follow(game.me(&near), &near, &camera(), ASPECT, |_| true, STEP);
        }
        assert!(marks.draw(&camera(), SIZE).0.is_empty());
        let behind = Camera { yaw: std::f32::consts::PI, ..camera() };
        assert_eq!(spot(&behind, ASPECT, near.animals[0].position), None);
    }

    /// Toasts one in the real game, and gets the key for it where it lies.
    #[test]
    fn a_toasted_sheep_on_the_ground_gets_the_key() {
        let mut game = game();
        let first = game.pass(0.1).animals[0].middle(&game.numbers.creatures);
        game.send(Command::Move(first + DVec3::new(0.0, 25.0, 70.0)));
        let mut marks = Marks::new(game.defs.herd_mark, &game.numbers.creatures);
        let mut done = None;
        for _ in 0..60 * 60 {
            let shown = game.pass(TICK);
            let me = game.me(&shown).unwrap();
            let own = me.pose.position;
            let lies =
                |sheep: &Animal| sheep.toasted > 0.5 && sheep.loose.is_some_and(|loose| !loose.alive && loose.velocity.length() < 0.1);
            done = done.or_else(|| shown.animals.iter().find(|sheep| lies(sheep)).map(|sheep| sheep.id));
            let near = (shown.animals.iter()).min_by(|a, b| a.position.distance(own).total_cmp(&b.position.distance(own))).unwrap();
            let target = done.and_then(|id| shown.animals.iter().find(|sheep| sheep.id == id)).unwrap_or(near);
            let to = (target.middle(&game.numbers.creatures) - own).as_vec3();
            // It flies there, and then stands in the air. From right above, it could mean the sheep beside it too.
            let above = to.y < -0.7 * to.length();
            // It looks through the camera, where the sheep is in the middle of the picture.
            let mut look = crate::eye::Eye::new(game.defs.camera_feel, game.numbers.aiming, to.x.atan2(-to.z));
            look.pitch = to.normalize().y.asin();
            let aim = look.aim(0.0);
            game.steer(match to.length() > 40.0 {
                _ if above => Steer { aim, ahead: -1.0, ..Default::default() },
                true => Steer { aim, ahead: 1.0, ..Default::default() },
                false => me.waits(&game.numbers.flight_feel, aim),
            });
            game.breathe(done.is_none() && to.length() < 60.0);
            let eye = own - to.normalize().as_dvec3() * 20.0 + DVec3::Y * 6.0;
            let look = (target.middle(&game.numbers.creatures) - eye).as_vec3().normalize();
            let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: Camera::VIEW };
            marks.follow(Some(me), &shown, &camera, ASPECT, |_| false, TICK as f32);
            if done.is_some() && marks.all.iter().any(|mark| mark.prey == done && mark.key == 1.0) {
                assert_eq!(me.prey, done);
                assert!(words(&marks.draw(&camera, SIZE).1).contains(&"HOLD TO GRAB"));
                return;
            }
        }
        panic!("no key for a toasted sheep, {done:?}");
    }

    /// Plays a real hunt: symbols and keys never jump, and the key is there whenever E would do something.
    #[test]
    fn nothing_jumps_during_a_hunt() {
        let mut game = game();
        let shown = game.pass(0.1);
        let first = shown.animals[0].middle(&game.numbers.creatures);
        game.send(Command::Move(first + DVec3::new(0.0, 60.0, 170.0)));
        let mut marks = Marks::new(game.defs.herd_mark, &game.numbers.creatures);
        let mut before: Vec<(Vec<EntityId>, DVec3)> = Vec::new();
        let (mut offered, mut caught, mut past) = (0, false, false);
        for tick in 0..60 * 60 {
            let shown = game.pass(TICK);
            let me = game.me(&shown).unwrap();
            let own = me.pose.position;
            let near = (shown.animals.iter()).min_by(|a, b| a.position.distance(own).total_cmp(&b.position.distance(own))).unwrap();
            let to = (near.middle(&game.numbers.creatures) - own).as_vec3();
            // Whoever has flown past them flies on for a bit, and turns around then.
            let off = me.velocity.with_y(0.0).angle_between(to.with_y(0.0));
            past = if past { to.length() < 100.0 && off > 0.3 } else { off > 0.6 && to.length() < 60.0 };
            let way = if past { me.velocity.with_y(0.0).normalize().with_y(0.1) } else { to }.normalize();
            let eye = own - way.as_dvec3() * 20.0 + DVec3::Y * 6.0;
            let look = if past { way } else { (near.middle(&game.numbers.creatures) - eye).as_vec3().normalize() };
            let camera = Camera { eye, yaw: look.x.atan2(-look.z), pitch: look.y.asin(), roll: 0.0, view: Camera::VIEW };
            marks.follow(Some(me), &shown, &camera, ASPECT, |_| false, TICK as f32);
            let now: Vec<_> = marks.all.iter().map(|mark| (mark.animals.clone(), mark.at + mark.off.as_dvec3())).collect();
            for (sheep, at) in now.iter().filter(|(sheep, _)| !sheep.is_empty() && tick > 5) {
                let Some((_, old)) = before.iter().find(|(old, _)| old == sheep) else { continue };
                // The longest way is from the middle of a flock to a sheep at its edge.
                assert!(at.distance(*old) < 8.0, "{} m in a tick at {tick}", at.distance(*old));
            }
            before = now;
            if me.prey == Some(near.id) && !past {
                offered += 1;
                assert!(marks.all.iter().any(|mark| mark.prey == me.prey), "no key at {tick}");
            }
            caught |= shown.animals.iter().any(|sheep| sheep.held_by(me.id).is_some());
            if caught {
                break;
            }
            game.steer(Steer { aim: way, ahead: 1.0, ..Default::default() });
            game.hunt(offered > 30);
        }
        assert!(caught && offered > 30, "{caught} {offered}");
    }
}
