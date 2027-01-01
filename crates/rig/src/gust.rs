//! The wind of a dodge: the air that the wings push away, what that blows up from the ground and out of the trees nearby,
//! and how hard the air tears at the tips of the wings, which leaves threads of mist there.
//!
//! Nothing here moves anybody. It all follows from the snapshots: a dodge begins in the tick in which the dragon can no
//! longer throw itself aside, and it goes where the velocity jumps to.

use std::collections::HashMap;

use dragon_core::glam::{Affine3A, DVec3, Vec3};
use dragon_core::{EntityId, smoothstep};
use flight::Anatomy;
use flight::anatomy::{GRAVITY, size_of};
use protocol::{Dragon, Mode};
use world::island::Island;
use world::trunks::Trunks;

use crate::crash::{Puff, Stuff, stuff};
use crate::{Figure, Rig};

/// How much faster it is at least in the first tick of a dodge, in units. A gentle turn never does that.
const JUMPS: f32 = 0.5;
/// When the wings push the air, in the pace of the dragon since the dodge began, and how hard: as they throw it aside, and as
/// they catch it again.
const BEATS: [(f32, f32); 2] = [(0.10, 1.0), (1.22, 0.55)];
/// How fast that air goes, in units.
const BLOWS: f32 = 3.2;
/// It moves the ground from so many sizes above, and leaves from so far away, of so many crowns at most.
const LOW: f32 = 8.0;
const LEAVES: f32 = 6.5;
const CROWNS: usize = 3;
/// When the air begins to tear at the tips, is at its hardest, lets go and is calm again, in the pace of the dragon.
const TEARS: [f32; 4] = [0.0, 0.14, 1.25, 1.95];

/// Where threads of mist come off a wing: how far that is from the wrist to the tip, how much there is, and how many sizes
/// it is wide.
const THREADS: [[f32; 3]; 3] = [[1.0, 1.0, 0.085], [0.72, 0.30, 0.065], [0.0, 0.36, 0.070]];

/// A place on a wing that leaves a thread of mist.
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    /// Metres from the position of the dragon.
    pub at: Vec3,
    /// From 0 to 1, where the air tears the hardest.
    pub much: f32,
    /// Sizes.
    pub wide: f32,
}

impl Rig {
    /// Where the air tears at a dragon as [`Self::bones`] places it.
    pub fn tips(&self, anatomy: &Anatomy, figure: &Figure, bones: &[Affine3A]) -> Vec<Tip> {
        let limbs = self.limbs(anatomy, figure, bones);
        // The hands are the outer half of each wing.
        let hands = [limbs[limbs.len() - 3], limbs[limbs.len() - 1]];
        let tips = hands.iter().flat_map(|hand| {
            let [wrist, tip] = hand.ends;
            THREADS.map(|[out, much, wide]| Tip { at: wrist.lerp(tip, out), much, wide })
        });
        tips.collect()
    }
}

#[derive(Clone, Copy, Default)]
struct Track {
    snaps: bool,
    velocity: Vec3,
    /// When the last dodge began, which way it goes, and how often the wings have pushed the air since then.
    dodge: Option<(f64, Vec3)>,
    beats: usize,
}

/// Follows all dragons.
#[derive(Default)]
pub struct Gusts(HashMap<EntityId, Track>);

impl Gusts {
    /// Looks at a dragon once in each tick. Gives the way of a dodge that begins now.
    pub fn follow(&mut self, island: &Island, trunks: &Trunks, now: &Dragon, time: f64, puffs: &mut Vec<Puff>) -> Option<Vec3> {
        let size = size_of(now.mass);
        let unit = (GRAVITY * size).sqrt();
        let track = self.0.entry(now.id).or_default();
        let old = std::mem::replace(track, Track { snaps: now.fight.snaps, velocity: now.velocity, ..*track });
        let flies = now.pose.mode == Mode::Air && now.fight.clinch.is_none();
        let change = now.velocity - old.velocity;
        let begins = flies && old.snaps && !now.fight.snaps && change.length() > JUMPS * unit;
        if begins {
            (track.dodge, track.beats) = (Some((time, change.normalize())), 0);
        }
        let (from, way) = track.dodge?;
        // Someone may have loaded an older save.
        let since = (time - from) as f32 / (size / GRAVITY).sqrt();
        if since < 0.0 || !flies || since > TEARS[3] {
            track.dodge = None;
            return None;
        }
        if let Some((_, hard)) = BEATS.get(track.beats).filter(|(when, _)| since >= *when) {
            // The first beat pushes the air away from where it goes, and the last one to where it still flies.
            let to = if track.beats == 0 { -way } else { way };
            track.beats += 1;
            blow(island, trunks, now, (to, *hard), size, puffs);
        }
        begins.then_some(way)
    }

    /// How hard the air tears at the tips of its wings, from 0 to 1.
    pub fn tears(&self, dragon: &Dragon, time: f64) -> f32 {
        let Some((from, _)) = self.0.get(&dragon.id).and_then(|track| track.dodge) else { return 0.0 };
        let since = (time - from) as f32 / (size_of(dragon.mass) / GRAVITY).sqrt();
        let [begins, full, fades, ends] = TEARS;
        smoothstep(begins, full, since) * smoothstep(ends, fades, since)
    }

    /// Forgets dragons that are gone.
    pub fn keep(&mut self, all: &[Dragon]) {
        self.0.retain(|id, _| all.iter().any(|dragon| dragon.id == *id));
    }
}

/// The wings push the air that way, which also moves what is near.
fn blow(island: &Island, trunks: &Trunks, now: &Dragon, (way, hard): (Vec3, f32), size: f32, puffs: &mut Vec<Puff>) {
    let unit = (GRAVITY * size).sqrt();
    let chest = now.pose.position + (now.pose.ahead() * 1.3 * size).as_dvec3();
    let along = way * (BLOWS * unit * hard);
    let right = now.pose.turn * Vec3::X;
    // Each wing has its own part of the air.
    for side in [1.0, -1.0] {
        let at = chest + ((right * (side * 2.1) + way * 0.9) * size).as_dvec3();
        puffs.push(Puff { at, out: way, along, wide: 1.5 * size, strong: 0.35 + 0.65 * hard, stuff: Stuff::Air, blown: true });
    }
    if island.in_cave(chest) {
        return;
    }

    let level = |at: DVec3| {
        let land = f64::from(island.height(at.x, at.z));
        island.water(at.x, at.z).map_or(land, |water| land.max(water.into()))
    };
    let high = (chest.y - level(chest)) as f32 / size;
    let near = smoothstep(LOW, 0.4 * LOW, high);
    if near > 0.0 {
        // The air comes down, and runs apart on the ground.
        let flat = way.with_y(0.0);
        for (side, far) in [(1.0, 2.6), (-1.0, 2.6), (0.0, 1.0)] {
            let off = right.with_y(0.0).normalize_or_zero() * side;
            let at = chest + ((off * far + flat * (0.35 * high)) * size).as_dvec3();
            let at = at.with_y(level(at));
            let along = (off * 0.8 + flat) * (0.55 * BLOWS * unit * hard);
            let (strong, stuff) = (near * (0.25 + 0.75 * hard), stuff(island, trunks, at, Vec3::Y));
            puffs.push(Puff { at, out: Vec3::Y, along, wide: 1.6 * size, strong, stuff, blown: true });
        }
    }

    // The nearest crowns lose a few leaves, on the side where the dragon is.
    let reach = LEAVES * size;
    let edges = trunks.crowns(chest).into_iter().map(|crown| {
        let middle = crown.foot.as_dvec3().with_y(f64::from(crown.foot.y + 0.6 * crown.height));
        let to = chest - middle;
        let at = middle + to / f64::from(crown.out(chest.as_vec3()).max(1.0));
        (chest.distance(at) as f32, at, to.as_vec3().normalize_or(Vec3::Y))
    });
    let mut near: Vec<_> = edges.filter(|(far, ..)| *far < reach).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (far, at, out) in near.into_iter().take(CROWNS) {
        let strong = hard * smoothstep(reach, 0.3 * reach, far);
        puffs.push(Puff { at, out, along: 0.5 * along, wide: 1.2 * size, strong, stuff: Stuff::Leaves, blown: true });
    }
}

#[cfg(test)]
mod tests {
    use dragon_core::TICK;
    use flight::anatomy::{ADULT, HATCHLING};

    use super::*;
    use crate::crash::tests::{flies, land};

    /// A dragon that throws itself to the right, some sizes above a place.
    fn dodges(place: &str, mass: f32, high: f32) -> (Vec<Puff>, Vec<Vec3>, Vec<f32>) {
        let (island, trunks) = land();
        let size = size_of(mass);
        let ground = island.place(place).unwrap();
        let ground = ground.with_y(f64::from(island.height(ground.x, ground.z)));
        let mut one = Dragon { mass, ..flies(ground + DVec3::Y * f64::from(high * size)) };
        one.velocity = Vec3::NEG_Z * 20.0;
        one.fight.snaps = true;
        let (mut gusts, mut puffs, mut ways, mut tears) = (Gusts::default(), Vec::new(), Vec::new(), Vec::new());
        for tick in 0..180 {
            let time = f64::from(tick) * TICK;
            if tick == 30 {
                one.velocity += Vec3::X * 1.6 * (GRAVITY * size).sqrt();
                one.fight.snaps = false;
            }
            ways.extend(gusts.follow(&island, &trunks, &one, time, &mut puffs));
            tears.push(gusts.tears(&one, time));
        }
        gusts.keep(&[]);
        assert!(gusts.0.is_empty());
        (puffs, ways, tears)
    }

    #[test]
    fn a_dodge_pushes_the_air_away_and_leaves_threads() {
        for mass in [ADULT, HATCHLING] {
            let (puffs, ways, tears) = dodges("meadow", mass, 60.0);
            assert!(ways.len() == 1 && ways[0].distance(Vec3::X) < 1e-4, "{ways:?}");
            assert!(puffs.len() == 4 && puffs.iter().all(|puff| puff.stuff == Stuff::Air), "{puffs:?}");
            assert!(puffs[0].along.x < 0.0 && puffs[2].along.x > 0.0 && puffs[2].strong < puffs[0].strong);
            // It comes at once, and is over within a second and a half.
            assert!(tears[..31].iter().all(|much| *much == 0.0) && tears[38] > 0.9, "{tears:?}");
            assert!(tears[90 + 30..].iter().all(|much| *much == 0.0));
        }
    }

    #[test]
    fn low_over_the_ground_it_blows_up_what_lies_there() {
        let kinds = |place: &str, high: f32| {
            let kinds: Vec<_> = dodges(place, ADULT, high).0.iter().map(|puff| (puff.stuff, puff.strong)).collect();
            kinds.into_iter().filter(|(stuff, _)| ![Stuff::Air, Stuff::Leaves].contains(stuff)).collect::<Vec<_>>()
        };
        let low = kinds("meadow", 3.0);
        assert!(low.len() == 6 && low.iter().all(|(stuff, _)| *stuff == Stuff::Earth), "{low:?}");
        assert!(kinds("beach", 3.0).iter().any(|(stuff, _)| *stuff == Stuff::Sand));
        let higher = kinds("meadow", 6.0);
        assert!(!higher.is_empty() && higher[0].1 < low[0].1, "{higher:?}");
        assert!(kinds("meadow", 9.0).is_empty());
    }

    #[test]
    fn close_above_a_wood_leaves_come_off_the_crowns() {
        let (island, trunks) = land();
        let place = island.place("meadow").unwrap();
        // The nearest tree to it that stands among others.
        let mut around = (0..4000).map(|i| place + DVec3::new(f64::from(i % 63) * 20.0 - 620.0, 0.0, f64::from(i / 63) * 20.0 - 620.0));
        let wood = around.find(|at| trunks.top(*at, 9.0).is_some_and(|top| trunks.crowns(at.with_y(top)).len() > 6)).unwrap();
        let top = trunks.top(wood, 9.0).unwrap();
        let leaves = |high: f64| {
            let mut puffs = Vec::new();
            blow(&island, &trunks, &flies(wood.with_y(top + high)), (Vec3::NEG_X, 1.0), size_of(ADULT), &mut puffs);
            puffs.retain(|puff| puff.stuff == Stuff::Leaves);
            puffs
        };
        let low = leaves(4.0);
        assert!((1..=CROWNS).contains(&low.len()) && low[0].strong > 0.4, "{low:?}");
        // They begin where the crown ends, and not deep in it. How a tree leans moves that a little.
        for Puff { at, .. } in &low {
            let out = trunks.crowns(*at).iter().map(|crown| (crown.out(at.as_vec3()) - 1.0).abs()).fold(f32::MAX, f32::min);
            assert!(out < 0.06, "{out}");
        }
        assert!(leaves(40.0).is_empty());
    }

    /// Whoever only gets tired of its last dodge, turns hard or stands doesn't dodge.
    #[test]
    fn nothing_else_makes_that_wind() {
        let (island, trunks) = land();
        let mut one = flies(island.place("meadow").unwrap() + DVec3::Y * 90.0);
        let (mut gusts, mut puffs) = (Gusts::default(), Vec::new());
        let mut goes = |one: &Dragon, time: f64| gusts.follow(&island, &trunks, one, time, &mut puffs);
        one.fight.snaps = true;
        assert_eq!(goes(&one, 0.0), None);
        one.velocity = Vec3::X * 30.0;
        assert_eq!(goes(&one, TICK), None, "a blow throws it, but it could still dodge");
        one.fight.snaps = false;
        assert_eq!(goes(&one, 2.0 * TICK), None, "it doesn't go anywhere");
        one.fight.snaps = true;
        goes(&one, 3.0 * TICK);
        one.pose.mode = Mode::Ground;
        (one.fight.snaps, one.velocity) = (false, Vec3::ZERO);
        assert_eq!(goes(&one, 4.0 * TICK), None);
        assert!(puffs.is_empty());
    }
}
