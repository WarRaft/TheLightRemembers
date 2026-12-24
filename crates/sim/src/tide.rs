//! Приливы тьмы. Ни дня, ни ночи нет: тьма наваливается, когда ей вздумается,
//! и отступает так же. Угадать прилив можно только по приметам, да и те врут.

use crate::{World, noise};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tide {
    Calm,
    /// Пламя ложится, становится тихо.
    Omen,
    High,
}

#[derive(Clone, Debug)]
pub(crate) struct Sea {
    pub tide: Tide,
    pub until: u64,
    /// Насколько тьма уже навалилась, 0..1.
    pub level: f32,
    pub strength: f32,
    /// Который это прилив.
    pub count: u32,
}

impl Sea {
    pub fn new(seed: u64) -> Self {
        let until = crate::odds::Law::FirstTide.of(seed, 0) as u64;
        Self { tide: Tide::Calm, until, level: 0.0, strength: 0.0, count: 0 }
    }
}

const RISE: f32 = 1.0 / 350.0;
const FALL: f32 = 1.0 / 200.0;

impl World {
    pub fn tide(&self) -> Tide {
        self.sea.tide
    }

    pub(crate) fn is_high(&self) -> bool {
        self.sea.tide == Tide::High
    }

    /// Насколько тьма навалилась: 0 — отступила, 1 — давит изо всех сил.
    pub fn gloom(&self) -> f32 {
        let k = self.sea.level;
        k * k * (3.0 - 2.0 * k)
    }

    /// Видна ли примета: пламя ложится перед самым приливом.
    pub fn hush(&self) -> bool {
        self.sea.tide == Tide::Omen
    }

    pub(crate) fn breathe(&mut self) {
        let goal = if self.is_high() { self.sea.strength } else { 0.0 };
        let sea = &mut self.sea;
        sea.level = if sea.level < goal { (sea.level + RISE).min(goal) } else { (sea.level - FALL).max(goal) };
        if self.tick < sea.until {
            return;
        }
        let roll = |salt| noise::hash01(self.seed ^ 89, self.tick as i64, salt, 0);
        let between = |a: f32, b: f32, salt| (a + (b - a) * roll(salt)) as u64;
        let (tide, ticks, news) = match self.sea.tide {
            Tide::Calm => (Tide::Omen, between(150.0, 380.0, 0), "Пламя легло, стало тихо"),
            // Примета сбывается не всегда.
            Tide::Omen if roll(1) < self.odds(crate::odds::Chance::OmenPasses) => {
                (Tide::Calm, between(500.0, 2_000.0, 2), "Пламя выпрямилось. Обошлось")
            }
            Tide::Omen => (Tide::High, between(380.0, 1_150.0, 2), "Тьма навалилась"),
            // Квадрат: чаще коротко, но изредка затишье кажется бесконечным.
            Tide::High => (Tide::Calm, 900 + (roll(3).powi(2) * 4_200.0) as u64, "Тьма отступила"),
        };
        let strength = 0.55 + 0.45 * roll(4);
        let ebbed = self.is_high();
        self.sea.tide = tide;
        self.sea.until = self.tick + ticks;
        if tide == Tide::High {
            self.sea.strength = strength;
            self.sea.count += 1;
        }
        self.log(news.into());
        if ebbed {
            self.mark(crate::custom::Occasion::Ebb);
            self.welcome();
        }
    }
}
