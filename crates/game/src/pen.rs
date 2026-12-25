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
    /// Во сколько раз рисунок вытянут вверх. Толщина линий и кружки от этого не меняются.
    pub stretch: f32,
    /// Обводка: всё рисуется этой тушью и на столько точек экрана шире, чем на самом деле.
    pub ink: Option<(Color, f32)>,
}

/// Толщина контура в радиусах гекса: у людей и, тоньше, у вещей, чтобы люди выделялись.
pub const LINE: f32 = 0.024;
const THIN: f32 = 0.015;

/// Мельче этого гекса на экране травинки и трещины сливаются, и рисовать их незачем.
pub const FINE: f32 = 30.0;

/// Пятно без края: посередине `c`, к краю сходит на нет.
pub fn blot(at: Vec2, size: Vec2, c: Color) {
    const RIM: u16 = 16;
    let vertex = |p: Vec2, a: f32| Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, c.with_alpha(a));
    let mut vertices = vec![vertex(at, c.a)];
    let mut indices = Vec::new();
    for k in 0..RIM {
        let out = Vec2::from_angle(k as f32 / RIM as f32 * std::f32::consts::TAU) * size;
        vertices.extend([vertex(at + out * 0.45, c.a * 0.75), vertex(at + out, 0.0)]);
        let (a, b) = (1 + 2 * k, 1 + 2 * ((k + 1) % RIM));
        indices.extend([0, a, b, a, a + 1, b, b, a + 1, b + 1]);
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

/// Сколько сторон нужно кругу такого радиуса на экране, чтобы граней не было видно.
pub fn sides(radius: f32) -> usize {
    (8.0 + 3.4 * radius.max(0.0).sqrt()).min(48.0) as usize
}

impl Pen {
    pub fn new(at: Vec2, scale: f32) -> Self {
        Self { at, scale, flip: 1.0, turn: 0.0, stretch: 1.0, ink: None }
    }

    /// То же перо, но для контура. Рисунок обводят целиком, а потом кладут поверх обычным пером:
    /// остаётся одна линия по краю, без линий внутри.
    pub fn inked(self, ink: Color, line: f32) -> Self {
        // Издалека линия человека не тоньше точки экрана.
        Self { ink: Some((ink, (line * self.scale).max(line / LINE))), ..self }
    }

    /// То же перо без вытягивания, но точка `at` остаётся на месте: вещь в руке той же формы, что и на земле.
    pub fn firm(self, at: Vec2) -> Self {
        let pen = Self { stretch: 1.0, ..self };
        Self { at: self.at + self.to_screen(at) - pen.to_screen(at), ..pen }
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
            Some((ink, line)) => (c.a >= 1.0).then(|| (ink, line / self.scale)),
        }
    }

    pub fn to_screen(self, p: Vec2) -> Vec2 {
        let local = vec2(p.x * self.flip, -p.y * self.stretch) * self.scale;
        self.at + Vec2::from_angle(self.turn).rotate(local)
    }

    pub fn dot(&self, p: Vec2, r: f32, c: Color) {
        let Some((c, more)) = self.dip(c) else { return };
        let q = self.to_screen(p);
        let r = (r + more) * self.scale;
        draw_poly(q.x, q.y, sides(r) as u8, r, 0.0, c);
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
        let n = sides(size.max_element() * self.scale);
        let points: Vec<Vec2> =
            (0..n).map(|k| p + Vec2::from_angle(k as f32 / n as f32 * std::f32::consts::TAU) * size).collect();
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
        assert!((near.inked(BLACK, LINE).dip(RED).unwrap().1 - LINE).abs() < 1e-6);
        assert_eq!(far.inked(BLACK, LINE).dip(RED).unwrap().1 * far.scale, 1.0);
        assert!(far.inked(BLACK, THIN).dip(RED).unwrap().1 < far.inked(BLACK, LINE).dip(RED).unwrap().1);
        let head = Pen { scale: 70.0, ..near.inked(BLACK, LINE) };
        assert!((head.dip(RED).unwrap().1 * head.scale - LINE * near.scale).abs() < 1e-4, "у головы линия та же");
        assert_eq!(near.inked(BLACK, LINE).dip(RED.with_alpha(0.5)), None);
    }

    #[test]
    fn a_thing_in_a_stretched_hand_keeps_its_shape() {
        let body = Pen { stretch: 1.2, ..Pen::new(vec2(5.0, 7.0), 100.0) };
        let hand = vec2(0.3, 0.9);
        let firm = body.firm(hand);
        assert!(firm.to_screen(hand).distance(body.to_screen(hand)) < 1e-3, "держится за кисть");
        let long = firm.to_screen(hand + vec2(0.0, 0.5)).distance(firm.to_screen(hand));
        assert!((long - 50.0).abs() < 1e-3);
    }
}
