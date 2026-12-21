//! Песни без стука. Свой напев носят с собой: мурлычут за работой, поют уснувшему близкому,
//! кладут на него слова о погибшем у столбика с его именем.
//!
//! За работой поют вполголоса и только когда рядом никто не спит. Колыбельную поют тихо, она
//! никого не будит. Напев меняется и без стука, а слушающие рядом могут его перенять.

use crate::body::Slots;
use crate::rhythm::BAR;
use crate::song::{Song, Theme};
use crate::{Action, Goal, Settler, World, noise};

/// Сколько тиков поют колыбельную.
pub(crate) const LULL_TICKS: u32 = 8 * BAR;
/// С этого места поминального слова сменяются песней.
pub(crate) const DIRGE_FROM: u32 = 40;
/// На столько шагов слышно напев вполголоса.
pub(crate) const HUM_DIN: u32 = 2;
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
    fn hum_wakes(&self, s: &Settler) -> bool {
        self.settlers.iter().any(|o| o.id != s.id && o.asleep() && self.loudness(HUM_DIN, s.pos, o.pos) > 0.0)
    }

    /// Напевать за работой и у столбика: начать, продолжить или умолкнуть.
    pub(crate) fn hum(&mut self, i: usize) {
        let s = &self.settlers[i];
        let host = s.plan.front().copied().filter(|_| s.work > 0 && !s.asleep());
        let grave = matches!(host, Some(Action::Remember(_)));
        let head_free = s.active_side().is_none_or(|x| !x.action.slots().overlaps(Slots::HEAD));
        let fits = host.is_some_and(|a| grave || hums_over(a)) && s.song.is_some() && head_free;
        if s.hum > 0 {
            let enough = !grave && s.hum >= BAR * (4 + (4.0 * s.musical()) as u32);
            if !fits || enough || self.is_high() || (!grave && self.hum_wakes(s)) {
                self.settlers[i].hum = 0;
                self.pass_song(i, (!grave).then_some(("напелись за работой", 3.0)));
                return;
            }
            self.settlers[i].hum += 1;
            if self.settlers[i].hum.is_multiple_of(BAR) {
                self.sing_round(i, None);
                self.overhear(i);
            }
            return;
        }
        if !fits || grave || !self.tick.is_multiple_of(BAR as u64) || s.mood() < 35.0 || s.strain > 70.0 {
            return;
        }
        let rested = s.sang_at.is_none_or(|at| self.tick > at + REST);
        let urge = 0.025 * (0.3 + s.musical()) * (0.5 + s.ardour + s.hush / 100.0);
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
            let s = &mut self.settlers[j];
            if j == i || s.asleep() || s.pos.distance(pos) > HUM_DIN + 1 || s.fancies(melody, None) < 0.62 {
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

    /// У столбика вместо слов песня: свой напев, а слова о том, кого нет.
    pub(crate) fn dirge(&mut self, i: usize, id: u32) -> Option<&'static str> {
        let name = self.fallen_by_id(id)?.name;
        let musical = self.settlers[i].musical();
        if self.settlers[i].song.is_none() {
            if musical < 0.5 {
                return None;
            }
            self.strike_song(i);
        }
        let s = &mut self.settlers[i];
        let song: &mut Song = s.song.as_mut()?;
        if song.theme != Theme::Fallen(name) {
            // Напев свой, а слова новые.
            song.theme = Theme::Fallen(name);
            let singer = s.name;
            self.log(format!("{singer}: песня у столбика, в память: {name}"));
        }
        let s = &mut self.settlers[i];
        s.hum = 1;
        s.sang_at = Some(self.tick);
        self.stats.dirges += 1;
        Some(Theme::Fallen(name).line())
    }
}
