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
use protocol::Sheep;
use protocol::sheep::Kind;
use render::{Camera, Frame, Renderer, Scene, Settings};
use rig::Rig;
use rig::cast::{Cast, Shown};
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

/// The sheep, deer and trout of the island, without a dragon that frightens them.
struct Flocks {
    simulation: Simulation,
    rigs: rig::sheep::Rigs,
    motions: HashMap<EntityId, rig::sheep::Motion>,
    trout: rig::trout::Rig,
    shoals: HashMap<EntityId, rig::trout::Motion>,
    rings: render::Rings,
}

impl Flocks {
    fn new(scene: &Scene) -> Result<Self, Box<dyn Error>> {
        let data = Path::new("assets/data");
        let land = Land { island: scene.island.clone(), trunks: Arc::new(Trunks::new(&scene.island, &scene.nature)) };
        let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind"))?));
        Ok(Self {
            simulation: Simulation::new(land, mind, Definitions::read(data)?),
            rigs: rig::sheep::Rigs::load(Path::new("assets/models"))?,
            motions: HashMap::new(),
            trout: rig::trout::Rig::new(&Skin::load("assets/models/trout.skin")?)?,
            shoals: HashMap::new(),
            rings: render::Rings::default(),
        })
    }

    /// One tick later: the sheep, the deer, and then the trout.
    fn show(&mut self, island: &Island, eye: DVec3, time: f64) -> [Vec<render::Animal>; 3] {
        self.simulation.step(&[]);
        let now = self.simulation.snapshot();
        self.rings.pass(time);
        let near = now.trout.iter().filter(|trout| trout.position.distance(eye) < rig::trout::SEEN);
        let show = |trout: &protocol::Trout| {
            if let Some((at, wide, strong)) = rig::trout::ripples(trout) {
                self.rings.splash(trout.id.0, at, wide, strong, time);
            }
            drawn(self.trout.show(trout, self.shoals.entry(trout.id).or_default(), TICK as f32))
        };
        let trout = near.map(show).collect();
        let near = now.sheep.into_iter().filter(|sheep| sheep.position.distance(eye) < rig::sheep::SEEN);
        let mut show = |sheep: Sheep| {
            let motion = self.motions.entry(sheep.id).or_default();
            drawn(self.rigs.of(sheep.kind).show(&sheep, motion, TICK as f32, None, |p| island.floor(p)))
        };
        let (deer, sheep): (Vec<_>, Vec<_>) = near.partition(|sheep| sheep.kind == Kind::Deer);
        let [sheep, deer] = [sheep, deer].map(|all| all.into_iter().map(&mut show).collect());
        [sheep, deer, trout]
    }
}

pub fn take(folder: &Path, size: [u32; 2], spots: &[String], settings: Settings) -> Result<(), Box<dyn Error>> {
    let start = std::time::Instant::now();
    let scene = scene()?;
    let weather = Definitions::read(Path::new("assets/data"))?.weather;
    let mut renderer = Renderer::for_pictures(size, Path::new("assets"), &scene, settings)?;
    println!("{}, ready after {:.1} s", renderer.card(), start.elapsed().as_secs_f32());
    let (rig, mut wardrobe) = dragons()?;
    let mut flocks = Flocks::new(&scene)?;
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
            let [sheep, deer, trout] = flocks.show(&scene.island, camera.eye, time);
            renderer.rings(&flocks.rings);
            renderer.draw(&Frame {
                camera,
                hour,
                time,
                weather: &weather,
                dragons: &dragons,
                sheep: &sheep,
                deer: &deer,
                trout: &trout,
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
