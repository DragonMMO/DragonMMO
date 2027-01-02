//! What a ball of fire throws up where it bursts, and what whoever steers a dragon feels of that.

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::smoothstep;
use protocol::Blast;
use protocol::fireball::Struck;
use world::island::Island;
use world::trunks::Trunks;

use crate::crash::{Felt, Puff, Stuff, stuff};

/// Metres above the ground or water at which one of an adult still throws that up.
const NEAR: f64 = 4.0;
/// Metres at which somebody feels one of an adult, and at which it is as hard as it gets.
const FELT: [f32; 2] = [60.0, 7.0];

/// Metres that sound and the push of the air go in a second.
pub const SOUND: f32 = 343.0;

/// Dust, leaves or water. In the air there is nothing.
pub fn throws(island: &Island, trunks: &Trunks, blast: &Blast) -> Vec<Puff> {
    let size = blast.size;
    let along = blast.velocity - blast.out * blast.velocity.dot(blast.out);
    let puff = |at: DVec3, out: Vec3, stuff: Stuff, strong: f32| Puff {
        at,
        out,
        along: along * 0.12,
        wide: 2.3 * size,
        strong,
        stuff,
        blown: false,
    };
    let mut all = Vec::new();
    match blast.on {
        Struck::Tree => all.push(puff(blast.at, blast.out, Stuff::Leaves, 0.9)),
        Struck::Water => all.push(puff(blast.at, Vec3::Y, Stuff::Water, 1.0)),
        Struck::Land => all.push(puff(blast.at, blast.out, stuff(island, trunks, blast.at, blast.out), 0.85)),
        Struck::Air | Struck::Dragon(_) | Struck::Animal(_) => {}
    }
    if blast.on != Struck::Land && blast.on != Struck::Water {
        let floor = island.floor(blast.at);
        let level = island.water(blast.at.x, blast.at.z).map_or(floor, |level| floor.max(level.into()));
        let share = 1.0 - (blast.at.y - level).max(0.0) / (NEAR * f64::from(size));
        if share > 0.0 {
            let at = blast.at.with_y(level);
            all.push(puff(at, Vec3::Y, stuff(island, trunks, at, Vec3::Y), 0.25 + 0.45 * share as f32));
        }
    }
    all
}

/// What one feels at a place. The air pushes away from the flames.
pub fn feels(blast: &Blast, at: DVec3) -> Option<Felt> {
    let to = (at - blast.at).as_vec3();
    let hard = 0.6 * smoothstep(FELT[0] * blast.size, FELT[1] * blast.size, to.length());
    (hard > 0.02).then(|| Felt { way: to.normalize_or(Vec3::Y), hard })
}

#[cfg(test)]
mod tests {
    use dragon_core::EntityId;

    use super::*;

    #[test]
    fn it_throws_up_what_is_there_and_shakes_whoever_is_near() {
        let island = std::sync::Arc::new(Island::load("../../assets/island".as_ref()).unwrap());
        let trunks = Trunks::new(&island, &world::nature::Nature::read("../../assets/data".as_ref()).unwrap());
        let place = island.place("meadow").unwrap();
        let ground = place.with_y(f64::from(island.height(place.x, place.z)));
        let blast = |at: DVec3, on: Struck| Blast {
            ball: EntityId(3),
            by: EntityId(1),
            at,
            out: Vec3::Y,
            velocity: Vec3::new(50.0, -20.0, 0.0),
            size: 1.0,
            on,
        };
        let hit = throws(&island, &trunks, &blast(ground, Struck::Land));
        assert!(hit.len() == 1 && hit[0].stuff == Stuff::Earth && hit[0].along.y == 0.0, "{hit:?}");
        let above = throws(&island, &trunks, &blast(ground + DVec3::Y * 2.0, Struck::Dragon(EntityId(2))));
        assert!(above.len() == 1 && above[0].strong < hit[0].strong && above[0].at.distance(ground) < 0.1, "{above:?}");
        assert!(throws(&island, &trunks, &blast(ground + DVec3::Y * 30.0, Struck::Air)).is_empty());

        let feels = |far: f64| feels(&blast(ground, Struck::Land), ground + DVec3::X * far);
        let [near, middle] = [5.0, 30.0].map(|far| feels(far).unwrap());
        assert!(near.way.x > 0.9 && near.hard > 1.5 * middle.hard, "{near:?} {middle:?}");
        assert!(feels(80.0).is_none());
    }
}
