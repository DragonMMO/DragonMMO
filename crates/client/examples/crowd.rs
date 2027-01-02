//! As many dragons as a server will hold fly over a forest together, and all of them breathe fire into it.
//! This runs the game as it is, only without its window, and measures what each part of it costs.
//!
//!     cargo run --release -p client --example crowd -- [word]...
//!
//! A number is how many dragons there are, `low`, `medium` and `high` are how to draw them, and there can be several of
//! each. `threads=6` holds the simulation to so many threads, and `folder=target/crowd` takes pictures. `server` leaves out
//! everything that needs a graphics card. The picture is the one of the player at the back, and `behind` shows all dragons
//! instead. With `fireballs`, all of them throw those as fast as they can and don't breathe. With `brawl`, they don't fly.
//! All stand on a meadow, go for the nearest other one with teeth and claws, and then breathe fire at it. With `joining`,
//! they only fly, and most of them join the others on the way, first one by one and then many at once. `slower=7.6` draws fewer pixels as the game does on a card that takes so many times longer, and says how long it would take.
//! `together=7` runs it so many times at once instead, each at 60 frames per second, so each one really has only a seventh
//! of the card. `together=1` says whether this computer keeps up. With `processors=12`, each has only so many of those that
//! the system counts, which are two for each core of most processors. `hour=22` makes it night, and `size=2560x1440` draws a
//! larger picture than 1920x1080. Without words, 1, 64 and 128 dragons fly on High.
//! Each run takes half a minute. Let nothing else run meanwhile.
//!
//! `window` measures nothing, but shows them in a window to look at, 128 if there is no number.

#[allow(unused)]
#[path = "../src/eye.rs"]
mod eye;
#[allow(unused)]
#[path = "../src/game.rs"]
mod game;
#[allow(unused)]
#[path = "../src/keys.rs"]
mod keys;
#[allow(unused)]
#[path = "../src/link.rs"]
mod link;
#[path = "../../tools/src/picture.rs"]
mod picture;
#[allow(unused)]
#[path = "../src/sound/mod.rs"]
mod sound;
#[path = "crowd/together.rs"]
mod together;
#[allow(unused)]
#[path = "../src/tuning.rs"]
mod tuning;
#[path = "crowd/window.rs"]
mod window;

use std::error::Error;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bevy_tasks::{ComputeTaskPool, TaskPoolBuilder};
use defs::Definitions;
use dragon_core::{PlayerId, TICK};
use flight::Mind;
use glam::{DVec3, Vec3};
use protocol::{Command, Mode, Order, Snapshot, Steer};
use render::{Animal, Camera, Fire, Frame, Quality, Renderer, Settings};
use sim::breath::Jets;
use sim::{Land, Reflexes, Simulation};
use world::burns::Burns;
use world::island::Island;
use world::trunks::Trunks;

use eye::{Eye, Followed};
use game::Game;

/// East and south of where the last row begins. From here to the north lies the largest forest of the island:
/// 9,100 trees on 480 by 830 m.
const START: [f64; 2] = [-2240.0, 2740.0];
/// Dragons in a row, and metres to the next one and to the next row. An adult is 25 m wide.
const ROW: usize = 16;
const APART: [f64; 2] = [30.0, 26.0];
/// Metres per second.
const PACE: f64 = 33.0;
/// Metres above the trees: at first, and at the end of the dive in which they begin to breathe.
const ABOVE: [f64; 2] = [42.0, 5.0];

/// Ticks. First they turn to the north high up. Then they are put in their rows, and from `FIRE` on nobody
/// lets go of the button. A full breath lasts for 7 s, and then all of them have to wait for more.
const ROWS: usize = 240;
const DRAWN: usize = 300;
const FIRE: usize = 480;
const PHASES: [Range<usize>; 3] = [360..FIRE, FIRE + 30..900, 930..1200];
const TICKS: usize = 1200;

/// The way of the whole crowd is north.
const NORTH: DVec3 = DVec3::NEG_Z;

/// What all of them do.
#[derive(Clone, Copy, PartialEq)]
enum Scene {
    /// They breathe fire into a forest.
    Forest,
    /// They throw balls of fire into it instead.
    Fireballs,
    /// They fight each other on the ground.
    Brawl,
    /// They fly, and only a quarter of them is there from the beginning.
    Joining,
}

impl Scene {
    fn phases(self) -> [&'static str; PHASES.len()] {
        match self {
            Scene::Forest | Scene::Fireballs => ["all fly", "all breathe", "forest burns"],
            Scene::Brawl => ["all fight", "with fire", "after that"],
            Scene::Joining => ["one by one", "many at once", "all are there"],
        }
    }
}

/// Metres to the next one on the meadow.
const CLOSE: f64 = 17.0;

fn order(player: usize, command: Command) -> Order {
    Order { player: PlayerId(player as _), command }
}

/// The place of a player in the crowd: metres to the right and ahead of the middle of the last row. The first
/// player, who has the camera, is there.
fn slot(player: usize, count: usize) -> [f64; 2] {
    let wide = ROW.min(count);
    let (row, column) = ((player - 1) / wide, (player - 1) % wide);
    // From the middle to both sides.
    let side = column.div_ceil(2) as f64 * if column % 2 == 1 { 1.0 } else { -1.0 };
    let shift = if row % 2 == 1 { 0.5 } else { 0.0 };
    [(side + shift) * APART[0], row as f64 * APART[1]]
}

/// The tick in which a player joins. Of those who come later, a third comes one by one, and the others in two crowds.
fn joins(player: usize, count: usize, scene: Scene) -> usize {
    let (first, late) = (count.div_ceil(4), player.saturating_sub(count.div_ceil(4)));
    if scene != Scene::Joining || late == 0 {
        return 0;
    }
    let single = (count - first).div_ceil(3);
    if late <= single { PHASES[0].start + (late - 1) * PHASES[0].len() / single } else { PHASES[1].start + 60 + (late % 2) * 150 }
}

/// Metres that the last row has gone after so many ticks.
fn way(tick: usize) -> f64 {
    tick.saturating_sub(ROWS) as f64 * TICK * PACE
}

/// Metres above the trees that they want to be.
fn above(tick: usize) -> f64 {
    let dive = (tick.saturating_sub(FIRE - 150) as f64 / 210.0).min(1.0);
    ABOVE[0] + (ABOVE[1] - ABOVE[0]) * dive
}

/// The highest ground or tree around a place.
fn top(land: &Land, x: f64, z: f64) -> f64 {
    let p = DVec3::new(x, 0.0, z);
    let ground = f64::from(land.island.height(x, z));
    land.trunks.top(p, 12.0).map_or(ground, |tree| tree.max(ground))
}

/// The place of a player on the meadow. They stand in a spiral, so the first one is in the middle of it all.
fn stand(land: &Land, player: usize) -> DVec3 {
    let [x, _, z] = land.island.place("meadow").expect("a meadow on the island").to_array();
    let (turn, far) = ((player - 1) as f64 * 2.399_963, CLOSE * 0.56 * ((player - 1) as f64).sqrt());
    let (x, z) = (x + turn.cos() * far, z + turn.sin() * far);
    DVec3::new(x, f64::from(land.island.height(x, z)) + 3.0, z)
}

/// What all players send in a tick of a fight on the ground.
fn fights(land: &Land, now: Option<&Snapshot>, tick: usize, count: usize) -> Vec<Order> {
    let mut all = Vec::new();
    for player in 1..=count {
        let mut say = |command| all.push(order(player, command));
        let place = stand(land, player);
        if tick == 0 {
            say(Command::Join);
        }
        if tick == ROWS {
            say(Command::Move(place));
            say(Command::Bite(true));
        }
        if tick == FIRE || tick == PHASES[1].end {
            say(Command::Breathe(tick == FIRE));
        }
        let Some((now, me)) = now.and_then(|now| Some((now, now.of(PlayerId(player as _))?))) else { continue };
        if tick <= ROWS {
            continue;
        }
        let at = me.pose.position;
        // Who lost comes back at the nest, and has to get here again.
        if (at - place).length() > 120.0 {
            say(Command::Move(place));
        }
        say(Command::Swipe((tick + player * 7) % 90 < 45));
        let others = now.dragons.iter().filter(|other| other.id != me.id).map(|other| other.pose.position - at);
        let Some(way) = others.min_by(|a, b| a.length().total_cmp(&b.length())) else { continue };
        let aim = way.as_vec3().normalize_or(Vec3::NEG_Z);
        // Closer than this they would only push.
        let walk = if way.length() > 9.0 { aim.with_y(0.0).normalize_or_zero() } else { Vec3::ZERO };
        say(Command::Steer(Steer { aim, walk, ahead: 1.0, up: 0.0, burst: false }));
    }
    all
}

/// What all players send in a tick.
fn orders(land: &Land, now: Option<&Snapshot>, tick: usize, count: usize, scene: Scene) -> Vec<Order> {
    if scene == Scene::Brawl {
        return fights(land, now, tick, count);
    }
    let balls = scene == Scene::Fireballs;
    let mut all = Vec::new();
    for player in 1..=count {
        let joins = joins(player, count, scene);
        if tick < joins {
            continue;
        }
        let [right, ahead] = slot(player, count);
        let place = DVec3::new(START[0] + right, 0.0, START[1] - ahead - way(tick));
        let mut say = |command| all.push(order(player, command));
        if joins > 0 && tick == joins {
            say(Command::Join);
            say(Command::Move(place.with_y(top(land, place.x, place.z) + above(tick))));
        }
        if tick == 0 {
            say(Command::Join);
            say(Command::Move(place.with_y(600.0)));
        }
        if tick < ROWS {
            say(Command::Steer(Steer { aim: NORTH.as_vec3(), ..Default::default() }));
            continue;
        }
        if tick == ROWS {
            say(Command::Move(place.with_y(top(land, place.x, place.z) + above(tick))));
        }
        if tick == FIRE && scene == Scene::Forest {
            say(Command::Breathe(true));
        }
        let Some(me) = now.and_then(|now| now.of(PlayerId(player as _))) else { continue };
        let (at, speed) = (me.pose.position, me.velocity.as_dvec3());
        if tick >= FIRE && balls {
            // Each one lets go when its ball is full.
            let charges = me.fight.hurls.length() < 0.999;
            say(Command::Fireball(charges.then_some(at + NORTH * 90.0 - DVec3::Y * 14.0)));
        }
        let trees = [0.0, 25.0, 50.0].map(|far| top(land, at.x, at.z - far)).into_iter().fold(f64::MIN, f64::max);
        let (off, low) = (place - at, trees + above(tick) - at.y);
        // While they breathe they look down into the forest, until they are close above it.
        let down = if tick >= FIRE && low < 4.0 { -0.12 } else { 0.0 };
        let aim = NORTH
            + DVec3::X * ((off.x - speed.x) / 60.0).clamp(-0.4, 0.4)
            + DVec3::Y * ((low - 0.5 * speed.y) / 40.0 + down).clamp(-0.4, 0.4);
        let late = -off.z;
        say(Command::Steer(Steer {
            aim: aim.normalize().as_vec3(),
            walk: Vec3::ZERO,
            ahead: (0.94 + late / 24.0).clamp(0.2, 1.0) as f32,
            up: 0.0,
            burst: late > 10.0 || low > 12.0,
        }));
    }
    all
}

/// Numbers by name, for each phase.
#[derive(Default)]
struct Table(Vec<(String, [Vec<f64>; PHASES.len()])>);

impl Table {
    fn add(&mut self, tick: usize, name: &str, number: f64) {
        let Some(phase) = PHASES.iter().position(|ticks| ticks.contains(&tick)) else { return };
        let row = self.0.iter().position(|row| row.0 == name).unwrap_or_else(|| {
            self.0.push((name.into(), Default::default()));
            self.0.len() - 1
        });
        self.0[row].1[phase].push(number);
    }

    /// Adds the milliseconds since `start`, and gives the time now.
    fn took(&mut self, tick: usize, name: &str, start: Instant) -> Instant {
        let now = Instant::now();
        self.add(tick, name, (now - start).as_secs_f64() * 1000.0);
        now
    }

    fn print(&mut self, title: &str, scene: Scene) {
        print!("\n{title:26}");
        scene.phases().iter().for_each(|name| print!("{name:>32}"));
        println!();
        for (name, phases) in &mut self.0 {
            print!("  {name:24}");
            for numbers in phases {
                numbers.sort_by(f64::total_cmp);
                let at = |share: f64| numbers.get(((numbers.len().max(1) - 1) as f64 * share) as usize).copied().unwrap_or(0.0);
                print!("{:>12.2} {:>9.2} {:>9.2}", at(0.5), at(0.95), at(1.0));
            }
            println!();
        }
    }
}

/// What a server had to do.
struct Said {
    about: String,
    table: Table,
}

/// Runs only the simulation, as a server would, and gives all that the players sent.
fn serve(land: &Land, count: usize, scene: Scene) -> Result<(Vec<Vec<Order>>, Said), Box<dyn Error>> {
    let data = Path::new("assets/data");
    let mind = Reflexes(Arc::new(Mind::load(data.join("flight.mind"))?));
    let numbers = Definitions::read(data)?;
    let spray = numbers.fire_breath;
    let mut simulation = Simulation::new(land.clone(), mind, numbers);
    let (mut jets, mut burns) = (Jets::default(), Burns::default());
    let mut table = Table::default();
    let mut sent = Vec::new();
    let mut now: Option<Snapshot> = None;
    let (mut fly, mut breathe, mut close) = (usize::MAX, usize::MAX, usize::MAX);
    for tick in 0..TICKS {
        let all = orders(land, now.as_ref(), tick, count, scene);
        let start = Instant::now();
        simulation.step(&all);
        let next = table.took(tick, "tick, ms", start);
        let snapshot = simulation.snapshot();
        table.took(tick, "snapshot, ms", next);
        let bytes = postcard::to_stdvec(&snapshot)?.len() as f64;
        table.add(tick, "snapshot, kB", bytes / 1000.0);
        // Each client makes the drops of all dragons again.
        let start = Instant::now();
        jets.follow(&spray, land, &snapshot);
        table.took(tick, "drops in a client, ms", start);
        burns.follow(&snapshot.lit, snapshot.tick);
        table.add(tick, "drops of fire", snapshot.dragons.iter().map(|dragon| jets.of(dragon.id).len()).sum::<usize>() as f64);
        table.add(tick, "balls of fire in the air", snapshot.balls.len() as f64);
        table.add(tick, "trees that burned", burns.trees().0.len() as f64);
        if tick >= PHASES[0].start {
            fly = fly.min(snapshot.dragons.iter().filter(|dragon| dragon.pose.mode == Mode::Air).count());
            let near = |(dragon, player): &(&protocol::Dragon, usize)| {
                let [right, ahead] = slot(*player, count);
                let place = match scene {
                    Scene::Brawl => stand(land, *player),
                    _ => DVec3::new(START[0] + right, 0.0, START[1] - ahead - way(tick)),
                };
                let off = dragon.pose.position - place;
                off.x.hypot(off.z) < 50.0
            };
            close = close.min(snapshot.dragons.iter().zip(1..).filter(near).count());
        }
        if PHASES[1].contains(&tick) {
            breathe = breathe.min(snapshot.dragons.iter().filter(|dragon| dragon.breath.length() >= spray.opens_at).count());
        }
        now = Some(snapshot);
        sent.push(all);
    }
    let about = format!("{count} dragons: at least {fly} in the air, {breathe} breathing, and {close} within 50 m of their places");
    Ok((sent, Said { about, table }))
}

/// Where the picture is taken from.
#[derive(Clone, Copy, PartialEq)]
enum View {
    /// Behind the dragon of the first player, as in the game.
    Player,
    /// Behind and above all of them.
    All,
}

struct Show<'a> {
    assets: &'a Path,
    scene: Scene,
    count: usize,
    quality: Quality,
    view: View,
    folder: Option<&'a Path>,
    /// As if the card took so many times longer.
    slower: Option<f32>,
    /// The time of day, if not that of a new world.
    hour: Option<f32>,
    size: [u32; 2],
}

/// The game with the eye of the first player.
struct Stage {
    game: Game,
    eye: Eye,
    island: Arc<Island>,
}

/// What a picture shows, and when the work on it began.
struct Shown {
    now: Snapshot,
    camera: Camera,
    dragons: Vec<Animal>,
    sheep: Vec<Animal>,
    deer: Vec<Animal>,
    trout: Vec<Animal>,
    fires: Vec<Fire>,
    start: Instant,
}

impl Stage {
    fn new(show: &Show) -> Result<Self, Box<dyn Error>> {
        let mut game = Game::new(show.assets)?;
        show.hour.into_iter().for_each(|hour| game.send(Command::SetHour(hour)));
        let eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
        Ok(Self { island: game.scene.island.clone(), game, eye })
    }

    /// Everything that the game does in a tick and for its picture, except for drawing it.
    fn pass(&mut self, show: &Show, tick: usize, all: &[Order], table: &mut Table) -> Shown {
        let Self { game, eye, island } = self;
        all.iter().for_each(|order| game.link.send(order.clone()));
        let start = Instant::now();
        let now = game.pass(TICK);
        let mut next = table.took(tick, "tick and messages", start);
        let mut dragons = game.dragons(TICK as f32, &now);
        next = table.took(tick, "bones of dragons", next);
        let followed = Followed::new(game.me(&now));
        eye.follow(None, &followed, TICK as f32);
        let camera = match show.view {
            View::Player => eye.look(&followed, island, TICK),
            View::All => behind(island, tick, show.count),
        };
        dragons.extend(game.family(TICK as f32, camera.eye));
        next = table.took(tick, "camera", next);
        let fires = game.fires(&now, &dragons);
        game.throws(&now, &dragons);
        game.blaze(&now, &dragons);
        next = table.took(tick, "fires", next);
        let [sheep, deer] = game.sheep(TICK as f32, &now, &dragons, camera.eye);
        next = table.took(tick, "sheep", next);
        let trout = game.trout(TICK as f32, &now, camera.eye);
        table.took(tick, "trout", next);
        Shown { now, camera, dragons, sheep, deer, trout, fires, start }
    }

    fn draw(&self, renderer: &mut Renderer, shown: &Shown) {
        let game = &self.game;
        renderer.rings(&game.rings);
        renderer.dust(&game.dust);
        renderer.balls(&game.balls);
        renderer.blazes(&game.blazes);
        renderer.draw(&Frame {
            camera: shown.camera,
            hour: shown.now.hour,
            time: shown.now.time,
            weather: &game.weather,
            dragons: &shown.dragons,
            sheep: &shown.sheep,
            deer: &shown.deer,
            trout: &shown.trout,
            fires: &shown.fires,
            burns: Some(&game.burns),
            signs: &[],
            text: &[],
        });
    }
}

/// Plays it again as the game does it, with everything that it does for a picture.
fn play(show: &Show, sent: &[Vec<Order>]) -> Result<(), Box<dyn Error>> {
    let mut stage = Stage::new(show)?;
    // Without a window, the renderer never draws fewer pixels to save time, unless it has to hold a budget.
    let settings = Settings::from(show.quality);
    let mut renderer = Renderer::for_pictures(show.size, show.assets, &stage.game.scene, settings.clone())?;
    // Land comes as in the game, where no picture waits for it.
    renderer.wait_for_land(show.folder.is_some());
    if let Some(slower) = show.slower {
        renderer.change(Settings { budget: settings.budget / slower, ..settings });
    }
    let (mut table, mut passes, mut room) = (Table::default(), Table::default(), Table::default());
    let (mut late, mut frames) = (0, 0);
    for (tick, all) in sent.iter().enumerate() {
        let shown = stage.pass(show, tick, all, &mut table);
        if tick < DRAWN {
            continue;
        }
        let next = Instant::now();
        stage.draw(&mut renderer, &shown);
        table.took(tick, "draw", next);
        table.took(tick, "all of the processor", shown.start);
        table.add(tick, "beside it: sending", f64::from(renderer.sending()));
        renderer.wait();
        // The first frames after a jump are not like the others.
        let times = renderer.last_times();
        let whole: f64 = times.iter().map(|time| f64::from(time.1)).sum();
        passes.add(tick, "all of the card", whole);
        if let Some(slower) = show.slower {
            passes.add(tick, "on the slower one", whole * f64::from(slower));
            // A card that had nothing to do until now needs half a second to wake up.
            if tick >= PHASES[0].start {
                frames += 1;
                late += u32::from(whole * f64::from(slower) > 1000.0 / 60.0);
            }
            passes.add(tick, "pixels saved, %", 100.0 * (1.0 - f64::from(renderer.scale()).powi(2)));
        }
        times.iter().for_each(|(name, time)| passes.add(tick, name, f64::from(*time)));
        for (name, [wanted, drawn]) in renderer.room() {
            room.add(tick, &format!("{name}, wanted"), wanted as f64);
            room.add(tick, &format!("{name}, drawn"), drawn as f64);
        }
        if let Some(folder) = show.folder
            && [FIRE - 20, FIRE + 90, FIRE + 240, FIRE + 400, 1100].contains(&tick)
        {
            let ([width, height], pixels) = renderer.picture();
            let view = if show.view == View::All { "all" } else { "player" };
            let path = folder.join(format!("{}_{:?}_{view}_{tick}.png", show.count, show.quality).to_lowercase());
            picture::write(&path, width as usize, height as usize, 4, &pixels)?;
        }
    }
    let view = if show.view == View::All { "seen from behind all" } else { "seen by the player at the back" };
    let [width, height] = show.size;
    println!("\n{} dragons, {:?} at {width}x{height} on {}, {view}", show.count, show.quality, renderer.card());
    table.print("Processor, ms", show.scene);
    passes.print("Card, ms", show.scene);
    room.print("Room in the renderer", show.scene);
    if show.slower.is_some() {
        println!("\n{late} of {frames} frames came too late for 60 in a second, with those between the phases");
    }
    Ok(())
}

/// Sees the whole crowd and what it has set on fire.
fn behind(island: &Island, tick: usize, count: usize) -> Camera {
    let deep = slot(count, count)[1];
    let z = START[1] - way(tick) + 90.0 + 0.45 * deep;
    let ground = [0.0, 100.0, 200.0].map(|far| island.height(START[0], z - far)).into_iter().fold(f32::MIN, f32::max);
    Camera { eye: DVec3::new(START[0], f64::from(ground) + 110.0, z), yaw: 0.0, pitch: -0.24, roll: 0.0, view: Camera::VIEW }
}

fn main() -> Result<(), Box<dyn Error>> {
    let (mut counts, mut qualities, mut folder, mut draws, mut shows) = (Vec::new(), Vec::new(), None, true, false);
    let (mut view, mut scene, mut slower) = (View::Player, Scene::Forest, None);
    let (mut hour, mut size) = (None, [1920, 1080]);
    let (mut copies, mut copy, mut processors, mut passed_on) = (None, None, u32::MAX, Vec::new());
    for word in std::env::args().skip(1) {
        if !["low", "medium", "high"].contains(&word.as_str()) && !word.starts_with("together=") {
            passed_on.push(word.clone());
        }
        match word.as_str() {
            "low" => qualities.push(Quality::Low),
            "medium" => qualities.push(Quality::Medium),
            "high" => qualities.push(Quality::High),
            "server" => draws = false,
            "window" => shows = true,
            "behind" => view = View::All,
            "fireballs" => scene = Scene::Fireballs,
            "brawl" => scene = Scene::Brawl,
            "joining" => scene = Scene::Joining,
            _ => match word.split_once('=') {
                Some(("folder", path)) => folder = Some(PathBuf::from(path)),
                Some(("slower", times)) => slower = Some(times.parse()?),
                Some(("hour", at)) => hour = Some(at.parse()?),
                Some(("size", wanted)) => {
                    let (width, height) = wanted.split_once('x').ok_or("a size is two numbers, such as 2560x1440")?;
                    size = [width.parse()?, height.parse()?];
                }
                Some(("together", times)) => copies = Some(times.parse()?),
                Some(("processors", most)) => processors = most.parse()?,
                // Only `together` starts these.
                Some(("one", which)) => copy = Some(which.to_owned()),
                Some(("threads", threads)) => {
                    let threads = threads.parse()?;
                    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(threads).build());
                    rayon::ThreadPoolBuilder::new().num_threads(threads).build_global()?;
                }
                _ => counts.push(word.parse::<usize>()?.max(1)),
            },
        }
    }
    let island = Arc::new(Island::load(Path::new("assets/island"))?);
    let trunks = Arc::new(Trunks::new(&island, &world::nature::Nature::read(Path::new("assets/data"))?));
    let land = Land { island, trunks };
    if shows {
        let (assets, count, quality) = (Path::new("assets"), counts.last().copied().unwrap_or(128), qualities.last().copied());
        return window::open(window::Wish { assets, land: &land, count, quality: quality.unwrap_or(Quality::High), view });
    }
    if counts.is_empty() {
        counts = vec![1, 64, 128];
    }
    if qualities.is_empty() {
        qualities.push(Quality::High);
    }
    if let Some(copies) = copies {
        return qualities.iter().try_for_each(|&quality| together::start(copies, &passed_on, quality, scene, size));
    }
    if let Some(which) = copy {
        let (count, quality) = (counts[0], qualities[0]);
        let sent = serve(&land, count, scene)?.0;
        return together::one(
            &which,
            processors,
            &Show { assets: Path::new("assets"), scene, count, quality, view, folder: None, slower: None, hour, size },
            &sent,
        );
    }
    println!("Each phase has the usual number, the one of the slowest twentieth, and the largest.");
    for count in counts {
        let (sent, mut said) = serve(&land, count, scene)?;
        println!("\n{}", said.about);
        said.table.print("Server", scene);
        for &quality in qualities.iter().filter(|_| draws) {
            play(&Show { assets: Path::new("assets"), scene, count, quality, view, folder: folder.as_deref(), slower, hour, size }, &sent)?;
        }
    }
    Ok(())
}
