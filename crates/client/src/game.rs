//! The game without its window: the simulation, the messages to and from it, and what to show.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use defs::{Creature, Definitions, FireBreath, Fireball, Weather};
use dragon_core::{EntityId, FixedClock, PlayerId, TICK, smoothstep};
use flight::anatomy::young_of;
use flight::hide::PIECES;
use flight::strike::Piece;
use flight::{Anatomy, Mind};
use glam::{DVec3, Vec3};
use looks::{Catalogue, Dress, Wardrobe};
use protocol::fireball::Struck;
use protocol::{Animal, Command, Order, Snapshot, Steer};
use rayon::prelude::*;
use render::{Fate, Rings, Scene};
use rig::cast::{Cast, Shown};
use rig::clash::Clashes;
use rig::crash::{Crashes, Felt};
use rig::creatures::Rigs;
use rig::gust::Gusts;
use rig::scorch::{Hit, Scorched};
use rig::wounds::Wounds;
use rig::{Motion, Rig, blast};
use sim::breath::{Jets, Mouth};
use sim::fireball::{Course, Thrower};
use sim::splash::Met;
use sim::{Land, Reflexes, Save, Simulation};
use world::burns::Burns;
use world::island::Island;
use world::nature::Nature;
use world::skin::Skin;
use world::trunks::Trunks;

use crate::link::Link;
use crate::sound::{Sounds, Voices, shows};
use crate::tuning::{self, ClientDefinitions};

pub const ME: PlayerId = PlayerId(1);

#[cfg(test)]
#[path = "../../sim/tests/pastures/mod.rs"]
pub mod pastures;

/// How hard a dragon feels it when a ball of fire leaves its jaws, from 0 to 1.
const KICKS: f32 = 0.10;

/// How far the pieces of a dragon are drawn from where the simulation has them, see [`rig::scorch::apart`]. Many fires ask for
/// the same dragon, so it is only worked out once.
struct Apart<'a> {
    shown: &'a Snapshot,
    places: HashMap<EntityId, usize>,
    known: Vec<OnceLock<Option<[Vec3; PIECES]>>>,
}

impl<'a> Apart<'a> {
    fn new(shown: &'a Snapshot) -> Self {
        let places = shown.dragons.iter().enumerate().map(|(place, dragon)| (dragon.id, place)).collect();
        Self { shown, places, known: vec![OnceLock::new(); shown.dragons.len()] }
    }

    /// The same for one of them, and that dragon. `drawn` are all dragons of this picture, and those of the simulation come
    /// first.
    fn of(&self, game: &Game, drawn: &[render::Animal], id: EntityId) -> Option<(&'a protocol::Dragon, &[Vec3; PIECES])> {
        let place = *self.places.get(&id)?;
        let (dragon, own) = (&self.shown.dragons[place], drawn.get(place)?);
        let apart = self.known[place].get_or_init(|| {
            let (anatomy, _) = game.shown.get(&id)?;
            Some(rig::scorch::apart(anatomy, &dragon.pose, &game.rig.limbs(anatomy, own.figure(), &own.bones)))
        });
        Some((dragon, apart.as_ref()?))
    }
}

pub struct Game {
    /// What only the client knows, and what everything shares.
    pub defs: ClientDefinitions,
    pub numbers: Definitions,
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub assets: PathBuf,
    simulation: Simulation,
    pub link: Link,
    clock: FixedClock,
    /// The last two snapshots that arrived.
    old: Snapshot,
    pub new: Snapshot,
    pub weather: Weather,
    pub scene: Scene,
    pub sounds: Sounds,
    sent: Option<Steer>,
    /// What breath does, and the drops of it that follow from the snapshots.
    fire: FireBreath,
    pub land: Land,
    jets: Jets,
    /// What that does to dragons, and how they burn in the picture.
    scorched: Scorched,
    pub blazes: render::Blazes,
    /// Everything that has burned.
    pub burns: Burns,
    /// Rings on the water around whoever drinks, and where fish touch the surface.
    pub rings: Rings,
    /// What dragons hit, what flies up there, and what the own one felt of it since someone last asked.
    crashes: Crashes,
    clashes: Clashes,
    /// What claws did to them.
    wounds: Wounds,
    pub dust: render::Dust,
    pub felt: Vec<Felt>,
    /// The wind of dodges, the threads of mist that they leave, and where the own dragon threw itself since someone last asked.
    gusts: Gusts,
    pub trails: render::Trails,
    pub dodged: Option<Vec3>,
    /// Balls of fire, where the one goes that grows between the jaws, and whether the simulation knows of that.
    pub balls: render::Balls,
    throw: Option<DVec3>,
    charges: bool,
    /// What bursts will do to the own dragon, and when that gets there.
    pushes: Vec<(f64, Felt)>,
    breathes: bool,
    hunts: bool,
    bites: bool,
    swipes: bool,
    rig: Rig,
    /// The shapes and colours of dragons that are to be seen.
    wardrobe: Wardrobe,
    /// What each dragon wears that is there, see [`Game::welcome`].
    worn: HashMap<EntityId, Arc<Dress>>,
    /// The body that belongs to a mass, and what is left of the last picture, for each dragon.
    shown: HashMap<EntityId, (Anatomy, Motion)>,
    animals: Rigs,
    /// What is left of the last picture of each animal.
    herds: HashMap<EntityId, rig::hoofed::Motion>,
    fish: rig::fish::Rigs,
    /// The same for each fish.
    shoals: HashMap<EntityId, rig::fish::Motion>,
    /// The family at the lookout.
    family: Cast,
    /// Milliseconds that the last ticks took.
    pub tick_time: f64,
}

/// What a player can find out about a ball of fire before it flies. It flies the same way here as in the simulation, over the
/// same land.
#[derive(Clone, Copy)]
pub struct Throws<'a> {
    pub rules: &'a Fireball,
    pub creatures: &'a [Creature],
    pub land: &'a Land,
}

impl<'a> Throws<'a> {
    pub fn island(&self) -> &'a Island {
        &self.land.island
    }

    pub fn trunks(&self) -> &'a Trunks {
        &self.land.trunks
    }

    /// A dragon that somebody sees, with a ball of that share of a full one between its jaws.
    pub fn from(&self, dragon: &protocol::Dragon, anatomy: &Anatomy, charge: f32) -> Thrower {
        sim::fireball::thrower(self.rules, &dragon.pose, anatomy, dragon.velocity, charge)
    }

    /// How a ball flies that is meant for a place.
    pub fn course(&self, from: &Thrower, to: DVec3) -> Course {
        sim::fireball::course(self.rules, self.land, from, to)
    }

    /// Where a ball meets something that flies on as it does now, if it can.
    pub fn meets(&self, from: &Thrower, at: DVec3, velocity: Vec3) -> Option<DVec3> {
        sim::fireball::meets(self.rules, from, at, velocity)
    }

    /// Whether a ball on that course hits somebody made of these pieces, who flies on as they do now.
    pub fn catches(&self, from: &Thrower, course: &Course, at: DVec3, velocity: Vec3, (pieces, wide): (&[Piece], f32)) -> bool {
        sim::fireball::catches(from, course, at, velocity, pieces, wide)
    }
}

/// As the renderer wants it.
fn drawn(shown: Shown) -> render::Animal {
    let Shown { id, at, young, female, dress, toasted, bones } = shown;
    render::Animal { id, at, young, female, dress, toasted, bones }
}

/// The same for what flies up from a hit.
fn flung(puff: rig::crash::Puff) -> render::Burst {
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

/// A drop of fire as the renderer wants it.
fn drop(drop: &sim::breath::Drop) -> render::Drop {
    let fate = match drop.met {
        Met::Nobody => Fate::Flies,
        Met::Clings { .. } => Fate::Landed,
        Met::Glanced => Fate::Lost,
    };
    render::Drop { at: drop.at, velocity: drop.velocity, age: drop.age, fate }
}

fn family(defs: &Definitions, island: &Island) -> Cast {
    Cast::new(defs.lookout_dragons.clone(), island)
}

impl Game {
    /// A world of its own. In each one, other dragons are in it and herds live elsewhere.
    pub fn new(assets: &Path) -> std::io::Result<Self> {
        Self::with_luck(assets, SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos() as u64))
    }

    /// The same luck makes the same world.
    pub fn with_luck(assets: &Path, luck: u64) -> std::io::Result<Self> {
        Self::begin(assets, |land, mind, defs| Simulation::with_luck(land, mind, defs, luck))
    }

    /// For tests: always the same world, with herds at places that never change, also if their regions do.
    #[cfg(test)]
    pub fn for_tests() -> Self {
        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
        let begin = |land, mind, defs| {
            let homes = pastures::homes(&defs);
            Simulation::with_homes(land, mind, defs, homes)
        };
        Self::begin(assets, begin).unwrap()
    }

    fn begin(assets: &Path, begin: impl FnOnce(Land, Reflexes, Definitions) -> Simulation) -> std::io::Result<Self> {
        let data = assets.join("data");
        let (client, defs) = (ClientDefinitions::read(&data)?, Definitions::read(&data)?);
        let (weather, fire, roaring) = (defs.weather, defs.fire_breath, defs.roaring);
        let island = Arc::new(Island::load(&assets.join("island"))?);
        let nature = Arc::new(Nature::new(&defs));
        let trunks = Arc::new(Trunks::new(&island, &nature));
        let family = family(&defs, &island);
        let mind = Reflexes(Arc::new(Mind::load(assets.join("data/flight.mind"))?));
        let skin = Skin::load(assets.join("models/dragon.skin"))?;
        let rig = Rig::new(&skin.bones).map_err(std::io::Error::other)?;
        let wardrobe = Wardrobe::new(&skin, Catalogue::new(&defs)).map_err(std::io::Error::other)?;
        let animals = Rigs::new(assets, &defs.creatures);
        let voices = Arc::new(Voices::new(assets, &defs.creatures));
        let fish = rig::fish::Rigs::new(assets, &defs.fish);
        let land = Land { island: island.clone(), trunks: trunks.clone() };
        let mut simulation = begin(land.clone(), mind, defs.clone());
        let new = simulation.snapshot();
        let mut game = Self {
            defs: client,
            numbers: defs,
            assets: assets.into(),
            simulation,
            link: Link::default(),
            clock: FixedClock::default(),
            old: new.clone(),
            new,
            weather,
            scene: Scene { island, nature },
            sounds: Sounds::new(trunks, voices, fire.opens_at, &roaring),
            sent: None,
            fire,
            land,
            jets: Jets::default(),
            scorched: Scorched::default(),
            wounds: Wounds::default(),
            blazes: render::Blazes::default(),
            burns: Burns::default(),
            rings: Rings::default(),
            crashes: Crashes::default(),
            clashes: Clashes::default(),
            dust: render::Dust::default(),
            gusts: Gusts::default(),
            trails: render::Trails::default(),
            dodged: None,
            felt: Vec::new(),
            balls: render::Balls::default(),
            throw: None,
            charges: false,
            pushes: Vec::new(),
            breathes: false,
            hunts: false,
            bites: false,
            swipes: false,
            rig,
            wardrobe,
            worn: HashMap::new(),
            shown: HashMap::new(),
            animals,
            herds: HashMap::new(),
            fish,
            shoals: HashMap::new(),
            family,
            tick_time: 0.0,
        };
        game.family.dress(&mut game.wardrobe);
        game.send(Command::Join);
        Ok(game)
    }

    pub fn send(&mut self, command: Command) {
        self.link.send(Order { player: ME, command });
    }

    /// Says what to do, if that is new.
    pub fn steer(&mut self, steer: Steer) {
        if self.sent != Some(steer) {
            self.sent = Some(steer);
            self.send(Command::Steer(steer));
        }
    }

    /// Nobody steers for now, so the own dragon stays in the air where it is.
    pub fn wait(&mut self, aim: Vec3) {
        let steer = self.new.of(ME).map_or(Steer { aim, ..Default::default() }, |me| me.waits(&self.numbers.flight_feel, aim));
        self.steer(steer);
    }

    /// Breathes fire from now on, or stops.
    pub fn breathe(&mut self, on: bool) {
        if self.breathes != on {
            self.breathes = on;
            self.send(Command::Breathe(on));
        }
    }

    /// Charges a ball of fire for a place from now on, or lets go of it.
    pub fn hurl(&mut self, at: Option<DVec3>) {
        self.throw = at;
    }

    /// What a player who aims a ball of fire can find out about it.
    pub fn throwing(&self) -> Throws<'_> {
        Throws { rules: &self.numbers.fireball, creatures: &self.numbers.creatures, land: &self.land }
    }

    /// Goes for what the player looks at from now on, and eats it, or stops.
    pub fn hunt(&mut self, on: bool) {
        if self.hunts != on {
            self.hunts = on;
            self.send(Command::Hunt(on));
        }
    }

    pub fn hunts(&self) -> bool {
        self.hunts
    }

    /// Bites again and again while this is on.
    pub fn bite(&mut self, on: bool) {
        if self.bites != on {
            self.bites = on;
            self.send(Command::Bite(on));
        }
    }

    /// Uses its claws again and again while this is on.
    pub fn swipe(&mut self, on: bool) {
        if self.swipes != on {
            self.swipes = on;
            self.send(Command::Swipe(on));
        }
    }

    /// Lets time pass, and gives the world as it looks now.
    pub fn pass(&mut self, seconds: f64) -> Snapshot {
        let ticks = self.clock.advance(seconds);
        let start = std::time::Instant::now();
        if ticks > 0 && (self.throw.is_some() || self.charges) {
            self.charges = self.throw.is_some();
            self.send(Command::Fireball(self.throw));
        }
        for _ in 0..ticks {
            let orders = self.link.orders();
            self.simulation.step(&orders);
            self.link.publish(self.simulation.snapshot());
            while let Some(snapshot) = self.link.snapshot() {
                self.old = std::mem::replace(&mut self.new, snapshot);
                self.sounds.tick(&self.scene.island, &self.defs.effect_looks, &self.old, &self.new, ME);
                self.jets.follow(&self.fire, &self.land, &self.new);
                self.burns.follow(&self.new.lit, self.new.tick);
                self.scorch();
                self.crash();
                self.burst();
            }
        }
        if ticks > 0 {
            let took = start.elapsed().as_secs_f64() * 1000.0 / f64::from(ticks);
            self.tick_time += (took - self.tick_time) * 0.05;
        }
        let mut shown = self.old.blend(&self.new, self.clock.blend());
        self.welcome(&mut shown);
        shown
    }

    /// To make the shape of a dragon takes longer than a picture may, so no picture waits for that, except for the first one
    /// and for the own dragon. Others who come are only there when they have a shape, some pictures later, and whoever grows or
    /// changes wears the old one until then.
    fn welcome(&mut self, shown: &mut Snapshot) {
        let look = |dragon: &protocol::Dragon| (dragon.look, young_of(dragon.mass));
        let looks: Vec<_> = shown.dragons.iter().map(look).collect();
        if self.worn.is_empty() {
            self.wardrobe.dress(&looks);
        } else if let Some(me) = shown.of(ME) {
            self.wardrobe.dress(&[look(me)]);
        }
        let mut old = std::mem::take(&mut self.worn);
        for (dragon, new) in shown.dragons.iter().zip(self.wardrobe.ask(&looks)) {
            self.worn.extend(new.or_else(|| old.remove(&dragon.id)).map(|dress| (dragon.id, dress)));
        }
        shown.dragons.retain(|dragon| self.worn.contains_key(&dragon.id));
    }

    /// What burst in the last tick. Pictures don't know of that.
    #[cfg(test)]
    pub fn blasts(&self) -> &[protocol::Blast] {
        &self.new.blasts
    }

    /// Fire that hits dragons burns on them, and the own one feels that.
    fn scorch(&mut self) {
        let hits = |by: &protocol::Dragon| {
            let by = by.id;
            self.jets.hits(by).iter().map(move |hit| {
                let way = hit.velocity.normalize_or(-hit.out);
                Hit { by, on: hit.on, piece: hit.piece, at: hit.at, way, age: hit.age }
            })
        };
        let hits: Vec<Hit> = self.new.dragons.iter().flat_map(hits).collect();
        let me = self.new.of(ME).map(|me| me.id);
        self.felt.extend(self.scorched.tick(&self.new, &hits, me, |dragon| shows(&self.defs.effect_looks, dragon, tuning::Shown::Flames)));
    }

    /// Throws up dust where dragons hit something, and remembers what the own one feels of that.
    fn crash(&mut self) {
        let (now, time) = (&self.new, self.new.time);
        let mut puffs = Vec::new();
        self.crashes.keep(&now.dragons);
        self.clashes.keep(&now.dragons);
        self.gusts.keep(&now.dragons);
        for dragon in &now.dragons {
            let felt = self.crashes.follow(&self.scene.island, &self.land.trunks, dragon, time, &mut puffs);
            let with = dragon.fight.clinch.and_then(|clinch| now.dragons.iter().find(|other| other.id == clinch.with));
            let pulled = self.clashes.follow((&self.scene.island, &self.land.trunks), dragon, with, &mut puffs);
            self.felt.extend(felt.into_iter().chain(pulled).filter(|_| dragon.player == Some(ME)));
            let dodged = self.gusts.follow(&self.scene.island, &self.land.trunks, dragon, time, &mut puffs);
            self.dodged = dodged.filter(|_| dragon.player == Some(ME)).or(self.dodged);
        }
        let me = now.of(ME).map(|me| me.id);
        self.felt.extend(self.wounds.follow(now, me, &mut puffs));
        self.dust.pass(time);
        for puff in puffs {
            if puff.stuff == rig::crash::Stuff::Water && puff.strong > 0.25 {
                let steep = if puff.blown { 0.6 } else { 1.5 };
                self.rings.splash(u64::MAX, puff.at, 0.8 * puff.wide, steep * puff.strong, time);
            }
            self.dust.burst(flung(puff), time);
        }
    }

    /// What balls of fire throw up where they burst, and how those and a throw shake the own dragon.
    fn burst(&mut self) {
        let time = self.new.time;
        let own = self.new.of(ME).map(|me| me.pose.position);
        // A throw kicks a little, and a full ball the most.
        let me = self.new.of(ME).map(|me| me.id);
        let left = self.new.balls.iter().filter(|ball| Some(ball.by) == me && self.old.balls.iter().all(|old| old.id != ball.id));
        self.felt.extend(left.map(|ball| Felt { way: -ball.velocity.normalize_or_zero(), hard: KICKS * ball.size }));
        for blast in &self.new.blasts {
            let wet = blast.on == Struck::Water;
            // One sees it first. The push of the air comes with the sound.
            let late = own.map_or(0.0, |own| own.distance(blast.at) / f64::from(blast::SOUND));
            self.pushes.extend(own.and_then(|own| blast::feels(blast, own)).map(|felt| (time + late, felt)));
            for puff in blast::throws(&self.scene.island, &self.land.trunks, blast) {
                if puff.stuff == rig::crash::Stuff::Water {
                    self.rings.splash(u64::MAX - 1, puff.at, 1.1 * puff.wide, 1.6 * puff.strong, time);
                }
                self.dust.burst(flung(puff), time);
            }
            let age = self.old.balls.iter().find(|ball| ball.id == blast.ball).map_or(0.0, |ball| ball.age);
            let protocol::Blast { ball, at, out, velocity, size, .. } = *blast;
            self.balls.burst(render::Blast { ball: ball.0, at, out, velocity, age, size, wet }, time);
        }
        self.felt.extend(self.pushes.extract_if(.., |(when, _)| *when <= time).map(|(_, felt)| felt));
    }

    /// Whether the own dragon is in the cave.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn caved(&self) -> bool {
        self.new.of(ME).is_some_and(|me| self.scene.island.in_cave(me.pose.position))
    }

    pub fn me<'a>(&self, shown: &'a Snapshot) -> Option<&'a protocol::Dragon> {
        shown.of(ME)
    }

    /// Roars, if it has the breath for it.
    pub fn call(&mut self) {
        let Some(dragon) = self.new.of(ME) else { return };
        // It is heard at once, and the simulation tells all others.
        if self.sounds.voice(dragon.id, self.new.time) >= 1.0 {
            self.sounds.call(dragon, self.new.time);
            self.send(Command::Roar);
        }
    }

    /// The dragons to draw. The first number says how much time passed.
    pub fn dragons(&mut self, seconds: f32, shown: &Snapshot) -> Vec<render::Animal> {
        // They stay where they are, because they are large and to move them all takes long.
        let masses: HashMap<EntityId, f32> = shown.dragons.iter().map(|dragon| (dragon.id, dragon.mass)).collect();
        self.shown.retain(|id, own| masses.get(id) == Some(&own.0.mass));
        for dragon in &shown.dragons {
            self.shown.entry(dragon.id).or_insert_with(|| (Anatomy::new(dragon.mass), Motion::default()));
        }
        let mut known: HashMap<EntityId, &mut (Anatomy, Motion)> = self.shown.iter_mut().map(|(id, own)| (*id, own)).collect();
        let mut all: Vec<_> = shown.dragons.iter().filter_map(|dragon| known.remove(&dragon.id)).collect();
        let (rig, sounds) = (&self.rig, &self.sounds);
        // No dragon needs to know how another one moves.
        let dresses: Vec<_> = shown.dragons.iter().map(|dragon| self.worn.get(&dragon.id).cloned().unwrap_or_default()).collect();
        let bones = |((dragon, dress), own): ((&protocol::Dragon, &Arc<Dress>), &mut &mut (Anatomy, Motion))| {
            // The mouth points to where fire goes. While a ball grows in it, it does so long before that one is large.
            let (breath, hurls) = (dragon.breath, dragon.fight.hurls);
            own.1.call(sounds.mouth(dragon.id, shown.time).max(breath.length()).max(hurls.length()));
            own.1.breathe(if hurls == Vec3::ZERO { breath } else { hurls.normalize() * smoothstep(0.0, 0.12, hurls.length()) });
            let before = own.1.breathing().0;
            let bones = rig.bones(&own.0, &dress.figure, &dragon.pose, &mut own.1, seconds);
            let young = own.0.young();
            let (id, at, dress) = (dragon.id.0, dragon.pose.position, Some(dress.clone()));
            (render::Animal { id, at, young, female: false, dress, toasted: 0.0, bones }, before)
        };
        let (animals, before): (Vec<_>, Vec<_>) = shown.dragons.par_iter().zip(&dresses).zip(&mut all).with_min_len(4).map(bones).unzip();
        for ((dragon, own), before) in shown.dragons.iter().zip(&all).zip(before) {
            self.sounds.breathe(dragon, shown.time, before, own.1.breathing());
        }
        self.rings.pass(shown.time);
        for (dragon, own) in shown.dragons.iter().zip(&all).filter(|(dragon, _)| dragon.drinks) {
            if let Some(at) = dragon.wet(&own.0) {
                // The throat pumps, and the water moves with that.
                self.rings.touch(dragon.id.0, at, 0.32 * own.0.size, 0.6 + 0.4 * dragon.pose.gulps[1], shown.time);
            }
        }
        animals
    }

    /// Spins threads of mist behind the wings of whoever dodges. `drawn` are all dragons of this picture, and those of the
    /// simulation come first.
    pub fn spin(&mut self, shown: &Snapshot, drawn: &[render::Animal]) {
        self.trails.pass(shown.time);
        for (dragon, own) in shown.dragons.iter().zip(drawn) {
            let much = self.gusts.tears(dragon, shown.time);
            let Some((anatomy, _)) = self.shown.get(&dragon.id).filter(|_| much > 0.0 || self.trails.spins(own.id)) else { continue };
            for (tip, thread) in self.rig.tips(anatomy, own.figure(), &own.bones).into_iter().enumerate() {
                let [much, wide] = [much * thread.much, thread.wide * anatomy.size];
                self.trails.leave((own.id, tip as u8), own.at + thread.at.as_dvec3(), much, wide, shown.time);
            }
        }
    }

    /// The dragons at the lookout that nobody steers, if the eye is near enough to see them.
    pub fn family(&mut self, seconds: f32, eye: DVec3) -> impl Iterator<Item = render::Animal> {
        self.family.show(&self.rig, &mut self.wardrobe, eye, seconds).into_iter().map(drawn)
    }

    /// The animals that are near enough to see, by the number of their creature, see [`render::Frame::animals`].
    /// `drawn_dragons` are all dragons of this picture, and those of the simulation come first.
    pub fn animals(
        &mut self,
        seconds: f32,
        shown: &Snapshot,
        drawn_dragons: &[render::Animal],
        eye: DVec3,
    ) -> Vec<(u32, Vec<render::Animal>)> {
        // The young have other necks and paws than their bodies in the simulation.
        let held = |animal: &Animal| {
            let (by, limb) = animal.loose.and_then(|loose| loose.held)?;
            let (dragon, own) = shown.dragons.iter().zip(drawn_dragons).find(|(dragon, _)| dragon.id == by)?;
            let anatomy = &self.shown.get(&by)?.0;
            Some(self.rig.held(anatomy, own.figure(), &own.bones, &dragon.pose, limb))
        };
        let island = &self.scene.island;
        let all = self.animals.show(&shown.animals, &mut self.herds, eye, seconds, held, |p| island.floor(p));
        self.sounds.animals(shown, eye, &self.herds);
        all.into_iter().map(|(creature, same)| (creature, same.into_iter().map(drawn).collect())).collect()
    }

    /// The fish that are near enough to see, by the number of their sort. Where one touches the surface, that moves.
    pub fn fish(&mut self, seconds: f32, shown: &Snapshot, eye: DVec3) -> Vec<(u32, Vec<render::Animal>)> {
        let near: Vec<_> = shown.fish.iter().filter(|fish| fish.position.distance(eye) < rig::fish::SEEN).collect();
        for fish in &near {
            if let Some((at, wide, strong)) = rig::fish::ripples(fish) {
                self.rings.splash(fish.id.0, at, wide, strong, shown.time);
            }
        }
        let all = self.fish.show(&shown.fish, &mut self.shoals, eye, seconds);
        let under = self.scene.island.water(eye.x, eye.z).is_some_and(|level| eye.y < f64::from(level));
        self.sounds.fish(&near, eye, under, shown.time, &self.shoals);
        all.into_iter().map(|(sort, same)| (sort, same.into_iter().map(drawn).collect())).collect()
    }

    /// The fires to draw. `drawn` are all dragons of this picture, and those of the simulation come first.
    pub fn fires(&self, shown: &Snapshot, drawn: &[render::Animal]) -> Vec<render::Fire> {
        let before = (TICK * (1.0 - self.clock.blend())) as f32;
        let apart = Apart::new(shown);
        // Drops that burn on a dragon belong where that is drawn.
        let settle = |drop: &mut sim::breath::Drop| {
            if let Met::Clings { to, piece, .. } = drop.met
                && let Some((_, apart)) = apart.of(self, drawn, to)
            {
                drop.at += apart[usize::from(piece)].as_dvec3();
            }
        };
        let fire = |(dragon, own): (&protocol::Dragon, &render::Animal)| {
            let (anatomy, _) = self.shown.get(&dragon.id).filter(|_| !self.jets.of(dragon.id).is_empty())?;
            let mouth = own.at + self.rig.lips(anatomy, own.figure(), &own.bones).as_dvec3();
            let mut drops = self.jets.shown(&self.fire, dragon, before, mouth);
            drops.iter_mut().for_each(settle);
            (!drops.is_empty()).then(|| render::Fire {
                id: dragon.id.0,
                size: anatomy.growth,
                mouth,
                velocity: dragon.velocity,
                on: dragon.breath.length() >= self.fire.opens_at,
                drops: drops.iter().map(drop).collect(),
                spray: self.fire,
            })
        };
        shown.dragons.par_iter().zip(drawn).with_min_len(4).filter_map(fire).collect()
    }

    /// The dragons that burn, and the breath that lands on them. `drawn` are all dragons of this picture, and those of the
    /// simulation come first.
    pub fn blaze(&mut self, shown: &Snapshot, drawn: &[render::Animal]) {
        let burning = |(dragon, own): (&protocol::Dragon, &render::Animal)| {
            let skin = self.scorched.of(dragon.id)?;
            let (anatomy, _) = self.shown.get(&dragon.id)?;
            let limbs = self.rig.limbs(anatomy, own.figure(), &own.bones);
            let pieces = limbs.iter().zip(skin.heat).map(|(limb, heat)| render::Hot { ends: limb.ends, radius: limb.radius, heat });
            Some(render::Blaze {
                id: own.id,
                at: own.at,
                velocity: dragon.velocity,
                size: anatomy.growth,
                pieces: pieces.collect(),
                soot: self.rig.on_bones(&skin.soot),
            })
        };
        let bodies = shown.dragons.par_iter().zip(drawn).with_min_len(4).filter_map(burning).collect();
        let apart = Apart::new(shown);
        let lands = |spot: &rig::scorch::Spot| {
            let (on, apart) = apart.of(self, drawn, spot.on)?;
            let by = self.shown.get(&spot.by)?;
            let (at, way) = spot.on(on, apart);
            Some(render::Splash {
                id: spot.by.0 << 20 | spot.on.0,
                at: on.pose.position + at.as_dvec3(),
                way,
                velocity: on.velocity,
                size: by.0.growth,
                age: spot.age,
                strong: spot.strong,
                spray: self.fire,
            })
        };
        let splashes = self.scorched.spots.par_iter().with_min_len(4).filter_map(lands).collect();
        self.blazes.follow(bodies, splashes, world::wind::blowing(&self.weather), shown.time);
    }

    /// The wounds to draw, for the number of each dragon that has some. `drawn` are all dragons of this picture, and those of
    /// the simulation come first.
    pub fn wounds(&self, shown: &Snapshot, drawn: &[render::Animal]) -> HashMap<u64, Vec<render::Wound>> {
        let torn = |wound: rig::wounds::Wound| {
            let rig::wounds::Wound { at, along, out, long, gap, fresh, luck } = wound;
            render::Wound { at, along, out, long, gap, fresh, luck }
        };
        let all = shown.dragons.iter().zip(drawn);
        let all = all.map(|(dragon, own)| (own.id, self.wounds.of(dragon.id, shown.time).map(torn).collect::<Vec<_>>()));
        all.filter(|(_, wounds)| !wounds.is_empty()).collect()
    }

    /// The balls of fire to draw. Those that grow are between the drawn jaws, and all others leave from there. `drawn` are
    /// all dragons of this picture, and those of the simulation come first.
    pub fn throws(&mut self, shown: &Snapshot, drawn: &[render::Animal]) {
        let lips = |dragon: &protocol::Dragon, own: &render::Animal| {
            let (anatomy, _) = self.shown.get(&dragon.id)?;
            Some((anatomy, own.at + self.rig.lips(anatomy, own.figure(), &own.bones).as_dvec3()))
        };
        let grows = |(dragon, own): (&protocol::Dragon, &render::Animal)| {
            let hurls = dragon.fight.hurls;
            let (anatomy, mouth) = if hurls == Vec3::ZERO { None } else { lips(dragon, own) }?;
            Some(render::Ball {
                // Each dragon has only one there, and no ball that flies has such a number.
                id: (1 << 40) + dragon.id.0,
                at: mouth,
                velocity: dragon.velocity,
                way: hurls,
                size: anatomy.growth,
                age: 0.0,
                grown: Some(hurls.length()),
            })
        };
        let flies = |ball: &protocol::Ball| {
            let protocol::Ball { id, at, velocity, size, age, .. } = *ball;
            // Metres from where the simulation has the mouth of its dragon to where that is drawn.
            let by = shown.dragons.iter().zip(drawn).find(|(dragon, _)| dragon.id == ball.by);
            let off = by.and_then(|(dragon, own)| {
                let (anatomy, mouth) = lips(dragon, own)?;
                let from = Mouth::new(&dragon.pose, anatomy, dragon.velocity).at;
                Some((mouth - from) * (-at.distance(from) / f64::from(9.0 * size)).exp())
            });
            render::Ball { id: id.0, at: at + off.unwrap_or_default(), velocity, way: velocity, size, age, grown: None }
        };
        let growing = shown.dragons.iter().zip(drawn).filter_map(grows);
        let all = growing.chain(shown.balls.iter().map(flies)).collect();
        self.balls.follow(all, shown.time);
    }

    /// Goes on with other numbers.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, defs: Definitions) {
        self.family = family(&defs, &self.scene.island);
        (self.fire, self.weather) = (defs.fire_breath, defs.weather);
        self.sounds.tune(defs.fire_breath.opens_at, &defs.roaring);
        self.wardrobe.tune(Catalogue::new(&defs));
        if self.numbers.creatures != defs.creatures {
            self.animals = Rigs::new(&self.assets, &defs.creatures);
        }
        if self.numbers.fish != defs.fish {
            self.fish = rig::fish::Rigs::new(&self.assets, &defs.fish);
        }
        self.simulation.tune(defs.clone());
        self.numbers = defs;
    }

    pub fn save(&mut self) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let path = save_path()?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // The old save stays until the new one is complete.
        let new = path.with_extension("new");
        std::fs::write(&new, self.simulation.save().to_bytes())?;
        std::fs::rename(&new, &path)?;
        Ok(path)
    }

    pub fn load(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        // Without a save of this version, an older one at least says which version it has.
        let before = data_folder()?.join("world.save");
        let path = Some(save_path()?).filter(|path| path.exists() || !before.exists()).unwrap_or(before);
        let save = Save::from_bytes(&std::fs::read(path)?)?;
        self.simulation.load(&save);
        // Snapshots only bring what is new.
        self.burns = self.simulation.burns().clone();
        self.sounds.cut(self.new.time);
        (self.sent, self.throw, self.charges) = (None, None, false);
        self.pushes.clear();
        self.scorched.clear();
        self.wounds.clear();
        (self.breathes, self.hunts, self.bites, self.swipes) = (false, false, false, false);
        self.send(Command::Breathe(false));
        self.send(Command::Hunt(false));
        self.send(Command::Bite(false));
        self.send(Command::Swipe(false));
        self.send(Command::Fireball(None));
        Ok(())
    }
}

fn save_path() -> Result<PathBuf, &'static str> {
    Ok(data_folder()?.join(format!("world-{}.save", Save::VERSION)))
}

pub fn data_folder() -> Result<PathBuf, &'static str> {
    let folder = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_DATA_HOME"));
    let folder = folder.map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    Ok(folder.ok_or("there is no folder for saves")?.join("DragonMMO"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_glides_on_without_a_key_and_waits_if_nobody_steers() {
        let mut game = Game::for_tests();
        let place = game.scene.island.place("cliffs").unwrap();
        game.send(Command::SetMass(flight::anatomy::HATCHLING));
        game.send(Command::Move(place + DVec3::Y * 400.0));
        game.pass(0.1);
        let out = game.scene.island.info.cave.out;
        // How far it gets in so many seconds, level and down.
        let mut goes = |seconds: usize, steer: &dyn Fn(&mut Game)| {
            let from = game.pass(0.0).of(ME).unwrap().pose.position;
            for _ in 0..seconds * 60 {
                steer(&mut game);
                game.pass(TICK);
            }
            let moved = (game.pass(0.0).of(ME).unwrap().pose.position - from).as_vec3();
            (moved.with_y(0.0).length(), -moved.y)
        };
        goes(4, &|game| game.steer(Steer { aim: out, ahead: 1.0, ..Default::default() }));
        let (far, down) = goes(10, &|game| game.steer(Steer { aim: out, ..Default::default() }));
        assert!((180.0..240.0).contains(&far) && (8.0..20.0).contains(&down), "it glides {far:.0} m, and sinks {down:.0} m");
        let (stops, _) = goes(4, &|game| game.wait(out));
        let (far, down) = goes(8, &|game| game.wait(out));
        assert!(stops < 40.0 && far < 4.0 && (6.0..18.0).contains(&down), "{stops:.0} m, then {far:.1} m, and {down:.0} m down");
    }

    #[test]
    fn no_picture_waits_for_a_newcomer() {
        let mut game = Game::for_tests();
        // The own dragon is there at once, also when it is a stranger to the game.
        let first = game.pass(0.1);
        assert_eq!((first.dragons.len(), first.of(ME).is_some()), (1, true));
        game.send(Command::SetLook(None));
        game.send(Command::SetMass(flight::anatomy::ADULT));
        game.send(Command::Duel(Some(flight::anatomy::ADULT)));
        let shown = game.pass(TICK);
        assert_eq!((shown.dragons.len(), game.new.dragons.len()), (1, 2), "nobody made the shape of the other one yet");
        // Each has its own shape from its first picture on, and stays.
        let begin = std::time::Instant::now();
        let mut seen = 0;
        while seen < 30 {
            let shown = game.pass(TICK);
            let drawn = game.dragons(TICK as f32, &shown);
            assert!(
                shown.of(ME).is_some() && drawn.iter().all(|dragon| dragon.dress.as_ref().is_some_and(|dress| !dress.points.is_empty()))
            );
            seen = if shown.dragons.len() == 2 { seen + 1 } else { 0 };
            assert!(begin.elapsed().as_secs() < 60, "it never comes");
        }
    }
}
