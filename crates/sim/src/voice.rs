//! Песни без стука. Свой напев носят с собой: мурлычут за работой, поют уснувшему близкому,
//! кладут на него слова о погибшем у столбика с его именем. У столбика подхватывают все пришедшие,
//! и из общего пения складывается одна песня, которая остаётся при столбике.
//!
//! За работой поют вполголоса и только когда рядом никто не спит. Колыбельную поют тихо, она
//! никого не будит. Напев меняется и без стука, а слушающие рядом могут его перенять.

use crate::body::Slots;
use crate::rhythm::BAR;
use crate::song::{Melody, Song, Theme};
use crate::{Action, Goal, Settler, World, noise};

/// Сколько тиков поют колыбельную.
pub(crate) const LULL_TICKS: u32 = 8 * BAR;
/// С этого места поминального слова сменяются песней.
pub(crate) const DIRGE_FROM: u32 = 40;
/// На столько шагов слышно напев вполголоса.
pub(crate) const HUM_DIN: u32 = 2;
/// Сколько кругов поют у столбика.
pub(crate) const CHOIR_BARS: u32 = 8;
const REST: u64 = 1_800;
const FEELING_TICKS: u64 = 1_500;

/// Можно ли за этим делом напевать: руки заняты, голова свободна.
fn hums_over(action: Action) -> bool {
    let slots = action.slots();
    slots.overlaps(Slots::HANDS) && !slots.overlaps(Slots::HEAD) && !matches!(action, Action::Drum(_))
}

impl Settler {
    /// Горюет ли о ком-то.
    fn grieving(&self) -> bool {
        self.moodlets.iter().any(|m| m.label == "утрата")
    }
}

impl World {
    /// Разбудит ли кого-нибудь напев вполголоса.
    pub(crate) fn hum_wakes(&self, s: &Settler) -> bool {
        self.settlers.iter().any(|o| o.id != s.id && o.asleep() && self.loudness(HUM_DIN, s.pos, o.pos) > 0.0)
    }

    /// Напевать за работой и у столбика: начать, продолжить или умолкнуть.
    pub(crate) fn hum(&mut self, i: usize) {
        let s = &self.settlers[i];
        let host = s.plan.front().copied().filter(|_| s.work > 0 && !s.asleep());
        let grave = matches!(host, Some(Action::Remember(_)));
        let head_free = s.active_side().is_none_or(|x| !x.action.slots().overlaps(Slots::HEAD));
        let fits = host.is_some_and(|a| grave || hums_over(a)) && s.song.is_some() && head_free;
        // У столбика запели, и молчавший подхватывает.
        if let Some(Action::Remember(id)) = host
            && s.hum == 0
            && s.work >= DIRGE_FROM
            && !self.choir(id).is_empty()
        {
            self.dirge(i, id);
            return;
        }
        if s.hum > 0 {
            let enough = !grave && s.hum >= BAR * (4 + (4.0 * s.musical()) as u32);
            if !fits || enough || self.is_high() || (!grave && self.hum_wakes(s)) {
                self.settlers[i].hum = 0;
                self.pass_song(i, (!grave).then_some(("напелись за работой", 3.0)));
                return;
            }
            self.settlers[i].hum += 1;
            if self.settlers[i].hum.is_multiple_of(BAR) {
                match host {
                    // У столбика поют хором, и ведёт первый.
                    Some(Action::Remember(id)) => {
                        let choir = self.choir(id);
                        if choir.len() < 2 {
                            self.sing_round(i, None);
                        } else if choir[0] == i {
                            self.choir_round(id, &choir);
                        }
                    }
                    _ => {
                        self.sing_round(i, None);
                        self.overhear(i);
                    }
                }
            }
            return;
        }
        if !fits || grave || !self.tick.is_multiple_of(BAR as u64) || s.mood() < 35.0 || s.strain > 70.0 {
            return;
        }
        let rested = s.sang_at.is_none_or(|at| self.tick > at + REST);
        let urge = self.odds(crate::odds::Chance::Hum) * (0.3 + s.musical()) * (0.5 + s.ardour + s.hush / 100.0);
        let roll = noise::hash01(self.seed ^ 479, s.id as i64, self.tick as i64, 0);
        if !rested || roll > urge || self.is_high() || self.hum_wakes(s) {
            return;
        }
        self.settlers[i].hum = 1;
        self.stats.hums += 1;
    }

    /// Напев вполголоса слышат те, кто рядом.
    fn overhear(&mut self, i: usize) {
        let (Some(song), pos, until) = (self.settlers[i].song, self.settlers[i].pos, self.tick + FEELING_TICKS) else {
            return;
        };
        let melody = song.draft.unwrap_or(song.melody);
        for j in 0..self.settlers.len() {
            let who = self.settlers[i].id;
            let s = &mut self.settlers[j];
            if j == i || s.asleep() || s.pos.distance(pos) > HUM_DIN + 1 {
                continue;
            }
            s.catch_refrain(who, song);
            if s.fancies(melody, None) < 0.62 {
                continue;
            }
            s.hush = (s.hush - 1.0).max(0.0);
            s.feel(("напев за работой", 3.0), until);
        }
    }

    /// Близкому, который уснул с тяжестью на душе, можно спеть колыбельную.
    pub(crate) fn weigh_lull(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Lull(_) = s.goal {
            return options.push((s.goal, 0.5));
        }
        let rested = s.sang_at.is_none_or(|at| self.tick > at + REST);
        if s.song.is_none() || s.carry.is_some() || !rested || s.fatigue > 75.0 || s.hunger > 70.0 || s.tipsy > 45.0 {
            return;
        }
        let heavy = |o: &Settler| o.strain > 45.0 || o.grieving();
        let taken = |o: &Settler| self.settlers.iter().any(|x| x.goal == Goal::Lull(o.id));
        let close = self.settlers.iter().filter(|o| {
            o.id != s.id && o.asleep() && o.lulled_by.is_none() && heavy(o) && self.is_safe(o.pos) && !taken(o)
        });
        let best = close.map(|o| (o, self.bond(s.id, o.id))).filter(|x| x.1 > 15.0).max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((o, bond)) = best {
            options.push((Goal::Lull(o.id), 0.18 + 0.25 * bond / 100.0 + 0.2 * o.strain / 100.0));
        }
    }

    /// Петь колыбельную. Уснувший уже не слышит слов, но спит спокойнее.
    pub(crate) fn lull(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let Some(j) = self.settlers.iter().position(|o| o.id == id && o.asleep()) else {
            return Some(*work > 0);
        };
        if *work == 0 {
            if self.settlers[i].song.is_none() {
                return Some(false);
            }
            self.settlers[j].lulled_by = Some(self.settlers[i].id);
            self.settlers[i].sang_at = Some(self.tick);
            self.stats.lullabies += 1;
        }
        *work += 1;
        if work.is_multiple_of(BAR) {
            self.sing_round(i, None);
            let o = &mut self.settlers[j];
            o.strain = (o.strain - 2.0).max(0.0);
        }
        if *work < LULL_TICKS {
            return None;
        }
        self.settlers[i].sang_at = Some(self.tick);
        self.settlers[i].feel(("спеть колыбельную", 5.0), self.tick + FEELING_TICKS);
        Some(true)
    }

    /// Проснулся и помнит, что кто-то пел рядом.
    pub(crate) fn woke_lulled(&mut self, i: usize) {
        let Some(by) = self.settlers[i].lulled_by.take() else { return };
        let me = self.settlers[i].id;
        self.settlers[i].feel(("уснуть под колыбельную", 6.0), self.tick + FEELING_TICKS);
        self.change_bond(me, by, 5.0);
    }

    /// Кто сейчас поёт у этого столбика. Первый ведёт.
    pub(crate) fn choir(&self, id: u32) -> Vec<usize> {
        let at_post = |s: &Settler| s.plan.front() == Some(&Action::Remember(id)) && s.hum > 0;
        (0..self.settlers.len()).filter(|&j| at_post(&self.settlers[j])).collect()
    }

    /// У столбика вместо слов песня. Если там уже поют, подхватывают общую, а если песню
    /// сложили раньше, поют её. Иначе свой напев, а слова о том, кого нет.
    pub(crate) fn dirge(&mut self, i: usize, id: u32) -> Option<&'static str> {
        let fallen = self.fallen_by_id(id)?;
        let (name, kept) = (fallen.name, fallen.song);
        let lead = self.choir(id).into_iter().find(|&j| j != i);
        let shared = lead.and_then(|j| self.settlers[j].song.map(|s| s.melody)).or(kept);
        let s = &self.settlers[i];
        if s.song.is_none() && shared.is_none() {
            if s.musical() < 0.5 {
                return None;
            }
            self.strike_song(i);
        }
        let s = &mut self.settlers[i];
        let by = s.id;
        let song = s.song.get_or_insert(Song {
            melody: Melody::default(),
            draft: None,
            by,
            theme: Theme::Fallen(name),
            verses: 0,
            stale: 0,
        });
        if let Some(melody) = shared {
            (song.melody, song.draft, song.stale) = (melody, None, 0);
        }
        if song.theme != Theme::Fallen(name) {
            // Напев свой, а слова новые.
            song.theme = Theme::Fallen(name);
            let singer = s.name;
            if shared.is_none() {
                self.log(format!("{singer}: песня у столбика, в память: {name}"));
            }
        }
        // Подхватывают с того же места круга.
        let clock = lead.map_or(1, |j| self.settlers[j].hum);
        let s = &mut self.settlers[i];
        s.hum = clock;
        if let Some(melody) = kept {
            s.keep_lament(id, melody, name);
        }
        s.sang_at = Some(self.tick);
        self.stats.dirges += 1;
        Some(Theme::Fallen(name).line())
    }

    /// Круг хора: каждый предлагает своё, остаётся то, что по душе большинству.
    pub(crate) fn choir_round(&mut self, id: u32, choir: &[usize]) {
        let Some(k) = self.fallen.iter().position(|f| f.id == id) else { return };
        let name = self.fallen[k].name;
        let Some(shared) = self.settlers[choir[0]].song.map(|s| s.melody) else { return };
        let seed = self.seed ^ noise::hash(487, id as i64, self.tick as i64, 0);
        let offers = choir.iter().map(|&j| shared.vary(seed.wrapping_add(self.settlers[j].id as u64)));
        let liked = |m: Melody| choir.iter().map(|&j| self.settlers[j].fancies(m, None)).sum::<f32>();
        let best = offers.fold(shared, |b, m| if liked(m) > liked(b) { m } else { b });
        let round = self.fallen[k].choir;
        for (n, &j) in choir.iter().enumerate() {
            let s = &mut self.settlers[j];
            let Some(song) = s.song.as_mut() else { continue };
            (song.melody, song.draft, song.theme) = (best, None, Theme::Fallen(name));
            song.verses += 1;
            s.keep_lament(id, best, name);
            s.hush = (s.hush - 4.0).max(0.0);
            if n as u32 == round % choir.len() as u32 && s.speech.is_none() {
                s.speech = Some((Theme::Fallen(name).line(), self.tick + BAR as u64 * 2));
            }
        }
        let f = &mut self.fallen[k];
        (f.song, f.choir) = (Some(best), f.choir + 1);
        if f.choir == CHOIR_BARS / 2 {
            self.stats.choirs += 1;
            self.log(format!("Все вместе сложили песню в память: {name}"));
            let ids: Vec<u32> = choir.iter().map(|&j| self.settlers[j].id).collect();
            for (n, &a) in ids.iter().enumerate() {
                for &b in &ids[n + 1..] {
                    self.change_bond(a, b, 3.0);
                }
            }
        }
    }
}
