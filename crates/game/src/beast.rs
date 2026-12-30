//! Щекан и его хозяйство: нора, огрызки, бугорки над запасом. Окрас один на мир, а по позе видно, чем он занят.

use macroquad::prelude::*;
use tlr_sim::{Beast, Fruit, Kind, Mood};

use crate::figure::darker;
use crate::pen::Pen;
use crate::produce;
use crate::view::Look;

const EARTH: Color = Color::new(0.42, 0.29, 0.15, 1.0);
const HOLE: Color = Color::new(0.09, 0.07, 0.06, 1.0);
const CREAM: Color = Color::new(0.93, 0.86, 0.72, 1.0);
const PINK: Color = Color::new(0.85, 0.55, 0.50, 1.0);

/// Где на гексе устье норы: перед кустом или стволом.
pub const MOUTH: Vec2 = Vec2::new(0.30, -0.30);

/// Окрас: рыжий, песочный, серый или бурый с рыжиной. Земли такого цвета нет.
fn coat(k: f32) -> Color {
    const COATS: [Color; 4] = [
        Color::new(0.80, 0.46, 0.22, 1.0),
        Color::new(0.84, 0.66, 0.38, 1.0),
        Color::new(0.62, 0.60, 0.62, 1.0),
        Color::new(0.58, 0.34, 0.24, 1.0),
    ];
    COATS[(k * 4.0) as usize % 4]
}

/// Как он движется на экране.
#[derive(Clone, Copy)]
pub struct Trot {
    pub at: Vec2,
    pub facing: f32,
    /// Пройденное: по нему прыжки.
    pub stride: f32,
    pub moving: bool,
}

impl Trot {
    /// Шаг ровный, а отстав, догоняет.
    pub fn follow(&mut self, spot: Vec2, gait: f32, dt: f32) {
        let left = spot - self.at;
        let step = left.clamp_length_max(gait * (1.0 + (left.length() - 2.0).max(0.0)) * dt);
        self.at += step;
        self.stride += step.length();
        self.moving = left.length() > 0.02;
        if step.x.abs() > 0.002 {
            self.facing = step.x.signum();
        }
    }
}

/// Нора: темный лаз и выброшенная земля вокруг.
pub fn den(pen: &Pen, look: Look) {
    let earth = look.paint(EARTH);
    pen.oval(MOUTH + vec2(0.0, 0.02), vec2(0.24, 0.13), earth);
    pen.oval(MOUTH + vec2(0.15, -0.07), vec2(0.13, 0.07), look.paint(darker(EARTH, 0.82)));
    pen.oval(MOUTH + vec2(-0.02, 0.03), vec2(0.15, 0.085), look.paint(HOLE));
}

/// Бугорок над запасом: меньше и круглее людской кучки.
pub fn cache(pen: &Pen, loose: f32, look: Look) {
    let earth = look.paint(EARTH);
    pen.oval(vec2(0.0, 0.0), vec2(0.13, 0.035 + 0.05 * loose), earth);
    if loose > 0.5 {
        pen.dot(vec2(0.18, -0.03), 0.018, earth);
        pen.dot(vec2(-0.16, -0.05), 0.014, earth);
    }
}

/// Огрызок лежит на боку: тонкая сердцевина с косточками, по краям остатки кожуры того же цвета, что плод, и хвостик.
pub fn scrap(pen: &Pen, kind: Kind, look: Look) {
    let (skin, flesh) = (look.pure().paint(produce::hue(kind.hue)), look.paint(darker(CREAM, 0.88)));
    let along = vec2(0.050, 0.018);
    let across = vec2(-0.012, 0.034);
    pen.limb(along * 1.2, along * 1.9 + vec2(0.0, 0.012), 0.012, look.paint(EARTH));
    // Обкусано с боков: в середине узко, к концам шире.
    for end in [-along, along] {
        pen.shape(&[end + across, end - across, -end * 0.12], flesh);
        pen.limb(end + across, end - across, 0.016, skin);
    }
    pen.limb(-along * 0.5, along * 0.5, 0.022, flesh);
    pen.dot(vec2(-0.012, -0.002), 0.007, look.paint(HOLE));
    pen.dot(vec2(0.014, 0.008), 0.007, look.paint(HOLE));
}

/// Сам зверёк. Начало — у лап.
pub fn draw(pen: &Pen, b: &Beast, k: f32, trot: Trot, time: f32, look: Look) {
    let fur = look.paint(coat(k));
    let (dark, cream) = (look.paint(darker(coat(k), 0.76)), look.paint(CREAM));
    let salt = b.id as f32 * 2.3;
    match b.mood {
        Mood::Sleeps => {}
        Mood::Hides => {
            // Из норы торчат нос и уши, и он принюхивается.
            let up = 0.015 * (time * 5.0 + salt).sin().max(0.0);
            head(pen, vec2(0.0, 0.03 + up), (fur, dark, cream), b.cheeks, look);
        }
        // Столбиком: и когда слушает, и когда ест.
        Mood::Alert | Mood::Eats => {
            let eats = b.mood == Mood::Eats;
            let nod = if eats { 0.012 * (time * 14.0).sin() } else { 0.0 };
            let tall = if eats { 0.0 } else { 0.06 };
            pen.limb(vec2(-0.09, 0.05), vec2(-0.14, 0.06), 0.035, dark);
            pen.oval(vec2(0.0, 0.11 + 0.5 * tall), vec2(0.105, 0.12 + 0.6 * tall), fur);
            pen.oval(vec2(0.025, 0.10 + 0.5 * tall), vec2(0.065, 0.085 + 0.5 * tall), cream);
            for x in [-0.05, 0.06] {
                pen.oval(vec2(x, 0.012), vec2(0.04, 0.018), look.paint(PINK));
            }
            let face = vec2(0.02, 0.27 + tall + nod);
            let held = b.cheeks.filter(|_| eats);
            head(pen, face, (fur, dark, cream), b.cheeks.filter(|_| !eats), look);
            let paw = if eats { vec2(0.075, 0.17) } else { vec2(0.07, 0.15 + tall) };
            if let Some(f) = held {
                produce::fruit(pen, paw + vec2(0.02, 0.0), 0.05, f.kind, look);
            }
            for y in [0.0, -0.03] {
                pen.limb(vec2(0.03, 0.16 + y + 0.5 * tall), paw + vec2(0.0, y), 0.028, dark);
            }
        }
        Mood::Calm | Mood::Digs | Mood::Flees => {
            // Бежит вприпрыжку, а роет, припав к земле.
            let hop = if trot.moving { 0.045 * (trot.stride * 16.0).sin().abs() } else { 0.0 };
            let digs = b.mood == Mood::Digs;
            let step = if trot.moving { 0.035 * (trot.stride * 16.0).cos() } else { 0.0 };
            let up = vec2(0.0, hop);
            pen.limb(vec2(-0.15, 0.09) + up, vec2(-0.20, 0.11) + up, 0.035, dark);
            for (x, way) in [(-0.09, 1.0), (0.08, -1.0)] {
                pen.limb(vec2(x, 0.06) + up, vec2(x + way * step, 0.012 + 0.5 * hop), 0.035, dark);
            }
            let long = if b.mood == Mood::Flees { 0.18 } else { 0.155 };
            pen.oval(vec2(-0.03, 0.10) + up, vec2(long, 0.092), fur);
            pen.oval(vec2(-0.01, 0.065) + up, vec2(long * 0.72, 0.045), cream);
            let dip = if digs { vec2(0.13, 0.07 + 0.02 * (time * 18.0).sin()) } else { vec2(0.13, 0.15) };
            head(pen, dip + up, (fur, dark, cream), b.cheeks, look);
            if digs {
                let flies = (time * 6.0).fract();
                for (x, r) in [(0.10, 0.018), (0.17, 0.013)] {
                    let at = vec2(-0.16 - x * flies * 1.6, 0.05 + 0.16 * flies * (1.0 - flies) * 4.0 * (0.6 + x));
                    pen.dot(at, r, look.paint(EARTH));
                }
            }
        }
    }
}

/// Мордочка для знака на доске: без окраса, он у каждого мира свой.
pub fn badge(pen: &Pen, at: Vec2, look: Look) {
    let fur = look.paint(coat(0.0));
    for x in [-0.038, 0.038] {
        pen.dot(at + vec2(x, 0.045), 0.022, look.paint(darker(coat(0.0), 0.75)));
    }
    pen.oval(at, vec2(0.058, 0.052), fur);
    for x in [-0.034, 0.034] {
        pen.dot(at + vec2(x, -0.020), 0.027, look.paint(CREAM));
    }
    pen.dot(at + vec2(0.0, -0.008), 0.009, look.paint(PINK));
    for x in [-0.022, 0.022] {
        pen.dot(at + vec2(x, 0.014), 0.009, look.paint(HOLE));
    }
}

/// Голова: круглые уши, блестящий глаз и щёки. Полные щёки шире самой головы, и в зубах виден цвет плода.
fn head(pen: &Pen, at: Vec2, (fur, dark, cream): (Color, Color, Color), load: Option<Fruit>, look: Look) {
    for x in [-0.055, 0.035] {
        pen.dot(at + vec2(x, 0.075), 0.034, dark);
        pen.dot(at + vec2(x + 0.004, 0.073), 0.018, look.paint(PINK));
    }
    pen.oval(at, vec2(0.085, 0.078), fur);
    let full = if load.is_some() { 1.0 } else { 0.0 };
    if full > 0.0 {
        // Второй щеки почти не видно, но и она выпирает.
        pen.oval(at + vec2(-0.050, -0.030), vec2(0.062, 0.058), fur);
    }
    pen.oval(
        at + vec2(0.035 - 0.010 * full, -0.030 - 0.012 * full),
        vec2(0.050 + 0.042 * full, 0.038 + 0.038 * full),
        cream,
    );
    if let Some(f) = load {
        // Плод торчит изо рта, под носом.
        pen.dot(at + vec2(0.082, -0.058), 0.030, look.pure().paint(produce::hue(f.kind.hue)));
    }
    pen.dot(at + vec2(0.092, -0.004), 0.014, look.paint(PINK));
    let eye = at + vec2(0.030, 0.022);
    pen.dot(eye, 0.017, look.paint(HOLE));
    // Блик прозрачный: его не обводят.
    pen.dot(eye + vec2(0.005, 0.006), 0.006, WHITE.with_alpha(0.85));
}
