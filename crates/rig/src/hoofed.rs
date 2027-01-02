//! Animals with hooves: puts the model of one on the ground where the simulation has it. All of them move alike, and what
//! differs between creatures is in their data and follows from their models.
//!
//! The simulation only knows where an animal is, how fast it goes and what it does. Everything that one sees
//! follows from that here: steps that are as long as the way it goes, a neck that reaches for the grass, and
//! a head that turns to a dragon.
//!
//! Angles of the trunk are nose down and to the right, as differences from the model at rest.

use std::f32::consts::{PI, TAU};

use defs::{Creature, FormName};
use dragon_core::glam::{Affine3A, DVec3, Mat3A, Quat, Vec3, Vec3A};
use dragon_core::{lerp, smoothstep};
use protocol::Animal;
use protocol::animal::{Doing, turn};
use world::skin::Skin;

use crate::Spring;
use crate::cast::Shown;
use crate::limp::{self, Held};

/// From the hips to the head. Each one hangs on the one before.
const CHAIN: [&str; 8] = ["pelvis", "spine_01", "spine_02", "spine_03", "neck_01", "neck_02", "neck_03", "head"];
const CHEST: usize = 3;
pub(crate) const NECK: usize = 4;
pub(crate) const HEAD: usize = 7;
/// Upper leg, lower leg, cannon and hoof: in front right and left, and then behind.
const LEGS: [[&str; 4]; 4] = [
    ["upperarm.R", "forearm.R", "hand.R", "hoof_f.R"],
    ["upperarm.L", "forearm.L", "hand.L", "hoof_f.L"],
    ["thigh.R", "shin.R", "foot.R", "hoof_h.R"],
    ["thigh.L", "shin.L", "foot.L", "hoof_h.L"],
];
const EARS: [&str; 2] = ["ear.R", "ear.L"];
/// How far each part of the chain points below the horizon on the model that all angles here were made for, in radians.
// fixed: measured on the ram of the sheep, and a test compares them
const REST: [f32; CHAIN.len()] = [0.081216305, 0.021274704, -0.04591164, -0.1007021, -0.93059886, -0.88998306, -1.0645835, 0.9098167];

/// Metres per second, the length of a stride, the share of it that a hoof is on the ground, how high hooves
/// lift, and when in a stride each hoof comes down. For an adult.
const GAITS: [(f32, f32, f32, f32, [f32; 4]); 5] = [
    (0.0, 0.55, 0.72, 0.04, [0.75, 0.25, 0.50, 0.0]),
    (1.0, 0.80, 0.64, 0.07, [0.75, 0.25, 0.50, 0.0]),
    (2.4, 1.25, 0.48, 0.10, [1.00, 0.50, 0.50, 0.0]),
    (5.0, 1.75, 0.34, 0.13, [0.80, 0.60, 0.25, 0.0]),
    (9.5, 2.45, 0.22, 0.16, [0.62, 0.48, 0.12, 0.0]),
];

#[derive(Clone, Copy)]
struct Gait {
    stride: f32,
    down: f32,
    lift: f32,
    beats: [f32; 4],
}

/// How an adult runs at some speed.
fn gait(pace: f32) -> Gait {
    let next = GAITS[1..GAITS.len() - 1].iter().take_while(|gait| gait.0 < pace).count() + 1;
    let (a, b) = (&GAITS[next - 1], &GAITS[next]);
    let t = ((pace - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    Gait {
        stride: lerp(a.1, b.1, t),
        down: lerp(a.2, b.2, t),
        lift: lerp(a.3, b.3, t),
        beats: std::array::from_fn(|i| lerp(a.4[i], b.4[i], t)),
    }
}

/// Nose down and to the right, in radians.
pub(crate) fn bend(down: f32, right: f32) -> Quat {
    Quat::from_rotation_y(-right) * Quat::from_rotation_x(-down)
}

/// How far a direction points below the horizon.
fn below(way: Vec3) -> f32 {
    (-way.y).atan2(-way.z)
}

/// The small movements of one animal that only its looks have.
#[derive(Clone, Debug, Default)]
pub struct Motion {
    started: bool,
    /// Which hooves touch the ground in this picture, for the sound of each step.
    pub planted: [bool; 4],
    /// Strides so far. Only the part behind the point counts.
    stride: f32,
    /// Seconds that it was seen so far, from another start for each animal.
    time: f32,
    pace: Spring,
    /// How much it grazes, watches and flees, from 0 to 1.
    grazes: Spring,
    watches: Spring,
    flees: Spring,
    /// How far the neck reaches down to the grass, in radians. Less than nothing where the ground rises up ahead.
    reach: f32,
    /// Where the head turns to: down and to the right.
    gaze: [Spring; 2],
    /// How far the ground falls ahead of it, and how much lower than usual it goes.
    slope: Spring,
    low: Spring,
    /// What only counts while it hangs, falls or lies somewhere.
    pub(crate) limp: limp::Motion,
}

/// Where the joints of a male, a female or a young one are at rest, in metres.
pub(crate) struct Form {
    name: FormName,
    /// See [`defs::Form`].
    pub size: f32,
    pub middle: f32,
    pub thick: f32,
    /// How much larger it is than its model.
    scale: f32,
    pub rest: Vec<Vec3>,
    /// From the joint of the head to the lowest point of the mouth.
    muzzle: Vec3,
}

/// The bones of the model, by their jobs.
pub struct Rig {
    pub(crate) parents: Vec<Option<usize>>,
    /// At least one.
    forms: Vec<Form>,
    /// How high above the ground it bites, for its size, and how steeply its head points down then, in degrees.
    bites: f32,
    nose: f32,
    /// How far each part of the chain points up at rest, compared with [`REST`].
    pub(crate) higher: [f32; CHAIN.len()],
    pub(crate) chain: [usize; CHAIN.len()],
    /// Where each bone is on the way from the hips to the head, in links of the chain. A model may have more bones there
    /// than the chain, and those bend with the ones around them.
    along: Vec<Option<f32>>,
    pub(crate) legs: [[usize; 4]; 4],
    pub(crate) ears: [usize; 2],
    pub(crate) jaw: usize,
    pub(crate) tail: usize,
}

/// How a bone is turned from its rest, and where its joint is. x is to the right of the animal, y up, and z to
/// its back, in metres from its place on the ground.
#[derive(Clone, Copy)]
pub(crate) struct Placed {
    pub turn: Quat,
    pub at: Vec3,
}

/// Something that wavers slowly between -1 and 1.
pub(crate) fn waver(time: f32) -> f32 {
    0.6 * (time * 0.73).sin() + 0.4 * (time * 1.31 + 1.0).sin()
}

/// 1 for a moment every now and then.
fn twitch(time: f32, every: f32, long: f32) -> f32 {
    let t = time.rem_euclid(every) / long;
    if t < 1.0 { (t * PI).sin() } else { 0.0 }
}

impl Rig {
    pub fn new(skin: &Skin, creature: &Creature) -> Result<Self, String> {
        let bones = &skin.bones;
        let find = |name: &str| bones.iter().position(|bone| bone.name == name).ok_or_else(|| format!("the bone {name} is missing"));
        fn all<const N: usize>(names: [&str; N], find: impl Fn(&str) -> Result<usize, String>) -> Result<[usize; N], String> {
            let found: Vec<usize> = names.into_iter().map(find).collect::<Result<_, _>>()?;
            Ok(std::array::from_fn(|i| found[i]))
        }
        let chain = all(CHAIN, find)?;
        let jaw = find("jaw")?;
        let form = |own: &defs::Form| {
            let of = |male: Vec3, female: Vec3, young: Vec3| match own.form {
                FormName::Male => male,
                FormName::Female => female,
                FormName::Young => young,
            };
            let corner = |i: usize| of(skin.corners[i].position.into(), skin.female[i].position.into(), skin.young[i].position.into());
            let scale = creature.scale(own.form);
            let rest: Vec<Vec3> = bones.iter().map(|bone| of(bone.at, bone.female, bone.young) * scale).collect();
            let head = rest[chain[HEAD]];
            // The mouth is what lies farthest ahead and down.
            let of_jaw = |i: &usize| skin.corners[*i].bones[0] as usize == jaw && skin.corners[*i].weights[0] > 127;
            let points = (0..skin.corners.len()).filter(of_jaw).map(|i| corner(i) * scale - head);
            let muzzle = points.max_by(|a, b| (-a.y - a.z).total_cmp(&(-b.y - b.z)));
            let muzzle = muzzle.ok_or("it has no mouth")?.with_x(0.0);
            Ok::<_, String>(Form { name: own.form, size: own.size, middle: own.to_middle, thick: own.to_skin, scale, rest, muzzle })
        };
        let legs: Vec<[usize; 4]> = LEGS.into_iter().map(|leg| all(leg, find)).collect::<Result<_, _>>()?;
        let parents: Vec<Option<usize>> = bones.iter().map(|bone| bone.parent.map(|parent| parent as usize)).collect();
        let mut along = vec![None; bones.len()];
        along[chain[0]] = Some(0.0);
        for (link, pair) in chain.windows(2).enumerate() {
            let up = |bone: &usize| parents[*bone].filter(|&parent| parent != pair[0]);
            let between: Vec<usize> = std::iter::successors(Some(pair[1]), up).collect();
            for (i, &bone) in between.iter().enumerate() {
                along[bone] = Some((link + 1) as f32 - i as f32 / between.len() as f32);
            }
        }
        let mut rig = Self {
            parents,
            forms: creature.forms.iter().map(form).collect::<Result<_, _>>()?,
            bites: creature.grazes_at,
            nose: creature.grazes_nose_down,
            higher: [0.0; CHAIN.len()],
            chain,
            along,
            legs: std::array::from_fn(|i| legs[i]),
            ears: all(EARS, find)?,
            jaw,
            tail: find("tail_01")?,
        };
        rig.higher = std::array::from_fn(|link| REST[link] - rig.rest(&rig.forms[0], link));
        Ok(rig)
    }

    /// Like [`Creature::form`].
    pub(crate) fn form(&self, name: FormName) -> &Form {
        self.forms.iter().find(|own| own.name == name).unwrap_or(&self.forms[0])
    }

    /// How far a part of the chain points below the horizon at rest.
    fn rest(&self, form: &Form, link: usize) -> f32 {
        let from = form.rest[self.chain[link]];
        below(if link == HEAD { form.muzzle } else { form.rest[self.chain[link + 1]] - from })
    }

    /// One as the renderer needs it, some seconds after the last time. `held` says how far the paw or the jaws
    /// that hold it are drawn from where the simulation has them.
    pub fn show(&self, animal: &Animal, motion: &mut Motion, seconds: f32, held: Option<Held>, ground: impl Fn(DVec3) -> f64) -> Shown {
        let shift = motion.limp.shifted(held, seconds);
        Shown {
            id: animal.id.0,
            at: animal.position + shift.as_dvec3(),
            young: f32::from(animal.form == FormName::Young),
            female: animal.form == FormName::Female,
            dress: None,
            toasted: animal.toasted,
            bones: self.bones(animal, motion, seconds, ground),
        }
    }

    /// For each bone of the model, the way from there at rest to metres around the place of the animal. `ground`
    /// gives the height of the ground near it.
    pub fn bones(&self, animal: &Animal, motion: &mut Motion, seconds: f32, ground: impl Fn(DVec3) -> f64) -> Vec<Affine3A> {
        let form = self.form(animal.form);
        let size = form.size;
        let facing = motion.limp.turned(animal, seconds);
        // Height of the ground at a point beside or ahead of it, against its own place.
        let high = |x: f32, z: f32| {
            let p = animal.position + (facing * Vec3::new(x, 0.0, z)).as_dvec3();
            ((ground(p) - animal.position.y) as f32).clamp(-0.6 * size, 0.6 * size)
        };
        self.follow(animal, motion, seconds, size, &high);
        let luck = animal.id.0 as f32 * 1.7;
        let time = motion.time;
        let run = motion.flees.at.clamp(0.0, 1.0);
        let pace = motion.pace.at.max(0.0);
        // Everything about a smaller one is as fast as things fall next to it.
        let own = gait(pace / size.sqrt());
        let stride = own.stride * size;
        let moves = smoothstep(0.05, 0.35, pace);
        let gallop = smoothstep(3.0, 6.5, pace / size.sqrt());

        // The trunk.
        let (graze, watch) = (motion.grazes.at.clamp(0.0, 1.0), motion.watches.at.clamp(0.0, 1.0));
        let walk = moves * (1.0 - gallop) * (1.0 - graze);
        let slope = motion.slope.at;
        let phase = motion.stride * TAU;
        // The back is round when the hind legs reach ahead, and stretched when they push.
        let round = (phase - 0.4).cos();
        let rock = 0.10 * gallop * round;
        let mut down = [slope; CHAIN.len()];
        let mut right = [0.0; CHAIN.len()];
        for (i, add) in [-2.2, -1.1, 0.2, 0.9].into_iter().enumerate() {
            down[i] += rock * add;
        }
        let chest = down[CHEST];
        let reach = motion.reach;
        // It nods with every step, tears at the grass, and goes on with its head a little to the side.
        let nod = 0.05 * walk * (phase * 2.0).sin();
        let tear = twitch(time + luck, 1.9, 0.45) * 0.10;
        let aside = 0.22 * waver(time * 0.8 + luck);
        for i in NECK..=HEAD {
            let k = (i - NECK) as f32;
            let at_rest = chest * 0.4;
            let grazing =
                [28.0f32, 38.0, 46.0, self.nose][i - NECK].to_radians() + if i == HEAD { tear } else { reach } - self.rest(form, i);
            let walking = [16.0f32, 20.0, 18.0, 8.0][i - NECK].to_radians() + nod;
            let watching = [-6.0f32, -10.0, -10.0, -2.0][i - NECK].to_radians();
            let fleeing = [14.0f32, 20.0, 18.0, -6.0][i - NECK].to_radians() - rock * 0.8;
            let calm = at_rest + walking * walk + watching * watch * (1.0 - run) + fleeing * run;
            down[i] = lerp(calm, grazing, graze);
            right[i] = graze * aside * (k + 1.0) / 4.0;
            // The neck gives the way, and the head goes the farthest.
            let share = [0.12, 0.32, 0.58, 1.0][i - NECK] * (1.0 - graze);
            down[i] += motion.gaze[0].at * share;
            right[i] += motion.gaze[1].at * share;
        }
        // A young one's legs are long for its neck, so its chest goes down too.
        for (i, add) in [0.0, 3.0f32, 7.0, 12.0].into_iter().enumerate() {
            down[i] += graze * (add.to_radians() + (reach - 0.2).max(0.0) * 0.12 * i as f32);
        }

        let level = (high(0.0, -0.32 * size) + high(0.0, 0.38 * size)) / 2.0;
        let bounce = size * (0.045 * gallop * (phase + 1.9).sin() + 0.012 * walk * (phase * 2.0).cos());
        let feet = self.feet(form, animal, motion, &own, stride, moves, graze, &high);
        motion.planted = feet.each_ref().map(|foot| foot.stands);
        // It goes down until all hooves that stand can reach the ground.
        let hips = |low: f32| self.trunk(form, &down, &right, level + bounce - low);
        let far = |placed: &[Placed]| {
            let missing = (0..4).filter(|&i| feet[i].stands).map(|i| self.missing(form, placed, i, &feet[i]));
            missing.fold(0.0f32, f32::max)
        };
        let wanted = far(&hips(0.0)).min(0.25 * size);
        let low = if motion.started { motion.low.follow(wanted, 30.0, 1.0, seconds) } else { wanted };
        if !motion.started {
            motion.low.at = low;
            motion.started = true;
        }
        let mut placed = hips(low.max(0.0));

        // The mouth looks for the grass.
        let head = placed[self.chain[HEAD]];
        let mouth = head.at + head.turn * form.muzzle;
        let above = (mouth.y - high(mouth.x, mouth.z)) / size;
        motion.reach = (motion.reach + (above - self.bites).clamp(-0.2, 0.2) * graze * 8.0 * seconds).clamp(-0.6, 0.95);

        // What hangs on it.
        let chews = graze * (0.05 + 0.05 * (time * 9.0 + luck).sin())
            + watch * 0.04 * smoothstep(0.2, 0.8, waver(time * 0.5)) * (time * 8.0).sin().abs();
        self.hang(form, &mut placed, self.jaw, bend(chews, 0.0));
        for (i, ear) in self.ears.into_iter().enumerate() {
            let side = form.rest[ear].x.signum();
            let flick = twitch(time * 1.1 + luck * (2.0 + i as f32), 6.7, 0.25) * 0.5;
            let ahead = watch * 0.42 * (1.0 - run) - run * 0.6 - flick;
            self.hang(form, &mut placed, ear, Quat::from_rotation_y(side * ahead) * Quat::from_rotation_z(-side * 0.2 * graze));
        }
        let wag = twitch(time + luck * 3.0, 7.3, 1.2) * (time * 24.0).sin() * 0.35 * (1.0 - run);
        self.hang(form, &mut placed, self.tail, Quat::from_rotation_y(wag) * Quat::from_rotation_x(-0.35 * run));
        for (i, foot) in feet.iter().enumerate() {
            self.reach(form, &mut placed, i, foot);
        }
        // Bones without a job of their own follow their parents, which come before them.
        let scales = self.hang_loose(form, animal, facing, &mut motion.limp, seconds, &mut placed);
        let mut out = Vec::with_capacity(placed.len());
        for (i, bone) in placed.iter().enumerate() {
            let turn = Mat3A::from_quat(facing * bone.turn) * scales[i];
            let at = Vec3A::from(facing * bone.at) - turn * Vec3A::from(form.rest[i]);
            out.push(Affine3A { matrix3: turn * form.scale, translation: at });
        }
        if animal.loose.is_some() {
            motion.planted = [false; 4];
            let neck = |i: usize| self.chain[NECK..].iter().any(|&bone| bone == i || self.parents[i] == Some(bone));
            // The rump is behind its joint.
            let middle = |i: usize| placed[i].at + if i == self.chain[0] { placed[i].turn * (0.14 * size * Vec3::Z) } else { Vec3::ZERO };
            // How thick each part is, and how far it lies there for itself. Legs do that once they are behind the trunk.
            let leg = |i: usize| self.legs.iter().find_map(|leg| leg.iter().position(|&bone| bone == i));
            let part = |i: usize| match leg(i) {
                Some(k) => [lerp(1.0, [1.0, 0.6, 0.35, 0.2][k], motion.limp.along), [0.0, 0.6, 1.0, 1.0][k] * motion.limp.along],
                None if neck(i) => [0.55, 1.0],
                None => [1.0, 0.0],
            };
            let thick = |i: usize| form.thick * part(i)[0] * scales[i];
            motion.limp.press(animal.position, &mut out, thick, |i| part(i)[1], |i| facing * middle(i));
        }
        out
    }

    /// Lets everything that takes time go on.
    fn follow(&self, animal: &Animal, motion: &mut Motion, seconds: f32, size: f32, high: &impl Fn(f32, f32) -> f32) {
        let slope = ((high(0.0, 0.38 * size) - high(0.0, -0.32 * size)) / (0.7 * size)).atan() * 0.85;
        let is = |doing: Doing| f32::from(animal.doing == doing);
        // It looks as far around as a neck can turn. What is behind it, it sees anyway.
        let mut gaze = [0.0; 2];
        if animal.gaze != Vec3::ZERO {
            let side = turn(animal.yaw, animal.gaze.x.atan2(-animal.gaze.z));
            gaze = [(-animal.gaze.y.clamp(-1.0, 1.0).asin()).clamp(-0.6, 0.3), side.clamp(-1.7, 1.7) * smoothstep(PI, 2.4, side.abs())];
        } else if animal.doing == Doing::Watch {
            gaze[1] = 0.8 * waver(motion.time * 0.6);
        }
        if !motion.started {
            motion.time = (animal.id.0 as f32 * 7.31) % 100.0;
            motion.stride = (animal.id.0 as f32 * 0.618).fract();
            motion.reach = 0.35;
            motion.pace.at = animal.pace;
            motion.slope.at = slope;
            motion.grazes.at = is(Doing::Graze);
            motion.watches.at = is(Doing::Watch);
            motion.flees.at = is(Doing::Flee);
            (motion.gaze[0].at, motion.gaze[1].at) = (gaze[0], gaze[1]);
        }
        motion.time += seconds;
        motion.pace.follow(animal.pace, 14.0, 1.0, seconds);
        motion.slope.follow(slope, 9.0, 1.0, seconds);
        // Heads go up faster than down.
        let graze = is(Doing::Graze);
        motion.grazes.follow(graze, if graze > 0.5 { 2.6 } else { 7.0 }, 1.0, seconds);
        motion.watches.follow(is(Doing::Watch), 6.0, 1.0, seconds);
        motion.flees.follow(is(Doing::Flee), 8.0, 1.0, seconds);
        motion.gaze.iter_mut().zip(gaze).for_each(|(own, wish)| _ = own.follow(wish, 5.0, 1.0, seconds));
        let pace = motion.pace.at.max(0.0);
        let stride = gait(pace / size.sqrt()).stride * size;
        motion.stride = (motion.stride + pace * seconds / stride).fract();
    }

    /// The bones from the root to the head, and all others as if they were stiff.
    pub(crate) fn trunk(&self, form: &Form, down: &[f32], right: &[f32], up: f32) -> Vec<Placed> {
        let root = Placed { turn: Quat::IDENTITY, at: Vec3::ZERO };
        let mut placed = vec![root; form.rest.len()];
        // It turns around the middle between its legs.
        let middle = Vec3::new(0.0, form.rest[self.chain[0]].y * 0.6, 0.03 * form.size);
        for i in 0..placed.len() {
            let (from, start) = self.parents[i].map_or((root, Vec3::ZERO), |parent| (placed[parent], form.rest[parent]));
            let at = from.at + from.turn * (form.rest[i] - start);
            let Some(along) = self.along[i] else {
                placed[i] = Placed { turn: from.turn, at };
                continue;
            };
            let link = (along as usize).min(CHAIN.len() - 2);
            let [down, right] = [down, right].map(|all| lerp(all[link], all[link + 1], along - link as f32));
            let turn = bend(down, right);
            let at = if along == 0.0 { middle + turn * (form.rest[i] - middle) + Vec3::Y * up } else { at };
            placed[i] = Placed { turn, at };
        }
        placed
    }

    /// Turns a bone against its parent, with all that hangs on it.
    pub(crate) fn hang(&self, form: &Form, placed: &mut [Placed], bone: usize, turn: Quat) {
        placed[bone].turn *= turn;
        let mut moved = vec![bone];
        for i in bone + 1..placed.len() {
            if let Some(parent) = self.parents[i].filter(|parent| moved.contains(parent)) {
                let from = placed[parent];
                placed[i] = Placed { turn: from.turn, at: from.at + from.turn * (form.rest[i] - form.rest[parent]) };
                moved.push(i);
            }
        }
    }
}

/// Where the lowest joint of a leg has to be.
struct Foot {
    at: Vec3,
    /// How far the cannon leans ahead of it, and the hoof points down.
    fold: f32,
    toe: f32,
    stands: bool,
}

impl Rig {
    #[allow(clippy::too_many_arguments)]
    fn feet(
        &self,
        form: &Form,
        animal: &Animal,
        motion: &Motion,
        gait: &Gait,
        stride: f32,
        moves: f32,
        graze: f32,
        high: &impl Fn(f32, f32) -> f32,
    ) -> [Foot; 4] {
        let size = form.size;
        // Nobody stands with all feet in line.
        let odd = |i: usize| ((animal.id.0 as f32 * 0.37 + i as f32 * 0.29).fract() - 0.5) * 2.0;
        std::array::from_fn(|i| {
            let front = i < 2;
            let rest = form.rest[self.legs[i][3]];
            let phase = (motion.stride - gait.beats[i]).rem_euclid(1.0);
            let half = stride * gait.down / 2.0;
            let (swing, ahead) = if phase < gait.down {
                (0.0, half - stride * phase)
            } else {
                let t = (phase - gait.down) / (1.0 - gait.down);
                // It leaves the ground and meets it with the speed of the ground, except in a gallop.
                let fast = -stride * (1.0 - gait.down) * smoothstep(0.2, 0.6, gait.down);
                (t, half * t * t * (6.0 - 4.0 * t) - half + fast * t * (t - 1.0) * (2.0 * t - 1.0))
            };
            let up = (swing * PI).sin();
            let still = size * if front { odd(i % 2) * lerp(0.03, 0.10, graze) } else { odd(i) * 0.05 };
            // Hind legs push farther back than they reach ahead, or their fleece would fold into the belly.
            let back = if front { 0.0 } else { lerp(0.10, 0.05, smoothstep(0.25, 0.45, gait.down)) * size };
            let lift = gait.lift * if front { 1.0 } else { 0.7 };
            let ahead = lerp(still, ahead - back, moves);
            let (x, z) = (rest.x * lerp(1.0, 0.8, moves), rest.z - ahead);
            // The way from the hip to the hoof leans, and the cannon with it. In the air it folds.
            let lean = (ahead / (rest.y + 0.45 * size)).atan();
            let folds = if front { 1.35 } else { 0.75 } * smoothstep(0.02, 0.16, gait.lift);
            // A leg folds early on its way ahead, and is straight again when it lands.
            let early = (swing.powf(0.75) * PI).sin();
            Foot {
                at: Vec3::new(x, rest.y + high(x, z) + up * lift * size * moves, z),
                fold: -lean * if front { 0.9 } else { 0.6 } + early * folds * moves,
                toe: early * 0.9 * moves,
                stands: swing == 0.0 || moves < 0.5,
            }
        })
    }

    /// The joint above the cannon.
    fn knee(&self, form: &Form, leg: usize, foot: &Foot) -> Vec3 {
        let [_, _, cannon, hoof] = self.legs[leg];
        foot.at + bend(foot.fold, 0.0) * (form.rest[cannon] - form.rest[hoof])
    }

    /// How many metres a leg is too short.
    fn missing(&self, form: &Form, placed: &[Placed], leg: usize, foot: &Foot) -> f32 {
        let [upper, lower, cannon, _] = self.legs[leg];
        let long = form.rest[upper].distance(form.rest[lower]) + form.rest[lower].distance(form.rest[cannon]);
        let way = self.knee(form, leg, foot) - placed[upper].at;
        let down = (-way.y / way.length().max(1e-3)).max(0.5);
        (way.length() - 0.99 * long) / down
    }

    /// Bends a leg so that it ends at its foot.
    fn reach(&self, form: &Form, placed: &mut [Placed], leg: usize, foot: &Foot) {
        let [upper, lower, cannon, hoof] = self.legs[leg];
        let rest = |a: usize, b: usize| form.rest[b] - form.rest[a];
        let (first, second) = (rest(upper, lower), rest(lower, cannon));
        let (long, short) = (first.length(), second.length());
        let hip = placed[upper].at;
        let knee = self.knee(form, leg, foot);
        let way = knee - hip;
        let far = way.length().clamp((long - short).abs() + 1e-3, (long + short) * 0.999);
        let way = way.normalize_or(Vec3::NEG_Y);
        // Elbows point back, and stifles ahead.
        let side = if leg < 2 { Vec3::Z } else { Vec3::NEG_Z };
        let side = (side - way * side.dot(way)).normalize();
        let along = (long * long + far * far - short * short) / (2.0 * far);
        let elbow = hip + way * along + side * (long * long - along * along).max(0.0).sqrt();
        let knee = hip + way * far;
        let arc = |from: Vec3, to: Vec3| Quat::from_rotation_arc(from.normalize(), to.normalize_or(from.normalize()));
        placed[upper].turn = arc(first, elbow - hip);
        placed[lower] = Placed { turn: arc(second, knee - elbow), at: elbow };
        let turn = bend(foot.fold, 0.0);
        placed[cannon] = Placed { turn, at: knee };
        placed[hoof] = Placed { turn: bend(foot.toe, 0.0), at: knee + turn * rest(cannon, hoof) };
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use defs::Definitions;
    use dragon_core::{EntityId, TICK};

    use super::*;

    /// The skeletons of all creatures, and every form that they have.
    fn all() -> Vec<(String, Rig, Vec<FormName>)> {
        let assets = Path::new("../../assets");
        let rig = |creature: Creature| {
            let skin = Skin::load(creature.folder(assets).join("model.skin")).unwrap();
            let forms = creature.forms.iter().map(|form| form.form).collect();
            (creature.name.clone(), Rig::new(&skin, &creature).unwrap(), forms)
        };
        Definitions::read(&assets.join("data")).unwrap().creatures.into_iter().map(rig).collect()
    }

    fn animal(form: FormName, doing: Doing) -> Animal {
        let (position, gaze) = (DVec3::ZERO, Vec3::ZERO);
        Animal { id: EntityId(3), creature: 0, form, position, yaw: 0.0, pace: 0.0, doing, gaze, loose: None, toasted: 0.0 }
    }

    /// The first creature is the one that all angles were made for. If its model changes, so does [`REST`].
    #[test]
    fn angles_at_rest_are_those_of_the_first_creature() {
        let (name, rig, _) = all().swap_remove(0);
        let rest: [f32; CHAIN.len()] = std::array::from_fn(|link| rig.rest(&rig.forms[0], link));
        assert_eq!(rig.higher, [0.0; CHAIN.len()], "{name} is at rest at {rest:?}");
    }

    /// Where the joints are, from the place of the animal.
    fn joints(rig: &Rig, name: FormName, bones: &[Affine3A]) -> Vec<Vec3A> {
        let form = rig.form(name);
        bones.iter().zip(&form.rest).map(|(bone, rest)| bone.transform_point3a(Vec3A::from(*rest / form.scale))).collect()
    }

    #[test]
    fn hooves_stay_where_they_stand() {
        for (creature, rig, forms) in all() {
            for name in forms {
                for (pace, doing) in [(0.9, Doing::Walk), (2.4, Doing::Walk), (9.0, Doing::Flee)] {
                    let mut animal = Animal { pace, ..animal(name, doing) };
                    let mut motion = Motion::default();
                    // Where each hoof stood a tick ago, if it did.
                    let mut stood = [None::<Vec3A>; 4];
                    let (mut slides, mut lowest) = (Vec::new(), f32::MAX);
                    for _ in 0..240 {
                        animal.position.z -= f64::from(pace) * TICK;
                        // A slope up ahead.
                        let ground = |p: DVec3| -0.2 * p.z;
                        animal.position.y = ground(animal.position);
                        let bones = rig.bones(&animal, &mut motion, TICK as f32, ground);
                        let now: Vec<Vec3A> =
                            joints(&rig, name, &bones).into_iter().map(|at| at + Vec3A::from(animal.position.as_vec3())).collect();
                        for (leg, stood) in rig.legs.iter().zip(&mut stood) {
                            let hoof = now[leg[3]];
                            let above = hoof.y - ground(hoof.as_dvec3()) as f32 - rig.form(name).rest[leg[3]].y;
                            lowest = lowest.min(above);
                            let stands = (above < 0.002).then_some(hoof);
                            if let (Some(last), Some(now)) = (*stood, stands) {
                                slides.push((now - last).length() / TICK as f32 / pace);
                            }
                            *stood = stands;
                        }
                    }
                    slides.sort_by(f32::total_cmp);
                    let [usual, most] = [0.5, 0.9].map(|share| slides[(slides.len() as f32 * share) as usize]);
                    println!(
                        "{creature} {name:?} at {pace} m/s: {} times on the ground, sliding with {usual:.2} to {most:.2} of its speed",
                        slides.len()
                    );
                    assert!(slides.len() > 50 && usual < 0.05 && most < 0.1 && lowest > -0.03, "{lowest}");
                }
            }
        }
    }

    #[test]
    fn a_grazing_animal_reaches_the_grass_and_stands_on_its_feet() {
        for (creature, rig, forms) in all() {
            for name in forms {
                let form = rig.form(name);
                // Only those that climb graze where it is as steep as the last ones.
                let rises = [-0.25, 0.0, 0.25, -0.5, 0.5];
                for rise in rises.into_iter().take(if creature == "goat" { 5 } else { 3 }) {
                    let animal = animal(name, Doing::Graze);
                    let ground = |p: DVec3| rise * -p.z;
                    let mut motion = Motion::default();
                    let mut bones = Vec::new();
                    for _ in 0..600 {
                        bones = rig.bones(&animal, &mut motion, TICK as f32, ground);
                    }
                    let joints = joints(&rig, name, &bones);
                    let mouth = bones[rig.chain[HEAD]].transform_point3((form.rest[rig.chain[HEAD]] + form.muzzle) / form.scale);
                    let above = f64::from(mouth.y) - ground(mouth.as_dvec3());
                    let off = above - f64::from(rig.bites * form.size);
                    println!("{creature} {name:?} on {rise}: mouth {above:.3} m above the ground, reach {:.2}", motion.reach);
                    assert!((-0.06..0.07).contains(&off));
                    for leg in rig.legs {
                        let hoof = joints[leg[3]];
                        let above = f64::from(hoof.y - form.rest[leg[3]].y) - ground(hoof.as_dvec3());
                        assert!(above.abs() < 0.01, "a hoof is {above:.3} m off the ground");
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_comes_apart_and_nothing_jumps() {
        for (creature, rig, forms) in all() {
            for name in forms {
                let form = rig.form(name);
                let mut motion = Motion::default();
                let mut animal = animal(name, Doing::Graze);
                let mut last: Option<Vec<Vec3A>> = None;
                for tick in 0..1500 {
                    animal.doing = [Doing::Graze, Doing::Watch, Doing::Flee, Doing::Walk, Doing::Graze][tick / 300];
                    let wish = [0.0, 0.0, 9.0, 1.0, 0.0][tick / 300];
                    animal.pace += (wish - animal.pace).clamp(-0.12, 0.12);
                    animal.gaze = if animal.doing == Doing::Watch { Vec3::new(1.0, 0.7, 0.3).normalize() } else { Vec3::ZERO };
                    let bones = rig.bones(&animal, &mut motion, TICK as f32, |_| 0.0);
                    let now = joints(&rig, name, &bones);
                    for i in 0..now.len() {
                        let Some(parent) = rig.parents[i] else { continue };
                        // Legs hang in the shoulders and hips, and all lengths stay.
                        if parent == 0 {
                            continue;
                        }
                        let long = form.rest[i].distance(form.rest[parent]);
                        let far = now[i].distance(now[parent]);
                        assert!(
                            (far - long).abs() < 0.02 * form.size,
                            "{creature} {name:?}: bone {i} is {far:.3} instead of {long:.3} away"
                        );
                    }
                    if let Some(last) = &last {
                        for (i, (a, b)) in now.iter().zip(last).enumerate() {
                            let fast = a.distance(*b) / TICK as f32;
                            assert!(fast < 14.0, "{creature} {name:?} in tick {tick}: bone {i} moves at {fast:.0} m/s");
                        }
                    }
                    last = Some(now);
                }
            }
        }
    }
}
