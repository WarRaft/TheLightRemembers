//! Поиск пути. Неизвестное считается проходимым, пока не доказано обратное,
//! поэтому с факелом можно идти и туда, чего ещё не существует.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::terrain::FORD;
use crate::{Action, Cube, Hex, HexMap, HexSet, Matter, Settler, Terrain, World};

const MAX_EXPANSIONS: usize = 4_000;
/// Цена шага по виденному и в черноту.
const KNOWN: u32 = 2;
const UNSEEN: u32 = 3;

impl World {
    /// `bold` — готов ступать за пределы света.
    fn walkable(&self, hex: Hex, bold: bool) -> bool {
        !self.is_fire(hex)
            && match self.tiles.get(&hex) {
                Some(_) => self.footing(hex) && (bold || self.is_safe(hex)) && !self.blocked(hex),
                None => bold,
            }
    }

    /// Стоит ли здесь кто-то другой: двоим на одном гексе тесно.
    pub(crate) fn occupied(&self, hex: Hex, me: u32) -> bool {
        self.settlers.iter().any(|s| s.id != me && s.pos == hex)
    }

    /// A* до любого свободного гекса не дальше `reach` от цели. Люди знают о земле то же, что
    /// видит игрок: о черноте неизвестно ничего, и виденный обход лучше шага наугад.
    /// Шаги лежат в обратном порядке: следующий — последний.
    pub(crate) fn find_path(&self, me: &Settler, goal: Hex, reach: u32, bold: bool) -> Option<Vec<Hex>> {
        let from = me.pos;
        let mut came_from = HexMap::from_iter([(from, (from, 0u32))]);
        let mut heap = BinaryHeap::from([Reverse((KNOWN * from.distance(goal), from.distance(goal), from.q, from.r))]);
        let mut expansions = 0;
        // Кто верит, что вода держит теней, тому брод в беде не крюк, а спасение.
        let ford = if self.trusts_water(me) { KNOWN } else { 4 * KNOWN };
        while let Some(Reverse((_, _, q, r))) = heap.pop() {
            let hex = Hex::new(q, r);
            let cost = came_from[&hex].1;
            // Точная цель одна, выбирать не из чего.
            let free = || {
                let empty = !self.occupied(hex, me.id) && self.furniture_at(hex).is_none() && !self.hallowed(hex);
                empty && self.is_dry(hex)
            };
            if hex.distance(goal) <= reach && (reach == 0 || free()) {
                let mut path = Vec::new();
                let mut at = hex;
                while at != from {
                    path.push(at);
                    at = came_from[&at].0;
                }
                return Some(path);
            }
            expansions += 1;
            if expansions > MAX_EXPANSIONS {
                return None;
            }
            for next in hex.neighbors() {
                if !self.walkable(next, bold) {
                    continue;
                }
                // По постелям, лавкам и росткам не топчутся, если можно обойти.
                let step = match self.tiles.contains_key(&next) {
                    true if self.furniture_at(next).is_some() || self.hallowed(next) => 3 * KNOWN,
                    true if self.tiles[&next].young => 3 * KNOWN,
                    // Вброд идут вдвое дольше, да и ноги мочить не хочется.
                    true if self.is_ford(next) => ford,
                    true if !self.is_dry(next) => KNOWN + 1,
                    true => KNOWN,
                    false => UNSEEN,
                };
                let next_cost = cost + step;
                if came_from.get(&next).is_none_or(|&(_, c)| next_cost < c) {
                    came_from.insert(next, (hex, next_cost));
                    let estimate = next_cost + KNOWN * next.distance(goal);
                    heap.push(Reverse((estimate, next.distance(goal), next.q, next.r)));
                }
            }
        }
        None
    }

    /// Куда человек идёт: дорога, по которой он ступает сейчас, и места, куда пойдёт потом.
    /// Во тьме дорога прочерчена наугад: что там, он знает не лучше игрока.
    pub fn route(&self, s: &Settler) -> (Vec<Hex>, Vec<Hex>) {
        let steps: Vec<Hex> = s.path.iter().rev().copied().collect();
        let mut at = steps.last().copied().unwrap_or(s.pos);
        let mut stops = Vec::new();
        for (k, action) in s.plan.iter().enumerate() {
            let next = match *action {
                Action::Go { to, .. } | Action::Search(_, to) | Action::Stray(_, to) => Some(to),
                Action::Approach(who) => self.whereabouts(who),
                _ => None,
            };
            // Дорога под ногами уже ведёт к первой из целей.
            let walking = k == 0 && !steps.is_empty();
            if let Some(next) = next.filter(|&n| !walking && n.distance(at) > 1) {
                stops.push(next);
                at = next;
            }
        }
        (steps, stops)
    }

    /// Тьма, придумывая край заново, может запереть людей водой и скалами.
    /// Тогда в самом тонком месте открывается проход.
    pub(crate) fn open_the_way(&mut self) {
        // Чернота внутри скального кармана — ещё не выход: выход там, где кончается всё виденное.
        let edge = self.tiles.keys().map(|h| h.distance(Hex::ORIGIN)).max().unwrap_or(0) + 1;
        let mut came: HexMap<(Hex, u32)> = HexMap::from_iter([(Hex::ORIGIN, (Hex::ORIGIN, 0))]);
        let mut queue = VecDeque::from([(Hex::ORIGIN, 0)]);
        while let Some((hex, cost)) = queue.pop_front() {
            if came[&hex].1 < cost {
                continue;
            }
            if hex.distance(Hex::ORIGIN) >= edge {
                let mut at = came[&hex].0;
                let mut opened = false;
                while at != Hex::ORIGIN {
                    let wall = !self.footing(at);
                    if let Some(tile) = self.tiles.get_mut(&at).filter(|_| wall) {
                        // Утёс обвалился до плиты, а у воды намыло отмель.
                        if tile.terrain == Terrain::Water {
                            tile.soils.push(Cube { matter: Matter::Clay, grade: 0 });
                        }
                        (tile.logs, tile.bare, tile.vein) = (0, false, None);
                        tile.heap.clear();
                        tile.surface();
                        opened = true;
                    }
                    at = came[&at].0;
                }
                if opened {
                    self.log("Край закрыло наглухо, но нашёлся проход".into());
                }
                return;
            }
            for next in hex.neighbors() {
                if self.blocked(next) {
                    continue;
                }
                let wall = self.tiles.contains_key(&next) && !self.footing(next);
                let next_cost = cost + wall as u32;
                if came.get(&next).is_none_or(|c| next_cost < c.1) {
                    came.insert(next, (hex, next_cost));
                    if wall { queue.push_back((next, next_cost)) } else { queue.push_front((next, next_cost)) }
                }
            }
        }
    }

    /// Сухие места, куда можно дойти от костра по свету, не удаляясь от него дальше `limit`.
    pub(crate) fn around_fire(&self, limit: u32) -> HexSet {
        self.lit_around(self.yard.pos, limit)
    }

    pub(crate) fn lit_around(&self, fire: Hex, limit: u32) -> HexSet {
        let mut seen = HexSet::default();
        let mut queue = VecDeque::from([fire]);
        while let Some(hex) = queue.pop_front() {
            for next in hex.neighbors() {
                if next.distance(fire) <= limit && self.walkable(next, false) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen.retain(|&h| self.is_dry(h));
        seen
    }

    /// То же через черноту: что в ней, неизвестно, но преграды там никто не видел.
    pub(crate) fn gropable(&self, from: Hex, limit: u32) -> HexMap<u32> {
        let mut dist = HexMap::from_iter([(from, 0)]);
        let mut queue = VecDeque::from([from]);
        while let Some(hex) = queue.pop_front() {
            let d = dist[&hex] + 1;
            for next in hex.neighbors() {
                if d <= limit && self.walkable(next, true) && !dist.contains_key(&next) {
                    dist.insert(next, d);
                    queue.push_back(next);
                }
            }
        }
        dist
    }

    /// За сколько шагов можно дойти до всех известных сухих гексов. Шаг вброд идёт за два.
    pub(crate) fn reachable(&self, from: Hex, bold: bool) -> HexMap<u32> {
        let mut dist = HexMap::from_iter([(from, 0)]);
        // Гексы на расстоянии d, d + 1 и d + 2: дальше за шаг не уйти.
        let mut waves = [vec![from], Vec::new(), Vec::new()];
        let mut d = 0;
        while waves.iter().any(|w| !w.is_empty()) {
            for hex in std::mem::take(&mut waves[0]) {
                if dist[&hex] < d {
                    continue;
                }
                for next in hex.neighbors() {
                    if !self.tiles.contains_key(&next) || !self.walkable(next, bold) {
                        continue;
                    }
                    let step = if self.is_ford(next) { 2 } else { 1 };
                    if dist.get(&next).is_none_or(|&old| d + step < old) {
                        dist.insert(next, d + step);
                        waves[step as usize].push(next);
                    }
                }
            }
            waves.rotate_left(1);
            d += 1;
        }
        dist.retain(|&h, _| h == from || self.is_dry(h));
        dist
    }

    /// Не вода. О том, чего не видели, думают как о суше.
    pub(crate) fn is_dry(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_none_or(|t| t.terrain != Terrain::Water || t.bridge.is_some_and(|b| b.down()))
    }

    /// Мелкая вода, через которую идут медленно и мочат ноги. Лужу просто перешагивают.
    pub fn is_ford(&self, hex: Hex) -> bool {
        !self.bridge(hex).is_some_and(|b| b.down()) && self.depth(hex).is_some_and(|d| (1..=FORD).contains(&d))
    }

    /// Можно ли сюда ступить: на сушу, через лужу или вброд.
    fn footing(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_some_and(|t| t.terrain.passable() || t.bridge.is_some_and(|b| b.down()))
            || self.depth(hex).is_some_and(|d| d <= FORD)
    }

    /// Прежде чем ступить, узнают, что под ногами, а в воде нащупывают и дно вокруг.
    pub(crate) fn test_ground(&mut self, hex: Hex) -> bool {
        if self.remember(hex) == Terrain::Water {
            for n in hex.neighbors() {
                self.remember(n);
            }
        }
        self.footing(hex)
    }

    /// Ступить в воду: чем глубже, тем мокрее.
    pub(crate) fn wade(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        let depth = self.depth(pos).unwrap_or(0);
        if depth == 0 || self.bridge(pos).is_some_and(|b| b.down()) {
            return;
        }
        let refuge = self.trusts_water(&self.settlers[i]);
        let s = &mut self.settlers[i];
        if refuge && s.wet < 20.0 {
            s.speech = Some(("В воду она не сунется!", self.tick + 40));
            self.stats.escapes += 1;
        }
        if s.wet < 20.0 {
            self.stats.fords += 1;
        }
        s.wet = s.wet.max((30.0 * depth as f32).min(100.0));
        let until = self.tick + 10 * s.wet as u64;
        s.feel(("мокрые ноги", -3.0), until);
        self.soak_through(i, depth);
        // Окунулся глубже, чем по щиколотку: краску смывает.
        if depth > 1 {
            self.wash_through(i);
        }
    }
}
