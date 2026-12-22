//! Простуда — следствие мокрой одежды. Кто сидит в мокром, особенно на холоде, копит простуду:
//! чем дольше, тем больше шанс закашлять, но может и обойтись. Высушился — шанс уходит.
//! Так же копится и от кашляющего вплотную. В холоде болезнь крепнет, в тепле и во сне проходит.
//! Больной быстрее устаёт.
//!
//! Названия у болезни нет, пока его не поймут: видно только, что человек кашляет и зябнет.
//! Поняв, что всё проходит в тепле и покое, больной держится у огня и ложится раньше,
//! а поняв, что кашель переходит к соседям, кашляет в сторону и не садится вплотную.
//! Простуда не убивает: она только отнимает силы.

use crate::lore::Truth;
use crate::{Goal, Hex, Settler, World, noise};

/// Как часто бросают кубик: не простыл ли.
const CHECK: u64 = 50;
/// Сколько надо накопить, чтобы закашлять с шансом `Chance::Cold` за бросок.
const DOSE: f32 = 900.0;
/// Насколько копится в сухой одежде на лютом холоде: в мокрой — сколько холода вокруг.
const DRY: f32 = 0.2;
/// Как быстро накопленное отпускает, пока сухой, не мёрзнешь и рядом никто не кашляет.
const EASE: f32 = 0.5;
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
    /// Сколько надо намёрзнуться или пробыть вплотную к кашляющему, чтобы простыть. Закон мира.
    fn dose(&self) -> f32 {
        (DOSE * (1.0 + 0.25 * noise::normal(self.seed ^ 557, 0, 0, 0))).clamp(0.5 * DOSE, 1.5 * DOSE)
    }

    /// Простуда за тик: становится хуже в холоде, проходит в тепле и во сне. Больной покашливает.
    pub(crate) fn ail(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        let warm = self.is_safe(pos) && pos.distance(Hex::ORIGIN) <= 3;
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
            // Чем хуже, тем чаще кашляет.
            let every = (400.0 - 2.5 * s.cold) as u64;
            if !asleep && s.speech.is_none() && (now + 53 * s.id as u64).is_multiple_of(every) {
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
        if rested && !self.settlers[i].holds(Truth::ColdPasses) {
            self.discover(i, Truth::ColdPasses, "наблюдение");
        }
    }

    /// Что делал, то и копится: сидел в мокром, мёрз, был вплотную к кашляющему. От накопленного
    /// растёт шанс простыть, а бросок решает, обошлось ли. Высушился и согрелся — накопленное уходит.
    pub(crate) fn spread(&mut self) {
        let (dose, cough) = (self.dose(), self.odds(crate::odds::Chance::Cold));
        let check = self.tick.is_multiple_of(CHECK);
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            if s.cold > 0.0 {
                continue;
            }
            // Мокрая одежда холодит тем сильнее, чем холоднее вокруг; сухого берёт только лютый холод.
            let soggy = crate::damp::soggy(s);
            let raw = (s.chill - CATCH).max(0.0) / (100.0 - CATCH);
            let chilled = soggy * s.chill / 100.0 + DRY * raw;
            // Кашляющий вплотную; кто знает, что кашель переходит, кашляет в сторону.
            let cougher = self
                .settlers
                .iter()
                .filter(|o| o.id != s.id && o.cold >= COUGH && o.pos.distance(s.pos) <= 1)
                .max_by(|a, b| a.cold.total_cmp(&b.cold));
            let near = cougher.map_or(0.0, |o| {
                let care = if o.holds(Truth::ColdSpreads) && !o.asleep() { 0.25 } else { 1.0 };
                care * o.cold / 100.0
            });
            let from = cougher.map(|o| o.name);
            let roll = noise::hash01(self.seed ^ 569, self.tick as i64, s.id as i64, 0);
            let s = &mut self.settlers[i];
            let ease = if chilled == 0.0 && near == 0.0 { EASE } else { 0.0 };
            s.chill_dose = (s.chill_dose + chilled - ease).max(0.0);
            s.near_dose = (s.near_dose + near - ease).max(0.0);
            let odds = cough * ((s.chill_dose + s.near_dose) / dose).powi(2);
            if !check || roll >= odds {
                continue;
            }
            // Больше всего набралось от соседа — значит, от него.
            let caught = (s.near_dose > s.chill_dose).then_some(from).flatten();
            (s.chill_dose, s.near_dose) = (0.0, 0.0);
            self.catch_cold(i, caught);
        }
    }

    /// Простыл или заразился. Кто заразился от соседа, а сам не мёрз, понимает, откуда кашель.
    pub(crate) fn catch_cold(&mut self, i: usize, from: Option<&'static str>) {
        let s = &mut self.settlers[i];
        s.cold = ONSET;
        s.speech = Some(("Кхе-кхе…", self.tick + 30));
        self.stats.colds += 1;
        let name = s.name;
        self.log(format!("{name} кашляет и зябнет"));
        if let Some(other) = from
            && !self.settlers[i].holds(Truth::ColdSpreads)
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
