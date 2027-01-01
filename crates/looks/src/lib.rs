//! What one dragon looks like, as a list of traits: how long its horns are, how its tail ends, which colour its belly has.
//!
//! Each [`Trait`] is a number of its own, and every mix of numbers makes a whole dragon. So whoever makes a look only has to
//! give numbers: today that is chance ([`Catalogue::any`]), later it can be genes, where each adds a little to some traits.
//! `assets/data/looks.ron` says how far each trait goes.
//!
//! [`body`] makes the shape of a dragon of its traits, and [`coat`] its colours.

pub mod body;
pub mod chance;
pub mod coat;
mod pieces;
pub mod wardrobe;

use std::ops::Index;

use dragon_core::lerp;
use serde::{Deserialize, Serialize};
pub use wardrobe::{Dress, Wardrobe};

macro_rules! traits {
    ($($name:ident)*) => {
        /// Everything in which dragons of one kind can differ. The place in this list is the number of a trait in saves, so new
        /// ones go to the end. `looks.ron` says what each of them means.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[repr(u8)]
        pub enum Trait { $($name,)* }

        impl Trait {
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

traits! {
    Female Girth Chest Shoulders NeckLength NeckThickness TailLength TailThickness Throat LimbThickness Paws HeadSize
    SnoutLength SnoutWidth SnoutDepth SnoutBend Beak SkullWidth Crown Brow Cheeks JawDepth Chin NoseBump NoseRidge EyeSize Fangs
    WingSize WingLength WingBreadth WingScallops WingTears WingClaws TuckedWings RaisedWings DrapedWings Claws
    HornLength HornThickness HornBluntness HornSweep HornSpread HornCurl HornFlare HornTwist SecondHorns SideHorns SideHornCurl
    CheekHorns NoseHorn BrowSpikes JawSpikes ChinSpikes
    CrestNeck CrestBack CrestTail CrestLean CrestPlates CrestGaps CrestSplit Mane ShoulderSpikes Scutes JointSpikes
    TailClub TailThorns TailBarb
    BackHue BackChroma BackLight FlankHue FlankChroma FlankLight MottleHue MottleChroma MottleLight BellyHue BellyChroma BellyLight
    PatternHue PatternChroma PatternLight AccentHue AccentChroma AccentLight PointsHue PointsChroma PointsLight
    MembraneHue MembraneChroma MembraneLight HemHue HemChroma HemLight HornHue HornChroma HornLight TipHue TipChroma TipLight
    CrestHue CrestChroma CrestLight IrisHue IrisChroma IrisLight RimHue RimChroma RimLight MouthHue MouthChroma MouthLight ClawLight
    BackReach BellyReach Softness Mottle Points Fade FaceAccent FaceMask ThroatAccent
    Bars BarCount BarWidth Spots SpotSize Rings Net Stripes Speckles PatternReach
    WingArm WingHem WingBars WingSpots WingEye WingVeins HornTipReach HornRings
    Pupil Gloss Contrast Sheen SheenHue Layout
    NeckHeld NeckArch HeadHeld TailHeld TailCurl LegLength ForeLegs
    NeckTaper NeckDepth Hood Nape Gullet BackArch Belly Hips Gaunt TailTaper TailBulge TailDepth Haunches Shanks Toes
    SkullHeight NoseWidth SnoutNotch Underbite Profile Casque
    WingArms WingRoot WingHook WingStreamers WingSplit WingBillow WingFingers
    ArchedWings FlatWings LowWings WingsHigh WingsOut WingsOpen
    Collar Whiskers NeckSpikes TailSpikes WingSpikes TailSickle
}

/// How many traits there are.
pub const COUNT: usize = Trait::ALL.len();

impl Trait {
    /// Its name as the shapes of the model have it, such as `neck_length`.
    pub fn shape(self) -> String {
        let mut name = String::new();
        for c in format!("{self:?}").chars() {
            if c.is_uppercase() && !name.is_empty() {
                name.push('_');
            }
            name.extend(c.to_lowercase());
        }
        name
    }
}

/// How one dragon looks. It never changes, however old the dragon gets.
///
/// Each trait is a step from 0 to 255. 0 is the least that `looks.ron` allows, 255 the most, and [`Look::USUAL`] always what is
/// usual there. So numbers of genes can be added up around that.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Look([u8; COUNT]);

impl Look {
    pub const USUAL: u8 = 128;

    pub fn of(&self, which: Trait) -> u8 {
        self.0[which as usize]
    }

    pub fn set(&mut self, which: Trait, step: u8) {
        self.0[which as usize] = step;
    }
}

impl Default for Look {
    /// The dragon that the model shows.
    fn default() -> Self {
        Self([Self::USUAL; COUNT])
    }
}

impl std::fmt::Debug for Look {
    /// Only what is unusual about it.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_map().entries(Trait::ALL.iter().map(|&which| (which, self.of(which))).filter(|(_, step)| *step != Self::USUAL)).finish()
    }
}

/// As bytes, so messages stay small. Traits that a list is too short for are the usual ones.
impl Serialize for Look {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.as_slice().serialize(to)
    }
}

impl<'de> Deserialize<'de> for Look {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let steps = Vec::<u8>::deserialize(from)?;
        if steps.len() > COUNT {
            return Err(serde::de::Error::custom("it has traits that this version doesn't know"));
        }
        let mut look = Self::default();
        look.0[..steps.len()].copy_from_slice(&steps);
        Ok(look)
    }
}

/// What `looks.ron` says about a trait.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub name: Trait,
    pub summary: String,
    pub least: f32,
    /// What the model shows.
    pub usual: f32,
    pub most: f32,
    /// How far chance usually moves it from there, in the same unit.
    #[serde(default)]
    pub spread: f32,
}

/// A look with a name, or only some traits of one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub name: String,
    /// How often chance takes it, compared with the others of its group.
    #[serde(default)]
    pub often: f32,
    /// Degrees that chance turns all its hues by, together and in either direction. So they still go well with each other.
    #[serde(default)]
    pub turns: f32,
    pub traits: Vec<Value>,
}

/// A trait and its value. Chance takes any from `from` to `to`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Value(pub Trait, pub f32, pub f32);

/// Styles for the same part of a dragon, of which each dragon has one or a mix of two.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    /// How often a dragon has a mix of two styles, from 0 to 1.
    #[serde(default)]
    pub mixed: f32,
    pub styles: Vec<Style>,
}

/// All traits, and what chance makes of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    pub traits: Vec<About>,
    pub groups: Vec<Group>,
    /// Looks of certain dragons, by name.
    pub known: Vec<Style>,
}

/// The traits of a look in the units of `looks.ron`.
#[derive(Clone, Debug, PartialEq)]
pub struct Values([f32; COUNT]);

impl Index<Trait> for Values {
    type Output = f32;

    fn index(&self, which: Trait) -> &f32 {
        &self.0[which as usize]
    }
}

impl Catalogue {
    /// Says what is wrong with it, if something is.
    pub fn check(self) -> Result<Self, String> {
        if let Some((i, about)) = self.traits.iter().enumerate().find(|(i, about)| Trait::ALL.get(*i) != Some(&about.name)) {
            return Err(format!("{:?} is not trait number {i}. They must have the same order as in crates/looks/src/lib.rs", about.name));
        }
        if self.traits.len() != COUNT {
            return Err(format!("{:?} is missing", Trait::ALL[self.traits.len()]));
        }
        for about in &self.traits {
            let ordered = about.least <= about.usual && about.usual <= about.most && about.least < about.most;
            if !ordered || !(0.0..1e6).contains(&about.spread) {
                return Err(format!("the numbers of {:?} have no order", about.name));
            }
        }
        for style in self.groups.iter().flat_map(|group| &group.styles).chain(&self.known) {
            for Value(which, from, to) in &style.traits {
                let about = &self.traits[*which as usize];
                if !(about.least..=about.most).contains(from) || !(about.least..=about.most).contains(to) {
                    return Err(format!("{which:?} of {} is out of range", style.name));
                }
            }
        }
        match self.groups.iter().find(|group| group.styles.iter().map(|style| style.often.max(0.0)).sum::<f32>() <= 0.0) {
            Some(group) => Err(format!("chance can't take any style of {}", group.name)),
            None => Ok(self),
        }
    }

    pub fn value(&self, look: &Look, which: Trait) -> f32 {
        let about = &self.traits[which as usize];
        let (step, usual) = (f32::from(look.of(which)), f32::from(Look::USUAL));
        if step < usual {
            lerp(about.least, about.usual, step / usual)
        } else {
            lerp(about.usual, about.most, (step - usual) / (255.0 - usual))
        }
    }

    pub fn values(&self, look: &Look) -> Values {
        Values(std::array::from_fn(|i| self.value(look, Trait::ALL[i])))
    }

    /// The step that is nearest to a value.
    pub fn step(&self, which: Trait, value: f32) -> u8 {
        let about = &self.traits[which as usize];
        let usual = f32::from(Look::USUAL);
        let share = |from: f32, to: f32| if to > from { ((value - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 };
        let step = if value < about.usual {
            usual * share(about.least, about.usual)
        } else {
            usual + (255.0 - usual) * share(about.usual, about.most)
        };
        step.round() as u8
    }

    /// One of the looks with a name. Whatever is not in it is usual.
    pub fn known(&self, name: &str) -> Option<Look> {
        let style = self.known.iter().find(|style| style.name == name)?;
        let mut look = Look::default();
        style.traits.iter().for_each(|&Value(which, from, to)| look.set(which, self.step(which, 0.5 * (from + to))));
        Some(look)
    }

    /// A look from words, for tools: `usual`, a name from `known`, or a number for one by chance. More traits can follow, as in
    /// `usual+WingLength=1+Hue=200`.
    pub fn named(&self, words: &str) -> Result<Look, String> {
        let mut parts = words.split('+');
        let name = parts.next().unwrap_or_default();
        let mut look = match name.parse::<u64>() {
            Ok(seed) => self.any(seed),
            Err(_) if name == "usual" => Look::default(),
            Err(_) => self.known(name).ok_or_else(|| format!("no look is called {name}"))?,
        };
        for part in parts {
            let (name, value) = part.split_once('=').ok_or_else(|| format!("{part} has no ="))?;
            let which = Trait::ALL.iter().find(|which| format!("{which:?}") == name).ok_or_else(|| format!("no trait is called {name}"))?;
            look.set(*which, self.step(*which, value.parse().map_err(|_| format!("{value} is no number"))?));
        }
        Ok(look)
    }
}
