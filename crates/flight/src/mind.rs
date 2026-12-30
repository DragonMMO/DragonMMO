//! The reflexes that fly a dragon: a small network that learned it by trying. See the `trainer` crate.
//!
//! It feels its body and the air, knows what it is meant to do, and decides 30 times a second what
//! wings and tail should do. All lengths, speeds and times are in proportion to the size of the
//! dragon, so the same network flies a hatchling and an adult.

use dragon_core::glam::Vec3A;

use crate::anatomy::{ARM, Anatomy, CHEST, GRAVITY, HAND, HEAD, NECK, SPINE, TAIL, WING};
use crate::dragon::{CALM, Dragon, Goal, RANGES, WILLS, will};

/// How many numbers it feels.
pub const SENSES: usize = 62;

/// What it feels as a mirror image would feel it: for each sense, which one takes its place, and its sign.
pub const MIRRORED: [(usize, f32); SENSES] = {
    let mut mirrored = [(0, 1.0); SENSES];
    let mut i = 0;
    while i < SENSES {
        mirrored[i] = (i, 1.0);
        i += 1;
    }
    // Four vectors turn their first part around, and a spin its other two.
    let odd = [0, 3, 6, 9, 13, 14, 15, 16, 17, 18, 19, 20];
    i = 0;
    while i < odd.len() {
        mirrored[odd[i]] = (odd[i], -1.0);
        i += 1;
    }
    // The wings swap places.
    i = 0;
    while i < WING_SENSES {
        mirrored[RIGHT + i] = (RIGHT + WING_SENSES + i, 1.0);
        mirrored[RIGHT + WING_SENSES + i] = (RIGHT + i, 1.0);
        i += 1;
    }
    let first = SENSES - WILLS;
    i = 0;
    while i < WILLS {
        mirrored[first + i] = (first + i, TURNED[i]);
        i += 1;
    }
    mirrored
};
const RIGHT: usize = 24;
const WING_SENSES: usize = 7;

/// The sign of each will in a mirror.
pub const TURNED: [f32; WILLS] = {
    let mut turned = [1.0; WILLS];
    turned[will::ROLL_PITCH] = -1.0;
    turned[will::ROLL_OPEN] = -1.0;
    turned[will::ROLL_STROKE] = -1.0;
    turned[will::TAIL_RIGHT] = -1.0;
    turned
};

/// Everything the reflexes know.
pub fn sense(dragon: &Dragon, anatomy: &Anatomy, goal: &Goal) -> [f32; SENSES] {
    let places = dragon.places(anatomy);
    let chest = places.turn[CHEST].transpose();
    let unit = 1.0 / (GRAVITY * anatomy.size).sqrt();
    let pace = anatomy.pace;
    let up = chest * Vec3A::Y;
    let flow = chest * Vec3A::from(dragon.velocity) * unit;
    let go = chest * Vec3A::from(goal.go) * unit;
    let miss = go - flow;
    // What is far off counts less, so that a wild wish does not blind it.
    let miss = miss / (1.0 + miss.length() * 0.15);
    let spin = chest * places.spin(CHEST) * pace;
    let a = &dragon.angles;
    let (sin, cos) = dragon.beat.sin_cos();
    let mut senses = [0.0; SENSES];
    let body = [
        [up.x, up.y, up.z],
        [flow.x, flow.y, flow.z],
        [go.x, go.y, go.z],
        [miss.x, miss.y, miss.z],
        [spin.x, spin.y, spin.z],
        // What bends to a side.
        [a[SPINE + 1], a[SPINE + 2], a[NECK + 1] + a[NECK + 3]],
        [a[TAIL + 1], a[TAIL + 3], dragon.rates[TAIL + 1] * pace],
        // And what bends up.
        [a[SPINE], a[NECK] + a[NECK + 2] + a[HEAD], a[TAIL] + a[TAIL + 2]],
    ];
    senses[..RIGHT].copy_from_slice(body.as_flattened());
    for side in 0..2 {
        let wing = WING[side];
        let first = RIGHT + side * WING_SENSES;
        senses[first..first + WING_SENSES].copy_from_slice(&[
            a[wing],
            dragon.rates[wing] * pace,
            a[wing + 1],
            a[wing + ARM],
            a[wing + HAND],
            dragon.open[side],
            dragon.give[side],
        ]);
    }
    let rest = [
        sin,
        cos,
        anatomy.growth.ln(),
        goal.effort,
        // Only what is near matters, and the nearer the more.
        1.0 / (1.0 + dragon.above.max(0.0) * 1.5),
        if goal.land { 1.0 } else { 0.0 },
        dragon.load,
        dragon.spread,
        dragon.velocity.y * unit,
    ];
    let first = RIGHT + 2 * WING_SENSES;
    senses[first..first + rest.len()].copy_from_slice(&rest);
    senses[SENSES - WILLS..].copy_from_slice(&dragon.will);
    for sense in &mut senses {
        *sense = if sense.is_finite() { sense.clamp(-50.0, 50.0) } else { 0.0 };
    }
    senses
}

/// Turns an answer of the network into wishes for wings and tail. Zero is a quiet glide.
pub fn wants(answer: &[f32]) -> [f32; WILLS] {
    std::array::from_fn(|i| {
        let [low, high] = RANGES[i];
        (CALM[i] + answer[i] * (high - low) * 0.5).clamp(low, high)
    })
}

/// Adds to each of `to` what comes in from all of `from` through their links. Four at a time is much
/// faster than one by one.
fn spread(from: &[f32], links: &[f32], to: &mut [f32]) {
    let wide = to.len();
    let (fours, rest) = from.as_chunks::<4>();
    let (many, few) = links.split_at(fours.len() * 4 * wide);
    for (x, links) in fours.iter().zip(many.chunks_exact(4 * wide)) {
        let (a, links) = links.split_at(wide);
        let (b, links) = links.split_at(wide);
        let (c, d) = links.split_at(wide);
        add_four(to, *x, a, b, c, d);
    }
    for (x, links) in rest.iter().zip(few.chunks_exact(wide)) {
        add_four(to, [*x, 0.0, 0.0, 0.0], links, links, links, links);
    }
}

fn add_four(to: &mut [f32], x: [f32; 4], a: &[f32], b: &[f32], c: &[f32], d: &[f32]) {
    for ((((y, a), b), c), d) in to.iter_mut().zip(a).zip(b).zip(c).zip(d) {
        *y += a * x[0] + b * x[1] + c * x[2] + d * x[3];
    }
}

/// A network of simple cells in layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    /// How many cells each layer has. The first is what goes in, and the last what comes out.
    pub sizes: Vec<usize>,
    /// For each layer the weights, grouped by where they come from, and then what is added.
    pub weights: Vec<f32>,
}

impl Net {
    pub fn count(sizes: &[usize]) -> usize {
        sizes.windows(2).map(|pair| (pair[0] + 1) * pair[1]).sum()
    }

    /// How many numbers [`Self::run`] writes.
    pub fn cells(&self) -> usize {
        self.sizes.iter().sum()
    }

    /// Fills `cells` layer by layer. It begins with what goes in, and what comes out is at its end.
    pub fn run(&self, cells: &mut [f32]) {
        let (mut weights, mut cells) = (&self.weights[..], cells);
        for (layer, pair) in self.sizes.windows(2).enumerate() {
            let (from, rest) = cells.split_at_mut(pair[0]);
            let to = &mut rest[..pair[1]];
            let (links, more) = weights.split_at(pair[0] * pair[1]);
            to.copy_from_slice(&more[..pair[1]]);
            spread(from, links, to);
            if layer + 2 < self.sizes.len() {
                for y in to {
                    *y /= (1.0 + *y * *y).sqrt();
                }
            }
            weights = &more[pair[1]..];
            cells = rest;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mind {
    pub net: Net,
    /// The usual value of each sense, and one over how much it changes.
    pub middle: [f32; SENSES],
    pub scale: [f32; SENSES],
}

impl Mind {
    /// Reads `assets/data/flight.mind`, which the trainer writes.
    pub fn load(path: impl AsRef<std::path::Path>) -> std::io::Result<Self> {
        let wrong = || std::io::Error::new(std::io::ErrorKind::InvalidData, "this mind fits another body. Train it again");
        Self::read(&std::fs::read(path)?).ok_or_else(wrong)
    }

    /// Reads what [`Self::write`] wrote.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut numbers = bytes.as_chunks().0.iter().copied();
        let mut whole = || numbers.next().map(|b| u32::from_le_bytes(b) as usize);
        if whole()? != MAGIC {
            return None;
        }
        let layers = whole()?;
        let sizes = (0..layers.min(16)).map(|_| whole()).collect::<Option<Vec<_>>>()?;
        if sizes.first() != Some(&SENSES) || sizes.last() != Some(&WILLS) || sizes.iter().any(|&size| size > 4096) {
            return None;
        }
        let rest: Vec<f32> = numbers.map(f32::from_le_bytes).collect();
        if rest.len() != 2 * SENSES + Net::count(&sizes) || rest.iter().any(|x| !x.is_finite()) {
            return None;
        }
        Some(Self {
            middle: std::array::from_fn(|i| rest[i]),
            scale: std::array::from_fn(|i| rest[SENSES + i]),
            net: Net { sizes, weights: rest[2 * SENSES..].to_vec() },
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let head = [MAGIC, self.net.sizes.len()].into_iter().chain(self.net.sizes.iter().copied()).map(|n| (n as u32).to_le_bytes());
        let rest = self.middle.iter().chain(&self.scale).chain(&self.net.weights).map(|x| x.to_le_bytes());
        head.chain(rest).flatten().collect()
    }

    /// The senses as the network wants them.
    pub fn level(&self, senses: &[f32; SENSES]) -> [f32; SENSES] {
        std::array::from_fn(|i| ((senses[i] - self.middle[i]) * self.scale[i]).clamp(-6.0, 6.0))
    }

    /// The answer of the network. It answers for a mirror image too, so it is as good to the left as to the right.
    pub fn answer(&self, senses: &[f32; SENSES], cells: &mut Vec<f32>) -> [f32; WILLS] {
        let count = self.net.cells();
        cells.resize(count, 0.0);
        cells[..SENSES].copy_from_slice(&self.level(senses));
        self.net.run(cells);
        let straight: [f32; WILLS] = std::array::from_fn(|i| cells[count - WILLS + i]);
        cells[..SENSES].copy_from_slice(&self.level(&mirror(senses)));
        self.net.run(cells);
        std::array::from_fn(|i| 0.5 * (straight[i] + TURNED[i] * cells[count - WILLS + i]))
    }

    /// Decides for a dragon in the air.
    pub fn decide(&self, dragon: &mut Dragon, anatomy: &Anatomy, goal: &Goal) {
        dragon.wants = wants(&self.answer(&sense(dragon, anatomy, goal), &mut Vec::new()));
    }
}

const MAGIC: usize = u32::from_le_bytes(*b"wing") as usize;

pub fn mirror(senses: &[f32; SENSES]) -> [f32; SENSES] {
    std::array::from_fn(|i| {
        let (from, sign) = MIRRORED[i];
        senses[from] * sign
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dragon_core::glam::{DVec3, Quat, Vec3};

    /// A dragon and its mirror image have mirrored senses.
    #[test]
    fn senses_have_a_mirror() {
        let anatomy = Anatomy::new(120.0);
        let mut right = Dragon::flying(DVec3::Y * 90.0, Vec3::new(1.5, -0.7, -14.0), Quat::from_scaled_axis(Vec3::new(0.2, 0.4, -0.3)));
        let mut left = Dragon::flying(DVec3::Y * 90.0, Vec3::new(-1.5, -0.7, -14.0), Quat::from_scaled_axis(Vec3::new(0.2, -0.4, 0.3)));
        (right.spin, left.spin) = (Vec3::new(0.3, 0.2, 0.1), Vec3::new(0.3, -0.2, -0.1));
        for i in 0..4 {
            (right.angles[WING[0] + i], left.angles[WING[1] + i]) = (0.1 * i as f32, 0.1 * i as f32);
        }
        for i in [SPINE + 1, SPINE + 2, NECK + 1, TAIL + 1, TAIL + 3] {
            (right.angles[i], left.angles[i]) = (0.07, -0.07);
        }
        (right.will[will::TAIL_RIGHT], left.will[will::TAIL_RIGHT]) = (0.2, -0.2);
        (right.open, left.open) = ([0.8, 0.6], [0.6, 0.8]);
        let go = Vec3::new(4.0, 1.0, -12.0);
        let a = sense(&right, &anatomy, &Goal { go, ..Default::default() });
        let b = sense(&left, &anatomy, &Goal { go: go * Vec3::new(-1.0, 1.0, 1.0), ..Default::default() });
        for (i, (x, y)) in mirror(&a).iter().zip(b).enumerate() {
            assert!((x - y).abs() < 1e-4, "sense {i}: {x} {y}");
        }
    }

    #[test]
    fn a_mind_can_be_written_and_read() {
        let sizes = vec![SENSES, 8, WILLS];
        let weights = (0..Net::count(&sizes)).map(|i| (i as f32 * 0.7).sin()).collect();
        let mind = Mind { net: Net { sizes, weights }, middle: [0.1; SENSES], scale: [2.0; SENSES] };
        let bytes = mind.write();
        assert_eq!(Mind::read(&bytes).as_ref(), Some(&mind));
        assert_eq!(Mind::read(&bytes[..bytes.len() - 4]), None);
    }
}
