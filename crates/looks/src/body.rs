//! The shape of one dragon: the corners of the model, moved by all shapes that its traits ask for, with its own horns and spines.
//! That takes a few milliseconds, so it happens when a dragon appears or grows, and not for each picture.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use world::model::{pack_normal, unpack_normal};
use world::skin::{Shape, Skin, Varied};

use crate::pieces::{self, Line};
use crate::{Trait, Values, shape_of};

/// One corner, as the graphics card reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Point {
    pub position: [f32; 3],
    /// See [`world::model::unpack_normal`].
    pub normal: [i16; 2],
}

/// What motion needs to know about the shape of a dragon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figure {
    /// Where its joints start, compared with those of the male in the model, all of them at rest. The same if there are
    /// none.
    pub joints: Vec<Vec3>,
    /// How much of each other way it has to fold its wings: tucked, raised and draped. What is missing to 1 is the usual one.
    pub fold: [f32; 3],
}

/// The model with everything that is needed to give it another shape.
pub struct Tailor {
    male: Vec<Point>,
    female: Vec<Shape>,
    young: Vec<Shape>,
    /// How far the joints of a female and of a hatchling are from those of a male.
    joints: Vec<[Vec3; 2]>,
    triangles: Vec<[u32; 3]>,
    /// Corners in the same place have the same number there, and share a normal.
    places: Vec<u32>,
    count: usize,
    /// The normals that the triangles of the male give each place.
    plain: Vec<Vec3>,
    varied: Varied,
    shapes: Vec<(Trait, usize)>,
    lines: Vec<[Line; 2]>,
}

impl Tailor {
    /// `skin` is the model of a dragon. Says what is wrong if one can't vary it.
    pub fn new(skin: &Skin) -> Result<Self, String> {
        let varied = skin.varied.clone().ok_or("this model has no shapes for traits")?;
        let named: HashMap<String, Trait> = Trait::ALL.iter().map(|&which| (shape_of(which), which)).collect();
        let mut shapes = Vec::new();
        for (i, shape) in varied.shapes.iter().enumerate() {
            shapes.push((*named.get(&shape.name).ok_or_else(|| format!("no trait belongs to the shape {}", shape.name))?, i));
        }
        let mut known = HashMap::new();
        let mut grown: HashMap<u32, (u16, u8, u8)> = HashMap::new();
        for grain in &varied.grain {
            grown.insert(grain.corner, (grain.piece, grain.ring, grain.around));
        }
        let mut count = 0;
        let mut places = Vec::with_capacity(skin.corners.len());
        for (i, corner) in skin.corners.iter().enumerate() {
            // Pieces that a male doesn't have are a single point there.
            let key = match grown.get(&(i as u32)) {
                Some(&(piece, ring, around)) => [u32::MAX, u32::from(piece), u32::from(ring) << 8 | u32::from(around)],
                None => corner.position.map(|x| (x + 0.0).to_bits()),
            };
            places.push(*known.entry(key).or_insert_with(|| {
                count += 1;
                count - 1
            }));
        }
        let first = skin.materials.len().max(1);
        let triangles = skin.parts.iter().take(first).flat_map(|part| {
            let own = &skin.indices[part.first as usize..][..part.count as usize];
            own.as_chunks::<3>().0.iter().copied()
        });
        let line = |points: &Vec<[f32; 4]>| pieces::smooth(points);
        let mut tailor = Self {
            male: skin.corners.iter().map(|corner| Point { position: corner.position, normal: corner.normal }).collect(),
            female: skin.female.clone(),
            young: skin.young.clone(),
            joints: skin.bones.iter().map(|bone| [bone.female - bone.at, bone.young - bone.at]).collect(),
            triangles: triangles.collect(),
            places,
            count: count as usize,
            plain: Vec::new(),
            shapes,
            lines: varied.pieces.iter().map(|piece| [line(&piece.male), line(&piece.female)]).collect(),
            varied,
        };
        let male: Vec<Vec3> = tailor.male.iter().map(|point| point.position.into()).collect();
        tailor.plain = tailor.normals(&male);
        Ok(tailor)
    }

    /// The normal of each place, from the triangles around it.
    fn normals(&self, at: &[Vec3]) -> Vec<Vec3> {
        let mut normals = vec![Vec3::ZERO; self.count];
        for triangle in &self.triangles {
            let [a, b, c] = triangle.map(|i| at[i as usize]);
            let (ab, bc, ca) = ((b - a).normalize_or_zero(), (c - b).normalize_or_zero(), (a - c).normalize_or_zero());
            let Some(normal) = (b - a).cross(c - a).try_normalize() else { continue };
            // Wider corners count more, so it doesn't matter how a surface is cut into triangles.
            for (i, way) in triangle.iter().zip([-ab.dot(ca), -bc.dot(ab), -ca.dot(bc)]) {
                normals[self.places[*i as usize] as usize] += normal * way.clamp(-1.0, 1.0).acos();
            }
        }
        normals.iter_mut().for_each(|normal| *normal = normal.normalize_or_zero());
        normals
    }

    /// How much of each shape a dragon has that is `young`, from 0 for an adult to 1 for a hatchling.
    fn shares<'a>(&'a self, v: &'a Values, young: f32) -> impl Iterator<Item = (usize, f32)> + 'a {
        let share = move |&(which, i): &(Trait, usize)| (i, v[which] * (1.0 - young + young * self.varied.shapes[i].young));
        self.shapes.iter().map(share).filter(|(_, much)| much.abs() > 1e-4)
    }

    /// Where its joints are.
    pub fn figure(&self, v: &Values, young: f32) -> Figure {
        let female = v[Trait::Female] * (1.0 - young);
        let mut joints: Vec<Vec3> = self.joints.iter().map(|&[hers, small]| hers * female + small * young).collect();
        for (i, much) in self.shares(v, young) {
            joints.iter_mut().zip(&self.varied.shapes[i].joints).for_each(|(joint, by)| *joint += *by * much);
        }
        let fold = [Trait::TuckedWings, Trait::RaisedWings, Trait::DrapedWings].map(|which| v[which].max(0.0));
        let all = fold.iter().sum::<f32>().max(1.0);
        Figure { joints, fold: fold.map(|much| much / all) }
    }

    /// Its corners at rest, scaled to the size of an adult.
    pub fn points(&self, v: &Values, young: f32) -> Vec<Point> {
        let female = v[Trait::Female];
        let mut at: Vec<Vec3> = (self.male.iter().zip(&self.female).zip(&self.young))
            .map(|((male, hers), small)| {
                let grown = Vec3::from(male.position).lerp(hers.position.into(), female);
                grown.lerp(small.position.into(), young)
            })
            .collect();
        let mut anchors = vec![[Vec3::ZERO; 2]; self.varied.pieces.len()];
        for &(which, i) in &self.shapes {
            let (shape, much) = (&self.varied.shapes[i], v[which]);
            if much.abs() < 1e-4 {
                continue;
            }
            let own = much * (1.0 - young + young * shape.young);
            for by in &self.varied.moves[shape.first as usize..][..shape.count as usize] {
                at[by.corner as usize] += Vec3::from(by.by) * own;
            }
            for (anchor, by) in anchors.iter_mut().zip(&shape.anchors) {
                anchor[0] += *by * much;
                anchor[1] += *by * much * shape.young;
            }
        }

        let flip = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
        let tubes: Vec<Vec<Vec3>> = (self.varied.pieces.iter().zip(&self.lines).zip(&anchors))
            .map(|((piece, [male, hers]), anchor)| {
                let moved = if piece.mirror { flip(anchor[0]) } else { anchor[0] };
                let line: Line = male.iter().zip(hers).map(|(a, b)| (a.0.lerp(b.0, female) + moved, a.1 + (b.1 - a.1) * female)).collect();
                let mut tube = match pieces::grow(piece, &line, v) {
                    Some(line) => pieces::tube(piece, &line, pieces::aspect(piece, v)),
                    // Nothing but a point below the skin.
                    None => vec![line[0].0; (piece.around * (piece.rings + 1)) as usize],
                };
                if piece.mirror {
                    tube.iter_mut().for_each(|p| *p = flip(*p));
                }
                tube
            })
            .collect();
        for grain in &self.varied.grain {
            let (piece, i) = (usize::from(grain.piece), grain.corner as usize);
            let around = self.varied.pieces[piece].around as usize;
            let grown = tubes[piece][usize::from(grain.ring) * around + usize::from(grain.around)];
            // The young have buds, wherever their skin is.
            at[i] = grown.lerp(Vec3::from(self.young[i].position) + anchors[piece][1], young);
        }

        // The normals of the model are smoother than its triangles. So only what changes counts.
        let normals = self.normals(&at);
        let grows = (young > 0.0).then(|| {
            let plain: Vec<Vec3> = self
                .male
                .iter()
                .zip(&self.young)
                .map(|(male, small)| Vec3::from(male.position).lerp(small.position.into(), young))
                .collect();
            self.normals(&plain)
        });
        let plain = grows.as_ref().unwrap_or(&self.plain);
        let corners = at.iter().zip(&self.places).zip(self.male.iter().zip(&self.young));
        corners
            .map(|((at, &place), (male, small))| {
                let own = unpack_normal(male.normal).lerp(unpack_normal(small.normal), young);
                let normal = own + normals[place as usize] - plain[place as usize];
                Point { position: at.to_array(), normal: pack_normal(normal.normalize_or(normals[place as usize])) }
            })
            .collect()
    }
}
