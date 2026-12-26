//! Масло и лампа. Палка сгорает быстро, и надолго оставить свет можно только в лампе.
//!
//! Путь к ней длинный: распробовать жирный плод, увидеть, как жир вспыхивает в огне, выдавить
//! его камнем, а потом научиться делать плошку и фитиль. Какие плоды жирные, решает мир.

use crate::clay::CLAY;
use crate::craft::{Aspect, Craft};
use crate::fruit::State;
use crate::fruit::{Food, Kind};
use crate::lore::{Thing, Tool, Truth};
use crate::{Fruit, Goal, Hex, Item, Settler, World};

/// Сколько огня в одной мере масла.
pub(crate) const OIL_FIRE: f32 = 2.5;
/// Лампа расходует масло одинаково, стоит она или её несут.
pub(crate) const OIL_BURN: f32 = 1.0 / 900.0;
/// Столько мер выходит из одной давки.
const YIELD: u32 = 2;
/// Про запас держат столько.
const RESERVE: u32 = 4;
/// Одну лампу держат у костра для вылазок.
const HAND_LAMPS: usize = 1;
/// Сколько ламп люди ставят сами. Остальные — по просьбе.
const OWN_LAMPS: usize = 2;
/// Не ближе друг к другу и к костру: два огня рядом ни к чему.
const APART: u32 = 5;
/// Плоская плошка среди исходов `Aspect::Bowl`.
const FLAT: u8 = 1;
/// Как часто пересматривают, какой свет держать.
const CHOOSE_TICKS: u64 = 50;
/// Отданную лампу снимают, когда масла в ней почти не осталось.
const UNMOUNT_LEFT: f32 = 0.1;
/// Сколько масла сверх нужды должно набраться, чтобы отданную лампу взяли обратно: целая давка.
const TAKE_BACK: f32 = YIELD as f32 * OIL_FIRE;

impl Settler {
    /// Знает ли человек, что этот плод жирный.
    pub(crate) fn knows_fat(&self, kind: Kind) -> bool {
        self.touch(kind).is_some_and(|t| t.oily)
            || crate::fruit::Prep::ALL
                .into_iter()
                .any(|prep| self.belief(Food { kind, prep }).is_some_and(|b| b.savour.oily))
    }
}

impl World {
    /// Жирный плод, который не жалко: без еды ради света не остаются.
    pub(crate) fn fat_fruit(&self, s: &Settler) -> Option<(Fruit, u32)> {
        if self.meals() < self.folk() as f32 + 2.0 {
            return None;
        }
        let fruits = Item::foods().filter_map(|item| match item {
            Item::Fruit(f)
                if matches!(f.state, State::Fresh | State::Wilted)
                    && s.knows_fat(f.kind)
                    && self.stock(item) >= f.size.per_pot() =>
            {
                Some(f)
            }
            _ => None,
        });
        fruits.max_by_key(|&f| self.stock(Item::Fruit(f))).map(|f| (f, f.size.per_pot()))
    }

    /// Нужна ли поселению ещё одна лампа.
    pub(crate) fn wants_lamp(&self) -> bool {
        let standing = self.lamps.iter().filter(|l| l.oil).count();
        let borne = self.settlers.iter().filter(|s| s.lamp.is_some() || s.carried(Item::Lamp) > 0).count();
        let stored = self.stock(Item::Lamp) as usize;
        (stored == 0 && self.sites.iter().any(|&h| self.agreed(h)))
            || stored + borne + standing < HAND_LAMPS + OWN_LAMPS
    }

    /// Хватит ли масла, чтобы лампу стоило зажигать.
    fn has_oil(&self) -> bool {
        self.stock(Item::Oil) > 0 || self.yard.dregs > OIL_FIRE / 2.0
    }

    /// Можно ли взять лампу вместо палки.
    pub fn lamp_ready(&self) -> bool {
        self.stock(Item::Lamp) > 0 && self.has_oil()
    }

    /// Можно ли поставить лампу: она в руках или в запасе, и есть что в неё налить.
    pub(crate) fn lamp_to_place(&self, s: &Settler) -> bool {
        self.stock(Item::Lamp) + s.carried(Item::Lamp) > 0 && self.has_oil()
    }

    /// Можно ли поставить её по своей воле, не забрав последнюю у тех, кто ходит во тьму.
    pub(crate) fn lamp_to_spare(&self, s: &Settler) -> bool {
        let borne = self.settlers.iter().filter(|o| o.lamp.is_some()).count();
        let stored = self.stock(Item::Lamp) as usize;
        self.lamp_to_place(s) && (s.carried(Item::Lamp) > 0 || stored + borne > HAND_LAMPS)
    }

    /// Налить в лампу: сколько огня в неё вошло.
    pub(crate) fn fill_lamp(&mut self) -> f32 {
        if self.stock(Item::Oil) > 0 {
            *self.stock_mut(Item::Oil) -= 1;
            return OIL_FIRE;
        }
        std::mem::take(&mut self.yard.dregs)
    }

    /// Слить несгоревшее обратно. Остатки копятся, пока не наберётся мера.
    pub(crate) fn decant(&mut self, fire: f32) {
        self.yard.dregs += fire;
        while self.yard.dregs >= OIL_FIRE {
            self.yard.dregs -= OIL_FIRE;
            *self.stock_mut(Item::Oil) += 1;
        }
    }

    /// Взять лампу в руку и зажечь.
    pub(crate) fn take_lamp(&mut self, i: usize) {
        *self.stock_mut(Item::Lamp) -= 1;
        let burn = self.fill_lamp() / OIL_BURN;
        (self.settlers[i].torch, self.settlers[i].lamp) = (burn.round() as u32, Some(0));
        self.settlers[i].lamp_since = self.tick;
    }

    /// Вернуть лампу к запасам вместе с маслом.
    pub(crate) fn stow_lamp(&mut self, i: usize) {
        self.settlers[i].put_out();
        if let Some(oil) = self.settlers[i].lamp.take() {
            self.settlers[i].smoulder = None;
            *self.stock_mut(Item::Lamp) += 1;
            self.decant(oil as f32 * OIL_BURN);
        }
    }

    /// У костра потухшую лампу ставят к запасам.
    pub(crate) fn shelve_lamps(&mut self) {
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            if s.lamp.is_some() && s.torch == 0 && s.pos.distance(self.yard.pos) <= 1 {
                self.stow_lamp(i);
            }
        }
    }

    /// Нужна ли глина на плошку.
    pub(crate) fn wants_bowl(&self) -> bool {
        self.wants_lamp() && self.settlers.iter().any(|s| s.holds(Truth::Press))
    }

    /// Есть ли из чего скрутить фитиль.
    fn has_wick(&self, s: &Settler, rock: bool) -> bool {
        s.has_rope || (s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.can_haft(s, rock))
    }

    /// Не хватает ли до лампы одной только глины.
    pub(crate) fn lacks_only_bowl(&self) -> bool {
        let ready = |s: &Settler| s.holds(Truth::Press) && self.has_wick(s, self.nearest_rock(s.pos).is_some());
        self.stock(CLAY) == 0 && self.stock(Item::Oil) > 0 && self.wants_lamp() && self.settlers.iter().any(ready)
    }

    /// Давить масло и делать лампу.
    pub(crate) fn weigh_oil(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Press | Goal::Lamp) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || self.is_high() || !s.holds(Truth::FatBurns) {
            return;
        }
        let rock = self.nearest_rock(s.pos).is_some();
        let alone = |goal| self.others_after(i, |g| g == goal) == 0.0;
        let pressed = s.holds(Truth::Press);
        let hungry = self.lamps.iter().any(|l| l.oil && l.fuel < 0.8 * l.capacity());
        let dry = self.stock(Item::Lamp) > 0 && !self.has_oil();
        let wanted = !pressed || self.wants_lamp() || hungry || dry;
        if wanted
            && alone(Goal::Press)
            && self.stock(Item::Oil) < RESERVE
            && self.can_arm(s, Tool::Stone, rock)
            && self.fat_fruit(s).is_some()
        {
            // Когда масла нет, а оно ждёт своего дела, давить — уже работа, а не забава.
            let needed = self.stock(Item::Oil) == 0 && (self.wants_lamp() || hungry || dry);
            let eager = match pressed {
                true if needed => Some(0.55),
                true => Some(0.36),
                false => s.leisure(self.tick),
            };
            options.extend(eager.map(|e| (Goal::Press, e)));
        }
        let parts = self.has_wick(s, rock) && self.stock(Item::Oil) > 0 && self.stock(CLAY) > 0;
        if pressed && parts && self.wants_lamp() && alone(Goal::Lamp) && self.makes(s, Craft::Lampwork) {
            // Кто знает, как надо, или перебрал всё негодное, тот уже не пробует, а работает.
            let eager = match s.worked_out(Craft::Lampwork) {
                true => Some(0.55),
                false if s.holds(Truth::Lamp) => Some(0.42),
                false => self.urge(s, Craft::Lampwork),
            };
            options.extend(eager.map(|e| (Goal::Lamp, e)));
        }
    }

    /// Плоды под камнем становятся маслом.
    pub(crate) fn press(&mut self, i: usize, fruit: Fruit, n: u32) -> bool {
        let item = Item::Fruit(fruit);
        let Some(left) = self.settlers[i].carried(item).checked_sub(n) else { return false };
        self.settlers[i].carry = (left > 0).then_some((item, left));
        *self.stock_mut(Item::Oil) += YIELD;
        self.stats.pressed += 1;
        self.witness(i, Truth::Press);
        true
    }

    /// Плошка, масло и фитиль становятся лампой.
    pub(crate) fn make_lamp(&mut self, i: usize) -> bool {
        if self.settlers[i].carried(CLAY) == 0 || !self.settlers[i].has_rope || self.stock(Item::Oil) == 0 {
            return false;
        }
        self.spend_cubes(i, crate::Matter::Clay, 1);
        self.settlers[i].has_rope = false;
        *self.stock_mut(Item::Oil) -= 1;
        let choices = [Aspect::Wick, Aspect::Bowl].map(|a| self.hunch_at(i, a));
        if !self.outcome(i, Craft::Lampwork, &choices) {
            // Из плоской плошки масло растеклось, из прочих остаток сливают. До плошки доходит, если фитиль верный.
            if choices != [0, FLAT] {
                self.decant(OIL_FIRE * (1.0 - self.law(crate::odds::Law::FlopOil)));
            }
            return false;
        }
        // Вышло: масло можно слить, пока лампа не понадобится.
        *self.stock_mut(Item::Oil) += 1;
        *self.stock_mut(Item::Lamp) += 1;
        self.stats.lamps += 1;
        let name = self.settlers[i].name;
        self.log(format!("{name}: лампа готова, гореть будет долго"));
        self.witness(i, Truth::Lamp);
        true
    }

    /// Увидеть, как вспыхивает жир.
    pub(crate) fn flare(&mut self, i: usize) {
        self.settlers[i].speech = Some(("Жир вспыхнул!", self.tick + 40));
        self.witness(i, Truth::FatBurns);
    }

    /// Из горшка с жирным иногда капает в огонь.
    pub(crate) fn drip(&mut self, i: usize, kind: Kind) {
        // Капает, может, и всякий раз, но заметят тем вернее, чем чаще варили жирное.
        let odds = self.odds(crate::odds::Chance::Drip);
        if self.savour(Food::stewed(kind)).oily
            && !self.settlers[i].holds(Truth::FatBurns)
            && self.dawns(i, crate::odds::Glimpse::Truth(Truth::FatBurns), odds)
        {
            self.flare(i);
        }
    }

    /// Куда люди сами поставили бы лампу: где есть дело, а света мало.
    pub(crate) fn lamp_spot(&self, s: &Settler) -> Option<Hex> {
        if self.lamps.iter().filter(|l| l.oil).count() >= OWN_LAMPS {
            return None;
        }
        let dim = |h: Hex| self.lamps.iter().chain(&self.spurned).all(|l| l.pos.distance(h) >= APART);
        let score = |h: Hex| self.worth(h);
        let spots = self.reachable(s.pos, false).into_keys().filter(|&h| dim(h) && self.vacant(h));
        spots.map(|h| (score(h), h.q, h.r)).filter(|x| x.0 >= 2).max().map(|(_, q, r)| Hex::new(q, r))
    }

    /// Сколько дела вокруг: поля, вещи, жилы, лес.
    pub(crate) fn worth(&self, h: Hex) -> u32 {
        let use_of = |h: Hex| {
            let Some(tile) = self.tiles.get(&h) else { return 0 };
            let rich = tile.vein.is_some() || tile.logs > 0 || tile.terrain == crate::Terrain::Bamboo;
            2 * tile.sown as u32
                + 2 * self.furniture_at(h).is_some() as u32
                + rich as u32
                + (tile.crop.is_some() || tile.terrain == crate::Terrain::Tree) as u32
        };
        self.tiles.keys().filter(|t| t.distance(h) <= 3).map(|&t| use_of(t)).sum()
    }

    /// Кто понял, что брошенная земля кормит тьму, при нехватке масла не размазывает его по всем
    /// лампам, а решает: свет держат там, где больше дела, остальное отдают. Решённое держится, пока
    /// жив хоть один понявший: сон его не отменяет, плод на масло тоже — только само масло с запасом.
    pub(crate) fn choose_land(&mut self) {
        if !self.tick.is_multiple_of(CHOOSE_TICKS) {
            return;
        }
        if !self.settlers.iter().any(|s| s.holds(Truth::DarkFeeds)) {
            return self.forsaken.clear();
        }
        let Some(speaker) = self.settlers.iter().position(|s| s.holds(Truth::DarkFeeds) && !s.asleep()) else {
            return;
        };
        let carried: u32 = self.settlers.iter().map(|s| s.carried(Item::Oil)).sum();
        let mut budget = (self.stock(Item::Oil) + carried) as f32 * OIL_FIRE + self.yard.dregs;
        let pressable = self.settlers.iter().any(|s| s.holds(Truth::Press) && self.fat_fruit(s).is_some());
        let was_given = |l: &crate::Lamp| self.forsaken.contains(&l.pos);
        let mut lamps: Vec<_> = self.lamps.iter().filter(|l| l.oil && !l.is_fire()).collect();
        lamps.sort_by_key(|l| {
            (was_given(l), std::cmp::Reverse(self.worth(l.pos)), self.to_fire(l.pos), l.pos.q, l.pos.r)
        });
        let mut given = Vec::new();
        for (k, lamp) in lamps.iter().enumerate() {
            let miss = lamp.capacity() - lamp.fuel;
            let keep = match was_given(lamp) {
                true => budget >= TAKE_BACK + if k == 0 { 0.0 } else { miss },
                false => pressable || miss <= budget || (k == 0 && budget > 0.0),
            };
            if keep {
                budget = (budget - miss).max(0.0);
            } else {
                given.push(lamp.pos);
            }
        }
        let fresh = given.iter().any(|h| !self.forsaken.contains(h));
        self.forsaken = given;
        if fresh {
            self.settlers[speaker].speech = Some(("Масла на всех не хватит", self.tick + 40));
            let name = self.settlers[speaker].name;
            self.log(format!(
                "{name}: масла на все лампы не хватит — держим свет там, где больше дела, остальное отдаём"
            ));
        }
    }

    /// Отдают — значит не заправляют, а догорающую лампу забирают, пока земля под ней помнится:
    /// тьме лучше не оставлять ничего, что на ней стояло.
    pub(crate) fn weigh_unmount(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Unmount(hex) = s.goal {
            return options.push((Goal::Unmount(hex), 0.8));
        }
        let able = s.holds(Truth::DarkFeeds) && s.carry.is_none() && !s.heedless() && !self.is_high();
        if !able || !s.holds(Truth::Burns(crate::lore::Fuel::Wood)) {
            return;
        }
        let dying = |l: &&crate::Lamp| l.fuel <= UNMOUNT_LEFT * l.capacity();
        let lamps = self.lamps.iter().filter(|l| self.forsaken.contains(&l.pos)).filter(dying);
        let free = lamps.filter(|l| !self.claimed(i, l.pos)).min_by_key(|l| l.pos.distance(s.pos));
        options.extend(free.map(|l| (Goal::Unmount(l.pos), 0.5)));
    }
}
