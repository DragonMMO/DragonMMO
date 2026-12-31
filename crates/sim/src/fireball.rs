//! Balls of fire. One flies almost straight to where its dragon looked, and bursts on the first thing in its way.
//!
//! The flames of that hurt whoever is near, but nobody is thrown off their way, and the one who threw it is never
//! hurt. They light what burns below them, see [`crate::burn`], and toast sheep, see [`crate::hunt`].

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::hurl::ASIDE;
use flight::strike::closest;
use flight::{Anatomy, Around, Mode, Part};
use protocol::fireball::Struck;
use serde::{Deserialize, Serialize};

use crate::breath::{Breath, Mouth};
use crate::combat::{Fighter, LONG, Rules, Shape};
use crate::place::Place;
use crate::sheep::Sheep;
use crate::{Body, Id, Land, NextId};

/// How thick a ball is for what it could hit, in metres.
const THICK: f32 = 0.45;
/// The longest way at once, or it would fly through thin trunks.
const STEP: f32 = 0.6;

/// The numbers for this in `assets/data/combat.ron`. Lengths and speeds are those of an adult.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hurling {
    pub damage: f32,
    pub near: f32,
    pub reach: f32,
    pub again: f32,
    pub costs: f32,
    pub speed: f32,
    pub falls: f32,
    pub lasts: f32,
    pub leaves: f32,
    pub lights: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Ball {
    id: EntityId,
    by: EntityId,
    /// Kilograms of whoever threw it, and how large that one is compared with an adult.
    mass: f32,
    size: f32,
    at: DVec3,
    velocity: Vec3,
    age: f32,
    /// Metres that it has flown through leaves.
    leaves: f32,
}

/// Where a ball burst.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Blast {
    pub ball: EntityId,
    pub by: EntityId,
    pub mass: f32,
    pub size: f32,
    pub at: DVec3,
    pub out: Vec3,
    pub velocity: Vec3,
    pub on: Struck,
    /// The part and the body of the dragon that it hit.
    part: Option<(Part, usize)>,
}

/// All balls in the air, and those that burst in this tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Resource)]
pub(crate) struct Fireballs {
    balls: Vec<Ball>,
    pub blasts: Vec<Blast>,
}

impl Fireballs {
    pub fn shown(&self) -> (Vec<protocol::Ball>, Vec<protocol::Blast>) {
        let ball = |ball: &Ball| {
            let Ball { id, by, size, at, velocity, age, .. } = *ball;
            protocol::Ball { id, by, at, velocity, size, age }
        };
        let blast = |blast: &Blast| {
            let Blast { ball, by, size, at, out, velocity, on, .. } = *blast;
            protocol::Blast { ball, by, at, out, velocity, size, on }
        };
        (self.balls.iter().map(ball).collect(), self.blasts.iter().map(blast).collect())
    }
}

impl Hurling {
    /// How a ball has to leave a mouth to get to a place. It flies as fast as its dragon on top of its own speed, and
    /// a little upwards, as it falls on its way.
    fn throws(&self, anatomy: &Anatomy, mouth: &Mouth, ahead: Vec3, to: DVec3) -> Vec3 {
        // Its middle flies a little above that, or it would burst on the ground some metres before it gets there.
        let to = (to - mouth.at).as_vec3() + Vec3::Y * (0.9 * THICK * anatomy.growth);
        let limit = |way: Vec3| if way.angle_between(ahead) > ASIDE { ahead.rotate_towards(way, ASIDE) } else { way };
        let fast = |way: Vec3| self.speed * anatomy.growth.sqrt() + mouth.velocity.dot(way).max(0.0);
        let mut way = limit(to.normalize_or(ahead));
        for _ in 0..3 {
            let time = (to.length() / fast(way)).min(self.lasts);
            way = limit((to + Vec3::Y * (0.5 * self.falls * time * time)).normalize_or(ahead));
        }
        way * fast(way)
    }
}

/// Something in the way of a ball: what it is, where, the way out of it, and the part and body of a dragon.
type Hit = (Struck, DVec3, Vec3, Option<(Part, usize)>);

impl Ball {
    /// Flies on for a tick, and says what it hits.
    fn fly(&mut self, rules: &Hurling, land: &Land, shapes: &[Shape], sheep: &[(EntityId, DVec3, f32)]) -> Option<Hit> {
        let dt = TICK as f32;
        self.age += dt;
        self.velocity.y -= rules.falls * dt;
        let way = self.velocity * dt;
        let long = way.length();
        let thick = THICK * self.size;
        // Hardly anybody is near.
        let near = |at: DVec3, wide: f32| at.distance_squared(self.at) < f64::from(wide + long + thick).powi(2);
        let shapes: Vec<_> =
            shapes.iter().filter(|shape| shape.id != self.by && near(shape.body.dragon.position, LONG * shape.body.anatomy.size)).collect();
        let sheep: Vec<_> = sheep.iter().filter(|(_, middle, size)| near(*middle, *size)).collect();
        let place = Place { island: &land.island, trunks: &land.trunks, at: self.at, caved: land.island.in_cave(self.at) };
        let steps = (long / STEP).ceil().max(1.0);
        for _ in 0..steps as u32 {
            let step = way / steps;
            let line = [Vec3A::ZERO, Vec3A::from(step)];
            for shape in &shapes {
                let off = (shape.body.dragon.position - self.at).as_vec3a();
                for piece in shape.pieces() {
                    let (on, there) = closest(line, piece.ends.map(|end| end + off));
                    if on.distance(there) < piece.radius + thick {
                        let out = (on - there).normalize_or(-line[1].normalize_or(Vec3A::Y));
                        let at = self.at + (there + out * piece.radius).as_dvec3();
                        return Some((Struck::Dragon(shape.id), at, out.into(), Some((piece.part, piece.body))));
                    }
                }
            }
            for (id, middle, size) in &sheep {
                let to = (*middle - self.at).as_vec3a();
                let (on, _) = closest(line, [to, to]);
                if on.distance(to) < 0.5 * size + thick {
                    let out = Vec3::from((on - to).normalize_or(Vec3A::Y));
                    return Some((Struck::Sheep(*id), *middle, (out + Vec3::Y).normalize_or(Vec3::Y), None));
                }
            }
            self.at += step.as_dvec3();
            if let Some((far, out)) = place.wall(self.at).filter(|(far, _)| *far < thick) {
                let tree = land.trunks.near(self.at).is_some_and(|(near, _)| near <= far);
                let on = if tree { Struck::Tree } else { Struck::Land };
                return Some((on, self.at - (out * far).as_dvec3(), out, None));
            }
            let (floor, water) = place.floor_and_water(self.at);
            let low = self.at.y - f64::from(thick);
            if let Some(level) = water.filter(|level| *level > floor && low < *level) {
                return Some((Struck::Water, self.at.with_y(level), Vec3::Y, None));
            }
            if low < floor {
                return Some((Struck::Land, self.at.with_y(floor), place.floor(self.at).up, None));
            }
            if !place.caved && !land.trunks.over(self.at).is_empty() {
                self.leaves += long / steps;
                if self.leaves > rules.leaves * self.size {
                    return Some((Struck::Tree, self.at, -self.velocity.normalize_or(Vec3::NEG_Y), None));
                }
            }
        }
        (self.age > rules.lasts).then_some((Struck::Air, self.at, Vec3::Y, None))
    }
}

/// Balls fly on and burst, and new ones leave the jaws of dragons.
pub(crate) fn hurl(
    (land, rules): (Res<Land>, Res<Rules>),
    (mut next, mut fire): (ResMut<NextId>, ResMut<Fireballs>),
    mut all: Query<(Entity, &Id, &mut Body, &mut Fighter, &mut Breath)>,
    sheep: Query<(&Id, &Sheep), Without<Body>>,
) {
    let Fireballs { balls, blasts } = &mut *fire;
    blasts.clear();
    if !balls.is_empty() {
        let mut shapes: Vec<_> = all.iter().map(|(entity, id, body, fighter, _)| Shape::new(entity, id.0, body, fighter.beaten)).collect();
        // In a fixed order, or a save would decide who is hit first.
        shapes.sort_by_key(|shape| shape.id);
        let mut flock: Vec<_> = sheep.iter().map(|(id, sheep)| (id.0, sheep.middle(), sheep.size())).collect();
        flock.sort_by_key(|sheep| sheep.0);
        balls.retain_mut(|ball| {
            let Some((on, at, out, part)) = ball.fly(&rules.fireball, &land, &shapes, &flock) else { return true };
            let Ball { id, by, mass, size, velocity, .. } = *ball;
            blasts.push(Blast { ball: id, by, mass, size, at, out, velocity, on, part });
            false
        });
    }
    if !blasts.is_empty() {
        for (_, id, mut body, mut fighter, _) in &mut all {
            for blast in blasts.iter().filter(|blast| blast.by != id.0) {
                harm(&rules, blast, id.0, &mut body, &mut fighter);
            }
        }
    }

    let mut new: Vec<_> = all.iter_mut().filter(|(_, _, body, ..)| body.dragon.fight.hurl.looses()).collect();
    new.sort_by_key(|(_, id, ..)| id.0);
    for (_, id, body, fighter, breath) in &mut new {
        let Body { anatomy, dragon, .. } = &**body;
        breath.reserve = (breath.reserve - rules.fireball.costs).max(0.0);
        let mouth = Mouth::new(&dragon.pose(), anatomy, dragon.velocity);
        let far = dragon.position + (dragon.fight.hurl.way() * 400.0).as_dvec3();
        let velocity = rules.fireball.throws(anatomy, &mouth, dragon.ahead(), fighter.throws_at().unwrap_or(far));
        let ball = EntityId(next.0);
        next.0 += 1;
        balls.push(Ball { id: ball, by: id.0, mass: anatomy.mass, size: anatomy.growth, at: mouth.at, velocity, age: 0.0, leaves: 0.0 });
    }
}

/// What a blast does to one dragon.
fn harm(rules: &Rules, blast: &Blast, id: EntityId, body: &mut Body, fighter: &mut Fighter) {
    let Body { anatomy, dragon, .. } = body;
    let reach = rules.fireball.reach * blast.size;
    let to = (dragon.position - blast.at).as_vec3a();
    if fighter.beaten || to.length() > LONG * anatomy.size + reach {
        return;
    }
    let places = dragon.places(anatomy);
    let (damage, part, piece) = if blast.on == Struck::Dragon(id)
        && let Some((part, piece)) = blast.part
    {
        (rules.fireball.damage, part, piece)
    } else {
        // Whatever of it is closest to the flames.
        let gaps = dragon.pieces(anatomy, &places).into_iter().map(|piece| {
            let (_, there) = closest([Vec3A::ZERO; 2], piece.ends.map(|end| end + to));
            ((there.length() - piece.radius).max(0.0), piece.part, piece.body)
        });
        let Some((gap, part, piece)) = gaps.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(gap, ..)| *gap < reach) else { return };
        (rules.fireball.near * (1.0 - gap / reach), part, piece)
    };
    let harm = rules.harm(damage * rules.soft(part), blast.mass, anatomy.mass);
    let way = (places.at[piece] + to).normalize_or(blast.velocity.normalize_or(Vec3::Y).into());
    let at = (Vec3A::ZERO - to).clamp_length_max(places.at[piece].length() + anatomy.size);
    dragon.flinch(anatomy, &places, piece, at, way);
    fighter.struck(blast.by, part, at.into(), harm);
    if dragon.mode != Mode::Water {
        fighter.kindled(rules, blast.by, blast.mass, anatomy.mass);
    }
}
