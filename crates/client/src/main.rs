//! The game program: the window, input, the camera, and what is shown.

mod abilities;
mod arrow;
mod duel;
mod eye;
mod game;
mod health;
mod hints;
mod hotbar;
mod keys;
mod link;
mod marks;
mod pools;
mod sound;
mod symbols;
mod throw;

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec3, Vec3};
use protocol::{Command, Mode, Steer, Style};
use render::{Frame, Line, Quality, Renderer};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use arrow::{Arrow, Target};
use duel::Duel;
use eye::{Eye, Followed};
use game::Game;
use hints::Hints;
use hotbar::Hotbar;
use keys::{Ability, Button, Dodge, Held, Moves, Tap, Wish};
use marks::Marks;
use pools::Pools;
use sound::{Audio, Cue};
use throw::{Aim, Sees};

fn main() -> Result<(), Box<dyn Error>> {
    println!("Loading the island...");
    let assets = assets().ok_or("the large assets are missing. Get them with: cargo run --release -p tools -- fetch")?;
    let behind = world::packs::behind(&assets);
    if !behind.is_empty() {
        println!("These assets belong to another version of the game: {}.", behind.join(", "));
        println!("Get the right ones with: cargo run --release -p tools -- fetch");
    }
    let game = Game::new(&assets)?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { assets, waiting: Some(game), playing: None, error: None };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// The folder `assets` here or next to the program, or in a folder around them.
fn assets() -> Option<PathBuf> {
    let starts = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    let mut folders = starts.iter().flatten().flat_map(|start| start.ancestors()).map(|folder| folder.join("assets"));
    folders.find(|folder| folder.join("island/island.ron").is_file())
}

struct App {
    assets: PathBuf,
    waiting: Option<Game>,
    playing: Option<Playing>,
    error: Option<Box<dyn Error>>,
}

struct Playing {
    window: Arc<Window>,
    renderer: Renderer,
    game: Game,
    audio: Audio,
    eye: Eye,
    held: Held,
    /// Which move is in each slot of the bar.
    moves: Moves,
    tap: Tap,
    dodge: Dodge,
    /// Whether the key for a ball of fire is down.
    charges: bool,
    /// Where that goes.
    aim: Aim,
    hints: Hints,
    hotbar: Hotbar,
    cursor: Option<[f32; 2]>,
    duel: Duel,
    arrow: Arrow,
    marks: Marks,
    pools: Pools,
    quality: Quality,
    looking: bool,
    /// Whether the dragon was in the air in the last picture.
    flies: bool,
    /// Whether it had a sheep in its claws or jaws then.
    carries: bool,
    help: bool,
    numbers: bool,
    waits: bool,
    /// Something to tell, and until when.
    note: Option<(String, Instant)>,
    last: Instant,
    /// Seconds of a frame, averaged.
    pace: f64,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(game) = self.waiting.take() else { return };
        match Playing::new(event_loop, &self.assets, game) {
            Ok(playing) => self.playing = Some(playing),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(playing) = &mut self.playing else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => playing.renderer.resize([size.width, size.height]),
            WindowEvent::CursorMoved { position, .. } if !playing.looking => {
                playing.cursor = Some([position.x as f32, position.y as f32]);
            }
            WindowEvent::CursorLeft { .. } => playing.cursor = None,
            WindowEvent::Focused(focused) => {
                playing.audio.focus(focused);
                if !focused {
                    playing.held.clear();
                    playing.eye.look_around(false);
                    playing.let_go();
                    playing.look(false);
                }
            }
            // The first click only takes the pointer.
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if !playing.looking => {
                playing.look(true);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                if playing.looking || !down {
                    playing.slot(Button::Mouse(button), down);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => playing.eye.wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => y.into(),
                MouseScrollDelta::PixelDelta(at) => at.y / 60.0,
            }),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else { return };
                let down = event.state == ElementState::Pressed;
                playing.held.set(key, down);
                if event.repeat {
                    return;
                }
                match key {
                    keys::USE => playing.uses(down),
                    keys::LOOK => playing.eye.look_around(down),
                    _ if playing.slot(Button::Key(key), down) => {}
                    _ if down => playing.press(key),
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => playing.frame(),
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(playing), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.playing, event)
            && playing.looking
        {
            playing.eye.turn(x, y);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(playing) = &self.playing {
            playing.window.request_redraw();
        }
    }
}

impl Playing {
    fn new(event_loop: &ActiveEventLoop, assets: &std::path::Path, game: Game) -> Result<Self, Box<dyn Error>> {
        let about = Window::default_attributes().with_title("DragonMMO").with_inner_size(PhysicalSize::new(1600, 900));
        let window = Arc::new(event_loop.create_window(about)?);
        let size = window.inner_size();
        let quality = Quality::High;
        let renderer = Renderer::for_window(window.clone(), [size.width, size.height], assets, &game.scene, quality.into())?;
        let audio = Audio::new(assets, game::data_folder().ok());
        println!("Ready on {}", renderer.card());
        let out = game.scene.island.info.cave.out;
        Ok(Self {
            window,
            renderer,
            game,
            audio,
            eye: Eye::new(out.x.atan2(-out.z)),
            held: Held::default(),
            moves: keys::MOVES,
            tap: Tap::default(),
            dodge: Dodge::default(),
            charges: false,
            aim: Aim::default(),
            hints: Hints::default(),
            hotbar: Hotbar::default(),
            cursor: None,
            duel: Duel::default(),
            arrow: Arrow::default(),
            marks: Marks::default(),
            pools: Pools::default(),
            quality,
            looking: false,
            flies: false,
            carries: false,
            help: false,
            numbers: false,
            waits: true,
            note: None,
            last: Instant::now(),
            pace: 1.0 / 60.0,
        })
    }

    fn look(&mut self, on: bool) {
        if on {
            let locked = self.window.set_cursor_grab(CursorGrabMode::Locked);
            // Not every system can hold the pointer still.
            if locked.or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined)).is_err() {
                return;
            }
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!on);
        self.cursor = None;
        self.looking = on;
    }

    fn say(&mut self, note: impl Into<String>) {
        self.note = Some((note.into(), Instant::now() + std::time::Duration::from_secs(6)));
    }

    /// The key of a slot goes down or up. Says whether there is such a slot.
    fn slot(&mut self, button: Button, down: bool) -> bool {
        let Some(slot) = keys::slot(button) else { return false };
        if let Some(ability) = self.moves[slot] {
            self.does(ability, down);
        }
        true
    }

    fn does(&mut self, ability: Ability, down: bool) {
        // The free camera has other uses for these, but one can look at the fire from everywhere.
        let away = self.eye.free.is_some() && matches!(ability, Ability::Bite | Ability::Dodge);
        let down = down && !away;
        match ability {
            Ability::Bite => self.game.bite(down),
            Ability::Fire => self.game.breathe(down),
            Ability::Fireball => self.charges = down,
            Ability::Dodge if down && self.flies => self.dodge.press(),
            Ability::Roar if down => self.game.call(),
            _ => {}
        }
    }

    /// The key for what is in the world goes down or up.
    fn uses(&mut self, down: bool) {
        let wish = self.tap.press(down && self.eye.free.is_none(), self.carries);
        self.wishes(wish);
    }

    fn wishes(&mut self, wish: Option<Wish>) {
        match wish {
            Some(Wish::Hunt(on)) => self.game.hunt(on),
            Some(Wish::Drop) => self.game.send(Command::Drop),
            None => {}
        }
    }

    /// Lets go of all keys of the dragon.
    fn let_go(&mut self) {
        for ability in self.moves.into_iter().flatten() {
            self.does(ability, false);
        }
        self.tap.clear();
        self.game.hunt(false);
    }

    fn press(&mut self, key: KeyCode) {
        match key {
            KeyCode::Escape => {
                self.let_go();
                self.look(false);
            }
            KeyCode::KeyO => {
                self.game.duel();
                self.game.sounds.toggle(true);
                self.duel.call(true, self.game.caved());
            }
            KeyCode::KeyL => {
                if self.game.part() {
                    self.game.sounds.toggle(false);
                    self.duel.call(false, false);
                }
            }
            KeyCode::KeyM | KeyCode::Minus | KeyCode::Equal | KeyCode::NumpadAdd | KeyCode::NumpadSubtract => {
                let change = match key {
                    KeyCode::KeyM => 0,
                    KeyCode::Minus | KeyCode::NumpadSubtract => -5,
                    _ => 5,
                };
                let note = self.audio.adjust(change);
                self.game.sounds.toggle(change >= 0);
                self.say(note);
            }
            KeyCode::KeyP => {
                self.eye.free = match self.eye.free {
                    Some(_) => None,
                    None => Some(self.camera_place()),
                };
                self.game.sounds.toggle(self.eye.free.is_some());
            }
            KeyCode::KeyT | KeyCode::KeyG => {
                let shown = self.game.pass(0.0);
                let step = if key == KeyCode::KeyT { 1.0 } else { -1.0 };
                self.game.send(Command::SetHour((shown.hour + step).rem_euclid(24.0)));
                self.game.sounds.toggle(step > 0.0);
            }
            KeyCode::BracketLeft | KeyCode::BracketRight => {
                let shown = self.game.pass(0.0);
                let Some(mass) = self.game.me(&shown).map(|dragon| dragon.mass) else { return };
                let mut ages = keys::AGES.into_iter();
                let next =
                    if key == KeyCode::BracketRight { ages.find(|&age| age > mass * 1.01) } else { ages.rfind(|&age| age < mass * 0.99) };
                if let Some(mass) = next {
                    self.game.send(Command::SetMass(mass));
                    self.game.sounds.toggle(key == KeyCode::BracketRight);
                    self.say(format!("{mass:.0} kg"));
                }
            }
            KeyCode::F8 => {
                self.game.send(Command::SetLook(None));
                self.game.sounds.toggle(true);
            }
            KeyCode::F1 => {
                self.help = !self.help;
                self.game.sounds.toggle(self.help);
            }
            KeyCode::F2 => {
                self.quality = match self.quality {
                    Quality::Low => Quality::Medium,
                    Quality::Medium => Quality::High,
                    Quality::High => Quality::Low,
                };
                self.renderer.change(self.quality.into());
                self.game.sounds.ui(Cue::On);
            }
            KeyCode::F3 => {
                self.numbers = !self.numbers;
                self.game.sounds.toggle(self.numbers);
            }
            KeyCode::F4 => {
                self.game.link.carry = self.game.link.carry.next();
                self.game.sounds.ui(Cue::On);
                self.say(format!("Messages travel through {}", self.game.link.carry.name()));
            }
            KeyCode::F5 => {
                let numbers = self.game.reload().map_err(|error| error.to_string());
                let levels = self.audio.reload(&self.game.assets);
                let read = numbers.and_then(|()| self.renderer.reload()).and(levels.map_err(|error| error.to_string()));
                self.game.sounds.ui(if read.is_ok() { Cue::On } else { Cue::Error });
                self.say(read.err().unwrap_or("Reloaded shaders, data and sound levels".into()));
            }
            KeyCode::F6 => {
                let saved = self.game.save();
                self.game.sounds.ui(if saved.is_ok() { Cue::Saved } else { Cue::Error });
                self.say(saved.map_or_else(|error| format!("Not saved: {error}"), |path| format!("Saved to {}", path.display())));
            }
            KeyCode::F7 => {
                let shown = self.game.pass(0.0);
                let Some(style) = self.game.me(&shown).map(|dragon| dragon.style) else { return };
                let (style, text) = match style {
                    Style::Reflexes => (Style::Poses, "Flies on key poses"),
                    Style::Poses => (Style::Reflexes, "Flies on trained reflexes"),
                };
                self.game.send(Command::SetStyle(style));
                self.game.sounds.ui(Cue::On);
                self.say(text);
            }
            KeyCode::F9 => {
                let loaded = self.game.load();
                self.game.sounds.ui(if loaded.is_ok() { Cue::Loaded } else { Cue::Error });
                self.renderer.cut();
                self.say(loaded.map_or_else(|error| format!("Not loaded: {error}"), |()| "Loaded".into()));
            }
            KeyCode::F11 => {
                let whole = self.window.fullscreen().is_some();
                self.window.set_fullscreen((!whole).then_some(Fullscreen::Borderless(None)));
                self.game.sounds.toggle(!whole);
            }
            KeyCode::KeyV => {
                self.waits = !self.waits;
                self.renderer.wait_for_screen(self.waits);
                self.game.sounds.toggle(self.waits);
            }
            _ => {}
        }
    }

    fn camera_place(&mut self) -> DVec3 {
        let shown = self.game.pass(0.0);
        self.eye.look(&Followed::new(self.game.me(&shown)), &self.game.scene.island, 0.0).eye
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let seconds = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.pace += (seconds - self.pace) * 0.05;

        let wish = self.held.wish();
        let fast = self.held.fast();
        if self.eye.free.is_some() {
            self.eye.fly(wish, fast, seconds.min(0.1));
            self.game.wait(self.eye.aim(0.0).with_y(0.0));
        } else if !self.looking && wish == Vec3::ZERO {
            // The player is somewhere else, and nobody would see the next cliff.
            self.game.wait(self.eye.aim(0.0));
        } else {
            let share = if self.held.slow() && !self.flies { 0.4 } else { 1.0 };
            self.game.steer(Steer {
                aim: self.eye.aim(0.0),
                walk: self.eye.walk(wish) * share,
                ahead: wish.z * share,
                up: wish.y,
                burst: fast && wish != Vec3::ZERO,
            });
        }
        if let Some([right, up]) = self.dodge.follow(&self.held, seconds as f32) {
            self.game.send(Command::Snap(self.eye.walk(Vec3::X) * right + Vec3::Y * up));
            self.duel.dodges();
        }
        let held_on = self.tap.follow(self.carries, seconds as f32);
        self.wishes(held_on);
        // The ball goes to where the ring was in the last picture, because that is what the player saw.
        self.game.hurl(self.aim.place().filter(|_| self.charges));
        let shown = self.game.pass(seconds);
        let mut dragons = self.game.dragons(seconds as f32, &shown);
        let me = self.game.me(&shown);
        self.flies = me.is_some_and(|dragon| dragon.pose.mode == Mode::Air);
        // In the air the player flies where they look, so nobody else may turn the camera.
        let prey = me.filter(|me| me.hunts && !self.flies).and_then(|me| shown.sheep.iter().find(|sheep| Some(sheep.id) == me.prey));
        let followed = Followed::new(me);
        let foe = Duel::foe(me, &shown);
        self.duel.follow(me, foe, seconds as f32);
        self.eye.watch(foe.map(|foe| foe.pose.position), self.duel.shake);
        self.eye.wrestle(me, &shown, seconds as f32);
        self.game.felt.drain(..).for_each(|felt| self.eye.feel(felt.way, felt.hard));
        self.eye.follow(prey.map(|sheep| sheep.middle()), &followed, seconds as f32);
        let held = me.and_then(|me| shown.sheep.iter().find_map(|sheep| sheep.held_by(me.id)));
        self.carries = held.is_some();
        self.eye.glance(held, &followed, seconds as f32);
        self.hints.follow(me, &shown, self.game.hunts(), seconds as f32);
        let voice = me.map_or(1.0, |me| self.game.sounds.voice(me.id, shown.time));
        let camera = self.eye.look(&followed, &self.game.scene.island, seconds);
        if self.eye.free.is_some() {
            self.aim.free(me);
        } else {
            let (over, land, rules) = (self.eye.over(), &self.game.land, &self.game.hurling);
            let sees = me.filter(|_| self.charges).map(|me| Sees { camera: &camera, over, me, shown: &shown, land, rules });
            self.aim.follow(sees, seconds as f32);
        }
        let target = Target::new(me, foe);
        let size = self.window.inner_size();
        let [width, height] = [size.width, size.height].map(|side| side.max(1) as f32);
        self.arrow.follow(&camera, width / height, target, seconds as f32);
        let near = target.is_some_and(|target| target.far < 40.0);
        let dodge = keys::key_of(&self.moves, Ability::Dodge);
        self.duel.hint(self.arrow.lost(), foe.is_some() && self.eye.looks_around(), near && self.flies, dodge);
        let clinch = me.and_then(|me| me.fight.clinch);
        self.duel.wrestles(clinch, dodge, keys::key_of(&self.moves, Ability::Bite));
        dragons.extend(self.game.family(seconds as f32, camera.eye));
        let fires = self.game.fires(&shown, &dragons);
        self.game.throws(&shown, &dragons);
        self.game.blaze(&shown, &dragons);
        let [sheep, deer] = self.game.sheep(seconds as f32, &shown, &dragons, camera.eye);
        let trout = self.game.trout(seconds as f32, &shown, camera.eye);
        self.audio.listen(&mut self.game, &shown, camera, self.eye.free.is_some(), &fires);
        // The free camera is for looking at the island.
        let steers = self.game.me(&shown).filter(|_| self.eye.free.is_none());
        let island = &self.game.scene.island;
        self.marks.follow(steers, &shown, &camera, width / height, |at| island.hides(camera.eye, at), seconds as f32);
        self.pools.follow(steers, |at| island.hides(camera.eye, at), seconds as f32);
        let (mut signs, mut text) = self.marks.draw(&camera, [width, height]);
        self.pools.draw(&camera, [width, height], &mut signs, &mut text);
        signs.extend(self.aim.draw(&camera, [width, height]));
        let states = steers.map(|me| (me, abilities::states(me, &shown, &self.moves, held, voice)));
        self.hotbar.follow(states.as_ref(), seconds as f32);
        self.hotbar.draw([width, height], states.as_ref(), self.cursor);
        let arrow = self.arrow.draw([width, height]);
        signs.extend(self.hotbar.signs.drain(..).chain(arrow.0));
        let tiles = [&self.hotbar.tiles[..], &arrow.1].concat();
        text.append(&mut self.hotbar.lines);
        text.extend(self.text(&shown));
        self.renderer.rings(&self.game.rings);
        self.renderer.dust(&self.game.dust);
        self.renderer.balls(&self.game.balls);
        self.renderer.blazes(&self.game.blazes);
        self.window.pre_present_notify();
        let frame = Frame {
            camera,
            hour: shown.hour,
            time: shown.time,
            weather: &self.game.weather,
            dragons: &dragons,
            sheep: &sheep,
            deer: &deer,
            trout: &trout,
            fires: &fires,
            burns: Some(&self.game.burns),
            signs: &signs,
            text: &text,
        };
        self.renderer.draw_with_tiles(&frame, &tiles);
    }

    fn text(&self, shown: &protocol::Snapshot) -> Vec<Line> {
        const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
        const GREEN: [f32; 4] = [0.65, 1.0, 0.7, 0.95];
        let least = self.window.scale_factor() as f32 * 13.0;
        let size = (self.window.inner_size().height as f32 / 68.0).max(least).round();
        let mut lines = Vec::new();
        let mut row = 0.0;
        let mut add = |text: String, color: [f32; 4]| {
            lines.push(Line { at: [size, size * (0.8 + row * 1.3)], size, color, middle: false, moves: false, text });
            row += 1.0;
        };
        if let Some((note, until)) = &self.note
            && *until > Instant::now()
        {
            for line in note.lines().take(20) {
                add(line.into(), [1.0, 0.85, 0.4, 1.0]);
            }
        }
        if self.numbers {
            add(format!("{:.0} fps, {:.1} ms", 1.0 / self.pace, self.pace * 1000.0), WHITE);
            let times = self.renderer.times();
            add(format!("{:.2} ms on the card, {:?}", times.iter().map(|time| time.1).sum::<f32>(), self.quality), WHITE);
            for (name, time) in times {
                add(format!("{time:\u{2007}>5.2}  {name}"), GREEN);
            }
            add(format!("{:\u{2007}>5.2}  simulation tick", self.game.tick_time), GREEN);
            add(format!("{:02}:{:02}", shown.hour as u32, (shown.hour.fract() * 60.0) as u32), WHITE);
            add(self.audio.status(), WHITE);
            if let Some(dragon) = self.game.me(shown) {
                let p = dragon.pose.position;
                add(format!("{:.0} kg, {:.0} m high at {:.0}, {:.0}", dragon.mass, p.y, p.x, p.z), WHITE);
                add(format!("{:.0} m/s, {:+.1} up", dragon.velocity.length(), dragon.velocity.y), WHITE);
                let [stamina, fire, fed, water] = [dragon.reserve, dragon.fuel, dragon.fed, dragon.water].map(|share| share * 100.0);
                add(format!("stamina {stamina:.0}%, fire {fire:.0}%, food {fed:.0}%, water {water:.0}%"), WHITE);
                if let Some(foe) = Duel::foe(Some(dragon), shown) {
                    let far = foe.pose.position.distance(p);
                    let [own, other] = [dragon, foe].map(|dragon| dragon.fight.life * 100.0);
                    add(format!("life {own:.0}%, opponent {other:.0}%, {far:.0} m away"), WHITE);
                }
            }
        }
        if self.help {
            add(String::new(), WHITE);
            for line in keys::help(&self.moves) {
                add(line, WHITE);
            }
        }
        let size = self.window.inner_size();
        if self.eye.free.is_none() {
            lines.extend(self.hints.lines([size.width as f32, size.height as f32], self.hotbar.top));
            lines.extend(self.duel.lines([size.width as f32, size.height as f32], self.hotbar.top));
        }
        lines
    }
}
