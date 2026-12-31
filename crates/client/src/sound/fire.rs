//! The jet stays at the lips. The crackle travels with the burning liquid, even after release.

use dragon_core::smoothstep;
use flight::anatomy::SCALE;
use glam::DVec3;
use protocol::Snapshot;

use super::{Bed, Layer, Mix};

impl Mix {
    pub(super) fn fire(&mut self, shown: &Snapshot, fires: &[render::Fire]) {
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
