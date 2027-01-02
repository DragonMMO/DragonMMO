//! Dragons catch animals, carry them, toss them and eat them, raw or toasted.
//!
//! How a dragon moves for that is the business of [`flight::grasp`]. The systems `choose` and `grab` decide which animal it
//! goes for and what the key does, and `fall` and `roast` what else happens to that one.
//!
//! One key does nearly all of it. Held down in the air, it opens the claws, and the player flies low over an animal
//! to catch it. On foot the dragon goes for what the player looks at. Then it eats it. Whoever lets go of the key
//! after the catch carries it along, and the next press eats it.

use defs::{Form, Hunting};
use dragon_core::EntityId;
use dragon_core::glam::{DVec3, Quat, Vec3};
use flight::{Limb, Prey};

use crate::Land;
use crate::components::{Handling, Hunt, Intent, Stand};

impl Hunt {
    /// The key goes down.
    pub fn press(&mut self, rules: &Hunting) {
        (self.pressed, self.spent, self.still) = (true, false, rules.tap_seconds);
    }

    /// Whether it should do something because of a press that has done nothing yet.
    pub fn wants(&self, intent: &Intent) -> bool {
        (intent.hunts || self.still > 0.0) && !self.spent
    }
}

impl Stand {
    /// The middle of its trunk.
    pub fn middle(&self, body: &Form, handling: &Handling) -> DVec3 {
        let turn = handling.loose.as_ref().map_or(Quat::IDENTITY, |loose| loose.turn);
        self.position + (turn * Vec3::Y * body.to_middle).as_dvec3()
    }
}

impl Handling {
    /// The dragon that has it, and with what.
    pub fn held(&self) -> Option<(EntityId, Limb)> {
        self.loose.as_ref().and_then(|loose| loose.held)
    }

    /// Whether nothing holds it up.
    pub fn falls(&self) -> bool {
        self.loose.as_ref().is_some_and(|loose| loose.held.is_none() && loose.lies == 0.0)
    }
}

/// An animal as a dragon sees it that wants to catch it.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'a> {
    pub body: &'a Form,
    pub stand: &'a Stand,
    pub handling: &'a Handling,
}

impl Seen<'_> {
    pub fn middle(&self) -> DVec3 {
        self.stand.middle(self.body, self.handling)
    }

    /// How fast it moves, and where to.
    pub fn moves(&self) -> Vec3 {
        let own = || Quat::from_rotation_y(-self.stand.yaw) * Vec3::NEG_Z * self.stand.pace;
        self.handling.loose.as_ref().map_or_else(own, |loose| loose.velocity)
    }

    pub fn prey(&self, land: &Land) -> Prey {
        let at = self.middle();
        // fixed: deeper than this, there is no ground that claws have to mind
        let wet = land.island.water(at.x, at.z).is_some_and(|level| f64::from(level) > self.stand.position.y + 0.3);
        Prey {
            at,
            velocity: self.moves(),
            falls: self.handling.falls(),
            thick: self.body.to_skin,
            mass: self.body.weighs,
            ground: if wet { Vec3::Y } else { land.island.normal(at.x, at.z) },
        }
    }
}
