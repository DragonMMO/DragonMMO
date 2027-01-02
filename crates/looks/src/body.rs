//! The shape of one dragon: the corners of the model, moved by all shapes that its traits ask for, with its own horns and spines.
//! That takes a few milliseconds, so it happens when a dragon appears or grows, and not for each picture.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3, Vec3A};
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
    /// How far the skin of each finger of the right wing reaches from its last joint, at rest. 0 is as far as usual.
    pub tips: [Vec3; 4],
    /// How far its skin reaches below each joint of the tail, at rest.
    pub below: [f32; 10],
    /// How it holds itself.
    pub bearing: Bearing,
}

/// How a dragon holds itself while nothing else needs its neck, its tail or its wings. All 0 is the usual way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bearing {
    /// How high the neck is held, how far it is bent like an S, and how high the nose points.
    pub neck: f32,
    pub arch: f32,
    pub head: f32,
    /// How high the tail is held, and how far its end curls up.
    pub tail: f32,
    pub curl: f32,
    /// How much of each other way it has to fold its wings: tucked, raised, draped, arched, flat and low. What is missing to
    /// 1 is the usual one.
    pub fold: [f32; 6],
    /// How far closed wings are turned up behind and away from the flanks, and how far their fingers stay apart.
    pub high: f32,
    pub out: f32,
    pub open: f32,
}

impl Bearing {
    pub const USUAL: Self = Self { neck: 0.0, arch: 0.0, head: 0.0, tail: 0.0, curl: 0.0, fold: [0.0; 6], high: 0.0, out: 0.0, open: 0.0 };
}

/// The model with everything that is needed to give it another shape.
pub struct Tailor {
    male: Vec<Point>,
    female: Vec<Shape>,
    young: Vec<Shape>,
    /// How far the joints of a female and of a hatchling are from those of a male.
    joints: Vec<[Vec3; 2]>,
    /// Where the joints of the male are.
    rest: Vec<Vec3>,
    /// The last joint of each finger of the right wing in the male, with its number, and the corner at the tip of that finger.
    fingers: [(usize, Vec3, u32); 4],
    /// The same for all joints of the tail, with all corners that hang on them.
    tail: [(usize, Vec3, Vec<u32>); 10],
    triangles: Vec<[u32; 3]>,
    /// Corners in the same place have the same number there, and share a normal.
    places: Vec<u32>,
    count: usize,
    /// The normals that the triangles of the male give each place.
    plain: Vec<Vec3>,
    varied: Varied,
    shapes: Vec<(Trait, usize)>,
    lines: Vec<[Line; 2]>,
    rims: Vec<Rim>,
    teeth: Vec<Tooth>,
    jaw: usize,
}

/// A tooth, which traits make longer, and the other jaw slimmer.
struct Tooth {
    /// Its corners, with those around its root first, and the one at its tip.
    corners: Vec<u32>,
    root: usize,
    tip: u32,
    lower: bool,
    /// How much it may fill of the way from its root through the other jaw, along each of its sides and its middle.
    reach: Vec<f32>,
    /// Triangles of the other jaw that it may reach.
    other: Vec<[u32; 3]>,
}

/// Radians from the open mouth of the model at rest to a closed one.
pub const SHUT: f32 = 0.20;
/// A tooth fills at most this share of the way from its root through the other jaw, if it doesn't fill more in the model.
const REACH: f32 = 0.8;

/// Where a horn or a spine grows out of the skin.
struct Rim {
    /// Its corners around its root.
    corners: Vec<u32>,
    /// Triangles of the skin there.
    skin: Vec<[u32; 3]>,
}

/// Metres that a rim is below the skin at least, in each round.
const DEEP: [f32; 4] = [0.015, 0.01, 0.006, 0.004];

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
        let joint = |name: String| {
            let bone = skin.bones.iter().position(|bone| bone.name == name).unwrap_or_default();
            let hang = |corner: &u32| usize::from(skin.corners[*corner as usize].bones[0]) == bone;
            (bone, skin.bones[bone].at, (0..skin.corners.len() as u32).filter(hang).collect::<Vec<u32>>())
        };
        // In narrow wings, some of the skin beside a finger reaches farther than its tip, so this looks at the male.
        let finger = |i: usize| {
            let (bone, at, corners) = joint(format!("wing_f{}_03.R", i + 1));
            let far = |corner: &u32| Vec3::from(skin.corners[*corner as usize].position).distance_squared(at);
            (bone, at, corners.into_iter().max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or_default())
        };
        let mut tailor = Self {
            male: skin.corners.iter().map(|corner| Point { position: corner.position, normal: corner.normal }).collect(),
            female: skin.female.clone(),
            young: skin.young.clone(),
            joints: skin.bones.iter().map(|bone| [bone.female - bone.at, bone.young - bone.at]).collect(),
            rest: skin.bones.iter().map(|bone| bone.at).collect(),
            fingers: std::array::from_fn(finger),
            tail: std::array::from_fn(|i| joint(format!("tail_{:02}", i + 1))),
            triangles: triangles.collect(),
            places,
            count: count as usize,
            plain: Vec::new(),
            shapes,
            lines: varied.pieces.iter().map(|piece| [line(&piece.male), line(&piece.female)]).collect(),
            varied,
            rims: Vec::new(),
            teeth: Vec::new(),
            jaw: joint("jaw".into()).0,
        };
        let male: Vec<Vec3> = tailor.male.iter().map(|point| point.position.into()).collect();
        // Not the thin skin of wings, which has two sides in one place.
        let skins = (skin.parts.iter().take(first)).filter(|part| {
            let name = skin.materials.get(part.material as usize).map_or("", |material| &material.male.color);
            !name.contains("wing") && !name.contains("eye")
        });
        let skins: Vec<[u32; 3]> = skins
            .flat_map(|part| skin.indices[part.first as usize..][..part.count as usize].as_chunks::<3>().0)
            .filter(|triangle| !grown.contains_key(&triangle[0]))
            .copied()
            .collect();
        tailor.rims = (tailor.varied.pieces.iter().zip(&tailor.lines).enumerate())
            .map(|(i, (piece, [line, _]))| {
                let side = if piece.mirror { Vec3::new(-1.0, 1.0, 1.0) } else { Vec3::ONE };
                let (root, tip) = (line[0].0 * side, line[line.len() - 1].0 * side);
                let mouth = ["jaw", "chin", "whisker"].contains(&&piece.kind[..]);
                let near = |triangle: &&[u32; 3]| {
                    let [a, b, c] = triangle.map(|i| male[i as usize]);
                    // What faces the other way near the mouth is the inside of it.
                    let out = (b - a).cross(c - a).normalize_or_zero();
                    ((a + b + c) / 3.0).distance(root) < 0.25 && (!mouth || out.dot((tip - root).normalize_or_zero()) > -0.5)
                };
                let own = tailor.varied.grain.iter().filter(|grain| usize::from(grain.piece) == i && grain.ring == 0);
                Rim { corners: own.map(|grain| grain.corner).collect(), skin: skins.iter().filter(near).copied().collect() }
            })
            .collect();
        tailor.teeth = tailor.find_teeth(skin, &skins, &male);
        tailor.plain = tailor.normals(&male);
        Ok(tailor)
    }

    /// All teeth. `skins` is the skin without teeth, horns and wings.
    fn find_teeth(&self, skin: &Skin, skins: &[[u32; 3]], male: &[Vec3]) -> Vec<Tooth> {
        let Some(&(_, shape)) = self.shapes.iter().find(|(which, _)| *which == Trait::Fangs) else { return Vec::new() };
        let shape = &self.varied.shapes[shape];
        let moves = &self.varied.moves[shape.first as usize..][..shape.count as usize];
        // All corners that belong together have the same number in the end.
        let mut tooth: Vec<u32> = (0..self.count as u32).collect();
        fn number(tooth: &mut [u32], mut i: u32) -> u32 {
            while tooth[i as usize] != i {
                tooth[i as usize] = tooth[tooth[i as usize] as usize];
                i = tooth[i as usize];
            }
            i
        }
        for triangle in &self.triangles {
            let [a, b, c] = triangle.map(|i| number(&mut tooth, self.places[i as usize]));
            tooth[b as usize] = a;
            let c = number(&mut tooth, c);
            tooth[c as usize] = a;
        }
        let of: Vec<u32> = self.places.iter().map(|&place| number(&mut tooth, place)).collect();
        let on_jaw = |i: u32| {
            let corner = &skin.corners[i as usize];
            (0..4).filter(|&k| usize::from(corner.bones[k]) == self.jaw).map(|k| u32::from(corner.weights[k])).sum::<u32>() > 127
        };
        let mut tips: HashMap<u32, (f32, u32)> = HashMap::new();
        for by in moves {
            let tip = tips.entry(of[by.corner as usize]).or_default();
            *tip = [*tip, (Vec3::from(by.by).length(), by.corner)].into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default();
        }
        let mut tips: Vec<(u32, u32)> = tips.into_iter().map(|(tooth, tip)| (tooth, tip.1)).collect();
        tips.sort_unstable();
        tips.into_iter()
            .map(|(tooth, tip)| {
                let far = |i: &u32| male[*i as usize].distance(male[tip as usize]);
                let mut corners: Vec<u32> = (0..male.len() as u32).filter(|&i| of[i as usize] == tooth).collect();
                corners.sort_by(|a, b| far(b).total_cmp(&far(a)));
                let long = corners.first().map_or(0.0, far);
                let root = corners.iter().filter(|i| far(i) > 0.85 * long).count();
                let lower = on_jaw(tip);
                // Traits move one jaw against the other.
                let near = |triangle: &&[u32; 3]| {
                    triangle.iter().all(|&i| on_jaw(i) != lower && male[i as usize].distance(male[tip as usize]) < 0.45)
                        && of[triangle[0] as usize] != tooth
                };
                let mut tooth = Tooth { other: skins.iter().filter(near).copied().collect(), corners, root, tip, lower, reach: Vec::new() };
                // A side that is outside in the model may be there in every look.
                let fills = |room: f32| if room < 1.0 { 0.0 } else { REACH.max(1.0 / room) };
                tooth.reach = Self::rooms(&tooth, male, self.rest[self.jaw]).into_iter().map(fills).collect();
                tooth
            })
            .collect()
    }

    /// How often a tooth fits between its root and the place where it would come out of the other jaw while the mouth is
    /// closed, along each of its sides and its middle. `hinge` is the joint of the jaw.
    fn rooms(tooth: &Tooth, at: &[Vec3], hinge: Vec3) -> Vec<f32> {
        let turn = Quat::from_rotation_x(if tooth.lower { SHUT } else { -SHUT });
        // Seen from the other jaw, so that only the tooth turns.
        let seen = |i: u32| Vec3A::from(hinge + turn * (at[i as usize] - hinge));
        let mut lines: Vec<Vec3A> = tooth.corners[..tooth.root].iter().map(|&i| seen(i)).collect();
        let root = lines.iter().sum::<Vec3A>() / tooth.root as f32;
        lines.push(root);
        let tip = seen(tooth.tip);
        let way = tip - root;
        let long = way.length_squared();
        let wide = lines.iter().map(|from| from.distance(root)).fold(0.0, f32::max);
        let mut rooms = vec![f32::MAX; lines.len()];
        for triangle in &tooth.other {
            let [a, b, c] = triangle.map(|i| Vec3A::from(at[i as usize]));
            let edge = a.distance_squared(b).max(a.distance_squared(c)).sqrt();
            if (a - root).cross(way).length_squared() > (wide + edge).powi(2) * long {
                continue;
            }
            let out = (b - a).cross(c - a);
            for (&from, room) in lines.iter().zip(&mut rooms) {
                let (ahead, off) = ((tip - from).dot(out), (a - from).dot(out));
                // Only where it would come out of the skin.
                if off <= 0.0 || off >= *room * ahead {
                    continue;
                }
                let p = from + (tip - from) * (off / ahead);
                if [(a, b), (b, c), (c, a)].iter().all(|&(from, to)| out.dot((to - from).cross(p - from)) >= 0.0) {
                    *room = off / ahead;
                }
            }
        }
        rooms
    }

    /// Long teeth end inside the other jaw when the mouth is closed, and don't come out on its other side.
    fn shorten_teeth(&self, at: &mut [Vec3], joints: &[Vec3]) {
        for tooth in &self.teeth {
            let rooms = Self::rooms(tooth, at, self.rest[self.jaw] + joints[self.jaw]);
            let fits =
                rooms.iter().zip(&tooth.reach).filter(|(_, reach)| **reach > 0.0).map(|(room, reach)| room * reach).fold(1.0, f32::min);
            if fits >= 1.0 {
                continue;
            }
            let root: Vec3 = tooth.corners[..tooth.root].iter().map(|&i| at[i as usize]).sum::<Vec3>() / tooth.root as f32;
            let way = at[tooth.tip as usize] - root;
            for &i in &tooth.corners {
                let p = &mut at[i as usize];
                *p -= way * ((*p - root).dot(way) / way.length_squared()).clamp(0.0, 1.0) * (1.0 - fits);
            }
        }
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

    /// How far its joints are from those of the male.
    fn moved_joints(&self, v: &Values, young: f32) -> Vec<Vec3> {
        let female = v[Trait::Female] * (1.0 - young);
        let mut joints: Vec<Vec3> = self.joints.iter().map(|&[hers, small]| hers * female + small * young).collect();
        for (i, much) in self.shares(v, young) {
            joints.iter_mut().zip(&self.varied.shapes[i].joints).for_each(|(joint, by)| *joint += *by * much);
        }
        joints
    }

    /// Where its joints are, and how it holds them. `points` are its corners.
    pub fn figure(&self, v: &Values, young: f32, points: &[Point]) -> Figure {
        let joints = self.moved_joints(v, young);
        let ways = [Trait::TuckedWings, Trait::RaisedWings, Trait::DrapedWings, Trait::ArchedWings, Trait::FlatWings, Trait::LowWings];
        let fold = ways.map(|which| v[which].max(0.0));
        let all = fold.iter().sum::<f32>().max(1.0);
        let bearing = Bearing {
            neck: v[Trait::NeckHeld],
            arch: v[Trait::NeckArch],
            head: v[Trait::HeadHeld],
            tail: v[Trait::TailHeld],
            curl: v[Trait::TailCurl],
            fold: fold.map(|much| much / all),
            high: v[Trait::WingsHigh],
            out: v[Trait::WingsOut],
            open: v[Trait::WingsOpen],
        };
        let tips = self.fingers.map(|(bone, at, corner)| Vec3::from(points[corner as usize].position) - (at + joints[bone]));
        let below = self.tail.each_ref().map(|(bone, at, corners)| {
            let from = at.y + joints[*bone].y;
            corners.iter().map(|&corner| from - points[corner as usize].position[1]).fold(0.0, f32::max)
        });
        Figure { joints, tips, below, bearing }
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

        // Traits make horns thicker and turn them, and move the skin below them. Nobody should see into one from below.
        for rim in &self.rims {
            let there = rim.corners.iter().any(|&corner| at[corner as usize].distance_squared(at[rim.corners[0] as usize]) > 1e-8);
            if !there {
                continue;
            }
            let place = |triangle: &[u32; 3]| triangle.map(|i| Vec3A::from(at[i as usize]));
            let skin: Vec<Vec3A> = rim.skin.iter().map(|triangle| place(triangle).iter().sum::<Vec3A>() / 3.0).collect();
            // Only some of these are the nearest to a corner.
            let facing = |i: usize| {
                let [a, b, c] = place(&rim.skin[i]);
                (b - a).cross(c - a).normalize_or_zero()
            };
            let mut corners: Vec<Vec3A> = rim.corners.iter().map(|&corner| at[corner as usize].into()).collect();
            // More than once, because the end of a tail is so thin that it may come out on the other side.
            for deep in DEEP {
                let mut moved = false;
                for p in &mut corners {
                    let mut near = (f32::MAX, 0);
                    for (i, middle) in skin.iter().enumerate() {
                        let far = middle.distance_squared(*p);
                        if far < near.0 {
                            near = (far, i);
                        }
                    }
                    let Some(middle) = skin.get(near.1) else { continue };
                    let out = facing(near.1);
                    let above = (*p - middle).dot(out) + deep;
                    if above > 0.0 {
                        *p -= out * above;
                        moved = true;
                    }
                }
                if !moved {
                    break;
                }
            }
            rim.corners.iter().zip(corners).for_each(|(&corner, p)| at[corner as usize] = p.into());
        }

        let joints = self.moved_joints(v, young);
        self.shorten_teeth(&mut at, &joints);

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
