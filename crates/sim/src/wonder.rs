//! Откуда берутся открытия. Путей три, и ни один не перебирает мир по списку.
//!
//! - **Случай.** Занят своим делом, а вещь сама показала, на что годится. Бывает с каждым.
//! - **Нужда.** Дров нет, огонь слабеет: пробуют всё, что под рукой.
//! - **Опыт.** Действие и предмет, которые ещё не сводили вместе. Этим занимаются на досуге: любознательные чаще, остальные реже.

use crate::act::ROPE_FIBER;
use crate::clay::CLAY;
use crate::craft::Craft;
use crate::fruit::State;
use crate::lore::{Fuel, Source, Thing, Tool, Truth};
use crate::plan::Into;
use crate::sense::Rub;
use crate::story;
use crate::tale::Outcome;
use crate::{Action, Cut, Goal, Hex, Item, Matter, Settler, Terrain, World};

const FEELING_TICKS: u64 = 1_500;
/// Дальше этого ради опыта не ходят.
const STROLL: u32 = 12;

type Spot = Option<(u32, i32, i32)>;

impl Goal {
    /// Затея ради ответа, а не ради пользы.
    pub(crate) fn experiment(self) -> bool {
        matches!(
            self,
            Goal::Probe(..)
                | Goal::Burn(_)
                | Goal::Sniff(_)
                | Goal::Rub(_)
                | Goal::Bind
                | Goal::Whittle
                | Goal::Stretch
                | Goal::Mould
                | Goal::Harden
                | Goal::Forge
                | Goal::Haft
                | Goal::Press
                | Goal::Lamp
                | Goal::Dry
                | Goal::TakeDown(_)
                | Goal::Soak(_)
                | Goal::Unsoak
                | Goal::Steep(..)
                | Goal::Bend
                | Goal::Hoard(_)
                | Goal::Ferment
                | Goal::Broach(_)
        )
    }
}

impl World {
    /// Незнакомое пробуют от нужды, а на досуге — из любопытства.
    pub(crate) fn weigh_wonder(
        &self,
        i: usize,
        safe: bool,
        around: &[Spot; Thing::COUNT],
        options: &mut Vec<(Goal, f32)>,
    ) {
        let s = &self.settlers[i];
        if safe && matches!(s.goal, Goal::Burn(_) | Goal::Sniff(_) | Goal::Rub(_)) {
            // С вещью в руках у огня не передумывают.
            options.push((s.goal, 0.8));
            return;
        }
        let burns = s.holds(Truth::Burns(Fuel::Wood));
        // Дров мало, а где их взять, неизвестно: тут уж пробуют всё подряд.
        let want = if burns { self.fuel_need() } else { 0.0 };
        // Бежать искать лес незачем, пока не знаешь, что взять с первого же дерева.
        let helpless = self.fire().fuel < 20.0
            && ![Thing::Tree, Thing::Log].iter().any(|&t| s.holds(Truth::Yields(Tool::Hand, t)));
        let mut best: Option<(Goal, f32)> = None;
        let mut ideas = Vec::new();
        for (goal, steps) in self.unknown(i, safe, around) {
            let Goal::Probe(tool, thing, _) = goal else { continue };
            let woody = if matches!(thing, Thing::Tree | Thing::Trunk | Thing::Log) { want } else { 0.0 };
            let mut need = match safe {
                _ if helpless => 1.8 * woody,
                true => 0.6 * woody,
                false => 0.85 * woody,
            };
            if safe && matches!(tool, Tool::Axe | Tool::Adze | Tool::Wedge) && s.wields(tool) {
                // Новый инструмент в руках — сам по себе повод.
                need = need.max(0.4);
            }
            // Кто спит на охапке травы, тому лёгкие крепкие стебли сами лезут в глаза.
            if safe && s.leisure(self.tick).is_some() | (thing == Thing::Cane) {
                match (tool, thing) {
                    (Tool::Flake, Thing::Bamboo) if s.wields(tool) => need = need.max(0.35),
                    (_, Thing::Cane) => need = need.max(0.4),
                    _ => {}
                }
            }
            let score = need - 0.01 * steps as f32;
            if need > 0.0 && best.is_none_or(|b| score > b.1) {
                best = Some((goal, score));
            }
            if steps <= STROLL {
                ideas.push(goal);
            }
        }
        options.extend(best);
        if !safe {
            return;
        }

        let trying = self.others_after(i, |g| matches!(g, Goal::Burn(_))) > 0.0;
        let untried = |item: Item| Fuel::of(item).is_some_and(|f| !s.holds(Truth::Burns(f)));
        // Пальцы после такого плода блестят. А в огне?
        let fat = |item: Item| matches!(item, Item::Fruit(f) if f.state < State::Rotten && s.knows_fat(f.kind) && !s.holds(Truth::FatBurns));
        // Суют в огонь всё подряд, но не последнее.
        let spare = |item: Item| match item {
            Item::Char | Item::Oil | Item::Cube(Matter::Brick) => self.stock(item) > 2,
            _ => item.food().is_none() || item.state() == State::Rotten || self.meals() > self.folk() as f32,
        };
        // Огонь слабеет, а чем его кормить, не знает никто: годится всё, что под рукой.
        let fading = if burns { 0.0 } else { 1.0 - self.fire().fuel / self.fire().capacity() };
        let stuff = [
            Item::Wood(Cut::Stick),
            Item::Fiber,
            Item::Cane,
            Item::Pelt,
            CLAY,
            Item::Cube(Matter::Turf),
            Item::Cube(Matter::Brick),
            Item::Oil,
            Item::Char,
        ]
        .into_iter()
        .chain(Item::foods());
        let stuff = stuff.filter(|&k| self.stock(k) > 0 && (untried(k) || fat(k)) && (spare(k) || fading > 0.6));
        let stuff: Vec<Item> = stuff.collect();
        if !trying && s.carry.is_none() && !stuff.is_empty() {
            let item = stuff[self.whim(s, 61, stuff.len())];
            ideas.push(Goal::Burn(item));
            if fading > 0.45 {
                options.push((Goal::Burn(item), 1.2 * fading.powi(2)));
            }
        }
        // Незнакомое нюхают и мнут в пальцах.
        if s.carry.is_none() {
            ideas.extend(self.curious_of(s).into_iter().flatten());
        }
        // Скол режет, но ствола не берёт, а палкой удар сильнее. Отсюда и мысль их связать.
        let hint = [(Tool::Flake, Thing::Trunk), (Tool::Stick, Thing::Tree), (Tool::Hand, Thing::Fiber)];
        let ripe = hint.into_iter().all(|(a, b)| s.holds(Truth::Yields(a, b))) && !s.holds(Truth::Axe);
        let rival = self.others_after(i, |g| g == Goal::Bind) > 0.0;
        let rock = around[Thing::Rock as usize].is_some();
        let bind = ripe && !rival && self.makes(s, Craft::Binding) && self.has_parts(s, rock);
        // Скол берёт дерево понемногу, а бревно уже треснуло само. Что, если расширить трещину?
        let hint = [(Tool::Flake, Thing::Trunk), (Tool::Hand, Thing::Log)];
        let cracked = hint.into_iter().all(|(a, b)| s.holds(Truth::Yields(a, b))) && !s.holds(Truth::Wedge);
        let wedge = cracked
            && !s.has_axe
            && self.others_after(i, |g| g == Goal::Whittle) == 0.0
            && self.makes(s, Craft::Wedging)
            && self.can_whittle(s, rock);
        // Тяжёлый блестящий камень не бьётся, а мнётся. Что будет, если его нагреть? А если привязать?
        let smith = s.ore.is_some_and(|o| s.assay(o).is_none_or(|a| !a.worked) && self.hot_enough(s, o))
            && s.has_stone
            && self.makes(s, Craft::Smithing)
            && s.blade.is_none()
            && (self.fire().fuel > 12.0 || self.furnace().is_some());
        let haft = s.blade.is_some() && !s.holds(Truth::Adze) && s.holds(Truth::Axe) && self.can_haft(s, rock);

        // Незнакомую руду тянет испытать огнём.
        let idle_smith = s.blade.is_none() && s.ore.is_none() && self.makes(s, Craft::Smithing);
        if idle_smith && self.others_after(i, |g| g == Goal::Forge) == 0.0 && self.strange_lode(s) {
            ideas.push(Goal::Forge);
        }

        // Начатый доводят до конца, даже если в голове уже новый.
        let free = s.carry.is_none() || s.goal.experiment();
        if !free || self.is_high() {
            return;
        }
        // Незнакомый блестящий камень за поясом не даёт покоя: что с ним сделает огонь?
        if smith && s.ore.is_some_and(|o| s.assay(o).is_none()) {
            options.push((Goal::Forge, 0.34 + 0.25 * s.curiosity()));
        }
        let works = [
            (bind, Goal::Bind, Craft::Binding),
            (wedge, Goal::Whittle, Craft::Wedging),
            (smith, Goal::Forge, Craft::Smithing),
            (haft, Goal::Haft, Craft::Binding),
        ];
        if let Some((_, goal, craft)) = works.into_iter().find(|w| w.0) {
            if let Some(score) = self.urge(s, craft) {
                options.push((goal, score + 0.05));
            }
            return;
        }
        let Some(score) = s.leisure(self.tick) else { return };
        let begun = ideas.iter().copied().find(|g| g.same_kind(s.goal));
        if !ideas.is_empty() {
            let idea = begun.unwrap_or_else(|| ideas[self.whim(s, 67, ideas.len())]);
            options.push((idea, score));
        }
    }

    /// Тянет ли взяться за дело, в котором ещё не мастер. Неудача раззадоривает: ждать новой затеи не нужно.
    pub(crate) fn urge(&self, s: &Settler, craft: Craft) -> Option<f32> {
        s.leisure(self.tick).or_else(|| s.stung_by(craft).then(|| 0.15 + 0.2 * s.curiosity()))
    }

    /// Чего человек ещё не пробовал, но мог бы: инструмент, вещь и сколько до неё шагов.
    fn unknown(&self, i: usize, safe: bool, around: &[Spot; Thing::COUNT]) -> Vec<(Goal, u32)> {
        let s = &self.settlers[i];
        let rock = safe && around[Thing::Rock as usize].is_some();
        let spare_stick = safe && s.carry.is_none() && self.stock(Item::Wood(Cut::Stick)) > 4;
        let at_hand = |tool| match tool {
            Tool::Stick => s.has_stick || spare_stick,
            _ => self.can_arm(s, tool, rock),
        };
        let news = |tool, thing| {
            let same = |g| matches!(g, Goal::Probe(a, b, _) if (a, b) == (tool, thing));
            !s.holds(Truth::Yields(tool, thing)) && self.others_after(i, same) == 0.0
        };
        let mut found = Vec::new();
        for tool in Tool::ALL.into_iter().filter(|&t| at_hand(t)) {
            for thing in Thing::WILD.into_iter().filter(|&t| tool.tries(t) && news(tool, t)) {
                let spot = match (tool, thing) {
                    (Tool::Flake, Thing::Trunk) => self.nearest_bark(i),
                    _ => around[thing as usize],
                };
                let Some((d, q, r)) = spot else { continue };
                if thing
                    .gives(tool)
                    .is_none_or(|(item, n)| s.room(item) >= if matches!(item, Item::Cube(_)) { n } else { 1 })
                {
                    found.push((Goal::Probe(tool, thing, Hex::new(q, r)), d));
                }
            }
        }
        // А это пробуют у костра, с тем, что уже принесли.
        let billet = Item::Wood(Cut::Billet);
        let crafts = [
            (Tool::Hand, Thing::Fiber, Item::Fiber, ROPE_FIBER),
            (Tool::Hand, Thing::Cane, Item::Cane, 2),
            (Tool::Adze, Thing::Billet, billet, 1),
        ];
        for (tool, thing, item, n) in crafts {
            let free = s.carry.is_none_or(|c| c.0 == item) && (thing != Thing::Cane || s.has_rope);
            if safe && free && at_hand(tool) && self.stock(item) + s.carried(item) >= n && news(tool, thing) {
                found.push((Goal::Probe(tool, thing, self.yard.pos), 0));
            }
        }
        found
    }

    /// Шаг сделан. Что под ногами и под рукой, то и может себя показать.
    pub(crate) fn stumble(&mut self, i: usize) {
        let s = &self.settlers[i];
        let at = |h: Hex| self.tiles.get(&h).and_then(|t| Thing::at(t).map(|thing| (thing, t.bare)));
        let beside = s.pos.neighbors().into_iter().any(|h| at(h).is_some_and(|t| t.0 == Thing::Rock));
        let vein = s.pos.neighbors().into_iter().any(|h| at(h).is_some_and(|t| t.0 == Thing::Vein));
        let fallen = !s.holds(Truth::Softens) && self.fallen_in_water(s.pos);
        let soft = self.supple_by_water(s);
        let (truth, line) = match at(s.pos) {
            _ if soft.is_some() => return soft.into_iter().for_each(|(t, line)| self.chance(i, t, line, true)),
            _ if fallen => (Truth::Softens, "На ветке твёрдый, а в воде размяк!"),
            _ if vein && s.has_stone => (Truth::Yields(Tool::Stone, Thing::Vein), "Блестит! Тяжёлый какой!"),
            _ if beside && s.has_stone => (Truth::Yields(Tool::Stone, Thing::Rock), "Камень упал и раскололся!"),
            _ if beside => (Truth::Yields(Tool::Hand, Thing::Rock), "От скалы отвалился камень!"),
            Some((Thing::Tree, _)) => (Truth::Yields(Tool::Hand, Thing::Tree), "Ветка сама сломалась!"),
            Some((Thing::Log, _)) => (Truth::Yields(Tool::Hand, Thing::Log), "Бревно, а сдвинулось!"),
            Some((Thing::Grass, _)) => (Truth::Yields(Tool::Hand, Thing::Grass), "Трава намоталась на ноги!"),
            Some((Thing::Clay, _)) => (Truth::Yields(Tool::Hand, Thing::Clay), "Увязаю! А оно мнётся…"),
            Some((Thing::Bamboo, _)) if s.has_flake => {
                (Truth::Yields(Tool::Flake, Thing::Bamboo), "Скол рассёк стебель, а внутри пусто!")
            }
            Some((Thing::Trunk, false)) if s.has_flake => {
                (Truth::Yields(Tool::Flake, Thing::Trunk), "Скол зацепил кору!")
            }
            _ => return,
        };
        self.chance(i, truth, line, true);
        if vein {
            self.chip(i);
        }
    }

    /// Дело сделано, а по пути вышло ещё что-то.
    pub(crate) fn surprise(&mut self, i: usize, action: Action) {
        if let Some((truth, line)) = self.telling_sort(i, action) {
            self.chance(i, truth, line, false);
        }
        let s = &self.settlers[i];
        let (truth, line) = match action {
            Action::Extract(Tool::Hand, Thing::Tree, _) if s.has_stick => {
                (Truth::Yields(Tool::Stick, Thing::Tree), "Палкой-то ловчее!")
            }
            Action::Extract(Tool::Hand, Thing::Grass, _) if s.has_flake => {
                (Truth::Yields(Tool::Flake, Thing::Grass), "Скол срезал целый пук!")
            }
            Action::Pick(_, hex) if self.tiles.get(&hex).is_some_and(|t| t.terrain == Terrain::Grass) => {
                (Truth::Yields(Tool::Hand, Thing::Turf), "Вывернулся целый ком земли!")
            }
            Action::Cull(..) => (Truth::Rubs(Rub::Herb), "Помялась, и пальцы в соку!"),
            Action::Extract(_, Thing::Grass, _) | Action::Stuff(_) => {
                (Truth::Yields(Tool::Hand, Thing::Fiber), "Трава скрутилась в жгут!")
            }
            Action::Sew(wear) if wear.cost().0 == Item::Fiber => {
                (Truth::Yields(Tool::Hand, Thing::Fiber), "Трава скрутилась в жгут!")
            }
            Action::Put(Item::Cane, _, Into::Stock) if s.has_rope => {
                (Truth::Yields(Tool::Hand, Thing::Cane), "Связка-то как держит! Хоть садись")
            }
            Action::Put(item, _, Into::Stock) => match Fuel::of(item) {
                Some(fuel @ Fuel::Wood) => (Truth::Burns(fuel), "Упала в огонь — и горит!"),
                Some(fuel @ Fuel::Clay) => (Truth::Burns(fuel), "Ком упал в огонь и окаменел!"),
                Some(fuel) => (Truth::Burns(fuel), "Выронил в огонь…"),
                None => return,
            },
            _ => return,
        };
        self.chance(i, truth, line, false);
    }

    /// Насколько охотно вещь выдаёт себя, у каждого мира своё и бросается один раз.
    fn chance(&mut self, i: usize, truth: Truth, line: &'static str, rare: bool) {
        let s = &self.settlers[i];
        if s.holds(truth) {
            return;
        }
        let key = match truth {
            Truth::Yields(tool, thing) => tool as i64 * 16 + thing as i64,
            Truth::Burns(fuel) => 200 + fuel as i64,
            Truth::Rubs(rub) => 310 + rub as i64,
            Truth::Softens => 303,
            Truth::SuppleFiber => 304,
            Truth::SuppleBark => 305,
            Truth::RichSoil => 301,
            Truth::DenseClay => 302,
            _ => 300,
        };
        let odds =
            self.odds_of(if rare { crate::odds::Chance::RareAccident } else { crate::odds::Chance::Accident }, key);
        // Чем чаще случалось на глазах, тем вернее заметят.
        if !self.dawns(i, crate::odds::Glimpse::Truth(truth), odds) {
            return;
        }
        self.discover(i, truth, "случай");
        self.stats.by_chance += 1;
        self.settlers[i].speech = Some((line, self.tick + 50));
    }

    /// Открытие: его видят и те, кто рядом. `way` — как до него дошли.
    pub(crate) fn discover(&mut self, i: usize, truth: Truth, way: &str) {
        const SIGHT: u32 = 4;
        let (pos, name, until) = (self.settlers[i].pos, self.settlers[i].name, self.tick + FEELING_TICKS);
        let news = !self.settlers.iter().any(|s| s.holds(truth));
        for (j, s) in self.settlers.iter_mut().enumerate() {
            if j == i || (s.pos.distance(pos) <= SIGHT && !s.asleep()) {
                s.realize(truth, Source::Seen);
            }
        }
        if news {
            if story::find_script(truth).is_some() {
                self.live_openly(i, Outcome::Find(truth));
            }
            let (what, how) = truth.label();
            self.log(format!("{name}, {way}: {what} = {how}"));
            if !truth.futile() {
                self.settlers[i].feel(("своё открытие", 7.0), until);
            }
        }
    }

    /// Что-то узнали делом: либо так и задумано, либо вышло само.
    pub(crate) fn witness(&mut self, i: usize, truth: Truth) {
        let trial = self.settlers[i].goal.experiment();
        if trial && !self.settlers[i].holds(truth) {
            self.stats.by_trial += 1;
        }
        self.discover(i, truth, if trial { "опыт" } else { "открытие" });
    }
}
