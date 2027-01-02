//! Ember & Sky. The two reserves belong to the dragon, independently of the slots. A slot is dim if its action
//! can't work now, fills up again after it was used, and gets an amber edge if it is worth it right here. All slots
//! show their keys, also the empty ones, because those never change. Above all that is what one can't see on the dragon.
use defs::Definitions;
use protocol::Dragon;
use render::{Line, Sign, Tile};

use crate::abilities::{State, States, rides};
use crate::badges::{Badges, Worn};
use crate::health::Health;
use crate::hints::AMBER;
use crate::symbols;
use crate::tuning::{Ability, AbilityName, ClientDefinitions, HotbarSlot};

type Color = [f32; 4];
const DARK: Color = [0.008, 0.010, 0.009, 0.97];
const GOLD: Color = [0.51, 0.35, 0.15, 1.0];
const IVORY: Color = [1.0, 0.85, 0.54, 1.0];
const FIRE: Color = [1.0, 0.37, 0.067, 1.0];
const STAMINA: Color = [0.42, 0.84, 0.20, 1.0];
const FOOD: Color = [1.0, 0.70, 0.25, 1.0];
const WATER: Color = [0.21, 0.74, 1.0, 1.0];
const LOW: Color = [1.0, 0.098, 0.035, 1.0];

/// Coordinates in slot widths, relative to the centre of the row.
const GAP: f32 = 0.127;
/// Between the two halves, on top of that.
const APART: f32 = 0.21;
/// From the end of the row to the middle of a dial.
const DIAL: f32 = 0.76;
const TOP: f32 = -0.5 - 0.18 - 0.21;
/// Centre of the scales, above the two meters. Keep their space free when they fade.
const HEALTH: f32 = TOP - 0.66;
/// Centre of the symbols of effects, above the scales, and from one to the next.
const EFFECTS: f32 = HEALTH - 0.68;
const BESIDE: f32 = 0.60;
/// Fraction of screen height below the slots.
const BOTTOM: f32 = 0.03;

pub struct Hotbar {
    slots: Vec<HotbarSlot>,
    abilities: Vec<Ability>,
    pub tiles: Vec<Tile>,
    pub signs: Vec<Sign>,
    pub lines: Vec<Line>,
    /// Upper edge, including the name of the action under the pointer.
    pub top: f32,
    health: Health,
    badges: Badges,
    /// How much each slot calls for its key.
    calls: Vec<f32>,
}

/// How wide a slot is on a screen of so many pixels. All else on the bar follows from it.
fn side([width, height]: [f32; 2]) -> f32 {
    (height / 18.0).max(36.0).min(width / 12.0).min(height / 5.0).floor()
}

fn square([x, y]: [f32; 2], side: f32) -> [f32; 4] {
    [x - side * 0.5, y - side * 0.5, side, side]
}

fn expand([x, y, w, h]: [f32; 4], by: f32) -> [f32; 4] {
    [x - by, y - by, w + 2.0 * by, h + 2.0 * by]
}

impl Hotbar {
    pub fn new(defs: &ClientDefinitions, numbers: &Definitions) -> Self {
        let (slots, abilities) = (defs.hotbar_slots.clone(), defs.abilities.clone());
        let calls = vec![0.0; slots.len()];
        let (health, badges) = (Health::default(), Badges::new(&defs.effect_looks, &numbers.effects));
        Self { slots, abilities, tiles: Vec::new(), signs: Vec::new(), lines: Vec::new(), top: 0.0, health, badges, calls }
    }

    /// Goes on with other slots.
    #[cfg_attr(not(feature = "developer"), allow(dead_code))]
    pub fn tune(&mut self, defs: &ClientDefinitions, numbers: &Definitions) {
        self.badges = Badges::new(&defs.effect_looks, &numbers.effects);
        (self.slots, self.abilities) = (defs.hotbar_slots.clone(), defs.abilities.clone());
        self.calls.resize(self.slots.len(), 0.0);
    }

    /// Half as wide as the whole row, in slots.
    fn half(&self) -> f32 {
        0.5 * (self.slots.len() as f32 * (1.0 + GAP) + APART)
    }

    /// Where the middle of a slot is.
    fn across(&self, i: usize) -> f32 {
        let from_middle = i as f32 - 0.5 * (self.slots.len() - 1) as f32;
        from_middle * (1.0 + GAP) + 0.5 * APART * from_middle.signum()
    }

    /// The name of an ability, or why it can't be used.
    fn name(&self, ability: AbilityName, me: &Dragon) -> String {
        match ability {
            AbilityName::Fire | AbilityName::Fireball if me.recharging => "Recharging".into(),
            AbilityName::Claws if rides(me) => "Rake it and get off".into(),
            _ => self.abilities[ability as usize].caption.clone(),
        }
    }

    fn symbol(&mut self, [x, y]: [f32; 2], size: f32, path: &'static str, color: Color) {
        let size = size.round();
        self.signs.push(Sign {
            at: [x - size * 0.5, y - size * 0.5],
            size,
            color,
            path,
            share: 1.0,
            shadow: false,
            moves: false,
            turn: 0.0,
        });
    }

    fn label(&mut self, [x, y]: [f32; 2], size: f32, text: &str, color: Color) {
        self.lines.push(Line { at: [x, y - 0.60 * size], size, color, middle: true, moves: false, text: text.into() });
    }

    fn frame(&mut self, area: [f32; 4], radius: f32, rim: Color, edge: f32) {
        let mut shade = expand(area, edge * 2.5);
        shade[1] += edge;
        self.tiles.push(Tile::plate(shade, radius + edge * 2.5, [0.0, 0.0, 0.0, 0.55]));
        self.tiles.push(Tile::plate(expand(area, edge * 2.0), radius + edge * 2.0, DARK));
        self.tiles.push(Tile::plate(expand(area, edge), radius + edge, rim));
        self.tiles.push(Tile::plate(area, radius, DARK));
    }

    fn slot(&mut self, at: [f32; 2], side: f32, ability: AbilityName, state: State, calls: f32) {
        let edge = (side * 0.018).max(1.0);
        let radius = side * 0.072;
        let area = square(at, side);
        if calls > 0.0 {
            let [r, g, b] = AMBER;
            self.tiles.push(Tile::plate(expand(area, edge * 4.5), radius + edge * 4.5, [r, g, b, 0.9 * calls]));
        }
        self.frame(area, radius, if state.on { IVORY } else { GOLD }, edge);
        let light = if state.can { 1.0 } else { 0.24 };
        let inner = expand(area, -edge);
        self.tiles.push(Tile::icon(inner, radius - edge, [self.abilities[ability as usize].painting as u8, 0], [light, light, light, 1.0]));
        // What still has to rest is dark, from the top. The bar above says how much fire is left.
        if state.full < 1.0 && ability != AbilityName::Fire {
            let [x, y, w, h] = inner;
            self.tiles.push(Tile::plate([x, y, w, (h * (1.0 - state.full.max(0.0))).round()], 0.0, [0.0, 0.0, 0.0, 0.68]));
        }
    }

    /// The key of a slot, in its lower left corner.
    fn key(&mut self, [left, top, side, _]: [f32; 4], key: &str, on: bool) {
        let [plate, letters] = if on { [IVORY, DARK] } else { [DARK, IVORY] };
        let size = (side * 0.224).round().max(11.0).min(side * 0.26);
        let wide = (size * if key.len() > 1 { 2.68 } else { 1.54 }).round().min(side);
        let high = (size * 1.36).round();
        self.tiles.push(Tile::plate([left, top + side - high, wide, high], side * 0.061, plate));
        self.label([left + wide * 0.5, top + side - high * 0.5], size, key, letters);
    }

    fn dial(&mut self, at: [f32; 2], side: f32, value: f32, icon: &'static str, color: Color) {
        let radius = side * 0.42;
        let rim = if value < 0.2 { LOW } else { GOLD };
        self.frame(square(at, 2.0 * radius), radius, rim, (side * 0.018).max(1.0));
        let ring = |share, tint| Tile::ring(at, radius * 0.92, radius * 0.21, share, tint);
        self.tiles.push(ring(1.0, [0.048, 0.052, 0.045, 1.0]));
        self.tiles.push(ring(value, color));
        self.tiles.push(Tile::ring(at, radius * 0.66, 1.0, 1.0, GOLD));
        self.symbol(at, side * 0.43, icon, color);
    }

    fn meter(&mut self, [x, y]: [f32; 2], side: f32, value: f32, fire: bool) {
        let (icon, color, direction) = if fire { (symbols::FLAME, FIRE, 1.0) } else { (symbols::BOLT, STAMINA, -1.0) };
        let edge = (side * 0.017).max(1.0);
        let radius = side * 0.21;
        let wide = (self.half() - 0.2) * side - 2.0 * radius;
        let h = (side * 0.16).round();
        let start = x + direction * radius;
        let left = if fire { start } else { start - wide };
        let top = y - h * 0.5;
        self.frame([left - edge, top - edge, wide + edge * 2.0, h + edge * 2.0], edge * 2.5, GOLD, edge);
        self.tiles.push(Tile::plate([left, top, wide, h], edge * 1.5, [0.038, 0.04, 0.034, 1.0]));
        let fill = wide * value.clamp(0.0, 1.0);
        if fill > 0.0 {
            let from = if fire { start } else { start - fill };
            self.tiles.push(Tile::plate([from, top, fill, h], edge * 1.5, color));
            self.tiles.push(Tile::plate([from, top, fill, edge * 2.0], edge, [1.0, 1.0, 0.8, 0.43]));
            self.tiles.push(Tile::plate([from, top + 0.65 * h, fill, 0.35 * h], edge, [0.02, 0.01, 0.0, 0.38]));
        }
        if fire {
            for i in 1..5 {
                self.tiles.push(Tile::plate([left + wide * i as f32 / 5.0, top, edge * 1.5, h], 0.0, [0.014, 0.006, 0.0, 0.74]));
            }
        }
        let rim = if value < 0.2 { LOW } else { GOLD };
        self.frame(square([x, y], radius * 2.0), radius, rim, edge);
        self.symbol([x, y], side * 0.33, icon, color);
    }

    fn scales(&mut self, [x, y]: [f32; 2], side: f32) {
        let alpha = self.health.opacity();
        if alpha <= 0.0 {
            return;
        }
        let red = if self.health.low() { LOW } else { [0.92, 0.034, 0.047, 1.0] };
        let tint = |[r, g, b, _]: Color| [r, g, b, alpha];
        let shield = [(x - (self.half() - 0.21) * side).round(), y];
        // Tuck the first notch under the shield and end above the stamina bolt.
        let left = shield[0] + 0.10 * side;
        let right = 2.0 * x - shield[0];
        let h = 2.0 * (side / 6.0).round().max(5.0);
        let scales = self.health.scales();
        let step = (right - left - h * 0.5) / scales.len() as f32;
        for (i, [fill, before]) in scales.into_iter().enumerate() {
            let place = [left + step * i as f32, y - 0.5 * h, step + 0.5 * h, h];
            self.tiles.push(Tile::scale(place, fill, before, tint(red)));
        }
        for (size, color) in [(0.70, DARK), (0.63, IVORY), (0.55, DARK)] {
            self.symbol(shield, side * size, symbols::SHIELD, tint(color));
        }
        self.symbol(shield, side * 0.37, symbols::HEART, tint(red));
        self.symbol(shield, side * 0.37, symbols::GLINT, tint(IVORY));
    }

    /// Something that is on the dragon. The ring is how long it still stays.
    fn badge(&mut self, at: [f32; 2], side: f32, Worn { badge, left, count }: &Worn) {
        let color = if badge.does_good { FOOD } else { LOW };
        let radius = (side * 0.24).round();
        self.frame(square(at, 2.0 * radius), radius, GOLD, (side * 0.014).max(1.0));
        for (share, tint) in [(1.0, [0.048, 0.052, 0.045, 1.0]), (*left, color)] {
            self.tiles.push(Tile::ring(at, radius * 0.94, radius * 0.16, share, tint));
        }
        self.symbol(at, side * 0.27, badge.symbol, if badge.does_good { IVORY } else { color });
        if let Some(count) = count {
            let size = (side * 0.2).round().max(10.0);
            self.label([at[0] + radius * 0.95, at[1] + radius * 0.8], size, &count.to_string(), IVORY);
        }
    }

    /// Lets time pass.
    pub fn follow(&mut self, dragon: Option<&(&Dragon, States)>, seconds: f32) {
        // Only in a fight, or while something hurts.
        let life = dragon.map(|(me, _)| &me.fight).filter(|fight| fight.life < 0.995 || fight.foe.is_some());
        self.health.follow(life.map(|fight| fight.life), seconds);
        for (i, calls) in self.calls.iter_mut().enumerate() {
            let on = dragon.and_then(|(_, states)| states.get(i).copied().flatten()).is_some_and(|(_, state)| state.calls && state.can);
            *calls = (*calls + if on { seconds } else { -seconds } / 0.12).clamp(0.0, 1.0);
        }
    }

    /// Hidden alongside the world markers when using the free camera.
    pub fn draw(&mut self, screen: [f32; 2], dragon: Option<&(&Dragon, States)>, cursor: Option<[f32; 2]>) {
        self.tiles.clear();
        self.signs.clear();
        self.lines.clear();
        self.top = screen[1];
        let Some((me, states)) = dragon else { return };
        let [width, height] = screen;
        let s = side(screen);
        if s < 20.0 {
            return;
        }
        let x = (width * 0.5).round();
        let y = (height - (BOTTOM * height).max(6.0) - s * 0.5).round();
        let at = |dx: f32, dy: f32| [(x + dx * s).round(), (y + dy * s).round()];
        let over = |[a, b]: [f32; 2], w: f32, h: f32| cursor.is_some_and(|[px, py]| (px - a).abs() < w * s && (py - b).abs() < h * s);
        self.scales(at(0.0, HEALTH), s);
        self.top = at(0.0, HEALTH - 0.35)[1] - 3.0;
        let half = self.half();
        let mut hover = None;
        for (i, (state, slot)) in states.iter().zip(self.slots.clone()).enumerate() {
            let centre = at(self.across(i), 0.0);
            let area = square(centre, s);
            let on = if let Some((ability, mut state)) = *state {
                if over(centre, 0.5, 0.5) {
                    hover = Some(self.name(ability, me));
                    state.on = true;
                }
                self.slot(centre, s, ability, state, self.calls[i]);
                state.on
            } else {
                self.frame(area, s * 0.072, [0.26, 0.19, 0.10, 0.85], (s * 0.018).max(1.0));
                false
            };
            self.key(area, &slot.slot_label, on);
        }
        self.symbol([x, y], s * 0.17, symbols::DIAMOND, IVORY);
        for (sign, dial, amount, icon, tint, name, reserve) in [
            (-1.0, "Food", me.fed, symbols::MEAT, FOOD, "Fire charge", me.fuel),
            (1.0, "Water", me.water, symbols::DROP, WATER, "Stamina", me.reserve),
        ] {
            let centre = at(sign * (half + DIAL), 0.0);
            self.dial(centre, s, amount, icon, tint);
            self.meter(at(sign * (half - 0.21), TOP), s, reserve, sign < 0.0);
            if over(centre, 0.44, 0.44) {
                hover = Some(dial.into());
            }
            if over(at(sign * (half + 0.2) * 0.5, TOP), (half - 0.2) * 0.5, 0.21) {
                hover = Some(name.into());
            }
        }
        let worn = self.badges.on(me);
        for (i, one) in worn.iter().enumerate() {
            let centre = at((i as f32 - 0.5 * (worn.len() - 1) as f32) * BESIDE, EFFECTS);
            self.badge(centre, s, one);
            self.top = centre[1] - 0.30 * s;
            if over(centre, 0.5 * BESIDE, 0.5 * BESIDE) {
                hover = Some(one.badge.caption.into());
            }
        }
        if let Some(word) = hover {
            let size = (s * 0.23).round().max(12.0);
            let w = (word.len() as f32 * 0.55 + 1.6) * size;
            let centre = self.top - s * 0.1 - size;
            self.top = centre - 0.85 * size;
            self.tiles.push(Tile::plate([x - w * 0.5, centre - 0.85 * size, w, 1.7 * size], size * 0.28, DARK));
            self.label([x, centre], size, &word, IVORY);
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::abilities::{Rules, states};
    use crate::game::Game;
    use crate::tuning::EffectLook;

    fn game() -> Game {
        Game::for_tests()
    }

    const KEYS: [&str; 8] = ["LMB", "RMB", "Q", "R", "1", "2", "3", "4"];

    fn texts(bar: &Hotbar) -> Vec<&str> {
        bar.lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn six_moves_two_empty_slots_four_resources_and_a_clear_free_camera() {
        let mut game = game();
        let shown = game.pass(0.1);
        let me = game.me(&shown).unwrap();
        let me = Some((me, states(&Rules::of(&game.defs, &game.numbers), &game.defs.hotbar_slots, me, &shown, None, 1.0)));
        let me = me.as_ref();
        let mut bar = Hotbar::new(&game.defs, &game.numbers);
        for size in [[320.0, 240.0], [1280.0, 720.0], [1920.0, 1080.0], [3840.0, 2160.0]] {
            bar.draw(size, me, None);
            assert_eq!(texts(&bar), KEYS);
            assert_eq!(bar.signs.len(), 5);
            let flame = bar.signs.iter().find(|s| s.path == symbols::FLAME).unwrap();
            let centre = flame.at[1] + 0.5 * flame.size;
            let side = side(size);
            let slot_top = (1.0 - BOTTOM) * size[1] - side;
            assert!((slot_top - centre - 0.39 * side).abs() < 2.0);
            for sign in &bar.signs {
                assert!((0..2).all(|i| sign.at[i] > 0.0 && sign.at[i] + sign.size < size[i]));
            }
            let names = ["Bite", "Fire breath", "Dodge with A or D", "Roar", "Fireball", "Claws", "", ""];
            for (i, name) in names.iter().enumerate() {
                let cursor = [size[0] * 0.5 + side * bar.across(i), slot_top + 0.5 * side];
                bar.draw(size, me, Some(cursor));
                assert_eq!(bar.lines.get(8).map_or("", |line| line.text.as_str()), *name);
            }
            let food = bar.signs.iter().find(|s| s.path == symbols::MEAT).unwrap();
            bar.draw(size, me, Some(food.at.map(|p| p + food.size * 0.5)));
            assert_eq!(bar.lines.last().unwrap().text, "Food");
            let water = bar.signs.iter().find(|s| s.path == symbols::DROP).unwrap();
            bar.draw(size, me, Some(water.at.map(|p| p + water.size * 0.5)));
            assert_eq!(bar.lines.last().unwrap().text, "Water");
            bar.draw(size, None, None);
            assert!(bar.tiles.is_empty() && bar.lines.is_empty() && bar.signs.is_empty());
        }
    }

    #[test]
    fn what_one_cannot_see_has_a_symbol_above_the_scales() {
        let mut game = game();
        let shown = game.pass(0.1);
        let mut me = game.me(&shown).unwrap().clone();
        let looks = game.defs.effect_looks.clone();
        let there = |symbol: bool| looks.iter().filter(move |look| look.symbol.is_some() == symbol);
        let on = |look: &EffectLook| protocol::Effect { which: look.looks_of, power: 1.0, left: 1.0 };
        let moves = states(&Rules::of(&game.defs, &game.numbers), &game.defs.hotbar_slots, &me, &shown, None, 1.0);
        let mut bar = Hotbar::new(&game.defs, &game.numbers);
        for size in [[320.0, 240.0], [1920.0, 1080.0]] {
            let mut draw = |effects: Vec<protocol::Effect>, cursor| {
                me.effects = effects;
                bar.draw(size, Some(&(&me, moves.clone())), cursor);
                (bar.signs.len(), bar.top, bar.signs.last().unwrap().at, bar.lines.last().unwrap().text.clone())
            };
            let usual = draw(Vec::new(), None);
            // Flames are on the dragon already.
            assert_eq!(draw(there(false).map(on).collect(), None), usual);
            let some: Vec<_> = there(true).map(on).collect();
            let (signs, top, at, _) = draw(some.clone(), None);
            assert!(signs == usual.0 + some.len() && top < usual.1 && at[1] > top, "{signs} {top}");
            let last = there(true).next_back().unwrap().caption.clone().unwrap();
            let (_, higher, _, word) = draw(some, Some([at[0] + 2.0, at[1] + 2.0]));
            assert!(word == last && higher < top, "{word}");
        }
    }

    #[test]
    fn scales_fade_without_moving_the_slots_or_hints() {
        let mut game = game();
        let shown = game.pass(0.1);
        let mut me = game.me(&shown).unwrap().clone();
        let moves = states(&Rules::of(&game.defs, &game.numbers), &game.defs.hotbar_slots, &me, &shown, None, 1.0);
        for size in [[320.0, 240.0], [1280.0, 720.0], [1920.0, 1080.0], [3840.0, 2160.0]] {
            let mut bar = Hotbar::new(&game.defs, &game.numbers);
            let mut draw = |life, dt| {
                me.fight.life = life;
                let player = (&me, moves.clone());
                bar.follow(Some(&player), dt);
                bar.draw(size, Some(&player), None);
                let heart = bar.signs.iter().find(|sign| sign.path == symbols::HEART);
                if let Some(heart) = heart {
                    assert!(heart.at[1] > bar.top && heart.at[1] + heart.size < bar.lines[0].at[1]);
                }
                (bar.tiles.len(), heart.is_some(), bar.top, bar.lines[0].at)
            };
            let hidden = draw(1.0, 0.2);
            assert!(!hidden.1);
            assert_eq!(draw(0.65, 0.2), (hidden.0 + 10, true, hidden.2, hidden.3));
            assert_eq!(draw(1.0, 0.7), hidden);
        }
    }

    #[test]
    fn slots_keep_their_keys_when_abilities_change_places() {
        let mut game = game();
        let shown = game.pass(0.1);
        let me = game.me(&shown).unwrap();
        let screen = [1920.0, 1080.0];
        let check = |defs: &ClientDefinitions, i: usize, name: Option<&str>| {
            let mut bar = Hotbar::new(defs, &game.numbers);
            let cursor = [960.0 + side(screen) * bar.across(i), (1.0 - BOTTOM) * screen[1] - side(screen) * 0.5];
            bar.draw(
                screen,
                Some(&(me, states(&Rules::of(&game.defs, &game.numbers), &defs.hotbar_slots, me, &shown, None, 1.0))),
                Some(cursor),
            );
            assert_eq!(&texts(&bar)[..KEYS.len()], KEYS);
            assert_eq!(bar.lines.get(KEYS.len()).map(|line| line.text.as_str()), name);
            for (line, slot) in bar.lines.iter().zip(&defs.hotbar_slots) {
                if slot.holds.is_none() {
                    assert_eq!(line.color, IVORY);
                }
            }
        };
        let mut defs = game.defs.clone();
        check(&defs, 0, Some("Bite"));
        (defs.hotbar_slots[0].holds, defs.hotbar_slots[7].holds) = (None, defs.hotbar_slots[0].holds);
        check(&defs, 0, None);
        check(&defs, 7, Some("Bite"));
        defs.hotbar_slots.iter_mut().for_each(|slot| slot.holds = None);
        check(&defs, 7, None);
    }

    #[test]
    #[ignore = "writes a GPU preview to the path in HUD_PREVIEW"]
    fn preview_over_the_lake() {
        use crate::eye::{Eye, Followed};
        use glam::{DVec3, Vec3};
        use protocol::{Command, Steer};
        use render::{Frame, Quality, Renderer};
        let mut game = game();
        let mut bar = Hotbar::new(&game.defs, &game.numbers);
        let size = [1600, 900];
        let mut renderer = Renderer::for_pictures(size, &game.assets, &game.scene, Quality::High.into()).unwrap();
        game.send(Command::Move(DVec3::new(570.0, 65.0, 395.0)));
        let mut eye = Eye::new(game.defs.camera_feel, game.numbers.aiming, 0.0);
        eye.pitch = -0.16;
        game.steer(Steer { aim: Vec3::NEG_Z, ahead: 1.0, burst: true, ..Default::default() });
        game.breathe(true);
        for i in 0..203 {
            if i == 125 {
                game.breathe(false);
            }
            let shown = game.pass(1.0 / 60.0);
            let dragons = game.dragons(1.0 / 60.0, &shown);
            let me = game.me(&shown);
            let followed = Followed::new(me);
            eye.follow(None, &followed, 1.0 / 60.0);
            let camera = eye.look(&followed, &game.scene.island, 1.0 / 60.0);
            if i < 158 {
                continue;
            }
            // Everything that has a symbol.
            let me = me.map(|me| {
                let all = game.numbers.effects.iter().enumerate().filter(|(_, one)| one.makes != [defs::Tag::Burning]);
                let effects = all.map(|(which, one)| protocol::Effect {
                    which: which as u32,
                    power: one.at_most.map_or(1.0, |_| 2.0),
                    left: 0.6 * one.lasts_seconds,
                });
                protocol::Dragon { effects: effects.collect(), ..me.clone() }
            });
            let me =
                me.as_ref().map(|me| (me, states(&Rules::of(&game.defs, &game.numbers), &game.defs.hotbar_slots, me, &shown, None, 1.0)));
            // Show a fresh bite and a partly filled scale in the preview.
            bar.health.follow(Some(if i < 190 { 0.8 } else { 0.65 }), 1.0 / 60.0);
            bar.draw(size.map(|n| n as f32), me.as_ref(), None);
            let frame = Frame {
                camera,
                hour: 11.0,
                time: shown.time,
                weather: &game.weather,
                dragons: &dragons,
                animals: &[],
                fish: &[],
                fires: &[],
                burns: None,
                signs: &bar.signs,
                text: &bar.lines,
            };
            renderer.draw_with_tiles(&frame, &bar.tiles);
        }
        let ([w, h], bytes) = renderer.picture();
        let path = std::env::var_os("HUD_PREVIEW").expect("choose a destination for the preview PNG");
        let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
    }
}
