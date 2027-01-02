use std::sync::OnceLock;

use dragon_core::TICK;
use flight::anatomy::{ADULT, HATCHLING};
use protocol::{Command, Mode, Steer, Style};
use render::Camera;

use std::path::Path;

use super::bank::Bank;
use super::mixer::Mixer;
use super::*;
use crate::eye::{Eye, Followed};
use crate::game::Game;
use crate::tuning::ClientDefinitions;

fn assets() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
}

impl PartialEq<Cue> for Sound {
    fn eq(&self, cue: &Cue) -> bool {
        *self == Self::Cue(*cue)
    }
}

fn voices() -> Arc<Voices> {
    Arc::new(Voices::new(assets(), &defs::Definitions::read(&assets().join("data")).unwrap().creatures))
}

fn bank() -> Arc<Bank> {
    static BANK: OnceLock<Arc<Bank>> = OnceLock::new();
    BANK.get_or_init(|| Arc::new(Bank::load(assets(), &voices()))).clone()
}

#[test]
fn repeated_actions_vary_and_cuts_preserve_interface_sounds() {
    let mut events = Events::new(voices());
    for &cue in Cue::ALL {
        let mut played = [usize::MAX; 2];
        let n = cue.files().1;
        for _ in 0..32 {
            let play = events.play(Source::Interface, cue, 1.0, 1.0);
            assert!(play.take < n);
            if n > 1 {
                assert_ne!(play.take, played[0]);
            }
            if n > 3 {
                assert_ne!(play.take, played[1]);
            }
            played = [play.take, played[0]];
            events.list.clear();
        }
    }
    let mut mixer = Mixer::new(bank(), 48_000);
    mixer.play(events.play(Source::Place(DVec3::ZERO), Cue::Roar, 1.0, 1.0));
    mixer.set(Mix { cut: 1, ..Default::default() });
    for _ in 0..24_000 {
        mixer.next();
    }
    assert_eq!(mixer.next(), Vec2::ZERO);
    mixer.play(events.play(Source::Interface, Cue::Saved, 1.0, 1.0));
    mixer.set(Mix { cut: 2, ..Default::default() });
    assert!((0..24_000).any(|_| mixer.next().length() > 0.05));
}

#[test]
fn recordings_decode_and_have_clean_edges() {
    let bank = bank();
    assert_eq!(bank.missing, 0);
    for (cue, clips) in Cue::ALL.iter().zip(&bank.cues) {
        assert_eq!(cue.files().1, clips.len());
        for clip in clips {
            assert!(clip.len() > 1000);
            assert!(clip.at(0.0).length() < 0.002, "{cue:?}");
            assert!(clip.at((clip.len() - 1) as f64).length() < 0.002, "{cue:?}");
            assert!((0..clip.len()).step_by(13).any(|i| clip.at(i as f64).length() > 0.02), "{cue:?}");
        }
    }
    for ((path, takes), clips) in voices().calls.iter().zip(&bank.calls) {
        assert_eq!(*takes, clips.len(), "{}", path.display());
        for clip in clips {
            let ends = [0, clip.len() - 1].map(|i| clip.at(i as f64).length());
            assert!(clip.len() > 1000 && ends.iter().all(|end| *end < 0.002), "{}", path.display());
        }
    }
    for (bed, clip) in Bed::ALL.iter().zip(&bank.beds) {
        assert!(clip.len() > 9 * bank::RATE as usize, "{bed:?}");
        let jump = clip.at(0.0).distance(clip.at((clip.len() - 1) as f64));
        let mut energy = 0.0;
        let mut difference = 0.0;
        for i in 1..clip.len() {
            let next = clip.at(i as f64);
            difference += next.distance_squared(clip.at((i - 1) as f64));
            energy += next.length_squared();
        }
        assert!(energy / clip.len() as f32 > 0.0001, "{bed:?}");
        assert!(jump < 5.0 * (difference / clip.len() as f32).sqrt(), "seam in {bed:?}");
    }
}

#[test]
fn each_chew_sounds_once_and_only_a_finished_meal_gets_a_swallow() {
    use flight::{Anatomy, Limb};
    use protocol::animal::Loose;

    struct Plain;
    impl flight::Around for Plain {
        fn floor(&self, _: DVec3) -> flight::Floor {
            flight::Floor { height: 0.0, up: Vec3::Y }
        }
    }

    let mut game = Game::new(assets()).unwrap();
    let mut shown = game.pass(TICK);
    let id = game.me(&shown).unwrap().id;
    shown.dragons.retain(|d| d.id == id);
    shown.animals.truncate(1);
    shown.trout.clear();
    let mut mixer = Mixer::new(bank(), 48_000);
    let mut recording = capture("DRAGON_MEAL_CAPTURE");
    let muted = Mix { levels: SoundMix { voice: 0.0, ..PLAIN }, ..Default::default() };
    let meals = [(HATCHLING, 5), (ADULT, 2)];
    let repeats = if recording.is_some() { 5 } else { 1 };
    for (mass, bites) in meals.into_iter().cycle().take(2 * repeats).chain([(HATCHLING, 0)]) {
        let anatomy = Anatomy::new(mass);
        let mut dragon = flight::Dragon::standing(&anatomy, DVec3::ZERO, Vec3::NEG_Z);
        dragon.grasp.take(Limb::Jaws, 70.0 / mass);
        shown.dragons[0].mass = mass;
        shown.dragons[0].pose = dragon.pose();
        let mut peak = 0.0f32;
        let mut heard = Vec::new();
        for tick in 0..300 {
            if tick == 30 {
                dragon.grasp.eat(&anatomy);
            }
            if bites == 0 && tick == 42 {
                dragon.grasp.free(Limb::Jaws);
            }
            dragon.hunt(&anatomy, &Plain, false, None, &mut Default::default());
            let gone = dragon.grasp.swallowed(&anatomy)[1];
            if gone >= 1.0 {
                dragon.grasp.done();
            }
            let before = shown.clone();
            shown.animals[0].loose = dragon.grasp.holds(Limb::Jaws).then_some(Loose {
                held: Some((id, Limb::Jaws)),
                alive: false,
                gone,
                turn: glam::Quat::IDENTITY,
                velocity: Vec3::ZERO,
            });
            shown.time += TICK;
            shown.tick += 1;
            shown.dragons[0].pose = dragon.pose();
            game.sounds.tick(&game.scene.island, &before, &shown, PlayerId(1));
            for play in game.sounds.events.list.drain(..).filter(|p| matches!(p.sound, Sound::Cue(Cue::Swallow | Cue::Chomp))) {
                assert!(tick > 30);
                assert_eq!(muted.volume(play), Vec2::ZERO);
                heard.push(play.sound);
                mixer.play(play);
            }
            peak = peak.max(frame(&mut mixer, &mut recording));
        }
        let mut expected = vec![Cue::Chomp; bites];
        if bites > 0 {
            expected.push(Cue::Swallow);
        }
        assert_eq!(heard, expected);
        assert_eq!((0.02..0.99).contains(&peak), bites > 0);
    }
    if let Some(writer) = recording {
        writer.finalize().unwrap();
    }
}

#[test]
fn calls_of_a_herd_are_spaced_and_steps_stop_when_it_stops() {
    use defs::FormName;
    use protocol::animal::Doing;

    let mut game = Game::new(assets()).unwrap();
    let mut shown = game.pass(TICK);
    let first = shown.animals[0].clone();
    let eye = first.position + DVec3::Y;
    let call = |form| Sound::Call(game.sounds.voices().of(first.creature, form).call.unwrap());
    let (bleat, lamb) = (call(FormName::Female), call(FormName::Young));
    shown.animals = (0..20)
        .map(|i| {
            let mut s = first.clone();
            s.id = EntityId(i);
            s.form = FormName::Female;
            s.position += DVec3::X * (2.0 + i as f64);
            s.doing = Doing::Graze;
            s.pace = 0.0;
            s
        })
        .collect();
    let mut hear = |shown: &Snapshot, eye| {
        game.sounds.events.list.clear();
        game.animals(TICK as f32, shown, &[], eye);
        game.sounds.events.list.iter().map(|p| p.sound).collect::<Vec<_>>()
    };
    assert_eq!(hear(&shown, eye), [bleat, Cue::Graze.into()]);
    assert!(hear(&shown, eye).is_empty());
    shown.time = 2.0;
    shown.animals[0].form = FormName::Young;
    for s in &mut shown.animals {
        s.doing = Doing::Flee;
        s.pace = 9.0;
    }
    assert_eq!(hear(&shown, eye), [lamb]);
    let mut steps = 0;
    for _ in 0..60 {
        shown.time += TICK;
        let sounds = hear(&shown, eye);
        assert!(sounds.len() <= 3 && sounds.iter().all(|&sound| sound == Cue::Hoof));
        steps += sounds.len();
    }
    assert!((10..=36).contains(&steps));
    for s in &mut shown.animals {
        s.pace = 0.0;
        s.doing = Doing::Watch;
    }
    shown.time += 0.4;
    assert!(hear(&shown, eye).is_empty());
    shown.time = 45.0;
    assert!(hear(&shown, eye + DVec3::Z * 160.0).is_empty());
    // Deer have no voice yet, but one hears them eat.
    for s in &mut shown.animals {
        (s.creature, s.form) = (1, FormName::Male);
        s.doing = Doing::Graze;
    }
    shown.time = 60.0;
    assert_eq!(hear(&shown, eye), [Cue::Graze]);
}

#[test]
fn a_trout_is_heard_once_when_it_breaks_the_surface_and_only_near_by() {
    use protocol::trout::Doing;

    let mut game = Game::new(assets()).unwrap();
    let mut shown = game.pass(TICK);
    shown.trout.truncate(1);
    let eye = shown.trout[0].position + DVec3::Y * 3.0;
    let mut hear = |shown: &mut Snapshot, doing: Doing, deep: f32, pitch: f32, eye: DVec3| {
        game.sounds.events.list.clear();
        (shown.trout[0].doing, shown.trout[0].deep, shown.trout[0].pitch) = (doing, deep, pitch);
        assert_eq!(game.trout(TICK as f32, shown, eye).len(), 1);
        game.sounds.events.list.iter().map(|p| p.sound).collect::<Vec<_>>()
    };
    assert!(hear(&mut shown, Doing::Cruise, 0.8, 0.0, eye).is_empty());
    assert_eq!(hear(&mut shown, Doing::Rise, 0.06, 0.4, eye), [Cue::TroutRise]);
    assert!(hear(&mut shown, Doing::Rise, 0.05, 0.4, eye).is_empty(), "it is still the same rise");
    assert!(hear(&mut shown, Doing::Cruise, 0.8, 0.0, eye).is_empty());
    // It leaves the water, flies, and falls back.
    assert_eq!(hear(&mut shown, Doing::Leap, 0.05, 0.9, eye), [Cue::TroutLaunch]);
    assert!(hear(&mut shown, Doing::Leap, -0.6, 0.0, eye).is_empty());
    assert_eq!(hear(&mut shown, Doing::Leap, -0.05, -0.9, eye), [Cue::TroutPlunge]);
    assert!(hear(&mut shown, Doing::Cruise, 0.8, 0.0, eye).is_empty());
    assert!(hear(&mut shown, Doing::Rise, 0.06, 0.4, eye + DVec3::X * 90.0).is_empty(), "too far away");
}

#[test]
fn swishes_follow_the_tail_only_underwater_and_close_up() {
    let mut game = Game::new(assets()).unwrap();
    let mut shown = game.pass(TICK);
    shown.trout.truncate(1);
    let fish = &mut shown.trout[0];
    fish.doing = protocol::trout::Doing::Cruise;
    fish.pace = 0.6;
    fish.length = 0.5;
    fish.deep = 1.0;
    fish.position = DVec3::new(296.0, 14.0, 332.0);
    let at = fish.position;
    let mut listen = |eye, pace| {
        let mut heard = Vec::new();
        shown.trout[0].pace = pace;
        for tick in 0..180 {
            shown.time += TICK;
            game.sounds.events.list.clear();
            game.trout(TICK as f32, &shown, eye);
            for play in &game.sounds.events.list {
                assert_eq!(play.sound, Cue::TroutSwish);
                heard.push(tick);
            }
        }
        heard
    };
    assert!(listen(at + DVec3::Y * 2.0, 0.6).is_empty());
    assert!(listen(at + DVec3::X * 5.0, 0.6).is_empty());
    assert!(listen(at, 0.0).is_empty());
    let cruise = listen(at, 0.6);
    assert!((4..=7).contains(&cruise.len()), "{cruise:?}");
    let dart = listen(at, 3.4);
    assert!(dart.len() > cruise.len() && dart.windows(2).all(|pair| pair[1] - pair[0] >= 16));
}

#[test]
fn trout_plays_through_the_wildlife_mix() {
    let mut mixer = Mixer::new(bank(), 48_000);
    let mut events = Events::new(voices());
    let mut recording = capture("DRAGON_TROUT_CAPTURE");
    let source = Source::Trout(DVec3::new(0.6, 0.0, -1.0));
    let listener = Listener { right: Vec3::X, ..Default::default() };
    let muted = Mix { listener, levels: SoundMix { island: 0.0, ..PLAIN }, ..Default::default() };
    for (cue, gain, frames) in
        [(Cue::TroutSwish, 0.08, 30), (Cue::TroutRise, 0.10, 42), (Cue::TroutLaunch, 0.23, 43), (Cue::TroutPlunge, 0.38, 86)]
    {
        mixer.set(Mix { listener, under: f32::from(cue == Cue::TroutSwish), ..Default::default() });
        for _ in 0..10 {
            let play = events.play(source, cue, gain, 1.0);
            assert_eq!(muted.volume(play), Vec2::ZERO);
            mixer.play(play);
            let peak = (0..frames).map(|_| frame(&mut mixer, &mut recording)).fold(0.0, f32::max);
            assert!((0.005..0.99).contains(&peak), "{cue:?} {peak}");
        }
    }
    if let Some(writer) = recording {
        writer.finalize().unwrap();
    }
}

#[test]
fn fire_catches_once_and_crackles_after_the_jet_stops() {
    let mut game = Game::new(assets()).unwrap();
    game.send(Command::SetMass(ADULT));
    game.send(Command::Move(game.scene.island.place("meadow").unwrap() + DVec3::Y * 4.0));
    let mut mixer = Mixer::new(bank(), 48_000);
    let mut recording = capture("DRAGON_FIRE_CAPTURE");
    let mut starts = 0;
    let mut tail = false;
    let mut peak = 0.0f32;
    for tick in 0..660 {
        match tick {
            10 | 45 => game.breathe(true),
            12 => game.breathe(false),
            _ => {}
        }
        let shown = game.pass(TICK);
        let drawn = game.dragons(TICK as f32, &shown);
        let me = game.me(&shown).unwrap();
        let fires = game.fires(&shown, &drawn);
        let camera = Camera { eye: me.pose.position + DVec3::new(6.0, 3.0, 4.0), yaw: 0.0, pitch: 0.0, roll: 0.0, view: Camera::VIEW };
        let mut mix = game.sounds.mix(&game.scene.island, &game.weather, &shown, Some(me), camera, false);
        mix.fire(&shown, &fires);
        let jet = mix.beds[Bed::Jet as usize].volume != Vec2::ZERO;
        let crackle = mix.beds[Bed::Embers as usize].volume != Vec2::ZERO;
        if !(45..=600).contains(&tick) {
            assert!(!jet && !crackle);
        }
        if tick == 120 {
            assert!(jet && crackle);
        }
        tail |= !jet && crackle && tick > 400;
        mixer.set(mix);
        for play in game.sounds.events.list.drain(..) {
            if play.sound == Cue::Ignite {
                assert!(tick > 45 && tick < 65);
                starts += 1;
            }
            if jet {
                assert!(!matches!(play.sound, Sound::Cue(Cue::Breathe | Cue::Inhale | Cue::Pant)));
            }
            mixer.play(play);
        }
        peak = peak.max(frame(&mut mixer, &mut recording));
    }
    if let Some(writer) = recording {
        writer.finalize().unwrap();
    }
    assert_eq!(starts, 1);
    assert!(tail && (0.12..0.99).contains(&peak));
}

#[test]
fn a_ball_of_fire_sounds_once_when_it_leaves_and_once_when_it_bursts_and_roars_between() {
    use protocol::fireball::{Ball, Blast, Struck};

    let mut game = Game::new(assets()).unwrap();
    let mut shown = game.pass(TICK);
    let me = game.me(&shown).unwrap();
    let (id, at) = (me.id, me.pose.position);
    shown.dragons.retain(|dragon| dragon.id == id);
    let mut step = |shown: &mut Snapshot, change: &dyn Fn(&mut Snapshot)| {
        let before = shown.clone();
        (shown.tick, shown.time) = (shown.tick + 1, shown.time + TICK);
        change(shown);
        game.sounds.tick(&game.scene.island, &before, shown, PlayerId(1));
        game.sounds.events.list.drain(..).map(|play| (play.sound, play.source)).collect::<Vec<_>>()
    };
    let cues = |heard: &[(Sound, Source)]| heard.iter().map(|(sound, _)| *sound).collect::<Vec<_>>();
    step(&mut shown, &|_| {});
    let holds = |shown: &mut Snapshot| shown.dragons[0].fight.hurls = Vec3::NEG_Z * 0.3;
    assert_eq!(cues(&step(&mut shown, &holds)), [Cue::Inhale]);
    assert!(step(&mut shown, &holds).is_empty());
    // One hears when it is full.
    let full = |shown: &mut Snapshot| shown.dragons[0].fight.hurls = Vec3::NEG_Z;
    assert_eq!(cues(&step(&mut shown, &full)), [Cue::Ignite]);
    assert!(step(&mut shown, &full).is_empty());

    let ball = Ball { id: EntityId(900), by: id, at: at + DVec3::Y * 30.0, velocity: Vec3::NEG_Z * 60.0, size: 1.0, age: 0.0 };
    let flies = |shown: &mut Snapshot| {
        shown.dragons[0].fight.hurls = Vec3::ZERO;
        shown.balls = vec![ball.clone()];
    };
    assert_eq!(cues(&step(&mut shown, &flies)), [Cue::Ignite, Cue::Stroke]);
    assert!(step(&mut shown, &flies).is_empty());
    let near = |eye: DVec3| {
        let mut mix = Mix { listener: Listener { eye, right: Vec3::X, player: None }, ..Default::default() };
        mix.fire(&shown, &[]);
        [Bed::Jet, Bed::Embers].map(|bed| mix.beds[bed as usize].volume.length())
    };
    let (close, far) = (near(ball.at + DVec3::X * 5.0), near(ball.at + DVec3::X * 90.0));
    assert!(close[0] > 5.0 * far[0] && close[1] > 5.0 * far[1] && far[1] > 0.0, "{close:?} {far:?}");
    assert_eq!(near(ball.at + DVec3::X * 1000.0), [0.0; 2]);

    for (on, own) in [(Struck::Water, Cue::Splash), (Struck::Tree, Cue::Branches), (Struck::Land, Cue::Strike), (Struck::Air, Cue::Land)] {
        let blast = Blast { ball: ball.id, by: id, at: ball.at, out: Vec3::Y, velocity: ball.velocity, size: 1.0, on };
        // Sound needs a while for the 30 metres.
        assert!(step(&mut shown, &|shown| (shown.balls, shown.blasts) = (vec![], vec![blast.clone()])).is_empty());
        let mut later = (1..60).map(|tick| (tick, step(&mut shown, &|shown| shown.blasts.clear())));
        let (tick, heard) = later.find(|(_, heard)| !heard.is_empty()).expect("nobody hears it");
        assert!((tick as f64 * TICK - 30.0 / 343.0).abs() < 1.1 * TICK, "{tick}");
        assert!(cues(&heard).contains(&Cue::Ignite.into()) && cues(&heard).contains(&own.into()), "{on:?} {heard:?}");
        // One hears that from farther away than anything a dragon does.
        let listener = Listener { eye: ball.at + DVec3::X * 300.0, right: Vec3::X, player: None };
        assert!(heard.iter().all(|(_, source)| listener.hear(*source).0 > 0.04));
        assert!(step(&mut shown, &|shown| shown.blasts.clear()).is_empty());
    }
}

#[test]
fn turning_the_camera_moves_the_source_and_distance_matters() {
    let mut listener = Listener { eye: DVec3::ZERO, right: Vec3::X, player: None };
    let source = Source::Place(DVec3::X * 12.0);
    let (close, right) = listener.hear(source);
    assert!(right > 0.6 && close > 0.9);
    listener.right = -Vec3::X;
    assert_eq!(listener.hear(source), (close, -right));
    listener.eye = DVec3::Z * 100.0;
    assert!(listener.hear(source).0 < 0.3);
    listener.eye *= 3.0;
    assert_eq!(listener.hear(source).0, 0.0);
    assert_eq!(listener.hear(Source::Interface), (1.0, 0.0));
}

#[test]
fn close_passes_and_collisions_sound_once_and_jumps_are_quiet() {
    let mut game = Game::new(assets()).unwrap();
    let shown = game.pass(TICK);
    let mut d = game.me(&shown).unwrap().clone();
    let island = &game.scene.island;
    let trees = &game.sounds.trunks;
    let tree = island
        .objects()
        .map(|(_, object)| Vec3::from(object.position).as_dvec3() + DVec3::Y)
        .find(|&p| trees.near(p).is_some_and(|(gap, _)| gap < 0.2))
        .unwrap();
    let summit = island.place("summit").unwrap();
    let repeated = |d: &Dragon, cue| {
        let mut track = Track::new(d);
        let mut events = Events::new(voices());
        for step in 0..20 {
            track.tick(&mut events, 0.5, island, trees, d, d, f64::from(step) * TICK);
        }
        assert_eq!(events.list.iter().filter(|p| p.sound == Sound::Cue(cue)).count(), 1, "{cue:?}");
    };
    d.pose.mode = Mode::Air;
    d.pose.feet.iter_mut().for_each(|foot| foot.down = 0.0);
    d.velocity = Vec3::ZERO;
    d.hit = 14.0;
    d.pose.position = tree;
    repeated(&d, Cue::Branches);
    d.pose.position = summit + DVec3::Y;
    repeated(&d, Cue::Strike);
    d.hit = 0.0;
    d.velocity = Vec3::X * 36.0;
    d.pose.open = [1.0; 2];
    // Put the approaching right wing a metre above the summit.
    let tip = d.pose.turn * Vec3::X * flight::anatomy::size_of(d.mass) * 6.7;
    d.pose.position = summit + DVec3::Y - (0.38 * d.velocity + tip).as_dvec3();
    repeated(&d, Cue::Pass);

    // Receive several ticks per picture, including a backlog when the delay is switched off.
    game.sounds.ui(Cue::On);
    for (carry, point, mode) in [
        (crate::link::Carry::Slow, DVec3::new(0.0, 560.0, 3900.0), Mode::Air),
        (crate::link::Carry::Bytes, summit + DVec3::Y, Mode::Ground),
    ] {
        game.link.carry = carry;
        game.send(Command::Move(point));
        for _ in 0..4 {
            game.pass(TICK * 4.0);
        }
        let shown = game.pass(0.0);
        assert_eq!(game.me(&shown).unwrap().pose.mode, mode);
    }
    let events = &game.sounds.events.list;
    assert_eq!(events.iter().filter(|p| p.sound == Cue::On).count(), 1);
    assert!(!events.iter().any(|p| matches!(p.sound, Sound::Cue(Cue::Land | Cue::Leap | Cue::Splash | Cue::Strike | Cue::Branches))));
}

#[test]
fn rock_between_the_camera_and_dragon_only_muffles_the_dragon() {
    let id = EntityId(1);
    let listener = Listener { eye: DVec3::ZERO, right: Vec3::X, player: Some((id, DVec3::ZERO)) };
    let energy = |blocked, source| {
        let mut mixer = Mixer::new(bank(), 48_000);
        mixer.set(Mix { listener, blocked, ..Default::default() });
        for _ in 0..48_000 {
            mixer.next();
        }
        mixer.play(Play { sound: Cue::Roar.into(), take: 0, gain: 0.72, rate: 1.0, source });
        (0..48_000).map(|_| mixer.next().length_squared()).sum::<f32>()
    };
    let body = Source::Dragon { id, at: DVec3::ZERO, offset: Vec3::ZERO, size: 1.0 };
    let local = Source::Place(DVec3::ZERO);
    let clear = energy(0.0, body);
    assert!(clear > 10.0);
    assert!((0.001..0.05).contains(&(energy(1.0, body) / clear)));
    assert_eq!(energy(0.0, local), energy(1.0, local));
}

#[test]
fn the_mixer_limits_peaks_fades_to_silence_and_wraps() {
    for rate in [44_100, 48_000] {
        let mut mixer = Mixer::new(bank(), rate);
        let mut mix = Mix::default();
        mix.beds[Bed::Glide as usize] = Layer::new(1.2, 0.25, 1.31);
        mixer.set(mix);
        for _ in 0..64 {
            mixer.play(Play { sound: Cue::Land.into(), take: 0, gain: 1.0, rate: 0.96, source: Source::Interface });
        }
        let mut peak = 0.0f32;
        for _ in 0..rate * 12 {
            let out = mixer.next();
            assert!(out.is_finite());
            peak = peak.max(out.abs().max_element());
        }
        assert!((0.92..=0.981).contains(&peak));
        mix.levels.master = 0.0;
        mixer.set(mix);
        for _ in 0..rate / 2 {
            mixer.next();
        }
        assert_eq!(mixer.next(), Vec2::ZERO);
    }
}

type Recording = hound::WavWriter<std::io::BufWriter<std::fs::File>>;

fn capture(name: &str) -> Option<Recording> {
    let path = std::env::var_os(name)?;
    let file = std::fs::File::create_new(path).unwrap();
    let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    Some(hound::WavWriter::new(std::io::BufWriter::new(file), spec).unwrap())
}

fn frame(mixer: &mut Mixer, recording: &mut Option<Recording>) -> f32 {
    let mut peak = 0.0f32;
    for _ in 0..800 {
        let pair = mixer.next();
        assert!(pair.is_finite());
        peak = peak.max(pair.abs().max_element());
        if let Some(writer) = recording.as_mut() {
            for sample in pair.to_array() {
                writer.write_sample((sample * 32767.0).round() as i16).unwrap();
            }
        }
    }
    peak
}

#[test]
fn habitats() {
    let mut game = Game::new(assets()).unwrap();
    let island = &game.scene.island;
    let at = |name| island.place(name).unwrap() + DVec3::Y * 2.0;
    let stream = island
        .info
        .rivers
        .iter()
        .flat_map(|river| &river.line)
        .find_map(|&[x, y, z, _]| {
            let p = Vec3::new(x, y + 1.0, z).as_dvec3();
            (y > 2.0 && island.water(p.x, p.z).is_some_and(|level| (level - island.info.lake.level).abs() > 1.0)).then_some(p)
        })
        .unwrap();
    let forest = island
        .objects()
        .step_by(60)
        .map(|(_, object)| Vec3::from(object.position).as_dvec3() + DVec3::Y * 2.0)
        .find(|&p| game.sounds.trunks.canopy(p) > 0.8)
        .unwrap();
    let mut listen = |eye: DVec3, hour: f32| {
        let camera = Camera { eye, yaw: 0.0, pitch: 0.0, roll: 0.0, view: Camera::VIEW };
        let shown = Snapshot { hour, ..Default::default() };
        let mix = game.sounds.mix(island, &game.weather, &shown, None, camera, true);
        move |bed: Bed| mix.beds[bed as usize].volume.max_element()
    };
    let nest = listen(at("nest"), 11.0);
    assert!(nest(Bed::Cave) > 0.42 && nest(Bed::Wind) < 0.1);
    let day = listen(at("meadow"), 11.0);
    let night = listen(at("meadow"), 0.0);
    assert!(day(Bed::Songbirds) + day(Bed::Thicket) > 0.1 && day(Bed::Crickets) == 0.0);
    assert!(night(Bed::Crickets) > 0.1 && night(Bed::Songbirds) + night(Bed::Thicket) == 0.0);
    let beach = listen(at("beach"), 11.0);
    let lake = listen(at("lake"), 11.0);
    println!("beach surf {} lapping {}, lake surf {} lapping {}", beach(Bed::Surf), beach(Bed::Lake), lake(Bed::Surf), lake(Bed::Lake));
    assert!(beach(Bed::Surf) > 0.2 && beach(Bed::Lake) < 0.01);
    assert!(lake(Bed::Lake) > 0.2 && lake(Bed::Surf) == 0.0);
    assert!(listen(at("lake"), 0.0)(Bed::Reeds) > 0.1 && lake(Bed::Reeds) == 0.0);
    let sea = listen(DVec3::new(0.0, -1.0, 3950.0), 11.0);
    assert!(sea(Bed::Submerged) > 0.5 && sea(Bed::Wind) == 0.0);
    let high = listen(at("summit") + 200.0 * DVec3::Y, 11.0);
    assert!(high(Bed::Wind) > day(Bed::Wind) && high(Bed::Songbirds) == 0.0);
    assert!(listen(forest, 11.0)(Bed::Canopy) > 0.1);
    assert!(listen(stream, 11.0)(Bed::Stream) > 0.42);
    let nest = at("nest");
    assert_eq!(island::obstruction(island, nest + DVec3::Y * 2.0, nest), 0.0);
    assert_eq!(island::obstruction(island, nest + DVec3::Y * 80.0, nest), 1.0);

    // Record a free-camera tour on demand. Each stop gives a habitat time to fade in.
    let mut recording = capture("DRAGON_AMBIENCE_CAPTURE");
    if recording.is_none() {
        return;
    }
    let mut mixer = Mixer::new(bank(), 48_000);
    let levels = ClientDefinitions::read(&assets().join("data")).unwrap().sound_mix;
    let stops = [
        (at("beach"), 10.0),
        (forest, 8.0),
        (stream, 11.0),
        (at("lake"), 0.0),
        (at("meadow"), 1.0),
        (DVec3::new(0.0, -3.0, 3950.0), 12.0),
        (nest, 3.0),
        (at("summit"), 14.0),
    ];
    let mut time = 0.0;
    for (eye, hour) in stops {
        game.sounds.cut(time);
        game.sounds.bird = time + 1.5;
        let camera = Camera { eye, yaw: 0.0, pitch: 0.0, roll: 0.0, view: Camera::VIEW };
        for _ in 0..60 * 8 {
            let shown = Snapshot { hour, time, ..Default::default() };
            let mix = game.sounds.mix(island, &game.weather, &shown, None, camera, true);
            mixer.set(Mix { levels, ..mix });
            for play in game.sounds.events.list.drain(..) {
                mixer.play(play);
            }
            frame(&mut mixer, &mut recording);
            time += TICK;
        }
    }
    recording.unwrap().finalize().unwrap();
}

/// Uses the same simulation, message path, bones, chase camera, sound events and mixer as the client.
/// Set DRAGON_SOUND_CAPTURE to a new WAV path for a listening test. Never needs a GPU or an audio device.
#[test]
fn island_flight() {
    let mut game = Game::new(assets()).unwrap();
    let mut mixer = Mixer::new(bank(), 48_000);
    let mut recording = capture("DRAGON_SOUND_CAPTURE");
    let levels = if recording.is_some() { ClientDefinitions::read(&assets().join("data")).unwrap().sound_mix } else { PLAIN };
    let out = game.scene.island.info.cave.out;
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, out.x.atan2(-out.z));
    let mut count = [0; Cue::ALL.len()];
    let mut last = [usize::MAX; Cue::ALL.len()];
    let mut peak = 0.0f32;
    let mut mode = Mode::Ground;
    let mut air = 0.0f32;
    let mut water = 0.0f32;
    let mut jaw = 0.0f32;
    for i in 0..72 * 60 {
        let sec = i / 60;
        if i % 60 == 0 {
            match sec {
                0 => {
                    game.send(Command::SetMass(ADULT));
                    game.send(Command::Move(game.scene.island.place("plateau").unwrap() + DVec3::Y));
                    game.send(Command::SetHour(9.0));
                }
                1 | 2 | 59 => game.call(),
                20 => game.send(Command::Move(DVec3::new(0.0, 560.0, 3900.0))),
                27 => game.send(Command::Move(DVec3::new(1025.0, f64::from(game.scene.island.height(1025.0, 638.0)) + 26.0, 638.0))),
                40 => game.send(Command::Move(DVec3::new(0.0, 15.0, 3900.0))),
                57 => {
                    game.send(Command::SetMass(HATCHLING));
                    game.send(Command::Move(game.scene.island.place("nest").unwrap() + DVec3::Y));
                    game.send(Command::SetHour(0.0));
                }
                64 => {
                    game.send(Command::Move(game.scene.island.place("meadow").unwrap() + DVec3::Y));
                    game.send(Command::SetStyle(Style::Reflexes));
                }
                _ => {}
            }
        }
        let mut steer = Steer { aim: out, ..Default::default() };
        match sec {
            6..=16 | 66..=71 => {
                steer.walk = out;
                steer.ahead = 1.0;
                steer.burst = sec >= 8;
                steer.up = f32::from((10..17).contains(&sec) || sec >= 69);
            }
            21..=26 => steer.aim = out.with_y(-1.4),
            27..=36 | 40..=46 => steer.up = -1.0,
            47..=56 => {
                steer.walk = out;
                steer.ahead = 1.0;
                steer.up = f32::from(sec >= 53);
            }
            _ => {}
        }
        game.steer(steer);
        let shown = game.pass(TICK);
        let me = game.me(&shown).unwrap();
        game.dragons(TICK as f32, &shown);
        let camera = eye.look(&Followed::new(Some(me)), &game.scene.island, TICK);
        let mut mix = game.sounds.mix(&game.scene.island, &game.weather, &shown, Some(me), camera, false);
        mix.levels = levels;
        mixer.set(mix);
        if me.pose.mode != mode {
            println!("{:.2}s {mode:?} to {:?} ({:.1} m/s)", shown.time, me.pose.mode, me.velocity.length());
            mode = me.pose.mode;
        }
        air = air.max(mix.beds[Bed::Dive as usize].volume.x);
        water = water.max(mix.beds[Bed::Wake as usize].volume.x);
        jaw = jaw.max(game.sounds.mouth(me.id, shown.time));
        for play in game.sounds.events.list.drain(..) {
            let Sound::Cue(cue) = play.sound else { continue };
            let k = cue as usize;
            if cue.files().1 > 1 {
                assert_ne!(last[k], play.take);
            }
            last[k] = play.take;
            count[k] += 1;
            if recording.is_some() {
                println!("{:.2} {:?} {} {:.2}x {:.2}", shown.time, play.sound, play.take + 1, play.rate, play.gain);
            }
            mixer.play(play);
        }
        peak = peak.max(frame(&mut mixer, &mut recording));
    }
    if let Some(writer) = recording {
        writer.finalize().unwrap();
    } else {
        assert!(peak > 0.2);
    }
    for &cue in Cue::ALL {
        if count[cue as usize] != 0 {
            println!("{cue:?} {}", count[cue as usize]);
        }
    }
    println!("peak {peak:.3}, dive {air:.3}, wake {water:.3}");
    assert_eq!(count[Cue::Roar as usize], 1, "there is a pause between calls");
    assert_eq!(count[Cue::Young as usize], 1);
    assert!(jaw > 0.99 && peak < 0.99);
    assert!(air > 0.2 && water > 0.09);
    for cue in [Cue::Leap, Cue::Open, Cue::Stroke, Cue::Recover, Cue::Land, Cue::Fold, Cue::Splash, Cue::Paddle, Cue::Release, Cue::Breathe]
    {
        assert!(count[cue as usize] > 0, "missing {cue:?}");
    }
    assert!(count[Cue::Stroke as usize] >= 4);
    assert!(count[Cue::Paddle as usize] >= 4);
}

/// Listen from beside a lamb as the dragon arrives and breathes fire.
#[test]
fn pasture_sound_check() {
    let Some(writer) = capture("DRAGON_PASTURE_CAPTURE") else { return };
    let mut game = Game::new(assets()).unwrap();
    game.send(Command::SetMass(ADULT));
    game.send(Command::SetHour(9.0));
    let start = game.pass(TICK);
    let meadow = game.scene.island.place("meadow").unwrap();
    let p = start
        .animals
        .iter()
        .filter(|s| s.form == defs::FormName::Young)
        .min_by(|a, b| a.position.distance_squared(meadow).total_cmp(&b.position.distance_squared(meadow)))
        .expect("a herd with young ones")
        .position;
    let mut mixer = Mixer::new(bank(), 48_000);
    let mut recording = Some(writer);
    let levels = ClientDefinitions::read(&assets().join("data")).unwrap().sound_mix;
    let mut peak = 0.0f32;
    for tick in 0..960 {
        match tick {
            300 => game.send(Command::Move(p + DVec3::new(1.0, 4.0, 6.0))),
            485 => game.breathe(true),
            665 => game.breathe(false),
            _ => {}
        }
        game.steer(Steer { aim: Vec3::new(0.3, -0.45, -1.0), ..Default::default() });
        let shown = game.pass(TICK);
        let drawn = game.dragons(TICK as f32, &shown);
        let me = game.me(&shown).unwrap();
        let fires = game.fires(&shown, &drawn);
        let camera = Camera { eye: p + DVec3::new(2.0, 2.4, 1.0), yaw: 0.0, pitch: 0.0, roll: 0.0, view: Camera::VIEW };
        game.animals(TICK as f32, &shown, &drawn, camera.eye);
        let mut mix = game.sounds.mix(&game.scene.island, &game.weather, &shown, Some(me), camera, true);
        mix.fire(&shown, &fires);
        mixer.set(Mix { levels, ..mix });
        for play in game.sounds.events.list.drain(..) {
            if play.sound != Cue::Hoof {
                println!("{:.2} {:?}", shown.time, play.sound);
            }
            mixer.play(play);
        }
        peak = peak.max(frame(&mut mixer, &mut recording));
    }
    assert!(peak < 0.99);
    recording.unwrap().finalize().unwrap();
}
