//! Continuous sounds follow the listener. The shoreline is heard from either side of the waterline.

use defs::Weather;
use dragon_core::{lerp, smoothstep};
use flight::anatomy::{GRAVITY, size_of};
use glam::{DVec2, DVec3, Vec2, Vec3};
use protocol::{Dragon, Mode, Snapshot};
use render::Camera;
use world::island::Island;
use world::wind::{blowing, sun};

use super::{Bed, Cue, Layer, Listener, Mix, Sounds, Source};

#[derive(Default)]
struct Nearby {
    loudest: f32,
    weight: f32,
    side: f32,
}

impl Nearby {
    fn add(&mut self, gain: f32, pan: f32) {
        self.loudest = self.loudest.max(gain);
        self.weight += gain * gain;
        self.side += gain * gain * pan;
    }

    fn pan(&self) -> f32 {
        self.side / self.weight.max(0.01) * 0.63
    }
}

#[derive(Default)]
struct Water {
    sea: Nearby,
    shore: Nearby,
    lake: Nearby,
    stream: Nearby,
    walls: f32,
}

impl Water {
    fn around(island: &Island, point: DVec3, right: Vec3) -> Self {
        let mut water = Self::default();
        let lake = &island.info.lake;
        // A handful of rings from the water at the feet out to the far side of a cove.
        for i in 0..12 {
            let direction = Vec2::from_angle(std::f32::consts::TAU * i as f32 / 12.0);
            let pan = direction.dot(Vec2::new(right.x, right.z));
            for radius in [0.0f32, 3.0, 7.0, 13.0, 22.0, 34.0, 55.0, 90.0, 145.0] {
                if radius == 0.0 && i > 0 {
                    continue;
                }
                let offset = direction * radius;
                let x = point.x + f64::from(offset.x);
                let z = point.z + f64::from(offset.y);
                let side = if radius > 0.0 { pan } else { 0.0 };
                if let Some(level) = island.water(x, z) {
                    let distance = radius.hypot(level - point.y as f32);
                    if level == 0.0 {
                        water.sea.add(smoothstep(174.0, 4.0, distance), side);
                    } else if (level - lake.level).abs() < 0.02
                        && ((Vec2::new(x as f32, z as f32) - Vec2::from(lake.middle)) / Vec2::from(lake.size)).length_squared() < 1.25
                    {
                        water.lake.add(smoothstep(69.0, 2.0, distance), side);
                    } else {
                        water.stream.add(smoothstep(38.0, 1.0, distance), side);
                    }
                } else {
                    water.shore.add(smoothstep(164.0, 5.0, radius), side);
                    if radius == 34.0 || radius == 90.0 {
                        let high = island.height(x, z) - point.y as f32;
                        water.walls += smoothstep(0.0, radius * 0.55, high) / 24.0;
                    }
                }
            }
        }
        water
    }
}

/// Free camera can leave the dragon on the far side of a ridge, or outside the nest.
/// Use the deepest point along the line of sight. The cave is a hole in the height map.
pub(super) fn obstruction(island: &Island, eye: DVec3, body: DVec3) -> f32 {
    let distance = eye.distance(body);
    if !(2.0..320.0).contains(&distance) {
        return 0.0;
    }
    let count = (distance * 0.5).ceil().min(32.0) as u32;
    let mut depth = 0.0f32;
    for i in 1..count {
        let p = eye.lerp(body, f64::from(i) / f64::from(count));
        let rock = island.height(p.x, p.z) - p.y as f32;
        if rock > depth && !island.in_cave(p) {
            depth = rock;
        }
    }
    smoothstep(0.12, 2.4, depth)
}

impl Sounds {
    pub(super) fn mix(
        &mut self,
        island: &Island,
        weather: &Weather,
        shown: &Snapshot,
        me: Option<&Dragon>,
        camera: Camera,
        free: bool,
    ) -> Mix {
        let right = camera.turn() * Vec3::X;
        self.ear = Some(camera.eye);
        let listener = Listener { eye: camera.eye, right, player: me.map(|d| (d.id, d.pose.position)) };
        let mut mix = Mix { listener, cut: self.cut, ..Default::default() };
        // In chase view listen close to the body, so the camera doesn't cross a river before the dragon does.
        let point = match me {
            Some(d) if !free => d.pose.position.lerp(camera.eye, 0.18),
            _ => camera.eye,
        };
        let cave = if island.in_cave(point) { smoothstep(-4.0, 12.0, island.info.cave.inside(point).x) } else { 0.0 };
        let water = Water::around(island, point, right);
        let level = island.water(point.x, point.z);
        if let Some(height) = island.water(camera.eye.x, camera.eye.z) {
            mix.under = smoothstep(0.12, -0.42, camera.eye.y as f32 - height);
        }
        let ground = island.height(point.x, point.z);
        let above = point.y as f32 - level.unwrap_or(ground);
        let altitude = smoothstep(250.0, 1000.0, point.y as f32);
        let outside = (1.0 - 0.94 * cave) * (1.0 - mix.under);
        let trees = self.trunks.canopy(point);
        let close = smoothstep(105.0, 5.0, above);
        let land = close * water.shore.loudest * outside;
        let daylight = smoothstep(-0.08, 0.15, sun(shown.hour).y);
        let breeze = smoothstep(0.0, 17.0, weather.wind_speed);
        let wind = -blowing(weather).normalize_or_zero().dot(Vec2::new(right.x, right.z));
        let life = land * (1.0 - altitude * 0.94);
        let quiet = self.tracks.values().map(|track| track.startled(point, shown.time)).fold(0.0, f32::max);
        // Light and shelter decide which birds can be heard. Two unrelated recordings take
        // turns in the foreground, with long pauses even if the listener stays in one spot.
        let activity = world::noise::noise(DVec2::new(shown.time / 13.7, (point.x + point.z) / 270.0), 279);
        let chorus = smoothstep(-0.48, 0.38, activity);
        let sea = water.sea.loudest;
        let surf = sea * water.shore.loudest;
        let singing = life * daylight * (1.0 + 0.36 * trees) * (1.0 - surf * 0.82) * (1.0 - quiet);
        let wet = water.lake.loudest.max(water.stream.loudest);
        let shore = if level == Some(0.0) { water.shore.pan() } else { water.sea.pan() };
        let waves = water.lake.loudest.max(sea * (1.0 - water.shore.loudest) * smoothstep(26.0, 0.0, above));
        mix.room = (cave * 0.83 + water.walls * 0.67 + 0.055).min(1.0);

        let mut bed = |name: Bed, gain, pan, rate| mix.beds[name as usize] = Layer::new(gain, pan, rate);
        let exposed = outside * (1.0 - 0.48 * trees) * (0.24 + breeze + 0.55 * altitude);
        bed(Bed::Wind, 0.35 * exposed, wind * 0.19, lerp(0.83, 1.17, breeze));
        bed(Bed::Scrub, 0.13 * singing, wind * 0.12, 0.96);
        bed(Bed::Canopy, (0.14 + 0.34 * breeze) * trees * outside, wind * 0.22, 0.94 + 0.18 * breeze);
        bed(Bed::Songbirds, 0.17 * singing * chorus, -0.08, 1.0);
        bed(Bed::Thicket, 0.16 * singing * (1.0 - 0.68 * chorus), 0.13, 0.97);
        bed(Bed::Crickets, (0.21 + 0.11 * activity) * life * (1.0 - daylight), 0.0, 0.94);
        bed(Bed::Reeds, 0.28 * wet * outside * (1.0 - daylight), (water.lake.pan() + water.stream.pan()) * 0.65, 1.0);
        bed(Bed::Cave, 0.56 * cave, 0.0, 0.97);
        bed(Bed::Surf, 0.56 * surf * outside, shore, 0.92 + 0.11 * breeze);
        bed(Bed::Lake, 0.45 * waves * outside, water.lake.pan(), 0.95);
        bed(Bed::Stream, 0.54 * water.stream.loudest * outside, water.stream.pan(), 1.0);
        bed(Bed::Submerged, 0.63 * mix.under, 0.0, 1.0);

        if let Some(dragon) = me {
            let size = size_of(dragon.mass);
            let speed = dragon.velocity.length() / (GRAVITY * size).sqrt();
            let (near, pan) = listener.hear(Source::Dragon { id: dragon.id, at: dragon.pose.position, offset: Vec3::ZERO, size });
            if free {
                mix.blocked = obstruction(island, camera.eye, dragon.pose.position);
            }
            let near = near * (1.0 - 0.83 * mix.blocked);
            if dragon.pose.mode == Mode::Water {
                bed(Bed::Wake, 0.42 * smoothstep(0.04, 1.0, speed) * near, pan, 0.77 + 0.26 * speed.min(1.7));
            } else if dragon.pose.mode == Mode::Air {
                let fast = smoothstep(7.3, 16.5, speed);
                let glide = smoothstep(1.6, 8.0, speed);
                let bank = (dragon.pose.turn * Vec3::X).y;
                let air = near * if free { 0.23 } else { 1.0 };
                let buffet = smoothstep(1.2, 2.6, dragon.pose.load) * glide;
                bed(Bed::Glide, (glide * 0.48 + buffet * 0.09) * air, pan - bank * 0.22, 0.71 + speed.min(18.0) * 0.036);
                bed(Bed::Dive, fast * 0.76 * air, pan + bank * 0.26, 0.92 + fast * 0.25);
                let tension = fast * 0.35 + bank.abs() * glide * 0.21 + buffet * 0.19;
                bed(Bed::Edge, tension * air, pan - bank * 0.56, 0.84 + 0.42 * fast + 0.17 * buffet);
            }
        }

        // Calls are in the world. Turning round during one moves it to the other ear.
        if shown.time >= self.bird && quiet < 0.2 {
            let call = if daylight < 0.2 && life > 0.39 {
                Some((Cue::Owl, 0.088))
            } else if daylight > 0.32 && outside > 0.6 && surf > 0.25 {
                Some((Cue::Gull, 0.074))
            } else if daylight > 0.32 && point.y > 130.0 && point.y < 1350.0 && land > 0.26 {
                Some((Cue::Kite, 0.045))
            } else {
                None
            };
            if let Some((cue, gain)) = call {
                let direction = Vec2::from_angle(self.events.random() * std::f32::consts::TAU);
                let p = point + Vec3::new(direction.x * 42.0, 13.0, direction.y * 42.0).as_dvec3();
                self.events.play(Source::Place(p), cue, gain, 1.0);
                self.bird = shown.time + 24.0 + 38.0 * f64::from(self.events.random());
            } else {
                self.bird = shown.time + 5.0;
            }
        }
        mix
    }
}
