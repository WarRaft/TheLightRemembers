//! Роюн: зверь по колено человеку, который всё время роет.
//!
//! Живёт он по тем же законам, что и щекан: только на свету, в лёжке, которую открыл свет. На людей он не охотится,
//! его ведёт запах еды. Сильнее всего пахнет куча гнили, потом всё, что лежит или неглубоко зарыто: огрызки, упавшие
//! плоды, клады, запасы щекана, посаженное. Росток он не ест, но выворачивает, пока ищет.
//!
//! Открытого огня он боится, и с факелом его прогонит кто угодно. А кто подошёл вплотную без огня или застал его
//! в лёжке, на того он сперва поднимает щетину и, если тот не отступит, бросается: сбивает с ног и может поранить клыком.

use std::collections::VecDeque;

use crate::beast::trace;
use crate::fruit::Place;
use crate::lore::Truth;
use crate::neighbour::BAIT_FILLS;
use crate::odds::{Chance, Glimpse, Law};
use crate::ring::KNOCKED;
use crate::soil::Matter;
use crate::tale::Outcome;
use crate::{Fruit, Goal, Hex, HexMap, Item, Kind, Settler, Terrain, World, noise};

/// Сколько тиков на шаг: вразвалку и со всех ног.
const STEP: u64 = 7;
const DASH: u64 = 3;
/// Как часто оглядывается.
const PERK: u64 = 4;
/// Сколько тиков роет, чтобы достать одно, и сколько стоит, если всё вокруг занято людьми.
const ROOT_TICKS: u32 = 90;
const WAITS_TICKS: u32 = 60;
const CHARGE_TICKS: u32 = 8;
/// Насколько насыщает одно найденное. 1 — от сытости до голода.
const MORSEL: f32 = 0.28;
const FULL: f32 = 0.15;
/// С такого голода его будит запах гнили.
const LURED: f32 = 0.5;
/// Две лёжки ближе этого не бывают.
const APART: u32 = 12;
/// Насколько дальше от носа кажется остальная еда, чем куча гнили, и как близко от лёжки он роет просто так.
const FRESHER: u32 = 6;
const DEEPER: u32 = 9;
const WILD: u32 = 3;
/// Глубже этого в воду не полезет.
const SHALLOW: u32 = 2;
/// Росток выше этого уже не вывернуть.
pub(crate) const ROOTED: u8 = 50;
/// С какого расстояния он замечает, кто его гонит.
const NOTICES: u32 = 6;
/// С какого расстояния его замечают и видят, что он натворил.
pub(crate) const SIGHT: u32 = 4;
const CLOSE: u32 = 2;
/// Рана от клыка и сколько в ней сразу грязи.
const TUSK: f32 = 26.0;
const FROM_TUSK: f32 = 0.5;
/// Сколько тиков сбитый сидит на земле и сколько не возвращается к делу тот, кто отступил.
const FLOORED: u32 = 45;
const YIELDS: u64 = 200;
/// Сколько ещё стоит, зажмурившись, когда рука ушла.
const BASK_TICKS: u32 = 20;
/// Сколько помнят, где лежала куча.
const RECALLS: u64 = 12_000;
const FEELING_TICKS: u64 = 1_500;

/// Чем роюн занят. Каждое видно по позе.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temper {
    Calm,
    Roots,
    /// Щетина дыбом, рыло к земле: сейчас бросится.
    Bristles,
    Charges,
    Flees,
    Sleeps,
    /// Подставил бок и жмурится.
    Basks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    Heap,
    /// Угощение, положенное нарочно.
    Bait,
    Scrap,
    Crop,
    Hoard,
    Cache,
    Bed,
    Pit,
    /// Вкусное за плетнём: подойти можно, а войти нет.
    Fence,
    /// Корешки у лёжки: когда больше ничего нет.
    Wild,
    Home,
}

#[derive(Clone, Debug)]
pub struct Rooter {
    pub id: u32,
    pub pos: Hex,
    pub home: Hex,
    pub temper: Temper,
    hunger: f32,
    work: u32,
    aim: Option<Aim>,
    /// Шаги в обратном порядке.
    path: Vec<Hex>,
    /// До какого тика не выйдет.
    wary_until: u64,
    /// Сколько раз его потревожили в лёжке.
    troubled: u32,
    /// Сколько раз за эту вылазку к нему подходили вплотную.
    vexed: u32,
    /// Насколько он уже привык к шуму.
    inured: f32,
    /// К каким плетням сегодня совался впустую.
    balked: Vec<Hex>,
    /// К кому привык и на кого держит обиду, от −1 до 1.
    pub(crate) ties: Vec<(u32, f32)>,
    /// Сколько нанюхался плесени и насколько от неё облез, от 0 до 1.
    pub(crate) mould: f32,
    pub(crate) mange: f32,
    /// Кто уже заметил, что он плешивый.
    pub(crate) pitied: Vec<u32>,
}

impl Rooter {
    /// Есть ли ему сейчас дело до еды.
    pub(crate) fn peckish(&self) -> bool {
        self.hunger > FULL
    }

    pub(crate) fn sate(&mut self, by: f32) {
        self.hunger = (self.hunger - by).max(0.0);
    }

    /// Стоит смирно, пока его чешут.
    pub(crate) fn bask(&mut self) {
        self.settle(Temper::Basks, BASK_TICKS);
    }

    fn settle(&mut self, temper: Temper, work: u32) {
        (self.temper, self.work, self.aim) = (temper, work, None);
        self.path.clear();
    }
}

/// Куча гнили: лежит на виду, плесневеет и понемногу уходит в землю.
#[derive(Clone, Copy, Debug)]
pub struct Heap {
    pub pos: Hex,
    /// Что вынесли последним.
    pub kind: Kind,
    pub n: u32,
    /// Сколько раз сюда выносили: во столько раз и темнее земля.
    loads: u8,
    since: u64,
    pub(crate) by: u32,
}

impl Heap {
    /// Что осталось от угощения, которое никто не съел.
    pub(crate) fn left(pos: Hex, kind: Kind, n: u32, since: u64, by: u32) -> Heap {
        Heap { pos, kind, n, loads: 1, since, by }
    }
}

/// Что он при этом испортил.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    Bed,
    Hoard,
    Pit,
    /// Разрытая куча гнили: не жаль, но видно, за чем он приходил.
    Heap,
}

/// Вывернутая земля.
#[derive(Clone, Debug)]
pub struct Rut {
    pub pos: Hex,
    pub since: u64,
    pub loss: Option<Loss>,
    seen: bool,
    /// Кто видел её ещё голой.
    pub(crate) saw: Vec<u32>,
}

#[cfg(test)]
impl Rut {
    pub(crate) fn fresh(pos: Hex, since: u64) -> Rut {
        Rut { pos, since, loss: None, seen: false, saw: Vec::new() }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Rooters {
    pub(crate) all: Vec<Rooter>,
    /// Лёжки на земле, которую свет открыл только что.
    pub(crate) found: Vec<Hex>,
    pub(crate) heaps: Vec<Heap>,
    pub(crate) ruts: Vec<Rut>,
    /// Где куча ушла в землю, чья она была и когда.
    sunk: Vec<(Hex, u32, u64)>,
    /// Угощения на земле и кто его кормил.
    pub(crate) baits: Vec<crate::neighbour::Bait>,
    pub(crate) fed: Vec<crate::neighbour::Fed>,
    met: Vec<u32>,
    namers: Vec<u32>,
    last: u32,
}

#[cfg(test)]
impl Rooters {
    pub(crate) fn meet(&mut self, id: u32) {
        self.met.push(id);
    }
}

#[cfg(test)]
impl Rooter {
    pub(crate) fn rouse(&mut self) {
        self.settle(Temper::Calm, 0);
    }
}

/// Есть ли лёжка на земле, которую свет открыл впервые: в зарослях.
pub(crate) fn lair(seed: u64, terrain: Terrain, roll: u64) -> bool {
    matches!(terrain, Terrain::Bush | Terrain::Tree | Terrain::Bamboo)
        && noise::hash01(roll, 7, 0, 0) < Law::RooterLairs.of(seed, 0)
}

impl World {
    pub fn rooters(&self) -> &[Rooter] {
        &self.fauna.rooters.all
    }

    pub fn heaps(&self) -> &[Heap] {
        &self.fauna.rooters.heaps
    }

    pub fn ruts(&self) -> &[Rut] {
        &self.fauna.rooters.ruts
    }

    /// Окрас у всех один на мир, 0..1.
    pub fn rooter_coat(&self) -> f32 {
        noise::hash01(self.seed ^ 827, 0, 0, 0)
    }

    pub fn rooter_met(&self) -> bool {
        self.fauna.rooters.met.iter().any(|&id| self.person(id).is_some())
    }

    pub(crate) fn rooter_known(&self, id: u32) -> bool {
        self.fauna.rooters.met.contains(&id)
    }

    /// Есть ли у него имя: его дают, увидев, как он роет.
    pub fn rooter_named(&self) -> bool {
        self.fauna.rooters.namers.iter().any(|&id| self.person(id).is_some())
    }

    /// Насколько куча заплесневела: 0 — только вынесли, 1 — вот-вот уйдёт в землю.
    pub fn mouldy(&self, h: &Heap) -> f32 {
        ((self.tick - h.since) as f32 / self.law(Law::RotSinks)).min(1.0)
    }

    /// Насколько свежи комья: 1 — только что вывернул, 0 — осели.
    pub fn loose_rut(&self, r: &Rut) -> f32 {
        (1.0 - (self.tick - r.since) as f32 / self.law(Law::EarthSettles)).max(0.0)
    }

    pub(crate) fn heaped(&self, hex: Hex) -> bool {
        self.heaps().iter().any(|h| h.pos == hex)
    }

    /// Возится ли роюн совсем рядом: мелкому зверьку лучше спрятаться.
    pub(crate) fn rooter_near(&self, hex: Hex) -> bool {
        self.rooters().iter().any(|r| r.temper != Temper::Sleeps && r.pos.distance(hex) <= CLOSE)
    }

    // --- куча гнили ---

    /// Вывалить гнилое. В той же куче оно только копится.
    pub(crate) fn heap_up(&mut self, i: usize, hex: Hex, item: Item, n: u32) -> bool {
        let Item::Fruit(Fruit { kind, .. }) = item else { return false };
        if !self.tiles.contains_key(&hex) {
            return false;
        }
        let (since, by) = (self.tick, self.settlers[i].id);
        match self.fauna.rooters.heaps.iter_mut().find(|h| h.pos == hex) {
            Some(h) => (h.kind, h.n, h.loads, h.by) = (kind, h.n + n, h.loads.saturating_add(1), by),
            None => self.fauna.rooters.heaps.push(Heap { pos: hex, kind, n, loads: 1, since, by }),
        }
        self.stats.heaps += 1;
        self.litter_by_yard(i, hex);
        true
    }

    /// Куча перепрела: земля под ней темнеет. Заметит это тот, кто её вынес, когда окажется рядом.
    fn sink_heaps(&mut self) {
        let (now, span) = (self.tick, self.law(Law::RotSinks));
        let heaps = std::mem::take(&mut self.fauna.rooters.heaps);
        for h in heaps {
            let Some(tile) = self.tiles.get_mut(&h.pos) else { continue };
            if ((now - h.since) as f32) < span {
                self.fauna.rooters.heaps.push(h);
                continue;
            }
            if let Some(top) = tile.soils.last_mut().filter(|c| c.matter == Matter::Turf && c.grade < 2) {
                top.grade = (top.grade + h.loads).min(2);
                self.stats.composted += 1;
                self.fauna.rooters.sunk.push((h.pos, h.by, now));
            }
        }
        for (pos, by, at) in std::mem::take(&mut self.fauna.rooters.sunk) {
            let Some(i) = self.settlers.iter().position(|s| s.id == by && !s.holds(Truth::Compost)) else { continue };
            let s = &self.settlers[i];
            if s.asleep() || !self.is_safe(pos) || s.pos.distance(pos) > SIGHT {
                if now - at < RECALLS && self.tiles.contains_key(&pos) {
                    self.fauna.rooters.sunk.push((pos, by, at));
                }
                continue;
            }
            self.witness(i, Truth::Compost);
            self.settlers[i].speech = Some(("От гнили земля потемнела!", now + 50));
        }
    }

    // --- жизнь ---

    pub(crate) fn tend_rooters(&mut self) {
        if self.tick.is_multiple_of(10) {
            self.sink_heaps();
            let (settles, now) = (self.law(Law::EarthSettles), self.tick);
            let tiles = &self.tiles;
            self.fauna.rooters.ruts.retain(|r| ((now - r.since) as f32) < settles && tiles.contains_key(&r.pos));
        }
        self.settle_lairs();
        for k in 0..self.fauna.rooters.all.len() {
            self.rooter_lives(k);
        }
        self.regrow_coats();
        self.meet_rooters();
        self.notice_bald();
        self.see_ruts();
        self.tend_fences();
        self.tend_neighbours();
    }

    fn settle_lairs(&mut self) {
        for home in std::mem::take(&mut self.fauna.rooters.found) {
            if self.den_at(home) || self.rooters().iter().any(|r| r.home.distance(home) < APART) {
                continue;
            }
            let id = self.fauna.rooters.last;
            self.fauna.rooters.last += 1;
            let hunger = noise::hash01(self.seed ^ 829, home.q as i64, home.r as i64, id as i64);
            let (temper, wary_until) = (Temper::Sleeps, self.tick);
            let r = Rooter {
                id,
                pos: home,
                home,
                temper,
                hunger,
                work: 0,
                aim: None,
                path: Vec::new(),
                wary_until,
                troubled: 0,
                vexed: 0,
                inured: 0.0,
                balked: Vec::new(),
                ties: Vec::new(),
                mould: 0.0,
                mange: 0.0,
                pitied: Vec::new(),
            };
            self.fauna.rooters.all.push(r);
        }
        // Нет земли — нет и зверя. А кто был снаружи, пока лёжка пропала, приминает траву в другом месте.
        let tiles = &self.tiles;
        let (stay, gone) =
            std::mem::take(&mut self.fauna.rooters.all).into_iter().partition(|r| tiles.contains_key(&r.pos));
        self.fauna.rooters.all = stay;
        let gone: Vec<Rooter> = gone;
        gone.iter().for_each(|r| self.miss_rooter(r));
        for k in 0..self.fauna.rooters.all.len() {
            let r = &self.fauna.rooters.all[k];
            let gone = !self.roams(r.home);
            // У огня и там, где покоя нет, он не живёт: ищет другое место.
            let unfit = self.too_bright(r.home) || r.troubled >= self.law(Law::RooterPatience) as u32;
            if !gone && !(unfit && self.tick.is_multiple_of(50) && r.temper == Temper::Sleeps) {
                continue;
            }
            let (pos, old) = (r.pos, r.home);
            let came = self.rove(pos, 2 * APART, |h| self.is_safe(h));
            let homely = |h: Hex| {
                self.settlers.iter().any(|s| s.pos.distance(h) <= CLOSE)
                    || self.furniture.iter().any(|f| f.pos.distance(h) <= CLOSE)
            };
            let fits = |h: Hex| self.vacant(h) && !self.too_bright(h) && !self.den_at(h) && h.distance(old) > CLOSE;
            let new = came.iter().filter(|(h, _)| fits(**h) && !homely(**h)).map(|(h, c)| (c.1, h.q, h.r)).min();
            if let Some((_, q, r)) = new {
                let beast = &mut self.fauna.rooters.all[k];
                (beast.home, beast.troubled) = (Hex::new(q, r), 0);
                self.stats.rooter_moves += 1;
                self.rooter_bolts(k);
            }
        }
    }

    /// Пройдёт ли он здесь: посуху и по мелкой воде, но не через плетень.
    fn roams(&self, hex: Hex) -> bool {
        let shallow = || !self.blocked(hex) && self.depth(hex).is_some_and(|d| d <= SHALLOW);
        !self.fenced(hex) && (self.treadable(hex) || shallow())
    }

    /// Горит ли рядом открытый огонь: костёр, воткнутый или чей-то факел. Лампа не в счёт.
    fn flame_near(&self, k: usize, hex: Hex) -> bool {
        self.fire_near(hex) || self.torch_near(k, hex)
    }

    /// На столько шагов к костру он уже не подойдёт, а дальше голод ведёт его прямо во двор.
    fn wary_of_fire(&self) -> u32 {
        Law::RooterFire.whole(self.seed, 0)
    }

    pub(crate) fn fire_near(&self, hex: Hex) -> bool {
        self.fire_within(hex, self.wary_of_fire())
    }

    fn fire_within(&self, hex: Hex, range: u32) -> bool {
        self.lamps.iter().any(|l| !l.oil && l.fuel > 0.0 && l.pos.distance(hex) <= range)
    }

    /// Там, где он спит, огня не должно быть и поодаль.
    fn too_bright(&self, hex: Hex) -> bool {
        self.fire_within(hex, self.wary_of_fire() + 2)
    }

    /// Факел идёт на него сам, поэтому страшен издали. В руках своего человека — нет.
    fn torch_near(&self, k: usize, hex: Hex) -> bool {
        let (range, r) = (self.wary_of_fire() + 1, &self.rooters()[k]);
        self.settlers.iter().any(|s| s.torch > 0 && !r.trusts(s.id) && !s.asleep() && s.pos.distance(hex) <= range)
    }

    /// Сколько тиков он грозит этому человеку, прежде чем броситься: обидчику вдвое меньше.
    pub(crate) fn rooter_warns(&self, r: &Rooter, id: u32) -> u32 {
        let warns = self.law(Law::RooterWarns) as u32;
        if r.resents(id) { warns / 2 } else { warns }
    }

    /// Кто из бодрых стоит так близко. Сбитого он больше не трогает, а своих не сторонится.
    fn crowding(&self, k: usize, hex: Hex, range: u32) -> Option<usize> {
        let r = &self.rooters()[k];
        let near = |s: &Settler| !r.trusts(s.id) && !s.asleep() && s.floored == 0 && s.pos.distance(hex) <= range;
        (0..self.settlers.len()).filter(|&i| near(&self.settlers[i])).min_by_key(|&i| {
            let s = &self.settlers[i];
            (s.pos.distance(hex), s.id)
        })
    }

    fn rove(&self, from: Hex, limit: u32, fits: impl Fn(Hex) -> bool) -> HexMap<(Hex, u32)> {
        let mut came = HexMap::from_iter([(from, (from, 0))]);
        let mut queue = VecDeque::from([(from, 0)]);
        while let Some((hex, d)) = queue.pop_front() {
            for next in hex.neighbors() {
                if d < limit && !came.contains_key(&next) && self.roams(next) && fits(next) {
                    came.insert(next, (hex, d + 1));
                    queue.push_back((next, d + 1));
                }
            }
        }
        came
    }

    fn rooter_lives(&mut self, k: usize) {
        let now = self.tick;
        let pace = 1.0 / self.law(Law::RooterHungers);
        let unlearns = 0.5f32.powf(1.0 / self.law(Law::RooterUnlearns));
        let r = &mut self.fauna.rooters.all[k];
        r.inured *= unlearns;
        r.hunger = (r.hunger + pace).min(1.5);
        r.work = r.work.saturating_sub(1);
        let (id, pos, home, temper, work) = (r.id, r.pos, r.home, r.temper, r.work);
        let turn = |every: u64| (now + id as u64).is_multiple_of(every);
        let (lit, lies) = (self.is_safe(pos), pos == home);
        if turn(PERK) && !matches!(temper, Temper::Flees | Temper::Charges) {
            // Из лёжки бежать некуда: там его можно только прижать.
            if !lies && self.flame_near(k, pos) {
                let torch = self.torch_near(k, pos);
                self.stats.rooter_driven += torch as u32;
                self.rooter_bolts(k);
                if torch {
                    self.rooter_resents(k, NOTICES);
                    self.guess_from_rooter(pos, Truth::RooterFire, Chance::RooterFlame, "Огня-то он боится!");
                }
                return;
            }
            if !lies && temper != Temper::Bristles && self.rooter_hears(k, self.din_at(pos).0) {
                return;
            }
            // Спящего будит только тот, кто на него наступил.
            let reach = if temper == Temper::Sleeps { 0 } else { 1 };
            if temper != Temper::Bristles
                && lit
                && let Some(i) = self.crowding(k, pos, reach)
            {
                let warns = self.rooter_warns(&self.rooters()[k], self.settlers[i].id);
                let r = &mut self.fauna.rooters.all[k];
                r.settle(Temper::Bristles, warns);
                r.troubled += lies as u32;
                r.vexed += 1;
                self.stats.rooter_bristles += 1;
                return self.cry_ware(pos);
            }
        }
        match temper {
            Temper::Bristles => {
                let close = self.crowding(k, pos, 1);
                let patience = self.law(Law::RooterPatience) as u32;
                match close {
                    // Отступили, но покоя тут всё равно нет: он уходит сам и дорогу больше не загораживает.
                    None if turn(PERK) && !lies && self.fauna.rooters.all[k].vexed >= patience => self.rooter_bolts(k),
                    // Отступили — он успокаивается, но ещё постоит.
                    None if turn(PERK) => self.fauna.rooters.all[k].settle(Temper::Calm, WAITS_TICKS / 2),
                    Some(i) if work == 0 => self.gore(k, i),
                    _ => {}
                }
            }
            Temper::Charges if work == 0 => self.rooter_bolts(k),
            Temper::Charges => {}
            Temper::Flees => {
                if turn(DASH) && !self.rooter_steps(k) {
                    if lies {
                        let hides = self.law(Law::RooterHides) as u64;
                        let r = &mut self.fauna.rooters.all[k];
                        r.settle(Temper::Sleeps, 0);
                        r.vexed = 0;
                        r.wary_until = now + hides;
                    } else {
                        self.rooter_bolts(k);
                    }
                }
            }
            _ if !lit && !lies => self.rooter_bolts(k),
            // Свой идёт почесать: он останавливается и ждёт.
            Temper::Calm | Temper::Roots if turn(PERK) && self.rooter_awaits(&self.rooters()[k]) => {
                self.fauna.rooters.all[k].bask();
            }
            Temper::Sleeps => {
                let r = &self.fauna.rooters.all[k];
                // Запах гнили будит раньше голода.
                let smells = 2 * self.law(Law::RooterSmells) as u32;
                let lured = self.heaps().iter().any(|h| h.pos.distance(home) <= smells)
                    || self.baits().iter().any(|b| 2 * b.pos.distance(home) <= smells);
                let wakes = r.hunger >= if lured { LURED } else { 1.0 };
                if turn(50) && lit && wakes && now >= r.wary_until && self.crowding(k, pos, CLOSE).is_none() {
                    self.fauna.rooters.all[k].settle(Temper::Calm, 0);
                }
            }
            _ if work > 0 => {}
            Temper::Basks if self.rooter_awaits(&self.rooters()[k]) => self.fauna.rooters.all[k].bask(),
            Temper::Basks => self.fauna.rooters.all[k].settle(Temper::Calm, 0),
            Temper::Roots => self.rooter_finds(k),
            Temper::Calm if self.fauna.rooters.all[k].aim.is_none() => self.rooter_sets_out(k),
            Temper::Calm => {
                if turn(STEP) && !self.rooter_steps(k) {
                    let aim = self.fauna.rooters.all[k].aim;
                    let found = aim.filter(|&a| self.unearths(a, pos));
                    let r = &mut self.fauna.rooters.all[k];
                    match found {
                        _ if aim == Some(Aim::Home) && lies => {
                            r.settle(Temper::Sleeps, 0);
                            r.balked.clear();
                            r.vexed = 0;
                        }
                        Some(_) => {
                            r.settle(Temper::Roots, ROOT_TICKS);
                            r.aim = found;
                        }
                        None => r.settle(Temper::Calm, WAITS_TICKS),
                    }
                }
            }
        }
    }

    /// Шаг по намеченному. `false` — шагать некуда или на дороге люди.
    fn rooter_steps(&mut self, k: usize) -> bool {
        let r = &self.fauna.rooters.all[k];
        let Some(&next) = r.path.last() else { return false };
        let calm = r.temper == Temper::Calm;
        if !self.roams(next) || calm && (!self.is_safe(next) || self.crowding(k, next, 1).is_some()) {
            self.fauna.rooters.all[k].path.clear();
            return false;
        }
        let r = &mut self.fauna.rooters.all[k];
        r.pos = next;
        r.path.pop();
        true
    }

    /// Домой со всех ног, лучше в обход огня.
    fn rooter_bolts(&mut self, k: usize) {
        let (pos, home) = (self.fauna.rooters.all[k].pos, self.fauna.rooters.all[k].home);
        let far = 3 * self.law(Law::RooterSmells) as u32;
        let mut path = trace(&self.rove(pos, far, |h| !self.flame_near(k, h)), pos, home);
        if path.is_empty() {
            path = trace(&self.rove(pos, far, |_| true), pos, home);
        }
        let r = &mut self.fauna.rooters.all[k];
        r.settle(Temper::Flees, 0);
        r.path = path;
    }

    /// Загремело или зазвенело: если он такое слышит со страхом, бежит, но с каждым разом боится меньше.
    pub(crate) fn rooter_hears(&mut self, k: usize, loud: f32) -> bool {
        let r = &self.fauna.rooters.all[k];
        let (pos, busy) = (r.pos, matches!(r.temper, Temper::Flees | Temper::Charges | Temper::Sleeps));
        if busy || !self.rooter_minds(r.inured, loud) {
            return false;
        }
        self.fauna.rooters.all[k].inured += self.law(Law::RooterInures);
        self.stats.rooter_startled += 1;
        self.rooter_resents(k, NOTICES);
        self.rooter_bolts(k);
        self.guess_from_rooter(pos, Truth::RooterDin, Chance::RooterNoise, "Шума испугался!");
        true
    }

    fn rooter_sets_out(&mut self, k: usize) {
        let r = &self.fauna.rooters.all[k];
        let (pos, home, hungry) = (r.pos, r.home, r.hunger > FULL);
        let smells = self.law(Law::RooterSmells) as u32;
        let quiet = |h: Hex| self.is_safe(h) && !self.flame_near(k, h) && self.crowding(k, h, 1).is_none();
        let came = self.rove(pos, 2 * smells, quiet);
        let near = |h: Hex, range: u32| came.get(&h).filter(|_| h.distance(home) <= range).map(|c| c.1);
        let balked = &self.fauna.rooters.all[k].balked;
        let pick = hungry.then(|| self.rooter_aim(home, smells, balked, &near)).flatten();
        let pick = pick.or_else(|| came.contains_key(&home).then_some((Aim::Home, home)));
        let Some((aim, hex)) = pick else {
            // Кругом люди: ждёт, пока разойдутся.
            return self.fauna.rooters.all[k].settle(Temper::Calm, WAITS_TICKS);
        };
        let path = trace(&came, pos, hex);
        let r = &mut self.fauna.rooters.all[k];
        (r.aim, r.path) = (Some(aim), path);
    }

    /// Что пахнет сильнее: ближнее, но куча гнили слышна дальше всего.
    fn rooter_aim(
        &self,
        home: Hex,
        smells: u32,
        balked: &[Hex],
        near: &impl Fn(Hex, u32) -> Option<u32>,
    ) -> Option<(Aim, Hex)> {
        let mut spots: Vec<(Aim, Hex, u32)> = Vec::new();
        spots.extend(self.heaps().iter().map(|h| (Aim::Heap, h.pos, 0)));
        spots.extend(self.baits().iter().map(|b| (Aim::Bait, b.pos, 0)));
        spots.extend(self.scraps().iter().map(|s| (Aim::Scrap, s.pos, FRESHER)));
        spots.extend(self.caches().iter().map(|c| (Aim::Cache, c.pos, FRESHER)));
        let food = self.hoards.iter().filter(|h| matches!(h.item, Item::Fruit(_)));
        spots.extend(food.map(|h| (Aim::Hoard, h.pos, FRESHER)));
        spots.extend(self.yards().filter_map(|y| y.pit.as_ref()).map(|p| (Aim::Pit, p.pos, DEEPER)));
        // Что за плетнём, пахнет не хуже: он обойдёт его и сунется с ближней стороны.
        let fences = self.fences().iter().filter(|f| self.fenced_food(f.pos) && !balked.contains(&f.pos));
        spots.extend(fences.flat_map(|f| f.pos.neighbors()).map(|h| (Aim::Fence, h, DEEPER)));
        for &h in self.tiles.keys().filter(|h| near(**h, smells).is_some()) {
            spots.extend([(Aim::Crop, h, FRESHER), (Aim::Bed, h, DEEPER)]);
            // Изрытое он второй раз не роет.
            if h.distance(home) <= WILD && h != home && self.ruts().iter().all(|r| r.pos != h) {
                spots.push((Aim::Wild, h, 100));
            }
        }
        let scored = spots.into_iter().filter_map(|(aim, h, far)| {
            // Гниль он чует вдвое дальше остального.
            let range = if aim == Aim::Heap { 2 * smells } else { smells };
            Some((near(h, range)? + far, h.q, h.r, aim as u8, aim))
        });
        let fits = scored.filter(|x| self.unearths(x.4, Hex::new(x.1, x.2)));
        fits.min_by_key(|x| (x.0, x.1, x.2, x.3)).map(|x| (x.4, Hex::new(x.1, x.2)))
    }

    /// Есть ли здесь то, за чем он шёл.
    fn unearths(&self, aim: Aim, hex: Hex) -> bool {
        let tile = self.tiles.get(&hex);
        match aim {
            Aim::Heap => self.heaped(hex),
            Aim::Bait => self.baits().iter().any(|b| b.pos == hex),
            Aim::Scrap => self.scraps().iter().any(|s| s.pos == hex),
            Aim::Cache => self.caches().iter().any(|c| c.pos == hex),
            Aim::Hoard => self.hoards.iter().any(|h| h.pos == hex && matches!(h.item, Item::Fruit(_))),
            Aim::Pit => self.pantry_at(hex).is_some(),
            Aim::Fence => hex.neighbors().into_iter().any(|h| self.fenced_food(h)),
            Aim::Crop => tile.and_then(|t| t.harvest()).is_some_and(|c| c.place == Place::Ground),
            Aim::Bed => tile.is_some_and(|t| t.young && t.sown && t.crop.is_some() && t.growth < ROOTED),
            Aim::Wild => self.diggable(hex) && tile.and_then(|t| t.top()).is_some_and(|c| c.matter == Matter::Turf),
            Aim::Home => false,
        }
    }

    /// У какого костра эта яма и что в ней лежит.
    fn pantry_at(&self, hex: Hex) -> Option<(Hex, Item)> {
        let yard = self.yards().find(|y| y.pit.as_ref().is_some_and(|p| p.pos == hex))?;
        yard.pit.as_ref()?.kept.iter().find(|x| x.1 > 0).map(|x| (yard.pos, x.0))
    }

    /// Докопался: съедает одно, а земля остаётся вывернутой.
    fn rooter_finds(&mut self, k: usize) {
        let r = &mut self.fauna.rooters.all[k];
        let (pos, aim) = (r.pos, r.aim);
        r.settle(Temper::Calm, 10);
        let Some(aim) = aim.filter(|&a| self.unearths(a, pos)) else { return };
        let mut loss = None;
        // В куче плесени тем больше, чем дольше она лежит.
        let mould = match aim {
            Aim::Heap => self.heaps().iter().find(|h| h.pos == pos).map_or(0.0, |h| self.mouldy(h)),
            Aim::Bait => self.bait_mould(pos),
            _ => 0.0,
        };
        match aim {
            Aim::Fence => {
                let behind: Vec<Hex> = pos.neighbors().into_iter().filter(|&h| self.fenced_food(h)).collect();
                self.fauna.rooters.all[k].balked.extend(&behind);
                return behind.into_iter().for_each(|h| self.thwarted(h));
            }
            Aim::Heap => {
                loss = Some(Loss::Heap);
                let heaps = &mut self.fauna.rooters.heaps;
                heaps.iter_mut().filter(|h| h.pos == pos).for_each(|h| h.n = h.n.saturating_sub(1));
                heaps.retain(|h| h.n > 0);
                self.stats.rooter_heaps += 1;
            }
            Aim::Bait => self.rooter_eats_bait(k, pos),
            Aim::Scrap => {
                let at = self.fauna.scraps.iter().position(|s| s.pos == pos);
                at.map(|n| self.fauna.scraps.swap_remove(n));
            }
            Aim::Cache => {
                let at = self.fauna.caches.iter().position(|c| c.pos == pos);
                at.map(|n| self.fauna.caches.swap_remove(n));
                self.stats.rooter_caches += 1;
            }
            Aim::Hoard => {
                if let Some(h) = self.hoards.iter_mut().find(|h| h.pos == pos) {
                    h.n -= 1;
                    loss = h.remembered().then_some(Loss::Hoard);
                }
                self.hoards.retain(|h| h.n > 0);
                self.stats.rooter_hoards += 1;
            }
            Aim::Pit => {
                if let Some((fire, item)) = self.pantry_at(pos) {
                    let before = self.visit(fire);
                    if self.kept(item) > 0 {
                        self.unkeep(item, 1);
                        *self.stock_mut(item) -= 1;
                        (loss, self.stats.rooter_pits) = (Some(Loss::Pit), self.stats.rooter_pits + 1);
                    }
                    self.visit(before);
                }
            }
            Aim::Crop => {
                let fruit = self.tiles.get(&pos).and_then(|t| t.harvest()).and_then(|c| c.fruits().next());
                if let Some((f, _)) = fruit {
                    self.nibble(pos, f);
                }
            }
            Aim::Bed => {
                if let Some(tile) = self.tiles.get_mut(&pos) {
                    loss = tile.sower.is_some().then_some(Loss::Bed);
                    tile.surface();
                }
                self.stats.rooter_beds += 1;
            }
            Aim::Wild => {}
            Aim::Home => return,
        }
        let r = &mut self.fauna.rooters.all[k];
        r.sate(if aim == Aim::Bait { BAIT_FILLS } else { MORSEL });
        self.stats.rooter_meals += 1;
        // С травы и из кучи он просто подбирает, остальное приходится выкапывать.
        if !matches!(aim, Aim::Scrap | Aim::Crop | Aim::Bait) {
            let ruts = &mut self.fauna.rooters.ruts;
            ruts.retain(|r| r.pos != pos);
            ruts.push(Rut { pos, since: self.tick, loss, seen: false, saw: Vec::new() });
            // Трава со взрытого места содрана, зато земля теперь рыхлая.
            if let Some(tile) = self.tiles.get_mut(&pos).filter(|t| t.top().is_some_and(|c| c.matter == Matter::Turf)) {
                tile.loosened = Some(self.tick);
                if tile.terrain == Terrain::Grass && tile.crop.is_none() {
                    tile.growth = 0;
                }
            }
        }
        match aim {
            Aim::Heap => self.guess_from_rooter(pos, Truth::RooterRot, Chance::RooterLure, "Он же на гнилое пришёл!"),
            Aim::Wild | Aim::Scrap | Aim::Bait => {}
            _ => self.guess_from_rooter(pos, Truth::RooterFinds, Chance::RooterShows, "Не зря рыл: там еда была!"),
        }
        if mould > 0.0 {
            self.breathe_mould(k, mould);
        }
    }

    // --- бросок ---

    /// Не отступили: сбивает с ног и может задеть клыком. Все, кто это видел, поднятой щетины уже не проспят.
    fn gore(&mut self, k: usize, i: usize) {
        let now = self.tick;
        let at = self.settlers[i].pos;
        let r = &mut self.fauna.rooters.all[k];
        r.settle(Temper::Charges, CHARGE_TICKS);
        // Проскочил вперёд, туда, где стоял человек.
        r.pos = at;
        self.stats.rooter_charges += 1;
        self.learn_bristles(i);
        self.rethink(i);
        let s = &mut self.settlers[i];
        s.floored = FLOORED;
        s.speech = Some(("Ой! С ног сбил!", now + 50));
        s.feel(("зверь сбил с ног", -5.0), now + FEELING_TICKS);
        s.regard_rooter(-0.5);
        let bare = (1.0 - s.garments.iter().map(|g| g.kind.armor()).sum::<f32>()).max(0.0);
        let (id, name) = (s.id, s.name);
        let roll = noise::hash01(self.seed ^ 839, now as i64, id as i64, 0);
        let torn = roll < self.odds(Chance::RooterTusk) * bare;
        if torn {
            self.hurt(i, TUSK, FROM_TUSK);
            self.stats.rooter_gored += 1;
            self.settlers[i].speech = Some(("Ай! Клыком задел!", now + 50));
        }
        self.touch_rooter(k, i, KNOCKED * bare);
        self.live_openly(i, Outcome::Gored);
        let who = if self.rooter_named() { "роюн" } else { "зверь" };
        let how = if torn { "сбивает с ног и ранит клыком" } else { "сбивает с ног" };
        self.log(format!("{name}: {who} {how}"));
    }

    /// Щетина дыбом: кто видел, чем это кончается, отступает.
    pub(crate) fn weigh_yield(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let angry = |r: &&Rooter| r.temper == Temper::Bristles && r.pos.distance(s.pos) <= 1;
        if s.holds(Truth::RooterBristles)
            && let Some(r) = self.rooters().iter().find(angry)
        {
            options.push((Goal::Yield(r.id), 4.5));
        }
    }

    /// Куда от него отойти: ближайшее светлое место в трёх шагах от него.
    pub(crate) fn way_off(&self, s: &Settler, id: u32) -> Option<Hex> {
        let r = self.rooters().iter().find(|r| r.id == id)?;
        let ring = s.pos.neighbors().into_iter().flat_map(|h| h.neighbors()).flat_map(|h| h.neighbors());
        let fits = |h: &Hex| h.distance(r.pos) >= 3 && self.is_safe(*h) && self.treadable(*h);
        ring.filter(fits).min_by_key(|h| (h.distance(s.pos), h.q, h.r))
    }

    /// Отходит, и дело, за которым пришёл, пока подождёт.
    pub(crate) fn gives_way(&mut self, i: usize) {
        self.stats.rooter_yields += 1;
        let s = &mut self.settlers[i];
        if s.goal.leisurely() {
            s.given_up.push((s.goal, self.tick + YIELDS));
        }
        s.speech = Some(("Тише, тише… Ухожу", self.tick + 40));
    }

    // --- люди его видят ---

    fn meet_rooters(&mut self) {
        if !self.tick.is_multiple_of(10) {
            return;
        }
        let out: Vec<(Hex, bool)> = (self.rooters().iter())
            .filter(|r| r.temper != Temper::Sleeps)
            .map(|r| (r.pos, r.temper == Temper::Roots))
            .collect();
        for (at, roots) in out {
            if roots {
                self.mark_dig(at);
            }
            for i in self.beast_watchers(at, |_| SIGHT) {
                if self.settlers[i].speech.is_some() {
                    continue;
                }
                let (id, name) = (self.settlers[i].id, self.settlers[i].name);
                let (new, known) = (!self.fauna.rooters.met.contains(&id), self.rooter_met());
                let named = self.rooter_named();
                if !new && (named || !roots) {
                    continue;
                }
                let line = match () {
                    _ if !new => "Всё роет и роет. Роюн какой-то!",
                    _ if known => "Ну и рыло! Здоровый!",
                    _ => "Гляди, какой зверь!",
                };
                if new {
                    self.fauna.rooters.met.push(id);
                }
                if (!new || named) && !self.fauna.rooters.namers.contains(&id) {
                    self.fauna.rooters.namers.push(id);
                }
                self.settlers[i].speech = Some((line, self.tick + 40));
                self.log(format!("{name}: «{line}»"));
            }
        }
    }

    /// Разрытую кучу гнили каждый замечает один раз. Кто уже видел зверя, может понять, кто здесь был и зачем.
    fn see_dug_heap(&mut self, k: usize) {
        let odds = self.odds(Chance::RooterLure);
        for i in self.beast_watchers(self.ruts()[k].pos, |_| SIGHT) {
            let id = self.settlers[i].id;
            let saw = &mut self.fauna.rooters.ruts[k].saw;
            if saw.contains(&id) {
                continue;
            }
            saw.push(id);
            let news = self.fauna.rooters.met.contains(&id) && self.settlers[i].lacks(Truth::RooterRot);
            if news && self.dawns(i, Glimpse::Truth(Truth::RooterRot), odds) {
                self.discover(i, Truth::RooterRot, "глядя на разрытую кучу");
                self.settlers[i].speech = Some(("Кучу разрыли! Это он на гнилое ходит", self.tick + 50));
            }
        }
    }

    /// Вывернутую грядку, клад и яму замечают и огорчаются.
    fn see_ruts(&mut self) {
        if !self.tick.is_multiple_of(10) {
            return;
        }
        for k in 0..self.ruts().len() {
            self.heed_regrowth(k);
            let Rut { pos, loss, seen, .. } = self.ruts()[k];
            if loss == Some(Loss::Heap) {
                self.see_dug_heap(k);
                continue;
            }
            let Some(loss) = loss.filter(|_| !seen) else { continue };
            let Some(&i) = self.beast_watchers(pos, |_| CLOSE).first() else { continue };
            self.fauna.rooters.ruts[k].seen = true;
            // Кто его уже видел за работой, понимает, чьих это рук дело.
            let met = self.fauna.rooters.met.contains(&self.settlers[i].id);
            let (line, feeling) = match loss {
                Loss::Bed => ("Грядку вывернули!", "грядка вывернута"),
                Loss::Hoard => ("Припрятанное вырыли!", "припрятанное вырыто"),
                Loss::Pit | Loss::Heap => ("Кто-то рылся в яме!", "в яме рылись"),
            };
            let s = &mut self.settlers[i];
            s.speech = Some((line, self.tick + 50));
            s.feel((feeling, -4.0), self.tick + FEELING_TICKS);
            // Своя потеря учит сразу.
            if met && s.lacks(Truth::RooterFinds) {
                self.discover(i, Truth::RooterFinds, "глядя на рытвину");
            }
            if met {
                if loss == Loss::Bed {
                    self.live_openly(i, Outcome::Uprooted);
                }
                self.find_fault(i, pos);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fruit::{Size, State};
    use crate::{Cube, beast::Fauna};

    pub(crate) const HOME: Hex = Hex::new(6, 0);

    /// Ровный двор: лёжка на краю света, у костра один человек без факела.
    pub(crate) fn yard() -> World {
        let mut world = World::new(1);
        world.settlers.clear();
        world.lamps[0].fuel = 40.0;
        world.relight();
        for h in world.safe.iter().copied().collect::<Vec<_>>() {
            let tile = world.tiles.get_mut(&h).unwrap();
            (tile.terrain, tile.crop, tile.logs, tile.pelts) = (Terrain::Grass, None, 0, 0);
            tile.heap.clear();
            tile.soils = vec![Cube { matter: Matter::Turf, grade: 0 }];
        }
        world.relight();
        world.yard.stock.fill(0);
        world.hoards.clear();
        world.spawn(Hex::new(-2, 0));
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.speech) = (Hex::new(-2, 0), 0, None);
        s.garments.clear();
        world.fauna = Fauna::default();
        world.fauna.rooters.found.push(HOME);
        world.tend_rooters();
        world.fauna.rooters.all[0].hunger = 1.0;
        world
    }

    pub(crate) fn pass(world: &mut World, ticks: u32) {
        for _ in 0..ticks {
            world.tick += 1;
            world.tend_rooters();
        }
    }

    pub(crate) fn rot(world: &World) -> Item {
        let _ = world;
        Item::Fruit(Fruit { kind: Kind::all().next().unwrap(), size: Size::Plain, state: State::Rotten })
    }

    #[test]
    fn it_walks_past_scraps_to_a_heap_of_rot_and_leaves_turned_earth() {
        let mut world = yard();
        assert!(world.is_safe(HOME) && !world.flame_near(0, HOME), "лёжка на свету и поодаль от огня");
        let (heap, scrap) = (Hex::new(6, -3), Hex::new(6, -1));
        let item = rot(&world);
        world.heap_up(0, heap, item, 2);
        world.litter(scrap, Kind::all().next().unwrap());
        pass(&mut world, 400);
        assert!(world.stats.rooter_heaps > 0, "{:?}", world.rooters());
        assert!(world.ruts().iter().any(|r| r.pos == heap));
    }

    #[test]
    fn with_nothing_to_find_it_stays_near_its_lair_and_sleeps_when_full() {
        let mut world = yard();
        for _ in 0..3_000 {
            pass(&mut world, 1);
            assert!(world.rooters()[0].pos.distance(HOME) <= WILD);
        }
        assert_eq!(world.rooters()[0].temper, Temper::Sleeps);
        assert!(!world.ruts().is_empty());
    }

    #[test]
    fn it_turns_out_a_seedling_but_not_a_grown_bush() {
        let mut world = yard();
        let (young, old) = (Hex::new(6, -2), Hex::new(5, 1));
        for h in [young, old] {
            world.plant(h, Kind::all().next().unwrap());
            world.tiles.get_mut(&h).unwrap().sower = Some((world.settlers[0].id, false));
        }
        world.tiles.get_mut(&old).unwrap().growth = 80;
        pass(&mut world, 600);
        assert!(world.tiles[&young].crop.is_none() && world.tiles[&old].crop.is_some());
        assert_eq!(world.stats.rooter_beds, 1);
        world.settlers[0].pos = young;
        world.settlers[0].speech = None;
        world.fauna.rooters.all.clear();
        pass(&mut world, 10);
        assert_eq!(world.settlers[0].speech.map(|s| s.0), Some("Грядку вывернули!"));
    }

    #[test]
    fn it_digs_up_what_was_put_by() {
        let mut world = yard();
        let hex = Hex::new(6, -2);
        let Item::Fruit(f) = rot(&world) else { unreachable!() };
        let food = Item::Fruit(Fruit { state: State::Fresh, ..f });
        world.settlers[0].pos = hex;
        world.settlers[0].carry = Some((food, 1));
        assert!(world.bury_hoard(0, food, 1, hex));
        world.settlers[0].pos = Hex::new(-2, 0);
        pass(&mut world, 600);
        assert!(world.hoards.is_empty());
        assert_eq!(world.stats.rooter_hoards, 1);
    }

    #[test]
    fn a_torch_drives_it_off_and_the_fire_keeps_it_away() {
        let mut world = yard();
        world.litter(Hex::new(1, 0), Kind::all().next().unwrap());
        pass(&mut world, 1_500);
        assert_eq!(world.scraps().len(), 1, "к костру не подходит");
        let r = &mut world.fauna.rooters.all[0];
        (r.pos, r.temper, r.work, r.hunger) = (Hex::new(6, -4), Temper::Calm, 50, 1.0);
        let s = &mut world.settlers[0];
        (s.pos, s.torch) = (Hex::new(5, -4), 500);
        pass(&mut world, PERK as u32);
        assert_eq!(world.rooters()[0].temper, Temper::Flees);
        world.settlers[0].pos = Hex::new(-2, 0);
        pass(&mut world, 100);
        assert_eq!((world.rooters()[0].pos, world.rooters()[0].temper), (HOME, Temper::Sleeps));
        assert_eq!(world.stats.rooter_charges, 0);
    }

    /// Человек подошёл вплотную, и зверь поднял щетину.
    pub(crate) fn bristling() -> World {
        let mut world = yard();
        let r = &mut world.fauna.rooters.all[0];
        (r.pos, r.temper, r.work) = (Hex::new(6, -2), Temper::Roots, 5_000);
        world.settlers[0].pos = Hex::new(5, -2);
        pass(&mut world, PERK as u32);
        assert_eq!(world.rooters()[0].temper, Temper::Bristles);
        world
    }

    #[test]
    fn it_warns_first_and_charges_only_at_one_who_stays() {
        let mut world = bristling();
        world.settlers[0].pos = Hex::new(3, -2);
        pass(&mut world, 200);
        assert_eq!((world.stats.rooter_charges, world.stats.rooter_bristles), (0, 1), "отступили — не тронул");
        let mut world = bristling();
        let mut goal = vec![];
        world.weigh_yield(0, &mut goal);
        assert!(goal.is_empty(), "чем это кончается, ещё никто не видел");
        pass(&mut world, 100);
        assert_eq!(world.stats.rooter_charges, 1);
        assert!(world.settlers[0].floored > 0 && world.settlers[0].health > 50.0);
        // Второй раз тот же человек уже отступает.
        let mut again = bristling();
        assert!(world.settlers[0].holds(Truth::RooterBristles));
        again.settlers[0].realize(Truth::RooterBristles, crate::lore::Source::Seen);
        again.weigh_yield(0, &mut goal);
        assert!(matches!(goal[..], [(Goal::Yield(_), _)]));
        let hex = again.way_off(&again.settlers[0], again.rooters()[0].id).unwrap();
        assert!(hex.distance(again.rooters()[0].pos) >= 3);
    }

    #[test]
    fn it_does_not_bar_the_way_for_long() {
        let mut world = yard();
        let r = &mut world.fauna.rooters.all[0];
        (r.pos, r.temper) = (Hex::new(6, -2), Temper::Calm);
        // Подходят и отступают раз за разом: ему это надоедает раньше, чем людям.
        for _ in 0..8 {
            let r = &world.rooters()[0];
            if r.temper == Temper::Sleeps {
                break;
            }
            world.settlers[0].pos = Hex::new(r.pos.q - 1, r.pos.r);
            pass(&mut world, 5);
            world.settlers[0].pos = Hex::new(-2, 0);
            pass(&mut world, 60);
        }
        let r = &world.rooters()[0];
        assert_eq!((r.pos, r.temper), (HOME, Temper::Sleeps));
        assert!(world.stats.rooter_bristles <= Law::RooterPatience.range().1 as u32);
    }

    #[test]
    fn it_leaves_a_lair_where_a_fire_is_lit_or_people_give_no_peace() {
        let mut world = yard();
        world.fauna.rooters.all[0].hunger = 0.0;
        let torch = crate::Lamp { pos: Hex::new(6, -1), ..world.lamps[0].clone() };
        world.lamps.push(torch);
        pass(&mut world, 200);
        let r = &world.rooters()[0];
        assert!(r.home != HOME && r.pos == r.home && !world.fire_near(r.home));
        let mut world = yard();
        world.fauna.rooters.all[0].hunger = 0.0;
        world.fauna.rooters.all[0].troubled = 9;
        pass(&mut world, 200);
        assert_ne!(world.rooters()[0].home, HOME);
    }

    #[test]
    fn it_vanishes_with_its_lair_and_makes_a_new_one_if_it_was_out() {
        let (mut world, mut out) = (yard(), yard());
        world.tiles.remove(&HOME);
        pass(&mut world, 1);
        assert!(world.rooters().is_empty());
        out.fauna.rooters.all[0].pos = Hex::new(6, -2);
        out.tiles.remove(&HOME);
        pass(&mut out, 1);
        assert!(out.rooters()[0].home != HOME && !out.flame_near(0, out.rooters()[0].home));
    }
}
