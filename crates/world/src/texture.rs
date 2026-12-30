//! Compressed textures with all their smaller versions, in the form that graphics cards read.

use std::fs;
use std::io;
use std::path::Path;

const SIGNATURE: [u8; 8] = *b"HGTEX\0\0\x01";
const HEADER_LEN: usize = SIGNATURE.len() + 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// BC7 with colours in sRGB.
    Color,
    /// BC7 with any other values.
    Data,
    /// BC5: the first two axes of a normal map. The third follows from them.
    Normal,
}

/// A texture in blocks of 4 × 4 pixels, each 16 bytes.
#[derive(Clone, Debug)]
pub struct Packed {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    /// The largest version first, down to a single pixel.
    pub blocks: Vec<u8>,
}

impl Packed {
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let named = |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
        Self::read(fs::read(path).map_err(named)?).map_err(named)
    }

    fn read(mut bytes: Vec<u8>) -> io::Result<Self> {
        let damaged = || io::Error::new(io::ErrorKind::InvalidData, "damaged texture");
        if bytes.len() < HEADER_LEN || !bytes.starts_with(&SIGNATURE) {
            return Err(damaged());
        }
        let number = |i: usize| {
            let at = SIGNATURE.len() + i * 4;
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let format = match number(0) {
            0 => Format::Color,
            1 => Format::Data,
            2 => Format::Normal,
            _ => return Err(damaged()),
        };
        let (width, height) = (number(1), number(2));
        if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) {
            return Err(damaged());
        }
        bytes.drain(..HEADER_LEN);
        if bytes.len() != size(width, height) {
            return Err(damaged());
        }
        Ok(Self { format, width, height, blocks: bytes })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = SIGNATURE.to_vec();
        for number in [self.format as u32, self.width, self.height] {
            bytes.extend(number.to_le_bytes());
        }
        bytes.extend_from_slice(&self.blocks);
        bytes
    }
}

/// The sides of every version, from the largest to a single pixel.
pub fn versions(width: u32, height: u32) -> impl Iterator<Item = (u32, u32)> {
    let count = width.max(height).ilog2() + 1;
    (0..count).map(move |i| ((width >> i).max(1), (height >> i).max(1)))
}

/// The bytes of a texture with these sides and all its smaller versions.
pub fn size(width: u32, height: u32) -> usize {
    versions(width, height).map(|(width, height)| width.div_ceil(4) as usize * height.div_ceil(4) as usize * 16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_must_match() {
        let mut file = SIGNATURE.to_vec();
        for number in [2u32, 8, 4] {
            file.extend(number.to_le_bytes());
        }
        // Two blocks, and then one for each smaller version.
        file.extend([0; 16 * 5]);
        let packed = Packed::read(file.clone()).unwrap();
        assert_eq!(packed.format, Format::Normal);
        assert_eq!(packed.to_bytes(), file);
        file.pop();
        assert!(Packed::read(file).is_err());
    }
}
