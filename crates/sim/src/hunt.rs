//! Dragons catch sheep, carry them, toss them and eat them, raw or toasted.
//!
//! How a dragon moves for that is the business of [`flight::grasp`]. This decides which sheep it goes for,
//! and what happens to that one: it hangs in a paw or in the jaws, falls, lies somewhere, or is gone.
//!
//! One key does nearly all of it. Held down in the air, it opens the claws, and the player flies low over a sheep
//! to catch it. On foot the dragon goes for what the player looks at. Then it eats it. Whoever lets go of the key
//! after the catch carries it along, and the next press eats it.

use bevy_ecs::prelude::*;
use dragon_core::glam::{DVec3, Quat, Vec3};
use dragon_core::{EntityId, TICK, lerp, smoothstep};
use flight::anatomy::GRAVITY;
use flight::grasp::{AIR, THROAT, throw};
use flight::pilot::unit;
use flight::{Anatomy, Around, Dragon, Limb, Mode, Prey, Style};
use protocol::sheep::{Doing, ENDS, Kind};
use serde::{Deserialize, Serialize};

use crate::breath::{Breath, OPEN};
use crate::burn::Fire;
use crate::drink::Thirst;
use crate::fireball::{Blast, Fireballs};
use crate::grapple::Grip;
use crate::needs::{Diet, Needs};
use crate::place::Place;
use crate::sheep::Sheep;
use crate::{Body, Clock, Id, Land, Wish, oil};

/// Metres from the nose to the tail of an adult sheep.
const LONG: f32 = 1.3;
/// How fast something swings that hangs in a paw or in the jaws, in radians per second, and how soon it stops.
const SWINGS: [(f32, f32); 2] = [(6.0, 0.30), (16.0, 0.75)];
/// How hot burning grass is, compared with one drop of fire.
const GLOWS: f32 = 0.35;
/// Seconds that a short press of the key counts.
const TAP: f32 = 0.35;
/// How far a ball of fire throws one, next to how far its flames reach.
const TOSSES: f32 = 1.2;

/// The numbers in `assets/data/hunt.ron`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Resource)]
#[serde(deny_unknown_fields)]
pub struct Hunting {
    pub sees: f32,
    pub leaves: f32,
    pub below: f32,
    pub far: (f32, f32),
    pub eats: f32,
    pub ram: f32,
    pub ewe: f32,
    pub lamb: f32,
    pub deer: f32,
    pub struggles: f32,
    pub deadly: f32,
    pub roasts: f32,
    pub lies: f32,
    pub returns: f32,
}

impl Hunting {
    fn weighs(&self, kind: Kind) -> f32 {
        match kind {
            Kind::Ram => self.ram,
            Kind::Ewe => self.ewe,
            Kind::Lamb => self.lamb,
            Kind::Deer => self.deer,
        }
    }
}

/// What a dragon has in mind.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hunt {
    /// Whether the key is down, and whether that is new.
    wish: bool,
    pressed: bool,
    /// Seconds that a short press still counts.
    left: f32,
    /// It should let go of what it has.
    drops: bool,
    /// What it goes for, or could go for, and whether it does. In the air that means open claws, with or without
    /// something below them.
    pub prey: Option<EntityId>,
    pub hunts: bool,
    /// Where the player looked when that was last in view.
    look: Vec3,
    /// Seconds since a catch in which the key stayed down.
    kept: Option<f32>,
    eats: bool,
    /// The same press doesn't go for another one.
    spent: bool,
    /// What the flight code needs to know about its prey. Each tick makes it anew.
    #[serde(skip)]
    pub aim: Option<Prey>,
    /// Where the sheep that the player looks at is, and how fast it moves, as long as it is not done. Its fire
    /// needs that.
    #[serde(skip)]
    pub sees: Option<(DVec3, Vec3)>,
    /// Metres to what it could go for, and less than that if the player looks straight at it.
    #[serde(skip)]
    pub away: Option<f32>,
}

impl Hunt {
    pub fn press(&mut self, on: bool) {
        if on && !self.wish {
            (self.pressed, self.spent, self.left) = (true, false, TAP);
        }
        self.wish = on;
    }

    pub fn let_go(&mut self) {
        self.drops = true;
    }

    /// Whether the key is down.
    pub fn down(&self) -> bool {
        self.wish
    }

    /// Whether it should do something because of a press that has done nothing yet.
    pub fn wants(&self) -> bool {
        (self.wish || self.left > 0.0) && !self.spent
    }

    /// The key is for something else now. `spent` says that this press has done that.
    pub fn rests(&mut self, spent: bool) {
        (self.prey, self.aim, self.away) = (None, None, None);
        self.spent |= spent;
    }
}

/// What happens to a sheep that doesn't stand on its own feet. See [`protocol::sheep::Loose`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Loose {
    turn: Quat,
    velocity: Vec3,
    /// Radians per second around the axes of the world.
    spin: Vec3,
    held: Option<(EntityId, Limb)>,
    /// From the paw or the jaws to its middle, as those are turned.
    off: Vec3,
    alive: bool,
    gone: f32,
    /// Seconds since someone caught it or let go of it, and who that was.
    since: f32,
    by: Option<EntityId>,
    /// Seconds on the ground.
    lies: f32,
}

impl Loose {
    /// How a sheep begins to hang or to fall.
    fn new(sheep: &Sheep) -> Self {
        let turn = Quat::from_rotation_y(-sheep.yaw);
        Self {
            turn,
            velocity: turn * Vec3::NEG_Z * sheep.pace,
            spin: Vec3::ZERO,
            held: None,
            off: Vec3::ZERO,
            alive: true,
            gone: 0.0,
            since: 0.0,
            by: None,
            lies: 0.0,
        }
    }

    pub fn shown(&self) -> protocol::sheep::Loose {
        let Self { turn, velocity, held, alive, gone, .. } = *self;
        protocol::sheep::Loose { turn, velocity, held, alive, gone }
    }

    /// Turns on for a tick, and swings towards another way to hang.
    fn swing(&mut self, aim: Quat, quick: f32, calm: f32) {
        let dt = TICK as f32;
        let off = aim * self.turn.inverse();
        let off = if off.w < 0.0 { -off } else { off }.to_scaled_axis();
        self.spin = (self.spin + off * (quick * quick * dt)) / (1.0 + 2.0 * calm * quick * dt);
        self.roll();
    }

    fn roll(&mut self) {
        self.spin = self.spin.clamp_length_max(14.0);
        self.turn = (Quat::from_scaled_axis(self.spin * TICK as f32) * self.turn).normalize();
    }

    fn let_go(&mut self, velocity: Vec3) {
        if let Some((by, _)) = self.held.take() {
            (self.by, self.since, self.lies, self.velocity) = (Some(by), 0.0, 0.0, velocity);
        }
    }
}

/// A turn that has these ways up and roughly ahead.
fn upright(up: Vec3, ahead: Vec3) -> Quat {
    let right = ahead.cross(up).normalize_or(Vec3::X);
    Quat::from_mat3(&dragon_core::glam::Mat3::from_cols(right, up, right.cross(up)))
}

impl Sheep {
    pub fn size(&self) -> f32 {
        self.kind.size()
    }

    /// From between its feet to the middle of its trunk.
    fn above(&self) -> DVec3 {
        let turn = self.loose.as_ref().map_or(Quat::IDENTITY, |loose| loose.turn);
        (turn * Vec3::Y * self.kind.middle()).as_dvec3()
    }

    pub fn middle(&self) -> DVec3 {
        self.position + self.above()
    }

    /// Whether nothing holds it up.
    fn falls(&self) -> bool {
        self.loose.as_ref().is_some_and(|loose| loose.held.is_none() && loose.lies == 0.0)
    }

    fn held(&self) -> Option<(EntityId, Limb)> {
        self.loose.as_ref().and_then(|loose| loose.held)
    }

    /// How fast it moves, and where to.
    fn moves(&self) -> Vec3 {
        self.loose.as_ref().map_or_else(|| Quat::from_rotation_y(-self.yaw) * Vec3::NEG_Z * self.pace, |loose| loose.velocity)
    }

    /// As a dragon sees it that wants to catch it.
    fn prey(&self, land: &Land, hunting: &Hunting) -> Prey {
        let at = self.middle();
        let wet = land.island.water(at.x, at.z).is_some_and(|level| f64::from(level) > self.position.y + 0.3);
        Prey {
            at,
            velocity: self.moves(),
            falls: self.falls(),
            thick: self.kind.thick(),
            mass: hunting.weighs(self.kind),
            ground: if wet { Vec3::Y } else { land.island.normal(at.x, at.z) },
        }
    }

    /// Hangs in a paw or in the jaws, that are `at` a place and turned in some way.
    fn hang(&mut self, hunting: &Hunting, dragon: &Dragon, anatomy: &Anatomy) {
        let (size, dt) = (self.size(), TICK as f32);
        let before = self.middle();
        let above = self.kind.middle();
        let Some(loose) = &mut self.loose else { return };
        let Some((_, limb)) = loose.held else { return };
        let (at, turn) = dragon.hold(anatomy, limb);
        let [turned, gone] = if limb == Limb::Jaws { dragon.grasp.swallowed(anatomy) } else { [0.0; 2] };
        loose.since += dt;
        loose.alive &= loose.since < hunting.struggles * if limb == Limb::Jaws { 0.5 } else { 1.0 };

        // It slides to where it hangs well, and on into the throat.
        let throat = THROAT * anatomy.size;
        let rest = match limb {
            Limb::Jaws => Vec3::Z * lerp(-0.25 * LONG * size * turned, throat + ENDS[1] * size, gone),
            _ => Vec3::NEG_Y * (0.8 * self.kind.thick()),
        };
        loose.off += (rest - loose.off) * (1.0 - (-7.0 * dt / anatomy.pace).exp());
        // What is behind the root of the tongue is down.
        let down = ((loose.off.z - throat) / size - ENDS[0]) / (ENDS[1] - ENDS[0]);
        loose.gone = if gone < 1.0 { (down * smoothstep(0.6, 1.0, turned)).clamp(0.0, 1.0) } else { 1.0 };
        let middle = dragon.position + (at + turn * loose.off).as_dvec3();
        let velocity = ((middle - before) / TICK).as_vec3();
        let pull = (velocity - loose.velocity) / dt;
        loose.velocity = velocity;

        let (quick, calm) = SWINGS[usize::from(limb == Limb::Jaws)];
        let aim = if limb == Limb::Jaws {
            // Crosswise first, and then with its nose to the throat.
            let side = if (loose.turn * Vec3::NEG_Z).dot(turn * Vec3::X) > 0.0 { 1.0 } else { -1.0 };
            let part = lerp(0.5, 1.0, turned);
            turn * Quat::from_rotation_y(-side * part * std::f32::consts::PI)
        } else {
            // It hangs down, and trails behind when the dragon speeds up, turns or flies fast.
            let wind = velocity * (velocity.length() * 0.0035);
            let up = (Vec3::Y * GRAVITY + pull.clamp_length_max(2.0 * GRAVITY) + wind).normalize_or(Vec3::Y);
            upright(up, turn * Vec3::NEG_Z)
        };
        loose.swing(aim, quick / size.sqrt(), calm);
        self.position = middle - (loose.turn * Vec3::Y * above).as_dvec3();
    }

    /// Falls, hits something, slides and lies there. One that still lives gets up and runs.
    fn fall(&mut self, land: &Land, hunting: &Hunting) {
        let (size, dt) = (self.size(), TICK as f32);
        let mut p = self.middle();
        let Some(loose) = &mut self.loose else { return };
        loose.since += dt;
        if loose.lies > 4.0 && loose.velocity.length() < 0.05 {
            loose.lies += dt;
            return;
        }
        let place = Place { island: &land.island, trunks: &land.trunks, at: p, caved: land.island.in_cave(p) };
        loose.velocity.y -= GRAVITY * dt;
        loose.velocity *= 1.0 - AIR * loose.velocity.length() * dt;
        p += (loose.velocity * dt).as_dvec3();
        let thick = self.kind.thick();
        if let Some((far, out)) = place.wall(p)
            && far < thick
        {
            p += (out * (thick - far)).as_dvec3();
            loose.velocity -= out * (1.2 * loose.velocity.dot(out).min(0.0));
        }

        let floor = place.floor(p);
        let water = place.water(p).filter(|&level| level > floor.height + 0.3);
        let (level, up) = water.map_or((floor.height, floor.up), |level| (level, Vec3::Y));
        // On its side it lies lower than on its feet.
        let stands = (loose.turn * Vec3::Y).dot(up);
        let high = match water {
            Some(_) => 0.2 * thick,
            None => lerp(thick, self.kind.middle(), stands.max(0.0).powi(2)),
        };
        if p.y < level + f64::from(high) {
            p.y = level + f64::from(high);
            let into = -loose.velocity.dot(up);
            // Sheep that fall into the sea don't come back.
            loose.alive &= into < hunting.deadly && water.is_none();
            loose.velocity += up * (1.15 * into.max(0.0));
            let along = loose.velocity - up * loose.velocity.dot(up);
            let brakes = if water.is_some() { 1.5 * along.length() } else { 0.6 * GRAVITY } * dt;
            loose.velocity -= along.normalize_or_zero() * brakes.min(along.length());
            loose.lies += dt;
            // It comes to lie on its side, or on its feet.
            let side = loose.turn * Vec3::X;
            let now = if loose.alive { loose.turn * Vec3::Y } else { side * if side.dot(up) < 0.0 { -1.0 } else { 1.0 } };
            let aim = Quat::from_rotation_arc(now, up) * loose.turn;
            loose.spin += up.cross(along) * (1.5 * dt / thick);
            loose.swing(aim, 6.0 / size.sqrt(), 0.6);
            if loose.alive && stands > 0.96 && along.length() < 1.5 && loose.lies > 0.4 {
                let ahead = loose.turn * Vec3::NEG_Z;
                (self.yaw, self.way) = (ahead.x.atan2(-ahead.z), ahead.x.atan2(-ahead.z));
                (self.doing, self.left, self.pace) = (Doing::Flee, 3.0, 0.0);
                self.position = p.with_y(level);
                self.loose = None;
                return;
            }
        } else {
            loose.lies = 0.0;
            loose.spin *= 1.0 - 0.3 * dt;
            loose.roll();
        }
        self.position = p - (loose.turn * Vec3::Y * self.kind.middle()).as_dvec3();
    }
}

/// Every dragon looks for something to catch.
pub(crate) fn choose(
    hunting: Res<Hunting>,
    land: Res<Land>,
    sheep: Query<(&Id, &Sheep), Without<Body>>,
    mut dragons: Query<(&Id, &Wish, &Body, &Thirst, &Grip, &mut Hunt)>,
) {
    for (id, wish, body, thirst, grip, mut hunt) in &mut dragons {
        let hunt = &mut *hunt;
        let Body { anatomy, dragon, style } = body;
        hunt.left = (hunt.left - TICK as f32).max(0.0);
        (hunt.aim, hunt.sees, hunt.away, hunt.hunts) = (None, None, None, false);
        let holds = Limb::ALL.into_iter().any(|limb| dragon.grasp.holds(limb));
        if holds || dragon.mode == Mode::Water || *style != Style::Poses {
            hunt.prey = None;
            continue;
        }
        // The key is for another dragon if there is one, and then claws open for that.
        if grip.with().is_some() || grip.near.is_some() {
            (hunt.prey, hunt.hunts) = (None, grip.with().is_none() && dragon.mode == Mode::Air && hunt.wants());
            continue;
        }

        // The middle of the picture is a little below where the dragon flies.
        let aim = if wish.0.aim.is_finite() { wish.0.aim.normalize_or(dragon.ahead()) } else { dragon.ahead() };
        let down = aim.y.clamp(-1.0, 1.0).asin() - hunting.below;
        let flat = aim.with_y(0.0).normalize_or(dragon.ahead());
        let aim = flat * down.cos() + Vec3::Y * down.sin();
        let from = dragon.position + DVec3::Y * f64::from(0.9 * anatomy.size);
        let flies = dragon.mode == Mode::Air;
        let far = if flies { hunting.far.0 } else { hunting.far.1 };
        // How well one could catch a sheep, where less is better.
        let cost = |sheep: &Sheep, far: f32| {
            let to = (sheep.middle() - from).as_vec3();
            let away = to.length() / anatomy.size;
            if sheep.held().is_some() || away > far {
                return None;
            }
            if sheep.falls() && away < 25.0 {
                return Some(0.02 * away - 1.0);
            }
            // What is close is hard to have in the middle of the picture.
            let wide = hunting.sees + 0.9 * smoothstep(9.0, 2.0, away);
            let angle = to.angle_between(aim);
            (angle < wide).then_some(angle + 0.35 * away / far)
        };

        let reaches = dragon.grasp.reaches();
        // The key is for the water if that is closer.
        let wants = hunt.wants() && thirst.spot.is_none() || reaches && !flies;
        let old = hunt.prey.and_then(|prey| sheep.iter().find(|(id, _)| id.0 == prey)).map(|(_, sheep)| sheep);
        let old = old.filter(|sheep| sheep.held().is_none());
        // Something in the air doesn't wait.
        let falls = sheep.iter().any(|(_, sheep)| sheep.falls() && cost(sheep, far).is_some());
        let stays = old.filter(|sheep| !flies && (reaches || !falls || sheep.falls())).is_some_and(|sheep| {
            if cost(sheep, 1.5 * far).is_some() {
                hunt.look = aim;
                return wants;
            }
            // The dragon may have run past it. Only a player who looks somewhere else ends the hunt.
            reaches || wants && aim.angle_between(hunt.look) < hunting.leaves
        });
        if !stays {
            let better = |a: &(f32, EntityId), b: &(f32, EntityId)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
            let costs = sheep.iter().filter_map(|(id, sheep)| {
                let again = if hunt.prey == Some(id.0) { 0.12 } else { 0.0 };
                cost(sheep, far).map(|cost| (cost - again, id.0))
            });
            hunt.prey = costs.min_by(better).map(|(_, id)| id);
            hunt.look = aim;
        }

        let chosen = sheep.iter().find(|(id, _)| Some(id.0) == hunt.prey);
        hunt.away = chosen.map(|(_, sheep)| {
            let to = (sheep.middle() - from).as_vec3();
            to.length() * smoothstep(0.08, 0.22, to.angle_between(aim))
        });

        // Fire goes for it too, until it is done.
        let raw = sheep.iter().find(|(id, sheep)| Some(id.0) == hunt.prey && sheep.toasted < 1.2);
        hunt.sees = raw.map(|(_, sheep)| (sheep.middle(), sheep.moves()));

        // It needs a moment after it tossed something.
        let own = |sheep: &Sheep| sheep.loose.as_ref().is_some_and(|loose| loose.by == Some(id.0) && loose.since < 0.7 * anatomy.pace);
        if flies {
            hunt.hunts = wants;
            if !wants {
                continue;
            }
            // Its claws take what comes closest to them, wherever the player looks.
            let place =
                Place { island: &land.island, trunks: &land.trunks, at: dragon.position, caved: land.island.in_cave(dragon.position) };
            let near = f64::from(40.0 * anatomy.size);
            let meets = sheep.iter().filter_map(|(id, sheep)| {
                if sheep.held().is_some() || own(sheep) || sheep.middle().distance_squared(dragon.position) > near * near {
                    return None;
                }
                let prey = sheep.prey(&land, &hunting);
                let again = if reaches && hunt.prey == Some(id.0) { 1.0 } else { 0.0 };
                dragon.meets(anatomy, &place, &prey).map(|cost| (cost - again, id.0, prey))
            });
            if let Some((_, id, prey)) = meets.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))) {
                (hunt.prey, hunt.aim) = (Some(id), Some(prey));
            }
            continue;
        }

        // Whoever leaps does that first.
        if wants
            && wish.0.up <= 0.5
            && let Some((_, prey)) = sheep.iter().find(|(id, _)| Some(id.0) == hunt.prey)
            && !own(prey)
        {
            hunt.aim = Some(prey.prey(&land, &hunting));
            hunt.hunts = true;
        }
    }
}

impl Sheep {
    /// A ball of fire bursts, which toasts it and throws it away from there, if it is near.
    fn tossed(&mut self, blast: &Blast) {
        let to = (self.middle() - blast.at).as_vec3();
        let share = 1.0 - (to.length() - 0.5 * self.size()).max(0.0) / (TOSSES * oil::flames(blast.oil));
        if share <= 0.0 {
            return;
        }
        self.toasted = (self.toasted + 1.3 * share).min(2.0);
        if self.toasted <= 0.3 {
            return;
        }
        let new = Loose::new(self);
        let loose = self.loose.get_or_insert(new);
        loose.alive = false;
        if loose.held.is_none() {
            let push = blast.velocity.normalize_or_zero() * 0.6;
            let away = (to.normalize_or(Vec3::Y) + push).with_y(0.0).normalize_or_zero();
            loose.velocity += (away * 7.0 + Vec3::Y * 6.0) * share * oil::size(blast.oil).sqrt();
            loose.spin += Vec3::Y.cross(away) * (5.0 * share);
            loose.lies = 0.0;
        }
    }
}

/// Fire toasts what it touches, and nobody survives much of it. Burning grass does it more slowly.
pub(crate) fn roast(
    (hunting, clock, land, ground): (Res<Hunting>, Res<Clock>, Res<Land>, Res<Fire>),
    balls: Res<Fireballs>,
    dragons: Query<(&Id, &Body, &Breath)>,
    mut sheep: Query<&mut Sheep, Without<Body>>,
) {
    let mut fires: Vec<_> = dragons.iter().filter(|(_, _, breath)| !breath.jet.drops.is_empty()).collect();
    fires.sort_by_key(|(id, ..)| id.0);
    sheep.par_iter_mut().for_each(|mut sheep| {
        let middle = sheep.middle();
        for blast in &balls.blasts {
            sheep.tossed(blast);
        }
        let mut heat = 0.0;
        for (id, body, breath) in &fires {
            let reach = f64::from(0.45 * sheep.size() + 0.75 * body.anatomy.growth);
            if middle.distance(body.dragon.position) > 160.0 {
                continue;
            }
            if sheep.held() == Some((id.0, Limb::Jaws)) {
                // Between its own teeth, behind where the jet begins.
                heat += 0.9 * smoothstep(OPEN, 1.0, breath.now.length());
                continue;
            }
            let near = breath.jet.drops.iter().filter(|drop| drop.at.distance_squared(middle) < reach * reach);
            heat += near.map(|drop| 1.0 - drop.age).sum::<f32>();
        }
        let above = (middle.y - f64::from(land.island.height(middle.x, middle.z))) as f32;
        // That alone doesn't burn a meal.
        if sheep.toasted < 1.0
            && (-0.5..1.5 * sheep.size()).contains(&above)
            && ground.burns.burning(middle, 0.8 * sheep.size(), clock.tick)
        {
            heat += GLOWS;
        }
        if heat <= 0.0 {
            return;
        }
        let hot = 1.0 - (-heat / 1.5).exp();
        sheep.toasted = (sheep.toasted + hot * TICK as f32 / hunting.roasts).min(2.0);
        if sheep.toasted > 0.3 {
            let new = Loose::new(&sheep);
            sheep.loose.get_or_insert(new).alive = false;
        }
    });
}

/// Dragons take hold, carry, let go and eat, and what nobody holds falls.
pub(crate) fn grab(
    (hunting, diet, land): (Res<Hunting>, Res<Diet>, Res<Land>),
    mut commands: Commands,
    mut dragons: Query<(&Id, &Wish, &mut Body, &mut Hunt, &mut Needs, &Breath)>,
    mut sheep: Query<(Entity, &Id, &mut Sheep), Without<Body>>,
) {
    // In a fixed order, or a save would decide who is first.
    let mut dragons: Vec<_> = dragons.iter_mut().collect();
    dragons.sort_by_key(|dragon| dragon.0.0);
    let mut flock: Vec<_> = sheep.iter_mut().collect();
    flock.sort_by_key(|(_, id, _)| id.0);
    // First they all move, like the dragons did, or at full speed one would grab a tick beside them.
    for (entity, _, sheep) in &mut flock {
        let Some(loose) = &mut sheep.loose else { continue };
        if let Some((by, _)) = loose.held {
            // Its dragon has left.
            if dragons.binary_search_by(|dragon| dragon.0.0.cmp(&by)).is_err() {
                let velocity = loose.velocity;
                loose.let_go(velocity);
            }
            continue;
        }
        if loose.lies > hunting.lies {
            commands.entity(*entity).despawn();
            continue;
        }
        sheep.fall(&land, &hunting);
    }

    for (id, wish, body, hunt, needs, breath) in &mut dragons {
        let id = id.0;
        let Body { anatomy, dragon, .. } = &mut **body;
        let hunt = &mut **hunt;
        if hunt.hunts
            && let Some((_, _, sheep)) = flock.iter_mut().find(|(_, id, _)| Some(id.0) == hunt.prey)
            && sheep.held().is_none()
            && sheep.loose.as_ref().is_none_or(|loose| loose.lies <= hunting.lies)
            && let Some((limb, gap)) = dragon.catches(anatomy, &sheep.prey(&land, &hunting))
        {
            let new = Loose::new(sheep);
            let loose = sheep.loose.get_or_insert(new);
            loose.held = Some((id, limb));
            loose.off = dragon.hold(anatomy, limb).1.inverse() * gap;
            (loose.by, loose.since, loose.lies) = (Some(id), 0.0, 0.0);
            (hunt.kept, hunt.eats, hunt.spent, hunt.pressed) = (hunt.wish.then_some(0.0), false, true, false);
        }

        // The key.
        let has = |limb: Limb, dragon: &Dragon| dragon.grasp.holds(limb);
        let paw = [Limb::Right, Limb::Left].into_iter().find(|&limb| has(limb, dragon));
        // Whoever presses it during a toss already means the catch after that.
        let holds = paw.is_some() || has(Limb::Jaws, dragon) && !dragon.grasp.tosses();
        hunt.kept = hunt.kept.filter(|_| hunt.wish && holds).map(|kept| kept + TICK as f32);
        hunt.eats = holds && (hunt.eats || hunt.pressed || hunt.kept.is_some_and(|kept| kept > hunting.eats));
        hunt.spent |= hunt.wish && holds;
        if !dragon.grasp.tosses() {
            hunt.pressed = false;
        }
        if std::mem::take(&mut hunt.drops) && holds {
            if let Some(paw) = paw {
                dragon.grasp.free(paw);
            } else if dragon.grasp.eats() && dragon.grasp.swallowed(anatomy)[1] < 0.2 {
                dragon.grasp.free(Limb::Jaws);
            } else {
                dragon.grasp.toss(anatomy);
            }
            (hunt.eats, hunt.kept) = (false, None);
        }
        // For fire, and for a landing on all four feet, it takes what a paw has into its mouth.
        let brings = paw.is_some() && !has(Limb::Jaws, dragon) && (breath.wish || dragon.mode == Mode::Air && wish.0.up < -0.1);
        if hunt.eats || brings {
            dragon.grasp.eat(anatomy);
        }
        if let Some(paw) = paw.filter(|_| dragon.mode != Mode::Air) {
            dragon.grasp.free(paw);
        }
        let passes = dragon.grasp.passes();
        if let Some(paw) = passes {
            dragon.grasp.pass(paw);
        }
        let tossed = dragon.grasp.tossed();
        if tossed {
            dragon.grasp.free(Limb::Jaws);
        }

        for (entity, _, sheep) in &mut flock {
            let Some((_, limb)) = sheep.held().filter(|held| held.0 == id) else { continue };
            let middle = sheep.middle();
            let mass = hunting.weighs(sheep.kind);
            let toasted = sheep.toasted;
            let Some(loose) = &mut sheep.loose else { continue };
            if passes == Some(limb) {
                let (at, turn) = dragon.hold(anatomy, Limb::Jaws);
                loose.held = Some((id, Limb::Jaws));
                loose.off = turn.inverse() * ((middle - dragon.position).as_vec3() - at);
            } else if tossed && limb == Limb::Jaws {
                loose.let_go(throw(anatomy, dragon.velocity));
                // It turns over in the air.
                loose.spin = dragon.turn * Vec3::X * 5.0;
            } else if !dragon.grasp.holds(limb) {
                let velocity = loose.velocity.clamp_length_max(dragon.velocity.length() + 2.0 * unit(anatomy));
                loose.let_go(velocity);
            } else if limb == Limb::Jaws && dragon.grasp.swallowed(anatomy)[1] >= 1.0 {
                dragon.grasp.done();
                needs.eat(&diet, anatomy, mass, toasted);
                hunt.eats = false;
                commands.entity(*entity).despawn();
            } else {
                sheep.hang(&hunting, dragon, anatomy);
            }
        }
    }
}
