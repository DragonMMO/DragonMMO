//! Minds of opponents.
//!
//! An opponent is a dragon without a player. Its mind sends the same wishes to the same body as a player
//! does, and sees everything a little late. It thinks in three steps: what it wants, what suits this moment,
//! and how to fly there. In the second step each option gets points, and `assets/data/minds.ron` says how
//! much each one counts.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, TICK, lerp, smoothstep};
use flight::pilot::unit;
use flight::strike::{LUNGES, REACHES, WINDS};
use flight::{Anatomy, Dragon, Mode, Steer, Wary};
use serde::{Deserialize, Serialize};

use crate::combat::Fighter;
use crate::grapple::Grip;
use crate::hunt::Hunt;
use crate::place::Place;
use crate::{Body, Id, Land, Wish};

/// How far in front of the other one it shows itself, in sizes of that one.
const SHOWS: f32 = 15.0;

/// The numbers in `assets/data/minds.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Minds {
    pub reacts: f32,
    pub thinks: f32,
    pub aims: f32,
    pub sees: f64,
    pub warns: f32,
    pub climb: f32,
    pub dive: f32,
    pub press: f32,
    pub round: f32,
    pub breaks: f32,
    pub keeps: f32,
    pub above: f32,
    pub zooms: f32,
    pub high: f32,
    pub rises: f32,
    pub turns: f32,
    pub tight: f32,
    pub waits: f32,
    pub darts: f32,
    pub tangles: f32,
    pub hangs: f32,
    pub stays: f32,
    pub bites: f32,
    pub dodges: f32,
    pub grabs: (f32, f32),
    pub holds: f32,
    pub drops: f32,
    pub nerve: f32,
    pub jerks: f32,
    pub flees: f32,
    pub gone: f64,
}

/// What it does right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    /// Shows itself in front of the other one, at first or while that one can't fight.
    Show,
    /// Gains height.
    Climb,
    /// Comes down on it.
    Dive,
    /// Stays behind it.
    Press,
    /// Gives up speed to turn around to it.
    Round,
    /// Gets away from it for a moment.
    Break,
    /// Has had enough for good.
    Flee,
}

/// What it saw of the other one in a tick.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Seen {
    at: DVec3,
    velocity: Vec3,
    ahead: Vec3,
    winds: bool,
    /// It can't fight now, or nobody gets to it.
    down: bool,
    flies: bool,
    /// From there to a place in the air that it looks at.
    front: Vec3,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rival {
    foe: Option<EntityId>,
    /// What it saw last, newest at the end.
    seen: VecDeque<Seen>,
    pub plan: Plan,
    /// Seconds since it chose that, until it thinks again, and until it may break off again.
    since: f32,
    next: f32,
    fresh: f32,
    /// Seconds that it was close to the other one lately.
    close: f32,
    /// How it aims wrong now, and where that goes.
    wrong: Vec3,
    drifts: Vec3,
    /// How the other one turns, as far as it has noticed, and where that one flew a moment ago.
    turns: Vec3,
    before: Vec3,
    /// It has shown itself, and for how many seconds in front of the other one.
    warned: bool,
    shows: f32,
    /// Whether it wants to hang in front of someone on the ground next, and not only dive past.
    close_in: bool,
    /// Which way it circles, to the left or to the right.
    side: f32,
    /// Whether it takes the chance to bite that it sees, once it has decided that.
    takes: Option<bool>,
    /// Seconds until it dodges the bite that it sees coming, once it has decided that.
    dodge: Option<f32>,
    /// Whether it wants to grab the other one that is so close, once it has decided that.
    grabs: Option<bool>,
    /// Seconds until it bites or jerks while they hold each other.
    jerks: f32,
    /// It never comes back, and is gone when it is far enough away.
    leaves: bool,
    /// Whether it stays when nobody is left to fight.
    stays: bool,
    luck: u32,
    /// Nobody looks after it, so it watches the land itself.
    wary: Wary,
}

impl Rival {
    /// `stays` is for the dragon of a player.
    pub fn new(seed: u64, foe: Option<EntityId>, stays: bool) -> Self {
        let mut mind = Self {
            foe,
            seen: VecDeque::new(),
            plan: Plan::Show,
            since: 0.0,
            next: 0.0,
            fresh: 0.0,
            close: 0.0,
            wrong: Vec3::ZERO,
            drifts: Vec3::ZERO,
            turns: Vec3::ZERO,
            before: Vec3::ZERO,
            warned: false,
            shows: 0.0,
            close_in: false,
            side: 1.0,
            takes: None,
            dodge: None,
            grabs: None,
            jerks: 0.0,
            leaves: false,
            stays,
            luck: ((seed ^ (seed >> 32)) as u32).wrapping_mul(0x9e37_79b9) | 1,
            wary: Wary::default(),
        };
        mind.side = if mind.luck() < 0.5 { 1.0 } else { -1.0 };
        mind
    }

    /// From 0 to 1. The same mind always has the same luck.
    fn luck(&mut self) -> f32 {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 17;
        self.luck ^= self.luck << 5;
        (self.luck >> 8) as f32 / (1 << 24) as f32
    }

    fn plans(&mut self, plan: Plan) {
        if self.plan != plan {
            (self.plan, self.since) = (plan, 0.0);
        }
    }
}

/// How the other one stands to it, in its own sizes and units.
struct View {
    /// From the throat to where the other one is by now, as far as it can tell.
    to: Vec3,
    far: f32,
    /// How much higher it is than the other one.
    above: f32,
    /// Radians between where it flies and where the other one is.
    off: f32,
    velocity: Vec3,
    ahead: Vec3,
    /// From there to where it should show itself, and whether that one flies.
    front: Vec3,
    flies: bool,
    /// How the other one turns, in radians per second around an axis.
    turns: Vec3,
    /// How close the ground and the trees are, from 0 to 1. Nobody fights well down there.
    low: f32,
}

impl View {
    /// Where the other one will be so many seconds from now, if it goes on turning as it does.
    fn later(&self, seconds: f32) -> Vec3 {
        let half = (0.5 * self.turns * seconds).clamp_length_max(1.2);
        let angle = half.length();
        let share = if angle > 1e-3 { angle.sin() / angle } else { 1.0 };
        self.to + Quat::from_scaled_axis(half) * self.velocity * (seconds * share)
    }

    /// Where someone meets it who flies there with so many metres per second.
    fn meets(&self, speed: f32) -> Vec3 {
        let mut seconds = 0.0;
        for _ in 0..6 {
            seconds = (self.later(seconds).length() / speed.max(1.0)).min(7.0);
        }
        self.later(seconds)
    }
}

/// From a dragon to the place in the air where an opponent shows itself: where that one looks, and a little above.
/// If it is in the cave, that is outside.
fn front(land: &Land, at: DVec3, size: f32, look: Vec3, ahead: Vec3) -> Vec3 {
    let island = &land.island;
    if let Some(cliffs) = island.place("cliffs").filter(|_| island.in_cave(at)) {
        return (cliffs - at).as_vec3();
    }
    let flat = look.with_y(0.0).try_normalize().unwrap_or(ahead.with_y(0.0).normalize_or(Vec3::NEG_Z));
    let spot = at + (flat * (SHOWS * size)).as_dvec3();
    let ground = island.floor(spot.with_y(4000.0)) + f64::from(6.0 * size);
    (spot.with_y((at.y + f64::from(3.0 * size)).max(ground)) - at).as_vec3()
}

/// Straight on, but not back to the other one.
fn way_on(dragon: &Dragon, flat: Vec3) -> Vec3 {
    let on = dragon.velocity.with_y(0.0).normalize_or(-flat);
    (on - flat * 0.4).normalize_or(-flat)
}

/// All minds decide what their dragons want.
#[allow(clippy::type_complexity)]
pub(crate) fn think(
    minds: Res<Minds>,
    land: Res<Land>,
    mut commands: Commands,
    mut all: Query<(Entity, &Id, &Body, &mut Wish, &mut Fighter, (&Grip, &mut Hunt), Option<&mut Rival>)>,
) {
    if all.iter().all(|(.., mind)| mind.is_none()) {
        return;
    }
    let mut others: Vec<(EntityId, Seen, bool)> = all
        .iter()
        .map(|(_, id, body, wish, fighter, _, mind)| {
            let dragon = &body.dragon;
            let flies = dragon.mode == Mode::Air;
            let (at, winds) = (dragon.throat(&body.anatomy), dragon.fight.winds() || dragon.fight.lunges());
            let caved = land.island.in_cave(dragon.position);
            let down = fighter.beaten || dragon.mode == Mode::Water || caved;
            let front = front(&land, at, body.anatomy.size, if wish.0.aim.is_finite() { wish.0.aim } else { Vec3::ZERO }, dragon.ahead());
            let seen = Seen { at, velocity: dragon.velocity, ahead: dragon.ahead(), winds, down, flies, front };
            (id.0, seen, mind.is_some_and(|mind| mind.leaves))
        })
        .collect();
    others.sort_by_key(|(id, ..)| *id);
    let mut found: Vec<(EntityId, EntityId)> = Vec::new();
    for (entity, id, body, mut wish, mut fighter, (grip, mut hunt), mind) in &mut all {
        let Some(mut mind) = mind else { continue };
        let Body { anatomy, dragon, .. } = body;
        let place = dragon.throat(anatomy);
        let around = Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved: land.island.in_cave(dragon.position) };
        let far = |seen: &Seen| (seen.at - place).length();
        let now = mind.foe.and_then(|foe| others.iter().find(|(id, ..)| *id == foe));
        if now.is_none_or(|(_, seen, _)| far(seen) > minds.sees) {
            // The nearest one that didn't give up.
            let fights = others.iter().filter(|(other, seen, leaves)| *other != id.0 && !leaves && far(seen) < minds.sees);
            let foe = fights.min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).map(|(id, ..)| *id);
            if mind.foe != foe {
                mind.foe = foe;
                mind.seen.clear();
                (mind.turns, mind.before) = (Vec3::ZERO, Vec3::ZERO);
                mind.plans(Plan::Show);
            }
        }
        let now = mind.foe.and_then(|foe| others.iter().find(|(id, ..)| *id == foe)).copied();
        if mind.leaves && !mind.stays && now.is_none_or(|(_, seen, _)| far(&seen) > minds.gone) {
            commands.entity(entity).despawn();
            continue;
        }
        let Some((foe, seen, _)) = now else {
            // Nobody is there, so it glides around.
            let circles = Quat::from_rotation_y(0.4 * mind.side) * dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z);
            wish.0 = Steer { aim: circles + Vec3::Y * 0.05, ahead: 1.0, ..Default::default() };
            mind.wary.past(dragon, anatomy, &around, &mut wish.0);
            fighter.press(false);
            hunt.press(false);
            continue;
        };
        if fighter.foe != Some(foe) {
            fighter.foe = Some(foe);
        }
        if far(&seen) < minds.sees && !mind.leaves {
            found.push((foe, id.0));
        }
        mind.seen.push_back(seen);
        let late = (minds.reacts / TICK as f32).round() as usize;
        while mind.seen.len() > late + 1 {
            mind.seen.pop_front();
        }
        if grip.with().is_some() {
            hunt.press(mind.clinches(&minds, anatomy, dragon, grip, &mut wish.0, &mut fighter));
            continue;
        }
        mind.fly(&minds, anatomy, dragon, &mut wish.0, &mut fighter);
        hunt.press(mind.wants(&minds, dragon, grip, &seen));
        mind.wary.past(dragon, anatomy, &around, &mut wish.0);
    }
    // Whoever is hunted notices that.
    found.sort_unstable();
    for (_, id, _, _, mut fighter, ..) in &mut all {
        if fighter.foe.is_none()
            && let Some((_, by)) = found.iter().find(|(foe, _)| *foe == id.0)
        {
            fighter.foe = Some(*by);
        }
    }
}

impl Rival {
    fn fly(&mut self, minds: &Minds, anatomy: &Anatomy, dragon: &Dragon, wish: &mut Steer, fighter: &mut Fighter) {
        let dt = TICK as f32;
        let (size, unit, pace) = (anatomy.size, unit(anatomy), anatomy.pace);
        let old = self.seen[0];
        // It sees everything late, and guesses how that went on.
        let late = (self.seen.len() - 1) as f32 * dt;
        let to = (old.at - dragon.throat(anatomy)).as_vec3() + old.velocity * late;
        let far = to.length() / size;
        let way = dragon.velocity.normalize_or(dragon.ahead());
        let (before, there) = (self.before.normalize_or_zero(), old.velocity.normalize_or_zero());
        self.turns += (before.cross(there) / dt - self.turns).clamp_length_max(4.0) * (4.0 * dt).min(1.0);
        self.before = old.velocity;
        let view = View {
            to,
            far,
            above: -to.y / size,
            off: way.angle_between(to.normalize_or(way)),
            velocity: old.velocity,
            ahead: old.ahead,
            front: old.front,
            flies: old.flies,
            turns: self.turns,
            low: smoothstep(minds.high, 0.3 * minds.high, dragon.above * anatomy.span / size),
        };
        self.since += dt;
        self.fresh = (self.fresh - dt).max(0.0);
        // It counts while the other one can see it.
        let seen = old.front.with_y(0.0).angle_between(-to.with_y(0.0)) < 0.7 && far < 70.0;
        if self.plan == Plan::Show && seen {
            self.shows += dt;
        }
        self.close = if far < 7.0 { self.close + dt } else { (self.close - 0.7 * dt).max(0.0) };

        self.next -= dt;
        if self.next <= 0.0 {
            self.next = minds.thinks * (0.8 + 0.4 * self.luck());
            self.drifts = Vec3::new(self.luck() - 0.5, self.luck() - 0.5, self.luck() - 0.5) * (2.0 * minds.aims);
            self.choose(minds, dragon, fighter, &view, &old);
        }
        self.wrong += (self.drifts - self.wrong) * (3.0 * dt).min(1.0);

        *wish = self.steer(minds, dragon, &view, (unit, size));
        self.strike(minds, dragon, fighter, &view, &old, wish, pace, size);
    }

    /// Whether it grabs the other one, now that this is close enough. It decides that only once each time.
    fn wants(&mut self, minds: &Minds, dragon: &Dragon, grip: &Grip, seen: &Seen) -> bool {
        self.jerks = minds.reacts;
        let fights = matches!(self.plan, Plan::Dive | Plan::Press | Plan::Round) && !seen.down && !self.leaves;
        if grip.near.is_none() || grip.near != self.foe || !fights || dragon.reserve < minds.holds {
            self.grabs = None;
            return false;
        }
        let behind = seen.ahead.dot(dragon.ahead()) > 0.3;
        let chance = if behind { minds.grabs.0 } else { minds.grabs.1 };
        let luck = self.luck();
        *self.grabs.get_or_insert(luck < chance)
    }

    /// What it does while the two hold each other. Says whether it goes on holding.
    fn clinches(
        &mut self,
        minds: &Minds,
        anatomy: &Anatomy,
        dragon: &Dragon,
        grip: &Grip,
        wish: &mut Steer,
        fighter: &mut Fighter,
    ) -> bool {
        let dt = TICK as f32;
        (self.grabs, self.takes, self.dodge) = (None, None, None);
        self.since += dt;
        self.jerks -= dt;
        let flies = dragon.mode == Mode::Air;
        let high = dragon.above * anatomy.span / anatomy.size;
        let ahead = dragon.velocity.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        // Up and away from the land, and whoever stands pushes.
        let up = if flies { smoothstep(2.0 * minds.nerve, 0.5 * minds.nerve, high) } else { 0.0 };
        let circles = Quat::from_rotation_y(0.7 * self.side) * ahead;
        *wish = Steer {
            aim: circles + Vec3::Y * 0.3 * up,
            walk: if flies { Vec3::ZERO } else { circles },
            ahead: 0.6,
            up,
            ..Default::default()
        };
        fighter.press(self.jerks <= 0.0 && !grip.carries());
        if !grip.holds() {
            // It throws itself to one side and then to the other one.
            if self.jerks <= 0.0 && dragon.fight.snaps() {
                self.side = -self.side;
                fighter.snap(dragon.turn * Vec3::X * self.side + Vec3::Y * (0.6 * self.luck() - 0.2));
                self.jerks = minds.jerks * (0.6 + 0.8 * self.luck());
            }
            self.plans(Plan::Break);
            return false;
        }
        self.plans(Plan::Press);
        self.close = 0.0;
        // Falling into the ground together hurts both.
        let falls = flies && high < minds.nerve * smoothstep(0.0, 5.0, -dragon.velocity.y / unit(anatomy)).max(0.12);
        !(fighter.beaten || falls || grip.rides() && dragon.reserve < minds.drops)
    }

    /// What suits this moment.
    fn choose(&mut self, minds: &Minds, dragon: &Dragon, fighter: &mut Fighter, view: &View, old: &Seen) {
        let was = self.plan;
        if fighter.beaten || (fighter.life < minds.flees && !self.stays) {
            // Whoever flees has given up, and nobody hurts it any more.
            self.leaves |= !self.stays;
            fighter.beaten |= self.leaves;
            self.plans(Plan::Flee);
            return;
        }
        // At first it only shows itself, and it leaves someone alone who can't fight.
        let warns = if self.warned { self.since < 0.4 * minds.warns } else { self.shows < minds.warns && self.since < 4.0 * minds.warns };
        if was == Plan::Show && warns && fighter.calm() > self.since {
            if self.shows > 0.2 * minds.warns && fighter.calls == 0 {
                fighter.calls += 1;
            }
            return;
        }
        self.warned = true;
        if old.down {
            if was != Plan::Show && was != Plan::Break {
                fighter.calls += 1;
            }
            self.plans(Plan::Show);
            return;
        }
        if !old.flies {
            // It comes down on someone on the ground again and again, and gets away and up in between. Sometimes it
            // hangs in front of that one for a while and snaps, until it gets tired.
            if self.close_in && was == Plan::Press {
                let past = view.off > 1.5 && view.far > 9.0;
                if self.close < minds.hangs && self.since < 3.0 * minds.hangs && dragon.reserve > 0.15 && !past {
                    return;
                }
                self.close_in = false;
                self.plans(Plan::Break);
                return;
            }
            if self.close_in && view.off < 0.6 && view.far > 14.0 {
                // It has to brake early for that.
                self.close = 0.0;
                self.plans(Plan::Press);
                return;
            }
            // Without a run-up it would only circle around that one.
            let past = view.off > 0.8 && view.far < 14.0;
            let away = was == Plan::Break && view.far < 24.0 && view.above < 15.0 && self.since < 5.0;
            if past && was != Plan::Break {
                self.close_in = self.luck() < minds.stays;
            }
            self.plans(if past || away { Plan::Break } else { Plan::Dive });
            return;
        }
        let strong = smoothstep(0.12, 0.4, dragon.reserve);
        let deep = smoothstep(4.0, 9.0, view.above);
        let behind = smoothstep(0.7, 1.5, view.off);
        // Once it has begun to get away, it does that properly.
        let away = was == Plan::Break && self.since < 2.4 && view.far < 16.0;
        let tangled = smoothstep(0.6, 1.0, self.close / minds.tangles) * f32::from(self.fresh == 0.0);
        let points = [
            (
                Plan::Climb,
                minds.climb
                    * strong
                    * smoothstep(minds.above, 0.0, view.above)
                    * smoothstep(lerp(10.0, 4.0, view.low), lerp(24.0, 12.0, view.low), view.far)
                    * smoothstep(70.0, 45.0, view.far),
            ),
            (Plan::Dive, minds.dive * deep * smoothstep(1.7, 0.9, view.off) * smoothstep(6.0, 12.0, view.far)),
            (Plan::Press, minds.press * (1.0 - 0.7 * behind) * smoothstep(70.0, 16.0, view.far).max(0.55)),
            (Plan::Round, minds.round * behind),
            (Plan::Break, minds.breaks * f32::from(away).max(tangled)),
        ];
        let (mut best, mut most) = (Plan::Press, 0.0);
        for (plan, points) in points {
            let points = points + if plan == was { minds.keeps } else { 0.0 } + 0.10 * self.luck();
            if points > most {
                (best, most) = (plan, points);
            }
        }
        if best == Plan::Break && was != Plan::Break {
            self.fresh = 7.0;
            self.close = 0.0;
            self.side = if self.luck() < 0.5 { 1.0 } else { -1.0 };
        }
        self.plans(best);
    }

    /// How to fly for that.
    fn steer(&self, minds: &Minds, dragon: &Dragon, view: &View, (unit, size): (f32, f32)) -> Steer {
        let to = view.to.normalize_or(Vec3::NEG_Z);
        let flat = to.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let aim = |way: Vec3| (way + self.wrong).normalize_or(way);
        let strong = dragon.reserve > 0.35;
        let low = 0.4 * view.low;
        // It comes fast from far away, and arrives a little faster than the other one flies, whichever way that
        // one turns. Whoever is close and at its side makes it turn, which is tighter when it is slow.
        let own = dragon.velocity.length() / unit;
        let theirs = view.velocity.dot(to) / unit;
        // Nobody slows down for one that is far away by then.
        let stays = view.later(minds.waits).length() < minds.tight * size;
        let wanted = if view.off > 0.9 && stays {
            minds.turns
        } else if theirs < -3.0 {
            10.0
        } else {
            (view.velocity.length() / unit + 0.35 * (view.far - 2.5)).clamp(minds.turns, 12.0)
        };
        let meets = view.meets(own.max(0.8 * wanted) * unit).normalize_or(to);
        let speeds = |aim: Vec3| {
            // A turn that climbs is as tight as one that brakes.
            if view.off > 0.9 && view.low > minds.rises {
                return Steer { aim: aim + Vec3::Y * low, ahead: 1.0, up: 0.3, burst: strong, ..Default::default() };
            }
            let ahead = if own > wanted { ((wanted - own) * 0.7).max(-0.9) } else { 1.0 };
            Steer { aim, ahead, burst: own < wanted - 0.8 && strong, ..Default::default() }
        };
        // It flies to a spot, brakes, hangs in the air there and looks at the other one.
        let hangs = |spot: Vec3| {
            // As fast as it can still brake on the way there.
            let wanted = view.velocity / unit + spot.normalize_or_zero() * (0.65 * spot.length() / size).sqrt().min(8.0);
            let hangs = smoothstep(3.4, 2.2, wanted.length());
            let way = wanted.normalize_or(flat).lerp(flat, hangs).normalize_or(flat);
            let more = (wanted - dragon.velocity / unit).dot(way);
            let up = (0.25 * spot.y / size - 0.3 * dragon.velocity.y / unit).clamp(-0.6, 1.0);
            // It pulls its nose up to brake, as birds do. Diving there would only make it faster.
            let flares = 0.45 * smoothstep(0.3, 2.5, -more);
            let way = way.with_y(way.y.max(-0.25 * (1.0 - smoothstep(0.0, 1.0, -more)))) + Vec3::Y * flares;
            Steer { aim: way, ahead: (0.7 * more).clamp(-1.0, 1.0), up: up * hangs, burst: more > 3.0 && strong, ..Default::default() }
        };
        if dragon.mode != Mode::Air {
            // It leaves the ground first.
            return Steer { aim: aim(to), walk: -flat, ahead: 1.0, up: 1.0, burst: true };
        }
        match self.plan {
            // Where the other one looks. In front of someone who flies it flies along.
            Plan::Show => hangs(view.to + view.front),
            // Close to someone on the ground, on the side that it came from, and a little above.
            Plan::Press if !view.flies => hangs(view.to + (Vec3::Y * 1.4 - flat * 2.4) * size),
            Plan::Climb => {
                // Towards the other one, and a little past it, so it comes out above.
                let past = Quat::from_rotation_y(self.side * 0.25) * flat;
                Steer { aim: past + Vec3::Y * 0.35, ahead: 1.0, up: 0.6, burst: strong, ..Default::default() }
            }
            Plan::Dive if !view.flies => {
                // Over the ground it turns around first, and then comes down to the neck of the other one.
                let round = view.off > 0.9;
                let up = if round { 0.25 } else { 0.0 };
                let ahead = if round { ((minds.turns - own) * 0.7).clamp(-0.9, 1.0) } else { 1.0 };
                let burst = view.off < 0.5 && view.far > 14.0 && strong;
                Steer { aim: aim(meets) + Vec3::Y * up, ahead, burst, ..Default::default() }
            }
            Plan::Dive => Steer { aim: aim(meets), ahead: 1.0, burst: view.far > 14.0 && strong, ..Default::default() },
            Plan::Press => speeds(aim(meets) + Vec3::Y * if view.far > 8.0 { low } else { 0.0 }),
            Plan::Round => {
                // Too much speed becomes height, and what is left of it goes into the air.
                let up = if view.off > 0.9 && stays { minds.zooms * smoothstep(minds.turns, minds.turns + 2.5, own) } else { 0.0 };
                speeds(aim(meets) + Vec3::Y * (up + low))
            }
            Plan::Break if !view.flies => {
                let on = way_on(dragon, flat);
                // Up like a swing, so it is slow at the top and turns around there in little room.
                Steer { aim: on + Vec3::Y * 0.9, ahead: 1.0, up: 1.0, burst: strong, ..Default::default() }
            }
            Plan::Break => {
                let aside = Quat::from_rotation_y(self.side * 0.7) * -flat;
                Steer { aim: aside + Vec3::Y * 0.22, ahead: 1.0, up: 0.3, burst: dragon.reserve > 0.15, ..Default::default() }
            }
            Plan::Flee => {
                let burst = dragon.reserve > 0.05;
                Steer { aim: -flat + Vec3::Y * if view.above > 0.0 { -0.04 } else { 0.05 }, ahead: 1.0, burst, ..Default::default() }
            }
        }
    }

    /// When to bite, and when to get out of the way.
    #[allow(clippy::too_many_arguments)]
    fn strike(
        &mut self,
        minds: &Minds,
        dragon: &Dragon,
        fighter: &mut Fighter,
        view: &View,
        old: &Seen,
        wish: &mut Steer,
        pace: f32,
        size: f32,
    ) {
        // It sees that the other one winds up, and gets away some time after that.
        let threat = old.winds && view.far < 11.0 && view.ahead.angle_between(-view.to) < 0.9;
        if threat && self.dodge.is_none() && dragon.fight.snaps() {
            let dodges = self.luck() < minds.dodges;
            self.dodge = Some(if dodges { 0.7 * pace * self.luck() } else { f32::MAX });
        }
        if let Some(left) = self.dodge {
            let left = left - TICK as f32;
            self.dodge = Some(left);
            if left <= 0.0 {
                // Across the way of the other one, and rather up than down.
                let line = (view.to - (view.velocity - dragon.velocity) * 0.3).normalize_or(Vec3::NEG_Z);
                let right = line.cross(Vec3::Y).normalize_or(Vec3::X);
                let side = if dragon.velocity.dot(right) > 0.0 { 1.0 } else { -1.0 };
                fighter.snap(right * side + Vec3::Y * if dragon.above > 2.0 { 0.5 - self.luck() } else { 0.6 });
                self.dodge = Some(f32::MAX);
            } else if !old.winds {
                self.dodge = None;
            }
        }

        // The jaws are out so long after it begins, and by then the other one is somewhere else.
        let fights = matches!(self.plan, Plan::Dive | Plan::Press | Plan::Round) && !old.down;
        let apart = view.velocity - dragon.velocity;
        let at = |seconds: f32| view.to + apart * seconds;
        // How close it comes to its middle in a while. The jaws are as long as the neck, and a body is thick.
        let reach = |seconds: f32| {
            let there = at(seconds);
            let off = (dragon.ahead() + 0.4 * dragon.velocity.normalize_or(dragon.ahead())).angle_between(there);
            (there.length() / size - 1.1, off)
        };
        let (first, all) = (LUNGES * pace, (WINDS + LUNGES) * pace);
        let bites = dragon.fight.winds() || dragon.fight.lunges();
        if dragon.fight.waits() > 0.0 {
            self.takes = None;
            fighter.press(false);
        } else {
            let (far, off) = reach(all);
            // A snap brings it a little closer.
            let darts = if dragon.fight.snaps() && dragon.reserve > 0.2 { minds.darts } else { 0.0 };
            let near = fights && far < REACHES + 0.6 + darts && off < 1.45;
            let takes = near && self.takes.unwrap_or_else(|| self.luck() < minds.bites);
            self.takes = near.then_some(takes);
            fighter.press(takes);
        }
        if dragon.fight.winds() && dragon.fight.snaps() && dragon.reserve > 0.2 {
            let (far, _) = reach(first);
            if far > REACHES - 0.3 && far < REACHES + 0.4 + minds.darts {
                fighter.snap(at(first));
            }
        }
        if bites {
            // The jaws go where it looks.
            wish.aim = (at(0.5 * first).normalize_or(view.to) + self.wrong).normalize_or(view.to);
        }
    }
}
