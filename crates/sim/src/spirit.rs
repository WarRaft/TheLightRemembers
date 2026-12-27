//! Душевная погода. Бывает тяжело и без причины: у каждого свои приливы хандры,
//! у одних едва заметные, у других глубокие. Кто полюбил музыку, начинает по ней тосковать.
//!
//! Справляются по-разному: музыкой, выпивкой, разговором, любимым делом или побыв одни.
//! Что помогает именно тебе, заранее не знает никто. Это узнают на себе, и в следующий раз,
//! когда станет тяжело, берутся за то, что помогло.

use std::f32::consts::TAU;

use crate::pursuit::Pursuit;
use crate::social::PASTIMES;
use crate::{Goal, Settler, World, noise};

/// С этого напряжения ищут, как полегчать.
const HEAVY: f32 = 30.0;
/// Столько тиков нужно провести за делом, чтобы понять, помогает ли оно.
const NOTICE: u32 = 200;
/// Как быстро зарастает тоска по музыке у того, кто её любит, за тик.
const LONGING: f32 = 100.0 / 7_000.0;
/// Сколько тиков действует просьба сыграть.
const ENCORE_TICKS: u64 = 900;
const MOOD_TICKS: u64 = 150;
/// Впечатления от душевной погоды: напряжение от них уже посчитано здесь.
pub(crate) const WEATHER: [&str; 2] = ["тяжело на душе", "давно не было музыки"];

/// Чем можно себе помочь.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solace {
    Music,
    Drink,
    Company,
    Work,
    Solitude,
}

impl Solace {
    pub const ALL: [Solace; 5] = [Solace::Music, Solace::Drink, Solace::Company, Solace::Work, Solace::Solitude];

    pub fn label(self) -> &'static str {
        ["музыка", "выпивка", "разговоры", "любимое дело", "побыть одному"][self as usize]
    }

    /// К чему относится это занятие для этого человека.
    pub fn of(goal: Goal, s: &Settler) -> Option<Solace> {
        let singing = |p: u8| matches!(PASTIMES[p as usize].verb, "петь" | "плясать");
        Some(match goal {
            Goal::Drum | Goal::Join(_) | Goal::Chant(_) | Goal::Recall(_) => Solace::Music,
            Goal::Pastime(p) if singing(p) => Solace::Music,
            Goal::Quaff => Solace::Drink,
            Goal::Talk(..) | Goal::Gathering | Goal::Tale(_) => Solace::Company,
            Goal::Alone => Solace::Solitude,
            _ => {
                let p = Pursuit::of(goal)?;
                let work = !matches!(p, Pursuit::Leisure | Pursuit::Company | Pursuit::Roaming);
                return (work && s.leanings()[0] == p).then_some(Solace::Work);
            }
        })
    }
}

impl Settler {
    /// Насколько это помогает именно ему. Узнать можно только на себе.
    pub(crate) fn efficacy(&self, k: Solace) -> f32 {
        (1.0 + 0.5 * noise::normal(self.face ^ 467, k as i64, 0, 0)).clamp(0.1, 1.9)
    }

    /// Переменчивость: у одних хандра едва заметна, у других глубока. 0..1.
    pub fn temper(&self) -> f32 {
        noise::hash01(self.face ^ 479, 0, 0, 0)
    }

    /// Насколько сейчас тяжело на душе без всякой причины, 0..1.
    pub fn gloom(&self, now: u64) -> f32 {
        let own = |salt| noise::hash01(self.face ^ 487, salt, 0, 0);
        let slow = 1.0 / (7_000.0 + 8_000.0 * own(0));
        let t = now as f32;
        let wave = 0.6 * (t * TAU * slow + TAU * own(1)).sin() + 0.4 * (t * TAU * slow * 2.7 + TAU * own(2)).sin();
        // Глубже всего проваливаются самые переменчивые.
        let floor = 0.5 - 0.5 * self.temper();
        ((wave - floor) / (1.0 - floor).max(0.2)).clamp(0.0, 1.0)
    }

    /// Чего ждёт от занятия, когда тяжело: проверенное или неизведанное.
    fn hope(&self, k: Solace) -> f32 {
        self.solace[k as usize].unwrap_or(0.75 + 0.3 * self.curiosity())
    }

    /// Что помогает, а что нет, по собственному опыту.
    pub fn solace_known(&self) -> impl Iterator<Item = (Solace, f32)> + '_ {
        Solace::ALL.into_iter().filter_map(|k| self.solace[k as usize].map(|e| (k, e)))
    }

    /// Тоскует ли по музыке.
    pub fn misses_music(&self) -> bool {
        self.ardour > 0.25 && self.hush > 55.0
    }
}

impl World {
    /// Хандра, тоска по музыке и то, как они отпускают.
    pub(crate) fn weather(&mut self, i: usize) {
        let now = self.tick;
        let s = &mut self.settlers[i];
        if s.asleep() {
            return;
        }
        let gloom = s.gloom(now);
        s.hush = (s.hush + LONGING * s.ardour).min(100.0);
        let mut load = 0.026 * gloom;
        if s.misses_music() {
            load += 0.000_5 * (s.hush - 55.0);
        }
        // Занятие, которое помогает, снимает напряжение быстрее, чем время.
        if s.strain > HEAVY
            && let Some(k) = Solace::of(s.goal, s).filter(|_| s.work > 0)
        {
            let eff = s.efficacy(k);
            load -= 0.03 * eff;
            let seen = &mut s.trials[k as usize];
            *seen += 1;
            if *seen == NOTICE && s.solace[k as usize].is_none() {
                s.solace[k as usize] = Some(eff);
                let line = if eff >= 1.0 {
                    "Отпускает понемногу…"
                } else {
                    "Нет, не помогает"
                };
                s.speech = Some((line, now + 40));
            }
        }
        s.strain = (s.strain + load * s.frailty_now()).clamp(0.0, 100.0);
        if !now.is_multiple_of(50) {
            return;
        }
        let until = now + MOOD_TICKS;
        if gloom > 0.15 {
            s.feel((WEATHER[0], -(8.0 + 24.0 * gloom)), until);
        }
        if s.misses_music() {
            s.feel((WEATHER[1], -(s.hush - 50.0) / 6.0), until);
        }
    }

    /// Когда тяжело, тянет к тому, что помогало, и прочь от того, что не помогло.
    pub(crate) fn seek_solace(&self, s: &Settler, options: &mut [(Goal, f32)]) {
        if s.strain <= HEAVY {
            return;
        }
        let need = 0.45 * (s.strain - HEAVY) / (100.0 - HEAVY);
        for (goal, score) in options.iter_mut().filter(|o| o.1 < 1.0) {
            if let Some(k) = Solace::of(*goal, s) {
                *score = (*score + need * (s.hope(k) - 0.6)).max(0.0);
            }
        }
    }

    /// Побыть одному и попросить сыграть.
    pub(crate) fn weigh_spirit(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        match s.goal {
            Goal::Alone | Goal::Encore(_) => return options.push((s.goal, 0.5)),
            _ if s.carry.is_some() => return,
            _ => {}
        }
        if s.strain > HEAVY {
            options.push((Goal::Alone, 0.12));
        }
        // Кто сам не играет, просит того, кто умеет.
        let longing = s.ardour * s.hush / 100.0;
        let player = |o: &&Settler| {
            o.id != s.id && o.tune.is_some() && !o.asleep() && o.carry.is_none() && o.drumming().is_none()
        };
        let asked = self.settlers.iter().any(|o| o.encore.is_some_and(|e| e.1 > self.tick));
        if s.misses_music()
            && !asked
            && s.drumming().is_none()
            && let Some(o) = self.settlers.iter().filter(player).min_by_key(|o| o.pos.distance(s.pos))
        {
            options.push((Goal::Encore(o.id), 0.12 + 0.4 * longing));
        }
    }

    /// Попросили сыграть.
    pub(crate) fn ask_encore(&mut self, i: usize, id: u32) -> bool {
        let (me, now) = (self.settlers[i].id, self.tick);
        let Some(j) = self.settlers.iter().position(|o| o.id == id) else { return false };
        self.settlers[i].speech = Some(("Сыграй, а?", now + 40));
        self.settlers[j].encore = Some((me, now + ENCORE_TICKS));
        self.stats.encores += 1;
        true
    }

    /// Музыка понравилась: её начинают любить и скучать по ней меньше.
    pub(crate) fn delight(&mut self, j: usize, joy: f32) {
        let s = &mut self.settlers[j];
        s.hush = (s.hush - 6.0).max(0.0);
        if joy > 0.65 {
            s.ardour = (s.ardour + 0.02 * (0.3 + s.musical())).min(1.0);
        }
    }
}
