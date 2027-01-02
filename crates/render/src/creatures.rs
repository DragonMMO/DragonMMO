//! The models of all creatures, by their numbers. One is only on the graphics card while such an animal is near, and
//! another thread reads its files. So hundreds of creatures take no more room than those that one can meet in one place.

use std::io;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use defs::Creature;
use glam::DVec3;

use crate::animals::{Animal, Animals, Files, HOOFED_OFF};
use crate::frame::View;
use crate::gpu::Gpu;
use crate::shader::Draw;

/// How long a model stays on the card when no such animal is near any more, in seconds.
const STAYS: f64 = 30.0;

enum Stall {
    Empty,
    Opens(JoinHandle<io::Result<Files>>),
    /// The model, and when such an animal was near for the last time.
    Full(Box<Animals>, f64),
    /// Its files are missing or wrong. That was said once.
    Broken,
}

pub struct Creatures {
    assets: PathBuf,
    all: Vec<(Creature, Stall)>,
}

impl Creatures {
    pub fn new(assets: &Path, creatures: Vec<Creature>) -> Self {
        Self { assets: assets.into(), all: creatures.into_iter().map(|creature| (creature, Stall::Empty)).collect() }
    }

    /// Takes the animals of this frame, see [`crate::Frame::animals`]. Only what one can see waits for its model.
    pub fn show(&mut self, gpu: &Gpu, near: &[(u32, Vec<Animal>)], eye: DVec3, moving: bool, views: &[View], time: f64) {
        let clean = (&Default::default(), &Default::default());
        for (number, (creature, stall)) in (0..).zip(&mut self.all) {
            let own = near.iter().find(|(own, _)| *own == number).map(|(_, animals)| &animals[..]);
            if let (Some(_), Stall::Empty) = (own, &*stall) {
                let folder = creature.folder(&self.assets);
                *stall = Stall::Opens(std::thread::spawn(move || Files::read(&folder.join("model.skin"), &folder)));
            }
            let seen = own.is_some_and(|animals| !animals.is_empty());
            if let Stall::Opens(opens) = stall
                && (seen || opens.is_finished())
            {
                let Stall::Opens(opens) = std::mem::replace(stall, Stall::Broken) else { continue };
                match opens.join().unwrap_or_else(|_| Err(io::Error::other("it could not be read"))) {
                    Ok(files) => *stall = Stall::Full(Box::new(Animals::new(gpu, files, &HOOFED_OFF, None)), time),
                    Err(error) => eprintln!("The model of the {}: {error}", creature.name),
                }
            }
            if let Stall::Full(model, last) = stall {
                if own.is_some() {
                    *last = time;
                } else if (time - *last).abs() > STAYS {
                    *stall = Stall::Empty;
                    continue;
                }
                model.show(gpu, own.unwrap_or_default(), clean, eye, moving, views);
            }
        }
    }

    fn models(&self) -> impl Iterator<Item = &Animals> {
        self.all.iter().filter_map(|(_, stall)| if let Stall::Full(model, _) = stall { Some(&**model) } else { None })
    }

    /// How many there were to draw, and how many had room.
    pub fn room(&self) -> [usize; 2] {
        self.models().map(Animals::room).fold([0; 2], |sum, room| [sum[0] + room[0], sum[1] + room[1]])
    }

    /// All models that are on the card, with [`Animals::groups`] of each.
    pub fn groups(&self, gpu: &Gpu, program: &Draw) -> Vec<(&Animals, Vec<[wgpu::BindGroup; 2]>)> {
        self.models().filter(|model| model.room()[1] > 0).map(|model| (model, model.groups(gpu, program))).collect()
    }
}
