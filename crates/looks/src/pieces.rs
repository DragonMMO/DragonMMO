//! Horns, spines and all else that grows out of the skin. Each is a line from its root to its tip with a thickness, which traits
//! lengthen, turn and bend, and a tube around that.

use std::f32::consts::TAU;

use dragon_core::{lerp, smoothstep};
use glam::{Quat, Vec3};
use world::skin::Piece;

use crate::{Trait, Values};

/// Points on a line, and how thick it is there.
pub type Line = Vec<(Vec3, f32)>;

/// Points between two of the model.
const FINE: usize = 12;

/// A smooth line through some points.
pub fn smooth(points: &[[f32; 4]]) -> Line {
    let at = |i: isize| -> [f32; 4] {
        let last = points.len() as isize - 1;
        // Beyond the ends it goes straight on.
        let mirrored = |end: [f32; 4], next: [f32; 4]| std::array::from_fn(|k| 2.0 * end[k] - next[k]);
        if i < 0 {
            mirrored(points[0], points[1])
        } else if i > last {
            mirrored(points[last as usize], points[last as usize - 1])
        } else {
            points[i as usize]
        }
    };
    let mut line = Line::new();
    for i in 0..points.len() as isize - 1 {
        let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        for step in 0..FINE {
            let t = step as f32 / FINE as f32;
            let p: [f32; 4] = std::array::from_fn(|k| {
                let (a, b, c, d) = (a[k], b[k], c[k], d[k]);
                0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            });
            line.push((Vec3::new(p[0], p[1], p[2]), p[3]));
        }
    }
    let [x, y, z, r] = points[points.len() - 1];
    line.push((Vec3::new(x, y, z), r));
    line
}

/// How a horn differs from that of the model. Angles are in degrees.
struct Bend {
    long: f32,
    thick: f32,
    /// How much of its thickness it keeps up to the tip.
    blunt: f32,
    /// Up and to the front, and away from the head.
    up: f32,
    out: f32,
    /// How far it turns on its way to the tip, in the same directions.
    curl: f32,
    flare: f32,
    /// How wide the turns of a corkscrew are, compared with how thick the horn is.
    twist: f32,
}

/// For the horn on the left side, which is where x is negative.
fn bend(line: &Line, by: &Bend) -> Line {
    let [up, out, curl, flare] = [by.up, by.out, by.curl, by.flare].map(f32::to_radians);
    let far: Vec<f32> = line
        .windows(2)
        .scan(0.0, |far, pair| {
            *far += pair[0].0.distance(pair[1].0);
            Some(*far)
        })
        .collect();
    let whole = far.last().copied().unwrap_or(1.0).max(1e-6);
    let thick = |r: f32| by.thick * line[0].1 * (r / line[0].1).powf(1.0 - 0.6 * by.blunt);
    let mut at = line[0].0;
    let mut bent = vec![(at, thick(line[0].1))];
    for (pair, far) in line.windows(2).zip(&far) {
        let t = far / whole;
        let away = Quat::from_rotation_z(0.6 * flare * t) * Quat::from_rotation_y(-out - flare * t);
        at += away * Quat::from_rotation_x(-up - curl * t) * (pair[1].0 - pair[0].0) * by.long;
        bent.push((at, thick(pair[1].1)));
    }
    if by.twist > 0.0 {
        // Around its own line, as wide as the horn is thick there. Wider turns look like a branch.
        let axis = (at - line[0].0).normalize_or(Vec3::Z);
        let side = axis.cross(Vec3::Y).normalize_or(Vec3::X);
        let other = axis.cross(side);
        for ((p, r), far) in bent[1..].iter_mut().zip(&far) {
            let t = far / whole;
            let (sin, cos) = (TAU * 2.6 * t).sin_cos();
            *p += (side * cos + other * sin) * by.twist * 0.55 * *r * smoothstep(0.0, 0.25, t);
        }
    }
    bent
}

/// The same line, longer and thicker.
fn stretch(line: &Line, long: f32, thick: f32) -> Line {
    let root = line[0].0;
    line.iter().map(|&(p, r)| (root + (p - root) * long, r * thick)).collect()
}

/// The same for something that begins at the skin, and not below it. That is where the second point of the model is. What is
/// below doesn't get longer, or it would come out on the other side of a thin neck or tail.
fn raise(line: &Line, long: f32, thick: f32) -> Line {
    let root = line[FINE].0;
    let long = |i: usize| if i < FINE { long.min(1.0) } else { long };
    line.iter().enumerate().map(|(i, &(p, r))| (root + (p - root) * long(i), r * thick)).collect()
}

/// A spine on the back. Its place on the trunk is a row: the neck ends at 6, and the tail starts at 12.
fn spine(piece: &Piece, line: &Line, v: &Values) -> Option<Line> {
    let (neck, tail) = (smoothstep(8.0, 4.5, piece.at), smoothstep(11.0, 14.0, piece.at));
    let mut high = v[Trait::CrestNeck] * neck + v[Trait::CrestTail] * tail + v[Trait::CrestBack] * (1.0 - neck - tail);
    // Every third one stays, and gets the room of the others.
    let gaps = v[Trait::CrestGaps];
    high *= if piece.nth.is_multiple_of(3) { 1.0 + 0.45 * gaps } else { 1.0 - smoothstep(0.1, 1.0, gaps) };
    if high < 0.06 {
        return None;
    }
    let root = line[FINE].0;
    let up = (root - line[0].0).normalize_or(Vec3::Y);
    let (lean, plates, split) = (v[Trait::CrestLean], v[Trait::CrestPlates], v[Trait::CrestSplit]);
    // Two rows, one on each side of the back.
    let side = if piece.nth.is_multiple_of(2) { 0.62 } else { -0.62 } * split;
    let tilt = Quat::from_rotation_z(-side * 0.85);
    let moved = root + Vec3::X * side * piece.under[0] - up * piece.under[1] * (1.0 - (1.0 - side * side).sqrt());
    let broad = high.powf(0.55) * (1.0 + 0.5 * gaps + 0.35 * split);
    let last = (line.len() - 1) as f32;
    let grown = line.iter().enumerate().map(|(i, &(p, r))| {
        let away = p - root;
        let (rise, back) = (up * away.dot(up), away - up * away.dot(up));
        // See `raise`.
        let high = if i < FINE { high.min(1.0) } else { high };
        let t = i as f32 / last;
        // Broadest below the middle, with straight edges up to the tip.
        let kite = line[0].1 * if t < 0.3 { 1.1 + 0.9 * t / 0.3 } else { 2.0 * ((1.0 - t) / 0.7).powf(1.25) + 0.01 };
        let wide = r + (kite - r) * plates;
        (
            moved
                + tilt * (rise * high * (1.0 + 0.55 * plates) + back * high * (1.0 + lean * (1.0 - 0.8 * plates)) * (1.0 - 0.45 * plates)),
            wide * broad,
        )
    });
    Some(grown.collect())
}

/// The line of a piece on a dragon with these traits, or nothing if it has none. `line` is that of the left one.
pub fn grow(piece: &Piece, line: &Line, v: &Values) -> Option<Line> {
    let horn = |long: f32, share: f32| Bend {
        long,
        thick: v[Trait::HornThickness] * lerp(0.75, 1.0, (long / 0.6).min(1.0)),
        blunt: v[Trait::HornBluntness],
        up: v[Trait::HornSweep] * share,
        out: v[Trait::HornSpread] * share,
        curl: v[Trait::HornCurl] * share,
        flare: v[Trait::HornFlare] * share,
        twist: v[Trait::HornTwist] * share,
    };
    // Short spikes are not as thin as they would be if they only shrank.
    let spike = |long: f32| (long >= 0.05).then(|| stretch(line, long, long.powf(0.7)));
    let new = |long: f32| (long >= 0.05).then(|| raise(line, long, long.powf(0.7)));
    match piece.kind.as_str() {
        "horn_main" => (v[Trait::HornLength] >= 0.05).then(|| bend(line, &horn(v[Trait::HornLength], 1.0))),
        "horn_second" => (v[Trait::SecondHorns] >= 0.05).then(|| bend(line, &horn(v[Trait::SecondHorns], 0.7))),
        "horn_side" | "horn_cheek" => {
            let long = v[if piece.kind == "horn_side" { Trait::SideHorns } else { Trait::CheekHorns }];
            let curl = v[Trait::SideHornCurl];
            let by = Bend { long, thick: long.powf(0.6), blunt: 0.0, up: 0.0, out: 0.0, curl, flare: 0.0, twist: 0.0 };
            (long >= 0.05).then(|| bend(line, &by))
        }
        "nose" => {
            // The front one grows into a horn, and the one behind it follows from far.
            let long = v[Trait::NoseHorn];
            let long = if piece.nth == 0 { long } else { 1.0 + (long - 1.0) * if long < 1.0 { 1.0 } else { 0.4 } };
            (long >= 0.05).then(|| stretch(line, long, long.powf(0.68)))
        }
        "brow" => spike(v[Trait::BrowSpikes]),
        "jaw" => spike(v[Trait::JawSpikes]),
        "chin" => spike(v[Trait::ChinSpikes]),
        "spine" => spine(piece, line, v),
        "mane" => new(v[Trait::Mane]),
        "shoulder" => new(v[Trait::ShoulderSpikes]),
        "scute" => new(v[Trait::Scutes]),
        "joint" => new(v[Trait::JointSpikes]),
        "thorn" => new(v[Trait::TailThorns]),
        "neckspike" => new(v[Trait::NeckSpikes]),
        "tailspike" => new(v[Trait::TailSpikes]),
        "wingspike" => new(v[Trait::WingSpikes]),
        "sickle" => new(v[Trait::TailSickle]),
        "collar" => new(v[Trait::Collar]),
        // Longer ones are hardly thicker.
        "whisker" => (v[Trait::Whiskers] >= 0.05).then(|| raise(line, v[Trait::Whiskers], v[Trait::Whiskers].powf(0.25))),
        "barb" => new(v[Trait::TailBarb]),
        _ => Some(line.clone()),
    }
}

/// How wide a piece is to one side, compared with the other. Plates are thin.
pub fn aspect(piece: &Piece, v: &Values) -> f32 {
    piece.aspect * if piece.kind == "spine" { 1.0 - 0.72 * v[Trait::CrestPlates] } else { 1.0 }
}

/// The corners of a tube around a line, one ring after the other. Rings are equally far from each other.
pub fn tube(piece: &Piece, line: &Line, aspect: f32) -> Vec<Vec3> {
    let mut far = vec![0.0; line.len()];
    for i in 1..line.len() {
        far[i] = far[i - 1] + line[i].0.distance(line[i - 1].0);
    }
    let whole = far[line.len() - 1];
    let mut k = 0;
    let middles: Line = (0..=piece.rings)
        .map(|ring| {
            let there = whole * ring as f32 / piece.rings as f32;
            while k + 2 < line.len() && far[k + 1] < there {
                k += 1;
            }
            let t = ((there - far[k]) / (far[k + 1] - far[k]).max(1e-9)).clamp(0.0, 1.0);
            (line[k].0.lerp(line[k + 1].0, t), lerp(line[k].1, line[k + 1].1, t))
        })
        .collect();
    let last = middles.len() - 1;
    let along = |i: usize| (middles[(i + 1).min(last)].0 - middles[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
    let mut before = along(0);
    let mut side = (piece.side - before * piece.side.dot(before)).normalize_or(before.any_orthonormal_vector());
    let mut corners = Vec::with_capacity(middles.len() * piece.around as usize);
    for (i, &(middle, r)) in middles.iter().enumerate() {
        // The ring turns with the line, so nothing twists where that bends far.
        let ahead = along(i);
        side = Quat::from_rotation_arc(before, ahead) * side;
        side = (side - ahead * side.dot(ahead)).normalize_or(ahead.any_orthonormal_vector());
        before = ahead;
        let other = ahead.cross(side);
        let r = r.max(1e-4);
        corners.extend((0..piece.around).map(|j| {
            let (sin, cos) = (TAU * j as f32 / piece.around as f32).sin_cos();
            middle + (side * cos * aspect + other * sin) * r
        }));
    }
    if piece.sunk > 0.0 {
        let down = (middles[0].0 - middles[1].0).normalize_or_zero() * piece.sunk;
        corners[..piece.around as usize].iter_mut().for_each(|p| *p += down);
    }
    corners
}
