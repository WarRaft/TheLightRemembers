//! Тени: живут там, где ничего нет, и тают на свету, как люди во тьме.
//!
//! Их приманивает тьма, съедающая гексы: кто сидит у костра, тому они почти не докучают,
//! а за бегущим с факелом тянутся следом. Одни гасят факелы, другие хватают и тащат во тьму,
//! и вторым без первых делать нечего. Жизнью тень дорожит: обожглась — отступает.
//! Ударом её можно только отогнать. Погибает она от одного света.

use crate::lore::Truth;
use crate::moat::Moat;
use crate::settler::{FEAR_MAX, Wear};
use crate::society::Deed;
use crate::{Goal, Hex, Terrain, World, noise};

const STEP_TICKS: u64 = 4;
const SPAWN_TICKS: u64 = 80;
const SNUFF_TICKS: u32 = 8;
const GRAB_TICKS: u32 = 14;
const STUN_TICKS: u32 = 16;
/// Сколько меха остаётся от растаявшей.
const PELTS: u32 = 4;
/// Сколько тиков после неудачи об охоте не думают.
pub(crate) const REST: u64 = 1_200;
/// Сколько тиков тащит ношу на один гекс.
const DRAG_TICKS: u64 = 10;
/// Как часто пойманный пробует вырваться.
pub(crate) const WRESTLE_TICKS: u32 = 10;
/// Ближе этого тень без нужды не подходит.
const WARY_DISTANCE: u32 = 5;
/// А в прилив подбирается к самой кромке.
const TIDE_DISTANCE: u32 = 2;
/// Сколько дров тень высасывает из лампы за тик: сытого хватает ненадолго.
const SIP: f32 = 1.0 / 40.0;
/// Издалека ли тень чует лампу.
const THIRST_RANGE: u32 = 24;
const LOSE_INTEREST: u32 = 26;
/// Сколько тиков тень бродит рядом, если ей ничего не досталось.
const PATIENCE: u64 = 2_400;
/// Столько съеденных гексов приманивают одну тень.
const MORSELS: f32 = 130.0;
const MAX_SHADES: usize = 4;
/// Насколько растаяв, тень бросает затею, и насколько — добычу, которую уже тащит.
const PRUDENCE: f32 = 0.55;
const GREED: f32 = 0.75;
/// Светлее этого места в круге костра она не сунется.
const DARE: f32 = 0.35;
pub const MELT_MAX: f32 = FEAR_MAX as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ilk {
    /// Гасит факелы, а в прилив пьёт лампы.
    Snuffer,
    /// Хватает тех, кто остался без света.
    Snatcher,
}

#[derive(Clone, Debug)]
pub struct Shade {
    pub id: u32,
    pub pos: Hex,
    pub ilk: Ilk,
    /// Сила, как и у людей, около 1. По ней же и рост.
    pub might: f32,
    /// Насколько растаяла, до `MELT_MAX`.
    pub melt: f32,
    /// 0..100. На сотне тень бросается.
    pub nerve: f32,
    /// Замах, в тиках: время ударить первым.
    pub windup: u32,
    /// Сколько тиков ещё оглушена.
    pub stun: u32,
    /// Сколько тиков ещё бежит прочь.
    pub scare: u32,
    /// Обожглась и отсиживается в темноте.
    pub burnt: bool,
    /// Кого тащит.
    pub grip: Option<u32>,
    /// Кто её поймал.
    pub held: Option<u32>,
    /// Фонарь, из которого пьёт свет.
    pub drinks: Option<Hex>,
    /// Кого зовёт чужим голосом и до какого тика.
    pub calls: Option<(u32, u64)>,
    /// Бежала ли и была ли близко к людям в прошлый тик: так замечают перемену.
    pub(crate) seen: (bool, bool),
    /// Сколько тиков подряд стоит у самой воды.
    pub(crate) bank: u32,
    /// Когда ей надоест.
    pub(crate) until: u64,
}

impl Shade {
    pub(crate) fn new(id: u32, pos: Hex) -> Self {
        let ilk = if id.is_multiple_of(2) { Ilk::Snuffer } else { Ilk::Snatcher };
        Self {
            id,
            pos,
            ilk,
            might: 1.0,
            melt: 0.0,
            nerve: 0.0,
            windup: 0,
            stun: 0,
            scare: 0,
            burnt: false,
            grip: None,
            held: None,
            drinks: None,
            calls: None,
            seen: (false, false),
            bank: 0,
            until: u64::MAX,
        }
    }

    fn recoil(&mut self, stun: u32, scare: u32) {
        (self.nerve, self.windup, self.grip) = (0.0, 0, None);
        (self.stun, self.scare) = (stun, self.scare.max(scare));
    }
}

impl World {
    pub(crate) fn haunt(&mut self) {
        self.bait *= 1.0 - 1.0 / 3_000.0;
        self.bait = (self.bait + self.hark_bait()).min(MORSELS * (MAX_SHADES + 1) as f32);
        self.spawn_shade();
        for k in 0..self.shades.len() {
            self.stalk(k);
            self.watch_bank(k);
        }
        self.dissolve();
        let (people, now) = (&self.settlers, self.tick);
        self.shades.retain(|s| {
            let near = people.iter().map(|p| p.pos.distance(s.pos)).min().unwrap_or(u32::MAX);
            near <= if s.until < now && s.grip.is_none() { 10 } else { LOSE_INTEREST }
        });
    }

    /// Тьма съела эти места: на крошки сходятся тени.
    pub(crate) fn feast(&mut self, eaten: Vec<Hex>) {
        self.bait = (self.bait + eaten.len() as f32).min(MORSELS * (MAX_SHADES + 1) as f32);
        self.crumbs.extend(eaten);
        let extra = self.crumbs.len().saturating_sub(48);
        self.crumbs.drain(..extra);
    }

    /// Тень приходит туда, где тьма только что что-то съела.
    fn spawn_shade(&mut self) {
        let limit = ((self.bait / MORSELS) as usize).min(MAX_SHADES);
        if !self.tick.is_multiple_of(SPAWN_TICKS) || self.shades.len() >= limit {
            return;
        }
        let gap = |h: Hex| self.settlers.iter().map(|s| s.pos.distance(h)).min().unwrap_or(0);
        let dens: Vec<Hex> =
            self.crumbs.iter().copied().filter(|&h| self.light(h) == 0.0 && (6..=20).contains(&gap(h))).collect();
        let roll = |salt| noise::hash(self.seed ^ 31, self.tick as i64, salt, 0);
        let Some(&pos) = dens.get(roll(0) as usize % dens.len().max(1)) else {
            return;
        };
        let might = (1.0 + 0.2 * noise::normal(self.seed ^ 37, self.tick as i64, 0, 0)).clamp(0.6, 1.5);
        // Гасить и хватать должен кто-то разный, поэтому приходят те, кого не хватает.
        let snuffers = self.shades.iter().filter(|s| s.ilk == Ilk::Snuffer).count();
        let ilk = match (2 * snuffers).cmp(&self.shades.len()) {
            std::cmp::Ordering::Less => Ilk::Snuffer,
            std::cmp::Ordering::Greater => Ilk::Snatcher,
            _ if roll(1).is_multiple_of(2) => Ilk::Snuffer,
            _ => Ilk::Snatcher,
        };
        let (id, until) = (self.fresh_id(), self.tick + PATIENCE);
        self.shades.push(Shade { ilk, might, until, ..Shade::new(id, pos) });
    }

    /// Как быстро тень тает в этом месте, за тик. Костёр жжёт сильнее факела.
    pub(crate) fn glare(&self, hex: Hex) -> f32 {
        match self.light(hex) {
            // Земля, которую человек помнит под собой, — ещё не свет.
            l if l <= 0.06 => 0.0,
            l if self.is_safe(hex) => 2.0 + 4.0 * l,
            l => 0.4 + 2.6 * l,
        }
    }

    /// Какая тень держит этого человека.
    pub fn gripped(&self, id: u32) -> Option<&Shade> {
        self.shades.iter().find(|s| s.grip == Some(id))
    }

    /// Какую тень держит этот человек.
    pub fn captive(&self, id: u32) -> Option<&Shade> {
        self.shades.iter().find(|s| s.held == Some(id))
    }

    fn stalk(&mut self, k: usize) {
        let glare = self.glare(self.shades[k].pos);
        let now = self.tick;
        let shade = &mut self.shades[k];
        shade.drinks = None;
        shade.scare = shade.scare.saturating_sub(1);
        shade.calls = shade.calls.filter(|c| c.1 > now);
        shade.melt = if glare > 0.0 { shade.melt + glare } else { (shade.melt - 0.4).max(0.0) };
        let limit = if shade.grip.is_some() { GREED } else { PRUDENCE };
        if shade.melt > limit * MELT_MAX {
            shade.burnt = true;
            shade.recoil(0, 0);
        } else if shade.melt < 0.1 * MELT_MAX {
            shade.burnt = false;
        }
        let (pos, melt) = (shade.pos, shade.melt);
        if melt > 0.25 * MELT_MAX {
            self.notice_melting(pos);
        }
        let shade = &mut self.shades[k];
        if shade.held.is_some() {
            return self.wriggle(k);
        }
        if shade.stun > 0 {
            shade.stun -= 1;
            return;
        }
        if shade.grip.is_some() {
            return self.drag(k);
        }
        self.prowl(k);
    }

    fn prowl(&mut self, k: usize) {
        let pos = self.shades[k].pos;
        let Some((prey, gain)) = (0..self.settlers.len())
            .map(|i| (i, self.craving(k, i)))
            .min_by_key(|&(i, gain)| (gain <= 0.0, self.settlers[i].pos.distance(pos), self.settlers[i].id))
        else {
            return;
        };
        let goal = self.settlers[prey].pos;
        let (heard, loudest) = self.shade_hears(pos);
        self.spook(k, heard);
        let away = self.shades[k].burnt || self.shades[k].scare > 0 || self.shades[k].until < self.tick;
        let gain = if away { -1.0 } else { gain };
        let gain = if gain > 0.0 && self.is_high() { gain * 1.8 } else { gain };
        let gain = self.hark_gain(gain, heard);
        self.watch_shade(k);
        let shade = &mut self.shades[k];
        if gain < 0.0 || goal.distance(pos) < 10 {
            shade.nerve = (shade.nerve + gain).clamp(0.0, 100.0);
        }
        let attacking = shade.nerve >= 100.0;
        if attacking && pos.distance(goal) <= 1 {
            shade.windup += 1;
            match shade.ilk {
                Ilk::Snuffer if shade.windup >= SNUFF_TICKS => self.snuff(k, prey),
                Ilk::Snatcher if shade.windup >= GRAB_TICKS => self.pounce(k, prey),
                _ => {}
            }
            return;
        }
        shade.windup = 0;
        let lamp = self.lamp_to_drink(k);
        if let Some(lamp) = lamp {
            self.sip(k, lamp);
        }
        if (self.tick + k as u64).is_multiple_of(STEP_TICKS) {
            let wanted = match (attacking, self.is_high()) {
                (true, _) => 0,
                (false, true) => TIDE_DISTANCE,
                (false, false) => WARY_DISTANCE,
            } + if attacking { 0 } else { self.hark_berth(heard) };
            let pull = self.hark_pull(heard, loudest).filter(|_| gain <= 0.0);
            // Живая добыча во тьме дороже света.
            match lamp.filter(|_| gain <= 0.0) {
                Some((at, radius)) => self.creep(k, at, radius + 1, away),
                None => self.creep(k, pull.unwrap_or(goal), if pull.is_some() { 1 } else { wanted }, away),
            }
        }
        self.stare(k);
    }

    /// Насколько этой тени хочется броситься на этого человека; меньше нуля — не хочется.
    pub(crate) fn craving(&self, k: usize, i: usize) -> f32 {
        let (shade, s) = (&self.shades[k], &self.settlers[i]);
        // Через воду, которая её держит, тень и не дотянется.
        if self.gripped(s.id).is_some() || self.bars_shades(s.pos) {
            return -1.0;
        }
        let safe = self.is_safe(s.pos);
        match shade.ilk {
            Ilk::Snuffer if !safe && s.torch > 0 => 0.45,
            Ilk::Snatcher if !safe && s.torch == 0 && !self.lit_by_friend(s) => 2.0,
            // С самой кромки утащат только того, кто там один.
            Ilk::Snatcher if safe && self.light(s.pos) <= DARE && s.pos.distance(shade.pos) <= 4 => {
                let alone = !self.settlers.iter().any(|o| o.id != s.id && o.pos.distance(s.pos) <= 4);
                if alone { 0.5 } else { -1.0 }
            }
            _ => -1.0,
        }
    }

    fn fate(&self, id: u32, salt: i64) -> f32 {
        noise::hash01(self.seed ^ 331, self.tick as i64, id as i64, salt)
    }

    fn snuff(&mut self, k: usize, i: usize) {
        let odds = self.odds(crate::odds::Chance::Snuff) * self.shades[k].might / self.settlers[i].might();
        // Тлеет дольше, чем живут во тьме.
        let until = self.tick + 1_000;
        if self.fate(self.shades[k].id, 0) >= odds {
            self.shades[k].recoil(STUN_TICKS / 2, 40);
            self.settlers[i].speech = Some(("Прочь от огня!", self.tick + 20));
            return;
        }
        self.shades[k].recoil(0, 60);
        let s = &mut self.settlers[i];
        // Палка прогорает и тлея, а масло в лампе цело.
        let lamp = s.lamp.is_some();
        s.smoulder = Some((if lamp { s.torch } else { s.torch * 4 / 5 }, until));
        s.put_out();
        s.speech = Some((if lamp { "Лампа!" } else { "Факел!" }, self.tick + 20));
        s.feel(("погасший факел", -8.0), until);
        let line = format!("{}: тень погасила {}", s.name, if lamp { "лампу" } else { "факел" });
        self.stats.doused += 1;
        self.log(line);
        self.rethink(i);
    }

    fn pounce(&mut self, k: usize, i: usize) {
        let s = &self.settlers[i];
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        let odds = self.odds(crate::odds::Chance::Pounce) * (1.0 - 0.5 * armor) * self.shades[k].might / s.might();
        if self.fate(self.shades[k].id, 1) >= odds {
            self.shades[k].recoil(STUN_TICKS, 40);
            self.settlers[i].speech = Some(("Не трогай!", self.tick + 20));
            return;
        }
        let torn = (self.fate(self.shades[k].id, 2) * 5.0) as usize % 5;
        let until = self.tick + 1_500;
        (self.shades[k].nerve, self.shades[k].windup) = (0.0, 0);
        self.shades[k].grip = Some(self.settlers[i].id);
        self.break_spell(i);
        self.rethink(i);
        let s = &mut self.settlers[i];
        s.health -= 6.0 * (1.0 - armor);
        s.side = None;
        s.listening = None;
        s.feel(("хватка тени", -16.0), until);
        s.speech = Some(("А-а-а!", self.tick + 15));
        if let Some(g) = s.garments.iter_mut().find(|g| g.kind == Wear::ALL[torn]) {
            g.state -= 0.2;
        }
        let line = format!("{}: тень тащит во тьму!", s.name);
        self.stats.seized += 1;
        self.log(line);
        self.stress(i, 8.0);
    }

    /// Тащит добычу туда, где темнее.
    fn drag(&mut self, k: usize) {
        let id = self.shades[k].grip;
        let Some(i) = self.settlers.iter().position(|s| Some(s.id) == id) else {
            return self.shades[k].recoil(0, 0);
        };
        if self.shades[k].scare > 0 {
            return self.shades[k].recoil(0, 0);
        }
        if !self.tick.is_multiple_of(DRAG_TICKS) {
            return;
        }
        let from = self.settlers[i].pos;
        let gloom = |w: &World, h: Hex| w.glare(h) - h.distance(Hex::ORIGIN) as f32;
        let mut ways = from.neighbors();
        ways.sort_by(|&a, &b| gloom(self, a).total_cmp(&gloom(self, b)));
        for to in ways.into_iter().take(3) {
            if to == Hex::ORIGIN || self.occupied(to, u32::MAX) || !self.test_ground(to) || self.bars_shades(to) {
                continue;
            }
            self.settlers[i].pos = to;
            self.wade(i);
            let next = to.neighbors().into_iter().filter(|&h| h != from && !self.rocky(h) && !self.bars_shades(h));
            if let Some(next) = next.min_by(|&a, &b| gloom(self, a).total_cmp(&gloom(self, b))) {
                self.shades[k].pos = next;
            }
            return;
        }
    }

    fn rocky(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_some_and(|t| t.terrain == Terrain::Rock)
    }

    /// Пойманная рвётся из рук, пока не растает.
    fn wriggle(&mut self, k: usize) {
        let (id, held) = (self.shades[k].id, self.shades[k].held);
        // Только что поймал — ещё не успел решить, куда тащить.
        let holds = |g: Goal| matches!(g, Goal::Haul(_) | Goal::Catch(_) | Goal::Idle);
        let holder = self.settlers.iter().position(|s| Some(s.id) == held && holds(s.goal));
        let Some(i) = holder else {
            self.shades[k].held = None;
            return self.shades[k].recoil(0, 100);
        };
        let (pos, at) = (self.shades[k].pos, self.settlers[i].pos);
        if pos.distance(at) != 1 {
            let spots = at.neighbors().into_iter().filter(|&h| h != Hex::ORIGIN && !self.rocky(h));
            self.shades[k].pos = spots.min_by_key(|h| (h.distance(pos), h.q, h.r)).unwrap_or(pos);
        }
        let odds = self.odds(crate::odds::Chance::SlipFree) * self.shades[k].might / self.settlers[i].might()
            * (1.0 - self.shades[k].melt / MELT_MAX);
        if self.tick.is_multiple_of(WRESTLE_TICKS as u64) && self.fate(id, 3) < odds {
            self.shades[k].held = None;
            self.shades[k].recoil(0, 120);
            self.settlers[i].speech = Some(("Вырвалась!", self.tick + 25));
        }
    }

    /// Человек пробует вырваться. Чем он сильнее и чем крепче одет, тем вернее.
    pub(crate) fn wrest(&mut self, i: usize) -> bool {
        let s = &self.settlers[i];
        let (id, name) = (s.id, s.name);
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        let Some(k) = self.shades.iter().position(|x| x.grip == Some(id)) else {
            return true;
        };
        if self.fate(id, 4) >= self.odds(crate::odds::Chance::Wrest) * (1.0 + armor) * s.might() / self.shades[k].might
        {
            return false;
        }
        self.shades[k].recoil(STUN_TICKS * 2, 120);
        self.stats.freed += 1;
        self.log(format!("{name} вырывается из хватки тени"));
        true
    }

    /// Схватить тень голыми руками. Занятую или оглушённую — легче.
    pub(crate) fn seize(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.shades.iter().position(|s| s.id == id && s.held.is_none()) else {
            return false;
        };
        let (me, name, might) = (self.settlers[i].id, self.settlers[i].name, self.settlers[i].might());
        let shade = &self.shades[k];
        if shade.pos.distance(self.settlers[i].pos) > 1 {
            return false;
        }
        let busy = if shade.stun > 0 || shade.grip.is_some() { 0.3 } else { 0.0 };
        if self.fate(id, 5) >= self.odds(crate::odds::Chance::Seize) * might / shade.might + busy {
            self.shades[k].recoil(0, 60);
            let rest = self.tick + REST;
            self.settlers[i].given_up.push((Goal::Catch(id), rest));
            self.settlers[i].speech = Some(("Ускользнула!", self.tick + 25));
            return false;
        }
        let freed = self.shades[k].grip;
        self.shades[k].recoil(0, 0);
        (self.shades[k].held, self.shades[k].calls) = (Some(me), None);
        let s = &mut self.settlers[i];
        // Держат обеими руками, и факелу места нет.
        s.put_out();
        s.speech = Some(("Попалась! На свет её!", self.tick + 30));
        self.stats.caught += 1;
        self.log(format!("{name} ловит тень"));
        if freed.is_some() {
            self.deed(i, Deed::Aid, freed);
        }
        true
    }

    /// Удар человека: тень отпускает добычу и бежит, но не гибнет.
    pub(crate) fn strike(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.shades.iter().position(|s| s.id == id) else {
            return false;
        };
        if self.shades[k].pos.distance(self.settlers[i].pos) > 1 {
            return false;
        }
        let freed = self.shades[k].grip;
        self.shades[k].recoil(STUN_TICKS, 150);
        self.stats.repelled += 1;
        if let Some(friend) = freed {
            self.deed(i, Deed::Aid, Some(friend));
            let name = self.name_of(friend).unwrap_or("друг");
            self.log(format!("{}: тень отпустила ({name})", self.settlers[i].name));
        }
        true
    }

    /// Кто видит, как тень дымится на свету, понимает, чего она боится.
    fn notice_melting(&mut self, at: Hex) {
        let near = |s: &crate::Settler| s.pos.distance(at) <= 5 && !s.asleep();
        if let Some(i) = self.settlers.iter().position(|s| near(s) && !s.holds(Truth::LightMelts)) {
            self.discover(i, Truth::LightMelts, "открытие");
        }
    }

    /// Растаявшие до конца. После них остаётся мех и то, что они унесли.
    fn dissolve(&mut self) {
        while let Some(k) = self.shades.iter().position(|s| s.melt >= MELT_MAX) {
            let shade = self.shades.remove(k);
            self.notice_melting(shade.pos);
            let holder = self.settlers.iter().position(|s| Some(s.id) == shade.held);
            let pos = holder.map_or(shade.pos, |i| self.settlers[i].pos);
            self.remember(pos);
            if let Some(tile) = self.tiles.get_mut(&pos) {
                tile.pelts += PELTS;
            }
            self.stats.kills += 1;
            self.recover();
            let Some(i) = holder else {
                self.log("Тень растаяла на свету".into());
                continue;
            };
            let until = self.tick + 2_000;
            self.settlers[i].feel(("победа над тенью", 14.0), until);
            // Кто светил или стоял рядом, с тем и во тьму не страшно.
            let (me, here) = (self.settlers[i].id, self.settlers[i].pos);
            let near = |o: &&crate::Settler| o.id != me && !o.asleep() && o.pos.distance(here) <= 4;
            let friends: Vec<u32> = self.settlers.iter().filter(near).map(|o| o.id).collect();
            for id in friends {
                self.deed(i, Deed::Aid, Some(id));
            }
            self.rethink(i);
            let line = format!("{}: тень растаяла на свету", self.settlers[i].name);
            self.log(line);
        }
    }

    /// Лампа, к которой тянет эту тень, и круг его света.
    /// Костёр тени не по зубам, а жажда бывает только у гасящих и только в прилив.
    fn lamp_to_drink(&self, k: usize) -> Option<(Hex, u32)> {
        let Shade { ilk, pos, scare, calls, burnt, .. } = self.shades[k];
        if !self.is_high() || scare > 0 || burnt || calls.is_some() || ilk != Ilk::Snuffer {
            return None;
        }
        let gloom = self.gloom();
        self.lamps[1..]
            .iter()
            .filter(|l| l.pos.distance(pos) <= THIRST_RANGE)
            .filter_map(|l| Some((l.pos, l.radius(gloom)?)))
            .min_by_key(|(h, _)| (h.distance(pos), h.q, h.r))
    }

    fn sip(&mut self, k: usize, (at, radius): (Hex, u32)) {
        if self.shades[k].pos.distance(at) > radius + 2 {
            return;
        }
        self.shades[k].drinks = Some(at);
        let Some(lamp) = self.lamps.iter_mut().find(|l| l.pos == at) else {
            return;
        };
        lamp.fuel = (lamp.fuel - SIP).max(0.0);
        if lamp.fuel == 0.0 {
            self.stats.snuffed += 1;
            self.log("Тень выпила свет лампы".into());
        }
    }

    /// В прилив глаза на кромке света видны всем, кто не спит.
    fn stare(&mut self, k: usize) {
        if !self.is_high() {
            return;
        }
        let (pos, until) = (self.shades[k].pos, self.tick + 300);
        for s in self.settlers.iter_mut().filter(|s| s.pos.distance(pos) <= 4 && !s.asleep()) {
            s.feel(("взгляд из темноты", -5.0), until);
        }
    }

    /// Шаг: в броске — сквозь свет, а иначе только по темноте.
    pub(crate) fn creep(&mut self, k: usize, goal: Hex, wanted: u32, away: bool) {
        let Shade { id, pos, .. } = self.shades[k];
        let bold = wanted == 0 && !away;
        let hurts = !bold && self.glare(pos) > 0.0;
        let away = away || hurts;
        let drift = |h: Hex| noise::hash01(id as u64, h.q as i64, h.r as i64, (self.tick / 30) as i64);
        let cost = |h: Hex| {
            if away {
                self.glare(h) * 10.0 - h.distance(goal) as f32
            } else {
                h.distance(goal).abs_diff(wanted) as f32 + drift(h) * 0.9
            }
        };
        // Если вода проступила прямо под ней, выбирается как придётся.
        let stuck = self.bars_shades(pos);
        let next = pos
            .neighbors()
            .into_iter()
            .filter(|&h| h != Hex::ORIGIN && !self.rocky(h) && (stuck || !self.bars_shades(h)))
            .filter(|&h| hurts || bold || self.glare(h) == 0.0)
            .min_by(|&a, &b| cost(a).total_cmp(&cost(b)));
        if let Some(next) = next
            && (away || cost(next) < cost(pos))
        {
            let ford = self.is_ford(next);
            // Вброд и тень идёт вдвое медленнее, а кому глубина нипочём, тому и мель не помеха.
            if ford && self.moat == Moat::Wades && ((self.tick + k as u64) / STEP_TICKS).is_multiple_of(2) {
                return;
            }
            let enters = !stuck && self.tiles.contains_key(&pos) && self.is_dry(pos) && !self.is_dry(next);
            self.shades[k].pos = next;
            if enters && self.depth(next).is_some_and(|d| d > 0) {
                self.shade_wades(next);
            }
        }
    }

    /// Тень, от которой этому человеку сейчас есть чего бояться.
    pub(crate) fn threat_to(&self, i: usize) -> Option<&Shade> {
        let s = &self.settlers[i];
        let safe = self.is_safe(s.pos);
        if safe && s.asleep() {
            return None;
        }
        let near = |x: &Shade| x.pos.distance(s.pos);
        let bold = |x: &Shade| match () {
            _ if x.grip.is_some() => true,
            _ if safe => x.nerve >= 100.0 && near(x) <= 2,
            _ => x.nerve > 40.0 || near(x) <= 2,
        };
        self.shades
            .iter()
            .filter(|x| x.held.is_none() && x.scare == 0 && !x.burnt && near(x) <= 4 && bold(x))
            .min_by_key(|x| (x.grip.is_none(), near(x), x.id))
    }
}
