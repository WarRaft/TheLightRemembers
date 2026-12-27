//! Борозда: след пяток того, кого тень волокла по земле. По ней видно, куда утащили.

use macroquad::prelude::*;
use std::collections::HashMap;
use tlr_sim::noise;

/// Сколько секунд обычного хода времени земля хранит борозду.
const KEEPS: f32 = 240.0;
/// Через сколько пройденного ложится новый кусок.
const PIECE: f32 = 0.14;
/// Насколько пятки врозь.
const APART: f32 = 0.085;

/// Короткий кусок борозды на плоскости мира.
pub struct Furrow {
    from: Vec2,
    to: Vec2,
    age: f32,
}

impl Furrow {
    pub fn middle(&self) -> Vec2 {
        self.from.lerp(self.to, 0.5)
    }

    /// 1 — только что вспахана, 0 — заровнялась.
    fn fresh(&self) -> f32 {
        (1.0 - self.age / KEEPS).clamp(0.0, 1.0)
    }

    /// Две колеи от пяток и комья по краям. `soil` — земля вокруг, `cut` — земля на срезе.
    /// Заровнявшаяся сливается с землёй и сужается.
    pub fn draw(&self, to_screen: impl Fn(Vec2) -> Vec2, z: f32, soil: Color, cut: Color) {
        let fresh = self.fresh();
        let mix = |a: f32, b: f32| a + (b - a) * fresh.sqrt();
        let c = Color::new(mix(soil.r, cut.r), mix(soil.g, cut.g), mix(soil.b, cut.b), 1.0);
        let along = (self.to - self.from).normalize_or_zero();
        // Земля видна под углом, поэтому поперёк взгляда колеи ближе.
        let across = along.perp() * vec2(1.0, 0.8) * APART;
        let own = |p: Vec2, salt: i64| noise::hash01(23, (p.x * 64.0) as i64, (p.y * 64.0) as i64, salt);
        for (n, side) in [(0, -1.0), (1, 1.0)] {
            // Пятка то срывается, то вязнет: колея гуляет, рвётся и меняет ширину.
            if own(self.from, 4 + n) < 0.16 {
                continue;
            }
            let rut = |p: Vec2| to_screen(p + across * side * (0.55 + 0.9 * own(p, 6 + n)));
            let (a, b) = (rut(self.from), rut(self.to));
            let half = (0.018 + 0.030 * own(self.from, 8 + n)) * (0.5 + 0.5 * fresh) * z;
            draw_line(a.x, a.y, b.x, b.y, 2.0 * half, c);
            draw_circle(a.x, a.y, half, c);
            draw_circle(b.x, b.y, half, c);
        }
        let own = |salt: i64| own(self.from, salt);
        if own(0) < 0.55 * fresh {
            let side = if own(1) < 0.5 { -1.0 } else { 1.0 };
            let clod = to_screen(self.from + across * side * (1.7 + own(2)));
            draw_circle(clod.x, clod.y, (0.018 + 0.022 * own(3)) * z, c);
        }
    }
}

/// Все борозды и те, кого волокут сейчас: откуда ляжет следующий кусок.
#[derive(Default)]
pub struct Furrows {
    all: Vec<Furrow>,
    heels: HashMap<u32, Vec2>,
}

impl Furrows {
    pub fn iter(&self) -> impl Iterator<Item = &Furrow> {
        self.all.iter()
    }

    /// Пятки этого человека сейчас здесь. По воде и камню (`soft` — нет) следа не остаётся.
    pub fn drag(&mut self, id: u32, at: Vec2, soft: bool) {
        let from = *self.heels.entry(id).or_insert(at);
        if from.distance(at) < PIECE {
            return;
        }
        self.heels.insert(id, at);
        if soft {
            self.all.push(Furrow { from, to: at, age: 0.0 });
        }
    }

    /// Отпустили.
    pub fn release(&mut self, id: u32) {
        self.heels.remove(&id);
    }

    /// Земля понемногу заравнивается, а там, где тьма её забыла, следа уже нет.
    pub fn settle(&mut self, dt: f32, held: impl Fn(u32) -> bool, known: impl Fn(Vec2) -> bool) {
        self.heels.retain(|&id, _| held(id));
        for f in &mut self.all {
            f.age += dt;
        }
        self.all.retain(|f| f.age < KEEPS && known(f.middle()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_furrow_follows_the_heels_and_wears_away() {
        let mut furrows = Furrows::default();
        for k in 0..=10 {
            furrows.drag(1, vec2(k as f32 * 0.2, 0.0), k <= 5);
        }
        assert_eq!(furrows.iter().count(), 5, "на камне и в воде следа нет");
        furrows.release(1);
        furrows.drag(1, vec2(9.0, 0.0), true);
        assert_eq!(furrows.iter().count(), 5, "между двумя хватками черты нет");
        furrows.settle(1.0, |_| true, |p| p.x > 0.4);
        assert_eq!(furrows.iter().count(), 3, "забытая земля забывает и след");
        furrows.settle(KEEPS, |_| true, |_| true);
        assert_eq!(furrows.iter().count(), 0);
    }
}
