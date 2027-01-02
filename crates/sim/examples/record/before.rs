//! Snapshots the way they were before effects, to compare with recordings from that time.

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, PlayerId};
use looks::Look;
use protocol::{Pose, Style, Touch, combat};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Fight {
    life: f32,
    beaten: bool,
    burns: bool,
    bite: combat::Bite,
    ready: f32,
    claws: combat::Claws,
    snaps: bool,
    rested: f32,
    hurls: Vec3,
    loads: f32,
    foe: Option<EntityId>,
    calls: u32,
    blow: Option<combat::Blow>,
    clinch: Option<combat::Clinch>,
}

#[derive(Serialize)]
pub struct Dragon {
    id: EntityId,
    player: Option<PlayerId>,
    pose: Pose,
    velocity: Vec3,
    hit: f32,
    touch: Touch,
    tumbles: bool,
    paddle: f32,
    mass: f32,
    reserve: f32,
    breath: Vec3,
    fuel: f32,
    recharging: bool,
    prey: Option<EntityId>,
    hunts: bool,
    pool: Option<DVec3>,
    drinks: bool,
    fed: f32,
    water: f32,
    fight: Fight,
    style: Style,
    look: Look,
}

/// Burning is the first effect.
pub fn burns(now: &protocol::Dragon) -> bool {
    now.effects.iter().any(|one| one.which == 0)
}

pub fn fight(now: &protocol::Dragon) -> Fight {
    let fight = now.fight.clone();
    Fight {
        life: fight.life,
        beaten: fight.beaten,
        burns: burns(now),
        bite: fight.bite,
        ready: fight.ready,
        claws: fight.claws,
        snaps: fight.snaps,
        rested: fight.rested,
        hurls: fight.hurls,
        loads: fight.loads,
        foe: fight.foe,
        calls: fight.calls,
        blow: fight.blow,
        clinch: fight.clinch,
    }
}

pub fn dragons(now: &[protocol::Dragon]) -> Vec<Dragon> {
    now.iter()
        .map(|now| Dragon {
            id: now.id,
            player: now.player,
            pose: now.pose.clone(),
            velocity: now.velocity,
            hit: now.hit,
            touch: now.touch,
            tumbles: now.tumbles,
            paddle: now.paddle,
            mass: now.mass,
            reserve: now.reserve,
            breath: now.breath,
            fuel: now.fuel,
            recharging: now.recharging,
            prey: now.prey,
            hunts: now.hunts,
            pool: now.pool,
            drinks: now.drinks,
            fed: now.fed,
            water: now.water,
            fight: fight(now),
            style: now.style,
            look: now.look,
        })
        .collect()
}
