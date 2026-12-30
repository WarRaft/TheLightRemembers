//! Хранение еды. Свежее портится всегда, но можно сделать так, чтобы портилось не так скоро.
//!
//! До каждого способа доходят, увидев причину. Кто копал глину, тот знает, что внизу она холодная, и роет яму
//! для плодов. Кто видел, как в скисшую похлёбку налетело мух, прикрывает горшок корой. А кто заметил,
//! что от дыма мухи разлетаются, кладёт в костёр дёрн: он не горит, а чадит. Угольная куча дымит не хуже.
//!
//! Вечным ничего из этого еду не делает: вечно лежит только сушёное.

use crate::fruit::State;
use crate::house::HOME_RADIUS;
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::plan::Into;
use crate::soil::{LAYER, Matter};
use crate::{Action, Cut, Fruit, Goal, Hex, Item, Settler, Smoke, Terrain, World};

/// Сколько плодов влезает в яму.
pub const PIT_ROOM: u32 = 24;
/// Сколько тиков роют яму, если земля уже снята.
pub(crate) const SINK_TICKS: u32 = 160;
/// Столько раз копают наугад там, где глины не видно: дальше ясно, что под двором скала.
const TRIES: u8 = 2;
/// С какого расстояния видно, что стало с едой.
const SIGHT: u32 = 4;
/// Как часто приглядываются к мухам и дыму.
const LOOK: u64 = 400;
/// Ради меньшего запаса дымить незачем.
const SMOKE_FROM: u32 = 8;
pub(crate) const BARK: Item = Item::Wood(Cut::Bark);
const TURF: Item = Item::Cube(Matter::Turf);

/// Прохладная яма в глине.
#[derive(Clone, Debug)]
pub struct Pit {
    pub pos: Hex,
    /// Что в ней лежит. Это часть общего запаса, а не добавка к нему.
    pub(crate) kept: Vec<(Item, u32)>,
}

impl World {
    pub fn pit(&self) -> Option<&Pit> {
        self.yard.pit.as_ref()
    }

    /// Плоды в яме.
    pub fn pit_fruit(&self) -> Vec<(Fruit, u32)> {
        let kept = self.yard.pit.iter().flat_map(|p| &p.kept);
        let kept =
            kept.filter_map(|&(item, _)| if let Item::Fruit(f) = item { Some((f, self.kept(item))) } else { None });
        kept.filter(|x| x.1 > 0).collect()
    }

    /// Накрыт ли горшок корой.
    pub fn lidded(&self) -> bool {
        self.yard.lidded
    }

    /// Чадит ли костёр: в нём тлеет дёрн.
    pub fn smoky(&self) -> bool {
        self.tick < self.yard.smoky_until && self.fire().fuel > 0.0
    }

    /// Стоит ли над двором дым, от костра или от угольной кучи.
    fn smoked(&self) -> bool {
        self.smoky() || self.smoke() == Smoke::White
    }

    /// Сколько такого лежит в яме.
    pub(crate) fn kept(&self, item: Item) -> u32 {
        let kept = self.yard.pit.iter().flat_map(|p| &p.kept).find(|x| x.0 == item).map_or(0, |x| x.1);
        kept.min(self.stock(item))
    }

    /// Сколько такого лежит прямо у костра.
    pub(crate) fn loose(&self, item: Item) -> u32 {
        self.stock(item) - self.kept(item)
    }

    /// Во сколько раз дольше держится еда у костра и та, что в яме.
    pub(crate) fn shelter(&self, item: Item) -> (f32, f32) {
        let fruit = matches!(item, Item::Fruit(f) if f.state != State::Rotten);
        let loose = match item {
            Item::Stew(_) if self.lidded() && self.crock().is_some() => self.law(Law::LidKeeps),
            _ if fruit && self.smoked() => self.law(Law::SmokeKeeps),
            _ => 1.0,
        };
        (loose, if fruit { self.law(Law::PitKeeps) } else { 1.0 })
    }

    /// Откуда взять: с кучи у костра, а не хватает там — из ямы.
    pub(crate) fn fetch(&self, item: Item, n: u32) -> Action {
        match &self.yard.pit {
            Some(pit) if self.loose(item) < n && self.kept(item) >= n => Action::Draw(item, n, pit.pos),
            _ => Action::Take(item, n),
        }
    }

    /// В яме стало меньше.
    pub(crate) fn unkeep(&mut self, item: Item, n: u32) {
        if let Some(pit) = &mut self.yard.pit {
            pit.kept.iter_mut().filter(|x| x.0 == item).for_each(|x| x.1 = x.1.saturating_sub(n));
            pit.kept.retain(|x| x.1 > 0);
        }
    }

    pub(crate) fn keep(&mut self, item: Item, n: u32) {
        let Some(pit) = &mut self.yard.pit else { return };
        match pit.kept.iter_mut().find(|x| x.0 == item) {
            Some(x) => x.1 += n,
            None => pit.kept.push((item, n)),
        }
    }

    // --- яма ---

    /// Рука в глине: внизу она холодная.
    pub(crate) fn feel_clay(&mut self, i: usize) {
        let odds = self.odds(Chance::CoolHint);
        if self.settlers[i].holds(Truth::ClayCool) || !self.dawns(i, Glimpse::Truth(Truth::ClayCool), odds) {
            return;
        }
        self.discover(i, Truth::ClayCool, "наблюдение");
        self.settlers[i].speech = Some(("Холодная, как из ручья!", self.tick + 50));
    }

    /// Где рыть: где глина уже видна, а нет такого места — наугад. У воды не роют: зальёт.
    fn pit_site(&self) -> Option<Hex> {
        let water = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water);
        let fits = |h: &Hex| self.vacant(*h) && !h.neighbors().iter().any(water);
        let near = self.around_fire(HOME_RADIUS).into_iter().filter(fits);
        let spots = near.filter_map(|h| {
            let blind = self.tiles[&h].soils.last()?.matter != Matter::Clay;
            (!blind || self.yard.delved < TRIES).then_some((blind, h.distance(self.yard.pos), h.q, h.r))
        });
        spots.min().map(|x| Hex::new(x.2, x.3))
    }

    /// Снять слой. Под ним глина — роют дальше, и это уже яма, а скала — бросают.
    pub(crate) fn sink(&mut self, i: usize, hex: Hex) -> bool {
        if self.yard.pit.is_some() || !self.is_safe(hex) || self.built_on(hex) {
            return false;
        }
        let Some(tile) = self.tiles.get_mut(&hex).filter(|t| t.plain()) else { return false };
        let Some(top) = tile.soils.pop() else { return false };
        let rock = tile.soils.is_empty();
        tile.surface();
        self.store_cubes(&[top; LAYER as usize]);
        let name = self.settlers[i].name;
        if top.matter == Matter::Clay {
            self.yard.pit = Some(Pit { pos: hex, kept: Vec::new() });
            self.stats.pits += 1;
            self.settlers[i].speech = Some(("Сюда и сложим: тут прохладно", self.tick + 50));
            self.log(format!("{name}: в глине вырыта прохладная яма"));
        } else if rock {
            self.yard.delved += 1;
            self.settlers[i].speech = Some(("Дальше одна скала…", self.tick + 50));
        }
        true
    }

    /// Что отнести в яму: того, чего у костра больше.
    pub(crate) fn fruit_to_stow(&self, s: &Settler) -> Option<(Item, u32)> {
        let held: u32 = self.pit_fruit().iter().map(|x| x.1).sum();
        let room = PIT_ROOM.saturating_sub(held);
        let sound = |item: &Item| matches!(item, Item::Fruit(f) if matches!(f.state, State::Fresh | State::Wilted));
        if let Some((item, n)) = s.carry {
            return (sound(&item) && room > 0).then_some((item, n.min(room)));
        }
        let near = Item::foods().filter(sound).map(|i| (i, self.loose(i)));
        let (item, n) = near.max_by_key(|x| x.1)?;
        let n = n.min(item.fits(2)).min(room);
        (n > 0).then_some((item, n))
    }

    /// Свежее и вялое, что лежит прямо у костра.
    fn loose_fruit(&self) -> u32 {
        let sound = |i: &Item| matches!(i, Item::Fruit(f) if matches!(f.state, State::Fresh | State::Wilted));
        Item::foods().filter(sound).map(|i| self.loose(i)).sum()
    }

    // --- крышка ---

    /// Нужна ли этому человеку кора на крышку.
    pub(crate) fn wants_lid(&self, s: &Settler) -> bool {
        s.holds(Truth::LidKeeps) && self.crock().is_some() && !self.lidded()
    }

    /// Похлёбка скисла. Кто видел, что в ней плавает, задумается.
    pub(crate) fn stew_turned(&mut self) {
        if self.lidded() {
            return;
        }
        let at = self.yard.pos;
        let sees = |s: &Settler| s.pos.distance(at) <= SIGHT && !s.asleep() && !s.holds(Truth::LidKeeps);
        let seers: Vec<usize> = (0..self.settlers.len()).filter(|&i| sees(&self.settlers[i])).collect();
        for i in seers {
            if self.dawns(i, Glimpse::Truth(Truth::LidKeeps), self.odds(Chance::LidHint)) {
                self.discover(i, Truth::LidKeeps, "догадка");
                self.settlers[i].speech = Some(("Мух налетело… Прикрыть бы!", self.tick + 50));
                return;
            }
        }
    }

    // --- дым ---

    /// Дёрн в огне не горит, а чадит. Кто сидит вплотную, трёт глаза.
    pub(crate) fn smother(&mut self) {
        let span = self.law(Law::TurfSmokes) as u64;
        self.yard.smoky_until = self.yard.smoky_until.max(self.tick) + span;
        self.stats.smoked += 1;
        let (at, until) = (self.yard.pos, self.tick + span);
        for s in self.settlers.iter_mut().filter(|s| s.pos.distance(at) <= 1 && !s.asleep()) {
            s.feel(("дым ест глаза", -2.0), until);
        }
    }

    /// Дым стоит, а еда лежит: видно, что мух не стало.
    pub(crate) fn watch_smoke(&mut self) {
        if !self.tick.is_multiple_of(LOOK) || !self.smoked() || self.loose_fruit() == 0 {
            return;
        }
        let at = self.yard.pos;
        // Задумается тот, кто знает, что еда гниёт.
        let sees = |s: &Settler| {
            s.pos.distance(at) <= SIGHT && !s.asleep() && s.holds(Truth::Rots) && !s.holds(Truth::SmokeKeeps)
        };
        let Some(i) = self.settlers.iter().position(sees) else { return };
        if self.dawns(i, Glimpse::Truth(Truth::SmokeKeeps), self.odds(Chance::SmokeHint)) {
            self.discover(i, Truth::SmokeKeeps, "наблюдение");
            self.settlers[i].speech = Some(("Дым — и мухи разлетелись!", self.tick + 50));
        }
    }

    /// Пора ли подымить: еды у костра много, а дыма нет.
    fn wants_smoke(&self, s: &Settler) -> bool {
        s.holds(Truth::SmokeKeeps) && !self.smoked() && self.loose_fruit() >= SMOKE_FROM
    }

    /// Нужен ли кому-нибудь дёрн на дым.
    pub(crate) fn wants_smoke_turf(&self) -> bool {
        self.kin().any(|s| self.wants_smoke(s))
    }

    // --- всё вместе ---

    pub(crate) fn weigh_larder(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Sink(_) | Goal::Stow(_) | Goal::Cover | Goal::Smother) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || s.torch > 0 || self.is_high() || self.fire_is_dying() {
            return;
        }
        let free = |same: fn(Goal) -> bool| self.others_after(i, same) == 0.0;
        if self.wants_lid(s) && self.stock(BARK) > 0 && free(|g| g == Goal::Cover) {
            options.push((Goal::Cover, 0.40));
        }
        let people = self.folk() as u32;
        // Впрок берегут, когда есть что: последнее съедят и так.
        if self.meals() <= 1.3 * people as f32 {
            return;
        }
        let thieves = s.holds(Truth::BeastSteals);
        match &self.yard.pit {
            None if s.holds(Truth::ClayCool)
                && (s.holds(Truth::Rots) || thieves)
                && free(|g| matches!(g, Goal::Sink(_))) =>
            {
                options.extend(self.pit_site().map(|hex| (Goal::Sink(hex), 0.36)));
            }
            // На сегодня еду держат под рукой, а если её таскают, то совсем немного.
            Some(pit)
                if self.loose_fruit() > if thieves { people } else { 2 * people }
                    && self.is_safe(pit.pos)
                    && self.fruit_to_stow(s).is_some()
                    && free(|g| matches!(g, Goal::Stow(_))) =>
            {
                options.push((Goal::Stow(pit.pos), 0.36));
            }
            _ => {}
        }
        if self.wants_smoke(s) && self.hot() && self.stock(TURF) > 0 && free(|g| g == Goal::Smother) {
            options.push((Goal::Smother, 0.34));
        }
    }

    /// Чем кончается каждое из этих дел.
    pub(crate) fn larder_step(&self, s: &Settler, goal: Goal) -> Option<Action> {
        Some(match goal {
            Goal::Sink(hex) => Action::Sink(hex),
            Goal::Stow(hex) => {
                let (item, n) = self.fruit_to_stow(s)?;
                Action::Put(item, n, Into::Pit(hex))
            }
            Goal::Cover => Action::Put(BARK, 1, Into::Lid),
            Goal::Smother => Action::Put(TURF, 1, Into::Lamp(self.yard.pos)),
            _ => return None,
        })
    }

    #[cfg(test)]
    pub(crate) fn give_pit(&mut self, pos: Hex) {
        self.yard.pit = Some(Pit { pos, kept: Vec::new() });
    }
}
