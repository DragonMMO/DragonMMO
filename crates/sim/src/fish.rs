//! Fish live in the lake and in rivers. In still water they swim about in loose groups, and in a current they
//! stay at a place and let it bring their food. They take things from the surface, jump now and then, dart away
//! from dragons, and lie still near the ground until they dare to go on.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy_ecs::prelude::*;
use defs::{Every, Fish, Region, Swimming};
use dragon_core::glam::{DVec2, DVec3, Vec2, Vec3Swizzles};
use dragon_core::{EntityId, TICK, lerp, smoothstep};
use protocol::animal::turn;
use protocol::fish::{Doing, FIN, NOSE};
use world::island::Island;
use world::noise::{hash, unit};

use crate::components::{NextId, Pastures, Swimmer, WorldSeed};
use crate::herd::{ahead, heading};
use crate::{Id, Land};

const SEED: u32 = 0x7207;
const DT: f32 = TICK as f32;
/// Ticks between two looks around.
pub(crate) const LOOKS: u64 = 4;
/// How fast a river is on the whole, as a share of its fastest thread.
const RIVERS: f32 = 0.7; // fixed: as in real rivers
/// Metres between two points at which the water is measured.
const CELL: f64 = 0.5; // fixed: finer than any river bends
/// Metres per second of a current that is none.
const STILL: f32 = 0.06; // fixed: slower than any river
/// Metres in which the fright of one is that of others.
const SEEN: f64 = 6.0; // fixed: as far as one sees in clear water
/// Metres that a fish is long for which the ontology gives speeds.
const USUAL: f32 = 0.5; // fixed: what the ontology says about them
/// How steep they jump, in radians, and how deep the water has to be for that, in metres.
const JUMP: (f32, f32) = (0.95, 1.5); // fixed: as real fish jump
const GRAVITY: f32 = 9.81; // fixed: that of the earth

/// The water at a point.
#[derive(Clone, Copy, Debug)]
struct Cell {
    level: f32,
    ground: f32,
    /// Metres per second to the east and to the south.
    flow: Vec2,
}

impl Cell {
    fn deep(&self) -> f32 {
        self.level - self.ground
    }
}

/// The water where fish live. To look at a river takes long, and it never changes.
#[derive(Default, Resource)]
pub(crate) struct Waters {
    wet: HashMap<[i32; 2], Option<Cell>>,
    /// The same without the points beside a bank, where there is no room for a nose.
    open: HashMap<[i32; 2], Option<Cell>>,
}

impl Waters {
    /// All that is around a place. Else the first ones to swim there would hold up everyone.
    fn around(island: &Island, middle: DVec2, far: f64) -> Self {
        let mut waters = Self::default();
        let [low, high] = [-far, far].map(|off| ((middle + off) / CELL).round().as_ivec2());
        for x in low.x..=high.x {
            for z in low.y..=high.y {
                waters.open(island, [x, z]);
            }
        }
        waters
    }

    fn wet(&mut self, island: &Island, key: [i32; 2]) -> Option<Cell> {
        *self.wet.entry(key).or_insert_with(|| {
            let [x, z] = key.map(|k| f64::from(k) * CELL);
            let fresh = island.fresh_flow(x, z)?;
            // A river is slower than its fastest thread.
            Some(Cell { level: fresh.level, flow: fresh.flow * RIVERS, ground: island.height(x, z) })
        })
    }

    fn open(&mut self, island: &Island, key: [i32; 2]) -> Option<Cell> {
        if let Some(cell) = self.open.get(&key) {
            return *cell;
        }
        let [x, z] = key;
        let near = |i: i32| [x + i % 3 - 1, z + i / 3 - 1];
        let cell = self.wet(island, key).filter(|_| (0..9).all(|i| self.wet(island, near(i)).is_some()));
        self.open.insert(key, cell);
        cell
    }

    /// Between the points around a place. There is none if the nearest one is dry.
    fn at(&mut self, island: &Island, p: DVec2) -> Option<Cell> {
        let grid = p / CELL;
        let low = grid.floor();
        let part = (grid - low).as_vec2();
        let near = self.open(island, [grid.x.round() as i32, grid.y.round() as i32])?;
        let mut sum = Cell { level: 0.0, ground: island.height(p.x, p.y), flow: Vec2::ZERO };
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let share = (if i == 0 { 1.0 - part.x } else { part.x }) * if j == 0 { 1.0 - part.y } else { part.y };
            let cell = self.open(island, [low.x as i32 + i, low.y as i32 + j]).unwrap_or(near);
            sum.level += cell.level * share;
            sum.flow += cell.flow * share;
        }
        Some(sum)
    }
}

/// The water as one fish sees it.
pub(crate) struct Pool<'a> {
    pub waters: &'a mut Waters,
    pub island: &'a Island,
    /// Metres of water that it needs.
    pub needs: f32,
}

impl Pool<'_> {
    fn at(&mut self, p: DVec2) -> Option<Cell> {
        self.waters.at(self.island, p).filter(|cell| cell.deep() > self.needs)
    }

    /// Whether a straight line is free.
    // fixed: shorter than any bend
    fn straight(&mut self, from: DVec2, to: DVec2) -> bool {
        let steps = (from.distance(to) / 0.6).ceil().max(1.0) as u32;
        (1..=steps).all(|i| self.at(from.lerp(to, f64::from(i) / f64::from(steps))).is_some())
    }

    /// The heading nearest to `wish` that is free for so many metres, or free for the longest way.
    // fixed: the directions that it tries
    fn free(&mut self, from: DVec2, wish: f32, far: f64) -> f32 {
        let mut best = (f32::MIN, wish);
        for turned in [0.0, 0.3, -0.3, 0.6, -0.6, 1.0, -1.0, 1.5, -1.5, 2.1, -2.1, 2.7, -2.7, PI] {
            let way = ahead(wish + turned);
            let mut long = 0.35;
            while long < far && self.at(from + way * long).is_some() {
                long += 0.6;
            }
            let clear = (long.min(far) / far) as f32;
            let score = turned.cos() + 2.5 * clear;
            if score > best.0 {
                best = (score, wish + turned);
            }
            if turned == 0.0 && clear == 1.0 {
                break;
            }
        }
        best.1
    }
}

/// What a fish knows about another one of its shoal.
pub(crate) struct Mate {
    pub id: EntityId,
    pub shoal: u32,
    pub at: DVec2,
    pub yaw: f32,
    pub doing: Doing,
    pub goal: DVec2,
    pub danger: Option<DVec2>,
}

/// The nearest dragon.
pub(crate) struct Threat {
    pub at: DVec2,
    /// Metres that an adult would be away that is as frightening.
    pub near: f32,
    /// Whether it hardly moves.
    pub calm: bool,
}

/// How lively they are at some hour, from 0 to 1: most in the morning and in the evening.
// fixed: hours that it lasts
pub(crate) fn lively(life: &Swimming, hour: f32) -> f32 {
    let near = |best: f32| smoothstep(3.2, 1.2, (hour - best).abs());
    near(life.lively_morning).max(near(life.lively_evening))
}

/// Where a shoal lives: the middle of its water, and how far it may be from there.
pub(crate) type Home = (DVec2, f64);

/// Those of all shoals, by their numbers. A save may know a shoal that is no longer in any region.
pub(crate) fn homes(pastures: &Pastures, regions: &[Region]) -> Vec<Option<Home>> {
    pastures.swum.iter().map(|own| Some((own.at, own.shoal(regions)?.shoal_roam))).collect()
}

/// Puts all shoals into their water.
// fixed: how they begin, each a little different
pub(crate) fn settle(world: &mut World) {
    let places = crate::pasture::of(world).shoals();
    let (land, regions) = (world.resource::<Land>().clone(), world.resource::<Every<Region>>().0.clone());
    let (fish, lives) = (world.resource::<Every<Fish>>().0.clone(), world.resource::<Every<Swimming>>().0.clone());
    let seed = world.resource::<WorldSeed>().begins_with as u32;
    let shoals: Vec<_> = places.iter().filter_map(|own| Some((own.at, own.shoal(&regions)?))).collect();
    let mut waters = Waters::default();
    std::thread::scope(|s| {
        let near = |(middle, shoal): &(DVec2, &defs::Shoal)| Waters::around(&land.island, *middle, shoal.shoal_roam + 3.0);
        let parts: Vec<_> = shoals.iter().map(|shoal| s.spawn(move || near(shoal))).collect();
        for part in parts {
            let part = part.join().expect("only looks at the water");
            waters.wet.extend(part.wet);
            waters.open.extend(part.open);
        }
    });
    for (number, (middle, shoal)) in (0..).zip(shoals) {
        let room = lives[fish[shoal.fish as usize].swims as usize].fish_room;
        let mut taken: Vec<DVec2> = Vec::new();
        for i in 0..shoal.fish_count {
            let mut luck = 0;
            let mut random = || {
                luck += 1;
                unit(hash((number * 1000 + i) as i32, luck, (SEED + 1) ^ seed))
            };
            let length = lerp(shoal.shortest, shoal.longest, random());
            let mut pool = Pool { waters: &mut waters, island: &land.island, needs: needs(length) };
            let place = (0..200).find_map(|_| {
                let (far, side) = (f64::from(random().sqrt()) * shoal.shoal_roam, random() * TAU);
                let at = middle + ahead(side) * far;
                let free = taken.iter().all(|other| other.distance(at) > room);
                pool.at(at).filter(|_| free).map(|cell| (at, cell))
            });
            // There may be no room for more.
            let Some((at, cell)) = place else { continue };
            taken.push(at);
            let yaw = if cell.flow.length() > STILL { heading(-cell.flow) } else { random() * TAU };
            let mut swimmer = Swimmer {
                fish: shoal.fish,
                shoal: number,
                length,
                position: at.extend(0.0).xzy(),
                yaw,
                spin: 0.0,
                pitch: 0.0,
                pace: 0.0,
                climb: 0.0,
                doing: Doing::Hold,
                left: random() * 6.0,
                goal: at,
                way: yaw,
                wish: 0.0,
                height: 0.0,
                likes: lerp(0.35, 1.3, random()),
                level: cell.level,
                jump: 0.0,
                air: false,
                danger: at,
                saw: false,
                used: 0.0,
                tired: 0.0,
                luck: 0,
            };
            swimmer.height = swimmer.swims_at(&cell);
            swimmer.position.y = swimmer.height;
            let id = Id(world.resource_mut::<NextId>().take());
            world.spawn((id, swimmer));
        }
    }
    *world.resource_mut::<Waters>() = waters;
    world.resource_mut::<Pastures>().swum = places;
}

/// Metres of water that one of this length needs.
// fixed: follows from its shape
pub(crate) fn needs(length: f32) -> f32 {
    0.10 + 0.55 * length
}

impl Swimmer {
    pub(crate) fn shown(&self, id: EntityId) -> protocol::Fish {
        let Self { fish, length, position, yaw, pitch, pace, doing, level, .. } = *self;
        protocol::Fish { id, fish, length, position, yaw, pitch, pace, doing, deep: (f64::from(level) - position.y) as f32 }
    }

    fn random(&mut self, id: EntityId) -> f32 {
        self.luck = self.luck.wrapping_add(1);
        unit(hash(id.0 as i32, self.luck as i32, SEED))
    }

    /// The middle of its water, and how far it may be from there.
    fn home(&self, homes: &[Option<Home>]) -> Home {
        // fixed: only for a save with more shoals than there are now
        homes.get(self.shoal as usize).copied().flatten().unwrap_or((self.position.xz(), 15.0))
    }

    /// The lowest and the highest that its middle may be, so that no fin is in the ground or in the air.
    // fixed: so that no fin touches anything
    fn room(&self, cell: &Cell) -> [f64; 2] {
        let fin = f64::from(FIN * self.length);
        let low = f64::from(cell.ground) + fin + 0.03;
        [low, (f64::from(cell.level) - fin - 0.04).max(low)]
    }

    /// The height at which it wants to be.
    // fixed: where in the water, for each thing that it does
    fn swims_at(&self, cell: &Cell) -> f64 {
        let [low, high] = self.room(cell);
        match self.doing {
            // The current is slow near the ground.
            Doing::Hold if cell.flow.length() > STILL => lerp(low as f32, high as f32, 0.25).into(),
            Doing::Hide => low,
            Doing::Flee => (f64::from(cell.level) - f64::from(self.likes) - 0.8).clamp(low, high),
            Doing::Rise => f64::from(cell.level + 0.01) - f64::from(self.pitch.sin() * NOSE * self.length),
            _ => (f64::from(cell.level) - f64::from(self.likes)).clamp(low, high),
        }
    }

    /// Looks around, and decides where to go.
    // fixed: how much one fish differs from another
    #[allow(clippy::too_many_arguments)]
    pub fn look(
        &mut self,
        id: EntityId,
        pool: &mut Pool,
        (life, homes): (&Swimming, &[Option<Home>]),
        mates: &[&Mate],
        threat: Option<&Threat>,
        lively: f32,
        tick: u64,
    ) {
        let step = DT * LOOKS as f32;
        self.left -= step;
        self.mind(id, life, mates, threat, step);
        let here = self.position.xz();
        let Some(cell) = pool.at(here).or_else(|| pool.waters.at(pool.island, here)) else { return };
        let flows = cell.flow.length() > STILL;
        if self.left <= 0.0 {
            self.choose(id, pool, (life, homes), mates, flows);
        }
        let quiet = threat.is_none_or(|threat| threat.near > life.fish_still) && self.used < 0.5;
        if quiet && matches!(self.doing, Doing::Cruise | Doing::Hold) {
            // Once in so many seconds on average, but never two of them in a row like a clock.
            let every = |seconds: f32| step / (seconds * lerp(life.quiet_longer, 1.0, lively)).max(step);
            let [rises, leaps] = [self.random(id), self.random(id)];
            if leaps < every(life.leaps_every) && self.may_jump(pool, here) {
                self.doing = Doing::Leap;
                self.jump = lerp(0.30, 0.85, self.random(id));
                self.left = 3.0;
                return;
            } else if rises < every(life.rises_every) {
                self.doing = Doing::Rise;
                self.left = 3.5;
            }
        }

        // Its own way through the water is what is left if one takes away where that goes by itself.
        let drift = self.drift(&cell);
        let own = self.length / USUAL;
        let time = tick as f32 * DT + id.0 as f32 * 5.3;
        let (wish, far) = match self.doing {
            Doing::Hold | Doing::Hide => {
                // It never stays at a point, but wavers around it.
                let sway = Vec2::new((time * 0.41).sin(), (time * 0.33 + 1.0).sin()) * if self.doing == Doing::Hide { 0.03 } else { 0.16 };
                let to = (self.goal - here).as_vec2() + sway;
                ((to * 0.8).clamp_length_max(life.cruise_speed * own) - drift, 0.8)
            }
            Doing::Rise => (ahead(self.yaw).as_vec2() * 0.55 * own - drift * 0.6, 1.2),
            Doing::Cruise => {
                // A few strokes, and then it glides.
                let strokes = 1.0 + 0.4 * (time * 2.6 + 1.5 * (time * 0.37).sin()).sin();
                (self.along(mates, life) * life.cruise_speed * own * strokes - drift, 2.4)
            }
            Doing::Flee => {
                let dart = life.dart_speed * own * lerp(1.0, 0.30, smoothstep(0.35, 1.0, self.tired));
                (self.flight(mates, self.home(homes)) * dart, 4.0)
            }
            Doing::Leap => return,
        };
        self.wish = wish.length();
        if self.wish < 0.05 {
            // Too slow to steer. It turns into the current, if there is one, and lies there.
            (self.wish, self.way) = (0.0, if flows { heading(-cell.flow) } else { self.yaw });
        } else {
            self.way = pool.free(here, heading(wish), far);
            if self.doing == Doing::Cruise && turn(heading(wish), self.way).abs() > 2.0 {
                // There is no way to there.
                self.left = 0.0;
            }
        }
    }

    /// Where the water carries it. Near the ground it is slow.
    // fixed: the current is slow near the ground
    fn drift(&self, cell: &Cell) -> Vec2 {
        let up = (self.position.y - f64::from(cell.ground)) as f32 / cell.deep().max(0.1);
        cell.flow * lerp(0.35, 0.9, up.clamp(0.0, 1.0))
    }

    // fixed: metres of free water that a jump needs
    fn may_jump(&mut self, pool: &mut Pool, here: DVec2) -> bool {
        let below = (f64::from(self.level) - self.position.y) as f32;
        let deep = pool.needs;
        pool.needs = JUMP.1;
        let free = below > 0.6 && pool.at(here).is_some() && pool.straight(here, here + ahead(self.yaw) * 5.0);
        pool.needs = deep;
        free
    }

    /// Whether a dragon, or the fright of another one, changes what it does.
    // fixed: how quickly fear comes and goes
    fn mind(&mut self, id: EntityId, life: &Swimming, mates: &[&Mate], threat: Option<&Threat>, step: f32) {
        let flees = self.doing == Doing::Flee;
        // It gets used to a dragon that stays where it is.
        let quiet = threat.is_none_or(|threat| threat.calm);
        let near = threat.map_or(f32::MAX, |threat| threat.near);
        let sees = near < life.fish_flee * 1.6;
        let change = match (sees, quiet) {
            (true, true) => step / life.fish_used_seconds,
            (true, false) => -step / 1.5,
            (false, _) => -step / (3.0 * life.fish_used_seconds),
        };
        self.used = (self.used + change).clamp(0.0, 1.0);
        let far =
            lerp(life.fish_flee, life.fish_still, smoothstep(0.3, 1.0, self.used)) * if self.doing == Doing::Hide { 0.75 } else { 1.0 };
        self.tired = (self.tired + if flees { step / life.darts_seconds } else { -step / (5.0 * life.darts_seconds) }).clamp(0.0, 1.0);
        if let Some(threat) = threat.filter(|_| near < far) {
            if !flees {
                self.left = 0.7 + 0.8 * self.random(id);
            }
            (self.doing, self.saw, self.danger) = (Doing::Flee, true, threat.at);
            self.left = self.left.max(0.4);
            return;
        }
        // Only those that still see it warn the others, or they would frighten each other forever.
        self.saw = false;
        let here = self.position.xz();
        let warned = mates.iter().filter(|mate| mate.at.distance(here) < SEEN).find_map(|mate| mate.danger);
        // It runs through the shoal like a wave.
        if let Some(danger) = warned.filter(|_| !flees && self.doing != Doing::Hide)
            && self.random(id) < life.fish_warned
        {
            (self.doing, self.danger) = (Doing::Flee, danger);
            self.left = 0.6 + 0.6 * self.random(id);
        }
    }

    /// What it does next, when it has done the last thing for long enough.
    // fixed: how long and how far, each a little different
    fn choose(&mut self, id: EntityId, pool: &mut Pool, (life, homes): (&Swimming, &[Option<Home>]), mates: &[&Mate], flows: bool) {
        let (home, roam) = self.home(homes);
        let here = self.position.xz();
        let before = std::mem::replace(&mut self.doing, Doing::Hold);
        match before {
            Doing::Flee => {
                (self.doing, self.goal) = (Doing::Hide, here);
                self.left = life.hides_seconds * (0.5 + 1.0 * self.random(id));
                return;
            }
            Doing::Rise if flows => {
                // Back to where it waited.
                self.left = 4.0 + 8.0 * self.random(id);
                return;
            }
            Doing::Cruise if flows && here.distance(home) < roam => {
                // This is a good place to wait for what the current brings.
                if here.distance(self.goal) > 1.2 {
                    self.goal = here;
                }
                self.left = 7.0 + 18.0 * self.random(id);
                return;
            }
            _ => {}
        }
        self.likes = lerp(0.30, 1.4, self.random(id).powf(1.4));
        let lost = here.distance(home) > roam;
        if !flows && !lost && before == Doing::Cruise && self.random(id) < 0.4 {
            self.goal = here + ahead(self.yaw) * 0.5;
            self.left = 3.0 + 7.0 * self.random(id);
            return;
        }
        // To where another one swims, or somewhere new. In a current it looks for a place near by.
        let mate = mates.iter().filter(|mate| mate.doing == Doing::Cruise && mate.at.distance(here) < 9.0);
        let mate = mate.min_by(|a, b| a.at.distance(here).total_cmp(&b.at.distance(here))).map(|mate| mate.goal);
        for _ in 0..12 {
            let (far, side, follows) = (f64::from(self.random(id)), self.random(id) * TAU, self.random(id) < 0.6);
            let goal = match mate {
                Some(goal) if follows && !flows && !lost => goal + ahead(side) * (1.5 * far),
                _ if flows && !lost => here + ahead(side) * (1.0 + 7.0 * far),
                _ => home + ahead(side) * (roam * far.sqrt()),
            };
            let taken = mates.iter().any(|mate| mate.at.distance(goal).min(mate.goal.distance(goal)) < life.fish_room);
            let inside = goal.distance(home) < roam && pool.at(goal).is_some();
            // On a long way back there may be a bend, and it finds its way around that.
            if (taken && !lost) || !inside || !(lost || pool.straight(here, goal)) {
                continue;
            }
            (self.doing, self.goal) = (Doing::Cruise, goal);
            self.left = 1.0 + 1.5 * goal.distance(here) as f32 / (life.cruise_speed * self.length / USUAL).max(0.05);
            return;
        }
        (self.goal, self.left) = (here, 2.0 + 3.0 * self.random(id));
    }

    /// Where one goes that swims about: to its goal, with the others, and not into them.
    // fixed: how closely they swim together
    fn along(&mut self, mates: &[&Mate], life: &Swimming) -> Vec2 {
        let here = self.position.xz();
        let to = (self.goal - here).as_vec2();
        if to.length() < 0.6 {
            self.left = 0.0;
        }
        let mut wish = to.normalize_or(ahead(self.yaw).as_vec2());
        for mate in mates {
            let off = (here - mate.at).as_vec2();
            let apart = off.length().max(0.05);
            if apart < 5.0 && mate.doing == Doing::Cruise {
                // The nearer another one is, the more its way counts.
                wish += ahead(mate.yaw).as_vec2() * 0.25 * (1.0 - apart / 5.0) - off / apart * 0.06;
            }
            let room = life.fish_room as f32;
            if apart < room {
                wish += off / apart * 1.2 * (1.0 - apart / room);
            }
        }
        // It arrives slowly.
        wish.normalize_or_zero() * (0.55 + 0.45 * smoothstep(0.3, 2.5, to.length()))
    }

    /// Where it flees to: away from the danger, but not far from home.
    // fixed: how they keep out of each other's way
    fn flight(&self, mates: &[&Mate], (home, roam): (DVec2, f64)) -> Vec2 {
        let here = self.position.xz();
        let away = (here - self.danger).as_vec2();
        let mut wish = if away.length() > 2.0 { away.normalize() } else { ahead(self.yaw).as_vec2() };
        for mate in mates {
            let off = (here - mate.at).as_vec2();
            let apart = off.length().max(0.05);
            if apart < 1.2 {
                wish += off / apart * 0.5 * (1.0 - apart / 1.2);
            }
        }
        let out = ((here - home) / roam).as_vec2();
        wish -= out * smoothstep(0.9, 1.7, out.length());
        wish.normalize_or(Vec2::X)
    }

    /// One tick on its way.
    // fixed: how a fish turns, speeds up and rises
    pub fn go(&mut self, pool: &mut Pool) {
        let here = self.position.xz();
        let Some(cell) = pool.waters.at(pool.island, here) else { return };
        self.level = cell.level;
        let flees = self.doing == Doing::Flee;

        // A start is one hard bend of its body. Else it turns in soft bows, and glides when it stops beating.
        let left = turn(self.yaw, self.way);
        let (most, quick) = if flees { (13.0, 30.0) } else { (1.0 + 1.6 * smoothstep(0.1, 0.8, self.pace.max(self.wish)), 5.0) };
        self.spin += ((left * if flees { 12.0 } else { 2.6 }).clamp(-most, most) - self.spin) * (quick * DT).min(1.0);
        self.yaw = (self.yaw + self.spin * DT).rem_euclid(TAU);
        let wish = self.wish * left.cos().max(if flees { 0.35 } else { 0.1 });
        let gains = if flees { 22.0 } else { 0.9 + 1.2 * self.wish } * DT;
        let loses = (0.25 + 1.5 * self.pace * self.pace / (self.length / USUAL)).min(6.0) * DT;
        self.pace += (wish - self.pace).clamp(-loses, gains);

        // Up and down.
        self.height = self.swims_at(&cell);
        let rises = self.doing == Doing::Rise;
        // Nothing gets its body into the ground, and only a rise brings its back to the surface.
        let limits = |cell: &Cell, own: &Self| {
            let low = f64::from(cell.ground + 0.15 * own.length);
            [low, (f64::from(cell.level) - if rises { f64::from(0.09 * own.length) } else { 0.05 }).max(low)]
        };
        let fastest = if rises { 0.45 } else { 0.10 + 0.45 * self.pace };
        let climb = ((self.height - self.position.y) as f32 * if rises { 3.0 } else { 1.6 }).clamp(-fastest, fastest);
        self.climb += (climb - self.climb) * (5.0 * DT).min(1.0);
        let mut pitch = (self.climb * 0.9).atan2(self.pace.max(0.35)).clamp(-0.6, 0.7);
        if rises && self.left > 0.25 {
            pitch = pitch.max(0.42);
        }
        self.pitch += (pitch - self.pitch) * (6.0 * DT).min(1.0);
        let y = self.position.y + f64::from(self.climb * DT);
        if rises && self.position.y + f64::from(self.pitch.sin() * NOSE * self.length) > f64::from(cell.level) - 0.02 {
            // It has what it wanted, and turns down in a moment.
            self.left = self.left.min(0.25);
        }

        let own = ahead(self.yaw) * f64::from(self.pace * self.pitch.cos());
        let drift = self.drift(&cell).as_dvec2();
        let ways = [own + drift, own, drift, DVec2::ZERO];
        for (i, way) in ways.into_iter().enumerate() {
            let there = here + way * TICK;
            let ahead = there + way.normalize_or_zero() * f64::from(0.4 * self.length);
            let Some(next) = pool.at(ahead).and_then(|_| pool.at(there)).or_else(|| (i == 3).then_some(cell)) else { continue };
            if i > 0 {
                // A bank is in the way.
                self.pace *= 0.93;
                self.way = pool.free(here, self.way, 1.5);
            }
            let [low, high] = limits(&next, self);
            self.position = DVec3::new(there.x, y.clamp(low, high), there.y);
            self.level = next.level;
            return;
        }
    }

    /// One tick of a jump: up with all its strength, through the air, and back into the water.
    // fixed: how a fish leaves the water and falls back
    pub fn leap(&mut self, pool: &mut Pool) {
        let here = self.position.xz();
        let along = if self.air {
            self.climb -= GRAVITY * DT;
            self.pitch = self.climb.atan2(self.pace.max(0.4));
            self.pace
        } else {
            let fast = (2.0 * GRAVITY * self.jump).sqrt() / JUMP.0.sin();
            self.pitch += (JUMP.0 - self.pitch) * (7.0 * DT).min(1.0);
            self.pace += (fast - self.pace).clamp(0.0, 11.0 * DT);
            self.climb = self.pace * self.pitch.sin();
            self.pace * self.pitch.cos()
        };
        self.spin *= 1.0 - (6.0 * DT).min(1.0);
        self.yaw = (self.yaw + self.spin * DT).rem_euclid(TAU);
        let there = here + ahead(self.yaw) * f64::from(along * DT);
        // Whatever stops it in the air lets it fall straight down.
        let next = pool.at(there).map(|cell| (there, cell)).or_else(|| pool.waters.at(pool.island, here).map(|cell| (here, cell)));
        let Some((there, cell)) = next else { return };
        let y = self.position.y + f64::from(self.climb * DT);
        (self.position, self.level) = (DVec3::new(there.x, y, there.y), cell.level);
        let above = (y - f64::from(cell.level)) as f32;
        self.left -= DT;
        if !self.air && above > 0.0 {
            (self.air, self.pace) = (true, along);
        } else if (self.air && above < -0.25 * self.length) || (!self.air && self.left <= 0.0) {
            // The water takes most of its speed.
            self.air = false;
            (self.climb, self.pace) = (self.climb * 0.45, self.pace * 0.7);
            (self.doing, self.goal) = (Doing::Cruise, there + ahead(self.yaw) * 2.5);
            (self.left, self.way, self.wish) = (3.0, self.yaw, self.pace * 0.5);
        }
    }
}
