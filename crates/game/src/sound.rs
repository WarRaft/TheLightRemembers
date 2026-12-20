//! Звук. Записей нет: каждый удар считается из того, по чему бьют, поэтому одинаковое с виду
//! и звучит одинаково. Круг ритма собирается целиком, чтобы кадры не сбивали доли.

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};
use macroquad::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use tlr_sim::rhythm::{BAR, Rhythm, STEPS, Surface};
use tlr_sim::{World, noise, world};

const RATE: f32 = 44_100.0;
/// Сколько секунд длится круг. На ускоренном времени он не ускоряется: стук остаётся стуком.
const SPAN: f32 = BAR as f32 / world::TICKS_PER_SECOND as f32;
/// Последнему удару дают дозвучать.
const TAIL: f32 = 0.35;

/// Призвук: высота, громкость и за сколько секунд затухает.
type Mode = (f32, f32, f32);

/// Из чего складывается удар: призвуки и шорох касания.
fn voice(surface: Surface, deep: bool) -> (&'static [Mode], f32) {
    match (surface, deep) {
        // Бревно глухое и короткое.
        (Surface::Log, true) => (&[(88.0, 1.0, 0.11), (171.0, 0.45, 0.06), (392.0, 0.16, 0.03)], 0.16),
        (Surface::Log, false) => (&[(318.0, 0.75, 0.045), (742.0, 0.35, 0.025)], 0.30),
        // Горшок гудит нутром, а край у него звенит.
        (Surface::Pot, true) => (&[(142.0, 1.0, 0.20), (287.0, 0.22, 0.10)], 0.07),
        (Surface::Pot, false) => (&[(655.0, 0.50, 0.15), (1_568.0, 0.26, 0.09), (2_710.0, 0.12, 0.05)], 0.10),
        // Бамбук полый.
        (Surface::Cane, true) => (&[(262.0, 0.90, 0.09), (784.0, 0.25, 0.04)], 0.12),
        (Surface::Cane, false) => (&[(523.0, 0.75, 0.07), (1_420.0, 0.28, 0.03)], 0.16),
        // Кожа гудит низко и долго, а у края хлопает.
        (Surface::Drum, true) => (&[(94.0, 1.15, 0.19), (150.0, 0.50, 0.11), (201.0, 0.28, 0.08)], 0.10),
        (Surface::Drum, false) => (&[(248.0, 0.70, 0.07), (396.0, 0.42, 0.05), (640.0, 0.22, 0.03)], 0.28),
        // Камень щёлкает.
        (Surface::Stone, true) => (&[(610.0, 0.60, 0.030), (1_330.0, 0.40, 0.020)], 0.34),
        (Surface::Stone, false) => (&[(1_240.0, 0.55, 0.022), (2_890.0, 0.40, 0.014)], 0.30),
    }
}

/// Круг в отсчётах. Хмельной сбивается с доли.
fn render(surface: Surface, beats: Rhythm, sway: u32) -> Vec<f32> {
    let mut out = vec![0.0; ((SPAN + TAIL) * RATE) as usize];
    let step = SPAN / STEPS as f32;
    for k in (0..STEPS).filter(|&k| beats.strikes(k)) {
        let own = |salt| noise::hash01(sway as u64 + 1, k as i64, salt, 0);
        let late = if sway == 0 { 0.004 * own(0) } else { 0.030 * sway as f32 * own(0) };
        // На сильной доле бьют сильнее.
        let accent = match k % 8 {
            0 => 1.0,
            4 => 0.86,
            2 | 6 => 0.74,
            _ => 0.64,
        };
        let (modes, hiss) = voice(surface, beats.deep(k));
        let start = ((k as f32 * step + late) * RATE) as usize;
        for (n, cell) in out.iter_mut().skip(start).take((0.9 * RATE) as usize).enumerate() {
            let t = n as f32 / RATE;
            // Удар чуть проседает в высоте, как у живой вещи.
            let bend = 1.0 + 0.10 * (-t / 0.012).exp();
            let body: f32 = modes.iter().map(|(f, a, d)| a * (-t / d).exp() * (TAU * f * bend * t).sin()).sum();
            let touch = hiss * (-t / 0.006).exp() * (2.0 * noise::hash01(k as u64, n as i64, 7, 0) - 1.0);
            let rise = (t / 0.001).min(1.0);
            *cell += accent * rise * (body + touch);
        }
    }
    for cell in &mut out {
        *cell = (0.55 * *cell).tanh();
    }
    out
}

/// Упаковать отсчёты так, как их ждёт проигрыватель.
fn wav(samples: &[f32]) -> Vec<u8> {
    let (size, rate) = (2 * samples.len() as u32, RATE as u32);
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((2 * rate).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
    }
    out
}

pub struct Band {
    /// Недавние круги: они ещё звучат, и их нельзя выбросить.
    recent: VecDeque<Sound>,
    until: f64,
    last: Option<(u32, u32)>,
}

impl Band {
    pub fn new() -> Self {
        Self { recent: VecDeque::new(), until: 0.0, last: None }
    }

    /// Сыграть то, что сейчас стучат. `near` — насколько стучащий близко к зрителю, 0..1.
    pub async fn play(&mut self, world: &World, speed: u32, near: impl Fn(&tlr_sim::Settler) -> f32) {
        let now = get_time();
        let mut all: Vec<_> = world.settlers().iter().filter_map(|s| s.drumming().map(|d| (s, d, near(s)))).collect();
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        let Some(&(s, (_, _, bar), near)) = all.first() else {
            self.last = None;
            return;
        };
        if speed == 0 || near <= 0.0 {
            return self.hush();
        }
        // В обычном времени круг звучит вместе с руками, а в ускоренном — один за другим.
        let fresh = self.last != Some((s.id, bar));
        let due = if speed == 1 { fresh && now > self.until - 0.25 } else { now >= self.until };
        if !due {
            return;
        }
        (self.last, self.until) = (Some((s.id, bar)), now + SPAN as f64);
        // Вдвоём стучат в один круг: их слышно вместе, каждого со своего места.
        let mut mix: Vec<f32> = Vec::new();
        for &(who, (surface, beats, _), loud) in all.iter().take(2) {
            let part = render(surface, beats, (who.tipsy / 25.0) as u32);
            mix.resize(mix.len().max(part.len()), 0.0);
            for (m, p) in mix.iter_mut().zip(part) {
                *m += p * loud / near.max(0.01);
            }
        }
        for m in &mut mix {
            *m = m.clamp(-1.0, 1.0);
        }
        if let Ok(sound) = load_sound_from_bytes(&wav(&mix)).await {
            play_sound(&sound, PlaySoundParams { looped: false, volume: near });
            self.recent.push_back(sound);
        }
        while self.recent.len() > 3 {
            self.recent.pop_front();
        }
    }

    pub fn hush(&mut self) {
        self.recent.drain(..).for_each(|s| stop_sound(&s));
        (self.until, self.last) = (0.0, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: Rhythm = Rhythm { low: 1 | 1 << 8, high: 1 << 4 | 1 << 12 };

    #[test]
    fn strokes_are_heard_and_fade() {
        for surface in Surface::ALL {
            let out = render(surface, SONG, 0);
            let loud = |from: f32, to: f32| {
                let part = &out[(from * RATE) as usize..(to * RATE) as usize];
                part.iter().fold(0.0f32, |m, s| m.max(s.abs()))
            };
            assert!(loud(0.0, 0.1) > 0.15, "{surface:?} слышно");
            assert!(loud(0.40, 0.49) < 0.3 * loud(0.0, 0.1), "{surface:?} затихает до следующего удара");
            assert!(loud(0.5, 0.6) > 0.1 && out.iter().all(|s| s.abs() <= 1.0));
            assert!(loud(SPAN + TAIL - 0.05, SPAN + TAIL) < 0.02, "без щелчка на стыке");
        }
    }

    #[test]
    fn different_things_sound_different_and_drink_spoils_the_beat() {
        let logs = render(Surface::Log, SONG, 0);
        assert!(logs == render(Surface::Log, SONG, 0) && logs != render(Surface::Pot, SONG, 0));
        assert!(logs != render(Surface::Log, SONG, 3));
        let bytes = wav(&logs);
        assert_eq!(bytes.len(), 44 + 2 * logs.len());
    }
}
