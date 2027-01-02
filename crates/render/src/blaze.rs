//! Dragons that burn, and the breath of others where it lands on them.
//!
//! Flames cling to each hot piece of a body and stream away with the air. Where a jet lands, it spreads into a sheet that
//! bends around the body, and throws sparks and burning clods. All of it are boxes that the card looks through, see
//! `on_body` and `in_splash` in `blazes.wgsl`.

use std::collections::HashMap;

use defs::FireBreath;
use glam::{DVec3, Vec2, Vec3, Vec4};

use crate::burn::{BODY, Flames, SPLASH};
use crate::jets::{smoothstep, width};

/// Metres after which the noise of flames on an adult repeats. The same number is in the shader.
const REPEATS: f32 = 3.6;
/// Metres per second that flames on an adult rise in calm air.
const RISES: f32 = 4.0;
/// How long flames of an adult get, in metres: in calm air, for each metre per second of wind, and at most.
const LONG: [f32; 3] = [0.9, 0.032, 2.3];
/// How fast they move along, next to the air, and the least and the most of that.
const STREAMS: (f32, f32, f32) = (0.35, 4.0, 13.0);
/// Seconds until flames have turned with the wind.
const TURNS: f32 = 0.16;
/// How far flames reach out of a body, and a splash out of its middle. The same numbers are in the shader.
const LICKS: f32 = 0.85;
const SPREADS: f32 = 1.75;
/// How wide a splash is next to the jet that makes it, and at least, in metres of an adult.
const SPLASHES: f32 = 1.15;
const LEAST: f32 = 1.5;
/// Pieces that are colder than this have no flames.
const COLD: f32 = 0.06;
/// The most boxes with flames on bodies. The nearest dragons come first.
const MOST: usize = 480;
/// Metres from which on only the hottest pieces have flames, for an adult, and how many that are then.
const FAR: f32 = 140.0;
const FEW: usize = 4;
/// Light of a square metre of such flames.
const BRIGHT: f32 = 2.4;

/// A piece of a body that may burn.
#[derive(Clone, Copy, Debug)]
pub struct Hot {
    /// Metres from the dragon.
    pub ends: [Vec3; 2],
    pub radius: f32,
    /// From 0 to 1.
    pub heat: f32,
}

/// A dragon that burns, or that has burned.
#[derive(Clone, Debug)]
pub struct Blaze {
    /// That of the dragon that is drawn.
    pub id: u64,
    pub at: DVec3,
    pub velocity: Vec3,
    /// How large the dragon is next to an adult.
    pub size: f32,
    pub pieces: Vec<Hot>,
    /// How black its skin is, from 0 to 1, for each bone of the model.
    pub soot: Vec<f32>,
}

/// Where the breath of one dragon lands on another one.
#[derive(Clone, Copy, Debug)]
pub struct Splash {
    /// Stays the same from picture to picture.
    pub id: u64,
    pub at: DVec3,
    /// The way in which the jet comes.
    pub way: Vec3,
    /// Metres per second of the dragon that it hits.
    pub velocity: Vec3,
    /// How large the dragon is that breathes, and how old its fire is here, from 0 to 1.
    pub size: f32,
    pub age: f32,
    /// How much of the jet lands here, from 0 to 1.
    pub strong: f32,
    /// The numbers that its drops fly and burn by.
    pub spray: FireBreath,
}

#[derive(Clone, Copy, Debug)]
struct Stream {
    /// Metres that the flames have moved, and where they go.
    moved: Vec3,
    way: Vec3,
}

/// All of that in one picture. See [`crate::Renderer::blazes`].
#[derive(Clone, Debug, Default)]
pub struct Blazes {
    bodies: Vec<Blaze>,
    splashes: Vec<Splash>,
    streams: HashMap<u64, Stream>,
    time: f64,
}

/// Where a body leaves smoke behind.
pub(crate) struct Smokes {
    pub id: u64,
    pub at: Vec3,
    pub velocity: Vec3,
    pub wide: f32,
    pub size: f32,
    pub much: f32,
}

/// What the card gets of it.
#[derive(Default)]
pub(crate) struct Shown {
    pub boxes: Vec<(f32, Flames)>,
    /// See [`crate::balls::Shown::lamps`].
    pub lamps: Vec<(Vec3, f32, f32)>,
    pub smokes: Vec<Smokes>,
}

/// A number from 0 to 1 that belongs to an id for good.
fn own(id: u64) -> f32 {
    ((id as f64 + 1.0) * 0.618_033_988_75).fract() as f32
}

impl Blazes {
    /// All that burns in this moment. `wind` is that of [`world::wind::Weather::blowing`].
    pub fn follow(&mut self, bodies: Vec<Blaze>, splashes: Vec<Splash>, wind: Vec2, time: f64) {
        let seconds = (time - self.time) as f32;
        // Someone loaded a save, if this is a leap.
        let seconds = if (0.0..3.0).contains(&seconds) { seconds } else { 0.0 };
        self.time = time;
        self.streams.retain(|id, _| bodies.iter().any(|body| body.id == *id));
        for body in &bodies {
            let slow = body.size.sqrt();
            let air = Vec3::new(wind.x, 0.0, wind.y) - body.velocity;
            let aim = air + Vec3::Y * RISES * slow;
            let fast = aim.length();
            let long = (LONG[0] + LONG[1] * fast / slow).min(LONG[2]) * body.size;
            let aim = aim.normalize_or(Vec3::Y) * long;
            let stream = self.streams.entry(body.id).or_insert(Stream { moved: Vec3::ZERO, way: aim });
            stream.way += (aim - stream.way) * (1.0 - (-seconds / (TURNS * slow)).exp());
            let (part, least, most) = STREAMS;
            let speed = (fast * part).clamp(least * slow, most * slow);
            stream.moved += stream.way.normalize_or(Vec3::Y) * speed * seconds;
            stream.moved = stream.moved.map(|x| x.rem_euclid(REPEATS * body.size));
        }
        (self.bodies, self.splashes) = (bodies, splashes);
    }

    /// The soot on the bones of a dragon.
    pub(crate) fn soot(&self) -> HashMap<u64, &[f32]> {
        self.bodies.iter().map(|body| (body.id, &body.soot[..])).collect()
    }

    pub(crate) fn show(&self, eye: Vec3) -> Shown {
        let mut shown = Shown::default();
        let burns = |body: &&Blaze| body.pieces.iter().any(|piece| piece.heat > COLD);
        let mut near: Vec<_> = self.bodies.iter().filter(burns).map(|body| (body.at.as_vec3().distance(eye), body)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (far, body) in near {
            if let Some(stream) = self.streams.get(&body.id) {
                shown.body(body, stream, far, eye);
            }
        }
        self.splashes.iter().for_each(|splash| shown.splash(splash, eye));
        shown
    }
}

impl Shown {
    fn body(&mut self, body: &Blaze, stream: &Stream, far: f32, eye: Vec3) {
        let (at, size) = (body.at.as_vec3(), body.size);
        let mut hot: Vec<&Hot> = body.pieces.iter().filter(|piece| piece.heat > COLD).collect();
        hot.sort_by(|a, b| b.heat.total_cmp(&a.heat));
        if far > FAR * size {
            hot.truncate(FEW);
        }
        let (mut sum, mut area) = (Vec3::ZERO, 0.0);
        for (i, piece) in hot.iter().enumerate() {
            let [a, b] = piece.ends.map(|end| at + end);
            let radius = piece.radius.max(0.10 * size);
            let long = a.distance(b) + 2.0 * radius;
            let middle = (a + b) / 2.0;
            sum += middle * (long * radius * piece.heat);
            area += long * radius * piece.heat;
            if self.boxes.len() >= MOST {
                continue;
            }
            let heat = piece.heat * smoothstep(0.15, 0.9, middle.distance(eye) / size);
            let way = stream.way * (0.55 + 0.45 * piece.heat);
            let out = Vec3::splat(radius + LICKS * size);
            let (low, high) = (a.min(b), a.max(b));
            let flames = Flames {
                low: low.min(low + way) - out,
                page: BODY,
                high: high.max(high + way) + out,
                grows: 0.0,
                a: a.extend(radius),
                b: b.extend(heat),
                c: way.extend(size),
                // Each piece has its own part of the noise, which moves with it.
                d: stream.moved.extend((own(body.id) + 0.17 * i as f32).fract()),
                // Only one of them sheds embers.
                e: body.velocity.extend(if i == 0 { piece.heat } else { 0.0 }),
            };
            self.boxes.push((middle.distance(eye), flames));
        }
        if area > 0.0 {
            let middle = sum / area + stream.way * 0.4;
            self.lamps.push((middle, area * BRIGHT * 2.0, 0.6 * size));
            let much = (area / (3.0 * size * size)).min(1.0);
            // Where it stands, all its smoke is in one place.
            let clear = 0.3 + 0.7 * (body.velocity.length() / (15.0 * size.sqrt())).min(1.0);
            let (velocity, wide) = (body.velocity * 0.5, (0.45 + 0.75 * much) * size);
            self.smokes.push(Smokes { id: body.id, at: middle + stream.way * 0.8, velocity, wide, size, much: 0.45 * much * clear });
        }
    }

    fn splash(&mut self, splash: &Splash, eye: Vec3) {
        let at = splash.at.as_vec3();
        let far = at.distance(eye);
        let wide = (width(&splash.spray, splash.age) * splash.size * SPLASHES).max(LEAST * splash.size) * (0.62 + 0.38 * splash.strong);
        // Nobody should fly blind in it.
        let strong = splash.strong * smoothstep(0.7, 2.2, far / wide);
        if strong < 0.02 {
            return;
        }
        let out = Vec3::splat(wide * SPREADS);
        let flames = Flames {
            low: at - out,
            page: SPLASH,
            high: at + out,
            grows: 0.0,
            a: at.extend(wide),
            b: splash.way.normalize_or(Vec3::NEG_Y).extend(strong),
            c: splash.velocity.extend(splash.age),
            d: Vec4::new(own(splash.id), 1.0 - 0.10 * splash.age, splash.size, 0.0),
            e: Vec4::ZERO,
        };
        self.boxes.push((far, flames));
        self.lamps.push((at - splash.way * 0.3 * wide, 4.0 * wide * wide * splash.strong, 0.5 * wide));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blaze(heat: f32, velocity: Vec3) -> Blaze {
        let piece = Hot { ends: [Vec3::ZERO, Vec3::NEG_Z * 2.0], radius: 0.5, heat };
        let cold = Hot { heat: 0.0, ..piece };
        Blaze { id: 5, at: DVec3::new(500.0, 80.0, 0.0), velocity, size: 1.0, pieces: vec![piece, cold], soot: Vec::new() }
    }

    fn after(ticks: u32, heat: f32, velocity: Vec3) -> Blazes {
        let mut blazes = Blazes::default();
        for tick in 0..ticks {
            blazes.follow(vec![blaze(heat, velocity)], Vec::new(), Vec2::ZERO, 100.0 + f64::from(tick) / 60.0);
        }
        blazes
    }

    #[test]
    fn flames_stream_back_from_whoever_flies_and_rise_from_whoever_stands() {
        let eye = Vec3::new(500.0, 80.0, 30.0);
        let way = |velocity: Vec3| after(60, 1.0, velocity).show(eye).boxes[0].1.c.truncate();
        let (stands, flies) = (way(Vec3::ZERO), way(Vec3::NEG_Z * 30.0));
        assert!(stands.normalize().y > 0.99 && flies.normalize().z > 0.95, "{stands} {flies}");
        assert!(flies.length() > 1.5 * stands.length());
    }

    #[test]
    fn only_hot_pieces_burn() {
        let eye = Vec3::new(500.0, 80.0, 30.0);
        let shown = after(3, 1.0, Vec3::ZERO).show(eye);
        assert_eq!((shown.boxes.len(), shown.lamps.len(), shown.smokes.len()), (1, 1, 1));
        let shown = after(3, 0.01, Vec3::ZERO).show(eye);
        assert!(shown.boxes.is_empty() && shown.lamps.is_empty() && shown.smokes.is_empty());
    }

    #[test]
    fn noise_never_jumps() {
        let mut last: Option<Vec3> = None;
        let mut blazes = Blazes::default();
        for tick in 0..240 {
            let time = f64::from(tick) / 60.0;
            let turn = (time * 2.0).sin() as f32;
            let body = Blaze { at: DVec3::new(500.0 + 30.0 * time, 80.0, 0.0), ..blaze(1.0, Vec3::new(30.0, 0.0, 9.0 * turn)) };
            blazes.follow(vec![body.clone()], Vec::new(), Vec2::ZERO, 100.0 + time);
            let one = blazes.show(Vec3::ZERO).boxes[0].1;
            let now = one.d.truncate();
            if let Some(last) = last {
                let moved = (now - last).map(|x| (x + REPEATS / 2.0).rem_euclid(REPEATS) - REPEATS / 2.0).length();
                assert!(moved < 14.0 / 60.0, "{moved} m in a tick");
            }
            last = Some(now);
        }
    }
}
