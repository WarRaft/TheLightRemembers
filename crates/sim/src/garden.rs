//! Огород: он не постройка, а вывод из увиденного.
//!
//! Где ели, там из огрызка иногда что-то вырастает само. Заметив росток, начинают сажать нарочно,
//! а заметив, что на тёмной земле всё гуще, носят тёмную землю к дому.

use crate::fruit::State;
use crate::fruit::{Crop, Size};
use crate::house::HOME_RADIUS;
use crate::lore::{Thing, Tool, Truth};
use crate::soil::{LAYER, Matter};
use crate::{Action, Cube, Fruit, Goal, Hex, Item, Kind, Settler, World, noise};

const FEELING_TICKS: u64 = 1_500;
/// С такой высоты росток уже не спутать с травой.
const SPROUT: u8 = 15;

impl World {
    /// Посадить: вырастет то же самое и там же, где этому виду положено расти.
    pub(crate) fn plant(&mut self, hex: Hex, kind: Kind) {
        let place = self.laws[kind.index()].nature.place;
        let Some(tile) = self.tiles.get_mut(&hex) else { return };
        let crop = Crop { kind, place, left: [0; 3] };
        (tile.terrain, tile.crop, tile.growth) = (crop.terrain(), Some(crop), 0);
        (tile.young, tile.sown) = (true, true);
    }

    /// Место под посадку: открытая земля, на которой ничего не стоит.
    fn arable(&self, hex: Hex) -> bool {
        self.vacant(hex) && self.tiles[&hex].top().is_some_and(|c| c.matter == Matter::Turf)
    }

    /// Огрызок бросают под ноги, и изредка он прорастает. Кто знает про семена, тот их не бросает.
    pub(crate) fn drop_core(&mut self, i: usize, kind: Kind) {
        let s = &self.settlers[i];
        if s.holds(Truth::Sprouts) {
            return;
        }
        let pos = s.pos;
        if self.tiles.values().any(|t| t.young) {
            return self.litter(pos, kind);
        }
        // Насколько семена живучи, у каждого мира своё.
        let odds = self.odds(crate::odds::Chance::SeedTakes);
        let roll = noise::hash(self.seed ^ 307, s.id as i64, self.tick as i64, 0);
        let hex = s.pos.neighbors()[(roll % 6) as usize];
        if noise::hash01(roll, 1, 0, 0) < odds && self.arable(hex) {
            self.plant(hex, kind);
        } else {
            self.litter(pos, kind);
        }
    }

    /// Посадить плод из рук.
    pub(crate) fn sow(&mut self, i: usize, fruit: Fruit, hex: Hex) -> bool {
        let left = self.settlers[i].carried(Item::Fruit(fruit)).checked_sub(1);
        let fit = self.tiles.get(&hex).is_some_and(|t| t.plain() && t.heap.is_empty() && !self.built_on(hex));
        let turf = self.tiles.get(&hex).and_then(|t| t.top()).is_some_and(|c| c.matter == Matter::Turf);
        let (Some(left), true) = (left, fit && turf) else { return false };
        self.plant(hex, fruit.kind);
        self.stats.sown += 1;
        let sung = std::mem::take(&mut self.settlers[i].sowing_sung);
        if let Some(tile) = self.tiles.get_mut(&hex) {
            tile.sower = Some((self.settlers[i].id, sung));
        }
        self.sown_with(i, sung);
        let (now, name) = (self.tick, self.settlers[i].name);
        let s = &mut self.settlers[i];
        s.carry = (left > 0).then_some((Item::Fruit(fruit), left));
        if s.holds(Truth::Sprouts) {
            s.feel(("посажено своими руками", 5.0), now + FEELING_TICKS);
        } else {
            s.speech = Some(("А если закопать?", now + 40));
            s.muse(now);
            self.log(format!("{name}: плод закопан в землю, что-то будет"));
        }
        true
    }

    /// Мимо ростка проходят не глядя, пока однажды не вспомнят, что здесь ели.
    pub(crate) fn notice_sprout(&mut self, i: usize) {
        let s = &self.settlers[i];
        if s.holds(Truth::Sprouts) {
            return;
        }
        let sprout = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.young && t.growth >= SPROUT);
        let near = s.pos.neighbors().iter().chain([&s.pos]).any(sprout);
        // Чем чаще мимо ростка ходят, тем вернее вспомнят.
        let odds = self.odds(crate::odds::Chance::Sprout);
        if near && self.dawns(i, crate::odds::Glimpse::Truth(Truth::Sprouts), odds) {
            self.discover(i, Truth::Sprouts, "наблюдение");
            self.stats.by_chance += 1;
            self.settlers[i].speech = Some(("Здесь лежал плод, а теперь росток!", self.tick + 50));
        }
    }

    /// Видно ли отсюда, что на тёмной земле всё гуще: рядом должна быть светлая, и на ней пусто.
    pub(crate) fn contrast(&self, hex: Hex) -> bool {
        let turf = |h: &Hex| {
            let tile = self.tiles.get(h)?;
            let cube = tile.top().filter(|c| c.matter == Matter::Turf)?;
            Some((cube.grade, tile.growth, tile.crop.is_some()))
        };
        let Some((2, ..)) = turf(&hex) else { return false };
        let ring = hex.neighbors();
        ring.iter().filter_map(turf).any(|(grade, growth, crop)| grade < 2 && !crop && growth < 40)
    }

    /// Плод, который не жалко и стоит посадить.
    pub(crate) fn seed_for(&self, s: &Settler) -> Option<Fruit> {
        let worth = |item: Item| {
            let Item::Fruit(f) = item else { return None };
            if !matches!(f.state, State::Fresh | State::Wilted) {
                return None;
            }
            let nature = self.laws[f.kind.index()].nature;
            let crop = Crop { kind: f.kind, place: nature.place, left: [0; 3] };
            // Один большой плод с земли даёт один такой же: сажать его незачем.
            let gain = crop.perennial() || nature.size != Size::Big;
            let esteem = self.worth_carrying(s, f.kind);
            let smaller = 0.05 * (2 - f.size as i32) as f32;
            (gain && esteem > 0.3).then_some((f, esteem + smaller + self.for_others(s, f.kind)))
        };
        if let Some((item, _)) = s.carry {
            return worth(item).map(|w| w.0);
        }
        let stocked = Item::foods().filter(|&i| self.stock(i) > 0).filter_map(worth);
        stocked.max_by(|a, b| a.1.total_cmp(&b.1)).map(|w| w.0)
    }

    /// Сколько у дома растёт посаженного и дикого: по кусту на человека хватает.
    pub(crate) fn garden(&self) -> usize {
        let home = |h: &Hex| h.distance(self.yard.pos) <= HOME_RADIUS;
        self.tiles.iter().filter(|(h, t)| home(h) && t.crop.is_some()).count()
    }

    /// Где сажать: подальше от огня, рядом с уже посаженным и подальше от стола.
    fn garden_spot(&self, s: &Settler) -> Option<(Hex, u8)> {
        let table = self.table().or_else(|| self.table_spot());
        let home = self.around_fire(HOME_RADIUS);
        let wise = s.holds(Truth::RichSoil);
        let spots = home.iter().filter(|h| h.distance(self.yard.pos) >= 3 && self.arable(**h));
        let spots = spots.filter(|h| table.is_none_or(|t| t.distance(**h) > 1));
        let grade = |h: Hex| self.tiles[&h].top().map_or(0, |c| c.grade);
        let kin = |h: Hex| {
            let near = h.neighbors();
            near.iter().filter(|n| self.tiles.get(n).is_some_and(|t| t.crop.is_some())).count()
        };
        // Кто не знает, чем хороша тёмная земля, на цвет не смотрит.
        let loose = |h: Hex| s.holds(Truth::LooseGrows) && self.crumbly(&self.tiles[&h]) >= 0.5;
        let key = |h: Hex| (if wise { grade(h) } else { 0 }, loose(h), kin(h), h.q, h.r);
        spots.copied().max_by_key(|&h| key(h)).map(|h| (h, grade(h)))
    }

    /// Кладут ли сюда кубики ради земли получше: по траве больше ни за чем не мостят.
    pub(crate) fn enriching(&self, hex: Hex) -> bool {
        let asked = self.chores.iter().any(|c| c.0 == hex);
        !asked && self.tiles.get(&hex).and_then(|t| t.top()).is_some_and(|c| c.matter == Matter::Turf)
    }

    /// Самый тёмный сорт, которого в запасе хватит на слой.
    fn finest(&self, matter: Matter) -> Option<u8> {
        (0..3u8).rev().find(|&grade| self.yard.cubes[Cube { matter, grade }.index()] >= LAYER)
    }

    /// Где накопать сорта темнее `than`: сперва самого тёмного, а из одинакового ближнего.
    pub(crate) fn darker_soil(&self, i: usize, thing: Thing, than: Option<u8>) -> Option<(u32, i32, i32)> {
        let s = &self.settlers[i];
        let found = self.reachable(s.pos, false).into_iter().filter_map(|(h, d)| {
            let tile = self.tiles.get(&h).filter(|t| t.offers(thing) && t.heap.is_empty())?;
            let grade = tile.top()?.grade;
            let free = self.quarry(h) && !self.claimed(i, h) && than.is_none_or(|t| grade > t);
            free.then_some((std::cmp::Reverse(grade), d, h.q, h.r))
        });
        found.min().map(|(_, d, q, r)| (d, q, r))
    }

    /// Сажать у дома, а сперва, если знают зачем, подсыпать тёмной земли.
    pub(crate) fn weigh_garden(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Sow(_)) {
            return options.push((s.goal, 0.6));
        }
        let people = self.folk();
        let tending =
            |g| matches!(g, Goal::Sow(_) | Goal::Till(_) | Goal::Lay(_) | Goal::Gather(Item::Cube(Matter::Turf), _));
        if s.carry.is_some() || self.is_high() || self.others_after(i, tending) > 0.0 {
            return;
        }
        // Последнее не сажают: сперва нужно дожить до урожая.
        let seed = self.seed_for(s).filter(|_| self.meals() > people as f32);
        if !s.holds(Truth::Sprouts) {
            // Землю уже копали, плод лишний, а руки свободны.
            let curious = s.holds(Truth::Yields(Tool::Hand, Thing::Turf)) && !self.tiles.values().any(|t| t.young);
            if let Some(score) = s.leisure(self.tick).filter(|_| curious && seed.is_some() && self.whim(s, 71, 4) == 0)
                && let Some((hex, _)) = self.garden_spot(s)
            {
                options.push((Goal::Sow(hex), score));
            }
            return;
        }
        if seed.is_none() || self.garden() >= people {
            return;
        }
        let Some((hex, grade)) = self.garden_spot(s) else { return };
        if s.holds(Truth::RichSoil) && grade < 2 {
            if self.finest(Matter::Turf).is_some_and(|g| g > grade) {
                return options.push((Goal::Lay(hex), 0.40));
            }
            // Землю уже несут: подождать проще, чем потом пересаживать.
            let held = |o: &Settler| o.carried(Item::Cube(Matter::Turf)) > 0;
            if self.settlers.iter().any(|o| held(o) && o.held_cubes().iter().any(|c| c.grade > grade)) {
                return;
            }
            if let Some((d, q, r)) = self.darker_soil(i, Thing::Turf, Some(grade)).filter(|spot| spot.0 <= 15) {
                return options.push((Goal::Gather(Item::Cube(Matter::Turf), Hex::new(q, r)), 0.40 - 0.01 * d as f32));
            }
        }
        if self.tills(s, hex) {
            return options.push((Goal::Till(hex), 0.41));
        }
        options.push((Goal::Sow(hex), 0.40));
    }

    /// Что выдаёт сорт земли или глины. Видно это только на деле и только при сравнении.
    pub(crate) fn telling_sort(&self, i: usize, action: Action) -> Option<(Truth, &'static str)> {
        match action {
            Action::Extract(_, Thing::Grass, hex) | Action::Pick(_, hex) if self.contrast(hex) => {
                Some((Truth::RichSoil, "На тёмной земле-то как густо!"))
            }
            Action::Bake(_) if self.settlers[i].held_cubes().iter().any(|c| c.grade == 2) => {
                Some((Truth::DenseClay, "Тёмный кирпич так и звенит!"))
            }
            Action::Cook if self.outlasted() => Some((Truth::DenseClay, "Светлый горшок давно бы треснул!")),
            _ => None,
        }
    }
}
