//! Глина: у воды мнётся, у огня сохнет, в огне твердеет. Сырая в огне трескается.
//! Горшок над костром один на всех. Вечного горшка нет, и по трещинам видно, сколько ему осталось.

use crate::craft::Craft;
use crate::settler::Trait;
use crate::soil::{LAYER, Matter, prevailing};
use crate::{Goal, Item, Settler, Thing, Tool, Truth, World};

/// Столько глины уходит на горшок.
pub(crate) const POT_CLAY: u32 = 3;
pub(crate) const CLAY: Item = Item::Cube(Matter::Clay);
/// Сколько тиков у костра лежат черепки.
const SHARD_TICKS: u64 = 1_800;

/// Готовый горшок.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Crock {
    /// Сколько раз в нём варили.
    uses: u32,
    /// Из какой он глины.
    pub(crate) grade: u8,
    /// Обожжён в печи: стенки блестят, и служит он дольше.
    pub(crate) glazed: bool,
    pub(crate) paint: Option<crate::Paint>,
}

/// Что из глины есть у костра.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ware {
    /// Вылепленный горшок: сколько тиков он уже сохнет и из какой глины.
    raw: Option<(u32, u8)>,
    crock: Option<Crock>,
    /// Второй горшок. Встанет на место первого, если тот расколется.
    spare: Option<Crock>,
    shards_until: u64,
}

impl World {
    /// Сохнущий горшок: 0 — только вылеплен, 1 — сухой.
    pub fn drying(&self) -> Option<f32> {
        self.yard.ware.raw.map(|(t, _)| (t as f32 / self.earth.drying as f32).min(1.0))
    }

    /// Готовый горшок: 0 — новый, к 1 вот-вот треснет.
    pub fn crock(&self) -> Option<f32> {
        self.yard.ware.crock.map(|c| c.uses as f32 / self.lasting(c) as f32)
    }

    /// Второй горшок: из какой он глины и блестит ли.
    pub fn second_crock(&self) -> Option<(u8, bool)> {
        self.yard.ware.spare.map(|c| (c.grade, c.glazed))
    }

    pub(crate) fn take_spare(&mut self) -> Option<Crock> {
        self.yard.ware.spare.take()
    }

    /// Освободившийся горшок идёт туда, где его не хватает.
    pub(crate) fn put_spare(&mut self, crock: Crock) {
        let place = if self.yard.ware.crock.is_none() { &mut self.yard.ware.crock } else { &mut self.yard.ware.spare };
        *place = Some(crock);
    }

    /// Сколько варок выдержит такой горшок.
    fn lasting(&self, crock: Crock) -> u32 {
        self.earth.strength(crock.grade) * if crock.glazed { 3 } else { 2 } / 2
    }

    /// Роспись на горшке у костра и на втором.
    pub fn pot_paint(&self) -> Option<crate::Paint> {
        self.yard.ware.crock.and_then(|c| c.paint)
    }

    pub fn second_paint(&self) -> Option<crate::Paint> {
        self.yard.ware.spare.and_then(|c| c.paint)
    }

    pub(crate) fn paint_pot(&mut self, paint: crate::Paint) -> bool {
        self.yard.ware.crock.as_mut().map(|c| c.paint = Some(paint)).is_some()
    }

    pub(crate) fn each_pot_paint(&mut self, act: impl Fn(&mut Option<crate::Paint>)) {
        let ware = &mut self.yard.ware;
        ware.crock.iter_mut().chain(&mut ware.spare).for_each(|c| act(&mut c.paint));
    }

    /// Блестит ли горшок: такой вышел из печи.
    pub fn glazed(&self) -> bool {
        self.yard.ware.crock.is_some_and(|c| c.glazed)
    }

    /// Сорт глины у сохнущего и у готового горшка.
    pub fn crock_grades(&self) -> [u8; 2] {
        [self.yard.ware.raw.map_or(0, |w| w.1), self.yard.ware.crock.map_or(0, |c| c.grade)]
    }

    /// Нет ни горшка, ни заготовки.
    pub(crate) fn potless(&self) -> bool {
        self.yard.ware.crock.is_none() && self.yard.ware.raw.is_none()
    }

    pub fn shards(&self) -> bool {
        self.tick < self.yard.ware.shards_until
    }

    pub(crate) fn dry(&mut self) {
        if let Some((t, _)) = &mut self.yard.ware.raw {
            *t += 1;
        }
    }

    /// Глина в руках становится сырым горшком.
    pub(crate) fn mould(&mut self, i: usize) -> bool {
        if self.settlers[i].carried(CLAY) < POT_CLAY || self.yard.ware.raw.is_some() {
            return false;
        }
        // Глину мешают любую: какой выйдет горшок, решает большинство.
        let clay = self.spend_cubes(i, Matter::Clay, POT_CLAY);
        self.yard.ware.raw = prevailing(&clay).map(|c| (0, c.grade));
        true
    }

    /// Вылепленное ставят в огонь. Выйдет горшок или черепки, решает то, высохла ли глина.
    pub(crate) fn fire_clay(&mut self, i: usize) -> bool {
        let Some(dryness) = self.drying() else {
            return false;
        };
        let glazed = self.furnace().is_some();
        if self.furnace().is_some_and(|k| !k.lit()) {
            return false;
        }
        self.notice_brick(i);
        let grade = self.yard.ware.raw.take().map_or(0, |raw| raw.1);
        let name = self.settlers[i].name;
        if dryness < 1.0 {
            self.witness(i, Truth::WetCracks);
            self.live_openly(i, crate::tale::Outcome::Crack);
            self.yard.ware.shards_until = self.tick + SHARD_TICKS;
            self.stats.cracked += 1;
            self.settlers[i].speech = Some(("Треснул!", self.tick + 40));
            self.log(format!("{name}: сырой горшок треснул в огне"));
        } else if !self.attempt(i, Craft::Pottery) {
            self.yard.ware.shards_until = self.tick + SHARD_TICKS;
            self.stats.cracked += 1;
        } else {
            self.witness(i, Truth::DryHardens);
            let second = self.yard.ware.crock.is_some();
            self.put_spare(Crock { uses: 0, grade, glazed, paint: None });
            self.yard.ware.shards_until = 0;
            self.stats.pots += 1;
            self.deed(i, crate::Deed::Haul, None);
            let news = if second {
                "второй горшок готов"
            } else {
                "горшок готов, теперь можно варить"
            };
            self.log(format!("{name}: {news}"));
        }
        true
    }

    /// Каждая варка старит горшок.
    pub(crate) fn wear_crock(&mut self) {
        let Some(crock) = &mut self.yard.ware.crock else { return };
        crock.uses += 1;
        let crock = *crock;
        if crock.uses >= self.lasting(crock) {
            self.yard.ware.crock = self.yard.ware.spare.take();
            self.yard.ware.shards_until = self.tick + SHARD_TICKS;
            self.log("Старый горшок раскололся".into());
        }
    }

    /// Пережил ли горшок из тёмной глины срок, за который светлый раскололся бы.
    pub(crate) fn outlasted(&self) -> bool {
        self.yard.ware.crock.is_some_and(|c| c.grade == 2 && !c.glazed && c.uses > self.earth.strength(0))
    }

    #[cfg(test)]
    pub(crate) fn give_spare(&mut self) {
        self.yard.ware.spare = Some(Crock { uses: 0, grade: 1, glazed: false, paint: None });
    }

    #[cfg(test)]
    pub(crate) fn give_crock(&mut self) {
        self.yard.ware.crock = Some(Crock { uses: 0, grade: 1, glazed: false, paint: None });
    }

    /// Нужна ли поселению глина.
    pub(crate) fn clay_need(&self) -> f32 {
        let have = self.stock(CLAY);
        match () {
            _ if have >= LAYER => 0.0,
            // Масло уже есть, фитиль найдётся: за глиной идут не заодно, а по делу.
            _ if self.lacks_only_bowl() => 0.55,
            _ if self.potless() => 0.45,
            _ if self.wants_bricks() => 0.30,
            _ if have == 0 && self.wants_bowl() => 0.30,
            _ if have < POT_CLAY && self.wants_shell() && self.yard.ware.raw.is_none() => 0.28,
            _ => 0.0,
        }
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
        if busy || self.is_high() || !self.makes(s, Craft::Pottery) || s.carry.is_some_and(|c| c.0 != CLAY) {
            return;
        }
        // Высохший горшок стоит перед глазами: начатое доводят до конца, не дожидаясь досуга.
        if self.drying().is_some_and(|dryness| dryness >= 1.0) {
            return options.push((Goal::Harden, s.restless().max(0.45)));
        }
        // Кто не знает, что выйдет, берётся за это только из любопытства. Но в свободную минуту другим затеям
        // глина не уступает: без горшка едят одно сырое.
        let idea = || self.urge(s, Craft::Pottery).map(|u| u.max(s.restless()));
        let Some(eager) = (if s.holds(Truth::DryHardens) { Some(0.45) } else { idea() }) else {
            return;
        };
        match self.drying() {
            Some(_) if !self.patient(s) => options.push((Goal::Harden, eager)),
            Some(_) => {}
            None => {
                let clay = self.stock(CLAY).max(s.carried(CLAY)) >= POT_CLAY;
                let knows = s.holds(Truth::Yields(Tool::Hand, Thing::Clay));
                if clay && knows && (self.yard.ware.crock.is_none() || self.wants_shell()) {
                    options.push((Goal::Mould, eager));
                }
            }
        }
    }

    /// Стоит ли горшок в огне прямо сейчас.
    pub fn baking(&self) -> bool {
        let at_it = |s: &Settler| s.plan.front() == Some(&crate::Action::Harden) && s.work > 0;
        self.settlers.iter().any(|s| at_it(s) && s.pos.distance(self.forge_place()) <= 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hex;

    #[test]
    fn a_dry_pot_does_not_wait_for_leisure_and_a_wet_one_does() {
        let mut world = World::new(7);
        world.settlers.truncate(1);
        let s = &mut world.settlers[0];
        s.truths.retain(|t| !matches!(t.0, Truth::DryHardens | Truth::WetCracks));
        s.knacks.clear();
        // До затей руки не доходят.
        (s.pos, s.carry, s.torch, s.idea_at) = (Hex::new(1, 0), None, 0, u64::MAX);
        let mut wish = |dried: u32| {
            world.yard.ware.raw = Some((dried, 0));
            let mut options = Vec::new();
            world.weigh_clay(0, &mut options);
            options.iter().any(|o| o.0 == Goal::Harden)
        };
        assert!(!wish(0), "сырой в огонь суют только из любопытства");
        assert!(wish(u32::MAX), "высохший стоит перед глазами");
    }
}
