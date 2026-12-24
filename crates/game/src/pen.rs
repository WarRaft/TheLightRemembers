//! Перо: рисует в координатах фигуры. Начало — у её ног, y вверх,
//! единица — радиус гекса. Умеет отражать и поворачивать рисунок целиком.

use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub struct Pen {
    pub at: Vec2,
    pub scale: f32,
    /// 1 — смотрит вправо, -1 — влево.
    pub flip: f32,
    pub turn: f32,
    /// Обводка: всё рисуется этой тушью и на столько шире, чем на самом деле.
    pub ink: Option<(Color, f32)>,
}

/// Толщина контура в радиусах гекса: у людей и, тоньше, у вещей, чтобы люди выделялись.
pub const LINE: f32 = 0.024;
const THIN: f32 = 0.015;

impl Pen {
    pub fn new(at: Vec2, scale: f32) -> Self {
        Self { at, scale, flip: 1.0, turn: 0.0, ink: None }
    }

    /// То же перо, но для контура. Рисунок обводят целиком, а потом кладут поверх обычным пером:
    /// остаётся одна линия по краю, без линий внутри.
    pub fn inked(self, ink: Color, line: f32) -> Self {
        Self { ink: Some((ink, line)), ..self }
    }

    /// Рисует вещь в контуре. Рисунок пройдёт дважды, поэтому пламени и теням на земле внутри не место.
    pub fn trace(self, ink: Color, draw: impl Fn(&Pen)) {
        draw(&self.inked(ink, THIN));
        draw(&self);
    }

    /// Каким цветом и насколько шире рисовать. Прозрачное — румянец, капли — не обводят.
    fn dip(&self, c: Color) -> Option<(Color, f32)> {
        match self.ink {
            None => Some((c, 0.0)),
            // Издалека линия человека не тоньше точки экрана.
            Some((ink, line)) => (c.a >= 1.0).then(|| (ink, line.max(line / LINE / self.scale))),
        }
    }

    pub fn to_screen(self, p: Vec2) -> Vec2 {
        let local = vec2(p.x * self.flip, -p.y) * self.scale;
        self.at + Vec2::from_angle(self.turn).rotate(local)
    }

    pub fn dot(&self, p: Vec2, r: f32, c: Color) {
        let Some((c, more)) = self.dip(c) else { return };
        let q = self.to_screen(p);
        draw_circle(q.x, q.y, (r + more) * self.scale, c);
    }

    /// Линия с круглыми концами.
    pub fn limb(&self, a: Vec2, b: Vec2, width: f32, c: Color) {
        let Some((ink, more)) = self.dip(c) else { return };
        let (p, q) = (self.to_screen(a), self.to_screen(b));
        draw_line(p.x, p.y, q.x, q.y, (width + 2.0 * more) * self.scale, ink);
        self.dot(a, width / 2.0, c);
        self.dot(b, width / 2.0, c);
    }

    /// Выпуклый многоугольник.
    pub fn shape(&self, points: &[Vec2], c: Color) {
        let Some((c, more)) = self.dip(c) else { return };
        let first = self.to_screen(points[0]);
        for pair in points[1..].windows(2) {
            draw_triangle(first, self.to_screen(pair[0]), self.to_screen(pair[1]), c);
        }
        if more > 0.0 {
            let wide = more * self.scale;
            for (k, &a) in points.iter().enumerate() {
                let (a, b) = (self.to_screen(a), self.to_screen(points[(k + 1) % points.len()]));
                draw_line(a.x, a.y, b.x, b.y, 2.0 * wide, c);
                draw_circle(a.x, a.y, wide, c);
            }
        }
    }

    pub fn oval(&self, p: Vec2, size: Vec2, c: Color) {
        let points: Vec<Vec2> =
            (0..18).map(|k| p + Vec2::from_angle(k as f32 / 18.0 * std::f32::consts::TAU) * size).collect();
        self.shape(&points, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_is_never_thinner_than_a_pixel_and_skips_what_shows_through() {
        let (near, far) = (Pen::new(Vec2::ZERO, 100.0), Pen::new(Vec2::ZERO, 10.0));
        assert_eq!(near.dip(RED), Some((RED, 0.0)), "обычное перо рисует как есть");
        assert_eq!(near.inked(BLACK, LINE).dip(RED), Some((BLACK, LINE)));
        assert_eq!(far.inked(BLACK, LINE).dip(RED).unwrap().1 * far.scale, 1.0);
        assert!(far.inked(BLACK, THIN).dip(RED).unwrap().1 < far.inked(BLACK, LINE).dip(RED).unwrap().1);
        assert_eq!(near.inked(BLACK, LINE).dip(RED.with_alpha(0.5)), None);
    }
}
