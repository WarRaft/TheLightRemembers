//! Мокрая одежда. Мокнет то, что ушло под воду: на мелком лапти, глубже рубаха, ещё глубже плащ.
//! Мокрое греет хуже и само холодит, даже у огня. Сохнет там, где сухо и тепло, а снятое
//! и развешанное у костра — быстрее, чем на плечах.
//!
//! Насколько намокшая вещь теряет тепло, решает мир, но по материалу: трава и волокно почти
//! перестают греть, мех держит часть. Одинаковые вещи мокнут одинаково.

use crate::lore::Truth;
use crate::settler::{Garment, Wear};
use crate::{Goal, Hex, Item, Settler, World, noise};

/// С такой мокрости вещь хочется снять и просушить.
const SOGGY: f32 = 0.3;
/// Как сохнет вещь на человеке, за тик: у огня, на свету, во тьме.
const DRY_BY_FIRE: f32 = 1.0 / 900.0;
const DRY_IN_LIGHT: f32 = 1.0 / 3_000.0;
const DRY_IN_DARK: f32 = 1.0 / 12_000.0;
/// И на палке у горящего костра.
const DRY_ON_RACK: f32 = 1.0 / 300.0;
/// Сколько тиков снимают и развешивают.
pub(crate) const AIR_TICKS: u32 = 15;
/// Как сильно мокрое холодит: при мокрой с головы до ног одежде.
pub(crate) const CHILL: f32 = 0.12;
/// С какого холода, мёрзнув в мокром, догадываются, отчего.
const SHIVER: f32 = 35.0;

/// Вещь сушится на палке у костра. Хозяин заберёт её, когда высохнет.
#[derive(Clone, Debug)]
pub struct Airing {
    /// С какой стороны огня: палки общие с сушкой плодов.
    pub slot: u8,
    pub owner: u32,
    pub garment: Garment,
}

impl Wear {
    /// С какой глубины вещь уходит под воду. Шапку вброд не намочить.
    pub fn reach(self) -> u32 {
        match self {
            Wear::Boots => 1,
            Wear::Shirt => 3,
            Wear::Cloak => 4,
            Wear::Scarf => 5,
            Wear::Hat => u32::MAX,
        }
    }

    /// Какую часть тела вещь закрывает: настолько мокрая она и холодит.
    pub fn cover(self) -> f32 {
        match self {
            Wear::Shirt => 0.4,
            Wear::Cloak => 0.3,
            Wear::Boots => 0.2,
            Wear::Scarf | Wear::Hat => 0.05,
        }
    }
}

/// Насколько мокрая одежда на человеке, 0..1: мокрая с головы до ног — 1.
pub fn soggy(s: &Settler) -> f32 {
    s.garments.iter().map(|g| g.wet * g.kind.cover()).sum()
}

impl World {
    /// Какую долю тепла теряет намокшая вещь. Закон мира, свой у травы и у меха.
    pub fn soak(&self, kind: Wear) -> f32 {
        let (item, _) = kind.cost();
        let bell = |k: i64| noise::normal(self.seed ^ 541, k, 0, 0);
        match item {
            Item::Pelt => (0.45 + 0.10 * bell(1)).clamp(0.2, 0.7),
            _ => (0.85 + 0.06 * bell(0)).clamp(0.6, 0.98),
        }
    }

    /// Насколько греет одежда человека сейчас, с поправкой на мокрое.
    pub fn warmth(&self, s: &Settler) -> f32 {
        s.garments.iter().map(|g| g.kind.warmth() * (1.0 - self.soak(g.kind) * g.wet)).sum()
    }

    pub fn airing(&self) -> &[Airing] {
        &self.airing
    }

    /// Свободная палка у костра: плоды и одежда делят их поровну, кто первый.
    pub(crate) fn free_slot(&self) -> Option<u8> {
        let taken = |k: u8| self.racks.iter().any(|r| r.slot == k) || self.airing.iter().any(|a| a.slot == k);
        (0..crate::spoil::RACKS).find(|&k| !taken(k))
    }

    /// Вброд: мокнет то, что ушло под воду. Кто знает, разувается и несёт лапти в руке, если рука свободна.
    pub(crate) fn soak_through(&mut self, i: usize, depth: u32) {
        let s = &self.settlers[i];
        let barefoot = s.holds(Truth::Barefoot) && s.carry.is_none();
        let dry_boots = s.wears(Wear::Boots).is_some_and(|g| g.wet < SOGGY);
        let wise = s.holds(Truth::WetChills);
        let s = &mut self.settlers[i];
        for g in &mut s.garments {
            if depth >= g.kind.reach() && !(barefoot && g.kind == Wear::Boots) {
                g.wet = 1.0;
            }
        }
        if barefoot && dry_boots {
            self.stats.barefoot += 1;
            return;
        }
        // Кто знает, что мокрое холодит, на третий-четвёртый раз замечает: лапти можно было снять.
        let dawns = noise::hash01(self.seed ^ 547, self.tick as i64, s.id as i64, 0) < 0.3;
        if wise && dry_boots && s.wears(Wear::Boots).is_some() && !s.holds(Truth::Barefoot) && dawns {
            self.discover(i, Truth::Barefoot, "догадка");
        }
    }

    /// Мёрзнет в мокром — и понимает, отчего.
    pub(crate) fn shiver(&mut self, i: usize) {
        let s = &self.settlers[i];
        if !s.holds(Truth::WetChills) && !s.asleep() && s.chill >= SHIVER && soggy(s) >= SOGGY {
            self.discover(i, Truth::WetChills, "наблюдение");
            self.settlers[i].speech = Some(("Брр… всё мокрое", self.tick + 40));
        }
    }

    /// Как сохнет вещь на человеке за тик.
    pub(crate) fn drying_rate(safe: bool, by_fire: bool) -> f32 {
        match (safe, by_fire) {
            (true, true) => DRY_BY_FIRE,
            (true, false) => DRY_IN_LIGHT,
            (false, _) => DRY_IN_DARK,
        }
    }

    /// Кто знает, что мокрое холодит, снимает мокрую вещь и вешает у огня.
    pub(crate) fn weigh_air(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Air(wear) = s.goal {
            if s.wears(wear).is_some_and(|g| g.wet >= SOGGY) && self.free_slot().is_some() {
                options.push((s.goal, 0.3 + soggy(s)));
            }
            return;
        }
        if !s.holds(Truth::WetChills) || self.lamps[0].fuel <= 0.0 || self.free_slot().is_none() {
            return;
        }
        let wet = s.garments.iter().filter(|g| g.wet >= SOGGY && g.memory.is_none());
        if let Some(g) = wet.max_by(|a, b| (a.wet * a.kind.cover()).total_cmp(&(b.wet * b.kind.cover()))) {
            options.push((Goal::Air(g.kind), 0.3 + soggy(s)));
        }
    }

    /// Снять вещь и повесить на палку у огня.
    pub(crate) fn air(&mut self, i: usize, wear: Wear) -> bool {
        let (Some(slot), true) = (self.free_slot(), self.lamps[0].fuel > 0.0) else { return false };
        let s = &mut self.settlers[i];
        let Some(at) = s.garments.iter().position(|g| g.kind == wear && g.wet > 0.0) else { return false };
        let garment = s.garments.remove(at);
        let (owner, name) = (s.id, s.name);
        self.airing.push(Airing { slot, owner, garment });
        self.stats.aired += 1;
        self.log(format!("{name}: {} сохнет у огня", wear.label()));
        true
    }

    /// Вещи на палках сохнут, пока горит огонь. Высохшую хозяин забирает, проходя мимо.
    pub(crate) fn air_out(&mut self) {
        if self.lamps[0].fuel > 0.0 {
            for a in &mut self.airing {
                a.garment.wet = (a.garment.wet - DRY_ON_RACK).max(0.0);
            }
        }
        let mut k = 0;
        while k < self.airing.len() {
            let owner = self.airing[k].owner;
            let Some(i) = self.settlers.iter().position(|s| s.id == owner) else {
                // Хозяина нет: вещь остаётся ничьей и уходит в общий запас одежды.
                let a = self.airing.remove(k);
                self.wardrobe.push(Garment { wet: 0.0, ..a.garment });
                continue;
            };
            let s = &self.settlers[i];
            let near = s.pos.distance(Hex::ORIGIN) <= 1 && !s.asleep();
            let kind = self.airing[k].garment.kind;
            if self.airing[k].garment.wet > 0.0 || !near || s.wears(kind).is_some() {
                k += 1;
                continue;
            }
            let a = self.airing.remove(k);
            let s = &mut self.settlers[i];
            s.garments.push(a.garment);
            s.feel(("сухая одежда", 6.0), self.tick + 1_500);
        }
    }
}
