//! How the abilities of the dragon are doing: what would work now, what is worth it, and what has to rest first.
//! [`crate::hotbar`] shows it.

use flight::strike::{AGAIN, COSTS, SLIPS};
use protocol::combat::Bite;
use protocol::{Dragon, Limb, Mode, Snapshot};

use crate::keys::{ABILITIES, Ability};

/// How near somebody has to be before a bite makes sense, in sizes of the dragon that bites.
const NEAR: f32 = 8.0;
/// And how near somebody who bites is a threat. Until the jaws shut, two that fly at each other come much closer.
const THREAT: f32 = 16.0;

/// How an ability is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Whether it would work.
    pub can: bool,
    /// Whether it does something right now.
    pub on: bool,
    /// Whether it is worth it right here.
    pub calls: bool,
    /// How ready it is, or what is left, from 0 to 1.
    pub full: f32,
}

pub type States = [State; ABILITIES.len()];

fn state(ability: Ability, me: &Dragon, shown: &Snapshot, held: Option<(Limb, bool)>, voice: f32) -> State {
    let fight = &me.fight;
    let foe = shown.dragons.iter().find(|dragon| Some(dragon.id) == fight.foe);
    match ability {
        Ability::Bite => State {
            can: !fight.beaten && me.pose.mode != Mode::Water && held.is_none_or(|(limb, _)| limb != Limb::Jaws),
            on: fight.bite != Bite::Rest,
            calls: foe.is_some_and(|foe| {
                let to = (foe.pose.position - me.pose.position).as_vec3();
                let ahead = to.normalize_or_zero().dot(me.pose.ahead()) > 0.5;
                ahead && !foe.fight.beaten && to.length() < NEAR * flight::anatomy::size_of(me.mass)
            }),
            full: fight.ready,
        },
        Ability::Fire => {
            State { can: !me.recharging && me.pose.mode != Mode::Water, on: me.breath.length() > 0.05, calls: false, full: me.fuel }
        }
        Ability::Dodge => State {
            can: me.pose.mode == Mode::Air && me.reserve >= COSTS,
            // It shows for as long as no jaws catch the dragon.
            on: fight.rested < SLIPS / AGAIN,
            // Somebody is about to bite it.
            calls: shown.dragons.iter().any(|other| {
                let to = (me.pose.position - other.pose.position).as_vec3();
                let bites = other.id != me.id && other.fight.bite != Bite::Rest;
                let at_me = other.fight.foe == Some(me.id) || to.normalize_or_zero().dot(other.pose.ahead()) > 0.4;
                bites && at_me && to.length() < THREAT * flight::anatomy::size_of(other.mass)
            }),
            full: fight.rested,
        },
        Ability::Catch => {
            let eats = held.is_some_and(|(_, eats)| eats);
            let near = me.prey.is_some() || me.pool.is_some();
            State { can: near || held.is_some(), on: me.hunts || eats || me.drinks, calls: near || held.is_some(), full: 1.0 }
        }
        Ability::Drop => State { can: held.is_some(), on: false, calls: held.is_some(), full: 1.0 },
        Ability::Roar => State { can: true, on: voice < 0.5, calls: false, full: voice },
    }
}

/// All of them, in the order of [`ABILITIES`]. `held` is the limb that holds a sheep, and whether that is being
/// eaten. `voice` says how ready the dragon is to roar again.
pub fn states(me: &Dragon, shown: &Snapshot, held: Option<(Limb, bool)>, voice: f32) -> States {
    ABILITIES.map(|(ability, _)| state(ability, me, shown, held, voice))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dragon_core::TICK;
    use protocol::{Command, Steer};

    use super::*;
    use crate::game::Game;

    fn game() -> Game {
        Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()
    }

    fn now(game: &Game, shown: &Snapshot) -> States {
        let me = game.me(shown).unwrap();
        let held = shown.sheep.iter().find_map(|sheep| sheep.held_by(me.id));
        states(me, shown, held, game.sounds.voice(me.id, shown.time))
    }

    /// The clock never catches up on more than a few ticks at once.
    fn wait(game: &mut Game, seconds: f64) -> Snapshot {
        (0..(seconds / TICK) as u32).fold(game.pass(0.0), |_, _| game.pass(TICK))
    }

    fn wait_ticks(game: &mut Game, ticks: u32) {
        (0..ticks).for_each(|_| drop(game.pass(TICK)));
    }

    const FIRE: usize = 0;
    const DODGE: usize = 2;
    const CATCH: usize = 3;
    const DROP: usize = 4;

    /// It never says that something works if it doesn't, or the other way round.
    #[test]
    fn it_tells_the_truth() {
        let mut game = game();
        let shown = wait(&mut game, 0.5);
        let on_the_ground = now(&game, &shown);
        assert!(!on_the_ground[DODGE].can && !on_the_ground[DROP].can, "it stands in the nest");
        assert!(on_the_ground.iter().all(|state| state.full == 1.0 && !state.on));

        let cliffs = game.scene.island.place("cliffs").unwrap();
        game.send(Command::Move(cliffs));
        let shown = wait(&mut game, 1.0);
        assert!(now(&game, &shown)[DODGE].can, "it flies");
        game.send(Command::Snap(glam::Vec3::X));
        let shown = wait(&mut game, 0.1);
        let dodge = now(&game, &shown)[DODGE];
        assert!(dodge.on && dodge.full < 0.25, "{dodge:?}");
        let shown = wait(&mut game, 3.0);
        let dodge = now(&game, &shown)[DODGE];
        assert!(!dodge.on && dodge.full == 1.0, "{dodge:?}");

        // It breathes until nothing is left. Then the slot is dim until there is enough again.
        game.breathe(true);
        let mut last = 1.0;
        for _ in 0..60 * 20 {
            let shown = game.pass(TICK);
            let fire = now(&game, &shown)[FIRE];
            if !fire.can {
                break;
            }
            assert!(fire.full <= last, "what is left only gets less");
            last = fire.full;
        }
        assert!(last < 0.01, "{last} is left");
        game.breathe(false);
        assert!((0..60 * 60).any(|_| {
            let shown = game.pass(TICK);
            now(&game, &shown)[FIRE].can
        }));
    }

    /// The slot of the dodge is lit before each bite that lands, and early enough.
    #[test]
    fn it_warns_of_every_bite() {
        let (mut bites, mut lit) = (0, 0);
        for wait in 1..=8 {
            let mut game = game();
            game.send(Command::Move(game.scene.island.place("meadow").unwrap() + glam::DVec3::Y * 120.0));
            wait_ticks(&mut game, 7 * wait);
            game.duel();
            game.send(Command::Auto(true));
            let (mut warned, mut count) = (0, 0);
            for _ in 0..60 * 45 {
                let shown = game.pass(TICK);
                let me = game.me(&shown).unwrap();
                let taken = me.fight.blow.map_or(0, |blow| blow.count);
                if taken > count {
                    bites += 1;
                    lit += u32::from(warned >= 15);
                    count = taken;
                }
                warned = if now(&game, &shown)[DODGE].calls { warned + 1 } else { 0 };
            }
        }
        println!("{lit} of {bites} bites were seen coming for a quarter of a second or more");
        assert!(bites >= 10 && 10 * lit >= 9 * bites, "{lit} of {bites}");
    }

    #[test]
    fn a_sheep_in_reach_lights_the_slot_and_a_caught_one_can_be_dropped() {
        let mut game = game();
        let shown = game.pass(0.1);
        assert!(!now(&game, &shown)[CATCH].calls, "no sheep are in the nest");
        let sheep = shown.sheep[0].middle();
        game.send(Command::Move(sheep + glam::DVec3::new(0.0, 60.0, 170.0)));
        let (mut lit, mut past) = (false, false);
        for _ in 0..60 * 60 {
            let shown = game.pass(TICK);
            let me = game.me(&shown).unwrap();
            let slots = now(&game, &shown);
            lit |= slots[CATCH].calls && !slots[DROP].can;
            if slots[DROP].can {
                assert!(lit && slots[CATCH].can);
                return;
            }
            let near = shown
                .sheep
                .iter()
                .map(|sheep| (sheep.middle() - me.pose.position).as_vec3())
                .min_by(|a, b| a.length().total_cmp(&b.length()));
            // It flies low over them with open claws. Once past them, it flies on for a bit and turns around then.
            let (to, flat) = (near.unwrap(), me.velocity.with_y(0.0));
            let off = flat.angle_between(to.with_y(0.0));
            past = if past { to.length() < 100.0 && off > 0.3 } else { off > 0.6 && to.length() < 60.0 };
            let aim = if past { flat.normalize().with_y(0.1) } else { to }.normalize();
            game.steer(Steer { aim, ahead: 1.0, ..Default::default() });
            game.hunt(lit);
        }
        panic!("it caught nothing, and the slot was lit: {lit}");
    }
}
