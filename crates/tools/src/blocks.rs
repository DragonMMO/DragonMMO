//! Packs pictures into blocks of 4 × 4 pixels, which graphics cards read directly.

use rayon::prelude::*;
use world::texture::{Format, Packed, versions};

/// Four numbers from 0 to 255 for each pixel. Colours are linear here, and any others as they are.
#[derive(Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 4]>,
}

pub fn to_linear(x: f32) -> f32 {
    let x = x / 255.0;
    255.0 * if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

fn to_srgb(x: f32) -> f32 {
    let x = (x / 255.0).clamp(0.0, 1.0);
    255.0 * if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

impl Picture {
    /// The same at half the size.
    pub fn half(&self, format: Format) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let pixels = (0..width * height).into_par_iter().map(|i| {
            let (x, y) = (i % width * 2, i / width * 2);
            let mut sum = [0.0; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let pixel = self.pixels[(y + dy).min(self.height - 1) * self.width + (x + dx).min(self.width - 1)];
                for (sum, value) in sum.iter_mut().zip(pixel) {
                    *sum += value * 0.25;
                }
            }
            if format == Format::Normal {
                let v = [0, 1, 2].map(|i| sum[i] - 127.5);
                let long = v.iter().map(|v| v * v).sum::<f32>().sqrt().max(1.0) / 127.5;
                sum = [v[0] / long + 127.5, v[1] / long + 127.5, v[2] / long + 127.5, 255.0];
            }
            sum
        });
        Self { width, height, pixels: pixels.collect() }
    }

    /// Packs it and all its smaller versions.
    pub fn pack(self, format: Format) -> Packed {
        let (width, height) = (self.width as u32, self.height as u32);
        let mut blocks = Vec::new();
        let mut now = self;
        for (w, h) in versions(width, height) {
            if (now.width, now.height) != (w as usize, h as usize) {
                now = now.half(format);
            }
            let (across, down) = (now.width.div_ceil(4), now.height.div_ceil(4));
            blocks.par_extend((0..across * down).into_par_iter().flat_map_iter(|block| {
                let pixels = std::array::from_fn(|i| {
                    let x = (block % across * 4 + i % 4).min(now.width - 1);
                    let y = (block / across * 4 + i / 4).min(now.height - 1);
                    let [r, g, b, a] = now.pixels[y * now.width + x];
                    if format == Format::Color { [to_srgb(r), to_srgb(g), to_srgb(b), a] } else { [r, g, b, a] }
                });
                match format {
                    Format::Normal => two(&pixels),
                    Format::Color | Format::Data => four(&pixels),
                }
            }));
        }
        Packed { format, width, height, blocks }
    }
}

/// BC5: red and green on their own, each with 8 steps between two ends.
fn two(pixels: &[[f32; 4]; 16]) -> [u8; 16] {
    let mut bytes = [0; 16];
    for channel in 0..2 {
        let values = pixels.map(|pixel| pixel[channel]);
        let high = values.iter().fold(0.0f32, |a, &b| a.max(b)).round();
        let low = values.iter().fold(255.0f32, |a, &b| a.min(b)).round();
        let mut bits = 0u64;
        if high > low {
            for (i, value) in values.iter().enumerate() {
                // Step 0 is the high end, 7 the low one, and their numbers are 0, 2 to 7, and 1.
                let step = ((high - value) / (high - low) * 7.0).round().clamp(0.0, 7.0) as u64;
                let number = [0, 2, 3, 4, 5, 6, 7, 1][step as usize];
                bits |= number << (i * 3);
            }
        }
        bytes[channel * 8] = high as u8;
        bytes[channel * 8 + 1] = low as u8;
        bytes[channel * 8 + 2..channel * 8 + 8].copy_from_slice(&bits.to_le_bytes()[..6]);
    }
    bytes
}

const WEIGHTS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// BC7 in its mode 6: one line through all four channels, with 16 steps.
fn four(pixels: &[[f32; 4]; 16]) -> [u8; 16] {
    let middle: [f32; 4] = std::array::from_fn(|c| pixels.iter().map(|pixel| pixel[c]).sum::<f32>() / 16.0);
    let away = pixels.map(|pixel| std::array::from_fn(|c| pixel[c] - middle[c]));
    // The way in which the pixels differ most.
    let mut way = away.iter().fold([1.0f32, 1.0, 1.0, 0.0], |best, &v| if dot(v, v) > dot(best, best) { v } else { best });
    for _ in 0..6 {
        let mut next = [0.0; 4];
        for v in &away {
            let much = dot(*v, way);
            for (next, v) in next.iter_mut().zip(v) {
                *next += v * much;
            }
        }
        let long = dot(next, next).sqrt();
        if long < 1e-6 {
            break;
        }
        way = next.map(|x| x / long);
    }
    let along = away.map(|v| dot(v, way) / dot(way, way).max(1e-9));
    let (low, high) = along.iter().fold((0.0f32, 0.0f32), |(low, high), &t| (low.min(t), high.max(t)));
    let mut ends = [low, high].map(|t| std::array::from_fn(|c| middle[c] + way[c] * t));
    let mut best = (f32::MAX, [[0u32; 4]; 2], [0u32; 2], [0usize; 16]);
    for _ in 0..3 {
        let (whole, last) = {
            let [a, b] = ends.map(rounded);
            ([a.0, b.0], [a.1, b.1])
        };
        let real = [0, 1].map(|e| whole[e].map(|v| (v << 1 | last[e]) as f32));
        let steps: [[f32; 4]; 16] = std::array::from_fn(|i| {
            let t = WEIGHTS[i] as f32 / 64.0;
            std::array::from_fn(|c| real[0][c] + (real[1][c] - real[0][c]) * t)
        });
        let mut wrong = 0.0;
        let which = pixels.map(|pixel| {
            let far = |step: &[f32; 4]| {
                let d: [f32; 4] = std::array::from_fn(|c| step[c] - pixel[c]);
                dot(d, d)
            };
            let (i, error) = steps.iter().map(far).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).expect("16 steps");
            wrong += error;
            i
        });
        if wrong < best.0 {
            best = (wrong, whole, last, which);
        }
        // The ends that fit best to the chosen steps.
        let (mut aa, mut ab, mut bb) = (0.0, 0.0, 0.0);
        let (mut a, mut b) = ([0.0; 4], [0.0; 4]);
        for (pixel, &i) in pixels.iter().zip(&which) {
            let t = WEIGHTS[i] as f32 / 64.0;
            (aa, ab, bb) = (aa + (1.0 - t) * (1.0 - t), ab + t * (1.0 - t), bb + t * t);
            for c in 0..4 {
                a[c] += pixel[c] * (1.0 - t);
                b[c] += pixel[c] * t;
            }
        }
        let whole = aa * bb - ab * ab;
        if whole.abs() < 1e-4 {
            break;
        }
        ends = [std::array::from_fn(|c| (a[c] * bb - b[c] * ab) / whole), std::array::from_fn(|c| (b[c] * aa - a[c] * ab) / whole)];
    }
    let (_, mut ends, mut last, mut which) = best;
    // The first step has only 3 bits, so it has to be in the first half.
    if which[0] >= 8 {
        ends.swap(0, 1);
        last.swap(0, 1);
        which = which.map(|i| 15 - i);
    }
    let mut bits = 1u128 << 6;
    let mut at = 7;
    let mut put = |value: u32, count: u32| {
        bits |= u128::from(value) << at;
        at += count;
    };
    for c in 0..4 {
        put(ends[0][c], 7);
        put(ends[1][c], 7);
    }
    put(last[0], 1);
    put(last[1], 1);
    for (i, step) in which.into_iter().enumerate() {
        put(step as u32, if i == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}

/// Seven bits for each channel, and one last bit that they share.
fn rounded(end: [f32; 4]) -> ([u32; 4], u32) {
    let with = |last: u32| {
        let whole = end.map(|x| ((x - last as f32) / 2.0).round().clamp(0.0, 127.0) as u32);
        let error: f32 = (0..4).map(|c| ((whole[c] << 1 | last) as f32 - end[c]).powi(2)).sum();
        (error, (whole, last))
    };
    let (zero, one) = (with(0), with(1));
    if zero.0 < one.0 { zero.1 } else { one.1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a block of `four` again.
    fn read(block: [u8; 16]) -> [[f32; 4]; 16] {
        let bits = u128::from_le_bytes(block);
        assert_eq!(bits & 0x7f, 0x40);
        let get = |at: u32, count: u32| (bits >> at) as u32 & ((1 << count) - 1);
        let end = |e: u32| -> [u32; 4] { std::array::from_fn(|c| get(7 + (c as u32 * 2 + e) * 7, 7) << 1 | get(63 + e, 1)) };
        let (a, b) = (end(0), end(1));
        std::array::from_fn(|i| {
            let step = if i == 0 { get(65, 3) } else { get(64 + i as u32 * 4, 4) };
            let w = WEIGHTS[step as usize];
            std::array::from_fn(|c| (((64 - w) * a[c] + w * b[c] + 32) >> 6) as f32)
        })
    }

    #[test]
    fn colours_survive_packing() {
        // A slope from one colour to another, and one flat colour.
        let slope: [[f32; 4]; 16] = std::array::from_fn(|i| {
            let t = i as f32 / 15.0;
            [200.0 - 150.0 * t, 40.0 + 60.0 * t, 30.0, 255.0]
        });
        for pixels in [slope, [[13.0, 77.0, 200.0, 255.0]; 16]] {
            for (a, b) in pixels.iter().zip(read(four(&pixels))) {
                for c in 0..4 {
                    assert!((a[c] - b[c]).abs() < 6.0, "{a:?} {b:?}");
                }
            }
        }
    }
}
