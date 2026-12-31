//! The lists of trees, rocks and ground plants, from `assets/data/nature.ron`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nature {
    /// Trees and rocks, which the land places one by one. Tiles name them by their place here, so
    /// new ones go to the end.
    pub objects: Vec<Kind>,
    /// Plants that the renderer scatters around the camera.
    pub plants: Vec<Plant>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Kind {
    /// File in `assets/models`, without its ending.
    pub model: String,
    pub sort: Sort,
    /// Metres at full scale.
    pub height: f32,
    /// Radius of what is solid: a trunk just above its roots, or a rock.
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    /// Giants that stand above the forest.
    Grand,
    Pine,
    Broadleaf,
    Young,
    Dead,
    Rock,
    /// Walls that stand in front of steep land, looking along +z.
    Cliff,
}

impl Sort {
    /// How wide the crown is, from its middle to its edge as a share of the height. Nothing for what has
    /// no leaves.
    pub fn crown(self) -> Option<f32> {
        match self {
            Self::Grand => Some(0.13),
            Self::Pine => Some(0.15),
            Self::Broadleaf => Some(0.27),
            Self::Young => Some(0.3),
            Self::Dead | Self::Rock | Self::Cliff => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plant {
    pub model: String,
    /// How many of the model's variants to use.
    pub variants: u32,
    /// How likely it is on each ground, in the order of [`crate::tile::Material`].
    pub likes: [f32; crate::tile::MATERIALS],
    /// Smallest and largest scale.
    pub scale: [f32; 2],
}
