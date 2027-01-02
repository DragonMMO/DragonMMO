//! Checks the catalogue of traits together with the real model.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use glam::{Quat, Vec3};
use looks::body::{SHUT, Tailor};
use looks::{COUNT, Catalogue, Look, Trait, Wardrobe, shape_of};
use world::skin::Skin;

fn catalogue() -> Catalogue {
    Catalogue::new(&defs::Definitions::read(Path::new("../../assets/data")).unwrap())
}

fn skin() -> &'static Skin {
    static SKIN: OnceLock<Skin> = OnceLock::new();
    SKIN.get_or_init(|| Skin::load("../../assets/models/dragon.skin").unwrap())
}

#[test]
fn every_shape_of_the_model_has_a_trait_and_every_kind_of_piece_grows() {
    let varied = skin().varied.as_ref().unwrap();
    let names: HashSet<String> = Trait::ALL.iter().map(|which| shape_of(*which)).collect();
    for shape in &varied.shapes {
        assert!(names.contains(&shape.name), "no trait belongs to the shape {}", shape.name);
    }
    Tailor::new(skin()).unwrap();
}

#[test]
fn the_usual_look_is_the_model() {
    let tailor = Tailor::new(skin()).unwrap();
    let points = tailor.points(&catalogue().values(&Look::default()), 0.0);
    let place = |i: u32| Vec3::from(points[i as usize].position);
    let off = |i: u32| place(i).distance(skin().corners[i as usize].position.into());
    let varied = skin().varied.as_ref().unwrap();
    let mut grown: HashMap<u16, Vec<u32>> = HashMap::new();
    for grain in &varied.grain {
        grown.entry(grain.piece).or_default().push(grain.corner);
    }
    let on_pieces: HashSet<u32> = grown.values().flatten().copied().collect();
    for i in (0..points.len() as u32).filter(|i| !on_pieces.contains(i)) {
        assert!(off(i) < 1e-5, "corner {i} is {} m off", off(i));
    }
    for (piece, corners) in grown {
        let kind = &varied.pieces[usize::from(piece)].kind;
        // Those that the usual one doesn't have are nothing but a point below the skin.
        let hidden = corners.iter().all(|&i| place(i) == place(corners[0]));
        let new = ["barb", "horn_second", "joint", "mane", "scute", "shoulder", "thorn"];
        let new = new.iter().chain(&["collar", "neckspike", "sickle", "tailspike", "whisker", "wingspike"]).any(|new| new == kind);
        assert_eq!(hidden, new, "{kind} {piece}");
        // Rims go where the skin is, which is farther.
        let rim = |i: u32| varied.grain.iter().any(|grain| grain.corner == i && grain.ring == 0);
        for (all, limit) in [(false, 0.01), (true, 0.04)] {
            let most = corners.iter().filter(|&&i| all || !rim(i)).map(|&i| off(i)).fold(0.0, f32::max);
            assert!(hidden || most < limit, "{kind} {piece} is {most} m off");
        }
    }
}

/// The point of a triangle that is nearest to another point.
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let out = (b - a).cross(c - a);
    let flat = p - out * (p - a).dot(out) / out.length_squared().max(1e-20);
    if [(a, b), (b, c), (c, a)].iter().all(|(a, b)| (b - a).cross(flat - a).dot(out) >= 0.0) {
        return flat;
    }
    let on = |a: Vec3, b: Vec3| a + (b - a) * ((p - a).dot(b - a) / (b - a).length_squared().max(1e-20)).clamp(0.0, 1.0);
    [on(a, b), on(b, c), on(c, a)].into_iter().min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p))).unwrap()
}

/// 1 inside of a closed skin, and 0 outside.
fn around(p: Vec3, skin: impl Iterator<Item = [Vec3; 3]>) -> f32 {
    let seen = |t: [Vec3; 3]| {
        let [a, b, c] = t.map(|q| (q - p).normalize_or_zero());
        2.0 * a.dot(b.cross(c)).atan2(1.0 + a.dot(b) + b.dot(c) + c.dot(a))
    };
    skin.map(seen).sum::<f32>() / (4.0 * std::f32::consts::PI)
}

#[test]
fn nobody_can_look_into_a_horn() {
    let tailor = Tailor::new(skin()).unwrap();
    let catalogue = catalogue();
    let varied = skin().varied.as_ref().unwrap();
    let grown: HashSet<u32> = varied.grain.iter().map(|grain| grain.corner).collect();
    // Wings have two sides in one place.
    let full = skin().parts.iter().take(skin().materials.len()).filter(|part| {
        let name = &skin().materials[part.material as usize].male.color;
        !name.contains("wing") && !name.contains("eye")
    });
    let skins: Vec<[u32; 3]> = full
        .flat_map(|part| skin().indices[part.first as usize..][..part.count as usize].as_chunks::<3>().0)
        .filter(|t| !grown.contains(&t[0]))
        .copied()
        .collect();
    let mut rims: HashMap<u16, Vec<u32>> = HashMap::new();
    for grain in varied.grain.iter().filter(|grain| grain.ring == 0) {
        // Near the mouth it may be the inside of that which is nearest.
        if !["jaw", "chin", "whisker"].contains(&&varied.pieces[usize::from(grain.piece)].kind[..]) {
            rims.entry(grain.piece).or_default().push(grain.corner);
        }
    }
    let model = |i: u32| Vec3::from(skin().corners[i as usize].position);
    let rims: Vec<(u16, Vec<u32>, Vec<[u32; 3]>)> = rims
        .into_iter()
        .map(|(piece, rim)| {
            let root = model(rim[0]);
            (piece, rim, skins.iter().filter(|t| model(t[0]).distance(root) < 0.4).copied().collect())
        })
        .collect();
    for seed in 0..40 {
        for young in [0.0, 0.5, 1.0] {
            let points = tailor.points(&catalogue.values(&catalogue.any(seed)), young);
            let at = |i: u32| Vec3::from(points[i as usize].position);
            for (piece, rim, there) in &rims {
                if rim.iter().all(|&i| at(i) == at(rim[0])) {
                    continue;
                }
                let there: Vec<[Vec3; 3]> = there.iter().map(|t| t.map(at)).collect();
                for &i in rim {
                    let far = |t: &[Vec3; 3]| nearest(at(i), *t).distance_squared(at(i));
                    let Some(t) = there.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { continue };
                    let out = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                    let above = (at(i) - t[0]).dot(out);
                    // Where an arm grows into the body, the nearest skin is inside of it. So look how much of it is all around.
                    if above > 0.01 && around(at(i), skins.iter().map(|t| t.map(at))) > 0.5 {
                        continue;
                    }
                    let kind = &varied.pieces[usize::from(*piece)].kind;
                    assert!(above < 0.01, "look {seed}, young {young}: the rim of {kind} {piece} is {above} m above the skin");
                }
            }
        }
    }
}

#[test]
fn no_tooth_comes_out_of_the_other_jaw() {
    let tailor = Tailor::new(skin()).unwrap();
    let catalogue = catalogue();
    let varied = skin().varied.as_ref().unwrap();
    let jaw = skin().bones.iter().position(|bone| bone.name == "jaw").unwrap();
    let on_jaw = |i: u32| usize::from(skin().corners[i as usize].bones[0]) == jaw;
    let grown: HashSet<u32> = varied.grain.iter().map(|grain| grain.corner).collect();
    let mut triangles: [Vec<[u32; 3]>; 2] = Default::default();
    for part in skin().parts.iter().take(skin().materials.len()) {
        let name = &skin().materials[part.material as usize].male.color;
        let own = skin().indices[part.first as usize..][..part.count as usize].as_chunks::<3>().0;
        if !name.contains("wing") && !name.contains("eye") {
            triangles[usize::from(name.contains("hard"))].extend(own.iter().filter(|triangle| !grown.contains(&triangle[0])));
        }
    }
    let [bare, hard] = triangles;
    let place = |i: u32| skin().corners[i as usize].position.map(|x| (x + 0.0).to_bits());
    let mut beside: HashMap<[u32; 3], Vec<u32>> = HashMap::new();
    for triangle in &hard {
        triangle.iter().for_each(|&i| beside.entry(place(i)).or_default().extend(triangle));
    }
    // The teeth that grow: their corners, and the one at the tip.
    let shape = varied.shapes.iter().find(|shape| shape.name == "fangs").unwrap();
    let grows: HashMap<u32, f32> =
        varied.moves[shape.first as usize..][..shape.count as usize].iter().map(|by| (by.corner, Vec3::from(by.by).length())).collect();
    let mut teeth: Vec<(Vec<u32>, u32)> = Vec::new();
    for &corner in grows.keys() {
        if teeth.iter().any(|(tooth, _)| tooth.contains(&corner)) {
            continue;
        }
        let mut tooth = vec![corner];
        let mut next = 0;
        while next < tooth.len() {
            let new: Vec<u32> = beside[&place(tooth[next])].iter().copied().filter(|i| !tooth.contains(i)).collect();
            new.into_iter().for_each(|i| {
                if !tooth.contains(&i) {
                    tooth.push(i)
                }
            });
            next += 1;
        }
        let long = |i: &u32| grows.get(i).copied().unwrap_or(0.0);
        let tip = *tooth.iter().max_by(|a, b| long(a).total_cmp(&long(b))).unwrap();
        teeth.push((tooth, tip));
    }
    assert_eq!(teeth.len(), 58);

    for number in 0..200 {
        let values = catalogue.values(&catalogue.any(number));
        let points = tailor.points(&values, 0.0);
        let hinge = skin().bones[jaw].at + tailor.figure(&values, 0.0, &points).joints[jaw];
        let closed = |i: u32| {
            let at = Vec3::from(points[i as usize].position);
            if on_jaw(i) { hinge + Quat::from_rotation_x(SHUT) * (at - hinge) } else { at }
        };
        let mut skins: [Vec<[Vec3; 3]>; 2] = Default::default();
        for triangle in &bare {
            if triangle.iter().all(|&i| on_jaw(i) == on_jaw(triangle[0])) {
                skins[usize::from(on_jaw(triangle[0]))].push(triangle.map(closed));
            }
        }
        for (tooth, tip) in &teeth {
            let end = closed(*tip);
            let long = tooth.iter().map(|&i| closed(i).distance(end)).fold(0.0, f32::max);
            let roots: Vec<Vec3> = tooth.iter().map(|&i| closed(i)).filter(|p| p.distance(end) > 0.85 * long).collect();
            let root = roots.iter().sum::<Vec3>() / roots.len() as f32;
            for &[a, b, c] in &skins[usize::from(!on_jaw(*tip))] {
                let out = (b - a).cross(c - a);
                let (from, to) = ((root - a).dot(out), (end - a).dot(out));
                if from >= 0.0 || to <= 0.0 {
                    continue;
                }
                let p = root + (end - root) * (from / (from - to));
                let goes = [(a, b), (b, c), (c, a)].iter().all(|&(one, two)| out.dot((two - one).cross(p - one)) >= 0.0);
                // Small teeth may just touch the skin.
                assert!(!goes || p.distance(end) < 0.005, "look {number}: a tooth comes out by {:.0} mm", 1000.0 * p.distance(end));
            }
        }
    }
}

#[test]
fn motion_knows_where_fingers_of_wings_end() {
    let tailor = Tailor::new(skin()).unwrap();
    let catalogue = catalogue();
    let joint = |name: String| skin().bones.iter().position(|bone| bone.name == name).unwrap();
    // The ways of the last two parts of each finger of a wing.
    let ways = |look: &Look, young: f32| {
        let values = catalogue.values(look);
        let figure = tailor.figure(&values, young, &tailor.points(&values, young));
        std::array::from_fn::<_, 4, _>(|i| {
            let [from, to] =
                [2, 3].map(|part| joint(format!("wing_f{}_0{part}.R", i + 1))).map(|bone| skin().bones[bone].at + figure.joints[bone]);
            [to - from, figure.tips[i]].map(Vec3::normalize)
        })
    };
    for young in [0.0, 1.0] {
        let usual = ways(&Look::default(), young);
        for number in 0..200 {
            for (finger, ([middle, tip], [was, ended])) in ways(&catalogue.any(number), young).into_iter().zip(usual).enumerate() {
                // Traits turn whole fingers, and hardly bend one.
                let bent = tip.angle_between(Quat::from_rotation_arc(was, middle) * ended).to_degrees();
                assert!(bent < 30.0, "finger {} of look {number} at {young}: {bent:.0} degrees", finger + 1);
            }
        }
    }
}

#[test]
fn chance_gives_the_same_look_again_and_never_the_same_to_two() {
    let catalogue = catalogue();
    let looks: Vec<Look> = (0..2000).map(|seed| catalogue.any(seed)).collect();
    assert_eq!(looks[7], catalogue.any(7));
    assert_eq!(looks.iter().collect::<HashSet<_>>().len(), looks.len());
    // Chance reaches at least two thirds of the range of nearly every trait.
    let narrow: Vec<Trait> = (Trait::ALL.iter().copied())
        .filter(|&which| {
            let (least, most) = looks.iter().map(|look| look.of(which)).fold((255, 0), |(a, b), x| (x.min(a), x.max(b)));
            most - least < 85
        })
        .collect();
    assert!(narrow.len() < 6, "chance leaves these nearly as they are: {narrow:?}");
}

#[test]
fn values_and_steps_belong_together() {
    let catalogue = catalogue();
    for which in Trait::ALL {
        let about = &catalogue.traits[which as usize];
        assert_eq!(catalogue.value(&Look::default(), which), about.usual);
        for value in [about.least, about.usual, about.most] {
            let mut look = Look::default();
            look.set(which, catalogue.step(which, value));
            assert!((catalogue.value(&look, which) - value).abs() < 1e-3 * (about.most - about.least), "{which:?} {value}");
        }
    }
}

#[test]
fn a_look_survives_messages_and_new_traits() {
    let look = catalogue().any(3);
    let bytes = postcard::to_stdvec(&look).unwrap();
    assert_eq!(postcard::from_bytes::<Look>(&bytes).unwrap(), look);
    // One from before the last trait was there.
    let old: Vec<u8> = Trait::ALL[..COUNT - 1].iter().map(|&which| look.of(which)).collect();
    let read: Look = postcard::from_bytes(&postcard::to_stdvec(&old).unwrap()).unwrap();
    assert!(Trait::ALL[..COUNT - 1].iter().all(|&which| read.of(which) == look.of(which)));
    assert_eq!(read.of(Trait::ALL[COUNT - 1]), Look::USUAL);
}

#[test]
fn no_look_tears_the_skin() {
    let tailor = Tailor::new(skin()).unwrap();
    let catalogue = catalogue();
    let grown: HashSet<u32> = skin().varied.as_ref().unwrap().grain.iter().map(|grain| grain.corner).collect();
    let full = skin().parts.iter().take(skin().materials.len());
    let triangles: Vec<[u32; 3]> =
        full.flat_map(|part| skin().indices[part.first as usize..][..part.count as usize].as_chunks::<3>().0.to_vec()).collect();
    for seed in 0..40 {
        let values = catalogue.values(&catalogue.any(seed));
        for young in [0.0, 0.5, 1.0] {
            let points = tailor.points(&values, young);
            assert!(points.iter().all(|point| Vec3::from(point.position).is_finite()));
            let at = |i: u32| Vec3::from(points[i as usize].position);
            let (mut flipped, mut all) = (0.0, 0.0);
            for t in triangles.iter().filter(|t| !grown.contains(&t[0])) {
                let now = (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0]));
                let was = |i: u32| {
                    let (old, small) = (skin().corners[i as usize].position, skin().young[i as usize].position);
                    Vec3::from(old).lerp(small.into(), young)
                };
                let was = (was(t[1]) - was(t[0])).cross(was(t[2]) - was(t[0]));
                all += now.length();
                flipped += if now.dot(was) < 0.0 { now.length() } else { 0.0 };
            }
            assert!(flipped < 0.01 * all, "look {seed}, young {young}: {:.2} % of its skin is inside out", 100.0 * flipped / all);
        }
    }
}

#[test]
fn nobody_has_to_wait_for_a_shape() {
    let looks: Vec<(Look, f32)> = (0..3).map(|seed| (catalogue().any(seed), 0.4)).collect();
    let mut wardrobe = Wardrobe::new(skin(), catalogue()).unwrap();
    let first = wardrobe.dress(&looks[..1]).remove(0);
    let soon = wardrobe.ask(&looks);
    assert!(soon[0].as_ref().is_some_and(|dress| Arc::ptr_eq(dress, &first)), "it was there already");
    assert!(soon[2].is_none(), "the last of them can't be there at once");
    let begin = std::time::Instant::now();
    let asked = loop {
        let all: Option<Vec<_>> = wardrobe.ask(&looks).into_iter().collect();
        if let Some(all) = all {
            break all;
        }
        assert!(begin.elapsed().as_secs() < 60, "they never come");
        std::thread::yield_now();
    };
    // They are the same as those that somebody waits for.
    let waited = Wardrobe::new(skin(), catalogue()).unwrap().dress(&looks);
    for (a, b) in asked.iter().zip(&waited) {
        assert!(a.points == b.points && a.figure == b.figure);
    }
}

#[test]
fn a_shape_is_made_once_and_kept_while_others_come_and_go() {
    let catalogue = catalogue();
    let looks: Vec<(Look, f32)> = (0..6).map(|seed| (catalogue.any(seed), 0.0)).collect();
    let mut wardrobe = Wardrobe::new(skin(), catalogue).unwrap();
    let first = wardrobe.dress(&looks[..2]);
    assert_eq!(first.len(), 2);
    for i in 0..3000 {
        wardrobe.dress(&looks[2 + i / 800..][..1]);
        assert!(Arc::ptr_eq(&wardrobe.dress(&[looks[0], looks[0]])[1], &first[0]), "it was made again");
    }
    assert!(!Arc::ptr_eq(&wardrobe.dress(&looks[1..2])[0], &first[1]), "nobody wore it for long, and it is still there");
}
