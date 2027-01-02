//! What fire does to the looks of the dragons that it hits: which pieces of them burn, how black their skin gets, and where
//! the breath of others lands on them. All of it is only for the eye.

use std::collections::HashMap;

use dragon_core::glam::{Vec3, Vec3A};
use dragon_core::{EntityId, TICK, smoothstep};
use flight::hide::PIECES;
use flight::strike::{Piece, closest};
use flight::{Anatomy, Hide, Pose};
use protocol::fireball::Struck;
use protocol::{Blast, Dragon, Mode, Snapshot};

use crate::crash::Felt;
use crate::limbs::Limb;

/// Pieces that hang together, see [`flight::hide`]: from the hips to the head, the tail, and both wings.
const NEXT: [(usize, usize); PIECES - 1] =
    [(0, 1), (1, 2), (2, 3), (3, 4), (0, 5), (5, 6), (6, 7), (7, 8), (8, 9), (1, 10), (10, 11), (1, 12), (12, 13)];
/// How much hotter and blacker a drop makes the piece that it hits.
const HEATS: f32 = 0.075;
const BLACKENS: f32 = 0.012;
/// The same for each second that a piece is as hot as can be.
const BURNT: f32 = 0.12;
/// Fire goes on to the next piece until that has this share of the heat, and so much of the rest of it in a second.
const SPREADS: (f32, f32) = (0.55, 1.6);
/// Seconds in which most of the heat goes while somebody still burns, and what is left of it until that is over.
const COOLS: f32 = 2.4;
const STAYS: f32 = 0.34;
/// The same once nothing burns any more.
const GOES_OUT: f32 = 0.28;
/// Seconds until rain and wind have cleaned the blackest skin, and water.
const CLEARS: f32 = 60.0;
const WASHES: f32 = 4.0;
/// Metres from the middle of a burst of an adult at which skin still catches fire.
const BURSTS: f32 = 6.0;
/// Drops in a tick that are a whole jet, and seconds in which one sees that it lands or stops.
const WHOLE: f32 = 1.5;
const EASES: f32 = 0.11;
/// How hard the own dragon feels it when the breath of another one hits it, while that goes on, and while its own breath
/// lands on somebody.
const PUSHED: f32 = 0.10;
const SHAKES: f32 = 0.30;
const LANDS: f32 = 0.12;

/// A drop of the breath of one dragon that has hit another one in the last tick.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub by: EntityId,
    pub on: EntityId,
    /// See [`flight::Hide`].
    pub piece: usize,
    /// From the position of the one that was hit.
    pub at: Vec3,
    /// The way in which it came, and how old it was, from 0 to 1.
    pub way: Vec3,
    pub age: f32,
}

/// From 0 to 1 for each piece of a dragon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skin {
    pub heat: [f32; PIECES],
    pub soot: [f32; PIECES],
}

/// Where the breath of one dragon lands on another one.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub by: EntityId,
    pub on: EntityId,
    /// As the hips of the one that is hit see it.
    at: Vec3,
    way: Vec3,
    /// How much of it lands on each piece. All together are 1.
    pieces: [f32; PIECES],
    pub age: f32,
    /// How much of the jet that is, from 0 to 1.
    pub strong: f32,
}

/// How far each piece of a dragon is drawn from where the simulation has it, which is not the same for the young. `limbs`
/// are the drawn ones.
pub fn apart(anatomy: &Anatomy, pose: &Pose, limbs: &[Limb]) -> [Vec3; PIECES] {
    let hide = Hide::new(anatomy, pose);
    let middle = |piece: &Piece| Vec3::from(piece.ends[0] + piece.ends[1]) / 2.0;
    std::array::from_fn(|i| (limbs[i].ends[0] + limbs[i].ends[1]) / 2.0 - middle(&hide.pieces[i]))
}

impl Spot {
    /// From the position of that dragon, and the way in which the jet comes. `apart` is what [`apart`] says of it.
    pub fn on(&self, dragon: &Dragon, apart: &[Vec3; PIECES]) -> (Vec3, Vec3) {
        let off: Vec3 = apart.iter().zip(self.pieces).map(|(off, much)| *off * much).sum();
        (dragon.pose.turn * self.at + off, dragon.pose.turn * self.way)
    }
}

/// All of that for all dragons.
#[derive(Clone, Debug, Default)]
pub struct Scorched {
    skins: HashMap<EntityId, Skin>,
    pub spots: Vec<Spot>,
}

impl Skin {
    fn burns(&mut self, burns: bool, wet: bool) {
        let dt = TICK as f32;
        if burns {
            // Whatever set fire to it, something burns.
            if self.heat.iter().all(|heat| *heat < 0.5 * STAYS) {
                (0..3).for_each(|i| self.heat[i] = self.heat[i].max(STAYS));
            }
            let before = self.heat;
            for (a, b) in NEXT.into_iter().flat_map(|(a, b)| [(a, b), (b, a)]) {
                self.heat[b] += (SPREADS.0 * before[a] - before[b]).max(0.0) * SPREADS.1 * dt;
            }
        }
        for (heat, soot) in self.heat.iter_mut().zip(&mut self.soot) {
            let cooler = *heat * (-dt / if burns { COOLS } else { GOES_OUT }).exp();
            *heat = if burns { cooler.max(heat.min(STAYS)) } else { (cooler - 0.02 * dt).max(0.0) };
            *heat = if wet { 0.0 } else { heat.min(1.0) };
            *soot = (*soot + BURNT * *heat * dt - dt / if wet { WASHES } else { CLEARS }).clamp(0.0, 1.0);
        }
    }

    fn clean(&self) -> bool {
        self.heat.iter().chain(&self.soot).all(|much| *much < 1e-3)
    }

    /// A ball of fire bursts near it.
    fn bursts(&mut self, dragon: &Dragon, blast: &Blast) {
        let reach = BURSTS * blast.size;
        let at = Vec3A::from((blast.at - dragon.pose.position).as_vec3());
        let hide = Hide::new(&Anatomy::new(dragon.mass), &dragon.pose);
        for (i, piece) in hide.pieces.iter().enumerate() {
            let (_, there) = closest([at, at], piece.ends);
            let much = smoothstep(reach, 0.35 * reach, at.distance(there) - piece.radius);
            self.heat[i] = self.heat[i].max(much);
            self.soot[i] = (self.soot[i] + 0.45 * much).min(1.0);
        }
    }
}

impl Scorched {
    /// Goes a tick on, with everything that was hit in it. `flames` says which effects are flames. Says what the dragon `me`
    /// feels of that.
    pub fn tick(&mut self, now: &Snapshot, hits: &[Hit], me: Option<EntityId>, flames: impl Fn(&Dragon) -> bool) -> Vec<Felt> {
        let mut felt = Vec::new();
        for hit in hits {
            let skin = self.skins.entry(hit.on).or_default();
            skin.heat[hit.piece] = (skin.heat[hit.piece] + HEATS).min(1.0);
            skin.soot[hit.piece] = (skin.soot[hit.piece] + BLACKENS).min(1.0);
        }
        for dragon in &now.dragons {
            let burns = flames(dragon);
            for blast in &now.blasts {
                let near =
                    blast.at.distance(dragon.pose.position) < f64::from(BURSTS * blast.size + 9.0 * flight::anatomy::size_of(dragon.mass));
                if blast.on == Struck::Dragon(dragon.id) || near && burns {
                    self.skins.entry(dragon.id).or_default().bursts(dragon, blast);
                }
            }
            if burns {
                self.skins.entry(dragon.id).or_default();
            }
            if let Some(skin) = self.skins.get_mut(&dragon.id) {
                skin.burns(burns, dragon.pose.mode == Mode::Water);
            }
        }
        self.skins.retain(|id, skin| !skin.clean() && now.dragons.iter().any(|dragon| dragon.id == *id));
        self.land(now, hits, me, &mut felt);
        felt
    }

    fn land(&mut self, now: &Snapshot, hits: &[Hit], me: Option<EntityId>, felt: &mut Vec<Felt>) {
        let ease = 1.0 - (-TICK as f32 / EASES).exp();
        let mut pairs: Vec<_> = hits.iter().map(|hit| (hit.by, hit.on)).collect();
        pairs.sort();
        pairs.dedup();
        for spot in &mut self.spots {
            if !pairs.contains(&(spot.by, spot.on)) {
                spot.strong -= spot.strong * ease;
            }
        }
        for (by, on) in pairs {
            let Some(dragon) = now.dragons.iter().find(|dragon| dragon.id == on) else { continue };
            let own = hits.iter().filter(|hit| (hit.by, hit.on) == (by, on));
            let count = own.clone().count() as f32;
            let mean = |of: fn(&Hit) -> Vec3| dragon.pose.turn.inverse() * (own.clone().map(of).sum::<Vec3>() / count);
            let (at, way) = (mean(|hit| hit.at), mean(|hit| hit.way).normalize_or(Vec3::NEG_Z));
            let age = own.clone().map(|hit| hit.age).sum::<f32>() / count;
            let much = (count / WHOLE).min(1.0);
            let mut pieces = [0.0; PIECES];
            own.clone().for_each(|hit| pieces[hit.piece] += 1.0 / count);
            let spot = match self.spots.iter_mut().find(|spot| (spot.by, spot.on) == (by, on)) {
                Some(spot) => spot,
                None => {
                    if me == Some(on) {
                        felt.push(Felt { way: dragon.pose.turn * way, hard: PUSHED });
                    }
                    self.spots.push(Spot { by, on, at, way, pieces, age, strong: 0.0 });
                    self.spots.last_mut().expect("it was just made")
                }
            };
            // The more drops, the more they say about where all of them land.
            let moves = (ease * much).max(1.0 - smoothstep(0.0, 0.3, spot.strong));
            spot.at += (at - spot.at) * moves;
            spot.way = (spot.way + (way - spot.way) * moves).normalize_or(way);
            spot.age += (age - spot.age) * moves;
            spot.pieces.iter_mut().zip(pieces).for_each(|(much, new)| *much += (new - *much) * moves);
            spot.strong += (much - spot.strong) * ease;
            let shakes = if me == Some(on) { SHAKES } else { LANDS };
            if me == Some(on) || me == Some(by) {
                felt.push(Felt { way: Vec3::ZERO, hard: shakes * spot.strong });
            }
        }
        self.spots.retain(|spot| spot.strong > 0.01 && now.dragons.iter().any(|dragon| dragon.id == spot.on));
    }

    /// What burns on a dragon, and its soot. None if there is nothing of both.
    pub fn of(&self, id: EntityId) -> Option<&Skin> {
        self.skins.get(&id)
    }

    /// Forgets everything, because the world is another one now.
    pub fn clear(&mut self) {
        self.skins.clear();
        self.spots.clear();
    }
}

#[cfg(test)]
mod tests {
    use dragon_core::glam::DVec3;

    use super::*;
    use crate::crash::tests::flies;

    const ME: EntityId = EntityId(1);
    const OTHER: EntityId = EntityId(2);

    fn flames(dragon: &Dragon) -> bool {
        !dragon.effects.is_empty()
    }

    fn world(burns: bool) -> Snapshot {
        let dragon = |id: EntityId| {
            let mut dragon = Dragon { id, ..flies(DVec3::Y * 50.0) };
            if burns && id == OTHER {
                dragon.effects.push(protocol::Effect { which: 0, power: 1.0, left: 1.0 });
            }
            dragon
        };
        Snapshot { dragons: vec![dragon(ME), dragon(OTHER)], ..Default::default() }
    }

    #[test]
    fn what_fire_hits_burns_there_and_gets_black() {
        let mut scorched = Scorched::default();
        let hit = Hit { by: ME, on: OTHER, piece: 2, at: Vec3::Y, way: Vec3::NEG_Z, age: 0.2 };
        for _ in 0..60 {
            scorched.tick(&world(true), &[hit, hit], Some(ME), flames);
        }
        let skin = *scorched.of(OTHER).unwrap();
        assert!(skin.heat[2] > 0.95 && skin.heat[1] > 0.3 && skin.heat[9] < 0.1, "{:.2?}", skin.heat);
        assert!(skin.soot[2] > 0.4 && scorched.of(ME).is_none());
        assert!(scorched.spots.len() == 1 && scorched.spots[0].strong > 0.95);
        // It goes on burning, and then only the soot is left.
        (0..180).for_each(|_| _ = scorched.tick(&world(true), &[], Some(ME), flames));
        assert!(scorched.of(OTHER).unwrap().heat[2] >= STAYS && scorched.spots.is_empty());
        (0..120).for_each(|_| _ = scorched.tick(&world(false), &[], Some(ME), flames));
        let skin = *scorched.of(OTHER).unwrap();
        assert!(skin.heat[2] == 0.0 && skin.soot[2] > 0.4);
        (0..60 * (CLEARS as u32 + 1)).for_each(|_| _ = scorched.tick(&world(false), &[], Some(ME), flames));
        assert!(scorched.of(OTHER).is_none());
    }

    #[test]
    fn whoever_is_hit_feels_a_push_and_then_shakes() {
        let hit = |by, on| [Hit { by, on, piece: 1, at: Vec3::Y, way: Vec3::NEG_Z, age: 0.2 }; 2];
        let mut scorched = Scorched::default();
        let first = scorched.tick(&world(false), &hit(OTHER, ME), Some(ME), flames);
        assert!(first[0].way.z < -0.99 && first[1].way == Vec3::ZERO);
        let next = scorched.tick(&world(false), &hit(OTHER, ME), Some(ME), flames);
        assert!(next.len() == 1 && next[0].way == Vec3::ZERO && next[0].hard > first[1].hard);
        // Whoever breathes only feels a little of it.
        let mut scorched = Scorched::default();
        let own: Vec<_> = (0..60).flat_map(|_| scorched.tick(&world(false), &hit(ME, OTHER), Some(ME), flames)).collect();
        assert!(own.iter().all(|felt| felt.way == Vec3::ZERO && felt.hard <= LANDS));
        assert!(scorched.tick(&world(false), &hit(ME, OTHER), None, flames).is_empty());
    }
}
