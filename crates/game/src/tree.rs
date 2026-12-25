//! Деревья, кусты и скалы. Тень строится из той же формы, что и сама крона, поэтому ель кладёт тень ели,
//! а голый ствол — тень ствола. Светлая сторона всегда та, что повёрнута к огню.

use crate::figure::darker;
use crate::pen::{FINE, Pen, sides};
use crate::produce;
use crate::view::Look;
use macroquad::prelude::*;
use tlr_sim::Tile;
use tlr_sim::wood::{Bark, Crown};

/// Ярус ели: на какой высоте низ, полуширина низа и высота яруса. Всё в долях роста дерева.
const TIERS: [(f32, f32); 3] = [(0.25, 0.56), (0.63, 0.43), (1.01, 0.30)];
const TIER: f32 = 0.68;
/// Клубы круглой кроны: место и радиус. Первым остаётся верхний.
const PUFFS: [(f32, f32, f32); 3] = [(0.02, 1.06, 0.42), (0.26, 0.70, 0.36), (-0.26, 0.74, 0.36)];
const TRUNK: f32 = 0.075;
/// Сучья голого ствола: сторона и высота.
const BOUGHS: [(f32, f32); 3] = [(1.0, 0.45), (-1.0, 0.65), (1.0, 0.88)];
/// Во сколько раз тень на земле короче самого дерева, когда огонь кладёт её в один рост.
const LAID: f32 = 0.68;
/// Сколько зубцов хвои по низу яруса.
const TEETH: usize = 6;

/// Насколько густа крона: 3 — полная, 0 — голый ствол.
pub fn lush(tile: &Tile) -> usize {
    if tile.crop.is_some() { 3 } else { tile.sticks.div_ceil(3).min(3) as usize }
}

fn trunk_top(lush: usize) -> f32 {
    if lush == 3 { 0.55 } else { 1.15 }
}

fn tiers(lush: usize) -> impl Iterator<Item = (f32, f32)> {
    TIERS.into_iter().skip(3 - lush)
}

/// Полоса силуэта: высота и края слева и справа.
type Row = (f32, f32, f32);

/// Силуэт дерева снизу вверх.
pub fn outline(crown: Crown, lush: usize) -> Vec<Row> {
    let top = trunk_top(lush);
    let trunk = |y: f32| if y <= top { TRUNK } else { 0.0 };
    let mut rows = vec![(0.0, -TRUNK, TRUNK)];
    match crown {
        _ if lush == 0 => {}
        Crown::Sharp => {
            let wide = |y: f32| {
                let at = tiers(lush).filter(|t| (t.0..=t.0 + TIER).contains(&y));
                at.map(|(base, half)| half * (1.0 - (y - base) / TIER)).fold(trunk(y), f32::max)
            };
            // Под каждым ярусом силуэт обрывается уступом: по нему ель и узнают.
            for (base, _) in tiers(lush) {
                rows.extend([base - 0.001, base].map(|y| (y, -wide(y), wide(y))));
            }
            rows.push((TIERS[2].0 + TIER, 0.0, 0.0));
        }
        Crown::Round => {
            let puffs = &PUFFS[..lush];
            let low = puffs.iter().map(|p| p.1 - p.2).fold(f32::MAX, f32::min);
            let high = puffs.iter().map(|p| p.1 + p.2).fold(0.0, f32::max);
            for k in 0..=16 {
                // У краёв круг сужается быстро, поэтому там полосы чаще.
                let y = low + (high - low) * (0.5 - 0.5 * (k as f32 / 16.0 * std::f32::consts::PI).cos());
                let (mut left, mut right) = (-trunk(y), trunk(y));
                for &(x, at, r) in puffs {
                    let half = (r * r - (y - at) * (y - at)).max(0.0).sqrt();
                    if half > 0.0 {
                        (left, right) = (left.min(x - half), right.max(x + half));
                    }
                }
                rows.push((y, left, right));
            }
        }
    }
    if rows.len() == 1 {
        rows.push((top, -TRUNK * 0.7, TRUNK * 0.7));
    }
    rows
}

/// Кладёт силуэт на землю: `along` — куда и насколько длинно ложится один рост, `side` — поперёк.
/// У ног край тени резкий, а чем дальше, тем он мягче и бледнее.
pub fn lay(p: Vec2, along: Vec2, side: Vec2, rows: &[Row], dark: f32) {
    let top = rows.last().map_or(1.0, |r| r.0).max(0.01);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for &(y, left, right) in rows {
        let far = (y / top).max(0.0);
        let soft = 0.01 + 0.055 * far;
        let dense = dark * (1.0 - 0.35 * far);
        // Сердцевина не выворачивается там, где силуэт уже самой кромки.
        let inner = soft.min((right - left) / 2.0);
        for (x, a) in [(left - soft, 0.0), (left + inner, dense), (right - inner, dense), (right + soft, 0.0)] {
            let at = p + along * y + side * x;
            vertices.push(Vertex::new(at.x, at.y, 0.0, 0.0, 0.0, BLACK.with_alpha(a)));
        }
    }
    for row in 0..rows.len().saturating_sub(1) as u16 {
        for k in 0..3 {
            let b = row * 4 + k;
            indices.extend([b, b + 1, b + 4, b + 1, b + 5, b + 4]);
        }
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

/// Тень дерева. `long` — во сколько ростов её вытянул огонь.
pub fn cast(p: Vec2, dir: Vec2, long: f32, size: f32, tile: &Tile, dark: f32) {
    let lush = lush(tile);
    let (along, side) = (dir * long * LAID * size, across(dir) * size);
    lay(p, along, side, &outline(tile.breed.crown, lush), dark);
    // В тени кроны сучьев не видно.
    if lush == 0 {
        for (turn, y) in BOUGHS {
            let root = p + along * y + side * turn * TRUNK * 0.7;
            let tip = root + along * 0.10 + side * turn * 0.11;
            let c = BLACK.with_alpha(dark * 0.7);
            draw_triangle(root - along * 0.03, root + along * 0.03, tip, c);
        }
    }
}

/// Тень низкого и широкого: скалы и куста.
pub fn cast_low(p: Vec2, dir: Vec2, long: f32, half: f32, tall: f32, dark: f32) {
    let rows: Vec<Row> = (0..=8)
        .map(|k| {
            // Начинается ещё под самой вещью, поэтому у тени нет прямого среза.
            let t = -(k as f32 / 8.0 * std::f32::consts::PI).cos();
            let wide = half * (1.0 - t * t).max(0.0).sqrt();
            (0.35 + 0.65 * t, -wide, wide)
        })
        .collect();
    lay(p, dir * long * tall, across(dir), &rows, dark);
}

/// Земля видна под углом, и поперёк взгляда тень сплющена.
fn across(dir: Vec2) -> Vec2 {
    dir.perp() * vec2(1.0, 0.6)
}

/// Как стоит дерево: где, какого роста, куда его клонит ветер и с какой стороны огонь.
#[derive(Clone, Copy)]
pub struct Stand {
    pub at: Vec2,
    pub size: f32,
    /// Наклон в долях роста.
    pub sway: f32,
    /// Куда смотреть, чтобы увидеть огонь: x вправо, y к зрителю. Длина не больше единицы.
    pub light: Vec2,
    pub alpha: f32,
}

impl Stand {
    fn point(&self, x: f32, y: f32) -> Vec2 {
        self.at + vec2(x, -y) * self.size
    }

    /// Во сколько раз светлее сторона, повёрнутая так: -1 — левый край, 1 — правый.
    fn lit(&self, turn: f32) -> f32 {
        1.0 + 0.26 * self.light.x * turn + 0.08 * self.light.y
    }
}

/// Дерево целиком. Когда оно просвечивает, остаются только крупные формы: слои друг на друге дают грязь.
pub fn draw(s: Stand, tile: &Tile, roll: impl Fn(u64) -> f32, look: Look) {
    let lush = lush(tile);
    let solid = s.alpha >= 1.0;
    if solid && s.size > FINE * 1.6 {
        litter(s, tile, &roll, look);
    }
    trunk(s, tile, lush, &roll, look);
    let leaves = produce::foliage(tile.breed);
    let tone = |k: f32| look.paint(darker(leaves, k)).with_alpha(s.alpha);
    match tile.breed.crown {
        _ if lush == 0 => {}
        Crown::Sharp => fir(s, lush, solid, &roll, tone),
        Crown::Round => {
            // Верхушка рисуется последней, а редеет крона снизу.
            for (k, &(x, y, r)) in PUFFS[..lush].iter().enumerate().rev() {
                let base = if k == 0 { 1.04 } else { 0.80 };
                puff(s, vec2(x + s.sway * y, y), r, base * s.lit(x * 2.5), solid, roll(90 + k as u64), &tone);
            }
        }
    }
}

/// Хвоя или листья, опавшие вокруг ствола.
fn litter(s: Stand, tile: &Tile, roll: &impl Fn(u64) -> f32, look: Look) {
    let dry = darker(produce::foliage(tile.breed), 0.62);
    let c = look.paint(Color::new(dry.r + 0.10, dry.g, dry.b * 0.7, 1.0));
    let pen = Pen::new(s.at, s.size);
    for k in 0..9 {
        let at = Vec2::from_angle(roll(70 + k) * std::f32::consts::TAU) * (0.14 + 0.28 * roll(80 + k));
        let at = vec2(at.x, at.y * 0.5);
        match tile.breed.crown {
            Crown::Sharp => pen.limb(at, at + vec2(0.05 * (roll(85 + k) - 0.5), 0.03), 0.010, c),
            Crown::Round => pen.oval(at, vec2(0.026, 0.014), c),
        }
    }
}

fn trunk(s: Stand, tile: &Tile, lush: usize, roll: &impl Fn(u64) -> f32, look: Look) {
    let top = trunk_top(lush);
    let bark = produce::bark(tile.breed);
    let tone = |c: Color, k: f32| look.paint(darker(c, k)).with_alpha(s.alpha);
    let half = |y: f32| TRUNK * (1.0 - 0.35 * y / 1.15);
    // Две плоскости: к огню и от него.
    let planes = |low: f32, high: f32, c: Color| {
        for turn in [-1.0f32, 1.0] {
            let c = tone(c, 0.88 * s.lit(turn));
            let (a, b) = (s.point(0.0, low), s.point(0.0, high));
            let (d, e) = (s.point(turn * half(low), low), s.point(turn * half(high), high));
            draw_triangle(a, b, e, c);
            draw_triangle(a, e, d, c);
        }
    };
    planes(0.0, top, bark);
    // Корни расходятся в землю.
    for turn in [-1.0f32, 1.0] {
        let c = tone(bark, 0.80 * s.lit(turn));
        draw_triangle(s.point(turn * TRUNK, 0.0), s.point(turn * half(0.1), 0.11), s.point(turn * 0.14, -0.02), c);
    }
    if s.alpha >= 1.0 && s.size > FINE * 1.6 {
        let mark = tone(bark, 0.55);
        for k in 0..(top / 0.13) as u64 {
            let y = 0.09 + 0.13 * k as f32 + 0.04 * roll(50 + k);
            let x = (roll(60 + k) - 0.5) * TRUNK;
            // Светлая кора в чёрточках поперёк, остальная в трещинах вдоль.
            let (dx, dy) = if tile.breed.bark == Bark::Pale { (0.030, 0.0) } else { (0.0, 0.035) };
            let (a, b) = (s.point(x - dx, y - dy), s.point(x + dx, y + dy));
            draw_line(a.x, a.y, b.x, b.y, s.size * 0.013, mark);
        }
    }
    if tile.bare {
        // Ободрана середина: видно и то, что коры больше не снять, и какая это порода.
        planes(0.22, 0.80f32.min(top), produce::PITH);
    }
    if lush < 3 {
        for (turn, y) in BOUGHS {
            let c = tone(bark, 0.88 * s.lit(turn));
            let tip = s.point(turn * 0.19, y + 0.10);
            draw_triangle(s.point(0.0, y - 0.035), s.point(0.0, y + 0.035), tip, c);
        }
    }
}

/// Ель: ярусы с зубчатым низом, каждый в тени верхнего.
fn fir(s: Stand, lush: usize, solid: bool, roll: &impl Fn(u64) -> f32, tone: impl Fn(f32) -> Color) {
    let lean = |y: f32| s.sway * y;
    for (k, (base, half)) in tiers(lush).enumerate() {
        let layer = (3 - lush + k) as f32;
        let tip = s.point(lean(base + TIER), base + TIER);
        // Ветви свисают кончиками, а между ними просветы.
        let low = |n: usize| {
            let x = (n as f32 / TEETH as f32 * 2.0 - 1.0) * half;
            let ragged = 0.03 * roll(100 + 10 * k as u64 + n as u64);
            let y = if n.is_multiple_of(2) { base - 0.02 - ragged } else { base + 0.045 };
            s.point(x + lean(base), y)
        };
        for n in 0..TEETH {
            let turn = (n as f32 + 0.5) / TEETH as f32 * 2.0 - 1.0;
            draw_triangle(low(n), low(n + 1), tip, tone((0.74 + 0.12 * layer) * s.lit(turn)));
        }
        if !solid {
            continue;
        }
        // Тень верхнего яруса на этом.
        if let Some(&(above, _)) = TIERS.get(layer as usize + 1) {
            let wide = |y: f32| half * (1.0 - (y - base) / TIER);
            let c = tone(0.56 + 0.07 * layer);
            // Край у неё такой же зубчатый, как и у веток, которые её кладут.
            let at = |n: usize, y: f32| s.point((n as f32 / TEETH as f32 * 2.0 - 1.0) * wide(y) + lean(y), y);
            let hem = |n: usize| at(n, above - if n.is_multiple_of(2) { 0.12 } else { 0.04 });
            for n in 0..TEETH {
                draw_triangle(hem(n), hem(n + 1), at(n + 1, above + 0.05), c);
                draw_triangle(hem(n), at(n + 1, above + 0.05), at(n, above + 0.05), c);
            }
        }
    }
}

/// Клуб листвы: волнистый край и светлая шапка, сдвинутая к огню.
fn puff(s: Stand, at: Vec2, r: f32, k: f32, solid: bool, spin: f32, tone: &impl Fn(f32) -> Color) {
    let blob = |at: Vec2, r: f32, c: Color| {
        const LOBES: f32 = 9.0;
        let n = sides(r * s.size).max(27);
        let edge = |i: usize| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let wave = (a * LOBES / 2.0 + spin * 6.0).sin().abs();
            let p = at + Vec2::from_angle(a) * r * (0.94 + 0.08 * wave);
            s.point(p.x, p.y)
        };
        let heart = s.point(at.x, at.y);
        for i in 0..n {
            draw_triangle(heart, edge(i), edge((i + 1) % n), c);
        }
    };
    if !solid {
        return blob(at, r, tone(k));
    }
    let toward = vec2(0.16 * s.light.x, 0.12 - 0.06 * s.light.y) * r;
    blob(at, r, tone(0.80 * k));
    blob(at + toward, r * 0.82, tone(k));
    blob(at + toward * 2.4, r * 0.50, tone(1.13 * k));
}

/// Куст — те же клубы, только у самой земли.
pub fn bush(s: Stand, look: Look) {
    let tone = |k: f32| look.paint(darker(Color::new(0.16, 0.40, 0.15, 1.0), k));
    for (x, y, r, k) in [(-0.22, 0.14, 0.27, 0.85), (0.22, 0.14, 0.27, 0.85), (0.0, 0.30, 0.31, 1.05)] {
        puff(s, vec2(x + s.sway * y, y), r, k * s.lit(x * 3.0), true, x + 0.4, &tone);
    }
}

/// Скала: грани светлее там, куда падает огонь.
pub fn rock(s: Stand, roll: impl Fn(u64) -> f32, look: Look) {
    let stone = Color::new(0.52, 0.51, 0.55, 1.0);
    let tone = |k: f32| look.paint(darker(stone, k));
    let heart = vec2(0.0, 0.28) + vec2(roll(17) - 0.5, roll(18) - 0.5) * 0.44;
    let top: Vec<Vec2> = (0..7)
        .map(|k| {
            let r = 0.62 + 0.28 * roll(10 + k);
            vec2(0.0, 0.28) + Vec2::from_angle(-(k as f32) / 7.0 * std::f32::consts::TAU) * vec2(r, r * 0.8)
        })
        .collect();
    let at = |p: Vec2| s.point(p.x, p.y);
    let drop = vec2(0.0, 0.30);
    for k in 0..7 {
        let (a, b) = (top[k], top[(k + 1) % 7]);
        let turn = ((a + b) / 2.0 - vec2(0.0, 0.28)).normalize_or_zero();
        // Отвес под верхними гранями: его видно только спереди.
        let c = tone(0.54 * s.lit(turn.x));
        draw_triangle(at(a), at(b), at(b - drop), c);
        draw_triangle(at(a), at(b - drop), at(a - drop), c);
    }
    for k in 0..7 {
        let (a, b) = (top[k], top[(k + 1) % 7]);
        let turn = ((a + b) / 2.0 - vec2(0.0, 0.28)).normalize_or_zero();
        // Небо чуть подсвечивает верх, остальное делает огонь.
        let k = 0.10 * turn.y + 0.20 * (s.light.x * turn.x - s.light.y * turn.y);
        // Тонов всего три: соседние грани сливаются в крупные плоскости.
        let plane = (k / 0.12).round().clamp(-1.0, 1.0);
        draw_triangle(at(heart), at(a), at(b), tone(0.99 + 0.14 * plane));
    }
    // Трещина и осыпь у подножия.
    let pen = Pen::new(s.at, s.size);
    let n = (roll(20) * 7.0) as usize % 7;
    let (from, to) = (heart.lerp(top[n], 0.35), heart.lerp(top[(n + 1) % 7], 0.85));
    let knee = from.lerp(to, 0.5) + vec2(0.05, -0.03);
    pen.limb(from, knee, 0.016, tone(0.62));
    pen.limb(knee, to, 0.012, tone(0.62));
    for k in 0..3 {
        let x = -0.55 + 0.50 * k as f32 + 0.2 * roll(21 + k);
        let (r, y) = (0.04 + 0.04 * roll(25 + k), -0.42 - 0.10 * roll(28 + k));
        pen.oval(vec2(x, y), vec2(r, r * 0.7), tone(0.50));
        pen.oval(vec2(x + 0.01 * s.light.x, y + 0.012), vec2(r, r * 0.7) * 0.8, tone(0.86));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn width(rows: &[Row], y: f32) -> f32 {
        let k = rows.windows(2).position(|w| (w[0].0..=w[1].0).contains(&y)).expect("внутри силуэта");
        let (a, b) = (rows[k], rows[k + 1]);
        let t = (y - a.0) / (b.0 - a.0).max(1e-6);
        (a.2 - a.1) + ((b.2 - b.1) - (a.2 - a.1)) * t
    }

    #[test]
    fn a_fir_lays_the_shadow_of_a_fir() {
        let fir = outline(Crown::Sharp, 3);
        assert!(fir.windows(2).all(|w| w[0].0 <= w[1].0), "снизу вверх");
        assert!(width(&fir, 0.1) < 0.2, "под кроной только ствол");
        assert!(width(&fir, 0.26) > 1.0 && width(&fir, 1.60) < 0.1, "внизу широко, к верхушке острие");
        for (base, _) in &TIERS[1..] {
            assert!(width(&fir, base + 0.01) > width(&fir, base - 0.01) + 0.15, "уступ каждого яруса виден");
        }
    }

    #[test]
    fn a_round_crown_is_widest_in_the_middle() {
        let round = outline(Crown::Round, 3);
        let (low, middle, high) = (width(&round, 0.40), width(&round, 0.74), width(&round, 1.42));
        assert!(middle > low && middle > 2.0 * high, "{low} {middle} {high}");
    }

    #[test]
    fn the_thinner_the_crown_the_smaller_the_shadow() {
        let area = |crown, lush| {
            let rows = outline(crown, lush);
            rows.windows(2).map(|w| (w[1].0 - w[0].0) * (w[0].2 - w[0].1 + w[1].2 - w[1].1) / 2.0).sum::<f32>()
        };
        for crown in [Crown::Sharp, Crown::Round] {
            assert!((0..3).all(|k| area(crown, k) < area(crown, k + 1)), "{crown:?}");
        }
        assert_eq!(outline(Crown::Sharp, 0), outline(Crown::Round, 0), "голые стволы не отличить");
    }
}
