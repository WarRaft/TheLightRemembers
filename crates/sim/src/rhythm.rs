//! Ритм. Кому-то нравится стучать по тому, что под рукой, и поначалу выходит как попало.
//!
//! Стучащий меняет в своём ритме по удару и оставляет вариант, если тот ложится на слух лучше
//! прежнего. Слух знает, что такое сильная доля, повтор и мера неожиданного, а вкусы у людей свои.
//!
//! К любому ритму ухо привыкает, и лучший когда-то уступает новому. Чем дольше человек стучит,
//! тем больше сложности ему по душе. Поэтому ритм никогда не застывает.

use crate::craft::SIGHT;
use crate::lore::Truth;
use crate::settler::Trait;
use crate::social::PASTIMES;
use crate::{Cut, Goal, Item, Settler, World, noise};

/// Долей в одном круге.
pub const STEPS: u32 = 16;
/// Сколько тиков длится круг.
pub const BAR: u32 = 20;
/// С этого ритм узнают.
const GROOVE: f32 = 0.72;
/// Сколько тиков не тянет стучать снова.
const REST: u64 = 2_500;
/// Сколько чужих и своих ритмов держит ухо.
const MEMORY: usize = 8;
const FEELING_TICKS: u64 = 1_500;
/// Насколько тяжела каждая доля: первая держит круг, нечётные висят между ударами.
const WEIGHT: [f32; 16] = [4., 0., 1., 0., 2., 0., 1., 0., 3., 0., 1., 0., 2., 0., 1., 0.];

/// По чему стучат. Что одинаково с виду, то одинаково и звучит.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Log,
    Pot,
    Cane,
    Stone,
    Drum,
}

impl Surface {
    pub const ALL: [Surface; 5] = [Surface::Log, Surface::Pot, Surface::Cane, Surface::Stone, Surface::Drum];

    /// Насколько глубокий голос трогает сильнее.
    fn depth(self) -> f32 {
        if self == Surface::Drum { 0.1 } else { 0.0 }
    }

    pub fn label(self) -> &'static str {
        ["бревну", "горшку", "бамбуку", "камням", "барабану"][self as usize]
    }
}

/// Круг из шестнадцати долей. В каждой тишина, глухой удар или звонкий.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rhythm {
    pub low: u16,
    pub high: u16,
}

/// Чего ждёт это ухо.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ear {
    density: f32,
    surprise: f32,
}

fn bell(x: f32, mid: f32, wide: f32) -> f32 {
    (-((x - mid) / wide).powi(2)).exp()
}

impl Rhythm {
    pub fn strikes(self, step: u32) -> bool {
        (self.low | self.high) >> (step % STEPS) & 1 == 1
    }

    pub fn deep(self, step: u32) -> bool {
        self.low >> (step % STEPS) & 1 == 1
    }

    fn set(&mut self, step: u32, stroke: u64) {
        let bit = 1 << (step % STEPS);
        (self.low, self.high) = (self.low & !bit, self.high & !bit);
        match stroke {
            1 => self.low |= bit,
            2 => self.high |= bit,
            _ => {}
        }
    }

    fn stroke(self, step: u32) -> u64 {
        match (self.strikes(step), self.deep(step)) {
            (false, _) => 0,
            (_, true) => 1,
            _ => 2,
        }
    }

    /// Как попало.
    fn noise(seed: u64) -> Self {
        let mut new = Self::default();
        for k in 0..STEPS {
            let roll = noise::hash(seed, k as i64, 0, 0) % 10;
            new.set(k, if roll < 2 { 1 } else { (roll < 4) as u64 * 2 });
        }
        new
    }

    /// Какая доля шагов совпадает.
    fn likeness(self, other: Rhythm) -> f32 {
        (0..STEPS).filter(|&k| self.stroke(k) == other.stroke(k)).count() as f32 / STEPS as f32
    }

    /// Насколько ладно это звучит, 0..1. Теория ритма одна на всех, а ухо вносит своё.
    pub(crate) fn harmony(self, ear: Ear) -> f32 {
        let on = self.low | self.high;
        let n = on.count_ones() as f32;
        if n == 0.0 {
            return 0.0;
        }
        let has = |k: u32| self.strikes(k) as u32 as f32;
        // Опора на сильные доли.
        let pulse = ((2.0 * has(0) + 1.5 * has(8) + has(4) + has(12)) / 3.9).min(1.0);
        // Повтор держит внимание, а полный усыпляет.
        let echo = |lag: u32| (0..STEPS).filter(|&k| self.stroke(k) == self.stroke(k + lag)).count() as f32 / 16.0;
        let repeat = 1.0 - (echo(8).max(0.95 * echo(4)) - 0.86).abs() / 0.5;
        // Неожиданное: удар на слабой доле, за которым сильная молчит.
        let surprise: f32 = (0..STEPS)
            .filter(|&k| self.strikes(k))
            .map(|k| {
                let held = (1..4).take_while(|&d| !self.strikes(k + d)).map(|d| WEIGHT[((k + d) % STEPS) as usize]);
                (held.fold(0.0, f32::max) - WEIGHT[k as usize]).max(0.0)
            })
            .sum();
        let run = |wanted: bool| {
            let mut best = 0;
            let mut now = 0;
            for k in 0..2 * STEPS {
                now = if self.strikes(k) == wanted { now + 1 } else { 0 };
                best = best.max(now.min(STEPS));
            }
            best as f32
        };
        // Ни провалов, ни трескотни.
        let even = 1.0 - ((run(false) - 3.0).max(0.0) / 4.0).min(1.0) - ((run(true) - 3.0).max(0.0) / 5.0).min(1.0);
        // Глухие внизу, на опоре, звонкие над ними.
        let heavy = |bits: u16| {
            let hits = (0..16).filter(|k| bits >> k & 1 == 1);
            hits.map(|k| WEIGHT[k]).sum::<f32>() / bits.count_ones().max(1) as f32
        };
        let voices = if self.low == 0 || self.high == 0 { 0.0 } else { heavy(self.low) - heavy(self.high) };
        0.22 * pulse
            + 0.14 * bell(n, ear.density, 2.8)
            + 0.20 * repeat.max(0.0)
            + 0.16 * bell(surprise, ear.surprise, 2.5)
            + 0.13 * even.max(0.0)
            + 0.15 * (voices / 1.5).clamp(0.0, 1.0)
    }

    /// Чуть иначе: сменить удар, сдвинуть его, повернуть круг или повторить половину.
    fn vary(self, seed: u64) -> Self {
        let roll = |salt: i64| noise::hash(seed, salt, 0, 0);
        let (mut new, k) = (self, (roll(1) % 16) as u32);
        match roll(0) % 20 {
            0..=12 => new.set(k, (self.stroke(k) + 1 + roll(2) % 2) % 3),
            13..=15 => {
                let to = if roll(3).is_multiple_of(2) { k + 1 } else { k + 15 };
                let (a, b) = (self.stroke(k), self.stroke(to));
                new.set(k, b);
                new.set(to, a);
            }
            16..=17 => {
                let by = [2, 4, 12, 14][(roll(4) % 4) as usize];
                new = Self { low: self.low.rotate_left(by), high: self.high.rotate_left(by) };
            }
            _ => {
                let half = |bits: u16| (bits & 0xFF) | (bits << 8);
                new = Self { low: half(self.low), high: half(self.high) };
            }
        }
        new
    }
}

/// Ритм, который человек носит в голове.
#[derive(Clone, Copy, Debug)]
pub struct Tune {
    pub beats: Rhythm,
    /// Вариант, который пробуют прямо сейчас.
    pub(crate) draft: Option<Rhythm>,
    /// От кого он пошёл.
    pub by: u32,
    /// Сколько кругов отстучал этот человек.
    pub(crate) bars: u32,
}

impl Settler {
    /// Тянет ли стучать: у каждого своё, 0..1.
    fn musical(&self) -> f32 {
        let joy = if self.is(Trait::Cheerful) || self.is(Trait::Idle) { 0.2 } else { 0.0 };
        (noise::hash01(self.face ^ 397, 0, 0, 0) + joy).min(1.0)
    }

    /// Вкус у каждого свой, а с опытом хочется сложнее.
    pub(crate) fn ear(&self) -> Ear {
        let own = |salt| noise::normal(self.face ^ 401, salt, 0, 0).clamp(-2.0, 2.0);
        let skill = 1.0 - (-(self.tune.map_or(0, |t| t.bars) as f32) / 250.0).exp();
        Ear { density: 6.0 + 2.0 * skill + 0.8 * own(0), surprise: 1.5 + 4.0 * skill + 0.8 * own(1) }
    }

    /// Насколько этот ритм уже приелся.
    fn weary(&self, beats: Rhythm) -> f32 {
        let alike = |old: Rhythm| ((old.likeness(beats) - 0.7) / 0.3).max(0.0);
        self.worn.iter().map(|w| alike(w.0) * w.1).fold(0.0, f32::max).min(0.6)
    }

    pub(crate) fn relishes(&self, beats: Rhythm) -> f32 {
        beats.harmony(self.ear()) - self.weary(beats)
    }

    /// Услышанное понемногу приедается, а забытое снова свежо.
    fn hear(&mut self, beats: Rhythm) {
        for w in &mut self.worn {
            w.1 *= 0.998;
        }
        match self.worn.iter_mut().max_by(|a, b| a.0.likeness(beats).total_cmp(&b.0.likeness(beats))) {
            Some(w) if w.0.likeness(beats) > 0.9 => w.1 += 0.008,
            _ => self.worn.push((beats, 0.008)),
        }
        if self.worn.len() > MEMORY {
            self.worn.sort_by(|a, b| b.1.total_cmp(&a.1));
            // Место уступает самое редкое, кроме только что услышанного.
            let last = self.worn.iter().rposition(|w| w.0 != beats).unwrap_or(0);
            self.worn.remove(last);
        }
    }

    /// Какая доля звучит сейчас.
    pub fn beat(&self) -> u32 {
        self.work.saturating_sub(1) % BAR * STEPS / BAR
    }

    /// Что и по чему сейчас выстукивает, и какой это по счёту круг.
    pub fn drumming(&self) -> Option<(Surface, Rhythm, u32)> {
        let (Some(&crate::Action::Drum(surface)), Some(tune)) = (self.plan.front(), self.tune) else { return None };
        (self.work > 0).then(|| (surface, tune.draft.unwrap_or(tune.beats), (self.work - 1) / BAR))
    }
}

impl World {
    /// Есть ли по чему стучать.
    pub(crate) fn sounds(&self, surface: Surface) -> bool {
        match surface {
            Surface::Log => self.stock(Item::Wood(Cut::Log)) > 0,
            Surface::Pot => self.crock().is_some() && self.pot.is_none(),
            Surface::Cane => self.stock(Item::Cane) > 0,
            Surface::Stone => true,
            Surface::Drum => self.drum.is_some(),
        }
    }

    /// По чему этот человек стал бы стучать из того, что есть.
    pub(crate) fn surface(&self, s: &Settler) -> Surface {
        if self.drum.is_some() {
            return Surface::Drum;
        }
        // Кто узнал ритм, тому нравится гулкое.
        let hollow = |x: &Surface| match x {
            Surface::Pot => 0.5,
            Surface::Log | Surface::Cane => 0.2,
            _ => 0.0,
        };
        let liking = |x: &Surface| {
            let own = noise::hash01(s.face ^ 409, *x as i64, self.whim(s, 419, 2) as i64, 0);
            own + if s.holds(Truth::Beat) { hollow(x) } else { 0.0 }
        };
        Surface::ALL
            .into_iter()
            .filter(|&x| self.sounds(x))
            .max_by(|a, b| liking(a).total_cmp(&liking(b)))
            .unwrap_or(Surface::Stone)
    }

    pub(crate) fn weigh_rhythm(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if s.goal == Goal::Drum {
            return options.push((s.goal, 0.5));
        }
        if s.carry.is_some() || self.is_high() {
            return;
        }
        // Под складный стук ноги сами идут в пляс.
        let heard = self.settlers.iter().filter(|o| o.id != s.id && o.pos.distance(s.pos) <= SIGHT);
        if let Some((surface, beats, _)) = heard.filter_map(Settler::drumming).next() {
            let pull = surface.depth();
            if s.relishes(beats) + pull > 0.6
                && let Some(dance) = PASTIMES.iter().position(|p| p.verb == "плясать")
            {
                options.push((Goal::Pastime(dance as u8), 0.14 + pull + 0.35 * s.boredom / 100.0));
            }
            return;
        }
        let rested = s.drummed_at.is_none_or(|at| self.tick > at + REST);
        let quiet = s.merry() || !self.would_disturb(s);
        if !rested || !quiet || s.fatigue > 70.0 || self.others_after(i, |g| g == Goal::Drum) > 0.0 {
            return;
        }
        let pull = s.musical();
        let known = s.holds(Truth::Beat);
        // Пока не слышали, что из стука выходит, стучат лишь те, кому это в радость.
        if !known && pull < 0.5 {
            return;
        }
        let feast = if self.tick < self.feast_until { 0.12 } else { 0.0 };
        let pull = pull + if self.drum.is_some() { 0.2 } else { 0.0 };
        options.push((Goal::Drum, (0.10 + 0.45 * s.boredom / 100.0) * (0.5 + pull) + feast));
    }

    /// Сколько кругов простучит за раз.
    pub(crate) fn bars(&self, s: &Settler) -> u32 {
        8 + (10.0 * s.musical()) as u32
    }

    /// Взяться за стук. У кого ритма ещё нет, тот бьёт как попало.
    pub(crate) fn strike_up(&mut self, i: usize) {
        let seed = self.seed ^ noise::hash(421, self.settlers[i].id as i64, self.tick as i64, 0);
        let s = &mut self.settlers[i];
        s.drummed_at = Some(self.tick);
        let by = s.id;
        s.tune.get_or_insert_with(|| Tune { beats: Rhythm::noise(seed), draft: None, by, bars: 0 }).draft = None;
        self.stats.jams += 1;
    }

    /// Круг отзвучал: его услышали все вокруг, и стучавший решает, что оставить.
    pub(crate) fn turn_around(&mut self, i: usize, surface: Surface) {
        let Some(mut tune) = self.settlers[i].tune else { return };
        let played = tune.draft.unwrap_or(tune.beats);
        for j in 0..self.settlers.len() {
            let (o, s) = (&self.settlers[j], &self.settlers[i]);
            if j != i && !o.asleep() && self.loudness(s.din(), s.pos, o.pos) > 0.15 {
                self.listen_to(j, played, surface);
            }
        }
        let s = &mut self.settlers[i];
        if let Some(draft) = tune.draft.take()
            && s.relishes(draft) >= s.relishes(tune.beats)
        {
            if draft != tune.beats {
                // Переделанное до неузнаваемости становится своим.
                tune.by = if draft.likeness(tune.beats) < 0.8 { s.id } else { tune.by };
            }
            tune.beats = draft;
        }
        s.hear(played);
        s.boredom = (s.boredom - 3.0).max(0.0);
        tune.bars += 1;
        // Пока не ладится, пробуют через раз, а сложившееся лишь украшают в конце четвёрки.
        let fine = s.relishes(tune.beats) > GROOVE;
        if if fine { tune.bars % 4 == 3 } else { tune.bars % 2 == 1 } {
            let seed = self.seed ^ noise::hash(431, s.id as i64, self.tick as i64, 0);
            // Приевшееся перекраивают смелее.
            let moves = 1 + (s.weary(tune.beats) * 6.0) as u64;
            tune.draft = Some((0..moves).fold(tune.beats, |r, k| r.vary(seed.wrapping_add(k))));
        }
        s.tune = Some(tune);
        if tune.beats.harmony(Ear { density: 7.0, surprise: 3.0 }) > GROOVE && !s.holds(Truth::Beat) {
            s.speech = Some(("Слышите? Складно!", self.tick + 50));
            self.discover(i, Truth::Beat, "опыт");
        }
    }

    /// Ладный стук радует, надоевший и бестолковый раздражают.
    fn listen_to(&mut self, j: usize, beats: Rhythm, surface: Surface) {
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        let grumbles = noise::hash01(self.seed ^ 433, now as i64, j as i64, 0) < 0.06;
        let s = &mut self.settlers[j];
        let (joy, weary) = (s.relishes(beats) + surface.depth(), s.weary(beats));
        s.hear(beats);
        s.tapped |= surface == Surface::Pot;
        s.boredom = (s.boredom - 2.0 * joy.max(0.0)).max(0.0);
        let line = match () {
            _ if joy > 0.65 => {
                s.feel(("складный ритм", 6.0), until);
                return;
            }
            _ if weary > 0.3 => {
                s.feel(("приевшийся ритм", -2.0), until);
                "Опять одно и то же…"
            }
            _ if joy < 0.45 => {
                s.feel(("стук без склада", -2.0), until);
                "Что за грохот?"
            }
            _ => return,
        };
        if grumbles && s.speech.is_none() {
            s.speech = Some((line, now + 40));
        }
    }

    /// Отстучав, смотришь: кто-то уже повторяет. Точно повторить не выходит.
    pub(crate) fn pass_on(&mut self, i: usize) {
        self.settlers[i].drummed_at = Some(self.tick);
        let (Some(tune), pos) = (self.settlers[i].tune, self.settlers[i].pos) else { return };
        let name = self.settlers[i].name;
        for j in 0..self.settlers.len() {
            let seed = self.seed ^ noise::hash(439, j as i64, self.tick as i64, 0);
            let s = &mut self.settlers[j];
            let near = j != i && !s.asleep() && s.pos.distance(pos) <= SIGHT;
            let better = |s: &Settler| s.tune.is_none_or(|t| s.relishes(tune.beats) > s.relishes(t.beats) + 0.05);
            if !near
                || s.relishes(tune.beats) < 0.65
                || !better(s)
                || noise::hash01(seed, 1, 0, 0) > 0.2 + 0.5 * s.musical()
            {
                continue;
            }
            let bars = s.tune.map_or(0, |t| t.bars);
            s.tune = Some(Tune { beats: tune.beats.vary(seed), draft: None, by: tune.by, bars });
            self.stats.tunes += 1;
            let pupil = self.settlers[j].name;
            self.log(format!("{pupil} перенимает ритм: {name}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Ear = Ear { density: 7.0, surprise: 3.0 };

    /// Доиграться от случайного стука, меняя по удару.
    fn practice(seed: u64, tries: u64) -> Rhythm {
        (0..tries).fold(Rhythm::noise(seed), |best, k| {
            let next = best.vary(seed ^ ((k + 1) * 7919));
            if next.harmony(PLAIN) >= best.harmony(PLAIN) { next } else { best }
        })
    }

    #[test]
    fn practice_turns_noise_into_a_groove() {
        let mean = |tries| (0..200).map(|s| practice(s, tries).harmony(PLAIN)).sum::<f32>() / 200.0;
        let (raw, some, much) = (mean(0), mean(20), mean(200));
        assert!(raw < 0.6 && some > raw + 0.08 && much > 0.85 && much > some, "{raw} {some} {much}");
        // Путь у каждого свой, и приходят не к одному и тому же.
        let mut all: Vec<_> = (0..50).map(|s| practice(s, 200)).collect();
        all.sort_by_key(|r| (r.low, r.high));
        all.dedup();
        assert!(all.len() > 35, "{}", all.len());
    }

    #[test]
    fn theory_prefers_music_to_a_racket() {
        // Глухой на раз и девять, звонкий на пять и тринадцать, и одна доля между ними.
        let song = Rhythm { low: 1 | 1 << 8 | 1 << 11, high: 1 << 4 | 1 << 12 | 1 << 6 | 1 << 14 };
        let all = Rhythm { low: 0, high: u16::MAX };
        let heap = Rhythm { low: 0b110, high: 0b111000 };
        assert!(song.harmony(PLAIN) > 0.75, "{}", song.harmony(PLAIN));
        assert!(all.harmony(PLAIN) < 0.55 && heap.harmony(PLAIN) < 0.5 && Rhythm::default().harmony(PLAIN) == 0.0);
    }
}
