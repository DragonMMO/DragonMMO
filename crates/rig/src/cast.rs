//! Dragons that nobody steers, such as the family at the lookout. The ontology says where each one stands and how
//! it holds itself. Here that becomes the pose of a body, as the simulation
//! gives one for all others. They breathe, and nothing else moves yet. To animate them, blend their
//! stances over time in [`Cast::show`] and make a pose of the result each frame.

use crate::legs::BALL;
use defs::{Bend, LookoutDragon, PawPlace};
use dragon_core::glam::{Affine3A, DVec3, Quat, Vec3};
use flight::Mode;
use flight::anatomy::{ARM, Anatomy, BODIES, HAND, HEAD, LEGS, NECK, ROOT, SPINE, TAIL, WING};
use flight::pose::{Pose, Step};
use flight::soar::RAISED;
use looks::{Dress, Look, Wardrobe};
use std::sync::Arc;
use world::island::Island;

use crate::{Motion, Rig};

/// Farther from the first one than this, all of them are too small to see.
const SEEN: f64 = 1200.0;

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
    actor: LookoutDragon,
    anatomy: Anatomy,
    pose: Pose,
    motion: Motion,
    look: Option<Look>,
}

/// All of them.
pub struct Cast(Vec<Part>);

impl Cast {
    pub fn new(actors: Vec<LookoutDragon>, island: &Island) -> Self {
        let part = |actor: LookoutDragon| {
            let anatomy = Anatomy::new(actor.actor_mass);
            let pose = pose(&actor, &anatomy, actor.drawn_size, |p| island.floor(p));
            Part { actor, anatomy, pose, motion: Motion::default(), look: None }
        };
        Self(actors.into_iter().map(part).collect())
    }

    /// What they look like, and how young they are.
    fn looks(&mut self, wardrobe: &Wardrobe) -> Vec<(Look, f32)> {
        let hers = || wardrobe.catalogue().known("hers").unwrap_or_default();
        let look = |part: &mut Part| *part.look.get_or_insert_with(|| if part.actor.female { hers() } else { Look::default() });
        self.0.iter_mut().map(|part| (look(part), part.anatomy.young())).collect()
    }

    /// Makes their shapes now, so that all of them are there from the first picture on.
    pub fn dress(&mut self, wardrobe: &mut Wardrobe) {
        let looks = self.looks(wardrobe);
        wardrobe.dress(&looks);
    }

    /// How they look some seconds after the last time. There are none if the eye is too far away. Those whose shape has to
    /// be made first are missing for some pictures.
    pub fn show(&mut self, rig: &Rig, wardrobe: &mut Wardrobe, eye: DVec3, seconds: f32) -> Vec<Shown> {
        if self.0.first().is_none_or(|part| part.pose.position.distance(eye) > SEEN) {
            return Vec::new();
        }
        let looks = self.looks(wardrobe);
        let show = |((i, part), dress): ((usize, &mut Part), Option<Arc<Dress>>)| {
            let Part { actor, anatomy, pose, motion, .. } = part;
            let dress = dress?;
            motion.call(actor.mouth_open);
            let mut bones = rig.bones(anatomy, &dress.figure, pose, motion, seconds);
            let smaller = Affine3A::from_scale(Vec3::splat(actor.drawn_size));
            bones.iter_mut().for_each(|bone| *bone = smaller * *bone);
            // The simulation counts its dragons from below.
            let (id, young) = (u64::MAX - i as u64, anatomy.young());
            Some(Shown { id, at: pose.position, young, female: actor.female, dress: Some(dress), toasted: 0.0, bones })
        };
        self.0.iter_mut().enumerate().zip(wardrobe.ask(&looks)).filter_map(show).collect()
    }
}

/// Another one like this that only stands there, straight and at the origin, with its wings as they are.
pub fn straight(like: LookoutDragon) -> LookoutDragon {
    let none = Bend { raised: 0.0, right: 0.0, rolled: 0.0 };
    let paw = PawPlace { to_the_right: 0.0, ahead: 0.0, above_ground: 0.0 };
    let (east, south, heading, lowered, mouth_open) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let turns = LookoutDragon { hips: none, chest: none, head: none, neck: [none; 2], tail_parts: [none; 4], ..like };
    LookoutDragon { east, south, heading, lowered, mouth_open, paws: [paw; 4], ..turns }
}

/// The pose of a dragon that is drawn `size` times as large as its body. `floor` gives the height of
/// the highest ground below a point.
pub fn pose(actor: &LookoutDragon, anatomy: &Anatomy, size: f32, floor: impl Fn(DVec3) -> f64) -> Pose {
    let heading = Quat::from_rotation_y(-actor.heading.to_radians());
    let real = |v: Vec3| (heading * v * size).as_dvec3();
    let middle = DVec3::new(actor.east, 0.0, actor.south);
    let hips = middle + real(Vec3::new(0.0, 0.0, ROOT.z * anatomy.size));
    let ground = |p: DVec3| floor(p.with_y(1e4));
    let mut paws = std::array::from_fn::<_, LEGS, _>(|leg| {
        let PawPlace { to_the_right: side, ahead, .. } = actor.paws[leg];
        let rest = Vec3::from(anatomy.feet[leg]).with_y(0.0);
        let p = hips + real(rest + Vec3::new(side, 0.0, -ahead) * anatomy.size);
        p.with_y(ground(p))
    });
    let position = hips.with_y(0.5 * (paws[2].y + paws[3].y) + f64::from(anatomy.stand * (1.0 - actor.lowered) * size));
    let feet = std::array::from_fn(|leg| {
        // The slope below a paw, but not the edge of a rock.
        let reach = f64::from(BALL * anatomy.size * size);
        let rise = |way: DVec3| {
            let rise = (ground(paws[leg] + way * reach) - ground(paws[leg] - way * reach)) / (2.0 * reach);
            if rise.abs() < 0.8 { rise as f32 } else { 0.0 }
        };
        let up = Vec3::new(-rise(DVec3::X), 1.0, -rise(DVec3::Z)).normalize();
        let lifted = actor.paws[leg].above_ground * anatomy.size * size;
        paws[leg].y += f64::from(lifted);
        Step { at: (paws[leg] - position).as_vec3() / size, up, down: f32::from(lifted <= 0.0) }
    });

    let (nose, side) = (actor.hips.raised.to_radians(), actor.hips.right.to_radians());
    let mut angles = [0.0; BODIES];
    let mut bend = |from: usize, by: &[f32]| {
        for (angle, by) in angles[from..].iter_mut().zip(by) {
            *angle = by.to_radians();
        }
    };
    let all = |bend: &Bend| [bend.raised, bend.right, bend.rolled];
    let two = |bend: &Bend| [bend.raised, bend.right];
    bend(SPINE, &all(&actor.chest));
    bend(NECK, actor.neck.each_ref().map(two).as_flattened());
    bend(HEAD, &all(&actor.head));
    bend(TAIL, actor.tail_parts.each_ref().map(two).as_flattened());
    for (wing, key) in WING.into_iter().zip(&actor.both_wings) {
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
        open: actor.both_wings.each_ref().map(|key| key.open),
        elbow: actor.both_wings.each_ref().map(|key| key.elbow),
        twist: actor.both_wings.each_ref().map(|key| key.tip.to_radians()),
        load: 0.0,
        effort: 0.0,
        feet,
        grip: [0.0; 2],
        swings: [0.0; 2],
        gape: 0.0,
        gulp: 0.0,
        gulps: [0.0; 2],
    }
}
