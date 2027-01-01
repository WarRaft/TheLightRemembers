//! Интерфейс поверх мира: запасы, портреты, досье, реплики, летопись.
//!
//! Рисуется заново каждый кадр; нажатая кнопка сразу возвращает команду.

use crate::produce::Age;
use std::cell::RefCell;
use tlr_sim::fruit::{Prep, State};
use tlr_sim::rhythm::STEPS;
use tlr_sim::song::Theme;
use tlr_sim::spirit::Solace;

use macroquad::prelude::*;
use tlr_sim::lore::Source;
use tlr_sim::society::Grudge;
use tlr_sim::wood::Crown;
use tlr_sim::{
    Belief, Craft, Cut, Food, Guess, Hex, Item, Make, Matter, Piece, Regard, Sap, Sense, Settler, Slots, Tool, Truth,
    Wear, World, world,
};

use crate::figure;
use crate::hint;
use crate::pen::{LINE, Pen};
use crate::produce;
use crate::soil;
use crate::view::{Camera, FLAME, Look, View};

const PALE: Color = Color::new(0.90, 0.86, 0.80, 1.0);
const DIM: Color = Color::new(0.62, 0.58, 0.56, 1.0);
const PAPER: Color = Color::new(0.075, 0.062, 0.078, 0.93);
const GOOD: Color = Color::new(0.50, 0.76, 0.42, 1.0);
const FAIR: Color = Color::new(0.90, 0.72, 0.32, 1.0);
const BAD: Color = Color::new(0.88, 0.36, 0.28, 1.0);
const BRIGHT: Look = Look { brightness: 1.0, warmth: 1.0, tide: 0.0, pure: false };
const PANEL: f32 = 330.0;
/// Строки вкладки «Мир»: знаний много, а влезть должны все, поэтому они умеют сжиматься.
const TRUTH_ROW: f32 = 16.0;
const TIGHT_ROW: f32 = 10.0;
const VAIN_ROW: f32 = 16.0;
const WOOD_ROW: f32 = 20.0;
const SECRET_ROW: f32 = 18.0;
const CRAFT_HEAD: f32 = 27.0;
/// Нижняя полоса: запасы, скорость и подсказка.
const BAR: f32 = 44.0;
const BUTTON: f32 = 34.0;
/// Четыре скорости, звук и вопрос вместе с зазорами.
const BUTTONS: f32 = 6.0 * (BUTTON + 6.0) + 10.0;
/// Высота карточек с портретами.
const CARD: f32 = 62.0;
/// Чем управляет игрок.
const KEYS: [(&str, &str); 11] = [
    ("левая кнопка", "выбрать человека"),
    ("правая кнопка", "позвать выбранного, взять дар"),
    ("она же без выбора", "явить знак: нужен свет"),
    ("Q", "явить знак: копать"),
    ("E", "явить знак: замостить"),
    ("WASD", "двигать карту"),
    ("колесо", "крутить — ближе, нажать — тянуть"),
    ("C", "к костру"),
    ("M", "звук"),
    ("пробел", "пауза"),
    ("1, 2, 3", "скорость"),
];
/// Высота строки с ритмом в карточке.
const TUNE: f32 = 56.0;
/// Сколько последних впечатлений помещается в досье.
const SOUL_LINES: usize = 5;
const LORE_LINES: usize = 9;
const GUESS_LINES: usize = 5;
/// Сколько плодов, что нюхал и щупал, показывать разом.
const SENSE_LINES: usize = 3;
/// Сколько видов еды видно в запасе сразу.
const LARDER: usize = 12;
const MARGIN: f32 = 14.0;

pub enum Command {
    Select(u32),
    Speed(u32),
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Now,
    Soul,
    World,
    Crafts,
    Food,
    Things,
}

pub struct Hud {
    font: Font,
    tab: Tab,
    /// Открыта ли подсказка по управлению.
    help: bool,
    /// Слышно ли игру.
    pub sound: bool,
    /// Занятые интерфейсом места: клики по ним не достаются миру.
    taken: Vec<Rect>,
    clicked: Option<Vec2>,
    /// Подсказка под курсором в этом кадре; первая строка — название.
    hint: RefCell<hint::Lines>,
    /// Где и с какого времени курсор стоит.
    still: (Vec2, f64),
}

/// Кто помогал больному с начала болезни.
fn helpers(world: &World, s: &Settler) -> Option<String> {
    let names: Vec<&str> = s.care.by.iter().filter_map(|&id| world.person(id)).map(|p| p.name).collect();
    (s.ailing() && !names.is_empty()).then(|| format!("Помогают: {}", names.join(", ")))
}

impl Hud {
    pub fn new() -> Self {
        let bytes = include_bytes!("../../../assets/fonts/PTSans-Regular.ttf");
        let font = load_ttf_font_from_bytes(bytes).expect("шрифт вшит в программу");
        Self {
            font,
            tab: Tab::Now,
            help: false,
            sound: true,
            taken: Vec::new(),
            clicked: None,
            hint: RefCell::default(),
            still: (Vec2::ZERO, 0.0),
        }
    }

    /// Находится ли точка на интерфейсе (по прошлому кадру).
    pub fn covers(&self, p: Vec2) -> bool {
        self.taken.iter().any(|r| r.contains(p))
    }

    pub fn draw(
        &mut self,
        world: &mut World,
        view: &View,
        camera: &Camera,
        selected: Option<u32>,
        speed: u32,
    ) -> Option<Command> {
        // До нового кадра помнится, что было занято: под карточкой мир ни о чём не подсказывает.
        let covered = self.covers(mouse_position().into());
        self.taken.clear();
        self.hint.borrow_mut().clear();
        self.clicked = is_mouse_button_pressed(MouseButton::Left).then(|| mouse_position().into());

        self.bubbles(world, view, camera);
        if !covered {
            // О том, что под курсором, спрашивают у ближайшего костра.
            let at = camera.to_plane(mouse_position().into());
            world.visit(nearest_fire(world, Hex::from_plane(at.x, at.y)));
            self.point(world, view, camera);
        }
        // А запасы показывают те, при которых живёт выбранный человек.
        let hearth = selected.and_then(|id| world.person(id)).map_or(Hex::ORIGIN, |s| s.hearth);
        world.visit(hearth);
        let command = self.panels(world, selected.and_then(|id| world.person(id)), speed);
        world.visit(Hex::ORIGIN);
        command
    }

    fn panels(&mut self, world: &World, selected: Option<&Settler>, speed: u32) -> Option<Command> {
        self.chronicle(world);
        self.stock(world);
        let mut command = self.buttons(speed);
        command = self.people(world, selected).or(command);
        self.guard(world);
        self.keys();
        match selected {
            Some(s) => self.dossier(world, s),
            None if world.settlers().is_empty() => self.ending(world),
            None => {}
        }
        self.draw_hint();
        command
    }

    // --- кирпичики ---

    fn text(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        // Буквы растеризуются в физических пикселях, иначе на Retina они мылятся.
        let dpi = screen_dpi_scale();
        let params = TextParams {
            font: Some(&self.font),
            font_size: (size * dpi) as u16,
            font_scale: 1.0 / dpi,
            color,
            ..Default::default()
        };
        draw_text_ex(text, x.round(), y.round(), params);
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        measure_text(text, Some(&self.font), size as u16, 1.0).width
    }

    fn centered(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        self.text(text, x - self.width(text, size) / 2.0, y, size, color);
    }

    fn card(&mut self, r: Rect, edge: Color) {
        self.taken.push(r);
        rounded(Rect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0), 11.0, edge);
        rounded(r, 10.0, PAPER.with_alpha(1.0));
    }

    fn pressed(&self, r: Rect) -> bool {
        self.clicked.is_some_and(|p| r.contains(p))
    }

    fn hovered(&self, r: Rect) -> bool {
        r.contains(mouse_position().into())
    }

    /// Подсказать, если курсор здесь.
    fn tip(&self, r: Rect, lines: impl FnOnce() -> hint::Lines) {
        if self.hovered(r) {
            *self.hint.borrow_mut() = lines();
        }
    }

    /// Подсказка о мире ждёт, пока курсор остановится, чтобы не мелькать на ходу.
    fn point(&mut self, world: &World, view: &View, camera: &Camera) {
        let mouse = Vec2::from(mouse_position());
        if mouse.distance(self.still.0) > 3.0 || is_mouse_button_down(MouseButton::Middle) {
            self.still = (mouse, get_time());
        }
        if get_time() - self.still.1 > 0.25 {
            *self.hint.borrow_mut() = hint::under(world, view, camera.to_plane(mouse));
        }
    }

    fn draw_hint(&self) {
        let lines = self.hint.borrow();
        let Some(title) = lines.first() else { return };
        let mouse = Vec2::from(mouse_position());
        let width = lines[1..].iter().map(|l| self.width(l, 14.0)).fold(self.width(title, 16.0), f32::max) + 24.0;
        let height = 34.0 + 19.0 * (lines.len() - 1) as f32;
        // У края экрана подсказка уходит по другую сторону курсора, а соседей в нижней полосе не закрывает.
        let x = if mouse.x + 16.0 + width > screen_width() { mouse.x - 12.0 - width } else { mouse.x + 16.0 };
        let bar = screen_height() - MARGIN - BAR;
        let y = match mouse.y {
            y if y >= bar => bar - 6.0 - height,
            y if y + 14.0 + height > screen_height() => y - 10.0 - height,
            y => y + 14.0,
        };
        let r = Rect::new(x.max(4.0), y.max(4.0), width, height);
        rounded(Rect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0), 9.0, FLAME.with_alpha(0.45));
        rounded(r, 8.0, PAPER.with_alpha(1.0));
        self.text(title, r.x + 12.0, r.y + 22.0, 16.0, FLAME);
        for (k, line) in lines[1..].iter().enumerate() {
            self.text(line, r.x + 12.0, r.y + 42.0 + 19.0 * k as f32, 14.0, PALE);
        }
    }

    fn gauge(&self, name: &str, level: f32, x: f32, y: f32, width: f32, color: Color) {
        self.text(name, x, y, 15.0, PALE);
        self.tip(Rect::new(x, y - 15.0, width, 20.0), || {
            hint::gauge(name).map(|about| vec![name.into(), about.into()]).unwrap_or_default()
        });
        let bar = Rect::new(x + 104.0, y - 10.0, width - 104.0, 9.0);
        rounded(bar, 4.5, WHITE.with_alpha(0.10));
        let fill = (bar.w * level.clamp(0.0, 1.0)).max(9.0);
        rounded(Rect::new(bar.x, bar.y, fill, bar.h), 4.5, color);
    }

    // --- части ---

    /// Верх нижней полосы.
    fn floor(&self) -> f32 {
        screen_height() - MARGIN - BAR
    }

    /// Текст, который влезает в эту ширину; хвост заменяет многоточие.
    fn clip(&self, text: &str, size: f32, width: f32) -> String {
        let mut line = text.to_string();
        while self.width(&line, size) > width && line.pop().is_some() {
            line.truncate(line.trim_end_matches(['…', ' ']).len());
            line.push('…');
            if line == "…" {
                break;
            }
            let tail = line.trim_end_matches('…').len();
            if self.width(&line, size) > width {
                line.truncate(tail);
            }
        }
        line
    }

    /// Запасы во всю ширину экрана. О костре здесь ни слова: он сам всё показывает.
    fn stock(&mut self, world: &World) {
        // Трава, бамбук и мех узнаются по рисунку, как и всё остальное.
        let soft: Vec<(Item, u32)> = [Item::Fiber, Item::Cane, Item::Pelt, Item::Char, Item::Oil, Item::Lamp]
            .map(|i| (i, world.stock(i)))
            .to_vec();
        let herbs = tlr_sim::Herb::ALL.map(|h| (Item::Herb(h), world.stock(Item::Herb(h))));
        let brews = tlr_sim::Kind::all().map(|k| (Item::Brew(k), world.stock(Item::Brew(k))));
        let sheaves = tlr_sim::Herb::ALL.map(|h| (Item::Sheaf(h), world.stock(Item::Sheaf(h))));
        let soft: Vec<_> = soft.into_iter().chain(herbs).chain(sheaves).chain(brews).collect();
        let soft: Vec<_> = soft.into_iter().filter(|s| s.1 > 0).collect();
        let total: f32 = soft.iter().map(|s| self.width(&s.1.to_string(), 16.0) + 42.0).sum();
        // Еду показывают такой, какая она есть. Названий у неё нет.
        let mut larder = world.provisions();
        larder.sort_by_key(|l| std::cmp::Reverse(l.2));
        // Дерево тоже видно без слов: палки, поленья, брёвна, доски.
        let timber: Vec<(Cut, u32)> = Cut::ALL.map(|c| (c, world.stock(Item::Wood(c)))).to_vec();
        let timber: Vec<_> = timber.into_iter().filter(|t| t.1 > 0 || t.0 == Cut::Stick).collect();
        // И почва: в горке видны все её сорта.
        let earth: Vec<(Matter, u32)> = Matter::ALL.map(|m| (m, world.stock(Item::Cube(m)))).to_vec();
        let earth: Vec<_> = earth.into_iter().filter(|e| e.1 > 0).collect();
        let soils: f32 = earth.iter().map(|e| self.width(&e.1.to_string(), 16.0) + 46.0).sum();
        let woods: f32 = timber.iter().map(|t| self.width(&t.1.to_string(), 16.0) + 42.0).sum();
        // Что не влезло, уходит в «ещё».
        let kinds = larder.len();
        larder.truncate(LARDER);
        let room = screen_width() - BUTTONS - 2.0 * MARGIN;
        let more = loop {
            let rest = kinds - larder.len();
            let more = if rest > 0 { format!("ещё {rest}") } else { String::new() };
            let foods: f32 = larder.iter().map(|l| self.width(&l.2.to_string(), 16.0) + 34.0).sum();
            let tail = if rest > 0 { self.width(&more, 13.0) + 12.0 } else { 0.0 };
            let width = 20.0 + woods + soils + total + foods + tail;
            if width <= room || larder.pop().is_none() {
                break more;
            }
        };
        let top = self.floor();
        self.card(Rect::new(MARGIN, top, screen_width() - 2.0 * MARGIN, BAR), FLAME.with_alpha(0.25));
        let y = top + 28.0;
        let mut x = MARGIN + 24.0;
        let slot = |x: f32, width: f32| Rect::new(x - 14.0, top, width, BAR);
        for (cut, n) in timber {
            let pen = Pen::new(vec2(x + 5.0, y - 5.0), 1.0);
            // В кучке видны все породы, какие в ней есть.
            let breeds = world.stocked_breeds(cut, 3);
            let mid = (breeds.len().max(1) - 1) as f32 / 2.0;
            for (k, breed) in breeds.into_iter().enumerate() {
                let up = vec2(0.0, (k as f32 - mid) * 6.0);
                produce::timber(
                    &pen,
                    (vec2(-11.0, -2.0) + up, vec2(9.0, 2.0) + up),
                    9.0,
                    cut,
                    produce::bark(breed),
                    BRIGHT,
                );
            }
            if n == 0 {
                produce::timber(&pen, (vec2(-11.0, -3.0), vec2(9.0, 3.0)), 12.0, cut, DIM, BRIGHT);
            }
            let n = n.to_string();
            let wide = self.width(&n, 16.0) + 42.0;
            self.tip(slot(x, wide), || hint::stocked(world, Item::Wood(cut)));
            self.text(&n, x + 23.0, y, 16.0, PALE);
            x += wide;
        }
        for (matter, n) in earth {
            let pen = Pen::new(vec2(x + 4.0, y - 6.0), 1.0);
            for (k, c) in world.stocked_cubes(matter, 3).into_iter().enumerate() {
                soil::cube(&pen, vec2(-5.0 + 8.0 * k as f32, 0.0), 6.0, c, BRIGHT);
            }
            let n = n.to_string();
            let wide = self.width(&n, 16.0) + 46.0;
            self.tip(slot(x, wide), || hint::stocked(world, Item::Cube(matter)));
            self.text(&n, x + 23.0, y, 16.0, PALE);
            x += wide;
        }
        for (item, n) in soft {
            let pen = Pen::new(vec2(x + 4.0, y - 5.0), 1.0);
            match item {
                Item::Herb(h) => produce::herb(&pen, vec2(0.0, -11.0), 20.0, h, 0.0, BRIGHT),
                Item::Sheaf(h) => produce::sheaf(&pen, vec2(0.0, 9.0), 20.0, h, 1.0, BRIGHT),
                Item::Oil => produce::oil(&pen, vec2(0.0, -2.0), 10.0, BRIGHT),
                Item::Brew(kind) => produce::cup(&pen, vec2(0.0, 0.0), 10.0, kind, BRIGHT),
                Item::Lamp => produce::lamp(&pen, vec2(0.0, -4.0), 10.0, BRIGHT),
                Item::Char => produce::char_lumps(&pen, vec2(-1.0, -5.0), 6.0, 3, BRIGHT),
                _ => produce::tuft(&pen, item, 11.0, BRIGHT),
            }
            let n = n.to_string();
            let wide = self.width(&n, 16.0) + 42.0;
            self.tip(slot(x, wide), || hint::stocked(world, item));
            self.text(&n, x + 21.0, y, 16.0, PALE);
            x += wide;
        }
        for (food, state, n) in larder {
            food_icon(food, state, vec2(x + 4.0, y - 5.0), 9.0);
            let label = n.to_string();
            let wide = self.width(&label, 16.0) + 34.0;
            self.tip(slot(x, wide), || hint::larder(world, food, state, n));
            self.text(&label, x + 17.0, y, 16.0, PALE);
            x += wide;
        }
        self.text(&more, x - 4.0, y, 13.0, DIM);
    }

    /// Скорость и подсказка: правый край полосы.
    fn buttons(&mut self, speed: u32) -> Option<Command> {
        let (top, left) = (self.floor() + (BAR - BUTTON) / 2.0, screen_width() - MARGIN - BUTTONS);
        let mut command = None;
        let buttons = [
            ("II", Some(0), "Пауза (пробел)"),
            ("×1", Some(1), "Обычная скорость (1)"),
            ("×3", Some(3), "Втрое быстрее (2)"),
            ("×10", Some(10), "Вдесятеро быстрее (3)"),
            ("?", None, "Чем управлять"),
        ];
        let r = Rect::new(left + (BUTTON + 6.0) * 5.0 + 6.0, top, BUTTON, BUTTON);
        self.card(r, if self.hovered(r) { FLAME } else { FLAME.with_alpha(0.25) });
        self.tip(r, || vec![if self.sound { "Звук включён (M)" } else { "Звук выключен (M)" }.into()]);
        note_icon(vec2(r.x + BUTTON / 2.0, r.y + BUTTON / 2.0), self.sound);
        if self.pressed(r) {
            self.sound = !self.sound;
        }
        for (k, (label, value, about)) in buttons.into_iter().enumerate() {
            let r = Rect::new(left + (BUTTON + 6.0) * k as f32 + 6.0, top, BUTTON, BUTTON);
            let on = value.map_or(self.help, |v| v == speed);
            let edge = if on || self.hovered(r) { FLAME } else { FLAME.with_alpha(0.25) };
            self.card(r, edge);
            self.tip(r, || vec![about.into()]);
            self.centered(label, r.x + BUTTON / 2.0, r.y + 22.0, 15.0, if on { FLAME } else { DIM });
            if self.pressed(r) {
                match value {
                    Some(v) => command = Some(Command::Speed(v)),
                    None => self.help = !self.help,
                }
            }
        }
        command
    }

    fn keys(&mut self) {
        if !self.help {
            return;
        }
        let (w, h) = (400.0, 24.0 + 24.0 * KEYS.len() as f32);
        let r = Rect::new(screen_width() - MARGIN - w, self.floor() - 10.0 - h, w, h);
        self.card(r, FLAME.with_alpha(0.25));
        for (k, (key, what)) in KEYS.into_iter().enumerate() {
            let y = r.y + 29.0 + 24.0 * k as f32;
            self.text(key, r.x + 18.0, y, 15.0, FLAME);
            self.text(what, r.x + 150.0, y, 15.0, PALE);
        }
    }

    /// Кто стережёт. Времени здесь нет: его ещё не изобрели.
    fn guard(&mut self, world: &World) {
        let Some(s) = world.watch().and_then(|w| world.person(w.who)) else {
            return;
        };
        let (line, color) = if s.asleep() {
            (format!("Дозор спит: {}", s.name), BAD)
        } else {
            (format!("В дозоре: {}", s.name), PALE)
        };
        let r = Rect::new(MARGIN, MARGIN + CARD + 10.0, self.width(&line, 15.0) + 28.0, 32.0);
        self.card(r, FLAME.with_alpha(0.25));
        self.text(&line, r.x + 14.0, r.y + 21.0, 15.0, color);
    }

    /// Портреты вверху: кто здесь живёт, как настроение и что делает.
    fn people(&mut self, world: &World, selected: Option<&Settler>) -> Option<Command> {
        let mut command = None;
        // Справа всегда оставлено место для карточки, чтобы портреты не прыгали.
        let count = world.settlers().len().max(1) as f32;
        let room = screen_width() - PANEL - 3.0 * MARGIN;
        let wide = ((room - 8.0 * (count - 1.0)) / count).min(212.0);
        for (k, s) in world.settlers().iter().enumerate() {
            let r = Rect::new(MARGIN + (wide + 8.0) * k as f32, MARGIN, wide, CARD);
            let on = selected.is_some_and(|x| x.id == s.id);
            let in_dark = !world.is_safe(s.pos);
            let edge = if on || self.hovered(r) {
                FLAME
            } else if in_dark {
                BAD.with_alpha(0.7)
            } else {
                FLAME.with_alpha(0.25)
            };
            self.card(r, edge);
            self.tip(r, || hint::someone(world, s));
            portrait(s, vec2(r.x + 32.0, r.y + 33.0), 60.0);
            let x = r.x + 66.0;
            let line = wide - 76.0;
            self.text(&self.clip(s.name, 17.0, line), x, r.y + 20.0, 17.0, if on { FLAME } else { PALE });
            let doing = s.dabbling().map_or(s.goal.label(), |p| p.idling());
            self.text(&self.clip(doing, 14.0, line), x, r.y + 38.0, 14.0, DIM);
            let mood = s.mood() / 100.0;
            rounded(Rect::new(x, r.y + 47.0, line, 6.0), 3.0, WHITE.with_alpha(0.10));
            rounded(Rect::new(x, r.y + 47.0, (line * mood).max(6.0), 6.0), 3.0, grade(mood));
            if self.pressed(r) {
                command = Some(Command::Select(s.id));
            }
        }
        command
    }

    fn chronicle(&self, world: &World) {
        for (k, (tick, line)) in world.events().rev().take(6).enumerate() {
            let age = (world.now() - tick) as f32 / world::TICKS_PER_SECOND as f32;
            let alpha = (1.0 - age / 60.0).clamp(0.0, 1.0);
            let y = self.floor() - 14.0 - 21.0 * k as f32;
            self.text(line, MARGIN + 1.0, y + 1.0, 16.0, BLACK.with_alpha(alpha));
            self.text(line, MARGIN, y, 16.0, PALE.with_alpha(alpha));
        }
    }

    fn bubbles(&self, world: &World, view: &View, camera: &Camera) {
        let mut placed: Vec<Rect> = Vec::new();
        let (paper, ink) = (Color::new(0.97, 0.94, 0.87, 1.0), Color::new(0.16, 0.12, 0.12, 1.0));
        for s in world.settlers() {
            if let Some((line, _)) = s.speech {
                let head = camera.to_screen(view.crown(s));
                self.bubble(line, head, (paper, ink), &mut placed);
            }
            if let Some(relish) = s.relish {
                // Еда и сердечко или крест: понятно и без слов.
                let head = camera.to_screen(view.crown(s));
                let mut r = Rect::new(head.x - 25.0, head.y - 38.0, 50.0, 28.0);
                while placed.iter().any(|p| p.overlaps(&r)) {
                    r.y -= 32.0;
                }
                placed.push(r);
                rounded(r, 12.0, paper);
                food_icon(Food::raw(relish.kind), State::Fresh, vec2(r.x + 15.0, r.y + 14.0), 12.0);
                verdict_mark(vec2(r.x + 35.0, r.y + 14.0), relish.likes);
            }
        }
        // Голос из тьмы сам тёмный.
        let (paper, ink) = (Color::new(0.16, 0.13, 0.24, 1.0), Color::new(0.80, 0.76, 0.95, 1.0));
        for s in world.shades() {
            if let Some(name) = s.calls.and_then(|(id, _)| world.person(id)).map(|p| p.name) {
                let head = camera.to_screen(view.shade(s) - vec2(0.0, 1.35));
                self.bubble(&format!("{name}… иди ко мне…"), head, (paper, ink), &mut placed);
            }
        }
    }

    fn bubble(&self, line: &str, head: Vec2, (paper, ink): (Color, Color), placed: &mut Vec<Rect>) {
        let size = 16.0;
        let w = self.width(line, size) + 22.0;
        let mut r = Rect::new(head.x - w / 2.0, head.y - 38.0, w, 28.0);
        // Занято — реплика всплывает выше.
        while placed.iter().any(|p| p.overlaps(&r)) {
            r.y -= 32.0;
        }
        placed.push(r);
        rounded(r, 12.0, paper);
        let (x, y) = (head.x, r.y + r.h - 1.0);
        draw_triangle(vec2(x - 6.0, y), vec2(x + 6.0, y), vec2(x, y + 9.0), paper);
        self.text(line, r.x + 11.0, r.y + 19.0, size, ink);
    }

    fn ending(&self, world: &World) {
        let x = screen_width() / 2.0;
        self.centered("Тьма забыла их всех", x, 130.0, 36.0, PALE);
        let stats = world.stats();
        let line = format!(
            "Сожжено дров: {}.  Разговоров: {}.  Вылазок: {}.  Растаяло теней: {}.  Удержано на краю: {}.",
            stats.burnt, stats.talks, stats.trips, stats.kills, stats.saved
        );
        self.centered(&line, x, 162.0, 18.0, DIM);
        let names: Vec<&str> = world.fallen().iter().map(|f| f.name).collect();
        self.centered(&names.join(", "), x, 190.0, 18.0, PALE);
        self.centered("R: зажечь новый костёр", x, 220.0, 18.0, FLAME);
    }

    fn dossier(&mut self, world: &World, s: &Settler) {
        let (left, top) = (screen_width() - PANEL - MARGIN, MARGIN);
        let part = |n: usize, row: f32| if n > 0 { 33.0 + row * n as f32 } else { 0.0 };
        let height = match self.tab {
            Tab::Now => {
                let ills = (s.cold >= tlr_sim::cold::COUGH) as u32 + (s.gut >= tlr_sim::gut::GRIPE) as u32;
                let ills = ills
                    + (s.wound.is_some() || s.scars > 0) as u32
                    + s.ringed() as u32
                    + helpers(world, s).is_some() as u32
                    + s.sapped.is_some() as u32
                    + s.treated().is_some() as u32;
                372.0 + 21.0 * (s.plan.len().min(7) + s.options.len().min(5)) as f32 + 21.0 * ills as f32
            }
            Tab::Soul => {
                let grudges = sorest(s).count();
                let sore = if grudges > 0 { 31.0 + 36.0 * grudges as f32 } else { 0.0 };
                let people = world.settlers().len().saturating_sub(1);
                let solace = s.solace_known().map(|k| k.1 >= 1.0).collect::<Vec<_>>();
                let lines = solace.contains(&true) as u32
                    + solace.contains(&false) as u32
                    + (s.ardour > 0.25) as u32
                    + s.song.is_some() as u32
                    + !world.sung_names(s).is_empty() as u32
                    + s.reckoning.burned as u32
                    + s.superstitions().count() as u32
                    + s.customs().count() as u32
                    + s.pacts().count() as u32
                    + world.estranged(s).is_some() as u32
                    + world.at_odds(s).is_some() as u32
                    + s.view_of_spirit().is_some() as u32
                    + s.rites().count() as u32
                    + s.cures().count() as u32
                    + (s.heals || s.healer.is_some()) as u32
                    + (s.revered || s.seer.is_some()) as u32;
                370.0 + 19.0 * lines as f32 + 21.0 * s.moodlets.len().min(moods(s)) as f32 + 36.0 * people as f32 + sore
            }
            Tab::Things => 468.0 + part(s.embers.len(), WOOD_ROW),
            Tab::World => 142.0 + part(worldly(s), truth_row(s)) + part(vain(s).len(), VAIN_ROW),
            Tab::Crafts => {
                let known = s.truths.iter().filter(|t| t.0.of_craft()).count();
                148.0
                    + if s.tune.is_some() { TUNE } else { 0.0 }
                    + part(known, TRUTH_ROW)
                    + part(s.assays.len(), WOOD_ROW)
                    + part(artisans(world, s).count(), TRUTH_ROW)
                    + begun(s).map(|c| 33.0 + SECRET_ROW * c.aspects().len() as f32).sum::<f32>().max(CRAFT_HEAD)
            }
            Tab::Food => {
                let (guesses, known) = (guesses(world, s).len(), lore_lines(world, s));
                let sensed = sensed(world, s).len();
                let empty = if guesses + known + sensed == 0 { 33.0 } else { 0.0 };
                let palates = palates(world, s).len();
                142.0
                    + 22.0 * own_tastes(s).len() as f32
                    + 11.0
                    + part(palates, 18.0)
                    + part(guesses, 37.0)
                    + part(sensed, 37.0)
                    + part(known, 37.0)
                    + empty
            }
        };
        self.card(Rect::new(left, top, PANEL, height), FLAME.with_alpha(0.35));
        let (x, width) = (left + 18.0, PANEL - 36.0);

        portrait(s, vec2(x + 36.0, top + 48.0), 82.0);
        self.text(s.name, x + 86.0, top + 36.0, 25.0, FLAME);
        let nature = format!("{}, {}", s.traits[0].label(), s.traits[1].label());
        self.text(&nature, x + 86.0, top + 56.0, 14.0, DIM);
        self.text(&wish(s), x + 86.0, top + 75.0, 14.0, PALE);

        let tabs = [
            (Tab::Now, "Сейчас", "Чем занят, чего хочет и что нужно телу"),
            (Tab::Soul, "Душа", "Характер, настроение и отношения"),
            (Tab::World, "Мир", "Что узнал о мире и от кого"),
            (Tab::Crafts, "Дело", "Что умеют руки"),
            (Tab::Food, "Еда", "Вкусы, догадки и что пробовал"),
            (Tab::Things, "Вещи", "Одежда, инструменты, постель и дрова"),
        ];
        // Ширина вкладки — по слову, остаток строки делят поровну.
        let words: f32 = tabs.iter().map(|t| self.width(t.1, 15.0)).sum();
        let spare = (width - words) / tabs.len() as f32;
        let mut left = x;
        for (tab, label, about) in tabs {
            let r = Rect::new(left, top + 94.0, self.width(label, 15.0) + spare - 4.0, 28.0);
            left += r.w + 4.0;
            let on = self.tab == tab;
            let fill = if on {
                0.22
            } else if self.hovered(r) {
                0.12
            } else {
                0.05
            };
            rounded(r, 8.0, FLAME.with_alpha(fill));
            self.tip(r, || vec![about.into()]);
            self.centered(label, r.x + r.w / 2.0, r.y + 19.0, 15.0, if on { FLAME } else { DIM });
            if self.pressed(r) {
                self.tab = tab;
            }
        }
        let y = top + 148.0;
        match self.tab {
            Tab::Now => self.tab_now(world, s, x, y, width),
            Tab::Soul => self.tab_soul(world, s, x, y, width),
            Tab::World => self.tab_world(world, s, x, y),
            Tab::Crafts => self.tab_crafts(world, s, x, y, width),
            Tab::Food => self.tab_food(world, s, x, y, width),
            Tab::Things => self.tab_things(world, s, x, y, width),
        }
    }

    fn tab_now(&self, world: &World, s: &Settler, x: f32, mut y: f32, width: f32) {
        for (name, slot) in [("Ноги", Slots::LEGS), ("Руки", Slots::HANDS), ("Голова", Slots::HEAD)] {
            let doing = s.doing(slot);
            let text = doing.map_or("свободно".into(), |a| format!("{} — {}", a.verb(), a.object(world)));
            self.text(name, x, y, 15.0, PALE);
            let color = if doing.is_some() { FLAME } else { DIM.with_alpha(0.6) };
            self.text(&text, x + 70.0, y, 15.0, color);
            y += 21.0;
        }
        y += 14.0;
        self.text("План", x, y, 14.0, DIM);
        y += 21.0;
        for (k, action) in s.plan.iter().take(7).enumerate() {
            let color = if k == 0 { PALE } else { DIM };
            draw_circle(x + 4.0, y - 5.0, 3.0, if k == 0 { FLAME } else { DIM.with_alpha(0.5) });
            self.text(&format!("{} — {}", action.verb(), action.object(world)), x + 16.0, y, 15.0, color);
            y += 21.0;
        }
        y += 14.0;
        self.text("Желания", x, y, 14.0, DIM);
        y += 21.0;
        let best = s.options.first().map_or(1.0, |o| o.1).max(0.01);
        for (k, (goal, score)) in s.options.iter().take(5).enumerate() {
            self.tip(Rect::new(x, y - 15.0, width, 20.0), || {
                vec!["Желание".into(), "Чем длиннее полоска, тем сильнее хочется. Делают верхнее".into()]
            });
            self.text(goal.label(), x, y, 15.0, if k == 0 { PALE } else { DIM });
            let bar = Rect::new(x + 170.0, y - 9.0, width - 170.0, 7.0);
            rounded(bar, 3.5, WHITE.with_alpha(0.08));
            let fill = (bar.w * (score / best).clamp(0.0, 1.0)).max(7.0);
            let color = if k == 0 { FLAME } else { DIM.with_alpha(0.7) };
            rounded(Rect::new(bar.x, bar.y, fill, bar.h), 3.5, color);
            y += 21.0;
        }
        y += 14.0;
        // Полная полоска — всё хорошо, у всех нужд одинаково.
        let needs = [
            ("Здоровье", s.health),
            ("Сытость", 100.0 - s.hunger),
            ("Бодрость", 100.0 - s.fatigue),
            ("Тепло", 100.0 - s.chill),
        ];
        for (name, value) in needs {
            self.gauge(name, value / 100.0, x, y, width, grade(value / 100.0));
            y += 21.0;
        }
        if s.cold >= tlr_sim::cold::COUGH {
            // Название болезни игрок узнаёт вместе с людьми: пока его никто не понял, видны только признаки.
            let known = world.settlers().iter().any(|o| o.holds(Truth::ColdPasses));
            let line = if known {
                "Простуда: проходит в тепле и покое"
            } else {
                "Кашляет и зябнет"
            };
            self.text(line, x, y + 4.0, 15.0, PALE);
            y += 20.0;
        }
        if s.gut >= tlr_sim::gut::GRIPE {
            let known = |t| world.settlers().iter().any(|o| o.holds(t));
            let line = match (known(Truth::RotGripes), known(Truth::StillGripes)) {
                (true, true) => "Больной живот: от гнилого или стоячей воды",
                (true, false) => "Больной живот: такое бывает от гнилого",
                (false, true) => "Больной живот: бывает от стоячей воды",
                (false, false) => "Держится за живот, бледнеет",
            };
            self.text(line, x, y + 4.0, 15.0, PALE);
            y += 20.0;
        }
        if let Some(w) = s.wound {
            let known = |t| world.settlers().iter().any(|o| o.holds(t));
            let line = match (w.sore(), w.clean()) {
                (true, _) if known(Truth::DirtFesters) => "Рана воспалилась: в неё попала грязь",
                (true, _) => "Рана на руке покраснела и горит",
                (false, true) => "Рана на руке чистая, затягивается",
                (false, false) if known(Truth::DirtFesters) => "Рана на руке грязная, может воспалиться",
                (false, false) if known(Truth::WashHeals) => "Рана на руке, её стоит промыть",
                (false, false) => "Рана на руке, в ней грязь",
            };
            self.text(line, x, y + 4.0, 15.0, PALE);
            y += 20.0;
        } else if s.scars > 0 {
            let line = if s.scars == 1 {
                "На руке шрам".into()
            } else {
                format!("Шрамов на руках: {}", s.scars)
            };
            self.text(&line, x, y + 4.0, 15.0, PALE);
            y += 20.0;
        }
        if s.ringed() {
            let known = world.settlers().iter().any(|o| o.holds(Truth::BaldItches));
            let line = if known {
                "Лишай на руке: от плешивого зверя"
            } else {
                "На руке красное кольцо, оно чешется"
            };
            self.text(line, x, y + 4.0, 15.0, PALE);
            y += 20.0;
        }
        if let Some(sap) = s.sapped {
            let line = match sap {
                Sap::Hunger => "Тает на глазах: болеет и голодает",
                Sap::Cold => "Тает на глазах: болеет и мёрзнет",
            };
            self.text(line, x, y + 4.0, 15.0, FLAME);
            y += 20.0;
        }
        if let Some((remedy, ail)) = s.treated() {
            let line = format!("Лечение {}: {}", ail.against(), remedy.label());
            // Длинная строка сжимается ровно настолько, чтобы влезть.
            let size = 15.0 * (width / self.width(&line, 15.0)).min(1.0);
            self.text(&line, x, y + 4.0, size, PALE);
            y += 20.0;
        }
        if let Some(line) = helpers(world, s) {
            let size = if self.width(&line, 15.0) > width { 12.0 } else { 15.0 };
            self.text(&line, x, y + 4.0, size, FLAME);
        }
    }

    fn tab_soul(&self, world: &World, s: &Settler, x: f32, mut y: f32, width: f32) {
        let [first, second] = s.creed();
        self.text(&format!("Дорожит: {}, {}", first.label(), second.label()), x, y, 15.0, PALE);
        y += 22.0;
        let [first, second] = s.leanings();
        let leanings = format!("По душе: {}, {}", first.label(), second.label());
        // Длинная пара не влезает в строку и печатается мельче.
        let size = if self.width(&leanings, 15.0) > width { 12.0 } else { 15.0 };
        self.text(&leanings, x, y, size, PALE);
        y += 22.0;
        let (line, color) = match s.favourite {
            Some(p) => (format!("Любимое занятие: {}", p.label()), FLAME),
            None => ("Любимого занятия пока нет".into(), DIM),
        };
        self.text(&line, x, y, 15.0, color);
        y += 27.0;
        let feelings = [
            ("Настроение", s.mood()),
            ("Выдержка", 100.0 - s.strain),
            ("Общение", 100.0 - s.loneliness),
            ("Интерес", 100.0 - s.boredom),
        ];
        for (name, value) in feelings {
            self.gauge(name, value / 100.0, x, y, width, grade(value / 100.0));
            y += 21.0;
        }
        // Что человек узнал о себе: чем спасаться, когда тяжело.
        let known: Vec<_> = s.solace_known().collect();
        if !known.is_empty() {
            let (good, bad): (Vec<_>, Vec<_>) = known.iter().partition(|k| k.1 >= 1.0);
            let names = |v: &[&(Solace, f32)]| v.iter().map(|k| k.0.label()).collect::<Vec<_>>().join(", ");
            if !good.is_empty() {
                self.text(&self.clip(&format!("Помогает: {}", names(&good)), 14.0, width), x, y, 14.0, GOOD);
                y += 19.0;
            }
            if !bad.is_empty() {
                self.text(&self.clip(&format!("Не помогает: {}", names(&bad)), 14.0, width), x, y, 14.0, FAIR);
                y += 19.0;
            }
        }
        if s.ardour > 0.25 {
            let line = if s.misses_music() {
                "Любит музыку и скучает по ней"
            } else {
                "Любит музыку"
            };
            self.text(line, x, y, 14.0, if s.misses_music() { FAIR } else { PALE });
            y += 19.0;
        }
        if let Some(song) = s.song {
            let words = song.theme.line().trim_end_matches('…');
            let line = match song.theme {
                Theme::Fallen(name) => format!("Поёт «{words}» — в память: {name}"),
                _ => format!("Поёт «{words}»"),
            };
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        let sung = world.sung_names(s);
        if !sung.is_empty() {
            let line = format!("Помнит песни тех, кого нет: {}", sung.join(", "));
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        if s.reckoning.burned {
            let line = match s.reckoning.songs {
                Some((n, theme)) => {
                    let times = tlr_sim::reckon::times(n);
                    format!("Уголь открывают, отпев «{}» {times}", theme.line().trim_end_matches('…'))
                }
                None => "Уголь открывают, выждав на глаз".to_string(),
            };
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        for (verdict, what) in s.superstitions() {
            self.text(&self.clip(&format!("{verdict}: {what}"), 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        for (verdict, h) in s.customs() {
            let line = format!("{verdict}: {} {}", h.occasion.label(), h.way.label());
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        for (verdict, rule) in s.pacts() {
            self.text(&self.clip(&format!("{verdict}: {rule}"), 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        if let Some(line) = s.view_of_spirit() {
            self.text(line, x, y, 14.0, PALE);
            y += 19.0;
        }
        for (verdict, way) in s.rites() {
            let line = format!("{verdict}: дух добр, когда {}", way.label());
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        for (verdict, remedy, ail) in s.cures() {
            let line = format!("{verdict}: {} помогает {}", remedy.label(), ail.against());
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        if s.heals {
            let line = format!("Лечит людей, просят о помощи: {}", world.patients_of(s.id));
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        } else if let Some(name) = s.healer.and_then(|id| world.name_of(id)) {
            self.text(&self.clip(&format!("О лечении спрашивает: {name}"), 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        if s.revered {
            let line = format!("Толкует волю духа, спрашивают: {}", world.asked_by(s.id));
            self.text(&self.clip(&line, 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        } else if let Some(name) = s.seer.and_then(|id| world.name_of(id)) {
            self.text(&self.clip(&format!("О духе спрашивает: {name}"), 14.0, width), x, y, 14.0, PALE);
            y += 19.0;
        }
        if let Some(name) = world.at_odds(s) {
            self.text(&self.clip(&format!("Спорит о духе: {name}"), 14.0, width), x, y, 14.0, FAIR);
            y += 19.0;
        }
        if let Some(name) = world.estranged(s) {
            self.text(
                &self.clip(
                    &format!("Живёт порознь из-за {}: {name}", if s.schism { "веры" } else { "обиды" }),
                    14.0,
                    width,
                ),
                x,
                y,
                14.0,
                FAIR,
            );
            y += 19.0;
        }
        y += 12.0;
        self.text("На душе", x, y, 14.0, DIM);
        y += 21.0;
        for m in s.moodlets.iter().rev().take(moods(s)) {
            let color = if m.value >= 0.0 { GOOD } else { BAD };
            self.text(m.label, x, y, 15.0, PALE);
            let value = format!("{:+.0}", m.value);
            self.text(&value, x + width - self.width(&value, 15.0), y, 15.0, color);
            y += 21.0;
        }
        y += 12.0;
        self.text("Отношения", x, y, 14.0, DIM);
        for (k, name) in ["симпатия", "доверие", "уважение"].into_iter().enumerate() {
            self.centered(name, x + 206.0 + (k as f32 - 1.0) * 62.0, y, 11.0, DIM);
        }
        y += 21.0;
        for o in world.settlers().iter().filter(|o| o.id != s.id) {
            let r = world.regard(s.id, o.id);
            self.text(o.name, x, y, 15.0, PALE);
            let kinds = [
                (r.liking, "Симпатия: насколько приятно быть рядом"),
                (r.trust, "Доверие: насколько верит словам и идёт следом во тьму"),
                (r.respect, "Уважение: насколько ценит сделанное"),
            ];
            for (k, (value, about)) in kinds.into_iter().enumerate() {
                // Полоска растёт из середины: вправо хорошее, влево плохое.
                let middle = x + 206.0 + (k as f32 - 1.0) * 62.0;
                let bar = Rect::new(middle - 26.0, y - 9.0, 52.0, 7.0);
                self.tip(Rect::new(bar.x, y - 15.0, bar.w, 20.0), || {
                    vec![format!("{} и {}", s.name, o.name), about.into(), format!("{value:+.0} из 100")]
                });
                rounded(bar, 3.5, WHITE.with_alpha(0.08));
                let half = 26.0 * value / 100.0;
                let color = if value >= 0.0 { GOOD } else { BAD };
                draw_rectangle(middle + half.min(0.0), bar.y, half.abs().max(1.0), bar.h, color);
            }
            y += 16.0;
            self.text(tie(r), x + 10.0, y, 12.0, DIM);
            y += 20.0;
        }
        if s.grudges.is_empty() {
            return;
        }
        y += 10.0;
        self.text("Обиды", x, y, 14.0, DIM);
        y += 21.0;
        for g in sorest(s) {
            let name = world.person(g.by).map_or("", |p| p.name);
            let times = if g.times > 1 { format!(", раз: {}", g.times) } else { String::new() };
            self.text(&format!("{name}: {}", g.deed.judgement().label), x, y, 14.0, PALE);
            y += 16.0;
            let source = match g.told_by.and_then(|id| world.person(id)) {
                Some(p) => format!("с чужих слов ({})", p.name),
                None => "своими глазами".into(),
            };
            let said = if g.aired > 0 { ", высказано в лицо" } else { "" };
            self.text(&format!("{source}{times}{said}"), x + 10.0, y, 12.0, DIM);
            y += 20.0;
        }
    }

    /// Что человек знает о мире. Чужих знаний здесь нет, а чего не знает никто,
    /// того не узнает и игрок.
    fn tab_world(&self, world: &World, s: &Settler, x: f32, mut y: f32) {
        let row = truth_row(s);
        let (big, small) = (13.0 * row / TRUTH_ROW, 11.0 * row / TRUTH_ROW);
        if !s.truths.is_empty() {
            self.text("Знает о мире", x, y, 14.0, DIM);
            y += 22.0;
            for (truth, from) in s.truths.iter().filter(|t| !t.0.futile() && !t.0.of_craft()) {
                let (what, how) = truth.label();
                let line = format!("{what} = {how}");
                self.text(&line, x, y, big, PALE);
                let from = match from {
                    Source::Before => "с самого начала".into(),
                    Source::Seen => "свой опыт".into(),
                    Source::Told(id) => source(world, Some(*id)),
                    Source::Carved(id) => carved_by(world, *id),
                };
                self.text(&from, x + self.width(&line, big) + 10.0, y, small, DIM);
                y += row;
            }
            y += 11.0;
        }
        let vain = vain(s);
        if !vain.is_empty() {
            self.text("Пробовать незачем", x, y, 14.0, DIM);
            y += 22.0;
            for line in vain {
                self.text(&line, x, y, 12.0, DIM);
                y += VAIN_ROW;
            }
        }
    }

    fn woods(&self, world: &World, s: &Settler, x: f32, mut y: f32) {
        if !s.embers.is_empty() {
            self.text("Знает о дровах", x, y, 14.0, DIM);
            y += 22.0;
            for e in &s.embers {
                let at = vec2(x + 10.0, y + 3.0);
                draw_line(at.x, at.y + 8.0, at.x, at.y, 4.0, BRIGHT.paint(produce::bark(e.breed)));
                let leaves = BRIGHT.paint(produce::foliage(e.breed));
                match e.breed.crown {
                    Crown::Sharp => {
                        draw_triangle(at + vec2(-7.0, 3.0), at + vec2(7.0, 3.0), at - vec2(0.0, 10.0), leaves)
                    }
                    Crown::Round => draw_circle(at.x, at.y - 3.0, 6.5, leaves),
                }
                let line = format!("= {}", e.heat.label());
                self.text(&line, x + 28.0, y + 4.0, 14.0, PALE);
                self.text(&source(world, e.told_by), x + 38.0 + self.width(&line, 14.0), y + 4.0, 12.0, DIM);
                y += WOOD_ROW;
            }
        }
    }

    /// Круг ритма точками: глухие внизу, звонкие над ними.
    fn tune(&self, world: &World, s: &Settler, x: f32, y: f32, width: f32) {
        let Some(tune) = s.tune else { return };
        self.text("Ритм в голове", x, y, 14.0, DIM);
        let now = s.drumming().map(|d| (s.beat(), d.1));
        let beats = now.map_or(tune.beats, |n| n.1);
        let step = width / STEPS as f32;
        for k in 0..STEPS {
            let at = vec2(x + step * (k as f32 + 0.5), y + 24.0);
            let lit = now.is_some_and(|n| n.0 == k);
            let color = if lit { FLAME } else { PALE };
            match (beats.strikes(k), beats.deep(k)) {
                (true, true) => draw_circle(at.x, at.y + 5.0, 5.5, color),
                (true, false) => draw_circle(at.x, at.y - 6.0, 3.5, color),
                _ => draw_circle(at.x, at.y, 1.5, if lit { FLAME } else { DIM.with_alpha(0.5) }),
            }
        }
        let from = if tune.by == s.id {
            "Придумано самостоятельно".into()
        } else {
            source(world, Some(tune.by))
        };
        self.tip(Rect::new(x, y - 13.0, width, TUNE), || {
            vec!["Большие точки — глухие удары, малые — звонкие".into(), from, "Что приедается, то переделывают".into()]
        });
    }

    /// Секреты ремёсел: что помнит, насколько твёрдо и что уже отверг.
    fn tab_crafts(&self, world: &World, s: &Settler, x: f32, mut y: f32, width: f32) {
        if s.tune.is_some() {
            self.tune(world, s, x, y, width);
            y += TUNE;
        }
        let begun: Vec<Craft> = begun(s).collect();
        if begun.is_empty() {
            self.text("Ещё не брался ни за какое ремесло", x, y, 14.0, DIM);
            y += CRAFT_HEAD;
        }
        for craft in begun {
            let master = s.master_of(craft);
            self.text(craft.label(), x, y, 14.0, if master { FLAME } else { DIM });
            if master {
                self.text("мастер", x + self.width(craft.label(), 14.0) + 10.0, y, 12.0, FLAME);
            }
            y += 20.0;
            for &aspect in craft.aspects() {
                let known = s.knacks.iter().find(|k| k.aspect == aspect && k.right());
                let wrong: Vec<_> = s.knacks.iter().filter(|k| k.aspect == aspect && !k.right()).collect();
                let (line, color, from) = match (known, wrong.first()) {
                    (Some(k), _) => (format!("{}: {}", aspect.label(), aspect.way(0).0), PALE, k.from),
                    (None, Some(k)) => {
                        let not: Vec<_> = wrong.iter().map(|k| format!("не {}", aspect.way(k.choice).0)).collect();
                        (format!("{}: {}", aspect.label(), not.join(", ")), FAIR, k.from)
                    }
                    // О тонкости, на которой ещё не споткнулись, не подозревают.
                    _ => continue,
                };
                let room = width - 60.0;
                self.text(&self.clip(&line, 13.0, room), x, y, 13.0, color);
                self.tip(Rect::new(x, y - 13.0, width, SECRET_ROW), || {
                    let from = match from {
                        Source::Told(id) => source(world, Some(id)),
                        Source::Carved(id) => carved_by(world, id),
                        _ => "свой опыт".into(),
                    };
                    let mut lines = vec![line.clone(), format!("Откуда: {from}")];
                    lines.extend(known.map(|_| format!("Что выходит: {}", aspect.way(0).1)));
                    lines.extend(wrong.iter().map(|k| aspect.way(k.choice)).map(|(how, end)| format!("{how} — {end}")));
                    if known.is_some() || !wrong.is_empty() {
                        lines.push("Полоска тает: без дела секрет забывается".into());
                    }
                    lines
                });
                if let Some(k) = known.or(wrong.first().copied()) {
                    let left = s.freshness(k, world.now());
                    let bar = Rect::new(x + width - 50.0, y - 8.0, 50.0, 6.0);
                    rounded(bar, 3.0, WHITE.with_alpha(0.10));
                    rounded(Rect::new(bar.x, bar.y, (bar.w * left).max(6.0), bar.h), 3.0, grade(left));
                }
                y += SECRET_ROW;
            }
            y += 13.0;
        }
        // Кому доверит дело, за которое сам не возьмётся.
        let trusted: Vec<_> = artisans(world, s).collect();
        if !trusted.is_empty() {
            self.text("Знает, кто умеет", x, y, 14.0, DIM);
            y += 22.0;
            for (craft, name) in trusted {
                self.text(&format!("{}: {name}", craft.label().to_lowercase()), x, y, 13.0, PALE);
                y += TRUTH_ROW;
            }
            y += 11.0;
        }
        let known: Vec<_> = s.truths.iter().filter(|t| t.0.of_craft()).collect();
        if !known.is_empty() {
            self.text("Что из чего выходит", x, y, 14.0, DIM);
            y += 22.0;
            for (truth, _) in known {
                let (what, how) = truth.label();
                self.text(&format!("{what} = {how}"), x, y, 13.0, PALE);
                y += TRUTH_ROW;
            }
            y += 11.0;
        }
        if !s.assays.is_empty() {
            self.text("Знает о рудах", x, y, 14.0, DIM);
            y += 22.0;
            for a in &s.assays {
                let pen = Pen::new(vec2(x + 10.0, y + 5.0), 100.0);
                produce::chunk(&pen, vec2(0.0, 0.06), 0.085, a.ore, BRIGHT);
                let line = format!("= {}", a.label());
                self.text(&line, x + 28.0, y + 4.0, 13.0, PALE);
                self.text(&source(world, a.told_by), x + 38.0 + self.width(&line, 13.0), y + 4.0, 11.0, DIM);
                y += WOOD_ROW;
            }
        }
    }

    /// Что он пробовал, что слышал и о чём догадывается.
    fn tab_food(&self, world: &World, s: &Settler, x: f32, mut y: f32, width: f32) {
        let fit = |line: &str, size: f32| size * (width / self.width(line, size)).min(1.0);
        for (line, color) in own_tastes(s) {
            self.text(&line, x, y, fit(&line, 15.0), color);
            y += 22.0;
        }
        y += 11.0;
        let palates = palates(world, s);
        if !palates.is_empty() {
            self.text("Знает о чужих вкусах", x, y, 14.0, DIM);
            y += 22.0;
            for line in palates {
                self.text(&line, x, y, fit(&line, 13.0), PALE);
                y += 18.0;
            }
            y += 11.0;
        }
        let guesses = guesses(world, s);
        let sensed = sensed(world, s);
        if !sensed.is_empty() {
            self.text("На нюх и на ощупь", x, y, 14.0, DIM);
            y += 22.0;
            for sense in &sensed {
                food_icon(Food::raw(sense.kind), State::Fresh, vec2(x + 10.0, y + 3.0), 11.0);
                self.text(&sense.kind.label(), x + 28.0, y, 14.0, PALE);
                self.text(&sense.label(), x + 28.0, y + 16.0, 12.0, DIM);
                y += 37.0;
            }
            y += 11.0;
        }
        if s.lore.is_empty() && guesses.is_empty() && sensed.is_empty() {
            self.text("Ещё ничего не попробовано", x, y, 15.0, DIM);
        }
        if !guesses.is_empty() {
            self.text("Догадки", x, y, 14.0, DIM);
            y += 22.0;
            for g in guesses {
                food_icon(g.food, State::Fresh, vec2(x + 10.0, y + 3.0), 11.0);
                let hope = g.alike.savour.gist();
                self.text(&format!("{} = {hope}?", g.food.kind.label()), x + 28.0, y, 14.0, FAIR);
                let like = if g.alike.food.kind == g.food.kind {
                    match g.alike.food.prep {
                        Prep::Raw => "таким был сырой",
                        Prep::Soaked => "таким был замоченный",
                        Prep::Stewed => "таким был варёный",
                    }
                    .into()
                } else {
                    format!("похож на {}", g.alike.food.kind.label())
                };
                let like = g.food.prep.label().map_or(like.clone(), |how| format!("{how}; {like}"));
                self.text(&like, x + 28.0, y + 16.0, 12.0, DIM);
                y += 37.0;
            }
            y += 11.0;
        }
        if !s.lore.is_empty() {
            self.text(&format!("Знает о еде: {}", s.lore.len()), x, y, 14.0, DIM);
            y += 22.0;
            // Сперва то, что сейчас лежит в запасе, потом свежее.
            let mut known: Vec<&Belief> = s.lore.iter().rev().collect();
            known.sort_by_key(|b| !world.larder().any(|f| f == b.food));
            for b in known.into_iter().take(lore_lines(world, s)) {
                food_icon(b.food, State::Fresh, vec2(x + 10.0, y + 3.0), 11.0);
                let facts = b.savour.label();
                let (first, rest) = facts.split_once(", ").unwrap_or((&facts, ""));
                let color = match b.savour.edible {
                    false => FAIR,
                    _ if b.savour.force < -0.12 => BAD,
                    _ => PALE,
                };
                self.text(&format!("{} = {first}", b.food.kind.label()), x + 28.0, y, 14.0, color);
                let rest = if rest.is_empty() { String::new() } else { format!("{rest}; ") };
                let rest = b.food.prep.label().map_or(rest.clone(), |how| format!("{how}, {rest}"));
                self.text(&format!("{rest}{}", hearsay(world, b)), x + 28.0, y + 16.0, 12.0, DIM);
                y += 37.0;
            }
        }
    }

    fn tab_things(&self, world: &World, s: &Settler, x: f32, mut y: f32, width: f32) {
        for wear in Wear::ALL {
            match s.wears(wear) {
                Some(g) => {
                    let color = figure::cloth(s, wear).map_or(DIM, |c| BRIGHT.paint(c));
                    draw_circle(x + 6.0, y - 5.0, 6.0, color);
                    if let Some(name) = g.memory {
                        // Такая вещь не ветшает, поэтому вместо износа — имя.
                        self.text(&format!("{}, на память: {name}", wear.label()), x + 20.0, y, 15.0, FLAME);
                        y += 24.0;
                        continue;
                    }
                    let wet = match wear {
                        Wear::Boots => "мокрые",
                        Wear::Shirt | Wear::Hat => "мокрая",
                        Wear::Scarf | Wear::Cloak => "мокрый",
                    };
                    let label = if g.wet >= 0.15 { format!("{} {wet}", wear.label()) } else { wear.label().into() };
                    self.text(&label, x + 20.0, y, 15.0, PALE);
                    let bar = Rect::new(x + 104.0, y - 10.0, width - 104.0, 9.0);
                    rounded(bar, 4.5, WHITE.with_alpha(0.10));
                    rounded(Rect::new(bar.x, bar.y, (bar.w * g.state).max(9.0), bar.h), 4.5, grade(g.state));
                }
                // Чего ещё никто не шил, о том игрок не знает.
                None if !world.settlers().iter().any(|o| o.wears(wear).is_some()) => continue,
                None => {
                    draw_circle_lines(x + 6.0, y - 5.0, 5.0, 1.0, DIM.with_alpha(0.6));
                    let (item, n) = wear.cost();
                    let recipe = format!("{}: нужно {} ×{n}", wear.label(), item.label());
                    self.text(&recipe, x + 20.0, y, 15.0, DIM);
                }
            }
            if let Some(m) = s.wears(wear).and_then(|g| g.paint).and_then(|p| p.motif) {
                y += 20.0;
                self.text(&format!("узор: {}", world.motif_label(&m)), x + 20.0, y, 13.0, DIM);
            }
            y += 24.0;
        }
        y += 14.0;
        let warmth = world.warmth(s);
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        self.gauge("Греет", warmth, x, y, width, FAIR);
        self.gauge("Защищает", armor, x, y + 21.0, width, FAIR);
        let carry = match s.carry {
            Some((item, n)) => format!("В руках: {} ×{n}", item.label()),
            None => "Руки свободны".into(),
        };
        let carry = if s.foxfire > 0 { format!("{carry}, на груди гнилушка") } else { carry };
        let carry = if s.basket.is_some() { format!("{carry}, за спиной короб") } else { carry };
        let carry = match s.charm {
            Some(c) if c.by == s.id => format!("{carry}. На шее своя подвеска"),
            Some(c) => format!("{carry}. На шее подвеска, подарок: {}", world.name_of(c.by).unwrap_or("кто-то")),
            None => carry,
        };
        let small = 15.0 * (width / self.width(&carry, 15.0)).min(1.0);
        let things = [
            (s.has_axe, "топор"),
            (s.has_wedge, "клин"),
            (s.adze.is_some(), "тесло"),
            (s.blade.is_some(), "лезвие"),
            (s.ore.is_some(), "руда"),
            (s.casting.is_some_and(|c| c.bell), "бубенец"),
            (s.casting.is_some_and(|c| !c.bell), "подвеска"),
            (s.has_rope, "верёвка"),
            (s.has_flake, "скол"),
            (s.has_stone, "камень"),
            (s.has_stick, if s.stub > 0 { "горелая палка" } else { "палка" }),
            (s.lamp.is_some() && s.torch == 0, "погасшая лампа"),
        ];
        let worn: Vec<&str> = things.into_iter().filter(|t| t.0).map(|t| t.1).collect();
        let belt = if worn.is_empty() { String::new() } else { format!("За поясом: {}", worn.join(", ")) };
        self.text(&belt, x, y + 74.0, 15.0, PALE);
        self.text(&carry, x, y + 52.0, small, PALE);
        let bed = match world.owned(s.id, Piece::Bed) {
            Some(bed) if bed.make == Make::Grass && bed.done => "Постель: лежанка из травы",
            Some(bed) if bed.make == Make::Cane => "Постель: кровать из бамбука",
            Some(bed) if bed.done => "Постель: кровать из досок",
            Some(_) => "Постель: трава слежалась, нужна свежая",
            None => "Постель: спит на земле",
        };
        // Часов в мире нет, поэтому норму сна сравнивают с чужой.
        let norm = match s.sleep_need() {
            n if n < 7.0 => "Сон: хватает малого",
            n if n > 9.0 => "Сон: нужно намного больше обычного",
            n if n > 8.4 => "Сон: нужно больше обычного",
            _ => "Сон: как у большинства",
        };
        let tired = s.fatigue / 100.0;
        let light = s.light_sleeper() / (1.3 - tired);
        let light = if light < 0.75 {
            ", крепкий"
        } else if light > 1.25 {
            ", чуткий"
        } else {
            ""
        };
        self.text(&format!("{norm}{light}"), x, y + 140.0, 15.0, PALE);
        let might = match s.might() {
            m if m > 1.25 => "Сила: намного больше обычного",
            m if m > 1.1 => "Сила: больше обычного",
            m if m < 0.75 => "Сила: намного меньше обычного",
            m if m < 0.9 => "Сила: меньше обычного",
            _ => "Сила: как у большинства",
        };
        self.text(might, x, y + 162.0, 15.0, PALE);
        self.woods(world, s, x, y + 195.0);
        let seat = match world.owned(s.id, Piece::Bench) {
            Some(_) => "За столом: своё место",
            None => "За столом: своего места нет",
        };
        self.text(bed, x, y + 96.0, 15.0, PALE);
        self.text(seat, x, y + 118.0, 15.0, PALE);
    }
}

/// Чего хочет, а в свободную минуту — чем тешится.
fn wish(s: &Settler) -> String {
    match s.dabbling() {
        Some(p) => format!("любит {}", p.idling()),
        None => format!("хочет {}", s.goal.label()),
    }
}

fn portrait(s: &Settler, center: Vec2, size: f32) {
    draw_circle(center.x, center.y, size * 0.42, Color::new(0.24, 0.17, 0.15, 1.0));
    let pen = Pen::new(center + vec2(-1.0, size * 0.03), size * 1.25);
    let t = figure::clock(s, get_time() as f32);
    for pen in [pen.inked(BRIGHT.paint(figure::INK), LINE), pen] {
        figure::draw_head(pen, s, BRIGHT, t);
    }
}

/// Сердечко или крест.
fn verdict_mark(at: Vec2, likes: bool) {
    if likes {
        for x in [-3.2, 3.2] {
            draw_circle(at.x + x, at.y - 2.0, 3.9, BAD);
        }
        draw_triangle(at + vec2(-6.8, -0.2), at + vec2(6.8, -0.2), at + vec2(0.0, 7.5), BAD);
    } else {
        let ink = Color::new(0.16, 0.12, 0.12, 1.0);
        for x in [-5.0, 5.0] {
            draw_line(at.x - x, at.y - 5.0, at.x + x, at.y + 5.0, 2.6, ink);
        }
    }
}

/// Ремёсла, за которые уже брался или о которых что-то слышал.
fn begun(s: &Settler) -> impl Iterator<Item = Craft> {
    Craft::ALL.into_iter().filter(|&c| s.stung_by(c))
}

/// Кого человек считает умельцем. Он может и ошибаться.
fn artisans<'a>(world: &'a World, s: &'a Settler) -> impl Iterator<Item = (Craft, &'static str)> + 'a {
    let name = |c| world.artisan(s, c).and_then(|id| world.name_of(id)).map(|name| (c, name));
    Craft::ALL.into_iter().filter(|&c| !s.master_of(c)).filter_map(name)
}

/// Сколько чувств показать: чем больше обычаев, уговоров и средств, тем меньше мимолётного.
fn moods(s: &Settler) -> usize {
    let healing = s.cures().count() + (s.heals || s.healer.is_some()) as usize;
    SOUL_LINES.saturating_sub(s.customs().count() + s.pacts().count() + healing).max(2)
}

/// Сколько человек знает о мире, не считая ремёсел и тщетного.
fn worldly(s: &Settler) -> usize {
    s.truths.iter().filter(|t| !t.0.futile() && !t.0.of_craft()).count()
}

/// Высота строки, при которой вкладка «Мир» влезает в экран целиком.
fn truth_row(s: &Settler) -> f32 {
    let part = |n: usize, row: f32| if n > 0 { 33.0 + row * n as f32 } else { 0.0 };
    let rest = 3.0 * MARGIN + BAR + 142.0 + 33.0 + part(vain(s).len(), VAIN_ROW);
    ((screen_height() - rest) / worldly(s).max(1) as f32).clamp(TIGHT_ROW, TRUTH_ROW)
}

/// Сколько знаний о еде поместится на экране под вкусами и догадками.
fn lore_lines(world: &World, s: &Settler) -> usize {
    let above = 240.0
        + 22.0 * own_tastes(s).len() as f32
        + 18.0 * palates(world, s).len() as f32
        + 33.0 * (!sensed(world, s).is_empty()) as u32 as f32
        + 37.0 * (guesses(world, s).len() + sensed(world, s).len()) as f32;
    let room = ((screen_height() - 2.0 * MARGIN - above) / 37.0).max(1.0) as usize;
    s.lore.len().min(LORE_LINES).min(room)
}

/// Что человек любит и чего не любит сам.
fn own_tastes(s: &Settler) -> Vec<(String, Color)> {
    let list = |wanted| {
        let some: Vec<_> = s.tastes().into_iter().filter(|t| t.1 == wanted).map(|t| t.0.label()).collect();
        some.join(", ")
    };
    let lines = [("Любит", list(true), GOOD), ("Не любит", list(false), BAD)];
    let lines: Vec<_> = lines.into_iter().filter(|l| !l.1.is_empty()).collect();
    if lines.is_empty() {
        return vec![("Ест всё, без разбора".into(), PALE)];
    }
    lines.into_iter().map(|(verb, what, color)| (format!("{verb}: {what}"), color)).collect()
}

/// Что он узнал о вкусах живых, по строке на человека.
fn palates(world: &World, s: &Settler) -> Vec<String> {
    let about = |o: &Settler| {
        let list = |likes| {
            let some = s.palates.iter().filter(|p| p.of == o.id && p.likes == likes);
            some.map(|p| p.feature.label()).collect::<Vec<_>>().join(", ")
        };
        let parts = [("любит ", list(true)), ("не любит ", list(false))];
        let parts: Vec<_> =
            parts.into_iter().filter(|p| !p.1.is_empty()).map(|(verb, what)| format!("{verb}{what}")).collect();
        (!parts.is_empty()).then(|| format!("{}: {}", o.name, parts.join("; ")))
    };
    world.settlers().iter().filter_map(about).collect()
}

fn food_icon(food: Food, state: State, at: Vec2, size: f32) {
    let pen = Pen::new(at, 1.0);
    if food.prep == Prep::Stewed {
        produce::bowl(&pen, Vec2::ZERO, size, food.kind, BRIGHT);
    } else {
        let state = if food.prep == Prep::Soaked { State::Soaked } else { state };
        produce::aged(&pen, Vec2::ZERO, size * 0.72, food.kind, Age::of(state), BRIGHT);
    }
}

/// Что не получилось: коротко, по инструментам.
fn vain(s: &Settler) -> Vec<String> {
    let tried = |tool: Tool| {
        let things = s.truths.iter().filter_map(move |t| match t.0 {
            Truth::Yields(by, thing) if by == tool && t.0.futile() => Some(thing.struck()),
            _ => None,
        });
        let things: Vec<&str> = things.collect();
        (!things.is_empty()).then(|| format!("{} {}", tool.label(), things.join(", ").replace(", по ", ", ")))
    };
    let mut lines: Vec<String> = Tool::ALL.into_iter().filter_map(tried).collect();
    let burnt = s.truths.iter().filter(|t| matches!(t.0, Truth::Burns(_)) && t.0.futile());
    let burnt: Vec<String> = burnt.map(|t| t.0.label().0).collect();
    if !burnt.is_empty() {
        lines.push(format!("в огонь: {}", burnt.join(", ")));
    }
    lines
}

/// Откуда человек это знает.
fn source(world: &World, told_by: Option<u32>) -> String {
    match told_by {
        None => "на своём опыте".into(),
        Some(id) => world.name_of(id).map_or("с чужих слов".into(), |name| format!("со слов: {name}")),
    }
}

/// Видел ли рассказчик это сам. Правдив ли слух, не знает ни человек, ни игрок.
fn hearsay(world: &World, b: &Belief) -> String {
    match b.told_by {
        _ if b.sure => source(world, b.told_by),
        Some(id) if b.carved => carved_by(world, id),
        Some(id) => world.name_of(id).map_or("слух".into(), |name| format!("слух, говорит {name}")),
        None => "слух".into(),
    }
}

fn carved_by(world: &World, id: u32) -> String {
    world.name_of(id).map_or("с резной доски".into(), |name| format!("с доски: {name}"))
}

/// Что учуял и нащупал: сперва то, что лежит в запасе.
fn sensed<'a>(world: &World, s: &'a Settler) -> Vec<&'a Sense> {
    let mut all: Vec<&Sense> = s.sensed().collect();
    all.reverse();
    all.sort_by_key(|x| !world.larder().any(|f| f.kind == x.kind));
    all.truncate(SENSE_LINES);
    all
}

/// Догадки о том, что лежит в запасе и ждёт первой пробы.
fn guesses(world: &World, s: &Settler) -> Vec<Guess> {
    world.larder().filter_map(|f| s.guess(f)).take(GUESS_LINES).collect()
}

/// Самые больные обиды, от сильной к слабой.
fn sorest(s: &Settler) -> impl Iterator<Item = &Grudge> {
    let mut all: Vec<&Grudge> = s.grudges.iter().collect();
    all.sort_by(|a, b| b.hurt.total_cmp(&a.hurt));
    all.into_iter().take(3)
}

/// Отношение одним словом. Не любить и доверять — не одно и то же.
fn tie(r: Regard) -> &'static str {
    match (r.liking, r.trust) {
        (l, t) if l < -15.0 && t > 25.0 => "не по душе, но в беде не бросит",
        (l, _) if l < -45.0 => "не выносит",
        (l, _) if l < -15.0 => "держится подальше",
        (l, t) if l > 60.0 && t > 40.0 => "родная душа",
        (l, _) if l > 35.0 => "дружба",
        (l, t) if l < 12.0 && t > 35.0 => "надёжное плечо",
        (l, _) if l > 12.0 => "приятельство",
        _ if r.respect > 35.0 => "уважение издали",
        _ => "знакомство",
    }
}

fn grade(level: f32) -> Color {
    match level {
        l if l > 0.6 => GOOD,
        l if l > 0.3 => FAIR,
        _ => BAD,
    }
}

/// Нота, а когда тихо — перечёркнутая.
fn note_icon(c: Vec2, on: bool) {
    let color = if on { PALE } else { DIM };
    draw_circle(c.x - 3.0, c.y + 6.0, 4.0, color);
    draw_line(c.x + 0.5, c.y + 6.0, c.x + 0.5, c.y - 8.0, 2.0, color);
    draw_line(c.x + 0.5, c.y - 8.0, c.x + 6.5, c.y - 4.0, 2.5, color);
    if !on {
        draw_line(c.x - 9.0, c.y + 9.0, c.x + 9.0, c.y - 9.0, 2.0, BAD);
    }
}

/// Прямоугольник со скруглёнными углами одной сеткой, чтобы прозрачность не двоилась.
fn rounded(r: Rect, radius: f32, color: Color) {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    let vertex = |p: Vec2| Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, color);
    let mut vertices = vec![vertex(vec2(r.x + r.w / 2.0, r.y + r.h / 2.0))];
    let corners = [
        vec2(r.x + r.w - radius, r.y + r.h - radius),
        vec2(r.x + radius, r.y + r.h - radius),
        vec2(r.x + radius, r.y + radius),
        vec2(r.x + r.w - radius, r.y + radius),
    ];
    for (k, corner) in corners.into_iter().enumerate() {
        for step in 0..=5 {
            let angle = (k as f32 + step as f32 / 5.0) * std::f32::consts::FRAC_PI_2;
            vertices.push(vertex(corner + Vec2::from_angle(angle) * radius));
        }
    }
    let n = vertices.len() as u16 - 1;
    let indices = (0..n).flat_map(|k| [0, k + 1, (k + 1) % n + 1]).collect();
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

fn nearest_fire(world: &World, hex: Hex) -> Hex {
    let fires = world.yards().map(|y| y.pos);
    fires.min_by_key(|p| (p.distance(hex), p.q, p.r)).unwrap_or(Hex::ORIGIN)
}
