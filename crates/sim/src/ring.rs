//! Лишай: единственная зараза в мире, и каждый её шаг виден.
//!
//! Гниль заросла плесенью, роюн рылся в ней раз за разом, и у него появились проплешины с красным краем.
//! Кто трогал плешивого — чесал, кормил с ладони, был им сбит с ног, — у того копится шанс, что на руке проступит
//! красное кольцо. Ополоснул руку — накопленное смыло. Кольцо чешется, мешает работать и спать, но не убивает
//! и проходит само, в сухости и чистоте быстрее. От человека к человеку оно не переходит.
//!
//! Сперва замечают, что зачесалось после плешивого, и его больше не трогают. Потом понимают, что плешивеет он
//! от гнилого, и уносят гниль подальше, а самого угощают только хорошим. Без плесени он со временем обрастает.

use crate::fruit::State;
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::rooter::{Rooter, SIGHT};
use crate::society::IN_SIGHT;
use crate::tale::Outcome;
use crate::{Goal, Hex, Settler, World, noise};

/// Как часто бросают кубик: не проступило ли кольцо.
const CHECK: u64 = 50;
/// Сколько плесени на гнилом плоде из угощения: в куче, пока она лежит, бывает и больше.
const ON_BAIT: f32 = 0.4;
/// Каким лишай у зверя начинается и сколько прибавляет новая плесень.
const BALD: f32 = 0.5;
const BALDER: f32 = 0.3;
/// Накопленное сходит во столько раз медленнее, чем отрастает шерсть.
const LINGERS: f32 = 3.0;
/// С этого проплешины видно.
const PATCHY: f32 = 0.08;
/// Насколько близкое касание: весь бок под рукой, губы на ладони, удар рылом.
pub(crate) const STROKED: f32 = 1.0;
pub(crate) const FROM_PALM: f32 = 0.5;
pub(crate) const KNOCKED: f32 = 0.6;
/// За сколько тиков само отпускает одно полное касание.
const EASES: f32 = 7_000.0;
/// Какая доля накопленного остаётся на вымытой руке и какую смывает один глоток с ладони.
const WASHED: f32 = 0.1;
const SPLASH: f32 = 0.10;
/// С такого касания знающий идёт мыть руку.
const UNEASY: f32 = 0.15;
/// Каким кольцо проступает, из 100, и с какого его видно.
const ONSET: f32 = 40.0;
pub const ITCH: f32 = 8.0;
/// Насколько медленнее проходит в сырости и на грязной руке и с какой сырости это считается.
const DAMP: f32 = 0.5;
const SOGGY: f32 = 20.0;
/// Какую долю сна и сноровки отнимает кольцо при полной силе.
const WAKEFUL: f32 = 0.4;
const CLUMSY: f32 = 0.5;
const FEELING_TICKS: u64 = 200;

impl Rooter {
    /// Насколько он облез: 0 — шерсть цела, 1 — весь в проплешинах.
    pub fn bald(&self) -> f32 {
        if self.mange >= PATCHY { self.mange } else { 0.0 }
    }

    pub fn patchy(&self) -> bool {
        self.bald() > 0.0
    }
}

impl Settler {
    /// Видно ли кольцо на руке.
    pub fn ringed(&self) -> bool {
        self.ring >= ITCH
    }

    /// Какая доля сна остаётся тому, у кого рука чешется, и во сколько раз дольше он возится.
    pub(crate) fn itch_rest(&self) -> f32 {
        1.0 - WAKEFUL * self.ring / 100.0
    }

    pub(crate) fn itch_slows(&self) -> f32 {
        CLUMSY * self.ring / 100.0
    }

    /// Вымыл руки нарочно: почти всё, что на них было, ушло.
    pub(crate) fn scrub_itch(&mut self) {
        self.ring_dose *= WASHED;
    }

    /// Пьёт с ладони, и вода понемногу уносит своё.
    pub(crate) fn splash_itch(&mut self) {
        self.ring_dose *= 1.0 - SPLASH;
    }

    /// Знает, что от плешивого чешется, а сам его только что трогал.
    pub(crate) fn dreads_itch(&self) -> bool {
        self.ring_dose >= UNEASY && self.ring <= 0.0 && self.holds(Truth::BaldItches)
    }

    /// Трогать ли этого зверя.
    pub(crate) fn would_touch(&self, r: &Rooter) -> bool {
        !(r.patchy() && self.holds(Truth::BaldItches))
    }
}

impl World {
    // --- зверь ---

    /// Роюн порылся в заплесневелом: `mould` — насколько оно заросло. Чем больше плесени, тем вернее лишай.
    pub(crate) fn breathe_mould(&mut self, k: usize, mould: f32) {
        let (odds, dose) = (self.odds(Chance::Mange), self.law(Law::MangeDose));
        let (seed, now) = (self.seed ^ 857, self.tick as i64);
        let r = &mut self.fauna.rooters.all[k];
        r.mould += mould;
        if r.mange > 0.0 {
            r.mange = (r.mange + BALDER * mould).min(1.0);
        } else if noise::hash01(seed, now, r.id as i64, 0) < odds * (r.mould / dose).powi(2) {
            (r.mange, r.mould) = (BALD, 0.0);
            self.stats.manged += 1;
            let who = if self.rooter_named() { "роюна" } else { "зверя" };
            self.log(format!("У {who} проплешины на боку"));
        }
        let r = &self.fauna.rooters.all[k];
        if r.patchy() {
            let at = r.pos;
            let line = "Весь в плеши, а всё в гнили роется!";
            self.guess_from_rooter(at, Truth::RotBalds, Chance::MangeLink, line);
        }
    }

    /// Сколько плесени на угощении.
    pub(crate) fn bait_mould(&self, pos: Hex) -> f32 {
        let rotten = self.baits().iter().any(|b| b.pos == pos && b.fruit.state == State::Rotten);
        if rotten { ON_BAIT } else { 0.0 }
    }

    /// Без плесени он понемногу обрастает.
    pub(crate) fn regrow_coats(&mut self) {
        let by = 1.0 / self.law(Law::CoatRegrows);
        for r in &mut self.fauna.rooters.all {
            (r.mange, r.mould) = ((r.mange - by).max(0.0), (r.mould - by / LINGERS).max(0.0));
        }
    }

    /// Плешь бросается в глаза: каждый замечает её один раз, пока зверь не обрастёт.
    /// Кто знает, что он ходит на гнилое, может сразу понять и отчего он облез.
    pub(crate) fn notice_bald(&mut self) {
        if !self.tick.is_multiple_of(10) {
            return;
        }
        for k in 0..self.rooters().len() {
            let (at, bald) = (self.rooters()[k].pos, self.rooters()[k].patchy());
            if !bald {
                self.fauna.rooters.all[k].pitied.clear();
                continue;
            }
            for i in self.beast_watchers(at, |_| SIGHT) {
                let id = self.settlers[i].id;
                if self.rooters()[k].pitied.contains(&id) || self.settlers[i].speech.is_some() {
                    continue;
                }
                self.fauna.rooters.all[k].pitied.push(id);
                self.settlers[i].speech = Some(("Гляди, облез весь! Бок красный", self.tick + 50));
                let s = &self.settlers[i];
                let ripe = s.holds(Truth::RooterRot) && s.lacks(Truth::RotBalds);
                if ripe && self.dawns(i, Glimpse::Truth(Truth::RotBalds), self.odds(Chance::MangeLink)) {
                    self.discover(i, Truth::RotBalds, "глядя на зверя");
                    self.settlers[i].speech = Some(("Облез весь… Это он от гнилого!", self.tick + 50));
                }
            }
        }
    }

    // --- человек ---

    /// Тронул зверя. От здорового ничего не бывает, а от плешивого копится.
    pub(crate) fn touch_rooter(&mut self, k: usize, i: usize, close: f32) {
        let bald = self.rooters()[k].bald();
        if bald <= 0.0 {
            return;
        }
        let s = &mut self.settlers[i];
        if s.ring > 0.0 {
            s.ring = (s.ring + 0.25 * ONSET * close * bald).min(100.0);
        } else {
            s.ring_dose += close * bald;
        }
        self.stats.bald_touched += 1;
    }

    /// Рука за тик: от накопленного может проступить кольцо, а проступившее понемногу проходит.
    pub(crate) fn itch(&mut self, i: usize) {
        let (tick, dose, passes) = (self.tick, self.law(Law::RingDose), self.law(Law::RingPasses));
        let odds = self.odds(Chance::Ring);
        let s = &mut self.settlers[i];
        if s.ring <= 0.0 {
            if s.ring_dose <= 0.0 {
                return;
            }
            let odds = odds * (s.ring_dose / dose).powi(2);
            s.ring_dose = (s.ring_dose - 1.0 / EASES).max(0.0);
            if tick.is_multiple_of(CHECK) && noise::hash01(self.seed ^ 859, tick as i64, s.id as i64, 0) < odds {
                self.break_out(i);
            }
            return;
        }
        let care = if s.wet > SOGGY || s.stain.is_some() { DAMP } else { 1.0 };
        let eases = self.eases(i, crate::Ail::Ring);
        let s = &mut self.settlers[i];
        s.ring = (s.ring - care * eases * ONSET / passes).max(0.0);
        if s.ringed() {
            s.feel(("рука чешется", -4.0), tick + FEELING_TICKS);
            if !s.asleep() && s.speech.is_none() && (tick + 73 * s.id as u64).is_multiple_of(900) {
                s.speech = Some(("Чешется и чешется…", tick + 40));
            }
        }
        if s.ring <= 0.0 {
            s.ring_dose = 0.0;
            let name = s.name;
            self.log(format!("{name}: кольцо на руке сошло"));
        }
    }

    /// Кольцо проступило. Вспомнит ли человек, кого трогал, решает бросок, а с каждым разом это вернее.
    pub(crate) fn break_out(&mut self, i: usize) {
        let now = self.tick;
        let s = &mut self.settlers[i];
        (s.ring, s.ring_dose) = (ONSET, 0.0);
        s.speech = Some(("Кольцо какое-то на руке… Чешется!", now + 50));
        let name = s.name;
        self.stats.rings += 1;
        self.log(format!("{name}: на руке красное кольцо"));
        self.live_through(i, Outcome::Itch);
        let news = self.settlers[i].lacks(Truth::BaldItches);
        if news && self.dawns(i, Glimpse::Truth(Truth::BaldItches), self.odds(Chance::RingLink)) {
            self.discover(i, Truth::BaldItches, "догадка");
            self.settlers[i].speech = Some(("Это от того плешивого! Не надо было трогать", now + 60));
        }
    }

    /// Кто знает, чем это кончается, после плешивого моет руки в любой воде поблизости.
    pub(crate) fn weigh_scrub(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if s.dreads_itch()
            && s.carry.is_none()
            && let Some((hex, _)) = self.water_for(s)
        {
            options.push((Goal::Wash(Some(hex)), 0.6));
        }
    }

    /// Видел ли этот человек, как тот возится с плешивым: предостеречь успевает только знающий и только рядом.
    pub(crate) fn warn_of_bald(&mut self, k: usize, j: usize) -> bool {
        let r = &self.rooters()[k];
        if !r.patchy() || self.settlers[j].holds(Truth::BaldItches) {
            return false;
        }
        let (at, me) = (r.pos, self.settlers[j].id);
        let knows = |&i: &usize| self.settlers[i].id != me && self.settlers[i].holds(Truth::BaldItches);
        let Some(i) = self.beast_watchers(at, |_| IN_SIGHT).into_iter().find(knows) else { return false };
        self.settlers[i].speech = Some(("Не трогай, он плешивый! Зачешется", self.tick + 50));
        self.teach_truth(i, j, Truth::BaldItches);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruit::{Fruit, Size};
    use crate::lore::Source;
    use crate::rooter::Temper;
    use crate::rooter::tests::{HOME, pass, yard};
    use crate::{Action, Ail, Item, Kind, Terrain, Tile};

    /// Двор с совсем плешивым зверем, который даётся этому человеку.
    fn bald_yard() -> World {
        let mut world = yard();
        let id = world.settlers[0].id;
        world.fauna.rooters.meet(id);
        world.settlers[0].pos = HOME.neighbors()[0];
        let r = &mut world.fauna.rooters.all[0];
        r.warm(id, 0.9);
        r.mange = 1.0;
        r.rouse();
        world
    }

    fn itches(world: &mut World, ticks: u32) -> bool {
        for _ in 0..ticks {
            world.tick += 1;
            world.itch(0);
            if world.settlers[0].ringed() {
                return true;
            }
        }
        false
    }

    #[test]
    fn mould_makes_it_bald_and_clean_food_lets_the_coat_grow_back() {
        let mut world = yard();
        world.breathe_mould(0, 0.0);
        assert!(!world.rooters()[0].patchy(), "без плесени не плешивеют");
        let mut times = 0;
        while !world.rooters()[0].patchy() {
            world.tick += 300;
            world.breathe_mould(0, 1.0);
            times += 1;
            assert!(times < 40);
        }
        assert_eq!(world.stats.manged, 1);
        let was = world.rooters()[0].bald();
        world.breathe_mould(0, 1.0);
        assert!(world.rooters()[0].bald() > was, "от новой плесени хуже");
        for _ in 0..Law::CoatRegrows.range().1 as u32 {
            world.regrow_coats();
        }
        assert!(!world.rooters()[0].patchy());
    }

    #[test]
    fn a_heap_it_roots_in_carries_mould_only_once_it_has_grown() {
        let mut fresh = yard();
        fresh.breathe_mould(0, 0.2);
        let mut old = yard();
        old.breathe_mould(0, 0.9);
        assert!(fresh.rooters()[0].mould < old.rooters()[0].mould || old.rooters()[0].patchy());
        let bait = |state| {
            let mut world = yard();
            let fruit = Fruit { kind: Kind::all().next().unwrap(), size: Size::Plain, state };
            world.settlers[0].carry = Some((Item::Fruit(fruit), 1));
            assert!(world.lay_bait(0, HOME.neighbors()[1]));
            world.bait_mould(HOME.neighbors()[1])
        };
        assert!(bait(State::Fresh) == 0.0 && bait(State::Rotten) > 0.0);
    }

    #[test]
    fn only_a_bald_one_gives_the_ring_and_washing_saves_from_it() {
        let mut world = bald_yard();
        world.fauna.rooters.all[0].mange = 0.0;
        world.touch_rooter(0, 0, STROKED);
        assert_eq!(world.settlers[0].ring_dose, 0.0, "от здорового ничего");
        world.fauna.rooters.all[0].mange = 1.0;
        let rings = |washes: bool| {
            (0..60)
                .filter(|&k| {
                    let mut w = bald_yard();
                    w.tick += 1_000 * k;
                    w.touch_rooter(0, 0, STROKED);
                    if washes {
                        w.settlers[0].scrub_itch();
                    }
                    itches(&mut w, 7_000)
                })
                .count()
        };
        let (dirty, clean) = (rings(false), rings(true));
        assert!(dirty > 10 && dirty > 5 * clean, "{dirty} {clean}");
    }

    #[test]
    fn the_ring_hinders_passes_by_itself_and_never_weakens() {
        let mut world = bald_yard();
        world.break_out(0);
        let s = &world.settlers[0];
        assert!(s.ringed() && !s.ailing() && s.itch_rest() < 1.0 && s.itch_slows() > 0.0);
        assert!(s.tales.iter().any(|t| t.what == Outcome::Itch));
        let lasts = |wet: f32| {
            let mut w = bald_yard();
            w.break_out(0);
            let mut n = 0;
            while w.settlers[0].ring > 0.0 {
                w.settlers[0].wet = wet;
                w.tick += 1;
                w.itch(0);
                n += 1;
            }
            n
        };
        let (dry, wet) = (lasts(0.0), lasts(60.0));
        assert!(wet > dry + dry / 2, "{dry} {wet}");
        assert!(dry as f32 <= Law::RingPasses.range().1 + 2.0);
    }

    #[test]
    fn its_herb_shortens_the_itch() {
        let mut world = bald_yard();
        world.break_out(0);
        let plain = world.eases(0, Ail::Ring);
        let (herb, id) = (world.healing(Ail::Ring), world.settlers[0].id);
        world.settlers[0].carry = Some((Item::Herb(herb), 1));
        let (remedy, mut work) = (crate::Remedy::Herb(herb), 0);
        while world.administer(0, id, Ail::Ring, remedy, &mut work) == Some(false) {}
        assert!(world.eases(0, Ail::Ring) > plain);
    }

    #[test]
    fn who_has_learnt_leaves_it_alone_warns_others_and_washes() {
        let mut world = bald_yard();
        let id = world.rooters()[0].id;
        let offers = |w: &World| {
            let mut options = vec![];
            w.weigh_rooter(0, &mut options);
            options.iter().any(|o| o.0 == Goal::Scratch(id))
        };
        assert!(offers(&world));
        world.spawn(HOME.neighbors()[1]);
        let at = HOME.neighbors()[1];
        (world.settlers[1].pos, world.settlers[1].torch) = (at, 0);
        world.settlers[1].realize(Truth::BaldItches, Source::Seen);
        assert!(matches!(world.perform(0, Action::Scratch(id), &mut 0), crate::act::Progress::Failed));
        assert!(world.settlers[0].holds(Truth::BaldItches) && !offers(&world));

        let pool = HOME.neighbors()[2];
        let water = Tile { terrain: Terrain::Water, ..world.tiles[&pool].clone() };
        world.tiles.insert(pool, water);
        world.settlers[0].ring_dose = 0.6;
        let mut options = vec![];
        world.weigh_scrub(0, &mut options);
        assert!(matches!(options[..], [(Goal::Wash(Some(_)), _)]), "{options:?}");
        assert!(world.wash(0, Some(pool)) && !world.settlers[0].dreads_itch());
        assert_eq!(world.stats.scrubbed, 1);
    }

    #[test]
    fn they_link_baldness_with_rot_and_stop_feeding_it_rot() {
        let mut world = bald_yard();
        for _ in 0..80 {
            world.fauna.rooters.all[0].temper = Temper::Calm;
            world.breathe_mould(0, 0.5);
            world.tick += 10;
            world.settlers[0].speech = None;
        }
        assert!(world.settlers[0].holds(Truth::RotBalds));
        let rotten = Fruit { kind: Kind::all().next().unwrap(), size: Size::Plain, state: State::Rotten };
        *world.stock_mut(Item::Fruit(rotten)) = 10;
        assert!(world.bait_for(&world.settlers[0]).is_none());
    }

    #[test]
    fn each_notices_the_bald_spots_once() {
        let mut world = bald_yard();
        world.settlers[0].speech = None;
        pass(&mut world, 12);
        assert_eq!(world.rooters()[0].pitied, [world.settlers[0].id]);
    }
}
