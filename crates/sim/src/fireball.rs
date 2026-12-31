//! Balls of fire. One flies in an arc to where its dragon looked, and bursts on the first thing in its way.
//!
//! How much oil is in it decides everything else, see [`crate::oil`]. The heat of it hurts whoever is near, but nobody is
//! thrown off their way, and the one who threw it is never hurt. It lights what burns below, see [`crate::burn`], and
//! toasts sheep, see [`crate::hunt`].

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::hurl::{ASIDE, LATE};
use flight::strike::{Piece, closest};
use flight::{Anatomy, Around, Mode, Part, Pose};
use protocol::fireball::Struck;
use serde::{Deserialize, Serialize};

use crate::breath::Mouth;
use crate::combat::{Fighter, HEALTH, LONG, Rules, Shape};
use crate::place::Place;
use crate::sheep::Sheep;
use crate::{Body, Id, Land, NextId, oil};

/// How thick a ball is for what it could hit, in metres.
const THICK: f32 = 0.45;
/// The longest way at once, or it would fly through thin trunks.
const STEP: f32 = 0.6;
/// Metres that a ball may miss what it is meant to meet, and seconds that it flies on to see whether it bursts there.
const MISSES: f32 = 2.0;
const PASSES: f32 = 0.1;

/// The numbers for this in `assets/data/combat.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hurling {
    pub oil: f32,
    pub charges: f32,
    pub least: f32,
    pub again: f32,
    pub costs: f32,
    pub feeds: f32,
    pub speed: f32,
    pub lasts: f32,
    pub leaves: f32,
    pub damage: f32,
    pub stands: f32,
    pub hurts: f32,
    pub kindles: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Ball {
    id: EntityId,
    by: EntityId,
    /// Kilograms of whoever threw it, kilograms of oil in it, and the share of what that one can throw.
    mass: f32,
    oil: f32,
    charge: f32,
    at: DVec3,
    velocity: Vec3,
    age: f32,
    /// Metres that it has flown through leaves.
    leaves: f32,
}

/// A dragon that could throw a ball, as somebody sees it who wants to know where that would go.
#[derive(Clone, Copy, Debug)]
pub struct Thrower {
    mouth: Mouth,
    ahead: Vec3,
    oil: f32,
    /// Seconds from when its player lets go to when the ball leaves.
    late: f32,
}

/// How a ball would fly.
#[derive(Clone, Debug)]
pub struct Course {
    /// Where it is after each tick, up to where it bursts or passes the place that it is meant for.
    pub way: Vec<DVec3>,
    /// Seconds from when its player lets go to the end of that, and how fast it is there.
    pub time: f32,
    pub velocity: Vec3,
    /// What of the land it bursts on there, if it does. Nobody else is in its way.
    pub on: Option<Struck>,
}

/// Where a ball burst.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Blast {
    pub ball: EntityId,
    pub by: EntityId,
    pub mass: f32,
    pub oil: f32,
    charge: f32,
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
            let Ball { id, by, oil, at, velocity, age, .. } = *ball;
            protocol::Ball { id, by, at, velocity, size: oil::size(oil), age }
        };
        let blast = |blast: &Blast| {
            let Blast { ball, by, oil, at, out, velocity, on, .. } = *blast;
            protocol::Blast { ball, by, at, out, velocity, size: oil::size(oil), on }
        };
        (self.balls.iter().map(ball).collect(), self.blasts.iter().map(blast).collect())
    }
}

impl Hurling {
    /// How a ball has to leave a mouth to get to a place. The jaws give it always the same speed, and it keeps that of its
    /// dragon. It flies in an arc, and so it begins a little upwards.
    fn throws(&self, oil: f32, mouth: &Mouth, ahead: Vec3, to: DVec3) -> Vec3 {
        // Its middle flies a little above that, or it would burst on the ground some metres before it gets there.
        let to = (to - mouth.at).as_vec3() + Vec3::Y * (0.9 * THICK * oil::size(oil));
        let line = to.normalize_or(ahead);
        let limit = |way: Vec3| {
            let way = way.normalize_or(ahead);
            self.speed * if way.angle_between(ahead) > ASIDE { ahead.rotate_towards(way, ASIDE) } else { way }
        };
        // What the dragon flies to the side has to go.
        let aside = mouth.velocity.reject_from_normalized(line).clamp_length_max(0.95 * self.speed);
        let mut way = limit(line * (self.speed.powi(2) - aside.length_squared()).sqrt() - aside);
        for _ in 0..8 {
            let (miss, time) = self.misses(oil, way + mouth.velocity, to);
            if miss.length() < 0.05 {
                break;
            }
            way = limit(way + miss.reject_from_normalized(line) / time.max(TICK as f32));
        }
        way + mouth.velocity
    }

    /// From where a ball flies past a place to that place, and after how many seconds.
    fn misses(&self, oil: f32, mut velocity: Vec3, to: Vec3) -> (Vec3, f32) {
        let dt = TICK as f32;
        let (mut at, mut time) = (Vec3::ZERO, 0.0);
        while time < self.lasts {
            velocity = oil::flies(oil, velocity, dt);
            let part = (to - at).dot(velocity) / (velocity.length_squared() * dt).max(1e-6);
            at += velocity * (dt * part.clamp(0.0, 1.0));
            time += dt;
            if part <= 1.0 {
                break;
            }
        }
        (to - at, time)
    }

    /// A dragon that somebody sees, with a ball of that share of a full one between its jaws.
    pub fn thrower(&self, pose: &Pose, anatomy: &Anatomy, velocity: Vec3, charge: f32) -> Thrower {
        let late = LATE * anatomy.pace;
        let mut mouth = Mouth::new(pose, anatomy, velocity);
        mouth.at += (velocity * late).as_dvec3();
        Thrower { mouth, ahead: pose.ahead(), oil: self.oil * charge.clamp(self.least, 1.0) * anatomy.growth.powi(3), late }
    }

    /// How a ball flies that is meant for a place.
    pub fn course(&self, land: &Land, from: &Thrower, to: DVec3) -> Course {
        let Thrower { mouth, ahead, oil, late } = *from;
        let nobody = EntityId(0);
        let velocity = self.throws(oil, &mouth, ahead, to);
        let mut ball = Ball { id: nobody, by: nobody, mass: 0.0, oil, charge: 1.0, at: mouth.at, velocity, age: 0.0, leaves: 0.0 };
        let mut way = vec![mouth.at];
        // How it is where it passes that place.
        let mut there = None;
        loop {
            if let Some((on, at, ..)) = ball.fly(self, land, &[], &[]) {
                way.push(at);
                return Course { way, time: late + ball.age, velocity: ball.velocity, on: Some(on) };
            }
            way.push(ball.at);
            if there.is_none() && (to - ball.at).as_vec3().dot(ball.velocity) <= 0.0 {
                there = Some((way.len(), ball.age, ball.velocity));
            }
            if let Some((many, age, velocity)) = there.filter(|(_, age, _)| ball.age - age > PASSES) {
                way.truncate(many);
                return Course { way, time: late + age, velocity, on: None };
            }
        }
    }

    /// Where a ball meets something that flies on as it does now, if it can. `at` is where that is when the player lets go.
    pub fn meets(&self, from: &Thrower, at: DVec3, velocity: Vec3) -> Option<DVec3> {
        let Thrower { mouth, ahead, oil, late } = *from;
        let mut to = at;
        for _ in 0..12 {
            let way = self.throws(oil, &mouth, ahead, to);
            let (miss, time) = self.misses(oil, way, (to - mouth.at).as_vec3());
            let next = at + (velocity * (late + time)).as_dvec3();
            let off = next.distance(to);
            to = next;
            if off < 0.1 {
                return (miss.length() < MISSES && time < self.lasts - PASSES).then_some(to);
            }
        }
        None
    }

    /// Whether a ball on that course hits somebody made of these pieces, or its flames reach them where it bursts. They
    /// are at `at` when the player lets go, and fly on as they do now.
    pub fn catches(&self, from: &Thrower, course: &Course, at: DVec3, velocity: Vec3, pieces: &[Piece], wide: f32) -> bool {
        let Some(end) = course.way.last() else { return false };
        let off = (*end - at).as_vec3a() - Vec3A::from(velocity * course.time);
        // As they see it, it comes on a straight line for the last bit of its way, and goes on if nothing else is there.
        let along = Vec3A::from((course.velocity - velocity).normalize_or_zero()) * wide;
        let line = [off - along, if course.on.is_some() { off } else { off + along }];
        let near = |line: [Vec3A; 2], far: f32| {
            pieces.iter().any(|piece| {
                let (a, b) = closest(line, piece.ends);
                a.distance(b) < piece.radius + far
            })
        };
        let bursts = course.on.is_some_and(|on| on != Struck::Air);
        near(line, THICK * oil::size(from.oil)) || bursts && near([off; 2], oil::flames(from.oil))
    }

    /// The damage that the heat of a burst does to a dragon, so many metres from its middle to the skin. `size` is that of
    /// the dragon, compared with an adult: a small one has a thinner skin, which gets hot sooner.
    fn burns(&self, oil: f32, far: f32, size: f32) -> f32 {
        (self.hurts * (oil::heat(oil, far) / size - self.stands)).max(0.0)
    }
}

/// Something in the way of a ball: what it is, where, the way out of it, and the part and body of a dragon.
type Hit = (Struck, DVec3, Vec3, Option<(Part, usize)>);

impl Ball {
    /// Flies on for a tick, and says what it hits.
    fn fly(&mut self, rules: &Hurling, land: &Land, shapes: &[Shape], sheep: &[(EntityId, DVec3, f32)]) -> Option<Hit> {
        let dt = TICK as f32;
        self.age += dt;
        self.velocity = oil::flies(self.oil, self.velocity, dt);
        let way = self.velocity * dt;
        let long = way.length();
        let size = oil::size(self.oil);
        let thick = THICK * size;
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
                if self.leaves > rules.leaves * size {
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
    mut all: Query<(Entity, &Id, &mut Body, &mut Fighter)>,
    sheep: Query<(&Id, &Sheep), Without<Body>>,
) {
    let Fireballs { balls, blasts } = &mut *fire;
    blasts.clear();
    if !balls.is_empty() {
        let mut shapes: Vec<_> = all.iter().map(|(entity, id, body, fighter)| Shape::new(entity, id.0, body, fighter.beaten)).collect();
        // In a fixed order, or a save would decide who is hit first.
        shapes.sort_by_key(|shape| shape.id);
        let mut flock: Vec<_> = sheep.iter().map(|(id, sheep)| (id.0, sheep.middle(), sheep.size())).collect();
        flock.sort_by_key(|sheep| sheep.0);
        balls.retain_mut(|ball| {
            let Some((on, at, out, part)) = ball.fly(&rules.fireball, &land, &shapes, &flock) else { return true };
            let Ball { id, by, mass, oil, charge, velocity, .. } = *ball;
            blasts.push(Blast { ball: id, by, mass, oil, charge, at, out, velocity, on, part });
            false
        });
    }
    if !blasts.is_empty() {
        for (_, id, mut body, mut fighter) in &mut all {
            for blast in blasts.iter().filter(|blast| blast.by != id.0) {
                harm(&rules, blast, id.0, &mut body, &mut fighter);
            }
        }
    }

    let mut new: Vec<_> = all.iter().filter(|(_, _, body, ..)| body.dragon.fight.hurl.looses().is_some()).collect();
    new.sort_by_key(|(_, id, ..)| id.0);
    for (_, id, body, fighter) in new {
        let Body { anatomy, dragon, .. } = body;
        let charge = dragon.fight.hurl.looses().unwrap_or(0.0);
        let oil = rules.fireball.oil * charge * anatomy.growth.powi(3);
        let mouth = Mouth::new(&dragon.pose(), anatomy, dragon.velocity);
        let far = dragon.position + (dragon.fight.hurl.way() * 400.0).as_dvec3();
        let velocity = rules.fireball.throws(oil, &mouth, dragon.ahead(), fighter.throws_at().unwrap_or(far));
        let ball = EntityId(next.0);
        next.0 += 1;
        balls.push(Ball { id: ball, by: id.0, mass: anatomy.mass, oil, charge, at: mouth.at, velocity, age: 0.0, leaves: 0.0 });
    }
}

/// What a blast does to one dragon.
fn harm(rules: &Rules, blast: &Blast, id: EntityId, body: &mut Body, fighter: &mut Fighter) {
    let Body { anatomy, dragon, .. } = body;
    let reach = oil::reach(blast.oil, rules.fireball.stands * anatomy.growth);
    let to = (dragon.position - blast.at).as_vec3a();
    if fighter.beaten || to.length() > LONG * anatomy.size + reach {
        return;
    }
    let places = dragon.places(anatomy);
    let hit = blast.part.filter(|_| blast.on == Struck::Dragon(id));
    let (harm, part, piece, gap) = if let Some((part, piece)) = hit {
        // All of the oil sticks to it.
        (rules.harm(rules.fireball.damage * blast.charge * rules.soft(part), blast.mass, anatomy.mass), part, piece, 0.0)
    } else {
        // Whatever of it is closest to the flames.
        let gaps = dragon.pieces(anatomy, &places).into_iter().map(|piece| {
            let (_, there) = closest([Vec3A::ZERO; 2], piece.ends.map(|end| end + to));
            ((there.length() - piece.radius).max(0.0), piece.part, piece.body)
        });
        let Some((gap, part, piece)) = gaps.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(gap, ..)| *gap < reach) else { return };
        let burns = rules.fireball.burns(blast.oil, gap, anatomy.growth).min(rules.fireball.damage);
        (burns * rules.soft(part) / HEALTH, part, piece, gap)
    };
    let way = (places.at[piece] + to).normalize_or(blast.velocity.normalize_or(Vec3::Y).into());
    let at = (Vec3A::ZERO - to).clamp_length_max(places.at[piece].length() + anatomy.size);
    dragon.flinch(anatomy, &places, piece, at, way);
    fighter.struck(blast.by, part, at.into(), harm);
    // Only flames light somebody.
    if dragon.mode != Mode::Water && gap < oil::flames(blast.oil) {
        fighter.kindled(rules, blast.by, blast.mass, anatomy.mass);
    }
}
