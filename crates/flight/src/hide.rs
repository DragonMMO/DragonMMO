//! The outside of a dragon, for what flies against it: its trunk, neck, head and tail, and the skin of its wings.
//!
//! It only needs what others see of a dragon, so whoever draws it finds the same as the simulation.

use dragon_core::glam::{Vec3, Vec3A};

use crate::anatomy::{ARM, Anatomy, HAND, PANELS, WING};
use crate::pose::Pose;
use crate::strike::{Piece, closest, pieces};
use crate::tree::Places;

/// A wing that is closed more than this has no skin to hit. It lies on the flank.
const SPREAD: f32 = 0.2;
/// Pieces of all dragons, see [`pieces`]. The arms and hands of both wings are the last ones.
pub const PIECES: usize = 14;

/// A flat piece of the skin of a wing.
#[derive(Clone, Copy, Debug)]
struct Flap {
    piece: usize,
    /// The middle of its front edge.
    front: Vec3A,
    /// From the front to the back edge, to the side, and out of it. All are 1 long.
    chord: Vec3A,
    side: Vec3A,
    up: Vec3A,
    depth: f32,
    /// Half as wide as it is.
    half: f32,
}

/// All of that in one moment, from the position of the dragon.
#[derive(Clone, Debug)]
pub struct Hide {
    pub pieces: Vec<Piece>,
    /// A ball around each piece: its middle and how far it reaches.
    balls: Vec<(Vec3A, f32)>,
    flaps: Vec<Flap>,
    places: Places,
    low: Vec3A,
    high: Vec3A,
}

/// Where something hits it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Which of its pieces that is.
    pub piece: usize,
    pub at: Vec3A,
    /// Out of the skin there.
    pub out: Vec3A,
}

impl Hide {
    pub fn new(anatomy: &Anatomy, pose: &Pose) -> Self {
        let places = pose.places(anatomy);
        let pieces = pieces(anatomy, &places, pose.open);
        let mut flaps = Vec::with_capacity(2 * PANELS);
        for side in (0..2).filter(|side| pose.open[*side] > SPREAD) {
            let shape = anatomy.wing(side, pose.open[side]);
            for (i, panel) in shape.panels.iter().enumerate() {
                let hand = i >= 3;
                let body = WING[side] + if hand { HAND } else { ARM };
                let [chord, up] = [panel.chord, panel.up].map(|way| places.turn[body] * way);
                flaps.push(Flap {
                    piece: pieces.len() - 4 + 2 * side + usize::from(hand),
                    front: places.point(body, panel.front),
                    chord,
                    side: chord.cross(up),
                    up,
                    depth: panel.depth,
                    half: 0.5 * panel.area / panel.depth,
                });
            }
        }
        let (mut low, mut high) = (Vec3A::MAX, Vec3A::MIN);
        let mut reach = |at: Vec3A, wide: f32| (low, high) = (low.min(at - wide), high.max(at + wide));
        pieces.iter().for_each(|piece| piece.ends.iter().for_each(|end| reach(*end, piece.radius)));
        flaps.iter().for_each(|flap| reach(flap.front + flap.chord * flap.depth, flap.half));
        // A little more than that, because numbers are rounded.
        let ball = |Piece { ends: [a, b], radius, .. }: &Piece| ((*a + *b) * 0.5, (a.distance(*b) * 0.5 + radius) * 1.001 + 0.001);
        let balls = pieces.iter().map(ball).collect();
        Self { pieces, balls, flaps, places, low, high }
    }

    /// Whether something so wide is anywhere near on its way.
    pub fn near(&self, [from, to]: [Vec3A; 2], wide: f32) -> bool {
        from.min(to).cmple(self.high + wide).all() && from.max(to).cmpge(self.low - wide).all()
    }

    /// The first place that something so wide hits on its way.
    pub fn hit(&self, way: [Vec3A; 2], wide: f32) -> Option<Hit> {
        if !self.near(way, wide) {
            return None;
        }
        let [from, to] = way;
        let along = to - from;
        let long = along.length().max(1e-6);
        let mut best: Option<(f32, Hit)> = None;
        let mut take = |far: f32, hit: Hit| {
            if best.as_ref().is_none_or(|(least, _)| far < *least) {
                best = Some((far, hit));
            }
        };
        let (middle, room) = ((from + to) * 0.5, long * 0.5 + wide);
        for (i, (piece, ball)) in self.pieces.iter().zip(&self.balls).enumerate() {
            // Most are far away from it, and this is much quicker.
            if middle.distance_squared(ball.0) > (ball.1 + room).powi(2) {
                continue;
            }
            let (on, there) = closest(way, piece.ends);
            let gap = on.distance(there);
            if gap < piece.radius + wide {
                // From where it is closest, back to where it came through the skin.
                let back = (piece.radius.powi(2) - gap * gap).max(0.0).sqrt();
                let at = on - along * (back / long);
                let out = (at - there).try_normalize().unwrap_or(-along / long);
                take((on - from).length() - back, Hit { piece: i, at: there + out * piece.radius, out });
            }
        }
        for flap in &self.flaps {
            let [a, b] = way.map(|end| (end - flap.front).dot(flap.up));
            if a * b > 0.0 || (a - b).abs() < 1e-6 {
                continue;
            }
            let share = a / (a - b);
            let off = from + along * share - flap.front;
            let (back, side) = (off.dot(flap.chord), off.dot(flap.side));
            if (0.0..flap.depth).contains(&back) && side.abs() < flap.half {
                let out = if a > 0.0 { flap.up } else { -flap.up };
                take(share * long, Hit { piece: flap.piece, at: flap.front + off, out });
            }
        }
        best.map(|(_, hit)| hit)
    }

    /// A place as the body of a piece sees it, and the same the other way round, however that has moved since then.
    pub fn local(&self, piece: usize, at: Vec3A) -> Vec3 {
        let body = self.pieces[piece].body;
        (self.places.turn[body].transpose() * (at - self.places.at[body])).into()
    }

    pub fn point(&self, piece: usize, local: Vec3) -> Vec3A {
        self.places.point(self.pieces[piece].body, local.into())
    }
}

#[cfg(test)]
mod tests {
    use dragon_core::glam::{DVec3, Quat};

    use super::*;
    use crate::anatomy::{ADULT, HATCHLING};
    use crate::dragon::Dragon;
    use crate::strike::Part;

    fn hide(mass: f32) -> (Anatomy, Hide) {
        let anatomy = Anatomy::new(mass);
        let mut pose = Dragon::flying(DVec3::ZERO, Vec3::NEG_Z * 20.0, Quat::IDENTITY).pose();
        pose.open = [1.0; 2];
        let hide = Hide::new(&anatomy, &pose);
        (anatomy, hide)
    }

    #[test]
    fn what_comes_from_behind_hits_the_skin_and_not_the_bones() {
        for mass in [HATCHLING, ADULT] {
            let (anatomy, hide) = hide(mass);
            assert_eq!(hide.pieces.len(), PIECES);
            let v = |x: f32, y: f32, z: f32| Vec3A::new(x, y, z) * anatomy.size;
            // Down on its back.
            let hit = hide.hit([v(0.0, 3.0, -1.0), v(0.0, 0.0, -1.0)], 0.0).unwrap();
            let piece = &hide.pieces[hit.piece];
            let (on, there) = closest([hit.at, hit.at], piece.ends);
            assert!(piece.part == Part::Body && hit.out.y > 0.8, "{hit:?}");
            assert!((on.distance(there) - piece.radius).abs() < 0.05 * anatomy.size, "{hit:?}");
            assert_eq!(hide.hit([v(0.0, 6.0, -1.0), v(0.0, 5.0, -1.0)], 0.0), None);
        }
    }

    #[test]
    fn nothing_flies_through_the_skin_of_an_open_wing() {
        let (anatomy, hide) = hide(ADULT);
        let mut wings = 0;
        // Straight up through where the skin of both wings is, far from all bones.
        for side in [-1.0, 1.0] {
            for x in 6..14 {
                let at = Vec3A::new(side * x as f32 * 0.35, 0.0, 0.6) * anatomy.size;
                let way = Vec3A::Y * 6.0 * anatomy.size;
                if let Some(hit) = hide.hit([at - way, at + way], 0.0) {
                    assert!(hide.pieces[hit.piece].part == Part::Wing && hit.out.y < -0.3, "{hit:?}");
                    assert_eq!(hide.pieces[hit.piece].body >= WING[1], side < 0.0, "it is the other wing");
                    wings += 1;
                }
            }
        }
        assert!(wings >= 12, "only {wings} of 16 hit a wing");
    }

    #[test]
    fn a_place_on_the_skin_moves_with_it() {
        let (anatomy, before) = hide(ADULT);
        let mut pose = Dragon::flying(DVec3::ZERO, Vec3::NEG_Z * 20.0, Quat::from_rotation_y(0.4)).pose();
        pose.angles[WING[0]] = -0.5;
        let after = Hide::new(&anatomy, &pose);
        for (i, piece) in before.pieces.iter().enumerate() {
            let local = before.local(i, piece.ends[1]);
            assert!(before.point(i, local).distance(piece.ends[1]) < 1e-3);
            assert!(after.point(i, local).distance(after.pieces[i].ends[1]) < 0.35 * anatomy.size, "{i}");
        }
    }
}
