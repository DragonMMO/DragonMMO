//! Streams on their way down, over cliffs as waterfalls.

use bytemuck::{Pod, Zeroable};
use dragon_core::{lerp, smoothstep};
use glam::{Vec2, Vec3};
use world::fresh::{ACROSS, BEYOND, DEEPEST};
use world::island::Island;
use world::noise::{hash, unit};

use crate::water::Ripple;

const GRAVITY: f32 = 9.81;
/// Drops don't fall faster than this.
const FASTEST: f32 = 30.0;
/// Rows before and after a place that say how steep it is there.
const AROUND: usize = 2;

/// A bit of spray at a waterfall, as a soft picture that always faces the eye.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub struct Puff {
    position: [f32; 3],
    size: f32,
    much: f32,
    luck: f32,
}

pub const PUFF: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: size_of::<Puff>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32, 3 => Float32],
};

/// A place on the line of a stream.
struct Spot {
    at: Vec2,
    way: Vec2,
    width: f32,
    level: f32,
    /// Metres that the stream falls per metre around here.
    fall: f32,
    /// One of the points that the line is made of.
    own: bool,
}

struct Row {
    at: Vec2,
    way: Vec2,
    half: f32,
    high: [f32; ACROSS],
    seconds: f32,
    fallen: f32,
    sheet: f32,
}

/// Every metre of the line.
fn spots(line: &[[f32; 4]]) -> Vec<Spot> {
    let last = line.len() - 1;
    let way = |i: usize| {
        let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(last)]);
        Vec2::new(b[0] - a[0], b[2] - a[2]).normalize_or(Vec2::X)
    };
    let mut spots = Vec::new();
    for i in 0..last {
        let (a, b) = (line[i], line[i + 1]);
        let long = Vec2::new(b[0] - a[0], b[2] - a[2]).length();
        let steps = long.ceil().max(1.0) as usize;
        let (before, after) = (line[i.saturating_sub(1)], line[(i + 2).min(last)]);
        let far = Vec2::new(after[0] - before[0], after[2] - before[2]).length().max(1.0);
        let fall = ((a[1] - b[1]) / long.max(0.5)).max((before[1] - after[1]) / far);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            spots.push(Spot {
                at: Vec2::new(a[0], a[2]).lerp(Vec2::new(b[0], b[2]), t),
                way: way(i).lerp(way(i + 1), t).normalize_or(Vec2::X),
                width: lerp(a[3], b[3], t),
                level: lerp(a[1], b[1], t),
                fall,
                own: k == 0,
            });
        }
    }
    let end = line[last];
    spots.push(Spot { at: Vec2::new(end[0], end[2]), way: way(last), width: end[3], level: end[1], fall: 0.0, own: true });
    spots
}

fn across(k: usize) -> f32 {
    k as f32 * 2.0 / (ACROSS - 1) as f32 - 1.0
}

/// Follows the water down. It runs over the ground, and leaves it where the ground falls away faster
/// than water can.
fn run(island: &Island, line: &[[f32; 4]], spray: &mut Vec<Puff>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut top = line[0][1];
    let mut before = Vec2::new(line[0][0], line[0][2]);
    // Metres per second downwards, seconds on the way, and metres since it began to fall.
    let (mut sinking, mut seconds, mut fallen) = (0.0f32, 0.0f32, 0.0f32);
    let mut half = line[0][3] / 2.0 + BEYOND;
    let (mut flying, mut kept) = (false, true);
    let mut next_puff = 8.0;
    for spot in spots(line) {
        let step = spot.at.distance(before).max(0.05);
        before = spot.at;
        let steep = spot.fall > 0.55;
        // It fans out on the way down, here more and there less.
        let luck = unit(hash((spot.at.x / 3.0) as i32, (spot.at.y / 3.0) as i32, 91));
        let fan = if steep || flying { (0.8 + 0.022 * fallen.min(150.0)) * (0.7 + 0.6 * luck) } else { BEYOND };
        half = lerp(half, spot.width / 2.0 + fan, 0.4);
        let side = Vec2::new(-spot.way.y, spot.way.x) * half;
        let mut bare = [0.0; ACROSS];
        let beds: [f32; ACROSS] = std::array::from_fn(|k| {
            let p = spot.at + side * across(k);
            bare[k] = island.bare_height(p.x.into(), p.y.into());
            let bed = spot.level.min(bare[k] + DEEPEST);
            // Over cliffs it runs on the rock, and elsewhere around it.
            if steep || flying { bed.max(island.height(p.x.into(), p.y.into()) + 0.08) } else { bed }
        });
        let at_sea = bare[ACROSS / 2] < -0.3;
        let middle = beds[ACROSS / 2];
        let floor = middle.max(beds[1].max(beds[3]).min(middle + 0.6)).min(top);
        let floor = if at_sea { floor.max(0.0) } else { floor };
        let pace = (0.6 + 4.0 * spot.fall.max(0.0).sqrt()).min(if flying || steep { 3.0 } else { 4.0 });
        let time = step / pace;
        let free = top + sinking * time - GRAVITY / 2.0 * time * time;
        let old = top;
        // Until then it runs over its bed, see `brook` in the shader.
        let mut sheet = smoothstep(1.0, 2.0, (top - floor) / step);
        let high;
        if (steep || flying) && free > floor + 0.35 {
            flying = true;
            sinking = (sinking - GRAVITY * time).max(-FASTEST);
            seconds += time;
            top = free;
            sheet = 1.0;
            high = std::array::from_fn(|k| free - 0.3 * across(k) * across(k));
        } else {
            let down = top - floor;
            seconds += if flying { time.min(down / 8.0) } else { step.hypot(down) / (pace + 2.0 * down.min(3.0)) };
            sinking = if steep { (-down / time).max(-pace) } else { 0.0 };
            sheet = if flying { 1.0 } else { sheet };
            top = floor;
            high = if steep || flying { beds.map(|bed| bed.clamp(floor - 0.8, floor + 0.2)) } else { beds.map(|bed| bed.min(floor)) };
            flying = false;
        }
        let at = |y: f32| Vec3::new(spot.at.x, y, spot.at.y);
        if steep || flying || sheet > 0.5 {
            fallen += old - top;
            while fallen > next_puff {
                let i = (next_puff / 8.0) as u32;
                spray.push(Puff {
                    position: at(top + fallen - next_puff).to_array(),
                    size: 2.5 + (next_puff * 0.05).min(6.0),
                    much: 0.12,
                    luck: unit(hash(spot.at.x as i32, spot.at.y as i32, i)),
                });
                next_puff += 8.0;
            }
        } else if fallen > 0.0 {
            splash(at(top), fallen, spray);
            (fallen, next_puff) = (0.0, 8.0);
        }
        let special = steep || flying || high.iter().any(|y| (y - spot.level).abs() > 0.05);
        if spot.own || special || kept {
            rows.push(Row { at: spot.at, way: spot.way, half, high, seconds, fallen, sheet });
        }
        kept = special;
        // The sea takes it from here.
        if at_sea && !flying && top < 0.4 {
            splash(at(top), fallen, spray);
            break;
        }
    }
    rows
}

/// Spray where water ends its fall.
fn splash(foot: Vec3, fallen: f32, spray: &mut Vec<Puff>) {
    if fallen < 4.0 {
        return;
    }
    let seed = |i: usize, k: u32| unit(hash(foot.x as i32 * 31 + i as i32, foot.z as i32, k));
    for i in 0..(5.0 + fallen / 6.0).min(26.0) as usize {
        let angle = seed(i, 1) * std::f32::consts::TAU;
        let out = seed(i, 2).sqrt() * (1.5 + fallen * 0.10).min(14.0);
        let up = seed(i, 3) * seed(i, 6) * (1.0 + fallen * 0.16).min(20.0);
        spray.push(Puff {
            position: (foot + Vec3::new(angle.cos() * out, up, angle.sin() * out)).to_array(),
            size: (2.2 + fallen * 0.09).min(12.0) * (0.7 + 0.8 * seed(i, 4)),
            much: (0.10 + fallen / 700.0).min(0.20),
            luck: seed(i, 5),
        });
    }
}

/// How much of the water at a place belongs to the lake. Rivers begin and end in it at its level.
fn in_lake(island: &Island, at: Vec2, high: f32) -> f32 {
    let lake = &island.info.lake;
    let off = (at - Vec2::from(lake.middle)).abs() - Vec2::from(lake.size);
    if off.max_element() > 0.0 { 0.0 } else { smoothstep(0.5, 0.08, (high - lake.level).abs()) }
}

/// Adds the surface of a stream to a mesh.
pub fn add(island: &Island, line: &[[f32; 4]], points: &mut Vec<Ripple>, indices: &mut Vec<u32>, spray: &mut Vec<Puff>) {
    let base = points.len() as u32;
    let rows = run(island, line, spray);
    // Over some metres, because the ground is never even.
    let middle = |row: &Row| row.high.iter().sum::<f32>() / ACROSS as f32;
    let fall = |i: usize| {
        let (a, b) = (&rows[i.saturating_sub(AROUND)], &rows[(i + AROUND).min(rows.len() - 1)]);
        (middle(a) - middle(b)).max(0.0) / a.at.distance(b.at).max(0.1)
    };
    let mut along = 0.0;
    for (i, row) in rows.iter().enumerate() {
        let (a, b) = (&rows[i.saturating_sub(1)], &rows[(i + 1).min(rows.len() - 1)]);
        let long = a.at.distance(b.at).max(0.1);
        let side = Vec2::new(-row.way.y, row.way.x) * row.half;
        along += a.at.distance(row.at).hypot(middle(a) - middle(row));
        let whole = fall(i);
        for k in 0..ACROSS {
            let fall = (a.high[k] - b.high[k]).max(0.0) / long;
            let p = row.at + side * across(k);
            points.push(Ripple {
                position: [p.x, row.high[k] + 0.02, p.y],
                flow: (row.way * (0.5 + 5.0 * fall.sqrt()).min(6.0)).to_array(),
                run: [whole, across(k) * row.half, along],
                lake: in_lake(island, p, row.high[k]),
                sheet: [across(k), row.seconds, row.fallen, row.sheet],
            });
        }
        if i > 0 {
            for k in 0..ACROSS as u32 - 1 {
                let b = base + i as u32 * ACROSS as u32 + k;
                let a = b - ACROSS as u32;
                indices.extend([a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_run_on_the_ground_or_fall() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/island");
        let island = Island::load(&folder).unwrap();
        let (mut highest, mut count) = (0.0f32, 0);
        for river in &island.info.rivers {
            let mut spray = Vec::new();
            let rows = run(&island, &river.line, &mut spray);
            count += rows.len();
            for pair in rows.windows(2) {
                let middle = |row: &Row| row.high[ACROSS / 2];
                assert!(middle(&pair[1]) < middle(&pair[0]) + 1.1, "water runs up at {}", pair[1].at);
            }
            for row in &rows {
                highest = highest.max(row.fallen);
                let above = row.high[ACROSS / 2] - island.height(row.at.x.into(), row.at.y.into()).max(0.0);
                assert!(row.sheet > 0.0 || above < 1.3, "{above} m above the ground at {}", row.at);
            }
        }
        assert!(highest > 25.0, "{highest}");
        assert!(count < 80_000, "{count}");
    }

    /// Whoever drinks has to meet the water that one sees.
    #[test]
    fn fresh_water_looks_as_high_as_the_island_says() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/island");
        let island = Island::load(&folder).unwrap();
        let (points, indices, _) = crate::water::fresh(&island);
        // The triangles of the water, by the squares of 8 m that they touch.
        let mut squares: std::collections::HashMap<[i32; 2], Vec<[Vec3; 3]>> = Default::default();
        let square = |p: Vec3| [p.x, p.z].map(|x| (x / 8.0).floor() as i32);
        for corners in indices.as_chunks::<3>().0 {
            let corners = [0, 1, 2].map(|i| Vec3::from(points[corners[i] as usize].position));
            let [low, high] = [corners[0].min(corners[1]).min(corners[2]), corners[0].max(corners[1]).max(corners[2])].map(square);
            for x in low[0]..=high[0] {
                (low[1]..=high[1]).for_each(|z| squares.entry([x, z]).or_default().push(corners));
            }
        }
        let drawn = |p: Vec2| {
            let near = squares.get(&square(Vec3::new(p.x, 0.0, p.y))).into_iter().flatten();
            let heights = near.filter_map(|corners| {
                let [a, b, c] = corners.map(|p| Vec2::new(p.x, p.z));
                let area = (b - a).perp_dot(c - a);
                let (u, v) = ((p - a).perp_dot(c - a) / area, (b - a).perp_dot(p - a) / area);
                let inside = area.abs() > 1e-9 && u > -1e-3 && v > -1e-3 && u + v < 1.001;
                inside.then(|| corners[0].y + (corners[1].y - corners[0].y) * u + (corners[2].y - corners[0].y) * v)
            });
            heights.max_by(f32::total_cmp)
        };
        let mut off = Vec::new();
        for part in island.info.rivers.iter().flat_map(|river| river.line.windows(2).step_by(3)) {
            let [a, b] = [part[0], part[1]].map(|p| Vec2::new(p[0], p[2]));
            let side = (b - a).normalize().perp() * (part[0][3] / 2.0);
            for share in [-0.95, -0.7, -0.4, 0.4, 0.7, 0.95] {
                let p = a.lerp(b, 0.4) + side * share;
                let deep = |level: &f32| *level > island.height(p.x.into(), p.y.into()) + 0.12;
                if let Some(level) = island.fresh(p.x.into(), p.y.into()).filter(deep) {
                    off.push(drawn(p).map_or(9.0, |drawn| (drawn - level).abs()));
                }
            }
        }
        off.sort_by(f32::total_cmp);
        let part = |share: f32| off[((off.len() - 1) as f32 * share) as usize];
        assert!(off.len() > 5000 && part(0.9) < 0.04 && part(0.98) < 0.10, "{} {}", part(0.9), part(0.98));
    }
}
