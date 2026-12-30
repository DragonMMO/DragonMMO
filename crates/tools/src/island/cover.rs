//! What grows and lies where: ground materials, trees and rocks.

use std::collections::HashMap;

use dragon_core::{lerp, smoothstep};
use glam::{DVec2, DVec3, Vec2, Vec3};
use rayon::prelude::*;
use world::cave::Cave;
use world::island::{GROUND_SIDE, HALF};
use world::nature::{Nature, Sort};
use world::noise::{cell, hash, layered, noise};
use world::tile::{Ground, Material, Object};

use super::design::{self, SEED};
use super::grid::Grid;
use super::lookout::View;
use super::water::Rivers;

/// Everything that decides what a place looks like.
pub struct Land<'a> {
    pub ground: &'a Grid,
    /// The same without anything smaller than about 20 m.
    pub broad: &'a Grid,
    pub rivers: &'a Rivers,
    pub cave: DVec2,
    pub den: &'a Cave,
    pub view: &'a View,
}

struct Spot {
    height: f32,
    /// Metres up per metre along, close by and over a wider area.
    steep: f32,
    broad_steep: f32,
    /// How much it faces the sun at noon, from -1 to 1.
    sunny: f32,
    /// More than 0 in hollows and less on crests, in metres.
    hollow: f32,
    coast: f32,
    cliffs: f32,
    /// Metres to the bank of a river or the lake. Less than 0 in the water.
    bank: f32,
    river: bool,
}

impl Land<'_> {
    fn spot(&self, p: DVec2) -> Spot {
        let height = self.ground.linear(p);
        let rise = self.ground.rise(p, 1.5);
        let broad = self.broad.rise(p, 12.0);
        let river = self.rivers.near(p).map_or(1e3, |river| river.away - river.width / 2.0);
        let lake = (design::lake(p) - 1.0) * 250.0;
        Spot {
            height,
            steep: rise.length(),
            broad_steep: broad.length(),
            sunny: broad.y * -1.6,
            hollow: self.broad.linear(p) - height,
            coast: design::coast(p),
            cliffs: design::cliffs(p),
            bank: river.min(lake),
            river: river < lake,
        }
    }

    /// Share of the ground under trees, from 0 to 1.
    fn forest(&self, p: DVec2, spot: &Spot) -> f32 {
        let patches = layered(p / 340.0, 4, SEED + 101) + 0.35 * layered(p / 70.0, 2, SEED + 102);
        let line = 430.0 + 130.0 * layered(p / 210.0, 3, SEED + 103) + 60.0 * spot.sunny;
        let meadow = ((p - DVec2::new(980.0, 860.0)) / DVec2::new(470.0, 330.0)).length() as f32;
        let salt = lerp(38.0, 75.0, spot.cliffs) + 30.0 * layered(p / 60.0, 2, SEED + 104);
        smoothstep(-0.24, 0.10, patches + 0.10 * smoothstep(300.0, 100.0, spot.height))
            * smoothstep(line, line - 150.0, spot.height)
            * smoothstep(0.98, 0.66, spot.broad_steep.max(spot.steep * 0.8))
            * smoothstep(salt, salt + 60.0, spot.coast)
            * smoothstep(0.72, 1.15, meadow + 0.4 * patches)
            * smoothstep(1.0, 5.0, spot.bank)
            * smoothstep(20.0, 45.0, p.distance(self.cave) as f32)
            * (1.0 - View::clear(p))
    }

    /// Whether the roots of a tree find ground on all sides, and not the edge of a cliff.
    fn holds(&self, p: DVec2, height: f32, reach: f64) -> bool {
        (0..8).all(|i| {
            let side = DVec2::from_angle(f64::from(i) * std::f64::consts::FRAC_PI_4) * reach;
            height - self.ground.linear(p + side) < 1.2 * reach as f32 + 0.4
        })
    }

    fn material(&self, p: DVec2) -> Ground {
        let spot = self.spot(p);
        let forest = self.forest(p, &spot);
        let patch = layered(p / 23.0, 4, SEED + 111);
        let wide = layered(p / 140.0, 3, SEED + 112);
        let h = spot.height;
        let mut share = [0f32; 8];
        let mut left = 1.0;
        let mut put = |material: Material, much: f32| {
            let much = much.clamp(0.0, 1.0) * left;
            share[material as usize] += much;
            left -= much;
        };
        let meadow = View::meadow(p);
        if meadow > 0.0 {
            put(Material::Earth, meadow * smoothstep(0.16, 0.40, patch) * 0.35);
            put(Material::Grass, meadow);
        }
        // Trodden ground in front of the nest.
        let door = self.den.inside(DVec3::new(p.x, self.den.mouth.y, p.y));
        let trodden = smoothstep(11.0, 5.0, Vec2::new((door.x + 3.0) * 0.8, door.z).length() + 5.0 * patch);
        put(Material::Earth, trodden * smoothstep(3.0, 1.5, (h - self.den.mouth.y as f32).abs()));
        let beach = 1.0 - smoothstep(0.35, 0.7, spot.cliffs);

        put(Material::Rock, smoothstep(0.86, 1.18, spot.steep + 0.22 * patch));
        // Beaches and the floor of the sea.
        let low = smoothstep(5.2, 3.4, h + 1.6 * patch) * smoothstep(150.0, 100.0, spot.coast);
        put(Material::Sand, low * beach);
        put(Material::Pebbles, low * (1.0 - beach) * 0.8);
        put(Material::Rock, low * (1.0 - beach));
        // Beds and banks.
        if spot.bank < 0.0 {
            put(if spot.river { Material::Pebbles } else { Material::Mud }, smoothstep(1.0, -0.6, spot.bank));
        }
        put(Material::Pebbles, smoothstep(2.6, 0.2, spot.bank + 2.4 * patch) * if spot.river { 0.85 } else { 0.35 });
        put(Material::Mud, smoothstep(4.2, 0.8, spot.bank + 3.0 * patch) * 0.65);
        // Bare rock and scree of the heights.
        let high = smoothstep(470.0, 800.0, h + 170.0 * wide);
        put(Material::Rock, high * smoothstep(-0.05, 0.22, patch + 0.45 * (spot.broad_steep - 0.55)));
        let scree = smoothstep(0.56, 0.72, spot.broad_steep) * smoothstep(210.0, 380.0, h);
        put(Material::Pebbles, scree * smoothstep(-0.02, 0.24, patch + 0.5 * wide));
        // The forest floor.
        let damp = smoothstep(-0.10, 0.30, wide + 0.10 * spot.hollow - 0.35 * spot.sunny);
        put(Material::Moss, forest * damp * smoothstep(-0.25, 0.3, patch) * 0.75);
        put(Material::Soil, smoothstep(0.15, 0.65, forest));
        // Thin, dry ground on sunny and steep slopes.
        let dry = 0.55 * spot.sunny + 0.65 * (spot.steep - 0.5) + 0.7 * wide + 0.35 * high;
        put(Material::Earth, smoothstep(0.10, 0.62, dry + 0.55 * patch) * 0.85);
        put(Material::Moss, high * damp * 0.35);
        put(Material::Grass, 1.0);
        share.map(|much| (much * 255.0).round() as u8)
    }

    pub fn materials(&self) -> Vec<Ground> {
        let mut all = vec![[0; 8]; GROUND_SIDE * GROUND_SIDE];
        all.par_chunks_mut(GROUND_SIDE).enumerate().for_each(|(z, row)| {
            for (x, ground) in row.iter_mut().enumerate() {
                let p = DVec2::new(x as f64, z as f64) * 2.0 + 1.0 - f64::from(HALF);
                *ground = self.material(p);
            }
        });
        all
    }

    /// Walls of real rock in front of everything that is too steep for the height map.
    fn cliffs(&self, nature: &Nature) -> Vec<Object> {
        const GAP: f64 = 1.7;
        let named = |name: &str| nature.objects.iter().position(|kind| kind.model.ends_with(name)).map(|i| i as u16);
        let (Some(wall), Some(pillar), Some(ledge)) = (named("cliff_wall"), named("cliff_pillar"), named("cliff_ledge")) else {
            return Vec::new();
        };
        let count = (2.0 * f64::from(HALF) / GAP) as i32;
        let mut found: Vec<(u32, Object, f32)> = (0..count)
            .into_par_iter()
            .flat_map_iter(|z| (0..count).map(move |x| (x, z)))
            .filter_map(|(x, z)| {
                let p = (DVec2::new(x.into(), z.into()) + 0.5) * GAP - f64::from(HALF);
                let rise = self.ground.rise(p, 4.0);
                let steep = rise.length();
                if steep < 0.75 {
                    return None;
                }
                let [chance, pick, size, turn, luck] = cell(x, z, SEED + 260);
                let height = self.ground.linear(p);
                // Here and there layers of rock look out of slopes that are not quite as steep.
                let bare = smoothstep(0.04, 0.26, layered(p / 75.0, 3, SEED + 262));
                let few = 0.06 * bare * smoothstep(0.75, 1.0, steep) * smoothstep(20.0, 60.0, height);
                if chance > smoothstep(1.15, 1.9, steep).max(few) || (steep < 1.2 && View::clear(p) > 0.0) || height < -4.0 {
                    return None;
                }
                if self.rivers.near(p).is_some_and(|river| river.away < river.width / 2.0 + 3.0) {
                    return None;
                }
                let out = -rise.as_dvec2() / f64::from(steep);
                let at = |far: f64| self.ground.linear(p + out * far);
                let mut top = [-3.0, -6.0, -10.0, -15.0].map(at).into_iter().fold(height, f32::max);
                // In front of the nest they end below its shelf.
                let door = self.den.inside(DVec3::new(p.x, self.den.mouth.y, p.y));
                let below = door.length() < 40.0 && door.x < 1.0 && door.z.abs() < 13.0 && height < self.den.mouth.y as f32 - 1.0;
                if below {
                    top = top.min(self.den.mouth.y as f32 - 1.6);
                }
                let whole = top - at(9.0).max(-2.0);
                if whole < 4.0 {
                    return None;
                }
                let (kind, high, room) = if whole < 11.0 || pick < 0.24 || steep < 1.2 {
                    (ledge, 6.5, 6.0)
                } else if pick < 0.42 {
                    (pillar, 22.0, 6.6)
                } else {
                    (wall, 17.0, 7.8)
                };
                let scale = (whole / 21.0).clamp(0.42, 1.45) * lerp(0.75, 1.25, size);
                let scale = if kind == ledge { (scale * 1.35).max(0.6) } else { scale };
                // On thin towers only narrow ones, or they would stick out on both sides.
                let thin = smoothstep(4.0, 16.0, top - at(-14.0 * f64::from(scale)));
                let scale = scale * lerp(1.0, 0.5, thin);
                if kind == ledge && thin > 0.5 && pick < 0.12 {
                    return None;
                }
                // It leans back like the slope. Its middle is on the slope, and its top not above the land.
                let lean = -out.as_vec2() / steep;
                let middle = high * 0.45 * scale;
                let y = (height - middle).min(top + 0.9 - high * 0.94 * scale);
                let back = lean * (height - y) - out.as_vec2() * 0.55 * scale;
                let object = Object {
                    position: [p.x as f32 - back.x, y, p.y as f32 - back.y],
                    yaw: out.x.atan2(out.y) as f32 + (turn - 0.5) * 0.5,
                    scale,
                    lean: lean.to_array(),
                    kind,
                    luck: (luck * 65535.0) as u16,
                };
                let wide = [(wall, 8.5), (pillar, 5.0), (ledge, 9.5)].into_iter().find(|(of, _)| *of == kind).map_or(0.0, |(_, wide)| wide);
                if door.length() < 50.0 && self.blocks_nest(&object, wide, high) {
                    return None;
                }
                Some((hash(x, z, SEED + 261), object, room * scale))
            })
            .collect();
        // Larger ones first, and otherwise in no order.
        found.sort_by_key(|(order, _, room)| (std::cmp::Reverse((room * 0.6) as i32), *order));
        const CELL: f32 = 13.0;
        let mut taken: HashMap<[i32; 3], Vec<(Vec3, f32)>> = HashMap::new();
        found.retain(|(_, object, room)| {
            let at = Vec3::from(object.position);
            let cell = (at / CELL).floor().as_ivec3();
            for i in 0..27 {
                let near = [cell.x + i % 3 - 1, cell.y + i / 3 % 3 - 1, cell.z + i / 9 - 1];
                let others = taken.get(&near).map_or(&[][..], Vec::as_slice);
                if others.iter().any(|(other, theirs)| other.distance(at) < (room + theirs) / 2.0) {
                    return false;
                }
            }
            taken.entry(cell.to_array()).or_default().push((at, *room));
            true
        });
        found.into_iter().map(|(_, object, _)| object).collect()
    }

    /// Whether a cliff of this half width and height stands in the cave or on its shelf.
    fn blocks_nest(&self, object: &Object, wide: f32, high: f32) -> bool {
        let (s, c) = object.yaw.sin_cos();
        let steps = |from: f32, to: f32| (0..=20).map(move |i| lerp(from, to, i as f32 / 20.0));
        steps(-wide, wide).any(|x| {
            steps(-2.0, high + 1.0).any(|y| {
                [-5.0, -3.0, -1.0, 1.0, 2.5].into_iter().any(|z| {
                    let turned = Vec3::new(x * c + z * s + object.lean[0] * y, y, z * c - x * s + object.lean[1] * y);
                    let p = (Vec3::from(object.position) + turned * object.scale).as_dvec3();
                    let at = self.den.inside(p);
                    let shelf = at.x > -13.0 && at.x < 1.0 && at.z.abs() < 9.5 && at.y > -0.5 && at.y < 10.0;
                    shelf || self.den.air(p) < 1.0
                })
            })
        })
    }

    pub fn objects(&self, nature: &Nature) -> Vec<Object> {
        let of =
            |sort: Sort| -> Vec<u16> { (0..nature.objects.len() as u16).filter(|&i| nature.objects[i as usize].sort == sort).collect() };
        let (grand, pines, leafy) = (of(Sort::Grand), of(Sort::Pine), of(Sort::Broadleaf));
        let (young, dead) = (of(Sort::Young), of(Sort::Dead));
        let named = |part: &str| -> Vec<u16> {
            (0..nature.objects.len() as u16).filter(|&i| nature.objects[i as usize].model.contains(part)).collect()
        };
        let (rocks, outcrops, rubble) = (named("boulder"), named("outcrop"), named("rubble"));
        let mut crowd = Crowd::default();
        let mut all = self.cliffs(nature);
        let plan: [(f64, u32); 7] = [(27.0, 1), (5.5, 2), (13.0, 3), (5.8, 4), (8.5, 5), (13.0, 6), (6.0, 7)];
        for (gap, layer) in plan {
            let count = (2.0 * f64::from(HALF) / gap) as i32;
            // Candidates side by side, then one after the other, so that the result never changes.
            let found: Vec<(Object, f32)> = (0..count)
                .into_par_iter()
                .flat_map_iter(|z| (0..count).map(move |x| (x, z)))
                .filter_map(|(x, z)| {
                    let [dx, dz, chance, pick, size, turn] = cell(x, z, SEED + 200 + layer);
                    let [luck, lean_x, lean_z] = cell(x, z, SEED + 300 + layer);
                    let p = (DVec2::new(x.into(), z.into()) + 0.08 + 0.84 * DVec2::new(dx.into(), dz.into())) * gap - f64::from(HALF);
                    if design::coast(p) < -36.0 {
                        return None;
                    }
                    if View::clear(p) > 0.3 || self.view.is_rock(p, 2.0) {
                        return None;
                    }
                    let spot = self.spot(p);
                    let forest = if layer >= 5 { 0.0 } else { self.forest(p, &spot) };
                    let choose = |list: &[u16]| list[(pick * list.len() as f32) as usize % list.len()];
                    let (kind, scale, room, sink) = match layer {
                        1 => {
                            let grove = smoothstep(0.02, 0.25, layered(p / 260.0, 2, SEED + 121));
                            let deep = smoothstep(330.0, 200.0, spot.height) * smoothstep(0.55, 0.35, spot.broad_steep);
                            if chance > forest * grove * deep * 0.85 {
                                return None;
                            }
                            (choose(&grand), lerp(0.72, 1.06, size), 5.5, 0.5)
                        }
                        2 => {
                            if chance > forest * 0.78 {
                                return None;
                            }
                            let mixed = noise(p / 110.0, SEED + 122) * 95.0 + 70.0 * (luck - 0.5);
                            // On open tops only low conifers stand up to the wind.
                            let open = smoothstep(-5.0, -13.0, spot.hollow);
                            let conifers = spot.height + mixed > 135.0 || open > 0.4;
                            // Smaller towards the tree line and the sea.
                            let hard = smoothstep(300.0, 470.0, spot.height).max(smoothstep(170.0, 60.0, spot.coast));
                            let scale = lerp(0.72, 1.18, size) * (1.0 - 0.45 * hard.max(open));
                            (choose(if conifers { &pines } else { &leafy }), scale, 1.7, 0.18)
                        }
                        3 => {
                            let edge = smoothstep(520.0, 400.0, spot.height) * smoothstep(280.0, 420.0, spot.height);
                            let place = 0.05 * forest + 0.16 * edge * smoothstep(0.8, 0.5, spot.broad_steep);
                            if chance > place || spot.bank < 2.0 || spot.coast < 60.0 {
                                return None;
                            }
                            (choose(&dead), lerp(0.7, 1.2, size), 1.4, 0.15)
                        }
                        4 => {
                            let near = forest * (1.0 - forest) * 1.6 + 0.10 * forest;
                            let meadow = 0.012 * smoothstep(420.0, 300.0, spot.height);
                            if chance > near + meadow || spot.bank < 2.0 || spot.coast < 70.0 || spot.steep > 0.8 {
                                return None;
                            }
                            (choose(&young), lerp(0.7, 1.35, size), 1.1, 0.06)
                        }
                        6 => {
                            let slope = smoothstep(0.38, 0.62, spot.broad_steep) * smoothstep(1.5, 1.1, spot.steep);
                            let clump = smoothstep(0.0, 0.25, layered(p / 90.0, 3, SEED + 124));
                            let high = smoothstep(60.0, 420.0, spot.height);
                            if chance > slope * clump * high * 0.8 || spot.bank < 5.0 || spot.coast < 40.0 {
                                return None;
                            }
                            let scale = lerp(0.5, 1.9, size * size);
                            (choose(&outcrops), scale, 2.5 * scale, 0.5 * scale)
                        }
                        7 => {
                            // Below walls.
                            let up = self.ground.rise(p, 1.5).as_dvec2().normalize_or_zero();
                            let wall = self.ground.linear(p + up * 9.0) - spot.height;
                            let place = smoothstep(9.0, 20.0, wall) * smoothstep(1.3, 0.9, spot.steep);
                            if chance > place * 0.7 || spot.bank < 0.0 || spot.height < 0.3 || p.distance(self.cave) < 16.0 {
                                return None;
                            }
                            let scale = lerp(0.7, 1.7, size);
                            (choose(&rubble), scale, 2.0 * scale, 0.05)
                        }
                        _ => {
                            let scree = smoothstep(0.42, 0.62, spot.broad_steep)
                                * smoothstep(1.25, 0.8, spot.steep)
                                * smoothstep(120.0, 330.0, spot.height);
                            let foot = spot.cliffs * smoothstep(-34.0, -8.0, spot.coast) * smoothstep(26.0, 12.0, spot.coast);
                            let stream = if spot.river { smoothstep(3.5, 0.0, spot.bank.abs()) } else { 0.0 };
                            let clump = smoothstep(-0.05, 0.3, layered(p / 48.0, 2, SEED + 123));
                            let place = 0.75 * scree * clump + 0.8 * foot + 0.42 * stream + 0.02 * clump;
                            if chance > place || p.distance(self.cave) < 16.0 || (spot.bank < -1.0 && !spot.river) {
                                return None;
                            }
                            // Few large ones, many small ones.
                            let most = 1.2 + 2.6 * scree + 3.4 * foot;
                            let scale = lerp(0.35, most, size * size * size);
                            (choose(&rocks), scale, scale * 0.75, scale * 0.35)
                        }
                    };
                    let rock = layer >= 5;
                    if !rock && !self.holds(p, spot.height, if layer == 4 { 1.5 } else { f64::from(room) * 0.4 + 2.0 }) {
                        return None;
                    }
                    let rise = self.ground.rise(p, 1.0);
                    let up = Vec3::new(-rise.x, 1.0, -rise.y).normalize();
                    let wild = Vec2::new(lean_x - 0.5, lean_z - 0.5);
                    let lean = if rock { Vec2::new(up.x, up.z) * 0.7 + wild * 0.5 } else { wild * 0.07 };
                    // Roots reach the ground on the downhill side too.
                    let y = spot.height - sink - if rock { 0.0 } else { spot.steep * 0.3 };
                    let object = Object {
                        position: [p.x as f32, y, p.y as f32],
                        yaw: turn * std::f32::consts::TAU,
                        scale,
                        lean: lean.to_array(),
                        kind,
                        luck: (luck * 65535.0) as u16,
                    };
                    Some((object, room))
                })
                .collect();
            all.extend(found.into_iter().filter(|(object, room)| crowd.join(object, *room)).map(|(object, _)| object));
        }
        all
    }
}

/// Keeps things from standing inside each other.
#[derive(Default)]
struct Crowd {
    taken: HashMap<(i32, i32), Vec<(Vec2, f32)>>,
}

impl Crowd {
    fn join(&mut self, object: &Object, room: f32) -> bool {
        const CELL: f32 = 6.0;
        let at = Vec2::new(object.position[0], object.position[2]);
        let (x, z) = ((at.x / CELL).floor() as i32, (at.y / CELL).floor() as i32);
        for i in -1..=1 {
            for j in -1..=1 {
                let near = self.taken.get(&(x + i, z + j)).map_or(&[][..], Vec::as_slice);
                if near.iter().any(|&(other, theirs)| at.distance(other) < room.max(theirs).min(CELL)) {
                    return false;
                }
            }
        }
        self.taken.entry((x, z)).or_default().push((at, room));
        true
    }
}
