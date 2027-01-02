//! Read everything once, before the sound card asks for samples.

use std::io;
use std::path::{Path, PathBuf};

use defs::{Creature, Form, FormName};
use glam::Vec2;

pub const RATE: u32 = 32_000;

// One row per sound. Variations have a dash and a number starting at 1.
// Keep the file list and the indices into the mixer in the same place.
macro_rules! clips {
    ($kind:ident { $($name:ident: $path:literal, $n:literal;)* }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $kind { $($name,)* }

        impl $kind {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];
            pub fn files(self) -> (&'static str, usize) {
                match self { $(Self::$name => ($path, $n),)* }
            }
        }
    }
}

clips!(Bed {
    Wind: "island/wind", 1;
    Scrub: "island/scrub", 1;
    Canopy: "island/canopy", 1;
    Songbirds: "island/songbirds", 1;
    Thicket: "island/thicket", 1;
    Crickets: "island/crickets", 1;
    Reeds: "island/reeds", 1;
    Cave: "island/cave", 1;
    Surf: "water/surf", 1;
    Lake: "water/lake", 1;
    Stream: "water/stream", 1;
    Submerged: "water/submerged", 1;
    Wake: "water/wake", 1;
    Glide: "air/glide", 1;
    Dive: "air/dive", 1;
    Edge: "air/edge", 1;
    Jet: "dragon/jet", 1;
    Embers: "dragon/embers", 1;
});

clips!(Cue {
    Turf: "feet/turf", 5;
    Litter: "feet/litter", 5;
    Mud: "feet/mud", 5;
    Grit: "feet/grit", 5;
    Sand: "feet/sand", 5;
    Stone: "feet/stone", 5;
    Earth: "feet/earth", 5;
    Wade: "feet/wade", 5;
    Leap: "feet/leap", 3;
    Land: "feet/land", 3;
    Strike: "feet/strike", 3;
    Branches: "feet/branches", 3;
    Stroke: "air/stroke", 4;
    Recover: "air/recover", 4;
    Open: "air/open", 2;
    Fold: "air/fold", 1;
    Strain: "air/strain", 2;
    Pass: "air/pass", 3;
    Splash: "water/splash", 3;
    Release: "water/release", 2;
    Paddle: "water/paddle", 4;
    TroutSwish: "trout/swish", 3;
    TroutRise: "trout/rise", 2;
    TroutLaunch: "trout/launch", 3;
    TroutPlunge: "trout/plunge", 3;
    Inhale: "dragon/inhale", 3;
    Breathe: "dragon/breathe", 3;
    Pant: "dragon/pant", 3;
    Chomp: "dragon/chomp", 3;
    Swallow: "dragon/swallow", 2;
    Effort: "dragon/effort", 3;
    Adjust: "dragon/adjust", 4;
    Roar: "dragon/roar", 2;
    Young: "dragon/young", 2;
    Ignite: "dragon/ignite", 2;
    Graze: "hoofed/graze", 2;
    Hoof: "hoofed/hoof", 5;
    Gull: "island/gull", 3;
    Kite: "island/kite", 2;
    Owl: "island/owl", 3;
    On: "ui/on", 1;
    Off: "ui/off", 1;
    Saved: "ui/saved", 1;
    Loaded: "ui/loaded", 1;
    Error: "ui/error", 1;
});

/// What is played: a cue, or the call of a creature by its place in [`Voices::calls`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sound {
    Cue(Cue),
    Call(usize),
}

impl From<Cue> for Sound {
    fn from(cue: Cue) -> Self {
        Self::Cue(cue)
    }
}

/// What one form of a creature sounds like.
#[derive(Clone, Copy, Debug)]
pub struct Voice {
    /// Without one it is silent.
    pub call: Option<usize>,
    pub pitch: f32,
    /// How fast its steps and bites play.
    pub steps: f32,
}

/// The voices of all creatures. Several can share the recordings of one.
#[derive(Clone, Debug, Default)]
pub struct Voices {
    /// The recordings of each call, and how many of them there are. The name is that of the files, without their number.
    pub calls: Vec<(PathBuf, usize)>,
    /// For each creature, what its forms sound like.
    all: Vec<Vec<(FormName, Voice)>>,
}

impl Voices {
    pub fn new(assets: &Path, creatures: &[Creature]) -> Self {
        let mut calls: Vec<(PathBuf, usize)> = Vec::new();
        let mut voice = |form: &Form| {
            let call = form.call.as_ref().map(|name| {
                let path = assets.join("creatures").join(name);
                calls.iter().position(|(own, _)| *own == path).unwrap_or_else(|| {
                    let takes = (1..).take_while(|&i| recording(&path, i).is_file()).count();
                    calls.push((path, takes));
                    calls.len() - 1
                })
            });
            (form.form, Voice { call, pitch: form.call_pitch, steps: form.step_pitch })
        };
        let all = creatures.iter().map(|creature| creature.forms.iter().map(&mut voice).collect()).collect();
        Self { calls, all }
    }

    /// One that isn't in the data is silent.
    pub fn of(&self, creature: u32, form: FormName) -> Voice {
        let forms = self.all.get(creature as usize).map_or(&[][..], |forms| forms);
        let own = forms.iter().find(|(own, _)| *own == form).or(forms.first());
        own.map_or(Voice { call: None, pitch: 1.0, steps: 1.0 }, |(_, voice)| *voice)
    }
}

/// The file of one of several recordings. The first one has the number 1.
fn recording(path: &Path, number: usize) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!("-{number}.flac"));
    name.into()
}

#[derive(Default)]
pub struct Clip(Box<[[i16; 2]]>);

impl Clip {
    fn read(path: &Path) -> io::Result<Self> {
        let mut file = claxon::FlacReader::open(path).map_err(io::Error::other)?;
        let info = file.streaminfo();
        if info.bits_per_sample != 16 || info.sample_rate != RATE || !matches!(info.channels, 1 | 2) {
            return Err(io::Error::other("expected mono or stereo 16-bit FLAC at 32000 Hz"));
        }
        let length = info.samples.unwrap_or(0);
        if !(2..=u64::from(RATE) * 120).contains(&length) {
            return Err(io::Error::other("missing or invalid length"));
        }
        let mut frames = Vec::with_capacity(length as usize);
        let mut samples = file.samples();
        let mut next = || -> io::Result<i16> {
            let sample = samples.next().ok_or_else(|| io::Error::other("short recording"))?;
            Ok(sample.map_err(io::Error::other)? as i16)
        };
        for _ in 0..length {
            let left = next()?;
            frames.push([left, if info.channels == 1 { left } else { next()? }]);
        }
        Ok(Self(frames.into_boxed_slice()))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Linear interpolation between samples. Loops are already crossfaded in the files.
    pub fn at(&self, position: f64) -> Vec2 {
        let i = position as usize;
        let j = if i + 1 == self.len() { 0 } else { i + 1 };
        let frame = |[l, r]: [i16; 2]| Vec2::new(f32::from(l), f32::from(r));
        frame(self.0[i]).lerp(frame(self.0[j]), (position - i as f64) as f32) * (1.0 / 32768.0)
    }
}

pub struct Bank {
    pub beds: Vec<Clip>,
    pub cues: Vec<Vec<Clip>>,
    pub calls: Vec<Vec<Clip>>,
    pub missing: usize,
}

impl Bank {
    pub fn clip(&self, sound: Sound, take: usize) -> &Clip {
        match sound {
            Sound::Cue(cue) => &self.cues[cue as usize][take],
            Sound::Call(call) => &self.calls[call][take],
        }
    }

    pub fn load(assets: &Path, voices: &Voices) -> Self {
        let folder = assets.join("sounds");
        let mut missing = 0;
        let mut read = |path: PathBuf| {
            Clip::read(&path).unwrap_or_else(|error| {
                if missing < 3 {
                    eprintln!("Sound {}: {error}", path.display());
                }
                missing += 1;
                Clip::default()
            })
        };
        let beds = Bed::ALL.iter().map(|bed| read(folder.join(bed.files().0).with_extension("flac"))).collect();
        let cues = Cue::ALL
            .iter()
            .map(|cue| {
                let (name, count) = cue.files();
                let path = folder.join(name);
                if count == 1 { vec![read(path.with_extension("flac"))] } else { (1..=count).map(|i| read(recording(&path, i))).collect() }
            })
            .collect();
        // One without any recordings shows up as missing.
        let calls = voices.calls.iter().map(|(path, takes)| (1..=(*takes).max(1)).map(|i| read(recording(path, i))).collect()).collect();
        Self { beds, cues, calls, missing }
    }
}
