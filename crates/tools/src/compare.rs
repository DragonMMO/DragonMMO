//! Compares pictures, to show that a change left the game as it looked.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

use rayon::prelude::*;

use crate::picture;

/// Side of the squares that are compared, in pixels.
pub const BLOCK: usize = 8;
/// Change of a square, from 0 to 255, that the eye notices.
pub const SEEN: f32 = 5.0;

/// The mean colour of each square of a picture with four bytes for each pixel.
pub fn squares([width, height]: [usize; 2], pixels: &[u8]) -> Vec<[f32; 3]> {
    let across = width / BLOCK;
    (0..across * (height / BLOCK))
        .into_par_iter()
        .map(|i| {
            let mut sum = [0.0; 3];
            for y in 0..BLOCK {
                let from = ((i / across * BLOCK + y) * width + i % across * BLOCK) * 4;
                for pixel in pixels[from..from + BLOCK * 4].chunks(4) {
                    (0..3).for_each(|k| sum[k] += f32::from(pixel[k]));
                }
            }
            sum.map(|v| v / (BLOCK * BLOCK) as f32)
        })
        .collect()
}

/// Which share of the squares changed by more than the eye notices, how much at most, and all changes.
pub fn compare(old: &[[f32; 3]], new: &[[f32; 3]]) -> (f32, f32, Vec<f32>) {
    let changes: Vec<f32> = old.iter().zip(new).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)).collect();
    let seen = changes.iter().filter(|&&change| change > SEEN).count();
    (seen as f32 / changes.len() as f32, changes.iter().copied().fold(0.0, f32::max), changes)
}

/// The picture, dark where nothing changed, and red where the eye notices a change.
pub fn marked([width, height]: [usize; 2], pixels: &[u8], changes: &[f32]) -> Vec<u8> {
    let across = width / BLOCK;
    let change = |x: usize, y: usize| changes[(y / BLOCK).min(height / BLOCK - 1) * across + (x / BLOCK).min(across - 1)];
    (0..width * height * 4)
        .map(|k| {
            let change = change(k / 4 % width, k / 4 / width);
            if change > SEEN && k % 4 == 0 { 255 } else { pixels[k] / if change > SEEN { 1 } else { 3 } }
        })
        .collect()
}

/// Writes a picture without its fourth channel, which isn't always filled.
pub fn write(path: &Path, [width, height]: [usize; 2], pixels: &[u8]) -> io::Result<()> {
    let opaque: Vec<u8> = pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    picture::write(path, width, height, 4, &opaque)
}

/// Compares the pictures of a folder with those of the same name in another one. `marks` gets those that changed.
pub fn folders(old: &Path, new: &Path, marks: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let mut names: Vec<_> = std::fs::read_dir(old)?.map(|entry| Ok(entry?.file_name())).collect::<io::Result<_>>()?;
    names.retain(|name| Path::new(name).extension().is_some_and(|end| end == "png"));
    names.sort();
    println!("{:24} {:>12} {:>12} {:>14}   of 255, or % of the picture", "", "most, pixel", "most, square", "squares seen");
    let (mut worst, mut sum) = (0.0_f32, 0.0);
    for name in &names {
        let (size, before) = read(&old.join(name))?;
        let (other, after) = read(&new.join(name))?;
        if size != other {
            return Err(format!("{} has another size", name.display()).into());
        }
        let pixel = before.par_iter().zip(&after).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        let (seen, most, changes) = compare(&squares(size, &before), &squares(size, &after));
        println!("{:24} {pixel:12} {most:12.1} {:12.3} %", name.display().to_string(), seen * 100.0);
        (worst, sum) = (worst.max(seen), sum + seen);
        if let Some(marks) = marks.filter(|_| seen > 0.0) {
            write(&marks.join(name), size, &marked(size, &after, &changes))?;
        }
    }
    println!(
        "{} pictures, {:.4} % of the squares changed, at most {:.3} %",
        names.len(),
        sum / names.len().max(1) as f32 * 100.0,
        worst * 100.0
    );
    Ok(())
}

fn read(path: &Path) -> Result<([usize; 2], Vec<u8>), Box<dyn Error>> {
    let named = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let file = File::open(path).map_err(|error| named(&error))?;
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().map_err(|error| named(&error))?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("the picture is too large")?];
    let info = reader.next_frame(&mut pixels)?;
    if info.color_type != png::ColorType::Rgba {
        return Err(named(&"it needs four channels").into());
    }
    Ok(([info.width as usize, info.height as usize], pixels))
}
