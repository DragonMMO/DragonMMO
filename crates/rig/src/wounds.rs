//! What claws do to the skin of a dragon that they go over: four torn lines for each paw, which close again after a while,
//! and scales that fly off. All of it is only for the eye.

use std::collections::HashMap;

use dragon_core::glam::{Mat3A, Vec3, Vec3A};
use dragon_core::{EntityId, smoothstep};
use flight::anatomy::{ROOT, size_of};
use flight::strike::closest;
use flight::{Anatomy, Hide};
use protocol::combat::{Blow, Scratch};
use protocol::{Dragon, Snapshot};

use crate::crash::{Felt, Puff, Stuff};

/// Seconds until nothing is left of one, and how many of them one sees on a dragon at most.
const CLOSES: f64 = 80.0;
pub const MOST: usize = 6;
/// How long the lines are to both sides, and how far they are from each other: from a swipe, and from a rake with both.
const LONG: [f32; 2] = [0.44, 0.66];
const GAPS: [f32; 2] = [0.088, 0.092];
/// The middle of those from the right paw of a rake, on the model at rest, and the way out of the skin there.
const RAKED: Vec3A = Vec3A::new(0.25, 2.34, 0.16);
const RAKED_OUT: Vec3A = Vec3A::new(0.56, 0.83, 0.0);
/// How far apart those of several swipes at one place are, and how differently they go, in radians.
const SPREADS: f32 = 0.70;
const TURNS: f32 = 0.9;
/// How fast scales fly along with the claws, in sizes per second.
const FLINGS: f32 = 3.2;
/// How hard the own dragon feels that.
const FEELS: [f32; 2] = [0.24, 0.62];

/// Where claws went over a dragon, on its model at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wound {
    /// The middle of the lines, which way they go, and out of the skin.
    pub at: Vec3,
    pub along: Vec3,
    pub out: Vec3,
    /// Half as long as they are, and how far they are from each other.
    pub long: f32,
    pub gap: f32,
    /// 1 when they are new, and 0 when nothing is left of them.
    pub fresh: f32,
    /// Another number for each, from 0 to 1.
    pub luck: f32,
}

#[derive(Default)]
struct Skin {
    /// How many blows it had taken.
    count: u32,
    /// The wounds, and when they came.
    wounds: Vec<(f64, Wound)>,
}

/// Follows all dragons.
#[derive(Default)]
pub struct Wounds(HashMap<EntityId, Skin>);

impl Wounds {
    /// Looks at all dragons once in each tick. Says what the dragon `me` feels.
    pub fn follow(&mut self, now: &Snapshot, me: Option<EntityId>, puffs: &mut Vec<Puff>) -> Option<Felt> {
        let mut felt = None;
        for dragon in &now.dragons {
            let count = dragon.fight.blow.map_or(0, |blow| blow.count);
            // What happened before it came into view doesn't count.
            let skin = self.0.entry(dragon.id).or_insert(Skin { count, wounds: Vec::new() });
            let new = std::mem::replace(&mut skin.count, count) < count;
            skin.wounds.retain(|(from, _)| (0.0..CLOSES).contains(&(now.time - from)));
            let Some((blow, scratch)) = dragon.fight.blow.filter(|_| new).and_then(|blow| Some((blow, blow.scratch?))) else { continue };
            let size = size_of(dragon.mass);
            let hard = FEELS[usize::from(scratch.both)];
            for wound in torn(dragon, &blow, &scratch) {
                skin.wounds.push((now.time, wound.0));
                let along = dragon.velocity + scratch.along * (FLINGS * size * (1.0 + hard));
                let (at, strong) = (dragon.pose.position + wound.1[0].as_dvec3(), 0.36 + 0.5 * hard);
                puffs.push(Puff { at, out: wound.1[1], along, wide: 0.62 * size, strong, stuff: Stuff::Scales, blown: false });
            }
            let old = skin.wounds.len().saturating_sub(MOST);
            skin.wounds.drain(..old);
            if me == Some(dragon.id) {
                felt = Some(Felt { way: scratch.along, hard });
            }
        }
        self.0.retain(|id, _| now.dragons.iter().any(|dragon| dragon.id == *id));
        felt
    }

    /// What one sees of them on a dragon.
    pub fn of(&self, id: EntityId, time: f64) -> impl Iterator<Item = Wound> {
        let fresh = move |from: f64| smoothstep(1.0, 0.25, ((time - from) / CLOSES) as f32);
        self.0.get(&id).into_iter().flat_map(|skin| &skin.wounds).map(move |&(from, wound)| Wound { fresh: fresh(from), ..wound })
    }

    /// Forgets everything, because the world is another one now.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The wounds from one blow, and for each of them where that is from the position of the dragon, and the way out of it.
fn torn(dragon: &Dragon, blow: &Blow, scratch: &Scratch) -> Vec<(Wound, [Vec3; 2])> {
    let anatomy = Anatomy::new(dragon.mass);
    let places = dragon.pose.places(&anatomy);
    let which = usize::from(scratch.both);
    let luck = (blow.count as f32 * 0.618).fract();
    let body = usize::from(scratch.body);
    let turn = places.turn[body];
    let wound = |at: Vec3A, out: Vec3A, along: Vec3A, luck: f32| {
        let along = (along - out * along.dot(out)).try_normalize().unwrap_or_else(|| out.any_orthonormal_vector());
        Wound { at: at.into(), along: along.into(), out: out.into(), long: LONG[which], gap: GAPS[which], fresh: 1.0, luck }
    };
    if scratch.both {
        let of = |side: f32| {
            let mirror = Vec3A::new(side, 1.0, 1.0);
            let (at, out) = (RAKED * mirror, (RAKED_OUT * mirror).normalize());
            let there = places.point(body, (at - ROOT) * anatomy.size - anatomy.hinges[body].at);
            // Both paws pull a little outward.
            let along = Vec3A::new(0.16 * side, 0.0, 1.0);
            (wound(at, out, along, (luck + 0.31 * side).rem_euclid(1.0)), [there, turn * out].map(Vec3::from))
        };
        return vec![of(1.0), of(-1.0)];
    }
    // The skin that is the closest to where the claws were.
    let at = Vec3A::from(blow.at);
    let hide = Hide::new(&anatomy, &dragon.pose);
    let gap = |piece: &&flight::strike::Piece| closest([at, at], piece.ends).1.distance(at) - piece.radius;
    let Some(piece) = hide.pieces.iter().filter(|piece| piece.body == body).min_by(|a, b| gap(a).total_cmp(&gap(b))) else {
        return Vec::new();
    };
    let middle = closest([at, at], piece.ends).1;
    let out = (at - middle).normalize_or(Vec3A::Y);
    let there = middle + out * piece.radius;
    let rest = (turn.transpose() * (there - places.at[body]) + anatomy.hinges[body].at) / anatomy.size + ROOT;
    let back = |way: Vec3A| turn.transpose() * way;
    // Two dragons that stand still would always hit the same place, and no two blows are the same.
    let axis = back((piece.ends[1] - piece.ends[0]).normalize_or(Vec3A::Z));
    let other = (blow.count as f32 * 0.755).fract();
    let rest = rest + axis * (SPREADS * (luck - 0.5));
    let along = Mat3A::from_axis_angle(back(out).into(), TURNS * (other - 0.5)) * back(scratch.along.into());
    vec![(wound(rest, back(out), along, luck), [there, out].map(Vec3::from))]
}

#[cfg(test)]
mod tests {
    use dragon_core::glam::DVec3;
    use flight::anatomy::CHEST;

    use super::*;
    use crate::crash::tests::flies;

    const ME: EntityId = EntityId(1);

    fn world(time: f64, count: u32, both: bool) -> Snapshot {
        let mut dragon = Dragon { id: ME, ..flies(DVec3::Y * 50.0) };
        let anatomy = Anatomy::new(dragon.mass);
        let chest = dragon.pose.places(&anatomy).point(CHEST, Vec3A::new(0.6, 0.0, 0.0) * anatomy.size);
        let scratch = Scratch { body: CHEST as u8, along: Vec3::Z, both };
        let blow = Blow { count, by: EntityId(2), part: flight::Part::Body, at: chest.into(), harm: 0.1, scratch: Some(scratch) };
        dragon.fight.blow = (count > 0).then_some(blow);
        Snapshot { time, dragons: vec![dragon], ..Default::default() }
    }

    #[test]
    fn claws_leave_lines_on_the_side_that_they_hit_and_those_close_again() {
        let (mut wounds, mut puffs) = (Wounds::default(), Vec::new());
        assert!(wounds.follow(&world(1.0, 0, false), Some(ME), &mut puffs).is_none());
        let felt = wounds.follow(&world(1.1, 1, false), Some(ME), &mut puffs).unwrap();
        assert!(felt.way == Vec3::Z && puffs.len() == 1 && puffs[0].stuff == Stuff::Scales);
        let wound = wounds.of(ME, 1.1).next().unwrap();
        // The right side of the chest, and along it.
        assert!((0.3..1.0).contains(&wound.at.x) && (1.4..2.6).contains(&wound.at.y) && wound.out.x > 0.9, "{wound:?}");
        assert!(wound.along.dot(wound.out).abs() < 1e-4 && wound.fresh == 1.0);
        // The same blow only counts once.
        assert!(wounds.follow(&world(1.2, 1, false), Some(ME), &mut puffs).is_none() && puffs.len() == 1);
        assert!(wounds.of(ME, 60.0).next().unwrap().fresh < 0.5);
        wounds.follow(&world(1.2 + CLOSES, 1, false), Some(ME), &mut puffs);
        assert_eq!(wounds.of(ME, 1.2 + CLOSES).count(), 0);
    }

    #[test]
    fn a_rake_tears_both_sides_of_the_back_and_only_the_last_wounds_stay() {
        let (mut wounds, mut puffs) = (Wounds::default(), Vec::new());
        wounds.follow(&world(1.0, 0, true), None, &mut puffs);
        assert!(wounds.follow(&world(1.1, 1, true), None, &mut puffs).is_none());
        let both: Vec<_> = wounds.of(ME, 1.1).collect();
        assert!(both.len() == 2 && both[0].at.x == -both[1].at.x && both.iter().all(|wound| wound.out.y > 0.8 && wound.along.z > 0.9));
        for count in 2..12 {
            wounds.follow(&world(1.0 + 0.1 * f64::from(count), count, false), None, &mut puffs);
        }
        assert_eq!(wounds.of(ME, 2.2).count(), MOST);
    }
}
