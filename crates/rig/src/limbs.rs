//! Where the pieces of a body that others can hit are on the dragon that one sees. A young one has another neck and
//! another head than its body in the simulation. See [`flight::Hide`].

use dragon_core::glam::{Affine3A, Vec3, Vec3A};
use flight::Anatomy;
use flight::anatomy::ROOT;
use flight::strike::WINGS;

use crate::Rig;

/// How far a piece reaches over the skin around it, in metres of the model.
const NEAR: f32 = 0.45;

pub(crate) struct Limbs {
    /// Both ends of each piece while the model is at rest, and the bones that carry them.
    ends: Vec<[(usize, Vec3A); 2]>,
    /// How much each piece counts for the skin around a bone.
    around: Vec<Vec<f32>>,
}

/// A piece as it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    /// Metres from the position of the dragon.
    pub ends: [Vec3; 2],
    pub radius: f32,
}

impl Limbs {
    /// `back` are the bones from the tail to the head, and `wings` are the shoulder, the wrist and the tip of each wing.
    pub fn new(model: &Anatomy, rest: &[Vec3A], back: &[usize], wings: [[usize; 3]; 2]) -> Self {
        let nearest = |at: Vec3A| {
            let bone = back.iter().copied().min_by(|a, b| rest[*a].distance_squared(at).total_cmp(&rest[*b].distance_squared(at)));
            (bone.unwrap_or_default(), at)
        };
        let trunk = model.tubes.iter().map(|tube| {
            let middle = model.hinges[tube.body].at + ROOT + tube.middle;
            [-0.5, 0.5].map(|end| nearest(middle + tube.along * (end * tube.length)))
        });
        let sides = wings.into_iter().flat_map(|[shoulder, wrist, tip]| [[shoulder, wrist], [wrist, tip]]);
        let ends: Vec<_> = trunk.chain(sides.map(|bones| bones.map(|bone| (bone, rest[bone])))).collect();
        let far = |at: Vec3A, [(_, a), (_, b)]: &[(usize, Vec3A); 2]| {
            let along = (*b - *a) * ((at - *a).dot(*b - *a) / a.distance_squared(*b).max(1e-6)).clamp(0.0, 1.0);
            at.distance(*a + along)
        };
        let around = |at: &Vec3A| {
            let gaps: Vec<f32> = ends.iter().map(|ends| far(*at, ends)).collect();
            let least = gaps.iter().copied().fold(f32::MAX, f32::min);
            let much: Vec<f32> = gaps.iter().map(|gap| (-((gap - least) / NEAR).powi(2)).exp()).collect();
            let all: f32 = much.iter().sum();
            much.into_iter().map(|much| much / all).collect()
        };
        Self { around: rest.iter().map(around).collect(), ends }
    }
}

impl Rig {
    /// The pieces of a dragon as [`Self::bones`] places them.
    pub fn limbs(&self, anatomy: &Anatomy, bones: &[Affine3A]) -> Vec<Limb> {
        let young = anatomy.young();
        let thick = anatomy.tubes.iter().map(|tube| tube.radius).chain([WINGS, WINGS].concat().into_iter().map(|wide| wide * anatomy.size));
        let place = |&(bone, at): &(usize, Vec3A)| bones[bone].transform_point3a(at + self.young[bone] * young).into();
        self.limbs.ends.iter().zip(thick).map(|(ends, radius)| Limb { ends: [place(&ends[0]), place(&ends[1])], radius }).collect()
    }

    /// Something that each piece has some of, for each bone.
    pub fn on_bones(&self, pieces: &[f32]) -> Vec<f32> {
        self.limbs.around.iter().map(|much| much.iter().zip(pieces).map(|(much, own)| much * own).sum()).collect()
    }
}
