//! Smooth letters, shapes and small pictures over the world.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, VariableFont, point};
use ab_glyph_rasterizer::Rasterizer;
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
    /// Whether it moves with something in the world. Then it doesn't snap to whole pixels, and is a little softer.
    pub moves: bool,
    pub text: String,
}

/// A flat shape on the screen, such as a symbol or the plate behind it. Text is always in front of it.
#[derive(Clone, Debug)]
pub struct Sign {
    /// Pixels from the left and from the top to the upper left corner of its square.
    pub at: [f32; 2],
    /// Pixels on each side of that.
    pub size: f32,
    pub color: [f32; 4],
    /// How much of it is there, from the bottom up, from 0 to 1.
    pub share: f32,
    /// Whether it has a soft shadow, as letters have.
    pub shadow: bool,
    /// Whether it moves with something in the world. See [`Line::moves`].
    pub moves: bool,
    /// Radians that it turns to the right around its middle. Each turn is drawn once and kept, so take few of them.
    pub turn: f32,
    /// Its outline as in an SVG picture, on a square of 100 units, with the commands M, L, C, Q and Z only. Pieces
    /// that run the other way round are holes.
    pub path: &'static str,
}

/// Font sizes between two columns.
pub const COLUMN: f32 = 7.5;

/// A space as wide as a digit, to line numbers up.
const DIGIT_SPACE: char = '\u{2007}';

/// From 300, light, to 900, black.
const WEIGHT: f32 = 450.0;

/// Texels of the sheet on each side.
const SIDE: usize = 1024;

/// One instance in the overlay pass. The kind and parameters match text.wgsl.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Letter {
    /// Left, top, width and height in pixels.
    place: [f32; 4],
    color: [f32; 4],
    /// Sheet position, ring thickness and fraction, or the two fill levels of a scale.
    from: [f32; 2],
    /// Mask, shadow, plate, picture, ring or scale.
    kind: u32,
    radius: f32,
}

/// A shape behind the signs and letters. Coordinates are left, top, width and height in screen pixels.
#[derive(Clone, Copy, Debug)]
pub struct Tile(Letter);

impl Tile {
    pub fn plate(place: [f32; 4], radius: f32, color: [f32; 4]) -> Self {
        Self(Letter { place, color, from: [0.0; 2], kind: 2, radius })
    }

    /// Column and row of the ability sheet, counting from zero.
    pub fn icon(place: [f32; 4], radius: f32, cell: [u8; 2], tint: [f32; 4]) -> Self {
        Self(Letter { place, color: tint, from: cell.map(f32::from), kind: 3, radius })
    }

    /// Clockwise from the top. Radius and thickness are measured in pixels.
    pub fn ring([x, y]: [f32; 2], radius: f32, thickness: f32, share: f32, color: [f32; 4]) -> Self {
        let place = [x - radius, y - radius, radius * 2.0, radius * 2.0];
        Self(Letter { place, color, from: [thickness, share.clamp(0.0, 1.0)], kind: 4, radius })
    }

    /// A gold-edged chevron. The part between the two fractions shows recent loss in amber.
    /// Neighbouring scales interlock by half their height.
    pub fn scale(place: [f32; 4], fill: f32, before: f32, color: [f32; 4]) -> Self {
        Self(Letter { place, color, from: [fill, before], kind: 5, radius: 0.0 })
    }
}

pub const LETTER: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Letter>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Uint32, 4 => Float32],
};

/// Where a letter is on the sheet, and where that belongs, seen from its place on the line.
#[derive(Clone, Copy)]
struct Cell {
    from: [usize; 2],
    size: [usize; 2],
    offset: [f32; 2],
}

/// What is on the sheet: a letter with its size and quarters of a pixel, or a sign with its size and turn.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Letter(GlyphId, u32, u8),
    Sign(&'static str, u32, u32),
}

/// The font, and everything drawn so far. Each size has its own drawings, so that all of it is always sharp.
struct Sheet {
    font: FontVec,
    /// What `ab_glyph` calls the size, for a font size of one pixel.
    scale: f32,
    /// Of the widest digit, for a font size of one pixel. All digits take this much, so numbers don't jitter.
    digit: f32,
    cells: HashMap<Key, Option<Cell>>,
    /// Two bytes for each texel, for the shape and for its shadow.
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
        let key = Key::Letter(id, size.to_bits(), quarter);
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
        let [wide, high] = [bounds.width(), bounds.height()].map(|side| side as usize);
        let draws = |set: &mut dyn FnMut(usize, usize, f32)| outline.draw(|x, y, cover| set(x as usize, y as usize, cover));
        self.put(key, [wide, high], soft, [bounds.min.x, bounds.min.y], draws)
    }

    /// Draws a sign, unless it is there already.
    fn sign(&mut self, path: &'static str, size: f32, turn: f32) -> Result<Option<Cell>, ()> {
        let key = Key::Sign(path, size.to_bits(), turn.to_bits());
        if let Some(&cell) = self.cells.get(&key) {
            return Ok(cell);
        }
        let side = size as usize;
        let mut shape = Rasterizer::new(side, side);
        trace(path, size, turn, &mut shape);
        let draws = |set: &mut dyn FnMut(usize, usize, f32)| shape.for_each_pixel_2d(|x, y, cover| set(x as usize, y as usize, cover));
        self.put(key, [side; 2], (size * 0.05).max(1.0), [0.0; 2], draws)
    }

    /// Finds room for something of so many pixels, and draws it there with its shadow. `Err` if the sheet is full.
    fn put(
        &mut self,
        key: Key,
        size: [usize; 2],
        soft: f32,
        offset: [f32; 2],
        draws: impl FnOnce(&mut dyn FnMut(usize, usize, f32)),
    ) -> Result<Option<Cell>, ()> {
        let edge = edge(soft);
        let [wide, high] = size.map(|side| side + 2 * edge);
        if self.next[0] + wide > SIDE {
            self.next = [0, self.next[1] + self.row];
            self.row = 0;
        }
        if wide > SIDE || self.next[1] + high > SIDE {
            return Err(());
        }
        let mut shape = vec![0.0; wide * high];
        draws(&mut |x, y, cover| shape[(y + edge) * wide + x + edge] = cover.min(1.0));
        let shadow = blur(&shape, wide, soft);
        let from = self.next;
        for (i, (shape, shadow)) in shape.iter().zip(&shadow).enumerate() {
            let at = (from[1] + i / wide) * SIDE + from[0] + i % wide;
            // More than the blur alone, so that thin strokes have a shadow too.
            self.texels[at] = [shape, &(shadow * 2.4).min(1.0)].map(|share| (share * 255.0).round() as u8);
        }
        self.next[0] += wide;
        self.row = self.row.max(high);
        self.changed = true;
        let cell = Some(Cell { from, size: [wide, high], offset: offset.map(|at| at - edge as f32) });
        self.cells.insert(key, cell);
        Ok(cell)
    }

    /// Pixels from the left end of a line without tabs to the right one.
    fn wide(&self, line: &Line) -> f32 {
        let font = self.font.as_scaled(PxScale::from(line.size * self.scale));
        let step = |c: char| if c.is_ascii_digit() || c == DIGIT_SPACE { self.digit * line.size } else { font.h_advance(font.glyph_id(c)) };
        line.text.chars().filter(|c| !c.is_control()).map(step).sum()
    }

    fn lay_out(&mut self, signs: &[Sign], lines: &[Line]) -> Vec<Letter> {
        self.try_lay_out(signs, lines).unwrap_or_else(|()| {
            // Old sizes may fill the sheet.
            self.clear();
            self.try_lay_out(signs, lines).unwrap_or_default()
        })
    }

    fn try_lay_out(&mut self, signs: &[Sign], lines: &[Line]) -> Result<Vec<Letter>, ()> {
        let mut all = Vec::new();
        for sign in signs {
            let size = sign.size.round().max(1.0);
            let Some(cell) = self.sign(sign.path, size, sign.turn)? else { continue };
            // Only whole rows of pixels are there or not.
            let gone = (size * (1.0 - sign.share.clamp(0.0, 1.0))).round();
            let cut = if gone > 0.0 { gone - cell.offset[1] } else { 0.0 };
            let [wide, high] = cell.size.map(|side| side as f32);
            let [left, top] = if sign.moves { sign.at } else { sign.at.map(f32::round) };
            let whole = Letter {
                place: [left + cell.offset[0], top + cell.offset[1] + cut, wide, high - cut],
                color: sign.color,
                from: [cell.from[0] as f32, cell.from[1] as f32 + cut],
                kind: 0,
                radius: 0.0,
            };
            if sign.shadow {
                all.push(Letter { color: [0.0, 0.0, 0.0, sign.color[3] * 0.6], kind: 1, ..whole });
            }
            all.push(whole);
        }
        for line in lines {
            let size = line.size;
            let scale = PxScale::from(size * self.scale);
            let digit = self.digit * size;
            let base = line.at[1] + size * 0.95;
            let base = if line.moves { base } else { base.round() };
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
                    let left = line.at[0] + x + (step - own) / 2.0;
                    let quarters = (left * 4.0).round();
                    let (left, quarter) = if line.moves { (left, 0) } else { ((quarters / 4.0).floor(), quarters.rem_euclid(4.0) as u8) };
                    if let Some(cell) = self.draw(id, size, quarter)? {
                        all.push(Letter {
                            place: [left + cell.offset[0], base + cell.offset[1], cell.size[0] as f32, cell.size[1] as f32],
                            color: line.color,
                            from: cell.from.map(|at| at as f32),
                            kind: 0,
                            radius: 0.0,
                        });
                    }
                    x += step;
                }
            }
            // All shadows come first, so that none falls on a letter next to it.
            // Dark letters stand on something light, where one would only smudge them.
            let light = line.color[..3].iter().copied().fold(0.0, f32::max);
            let dark = [0.0, 0.0, 0.0, line.color[3] * 0.85 * (light * 4.0).min(1.0)];
            let shadows: Vec<Letter> = all[first..].iter().map(|&letter| Letter { color: dark, kind: 1, ..letter }).collect();
            all.splice(first..first, shadows);
        }
        Ok(all)
    }
}

/// Pixels around a shape that its shadow needs.
fn edge(soft: f32) -> usize {
    (soft * 2.5).ceil() as usize
}

/// Draws the outline of a sign with so many pixels on each side. See [`Sign::path`].
fn trace(path: &str, size: f32, turn: f32, shape: &mut Rasterizer) {
    let (sin, cos) = turn.sin_cos();
    let (scale, half) = (size / 100.0, 0.5 * size);
    let mut numbers: Vec<f32> = Vec::new();
    let (mut command, mut start, mut at) = (' ', point(0.0, 0.0), point(0.0, 0.0));
    let words = path.split_whitespace().flat_map(|word| word.split_inclusive(|c: char| c.is_ascii_alphabetic()));
    // A command may stand right behind a number.
    let words = words.flat_map(|word| {
        let (number, command) = word.split_at(word.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len());
        [number, command]
    });
    for word in words.filter(|word| !word.is_empty()) {
        match word.parse::<f32>() {
            Ok(number) => numbers.push(number * scale),
            Err(_) => {
                command = word.chars().next().unwrap_or(' ');
                if command == 'Z' {
                    shape.draw_line(at, start);
                    at = start;
                }
                continue;
            }
        }
        let p = |i: usize| {
            let (x, y) = (numbers[i] - half, numbers[i + 1] - half);
            point(half + x * cos - y * sin, half + x * sin + y * cos)
        };
        match (command, numbers.len()) {
            ('M', 2) => (start, at) = (p(0), p(0)),
            ('L', 2) => {
                shape.draw_line(at, p(0));
                at = p(0);
            }
            ('Q', 4) => {
                shape.draw_quad(at, p(0), p(2));
                at = p(2);
            }
            ('C', 6) => {
                shape.draw_cubic(at, p(0), p(2), p(4));
                at = p(4);
            }
            _ => continue,
        }
        numbers.clear();
    }
}

/// Spreads each dot over its neighbours, in both directions.
fn blur(dots: &[f32], wide: usize, soft: f32) -> Vec<f32> {
    let reach = edge(soft) as isize;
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

/// Draws signs, and text with the font in the assets.
pub struct Letters {
    sheet: Sheet,
    pub texture: Texture,
    pub icons: Texture,
}

impl Letters {
    pub fn load(gpu: &Gpu, assets: &Path) -> io::Result<Self> {
        let path = assets.join("fonts/Rubik.ttf");
        let wrong = |error: String| io::Error::other(format!("{}: {error}", path.display()));
        let font = std::fs::read(&path).map_err(|error| wrong(error.to_string()))?;
        let sheet = Sheet::new(font).map_err(|error| wrong(error.to_string()))?;
        let texture = gpu.texture("letters", [SIDE as u32; 2], wgpu::TextureFormat::Rg8Unorm, wgpu::TextureUsages::COPY_DST);
        let file = std::fs::File::open(assets.join("ui/abilities.png"))?;
        let mut reader = png::Decoder::new(io::BufReader::new(file)).read_info().map_err(io::Error::other)?;
        let info = reader.info();
        if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight || info.size() != (1152, 192) {
            return Err(io::Error::other("ui/abilities.png must be a 1152 by 192 RGBA8 sheet"));
        }
        let size = [info.width, info.height];
        let mut bytes = vec![0; (size[0] * size[1] * 4) as usize];
        reader.next_frame(&mut bytes).map_err(io::Error::other)?;
        let icons = gpu.texture("abilities", size, wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureUsages::COPY_DST);
        gpu.upload(&icons.texture, 0, 0, size, &bytes);
        Ok(Self { sheet, texture, icons })
    }

    pub fn lay_out(&mut self, gpu: &Gpu, tiles: &[Tile], signs: &[Sign], lines: &[Line]) -> Vec<Letter> {
        let mut letters = self.sheet.lay_out(signs, lines);
        letters.splice(0..0, tiles.iter().map(|tile| tile.0));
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
        Line { at: [10.0, 20.0], size, color: [1.0; 4], middle: false, moves: false, text: text.into() }
    }

    /// The letters without their shadows.
    fn seen(sheet: &mut Sheet, size: f32, text: &str) -> Vec<Letter> {
        sheet.lay_out(&[], &[line(size, text)]).into_iter().filter(|letter| letter.kind == 0).collect()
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
        let both = sheet.lay_out(&[], &[line(16.0, "Sg")]);
        assert_eq!(both.iter().map(|letter| letter.kind).collect::<Vec<_>>(), [1, 1, 0, 0]);
        let grey = sheet.texels.iter().filter(|texel| (1..255).contains(&texel[0])).count();
        assert!(grey > 20, "{grey}");
        assert!(sheet.texels.iter().all(|texel| texel[0] < 128 || texel[1] > 0));
    }

    #[test]
    fn a_sign_has_holes_and_fills_from_the_bottom() {
        const FRAME: &str = "M0 0L100 0L100 100L0 100ZM25 25L25 75C25 75 75 75 75 75Q75 50 75 25Z";
        let mut sheet = sheet();
        let sign =
            |share: f32| Sign { at: [10.0, 20.0], size: 40.0, color: [1.0; 4], share, shadow: true, moves: false, turn: 0.0, path: FRAME };
        let both = sheet.lay_out(&[sign(1.0)], &[]);
        assert_eq!(both.iter().map(|part| part.kind).collect::<Vec<_>>(), [1, 0]);
        let [x, y] = both[1].from.map(|at| at as usize + edge(2.0));
        let cover = |right: usize, down: usize| sheet.texels[(y + down) * SIDE + x + right][0];
        assert_eq!([cover(0, 0), cover(5, 20), cover(20, 20), cover(39, 39)], [255, 255, 0, 255]);
        // The upper edge moves down, and the lower one stays.
        let half = sheet.lay_out(&[sign(0.5)], &[])[1];
        assert_eq!(half.place[1], 40.0);
        assert_eq!(half.place[1] + half.place[3], both[1].place[1] + both[1].place[3]);
        assert_eq!(half.from[1] as usize, y + 20);
    }

    #[test]
    fn what_moves_with_the_world_does_not_snap_to_pixels() {
        let mut sheet = sheet();
        let mut left = |moves: bool, x: f32| {
            let sign =
                Sign { at: [x, 20.0], size: 20.0, color: [1.0; 4], share: 1.0, shadow: false, moves, turn: 0.0, path: "M0 0L99 0L99 99Z" };
            let line = Line { at: [x, 20.0], moves, ..line(16.0, "E") };
            sheet.lay_out(&[sign], &[line]).into_iter().filter(|part| part.kind == 0).map(|part| part.place[0]).collect::<Vec<_>>()
        };
        let (still, moved) = (left(true, 10.0), left(true, 10.4));
        assert!(still.iter().zip(&moved).all(|(a, b)| (b - a - 0.4).abs() < 1e-4), "{still:?} {moved:?}");
        assert!(left(false, 10.4).iter().all(|x| x.fract() == 0.0));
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
