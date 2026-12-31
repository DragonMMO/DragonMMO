//! The key in the world where the dragon could drink: on the water, right where its lips would touch it. It is
//! gone while the dragon drinks, because then the head is there.

use dragon_core::smoothstep;
use glam::{DVec3, Vec2, Vec3};
use protocol::{Dragon, Mode};
use render::{Camera, Line, Sign};

use crate::marks::{Key, above, spot};
use crate::tuning::FlockMark;

/// Metres that it is above the water, for each size of the dragon.
const ABOVE: f32 = 0.12; // fixed: so that waves don't hide it

#[derive(Debug)]
pub struct Pools {
    rules: FlockMark,
    /// Where it is, and how far from there it still is.
    at: DVec3,
    off: Vec3,
    /// Seconds since the dragon could drink there.
    rests: f32,
    /// How much of the key is there, how much of that is in view, and whether the dragon drinks, from 0 to 1.
    share: f32,
    clear: f32,
    drinks: f32,
}

impl Pools {
    pub fn new(rules: FlockMark) -> Self {
        Self { rules, at: DVec3::ZERO, off: Vec3::ZERO, rests: 0.0, share: 0.0, clear: 0.0, drinks: 0.0 }
    }

    /// Goes on with other numbers.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, rules: FlockMark) {
        self.rules = rules;
    }

    /// Lets time pass. `me` is the dragon of the player, if they look at the world through its camera. `hidden`
    /// says whether land is in front of a place.
    // fixed: how softly the key comes, goes and moves
    pub fn follow(&mut self, me: Option<&Dragon>, hidden: impl Fn(DVec3) -> bool, seconds: f32) {
        let Some(me) = me else {
            *self = Self::new(self.rules);
            return;
        };
        let near = |now: f32, aim: bool, time: f32| (now + if aim { seconds } else { -seconds } / time).clamp(0.0, 1.0);
        if let Some(pool) = me.pool {
            let size = flight::anatomy::size_of(me.mass);
            let at = pool + DVec3::Y * f64::from(ABOVE * size);
            // It goes to a better place, and doesn't jump there. Whoever swims pushes it along.
            if self.share > 0.0 && me.pose.mode != Mode::Water {
                self.off += (self.at - at).as_vec3();
            } else if self.share == 0.0 {
                self.off = Vec3::ZERO;
            }
            (self.at, self.rests) = (at, 0.0);
        } else {
            self.rests += seconds;
        }
        let there = me.pool.is_some() || self.rests < self.rules.key_stays && me.pose.mode != Mode::Air;
        let clear = !hidden(self.at);
        self.clear = if self.share == 0.0 { f32::from(clear) } else { near(self.clear, clear, 0.35) };
        // It fills with colour first, and fades then.
        self.share = if me.drinks { near(self.share, false, 0.55) } else { near(self.share, there, 0.22) };
        self.drinks = if self.share == 0.0 { 0.0 } else { near(self.drinks, me.drinks, 0.12) };
        self.off *= (-9.0 * seconds).exp();
    }

    /// For a picture of so many pixels.
    pub fn draw(&self, camera: &Camera, size: [f32; 2], signs: &mut Vec<Sign>, lines: &mut Vec<Line>) {
        let [width, height] = size;
        let Some(Vec2 { x, y }) = spot(camera, width / height, self.at + self.off.as_dvec3()) else { return };
        let there = smoothstep(0.0, 1.0, self.share) * smoothstep(0.0, 1.0, self.clear);
        if there > 0.0 {
            let at = [(x + 1.0) * 0.5 * width, (y + 1.0) * 0.5 * height];
            let on = smoothstep(0.0, 1.0, self.drinks);
            Key { at, middle: at[1] - above(&self.rules, height), share: there, on, text: "HOLD TO DRINK" }.draw(
                &self.rules,
                height,
                signs,
                lines,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dragon_core::TICK;
    use protocol::{Command, Steer};

    use super::*;
    use crate::game::Game;
    use crate::symbols;

    const SIZE: [f32; 2] = [1920.0, 1080.0];

    /// Stands at the shore of the lake in the real game: the key is on the water, never jumps, and is gone while
    /// the dragon drinks.
    #[test]
    fn the_key_is_on_the_water_until_the_dragon_drinks() {
        let mut game = Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let island = game.scene.island.clone();
        let [x, z] = island.info.lake.middle.map(f64::from);
        let shore = (0..2000).map(|i| DVec3::new(x, 0.0, z + 0.25 * f64::from(i))).find(|p| island.water(p.x, p.z).is_none()).unwrap();
        let at = shore + DVec3::Z * 4.0;
        game.send(Command::Move(at.with_y(f64::from(island.height(at.x, at.z)) + 0.5)));
        game.steer(Steer { aim: Vec3::NEG_Z, ..Default::default() });
        let mut pools = Pools::new(game.defs.flock_mark);
        let (mut before, mut seen, mut drinks) = (None::<DVec3>, 0, 0);
        for tick in 0..60 * 14 {
            let shown = game.pass(TICK);
            let me = game.me(&shown).unwrap();
            pools.follow(Some(me), |_| false, TICK as f32);
            let own = me.pose.position;
            let camera = Camera { eye: own + DVec3::new(0.0, 4.0, 9.0), yaw: 0.0, pitch: -0.3, roll: 0.0, view: Camera::VIEW };
            let (mut signs, mut lines) = (Vec::new(), Vec::new());
            pools.draw(&camera, SIZE, &mut signs, &mut lines);
            if pools.share == 1.0 && !me.drinks {
                seen += 1;
                assert_eq!(signs.iter().filter(|sign| sign.path == symbols::RING).count(), 1);
                assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["E", "HOLD TO DRINK"]);
                let [x, y] = lines[0].at;
                assert!((600.0..1320.0).contains(&x) && (300.0..1000.0).contains(&y), "{x} {y}");
                assert!(island.fresh(pools.at.x, pools.at.z).is_some());
            }
            let now = (pools.share > 0.0).then(|| pools.at + pools.off.as_dvec3());
            if let (Some(now), Some(before)) = (now, before) {
                assert!(now.distance(before) < 0.6, "{:.2} m in a tick at {tick}", now.distance(before));
            }
            before = now;
            if me.drinks {
                drinks += 1;
                assert!(drinks < 60 || signs.is_empty() && lines.is_empty());
            }
            game.hunt(seen > 60);
        }
        assert!(seen > 60 && drinks > 150, "{seen} {drinks}");
        pools.follow(None, |_| false, TICK as f32);
        assert_eq!(pools.share, 0.0);
    }
}
