//! Закопать. Вещь кладут в землю, чтобы узнать, что с ней станет, а потом и про запас.
//!
//! Мех и трава в земле истлевают, глина и уголь лежат, какими были, а плод держится дольше, чем наверху.
//! Кто это понял и помнит пустой запас, прячет еду на чёрный день.
//!
//! Дерево в сырой земле трухлявеет и начинает светиться, да так, что видно сквозь землю. Кто это знает, растит гнилушку
//! сам и выкапывает перед дорогой. Кора не гниёт: ею выстилают ямку, и еда в ней держится ещё дольше.
//!
//! Где зарыто, знает тот, кто закопал, и те, кто это видел. Место понемногу забывается. Остальным его выдаёт
//! рыхлая земля, пока не осядет: проходя мимо, можно заметить и откопать чужой клад.

use crate::clay::CLAY;
use crate::fruit::State;
use crate::larder::BARK;
use crate::lore::{Thing, Tool, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::plan::Fact;
use crate::settler::Trait;
use crate::society::IN_SIGHT;
use crate::soil::Matter;
use crate::wood::Logs;
use crate::{Action, Cube, Cut, Deed, Fruit, Goal, Hex, Item, Settler, World, noise};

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
/// С какой силы свет из-под земли заметен и с какого расстояния.
const SEEN_GLOW: f32 = 0.5;
const GLOW_SIGHT: u32 = 3;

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
    /// Насколько испортилось, 0..1. С 1 от меха и травы остаётся труха, а дерево светится и к 2 становится землёй.
    decay: f32,
    /// Каких пород закопанное дерево.
    logs: Logs,
    /// Кора, которой выстлана ямка.
    lining: Option<Logs>,
}

impl Hoard {
    /// Истлело ли до трухи или сгнило.
    pub fn gone(&self) -> bool {
        match self.item {
            Item::Fruit(f) => f.state == State::Rotten,
            _ if wooden(self.item) => self.decay >= 2.0,
            _ => self.decay >= 1.0,
        }
    }

    /// Лежит ли в ямке, выстланной корой.
    pub fn lined(&self) -> bool {
        self.lining.is_some()
    }

    /// Как ярко светится сквозь землю, 0..1. Разгорается быстро, а гаснет, когда дерево становится землёй.
    pub fn glowing(&self) -> f32 {
        if !wooden(self.item) {
            return 0.0;
        }
        (6.0 * (self.decay - 1.0)).min(3.0 * (2.0 - self.decay)).clamp(0.0, 1.0)
    }

    fn known_to(&self, id: u32) -> Option<bool> {
        self.knows.iter().find(|k| k.0 == id).map(|k| k.1)
    }

    /// Помнит ли кто-нибудь, что здесь зарыто.
    pub fn remembered(&self) -> bool {
        self.knows.iter().any(|k| k.1)
    }
}

/// Дерево, которое в земле станет гнилушкой.
fn wooden(item: Item) -> bool {
    matches!(item, Item::Wood(Cut::Stick | Cut::Billet))
}

/// Чему учит закопанная вещь.
fn lesson(item: Item) -> Truth {
    match item {
        Item::Fruit(_) => Truth::EarthKeeps,
        Item::Pelt | Item::Fiber => Truth::EarthEats,
        BARK => Truth::BarkLasts,
        _ if wooden(item) => Truth::EarthGlows,
        _ => Truth::EarthSpares,
    }
}

impl World {
    pub fn hoards(&self) -> &[Hoard] {
        &self.hoards
    }

    /// Пустые ямки, выстланные корой.
    pub fn linings(&self) -> impl Iterator<Item = Hex> {
        self.linings.iter().map(|l| l.0)
    }

    pub fn lined_at(&self, hex: Hex) -> bool {
        self.linings().any(|h| h == hex)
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
        let (punks, glows, bark) = (self.law(Law::WoodPunks), self.law(Law::PunkGlows), self.law(Law::BarkKeeps));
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
                    let cool = if h.lined() { cool * bark } else { cool };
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
                item if wooden(item) => {
                    h.decay += CHECK as f32 / if h.decay < 1.0 { punks } else { glows };
                    if h.gone() {
                        self.stats.mouldered += h.n;
                        self.rot_below(h);
                    }
                }
                _ => {}
            }
        }
        // Дерево, ставшее землёй, от земли уже не отличить.
        hoards.retain(|h| sown.iter().all(|s| s.0 != h.pos) && !(wooden(h.item) && h.gone()));
        self.hoards = hoards;
        for (hex, fruit) in sown {
            self.plant(hex, fruit.kind);
            self.stats.self_sown += 1;
        }
    }

    /// Сгнившее удобряет землю над собой.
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

    /// Есть ли с чего прятать еду: помнит пустой запас, видел, как её таскают, или осторожен от природы.
    fn wary(&self, s: &Settler) -> bool {
        s.traits.contains(&Trait::Careful) || s.holds(Truth::BeastSteals) || self.recalls_hunger(s)
    }

    /// Помнит ли, как было нечего есть.
    pub(crate) fn recalls_hunger(&self, s: &Settler) -> bool {
        s.lean_at.is_some_and(|at| self.tick - at < LEAN_TICKS)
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
        // Своя гнилушка на дорогу: одной в земле хватит.
        let billets = self.stock(Item::Wood(Cut::Billet)) >= 4;
        let (wood, least) = if billets { (Item::Wood(Cut::Billet), 4) } else { (Item::Wood(Cut::Stick), 8) };
        let growing = self.hoards.iter().any(|h| wooden(h.item) && h.known_to(s.id) == Some(true));
        if s.holds(Truth::EarthGlows) && !growing && self.stock(wood) >= least {
            return Some((wood, 1, true));
        }
        let spare =
            [(Item::Pelt, 1, 3), (Item::Fiber, 2, 8), (CLAY, 1, 2), (Item::Char, 1, 2), (wood, 1, least), (BARK, 1, 1)];
        let left = |item| if item == BARK { self.spare_bark() } else { self.stock(item) };
        let spare = spare.into_iter().filter(|x| left(x.0) >= x.2).map(|x| (x.0, x.1));
        // Плод закопает тот, кто видел, как он гниёт наверху или как его зарывает зверёк.
        let shown = s.holds(Truth::BeastHoards);
        let fruit = most.filter(|_| s.holds(Truth::Rots) || shown).map(|i| (i, 1));
        // Такой опыт уже лежит в земле на глазах: второй ни к чему.
        let tried = |t: Truth| self.hoards.iter().any(|h| h.known_to(s.id) == Some(true) && lesson(h.item) == t);
        let news = spare.chain(fruit).filter(|x| !s.holds(lesson(x.0)) && !tried(lesson(x.0)));
        let news: Vec<_> = news.collect();
        // Кто видел, как плоды гниют, тому чаще думается о них.
        if let Some(&(item, n)) = news.iter().find(|x| matches!(x.0, Item::Fruit(_)))
            && (shown || self.whim(s, 89, 2) == 0)
        {
            return Some((item, n, false));
        }
        (!news.is_empty()).then(|| news[self.whim(s, 83, news.len())]).map(|(item, n)| (item, n, false))
    }

    /// Где закопать: у дома, но не под ногами, на открытой земле.
    fn hoard_spot(&self, s: &Settler) -> Option<Hex> {
        let turf = |h: &Hex| self.tiles[h].top().is_some_and(|c| c.matter == Matter::Turf);
        let near = self.around_fire(REACH);
        let spots = near.into_iter().filter(|h| h.distance(self.yard.pos) >= NEAR && self.vacant(*h) && turf(h));
        spots.min_by_key(|h| noise::hash(self.seed ^ 643, s.id as i64, h.q as i64, h.r as i64))
    }

    /// Свободная ямка, уже выстланная корой.
    fn lined_pit(&self) -> Option<Hex> {
        let taken = |h: Hex| self.settlers.iter().any(|o| o.goal.target() == Some(h));
        let near = |h: &Hex| self.is_safe(*h) && h.distance(self.yard.pos) <= 2 * REACH && !self.built_on(*h);
        self.linings().find(|h| near(h) && !taken(*h))
    }

    /// Своя гнилушка, которую по дороге можно выкопать.
    pub(crate) fn glow_to_take(&self, s: &Settler) -> Option<Hex> {
        let ready = s.holds(Truth::Foxfire) && s.foxfire == 0 && s.carry.is_none() && self.is_safe(s.pos);
        let ripe = |h: &&Hoard| h.glowing() >= SEEN_GLOW && h.known_to(s.id) == Some(true);
        let near = |h: &&Hoard| self.is_safe(h.pos) && h.pos.distance(s.pos) <= 2 * REACH && !self.built_on(h.pos);
        let wanted = |h: Hex| {
            let digs = |a: &Action| *a == Action::Unhoard(h);
            self.settlers.iter().any(|o| o.id != s.id && o.plan.iter().any(digs))
        };
        self.hoards.iter().filter(|_| ready).filter(ripe).filter(near).map(|h| h.pos).find(|&h| !wanted(h))
    }

    /// Насколько хочется раскопать это место.
    fn wish_to_dig(&self, s: &Settler, h: &Hoard) -> Option<f32> {
        let knows = h.known_to(s.id)?;
        if !knows {
            // Что там, неизвестно, и это не даёт покоя.
            return Some(0.36 + 0.10 * s.curiosity());
        }
        let age = self.tick - h.since;
        if !h.reserve && h.by == s.id && h.glowing() >= SEEN_GLOW {
            // Земля светится: тут уж не до терпения.
            return Some(0.46);
        }
        if wooden(h.item) && h.reserve {
            // Гнилушку выкапывают, собираясь в дорогу.
            return None;
        }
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
            // Пока там роется зверь, подождут.
            let free = !self.built_on(h.pos) && !self.rooter_near(h.pos);
            if free && self.others_after(i, |g| g == Goal::Unhoard(h.pos)) == 0.0 {
                options.extend(self.wish_to_dig(s, h).map(|score| (Goal::Unhoard(h.pos), score)));
            }
        }
        // Одного тайника на человека хватит, а копать землю уже надо уметь или хоть видеть, как копают.
        let digs = [Truth::Yields(Tool::Hand, Thing::Turf), Truth::Sprouts, Truth::BeastHoards];
        let dug = digs.into_iter().any(|t| s.holds(t));
        if !dug || self.others_after(i, |g| matches!(g, Goal::Hoard(_))) > 0.0 {
            return;
        }
        let Some((item, _, reserve)) = self.to_hoard(s) else { return };
        // Гнилушка растёт сама по себе и тайнику не мешает.
        let same = |h: &&Hoard| h.by == s.id && h.known_to(s.id).is_some() && wooden(h.item) == wooden(item);
        if self.hoards.iter().any(|h| same(&h)) {
            return;
        }
        // Кто уже терял еду от гнили, тому такая мысль ближе.
        let worry = if matches!(item, Item::Fruit(_)) { 0.10 } else { 0.0 };
        let score = if reserve { Some(0.38) } else { s.leisure(self.tick).map(|l| l + worry) };
        if let Some(score) = score
            && let Some(hex) = self.lined_pit().filter(|_| reserve && !wooden(item)).or_else(|| self.hoard_spot(s))
        {
            options.push((Goal::Hoard(hex), score));
        }
    }

    pub(crate) fn hoard_steps(&self, s: &Settler, goal: Goal) -> Option<Vec<Fact>> {
        match goal {
            Goal::Hoard(hex) => {
                let (item, n, reserve) = self.to_hoard(s)?;
                // Еду про запас кладут на кору, если лишняя есть. Кто ещё не знает, что та не сгниёт, пробует:
                // любопытный или тот, у кого земля уже что-то съела.
                let tries = s.traits.contains(&Trait::Curious) || s.holds(Truth::EarthEats);
                let food = reserve && !wooden(item) && s.carry.is_none();
                let line = food && (tries || s.holds(Truth::BarkLasts)) && self.spare_bark() > 0 && !self.lined_at(hex);
                let line = line.then_some(Fact::Done(Action::Line(hex)));
                Some(line.into_iter().chain([Fact::Done(Action::Hoard(item, n, hex))]).collect())
            }
            Goal::Unhoard(hex) => {
                self.hoards.iter().any(|h| h.pos == hex).then(|| vec![Fact::Done(Action::Unhoard(hex))])
            }
            _ => None,
        }
    }

    // --- дело ---

    /// Выкопать ямку и выстелить её корой.
    pub(crate) fn line_pit(&mut self, i: usize, hex: Hex) -> bool {
        let open = self.tiles.get(&hex).is_some_and(|t| t.plain() && t.heap.is_empty() && !t.soils.is_empty());
        let taken = self.built_on(hex) || self.hoards.iter().any(|h| h.pos == hex) || self.lined_at(hex);
        let Some(left) = self.settlers[i].carried(BARK).checked_sub(1).filter(|_| open && !taken) else { return false };
        let bark = self.spend_logs(i, 1, false);
        self.settlers[i].carry = (left > 0).then_some((BARK, left));
        self.linings.push((hex, bark));
        self.stats.lined += 1;
        self.log(format!("{}: ямка выстлана корой", self.settlers[i].name));
        true
    }

    /// Закопать то, что в руках. Кто был рядом, запомнит место.
    pub(crate) fn bury_hoard(&mut self, i: usize, item: Item, n: u32, hex: Hex) -> bool {
        let open = self.tiles.get(&hex).is_some_and(|t| t.plain() && t.heap.is_empty() && !t.soils.is_empty());
        let taken = self.built_on(hex) || self.hoards.iter().any(|h| h.pos == hex);
        let fit = matches!(item, Item::Pelt | Item::Fiber | Item::Char | Item::Cube(_) | BARK)
            || wooden(item)
            || matches!(item, Item::Fruit(f) if matches!(f.state, State::Fresh | State::Wilted));
        let have = self.settlers[i].carried(item);
        if !open || taken || !fit || n == 0 || have < n {
            return false;
        }
        let logs = if let Item::Wood(_) = item { self.spend_logs(i, n, false) } else { Logs::default() };
        let cubes = if let Item::Cube(matter) = item { self.spend_cubes(i, matter, n) } else { Vec::new() };
        let (now, s) = (self.tick, &mut self.settlers[i]);
        if cubes.is_empty() {
            s.carry = (have > n).then_some((item, have - n));
        }
        let food = matches!(item, Item::Fruit(_)) && s.holds(Truth::EarthKeeps);
        let reserve = food || wooden(item) && s.holds(Truth::EarthGlows);
        let line = match () {
            _ if food => "На чёрный день…",
            _ if reserve => "Пусть полежит, пока не засветится",
            _ => "А что с этим станет в земле?",
        };
        s.speech = Some((line, now + 50));
        let (by, name) = (s.id, s.name);
        if food {
            s.feel(("есть припрятанное", 4.0), now + FEELING_TICKS);
        } else {
            s.muse(now);
        }
        let at = self.linings.iter().position(|l| l.0 == hex);
        let lining = at.map(|at| self.linings.remove(at).1);
        let saw = |o: &&Settler| o.id == by || o.pos.distance(hex) <= SIGHT && !o.asleep();
        let knows = self.settlers.iter().filter(saw).map(|o| (o.id, true)).collect();
        self.hoards.push(Hoard { pos: hex, item, n, by, since: now, reserve, cubes, knows, decay: 0.0, logs, lining });
        self.stats.hoarded += 1;
        self.stats.reserves += u32::from(food);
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
        if h.lined() && self.tick - h.since >= PATIENCE && !self.settlers[i].holds(Truth::BarkLasts) {
            self.witness(i, Truth::BarkLasts);
        }
        let gone = h.gone();
        if let Some(bark) = h.lining {
            // Кора цела, и ямка пригодится ещё раз.
            self.linings.push((hex, bark));
        }
        if self.unearth_glow(i, &h) {
            // Светящееся вешают на грудь, а руки свободны.
        } else if !gone {
            let s = &mut self.settlers[i];
            s.carry = Some((h.item, h.n));
            if let Item::Wood(_) = h.item {
                s.logs = h.logs;
            }
            if let Item::Cube(_) = h.item {
                s.cubes = Default::default();
                for c in &h.cubes {
                    s.cubes[c.index()] += 1;
                }
            }
        }
        if found {
            self.treasure(i, &h, gone);
        } else if h.reserve && !gone && !wooden(h.item) {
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

    /// Дерево в земле дотлело до гнилушки: её вешают на грудь.
    fn unearth_glow(&mut self, i: usize, h: &Hoard) -> bool {
        if !wooden(h.item) || h.decay < 1.0 || h.gone() {
            return false;
        }
        self.settlers[i].foxfire = self.law(Law::FoxfireGlows) as u32;
        self.stats.grown_glows += 1;
        self.discover(i, Truth::Foxfire, "находка");
        self.log(format!("{}: из земли выкопана гнилушка", self.settlers[i].name));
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
            _ if wooden(h.item) && h.decay >= 1.0 => (Some(Truth::EarthGlows), "Светится! Само, из земли!"),
            _ if wooden(h.item) => (None, "Пока целое"),
            BARK if age >= PATIENCE => (Some(Truth::BarkLasts), "Кора-то целёхонька!"),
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
        let food = matches!(h.item, Item::Fruit(_));
        if h.reserve && food && remembers && close && self.settlers[i].hunger > HUNGRY && self.meals() <= 0.0 {
            let score = self.settlers[i].verdict(Deed::Stash);
            self.stats.stash_grudges += 1;
            return self.judge(i, owner, Deed::Stash, score, None, false);
        }
        self.settlers[i].speech = Some(("Клад!", now + 50));
        self.settlers[i].feel(("клад под ногами", 8.0), now + FEELING_TICKS);
    }

    /// Проходя мимо, замечают рыхлую землю, и чем она свежее, тем вернее. А светящуюся видно сразу.
    pub(crate) fn notice_hoard(&mut self, i: usize) {
        let s = &self.settlers[i];
        let glows = |h: &&mut Hoard| {
            h.glowing() >= SEEN_GLOW && h.pos.distance(s.pos) <= GLOW_SIGHT && h.known_to(s.id).is_none()
        };
        if let Some(h) = self.hoards.iter_mut().find(glows) {
            // Кто знает, отчего она светится, знает и то, что там лежит.
            h.knows.push((s.id, s.holds(Truth::EarthGlows)));
            self.settlers[i].speech = Some(("Земля светится!", self.tick + 50));
            self.stats.spotted += 1;
            return;
        }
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

    /// Здесь что-то зарыто, хотя что, неизвестно. `false` — знал и раньше или пусто.
    pub(crate) fn suspect_hoard(&mut self, i: usize, hex: Hex) -> bool {
        let id = self.settlers[i].id;
        let Some(h) = self.hoards.iter_mut().find(|h| h.pos == hex && h.known_to(id).is_none()) else { return false };
        h.knows.push((id, false));
        true
    }

    /// Копали землю и наткнулись. Найденное уносят в запас: руки заняты землёй.
    pub(crate) fn strike_hoard(&mut self, i: usize, hex: Hex) {
        if let Some(at) = self.linings.iter().position(|l| l.0 == hex) {
            let bark = self.linings.remove(at).1;
            self.pile_up(Cut::Bark, bark);
        }
        let Some(k) = self.hoards.iter().position(|h| h.pos == hex) else { return };
        let h = self.hoards.remove(k);
        self.appraise(i, &h);
        let glow = self.unearth_glow(i, &h);
        if let Some(bark) = h.lining {
            self.pile_up(Cut::Bark, bark);
        }
        let me = self.settlers[i].id;
        if h.by != me && h.known_to(me) != Some(true) {
            self.treasure(i, &h, h.gone());
        }
        match h.item {
            _ if glow || h.gone() => {}
            Item::Cube(_) => self.store_cubes(&h.cubes),
            Item::Wood(cut) => self.pile_up(cut, h.logs),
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

    const BILLET: Item = Item::Wood(Cut::Billet);

    /// Закопать полено и дождаться, пока засветится.
    fn grow(world: &mut World, hex: Hex) {
        bury(world, BILLET, 1, hex);
        while world.hoards[0].glowing() < SEEN_GLOW {
            wait(world, CHECK);
            assert!(world.tick < 5_000, "не засветилось");
        }
    }

    #[test]
    fn buried_wood_begins_to_glow_and_then_turns_to_earth() {
        let (mut world, hex) = yard();
        world.settlers[1].pos = Hex::new(-9, 0);
        world.settlers[0].truths.retain(|t| !matches!(t.0, Truth::EarthGlows | Truth::Foxfire));
        bury(&mut world, BILLET, 1, hex);
        wait(&mut world, 1_000);
        assert_eq!(world.hoards[0].glowing(), 0.0);
        while world.hoards[0].glowing() < SEEN_GLOW {
            wait(&mut world, CHECK);
        }
        assert!(world.tick < PATIENCE + 500);
        // Свет виден и тому, кто не знал, а любопытство закопавшего не ждёт срока.
        assert!(world.wish_to_dig(&world.settlers[0], &world.hoards[0]).is_some());
        world.settlers[1].pos = hex;
        world.notice_hoard(1);
        assert_eq!(world.hoards[0].known_to(world.settlers[1].id), Some(false));
        assert!(world.dig_hoard(0, hex));
        let s = &world.settlers[0];
        assert!(s.carry.is_none() && s.foxfire > 0 && s.holds(Truth::EarthGlows) && s.holds(Truth::Foxfire));
        // Невыкопанное дотлевает и становится землёй.
        let (mut world, hex) = yard();
        grow(&mut world, hex);
        wait(&mut world, 11_000);
        assert!(world.hoards.is_empty() && world.stats.mouldered == 1);
    }

    #[test]
    fn a_grown_glow_is_dug_up_before_the_road() {
        let (mut world, hex) = yard();
        world.settlers[0].realize(Truth::EarthGlows, Source::Seen);
        world.settlers[0].realize(Truth::Foxfire, Source::Seen);
        world.yard.woodpile[Cut::Billet as usize][0] = 9;
        assert_eq!(world.to_hoard(&world.settlers[0]), Some((BILLET, 1, true)));
        world.settlers[0].has_stick = true;
        let road = Goal::Explore(crate::Quest::Food, Hex::new(12, 0));
        let digs = |w: &World| w.plan(&w.settlers[0], road).unwrap().contains(&Action::Unhoard(hex));
        bury(&mut world, BILLET, 1, hex);
        assert!(!digs(&world) && world.to_hoard(&world.settlers[0]).is_none_or(|x| x.0 != BILLET), "уже растёт");
        while world.hoards[0].glowing() < SEEN_GLOW {
            wait(&mut world, CHECK);
        }
        assert!(world.wish_to_dig(&world.settlers[0], &world.hoards[0]).is_none(), "без дороги ни к чему");
        assert!(digs(&world));
        world.settlers[0].foxfire = 100;
        assert!(!digs(&world), "одна уже есть");
    }

    #[test]
    fn bark_outlasts_the_earth_and_a_lined_pit_keeps_food_longer() {
        let (mut world, hex) = yard();
        world.settlers[0].truths.retain(|t| t.0 != Truth::BarkLasts);
        bury(&mut world, BARK, 1, hex);
        wait(&mut world, PATIENCE);
        assert!(world.dig_hoard(0, hex) && world.settlers[0].carry == Some((BARK, 1)));
        assert!(world.settlers[0].holds(Truth::BarkLasts));

        let (mut world, hex) = yard();
        let fruit = Item::Fruit(edible(&world));
        for truth in [Truth::EarthKeeps, Truth::BarkLasts] {
            world.settlers[0].realize(truth, Source::Seen);
        }
        world.settlers[0].lean_at = Some(world.tick);
        world.settlers[0].traits = [Trait::Careful, Trait::Brave];
        for s in &mut world.settlers {
            s.truths.retain(|t| t.0 != Truth::Writing);
        }
        *world.stock_mut(fruit) = 60;
        world.yard.woodpile[Cut::Bark as usize][0] = 2;
        let food = Food { kind: edible(&world).kind, prep: Food::raw(edible(&world).kind).prep };
        let savour = *world.savour(food);
        for s in &mut world.settlers {
            s.lore = vec![Belief { food, savour, told_by: None, sure: true, carved: false }];
        }
        let plan = world.plan(&world.settlers[0], Goal::Hoard(hex)).unwrap();
        let at = |f: fn(&Action) -> bool| plan.iter().position(f).unwrap();
        assert!(at(|a| matches!(a, Action::Line(_))) < at(|a| matches!(a, Action::Hoard(..))), "{plan:?}");
        let bark = {
            world.settlers[0].carry = Some((BARK, 1));
            world.settlers[0].logs = Default::default();
            world.settlers[0].logs[0] = 1;
            world.settlers[0].logs
        };
        assert!(world.line_pit(0, hex) && world.linings == [(hex, bark)] && !world.vacant(hex));
        // На коре плод держится дольше, а раскопанная ямка служит ещё раз.
        let mut lasts = |lined: bool| {
            world.hoards.clear();
            world.linings = if lined { vec![(hex, bark)] } else { Vec::new() };
            bury(&mut world, fruit, 1, hex);
            assert!(world.hoards[0].lined() == lined && world.linings.is_empty());
            let start = world.tick;
            while !world.hoards[0].gone() {
                wait(&mut world, CHECK);
            }
            (world.tick - start) as f32
        };
        assert!(lasts(true) > 1.15 * lasts(false));
        world.hoards[0].lining = Some(bark);
        world.settlers[0].truths.retain(|t| t.0 != Truth::BarkLasts);
        assert!(world.dig_hoard(0, hex) && world.linings == [(hex, bark)]);
        assert!(world.settlers[0].holds(Truth::BarkLasts), "подстилка цела");
        // Землю снимают лопатой вместе с ямкой, а кора идёт в запас.
        let had = world.stock(BARK);
        world.strike_hoard(0, hex);
        assert!(world.linings.is_empty() && world.stock(BARK) == had + 1);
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
