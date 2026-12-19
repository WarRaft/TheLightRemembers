use std::collections::{HashMap, HashSet, VecDeque};

use crate::{Hex, Terrain, noise, terrain};

pub const TICKS_PER_SECOND: u32 = 10;
/// Сколько тиков тьма ещё помнит гекс, с которого ушёл свет.
pub const MEMORY_TICKS: u64 = 20 * TICKS_PER_SECOND as u64;
pub const FIRE_RADIUS: u32 = 8;
pub const LANTERN_RADIUS: u32 = 5;
pub const TORCH_RADIUS: u32 = 4;
pub const GROWTH_MAX: u8 = 100;
const TICKS_PER_STEP: u64 = 2;

#[derive(Clone, Debug)]
pub struct Tile {
    pub terrain: Terrain,
    /// Густота травы. Растёт только на свету.
    pub growth: u8,
    /// Тик, в который гекс погрузился во тьму; `None` — освещён.
    pub dark_since: Option<u64>,
}

pub struct Walker {
    pub pos: Hex,
    pub goal: Option<Hex>,
    pub torch: bool,
}

pub struct World {
    seed: u64,
    tick: u64,
    /// Только освещённое и ещё не забытое. Всего остального не существует.
    tiles: HashMap<Hex, Tile>,
    /// Яркость освещённых гексов, (0, 1].
    light: HashMap<Hex, f32>,
    lanterns: HashSet<Hex>,
    walker: Walker,
}

impl World {
    pub fn new(seed: u64) -> Self {
        // Костёр не должен оказаться запертым в скалах или озером.
        (0..)
            .map(|attempt| Self::try_new(seed.wrapping_add(attempt)))
            .find(World::has_way_out)
            .expect("бесконечный перебор")
    }

    fn try_new(seed: u64) -> Self {
        let mut tiles = HashMap::new();
        for h in Hex::ORIGIN.neighbors().into_iter().chain([Hex::ORIGIN]) {
            let tile = Tile { terrain: Terrain::Dirt, growth: 0, dark_since: None };
            tiles.insert(h, tile);
        }
        let mut world = Self {
            seed,
            tick: 0,
            tiles,
            light: HashMap::new(),
            lanterns: HashSet::new(),
            walker: Walker { pos: Hex::new(1, 0), goal: None, torch: false },
        };
        world.relight();
        world
    }

    fn has_way_out(&self) -> bool {
        self.reachable().keys().any(|h| h.distance(Hex::ORIGIN) == FIRE_RADIUS)
    }

    pub fn tick(&mut self) {
        self.tick += 1;
        if self.tick.is_multiple_of(TICKS_PER_STEP) {
            self.step_walker();
        }
        self.relight();
        self.forget();
        self.simulate();
    }

    // --- свет и память ---

    fn relight(&mut self) {
        let mut sources = vec![(Hex::ORIGIN, FIRE_RADIUS)];
        sources.extend(self.lanterns.iter().map(|&h| (h, LANTERN_RADIUS)));
        // Землю под собой человек помнит и без факела.
        let torch = if self.walker.torch { TORCH_RADIUS } else { 0 };
        sources.push((self.walker.pos, torch));

        self.light.clear();
        for (source, radius) in sources {
            self.flood(source, radius);
        }

        for (hex, tile) in &mut self.tiles {
            if self.light.contains_key(hex) {
                tile.dark_since = None;
            } else {
                tile.dark_since.get_or_insert(self.tick);
            }
        }
    }

    /// Свет растекается от источника, обтекая скалы. Где пусто — рождает мир.
    fn flood(&mut self, source: Hex, radius: u32) {
        let mut seen = HashSet::from([source]);
        let mut queue = VecDeque::from([(source, 0)]);
        while let Some((hex, dist)) = queue.pop_front() {
            let brightness = 1.0 - dist as f32 / (radius + 1) as f32;
            let current = self.light.entry(hex).or_insert(0.0);
            *current = current.max(brightness);

            let opaque = self.remember(hex).opaque();
            if dist == radius || opaque {
                continue;
            }
            for next in hex.neighbors() {
                if seen.insert(next) {
                    queue.push_back((next, dist + 1));
                }
            }
        }
    }

    fn remember(&mut self, hex: Hex) -> Terrain {
        let (seed, tick) = (self.seed, self.tick);
        self.tiles
            .entry(hex)
            .or_insert_with(|| Tile {
                terrain: terrain::generate(seed, hex, tick as f32 / MEMORY_TICKS as f32),
                growth: (noise::hash(seed, hex.q as i64, hex.r as i64, tick as i64) % 60) as u8,
                dark_since: None,
            })
            .terrain
    }

    fn forget(&mut self) {
        let now = self.tick;
        self.tiles
            .retain(|_, t| t.dark_since.is_none_or(|since| now - since < MEMORY_TICKS));
    }

    // --- жизнь: только на свету ---

    fn simulate(&mut self) {
        for hex in self.light.keys() {
            let Some(tile) = self.tiles.get_mut(hex) else { continue };
            let roll = noise::hash(self.seed ^ 7, hex.q as i64, hex.r as i64, self.tick as i64);
            if tile.terrain == Terrain::Grass && tile.growth < GROWTH_MAX && roll.is_multiple_of(20) {
                tile.growth += 1;
            }
        }
    }

    // --- человек ---

    fn step_walker(&mut self) {
        let Some(goal) = self.walker.goal else { return };
        let here = self.walker.pos;
        let came_from = self.reachable();
        // Цель может быть во тьме: идём к ближайшему к ней известному гексу.
        let target = came_from
            .keys()
            .copied()
            .min_by_key(|h| (h.distance(goal), h.distance(here), h.q, h.r))
            .unwrap_or(here);
        if target.distance(goal) >= here.distance(goal) {
            self.walker.goal = None;
            return;
        }
        let mut step = target;
        while came_from[&step] != here {
            step = came_from[&step];
        }
        self.walker.pos = step;
        if let Some(tile) = self.tiles.get_mut(&step) {
            tile.growth = tile.growth.saturating_sub(15);
        }
    }

    /// Обход в ширину от человека: гекс -> откуда в него пришли.
    /// Без факела ходит только по свету, с факелом — и по ещё не забытому.
    fn reachable(&self) -> HashMap<Hex, Hex> {
        let mut came_from = HashMap::from([(self.walker.pos, self.walker.pos)]);
        let mut queue = VecDeque::from([self.walker.pos]);
        while let Some(hex) = queue.pop_front() {
            for next in hex.neighbors() {
                let open = self.tiles.get(&next).is_some_and(|t| {
                    t.terrain.passable() && (self.walker.torch || t.dark_since.is_none())
                });
                if open && !came_from.contains_key(&next) {
                    came_from.insert(next, hex);
                    queue.push_back(next);
                }
            }
        }
        came_from
    }

    // --- команды игрока ---

    pub fn send_walker(&mut self, goal: Hex) {
        self.walker.goal = Some(goal);
    }

    pub fn toggle_torch(&mut self) {
        self.walker.torch = !self.walker.torch;
    }

    /// Ставит или убирает фонарь. Поставить можно только на освещённую сушу.
    pub fn toggle_lantern(&mut self, hex: Hex) {
        if self.lanterns.remove(&hex) || hex == Hex::ORIGIN || !self.light.contains_key(&hex) {
            return;
        }
        if self.tiles.get(&hex).is_some_and(|t| t.terrain.passable()) {
            self.lanterns.insert(hex);
        }
    }

    // --- чтение ---

    pub fn now(&self) -> u64 {
        self.tick
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Hex, &Tile)> {
        self.tiles.iter().map(|(&h, t)| (h, t))
    }

    pub fn tile(&self, hex: Hex) -> Option<&Tile> {
        self.tiles.get(&hex)
    }

    pub fn light(&self, hex: Hex) -> f32 {
        self.light.get(&hex).copied().unwrap_or(0.0)
    }

    pub fn lit_count(&self) -> usize {
        self.light.len()
    }

    pub fn known_count(&self) -> usize {
        self.tiles.len()
    }

    pub fn lanterns(&self) -> impl Iterator<Item = Hex> {
        self.lanterns.iter().copied()
    }

    pub fn walker(&self) -> &Walker {
        &self.walker
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(world: &mut World, ticks: u64) {
        for _ in 0..ticks {
            world.tick();
        }
    }

    fn snapshot(world: &World, hexes: &[Hex]) -> Vec<Option<Terrain>> {
        hexes.iter().map(|&h| world.tile(h).map(|t| t.terrain)).collect()
    }

    /// Мир с погашенным фонарём на краю и гексы, которые держал только он.
    fn abandoned_outpost() -> (World, Hex, Vec<Hex>, Vec<Option<Terrain>>) {
        let mut world = World::new(1);
        let post = world
            .reachable()
            .into_keys()
            .filter(|h| h.distance(Hex::ORIGIN) == FIRE_RADIUS)
            .min_by_key(|h| (h.q, h.r))
            .unwrap();
        let before: HashSet<Hex> = world.light.keys().copied().collect();
        world.toggle_lantern(post);
        world.tick();
        let outside: Vec<Hex> =
            world.light.keys().copied().filter(|h| !before.contains(h)).collect();
        assert!(outside.len() > 10);
        let terrain = snapshot(&world, &outside);
        world.toggle_lantern(post);
        (world, post, outside, terrain)
    }

    /// Возвращает свет на заставу (её край освещён костром).
    fn relight_post(world: &mut World, post: Hex) {
        world.toggle_lantern(post);
        world.tick();
    }

    #[test]
    fn quick_return_finds_the_same_place() {
        let (mut world, post, outside, terrain) = abandoned_outpost();
        run(&mut world, MEMORY_TICKS / 2);
        relight_post(&mut world, post);
        assert_eq!(snapshot(&world, &outside), terrain);
    }

    #[test]
    fn late_return_finds_another_place() {
        let (mut world, post, outside, terrain) = abandoned_outpost();
        run(&mut world, MEMORY_TICKS + 1);
        assert!(outside.iter().all(|&h| world.tile(h).is_none()));
        relight_post(&mut world, post);
        assert_ne!(snapshot(&world, &outside), terrain);
    }

    #[test]
    fn lit_land_never_changes() {
        let mut world = World::new(5);
        let lit: Vec<Hex> = world.light.keys().copied().collect();
        let before = snapshot(&world, &lit);
        run(&mut world, MEMORY_TICKS * 5);
        assert_eq!(snapshot(&world, &lit), before);
    }

    #[test]
    fn darkness_freezes_growth() {
        let (mut world, _, outside, _) = abandoned_outpost();
        world.tick();
        let growth = |w: &World| -> Vec<u8> {
            outside.iter().map(|&h| w.tile(h).unwrap().growth).collect()
        };
        let before = growth(&world);
        run(&mut world, MEMORY_TICKS / 2);
        assert_eq!(growth(&world), before);
    }

    #[test]
    fn without_torch_walker_stays_in_light() {
        let mut world = World::new(1);
        world.send_walker(Hex::new(200, 0));
        run(&mut world, 200);
        assert!(world.walker.pos.distance(Hex::ORIGIN) <= FIRE_RADIUS);
    }

    /// Идёт с факелом на восток и возвращает, как далеко удалось уйти.
    fn journey(seed: u64) -> u32 {
        let mut world = World::new(seed);
        world.toggle_torch();
        for i in 0..5_000 {
            if world.walker.goal.is_none() {
                // Упёрлись — пробуем обойти, каждый раз в другую сторону.
                let side = [0, 40, -40][(i / 50) % 3];
                let p = world.walker.pos;
                world.send_walker(Hex::new(p.q + 40, p.r + side));
            }
            world.tick();
            assert!(world.known_count() < 2_500);
        }
        world.walker.pos.distance(Hex::ORIGIN)
    }

    #[test]
    fn long_journey_keeps_the_world_small() {
        let farthest = std::thread::scope(|s| {
            let runs: Vec<_> = (0..8).map(|seed| s.spawn(move || journey(seed))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).max().unwrap()
        });
        assert!(farthest > 200, "дальше всего ушли на {farthest}");
    }
}
