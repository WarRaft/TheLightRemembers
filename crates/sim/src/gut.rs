//! Живот — следствие того, что съел и выпил. Гнилая еда и стоячая вода копят шанс, что живот скрутит,
//! но может и обойтись, а понемногу накопленное отпускает само. Заболевают не сразу, поэтому причину
//! ещё надо вспомнить.
//!
//! Больному хочется пить, и если рядом одна лужа, он пьёт из неё же, а от этого только хуже.
//! Кто понял, откуда беда, ходит к чистой воде, а гнилое ест только на краю голодной смерти.
//! Кто заметил, что от похлёбки на той же воде живот не крутит, кипятит воду в горшке.
//! Сам живот не убивает: он отнимает силы, а губит только вместе с голодом или холодом (`care.rs`).

use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::{Aid, Cut, Goal, Hex, Item, Settler, Terrain, World, noise};

/// Как часто бросают кубик: не скрутило ли.
const CHECK: u64 = 50;
/// Как быстро отпускает накопленное, за тик.
const EASE: f32 = 0.02;
/// Сколько копится с порции гнилого и с каждого глотка стоячей воды.
const ROT: f32 = 32.0;
const SIP: f32 = 1.0;
/// Насколько хуже больному с каждого такого глотка.
const AGAIN: f32 = 0.4;
/// Насколько плохо с самого начала, из 100.
const ONSET: f32 = 40.0;
/// С этого держатся за живот, и это видно.
pub const GRIPE: f32 = 12.0;
/// Как проходит за тик: само и сколько прибавляет покой. Без воды — вдвое медленнее.
const MEND: f32 = 0.006;
const MEND_RESTING: f32 = 0.004;
const PARCHED: f32 = 60.0;
/// Насколько быстрее хочется пить больному, за тик.
const DRAINS: f32 = 0.03;
/// С какой жажды идут пить и выше чего она сама не растёт: плоды, роса и похлёбка не дают умереть.
const THIRSTY: f32 = 25.0;
const DAILY: f32 = 45.0;
/// Сколько жажды утоляет свежий плод и миска похлёбки.
const JUICE: f32 = 4.0;
const BROTH: f32 = 8.0;
/// Сколько кружек выходит из одного горшка и сколько утоляет одна.
const CUPS: u32 = 5;
const CUP: f32 = 40.0;
/// До какого голода гнилое не тронет тот, кто знает, что от него бывает.
pub(crate) const LAST_RESORT: f32 = 95.0;
const FEELING_TICKS: u64 = 200;

impl World {
    /// Стоячая ли здесь вода: выкопанная или в луже, у которой видны все берега.
    /// Если вода уходит туда, где ещё темно, о ней этого не скажешь.
    pub fn still(&self, hex: Hex) -> bool {
        let wet = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water);
        if !wet(&hex) {
            return false;
        }
        if self.tiles[&hex].dug {
            return true;
        }
        let most = self.law(Law::PoolStill) as usize;
        let (mut pool, mut k) = (vec![hex], 0);
        while let Some(&h) = pool.get(k) {
            k += 1;
            for n in h.neighbors() {
                if !self.tiles.contains_key(&n) {
                    return false;
                }
                if wet(&n) && !pool.contains(&n) {
                    pool.push(n);
                }
            }
            if pool.len() > most {
                return false;
            }
        }
        true
    }

    /// Сколько кружек кипячёной воды стоит у этого костра.
    pub fn boiled(&self) -> u32 {
        self.yard.boiled
    }

    /// Стоит ли в горшке вода.
    pub fn watered(&self) -> bool {
        self.yard.water
    }

    /// Жажда за тик: понемногу хочется пить всем, а больному животом — сильно.
    pub(crate) fn parch(&mut self, i: usize) {
        let daily = THIRSTY / self.law(Law::Parches);
        let s = &mut self.settlers[i];
        let sick = if s.gut > 0.0 { DRAINS * s.gut / 100.0 } else { 0.0 };
        // Сверх обычного жажда проходит сама, но очень нескоро.
        let by = if s.thirst < DAILY { daily } else { -0.02 };
        s.thirst = (s.thirst + by + sick).clamp(0.0, 100.0);
    }

    /// Съеденное утоляет и жажду. Кто опасается воды, замечает: от похлёбки живот не крутит.
    pub(crate) fn moisten(&mut self, i: usize, stewed: bool, power: f32) {
        let s = &mut self.settlers[i];
        s.thirst = (s.thirst - if stewed { BROTH } else { JUICE } * power).max(0.0);
        let wonders = stewed && s.gut <= 0.0 && s.holds(Truth::StillGripes) && !s.holds(Truth::BoiledSafe);
        if wonders && self.dawns(i, Glimpse::Truth(Truth::BoiledSafe), self.odds(Chance::StewHint)) {
            self.discover(i, Truth::BoiledSafe, "догадка");
            self.settlers[i].speech = Some(("Вода та же, а живот цел: она же кипела!", self.tick + 50));
        }
    }

    /// Проглотил гнилое.
    pub(crate) fn ate_rot(&mut self, i: usize, power: f32) {
        let s = &mut self.settlers[i];
        s.rot_dose += ROT * power;
        if s.gut > 0.0 {
            s.gut = (s.gut + 0.5 * ROT * power).min(100.0);
        }
    }

    /// Глоток из воды на этом гексе.
    pub(crate) fn sip_from(&mut self, i: usize, hex: Hex) {
        if !self.still(hex) {
            return;
        }
        let s = &mut self.settlers[i];
        s.pool_dose += SIP;
        if s.gut > 0.0 {
            s.gut = (s.gut + AGAIN).min(100.0);
        }
    }

    /// Живот за тик: от накопленного может скрутить, а больному со временем легчает.
    pub(crate) fn digest(&mut self, i: usize) {
        let (tick, dose) = (self.tick, self.law(Law::GutDose));
        if self.settlers[i].gut <= 0.0 {
            let s = &mut self.settlers[i];
            let all = s.rot_dose + s.pool_dose;
            if all <= 0.0 {
                return;
            }
            let rotten = s.rot_dose >= s.pool_dose;
            s.rot_dose = (s.rot_dose - EASE).max(0.0);
            s.pool_dose = (s.pool_dose - EASE).max(0.0);
            if !tick.is_multiple_of(CHECK) {
                return;
            }
            let odds = self.odds(Chance::Gut) * (all / dose).powi(2);
            if noise::hash01(self.seed ^ 613, tick as i64, self.settlers[i].id as i64, 0) < odds {
                self.fall_sick(i, rotten);
            }
            return;
        }
        let warm = self.is_safe(self.settlers[i].pos) && self.to_fire(self.settlers[i].pos) <= 3;
        let nursed = self.eases(i, crate::Ail::Belly);
        let s = &mut self.settlers[i];
        let rate = nursed * (MEND + if s.asleep() || warm { MEND_RESTING } else { 0.0 });
        s.gut = (s.gut - if s.thirst > PARCHED { 0.5 * rate } else { rate }).max(0.0);
        if s.gut >= GRIPE {
            s.feel(("живот болит", -5.0), tick + FEELING_TICKS);
            let every = (600.0 - 3.0 * s.gut) as u64;
            if !s.asleep() && s.speech.is_none() && (tick + 71 * s.id as u64).is_multiple_of(every) {
                s.speech = Some(("Ох, живот…", tick + 40));
            }
        }
        if s.gut <= 0.0 {
            (s.rot_dose, s.pool_dose) = (0.0, 0.0);
            let name = s.name;
            self.log(format!("{name}: живот прошёл"));
        }
    }

    /// Скрутило. Вспомнит ли человек, что тому виной, решает бросок, а с каждым разом это вернее.
    pub(crate) fn fall_sick(&mut self, i: usize, rotten: bool) {
        let s = &mut self.settlers[i];
        (s.gut, s.rot_dose, s.pool_dose) = (ONSET, 0.0, 0.0);
        s.speech = Some(("Ох, живот…", self.tick + 40));
        let name = s.name;
        self.stats.gripes += 1;
        self.live_through(i, crate::tale::Outcome::Gripe(rotten));
        self.log(format!("{name} держится за живот"));
        let (truth, line) = if rotten {
            (Truth::RotGripes, "Это от гнилого…")
        } else {
            (Truth::StillGripes, "Это от той лужи…")
        };
        if self.settlers[i].holds(truth) || !self.dawns(i, Glimpse::Truth(truth), self.odds(Chance::GutLink)) {
            return;
        }
        self.discover(i, truth, "догадка");
        self.settlers[i].speech = Some((line, self.tick + 40));
    }

    /// Больному животом и тому, у кого рана горит, не до походов: ноги не держат.
    pub(crate) fn stay_in(&self, i: usize, options: &mut [(Goal, f32)]) {
        let s = &self.settlers[i];
        let ill = s.gut.max(s.wound.map_or(0.0, |w| w.fester));
        if ill < GRIPE {
            return;
        }
        for (_, score) in options.iter_mut().filter(|o| matches!(o.0, Goal::Explore(..))) {
            *score *= 1.0 - 0.6 * ill / 100.0;
        }
    }

    /// Ближайшая вода на свету и стоячая ли она. Кто опасается лужи, сперва ищет другую.
    pub(crate) fn water_for(&self, s: &Settler) -> Option<(Hex, bool)> {
        let mut shore: Vec<Hex> = self
            .safe
            .iter()
            .copied()
            .filter(|h| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water))
            .collect();
        if shore.is_empty() {
            return None;
        }
        let reach = self.reachable(s.pos, false);
        shore.retain(|h| h.neighbors().iter().any(|n| reach.contains_key(n)));
        shore.sort_by_key(|h| (h.distance(s.pos), h.q, h.r));
        let clean = || shore.iter().copied().find(|&h| !self.still(h));
        let picked = s.holds(Truth::StillGripes).then(clean).flatten().or(shore.first().copied())?;
        Some((picked, self.still(picked)))
    }

    /// Во что зачерпнуть: туесок из коры или колено бамбука.
    pub(crate) fn vessel(&self, s: &Settler) -> Option<Item> {
        [Item::Wood(Cut::Bark), Item::Cane].into_iter().find(|&v| self.stock(v) > 0 || s.carried(v) == 1)
    }

    /// Напиться, а кто знает толк — вскипятить на всех.
    pub(crate) fn weigh_water(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Boil(_) = s.goal {
            options.push((s.goal, 0.6));
        }
        // Начав пить, пьют досыта.
        let thirsty = s.thirst > THIRSTY || (matches!(s.goal, Goal::Drink(_) | Goal::Sip) && s.thirst > 0.0);
        let pull = 0.2 + s.thirst.max(THIRSTY) / 100.0;
        if thirsty && self.yard.boiled > 0 {
            return options.push((Goal::Sip, pull));
        }
        let boils = self.may_boil(i);
        if !thirsty && !boils {
            return;
        }
        // Больному уже несут попить: он ждёт, пока терпится.
        if s.thirst < PARCHED && self.expects(s.id, Aid::Drink(None)) {
            return;
        }
        let Some((hex, still)) = self.water_for(s) else { return };
        if boils && still {
            options.push((Goal::Boil(hex), 0.46));
        }
        if thirsty {
            // Из лужи, которой опасаются, пьют, только когда терпеть уже нельзя.
            let wary = still && s.holds(Truth::StillGripes) && s.thirst < PARCHED;
            options.push((Goal::Drink(hex), if wary { 0.5 * pull } else { pull }));
        }
    }

    /// Есть ли смысл и возможность ставить воду на огонь.
    fn may_boil(&self, i: usize) -> bool {
        let s = &self.settlers[i];
        let free = s.carry.is_none_or(|c| c.0 == Item::Water);
        s.holds(Truth::BoiledSafe)
            && free
            && !matches!(s.goal, Goal::Boil(_))
            && !self.is_high()
            && self.crock().is_some()
            && self.yard.pot.is_none()
            && self.yard.boiled == 0
            && (self.yard.water || s.carry.is_some() || self.vessel(s).is_some())
            && (self.kin().any(|o| o.thirst > 0.6 * THIRSTY) || self.needs_wash(i))
            && self.others_after(i, |g| matches!(g, Goal::Boil(_) | Goal::Cook)) == 0.0
    }

    /// Вода вскипела: её разливают по туескам.
    pub(crate) fn boil_up(&mut self, i: usize) {
        self.yard.water = false;
        self.yard.boiled += CUPS;
        self.stats.boiled += CUPS;
        self.wear_crock();
        let name = self.settlers[i].name;
        self.log(format!("{name}: вода вскипела, пить можно всем"));
    }

    /// Кружка кипячёной.
    pub(crate) fn drink_boiled(&mut self, i: usize) -> bool {
        let Some(left) = self.yard.boiled.checked_sub(1) else { return false };
        self.yard.boiled = left;
        self.drain_cup(i, None);
        true
    }

    /// Кружка до дна: вода отсюда, а без места — кипячёная.
    pub(crate) fn drain_cup(&mut self, i: usize, from: Option<Hex>) {
        let gulp = self.settlers[i].thirst.min(CUP);
        self.settlers[i].thirst -= gulp;
        if let Some(hex) = from {
            // За глоток у берега выпивают две единицы жажды.
            (0..(gulp / 2.0) as u32).for_each(|_| self.sip_from(i, hex));
        }
    }
}
