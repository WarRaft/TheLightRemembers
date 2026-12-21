//! Песни павших у огня. Как поёт сосед, запоминается само: слышали его за работой, под стук —
//! и напев остался в памяти. Когда человека не станет, его песню поют у костра.
//!
//! Поют её такой, какой помнят, и не переделывают: свои напевы меняются, а эта нет. Кто подсел
//! и подпевал, тот уносит её с собой, даже если человека не застал. Если такой песни никто
//! не слышал, поют ту, что сложили у столбика. Не с кем спеть и некому помнить — песни больше нет.

use crate::craft::SIGHT;
use crate::omen::Rite;
use crate::rhythm::BAR;
use crate::song::{Melody, Song, Theme};
use crate::{Action, Goal, Settler, World, noise};

/// Сколько тиков поют у огня.
pub(crate) const RECALL_TICKS: u32 = 10 * BAR;
/// Сколько кругов надо услышать, чтобы напев запомнился.
const FAMILIAR: u32 = 6;
/// Сколько своих должно быть рядом, чтобы запеть.
const COMPANY: usize = 2;
/// Подпевая, запоминают быстрее.
const LEARNED: u32 = 4;
/// Как часто у костра вспоминают песней, и как долго не повторяют одну и ту же.
const REST: u64 = 3_000;
const AGAIN: u64 = 9_000;
const FEELING_TICKS: u64 = 2_000;

/// Чужая песня в памяти.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Refrain {
    /// Чья она.
    pub who: u32,
    pub melody: Melody,
    pub theme: Theme,
    /// Так этот человек пел сам. Иначе её сложили о нём у столбика.
    pub own: bool,
    /// Сколько кругов слышали.
    pub heard: u32,
}

impl Settler {
    /// Песня, которая помнит этого человека: сперва его собственная, потом сложенная о нём.
    pub(crate) fn refrain(&self, who: u32) -> Option<Refrain> {
        let known = self.refrains.iter().filter(|r| r.who == who && r.heard >= FAMILIAR);
        known.max_by_key(|r| r.own).copied()
    }

    /// Что этот человек поёт о нём прямо сейчас: выученное или подхваченное.
    pub(crate) fn recalled(&self, who: u32) -> Option<Refrain> {
        self.learning.filter(|r| r.who == who).or_else(|| self.refrain(who))
    }

    fn keep(&mut self, r: Refrain) {
        match self.refrains.iter_mut().find(|x| (x.who, x.own) == (r.who, r.own)) {
            Some(x) => *x = Refrain { heard: x.heard.max(r.heard), ..r },
            None => self.refrains.push(r),
        }
    }

    /// Услышать круг чужого напева. Помнится то, как пели в последний раз.
    pub(crate) fn catch_refrain(&mut self, who: u32, song: Song) {
        let heard = self.refrains.iter().find(|r| r.who == who && r.own).map_or(0, |r| r.heard) + 1;
        self.keep(Refrain { who, melody: song.melody, theme: song.theme, own: true, heard });
    }

    /// Запомнить песню, сложенную о погибшем.
    pub(crate) fn keep_lament(&mut self, who: u32, melody: Melody, name: &'static str) {
        self.keep(Refrain { who, melody, theme: Theme::Fallen(name), own: false, heard: FAMILIAR });
    }
}

impl World {
    /// Кого из погибших этот человек помнит песней.
    pub fn sung_names(&self, s: &Settler) -> Vec<&'static str> {
        self.fallen.iter().filter(|f| s.refrain(f.id).is_some()).map(|f| f.name).collect()
    }

    /// Помнит ли кто-нибудь, как этот человек пел сам.
    pub fn still_sung(&self, id: u32) -> bool {
        self.settlers.iter().any(|s| s.refrain(id).is_some_and(|r| r.own))
    }

    /// Кто сейчас поёт у огня песню этого человека. Первый ведёт.
    pub(crate) fn circle(&self, id: u32) -> Vec<usize> {
        let sings = |s: &Settler| s.plan.front() == Some(&Action::Recall(id)) && s.work > 0;
        (0..self.settlers.len()).filter(|&j| sings(&self.settlers[j])).collect()
    }

    /// Поют ли сейчас у огня о ком-то или собираются.
    pub(crate) fn recalling(&self) -> bool {
        self.settlers.iter().any(|s| matches!(s.goal, Goal::Recall(_)))
    }

    /// Тихо у костра, и кто-то вспоминает песню того, кого нет. Остальные подсаживаются.
    pub(crate) fn weigh_recall(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.is_high() || s.carry.is_some() || s.hunger > 75.0 {
            return;
        }
        if let Goal::Recall(_) = s.goal {
            return options.push((s.goal, 0.6));
        }
        if s.fatigue > 80.0 {
            return;
        }
        // Подпевают и те, кто песни не знает. К концу уже не подсаживаются.
        let sung = self.settlers.iter().find_map(|o| match (o.goal, o.plan.front()) {
            (Goal::Recall(id), Some(Action::Recall(_))) if (1..RECALL_TICKS * 2 / 3).contains(&o.work) => {
                (o.pos.distance(s.pos) <= SIGHT).then_some(id)
            }
            _ => None,
        });
        if let Some(id) = sung {
            let dear = self.bond(s.id, id).max(0.0) / 100.0;
            let pull = 0.52 + 0.25 * dear + 0.15 * s.loneliness / 100.0 + 0.15 * s.boredom / 100.0;
            return options.push((Goal::Recall(id), pull));
        }
        let loud = |g: Goal| matches!(g, Goal::Drum | Goal::Recall(_));
        let last = self.fallen.iter().filter_map(|f| f.sung_at).max();
        if self.settlers.iter().any(|o| loud(o.goal))
            || last.is_some_and(|at| self.tick < at + REST)
            || self.would_disturb(s)
            || (s.believes(Rite::NoiseLures) && self.shade_in_sight(s.pos))
        {
            return;
        }
        // Вспоминают после поминок: у свежей утраты своя песня, у столбика.
        let due = |f: &&crate::Fallen| {
            f.mourned && self.tick > f.at + REST && f.sung_at.is_none_or(|at| self.tick > at + AGAIN)
        };
        let known = self.fallen.iter().filter(due).filter(|f| s.refrain(f.id).is_some());
        let liking = |f: &crate::Fallen| {
            let whim = noise::hash01(self.seed ^ 521, s.id as i64, f.id as i64, (self.tick / 1_000) as i64);
            self.bond(s.id, f.id) / 100.0 + 0.5 * whim
        };
        let Some(f) = known.max_by(|a, b| liking(a).total_cmp(&liking(b))) else { return };
        let near = |o: &Settler| o.id != s.id && !o.asleep() && self.is_safe(o.pos) && o.pos.distance(s.pos) <= SIGHT;
        // Песню поют для кого-то: чем больше своих рядом, тем охотнее. Когда все разошлись, её берегут.
        let company = self.settlers.iter().filter(|o| near(o)).count().min(4);
        if company < COMPANY.min(self.settlers.len() - 1) {
            return;
        }
        let dear = self.bond(s.id, f.id).max(0.0) / 100.0;
        let calm = 0.18 + 0.05 * company as f32 + 0.20 * dear + 0.10 * s.ardour;
        options.push((Goal::Recall(f.id), calm + 0.25 * s.boredom / 100.0));
    }

    /// Петь у огня. Подсевший вступает с той же доли и подхватывает то, что поют.
    pub(crate) fn recall(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let lead = self.circle(id).into_iter().find(|&j| j != i);
        if *work == 0 {
            let Some(k) = self.fallen.iter().position(|f| f.id == id) else { return Some(false) };
            let mine = self.settlers[i].refrain(id);
            let led = lead.and_then(|j| self.settlers[j].recalled(id));
            // Подсесть хотели, а песня уже кончилась.
            if led.is_none() && self.fallen[k].sung_at.is_some_and(|at| self.tick < at + REST) {
                return Some(false);
            }
            let Some(refrain) = led.or(mine) else { return Some(false) };
            let line = match (led.is_some(), mine.is_some()) {
                (false, _) => "Помните эту песню?",
                (true, true) => "Помню…",
                (true, false) => "Чья это песня?",
            };
            self.settlers[i].speech = Some((line, self.tick + 40));
            if led.is_none() {
                self.fallen[k].sung_at = Some(self.tick);
                self.stats.recalls += 1;
                let (singer, name) = (self.settlers[i].name, self.fallen[k].name);
                self.log(match refrain.own {
                    true => format!("{singer} поёт у огня песню, которая помнит имя: {name}"),
                    false => format!("{singer} поёт у огня песню в память: {name}"),
                });
            }
            // Поют одно и то же, и своё воспоминание поправляют по общему.
            self.settlers[i].learning = mine.is_none().then_some(Refrain { heard: 0, ..refrain });
            if mine.is_some() {
                self.settlers[i].keep(refrain);
            }
            *work = lead.map_or(1, |j| self.in_step(i, j).max(1));
        } else {
            let first = self.circle(id).first().copied().filter(|&j| j != i);
            *work = first.map_or(*work + 1, |j| self.in_step(i, j));
            if first.is_none() && *work == 2 * BAR {
                let line = self.settlers[i].recalled(id).map(|r| r.theme.line());
                self.settlers[i].speech = line.map(|l| (l, self.tick + 2 * BAR as u64));
            }
        }
        if work.is_multiple_of(BAR) {
            let s = &mut self.settlers[i];
            s.hush = (s.hush - 5.0).max(0.0);
            s.boredom = (s.boredom - 3.0).max(0.0);
            // Кто песни не знал, тот через несколько кругов уже знает.
            if let Some(mut r) = s.learning.take() {
                r.heard += 1;
                if r.heard < LEARNED {
                    s.learning = Some(r);
                } else {
                    s.keep(Refrain { heard: FAMILIAR, ..r });
                    let (pupil, name) = (s.name, self.fallen_by_id(id).map_or("", |f| f.name));
                    self.stats.handed += 1;
                    self.log(format!("{pupil} запоминает песню, которая помнит имя: {name}"));
                }
            }
        }
        if *work < RECALL_TICKS {
            return None;
        }
        self.sung_through(i, id);
        Some(true)
    }

    /// Допели. Горе легчает, а спевшие вместе становятся ближе.
    fn sung_through(&mut self, i: usize, id: u32) {
        let me = self.settlers[i].id;
        let company: Vec<u32> = self.circle(id).into_iter().filter(|&j| j != i).map(|j| self.settlers[j].id).collect();
        for &other in &company {
            self.change_bond(me, other, 1.5);
        }
        let knew = self.bond(me, id) != 0.0;
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        if let Some(f) = self.fallen.iter_mut().find(|f| f.id == id) {
            f.sung_at = Some(now);
        }
        let s = &mut self.settlers[i];
        for m in s.moodlets.iter_mut().filter(|m| m.label == "утрата") {
            m.value *= 0.6;
        }
        s.strain = (s.strain - if knew { 6.0 } else { 3.0 }).max(0.0);
        s.loneliness = (s.loneliness - if company.is_empty() { 8.0 } else { 25.0 }).max(0.0);
        s.sang_at = Some(now);
        s.feel(
            if knew {
                ("голос, который помнят", 9.0)
            } else {
                ("песня тех, кто был до нас", 5.0)
            },
            until,
        );
    }

    /// Вместе с человеком могла уйти и песня, которую больше никто не помнил.
    pub(crate) fn songs_lost(&mut self, dead: &Settler) {
        let gone = |f: &&crate::Fallen| dead.refrain(f.id).is_some_and(|r| r.own) && !self.still_sung(f.id);
        let names: Vec<&str> = self.fallen.iter().filter(gone).map(|f| f.name).collect();
        for name in names {
            self.stats.silenced += 1;
            self.log(format!("Песню, которая помнила имя {name}, больше никто не знает"));
        }
    }
}
