//! The crowd in a window, to look at. Everybody flies as in the measurements, and it goes on until the window
//! closes.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use dragon_core::TICK;
use glam::DVec3;
use protocol::{Command, Snapshot};
use render::{Camera, Frame, Line, Quality, Renderer};
use sim::Land;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::eye::{Eye, Followed};
use crate::game::{self, Game};
use crate::keys::{Held, Keys};
use crate::sound::Audio;
use crate::{DRAWN, Scene, View, behind, orders};

const HELP: &[&str] = &[
    "Click\tlook around with the mouse, Esc to stop",
    "B\tbehind one dragon, or behind all",
    "F\tfree camera with W A S D, Space and C, with Shift fast",
    "R\tagain, with a forest that has not burned",
    "T, G\tan hour later, earlier",
    "F2\tLow, Medium, High",
    "V\twait for the screen, or as fast as it can",
    "F1, F11\tthis help, whole screen",
];

pub struct Wish<'a> {
    pub assets: &'a Path,
    pub land: &'a Land,
    pub count: usize,
    pub quality: Quality,
    pub view: View,
}

pub fn open(wish: Wish) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { wish, open: None, error: None };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// The game with all its players.
struct Crowd {
    game: Game,
    /// How many ticks have passed.
    tick: usize,
}

impl Crowd {
    fn new(wish: &Wish) -> Result<Self, Box<dyn Error>> {
        let mut crowd = Self { game: Game::with_luck(wish.assets, 0)?, tick: 0 };
        crowd.say(wish, None);
        // At first they only turn around and find their places.
        while crowd.tick < DRAWN {
            let shown = crowd.pass(wish, TICK);
            crowd.game.dragons(TICK as f32, &shown);
        }
        Ok(crowd)
    }

    fn say(&mut self, wish: &Wish, now: Option<&Snapshot>) {
        orders(wish.land, now, self.tick, wish.count, Scene::Forest).into_iter().for_each(|order| self.game.link.send(order));
    }

    /// Lets time pass, one tick after the other, because everybody says something new for each.
    fn pass(&mut self, wish: &Wish, seconds: f64) -> Snapshot {
        let mut left = seconds;
        loop {
            let part = left.min(TICK);
            let before = self.game.pass(0.0).tick;
            let shown = self.game.pass(part);
            if shown.tick != before {
                self.tick += 1;
                self.say(wish, Some(&shown));
            }
            left -= part;
            if left <= 0.0 {
                return shown;
            }
        }
    }
}

struct App<'a> {
    wish: Wish<'a>,
    open: Option<Open>,
    error: Option<Box<dyn Error>>,
}

struct Open {
    window: Arc<Window>,
    renderer: Renderer,
    crowd: Crowd,
    audio: Audio,
    eye: Eye,
    held: Held,
    /// Where the last picture was taken from.
    camera: DVec3,
    looking: bool,
    waits: bool,
    help: bool,
    last: Instant,
    /// Seconds of a frame, averaged.
    pace: f64,
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.open.is_some() {
            return;
        }
        match Open::new(event_loop, &self.wish) {
            Ok(open) => self.open = Some(open),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.open else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => open.renderer.resize([size.width, size.height]),
            WindowEvent::Focused(focused) => {
                open.audio.focus(focused);
                if !focused {
                    open.held.clear();
                    open.look(false);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => open.look(true),
            WindowEvent::MouseWheel { delta, .. } => open.eye.wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => y.into(),
                MouseScrollDelta::PixelDelta(at) => at.y / 60.0,
            }),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else { return };
                let down = event.state == ElementState::Pressed;
                open.held.set(key, down);
                if down
                    && !event.repeat
                    && let Err(error) = open.press(&mut self.wish, key)
                {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => open.frame(&self.wish),
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(open), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.open, event)
            && open.looking
        {
            open.eye.turn(x, y);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(open) = &self.open {
            open.window.request_redraw();
        }
    }
}

impl Open {
    fn new(event_loop: &ActiveEventLoop, wish: &Wish) -> Result<Self, Box<dyn Error>> {
        let crowd = Crowd::new(wish)?;
        let title = format!("{} dragons", wish.count);
        let about = Window::default_attributes().with_title(title).with_inner_size(PhysicalSize::new(1600, 900));
        let window = Arc::new(event_loop.create_window(about)?);
        let size = window.inner_size();
        let scene = &crowd.game.scene;
        let renderer = Renderer::for_window(window.clone(), [size.width, size.height], wish.assets, scene, wish.quality.into())?;
        let audio = Audio::new(wish.assets, crowd.game.sounds.voices(), crowd.game.defs.sound_mix, game::data_folder().ok());
        Ok(Self {
            window,
            renderer,
            audio,
            eye: eye(&crowd.game, wish.view),
            held: Held::new(Arc::new(Keys::new(&crowd.game.defs))),
            crowd,
            camera: DVec3::ZERO,
            looking: false,
            waits: true,
            help: true,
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
        self.looking = on;
    }

    fn press(&mut self, wish: &mut Wish, key: KeyCode) -> Result<(), Box<dyn Error>> {
        match key {
            KeyCode::Escape => self.look(false),
            KeyCode::KeyB => {
                wish.view = if wish.view == View::All { View::Player } else { View::All };
                self.eye = eye(&self.crowd.game, wish.view);
                self.renderer.cut();
            }
            KeyCode::KeyF => self.eye.free = if self.eye.free.is_some() { None } else { Some(self.camera) },
            KeyCode::KeyR => {
                self.crowd = Crowd::new(wish)?;
                self.renderer.cut();
                self.last = Instant::now();
            }
            KeyCode::KeyT | KeyCode::KeyG => {
                let hour = self.crowd.game.pass(0.0).hour + if key == KeyCode::KeyT { 1.0 } else { -1.0 };
                self.crowd.game.send(Command::SetHour(hour.rem_euclid(24.0)));
            }
            KeyCode::F1 => self.help = !self.help,
            KeyCode::F2 => {
                wish.quality = match wish.quality {
                    Quality::Low => Quality::Medium,
                    Quality::Medium => Quality::High,
                    Quality::High => Quality::Low,
                };
                self.renderer.change(wish.quality.into());
            }
            KeyCode::F11 => {
                let whole = self.window.fullscreen().is_some();
                self.window.set_fullscreen((!whole).then_some(Fullscreen::Borderless(None)));
            }
            KeyCode::KeyV => {
                self.waits = !self.waits;
                self.renderer.wait_for_screen(self.waits);
            }
            _ => {}
        }
        Ok(())
    }

    fn frame(&mut self, wish: &Wish) {
        let now = Instant::now();
        let took = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.pace += (took - self.pace) * 0.05;
        // A slow computer shows it slower.
        let seconds = took.min(0.1);

        let shown = self.crowd.pass(wish, seconds);
        let game = &mut self.crowd.game;
        let mut dragons = game.dragons(seconds as f32, &shown);
        let followed = Followed::new(game.me(&shown));
        self.eye.fly(self.held.wish(), self.held.fast(), seconds);
        self.eye.follow(None, &followed, seconds as f32);
        let mut camera = self.eye.look(&followed, &game.scene.island, seconds);
        if wish.view == View::All && self.eye.free.is_none() {
            let place = behind(&game.scene.island, self.crowd.tick, wish.count);
            camera = Camera { yaw: self.eye.yaw, pitch: self.eye.pitch, ..place };
        }
        self.camera = camera.eye;
        dragons.extend(game.family(seconds as f32, camera.eye));
        let fires = game.fires(&shown, &dragons);
        let animals = game.animals(seconds as f32, &shown, &dragons, camera.eye);
        let fish = game.fish(seconds as f32, &shown, camera.eye);
        self.audio.listen(game, &shown, camera, self.eye.free.is_some(), &fires);
        let text = self.text(wish);
        self.window.pre_present_notify();
        self.renderer.draw(&Frame {
            camera,
            hour: shown.hour,
            time: shown.time,
            weather: &self.crowd.game.weather,
            dragons: &dragons,
            animals: &animals,
            fish: &fish,
            fires: &fires,
            burns: Some(&self.crowd.game.burns),
            signs: &[],
            text: &text,
        });
    }

    fn text(&self, wish: &Wish) -> Vec<Line> {
        let card: f32 = self.renderer.times().iter().map(|time| time.1).sum();
        let mut lines = vec![
            format!("{} dragons, {:?}", wish.count, wish.quality),
            format!("{:.0} fps", 1.0 / self.pace),
            format!("{card:.1} ms on the card"),
            format!("{:.1} ms for a tick of the simulation", self.crowd.game.tick_time),
        ];
        if self.help {
            lines.push(String::new());
            lines.extend(HELP.iter().map(|line| (*line).into()));
        }
        let size = (self.window.inner_size().height as f32 / 68.0).max(self.window.scale_factor() as f32 * 13.0).round();
        let line = |(row, text)| {
            let at = [size, size * (0.8 + row as f32 * 1.3)];
            Line { at, size, color: [1.0, 1.0, 1.0, 0.95], middle: false, moves: false, text }
        };
        lines.into_iter().enumerate().map(line).collect()
    }
}

/// Looks north, the way they fly.
fn eye(game: &Game, view: View) -> Eye {
    let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
    if view == View::All {
        eye.pitch = -0.24;
    }
    eye
}
