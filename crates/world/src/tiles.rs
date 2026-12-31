//! The tiles of the world, which come from disk when something needs them, and go when nothing has for a while.
//!
//! Whoever needs a tile gets it, and waits if it isn't there yet. So what comes of it never depends on how fast a
//! disk is. To wait less, ask for tiles ahead: they load in the background.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use arc_swap::{ArcSwapOption, Guard};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::tile::{At, RANGES, SCALES, TILE, Tile};

/// Tiles of scale 0 in a row of the whole world.
pub const TILES: usize = 128;
/// The world reaches from minus this to this, in metres. Its middle is the origin.
pub const HALF: i32 = (TILES * TILE / 2) as i32;
/// A tile goes after so many seconds in which nobody needed it.
const RESTS: u32 = 30;
/// Threads that load tiles in the background.
const LOADERS: usize = 3;

/// What the list of tiles says about one of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub at: At,
    /// Trees and rocks in it.
    pub objects: u32,
    /// The lowest and the highest ground in squares of 64 m, in [`RANGES`] rows. Only at scale 0.
    pub ranges: Vec<[f32; 2]>,
}

/// A tile, for as long as somebody looks at it.
pub type Look = Guard<Option<Arc<Tile>>>;

pub struct Tiles {
    all: Arc<All>,
    loaders: Vec<std::thread::JoinHandle<()>>,
}

struct All {
    folder: PathBuf,
    /// All scales, the finest first, each in rows from the north-western corner.
    slots: Vec<Slot>,
    known: Vec<Known>,
    /// Whole seconds since the beginning, as of the last call of [`Tiles::rest`].
    now: AtomicU32,
    began: Instant,
    /// Whoever loads a tile holds one of these, so that nobody else loads it as well.
    loading: [Mutex<()>; 64],
    asked: Mutex<Asked>,
    signal: Condvar,
    loaded: AtomicUsize,
}

#[derive(Default)]
struct Slot {
    tile: ArcSwapOption<Tile>,
    /// When somebody needed it for the last time.
    used: AtomicU32,
    /// Its place in the list of known tiles, counted from 1, or 0 if there is no such tile.
    known: u32,
}

#[derive(Default)]
struct Asked {
    tiles: VecDeque<usize>,
    end: bool,
}

fn row(scale: u8) -> usize {
    TILES >> scale
}

#[inline]
fn slot(at: At) -> Option<usize> {
    if at.scale == 0 {
        // This is what nearly everybody asks for.
        let [x, z] = [at.column, at.row].map(|i| (i32::from(i) + TILES as i32 / 2) as usize);
        return (x < TILES && z < TILES).then_some(z * TILES + x);
    }
    let side = row(at.scale) as i32;
    let [x, z] = [at.column, at.row].map(|i| i32::from(i) + side / 2);
    let first: usize = (0..at.scale).map(|scale| row(scale).pow(2)).sum();
    ((0..side).contains(&x) && (0..side).contains(&z)).then(|| first + (z * side + x) as usize)
}

/// Nobody can leave these locks in a state that others can't go on from.
fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl All {
    fn wake(&self, slot: usize) -> Option<Arc<Tile>> {
        let one = &self.slots[slot];
        let known = self.known.get((one.known as usize).checked_sub(1)?)?;
        let _one_at_a_time = lock(&self.loading[slot % self.loading.len()]);
        if let Some(tile) = one.tile.load_full() {
            return Some(tile);
        }
        // Without its land the game can't go on, and the files were there when it began.
        let tile = Tile::load(&known.at.path(&self.folder)).unwrap_or_else(|error| {
            panic!("a part of the land can't be read, `tools fetch replace island` gets it again: {error}");
        });
        let tile = Arc::new(tile);
        self.loaded.fetch_add(1, Ordering::Relaxed);
        one.used.store(self.now.load(Ordering::Relaxed), Ordering::Relaxed);
        one.tile.store(Some(tile.clone()));
        Some(tile)
    }

    fn work(&self) {
        let mut asked = lock(&self.asked);
        loop {
            if asked.end {
                return;
            }
            let Some(slot) = asked.tiles.pop_front() else {
                asked = self.signal.wait(asked).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            drop(asked);
            self.wake(slot);
            asked = lock(&self.asked);
        }
    }
}

impl Tiles {
    /// Reads the list of tiles, and none of them yet.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let path = Self::list(folder);
        let wrong = |why: String| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()));
        let bytes = std::fs::read(&path).map_err(|error| wrong(error.to_string()))?;
        let known: Vec<Known> = postcard::from_bytes(&bytes).map_err(|error| wrong(error.to_string()))?;
        if let Some(missing) = known.par_iter().map(|one| one.at.path(folder)).find_any(|path| !path.is_file()) {
            return Err(wrong(format!("{} is missing", missing.display())));
        }
        let all = Arc::new(All::new(folder, known).map_err(wrong)?);
        let loaders = (0..LOADERS).map(|_| {
            let all = all.clone();
            std::thread::Builder::new().name("land".into()).spawn(move || all.work())
        });
        Ok(Self { loaders: loaders.collect::<io::Result<_>>()?, all })
    }

    /// Only tiles that somebody already has. They stay for ever.
    pub fn held(tiles: Vec<(Known, Tile)>) -> Self {
        let (known, tiles): (Vec<_>, Vec<_>) = tiles.into_iter().unzip();
        let all = All::new(Path::new(""), known).expect("each tile once, and in the world");
        for (known, tile) in all.known.iter().zip(tiles) {
            if let Some(slot) = slot(known.at) {
                all.slots[slot].tile.store(Some(Arc::new(tile)));
            }
        }
        Self { all: Arc::new(all), loaders: Vec::new() }
    }

    /// The file with the list of all tiles.
    fn list(folder: &Path) -> PathBuf {
        folder.join("list")
    }

    /// Writes the list of the tiles in a folder.
    pub fn save_list(folder: &Path, known: &[Known]) -> io::Result<()> {
        std::fs::write(Self::list(folder), postcard::to_allocvec(known).map_err(io::Error::other)?)
    }

    /// All tiles that there are.
    pub fn known(&self) -> &[Known] {
        &self.all.known
    }

    pub fn about(&self, at: At) -> Option<&Known> {
        self.all.known.get((self.all.slots[slot(at)?].known as usize).checked_sub(1)?)
    }

    /// The tile at a place, or nothing where there is only the sea. This waits for it.
    pub fn get(&self, at: At) -> Option<Arc<Tile>> {
        self.look(at).and_then(|look| look.clone())
    }

    /// The same without taking hold of it, which is quicker.
    #[inline]
    pub fn look(&self, at: At) -> Option<Look> {
        let slot = slot(at)?;
        let one = &self.all.slots[slot];
        if one.known == 0 {
            return None;
        }
        let mut look = one.tile.load();
        while look.is_none() {
            look = self.wait(slot);
        }
        self.touch(one);
        Some(look)
    }

    #[cold]
    fn wait(&self, slot: usize) -> Look {
        self.all.wake(slot);
        self.all.slots[slot].tile.load()
    }

    /// The tile if it is in memory. If it is not, it will be soon.
    pub fn ready(&self, at: At) -> Option<Arc<Tile>> {
        let slot = slot(at)?;
        let one = &self.all.slots[slot];
        let tile = one.tile.load_full();
        self.touch(one);
        if tile.is_none() && one.known > 0 {
            let mut asked = lock(&self.all.asked);
            if !asked.tiles.contains(&slot) {
                asked.tiles.push_back(slot);
                self.all.signal.notify_one();
            }
        }
        tile
    }

    #[inline]
    fn touch(&self, one: &Slot) {
        let now = self.all.now.load(Ordering::Relaxed);
        // Many threads look at the same tile, and writing would make them wait for each other.
        if one.used.load(Ordering::Relaxed) != now {
            one.used.store(now, Ordering::Relaxed);
        }
    }

    /// Asks for all tiles that are partly within some metres of a place, so that nobody has to wait for them there.
    pub fn expect(&self, x: f64, z: f64, reach: f64) {
        let at = |x: f64| (x / TILE as f64).floor() as i32;
        for row in at(z - reach)..=at(z + reach) {
            for column in at(x - reach)..=at(x + reach) {
                self.ready(At::new(0, column, row));
            }
        }
    }

    /// Lets go of tiles that nobody has needed for a while. Call it now and then, it does something once a second.
    pub fn rest(&self) {
        let now = self.all.began.elapsed().as_secs() as u32;
        if self.all.now.load(Ordering::Relaxed) != now {
            self.rest_at(now);
        }
    }

    fn rest_at(&self, now: u32) {
        self.all.now.store(now, Ordering::Relaxed);
        if self.loaders.is_empty() {
            return;
        }
        let slots = self.all.slots.iter().filter(|one| one.known > 0 && one.tile.load().is_some());
        let idle = slots.filter(|one| now.wrapping_sub(one.used.load(Ordering::Relaxed)) > RESTS);
        let gone: Vec<Arc<Tile>> = idle.filter_map(|one| one.tile.swap(None)).collect();
        // Giving back the memory of many tiles takes longer than a frame.
        if !gone.is_empty() {
            rayon::spawn(move || drop(gone));
        }
    }

    /// How many tiles are in memory, their bytes, and how many came from disk so far.
    pub fn count(&self) -> (usize, usize, usize) {
        let tiles = self.all.slots.iter().filter_map(|one| one.tile.load().as_ref().map(|tile| tile.size()));
        let (count, bytes) = tiles.fold((0, 0), |(count, bytes), size| (count + 1, bytes + size));
        (count, bytes, self.all.loaded.load(Ordering::Relaxed))
    }
}

impl All {
    fn new(folder: &Path, known: Vec<Known>) -> Result<Self, String> {
        let count = (0..SCALES as u8).map(|scale| row(scale).pow(2)).sum();
        let mut slots: Vec<Slot> = (0..count).map(|_| Slot::default()).collect();
        for (one, number) in known.iter().zip(1..) {
            let there = usize::from(one.at.scale) < SCALES && (one.at.scale > 0 || one.ranges.len() == RANGES * RANGES);
            let slot = slot(one.at).filter(|_| there).ok_or_else(|| format!("{:?} can't be in the world", one.at))?;
            if std::mem::replace(&mut slots[slot].known, number) != 0 {
                return Err(format!("{:?} is there twice", one.at));
            }
        }
        Ok(Self {
            folder: folder.into(),
            slots,
            known,
            now: AtomicU32::new(0),
            began: Instant::now(),
            loading: std::array::from_fn(|_| Mutex::new(())),
            asked: Mutex::default(),
            signal: Condvar::new(),
            loaded: AtomicUsize::new(0),
        })
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        lock(&self.all.asked).end = true;
        self.all.signal.notify_all();
        for loader in self.loaders.drain(..) {
            // One that failed has already said why.
            let _ = loader.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Levels;

    /// A folder with a row of tiles, in which each has its number as its height.
    fn folder(name: &str, count: i32) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("dragon-{name}-{}", std::process::id()));
        let known: Vec<Known> = (0..count)
            .map(|i| {
                let heights = vec![i as f32; crate::tile::HEIGHTS.pow(2)];
                let tile = Tile {
                    heights: Levels::new(&heights),
                    ground: vec![[0; 8]; crate::tile::GROUNDS.pow(2)],
                    woods: vec![[0; 4]; crate::tile::WOODS.pow(2)],
                    ..Tile::default()
                };
                let at = At::new(0, i, 0);
                tile.save(&at.path(&folder), &vec![0.0; heights.len()]).unwrap();
                Known { at, objects: 0, ranges: vec![[i as f32; 2]; RANGES * RANGES] }
            })
            .collect();
        Tiles::save_list(&folder, &known).unwrap();
        folder
    }

    #[test]
    fn tiles_come_when_needed_and_go_when_not() {
        let folder = folder("rest", 4);
        let tiles = Tiles::open(&folder).unwrap();
        assert_eq!(tiles.count().0, 0);
        let height = |i: i32| tiles.get(At::new(0, i, 0)).map(|tile| tile.heights.get(5));
        assert_eq!([height(0), height(3), height(4), height(-1)], [Some(0.0), Some(3.0), None, None]);
        assert_eq!(tiles.count().0, 2);
        tiles.rest_at(RESTS);
        assert_eq!(height(3), Some(3.0));
        tiles.rest_at(RESTS + 1);
        assert_eq!((tiles.count().0, tiles.count().2), (1, 2));
        // One that went comes back as it was.
        assert_eq!((height(0), tiles.count().2), (Some(0.0), 3));
        drop(tiles);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn many_can_ask_at_once_and_each_tile_loads_once() {
        let folder = folder("once", 6);
        let tiles = Tiles::open(&folder).unwrap();
        tiles.expect(700.0, 100.0, 600.0);
        (0..600).into_par_iter().for_each(|i| {
            let tile = tiles.get(At::new(0, i % 6, 0)).unwrap();
            assert_eq!(tile.heights.get(9), (i % 6) as f32);
        });
        assert_eq!((tiles.count().0, tiles.count().2), (6, 6));
        drop(tiles);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_missing_file_is_found_at_the_start() {
        let folder = folder("lost", 2);
        std::fs::remove_file(At::new(0, 1, 0).path(&folder)).unwrap();
        let error = Tiles::open(&folder).err().unwrap().to_string();
        assert!(error.contains("+001_+000.tile is missing"), "{error}");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
