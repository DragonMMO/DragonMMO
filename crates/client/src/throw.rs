//! Where a ball of fire is meant to go: to whatever the player sees right above the own dragon, a little above the middle
//! of the picture. That is also about where the dragon flies. The camera is behind it, so the way of the ball only gets
//! there if somebody finds out how far away that is.
//!
//! Nobody aims for the player. Others only decide how far away the place is, and never where it is in the picture.

use flight::anatomy::size_of;
use glam::{DVec3, Quat, Vec3};
use protocol::{Dragon, Snapshot};
use render::Camera;
use sim::Land;

/// Metres of the longest way, and to where a ball goes if there is nothing. It flies in an arc, and comes back to the
/// middle of that there.
const FAR: f64 = 500.0;
const SKY: f64 = 160.0;
/// Radians from that way in which somebody counts.
const NEAR: f32 = 0.25;
/// Metres above the back of a dragon, and above the feet of a sheep or a deer.
const MIDDLE: f64 = 0.5;

/// Whether something solid or water is at a place, or leaves.
fn solid(land: &Land, at: DVec3) -> bool {
    let island = &land.island;
    if island.in_cave(at) {
        return false;
    }
    let (height, water) = island.height_and_water(at.x, at.z);
    let low = f64::from(water.unwrap_or(height).max(height));
    at.y < low || at.y < island.floor_above(at, height) || !land.trunks.over(at).is_empty()
}

/// Metres from the eye to the first thing on that way, not nearer than `begin`.
fn ahead(land: &Land, eye: DVec3, way: DVec3, begin: f64) -> f64 {
    let mut free = begin;
    while free < FAR {
        let next = free + 1.0 + 0.02 * free;
        if solid(land, eye + way * next) {
            let (mut free, mut full) = (free, next);
            for _ in 0..7 {
                let middle = (free + full) / 2.0;
                if solid(land, eye + way * middle) { full = middle } else { free = middle }
            }
            return full;
        }
        free = next;
    }
    FAR
}

/// The place that is `over` radians above the middle of the picture. With the free camera it is straight ahead of the
/// dragon.
pub fn target(camera: &Camera, over: f32, free: bool, me: &Dragon, shown: &Snapshot, land: &Land) -> DVec3 {
    if free {
        return me.pose.position + me.pose.ahead().as_dvec3() * SKY;
    }
    let (eye, way) = (camera.eye, camera.turn() * Quat::from_rotation_x(over) * Vec3::NEG_Z);
    // The own dragon and what is beside it are in the way of the eye, but not of the ball.
    let begin = (me.pose.position - eye).as_vec3().dot(way).max(0.0) + 5.0 * size_of(me.mass);
    let far = ahead(land, eye, way.as_dvec3(), f64::from(begin));
    let dragons = shown.dragons.iter().filter(|dragon| dragon.id != me.id).map(|dragon| dragon.pose.position);
    let sheep = shown.sheep.iter().map(|sheep| sheep.position + DVec3::Y * MIDDLE);
    let off = |at: DVec3| {
        let to = (at - eye).as_vec3();
        (to.normalize_or(Vec3::Y).angle_between(way), to.dot(way))
    };
    let near = dragons.chain(sheep).map(off).filter(|(angle, deep)| *angle < NEAR && (begin..far as f32).contains(deep));
    let nothing = if far < FAR { far } else { SKY };
    let far = near.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(nothing, |(_, deep)| deep.into());
    eye + way.as_dvec3() * far
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dragon_core::TICK;
    use protocol::Command;

    use super::*;
    use crate::eye::{Eye, Followed};
    use crate::game::Game;

    #[test]
    fn it_goes_to_what_is_above_the_dragon_in_the_picture() {
        let mut game = Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let place = game.scene.island.place("meadow").unwrap();
        game.send(Command::Move(place + DVec3::Y * 60.0));
        let mut eye = Eye::new(0.0);
        for (pitch, on_the_ground) in [(-0.60, true), (0.5, false)] {
            eye.pitch = pitch;
            for _ in 0..60 {
                game.wait(eye.aim(0.0));
                game.pass(TICK);
            }
            let shown = game.pass(0.0);
            let camera = eye.look(&Followed::new(game.me(&shown)), &game.scene.island, 1.0);
            let at = target(&camera, eye.over(), false, game.me(&shown).unwrap(), &shown, &game.land);
            let to = (at - camera.eye).as_vec3();
            assert!((to.angle_between(camera.ahead()) - eye.over()).abs() < 1e-3);
            let above = at.y - f64::from(game.scene.island.height(at.x, at.z));
            println!("{:.0} m away, and {above:.2} m above the ground", to.length());
            assert_eq!((-0.5..0.1).contains(&above), on_the_ground, "{above}");
            assert!(on_the_ground || (f64::from(to.length()) - SKY).abs() < 1.0);
        }
    }
}
