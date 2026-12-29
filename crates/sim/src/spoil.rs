//! Гниение и сушка. Запас не вечен: свежее вянет, вялое гниёт, а гнилое заражает соседей.
//!
//! Срока у отдельного плода нет, есть только вид. Каждый миг любой свежий плод может завянуть
//! с одним и тем же шансом, поэтому одинаковые с виду плоды одинаковы и на деле.
//!
//! Сушат у костра, на палках. Сунув плод в огонь, видят, как он сморщивается, отсюда и мысль.
//! Сушёный не гниёт, но он не так сытен, и после него хочется пить.

use crate::craft::{Aspect, Craft};
use crate::fruit::{Food, State};
use crate::house::HOME_RADIUS;
use crate::lore::{Fuel, Truth};
use crate::soil::Matter;
use crate::{Fruit, Goal, Hex, Item, Kind, Settler, World, noise};

/// Как часто проверяют запас.
const CHECK: u64 = 50;
/// Сколько палок с плодами помещается у костра.
pub(crate) const RACKS: u8 = 4;
/// Во сколько раз быстрее портится то, что лежит рядом с гнилым.
const TAINT: f32 = 1.6;
/// Сколько сушёных плодов на человека держат про запас.
const PUT_BY: f32 = 4.0;
const SIGHT: u32 = 4;

/// Палка с плодами у костра.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rack {
    /// С какой стороны огня стоит.
    pub slot: u8,
    pub fruit: Fruit,
    pub n: u32,
    /// Как нарезали: см. `Aspect::Slice`. Это видно сразу, а чем кончится — потом.
    pub way: u8,
    /// Сколько уже сохнет, 0..1.
    pub done: f32,
}

impl World {
    pub fn racks(&self) -> &[Rack] {
        &self.yard.racks
    }

    /// Что лежит в запасе из еды: вид, состояние и сколько.
    pub fn provisions(&self) -> Vec<(Food, State, u32)> {
        let mut all: Vec<(Food, State, u32)> = Vec::new();
        for item in Item::foods().filter(|&i| self.stock(i) > 0) {
            let (Some(food), state, n) = (item.food(), item.state(), self.stock(item)) else { continue };
            match all.iter_mut().find(|x| (x.0, x.1) == (food, state)) {
                Some(x) => x.2 += n,
                None => all.push((food, state, n)),
            }
        }
        all
    }

    /// Сколько тиков в среднем держится такая еда. Закон мира, свой у каждого вида.
    pub(crate) fn keeps(&self, item: Item) -> Option<f32> {
        let fresh = |kind: Kind| self.law_of(crate::odds::Law::FruitKeeps, kind.index() as i64);
        match item {
            Item::Fruit(f) => match f.state {
                State::Fresh => Some(fresh(f.kind)),
                State::Wilted => Some(0.6 * fresh(f.kind)),
                State::Rotten => Some(9_000.0),
                State::Dried => None,
                // Мокрое портится скорее всего.
                State::Soaked => Some(0.35 * fresh(f.kind)),
            },
            Item::Stew(kind) => Some(0.6 * fresh(kind)),
            // Выдохнется и уйдёт в уксус.
            Item::Brew(_) => Some(15_000.0),
            Item::Herb(_) => Some(self.law(crate::odds::Law::HerbKeeps)),
            _ => None,
        }
    }

    pub(crate) fn rotten(&self) -> u32 {
        Item::foods().filter(|i| i.state() == State::Rotten).map(|i| self.stock(i)).sum()
    }

    /// Запас портится понемногу.
    pub(crate) fn spoil(&mut self) {
        let lit = self.fire().fuel > 0.0;
        // Сколько сохнет плод, решает мир.
        let span = self.law(crate::odds::Law::FruitDries);
        for rack in self.yard.racks.iter_mut().filter(|_| lit) {
            rack.done = (rack.done + 1.0 / span).min(1.0);
        }
        self.cure_sheaves();
        self.steep();
        self.wear_baskets();
        self.watch_smoke();
        if !self.tick.is_multiple_of(CHECK) {
            return;
        }
        let taint = if self.rotten() > 0 { TAINT } else { 1.0 };
        let (mut rotted, mut withered) = (false, 0);
        let herbs = crate::Herb::ALL.map(Item::Herb);
        for item in Item::foods().chain(Kind::all().map(Item::Brew)).chain(herbs) {
            let have = self.stock(item);
            let Some(life) = self.keeps(item).filter(|_| have > 0) else { continue };
            // Гнилому хуже уже не станет, и само оно рассыпается своим чередом.
            let taint = if item.state() == State::Rotten || matches!(item, Item::Herb(_)) { 1.0 } else { taint };
            // Что в яме, лежит отдельно от гнили, и там прохладнее.
            let ((airy, cool), loose) = (self.shelter(item), self.loose(item));
            let odds = |k: u32| CHECK as f32 / life * if k < loose { taint / airy } else { 1.0 / cool };
            let roll = |k: u32| noise::hash01(self.seed ^ 379, self.tick as i64, item.index() as i64, k as i64);
            let lost = |k: &u32| roll(*k) < odds(*k);
            let below = (loose..have).filter(lost).count() as u32;
            let gone = below + (0..loose).filter(lost).count() as u32;
            if gone == 0 {
                continue;
            }
            *self.stock_mut(item) -= gone;
            self.unkeep(item, below);
            match item {
                Item::Fruit(f) if f.state == State::Fresh => {
                    let wilted = Item::Fruit(Fruit { state: State::Wilted, ..f });
                    *self.stock_mut(wilted) += gone;
                    if below > 0 {
                        self.keep(wilted, below);
                    }
                }
                Item::Fruit(f) if matches!(f.state, State::Wilted | State::Soaked) => {
                    *self.stock_mut(Item::Fruit(Fruit { state: State::Rotten, ..f })) += gone;
                    self.stats.rotted += gone;
                    rotted = true;
                }
                Item::Stew(kind) => self.turn(kind, gone),
                Item::Herb(_) => withered += gone,
                _ => {}
            }
        }
        if withered > 0 {
            self.herbs_withered(withered);
        }
        let near = |s: &Settler| s.pos.distance(self.yard.pos) <= SIGHT && !s.asleep();
        let seer = self.settlers.iter().position(|s| near(s) && !s.holds(Truth::Rots));
        if let Some(i) = seer.filter(|_| rotted) {
            self.discover(i, Truth::Rots, "наблюдение");
            self.settlers[i].speech = Some(("Фу, сгнило!", self.tick + 50));
        }
    }

    // --- сушка ---

    /// Чем занять палку: сперва тем, что скоро сгниёт, и только тем, что можно есть сырым.
    pub(crate) fn fruit_to_dry(&self, s: &Settler) -> Option<(Item, u32)> {
        let worth = |item: Item| {
            let Item::Fruit(f) = item else { return None };
            let food = item.food()?;
            let good = s.belief(food).is_some_and(|b| b.savour.edible) && self.esteem(s, food) > 0.0;
            let sound = matches!(f.state, State::Fresh | State::Wilted);
            let n = if s.carry.is_some() { s.carried(item) } else { self.stock(item) }.min(item.fits(2));
            let hurry = if f.state == State::Wilted { 4.0 } else { 0.0 };
            (good && sound && n > 0).then_some((item, n, hurry + self.stock(item) as f32))
        };
        Item::foods().filter_map(worth).max_by(|a, b| a.2.total_cmp(&b.2)).map(|x| (x.0, x.1))
    }

    pub(crate) fn weigh_spoil(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Dry | Goal::TakeDown(_) | Goal::Dump(_)) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || self.is_high() {
            return;
        }
        // Гнилое выносят, пока не испортилось остальное.
        let rotten = self.rotten();
        if rotten > 0
            && self.others_after(i, |g| matches!(g, Goal::Dump(_))) == 0.0
            && let Some(hex) = self.midden(s)
        {
            options.push((Goal::Dump(hex), (0.26 + 0.03 * rotten as f32).min(0.44)));
        }
        if !self.makes(s, Craft::Drying) {
            return;
        }
        let taken = |slot: u8| self.others_after(i, |g| g == Goal::TakeDown(slot)) > 0.0;
        if let Some(rack) = self.yard.racks.iter().find(|r| r.done >= 1.0 && !taken(r.slot)) {
            options.push((Goal::TakeDown(rack.slot), 0.42));
        }
        let busy = self.others_after(i, |g| g == Goal::Dry) > 0.0;
        // Пока не знают, что выйдет, хватает и одной палки.
        let room = if s.master_of(Craft::Drying) { RACKS as usize } else { 1 };
        let people = self.folk() as f32;
        // Впрок сушат не без меры: на чёрный день хватит и нескольких обедов на каждого.
        let dried = Item::foods().filter(|i| i.state() == State::Dried).map(|i| self.stock(i)).sum::<u32>() as f32;
        if busy
            || dried >= PUT_BY * people
            || self.yard.racks.len() >= room
            || !self.hot()
            || self.meals() <= 1.3 * people
        {
            return;
        }
        // Мысль приходит тому, кто видел, что делает с плодом огонь.
        let eager = match (s.holds(Truth::Dries), s.holds(Truth::Burns(Fuel::Fruit))) {
            (true, _) => Some(0.38),
            (false, true) if s.holds(Truth::Rots) => Some(0.33),
            (false, true) => self.urge(s, Craft::Drying),
            _ => None,
        };
        if self.fruit_to_dry(s).is_some() {
            options.extend(eager.map(|e| (Goal::Dry, e)));
        }
    }

    /// Нарезать и насадить на палку у огня.
    pub(crate) fn hang(&mut self, i: usize, fruit: Fruit, n: u32) -> bool {
        let sound = matches!(fruit.state, State::Fresh | State::Wilted);
        let slot = self.free_slot();
        let (Some(slot), true) = (slot, sound && n > 0 && self.fire().fuel > 0.0) else { return false };
        let way = self.hunch_at(i, Aspect::Slice);
        self.yard.racks.push(Rack { slot, fruit, n, way, done: 0.0 });
        true
    }

    /// Снять с палки. Теперь видно, высохло ли оно, а где хранить, решают тут же.
    pub(crate) fn take_down(&mut self, i: usize, slot: u8) -> bool {
        let ready = self.yard.racks.iter().position(|r| r.slot == slot && r.done >= 1.0);
        let Some(k) = ready.filter(|_| self.settlers[i].carry.is_none()) else { return false };
        let rack = self.yard.racks.remove(k);
        let store = self.hunch_at(i, Aspect::Store);
        if !self.outcome(i, Craft::Drying, &[rack.way, store]) {
            return false;
        }
        self.settlers[i].carry = Some((Item::Fruit(Fruit { state: State::Dried, ..rack.fruit }), rack.n));
        self.stats.dried += rack.n;
        self.witness(i, Truth::Dries);
        true
    }

    // --- гнилое ---

    /// Куда вынести гнилое. Кто знает, что земля от него темнеет, несёт на грядку.
    fn midden(&self, s: &Settler) -> Option<Hex> {
        let wise = s.holds(Truth::Compost);
        let near = self.around_fire(HOME_RADIUS);
        let soil = |h: Hex| {
            let tile = self.tiles.get(&h).filter(|t| t.terrain.passable() && t.heap.is_empty())?;
            let top = tile.top().filter(|c| c.matter == Matter::Turf && c.grade < 2)?;
            let bed = wise && tile.crop.is_some();
            let far = h.distance(self.yard.pos);
            (far >= 3 && self.is_safe(h) && !self.built_on(h)).then_some((bed, far, top.grade, h.q, h.r))
        };
        near.into_iter().filter_map(soil).max().map(|x| Hex::new(x.3, x.4))
    }

    pub(crate) fn rot_to_dump(&self, s: &Settler) -> Option<(Item, u32)> {
        if let Some(held) = s.carry {
            return (held.0.state() == State::Rotten).then_some(held);
        }
        let rotten = Item::foods().filter(|&i| i.state() == State::Rotten && self.stock(i) > 0);
        rotten.max_by_key(|&i| self.stock(i)).map(|i| (i, self.stock(i).min(i.fits(2))))
    }

    /// Гниль перепревает в земле, и земля темнеет.
    pub(crate) fn compost(&mut self, i: usize, hex: Hex) -> bool {
        let Some(tile) = self.tiles.get_mut(&hex) else { return false };
        let top = tile.soils.last_mut().filter(|c| c.matter == Matter::Turf && c.grade < 2);
        let Some(top) = top else { return true };
        top.grade += 1;
        self.stats.composted += 1;
        if !self.settlers[i].holds(Truth::Compost) {
            self.witness(i, Truth::Compost);
            self.settlers[i].speech = Some(("От гнили земля потемнела!", self.tick + 50));
        }
        true
    }

    /// Насколько охотнее съедят это сейчас: вялое доедают, сушёное берегут.
    pub(crate) fn thrift(item: Item) -> f32 {
        match item.state() {
            State::Fresh => 0.0,
            State::Wilted => 0.12,
            State::Soaked => 0.20,
            State::Dried => -0.35,
            State::Rotten => -2.0,
        }
    }
}
