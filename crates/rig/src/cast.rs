//! Dragons that nobody steers, such as the family at the lookout. `assets/data/lookout.ron` says where
//! each one stands and how it holds itself. Here that becomes the pose of a body, as the simulation
//! gives one for all others. They breathe, and nothing else moves yet. To animate them, blend their
//! stances over time in [`Cast::show`] and make a pose of the result each frame.

use crate::legs::BALL;
use dragon_core::glam::{Affine3A, DVec3, Quat, Vec3};
use flight::Mode;
use flight::anatomy::{ARM, Anatomy, BODIES, HAND, HEAD, LEGS, NECK, ROOT, SPINE, TAIL, WING};
use flight::pose::{Pose, Step};
use flight::poses::Key;
use flight::soar::RAISED;
use looks::{Dress, Look, Wardrobe};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use world::island::Island;

use crate::{Motion, Rig};

/// Farther from the first one than this, all of them are too small to see.
const SEEN: f64 = 1200.0;

/// How a dragon holds itself. Without a unit, numbers are degrees. Everything that is left out is 0,
/// and only zeros are a dragon that stands straight with its wings shut.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stance {
    /// The middle between its feet: metres to the east and to the south.
    pub at: [f64; 2],
    /// 0 looks north, and 90 looks east.
    pub heading: f32,
    /// How far its hips are lowered: 0 is standing, and 1 is on the ground.
    pub low: f32,
    /// How far the hips lean: nose up, and to the right.
    pub lean: [f32; 2],
    /// How the chest bends against the hips: up, to the right, and rolled to the right.
    pub back: [f32; 3],
    /// Lower and upper half: up, and to the right.
    pub neck: [[f32; 2]; 2],
    /// Up, to the right, and rolled to the right.
    pub head: [f32; 3],
    /// How wide the mouth is open, from 0 to 1.
    pub mouth: f32,
    /// Four parts from the root on: up, and to the right.
    pub tail: [[f32; 2]; 4],
    /// The right and the left wing, as in `poses.ron`. Their nose, tail and legs do nothing here.
    pub wings: [Key; 2],
    /// Front right, front left, hind right, hind left: how far each paw is from its usual place, to the
    /// right, ahead, and above the ground there. In metres for a dragon of the size of the model.
    pub feet: [[f32; 3]; LEGS],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub name: String,
    pub female: bool,
    /// Kilograms. They say how old it looks.
    pub mass: f32,
    /// How large it is, compared with one of this mass in the game.
    pub size: f32,
    pub stance: Stance,
}

/// One dragon as the renderer needs it.
pub struct Shown {
    pub id: u64,
    pub at: DVec3,
    pub young: f32,
    pub female: bool,
    /// The shape and the colours of a dragon.
    pub dress: Option<Arc<Dress>>,
    /// 0 is raw, 1 well done and 2 burnt.
    pub toasted: f32,
    pub bones: Vec<Affine3A>,
}

struct Part {
    actor: Actor,
    anatomy: Anatomy,
    pose: Pose,
    motion: Motion,
    look: Option<Look>,
}

/// All of them.
pub struct Cast(Vec<Part>);

impl Cast {
    pub fn new(actors: Vec<Actor>, island: &Island) -> Self {
        let part = |actor: Actor| {
            let anatomy = Anatomy::new(actor.mass);
            let pose = actor.stance.pose(&anatomy, actor.size, |p| island.floor(p));
            Part { actor, anatomy, pose, motion: Motion::default(), look: None }
        };
        Self(actors.into_iter().map(part).collect())
    }

    /// How they look some seconds after the last time. There are none if the eye is too far away.
    pub fn show(&mut self, rig: &Rig, wardrobe: &mut Wardrobe, eye: DVec3, seconds: f32) -> Vec<Shown> {
        if self.0.first().is_none_or(|part| part.pose.position.distance(eye) > SEEN) {
            return Vec::new();
        }
        for part in &mut self.0 {
            let hers = || wardrobe.catalogue().known("hers").unwrap_or_default();
            part.look = part.look.or_else(|| Some(if part.actor.female { hers() } else { Look::default() }));
        }
        let looks: Vec<_> = self.0.iter().map(|part| (part.look.unwrap_or_default(), part.anatomy.young())).collect();
        let show = |((i, part), dress): ((usize, &mut Part), Arc<Dress>)| {
            let Part { actor, anatomy, pose, motion, .. } = part;
            motion.call(actor.stance.mouth);
            let mut bones = rig.bones(anatomy, &dress.figure, pose, motion, seconds);
            let smaller = Affine3A::from_scale(Vec3::splat(actor.size));
            bones.iter_mut().for_each(|bone| *bone = smaller * *bone);
            // The simulation counts its dragons from below.
            let (id, young) = (u64::MAX - i as u64, anatomy.young());
            Shown { id, at: pose.position, young, female: actor.female, dress: Some(dress), toasted: 0.0, bones }
        };
        self.0.iter_mut().enumerate().zip(wardrobe.dress(&looks)).map(show).collect()
    }
}

impl Stance {
    /// The pose of a dragon that is drawn `size` times as large as its body. `floor` gives the height of
    /// the highest ground below a point.
    pub fn pose(&self, anatomy: &Anatomy, size: f32, floor: impl Fn(DVec3) -> f64) -> Pose {
        let heading = Quat::from_rotation_y(-self.heading.to_radians());
        let real = |v: Vec3| (heading * v * size).as_dvec3();
        let middle = DVec3::new(self.at[0], 0.0, self.at[1]);
        let hips = middle + real(Vec3::new(0.0, 0.0, ROOT.z * anatomy.size));
        let ground = |p: DVec3| floor(p.with_y(1e4));
        let mut paws = std::array::from_fn::<_, LEGS, _>(|leg| {
            let [side, ahead, _] = self.feet[leg];
            let rest = Vec3::from(anatomy.feet[leg]).with_y(0.0);
            let p = hips + real(rest + Vec3::new(side, 0.0, -ahead) * anatomy.size);
            p.with_y(ground(p))
        });
        let position = hips.with_y(0.5 * (paws[2].y + paws[3].y) + f64::from(anatomy.stand * (1.0 - self.low) * size));
        let feet = std::array::from_fn(|leg| {
            // The slope below a paw, but not the edge of a rock.
            let reach = f64::from(BALL * anatomy.size * size);
            let rise = |way: DVec3| {
                let rise = (ground(paws[leg] + way * reach) - ground(paws[leg] - way * reach)) / (2.0 * reach);
                if rise.abs() < 0.8 { rise as f32 } else { 0.0 }
            };
            let up = Vec3::new(-rise(DVec3::X), 1.0, -rise(DVec3::Z)).normalize();
            let lifted = self.feet[leg][2] * anatomy.size * size;
            paws[leg].y += f64::from(lifted);
            Step { at: (paws[leg] - position).as_vec3() / size, up, down: f32::from(lifted <= 0.0) }
        });

        let [nose, side] = self.lean.map(f32::to_radians);
        let mut angles = [0.0; BODIES];
        let mut bend = |from: usize, by: &[f32]| {
            for (angle, by) in angles[from..].iter_mut().zip(by) {
                *angle = by.to_radians();
            }
        };
        bend(SPINE, &self.back);
        bend(NECK, self.neck.as_flattened());
        bend(HEAD, &self.head);
        bend(TAIL, self.tail.as_flattened());
        for (wing, key) in WING.into_iter().zip(&self.wings) {
            bend(wing, &[key.up - RAISED.to_degrees(), key.back]);
            bend(wing + ARM, &[key.pitch]);
            bend(wing + HAND, &[key.hand]);
        }
        Pose {
            position,
            turn: heading * Quat::from_rotation_x(nose) * Quat::from_rotation_z(-side),
            mode: Mode::Ground,
            angles,
            plane: 0.0,
            open: self.wings.map(|key| key.open),
            elbow: self.wings.map(|key| key.elbow),
            twist: self.wings.map(|key| key.tip.to_radians()),
            load: 0.0,
            effort: 0.0,
            feet,
            grip: [0.0; 2],
            gape: 0.0,
            gulp: 0.0,
            gulps: [0.0; 2],
        }
    }
}
