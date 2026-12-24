//! Второй костёр: огонь можно развести и там, где лес, а не носить лес туда, где огонь.
//!
//! Додумываются до этого вдали от дома, с охапкой дров в одной руке и факелом в другой. Разводят там,
//! где дров вокруг вдоволь, и только если дома без них обойдутся. У нового огня свой двор: спят, едят
//! и копят дрова там. Кончится лес, еда или терпение — возвращаются, прихватив то, чего не хватает дома.

use crate::fruit::STARVING;
use crate::lore::{Source, Truth};
use crate::odds::{Chance, Glimpse};
use crate::settler::Trait;
use crate::society::Value;
use crate::wood::Logs;
use crate::yard::Yard;
use crate::{Cut, Goal, Hex, Item, Lamp, Settler, Terrain, Tide, World};

/// Ближе света старого костра хватает и так, а дальше к нему уже не добежать.
pub(crate) const APART: std::ops::RangeInclusive<u32> = 13..=18;
/// С меньшей охапкой огонь погаснет раньше, чем принесут ещё.
pub(crate) const ARMFUL: f32 = 3.0;
/// Сколько огня в дровах должно стоять и лежать вокруг.
pub(crate) const WOODS: f32 = 12.0;
const WOODS_RANGE: u32 = 4;
/// Сколько людей живёт у старого костра, прежде чем кто-то поселится отдельно, и сколько места у нового.
pub(crate) const ENOUGH_HOME: usize = 4;
pub(crate) const CAMP_ROOM: usize = 2;
/// Обжившись, какое-то время не думают о переезде.
pub(crate) const SETTLED: u64 = 1_500;
/// Насколько дорог должен быть живущий там.
const DEAR: f32 = 15.0;
/// Пора собираться: огонь слабеет, а кормить его нечем. Факел от него ещё зажечь можно.
const FADING: f32 = 9.0;
const FEELING_TICKS: u64 = 1_500;
/// Как часто оглядываются, у какого огня оказались.
const GLANCE_TICKS: u64 = 10;
pub(crate) const KINDLE_TICKS: u32 = 60;

impl World {
    /// Насколько богато дровами вокруг: сколько огня в том, что видно.
    pub(crate) fn woods(&self, hex: Hex) -> f32 {
        let r = WOODS_RANGE as i32;
        let near = (-r..=r).flat_map(|q| (-r..=r).map(move |r| Hex::new(hex.q + q, hex.r + r)));
        let tiles = near.filter(|h| h.distance(hex) <= WOODS_RANGE).filter_map(|h| self.tiles.get(&h));
        tiles
            .map(|t| {
                let sticks = if t.terrain == Terrain::Tree { t.sticks } else { 0 };
                sticks as f32 * Cut::Stick.fire() + t.logs as f32 * Cut::Log.fire()
            })
            .sum()
    }

    /// Сколько огня в дровах, что у человека в руках.
    pub(crate) fn armful(s: &Settler) -> f32 {
        s.carry.map_or(0.0, |(item, n)| if let Item::Wood(cut) = item { n as f32 * cut.fire() } else { 0.0 })
    }

    /// Опять в такую даль за дровами: чем чаще ходят, тем вернее мысль, что огонь можно развести и здесь.
    pub(crate) fn muse_on_camp(&mut self, i: usize) {
        let s = &self.settlers[i];
        let far = !self.is_safe(s.pos) && self.to_fire(s.pos) >= *APART.start();
        if !far || s.torch == 0 || s.holds(Truth::Camp) || Self::armful(s) < ARMFUL {
            return;
        }
        let odds = self.odds(Chance::CampIdea);
        if self.dawns(i, Glimpse::Truth(Truth::Camp), odds) {
            self.discover(i, Truth::Camp, "догадка");
            self.settlers[i].speech = Some(("А если развести огонь прямо тут?", self.tick + 50));
        }
    }

    /// Где человек развёл бы второй костёр прямо сейчас.
    pub(crate) fn camp_site(&self, s: &Settler) -> Option<Hex> {
        let ready = s.holds(Truth::Camp) && s.torch > 2 * KINDLE_TICKS && Self::armful(s) >= ARMFUL;
        if !ready || self.is_safe(s.pos) || self.sea.tide != Tide::Calm || !self.yards.is_empty() {
            return None;
        }
        let fit = s.health > 60.0 && s.hunger < 65.0 && s.fatigue < 75.0;
        // Старый костёр без присмотра и без дров не бросают.
        let spare = self.folk() >= ENOUGH_HOME && self.fire().fuel > 12.0 && self.firewood() > 0.0;
        if !fit || !spare || !APART.contains(&self.to_fire(s.pos)) || self.woods(s.pos) < WOODS {
            return None;
        }
        let near = s.pos.neighbors().into_iter().filter(|h| APART.contains(&self.to_fire(*h)));
        near.filter(|h| self.campable(*h)).max_by_key(|h| (self.clear_around(*h), h.q, h.r))
    }

    fn clear_around(&self, hex: Hex) -> usize {
        hex.neighbors().iter().filter(|n| self.tiles.get(n).is_some_and(|t| t.terrain.open())).count()
    }

    /// Ровное пустое место, а вокруг есть где сидеть и спать.
    pub(crate) fn campable(&self, hex: Hex) -> bool {
        let open = self.tiles.get(&hex).is_some_and(|t| t.plain() && t.heap.is_empty()) && !self.built_on(hex);
        open && self.clear_around(hex) >= 3
    }

    /// Сложить дрова на новом месте и поднести факел.
    pub(crate) fn found(&mut self, i: usize, hex: Hex) -> bool {
        let s = &self.settlers[i];
        let Some((Item::Wood(cut), have)) = s.carry else { return false };
        // Пока шли, другой мог успеть раньше: третьему костру не бывать.
        if s.torch == 0 || self.built_on(hex) || !self.yards.is_empty() {
            return false;
        }
        let mut lamp = Lamp { pos: hex, fuel: 0.0, oil: false, fire: true };
        let (used, fire) = self.kindle(i, cut, have, lamp.capacity());
        lamp.feed(fire);
        self.settlers[i].carry = (have > used).then_some((Item::Wood(cut), have - used));
        if let Some(tile) = self.tiles.get_mut(&hex) {
            (tile.growth, tile.crop) = (0, None);
        }
        self.lamps.push(lamp);
        self.yards.push(Yard::new(hex));
        self.stats.camps += 1;
        let (name, now) = (self.settlers[i].name, self.tick);
        self.log(format!("{name}: второй костёр горит"));
        self.settlers[i].speech = Some(("Гори! Здесь и заночую", now + 50));
        self.settlers[i].feel(("свой огонь", 9.0), now + FEELING_TICKS);
        let foe = self.unbearable(&self.settlers[i]);
        self.settle(i, hex);
        self.part_ways(i, foe);
        true
    }

    /// Теперь человек живёт у этого костра.
    pub(crate) fn settle(&mut self, i: usize, fire: Hex) {
        let now = self.tick;
        let s = &mut self.settlers[i];
        (s.hearth, s.moved_at, s.guest) = (fire, now, None);
        // Кто видит, как другие живут у второго огня, тому объяснять уже не нужно.
        if !self.yards.is_empty() {
            s.realize(Truth::Camp, Source::Seen);
        }
    }

    pub(crate) fn burning(&self, fire: Hex) -> bool {
        self.lamps.iter().any(|l| l.fire && l.pos == fire && l.fuel > 0.0)
    }

    /// Где огонь, там и дом: если свой погас, а кормить его нечем, или до него не дойти по свету,
    /// живут у того, до которого добрались.
    pub(crate) fn rehome(&mut self, i: usize) {
        if self.yards.is_empty() {
            self.settlers[i].hearth = self.yard.pos;
            return;
        }
        let own = self.settlers[i].hearth;
        let lost = !self.is_fire(own);
        let cold = !lost && !self.burning(own) && {
            let before = self.visit(own);
            let bare = self.firewood() <= 0.0 && Self::armful(&self.settlers[i]) == 0.0;
            self.visit(before);
            bare
        };
        let s = &self.settlers[i];
        let other = self.lamps.iter().filter(|l| l.fire && l.pos != own && l.fuel > 0.0);
        let nearest = other.map(|l| l.pos).min_by_key(|p| (p.distance(s.pos), p.q, p.r));
        let washed_up = || {
            let idle = s.torch == 0 && self.is_safe(s.pos) && !matches!(s.goal, Goal::Move(_) | Goal::Visit(_));
            // Свет обоих сошёлся — живут, где жили.
            idle && !self.lit_around(own, u32::MAX).contains(&s.pos)
                && nearest.is_some_and(|p| self.lit_around(p, u32::MAX).contains(&s.pos))
        };
        let glance = (self.tick + i as u64).is_multiple_of(GLANCE_TICKS);
        if lost || cold || (glance && washed_up()) {
            self.settlers[i].hearth = nearest.unwrap_or(Hex::ORIGIN);
            if self.settlers[i].hearth != own {
                self.as_guest(i);
                self.reunite(i);
                self.rethink(i);
            }
        }
    }

    /// Погасший и забытый тьмой костёр пропадает вместе со всем, что у него лежало.
    pub(crate) fn forget_fires(&mut self) {
        if self.yards.is_empty() {
            return;
        }
        let lamps = &self.lamps;
        self.yards.retain(|y| y.pos == Hex::ORIGIN || lamps.iter().any(|l| l.fire && l.pos == y.pos));
    }

    /// Сколько еды на человека у этого костра, если спросить того, кто к нему собирается.
    fn plenty(&self, s: &Settler, yard: &Yard) -> f32 {
        let folk = self.settlers.iter().filter(|o| o.hearth == yard.pos).count().max(1);
        let food = Item::foods().filter(|&i| self.would_eat(s, i)).map(|i| yard.stock[i.index()]).sum::<u32>();
        food as f32 / folk as f32
    }

    /// Перебраться к другому огню.
    pub(crate) fn weigh_move(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.yards.is_empty() || s.heedless() || !s.knows_torch() {
            return;
        }
        if let Goal::Move(fire) = s.goal {
            if self.burning(fire) && s.hearth != fire {
                options.push((s.goal, 2.5));
            }
            return;
        }
        for yard in self.yards.iter().filter(|y| self.burning(y.pos)) {
            let pull = if yard.pos == Hex::ORIGIN { self.homesick(s, yard) } else { self.drawn(s, yard) };
            if pull > 0.0 {
                options.push((Goal::Move(yard.pos), pull));
            }
        }
    }

    /// Насколько тянет назад, к старому костру.
    fn homesick(&self, s: &Settler, home: &Yard) -> f32 {
        let alone = self.folk() == 1;
        // Факел зажигают, пока есть от чего.
        let fading = self.firewood() <= 0.0 && self.fire().fuel < FADING && s.carry.is_none();
        let hungry = s.hunger > STARVING - 10.0 && self.meals_for(s) <= 0.0 && self.plenty(s, home) > 0.0;
        // Перед приливом держатся вместе. Кому своё дороже, тот останется, но не один.
        let daring = s.cares(Value::Daring) > s.cares(Value::Safety);
        // Пока болит, гордость держит крепче осторожности и тоски, но не в одиночку перед приливом.
        let sulks = self.sulks(s);
        let wary = self.sea.tide == Tide::Omen && (alone || !daring && !sulks);
        let lonely = if alone && !sulks && s.loneliness > 70.0 { s.loneliness / 100.0 } else { 0.0 };
        let done = s.guest.is_some_and(|until| self.tick >= until);
        match () {
            _ if fading => 1.6,
            _ if hungry => 1.4,
            _ if wary => 1.2,
            // Простил или погостил — пора домой.
            _ if done || self.mended(s) => 0.9,
            _ => 0.8 * lonely,
        }
    }

    /// Насколько тянет ко второму костру: к своим и в тишину.
    fn drawn(&self, s: &Settler, camp: &Yard) -> f32 {
        let there = || self.settlers.iter().filter(|o| o.hearth == camp.pos);
        let room = (1..CAMP_ROOM).contains(&there().count()) && self.folk() >= ENOUGH_HOME - 1;
        let fit = s.health > 60.0 && s.hunger < 55.0 && s.fatigue < 60.0 && s.carry.is_none();
        let calm = self.sea.tide == Tide::Calm && self.tick > s.moved_at + SETTLED;
        if !room
            || !fit
            || !calm
            || self.on_watch(s.id)
            || there().any(|o| self.avoids(s, o.id) || o.left == Some(s.id))
        {
            return 0.0;
        }
        let bond = there().map(|o| self.bond(s.id, o.id)).fold(0.0, f32::max);
        let nature = 0.1 * (s.is(Trait::Brave) || s.is(Trait::Curious)) as u32 as f32 + 0.05 * s.cares(Value::Quiet);
        match () {
            // Там верят в то же, а здесь каждый знак — спор.
            _ if self.kindred_at(s, camp.pos) => 0.5 + nature,
            _ if bond < DEAR => 0.0,
            _ => 0.24 + bond / 300.0 + nature,
        }
    }

    /// Что захватить с собой: чего там меньше, чем здесь, — еды, а от второго костра и дров.
    pub(crate) fn move_load(&self, s: &Settler, fire: Hex) -> Option<(Item, u32)> {
        let yard = self.yards.iter().find(|y| y.pos == fire)?;
        if s.carry.is_some() {
            return s.carry;
        }
        // Одна рука нужна факелу.
        let share = |item: Item| self.stock(item).min(item.fits(1));
        if self.plenty(s, yard) < 1.0 && self.plenty(s, &self.yard) >= 2.0 {
            let food = Item::foods().filter(|&i| self.would_eat(s, i) && share(i) > 0);
            return food.max_by_key(|&i| (share(i), i.index())).map(|i| (i, share(i)));
        }
        let pile = |logs: &[Logs; Cut::ALL.len()], cut: Cut| logs[cut as usize].iter().sum::<u32>();
        let cuts = [Cut::Billet, Cut::Stick].into_iter();
        let more = |&c: &Cut| pile(&self.yard.woodpile, c) > pile(&yard.woodpile, c) + Item::Wood(c).fits(1);
        cuts.filter(more).map(|c| (Item::Wood(c), share(Item::Wood(c)))).find(|x| x.1 > 0)
    }

    /// Дошёл: теперь это его костёр.
    pub(crate) fn arrive(&mut self, i: usize, fire: Hex) -> bool {
        if !self.burning(fire) {
            return false;
        }
        let foe = self.unbearable(&self.settlers[i]);
        self.settle(i, fire);
        self.stats.moves += 1;
        let (name, now) = (self.settlers[i].name, self.tick);
        let (words, news) = match fire == Hex::ORIGIN {
            true => ("Я дома", "снова у старого костра"),
            false => ("Пустите к огню?", "теперь у второго костра"),
        };
        self.settlers[i].speech = Some((words, now + 40));
        self.log(format!("{name}: {news}"));
        if foe.is_some() {
            self.part_ways(i, foe);
        } else {
            self.reunite(i);
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::act::Progress;
    use crate::settler::TORCH_TICKS;
    use crate::{Action, Body};

    const WOOD: Item = Item::Wood(Cut::Stick);

    /// Ровная земля от костра до леса, что в пятнадцати шагах. Первый человек стоит в лесу с факелом и палками.
    pub(crate) fn woodland() -> World {
        let mut world = World::new(3);
        while world.settlers.len() < 5 {
            world.spawn(Hex::new(1, 1));
        }
        world.enlighten();
        for q in -6..=24 {
            for r in -10..=10 {
                let h = Hex::new(q, r);
                world.remember(h);
                let tile = world.tiles.get_mut(&h).unwrap();
                (tile.terrain, tile.crop, tile.logs, tile.sticks) = (Terrain::Clay, None, 0, 0);
                tile.heap.clear();
                if q >= 15 && r % 2 == 0 {
                    (tile.terrain, tile.sticks) = (Terrain::Tree, 4);
                }
            }
        }
        *world.stock_mut(WOOD) = 30;
        world.lamps[0].fuel = 28.0;
        for s in &mut world.settlers {
            (s.hunger, s.fatigue, s.health) = (10.0, 10.0, 100.0);
        }
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.carry) = (Hex::new(16, -1), TORCH_TICKS, Some((WOOD, 8)));
        world.relight();
        world
    }

    pub(crate) fn camped() -> (World, Hex) {
        let mut world = woodland();
        let hex = world.camp_site(&world.settlers[0]).expect("место есть");
        assert!(world.found(0, hex));
        world.relight();
        (world, hex)
    }

    #[test]
    fn far_from_home_with_wood_and_fire_one_thinks_of_a_second_campfire() {
        let mut world = woodland();
        for s in &mut world.settlers {
            s.truths.retain(|t| t.0 != Truth::Camp);
        }
        let musing = |world: &mut World| {
            for _ in 0..200 {
                world.muse_on_camp(0);
            }
            world.settlers[0].holds(Truth::Camp)
        };
        // Без дров, без огня или у самого дома такая мысль не приходит.
        world.settlers[0].carry = None;
        assert!(!musing(&mut world));
        (world.settlers[0].carry, world.settlers[0].torch) = (Some((WOOD, 8)), 0);
        assert!(!musing(&mut world));
        (world.settlers[0].pos, world.settlers[0].torch) = (Hex::new(3, 0), TORCH_TICKS);
        assert!(!musing(&mut world) && world.camp_site(&world.settlers[0]).is_none());
        world.settlers[0].pos = Hex::new(16, -1);
        assert!(musing(&mut world));
    }

    #[test]
    fn a_second_fire_needs_woods_around_and_plenty_at_home() {
        let world = woodland();
        let site = |w: &World| w.camp_site(&w.settlers[0]);
        assert!(site(&world).is_some());
        let mut bare = woodland();
        bare.tiles.values_mut().for_each(|t| t.sticks = 0);
        let mut poor = woodland();
        poor.yard.woodpile = Default::default();
        poor.yard.stock.fill(0);
        let mut few = woodland();
        few.settlers.truncate(ENOUGH_HOME - 1);
        let mut omen = woodland();
        omen.sea.tide = Tide::Omen;
        assert!([bare, poor, few, omen].iter().all(|w| site(w).is_none()));
    }

    #[test]
    fn the_new_fire_has_its_own_yard() {
        let (mut world, hex) = camped();
        assert!(world.is_fire(hex) && world.is_safe(hex) && world.yards().count() == 2);
        assert_eq!((world.settlers[0].hearth, world.stats.camps), (hex, 1));
        assert!(world.camp_site(&world.settlers[1]).is_none());
        // Дрова у каждого огня свои.
        let home = world.stock(WOOD);
        world.visit(hex);
        world.yard.woodpile[Cut::Stick as usize][0] += 5;
        assert_eq!((world.stock(WOOD), world.folk()), (5, 1));
        world.visit(Hex::ORIGIN);
        assert!(world.stock(WOOD) == home && world.folk() == world.settlers.len() - 1);
        // Оба огня горят, и без людей их никто не кормит.
        world.settlers.clear();
        let fuel: Vec<f32> = world.lamps.iter().map(|l| l.fuel).collect();
        for _ in 0..10 {
            world.tick();
        }
        assert!(world.lamps.iter().filter(|l| l.fire).zip(fuel).all(|(l, was)| l.fuel < was));
    }

    #[test]
    fn people_move_between_the_fires_and_bring_what_is_short() {
        let (mut world, hex) = camped();
        let plan = world.plan(&world.settlers[1], Goal::Move(hex)).expect("дорога есть");
        // Свет обоих костров сходится, и факел не нужен.
        assert!(plan.contains(&Action::Settle(hex)) && !plan.contains(&Action::LightTorch), "{plan:?}");
        assert!(plan.iter().any(|a| matches!(a, Action::Take(..))), "{plan:?}");
        world.lamps.iter_mut().for_each(|l| l.fuel = 3.0);
        world.relight();
        let plan = world.plan(&world.settlers[1], Goal::Move(hex)).expect("дорога есть");
        assert!(plan.contains(&Action::LightTorch), "{plan:?}");
        world.settlers[1].pos = Hex::new(hex.q - 1, hex.r);
        let mut work = 0;
        assert!(matches!(world.perform(1, Action::Settle(hex), &mut work), Progress::Done));
        assert_eq!((world.settlers[1].hearth, world.stats.moves), (hex, 1));
        // Одному у второго костра тоскливо, вдвоём — нет.
        let pull = |w: &mut World| {
            w.visit(hex);
            w.settlers[0].goal = Goal::Idle;
            w.settlers[0].loneliness = 90.0;
            let mut options = Vec::new();
            w.weigh_move(0, &mut options);
            w.visit(Hex::ORIGIN);
            options.iter().any(|o| o.0 == Goal::Move(Hex::ORIGIN))
        };
        world.lamps.iter_mut().for_each(|l| l.fuel = 25.0);
        assert!(!pull(&mut world));
        world.settlers[1].hearth = Hex::ORIGIN;
        assert!(pull(&mut world));
    }

    #[test]
    fn when_the_second_fire_dies_people_come_back_and_darkness_takes_the_place() {
        let (mut world, hex) = camped();
        let k = world.lamps.iter().position(|l| l.pos == hex).unwrap();
        (world.lamps[k].fuel, world.settlers[0].carry) = (0.0, None);
        world.rehome(0);
        assert_eq!(world.settlers[0].hearth, Hex::ORIGIN);
        world.settlers[0].pos = Hex::new(1, 1);
        world.settlers[0].torch = 0;
        for l in &mut world.lamps {
            l.fuel = if l.pos == hex { 0.0 } else { 1e6 };
        }
        world.settlers.truncate(1);
        world.bodies = Vec::<Body>::new();
        for _ in 0..=crate::world::MEMORY_TICKS + 1 {
            world.settlers[0].pos = Hex::new(1, 1);
            world.relight();
            world.tick += 1;
            world.forget();
        }
        assert!(!world.is_fire(hex) && world.lamps.iter().all(|l| l.pos != hex) && world.is_fire(Hex::ORIGIN));
    }

    #[test]
    fn a_dark_pocket_in_the_rocks_is_not_a_way_out() {
        let mut world = woodland();
        world.settlers.clear();
        // Кольцо скал вокруг двора, а внутри него — гекс, которого никто не помнит.
        for (h, tile) in world.tiles.iter_mut() {
            if h.distance(Hex::ORIGIN) == 5 {
                tile.terrain = Terrain::Rock;
            }
        }
        world.tiles.remove(&Hex::new(3, 0));
        world.open_the_way();
        let gap = |w: &World| w.tiles.iter().any(|(h, t)| h.distance(Hex::ORIGIN) == 5 && t.terrain.passable());
        assert!(gap(&world));
    }
}
