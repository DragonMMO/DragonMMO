//! Where a ball of fire goes: to whatever the player sees above the own dragon, a little above the middle of the
//! picture. The camera is behind it, so the way of the ball only gets there if somebody finds out how far away that is.
//!
//! While the ball grows, a ring shows that place and dots show the way there, as the ball will really fly. If somebody
//! moves, a small circle shows where to put the ring to hit them. Nobody aims for the player, and the ball never turns.

use defs::Creature;
use dragon_core::{EntityId, smoothstep};
use flight::Anatomy;
use flight::anatomy::size_of;
use flight::strike::{Part, Piece, closest};
use glam::{DVec3, Quat, Vec2, Vec3, Vec3A};
use protocol::{Animal, Dragon, Snapshot};
use render::{Camera, Sign};
use world::island::Island;
use world::trunks::Trunks;

use crate::game::Throws;
use crate::hints::{AMBER, WHITE};
use crate::marks::spot;
use crate::symbols;

/// Metres of the longest way, and to where a ball goes if there is nothing. It flies in an arc, and comes back to the
/// middle of that there.
const FAR: f64 = 500.0; // fixed: farther than any ball flies
const SKY: f64 = 160.0; // fixed: a ball gets there before it bursts
/// The ball goes as far as somebody is who will be so close to that way, in radians beside their body.
const NEAR: [f32; 2] = [0.10, 0.05]; // fixed: about as wide as a dragon looks from where one throws
/// Radians beside that way in which it cares for somebody, and how much closer another one has to be to win.
const CARES: f32 = 0.45; // fixed: about what the player has in the middle of the picture
const STAYS: f32 = 0.05; // fixed: only so that it never goes to and fro between two
/// How wide a dragon is for that, in its sizes.
const WIDE: f32 = 1.5; // fixed: follows from the shape of the model
/// Metres per second that a ball gets closer, about, to find out who that is.
const FAST: f32 = 75.0; // fixed: only to choose whom it cares for, and the real way is worked out after that
/// How quickly it notices that somebody flies another way, for each second. Each wingbeat lifts a dragon, and that has to
/// even out, or the circle would go up and down with it.
const CALMS: Vec3 = Vec3::new(9.0, 1.2, 9.0); // fixed: longer than a wingbeat
/// The circle shows if it is so many radians away from the one it belongs to.
const LEADS: [f32; 2] = [0.015, 0.035]; // fixed: where the circle would touch the one it belongs to

/// Pixels on a screen that is 1080 high, and the fewest on a smaller one.
const RING: [f32; 2] = [42.0, 28.0]; // fixed: how large they look right
const CIRCLE: [f32; 2] = [18.0, 12.0]; // fixed: how large they look right
const GAP: [f32; 2] = [13.0, 9.0]; // fixed: how large they look right
/// Pixels of the dots at the jaws and at the ring.
const DOTS: [f32; 2] = [5.0, 3.0]; // fixed: how large they look right

/// Whether something solid or water is at a place, or leaves.
fn solid(island: &Island, trunks: &Trunks, at: DVec3) -> bool {
    if island.in_cave(at) {
        return false;
    }
    let (height, water) = island.height_and_water(at.x, at.z);
    let low = f64::from(water.unwrap_or(height).max(height));
    at.y < low || at.y < island.floor_above(at, height) || !trunks.over(at).is_empty()
}

/// Metres from the eye to the first thing on that way, not nearer than `begin`.
// fixed: how closely it looks for that
fn ahead(throws: Throws, eye: DVec3, way: DVec3, begin: f64) -> f64 {
    let solid = |at| solid(throws.island(), throws.trunks(), at);
    let mut free = begin;
    while free < FAR {
        let next = free + 1.0 + 0.02 * free;
        if solid(eye + way * next) {
            let (mut free, mut full) = (free, next);
            for _ in 0..7 {
                let middle = (free + full) / 2.0;
                if solid(eye + way * middle) { full = middle } else { free = middle }
            }
            return full;
        }
        free = next;
    }
    FAR
}

/// Somebody whom a ball could hit.
#[derive(Clone, Copy)]
enum Foe<'a> {
    Dragon(&'a Dragon),
    Animal(&'a Animal, &'a [Creature]),
}

impl Foe<'_> {
    fn id(&self) -> EntityId {
        match self {
            Self::Dragon(dragon) => dragon.id,
            Self::Animal(animal, _) => animal.id,
        }
    }

    /// The middle of its trunk.
    // fixed: follows from the shape of the model
    fn middle(&self) -> DVec3 {
        match self {
            Self::Dragon(dragon) => dragon.pose.position + (dragon.pose.ahead() * 1.3 * size_of(dragon.mass)).as_dvec3(),
            Self::Animal(animal, creatures) => animal.middle(creatures),
        }
    }

    fn velocity(&self) -> Vec3 {
        match self {
            Self::Dragon(dragon) => dragon.velocity,
            Self::Animal(animal, _) => {
                animal.loose.map_or_else(|| Quat::from_rotation_y(-animal.yaw) * Vec3::NEG_Z * animal.pace, |loose| loose.velocity)
            }
        }
    }

    fn wide(&self) -> f32 {
        match self {
            Self::Dragon(dragon) => WIDE * size_of(dragon.mass),
            Self::Animal(animal, creatures) => animal.body(creatures).to_skin,
        }
    }

    /// What a ball will touch of it, from the middle of its trunk, and how far that reaches. Nobody knows where its wings,
    /// its tail and its head are by then.
    // fixed: follows from the shape of the model
    fn pieces(&self) -> (Vec<Piece>, f32) {
        match self {
            Self::Dragon(dragon) => {
                let anatomy = Anatomy::new(dragon.mass);
                let off = (dragon.pose.position - self.middle()).as_vec3a();
                let moved = |piece: Piece| Piece { ends: piece.ends.map(|end| end + off), ..piece };
                let trunk = dragon.pose.pieces(&anatomy).into_iter().filter(|piece| piece.part == Part::Body);
                (trunk.map(moved).collect(), 5.0 * anatomy.size)
            }
            Self::Animal(animal, creatures) => {
                let radius = 0.5 * animal.body(creatures).size;
                (vec![Piece { part: Part::Body, body: 0, ends: [Vec3A::ZERO; 2], radius }], 2.0)
            }
        }
    }
}

/// How the player sees the world.
#[derive(Clone, Copy)]
pub struct Sees<'a> {
    pub camera: &'a Camera,
    /// How many radians above the middle of the picture a ball goes.
    pub over: f32,
    pub me: &'a Dragon,
    pub shown: &'a Snapshot,
    pub throws: Throws<'a>,
}

/// Where the next ball goes, and what shows that.
#[derive(Debug, Default)]
pub struct Aim {
    place: Option<DVec3>,
    /// Whom the player seems to mean, and how fast that one is. Beats of its wings don't count.
    whom: Option<(EntityId, Vec3)>,
    /// Seconds since it has seen that.
    known: f32,
    /// The way of the ball. The ring is at its end.
    way: Vec<DVec3>,
    /// The trunk of the own dragon, which hides what is behind it: where each piece begins and ends, and how thick it is.
    trunk: Vec<([DVec3; 2], f32)>,
    circle: Option<DVec3>,
    /// How much of all that is there, how much of the circle, how full the ball is, and whether it will hit. All of them
    /// go from 0 to 1.
    share: f32,
    leads: f32,
    charge: f32,
    hits: f32,
}

impl Aim {
    /// Where a ball goes that is thrown now, if the player wants to throw one.
    pub fn place(&self) -> Option<DVec3> {
        self.place
    }

    /// Whether the ball hits somebody if they fly on as they do now.
    #[cfg(test)]
    fn hits(&self) -> bool {
        self.hits > 0.5
    }

    /// With the free camera a ball goes straight ahead of the dragon, and nothing shows that.
    pub fn free(&mut self, me: Option<&Dragon>) {
        *self = Self { place: me.map(|me| me.pose.position + me.pose.ahead().as_dvec3() * SKY), ..Self::default() };
    }

    /// Lets time pass. `sees` is there while the player holds the key for a ball.
    // fixed: how softly all of that comes and goes, and that the own dragon is never in the way
    pub fn follow(&mut self, sees: Option<Sees>, seconds: f32) {
        let near = |now: f32, on: bool, time: f32| (now + if on { seconds } else { -seconds } / time).clamp(0.0, 1.0);
        let grown = sees.map_or(0.0, |sees| sees.me.fight.hurls.length());
        self.share = near(self.share, grown > 0.0, 0.15);
        let Some(sees) = sees else {
            // What is left of it only fades.
            (self.place, self.whom) = (None, None);
            return;
        };
        let Sees { camera, over, me, throws, .. } = sees;
        let anatomy = Anatomy::new(me.mass);
        let from = throws.from(me, &anatomy, grown);
        let (eye, way) = (camera.eye, camera.turn() * Quat::from_rotation_x(over) * Vec3::NEG_Z);
        // The own dragon and what is beside it are in the way of the eye, but not of the ball.
        let begin = (me.pose.position - eye).as_vec3().dot(way).max(0.0) + 5.0 * anatomy.size;
        let far = ahead(throws, eye, way.as_dvec3(), f64::from(begin));

        let foe = self.choose(sees, way, begin);
        if foe.map(|foe| foe.id()) != self.whom.map(|whom| whom.0) {
            (self.whom, self.known, self.leads) = (foe.map(|foe| (foe.id(), foe.velocity())), 0.0, 0.0);
        }
        self.known += seconds;
        let moves = foe.zip(self.whom).map_or(Vec3::ZERO, |(foe, (_, before))| {
            // The mean of all it has seen, until that is enough.
            let share = CALMS.map(|calm| (1.0 - (-calm * seconds).exp()).max(seconds / self.known.max(1e-3)).min(1.0));
            before + (foe.velocity() - before) * share
        });
        self.whom = foe.map(|foe| (foe.id(), moves));
        let meets = foe.and_then(|foe| {
            let at = foe.middle();
            let to = throws.meets(&from, at, moves)?;
            // Whoever comes down lands, and doesn't fly into the ground.
            let island = throws.island();
            let high = (at.y - island.floor(at)).clamp(0.0, foe.wide().into());
            Some((foe, to.with_y(to.y.max(island.floor(to.with_y(to.y.max(at.y))) + high))))
        });

        let nothing = if far < FAR { far } else { SKY };
        let deep = meets.map_or(nothing, |(foe, to)| {
            let to = (to - eye).as_vec3();
            let deep = to.dot(way);
            let beside = to.normalize_or(way).angle_between(way) - foe.wide() / to.length().max(1.0);
            let much = if (begin..far as f32 + foe.wide()).contains(&deep) { smoothstep(NEAR[0], NEAR[1], beside) } else { 0.0 };
            nothing + (f64::from(deep) - nothing) * f64::from(much)
        });
        let place = eye + way.as_dvec3() * deep;
        let course = throws.course(&from, place);
        let hits = foe.is_some_and(|foe| {
            let (pieces, wide) = foe.pieces();
            throws.catches(&from, &course, foe.middle(), moves, (&pieces, wide))
        });
        self.circle = meets.map(|(_, to)| to).or(self.circle);
        let off = meets.map_or(0.0, |(foe, to)| (to - eye).as_vec3().angle_between((foe.middle() - eye).as_vec3()));
        self.leads = near(self.leads, off > LEADS[usize::from(self.leads == 0.0)], 0.15);
        self.hits = near(self.hits, hits, 0.10);
        if grown > 0.0 {
            self.charge = grown;
        }
        let there = |end: Vec3A| me.pose.position + end.as_dvec3();
        let trunk = me.pose.pieces(&anatomy).into_iter().filter(|piece| piece.part != Part::Wing);
        self.trunk = trunk.map(|piece| (piece.ends.map(there), piece.radius)).collect();
        (self.place, self.way) = (Some(place), course.way);
    }

    /// Whoever is closest to where the player looks, or will be.
    // fixed: how closely it looks at the way of the others
    fn choose<'a>(&self, sees: Sees<'a>, way: Vec3, begin: f32) -> Option<Foe<'a>> {
        let Sees { camera, me, shown, throws, .. } = sees;
        let free = |dragon: &&Dragon| dragon.id != me.id && !dragon.fight.beaten;
        let dragons = shown.dragons.iter().filter(free).map(Foe::Dragon);
        let animal = shown
            .animals
            .iter()
            .filter(|animal| animal.loose.is_none_or(|loose| loose.held.is_none()))
            .map(|animal| Foe::Animal(animal, throws.creatures));
        let mut all: Vec<_> = dragons
            .chain(animal)
            .filter_map(|foe| {
                let to = (foe.middle() - camera.eye).as_vec3();
                let far = to.length();
                let goes = foe.velocity() * (far / FAST);
                let beside = |share: f32| (to + goes * share).normalize_or(-way).angle_between(way);
                let beside = [0.0, 0.25, 0.5, 0.75, 1.0].map(beside).into_iter().fold(f32::MAX, f32::min) - foe.wide() / far.max(1.0);
                let known = self.whom.is_some_and(|whom| whom.0 == foe.id());
                (f64::from(far) < FAR && to.dot(way) > begin && beside < CARES).then_some((beside - if known { STAYS } else { 0.0 }, foe))
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Nobody finds out who is behind a hill.
        all.into_iter().take(8).map(|(_, foe)| foe).find(|foe| !throws.island().hides(camera.eye, foe.middle()))
    }

    /// How much of something behind or beside the own dragon the camera sees, from 0 to 1.
    // fixed: a little beside its trunk, where its neck and its legs are
    fn clear(&self, eye: DVec3, at: DVec3) -> f32 {
        let line = [Vec3A::ZERO, (at - eye).as_vec3a()];
        let beside = self.trunk.iter().map(|(ends, radius)| {
            let (a, b) = closest(line, ends.map(|end| (end - eye).as_vec3a()));
            a.distance(b) / radius
        });
        smoothstep(1.6, 2.2, beside.fold(f32::MAX, f32::min))
    }

    /// For a picture of so many pixels.
    // fixed: all sizes are for a screen that is 1080 high, and how clear the signs look right
    pub fn draw(&self, camera: &Camera, [width, height]: [f32; 2]) -> Vec<Sign> {
        let mut signs = Vec::new();
        let share = smoothstep(0.0, 1.0, self.share);
        let screen = |at: &DVec3| Some((spot(camera, width / height, *at)? + 1.0) * 0.5 * Vec2::new(width, height));
        let Some(ring) = self.way.last().and_then(screen).filter(|_| share > 0.0) else { return signs };
        let pixels = |[wish, least]: [f32; 2]| (wish * height / 1080.0).max(least).round();
        let color: [f32; 3] = std::array::from_fn(|i| WHITE[i] + (AMBER[i] - WHITE[i]) * self.hits);
        let mut sign = |at: Vec2, size: f32, [r, g, b]: [f32; 3], clear: f32, full: f32, path: &'static str| {
            let at = (at - 0.5 * size).into();
            signs.push(Sign { at, size, color: [r, g, b, clear * share], share: full, shadow: true, moves: true, turn: 0.0, path });
        };
        let (wide, gap, scale) = (pixels(RING), pixels(GAP), (height / 1080.0).max(0.7));
        let points: Vec<_> = self.way.iter().filter_map(|at| Some((screen(at)?, *at))).collect();
        let long: f32 = points.windows(2).map(|two| two[0].0.distance(two[1].0)).sum();
        // The same gap between all of them on the screen, and the ring keeps them in their places.
        let (mut gone, mut next) = (0.0, 0.5 * wide + 0.5 * gap);
        for two in points.windows(2).rev() {
            let step = two[0].0.distance(two[1].0);
            while next <= gone + step && step > 0.0 {
                let (along, back) = (1.0 - next / long, (next - gone) / step);
                let size = ((DOTS[0] + (DOTS[1] - DOTS[0]) * along) * scale).round();
                let clear = self.clear(camera.eye, two[1].1.lerp(two[0].1, back.into()));
                if clear > 0.0 {
                    sign(two[1].0.lerp(two[0].0, back), size, WHITE, (0.55 + 0.30 * along) * clear, 1.0, symbols::DOT);
                }
                next += gap;
            }
            gone += step;
        }
        if let Some(circle) = self.circle.as_ref().and_then(screen).filter(|_| self.leads > 0.0) {
            sign(circle, pixels(CIRCLE), color, 0.95 * smoothstep(0.0, 1.0, self.leads), 1.0, symbols::LEAD);
        }
        sign(ring, wide, WHITE, 0.35, 1.0, symbols::AIM);
        sign(ring, wide, color, 0.95, self.charge, symbols::AIM);
        signs
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{PI, TAU};
    use std::path::Path;

    use dragon_core::{PlayerId, TICK};
    use protocol::fireball::Struck;
    use protocol::{Blast, Command, Order, Steer};

    use super::*;
    use crate::eye::{Eye, Followed};
    use crate::game::Game;

    const OTHER: PlayerId = PlayerId(2);
    const SIZE: [f32; 2] = [1920.0, 1080.0];

    /// A player in the air above the meadow, who sees what the game shows.
    struct Player {
        game: Game,
        eye: Eye,
        aim: Aim,
        camera: Camera,
        shown: Snapshot,
    }

    impl Player {
        fn new(high: f64) -> Self {
            let mut game = Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
            let place = game.scene.island.place("meadow").unwrap();
            game.send(Command::Move(place + DVec3::Y * high));
            let shown = game.pass(TICK);
            let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
            let camera = eye.look(&Followed::new(game.me(&shown)), &game.scene.island, 1.0);
            Self { game, eye, aim: Aim::default(), camera, shown }
        }

        fn me(&self) -> &Dragon {
            self.game.me(&self.shown).unwrap()
        }

        /// One picture, in the order of the game.
        fn step(&mut self, charges: bool, ahead: f32) {
            self.game.steer(Steer { aim: self.eye.aim(0.0), ahead, ..Default::default() });
            self.game.hurl(self.aim.place().filter(|_| charges));
            self.shown = self.game.pass(TICK);
            let Self { game, eye, aim, camera, shown } = self;
            let me = game.me(shown).unwrap();
            *camera = eye.look(&Followed::new(Some(me)), &game.scene.island, TICK);
            let sees = Sees { camera, over: eye.over(), me, shown, throws: game.throwing() };
            aim.follow(charges.then_some(sees), TICK as f32);
        }

        /// Turns so that the ring gets closer to a place, as a hand with a mouse does.
        fn looks(&mut self, at: DVec3) {
            let to = (at - self.camera.eye).as_vec3();
            let turn = (to.x.atan2(-to.z) - self.camera.yaw + PI).rem_euclid(TAU) - PI;
            self.eye.yaw += 0.5 * turn;
            self.eye.pitch += 0.5 * (to.y.atan2(to.with_y(0.0).length()) - self.eye.over() - self.camera.pitch);
        }

        fn full(&self) -> bool {
            self.me().fight.hurls.length() > 0.999
        }

        /// Lets go, and waits until the ball bursts.
        fn throws(&mut self, ahead: f32) -> Blast {
            for _ in 0..60 * 6 {
                self.step(false, ahead);
                if let Some(blast) = self.game.blasts().first() {
                    return blast.clone();
                }
            }
            panic!("no ball bursts");
        }
    }

    /// The ring is where the player looks, and the ball bursts there. The last one goes so far that it burns out in the air.
    #[test]
    fn the_ring_shows_where_it_bursts() {
        let all = [-0.77, -0.52, -0.37, -0.35].map(|pitch| {
            std::thread::spawn(move || {
                let mut player = Player::new(60.0);
                player.eye.pitch = pitch;
                (0..60).for_each(|_| player.step(false, 0.0));
                while !player.full() {
                    player.step(true, 0.0);
                }
                let ring = *player.aim.way.last().unwrap();
                let above = Quat::from_rotation_x(player.eye.over()) * Vec3::NEG_Z;
                let off = (ring - player.camera.eye).as_vec3().angle_between(player.camera.turn() * above);
                let (eye, far) = (player.camera.eye, ring.distance(player.me().pose.position));
                let blast = player.throws(0.0);
                let beside = (blast.at - eye).as_vec3().angle_between((ring - eye).as_vec3());
                println!("{far:.0} m away: {:?}, {:.2} m and {beside:.4} radians beside the ring", blast.on, blast.at.distance(ring));
                assert!(off < 0.02, "the ring is {off} radians beside where the player looks");
                (blast.on, blast.at.distance(ring), beside)
            })
        });
        let wide = Camera::VIEW * RING[0] / 1080.0;
        for (on, off, beside) in all.map(|one| one.join().unwrap()) {
            assert!(beside < 0.25 * wide, "{beside} radians beside the middle of a ring that is {wide} wide");
            assert!(off < 3.0 || on == Struck::Air, "{off:.1} m beside it");
        }
    }

    #[test]
    fn it_only_shows_while_the_ball_grows() {
        let mut player = Player::new(60.0);
        player.eye.pitch = 0.4;
        player.step(false, 0.0);
        assert!(player.aim.draw(&player.camera, SIZE).is_empty() && player.aim.place().is_none());
        while !player.full() {
            player.step(true, 0.0);
        }
        // Nothing is there, so it goes far into the sky, and hits nobody.
        let far = player.aim.place().unwrap().distance(player.camera.eye);
        assert!((far - SKY).abs() < 1.0 && !player.aim.hits(), "{far}");
        let signs = player.aim.draw(&player.camera, SIZE);
        let count = |path: &str| signs.iter().filter(|sign| sign.path == path).count();
        assert!(count(symbols::AIM) == 2 && count(symbols::LEAD) == 0 && (3..60).contains(&count(symbols::DOT)), "{signs:?}");
        (0..15).for_each(|_| player.step(false, 0.0));
        assert!(player.aim.draw(&player.camera, SIZE).is_empty());
    }

    /// Another dragon that flies straight on: where it is seen from the player, and where it flies.
    const PATHS: [([f64; 3], [f32; 3]); 8] = [
        ([-60.0, 4.0, -40.0], [0.85, 0.0, -0.5]),
        ([40.0, 0.0, -70.0], [-0.9, 0.0, -0.4]),
        ([-60.0, 10.0, -60.0], [1.0, 0.0, 0.0]),
        ([50.0, 20.0, -90.0], [-0.7, -0.1, -0.7]),
        ([0.0, 5.0, -60.0], [0.0, 0.0, -1.0]),
        ([10.0, 0.0, -60.0], [0.1, 0.0, 1.0]),
        ([-30.0, 25.0, -50.0], [0.6, 0.15, -0.8]),
        ([70.0, -10.0, -100.0], [-1.0, 0.05, -0.2]),
    ];

    /// Charges a full ball with the ring so many metres to the right of and above where it belongs, and throws it. Says
    /// whether the ring was amber, and whether that hit.
    fn duel([at, goes]: [Vec3; 2], leads: bool, beside: [f32; 2]) -> Option<(bool, bool)> {
        let mut player = Player::new(150.0);
        for command in [Command::Join, Command::SetMass(flight::anatomy::ADULT)] {
            player.game.link.send(Order { player: OTHER, command });
        }
        (0..90).for_each(|_| player.step(false, 1.0));
        // It takes a while until it flies straight, and so it begins farther back.
        let back = (player.me().velocity - goes.normalize() * 34.0) * 5.0;
        let place = player.me().pose.position + (at + back).as_dvec3();
        player.game.link.send(Order { player: OTHER, command: Command::Move(place) });
        player.game.link.send(Order { player: OTHER, command: Command::Steer(Steer { aim: goes, ahead: 1.0, ..Default::default() }) });
        (0..60 * 3).for_each(|_| player.step(false, 1.0));
        for tick in 0..60 * 5 {
            player.step(true, 1.0);
            let other = player.shown.of(OTHER)?;
            let (middle, id) = (Foe::Dragon(other).middle(), other.id);
            let goal = if leads { player.aim.circle.unwrap_or(middle) } else { middle };
            let right = player.camera.turn() * Vec3::new(beside[0], beside[1], 0.0);
            let goal = goal + right.as_dvec3();
            player.looks(goal);
            let way = player.aim.way.last().map_or(Vec3::ZERO, |ring| (*ring - player.camera.eye).as_vec3());
            if player.full() && way.angle_between((goal - player.camera.eye).as_vec3()) < 0.01 {
                let amber = player.aim.hits();
                let other = player.shown.of(OTHER)?.clone();
                let far = other.pose.position.distance(player.me().pose.position);
                let blast = player.throws(1.0);
                println!("at {at} {beside:?} tick {tick}: speed {:.1}, {far:.0} m away, amber {amber}, {:?}", other.velocity, blast.on);
                return Some((amber, blast.on == Struck::Dragon(id)));
            }
        }
        None
    }

    fn duels(leads: bool, beside: &[[f32; 2]]) -> Vec<Option<(bool, bool)>> {
        let all = beside.iter().flat_map(|beside| PATHS.map(|(at, goes)| ([at.map(|x| x as f32), goes].map(Vec3::from), *beside)));
        let all: Vec<_> = all.collect();
        let some = all.chunks(8).flat_map(|some| {
            let threads: Vec<_> = some.iter().map(|&(path, beside)| std::thread::spawn(move || duel(path, leads, beside))).collect();
            threads.into_iter().map(|one| one.join().unwrap()).collect::<Vec<_>>()
        });
        some.collect()
    }

    /// With the ring on the circle, the ball hits somebody who flies on. With the ring on that dragon it flies past.
    #[test]
    fn the_circle_is_where_to_aim() {
        let count = |all: &[Option<(bool, bool)>]| all.iter().flatten().filter(|(_, hit)| *hit).count();
        let (circle, body) = (duels(true, &[[0.0; 2]]), duels(false, &[[0.0; 2]]));
        println!("on the circle: {circle:?}\non the dragon: {body:?}");
        assert!(count(&circle) >= 7, "{circle:?}");
        assert!(count(&body) <= 4, "{body:?}");
    }

    /// At the edge of a body, amber is right at least four times out of five. White can still touch a wing or the tail.
    #[test]
    fn amber_tells_the_truth() {
        let all = duels(true, &[[0.0, 1.0], [1.5, 0.0], [3.0, 0.0], [-1.5, -1.0], [-6.0, 2.0], [0.0, -5.0], [12.0, 6.0]]);
        let count = |amber: bool, hit: bool| all.iter().flatten().filter(|one| **one == (amber, hit)).count();
        println!(
            "amber: {} hit, {} don't. White: {} hit, {} don't",
            count(true, true),
            count(true, false),
            count(false, true),
            count(false, false)
        );
        assert!(count(true, true) >= 5 && count(false, false) >= 5);
        assert!(count(true, true) >= 4 * count(true, false) && count(false, false) >= 2 * count(false, true));
    }
}
