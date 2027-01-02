//! What two dragons throw up and feel while they hold each other: the jolt when claws catch, each jerk at them, and the
//! dust that feet and wings raise on the ground.

use std::collections::HashMap;

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, smoothstep};
use flight::anatomy::{GRAVITY, WING, size_of};
use protocol::{Dragon, Mode};
use world::island::Island;
use world::trunks::Trunks;

use crate::crash::{Felt, Puff, stuff};

/// How much faster or slower it is after claws catch when that is as hard as it gets, in units.
const HARDEST: f32 = 5.0;
/// Wings raise dust from the ground that is so far below the root of the tail, in sizes, and beside it.
const WASHES: f32 = 4.5;
const BESIDE: [f32; 2] = [1.6, 3.4];
/// How fast that dust goes, in units.
const BLOWS: f32 = 2.2;

#[derive(Clone, Copy, Default)]
struct Track {
    with: Option<EntityId>,
    /// How often both have jerked at the hold.
    jerks: u32,
    velocity: Vec3,
    feet: [bool; 4],
    wing: f32,
    falls: bool,
}

/// Follows all dragons.
#[derive(Default)]
pub struct Clashes(HashMap<EntityId, Track>);

/// The middle of both wings.
fn wing(dragon: &Dragon) -> f32 {
    WING.iter().map(|&i| 0.5 * dragon.pose.angles[i]).sum()
}

impl Clashes {
    /// Looks at a dragon once in each tick, and at the one that it holds or is held by. Gives what it feels.
    pub fn follow(
        &mut self,
        (island, trunks): (&Island, &Trunks),
        now: &Dragon,
        other: Option<&Dragon>,
        puffs: &mut Vec<Puff>,
    ) -> Option<Felt> {
        let size = size_of(now.mass);
        let unit = (GRAVITY * size).sqrt();
        let known = self.0.contains_key(&now.id);
        let track = self.0.entry(now.id).or_default();
        let clinch = now.fight.clinch;
        let jerks = clinch.map_or(0, |clinch| clinch.jerks) + other.and_then(|other| other.fight.clinch).map_or(0, |clinch| clinch.jerks);
        let feet = now.pose.feet.map(|foot| foot.down >= 0.5);
        let wing = wing(now);
        let old = *track;
        let falls = wing < old.wing;
        *track = Track { with: clinch.map(|clinch| clinch.with), jerks, velocity: now.velocity, feet, wing, falls };
        if !known {
            return None;
        }
        let change = now.velocity - old.velocity;
        let hard = smoothstep(0.0, HARDEST, change.length() / unit);
        let Some(clinch) = clinch else {
            // Claws let go of it.
            return old.with.map(|_| Felt { way: change.normalize_or(Vec3::Y), hard: 0.10 + 0.25 * hard });
        };

        let stands = now.pose.mode == Mode::Ground;
        let puff = |at: DVec3, along: Vec3, wide: f32, strong: f32| {
            let floor = f64::from(island.height(at.x, at.z));
            let level = island.water(at.x, at.z).map_or(floor, |level| floor.max(level.into()));
            let at = at.with_y(level);
            Puff { at, out: Vec3::Y, along, wide: wide * size, strong, stuff: stuff(island, trunks, at, Vec3::Y), blown: false }
        };
        let new = old.with != Some(clinch.with);
        if stands && !island.in_cave(now.pose.position) {
            for (foot, before) in now.pose.feet.iter().zip(old.feet) {
                // Whoever holds somebody with its front paws doesn't stand on them.
                let near = foot.at.y + (now.pose.position.y - f64::from(island.height(now.pose.position.x, now.pose.position.z))) as f32;
                if foot.down >= 0.5 && near < 0.4 * size && (new || !before) {
                    puffs.push(puff(now.pose.position + foot.at.as_dvec3(), now.velocity, 0.55, if new { 0.45 } else { 0.18 }));
                }
            }
        }
        // Each wingbeat blows away what lies below.
        let high = now.pose.position.y - f64::from(island.height(now.pose.position.x, now.pose.position.z));
        let near = smoothstep(WASHES, 0.55 * WASHES, high as f32 / size);
        if falls && !old.falls && near > 0.0 && now.pose.open[0] > 0.4 && !island.in_cave(now.pose.position) {
            let (right, ahead) = (now.pose.turn * Vec3::X, now.pose.ahead());
            for (side, far) in [(1.0, BESIDE[1]), (-1.0, BESIDE[1]), (0.8, BESIDE[0]), (-0.8, BESIDE[0])] {
                let way = (right * side - ahead * 0.35).with_y(0.0).normalize_or_zero();
                let at = now.pose.position + ((ahead * 1.6 + way * far) * size).as_dvec3();
                puffs.push(puff(at, way * (BLOWS * unit) + Vec3::Y * 0.2 * unit, 0.9, 0.24 * near));
            }
        }

        if new {
            let to = other.map_or(Vec3::NEG_Y, |other| (now.pose.position - other.pose.position).as_vec3().normalize_or(Vec3::Y));
            return Some(Felt { way: change.normalize_or(to), hard: 0.28 + 0.42 * hard });
        }
        (jerks > old.jerks)
            .then(|| Felt { way: now.pose.turn * Vec3::new(if jerks.is_multiple_of(2) { 0.8 } else { -0.8 }, 0.6, 0.0), hard: 0.32 })
    }

    /// Forgets dragons that are gone.
    pub fn keep(&mut self, all: &[Dragon]) {
        self.0.retain(|id, _| all.iter().any(|dragon| dragon.id == *id));
    }
}
