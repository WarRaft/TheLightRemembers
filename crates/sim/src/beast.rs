//! Щекан: зверёк, который живёт у людского огня.
//!
//! Вне света ничего нет, поэтому и зверёк живёт только на свету. Нора — часть земли: она оказывается под кустом
//! или у ствола, когда свет открывает место, и пропадает вместе с ним. Щекан ест то, что лежит: огрызки, плоды
//! с земли и низких кустов, а из запаса у костра берёт, только если там много. Лишнее уносит в щеках и закапывает.
//!
//! Боится он теней, шума и тех, кто проходит вплотную: замирает столбиком, а потом бежит в нору. Тень он чует
//! раньше людей, даже притаившуюся. Самим теням он не нужен. Люди его пока просто видят.

use std::collections::VecDeque;

use crate::fruit::{Place, Size, State};
use crate::odds::{Chance, Law};
use crate::soil::Matter;
use crate::{Fruit, Hex, HexMap, Item, Kind, Terrain, World, noise};

/// Сколько тиков на шаг: не спеша и со всех лап.
const STEP: u64 = 5;
const DASH: u64 = 2;
/// Как часто прислушивается и как часто выглядывает из норы голодный.
const PERK: u64 = 4;
const PEEK: u64 = 100;
/// Сколько тиков стоит столбиком, ест и копает.
const ALERT_TICKS: u32 = 14;
const EAT_TICKS: u32 = 90;
const DIG_TICKS: u32 = 40;
/// Дальше от норы за едой не ходит, а прячет совсем рядом.
const RANGE: u32 = 12;
const BURY_RANGE: u32 = 3;
/// Проголодался настолько, что ест, а не прячет. 1 — столько голода набегает от плода до плода.
const PECKISH: f32 = 0.6;
/// Больше у одной норы не живёт.
const LITTER_MAX: usize = 3;
/// Идущий человек пугает вплотную, а шум — с такой громкости.
const TREAD: u32 = 1;
const LOUD: f32 = 0.3;
/// На сколько шагов дикая еда кажется ближе запаса у костра, где люди.
const SHY: u32 = 6;
/// С какого расстояния люди его замечают.
const SIGHT: u32 = 3;
const FEELING_TICKS: u64 = 1_500;

/// Чем зверёк занят. Каждое видно по позе.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// Бежит по делам или сидит.
    Calm,
    Eats,
    Digs,
    /// Стоит столбиком: что-то услышал.
    Alert,
    /// Мчится в нору.
    Flees,
    /// В норе, торчит один нос.
    Hides,
    /// Спит в норе: есть нечего или темно.
    Sleeps,
}

/// Куда собрался.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    Scrap(Hex),
    Crop(Hex),
    Cache(Hex),
    /// К запасу у этого костра.
    Store(Hex),
    Bury(Hex),
    Rest,
}

#[derive(Clone, Debug)]
pub struct Beast {
    pub id: u32,
    pub pos: Hex,
    pub home: Hex,
    pub mood: Mood,
    /// Что несёт за щеками.
    pub cheeks: Option<Fruit>,
    /// 0 — сыт, 1 — пора есть.
    hunger: f32,
    /// Сколько тиков ещё занят тем же.
    work: u32,
    aim: Option<Aim>,
    /// Шаги в обратном порядке: следующий — последний.
    path: Vec<Hex>,
    /// До какого тика не высунется.
    wary_until: u64,
}

/// Нора и сколько раз у неё поели досыта с тех пор, как прибавился последний зверёк.
#[derive(Clone, Copy, Debug)]
pub struct Den {
    pub pos: Hex,
    fed: u32,
}

/// Огрызок на земле.
#[derive(Clone, Copy, Debug)]
pub struct Scrap {
    pub pos: Hex,
    pub kind: Kind,
    pub since: u64,
}

/// Плод, который зверёк закопал. Свой запас он помнит не вечно.
#[derive(Clone, Copy, Debug)]
pub struct Cache {
    pub pos: Hex,
    fruit: Fruit,
    pub since: u64,
}

/// Всё, что есть в мире звериного.
#[derive(Clone, Debug, Default)]
pub(crate) struct Fauna {
    pub(crate) beasts: Vec<Beast>,
    pub(crate) dens: Vec<Den>,
    pub(crate) scraps: Vec<Scrap>,
    pub(crate) caches: Vec<Cache>,
    /// Норы на земле, которую свет открыл только что.
    pub(crate) found: Vec<Hex>,
    /// Кто из людей его видел и кто заметил, как он набивает щёки.
    met: Vec<u32>,
    namers: Vec<u32>,
    last: u32,
}

impl Beast {
    /// Не видно: спит в норе.
    pub fn hidden(&self) -> bool {
        self.mood == Mood::Sleeps
    }

    fn settle(&mut self, mood: Mood, work: u32) {
        (self.mood, self.work, self.aim) = (mood, work, None);
        self.path.clear();
    }
}

/// Есть ли нора на земле, которую свет открыл впервые: под кустом или у ствола.
pub(crate) fn burrow(seed: u64, terrain: Terrain, roll: u64) -> bool {
    matches!(terrain, Terrain::Bush | Terrain::Tree)
        && noise::hash01(roll, 5, 0, 0) < crate::odds::Law::BeastDens.of(seed, 0)
}

impl World {
    pub fn beasts(&self) -> &[Beast] {
        &self.fauna.beasts
    }

    pub fn dens(&self) -> &[Den] {
        &self.fauna.dens
    }

    pub fn scraps(&self) -> &[Scrap] {
        &self.fauna.scraps
    }

    pub fn caches(&self) -> &[Cache] {
        &self.fauna.caches
    }

    pub(crate) fn den_at(&self, hex: Hex) -> bool {
        self.fauna.dens.iter().any(|d| d.pos == hex) || self.fauna.found.contains(&hex)
    }

    /// Окрас у всех один на мир, 0..1.
    pub fn beast_coat(&self) -> f32 {
        noise::hash01(self.seed ^ 809, 0, 0, 0)
    }

    /// Видел ли зверька кто-то из живых.
    pub fn beast_met(&self) -> bool {
        self.fauna.met.iter().any(|&id| self.person(id).is_some())
    }

    /// Есть ли у него имя: его дают за щёки.
    pub fn beast_named(&self) -> bool {
        self.fauna.namers.iter().any(|&id| self.person(id).is_some())
    }

    /// Насколько свежа земля над его запасом.
    pub fn loose_cache(&self, c: &Cache) -> f32 {
        (1.0 - (self.tick - c.since) as f32 / self.law(Law::EarthSettles)).max(0.0)
    }

    /// Огрызок остаётся лежать рядом с тем, кто ел.
    pub(crate) fn litter(&mut self, pos: Hex, kind: Kind) {
        if self.is_dry(pos) && self.tiles.contains_key(&pos) {
            self.fauna.scraps.push(Scrap { pos, kind, since: self.tick });
        }
    }

    pub(crate) fn tend_beasts(&mut self) {
        self.settle_dens();
        self.age_litter();
        for k in 0..self.fauna.beasts.len() {
            self.beast_lives(k);
        }
        self.meet_beasts();
    }

    /// В новой норе кто-то живёт, а сытые прибавляются. Нет земли — нет и норы.
    fn settle_dens(&mut self) {
        for pos in std::mem::take(&mut self.fauna.found) {
            self.fauna.dens.push(Den { pos, fed: 0 });
            self.new_beast(pos);
        }
        if self.fauna.dens.is_empty() && self.fauna.beasts.is_empty() {
            return;
        }
        let whole = |w: &World, h: Hex| w.tiles.get(&h).is_some_and(|t| t.terrain.passable()) && !w.blocked(h);
        let lost: Vec<Hex> = self.fauna.dens.iter().map(|d| d.pos).filter(|&h| !whole(self, h)).collect();
        self.fauna.dens.retain(|d| !lost.contains(&d.pos));
        // Кто был снаружи, пока нора пропала, роет новую там, где стоит.
        for k in 0..self.fauna.beasts.len() {
            let b = &self.fauna.beasts[k];
            let (home, pos) = (b.home, b.pos);
            if !self.fauna.dens.iter().any(|d| d.pos == home) && home != pos && self.diggable(pos) {
                self.fauna.dens.push(Den { pos, fed: 0 });
                self.fauna.beasts[k].home = pos;
            }
        }
        let (dens, tiles) = (&self.fauna.dens, &self.tiles);
        self.fauna.beasts.retain(|b| tiles.contains_key(&b.pos) && dens.iter().any(|d| d.pos == b.home));
        let brood = self.law(Law::BeastBrood) as u32;
        for d in 0..self.fauna.dens.len() {
            let Den { pos, fed } = self.fauna.dens[d];
            let kin = self.fauna.beasts.iter().filter(|b| b.home == pos).count();
            if fed >= brood && (1..LITTER_MAX).contains(&kin) {
                self.fauna.dens[d].fed = 0;
                self.stats.beast_young += 1;
                self.new_beast(pos);
            }
        }
    }

    fn new_beast(&mut self, home: Hex) {
        let id = self.fauna.last;
        self.fauna.last += 1;
        let hunger = noise::hash01(self.seed ^ 811, home.q as i64, home.r as i64, id as i64);
        self.fauna.beasts.push(Beast {
            id,
            pos: home,
            home,
            mood: Mood::Hides,
            cheeks: None,
            hunger,
            work: 0,
            aim: None,
            path: Vec::new(),
            wary_until: self.tick,
        });
    }

    /// Огрызки истлевают, а забытые запасы сгнивают или прорастают.
    fn age_litter(&mut self) {
        if !self.tick.is_multiple_of(50) {
            return;
        }
        let (now, rots, slips) = (self.tick, self.law(Law::ScrapRots), self.law(Law::BeastForgets));
        let tiles = &self.tiles;
        self.fauna.scraps.retain(|s| ((now - s.since) as f32) < rots && tiles.contains_key(&s.pos));
        let caches = std::mem::take(&mut self.fauna.caches);
        let (kept, lost): (Vec<_>, Vec<_>) = caches.into_iter().partition(|c| ((now - c.since) as f32) < slips);
        self.fauna.caches = kept.into_iter().filter(|c| self.diggable(c.pos)).collect();
        for c in lost {
            let roll = noise::hash01(self.seed ^ 821, c.pos.q as i64, c.pos.r as i64, c.since as i64);
            if roll < self.odds(Chance::SeedTakes) && self.diggable(c.pos) {
                self.plant(c.pos, c.fruit.kind);
                self.stats.beast_sown += 1;
            }
        }
    }

    /// Мягкая открытая земля, где ничего не стоит и не растёт.
    fn diggable(&self, hex: Hex) -> bool {
        let soft = |t: &crate::Tile| {
            t.plain() && t.heap.is_empty() && t.top().is_some_and(|c| matches!(c.matter, Matter::Turf | Matter::Clay))
        };
        self.tiles.get(&hex).is_some_and(soft)
            && !self.built_on(hex)
            && !self.is_fire(hex)
            && self.hoards.iter().all(|h| h.pos != hex)
            && !self.lined_at(hex)
    }

    // --- страх ---

    /// Что его здесь пугает: `Some(true)` — тень, `Some(false)` — люди.
    fn scare(&self, pos: Hex) -> Option<bool> {
        let nose = self.law(Law::BeastNose) as u32;
        if self.shades.iter().any(|s| s.pos.distance(pos) <= nose) {
            return Some(true);
        }
        let treads = |s: &crate::Settler| !s.asleep() && !s.path.is_empty() && s.pos.distance(pos) <= TREAD;
        (self.settlers.iter().any(treads) || self.din_at(pos).0 >= LOUD).then_some(false)
    }

    // --- жизнь ---

    fn beast_lives(&mut self, k: usize) {
        let now = self.tick;
        let (pace, hides) = (1.0 / self.law(Law::BeastHungers), self.law(Law::BeastHides) as u64);
        let b = &mut self.fauna.beasts[k];
        // Во сне голод почти не растёт.
        b.hunger = (b.hunger + if b.mood == Mood::Sleeps { 0.1 * pace } else { pace }).min(1.5);
        b.work = b.work.saturating_sub(1);
        let (id, pos, home, mood, work) = (b.id, b.pos, b.home, b.mood, b.work);
        let turn = |every: u64| (now + id as u64).is_multiple_of(every);
        let lit = self.is_safe(pos);
        if turn(PERK)
            && !matches!(mood, Mood::Sleeps | Mood::Flees)
            && let Some(shade) = self.scare(pos)
        {
            let b = &mut self.fauna.beasts[k];
            b.wary_until = now + hides;
            if !matches!(mood, Mood::Hides | Mood::Alert) {
                b.settle(Mood::Alert, ALERT_TICKS);
                self.stats.beast_scares += 1;
                self.stats.beast_warned += shade as u32;
                return;
            }
        }
        match mood {
            Mood::Alert if work == 0 => self.bolt(k),
            Mood::Alert => {}
            Mood::Flees => {
                if turn(DASH) && !self.beast_steps(k) {
                    // Добежал или дороги нет: тогда попробует снова.
                    if pos == home { self.fauna.beasts[k].settle(Mood::Hides, 0) } else { self.bolt(k) }
                }
            }
            // Свет ушёл — домой, не раздумывая.
            _ if !lit && pos != home => self.bolt(k),
            Mood::Hides => {
                if now >= self.fauna.beasts[k].wary_until {
                    let next = if lit { Mood::Calm } else { Mood::Sleeps };
                    self.fauna.beasts[k].settle(next, 0);
                }
            }
            Mood::Sleeps => {
                if turn(PEEK) && lit && self.scare(pos).is_none() && self.beast_aim(k).is_some() {
                    self.fauna.beasts[k].settle(Mood::Calm, 0);
                }
            }
            _ if work > 0 => {}
            Mood::Eats => self.swallow(k),
            Mood::Digs => self.bury_cache(k),
            Mood::Calm => {
                if self.fauna.beasts[k].aim.is_none() {
                    return self.set_out(k);
                }
                if turn(STEP) && !self.beast_steps(k) {
                    self.beast_arrives(k);
                }
            }
        }
    }

    /// Шаг по намеченному. `false` — шагать некуда.
    fn beast_steps(&mut self, k: usize) -> bool {
        let Some(&next) = self.fauna.beasts[k].path.last() else { return false };
        let calm = self.fauna.beasts[k].mood == Mood::Calm;
        if !self.treadable(next) || (calm && !self.is_safe(next)) {
            self.fauna.beasts[k].path.clear();
            return false;
        }
        let b = &mut self.fauna.beasts[k];
        b.pos = next;
        b.path.pop();
        true
    }

    /// В нору. Домой бегут и по тёмной земле, пока она ещё есть.
    fn bolt(&mut self, k: usize) {
        let (pos, home) = (self.fauna.beasts[k].pos, self.fauna.beasts[k].home);
        let came = self.scurry(pos, 2 * RANGE, false);
        let b = &mut self.fauna.beasts[k];
        b.settle(Mood::Flees, 0);
        b.path = trace(&came, pos, home);
        if b.path.is_empty() && pos != home {
            // Дороги нет: стоит и ждёт, пока найдётся.
            b.settle(Mood::Alert, 40);
        }
    }

    fn treadable(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_some_and(|t| t.terrain.passable() || t.bridge.is_some())
            && self.is_dry(hex)
            && !self.is_fire(hex)
            && !self.blocked(hex)
    }

    /// Докуда отсюда добежать: откуда пришёл и сколько шагов.
    fn scurry(&self, from: Hex, limit: u32, lit: bool) -> HexMap<(Hex, u32)> {
        let mut came = HexMap::from_iter([(from, (from, 0))]);
        let mut queue = VecDeque::from([(from, 0)]);
        while let Some((hex, d)) = queue.pop_front() {
            for next in hex.neighbors() {
                if d < limit && !came.contains_key(&next) && self.treadable(next) && (!lit || self.is_safe(next)) {
                    came.insert(next, (hex, d + 1));
                    queue.push_back((next, d + 1));
                }
            }
        }
        came
    }

    /// Решает, чем заняться, и идёт.
    fn set_out(&mut self, k: usize) {
        let (pos, home) = (self.fauna.beasts[k].pos, self.fauna.beasts[k].home);
        match self.beast_aim(k) {
            Some((Aim::Rest, _)) => self.fauna.beasts[k].settle(Mood::Eats, EAT_TICKS),
            Some((aim, path)) => {
                let b = &mut self.fauna.beasts[k];
                (b.aim, b.path) = (Some(aim), path);
            }
            None if pos == home => self.fauna.beasts[k].settle(Mood::Sleeps, 0),
            None => {
                let came = self.scurry(pos, 2 * RANGE, true);
                let path = trace(&came, pos, home);
                if path.is_empty() {
                    return self.bolt(k);
                }
                let b = &mut self.fauna.beasts[k];
                (b.aim, b.path) = (Some(Aim::Rest), path);
            }
        }
    }

    /// Что ему сейчас нужнее. `Rest` здесь — съесть то, что уже за щеками.
    fn beast_aim(&self, k: usize) -> Option<(Aim, Vec<Hex>)> {
        let b = &self.fauna.beasts[k];
        let hungry = b.hunger >= PECKISH;
        let came = self.scurry(b.pos, 2 * RANGE, true);
        let near = |h: Hex, range: u32| came.get(&h).filter(|_| h.distance(b.home) <= range).map(|c| c.1);
        let stored = self.fauna.caches.iter().filter(|c| c.pos.distance(b.home) <= BURY_RANGE).count();
        let room = stored < self.law(Law::BeastStores) as usize;
        if b.cheeks.is_some() {
            if hungry || !room {
                return Some((Aim::Rest, Vec::new()));
            }
            let taken = |h: Hex| h == b.home || self.fauna.caches.iter().any(|c| c.pos == h);
            let spots = came.iter().filter(|(h, _)| near(**h, BURY_RANGE).is_some() && !taken(**h));
            let spot = spots.filter(|(h, _)| self.diggable(**h)).map(|(h, c)| (c.1, h.q, h.r)).min();
            return Some(match spot {
                Some((_, q, r)) => (Aim::Bury(Hex::new(q, r)), trace(&came, b.pos, Hex::new(q, r))),
                None => (Aim::Rest, Vec::new()),
            });
        }
        if !hungry && !room {
            return None;
        }
        // Самое близкое; у запаса люди, и туда идут, когда рядом пусто.
        let mut best: Option<((u32, i32, i32), Aim)> = None;
        let mut offer = |h: Hex, extra: u32, aim: Aim| {
            if let Some(d) = near(h, RANGE)
                && best.as_ref().is_none_or(|x| (d + extra, h.q, h.r) < x.0)
            {
                best = Some(((d + extra, h.q, h.r), aim));
            }
        };
        self.fauna.scraps.iter().for_each(|s| offer(s.pos, 0, Aim::Scrap(s.pos)));
        for (&h, c) in &came {
            if c.1 <= 2 * RANGE && self.low_fruit(h).is_some() {
                offer(h, 0, Aim::Crop(h));
            }
        }
        for y in self.yards() {
            for h in y.pos.neighbors() {
                offer(h, SHY, Aim::Store(y.pos));
            }
        }
        if hungry {
            self.fauna.caches.iter().for_each(|c| offer(c.pos, SHY / 2, Aim::Cache(c.pos)));
        }
        let ((_, q, r), aim) = best?;
        Some((aim, trace(&came, b.pos, Hex::new(q, r))))
    }

    /// Плод, до которого он дотянется: на земле или на кусте, и чтобы влез в щёки.
    fn low_fruit(&self, hex: Hex) -> Option<Fruit> {
        let crop = self.tiles.get(&hex)?.harvest().filter(|c| matches!(c.place, Place::Bush | Place::Ground))?;
        crop.fruits().map(|f| f.0).find(|f| f.size != Size::Big)
    }

    /// Дошёл: берёт, что нашёл, или роет.
    fn beast_arrives(&mut self, k: usize) {
        let b = &self.fauna.beasts[k];
        let (pos, aim) = (b.pos, b.aim);
        let found = match aim {
            Some(Aim::Bury(hex)) if hex == pos => {
                return self.fauna.beasts[k].settle(Mood::Digs, DIG_TICKS);
            }
            Some(Aim::Scrap(hex)) if hex == pos => {
                let at = self.fauna.scraps.iter().position(|s| s.pos == pos);
                at.map(|n| self.fauna.scraps.swap_remove(n)).map(|s| {
                    self.stats.beast_scraps += 1;
                    Fruit { kind: s.kind, size: Size::Small, state: State::Wilted }
                })
            }
            Some(Aim::Cache(hex)) if hex == pos => {
                let at = self.fauna.caches.iter().position(|c| c.pos == pos);
                at.map(|n| self.fauna.caches.swap_remove(n).fruit)
            }
            Some(Aim::Crop(hex)) if hex == pos => self.low_fruit(pos).inspect(|&f| {
                self.nibble(pos, f);
                self.stats.beast_picked += 1;
            }),
            Some(Aim::Store(fire)) if fire.distance(pos) <= 1 => self.pilfer(fire),
            _ => None,
        };
        let b = &mut self.fauna.beasts[k];
        // Набил щёки или осмотрелся: посидит и решит дальше.
        b.settle(Mood::Calm, 20);
        b.cheeks = found.or(b.cheeks);
    }

    /// Один плод с куста или с земли.
    fn nibble(&mut self, hex: Hex, fruit: Fruit) {
        let Some(tile) = self.tiles.get_mut(&hex) else { return };
        let Some(crop) = &mut tile.crop else { return };
        let left = &mut crop.left[fruit.size as usize];
        *left = left.saturating_sub(1);
        if crop.count() == 0 {
            tile.growth = 0;
            if !crop.perennial() {
                (tile.crop, tile.sown, tile.sower) = (None, false, None);
            }
        }
    }

    /// Стащить один плод из кучи у костра. Из ямы и последнее не берёт: куча должна быть большой.
    fn pilfer(&mut self, fire: Hex) -> Option<Fruit> {
        let before = self.visit(fire);
        let plenty = self.meals() > self.folk() as f32 * self.law(Law::BeastDares);
        let small = |i: &Item| matches!(i, Item::Fruit(f) if f.size != Size::Big && f.state != State::Rotten);
        let item = Item::foods().filter(small).filter(|&i| plenty && self.loose(i) > 0);
        let item = item.max_by_key(|&i| (self.loose(i), i.index()));
        if let Some(item) = item {
            *self.stock_mut(item) -= 1;
            self.stats.beast_stolen += 1;
            let line =
                if self.beast_named() { "Щекан, это же наше!" } else { "Эй, это же наше!" };
            let until = self.tick + 40;
            let sees = |s: &&mut crate::Settler| !s.asleep() && s.speech.is_none() && s.pos.distance(fire) <= SIGHT;
            if let Some(s) = self.settlers.iter_mut().find(sees) {
                s.speech = Some((line, until));
            }
        }
        self.visit(before);
        item.and_then(|i| if let Item::Fruit(f) = i { Some(f) } else { None })
    }

    fn swallow(&mut self, k: usize) {
        let b = &mut self.fauna.beasts[k];
        let worth = b.cheeks.take().map_or(0.0, |f| if f.size == Size::Small { 0.6 } else { 1.0 });
        b.hunger = (b.hunger - worth).max(0.0);
        b.settle(Mood::Calm, 60);
        let home = b.home;
        self.fauna.dens.iter_mut().filter(|d| d.pos == home).for_each(|d| d.fed += 1);
        self.stats.beast_meals += 1;
    }

    fn bury_cache(&mut self, k: usize) {
        let (pos, since) = (self.fauna.beasts[k].pos, self.tick);
        self.fauna.beasts[k].settle(Mood::Calm, 40);
        if self.diggable(pos)
            && let Some(fruit) = self.fauna.beasts[k].cheeks.take()
        {
            self.fauna.caches.push(Cache { pos, fruit, since });
            self.stats.beast_hid += 1;
        }
    }

    // --- люди его видят ---

    /// Зверька замечают те, кто рядом и не в беде. Имя ему дают за щёки.
    fn meet_beasts(&mut self) {
        if !self.tick.is_multiple_of(10) {
            return;
        }
        let out: Vec<(Hex, bool)> = (self.fauna.beasts.iter())
            .filter(|b| !matches!(b.mood, Mood::Hides | Mood::Sleeps))
            .map(|b| (b.pos, b.cheeks.is_some()))
            .collect();
        for (at, full) in out {
            for i in 0..self.settlers.len() {
                let s = &self.settlers[i];
                let idle = !s.asleep() && s.speech.is_none() && self.is_safe(s.pos) && s.pos.distance(at) <= SIGHT;
                if !idle {
                    continue;
                }
                let (id, name) = (s.id, s.name);
                let new = !self.fauna.met.contains(&id);
                let names = full && !self.beast_named();
                if !new && !names {
                    continue;
                }
                let line = match () {
                    _ if names && !new => "Щёки-то набил! Щекан, да и только",
                    _ if self.beast_met() => "И правда, зверёк!",
                    _ => "Гляди, тут кто-то живёт!",
                };
                if new {
                    self.fauna.met.push(id);
                    self.settlers[i].feel(("кто-то живой рядом", 3.0), self.tick + FEELING_TICKS);
                } else {
                    self.fauna.namers.push(id);
                }
                // Кто видит его, когда имя уже есть, тот его и знает.
                if self.beast_named() && !self.fauna.namers.contains(&id) {
                    self.fauna.namers.push(id);
                }
                self.settlers[i].speech = Some((line, self.tick + 40));
                self.log(format!("{name}: «{line}»"));
            }
        }
    }
}

/// Дорога от `from` до `to` в обратном порядке, без первого гекса.
fn trace(came: &HexMap<(Hex, u32)>, from: Hex, to: Hex) -> Vec<Hex> {
    let mut path = Vec::new();
    let mut at = to;
    while at != from {
        let Some(&(back, _)) = came.get(&at) else { return Vec::new() };
        path.push(at);
        at = back;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Shade;

    const HOME: Hex = Hex::new(3, 0);

    /// Ровный двор без людей, один зверёк у своей норы.
    fn yard() -> World {
        let mut world = World::new(1);
        world.settlers.clear();
        world.lamps[0].fuel = 40.0;
        world.relight();
        for h in Hex::ORIGIN.neighbors().into_iter().chain(world.safe.iter().copied().collect::<Vec<_>>()) {
            let tile = world.tiles.get_mut(&h).unwrap();
            (tile.terrain, tile.crop, tile.logs, tile.pelts) = (Terrain::Grass, None, 0, 0);
            tile.heap.clear();
            tile.soils = vec![crate::Cube { matter: Matter::Turf, grade: 0 }];
        }
        world.relight();
        world.yard.stock.fill(0);
        world.fauna = Fauna { found: vec![HOME], ..Fauna::default() };
        world.tend_beasts();
        world.fauna.beasts[0].hunger = 0.0;
        world
    }

    fn pass(world: &mut World, ticks: u32) {
        for _ in 0..ticks {
            world.tick += 1;
            world.tend_beasts();
        }
    }

    #[test]
    fn it_freezes_and_bolts_home_when_a_shade_is_near() {
        let mut world = yard();
        let b = &mut world.fauna.beasts[0];
        (b.pos, b.mood) = (Hex::new(1, 1), Mood::Calm);
        world.shades.push(Shade::new(1, Hex::new(4, 1)));
        pass(&mut world, PERK as u32);
        assert_eq!(world.beasts()[0].mood, Mood::Alert, "сперва замирает: это видно");
        pass(&mut world, 60);
        let b = &world.beasts()[0];
        assert_eq!((b.pos, b.mood), (HOME, Mood::Hides));
        pass(&mut world, 2_000);
        assert_eq!(world.beasts()[0].mood, Mood::Hides, "пока тень рядом, не высунется");
        world.shades.clear();
        pass(&mut world, 500);
        assert_ne!(world.beasts()[0].mood, Mood::Hides);
        assert_eq!(world.stats.beast_warned, 1);
    }

    #[test]
    fn it_gathers_scraps_hides_some_and_eats_when_hungry() {
        let mut world = yard();
        let kind = Kind::all().next().unwrap();
        let litter = |w: &mut World| (0..8).for_each(|k| w.litter(Hex::new(2, k % 3), kind));
        litter(&mut world);
        pass(&mut world, 1_200);
        let stores = world.law(Law::BeastStores) as usize;
        assert_eq!(world.caches().len(), stores, "сытый прячет, но не без конца");
        assert!(world.caches().iter().all(|c| c.pos.distance(HOME) <= BURY_RANGE && c.pos != HOME));
        assert_eq!(world.scraps().len(), 8 - stores);
        world.fauna.beasts[0].hunger = 1.0;
        pass(&mut world, 400);
        assert_eq!(world.stats.beast_meals, 1);
        world.fauna.scraps.clear();
        world.fauna.beasts[0].hunger = 1.0;
        pass(&mut world, 400);
        assert_eq!((world.stats.beast_meals, world.caches().len()), (2, stores - 1), "своё достаёт, когда пусто");
    }

    #[test]
    fn it_takes_only_from_plenty_and_never_from_the_pit() {
        let mut world = yard();
        world.spawn(Hex::new(-5, 0));
        let kind = Kind::all().find(|&k| {
            let s = &world.settlers[0];
            world.meals_for(s) == 0.0
                && world.would_eat(s, Item::Fruit(Fruit { kind: k, size: Size::Plain, state: State::Fresh }))
        });
        let item = Item::Fruit(Fruit { kind: kind.unwrap(), size: Size::Plain, state: State::Fresh });
        *world.stock_mut(item) = 1;
        assert!(world.pilfer(Hex::ORIGIN).is_none(), "последнее не берёт");
        *world.stock_mut(item) = 40;
        assert!(world.pilfer(Hex::ORIGIN).is_some());
        assert_eq!(world.stock(item), 39);
        world.give_pit(Hex::new(2, -1));
        world.keep(item, 39);
        assert!(world.pilfer(Hex::ORIGIN).is_none(), "в яму не лезет");
    }

    #[test]
    fn it_lives_only_by_the_light_and_goes_with_the_land() {
        let mut world = yard();
        let kind = Kind::all().next().unwrap();
        for k in 0..6 {
            world.litter(Hex::new(k, 0), kind);
        }
        for _ in 0..600 {
            pass(&mut world, 1);
            assert!(world.beasts().iter().all(|b| world.is_safe(b.pos)));
        }
        world.lamps[0].fuel = 0.0;
        world.relight();
        pass(&mut world, 200);
        let b = &world.beasts()[0];
        assert_eq!((b.pos, b.mood), (HOME, Mood::Sleeps), "в темноте сидит в норе");
        world.tiles.remove(&HOME);
        pass(&mut world, 1);
        assert!(world.beasts().is_empty() && world.dens().is_empty());
    }

    #[test]
    fn a_den_grows_with_food_but_not_past_three_and_nothing_is_built_on_it() {
        let mut world = yard();
        assert!(!world.vacant(HOME));
        for _ in 0..10 {
            world.fauna.dens[0].fed = 100;
            pass(&mut world, 1);
        }
        assert_eq!(world.beasts().len(), LITTER_MAX);
    }

    #[test]
    fn people_meet_it_and_name_it_for_its_cheeks() {
        let mut world = yard();
        world.spawn(Hex::new(1, 0));
        let fruit = Fruit { kind: Kind::all().next().unwrap(), size: Size::Small, state: State::Fresh };
        let b = &mut world.fauna.beasts[0];
        (b.pos, b.mood, b.work) = (Hex::new(2, 0), Mood::Calm, 500);
        pass(&mut world, 10);
        assert!(world.beast_met() && !world.beast_named());
        world.settlers[0].speech = None;
        world.fauna.beasts[0].cheeks = Some(fruit);
        pass(&mut world, 10);
        assert!(world.beast_named());
        world.settlers.clear();
        assert!(!world.beast_met() && !world.beast_named(), "забыли все — забыто и имя");
    }
}
