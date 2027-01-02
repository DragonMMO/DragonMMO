//! Minds of opponents.
//!
//! An opponent is a dragon without a player. Its mind sends the same wishes to the same body as a player
//! does, and sees everything a little late. It thinks in three steps: what it wants, what suits this moment,
//! and how to fly there. In the second step each option gets points, and the ontology says how much each
//! one counts. The system `decide` lets all minds think.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use defs::{Biting, Clawing, OpponentMind};
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, TICK, lerp, smoothstep};
use flight::pilot::unit;
use flight::strike::REACHES;
use flight::{Anatomy, Dragon, Mode, Steer, rake};
use serde::{Deserialize, Serialize};

use crate::Land;
use crate::components::Fighter;
use crate::developer::wary::Wary;
use crate::grapple::Grip;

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
pub(crate) struct Seen {
    pub at: DVec3,
    pub velocity: Vec3,
    pub ahead: Vec3,
    pub winds: bool,
    /// It can't fight now, or nobody gets to it.
    pub down: bool,
    pub flies: bool,
    /// From there to a place in the air that it looks at.
    pub front: Vec3,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rival {
    pub foe: Option<EntityId>,
    /// What it saw last, newest at the end.
    pub seen: VecDeque<Seen>,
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
    pub turns: Vec3,
    pub before: Vec3,
    /// It has shown itself, and for how many seconds in front of the other one.
    warned: bool,
    shows: f32,
    /// Whether it wants to hang in front of someone on the ground next, and not only dive past.
    close_in: bool,
    /// Which way it circles, to the left or to the right.
    pub side: f32,
    /// Whether it takes the chance to bite that it sees, once it has decided that.
    takes: Option<bool>,
    /// The same for its claws.
    swipes: Option<bool>,
    /// Seconds until it dodges the bite that it sees coming, once it has decided that.
    dodge: Option<f32>,
    /// Whether it wants to grab the other one that is so close, once it has decided that.
    grabs: Option<bool>,
    /// Seconds until it bites or jerks while they hold each other.
    jerks: f32,
    /// It never comes back, and is gone when it is far enough away.
    pub leaves: bool,
    /// Whether it stays when nobody is left to fight.
    pub stays: bool,
    luck: u32,
    /// Nobody looks after it, so it watches the land itself.
    pub wary: Wary,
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
            swipes: None,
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
    // fixed: a small generator of numbers
    fn luck(&mut self) -> f32 {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 17;
        self.luck ^= self.luck << 5;
        (self.luck >> 8) as f32 / (1 << 24) as f32
    }

    pub fn plans(&mut self, plan: Plan) {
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
    // fixed: a turn that is nearly none, and one that is as much as anyone can guess
    /// Where the other one will be so many seconds from now, if it goes on turning as it does.
    fn later(&self, seconds: f32) -> Vec3 {
        let half = (0.5 * self.turns * seconds).clamp_length_max(1.2);
        let angle = half.length();
        let share = if angle > 1e-3 { angle.sin() / angle } else { 1.0 };
        self.to + Quat::from_scaled_axis(half) * self.velocity * (seconds * share)
    }

    /// Where someone meets it who flies there with so many metres per second.
    // fixed: seconds in which one can guess that
    fn meets(&self, speed: f32) -> Vec3 {
        let mut seconds = 0.0;
        for _ in 0..6 {
            seconds = (self.later(seconds).length() / speed.max(1.0)).min(7.0);
        }
        self.later(seconds)
    }
}

// fixed: a little above, and not in the ground
/// From a dragon to the place in the air where an opponent shows itself: where that one looks, and a little above.
/// If it is in the cave, that is outside.
pub(crate) fn front(land: &Land, shows: f32, at: DVec3, size: f32, look: Vec3, ahead: Vec3) -> Vec3 {
    let island = &land.island;
    if let Some(cliffs) = island.place("cliffs").filter(|_| island.in_cave(at)) {
        return (cliffs - at).as_vec3();
    }
    let flat = look.with_y(0.0).try_normalize().unwrap_or(ahead.with_y(0.0).normalize_or(Vec3::NEG_Z));
    let spot = at + (flat * (shows * size)).as_dvec3();
    let ground = island.floor(spot.with_y(4000.0)) + f64::from(6.0 * size);
    (spot.with_y((at.y + f64::from(3.0 * size)).max(ground)) - at).as_vec3()
}

// fixed: how much it turns away from the other one
/// Straight on, but not back to the other one.
fn way_on(dragon: &Dragon, flat: Vec3) -> Vec3 {
    let on = dragon.velocity.with_y(0.0).normalize_or(-flat);
    (on - flat * 0.4).normalize_or(-flat)
}

impl Rival {
    // fixed: how it guesses what the other one does next. How well is in the ontology
    #[allow(clippy::too_many_arguments)]
    pub fn fly(
        &mut self,
        rules: &OpponentMind,
        (biting, clawing): (&Biting, &Clawing),
        anatomy: &Anatomy,
        dragon: &Dragon,
        wish: &mut Steer,
        fighter: &mut Fighter,
    ) {
        let dt = TICK as f32;
        let (size, unit) = (anatomy.size, unit(anatomy));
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
            low: smoothstep(rules.low_below, 0.3 * rules.low_below, dragon.above * anatomy.span / size),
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
            self.next = rules.thinks_seconds * (0.8 + 0.4 * self.luck());
            self.drifts = Vec3::new(self.luck() - 0.5, self.luck() - 0.5, self.luck() - 0.5) * (2.0 * rules.aims_wrong);
            self.choose(rules, dragon, fighter, &view, &old);
        }
        self.wrong += (self.drifts - self.wrong) * (3.0 * dt).min(1.0);

        *wish = self.steer(rules, dragon, &view, (unit, size));
        self.strike((rules, biting, clawing), anatomy, dragon, fighter, &view, &old, wish);
    }

    /// Whether it grabs the other one, now that this is close enough. It decides that only once each time.
    // fixed: from where on it is behind the other one
    pub fn wants(&mut self, rules: &OpponentMind, dragon: &Dragon, grip: &Grip, seen: &Seen) -> bool {
        self.jerks = rules.reacts_seconds;
        let fights = matches!(self.plan, Plan::Dive | Plan::Press | Plan::Round) && !seen.down && !self.leaves;
        if grip.near.is_none() || grip.near != self.foe || !fights || dragon.reserve < rules.grabs_with {
            self.grabs = None;
            return false;
        }
        let behind = seen.ahead.dot(dragon.ahead()) > 0.3;
        let chance = if behind { rules.grabs_behind } else { rules.grabs_front };
        let luck = self.luck();
        *self.grabs.get_or_insert(luck < chance)
    }

    /// What it does while the two hold each other. Says whether it goes on holding.
    // fixed: how a good pilot flies then. When it lets go, and how often it jerks, is in the ontology
    pub fn clinches(
        &mut self,
        rules: &OpponentMind,
        anatomy: &Anatomy,
        dragon: &Dragon,
        grip: &Grip,
        wish: &mut Steer,
        fighter: &mut Fighter,
    ) -> bool {
        let dt = TICK as f32;
        (self.grabs, self.takes, self.swipes, self.dodge) = (None, None, None, None);
        self.since += dt;
        self.jerks -= dt;
        let flies = dragon.mode == Mode::Air;
        let high = dragon.above * anatomy.span / anatomy.size;
        let ahead = dragon.velocity.with_y(0.0).normalize_or(dragon.ahead().with_y(0.0).normalize_or(Vec3::NEG_Z));
        // Up and away from the land, and whoever stands pushes.
        let up = if flies { smoothstep(2.0 * rules.nerve_above, 0.5 * rules.nerve_above, high) } else { 0.0 };
        let circles = Quat::from_rotation_y(0.7 * self.side) * ahead;
        *wish = Steer {
            aim: circles + Vec3::Y * 0.3 * up,
            walk: if flies { Vec3::ZERO } else { circles },
            ahead: 0.6,
            up,
            ..Default::default()
        };
        fighter.press(self.jerks <= 0.0 && !grip.carries());
        // From a back that is the last thing it does there. Face to face, it uses its claws while its jaws rest.
        let swipes = if grip.rides() { dragon.reserve < rules.rakes_below } else { dragon.fight.waits() > 0.0 };
        fighter.swipe(self.jerks <= 0.0 && !grip.carries() && swipes);
        if grip.hold.is_none() {
            // It throws itself to one side and then to the other one.
            if self.jerks <= 0.0 && dragon.fight.snaps() {
                self.side = -self.side;
                fighter.throw(dragon.turn * Vec3::X * self.side + Vec3::Y * (0.6 * self.luck() - 0.2));
                self.jerks = rules.jerks_seconds * (0.6 + 0.8 * self.luck());
            }
            self.plans(Plan::Break);
            return false;
        }
        self.plans(Plan::Press);
        self.close = 0.0;
        // Falling into the ground together hurts both.
        let falls = flies && high < rules.nerve_above * smoothstep(0.0, 5.0, -dragon.velocity.y / unit(anatomy)).max(0.12);
        !(fighter.beaten || falls || grip.rides() && dragon.reserve < rules.drops_below)
    }

    /// What suits this moment.
    // fixed: from where on something fades into something else. What it likes is in the ontology
    fn choose(&mut self, rules: &OpponentMind, dragon: &Dragon, fighter: &mut Fighter, view: &View, old: &Seen) {
        let was = self.plan;
        if fighter.beaten || (fighter.life < rules.flees_below && !self.stays) {
            // Whoever flees has given up, and nobody hurts it any more.
            self.leaves |= !self.stays;
            fighter.beaten |= self.leaves;
            self.plans(Plan::Flee);
            return;
        }
        // At first it only shows itself, and it leaves someone alone who can't fight.
        let warns = if self.warned {
            self.since < 0.4 * rules.warns_seconds
        } else {
            self.shows < rules.warns_seconds && self.since < 4.0 * rules.warns_seconds
        };
        if was == Plan::Show && warns && fighter.calm > self.since {
            if self.shows > 0.2 * rules.warns_seconds && fighter.calls == 0 {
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
                if self.close < rules.hangs_seconds && self.since < 3.0 * rules.hangs_seconds && dragon.reserve > 0.15 && !past {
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
                self.close_in = self.luck() < rules.hangs_often;
            }
            self.plans(if past || away { Plan::Break } else { Plan::Dive });
            return;
        }
        let strong = smoothstep(0.12, 0.4, dragon.reserve);
        let deep = smoothstep(4.0, 9.0, view.above);
        let behind = smoothstep(0.7, 1.5, view.off);
        // Once it has begun to get away, it does that properly.
        let away = was == Plan::Break && self.since < 2.4 && view.far < 16.0;
        let tangled = smoothstep(0.6, 1.0, self.close / rules.tangles_seconds) * f32::from(self.fresh == 0.0);
        let points = [
            (
                Plan::Climb,
                rules.likes_climb
                    * strong
                    * smoothstep(rules.wants_above, 0.0, view.above)
                    * smoothstep(lerp(10.0, 4.0, view.low), lerp(24.0, 12.0, view.low), view.far)
                    * smoothstep(70.0, 45.0, view.far),
            ),
            (Plan::Dive, rules.likes_dive * deep * smoothstep(1.7, 0.9, view.off) * smoothstep(6.0, 12.0, view.far)),
            (Plan::Press, rules.likes_press * (1.0 - 0.7 * behind) * smoothstep(70.0, 16.0, view.far).max(0.55)),
            (Plan::Round, rules.likes_round * behind),
            (Plan::Break, rules.likes_break * f32::from(away).max(tangled)),
        ];
        let (mut best, mut most) = (Plan::Press, 0.0);
        for (plan, points) in points {
            let points = points + if plan == was { rules.keeps_plan } else { 0.0 } + 0.10 * self.luck();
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
    // fixed: how a good pilot flies each of these. How good it is is in the ontology
    fn steer(&self, rules: &OpponentMind, dragon: &Dragon, view: &View, (unit, size): (f32, f32)) -> Steer {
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
        let stays = view.later(rules.tight_later).length() < rules.tight_within * size;
        let wanted = if view.off > 0.9 && stays {
            rules.turns_speed
        } else if theirs < -3.0 {
            10.0
        } else {
            (view.velocity.length() / unit + 0.35 * (view.far - 2.5)).clamp(rules.turns_speed, 12.0)
        };
        let meets = view.meets(own.max(0.8 * wanted) * unit).normalize_or(to);
        let speeds = |aim: Vec3| {
            // A turn that climbs is as tight as one that brakes.
            if view.off > 0.9 && view.low > rules.climbs_in_turns {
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
                let ahead = if round { ((rules.turns_speed - own) * 0.7).clamp(-0.9, 1.0) } else { 1.0 };
                let burst = view.off < 0.5 && view.far > 14.0 && strong;
                Steer { aim: aim(meets) + Vec3::Y * up, ahead, burst, ..Default::default() }
            }
            Plan::Dive => Steer { aim: aim(meets), ahead: 1.0, burst: view.far > 14.0 && strong, ..Default::default() },
            Plan::Press => speeds(aim(meets) + Vec3::Y * if view.far > 8.0 { low } else { 0.0 }),
            Plan::Round => {
                // Too much speed becomes height, and what is left of it goes into the air.
                let up = if view.off > 0.9 && stays {
                    rules.zooms_up * smoothstep(rules.turns_speed, rules.turns_speed + 2.5, own)
                } else {
                    0.0
                };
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

    /// When to bite or to use its claws, and when to get out of the way.
    // fixed: how it finds the way out, and when jaws and claws would arrive
    #[allow(clippy::too_many_arguments)]
    fn strike(
        &mut self,
        (rules, biting, clawing): (&OpponentMind, &Biting, &Clawing),
        anatomy: &Anatomy,
        dragon: &Dragon,
        fighter: &mut Fighter,
        view: &View,
        old: &Seen,
        wish: &mut Steer,
    ) {
        let (pace, size) = (anatomy.pace, anatomy.size);
        // It sees that the other one winds up, and gets away some time after that.
        let threat = old.winds && view.far < rules.threat_within && view.ahead.angle_between(-view.to) < rules.threat_angle;
        if threat && self.dodge.is_none() && dragon.fight.snaps() {
            let dodges = self.luck() < rules.dodges_bites;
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
                fighter.throw(right * side + Vec3::Y * if dragon.above > 2.0 { 0.5 - self.luck() } else { 0.6 });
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
        let (first, all) = (biting.lunges * pace, (biting.winds_up + biting.lunges) * pace);
        let bites = dragon.fight.winds() || dragon.fight.lunges();
        if dragon.fight.waits() > 0.0 {
            self.takes = None;
            fighter.press(false);
        } else {
            let (far, off) = reach(all);
            // A snap brings it a little closer.
            let darts = if dragon.fight.snaps() && dragon.reserve > 0.2 { rules.darts_farther } else { 0.0 };
            let near = fights && far < REACHES + 0.6 + darts && off < 1.45;
            let takes = near && self.takes.unwrap_or_else(|| self.luck() < rules.takes_bites);
            self.takes = near.then_some(takes);
            fighter.press(takes);
        }
        // Claws don't reach as far, but there they are as good.
        let when = rake::lands(clawing.claw_winds, clawing.claw_cuts) * pace;
        let (far, off) = reach(when);
        let near = fights && far < rake::REACHES && off < 1.1 && dragon.reserve > 0.15;
        let swipes = near && self.swipes.unwrap_or_else(|| self.luck() < rules.takes_swipes);
        self.swipes = near.then_some(swipes);
        let rests = dragon.fight.waits() > 0.0 || self.takes != Some(true);
        fighter.swipe(swipes && rests && !bites && dragon.fight.rake.waits() <= 0.0);
        if dragon.fight.rake.winds(anatomy) {
            wish.aim = (at(0.5 * when).normalize_or(view.to) + self.wrong).normalize_or(view.to);
        }
        if dragon.fight.winds() && dragon.fight.snaps() && dragon.reserve > 0.2 {
            let (far, _) = reach(first);
            if far > REACHES - 0.3 && far < REACHES + 0.4 + rules.darts_farther {
                fighter.throw(at(first));
            }
        }
        if bites {
            // The jaws go where it looks.
            wish.aim = (at(0.5 * first).normalize_or(view.to) + self.wrong).normalize_or(view.to);
        }
    }
}
