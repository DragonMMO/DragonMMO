//! Trees and rocks on the card. It has a fixed room for them, which is filled from the tiles around the camera and
//! emptied behind it, so a larger world needs no more memory.
//!
//! Tiles of one scale list what one sees from far away, and those of a finer scale list the small rest. Both thin out
//! before they end.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use glam::{DVec3, Vec3};
use rayon::prelude::*;
use world::island::{HALF, Island};
use world::tile::{At, LARGE, Object, SMALL, Tile};

use crate::gpu::Gpu;

/// Trees and rocks that there is room for. All of the first island are half a million.
pub const ROOM: u32 = 768_000;
/// So many of them are there at most. The rest keeps the room from falling to pieces that are too small for a tile.
const FULL: u32 = ROOM / 10 * 9;
/// Metres in which there are large things and small ones. The small ones are at most 3 pixels large at the end.
const REACH: [(u8, f64); 2] = [(LARGE, 8000.0), (SMALL, 3000.0)];
/// Tiles load so many metres before anything in them shows, and stay for twice as many.
const AHEAD: f64 = 400.0;
/// Metres that the reach can grow in a frame, so that nothing pops in.
const GROWS: f64 = 8.0;
/// Metres that are farther than all there is.
const ENDLESS: f64 = 1e5;
/// Things in a crowd at most, and metres from side to side of the squares that they never cross.
const CROWD: usize = 64;
const SQUARE: u32 = 64;
/// Crowds that are looked at together first. Most of them are out of sight.
const GROUP: usize = 24;
/// Crowds that a picture can show. The card can't begin more at once.
pub const CROWDS: usize = 65_535;
/// The bit for small things in what the card gets about a crowd, see `cull.wgsl`.
const IS_SMALL: u32 = 1 << 16;

/// Some trees and rocks that stand near each other.
pub struct Crowd {
    start: u32,
    count: u32,
    /// A ball around all, and the radius of the largest one.
    pub middle: Vec3,
    pub radius: f32,
    pub largest: f32,
}

/// What a tile has, ready for the card.
struct Ready {
    objects: Vec<Object>,
    numbers: Vec<u32>,
    /// They count from the start of the list.
    crowds: Vec<Crowd>,
    groups: Vec<Crowd>,
}

struct List {
    /// Its part of the room.
    room: Range<u32>,
    numbers: Vec<u32>,
    crowds: Vec<Crowd>,
    /// Crowds of crowds, which count those.
    groups: Vec<Crowd>,
}

pub struct Crowds {
    /// Behind the room there are small plants, which the card strews itself.
    pub objects: wgpu::Buffer,
    /// The height of the middle and the radius of each kind, for a scale of 1.
    balls: Arc<[[f32; 2]]>,
    /// All tiles with trees or rocks, and how many of them.
    known: Vec<(At, u32)>,
    lists: BTreeMap<At, List>,
    free: Free,
    /// Metres in which everything is there, large things first.
    reach: [f64; 2],
    wanted: usize,
    begun: Vec<At>,
    send: Sender<(At, Ready)>,
    /// Only so that other threads may look at all the rest meanwhile.
    done: Mutex<Receiver<(At, Ready)>>,
}

impl Ready {
    fn new(tile: &Tile, balls: &[[f32; 2]]) -> Self {
        let (order, crowds) = crowds(&tile.objects, balls);
        let pick = |i: &u32| *i as usize;
        Self {
            objects: order.iter().map(|i| tile.objects[pick(i)]).collect(),
            numbers: order.iter().map(|i| tile.numbers[pick(i)]).collect(),
            groups: groups(&crowds),
            crowds,
        }
    }
}

/// Sorts everything into crowds.
fn crowds(objects: &[Object], balls: &[[f32; 2]]) -> (Vec<u32>, Vec<Crowd>) {
    // Along a curve that visits near places one after the other, in steps of 4 m.
    let spread = |x: u32| (0..16).fold(0u64, |all, bit| all | u64::from(x >> bit & 1) << (2 * bit));
    let place = |i: &u32| {
        let [x, _, z] = objects[*i as usize].position.map(|x| ((x + HALF) / 4.0) as u32);
        spread(x) | spread(z) << 1
    };
    let mut order: Vec<u32> = (0..objects.len() as u32).collect();
    order.sort_by_cached_key(place);
    let steps = u64::from(SQUARE / 4).pow(2);
    let mut all = Vec::new();
    for square in order.chunk_by(|a, b| place(a) / steps == place(b) / steps) {
        for group in square.chunks(CROWD) {
            let ball = |i: &u32| {
                let object = &objects[*i as usize];
                let [high, radius] = balls[usize::from(object.kind)].map(|x| x * object.scale);
                let [x, z] = object.lean;
                (Vec3::from(object.position) + Vec3::new(x, 1.0, z) * high, radius)
            };
            let own: Vec<(Vec3, f32)> = group.iter().map(ball).collect();
            let middle = own.iter().map(|ball| ball.0).sum::<Vec3>() / own.len() as f32;
            let radius = own.iter().map(|ball| ball.0.distance(middle) + ball.1).fold(0.0, f32::max);
            let largest = own.iter().map(|ball| ball.1).fold(0.0, f32::max);
            let start = all.last().map_or(0, |last: &Crowd| last.start + last.count);
            all.push(Crowd { start, count: own.len() as u32, middle, radius, largest });
        }
    }
    (order, all)
}

/// Puts crowds that follow each other into larger ones. Whoever sees a crowd also sees its group.
fn groups(crowds: &[Crowd]) -> Vec<Crowd> {
    let group = |(i, own): (usize, &[Crowd])| {
        let middle = own.iter().map(|crowd| crowd.middle).sum::<Vec3>() / own.len() as f32;
        let radius = own.iter().map(|crowd| crowd.middle.distance(middle) + crowd.radius).fold(0.0, f32::max);
        let largest = own.iter().map(|crowd| crowd.largest).fold(0.0, f32::max);
        Crowd { start: (i * GROUP) as u32, count: own.len() as u32, middle, radius, largest }
    };
    crowds.chunks(GROUP).enumerate().map(group).collect()
}

/// Metres from a place to a tile, on the map.
fn far(at: At, eye: DVec3) -> f64 {
    let [x, z] = at.corner().map(f64::from);
    let past = |corner: f64, eye: f64| (corner - eye).max(eye - corner - f64::from(at.side())).max(0.0);
    past(x, eye.x).hypot(past(z, eye.z))
}

impl Crowds {
    /// `plants` is the room for small plants.
    pub fn new(gpu: &Gpu, island: &Island, balls: &[[f32; 2]], plants: u32) -> Self {
        let known = island.tiles.known().iter().filter(|one| one.objects > 0 && REACH.iter().any(|(scale, _)| *scale == one.at.scale));
        let (send, done) = channel();
        Self {
            objects: gpu.buffer("objects", u64::from(ROOM + plants) * size_of::<Object>() as u64, wgpu::BufferUsages::STORAGE),
            balls: balls.into(),
            known: known.map(|one| (one.at, one.objects)).collect(),
            lists: BTreeMap::new(),
            free: Free::new(ROOM),
            reach: [0.0; 2],
            wanted: 0,
            begun: Vec::new(),
            send,
            done: Mutex::new(done),
        }
    }

    /// Brings what stands around the camera to the card: a little of it at a time, or all at once if somebody waits.
    /// Gives the parts of the room that have something else now.
    pub fn follow(&mut self, gpu: &Gpu, island: &Island, eye: DVec3, wait: bool) -> Vec<(u32, &[u32])> {
        let reach = |at: At| REACH.iter().find(|(scale, _)| *scale == at.scale).map_or(0.0, |(_, reach)| *reach);
        let lists = &mut self.lists;
        let free = &mut self.free;
        // What is there stays a little longer than it takes for something to come.
        let stays = |at: At| reach(at) + AHEAD * if lists.contains_key(&at) { 2.0 } else { 1.0 };
        let near = self.known.iter().map(|(at, count)| (far(*at, eye), *at, *count));
        let mut near: Vec<(f64, At, u32)> = near.filter(|(far, at, _)| *far < stays(*at)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.wanted = near.iter().map(|one| one.2 as usize).sum();
        // If that is too much, what is farthest has to do without.
        let mut sum = 0;
        let fits = near.iter().position(|(_, _, count)| {
            sum += count;
            sum > FULL
        });
        near.truncate(fits.unwrap_or(near.len()));
        let mut missing: Vec<At> = near.iter().map(|one| one.1).collect();
        let near: BTreeSet<At> = missing.iter().copied().collect();
        for (_, list) in lists.extract_if(.., |at, _| !near.contains(at)) {
            free.give(list.room);
        }
        missing.retain(|at| !lists.contains_key(at));
        let jobs: Vec<(At, Ready)> = if wait {
            missing.into_par_iter().filter_map(|at| Some((at, Ready::new(&*island.tiles.get(at)?, &self.balls)))).collect()
        } else {
            for at in missing {
                if self.begun.contains(&at) {
                    continue;
                }
                // This also asks for those that aren't in memory yet.
                if let Some(tile) = island.tiles.ready(at) {
                    self.begun.push(at);
                    let (send, balls) = (self.send.clone(), self.balls.clone());
                    // Nobody listens any more once the game ends.
                    rayon::spawn(move || drop(send.send((at, Ready::new(&tile, &balls)))));
                }
            }
            self.done.get_mut().expect("nobody stops while looking").try_recv().into_iter().collect()
        };
        let mut fresh = Vec::new();
        for (at, ready) in jobs {
            self.begun.retain(|begun| *begun != at);
            // The camera may have gone on meanwhile, or somebody waited for it.
            if !near.contains(&at) || lists.contains_key(&at) {
                continue;
            }
            let Some(room) = free.take(ready.objects.len() as u32) else { continue };
            gpu.write_at(&self.objects, u64::from(room.start) * size_of::<Object>() as u64, &ready.objects);
            lists.insert(at, List { room, numbers: ready.numbers, crowds: ready.crowds, groups: ready.groups });
            fresh.push(at);
        }
        for ((scale, _), reach) in REACH.iter().zip(&mut self.reach) {
            let missing = self.known.iter().filter(|(at, _)| at.scale == *scale && !lists.contains_key(at));
            let there = missing.map(|(at, _)| far(*at, eye)).fold(ENDLESS, f64::min);
            *reach = if wait { there } else { there.min(*reach + GROWS) };
        }
        fresh.iter().map(|at| (self.lists[at].room.start, &self.lists[at].numbers[..])).collect()
    }

    /// Metres in which large and small things show.
    pub fn reach(&self) -> [f32; 2] {
        self.reach.map(|reach| reach as f32)
    }

    /// Where a tree or rock is in the list of the card, if it is there.
    pub fn place(&self, number: u32) -> Option<u32> {
        let (tile, _) = Island::holder(number);
        let coarser = |scale: u8| At::new(scale, i32::from(tile.column) >> scale, i32::from(tile.row) >> scale);
        REACH.iter().find_map(|(scale, _)| {
            let list = self.lists.get(&coarser(*scale))?;
            let i = list.numbers.iter().position(|own| *own == number)?;
            Some(list.room.start + i as u32)
        })
    }

    /// Crowds as the card wants them: the first one, how many, and a bit for each view that sees them. `seen` gives
    /// those bits.
    pub fn near(&self, seen: impl Fn(&Crowd) -> u32) -> Vec<[u32; 2]> {
        let mut near = Vec::new();
        // Groups leave so little to look at that it would take longer to wake other threads for it.
        for (at, list) in &self.lists {
            let small = if at.scale == SMALL { IS_SMALL } else { 0 };
            for group in list.groups.iter().filter(|group| seen(group) != 0) {
                let crowds = &list.crowds[group.start as usize..][..group.count as usize];
                let show = |crowd: &Crowd| match seen(crowd) {
                    0 => None,
                    views => Some([list.room.start + crowd.start, crowd.count | views << 8 | small]),
                };
                near.extend(crowds.iter().filter_map(show));
            }
        }
        near.truncate(CROWDS);
        near
    }

    /// How many things should be on the card, and how many are.
    pub fn count(&self) -> [usize; 2] {
        [self.wanted, (ROOM - self.free.left()) as usize]
    }
}

/// The parts of the room that nothing uses, from the first to the last.
struct Free(Vec<Range<u32>>);

impl Free {
    fn new(room: u32) -> Self {
        Self(vec![0..room; 1])
    }

    fn left(&self) -> u32 {
        self.0.iter().map(|part| part.end - part.start).sum()
    }

    fn take(&mut self, count: u32) -> Option<Range<u32>> {
        let i = self.0.iter().position(|part| part.end - part.start >= count)?;
        let start = self.0[i].start;
        self.0[i].start += count;
        if self.0[i].is_empty() {
            self.0.remove(i);
        }
        Some(start..start + count)
    }

    fn give(&mut self, part: Range<u32>) {
        let i = self.0.partition_point(|other| other.start < part.start);
        self.0.insert(i, part);
        if self.0.get(i + 1).is_some_and(|next| next.start == self.0[i].end) {
            self.0[i].end = self.0.remove(i + 1).end;
        }
        if i > 0 && self.0[i - 1].end == self.0[i].start {
            self.0[i - 1].end = self.0.remove(i).end;
        }
    }
}

#[cfg(test)]
mod tests {
    use bytemuck::Zeroable;

    use super::*;

    #[test]
    fn room_comes_back_in_one_piece() {
        let mut free = Free::new(100);
        let parts: Vec<_> = [30, 20, 50].iter().map(|count| free.take(*count).unwrap()).collect();
        assert_eq!((free.left(), free.take(1)), (0, None));
        free.give(parts[0].clone());
        free.give(parts[2].clone());
        // There is enough, but not in one piece.
        assert_eq!((free.left(), free.take(60)), (80, None));
        free.give(parts[1].clone());
        assert_eq!(free.0, vec![0..100; 1]);
    }

    #[test]
    fn crowds_have_everything_once_and_hold_it() {
        let object = |i: u32| {
            let at = |k: u32| (i.wrapping_mul(k) % 1000) as f32 - 500.0;
            Object { position: [at(7919), 3.0, at(104_729)], scale: 1.0 + (i % 3) as f32, kind: (i % 2) as u16, ..Object::zeroed() }
        };
        let objects: Vec<Object> = (0..5000).map(object).collect();
        let balls = [[2.0, 3.0], [1.0, 1.5]];
        let (order, crowds) = crowds(&objects, &balls);
        let mut all = order.clone();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..5000));
        let mut next = 0;
        for crowd in &crowds {
            assert_eq!(crowd.start, next);
            assert!((1..=64).contains(&crowd.count));
            next += crowd.count;
            for i in &order[crowd.start as usize..next as usize] {
                let object = &objects[*i as usize];
                let [high, radius] = balls[usize::from(object.kind)].map(|x| x * object.scale);
                let far = (Vec3::from(object.position) + Vec3::Y * high).distance(crowd.middle) + radius;
                assert!(far <= crowd.radius + 0.01 && radius <= crowd.largest);
            }
        }
        assert_eq!(next, 5000);
        // And groups have every crowd.
        let mut next = 0;
        for group in groups(&crowds) {
            assert_eq!(group.start, next);
            next += group.count;
            for crowd in &crowds[group.start as usize..next as usize] {
                assert!(crowd.middle.distance(group.middle) + crowd.radius <= group.radius + 0.01 && crowd.largest <= group.largest);
            }
        }
        assert_eq!(next as usize, crowds.len());
    }
}
