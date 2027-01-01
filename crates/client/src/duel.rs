//! What a player notices of a fight besides the two dragons: a small jolt when somebody bites it, and a few
//! words that fade. The lines of the health are in [`crate::health`].

use dragon_core::{EntityId, smoothstep};
use protocol::combat::{Bite, Clinch, Side};
use protocol::{Dragon, Snapshot};
use render::Line;

use crate::hints::{AMBER, WHITE};
use crate::tuning::HintTimes;

/// A word and what it is about.
struct Word {
    about: String,
    word: &'static str,
    since: f32,
    /// Seconds until it fades.
    stays: f32,
}

pub struct Duel {
    times: HintTimes,
    /// The bites that the player and the opponent took, and whether they gave up, as far as it has seen that.
    seen: [Option<(EntityId, u32, bool)>; 2],
    word: Option<Word>,
    /// The player has looked at an opponent on purpose, and has dodged.
    looked: bool,
    dodged: bool,
    /// The same for getting free of claws, and for biting whoever it holds from behind.
    freed: bool,
    chewed: bool,
    /// What it has read about these two in this fight.
    told: [bool; 2],
    /// Whether it has read what to do in this hold.
    gripped: bool,
    jerked: u32,
    /// How hard the camera shakes right now, from 0 to 1.
    pub shake: f32,
}

impl Duel {
    pub fn new(times: HintTimes) -> Self {
        Self {
            times,
            seen: [None; 2],
            word: None,
            looked: false,
            dodged: false,
            freed: false,
            chewed: false,
            told: [false; 2],
            gripped: false,
            jerked: 0,
            shake: 0.0,
        }
    }

    /// Goes on with other numbers.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, times: HintTimes) {
        self.times = times;
    }

    /// Says that an opponent comes, or goes. Nobody finds one in the nest, so that waits outside.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn call(&mut self, comes: bool, caved: bool) {
        let word = match (comes, caved) {
            (true, true) => "WAITS OUTSIDE",
            (true, false) => "COMES",
            _ => "IS GONE",
        };
        self.told = [false; 2];
        self.word = Some(Word { about: "OPPONENT".into(), word, since: 0.0, stays: 2.0 * self.times.word_stays });
    }

    /// Says how to find an opponent that is outside of the picture, until the player has done that once, and how to
    /// dodge while `flies` says that one can. `dodge` is what is written on the key for that.
    // fixed: how much longer one needs to read this
    pub fn hint(&mut self, lost: bool, looks: bool, flies: bool, dodge: Option<&str>) {
        self.looked |= looks;
        let stays = self.times.word_stays;
        let mut tell = |told: &mut bool, about: String, word: &'static str| {
            if !*told && self.word.is_none() {
                *told = true;
                self.word = Some(Word { about, word, since: 0.0, stays: 3.0 * stays });
            }
        };
        if lost && !self.looked {
            tell(&mut self.told[0], "HOLD LEFT ALT".into(), "LOOK AT IT");
        } else if let Some(key) = dodge.filter(|_| flies && !self.dodged) {
            tell(&mut self.told[1], format!("{key} WITH A OR D"), "DODGE ITS BITE");
        }
    }

    /// Says how to get free, or what to do from behind, until the player has done that once. `dodge` and `bite` are what
    /// is written on the keys for that.
    // fixed: how much longer one needs to read this
    pub fn wrestles(&mut self, clinch: Option<Clinch>, dodge: Option<&str>, bite: Option<&str>) {
        let Some(clinch) = clinch else {
            self.gripped = false;
            return;
        };
        self.freed |= !clinch.holds && clinch.jerks > self.jerked;
        self.jerked = clinch.jerks;
        let (key, word, known) = match (clinch.holds, clinch.side) {
            (true, Side::Back) => (bite, "BITE AWAY", self.chewed),
            (true, Side::Front) => return,
            (false, _) => (dodge, "BREAK FREE", self.freed),
        };
        if let Some(key) = key.filter(|_| !self.gripped && !known) {
            self.gripped = true;
            self.word = Some(Word { about: key.into(), word, since: 0.0, stays: 3.0 * self.times.word_stays });
        }
    }

    /// The player knows how to dodge.
    pub fn dodges(&mut self) {
        self.dodged = true;
    }

    /// The opponent of a dragon, if it can see that.
    pub fn foe<'a>(me: Option<&Dragon>, shown: &'a Snapshot) -> Option<&'a Dragon> {
        let foe = me?.fight.foe?;
        shown.dragons.iter().find(|dragon| dragon.id == foe)
    }

    /// Lets time pass, and looks for new blows.
    // fixed: how a shake dies away, and that a bite shakes whoever takes it more
    pub fn follow(&mut self, me: Option<&Dragon>, foe: Option<&Dragon>, seconds: f32) {
        self.shake = (self.shake - 2.4 * self.shake * seconds - 0.05 * seconds).max(0.0);
        if let Some(word) = &mut self.word {
            word.since += seconds;
        }
        self.word.take_if(|word| word.since > word.stays + self.times.word_goes);
        self.chewed |= me.is_some_and(|me| me.fight.bite == Bite::Lunges && me.fight.clinch.is_some_and(|clinch| clinch.holds));
        for (side, dragon) in [me, foe].into_iter().enumerate() {
            let Some(dragon) = dragon else {
                self.seen[side] = None;
                continue;
            };
            let count = dragon.fight.blow.map_or(0, |blow| blow.count);
            // What happened before it came into view doesn't count.
            let last = self.seen[side].replace((dragon.id, count, dragon.fight.beaten));
            let Some((_, old, beaten)) = last.filter(|(id, ..)| *id == dragon.id) else { continue };
            if let Some(blow) = dragon.fight.blow.filter(|_| count > old) {
                let felt = smoothstep(0.02, 0.3, blow.harm);
                if side == 0 {
                    self.shake = self.shake.max(0.25 + 0.45 * felt);
                } else if me.is_some_and(|me| blow.by == me.id) {
                    // One's own teeth pull at the neck.
                    self.shake = self.shake.max(0.15 + 0.15 * felt);
                }
            }
            if dragon.fight.beaten && !beaten {
                let (about, word) = [("YOU", "GIVE UP"), ("OPPONENT", "GIVES UP")][side];
                self.word = Some(Word { about: about.into(), word, since: 0.0, stays: 1.5 * self.times.word_stays });
            }
        }
    }

    /// For a picture of so many pixels.
    // fixed: where the words are, and how large
    pub fn lines(&self, [width, height]: [f32; 2], hotbar_top: f32) -> Vec<Line> {
        let Some(word) = &self.word else { return Vec::new() };
        let share = smoothstep(0.0, 0.08, word.since) * smoothstep(word.stays + self.times.word_goes, word.stays, word.since);
        let [small, large] = [20.0, 24.0].map(|size: f32| (size * height / 1080.0).max(13.0).round());
        // Between the feet of the own dragon and the bar.
        let y = (height * 0.75).min(hotbar_top - 1.25 * small - 1.65 * large);
        let line = |y: f32, size: f32, [r, g, b]: [f32; 3], text: &str| Line {
            at: [width * 0.5, y],
            size,
            color: [r, g, b, 0.95 * share],
            middle: true,
            moves: false,
            text: text.into(),
        };
        // Twice, for a stronger shadow.
        let both = [line(y, small, AMBER, &word.about), line(y + 1.25 * small, large, WHITE, word.word)];
        [both.clone(), both].concat()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dragon_core::TICK;
    use protocol::Steer;

    use super::*;
    use crate::eye::{Eye, Followed};
    use crate::game::Game;

    fn call(game: &mut Game) {
        let shown = game.pass(0.0);
        game.send(protocol::Command::Duel(game.me(&shown).map(|me| me.mass)));
    }

    /// Calls an opponent, flies straight at it, and bites it, as somebody does who plays for the first time.
    #[test]
    fn a_player_calls_an_opponent_and_bites_it() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let (mut bites, mut hits, mut shakes) = (0, 0, 0.0f32);
        for wait in 1..=6 {
            let mut game = Game::new(&assets).unwrap();
            // Another moment makes another fight.
            game.pass(0.1 * f64::from(wait));
            call(&mut game);
            let (mut eye, mut duel) = (Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0), Duel::new(game.defs.hint_times));
            let (mut last, mut count) = (Bite::Rest, 0);
            eye.look_around(true);
            for _ in 0..60 * 60 {
                let shown = game.pass(TICK);
                let me = game.me(&shown).unwrap();
                let Some(foe) = Duel::foe(Some(me), &shown) else { continue };
                let to = (foe.pose.position - me.pose.position).as_vec3();
                let size = flight::anatomy::size_of(me.mass);
                // As W with the mouse on the opponent. On the ground that only walks there.
                let (aim, walk) = (to.normalize(), to.with_y(0.0).normalize_or_zero());
                game.steer(Steer { aim, walk, ahead: 1.0, burst: true, ..Default::default() });
                // The jaws need a moment to shoot out, so it presses a little early.
                let soon = to.length() - (me.velocity - foe.velocity).dot(to.normalize()) * 0.4;
                game.bite(soon < 5.0 * size);
                bites += u32::from(me.fight.bite == Bite::Lunges && last != Bite::Lunges);
                last = me.fight.bite;
                hits += u32::from(foe.fight.blow.is_some_and(|blow| blow.count != count));
                count = foe.fight.blow.map_or(0, |blow| blow.count);
                duel.follow(Some(me), Some(foe), TICK as f32);
                shakes = shakes.max(duel.shake);
                eye.watch(Some(foe.pose.position), duel.shake);
                let followed = Followed::new(Some(me));
                eye.follow(None, &followed, TICK as f32);
                let camera = eye.look(&followed, &game.scene.island, TICK);
                assert!(camera.eye.is_finite() && camera.yaw.is_finite() && camera.roll.abs() < 0.4);
                if me.fight.beaten || foe.fight.beaten {
                    break;
                }
            }
            if game.pass(0.0).dragons.iter().any(|dragon| dragon.player.is_none()) {
                game.send(protocol::Command::Duel(None));
                let shown = game.pass(0.2);
                assert!(Duel::foe(game.me(&shown), &shown).is_none());
            }
        }
        println!("{hits} of {bites} bites land, and the camera shakes by {shakes:.2}");
        assert!(hits > 0 && shakes > 0.1);
    }

    #[test]
    fn it_says_who_gives_up_and_only_once() {
        let mut game = Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let me = game.pass(0.1).dragons[0].clone();
        let mut foe = Dragon { id: EntityId(77), ..me.clone() };
        let mut duel = Duel::new(game.defs.hint_times);
        duel.follow(Some(&me), Some(&foe), 0.1);
        assert!(duel.lines([1920.0, 1080.0], 880.0).is_empty());
        foe.fight.beaten = true;
        duel.follow(Some(&me), Some(&foe), 0.1);
        assert!(duel.lines([1920.0, 1080.0], 880.0).iter().any(|line| line.text == "GIVES UP"));
        (0..60).for_each(|_| duel.follow(Some(&me), Some(&foe), 0.1));
        assert!(duel.lines([1920.0, 1080.0], 880.0).is_empty());
    }

    /// Whoever calls an opponent sees it at once, wherever that is and whatever the own dragon does there. Then it
    /// attacks, also someone who only stands around.
    #[test]
    fn an_opponent_comes_into_view_and_attacks() {
        const PLACES: [&str; 8] = ["nest", "cliffs", "summit", "beach", "lake", "meadow", "lookout", "plateau"];
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let calls = |place: &str, flies: bool, yaw: f32| {
            let mut game = Game::new(&assets).unwrap();
            let mass = if place == "nest" { 625.0 } else { 4913.0 };
            game.send(protocol::Command::SetMass(mass));
            let island = game.scene.island.clone();
            let at = island.place(place).unwrap();
            let floor = island.floor(at + glam::DVec3::Y) + 1.0;
            game.send(protocol::Command::Move(at.with_y(if flies { at.y.max(floor) + 40.0 } else { floor })));
            let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, yaw);
            let mut look = |game: &mut Game| {
                game.steer(Steer { aim: eye.aim(0.0), ahead: f32::from(flies), ..Default::default() });
                let shown = game.pass(TICK);
                let me = game.me(&shown).unwrap().clone();
                let foe = Duel::foe(Some(&me), &shown).cloned();
                eye.watch(foe.as_ref().map(|foe| foe.pose.position), 0.0);
                (eye.look(&Followed::new(Some(&me)), &island, TICK), me, foe)
            };
            for _ in 0..180 {
                look(&mut game);
            }
            let caved = game.caved();
            call(&mut game);
            let (mut seen, mut known, mut bites, mut last) = (0, 0, 0, Bite::Rest);
            for tick in 0..60 * 40 {
                let (camera, _, Some(foe)) = look(&mut game) else { continue };
                known += 1;
                seen += i32::from(tick < 180 && crate::arrow::spot(&camera, 16.0 / 9.0, foe.pose.position).inside);
                bites += i32::from(foe.fight.bite == Bite::Lunges && last != Bite::Lunges);
                last = foe.fight.bite;
            }
            let how = if flies { "flies" } else { "stands" };
            println!("{place:8} {how:6}: in view for {:.1} of the first 3 s, {bites} bites", f64::from(seen) * TICK);
            assert!(known > 60 * 39, "{place}, {how}: the arrow knows where it is");
            assert!(caved || seen > 60 * 5 / 2, "{place}, {how}: one sees it come");
            if caved { None } else { Some(bites) }
        };
        let calls = &calls;
        let bites: Vec<_> = std::thread::scope(|scope| {
            let each = PLACES.iter().flat_map(|place| [(place, false), (place, true)]).enumerate();
            let all: Vec<_> = each.map(|(i, (place, flies))| scope.spawn(move || calls(place, flies, 0.8 * i as f32))).collect();
            all.into_iter().filter_map(|one| one.join().unwrap()).collect()
        });
        let some = bites.iter().filter(|bites| **bites > 0).count();
        assert!(3 * some > 2 * bites.len(), "it attacks nearly everywhere: {bites:?}");
    }
}
