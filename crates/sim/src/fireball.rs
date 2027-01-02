//! Balls of fire. One flies in an arc to where its dragon looked, and bursts on the first thing in its way.
//!
//! How much oil is in it decides everything else, see [`crate::oil`]. The heat of it hurts whoever is near, but nobody is
//! thrown off their way, and the one who threw it is never hurt. It lights what burns below, see [`crate::burn`], and
//! toasts animals, see [`crate::carcass`]. The system `hurl` lets them fly.

use defs::{Changeable, FireHarm, Fireball, Healing};
use dragon_core::glam::{DVec3, Vec3, Vec3A};
use dragon_core::{EntityId, TICK};
use flight::hurl::late;
use flight::strike::{Piece, closest};
use flight::{Anatomy, Around, Mode, Part, Pose};
use protocol::fireball::Struck;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::breath::Mouth;
use crate::combat::{HEALTH, LONG, Shape, harm, soft, weighs};
use crate::components::{Effects, Fighter, Fireballs};
use crate::place::Place;
use crate::{Land, oil};

/// How thick a ball is for what it could hit, in metres.
const THICK: f32 = 0.45; // fixed: about as thick as its flames look
/// The longest way at once, or it would fly through thin trunks.
const STEP: f32 = 0.6; // fixed: thinner than any trunk with the ball around it
/// Metres that a ball may miss what it is meant to meet, and seconds that it flies on to see whether it bursts there.
const MISSES: f32 = 2.0; // fixed: its flames reach farther
const PASSES: f32 = 0.1; // fixed: only for the ring that shows where it goes

/// One that flies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ball {
    pub id: EntityId,
    pub by: EntityId,
    /// Kilograms of whoever threw it, kilograms of oil in it, and the share of what that one can throw.
    pub mass: f32,
    pub oil: f32,
    pub charge: f32,
    pub at: DVec3,
    pub velocity: Vec3,
    pub age: f32,
    /// Metres that it has flown through leaves.
    pub leaves: f32,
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
    pub charge: f32,
    pub at: DVec3,
    pub out: Vec3,
    pub velocity: Vec3,
    pub on: Struck,
    /// The part and the body of the dragon that it hit.
    pub part: Option<(Part, usize)>,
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

// fixed: how closely it looks for the way
/// How a ball has to leave a mouth to get to a place. The jaws give it always the same speed, and it keeps that of its
/// dragon. It flies in an arc, and so it begins a little upwards.
pub(crate) fn throws(rules: &Fireball, oil: f32, mouth: &Mouth, ahead: Vec3, to: DVec3) -> Vec3 {
    // Its middle flies a little above that, or it would burst on the ground some metres before it gets there.
    let to = (to - mouth.at).as_vec3() + Vec3::Y * (0.9 * THICK * oil::size(oil));
    let line = to.normalize_or(ahead);
    let limit = |way: Vec3| {
        let way = way.normalize_or(ahead);
        let aside = rules.ball_aside;
        rules.ball_speed * if way.angle_between(ahead) > aside { ahead.rotate_towards(way, aside) } else { way }
    };
    // What the dragon flies to the side has to go.
    let aside = mouth.velocity.reject_from_normalized(line).clamp_length_max(0.95 * rules.ball_speed);
    let mut way = limit(line * (rules.ball_speed.powi(2) - aside.length_squared()).sqrt() - aside);
    for _ in 0..8 {
        let (miss, time) = misses(rules, oil, way + mouth.velocity, to);
        if miss.length() < 0.05 {
            break;
        }
        way = limit(way + miss.reject_from_normalized(line) / time.max(TICK as f32));
    }
    way + mouth.velocity
}

// fixed: how closely it looks for the way
/// From where a ball flies past a place to that place, and after how many seconds.
fn misses(rules: &Fireball, oil: f32, mut velocity: Vec3, to: Vec3) -> (Vec3, f32) {
    let dt = TICK as f32;
    let (mut at, mut time) = (Vec3::ZERO, 0.0);
    while time < rules.ball_lasts_seconds {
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
pub fn thrower(rules: &Fireball, pose: &Pose, anatomy: &Anatomy, velocity: Vec3, charge: f32) -> Thrower {
    let late = late(rules.ball_throws) * anatomy.pace;
    let mut mouth = Mouth::new(pose, anatomy, velocity);
    mouth.at += (velocity * late).as_dvec3();
    Thrower { mouth, ahead: pose.ahead(), oil: rules.ball_oil * charge.clamp(rules.ball_least, 1.0) * anatomy.growth.powi(3), late }
}

// fixed: how closely it looks for the way
/// How a ball flies that is meant for a place.
pub fn course(rules: &Fireball, land: &Land, from: &Thrower, to: DVec3) -> Course {
    let Thrower { mouth, ahead, oil, late } = *from;
    let nobody = EntityId(0);
    let velocity = throws(rules, oil, &mouth, ahead, to);
    let mut ball = Ball { id: nobody, by: nobody, mass: 0.0, oil, charge: 1.0, at: mouth.at, velocity, age: 0.0, leaves: 0.0 };
    let mut way = vec![mouth.at];
    // How it is where it passes that place.
    let mut there = None;
    loop {
        if let Some((on, at, ..)) = ball.fly(rules, land, &[], &[]) {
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

// fixed: how closely it looks for the way
/// Where a ball meets something that flies on as it does now, if it can. `at` is where that is when the player lets go.
pub fn meets(rules: &Fireball, from: &Thrower, at: DVec3, velocity: Vec3) -> Option<DVec3> {
    let Thrower { mouth, ahead, oil, late } = *from;
    let mut to = at;
    for _ in 0..12 {
        let way = throws(rules, oil, &mouth, ahead, to);
        let (miss, time) = misses(rules, oil, way, (to - mouth.at).as_vec3());
        let next = at + (velocity * (late + time)).as_dvec3();
        let off = next.distance(to);
        to = next;
        if off < 0.1 {
            return (miss.length() < MISSES && time < rules.ball_lasts_seconds - PASSES).then_some(to);
        }
    }
    None
}

/// Whether a ball on that course hits somebody made of these pieces, or its flames reach them where it bursts. They
/// are at `at` when the player lets go, and fly on as they do now.
pub fn catches(from: &Thrower, course: &Course, at: DVec3, velocity: Vec3, pieces: &[Piece], wide: f32) -> bool {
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
fn burns(rules: &Fireball, oil: f32, far: f32, size: f32) -> f32 {
    (rules.heat_hurts * (oil::heat(oil, far) / size - rules.heat_stands)).max(0.0)
}

/// Something in the way of a ball: what it is, where, the way out of it, and the part and body of a dragon.
type Hit = (Struck, DVec3, Vec3, Option<(Part, usize)>);

impl Ball {
    /// Flies on for a tick, and says what it hits.
    pub fn fly(&mut self, rules: &Fireball, land: &Land, shapes: &[Shape], animals: &[(EntityId, DVec3, f32)]) -> Option<Hit> {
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
        let animals: Vec<_> = animals.iter().filter(|(_, middle, size)| near(*middle, *size)).collect();
        let place = Place::new(&land.island, &land.trunks, self.at);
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
            for (id, middle, size) in &animals {
                let to = (*middle - self.at).as_vec3a();
                let (on, _) = closest(line, [to, to]);
                if on.distance(to) < 0.5 * size + thick {
                    let out = Vec3::from((on - to).normalize_or(Vec3A::Y));
                    return Some((Struck::Animal(*id), *middle, (out + Vec3::Y).normalize_or(Vec3::Y), None));
                }
            }
            self.at += step.as_dvec3();
            if let Some((far, out)) = place.wall(self.at).filter(|(far, _)| *far < thick) {
                let tree = land.trunks.near(self.at).is_some_and(|(near, _)| near <= far);
                let on = if tree { Struck::Tree } else { Struck::Land };
                return Some((on, self.at - (out * far).as_dvec3(), out, None));
            }
            let below = place.below(self.at);
            let (floor, water) = (below.floor, below.water);
            let low = self.at.y - f64::from(thick);
            if let Some(level) = water.filter(|level| *level > floor && low < *level) {
                return Some((Struck::Water, self.at.with_y(level), Vec3::Y, None));
            }
            if low < floor {
                return Some((Struck::Land, self.at.with_y(floor), place.up(self.at, &below), None));
            }
            if !place.caved && !land.trunks.over(self.at).is_empty() {
                self.leaves += long / steps;
                if self.leaves > rules.ball_leaves * size {
                    return Some((Struck::Tree, self.at, -self.velocity.normalize_or(Vec3::NEG_Y), None));
                }
            }
        }
        (self.age > rules.ball_lasts_seconds).then_some((Struck::Air, self.at, Vec3::Y, None))
    }
}

/// What a blast does to one dragon. `much` is how many times as much its flames hurt as usual.
pub(crate) fn strikes(
    (rules, fire, healing): (&Fireball, &FireHarm, &Healing),
    (blast, much): (&Blast, f32),
    id: EntityId,
    body: &mut Body,
    (fighter, effects): (&mut Fighter, &mut Effects),
) {
    let Body { anatomy, dragon, .. } = body;
    let reach = oil::reach(blast.oil, rules.heat_stands * anatomy.growth);
    let to = (dragon.position - blast.at).as_vec3a();
    if fighter.beaten || to.length() > LONG * anatomy.size + reach {
        return;
    }
    let places = dragon.places(anatomy);
    let hit = blast.part.filter(|_| blast.on == Struck::Dragon(id));
    let (harm, part, piece, gap) = if let Some((part, piece)) = hit {
        // All of the oil sticks to it.
        (harm(healing, rules.ball_damage * blast.charge * soft(healing, part), blast.mass, anatomy.mass), part, piece, 0.0)
    } else {
        // Whatever of it is closest to the flames.
        let gaps = dragon.pieces(anatomy, &places).into_iter().map(|piece| {
            let (_, there) = closest([Vec3A::ZERO; 2], piece.ends.map(|end| end + to));
            ((there.length() - piece.radius).max(0.0), piece.part, piece.body)
        });
        let Some((gap, part, piece)) = gaps.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(gap, ..)| *gap < reach) else { return };
        let burned = burns(rules, blast.oil, gap, anatomy.growth).min(rules.ball_damage);
        (burned * soft(healing, part) / HEALTH, part, piece, gap)
    };
    let way = (places.at[piece] + to).normalize_or(blast.velocity.normalize_or(Vec3::Y).into());
    let at = (Vec3A::ZERO - to).clamp_length_max(places.at[piece].length() + anatomy.size);
    dragon.flinch(anatomy, &places, piece, at, way);
    fighter.struck(blast.by, part, at.into(), harm * much * effects.times(Changeable::HarmTaken), None);
    // Only flames light somebody.
    if dragon.mode != Mode::Water && gap < oil::flames(blast.oil) {
        effects.gets(&fire.fire_gives, weighs(healing, blast.mass, anatomy.mass));
    }
}
