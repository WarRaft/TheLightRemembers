use std::collections::VecDeque;

use crate::settler::{FEAR_MAX, NAMES};
use crate::{Goal, Hex, HexMap, HexSet, Item, Settler, Terrain, noise, terrain};

pub const TICKS_PER_SECOND: u32 = 10;
/// Сколько тиков тьма ещё помнит гекс, с которого ушёл свет.
pub const MEMORY_TICKS: u64 = 20 * TICKS_PER_SECOND as u64;
pub const TORCH_RADIUS: u32 = 4;
pub const GROWTH_MAX: u8 = 100;
pub const LAMP_COST: u32 = 5;
/// Сколько ягод идёт в котёл и сколько порций похлёбки выходит.
pub(crate) const POT_SIZE: u32 = 4;
pub(crate) const STEW_PER_POT: u32 = 3;
/// С огня слабее этого факел не зажигают.
pub(crate) const TORCH_MIN_FUEL: f32 = 8.0;
pub(crate) const STEP_TICKS: u64 = 3;

const THINK_TICKS: u64 = 10;
const START_PEOPLE: usize = 5;
const MAX_PEOPLE: usize = 12;
const ARRIVAL_TICKS: u64 = 1_800;

#[derive(Clone, Debug)]
pub struct Tile {
    pub terrain: Terrain,
    /// Густота травы или спелость куста. Растёт только на свету.
    pub growth: u8,
    /// Тик, в который гекс погрузился во тьму; `None` — освещён.
    pub dark_since: Option<u64>,
}

impl Tile {
    pub fn ripe(&self) -> bool {
        self.growth >= GROWTH_MAX
    }
}

/// Костёр или фонарь. Чем меньше дров, тем теснее круг света.
#[derive(Clone, Debug)]
pub struct Lamp {
    pub pos: Hex,
    /// Оставшиеся дрова.
    pub fuel: f32,
}

impl Lamp {
    fn is_fire(&self) -> bool {
        self.pos == Hex::ORIGIN
    }

    pub fn capacity(&self) -> f32 {
        if self.is_fire() { 40.0 } else { 10.0 }
    }

    fn burn_per_tick(&self) -> f32 {
        if self.is_fire() { 1.0 / 70.0 } else { 1.0 / 300.0 }
    }

    /// `None` — погас.
    pub fn radius(&self) -> Option<u32> {
        let (min, max) = if self.is_fire() { (4.0, 9.0) } else { (2.0, 5.0) };
        // Полный круг держится до половины запаса, потом сжимается.
        let level = (self.fuel / self.capacity() * 2.0).min(1.0);
        (self.fuel > 0.0).then(|| (min + (max - min) * level).round() as u32)
    }
}

pub struct World {
    pub(crate) seed: u64,
    pub(crate) tick: u64,
    /// Только освещённое и ещё не забытое. Всего остального не существует.
    pub(crate) tiles: HexMap<Tile>,
    /// Яркость освещённых гексов, (0, 1].
    light: HexMap<f32>,
    /// Где светло и без факела.
    pub(crate) safe: HexSet,
    pub(crate) lamps: Vec<Lamp>,
    /// Где игрок хочет фонарь.
    pub(crate) sites: Vec<Hex>,
    pub(crate) settlers: Vec<Settler>,
    /// Запас у костра, по `Item as usize`.
    stock: [u32; 3],
    /// Засыпаны ли ягоды в котёл над костром.
    pub(crate) pot: bool,
    next_id: u32,
    log: VecDeque<(u64, String)>,
}

impl World {
    pub fn new(seed: u64) -> Self {
        // Костёр не должен оказаться запертым в скалах или озером.
        let mut world = (0..)
            .map(|attempt| Self::uninhabited(seed.wrapping_add(attempt)))
            .find(World::has_way_out)
            .expect("бесконечный перебор");
        for i in 0..START_PEOPLE {
            world.spawn(Hex::ORIGIN.neighbors()[i]);
        }
        world
    }

    fn uninhabited(seed: u64) -> Self {
        let mut tiles = HexMap::default();
        for h in Hex::ORIGIN.neighbors().into_iter().chain([Hex::ORIGIN]) {
            let tile = Tile { terrain: Terrain::Dirt, growth: 0, dark_since: None };
            tiles.insert(h, tile);
        }
        let mut world = Self {
            seed,
            tick: 0,
            tiles,
            light: HexMap::default(),
            safe: HexSet::default(),
            lamps: vec![Lamp { pos: Hex::ORIGIN, fuel: 30.0 }],
            sites: Vec::new(),
            settlers: Vec::new(),
            stock: [10, 15, 0],
            pot: false,
            next_id: 0,
            log: VecDeque::new(),
        };
        world.relight();
        world
    }

    fn has_way_out(&self) -> bool {
        self.reachable(Hex::new(1, 0), false).keys().any(|h| h.distance(Hex::ORIGIN) >= 8)
    }

    fn spawn(&mut self, pos: Hex) {
        let id = self.next_id;
        self.next_id += 1;
        let roll = |salt| noise::hash01(self.seed ^ 13, id as i64, salt, 0);
        let offset = (noise::hash(self.seed, 17, 0, 0) % NAMES.len() as u64) as usize;
        self.settlers.push(Settler {
            id,
            name: NAMES[(offset + id as usize) % NAMES.len()],
            pos,
            hunger: 10.0 + 30.0 * roll(0),
            fatigue: 40.0 * roll(1),
            health: 100.0,
            fear: 0,
            bravery: 0.7 + 0.6 * roll(2),
            torch: 0,
            carry: None,
            goal: Goal::Idle,
            plan: VecDeque::new(),
            work: 0,
            side: None,
            options: Vec::new(),
            path: Vec::new(),
        });
    }

    pub fn tick(&mut self) {
        self.tick += 1;
        self.burn();
        for i in 0..self.settlers.len() {
            self.live(i);
        }
        self.bury();
        self.welcome();
        self.relight();
        self.forget();
        self.grow();
    }

    // --- свет и память ---

    fn burn(&mut self) {
        let mut died = None;
        for lamp in &mut self.lamps {
            let was_lit = lamp.fuel > 0.0;
            lamp.fuel = (lamp.fuel - lamp.burn_per_tick()).max(0.0);
            if was_lit && lamp.fuel == 0.0 {
                died = Some(lamp.is_fire());
            }
        }
        match died {
            Some(true) => self.log("Костёр погас".into()),
            Some(false) => self.log("Погас фонарь".into()),
            None => {}
        }
    }

    fn relight(&mut self) {
        self.light.clear();
        let lamps: Vec<_> =
            self.lamps.iter().filter_map(|l| l.radius().map(|r| (l.pos, r))).collect();
        for (pos, radius) in lamps {
            self.flood(pos, radius);
        }
        self.safe = self.light.keys().copied().collect();

        // Землю под собой человек помнит и без факела.
        let people: Vec<_> = self
            .settlers
            .iter()
            .map(|s| (s.pos, if s.torch > 0 { TORCH_RADIUS } else { 0 }))
            .collect();
        for (pos, radius) in people {
            if radius > 0 || !self.safe.contains(&pos) {
                self.flood(pos, radius);
            }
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
        let mut seen = HexSet::from_iter([source]);
        let mut queue = VecDeque::from([(source, 0)]);
        while let Some((hex, dist)) = queue.pop_front() {
            let brightness = if radius == 0 {
                0.05
            } else {
                1.0 - dist as f32 / (radius + 1) as f32
            };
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

    pub(crate) fn remember(&mut self, hex: Hex) -> Terrain {
        let (seed, tick) = (self.seed, self.tick);
        self.tiles
            .entry(hex)
            .or_insert_with(|| {
                let terrain = terrain::generate(seed, hex, tick as f32 / MEMORY_TICKS as f32);
                let roll = noise::hash(seed, hex.q as i64, hex.r as i64, tick as i64);
                let growth = match terrain {
                    Terrain::Bush if roll.is_multiple_of(3) => (roll % 90) as u8,
                    Terrain::Bush => GROWTH_MAX,
                    _ => (roll % 60) as u8,
                };
                Tile { terrain, growth, dark_since: None }
            })
            .terrain
    }

    fn forget(&mut self) {
        let now = self.tick;
        self.tiles
            .retain(|_, t| t.dark_since.is_none_or(|since| now - since < MEMORY_TICKS));
        // Вместе с местом забывается и то, что на нём стояло.
        let tiles = &self.tiles;
        self.lamps.retain(|l| l.is_fire() || tiles.contains_key(&l.pos));
        self.sites.retain(|h| tiles.contains_key(h));
    }

    /// Растительность живёт только на свету.
    fn grow(&mut self) {
        for hex in self.light.keys() {
            let Some(tile) = self.tiles.get_mut(hex) else { continue };
            let roll = noise::hash(self.seed ^ 7, hex.q as i64, hex.r as i64, self.tick as i64);
            match tile.terrain {
                Terrain::Grass if tile.growth < GROWTH_MAX => {
                    tile.growth += roll.is_multiple_of(20) as u8;
                }
                Terrain::Bush if tile.growth < GROWTH_MAX => {
                    tile.growth += roll.is_multiple_of(60) as u8;
                }
                // Лес под светом почти не возвращается: за ним ходят во тьму.
                Terrain::Grass if roll.is_multiple_of(500_000) => tile.terrain = Terrain::Tree,
                _ => {}
            }
        }
    }

    // --- люди ---

    fn live(&mut self, i: usize) {
        let safe = self.is_safe(self.settlers[i].pos);
        let s = &mut self.settlers[i];
        s.hunger = (s.hunger + 100.0 / 2_400.0).min(100.0);
        let asleep = s.asleep();
        s.fatigue = (s.fatigue + if asleep { -0.25 } else { 100.0 / 4_000.0 }).clamp(0.0, 100.0);
        s.torch = s.torch.saturating_sub(1);
        s.health += if s.hunger >= 100.0 { -0.15 } else { 0.05 };
        s.health = s.health.min(100.0);
        if safe || s.torch > 0 {
            s.fear = s.fear.saturating_sub(2);
        } else {
            s.fear += 1;
        }
        if (self.tick + i as u64).is_multiple_of(THINK_TICKS) || self.settlers[i].options.is_empty() {
            self.decide(i);
        }
        self.act(i);
    }

    fn bury(&mut self) {
        let mut news = Vec::new();
        self.settlers.retain(|s| {
            if s.fear >= FEAR_MAX {
                news.push(format!("{}: тьма больше не помнит это имя", s.name));
            } else if s.health <= 0.0 {
                news.push(format!("{}: смерть от голода", s.name));
            }
            s.fear < FEAR_MAX && s.health > 0.0
        });
        for line in news {
            self.log(line);
        }
    }

    /// На свет выходят люди, если поселению есть чем их кормить.
    fn welcome(&mut self) {
        let people = self.settlers.len();
        if !self.tick.is_multiple_of(ARRIVAL_TICKS)
            || people == 0
            || people >= MAX_PEOPLE
            || ((self.stock(Item::Berries) + self.stock(Item::Stew)) as usize) < people * 2
        {
            return;
        }
        let edge = self
            .reachable(self.settlers[0].pos, false)
            .into_iter()
            .filter(|(h, _)| self.is_safe(*h))
            .max_by_key(|&(h, d)| (d, h.q, h.r));
        if let Some((hex, _)) = edge {
            self.spawn(hex);
            let name = self.settlers[people].name;
            self.log(format!("{name}: из тьмы на свет"));
        }
    }

    pub(crate) fn log(&mut self, line: String) {
        self.log.push_back((self.tick, line));
        if self.log.len() > 50 {
            self.log.pop_front();
        }
    }

    // --- единственное вмешательство игрока ---

    /// Просит поставить фонарь, отменяет просьбу или разбирает готовый.
    pub fn toggle_site(&mut self, hex: Hex) {
        if hex == Hex::ORIGIN {
            return;
        }
        let before = self.sites.len() + self.lamps.len();
        self.sites.retain(|&h| h != hex);
        self.lamps.retain(|l| l.pos != hex);
        let removed = self.sites.len() + self.lamps.len() < before;
        let buildable = self.is_safe(hex) && self.tiles[&hex].terrain.passable();
        if !removed && buildable {
            self.sites.push(hex);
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

    /// Светло ли здесь без чьего-либо факела.
    pub fn is_safe(&self, hex: Hex) -> bool {
        self.safe.contains(&hex)
    }

    pub fn known_count(&self) -> usize {
        self.tiles.len()
    }

    /// Первым всегда идёт костёр.
    pub fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    pub fn sites(&self) -> &[Hex] {
        &self.sites
    }

    pub fn settlers(&self) -> &[Settler] {
        &self.settlers
    }

    pub fn stock(&self, item: Item) -> u32 {
        self.stock[item as usize]
    }

    pub(crate) fn stock_mut(&mut self, item: Item) -> &mut u32 {
        &mut self.stock[item as usize]
    }

    /// Варится ли что-то над костром.
    pub fn pot(&self) -> bool {
        self.pot
    }

    pub fn events(&self) -> impl DoubleEndedIterator<Item = &(u64, String)> {
        self.log.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settler::Side;
    use crate::{Action, Slots};

    const ENDLESS: f32 = 1e6;

    fn run(world: &mut World, ticks: u64) {
        for _ in 0..ticks {
            world.tick();
        }
    }

    fn snapshot(world: &World, hexes: &[Hex]) -> Vec<Option<Terrain>> {
        hexes.iter().map(|&h| world.tile(h).map(|t| t.terrain)).collect()
    }

    /// Безлюдный мир с неугасимым костром.
    fn still_world() -> World {
        let mut world = World::new(1);
        world.settlers.clear();
        world.lamps[0].fuel = ENDLESS;
        world.tick();
        world
    }

    fn light_post(world: &mut World, post: Hex) {
        world.lamps.push(Lamp { pos: post, fuel: ENDLESS });
        world.tick();
    }

    /// Мир с убранным фонарём на краю и гексы, которые держал только он.
    fn abandoned_outpost() -> (World, Hex, Vec<Hex>, Vec<Option<Terrain>>) {
        let mut world = still_world();
        let post = world
            .reachable(Hex::new(1, 0), false)
            .into_keys()
            .filter(|h| h.distance(Hex::ORIGIN) == 8)
            .min_by_key(|h| (h.q, h.r))
            .unwrap();
        let before = world.safe.clone();
        light_post(&mut world, post);
        let outside: Vec<Hex> = world.safe.difference(&before).copied().collect();
        assert!(outside.len() > 10);
        let terrain = snapshot(&world, &outside);
        world.toggle_site(post);
        (world, post, outside, terrain)
    }

    #[test]
    fn quick_return_finds_the_same_place() {
        let (mut world, post, outside, terrain) = abandoned_outpost();
        run(&mut world, MEMORY_TICKS / 2);
        light_post(&mut world, post);
        assert_eq!(snapshot(&world, &outside), terrain);
    }

    #[test]
    fn late_return_finds_another_place() {
        let (mut world, post, outside, terrain) = abandoned_outpost();
        run(&mut world, MEMORY_TICKS + 1);
        assert!(outside.iter().all(|&h| world.tile(h).is_none()));
        light_post(&mut world, post);
        assert_ne!(snapshot(&world, &outside), terrain);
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
    fn light_shrinks_with_fuel_and_dies() {
        let lamp = |fuel| Lamp { pos: Hex::ORIGIN, fuel }.radius();
        assert!(lamp(40.0) > lamp(5.0));
        assert_eq!(lamp(0.0), None);
    }

    #[test]
    fn darkness_takes_those_without_light() {
        let mut world = World::new(1);
        world.lamps[0].fuel = 0.0;
        *world.stock_mut(Item::Wood) = 0;
        run(&mut world, FEAR_MAX as u64 + 5);
        assert!(world.settlers.is_empty());
    }

    #[test]
    fn requested_lantern_gets_built() {
        let mut world = World::new(1);
        let site = world
            .reachable(Hex::new(1, 0), false)
            .into_keys()
            .filter(|h| h.distance(Hex::ORIGIN) == 5)
            .min_by_key(|h| (h.q, h.r))
            .unwrap();
        world.toggle_site(site);
        run(&mut world, 1_500);
        assert!(world.lamps.iter().any(|l| l.pos == site), "{:?}", world.log);
    }

    fn chain(world: &World, goal: Goal) -> Vec<String> {
        let plan = world.plan(&world.settlers[0], goal).unwrap();
        plan.iter().map(|a| format!("{} {}", a.verb(), a.object())).collect()
    }

    #[test]
    fn cooking_unfolds_into_verbs() {
        let mut world = World::new(1);
        world.settlers[0].pos = Hex::new(4, 0);
        assert_eq!(
            chain(&world, Goal::Cook),
            [
                "идти костёр",
                "взять ягоды ×4",
                "положить ягоды → котёл",
                "взять дрова ×1",
                "положить дрова → костёр",
                "варить похлёбку",
            ]
        );
    }

    #[test]
    fn busy_hands_are_freed_first() {
        let mut world = World::new(1);
        world.settlers[0].pos = Hex::new(4, 0);
        world.settlers[0].carry = Some((Item::Wood, 4));
        assert_eq!(
            chain(&world, Goal::Eat),
            ["идти костёр", "положить дрова → запас", "взять ягоды ×1", "есть ягоды"]
        );
    }

    #[test]
    fn eats_on_the_go_but_not_asleep() {
        let mut world = World::new(1);
        world.settlers.truncate(1);
        let eat = Side { goal: Goal::Eat, action: Action::Eat(Item::Berries), work: 1 };
        let s = &mut world.settlers[0];
        s.hunger = 50.0;
        s.side = Some(eat);
        s.plan = [Action::Sleep].into();
        assert_eq!(s.doing(Slots::HEAD), Some(Action::Sleep));
        world.act(0);
        assert_eq!(world.settlers[0].side.unwrap().work, 1);

        world.settlers[0].plan = [Action::Go { to: Hex::new(50, 0), reach: 0 }].into();
        assert!(matches!(world.settlers[0].doing(Slots::LEGS), Some(Action::Go { .. })));
        assert_eq!(world.settlers[0].doing(Slots::HEAD), Some(eat.action));
        world.act(0);
        assert_eq!(world.settlers[0].side.unwrap().work, 2);
    }

    /// Главное обещание игры: люди справляются без игрока.
    /// Полчаса игрового времени, восемь разных миров.
    #[test]
    fn colonies_survive_on_their_own() {
        let results: Vec<_> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..8).map(|seed| s.spawn(move || half_an_hour(seed * 100))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        for r in &results {
            println!("{}", r.2);
        }
        let alive = results.iter().filter(|r| r.0 > 0).count();
        // Тысячи вылазок — это не жизнь, а метание между целями.
        assert!(results.iter().all(|r| r.1 < 400), "люди мечутся");
        assert!(alive >= 7, "выжило поселений: {alive} из 8");
    }

    fn half_an_hour(seed: u64) -> (usize, u32, String) {
        let mut world = World::new(seed);
        let (mut lost, mut starved, mut trips, mut max_tiles) = (0, 0, 0, 0);
        let mut low_fire = f32::MAX;
        for _ in 0..18_000 {
            world.tick();
            max_tiles = max_tiles.max(world.known_count());
            low_fire = low_fire.min(world.lamps[0].fuel);
            for (_, line) in world.log.iter().rev().take_while(|e| e.0 == world.tick) {
                lost += line.contains("не помнит") as u32;
                starved += line.contains("голода") as u32;
                trips += line.contains("во тьму") as u32;
            }
        }
        assert!(max_tiles < 8_000);
        let report = format!(
            "{} человек, дров {}, ягод {}, похлёбки {}, пропало {lost}, голод {starved}, вылазок {trips}, минимум костра {low_fire:.0}, гексов до {max_tiles}",
            world.settlers.len(),
            world.stock(Item::Wood),
            world.stock(Item::Berries),
            world.stock(Item::Stew),
        );
        (world.settlers.len(), trips, report)
    }
}
