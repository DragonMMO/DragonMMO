//! The game program: the window, input, the camera, and what is shown.

#[cfg(feature = "developer")]
mod developer;
mod eye;
mod game;
mod hints;
mod hotbar;
mod keys;
mod link;
mod marks;
mod sound;
mod symbols;
mod tuning;

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec3, Vec3};
use protocol::{Command, Mode, Steer};
use render::{Frame, Line, Quality, Renderer};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use eye::{Eye, Followed};
use game::Game;
use hints::Hints;
use keys::{Held, Keys};
use marks::Marks;
use sound::{Audio, Cue};
use tuning::Action;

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
    keys: Arc<Keys>,
    held: Held,
    hints: Hints,
    hotbar: hotbar::Hotbar,
    cursor: Option<[f32; 2]>,
    marks: Marks,
    quality: Quality,
    looking: bool,
    /// Whether the dragon was in the air in the last picture.
    flies: bool,
    help: bool,
    numbers: bool,
    #[cfg(feature = "developer")]
    panel: developer::tune::Panel,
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
                    playing.game.breathe(false);
                    playing.game.hunt(false);
                    playing.look(false);
                }
            }
            // The first click only takes the pointer.
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if !playing.looking => {
                playing.look(true);
            }
            WindowEvent::MouseInput { state, button, .. } => match playing.keys.of_button(button) {
                Some(Action::Breathe) => playing.game.breathe(state == ElementState::Pressed),
                Some(Action::LookAround) => playing.eye.look_around(state == ElementState::Pressed),
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => playing.eye.wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => y.into(),
                MouseScrollDelta::PixelDelta(at) => at.y / 60.0,
            }),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else { return };
                let down = event.state == ElementState::Pressed;
                playing.held.set(key, down);
                if playing.keys.of(key).any(|(action, _)| action == Action::Hunt) {
                    playing.game.hunt(down && playing.eye.free.is_none());
                }
                if down && !event.repeat {
                    playing.press(key);
                } else if down {
                    playing.repeat(key);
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
        let audio = Audio::new(assets, game.defs.sound_mix, game::data_folder().ok());
        println!("Ready on {}", renderer.card());
        let out = game.scene.island.info.cave.out;
        let keys = Arc::new(Keys::new(&game.defs));
        Ok(Self {
            window,
            renderer,
            audio,
            eye: Eye::new(game.defs.camera_feel, game.numbers.aiming, out.x.atan2(-out.z)),
            held: Held::new(keys.clone()),
            keys,
            hints: Hints::new(&game.defs, &game.numbers),
            hotbar: hotbar::Hotbar::new(&game.defs),
            cursor: None,
            marks: Marks::new(game.defs.flock_mark),
            quality,
            looking: false,
            flies: false,
            help: false,
            numbers: false,
            #[cfg(feature = "developer")]
            panel: developer::tune::Panel::new(&game.numbers, &game.defs),
            waits: true,
            note: None,
            last: Instant::now(),
            pace: 1.0 / 60.0,
            game,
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

    fn press(&mut self, key: KeyCode) {
        let keys = self.keys.clone();
        for (action, place) in keys.of(key) {
            self.act(action);
            #[cfg(feature = "developer")]
            self.develop(action, place);
            #[cfg(not(feature = "developer"))]
            let _ = place;
        }
    }

    /// A key that stays down only counts again in the tune panel.
    fn repeat(&mut self, key: KeyCode) {
        #[cfg(feature = "developer")]
        for (action, _) in self.keys.clone().of(key) {
            if matches!(action, Action::TuneLess | Action::TuneMore | Action::TuneUp | Action::TuneDown) {
                self.turn_knob(action);
            }
        }
        #[cfg(not(feature = "developer"))]
        let _ = key;
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Release => {
                self.game.breathe(false);
                self.game.hunt(false);
                self.look(false);
            }
            Action::Call => self.game.call(),
            Action::Drop => self.game.send(Command::Drop),
            Action::Mute | Action::Quieter | Action::Louder => {
                let change = match action {
                    Action::Mute => 0,
                    Action::Quieter => -5,
                    _ => 5,
                };
                let note = self.audio.adjust(change);
                self.game.sounds.toggle(change >= 0);
                self.say(note);
            }
            Action::FreeCamera => {
                self.eye.free = match self.eye.free {
                    Some(_) => None,
                    None => Some(self.camera_place()),
                };
                self.game.sounds.toggle(self.eye.free.is_some());
            }
            Action::Help => {
                self.help = !self.help;
                self.game.sounds.toggle(self.help);
            }
            Action::Quality => {
                self.quality = match self.quality {
                    Quality::Low => Quality::Medium,
                    Quality::Medium => Quality::High,
                    Quality::High => Quality::Low,
                };
                self.renderer.change(self.quality.into());
                self.game.sounds.ui(Cue::On);
            }
            Action::Save => {
                let saved = self.game.save();
                self.game.sounds.ui(if saved.is_ok() { Cue::Saved } else { Cue::Error });
                self.say(saved.map_or_else(|error| format!("Not saved: {error}"), |path| format!("Saved to {}", path.display())));
            }
            Action::Load => {
                let loaded = self.game.load();
                self.game.sounds.ui(if loaded.is_ok() { Cue::Loaded } else { Cue::Error });
                self.renderer.cut();
                self.say(loaded.map_or_else(|error| format!("Not loaded: {error}"), |()| "Loaded".into()));
            }
            Action::FullScreen => {
                let whole = self.window.fullscreen().is_some();
                self.window.set_fullscreen((!whole).then_some(Fullscreen::Borderless(None)));
                self.game.sounds.toggle(!whole);
            }
            Action::WaitForScreen => {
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
            self.game.steer(Steer { aim: self.eye.aim(0.0).with_y(0.0), ..Default::default() });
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
        let shown = self.game.pass(seconds);
        let mut dragons = self.game.dragons(seconds as f32, &shown);
        let me = self.game.me(&shown);
        self.flies = me.is_some_and(|dragon| dragon.pose.mode == Mode::Air);
        // In the air the player flies where they look, so nobody else may turn the camera.
        let prey = me.filter(|me| me.hunts && !self.flies).and_then(|me| shown.sheep.iter().find(|sheep| Some(sheep.id) == me.prey));
        let followed = Followed::new(me);
        self.eye.follow(prey.map(|sheep| sheep.middle()), &followed, seconds as f32);
        let held = me.and_then(|me| shown.sheep.iter().find_map(|sheep| sheep.held_by(me.id)));
        self.eye.glance(held, &followed, seconds as f32);
        self.hints.follow(me, &shown, self.game.hunts(), seconds as f32);
        let camera = self.eye.look(&followed, &self.game.scene.island, seconds);
        dragons.extend(self.game.family(seconds as f32, camera.eye));
        let fires = self.game.fires(&shown, &dragons);
        let sheep = self.game.sheep(seconds as f32, &shown, &dragons, camera.eye);
        self.audio.listen(&mut self.game, &shown, camera, self.eye.free.is_some(), &fires);
        // The free camera is for looking at the island.
        let size = self.window.inner_size();
        let [width, height] = [size.width, size.height].map(|side| side.max(1) as f32);
        let steers = self.game.me(&shown).filter(|_| self.eye.free.is_none());
        let island = &self.game.scene.island;
        self.marks.follow(steers, &shown, &camera, width / height, |at| island.hides(camera.eye, at), seconds as f32);
        let (mut signs, mut words) = self.marks.draw(&camera, [width, height]);
        self.hotbar.draw([width, height], steers, &self.held, self.cursor, held.is_some());
        signs.append(&mut self.hotbar.signs);
        words.append(&mut self.hotbar.lines);
        words.extend(self.text(&shown));
        #[cfg_attr(not(feature = "developer"), allow(unused_mut))]
        let mut tiles = self.hotbar.tiles.clone();
        #[cfg(feature = "developer")]
        if self.panel.open {
            let (plates, lines) = self.panel.draw(&self.game.numbers, &self.game.defs, [width, height]);
            tiles.extend(plates);
            words.extend(lines);
        }
        self.window.pre_present_notify();
        let frame = Frame {
            camera,
            hour: shown.hour,
            time: shown.time,
            weather: &self.game.weather,
            dragons: &dragons,
            sheep: &sheep,
            fires: &fires,
            burns: Some(&self.game.burns),
            signs: &signs,
            text: &words,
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
            }
        }
        if self.help {
            add(String::new(), WHITE);
            for line in self.keys.help() {
                add(line, WHITE);
            }
        }
        let size = self.window.inner_size();
        if self.eye.free.is_none() {
            lines.extend(self.hints.lines([size.width as f32, size.height as f32], self.hotbar.top));
        }
        lines
    }
}
