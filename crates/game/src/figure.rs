//! Человек крупным планом: лицо, волосы, каждая вещь и поза по занятию.

use crate::produce::Age;
use macroquad::color::hsl_to_rgb;
use macroquad::prelude::*;
use tlr_sim::custom::Way;
use tlr_sim::rhythm::{STEPS, Surface};
use tlr_sim::{
    Action, Aid, Ail, Cut, Garment, Item, Outburst, Pursuit, Remedy, Settler, Slots, Spell, Stain, Thing, Tool, Wear,
    strain,
};

use crate::pen::{LINE, Pen};
use crate::produce;
use crate::soil;
use crate::view::{Look, SPIRIT};

pub const INK: Color = Color::new(0.13, 0.09, 0.09, 1.0);

/// Как тело двигалось с прошлого кадра.
#[derive(Clone, Copy)]
pub struct Motion {
    pub facing: f32,
    /// Пройденный путь: от него качаются ноги.
    pub stride: f32,
    /// 0 — стоит, 1 — идёт.
    pub pace: f32,
    /// 0 — шагом, 1 — во весь дух.
    pub run: f32,
    /// 0 — сам себе хозяин, 1 — тень волочёт.
    pub haul: f32,
    pub rest: Rest,
}

/// На чём человек устроился.
#[derive(Clone, Copy, PartialEq)]
pub enum Rest {
    Nowhere,
    Bench,
    /// На земле у огня, рядом с теми, кто уже сидит.
    Ground,
    Bed,
}

/// Взрослый: в росте почти пять голов. Тело вытянуто вверх, а голова нарисована мельче.
const BODY: f32 = 1.2;
const SKULL: f32 = 0.70;
/// Где голова над телом, в мерках тела.
const NECK: f32 = 1.19;
/// Насколько ниже стоящего тот, кто сидит на лавке, и тот, кто сидит на земле, поджав ноги.
const SIT: f32 = 0.14;
const SQUAT: f32 = 0.42;

struct Face {
    skin: Color,
    hair: Color,
    cut: u64,
    eyes: Color,
}

fn face_of(s: &Settler) -> Face {
    let pick = |shift: u64, n: u64| (s.face >> shift) % n;
    let skins = [(0.98, 0.83, 0.70), (0.93, 0.74, 0.57), (0.80, 0.58, 0.42), (0.58, 0.39, 0.27)];
    let hairs = [(0.20, 0.13, 0.10), (0.42, 0.25, 0.13), (0.78, 0.55, 0.25), (0.68, 0.28, 0.13), (0.72, 0.70, 0.68)];
    let eyes = [(0.25, 0.40, 0.55), (0.30, 0.45, 0.25), (0.35, 0.22, 0.14)];
    let rgb = |(r, g, b)| Color::new(r, g, b, 1.0);
    Face {
        skin: rgb(skins[pick(3, 4) as usize]),
        hair: rgb(hairs[pick(17, 5) as usize]),
        // Соседи по номеру всегда причёсаны по-разному.
        cut: s.id as u64 % 5,
        eyes: rgb(eyes[pick(29, 3) as usize]),
    }
}

/// Цвет вещи; потёртая выцветает.
pub fn cloth(s: &Settler, kind: Wear) -> Option<Color> {
    s.wears(kind).map(tint)
}

/// Цвет вещи самой по себе: потёртая выцветает, мокрая темнеет на тон.
pub fn tint(g: &Garment) -> Color {
    let hue = g.dye as f32 / 251.0;
    let fresh = 0.45 + 0.55 * g.state;
    let c = match g.kind {
        // Мех теней тёмный, краска даёт ему только отлив.
        Wear::Cloak | Wear::Hat => hsl_to_rgb(hue, 0.22 * fresh, 0.27),
        Wear::Boots => hsl_to_rgb(0.10, 0.38 * fresh, 0.52),
        Wear::Shirt => hsl_to_rgb(hue, 0.48 * fresh, 0.46),
        Wear::Scarf => hsl_to_rgb((hue + 0.35).fract(), 0.62 * fresh, 0.50),
    };
    darker(c, 1.0 - 0.32 * g.wet)
}

/// Вода, что капает с мокрого.
pub const DRIP: Color = Color::new(0.42, 0.62, 0.86, 0.85);

/// Капли падают с подола одна за другой, пока вещь не подсохнет.
pub fn drips(pen: &Pen, hem: &[Vec2], wet: f32, t: f32, look: Look) {
    if wet < 0.15 {
        return;
    }
    for (k, &from) in hem.iter().enumerate() {
        let phase = (t * (0.9 + 0.5 * wet) + k as f32 * 0.37).fract();
        let at = from - vec2(0.0, phase * 0.40);
        pen.dot(at, 0.032 * (1.0 - 0.4 * phase), look.paint(DRIP).with_alpha(0.85 * (1.0 - phase)));
    }
}

/// Цвет одеяла: по нему видно, чья это постель.
pub fn blanket(owner: u32) -> Color {
    hsl_to_rgb((owner as f32 * 0.618 + 0.05).fract(), 0.42, 0.42)
}

pub fn darker(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

/// Перо для головы, посаженной сюда.
fn atop(pen: Pen, at: Vec2) -> Pen {
    Pen { at: pen.to_screen(at), scale: pen.scale * SKULL, stretch: 1.0, ..pen }
}

/// Насколько разошлись ноги.
fn step(motion: Motion) -> f32 {
    (motion.stride * 4.2).sin() * 0.17 * motion.pace
}

/// Бегущий весь подаётся вперёд и подпрыгивает: наклоняется и он, и всё, что на нём и в руках.
/// Схваченного тянут за спину: он заваливается назад и рвётся.
pub fn poise(pen: Pen, motion: Motion, t: f32) -> Pen {
    let bounce = (motion.stride * 4.2).cos().abs() * 0.09 * motion.run;
    let jerk = (t * 7.0).sin() * 0.05 + (t * 17.0).sin() * 0.02;
    let lean = 0.26 * motion.run - (HAULED + jerk) * motion.haul;
    Pen { at: pen.to_screen(vec2(0.0, bounce)), turn: pen.turn + lean * pen.flip, ..pen }
}

/// Поющие у огня покачиваются все вместе: в одну сторону и в такт, за два круга туда и обратно.
pub fn swaying(s: &Settler) -> f32 {
    let sings = s.work > 0 && matches!(s.plan.front(), Some(Action::Recall(_)));
    let round = s.work as f32 / (2 * tlr_sim::rhythm::BAR) as f32;
    if sings { SWAY * (round * std::f32::consts::TAU).sin() } else { 0.0 }
}

const SWAY: f32 = 0.07;

/// Насколько завален назад тот, кого волокут.
const HAULED: f32 = 0.42;

/// Нога схваченного: выставлена вперёд, пятка пашет землю. Ноги упираются по очереди.
fn brace(side: f32, t: f32) -> (Vec2, Vec2) {
    let push = (t * 8.0 + side * 1.4).sin() * 0.05;
    let x = 0.27 + side * 0.09 + push;
    // Тело повёрнуто, а пятка всё равно на земле.
    (vec2(x, 0.06 - HAULED * x), vec2(0.19 + side * 0.07 + 0.5 * push, 0.31 + 0.4 * push))
}

/// Нога бегущего: ступня и колено. Вперёд её несут согнутой, назад выпрямляют и захлёстывают пятку.
fn bound(motion: Motion, side: f32) -> (Vec2, Vec2) {
    let (sin, cos) = (motion.stride * 4.2 + if side < 0.0 { std::f32::consts::PI } else { 0.0 }).sin_cos();
    let foot = vec2(0.36 * sin - 0.04, 0.05 + 0.17 * cos.max(0.0) + 0.14 * (-sin).max(0.0));
    let knee = vec2(0.10 + 0.17 * sin, 0.31 + 0.08 * sin.max(0.0));
    (foot, knee)
}

/// Стучат, думают в одиночестве, коротают вечер, поют и рассказывают у огня и уснувшему и ждут, пока остынет
/// уголь, сидя. Опускаются, только дойдя до места.
fn seated(s: &Settler, motion: Motion) -> bool {
    let brooding = (s.work > 0
        && matches!(
            s.plan.front(),
            Some(
                Action::Brood
                    | Action::Linger
                    | Action::Lull(_)
                    | Action::Recall(_)
                    | Action::Tale(_)
                    | Action::Coax(_)
                    | Action::Scratch(_)
                    | Action::Nurse(_, Aid::Sit)
            )
        ))
        || s.watching()
        || s.pleading() == Some(Way::Circle);
    s.floored > 0
        || matches!(motion.rest, Rest::Bench | Rest::Ground)
        || s.drumming().is_some()
        || (brooding && motion.pace < 0.5)
}

/// Сидит ли прямо на земле: лавки под ним нет.
pub fn grounded(s: &Settler, motion: Motion) -> bool {
    seated(s, motion) && motion.rest != Rest::Bench
}

/// Насколько тело опущено, в мерках тела.
fn drop(s: &Settler, motion: Motion) -> f32 {
    match seated(s, motion) {
        _ if grounded(s, motion) => SQUAT,
        true => SIT,
        false => 0.0,
    }
}

/// То же в гексах: на столько ниже и голова, и огонь в руке.
pub fn sunk(s: &Settler, motion: Motion) -> f32 {
    if s.asleep() { 0.0 } else { drop(s, motion) * BODY }
}

/// Тень человека, которую кладёт огонь: `along` — вся её длина от ног до макушки, `side` — единица ширины.
/// Одна на всю фигуру: ноги шагают, плащ делает её шире, шапка длиннее.
pub fn cast(p: Vec2, along: Vec2, side: Vec2, s: &Settler, motion: Motion, c: Color) {
    let seated = seated(s, motion);
    let sits = drop(s, motion) * BODY / TALL;
    let at = |h: f32, x: f32| p + along * (h / TALL - sits).max(0.0) + side * x;
    let quad = |[a, b, c1, d]: [Vec2; 4]| {
        draw_triangle(a, b, c1, c);
        draw_triangle(a, c1, d, c);
    };
    let outline = outline(s.wears(Wear::Cloak).is_some(), s.wears(Wear::Hat).is_some());
    let (hem, wide) = outline[0];
    for sign in [-1.0, 1.0] {
        let foot = sign * (0.09 + if seated { 0.0 } else { step(motion).abs() * (1.0 + motion.run) });
        quad([at(0.0, foot - 0.06), at(0.0, foot + 0.06), at(hem, sign * wide.min(0.17)), at(hem, 0.0)]);
    }
    for pair in outline.windows(2) {
        let [(low, a), (high, b)] = [pair[0], pair[1]];
        quad([at(low, -a), at(low, a), at(high, b), at(high, -b)]);
    }
}

/// Рост человека без шапки.
pub const TALL: f32 = NECK * BODY + 0.25 * SKULL;

/// Очертание выше ног: высота и половина ширины.
fn outline(cloak: bool, hat: bool) -> Vec<(f32, f32)> {
    let body: &[(f32, f32)] =
        if cloak { &[(0.20, 0.33), (0.95, 0.24)] } else { &[(0.47, 0.20), (0.62, 0.24), (0.95, 0.24)] };
    let mut line: Vec<_> = body.iter().chain(&[(1.03, 0.06), (1.05, 0.06)]).map(|&(h, x)| (h * BODY, x)).collect();
    // Голова от подбородка; высота от её середины.
    let crown = if hat { [(0.18, 0.21), (0.36, 0.08)] } else { [(0.18, 0.15), (0.25, 0.05)] };
    let head = [(-0.21, 0.08), (-0.02, 0.205), (0.10, 0.20)];
    line.extend(head.into_iter().chain(crown).map(|(h, x)| (NECK * BODY + h * SKULL, x * SKULL)));
    line
}

/// Где у нарисованного голова: последней держится она.
const HEAD: Vec2 = vec2(0.04, NECK * BODY);
const PILLOW: Vec2 = vec2(-0.40, 0.19);

pub fn head(s: &Settler, motion: Motion) -> Vec2 {
    if s.asleep() { PILLOW } else { HEAD - vec2(0.0, sunk(s, motion)) }
}

/// Рисует человека в тушевом контуре и отдаёт перо, которым нарисована голова.
pub fn draw(pen: Pen, s: &Settler, look: Look, motion: Motion, time: f32) -> Pen {
    fill(pen.inked(look.paint(INK), LINE), s, look, motion, time);
    fill(pen, s, look, motion, time)
}

fn fill(pen: Pen, s: &Settler, look: Look, motion: Motion, time: f32) -> Pen {
    let t = clock(s, time);
    if s.asleep() {
        return draw_sleeping(pen, s, look, motion.rest == Rest::Bed, t);
    }
    let paint = |c| look.paint(c);
    let face = face_of(s);
    let skin = look.pure().paint(face.skin);
    let shirt = paint(cloth(s, Wear::Shirt).unwrap_or(Color::new(0.74, 0.69, 0.60, 1.0)));

    let step = step(motion);
    let breath = (t * 2.0).sin() * 0.008;
    let hop = (motion.stride * 4.2).cos().abs() * 0.04 * motion.pace;
    let dancing = matches!(s.doing(Slots::LEGS), Some(Action::Pastime(_) | Action::Talk(..)))
        && s.doing(Slots::LEGS).is_some_and(|a| matches!(a.verb(), "плясать" | "танцевать с"))
        || s.pleading() == Some(Way::Dance);
    let (hop, sway) = if dancing { ((t * 8.0).sin().abs() * 0.12, (t * 4.0).sin() * 0.06) } else { (hop, 0.0) };
    // Навеселе покачиваются.
    let sway = sway + if s.merry() { (t * 1.7).sin() * 0.0011 * s.tipsy.min(60.0) } else { 0.0 };
    let shiver = if s.chill > 60.0 || s.fear > 20 { (time * 50.0).sin() * 0.012 } else { 0.0 };
    let seated = seated(s, motion);
    let (drop, grounded) = (drop(s, motion), grounded(s, motion));
    let pen = Pen { stretch: BODY, ..pen };
    let pen = Pen { at: pen.to_screen(vec2(sway + shiver, hop - drop)), ..pen };

    // Плащ сзади всего, полы развеваются на ходу.
    let cloak = cloth(s, Wear::Cloak).map(paint);
    if let Some(c) = cloak {
        let flap = (t * 13.0).sin() * 0.04 * motion.run;
        let wave = (t * 2.5).sin() * 0.02 - 0.12 * motion.pace - 0.20 * motion.run;
        // На бегу полы летят следом.
        let lift = 0.16 * motion.run + flap;
        // У сидящего на земле плащ ложится вокруг.
        let hang = match seated {
            _ if grounded => 0.27,
            true => 0.22,
            false => 0.0,
        };
        let hem = [
            vec2(-0.17, 1.00),
            vec2(0.17, 1.00),
            vec2(0.33 + wave * 0.4, 0.22 + hang),
            vec2(0.10 + wave, 0.14 + hang),
            vec2(-0.12 + wave, 0.17 + hang + 0.5 * lift),
            vec2(-0.35 + wave, 0.22 + hang + lift),
        ];
        pen.shape(&hem, darker(c, 0.75));
    }

    // Ноги.
    let trousers = paint(Color::new(0.30, 0.26, 0.25, 1.0));
    let boots = cloth(s, Wear::Boots).map(paint);
    // Короб висит за спиной, поверх плаща, и плоды видны над краем.
    if s.basket.is_some() {
        let load = s.carry.and_then(|(item, n)| if let Item::Fruit(f) = item { Some((f, n)) } else { None });
        produce::basket(&pen.firm(vec2(-0.25, 0.78)), vec2(-0.25, 0.78), 0.17, load, look);
    }
    let standing = [(-1.0, -step), (1.0, step)];
    for &(side, swing) in standing.iter().filter(|_| !grounded) {
        let hip = vec2(side * 0.08, 0.54);
        let cloth = if side < 0.0 { darker(trousers, 0.85) } else { trousers };
        let foot = if seated {
            // Бедро вперёд, голень вниз.
            let knee = vec2(side * 0.05 + 0.27, 0.47);
            let foot = vec2(knee.x + 0.02, 0.05 + SIT);
            pen.limb(hip, knee, 0.135, cloth);
            pen.limb(knee, foot, 0.12, cloth);
            foot
        } else {
            let foot = vec2(side * 0.09 + swing, 0.05 + swing.max(0.0) * 0.35);
            let (fast, bent) = bound(motion, side);
            let (foot, knee) = (foot.lerp(fast, motion.run), hip.lerp(foot, 0.5).lerp(bent, motion.run));
            let (heel, stiff) = brace(side, t);
            let (foot, knee) = (foot.lerp(heel, motion.haul), knee.lerp(stiff, motion.haul));
            pen.limb(hip, knee, 0.13, cloth);
            pen.limb(knee, foot, 0.125, cloth);
            foot
        };
        let shoe = boots.unwrap_or(skin);
        pen.oval(foot + vec2(0.035, -0.01), vec2(0.095, 0.055), shoe);
        if let Some(b) = boots {
            pen.limb(foot + vec2(0.0, 0.10), foot + vec2(0.0, 0.03), 0.145, b);
            pen.limb(foot + vec2(-0.06, 0.13), foot + vec2(0.06, 0.13), 0.025, darker(b, 0.6));
        }
    }

    let hands = hands(s, motion, t);
    let sleeve = darker(shirt, 0.82);
    let palm = stained(s, skin, look);
    // Дальняя рука прячется за телом.
    // Сильного видно по плечам.
    let build = 1.0 + 0.75 * (s.might() - 1.0);
    arm(&pen, vec2(-0.17 * build, 0.93), hands.0, sleeve, palm, build);

    let chest = breath + 0.19 * build;
    let torso = [
        vec2(-chest, 0.95),
        vec2(-0.12 * build, 1.03),
        vec2(0.12 * build, 1.03),
        vec2(chest, 0.95),
        vec2(0.20, 0.47),
        vec2(-0.20, 0.47),
    ];
    // Шея.
    pen.limb(vec2(0.0, 1.00), vec2(0.015, NECK - 0.05), 0.11, darker(skin, 0.85));
    pen.shape(&torso, shirt);
    if cloth(s, Wear::Shirt).is_some() {
        // Вышивка по подолу и ворот.
        pen.limb(vec2(-0.17, 0.51), vec2(0.17, 0.51), 0.035, paint(Color::new(0.90, 0.82, 0.62, 1.0)));
        pen.limb(vec2(0.0, 1.0), vec2(0.0, 0.86), 0.025, darker(shirt, 0.65));
        if let Some(p) = s.wears(Wear::Shirt).and_then(|g| g.paint) {
            // Полоса узора на груди, выше пояса.
            produce::pattern(&pen, vec2(0.0, 0.755), (0.105, 0.042), &p, shirt, look);
        }
    }
    pen.limb(vec2(-0.18, 0.63), vec2(0.18, 0.63), 0.05, paint(Color::new(0.34, 0.21, 0.13, 1.0)));
    if let Some(c) = cloak {
        // Мех на плечах и застёжка.
        for k in -3..=3 {
            let x = k as f32 * 0.065;
            pen.dot(vec2(x, 0.985 - x.abs() * 0.22), 0.065, c);
        }
        pen.dot(vec2(0.0, 0.93), 0.03, paint(Color::new(0.85, 0.68, 0.30, 1.0)));
    }
    if let Some(c) = cloth(s, Wear::Scarf).map(paint) {
        pen.limb(vec2(-0.12, 1.03), vec2(0.12, 1.03), 0.10, c);
        let tail = vec2(-0.12 - 0.10 * motion.pace, 0.74 + 0.02 * (t * 3.0).sin());
        let tail = tail.lerp(vec2(-0.42, 0.98 + 0.05 * (t * 14.0).sin()), motion.run);
        pen.limb(vec2(-0.08, 1.0), tail, 0.075, darker(c, 0.85));
    }

    if s.basket.is_some() {
        pen.limb(vec2(-0.15, 0.97), vec2(0.14, 0.66), 0.035, paint(Color::new(0.42, 0.29, 0.18, 1.0)));
    }
    if let Some(charm) = s.charm {
        // Подвеска висит ниже гнилушки знахаря, чтобы видно было обе.
        let eye = vec2(0.02, if s.revered { 0.70 } else { 0.84 } + 0.005 * (t * 1.7).sin());
        let cord = paint(Color::new(0.24, 0.17, 0.12, 1.0));
        for side in [-0.10, 0.11] {
            pen.limb(vec2(side, 1.0), eye, 0.020, cord);
        }
        produce::pendant(&pen, eye, 0.055, charm.ore, look);
    }
    if s.revered {
        // Знахаря видно по гнилушке на шнурке: светится цветом духа.
        let cord = paint(Color::new(0.24, 0.17, 0.12, 1.0));
        let bead = vec2(0.02, 0.77 + 0.006 * (t * 2.0).sin());
        for side in [-0.11, 0.12] {
            pen.limb(vec2(side, 1.0), bead, 0.022, cord);
        }
        pen.dot(bead, 0.075, cord);
        pen.dot(bead, 0.052, SPIRIT);
    }
    if grounded {
        crossed(&pen, trousers, skin, boots);
    }
    produce::belt(&pen.firm(vec2(0.0, 0.60)), s, look);
    if s.heals {
        // Лекаря видно по сумке на поясе, а из неё торчит трава, в которую он верит.
        if let Some(h) = s.staple() {
            produce::herb(&pen, vec2(0.15, 0.56), 0.24, h, 0.0, look);
        }
        let hide = Color::new(0.62, 0.46, 0.28, 1.0);
        pen.oval(vec2(0.15, 0.52), vec2(0.085, 0.085), paint(hide));
        pen.limb(vec2(0.08, 0.57), vec2(0.22, 0.57), 0.035, paint(darker(hide, 0.75)));
    }
    held_behind(&pen, s, look);
    arm(&pen, vec2(0.17 * build, 0.93), hands.1, darker(shirt, 0.92), palm, build);
    if s.greasy() {
        // Жирные пальцы блестят.
        pen.dot(hands.1 + vec2(-0.018, 0.020), 0.014, look.paint(WHITE).with_alpha(0.85));
    }
    gash(&pen, vec2(0.17 * build, 0.93), hands.1, s, look, build);
    if s.ringed() {
        ring(&pen, hands.1, s, look);
    }
    held(&pen, s, look, hands.1, motion, t);
    // Вспоминая, склоняют голову.
    let grieving = s.work > 0 && matches!(s.plan.front(), Some(Action::Remember(_) | Action::Brood));
    let bowed = grieving
        || s.strain > strain::TROUBLED
        || matches!(s.plan.front(), Some(Action::Apologize(_) | Action::Break(Outburst::Cry | Outburst::Silence)));
    let (neck, bow) =
        if bowed { (vec2(0.06, NECK - 0.03), 0.30) } else { (vec2(0.02, NECK + breath), droop(s.mood())) };
    // Бегущий смотрит вперёд, а не под ноги.
    let bow = bow * (1.0 - motion.run) - 0.16 * motion.run;
    // Схваченный тянет голову туда, где свет.
    let bow = bow * (1.0 - motion.haul) + 0.30 * motion.haul;
    let head = Pen { turn: pen.turn + bow * pen.flip, ..atop(pen, neck) };
    draw_head(head, s, look, t);
    // Ладони у лица ложатся поверх него.
    let crying = s.work > 0 && s.plan.front() == Some(&Action::Break(Outburst::Cry));
    if crying {
        arm(&pen, vec2(-0.17 * build, 0.93), hands.0, sleeve, palm, build);
    }
    if crying || (s.work > 0 && s.doing(Slots::HEAD) == Some(Action::Peer)) {
        arm(&pen, vec2(0.17 * build, 0.93), hands.1, darker(shirt, 0.92), palm, build);
    }
    let soggy = tlr_sim::damp::soggy(s);
    drips(&pen, &[vec2(-0.16, 0.45), vec2(0.05, 0.45), vec2(0.18, 0.45)], soggy / 0.6, t, look);
    head
}

/// Цвет лица: больной животом бледен до зелени, а кто тает на глазах, тот сер.
fn complexion(s: &Settler, skin: Color) -> Color {
    let mix = |from: Color, to: [f32; 3], k: f32| {
        let part = |a: f32, b: f32| a + (b - a) * k;
        Color::new(part(from.r, to[0]), part(from.g, to[1]), part(from.b, to[2]), 1.0)
    };
    // Кто тает, у того кровь отлила от лица.
    let skin = if s.sapped.is_some() { mix(skin, [0.70, 0.70, 0.70], 0.4) } else { skin };
    if s.gut < tlr_sim::gut::GRIPE {
        return skin;
    }
    mix(skin, [0.66, 0.80, 0.50], 0.30 + 0.25 * s.gut / 100.0)
}

/// Голова отдельно от тела: она же на портрете. Начало координат в её центре.
pub fn draw_head(pen: Pen, s: &Settler, look: Look, t: f32) {
    let face = face_of(s);
    let (skin, hair) = (look.pure().paint(complexion(s, face.skin)), look.paint(face.hair));
    let ink = look.paint(INK);
    let mood = s.mood();

    // Волосы за головой.
    match face.cut {
        1 => pen.oval(vec2(-0.03, -0.08), vec2(0.25, 0.30), darker(hair, 0.8)),
        3 => {
            pen.limb(vec2(-0.18, 0.02), vec2(-0.30, -0.24), 0.11, darker(hair, 0.85));
            pen.dot(vec2(-0.25, -0.12), 0.045, look.paint(Color::new(0.80, 0.25, 0.22, 1.0)));
        }
        _ => {}
    }
    pen.oval(vec2(0.0, 0.0), vec2(0.205, 0.225), skin);
    pen.dot(vec2(-0.195, -0.02), 0.045, darker(skin, 0.9));

    // Еда не по вкусу кривит лицо, любимая его освещает.
    let sour = s.relish.map(|r| !r.likes);

    if s.sapped.is_some() {
        // Запавшие глаза.
        for x in EYES {
            pen.oval(vec2(x, EYE_LINE - 0.022), vec2(0.045, 0.040), darker(skin, 0.68));
        }
    }

    for x in EYES {
        let eye = vec2(x, EYE_LINE);
        if eyes_shut(s, t) {
            pen.limb(eye - vec2(0.028, 0.0), eye + vec2(0.028, 0.0), 0.018, ink);
        } else {
            // Глаз — тёмная точка; от испуга шире.
            pen.oval(eye, vec2(0.026, 0.032) * wide(s), ink);
        }
    }
    if s.gut >= tlr_sim::gut::GRIPE || s.wound.is_some_and(|w| w.sore()) {
        // На лбу испарина.
        pen.dot(vec2(0.15, 0.09), 0.018, look.pure().paint(DRIP));
    }
    pen.limb(vec2(0.075, -0.035), vec2(0.095, -0.062), 0.022, darker(skin, 0.70));
    if s.cold >= tlr_sim::cold::COUGH {
        // Простуженный: красный нос.
        let red = look.pure().paint(Color::new(0.90, 0.22, 0.20, 1.0)).with_alpha(0.6 + 0.4 * s.cold / 100.0);
        pen.dot(vec2(0.092, -0.058), 0.038, red);
    }
    // От хмеля и от жара горят щёки.
    let fever = s.wound.map_or(0.0, |w| w.fester);
    if s.merry() || fever > 0.0 {
        let heat = (s.tipsy / 60.0).max(if fever > 0.0 { 0.35 + fever / 100.0 } else { 0.0 }).min(0.75);
        let flush = look.pure().paint(Color::new(0.92, 0.30, 0.26, 1.0)).with_alpha(heat);
        pen.dot(vec2(0.145, -0.07), 0.045, flush);
        pen.dot(vec2(-0.09, -0.07), 0.045, flush);
        pen.dot(vec2(0.085, -0.045), 0.03, flush);
    }

    let talking = s.speech.is_some();
    let chewing = matches!(s.doing(Slots::HEAD), Some(Action::Eat(_)))
        || s.doing(Slots::HEAD).is_some_and(|a| a.verb() == "жевать");
    let mouth = vec2(0.06, -0.125);
    if face.cut == 4 {
        // Лысина и борода. Рот поверх неё, а губы светлее, иначе не видно, что человек говорит или поёт.
        pen.limb(vec2(-0.19, 0.02), vec2(-0.17, 0.10), 0.05, hair);
        let beard = [
            vec2(-0.17, -0.06),
            vec2(0.00, -0.15),
            vec2(0.12, -0.15),
            vec2(0.19, -0.07),
            vec2(0.14, -0.27),
            vec2(0.04, -0.33),
            vec2(-0.09, -0.26),
        ];
        pen.shape(&beard, hair);
        pen.oval(mouth, vec2(0.062, 0.046), darker(skin, 0.88));
    }
    // Поющий открывает рот на каждой ноте и молчит на вдохе.
    let note = s.singing().map(|v| v.note);
    if s.speech.is_some_and(|l| matches!(l.0, "А-а-а!" | "Помогите!" | "Да сколько можно!!")) {
        pen.oval(mouth, vec2(0.045, 0.055), ink);
    } else if note == Some(true) {
        pen.oval(mouth, vec2(0.036, 0.030 + 0.004 * (t * 34.0).sin()), ink);
    } else if ((talking && note.is_none()) || chewing) && sour != Some(true) {
        let open = (t * 11.0).sin().abs() * 0.03;
        pen.oval(mouth, vec2(0.042, 0.010 + open), ink);
    } else {
        // Короткая черта: настроение лишь чуть тянет её уголок.
        let corner = if sour == Some(true) { -0.022 } else { (mood - 50.0) / 50.0 * 0.014 };
        pen.limb(mouth - vec2(0.035, 0.0), mouth + vec2(0.035, corner), 0.020, ink);
    }

    if let Some(p) = s.paint {
        // Знак на виске: нос и щёки заняты болезнью и хмелем.
        produce::token(&pen, vec2(-0.118, -0.012), 0.040, &p, s.id, skin, look);
    }

    // Чёлка.
    let cap = [
        vec2(-0.215, 0.00),
        vec2(-0.205, 0.13),
        vec2(-0.12, 0.225),
        vec2(0.02, 0.25),
        vec2(0.14, 0.21),
        vec2(0.205, 0.10),
        vec2(0.10, 0.12),
        vec2(-0.08, 0.10),
    ];
    if face.cut != 4 {
        pen.shape(&cap, hair);
    }
    match face.cut {
        0 => {
            for (x, y) in [(-0.10, 0.24), (0.0, 0.27), (0.10, 0.23)] {
                pen.limb(vec2(x, y - 0.06), vec2(x + 0.04, y + 0.05), 0.06, hair);
            }
        }
        2 => pen.dot(vec2(-0.08, 0.30), 0.10, hair),
        _ => {}
    }
    if let Some(hat) = cloth(s, Wear::Hat).map(|c| look.paint(c)) {
        let crown = [
            vec2(-0.21, 0.10),
            vec2(-0.19, 0.25),
            vec2(-0.06, 0.36),
            vec2(0.08, 0.35),
            vec2(0.19, 0.24),
            vec2(0.21, 0.10),
        ];
        pen.shape(&crown, hat);
        // Меховая опушка.
        for k in 0..8 {
            pen.dot(vec2(-0.21 + k as f32 * 0.06, 0.115), 0.048, darker(hat, 1.7));
        }
    }
    // Брови поверх чёлки и шапки: по ним и видно, каково человеку.
    let (lift, frown) = Feeling::of(s).brows();
    for (x, inner) in EYES.into_iter().zip([1.0, -1.0]) {
        let brow = vec2(x, EYE_LINE + 0.062 + lift);
        pen.limb(brow - vec2(0.042 * inner, 0.0), brow + vec2(0.042 * inner, -frown), 0.024, darker(hair, 0.55));
    }
}

const EYES: [f32; 2] = [-0.015, 0.125];
const EYE_LINE: f32 = -0.010;

/// Чем хуже на душе, тем ниже опущена голова.
fn droop(mood: f32) -> f32 {
    0.20 * ((45.0 - mood) / 45.0).clamp(0.0, 1.0)
}

/// Что на лице. Говорят об этом брови, а не гримаса.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Feeling {
    Calm,
    Glad,
    Sad,
    Afraid,
    Angry,
}

impl Feeling {
    /// Сильное чувство заслоняет слабое.
    fn of(s: &Settler) -> Self {
        let front = s.plan.front().filter(|_| s.work > 0);
        let raging = matches!(front, Some(Action::Break(Outburst::Rage) | Action::Confront(_) | Action::Strike(_)));
        let mood = s.mood();
        match s.relish.map(|r| r.likes) {
            _ if raging => Self::Angry,
            _ if s.fear > 20 || matches!(front, Some(Action::Struggle)) => Self::Afraid,
            Some(likes) => [Self::Angry, Self::Glad][likes as usize],
            None if mood < 40.0 || s.strain > strain::TROUBLED => Self::Sad,
            None if mood > 75.0 => Self::Glad,
            None => Self::Calm,
        }
    }

    /// Насколько подняты брови и насколько сведены: больше нуля — внутренние концы опущены.
    fn brows(self) -> (f32, f32) {
        match self {
            Self::Calm => (0.0, 0.0),
            Self::Glad => (0.014, 0.004),
            Self::Sad => (-0.004, -0.034),
            Self::Afraid => (0.030, -0.022),
            Self::Angry => (0.0, 0.034),
        }
    }
}

fn eyes_shut(s: &Settler, t: f32) -> bool {
    let grieving = s.work > 0 && matches!(s.plan.front(), Some(Action::Remember(_)));
    let dreaming = matches!(s.spell, Some((Spell::Dream, _)));
    (t * 0.9).fract() > 0.96 || s.asleep() || dreaming || grieving
}

fn wide(s: &Settler) -> f32 {
    if s.fear > 20 || s.spell.is_some() || s.health < 40.0 { 1.3 } else { 1.0 }
}

/// Глаза того, кого стирает тьма: светлые, чтобы их было видно в черноте, и переживают лицо.
pub fn draw_eyes(pen: Pen, s: &Settler, look: Look, shown: f32, t: f32) {
    let paint = |c| look.paint(c).with_alpha(shown);
    for x in EYES {
        let eye = vec2(x, EYE_LINE);
        if eyes_shut(s, t) {
            pen.limb(eye - vec2(0.025, 0.0), eye + vec2(0.025, 0.0), 0.016, paint(INK));
        } else {
            pen.oval(eye, vec2(0.033, 0.042) * wide(s), paint(Color::new(0.97, 0.96, 0.93, 1.0)));
            pen.dot(eye + vec2(0.008, -0.002), 0.022, paint(face_of(s).eyes));
            pen.dot(eye + vec2(0.011, -0.002), 0.011, paint(INK));
        }
    }
}

/// Свой ход времени у каждого, чтобы не дышали и не моргали хором.
pub fn clock(s: &Settler, time: f32) -> f32 {
    time + s.id as f32 * 1.7
}

fn arm(pen: &Pen, shoulder: Vec2, hand: Vec2, sleeve: Color, skin: Color, build: f32) {
    // Локоть чуть отведён вниз и наружу.
    let elbow = (shoulder + hand) / 2.0 + vec2(shoulder.x.signum() * 0.05, -0.05);
    pen.limb(shoulder, elbow, 0.105 * build, sleeve);
    pen.limb(elbow, hand, 0.09 * build, sleeve);
    pen.dot(hand, 0.055, skin);
}

/// Кожа на кистях: сок и сажа красят её, пока их не смоют.
fn stained(s: &Settler, skin: Color, look: Look) -> Color {
    let Some((stain, _)) = s.stain else { return skin };
    look.paint(pigment(stain))
}

/// Цвет краски: сок, зелень, сажа.
pub fn pigment(stain: Stain) -> Color {
    match stain {
        Stain::Juice(hue) => darker(produce::hue(hue), 0.82),
        Stain::Sap => Color::new(0.30, 0.56, 0.20, 1.0),
        Stain::Soot => Color::new(0.13, 0.12, 0.14, 1.0),
    }
}

/// Рана на ближней руке: в прорехе рукава порез, вокруг воспалившейся кожа горит. От зажившей на кисти шрам.
fn gash(pen: &Pen, shoulder: Vec2, hand: Vec2, s: &Settler, look: Look, build: f32) {
    let paint = |r, g, b| look.pure().paint(Color::new(r, g, b, 1.0));
    let skin = face_of(s).skin;
    if s.scars > 0 {
        let pale = look.pure().paint(Color::new(0.5 + 0.5 * skin.r, 0.5 + 0.5 * skin.g, 0.5 + 0.5 * skin.b, 1.0));
        pen.limb(hand + vec2(-0.025, 0.025), hand + vec2(0.02, -0.03), 0.017, pale);
    }
    let Some(w) = s.wound else { return };
    let elbow = (shoulder + hand) / 2.0 + vec2(shoulder.x.signum() * 0.05, -0.05);
    let along = (hand - elbow).normalize_or_zero();
    let (mid, across) = (elbow.lerp(hand, 0.42), vec2(-along.y, along.x));
    let size = 0.05 + 0.04 * w.depth / 100.0;
    let around = if w.sore() { paint(0.88, 0.34, 0.30) } else { look.pure().paint(skin) };
    pen.limb(mid - along * size, mid + along * size, 0.10 * build, around);
    let (from, to) = (mid - along * size - across * 0.022, mid + along * size + across * 0.022);
    pen.limb(from, to, 0.036, paint(0.62, 0.08, 0.09));
    if w.sore() {
        pen.limb(from.lerp(to, 0.3), from.lerp(to, 0.7), 0.018, paint(0.92, 0.82, 0.48));
    } else if !w.clean() {
        for (k, side) in [(0.1, 0.030), (0.5, -0.034), (0.85, 0.026)] {
            pen.dot(from.lerp(to, k) + across * side, 0.013, paint(0.24, 0.17, 0.11));
        }
    }
}

/// Лишай на кисти: красное кольцо, а внутри него чистая кожа.
fn ring(pen: &Pen, hand: Vec2, s: &Settler, look: Look) {
    let at = hand + vec2(-0.006, 0.012);
    let size = 0.036 + 0.014 * s.ring / 100.0;
    pen.dot(at, size, look.pure().paint(Color::new(0.84, 0.16, 0.16, 1.0)));
    pen.dot(at, 0.52 * size, look.pure().paint(face_of(s).skin));
}

/// Ноги сидящего на земле: колени врозь, ступни накрест. Рисуются поверх подола.
fn crossed(pen: &Pen, trousers: Color, skin: Color, boots: Option<Color>) {
    for side in [-1.0, 1.0] {
        let cloth = if side < 0.0 { darker(trousers, 0.85) } else { trousers };
        let (knee, foot) = (vec2(side * 0.31, SQUAT + 0.11), vec2(side * -0.13, SQUAT + 0.045));
        pen.limb(vec2(side * 0.10, SQUAT + 0.10), knee, 0.13, cloth);
        pen.limb(knee, foot, 0.115, cloth);
        if let Some(b) = boots {
            pen.limb(foot.lerp(knee, 0.28), foot, 0.125, b);
        }
        pen.oval(foot - vec2(side * 0.03, 0.0), vec2(0.085, 0.05), boots.unwrap_or(skin));
    }
}

/// Насколько подняты руки: та, что бьёт глухо, и та, что звонко.
fn blows(s: &Settler) -> (f32, f32) {
    let Some((_, beats, _)) = s.drumming() else { return (0.5, 0.5) };
    let now = s.beat();
    let lift = |deep: bool| {
        let wait = (0..STEPS).find(|&d| beats.strikes(now + d) && beats.deep(now + d) == deep).unwrap_or(4);
        (wait as f32 / 2.0).min(1.0)
    };
    (lift(true), lift(false))
}

/// Где сейчас кисти: дальняя и ближняя.
fn hands(s: &Settler, motion: Motion, t: f32) -> (Vec2, Vec2) {
    let swing = (motion.stride * 4.2).sin() * 0.16 * motion.pace;
    let idle = match grounded(s, motion) {
        // Ладони на коленях.
        true => (vec2(-0.27, SQUAT + 0.17), vec2(0.27, SQUAT + 0.17)),
        false => {
            // На бегу локти согнуты, и руки ходят вразмах.
            let pump = (motion.stride * 4.2).sin();
            let far = vec2(0.04 + 0.27 * pump, 0.74 + 0.09 * pump);
            let near = vec2(0.10 - 0.27 * pump, 0.74 - 0.09 * pump);
            (vec2(-0.25 + swing, 0.52).lerp(far, motion.run), vec2(0.25 - swing, 0.52).lerp(near, motion.run))
        }
    };
    let torch = s.torch > 0;
    let working = s.work > 0;
    // Срыв и рассказ рук не занимают, но видно их по ним.
    let telling = Action::Tale(s.id);
    let broken = s.plan.front().copied().filter(|a| matches!(a, Action::Break(_)) || *a == telling);
    let pose = match s.doing(Slots::HANDS).or(broken) {
        Some(
            Action::Extract(_, Thing::Tree | Thing::Trunk | Thing::Log | Thing::Rock | Thing::Vein | Thing::Bamboo, _)
            | Action::Hew(_)
            | Action::Forge
            | Action::Press(..)
            | Action::Strike(_),
        ) if working => {
            let blow = (t * 9.0).sin();
            let y = 0.95 + 0.32 * blow;
            (vec2(0.22, y - 0.08), vec2(0.36, y))
        }
        Some(
            Action::Pick(..)
            | Action::Extract(..)
            | Action::PickUp(_)
            | Action::Lay(..)
            | Action::Sow(..)
            | Action::Till(_)
            | Action::Fence(..)
            | Action::Bait(_)
            | Action::Sink(_)
            | Action::Hoard(..)
            | Action::Line(_)
            | Action::Paint(_)
            | Action::Grease
            | Action::Unhoard(_)
            | Action::Cast(_)
            | Action::Dedicate(_)
            | Action::Draw(..),
        ) if working => {
            let reach = (t * 6.0).sin() * 0.10;
            (vec2(0.22 + reach, 0.45), vec2(0.34 - reach, 0.42))
        }
        Some(Action::Cook | Action::Boil) if working => {
            let (sin, cos) = (t * 4.0).sin_cos();
            (vec2(0.18, 0.62), vec2(0.38 + cos * 0.07, 0.74 + sin * 0.04))
        }
        // Плод держат у самого носа и чуть водят им.
        Some(Action::Sniff(_)) if working => (vec2(0.14, 0.70), SNIFFED - vec2(0.0, 0.07 - 0.012 * (t * 3.0).sin())),
        // Ладони ходят одна по другой.
        Some(Action::Rub(_)) if working => {
            let rub = (t * 8.0).sin() * 0.05;
            (vec2(0.17 + rub, 0.68), vec2(0.31 - rub, 0.72))
        }
        // Мнут с двух сторон.
        Some(Action::Mould | Action::Lamp) if working => {
            let press = (t * 5.0).sin() * 0.04;
            (vec2(0.10 + press, 0.64), vec2(0.36 - press, 0.66))
        }
        Some(Action::Harden | Action::Bake(_)) if working => {
            (vec2(0.20, 0.60), vec2(0.42, 0.58 + 0.03 * (t * 3.0).sin()))
        }
        Some(Action::Craft(..) | Action::Refit(..)) if working => {
            (vec2(0.30, 0.42), vec2(0.36, 0.72 + 0.22 * (t * 9.0).sin()))
        }
        Some(Action::Stuff(_)) if working => {
            let push = (t * 6.0).sin() * 0.08;
            (vec2(0.26, 0.42 + push), vec2(0.36, 0.42 - push))
        }
        Some(
            Action::Sew(_)
            | Action::Twist
            | Action::Ply
            | Action::Bend
            | Action::Bind
            | Action::Whittle
            | Action::Stretch
            | Action::Haft,
        ) if working => {
            let pull = (t * 5.0).sin().max(0.0);
            (vec2(0.08, 0.70), vec2(0.22 + pull * 0.16, 0.74 + pull * 0.18))
        }
        // Руки перед собой, как у всех, кто ходит во сне.
        Some(Action::Stray(Spell::Dream, _)) => {
            let grope = (t * 2.0).sin() * 0.04;
            (vec2(0.44, 0.92 + grope), vec2(0.50, 0.84 - grope))
        }
        // Тянется к тому, кто зовёт.
        Some(Action::Stray(Spell::Voice(_), _)) => (idle.0, vec2(0.48, 0.98 + (t * 2.5).sin() * 0.05)),
        // Тень тащат обеими руками, упираясь.
        Some(Action::Haul(_)) => {
            let jerk = (t * 7.0).sin() * 0.05;
            (vec2(0.40 + jerk, 0.78), vec2(0.48 + jerk, 0.88))
        }
        Some(Action::Seize(_)) if working => (vec2(0.42, 0.92), vec2(0.52, 1.00)),
        Some(Action::Struggle) => {
            // Обе руки тянутся к свету, хватая воздух то одной, то другой.
            let (a, b) = ((t * 9.0).sin(), (t * 9.0 + 2.6).sin());
            (vec2(0.36 + 0.09 * a, 0.90 + 0.05 * a), vec2(0.46 + 0.10 * b, 1.08 + 0.06 * b))
        }
        // Факел держат у самых губ и дуют.
        Some(Action::Fan) => (vec2(0.14, 0.84), vec2(0.24, 0.88 + (t * 5.0).sin() * 0.02)),
        Some(Action::Knock) if working => (vec2(0.24, 0.80), vec2(0.40, 0.86 + (t * 16.0).sin() * 0.10)),
        Some(Action::Rouse(_)) if working => (vec2(0.38, 0.84), vec2(0.46 + (t * 14.0).sin() * 0.04, 0.90)),
        Some(Action::Carve(..) | Action::Inscribe(_)) if working => {
            (vec2(0.28, 0.70), vec2(0.38, 0.80 + (t * 7.0).sin() * 0.05))
        }
        Some(Action::Remember(_)) if working => (vec2(0.02, 0.60), vec2(0.08, 0.58)),
        Some(Action::Scoop(..) | Action::Ladle) if working => {
            let dip = (t * 2.0).sin() * 0.06;
            (vec2(0.24, 0.40 + dip), vec2(0.36, 0.38 + dip))
        }
        Some(Action::Wash(_)) if working => {
            let rub = (t * 5.0).sin() * 0.05;
            (vec2(0.22 + rub, 0.52), vec2(0.34, 0.46))
        }
        Some(Action::Drink(_) | Action::Sip) if working => {
            let sip = (t * 2.2).sin().max(0.0);
            (vec2(0.20, 0.50 + 0.45 * sip), vec2(0.26, 0.48 + 0.47 * sip))
        }
        Some(Action::WarmUp) if working => {
            let rub = (t * 10.0).sin() * 0.03;
            (vec2(0.30, 0.72 + rub), vec2(0.36, 0.76 - rub))
        }
        // Лицо в ладонях.
        Some(Action::Break(Outburst::Cry)) if working => {
            let sob = (t * 7.0).sin() * 0.02;
            (vec2(0.06, 1.13 + sob), vec2(0.12, 1.14 + sob))
        }
        Some(Action::Break(Outburst::Rage)) if working => {
            let shake = (t * 13.0).sin() * 0.07;
            (vec2(-0.38, 1.12 + shake), vec2(0.38, 1.12 - shake))
        }
        Some(Action::Plead(way)) if working => match way {
            Way::Dance => {
                let wave = (t * 8.0).sin() * 0.15;
                (vec2(-0.40, 1.15 + wave), vec2(0.40, 1.15 - wave))
            }
            // Хлопают в лад.
            Way::Drum => {
                let gap = (t * 6.0).sin().abs() * 0.16;
                (vec2(0.20 - gap, 0.84), vec2(0.24 + gap, 0.84))
            }
            Way::Circle => idle,
            // Поют, подняв открытые ладони.
            _ => {
                let lift = (t * 1.6).sin() * 0.05;
                (vec2(-0.36, 1.12 + lift), vec2(0.38, 1.12 + lift))
            }
        },
        // Еду протягивают на вытянутых руках.
        Some(Action::Cull(..)) if working => {
            let pull = (t * 4.0).sin() * 0.05;
            (vec2(0.28, 0.40 + pull), vec2(0.38, 0.36 + pull))
        }
        // Траву держат на виду, чтобы разглядели.
        Some(Action::Show(..)) if working => (vec2(0.30, 0.74), vec2(0.42, 1.08 + (t * 2.0).sin() * 0.02)),
        // Поют над больным, подняв ладони.
        Some(Action::Cure(_, _, Remedy::Chant)) if working => {
            let lift = (t * 1.6).sin() * 0.05;
            (vec2(0.30, 0.98 + lift), vec2(0.46, 0.96 - lift))
        }
        Some(Action::Cure(_, Ail::Wound | Ail::Ring, _)) if working => {
            let press = (t * 2.5).sin() * 0.03;
            (vec2(0.30, 0.70 + press), vec2(0.40, 0.72))
        }
        // Себе траву несут ко рту, другому — протягивают.
        Some(Action::Cure(id, ..)) if working && id == s.id => {
            let chew = (t * 2.2).sin().max(0.0) * 0.10;
            (vec2(0.14, 0.66), vec2(0.24, 0.94 + chew))
        }
        Some(Action::Cure(..)) if working => (vec2(0.34, 0.78), vec2(0.46, 0.84)),
        // Кружку подносят к чужим губам и понемногу наклоняют.
        Some(Action::Nurse(_, Aid::Drink(_))) if working => {
            let tilt = (t * 1.8).sin().max(0.0) * 0.05;
            (vec2(0.36, 0.84 + tilt), vec2(0.48, 0.88 + tilt))
        }
        Some(Action::Nurse(_, Aid::Wash(_))) if working => {
            let rub = (t * 5.0).sin() * 0.05;
            (vec2(0.40 + rub, 0.62), vec2(0.48, 0.90))
        }
        // Сидит, протянув руку к больному.
        Some(Action::Nurse(_, Aid::Sit)) if working => (vec2(0.10, 0.56), vec2(0.46, 0.66 + 0.02 * (t * 1.2).sin())),
        // Ладонь у самой земли: зверёк мал.
        Some(Action::Coax(_)) if working => (vec2(0.12, 0.54), vec2(0.50, 0.52 + 0.01 * (t * 1.5).sin())),
        // Сидя рядом, водит ладонью по щетинистому боку.
        Some(Action::Scratch(_)) if working => {
            let rub = (t * 4.0).sin();
            (vec2(0.14, 0.58), vec2(0.50 + 0.06 * rub, 0.70 + 0.02 * (t * 8.0).sin()))
        }
        // Машет обеими руками.
        Some(Action::Shoo(_)) if working => {
            let wave = 0.13 * (t * 12.0).sin();
            (vec2(0.36, 0.92 + wave), vec2(0.44, 0.96 - wave))
        }
        Some(Action::Give(_) | Action::Bestow(_) | Action::Rig(_)) if working => (vec2(0.34, 0.80), vec2(0.46, 0.84)),
        // Рассказчик показывает руками: то обеими вширь, то одной вперёд.
        Some(Action::Tale(id)) if working && id == s.id => {
            let (wide, reach) = ((t * 1.7).sin(), (t * 2.6).sin().max(0.0));
            (vec2(-0.30 - 0.10 * wide, 0.78 + 0.16 * wide), vec2(0.36 + 0.10 * reach, 0.80 + 0.18 * reach))
        }
        Some(Action::Comfort(_)) if working => (vec2(0.38, 0.80), vec2(0.46, 0.90)),
        Some(Action::Apologize(_)) if working => (vec2(0.06, 0.66), vec2(0.12, 0.64)),
        Some(action @ (Action::Talk(..) | Action::Pastime(_) | Action::Confront(_) | Action::Persuade(..)))
            if working =>
        {
            match action.verb() {
                "обнимать" => (vec2(0.40, 0.80), vec2(0.45, 0.92)),
                "танцевать с" | "плясать" => {
                    let wave = (t * 8.0).sin() * 0.15;
                    (vec2(-0.40, 1.15 + wave), vec2(0.40, 1.15 - wave))
                }
                "высказать" => {
                    let shake = (t * 12.0).sin() * 0.08;
                    (vec2(-0.28, 0.62), vec2(0.42, 1.02 + shake))
                }
                "пить" | "чокаться с" => {
                    let sip = (t * 1.6).sin().max(0.0);
                    (vec2(0.12, 0.62), vec2(0.36 - 0.18 * sip, 0.72 + 0.36 * sip))
                }
                "строить" | "чертить" | "играть в камешки с" => {
                    let shift = (t * 3.0).sin() * 0.07;
                    (vec2(0.30, 0.66), vec2(0.42 + shift, 0.68))
                }
                "вырезать" => (vec2(0.14, 0.68), vec2(0.24 + (t * 7.0).sin() * 0.05, 0.74)),
                "смотреть на" => (vec2(-0.10, 0.56), vec2(0.12, 0.56)),
                _ => {
                    let wave = (t * 4.0).sin() * 0.10;
                    (vec2(-0.30, 0.74 - wave), vec2(0.36, 0.86 + wave))
                }
            }
        }
        Some(Action::Drum(_)) if working => {
            let (low, high) = blows(s);
            let up = drop(s, motion) - SIT;
            (vec2(0.20, 0.46 + up + 0.26 * high), vec2(0.36, 0.44 + up + 0.30 * low))
        }
        Some(Action::Quaff(_)) if working => {
            let sip = (t * 1.6).sin().max(0.0);
            (vec2(0.12, 0.62), vec2(0.36 - 0.18 * sip, 0.72 + 0.36 * sip))
        }
        // Ладонь козырьком.
        _ if working && s.doing(Slots::HEAD) == Some(Action::Peer) => (idle.0, vec2(0.15, 1.24)),
        _ if s.carry.is_some() => (vec2(0.10, 0.68), vec2(0.26, 0.66)),
        _ if matches!(s.doing(Slots::HEAD), Some(Action::Eat(_))) => {
            (idle.0, vec2(0.18, 0.95 + (t * 5.0).sin() * 0.07))
        }
        // Держится за живот.
        _ if s.gut >= tlr_sim::gut::GRIPE && s.carry.is_none() && motion.pace < 0.2 => {
            let ache = (t * 1.8).sin() * 0.012;
            (vec2(-0.02, 0.68 + ache), vec2(0.10, 0.64 + ache))
        }
        // Баюкает раненую руку.
        _ if s.wound.is_some_and(|w| w.sore() || w.depth > 25.0) && s.carry.is_none() && motion.pace < 0.2 => {
            let ache = (t * 1.8).sin() * 0.012;
            (vec2(0.13, 0.60 + ache), vec2(0.26, 0.66 + ache))
        }
        // Время от времени скребёт руку, на которой кольцо.
        _ if s.ringed() && motion.pace < 0.2 && (t + s.id as f32 * 1.9) % 5.0 < 2.2 => {
            let rub = (t * 16.0).sin() * 0.025;
            (vec2(0.17 + rub, 0.72), vec2(0.27, 0.66))
        }
        _ if motion.pace < 0.2 => match s.dabbling() {
            Some(Pursuit::Making) => (vec2(0.12, 0.66), vec2(0.24 + (t * 6.0).sin() * 0.05, 0.74)),
            Some(Pursuit::Wood) => (vec2(0.10, 0.60), vec2(0.30, 0.66 + 0.05 * (t * 4.0).sin())),
            Some(Pursuit::Forage) => (idle.0, vec2(0.20, 0.98 + 0.04 * (t * 1.5).sin())),
            Some(Pursuit::Cooking) => {
                let (sin, cos) = (t * 2.5).sin_cos();
                (vec2(0.06, 0.60), vec2(0.32 + cos * 0.05, 0.74 + sin * 0.03))
            }
            Some(Pursuit::Trials) => (vec2(0.14, 0.70), vec2(0.32, 1.04 + 0.03 * (t * 2.0).sin())),
            Some(Pursuit::Company) => (idle.0, vec2(0.40 + 0.08 * (t * 5.0).sin(), 1.22)),
            Some(Pursuit::Leisure) => (idle.0, vec2(0.30, 0.64 + 0.03 * (t * 4.0).sin())),
            Some(Pursuit::Records) => (vec2(0.16, 0.66), vec2(0.28 + 0.04 * (t * 5.0).sin(), 0.76)),
            Some(Pursuit::Roaming) => (idle.0, vec2(0.15, 1.24)),
            None => idle,
        },
        _ => idle,
    };
    // Факел держат на отлёте, даже если вторая рука занята.
    if torch && !matches!(s.doing(Slots::HANDS), Some(Action::Strike(_))) {
        (pose.0, TORCH_HAND + thrust(motion))
    } else {
        pose
    }
}

/// Ноша в охапке у груди; ближняя рука ложится поверх.
fn held_behind(pen: &Pen, s: &Settler, look: Look) {
    let pen = &pen.firm(vec2(0.20, 0.66));
    let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
    match s.carry {
        Some((Item::Wood(cut), n)) => produce::bundle(pen, cut, n, s, look),
        // Что нюхают и мнут, видно в пальцах, см. `held`.
        Some((Item::Fruit(_) | Item::Herb(_) | Item::Char, 1))
            if s.work > 0 && matches!(s.plan.front(), Some(Action::Sniff(_) | Action::Rub(_))) => {}
        // Зверьку плод протягивают на ладони, а остальное держат при себе.
        Some((Item::Fruit(f), _)) if s.work > 0 && matches!(s.plan.front(), Some(Action::Coax(_))) => {
            produce::fruit(pen, vec2(0.51, 0.59), 0.055, f.kind, look)
        }
        Some((Item::Fruit(f), n)) => {
            // Сунутый в огонь плод меняется на глазах.
            let trying = s.work > 0
                && matches!(s.goal, tlr_sim::Goal::Burn(_))
                && matches!(s.plan.front(), Some(Action::Put(..)));
            let age = if trying { Age::in_fire(s.work as f32 / 30.0) } else { Age::of(f.state) };
            produce::armful(pen, f, n, age, look)
        }
        Some((Item::Stew(kind), _)) => produce::bowl(pen, vec2(0.21, 0.74), 0.14, kind, look),
        Some((Item::Brew(kind), _)) => produce::cup(pen, vec2(0.21, 0.74), 0.10, kind, look),
        Some((Item::Water, _)) => {
            // Больному кружку протягивают.
            let given = s.work > 0 && matches!(s.plan.front(), Some(Action::Nurse(..)));
            let (at, size) = if given { (vec2(0.46, 0.92), 0.10) } else { (vec2(0.22, 0.72), 0.13) };
            produce::pail(pen, at, size, look)
        }
        Some((Item::Herb(h), _)) => {
            let given = s.work > 0
                && matches!(s.plan.front(), Some(Action::Cure(id, ..) | Action::Show(id, ..)) if *id != s.id);
            let at = if given { vec2(0.46, 0.84) } else { vec2(0.24, 0.72) };
            produce::herb(pen, at, 0.34, h, 0.0, look)
        }
        // Пучок держат за перевязку.
        Some((Item::Sheaf(h), _)) => {
            let at = match s.plan.front() {
                Some(Action::Show(..)) if s.work > 0 => vec2(0.45, 1.09),
                Some(Action::Cure(id, ..)) if s.work > 0 && *id != s.id => vec2(0.47, 0.86),
                Some(Action::Cure(..)) if s.work > 0 => vec2(0.25, 1.00),
                _ => vec2(0.24, 0.78),
            };
            produce::sheaf(pen, at, 0.32, h, 1.0, look)
        }
        Some((Item::Oil, _)) => produce::oil(pen, vec2(0.22, 0.72), 0.13, look),
        Some((Item::Lamp, _)) => produce::lamp(pen, vec2(0.22, 0.70), 0.13, look),
        Some((Item::Char, n)) => produce::char_lumps(pen, vec2(0.20, 0.68), 0.085, n.min(6), look),
        Some((Item::Fiber, _)) => {
            for k in 0..5 {
                let x = 0.08 + 0.05 * k as f32;
                pen.limb(vec2(0.18, 0.58), vec2(x - 0.04, 0.98), 0.03, paint(0.50, 0.66, 0.28));
            }
        }
        Some((Item::Cane, n)) => {
            for k in 0..n.min(6) {
                let (x, y) = (0.10 + 0.05 * (k % 3) as f32, 0.60 + 0.05 * (k / 3) as f32);
                produce::cane(pen, vec2(x - 0.10, y - 0.10), vec2(x + 0.10, y + 0.62), 0.045, 1.0, look);
            }
        }
        Some((Item::Cube(_), _)) => soil::stack(pen, vec2(0.20, 0.72), 0.12, &s.held_cubes(), look),
        Some((Item::Pelt, _)) => {
            pen.oval(vec2(0.18, 0.70), vec2(0.20, 0.11), paint(0.24, 0.20, 0.34));
            pen.oval(vec2(0.16, 0.74), vec2(0.15, 0.06), paint(0.34, 0.29, 0.46));
        }
        None => {}
    }
}

/// Чем занимают руки в свободную минуту: по этому видно, кто что любит.
fn trinket(pen: &Pen, pursuit: Pursuit, look: Look, hand: Vec2, t: f32) {
    let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
    let wood = paint(0.46, 0.30, 0.17);
    match pursuit {
        Pursuit::Making => {
            // Фигурка и стружка из-под скола.
            pen.limb(vec2(0.12, 0.64), vec2(0.12, 0.84), 0.07, paint(0.72, 0.54, 0.34));
            pen.dot(vec2(0.12, 0.87), 0.045, paint(0.72, 0.54, 0.34));
            pen.limb(hand, hand + vec2(-0.07, 0.05), 0.028, paint(0.72, 0.74, 0.82));
            let fall = (t * 1.2).fract();
            pen.dot(vec2(0.18, 0.66 - 0.5 * fall), 0.022, paint(0.86, 0.70, 0.46));
        }
        Pursuit::Wood => {
            let turn = Vec2::from_angle(t * 1.5) * 0.16;
            pen.limb(hand - turn, hand + turn, 0.075, wood);
            pen.dot(hand + turn, 0.038, paint(0.82, 0.64, 0.40));
        }
        Pursuit::Forage => {
            pen.limb(hand - vec2(0.02, 0.10), hand + vec2(0.0, 0.13), 0.022, paint(0.36, 0.58, 0.24));
            for x in [-0.045, 0.045] {
                pen.oval(hand + vec2(x, 0.08), vec2(0.045, 0.022), paint(0.46, 0.70, 0.30));
            }
        }
        Pursuit::Cooking => pen.limb(hand, hand + vec2(0.14, -0.26), 0.035, wood),
        Pursuit::Trials => produce::stone(&pen.firm(hand), hand + vec2(0.03, 0.06), 0.06, look),
        Pursuit::Leisure => {
            let up = (t * 1.1).fract();
            produce::stone(&pen.firm(hand), hand + vec2(0.0, 0.06 + 1.6 * up * (1.0 - up)), 0.042, look);
        }
        Pursuit::Records => {
            let strip = [vec2(0.04, 0.64), vec2(0.30, 0.64), vec2(0.28, 0.84), vec2(0.06, 0.84)];
            pen.shape(&strip, paint(0.78, 0.62, 0.42));
            for k in 0..3 {
                let x = 0.10 + 0.05 * k as f32;
                pen.limb(vec2(x, 0.70), vec2(x + 0.02, 0.78), 0.012, paint(0.30, 0.19, 0.12));
            }
            pen.limb(hand, hand + vec2(-0.05, 0.02), 0.022, paint(0.20, 0.18, 0.20));
        }
        Pursuit::Company | Pursuit::Roaming => {}
    }
}

/// Где держат то, что нюхают.
const SNIFFED: Vec2 = vec2(0.30, 1.13);
/// Кисть с огнём: она всегда поднята.
const TORCH_HAND: Vec2 = vec2(0.36, 0.92);
/// Где в этой руке держат лампу.
const HAND_LAMP: Vec2 = vec2(0.37, 1.01);

/// На бегу огонь выносят вперёд, чтобы пламя не било в лицо.
fn thrust(motion: Motion) -> Vec2 {
    vec2(0.17, 0.02) * motion.run
}

/// Откуда бьёт пламя факела или лампы в руке.
pub fn flame_at(lamp: bool, sunk: f32, motion: Motion) -> Vec2 {
    let tip = if lamp { HAND_LAMP + produce::wick() * 0.11 } else { vec2(0.42, 1.16) };
    let hand = TORCH_HAND + thrust(motion);
    tip + thrust(motion) + vec2(0.0, hand.y * (BODY - 1.0) - sunk)
}

/// Инструмент по делу: его видно в ближней руке.
fn held(pen: &Pen, s: &Settler, look: Look, hand: Vec2, motion: Motion, t: f32) {
    let wood = look.paint(Color::new(0.46, 0.30, 0.17, 1.0));
    let flint = look.paint(Color::new(0.58, 0.58, 0.64, 1.0));
    // То, что в самой кисти, не вытягивается вместе с телом.
    let grip = &pen.firm(hand);
    let fanning = matches!(s.plan.front(), Some(Action::Fan));
    if s.foxfire > 0 && !s.asleep() {
        produce::foxfire(pen, vec2(0.02, 0.72), 0.10, (s.foxfire as f32 / 600.0).min(1.0), look);
    }
    match s.lamp {
        Some(_) if s.torch > 0 => produce::lamp(grip, HAND_LAMP + thrust(motion), 0.11, look),
        Some(_) if fanning => {
            produce::lamp(grip, hand + vec2(0.0, 0.07), 0.11, look);
            let tip = hand + vec2(0.0, 0.07) + produce::wick() * 0.11;
            grip.dot(tip, 0.025 + 0.010 * (t * 5.0).sin(), Color::new(1.0, 0.42 + 0.25 * (t * 5.0).sin(), 0.12, 1.0));
        }
        // Погасшая висит на поясе.
        Some(_) => produce::lamp(&pen.firm(vec2(-0.16, 0.50)), vec2(-0.16, 0.42), 0.08, look),
        None if s.torch > 0 => grip.limb(hand - vec2(0.02, 0.08), hand + vec2(0.05, 0.26), 0.05, wood),
        None => {}
    }
    if fanning && s.lamp.is_none() {
        // Огонёк на конце то ярче, то тише.
        let tip = hand + vec2(0.07, 0.24);
        grip.limb(hand - vec2(0.02, 0.08), tip, 0.05, wood);
        grip.dot(tip, 0.045 + 0.015 * (t * 5.0).sin(), Color::new(1.0, 0.42 + 0.25 * (t * 5.0).sin(), 0.12, 1.0));
    }
    if let Some(p) = s.dabbling().filter(|_| motion.pace < 0.2) {
        return trinket(pen, p, look, hand, t);
    }
    if s.work == 0 {
        return;
    }
    match s.doing(Slots::HANDS) {
        // То, по чему стучат, лежит на земле перед стучащим, как бы низко он ни сидел.
        Some(Action::Drum(surface)) if s.work > 0 => {
            let pen = &Pen { at: pen.to_screen(vec2(0.0, drop(s, motion) - SIT)), ..*pen };
            match surface {
                Surface::Log => {
                    let ends = (vec2(0.08, 0.30), vec2(0.56, 0.30));
                    produce::timber(pen, ends, 0.22, Cut::Log, Color::new(0.45, 0.30, 0.19, 1.0), look);
                }
                // Горшок и барабан те самые, от костра: их рисует мир.
                Surface::Pot | Surface::Drum => {}
                Surface::Cane => {
                    for k in 0..3 {
                        let y = 0.25 + 0.06 * k as f32;
                        produce::cane(pen, vec2(0.06 + 0.03 * k as f32, y), vec2(0.54, y), 0.08, 1.0, look);
                    }
                }
                Surface::Stone => {
                    for (x, y, r) in [(0.18, 0.28, 0.11), (0.42, 0.28, 0.13)] {
                        pen.oval(vec2(x, y), vec2(1.0, 0.8) * r, look.paint(Color::new(0.42, 0.40, 0.43, 1.0)));
                        pen.oval(
                            vec2(x - 0.02, y + 0.03),
                            vec2(0.7, 0.5) * r,
                            look.paint(Color::new(0.56, 0.54, 0.57, 1.0)),
                        );
                    }
                }
            }
        }
        Some(Action::Sniff(f)) => {
            let at = SNIFFED + vec2(0.0, 0.012 * (t * 3.0).sin());
            let r = produce::radius(f.size).min(0.10);
            produce::aged(grip, at, r, f.kind, Age::of(f.state), look);
            // Запах тянется к носу завитками.
            let wisp = look.paint(Color::new(0.93, 0.90, 0.78, 1.0));
            for k in 0..3 {
                let rise = (t * 0.7 + k as f32 / 3.0).fract();
                let p = at + vec2(0.06 - 0.10 * rise, r + 0.02 + 0.16 * rise);
                let bend = vec2(0.018 * (t * 4.0 + k as f32 * 2.0).sin(), 0.030);
                pen.limb(p - bend, p + bend, 0.014, wisp.with_alpha(0.75 * (1.0 - rise)));
            }
        }
        Some(Action::Rub(item)) => {
            let (at, c) = match item {
                Item::Fruit(f) => (vec2(0.24, 0.72), produce::hue(f.kind.hue)),
                Item::Herb(_) => (vec2(0.24, 0.72), Color::new(0.36, 0.62, 0.24, 1.0)),
                _ => (vec2(0.24, 0.72), Color::new(0.14, 0.13, 0.15, 1.0)),
            };
            let c = look.paint(c);
            pen.oval(at, vec2(0.060, 0.042 + 0.008 * (t * 8.0).sin()), c);
            for k in 0..2 {
                let fall = (t * 1.3 + k as f32 / 2.0).fract();
                pen.oval(at + vec2(0.05 * k as f32 - 0.02, -0.05 - 0.34 * fall), vec2(0.014, 0.022), darker(c, 0.9));
            }
        }
        Some(Action::Sip) => {
            let sip = (t * 2.2).sin().max(0.0);
            produce::pail(grip, vec2(0.36 - 0.12 * sip, 0.60 + 0.45 * sip), 0.075, look);
        }
        Some(Action::Nurse(_, Aid::Wash(_))) => {
            // Вода стекает с чужой руки, что держат перед собой.
            for k in 0..3 {
                let fall = (t * 1.6 + k as f32 / 3.0).fract();
                let at = vec2(0.42 + 0.05 * k as f32, 0.56 - 0.42 * fall);
                pen.oval(at, vec2(0.014, 0.024), look.pure().paint(DRIP));
            }
        }
        Some(Action::Wash(_)) => {
            // Вода стекает с руки.
            for k in 0..3 {
                let fall = (t * 1.6 + k as f32 / 3.0).fract();
                let at = vec2(0.24 + 0.05 * k as f32, 0.44 - 0.36 * fall);
                pen.oval(at, vec2(0.014, 0.024), look.pure().paint(DRIP));
            }
        }
        Some(Action::Quaff(kind)) => {
            let sip = (t * 1.6).sin().max(0.0);
            produce::cup(grip, vec2(0.38 - 0.18 * sip, 0.78 + 0.36 * sip), 0.075, kind, look);
        }
        Some(a @ (Action::Extract(..) | Action::Hew(_) | Action::Forge | Action::Press(..) | Action::Strike(_))) => {
            let tool = match a {
                // Клин уже в бревне, а в руке камень.
                Action::Extract(Tool::Wedge, ..) => {
                    produce::wedge(
                        &pen.firm(vec2(0.42, 0.40)),
                        vec2(0.42, 0.40),
                        vec2(0.15, -1.0),
                        0.15,
                        s.wedge_wear,
                        look,
                    );
                    Tool::Stone
                }
                Action::Extract(tool, ..) => tool,
                Action::Hew(_) => Tool::Adze,
                Action::Forge | Action::Press(..) => Tool::Stone,
                // Бьют тем, что под рукой.
                _ => [Tool::Axe, Tool::Stone, Tool::Stick].into_iter().find(|&t| s.wields(t)).unwrap_or(Tool::Hand),
            };
            let swing = Vec2::from_angle(0.5 + (t * 9.0).sin() * 0.8);
            if let Some(ore) = s.adze.filter(|_| tool == Tool::Adze) {
                produce::adze(grip, hand - swing * 0.10, swing, 1.0, ore, s.adze_wear, look);
            }
            produce::tool(grip, hand, swing, tool, s.axe_wear, look);
        }
        Some(Action::Knock) => {
            // Колотушка: дощечка в одной руке, било в другой.
            let board = [vec2(0.20, 0.96), vec2(0.30, 0.98), vec2(0.32, 0.70), vec2(0.22, 0.68)];
            pen.shape(&board, look.paint(Color::new(0.66, 0.46, 0.27, 1.0)));
            pen.limb(hand, hand + vec2(-0.08, 0.10), 0.04, wood);
            pen.dot(hand + vec2(-0.08, 0.10), 0.055, wood);
        }
        // Мокрое волокно капает на колени.
        Some(Action::Ply) => {
            let cord = look.paint(Color::new(0.62, 0.55, 0.30, 1.0));
            pen.limb(vec2(0.10, 0.70), hand, 0.035, cord);
            pen.limb(vec2(0.10, 0.70), vec2(0.13, 0.54), 0.05, cord);
            drips(pen, &[vec2(0.13, 0.52), vec2(0.20, 0.66)], 0.8, t, look);
        }
        // Кору сводят в кольцо: один край в левой руке, другой в правой.
        Some(Action::Bend) => {
            let bark = look.paint(Color::new(0.42, 0.30, 0.20, 1.0));
            let ring = [vec2(0.08, 0.72), vec2(0.09, 0.60), vec2(0.19, 0.54), vec2(0.28, 0.61), hand];
            for (width, c, up) in [(0.10, bark, 0.0), (0.04, look.paint(produce::PITH), 0.025)] {
                for pair in ring.windows(2) {
                    pen.limb(pair[0] + vec2(0.0, up), pair[1] + vec2(0.0, up), width, c);
                }
            }
        }
        Some(Action::Twist) => {
            pen.limb(vec2(0.10, 0.70), hand, 0.035, look.paint(Color::new(0.80, 0.70, 0.42, 1.0)));
        }
        Some(Action::Bind) => {
            produce::axe(&pen.firm(vec2(0.10, 0.62)), vec2(0.10, 0.62), vec2(0.45, 0.89), 0.8, 0.0, look)
        }
        Some(Action::Whittle) => {
            produce::wedge(&pen.firm(vec2(0.14, 0.72)), vec2(0.14, 0.72), vec2(0.9, 0.4), 0.15, 0.0, look);
            produce::flake(grip, hand, vec2(-0.6, -0.8), 0.07, look);
        }
        Some(Action::Haft) => {
            if let Some(ore) = s.blade {
                produce::adze(&pen.firm(vec2(0.10, 0.62)), vec2(0.10, 0.62), vec2(0.45, 0.89), 0.8, ore, 0.0, look);
            }
        }
        Some(Action::Carve(..) | Action::Inscribe(_)) => pen.limb(hand, hand + vec2(0.11, 0.05), 0.028, flint),
        // Горшок в огне двигают палкой.
        Some(Action::Harden | Action::Bake(_)) => pen.limb(hand, hand + vec2(0.26, -0.22), 0.035, wood),
        Some(Action::Cook | Action::Boil) => pen.limb(hand, hand + vec2(0.16, -0.26), 0.035, wood),
        Some(Action::Craft(..) | Action::Refit(..)) => {
            // Камнем, как молотком.
            let head = hand + vec2(0.20, 0.05);
            pen.limb(hand - vec2(0.05, 0.01), head, 0.04, wood);
            pen.limb(head + vec2(-0.02, 0.08), head + vec2(0.02, -0.08), 0.08, flint);
        }
        Some(a @ (Action::Pastime(_) | Action::Talk(..))) if matches!(a.verb(), "пить" | "чокаться с") => {
            let mug = [vec2(-0.05, 0.07), vec2(0.07, 0.07), vec2(0.06, -0.06), vec2(-0.04, -0.06)];
            pen.shape(&mug.map(|p| hand + vec2(0.03, 0.0) + p), look.paint(Color::new(0.62, 0.40, 0.24, 1.0)));
        }
        Some(Action::Sew(_)) => {
            let patch = [vec2(0.0, 0.72), vec2(0.17, 0.75), vec2(0.15, 0.52), vec2(-0.02, 0.50)];
            pen.shape(&patch, look.paint(Color::new(0.70, 0.62, 0.45, 1.0)));
            pen.limb(vec2(0.12, 0.70), hand, 0.012, look.paint(WHITE));
        }
        Some(Action::Pastime(_)) if s.doing(Slots::HANDS).is_some_and(|a| a.verb() == "вырезать") => {
            pen.limb(vec2(0.14, 0.66), vec2(0.14, 0.82), 0.07, wood);
            pen.limb(hand, hand + vec2(-0.07, 0.05), 0.025, flint);
        }
        _ => {}
    }
}

fn draw_sleeping(pen: Pen, s: &Settler, look: Look, in_bed: bool, t: f32) -> Pen {
    // В постели спят под своим одеялом, на земле — под плащом или дерюгой.
    let rough = || cloth(s, Wear::Cloak).unwrap_or(Color::new(0.50, 0.42, 0.33, 1.0));
    let blanket = look.paint(if in_bed { blanket(s.id) } else { rough() });
    let breath = (t * 1.4).sin() * 0.015;
    if !in_bed {
        pen.oval(vec2(0.0, 0.05), vec2(0.66, 0.12), look.paint(Color::new(0.45, 0.38, 0.22, 1.0)));
    }
    let lying = Pen { turn: -0.45 * pen.flip, ..atop(pen, PILLOW) };
    draw_head(lying, s, look, t);
    let cover = [
        vec2(-0.26, 0.06),
        vec2(-0.22, 0.28 + breath),
        vec2(0.02, 0.36 + breath),
        vec2(0.38, 0.28),
        vec2(0.62, 0.20),
        vec2(0.66, 0.05),
    ];
    pen.shape(&cover, blanket);
    pen.limb(vec2(-0.22, 0.26 + breath), vec2(-0.25, 0.08), 0.05, darker(blanket, 1.3));
    lying
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clothes_show_in_the_shadow() {
        let widest = |line: &[(f32, f32)]| line.iter().map(|l| l.1).fold(0.0, f32::max);
        let top = |line: &[(f32, f32)]| line.last().unwrap().0;
        let (bare, cloak, hat) = (outline(false, false), outline(true, false), outline(false, true));
        assert!(widest(&cloak) > widest(&bare) && top(&hat) > top(&bare));
        assert!((bare.last().unwrap().0 - TALL).abs() < 1e-4, "тень ростом с человека");
        assert!([bare, cloak, hat].iter().all(|l| l.is_sorted_by(|a, b| a.0 < b.0)), "части не ложатся внахлёст");
    }

    #[test]
    fn those_who_gather_sit_down_once_they_arrive() {
        let mut s = tlr_sim::World::new(1).settlers()[0].clone();
        let still = Motion { facing: 1.0, stride: 0.0, pace: 0.0, run: 0.0, haul: 0.0, rest: Rest::Nowhere };
        let walking = Motion { pace: 1.0, ..still };
        (s.plan, s.work) = ([Action::Linger].into(), 0);
        assert!(!grounded(&s, still), "ещё не сел");
        s.work = 1;
        assert!(grounded(&s, still) && !grounded(&s, walking));
        assert!(!grounded(&s, Motion { rest: Rest::Bench, ..still }), "на лавке не садятся на землю");
        s.plan.clear();
        assert!(grounded(&s, Motion { rest: Rest::Ground, ..still }), "подсел");
    }

    #[test]
    fn a_grown_up_is_about_five_heads_tall() {
        let head = 0.45 * SKULL;
        assert!((4.6..5.4).contains(&(TALL / head)), "{}", TALL / head);
        const { assert!((NECK - 1.03) * BODY > 0.225 * SKULL, "подбородок не утонул в плечах") };
    }

    #[test]
    fn brows_tell_feelings_apart() {
        let all = [Feeling::Calm, Feeling::Glad, Feeling::Sad, Feeling::Afraid, Feeling::Angry];
        for (k, a) in all.iter().enumerate() {
            for b in &all[k + 1..] {
                let ((lift, frown), (lift2, frown2)) = (a.brows(), b.brows());
                assert!((lift - lift2).abs() + (frown - frown2).abs() > 0.012, "{a:?} и {b:?} не различить");
            }
        }
        assert!(Feeling::Angry.brows().1 > 0.0 && Feeling::Sad.brows().1 < 0.0);
        assert!(droop(10.0) > droop(30.0) && droop(60.0) == 0.0);
    }
}
