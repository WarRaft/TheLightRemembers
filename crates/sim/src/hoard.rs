//! Закопать. Вещь кладут в землю, чтобы узнать, что с ней станет, а потом и про запас.
//!
//! Мех и трава в земле истлевают, глина и уголь лежат, какими были, а плод держится дольше, чем наверху.
//! Кто это понял и помнит пустой запас, прячет еду на чёрный день.
//!
//! Где зарыто, знает тот, кто закопал, и те, кто это видел. Место понемногу забывается. Остальным его выдаёт
//! рыхлая земля, пока не осядет: проходя мимо, можно заметить и откопать чужой клад.

use crate::clay::CLAY;
use crate::fruit::State;
use crate::lore::{Thing, Tool, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::Trait;
use crate::society::IN_SIGHT;
use crate::soil::Matter;
use crate::{Action, Cube, Deed, Fruit, Goal, Hex, Item, Settler, World, noise};

/// Сколько тиков копать ямку и сколько раскапывать.
pub(crate) const HOARD_TICKS: u32 = 60;
/// Как часто проверяют, что стало с закопанным.
const CHECK: u64 = 50;
/// Через сколько тиков хочется посмотреть, что стало с вещью, а что с плодом: плод и наверху вянет не сразу.
const PATIENCE: u64 = 3_200;
const FRUIT_PATIENCE: u64 = 7_000;
/// Дольше этого припрятанную еду в земле не держат: достают, пока цела.
const RESERVE_TICKS: u64 = 10_000;
/// Сколько тиков помнят, как хотелось есть, а было нечего.
const LEAN_TICKS: u64 = 14_000;
/// С какого голода замечают, что есть нечего, и думают о спрятанном.
const HUNGRY: f32 = 45.0;
/// Дальше от огня не прячут и за спрятанным не ходят.
const REACH: u32 = 6;
const NEAR: u32 = 3;
/// С какого расстояния видно, где копают.
const SIGHT: u32 = 4;
const FEELING_TICKS: u64 = 1_500;

/// Закопанное.
#[derive(Clone, Debug)]
pub struct Hoard {
    pub pos: Hex,
    pub item: Item,
    pub n: u32,
    /// Кто закопал и когда.
    pub by: u32,
    pub since: u64,
    /// Спрятано про запас, а не ради опыта.
    pub reserve: bool,
    /// Если это кубики, то какие.
    cubes: Vec<Cube>,
    /// Кто помнит место. Второе — знает ли, что там лежит.
    knows: Vec<(u32, bool)>,
    /// Насколько испортилось, 0..1. С 1 от меха и травы остаётся труха.
    decay: f32,
}

impl Hoard {
    /// Истлело ли до трухи или сгнило.
    pub fn gone(&self) -> bool {
        match self.item {
            Item::Fruit(f) => f.state == State::Rotten,
            _ => self.decay >= 1.0,
        }
    }

    fn known_to(&self, id: u32) -> Option<bool> {
        self.knows.iter().find(|k| k.0 == id).map(|k| k.1)
    }

    /// Помнит ли кто-нибудь, что здесь зарыто.
    pub fn remembered(&self) -> bool {
        self.knows.iter().any(|k| k.1)
    }
}

/// Чему учит закопанная вещь.
fn lesson(item: Item) -> Truth {
    match item {
        Item::Fruit(_) => Truth::EarthKeeps,
        Item::Pelt | Item::Fiber => Truth::EarthEats,
        _ => Truth::EarthSpares,
    }
}

impl World {
    pub fn hoards(&self) -> &[Hoard] {
        &self.hoards
    }

    /// Насколько земля над закопанным ещё рыхлая: 1 — только что копали, 0 — осела.
    pub fn loose_soil(&self, hoard: &Hoard) -> f32 {
        (1.0 - (self.tick - hoard.since) as f32 / self.law(Law::EarthSettles)).max(0.0)
    }

    // --- под землёй ---

    /// Закопанное тлеет, вянет и забывается.
    pub(crate) fn moulder(&mut self) {
        if !self.tick.is_multiple_of(CHECK) || self.hoards.is_empty() {
            return;
        }
        let (rots, cool, fades) = (self.law(Law::EarthRots), self.law(Law::EarthKeeps), self.law(Law::PlaceFades));
        let mut hoards = std::mem::take(&mut self.hoards);
        let mut sown = Vec::new();
        for h in &mut hoards {
            if (self.tick - h.since) as f32 >= fades {
                h.knows.clear();
            }
            h.knows.retain(|k| self.person(k.0).is_some());
            match h.item {
                Item::Pelt | Item::Fiber => {
                    if h.decay < 1.0 {
                        h.decay += CHECK as f32 / rots;
                        self.stats.mouldered += if h.decay >= 1.0 { h.n } else { 0 };
                    }
                }
                Item::Fruit(f) if f.state != State::Rotten => {
                    h.decay += CHECK as f32 / (cool * self.keeps(h.item).unwrap_or(f32::MAX));
                    if h.decay >= 1.0 {
                        let state = if f.state == State::Fresh { State::Wilted } else { State::Rotten };
                        (h.item, h.decay) = (Item::Fruit(Fruit { state, ..f }), 0.0);
                        if state == State::Rotten {
                            self.stats.mouldered += h.n;
                            self.rot_below(h);
                            sown.extend((h.knows.is_empty() && self.sprouts_below(h)).then_some((h.pos, f)));
                        }
                    }
                }
                _ => {}
            }
        }
        hoards.retain(|h| sown.iter().all(|s| s.0 != h.pos));
        self.hoards = hoards;
        for (hex, fruit) in sown {
            self.plant(hex, fruit.kind);
            self.stats.self_sown += 1;
        }
    }

    /// Сгнивший плод удобряет землю над собой.
    fn rot_below(&mut self, h: &Hoard) {
        let top = self.tiles.get_mut(&h.pos).and_then(|t| t.soils.last_mut());
        if let Some(top) = top.filter(|c| c.matter == Matter::Turf && c.grade < 2) {
            top.grade += 1;
        }
    }

    /// Забытый плод может прорасти: семена те же, что в брошенном огрызке.
    fn sprouts_below(&self, h: &Hoard) -> bool {
        let open = self.tiles.get(&h.pos).is_some_and(|t| t.plain() && t.heap.is_empty());
        let turf = self.tiles.get(&h.pos).and_then(|t| t.top()).is_some_and(|c| c.matter == Matter::Turf);
        let odds = 1.0 - (1.0 - self.odds(Chance::SeedTakes)).powi(h.n as i32);
        let roll = noise::hash01(self.seed ^ 641, h.pos.q as i64, h.pos.r as i64, h.since as i64);
        open && turf && !self.built_on(h.pos) && roll < odds
    }

    // --- замыслы ---

    /// Хочется есть, а есть нечего: такое помнят долго.
    pub(crate) fn note_lean(&mut self, i: usize) {
        let s = &self.settlers[i];
        if s.hunger > HUNGRY && self.tick.is_multiple_of(CHECK) && self.meals_for(s) <= 0.0 {
            self.settlers[i].lean_at = Some(self.tick);
        }
    }

    /// Есть ли с чего прятать еду: помнит пустой запас или осторожен от природы.
    fn wary(&self, s: &Settler) -> bool {
        s.traits.contains(&Trait::Careful) || s.lean_at.is_some_and(|at| self.tick - at < LEAN_TICKS)
    }

    /// Что закопать и сколько. Второе — ради опыта или про запас.
    fn to_hoard(&self, s: &Settler) -> Option<(Item, u32, bool)> {
        let sound = |i: &Item| matches!(i, Item::Fruit(f) if f.state == State::Fresh);
        if let Some((item, n)) = s.carry {
            return Some((item, n, sound(&item) && s.holds(Truth::EarthKeeps)));
        }
        let people = self.folk() as f32;
        // Последнее не прячут: только лишнее.
        let plenty = self.meals() > 1.3 * people;
        let most = Item::foods().filter(sound).max_by_key(|&i| self.stock(i)).filter(|&i| plenty && self.stock(i) >= 3);
        if s.holds(Truth::EarthKeeps) && self.wary(s) {
            let fruit = most.map(|i| (i, i.fits(2).min(self.stock(i) / 3).max(1), true));
            if fruit.is_some() {
                return fruit;
            }
        }
        let spare = [(Item::Pelt, 1, 3), (Item::Fiber, 2, 8), (CLAY, 1, 2), (Item::Char, 1, 2)];
        let spare = spare.into_iter().filter(|x| self.stock(x.0) >= x.2).map(|x| (x.0, x.1));
        // Плод закопает тот, кто видел, как он гниёт наверху.
        let fruit = most.filter(|_| s.holds(Truth::Rots)).map(|i| (i, 1));
        // Такой опыт уже лежит в земле на глазах: второй ни к чему.
        let tried = |t: Truth| self.hoards.iter().any(|h| h.known_to(s.id) == Some(true) && lesson(h.item) == t);
        let news = spare.chain(fruit).filter(|x| !s.holds(lesson(x.0)) && !tried(lesson(x.0)));
        let news: Vec<_> = news.collect();
        (!news.is_empty()).then(|| news[self.whim(s, 83, news.len())]).map(|(item, n)| (item, n, false))
    }

    /// Где закопать: у дома, но не под ногами, на открытой земле.
    fn hoard_spot(&self, s: &Settler) -> Option<Hex> {
        let turf = |h: &Hex| self.tiles[h].top().is_some_and(|c| c.matter == Matter::Turf);
        let near = self.around_fire(REACH);
        let spots = near.into_iter().filter(|h| h.distance(self.yard.pos) >= NEAR && self.vacant(*h) && turf(h));
        spots.min_by_key(|h| noise::hash(self.seed ^ 643, s.id as i64, h.q as i64, h.r as i64))
    }

    /// Насколько хочется раскопать это место.
    fn wish_to_dig(&self, s: &Settler, h: &Hoard) -> Option<f32> {
        let knows = h.known_to(s.id)?;
        if !knows {
            // Что там, неизвестно, и это не даёт покоя.
            return Some(0.36 + 0.10 * s.curiosity());
        }
        let age = self.tick - h.since;
        if !h.reserve {
            let patience = if matches!(h.item, Item::Fruit(_)) { FRUIT_PATIENCE } else { PATIENCE };
            return (h.by == s.id && age >= patience).then_some(0.42);
        }
        let empty = self.meals() <= 0.0;
        let other = self.kin().any(|o| o.id != s.id && o.hunger > HUNGRY);
        match () {
            _ if empty && s.hunger > HUNGRY => Some(0.75),
            // Другие голодны: спрятанное достают для всех. Ворчун думает дольше.
            _ if empty && other => Some(if s.traits.contains(&Trait::Grumpy) { 0.35 } else { 0.60 }),
            _ if h.by == s.id && age >= RESERVE_TICKS => Some(0.38),
            _ => None,
        }
    }

    pub(crate) fn weigh_hoard(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Hoard(_) | Goal::Unhoard(_)) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || s.torch > 0 || self.is_high() || self.fire_is_dying() {
            return;
        }
        for h in self.hoards.iter().filter(|h| self.is_safe(h.pos) && h.pos.distance(self.yard.pos) <= 2 * REACH) {
            if self.others_after(i, |g| g == Goal::Unhoard(h.pos)) == 0.0 && !self.built_on(h.pos) {
                options.extend(self.wish_to_dig(s, h).map(|score| (Goal::Unhoard(h.pos), score)));
            }
        }
        // Одного тайника на человека хватит, а копать землю уже надо уметь.
        let dug = s.holds(Truth::Yields(Tool::Hand, Thing::Turf)) || s.holds(Truth::Sprouts);
        let mine = self.hoards.iter().any(|h| h.by == s.id && h.known_to(s.id).is_some());
        if !dug || mine || self.others_after(i, |g| matches!(g, Goal::Hoard(_))) > 0.0 {
            return;
        }
        let Some((item, _, reserve)) = self.to_hoard(s) else { return };
        // Кто уже терял еду от гнили, тому такая мысль ближе.
        let worry = if matches!(item, Item::Fruit(_)) { 0.10 } else { 0.0 };
        let score = if reserve { Some(0.38) } else { s.leisure(self.tick).map(|l| l + worry) };
        if let Some(score) = score
            && let Some(hex) = self.hoard_spot(s)
        {
            options.push((Goal::Hoard(hex), score));
        }
    }

    pub(crate) fn hoard_step(&self, s: &Settler, goal: Goal) -> Option<Action> {
        match goal {
            Goal::Hoard(hex) => self.to_hoard(s).map(|(item, n, _)| Action::Hoard(item, n, hex)),
            Goal::Unhoard(hex) => self.hoards.iter().any(|h| h.pos == hex).then_some(Action::Unhoard(hex)),
            _ => None,
        }
    }

    // --- дело ---

    /// Закопать то, что в руках. Кто был рядом, запомнит место.
    pub(crate) fn bury_hoard(&mut self, i: usize, item: Item, n: u32, hex: Hex) -> bool {
        let open = self.tiles.get(&hex).is_some_and(|t| t.plain() && t.heap.is_empty() && !t.soils.is_empty());
        let taken = self.built_on(hex) || self.hoards.iter().any(|h| h.pos == hex);
        let fit = matches!(item, Item::Pelt | Item::Fiber | Item::Char | Item::Cube(_))
            || matches!(item, Item::Fruit(f) if matches!(f.state, State::Fresh | State::Wilted));
        let have = self.settlers[i].carried(item);
        if !open || taken || !fit || n == 0 || have < n {
            return false;
        }
        let cubes = if let Item::Cube(matter) = item { self.spend_cubes(i, matter, n) } else { Vec::new() };
        let (now, s) = (self.tick, &mut self.settlers[i]);
        if cubes.is_empty() {
            s.carry = (have > n).then_some((item, have - n));
        }
        let reserve = matches!(item, Item::Fruit(_)) && s.holds(Truth::EarthKeeps);
        let line =
            if reserve { "На чёрный день…" } else { "А что с этим станет в земле?" };
        s.speech = Some((line, now + 50));
        let (by, name) = (s.id, s.name);
        if reserve {
            s.feel(("есть припрятанное", 4.0), now + FEELING_TICKS);
        } else {
            s.muse(now);
        }
        let saw = |o: &&Settler| o.id == by || o.pos.distance(hex) <= SIGHT && !o.asleep();
        let knows = self.settlers.iter().filter(saw).map(|o| (o.id, true)).collect();
        self.hoards.push(Hoard { pos: hex, item, n, by, since: now, reserve, cubes, knows, decay: 0.0 });
        self.stats.hoarded += 1;
        self.stats.reserves += u32::from(reserve);
        self.log(format!("{name}: закопано — {} ×{n}", item.label()));
        true
    }

    /// Раскопать. Что стало с вещью, видно сразу, а найденное чужое радует само по себе.
    pub(crate) fn dig_hoard(&mut self, i: usize, hex: Hex) -> bool {
        let Some(k) = self.hoards.iter().position(|h| h.pos == hex) else { return false };
        if self.settlers[i].carry.is_some() {
            return false;
        }
        let h = self.hoards.remove(k);
        let (now, me) = (self.tick, self.settlers[i].id);
        let found = h.by != me && h.known_to(me) != Some(true);
        self.stats.dug_up += 1;
        self.appraise(i, &h);
        let gone = h.gone();
        if !gone {
            let s = &mut self.settlers[i];
            s.carry = Some((h.item, h.n));
            if let Item::Cube(_) = h.item {
                s.cubes = Default::default();
                for c in &h.cubes {
                    s.cubes[c.index()] += 1;
                }
            }
        }
        if found {
            self.treasure(i, &h, gone);
        } else if h.reserve && !gone {
            let hungry = |o: &&Settler| o.id != me && o.hunger > HUNGRY && o.hunger > self.settlers[i].hunger;
            // Своё достали для тех, кому хуже.
            if self.meals() <= 0.0 && self.kin().any(|o| hungry(&o)) {
                self.stats.shared_reserves += 1;
                self.deed(i, Deed::Share, None);
            }
            self.settlers[i].speech = Some(("Вот и пригодилось!", now + 50));
        }
        true
    }

    /// Чему научило то, что лежало в земле.
    fn appraise(&mut self, i: usize, h: &Hoard) {
        let age = self.tick - h.since;
        let (truth, line) = match h.item {
            Item::Fruit(f) if f.state == State::Rotten => (Some(Truth::Compost), "Сгнило… А земля-то потемнела!"),
            // Наверху за это время завял бы.
            Item::Fruit(f) if f.state == State::Fresh && age >= FRUIT_PATIENCE => {
                (Some(Truth::EarthKeeps), "Как вчера сорвали! Земля сберегла")
            }
            Item::Pelt | Item::Fiber if h.gone() => (Some(Truth::EarthEats), "Одна труха… Земля всё съела"),
            Item::Pelt | Item::Fiber | Item::Fruit(_) => (None, "Пока целое"),
            _ if age >= PATIENCE => (Some(Truth::EarthSpares), "Каким клали, таким и лежит!"),
            _ => (None, "Пока целое"),
        };
        self.settlers[i].speech = Some((line, self.tick + 50));
        if let Some(truth) = truth.filter(|&t| !self.settlers[i].holds(t)) {
            self.witness(i, truth);
        }
    }

    /// Чужое, о котором не знали.
    fn treasure(&mut self, i: usize, h: &Hoard, gone: bool) {
        let (now, name) = (self.tick, self.settlers[i].name);
        self.stats.treasures += 1;
        self.log(format!("{name}: в земле нашёлся клад"));
        if gone {
            return;
        }
        let Some(owner) = self.person(h.by) else {
            // Того, кто прятал, уже нет.
            self.settlers[i].speech = Some(("Это же от того, кого уже нет с нами…", now + 60));
            return self.settlers[i].feel(("весть из земли", 6.0), now + FEELING_TICKS);
        };
        let (owner, remembers) = (owner.id, h.known_to(owner.id).is_some());
        let close = self.person(owner).is_some_and(|o| o.pos.distance(self.settlers[i].pos) <= 2 * IN_SIGHT);
        // Все голодны, а кто-то прятал и молчал.
        if h.reserve && remembers && close && self.settlers[i].hunger > HUNGRY && self.meals() <= 0.0 {
            let score = self.settlers[i].verdict(Deed::Stash);
            self.stats.stash_grudges += 1;
            return self.judge(i, owner, Deed::Stash, score, None, false);
        }
        self.settlers[i].speech = Some(("Клад!", now + 50));
        self.settlers[i].feel(("клад под ногами", 8.0), now + FEELING_TICKS);
    }

    /// Проходя мимо, замечают рыхлую землю, и чем она свежее, тем вернее.
    pub(crate) fn notice_hoard(&mut self, i: usize) {
        let s = &self.settlers[i];
        let near = |h: &&Hoard| h.pos.distance(s.pos) <= 1 && h.known_to(s.id).is_none();
        let Some((pos, loose)) = self.hoards.iter().find(near).map(|h| (h.pos, self.loose_soil(h))) else { return };
        if loose <= 0.0 || !self.dawns(i, Glimpse::LooseSoil, self.odds(Chance::LooseSoil) * loose) {
            return;
        }
        let id = self.settlers[i].id;
        self.settlers[i].seen.retain(|x| x.0 != Glimpse::LooseSoil);
        self.settlers[i].speech = Some(("Земля рыхлая. Здесь копали!", self.tick + 50));
        self.hoards.iter_mut().filter(|h| h.pos == pos).for_each(|h| h.knows.push((id, false)));
        self.stats.spotted += 1;
    }

    /// Копали землю и наткнулись. Найденное уносят в запас: руки заняты землёй.
    pub(crate) fn strike_hoard(&mut self, i: usize, hex: Hex) {
        let Some(k) = self.hoards.iter().position(|h| h.pos == hex) else { return };
        let h = self.hoards.remove(k);
        self.appraise(i, &h);
        let me = self.settlers[i].id;
        if h.by != me && h.known_to(me) != Some(true) {
            self.treasure(i, &h, h.gone());
        }
        match h.item {
            _ if h.gone() => {}
            Item::Cube(_) => self.store_cubes(&h.cubes),
            item => *self.stock_mut(item) += h.n,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruit::{Food, Kind, Size};
    use crate::lore::{Belief, Source};

    /// Двор, где у первого свободны руки и есть место под тайник.
    fn yard() -> (World, Hex) {
        let mut world = World::new(5);
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch, s.hunger) = (Hex::new(1, 0), None, 0, 10.0);
            (s.traits, s.lean_at) = ([Trait::Curious, Trait::Brave], None);
            s.truths.retain(|t| !matches!(t.0, Truth::EarthEats | Truth::EarthKeeps | Truth::EarthSpares));
        }
        let hex = world.hoard_spot(&world.settlers[0]).expect("у дома есть открытая земля");
        world.settlers[0].pos = hex;
        (world, hex)
    }

    fn edible(world: &World) -> Fruit {
        let kind = Kind::all().find(|&k| world.savour(Food::raw(k)).edible).unwrap();
        Fruit { kind, size: Size::Plain, state: State::Fresh }
    }

    fn wait(world: &mut World, ticks: u64) {
        for _ in 0..ticks {
            world.tick += 1;
            world.moulder();
        }
    }

    fn bury(world: &mut World, item: Item, n: u32, hex: Hex) {
        world.settlers[0].carry = Some((item, n));
        if let Item::Cube(matter) = item {
            world.settlers[0].cubes = Default::default();
            world.settlers[0].cubes[Cube { matter, grade: 1 }.index()] = n;
        }
        assert!(world.bury_hoard(0, item, n, hex));
        assert!(world.settlers[0].carry.is_none());
    }

    #[test]
    fn earth_eats_fur_and_spares_clay() {
        for (item, truth) in [(Item::Pelt, Truth::EarthEats), (Item::Fiber, Truth::EarthEats)] {
            let (mut world, hex) = yard();
            bury(&mut world, item, 1, hex);
            wait(&mut world, PATIENCE);
            assert!(world.dig_hoard(0, hex) && world.settlers[0].carry.is_none(), "истлело");
            assert!(world.settlers[0].holds(truth));
        }
        for item in [CLAY, Item::Char] {
            let (mut world, hex) = yard();
            bury(&mut world, item, 1, hex);
            wait(&mut world, PATIENCE);
            assert!(world.dig_hoard(0, hex));
            assert_eq!(world.settlers[0].carry, Some((item, 1)));
            assert!(world.settlers[0].holds(Truth::EarthSpares));
        }
    }

    #[test]
    fn a_buried_fruit_outlasts_the_one_left_above() {
        let (mut world, hex) = yard();
        let fruit = Item::Fruit(edible(&world));
        bury(&mut world, fruit, 1, hex);
        wait(&mut world, FRUIT_PATIENCE);
        assert!(world.dig_hoard(0, hex) && world.settlers[0].carried(fruit) == 1);
        assert!(world.settlers[0].holds(Truth::EarthKeeps));
        // Раскопанное раньше срока ничего не говорит.
        let (mut world, hex) = yard();
        bury(&mut world, fruit, 1, hex);
        wait(&mut world, 500);
        assert!(world.dig_hoard(0, hex) && !world.settlers[0].holds(Truth::EarthKeeps));
    }

    #[test]
    fn food_is_hidden_only_by_those_who_know_and_fear_and_only_from_plenty() {
        let (mut world, _) = yard();
        let fruit = edible(&world);
        let savour = *world.savour(Food::raw(fruit.kind));
        let belief = Belief { food: Food::raw(fruit.kind), savour, told_by: None, sure: true, carved: false };
        for s in &mut world.settlers {
            s.lore = vec![belief];
        }
        world.settlers[0].realize(Truth::EarthKeeps, Source::Seen);
        *world.stock_mut(Item::Fruit(fruit)) = 60;
        let hides = |w: &World| w.to_hoard(&w.settlers[0]).is_some_and(|x| x.2);
        assert!(!hides(&world), "бояться пока нечего");
        world.settlers[0].lean_at = Some(world.tick);
        assert!(hides(&world));
        *world.stock_mut(Item::Fruit(fruit)) = 2;
        assert!(!hides(&world), "последнее не прячут");
    }

    #[test]
    fn a_reserve_is_dug_up_when_there_is_nothing_else() {
        let (mut world, hex) = yard();
        let fruit = Item::Fruit(edible(&world));
        world.settlers[0].realize(Truth::EarthKeeps, Source::Seen);
        bury(&mut world, fruit, 2, hex);
        let wish = |w: &World| w.wish_to_dig(&w.settlers[0], &w.hoards[0]);
        assert!(world.hoards[0].reserve && wish(&world).is_none(), "никто не голоден");
        world.settlers[1].hunger = 70.0;
        assert_eq!(wish(&world), Some(0.60), "голоден другой");
        world.settlers[0].hunger = 70.0;
        assert_eq!(wish(&world), Some(0.75));
        let plan = world.plan(&world.settlers[0], Goal::Unhoard(hex)).unwrap();
        assert_eq!(plan.back(), Some(&Action::Unhoard(hex)), "{plan:?}");
        // Сам сыт, а достал для голодного.
        (world.settlers[0].hunger, world.settlers[1].pos) = (10.0, hex);
        assert!(world.dig_hoard(0, hex) && world.stats.shared_reserves == 1);
    }

    #[test]
    fn loose_earth_gives_the_place_away_until_it_settles() {
        let (mut world, hex) = yard();
        world.settlers.truncate(2);
        world.settlers[1].pos = Hex::new(-9, 0);
        bury(&mut world, CLAY, 1, hex);
        assert!(world.hoards[0].known_to(world.settlers[1].id).is_none(), "не видел");
        world.settlers[1].pos = hex;
        // Осевшая земля не выдаёт ничего.
        let now = world.tick;
        world.tick = now + 60_000;
        for _ in 0..400 {
            world.tick += 1;
            world.notice_hoard(1);
        }
        assert!(world.hoards[0].known_to(world.settlers[1].id).is_none(), "земля осела");
        world.tick = now;
        for _ in 0..400 {
            world.tick += 1;
            world.notice_hoard(1);
        }
        assert_eq!(world.hoards[0].known_to(world.settlers[1].id), Some(false), "знает место, но не вещь");
        assert!(world.wish_to_dig(&world.settlers[1], &world.hoards[0]).is_some());
        assert!(world.dig_hoard(1, hex) && world.stats.treasures == 1);
    }

    #[test]
    fn a_forgotten_fruit_rots_and_now_and_then_sprouts() {
        let (mut sprouted, mut rotted) = (0, 0);
        for since in 0..60 {
            let (mut world, hex) = yard();
            let fruit = Item::Fruit(edible(&world));
            world.tick = CHECK * since;
            bury(&mut world, fruit, 2, hex);
            world.hoards[0].knows.clear();
            while world.stats.mouldered == 0 {
                world.tick += CHECK;
                world.moulder();
            }
            if world.hoards.is_empty() {
                assert!(world.tiles[&hex].young && world.stats.self_sown == 1);
                sprouted += 1;
            } else {
                assert!(world.hoards[0].gone() && !world.tiles[&hex].young);
                rotted += 1;
            }
        }
        assert!(sprouted > 0 && rotted > sprouted, "{sprouted} {rotted}");
    }

    #[test]
    fn hiding_food_from_the_hungry_hurts() {
        let (mut world, hex) = yard();
        let fruit = Item::Fruit(edible(&world));
        world.settlers[1].pos = Hex::new(-9, 0);
        world.settlers[0].realize(Truth::EarthKeeps, Source::Seen);
        bury(&mut world, fruit, 2, hex);
        (world.settlers[1].pos, world.settlers[1].hunger) = (hex, 70.0);
        let owner = world.settlers[0].id;
        assert!(world.dig_hoard(1, hex));
        assert!(world.settlers[1].grudges.iter().any(|g| g.by == owner && g.deed == Deed::Stash));
    }

    #[test]
    fn a_forgotten_place_is_known_to_nobody_and_the_dark_takes_it_with_the_ground() {
        let (mut world, hex) = yard();
        bury(&mut world, CLAY, 1, hex);
        assert!(world.hoards[0].remembered() && !world.vacant(hex));
        world.tick = CHECK * 1_000;
        world.moulder();
        assert!(!world.hoards[0].remembered());
        world.tiles.get_mut(&hex).unwrap().dark_since = Some(0);
        world.tick += 1_000_000;
        world.forget();
        assert!(world.hoards.is_empty());
    }
}
