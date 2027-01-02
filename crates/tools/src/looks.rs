//! Sheets of dragons that look different, drawn as the game draws them.

use std::error::Error;
use std::path::Path;

use defs::{Definitions, LookoutDragon, PoseName, WingPose};
use flight::anatomy::{ADULT, Anatomy};
use glam::{DVec3, Vec3};
use render::{Camera, Frame, Quality, Renderer};
use rig::{Motion, cast};

use crate::{picture, shots};

/// The size of each picture on a sheet, and the one with the word `large`.
const SIZE: [u32; 2] = [640, 400];
const LARGE: [u32; 2] = [1920, 1080];

/// Where the eye is from the dragon, in metres to its right, up and ahead, and the same for what it looks at.
fn view(name: &str) -> Option<([f32; 3], [f32; 3])> {
    Some(match name {
        "stands" | "young" => ([-5.9, 1.6, 6.9], [-0.1, -0.2, 0.75]),
        "side" => ([-8.8, 1.2, -0.6], [0.0, -0.3, -0.6]),
        "behind" => ([-4.4, 2.9, -6.4], [0.0, -0.35, -0.2]),
        "above" => ([-1.6, 8.6, -2.4], [0.0, -0.4, -0.5]),
        "open" => ([-5.6, 9.0, 7.4], [0.0, 0.3, -0.6]),
        "head" => ([-2.2, 0.55, 0.9], [0.0, 0.10, -0.75]),
        "face" => ([-0.95, 0.22, 0.15], [0.0, 0.02, -0.28]),
        "flank" => ([-2.6, 0.9, 0.9], [0.0, 0.0, 0.3]),
        "neck" => ([-2.8, 2.3, 2.6], [0.0, 0.3, 1.0]),
        "shoulders" => ([-0.9, 2.3, 2.1], [0.0, 0.35, 0.75]),
        _ => return None,
    })
}

/// `what` is a view, and `looks` are names of known looks or numbers that chance starts from.
pub fn sheet(path: &Path, what: &str, looks: &[String]) -> Result<(), Box<dyn Error>> {
    let (eye, at) = view(what).ok_or("the view is stands, side, behind, above, open, head, face, flank, neck, shoulders or young")?;
    let (words, looks): (Vec<&String>, Vec<&String>) = looks.iter().partition(|look| *look == "large");
    let size = if words.is_empty() { SIZE } else { LARGE };
    let scene = shots::scene()?;
    let defs = Definitions::read(Path::new("assets/data"))?;
    let weather = defs.weather;
    let mut renderer = Renderer::for_pictures(size, Path::new("assets"), &scene, Quality::High.into())?;
    let (rig, mut wardrobe) = shots::dragons()?;
    let place = scene.island.place("plateau").ok_or("the plateau is gone")?;
    let anatomy = Anatomy::new(if what == "young" { flight::anatomy::HATCHLING } else { ADULT });
    let folded = defs.key_poses[PoseName::Folded as usize].wings;
    let spread = WingPose { up: 6.0, back: 0.0, open: 1.0, elbow: 1.0, ..folded };
    let both_wings = [if what == "open" { spread } else { folded }; 2];
    let like = defs.lookout_dragons.into_iter().next().ok_or("nobody is at the lookout")?;
    let stance = LookoutDragon { east: place.x, south: place.z, both_wings, ..cast::straight(like) };
    let pose = cast::pose(&stance, &anatomy, 1.0, |p| scene.island.floor(p));
    let across = (looks.len() as f32).sqrt().ceil() as usize;
    let (wide, high) = (size[0] as usize, size[1] as usize);
    let mut sheet = vec![255u8; across * wide * looks.len().div_ceil(across) * high * 4];
    let mut time = 100.0;
    for (i, name) in looks.iter().enumerate() {
        let look = wardrobe.catalogue().named(name)?;
        let start = std::time::Instant::now();
        let dress = wardrobe.dress(&[(look, anatomy.young())]).remove(0);
        let made = start.elapsed().as_secs_f64() * 1000.0;
        let mut motion = Motion::default();
        // The view of the head goes where that is, and the others stay with the hips.
        let bones = rig.bones(&anatomy, &dress.figure, &pose, &mut Motion::default(), 1.0);
        let middle = if matches!(what, "head" | "face") { rig.lips(&anatomy, &dress.figure, &bones).as_dvec3() } else { DVec3::ZERO };
        // The dragon looks north, which is along -z.
        let real = |[right, up, ahead]: [f32; 3]| pose.position + middle + (Vec3::new(right, up, -ahead) * anatomy.size).as_dvec3();
        let (eye, to) = (real(eye), real(at));
        let eye = DVec3::new(eye.x, eye.y.max(scene.island.floor(eye.with_y(1e4)) + 0.4), eye.z);
        let way = (to - eye).as_vec3().normalize();
        let camera = Camera { eye, yaw: way.x.atan2(-way.z), pitch: way.y.asin(), roll: 0.0, view: Camera::VIEW };
        renderer.cut();
        for _ in 0..40 {
            time += 1.0 / 60.0;
            let bones = rig.bones(&anatomy, &dress.figure, &pose, &mut motion, 1.0 / 60.0);
            let (young, dress) = (anatomy.young(), Some(dress.clone()));
            let dragon = render::Animal { id: 1, at: pose.position, young, female: false, dress, toasted: 0.0, bones };
            renderer.draw(&Frame {
                camera,
                hour: 15.5,
                time,
                weather: &weather,
                dragons: &[dragon],
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
        }
        let (_, pixels) = renderer.picture();
        for (y, row) in pixels.chunks_exact(wide * 4).enumerate() {
            let to = ((i / across * high + y) * across + i % across) * wide * 4;
            sheet[to..to + wide * 4].copy_from_slice(row);
        }
        println!("{name}: made in {made:.1} ms");
    }
    picture::write(path, across * wide, looks.len().div_ceil(across) * high, 4, &sheet)?;
    println!("{}", path.display());
    Ok(())
}
