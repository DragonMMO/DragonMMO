//! Players for the recordings. They only know what a snapshot says, as real ones do.

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, PlayerId};
use flight::anatomy::size_of;
use protocol::{Command, Dragon, Limb, Mode, Order, Sheep, Snapshot, Steer};
use sim::breath::Jets;
use sim::{Save, Simulation};

use crate::setup::World;

pub struct Play<'a> {
    pub world: &'a World,
    pub sim: Simulation,
    pub now: Snapshot,
    /// The drops of breath, as a client makes them.
    pub jets: Jets,
    orders: Vec<Order>,
    luck: u32,
}

impl<'a> Play<'a> {
    pub fn new(world: &'a World, seed: u32) -> Self {
        let mut sim = world.begin();
        let now = sim.snapshot();
        Self { world, sim, now, jets: Jets::default(), orders: Vec::new(), luck: seed }
    }

    pub fn send(&mut self, player: u32, command: Command) {
        self.orders.push(Order { player: PlayerId(player), command });
    }

    pub fn step(&mut self) {
        self.sim.step(&std::mem::take(&mut self.orders));
        self.now = self.sim.snapshot();
        self.jets.follow(&self.world.spray(), &self.world.land, &self.now);
    }

    /// Goes on in a new simulation that only knows the save.
    pub fn reload(&mut self) {
        let bytes = self.sim.save().to_bytes();
        self.sim = self.world.begin();
        self.sim.load(&Save::from_bytes(&bytes).expect("it was saved a moment ago"));
    }

    /// From 0 to 1, the same in each run.
    pub fn random(&mut self) -> f32 {
        self.luck = self.luck.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.luck >> 8) as f32 / (1 << 24) as f32
    }

    pub fn me(&self, player: u32) -> Option<&Dragon> {
        self.now.of(PlayerId(player))
    }

    pub fn place(&self, name: &str) -> DVec3 {
        self.world.land.island.place(name).expect("a place of the island")
    }

    /// A place some metres above the ground.
    pub fn above(&self, x: f64, z: f64, high: f64) -> DVec3 {
        DVec3::new(x, f64::from(self.world.land.island.height(x, z)) + high, z)
    }

    pub fn high(&self, player: u32) -> f64 {
        let p = self.me(player).map_or(DVec3::ZERO, |me| me.pose.position);
        p.y - f64::from(self.world.land.island.height(p.x, p.z))
    }

    /// Joins with some weight at some place, in one tick.
    pub fn join(&mut self, player: u32, mass: f32, at: DVec3) {
        self.send(player, Command::Join);
        self.send(player, Command::SetMass(mass));
        self.send(player, Command::Move(at));
    }

    pub fn steer(&mut self, player: u32, aim: Vec3, ahead: f32, up: f32, burst: bool) {
        let walk = aim.with_y(0.0).normalize_or_zero() * ahead;
        self.send(player, Command::Steer(Steer { aim: aim.normalize_or(Vec3::NEG_Z), walk, ahead, up, burst }));
    }

    pub fn held(&self, player: u32) -> Option<(EntityId, Limb)> {
        let me = self.me(player)?.id;
        self.now.sheep.iter().find_map(|sheep| Some((sheep.id, sheep.held_by(me)?.0)))
    }

    pub fn nearest(&self, player: u32) -> Option<&Sheep> {
        let at = self.me(player)?.pose.position;
        let free = self.now.sheep.iter().filter(|sheep| sheep.loose.is_none_or(|loose| loose.held.is_none()));
        free.min_by(|a, b| a.position.distance(at).total_cmp(&b.position.distance(at)).then(a.id.cmp(&b.id)))
    }

    /// Looks at the nearest sheep and goes there. In the air it turns around in a wide bow after it missed.
    pub fn chase(&mut self, player: u32) {
        let (Some(me), Some(sheep)) = (self.me(player), self.nearest(player)) else { return };
        let to = (sheep.middle() - me.pose.position).as_vec3();
        let way = me.velocity.with_y(0.0).normalize_or(me.pose.ahead().with_y(0.0));
        let off = way.angle_between(to.with_y(0.0));
        let near = to.length() / size_of(me.mass);
        let past = me.pose.mode == Mode::Air && off > 0.6 && near < 45.0;
        let aim = if past { way.with_y(0.1) } else { to };
        let flies = me.pose.mode == Mode::Air;
        self.steer(player, aim, if flies { 1.0 } else { 0.0 }, 0.0, false);
    }
}
