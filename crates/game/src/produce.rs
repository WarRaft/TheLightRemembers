//! Плоды, цветы и кроны. Закон мира: что нарисовано одинаково, то и работает
//! одинаково, поэтому вид, размер и порода должны читаться с одного взгляда.

use macroquad::prelude::*;
use tlr_sim::Stuff;
use tlr_sim::fruit::{Hue, Place, Prep, Shape, Size, State};
use tlr_sim::ore::{Grain, Ore, Tone};
use tlr_sim::wood::{Bark, Crown};
use tlr_sim::{
    Airing, Aspect, Breed, Craft, Cube, Cut, Fruit, Fuel, Herb, Item, Kind, Mark, Matter, Note, Paint, Rack, Rub,
    Settler, Thing, Tool, Truth, Tub, Vat, Wear,
};

use crate::figure::darker;
use crate::pen::Pen;
use crate::soil;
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

/// Обугленное дерево.
const BURNT: Color = Color::new(0.10, 0.08, 0.08, 1.0);

/// Половина ширины плода в гексах.
pub fn radius(size: Size) -> f32 {
    match size {
        Size::Small => 0.065,
        Size::Plain => 0.115,
        Size::Big => 0.25,
    }
}

/// Плод с серединой в `at`.
/// Что время и огонь делают с плодом. Доли от нуля до единицы.
#[derive(Clone, Copy, Default)]
pub struct Age {
    /// Насколько побурел и потускнел.
    pub brown: f32,
    /// Насколько съёжился и пошёл морщинами.
    pub dry: f32,
    pub mould: f32,
    pub burnt: f32,
    /// Насколько разбух, побледнел и блестит от воды.
    pub wet: f32,
}

impl Age {
    pub fn of(state: State) -> Self {
        let new = Self::default();
        match state {
            State::Fresh => new,
            State::Wilted => Self { brown: 0.45, ..new },
            State::Rotten => Self { brown: 1.0, mould: 1.0, ..new },
            State::Dried => Self { brown: 0.35, dry: 1.0, ..new },
            State::Soaked => Self::soaking(1.0),
        }
    }

    /// Плод в воде: разбухает и бледнеет.
    pub fn soaking(k: f32) -> Self {
        Self { wet: k.min(1.0), ..Self::default() }
    }

    /// Плод в огне: сперва сохнет, потом чернеет.
    pub fn in_fire(k: f32) -> Self {
        Self { brown: 0.3 * k, dry: (2.0 * k).min(1.0), burnt: (2.0 * k - 1.0).clamp(0.0, 1.0), ..Self::default() }
    }
}

fn blend(a: Color, b: Color, k: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * k, a.g + (b.g - a.g) * k, a.b + (b.b - a.b) * k, a.a)
}

pub fn fruit(pen: &Pen, at: Vec2, r: f32, kind: Kind, look: Look) {
    aged(pen, at, r, kind, Age::default(), look);
}

/// Плод любой свежести. Цвет и форма узнаются всегда, кроме обугленного.
pub fn aged(pen: &Pen, at: Vec2, r: f32, kind: Kind, age: Age, look: Look) {
    let look = look.pure();
    let r = r * (1.0 - 0.28 * age.dry + 0.14 * age.wet);
    let pale = blend(hue(kind.hue), Color::new(0.80, 0.86, 0.88, 1.0), 0.32 * age.wet);
    let tone = blend(pale, Color::new(0.34, 0.24, 0.12, 1.0), 0.50 * age.brown + 0.18 * age.dry);
    let tone = blend(tone, Color::new(0.08, 0.07, 0.07, 1.0), age.burnt);
    let skin = look.paint(tone);
    let (shade, shine) = (
        darker(skin, 0.72),
        look.paint(Color::new(1.0, 1.0, 0.94, 1.0)).with_alpha(0.55 * (1.0 - 2.0 * age.brown.max(age.dry)).max(0.0)),
    );
    let leaf =
        look.paint(blend(Color::new(0.24, 0.50, 0.18, 1.0), Color::new(0.42, 0.30, 0.14, 1.0), age.brown.max(age.dry)));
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
    // Вялый лист повисает, с сухого осыпается.
    let droop = 0.22 - 0.50 * age.brown;
    for side in [-1.0, 1.0] {
        if age.dry < 0.6 {
            pen.limb(top, top + vec2(side * 0.42, droop) * r, r * 0.22, leaf);
        }
    }
    // С мокрого капает, и вода блестит на боках.
    if age.wet > 0.5 {
        let water = look.paint(Color::new(0.56, 0.80, 0.94, 1.0));
        for (x, y, d) in [(-0.62, -0.55, 0.20), (0.10, -1.15, 0.24), (0.68, -0.40, 0.17)] {
            let drop = at + vec2(x, y) * r;
            pen.dot(drop, r * d, water);
            pen.limb(drop, drop + vec2(0.0, 0.24) * r, r * d * 0.9, water);
        }
    }
    let dark = look.paint(darker(tone, 0.55));
    if age.brown > 0.2 && age.dry < 0.5 {
        for (x, y, d) in [(-0.38, 0.12, 0.20), (0.30, -0.26, 0.24), (0.22, 0.34, 0.14)] {
            pen.dot(at + vec2(x, y) * r, r * d, dark);
        }
    }
    if age.dry > 0.3 {
        for (x, y) in [(-0.40, 0.10), (0.02, -0.12), (0.40, 0.12)] {
            pen.limb(at + vec2(x, y + 0.42) * r, at + vec2(x * 0.8, y - 0.42) * r, r * 0.15 * age.dry, dark);
        }
    }
    if age.mould > 0.1 {
        let fuzz = look.paint(Color::new(0.80, 0.86, 0.78, 1.0));
        for (x, y, d) in [(-0.45, 0.38, 0.30), (-0.12, 0.56, 0.24), (0.42, 0.02, 0.27), (-0.22, -0.40, 0.20)] {
            pen.dot(at + vec2(x, y) * r, r * d * age.mould, fuzz);
        }
    }
}

/// Палка с плодами у костра. Как их нарезали, видно сразу, а что выходит — по мере того, как сохнут.
pub fn rack(pen: &Pen, at: Vec2, lean: f32, rack: &Rack, look: Look) {
    let wood = look.paint(Color::new(0.45, 0.28, 0.17, 1.0));
    let tip = at + vec2(lean * 0.20, 0.50);
    pen.limb(at, tip, 0.035, wood);
    let k = rack.done;
    let spot = |t: f32| at + (tip - at) * t;
    match rack.way {
        // Ломти висят рядком и съёживаются.
        0 => {
            for n in 0..4 {
                let age = Age { brown: 0.35 * k, dry: k, ..Age::default() };
                aged(pen, spot(0.40 + 0.18 * n as f32), 0.048, rack.fruit.kind, age, look);
            }
        }
        // Целый снаружи сохнет, а сам преет.
        1 => {
            let age = Age { brown: k, dry: 0.3 * k, mould: (2.0 * k - 1.0).max(0.0), ..Age::default() };
            for n in 0..2 {
                aged(pen, spot(0.50 + 0.36 * n as f32), 0.085, rack.fruit.kind, age, look);
            }
        }
        // Каша сползает по палке в золу.
        _ => {
            let tone = blend(hue(rack.fruit.kind.hue), Color::new(0.12, 0.09, 0.08, 1.0), k);
            for n in 0..4 {
                let t = (0.85 - 0.15 * n as f32) * (1.0 - 0.7 * k);
                pen.dot(spot(t), 0.055 - 0.02 * k, look.paint(tone));
            }
        }
    }
}

/// Вещь сушится у огня: палка с перекладиной, на ней рубаха с рукавами, плащ с меховым воротом,
/// лапти на шнурке, шарф перекинут через перекладину. Мокрая темнее, и с неё капает.
pub fn airing(pen: &Pen, at: Vec2, lean: f32, a: &Airing, time: f32, look: Look) {
    let wood = look.paint(Color::new(0.45, 0.28, 0.17, 1.0));
    let tip = at + vec2(lean * 0.12, 0.80);
    pen.limb(at, tip, 0.04, wood);
    let c = look.paint(crate::figure::tint(&a.garment));
    let bar = |w: f32| pen.limb(tip + vec2(-w, 0.0), tip + vec2(w, 0.0), 0.03, wood);
    let p = |x: f32, y: f32| tip + vec2(x, y);
    let hem = match a.garment.kind {
        Wear::Shirt => {
            bar(0.26);
            // Рукава свисают по краям, стан — посередине.
            pen.shape(&[p(-0.22, 0.0), p(-0.12, 0.0), p(-0.13, -0.22), p(-0.23, -0.20)], darker(c, 0.9));
            pen.shape(&[p(0.12, 0.0), p(0.22, 0.0), p(0.23, -0.20), p(0.13, -0.22)], darker(c, 0.9));
            pen.shape(&[p(-0.14, 0.0), p(0.14, 0.0), p(0.15, -0.40), p(-0.15, -0.40)], c);
            pen.limb(p(-0.06, -0.01), p(0.06, -0.01), 0.03, darker(c, 0.65));
            pen.limb(p(-0.14, -0.36), p(0.14, -0.36), 0.03, look.paint(Color::new(0.90, 0.82, 0.62, 1.0)));
            vec![p(-0.20, -0.21), p(-0.08, -0.41), p(0.07, -0.41), p(0.19, -0.21)]
        }
        Wear::Cloak => {
            bar(0.28);
            pen.shape(&[p(-0.24, 0.0), p(0.24, 0.0), p(0.30, -0.52), p(-0.30, -0.52)], c);
            pen.limb(p(0.0, -0.02), p(0.0, -0.50), 0.012, darker(c, 0.7));
            for k in -4..=4 {
                pen.dot(p(k as f32 * 0.055, 0.0), 0.05, darker(c, 1.25));
            }
            vec![p(-0.22, -0.53), p(-0.05, -0.53), p(0.10, -0.53), p(0.24, -0.53)]
        }
        Wear::Boots => {
            bar(0.20);
            for x in [-0.11, 0.11] {
                pen.limb(p(x, 0.0), p(x, -0.10), 0.010, look.paint(Color::new(0.80, 0.72, 0.55, 1.0)));
                pen.limb(p(x, -0.10), p(x, -0.26), 0.075, c);
                pen.limb(p(x, -0.26), p(x + 0.08, -0.29), 0.065, c);
            }
            vec![p(-0.10, -0.31), p(0.14, -0.33)]
        }
        Wear::Scarf => {
            bar(0.16);
            pen.limb(p(-0.07, 0.0), p(-0.08, -0.34), 0.07, c);
            pen.limb(p(0.07, 0.0), p(0.08, -0.22), 0.07, darker(c, 0.85));
            for x in [-0.10, -0.08, -0.06] {
                pen.limb(p(x, -0.36), p(x, -0.41), 0.008, c);
            }
            vec![p(-0.08, -0.40), p(0.08, -0.25)]
        }
        Wear::Hat => {
            pen.dot(p(0.0, 0.02), 0.11, c);
            vec![p(0.0, -0.09)]
        }
    };
    crate::figure::drips(pen, &hem, a.garment.wet, time + a.slot as f32, look);
}

/// Бамбуковая кружка с пеной. На краю плод, из которого она: по нему и узнают крепость.
pub fn cup(pen: &Pen, at: Vec2, r: f32, kind: Kind, look: Look) {
    cane(pen, at - vec2(0.0, 0.8) * r, at + vec2(0.0, 0.5) * r, 1.3 * r, 1.0, look);
    let brew = blend(hue(kind.hue), Color::new(0.80, 0.60, 0.28, 1.0), 0.35);
    pen.limb(at + vec2(0.0, 0.18) * r, at + vec2(0.0, 0.62) * r, 1.2 * r, look.pure().paint(brew));
    foam(pen, at + vec2(-0.1, 0.95) * r, 0.50 * r, look);
    fruit(pen, at + vec2(0.62, 0.95) * r, 0.40 * r, kind, look);
}

fn foam(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let white = look.paint(Color::new(0.97, 0.94, 0.86, 1.0));
    for (x, y, d) in [(-0.62, 0.0, 0.40), (0.0, 0.14, 0.52), (0.60, 0.02, 0.42)] {
        pen.dot(at + vec2(x, y) * r, d * r, white);
    }
}

/// Лицо того, у кого живот болит или уже нет.
fn queasy(pen: &Pen, at: Vec2, sick: bool, look: Look) {
    let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
    let ink = paint(0.25, 0.18, 0.15);
    pen.dot(at, 0.05, if sick { paint(0.74, 0.80, 0.58) } else { paint(0.93, 0.76, 0.62) });
    for x in [-0.018, 0.018] {
        pen.dot(at + vec2(x, 0.012), 0.007, ink);
    }
    let bend = if sick { 0.012 } else { -0.012 };
    pen.limb(at + vec2(-0.02, -0.022), at + vec2(0.0, -0.022 + bend), 0.009, ink);
    pen.limb(at + vec2(0.0, -0.022 + bend), at + vec2(0.02, -0.022), 0.009, ink);
}

/// Рука с раной: чистой, грязной или воспалившейся.
fn sore_arm(pen: &Pen, at: Vec2, dirty: bool, sore: bool, look: Look) {
    let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
    let skin = paint(0.93, 0.76, 0.62);
    pen.limb(at + vec2(-0.05, -0.045), at + vec2(0.035, 0.035), 0.05, skin);
    pen.dot(at + vec2(0.045, 0.045), 0.032, skin);
    if sore {
        pen.dot(at + vec2(-0.008, -0.005), 0.034, paint(0.88, 0.32, 0.28));
    }
    pen.limb(at + vec2(-0.028, 0.004), at + vec2(0.014, -0.014), 0.013, paint(0.60, 0.08, 0.09));
    if dirty {
        for (x, y) in [(-0.035, -0.018), (0.0, 0.014), (0.012, -0.002)] {
            pen.dot(at + vec2(x, y), 0.009, paint(0.24, 0.17, 0.11));
        }
    }
}

/// Туесок из коры с водой.
pub fn pail(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let bark = look.paint(Color::new(0.80, 0.70, 0.54, 1.0));
    let seam = look.paint(Color::new(0.45, 0.33, 0.22, 1.0));
    let (low, high) = (at - vec2(0.0, 0.75 * r), at + vec2(0.0, 0.75 * r));
    pen.oval(low, vec2(0.80, 0.32) * r, bark);
    pen.shape(
        &[low - vec2(0.80 * r, 0.0), low + vec2(0.80 * r, 0.0), high + vec2(0.95 * r, 0.0), high - vec2(0.95 * r, 0.0)],
        bark,
    );
    pen.limb(at + vec2(-0.86, 0.10) * r, at + vec2(0.86, 0.10) * r, 0.14 * r, seam);
    pen.oval(high, vec2(0.95, 0.38) * r, seam);
    pen.oval(high, vec2(0.80, 0.28) * r, look.paint(Color::new(0.36, 0.60, 0.74, 1.0)));
    pen.oval(high + vec2(-0.25, 0.05) * r, vec2(0.25, 0.07) * r, look.paint(Color::new(0.68, 0.84, 0.92, 1.0)));
}

/// Волокно и кора в воде: сухие торчат торчком, размокшие свешиваются через край.
fn steeping(pen: &Pen, top: Vec2, r: f32, stuff: Stuff, k: f32, look: Look) {
    let water = blend(Color::new(0.36, 0.60, 0.74, 1.0), Color::new(0.58, 0.50, 0.26, 1.0), 0.6 * k);
    pen.oval(top, vec2(0.80, 0.28) * r, look.paint(water));
    match stuff {
        Stuff::Fiber => {
            for i in 0..7 {
                let x = 0.21 * (i as f32 - 3.0);
                let dry =
                    if i % 2 == 0 { Color::new(0.50, 0.70, 0.30, 1.0) } else { Color::new(0.38, 0.58, 0.24, 1.0) };
                let c = look.paint(blend(dry, CORD, 0.55 * k));
                let (root, tip) = (vec2(x * 0.75, -0.05) * r, vec2(x * 1.3, 1.05 - 0.55 * k) * r);
                pen.limb(top + root, top + tip, 0.10 * r, c);
                // Размокшие концы сгибаются и повисают.
                let droop = tip + vec2(0.42 * (x + 0.05).signum(), -0.75) * r * k;
                pen.limb(top + tip, top + droop, 0.09 * r, c);
            }
        }
        Stuff::Bark => {
            let skin = blend(Color::new(0.52, 0.40, 0.28, 1.0), Color::new(0.34, 0.24, 0.16, 1.0), k);
            let ends = (top + vec2(-0.55, 0.05) * r, top + vec2(0.45, 1.05 - 0.35 * k) * r);
            timber(pen, ends, 0.95 * r, Cut::Bark, skin, look);
            let bent = ends.1 + vec2(0.62, -0.50) * r * k;
            pen.limb(ends.1, bent, 0.34 * r, look.paint(skin));
        }
    }
    pen.oval(top - vec2(0.0, 0.16 * r), vec2(0.70, 0.11) * r, look.paint(water).with_alpha(0.75));
}

/// Короб из коры: согнут кольцом, прошит лубом. `full` — сколько плодов видно над краем.
pub fn basket(pen: &Pen, at: Vec2, r: f32, load: Option<(Fruit, u32)>, look: Look) {
    let skin = look.paint(Color::new(0.58, 0.42, 0.27, 1.0));
    let (low, high) = (at - vec2(0.0, 0.95 * r), at + vec2(0.0, 0.95 * r));
    pen.oval(high, vec2(0.80, 0.26) * r, darker(skin, 0.45));
    if let Some((f, n)) = load {
        for i in 0..n.min(3) {
            let x = 0.42 * (i as f32 - 0.5 * (n.min(3) - 1) as f32);
            fruit(pen, high + vec2(x, 0.14) * r, 0.36 * r, f.kind, look);
        }
    }
    pen.oval(low, vec2(0.68, 0.24) * r, darker(skin, 0.8));
    let near = high - vec2(0.0, 0.10 * r);
    pen.shape(
        &[low - vec2(0.68 * r, 0.0), low + vec2(0.68 * r, 0.0), near + vec2(0.80 * r, 0.0), near - vec2(0.80 * r, 0.0)],
        skin,
    );
    pen.limb(near - vec2(0.78 * r, 0.0), near + vec2(0.78 * r, 0.0), 0.16 * r, look.paint(PITH));
    // Шов, где края коры сошлись.
    for i in 0..4 {
        let y = 0.55 - 0.40 * i as f32;
        pen.limb(at + vec2(0.18, y) * r, at + vec2(0.40, y - 0.14) * r, 0.09 * r, look.paint(PITH));
    }
}

/// Туесок с водой, где мокнут плоды. Видно, что в нём лежит, как плоды разбухают, а вода берёт их цвет.
pub fn tub(pen: &Pen, at: Vec2, tub: &Tub, time: f32, look: Look) {
    let r = 0.20;
    pail(pen, at, r, look);
    let k = tub.done.min(1.0);
    let top = at + vec2(0.0, 0.75 * r);
    if let Some(stuff) = tub.load.and_then(|(item, _)| Stuff::of(item)) {
        return steeping(pen, top, r, stuff, k, look);
    }
    let Some((f, n)) = tub.fruit() else { return };
    let water = blend(Color::new(0.36, 0.60, 0.74, 1.0), hue(f.kind.hue), 0.55 * k);
    let sour = f.state == State::Rotten;
    let water = if sour { blend(water, Color::new(0.46, 0.50, 0.24, 1.0), 0.7) } else { water };
    pen.oval(top, vec2(0.80, 0.28) * r, look.paint(water));
    let age = if sour { Age::of(State::Rotten) } else { Age { wet: 0.5 * k, ..Age::default() } };
    for i in 0..n.min(3) {
        // Плоды чуть покачиваются на воде.
        let sway = 0.006 * (time * 1.6 + 2.1 * i as f32).sin();
        let x = if n == 1 { 0.0 } else { 0.42 * (i as f32 - 0.5 * (n.min(3) - 1) as f32) };
        aged(pen, top + vec2(x * r, 0.10 * r + sway), 0.062, f.kind, age, look);
    }
    // Ближний край воды закрывает их снизу.
    pen.oval(top - vec2(0.0, 0.16 * r), vec2(0.70, 0.11) * r, look.paint(water).with_alpha(0.75));
}

/// Бамбук, в котором бродит. По пене и по месту видно, как его поставили.
pub fn vat(pen: &Pen, at: Vec2, vat: &Vat, time: f32, look: Look) {
    let [leaven, place] = vat.ways;
    let top = at + vec2(0.0, 0.36);
    for x in [-0.07, 0.07] {
        cane(pen, at + vec2(x, 0.0), top + vec2(x, 0.0), 0.13, if place == 1 { 1.0 - vat.done } else { 1.0 }, look);
        let brew = blend(hue(vat.kind.hue), Color::new(0.80, 0.60, 0.28, 1.0), 0.35 * vat.done);
        pen.oval(top + vec2(x, 0.02), vec2(0.055, 0.025), look.pure().paint(brew));
        // Пенится только то, что и вправду бродит.
        if [leaven, place] == [0, 0] && vat.done > 0.1 {
            foam(pen, top + vec2(x, 0.04), 0.06 * (0.4 + 0.6 * vat.done), look);
        }
    }
    // Что внутри, видно по плоду, воткнутому сбоку.
    fruit(pen, at + vec2(0.0, 0.10), 0.055, vat.kind, look);
    let bubble = look.paint(Color::new(0.97, 0.94, 0.86, 0.9));
    match [leaven, place] {
        [0, 0] if vat.done < 1.0 => {
            for k in 0..3 {
                let rise = (time * 0.5 + k as f32 / 3.0).fract();
                pen.dot(top + vec2(-0.08 + 0.08 * k as f32, 0.08 + 0.14 * rise), 0.016 * (1.0 - rise), bubble);
            }
        }
        // В углях кипит.
        [_, 1] => {
            for k in 0..3 {
                let rise = (time * 1.4 + k as f32 / 3.0).fract();
                let steam = bubble.with_alpha(0.35 * (1.0 - rise));
                pen.dot(top + vec2(-0.08 + 0.08 * k as f32, 0.08 + 0.34 * rise), 0.05 * (0.5 + rise), steam);
            }
        }
        _ => {}
    }
}

/// Цветок над тем, что прячется в земле: цвет плода виден, а форма — нет.
pub fn flower(pen: &Pen, at: Vec2, h: Hue, sway: f32, look: Look) {
    let stem = look.paint(Color::new(0.27, 0.50, 0.20, 1.0));
    let head = at + vec2(sway, 0.34);
    pen.limb(at, head, 0.035, stem);
    pen.limb(at + vec2(0.0, 0.05), at + vec2(-0.17, 0.15), 0.06, stem);
    pen.limb(at + vec2(0.0, 0.05), at + vec2(0.17, 0.13), 0.06, stem);
    let petal = look.pure().paint(hue(h));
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
    pen.oval(at + vec2(0.0, 0.2) * r, vec2(0.82, 0.23) * r, look.pure().paint(hue(kind.hue)));
    // Из миски выглядывает сам плод: по цвету одному похлёбку не узнать.
    fruit(pen, at + vec2(0.0, 0.52) * r, r * 0.34, kind, look);
}

/// Горшок дном в `at`. Сырой тёмный, сухой бледный, обожжённый рыжий.
pub fn crock(pen: &Pen, at: Vec2, r: f32, skin: Color, look: Look) {
    let skin = look.paint(skin);
    pen.oval(at + vec2(0.0, 0.62) * r, vec2(0.95, 0.66) * r, darker(skin, 0.8));
    pen.oval(at + vec2(-0.12, 0.66) * r, vec2(0.72, 0.52) * r, skin);
    pen.oval(at + vec2(0.0, 1.22) * r, vec2(0.74, 0.22) * r, darker(skin, 1.15));
    pen.oval(at + vec2(0.0, 1.24) * r, vec2(0.56, 0.14) * r, darker(skin, 0.35));
}

/// 0 — только вылеплен, 1 — сухой: высыхая, глина светлеет, но сорт её виден.
pub fn raw_clay(dryness: f32, grade: u8) -> Color {
    darker(soil::color(Cube { matter: Matter::Clay, grade }), 0.75 + 0.75 * dryness)
}

/// Обожжённая глина того же цвета, что и кирпич из неё.
fn fired(grade: u8) -> Color {
    soil::color(Cube { matter: Matter::Brick, grade })
}

/// Барабан: кожа на горшке, стянутая верёвкой. Чем он старше, тем темнее вытерта середина.
pub fn drum(pen: &Pen, at: Vec2, r: f32, (wear, grade, glazed): (f32, u8, bool), look: Look) {
    old_crock(pen, at, r, (0.0, grade, glazed), None, look);
    let (hide, cord) = (look.paint(Color::new(0.87, 0.76, 0.57, 1.0)), look.paint(darker(CORD, 0.8)));
    // Край кожи свисает, и верёвка идёт по нему зигзагом.
    pen.oval(at + vec2(0.0, 1.12) * r, vec2(0.90, 0.32) * r, darker(hide, 0.72));
    for k in 0..6 {
        let x = -0.75 + 0.25 * k as f32;
        let (top, low) = (at + vec2(x, 0.98) * r, at + vec2(x + 0.125, 0.52) * r);
        pen.limb(top, low, 0.07 * r, cord);
        pen.limb(low, at + vec2(x + 0.25, 0.98) * r, 0.07 * r, cord);
    }
    pen.limb(at + vec2(-0.80, 0.98) * r, at + vec2(0.80, 0.98) * r, 0.09 * r, cord);
    pen.oval(at + vec2(0.0, 1.24) * r, vec2(0.86, 0.27) * r, hide);
    pen.oval(at + vec2(0.0, 1.24) * r, vec2(0.46, 0.14) * r, darker(hide, 0.95 - 0.40 * wear));
    if wear >= 0.75 {
        // Первые надрывы.
        for x in [-0.5, 0.45] {
            pen.limb(at + vec2(x, 1.34) * r, at + vec2(x * 0.5, 1.20) * r, 0.05 * r, darker(hide, 0.35));
        }
    }
}

/// Обожжённый горшок: чем он старше, тем больше копоти и трещин.
pub fn old_crock(pen: &Pen, at: Vec2, r: f32, (wear, grade, glazed): (f32, u8, bool), brew: Option<Kind>, look: Look) {
    crock(pen, at, r, darker(fired(grade), 1.0 - 0.35 * wear), look);
    if glazed {
        // Из печи выходит с поливой: зелёные потёки и блик.
        let glaze = look.paint(Color::new(0.20, 0.50, 0.42, 1.0));
        pen.oval(at + vec2(0.0, 1.05) * r, vec2(0.84, 0.22) * r, glaze);
        for (x, drop) in [(-0.6, 0.62), (-0.25, 0.42), (0.15, 0.68), (0.55, 0.50)] {
            pen.limb(at + vec2(x, 1.0) * r, at + vec2(x, drop) * r, 0.20 * r, glaze);
        }
        pen.oval(at + vec2(0.0, 1.24) * r, vec2(0.56, 0.14) * r, look.paint(Color::new(0.10, 0.14, 0.13, 1.0)));
        pen.limb(at + vec2(-0.55, 0.90) * r, at + vec2(-0.62, 0.55) * r, 0.10 * r, look.paint(WHITE));
    }
    let cracks =
        [(-0.45, 0.95, -0.25), (0.40, 1.0, 0.62), (0.05, 0.90, -0.08), (-0.70, 0.75, -0.62), (0.66, 0.8, 0.48)];
    let dark = look.paint(Color::new(0.14, 0.08, 0.06, 1.0));
    for &(x, top, to) in cracks.iter().take((wear * 6.0) as usize) {
        let knee = at + vec2((x + to) / 2.0 + 0.10, top - 0.28) * r;
        pen.limb(at + vec2(x, top) * r, knee, 0.07 * r, dark);
        pen.limb(knee, at + vec2(to, top - 0.60) * r, 0.05 * r, dark);
    }
    if let Some(kind) = brew {
        pen.oval(at + vec2(0.0, 1.24) * r, vec2(0.56, 0.14) * r, look.paint(hue(kind.hue)));
        fruit(pen, at + vec2(0.0, 1.46) * r, r * 0.26, kind, look);
    }
}

pub fn shards(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let skin = look.paint(fired(1));
    for (x, y, k, c) in [(-0.7, 0.1, 1.0, 0.8), (0.1, -0.15, 1.2, 1.0), (0.75, 0.2, 0.8, 0.9)] {
        let c0 = at + vec2(x, y) * r;
        let edge = [vec2(-0.45, -0.1), vec2(0.35, -0.25), vec2(0.5, 0.2), vec2(-0.1, 0.45)];
        pen.shape(&edge.map(|p| c0 + p * r * k), darker(skin, c));
    }
}

const OIL: Color = Color::new(0.93, 0.78, 0.22, 1.0);

/// Плошка с маслом.
pub fn oil(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let skin = look.paint(fired(1));
    let side = [vec2(-1.0, 0.25), vec2(1.0, 0.25), vec2(0.5, -0.55), vec2(-0.5, -0.55)];
    pen.shape(&side.map(|p| at + p * r), darker(skin, 0.8));
    pen.oval(at + vec2(0.0, 0.25) * r, vec2(1.0, 0.36) * r, skin);
    pen.oval(at + vec2(0.0, 0.27) * r, vec2(0.78, 0.25) * r, look.paint(OIL));
    pen.oval(at + vec2(-0.25, 0.33) * r, vec2(0.22, 0.07) * r, look.paint(WHITE));
}

/// Лампа: та же плошка, но с носиком, из которого торчит фитиль.
pub fn lamp(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let skin = look.paint(fired(1));
    let beak = [vec2(0.5, -0.25), vec2(0.6, 0.42), vec2(1.55, 0.52), vec2(1.45, 0.25)];
    pen.shape(&beak.map(|p| at + p * r), darker(skin, 0.9));
    oil(pen, at, r, look);
    pen.limb(at + vec2(0.5, 0.30) * r, at + wick() * r, 0.16 * r, look.paint(CORD));
}

/// Холодный свет гнилушки.
pub const COLD: Color = Color::new(0.45, 0.95, 0.80, 1.0);

/// Кусок трухлявого дерева на шнурке. Чем свежее, тем ярче; `glow` от 0 до 1.
pub fn foxfire(pen: &Pen, at: Vec2, r: f32, glow: f32, look: Look) {
    pen.limb(
        at - vec2(0.9 * r, 0.2 * r),
        at + vec2(0.9 * r, 0.2 * r),
        1.3 * r,
        look.paint(Color::new(0.35, 0.26, 0.20, 1.0)),
    );
    // Светится само, поэтому во тьме не темнеет.
    for (x, y, size) in [(-0.45, 0.05, 0.36), (0.25, 0.20, 0.44), (0.60, -0.15, 0.24)] {
        pen.dot(at + vec2(x, y) * r, size * r, COLD.with_alpha(0.35 + 0.65 * glow));
    }
}

/// Где у лампы единичного размера кончик фитиля.
pub fn wick() -> Vec2 {
    vec2(1.55, 0.62)
}

/// Сложенные кирпичи печи. Из каких они сортов, видно: от этого зависит жар.
pub fn kiln(pen: &Pen, bricks: &[Cube], done: bool, glow: Option<Color>, look: Look) {
    let rows: [(f32, f32, usize); 3] = [(0.58, 0.02, 4), (0.50, 0.33, 3), (0.32, 0.64, 2)];
    if done {
        // Обмазка из глины между кирпичами.
        let clay = look.paint(darker(soil::color(CLAY), 0.8));
        pen.shape(&[vec2(-0.70, -0.14), vec2(0.70, -0.14), vec2(0.60, 0.55), vec2(-0.60, 0.55)], clay);
        pen.oval(vec2(0.0, 0.52), vec2(0.60, 0.48), clay);
    }
    let mut left = bricks.iter();
    for (half, y, n) in rows {
        for k in 0..n {
            let Some(&b) = left.next() else { return };
            let wide = 2.0 * half / n as f32;
            let x = -half + wide * (k as f32 + 0.5);
            let skin = look.paint(soil::color(b));
            let (w, h) = (wide * 0.44, 0.125);
            let c = vec2(x, y + 0.03);
            pen.shape(&[c + vec2(-w, -h), c + vec2(w, -h), c + vec2(w, h), c + vec2(-w, h)], darker(skin, 0.72));
            pen.shape(&[c + vec2(-w, -h * 0.6), c + vec2(w, -h * 0.6), c + vec2(w, h), c + vec2(-w, h)], skin);
        }
    }
    if done {
        let dark = look.paint(Color::new(0.07, 0.05, 0.05, 1.0));
        pen.oval(vec2(0.0, 0.93), vec2(0.16, 0.07), dark);
        pen.oval(vec2(0.0, 0.08), vec2(0.27, 0.25), dark);
        if let Some(glow) = glow {
            pen.oval(vec2(0.0, 0.05), vec2(0.23, 0.20), glow);
        }
    }
}

/// Глина и земля вообще, когда речь не об одном сорте.
const CLAY: Cube = Cube { matter: Matter::Clay, grade: 1 };
const TURF: Cube = Cube { matter: Matter::Turf, grade: 1 };

/// Ком сырой глины.
pub fn lump(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let skin = look.paint(soil::color(CLAY));
    pen.oval(at, vec2(1.0, 0.72) * r, darker(skin, 0.75));
    pen.oval(at + vec2(-0.1, 0.12) * r, vec2(0.8, 0.5) * r, skin);
}

/// У каждой породы свой тон: жар у них разный, а у полена кроны уже не видно.
pub fn bark(breed: Breed) -> Color {
    let (r, g, b) = match (breed.bark, breed.crown) {
        (Bark::Pale, Crown::Round) => (0.84, 0.78, 0.68),
        (Bark::Pale, Crown::Sharp) => (0.62, 0.69, 0.72),
        (Bark::Dark, Crown::Round) => (0.30, 0.18, 0.12),
        (Bark::Dark, Crown::Sharp) => (0.24, 0.26, 0.33),
        (Bark::Red, Crown::Round) => (0.66, 0.27, 0.14),
        (Bark::Red, Crown::Sharp) => (0.74, 0.50, 0.14),
    };
    Color::new(r, g, b, 1.0)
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
pub fn armful(pen: &Pen, f: Fruit, n: u32, age: Age, look: Look) {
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
        aged(pen, vec2(x, y), r, f.kind, age, look);
    }
}

pub const PITH: Color = Color::new(0.85, 0.68, 0.45, 1.0);

/// Одна палка, полено, бревно или доска вдоль отрезка. `r` — толщина бревна.
pub fn timber(pen: &Pen, (from, to): (Vec2, Vec2), r: f32, cut: Cut, bark: Color, look: Look) {
    let (skin, pith) = (look.paint(bark), look.paint(PITH));
    match cut {
        Cut::Stick => {
            pen.limb(from, to, r * 0.30, skin);
            let knot = from.lerp(to, 0.6);
            pen.limb(knot, knot + vec2(0.35, 0.75) * r, r * 0.22, skin);
        }
        Cut::Log => {
            pen.limb(from, to, r, darker(skin, 0.8));
            pen.limb(from + vec2(0.0, 0.12) * r, to + vec2(0.0, 0.12) * r, r * 0.7, skin);
            pen.dot(to, r * 0.50, pith);
            pen.dot(to, r * 0.25, darker(pith, 0.8));
        }
        Cut::Billet => {
            pen.limb(from, to, r * 0.62, skin);
            pen.limb(from + vec2(0.0, 0.16) * r, to + vec2(0.0, 0.16) * r, r * 0.34, pith);
        }
        // Завиток: снаружи тёмная кора, изнутри светлый луб.
        Cut::Bark => {
            let up = vec2(0.0, 0.42) * r;
            pen.shape(&[from - up, to - up * 0.8, to + up, from + up * 0.8], darker(skin, 0.75));
            pen.shape(&[from - up * 0.4, to - up * 0.3, to + up * 0.7, from + up * 0.5], pith);
        }
        Cut::Plank => {
            let up = vec2(0.0, 0.22) * r;
            pen.shape(&[from - up, to - up, to + up, from + up], pith);
            // Кромка с корой: порода видна и по доске.
            pen.limb(from - up, to - up, r * 0.12, skin);
        }
    }
}

/// Охапка у груди.
pub fn bundle(pen: &Pen, cut: Cut, n: u32, s: &Settler, look: Look) {
    let tied = s.has_rope && matches!(cut, Cut::Stick | Cut::Billet);
    if cut == Cut::Log {
        for breed in s.held_breeds(1) {
            timber(pen, (vec2(-0.34, 0.86), vec2(0.62, 0.92)), 0.24, cut, bark(breed), look);
        }
        return;
    }
    let rows = (n / 2).clamp(1, if tied { 7 } else { 5 });
    for (k, breed) in s.held_breeds(rows).into_iter().enumerate() {
        let y = 0.62 + 0.075 * k as f32;
        let tilt = if k % 2 == 0 { 0.04 } else { -0.02 };
        timber(pen, (vec2(-0.12, y), vec2(0.42, y + tilt)), 0.13, cut, bark(breed), look);
    }
    if tied {
        let top = 0.62 + 0.075 * rows as f32;
        pen.limb(vec2(0.14, 0.57), vec2(0.16, top), 0.03, look.paint(CORD));
    }
}

/// Камень или палка в кисти; `dir` — куда замахнулись.
pub fn tool(pen: &Pen, hand: Vec2, dir: Vec2, tool: Tool, wear: f32, look: Look) {
    match tool {
        Tool::Hand => {}
        Tool::Stick => {
            timber(pen, (hand - dir * 0.08, hand + dir * 0.46), 0.17, Cut::Stick, bark(Breed::all()[2]), look)
        }
        Tool::Stone => stone(pen, hand + dir * 0.06, 0.10, look),
        Tool::Flake => flake(pen, hand + dir * 0.07, dir, 0.11, look),
        Tool::Axe => axe(pen, hand - dir * 0.10, dir, 1.0, wear, look),
        // Тесло рисуют отдельно: у него есть своя руда.
        Tool::Adze => {}
        Tool::Wedge => wedge(pen, hand, dir, 0.13, wear, look),
    }
}

/// Клин: светлый скос, опалённое остриё. От ударов он короче, а верх размочален.
pub fn wedge(pen: &Pen, at: Vec2, dir: Vec2, r: f32, wear: f32, look: Look) {
    let side = vec2(-dir.y, dir.x);
    let top = at - dir * r * (1.0 - 0.6 * wear);
    let tip = at + dir * r;
    let wide = r * 0.48;
    let edge = [top + side * wide, top - side * wide, tip - side * r * 0.08, tip + side * r * 0.08];
    pen.shape(&edge, look.paint(Color::new(0.58, 0.40, 0.22, 1.0)));
    let face = [top + side * wide * 0.8, top, tip];
    pen.shape(&face, look.paint(Color::new(0.82, 0.64, 0.40, 1.0)));
    pen.limb(at + dir * r * 0.72, tip, r * 0.22, look.paint(Color::new(0.16, 0.11, 0.09, 1.0)));
    if wear > 0.0 {
        for x in [-1.0, -0.4, 0.3, 1.0f32] {
            let root = top + side * wide * x;
            let end = root + (side * x * 0.35 - dir * 0.30) * r * wear.max(0.3);
            pen.limb(root, end, r * 0.14, look.paint(Color::new(0.82, 0.64, 0.40, 1.0)));
        }
    }
}

const CORD: Color = Color::new(0.80, 0.70, 0.42, 1.0);

/// Острый скол: узкий, светлый по режущему краю.
pub fn flake(pen: &Pen, at: Vec2, dir: Vec2, r: f32, look: Look) {
    let side = vec2(-dir.y, dir.x);
    let edge = [at - dir * r, at + side * r * 0.55, at + dir * r * 1.3, at - side * r * 0.35];
    pen.shape(&edge, look.paint(Color::new(0.36, 0.38, 0.46, 1.0)));
    let shine = [at - dir * r * 0.5, at + side * r * 0.45, at + dir * r * 1.2];
    pen.shape(&shine, look.paint(Color::new(0.80, 0.83, 0.90, 1.0)));
}

/// Обмотка: чем больше износ, тем сильнее она разлохмачена.
fn lashing(pen: &Pen, head: Vec2, dir: Vec2, k: f32, wear: f32, look: Look) {
    let side = vec2(dir.y, -dir.x);
    for t in [-0.035, 0.0, 0.035] {
        let c = head + dir * t * k;
        pen.limb(c - side * 0.035 * k, c + side * 0.035 * k, 0.018 * k, look.paint(CORD));
    }
    for n in 0..(wear * 5.0) as u32 {
        let c = head + dir * (0.02 * n as f32 - 0.04) * k - side * 0.03 * k;
        pen.limb(c, c - side * (0.05 + 0.02 * n as f32) * k - dir * 0.05 * k, 0.012 * k, look.paint(CORD));
    }
}

/// Топор: видно всё, из чего он связан, — палку, скол и верёвку. Скол от работы крошится.
pub fn axe(pen: &Pen, butt: Vec2, dir: Vec2, k: f32, wear: f32, look: Look) {
    let side = vec2(dir.y, -dir.x);
    let head = butt + dir * 0.44 * k;
    pen.limb(butt, butt + dir * 0.52 * k, 0.05 * k, look.paint(Color::new(0.46, 0.30, 0.17, 1.0)));
    flake(pen, head + side * 0.07 * k, side, (0.13 - 0.05 * wear) * k, look);
    lashing(pen, head, dir, k, wear, look);
}

pub fn tone(ore: Ore) -> Color {
    match ore.tone {
        Tone::Ginger => Color::new(0.86, 0.45, 0.22, 1.0),
        Tone::Gold => Color::new(0.93, 0.76, 0.26, 1.0),
        Tone::White => Color::new(0.86, 0.88, 0.92, 1.0),
        Tone::Blue => Color::new(0.36, 0.56, 0.82, 1.0),
        Tone::Dark => Color::new(0.25, 0.23, 0.30, 1.0),
    }
}

/// Цвет узора: по тёмной руде светлый, по остальным тёмный.
fn mark(ore: Ore) -> Color {
    darker(tone(ore), if ore.tone == Tone::Dark { 2.6 } else { 0.42 })
}

/// Блик. Он бывает только у руды и у того, что из неё сделано.
pub fn glint(pen: &Pen, at: Vec2, r: f32, salt: f32, look: Look) {
    let beat = (get_time() as f32 * 1.3 + salt).sin().max(0.0).powi(6);
    let (r, white) = (r * (0.45 + 0.55 * beat), look.paint(WHITE));
    for dir in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
        let side = vec2(dir.y, dir.x) * 0.16;
        pen.shape(&[at - dir * r, at + side * r, at + dir * r, at - side * r], white);
    }
}

/// Узор поверх куска: крап или слои поперёк `dir`.
fn grain(pen: &Pen, ore: Ore, at: Vec2, dir: Vec2, r: f32, look: Look) {
    let look = look.pure();
    let (side, c) = (vec2(-dir.y, dir.x), look.paint(mark(ore)));
    match ore.grain {
        Grain::Smooth => {}
        Grain::Speckled => {
            for (x, y) in [(-0.30, -0.20), (0.22, -0.35), (0.02, 0.10), (-0.22, 0.42), (0.30, 0.36)] {
                pen.dot(at + side * x * r + dir * y * r, 0.13 * r, c);
            }
        }
        Grain::Banded => {
            for y in [-0.42, 0.0, 0.42] {
                let mid = at + dir * y * r;
                pen.limb(mid - side * 0.42 * r, mid + side * 0.42 * r, 0.14 * r, c);
            }
        }
    }
}

/// Гранёный кристалл: такая форма у любой руды и ни у чего больше.
fn crystal(pen: &Pen, ore: Ore, foot: Vec2, dir: Vec2, r: f32, look: Look) {
    let look = look.pure();
    let (side, body) = (vec2(-dir.y, dir.x), tone(ore));
    let at = |x: f32, y: f32| foot + side * x * r + dir * y * r;
    let (left, right, up, tip) = (at(-0.42, 0.0), at(0.42, 0.0), 1.15, at(0.05, 1.75));
    pen.shape(&[left, right, at(0.50, up), tip, at(-0.50, up)], look.paint(body));
    // Тёмная грань держит форму, даже когда цвет почти не виден.
    pen.shape(&[at(0.08, 0.0), right, at(0.50, up), tip], look.paint(darker(body, 0.68)));
    grain(pen, ore, at(0.0, 0.66), dir, r * 0.95, look);
}

/// Друза руды: чем больше кусков осталось, тем больше кристаллов.
pub fn druse(pen: &Pen, at: Vec2, r: f32, ore: Ore, left: u8, look: Look) {
    let spikes = [(0.0, 0.0, 1.0), (-0.75, -0.55, 0.80), (0.75, 0.55, 0.72)];
    for &(x, lean, k) in spikes.iter().take(left.clamp(1, 3) as usize).rev() {
        crystal(pen, ore, at + vec2(x * r, 0.0), vec2(lean, 1.0).normalize(), r * k, look);
    }
    glint(pen, at + vec2(-0.22, 1.25) * r, 0.42 * r, at.x * 9.0 + ore.index() as f32, look);
}

/// Кусок руды в руке или за поясом.
pub fn chunk(pen: &Pen, at: Vec2, r: f32, ore: Ore, look: Look) {
    druse(pen, at - vec2(0.0, 0.8) * r, r, ore, 1, look);
}

/// Куски древесного угля: чёрные и матовые. Блестит в этом мире только руда.
pub fn char_lumps(pen: &Pen, at: Vec2, r: f32, n: u32, look: Look) {
    let paint = |k: f32| look.paint(Color::new(0.20 * k, 0.19 * k, 0.21 * k, 1.0));
    let spots = [(-1.0, 0.0), (0.9, -0.1), (0.0, 1.0), (1.9, 0.9), (-1.8, 0.9), (0.9, 1.9)];
    for (x, y) in spots.into_iter().take(n as usize) {
        let c = at + vec2(x, y) * r;
        let edge = [vec2(-1.0, -0.5), vec2(0.2, -0.8), vec2(1.0, -0.2), vec2(0.7, 0.7), vec2(-0.5, 0.8)];
        pen.shape(&edge.map(|p| c + p * r), paint(0.75));
        let face = [vec2(-0.6, 0.0), vec2(0.4, -0.2), vec2(0.6, 0.6), vec2(-0.4, 0.7)];
        pen.shape(&face.map(|p| c + p * r), paint(1.55));
        // Волокна дерева видны и в угле.
        pen.limb(c + vec2(-0.35, 0.35) * r, c + vec2(0.45, 0.20) * r, 0.14 * r, paint(0.8));
    }
}

/// Лезвие: цвет и узор те же, что у руды. Сточенное короче.
pub fn blade(pen: &Pen, at: Vec2, dir: Vec2, r: f32, ore: Ore, wear: f32, look: Look) {
    let look = look.pure();
    let side = vec2(-dir.y, dir.x);
    let end = 1.0 - 1.1 * wear;
    let edge = [at - dir * r - side * r * 0.38, at - dir * r + side * r * 0.38];
    let tip = [at + dir * r * end + side * r * 0.75, at + dir * r * end - side * r * 0.75];
    pen.shape(&[edge[0], edge[1], tip[0], tip[1]], look.paint(tone(ore)));
    grain(pen, ore, at - dir * r * 0.55 * wear, dir, r * (1.0 - 0.5 * wear), look);
    pen.limb(tip[0], tip[1], 0.16 * r, look.paint(Color::new(0.97, 0.96, 0.92, 1.0)));
    glint(pen, tip[0], 0.45 * r, ore.index() as f32, look);
}

/// Застывшая лужица металла.
pub fn puddle(pen: &Pen, at: Vec2, r: f32, ore: Ore, look: Look) {
    let (body, look) = (tone(ore), look.pure());
    let blob = |k: f32, up: f32, c: Color| {
        for (x, y, w) in [(0.0, 0.0, 1.0), (0.75, 0.10, 0.50), (-0.70, -0.12, 0.42)] {
            pen.oval(at + vec2(x, y + up) * r, vec2(w, 0.42 * w) * r * k, look.paint(c));
        }
    };
    blob(1.0, 0.0, darker(body, 0.68));
    blob(0.80, 0.07, body);
    glint(pen, at + vec2(-0.2, 0.14) * r, 0.40 * r, ore.index() as f32, look);
}

/// Подвеска: капля того же цвета и узора, что и руда. `at` — её ушко.
pub fn pendant(pen: &Pen, at: Vec2, r: f32, ore: Ore, look: Look) {
    let c = at - vec2(0.0, 1.35 * r);
    let drop =
        [vec2(0.0, 1.35), vec2(0.62, 0.35), vec2(0.70, -0.35), vec2(0.0, -0.95), vec2(-0.70, -0.35), vec2(-0.62, 0.35)];
    let paint = look.pure();
    pen.shape(&drop.map(|p| c + p * r), paint.paint(tone(ore)));
    pen.shape(
        &[c + drop[0] * r, c + drop[1] * r, c + drop[2] * r, c + drop[3] * r],
        paint.paint(darker(tone(ore), 0.72)),
    );
    grain(pen, ore, c - vec2(0.0, 0.1 * r), vec2(0.0, 1.0), 0.75 * r, look);
    glint(pen, c + vec2(-0.25, 0.35) * r, 0.7 * r, 3.0 + ore.index() as f32, look);
}

/// Бубенец: круглый, с прорезью и язычком. `at` — ушко, `swing` — наклон.
pub fn bell(pen: &Pen, at: Vec2, r: f32, ore: Ore, swing: f32, look: Look) {
    let paint = look.pure();
    let (down, side) = (vec2(swing.sin(), -swing.cos()), vec2(swing.cos(), swing.sin()));
    let c = at + down * 1.15 * r;
    pen.dot(at + down * 0.12 * r, 0.24 * r, paint.paint(darker(tone(ore), 0.62)));
    pen.dot(c, r, paint.paint(darker(tone(ore), 0.72)));
    pen.dot(c - side * 0.14 * r - down * 0.10 * r, 0.80 * r, paint.paint(tone(ore)));
    grain(pen, ore, c - down * 0.30 * r, down, 0.62 * r, look);
    let dark = look.paint(Color::new(0.10, 0.08, 0.10, 1.0));
    pen.limb(c - side * 0.62 * r + down * 0.34 * r, c + side * 0.62 * r + down * 0.34 * r, 0.18 * r, dark);
    pen.dot(c + down * 0.42 * r, 0.20 * r, dark);
    glint(pen, c - side * 0.35 * r - down * 0.4 * r, 0.55 * r, 5.0 + ore.index() as f32, look);
}

/// Бубенец на верёвке между двумя колышками. Начало — середина гекса.
pub fn bell_cord(pen: &Pen, ore: Ore, swing: f32, look: Look) {
    let wood = look.paint(Color::new(0.45, 0.28, 0.17, 1.0));
    let cord = look.paint(Color::new(0.72, 0.60, 0.38, 1.0));
    for x in [-0.55, 0.55] {
        pen.limb(vec2(x, -0.12), vec2(x * 0.96, 0.62), 0.07, wood);
        pen.dot(vec2(x * 0.96, 0.54), 0.05, cord);
    }
    let mid = vec2(0.06 * swing, 0.43);
    pen.limb(vec2(-0.53, 0.54), mid, 0.028, cord);
    pen.limb(mid, vec2(0.53, 0.54), 0.028, cord);
    bell(pen, mid, 0.115, ore, swing, look);
}

/// Тесло: лезвие поперёк палки.
pub fn adze(pen: &Pen, butt: Vec2, dir: Vec2, k: f32, ore: Ore, wear: f32, look: Look) {
    let side = vec2(dir.y, -dir.x);
    let head = butt + dir * 0.46 * k;
    pen.limb(butt, butt + dir * 0.52 * k, 0.05 * k, look.paint(Color::new(0.46, 0.30, 0.17, 1.0)));
    blade(pen, head + side * 0.10 * k, (side - dir * 0.45).normalize(), 0.13 * k, ore, wear, look);
    lashing(pen, head, dir, k, 0.0, look);
}

/// Моток верёвки.
pub fn rope(pen: &Pen, at: Vec2, r: f32, look: Look) {
    pen.dot(at, r, look.paint(darker(CORD, 0.75)));
    pen.dot(at, r * 0.82, look.paint(CORD));
    pen.dot(at, r * 0.52, look.paint(darker(CORD, 0.75)));
    pen.dot(at, r * 0.34, look.paint(darker(CORD, 0.40)));
}

/// Всё, что заткнуто за пояс, видно: от этого зависит, на что человек способен.
pub fn belt(pen: &Pen, s: &Settler, look: Look) {
    if s.has_stick {
        let ends = (vec2(-0.26, 0.38), vec2(-0.10, 0.80));
        timber(pen, ends, 0.13, Cut::Stick, bark(Breed::all()[2]), look);
        if s.stub > 0 {
            // Верх обуглен, и тем ниже, чем меньше осталось.
            let gone = 0.25 + 0.35 * (1.0 - s.stub as f32 / tlr_sim::settler::TORCH_TICKS as f32);
            pen.limb(ends.1, ends.1.lerp(ends.0, gone), 0.045, look.paint(BURNT));
        }
    }
    if s.has_axe {
        axe(pen, vec2(-0.14, 0.26), vec2(-0.12, 0.99), 0.85, s.axe_wear, look);
    }
    if s.has_wedge {
        wedge(pen, vec2(-0.12, 0.50), vec2(0.0, -1.0), 0.085, s.wedge_wear, look);
    }
    if let Some(ore) = s.adze {
        adze(pen, vec2(0.10, 0.24), vec2(0.12, 0.99), 0.70, ore, s.adze_wear, look);
    }
    if let Some(ore) = s.ore {
        chunk(pen, vec2(0.21, 0.50), 0.075, ore, look);
    }
    if let Some(ore) = s.blade {
        blade(pen, vec2(0.20, 0.50), vec2(0.0, -1.0), 0.08, ore, 0.0, look);
    }
    if let Some(made) = s.casting {
        let at = vec2(-0.17, 0.59);
        if made.bell { bell(pen, at, 0.06, made.ore, 0.0, look) } else { pendant(pen, at, 0.06, made.ore, look) }
    }
    if s.has_rope {
        rope(pen, vec2(-0.02, 0.52), 0.065, look);
    }
    if s.has_stone {
        stone(pen, vec2(0.15, 0.54), 0.055, look);
    }
    if s.has_flake {
        flake(pen, vec2(0.07, 0.50), vec2(0.0, -1.0), 0.07, look);
    }
}

pub fn stone(pen: &Pen, at: Vec2, r: f32, look: Look) {
    let grey = look.paint(Color::new(0.62, 0.62, 0.68, 1.0));
    let edge = [vec2(-0.9, -0.5), vec2(0.3, -0.9), vec2(1.1, -0.1), vec2(0.5, 0.9), vec2(-0.7, 0.7)];
    pen.shape(&edge.map(|p| at + p * r), darker(grey, 0.7));
    let face = [vec2(-0.7, -0.2), vec2(0.4, -0.5), vec2(0.5, 0.8), vec2(-0.6, 0.6)];
    pen.shape(&face.map(|p| at + p * r), grey);
}

/// Руда вообще, когда речь не о какой-то одной.
const ANY: Ore = Ore { tone: Tone::White, grain: Grain::Smooth };

/// Знак на куске коры: слева вещь, справа то, что о ней узнали. Читается без слов.
pub fn sign(pen: &Pen, at: Vec2, note: &Note, look: Look) {
    let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
    let brown = paint(0.30, 0.19, 0.12);
    let wood = Color::new(0.45, 0.28, 0.17, 1.0);
    let piece = |x: f32, cut: Cut| {
        let (a, b) = (at + vec2(x - 0.065, -0.015), at + vec2(x + 0.065, 0.015));
        timber(pen, (a, b), 0.085, cut, wood, look);
    };
    let (left, right) = (-0.17, 0.17);
    match note {
        Note::Food(food, savour) => {
            match food.prep {
                Prep::Stewed => bowl(pen, at + vec2(left, 0.01), 0.075, food.kind, look),
                Prep::Soaked => aged(pen, at + vec2(left, 0.0), 0.055, food.kind, Age::soaking(1.0), look),
                Prep::Raw => fruit(pen, at + vec2(left, 0.0), 0.055, food.kind, look),
            }
            let c = at + vec2(right, 0.0);
            if !savour.edible {
                // Сырым не съесть: плоду место в горшке.
                let clay = Cube { matter: Matter::Clay, grade: 1 };
                crock(pen, c - vec2(0.0, 0.07), 0.07, soil::color(clay), look);
            } else if savour.force < 0.0 {
                let red = paint(0.72, 0.12, 0.10);
                pen.limb(c + vec2(-0.05, -0.05), c + vec2(0.05, 0.05), 0.026, red);
                pen.limb(c + vec2(-0.05, 0.05), c + vec2(0.05, -0.05), 0.026, red);
            } else {
                let green = paint(0.16, 0.46, 0.18);
                pen.limb(c + vec2(-0.06, 0.0), c + vec2(-0.015, -0.05), 0.026, green);
                pen.limb(c + vec2(-0.015, -0.05), c + vec2(0.065, 0.055), 0.026, green);
            }
        }
        Note::Truth(Truth::Yields(tool, thing)) => {
            let c = at + vec2(left, 0.0);
            match thing {
                Thing::Tree | Thing::Trunk => {
                    pen.limb(c - vec2(0.0, 0.075), c + vec2(0.0, 0.07), 0.030, brown);
                    if *thing == Thing::Tree {
                        pen.dot(c + vec2(0.0, 0.035), 0.055, paint(0.18, 0.44, 0.20));
                    } else {
                        pen.limb(c + vec2(0.0, 0.02), c + vec2(0.04, 0.05), 0.018, brown);
                    }
                }
                Thing::Log => piece(left, Cut::Log),
                Thing::Billet => piece(left, Cut::Billet),
                Thing::Fiber => blades(pen, c, paint(0.62, 0.55, 0.25)),
                Thing::Grass => blades(pen, c, paint(0.20, 0.48, 0.18)),
                Thing::Bamboo => {
                    for x in [-0.045, 0.0, 0.045] {
                        cane(pen, c + vec2(x, -0.075), c + vec2(x, 0.075), 0.024, 1.0, look);
                    }
                }
                Thing::Cane => cane(pen, c - vec2(0.075, 0.0), c + vec2(0.075, 0.0), 0.034, 1.0, look),
                Thing::Rock => stone(pen, c, 0.075, look),
                Thing::Vein => {
                    stone(pen, c, 0.075, look);
                    chunk(pen, c, 0.04, ANY, look);
                }
                Thing::Clay => lump(pen, c, 0.07, look),
                Thing::Turf => {
                    pen.oval(c - vec2(0.0, 0.03), vec2(0.085, 0.035), look.paint(soil::color(TURF)));
                    blades(pen, c, look.paint(soil::color(TURF)));
                }
                Thing::Water => pen.oval(c, vec2(0.07, 0.04), paint(0.20, 0.40, 0.75)),
            }
            match tool {
                Tool::Stone => stone(pen, at, 0.038, look),
                Tool::Flake => flake(pen, at, vec2(0.3, 0.95), 0.045, look),
                Tool::Axe => axe(pen, at - vec2(0.0, 0.08), vec2(0.0, 1.0), 0.30, 0.0, look),
                Tool::Adze => adze(pen, at - vec2(0.0, 0.08), vec2(0.0, 1.0), 0.30, ANY, 0.0, look),
                Tool::Wedge => wedge(pen, at, vec2(0.0, -1.0), 0.06, 0.0, look),
                Tool::Stick => pen.limb(at - vec2(0.02, 0.05), at + vec2(0.02, 0.05), 0.022, brown),
                Tool::Hand => pen.dot(at, 0.026, paint(0.86, 0.62, 0.46)),
            }
            match (tool, thing) {
                (_, Thing::Tree) => piece(right, Cut::Stick),
                (Tool::Flake | Tool::Axe, Thing::Bamboo) => {
                    let c = at + vec2(right, 0.0);
                    for y in [-0.025, 0.025] {
                        cane(pen, c + vec2(-0.07, y), c + vec2(0.07, y), 0.03, 1.0, look);
                    }
                }
                // Жерди крест-накрест и верёвка.
                (Tool::Hand, Thing::Cane) => {
                    let c = at + vec2(right, 0.0);
                    cane(pen, c + vec2(-0.06, -0.06), c + vec2(0.06, 0.06), 0.03, 1.0, look);
                    cane(pen, c + vec2(-0.06, 0.06), c + vec2(0.06, -0.06), 0.03, 1.0, look);
                    rope(pen, c, 0.028, look);
                }
                (Tool::Axe, Thing::Trunk) | (Tool::Hand, Thing::Log) => piece(right, Cut::Log),
                (Tool::Axe | Tool::Wedge, Thing::Log) => piece(right, Cut::Billet),
                (Tool::Adze, Thing::Billet) => piece(right, Cut::Plank),
                (Tool::Stone, Thing::Vein) => chunk(pen, at + vec2(right, 0.0), 0.06, ANY, look),
                (Tool::Flake, Thing::Trunk) => piece(right, Cut::Bark),
                // Вмятина от пальцев.
                (_, Thing::Clay) => {
                    lump(pen, at + vec2(right, 0.0), 0.07, look);
                    pen.dot(at + vec2(right, 0.015), 0.022, look.paint(darker(soil::color(CLAY), 0.45)));
                }
                (_, Thing::Turf) => soil::cube(pen, at + vec2(right, 0.0), 0.06, TURF, look),
                (_, Thing::Fiber) => rope(pen, at + vec2(right, 0.0), 0.055, look),
                (Tool::Stone, Thing::Rock) => flake(pen, at + vec2(right, 0.0), vec2(0.3, 0.95), 0.06, look),
                (_, Thing::Grass) => blades(pen, at + vec2(right, 0.0), paint(0.62, 0.55, 0.25)),
                (_, Thing::Rock) => stone(pen, at + vec2(right, 0.0), 0.045, look),
                _ => {}
            }
        }
        Note::Truth(Truth::Axe) => {
            piece(left - 0.02, Cut::Stick);
            flake(pen, at + vec2(left + 0.09, 0.0), vec2(0.3, 0.95), 0.045, look);
            rope(pen, at + vec2(0.02, 0.0), 0.04, look);
            axe(pen, at + vec2(right - 0.02, -0.08), vec2(0.0, 1.0), 0.34, 0.0, look);
        }
        // Дрова, сверху земля — и чёрные куски.
        Note::Truth(Truth::Char) => {
            piece(left, Cut::Billet);
            soil::cube(pen, at + vec2(left, 0.06), 0.05, TURF, look);
            blaze(pen, at + vec2(0.0, 0.0), look);
            char_lumps(pen, at + vec2(right, -0.03), 0.035, 3, look);
        }
        Note::Truth(Truth::Wedge) => {
            piece(left - 0.02, Cut::Stick);
            flake(pen, at + vec2(left + 0.09, 0.0), vec2(0.3, 0.95), 0.045, look);
            blaze(pen, at + vec2(0.03, 0.0), look);
            wedge(pen, at + vec2(right, 0.0), vec2(0.0, -1.0), 0.08, 0.0, look);
        }
        Note::Truth(Truth::Blade) => {
            chunk(pen, at + vec2(left - 0.02, 0.0), 0.055, ANY, look);
            char_lumps(pen, at + vec2(-0.04, -0.02), 0.026, 3, look);
            stone(pen, at + vec2(0.06, 0.0), 0.038, look);
            blade(pen, at + vec2(right, 0.0), vec2(0.0, -1.0), 0.06, ANY, 0.0, look);
        }
        Note::Truth(Truth::Adze) => {
            blade(pen, at + vec2(left - 0.02, 0.0), vec2(0.0, -1.0), 0.05, ANY, 0.0, look);
            piece(-0.05, Cut::Stick);
            rope(pen, at + vec2(0.06, 0.0), 0.035, look);
            adze(pen, at + vec2(right - 0.02, -0.08), vec2(0.0, 1.0), 0.34, ANY, 0.0, look);
        }
        // Предостережение: дело и красный крест.
        Note::Way(aspect) => {
            let c = at + vec2(left, 0.0);
            match aspect {
                Aspect::Soak => rope(pen, c, 0.06, look),
                Aspect::Knot => axe(pen, c - vec2(0.0, 0.08), vec2(0.0, 1.0), 0.34, 0.0, look),
                Aspect::Temper => lump(pen, c, 0.07, look),
                Aspect::Hearth => crock(pen, c - vec2(0.0, 0.06), 0.07, raw_clay(1.0, 1), look),
                Aspect::Heat => blaze(pen, c, look),
                Aspect::Blow => chunk(pen, c, 0.06, ANY, look),
                Aspect::Edge => blade(pen, c, vec2(0.0, -1.0), 0.06, ANY, 0.0, look),
                Aspect::Vault | Aspect::Draft => small_kiln(pen, c, look),
                Aspect::Leaven | Aspect::Warmth => cup(pen, c, 0.06, PLUM, look),
                Aspect::Hide | Aspect::Tension => drum(pen, c - vec2(0.0, 0.06), 0.07, (0.0, 1, false), look),
                Aspect::Slice | Aspect::Store => aged(pen, c, 0.055, PLUM, Age::of(State::Dried), look),
                Aspect::Cover | Aspect::Smoke => soil::cube(pen, c, 0.06, TURF, look),
                Aspect::Taper | Aspect::Char => wedge(pen, c, vec2(0.0, -1.0), 0.08, 0.0, look),
                Aspect::Wick | Aspect::Bowl => lamp(pen, c - vec2(0.02, 0.0), 0.055, look),
            }
            // Которая это тонкость, видно по числу зарубок.
            let place = |c: Craft| c.aspects().iter().position(|a| a == aspect);
            let nth = Craft::ALL.into_iter().find_map(place).unwrap_or(0);
            for n in 0..=nth {
                let x = -0.06 + 0.022 * n as f32;
                pen.limb(at + vec2(x, -0.03), at + vec2(x, 0.03), 0.010, brown);
            }
            let (c, red) = (at + vec2(right, 0.0), paint(0.72, 0.12, 0.10));
            pen.limb(c + vec2(-0.05, -0.05), c + vec2(0.05, 0.05), 0.026, red);
            pen.limb(c + vec2(-0.05, 0.05), c + vec2(0.05, -0.05), 0.026, red);
        }
        // Плод, земля — и росток.
        Note::Truth(Truth::Sprouts) => {
            fruit(pen, at + vec2(left, 0.0), 0.05, Kind { hue: Hue::Red, shape: Shape::Round }, look);
            soil::cube(pen, at, 0.055, TURF, look);
            shoot(pen, at + vec2(right, -0.07), 0.15, 0.0, look);
        }
        // Светлая земля с низким ростком и тёмная с высоким.
        Note::Truth(Truth::RichSoil) => {
            for (x, grade, height) in [(left, 0, 0.05), (right, 2, 0.13)] {
                shoot(pen, at + vec2(x, -0.005), height, 0.0, look);
                soil::cube(pen, at + vec2(x, -0.035), 0.055, Cube { grade, ..TURF }, look);
            }
        }
        // Светлая трескается, тёмная цела.
        Note::Truth(Truth::DenseClay) => {
            for (x, grade) in [(left - 0.03, 0), (0.04, 2)] {
                soil::cube(pen, at + vec2(x, 0.0), 0.05, Cube { grade, ..CLAY }, look);
            }
            shards(pen, at + vec2(left + 0.065, -0.01), 0.035, look);
            crock(pen, at + vec2(right, -0.06), 0.07, fired(2), look);
        }
        // Кирпич, огонь — и кирпич, раскалённый докрасна.
        Note::Truth(Truth::BrickHolds) => {
            let brick = Cube { matter: Matter::Brick, ..CLAY };
            soil::cube(pen, at + vec2(left, 0.0), 0.06, brick, look);
            blaze(pen, at, look);
            pen.dot(at + vec2(right, 0.0), 0.085, paint(0.98, 0.45, 0.10));
            soil::cube(pen, at + vec2(right, 0.0), 0.06, brick, look);
        }
        // Плод с каплей жира: в огне вспыхивает, под камнем даёт масло.
        Note::Truth(Truth::FatBurns | Truth::Press) => {
            let kind = Kind { hue: Hue::White, shape: Shape::Round };
            fruit(pen, at + vec2(left, 0.0), 0.055, kind, look);
            pen.dot(at + vec2(left + 0.075, -0.035), 0.020, look.paint(OIL));
            if matches!(note, Note::Truth(Truth::Press)) {
                stone(pen, at, 0.055, look);
                oil(pen, at + vec2(right, 0.0), 0.070, look);
            } else {
                blaze(pen, at + vec2(right, 0.0), look);
                blaze(pen, at + vec2(right - 0.07, 0.0), look);
            }
        }
        Note::Truth(Truth::Lamp) => {
            oil(pen, at + vec2(left, 0.0), 0.055, look);
            rope(pen, at + vec2(-0.03, 0.0), 0.045, look);
            lamp(pen, at + vec2(right - 0.03, -0.01), 0.060, look);
        }
        // Тень, огонь и то, что от неё остаётся.
        Note::Truth(Truth::LightMelts) => {
            let gloom = paint(0.14, 0.10, 0.22);
            let ghost = |c: Vec2, k: f32| {
                pen.oval(c + vec2(0.0, 0.015), vec2(0.045, 0.055) * k, gloom);
                for x in [-0.03, 0.0, 0.03] {
                    pen.limb(c + vec2(x, 0.0) * k, c + vec2(x * 1.4, -0.065) * k, 0.02 * k, gloom);
                }
            };
            ghost(at + vec2(left, 0.0), 1.0);
            for x in [-0.016, 0.016] {
                pen.dot(at + vec2(left + x, 0.025), 0.010, paint(0.95, 0.90, 1.0));
            }
            blaze(pen, at + vec2(0.04, 0.0), look);
            for (x, y, r) in [(-0.03, -0.04, 0.020), (0.01, 0.0, 0.015), (0.03, 0.05, 0.010), (-0.01, 0.07, 0.007)] {
                pen.dot(at + vec2(right + x, y), r, gloom);
            }
        }
        // Дуги шума и то, чем всё кончается: нет сна, постель в стороне, спят все.
        Note::Truth(rule @ (Truth::NoiseWakes | Truth::SleepApart | Truth::SleepTogether)) => {
            let sleeper = |c: Vec2| {
                pen.limb(c + vec2(-0.035, -0.02), c + vec2(0.055, -0.02), 0.030, brown);
                pen.dot(c + vec2(-0.06, 0.0), 0.024, brown);
            };
            let waves = |c: Vec2| {
                pen.dot(c, 0.016, brown);
                for r in [0.04, 0.07] {
                    let arc = [-0.9f32, -0.3, 0.3, 0.9].map(|a| c + Vec2::from_angle(a) * r);
                    for ends in arc.windows(2) {
                        pen.limb(ends[0], ends[1], 0.012, brown);
                    }
                }
            };
            let end = at + vec2(right, 0.0);
            if *rule == Truth::SleepTogether {
                for (x, y) in [(left, 0.035), (left + 0.02, -0.035), (0.03, 0.035), (0.05, -0.035), (right, 0.0)] {
                    sleeper(at + vec2(x, y));
                }
                return;
            }
            waves(at + vec2(left - 0.02, 0.0));
            if *rule == Truth::NoiseWakes {
                let red = paint(0.72, 0.12, 0.10);
                sleeper(end);
                pen.limb(end + vec2(-0.05, -0.06), end + vec2(0.05, 0.06), 0.022, red);
            } else {
                pen.limb(at + vec2(-0.02, 0.0), at + vec2(0.07, 0.0), 0.014, brown);
                sleeper(end + vec2(0.01, 0.0));
            }
        }
        Note::Truth(Truth::WetCracks | Truth::DryHardens) => {
            let wet = matches!(note, Note::Truth(Truth::WetCracks));
            let skin = raw_clay(if wet { 0.0 } else { 1.0 }, 1);
            crock(pen, at + vec2(left, -0.06), 0.07, skin, look);
            blaze(pen, at, look);
            let end = at + vec2(right, 0.0);
            if wet { shards(pen, end, 0.06, look) } else { crock(pen, end - vec2(0.0, 0.06), 0.07, fired(1), look) }
        }
        // Капля — и человек мёрзнет: снежинка.
        Note::Truth(Truth::WetChills) => {
            let c = at + vec2(left, 0.0);
            pen.dot(c - vec2(0.0, 0.02), 0.045, look.paint(crate::figure::DRIP));
            pen.shape(
                &[c + vec2(-0.04, 0.0), c + vec2(0.04, 0.0), c + vec2(0.0, 0.07)],
                look.paint(crate::figure::DRIP),
            );
            let e = at + vec2(right, 0.0);
            let frost = paint(0.80, 0.90, 0.98);
            for k in 0..3 {
                let d = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_3) * 0.06;
                pen.limb(e - d, e + d, 0.016, frost);
            }
        }
        // Кашляющий у огня — и снова здоровый.
        Note::Truth(Truth::ColdPasses) => {
            let face = paint(0.93, 0.76, 0.62);
            let c = at + vec2(left, 0.0);
            pen.dot(c, 0.05, face);
            pen.dot(c + vec2(0.03, -0.01), 0.016, paint(0.86, 0.28, 0.24));
            blaze(pen, at, look);
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.05, face);
            pen.limb(e + vec2(-0.02, -0.02), e + vec2(0.02, -0.02), 0.01, paint(0.25, 0.18, 0.15));
        }
        // Гнилой плод — и позеленевшее лицо.
        Note::Truth(Truth::RotGripes) => {
            aged(pen, at + vec2(left, 0.0), 0.055, PLUM, Age::of(State::Rotten), look);
            queasy(pen, at + vec2(right, 0.0), true, look);
        }
        // Лужа с ряской — и то же лицо.
        Note::Truth(Truth::StillGripes) => {
            let c = at + vec2(left, 0.0);
            pen.oval(c, vec2(0.075, 0.045), paint(0.33, 0.47, 0.38));
            for (x, y) in [(-0.03, 0.01), (0.02, -0.015), (0.035, 0.015)] {
                pen.dot(c + vec2(x, y), 0.012, paint(0.55, 0.72, 0.30));
            }
            queasy(pen, at + vec2(right, 0.0), true, look);
        }
        // Туесок у огня — и лицо здоровое.
        Note::Truth(Truth::BoiledSafe) => {
            pail(pen, at + vec2(left, 0.0), 0.06, look);
            blaze(pen, at, look);
            queasy(pen, at + vec2(right, 0.0), false, look);
        }
        // Рана в грязи — и та же рука горит.
        Note::Truth(Truth::DirtFesters) => {
            sore_arm(pen, at + vec2(left, 0.0), true, false, look);
            sore_arm(pen, at + vec2(right, 0.0), false, true, look);
        }
        // Вода — и чистая рана.
        Note::Truth(Truth::WashHeals) => {
            pail(pen, at + vec2(left, 0.0), 0.06, look);
            sore_arm(pen, at + vec2(right, 0.0), false, false, look);
        }
        // Поникшее лицо с закрытыми глазами — и порез.
        Note::Truth(Truth::TiredCuts) => {
            let (c, ink) = (at + vec2(left, 0.0), paint(0.25, 0.18, 0.15));
            pen.dot(c, 0.05, paint(0.93, 0.76, 0.62));
            for x in [-0.02, 0.018] {
                pen.limb(c + vec2(x - 0.010, 0.008), c + vec2(x + 0.010, 0.008), 0.008, ink);
            }
            pen.limb(c + vec2(-0.014, -0.022), c + vec2(0.014, -0.022), 0.008, ink);
            sore_arm(pen, at + vec2(right, 0.0), false, false, look);
        }
        // Больной, а рядом тот, кто протянул кружку, — и больному лучше.
        Note::Truth(Truth::CareHeals) => {
            queasy(pen, at + vec2(left + 0.005, 0.0), true, look);
            pail(pen, at + vec2(left + 0.062, -0.035), 0.026, look);
            queasy(pen, at + vec2(left + 0.118, 0.0), false, look);
            queasy(pen, at + vec2(right, 0.0), false, look);
        }
        // Свежий пучок, огонь — и сухой.
        Note::Truth(Truth::HerbsKeep) => {
            herb(pen, at + vec2(left, -0.06), 0.13, Herb::Round, 0.0, look);
            blaze(pen, at, look);
            sheaf(pen, at + vec2(right, 0.07), 0.13, Herb::Round, 1.0, look);
        }
        // Ком глины и капли холода на нём, а рядом яма с плодом.
        Note::Truth(Truth::ClayCool) => {
            soil::cube(pen, at + vec2(left, 0.0), 0.06, CLAY, look);
            for x in [-0.03, 0.03] {
                pen.dot(at + vec2(left + x, 0.075), 0.014, look.paint(crate::figure::DRIP));
            }
            pen.oval(at + vec2(right, -0.01), vec2(0.09, 0.05), paint(0.16, 0.10, 0.07));
            fruit(pen, at + vec2(right, 0.0), 0.035, PLUM, look);
        }
        // Миска с мухами — и накрытый горшок.
        Note::Truth(Truth::LidKeeps) => {
            bowl(pen, at + vec2(left, -0.01), 0.075, PLUM, look);
            flies(pen, at + vec2(left, 0.06), look);
            crock(pen, at + vec2(right, -0.07), 0.065, fired(1), look);
            lid(pen, at + vec2(right, 0.018), 0.06, false, look);
        }
        // Плод с мухами, дым — и плод без мух.
        Note::Truth(Truth::SmokeKeeps) => {
            fruit(pen, at + vec2(left, -0.02), 0.05, PLUM, look);
            flies(pen, at + vec2(left, 0.05), look);
            for (k, y) in [-0.05, 0.0, 0.055].into_iter().enumerate() {
                pen.dot(at + vec2(0.015 * (k as f32 - 1.0), y), 0.026 + 0.008 * k as f32, paint(0.62, 0.60, 0.58));
            }
            fruit(pen, at + vec2(right, -0.02), 0.05, PLUM, look);
        }
        // Лужица металла — и подвеска из неё.
        Note::Truth(Truth::Casts) => {
            puddle(pen, at + vec2(left, 0.0), 0.075, ANY, look);
            pendant(pen, at + vec2(right, 0.085), 0.065, ANY, look);
        }
        // Бубенец и расходящийся звон.
        Note::Truth(Truth::Rings) => {
            bell(pen, at + vec2(left, 0.08), 0.065, ANY, 0.0, look);
            for (x, h) in [(-0.02, 0.03), (0.03, 0.05), (0.08, 0.07)] {
                pen.limb(at + vec2(x, -h), at + vec2(x + 0.012, h), 0.012, brown);
            }
        }
        // Бубенец — и глаза в темноте.
        Note::Truth(Truth::BellGuards) => {
            bell(pen, at + vec2(left, 0.08), 0.065, ANY, 0.35, look);
            pen.dot(at + vec2(right, 0.0), 0.085, paint(0.08, 0.06, 0.12));
            for x in [-0.03, 0.03] {
                pen.dot(at + vec2(right + x, 0.012), 0.014, paint(0.95, 0.90, 0.70));
            }
        }
        // Плод с колючими завитками — и крест.
        Note::Truth(Truth::NoseWarns) => {
            fruit(pen, at + vec2(left, -0.03), 0.05, PLUM, look);
            for x in [-0.035, 0.0, 0.035] {
                let c = at + vec2(left + x, 0.055);
                pen.limb(c + vec2(-0.010, -0.022), c + vec2(0.010, 0.0), 0.009, paint(0.44, 0.56, 0.10));
                pen.limb(c + vec2(0.010, 0.0), c + vec2(-0.010, 0.022), 0.009, paint(0.44, 0.56, 0.10));
            }
            let (c, red) = (at + vec2(right, 0.0), paint(0.72, 0.12, 0.10));
            pen.limb(c + vec2(-0.05, -0.05), c + vec2(0.05, 0.05), 0.026, red);
            pen.limb(c + vec2(-0.05, 0.05), c + vec2(0.05, -0.05), 0.026, red);
        }
        // Плод с мягкими клубами запаха — и довольное лицо.
        Note::Truth(Truth::NoseInvites) => {
            fruit(pen, at + vec2(left, -0.03), 0.05, PLUM, look);
            for (x, y) in [(-0.03, 0.045), (0.0, 0.065), (0.03, 0.045)] {
                pen.dot(at + vec2(left + x, y), 0.014, paint(0.95, 0.62, 0.66));
            }
            queasy(pen, at + vec2(right, 0.0), false, look);
        }
        // Плод в воде — и надкушенный: стал по зубам.
        Note::Truth(Truth::Softens) => {
            crock_of_water(pen, at + vec2(left, -0.02), 0.0, look);
            aged(pen, at + vec2(left - 0.012, 0.044), 0.026, PLUM, Age::default(), look);
            let c = at + vec2(right, 0.0);
            aged(pen, c, 0.060, PLUM, Age::soaking(0.5), look);
            for (x, y) in [(0.052, 0.040), (0.062, 0.008), (0.045, -0.022)] {
                pen.dot(c + vec2(x, y), 0.022, paint(0.88, 0.80, 0.64));
            }
        }
        // Плод в воде, вода мутная — и довольное лицо.
        Note::Truth(Truth::Leaches) => {
            crock_of_water(pen, at + vec2(left, -0.02), 1.0, look);
            aged(pen, at + vec2(left - 0.012, 0.044), 0.026, PLUM, Age::default(), look);
            queasy(pen, at + vec2(right, 0.0), false, look);
        }
        // Трава в воде — и верёвка.
        Note::Truth(Truth::SuppleFiber) => {
            crock_of_water(pen, at + vec2(left, -0.02), 0.6, look);
            tuft(&small(pen, at + vec2(left, 0.055), 0.10), Item::Fiber, 0.6, look);
            rope(pen, at + vec2(right, 0.0), 0.065, look);
        }
        // Кора в воде — и короб.
        Note::Truth(Truth::SuppleBark) => {
            crock_of_water(pen, at + vec2(left, -0.02), 0.6, look);
            let ends = (at + vec2(left - 0.04, 0.03), at + vec2(left + 0.04, 0.09));
            timber(pen, ends, 0.07, Cut::Bark, Color::new(0.42, 0.30, 0.20, 1.0), look);
            basket(pen, at + vec2(right, 0.0), 0.065, None, look);
        }
        // Вещь под бугорком — и что от неё осталось.
        Note::Truth(Truth::EarthEats) => {
            buried(pen, at + vec2(left, 0.0), look);
            tuft(&small(pen, at + vec2(left, -0.045), 0.10), Item::Pelt, 0.5, look);
            for (x, y) in [(-0.05, -0.02), (-0.01, 0.015), (0.03, -0.03), (0.055, 0.01), (0.01, -0.05)] {
                pen.dot(at + vec2(right + x, y), 0.013, look.paint(Color::new(0.30, 0.25, 0.32, 1.0)));
            }
        }
        Note::Truth(Truth::EarthSpares) => {
            buried(pen, at + vec2(left, 0.0), look);
            soil::cube(pen, at + vec2(left, -0.05), 0.030, CLAY, look);
            soil::cube(pen, at + vec2(right, 0.0), 0.06, CLAY, look);
        }
        // Полено под бугорком — и гнилушка.
        Note::Truth(Truth::EarthGlows) => {
            buried(pen, at + vec2(left, 0.0), look);
            let ends = (at + vec2(left - 0.045, -0.055), at + vec2(left + 0.045, -0.035));
            timber(pen, ends, 0.022, Cut::Billet, Color::new(0.42, 0.30, 0.20, 1.0), look);
            foxfire(pen, at + vec2(right, 0.0), 0.06, 1.0, look);
        }
        Note::Truth(Truth::BarkLasts) => {
            buried(pen, at + vec2(left, 0.0), look);
            let bark = Color::new(0.42, 0.30, 0.20, 1.0);
            let sheet = |x: f32, y: f32, half: f32| (at + vec2(x - half, y - 0.01), at + vec2(x + half, y + 0.01));
            timber(pen, sheet(left, -0.045, 0.045), 0.035, Cut::Bark, bark, look);
            timber(pen, sheet(right, 0.0, 0.07), 0.07, Cut::Bark, bark, look);
        }
        Note::Truth(Truth::EarthKeeps) => {
            buried(pen, at + vec2(left, 0.0), look);
            fruit(pen, at + vec2(left, -0.05), 0.032, PLUM, look);
            fruit(pen, at + vec2(right, 0.0), 0.055, PLUM, look);
        }
        // Цветная ладонь — и горшок с её следом.
        Note::Truth(Truth::Marks) => {
            let palm = at + vec2(left, -0.015);
            for x in [-0.030, -0.010, 0.010, 0.030] {
                pen.limb(palm + vec2(x, 0.02), palm + vec2(1.3 * x, 0.075), 0.016, look.paint(hue(PLUM.hue)));
            }
            pen.dot(palm, 0.036, look.paint(hue(PLUM.hue)));
            crock(pen, at + vec2(right, -0.075), 0.085, fired(1), look);
            for x in [-0.024, -0.008, 0.008, 0.024] {
                pen.limb(
                    at + vec2(right + x, -0.03),
                    at + vec2(right + 1.3 * x, 0.002),
                    0.012,
                    look.paint(hue(PLUM.hue)),
                );
            }
        }
        // Знак, капля масла — и вода, что стекает мимо.
        Note::Truth(Truth::OilBinds) => {
            let red = look.paint(hue(PLUM.hue));
            stamp(pen, at + vec2(left - 0.02, 0.0), 0.045, Mark::Ring, red);
            pen.dot(at + vec2(left + 0.062, -0.01), 0.024, look.paint(OIL));
            stamp(pen, at + vec2(right, -0.015), 0.045, Mark::Ring, red);
            for (x, y) in [(-0.070, 0.045), (0.0, 0.070), (0.070, 0.045), (0.080, -0.030)] {
                pen.dot(at + vec2(right + x, y), 0.013, look.paint(crate::figure::DRIP));
            }
        }
        // Что растёрли — и ладонь в этом цвете.
        Note::Truth(Truth::Rubs(rub)) => {
            let c = at + vec2(left, 0.0);
            let stain = match rub {
                Rub::Fruit => {
                    fruit(pen, c, 0.05, PLUM, look);
                    look.paint(hue(PLUM.hue))
                }
                Rub::Herb => {
                    herb(pen, c - vec2(0.0, 0.06), 0.13, Herb::Round, 0.0, look);
                    paint(0.30, 0.56, 0.20)
                }
                Rub::Char => {
                    char_lumps(pen, c, 0.04, 3, look);
                    paint(0.13, 0.12, 0.14)
                }
            };
            let palm = at + vec2(right, -0.015);
            for x in [-0.030, -0.010, 0.010, 0.030] {
                pen.limb(palm + vec2(x, 0.02), palm + vec2(1.3 * x, 0.075), 0.016, stain);
            }
            pen.limb(palm + vec2(0.03, -0.01), palm + vec2(0.065, 0.02), 0.016, stain);
            pen.dot(palm, 0.040, paint(0.93, 0.76, 0.62));
            pen.dot(palm, 0.024, stain);
        }
        // Кусок коры с зарубками — и голова, что их помнит.
        Note::Truth(Truth::Writing) => {
            let c = at + vec2(left, 0.0);
            pen.limb(c + vec2(0.0, -0.06), c + vec2(0.0, 0.06), 0.05, paint(0.50, 0.36, 0.24));
            for y in [-0.035, 0.0, 0.035] {
                pen.limb(c + vec2(-0.025, y), c + vec2(0.025, y + 0.01), 0.008, paint(0.20, 0.14, 0.10));
            }
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.05, paint(0.93, 0.76, 0.62));
            pen.dot(e + vec2(0.0, -0.07), 0.015, paint(1.0, 0.85, 0.40));
        }
        // Дерево с одной-единственной тенью, а в тени — глаза.
        Note::Truth(Truth::Lurker) => {
            let c = at + vec2(left, 0.0);
            pen.oval(c + vec2(0.06, 0.05), vec2(0.07, 0.022), paint(0.10, 0.08, 0.14));
            pen.limb(c + vec2(0.0, 0.05), c + vec2(0.0, -0.01), 0.018, paint(0.45, 0.30, 0.18));
            pen.dot(c + vec2(0.0, -0.04), 0.045, paint(0.25, 0.45, 0.25));
            for x in [0.05, 0.08] {
                pen.dot(c + vec2(x, 0.05), 0.008, paint(0.95, 0.85, 0.40));
            }
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.05, paint(0.93, 0.76, 0.62));
            pen.dot(e + vec2(0.0, -0.07), 0.015, paint(1.0, 0.85, 0.40));
        }
        // Костёр, а от него — следы в темноту, где светятся глаза.
        Note::Truth(Truth::Lures) => {
            let c = at + vec2(left, 0.0);
            pen.dot(c, 0.045, paint(1.0, 0.50, 0.14));
            pen.dot(c + vec2(0.0, 0.012), 0.024, paint(1.0, 0.88, 0.45));
            for k in 0..3 {
                let x = left + 0.07 + 0.045 * k as f32;
                pen.dot(at + vec2(x, if k % 2 == 0 { 0.02 } else { -0.01 }), 0.011, paint(0.80, 0.70, 0.50));
            }
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.06, paint(0.10, 0.08, 0.14));
            for x in [-0.02, 0.02] {
                pen.dot(e + vec2(x, 0.01), 0.009, paint(0.95, 0.85, 0.40));
            }
        }
        // Одна тень — и за ней ещё две.
        Note::Truth(Truth::Pack) => {
            for (c, r) in
                [(vec2(left, 0.0), 0.05), (vec2(right - 0.055, 0.02), 0.04), (vec2(right + 0.022, -0.02), 0.04)]
            {
                pen.dot(at + c, r, paint(0.10, 0.08, 0.14));
                for x in [-0.015, 0.015] {
                    pen.dot(at + c + vec2(x, 0.0), 0.008, paint(0.95, 0.85, 0.40));
                }
            }
        }
        // Две колеи, а в конце — глаза в темноте.
        Note::Truth(Truth::Dragged) => {
            for y in [-0.022, 0.022] {
                pen.limb(at + vec2(left - 0.03, y), at + vec2(left + 0.09, y), 0.014, paint(0.30, 0.20, 0.13));
            }
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.06, paint(0.10, 0.08, 0.14));
            for x in [-0.02, 0.02] {
                pen.dot(e + vec2(x, 0.01), 0.009, paint(0.95, 0.85, 0.40));
            }
        }
        // Зверёк — и глаза в темноте.
        Note::Truth(Truth::BeastSenses) => {
            crate::beast::badge(pen, at + vec2(left, 0.0), look);
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.06, paint(0.10, 0.08, 0.14));
            for x in [-0.02, 0.02] {
                pen.dot(e + vec2(x, 0.01), 0.009, paint(0.95, 0.85, 0.40));
            }
        }
        // Зверёк — и плод под землёй.
        Note::Truth(Truth::BeastHoards) => {
            crate::beast::badge(pen, at + vec2(left, 0.0), look);
            buried(pen, at + vec2(right, 0.0), look);
            fruit(pen, at + vec2(right, -0.05), 0.032, PLUM, look);
        }
        // Плод достаётся зверьку — и человеку, а человеку он иногда не впрок.
        Note::Truth(t @ (Truth::BeastTastes | Truth::BeastOwnGut)) => {
            crate::beast::badge(pen, at + vec2(left, 0.0), look);
            fruit(pen, at + vec2(0.01, 0.0), 0.034, PLUM, look);
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.05, paint(0.93, 0.76, 0.62));
            if *t == Truth::BeastOwnGut {
                struck(pen, e, look);
            }
        }
        // Горка плодов — и зверёк с одним из них.
        Note::Truth(Truth::BeastSteals) => {
            for (x, y) in [(-0.035, -0.025), (0.035, -0.025), (0.0, 0.03)] {
                fruit(pen, at + vec2(left + x, y), 0.034, PLUM, look);
            }
            crate::beast::badge(pen, at + vec2(right, 0.0), look);
            fruit(pen, at + vec2(right, -0.05), 0.026, PLUM, look);
        }
        // Рыло со вздыбленной щетиной — и сбитый с ног человек.
        Note::Truth(Truth::RooterBristles) => {
            crate::rooter::badge(pen, at + vec2(left, 0.0), true, look);
            let skin = paint(0.93, 0.76, 0.62);
            pen.limb(at + vec2(right - 0.05, -0.04), at + vec2(right + 0.03, -0.04), 0.040, paint(0.55, 0.40, 0.30));
            pen.dot(at + vec2(right + 0.07, -0.035), 0.030, skin);
        }
        // Гнилой плод — и рыло.
        Note::Truth(Truth::RooterRot) => {
            for (x, y) in [(-0.035, -0.025), (0.035, -0.025), (0.0, 0.03)] {
                pen.dot(at + vec2(left + x, y), 0.034, paint(0.36, 0.26, 0.18));
                pen.dot(at + vec2(left + x + 0.008, y + 0.010), 0.014, paint(0.80, 0.86, 0.78));
            }
            crate::rooter::badge(pen, at + vec2(right, 0.0), false, look);
        }
        // Огонь — и перечёркнутое рыло.
        Note::Truth(Truth::RooterFire) => {
            let c = at + vec2(left, 0.0);
            pen.dot(c, 0.045, paint(1.0, 0.50, 0.14));
            pen.dot(c + vec2(0.0, 0.012), 0.024, paint(1.0, 0.88, 0.45));
            crate::rooter::badge(pen, at + vec2(right, 0.0), false, look);
            struck(pen, at + vec2(right, 0.0), look);
        }
        // Дуги звука — и перечёркнутое рыло.
        Note::Truth(Truth::RooterDin) => {
            pen.dot(at + vec2(left - 0.04, 0.0), 0.022, paint(0.85, 0.68, 0.30));
            for r in [0.045, 0.080] {
                let arc = |k: i32| at + vec2(left - 0.04, 0.0) + r * Vec2::from_angle(0.3 * k as f32);
                (-3..3).for_each(|k| pen.limb(arc(k), arc(k + 1), 0.012, paint(0.85, 0.68, 0.30)));
            }
            crate::rooter::badge(pen, at + vec2(right, 0.0), false, look);
            struck(pen, at + vec2(right, 0.0), look);
        }
        // Рыло — и плод под землёй.
        Note::Truth(Truth::RooterFinds) => {
            crate::rooter::badge(pen, at + vec2(left, 0.0), false, look);
            buried(pen, at + vec2(right, 0.0), look);
            fruit(pen, at + vec2(right, -0.05), 0.032, PLUM, look);
        }
        // Плешивое рыло — и рука с кольцом.
        Note::Truth(Truth::BaldItches) => {
            crate::rooter::badge(pen, at + vec2(left, 0.0), false, look);
            bare_spot(pen, at + vec2(left + 0.035, 0.040), look);
            let hand = at + vec2(right, -0.01);
            let skin = paint(0.93, 0.76, 0.62);
            pen.limb(hand + vec2(0.0, -0.06), hand, 0.040, skin);
            pen.dot(hand + vec2(0.0, 0.015), 0.046, skin);
            pen.dot(hand + vec2(0.0, 0.015), 0.030, paint(0.84, 0.16, 0.16));
            pen.dot(hand + vec2(0.0, 0.015), 0.016, skin);
        }
        // Гнилой плод — и плешивое рыло.
        Note::Truth(Truth::RotBalds) => {
            for (x, y) in [(-0.035, -0.025), (0.035, -0.025), (0.0, 0.03)] {
                pen.dot(at + vec2(left + x, y), 0.034, paint(0.36, 0.26, 0.18));
                pen.dot(at + vec2(left + x + 0.008, y + 0.010), 0.014, paint(0.80, 0.86, 0.78));
            }
            crate::rooter::badge(pen, at + vec2(right, 0.0), false, look);
            bare_spot(pen, at + vec2(right + 0.035, 0.040), look);
        }
        // Борозды — и густая трава.
        Note::Truth(Truth::LooseGrows) => {
            for y in [-0.04, 0.0, 0.04] {
                pen.limb(at + vec2(left - 0.06, y), at + vec2(left + 0.06, y), 0.020, paint(0.30, 0.20, 0.13));
            }
            for x in [-0.05, -0.025, 0.0, 0.025, 0.05] {
                let root = at + vec2(right + x, -0.05);
                pen.limb(root, root + vec2(0.4 * x, 0.11), 0.016, paint(0.36, 0.62, 0.24));
            }
        }
        // Росток за плетнём.
        Note::Truth(Truth::Wattle) => {
            let green = paint(0.36, 0.62, 0.24);
            let c = at + vec2(left, 0.0);
            pen.limb(c + vec2(0.0, -0.05), c + vec2(0.0, 0.05), 0.016, green);
            pen.oval(c + vec2(0.025, 0.05), vec2(0.030, 0.014), green);
            for y in [-0.045, -0.015] {
                pen.limb(c + vec2(-0.07, y), c + vec2(0.07, y), 0.014, paint(0.60, 0.60, 0.30));
            }
            for x in [-0.06, 0.06] {
                pen.limb(c + vec2(x, -0.065), c + vec2(x, 0.015), 0.018, paint(0.66, 0.68, 0.34));
            }
            crate::rooter::badge(pen, at + vec2(right, 0.0), false, look);
            struck(pen, at + vec2(right, 0.0), look);
        }
        // Лампа, а над ней — глаза тени.
        Note::Truth(Truth::LampFrail) => {
            lamp(pen, at + vec2(left - 0.02, -0.03), 0.05, look);
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.06, paint(0.10, 0.08, 0.14));
            for x in [-0.02, 0.02] {
                pen.dot(e + vec2(x, 0.01), 0.009, paint(0.95, 0.85, 0.40));
            }
        }
        // Лампа и длинная дорога.
        Note::Truth(Truth::LampLasts) => {
            lamp(pen, at + vec2(left - 0.02, -0.03), 0.05, look);
            for k in 0..4 {
                pen.dot(
                    at + vec2(right - 0.06 + 0.04 * k as f32, -0.04 + 0.025 * k as f32),
                    0.012,
                    paint(0.80, 0.70, 0.50),
                );
            }
        }
        // Охапка дров с огоньком — и второй костёр под деревом.
        Note::Truth(Truth::Camp) => {
            let c = at + vec2(left, 0.0);
            for k in [-1.0, 0.0, 1.0] {
                pen.limb(c + vec2(-0.06, 0.03 * k), c + vec2(0.05, 0.03 * k), 0.022, paint(0.42, 0.28, 0.17));
            }
            pen.dot(c + vec2(0.07, -0.05), 0.022, paint(1.0, 0.62, 0.20));
            let c = at + vec2(right, 0.0);
            pen.limb(c + vec2(0.05, 0.05), c + vec2(0.05, -0.02), 0.018, paint(0.35, 0.26, 0.20));
            pen.dot(c + vec2(0.05, -0.05), 0.045, paint(0.24, 0.42, 0.26));
            pen.dot(c + vec2(-0.04, 0.02), 0.032, paint(1.0, 0.50, 0.14));
            pen.dot(c + vec2(-0.04, 0.03), 0.017, paint(1.0, 0.88, 0.45));
        }
        // Бревно со светящимся пятном — и две пустые ладони.
        Note::Truth(Truth::Foxfire) => {
            let c = at + vec2(left, 0.0);
            pen.limb(c - vec2(0.07, 0.0), c + vec2(0.07, 0.0), 0.05, paint(0.35, 0.26, 0.20));
            pen.dot(c + vec2(0.02, 0.0), 0.03, look.paint(COLD));
            for x in [-0.03, 0.04] {
                pen.dot(at + vec2(right + x, 0.0), 0.028, paint(0.93, 0.76, 0.62));
            }
        }
        // Тень с глазами, а в ней гаснет человечек.
        Note::Truth(Truth::TakenFeeds) => {
            let c = at + vec2(left, 0.0);
            pen.dot(c, 0.065, paint(0.10, 0.08, 0.14));
            pen.limb(c + vec2(-0.02, 0.04), c + vec2(-0.02, 0.0), 0.014, paint(0.35, 0.30, 0.32));
            pen.dot(c + vec2(-0.02, -0.015), 0.014, paint(0.45, 0.38, 0.36));
            for x in [0.015, 0.04] {
                pen.dot(c + vec2(x, -0.03), 0.008, paint(0.95, 0.85, 0.40));
            }
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.05, paint(0.93, 0.76, 0.62));
            pen.dot(e + vec2(0.0, -0.07), 0.015, paint(1.0, 0.85, 0.40));
        }
        // Брошенная грядка гаснет, а рядом — тень, крупная и с глазами.
        Note::Truth(Truth::DarkFeeds) => {
            let c = at + vec2(left, 0.0);
            pen.oval(c + vec2(-0.04, 0.04), vec2(0.035, 0.015), paint(0.30, 0.24, 0.16));
            pen.limb(c + vec2(-0.05, 0.03), c + vec2(-0.05, 0.01), 0.008, paint(0.30, 0.36, 0.24));
            pen.dot(c + vec2(0.035, -0.01), 0.06, paint(0.10, 0.08, 0.14));
            for x in [0.015, 0.055] {
                pen.dot(c + vec2(x, -0.025), 0.009, paint(0.95, 0.85, 0.40));
            }
            let e = at + vec2(right, 0.0);
            pen.dot(e, 0.05, paint(0.93, 0.76, 0.62));
            pen.dot(e + vec2(0.0, -0.07), 0.015, paint(1.0, 0.85, 0.40));
        }
        // Лапти над водой — и сухие лапти.
        Note::Truth(Truth::Barefoot) => {
            let boot = paint(0.62, 0.48, 0.30);
            let pair = |c: Vec2| {
                for x in [-0.025, 0.025] {
                    pen.limb(c + vec2(x, 0.03), c + vec2(x, -0.03), 0.022, boot);
                }
            };
            let c = at + vec2(left, 0.02);
            pair(c + vec2(0.0, 0.03));
            pen.limb(c + vec2(-0.07, -0.05), c + vec2(0.07, -0.05), 0.014, look.paint(crate::figure::DRIP));
            pair(at + vec2(right, 0.0));
        }
        // Плод, огонь — и сморщенный плод.
        Note::Truth(Truth::Dries | Truth::Burns(Fuel::Fruit)) => {
            fruit(pen, at + vec2(left, 0.0), 0.055, PLUM, look);
            blaze(pen, at, look);
            aged(pen, at + vec2(right, 0.0), 0.06, PLUM, Age::of(State::Dried), look);
        }
        // Глухой и звонкие по кругу.
        Note::Truth(Truth::Beat) => {
            let ink = look.paint(Color::new(0.20, 0.12, 0.08, 1.0));
            for k in 0..4 {
                let x = left + (right - left) * k as f32 / 3.0;
                let (y, r) = if k % 2 == 0 { (-0.03, 0.042) } else { (0.03, 0.024) };
                pen.dot(at + vec2(x, y), r, ink);
            }
        }
        Note::Truth(Truth::Drum) => {
            crock(pen, at + vec2(left - 0.02, -0.06), 0.065, fired(1), look);
            pen.oval(at + vec2(-0.04, 0.0), vec2(0.055, 0.035), look.paint(Color::new(0.34, 0.29, 0.46, 1.0)));
            rope(pen, at + vec2(0.06, 0.0), 0.035, look);
            drum(pen, at + vec2(right, -0.06), 0.07, (0.0, 1, false), look);
        }
        Note::Truth(Truth::Foams) => {
            bowl(pen, at + vec2(left, 0.01), 0.075, PLUM, look);
            cup(pen, at + vec2(right, 0.0), 0.065, PLUM, look);
        }
        Note::Truth(Truth::Brew) => {
            fruit(pen, at + vec2(left, 0.0), 0.055, PLUM, look);
            blaze(pen, at, look);
            cup(pen, at + vec2(right, 0.0), 0.065, PLUM, look);
        }
        Note::Truth(Truth::Rots) => {
            fruit(pen, at + vec2(left, 0.0), 0.055, PLUM, look);
            aged(pen, at + vec2(right, 0.0), 0.06, PLUM, Age::of(State::Rotten), look);
        }
        Note::Truth(Truth::Compost) => {
            aged(pen, at + vec2(left, 0.0), 0.055, PLUM, Age::of(State::Rotten), look);
            soil::cube(pen, at + vec2(right, 0.0), 0.06, Cube { matter: Matter::Turf, grade: 2 }, look);
        }
        Note::Truth(Truth::Burns(fuel)) => {
            match fuel {
                Fuel::Rot => aged(pen, at + vec2(left, 0.0), 0.055, PLUM, Age::of(State::Rotten), look),
                Fuel::Dried => aged(pen, at + vec2(left, 0.0), 0.055, PLUM, Age::of(State::Dried), look),
                Fuel::Stew => bowl(pen, at + vec2(left, 0.01), 0.075, PLUM, look),
                Fuel::Oil => oil(pen, at + vec2(left, -0.04), 0.07, look),
                Fuel::Char => char_lumps(pen, at + vec2(left, -0.03), 0.035, 3, look),
                Fuel::Brick => {
                    soil::cube(pen, at + vec2(left, 0.0), 0.06, Cube { matter: Matter::Brick, ..CLAY }, look)
                }
                _ => {}
            }
            if *fuel == Fuel::Clay {
                // Ком, огонь — и кирпич.
                soil::cube(pen, at + vec2(left, 0.0), 0.06, CLAY, look);
                blaze(pen, at, look);
                let brick = Cube { matter: Matter::Brick, ..CLAY };
                return soil::cube(pen, at + vec2(right, 0.0), 0.06, brick, look);
            }
            if *fuel == Fuel::Wood {
                piece(left, Cut::Stick);
            }
            blaze(pen, at + vec2(right, 0.0), look);
        }
        Note::Truth(Truth::FireParts) => blaze(pen, at + vec2(left, 0.0), look),
        // Чёрный круг, а рядом человек, от которого остался один контур.
        Note::Truth(Truth::DarkTakes | Truth::Vanishing) => {
            pen.dot(at + vec2(left, 0.0), 0.075, paint(0.04, 0.04, 0.07));
            let ghost = |a: Vec2, b: Vec2| pen.limb(at + a, at + b, 0.016, brown.with_alpha(0.75));
            pen.dot(at + vec2(right, 0.05), 0.028, brown.with_alpha(0.75));
            ghost(vec2(right, 0.02), vec2(right, -0.03));
            ghost(vec2(right, -0.03), vec2(right - 0.035, -0.08));
            ghost(vec2(right, -0.03), vec2(right + 0.035, -0.08));
        }
    }
}

/// Плод вообще, когда речь не о каком-то одном.
const PLUM: Kind = Kind { hue: Hue::Red, shape: Shape::Round };

/// Один знак узора. `r` — его половина.
fn stamp(pen: &Pen, at: Vec2, r: f32, mark: Mark, c: Color) {
    let line = |a: (f32, f32), b: (f32, f32)| pen.limb(at + vec2(a.0, a.1) * r, at + vec2(b.0, b.1) * r, 0.40 * r, c);
    let path = |points: &[(f32, f32)]| points.windows(2).for_each(|p| line(p[0], p[1]));
    match mark {
        Mark::Notches => [-0.7, 0.0, 0.7].iter().for_each(|&x| line((x - 0.1, -0.8), (x + 0.1, 0.8))),
        Mark::Ring => {
            let at = |k: usize| std::f32::consts::TAU * k as f32 / 8.0;
            (0..8).for_each(|k| {
                line((0.8 * at(k).cos(), 0.8 * at(k).sin()), (0.8 * at(k + 1).cos(), 0.8 * at(k + 1).sin()))
            });
        }
        Mark::Wave => path(&[(-1.0, -0.2), (-0.7, 0.4), (-0.3, 0.4), (0.3, -0.4), (0.7, -0.4), (1.0, 0.2)]),
        Mark::Cross => {
            line((-0.7, -0.7), (0.7, 0.7));
            line((-0.7, 0.7), (0.7, -0.7));
        }
        Mark::Dots => {
            [(-0.6, -0.5), (0.6, -0.5), (0.0, 0.6)].iter().for_each(|&p| pen.dot(at + Vec2::from(p) * r, 0.34 * r, c))
        }
        Mark::Arch => path(&[(-0.8, -0.7), (-0.7, 0.2), (0.0, 0.7), (0.7, 0.2), (0.8, -0.7)]),
        Mark::Zigzag => path(&[(-1.0, -0.6), (-0.5, 0.6), (0.0, -0.6), (0.5, 0.6), (1.0, -0.6)]),
        Mark::Twig => {
            line((0.0, -0.9), (0.0, 0.9));
            for y in [-0.3, 0.3] {
                line((0.0, y), (-0.6, y + 0.5));
                line((0.0, y), (0.6, y + 0.5));
            }
        }
        Mark::Star => {
            line((0.0, -0.9), (0.0, 0.9));
            line((-0.8, -0.45), (0.8, 0.45));
            line((-0.8, 0.45), (0.8, -0.45));
        }
    }
}

/// Чтобы краска не терялась на вещи того же цвета, кладут её гуще: темнее.
fn legible(c: Color, ground: Color) -> Color {
    let gap = (c.r - ground.r).abs() + (c.g - ground.g).abs() + (c.b - ground.b).abs();
    if gap < 0.38 { darker(c, 0.42) } else { c }
}

/// Узор в ряд: `step` между знаками, `r` — размер знака. Выцветая, краска бледнеет, а отпечаток — просто след пальцев.
pub fn pattern(pen: &Pen, at: Vec2, (step, r): (f32, f32), paint: &Paint, ground: Color, look: Look) {
    // Чуть прозрачное не обводят тушью: краска лежит на вещи, а не поверх неё.
    let c = legible(look.paint(crate::figure::pigment(paint.stain)), ground).with_alpha(0.35 + 0.60 * paint.strength());
    let Some(motif) = paint.motif else {
        for k in 0..4 {
            let x = (k as f32 - 1.5) * 0.62 * r;
            let top = if k == 0 || k == 3 { 0.7 } else { 1.0 };
            pen.limb(at + vec2(x, -0.5 * r), at + vec2(1.25 * x, top * r), 0.42 * r, c);
        }
        return;
    };
    for (k, (m, _)) in motif.0.into_iter().enumerate() {
        // Узор читается слева направо, куда бы человек ни повернулся.
        stamp(pen, at + vec2((k as f32 - 1.0) * step * pen.flip, 0.0), r, m, c);
    }
    if paint.greasy {
        // Жирная краска блестит.
        for k in [-1.0, 0.0, 1.0] {
            let shine = at + vec2(k * step - 0.35 * r, 0.50 * r);
            pen.dot(shine, 0.16 * r, look.paint(WHITE).with_alpha(0.75));
        }
    }
}

/// Один знак на лице: свой, если он есть в узоре, а отпечаток остаётся отпечатком.
pub fn token(pen: &Pen, at: Vec2, r: f32, paint: &Paint, id: u32, skin: Color, look: Look) {
    let Some(motif) = paint.motif else { return pattern(pen, at, (0.0, r), paint, skin, look) };
    let own = motif.0.iter().find(|m| m.1 == id).unwrap_or(&motif.0[0]).0;
    let c = legible(look.paint(crate::figure::pigment(paint.stain)), skin);
    stamp(pen, at, r, own, c.with_alpha(0.35 + 0.60 * paint.strength()));
}

/// Роспись по боку горшка величиной `r`.
pub fn pot_paint(pen: &Pen, at: Vec2, r: f32, paint: Option<Paint>, look: Look) {
    if let Some(p) = paint {
        pattern(pen, at + vec2(0.0, 0.58) * r, (0.52 * r, 0.20 * r), &p, look.paint(fired(1)), look);
    }
}

/// Перо, уменьшенное для знака.
fn small(pen: &Pen, at: Vec2, k: f32) -> Pen {
    Pen { at: pen.to_screen(at), scale: pen.scale * k, ..*pen }
}

/// Проплешина на рыле: голая кожа с красным краем.
fn bare_spot(pen: &Pen, at: Vec2, look: Look) {
    pen.dot(at, 0.024, look.paint(Color::new(0.80, 0.20, 0.20, 1.0)));
    pen.dot(at, 0.013, look.paint(Color::new(0.92, 0.70, 0.64, 1.0)));
}

/// Красный крест поверх рисунка: этого не будет.
fn struck(pen: &Pen, at: Vec2, look: Look) {
    let red = look.paint(Color::new(0.72, 0.12, 0.10, 1.0));
    pen.limb(at + vec2(-0.05, -0.05), at + vec2(0.05, 0.05), 0.024, red);
    pen.limb(at + vec2(-0.05, 0.05), at + vec2(0.05, -0.05), 0.024, red);
}

/// Срез земли для знака: бугорок сверху, а под ним тёмная ямка для вещи.
fn buried(pen: &Pen, at: Vec2, look: Look) {
    let earth = look.paint(soil::color(Cube { matter: Matter::Turf, grade: 1 }));
    pen.oval(at + vec2(0.0, 0.035), vec2(0.060, 0.035), earth);
    pen.limb(at + vec2(-0.10, 0.02), at + vec2(0.10, 0.02), 0.028, earth);
    pen.oval(at + vec2(0.0, -0.045), vec2(0.075, 0.050), look.paint(Color::new(0.16, 0.10, 0.07, 1.0)));
}

/// Закопанное место: свежий бугорок голой земли оседает, а камешек-метку видно, пока место помнят.
pub fn hoard(pen: &Pen, top: Cube, loose: f32, marked: bool, look: Look) {
    let bare = blend(soil::color(top), Color::new(0.30, 0.20, 0.13, 1.0), 0.75);
    if loose > 0.0 {
        // Кучка неровная: два горба, один выше. Оседая, она расплющивается.
        let (low, tall) = (look.paint(darker(bare, 0.72)), 0.05 + 0.13 * loose);
        pen.oval(vec2(0.0, -0.05), vec2(0.36, 0.10), low);
        pen.oval(vec2(-0.10, 0.4 * tall - 0.03), vec2(0.21, tall), look.paint(bare));
        pen.oval(vec2(0.14, 0.2 * tall - 0.05), vec2(0.18, 0.7 * tall), look.paint(darker(bare, 0.88)));
        // Рассыпанная вокруг земля: чем свежее, тем её больше.
        let crumbs = [(0.45, -0.17, 0.040), (-0.50, -0.07, 0.026), (0.30, -0.23, 0.022), (-0.29, -0.21, 0.034)];
        for &(x, y, r) in crumbs.iter().take((4.0 * loose).ceil() as usize) {
            pen.dot(vec2(x, y), r, look.paint(bare));
        }
    }
    if marked {
        pen.oval(vec2(0.24, -0.10), vec2(0.075, 0.055), look.paint(Color::new(0.62, 0.62, 0.60, 1.0)));
    }
}

/// Холодный свет из трещин в земле. Светится сам, поэтому во тьме не темнеет.
pub fn ground_glow(pen: &Pen, glow: f32) {
    if glow <= 0.0 {
        return;
    }
    let cracks =
        [(-0.22, -0.02, -0.08, 0.05), (-0.08, 0.05, 0.06, 0.00), (0.06, 0.00, 0.20, 0.04), (-0.06, 0.04, 0.0, 0.12)];
    for (x, y, u, v) in cracks {
        pen.limb(vec2(x, y), vec2(u, v), 0.030, COLD.with_alpha(0.30 + 0.60 * glow));
    }
    for (x, y, r) in [(-0.16, 0.08, 0.030), (0.12, 0.09, 0.024), (0.26, -0.04, 0.020)] {
        pen.dot(vec2(x, y), r, COLD.with_alpha(0.70 * glow));
    }
}

const BARK_OUT: Color = Color::new(0.50, 0.36, 0.24, 1.0);
const BARK_IN: Color = Color::new(0.80, 0.62, 0.42, 1.0);

/// Края коры торчат из-под земли над выстланной ямкой.
pub fn bark_edges(pen: &Pen, look: Look) {
    let edges = [
        [vec2(-0.20, -0.13), vec2(-0.27, 0.02), vec2(-0.41, 0.06), vec2(-0.40, -0.10)],
        [vec2(0.16, -0.14), vec2(0.25, 0.00), vec2(0.39, 0.02), vec2(0.35, -0.13)],
    ];
    for edge in edges {
        pen.shape(&edge, look.paint(BARK_IN));
        // Наружу кора загнута тёмной стороной.
        pen.shape(&[edge[1], edge[2], edge[2].lerp(edge[3], 0.4), edge[1].lerp(edge[0], 0.4)], look.paint(BARK_OUT));
    }
}

/// Пустая ямка, выстланная корой: внутри темно, а рваные края коры отогнуты наружу.
pub fn lined_pit(pen: &Pen, top: Cube, look: Look) {
    let bare = blend(soil::color(top), Color::new(0.30, 0.20, 0.13, 1.0), 0.75);
    pen.oval(vec2(-0.03, -0.03), vec2(0.47, 0.25), look.paint(bare));
    // Вынутая земля лежит рядом.
    pen.oval(vec2(0.42, 0.12), vec2(0.17, 0.12), look.paint(darker(bare, 0.88)));
    pen.oval(vec2(0.0, 0.0), vec2(0.34, 0.17), look.paint(darker(bare, 0.35)));
    // Лист лежит на ближней стенке, дальняя уходит в тень.
    let sheet = [
        vec2(-0.31, 0.03),
        vec2(-0.16, -0.03),
        vec2(0.14, -0.02),
        vec2(0.31, 0.04),
        vec2(0.23, -0.12),
        vec2(-0.22, -0.13),
    ];
    pen.shape(&[sheet[0], sheet[1], sheet[5]], look.paint(darker(BARK_IN, 0.82)));
    pen.shape(&[sheet[1], sheet[2], sheet[4], sheet[5]], look.paint(BARK_IN));
    pen.shape(&[sheet[2], sheet[3], sheet[4]], look.paint(darker(BARK_IN, 0.90)));
    let flaps = [
        [vec2(-0.30, 0.05), vec2(-0.22, -0.13), vec2(-0.41, -0.17), vec2(-0.47, -0.02)],
        [vec2(-0.17, -0.12), vec2(0.03, -0.13), vec2(0.06, -0.27), vec2(-0.21, -0.25)],
        [vec2(0.10, -0.12), vec2(0.24, -0.11), vec2(0.34, -0.21), vec2(0.13, -0.24)],
        [vec2(0.30, 0.05), vec2(0.26, -0.08), vec2(0.42, -0.10), vec2(0.45, 0.03)],
    ];
    for [a, b, c, d] in flaps {
        pen.shape(&[a, b, c, d], look.paint(BARK_OUT));
        // Чёрточки, как на бересте.
        let mid = (a + b + c + d) / 4.0;
        pen.limb(mid - vec2(0.045, 0.0), mid + vec2(0.035, 0.006), 0.016, look.paint(darker(BARK_OUT, 0.55)));
    }
}

/// Маленький туесок для знака. `murk` — насколько помутнела вода.
fn crock_of_water(pen: &Pen, at: Vec2, murk: f32, look: Look) {
    pail(pen, at, 0.075, look);
    let water = blend(Color::new(0.36, 0.60, 0.74, 1.0), Color::new(0.46, 0.50, 0.24, 1.0), murk);
    pen.oval(at + vec2(0.0, 0.056), vec2(0.060, 0.021), look.paint(water));
}

/// Печь величиной со знак.
fn small_kiln(pen: &Pen, at: Vec2, look: Look) {
    let brick = Cube { matter: Matter::Brick, ..CLAY };
    let small = Pen { at: pen.to_screen(at - vec2(0.0, 0.05)), scale: pen.scale * 0.11, ..*pen };
    kiln(&small, &[brick; 9], true, None, look);
}

/// Стебель с листьями: чем выше, тем их больше.
fn shoot(pen: &Pen, at: Vec2, height: f32, sway: f32, look: Look) {
    let green = |k: f32| look.paint(Color::new(0.36 * k, 0.62 * k, 0.20 * k, 1.0));
    let top = at + vec2(sway, height);
    pen.limb(at, top, 0.016 + 0.05 * height, green(0.75));
    let pairs = 1 + (height * 8.0) as usize;
    for k in 1..=pairs {
        let part = k as f32 / pairs as f32;
        let (root, r) = (at.lerp(top, part), (0.05 + 0.22 * height) * (1.25 - 0.5 * part));
        for side in [-1.0, 1.0] {
            let tip = root + vec2(side * r, 0.45 * r);
            pen.shape(&[root, root + vec2(side * 0.40 * r, 0.50 * r), tip, root + vec2(side * 0.55 * r, 0.02 * r)], {
                green(if side < 0.0 { 1.12 } else { 0.92 })
            });
        }
    }
}

/// Посаженное, пока не зацвело: холмик и росток. Куст и дерево вытягиваются выше, а бутоны под
/// конец показывают, какого цвета будут плоды.
pub fn sprout(pen: &Pen, at: Vec2, growth: f32, sway: f32, (place, bud): (Place, Hue), look: Look) {
    pen.oval(at, vec2(0.30, 0.13), look.paint(Color::new(0.30, 0.20, 0.13, 1.0)));
    pen.oval(at + vec2(-0.02, 0.03), vec2(0.23, 0.08), look.paint(Color::new(0.42, 0.29, 0.19, 1.0)));
    let tall = match place {
        Place::Tree => 1.10,
        Place::Bush => 0.55,
        Place::Ground | Place::Under => 0.32,
    };
    // Только что закопано: виден один холмик.
    if growth < 0.05 {
        return;
    }
    let height = 0.06 + tall * growth;
    shoot(pen, at + vec2(0.0, 0.03), height, sway * growth, look);
    if growth > 0.6 {
        for (x, y) in [(-0.07, 0.72), (0.08, 0.86), (0.0, 1.04)] {
            pen.dot(at + vec2(x + sway * growth * y, 0.03 + height * y), 0.035, look.pure().paint(hue(bud)));
        }
    }
}

fn blades(pen: &Pen, at: Vec2, c: Color) {
    for x in [-0.035, 0.0, 0.035] {
        pen.limb(at + vec2(x * 0.5, -0.06), at + vec2(x * 1.6, 0.06), 0.018, c);
    }
}

fn blaze(pen: &Pen, at: Vec2, look: Look) {
    let look = look.pure();
    let tongue = |k: f32| [vec2(-0.055, -0.06), vec2(0.055, -0.06), vec2(0.0, 0.085)].map(|p| at + p * k);
    pen.shape(&tongue(1.0), look.paint(Color::new(0.90, 0.32, 0.08, 1.0)));
    pen.shape(&tongue(0.55), look.paint(Color::new(1.0, 0.76, 0.25, 1.0)));
}

/// Бамбуковая жердь с узлами: свежая зелёная, старая жёлтая и серая.
pub fn cane(pen: &Pen, a: Vec2, b: Vec2, r: f32, fresh: f32, look: Look) {
    let mix = |new: f32, old: f32| old + (new - old) * fresh.clamp(0.0, 1.0);
    let tone = |k: f32| look.paint(Color::new(mix(0.52, 0.66) * k, mix(0.68, 0.56) * k, mix(0.28, 0.36) * k, 1.0));
    pen.limb(a, b, r, tone(0.82));
    let up = (b - a).perp().normalize_or_zero() * r * 0.18;
    let up = if up.y < 0.0 { -up } else { up };
    pen.limb(a + up, b + up, r * 0.45, tone(1.08));
    let knots = (a.distance(b) / (3.4 * r)).floor().min(6.0) as u32;
    for k in 1..=knots {
        pen.dot(a.lerp(b, k as f32 / (knots + 1) as f32), r * 0.58, tone(0.60));
    }
}

/// Заросль бамбука. Срезанная торчит пеньками и поднимается снова.
pub fn thicket(pen: &Pen, growth: f32, sway: f32, roll: impl Fn(u64) -> f32, alpha: f32, look: Look) {
    let tone = |k: f32| look.paint(Color::new(0.36 * k, 0.60 * k, 0.22 * k, 1.0)).with_alpha(alpha);
    // Дальние стебли темнее и рисуются первыми.
    for k in 0..7u64 {
        let depth = k as f32 / 6.0;
        let x = -0.62 + 1.24 * ((k * 3 % 7) as f32 / 6.0) + 0.12 * (roll(20 + k) - 0.5);
        let root = vec2(x, 0.42 - 0.80 * depth);
        let height = 0.12 + (1.45 + 0.55 * roll(30 + k)) * growth;
        let top = root + vec2((x * 0.10 + sway * 2.0) * growth, height);
        let light = 0.70 + 0.35 * depth;
        pen.limb(root, top, 0.085, tone(light));
        let knots = (height / 0.28) as u32;
        for n in 1..=knots {
            pen.dot(root.lerp(top, n as f32 / (knots + 1) as f32), 0.052, tone(light * 0.68));
        }
        if growth < 0.35 {
            pen.dot(top, 0.036, look.paint(Color::new(0.82, 0.84, 0.56, 1.0)).with_alpha(alpha));
            continue;
        }
        for (n, side) in [(0.62, 1.0), (0.80, -1.0), (0.98, 1.0), (0.98, -1.0)] {
            let from = root.lerp(top, n);
            let tip = from + vec2(side * (0.30 + sway), -0.10) * (0.6 + 0.4 * growth);
            let middle = from.lerp(tip, 0.45);
            pen.shape(&[from, middle + vec2(0.0, 0.055), tip, middle - vec2(0.0, 0.035)], tone(light * 1.25));
        }
    }
}

/// Приметная трава: `at` — корень, `size` — высота. Узнают её по листьям.
pub fn herb(pen: &Pen, at: Vec2, size: f32, herb: Herb, sway: f32, look: Look) {
    sprig(pen, at, size, herb, sway, 0.0, look);
}

/// Стебель с листьями; `dry` — насколько он пожух: краски выгорают до соломенной.
fn sprig(pen: &Pen, at: Vec2, size: f32, herb: Herb, sway: f32, dry: f32, look: Look) {
    let paint = |r: f32, g: f32, b: f32| {
        let shade = 0.55 + 0.60 * (r + g + b) / 3.0;
        let straw = Color::new(0.80 * shade, 0.66 * shade, 0.38 * shade, 1.0);
        look.paint(blend(Color::new(r, g, b, 1.0), straw, 0.65 * dry))
    };
    let point = |x: f32, y: f32| at + vec2(x + sway * y * y, y) * size;
    match herb {
        // Блестящие круглые листья на коротких черешках.
        Herb::Round => {
            for (x, y, r) in [(-0.30, 0.42, 0.17), (0.32, 0.50, 0.18), (-0.10, 0.78, 0.19), (0.16, 0.24, 0.13)] {
                pen.limb(point(0.0, 0.0), point(x, y), 0.05 * size, paint(0.24, 0.42, 0.24));
                pen.dot(point(x, y), r * size, paint(0.16, 0.48, 0.36));
                pen.dot(point(x - 0.04, y + 0.05), 0.45 * r * size, paint(0.34, 0.68, 0.52));
            }
        }
        // Перо: один стебель и частые листочки.
        Herb::Feather => {
            for (lean, top) in [(-0.34, 0.80), (0.30, 0.95)] {
                let along = |k: f32| point(lean * k * k, top * k);
                pen.limb(at, along(0.5), 0.05 * size, paint(0.45, 0.55, 0.18));
                pen.limb(along(0.5), along(1.0), 0.045 * size, paint(0.45, 0.55, 0.18));
                for k in 1..=5 {
                    let from = along(0.18 + 0.16 * k as f32);
                    let long = 0.20 - 0.025 * k as f32;
                    for side in [-1.0, 1.0] {
                        let tip = from + vec2(side * long, 0.09) * size;
                        pen.limb(from, tip, 0.055 * size, paint(0.72, 0.80, 0.26));
                    }
                }
            }
        }
        // Серебристые стебли с мягкими кистями.
        Herb::Fuzzy => {
            for (x, y) in [(-0.28, 0.70), (0.02, 0.95), (0.28, 0.62)] {
                pen.limb(at, point(x, y), 0.055 * size, paint(0.52, 0.60, 0.52));
                for k in 0..4 {
                    let c = point(x * (1.0 - 0.12 * k as f32), y - 0.11 * k as f32);
                    pen.dot(c, (0.085 + 0.012 * k as f32) * size, paint(0.80, 0.84, 0.80));
                }
                pen.dot(point(x, y), 0.05 * size, paint(0.95, 0.95, 0.92));
            }
        }
        // Острые листья и лиловая звезда.
        Herb::Star => {
            for side in [-1.0, 1.0] {
                pen.limb(at, point(0.34 * side, 0.30), 0.08 * size, paint(0.28, 0.50, 0.28));
            }
            for (x, y, r) in [(-0.20, 0.62, 0.17), (0.18, 0.86, 0.21)] {
                pen.limb(at, point(x, y), 0.05 * size, paint(0.28, 0.50, 0.28));
                for k in 0..5 {
                    let turn = std::f32::consts::TAU * k as f32 / 5.0 + 0.3;
                    let c = point(x, y);
                    pen.limb(c, c + vec2(turn.cos(), turn.sin()) * r * size, 0.075 * size, paint(0.72, 0.52, 0.90));
                }
                pen.dot(point(x, y), 0.055 * size, paint(0.98, 0.86, 0.40));
            }
        }
    }
}

/// Пучок висит вниз головой: `at` — где связан. Сохнет — и бледнеет, но листья те же.
pub fn sheaf(pen: &Pen, at: Vec2, size: f32, kind: Herb, dry: f32, look: Look) {
    let hung = Pen { at: pen.to_screen(at), turn: pen.turn + std::f32::consts::PI, ..*pen };
    sprig(&hung, Vec2::ZERO, size * (1.0 - 0.12 * dry), kind, 0.0, dry, look);
    pen.dot(at - vec2(0.0, 0.06 * size), 0.09 * size, look.paint(Color::new(0.72, 0.60, 0.38, 1.0)));
}

/// Три мухи.
fn flies(pen: &Pen, at: Vec2, look: Look) {
    let ink = look.paint(Color::new(0.12, 0.09, 0.10, 1.0));
    for (x, y) in [(-0.045, 0.0), (0.005, 0.03), (0.05, 0.005)] {
        pen.dot(at + vec2(x, y), 0.010, ink);
    }
}

/// Крышка из куска коры; `aside` — прислонена стоймя.
pub fn lid(pen: &Pen, at: Vec2, r: f32, aside: bool, look: Look) {
    let paint = |k: f32| look.paint(Color::new(0.56 * k, 0.40 * k, 0.26 * k, 1.0));
    let flat = if aside { vec2(0.62, 0.95) } else { vec2(1.0, 0.30) };
    pen.oval(at - vec2(0.0, 0.10 * r), flat * r, paint(0.62));
    pen.oval(at, flat * r, paint(1.0));
    // Борозды коры.
    for k in [-0.35, 0.05, 0.42] {
        let half = if aside { vec2(0.0, 0.55) } else { vec2(0.30, 0.0) };
        let mid = if aside { vec2(k, 0.0) } else { vec2(k * 0.5, k * 0.36) };
        pen.limb(at + (mid - half) * r, at + (mid + half) * r, 0.07 * r, paint(0.66));
    }
}

/// Прохладная яма: глиняный край, темнота внутри, плоды и палки поперёк. Начало — середина гекса.
pub fn pit(pen: &Pen, fruits: &[(Fruit, u32)], look: Look) {
    let clay = soil::color(CLAY);
    pen.oval(vec2(0.0, 0.0), vec2(0.66, 0.40), look.paint(clay));
    pen.oval(vec2(0.0, -0.02), vec2(0.54, 0.30), look.paint(darker(clay, 0.55)));
    pen.oval(vec2(0.0, -0.05), vec2(0.48, 0.24), look.paint(darker(clay, 0.24)));
    // Сперва дальний ряд, потом ближний. Сколько плодов видно, столько примерно и лежит.
    let all = fruits.iter().flat_map(|&(f, n)| std::iter::repeat_n(f, n.div_ceil(3) as usize));
    let spots =
        [(-0.18, 0.05), (0.04, 0.07), (0.24, 0.04), (-0.30, -0.06), (-0.09, -0.07), (0.12, -0.07), (0.31, -0.06)];
    for (f, (x, y)) in all.zip(spots) {
        aged(pen, vec2(x, y), 0.085, f.kind, Age::of(f.state), look);
    }
    // Палки прикрывают дальний край.
    let wood = look.paint(Color::new(0.45, 0.28, 0.17, 1.0));
    for (k, y) in [0.31, 0.22].into_iter().enumerate() {
        pen.limb(vec2(-0.62, y - 0.02 * k as f32), vec2(0.62, y + 0.03), 0.05, wood);
    }
}

/// Жердь на двух рогатинах, а на ней пучки. `at` — земля посередине.
pub fn line(pen: &Pen, at: Vec2, bunches: &[(Herb, f32)], look: Look) {
    let wood = look.paint(Color::new(0.45, 0.28, 0.17, 1.0));
    let (wide, high) = (0.78, 0.92);
    for x in [-wide, wide] {
        let fork = at + vec2(x, high);
        pen.limb(at + vec2(x * 1.04, 0.0), fork, 0.045, wood);
        for side in [-1.0, 1.0] {
            pen.limb(fork, fork + vec2(0.07 * side, 0.10), 0.035, wood);
        }
    }
    pen.limb(at + vec2(-wide - 0.10, high + 0.02), at + vec2(wide + 0.10, high + 0.02), 0.04, wood);
    // Сперва вешают по краям: над самым огнём пучок сгорит.
    for (&(kind, dry), x) in bunches.iter().zip([-0.62, 0.62, -0.40, 0.40, -0.18, 0.18]) {
        sheaf(pen, at + vec2(x, high), 0.36, kind, dry, look);
    }
}

/// Значок запаса: пучок травы, связка бамбука, шкурка.
pub fn tuft(pen: &Pen, item: Item, size: f32, look: Look) {
    let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
    match item {
        Item::Fiber => {
            for k in 0..5 {
                let x = 0.22 * (k as f32 - 2.0);
                let green = if k % 2 == 0 { paint(0.50, 0.70, 0.30) } else { paint(0.38, 0.58, 0.24) };
                pen.limb(vec2(x * 0.4, -0.7) * size, vec2(x * 2.0, 0.7) * size, 0.20 * size, green);
            }
        }
        Item::Cane => {
            for k in 0..3 {
                let y = 0.45 * (k as f32 - 1.0);
                cane(pen, vec2(-1.0, y - 0.1) * size, vec2(1.0, y + 0.1) * size, 0.36 * size, 1.0, look);
            }
        }
        _ => {
            pen.oval(Vec2::ZERO, vec2(0.95, 0.62) * size, paint(0.34, 0.28, 0.48));
            pen.oval(vec2(-0.1, 0.15) * size, vec2(0.65, 0.34) * size, paint(0.52, 0.45, 0.72));
        }
    }
}
