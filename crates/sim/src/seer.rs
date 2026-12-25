//! Знахарь. Никто его не назначает: у кого с духом было больше дел, чем у прочих, к тому и идут спрашивать,
//! что значит знак или зов.
//!
//! Знает он не больше других. Толкует по тому, что видит сам: есть ли в деле толк, спокойна ли тьма, верит ли
//! духу. Кубика здесь нет, а ошибка есть: верно ли сказано, покажут последствия. Сбылось — слушают охотнее,
//! не сбылось — доверие уходит, и спрашивать начинают того, кто спорил и оказался прав.

use crate::odds::Law;
use crate::settler::Trait;
use crate::society::IN_SIGHT;
use crate::wish::{Mind, Wish};
use crate::{Hex, Settler, Tide, World};

/// Сколько тиков ищут случая спросить. Не вышло — решают сами.
const ASK_TICKS: u64 = 700;
/// Сколько тиков помнят толкование, которое ничем не кончилось.
const RECALL_TICKS: u64 = 12_000;
pub(crate) const CONSULT_TICKS: u32 = 40;
/// Насколько слово знахаря весит для того, кто у него не спрашивал, а только слышал.
const HEARSAY: f32 = 0.5;
/// Насколько надо опережать другого, чтобы слушали тебя, а не его: на одно дело, сделанное самому, а не увиденное.
const LEAD: f32 = 0.75;
/// Какой доли прежнего опыта хватает, чтобы от знахаря или лекаря не отвернулись.
const HOLDS: f32 = 0.6;
const FEELING_TICKS: u64 = 1_500;

/// Что человек хочет спросить у знахаря.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Riddle {
    pub hex: Hex,
    /// Звали его самого, а не явили знак для всех.
    pub call: bool,
    until: u64,
}

/// Толкование: добрый знак или дурной.
#[derive(Clone, Debug)]
pub(crate) struct Reading {
    pub hex: Hex,
    by: u32,
    good: bool,
    until: u64,
    /// Кто слышал и с какого тика с этим считается.
    told: Vec<(u32, u64)>,
    disputed: Vec<u32>,
}

/// Толкование для подсказки.
pub struct Omen {
    pub by: &'static str,
    pub good: bool,
    pub against: Vec<&'static str>,
}

impl World {
    /// Что говорят о знаке в этом месте.
    pub fn omens(&self, hex: Hex) -> Vec<Omen> {
        let name = |id| self.name_of(id).unwrap_or("кто-то");
        let here = self.readings.iter().filter(|r| r.hex == hex);
        here.map(|r| Omen { by: name(r.by), good: r.good, against: r.disputed.iter().map(|&d| name(d)).collect() })
            .collect()
    }

    /// Кто спрашивает о духе у этого человека.
    pub fn asked_by(&self, id: u32) -> usize {
        self.settlers.iter().filter(|s| s.seer == Some(id)).count()
    }

    /// Насколько услышанное толкование сдвигает мнение: вверх или вниз.
    pub(crate) fn word(&self, s: &Settler, hex: Hex) -> f32 {
        let heard = self.readings.iter().filter(|r| r.hex == hex && r.told.iter().any(|t| t.0 == s.id));
        let own = |r: &&Reading| r.by == s.id || s.seer == Some(r.by);
        let Some(r) = heard.max_by_key(own) else { return 0.0 };
        let weight = self.law(Law::SeerWord) * if own(&r) { 1.0 } else { HEARSAY };
        if r.good { weight } else { -weight }
    }

    /// Когда человек последний раз слышал толкование этого знака.
    pub(crate) fn told_at(&self, id: u32, hex: Hex) -> Option<u64> {
        let here = self.readings.iter().filter(|r| r.hex == hex).flat_map(|r| &r.told);
        here.filter(|t| t.0 == id).map(|t| t.1).max()
    }

    /// Как этот человек сам растолковал знак.
    pub(crate) fn own_reading(&self, id: u32, hex: Hex) -> Option<bool> {
        self.readings.iter().find(|r| r.hex == hex && r.by == id).map(|r| r.good)
    }

    /// Захочет ли человек сперва спросить у знахаря.
    pub(crate) fn would_ask(&self, s: &Settler, hex: Hex) -> bool {
        s.seer.is_some_and(|id| self.person(id).is_some()) && self.told_at(s.id, hex).is_none()
    }

    pub(crate) fn puzzle(&mut self, i: usize, hex: Hex, call: bool) {
        self.settlers[i].riddle = Some(Riddle { hex, call, until: self.tick + ASK_TICKS });
    }

    /// Толкует по тому, что видит сам.
    fn interpret(&self, s: &Settler, hex: Hex, wish: Option<&Wish>) -> bool {
        let nature = |t, by| if s.is(t) { by } else { 0.0 };
        let tide = match self.sea.tide {
            Tide::Calm => 0.0,
            Tide::Omen => -0.25,
            Tide::High => -0.4,
        };
        let sense = wish.map_or_else(|| 0.25 - self.peril(s, hex), |w| self.merit(w));
        let nature = nature(Trait::Brave, 0.1) - nature(Trait::Careful, 0.1) - nature(Trait::Grumpy, 0.05);
        sense + tide + nature + 0.5 * s.esteem.unwrap_or(0.0) >= 0.0
    }

    /// Растолковать знак вслух: слышат все, кто рядом.
    pub(crate) fn proclaim(&mut self, k: usize, hex: Hex, wish: Option<&Wish>) {
        let me = self.settlers[k].id;
        if self.readings.iter().any(|r| r.hex == hex && r.by == me) {
            return;
        }
        let good = self.interpret(&self.settlers[k], hex, wish);
        let now = self.tick;
        self.readings.push(Reading {
            hex,
            by: me,
            good,
            until: now + RECALL_TICKS,
            told: vec![(me, now + 1)],
            disputed: Vec::new(),
        });
        self.stats.readings += 1;
        let (line, what) = if good {
            ("Добрый это знак. Послушаем", "знак добрый")
        } else {
            ("Не к добру это. Не надо", "знак дурной")
        };
        self.settlers[k].speech = Some((line, now + 60));
        let name = self.settlers[k].name;
        self.log(format!("{name} толкует волю духа: {what}"));
        let pos = self.settlers[k].pos;
        for j in 0..self.settlers.len() {
            let s = &self.settlers[j];
            if j != k && !s.asleep() && s.spell.is_none() && s.pos.distance(pos) <= IN_SIGHT {
                self.hear_reading(j, k, hex, wish);
            }
        }
    }

    /// Услышал толкование. Кого оно не убедило, тот спорит.
    fn hear_reading(&mut self, j: usize, k: usize, hex: Hex, wish: Option<&Wish>) {
        let (id, by, now) = (self.settlers[j].id, self.settlers[k].id, self.tick);
        let Some(r) = self.readings.iter().position(|r| r.hex == hex && r.by == by) else { return };
        if self.readings[r].told.iter().any(|t| t.0 == id) {
            return;
        }
        self.readings[r].told.push((id, now + 1));
        let s = &mut self.settlers[j];
        s.think_of_spirit(0.0);
        // Кто хотел спросить о знаке, тот уже услышал. О своём зове спросит сам.
        if s.riddle.is_some_and(|q| q.hex == hex && !q.call) {
            s.riddle = None;
        }
        let Some(wish) = wish else { return };
        let good = self.readings[r].good;
        let s = &self.settlers[j];
        let line = match self.judge_wish(s, wish, self.word(s, hex)) {
            Mind::Wary if good => "Не верю. Недобрый это знак",
            Mind::Willing if !good => "А по-моему, дух хочет добра",
            _ => return,
        };
        self.settlers[j].speech = Some((line, now + 60));
        self.readings[r].disputed.push(id);
        self.change_bond(id, by, -2.0);
        self.stats.disputes += 1;
        let (a, b) = (self.settlers[j].name, self.settlers[k].name);
        self.log(format!("{a} и {b} спорят, чего хочет дух"));
    }

    /// Спросил у знахаря. `false` — ответить тот не может.
    pub(crate) fn consult(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.settlers.iter().position(|o| o.id == id && !o.asleep() && o.spell.is_none()) else {
            return false;
        };
        let Some(riddle) = self.settlers[i].riddle.take() else { return false };
        let wish = self.wishes.iter().find(|w| w.hex == riddle.hex).cloned();
        self.proclaim(k, riddle.hex, wish.as_ref());
        self.hear_reading(i, k, riddle.hex, wish.as_ref());
        self.stats.consulted += 1;
        if riddle.call {
            // Это всё тот же зов, а не новый.
            let s = &mut self.settlers[i];
            s.pestered = (s.pestered - 1.0).max(0.0);
            self.beckon(self.settlers[i].id, riddle.hex);
        }
        true
    }

    pub(crate) fn weigh_riddle(&self, i: usize, options: &mut Vec<(crate::Goal, f32)>) {
        let s = &self.settlers[i];
        let (Some(riddle), Some(id)) = (s.riddle, s.seer) else { return };
        if !self.is_high() && self.is_safe(s.pos) && self.within_call(s, id) {
            options.push((crate::Goal::Consult(id), if riddle.call { 0.9 } else { 0.62 }));
        }
    }

    /// Дело с духом чем-то кончилось: тот, кто был в нём сам, понимает духа лучше.
    pub(crate) fn wiser(&mut self, i: usize, by: f32) {
        self.settlers[i].insight += by;
    }

    /// Стало видно, верно ли толковали знаки в этих местах.
    pub(crate) fn settle_readings(&mut self, places: &[Hex], blessed: bool) {
        let (done, left) = std::mem::take(&mut self.readings).into_iter().partition(|r| places.contains(&r.hex));
        self.readings = left;
        let done: Vec<Reading> = done;
        for r in done {
            let right = r.good == blessed;
            let sign = if right { 1.0 } else { -1.0 };
            for &(id, _) in r.told.iter().filter(|t| t.0 != r.by) {
                self.change_regard(id, r.by, (0.0, 4.0 * sign, 6.0 * sign));
            }
            for id in r.disputed.iter().filter(|_| !right) {
                // Кто спорил, тот оказался прав, и это запомнили.
                if let Some(s) = self.settlers.iter_mut().find(|s| s.id == *id) {
                    s.insight += 1.0;
                }
                self.change_regard(r.by, *id, (0.0, 2.0, 6.0));
            }
            let now = self.tick;
            let Some(s) = self.settlers.iter_mut().find(|s| s.id == r.by) else { continue };
            let (feeling, line, news) = if right {
                (("толкование сбылось", 4.0), "Говорю же: дух не молчит", "толкование сбылось")
            } else {
                (("дух оказался не так прост", -3.0), "Плохо я понимаю духа", "толкование не сбылось")
            };
            s.insight = (s.insight + if right { 1.0 } else { -1.5 }).max(0.0);
            s.feel(feeling, now + FEELING_TICKS);
            if !s.asleep() {
                s.speech = Some((line, now + 50));
            }
            let name = s.name;
            self.stats.came_true += right as u32;
            self.log(format!("{name}: {news}"));
        }
    }

    /// К кому из своих идти с вопросом: к тому, у кого за плечами больше.
    pub(crate) fn guide(
        &self,
        s: &Settler,
        old: Option<u32>,
        (least, lead): (f32, f32),
        worth: fn(&Settler) -> f32,
    ) -> Option<u32> {
        let fit = |o: &&Settler| o.id != s.id && o.hearth == s.hearth && !self.avoids(s, o.id);
        let own = worth(s);
        let best = self
            .settlers
            .iter()
            .filter(fit)
            .filter(|o| worth(o) >= least && worth(o) >= own + lead)
            .max_by(|a, b| worth(a).total_cmp(&worth(b)).then(b.id.cmp(&a.id)));
        // Привычного не меняют, пока он не оплошал или его не обогнали.
        let old = old.and_then(|id| self.settlers.iter().filter(fit).find(|o| o.id == id));
        let old = old.filter(|o| worth(o) >= HOLDS * least && worth(o) >= own);
        match (old, best) {
            (Some(old), Some(best)) if worth(best) < worth(old) + lead => Some(old.id),
            (Some(old), None) => Some(old.id),
            (_, best) => best.map(|o| o.id),
        }
    }

    pub(crate) fn tend_seers(&mut self) {
        let now = self.tick;
        self.readings.retain(|r| now < r.until);
        if self.settlers.iter().all(|s| s.insight == 0.0 && s.seer.is_none()) {
            return;
        }
        let least = self.law(Law::SeerAt);
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            let seer = self.guide(s, s.seer, (least, LEAD), |o| o.insight);
            let s = &mut self.settlers[i];
            s.seer = seer;
            if s.riddle.is_some_and(|r| now >= r.until) || seer.is_none() {
                s.riddle = None;
            }
        }
        for i in 0..self.settlers.len() {
            let revered = self.asked_by(self.settlers[i].id) > 0;
            let s = &mut self.settlers[i];
            let (before, name) = (std::mem::replace(&mut s.revered, revered), s.name);
            if revered && !before {
                self.stats.seers += 1;
                self.log(format!("{name}: теперь о духе спрашивают здесь"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camp::tests::woodland;
    use crate::summons::Reply;
    use crate::{Action, Goal};

    const SIGN: Hex = Hex { q: 7, r: 0 };

    /// Все дома и бодры, а первый понимает духа лучше других.
    fn home() -> World {
        let mut world = woodland();
        world.lamps[0].fuel = 14.0;
        for (k, s) in world.settlers.iter_mut().enumerate() {
            (s.pos, s.torch, s.carry, s.esteem) = (Hex::new(1, k as i32 - 2), 0, None, Some(0.0));
            s.traits = [Trait::Kind, Trait::Chatty];
        }
        world.relight();
        world.settlers[0].insight = 6.0;
        world.tend_seers();
        world
    }

    fn look(world: &mut World) {
        world.tick = world.tick.next_multiple_of(10);
        world.tend_wishes();
        world.tick += 1;
    }

    #[test]
    fn people_turn_to_whoever_has_dealt_with_the_spirit_most() {
        let mut world = home();
        let wise = world.settlers[0].id;
        assert!(world.settlers[1..].iter().all(|s| s.seer == Some(wise)));
        assert!(world.settlers[0].revered && world.settlers[0].seer.is_none());
        // Немного обогнать мало, а оплошавшего забывают.
        world.settlers[1].insight = 6.5;
        world.tend_seers();
        assert_eq!(world.settlers[2].seer, Some(wise));
        world.settlers[1].insight = 8.0;
        world.tend_seers();
        assert_eq!(world.settlers[2].seer, Some(world.settlers[1].id));
        for s in &mut world.settlers {
            s.insight = 0.5;
        }
        world.tend_seers();
        assert!(world.settlers.iter().all(|s| s.seer.is_none() && !s.revered));
    }

    #[test]
    fn the_seer_reads_what_is_plain_to_see() {
        let mut world = home();
        world.toggle_site(SIGN);
        let wish = world.wishes[0].clone();
        assert!(world.interpret(&world.settlers[0], SIGN, Some(&wish)));
        world.sea.tide = Tide::High;
        assert!(!world.interpret(&world.settlers[0], SIGN, Some(&wish)), "в прилив добра не ждут");
        world.sea.tide = Tide::Calm;
        world.settlers[0].esteem = Some(-0.8);
        assert!(!world.interpret(&world.settlers[0], SIGN, Some(&wish)), "кто боится духа, видит дурное");
    }

    #[test]
    fn a_bad_reading_turns_people_away_and_a_believer_argues() {
        let mut world = home();
        world.settlers[0].esteem = Some(-0.8);
        world.settlers[2].esteem = Some(0.9);
        world.toggle_site(SIGN);
        look(&mut world);
        look(&mut world);
        assert!(!world.wills(&world.settlers[1], SIGN), "послушали знахаря");
        assert!(!world.wills(&world.settlers[0], SIGN), "знахарь держится своего слова");
        assert!(world.wills(&world.settlers[2], SIGN), "верящий духу стоит на своём");
        let omens = world.omens(SIGN);
        assert!(omens.len() == 1 && !omens[0].good && omens[0].against == [world.settlers[2].name]);
        assert!(world.settlers.iter().all(|s| s.riddle.is_none()));
    }

    #[test]
    fn even_a_believing_seer_keeps_to_a_bad_reading() {
        let mut world = home();
        world.settlers[0].traits = [Trait::Brave, Trait::Chatty];
        world.settlers[0].esteem = Some(0.1);
        world.sea.tide = Tide::High;
        world.toggle_site(SIGN);
        look(&mut world);
        look(&mut world);
        assert!(!world.omens(SIGN)[0].good && !world.wills(&world.settlers[0], SIGN));
    }

    #[test]
    fn whoever_is_puzzled_goes_and_asks() {
        let mut world = home();
        // Знахарь далеко от знака и сам его не видит.
        world.settlers[0].pos = Hex::new(-6, 0);
        world.settlers[1].pos = Hex::new(5, 0);
        assert!(world.is_safe(world.settlers[0].pos) && world.is_safe(world.settlers[1].pos));
        world.toggle_site(SIGN);
        look(&mut world);
        let id = world.settlers[0].id;
        assert!(world.settlers[1].riddle.is_some() && !world.wills(&world.settlers[1], SIGN), "сперва спросит");
        assert!(world.weigh(1).iter().any(|o| o.0 == Goal::Consult(id)));
        let plan = world.plan(&world.settlers[1], Goal::Consult(id)).expect("дойдёт");
        assert_eq!(plan.back(), Some(&Action::Consult(id)));
        assert!(world.consult(1, id));
        world.tick += 1;
        look(&mut world);
        assert!(world.settlers[1].riddle.is_none() && world.wills(&world.settlers[1], SIGN));
    }

    #[test]
    fn with_no_chance_to_ask_people_decide_for_themselves() {
        let mut world = home();
        world.settlers[0].pos = Hex::new(-6, 0);
        world.settlers[1].pos = Hex::new(5, 0);
        world.toggle_site(SIGN);
        look(&mut world);
        world.tick += ASK_TICKS;
        world.tend_seers();
        look(&mut world);
        assert!(world.wills(&world.settlers[1], SIGN));
    }

    #[test]
    fn a_doubtful_call_is_taken_to_the_seer_first() {
        let dark = Hex::new(12, 0);
        let mut world = home();
        world.settlers[0].esteem = Some(0.8);
        let (caller, seer) = (world.settlers[1].id, world.settlers[0].id);
        world.settlers[1].esteem = Some(-0.05);
        assert_eq!(world.beckon(caller, dark), Some(Reply::Asks));
        assert!(world.settlers[1].summons.is_none());
        assert!(world.consult(1, seer));
        assert!(world.settlers[1].summons.is_some(), "знахарь сказал, что зов добрый");
        assert!(world.settlers[1].riddle.is_none());
    }

    #[test]
    fn time_shows_whether_the_reading_was_right() {
        let after = |blessed: bool| {
            let mut world = home();
            world.settlers[2].esteem = Some(-0.9);
            world.toggle_site(SIGN);
            look(&mut world);
            assert!(world.omens(SIGN)[0].good && world.omens(SIGN)[0].against.len() == 1);
            world.settle_readings(&[SIGN], blessed);
            assert!(world.omens(SIGN).is_empty());
            let ids = (world.settlers[1].id, world.settlers[0].id);
            (world.settlers[0].insight, world.settlers[2].insight, world.regard(ids.0, ids.1).respect)
        };
        let (right, wrong) = (after(true), after(false));
        assert!(right.0 > 6.0 && wrong.0 < 6.0, "{right:?} {wrong:?}");
        assert!(wrong.1 > right.1, "спорившему зачли");
        assert!(right.2 > wrong.2);
    }

    #[test]
    fn only_dealings_with_the_spirit_make_a_seer() {
        let mut world = woodland();
        world.tend_seers();
        assert!(world.settlers.iter().all(|s| s.insight == 0.0 && s.seer.is_none()));
        let i = 0;
        world.toggle_site(SIGN);
        look(&mut world);
        world.fulfil(i, SIGN);
        world.unveiled = None;
        world.sea.count += 1;
        world.tend_wishes();
        assert!(world.settlers[i].insight > world.settlers[1].insight, "сделавший понял больше того, кто смотрел");
    }
}
