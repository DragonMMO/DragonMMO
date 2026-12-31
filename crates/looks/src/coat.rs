//! The colours of one dragon, as the shader wants them. The textures of the model say where on the body something is, how its
//! scales break up the light, and how blotches and bars run there. These numbers say what to make of that.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::{Trait, Values};

/// The same as `Coat` in `dragon.wgsl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Coat {
    /// In sRGB: back, flanks, mottles, belly, pattern, accents, points, wing skin, hem, horn, its tip, crest, iris, its rim,
    /// mouth, claws. The fourth number of each is unused.
    pub colors: [[f32; 4]; 16],
    /// All other numbers, in the order of [`NUMBERS`]. After them come how young it is, the colour of its shimmer, and how
    /// far the colour of the body reaches onto the wings.
    pub numbers: [[f32; 4]; 10],
}

/// Hue, chroma and lightness of each colour.
const COLORS: [[Trait; 3]; 15] = {
    use Trait::*;
    [
        [BackHue, BackChroma, BackLight],
        [FlankHue, FlankChroma, FlankLight],
        [MottleHue, MottleChroma, MottleLight],
        [BellyHue, BellyChroma, BellyLight],
        [PatternHue, PatternChroma, PatternLight],
        [AccentHue, AccentChroma, AccentLight],
        [PointsHue, PointsChroma, PointsLight],
        [MembraneHue, MembraneChroma, MembraneLight],
        [HemHue, HemChroma, HemLight],
        [HornHue, HornChroma, HornLight],
        [TipHue, TipChroma, TipLight],
        [CrestHue, CrestChroma, CrestLight],
        [IrisHue, IrisChroma, IrisLight],
        [RimHue, RimChroma, RimLight],
        [MouthHue, MouthChroma, MouthLight],
    ]
};
/// Everything that belongs to skin and not to horn, and the part of that on the wings. The young have it lighter and fresher.
const SKIN: std::ops::Range<usize> = 0..9;
const WINGS: std::ops::Range<usize> = 7..9;

const NUMBERS: [Trait; 32] = {
    use Trait::*;
    [
        BackReach,
        BellyReach,
        Softness,
        Mottle, //
        Bars,
        BarCount,
        BarWidth,
        Layout, //
        Spots,
        SpotSize,
        Rings,
        Net, //
        Stripes,
        Speckles,
        PatternReach,
        Fade, //
        Points,
        FaceAccent,
        FaceMask,
        ThroatAccent, //
        WingHem,
        WingBars,
        WingSpots,
        WingEye, //
        WingVeins,
        HornTipReach,
        HornRings,
        Gloss, //
        Contrast,
        Sheen,
        SheenHue,
        Pupil,
    ]
};

/// Linear colour of a hue in degrees, a chroma and a lightness from 0 to 1. Equal steps look equally far apart.
fn oklch(hue: f32, chroma: f32, light: f32) -> Vec3 {
    let ab = Vec2::from_angle(hue.to_radians()) * chroma;
    let l = (light + 0.396_337_78 * ab.x + 0.215_803_76 * ab.y).powi(3);
    let m = (light - 0.105_561_346 * ab.x - 0.063_854_17 * ab.y).powi(3);
    let s = (light - 0.089_484_18 * ab.x - 1.291_485_5 * ab.y).powi(3);
    Vec3::new(
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    )
}

/// The same in sRGB. What a screen can't show becomes greyer, and keeps its hue.
pub fn color(hue: f32, chroma: f32, light: f32) -> Vec3 {
    let shown = |c: &Vec3| c.min_element() >= -1e-4 && c.max_element() <= 1.0001;
    let linear =
        (0..=24).map(|i| oklch(hue, chroma * (1.0 - i as f32 / 24.0), light.clamp(0.0, 1.0))).find(shown).unwrap_or(Vec3::splat(light));
    let encode = |x: f32| if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    Vec3::from(linear.clamp(Vec3::ZERO, Vec3::ONE).to_array().map(encode))
}

impl Coat {
    /// `young` runs from 0 for an adult to 1 for a hatchling.
    pub fn new(v: &Values, young: f32) -> Self {
        let mut colors = [[0.0; 4]; 16];
        for (i, [hue, chroma, light]) in COLORS.into_iter().enumerate() {
            let (mut chroma, mut light) = (v[chroma], v[light]);
            if SKIN.contains(&i) {
                // As much as between the painted textures of the hatchling and the adult. What is colourful anyway stays so.
                let (lighter, most) = if WINGS.contains(&i) { (0.85, 0.125) } else { (0.6, 0.11) };
                light += young * lighter * light * (1.0 - light);
                chroma = (chroma * (1.0 + 0.7 * young)).min(chroma.max(most));
            }
            colors[i] = color(v[hue], chroma, light).extend(0.0).to_array();
        }
        // Claws are of the same stuff as the tips of horns, only paler or darker.
        colors[15] = color(v[Trait::TipHue], 0.5 * v[Trait::TipChroma] + 0.012, v[Trait::ClawLight]).extend(0.0).to_array();
        let mut numbers = [[0.0; 4]; 10];
        numbers.as_flattened_mut().iter_mut().zip(NUMBERS).for_each(|(number, which)| *number = v[which]);
        // Shimmering scales have another colour that is about as light as the back is not.
        let [r, g, b] = color(v[Trait::SheenHue], 0.13, 0.62).to_array();
        numbers[8] = [young, r, g, b];
        numbers[9][0] = v[Trait::WingArm];
        Self { colors, numbers }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_stay_on_the_screen_and_keep_their_lightness() {
        assert!((color(0.0, 0.0, 1.0) - Vec3::ONE).length() < 1e-2);
        assert!(color(0.0, 0.0, 0.0).length() < 1e-2);
        for hue in (0..360).step_by(15) {
            for light in [0.1, 0.4, 0.8] {
                let c = color(hue as f32, 0.4, light);
                assert!(c.min_element() >= 0.0 && c.max_element() <= 1.0);
                let grey = color(0.0, 0.0, light);
                let bright = |c: Vec3| c.dot(Vec3::new(0.3, 0.6, 0.1));
                assert!((bright(c) - bright(grey)).abs() < 0.22, "{hue} {light}: {c} {grey}");
            }
        }
    }
}
