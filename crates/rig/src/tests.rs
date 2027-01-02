use dragon_core::TICK;
use flight::anatomy::{ADULT, HATCHLING, SCALE};
use flight::{Around, Floor, Goal, Poses, Steer};
use world::island::Island;
use world::model::unpack_normal;
use world::skin::Skin;

use super::cast::{Cast, pose};
use super::*;
use defs::{Definitions, LookoutDragon, PoseName};
use looks::{Catalogue, Wardrobe};

struct Plain;

impl Around for Plain {
    fn floor(&self, _: DVec3) -> Floor {
        Floor { height: 0.0, up: Vec3::Y }
    }
    fn water(&self, _: DVec3) -> Option<f64> {
        None
    }
    fn wall(&self, _: DVec3) -> Option<(f32, Vec3)> {
        None
    }
}

fn defs() -> Definitions {
    Definitions::read(std::path::Path::new("../../assets/data")).unwrap()
}

/// One of the lookout that only stands there.
fn straight() -> LookoutDragon {
    cast::straight(defs().lookout_dragons.remove(0))
}

fn model() -> (Skin, Rig) {
    let skin = Skin::load("../../assets/models/dragon.skin").unwrap();
    let rig = Rig::new(&skin.bones).unwrap();
    (skin, rig)
}

#[test]
fn a_standing_dragon_looks_like_the_model_at_rest() {
    let (skin, rig) = model();
    let anatomy = Anatomy::new(MODEL);
    let dragon = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
    let bones = rig.bones(&anatomy, &Figure::default(), &dragon.pose(), &mut Motion::default(), 1.0 / 60.0);
    for (bone, moved) in skin.bones.iter().zip(&bones) {
        // Its wings are closed, and its mouth is shut.
        if ["wing", "tongue"].iter().any(|name| bone.name.starts_with(name)) {
            continue;
        }
        let rest = Vec3A::from(bone.at.lerp(bone.young, anatomy.young()));
        let at = moved.transform_point3a(rest) + ROOT;
        assert!(at.distance(rest) < 0.03, "{} {at} {rest}", bone.name);
    }
}

/// Follows a dragon that walks, runs, leaps and falls, and gives all its bones.
fn follow(mass: f32, mut each: impl FnMut(&Dragon, &[Affine3A], &[Affine3A])) {
    let (_, rig) = model();
    let anatomy = Anatomy::new(mass);
    let mut dragon = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
    let mut motion = Motion::default();
    let mut last: Option<Vec<Affine3A>> = None;
    for tick in 0..900 {
        let walk = [Vec3::NEG_Z * 0.4, Vec3::NEG_Z, Vec3::X, Vec3::NEG_Z][tick / 225];
        let steer = Steer { aim: walk, walk, burst: tick > 675, up: f32::from(tick > 800), ahead: 0.0 };
        let goal: Goal = steer.plan(&dragon, &anatomy).0;
        dragon.step(&anatomy, &Plain, &goal);
        let bones = rig.bones(&anatomy, &Figure::default(), &dragon.pose(), &mut motion, TICK as f32);
        if let Some(last) = &last {
            each(&dragon, last, &bones);
        }
        last = Some(bones);
    }
}

#[test]
fn nothing_jumps_and_nothing_comes_apart() {
    let (skin, _) = model();
    for mass in [HATCHLING, 980.0, ADULT] {
        let size = Anatomy::new(mass).size;
        // A paw, its toes and the whole body may turn at once.
        let most = 40.0 * TICK as f32 / Anatomy::new(mass).pace.sqrt();
        let (mut worst, mut who) = (0.0, String::new());
        follow(mass, |dragon, last, now| {
            for (i, (a, b)) in last.iter().zip(now).enumerate() {
                assert!(b.is_finite());
                let turn =
                    Quat::from_mat3a(&(a.matrix3 / size)).normalize().angle_between(Quat::from_mat3a(&(b.matrix3 / size)).normalize());
                if turn > worst {
                    (worst, who) = (turn, format!("{} {:?} {:.2}", skin.bones[i].name, dragon.mode, dragon.since));
                }
            }
        });
        println!("{mass} kg: at most {worst:.2} radians in a tick, {who}");
        assert!(worst < most, "{who} turned {worst} radians in one tick");
    }
}

#[test]
fn planted_toes_do_not_slide() {
    let (skin, _) = model();
    let toe = skin.bones.iter().position(|bone| bone.name == "f_toe2_b.R").unwrap();
    let tip = Vec3A::from(skin.bones[toe].at);
    let mut origin = DVec3::ZERO;
    let (mut slid, mut ticks) = (0.0, 0);
    let mut planted = 0;
    follow(ADULT, |dragon, last, now| {
        planted = if dragon.legs.feet[0].planted { planted + 1 } else { 0 };
        if planted > 12 {
            let moved = (now[toe].transform_point3a(tip) - last[toe].transform_point3a(tip)).as_dvec3() + dragon.position - origin;
            slid += moved.length();
            ticks += 1;
        }
        origin = dragon.position;
    });
    let speed = slid / (f64::from(ticks) * TICK);
    println!("toes on the ground move {speed:.3} m/s over {ticks} ticks");
    assert!(speed < 0.12 * f64::from(SCALE.sqrt()), "{speed}");
}

#[test]
fn heads_of_all_ages_have_room_between_closed_wings() {
    let (skin, rig) = model();
    let poses = Poses::new(&defs());
    // Corners that mostly follow some bones.
    let on = |names: &[&str]| -> Vec<usize> {
        let follows = |i: usize, k: usize| {
            let corner = &skin.corners[i];
            corner.weights[k] > 140 && names.iter().any(|name| skin.bones[usize::from(corner.bones[k])].name.starts_with(name))
        };
        (0..skin.corners.len()).filter(|&i| (0..4).any(|k| follows(i, k))).collect()
    };
    let (skull, wrists) = (on(&["head"]), on(&["wing_hand", "wing_thumb", "wing_forearm"]));
    for mass in [HATCHLING, 980.0, ADULT] {
        let anatomy = Anatomy::new(mass);
        let place = |bones: &[Affine3A], i: usize| {
            let corner = &skin.corners[i];
            let at = Vec3A::from(Vec3::from(corner.position).lerp(skin.young[i].position.into(), anatomy.young()));
            (0..4).map(|k| bones[usize::from(corner.bones[k])].transform_point3a(at) * f32::from(corner.weights[k]) / 255.0).sum::<Vec3A>()
        };
        let mut nearest = f32::MAX;
        // It looks around while it stands, and to its side while it walks.
        for walk in [Vec3::ZERO, Vec3::X] {
            let mut dragon = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
            let mut motion = Motion::default();
            for tick in 0..1500 {
                let goal = Steer { aim: Vec3::NEG_Z, walk, ..Default::default() }.goal(&dragon, &anatomy, &poses.feel);
                dragon.soar(&anatomy, &poses, &Plain, &goal);
                let bones = rig.bones(&anatomy, &Figure::default(), &dragon.pose(), &mut motion, TICK as f32);
                if tick % 15 > 0 {
                    continue;
                }
                let skull: Vec<Vec3A> = skull.iter().step_by(9).map(|&i| place(&bones, i)).collect();
                for wrist in wrists.iter().step_by(4).map(|&i| place(&bones, i)) {
                    nearest = skull.iter().map(|p| p.distance(wrist) / anatomy.size).fold(nearest, f32::min);
                }
            }
        }
        println!("{mass} kg: {nearest:.2} sizes between its head and its wings");
        assert!(nearest > 0.12, "the wings of {mass} kg touch its head");
    }
}

/// If the fingers close in the wrong order, the skin between them turns over and cuts through itself.
#[test]
fn the_skin_of_closed_wings_is_not_inside_out() {
    let (skin, rig) = model();
    let part = skin.parts.iter().find(|part| skin.materials[part.material as usize].male.color.contains("wing")).unwrap();
    let faces = &skin.indices[part.first as usize..(part.first + part.count) as usize];
    // Each of the ways alone, and some halfway between two.
    let mut ways = vec![[0.0; 6]];
    ways.extend((0..6).map(|i| std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 })));
    ways.extend([(0, 1), (1, 2), (3, 4), (4, 5)].map(|(a, b)| std::array::from_fn(|k| if k == a || k == b { 0.5 } else { 0.0 })));
    let bodies = [(HATCHLING, false), (980.0, false), (ADULT, false), (ADULT, true)];
    for ((mass, female), fold) in bodies.into_iter().flat_map(|body| ways.iter().map(move |&fold| (body, fold))) {
        let anatomy = Anatomy::new(mass);
        let hers = if female { 1.0 - anatomy.young() } else { 0.0 };
        let far = |bone: &Bone| (bone.female - bone.at) * hers + (bone.young - bone.at) * anatomy.young();
        let folded = defs().key_poses[PoseName::Folded as usize].wings;
        let stance = LookoutDragon { both_wings: [folded; 2], ..straight() };
        let joints = skin.bones.iter().map(far).collect();
        let figure = Figure { joints, bearing: Bearing { fold, ..Bearing::USUAL }, ..Figure::default() };
        let bones = rig.bones(&anatomy, &figure, &pose(&stance, &anatomy, 1.0, |_| 0.0), &mut Motion::default(), TICK as f32);
        // Where a corner is, and the way out of the skin there.
        let place = |i: u32| {
            let (corner, young) = (&skin.corners[i as usize], &skin.young[i as usize]);
            let (at, out) =
                if female { (skin.female[i as usize].position, skin.female[i as usize].normal) } else { (corner.position, corner.normal) };
            let at = Vec3A::from(Vec3::from(at).lerp(young.position.into(), anatomy.young()));
            let out = Vec3A::from(unpack_normal(out).lerp(unpack_normal(young.normal), anatomy.young()));
            (0..4).fold((Vec3A::ZERO, Vec3A::ZERO), |sum, k| {
                let (bone, much) = (&bones[usize::from(corner.bones[k])], f32::from(corner.weights[k]) / 255.0);
                (sum.0 + bone.transform_point3a(at) * much, sum.1 + bone.matrix3 * out * much)
            })
        };
        let (mut wrong, mut all) = (0.0, 0.0);
        for face in faces.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|k| place(face[k]));
            let double = (b.0 - a.0).cross(c.0 - a.0);
            all += double.length();
            wrong += if double.dot(a.1 + b.1 + c.1) < 0.0 { double.length() } else { 0.0 };
        }
        println!("{mass} kg, folded {fold:?}: {:.1}% of the skin of its closed wings is inside out", 100.0 * wrong / all);
        assert!(wrong < 0.12 * all, "the closed wings of {mass} kg are folded in the wrong order");
    }
}

#[test]
fn the_family_at_the_lookout_stands_on_the_rocks() {
    let (skin, rig) = model();
    let island = Island::load("../../assets/island".as_ref()).unwrap();
    let actors = defs().lookout_dragons;
    let mut cast = Cast::new(actors.clone(), &island);
    let mut wardrobe = Wardrobe::new(&skin, Catalogue::new(&defs())).unwrap();
    cast.dress(&mut wardrobe);
    let shown = cast.show(&rig, &mut wardrobe, island.info.lookout.eye, 0.0);
    assert_eq!(shown.len(), 5);
    for (one, actor) in shown.iter().zip(&actors) {
        // The first bone is only the origin of the model. No skin follows it.
        for (bone, moved) in skin.bones.iter().zip(&one.bones).skip(1) {
            let grown = if one.female { bone.female } else { bone.at };
            let at = one.at + moved.transform_point3(grown.lerp(bone.young, one.young)).as_dvec3();
            let above = at.y - island.floor(at.with_y(1e4));
            assert!(above > -0.15, "{}: {} is {above:.2} m above the ground", actor.actor_name, bone.name);
            if bone.name.contains("toe1_a") {
                assert!(above < 0.25, "{}: {} is {above:.2} m above the ground", actor.actor_name, bone.name);
            }
        }
    }
    assert!(cast.show(&rig, &mut wardrobe, DVec3::ZERO, 0.0).is_empty(), "nobody sees them from there");
}

#[test]
fn the_open_mouth_points_along_the_breath() {
    let (_, rig) = model();
    for mass in [HATCHLING, ADULT] {
        let anatomy = Anatomy::new(mass);
        let pose = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z).pose();
        for way in [Vec3::NEG_Z, Vec3::new(0.4, 0.0, -1.0), Vec3::new(0.0, -0.4, -1.0)].map(Vec3::normalize) {
            let mut motion = Motion::default();
            let shut = rig.bones(&anatomy, &Figure::default(), &pose, &mut motion, TICK as f32);
            let mut last = shut.clone();
            for _ in 0..90 {
                motion.breathe(way);
                last = rig.bones(&anatomy, &Figure::default(), &pose, &mut motion, TICK as f32);
            }
            let (head, jaw) = (rig.head[0], rig.mouth[0]);
            let start = |bones: &[Affine3A], bone: usize| {
                Vec3::from(bones[bone].transform_point3a(rig.rest[bone] + rig.young[bone] * anatomy.young()))
            };
            let mouth = rig.lips(&anatomy, &Figure::default(), &last) - start(&last, head).midpoint(start(&last, jaw));
            assert!(mouth.angle_between(way) < 0.25, "{mass} {way} {}", mouth.normalize());
            // The jaw stays on the head, and the head on the neck.
            let apart = |bones: &[Affine3A], a: usize, b: usize| start(bones, a).distance(start(bones, b));
            for (a, b) in [(head, jaw), (rig.back[10], head), (rig.back[9], rig.back[10])] {
                assert!((apart(&last, a, b) - apart(&shut, a, b)).abs() < 0.02 * anatomy.size);
            }
            // Afterwards all is as it was.
            for _ in 0..180 {
                motion.breathe(Vec3::ZERO);
                last = rig.bones(&anatomy, &Figure::default(), &pose, &mut motion, TICK as f32);
            }
            assert!(start(&last, head).distance(start(&shut, head)) < 0.02);
        }
    }
}

/// The lips that the flight code brings to the water are those that one sees, whatever the neck does.
#[test]
fn the_lips_are_where_the_flight_code_thinks() {
    let (_, rig) = model();
    for share in [HATCHLING / ADULT, 0.2, 0.5, 1.0] {
        let anatomy = Anatomy::new(share * ADULT);
        let mut dragon = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
        // The tongue ends a little behind them, always at the same place.
        let far: Vec<_> = (0..40)
            .map(|i| {
                for (k, angle) in dragon.angles[flight::anatomy::NECK..=flight::anatomy::SKULL].iter_mut().enumerate() {
                    *angle = 0.7 * (1.3 * i as f32 + 2.1 * k as f32).sin();
                }
                let pose = dragon.pose();
                let bones = rig.bones(&anatomy, &Figure::default(), &pose, &mut Motion::default(), TICK as f32);
                pose.lips(&anatomy).distance(rig.lips(&anatomy, &Figure::default(), &bones)) / anatomy.size
            })
            .collect();
        let [least, most] = [far.iter().copied().fold(1.0, f32::min), far.iter().copied().fold(0.0, f32::max)];
        println!("{share:.2}: {least:.3} to {most:.3} sizes");
        assert!(least > 0.18 && most < 0.31 && most - least < 0.03);
    }
}

/// However long its neck and its legs are, and however it holds them: its paws are where it steps, and its mouth where it bites.
/// And nothing that hangs behind is in the ground.
#[test]
fn all_looks_step_and_bite_where_the_simulation_does() {
    let (skin, rig) = model();
    let mut wardrobe = Wardrobe::new(&skin, Catalogue::new(&defs())).unwrap();
    let hangs = |bone: u8| ["wing_", "tail_"].iter().any(|name| skin.bones[usize::from(bone)].name.starts_with(name));
    let hanging: Vec<usize> = (0..skin.corners.len()).filter(|&i| hangs(skin.corners[i].bones[0])).collect();
    assert!(hanging.len() > 5000);
    for mass in [HATCHLING, ADULT] {
        let anatomy = Anatomy::new(mass);
        let calm = Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z).pose();
        let (mut steps, mut bites, mut lowest) = (0.0f32, 0.0f32, (f32::MAX, 0));
        for seed in 0..100 {
            let look = wardrobe.catalogue().any(seed);
            let dress = wardrobe.dress(&[(look, anatomy.young())]).remove(0);
            let figure = &dress.figure;
            let own = |bone: usize| rig.rest[bone] + rig.off(&anatomy, figure, bone);
            let mut motion = Motion::default();
            for (gape, biting) in [(0.0, false), (0.6, true)] {
                let pose = Pose { gape, ..calm.clone() };
                let mut bones = Vec::new();
                for _ in 0..240 {
                    bones = rig.bones(&anatomy, figure, &pose, &mut motion, TICK as f32);
                }
                assert!(bones.iter().all(|bone| bone.is_finite()), "look {seed}");
                for (leg, foot) in rig.legs.iter().zip(&pose.feet) {
                    let (bone, sole) = leg.sole();
                    let at = bones[bone].transform_point3a(sole + own(bone) - rig.rest[bone]);
                    // Broad ones stand with their legs farther apart, and that is all that may differ.
                    let off = (at - Vec3A::from(foot.at)) / anatomy.size;
                    steps = steps.max(off.y.abs()).max(off.z.abs()).max(off.x.abs() - 0.25);
                }
                for &i in &hanging {
                    let (corner, at) = (&skin.corners[i], Vec3A::from(dress.points[i].position));
                    let part =
                        |k: usize| bones[usize::from(corner.bones[k])].transform_point3a(at).y * f32::from(corner.weights[k]) / 255.0;
                    let high = ((0..4).map(part).sum::<f32>() + pose.position.y as f32) / anatomy.size;
                    lowest = if high < lowest.0 { (high, seed) } else { lowest };
                }
                if biting {
                    let plain = rig.bones(&anatomy, &Figure::default(), &pose, &mut Motion::default(), TICK as f32);
                    let off = rig.lips(&anatomy, figure, &bones).distance(rig.lips(&anatomy, &Figure::default(), &plain));
                    bites = bites.max(off / anatomy.size);
                }
            }
        }
        println!(
            "{mass} kg: paws are up to {steps:.3} sizes off, mouths {bites:.3}, and wings and tails at least {:.2} above the ground, in look {}",
            lowest.0, lowest.1
        );
        assert!(steps < 0.06 && bites < 0.03 && lowest.0 > 0.0);
    }
}

#[test]
fn flames_burn_where_the_body_is() {
    let (skin, rig) = model();
    for mass in [HATCHLING, ADULT] {
        let anatomy = Anatomy::new(mass);
        let mut pose = Dragon::flying(DVec3::ZERO, Vec3::NEG_Z * 20.0, Quat::IDENTITY).pose();
        pose.open = [1.0; 2];
        let bones = rig.bones(&anatomy, &Figure::default(), &pose, &mut Motion::default(), 1.0 / 60.0);
        let (limbs, hide) = (rig.limbs(&anatomy, &Figure::default(), &bones), flight::Hide::new(&anatomy, &pose));
        assert_eq!(limbs.len(), hide.pieces.len());
        // The young are drawn with a shorter neck and a shorter tail. Of a wing, only the side is the same.
        let most = if mass == ADULT { 0.35 } else { 2.5 };
        for (i, (limb, piece)) in limbs.iter().zip(&hide.pieces).enumerate().take(10) {
            for (a, b) in limb.ends.iter().zip(piece.ends) {
                let off = Vec3A::from(*a).distance(b) / anatomy.size;
                assert!(off < most, "{mass:.0} kg: piece {i} is {off} sizes off");
            }
        }
        for (limb, piece) in limbs[10..].iter().zip(&hide.pieces[10..]) {
            assert_eq!(limb.ends[1].x > 0.0, piece.ends[1].x > 0.0, "it is the other wing");
        }
    }
    // Soot on the neck stays there.
    let mut soot = [0.0; flight::hide::PIECES];
    soot[2] = 1.0;
    let on = rig.on_bones(&soot);
    let of = |name: &str| on[skin.bones.iter().position(|bone| bone.name == name).unwrap()];
    assert!(of("neck_02") > 0.7 && of("tail_05") < 0.01 && of("wing_f3_03.L") < 0.01, "{} {}", of("neck_02"), of("tail_05"));
}
