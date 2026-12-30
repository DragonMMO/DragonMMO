//! One spot on the island is a copy of a picture. Everything in it was measured in the picture's
//! pixels. A camera model turns those into places on the ground, so the view fits from one point.

use dragon_core::{lerp, smoothstep};
use glam::{DVec2, DVec3, Vec2};
use world::crag::Crag;
use world::island::Lookout;
use world::nature::Nature;
use world::noise::{cell, layered};
use world::tile::Object;

use super::design::SEED;
use super::grid::Grid;

/// The size of the picture, and where its horizon is.
const PICTURE: DVec2 = DVec2::new(1080.0, 607.0);
const HORIZON: f64 = 168.0;
/// Degrees from the bottom of the picture to its top. The game's camera has the same.
const VIEW: f64 = 55.0;
/// Metres of the eye above the meadow. It sets the size of everything.
const EYE: f64 = 9.0;
/// A clearing in the south-west of the tableland, where nothing but the sea lies behind the trees.
const SITE: DVec2 = DVec2::new(-2660.0, 2340.0);
/// The shadows in the picture say that the sun is 66° to the left and 43° up.
const YAW: f64 = 186.0;
const HOUR: f32 = 9.4;

/// Trees by the pixel of their foot, or by their distance if the foot can't be seen. Then the pixel
/// of their top, their form, and the turn in degrees.
const TREES: &[(f64, Foot, f64, Form, f32)] = &[
    // The oak in front, and the giants behind it whose crowns fill the corner.
    (48.0, Foot::Pixel(445.0), 126.0, Form::Oak, 20.0),
    (40.0, Foot::Metres(56.0), -150.0, Form::Oak, 200.0),
    (-70.0, Foot::Metres(50.0), -90.0, Form::Maple, 75.0),
    (165.0, Foot::Metres(58.0), 20.0, Form::Oak, 310.0),
    // Those that stand alone.
    (397.0, Foot::Pixel(288.0), 172.0, Form::Round, 0.0),
    (283.0, Foot::Pixel(265.0), 143.0, Form::Oak, 140.0),
    (577.0, Foot::Pixel(248.0), 136.0, Form::Maple, 95.0),
    (497.0, Foot::Pixel(207.0), 141.0, Form::Round, 60.0),
    (672.0, Foot::Pixel(216.0), 124.0, Form::Oak, 240.0),
    (727.0, Foot::Metres(150.0), 142.0, Form::Round, 130.0),
    (1050.0, Foot::Pixel(367.0), 124.0, Form::Oak, 170.0),
    (1125.0, Foot::Metres(36.0), 100.0, Form::Oak, 30.0),
    // Tall pines over the others.
    (517.0, Foot::Metres(118.0), 6.0, Form::Tall, 40.0),
    (383.0, Foot::Metres(120.0), 66.0, Form::Pine, 10.0),
    (313.0, Foot::Metres(140.0), 103.0, Form::Pine, 220.0),
    (629.0, Foot::Metres(150.0), 86.0, Form::Pine, 80.0),
    (768.0, Foot::Metres(150.0), 77.0, Form::Pine, 300.0),
    (902.0, Foot::Metres(150.0), 106.0, Form::Pine, 170.0),
    (992.0, Foot::Metres(96.0), 32.0, Form::Tall, 200.0),
    // The wood on the rise.
    (110.0, Foot::Metres(66.0), 55.0, Form::Oak, 15.0),
    (175.0, Foot::Metres(72.0), 78.0, Form::Round, 100.0),
    (225.0, Foot::Metres(80.0), 66.0, Form::Oak, 260.0),
    (255.0, Foot::Metres(92.0), 104.0, Form::Maple, 330.0),
    (205.0, Foot::Metres(100.0), 88.0, Form::Oak, 45.0),
    (150.0, Foot::Metres(94.0), 80.0, Form::Round, 190.0),
    (80.0, Foot::Metres(88.0), 62.0, Form::Oak, 120.0),
    (20.0, Foot::Metres(74.0), 40.0, Form::Oak, 280.0),
    (300.0, Foot::Metres(118.0), 130.0, Form::Oak, 65.0),
    (352.0, Foot::Metres(112.0), 111.0, Form::Maple, 150.0),
    (418.0, Foot::Metres(125.0), 128.0, Form::Round, 235.0),
    (450.0, Foot::Metres(108.0), 114.0, Form::Oak, 5.0),
    // What closes the view far away, with gaps for the sea.
    (548.0, Foot::Metres(160.0), 128.0, Form::Round, 20.0),
    (607.0, Foot::Metres(170.0), 140.0, Form::Maple, 320.0),
    (700.0, Foot::Metres(180.0), 146.0, Form::Round, 210.0),
    (835.0, Foot::Metres(165.0), 128.0, Form::Oak, 110.0),
    (870.0, Foot::Metres(140.0), 134.0, Form::Maple, 290.0),
    (945.0, Foot::Metres(130.0), 124.0, Form::Oak, 55.0),
    (1025.0, Foot::Metres(105.0), 108.0, Form::Maple, 345.0),
    (1075.0, Foot::Metres(80.0), 96.0, Form::Round, 185.0),
];

#[derive(Clone, Copy)]
enum Form {
    /// A wide crown.
    Oak,
    Round,
    Maple,
    Pine,
    /// An old pine, whose branches lie in tiers.
    Tall,
}

impl Form {
    /// The model, its luck, which picks the variant, and the share of its trunk that stays in the
    /// ground. In the picture the crowns begin low.
    fn tree(self) -> (&'static str, u16, f32) {
        match self {
            Self::Oak => ("trees/linden_a1", 40000, 0.07),
            Self::Round => ("trees/ash_a2", 32000, 0.13),
            Self::Maple => ("trees/maple_a1_6", 40000, 0.17),
            Self::Pine => ("trees/pine_a3", 30000, 0.0),
            Self::Tall => ("trees/pine_old_1", 30000, 0.0),
        }
    }
}

#[derive(Clone, Copy)]
enum Foot {
    Pixel(f64),
    Metres(f64),
}

/// Blocks of rock: metres to the right and ahead of the eye, height at the first corner, its rise to
/// the right and ahead, and the dome. Heights are above the meadow.
struct Block {
    outline: &'static [[f64; 2]],
    top: f64,
    tilt: [f64; 2],
    dome: f32,
    lean: f32,
}

const BLOCKS: &[Block] = &[
    // Far right, the highest.
    Block {
        outline: &[[2.3, 11.8], [4.0, 10.7], [6.0, 11.3], [8.4, 11.6], [12.2, 14.4], [13.6, 17.4], [10.0, 22.5], [4.4, 21.5], [2.0, 16.0]],
        top: 6.75,
        tilt: [0.05, 0.02],
        dome: 0.95,
        lean: 0.02,
    },
    // On the left, lower.
    Block {
        outline: &[[-2.35, 8.4], [-0.9, 8.1], [0.7, 8.5], [2.2, 9.2], [2.7, 10.9], [2.2, 13.0], [0.2, 12.9], [-1.9, 10.9]],
        top: 4.85,
        tilt: [0.05, 0.03],
        dome: 0.45,
        lean: 0.26,
    },
    // In front, below the eye.
    Block {
        outline: &[
            [0.35, 5.0],
            [1.5, 7.2],
            [3.3, 9.7],
            [5.6, 10.0],
            [8.6, 10.4],
            [12.5, 12.6],
            [17.5, 11.0],
            [18.0, 1.0],
            [9.0, -2.0],
            [0.4, -0.5],
        ],
        top: 4.05,
        tilt: [0.025, 0.04],
        dome: 0.35,
        lean: 0.16,
    },
    // The perch behind the eye. The picture doesn't show it.
    Block {
        outline: &[[-3.4, -1.1], [3.2, -1.1], [4.4, -4.5], [2.4, -8.0], [-2.6, -7.6], [-4.4, -4.2]],
        top: EYE - 1.25,
        tilt: [0.0, 0.0],
        dome: 0.12,
        lean: 0.10,
    },
];

pub struct View {
    eye: DVec3,
    crags: Vec<Crag>,
}

fn ahead() -> DVec2 {
    let (s, c) = YAW.to_radians().sin_cos();
    DVec2::new(s, -c)
}

fn right() -> DVec2 {
    let ahead = ahead();
    DVec2::new(-ahead.y, ahead.x)
}

fn focal() -> f64 {
    PICTURE.y / 2.0 / (VIEW / 2.0).to_radians().tan()
}

/// How far down the camera looks, in radians.
fn down() -> f64 {
    ((PICTURE.y / 2.0 - HORIZON) / focal()).atan()
}

/// The way through a pixel: metres to the right, up and ahead.
fn way(u: f64, v: f64) -> DVec3 {
    let (s, c) = down().sin_cos();
    let y = (PICTURE.y / 2.0 - v) / focal();
    DVec3::new((u - PICTURE.x / 2.0) / focal(), y * c - s, c + y * s)
}

/// From metres to the right and ahead of the eye to the map.
fn place(side: f64, far: f64) -> DVec2 {
    SITE + right() * side + ahead() * far
}

/// Finds the height of the meadow and puts the rocks on it.
pub fn plan(ground: &Grid) -> View {
    let samples = (0..=8).flat_map(|i| (-4..=4).map(move |j| (f64::from(j) * 12.0, f64::from(i) * 12.0)));
    let heights: Vec<f64> = samples.map(|(side, far)| ground.linear(place(side, far)).into()).collect();
    let meadow = heights.iter().sum::<f64>() / heights.len() as f64;
    let crags = BLOCKS.iter().enumerate().map(|(i, block)| Crag {
        outline: block.outline.iter().map(|&[side, far]| place(side, far).as_vec2()).collect(),
        top: (meadow + block.top) as f32,
        tilt: (right() * block.tilt[0] + ahead() * block.tilt[1]).as_vec2(),
        dome: block.dome,
        lean: block.lean,
        foot: meadow as f32 - 1.5,
        seed: SEED + 400 + 10 * i as u32,
    });
    View { eye: DVec3::new(SITE.x, meadow + EYE, SITE.y), crags: crags.collect() }
}

impl View {
    /// Metres to the right and ahead of the eye.
    fn local(p: DVec2) -> DVec2 {
        let d = p - SITE;
        DVec2::new(d.dot(right()), d.dot(ahead()))
    }

    /// 1 on the meadow of the picture, and 0 away from it.
    pub fn meadow(p: DVec2) -> f32 {
        let at = (Self::local(p) - DVec2::new(0.0, 48.0)) / DVec2::new(92.0, 78.0);
        smoothstep(1.55, 0.95, at.length() as f32 + 0.12 * layered(p / 40.0, 2, SEED + 131))
    }

    /// 1 where only the trees of the picture may stand.
    pub fn clear(p: DVec2) -> f32 {
        let at = Self::local(p);
        let wide = at.x.abs() - (26.0 + at.y.max(0.0) * 1.05);
        // In the middle the view is open down to the sea.
        let open = f64::from(smoothstep(-30.0, 10.0, at.x as f32) * smoothstep(130.0, 80.0, at.x as f32));
        let long = (at.y - 215.0 - 130.0 * open).max(-18.0 - at.y);
        smoothstep(18.0, 0.0, wide.max(long) as f32)
    }

    /// Metres that the wooded rise on the left stands over the meadow.
    fn rise(at: DVec2) -> f32 {
        let far = smoothstep(38.0, 92.0, at.y as f32 + 0.15 * at.x as f32);
        9.5 * far * smoothstep(-6.0, -62.0, at.x as f32)
    }

    /// The land with the meadow made even.
    pub fn level(&self, p: DVec2, h: f32) -> f32 {
        let much = Self::meadow(p);
        if much == 0.0 {
            return h;
        }
        let at = Self::local(p);
        let near = smoothstep(14.0, 60.0, at.length() as f32);
        let bumps = layered(p / 34.0, 3, SEED + 133) * lerp(0.4, 2.0, near) + layered(p / 9.0, 2, SEED + 134) * 0.12;
        lerp(h, (self.eye.y - EYE) as f32 + Self::rise(at) + bumps, much)
    }

    pub fn crags(&self) -> Vec<Crag> {
        self.crags.clone()
    }

    pub fn is_rock(&self, p: DVec2, room: f64) -> bool {
        self.crags.iter().any(|crag| {
            let [low, high] = crag.bounds();
            p.x > low.x - room && p.y > low.z - room && p.x < high.x + room && p.y < high.z + room
        })
    }

    pub fn lookout(&self) -> Lookout {
        Lookout { eye: self.eye, yaw: YAW.to_radians() as f32, pitch: -down() as f32, hour: HOUR }
    }

    pub fn trees(&self, nature: &Nature, ground: &Grid) -> Vec<Object> {
        let mut all = Vec::new();
        for &(u, foot, top, form, turn) in TREES {
            let (model, luck, sunk) = form.tree();
            let Some(kind) = nature.objects.iter().position(|kind| kind.model == model) else { continue };
            // Where the way through a pixel of this column is after some metres.
            let at = |far: f64, v: f64| {
                let way = way(u, v);
                (place(way.x / way.z * far, far), self.eye.y + way.y / way.z * far)
            };
            let (far, row) = match foot {
                Foot::Metres(far) => (far, HORIZON),
                Foot::Pixel(v) => {
                    let hit = (20..2200).map(|i| f64::from(i) * 0.1).find(|&far| {
                        let (p, y) = at(far, v);
                        y < f64::from(ground.linear(p))
                    });
                    (hit.unwrap_or(150.0), v)
                }
            };
            // The camera looks down, so a trunk is not one column of the picture. Its foot counts.
            let (p, tip) = (at(far, row).0, at(far, top).1);
            let land = ground.linear(p) - 0.12;
            let high = (tip as f32 - land) / (1.0 - sunk);
            all.push(Object {
                position: [p.x as f32, land - high * sunk, p.y as f32],
                yaw: turn.to_radians(),
                scale: high / nature.objects[kind].height,
                lean: [0.0; 2],
                kind: kind as u16,
                // A little apart, so that neighbours don't swing together.
                luck: luck + (turn * 5.0) as u16,
            });
        }
        // Loose stones at the foot of the blocks, where frost broke them off.
        for (i, crag) in self.crags.iter().enumerate() {
            for (j, &corner) in crag.outline.iter().enumerate() {
                let next = crag.outline[(j + 1) % crag.outline.len()];
                let along = next - corner;
                let out = Vec2::new(along.y, -along.x).normalize_or_zero();
                for k in 0..(along.length() / 0.9) as i32 {
                    let [chance, t, far, size, turn, luck, pick] = cell(k, (i * 40 + j) as i32, SEED + 440);
                    if chance > 0.42 {
                        continue;
                    }
                    let scale = lerp(0.12, 0.62, size * size * size);
                    let deep = crag.top - crag.foot - 1.5;
                    let p = (corner + along * t + out * (deep * crag.lean.max(0.0) + 0.5 + far * far * 2.6)).as_dvec2();
                    let y = ground.linear(p);
                    // Neither inside another block nor under its edge.
                    if self.crags.iter().any(|crag| crag.rock(DVec3::new(p.x, f64::from(y) + 0.3, p.y)) < 0.25) {
                        continue;
                    }
                    let Some(kind) = nature.objects.iter().position(|kind| kind.model.ends_with("boulder_0")) else { continue };
                    all.push(Object {
                        position: [p.x as f32, y - scale * 0.25, p.y as f32],
                        yaw: turn * std::f32::consts::TAU,
                        scale,
                        lean: [0.0; 2],
                        kind: kind as u16 + (pick * 8.0) as u16,
                        luck: (luck * 65535.0) as u16,
                    });
                }
            }
        }
        // Three stones at the back of the perch say that this is the place.
        let stones = [(-1.6, -6.2, 0.55, 20u16), (-0.7, -6.7, 0.38, 22), (-1.3, -5.4, 0.27, 25)];
        for (side, far, scale, kind) in stones {
            let p = place(side, far);
            let y = self.crags[3].floor(DVec3::new(p.x, self.eye.y + 5.0, p.y)).unwrap_or(self.eye.y);
            all.push(Object {
                position: [p.x as f32, y as f32 + scale * 0.4, p.y as f32],
                yaw: side as f32,
                scale,
                lean: Vec2::ZERO.to_array(),
                kind,
                luck: 0,
            });
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_and_places_agree() {
        // The middle column looks straight ahead, and the horizon is level.
        let far = way(PICTURE.x / 2.0, HORIZON);
        assert!(far.x.abs() < 1e-9 && far.y.abs() < 1e-9);
        assert!(way(900.0, 400.0).x > 0.0 && way(900.0, 400.0).y < 0.0);
        let p = place(3.0, 12.0);
        assert!(View::local(p).distance(DVec2::new(3.0, 12.0)) < 1e-9);
    }
}
