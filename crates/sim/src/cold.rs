//! Простуда. Кто долго мёрз, а в мокром — тем более, начинает кашлять. В холоде становится хуже,
//! в тепле и во сне проходит. Больной быстрее устаёт. От кашляющего соседа можно заразиться.
//!
//! Названия у болезни нет, пока его не поймут: видно только, что человек кашляет и зябнет.
//! Поняв, что всё проходит в тепле и покое, больной держится у огня и ложится раньше,
//! а поняв, что кашель переходит к соседям, кашляет в сторону и не садится вплотную.
//! Простуда не убивает: она только отнимает силы.

use crate::lore::Truth;
use crate::{Goal, Hex, Settler, World, noise};

/// Как часто проверяют, не простыл ли кто и не заразился ли.
const CHECK: u64 = 50;
/// С какого холода можно простыть.
const CATCH: f32 = 55.0;
/// Насколько плохо с самого начала, из 100.
const ONSET: f32 = 35.0;
/// С этого кашляют и это видно.
pub const COUGH: f32 = 15.0;
/// Как проходит за тик: само, во сне и в тепле у огня. И как становится хуже, когда холодно.
const MEND: f32 = 0.004;
const MEND_ASLEEP: f32 = 0.012;
const MEND_WARM: f32 = 0.006;
const WORSEN: f32 = 0.012;
/// Холоднее этого — простуде хуже.
const RAW: f32 = 40.0;
/// Насколько раньше ложится больной, который знает, что простуда проходит в покое.
const EARLY: f32 = 0.25;
const FEELING_TICKS: u64 = 200;

impl World {
    /// Насколько легко в этом мире простыть и заразиться. Закон мира.
    fn frailty(&self) -> (f32, f32) {
        let bell = |k: i64| 1.0 + 0.3 * noise::normal(self.seed ^ 557, k, 0, 0);
        ((0.04 * bell(0)).clamp(0.01, 0.08), (0.02 * bell(1)).clamp(0.005, 0.04))
    }

    /// Простуда за тик: становится хуже в холоде, проходит в тепле и во сне. Больной покашливает.
    pub(crate) fn ail(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        let warm = self.is_safe(pos) && pos.distance(Hex::ORIGIN) <= 3;
        let roll = noise::hash01(self.seed ^ 563, self.tick as i64, self.settlers[i].id as i64, 0);
        let now = self.tick;
        let s = &mut self.settlers[i];
        if s.cold <= 0.0 {
            return;
        }
        let asleep = s.asleep();
        let resting = asleep || (warm && s.chill < 20.0);
        let mut rate = -MEND;
        if asleep {
            rate -= MEND_ASLEEP;
        }
        if warm && s.chill < 20.0 {
            rate -= MEND_WARM;
        }
        if s.chill > RAW {
            rate += WORSEN * (s.chill - RAW) / (100.0 - RAW);
        }
        s.cold = (s.cold + rate).clamp(0.0, 100.0);
        s.cold_ticks += 1;
        s.cold_rest += resting as u32;
        if s.cold >= COUGH {
            s.feel(("простуда", -4.0), now + FEELING_TICKS);
            if !asleep && s.speech.is_none() && roll < 0.004 {
                s.speech = Some(("Кхе-кхе…", now + 30));
            }
        }
        if s.cold > 0.0 {
            return;
        }
        // Прошло. Кто большую часть болезни провёл в тепле и покое, связывает одно с другим.
        let rested = 2 * s.cold_rest >= s.cold_ticks;
        (s.cold_ticks, s.cold_rest) = (0, 0);
        let name = s.name;
        self.log(format!("{name}: кашель прошёл"));
        if rested && !self.settlers[i].holds(Truth::ColdPasses) && roll < 0.6 {
            self.discover(i, Truth::ColdPasses, "наблюдение");
        }
    }

    /// Простывают от холода, особенно в мокром, и заражаются от кашляющих рядом.
    pub(crate) fn spread(&mut self) {
        if !self.tick.is_multiple_of(CHECK) {
            return;
        }
        let (chill_odds, near_odds) = self.frailty();
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            if s.cold > 0.0 {
                continue;
            }
            let roll = |k: i64| noise::hash01(self.seed ^ 569, self.tick as i64, s.id as i64, k);
            let raw = (s.chill - CATCH).max(0.0) / (100.0 - CATCH);
            let chilled = roll(0) < chill_odds * raw * (1.0 + crate::damp::soggy(s));
            // Кашляющий вплотную; кто знает, что кашель переходит, кашляет в сторону.
            let from = self.settlers.iter().find(|o| {
                let care = if o.holds(Truth::ColdSpreads) && !o.asleep() { 0.25 } else { 1.0 };
                o.id != s.id
                    && o.cold >= COUGH
                    && o.pos.distance(s.pos) <= 1
                    && roll(o.id as i64 + 1) < near_odds * care * o.cold / 50.0
            });
            let from = from.map(|o| o.name);
            if !chilled && from.is_none() {
                continue;
            }
            self.catch_cold(i, from);
        }
    }

    /// Простыл или заразился. Заразившийся может догадаться, от кого.
    pub(crate) fn catch_cold(&mut self, i: usize, from: Option<&'static str>) {
        let roll = noise::hash01(self.seed ^ 571, self.tick as i64, self.settlers[i].id as i64, 0);
        let s = &mut self.settlers[i];
        s.cold = ONSET;
        s.speech = Some(("Кхе-кхе…", self.tick + 30));
        self.stats.colds += 1;
        let name = s.name;
        self.log(format!("{name} кашляет и зябнет"));
        if let Some(other) = from
            && !self.settlers[i].holds(Truth::ColdSpreads)
            && roll < 0.4
        {
            self.discover(i, Truth::ColdSpreads, "догадка");
            self.settlers[i].speech = Some(("Это от соседа…", self.tick + 40));
            self.log(format!("{name}: кашель перешёл от {other}"));
        }
    }

    /// Насколько раньше ложится больной, который знает, что простуда проходит в покое.
    pub(crate) fn early_to_bed(&self, s: &Settler) -> f32 {
        if s.cold >= COUGH && s.holds(Truth::ColdPasses) { EARLY * s.cold / 100.0 } else { 0.0 }
    }

    /// Больной, который знает, что простуда проходит в тепле и покое, сидит у огня, а во тьму не ходит.
    pub(crate) fn rest_when_ill(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if s.cold < COUGH || !s.holds(Truth::ColdPasses) {
            return;
        }
        let pull = 0.2 + 0.4 * s.cold / 100.0;
        for (goal, score) in options.iter_mut() {
            match goal {
                Goal::Explore(..) => *score *= 0.3,
                Goal::Idle => *score = score.max(pull),
                _ => {}
            }
        }
        if s.pos.distance(Hex::ORIGIN) > 2 && self.is_safe(s.pos) {
            options.push((Goal::Return, pull));
        }
    }
}
