//! Тени и вода. В одном мире вода теней держит, в другом они переходят её вброд, как люди,
//! а в третьем идут и по глубокой. Лужа не останавливает никого.
//!
//! Люди закона не знают. Тень раз за разом топчется на том берегу, и кажется, что вода её держит.
//! Веру укрепляет каждый такой случай, а рушит один: стоит увидеть, как тень сама шагнула в воду.
//! Верящий, если рядом тень, не боится промочить ноги и уходит через брод.

use crate::omen::Rite;
use crate::settler::Trait;
use crate::terrain::FORD;
use crate::{Hex, Settler, World, noise};

/// Со стольких шагов видно, что делает тень у воды.
const SIGHT: u32 = 8;
/// Сколько тиков тень должна простоять на берегу, чтобы это бросилось в глаза.
const LINGER: u32 = 20;
/// Насколько каждый такой случай убеждает и сколько их нужно любопытному, чтобы сказать наверняка.
const HINT: f32 = 0.15;
const CASES: u32 = 12;

/// Как тени относятся к воде в этом мире.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moat {
    /// Вода их держит.
    Holds,
    /// Идут вброд, а глубокое обходят.
    Wades,
    /// Идут по любой воде.
    Floats,
}

impl Moat {
    pub(crate) fn roll(seed: u64) -> Self {
        match noise::hash01(seed ^ 523, 0, 0, 0) {
            x if x < 0.4 => Moat::Holds,
            x if x < 0.7 => Moat::Wades,
            _ => Moat::Floats,
        }
    }
}

impl World {
    /// Останавливает ли эта вода теней.
    pub(crate) fn bars_shades(&self, hex: Hex) -> bool {
        self.depth(hex).is_some_and(|d| match self.moat {
            Moat::Holds => d > 0,
            Moat::Wades => d > FORD,
            Moat::Floats => false,
        })
    }

    /// Уходит ли этот человек от тени через воду.
    pub(crate) fn trusts_water(&self, s: &Settler) -> bool {
        s.believes(Rite::WaterHolds)
            && self.shades.iter().any(|x| x.held.is_none() && x.pos.distance(s.pos) <= SIGHT && !self.is_safe(s.pos))
    }

    /// Кто не спит и видит это место.
    fn onlookers(&self, at: Hex) -> Vec<usize> {
        let sees = |j: &usize| !self.settlers[*j].asleep() && self.settlers[*j].pos.distance(at) <= SIGHT;
        (0..self.settlers.len()).filter(sees).collect()
    }

    /// Тень шагнула с берега в воду. Кто это видел, тот больше на воду не надеется.
    pub(crate) fn shade_wades(&mut self, at: Hex) {
        self.stats.shade_fords += 1;
        let now = self.tick;
        for j in self.onlookers(at) {
            let s = &mut self.settlers[j];
            if s.omen(Rite::WaterHolds).is_some_and(|o| o.disproved) {
                continue;
            }
            let trusted = s.believes(Rite::WaterHolds);
            let o = s.omen_mut(Rite::WaterHolds);
            (o.disproved, o.proven, o.faith) = (true, false, 0.0);
            if trusted {
                s.speech = Some(("Она идёт по воде!", now + 50));
                let name = s.name;
                self.stats.disproved += 1;
                self.log(format!("{name} видит: {}", Rite::WaterHolds.disproof()));
            }
        }
    }

    /// Тень топчется на том берегу и не идёт в воду.
    pub(crate) fn watch_bank(&mut self, k: usize) {
        let shade = &self.shades[k];
        let at = shade.pos;
        let shores: Vec<Hex> = at.neighbors().into_iter().filter(|&h| self.depth(h).is_some_and(|d| d > 0)).collect();
        // Обожжённая и испуганная от людей бежит, и вода тут ни при чём.
        let calm = shade.held.is_none() && shade.grip.is_none() && !shade.burnt && shade.scare == 0;
        if !calm || shores.is_empty() || !self.is_dry(at) {
            self.shades[k].bank = 0;
            return;
        }
        self.shades[k].bank += 1;
        if self.shades[k].bank != LINGER {
            return;
        }
        for j in self.onlookers(at) {
            // Вода должна лежать между человеком и тенью.
            let me = self.settlers[j].pos;
            if shores.iter().any(|h| h.distance(me) < at.distance(me)) {
                self.saw_bank(j);
            }
        }
    }

    pub(crate) fn saw_bank(&mut self, j: usize) {
        let now = self.tick;
        let s = &mut self.settlers[j];
        if s.omen(Rite::WaterHolds).is_some_and(|o| o.disproved || o.proven) {
            return;
        }
        let (was, name, pos) = (s.believes(Rite::WaterHolds), s.name, s.pos);
        let o = s.omen_mut(Rite::WaterHolds);
        o.faith += HINT * (1.0 - o.faith);
        o.plain.1 += 1;
        let seen = o.plain.1;
        if s.believes(Rite::WaterHolds) && !was {
            s.speech = Some(("Воды боится, не идёт!", now + 50));
            self.stats.omens += 1;
            self.log(format!("{name} верит: {}", Rite::WaterHolds.label()));
        } else if s.is(Trait::Curious) && seen >= CASES {
            s.speech = Some(("Проверено: в воду тени не идут", now + 50));
            self.stats.proven += 1;
            self.log(format!("{name}, проверено: {}", Rite::WaterHolds.proof()));
            for i in 0..self.settlers.len() {
                let o = &mut self.settlers[i];
                let near = i == j || (!o.asleep() && o.pos.distance(pos) <= 4);
                // Кто сам видел тень в воде, того не переубедить.
                if near && o.omen(Rite::WaterHolds).is_none_or(|o| !o.disproved) {
                    let o = o.omen_mut(Rite::WaterHolds);
                    (o.proven, o.faith) = (true, 1.0);
                }
            }
        }
    }
}
