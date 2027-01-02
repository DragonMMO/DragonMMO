//! The jet stays at the lips. The crackle travels with the burning liquid, even after release. Balls of fire roar on
//! their way, and burst with a deep blow. One sees that first, because sound needs its time.

use dragon_core::{PlayerId, lerp, smoothstep};
use flight::anatomy::{SCALE, size_of};
use glam::DVec3;
use protocol::Snapshot;
use protocol::fireball::Struck;
use rig::blast::SOUND;

use super::motion::Body;
use super::{Bed, Cue, Layer, Mix, Sounds, Source, shows};
use crate::tuning::{EffectLook, Shown};

impl Sounds {
    /// Balls of fire that leave the jaws, and those that burst.
    pub(super) fn balls(&mut self, before: &Snapshot, now: &Snapshot, me: PlayerId) {
        for ball in now.balls.iter().filter(|ball| before.balls.iter().all(|old| old.id != ball.id)) {
            let Some(dragon) = now.dragons.iter().find(|dragon| dragon.id == ball.by) else { continue };
            let body = Body::new(dragon);
            let mouth = body.at(dragon.pose.ahead() * 4.5 * size_of(dragon.mass));
            self.events.play(mouth, Cue::Ignite, 0.66 * body.gain, 0.88 * body.rate);
            // The air that goes with it.
            self.events.play(mouth, Cue::Stroke, 0.42 * body.gain, 1.15 * body.rate);
        }
        let ear = self.ear.or(now.of(me).map(|me| me.pose.position));
        let late = |at: DVec3| ear.map_or(0.0, |ear| ear.distance(at) / f64::from(SOUND));
        self.bursts.extend(now.blasts.iter().map(|blast| (now.time + late(blast.at), blast.clone())));
        for (_, blast) in self.bursts.extract_if(.., |(when, _)| *when <= now.time) {
            let source = Source::Burst(blast.at, blast.size);
            // Small ones sound higher, as everything of a small dragon does.
            let rate = 1.0 + 0.45 * (1.0 - blast.size.min(1.0));
            let mut play = |cue, gain, deep| self.events.play(source, cue, gain, deep * rate);
            play(Cue::Ignite, 0.92, 0.52);
            play(Cue::Land, 0.80, 0.50);
            match blast.on {
                Struck::Water => {
                    play(Cue::Splash, 0.85, 0.72);
                }
                Struck::Tree => {
                    play(Cue::Branches, 0.70, 0.84);
                    play(Cue::Litter, 0.42, 0.80);
                }
                Struck::Land => {
                    play(Cue::Strike, 0.62, 0.58);
                    play(Cue::Earth, 0.40, 0.70);
                }
                Struck::Dragon(_) | Struck::Animal(_) => {
                    play(Cue::Strike, 0.62, 0.70);
                }
                Struck::Air => {}
            }
        }
    }
}

impl Mix {
    pub(super) fn fire(&mut self, shown: &Snapshot, fires: &[render::Fire], looks: &[EffectLook]) {
        for ball in &shown.balls {
            let size = ball.size * SCALE;
            let (near, pan) = self.listener.direction(ball.at, 10.0 * size, 170.0 * size);
            // It sounds higher while it comes, and lower as it flies away.
            let leaves = ball.velocity.dot((ball.at - self.listener.eye).as_vec3().normalize_or_zero());
            let rate = (1.0 + 0.36 * (1.0 - ball.size.min(1.0))) * SOUND / (SOUND + leaves.max(-0.5 * SOUND));
            self.loudest(Bed::Jet, 0.50 * near, pan, 0.70 * rate);
            self.loudest(Bed::Embers, 0.70 * near, pan, 0.86 * rate);
        }
        for dragon in &shown.dragons {
            let grown = dragon.fight.hurls.length();
            if grown > 0.0 {
                let size = size_of(dragon.mass);
                let mouth = dragon.pose.position + (dragon.pose.ahead() * 4.5 * size).as_dvec3();
                let (near, pan) = self.listener.direction(mouth, 11.0 * size, 120.0 * size);
                // The more fire there is, the higher it sounds, and the more it rumbles.
                self.loudest(Bed::Embers, 0.66 * near * grown.min(1.0).sqrt(), pan, lerp(0.85, 1.35, grown));
                self.loudest(Bed::Jet, 0.22 * near * grown * grown, pan, lerp(0.55, 0.80, grown));
            }
        }
        for dragon in shown.dragons.iter().filter(|dragon| shows(looks, dragon, Shown::Flames)) {
            let size = size_of(dragon.mass);
            let (near, pan) = self.listener.direction(dragon.pose.position, 11.0 * size, 120.0 * size);
            self.loudest(Bed::Embers, 0.62 * near, pan, 1.12 + 0.30 * (1.0 - size / SCALE));
        }
        for fire in fires {
            let size = fire.size * SCALE;
            let rate = 1.0 + 0.36 * (1.0 - fire.size);
            if fire.on
                && let Some(dragon) = shown.dragons.iter().find(|d| d.id.0 == fire.id)
            {
                let strength = dragon.breath.length();
                let (near, pan) = self.listener.direction(fire.mouth, 14.0 * size, 185.0 * size);
                let own = self.listener.player.is_some_and(|(id, _)| id == dragon.id);
                let clear = if own { 1.0 - 0.83 * self.blocked } else { 1.0 };
                self.loudest(Bed::Jet, 0.74 * strength * near * clear, pan, rate * (0.88 + 0.12 * strength));
            }

            // Weight the centre towards drops that have travelled clear of the mouth.
            let mut centre = DVec3::ZERO;
            let mut heat = 0.0;
            for drop in &fire.drops {
                let weight = smoothstep(0.0, 0.32, drop.age) * smoothstep(1.0, 0.6, drop.age);
                centre += drop.at * f64::from(weight);
                heat += weight;
            }
            if heat > 0.0 {
                let (near, pan) = self.listener.direction(centre / f64::from(heat), 11.0 * size, 120.0 * size);
                self.loudest(Bed::Embers, 0.66 * near * (heat / 80.0).min(1.0).sqrt(), pan, rate);
            }
        }
    }

    // A crowd can share a loop without stacking identical waveforms.
    fn loudest(&mut self, bed: Bed, gain: f32, pan: f32, rate: f32) {
        let layer = &mut self.beds[bed as usize];
        let next = Layer::new(gain, pan, rate);
        if next.volume.length_squared() > layer.volume.length_squared() {
            *layer = next;
        }
    }
}
