//! Where things are on the island, before water shapes it.
//!
//! The wind comes from the west, so the high sea cliffs and the mountains stand there. In the
//! south-west lies a tableland with canyons, and in the north-east a low forest with hundreds of
//! needles of rock, which also stand in the sea. The land falls towards the south-east, with a
//! lake, a river, a meadow and a bay with a beach.

use dragon_core::{lerp, smoothstep};
use glam::DVec2;
use world::noise::{layered, noise, ridged};

pub const SEED: u32 = 20261;
pub const PEAK: f32 = 1080.0;
pub const SUMMIT: DVec2 = DVec2::new(-760.0, -620.0);
pub const LAKE: DVec2 = DVec2::new(620.0, 330.0);
pub const LAKE_SIZE: DVec2 = DVec2::new(330.0, 215.0);
pub const LAKE_LEVEL: f32 = 15.0;
pub const BAY: DVec2 = DVec2::new(1650.0, 2380.0);
pub const NEEDLES: DVec2 = DVec2::new(2050.0, -1900.0);
pub const TABLE: DVec2 = DVec2::new(-1650.0, 2000.0);
/// The second summit, which stands over the northern cliffs.
const HORN: DVec2 = DVec2::new(-1980.0, -1780.0);

/// Crests, as their ends and how high they rise there.
const ARMS: [([DVec2; 2], [f32; 2]); 6] = [
    ([SUMMIT, DVec2::new(-2350.0, 520.0)], [1.0, 0.45]),
    ([SUMMIT, DVec2::new(780.0, -1980.0)], [1.0, 0.40]),
    ([SUMMIT, HORN], [1.0, 0.72]),
    ([HORN, DVec2::new(-2700.0, -2350.0)], [0.72, 0.45]),
    ([DVec2::new(480.0, -1560.0), DVec2::new(1500.0, -820.0)], [0.60, 0.34]),
    ([SUMMIT, DVec2::new(-420.0, 900.0)], [0.9, 0.22]),
];

/// Lone hills: the middle, the radius and the height.
const HILLS: [([f64; 2], f64, f32); 5] = [
    ([-150.0, 1880.0], 430.0, 0.15),
    ([2420.0, 180.0], 460.0, 0.20),
    ([1900.0, 1050.0], 300.0, 0.08),
    ([520.0, 2500.0], 380.0, 0.14),
    ([1180.0, -260.0], 330.0, 0.13),
];

/// Pieces of the land before the sea bent its coast: the middle and the radii.
const PIECES: [([f64; 2], [f64; 2]); 6] = [
    ([-100.0, 0.0], [2950.0, 2500.0]),
    ([2150.0, -1950.0], [1180.0, 1020.0]),
    ([-1720.0, 2120.0], [1330.0, 1130.0]),
    ([-2200.0, -2050.0], [1020.0, 860.0]),
    // Two islands off the coast.
    ([3380.0, 980.0], [300.0, 210.0]),
    ([-3420.0, 260.0], [230.0, 300.0]),
];

fn bend(p: DVec2, size: f64, by: f64, seed: u32) -> DVec2 {
    let q = p / size;
    p + by * DVec2::new(layered(q, 3, SEED + seed).into(), layered(q, 3, SEED + seed + 50).into())
}

/// 1 in the middle of a spot and 0 far from it.
fn near(p: DVec2, middle: DVec2, radius: f64) -> f64 {
    (-(p.distance_squared(middle) / radius.powi(2))).exp()
}

/// Roughly the metres from the coast. More than 0 is land.
pub fn coast(p: DVec2) -> f32 {
    let q = bend(bend(p, 1300.0, 460.0, 1), 300.0, 90.0, 2);
    let mut inside = f64::MIN;
    for (middle, size) in PIECES {
        let (middle, size) = (DVec2::from(middle), DVec2::from(size));
        // Islands would lose their shape if they bent as much as the long coasts.
        let q = if size.x < 400.0 { p.lerp(q, 0.35) } else { q };
        let piece = (1.0 - ((q - middle) / size).length()) * size.min_element();
        let soft = 260.0;
        let h = (soft - (inside - piece).abs()).max(0.0) / soft;
        inside = inside.max(piece) + h * h * soft * 0.25;
    }
    let bay = 900.0 * near(q, BAY, 640.0);
    let coves = 380.0 * near(q, DVec2::new(2750.0, -700.0), 360.0)
        + 420.0 * near(q, DVec2::new(-900.0, -2650.0), 300.0)
        + 520.0 * near(q, DVec2::new(-2900.0, 1250.0), 330.0)
        + 480.0 * near(q, DVec2::new(-60.0, 2850.0), 300.0);
    let small = f64::from(layered(p / 90.0, 3, SEED + 3)) * 26.0;
    let land = inside - bay - coves + small;
    land.min(fjord(p) + small * 0.6) as f32
}

/// Metres from the water of the fjord, which cuts from the north to the foot of the mountains.
fn fjord(p: DVec2) -> f64 {
    const WAY: [[f64; 3]; 5] =
        [[-820.0, -3600.0, 330.0], [-1010.0, -2700.0, 190.0], [-760.0, -2230.0, 150.0], [-900.0, -1880.0, 120.0], [-640.0, -1640.0, 60.0]];
    along(bend(p, 330.0, 90.0, 19), &WAY)
}

/// Metres to the edge of a band, whose points have half their width as the third number.
fn along(p: DVec2, way: &[[f64; 3]]) -> f64 {
    let mut away = f64::MAX;
    for pair in way.windows(2) {
        let (a, b) = (DVec2::new(pair[0][0], pair[0][1]), DVec2::new(pair[1][0], pair[1][1]));
        let t = ((p - a).dot(b - a) / a.distance_squared(b)).clamp(0.0, 1.0);
        away = away.min(p.distance(a.lerp(b, t)) - (pair[0][2] + (pair[1][2] - pair[0][2]) * t));
    }
    away
}

fn cove(p: DVec2) -> f32 {
    noise(p / 330.0, SEED + 6)
}

/// 1 where the sea has cut cliffs, and 0 at beaches.
pub fn cliffs(p: DVec2) -> f32 {
    let around = f64::from(noise(p / 800.0, SEED + 5)) * 320.0;
    let west = smoothstep(250.0, -650.0, (p.x + 0.30 * p.y + around) as f32);
    let south = smoothstep(500.0, 100.0, (p.x + around) as f32) * smoothstep(900.0, 1500.0, p.y as f32);
    let north = smoothstep(-1500.0, -1900.0, (p.y + 0.5 * around) as f32) * smoothstep(1500.0, 900.0, (p.x + around) as f32);
    let isles = smoothstep(620.0, 480.0, p.distance(DVec2::new(3380.0, 980.0)) as f32);
    // Here and there a small beach between the walls.
    let gap = smoothstep(0.34, 0.52, cove(p));
    let fjord = smoothstep(420.0, 200.0, fjord(p) as f32);
    (west.max(north).max(south).max(isles) * (1.0 - gap)).max(fjord)
}

/// 1 on the tableland.
pub fn table(p: DVec2) -> f32 {
    // Notches and spurs all around its edge.
    let q = bend(bend(p, 700.0, 330.0, 15), 190.0, 75.0, 14);
    let r = ((q - TABLE) / DVec2::new(1330.0, 1080.0)).length();
    smoothstep(1.04, 0.95, r as f32)
}

/// 1 among the needles.
pub fn needles(p: DVec2) -> f32 {
    let q = bend(p, 600.0, 170.0, 16);
    let r = ((q - NEEDLES) / DVec2::new(1330.0, 1080.0)).length();
    smoothstep(1.0, 0.62, r as f32)
}

/// How far the canyon is, in metres. Its river comes from the mountains.
fn canyon(p: DVec2) -> f64 {
    const MAIN: [[f64; 3]; 6] = [
        [-820.0, 560.0, 0.0],
        [-1010.0, 1050.0, 0.0],
        [-1420.0, 1480.0, 0.0],
        [-1390.0, 2010.0, 0.0],
        [-1830.0, 2440.0, 0.0],
        [-1760.0, 3300.0, 0.0],
    ];
    const SIDE: [[f64; 3]; 3] = [[-1400.0, 1930.0, 0.0], [-1000.0, 2160.0, 0.0], [-830.0, 2480.0, 0.0]];
    const WEST: [[f64; 3]; 3] = [[-1420.0, 1500.0, 0.0], [-1880.0, 1560.0, 0.0], [-2230.0, 1830.0, 0.0]];
    let q = bend(p, 260.0, 105.0, 18);
    along(q, &MAIN).min(along(q, &SIDE) + 25.0).min(along(q, &WEST) + 20.0)
}

/// How fast the land rises, from 0 to about 1.
pub fn uplift(p: DVec2) -> f32 {
    let q = bend(p, 720.0, 210.0, 7);
    let r = q.distance(SUMMIT);
    let peak = (-(r / 640.0).powf(1.5)).exp() as f32 + 0.62 * (-(q.distance(HORN) / 430.0).powf(1.5)).exp() as f32;
    let broad = (-(r / 1750.0).powi(2)).exp() as f32;
    let mut arms = 0f32;
    for ([a, b], [from, to]) in ARMS {
        let t = ((q - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        let away = q.distance(a + (b - a) * t);
        arms = arms.max(lerp(from, to, t as f32) * (-(away / 330.0).powi(2)).exp() as f32);
    }
    let hills: f32 = HILLS.into_iter().map(|(at, radius, high)| high * near(q, at.into(), radius) as f32).sum();
    let uneven = 1.0 + 0.55 * layered(p / 430.0, 4, SEED + 11);
    // The land stays low behind the beaches.
    let shore = coast(p);
    let gentle = lerp(smoothstep(60.0, 1050.0, shore), 1.0, cliffs(p));
    let low = 1.0 - 0.80 * needles(p);
    let flat = 1.0 - 0.94 * plain(p);
    let table = 0.30 * table(p) * smoothstep(60.0, 260.0, canyon(p) as f32);
    let hills = (0.10 * broad + 0.66 * peak + 0.28 * arms + hills) * (0.10 + 0.90 * gentle) * low;
    (0.020 * flat + flat * hills.max(table)) * uneven.max(0.30)
}

/// 1 on the open land between the lake and the bay, where the herd grazes.
pub fn plain(p: DVec2) -> f32 {
    let q = bend(p, 420.0, 130.0, 45);
    let r = ((q - DVec2::new(985.0, 850.0)) / DVec2::new(620.0, 560.0)).length();
    smoothstep(1.25, 0.70, r as f32)
}

/// How easily water cuts into the ground, around 1.
pub fn soft(p: DVec2) -> f32 {
    let q = bend(p, 300.0, 90.0, 41);
    let bed = 7.0 * (-(canyon(p) / 70.0).powi(2)).exp() as f32;
    (1.5 * layered(q / 210.0, 4, SEED + 43)).exp() * lerp(1.0, 0.35, table(p)) + bed
}

/// Steepest slope that a hill keeps, as metres up per metre along. Hard layers of rock stand as
/// cliffs, and soft ones between them lie as benches.
pub fn hold(p: DVec2, height: f32) -> f32 {
    let tilt = height + 0.05 * p.x as f32 - 0.03 * p.y as f32 + 45.0 * layered(p / 520.0, 3, SEED + 13);
    let layer = layered(DVec2::new(f64::from(tilt) / 74.0, 0.5), 3, SEED + 17);
    let hard = smoothstep(-0.16, 0.26, layer);
    let high = smoothstep(120.0, 620.0, height);
    let hill = lerp(0.62, lerp(1.2, 2.8, high), hard * (0.35 + 0.65 * high));
    // Uneven rock, or every slope at the head of a valley would be the same cone.
    let uneven = (0.55 * layered(p / 120.0, 4, SEED + 14)).exp();
    lerp(hill, 2.6, table(p)) * uneven
}

/// Cuts the tableland to an even height, with a step in its walls. Where one place is higher than
/// another it stays so, or rivers would run uphill.
pub fn flatten(p: DVec2, height: f32) -> f32 {
    let much = table(p);
    if much <= 0.0 {
        return height;
    }
    let uneven = layered(p / 640.0, 3, SEED + 20);
    let top = 236.0 + 46.0 * uneven;
    let soft = 26.0;
    let h = (soft - (height - top).abs()).max(0.0) / soft;
    // The top still rises a little where the hills were high.
    let flat = height.min(top) - h * h * soft * 0.25 + (height - top).max(0.0) * 0.05;
    let step = 92.0;
    let t = (flat + 30.0 * layered(p / 480.0, 2, SEED + 21)) / step;
    let f = t - t.floor();
    let bench = (smoothstep(0.40, 0.62, f) - f) * step * 0.80;
    let keep = smoothstep(8.0, 40.0, flat) * smoothstep(top - 6.0, top - 40.0, flat);
    lerp(height, flat + bench * keep, much)
}

/// The land before any water has run over it.
pub fn start(p: DVec2) -> f32 {
    let inland = smoothstep(0.0, 900.0, coast(p));
    let canyon = 1.0 - 0.8 * (-(canyon(p) / 130.0).powi(2)).exp() as f32;
    (30.0 * uplift(p) * (0.6 + ridged(p / 380.0, 4, SEED + 19)) + 9.0 * inland * (1.0 + layered(p / 150.0, 4, SEED + 23))) * canyon
}

/// Inside the lake it is less than 1.
pub fn lake(p: DVec2) -> f32 {
    let q = bend(p, 330.0, 105.0, 29);
    ((q - LAKE) / LAKE_SIZE).length() as f32
}

/// The sea floor, and the highest that land can be at some distance from the coast.
pub fn shore(p: DVec2, coast: f32, cliffs: f32) -> f32 {
    let rough = layered(p / 38.0, 4, SEED + 31);
    let beach = if coast < 0.0 {
        coast * 0.022 - smoothstep(-230.0, -620.0, coast) * 34.0
    } else {
        // A flat beach, and a low bank behind it.
        coast * 0.034 + (coast - 85.0 + 24.0 * rough).max(0.0) * 0.16 + (coast - 190.0).max(0.0) * 0.9
    };
    let steps = layered(p / 26.0, 3, SEED + 37);
    // Deep notches and buttresses, so the wall is never one long curtain.
    let folds = layered(p / 120.0, 3, SEED + 38);
    // The floor of the sea changes slowly from beaches to walls.
    let cliffs = if coast < 0.0 { cliffs.max(smoothstep(0.75, 0.10, cove(p)) * smoothstep(-5.0, -90.0, coast) * 0.9) } else { cliffs };
    let cliff = if coast < 0.0 {
        -2.2 + coast * 0.13 - smoothstep(-70.0, -330.0, coast) * 17.0 + 2.6 * rough
    } else {
        // Rocks at the foot, then a wall.
        let in_from = coast + 13.0 * steps + 30.0 * folds;
        (coast + 7.0 * rough).max(0.0) * 0.32 - 1.0 + (in_from - 12.0).max(0.0) * 3.6 + (in_from - 70.0).max(0.0) * 5.0
    };
    lerp(beach, cliff, if coast < 0.0 { cliffs } else { smoothstep(0.25, 0.75, cliffs) })
}

/// A tower of rock.
#[derive(Clone, Copy, Debug)]
pub struct Needle {
    pub at: DVec2,
    /// Radius of its foot, before the scree.
    pub radius: f32,
    /// Height of its top above the sea.
    pub top: f32,
    seed: u32,
}

/// Steepness of a needle's walls.
const WALL: f32 = 5.2;

impl Needle {
    pub fn new(at: DVec2, radius: f32, top: f32, seed: u32) -> Self {
        Self { at, radius, top, seed }
    }

    pub fn reach(&self) -> f64 {
        f64::from(self.radius) * 1.5 + 30.0
    }

    /// The height of its surface, which goes far below the ground outside. `base` is the ground.
    pub fn height(&self, p: DVec2, base: f32) -> f32 {
        let round = p - self.at;
        // Upright buttresses: the outline bends, and the same all the way up.
        let q = round / f64::from(self.radius);
        let folds = layered(q * 1.5 + 40.0, 3, self.seed) * 0.62;
        let ribs = layered(p / 9.0, 2, self.seed + 5) * 1.5;
        let away = round.length() as f32 * (1.0 + folds) + ribs;
        let slim = self.radius - away;
        // Walls with shoulders where a softer layer has worn back.
        let wall = (slim - 6.0) * WALL;
        let up = wall / (self.top - base).max(1.0);
        let shoulder = 7.0 * smoothstep(0.50, 0.62, up) + 5.0 * smoothstep(0.80, 0.86, up);
        let wall = (slim - 6.0 - shoulder * 0.8).max((slim - 6.0).min(0.0)) * WALL;
        let dome = self.top - (away / self.radius).powi(2) * 9.0 + 3.0 * layered(p / 15.0, 3, self.seed + 9);
        // Fallen blocks lean against the foot.
        let foot = base + 10.0 + if slim < 6.0 { (slim - 6.0) * 0.80 } else { wall };
        let soft = 9.0;
        let h = (soft - (foot - dome).abs()).max(0.0) / soft;
        foot.min(dome) - h * h * soft * 0.25
    }
}

/// Pillars that stand alone in the sea off the cliffs: east, south, radius and top.
pub const STACKS: [[f64; 4]; 12] = [
    [-3080.0, -520.0, 34.0, 96.0],
    [-3150.0, -430.0, 22.0, 58.0],
    [-3010.0, 760.0, 30.0, 82.0],
    [-3230.0, 1720.0, 40.0, 128.0],
    [-3290.0, 1840.0, 24.0, 64.0],
    [-3150.0, 2480.0, 33.0, 104.0],
    [-1720.0, 3480.0, 36.0, 112.0],
    [-1560.0, 3540.0, 25.0, 70.0],
    [-700.0, -2950.0, 34.0, 118.0],
    [-560.0, -3010.0, 22.0, 60.0],
    [-3260.0, -1500.0, 38.0, 122.0],
    [120.0, -2880.0, 28.0, 84.0],
];

/// Places where a needle may stand, with a gap between them. Whether it does depends on the land.
pub fn needle(x: i32, z: i32) -> Option<Needle> {
    let [dx, dz, chance, size, high, slim] = world::noise::cell(x, z, SEED + 90);
    let p = (DVec2::new(x.into(), z.into()) + 0.12 + 0.76 * DVec2::new(dx.into(), dz.into())) * NEEDLE_GAP;
    let much = needles(p);
    let coast = coast(p);
    let crowd = smoothstep(-0.45, 0.15, noise(p / 380.0, SEED + 91));
    if chance > smoothstep(0.0, 0.35, much) * lerp(0.35, 0.97, crowd) || coast < -420.0 {
        return None;
    }
    let top = lerp(60.0, 330.0, high.powf(1.4) * lerp(0.5, 1.0, crowd) * lerp(0.45, 1.0, much))
        * lerp(0.55, 1.0, smoothstep(-300.0, 160.0, coast));
    // Tall ones need a broad foot, and some are little more than a spike.
    let radius = top / WALL + lerp(8.0, 46.0, size * size) * lerp(1.0, 0.35, slim * high);
    Some(Needle::new(p, radius, top, SEED ^ world::noise::hash(x, z, 92)))
}

pub const NEEDLE_GAP: f64 = 112.0;
