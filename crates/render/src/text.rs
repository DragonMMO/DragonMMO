//! Smooth letters over the picture.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, VariableFont, point};
use bytemuck::{Pod, Zeroable};

use crate::gpu::{Gpu, Texture};

/// A line of text on the screen. A tab goes on at the next column, see [`COLUMN`].
#[derive(Clone, Debug)]
pub struct Line {
    /// Pixels from the left and from the top.
    pub at: [f32; 2],
    /// Pixels of the font size. Lines need about 1.3 times as much.
    pub size: f32,
    pub color: [f32; 4],
    /// Whether `at` is the middle of the line, and not its left end.
    pub middle: bool,
    pub text: String,
}

/// Font sizes between two columns.
pub const COLUMN: f32 = 7.5;

/// A space as wide as a digit, to line numbers up.
const DIGIT_SPACE: char = '\u{2007}';

/// From 300, light, to 900, black.
const WEIGHT: f32 = 450.0;

/// Texels of the sheet on each side.
const SIDE: usize = 1024;

/// A letter or its shadow. Its pixels are those of the sheet, one for one.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Letter {
    /// Left, top, width and height in pixels.
    place: [f32; 4],
    color: [f32; 4],
    /// Left and top on the sheet.
    from: [f32; 2],
    /// 1 for the shadow.
    shadow: u32,
}

pub const LETTER: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Letter>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Uint32],
};

/// Where a letter is on the sheet, and where that belongs, seen from its place on the line.
#[derive(Clone, Copy)]
struct Cell {
    from: [usize; 2],
    size: [usize; 2],
    offset: [f32; 2],
}

/// The font, and every letter drawn so far. Each size has its own drawings, so letters are always sharp.
struct Sheet {
    font: FontVec,
    /// What `ab_glyph` calls the size, for a font size of one pixel.
    scale: f32,
    /// Of the widest digit, for a font size of one pixel. All digits take this much, so numbers don't jitter.
    digit: f32,
    cells: HashMap<(GlyphId, u32, u8), Option<Cell>>,
    /// Two bytes for each texel, for the letter and for its shadow.
    texels: Vec<[u8; 2]>,
    /// Where the next letter goes, and how high its row is.
    next: [usize; 2],
    row: usize,
    changed: bool,
}

impl Sheet {
    fn new(font: Vec<u8>) -> Result<Self, ab_glyph::InvalidFont> {
        let mut font = FontVec::try_from_vec(font)?;
        font.set_variation(b"wght", WEIGHT);
        let scale = font.height_unscaled() / font.units_per_em().unwrap_or(1000.0);
        let digits = font.as_scaled(PxScale::from(scale));
        let digit = ('0'..='9').map(|c| digits.h_advance(digits.glyph_id(c))).fold(0.0, f32::max);
        let texels = vec![[0; 2]; SIDE * SIDE];
        Ok(Self { font, scale, digit, cells: HashMap::new(), texels, next: [0; 2], row: 0, changed: true })
    }

    fn clear(&mut self) {
        self.cells.clear();
        self.texels.fill([0; 2]);
        (self.next, self.row, self.changed) = ([0; 2], 0, true);
    }

    /// Draws a letter, `quarter` quarters of a pixel to the right. Without a cell there is nothing to see.
    /// `Err` if the sheet is full.
    fn draw(&mut self, id: GlyphId, size: f32, quarter: u8) -> Result<Option<Cell>, ()> {
        let key = (id, size.to_bits(), quarter);
        if let Some(&cell) = self.cells.get(&key) {
            return Ok(cell);
        }
        let glyph = id.with_scale_and_position(size * self.scale, point(f32::from(quarter) / 4.0, 0.0));
        let Some(outline) = self.font.outline_glyph(glyph) else {
            self.cells.insert(key, None);
            return Ok(None);
        };
        let bounds = outline.px_bounds();
        let soft = (size * 0.09).max(1.0);
        let edge = (soft * 2.5).ceil() as usize;
        let [wide, high] = [bounds.width() as usize + 2 * edge, bounds.height() as usize + 2 * edge];
        if self.next[0] + wide > SIDE {
            self.next = [0, self.next[1] + self.row];
            self.row = 0;
        }
        if wide > SIDE || self.next[1] + high > SIDE {
            return Err(());
        }
        let mut letter = vec![0.0; wide * high];
        outline.draw(|x, y, cover| letter[(y as usize + edge) * wide + x as usize + edge] = cover.min(1.0));
        let shadow = blur(&letter, wide, soft);
        let from = self.next;
        for (i, (letter, shadow)) in letter.iter().zip(&shadow).enumerate() {
            let at = (from[1] + i / wide) * SIDE + from[0] + i % wide;
            // More than the blur alone, so that thin strokes have a shadow too.
            self.texels[at] = [letter, &(shadow * 2.4).min(1.0)].map(|share| (share * 255.0).round() as u8);
        }
        self.next[0] += wide;
        self.row = self.row.max(high);
        self.changed = true;
        let offset = [bounds.min.x - edge as f32, bounds.min.y - edge as f32];
        let cell = Some(Cell { from, size: [wide, high], offset });
        self.cells.insert(key, cell);
        Ok(cell)
    }

    /// Pixels from the left end of a line without tabs to the right one.
    fn wide(&self, line: &Line) -> f32 {
        let font = self.font.as_scaled(PxScale::from(line.size * self.scale));
        let step = |c: char| if c.is_ascii_digit() || c == DIGIT_SPACE { self.digit * line.size } else { font.h_advance(font.glyph_id(c)) };
        line.text.chars().filter(|c| !c.is_control()).map(step).sum()
    }

    fn lay_out(&mut self, lines: &[Line]) -> Vec<Letter> {
        self.try_lay_out(lines).unwrap_or_else(|()| {
            // Old sizes may fill the sheet.
            self.clear();
            self.try_lay_out(lines).unwrap_or_default()
        })
    }

    fn try_lay_out(&mut self, lines: &[Line]) -> Result<Vec<Letter>, ()> {
        let mut all = Vec::new();
        for line in lines {
            let size = line.size;
            let scale = PxScale::from(size * self.scale);
            let digit = self.digit * size;
            let base = (line.at[1] + size * 0.95).round();
            let mut x = if line.middle { -0.5 * self.wide(line) } else { 0.0 };
            let first = all.len();
            for c in line.text.chars() {
                if c == '\t' {
                    let column = COLUMN * size;
                    x = ((x + size * 0.5) / column).ceil() * column;
                } else if c == DIGIT_SPACE {
                    x += digit;
                } else if !c.is_control() {
                    let known = Some(self.font.glyph_id(c)).filter(|id| id.0 != 0);
                    let id = known.unwrap_or_else(|| self.font.glyph_id('?'));
                    let own = self.font.as_scaled(scale).h_advance(id);
                    let step = if c.is_ascii_digit() { digit } else { own };
                    let quarters = ((line.at[0] + x + (step - own) / 2.0) * 4.0).round();
                    if let Some(cell) = self.draw(id, size, quarters.rem_euclid(4.0) as u8)? {
                        all.push(Letter {
                            place: [
                                (quarters / 4.0).floor() + cell.offset[0],
                                base + cell.offset[1],
                                cell.size[0] as f32,
                                cell.size[1] as f32,
                            ],
                            color: line.color,
                            from: cell.from.map(|at| at as f32),
                            shadow: 0,
                        });
                    }
                    x += step;
                }
            }
            // All shadows come first, so that none falls on a letter next to it.
            let dark = [0.0, 0.0, 0.0, line.color[3] * 0.85];
            let shadows: Vec<Letter> = all[first..].iter().map(|&letter| Letter { color: dark, shadow: 1, ..letter }).collect();
            all.splice(first..first, shadows);
        }
        Ok(all)
    }
}

/// Spreads each dot over its neighbours, in both directions.
fn blur(dots: &[f32], wide: usize, soft: f32) -> Vec<f32> {
    let reach = (soft * 2.5).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach).map(|i| (-0.5 * (i as f32 / soft).powi(2)).exp()).collect();
    let sum: f32 = weights.iter().sum();
    let high = dots.len() / wide;
    let along = |from: &[f32], step: [isize; 2]| -> Vec<f32> {
        let get = |x: isize, y: isize| {
            let inside = (0..wide as isize).contains(&x) && (0..high as isize).contains(&y);
            if inside { from[y as usize * wide + x as usize] } else { 0.0 }
        };
        let spread = |at: usize| {
            let (x, y) = ((at % wide) as isize, (at / wide) as isize);
            weights.iter().zip(-reach..).map(|(weight, i)| weight * get(x + i * step[0], y + i * step[1])).sum::<f32>() / sum
        };
        (0..from.len()).map(spread).collect()
    };
    along(&along(dots, [1, 0]), [0, 1])
}

/// Draws text with the font in the assets.
pub struct Letters {
    sheet: Sheet,
    pub texture: Texture,
}

impl Letters {
    pub fn load(gpu: &Gpu, assets: &Path) -> io::Result<Self> {
        let path = assets.join("fonts/Rubik.ttf");
        let wrong = |error: String| io::Error::other(format!("{}: {error}", path.display()));
        let font = std::fs::read(&path).map_err(|error| wrong(error.to_string()))?;
        let sheet = Sheet::new(font).map_err(|error| wrong(error.to_string()))?;
        let texture = gpu.texture("letters", [SIDE as u32; 2], wgpu::TextureFormat::Rg8Unorm, wgpu::TextureUsages::COPY_DST);
        Ok(Self { sheet, texture })
    }

    pub fn lay_out(&mut self, gpu: &Gpu, lines: &[Line]) -> Vec<Letter> {
        let letters = self.sheet.lay_out(lines);
        if std::mem::take(&mut self.sheet.changed) {
            gpu.upload(&self.texture.texture, 0, 0, [SIDE as u32; 2], bytemuck::cast_slice(&self.sheet.texels));
        }
        letters
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Sheet {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Rubik.ttf");
        Sheet::new(std::fs::read(path).unwrap()).unwrap()
    }

    fn line(size: f32, text: &str) -> Line {
        Line { at: [10.0, 20.0], size, color: [1.0; 4], middle: false, text: text.into() }
    }

    /// The letters without their shadows.
    fn seen(sheet: &mut Sheet, size: f32, text: &str) -> Vec<Letter> {
        sheet.lay_out(&[line(size, text)]).into_iter().filter(|letter| letter.shadow == 0).collect()
    }

    #[test]
    fn the_font_has_every_letter_we_need() {
        let sheet = sheet();
        for c in (' '..='~').chain("äöüßéñçøłžДжя–…°×".chars()) {
            assert_ne!(sheet.font.glyph_id(c).0, 0, "{c}");
        }
    }

    #[test]
    fn numbers_stay_in_place_and_columns_line_up() {
        let mut sheet = sheet();
        let end = |sheet: &mut Sheet, text: &str| seen(sheet, 16.0, text).last().unwrap().place;
        assert_eq!(end(&mut sheet, "111.11 m"), end(&mut sheet, "888.88 m"));
        assert_eq!(end(&mut sheet, "\u{2007}8.88 m"), end(&mut sheet, "88.88 m"));
        assert_eq!(end(&mut sheet, "F1\tm"), end(&mut sheet, "Right button\tm"));
        assert_eq!(end(&mut sheet, "\tm"), end(&mut sheet, "W, S\tm"));
    }

    #[test]
    fn letters_have_smooth_edges_and_a_shadow_below_them() {
        let mut sheet = sheet();
        let both = sheet.lay_out(&[line(16.0, "Sg")]);
        assert_eq!(both.iter().map(|letter| letter.shadow).collect::<Vec<_>>(), [1, 1, 0, 0]);
        let grey = sheet.texels.iter().filter(|texel| (1..255).contains(&texel[0])).count();
        assert!(grey > 20, "{grey}");
        assert!(sheet.texels.iter().all(|texel| texel[0] < 128 || texel[1] > 0));
    }

    #[test]
    fn a_full_sheet_starts_again() {
        let mut sheet = sheet();
        let all: String = ('!'..='~').collect();
        for size in [12, 60, 70, 80, 89, 12] {
            assert_eq!(seen(&mut sheet, size as f32, &all).len(), 94, "{size}");
        }
        // Too large for any sheet, so nothing is shown and nothing breaks.
        assert!(seen(&mut sheet, 3000.0, "W").is_empty());
    }
}
