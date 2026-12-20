//! Поиск пути. Неизвестное считается проходимым, пока не доказано обратное,
//! поэтому с факелом можно идти и туда, чего ещё не существует.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::{Cube, Hex, HexMap, HexSet, Matter, Settler, Terrain, World};

const MAX_EXPANSIONS: usize = 4_000;
/// Цена шага по виденному и в черноту.
const KNOWN: u32 = 2;
const UNSEEN: u32 = 3;

impl World {
    /// `bold` — готов ступать за пределы света.
    fn walkable(&self, hex: Hex, bold: bool) -> bool {
        hex != Hex::ORIGIN
            && match self.tiles.get(&hex) {
                Some(tile) => tile.terrain.passable() && (bold || self.is_safe(hex)) && self.table() != Some(hex),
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
        while let Some(Reverse((_, _, q, r))) = heap.pop() {
            let hex = Hex::new(q, r);
            let cost = came_from[&hex].1;
            // Точная цель одна, выбирать не из чего.
            let free = || !self.occupied(hex, me.id) && self.furniture_at(hex).is_none() && !self.hallowed(hex);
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

    /// Тьма, придумывая край заново, может запереть людей водой и скалами.
    /// Тогда в самом тонком месте открывается проход.
    pub(crate) fn open_the_way(&mut self) {
        let mut came: HexMap<(Hex, u32)> = HexMap::from_iter([(Hex::ORIGIN, (Hex::ORIGIN, 0))]);
        let mut queue = VecDeque::from([(Hex::ORIGIN, 0)]);
        while let Some((hex, cost)) = queue.pop_front() {
            if came[&hex].1 < cost {
                continue;
            }
            if !self.tiles.contains_key(&hex) {
                let mut at = came[&hex].0;
                let mut opened = false;
                while at != Hex::ORIGIN {
                    if let Some(tile) = self.tiles.get_mut(&at).filter(|t| !t.terrain.passable()) {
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
                if self.table() == Some(next) {
                    continue;
                }
                let wall = self.tiles.get(&next).is_some_and(|t| !t.terrain.passable());
                let next_cost = cost + wall as u32;
                if came.get(&next).is_none_or(|c| next_cost < c.1) {
                    came.insert(next, (hex, next_cost));
                    if wall { queue.push_back((next, next_cost)) } else { queue.push_front((next, next_cost)) }
                }
            }
        }
    }

    /// Куда можно дойти от костра по свету, не удаляясь от него дальше `limit`.
    pub(crate) fn around_fire(&self, limit: u32) -> HexSet {
        let mut seen = HexSet::default();
        let mut queue = VecDeque::from([Hex::ORIGIN]);
        while let Some(hex) = queue.pop_front() {
            for next in hex.neighbors() {
                if next.distance(Hex::ORIGIN) <= limit && self.walkable(next, false) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    }

    /// Расстояния до всех известных гексов, куда можно дойти.
    pub(crate) fn reachable(&self, from: Hex, bold: bool) -> HexMap<u32> {
        let mut dist = HexMap::from_iter([(from, 0)]);
        let mut queue = VecDeque::from([from]);
        while let Some(hex) = queue.pop_front() {
            let d = dist[&hex] + 1;
            for next in hex.neighbors() {
                if self.tiles.contains_key(&next) && self.walkable(next, bold) && !dist.contains_key(&next) {
                    dist.insert(next, d);
                    queue.push_back(next);
                }
            }
        }
        dist
    }
}
