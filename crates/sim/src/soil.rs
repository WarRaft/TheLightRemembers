//! Почва: слои, кубики и то, что из них делают.
//!
//! Снизу вверх всегда лежат глина Г3, Г2, Г1 и трава Т1, Т2, Т3, но любого слоя может и не быть,
//! а подо всем скала. Чем темнее глина, тем она плотнее, чем темнее трава, тем земля плодороднее.
//! Порядок соблюдает только природа: человек складывает кубики как хочет, и вид нового слоя
//! решает большинство. Что лежит под верхним слоем, не знает никто, пока не копнёт.

use crate::clay::POT_CLAY;
use crate::house::HOME_RADIUS;
use crate::lore::{Fuel, Thing, Tool, Truth};
use crate::plan::Into;
use crate::{Goal, Hex, Item, Settler, Terrain, Tile, World, noise, terrain};

/// Из стольких кубиков складывается слой, и столько же выходит, когда его выкапывают.
pub const LAYER: u32 = 3;
/// Глубже этого двор без просьбы не ровняют.
const YARD: u32 = 2;
/// Столько кирпичей встаёт вокруг костра.
pub const HEARTH: usize = 9;
const FEELING_TICKS: u64 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matter {
    Turf,
    Clay,
    /// Обожжённая глина.
    Brick,
}

impl Matter {
    pub const ALL: [Matter; 3] = [Matter::Turf, Matter::Clay, Matter::Brick];

    pub fn label(self) -> &'static str {
        match self {
            Matter::Turf => "земля",
            Matter::Clay => "глина",
            Matter::Brick => "кирпич",
        }
    }
}

/// Кубик почвы. `grade` — от светлого к тёмному, 0..=2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cube {
    pub matter: Matter,
    pub grade: u8,
}

impl Cube {
    pub const COUNT: usize = 9;

    pub fn index(self) -> usize {
        self.matter as usize * 3 + self.grade as usize
    }

    fn of(matter: Matter) -> [Cube; 3] {
        [0, 1, 2].map(|grade| Cube { matter, grade })
    }
}

/// Сколько каких кубиков, по `Cube::index`.
pub(crate) type Pile = [u32; Cube::COUNT];

fn amount(pile: &Pile, matter: Matter) -> u32 {
    Cube::of(matter).iter().map(|c| pile[c.index()]).sum()
}

/// Какие кубики берут первыми.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// Каких больше.
    Most,
    Dark,
    Light,
}

/// Вынуть столько кубиков.
fn draw(pile: &mut Pile, matter: Matter, n: u32, pick: Pick) -> Vec<Cube> {
    let mut order = Cube::of(matter);
    order.sort_by_key(|c| match pick {
        Pick::Most => -(pile[c.index()] as i64),
        Pick::Dark => -(c.grade as i64),
        Pick::Light => c.grade as i64,
    });
    let mut taken = Vec::new();
    for cube in order {
        while (taken.len() as u32) < n && pile[cube.index()] > 0 {
            pile[cube.index()] -= 1;
            taken.push(cube);
        }
    }
    taken
}

fn spread(pile: &Pile, matter: Matter, rows: usize) -> Vec<Cube> {
    let mut pile = *pile;
    let mut shown = Vec::new();
    // По очереди из каждой кучки: виден каждый сорт, какой там есть.
    while shown.len() < rows && amount(&pile, matter) > 0 {
        for cube in Cube::of(matter) {
            if pile[cube.index()] > 0 && shown.len() < rows {
                pile[cube.index()] -= 1;
                shown.push(cube);
            }
        }
    }
    shown
}

/// Чего в куче больше. Поровну — побеждает то, что легло последним.
pub(crate) fn prevailing(cubes: &[Cube]) -> Option<Cube> {
    let votes = |c: &Cube| cubes.iter().filter(|o| *o == c).count();
    cubes.iter().max_by_key(|c| votes(c)).copied()
}

/// Закон почвы этого мира. Бросается один раз, когда мир рождается: насколько тёмное отличается
/// от светлого, в каждом мире своё, но порядок всегда один.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Earth {
    /// За сколько тиков сохнет вылепленное.
    pub(crate) drying: u32,
    /// Плотность глины и плодородие земли, 0..1 по сортам.
    density: [f32; 3],
    fertility: [f32; 3],
}

impl Earth {
    pub(crate) fn new(seed: u64) -> Earth {
        let roll = |k| noise::hash01(seed ^ 271, k, 0, 0);
        let rising = |salt: i64| [0, 1, 2].map(|k| (k as f32 + roll(salt + k)) / 3.0);
        Earth { drying: crate::odds::Law::ClayDries.of(seed, 0) as u32, density: rising(10), fertility: rising(20) }
    }

    /// Сколько варок выдерживает горшок из такой глины.
    pub(crate) fn strength(&self, grade: u8) -> u32 {
        (12.0 + 24.0 * self.density[grade as usize]) as u32
    }

    /// Плотную глину дольше копать.
    fn toil(&self, cube: Cube) -> u32 {
        match cube.matter {
            Matter::Turf => 20,
            _ => (15.0 + 45.0 * self.density[cube.grade as usize]) as u32,
        }
    }

    /// Какую долю дров бережёт один кирпич у костра.
    fn saving(&self, grade: u8) -> f32 {
        0.01 + 0.025 * self.density[grade as usize]
    }

    /// Во сколько раз быстрее обычного здесь всё растёт.
    pub(crate) fn vigour(&self, tile: &Tile) -> f32 {
        match tile.soils.last() {
            Some(c) if c.matter == Matter::Turf => 0.3 + 1.5 * self.fertility[c.grade as usize],
            _ => 1.0,
        }
    }
}

/// Слои снизу вверх. У каждого своя карта толщины: где она сошла на нет, слоя не бывает,
/// поэтому соседние гексы складываются в пласты.
pub(crate) fn strata(seed: u64, hex: Hex, drift: f32) -> Vec<Cube> {
    let (height, moisture) = (terrain::height(seed, hex, drift), terrain::moisture(seed, hex, drift));
    let mut soils = Vec::new();
    for grade in (0..3u8).rev() {
        if terrain::field(seed, 20 + grade as u64, 7.0, hex, drift) > 0.46 {
            soils.push(Cube { matter: Matter::Clay, grade });
        }
    }
    // Влага копит плодородное, а с возвышенностей и у самой воды его смывает.
    let wealth = 0.9 * (moisture - 0.5) - 1.2 * (height - 0.52).max(0.0);
    for grade in 0..3u8 {
        let thin = 0.40 + 0.06 * grade as f32 - wealth;
        if height >= terrain::SHORE && terrain::field(seed, 30 + grade as u64, 7.0, hex, drift) > thin {
            soils.push(Cube { matter: Matter::Turf, grade });
        }
    }
    soils
}

impl Tile {
    /// Чем гекс стал теперь: видно только верхний слой.
    pub(crate) fn surface(&mut self) {
        self.terrain = match self.soils.last().map(|c| c.matter) {
            Some(Matter::Turf) => Terrain::Grass,
            Some(_) => Terrain::Clay,
            None if self.wet => Terrain::Water,
            None => Terrain::Floor,
        };
        (self.growth, self.crop, self.young, self.sown) = (0, None, false, false);
        (self.sower, self.loosened) = (None, None);
    }

    /// Открытая земля: ничего не растёт и не лежит, кроме травы.
    pub(crate) fn plain(&self) -> bool {
        self.terrain.open() && self.crop.is_none() && self.logs == 0 && self.pelts == 0
    }

    /// Есть ли здесь то, что собрались добывать. Копать можно и сквозь высокую траву.
    pub(crate) fn offers(&self, thing: Thing) -> bool {
        Thing::at(self) == Some(thing) || (thing == Thing::Turf && self.terrain == Terrain::Grass && self.plain())
    }
}

/// О чём просит игрок: выкопать слой или уложить новый.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chore {
    Dig,
    Fill,
}

impl Settler {
    /// Кубики в руках.
    pub fn held_cubes(&self) -> Vec<Cube> {
        Matter::ALL.into_iter().flat_map(|m| spread(&self.cubes, m, 6)).collect()
    }
}

/// Сколько кубиков уходит на гекс воды: у глубины дно ниже, а склоны шире, поэтому растёт квадратом.
/// Лужа 3, брод 4, 7 и 12, а дальше 19, 28 и 39.
pub fn filling(depth: u32) -> u32 {
    LAYER + depth * depth
}

impl World {
    /// Сколько кубиков ещё нужно, чтобы здесь стало ровно и сухо.
    pub fn missing(&self, hex: Hex) -> u32 {
        let have = self.tiles.get(&hex).map_or(0, |t| t.heap.len() as u32);
        // Соседнюю воду могли засыпать, и здесь стало мельче: последний кубик всё равно за человеком.
        self.depth(hex).map_or(LAYER, filling).saturating_sub(have).max(1)
    }

    pub fn stocked_cubes(&self, matter: Matter, rows: usize) -> Vec<Cube> {
        spread(&self.yard.cubes, matter, rows)
    }

    pub(crate) fn cubes_in_stock(&self, matter: Matter) -> u32 {
        amount(&self.yard.cubes, matter)
    }

    /// Кирпичи вокруг костра.
    pub fn hearth(&self) -> &[Cube] {
        &self.yard.hearth
    }

    /// Обложенный кирпичом костёр держит жар и ест меньше дров.
    #[cfg(test)]
    pub(crate) fn appetite(&self) -> f32 {
        self.hunger_of(&self.yard.hearth)
    }

    pub(crate) fn hunger_of(&self, bricks: &[Cube]) -> f32 {
        1.0 - bricks.iter().map(|b| self.earth.saving(b.grade)).sum::<f32>()
    }

    pub fn chores(&self) -> &[(Hex, Chore)] {
        &self.chores
    }

    /// Просит выкопать или замостить гекс; повторная просьба отменяет первую.
    pub fn toggle_chore(&mut self, hex: Hex, chore: Chore) {
        let same = self.chores.contains(&(hex, chore));
        self.chores.retain(|c| c.0 != hex);
        if !same && self.is_safe(hex) && self.allows(hex, chore) {
            self.chores.push((hex, chore));
            self.make_wish(hex, crate::wish::Want::Soil(chore));
        }
    }

    /// Можно ли здесь копать или мостить.
    fn allows(&self, hex: Hex, chore: Chore) -> bool {
        let Some(tile) = self.tiles.get(&hex).filter(|_| !self.built_on(hex)) else { return false };
        match chore {
            Chore::Dig => tile.plain() && !tile.soils.is_empty(),
            Chore::Fill => tile.plain() || tile.terrain == Terrain::Water,
        }
    }

    /// Занят ли гекс тем, что стоит на земле.
    pub(crate) fn built_on(&self, hex: Hex) -> bool {
        self.furniture_at(hex).is_some()
            || self.hallowed(hex)
            || self.sites.contains(&hex)
            || self.lamps.iter().any(|l| l.pos == hex)
            || self.blocked(hex)
            || self.bridge(hex).is_some()
            || self.yards().any(|y| y.pit.as_ref().is_some_and(|p| p.pos == hex))
            || self.bells().any(|b| b.pos == hex)
            || self.den_at(hex)
    }

    /// Копают ли здесь без просьбы: двор берегут.
    pub(crate) fn quarry(&self, hex: Hex) -> bool {
        self.to_fire(hex) > HOME_RADIUS && !self.built_on(hex)
    }

    pub(crate) fn toil(&self, tool: Tool, thing: Thing, hex: Hex) -> u32 {
        match self.tiles.get(&hex).and_then(|t| t.soils.last()) {
            Some(&cube) if matches!(thing, Thing::Clay | Thing::Turf) => self.earth.toil(cube),
            _ => thing.effort(tool),
        }
    }

    /// Кто знает толк в сортах, пускает тёмное в дело, а мостит светлым. Остальным всё равно.
    fn picks(&self, s: &Settler, matter: Matter) -> Pick {
        let knows = match matter {
            Matter::Turf => s.holds(Truth::RichSoil),
            _ => s.holds(Truth::DenseClay),
        };
        match s.goal {
            _ if !knows => Pick::Most,
            Goal::Lay(hex) if !self.enriching(hex) => Pick::Light,
            // Дым любая земля держит одинаково.
            Goal::Char(_) => Pick::Light,
            _ => Pick::Dark,
        }
    }

    pub(crate) fn take_cubes(&mut self, i: usize, matter: Matter, n: u32) {
        let pick = self.picks(&self.settlers[i], matter);
        self.settlers[i].cubes = Pile::default();
        for cube in draw(&mut self.yard.cubes, matter, n, pick) {
            self.settlers[i].cubes[cube.index()] += 1;
        }
    }

    /// Вынуть кубики из рук вместе с ношей.
    pub(crate) fn spend_cubes(&mut self, i: usize, matter: Matter, n: u32) -> Vec<Cube> {
        let s = &mut self.settlers[i];
        let spent = draw(&mut s.cubes, matter, n, Pick::Most);
        let left = amount(&s.cubes, matter);
        s.carry = (left > 0).then_some((Item::Cube(matter), left));
        spent
    }

    pub(crate) fn store_cubes(&mut self, cubes: &[Cube]) {
        for c in cubes {
            self.yard.cubes[c.index()] += 1;
        }
    }

    /// Выкопать верхний слой или подобрать лежащие кубики. Слой отдаёт кубики своего цвета,
    /// из чего бы его ни сложили.
    pub(crate) fn dig(&mut self, i: usize, hex: Hex) {
        let Some(tile) = self.tiles.get_mut(&hex) else { return };
        let Some(&top) = tile.heap.last().or(tile.soils.last()) else { return };
        let item = Item::Cube(top.matter);
        let s = &mut self.settlers[i];
        if s.room(item) < LAYER {
            return;
        }
        let dug = tile.heap.is_empty();
        let found = if dug {
            tile.soils.pop();
            tile.surface();
            self.chores.retain(|c| *c != (hex, Chore::Dig));
            vec![top; LAYER as usize]
        } else {
            let (mine, rest) = tile.heap.iter().partition(|c| c.matter == top.matter);
            tile.heap = rest;
            mine
        };
        if s.carry.is_none() {
            s.cubes = Pile::default();
        }
        s.carry = Some((item, s.carried(item) + found.len() as u32));
        for c in found {
            s.cubes[c.index()] += 1;
        }
        if dug && top.matter == Matter::Clay {
            self.feel_clay(i);
        }
        if dug && self.asked_of(hex, Chore::Dig) {
            self.fulfil(i, hex);
        }
        if dug {
            self.strike_hoard(i, hex);
        }
        self.seep(i, hex);
    }

    /// Уложить кубики. Как только их хватает на слой, он готов, и вид его решает большинство.
    pub(crate) fn lay(&mut self, i: usize, matter: Matter, n: u32, hex: Hex) -> bool {
        if !self.allows(hex, Chore::Fill) || self.settlers[i].carried(Item::Cube(matter)) == 0 {
            return false;
        }
        let space = self.missing(hex);
        let cubes = self.spend_cubes(i, matter, n.min(space));
        let name = self.settlers[i].name;
        let Some(tile) = self.tiles.get_mut(&hex) else { return false };
        let laid = cubes.len() as u32;
        tile.heap.extend(cubes);
        if laid < space {
            return true;
        }
        let (drained, layer) = (tile.terrain == Terrain::Water, prevailing(&tile.heap));
        tile.wet |= drained;
        tile.heap.clear();
        tile.soils.extend(layer);
        tile.surface();
        self.chores.retain(|c| *c != (hex, Chore::Fill));
        if self.asked_of(hex, Chore::Fill) {
            self.fulfil(i, hex);
            if drained {
                self.dried_for_spirit(i);
            }
        }
        self.stats.paved += 1;
        self.settlers[i].feel(("ровная земля под ногами", 5.0), self.tick + FEELING_TICKS);
        if drained {
            self.log(format!("{name}: где была вода, теперь можно ходить"));
        }
        true
    }

    /// Обжечь глину, что в руках: каждый ком становится кирпичом того же сорта.
    pub(crate) fn bake(&mut self, i: usize) -> bool {
        let n = self.settlers[i].carried(Item::Cube(Matter::Clay));
        if n == 0 {
            return false;
        }
        for c in self.spend_cubes(i, Matter::Clay, n) {
            let brick = Cube { matter: Matter::Brick, ..c };
            self.settlers[i].cubes[brick.index()] += 1;
        }
        self.settlers[i].carry = Some((Item::Cube(Matter::Brick), n));
        let fire = self.fire_at();
        self.lamps[fire].fuel = (self.lamps[fire].fuel - 0.3 * n as f32).max(0.1);
        self.stats.bricks += n;
        self.witness(i, Truth::Burns(Fuel::Clay));
        true
    }

    pub(crate) fn line_hearth(&mut self, i: usize, n: u32) -> bool {
        let space = (HEARTH - self.yard.hearth.len()) as u32;
        let bricks = self.spend_cubes(i, Matter::Brick, n.min(space));
        if bricks.is_empty() {
            return false;
        }
        self.yard.hearth.extend(bricks);
        if self.yard.hearth.len() == HEARTH {
            let name = self.settlers[i].name;
            self.log(format!("{name}: костёр обложен кирпичом и ест меньше дров"));
        }
        true
    }

    /// Нужны ли ещё кирпичи и знает ли кто-нибудь, как их делать.
    pub(crate) fn wants_bricks(&self) -> bool {
        let baker = |s: &Settler| s.holds(Truth::Burns(Fuel::Clay));
        (self.yard.hearth.len() < HEARTH || self.wants_kiln()) && self.settlers.iter().any(baker)
    }

    /// Сколько кирпичей нести к костру за раз: что лежит в запасе или сколько обжигают.
    pub(crate) fn bricks_for(&self, s: &Settler) -> u32 {
        self.load_of_bricks(s, (HEARTH - self.yard.hearth.len()) as u32)
    }

    pub(crate) fn load_of_bricks(&self, s: &Settler, space: u32) -> u32 {
        let held = s.carried(Item::Cube(Matter::Brick));
        let ready = if held > 0 { held } else { self.cubes_in_stock(Matter::Brick) };
        space.min(if ready > 0 { ready } else { LAYER })
    }

    /// Глина сверх той, что пойдёт на горшок и кирпич.
    pub(crate) fn spare(&self, matter: Matter) -> u32 {
        let pledged = match matter {
            Matter::Turf => 0,
            Matter::Clay if self.wants_bricks() || self.potless() => POT_CLAY,
            Matter::Clay => 0,
            Matter::Brick => return 0,
        };
        self.cubes_in_stock(matter).saturating_sub(pledged)
    }

    /// Чем мостить: что уже в руках, а из запаса то, чего больше. Одинаковые кубики не нужны.
    pub(crate) fn cubes_for(&self, s: &Settler, hex: Hex) -> Option<(Matter, u32)> {
        self.tiles.get(&hex)?;
        let space = self.missing(hex);
        if let Some((item, n)) = s.carry {
            let Item::Cube(matter) = item else { return None };
            return (matter != Matter::Brick).then_some((matter, n.min(space)));
        }
        if self.enriching(hex) {
            let have = self.cubes_in_stock(Matter::Turf);
            return (have >= space).then_some((Matter::Turf, space));
        }
        let asked = self.chores.contains(&(hex, Chore::Fill));
        let have = |m| if asked { self.cubes_in_stock(m) } else { self.spare(m) };
        let (matter, n) = [Matter::Turf, Matter::Clay].map(|m| (m, have(m))).into_iter().max_by_key(|x| x.1)?;
        (n > 0).then_some((matter, n.min(space).min(s.room(Item::Cube(matter)).max(LAYER))))
    }

    /// Неровность во дворе: голая скала, мелкая вода или начатая кладка. Воду засыпают, только если
    /// её хватает и дальше от дома, и начинают с мелкого: глубокое без просьбы не трогают.
    pub(crate) fn hollow(&self) -> Option<Hex> {
        let near = self.around_fire(HOME_RADIUS);
        let water = |h: &&Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water);
        let far = self.safe.iter().filter(water).any(|h| h.distance(self.yard.pos) > HOME_RADIUS);
        let uneven = |h: &Hex| {
            let Some(tile) = self.tiles.get(h) else { return false };
            let bare = tile.terrain == Terrain::Floor || (far && self.depth(*h).is_some_and(|d| d <= YARD));
            (bare || !tile.heap.is_empty()) && self.is_safe(*h) && self.allows(*h, Chore::Fill)
        };
        let yard = near.iter().flat_map(|h| h.neighbors().into_iter().chain([*h]));
        let yard = yard.filter(|h| (2..HOME_RADIUS).contains(&h.distance(self.yard.pos)));
        yard.filter(uneven).min_by_key(|h| (self.depth(*h).unwrap_or(0), h.distance(self.yard.pos), h.q, h.r))
    }

    /// Насколько не хватает кубиков на просьбы игрока и ровный двор.
    pub(crate) fn turf_need(&self) -> f32 {
        let have = self.cubes_in_stock(Matter::Turf) + self.spare(Matter::Clay);
        if have >= LAYER {
            0.0
        } else if self.chores.iter().any(|c| c.1 == Chore::Fill && self.agreed(c.0)) {
            0.5
        } else if self.wants_cover() {
            0.36
        } else if self.hollow().is_some() {
            0.28
        } else if self.wants_smoke_turf() {
            0.26
        } else {
            0.0
        }
    }

    /// Копать и мостить по просьбе, ровнять двор, обкладывать костёр кирпичом.
    pub(crate) fn weigh_soil(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Lay(_) | Goal::Line | Goal::Raise(_)) {
            return options.push((s.goal, 0.6));
        }
        if self.is_high() || s.carry.is_some_and(|c| !matches!(c.0, Item::Cube(_))) {
            return;
        }
        let busy = |goal| self.others_after(i, |g| g == goal) > 0.0;
        let steps = self.reachable(s.pos, false);
        let walk = |hex: Hex| hex.neighbors().iter().chain([&hex]).filter_map(|h| steps.get(h)).min().copied();
        for &(hex, chore) in &self.chores {
            let Some(d) = walk(hex).filter(|_| self.allows(hex, chore) && self.wills(s, hex)) else { continue };
            let goal = match (chore, self.tiles[&hex].soils.last()) {
                (Chore::Fill, _) if self.cubes_for(s, hex).is_some() => Goal::Lay(hex),
                (Chore::Dig, Some(c)) if s.room(Item::Cube(c.matter)) >= LAYER => {
                    Goal::Gather(Item::Cube(c.matter), hex)
                }
                _ => continue,
            };
            let taken = self.others_after(i, |g| g.target() == Some(hex)) > 0.0;
            if !taken {
                options.push((goal, 0.6 - 0.01 * d as f32));
            }
        }
        let fed = self.fire().fuel > 12.0;
        let ready = self.cubes_in_stock(Matter::Brick) > 0
            || (self.cubes_in_stock(Matter::Clay) >= LAYER && s.holds(Truth::Burns(Fuel::Clay)) && !self.potless());
        if self.yard.hearth.len() < HEARTH && s.carry.is_none() && fed && ready && !busy(Goal::Line) {
            options.push((Goal::Line, 0.34));
        }
        self.weigh_kiln(i, options);
        let enough = self.cubes_in_stock(Matter::Turf) + self.spare(Matter::Clay) >= LAYER;
        if let Some(hex) = self.hollow().filter(|&h| enough && !busy(Goal::Lay(h)) && walk(h).is_some()) {
            options.push((Goal::Lay(hex), 0.26));
        }
        self.weigh_moat(i, |h| walk(h).is_some(), options);
    }

    /// Положить кубики туда, куда их несли.
    pub(crate) fn put_cubes(&mut self, i: usize, matter: Matter, n: u32, into: Into) -> bool {
        match into {
            Into::Stock => {
                let cubes = self.spend_cubes(i, matter, n);
                self.store_cubes(&cubes);
            }
            Into::Hearth => return self.line_hearth(i, n),
            Into::Mound(hex) => return self.cover_mound(i, matter, n, hex),
            Into::Kiln(hex) => return matter == Matter::Brick && self.raise_kiln(i, n, hex),
            Into::Lamp(_) => {
                let Some(fuel) = Fuel::of(Item::Cube(matter)) else { return false };
                self.witness(i, Truth::Burns(fuel));
                // Земля в огне пропадает, а глина каменеет.
                let cubes = self.spend_cubes(i, matter, n);
                if matter == Matter::Turf {
                    self.smother();
                }
                if matter == Matter::Clay {
                    let bricks: Vec<Cube> = cubes.iter().map(|c| Cube { matter: Matter::Brick, ..*c }).collect();
                    self.stats.bricks += n;
                    self.store_cubes(&bricks);
                }
            }
            Into::Pot | Into::Rack | Into::Tub | Into::Line | Into::Vat | Into::Soil(_) | Into::Pit(_) | Into::Lid => {
                return false;
            }
        }
        true
    }
}
