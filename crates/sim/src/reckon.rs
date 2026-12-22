//! Песня как первые часы. Часов нет, и время каждый мерит по-своему.
//!
//! Когда над угольной кучей пропадает дым, внутри ещё жар. Раскопаешь рано — ворвётся воздух,
//! и часть угля вспыхнет и уйдёт в пепел. Сколько куча остывает, решает мир, а глазом этого не видно.
//!
//! На глаз время врёт: в скуке тянется, в спешке летит. Обжёгшись, ждут дольше, а после удачи
//! понемногу торопятся снова. Кто пел, пока ждал, считает время песнями, и счёт этот не врёт.
//! Обжёгшись раз и раскопав потом удачно, запоминают правило: «открывают, отпев три песни».
//! Правило не сползает, как чутьё, и его перенимают вместе с самой песней. Почему оно работает,
//! никто не знает: так рождается обряд.

use crate::craft::SIGHT;
use crate::rhythm::BAR;
use crate::song::Theme;
use crate::{Settler, World, noise};

/// Сколько кругов в одной песне. Все наши песни одной длины.
pub const SONG_BARS: u32 = 8;
const SONG: u32 = SONG_BARS * BAR;
const FEELING_TICKS: u64 = 1_500;

/// Сколько раз, по-русски.
pub fn times(n: u32) -> String {
    match (n % 10, n % 100) {
        (1, k) if k != 11 => format!("{n} раз"),
        (2..=4, k) if !(12..=14).contains(&k) => format!("{n} раза"),
        _ => format!("{n} раз"),
    }
}

/// Как человек судит, остыла ли куча.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reckoning {
    /// Сколько ждать на глаз, в своих ощущениях.
    pub(crate) felt: f32,
    /// Сколько песен, если правило уже есть, и какую поют.
    pub songs: Option<(u32, Theme)>,
    /// Видел ли, как рано раскопанный уголь вспыхивает.
    pub burned: bool,
}

/// Ожидание у кучи: с какого тика ждёт, как сегодня идёт время и сколько тиков пропето.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Watch {
    start: u64,
    drift: f32,
    pub(crate) sung: u32,
    pub(crate) singing: bool,
}

impl Settler {
    /// Ждёт ли у кучи, пока она остынет.
    pub fn watching(&self) -> bool {
        self.watch.is_some()
    }

    /// Сколько тиков пропето у кучи, если поёт.
    pub(crate) fn watch_song(&self) -> Option<u32> {
        self.watch.filter(|w| w.singing && w.sung > 0).map(|w| w.sung)
    }
}

impl World {
    /// Сколько тиков куча остывает после того, как ушёл дым. Закон мира.
    pub(crate) fn cooling(&self) -> u64 {
        400 + (800.0 * noise::hash01(self.seed ^ 491, 0, 0, 0)) as u64
    }

    /// Ждать у кучи. Вернёт, решил ли человек, что пора раскапывать.
    pub(crate) fn wait_cool(&mut self, i: usize) -> bool {
        let now = self.tick;
        let roll = noise::normal(self.seed ^ 493, self.settlers[i].id as i64, now as i64, 0);
        let pick = noise::hash01(self.seed ^ 497, self.settlers[i].id as i64, now as i64, 0);
        let count = self.odds(crate::odds::Chance::CountBySong);
        let s = &mut self.settlers[i];
        let fresh = s.watch.is_none();
        let musical = s.musical();
        let rule = s.reckoning.songs.filter(|_| s.song.is_some());
        let watch = s.watch.get_or_insert_with(|| {
            // В скуке время тянется.
            let bored = 1.0 + 0.4 * s.boredom / 100.0;
            let drift = (bored * (1.0 + 0.3 * roll)).clamp(0.5, 1.8);
            // Кто знает правило, поёт непременно, а иной поёт просто так.
            let singing = s.song.is_some() && (rule.is_some() || pick < count * (0.6 + musical));
            Watch { start: now, drift, sung: 0, singing }
        });
        if fresh && rule.is_some() {
            s.speech = Some(("Споём, пока остывает", now + 40));
        }
        let watch = *watch;
        if watch.singing {
            if let Some(w) = s.watch.as_mut() {
                w.sung += 1;
            }
            if (watch.sung + 1).is_multiple_of(BAR) {
                self.sing_round(i, None);
            }
        }
        let s = &self.settlers[i];
        match rule {
            Some((n, _)) if watch.singing => watch.sung + 1 >= n * SONG,
            _ => (now - watch.start) as f32 * watch.drift >= s.reckoning.felt,
        }
    }

    /// Раскопали: рано — уголь вспыхнул. Решает, сколько осталось, и чему человек научился.
    pub(crate) fn reckon(&mut self, i: usize, cooled: bool) {
        let now = self.tick;
        let s = &mut self.settlers[i];
        let Some(watch) = s.watch.take() else { return };
        let felt = (now - watch.start) as f32 * watch.drift;
        let songs = (watch.sung as f32 / SONG as f32).ceil().max(1.0) as u32;
        let theme = s.song.map(|x| x.theme);
        let name = s.name;
        if !cooled {
            s.speech = Some(("Горит! Рано открыли!", now + 50));
            s.feel(("уголь ушёл в пепел", -4.0), now + FEELING_TICKS);
            let r = &mut s.reckoning;
            r.felt = r.felt.max(felt) * 1.6 + 120.0;
            // Правило подвело: в другой раз поют на песню дольше.
            if let Some((n, theme)) = r.songs {
                r.songs = Some((n.max(songs) + 1, theme));
            }
            r.burned = true;
            self.stats.flares += 1;
            return;
        }
        // После удачи кажется, что ждали зря долго.
        s.reckoning.felt *= 0.9;
        if !watch.singing || !s.reckoning.burned {
            return;
        }
        let Some(theme) = theme else { return };
        let new = s.reckoning.songs.is_none();
        let rule = *s.reckoning.songs.get_or_insert((songs, theme));
        if new {
            self.stats.rites += 1;
            let words = rule.1.line().trim_end_matches('…');
            self.log(format!("{name}: яму открывают, отпев «{words}» {}", times(rule.0)));
        }
        self.teach_rite(i, rule);
    }

    /// Кто видел, как отпели и раскопали, перенимает правило, а с ним и песню.
    fn teach_rite(&mut self, i: usize, rule: (u32, Theme)) {
        let (pos, song) = (self.settlers[i].pos, self.settlers[i].song);
        for j in 0..self.settlers.len() {
            let s = &mut self.settlers[j];
            if j == i || s.asleep() || s.pos.distance(pos) > SIGHT || s.reckoning.songs.is_some() {
                continue;
            }
            s.reckoning.songs = Some(rule);
            s.reckoning.burned = true;
            if s.song.is_none() {
                s.song = song.map(|x| crate::song::Song { draft: None, verses: 0, stale: 0, ..x });
            }
        }
    }
}
