//! Fire that hits another dragon stops there, and that one feels it.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use dragon_core::glam::{DVec3, Vec3};
use dragon_core::{EntityId, PlayerId};
use flight::anatomy::{ADULT, HATCHLING, size_of};
use flight::{Mind, Part};
use protocol::{Command, Order, Steer};
use sim::breath::{Jets, Spray};
use sim::splash::Met;
use sim::{Flocks, Land, Numbers, Reflexes, Simulation, Start};
use world::island::Island;
use world::trunks::Trunks;

const BREATHES: PlayerId = PlayerId(1);
const BURNS: PlayerId = PlayerId(2);

struct Trial {
    sim: Simulation,
    land: Land,
    spray: Spray,
    jets: Jets,
}

const fn order(player: PlayerId, command: Command) -> Order {
    Order { player, command }
}

fn glide(aim: Vec3) -> Command {
    Command::Steer(Steer { aim, ahead: 1.0, ..Default::default() })
}

impl Trial {
    /// One dragon flies so many of its sizes behind the other.
    fn new(mass: f32, behind: f32) -> Self {
        static LAND: OnceLock<Land> = OnceLock::new();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let land = LAND.get_or_init(|| {
            let island = Arc::new(Island::load(&assets.join("island")).unwrap());
            let nature = world::read_text(assets.join("data/nature.ron")).unwrap();
            Land { trunks: Arc::new(Trunks::new(&island, &nature)), island }
        });
        let numbers = Numbers::read(&assets.join("data")).unwrap();
        let start = Start { mass, place: "meadow".into() };
        let flocks = Flocks { flocks: Vec::new(), ..numbers.flocks.clone() };
        let mind = Arc::new(Mind::load(assets.join("data/flight.mind")).unwrap());
        let mut sim = Simulation::new(land.clone(), Reflexes(mind), Numbers { start, flocks, ..numbers }).alone();
        let at = land.island.place("meadow").unwrap() + DVec3::Y * 200.0;
        let both = |first, second| [order(BREATHES, first), order(BURNS, second)];
        sim.step(&both(Command::Join, Command::Join));
        sim.step(&both(Command::Move(at), Command::Move(at)));
        let ahead = sim.snapshot().of(BREATHES).unwrap().pose.ahead().with_y(0.0).normalize();
        sim.step(&both(glide(ahead), glide(ahead)));
        let there = at + (ahead * behind * size_of(mass)).as_dvec3();
        sim.step(&both(Command::Move(at), Command::Move(there)));
        let spray = world::read_text(assets.join("data/breath.ron")).unwrap();
        let mut trial = Self { sim, land: land.clone(), spray, jets: Jets::default() };
        (0..30).for_each(|_| trial.step(false, Vec3::ZERO));
        trial
    }

    fn who(&mut self, who: PlayerId) -> protocol::Dragon {
        self.sim.snapshot().of(who).unwrap().clone()
    }

    /// It breathes at the other one, or a little beside that one.
    fn step(&mut self, on: bool, beside: Vec3) {
        let [me, foe] = [self.who(BREATHES), self.who(BURNS)];
        let to = (foe.pose.position - me.pose.position).as_vec3() + beside;
        self.sim.step(&[order(BREATHES, Command::Breathe(on)), order(BREATHES, glide(to.normalize()))]);
        self.jets.follow(&self.spray, &self.land, &protocol::through_bytes(&self.sim.snapshot()).unwrap());
    }
}

/// No drop gets to the far side of whom it hits straight on.
#[test]
fn a_dragon_stops_the_fire() {
    for mass in [ADULT, HATCHLING] {
        let mut trial = Trial::new(mass, 9.0);
        let (mut left, mut hit, mut clung, mut parts) = (0, 0, 0, [0; 4]);
        for _ in 0..150 {
            trial.step(true, Vec3::ZERO);
            let [me, foe] = [BREATHES, BURNS].map(|who| trial.who(who));
            left += 2;
            for hit in trial.jets.hits(me.id) {
                assert_eq!(hit.on, foe.id);
                parts[[Part::Head, Part::Body, Part::Wing, Part::Tail].iter().position(|part| *part == hit.part).unwrap()] += 1;
            }
            hit += trial.jets.hits(me.id).len();
            clung = clung.max(trial.jets.of(me.id).iter().filter(|drop| matches!(drop.met, Met::Clings { .. })).count());
            assert!(trial.jets.hits(foe.id).is_empty());
        }
        println!("{mass:.0} kg: {hit} of {left} drops hit, {clung} cling at once, head, body, wings and tail {parts:?}");
        assert!(hit * 2 > left, "only {hit} of {left} drops hit");
        assert!(clung > 20);
        // Drops that cling go along with whom they burn on.
        let [me, foe] = [BREATHES, BURNS].map(|who| trial.who(who));
        for drop in trial.jets.of(me.id).iter().filter(|drop| matches!(drop.met, Met::Clings { .. })) {
            let far = drop.at.distance(foe.pose.position) as f32;
            assert!(far < 7.0 * size_of(mass) && drop.velocity == foe.velocity, "{far} m away");
        }
        // And both are the same for whoever only sees snapshots, also after that one is gone.
        trial.sim.step(&[order(BURNS, Command::Move(foe.pose.position + DVec3::X * 500.0))]);
        trial.jets.follow(&trial.spray, &trial.land, &trial.sim.snapshot());
        assert!(!trial.jets.of(me.id).iter().any(|drop| matches!(drop.met, Met::Clings { .. })), "{:?}", me.id);
    }
}

/// Whoever is hit bends and shudders, and flies the same way as without that.
#[test]
fn it_is_felt_but_moves_nobody() {
    for mass in [ADULT, HATCHLING] {
        let [mut hot, mut cold] = [Trial::new(mass, 9.0), Trial::new(mass, 9.0)];
        let mut bent = 0.0f32;
        for _ in 0..180 {
            hot.step(true, Vec3::ZERO);
            cold.step(false, Vec3::ZERO);
            let [a, b] = [&mut hot, &mut cold].map(|trial| trial.who(BURNS));
            bent = a.pose.angles.iter().zip(b.pose.angles).map(|(a, b)| (a - b).abs()).fold(bent, f32::max);
        }
        let [a, b] = [&mut hot, &mut cold].map(|trial| trial.who(BURNS));
        let off = a.pose.position.distance(b.pose.position) as f32 / size_of(mass);
        let turned = a.pose.turn.angle_between(b.pose.turn);
        println!("{mass:.0} kg: joints bend by up to {bent:.2}, {off:.2} sizes and {turned:.2} radians off after 3 s");
        assert!(bent > 0.04, "nobody sees {bent} radians");
        assert!(bent < 0.7, "{bent} radians is too much");
        assert!(off < 1.5 && turned < 0.15);
    }
}

#[test]
fn a_miss_burns_nobody() {
    let mut trial = Trial::new(ADULT, 9.0);
    let mut hits = 0;
    for _ in 0..90 {
        trial.step(true, Vec3::Y * 40.0);
        let me = trial.who(BREATHES).id;
        hits += trial.jets.hits(me).len();
    }
    let foe = trial.who(BURNS);
    assert!(hits == 0 && !foe.fight.burns && foe.fight.life == 1.0, "{hits}");
    assert_ne!(foe.id, EntityId(0));
}
