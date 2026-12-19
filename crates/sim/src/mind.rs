//! Как поселенец выбирает цель.
//!
//! Каждая доступная цель получает оценку полезности, побеждает лучшая,
//! к которой удалось построить план. Приказов нет: поселение держится на том,
//! что общие нехватки (дрова, еда, гаснущий свет) видны каждому и
//! превращаются в личные оценки, а характер их перекашивает.

use std::collections::VecDeque;

use crate::fruit::{Place as Grows, Size};
use crate::lore::{Fuel, Thing, Truth};
use crate::settler::{Side, Trait, Wear};
use crate::social::{Lore, PASTIMES, Place, TALKS};
use crate::society::{Deed, Value};
use crate::world::{LAMP_COST, STEP_TICKS, TORCH_MIN_FUEL};
use crate::{Action, Goal, Hex, Item, Piece, Quest, Settler, Slots, Terrain, Tide, World, noise};

/// Во сколько раз новое дело должно быть важнее, чтобы бросить текущее.
const STUBBORNNESS: f32 = 1.25;
const EXPLORE_DISTANCE: f32 = 38.0;
/// Слабее этого желание не стоит того, чтобы отвлекаться на ходу.
const WORTH_ASIDE: f32 = 0.12;
const HEARING: u32 = 25;
const CALL_TICKS: u64 = 80;

impl World {
    pub(crate) fn decide(&mut self, i: usize) {
        // Под чарами не выбирают.
        if let Some((spell, _)) = self.settlers[i].spell {
            let goal = Goal::Stray(spell);
            if self.settlers[i].goal != goal
                && let Some(plan) = self.plan(&self.settlers[i], goal)
            {
                self.start(i, goal, plan);
            }
            self.settlers[i].options = vec![(goal, 10.0)];
            return;
        }
        // Сорвавшемуся не до дел, но во тьме выживать всё равно нужно.
        if let Some((kind, _)) = self.settlers[i].outburst
            && self.is_safe(self.settlers[i].pos)
        {
            let goal = Goal::Break(kind);
            if self.settlers[i].goal != goal
                && let Some(plan) = self.plan(&self.settlers[i], goal)
            {
                self.start(i, goal, plan);
            }
            self.settlers[i].options = vec![(goal, 10.0)];
            return;
        }
        let mut options = self.weigh(i);
        let current = self.settlers[i].goal;
        let now = self.tick;
        let given_up = &mut self.settlers[i].given_up;
        given_up.retain(|g| g.1 > now);
        // Бежать и отдыхать можно всегда, от остального иногда отступаются.
        options.retain(|(goal, _)| {
            matches!(goal, Goal::Idle | Goal::Flee | Goal::Rouse(_)) || given_up.iter().all(|g| !g.0.same_kind(*goal))
        });
        for (goal, score) in &mut options {
            if goal.same_kind(current) {
                *goal = current;
                *score *= STUBBORNNESS;
            }
        }
        options.sort_by(|a, b| b.1.total_cmp(&a.1));

        let aside = options
            .iter()
            .enumerate()
            .filter(|(_, o)| o.1 >= WORTH_ASIDE)
            .find_map(|(at, &(goal, _))| Some((at, goal, self.fits_aside(i, goal)?)));
        if let Some((at, goal, action)) = aside {
            options.remove(at);
            self.settlers[i].side = Some(Side { goal, action, work: 0 });
        }
        // Недостижимое отпадает; у `Idle` план есть всегда.
        while let Some(&(best, _)) = options.first() {
            if best.same_kind(current) {
                break;
            }
            if let Some(plan) = self.plan(&self.settlers[i], best) {
                self.start(i, best, plan);
                break;
            }
            options.remove(0);
        }
        self.settlers[i].options = options;
    }

    /// Действие, которым цель достигается не отрываясь от текущего плана.
    /// Только для головы: заняв руки или ноги, можно испортить сам план.
    fn fits_aside(&self, i: usize, goal: Goal) -> Option<Action> {
        let s = &self.settlers[i];
        let busy = s.plan.front()?.slots();
        if s.side.is_some() || goal == s.goal || busy.overlaps(Slots::HEAD) {
            return None;
        }
        let plan = self.plan(s, goal)?;
        (plan.len() == 1 && plan[0].slots() == Slots::HEAD).then(|| plan[0])
    }

    fn start(&mut self, i: usize, goal: Goal, plan: VecDeque<Action>) {
        let s = &mut self.settlers[i];
        s.goal = goal;
        s.plan = plan;
        s.work = 0;
        s.path.clear();
        let (name, pos) = (s.name, s.pos);
        match goal {
            Goal::Explore(quest, _) if self.is_safe(pos) => {
                let what = if quest == Quest::Wood { "за дровами" } else { "за едой" };
                self.stats.trips += 1;
                self.log(format!("{name}: во тьму {what}"));
                if self.sea.tide != Tide::Calm {
                    self.deed(i, Deed::Reckless, None);
                }
            }
            Goal::Sleep if self.on_watch(self.settlers[i].id) => {
                self.log(format!("{name}: сон на посту"));
            }
            Goal::Help(id) if self.is_safe(pos) => {
                let friend = self.person(id).map_or("", |p| p.name);
                self.log(format!("{name}: на помощь! ({friend})"));
            }
            _ => {}
        }
    }

    /// Всё, что поселенец мог бы делать, с оценками. Список никогда не пуст.
    pub(crate) fn weigh(&self, i: usize) -> Vec<(Goal, f32)> {
        let s = &self.settlers[i];
        let safe = self.is_safe(s.pos);
        let mut options = Vec::new();

        let threat = self.threat_to(i);
        let can_call = s.called_at.is_none_or(|at| self.tick - at > CALL_TICKS);
        if threat.is_some() && can_call && self.settlers.len() > 1 {
            options.push((Goal::Shout, 0.9));
        }
        if !safe && s.torch == 0 && !s.heedless() {
            // С чужим светом рядом можно нести и обеими руками.
            let goal = if self.lit_by_friend(s) { Goal::Return } else { Goal::Flee };
            options.push((goal, 10.0));
            return options;
        }

        // Светло, но до костра не дойти: лучше перебежать через тьму, чем голодать.
        let cut_off = safe && s.torch == 0 && !s.heedless() && !self.around_fire(u32::MAX).contains(&s.pos);
        if cut_off && self.haven(s.pos).is_some_and(|h| h != s.pos) {
            options.push((Goal::Flee, 3.0));
        }

        options.push((Goal::Idle, 0.05));
        let hunger = s.hunger / 100.0;
        let fatigue = s.fatigue / 100.0;
        let chill = s.chill / 100.0;
        if hunger > 0.35 && s.side.is_none() && self.food_for(s).is_some() {
            let appetite = if s.is(Trait::Hungry) { 2.1 } else { 1.6 };
            options.push((Goal::Eat, hunger.powf(1.5) * appetite));
        }

        // Хватит ли факела на дорогу домой, с запасом на обходы.
        let way_home = s.pos.distance(Hex::ORIGIN) * STEP_TICKS as u32;
        if let Some(shade) = threat {
            let allies = self.settlers.iter().filter(|o| o.id != s.id && o.pos.distance(s.pos) <= 4).count() as f32;
            let health = s.health / 100.0;
            options.push((Goal::Return, 1.5 * (1.5 - s.courage()) + (1.0 - health) * 2.5));
            // Победа не в радость, если факел догорит раньше, чем покажется дом.
            if health > 0.35 && s.torch > way_home * 8 / 5 {
                options.push((Goal::Fight(shade.id), 1.5 * s.courage() * health + 0.4 * allies));
            }
            return options;
        }

        // Пока руки заняты у другого, его свет — это ты.
        if let Some(o) = self.settlers.iter().find(|o| self.relies_on(o, s)) {
            options.push((Goal::Escort(o.id), 6.0));
            return options;
        }

        let burning_out = s.torch < way_home * 8 / 5 + 80 && !s.heedless();
        if !safe && (burning_out || s.health < 40.0 || chill > 0.8) {
            options.push((Goal::Return, 5.0));
            return options;
        }
        if !safe && s.hunger > 80.0 && self.meals_for(s) > 0.0 {
            options.push((Goal::Return, 2.0));
        }
        if !safe && self.is_high() {
            // Прилив застал в пути: искать дальше — безумие.
            options.push((Goal::Return, 1.0));
        }
        self.weigh_help(i, &mut options);
        self.weigh_rescue(i, &mut options);

        if let Some((item, _)) = s.carry {
            let full = s.room(item) == 0;
            options.push((Goal::Return, if full { 0.95 } else { 0.5 }));
        } else if s.torch > 0 {
            // У огня факел гасят, если не собираются с ним уходить.
            let leaving = matches!(s.goal, Goal::Explore(..) | Goal::Help(_) | Goal::Beckon(_));
            options.push((Goal::Return, if safe && !leaving { 0.5 } else { 0.08 }));
        }
        self.weigh_gathering(i, safe, &mut options);
        self.weigh_wonder(i, safe, &mut options);
        self.weigh_fruit(i, safe, &mut options);

        if safe {
            let sleeping = s.goal == Goal::Sleep;
            let sleepy = if s.is(Trait::Sleepy) { 1.6 } else { 1.2 };
            // Общего часа для сна нет: у каждого свой порог, и спят кто когда.
            let own = 0.58 + 0.16 * noise::hash01(s.face, 5, 0, 0) - if s.is(Trait::Sleepy) { 0.1 } else { 0.0 };
            let limit = match self.on_watch(s.id) {
                // На посту держатся до последнего, но не все одинаково.
                true => {
                    if s.is(Trait::Sleepy) {
                        0.7
                    } else {
                        0.88
                    }
                }
                false => own,
            };
            if self.on_watch(s.id) {
                if let Some(next) = self.relief(s.id) {
                    options.push((Goal::Relieve(next), 1.4));
                }
                options.extend(self.duty(s));
            }
            if sleeping || fatigue > limit {
                // Начав спать, досыпает, а не вскакивает на полпути.
                let depth = if sleeping { fatigue.max(0.7) } else { fatigue };
                let pull = depth.powf(1.3);
                options.push((Goal::Sleep, pull * sleepy));
            }
            if self.tick < self.table_until {
                options.push((Goal::Gathering, 0.42));
            }
            let warming = s.goal == Goal::Warm;
            if warming || chill > 0.3 {
                let depth = if warming { chill.max(0.5) } else { chill };
                options.push((Goal::Warm, depth.powf(1.4) * 1.3));
            }
            if s.thirst > 25.0 {
                let shore = self.safe.iter().filter(|h| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water));
                let reach = self.reachable(s.pos, false);
                let shore = shore.filter(|h| h.neighbors().iter().any(|n| reach.contains_key(n)));
                if let Some(&hex) = shore.min_by_key(|h| (h.distance(s.pos), h.q, h.r)) {
                    options.push((Goal::Drink(hex), 0.3 + s.thirst / 120.0));
                }
            }
            self.weigh_lights(i, &mut options);
            self.weigh_cooking(i, &mut options);
            self.weigh_dressing(i, &mut options);
            self.weigh_company(i, &mut options);
            self.weigh_home(i, &mut options);
            self.weigh_memory(i, &mut options);
            self.weigh_society(i, &mut options);
            self.weigh_care(i, &mut options);
            let seat = self.seat_for(s).is_some();
            let ideas: Vec<usize> = (0..PASTIMES.len())
                .filter(|&p| seat || PASTIMES[p].place != Place::Seat)
                .filter(|&p| !PASTIMES[p].loud || !self.would_disturb(s))
                .collect();
            let idea = ideas[self.whim(s, 37, ideas.len())] as u8;
            options.push((Goal::Pastime(idea), (s.boredom / 100.0).powf(1.3) * 0.7));
        }
        options
    }

    fn weigh_help(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        // Кто сам едва держится, тот не подмога.
        if !s.holds(Truth::FireParts)
            || s.heedless()
            || s.health < 50.0
            || s.hunger > 75.0
            || s.fatigue > 92.0
            || s.carry.is_some()
        {
            return;
        }
        for o in &self.settlers {
            let calling = o.called_at.is_some_and(|at| self.tick - at <= CALL_TICKS);
            let distance = o.pos.distance(s.pos);
            // Посветить хватит и одного, отбиться — двоих. Остальные нужны дома.
            let enough = if matches!(o.goal, Goal::Beckon(_)) { 1 } else { 2 };
            let coming = self
                .settlers
                .iter()
                .filter(|x| x.id != s.id && matches!(x.goal, Goal::Help(id) | Goal::Escort(id) if id == o.id));
            if coming.count() >= enough {
                continue;
            }
            if o.id != s.id && calling && !self.is_safe(o.pos) && (2..=HEARING).contains(&distance) {
                // Во тьму идут за тем, кому верят, даже если не любят.
                let regard = self.regard(s.id, o.id);
                let care = 1.0 + (regard.liking + 2.0 * regard.trust) / 300.0;
                let kind = if s.is(Trait::Kind) { 1.4 } else { 1.0 };
                options.push((Goal::Help(o.id), 1.1 * s.courage() * care * kind));
            }
        }
    }

    /// Нужен ли этому человеку чужой факел прямо сейчас.
    fn relies_on(&self, o: &Settler, s: &Settler) -> bool {
        let near = o.id != s.id && s.torch > 0 && o.pos.distance(s.pos) <= 5 && !self.is_safe(o.pos);
        let both_hands = matches!(o.goal, Goal::Beckon(_) | Goal::Gather(Item::Fruit(_), _));
        near && (o.torch == 0 || (both_hands && o.called_at.is_some_and(|at| self.tick - at <= CALL_TICKS)))
    }

    fn weigh_gathering(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let dist = self.reachable(s.pos, s.torch > 0 || s.heedless());
        for item in [Item::Wood, Item::Fiber, Item::Pelt] {
            // В руках одно — за другим не тянемся.
            if s.room(item) == 0 {
                continue;
            }
            let others = self.others_after(i, |g| {
                matches!(g, Goal::Gather(k, _) if k == item)
                    || (item == Item::Wood && matches!(g, Goal::Explore(Quest::Wood, _)))
            });
            let mut need = self.need(item) / (1.0 + 0.4 * others);
            let burns = s.holds(Truth::Burns(Fuel::Wood));
            if item == Item::Wood && !burns {
                // Пока не знают, что дерево горит, оно годится лишь на поделки.
                need *= 0.45;
            }
            // Не знают, из чего это берётся, — не за чем и тянуться.
            let source = Thing::source_of(item).is_none_or(|t| s.holds(Truth::Yields(t)));
            let nearest = dist
                .iter()
                .filter(|&(&h, _)| source && self.yields(h, item) && !self.claimed(i, h))
                .map(|(&h, &d)| (d, h.q, h.r))
                .min();
            if let Some((d, q, r)) = nearest {
                let score = self.worth_the_walk(s, safe, need, d, item != Item::Fiber);
                if score > 0.0 {
                    options.push((Goal::Gather(item, Hex::new(q, r)), score));
                }
            }
            if item == Item::Wood && (source || burns) {
                let dire = self.stock(Item::Wood) == 0;
                let desperate = dire && self.lamps[0].fuel < 18.0 && burns;
                let dire = dire && burns;
                self.weigh_trip(i, safe, Quest::Wood, need, nearest.is_some(), (dire, desperate), options);
            }
        }
    }

    /// Незнакомое тянет потрогать: добывать из чего угодно и бросать в огонь что угодно.
    fn weigh_wonder(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let wonder = 0.2 + 0.15 * s.cares(Value::Daring) + 0.15 * s.boredom / 100.0;
        let burns = s.holds(Truth::Burns(Fuel::Wood));
        let taken = |thing| self.others_after(i, |g| matches!(g, Goal::Probe(t, _) if t == thing)) > 0.0;
        let unknown = [Thing::Tree, Thing::Grass, Thing::Rock, Thing::Water]
            .into_iter()
            .filter(|&t| !s.holds(Truth::Yields(t)) && !taken(t))
            .filter(|t| t.gives().is_none_or(|(item, _)| s.room(item) > 0));
        let unknown: Vec<Thing> = unknown.collect();
        if !unknown.is_empty() {
            let mut nearest: [Option<(u32, i32, i32)>; 4] = [None; 4];
            for (h, d) in self.reachable(s.pos, s.torch > 0 || s.heedless()) {
                for spot in h.neighbors().into_iter().chain([h]) {
                    let thing = self.tiles.get(&spot).and_then(Thing::at).filter(|t| unknown.contains(t));
                    let Some(thing) = thing.filter(|t| t.reach() == spot.distance(h)) else {
                        continue;
                    };
                    let best = &mut nearest[thing as usize];
                    let here = (d, spot.q, spot.r);
                    if best.is_none_or(|b| here < b) && !self.claimed(i, spot) {
                        *best = Some(here);
                    }
                }
            }
            for thing in unknown {
                let Some((d, q, r)) = nearest[thing as usize] else { continue };
                // Дров мало, а где их взять, неизвестно: тут уж пробуют всё подряд.
                let want = if thing == Thing::Tree && burns { self.need(Item::Wood) } else { 0.0 };
                let score = (wonder + 0.6 * want - 0.01 * d as f32).max(if safe { 0.0 } else { 0.8 * want });
                options.push((Goal::Probe(thing, Hex::new(q, r)), score));
            }
        }

        if safe && matches!(s.goal, Goal::Burn(_)) {
            // С вещью в руках у огня не передумывают.
            options.push((s.goal, 0.8));
            return;
        }
        let trying = self.others_after(i, |g| matches!(g, Goal::Burn(_))) > 0.0;
        let untried = |item: Item| Fuel::of(item).is_some_and(|f| !s.holds(Truth::Burns(f)));
        let spare = |item: Item| item.food().is_none() || self.meals() > self.settlers.len() as f32;
        // Огонь слабеет, а чем его кормить, не знает никто: годится всё, что под рукой.
        let fading = if burns { 0.0 } else { 1.0 - self.lamps[0].fuel / self.lamps[0].capacity() };
        let stuff = [Item::Wood, Item::Fiber, Item::Pelt].into_iter().chain(Item::foods());
        let stuff = stuff.filter(|&k| self.stock(k) > 0 && untried(k) && (spare(k) || fading > 0.6));
        let stuff: Vec<Item> = stuff.collect();
        // Сперва осматриваются, а играть с огнём начинают от скуки или от нужды.
        let moved = s.boredom > 48.0 || fading > 0.45;
        if safe && moved && !trying && s.carry.is_none() && !stuff.is_empty() {
            let item = stuff[self.whim(s, 61, stuff.len())];
            options.push((Goal::Burn(item), 0.8 * wonder + 1.2 * fading.powi(2)));
        }
    }

    /// Сколько ещё людей заняты тем же.
    fn others_after(&self, i: usize, same: impl Fn(Goal) -> bool) -> f32 {
        self.settlers.iter().enumerate().filter(|(j, o)| *j != i && same(o.goal)).count() as f32
    }

    fn worth_the_walk(&self, s: &Settler, safe: bool, need: f32, steps: u32, vital: bool) -> f32 {
        let score = need - steps as f32 * 0.01;
        if !safe && vital && need > 0.0 {
            // Во тьму ходят не ради одной ветки.
            score.max(0.6)
        } else if s.carry.is_some() && steps <= 6 && need > 0.0 {
            score.max(0.55)
        } else {
            score
        }
    }

    /// Собирать и искать плоды: каждый судит о них по тому, что пробовал сам.
    fn weigh_fruit(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let want = self.settlers.len() as f32 * 4.0;
        let meals = self.meals_for(s);
        let others =
            self.others_after(i, |g| matches!(g, Goal::Gather(Item::Fruit(_), _) | Goal::Explore(Quest::Food, _)));
        let mut need = (1.0 - meals / want).max(0.0) / (1.0 + 0.4 * others);
        if meals == 0.0 {
            need = need.max(s.hunger / 100.0 * 1.5);
        }
        if need == 0.0 {
            return;
        }
        // Вдвоём во тьме можно взять и то, на что нужны обе руки.
        let friend = !safe && self.settlers.iter().any(|o| o.id != s.id && o.torch > 0 && o.pos.distance(s.pos) <= 2);
        let someone_home = self.settlers.iter().any(|o| {
            let distance = o.pos.distance(s.pos);
            o.id != s.id
                && !o.asleep()
                && o.carry.is_none()
                && (2..=HEARING).contains(&distance)
                && !self.on_watch(o.id)
        });
        let mut best: Option<(Goal, f32)> = None;
        let mut nearby = false;
        for (hex, steps) in self.reachable(s.pos, s.torch > 0 || s.heedless()) {
            let Some(crop) = self.tiles.get(&hex).and_then(|t| t.harvest()) else {
                continue;
            };
            if self.claimed(i, hex) {
                continue;
            }
            let promise = self.promise(s, &crop);
            if promise <= 0.0 {
                continue;
            }
            for (fruit, n) in crop.fruits() {
                let item = Item::Fruit(fruit);
                let big = fruit.size == Size::Big && s.torch > 0;
                let walk = self.worth_the_walk(s, safe, need, steps, true) * (0.7 + 0.3 * promise.min(1.5));
                let option = if s.room(item) > 0 {
                    // Из разных размеров берут тот, которым полнее займёшь руки.
                    let load = n.min(s.room(item)) as f32 * self.power(item);
                    (Goal::Gather(item, hex), walk + 0.02 * load)
                } else if big && s.carry.is_none() && !self.is_safe(hex) && friend && steps <= 3 {
                    (Goal::Gather(item, hex), 1.6)
                } else if big && s.carry.is_none() && !self.is_safe(hex) && crop.place != Grows::Under {
                    let calm = self.sea.tide == Tide::Calm && s.torch > 350;
                    // Пока огонь в опасности, не до пиров.
                    let wood = self.stock(Item::Wood) > 0;
                    if !calm || !wood || !someone_home || steps > 8 {
                        continue;
                    }
                    (Goal::Beckon(hex), 0.75)
                } else {
                    continue;
                };
                nearby = true;
                let key = |(goal, score): &(Goal, f32)| (*score, goal.target().map(|h| (h.q, h.r)));
                if option.1 > 0.0 && best.as_ref().is_none_or(|b| key(&option) > key(b)) {
                    best = Some(option);
                }
            }
        }
        options.extend(best);
        self.weigh_trip(i, safe, Quest::Food, need, nearby, (meals == 0.0, meals == 0.0), options);
    }

    /// Уйти искать во тьму. `dire` — иначе не прожить, `desperate` — и отдыхать уже некогда.
    #[allow(clippy::too_many_arguments)]
    fn weigh_trip(
        &self,
        i: usize,
        safe: bool,
        quest: Quest,
        need: f32,
        nearby: bool,
        (dire, desperate): (bool, bool),
        options: &mut Vec<(Goal, f32)>,
    ) {
        let s = &self.settlers[i];
        let desperate = desperate && s.fatigue < 90.0;
        let rested = s.health > 60.0 && s.chill < 40.0 && s.hunger < 60.0 && s.fatigue < 65.0;
        // Кто не знает про тьму, уходит и без огня.
        let torch = s.torch > 0 || self.lamps[0].fuel > TORCH_MIN_FUEL;
        let ready = s.heedless() || (torch && s.holds(Truth::FireParts));
        // В прилив выходят, только когда иначе не дожить до отлива.
        // А приметам верят не все: они ведь врут.
        let heed = match self.sea.tide {
            Tide::Calm => true,
            Tide::Omen => s.cares(Value::Daring) > s.cares(Value::Safety),
            Tide::High => false,
        };
        let can_leave = ready && (!safe || ((rested || desperate) && (heed || dire || desperate)));
        if !can_leave || s.carry.is_some() || need <= 0.15 {
            return;
        }
        // Если рядом есть что собирать, тьма подождёт.
        let patience = if nearby { 0.45 } else { 0.9 };
        let goal = self.explore_goal(i);
        let mut score = need * patience * s.courage();
        if s.goal.same_kind(Goal::Explore(quest, goal)) && (s.torch > 0 || s.heedless()) {
            // С зажжённым факелом на полпути не передумывают.
            score = score.max(0.6);
        }
        options.push((Goal::Explore(quest, goal), score));
    }

    fn weigh_lights(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let wood = self.stock(Item::Wood) + s.carried(Item::Wood);
        if s.carry.is_some_and(|c| c.0 != Item::Wood) || wood == 0 {
            return;
        }
        // В прилив дорогу к дальнему фонарю может отрезать тьмой.
        let mut known = None;
        let mut near = |hex: Hex| {
            let dist = known.get_or_insert_with(|| self.reachable(s.pos, s.torch > 0 || s.heedless()));
            hex == Hex::ORIGIN || hex.neighbors().iter().any(|n| dist.contains_key(n))
        };
        for lamp in &self.lamps {
            let empty = 1.0 - lamp.fuel / lamp.capacity();
            if empty > 0.3 && s.holds(Truth::Burns(Fuel::Wood)) && !self.claimed(i, lamp.pos) && near(lamp.pos) {
                // Погаснет костёр — погибнут все.
                let weight = if lamp.pos == Hex::ORIGIN { 1.7 } else { 1.0 };
                options.push((Goal::Refuel(lamp.pos), empty * weight));
            }
        }
        if wood >= LAMP_COST && s.holds(Truth::FireParts) && s.holds(Truth::Burns(Fuel::Wood)) {
            for &site in self.sites.iter().filter(|&&h| !self.claimed(i, h)) {
                if !near(site) {
                    continue;
                }
                options.push((Goal::Build(site), 0.6));
            }
        }
    }

    fn weigh_cooking(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let busy = self.settlers.iter().any(|o| o.id != s.id && o.goal == Goal::Cook);
        let filled = self.pot.is_some() || self.pot_choice(s).is_some();
        let cooking = s.goal == Goal::Cook;
        if !busy && s.holds(Truth::Burns(Fuel::Wood)) && (cooking || (filled && self.stock(Item::Wood) > 0)) {
            let want = self.settlers.len() as f32 * 1.5;
            let stews = Item::foods().filter(|i| matches!(i, Item::Stew(_)) && self.would_eat(s, *i));
            let lack = 1.0 - stews.map(|i| self.stock(i)).sum::<u32>() as f32 / want;
            options.push((Goal::Cook, 0.5 * lack.max(0.0)));
        }
    }

    fn weigh_home(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let weight = |piece| match piece {
            Piece::Bed => 0.5,
            Piece::Table => 0.42,
            Piece::Bench => 0.38,
        };
        if let Goal::Furnish(..) = s.goal {
            // Иначе ноша в руках перевесит, и материал понесут обратно.
            options.push((s.goal, 0.6));
            return;
        }
        let Some(piece) = self.lacks_at_home(s.id) else {
            return;
        };
        // Стол один на всех, и делает его кто-то один.
        let shared = |o: &Settler| matches!(o.goal, Goal::Furnish(Piece::Table, _));
        if piece == Piece::Table && self.settlers.iter().any(shared) {
            return;
        }
        if let Some(hex) = self.spot_for(s, piece).filter(|&h| self.can_furnish(piece, h)) {
            options.push((Goal::Furnish(piece, hex), weight(piece)));
        }
    }

    fn weigh_dressing(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let missing = Wear::ALL.into_iter().filter(|&w| s.wears(w).is_none());
        let possible = missing.into_iter().find(|&w| {
            let (item, n) = w.cost();
            s.goal == Goal::Dress(w) || self.has_sewn(w) || self.stock(item) >= n
        });
        if let Some(wear) = possible {
            options.push((Goal::Dress(wear), 0.38 + wear.warmth()));
        }
    }

    fn weigh_company(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Talk(_, id) = s.goal
            && self.person(id).is_some_and(|o| self.is_safe(o.pos))
        {
            options.push((s.goal, 0.6));
            return;
        }
        let free = |o: &&Settler| {
            o.id != s.id
                && self.is_safe(o.pos)
                && !o.asleep()
                && o.spell.is_none()
                && o.listening.is_none()
                && o.outburst.is_none()
                && !self.avoids(s, o.id)
                && !matches!(o.goal, Goal::Talk(..))
                && o.pos.distance(s.pos) <= 14
        };
        // К близким тянет, но не всегда к одному и тому же.
        let charm = |o: &Settler| {
            let chance = noise::hash01(self.seed ^ 41, (s.id * 97 + o.id) as i64, self.hour(), 0);
            self.bond(s.id, o.id) / 100.0 + chance - o.pos.distance(s.pos) as f32 * 0.03
        };
        let friend = self.settlers.iter().filter(free).max_by(|a, b| charm(a).total_cmp(&charm(b)));
        let Some(o) = friend else { return };

        let bond = self.bond(s.id, o.id);
        let sad = o.mood() < 40.0;
        let quiet = !self.would_disturb(s);
        let seated = self.sitting(s) && self.sitting(o);
        let fitting: Vec<usize> = (0..TALKS.len())
            .filter(|&t| {
                let talk = &TALKS[t];
                let apt = match talk.lore {
                    Some(Lore::Tell) => {
                        self.truth_for(s, o).is_some()
                            || self.news_for(s, o).is_some()
                            || self.ember_for(s, o).is_some()
                            || self.trifle_for(s, o).is_some()
                    }
                    Some(Lore::Ask) => self.puzzled(s),
                    None => true,
                };
                apt && (!talk.loud || quiet)
                    && (!talk.for_sad || sad)
                    && (!talk.seated || seated)
                    && (talk.bond.0..=talk.bond.1).contains(&bond)
            })
            .collect();
        if fitting.is_empty() {
            return;
        }
        let comfort = fitting.iter().copied().find(|&t| TALKS[t].for_sad && s.is(Trait::Kind));
        // Новым знанием делятся охотно: оно может кого-то спасти.
        let warning = self.truth_for(s, o) == Some(Truth::DarkTakes);
        let comfort = comfort.filter(|_| !warning);
        let urge = fitting
            .iter()
            .copied()
            .find(|&t| TALKS[t].lore == Some(Lore::Tell))
            .filter(|_| warning || self.whim(s, 45, 2) == 0);
        let news = match urge {
            // О таком предупреждают сразу.
            Some(_) if warning => 0.6,
            Some(_) if comfort.is_none() => 0.22,
            _ => 0.0,
        };
        let talk = comfort.or(urge).unwrap_or_else(|| fitting[self.whim(s, 47, fitting.len())]);
        let longing = (s.loneliness / 100.0).powf(1.3) * 0.75;
        let eager = if s.is(Trait::Chatty) { 1.5 } else { 1.0 };
        let pity = if comfort.is_some() { 0.3 } else { 0.0 };
        // За общим столом разговор завязывается сам.
        let gathered = self.tick < self.table_until && seated;
        let table_talk = if gathered { 0.3 * (s.loneliness / 50.0).min(1.0) } else { 0.0 };
        options.push((Goal::Talk(talk as u8, o.id), longing * eager + pity + table_talk + news));
    }

    /// Станет ли человек шуметь: кто ценит покой, бережёт чужой сон, а кто обещал — держит слово.
    fn would_disturb(&self, s: &Settler) -> bool {
        self.settlers.iter().filter(|o| o.id != s.id && o.pos.distance(s.pos) <= 6).any(|o| {
            let deed = if o.asleep() { Deed::Noise } else { Deed::Song };
            s.promises.contains(&(o.id, deed)) || (o.asleep() && s.cares(Value::Quiet) > 0.9)
        })
    }

    /// Прихоть: случайна, но держится какое-то время.
    fn whim(&self, s: &Settler, salt: u64, choices: usize) -> usize {
        (noise::hash(self.seed ^ salt, s.id as i64, self.hour(), 0) % choices as u64) as usize
    }

    fn hour(&self) -> i64 {
        (self.tick / 100) as i64
    }

    /// Насколько поселению не хватает ресурса, 0..1.
    fn need(&self, item: Item) -> f32 {
        let lack = |have: u32, want: f32| (1.0 - have as f32 / want).max(0.0);
        // Материал нужен, только если кому-то есть что из него сшить.
        let bare = |item: Item| {
            let lacks = |s: &Settler| Wear::ALL.iter().any(|w| w.cost().0 == item && s.wears(*w).is_none());
            self.settlers.iter().any(lacks)
        };
        let lacks = |piece| self.settlers.iter().any(|s| self.lacks_at_home(s.id) == Some(piece));
        let unfurnished = [Piece::Bed, Piece::Table, Piece::Bench].into_iter().any(lacks);
        match item {
            Item::Wood => {
                let building = if unfurnished { 8.0 } else { 0.0 };
                lack(self.stock(item), 15.0 + 8.0 * self.lamps.len() as f32 + building)
            }
            Item::Fiber if bare(item) || lacks(Piece::Bed) => 0.4 * lack(self.stock(item), 6.0),
            Item::Pelt if bare(item) => 0.8 * lack(self.stock(item), 8.0),
            _ => 0.0,
        }
    }

    pub(crate) fn yields(&self, hex: Hex, item: Item) -> bool {
        self.tiles.get(&hex).is_some_and(|t| match item {
            // Плодовое дерево не рубят.
            Item::Wood => t.terrain == Terrain::Tree && t.crop.is_none(),
            Item::Fruit(f) => t.harvest().is_some_and(|c| c.kind == f.kind && c.left[f.size as usize] > 0),
            Item::Fiber => t.terrain == Terrain::Grass && t.lush() && t.crop.is_none(),
            Item::Pelt => t.pelts > 0 && t.terrain.passable(),
            Item::Stew(_) => false,
        })
    }

    fn claimed(&self, i: usize, hex: Hex) -> bool {
        self.settlers.iter().enumerate().any(|(j, o)| j != i && o.goal.target() == Some(hex))
    }

    fn explore_goal(&self, i: usize) -> Hex {
        let s = &self.settlers[i];
        let turn = noise::hash01(self.seed ^ 11, s.id as i64, self.tick as i64, 0);
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        let (x, y) = s.pos.to_plane();
        Hex::from_plane(x + cos * EXPLORE_DISTANCE, y + sin * EXPLORE_DISTANCE)
    }
}
