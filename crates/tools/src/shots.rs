//! Pictures of places on the island, drawn without a window.

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use defs::Definitions;
use dragon_core::{EntityId, TICK};
use flight::Mind;
use glam::DVec3;
use looks::{Catalogue, Wardrobe};
use render::{Camera, Frame, Renderer, Scene, Settings};
use rig::Rig;
use rig::cast::{Cast, Shown};
use rig::creatures::Rigs;
use sim::{Land, Reflexes, Simulation};
use world::island::Island;
use world::skin::Skin;
use world::trunks::Trunks;

use crate::picture;

pub fn scene() -> std::io::Result<Scene> {
    let island = Island::load(Path::new("assets/island"))?;
    let nature = world::nature::Nature::read(Path::new("assets/data"))?;
    Ok(Scene { island: Arc::new(island), nature: Arc::new(nature) })
}

/// What dragons need to be drawn.
pub fn dragons() -> Result<(Rig, Wardrobe), Box<dyn Error>> {
    let skin = Skin::load("assets/models/dragon.skin")?;
    Ok((Rig::new(&skin.bones)?, Wardrobe::new(&skin, Catalogue::new(&Definitions::read(Path::new("assets/data"))?))?))
}

/// A camera and an hour. `what` is `lookout`, a place of the island, `flight` with a share of the way
/// that `speed` flies, or numbers with commas: east, up, south, yaw and pitch in degrees, and the hour.
fn spot(island: &Island, what: &str) -> Result<(Camera, Option<f32>), Box<dyn Error>> {
    let camera = |eye: DVec3, yaw: f32, pitch: f32| Camera { eye, yaw, pitch, roll: 0.0, view: Camera::VIEW };
    if what == "lookout" {
        let lookout = &island.info.lookout;
        return Ok((camera(lookout.eye, lookout.yaw, lookout.pitch), Some(lookout.hour)));
    }
    if let Some(share) = what.strip_prefix("flight,") {
        return Ok((crate::speed::camera(island, share.trim().parse()?), Some(10.0)));
    }
    if let Some(place) = island.place(what) {
        let eye = DVec3::new(place.x, island.floor(place + DVec3::Y * 3.0) + 2.0, place.z);
        return Ok((camera(eye, 0.0, 0.0), None));
    }
    let numbers: Vec<f64> = what.split(',').map(|word| word.trim().parse()).collect::<Result<_, _>>()?;
    let get = |i: usize| numbers.get(i).copied().unwrap_or(0.0);
    // A height with a plus is above the ground or the sea.
    let above = what.split(',').nth(1).is_some_and(|word| word.trim().starts_with('+'));
    let floor = if above { f64::from(island.height(get(0), get(2)).max(0.0)) } else { 0.0 };
    let eye = DVec3::new(get(0), get(1) + floor, get(2));
    let turned = camera(eye, get(3).to_radians() as f32, get(4).to_radians() as f32);
    Ok((turned, numbers.get(5).map(|&hour| hour as f32)))
}

/// One of the family at the lookout or of a flock, as the renderer wants it.
pub fn drawn(shown: Shown) -> render::Animal {
    let Shown { id, at, young, female, dress, toasted, bones } = shown;
    render::Animal { id, at, young, female, dress, toasted, bones }
}

/// The same for what flies up from a hit.
pub fn flung(puff: rig::crash::Puff) -> render::Burst {
    use rig::crash::Stuff;
    let rig::crash::Puff { at, out, along, wide, strong, stuff, blown } = puff;
    let stuff = match stuff {
        Stuff::Earth => render::Stuff::Earth,
        Stuff::Sand => render::Stuff::Sand,
        Stuff::Stone => render::Stuff::Stone,
        Stuff::Leaves => render::Stuff::Leaves,
        Stuff::Water => render::Stuff::Water,
        Stuff::Scales => render::Stuff::Scales,
        Stuff::Air => render::Stuff::Air,
    };
    render::Burst { at, out, along, wide, strong, stuff, blown }
}

/// The animals of the island, without a dragon that frightens them.
struct Herds {
    simulation: Simulation,
    rigs: Rigs,
    motions: HashMap<EntityId, rig::hoofed::Motion>,
    fish: rig::fish::Rigs,
    shoals: HashMap<EntityId, rig::fish::Motion>,
    rings: render::Rings,
}

impl Herds {
    fn new(scene: &Scene) -> Result<Self, Box<dyn Error>> {
        let data = Path::new("assets/data");
        let land = Land { island: scene.island.clone(), trunks: Arc::new(Trunks::new(&scene.island, &scene.nature)) };
        let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind"))?));
        let numbers = Definitions::read(data)?;
        Ok(Self {
            rigs: Rigs::new(Path::new("assets"), &numbers.creatures),
            fish: rig::fish::Rigs::new(Path::new("assets"), &numbers.fish),
            simulation: Simulation::new(land, mind, numbers),
            motions: HashMap::new(),
            shoals: HashMap::new(),
            rings: render::Rings::default(),
        })
    }

    /// One tick later: the animals and the fish, as [`Frame::animals`] has them.
    fn show(&mut self, island: &Island, eye: DVec3, time: f64) -> [Vec<(u32, Vec<render::Animal>)>; 2] {
        self.simulation.step(&[]);
        let now = self.simulation.snapshot();
        self.rings.pass(time);
        for fish in now.fish.iter().filter(|fish| fish.position.distance(eye) < rig::fish::SEEN) {
            if let Some((at, wide, strong)) = rig::fish::ripples(fish) {
                self.rings.splash(fish.id.0, at, wide, strong, time);
            }
        }
        let animals = self.rigs.show(&now.animals, &mut self.motions, eye, TICK as f32, |_| None, |p| island.floor(p));
        [animals, self.fish.show(&now.fish, &mut self.shoals, eye, TICK as f32)].map(all_drawn)
    }
}

/// All animals of a picture, by the number of their creature.
pub fn all_drawn(all: Vec<(u32, Vec<rig::cast::Shown>)>) -> Vec<(u32, Vec<render::Animal>)> {
    all.into_iter().map(|(creature, same)| (creature, same.into_iter().map(drawn).collect())).collect()
}

pub fn take(folder: &Path, size: [u32; 2], spots: &[String], settings: Settings) -> Result<(), Box<dyn Error>> {
    let start = std::time::Instant::now();
    let scene = scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let mut renderer = Renderer::for_pictures(size, Path::new("assets"), &scene, settings)?;
    println!("{}, ready after {:.1} s", renderer.card(), start.elapsed().as_secs_f32());
    let (rig, mut wardrobe) = dragons()?;
    let mut herds = Herds::new(&scene)?;
    let mut cast = Cast::new(Definitions::read(Path::new("assets/data"))?.lookout_dragons, &scene.island);
    cast.dress(&mut wardrobe);
    let mut time = 100.0;
    for what in spots {
        let (name, what) = what.split_once('=').unwrap_or((what, what));
        let (camera, hour) = spot(&scene.island, what)?;
        renderer.cut();
        for _ in 0..72 {
            time += 1.0 / 60.0;
            let hour = hour.unwrap_or(weather.begins_at_hour);
            let dragons: Vec<_> = cast.show(&rig, &mut wardrobe, camera.eye, 1.0 / 60.0).into_iter().map(drawn).collect();
            let [animals, fish] = herds.show(&scene.island, camera.eye, time);
            renderer.rings(&herds.rings);
            renderer.draw(&Frame {
                camera,
                hour,
                time,
                weather: &weather,
                dragons: &dragons,
                animals: &animals,
                fish: &fish,
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
        }
        let ([width, height], pixels) = renderer.picture();
        let path = folder.join(format!("{name}.png"));
        picture::write(&path, width as usize, height as usize, 4, &pixels)?;
        let sum: f32 = renderer.last_times().iter().map(|time| time.1).sum();
        let passes: Vec<String> = renderer.last_times().iter().map(|(name, time)| format!("{name} {time:.2}")).collect();
        let [(_, [_, there]), (_, [seen, _]), ..] = renderer.room();
        println!(
            "{} {sum:.2} ms: {}. Triangles {:?}. Trees and rocks: {there}, {seen} in one view",
            path.display(),
            passes.join(", "),
            renderer.triangles()
        );
    }
    Ok(())
}
