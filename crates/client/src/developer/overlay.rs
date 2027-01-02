//! The tools for developers: a bar with menus, and panels that can stay open while one plays. F8 shows or hides all of it.
//! The menus come from the ontology. What somebody does here only ends up in a list of wants, and `developer.rs` does them
//! before the next picture.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use defs::Definitions;
use egui::containers::menu::{MenuBar, MenuConfig};
use egui::epaint::text::VariationCoords;
use egui::{
    Align, Align2, Button, Color32, Context, Event, FontData, FontDefinitions, FontFamily, Layout, Order, PointerButton, Popup,
    PopupCloseBehavior,
};
use render::Quality;
use serde::{Deserialize, Serialize};
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, ElementState, WindowEvent};
use winit::window::{CursorIcon, Window};

use super::knobs::fits;
use super::tune::{Knob, Tune};
use crate::game::{self, Game};
use crate::keys::{Keys, written_on};
use crate::tuning::{Action, ClientDefinitions, KeyBinding, ToolMenu};

pub const AMBER: Color32 = Color32::from_rgb(255, 181, 71);
pub const RED: Color32 = Color32::from_rgb(255, 120, 104);
pub const DIM: Color32 = Color32::from_gray(150);

/// What somebody asked for.
pub enum Want {
    /// What a key for that would do.
    Act(Action),
    Set(Vec<(&'static Knob, f64)>),
    /// To put the changes into the ontology.
    Save,
    /// To only write them to a file.
    Export,
    /// To take the new numbers in the data files, or to leave them.
    Take,
    Leave,
}

/// What the overlay shows.
pub struct Sees<'a> {
    pub keys: &'a Keys,
    pub numbers: &'a Definitions,
    pub client: &'a ClientDefinitions,
    pub hour: f32,
    /// Seconds of a frame.
    pub pace: f64,
    pub quality: Quality,
    pub free_camera: bool,
    /// How messages travel, and how the dragon moves.
    pub carry: &'static str,
    pub moves: &'static str,
    pub note: Option<&'a str>,
    pub timings: Timings,
}

/// What the timings say: how long each step took in milliseconds, and everything else.
#[derive(Default)]
pub struct Timings {
    pub steps: Vec<(String, f32)>,
    pub lines: Vec<String>,
}

/// Which panels are open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Panels {
    tune: bool,
    changes: bool,
    timings: bool,
}

impl Panels {
    fn of(&mut self, action: Action) -> Option<&mut bool> {
        match action {
            Action::Tune => Some(&mut self.tune),
            Action::Changes => Some(&mut self.changes),
            Action::Numbers => Some(&mut self.timings),
            _ => None,
        }
    }
}

/// What the overlay remembers from one run of the game to the next. It belongs to whoever plays, and not to the world.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    panels: Panels,
    memory: egui::Memory,
}

pub struct Overlay {
    pub on: bool,
    /// Whether it was hidden a moment ago. It is laid out once more, so that the last clicks and letters count.
    ends: bool,
    /// Whether somebody who types is to stop that, after the letters that are still to come.
    stops: bool,
    /// Whether only the key of a panel brought all of it, and nobody has clicked on anything since.
    for_a_key: bool,
    /// Whether the game had the pointer when the overlay came.
    took: bool,
    ctx: Context,
    /// Where the pointer is while it is free, also while nobody sees the overlay.
    pointer: Option<PhysicalPosition<f64>>,
    /// Nothing in tests, which have no window.
    input: Option<egui_winit::State>,
    panels: Panels,
    pub tune: Tune,
    wants: Vec<Want>,
    /// How high the bar was, in pixels.
    bar: f32,
    file: Option<PathBuf>,
}

impl Overlay {
    pub fn new(window: &Window, game: &Game) -> std::io::Result<Self> {
        let mut overlay = Self::without_window(&game.assets, &game.numbers, &game.defs)?;
        overlay.file = game::data_folder().ok().map(|folder| folder.join("overlay.ron"));
        if let Some(text) = overlay.file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()) {
            overlay.remember(&text);
        }
        let scale = Some(window.scale_factor() as f32);
        overlay.input = Some(egui_winit::State::new(overlay.ctx.clone(), egui::ViewportId::ROOT, window, scale, None, Some(8192)));
        Ok(overlay)
    }

    fn without_window(assets: &Path, numbers: &Definitions, client: &ClientDefinitions) -> std::io::Result<Self> {
        if !fits(numbers, client) {
            return Err(std::io::Error::other("The numbers in assets/data have other entries than this build knows. Build the game again"));
        }
        let font = std::fs::read(assets.join("fonts/Rubik.ttf"))?;
        let overlay = Self {
            on: false,
            ends: false,
            stops: false,
            for_a_key: false,
            took: false,
            ctx: Context::default(),
            pointer: None,
            input: None,
            panels: Panels::default(),
            tune: Tune::new(numbers, client),
            wants: Vec::new(),
            bar: 0.0,
            file: None,
        };
        // The font of the game, because egui's own ones are assets by others.
        let mut font = FontData::from_owned(font);
        font.tweak.coords = VariationCoords::new([(b"wght", 420.0)]);
        let mut fonts = FontDefinitions::empty();
        fonts.font_data.insert("Rubik".into(), Arc::new(font));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.insert(family, vec!["Rubik".into()]);
        }
        overlay.ctx.set_fonts(fonts);
        overlay.style();
        Ok(overlay)
    }

    fn style(&self) {
        self.ctx.set_theme(egui::Theme::Dark);
        self.ctx.all_styles_mut(|style| {
            style.visuals.window_fill = Color32::from_rgba_unmultiplied(20, 22, 21, 238);
            style.visuals.panel_fill = style.visuals.window_fill;
            style.visuals.override_text_color = Some(Color32::from_gray(222));
            style.interaction.selectable_labels = false;
        });
        self.ctx.options_mut(|options| {
            // A second pass would do everything that somebody clicked on twice.
            options.max_passes = NonZeroUsize::MIN;
            options.zoom_with_keyboard = false;
        });
    }

    /// How high the bar is in pixels, if it is there.
    pub fn bar(&self) -> f32 {
        if self.on { self.bar } else { 0.0 }
    }

    /// Shows everything again that was open. `took` says whether the game has just lost the pointer to it.
    pub fn show(&mut self, took: bool) {
        (self.on, self.ends, self.took, self.for_a_key) = (true, false, took, false);
    }

    /// Tells egui where the pointer rests, which it doesn't hear while nobody sees the overlay.
    pub fn point(&mut self, window: &Window) {
        if let (Some(input), Some(position)) = (&mut self.input, self.pointer) {
            let _ = input.on_window_event(window, &WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position });
        }
    }

    /// Hides everything. Says whether the game should get the pointer back.
    pub fn hide(&mut self, window: &Window) -> bool {
        let took = std::mem::take(&mut self.took);
        self.stops = true;
        self.let_go(window);
        window.set_cursor(CursorIcon::Default);
        (self.on, self.ends) = (false, true);
        self.keep();
        took
    }

    /// Opens or closes a panel, if there is one for that. Says whether it is open now.
    pub fn toggle(&mut self, action: Action) -> Option<bool> {
        let hidden = !self.on;
        let open = self.panels.of(action)?;
        // Nobody sees a panel while all of it is hidden, so then the key only shows it.
        *open = hidden || !*open;
        let open = *open;
        if hidden {
            self.show(false);
            self.for_a_key = true;
        }
        Some(open)
    }

    /// Whether the same key has nothing left to show that it brought, so that the picture should be as it was before.
    pub fn is_done_for(&mut self, action: Action) -> bool {
        self.for_a_key && self.panels.of(action).is_some_and(|open| !*open)
    }

    /// Whether there is something to lay out.
    pub fn draws(&self) -> bool {
        self.on || self.ends
    }

    /// Whether the timings are to be seen, which take some time themselves.
    pub fn times(&self) -> bool {
        self.on && self.panels.timings
    }

    /// The pointer goes to the game.
    pub fn leave(&mut self, window: &Window) {
        (self.took, self.pointer, self.stops) = (false, None, true);
        self.let_go(window);
    }

    /// Ends whatever the pointer and the input method are doing with the overlay. What is dragged stays where it is.
    fn let_go(&mut self, window: &Window) {
        let Some(input) = &mut self.input else { return };
        let events = &mut input.egui_input_mut().events;
        let more = releases(&self.ctx, events);
        events.extend(more);
        // egui's own side of the window remembers the place too, and would put every later click there.
        let _ = input.on_window_event(window, &WindowEvent::CursorLeft { device_id: DeviceId::dummy() });
        // Or it would go on to make words out of the keys that fly.
        if input.allow_ime() {
            window.set_ime_allowed(false);
            input.set_allow_ime(false);
        }
    }

    fn stop_typing(&self) {
        Popup::close_all(&self.ctx);
        self.ctx.memory_mut(|memory| memory.stop_text_input());
    }

    pub fn wants(&mut self) -> Vec<Want> {
        std::mem::take(&mut self.wants)
    }

    /// Whether the pointer is for the overlay: over the bar, a panel or a menu, or dragging something of it. egui would say where
    /// it was in the last picture, but somebody may move and click before the next one.
    fn over(&self) -> bool {
        let scale = self.ctx.pixels_per_point();
        let over = self.pointer.is_some_and(|at| {
            let layer = self.ctx.layer_id_at(egui::pos2(at.x as f32 / scale, at.y as f32 / scale));
            // The bar is the only thing in the background.
            layer.is_some_and(|layer| layer.order != Order::Background) || at.y < f64::from(self.bar)
        });
        over || self.ctx.egui_is_using_pointer()
    }

    /// Hands an event to egui if it may be for that. Says whether it is for nobody else. The game has the pointer while the
    /// player looks around, and the keyboard but for when somebody types. It always gets to know when a key goes up.
    pub fn takes(&mut self, window: &Window, event: &WindowEvent, looking: bool) -> bool {
        match event {
            WindowEvent::CursorMoved { position, .. } if !looking => self.pointer = Some(*position),
            WindowEvent::CursorLeft { .. } => self.pointer = None,
            // Nobody hears any more when a button goes up over another window.
            WindowEvent::Focused(false) => self.let_go(window),
            _ => {}
        }
        let free = self.on && !looking;
        let over = free && self.over();
        let Some(input) = &mut self.input else { return false };
        let mine = match event {
            WindowEvent::KeyboardInput { event, .. } => {
                let (down, types) = (event.state == ElementState::Pressed, free && self.ctx.text_edit_focused());
                if down && !types || !self.on {
                    return false;
                }
                down
            }
            // A click on the world is for the game, and so is every click while it has the pointer.
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } if !over => return false,
            WindowEvent::MouseInput { .. } if !free => return false,
            WindowEvent::MouseInput { state, .. } => *state == ElementState::Pressed,
            WindowEvent::MouseWheel { .. } if !over => return false,
            WindowEvent::CursorMoved { .. } if !free => return false,
            WindowEvent::MouseWheel { .. } | WindowEvent::CursorMoved { .. } => over,
            WindowEvent::Ime(_) => free,
            WindowEvent::CursorLeft { .. }
            | WindowEvent::Focused(_)
            | WindowEvent::ModifiersChanged(_)
            | WindowEvent::ScaleFactorChanged { .. } => false,
            _ => return false,
        };
        let _ = input.on_window_event(window, event);
        if mine && matches!(event, WindowEvent::MouseInput { .. }) {
            self.for_a_key = false;
        }
        if !self.draws() {
            self.forget();
        }
        mine
    }

    /// Nobody lays anything out while all of it is hidden, so only how things are at the end is worth keeping.
    fn forget(&mut self) {
        if let Some(input) = &mut self.input {
            keep_last(&mut input.egui_input_mut().events);
        }
    }

    /// Lays out everything, and gives what to draw.
    pub fn draw(&mut self, window: &Window, sees: &Sees, looking: bool) -> Option<render::Overlay> {
        if !self.on && !std::mem::take(&mut self.ends) {
            return None;
        }
        let input = self.input.as_mut()?.take_egui_input(window);
        let mut out = self.run(input, sees);
        let platform = std::mem::take(&mut out.platform_output);
        // While the game has the pointer, nobody else may say how that looks.
        if let Some(input) = self.input.as_mut().filter(|_| self.on && !looking) {
            input.handle_platform_output(window, platform);
        }
        Some(self.drawn(out))
    }

    /// Lays it out as often as it takes. Whoever stops typing has the letters of this picture first, and a number that is typed
    /// only counts once its field has lost the focus.
    fn run(&mut self, input: egui::RawInput, sees: &Sees) -> egui::FullOutput {
        let again = self.stops.then(|| egui::RawInput { events: Vec::new(), ..input.clone() });
        let mut out = self.lay_out(input, sees);
        if let Some(again) = again {
            self.stop_typing();
            out.append(self.lay_out(again, sees));
            self.stops = false;
        }
        if !self.on {
            // That was only for what somebody did, and no longer to be seen.
            out.shapes.clear();
        }
        out
    }

    fn drawn(&self, mut out: egui::FullOutput) -> render::Overlay {
        let scale = out.pixels_per_point;
        let shapes = self.ctx.tessellate(std::mem::take(&mut out.shapes), scale);
        render::Overlay { shapes, textures: std::mem::take(&mut out.textures_delta), scale }
    }

    fn lay_out(&mut self, input: egui::RawInput, sees: &Sees) -> egui::FullOutput {
        let ctx = self.ctx.clone();
        self.tune.begin();
        ctx.run_ui(input, |ui| {
            let bar = egui::Panel::top("bar").show(ui, |ui| self.menus(ui, sees)).response.rect.bottom();
            self.bar = bar * ui.ctx().pixels_per_point();
            self.windows(ui.ctx(), sees, bar);
        })
    }

    fn menus(&mut self, ui: &mut egui::Ui, sees: &Sees) {
        // They stay open, so one can press the same entry again and again.
        let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        MenuBar::new().config(config).ui(ui, |ui| {
            for menu in ToolMenu::ALL {
                ui.menu_button(format!("{menu:?}"), |ui| {
                    for entry in sees.keys.menu(menu) {
                        self.entry(ui, entry, sees);
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(format!("{:02}:{:02}", sees.hour as u32, (sees.hour.fract() * 60.0) as u32));
                ui.separator();
                ui.label(format!("{:.0} fps", 1.0 / sees.pace));
            });
        });
    }

    fn entry(&mut self, ui: &mut egui::Ui, entry: &KeyBinding, sees: &Sees) {
        let label = entry.menu_label.as_deref().unwrap_or_default();
        let label = match entry.does {
            Action::Quality => format!("{label}: {:?}", sees.quality),
            Action::Transport => format!("{label}: {}", sees.carry),
            Action::Style => format!("{label}: {}", sees.moves),
            _ => label.into(),
        };
        let on = self.panels.of(entry.does).is_some_and(|open| *open) || entry.does == Action::FreeCamera && sees.free_camera;
        let keys: Vec<_> = entry.keys.iter().map(|key| written_on(*key)).collect();
        if ui.add(Button::selectable(on, label).shortcut_text(keys.join(", "))).clicked() {
            self.wants.push(Want::Act(entry.does));
        }
    }

    fn windows(&mut self, ctx: &Context, sees: &Sees, bar: f32) {
        let (panels, tune, wants, screen) = (&mut self.panels, &mut self.tune, &mut self.wants, ctx.content_rect());
        let below = egui::Rect::from_min_max(egui::pos2(screen.left(), bar), screen.max);
        let most = below.size() - egui::vec2(24.0, 56.0);
        let window = |name: &'static str, id: &'static str, at: [f32; 2], size: [f32; 2]| {
            let at = below.min + egui::Vec2::from(at);
            let window = egui::Window::new(name).id(egui::Id::unique(id)).constrain_to(below).default_pos(at);
            window.default_size(egui::Vec2::from(size).min(most)).max_size(most)
        };
        window("All numbers", "tune", [8.0, 8.0], [590.0, 560.0])
            .open(&mut panels.tune)
            .show(ctx, |ui| tune.numbers(ui, sees.numbers, sees.client, wants));
        window("What changed", "changes", [630.0, 8.0], [590.0, 260.0])
            .open(&mut panels.changes)
            .show(ctx, |ui| tune.changes(ui, sees.numbers, sees.client, wants));
        window("Timings", "timings", [(below.width() - 300.0).max(0.0), 8.0], [260.0, 720.0])
            .open(&mut panels.timings)
            .resizable(false)
            .vscroll(true)
            .show(ctx, |ui| timings(ui, &sees.timings));
        if tune.coming.is_some() {
            window("New numbers", "coming", [0.3 * below.width(), 0.25 * below.height()], [520.0, 240.0])
                .collapsible(false)
                .show(ctx, |ui| tune.choose(ui, sees.numbers, sees.client, wants));
        }
        if let Some(note) = sees.note {
            let area = egui::Area::new(egui::Id::unique("note")).order(Order::Foreground).interactable(false);
            area.anchor(Align2::LEFT_BOTTOM, [12.0, -12.0]).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(0.6 * below.width());
                    ui.colored_label(AMBER, note);
                });
            });
        }
    }

    /// Takes up what an earlier run wrote. What can't be read any more counts for nothing.
    fn remember(&mut self, text: &str) {
        let Ok(Kept { panels, mut memory }) = ron::from_str(text) else { return };
        self.panels = panels;
        // What is set for the whole of egui comes from the code, and only places come from the file.
        self.ctx.memory_mut(|now| (now.data, *now.areas_mut()) = (memory.data.clone(), memory.areas_mut().clone()));
    }

    fn written(&self) -> Option<String> {
        let kept = Kept { panels: self.panels, memory: self.ctx.memory(Clone::clone) };
        ron::to_string(&kept).ok()
    }

    /// Writes down which panels are open and where.
    fn keep(&self) {
        let Some(file) = &self.file else { return };
        let Some(text) = self.written() else { return };
        // Without it, the panels are only in other places next time.
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, text);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.keep();
    }
}

/// Keeps what the modifiers and the focus are in the end, and nothing else.
fn keep_last(events: &mut Vec<Event>) {
    let last = |wanted: fn(&Event) -> bool| events.iter().rposition(wanted);
    let kept = [last(|event| matches!(event, Event::WindowFocused(_))), last(|event| matches!(event, Event::ModifiersChanged(_)))];
    let mut place = 0;
    events.retain(|_| {
        place += 1;
        kept.contains(&Some(place - 1))
    });
}

/// Lets go of every button that is down for egui, also of those that it only hears of in the next picture. That is no click.
fn releases(ctx: &Context, coming: &[Event]) -> Vec<Event> {
    const BUTTONS: [PointerButton; 3] = [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle];
    let (mut down, mut at) = ctx.input(|input| (BUTTONS.map(|button| input.pointer.button_down(button)), input.pointer.latest_pos()));
    for event in coming {
        match event {
            Event::PointerMoved(pos) => at = Some(*pos),
            Event::PointerButton { pos, button, pressed, .. } => {
                at = Some(*pos);
                if let Some(place) = BUTTONS.iter().position(|one| one == button) {
                    down[place] = *pressed;
                }
            }
            _ => {}
        }
    }
    let held: Vec<_> = BUTTONS.into_iter().zip(down).filter(|one| one.1).collect();
    if held.is_empty() {
        return Vec::new();
    }
    let pos = at.unwrap_or_default();
    // Far away and back, because whoever moves the pointer like that doesn't click.
    let mut events = vec![Event::PointerMoved(pos + egui::vec2(1000.0, 1000.0)), Event::PointerMoved(pos)];
    let modifiers = egui::Modifiers::NONE;
    events.extend(held.into_iter().map(|(button, _)| Event::PointerButton { pos, button, pressed: false, modifiers }));
    events
}

fn timings(ui: &mut egui::Ui, timings: &Timings) {
    egui::Grid::new("steps").num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
        for (name, time) in &timings.steps {
            ui.label(name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(format!("{time:.2} ms")));
            ui.end_row();
        }
    });
    ui.separator();
    for line in &timings.lines {
        ui.label(line);
    }
}

#[cfg(test)]
mod tests {
    use egui::{Modifiers, Pos2, RawInput, Rect, Shape, pos2, vec2};

    use super::*;
    use crate::developer::tune::tests::{knob, steady};

    struct Screen {
        overlay: Overlay,
        keys: Keys,
        game: Definitions,
        client: ClientDefinitions,
        size: [f32; 2],
        time: f64,
    }

    impl Screen {
        fn new(size: [f32; 2]) -> Self {
            let (game, client) = steady();
            let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
            let mut overlay = Overlay::without_window(assets, &game, &client).unwrap();
            overlay.show(false);
            Self { overlay, keys: Keys::new(&client), game, client, size, time: 0.0 }
        }

        /// One picture. Gives each text in it, and where that is.
        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Rect)> {
            self.time += 1.0 / 60.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size.into())),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let sees = Sees {
                keys: &self.keys,
                numbers: &self.game,
                client: &self.client,
                hour: 11.5,
                pace: 1.0 / 60.0,
                quality: Quality::High,
                free_camera: false,
                carry: "memory",
                moves: "key poses",
                note: Some("something to tell"),
                // About as many as there are in the game.
                timings: Timings { steps: vec![("grass".into(), 1.5); 22], lines: vec!["4913 kg".into(); 6] },
            };
            let out = self.overlay.run(input, &sees);
            fn texts(shape: &Shape, clip: Rect, found: &mut Vec<(String, Rect)>) {
                match shape {
                    Shape::Text(text) if clip.intersects(text.visual_bounding_rect()) => {
                        found.push((text.galley.text().into(), text.visual_bounding_rect()));
                    }
                    Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, clip, found)),
                    _ => {}
                }
            }
            let mut found = Vec::new();
            out.shapes.iter().for_each(|one| texts(&one.shape, one.clip_rect, &mut found));
            out.drop_without_applying_deltas();
            found
        }

        fn click(&mut self, text: &str) {
            let shown = self.frame(vec![]);
            let at = shown.iter().find(|one| one.0 == text).unwrap_or_else(|| panic!("no {text} in {shown:?}")).1.center();
            self.click_at(at);
        }

        fn click_at(&mut self, at: Pos2) {
            self.frame(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
            }
            self.frame(vec![]);
        }
    }

    #[test]
    fn a_menu_does_what_a_key_would_do() {
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.click("World");
        screen.click("An hour later");
        screen.click("An hour later");
        let wants = screen.overlay.wants();
        assert!(wants.len() == 2 && wants.iter().all(|want| matches!(want, Want::Act(Action::Later))), "once for each click");
    }

    /// Nobody has to add a tool here as well, and nothing in the ontology is out of reach.
    #[test]
    fn every_tool_is_in_its_menu() {
        for menu in ToolMenu::ALL {
            let mut screen = Screen::new([1600.0, 900.0]);
            screen.click(&format!("{menu:?}"));
            let shown = screen.frame(vec![]);
            let wanted: Vec<_> = screen.keys.menu(menu).map(|entry| entry.menu_label.clone().unwrap()).collect();
            assert!(!wanted.is_empty(), "{menu:?} is empty");
            for label in wanted {
                assert!(shown.iter().any(|(text, _)| text.starts_with(&label)), "{label} is not in {menu:?}");
            }
        }
    }

    #[test]
    fn the_pointer_belongs_to_the_world_beside_the_panels() {
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.overlay.panels.tune = true;
        (0..3).for_each(|_| drop(screen.frame(vec![])));
        for (at, over) in [(pos2(1400.0, 600.0), false), (pos2(200.0, 200.0), true), (pos2(800.0, 5.0), true)] {
            // Before the next picture, because somebody may click by then.
            screen.overlay.pointer = Some(PhysicalPosition::new(at.x.into(), at.y.into()));
            assert_eq!(screen.overlay.over(), over, "{at:?}");
            screen.frame(vec![Event::PointerMoved(at)]);
            assert_eq!((screen.overlay.over(), screen.overlay.ctx.egui_wants_pointer_input()), (over, over), "{at:?}");
        }
        screen.overlay.pointer = None;
        assert!(!screen.overlay.over(), "the game has it");
    }

    /// Or hours of play would pile up, and come down on whoever opens the overlay.
    #[test]
    fn only_the_last_state_is_kept_while_nobody_sees_it() {
        let shift = Event::ModifiersChanged(Modifiers::SHIFT);
        let mut events = vec![shift.clone(), Event::PointerGone, Event::WindowFocused(false), Event::Text("w".into())];
        events.extend([Event::WindowFocused(true), shift, Event::ModifiersChanged(Modifiers::NONE), Event::PointerGone]);
        keep_last(&mut events);
        assert_eq!(events, [Event::WindowFocused(true), Event::ModifiersChanged(Modifiers::NONE)]);
    }

    #[test]
    fn a_word_finds_numbers_in_their_help_too() {
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.overlay.panels.tune = true;
        (0..3).for_each(|_| drop(screen.frame(vec![])));
        assert!(!screen.frame(vec![]).iter().any(|(text, _)| text == "fleeMetres"), "topics begin closed");
        screen.click("Search names and descriptions");
        assert!(screen.overlay.ctx.text_edit_focused());
        screen.frame(vec![Event::Text("sheep flee".into())]);
        let shown = screen.frame(vec![]);
        assert!(shown.iter().any(|(text, _)| text == "fleeMetres"), "{shown:?}");
        screen.overlay.stop_typing();
        screen.frame(vec![]);
        assert!(!screen.overlay.ctx.text_edit_focused(), "whoever flies on doesn't type any more");
    }

    /// One types a number, and presses F8 to try it, maybe right with the last digit.
    #[test]
    fn a_number_counts_when_the_tools_hide_while_one_types_it() {
        for together in [false, true] {
            let mut screen = Screen::new([1600.0, 900.0]);
            screen.overlay.panels.changes = true;
            (knob("TheDiet", "fullBellyMinutes").set)(&mut screen.game, &mut screen.client, 31.0);
            (0..3).for_each(|_| drop(screen.frame(vec![])));
            assert!(!screen.overlay.tune.busy());
            screen.click("31.0");
            screen.frame(vec![Event::Text("42.".into())]);
            assert!(screen.overlay.ctx.text_edit_focused() && screen.overlay.wants().is_empty(), "nothing counts while one types");
            assert!(screen.overlay.tune.busy(), "and new numbers wait");
            let mut last = vec![Event::Text("5".into())];
            if !together {
                screen.frame(std::mem::take(&mut last));
            }
            (screen.overlay.on, screen.overlay.ends, screen.overlay.stops) = (false, true, true);
            assert!(screen.frame(last).is_empty(), "nothing of it is to be seen any more");
            let wants = screen.overlay.wants();
            let [Want::Set(new)] = &wants[..] else { panic!("{} wants", wants.len()) };
            assert!(new.len() == 1 && new[0].0.field == "fullBellyMinutes" && new[0].1 == 42.5, "{}", new[0].1);
            assert!(!screen.overlay.tune.busy() && !screen.overlay.ctx.text_edit_focused());
        }
    }

    /// Somebody drags a number and goes to another window, where nobody hears that the button goes up.
    #[test]
    fn a_drag_ends_with_the_focus() {
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.overlay.panels.changes = true;
        (knob("TheDiet", "fullBellyMinutes").set)(&mut screen.game, &mut screen.client, 31.0);
        (0..3).for_each(|_| drop(screen.frame(vec![])));
        let pos = screen.frame(vec![]).iter().find(|one| one.0 == "31.0").unwrap().1.center();
        let press = Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE };
        screen.frame(vec![Event::PointerMoved(pos)]);
        screen.frame(vec![press]);
        screen.frame(vec![Event::PointerMoved(pos + vec2(40.0, 0.0))]);
        assert_eq!(screen.overlay.wants().len(), 1, "it is dragged");
        let events = releases(&screen.overlay.ctx, &[]);
        screen.frame(events);
        screen.overlay.wants();
        screen.frame(vec![Event::PointerMoved(pos + vec2(90.0, 0.0))]);
        assert!(screen.overlay.wants().is_empty() && !screen.overlay.ctx.input(|input| input.pointer.any_down()));
        assert!(releases(&screen.overlay.ctx, &[]).is_empty(), "there is nothing to let go of any more");
    }

    /// The list only has what differs from the data, and a drag goes over the old value.
    #[test]
    fn a_number_stays_in_the_list_while_one_drags_it() {
        let belly = knob("TheDiet", "fullBellyMinutes");
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.overlay.panels.changes = true;
        (belly.set)(&mut screen.game, &mut screen.client, 31.0);
        (0..3).for_each(|_| drop(screen.frame(vec![])));
        let pos = screen.frame(vec![]).iter().find(|one| one.0 == "31.0").unwrap().1.center();
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        screen.frame(vec![Event::PointerMoved(pos)]);
        screen.frame(vec![button(true)]);
        screen.frame(vec![Event::PointerMoved(pos + vec2(20.0, 0.0))]);
        screen.overlay.wants();
        // It lands on what the data has.
        (belly.set)(&mut screen.game, &mut screen.client, 35.0);
        let there = |shown: Vec<(String, Rect)>| shown.iter().any(|one| one.0 == "TheDiet: fullBellyMinutes");
        (0..3).for_each(|_| assert!(there(screen.frame(vec![])), "the row is gone"));
        screen.frame(vec![Event::PointerMoved(pos + vec2(80.0, 0.0))]);
        assert_eq!(screen.overlay.wants().len(), 1, "the drag goes on");
        screen.frame(vec![button(false)]);
        screen.frame(vec![]);
        assert!(!there(screen.frame(vec![])), "nobody holds it any more, and it is as in the data");
    }

    /// Also if the press and F8 come in the same picture.
    #[test]
    fn a_button_that_is_held_while_all_of_it_hides_does_nothing() {
        for late in [false, true] {
            let mut screen = Screen::new([1600.0, 900.0]);
            screen.overlay.panels.changes = true;
            (knob("TheDiet", "fullBellyMinutes").set)(&mut screen.game, &mut screen.client, 31.0);
            (0..3).for_each(|_| drop(screen.frame(vec![])));
            let pos = screen.frame(vec![]).iter().find(|one| one.0 == "Undo all").unwrap().1.center();
            let press = Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE };
            screen.frame(vec![Event::PointerMoved(pos)]);
            let mut events = vec![press];
            if !late {
                screen.frame(std::mem::take(&mut events));
            }
            let more = releases(&screen.overlay.ctx, &events);
            assert!(!more.is_empty());
            events.extend(more);
            screen.frame(events);
            screen.frame(vec![]);
            assert!(screen.overlay.wants().is_empty() && !screen.overlay.ctx.input(|input| input.pointer.any_down()));
        }
    }

    #[test]
    fn panels_stay_on_a_small_screen() {
        for size in [[1280.0, 720.0], [800.0, 450.0], [3840.0, 2160.0]] {
            let mut screen = Screen::new(size);
            screen.overlay.panels = Panels { tune: true, changes: true, timings: true };
            (knob("TheDiet", "fullBellyMinutes").set)(&mut screen.game, &mut screen.client, 31.0);
            (0..5).for_each(|_| drop(screen.frame(vec![])));
            let inside = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1])).expand(1.0);
            for id in ["tune", "changes", "timings"] {
                let rect = screen.overlay.ctx.memory(|memory| memory.area_rect(egui::Id::unique(id))).unwrap();
                assert!(inside.contains_rect(rect), "{id} is at {rect:?} on {size:?}");
            }
        }
    }

    /// It only scrolls where there is no room for it.
    #[test]
    fn all_timings_are_to_be_seen_at_once() {
        for (size, all) in [([1600.0, 900.0], true), ([800.0, 450.0], false)] {
            let mut screen = Screen::new(size);
            screen.overlay.panels.timings = true;
            (0..5).for_each(|_| drop(screen.frame(vec![])));
            let lines = screen.frame(vec![]).iter().filter(|one| one.0 == "4913 kg").count();
            assert_eq!(lines == 6, all, "{lines} of 6 lines on {size:?}");
        }
    }

    #[test]
    fn panels_come_back_where_they_were() {
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.overlay.panels.timings = true;
        (0..3).for_each(|_| drop(screen.frame(vec![])));
        let place = |screen: &Screen| screen.overlay.ctx.memory(|memory| memory.area_rect(egui::Id::unique("timings"))).unwrap();
        let from = place(&screen).center_top() + vec2(0.0, 12.0);
        screen.frame(vec![Event::PointerMoved(from)]);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        screen.frame(vec![button(from, true)]);
        let to = from + vec2(-500.0, 200.0);
        screen.frame(vec![Event::PointerMoved(to)]);
        screen.frame(vec![button(to, false)]);
        screen.frame(vec![]);
        let moved = place(&screen);
        let text = screen.overlay.written().unwrap();

        let mut next = Screen::new([1600.0, 900.0]);
        next.overlay.remember("nothing that anybody could read");
        assert_eq!(next.overlay.panels, Panels::default());
        next.overlay.remember(&text);
        (0..3).for_each(|_| drop(next.frame(vec![])));
        assert!(next.overlay.panels.timings && place(&next).min.distance(moved.min) < 2.0, "{moved:?}, and then {:?}", place(&next));
        assert!((moved.min.x - (from.x - 500.0)).abs() < 300.0, "it did move: {moved:?}");
    }

    #[test]
    fn a_key_for_a_panel_shows_it_first() {
        let mut overlay = Screen::new([1600.0, 900.0]).overlay;
        overlay.on = false;
        assert_eq!((overlay.toggle(Action::Numbers), overlay.on), (Some(true), true));
        assert!(!overlay.is_done_for(Action::Numbers));
        // Other panels were open before, and nobody asked for them.
        overlay.panels.tune = true;
        assert_eq!(overlay.toggle(Action::Numbers), Some(false));
        assert!(overlay.is_done_for(Action::Numbers), "the second press gives the whole picture back");
        overlay.show(false);
        overlay.toggle(Action::Numbers);
        assert_eq!(overlay.toggle(Action::Numbers), Some(false));
        assert!(!overlay.is_done_for(Action::Numbers), "F8 brought the bar, so it stays");
        assert_eq!(overlay.toggle(Action::Later), None);
        overlay.toggle(Action::Numbers);
        overlay.on = false;
        assert_eq!(overlay.toggle(Action::Numbers), Some(true), "it was open, but nobody saw it");
    }

    #[test]
    #[ignore = "writes a GPU preview to the path in OVERLAY_PREVIEW"]
    fn preview_beside_the_meadow() {
        use crate::eye::{Eye, Followed};
        use render::{Frame, Renderer};
        let path = std::env::var_os("OVERLAY_PREVIEW").expect("choose a destination for the preview PNG");
        let mut game = Game::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let mut screen = Screen::new([1600.0, 900.0]);
        screen.overlay.panels = Panels { tune: true, changes: true, timings: true };
        for (entry, field, value) in [("TheSheepLife", "fleeMetres", 300.0), ("TheDiet", "fullBellyMinutes", 31.0)] {
            (knob(entry, field).set)(&mut screen.game, &mut screen.client, value);
        }
        let mut renderer = Renderer::for_pictures([1600, 900], &game.assets, &game.scene, Quality::High.into()).unwrap();
        let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.6);
        let search = pos2(118.0, 85.0);
        let button = |pressed| Event::PointerButton { pos: search, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for frame in 0..40 {
            let shown = game.pass(1.0 / 60.0);
            let dragons = game.dragons(1.0 / 60.0, &shown);
            let camera = eye.look(&Followed::new(game.me(&shown)), &game.scene.island, 1.0 / 60.0);
            screen.time += 1.0 / 60.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen.size.into())),
                time: Some(screen.time),
                events: match frame {
                    5 => vec![Event::PointerMoved(search)],
                    6 => vec![button(true)],
                    7 => vec![button(false)],
                    9 => vec![Event::Text("TheSheepLife".into())],
                    _ => vec![],
                },
                ..Default::default()
            };
            let sees = Sees {
                keys: &screen.keys,
                numbers: &screen.game,
                client: &screen.client,
                hour: 11.0,
                pace: 1.0 / 60.0,
                quality: Quality::High,
                free_camera: false,
                carry: "memory",
                moves: "key poses",
                note: Some("This is a note"),
                timings: Timings { steps: vec![("grass".into(), 1.52), ("simulation tick".into(), 0.31)], lines: vec!["4913 kg".into()] },
            };
            let out = screen.overlay.lay_out(input, &sees);
            renderer.overlay(screen.overlay.drawn(out));
            renderer.draw(&Frame {
                camera,
                hour: 11.0,
                time: shown.time,
                weather: &game.weather,
                dragons: &dragons,
                sheep: &[],
                deer: &[],
                trout: &[],
                fires: &[],
                burns: None,
                signs: &[],
                text: &[],
            });
        }
        let ([w, h], bytes) = renderer.picture();
        let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}
