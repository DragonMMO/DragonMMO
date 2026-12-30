//! Trees, rocks and small plants. A file starts with a short description, and raw arrays follow,
//! so even large ones load at once.

use std::fs;
use std::io::{self, BufReader, Read};
use std::path::Path;

use bytemuck::{AnyBitPattern, NoUninit, Pod, Zeroable};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

const SIGNATURE: [u8; 8] = *b"HGMODEL\x01";

/// Something to draw, in one or more variants.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub variants: Vec<Variant>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Variant {
    /// How common it is, compared with the others.
    pub weight: f32,
    /// Variants of the same group grow near each other.
    pub group: u32,
    /// The same thing with less and less detail, finest first.
    pub levels: Vec<Level>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Level {
    pub pieces: Vec<Piece>,
}

/// A mesh and where it goes in its model.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Piece {
    pub mesh: u32,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: f32,
}

/// The order is part of the file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Solid,
    /// Thin, and light shines through it.
    Leaf,
    /// Bare rock, on which moss grows where it faces up.
    Rock,
}

/// Textures are file names in the folder of textures.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub kind: Kind,
    /// Multiplies the colour texture, or is the colour if there is none.
    pub tint: Vec3,
    pub color: Option<String>,
    pub normal: Option<String>,
    /// Occlusion in red, roughness in green, and for leaves the thickness in blue.
    pub surface: Option<String>,
    /// Distances to the edges of leaves: 0.5 is the edge, and more is inside.
    pub mask: Option<String>,
    pub roughness: f32,
    /// How much light shines through a leaf.
    pub transmission: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub parts: Vec<Part>,
}

/// The part of a mesh with one material.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub material: u32,
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
}

/// A corner, as the graphics card reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 3],
    /// See [`unpack_normal`].
    pub normal: [i16; 2],
    pub uv: [f32; 2],
}

/// Stores a direction as a point on an unfolded octahedron.
pub fn pack_normal(n: Vec3) -> [i16; 2] {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-12);
    let folded = if n.z >= 0.0 { [n.x, n.y] } else { [(1.0 - n.y.abs()) * 1f32.copysign(n.x), (1.0 - n.x.abs()) * 1f32.copysign(n.y)] };
    folded.map(|x| (x * 32767.0).round() as i16)
}

/// The direction that [`pack_normal`] stored.
pub fn unpack_normal(packed: [i16; 2]) -> Vec3 {
    let [x, y] = packed.map(|x| f32::from(x) / 32767.0);
    let z = 1.0 - x.abs() - y.abs();
    let folded =
        if z >= 0.0 { Vec3::new(x, y, z) } else { Vec3::new((1.0 - y.abs()) * 1f32.copysign(x), (1.0 - x.abs()) * 1f32.copysign(y), z) };
    folded.normalize_or(Vec3::Y)
}

/// The description at the start of a file. Arrays follow it in the same order.
#[derive(Serialize, Deserialize)]
struct Header {
    materials: Vec<Material>,
    meshes: Vec<Vec<PartSize>>,
    variants: Vec<Variant>,
}

#[derive(Serialize, Deserialize)]
struct PartSize {
    material: u32,
    vertices: u32,
    triangles: u32,
    /// Opacity of triangles for ray tracing, as level and length of each. We skip these.
    cutouts: Vec<(u32, u32)>,
    has_cutouts: bool,
}

impl Model {
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let file = fs::File::open(path).map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
        let size = file.metadata()?.len();
        Self::read(BufReader::with_capacity(1 << 16, file).take(size))
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
    }

    fn read(mut bytes: io::Take<impl Read>) -> io::Result<Self> {
        if take::<u8>(&mut bytes, SIGNATURE.len())? != SIGNATURE {
            return Err(damaged("not a model file"));
        }
        let length = take::<u32>(&mut bytes, 1)?[0];
        let header: Header =
            postcard::from_bytes(&take::<u8>(&mut bytes, length as usize)?).map_err(|error| damaged(&error.to_string()))?;
        let mut meshes = Vec::with_capacity(header.meshes.len());
        for sizes in header.meshes {
            let mut mesh = Mesh::default();
            for size in sizes {
                let part = Part {
                    material: size.material,
                    vertices: take(&mut bytes, size.vertices as usize)?,
                    triangles: take(&mut bytes, size.triangles as usize)?,
                };
                let which = if size.has_cutouts { size.triangles as u64 * 4 } else { 0 };
                let skip = which + size.cutouts.iter().map(|&(_, n)| u64::from(n)).sum::<u64>();
                if io::copy(&mut (&mut bytes).take(skip), &mut io::sink())? != skip {
                    return Err(damaged("too short"));
                }
                if part.triangles.iter().flatten().any(|&i| i >= size.vertices) || size.material as usize >= header.materials.len() {
                    return Err(damaged("an index is out of range"));
                }
                mesh.parts.push(part);
            }
            meshes.push(mesh);
        }
        let mut pieces = (header.variants.iter()).flat_map(|variant| &variant.levels).flat_map(|level| &level.pieces);
        if bytes.limit() != 0 || pieces.any(|piece| piece.mesh as usize >= meshes.len()) {
            return Err(damaged("its parts do not add up"));
        }
        Ok(Self { materials: header.materials, meshes, variants: header.variants })
    }

    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let sizes = |mesh: &Mesh| {
            let size = |part: &Part| PartSize {
                material: part.material,
                vertices: part.vertices.len() as u32,
                triangles: part.triangles.len() as u32,
                cutouts: Vec::new(),
                has_cutouts: false,
            };
            mesh.parts.iter().map(size).collect()
        };
        let header =
            Header { materials: self.materials.clone(), meshes: self.meshes.iter().map(sizes).collect(), variants: self.variants.clone() };
        let header = postcard::to_allocvec(&header).map_err(|error| damaged(&error.to_string()))?;
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend(header);
        for part in self.meshes.iter().flat_map(|mesh| &mesh.parts) {
            bytes.extend_from_slice(bytemuck::cast_slice(&part.vertices));
            bytes.extend_from_slice(bytemuck::cast_slice(&part.triangles));
        }
        fs::write(path, bytes)
    }

    /// Triangles that one level draws.
    pub fn triangles(&self, level: &Level) -> usize {
        (level.pieces.iter()).flat_map(|piece| &self.meshes[piece.mesh as usize].parts).map(|part| part.triangles.len()).sum()
    }
}

fn damaged(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Checks the remaining length before allocating, even for a damaged header.
fn take<T: NoUninit + AnyBitPattern>(bytes: &mut io::Take<impl Read>, count: usize) -> io::Result<Vec<T>> {
    let size = count.checked_mul(size_of::<T>());
    if size.is_none_or(|size| size as u64 > bytes.limit()) {
        return Err(damaged("too short"));
    }
    let mut values = bytemuck::allocation::zeroed_vec(count);
    bytes.read_exact(bytemuck::cast_slice_mut(&mut values))?;
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normals_survive_packing() {
        for x in -3..=3 {
            for y in -3..=3 {
                for z in [-2.0, -0.3, 0.1, 1.0] {
                    let n = Vec3::new(x as f32, y as f32, z).normalize();
                    assert!(unpack_normal(pack_normal(n)).distance(n) < 1e-3, "{n}");
                }
            }
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        for bytes in [&b"something else"[..], b"HGMODEL\x01\xff\xff\xff\xff", b"HG"] {
            assert!(Model::read(bytes.take(bytes.len() as u64)).is_err());
        }
    }
}
