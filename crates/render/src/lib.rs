//! Everything that touches the graphics card. Nothing else in the project knows about wgpu.

mod animals;
mod balls;
mod bare;
mod blaze;
mod burn;
mod crowds;
mod dust;
mod frame;
mod fumes;
mod gpu;
mod jets;
mod land;
mod mosaic;
mod nature;
#[cfg(feature = "overlay")]
mod overlay;
mod pace;
mod rings;
mod shader;
pub mod simpler;
mod sky;
pub mod smaller;
mod solids;
mod streams;
mod text;
mod trails;
mod water;

pub use animals::{Animal, Wound};
pub use balls::{Ball, Balls, Blast};
pub use blaze::{Blaze, Blazes, Hot, Splash};
pub use dust::{Burst, Dust, Stuff};
pub use frame::{Camera, Frame, Renderer, Scene};
pub use gpu::Unsupported;
pub use jets::{Drop, Fate, Fire};
#[cfg(feature = "overlay")]
pub use overlay::Overlay;
pub use rings::Rings;
pub use text::{Line, Sign, Tile};
pub use trails::Trails;

/// How much work goes into the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    Medium,
    High,
}

/// Numbers behind each [`Quality`]. A pass can be changed on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Drawn pixels per pixel of the screen, along each side. Anti-aliasing fills in the rest.
    pub scale: f32,
    /// Milliseconds that the card may take for a frame. If it needs longer, the scale goes down for a
    /// while. 0 leaves it as it is.
    pub budget: f32,
    /// Triangles per pixel of trees and plants.
    pub detail: f32,
    /// Trees with fewer drawn pixels than this from end to end are pictures.
    pub pictures: f32,
    /// Metres that the finest patches of land reach.
    pub land: f32,
    /// Metres that blades of grass reach. Beyond, the land looks the same.
    pub grass: f32,
    /// How thick the grass is, up to 1.
    pub thick: f32,
    /// Metres that flowers and ferns reach.
    pub plants: f32,
    /// Side of each shadow map.
    pub shadows: u32,
    /// Metres that the shadow maps reach.
    pub shadow_reach: f32,
    /// Samples for each shadow.
    pub shadow_taps: u32,
    /// Dark corners. 0 turns them off, 1 is normal and 2 is better.
    pub corners: u32,
    /// Steps through a cloud.
    pub cloud_steps: u32,
    /// How many times flames may cover the picture, one behind the other, until they are drawn at half the size.
    pub fire: f32,
}

/// 60 frames per second, with some time left for everything else on the screen.
const BUDGET: f32 = 14.5;

impl From<Quality> for Settings {
    fn from(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self {
                scale: 0.6,
                budget: BUDGET,
                detail: 0.80,
                pictures: 140.0,
                land: 270.0,
                grass: 90.0,
                thick: 0.35,
                plants: 30.0,
                shadows: 1024,
                shadow_reach: 500.0,
                shadow_taps: 4,
                corners: 1,
                cloud_steps: 24,
                fire: 0.5,
            },
            Quality::Medium => Self {
                scale: 0.75,
                budget: BUDGET,
                detail: 0.80,
                pictures: 160.0,
                land: 280.0,
                grass: 150.0,
                thick: 0.6,
                plants: 45.0,
                shadows: 1536,
                shadow_reach: 900.0,
                shadow_taps: 6,
                corners: 1,
                cloud_steps: 32,
                fire: 1.5,
            },
            Quality::High => Self {
                scale: 1.0,
                budget: BUDGET,
                detail: 0.45,
                pictures: 235.0,
                land: 300.0,
                grass: 230.0,
                thick: 1.0,
                plants: 65.0,
                shadows: 2048,
                shadow_reach: 1500.0,
                shadow_taps: 8,
                corners: 2,
                cloud_steps: 48,
                fire: 3.0,
            },
        }
    }
}
