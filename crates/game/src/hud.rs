//! Надписи поверх мира: запасы, события и ход мыслей выбранного человека.

use macroquad::prelude::*;
use tlr_sim::{Item, Settler, Slots, World, world};

use crate::view::{Camera, FLAME, View};

const PALE: Color = Color::new(0.86, 0.82, 0.76, 1.0);
const DIM: Color = Color::new(0.55, 0.52, 0.50, 1.0);
const PANEL_WIDTH: f32 = 320.0;

pub struct Hud {
    font: Font,
}

impl Hud {
    pub fn new() -> Self {
        let bytes = include_bytes!("../../../assets/fonts/PTSans-Regular.ttf");
        let font = load_ttf_font_from_bytes(bytes).expect("шрифт вшит в программу");
        Self { font }
    }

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

    pub fn draw(
        &self,
        world: &World,
        view: &View,
        camera: &Camera,
        selected: Option<&Settler>,
        speed: u32,
    ) {
        let fire = &world.lamps()[0];
        let pace = if speed == 0 { "пауза".to_string() } else { format!("×{speed}") };
        let stock = format!(
            "Костёр {:.0}%     Дрова {}     Ягоды {}     Похлёбка {}     Людей {}     {pace}",
            fire.fuel / fire.capacity() * 100.0,
            world.stock(Item::Wood),
            world.stock(Item::Berries),
            world.stock(Item::Stew),
            world.settlers().len(),
        );
        self.text(&stock, 18.0, 32.0, 22.0, FLAME);

        for (k, (tick, line)) in world.events().rev().take(6).enumerate() {
            let age = (world.now() - tick) as f32 / world::TICKS_PER_SECOND as f32;
            let alpha = (1.0 - age / 60.0).clamp(0.25, 1.0);
            let y = screen_height() - 46.0 - 22.0 * k as f32;
            self.text(line, 18.0, y, 17.0, PALE.with_alpha(alpha));
        }
        self.text(
            "ЛКМ выбрать человека    ПКМ попросить фонарь    WASD, колесо камера    Пробел пауза    1 2 3 скорость    C к костру",
            18.0,
            screen_height() - 14.0,
            15.0,
            DIM,
        );

        match selected {
            Some(s) => {
                let at = camera.to_screen(view.body(s));
                self.text(s.name, at.x + 14.0, at.y - camera.zoom * 0.9, 16.0, WHITE);
                self.mind_panel(s);
            }
            None if world.settlers().is_empty() => {
                let x = screen_width() / 2.0 - 170.0;
                self.text("Тьма забыла их всех", x, 90.0, 34.0, PALE);
                self.text("R: зажечь новый костёр", x, 122.0, 20.0, DIM);
            }
            None => {}
        }
    }

    fn mind_panel(&self, s: &Settler) {
        let options = &s.options[..s.options.len().min(7)];
        let height = 366.0 + 24.0 * options.len() as f32 + 22.0 * s.plan.len() as f32;
        let (left, top) = (screen_width() - PANEL_WIDTH - 16.0, 16.0);
        draw_rectangle(left, top, PANEL_WIDTH, height, Color::new(0.05, 0.045, 0.06, 0.88));
        draw_rectangle_lines(left, top, PANEL_WIDTH, height, 1.0, FLAME.with_alpha(0.35));
        let x = left + 16.0;
        self.text(s.name, x, top + 32.0, 24.0, FLAME);
        self.text(s.goal.label(), x, top + 54.0, 17.0, PALE);

        let bars = [
            ("Здоровье", s.health, Color::new(0.45, 0.70, 0.40, 1.0)),
            ("Голод", s.hunger, Color::new(0.85, 0.50, 0.25, 1.0)),
            ("Усталость", s.fatigue, Color::new(0.45, 0.55, 0.80, 1.0)),
            ("Храбрость", (s.bravery - 0.7) / 0.6 * 100.0, Color::new(0.75, 0.45, 0.55, 1.0)),
        ];
        let mut y = top + 84.0;
        for (name, value, color) in bars {
            self.bar(name, value / 100.0, "", x, y, color);
            y += 24.0;
        }
        y += 16.0;
        self.text("Чем занято тело", x, y, 15.0, DIM);
        y += 24.0;
        for (name, slot) in [("Ноги", Slots::LEGS), ("Руки", Slots::HANDS), ("Голова", Slots::HEAD)] {
            let doing = s.doing(slot);
            let text = doing.map_or("—".into(), |a| format!("{} {}", a.verb(), a.object()));
            self.text(name, x, y, 16.0, DIM);
            self.text(&text, x + 92.0, y, 16.0, if doing.is_some() { FLAME } else { DIM });
            y += 22.0;
        }
        y += 14.0;
        self.text("План", x, y, 15.0, DIM);
        y += 24.0;
        for (k, action) in s.plan.iter().enumerate() {
            let color = if k == 0 { PALE } else { DIM };
            self.text(action.verb(), x, y, 16.0, color);
            self.text(&action.object(), x + 92.0, y, 16.0, color);
            y += 22.0;
        }
        y += 14.0;
        self.text("Чего хочет", x, y, 15.0, DIM);
        y += 26.0;
        let best = options.first().map_or(1.0, |o| o.1).max(0.01);
        for (k, (goal, score)) in options.iter().enumerate() {
            let color = if k == 0 { FLAME } else { DIM };
            self.bar(goal.label(), score / best, &format!("{score:.2}"), x, y, color);
            y += 24.0;
        }
    }

    fn bar(&self, name: &str, level: f32, note: &str, x: f32, y: f32, color: Color) {
        let (at, width) = (x + 168.0, 78.0);
        self.text(name, x, y, 16.0, PALE);
        draw_rectangle(at, y - 10.0, width, 8.0, WHITE.with_alpha(0.08));
        draw_rectangle(at, y - 10.0, width * level.clamp(0.0, 1.0), 8.0, color);
        self.text(note, at + width + 10.0, y, 14.0, DIM);
    }
}
