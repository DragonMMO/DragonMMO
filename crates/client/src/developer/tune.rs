//! The panels that change numbers of the ontology while the game runs: all numbers, what changed, and what to do when the
//! data changed too. Which numbers there are, their ranges, what they mean and which has to be less than which comes from the
//! ontology, through the generated `knobs.rs`. Nothing here goes into the data by itself, see `save.rs`.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use defs::Definitions;
use egui::{Button, CollapsingHeader, DragValue, Label, Layout, RichText, ScrollArea, Slider, SliderClamping, TextEdit, Ui, vec2};

use super::knobs::GROUPS;
use super::overlay::{AMBER, DIM, RED, Want};
use super::save::Saving;
use crate::tuning::{Action, ClientDefinitions};

/// What the schema says about a field.
pub struct About {
    pub unit: &'static str,
    pub least: f64,
    pub most: f64,
    /// Whether it has no fractions, and whether Rust keeps it with 32 bits.
    pub whole: bool,
    pub short: bool,
    pub help: &'static str,
    /// What happens with more of it.
    pub more: &'static str,
}

/// A number that can change.
pub struct Knob {
    /// Where it is inside its entry, as in the data.
    pub field: &'static str,
    pub about: &'static About,
    pub get: fn(&Definitions, &ClientDefinitions) -> f64,
    pub set: fn(&mut Definitions, &mut ClientDefinitions, f64),
}

/// A rule between two numbers of an entry, by their places in its list.
pub struct Between {
    pub less: usize,
    pub more: usize,
    /// Whether they may be the same.
    pub same: bool,
    /// Why, in the words of the ontology.
    pub says: &'static str,
}

/// All numbers of one entry.
pub struct Group {
    pub topic: &'static str,
    pub entry: &'static str,
    pub knobs: &'static [Knob],
    pub rules: &'static [Between],
}

impl About {
    /// How far one step goes: a round number, about a hundredth of what there is.
    fn step(&self) -> f64 {
        if self.whole {
            return ((self.most - self.least) / 200.0).round().max(1.0);
        }
        let rough = (self.most - self.least).min(8.0 * self.most.abs().max(self.least.abs())) / 200.0;
        let ten = 10f64.powf(rough.log10().floor());
        [1.0, 2.0, 5.0].into_iter().map(|times| times * ten).rfind(|step| *step <= rough).unwrap_or(ten)
    }

    /// The same for somebody who drags it. Most ranges are wide, so small numbers go in smaller steps, with two digits.
    fn step_at(&self, value: f64) -> f64 {
        if self.whole {
            return 1.0;
        }
        let digits = 10f64.powf((value.abs().log10().floor() - 1.0).clamp(-9.0, 9.0));
        digits.clamp(0.01 * self.step(), self.step())
    }

    fn flag(&self) -> bool {
        self.unit == "yes or no"
    }

    /// The number with as many digits as it needs.
    fn written(&self, value: f64) -> String {
        if self.flag() {
            return if value > 0.5 { "true" } else { "false" }.into();
        }
        if self.whole {
            return format!("{value:.0}");
        }
        let text = if self.short { format!("{}", value as f32) } else { format!("{value}") };
        if text.contains('.') { text } else { text + ".0" }
    }

    /// What somebody dragged to, on a multiple of the step, and never beyond the range of the schema.
    fn dragged(&self, value: f64) -> f64 {
        let step = self.step_at(value);
        let digits = (-step.log10().floor()).max(0.0) as i32 + 1;
        let round = 10f64.powi(digits);
        ((value / step).round() * step * round).round().clamp(self.least * round, self.most * round) / round
    }

    /// What somebody typed, which may be between two steps.
    fn typed(&self, value: f64) -> f64 {
        if self.whole { value.round() } else { value }.clamp(self.least, self.most)
    }

    fn explain(&self, ui: &mut Ui) {
        ui.set_max_width(380.0);
        ui.label(self.help);
        if !self.more.is_empty() {
            ui.label(format!("With more of it, {}.", self.more));
        }
        ui.colored_label(DIM, format!("{}, from {} to {}", self.unit, self.written(self.least), self.written(self.most)));
    }
}

impl Group {
    /// The rules between its numbers that don't hold right now.
    fn broken(&self, game: &Definitions, client: &ClientDefinitions) -> Vec<&'static Between> {
        let value = |place: usize| (self.knobs[place].get)(game, client);
        let holds = |rule: &Between| value(rule.less) < value(rule.more) || rule.same && value(rule.less) == value(rule.more);
        self.rules.iter().filter(|rule| !holds(rule)).collect()
    }

    fn tells(&self, rule: &Between) -> String {
        let how = if rule.same { "at most" } else { "less than" };
        format!("{} has to be {how} {}. {}", self.knobs[rule.less].field, self.knobs[rule.more].field, rule.says)
    }
}

/// All numbers of the game.
pub type Numbers = (Definitions, ClientDefinitions);

/// A number by the places of its group and of itself.
type Place = (usize, usize);

fn at((group, knob): Place) -> &'static Knob {
    &GROUPS[group].knobs[knob]
}

fn everywhere() -> impl Iterator<Item = Place> {
    GROUPS.iter().enumerate().flat_map(|(group, one)| (0..one.knobs.len()).map(move |knob| (group, knob)))
}

/// New numbers in the data files, while some were changed here.
pub struct Coming {
    numbers: Numbers,
    /// Where the one in the file counts. Everywhere else the one of the game stays.
    theirs: BTreeSet<Place>,
}

/// The panels, and the numbers as they are in the data.
pub struct Tune {
    before: Numbers,
    search: String,
    /// What the search finds.
    found: Vec<Place>,
    pub coming: Option<Coming>,
    pub saving: Option<Saving>,
    /// The numbers that are being saved. When they come back as new ones, that is no surprise.
    pub saved: Option<Numbers>,
    /// The number that somebody is typing or dragging right now, and the one of the last picture. Another value from elsewhere
    /// would throw that away, and so would a list that no longer has it.
    held: Cell<Option<Place>>,
    was_held: Option<Place>,
    /// Numbers that are old here, because somebody left the new ones of the data, and what they are.
    older: BTreeMap<Place, f64>,
    /// What came of the last try to save: whether that is good, and what there is to say.
    pub said: Option<(bool, String)>,
}

impl Tune {
    pub fn new(game: &Definitions, client: &ClientDefinitions) -> Self {
        Self {
            before: (game.clone(), client.clone()),
            search: String::new(),
            found: Vec::new(),
            coming: None,
            saving: None,
            saved: None,
            held: Cell::new(None),
            was_held: None,
            older: BTreeMap::new(),
            said: None,
        }
    }

    /// Other numbers are in the data now.
    pub fn renew(&mut self, before: Numbers) {
        (self.before, self.coming, self.saved) = (before, None, None);
    }

    /// The next picture begins.
    pub fn begin(&mut self) {
        self.was_held = self.held.take();
    }

    /// Whether somebody is typing or dragging a number.
    pub fn busy(&self) -> bool {
        self.held.get().is_some()
    }

    fn was(&self, place: Place) -> f64 {
        (at(place).get)(&self.before.0, &self.before.1)
    }

    fn changed(&self, game: &Definitions, client: &ClientDefinitions) -> Vec<Place> {
        everywhere().filter(|place| (at(*place).get)(game, client) != self.was(*place)).collect()
    }

    /// What somebody set here: all that differs from the data, and all that differs from what is being saved, such as a number
    /// that somebody undid meanwhile.
    fn mine(&self, game: &Definitions, client: &ClientDefinitions) -> Vec<Place> {
        let now = |place: Place| (at(place).get)(game, client);
        let unlike_saved = |place: Place| self.saved.as_ref().is_some_and(|saved| (at(place).get)(&saved.0, &saved.1) != now(place));
        everywhere().filter(|place| now(*place) != self.was(*place) || unlike_saved(*place)).collect()
    }

    /// Whether the changes can go out now. Until the last ones have come back, the data is not what it says here.
    pub fn may_save(&self) -> bool {
        self.saving.is_none() && self.saved.is_none() && self.coming.is_none()
    }

    /// The changes in the way that `dragon-ontology apply` reads them. Each says what the number was, so that nobody writes
    /// over what somebody else has changed since.
    pub fn listed(&self, game: &Definitions, client: &ClientDefinitions) -> String {
        let changes = self.changed(game, client);
        let mut text = String::from("{\"changes\": [");
        for (i, place) in changes.iter().enumerate() {
            let (comma, entry, knob) = (if i > 0 { "," } else { "" }, GROUPS[place.0].entry, at(*place));
            let [value, was] = [(knob.get)(game, client), self.was(*place)].map(|value| knob.about.written(value));
            let field = knob.field;
            write!(text, "{comma}\n  {{\"entry\": \"{entry}\", \"field\": \"{field}\", \"value\": {value}, \"was\": {was}}}")
                .expect("text can always grow");
        }
        text + "\n]}\n"
    }

    /// Numbers that changed here and in the data, to something else.
    fn disputed(&self, new: &Numbers, game: &Definitions, client: &ClientDefinitions) -> Vec<Place> {
        let theirs = |place: Place| (at(place).get)(&new.0, &new.1);
        let own = |place: Place| self.saved.as_ref().is_some_and(|own| (at(place).get)(&own.0, &own.1) == theirs(place));
        let mine = self.mine(game, client).into_iter();
        let new = mine.filter(|place| theirs(*place) != self.was(*place) && theirs(*place) != (at(*place).get)(game, client));
        new.filter(|place| !own(*place)).collect()
    }

    /// Notes numbers that came into the data. Without a dispute, it gives the same as [`Self::chosen`] at once.
    pub fn comes(&mut self, numbers: Numbers, game: &Definitions, client: &ClientDefinitions) -> Option<(Numbers, Numbers)> {
        let disputed = self.disputed(&numbers, game, client);
        // What somebody picked for other numbers still counts, as long as that is a question.
        let theirs = self.coming.take().map(|old| old.theirs).unwrap_or_default();
        let theirs = theirs.into_iter().filter(|place| disputed.contains(place)).collect();
        self.coming = Some(Coming { numbers, theirs });
        if disputed.is_empty() { self.chosen(game, client) } else { None }
    }

    /// What the data says now, and the same with what stays from here.
    pub fn chosen(&mut self, game: &Definitions, client: &ClientDefinitions) -> Option<(Numbers, Numbers)> {
        let Coming { numbers, mut theirs } = self.coming.take()?;
        let disputed = self.disputed(&numbers, game, client);
        theirs.retain(|place| disputed.contains(place));
        let mut both = numbers.clone();
        for place in self.mine(game, client) {
            if !theirs.contains(&place) {
                (at(place).set)(&mut both.0, &mut both.1, (at(place).get)(game, client));
            }
        }
        Some((numbers, both))
    }

    /// Goes on with all numbers as they are. What the data says now is still what others are compared with. Those that nobody
    /// touched here are old from now on, and saving them would undo what somebody else did.
    pub fn leave(&mut self, game: &Definitions, client: &ClientDefinitions) {
        let Some(coming) = self.coming.take() else { return };
        let mine: BTreeSet<_> = self.mine(game, client).into_iter().collect();
        self.renew(coming.numbers);
        let others = self.changed(game, client).into_iter().filter(|place| !mine.contains(place));
        let older: Vec<_> = others.map(|place| (place, (at(place).get)(game, client))).collect();
        self.older.extend(older);
    }

    /// Whether a number is old here, and nobody has touched it since.
    fn is_older(&self, place: Place, now: f64) -> bool {
        now != self.was(place) && self.older.get(&place) == Some(&now)
    }

    fn look_up(&mut self) {
        let words: Vec<_> = self.search.to_lowercase().split_whitespace().map(String::from).collect();
        let fits = |place: &Place| {
            let (group, knob) = (&GROUPS[place.0], at(*place));
            let text = [group.topic, group.entry, knob.field, knob.about.help, knob.about.more].join(" ").to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        self.found = if words.is_empty() { Vec::new() } else { everywhere().filter(fits).collect() };
    }

    /// The panel with all numbers.
    pub fn numbers(&mut self, ui: &mut Ui, game: &Definitions, client: &ClientDefinitions, wants: &mut Vec<Want>) {
        let changed = self.changed(game, client);
        ui.horizontal(|ui| {
            let search = TextEdit::singleline(&mut self.search).hint_text("Search names and descriptions").desired_width(260.0);
            let mut new = ui.add(search).changed();
            if !self.search.is_empty() && ui.button("Clear").clicked() {
                self.search.clear();
                new = true;
            }
            if new {
                self.look_up();
            }
            if !changed.is_empty() && ui.button(RichText::new(format!("{} changed", changed.len())).color(AMBER)).clicked() {
                wants.push(Want::Act(Action::Changes));
            }
        });
        ui.separator();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.search.trim().is_empty() {
                self.topics(ui, game, client, &changed, wants);
                return;
            }
            if self.found.is_empty() {
                ui.label("No number has all of these words.");
            }
            for some in self.found.chunk_by(|one, next| one.0 == next.0) {
                let group = &GROUPS[some[0].0];
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{}: {}", group.topic, group.entry)).strong());
                self.rows(ui, some, false, game, client, wants);
            }
        });
    }

    fn topics(&self, ui: &mut Ui, game: &Definitions, client: &ClientDefinitions, changed: &[Place], wants: &mut Vec<Want>) {
        let mut first = 0;
        for topic in GROUPS.chunk_by(|one, next| one.topic == next.topic) {
            let places = first..first + topic.len();
            first = places.end;
            let title = |name: &str, some: std::ops::Range<usize>| {
                let count = changed.iter().filter(|place| some.contains(&place.0)).count();
                let broken = some.clone().any(|group| !GROUPS[group].broken(game, client).is_empty());
                let text = if count > 0 { format!("{name} ({count} changed)") } else { name.into() };
                let text = RichText::new(text);
                if broken {
                    text.color(RED)
                } else if count > 0 {
                    text.color(AMBER)
                } else {
                    text
                }
            };
            CollapsingHeader::new(title(topic[0].topic, places.clone())).id_salt(topic[0].topic).show(ui, |ui| {
                for (group, one) in places.zip(topic) {
                    CollapsingHeader::new(title(one.entry, group..group + 1)).id_salt(one.entry).show(ui, |ui| {
                        let all: Vec<_> = (0..one.knobs.len()).map(|knob| (group, knob)).collect();
                        self.rows(ui, &all, false, game, client, wants);
                    });
                }
            });
        }
    }

    /// Some numbers of one entry, each with the rules that it breaks below it.
    fn rows(&self, ui: &mut Ui, some: &[Place], whole: bool, game: &Definitions, client: &ClientDefinitions, wants: &mut Vec<Want>) {
        let group = &GROUPS[some[0].0];
        let broken = group.broken(game, client);
        for place in some {
            let wrong = broken.iter().any(|rule| [rule.less, rule.more].contains(&place.1));
            self.row(ui, *place, whole, wrong, game, client, wants);
        }
        for rule in broken.iter().filter(|rule| some.iter().any(|place| [rule.less, rule.more].contains(&place.1))) {
            ui.add(Label::new(RichText::new(group.tells(rule)).color(RED)).wrap());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        ui: &mut Ui,
        place: Place,
        whole: bool,
        wrong: bool,
        game: &Definitions,
        client: &ClientDefinitions,
        wants: &mut Vec<Want>,
    ) {
        let (knob, about) = (at(place), at(place).about);
        let (now, was) = ((knob.get)(game, client), self.was(place));
        let mut new = now;
        ui.push_id(place, |ui| {
            ui.horizontal(|ui| {
                let size = vec2(if whole { 250.0 } else { 180.0 }, ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(size.x);
                    let name = if whole { format!("{}: {}", GROUPS[place.0].entry, knob.field) } else { knob.field.into() };
                    let name = RichText::new(name);
                    let name = if wrong {
                        name.color(RED)
                    } else if now != was {
                        name.color(AMBER)
                    } else {
                        name
                    };
                    ui.add(Label::new(name).truncate().show_tooltip_when_elided(false)).on_hover_ui(|ui| about.explain(ui));
                });
                if about.flag() {
                    let mut on = now > 0.5;
                    if ui.checkbox(&mut on, "").changed() {
                        new = f64::from(u8::from(on));
                    }
                } else {
                    ui.spacing_mut().slider_width = 130.0;
                    let mut value = now;
                    let slider = Slider::new(&mut value, about.least..=about.most).show_value(false).clamping(SliderClamping::Edits);
                    // Most numbers are near the beginning of a wide range.
                    let slider = slider.logarithmic(about.least >= 0.0).smallest_positive(0.01 * about.step());
                    let slider = ui.add(slider).on_hover_ui(|ui| about.explain(ui));
                    if slider.changed() {
                        new = about.dragged(value);
                    }
                    let mut value = now;
                    let field = DragValue::new(&mut value).range(about.least..=about.most).speed(0.25 * about.step_at(now));
                    let field = field.clamp_existing_to_range(false).update_while_editing(false);
                    let field = ui.add(field.custom_formatter(|value, _| about.written(value)));
                    if slider.dragged() || field.dragged() || field.has_focus() {
                        self.held.set(Some(place));
                    }
                    if field.changed() {
                        new = if field.dragged() { about.dragged(value) } else { about.typed(value) };
                    }
                    ui.colored_label(DIM, about.unit);
                }
                if now != was {
                    let older = self.is_older(place, now);
                    let (color, text) = if older { (RED, "newer in the data:") } else { (AMBER, "was") };
                    ui.colored_label(color, format!("{text} {}", about.written(was)));
                    if ui.small_button(if older { "Take it" } else { "Undo" }).clicked() {
                        new = was;
                    }
                }
            });
        });
        if new != now {
            wants.push(Want::Set(vec![(knob, new)]));
        }
    }

    /// The panel with what changed.
    pub fn changes(&mut self, ui: &mut Ui, game: &Definitions, client: &ClientDefinitions, wants: &mut Vec<Want>) {
        let changed = self.changed(game, client);
        // Whoever drags a number over its old value still has it in their hand.
        let listed: BTreeSet<_> = changed.iter().copied().chain(self.was_held).collect();
        let listed: Vec<_> = listed.into_iter().collect();
        let below = 3.0 * ui.spacing().interact_size.y + if self.said.is_some() { 135.0 } else { 0.0 };
        let high = (ui.available_height() - below).max(60.0);
        ScrollArea::vertical().auto_shrink([false, true]).max_height(high).show(ui, |ui| {
            if listed.is_empty() {
                ui.label("All numbers are as in the data.");
            }
            for some in listed.chunk_by(|one, next| one.0 == next.0) {
                self.rows(ui, some, true, game, client, wants);
            }
        });
        ui.separator();
        let older = changed.iter().filter(|place| self.is_older(**place, (at(**place).get)(game, client))).count();
        if older > 0 {
            let text = format!("Saving would also undo what is newer in the data, marked in red: {older}");
            ui.add(Label::new(RichText::new(text).color(RED)).wrap());
        }
        ui.horizontal(|ui| {
            // Which numbers count comes before saving them.
            let (some, idle) = (!changed.is_empty(), self.may_save());
            let save = ui.add_enabled(some && idle, Button::new("Save to the ontology"));
            if save.on_hover_text("Checks everything first, and changes nothing if something is wrong").clicked() {
                wants.push(Want::Save);
            }
            if ui.add_enabled(some && idle, Button::new("Only export")).on_hover_text("Writes them to tuned.json").clicked() {
                wants.push(Want::Export);
            }
            if ui.add_enabled(some, Button::new("Undo all")).clicked() {
                wants.push(Want::Set(changed.iter().map(|place| (at(*place), self.was(*place))).collect()));
            }
            if self.saving.is_some() {
                ui.spinner();
                ui.label("Checking...");
            }
        });
        if let Some((good, said)) = &self.said {
            if !good && ui.small_button("Copy").clicked() {
                ui.ctx().copy_text(said.clone());
            }
            ScrollArea::vertical().id_salt("said").max_height(100.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.add(Label::new(RichText::new(said).color(if *good { AMBER } else { RED })).wrap());
            });
        }
    }

    /// The question which numbers count, when the data changed and somebody had changed them here too.
    pub fn choose(&mut self, ui: &mut Ui, game: &Definitions, client: &ClientDefinitions, wants: &mut Vec<Want>) {
        let Some(coming) = &self.coming else { return };
        let disputed = self.disputed(&coming.numbers, game, client);
        let Some(Coming { numbers, theirs }) = &mut self.coming else { return };
        ui.label("These changed in the data, and you changed them here. Which ones should count?");
        ui.separator();
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            egui::Grid::new("choose").num_columns(3).striped(true).show(ui, |ui| {
                for place in disputed {
                    let knob = at(place);
                    let [mine, new] = [(knob.get)(game, client), (knob.get)(&numbers.0, &numbers.1)];
                    let name = format!("{}: {}", GROUPS[place.0].entry, knob.field);
                    ui.label(name).on_hover_ui(|ui| knob.about.explain(ui));
                    let picked = theirs.contains(&place);
                    if ui.radio(!picked, format!("yours, {}", knob.about.written(mine))).clicked() {
                        theirs.remove(&place);
                    }
                    if ui.radio(picked, format!("the data's, {}", knob.about.written(new))).clicked() {
                        theirs.insert(place);
                    }
                    ui.end_row();
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Take these").clicked() {
                wants.push(Want::Take);
            }
            if ui
                .button("Leave all as it is")
                .on_hover_text("The game goes on with its numbers, and all that differ are under What changed")
                .clicked()
            {
                wants.push(Want::Leave);
            }
        });
    }
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;

    use super::*;

    pub fn read() -> (Definitions, ClientDefinitions) {
        let data = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data"));
        (Definitions::read(data).unwrap(), ClientDefinitions::read(data).unwrap())
    }

    /// The same with some numbers that tests change, so that they hold whatever somebody saves.
    pub fn steady() -> (Definitions, ClientDefinitions) {
        let (mut game, mut client) = read();
        for (entry, field, value) in [
            ("TheDiet", "fullBellyMinutes", 35.0),
            ("TheDiet", "rawIsWorth", 1.0),
            ("TheSheepLife", "fleeMetres", 85.0),
            ("TheSheepLife", "noticeMetres", 230.0),
            ("TheCrashing", "limpShortest", 2.0),
            ("TheCrashing", "limpLongest", 4.5),
        ] {
            (knob(entry, field).set)(&mut game, &mut client, value);
        }
        (game, client)
    }

    pub fn knob(entry: &str, field: &str) -> &'static Knob {
        let group = GROUPS.iter().find(|group| group.entry == entry).unwrap();
        group.knobs.iter().find(|knob| knob.field == field).unwrap()
    }

    #[test]
    fn every_number_can_go_to_both_ends_of_its_range_and_back() {
        let (mut game, mut client) = read();
        let before = (game.clone(), client.clone());
        for knob in GROUPS.iter().flat_map(|group| group.knobs) {
            let old = (knob.get)(&game, &client);
            assert!(
                knob.about.least < knob.about.most && (knob.about.least - 1e-6..=knob.about.most + 1e-6).contains(&old),
                "{}: {old}",
                knob.field
            );
            for (far, end) in [(1e12, knob.about.most), (-1e12, knob.about.least)] {
                for new in [knob.about.dragged(far), knob.about.typed(far)] {
                    (knob.set)(&mut game, &mut client, new);
                    let now = (knob.get)(&game, &client);
                    assert!((now - end).abs() <= 1e-5 * end.abs().max(1.0), "{}: {now} and not {end}", knob.field);
                }
            }
            let one = knob.about.dragged(old + knob.about.step_at(old).max(knob.about.step_at(old + knob.about.step())));
            assert!(one > old || old == knob.about.most, "{}: a step does nothing from {old}", knob.field);
            (knob.set)(&mut game, &mut client, old);
        }
        assert!(before == (game, client), "a number didn't come back");
    }

    #[test]
    fn rules_between_numbers_hold_until_somebody_breaks_one() {
        let (mut game, mut client) = read();
        let broken = |game: &Definitions, client: &ClientDefinitions| -> Vec<String> {
            GROUPS.iter().flat_map(|group| group.broken(game, client).into_iter().map(|rule| group.tells(rule))).collect()
        };
        assert_eq!(broken(&game, &client), Vec::<String>::new());
        let [flees, notices] = ["fleeMetres", "noticeMetres"].map(|field| knob("TheSheepLife", field));
        let far = (notices.get)(&game, &client);
        (flees.set)(&mut game, &mut client, far);
        let told = broken(&game, &client);
        assert!(told.len() == 1 && told[0].starts_with("fleeMetres has to be less than noticeMetres. Sheep walk"), "{told:?}");
        // These two may be the same.
        let [least, most] = ["limpShortest", "limpLongest"].map(|field| knob("TheCrashing", field));
        let (mut game, mut client) = steady();
        let long = (most.get)(&game, &client);
        (least.set)(&mut game, &mut client, long);
        assert!(broken(&game, &client).is_empty());
        (least.set)(&mut game, &mut client, long + 1.0);
        assert_eq!(broken(&game, &client).len(), 1);
    }

    #[test]
    fn data_with_other_entries_is_not_for_this_build() {
        let (game, mut client) = steady();
        assert!(super::super::knobs::fits(&game, &client));
        let one = client.ages[0];
        client.ages.insert(3, one);
        assert!(!super::super::knobs::fits(&game, &client));
        client.ages.truncate(3);
        assert!(!super::super::knobs::fits(&game, &client));
    }

    /// The data changed, and so did two numbers here. One chooses for each, and keeps everything else that is new.
    #[test]
    fn new_numbers_wait_for_a_choice() {
        let (game, client) = steady();
        let mut tune = Tune::new(&game, &client);
        let [belly, raw, flees] =
            [("TheDiet", "fullBellyMinutes"), ("TheDiet", "rawIsWorth"), ("TheSheepLife", "fleeMetres")].map(|(a, b)| knob(a, b));
        let with = |changes: &[(&Knob, f64)]| {
            let (mut game, mut client) = (game.clone(), client.clone());
            changes.iter().for_each(|(knob, value)| (knob.set)(&mut game, &mut client, *value));
            (game, client)
        };
        let mine = with(&[(belly, 31.0), (raw, 1.0625)]);
        assert!(tune.changed(&mine.0, &mine.1).len() == 2 && tune.changed(&game, &client).is_empty());
        // What was saved from here comes back, and somebody else changed another one. Nobody has to choose.
        assert!(tune.comes(mine.clone(), &mine.0, &mine.1).is_some_and(|(data, both)| data == mine && both == mine));
        let (data, both) = tune.comes(with(&[(flees, 61.0)]), &mine.0, &mine.1).unwrap();
        assert!(data == with(&[(flees, 61.0)]) && both == with(&[(belly, 31.0), (raw, 1.0625), (flees, 61.0)]));
        let new = with(&[(belly, 33.0), (flees, 61.0)]);
        assert!(tune.comes(new.clone(), &mine.0, &mine.1).is_none());
        tune.leave(&mine.0, &mine.1);
        assert_eq!(tune.changed(&mine.0, &mine.1).len(), 3, "all that differ from the data, also the one that is old here");
        let older = |tune: &Tune, now: &Numbers| -> Vec<&str> {
            let value = |place: Place| (at(place).get)(&now.0, &now.1);
            everywhere().filter(|place| tune.is_older(*place, value(*place))).map(|place| at(place).field).collect()
        };
        assert_eq!(older(&tune, &mine), ["fleeMetres"], "nobody touched it here, and the other two are changes of one's own");
        let touched = with(&[(belly, 31.0), (raw, 1.0625), (flees, 70.0)]);
        assert!(older(&tune, &touched).is_empty(), "whoever changes it means it");
        assert!(older(&tune, &with(&[(flees, 61.0)])).is_empty(), "it is as in the data");
        tune.renew((game.clone(), client.clone()));
        assert!(tune.comes(new.clone(), &mine.0, &mine.1).is_none());
        let place = everywhere().find(|place| at(*place).field == belly.field).unwrap();
        tune.coming.as_mut().unwrap().theirs.insert(place);
        let (data, both) = tune.chosen(&mine.0, &mine.1).unwrap();
        assert!(data == new && both == with(&[(belly, 33.0), (raw, 1.0625), (flees, 61.0)]));
        tune.renew(data);
        assert_eq!(tune.changed(&both.0, &both.1).len(), 1, "only what stayed from here is still a change");
    }

    #[test]
    fn a_pick_is_only_for_what_is_still_a_question() {
        let (game, client) = steady();
        let mut tune = Tune::new(&game, &client);
        let belly = knob("TheDiet", "fullBellyMinutes");
        let with = |value: f64| {
            let (mut game, mut client) = (game.clone(), client.clone());
            (belly.set)(&mut game, &mut client, value);
            (game, client)
        };
        let mine = with(31.0);
        assert!(tune.comes(with(33.0), &mine.0, &mine.1).is_none());
        let place = everywhere().find(|place| at(*place).field == belly.field).unwrap();
        tune.coming.as_mut().unwrap().theirs.insert(place);
        // Before anybody takes it, the data goes back to what it was.
        let (_, both) = tune.comes((game.clone(), client.clone()), &mine.0, &mine.1).unwrap();
        assert!(both == mine, "the number from here is still there");
    }

    #[test]
    fn nobody_is_asked_about_a_save_of_their_own() {
        let (game, client) = steady();
        let mut tune = Tune::new(&game, &client);
        let belly = knob("TheDiet", "fullBellyMinutes");
        let with = |value: f64| {
            let (mut game, mut client) = (game.clone(), client.clone());
            (belly.set)(&mut game, &mut client, value);
            (game, client)
        };
        tune.saved = Some(with(31.0));
        // It goes on to change while that is being saved.
        let mine = with(32.0);
        let (data, both) = tune.comes(with(31.0), &mine.0, &mine.1).unwrap();
        assert!(data == with(31.0) && both == mine);
        tune.renew(data);
        assert!(tune.comes(with(33.0), &mine.0, &mine.1).is_none(), "what somebody else saves is a question again");
    }

    /// One saves 31, and undoes it before that has come back.
    #[test]
    fn what_changes_during_a_save_stays() {
        let (game, client) = steady();
        let mut tune = Tune::new(&game, &client);
        let (belly, raw) = (knob("TheDiet", "fullBellyMinutes"), knob("TheDiet", "rawIsWorth"));
        let with = |minutes: f64, worth: f64| {
            let (mut game, mut client) = (game.clone(), client.clone());
            (belly.set)(&mut game, &mut client, minutes);
            (raw.set)(&mut game, &mut client, worth);
            (game, client)
        };
        assert!(tune.may_save());
        tune.saved = Some(with(31.0, 1.0625));
        assert!(!tune.may_save(), "the data isn't what it says here until that has come back");
        let mine = with(35.0, 1.0625);
        let (data, both) = tune.comes(with(31.0, 1.0625), &mine.0, &mine.1).unwrap();
        assert!(both == mine, "the undone number stays undone");
        tune.renew(data);
        assert!(tune.may_save() && tune.changed(&mine.0, &mine.1).len() == 1, "and is a change now");
        // Somebody else was faster, so it is a question.
        tune.renew((game.clone(), client.clone()));
        tune.saved = Some(with(31.0, 1.0));
        assert!(tune.comes(with(33.0, 1.0), &mine.0, &mine.1).is_none());
    }

    #[test]
    fn changes_are_exported_as_the_data_has_them() {
        let (mut game, mut client) = steady();
        let tune = Tune::new(&game, &client);
        (knob("TheDiet", "fullBellyMinutes").set)(&mut game, &mut client, 31.5);
        let text = tune.listed(&game, &client);
        assert!(text.contains("\"entry\": \"TheDiet\", \"field\": \"fullBellyMinutes\", \"value\": 31.5, \"was\": 35.0}"), "{text}");
    }

    type Knobs = Vec<(&'static Knob, f64)>;

    /// Every number at both of its ends, and all numbers of a definition there at once.
    #[test]
    fn no_number_breaks_the_game() {
        let mut cases: Vec<(String, Knobs)> = Vec::new();
        for Group { entry, knobs, .. } in GROUPS {
            for most in [false, true] {
                let end = |knob: &'static Knob| (knob, if most { knob.about.most } else { knob.about.least });
                cases.extend(knobs.iter().map(|knob| (format!("{entry}.{} = {}", knob.field, end(knob).1), vec![end(knob)])));
                cases.push((format!("{entry} with all at the {}", if most { "most" } else { "least" }), knobs.iter().map(end).collect()));
            }
        }
        play(&cases);
    }

    /// Two numbers of one definition may meet where one alone does no harm, such as where something begins and where it ends.
    #[test]
    #[ignore = "takes minutes. Run it after a change to a formula or to a range"]
    fn no_two_numbers_break_the_game() {
        let mut cases: Vec<(String, Knobs)> = Vec::new();
        for Group { entry, knobs, .. } in GROUPS {
            for (i, one) in knobs.iter().enumerate() {
                for other in &knobs[i + 1..] {
                    for [a, b] in [
                        [one.about.least, other.about.least],
                        [one.about.most, other.about.most],
                        [one.about.least, other.about.most],
                        [one.about.most, other.about.least],
                    ] {
                        cases.push((format!("{entry}.{} = {a} and {} = {b}", one.field, other.field), vec![(one, a), (other, b)]));
                    }
                }
            }
        }
        play(&cases);
    }

    /// A dragon that climbs, breathes fire and swipes at another one, hovers, dives at a flock and goes for a sheep, two others
    /// that fight each other over a shoal, and one that drinks at the shore beside that. High above, one holds on to the back
    /// of another one, bites it, rakes it and is shaken off, and a third one throws balls of fire at them. All that with other
    /// numbers in each case. They may ruin the game, but they must never stop it, or leave something in a save that is no
    /// number.
    fn play(cases: &[(String, Knobs)]) {
        use crate::abilities::{Rules, states};
        use crate::arrow::{Arrow, Target};
        use crate::duel::Duel;
        use crate::eye::{Eye, Followed};
        use crate::game::Throws;
        use crate::hints::Hints;
        use crate::hotbar::Hotbar;
        use crate::marks::Marks;
        use crate::pools::Pools;
        use crate::throw::{Aim, Sees};
        use dragon_core::PlayerId;
        use flight::Limb;
        use glam::{DVec3, Vec3};
        use protocol::{Command, Order, Steer};
        use rayon::prelude::*;
        use sim::{Land, Reflexes, Simulation};

        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
        let island = std::sync::Arc::new(world::island::Island::load(&assets.join("island")).unwrap());
        let mind = Reflexes(std::sync::Arc::new(flight::Mind::load(assets.join("data/flight.mind")).unwrap()));
        let (game, client) = read();
        let trunks = world::trunks::Trunks::new(&island, &world::nature::Nature::new(&game));
        let land = Land { island: island.clone(), trunks: std::sync::Arc::new(trunks) };
        let send = |command| Order { player: PlayerId(1), command };
        let aim = |x: f32, y: f32| Command::Steer(Steer { aim: Vec3::new(x, y, -1.0).normalize(), ahead: 1.0, ..Default::default() });
        let new = || Simulation::new(land.clone(), mind.clone(), game.clone());
        let begin = || {
            let mut simulation = new();
            let flock = &game.flocks[2];
            let at = DVec3::new(flock.pasture_east, 0.0, flock.pasture_south + 45.0);
            let high = f64::from(island.height(at.x, at.z)) + 14.0;
            // The fight has gone on for a while by then, so both do all that one does in a fight.
            let other = |player, command| Order { player: PlayerId(player), command };
            let shoal = &game.shoals[0];
            let over = |x: f64, z: f64, high: f64| DVec3::new(x, f64::from(island.height(x, z)) + high, z);
            let dry = |x: &f64| island.water(*x, shoal.shoal_south).is_none();
            let shore = (0..400).map(|i| shoal.shoal_east - 0.5 * f64::from(i)).find(dry).unwrap();
            simulation.step(&[
                other(2, Command::Join),
                other(2, Command::Move(over(shoal.shoal_east, shoal.shoal_south, 60.0))),
                other(2, Command::Auto(true)),
                other(3, Command::Join),
                other(3, Command::SetMass(flight::anatomy::HATCHLING)),
                other(3, Command::Move(over(shore - 1.5, shoal.shoal_south, 0.5))),
                other(3, Command::Steer(Steer { aim: Vec3::X, ..Default::default() })),
            ]);
            simulation.step(&[other(2, Command::Duel(Some(0.5 * flight::anatomy::ADULT)))]);
            (0..720).for_each(|_| simulation.step(&[]));
            simulation.step(&[other(3, Command::Hunt(true))]);
            let sky = over(shoal.shoal_east, shoal.shoal_south, 250.0);
            let ahead = |ahead: f32| Command::Steer(Steer { aim: Vec3::NEG_Z, ahead, ..Default::default() });
            (4..7).for_each(|player| simulation.step(&[other(player, Command::Join)]));
            // They fly for a while, and then start again from their places, as fast as they are by then.
            for tick in 0..180 {
                for (player, along, aside) in [(4, 0.0, 0.0), (5, 14.0, 0.0), (6, -8.0, 26.0)] {
                    if tick % 170 == 0 {
                        simulation.step(&[other(player, Command::Move(sky + DVec3::new(aside, 0.0, -along))), other(player, ahead(0.55))]);
                    }
                }
                simulation.step(&[]);
            }
            for tick in 0..60 * 12 {
                let now = simulation.snapshot();
                let [Some(on), Some(under)] = [4, 5].map(|player| now.of(PlayerId(player))) else { panic!("nobody is there") };
                if on.fight.clinch.is_some() {
                    break;
                }
                assert!(tick < 60 * 11, "it never gets hold of the other one");
                let to = (under.pose.position - on.pose.position).as_vec3() + Vec3::new(0.0, 2.6, 1.0);
                let chase = Steer { aim: to.normalize(), ahead: 1.0, burst: true, ..Default::default() };
                simulation.step(&[other(4, Command::Hunt(true)), other(4, Command::Steer(chase))]);
            }
            simulation.step(&[other(4, ahead(0.6))]);
            (0..90).for_each(|_| simulation.step(&[]));
            simulation.step(&[send(Command::Join), send(Command::Move(at.with_y(high))), send(aim(0.0, 0.0))]);
            simulation.step(&[other(7, Command::Join), other(7, Command::Move(at.with_y(high + 20.0))), other(7, aim(0.0, 0.0))]);
            (0..30).for_each(|_| simulation.step(&[]));
            // Another one is right in front of the first one, so fire and claws have somebody to hit.
            let near = simulation.snapshot().of(PlayerId(1)).map(|me| me.pose.position + (me.pose.ahead() * 7.0).as_dvec3()).unwrap();
            simulation.step(&[other(7, Command::Move(near))]);
            // A ball of fire is on its way, and another one grows.
            let to = simulation.snapshot().of(PlayerId(5)).map(|under| under.pose.position);
            (0..30).for_each(|_| simulation.step(&[other(6, Command::Fireball(to))]));
            simulation.save()
        };
        let save = begin();
        let wrong: Vec<String> = cases
            .par_iter()
            .map_init(new, |simulation, (name, knobs)| {
                let (mut game, mut client) = (game.clone(), client.clone());
                knobs.iter().for_each(|(knob, end)| (knob.set)(&mut game, &mut client, *end));
                let (feel, aiming) = (client.camera_feel, game.aiming);
                let play = std::panic::AssertUnwindSafe(|| {
                    simulation.load(&save);
                    let numbers = game.clone();
                    simulation.tune(game);
                    let mut eye = Eye::new(feel, aiming, 0.0);
                    let (mut hints, mut marks) = (Hints::new(&client, &numbers), Marks::new(client.flock_mark));
                    let (mut bar, mut pools, mut arrow) = (Hotbar::new(&client), Pools::new(client.flock_mark), Arrow::default());
                    let (mut duel, rules) = (Duel::new(client.hint_times), Rules::of(&client, &numbers));
                    duel.call(true, false);
                    eye.wheel(3.0);
                    eye.wheel(-1.0);
                    let (mut wrestles, mut ring) = (Eye::new(feel, aiming, 0.0), Aim::default());
                    let throws = Throws { rules: &numbers.fireball, land: &land };
                    let mut said = String::new();
                    let other = |player, command| Order { player: PlayerId(player), command };
                    for tick in 0..100 {
                        let mut orders = match tick {
                            0 => {
                                vec![send(aim(0.1, 0.8)), other(7, aim(0.1, 0.8)), send(Command::Breathe(true)), send(Command::Swipe(true))]
                            }
                            25 => vec![send(Command::Steer(Steer { aim: Vec3::NEG_Z, ..Default::default() }))],
                            60 => vec![send(aim(0.0, -0.3)), send(Command::Hunt(true))],
                            _ => vec![],
                        };
                        // It throws what it has, and charges the next one.
                        orders.push(other(6, Command::Fireball(ring.place().filter(|_| !(20..40).contains(&tick)))));
                        match tick {
                            10 => orders.push(other(4, Command::Bite(true))),
                            12 => orders.push(other(4, Command::Swipe(true))),
                            50 | 70 => orders.push(other(5, Command::Snap(Vec3::X))),
                            _ => {}
                        }
                        simulation.step(&orders);
                        let now = simulation.snapshot();
                        let followed = Followed::new(now.of(PlayerId(1)));
                        // As if it caught something, first with a paw and then with the jaws.
                        let held = [None, Some((Limb::Right, false)), None, Some((Limb::Jaws, true))][tick / 25];
                        eye.follow(now.sheep.first().map(|sheep| sheep.middle()), &followed, 1.0 / 60.0);
                        eye.glance(held, &followed, 1.0 / 60.0);
                        let camera = eye.look(&followed, &island, 1.0 / 60.0);
                        hints.follow(now.of(PlayerId(1)), &now, tick > 60, 1.0 / 60.0);
                        marks.follow(now.of(PlayerId(1)), &now, &camera, 16.0 / 9.0, |_| false, 1.0 / 60.0);
                        let size = [1600.0, 900.0];
                        // What is no number stays that way, so not every tick has to look.
                        let looks = tick % 5 == 4;
                        let (signs, words) = marks.draw(&camera, size);
                        let signs: Vec<_> = signs.iter().map(|sign| (sign.at, sign.size, sign.color, sign.share)).collect();
                        let levels = client.sound_mix;
                        // What the one sees who fights, and the one who drinks.
                        let [fights, drinks] = [2, 3].map(|player| now.of(PlayerId(player)));
                        let foe = Duel::foe(fights, &now);
                        duel.follow(fights, foe, 1.0 / 60.0);
                        eye.watch(foe.map(|foe| foe.pose.position), duel.shake);
                        if tick == 40 {
                            eye.look_around(true);
                            eye.hit(Vec3::new(0.6, 0.8, 0.0), 1.0);
                        }
                        arrow.follow(&camera, 16.0 / 9.0, Target::new(fights, foe), 1.0 / 60.0);
                        pools.follow(drinks, |_| false, 1.0 / 60.0);
                        let (mut there, mut told) = (Vec::new(), duel.lines(size, 700.0));
                        pools.draw(&camera, size, &mut there, &mut told);
                        let slots = fights.map(|me| (me, states(&rules, &client.hotbar_slots, me, &now, None, 1.0)));
                        bar.follow(slots.as_ref(), 1.0 / 60.0);
                        bar.draw(size, slots.as_ref(), Some([800.0, 850.0]));
                        let there: Vec<_> = there.iter().chain(&bar.signs).map(|sign| (sign.at, sign.size, sign.color)).collect();
                        // What the one sees who holds another one, and the one who throws.
                        let [holds, hurls] = [4, 6].map(|player| now.of(PlayerId(player)));
                        let followed = Followed::new(holds);
                        wrestles.wrestle(holds, &now, 1.0 / 60.0);
                        wrestles.glance(None, &followed, 1.0 / 60.0);
                        let over = wrestles.over();
                        let both = wrestles.look(&followed, &island, 1.0 / 60.0);
                        let behind =
                            render::Camera { eye: hurls.map_or(both.eye, |me| me.pose.position + DVec3::new(0.0, 4.0, 22.0)), ..both };
                        ring.follow(hurls.map(|me| Sees { camera: &behind, over, me, shown: &now, throws }), 1.0 / 60.0);
                        let aims: Vec<_> =
                            ring.draw(&behind, size).iter().map(|sign| (sign.at, sign.size, sign.color, sign.share)).collect();
                        if !looks {
                            continue;
                        }
                        said = format!("{now:?} {} {} {} {}", camera.eye, camera.yaw, camera.pitch, camera.view);
                        said += &format!("{signs:?} {words:?} {:?} {levels:?}", hints.lines(size, 700.0));
                        said += &format!("{there:?} {told:?} {:?} {:?}", bar.tiles, bar.lines);
                        said += &format!("{aims:?} {} {} {} {}", both.eye, both.yaw, both.pitch, both.view);
                        if said.contains("NaN") || said.contains("inf") {
                            return said;
                        }
                    }
                    said + &format!("{:?}", simulation.save())
                });
                match std::panic::catch_unwind(play) {
                    Ok(said) if said.contains("NaN") || said.contains("inf") => Some(format!("{name} gives what is no number")),
                    Ok(_) => None,
                    Err(_) => {
                        *simulation = new();
                        Some(format!("{name} stops the game"))
                    }
                }
            })
            .flatten()
            .collect();
        assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }
}
