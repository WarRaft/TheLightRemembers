//! Роюн и его следы: лёжка, вывернутая земля и куча гнили, на которую он идёт. Окрас один на мир, а нрав виден по позе.

use macroquad::prelude::*;
use tlr_sim::rooter::{Heap, Rut};
use tlr_sim::{Bait, Loss, Rooter, Temper};

use crate::beast::Trot;
use crate::figure::darker;
use crate::pen::Pen;
use crate::produce::{self, Age};
use crate::view::Look;

const SOIL: Color = Color::new(0.33, 0.22, 0.14, 1.0);
const DARK: Color = Color::new(0.10, 0.08, 0.07, 1.0);
const SNOUT: Color = Color::new(0.74, 0.50, 0.46, 1.0);
const TUSK: Color = Color::new(0.96, 0.93, 0.82, 1.0);
const STRAW: Color = Color::new(0.62, 0.57, 0.32, 1.0);
const STEM: Color = Color::new(0.36, 0.58, 0.24, 1.0);
const BARE: Color = Color::new(0.90, 0.66, 0.60, 1.0);
const SORE: Color = Color::new(0.80, 0.24, 0.22, 1.0);
const FUZZ: Color = Color::new(0.80, 0.86, 0.78, 1.0);

/// Окрас: бурый, седой, чёрно-рыжий или тёмный. Светлая полоса вдоль бока, как у барсука, есть у всех.
fn coat(k: f32) -> (Color, Color) {
    let of = |r, g, b| Color::new(r, g, b, 1.0);
    [
        (of(0.42, 0.29, 0.20), of(0.72, 0.60, 0.44)),
        (of(0.46, 0.45, 0.46), of(0.78, 0.77, 0.74)),
        (of(0.34, 0.24, 0.22), of(0.74, 0.44, 0.24)),
        (of(0.27, 0.27, 0.31), of(0.66, 0.65, 0.62)),
    ][(k * 4.0) as usize % 4]
}

/// Лёжка: примятая кругом трава.
pub fn lair(pen: &Pen, look: Look) {
    pen.oval(vec2(0.0, -0.30), vec2(0.50, 0.20), look.paint(darker(STRAW, 0.62)));
    pen.oval(vec2(0.0, -0.29), vec2(0.38, 0.14), look.paint(darker(STRAW, 0.80)));
    for k in 0..12 {
        let turn = Vec2::from_angle(k as f32 / 12.0 * std::f32::consts::TAU);
        let from = vec2(0.0, -0.30) + turn * vec2(0.36, 0.14);
        // Стебли лежат по кругу, как он вертелся.
        let to = from + (turn.perp() * 0.9 + turn * 0.5) * vec2(0.17, 0.08);
        pen.limb(from, to, 0.026, look.paint(darker(STRAW, if k % 2 == 0 { 1.0 } else { 0.85 })));
    }
}

/// Вывернутая земля: тёмная рытвина и комья вокруг. Оседает и сглаживается.
pub fn rut(pen: &Pen, rut: &Rut, loose: f32, look: Look) {
    let (dark, clod) = (look.paint(darker(SOIL, 0.62)), look.paint(SOIL));
    let wide = 0.55 + 0.45 * loose;
    pen.oval(vec2(0.02, -0.12), vec2(0.40, 0.15) * wide, dark);
    let clods = [
        (-0.36, -0.03, 0.085),
        (-0.18, 0.05, 0.070),
        (0.12, 0.05, 0.090),
        (0.37, -0.02, 0.070),
        (0.40, -0.20, 0.060),
        (-0.40, -0.20, 0.055),
        (0.05, -0.31, 0.050),
    ];
    for &(x, y, r) in clods.iter().take((7.0 * loose).ceil() as usize) {
        let at = vec2(x, y);
        pen.oval(at, vec2(r, 0.72 * r) * (0.6 + 0.4 * loose), clod);
        pen.oval(at + vec2(-0.2, 0.25) * r, vec2(0.45, 0.28) * r * loose, look.paint(darker(SOIL, 1.35)));
    }
    if rut.loss == Some(Loss::Bed) {
        // Сломанный росток лежит рядом корнем вверх.
        let (root, top) = (vec2(-0.10, -0.12), vec2(0.20, -0.20));
        pen.limb(root, top, 0.028, look.paint(STEM));
        pen.oval(top + vec2(0.05, 0.03), vec2(0.065, 0.030), look.paint(STEM));
        pen.oval(top + vec2(0.03, -0.04), vec2(0.055, 0.026), look.paint(darker(STEM, 0.8)));
        for (x, y) in [(-0.09, 0.05), (-0.11, 0.0), (-0.08, -0.05)] {
            pen.limb(root, root + vec2(x, y), 0.014, look.paint(TUSK));
        }
    }
}

/// Взрыхлённая земля: голое пятно в бороздах от палки. Слёживаясь, зарастает и бледнеет.
pub fn tilth(pen: &Pen, loose: f32, look: Look) {
    let fade = (1.6 * loose).min(1.0);
    let tone = |k: f32, a: f32| look.paint(darker(SOIL, k)).with_alpha(a * fade);
    // Край неровный: пятно из нескольких пятен.
    for (x, y, w, h) in [(0.0, -0.05, 0.47, 0.25), (-0.18, 0.05, 0.27, 0.19), (0.20, -0.13, 0.27, 0.18)] {
        pen.oval(vec2(x, y), vec2(w, h), tone(0.92, 1.0));
    }
    for (y, from, to) in [(0.13, -0.32, 0.18), (0.03, -0.38, 0.36), (-0.08, -0.38, 0.40), (-0.19, -0.26, 0.36)] {
        pen.limb(vec2(from, y), vec2(to, y - 0.015), 0.040, tone(0.62, 0.9));
        pen.limb(vec2(from + 0.02, y + 0.034), vec2(to - 0.02, y + 0.019), 0.022, tone(1.25, 0.9));
    }
}

/// Плетень по краю гекса: колья и переплетённые жерди. Старый клонится и сереет.
pub fn fence(pen: &Pen, front: bool, (frail, cane): (f32, bool), look: Look) {
    let fresh = if cane { Color::new(0.66, 0.68, 0.34, 1.0) } else { Color::new(0.56, 0.39, 0.24, 1.0) };
    let old = Color::new(0.50, 0.46, 0.38, 1.0);
    let mix = |k: f32| {
        let blend = |a: f32, b: f32| (a + (b - a) * frail) * k;
        look.paint(Color::new(blend(fresh.r, old.r), blend(fresh.g, old.g), blend(fresh.b, old.b), 1.0))
    };
    let side = if front { -1.0 } else { 1.0 };
    // Углы гекса, сплющенные как вся земля, с дальней или ближней стороны.
    let rim =
        [vec2(-0.50, 0.0), vec2(-0.44, 0.22 * side), vec2(0.0, 0.40 * side), vec2(0.44, 0.22 * side), vec2(0.50, 0.0)];
    let point = |t: f32| {
        let at = (t * 4.0).min(3.999);
        rim[at as usize].lerp(rim[at as usize + 1], at.fract())
    };
    let tall = 0.27;
    let lean = |k: i32| 0.07 * frail * ((k * 5 % 3) - 1) as f32;
    for (row, h) in [0.07, 0.14, 0.21].into_iter().enumerate() {
        for k in 0..8 {
            let (a, b) = (point(k as f32 / 8.0), point((k + 1) as f32 / 8.0));
            // Жердь идёт то перед колом, то за ним.
            let wave = |k: i32| 0.012 * if (k + row as i32) % 2 == 0 { 1.0 } else { -1.0 };
            let up = |k: i32| vec2(lean(k) * h / tall, h + wave(k));
            pen.limb(a + up(k), b + up(k + 1), 0.036, mix(if (k + row as i32) % 2 == 0 { 0.86 } else { 0.72 }));
        }
    }
    for k in (0..=8).step_by(2) {
        let foot = point(k as f32 / 8.0);
        pen.limb(foot, foot + vec2(lean(k), tall), 0.042, mix(1.0));
        if !cane {
            // На ветке остался сучок.
            let knot = foot + vec2(lean(k) * 0.8, 0.8 * tall);
            pen.limb(knot, knot + vec2(if k % 4 == 0 { 0.055 } else { -0.055 }, 0.050), 0.020, mix(0.9));
        }
        pen.dot(foot + vec2(lean(k), tall), 0.020, mix(1.2));
    }
}

/// Рыло для знака на доске: пятак и два клыка. Окраса нет, он у каждого мира свой.
pub fn badge(pen: &Pen, at: Vec2, angry: bool, look: Look) {
    let fur = coat(0.0).0;
    if angry {
        for x in [-0.045, -0.022, 0.0, 0.022, 0.045] {
            let root = at + vec2(x, 0.035);
            pen.limb(root, root + vec2(0.6 * x, 0.052), 0.014, look.paint(darker(fur, 0.6)));
        }
    } else {
        for x in [-0.044, 0.044] {
            pen.dot(at + vec2(x, 0.042), 0.020, look.paint(darker(fur, 0.7)));
        }
    }
    pen.oval(at, vec2(0.060, 0.055), look.paint(fur));
    for x in [-0.030, 0.030] {
        pen.limb(at + vec2(x, -0.034), at + vec2(1.25 * x, -0.008), 0.012, look.paint(TUSK));
        pen.dot(at + vec2(0.8 * x, 0.018), 0.009, look.paint(DARK));
    }
    pen.oval(at + vec2(0.0, -0.022), vec2(0.026, 0.019), look.paint(SNOUT));
    for x in [-0.010, 0.010] {
        pen.dot(at + vec2(x, -0.022), 0.005, look.paint(DARK));
    }
}

/// Куча гнили: видно, что за плоды, сколько их и как давно лежат.
pub fn heap(pen: &Pen, heap: &Heap, mould: f32, look: Look) {
    let spots = [(-0.16, 0.0), (0.02, -0.03), (0.19, 0.0), (-0.08, 0.10), (0.11, 0.10), (0.02, 0.19)];
    pen.oval(vec2(0.01, -0.03), vec2(0.30, 0.08), look.paint(darker(SOIL, 0.8)).with_alpha(0.9));
    let age = Age { brown: 1.0, mould: 0.3 + 0.7 * mould, dry: 0.25 * mould, ..Age::default() };
    for &(x, y) in spots.iter().take(heap.n as usize) {
        produce::aged(pen, vec2(x, y + 0.03), 0.095, heap.kind, age, look);
    }
    // Плесень затягивает всю кучу.
    if mould > 0.4 {
        for (x, y, r) in [(-0.13, 0.05, 0.05), (0.07, 0.03, 0.06), (0.17, 0.07, 0.04)] {
            pen.dot(vec2(x, y), r * mould, look.paint(FUZZ));
        }
    }
}

/// Угощение: горка плодов на листе.
pub fn bait(pen: &Pen, bait: &Bait, look: Look) {
    pen.oval(vec2(0.0, 0.0), vec2(0.25, 0.085), look.paint(darker(STEM, 0.75)));
    pen.limb(vec2(-0.22, -0.01), vec2(0.22, 0.015), 0.014, look.paint(darker(STEM, 1.25)));
    for &(x, y) in [(-0.10, 0.04), (0.10, 0.04), (0.0, 0.14)].iter().take(bait.n as usize) {
        produce::aged(pen, vec2(x, y + 0.02), 0.085, bait.fruit.kind, Age::of(bait.fruit.state), look);
    }
}

/// Сам роюн. Начало — у копыт, смотрит вправо.
pub fn draw(pen: &Pen, r: &Rooter, k: f32, trot: Trot, time: f32, look: Look) {
    let (fur, stripe) = coat(k);
    let (fur, dark, stripe) = (look.paint(fur), look.paint(darker(fur, 0.70)), look.paint(stripe));
    let salt = r.id as f32 * 1.7;
    if r.temper == Temper::Sleeps {
        // Лежит на боку калачиком, и щетина ходит от дыхания.
        let breath = 0.010 * (time * 1.6 + salt).sin();
        pen.limb(vec2(-0.10, 0.03), vec2(0.12, 0.02), 0.06, dark);
        pen.oval(vec2(-0.02, 0.15 + breath), vec2(0.33, 0.155 + breath), fur);
        pen.oval(vec2(-0.04, 0.18 + breath), vec2(0.23, 0.045), stripe);
        bristles(pen, vec2(-0.02, 0.15 + breath), vec2(0.33, 0.155), 0.05, dark);
        bald(pen, vec2(-0.02, 0.13 + breath), r.bald(), look);
        return head(pen, vec2(0.27, 0.10), (fur, dark, stripe), true, 0.0, look);
    }
    let angry = matches!(r.temper, Temper::Bristles | Temper::Charges);
    let fast = matches!(r.temper, Temper::Flees | Temper::Charges);
    let digs = r.temper == Temper::Roots;
    let basks = r.temper == Temper::Basks;
    let beat = trot.stride * if fast { 7.0 } else { 11.0 };
    let gait = if trot.moving { 1.0 } else { 0.0 };
    let hop = gait * if fast { 0.05 } else { 0.015 } * beat.sin().abs();
    // Грозя, скребёт передней ногой, а роя, ходит рылом вперёд и назад.
    let scrape = if r.temper == Temper::Bristles { 0.06 * (time * 9.0).sin().max(0.0) } else { 0.0 };
    let shove = if digs { 0.035 * (time * 5.0).sin() } else { 0.0 };
    // Подставив бок, приваливается к руке и покачивается.
    let sway = if basks { 0.012 * (time * 3.5 + salt).sin() } else { 0.0 };
    let up = vec2(shove + sway, hop);
    // Комья летят назад, за ним.
    if digs {
        let flies = (time * 2.5).fract();
        for (x, s) in [(0.10, 0.034), (0.20, 0.024), (0.02, 0.028)] {
            let at = vec2(0.44 - (0.35 + x) * flies, 0.04 + 1.1 * flies * (1.0 - flies) * (0.8 + x));
            pen.dot(at, s, look.paint(SOIL));
        }
    }
    for (n, (x, tone)) in [(-0.19, dark), (0.13, dark), (-0.25, fur), (0.19, fur)].into_iter().enumerate() {
        let phase = beat + [0.0, std::f32::consts::PI, std::f32::consts::PI, 0.0][n];
        let swing = gait * if fast { 0.12 } else { 0.06 } * phase.sin();
        let paw = if n == 3 { -scrape } else { 0.0 };
        let foot = vec2(x + swing + paw, 0.02 + 0.03 * gait * phase.cos().max(0.0));
        pen.limb(vec2(x, 0.20) + up, foot, 0.075, tone);
        pen.limb(foot, foot + vec2(0.02, 0.0), 0.05, look.paint(DARK));
    }
    pen.limb(vec2(-0.36, 0.33) + up, vec2(-0.43, 0.22 + if angry { 0.20 } else { 0.0 }) + up, 0.025, dark);
    // Роя и грозя, припадает на передние ноги: зад выше головы.
    let (rump, chest) = if digs || angry { (0.33, 0.27) } else { (0.31, 0.32) };
    pen.oval(vec2(-0.16, rump) + up, vec2(0.22, 0.17), fur);
    pen.oval(vec2(0.10, chest) + up, vec2(0.23, 0.18), fur);
    pen.oval(vec2(-0.03, 0.5 * (rump + chest) - 0.02) + up, vec2(0.26, 0.13), fur);
    let raised = if angry { 0.13 } else { 0.05 };
    bristles(pen, vec2(-0.03, 0.5 * (rump + chest)) + up, vec2(0.32, 0.18), raised, dark);
    pen.oval(vec2(-0.06, 0.5 * (rump + chest) + 0.03) + up, vec2(0.24, 0.045), stripe);
    bald(pen, vec2(-0.05, 0.5 * (rump + chest)) + up, r.bald(), look);
    let (face, tilt) = match r.temper {
        Temper::Roots => (vec2(0.34, 0.17 + 0.02 * (time * 10.0).sin()), -0.75),
        Temper::Bristles | Temper::Charges => (vec2(0.35, 0.21), -0.45),
        // Принюхивается: рыло ходит вверх-вниз.
        Temper::Basks => (vec2(0.33, 0.36), 0.28 + 0.05 * (time * 2.0).sin()),
        _ => (vec2(0.33, 0.33), if trot.moving { -0.15 } else { 0.12 * (time * 3.0 + salt).sin() }),
    };
    head(pen, face + up, (fur, dark, stripe), basks, tilt, look);
}

/// Проплешины: голая кожа с красным краем. Чем сильнее лишай, тем их больше и тем они шире.
fn bald(pen: &Pen, at: Vec2, much: f32, look: Look) {
    let spots = [(-0.10, -0.02, 0.075), (0.11, 0.00, 0.060), (0.01, -0.07, 0.045), (-0.21, 0.04, 0.045)];
    let size = 0.65 + 0.35 * much;
    for &(x, y, r) in spots.iter().take((much * 4.0).ceil() as usize) {
        let spot = at + vec2(x, y);
        pen.oval(spot, vec2(r, 0.80 * r) * size, look.paint(SORE));
        pen.oval(spot, vec2(0.68 * r, 0.50 * r) * size, look.paint(BARE));
    }
}

/// Щетина вдоль хребта: спокойная лежит назад, а злая стоит торчком.
fn bristles(pen: &Pen, at: Vec2, size: Vec2, tall: f32, c: Color) {
    for k in 0..9 {
        let turn = 0.55 + 2.1 * k as f32 / 8.0;
        let from = at + vec2(turn.cos() * size.x, turn.sin() * size.y) * 0.94;
        let back = vec2(-0.05, 0.0);
        let out = vec2(turn.cos() * 0.4, 1.0) * tall;
        pen.shape(&[from + vec2(-0.032, -0.01), from + vec2(0.032, -0.01), from + out + back], c);
    }
}

/// Голова: клином, с длинным рылом, клыком и ухом. `tilt` — насколько опущена.
fn head(pen: &Pen, at: Vec2, (fur, dark, stripe): (Color, Color, Color), asleep: bool, tilt: f32, look: Look) {
    let turn = |p: Vec2| at + Vec2::from_angle(tilt).rotate(p);
    pen.dot(at, 0.125, fur);
    pen.shape(
        &[turn(vec2(0.0, 0.115)), turn(vec2(0.24, 0.035)), turn(vec2(0.24, -0.055)), turn(vec2(0.0, -0.120))],
        fur,
    );
    pen.limb(turn(vec2(0.0, 0.06)), turn(vec2(0.16, 0.02)), 0.045, stripe);
    pen.shape(&[turn(vec2(-0.09, 0.07)), turn(vec2(0.02, 0.10)), turn(vec2(-0.09, 0.21))], dark);
    pen.limb(turn(vec2(0.245, 0.035)), turn(vec2(0.245, -0.045)), 0.055, look.paint(SNOUT));
    pen.dot(turn(vec2(0.262, 0.008)), 0.011, look.paint(DARK));
    pen.shape(&[turn(vec2(0.13, -0.075)), turn(vec2(0.18, -0.065)), turn(vec2(0.19, 0.030))], look.paint(TUSK));
    let eye = turn(vec2(0.055, 0.045));
    if asleep {
        pen.limb(eye - vec2(0.02, 0.0), eye + vec2(0.02, 0.0), 0.010, look.paint(DARK));
    } else {
        pen.dot(eye, 0.020, look.paint(DARK));
        pen.dot(eye + vec2(0.006, 0.007), 0.007, WHITE.with_alpha(0.85));
    }
}
