use std::collections::{HashMap, HashSet};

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

/// The triangles of the finest shape that have this material.
fn faces<'a>(skin: &'a Skin, material: &str) -> &'a [[u32; 3]] {
    let part = skin.parts.iter().find(|part| skin.materials[part.material as usize].male.color.contains(material)).unwrap();
    skin.indices[part.first as usize..(part.first + part.count) as usize].as_chunks().0
}

/// There was a gap between two muscles of each wing, from above the shoulder down to the armpit. Everyone saw it as a hole.
#[test]
fn nobody_can_look_through_the_body() {
    let (skin, _) = model();
    // Corners at the same place are one, and the tongue is a piece of its own.
    let mut places = HashMap::new();
    let mut one = |i: u32| {
        let next = places.len();
        *places.entry(skin.corners[i as usize].position.map(f32::to_bits)).or_insert(next)
    };
    let faces: Vec<[usize; 3]> = ["body", "head"].iter().flat_map(|name| faces(&skin, name)).map(|face| face.map(&mut one)).collect();
    let mut piece: Vec<usize> = (0..places.len()).collect();
    fn first(piece: &mut [usize], mut i: usize) -> usize {
        while piece[i] != i {
            piece[i] = piece[piece[i]];
            i = piece[i];
        }
        i
    }
    for [a, b, c] in &faces {
        for other in [b, c] {
            let (from, to) = (first(&mut piece, *a), first(&mut piece, *other));
            piece[from] = to;
        }
    }
    let body = first(&mut piece, faces[0][0]);
    let faces: Vec<_> = faces.into_iter().filter(|face| first(&mut piece, face[0]) == body).collect();
    let mut edges = HashMap::new();
    for [a, b, c] in &faces {
        for (a, b) in [(a, b), (b, c), (c, a)] {
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert!(edges.values().all(|&faces| faces == 2), "the skin is open somewhere");
    let corners: HashSet<usize> = faces.iter().flatten().copied().collect();
    // Euler's rule: each tunnel takes 2 from the 2 that a ball has.
    let tunnels = (2 + edges.len() as i64 - corners.len() as i64 - faces.len() as i64) / 2;
    assert_eq!(tunnels, 0, "there are tunnels through the body");
}

/// If the fingers close in the wrong order, the skin between them turns over and cuts through itself. And the skin of the
/// shoulder has to take all of the turn of the arm, without being wrung.
#[test]
fn the_skin_of_closed_wings_is_not_inside_out() {
    let (skin, rig) = model();
    let arm = |i: u32| {
        let corner = &skin.corners[i as usize];
        (0..4).any(|k| corner.weights[k] > 25 && skin.bones[usize::from(corner.bones[k])].name.starts_with("wing"))
    };
    let shoulders: Vec<_> = faces(&skin, "body").iter().copied().filter(|face| face.iter().any(|&i| arm(i))).collect();
    let parts = [("wings", faces(&skin, "wing"), 0.12), ("arms", &shoulders[..], 0.01)];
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
        for (name, faces, most) in parts {
            let (mut wrong, mut all) = (0.0, 0.0);
            for face in faces {
                let [a, b, c] = face.map(place);
                let double = (b.0 - a.0).cross(c.0 - a.0);
                all += double.length();
                wrong += if double.dot(a.1 + b.1 + c.1) < 0.0 { double.length() } else { 0.0 };
            }
            println!("{mass} kg, folded {fold:?}: {:.2}% of the skin of its closed {name} is inside out", 100.0 * wrong / all);
            assert!(wrong < most * all, "the skin of the closed {name} of {mass} kg is folded in the wrong order");
        }
    }
}

/// How long the line is in which two triangles go through each other.
fn cut(a: &[Vec3A; 3], b: &[Vec3A; 3]) -> f32 {
    // Where an edge goes through a triangle.
    let through = |from: Vec3A, to: Vec3A, face: &[Vec3A; 3]| {
        let out = (face[1] - face[0]).cross(face[2] - face[0]);
        let (before, behind) = (out.dot(from - face[0]), out.dot(to - face[0]));
        let at = from + (to - from) * (before / (before - behind));
        let inside = || (0..3).all(|i| out.dot((face[(i + 1) % 3] - face[i]).cross(at - face[i])) >= 0.0);
        (before * behind < 0.0 && inside()).then_some(at)
    };
    let edges = [(a, b), (b, a)].into_iter().flat_map(|(a, b)| (0..3).map(move |i| (a[i], a[(i + 1) % 3], b)));
    let points: Vec<Vec3A> = edges.filter_map(|(from, to, face)| through(from, to, face)).collect();
    points.iter().flat_map(|a| points.iter().map(|b| a.distance(*b))).fold(0.0, f32::max)
}

/// Traits make fingers longer, skin larger and bodies broader, and each dragon folds its wings in its own way. Where one
/// layer of skin goes through another, its wings look broken.
#[test]
fn closed_wings_of_all_looks_hardly_cut_through_anything() {
    let (skin, rig) = model();
    let catalogue = Catalogue::new(&defs());
    let mut wardrobe = Wardrobe::new(&skin, catalogue.clone()).unwrap();
    let grown: HashSet<u32> = skin.varied.as_ref().unwrap().grain.iter().map(|grain| grain.corner).collect();
    let wings = faces(&skin, "wing");
    let faces: Vec<[u32; 3]> = wings.iter().chain(faces(&skin, "body")).copied().filter(|face| !grown.contains(&face[0])).collect();
    let folded = defs().key_poses[PoseName::Folded as usize].wings;
    let stance = LookoutDragon { both_wings: [folded; 2], ..straight() };
    for (mass, mean, most) in [(ADULT, 2.2, 27.0), (HATCHLING, 1.3, 17.0)] {
        let anatomy = Anatomy::new(mass);
        let pose = pose(&stance, &anatomy, 1.0, |_| 0.0);
        let looks: Vec<_> = (1..=60).map(|number| (catalogue.any(number), anatomy.young())).collect();
        let cuts: Vec<f32> = wardrobe
            .dress(&looks)
            .iter()
            .map(|dress| {
                let bones = rig.bones(&anatomy, &dress.figure, &pose, &mut Motion::default(), TICK as f32);
                let open = |i: u32| Vec3A::from(dress.points[i as usize].position);
                let place = |i: u32| {
                    let corner = &skin.corners[i as usize];
                    let share = |k: usize| f32::from(corner.weights[k]) / 255.0 / anatomy.size;
                    (0..4).map(|k| bones[usize::from(corner.bones[k])].transform_point3a(open(i)) * share(k)).sum::<Vec3A>()
                };
                let middles: Vec<Vec3A> = faces.iter().map(|face| face.iter().map(|&i| open(i)).sum::<Vec3A>() / 3.0).collect();
                let placed: Vec<[Vec3A; 3]> = faces.iter().map(|face| face.map(place)).collect();
                // Only triangles in the same cell of a grid can touch.
                let mut cells: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
                let mut pairs = HashSet::new();
                for (i, face) in placed.iter().enumerate() {
                    let cell = |v: Vec3A| (v * 10.0).floor().as_ivec3();
                    let (low, high) = (cell(face[0].min(face[1]).min(face[2])), cell(face[0].max(face[1]).max(face[2])));
                    for (x, y, z) in
                        (low.x..=high.x).flat_map(|x| (low.y..=high.y).flat_map(move |y| (low.z..=high.z).map(move |z| (x, y, z))))
                    {
                        let here = cells.entry([x, y, z]).or_default();
                        // Skin that is close together in an open wing may touch.
                        pairs.extend(here.iter().filter(|&&k| k < wings.len() && middles[i].distance(middles[k]) > 0.35).map(|&k| (k, i)));
                        here.push(i);
                    }
                }
                pairs.iter().map(|&(a, b)| cut(&placed[a], &placed[b])).sum()
            })
            .collect();
        let (average, worst) = (cuts.iter().sum::<f32>() / cuts.len() as f32, cuts.iter().copied().fold(0.0, f32::max));
        println!("{mass} kg: closed wings cut through skin for {average:.2} m on average, and {worst:.1} m at most");
        assert!(average < mean && worst < most, "{mass} kg: {cuts:.1?}");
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
