//! Почва: цвет и фактура слоёв. В полутьме оттенки сближаются, поэтому сорт виден ещё и по
//! фактуре: земля тем жирнее, чем гуще на ней трава, глина тем плотнее, чем она глаже.

use macroquad::prelude::*;
use tlr_sim::{Cube, Hex, Matter, noise};

use crate::figure::darker;
use crate::pen::{FINE, Pen, blot};
use crate::view::Look;

/// Плита под почвой.
pub const FLOOR: Color = Color::new(0.45, 0.45, 0.48, 1.0);
const LOAM: Color = Color::new(0.38, 0.27, 0.18, 1.0);

pub fn color(cube: Cube) -> Color {
    let (r, g, b) = match (cube.matter, cube.grade) {
        (Matter::Turf, 0) => (0.50, 0.57, 0.28),
        (Matter::Turf, 1) => (0.32, 0.46, 0.20),
        (Matter::Turf, _) => (0.16, 0.31, 0.13),
        (Matter::Clay, 0) => (0.66, 0.48, 0.32),
        (Matter::Clay, 1) => (0.47, 0.30, 0.19),
        (Matter::Clay, _) => (0.29, 0.17, 0.11),
        (Matter::Brick, 0) => (0.90, 0.56, 0.34),
        (Matter::Brick, 1) => (0.78, 0.36, 0.20),
        (Matter::Brick, _) => (0.56, 0.19, 0.13),
    };
    Color::new(r, g, b, 1.0)
}

/// Трава на гексе: густота — от земли, высота — от того, сколько она росла.
pub fn grass(pen: &Pen, hex: Hex, cube: Cube, growth: f32, sway: f32, look: Look) {
    let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, 0);
    let turf = color(cube);
    let bright = 1.30 + 0.18 * cube.grade as f32;
    let (blade, back) = (look.paint(darker(turf, bright)), look.paint(darker(turf, 0.78)));
    // Дёрн неровный: где погуще, там темнее, где вытоптан, светлее.
    if pen.scale > FINE {
        for (k, c) in [(0, BLACK.with_alpha(0.13)), (1, WHITE.with_alpha(0.05)), (2, BLACK.with_alpha(0.09))] {
            let at = vec2(roll(100 + k) - 0.5, roll(105 + k) - 0.5) * 0.8;
            let wide = 0.30 + 0.22 * roll(110 + k);
            blot(pen.to_screen(at), vec2(wide, wide * 0.6) * pen.scale, c.with_alpha(c.a * look.brightness.min(1.0)));
        }
    }
    for k in 0..[4, 8, 13][cube.grade as usize] {
        let root = vec2(roll(20 + k) - 0.5, roll(40 + k) - 0.5) * 1.25;
        let tall = (0.06 + 0.22 * growth) * (0.8 + 0.4 * roll(115 + k));
        // Задние травинки темнее, поэтому пучок не плоский.
        for (lean, high, c) in
            [(-0.10, 0.7, back), (0.11, 0.75, back), (-0.05, 0.95, blade), (0.01, 1.1, blade), (0.06, 0.9, blade)]
        {
            if c == back && pen.scale < FINE {
                continue;
            }
            let tip = root + vec2(lean + sway * growth, tall * high);
            pen.shape(&[root - vec2(0.018, 0.0), root + vec2(0.018, 0.0), tip], c);
        }
    }
}

/// Дёрн свешивается через край `a`–`b` на соседний гекс, где травы нет.
pub fn fringe(pen: &Pen, hex: Hex, side: usize, (a, b): (Vec2, Vec2), cube: Cube, look: Look) {
    let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, side as i64);
    let c = look.paint(color(cube));
    let out = ((a + b) / 2.0).normalize_or_zero();
    const TUFTS: u64 = 7;
    for k in 0..TUFTS {
        let at = a.lerp(b, (k as f32 + 0.5) / TUFTS as f32) - out * 0.02;
        let half = (b - a) / TUFTS as f32 * (0.40 + 0.45 * roll(120 + k));
        let tip = at + out * (0.015 + 0.12 * roll(130 + k)) + half * 2.0 * (roll(140 + k) - 0.5);
        pen.shape(&[at - half, at + half, tip], c);
    }
}

/// Голая глина: рыхлая в комках, средняя в трещинах, плотная гладкая и лоснится.
pub fn clay(pen: &Pen, hex: Hex, cube: Cube, look: Look) {
    let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, 0);
    let skin = color(cube);
    let (dark, light) = (look.paint(darker(skin, 0.68)), look.paint(darker(skin, 1.25)));
    match cube.grade {
        0 => {
            for k in 0..9 {
                let at = vec2(roll(50 + k) - 0.5, roll(60 + k) - 0.5) * 1.3;
                let r = 0.045 + 0.05 * roll(70 + k);
                pen.oval(at, vec2(r, r * 0.7), dark);
                pen.oval(at + vec2(-0.01, 0.015), vec2(r, r * 0.7) * 0.75, light);
            }
        }
        1 => {
            // Такыр: от середины расходятся трещины и ветвятся.
            let heart = vec2(roll(50) - 0.5, roll(51) - 0.5) * 0.3;
            for k in 0..5 {
                let turn = (k as f32 + 0.6 * roll(52 + k)) / 5.0 * std::f32::consts::TAU;
                let knee = heart + Vec2::from_angle(turn) * 0.40;
                pen.limb(heart, knee, 0.035, dark);
                for side in [-0.5, 0.6] {
                    pen.limb(knee, knee + Vec2::from_angle(turn + side) * 0.36, 0.026, dark);
                }
            }
        }
        _ => {
            for k in 0..3 {
                let at = vec2(roll(50 + k) - 0.5, (k as f32 - 1.0) * 0.42 + 0.1 * roll(60 + k));
                pen.oval(at, vec2(0.34, 0.055), look.paint(darker(skin, 1.5)));
                pen.oval(at + vec2(0.02, -0.025), vec2(0.33, 0.045), look.paint(darker(skin, 1.08)));
            }
        }
    }
}

/// Плита: ровная, со швами. Утёс рядом с ней стоит горой, поэтому их не спутать.
pub fn floor(pen: &Pen, hex: Hex, look: Look) {
    let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, 0);
    let (seam, edge) = (look.paint(darker(FLOOR, 0.60)), look.paint(darker(FLOOR, 1.18)));
    let x = 0.4 * (roll(50) - 0.5);
    let y = 0.3 * (roll(51) - 0.5);
    for (a, b) in [
        (vec2(-0.80, y - 0.06), vec2(0.80, y + 0.06)),
        (vec2(x, y), vec2(x + 0.08, 0.84)),
        (vec2(x - 0.34, y - 0.03), vec2(x - 0.42, -0.68)),
        (vec2(x + 0.40, y + 0.02), vec2(x + 0.36, -0.70)),
    ] {
        pen.limb(a + vec2(0.0, -0.03), b + vec2(0.0, -0.03), 0.02, edge);
        pen.limb(a, b, 0.03, seam);
    }
}

/// Кубик почвы: сверху он такой же, как гекс, из которого его выкопали.
pub fn cube(pen: &Pen, at: Vec2, r: f32, cube: Cube, look: Look) {
    let p = |x: f32, y: f32| at + vec2(x, y) * r;
    let top = color(cube);
    let side = if cube.matter == Matter::Turf { LOAM } else { darker(top, 0.80) };
    let (left, right, skin) = (look.paint(side), look.paint(darker(side, 0.66)), look.paint(darker(top, 1.08)));
    pen.shape(&[p(-1.0, 0.45), p(0.0, 0.0), p(0.0, -1.0), p(-1.0, -0.55)], left);
    pen.shape(&[p(1.0, 0.45), p(0.0, 0.0), p(0.0, -1.0), p(1.0, -0.55)], right);
    pen.shape(&[p(-1.0, 0.45), p(0.0, 0.0), p(1.0, 0.45), p(0.0, 0.90)], skin);
    let (dark, light) = (look.paint(darker(top, 0.55)), look.paint(darker(top, 1.5)));
    match (cube.matter, cube.grade) {
        (Matter::Turf, grade) => {
            let blade = look.paint(darker(top, 1.28));
            for k in 0..[2, 4, 7][grade as usize] {
                let root = p(-0.62 + 1.24 * (k as f32 + 0.5) / [2.0, 4.0, 7.0][grade as usize], 0.40);
                pen.shape(
                    &[root - vec2(0.09, 0.0) * r, root + vec2(0.09, 0.0) * r, root + vec2(0.04, 0.55) * r],
                    blade,
                );
            }
        }
        (Matter::Clay, 0) => {
            for (x, y) in [(-0.6, -0.1), (-0.3, -0.5), (0.4, -0.3), (0.7, 0.0), (0.0, 0.45), (-0.4, 0.45)] {
                pen.dot(p(x, y), 0.13 * r, dark);
            }
        }
        (Matter::Clay, 1) => {
            pen.limb(p(-0.75, 0.2), p(-0.35, -0.45), 0.10 * r, dark);
            pen.limb(p(-0.1, 0.75), p(0.2, 0.15), 0.10 * r, dark);
            pen.limb(p(0.75, 0.2), p(0.4, -0.5), 0.10 * r, dark);
        }
        (Matter::Clay, _) => pen.limb(p(-0.45, 0.52), p(0.1, 0.72), 0.14 * r, light),
        // Прокалённые рёбра светлее: кирпич не спутать с сырым комом.
        (Matter::Brick, _) => {
            for (a, b) in [(p(-1.0, 0.45), p(0.0, 0.0)), (p(0.0, 0.0), p(1.0, 0.45)), (p(0.0, 0.0), p(0.0, -1.0))] {
                pen.limb(a, b, 0.13 * r, light);
            }
        }
    }
}

/// Несколько кубиков горкой: в руках, у костра, на гексе.
pub fn stack(pen: &Pen, at: Vec2, r: f32, cubes: &[Cube], look: Look) {
    let spots: &[(f32, f32)] = match cubes.len() {
        0 | 1 => &[(0.0, 0.0)],
        2 => &[(-0.9, 0.0), (0.9, 0.0)],
        3 => &[(-0.95, 0.0), (0.95, 0.0), (0.0, 1.05)],
        _ => &[(-1.0, 0.0), (1.0, 0.0), (-1.0, 1.05), (1.0, 1.05), (-1.0, 2.1), (1.0, 2.1)],
    };
    for (&c, &(x, y)) in cubes.iter().zip(spots) {
        cube(pen, at + vec2(x, y) * r, r, c, look);
    }
}
