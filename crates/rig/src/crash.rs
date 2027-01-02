//! What flies up where a dragon hits the land: dust and clods, chips of stone, leaves, or water. And what whoever
//! steers it feels of that.

use std::collections::HashMap;

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, smoothstep};
use flight::anatomy::{GRAVITY, size_of};
use protocol::{Dragon, Mode};
use world::island::Island;
use world::trunks::Trunks;

/// So hard into something it throws up dust, and so hard it is all that there is. In units of the dragon.
const FROM: f32 = 0.9;
const ALL: f32 = 10.0;
/// How fast it slides at least to do that, and how often it does.
const SLIDES: f32 = 1.8;
const AGAIN: f64 = 0.07;
/// Seconds after a hit in which only a harder one counts as another.
const REST: f64 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Earth,
    Sand,
    Stone,
    Leaves,
    Water,
    /// What claws tear off a dragon.
    Scales,
    /// Nothing but air that wings push away. See [`crate::gust`].
    Air,
}

/// Dust and pieces that fly up from a place.
#[derive(Clone, Copy, Debug)]
pub struct Puff {
    pub at: DVec3,
    /// Out of what was hit, and how fast what hit it slides along, in metres per second.
    pub out: Vec3,
    pub along: Vec3,
    /// Metres, about as wide as what hit it.
    pub wide: f32,
    /// From 0 to 1.
    pub strong: f32,
    pub stuff: Stuff,
    /// Whether only wind moves it. That spreads over the ground, and takes along what is light.
    pub blown: bool,
}

/// What a dragon feels when it hits something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Felt {
    /// The way in which that pushes it. Zero while it slides over something.
    pub way: Vec3,
    /// From 0 to 1.
    pub hard: f32,
}

#[derive(Clone, Copy, Default)]
struct Track {
    hit: f64,
    hard: f32,
    slid: f64,
    flew: bool,
}

/// Follows all dragons.
#[derive(Default)]
pub struct Crashes(HashMap<EntityId, Track>);

/// What there is to fly up at a place on the surface.
pub fn stuff(island: &Island, trunks: &Trunks, at: DVec3, out: Vec3) -> Stuff {
    if island.in_cave(at + (0.4 * out).as_dvec3()) {
        return Stuff::Stone;
    }
    if island.water(at.x, at.z).is_some_and(|level| f64::from(level) >= at.y - 0.1) {
        return Stuff::Water;
    }
    if out.y < 0.6 && trunks.near(at).is_some_and(|(far, _)| far < 0.8) {
        return Stuff::Leaves;
    }
    if (at.y - f64::from(island.bare_height(at.x, at.z))).abs() > 1.2 {
        return Stuff::Stone;
    }
    let [grass, moss, soil, mud, pebbles, sand, rock, earth] = island.ground(at.x, at.z).map(u32::from);
    let choices = [(grass + moss + soil + mud + earth, Stuff::Earth), (sand, Stuff::Sand), (rock + pebbles, Stuff::Stone)];
    choices.into_iter().max_by_key(|choice| choice.0).map_or(Stuff::Earth, |choice| choice.1)
}

impl Crashes {
    /// Looks at a dragon once in each tick. Gives what it feels.
    pub fn follow(&mut self, island: &Island, trunks: &Trunks, now: &Dragon, time: f64, puffs: &mut Vec<Puff>) -> Option<Felt> {
        let size = size_of(now.mass);
        let unit = (GRAVITY * size).sqrt();
        let track = self.0.entry(now.id).or_default();
        let falls = track.flew;
        // Whoever stands, walks or swims touches the land all the time.
        track.flew = now.pose.mode == Mode::Air;
        if time < track.hit {
            // Someone loaded an older save.
            *track = Track { flew: track.flew, ..Track::default() };
        }
        let touch = now.touch;
        if touch.out == Vec3::ZERO || !(falls || track.flew) {
            return None;
        }
        let at = now.pose.position + touch.at.as_dvec3();
        let hard = now.hit / unit;
        let puff = |strong: f32, wide: f32| {
            let stuff = stuff(island, trunks, at, touch.out);
            // What hits the bottom of shallow water throws up the water above that.
            let level = island.water(at.x, at.z).filter(|_| stuff == Stuff::Water);
            let at = level.map_or(at, |level| at.with_y(f64::from(level)));
            Puff { at, out: touch.out, along: touch.slides, wide: wide * size, strong, stuff, blown: false }
        };
        if hard > FROM && (time - track.hit > REST || hard > 1.3 * track.hard) {
            (track.hit, track.hard, track.slid) = (time, hard, time);
            let strong = smoothstep(0.0, 1.0, (hard - FROM) / (ALL - FROM)).max(0.05);
            puffs.push(puff(0.2 + 0.8 * strong, 0.9 + 1.2 * strong));
            return Some(Felt { way: touch.out, hard: strong });
        }
        let slides = touch.slides.length() / unit;
        if slides > SLIDES && time - track.slid > AGAIN * f64::from(size.sqrt()) {
            track.slid = time;
            let strong = smoothstep(SLIDES, 9.0, slides);
            puffs.push(puff(0.2 + 0.5 * strong, 0.7 + 0.3 * strong));
            return Some(Felt { way: Vec3::ZERO, hard: 0.15 + 0.35 * strong });
        }
        None
    }

    /// Forgets dragons that are gone.
    pub fn keep(&mut self, all: &[Dragon]) {
        self.0.retain(|id, _| all.iter().any(|dragon| dragon.id == *id));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use dragon_core::TICK;
    use dragon_core::glam::Quat;
    use flight::anatomy::ADULT;
    use flight::{Style, Touch};
    use protocol::Fight;

    use super::*;

    pub(crate) fn land() -> (std::sync::Arc<Island>, Trunks) {
        let island = std::sync::Arc::new(Island::load("../../assets/island".as_ref()).unwrap());
        let trunks = Trunks::new(&island, &world::nature::Nature::read(std::path::Path::new("../../assets/data")).unwrap());
        (island, trunks)
    }

    pub(crate) fn flies(at: DVec3) -> Dragon {
        Dragon {
            id: EntityId(1),
            player: None,
            pose: flight::Dragon::flying(at, Vec3::NEG_Z * 30.0, Quat::IDENTITY).pose(),
            velocity: Vec3::NEG_Z * 30.0,
            hit: 0.0,
            touch: Touch::default(),
            tumbles: false,
            paddle: 0.0,
            mass: ADULT,
            reserve: 1.0,
            breath: Vec3::ZERO,
            fuel: 1.0,
            recharging: false,
            prey: None,
            hunts: false,
            pool: None,
            drinks: false,
            fed: 1.0,
            water: 1.0,
            fight: Fight::default(),
            effects: Vec::new(),
            style: Style::Poses,
            look: Default::default(),
        }
    }

    #[test]
    fn a_hit_throws_up_dust_once_and_a_slide_does_that_all_along() {
        let (island, trunks) = land();
        let place = island.place("meadow").unwrap();
        let ground = place.with_y(f64::from(island.height(place.x, place.z)));
        let mut crashes = Crashes::default();
        let mut puffs = Vec::new();
        let mut dragon = flies(ground + DVec3::Y * 2.0);
        let mut time = 50.0;
        let mut goes = |crashes: &mut Crashes, dragon: &Dragon, puffs: &mut Vec<Puff>, ticks: usize| {
            let felt = (0..ticks).filter_map(|_| {
                time += TICK;
                crashes.follow(&island, &trunks, dragon, time, puffs)
            });
            felt.collect::<Vec<_>>()
        };
        assert!(goes(&mut crashes, &dragon, &mut puffs, 20).is_empty() && puffs.is_empty(), "it only flies");

        // Down onto the grass. Bodies stay there for a few ticks.
        dragon.hit = 30.0;
        dragon.touch = Touch { at: Vec3::Y * -2.0, out: Vec3::Y, slides: Vec3::ZERO };
        let felt = goes(&mut crashes, &dragon, &mut puffs, 20);
        assert!(felt.len() == 1 && felt[0].way == Vec3::Y && felt[0].hard > 0.5, "{felt:?}");
        assert!(puffs.len() == 1 && puffs[0].stuff == Stuff::Earth && puffs[0].at.distance(ground) < 0.1, "{puffs:?}");
        let hard = puffs[0];

        // Then it slides on.
        puffs.clear();
        dragon.hit = 0.0;
        dragon.touch.slides = Vec3::NEG_Z * 25.0;
        let felt = goes(&mut crashes, &dragon, &mut puffs, 60);
        assert!((6..16).contains(&puffs.len()) && felt.iter().all(|felt| felt.way == Vec3::ZERO), "{} puffs", puffs.len());
        assert!(puffs.iter().all(|puff| puff.strong < 0.7 * hard.strong && puff.wide < hard.wide));

        // Whoever walks there doesn't.
        puffs.clear();
        dragon.pose.mode = Mode::Ground;
        goes(&mut crashes, &dragon, &mut puffs, 1);
        puffs.clear();
        assert!(goes(&mut crashes, &dragon, &mut puffs, 60).is_empty() && puffs.is_empty());
        crashes.keep(&[]);
        assert!(crashes.0.is_empty());
    }

    #[test]
    fn what_flies_up_is_what_was_hit() {
        let (island, trunks) = land();
        let what = |at: DVec3, out: Vec3| stuff(&island, &trunks, at, out);
        let on = |name: &str| {
            let place = island.place(name).unwrap();
            place.with_y(f64::from(island.height(place.x, place.z)))
        };
        assert_eq!(what(on("meadow"), Vec3::Y), Stuff::Earth);
        assert_eq!(what(on("beach"), Vec3::Y), Stuff::Sand);
        assert_eq!(what(on("summit"), Vec3::Y), Stuff::Stone);
        let level = f64::from(island.water(0.0, 3900.0).unwrap());
        assert_eq!(what(DVec3::new(0.0, level, 3900.0), Vec3::Y), Stuff::Water);
        let bark = island.objects().map(|(_, object)| Vec3::from(object.position).as_dvec3() + DVec3::Y * 2.0);
        let bark = { bark }.find(|&p| trunks.near(p).is_some_and(|(far, _)| far < 0.0)).unwrap();
        assert_eq!(what(bark, Vec3::X), Stuff::Leaves);
    }
}
