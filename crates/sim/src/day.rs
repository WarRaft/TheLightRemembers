//! Сутки. Солнца нет: это тьма дышит — днём отступает, ночью наваливается
//! на свет и сжимает его круг. Забытую за ночь кромку утро придумывает заново.

use crate::World;

/// Пять минут на обычной скорости.
pub const DAY_TICKS: u64 = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Morning,
    Noon,
    Evening,
    Night,
}

impl Phase {
    fn at(time: f32) -> Self {
        match time {
            t if t < 0.10 => Phase::Morning,
            t if t < 0.55 => Phase::Noon,
            t if t < 0.75 => Phase::Evening,
            _ => Phase::Night,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Phase::Morning => "утро",
            Phase::Noon => "полдень",
            Phase::Evening => "вечер",
            Phase::Night => "ночь",
        }
    }
}

impl World {
    /// Какой идёт день, начиная с первого.
    pub fn day(&self) -> u64 {
        self.tick / DAY_TICKS + 1
    }

    /// Доля прошедших суток, 0..1; ноль — рассвет.
    pub fn time_of_day(&self) -> f32 {
        (self.tick % DAY_TICKS) as f32 / DAY_TICKS as f32
    }

    pub fn phase(&self) -> Phase {
        Phase::at(self.time_of_day())
    }

    pub(crate) fn is_night(&self) -> bool {
        self.phase() == Phase::Night
    }

    /// Насколько тьма навалилась: 0 — день, 1 — глухая ночь.
    pub fn gloom(&self) -> f32 {
        let t = self.time_of_day();
        let dusk = ((t - 0.62) / 0.16).clamp(0.0, 1.0);
        let dawn = ((1.0 - t) / 0.05).clamp(0.0, 1.0);
        let k = dusk.min(dawn);
        k * k * (3.0 - 2.0 * k)
    }

    pub(crate) fn turn_of_day(&mut self) {
        let before = Phase::at((self.tick - 1) as f32 % DAY_TICKS as f32 / DAY_TICKS as f32);
        let now = self.phase();
        if before != now {
            match now {
                Phase::Morning => self.log(format!("День {}: тьма отступила", self.day())),
                Phase::Evening => self.log("Вечереет, круг света сжимается".into()),
                Phase::Night => self.log("Ночь: тени смелеют".into()),
                Phase::Noon => {}
            }
        }
    }
}
