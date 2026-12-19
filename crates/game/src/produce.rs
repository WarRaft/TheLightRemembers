//! Плоды, цветы и кроны. Закон мира: что нарисовано одинаково, то и работает
//! одинаково, поэтому вид, размер и порода должны читаться с одного взгляда.

use macroquad::prelude::*;
use tlr_sim::fruit::{Hue, Shape, Size};
use tlr_sim::wood::Bark;
use tlr_sim::{Breed, Fruit, Kind};

use crate::figure::darker;
use crate::pen::Pen;
use crate::view::Look;

pub fn hue(h: Hue) -> Color {
    let (r, g, b) = match h {
        Hue::Red => (0.89, 0.16, 0.20),
        Hue::Orange => (0.96, 0.50, 0.10),
        Hue::Yellow => (0.98, 0.86, 0.20),
        Hue::Blue => (0.22, 0.42, 0.95),
        Hue::Violet => (0.66, 0.28, 0.80),
        Hue::White => (0.95, 0.94, 0.89),
    };
    Color::new(r, g, b, 1.0)
}

/// Половина ширины плода в гексах.
pub fn radius(size: Size) -> f32 {
    match size {
        Size::Small => 0.065,
        Size::Plain => 0.115,
        Size::Big => 0.25,
    }
}

/// Плод с серединой в `at`.
pub fn fruit(pen: &Pen, at: Vec2, r: f32, kind: Kind, look: Look) {
    let skin = look.paint(hue(kind.hue));
    let (shade, shine) = (darker(skin, 0.72), look.paint(Color::new(1.0, 1.0, 0.94, 1.0)).with_alpha(0.55));
    let leaf = look.paint(Color::new(0.24, 0.50, 0.18, 1.0));
    let top = match kind.shape {
        Shape::Round => {
            pen.dot(at, r, shade);
            pen.dot(at + vec2(-0.10, 0.08) * r, r * 0.90, skin);
            pen.dot(at + vec2(-0.35, 0.38) * r, r * 0.20, shine);
            at + vec2(0.0, r)
        }
        Shape::Long => {
            let axis = vec2(0.55, 0.95) * r;
            pen.limb(at - axis, at + axis, r * 1.15, shade);
            pen.limb(at - axis + vec2(-0.08, 0.02) * r, at + axis + vec2(-0.08, 0.02) * r, r * 0.95, skin);
            pen.limb(at + vec2(-0.25, 0.15) * r, at + vec2(0.15, 0.85) * r, r * 0.14, shine);
            at + axis * 1.45
        }
        Shape::Sharp => {
            let tip = at - vec2(0.0, 1.45) * r;
            let (left, right) = (at + vec2(-0.95, 0.42) * r, at + vec2(0.95, 0.42) * r);
            pen.shape(&[left, right, tip], shade);
            pen.shape(&[left, at + vec2(0.25, 0.42) * r, tip], skin);
            pen.oval(at + vec2(0.0, 0.42) * r, vec2(0.95, 0.42) * r, skin);
            pen.dot(at + vec2(-0.38, 0.20) * r, r * 0.15, shine);
            at + vec2(0.0, 0.78) * r
        }
    };
    for side in [-1.0, 1.0] {
        pen.limb(top, top + vec2(side * 0.42, 0.22) * r, r * 0.22, leaf);
    }
}

/// Цветок над тем, что прячется в земле: цвет плода виден, а форма — нет.
pub fn flower(pen: &Pen, at: Vec2, h: Hue, sway: f32, look: Look) {
    let stem = look.paint(Color::new(0.27, 0.50, 0.20, 1.0));
    let head = at + vec2(sway, 0.34);
    pen.limb(at, head, 0.035, stem);
    pen.limb(at + vec2(0.0, 0.05), at + vec2(-0.17, 0.15), 0.06, stem);
    pen.limb(at + vec2(0.0, 0.05), at + vec2(0.17, 0.13), 0.06, stem);
    let petal = look.paint(hue(h));
    for k in 0..5 {
        let a = k as f32 / 5.0 * std::f32::consts::TAU + 0.3;
        pen.dot(head + vec2(a.cos(), a.sin() * 0.85) * 0.085, 0.066, petal);
    }
    pen.dot(head, 0.05, look.paint(Color::new(0.35, 0.22, 0.10, 1.0)));
}

/// Миска похлёбки того же цвета, что и плоды в ней.
pub fn bowl(pen: &Pen, at: Vec2, r: f32, kind: Kind, look: Look) {
    let wood = look.paint(Color::new(0.45, 0.28, 0.17, 1.0));
    let rim = [vec2(-1.0, 0.2), vec2(1.0, 0.2), vec2(0.55, -0.8), vec2(-0.55, -0.8)];
    pen.shape(&rim.map(|p| at + p * r), wood);
    pen.oval(at + vec2(0.0, 0.2) * r, vec2(1.0, 0.32) * r, darker(wood, 1.3));
    pen.oval(at + vec2(0.0, 0.2) * r, vec2(0.82, 0.23) * r, look.paint(hue(kind.hue)));
}

pub fn bark(breed: Breed) -> Color {
    match breed.bark {
        Bark::Pale => Color::new(0.80, 0.77, 0.70, 1.0),
        Bark::Dark => Color::new(0.27, 0.18, 0.13, 1.0),
        Bark::Red => Color::new(0.66, 0.33, 0.16, 1.0),
    }
}

/// Листва чуть разная, чтобы породу узнавали и издали.
pub fn foliage(breed: Breed) -> Color {
    match breed.bark {
        Bark::Pale => Color::new(0.36, 0.56, 0.22, 1.0),
        Bark::Dark => Color::new(0.10, 0.36, 0.18, 1.0),
        Bark::Red => Color::new(0.20, 0.46, 0.36, 1.0),
    }
}

/// Ноша у груди: сколько плодов в руках, столько и видно.
pub fn armful(pen: &Pen, f: Fruit, n: u32, look: Look) {
    let r = radius(f.size);
    let spots: &[(f32, f32)] = match f.size {
        Size::Big => &[(0.20, 0.80)],
        Size::Plain => &[(0.13, 0.78), (0.34, 0.80)],
        Size::Small => &[
            (0.08, 0.76),
            (0.20, 0.75),
            (0.32, 0.77),
            (0.14, 0.86),
            (0.26, 0.86),
            (0.38, 0.87),
            (0.20, 0.95),
            (0.31, 0.95),
        ],
    };
    for &(x, y) in spots.iter().take(n as usize) {
        fruit(pen, vec2(x, y), r, f.kind, look);
    }
}
