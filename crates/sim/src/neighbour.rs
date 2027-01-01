//! Как люди живут рядом с роюном: прикармливают в стороне, чешут бок, гонят и спорят, кто виноват.
//!
//! Он помнит каждого, как и щекан, но привыкает медленнее. Сытому грядка не нужна, поэтому кормят его не только
//! от доброты, но и с расчётом: подальше от двора, от посаженного и припрятанного. Кто кормит, того он подпускает,
//! даже с факелом, а со временем даёт и почесать бок. Кто гнал, на того бросается, почти не предупреждая.
//!
//! Вывернули грядку — ищут виноватого, и судят по тому, что сами знают и видели: рядом лежала чья-то гниль, или
//! кто-то его прикормил, или винить некого, кроме самого зверя. Из таких ссор вырастают уговоры (`pact.rs`).

use crate::fruit::{Size, State};
use crate::house::HOME_RADIUS;
use crate::lore::Truth;
use crate::odds::Law;
use crate::ring::{FROM_PALM, STROKED};
use crate::rooter::{Heap, Rooter, Temper};
use crate::settler::Trait;
use crate::society::{Deed, IN_SIGHT, OFFENCE};
use crate::tale::Outcome;
use crate::{Fruit, Goal, Hex, Item, Settler, World};

/// С такой привычки человек его не тревожит, а с такой может почесать бок. 1 — ближе некуда.
pub(crate) const TRUSTS: f32 = 0.3;
const CLOSE_TIE: f32 = 0.6;
/// С такой привычки человек уже считает, что приручает его.
const BEGUN: f32 = 0.05;
/// С такой обиды он предупреждает вдвое короче.
const RESENTS: f32 = -0.2;
pub(crate) const BAIT_TICKS: u32 = 20;
pub(crate) const SCRATCH_TICKS: u32 = 110;
/// Сколько плодов кладут за раз и насколько насыщает один.
const PORTION: u32 = 3;
pub(crate) const BAIT_FILLS: f32 = 0.33;
/// Насколько дальше двора кладут угощение и на сколько шагов от того, что жалко.
const ASIDE: u32 = 8;
const GUARDED: u32 = 4;
/// Как далеко идут почесать и с какого расстояния он ждёт своего человека.
const WALK: u32 = 8;
const AWAITS: u32 = 3;
/// На сколько шагов от потери ищут, чем его приманило.
const LURES: u32 = 5;
/// С какой неприязнью его уже не кормят от одной доброты.
const SOURED: f32 = -0.3;
const LONELY: f32 = 55.0;
const FEELING_TICKS: u64 = 1_500;

/// Угощение для роюна: горка плодов на земле.
#[derive(Clone, Copy, Debug)]
pub struct Bait {
    pub pos: Hex,
    pub fruit: Fruit,
    pub n: u32,
    pub by: u32,
    pub(crate) since: u64,
}

/// Кто его кормил, когда и кто это видел.
#[derive(Clone, Debug)]
pub(crate) struct Fed {
    by: u32,
    at: u64,
    saw: Vec<u32>,
}

impl Rooter {
    /// Как он относится к этому человеку: от −1, помнит обиду, до 1, свой.
    pub fn tie(&self, id: u32) -> f32 {
        self.ties.iter().find(|t| t.0 == id).map_or(0.0, |t| t.1)
    }

    /// Не тревожится ли, когда этот человек рядом.
    pub fn trusts(&self, id: u32) -> bool {
        self.tie(id) >= TRUSTS
    }

    /// Даёт ли этому человеку почесать бок.
    pub fn close_to(&self, id: u32) -> bool {
        self.tie(id) >= CLOSE_TIE
    }

    pub fn resents(&self, id: u32) -> bool {
        self.tie(id) <= RESENTS
    }

    pub(crate) fn warm(&mut self, id: u32, by: f32) {
        match self.ties.iter_mut().find(|t| t.0 == id) {
            Some(t) => t.1 = (t.1 + by).clamp(-1.0, 1.0),
            None => self.ties.push((id, by.clamp(-1.0, 1.0))),
        }
    }
}

impl Settler {
    /// Добро или зло, пережитое рядом с роюном, меняет мнение о нём.
    pub(crate) fn regard_rooter(&mut self, by: f32) {
        self.rooter_bias = (self.rooter_bias + by).clamp(-1.0, 1.0);
    }
}

impl World {
    pub fn baits(&self) -> &[Bait] {
        &self.fauna.rooters.baits
    }

    fn rooter_by(&self, id: u32) -> Option<&Rooter> {
        self.rooters().iter().find(|r| r.id == id)
    }

    // --- прикормка ---

    /// Чем его угостить: сперва гнилым, оно никому не нужно, потом тем, что самому не по вкусу.
    pub(crate) fn bait_for(&self, s: &Settler) -> Option<(Item, u32)> {
        let fits = |i: &Item| matches!(i, Item::Fruit(f) if f.size != Size::Big);
        if let Some(held) = s.carry {
            return Some(held).filter(|h| fits(&h.0));
        }
        let rotten = |i: Item| i.state() == State::Rotten;
        let spare = self.meals() > self.folk() as f32 * self.law(Law::RooterSpare);
        // Кто понял, отчего он плешивеет, гнилого ему не даст.
        let kind = s.holds(Truth::RotBalds);
        let offers = |i: Item| if rotten(i) { !kind } else { spare };
        let stored = Item::foods().filter(fits).filter(|&i| self.loose(i) > 0 && offers(i));
        let dull = |i: Item| i.food().map_or(0.0, |f| -self.esteem(s, f));
        let pick = stored.max_by(|&a, &b| {
            let key = |i: Item| (rotten(i), dull(i), self.loose(i), i.index());
            key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal)
        })?;
        Some((pick, self.loose(pick).min(PORTION).min(pick.fits(2))))
    }

    /// Где положить: на свету, в стороне от двора и всего, что жалко, и поближе к его лёжке.
    pub(crate) fn bait_spot(&self, id: u32) -> Option<Hex> {
        let r = self.rooter_by(id)?;
        let smells = self.law(Law::RooterSmells) as u32;
        let yard = self.yard.pos;
        let dear: Vec<Hex> = self.treasured().collect();
        let fits = |h: &Hex| {
            let gap = h.distance(r.home);
            h.distance(yard) > HOME_RADIUS + 1
                && (2..=smells).contains(&gap)
                && !self.built_on(*h)
                && !self.heaped(*h)
                && !self.fire_near(*h)
                && self.tiles.get(h).is_some_and(|t| t.crop.is_none() && t.heap.is_empty())
                && dear.iter().all(|x| x.distance(*h) > GUARDED)
        };
        let near = self.around_fire(HOME_RADIUS + ASIDE);
        near.into_iter().filter(fits).min_by_key(|h| (h.distance(r.home) + h.distance(yard), h.q, h.r))
    }

    /// Прикормить или почесать.
    pub(crate) fn weigh_rooter(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.rooters().is_empty() || !self.rooter_known(s.id) {
            return;
        }
        if let Goal::Bait(_) | Goal::Scratch(_) = s.goal {
            return options.push((s.goal, 0.7));
        }
        if self.is_high() || s.carry.is_some() || s.torch > 0 || s.hunger > 60.0 || self.fire_is_dying() {
            return;
        }
        let since = |at: Option<u64>| at.map_or(f32::MAX, |at| (self.tick - at) as f32);
        let taken = |goal: Goal| self.settlers.iter().any(|o| o.id != s.id && o.goal == goal);
        if since(s.scratched_at) > self.law(Law::RooterItches) {
            let waits = |r: &&Rooter| {
                r.close_to(s.id)
                    && s.would_touch(r)
                    && matches!(r.temper, Temper::Calm | Temper::Roots | Temper::Basks)
                    && r.pos.distance(s.pos) <= WALK
                    && self.is_safe(r.pos)
                    && !taken(Goal::Scratch(r.id))
            };
            if let Some(r) = self.rooters().iter().find(waits) {
                options.push((Goal::Scratch(r.id), 0.5 + 0.15 * s.loneliness / 100.0));
            }
        }
        if since(s.baited_at) <= self.law(Law::RooterTreats) || s.abides(Deed::Fatten) {
            return;
        }
        // Одному он просто нравится, другой рассчитывает: сытый не пойдёт рыть посаженное.
        let drawn = [Trait::Kind, Trait::Curious, Trait::Cheerful].into_iter().any(|t| s.is(t));
        let fond = (drawn || s.loneliness > LONELY) && s.rooter_bias > SOURED && !self.recalls_hunger(s);
        // Кому прикормка не по душе, тот не станет и хитрить.
        let sly = s.holds(Truth::RooterFinds) && s.verdict(Deed::Fatten) > OFFENCE && self.treasured().next().is_some();
        let friend = self.rooters().iter().any(|r| r.trusts(s.id));
        if !fond && !sly && !friend || self.bait_for(s).is_none() {
            return;
        }
        let unfed = |r: &&Rooter| {
            !r.resents(s.id)
                && !taken(Goal::Bait(r.id))
                && self.baits().iter().all(|b| b.pos.distance(r.home) > self.law(Law::RooterSmells) as u32)
        };
        let yard = self.yard.pos;
        let near = self.rooters().iter().filter(unfed).min_by_key(|r| (r.home.distance(yard), r.id));
        if let Some(r) = near.filter(|r| self.bait_spot(r.id).is_some()) {
            // У кого он уже ел, тот и носит дальше: самому интересно, подпустит ли.
            let begun = self.rooters().iter().any(|r| r.tie(s.id) > BEGUN);
            let push = 0.08 * sly as u32 as f32 + 0.10 * begun as u32 as f32;
            options.push((Goal::Bait(r.id), 0.42 + push + 0.08 * s.loneliness / 100.0));
        }
    }

    /// Положить угощение на землю.
    pub(crate) fn lay_bait(&mut self, i: usize, hex: Hex) -> bool {
        let Some((Item::Fruit(fruit), n)) = self.settlers[i].carry else { return false };
        if !self.tiles.contains_key(&hex) || self.fenced(hex) {
            return false;
        }
        let now = self.tick;
        let (by, pos, name) = (self.settlers[i].id, self.settlers[i].pos, self.settlers[i].name);
        self.fauna.rooters.baits.push(Bait { pos: hex, fruit, n, by, since: now });
        let saw = |s: &&Settler| !s.asleep() && s.pos.distance(pos) <= IN_SIGHT;
        let saw = self.settlers.iter().filter(saw).map(|s| s.id).collect();
        self.fauna.rooters.fed.push(Fed { by, at: now, saw });
        let s = &mut self.settlers[i];
        (s.carry, s.baited_at) = (None, Some(now));
        let sly = s.holds(Truth::RooterFinds);
        s.speech = Some((if sly { "Ешь тут, а грядки не трогай" } else { "Угощайся, рылатый" }, now + 50));
        self.stats.rooter_baits += 1;
        let who = if self.rooter_named() { "роюна" } else { "зверя" };
        self.log(format!("{name}: угощение для {who} в стороне от двора"));
        self.rooter_deed(i, Deed::Fatten);
        true
    }

    /// Съел один плод из горки. К тому, кто её положил, он понемногу привыкает.
    pub(crate) fn rooter_eats_bait(&mut self, k: usize, pos: Hex) {
        let Some(b) = self.fauna.rooters.baits.iter_mut().find(|b| b.pos == pos) else { return };
        b.n -= 1;
        let by = b.by;
        self.fauna.rooters.baits.retain(|b| b.n > 0);
        self.stats.rooter_baited += 1;
        self.grow_fond(k, by);
    }

    fn grow_fond(&mut self, k: usize, id: u32) {
        let (wins, now) = (self.law(Law::RooterWins), self.tick);
        let r = &mut self.fauna.rooters.all[k];
        let before = r.tie(id);
        r.warm(id, wins);
        let (at, after) = (r.pos, r.tie(id));
        let Some(i) = self.settlers.iter().position(|s| s.id == id) else { return };
        let sees = self.beast_watchers(at, |_| IN_SIGHT).contains(&i);
        let s = &mut self.settlers[i];
        if sees {
            s.regard_rooter(0.1);
            s.feel(("зверь ест угощение", 4.0), now + FEELING_TICKS);
        }
        if sees && before < TRUSTS && after >= TRUSTS {
            s.speech = Some(("Уже и не щетинится на меня!", now + 50));
        }
    }

    // --- почесать бок ---

    /// Ждёт ли он своего человека, который идёт его почесать.
    pub(crate) fn rooter_awaits(&self, r: &Rooter) -> bool {
        let comes = |s: &Settler| {
            s.goal == Goal::Scratch(r.id) && r.close_to(s.id) && s.pos.distance(r.pos) <= AWAITS && !s.asleep()
        };
        self.settlers.iter().any(comes)
    }

    /// Подойти с угощением, если он голоден, а еда есть, или так.
    pub(crate) fn scratch_offer(&self, s: &Settler, id: u32) -> Option<(Hex, Option<Item>)> {
        let r = self.rooter_by(id)?;
        let due =
            s.carry.is_some() || s.baited_at.is_none_or(|at| (self.tick - at) as f32 > self.law(Law::RooterTreats));
        let gift = if due && r.peckish() && !s.abides(Deed::Fatten) { self.bait_for(s).map(|b| b.0) } else { None };
        Some((r.pos, gift))
    }

    /// Чешет бок. `None` — ещё чешет.
    pub(crate) fn scratch(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let (me, pos, now) = (self.settlers[i].id, self.settlers[i].pos, self.tick);
        let here = |r: &Rooter| {
            r.id == id && r.close_to(me) && r.pos.distance(pos) <= 1 && matches!(r.temper, Temper::Calm | Temper::Basks)
        };
        let Some(k) = self.rooters().iter().position(here) else { return Some(false) };
        if *work == 0 && self.warn_of_bald(k, i) || !self.settlers[i].would_touch(&self.rooters()[k]) {
            return Some(false);
        }
        self.fauna.rooters.all[k].bask();
        if *work == 0 {
            let s = &mut self.settlers[i];
            s.speech = Some(("Ну, подставляй бок…", now + 50));
            if let Some((Item::Fruit(fruit), n)) = s.carry {
                s.carry = (n > 1).then_some((Item::Fruit(fruit), n - 1));
                (s.baited_at, s.speech) = (Some(now), Some(("С ладони взял! Губы мягкие!", now + 50)));
                self.fauna.rooters.all[k].sate(BAIT_FILLS);
                self.stats.rooter_hand += 1;
                self.touch_rooter(k, i, FROM_PALM);
                self.grow_fond(k, me);
                self.rooter_deed(i, Deed::Fatten);
            }
        }
        *work += 1;
        if *work < SCRATCH_TICKS {
            return None;
        }
        let named = self.rooter_named();
        self.stats.rooter_scratched += 1;
        self.touch_rooter(k, i, STROKED);
        let s = &mut self.settlers[i];
        s.scratched_at = Some(now);
        s.regard_rooter(0.34);
        s.loneliness = (s.loneliness - 20.0).max(0.0);
        s.strain = (s.strain - 5.0).max(0.0);
        s.feel(("зверь подставил бок", 8.0), now + FEELING_TICKS);
        if !s.rooter_friend {
            s.rooter_friend = true;
            s.speech = Some(("Жмурится! Понравилось!", now + 60));
            let (name, who) = (s.name, if named { "роюн" } else { "зверь" });
            self.log(format!("{name}: {who} даёт почесать бок"));
            self.live_openly(i, Outcome::Scratched);
        }
        Some(true)
    }

    // --- обида и вина ---

    /// Его прогнали: кто гнал, того он запомнит, а остальные рассудят, за дело ли.
    pub(crate) fn rooter_resents(&mut self, k: usize, range: u32) {
        let harm = self.law(Law::RooterEstranges);
        let (id, at) = (self.rooters()[k].id, self.rooters()[k].pos);
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            if s.goal == Goal::Rout(id) && s.pos.distance(at) <= range {
                self.fauna.rooters.all[k].warm(s.id, -harm);
                self.rooter_deed(i, Deed::Rout);
            }
        }
    }

    /// Гниль, которая могла его приманить: лежит рядом с потерей.
    fn bait_heap(&self, at: Hex) -> Option<&Heap> {
        let near = self.heaps().iter().filter(|h| h.pos.distance(at) <= LURES);
        near.min_by_key(|h| (h.pos.distance(at), h.pos.q, h.pos.r))
    }

    /// Чья вина, что он тут рылся: кто свалил рядом гниль, кто его прикормил или он сам.
    pub(crate) fn find_fault(&mut self, i: usize, at: Hex) {
        let (me, now) = (self.settlers[i].id, self.tick);
        let heap = self.settlers[i].holds(Truth::RooterRot).then(|| self.bait_heap(at)).flatten().map(|h| h.by);
        let recalls = self.law(Law::RooterBlame);
        let recent = |f: &&Fed| ((now - f.at) as f32) < recalls && (f.by == me || f.saw.contains(&me));
        let feeder = || self.fauna.rooters.fed.iter().rev().find(recent).map(|f| f.by);
        let fault = heap.map(|by| (by, Deed::Litter)).or_else(|| feeder().map(|by| (by, Deed::Fatten)));
        let fault = fault.filter(|f| self.person(f.0).is_some());
        self.settlers[i].regard_rooter(-0.25);
        let Some((by, deed)) = fault else { return };
        self.stats.rooter_blamed += 1;
        if by == me {
            let line = if deed == Deed::Litter {
                "Моя же гниль его приманила…"
            } else {
                "Это моё угощение его привадило…"
            };
            self.settlers[i].speech = Some((line, now + 60));
            return;
        }
        let line = if deed == Deed::Litter {
            "А кто тут гниль бросил?"
        } else {
            "А кто его прикармливал?"
        };
        self.settlers[i].speech = Some((line, now + 60));
        let score = 1.5 * self.settlers[i].verdict(deed);
        self.judge(i, by, deed, score, None, false);
        // Упрёк сказан вслух, и слышали его все.
        self.recur(i, deed);
    }

    /// Свалили гниль у двора. Кто знает, кого она приманит, тому это не по душе и без уговора.
    pub(crate) fn litter_by_yard(&mut self, i: usize, hex: Hex) {
        let close = hex.distance(self.yard.pos) <= HOME_RADIUS + 1;
        if !close {
            return;
        }
        self.rooter_deed(i, Deed::Litter);
    }

    /// Сделал при людях то, из-за чего о звере спорят. Кого это задело сильнее всех, тот говорит сразу,
    /// не дожидаясь беды, и из таких слов вырастает уговор, как и из ссор.
    fn rooter_deed(&mut self, i: usize, deed: Deed) {
        let (by, pos) = (self.settlers[i].id, self.settlers[i].pos);
        let settled = self.rules().contains(&deed);
        // Гниль у двора не по душе лишь тому, кто знает, кого она приманит.
        let minds = |s: &Settler| {
            s.id != by && s.verdict(deed) <= OFFENCE && (deed != Deed::Litter || s.holds(Truth::RooterRot))
        };
        let mut upset = self.beast_watchers(pos, |_| IN_SIGHT);
        upset.retain(|&w| minds(&self.settlers[w]));
        if settled || deed != Deed::Litter {
            self.deed(i, deed, None);
        } else {
            for &w in &upset {
                let score = self.settlers[w].verdict(deed);
                self.judge(w, by, deed, score, None, false);
            }
        }
        let worst = |&w: &usize| (self.settlers[w].verdict(deed), self.settlers[w].id);
        let first =
            upset.into_iter().min_by(|a, b| worst(a).partial_cmp(&worst(b)).unwrap_or(std::cmp::Ordering::Equal));
        let Some(w) = first.filter(|_| !settled) else { return };
        let line = match deed {
            Deed::Fatten => "Зря ты его приваживаешь!",
            Deed::Litter => "Не бросай тут гниль, придёт ведь!",
            _ => "Да оставь ты его, он смирный!",
        };
        self.settlers[w].speech = Some((line, self.tick + 60));
        self.stats.rooter_objected += 1;
        self.recur(w, deed);
    }

    /// Угощение со временем гниёт, а привычка и обида без повода слабеют.
    pub(crate) fn tend_neighbours(&mut self) {
        if !self.tick.is_multiple_of(100) {
            return;
        }
        let now = self.tick;
        let (rots, recalls) = (self.law(Law::BaitRots), self.law(Law::RooterBlame));
        let fade = 0.5f32.powf(100.0 / self.law(Law::RooterForgives));
        for b in std::mem::take(&mut self.fauna.rooters.baits) {
            if !self.tiles.contains_key(&b.pos) {
                continue;
            }
            if ((now - b.since) as f32) < rots {
                self.fauna.rooters.baits.push(b);
            } else {
                self.fauna.rooters.heaps.push(Heap::left(b.pos, b.fruit.kind, b.n, now, b.by));
            }
        }
        self.fauna.rooters.fed.retain(|f| ((now - f.at) as f32) < recalls);
        for r in &mut self.fauna.rooters.all {
            r.ties.iter_mut().for_each(|t| t.1 *= fade);
            r.ties.retain(|t| t.1.abs() > 0.02);
        }
    }

    /// Зверя не стало вместе с землёй: кто к нему привязался, скучает.
    pub(crate) fn miss_rooter(&mut self, gone: &Rooter) {
        let until = self.tick + 2 * FEELING_TICKS;
        for s in self.settlers.iter_mut().filter(|s| gone.trusts(s.id)) {
            s.feel(("зверя больше нет", -5.0), until);
            s.speech = Some(("Что-то рылатого нашего не видно…", self.tick + 60));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;
    use crate::act::Progress;
    use crate::husbandry::tests::sown;
    use crate::rooter::tests::{HOME, pass, rot, yard};

    /// Двор, где роюна видели и есть чем его угостить.
    fn fed_yard() -> (World, Item) {
        let mut world = yard();
        let item = rot(&world);
        *world.stock_mut(item) = 30;
        let s = &mut world.settlers[0];
        (s.traits, s.hunger) = ([Trait::Kind, Trait::Brave], 0.0);
        let id = s.id;
        world.fauna.rooters.meet(id);
        (world, item)
    }

    fn offers(world: &World, i: usize) -> Vec<Goal> {
        let mut options = vec![];
        world.weigh_rooter(i, &mut options);
        options.into_iter().map(|o| o.0).collect()
    }

    fn join(world: &mut World, at: Hex) -> usize {
        world.spawn(at);
        let i = world.settlers.len() - 1;
        let s = &mut world.settlers[i];
        (s.pos, s.torch, s.speech) = (at, 0, None);
        i
    }

    #[test]
    fn a_portion_laid_aside_fills_it_and_it_grows_used_to_the_giver() {
        let (mut world, item) = fed_yard();
        let id = world.rooters()[0].id;
        let me = world.settlers[0].id;
        assert_eq!(offers(&world, 0), [Goal::Bait(id)]);
        let spot = world.bait_spot(id).unwrap();
        assert!(spot.distance(world.yard.pos) > HOME_RADIUS + 1 && spot != HOME);
        world.settlers[0].carry = Some((item, 3));
        assert!(world.lay_bait(0, spot) && world.baits()[0].n == 3);
        assert!(offers(&world, 0).is_empty(), "только что кормили");
        pass(&mut world, 2_500);
        assert!(world.baits().is_empty(), "{:?}", world.rooters()[0]);
        assert_eq!(world.stats.rooter_baited, 3);
        assert!(!world.rooters()[0].peckish() || world.rooters()[0].temper == Temper::Sleeps);
        assert!(world.rooters()[0].tie(me) > 0.05);
        assert!(world.ruts().is_empty(), "сытый ничего не вырыл");
    }

    #[test]
    fn its_own_person_neither_angers_nor_scares_it() {
        let (mut world, _) = fed_yard();
        let me = world.settlers[0].id;
        world.fauna.rooters.all[0].warm(me, 0.5);
        (world.settlers[0].pos, world.settlers[0].torch) = (HOME.neighbors()[0], 300);
        world.fauna.rooters.all[0].rouse();
        pass(&mut world, 60);
        assert_eq!((world.stats.rooter_bristles, world.stats.rooter_driven), (0, 0));
        let near = world.rooters()[0].pos.neighbors()[1];
        let other = join(&mut world, near);
        world.settlers[other].torch = 300;
        pass(&mut world, 8);
        assert!(world.stats.rooter_driven > 0, "чужого огня боится по-прежнему");
    }

    #[test]
    fn it_lets_its_person_scratch_its_side_and_takes_food_from_the_palm() {
        let (mut world, item) = fed_yard();
        let (me, id) = (world.settlers[0].id, world.rooters()[0].id);
        world.fauna.rooters.all[0].rouse();
        assert!(matches!(world.perform(0, Action::Scratch(id), &mut 0), Progress::Failed), "чужому не даётся");
        world.fauna.rooters.all[0].warm(me, 0.8);
        world.settlers[0].pos = HOME.neighbors()[0];
        world.settlers[0].baited_at = None;
        assert!(offers(&world, 0).contains(&Goal::Scratch(id)));
        assert_eq!(world.scratch_offer(&world.settlers[0], id), Some((HOME, Some(item))));
        world.settlers[0].goal = Goal::Scratch(id);
        world.settlers[0].carry = Some((item, 1));
        world.settlers[0].loneliness = 50.0;
        let mut work = 0;
        loop {
            match world.perform(0, Action::Scratch(id), &mut work) {
                Progress::Going => pass(&mut world, 1),
                Progress::Done => break,
                _ => panic!("{work}: {:?}", world.rooters()[0]),
            }
            assert_eq!(world.rooters()[0].temper, Temper::Basks);
        }
        assert_eq!((world.stats.rooter_hand, world.stats.rooter_scratched), (1, 1));
        let s = &world.settlers[0];
        assert!(s.loneliness < 40.0 && s.carry.is_none() && s.rooter_bias > 0.0);
        assert!(s.tales.iter().any(|t| t.what == Outcome::Scratched));
        world.settlers[0].goal = Goal::Idle;
        pass(&mut world, 80);
        assert_ne!(world.rooters()[0].temper, Temper::Basks, "дальше идёт по своим делам");
    }

    #[test]
    fn who_drives_it_off_is_remembered_and_warned_shorter() {
        let (mut world, _) = fed_yard();
        let (me, id) = (world.settlers[0].id, world.rooters()[0].id);
        let out = HOME.neighbors()[3];
        for _ in 0..8 {
            let r = &mut world.fauna.rooters.all[0];
            r.pos = out;
            r.rouse();
            (world.settlers[0].pos, world.settlers[0].torch) = (out.neighbors()[3], 300);
            world.settlers[0].goal = Goal::Rout(id);
            pass(&mut world, 4);
        }
        assert!(world.rooters()[0].resents(me));
        assert!(world.rooter_warns(&world.rooters()[0], me) < world.law(Law::RooterWarns) as u32);
        assert!(offers(&world, 0).is_empty(), "такого не кормят: не подпустит");
    }

    #[test]
    fn the_blame_falls_on_rot_then_on_the_feeder_then_on_nobody() {
        let (mut world, item) = fed_yard();
        let other = join(&mut world, Hex::new(-1, 0));
        let (giver, at) = (world.settlers[other].id, Hex::new(3, 0));
        world.settlers[0].rooter_bias = -0.5;
        world.find_fault(0, at);
        assert!(world.settlers[0].grudges.is_empty(), "винить некого");
        world.settlers[other].carry = Some((item, 2));
        assert!(world.lay_bait(other, Hex::new(5, 1)));
        world.settlers[0].grudges.clear();
        world.find_fault(0, at);
        let blamed = |w: &World| w.settlers[0].grudges.iter().map(|g| (g.by, g.deed)).collect::<Vec<_>>();
        assert_eq!(blamed(&world), [(giver, Deed::Fatten)]);
        // Про гниль думает только тот, кто знает, что зверь на неё идёт.
        world.settlers[0].grudges.clear();
        world.heap_up(other, Hex::new(4, 0), item, 2);
        world.find_fault(0, at);
        assert_eq!(blamed(&world), [(giver, Deed::Fatten)]);
        world.settlers[0].grudges.clear();
        world.witness(0, Truth::RooterRot);
        world.find_fault(0, at);
        assert_eq!(blamed(&world), [(giver, Deed::Litter)]);
    }

    #[test]
    fn a_promise_keeps_from_feeding_and_from_driving_off() {
        let (mut world, _) = fed_yard();
        let promise = |deed| vec![crate::pact::Pact { deed, agreed: true, shamed: 0 }];
        world.settlers[0].pacts = promise(Deed::Fatten);
        assert!(offers(&world, 0).is_empty());
        let id = world.rooters()[0].id;
        sown(&mut world, HOME.neighbors()[3].neighbors()[3]);
        world.witness(0, Truth::RooterDin);
        let r = &mut world.fauna.rooters.all[0];
        r.pos = HOME.neighbors()[3];
        r.rouse();
        let routs = |w: &World| {
            let mut options = vec![];
            w.weigh_husbandry(0, &mut options);
            options.into_iter().any(|o| o.0 == Goal::Rout(id))
        };
        assert!(routs(&world));
        world.settlers[0].pacts = promise(Deed::Rout);
        assert!(!routs(&world));
    }

    #[test]
    fn who_was_robbed_and_who_befriended_it_judge_differently() {
        let (world, _) = fed_yard();
        let with = |bias| {
            let mut s = world.settlers[0].clone();
            s.rooter_bias = bias;
            (s.verdict(Deed::Fatten), s.verdict(Deed::Rout))
        };
        let (friend, robbed) = (with(1.0), with(-1.0));
        assert!(friend.0 > robbed.0 && friend.1 < robbed.1);
    }

    #[test]
    fn forgotten_bait_turns_into_a_heap_of_rot() {
        let (mut world, item) = fed_yard();
        world.settlers[0].carry = Some((item, 2));
        assert!(world.lay_bait(0, Hex::new(3, 2)));
        world.fauna.rooters.all.clear();
        world.tick += world.law(Law::BaitRots) as u64 + 100;
        world.tick -= world.tick % 100;
        world.tend_neighbours();
        assert!(world.baits().is_empty() && world.heaped(Hex::new(3, 2)));
    }

    #[test]
    fn who_knows_what_rot_draws_minds_it_by_the_yard_even_without_a_pact() {
        let blames = |truths: &[Truth], at: Hex| {
            let (mut world, item) = fed_yard();
            let other = join(&mut world, Hex::new(1, 1));
            truths.iter().for_each(|&t| world.witness(0, t));
            (world.settlers[0].pos, world.settlers[0].speech) = (Hex::new(1, 0), None);
            let score = world.settlers[0].verdict(Deed::Litter);
            assert!(world.heap_up(other, at, item, 2));
            (score, world.settlers[0].grudges.iter().any(|g| g.deed == Deed::Litter))
        };
        let close = Hex::new(2, 1);
        assert!(!blames(&[], close).1, "не знает, кого она приманит");
        let (score, minds) = blames(&[Truth::RooterRot, Truth::RooterFinds], close);
        assert_eq!(minds, score <= OFFENCE);
        assert!(score < blames(&[Truth::RooterRot], close).0, "роет посаженное — хуже вдвойне");
        let far = Hex::new(HOME_RADIUS as i32 + 2, 0);
        assert!(!blames(&[Truth::RooterRot, Truth::RooterFinds], far).1, "за двором пусть лежит");
    }

    #[test]
    fn who_fears_for_the_beds_objects_aloud_and_it_grows_into_a_pact() {
        let (mut world, item) = fed_yard();
        let giver = join(&mut world, Hex::new(1, 1));
        let third = join(&mut world, Hex::new(1, -1));
        for i in [0, third] {
            world.witness(i, Truth::RooterFinds);
            (world.settlers[i].rooter_bias, world.settlers[i].pos) = (-1.0, Hex::new(1, 0));
            assert!(world.settlers[i].verdict(Deed::Fatten) <= OFFENCE);
        }
        let mut times = 0;
        while !world.rules().contains(&Deed::Fatten) {
            world.settlers[giver].carry = Some((item, 1));
            (world.settlers[0].speech, world.settlers[third].speech) = (None, None);
            assert!(world.lay_bait(giver, Hex::new(2, 0)));
            assert!([0, third].iter().any(|&i| world.settlers[i].speech.is_some()), "молчать не станут");
            times += 1;
            assert!(times < 6);
        }
        assert!(times > 1, "с первого раза не договариваются");
        assert_eq!(world.stats.rooter_objected, times);
    }
}
