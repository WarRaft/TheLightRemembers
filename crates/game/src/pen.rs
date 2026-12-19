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
}

impl Pen {
    pub fn to_screen(self, p: Vec2) -> Vec2 {
        let local = vec2(p.x * self.flip, -p.y) * self.scale;
        self.at + Vec2::from_angle(self.turn).rotate(local)
    }

    pub fn dot(&self, p: Vec2, r: f32, c: Color) {
        let q = self.to_screen(p);
        draw_circle(q.x, q.y, r * self.scale, c);
    }

    /// Линия с круглыми концами.
    pub fn limb(&self, a: Vec2, b: Vec2, width: f32, c: Color) {
        let (p, q) = (self.to_screen(a), self.to_screen(b));
        draw_line(p.x, p.y, q.x, q.y, width * self.scale, c);
        self.dot(a, width / 2.0, c);
        self.dot(b, width / 2.0, c);
    }

    /// Выпуклый многоугольник.
    pub fn shape(&self, points: &[Vec2], c: Color) {
        let first = self.to_screen(points[0]);
        for pair in points[1..].windows(2) {
            draw_triangle(first, self.to_screen(pair[0]), self.to_screen(pair[1]), c);
        }
    }

    pub fn oval(&self, p: Vec2, size: Vec2, c: Color) {
        let points: Vec<Vec2> = (0..18)
            .map(|k| p + Vec2::from_angle(k as f32 / 18.0 * std::f32::consts::TAU) * size)
            .collect();
        self.shape(&points, c);
    }
}
