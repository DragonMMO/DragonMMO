//! How the abilities of the dragon are doing: what would work now, what is worth it, and what has to rest first.
//! [`crate::hotbar`] shows it.

use defs::{Definitions, Dodging};
use glam::Vec3;
use protocol::combat::{Bite, Side};
use protocol::{Dragon, Limb, Mode, Snapshot};

use crate::tuning::{AbilityName, ClientDefinitions, HotbarFeel, HotbarSlot};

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

/// What is in each slot, and how that is doing.
pub type States = Vec<Option<(AbilityName, State)>>;

/// The numbers that matter here.
#[derive(Clone, Copy)]
pub struct Rules {
    pub feel: HotbarFeel,
    pub dodging: Dodging,
}

impl Rules {
    pub fn of(client: &ClientDefinitions, defs: &Definitions) -> Self {
        Self { feel: client.hotbar_feel, dodging: defs.dodging }
    }
}

/// Whether it hangs on the back of another one.
pub fn rides(me: &Dragon) -> bool {
    me.fight.clinch.is_some_and(|clinch| clinch.holds && clinch.side == Side::Back)
}

// fixed: what is in front of somebody, how much breath can be seen, and that a ball is full but for what is lost by rounding
fn state(rules: &Rules, ability: AbilityName, me: &Dragon, shown: &Snapshot, held: Option<(Limb, bool)>, voice: f32) -> State {
    let fight = &me.fight;
    let foe = shown.dragons.iter().find(|dragon| Some(dragon.id) == fight.foe);
    let rides = rides(me);
    // Whether another one holds it, and hangs on its back.
    let held_by = fight.clinch.is_some_and(|clinch| !clinch.holds);
    let carries = held_by && !rides && fight.clinch.is_some_and(|clinch| clinch.side == Side::Back);
    // Whether its opponent is right in front of it, and so many sizes away at most.
    let faces = |near: f32| {
        foe.is_some_and(|foe| {
            let to = (foe.pose.position - me.pose.position).as_vec3();
            let ahead = to.normalize_or_zero().dot(me.pose.ahead()) > 0.5;
            ahead && !foe.fight.beaten && to.length() < near * flight::anatomy::size_of(me.mass)
        })
    };
    match ability {
        AbilityName::Bite => State {
            can: !fight.beaten && !carries && me.pose.mode != Mode::Water && held.is_none_or(|(limb, _)| limb != Limb::Jaws),
            on: fight.bite != Bite::Rest,
            calls: rides || faces(rules.feel.bite_calls_within),
            // From behind it never has to rest.
            full: if rides { 1.0 } else { fight.ready },
        },
        AbilityName::Claws => State {
            can: !fight.beaten
                && !carries
                && me.pose.mode != Mode::Water
                && held.is_none_or(|(limb, _)| limb == Limb::Jaws)
                && me.reserve >= fight.claws.costs,
            on: fight.claws.bite != Bite::Rest,
            calls: rides || faces(rules.feel.claws_call_within),
            full: fight.claws.ready,
        },
        AbilityName::Fire => {
            State { can: !me.recharging && me.pose.mode != Mode::Water, on: me.breath.length() > 0.05, calls: false, full: me.fuel }
        }
        AbilityName::Fireball => State {
            can: !me.recharging
                && !fight.beaten
                && fight.clinch.is_none()
                && me.pose.mode != Mode::Water
                && held.is_none_or(|(limb, _)| limb != Limb::Jaws),
            // While it grows between the jaws, the slot fills with it, and is lit as soon as that is full.
            on: fight.hurls != Vec3::ZERO,
            calls: fight.hurls.length() > 0.999,
            full: if fight.hurls == Vec3::ZERO { fight.loads } else { fight.hurls.length() },
        },
        AbilityName::Dodge => State {
            can: (me.pose.mode == Mode::Air || fight.clinch.is_some()) && me.reserve >= rules.dodging.dodge_costs,
            // It shows for as long as no jaws catch the dragon.
            on: fight.rested < 1.0 && fight.rested < rules.dodging.dodge_safe / rules.dodging.dodge_again,
            // Somebody holds it, or is about to bite it.
            calls: held_by
                || shown.dragons.iter().any(|other| {
                    let to = (me.pose.position - other.pose.position).as_vec3();
                    let bites = other.id != me.id && (other.fight.bite != Bite::Rest || other.fight.claws.bite != Bite::Rest);
                    let at_me = other.fight.foe == Some(me.id) || to.normalize_or_zero().dot(other.pose.ahead()) > 0.4;
                    bites && at_me && to.length() < rules.feel.dodge_calls_within * flight::anatomy::size_of(other.mass)
                }),
            full: fight.rested,
        },
        AbilityName::Roar => State { can: true, on: voice < 0.5, calls: false, full: voice },
    }
}

/// All abilities, in the order of their slots. `held` is the limb that holds an animal, and whether that is being eaten.
/// `voice` says how ready the dragon is to roar again.
pub fn states(rules: &Rules, slots: &[HotbarSlot], me: &Dragon, shown: &Snapshot, held: Option<(Limb, bool)>, voice: f32) -> States {
    slots.iter().map(|slot| slot.holds.map(|ability| (ability, state(rules, ability, me, shown, held, voice)))).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dragon_core::TICK;
    use protocol::{Command, Steer};

    use super::*;
    use crate::game::Game;
    use crate::keys::{Tap, Wish};

    fn game() -> Game {
        Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()
    }

    fn now(game: &Game, shown: &Snapshot) -> States {
        let me = game.me(shown).unwrap();
        let held = shown.animals.iter().find_map(|sheep| sheep.held_by(me.id));
        states(&Rules::of(&game.defs, &game.numbers), &game.defs.hotbar_slots, me, shown, held, game.sounds.voice(me.id, shown.time))
    }

    /// The clock never catches up on more than a few ticks at once.
    fn wait(game: &mut Game, seconds: f64) -> Snapshot {
        (0..(seconds / TICK) as u32).fold(game.pass(0.0), |_, _| game.pass(TICK))
    }

    fn wait_ticks(game: &mut Game, ticks: u32) {
        (0..ticks).for_each(|_| drop(game.pass(TICK)));
    }

    fn of(states: &States, ability: AbilityName) -> State {
        states.iter().flatten().find(|(own, _)| *own == ability).unwrap().1
    }

    /// It never says that something works if it doesn't, or the other way round.
    #[test]
    fn it_tells_the_truth() {
        let mut game = game();
        let shown = wait(&mut game, 0.5);
        let on_the_ground = now(&game, &shown);
        assert!(!of(&on_the_ground, AbilityName::Dodge).can, "it stands in the nest");
        assert!(on_the_ground.iter().flatten().all(|(_, state)| state.full == 1.0 && !state.on));

        let cliffs = game.scene.island.place("cliffs").unwrap();
        game.send(Command::Move(cliffs));
        let shown = wait(&mut game, 1.0);
        assert!(of(&now(&game, &shown), AbilityName::Dodge).can, "it flies");
        game.send(Command::Snap(glam::Vec3::X));
        let shown = wait(&mut game, 0.1);
        let dodge = of(&now(&game, &shown), AbilityName::Dodge);
        assert!(dodge.on && dodge.full < 0.25, "{dodge:?}");
        let shown = wait(&mut game, 3.0);
        let dodge = of(&now(&game, &shown), AbilityName::Dodge);
        assert!(!dodge.on && dodge.full == 1.0, "{dodge:?}");

        // It breathes until nothing is left. Then the slot is dim until there is enough again.
        game.breathe(true);
        let mut last = 1.0;
        for _ in 0..60 * 20 {
            let shown = game.pass(TICK);
            let fire = of(&now(&game, &shown), AbilityName::Fire);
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
            of(&now(&game, &shown), AbilityName::Fire).can
        }));
    }

    /// The slot of the claws is on while they strike, fills up again after that, and is dim without the strength for it.
    #[test]
    fn the_slot_shows_when_claws_are_ready() {
        let mut game = game();
        game.send(Command::Move(game.scene.island.place("meadow").unwrap() + glam::DVec3::Y * 120.0));
        let shown = wait(&mut game, 1.0);
        let claws = |game: &Game, shown: &Snapshot| of(&now(game, shown), AbilityName::Claws);
        let state = claws(&game, &shown);
        assert!(state.can && !state.on && !state.calls && state.full == 1.0, "{state:?}");
        game.swipe(true);
        let shown = wait(&mut game, 0.1);
        let state = claws(&game, &shown);
        assert!(state.can && state.on && state.full < 0.2, "{state:?}");
        game.swipe(false);
        let shown = wait(&mut game, 2.0);
        let state = claws(&game, &shown);
        assert!(state.can && !state.on && state.full == 1.0, "{state:?}");
        let mut me = game.me(&shown).unwrap().clone();
        me.reserve = 0.5 * me.fight.claws.costs;
        let tired = states(&Rules::of(&game.defs, &game.numbers), &game.defs.hotbar_slots, &me, &shown, None, 1.0);
        assert!(!of(&tired, AbilityName::Claws).can, "it has no strength for that");
    }

    /// The slot fills with the ball between the jaws and is lit when that is full. After the throw it fills up while the
    /// next one has to wait.
    #[test]
    fn the_slot_shows_how_full_a_ball_of_fire_is() {
        let mut game = game();
        game.send(Command::Move(game.scene.island.place("meadow").unwrap() + glam::DVec3::Y * 120.0));
        wait(&mut game, 1.0);
        let ball = |game: &Game, shown: &Snapshot| of(&now(game, shown), AbilityName::Fireball);
        let (mut last, mut held) = (0.0, 0);
        loop {
            let shown = game.pass(0.0);
            let at = game.me(&shown).unwrap().pose.position + glam::DVec3::NEG_Z * 150.0;
            game.hurl(Some(at));
            let shown = game.pass(TICK);
            let state = ball(&game, &shown);
            if !state.on {
                assert!(held < 3, "it goes out");
            } else {
                assert!(state.can && state.full >= last && state.calls == (state.full > 0.999), "{state:?}");
                last = state.full;
            }
            held += 1;
            if state.calls {
                break;
            }
        }
        assert!((80..110).contains(&held), "it is full after {held} ticks");
        assert!(game.pass(0.0).balls.is_empty(), "it flies before the player lets go");
        game.hurl(None);
        let shown = wait(&mut game, 0.5);
        let state = ball(&game, &shown);
        assert!(shown.balls.len() == 1 && !state.on && !state.calls && state.full < 0.2, "{state:?}");
    }

    /// The slot of the dodge is lit before each bite that lands, and early enough.
    #[test]
    fn it_warns_of_every_bite() {
        let fight = |wait: u32| {
            let (mut bites, mut lit) = (0, 0);
            let mut game = game();
            game.send(Command::Move(game.scene.island.place("meadow").unwrap() + glam::DVec3::Y * 120.0));
            wait_ticks(&mut game, 7 * wait);
            let shown = game.pass(0.0);
            game.send(Command::Duel(game.me(&shown).map(|me| me.mass)));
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
                warned = if of(&now(&game, &shown), AbilityName::Dodge).calls { warned + 1 } else { 0 };
            }
            [lit, bites]
        };
        let fights: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = (1..=10).map(|wait| scope.spawn(move || fight(wait))).collect();
            running.into_iter().map(|fight| fight.join().unwrap()).collect()
        });
        let [lit, bites] = [0, 1].map(|i| fights.iter().map(|fight| fight[i]).sum::<u32>());
        println!("{lit} of {bites} bites were seen coming for a quarter of a second or more");
        assert!(bites >= 10 && 10 * lit >= 9 * bites, "{lit} of {bites}");
    }

    /// Flies over the sheep until it has caught one and carries it.
    fn caught() -> Game {
        let mut game = game();
        let shown = game.pass(0.1);
        assert!(game.me(&shown).unwrap().prey.is_none(), "no sheep are in the nest");
        let sheep = shown.animals[0].middle(&game.numbers.creatures);
        game.send(Command::Move(sheep + glam::DVec3::new(0.0, 60.0, 170.0)));
        let (mut seen, mut past) = (false, false);
        for _ in 0..60 * 60 {
            let shown = game.pass(TICK);
            let me = game.me(&shown).unwrap();
            seen |= me.prey.is_some();
            if holds(&game, &shown).is_some() {
                assert!(seen);
                game.hunt(false);
                wait_ticks(&mut game, 10);
                return game;
            }
            let near = shown
                .animals
                .iter()
                .map(|sheep| (sheep.middle(&game.numbers.creatures) - me.pose.position).as_vec3())
                .min_by(|a, b| a.length().total_cmp(&b.length()));
            // It flies low over them with open claws. Once past them, it flies on for a bit and turns around then.
            let (to, flat) = (near.unwrap(), me.velocity.with_y(0.0));
            let off = flat.angle_between(to.with_y(0.0));
            past = if past { to.length() < 100.0 && off > 0.3 } else { off > 0.6 && to.length() < 60.0 };
            let aim = if past { flat.normalize().with_y(0.1) } else { to }.normalize();
            game.steer(Steer { aim, ahead: 1.0, ..Default::default() });
            game.hunt(seen);
        }
        panic!("it caught nothing, and there was something to catch: {seen}");
    }

    fn holds(game: &Game, shown: &Snapshot) -> Option<(Limb, bool)> {
        let me = game.me(shown).unwrap();
        shown.animals.iter().find_map(|sheep| sheep.held_by(me.id))
    }

    /// Presses the key for so many ticks, as the window does, and says what becomes of the sheep.
    fn presses(ticks: u32) -> &'static str {
        let mut game = caught();
        let mut tap = Tap::default();
        let mut shown = game.pass(0.0);
        let me = game.me(&shown).unwrap().id;
        let id = shown.animals.iter().find(|sheep| sheep.held_by(me).is_some()).unwrap().id;
        // A meal takes a while: it goes from the paw to the jaws first.
        for tick in 0..60 * 12 {
            let carries = holds(&game, &shown).is_some();
            let press = if tick == 0 || tick == ticks { tap.press(tick == 0, carries) } else { None };
            match press.or(tap.follow(&game.defs.hotbar_feel, carries, TICK as f32)) {
                Some(Wish::Hunt(on)) => game.hunt(on),
                Some(Wish::Drop) => game.send(Command::Drop),
                None => {}
            }
            shown = game.pass(TICK);
            match shown.animals.iter().find(|sheep| sheep.id == id) {
                None => return "eaten",
                Some(sheep) if sheep.held_by(me).is_none() => return "dropped",
                _ => {}
            }
        }
        "carried"
    }

    #[test]
    fn a_tap_drops_what_it_carries_and_holding_the_key_eats_it() {
        let ends = std::thread::scope(|scope| [6, 60].map(|ticks| scope.spawn(move || presses(ticks))).map(|one| one.join().unwrap()));
        assert_eq!(ends, ["dropped", "eaten"]);
    }
}
