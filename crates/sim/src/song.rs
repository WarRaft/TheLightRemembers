//! Песня под стук. Кто-то стучит, а кто-то рядом начинает тянуть голосом, сперва как попало.
//!
//! Напев складывается так же, как ритм: поющий меняет по ноте и оставляет то, что ложится на слух
//! лучше. Хорошо, когда ноты падают на удары, голос идёт шагами, а не скачет, и напев кончается
//! на опоре. Спетое много раз приедается, поэтому напев понемногу меняется.
//!
//! Слова у песни простые: про свет, огонь, тьму, дом, а чаще про тех, кого больше нет. Напев
//! перенимают вместе со словами, и так ушедших помнят даже те, кто их не застал.

use crate::craft::SIGHT;
use crate::rhythm::{BAR, Rhythm, STEPS};
use crate::{Action, Goal, Settler, World, noise};

/// Нот в круге: по одной на две доли.
pub const NOTES: usize = 8;
/// Высота ступеней пятиступенного лада в полутонах. Нулевая ступень — молчание.
pub const SCALE: [f32; 9] = [0.0, 0.0, 2.0, 4.0, 7.0, 9.0, 12.0, 14.0, 16.0];
/// С этого напев считают сложившимся.
const GROOVE: f32 = 0.74;
/// Сколько тиков не тянет петь снова.
const REST: u64 = 1_800;
const FEELING_TICKS: u64 = 1_500;

/// Восемь нот на круг стука. Ступени 1 и 6 — опора, нижняя и верхняя.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Melody {
    pub notes: [u8; NOTES],
}

/// Чего ждёт это ухо от напева.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taste {
    range: f32,
    breath: f32,
}

fn bell(x: f32, mid: f32, wide: f32) -> f32 {
    (-((x - mid) / wide).powi(2)).exp()
}

impl Melody {
    /// Как попало.
    fn noise(seed: u64) -> Self {
        let roll = |k: usize| noise::hash(seed, k as i64, 0, 0);
        Melody { notes: std::array::from_fn(|k| if roll(k) % 7 == 0 { 0 } else { 1 + (roll(k) / 7 % 8) as u8 }) }
    }

    fn sung(self) -> Vec<(usize, u8)> {
        self.notes.iter().enumerate().filter(|n| *n.1 > 0).map(|(k, &n)| (k, n)).collect()
    }

    /// Насколько ладно звучит, 0..1. Под стук ещё важно, чтобы ноты падали на удары.
    pub(crate) fn harmony(self, taste: Taste, beats: Option<Rhythm>) -> f32 {
        let sung = self.sung();
        let n = sung.len();
        if n < 2 {
            return 0.0;
        }
        let notes = self.notes;
        // Начинают с опоры на сильной доле, а кончают дома.
        let home = match sung[n - 1].1 {
            1 | 6 => 1.0,
            4 => 0.4,
            _ => 0.0,
        };
        let start = match notes[0] {
            1 | 4 | 6 => 1.0,
            0 => 0.0,
            _ => 0.6,
        };
        // Голос идёт шагами, а скачок тут же гасят шагом назад.
        let moves: Vec<i32> = sung.windows(2).map(|w| w[1].1 as i32 - w[0].1 as i32).collect();
        let smooth = (0..moves.len())
            .map(|k| match moves[k].abs() {
                0 => 0.7,
                1 => 1.0,
                2 => 0.7,
                _ => match moves.get(k + 1) {
                    Some(&back) if back.abs() <= 1 && back.signum() == -moves[k].signum() => 0.5,
                    _ => 0.0,
                },
            })
            .sum::<f32>()
            / moves.len() as f32;
        let (low, high) = sung.iter().fold((9, 0), |(l, h), x| (l.min(x.1), h.max(x.1)));
        let range = bell((high - low) as f32, taste.range, 1.8);
        // Перекличка: вторая половина начинается как первая, а кончается иначе.
        let call = (0..3).filter(|&k| notes[k] == notes[k + 4]).count() as f32 / 3.0;
        let echo = call * if notes[3] != notes[7] { 1.0 } else { 0.4 };
        // На одной ноте не споёшь.
        let mut pitches: Vec<u8> = sung.iter().map(|x| x.1).collect();
        pitches.sort_unstable();
        pitches.dedup();
        let variety = ((pitches.len() as f32 - 1.0) / 3.0).min(1.0);
        // Нужно где-то вдохнуть.
        let breath = bell((NOTES - n) as f32, taste.breath, 1.4);
        let fit = beats.map_or(0.6, |b| sung.iter().filter(|x| b.strikes(2 * x.0 as u32)).count() as f32 / n as f32);
        0.15 * home
            + 0.08 * start
            + 0.20 * smooth
            + 0.11 * range
            + 0.15 * echo
            + 0.10 * variety
            + 0.08 * breath
            + 0.13 * fit
    }

    /// Чуть иначе: сдвинуть ноту, смолчать или запеть, поменять соседние, повторить начало, сдвинуть весь напев.
    pub(crate) fn vary(self, seed: u64) -> Self {
        let roll = |salt: i64| noise::hash(seed, salt, 0, 0);
        let (mut new, k) = (self, (roll(1) % NOTES as u64) as usize);
        let up = roll(2).is_multiple_of(2);
        match roll(0) % 20 {
            0..=9 => {
                new.notes[k] = match self.notes[k] {
                    0 => 1 + (roll(3) % 8) as u8,
                    n if up => (n + 1).min(8),
                    n => (n - 1).max(1),
                }
            }
            10..=12 => new.notes[k] = if self.notes[k] == 0 { 1 + (roll(3) % 8) as u8 } else { 0 },
            13..=14 => new.notes.swap(k, (k + 1) % NOTES),
            15..=16 => new.notes.copy_within(0..3, 4),
            _ => {
                let fits = self.sung().iter().all(|x| if up { x.1 < 8 } else { x.1 > 1 });
                for n in new.notes.iter_mut().filter(|n| **n > 0 && fits) {
                    *n = if up { *n + 1 } else { *n - 1 };
                }
            }
        }
        new
    }
}

/// О чём песня.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Fire,
    Dark,
    Home,
    Drum,
    /// Память о том, кого больше нет.
    Fallen(&'static str),
}

impl Theme {
    pub fn line(self) -> &'static str {
        match self {
            Theme::Light => "Ой, светлым-светло…",
            Theme::Fire => "Гори, огонёк, не гасни…",
            Theme::Dark => "Тьма за кругом, а мы в кругу…",
            Theme::Home => "Где свет, там и дом…",
            Theme::Drum => "Бей, барабан, буди огонь…",
            Theme::Fallen(_) => "Свет помнит тебя…",
        }
    }
}

/// Что звучит из уст прямо сейчас.
#[derive(Clone, Copy, Debug)]
pub struct Singing {
    pub melody: Melody,
    /// Высота голоса.
    pub pitch: f32,
    /// Какой по счёту круг.
    pub bar: u32,
    /// Кому подпевает, если поёт под стук.
    pub lead: Option<u32>,
    /// Насколько громко: колыбельную поют тише всего.
    pub loud: f32,
    /// Звучит ли нота на этой доле или поющий вдыхает.
    pub note: bool,
    /// О ком поёт у столбика или у огня.
    pub post: Option<u32>,
}

/// Напев, который человек носит в голове.
#[derive(Clone, Copy, Debug)]
pub struct Song {
    pub melody: Melody,
    pub(crate) draft: Option<Melody>,
    /// От кого он пошёл.
    pub by: u32,
    pub theme: Theme,
    /// Сколько раз спет этим человеком и сколько раз подряд без перемен.
    pub(crate) verses: u32,
    pub(crate) stale: u32,
}

impl Settler {
    /// Вкус к напевам у каждого свой.
    pub(crate) fn tuneful(&self) -> Taste {
        let own = |salt| noise::normal(self.face ^ 449, salt, 0, 0).clamp(-2.0, 2.0);
        Taste { range: 4.0 + 1.0 * own(0), breath: 1.5 + 0.6 * own(1) }
    }

    /// Насколько по душе напев. Свой, спетый много раз подряд, приедается.
    pub(crate) fn fancies(&self, melody: Melody, beats: Option<Rhythm>) -> f32 {
        let stale = self.song.filter(|s| s.melody == melody).map_or(0, |s| s.stale);
        melody.harmony(self.tuneful(), beats) - 0.15 * (1.0 - (-(stale as f32) / 30.0).exp())
    }

    /// Высота голоса: у каждого своя.
    pub fn voice(&self) -> f32 {
        105.0 * 2f32.powf(1.15 * noise::hash01(self.face ^ 457, 0, 0, 0))
    }

    /// Что сейчас поёт и как: под стук, вполголоса за работой, колыбельную или у столбика.
    pub fn singing(&self) -> Option<Singing> {
        // У огня поют не своё, а то, что помнят.
        if let Some(&Action::Recall(id)) = self.plan.front()
            && self.work > 0
        {
            let r = self.recalled(id)?;
            let note = r.melody.notes[((self.work - 1) % BAR * STEPS / BAR / 2) as usize % NOTES] > 0;
            let (pitch, bar) = (self.voice(), (self.work - 1) / BAR);
            let loud = if self.undertone { 0.4 } else { 0.8 };
            return Some(Singing { melody: r.melody, pitch, bar, lead: None, loud, note, post: Some(id) });
        }
        let song = self.song?;
        let (clock, lead, loud) = match self.plan.front() {
            Some(&Action::Chant(lead)) if self.work > 0 => (self.work, Some(lead), 1.0),
            Some(&Action::Lull(_)) if self.work > 0 => (self.work, None, 0.35),
            Some(&Action::Cure(_, _, crate::Remedy::Chant)) if self.work > 0 => (self.work, None, 0.6),
            Some(&Action::Remember(_)) if self.hum > 0 => (self.hum, None, 0.8),
            Some(&Action::Unearth(_)) if self.watch_song().is_some() => (self.watch_song().unwrap_or(1), None, 0.7),
            _ if self.hum > 0 => (self.hum, None, 0.5),
            _ => return None,
        };
        let melody = song.draft.unwrap_or(song.melody);
        let step = (clock - 1) % BAR * STEPS / BAR;
        let note = melody.notes[(step / 2) as usize % NOTES] > 0;
        let post = match self.plan.front() {
            Some(&Action::Remember(id)) => Some(id),
            _ => None,
        };
        Some(Singing { melody, pitch: self.voice(), bar: (clock - 1) / BAR, lead, loud, note, post })
    }
}

impl World {
    /// Кому этот человек подпевает, если тот ещё стучит.
    pub(crate) fn chant_lead(&self, i: usize) -> Option<usize> {
        let Goal::Chant(id) = self.settlers[i].goal else { return None };
        self.settlers.iter().position(|o| o.id == id && o.goal == Goal::Drum && o.drumming().is_some())
    }

    /// Кто подпевает этому человеку.
    pub(crate) fn singer_of(&self, i: usize) -> Option<usize> {
        let id = self.settlers[i].id;
        self.settlers.iter().position(|o| o.goal == Goal::Chant(id) && o.singing().is_some())
    }

    /// Под ладный стук тянет запеть. Петь умеют все, а нравится не каждому.
    pub(crate) fn weigh_song(&self, i: usize, lead: &Settler, beats: Rhythm, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let taken = self.settlers.iter().any(|x| x.goal == Goal::Chant(lead.id));
        let rested = s.sang_at.is_none_or(|at| self.tick > at + REST);
        if taken || !rested || s.musical() < 0.15 || s.relishes(beats) < 0.5 || s.fatigue > 80.0 {
            return;
        }
        let own = if s.song.is_some() { 0.1 } else { 0.0 };
        options.push((Goal::Chant(lead.id), 0.14 + 0.3 * s.ardour + 0.3 * s.boredom / 100.0 + own));
    }

    /// О чём сложится новая песня: чаще всего о тех, кого не стало.
    fn theme(&self, i: usize) -> Theme {
        let roll = |salt| noise::hash(self.seed ^ 461, self.settlers[i].id as i64, self.tick as i64, salt);
        if let Some(f) = self.fallen.last()
            && roll(0) % 10 < 6
        {
            return Theme::Fallen(f.name);
        }
        let mut themes = vec![Theme::Light, Theme::Fire, Theme::Dark, Theme::Home];
        if self.yard.drum.is_some() {
            themes.push(Theme::Drum);
        }
        themes[(roll(1) % themes.len() as u64) as usize]
    }

    /// Запеть. У кого напева ещё нет, тот тянет как попало.
    pub(crate) fn strike_song(&mut self, i: usize) {
        let seed = self.seed ^ noise::hash(463, self.settlers[i].id as i64, self.tick as i64, 0);
        let theme = self.theme(i);
        let s = &mut self.settlers[i];
        s.sang_at = Some(self.tick);
        let by = s.id;
        let song = Song { melody: Melody::noise(seed), draft: None, by, theme, verses: 0, stale: 0 };
        s.song.get_or_insert(song).draft = None;
    }

    /// Круг спет: поющий решает, что оставить.
    pub(crate) fn sing_round(&mut self, i: usize, beats: Option<Rhythm>) {
        let (now, name) = (self.tick, self.settlers[i].name);
        let s = &mut self.settlers[i];
        let Some(mut song) = s.song else { return };
        let liking = |s: &Settler, m: Melody| s.fancies(m, beats);
        s.hush = (s.hush - 6.0).max(0.0);
        s.ardour = (s.ardour + 0.01 * s.musical()).min(1.0);
        s.boredom = (s.boredom - 3.0).max(0.0);
        let was = liking(s, song.melody) > GROOVE;
        match song.draft.take() {
            Some(draft) if draft != song.melody && liking(s, draft) >= liking(s, song.melody) => {
                // Переделанное до неузнаваемости становится своим, а слова остаются.
                let same = (0..NOTES).filter(|&k| draft.notes[k] == song.melody.notes[k]).count();
                song.by = if same < 5 { s.id } else { song.by };
                (song.melody, song.stale) = (draft, song.stale / 2);
            }
            _ => song.stale += 1,
        }
        song.verses += 1;
        let fine = liking(s, song.melody) > GROOVE;
        if if fine { song.verses % 4 == 3 } else { song.verses % 2 == 1 } {
            let seed = self.seed ^ noise::hash(467, s.id as i64, now as i64, 0);
            song.draft = Some(song.melody.vary(seed));
        }
        if song.verses % 4 == 1 && s.speech.is_none() {
            s.speech = Some((song.theme.line(), now + BAR as u64 * 2));
        }
        s.song = Some(song);
        if fine && !was {
            self.log(format!("{name}: напев сложился"));
        }
    }

    /// Допели: кто слушал, может унести напев с собой вместе со словами.
    pub(crate) fn pass_song(&mut self, i: usize, feeling: Option<(&'static str, f32)>) {
        self.settlers[i].sang_at = Some(self.tick);
        let tick = self.tick;
        let s = &mut self.settlers[i];
        if let Some(feeling) = feeling {
            s.feel(feeling, tick + FEELING_TICKS);
        }
        let (Some(song), pos, name) = (s.song, s.pos, s.name) else { return };
        let take = self.odds(crate::odds::Chance::TakeUp);
        for j in 0..self.settlers.len() {
            let seed = self.seed ^ noise::hash(469, j as i64, self.tick as i64, 0);
            let s = &mut self.settlers[j];
            let near = j != i && !s.asleep() && s.pos.distance(pos) <= SIGHT;
            let theirs = s.fancies(song.melody, None);
            let better = s.song.is_none_or(|t| theirs > s.fancies(t.melody, None) + 0.05);
            if !near || theirs < 0.62 || !better || noise::hash01(seed, 1, 0, 0) > take * (0.4 + s.musical()) {
                continue;
            }
            let melody = song.melody.vary(seed);
            s.song = Some(Song { melody, draft: None, verses: s.song.map_or(0, |t| t.verses), stale: 0, ..song });
            self.stats.songs += 1;
            let pupil = self.settlers[j].name;
            self.log(format!("{pupil} перенимает напев «{}» ({name})", song.theme.line().trim_end_matches('…')));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Taste = Taste { range: 4.0, breath: 1.5 };
    const BEAT: Rhythm = Rhythm { low: 1 | 1 << 8, high: 1 << 4 | 1 << 12 | 1 << 6 | 1 << 14 };

    fn practice(seed: u64, tries: u64, beats: Option<Rhythm>) -> Melody {
        (0..tries).fold(Melody::noise(seed), |best, k| {
            let next = best.vary(seed ^ ((k + 1) * 7919));
            if next.harmony(PLAIN, beats) >= best.harmony(PLAIN, beats) { next } else { best }
        })
    }

    #[test]
    fn practice_turns_wailing_into_a_tune() {
        let mean =
            |tries| (0..200).map(|s| practice(s, tries, Some(BEAT)).harmony(PLAIN, Some(BEAT))).sum::<f32>() / 200.0;
        let (raw, some, much) = (mean(0), mean(20), mean(300));
        assert!(raw < 0.55 && some > raw + 0.1 && much > 0.8 && much > some, "{raw} {some} {much}");
        // Напевы выходят разные.
        let mut all: Vec<_> = (0..50).map(|s| practice(s, 300, Some(BEAT))).collect();
        all.sort_by_key(|m| m.notes);
        all.dedup();
        assert!(all.len() > 30, "{}", all.len());
    }

    #[test]
    fn a_tune_walks_comes_home_and_falls_on_the_beat() {
        let tune = Melody { notes: [1, 2, 3, 0, 1, 2, 3, 1] };
        let leaps = Melody { notes: [7, 1, 8, 2, 6, 1, 8, 3] };
        let drone = Melody { notes: [3; 8] };
        let (good, bad, dull) = (tune.harmony(PLAIN, None), leaps.harmony(PLAIN, None), drone.harmony(PLAIN, None));
        assert!(good > bad + 0.25 && good > dull + 0.2, "{good} {bad} {dull}");
        // Под стук лучше, когда ноты на ударах.
        let on = Melody { notes: [1, 0, 2, 3, 1, 0, 2, 1] };
        let off = Melody { notes: [0, 1, 0, 2, 0, 3, 0, 1] };
        assert!(on.harmony(PLAIN, Some(BEAT)) > off.harmony(PLAIN, Some(BEAT)));
    }
}
