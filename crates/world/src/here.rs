//! The land for whoever asks about many places that are close to each other, such as all drops of a jet of fire.

use std::cell::Cell;

use glam::{DVec3, Vec3};

use crate::island::{self, Island, Sees};
use crate::tile::{At, Tile};
use crate::tiles::Look;

/// Answers the same as the [`Island`]. To look up a tile takes longer than to read a height from it, so this remembers the
/// last one. Don't keep it for longer than a tick, because a tile that somebody holds can't go.
pub struct Here<'a> {
    island: &'a Island,
    last: Cell<Option<((i32, i32), Option<Look>)>>,
}

impl<'a> Here<'a> {
    pub fn new(island: &'a Island) -> Self {
        Self { island, last: Cell::new(None) }
    }

    pub fn island(&self) -> &'a Island {
        self.island
    }

    /// See [`Island::height`].
    pub fn height(&self, x: f64, z: f64) -> f32 {
        island::height_and_rise(self, x, z).0
    }

    /// See [`Island::height_and_rise`].
    pub fn height_and_rise(&self, x: f64, z: f64) -> (f32, [f32; 2]) {
        island::height_and_rise(self, x, z)
    }

    /// See [`Island::normal`].
    pub fn normal(&self, x: f64, z: f64) -> Vec3 {
        island::upright(self.height_and_rise(x, z).1)
    }

    /// See [`Island::water`].
    pub fn water(&self, x: f64, z: f64) -> Option<f32> {
        island::covers(island::level(self, x, z), || self.height(x, z))
    }

    /// See [`Island::height_and_water`].
    pub fn height_and_water(&self, x: f64, z: f64) -> (f32, Option<f32>) {
        let height = self.height(x, z);
        (height, self.water_above(x, z, height))
    }

    /// See [`Island::water`], for whoever knows the height there.
    pub fn water_above(&self, x: f64, z: f64, height: f32) -> Option<f32> {
        island::covers(island::level(self, x, z), || height)
    }

    /// See [`Island::floor`].
    pub fn floor(&self, p: DVec3) -> f64 {
        if self.island.in_cave(p) {
            return self.island.info.cave.floor(p);
        }
        self.island.floor_above(p, self.height(p.x, p.z))
    }
}

impl Sees for Here<'_> {
    #[inline]
    fn see<R>(&self, column: i32, row: i32, what: impl FnOnce(Option<&Tile>) -> R) -> R {
        let last = self.last.take().filter(|(at, _)| *at == (column, row));
        let last = last.unwrap_or_else(|| ((column, row), self.island.tiles.look(At::new(0, column, row))));
        let answer = what(last.1.as_ref().and_then(|look| look.as_deref()));
        self.last.set(Some(last));
        answer
    }
}
