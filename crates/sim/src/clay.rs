//! Глина: у воды мнётся, у огня сохнет, в огне твердеет. Сырая в огне трескается.
//! Горшок над костром один на всех. Вечного горшка нет, и по трещинам видно, сколько ему осталось.

use crate::craft::Craft;
use crate::settler::Trait;
use crate::{Goal, Hex, Item, Settler, Thing, Tool, Truth, World, noise};

/// Столько глины уходит на горшок.
pub(crate) const POT_CLAY: u32 = 3;
/// Сколько тиков у костра лежат черепки.
const SHARD_TICKS: u64 = 1_800;

/// Закон глины этого мира. Бросается один раз, когда мир рождается.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Earth {
    /// За сколько тиков сохнет вылепленное.
    drying: u32,
    /// Сколько варок выдерживает горшок.
    strength: u32,
}

impl Earth {
    pub(crate) fn new(seed: u64) -> Earth {
        let roll = |k, min: f32, max: f32| (min + (max - min) * noise::hash01(seed ^ 271, k, 0, 0)) as u32;
        Earth { drying: roll(0, 500.0, 1_500.0), strength: roll(1, 12.0, 36.0) }
    }
}

/// Что из глины есть у костра.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ware {
    /// Вылепленный горшок: сколько тиков он уже сохнет.
    raw: Option<u32>,
    /// Готовый горшок: сколько раз в нём варили.
    crock: Option<u32>,
    shards_until: u64,
}

impl World {
    /// Сохнущий горшок: 0 — только вылеплен, 1 — сухой.
    pub fn drying(&self) -> Option<f32> {
        self.ware.raw.map(|t| (t as f32 / self.earth.drying as f32).min(1.0))
    }

    /// Готовый горшок: 0 — новый, к 1 вот-вот треснет.
    pub fn crock(&self) -> Option<f32> {
        self.ware.crock.map(|n| n as f32 / self.earth.strength as f32)
    }

    pub fn shards(&self) -> bool {
        self.tick < self.ware.shards_until
    }

    pub(crate) fn dry(&mut self) {
        if let Some(t) = &mut self.ware.raw {
            *t += 1;
        }
    }

    /// Глина в руках становится сырым горшком.
    pub(crate) fn mould(&mut self, i: usize) -> bool {
        let left = self.settlers[i].carried(Item::Clay).checked_sub(POT_CLAY);
        let Some(left) = left.filter(|_| self.ware.raw.is_none()) else {
            return false;
        };
        self.settlers[i].carry = (left > 0).then_some((Item::Clay, left));
        self.ware.raw = Some(0);
        true
    }

    /// Вылепленное ставят в огонь. Выйдет горшок или черепки, решает то, высохла ли глина.
    pub(crate) fn fire_clay(&mut self, i: usize) -> bool {
        let Some(dryness) = self.drying() else {
            return false;
        };
        self.ware.raw = None;
        let name = self.settlers[i].name;
        if dryness < 1.0 {
            self.witness(i, Truth::WetCracks);
            self.ware.shards_until = self.tick + SHARD_TICKS;
            self.stats.cracked += 1;
            self.settlers[i].speech = Some(("Треснул!", self.tick + 40));
            self.log(format!("{name}: сырой горшок треснул в огне"));
        } else if !self.attempt(i, Craft::Pottery) {
            self.ware.shards_until = self.tick + SHARD_TICKS;
            self.stats.cracked += 1;
        } else {
            self.witness(i, Truth::DryHardens);
            (self.ware.crock, self.ware.shards_until) = (Some(0), 0);
            self.stats.pots += 1;
            self.deed(i, crate::Deed::Haul, None);
            self.log(format!("{name}: горшок готов, теперь можно варить"));
        }
        true
    }

    /// Каждая варка старит горшок.
    pub(crate) fn wear_crock(&mut self) {
        let Some(uses) = &mut self.ware.crock else { return };
        *uses += 1;
        if *uses >= self.earth.strength {
            self.ware.crock = None;
            self.ware.shards_until = self.tick + SHARD_TICKS;
            self.log("Старый горшок раскололся".into());
        }
    }

    #[cfg(test)]
    pub(crate) fn give_crock(&mut self) {
        self.ware.crock = Some(0);
    }

    /// Нужна ли поселению глина.
    pub(crate) fn clay_need(&self) -> f32 {
        let enough = self.ware.crock.is_some() || self.ware.raw.is_some() || self.stock(Item::Clay) >= POT_CLAY;
        if enough { 0.0 } else { 0.45 }
    }

    /// Ждёт ли человек, пока горшок высохнет. Торопливый узнаёт про трещины на деле.
    fn patient(&self, s: &Settler) -> bool {
        s.holds(Truth::WetCracks) || s.holds(Truth::DryHardens) || s.is(Trait::Careful)
    }

    /// Лепить горшок и обжигать его.
    pub(crate) fn weigh_clay(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Mould | Goal::Harden) {
            return options.push((s.goal, 0.6));
        }
        let busy = self.settlers.iter().any(|o| o.id != s.id && matches!(o.goal, Goal::Mould | Goal::Harden));
        if busy || self.is_high() || !self.makes(s, Craft::Pottery) || s.carry.is_some_and(|c| c.0 != Item::Clay) {
            return;
        }
        // Кто не знает, что выйдет, берётся за это только из любопытства.
        let Some(eager) = (if s.holds(Truth::DryHardens) { Some(0.45) } else { self.urge(s, Craft::Pottery) }) else {
            return;
        };
        match self.drying() {
            Some(dryness) if dryness >= 1.0 || !self.patient(s) => {
                if self.lamps[0].fuel > 12.0 {
                    options.push((Goal::Harden, eager));
                }
            }
            Some(_) => {}
            None => {
                let clay = self.stock(Item::Clay).max(s.carried(Item::Clay)) >= POT_CLAY;
                let knows = s.holds(Truth::Yields(Tool::Hand, Thing::Clay));
                if clay && knows && self.ware.crock.is_none() {
                    options.push((Goal::Mould, eager));
                }
            }
        }
    }

    /// Стоит ли горшок в огне прямо сейчас.
    pub fn baking(&self) -> bool {
        let at_it = |s: &Settler| s.plan.front() == Some(&crate::Action::Harden) && s.work > 0;
        self.settlers.iter().any(|s| at_it(s) && s.pos.distance(Hex::ORIGIN) <= 1)
    }
}
