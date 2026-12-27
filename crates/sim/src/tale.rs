//! Рассказы об охоте у костра. Кто вернулся живым, тому есть что рассказать, а остальные подсаживаются.
//!
//! Рассказывают то, что было, а не готовый вывод. Если рассказчик сам всё понял, он это и скажет,
//! и дослушавшие запомнят. Не понял — догадаться может любой из слушателей, а то и сам рассказчик,
//! пока говорит. Один и тот же случай дважды одному человеку не рассказывают, а старый забывается.

use crate::craft::SIGHT;
use crate::lore::{Source, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::Trait;
use crate::{Action, Goal, Settler, World};

/// Сколько тиков длится рассказ и сколько из них ждут, пока подсядут.
pub(crate) const TALE_TICKS: u32 = 240;
const HUSH_TICKS: u32 = 60;
/// Сколько ещё ждут того, кто уже идёт к огню.
const PATIENCE: u64 = 150;
/// Подсевший позже начала уже не поймёт, и столько надо прослушать, чтобы было о чём подумать.
const LATE: u32 = 120;
const HEARD: u32 = 100;
/// Сколько своих должно быть рядом, чтобы начать.
const COMPANY: usize = 2;
/// Как долго у костра не рассказывают снова.
const REST: u64 = 1_500;
/// А если слушать было некому, пробуют снова через столько.
const AGAIN: u64 = 400;
/// Столько тиков зов из темноты ещё стоит в ушах.
const CRY: u64 = 80;
const FEELING_TICKS: u64 = 1_500;

/// Чем кончилась охота.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Ушёл за тенью далеко, руки начали таять, вернулся ни с чем.
    Empty,
    /// Гнался за одной, а кинулась другая.
    Struck,
    /// Тень растаяла на свету.
    Slain,
}

impl Outcome {
    /// Чему учит такой случай.
    fn moral(self) -> Truth {
        match self {
            Outcome::Empty => Truth::Lures,
            Outcome::Struck => Truth::Pack,
            Outcome::Slain => Truth::LightMelts,
        }
    }

    /// Рассказ по частям.
    fn lines(self) -> [&'static str; 3] {
        match self {
            Outcome::Empty => ["Тень — от меня, я — за ней…", "Гляжу: огня уже не видно", "Руки тают… и бегом домой!"],
            Outcome::Struck => ["Иду за одной, она уже рядом…", "И тут сбоку — вторая!", "Еле ноги уношу…"],
            Outcome::Slain => ["Хватаю её, а она рвётся!", "Держу, тащу на свет…", "Дымится — и нет её!"],
        }
    }

    /// Что говорит тот, кто сделал вывод.
    fn insight(self) -> &'static str {
        match self {
            Outcome::Empty => "В темноте за ней не угнаться",
            Outcome::Struck => "Значит, по одной они не ходят",
            Outcome::Slain => "Так вот чего они боятся!",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Outcome::Empty => "как тень уводила в темноту",
            Outcome::Struck => "как сбоку кинулась вторая тень",
            Outcome::Slain => "как тень растаяла на свету",
        }
    }
}

/// Случай, который человек пережил сам.
#[derive(Clone, Debug)]
pub(crate) struct Tale {
    pub what: Outcome,
    pub at: u64,
    /// Кто его уже слышал.
    pub heard: Vec<u32>,
}

impl World {
    /// Запомнить случай. Такой же прежний он вытесняет: рассказывают последний.
    pub(crate) fn live_through(&mut self, i: usize, what: Outcome) {
        let at = self.tick;
        let tales = &mut self.settlers[i].tales;
        tales.retain(|t| t.what != what);
        tales.push(Tale { what, at, heard: Vec::new() });
    }

    /// Самый свежий случай, которого кто-то из сидящих рядом ещё не слышал, и сколько таких.
    fn tale_to_tell(&self, s: &Settler) -> Option<(Outcome, usize)> {
        let fades = self.law(Law::TaleFades) as u64;
        let near = |o: &&Settler| {
            o.id != s.id
                && !o.asleep()
                && self.is_safe(o.pos)
                && o.pos.distance(s.pos) <= SIGHT
                && !self.avoids(o, s.id)
        };
        let around: Vec<u32> = self.settlers.iter().filter(near).map(|o| o.id).collect();
        // Рассказ — для круга, но новым он может быть хоть для одного.
        if around.len() < COMPANY.min(self.folk() - 1).max(1) {
            return None;
        }
        let fresh = s.tales.iter().rev().filter(|t| self.tick < t.at + fades);
        fresh.map(|t| (t.what, around.iter().filter(|id| !t.heard.contains(id)).count())).find(|&(_, new)| new > 0)
    }

    /// Рассказывает ли сейчас этот человек, и сколько уже.
    fn telling(&self, id: u32) -> Option<u32> {
        let tells = |s: &&Settler| s.id == id && s.goal == Goal::Tale(id) && s.plan.front() == Some(&Action::Tale(id));
        self.settlers.iter().find(tells).map(|s| s.work).filter(|&w| w > 0)
    }

    /// Кто сидит и слушает.
    fn audience(&self, id: u32) -> Vec<usize> {
        let hears = |s: &Settler| s.id != id && s.plan.front() == Some(&Action::Tale(id)) && s.work > 0;
        (0..self.settlers.len()).filter(|&j| hears(&self.settlers[j])).collect()
    }

    /// Рассказать, что было на охоте, или подсесть к тому, кто рассказывает.
    pub(crate) fn weigh_tale(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.is_high() || s.carry.is_some() || s.hunger > 75.0 {
            return;
        }
        // Кто-то зовёт из темноты — не до рассказов.
        let calls = |o: &Settler| !self.is_safe(o.pos) && o.called_at.is_some_and(|at| self.tick - at <= CRY);
        if self.settlers.iter().any(calls) {
            return;
        }
        if let Goal::Tale(_) = s.goal {
            return options.push((s.goal, 0.7));
        }
        if s.fatigue > 80.0 || self.on_watch(s.id) {
            return;
        }
        let near = |o: &Settler| o.id != s.id && o.pos.distance(s.pos) <= SIGHT && !self.avoids(s, o.id);
        let teller = self.settlers.iter().find(|o| near(o) && self.telling(o.id).is_some_and(|w| w < LATE));
        if let Some(o) = teller {
            let pull = 0.55 + 0.15 * s.loneliness / 100.0 + 0.20 * s.boredom / 100.0 + 0.10 * s.curiosity();
            return options.push((Goal::Tale(o.id), pull));
        }
        let busy = |g: Goal| matches!(g, Goal::Drum | Goal::Recall(_) | Goal::Tale(_));
        if self.settlers.iter().any(|o| busy(o.goal)) || self.tick < self.yard.told_at + REST || self.would_disturb(s) {
            return;
        }
        let Some((_, listeners)) = self.tale_to_tell(s) else { return };
        // За общим столом рассказывают охотнее всего.
        let table = if self.tick < self.yard.table_until { 0.15 } else { 0.0 };
        let chatty = if s.is(Trait::Chatty) { 0.12 } else { 0.0 };
        options.push((Goal::Tale(s.id), 0.38 + 0.05 * listeners.min(4) as f32 + table + chatty));
    }

    /// Рассказывать самому или слушать другого. `None` — ещё не конец.
    pub(crate) fn tale(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let now = self.tick;
        if self.settlers[i].id != id {
            // Дослушавшему выводы достались ещё от рассказчика.
            let Some(told) = self.telling(id) else { return Some(*work > 0) };
            *work += 1;
            let s = &mut self.settlers[i];
            if work.is_multiple_of(24) {
                (s.boredom, s.hush) = ((s.boredom - 3.0).max(0.0), (s.hush - 3.0).max(0.0));
            }
            if told == HUSH_TICKS + 40 + 3 * (i as u32 % 5) {
                s.speech = Some(("А дальше?", now + 30));
            }
            return None;
        }
        if *work == 0 {
            let Some((what, _)) = self.tale_to_tell(&self.settlers[i]) else { return Some(false) };
            self.yard.told_at = now;
            let s = &mut self.settlers[i];
            (s.telling, s.speech) = (Some(what), Some(("Слушайте, что было!", now + 50)));
        }
        let Some(what) = self.settlers[i].telling else { return Some(false) };
        // Ещё идут — не начинают.
        let coming = |o: &Settler| o.id != id && o.goal == Goal::Tale(id) && o.plan.front() != Some(&Action::Tale(id));
        if *work + 1 == HUSH_TICKS
            && now < self.yard.told_at + HUSH_TICKS as u64 + PATIENCE
            && self.settlers.iter().any(coming)
        {
            return None;
        }
        *work += 1;
        if *work == HUSH_TICKS && self.audience(id).is_empty() {
            self.yard.told_at = (now + AGAIN).saturating_sub(REST);
            let s = &mut self.settlers[i];
            (s.telling, s.speech) = (None, Some(("Ладно, потом расскажу", now + 40)));
            return Some(false);
        }
        let part = (TALE_TICKS - HUSH_TICKS) / 3;
        if *work >= HUSH_TICKS && *work < TALE_TICKS && (*work - HUSH_TICKS).is_multiple_of(part) {
            let line = what.lines()[((*work - HUSH_TICKS) / part) as usize];
            self.settlers[i].speech = Some((line, now + part as u64 - 5));
        }
        if *work < TALE_TICKS {
            return None;
        }
        self.told(i, what);
        Some(true)
    }

    /// Досказали: слушатели делают выводы, а пережитое вместе уже не так страшно.
    fn told(&mut self, i: usize, what: Outcome) {
        let (me, name, now) = (self.settlers[i].id, self.settlers[i].name, self.tick);
        let heard: Vec<usize> = self.audience(me).into_iter().filter(|&j| self.settlers[j].work >= HEARD).collect();
        let ids: Vec<u32> = heard.iter().map(|&j| self.settlers[j].id).collect();
        self.yard.told_at = now;
        self.settlers[i].telling = None;
        if let Some(t) = self.settlers[i].tales.iter_mut().find(|t| t.what == what) {
            t.heard.extend(&ids);
        }
        if ids.is_empty() {
            return;
        }
        self.stats.tales += 1;
        self.log(format!("{name} рассказывает у огня, {}", what.label()));
        let (moral, odds) = (what.moral(), self.odds(Chance::TaleLink));
        // Говоря вслух, иной раз и сам понимаешь, что это было.
        if !self.settlers[i].holds(moral) && self.dawns(i, Glimpse::Truth(moral), odds) {
            self.settlers[i].realize(moral, Source::Seen);
        }
        let known = self.settlers[i].holds(moral);
        let mut spoke = known;
        if known {
            self.settlers[i].speech = Some((what.insight(), now + 60));
        }
        for &j in &heard {
            if !self.settlers[j].holds(moral) && (known || self.dawns(j, Glimpse::Truth(moral), odds)) {
                self.teach_truth(i, j, moral);
                self.stats.morals += 1;
                if !spoke {
                    self.settlers[j].speech = Some((what.insight(), now + 60));
                    spoke = true;
                }
            }
            let s = &mut self.settlers[j];
            s.loneliness = (s.loneliness - 20.0).max(0.0);
            s.feel(("рассказ у костра", 6.0), now + FEELING_TICKS);
        }
        for id in ids {
            self.change_bond(me, id, 1.5);
        }
        let s = &mut self.settlers[i];
        (s.strain, s.loneliness) = ((s.strain - 6.0).max(0.0), (s.loneliness - 25.0).max(0.0));
        s.feel(("выслушали", 8.0), now + FEELING_TICKS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hex;
    use crate::act::Progress;

    /// Трое у костра: первый вернулся с охоты.
    fn fireside(what: Outcome) -> World {
        let mut world = World::new(1);
        world.settlers.truncate(3);
        for (k, s) in world.settlers.iter_mut().enumerate() {
            s.truths.retain(|t| t.0 != what.moral());
            (s.pos, s.carry, s.hunger, s.fatigue) = (Hex::new(1, k as i32 - 1), None, 0.0, 0.0);
        }
        world.tick = 10_000;
        world.relight();
        world.live_through(0, what);
        world
    }

    fn offers(world: &World, i: usize) -> Option<Goal> {
        let mut options = vec![];
        world.weigh_tale(i, &mut options);
        options.first().map(|o| o.0)
    }

    /// Рассказать один раз; `who` слушает.
    fn tell(world: &mut World, who: &[usize]) -> bool {
        let id = world.settlers[0].id;
        let mut works = [0; 3];
        let all: Vec<usize> = [0].into_iter().chain(who.iter().copied()).collect();
        for &i in &all {
            (world.settlers[i].goal, world.settlers[i].plan) = (Goal::Tale(id), [Action::Tale(id)].into());
        }
        let mut ended = false;
        for _ in 0..=TALE_TICKS {
            world.tick += 1;
            for &i in &all {
                if world.settlers[i].plan.is_empty() {
                    continue;
                }
                let step = world.perform(i, Action::Tale(id), &mut works[i]);
                world.settlers[i].work = works[i];
                if !matches!(step, Progress::Going) {
                    ended |= i == 0 && matches!(step, Progress::Done);
                    (world.settlers[i].goal, world.settlers[i].work) = (Goal::Idle, 0);
                    world.settlers[i].plan.clear();
                }
            }
        }
        ended
    }

    #[test]
    fn who_understood_tells_the_moral_and_nobody_hears_it_twice() {
        let mut world = fireside(Outcome::Struck);
        let id = world.settlers[0].id;
        assert_eq!(
            (offers(&world, 0), offers(&world, 1)),
            (Some(Goal::Tale(id)), None),
            "рассказывает тот, с кем было"
        );
        world.settlers[0].realize(Truth::Pack, Source::Seen);
        assert!(tell(&mut world, &[1, 2]));
        assert!(world.settlers.iter().all(|s| s.holds(Truth::Pack)));
        assert_eq!((world.stats.tales, world.stats.morals), (1, 2));
        world.tick += REST;
        assert_eq!(offers(&world, 0), None, "все уже слышали");
    }

    #[test]
    fn listeners_may_see_what_the_teller_did_not() {
        let guessed = (0..60).any(|k| {
            let mut world = fireside(Outcome::Empty);
            world.tick += 1_000 * k;
            world.live_through(0, Outcome::Empty);
            tell(&mut world, &[1, 2]);
            !world.settlers[0].holds(Truth::Lures) && world.settlers[1].holds(Truth::Lures)
        });
        assert!(guessed);
    }

    #[test]
    fn a_cry_from_the_dark_ends_the_tale() {
        let mut world = fireside(Outcome::Slain);
        assert!(offers(&world, 0).is_some());
        (world.settlers[2].pos, world.settlers[2].called_at) = (Hex::new(40, 0), Some(world.tick));
        for i in 0..2 {
            world.settlers[i].goal = Goal::Tale(world.settlers[0].id);
            assert_eq!(offers(&world, i), None);
        }
    }

    #[test]
    fn a_tale_needs_ears_and_grows_old() {
        let mut world = fireside(Outcome::Slain);
        assert!(!tell(&mut world, &[]), "никто не подсел");
        assert_eq!(world.stats.tales, 0);
        world.tick += REST;
        assert!(offers(&world, 0).is_some(), "расскажет в другой раз");
        world.tick += Law::TaleFades.range().1 as u64;
        assert_eq!(offers(&world, 0), None, "давно это было");
    }
}
