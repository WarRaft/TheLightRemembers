//! Звук. Записей нет: каждый удар считается из того, по чему бьют, поэтому одинаковое с виду
//! и звучит одинаково. Круг ритма собирается целиком, чтобы кадры не сбивали доли.

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};
use macroquad::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use tlr_sim::rhythm::{BAR, Rhythm, STEPS, Surface};
use tlr_sim::song::{Melody, NOTES, SCALE, Singing};
use tlr_sim::{World, noise, world};

const RATE: f32 = 44_100.0;
/// Сколько секунд длится круг. На ускоренном времени он не ускоряется: стук остаётся стуком.
const SPAN: f32 = BAR as f32 / world::TICKS_PER_SECOND as f32;
/// Последнему удару дают дозвучать.
const TAIL: f32 = 0.35;
/// Больше троих разом не играют.
const BAND: usize = 3;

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

/// Напев голосом: гласная «а» на высоте поющего. Ноты перетекают одна в другую, долгий звук дрожит.
fn sing(melody: Melody, pitch: f32, sway: u32) -> Vec<f32> {
    let mut out = vec![0.0; ((SPAN + TAIL) * RATE) as usize];
    let note = SPAN / NOTES as f32;
    let (mut phase, mut freq, mut amp, mut held) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (n, cell) in out.iter_mut().enumerate() {
        let t = n as f32 / RATE;
        let k = (t / note) as usize;
        let degree = if k < NOTES { melody.notes[k] } else { 0 };
        // Перед молчанием голос отпускают чуть раньше.
        let rest_next = k + 1 >= NOTES || melody.notes[k + 1] == 0;
        let sounding = degree > 0 && !(rest_next && t - k as f32 * note > 0.8 * note);
        if degree > 0 {
            // Хмельной не попадает в ноту.
            let off =
                if sway == 0 { 0.0 } else { 0.6 * sway as f32 * (noise::hash01(sway as u64, k as i64, 3, 0) - 0.5) };
            let target = pitch * 2f32.powf((SCALE[degree as usize] + off) / 12.0);
            freq = if freq == 0.0 { target } else { freq + (target - freq) * (1.0 - (-1.0 / (0.025 * RATE)).exp()) };
        }
        let (aim, speed) = if sounding { (1.0, 0.015) } else { (0.0, 0.04) };
        amp += (aim - amp) * (1.0 - (-1.0 / (speed * RATE)).exp());
        held = if sounding { held + 1.0 / RATE } else { 0.0 };
        let shake = 1.0 + 0.012 * ((held - 0.08).max(0.0) / 0.1).min(1.0) * (TAU * 5.5 * t).sin();
        phase = (phase + freq * shake / RATE).fract();
        if amp < 1e-4 {
            continue;
        }
        let vowel = |f: f32| {
            1.0 + 3.0 * (-((f - 750.0) / 220.0).powi(2)).exp() + 2.0 * (-((f - 1_200.0) / 260.0).powi(2)).exp()
        };
        let body: f32 = (1..=10).map(|h| vowel(h as f32 * freq) / h as f32 * (TAU * h as f32 * phase).sin()).sum();
        let breath = 0.04 * (2.0 * noise::hash01(9, n as i64, 0, 0) - 1.0);
        *cell = (0.22 * amp * (body + breath)).tanh();
    }
    out
}

/// Бубенец: горошина часто бьётся о стенки, всё тише и реже.
fn tinkle() -> Vec<f32> {
    let mut out = vec![0.0; (1.4 * RATE) as usize];
    let mut at = 0.0;
    for k in 0..9 {
        let own = noise::hash01(83, k, 0, 0);
        let (loud, start) = (0.85f32.powi(k as i32) * (0.7 + 0.3 * own), (at * RATE) as usize);
        for (n, cell) in out.iter_mut().skip(start).enumerate() {
            let t = n as f32 / RATE;
            let modes: [Mode; 3] = [(2_350.0, 0.50, 0.16), (3_720.0, 0.30, 0.10), (5_480.0, 0.16, 0.05)];
            let body: f32 = modes.iter().map(|(f, a, d)| a * (-t / d).exp() * (TAU * f * t).sin()).sum();
            *cell += loud * (t / 0.001).min(1.0) * body;
        }
        at += 0.055 + 0.012 * k as f32 + 0.02 * own;
    }
    out.iter().map(|c| (0.6 * c).tanh()).collect()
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
    /// Когда звенел последний услышанный бубенец.
    rang: u64,
    jingle: Option<Sound>,
}

impl Band {
    pub fn new() -> Self {
        Self { recent: VecDeque::new(), until: 0.0, last: None, rang: 0, jingle: None }
    }

    /// Сыграть то, что сейчас стучат. `near` — насколько стучащий близко к зрителю, 0..1.
    pub async fn play(&mut self, world: &World, speed: u32, closeness: impl Fn(&tlr_sim::Settler) -> f32) {
        let now = get_time();
        let mut all: Vec<_> =
            world.settlers().iter().filter_map(|s| s.drumming().map(|d| (s, d, closeness(s)))).collect();
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        let leads: Vec<u32> = all.iter().take(BAND).map(|x| x.0.id).collect();
        let singers: Vec<_> =
            world.settlers().iter().filter_map(|s| s.singing().map(|v| (s, v, closeness(s)))).collect();
        // Без стука слышно того, кто поёт ближе всех.
        let solo =
            singers.iter().filter(|x| x.1.lead.is_none()).max_by(|a, b| (a.2 * a.1.loud).total_cmp(&(b.2 * b.1.loud)));
        let (id, bar, near) = match (all.first(), solo) {
            (Some(&(s, (_, _, bar), near)), _) => (s.id, bar, near),
            (None, Some(&(s, v, near))) => (s.id, v.bar, near),
            (None, None) => {
                self.last = None;
                return;
            }
        };
        if speed == 0 || near <= 0.0 {
            return self.hush();
        }
        // В обычном времени круг звучит вместе с руками, а в ускоренном — один за другим.
        let fresh = self.last != Some((id, bar));
        let due = if speed == 1 { fresh && now > self.until - 0.25 } else { now >= self.until };
        if !due {
            return;
        }
        (self.last, self.until) = (Some((id, bar)), now + SPAN as f64);
        let mut mix: Vec<f32> = Vec::new();
        let mut add = |part: Vec<f32>, gain: f32| {
            mix.resize(mix.len().max(part.len()), 0.0);
            for (m, p) in mix.iter_mut().zip(part) {
                *m += p * gain / near.max(0.01);
            }
        };
        // Вдвоём и втроём стучат в один круг: их слышно вместе, каждого со своего места.
        // Трое громче двоих, но удары на одной доле не должны хрипеть.
        let crowd = (2.0 / all.len().clamp(2, BAND) as f32).sqrt();
        for &(who, (surface, beats, _), loud) in all.iter().take(BAND) {
            add(render(surface, beats, (who.tipsy / 25.0) as u32), loud * crowd);
        }
        // Подпевающих слышно вместе со стуком, а без стука одного поющего или хор у столбика и у огня.
        let post = solo.and_then(|x| x.1.post);
        let heard = |who: &tlr_sim::Settler, v: &Singing| match () {
            // Поющих у огня не заглушает и тот, кто стучит против теней.
            _ if !all.is_empty() => v.lead.map_or(v.post.is_some(), |l| leads.contains(&l)),
            _ => who.id == id || (post.is_some() && v.post == post),
        };
        let voices: Vec<_> = singers.iter().filter(|x| heard(x.0, &x.1)).collect();
        // Хор громче одного голоса, но не во столько раз, сколько в нём людей.
        let choir = 1.0 / (voices.len().max(1) as f32).sqrt();
        for &&(who, v, loud) in &voices {
            add(sing(v.melody, v.pitch, (who.tipsy / 25.0) as u32), 0.8 * v.loud * loud * choir);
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

    /// Звон бубенца. Один и тот же звон дважды не играют.
    pub async fn jingle(&mut self, world: &World, on: bool, closeness: impl Fn(tlr_sim::Hex) -> f32) {
        let fresh = world.bells().filter_map(|b| b.rang_at.map(|at| (at, b.pos))).filter(|b| b.0 > self.rang);
        let Some((at, pos)) = fresh.max_by_key(|b| b.0) else { return };
        self.rang = at;
        let near = closeness(pos);
        if !on || near <= 0.0 {
            return;
        }
        if self.jingle.is_none() {
            self.jingle = load_sound_from_bytes(&wav(&tinkle())).await.ok();
        }
        if let Some(sound) = &self.jingle {
            play_sound(sound, PlaySoundParams { looped: false, volume: 0.6 * near });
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
    fn a_bell_rings_and_falls_silent() {
        let out = tinkle();
        let loud = |part: &[f32]| part.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loud(&out[..4_000]) > 0.2 && loud(&out[out.len() - 2_000..]) < 0.02);
    }

    #[test]
    fn a_voice_sings_rests_and_fades() {
        let tune = Melody { notes: [1, 2, 3, 0, 1, 2, 3, 1] };
        let out = sing(tune, 150.0, 0);
        let note = SPAN / NOTES as f32;
        let loud = |from: f32, to: f32| {
            let part = &out[(from * RATE) as usize..(to * RATE) as usize];
            part.iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        assert!(loud(0.05, note) > 0.2, "слышно");
        assert!(loud(3.6 * note, 4.0 * note) < 0.05, "вдох в паузе");
        assert!(loud(SPAN + TAIL - 0.05, SPAN + TAIL) < 0.01 && out.iter().all(|s| s.abs() <= 1.0));
        assert!(out != sing(tune, 200.0, 0) && out != sing(tune, 150.0, 3));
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
