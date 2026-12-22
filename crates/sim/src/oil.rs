//! Масло и лампа. Палка сгорает быстро, и надолго оставить свет можно только в лампе.
//!
//! Путь к ней длинный: распробовать жирный плод, увидеть, как жир вспыхивает в огне, выдавить
//! его камнем, а потом научиться делать плошку и фитиль. Какие плоды жирные, решает мир.

use crate::clay::CLAY;
use crate::craft::Craft;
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

impl Settler {
    /// Знает ли человек, что этот плод жирный.
    pub(crate) fn knows_fat(&self, kind: Kind) -> bool {
        [false, true].into_iter().any(|stewed| self.belief(Food { kind, stewed }).is_some_and(|b| b.savour.oily))
    }
}

impl World {
    /// Жирный плод, который не жалко: без еды ради света не остаются.
    pub(crate) fn fat_fruit(&self, s: &Settler) -> Option<(Fruit, u32)> {
        if self.meals() < self.settlers.len() as f32 + 2.0 {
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
        (stored == 0 && !self.sites.is_empty()) || stored + borne + standing < HAND_LAMPS + OWN_LAMPS
    }

    /// Хватит ли масла, чтобы лампу стоило зажигать.
    fn has_oil(&self) -> bool {
        self.stock(Item::Oil) > 0 || self.dregs > OIL_FIRE / 2.0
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
        std::mem::take(&mut self.dregs)
    }

    /// Слить несгоревшее обратно. Остатки копятся, пока не наберётся мера.
    pub(crate) fn decant(&mut self, fire: f32) {
        self.dregs += fire;
        while self.dregs >= OIL_FIRE {
            self.dregs -= OIL_FIRE;
            *self.stock_mut(Item::Oil) += 1;
        }
    }

    /// Взять лампу в руку и зажечь.
    pub(crate) fn take_lamp(&mut self, i: usize) {
        *self.stock_mut(Item::Lamp) -= 1;
        let burn = self.fill_lamp() / OIL_BURN;
        (self.settlers[i].torch, self.settlers[i].lamp) = (burn.round() as u32, Some(0));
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
            if s.lamp.is_some() && s.torch == 0 && s.pos.distance(Hex::ORIGIN) <= 1 {
                self.stow_lamp(i);
            }
        }
    }

    /// Нужна ли глина на плошку.
    pub(crate) fn wants_bowl(&self) -> bool {
        self.wants_lamp() && self.settlers.iter().any(|s| s.holds(Truth::Press))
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
            let eager = if pressed { Some(0.36) } else { s.leisure(self.tick) };
            options.extend(eager.map(|e| (Goal::Press, e)));
        }
        let wick = s.has_rope || (s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.can_haft(s, rock));
        let parts = wick && self.stock(Item::Oil) > 0 && self.stock(CLAY) > 0;
        if pressed && parts && self.wants_lamp() && alone(Goal::Lamp) && self.makes(s, Craft::Lampwork) {
            let eager = if s.holds(Truth::Lamp) { Some(0.42) } else { self.urge(s, Craft::Lampwork) };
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
        if !self.attempt(i, Craft::Lampwork) {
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
        if self.savour(Food { kind, stewed: true }).oily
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
        let use_of = |h: Hex| {
            let Some(tile) = self.tiles.get(&h) else { return 0 };
            let rich = tile.vein.is_some() || tile.logs > 0 || tile.terrain == crate::Terrain::Bamboo;
            2 * tile.sown as u32
                + 2 * self.furniture_at(h).is_some() as u32
                + rich as u32
                + (tile.crop.is_some() || tile.terrain == crate::Terrain::Tree) as u32
        };
        let score = |h: Hex| {
            let near = self.tiles.keys().filter(|t| t.distance(h) <= 3);
            near.map(|&t| use_of(t)).sum::<u32>()
        };
        let spots = self.reachable(s.pos, false).into_keys().filter(|&h| dim(h) && self.vacant(h));
        spots.map(|h| (score(h), h.q, h.r)).filter(|x| x.0 >= 2).max().map(|(_, q, r)| Hex::new(q, r))
    }
}
