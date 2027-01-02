//! Checks the catalogue of traits together with the real model.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use glam::Vec3;
use looks::body::Tailor;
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
        let most = corners.iter().map(|&i| off(i)).fold(0.0, f32::max);
        assert!(hidden || most < 0.01, "{kind} {piece} is {most} m off");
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
