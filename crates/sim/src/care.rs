//! Уход за больным. Кашель, стон и рану видно со стороны, и люди помогают, как умеют: приносят попить
//! и поесть, промывают рану, сидят рядом.
//!
//! Забота копится от этих дел и понемногу уходит, а пока она есть, болезнь отпускает быстрее. Сперва помогают
//! из жалости и приязни. Что это ещё и лечит, замечают потом: и тот, кого выходили, и тот, кто выхаживал.
//! Помощь не всегда к добру: кто не знает о стоячей воде, принесёт её, а сидя вплотную к кашляющему, заболеешь сам.

use crate::cold::COUGH;
use crate::gut::GRIPE;
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::Trait;
use crate::society::Deed;
use crate::{Goal, Hex, Item, Settler, World};

/// С такой глубины рана видна и нездешнему глазу: больному помогают.
const DEEP: f32 = 22.0;
/// Сколько заботы прибавляет каждое дело; вся посиделка — столько же, сколько кружка и миска.
const CUPFUL: f32 = 0.25;
const RINSED: f32 = 0.25;
pub(crate) const FED: f32 = 0.25;
const SAT: f32 = 0.50;
pub(crate) const SIT_TICKS: u32 = 220;
const HAND_TICKS: u32 = 45;
/// Сколько тиков больного не отрывают от дел, когда к нему подсели.
const GREETING: u64 = 60;
/// Посидев, дают отдохнуть.
const SIT_AGAIN: u64 = 900;
/// С такой жажды больному уже несут воды: чуть раньше, чем он встанет сам.
const DRY: f32 = 18.0;
/// Сильнее этого больной в сиделки не годится.
const UNFIT: f32 = 30.0;
const NEAR: u32 = 12;
/// Какую долю болезни надо быть под присмотром, чтобы было что замечать.
const NOTICED: f32 = 0.10;
const FEELING_TICKS: u64 = 1_500;

/// Чем помочь: попить, промыть рану, посидеть рядом. Воду берут отсюда, а без места — кипячёную у костра.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aid {
    Drink(Option<Hex>),
    Wash(Option<Hex>),
    Sit,
}

impl Aid {
    pub(crate) fn same_kind(self, other: Aid) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// Откуда вода; `None` — воды не нужно.
    pub(crate) fn source(self) -> Option<Option<Hex>> {
        match self {
            Aid::Drink(from) | Aid::Wash(from) => Some(from),
            Aid::Sit => None,
        }
    }
}

/// Что вместе с болезнью уносит силы.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sap {
    Hunger,
    Cold,
}

/// Как идёт нынешняя болезнь: сколько заботы сейчас и сколько её было.
#[derive(Clone, Debug, Default)]
pub struct Care {
    /// От 0 до 1.
    pub now: f32,
    sum: f32,
    ticks: u32,
    /// Кто помогал в этой болезни.
    pub by: Vec<u32>,
    sat_at: Option<u64>,
}

impl Settler {
    /// Насколько болен на вид, из 100; 0 — со стороны не заметно.
    pub fn illness(&self) -> f32 {
        let seen = |ill: f32, from: f32| if ill >= from { ill } else { 0.0 };
        let wound = self.wound.map_or(0.0, |w| seen(w.depth, DEEP).max(w.fester));
        seen(self.cold, COUGH).max(seen(self.gut, GRIPE)).max(wound)
    }

    pub fn ailing(&self) -> bool {
        self.illness() > 0.0
    }

    /// Болезнь ещё не ушла совсем, хотя со стороны её могут уже не замечать.
    fn unwell(&self) -> bool {
        self.ailing() || self.cold > 0.0 || self.gut > 0.0
    }
}

impl World {
    /// Во сколько раз быстрее отпускает болезнь того, о ком заботятся.
    pub(crate) fn nursed(&self, i: usize) -> f32 {
        1.0 + self.law(Law::CareHelps) * self.settlers[i].care.now
    }

    /// Сколько здоровья за тик уносит болезнь вместе с голодом или холодом, и что из них хуже.
    /// Сытого и согретого болезнь не губит никогда, а уход бережёт силы.
    pub(crate) fn sapping(&self, i: usize) -> Option<(Sap, f32)> {
        let (s, brink) = (&self.settlers[i], self.law(Law::IllBrink));
        let press = |need: f32| (need - brink).max(0.0) / (100.0 - brink);
        let (hunger, cold) = (press(s.hunger), press(s.chill));
        let toll = self.law(Law::IllSaps) * s.illness() / 100.0 * (hunger + cold) / self.nursed(i);
        (toll > 0.0).then_some((if hunger >= cold { Sap::Hunger } else { Sap::Cold }, toll))
    }

    /// Несёт ли кто-нибудь этому человеку именно это.
    pub(crate) fn expects(&self, id: u32, aid: Aid) -> bool {
        self.settlers.iter().any(|x| matches!(x.goal, Goal::Nurse(who, a) if who == id && a.same_kind(aid)))
    }

    /// Можно ли ему сейчас помочь вот так.
    fn welcomes(&self, o: &Settler, aid: Aid) -> bool {
        if o.spell.is_some() || o.outburst.is_some() || o.torch > 0 || !self.is_safe(o.pos) || !o.ailing() {
            return false;
        }
        match aid {
            Aid::Sit => o.asleep() || o.goal.leisurely(),
            // Кто уже сам идёт к воде, тому нести незачем.
            _ if o.asleep() || matches!(o.goal, Goal::Drink(_) | Goal::Sip | Goal::Wash(_)) => false,
            Aid::Drink(_) => o.thirst > DRY,
            Aid::Wash(_) => self.wants_rinse(o),
        }
    }

    /// Откуда принести воды больному. Из лужи не понесёт тот, кто о ней знает, и не возьмёт знающий больной.
    fn water_to_bring(&self, s: &Settler, o: &Settler) -> Option<Option<Hex>> {
        if self.yard.boiled > 0 {
            return Some(None);
        }
        let (hex, still) = self.water_for(s)?;
        let wary = s.holds(Truth::StillGripes) || o.holds(Truth::StillGripes);
        (!(still && wary) && self.vessel(s).is_some()).then_some(Some(hex))
    }

    /// Помочь больному. Добрый и близкий помогут и так, а кто знает, что уход лечит, поможет любому.
    pub(crate) fn weigh_nursing(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Nurse(id, aid) = s.goal
            && self.person(id).is_some_and(|o| self.welcomes(o, aid))
        {
            return options.push((s.goal, 0.75));
        }
        let fit = s.carry.is_none() && s.torch == 0 && s.hunger < 70.0 && s.fatigue < 80.0 && s.illness() < UNFIT;
        if !fit || s.heedless() || self.fire_is_dying() || self.on_watch(s.id) {
            return;
        }
        let wise = s.holds(Truth::CareHeals);
        let nature = if s.is(Trait::Kind) { 0.15 } else { 0.0 } + if wise { 0.15 } else { 0.0 };
        for o in self.settlers.iter().filter(|o| o.id != s.id && o.ailing() && o.pos.distance(s.pos) <= NEAR) {
            let regard = self.regard(s.id, o.id);
            let warmth = nature + (regard.liking + regard.trust) / 400.0 + 0.1 * o.illness() / 100.0;
            // Видно, что человек тает: откладывать нельзя.
            let warmth = warmth + if o.sapped.is_some() { 0.15 } else { 0.0 };
            let mut offer = |aid: Aid, pull: f32| {
                if self.welcomes(o, aid) && !self.expects(o.id, aid) {
                    options.push((Goal::Nurse(o.id, aid), pull));
                }
            };
            // Воды принесут и тому, кого не любят.
            if let Some(from) = self.water_to_bring(s, o) {
                offer(Aid::Drink(from), 0.44 + warmth.max(0.0) + 0.2 * o.thirst / 100.0);
                if s.holds(Truth::DirtFesters) || s.holds(Truth::WashHeals) {
                    offer(Aid::Wash(from), 0.52 + warmth.max(0.0));
                }
            }
            let rested = o.care.sat_at.is_none_or(|at| self.tick > at + SIT_AGAIN);
            if rested && !self.avoids(s, o.id) {
                offer(Aid::Sit, 0.34 + warmth);
            }
        }
    }

    /// Насколько близко подсаживаются. Кто знает, что кашель переходит, держится поодаль.
    pub(crate) fn bedside(&self, s: &Settler, o: &Settler) -> u32 {
        if o.cold >= COUGH && s.holds(Truth::ColdSpreads) { 2 } else { 1 }
    }

    /// Вкладывает тик; `None` — не вышло, `true` — помог.
    pub(crate) fn nurse(&mut self, i: usize, id: u32, aid: Aid, work: &mut u32) -> Option<bool> {
        let j = self.settlers.iter().position(|o| o.id == id)?;
        let (now, me) = (self.tick, self.settlers[i].id);
        let near = self.settlers[j].pos.distance(self.settlers[i].pos) <= 2;
        let asleep = self.settlers[j].asleep();
        if aid == Aid::Sit {
            if !near || !self.settlers[j].ailing() {
                // Больной встал и ушёл или поправился: сколько посидели, столько и посидели.
                return (*work > 0).then(|| self.sat(i, j, *work));
            }
            if *work == 0 {
                self.settlers[j].care.sat_at = Some(now);
                if !asleep {
                    self.settlers[i].speech = Some(("Посижу с тобой", now + 40));
                    self.settlers[j].listening = Some((me, now + GREETING));
                }
            } else if *work == 45 && !asleep {
                self.settlers[j].speech = Some(("Хорошо, что ты здесь", now + 40));
            }
            *work += 1;
            // Присели и тут же разошлись — не в счёт.
            if *work == SIT_TICKS / 3 {
                self.credit(i, j, 0.0);
            }
            let care = &mut self.settlers[j].care;
            care.now = (care.now + SAT / SIT_TICKS as f32).min(1.0);
            return Some(*work >= SIT_TICKS && self.sat(i, j, *work));
        }
        if !near || asleep || self.settlers[i].carried(Item::Water) == 0 {
            return None;
        }
        let (line, reply) = match aid {
            Aid::Wash(_) => ("Дай руку, промою", "Щиплет… Спасибо"),
            _ => ("Вот, попей", "Спасибо…"),
        };
        self.converse(i, j, *work, HAND_TICKS, line, reply);
        *work += 1;
        if *work < HAND_TICKS {
            return Some(false);
        }
        self.settlers[i].carry = None;
        let from = aid.source()?;
        let gain = if let Aid::Wash(_) = aid {
            if !self.rinse_wound(j, from) {
                return None;
            }
            RINSED
        } else {
            self.drain_cup(j, from);
            CUPFUL
        };
        self.stats.nursed += 1;
        self.credit(i, j, gain);
        self.deed(i, Deed::Nurse, Some(id));
        let (name, other) = (self.settlers[i].name, self.settlers[j].name);
        let what = if let Aid::Wash(_) = aid { "промыта рана" } else { "вода больному" };
        self.log(format!("{name}: {what} ({other})"));
        Some(true)
    }

    fn sat(&mut self, i: usize, j: usize, work: u32) -> bool {
        if work < SIT_TICKS / 3 {
            return true;
        }
        let (id, until) = (self.settlers[j].id, self.tick + FEELING_TICKS);
        for k in [i, j] {
            let s = &mut self.settlers[k];
            s.loneliness = (s.loneliness - 25.0).max(0.0);
        }
        let o = &mut self.settlers[j];
        o.strain = (o.strain - 8.0).max(0.0);
        o.feel(("кто-то сидел рядом", 7.0), until);
        self.stats.sat_by += 1;
        self.deed(i, Deed::Nurse, Some(id));
        let (name, other) = (self.settlers[i].name, self.settlers[j].name);
        self.log(format!("{name} рядом с больным ({other})"));
        true
    }

    /// Помощь идёт в счёт: и больному легче, и он помнит, кто помогал.
    pub(crate) fn credit(&mut self, i: usize, j: usize, gain: f32) {
        let me = self.settlers[i].id;
        let care = &mut self.settlers[j].care;
        care.now = (care.now + gain).min(1.0);
        if !care.by.contains(&me) {
            care.by.push(me);
        }
    }

    /// Болезнь за тик: забота понемногу уходит, а когда всё прошло, вспоминают, кто был рядом.
    pub(crate) fn convalesce(&mut self, i: usize) {
        let fade = 1.0 / self.law(Law::CareLasts);
        let s = &mut self.settlers[i];
        if s.ailing() || s.care.ticks > 0 && s.unwell() {
            s.care.ticks += 1;
            s.care.sum += s.care.now;
            s.care.now = (s.care.now - fade).max(0.0);
            return;
        }
        if s.care.ticks == 0 {
            return;
        }
        let care = std::mem::take(&mut s.care);
        let share = care.sum / care.ticks as f32;
        if share < NOTICED || care.by.is_empty() {
            return;
        }
        let (me, name, until) = (s.id, s.name, self.tick + FEELING_TICKS);
        s.feel(("помогли в болезни", 8.0), until);
        self.stats.recovered += 1;
        let helpers: Vec<usize> =
            (0..self.settlers.len()).filter(|&k| care.by.contains(&self.settlers[k].id)).collect();
        let names: Vec<&str> = helpers.iter().map(|&k| self.settlers[k].name).collect();
        if !names.is_empty() {
            self.log(format!("{name}: болезнь позади, рядом были: {}", names.join(", ")));
        }
        for &k in &helpers {
            let id = self.settlers[k].id;
            self.renown_of_care(k);
            self.change_regard(me, id, (6.0, 9.0, 4.0));
            self.change_regard(id, me, (4.0, 2.0, 0.0));
        }
        // Чем больше было заботы, тем заметнее, что без неё болели бы дольше.
        let odds = self.odds(Chance::CareLink) * (2.0 * share).min(1.0);
        for k in helpers.into_iter().chain([i]) {
            if !self.settlers[k].holds(Truth::CareHeals) && self.dawns(k, Glimpse::Truth(Truth::CareHeals), odds) {
                self.discover(k, Truth::CareHeals, "наблюдение");
                self.settlers[k].speech = Some(("Вместе и болезнь отступает скорее!", self.tick + 50));
            }
        }
    }
}
