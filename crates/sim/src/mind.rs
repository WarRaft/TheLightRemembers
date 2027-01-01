//! Как поселенец выбирает цель.
//!
//! Каждая доступная цель получает оценку полезности, побеждает лучшая,
//! к которой удалось построить план. Приказов нет: поселение держится на том,
//! что общие нехватки (дрова, еда, гаснущий свет) видны каждому и
//! превращаются в личные оценки, а характер их перекашивает.

use std::collections::VecDeque;

use crate::act::{PICK_TICKS, ROPE_FIBER};
use crate::bridge::Deck;
use crate::clay::CLAY;
use crate::craft::Craft;
use crate::fruit::{Place as Grows, STARVING, Size};
use crate::house::BED_FIBER;
use crate::lore::{Fuel, Thing, Tool, Truth};
use crate::plan::Into;
use crate::settler::{FEAR_MAX, Side, Trait, Wear};
use crate::social::{Lore, PASTIMES, Place, TALKS};
use crate::society::{Deed, Value};
use crate::soil::{LAYER, Matter};
use crate::world::{STEP_TICKS, TORCH_MIN_FUEL};
use crate::{Action, Cut, Goal, Hex, Item, Make, Piece, Quest, Settler, Slots, Terrain, Tide, World, noise};

/// Во сколько раз новое дело должно быть важнее, чтобы бросить текущее.
const STUBBORNNESS: f32 = 1.25;
/// За корой впрок дальше этого не ходят.
const BARK_NEAR: u32 = 8;
const EXPLORE_DISTANCE: f32 = 38.0;
/// Слабее этого желание не стоит того, чтобы отвлекаться на ходу.
const WORTH_ASIDE: f32 = 0.12;
pub(crate) const HEARING: u32 = 25;
/// Насколько тянет поесть, когда едят все.
const TOGETHER: f32 = 0.35;
const CALL_TICKS: u64 = 80;
/// Как далеко от костра расчищают опушку от деревьев, где может притаиться тень, и как охотно.
const CLEAR_RANGE: u32 = 9;
const CLEAR_WEIGHT: f32 = 0.55;

impl World {
    /// Сколько огня нужно, чтобы дойти отсюда до своего костра, а погас он — до ближайшего, с запасом на обходы.
    pub(crate) fn way_back(&self, from: Hex) -> u32 {
        let own = self.yard.pos.distance(from);
        let way = if self.fire().fuel > 0.0 { own } else { self.to_burning(from) };
        way * STEP_TICKS as u32 * 8 / 5 + 80
    }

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
        self.rest_when_ill(i, &mut options);
        self.stay_in(i, &mut options);
        self.mind_the_edge(i, &mut options);
        for (goal, score) in &mut options {
            *score = self.settlers[i].sway(*goal, *score);
        }
        self.seek_solace(&self.settlers[i], &mut options);
        options.retain(|&(goal, score)| !self.too_merry(&self.settlers[i], goal, score));
        let current = self.settlers[i].goal;
        let now = self.tick;
        let given_up = &mut self.settlers[i].given_up;
        given_up.retain(|g| g.1 > now);
        // Бежать и отдыхать можно всегда, от остального иногда отступаются.
        options.retain(|(goal, _)| {
            matches!(goal, Goal::Idle | Goal::Flee | Goal::Rouse(_)) || given_up.iter().all(|g| !g.0.same_kind(*goal))
        });
        for (goal, score) in &mut options {
            // Пока рядом спят, шумное откладывают. Начатое доделывают, а спасение ждать не может.
            // А кто дал слово не шуметь, тот отложит и начатое.
            let begun = goal.same_kind(current);
            if *score < 1.0 && (!begun || self.settlers[i].abides(Deed::Noise)) {
                *score *= self.courtesy(&self.settlers[i], *goal);
            }
            *score *= self.restraint(&self.settlers[i], *goal);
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
        if matches!(goal, Goal::Yield(_)) {
            self.gives_way(i);
        }
        if matches!(goal, Goal::Rout(_)) && self.settlers[i].goal != goal {
            self.stats.rooter_routed += 1;
            self.settlers[i].speech = Some(("Опять роется! А ну пошёл!", self.tick + 50));
        }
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

        if self.gripped(s.id).is_some() {
            return vec![(Goal::Struggle, 10.0)];
        }
        if let Some(shade) = self.captive(s.id) {
            // Держат, пока самого не начнёт забирать тьма.
            if s.fear < FEAR_MAX * 3 / 5 || safe {
                return vec![(Goal::Haul(shade.id), 10.0)];
            }
        }
        // Чужой огонь догорает: пора домой вместе, а не за новой тенью.
        if self.friends_light_ends(s) {
            return vec![(Goal::Return, 10.0)];
        }
        let threat = self.threat_to(i);
        let can_call = s.called_at.is_none_or(|at| self.tick - at > CALL_TICKS);
        if threat.is_some() && can_call && self.settlers.len() > 1 {
            options.push((Goal::Shout, 0.9));
        }
        // Охотник знает, на что вышел, но и свой срок во тьме помнит.
        if let Goal::Catch(id) = s.goal
            && !safe
            && s.fear < FEAR_MAX / 3
            && let Some(shade) = self.shades.iter().find(|x| x.id == id && x.held.is_none() && !x.burnt)
            && shade.pos.distance(s.pos) <= 6
            && self.hunts(s, shade).is_some()
        {
            return vec![(s.goal, 10.0)];
        }
        // Костёр погас, и дома теперь такая же тьма. Пока есть чем, его разжигают снова.
        let out = self.fire().fuel <= 0.0 && !s.heedless();
        if out && let Some(goal) = self.save_fire(s) {
            options.push((goal, 11.0));
            return options;
        }
        if !safe && s.torch == 0 && !s.heedless() {
            // С чужим светом рядом можно нести и обеими руками.
            // До света не добежать — остаётся раздуть тлеющий факел.
            let time = FEAR_MAX.saturating_sub(s.fear) * 3 / 4 / STEP_TICKS as u32;
            let far = || self.haven(s.pos).is_none_or(|h| h.distance(s.pos) > time);
            let goal = match () {
                _ if self.lit_by_friend(s) => Goal::Return,
                _ if s.smoulder.is_some_and(|m| m.1 > self.tick) && (s.goal == Goal::Fan || far()) => Goal::Fan,
                // С гнилушкой не тают: домой идут, а не бегут.
                _ if s.foxfire > self.way_back(s.pos) => Goal::Return,
                _ => Goal::Flee,
            };
            options.push((goal, 10.0));
            return options;
        }

        // Светло, но до костра не дойти: лучше перебежать через тьму, чем голодать.
        let cut_off =
            safe && self.is_dry(s.pos) && s.torch == 0 && !s.heedless() && !self.around_fires().contains(&s.pos);
        if cut_off && self.haven_for(s).is_some_and(|h| h != s.pos) {
            options.push((Goal::Flee, 3.0));
        }

        // Вызвался светить — охотника не бросает и чужой тени не пугается.
        if let Some(goal) = self.still_backing(s) {
            return vec![(goal, 6.0)];
        }

        options.push((Goal::Idle, 0.05));
        let hunger = s.hunger / 100.0;
        let fatigue = s.fatigue / 100.0;
        let chill = s.chill / 100.0;
        let peckish = if self.mealtime() && safe { 0.28 } else { 0.35 };
        if hunger > peckish && s.side.is_none() && !self.leaves_last(s) && self.food_for(s).is_some() {
            let appetite = if s.is(Trait::Hungry) { 2.1 } else { 1.6 };
            // Едят охотнее вместе: пока никто не звал, терпимый голод подождёт остальных.
            let patience = if self.mealtime() { 1.0 } else { self.solitude(s) };
            let shared = if self.mealtime() { TOGETHER } else { 0.0 };
            options.push((Goal::Eat, hunger.powf(1.5) * appetite * patience + shared));
        }

        // Хватит ли факела на дорогу домой, с запасом на обходы.
        let way_home = self.way_back(s.pos);
        if let Some(shade) = threat {
            let allies = self.settlers.iter().filter(|o| o.id != s.id && o.pos.distance(s.pos) <= 4).count() as f32;
            let health = s.health / 100.0;
            options.push((Goal::Return, 1.5 * (1.5 - s.courage()) + (1.0 - health) * 2.5));
            // Победа не в радость, если факел догорит раньше, чем покажется дом.
            if let Some(eager) = self.hunts(s, shade) {
                options.push((Goal::Catch(shade.id), eager * s.courage() * health));
            }
            // Еда под рукой: сорвать её быстрее, чем потом вернуться.
            if self.starving(s) && matches!(s.goal, Goal::Gather(Item::Fruit(_), hex) if hex == s.pos) {
                options.push((s.goal, 4.0));
            }
            if health > 0.35 && (safe || s.torch > way_home) {
                options.push((Goal::Fight(shade.id), 1.5 * s.courage() * health + 0.4 * allies));
            }
            return options;
        }

        // Пока руки заняты у другого, его свет — это ты.
        if !out && let Some(o) = self.settlers.iter().find(|o| self.relies_on(o, s)) {
            options.push((Goal::Escort(o.id), 6.0));
            return options;
        }

        // Огонь в руке, охапка дров и лес вокруг: домой можно и не идти.
        if !safe && !out {
            let site = match s.goal {
                Goal::Kindle(hex) if self.yards.is_empty() => Some(hex),
                _ => self.camp_site(s),
            };
            if let Some(hex) = site {
                options.push((Goal::Kindle(hex), 6.0));
                return options;
            }
        }
        let burning_out = s.torch < way_home && !s.heedless();
        // Слабость от голода дома не пройдёт, если там пусто.
        let frail = s.health < 40.0 && !self.starving(s);
        if !safe && !out && (burning_out || frail || chill > 0.8 || s.sapped == Some(crate::Sap::Cold)) {
            options.push((Goal::Return, 5.0));
            return options;
        }
        // Переход короткий: с полдороги не сворачивают.
        if !safe && matches!(s.goal, Goal::Move(_) | Goal::Visit(_)) {
            self.weigh_move(i, &mut options);
            self.weigh_visit(i, &mut options);
            return options;
        }
        if !safe && s.hunger > 80.0 && self.meals_for(s) > 0.0 {
            options.push((Goal::Return, 2.0));
        }
        if !safe && self.is_high() {
            // Прилив застал в пути: искать дальше — безумие.
            options.push((Goal::Return, 1.0));
        }
        self.weigh_yield(i, &mut options);
        self.weigh_summons(i, &mut options);
        self.weigh_riddle(i, &mut options);
        self.weigh_help(i, &mut options);
        self.weigh_rescue(i, &mut options);
        self.weigh_bodies(i, &mut options);
        self.weigh_trails(i, &mut options);
        self.weigh_unmount(i, &mut options);
        self.weigh_foxfire(i, safe, &mut options);

        if let Some((item, _)) = s.carry {
            // Ноша, которой уже нашли дело, в запас не просится.
            let bound = s.plan.iter().any(|a| match a {
                Action::Put(_, _, into) => *into != Into::Stock,
                Action::Lay(..) => true,
                // Взятое для работы, например плоды под камень, несут не в запас, а в дело.
                a => a.uses(item),
            });
            let full = s.room(item) == 0 && !bound;
            options.push((Goal::Return, if full { 0.95 } else { 0.5 }));
        } else if s.torch > 0 {
            // У огня факел гасят, если не собираются с ним уходить.
            let leaving =
                matches!(s.goal, Goal::Explore(..) | Goal::Help(_) | Goal::Back(_) | Goal::Track(_) | Goal::Beckon(_));
            options.push((Goal::Return, if safe && !leaving { 0.5 } else { 0.08 }));
        }
        self.weigh_gathering(i, safe, &mut options);
        self.weigh_fruit(i, safe, &mut options);

        if safe {
            let sleeping = s.goal == Goal::Sleep;
            let sleepy = if s.is(Trait::Sleepy) { 1.6 } else { 1.2 };
            // Общего часа для сна нет: у каждого своя норма, и спят кто когда, пока не договорятся.
            let own = self.bedtime(s) / 100.0 - self.early_to_bed(s);
            let limit = match self.on_watch(s.id) {
                // На посту держатся до последнего, но не все одинаково.
                true => {
                    let will = if s.is(Trait::Sleepy) { 0.7 } else { 0.88 };
                    if s.abides(Deed::SleptOnPost) { will + 0.06 } else { will }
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
                let depth = if sleeping || own < 0.6 { fatigue.max(0.7) } else { fatigue };
                let pull = depth.powf(1.3);
                // Сильный голод будит даже соню, если дома есть что съесть.
                let hungry = s.hunger > STARVING && self.meals_for(s) > 0.0;
                options.push((Goal::Sleep, if hungry { 0.4 * pull } else { pull * sleepy }));
            }
            if self.tick < self.yard.table_until {
                options.push((Goal::Gathering, 0.42));
            }
            let warming = s.goal == Goal::Warm;
            if warming || chill > 0.3 {
                let depth = if warming { chill.max(0.5) } else { chill };
                options.push((Goal::Warm, depth.powf(1.4) * 1.3));
            }
            self.weigh_water(i, &mut options);
            self.weigh_wash(i, &mut options);
            self.weigh_scrub(i, &mut options);
            self.weigh_move(i, &mut options);
            self.weigh_rift(i, &mut options);
            self.weigh_visit(i, &mut options);
            self.weigh_lights(i, &mut options);
            self.weigh_hunt(i, &mut options);
            self.weigh_cooking(i, &mut options);
            self.weigh_dressing(i, &mut options);
            self.weigh_company(i, &mut options);
            self.weigh_home(i, &mut options);
            self.weigh_bridge(i, &mut options);
            self.weigh_hoist(i, &mut options);
            self.weigh_air(i, &mut options);
            self.weigh_shift(i, &mut options);
            self.weigh_memory(i, &mut options);
            self.weigh_records(i, &mut options);
            self.weigh_crafts(i, &mut options);
            self.weigh_clay(i, &mut options);
            self.weigh_oil(i, &mut options);
            self.weigh_char(i, &mut options);
            self.weigh_spoil(i, &mut options);
            self.weigh_soak(i, &mut options);
            self.weigh_supple(i, &mut options);
            self.weigh_hoard(i, &mut options);
            self.weigh_paint(i, &mut options);
            self.weigh_larder(i, &mut options);
            self.weigh_bauble(i, &mut options);
            self.weigh_brew(i, &mut options);
            self.weigh_rhythm(i, &mut options);
            self.weigh_drum(i, &mut options);
            self.weigh_spirit(i, &mut options);
            self.weigh_lull(i, &mut options);
            self.weigh_recall(i, &mut options);
            self.weigh_tale(i, &mut options);
            self.weigh_soil(i, &mut options);
            self.weigh_garden(i, &mut options);
            self.weigh_husbandry(i, &mut options);
            self.weigh_society(i, &mut options);
            self.weigh_care(i, &mut options);
            self.weigh_nursing(i, &mut options);
            self.weigh_cures(i, &mut options);
            self.weigh_plea(i, &mut options);
            self.weigh_days(i, &mut options);
            self.weigh_treat(i, &mut options);
            self.weigh_beast(i, &mut options);
            let seat = self.seat_for(s).is_some();
            let ideas: Vec<usize> = (0..PASTIMES.len())
                .filter(|&p| seat || PASTIMES[p].place != Place::Seat)
                .filter(|&p| !PASTIMES[p].loud || s.merry() || !self.would_disturb(s))
                // Навеселе тянет петь и плясать.
                .filter(|&p| !s.merry() || PASTIMES[p].loud)
                .collect();
            let idea = ideas[self.whim(s, 37, ideas.len())] as u8;
            let careless = self.fire().fuel < 12.0 && self.firewood() > 0.0 && s.abides(Deed::Carefree);
            if !careless {
                options.push((Goal::Pastime(idea), (s.boredom / 100.0).powf(1.3) * 0.7));
            }
        }
        if safe {
            self.weigh_evening(i, &mut options);
            self.weigh_custom(i, &mut options);
            self.weigh_rite(i, &mut options);
        }
        self.put_food_first(i, &mut options);
        options
    }

    pub(crate) fn weigh_help(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        // Кто сам едва держится, тот не подмога.
        if !s.knows_torch() || s.heedless() || s.health < 50.0 || s.hunger > 75.0 || s.fatigue > 92.0 {
            return;
        }
        for o in &self.settlers {
            if o.id != s.id && self.gripped(o.id).is_some() {
                options.extend(self.rush(s, o));
                continue;
            }
            // С полными руками идут, только если кого-то уже схватили.
            if s.carry.is_some() {
                continue;
            }
            let calling = o.called_at.is_some_and(|at| self.tick - at <= CALL_TICKS);
            let distance = o.pos.distance(s.pos);
            // Посветить хватит и одного, отбиться — двоих. Остальные нужны дома.
            let hunting = matches!(o.goal, Goal::Rally(_));
            let enough = if hunting || matches!(o.goal, Goal::Beckon(_)) || self.fire_is_dying() { 1 } else { 2 };
            let coming = self.settlers.iter().filter(|x| {
                x.id != s.id && matches!(x.goal, Goal::Help(id) | Goal::Escort(id) | Goal::Back(id) if id == o.id)
            });
            // Сонного на охоту не поднимают.
            let drowsy = hunting && (s.goal == Goal::Sleep || s.fatigue > 70.0);
            if drowsy || coming.count() >= enough {
                continue;
            }
            if o.id != s.id && calling && (hunting || !self.is_safe(o.pos) && distance >= 2) && distance <= HEARING {
                // Во тьму идут за тем, кому верят, даже если не любят.
                let regard = self.regard(s.id, o.id);
                let care = 1.0 + (regard.liking + 2.0 * regard.trust) / 300.0;
                let kind = if s.is(Trait::Kind) { 1.4 } else { 1.0 };
                let goal = if hunting { Goal::Back(o.id) } else { Goal::Help(o.id) };
                options.push((goal, 1.1 * s.courage() * care * kind));
            }
        }
    }

    /// Нужен ли этому человеку чужой факел прямо сейчас.
    fn relies_on(&self, o: &Settler, s: &Settler) -> bool {
        let near = o.id != s.id && s.torch > 0 && o.pos.distance(s.pos) <= 5 && !self.is_safe(o.pos);
        let both_hands = matches!(o.goal, Goal::Beckon(_) | Goal::Gather(Item::Fruit(_), _));
        near && (o.torch == 0 || (both_hands && o.called_at.is_some_and(|at| self.tick - at <= CALL_TICKS)))
    }

    /// Ближнее каждого вида, до чего можно дотянуться: шаги и место.
    fn surroundings(&self, i: usize) -> [Option<(u32, i32, i32)>; Thing::COUNT] {
        let s = &self.settlers[i];
        let mut nearest = [None; Thing::COUNT];
        for (h, d) in self.reachable(s.pos, s.torch > 0 || s.heedless()) {
            for spot in h.neighbors().into_iter().chain([h]) {
                let thing = self.tiles.get(&spot).and_then(Thing::at);
                let dug = |t: &Thing| matches!(t, Thing::Turf | Thing::Clay);
                let thing = thing.filter(|t| t.reach() == spot.distance(h) && (!dug(t) || self.quarry(spot)));
                let Some(thing) = thing else {
                    continue;
                };
                let best: &mut Option<(u32, i32, i32)> = &mut nearest[thing as usize];
                let here = (d, spot.q, spot.r);
                if best.is_none_or(|b| here < b) && !self.claimed(i, spot) {
                    *best = Some(here);
                }
            }
        }
        nearest
    }

    fn weigh_gathering(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let around = self.surroundings(i);
        self.weigh_wood(i, safe, &around, options);
        self.weigh_wonder(i, safe, &around, options);

        let others = |item| self.others_after(i, |g| matches!(g, Goal::Gather(k, _) if k == item));
        let fits = |item| s.room(item) >= if matches!(item, Item::Cube(_)) { LAYER } else { 1 };
        let need = |item| if fits(item) { self.need(item) / (1.0 + 0.4 * others(item)) } else { 0.0 };
        let mut push = |item, nearest: Option<(u32, i32, i32)>, vital| {
            let Some((d, q, r)) = nearest else { return };
            let score = self.worth_the_walk(s, safe, need(item), d, vital);
            if score > 0.0 {
                options.push((Goal::Gather(item, Hex::new(q, r)), score));
            }
        };
        if s.holds(Truth::Yields(Tool::Hand, Thing::Grass)) {
            push(Item::Fiber, around[Thing::Grass as usize], false);
        }
        if s.holds(Truth::Yields(Tool::Hand, Thing::Clay)) {
            // Кто знает, какая глина крепче, берёт потемнее, если это не слишком далеко.
            let near = around[Thing::Clay as usize];
            let picky = s.holds(Truth::DenseClay) && need(CLAY) > 0.0;
            let best = if picky { self.darker_soil(i, Thing::Clay, None) } else { None };
            let best = best.filter(|b| near.is_none_or(|n| b.0 <= n.0 + 8));
            push(CLAY, best.or(near), false);
        }
        if s.holds(Truth::Yields(Tool::Hand, Thing::Turf)) {
            push(Item::Cube(Matter::Turf), around[Thing::Turf as usize], false);
        }
        let rock = around[Thing::Rock as usize].is_some();
        if s.holds(Truth::Yields(Tool::Flake, Thing::Bamboo)) && self.can_arm(s, Tool::Flake, rock) {
            push(Item::Cane, around[Thing::Bamboo as usize], true);
        }
        if need(Item::Pelt) > 0.0 {
            let dist = self.reachable(s.pos, s.torch > 0 || s.heedless());
            let pelts = dist.iter().filter(|&(&h, _)| self.yields(h, Item::Pelt) && !self.claimed(i, h));
            push(Item::Pelt, pelts.map(|(&h, &d)| (d, h.q, h.r)).min(), true);
        }
    }

    /// Палки, брёвна и поленья: что из этого по силам, зависит от знаний, инструмента и рук.
    fn weigh_wood(
        &self,
        i: usize,
        safe: bool,
        around: &[Option<(u32, i32, i32)>; Thing::COUNT],
        options: &mut Vec<(Goal, f32)>,
    ) {
        let s = &self.settlers[i];
        let knows = |tool, thing| s.holds(Truth::Yields(tool, thing));
        let burns = s.holds(Truth::Burns(Fuel::Wood));
        let others = self.others_after(i, |g| {
            matches!(g, Goal::Gather(Item::Wood(_), _) | Goal::Fell(_) | Goal::Explore(Quest::Wood, _))
        });
        let share = 1.0 / (1.0 + 0.4 * others);
        // Пока не знают, что дерево горит, оно годится лишь на поделки.
        let fuel = if burns { self.fuel_need() * share } else { 0.0 };
        let sticks = (self.stick_need() * share).max(0.85 * fuel);
        let boards = self.board_need() * share;
        let rock = safe && around[Thing::Rock as usize].is_some();
        let axe = self.can_arm(s, Tool::Axe, rock);
        let splitter = self.splitter(s, safe, rock).is_some();

        let mut nearby = false;
        let mut push = |able: bool, need: f32, thing: Thing, goal: fn(Hex) -> Goal| {
            let Some((d, q, r)) = around[thing as usize].filter(|_| able && need > 0.0) else {
                return;
            };
            nearby = true;
            let mut score = self.worth_the_walk(s, safe, need, d, true);
            if !safe && need > 0.15 {
                // Раз уж пришли, берут, что нашли.
                score = score.max(if need > 0.5 { 0.8 } else { 0.65 });
            }
            if burns && self.fire_is_dying() {
                score = score.max(1.7 - d as f32 * 0.01);
            }
            if score > 0.0 {
                options.push((goal(Hex::new(q, r)), score));
            }
        };
        let room = |cut| s.room(Item::Wood(cut)) > 0;
        push(knows(Tool::Hand, Thing::Tree) && room(Cut::Stick), sticks, Thing::Tree, |h| {
            Goal::Gather(Item::Wood(Cut::Stick), h)
        });
        // Целое бревно выгоднее, но с факелом его не поднять: тогда колют на месте.
        push(knows(Tool::Hand, Thing::Log) && room(Cut::Log), 1.1 * fuel, Thing::Log, |h| {
            Goal::Gather(Item::Wood(Cut::Log), h)
        });
        let split = if s.torch > 0 { fuel.max(boards) * 1.1 } else { boards };
        push(splitter && room(Cut::Billet), split, Thing::Log, |h| Goal::Gather(Item::Wood(Cut::Billet), h));
        let fell = knows(Tool::Axe, Thing::Trunk) && axe && s.carry.is_none();
        push(fell, fuel.max(boards) * 1.05, Thing::Trunk, Goal::Fell);
        // Кто знает, что тень прячется в тени дерева, расчищает опушку у дома, даже когда дров хватает.
        if fell && s.holds(Truth::Lurker) && !self.is_high() {
            let bare = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Tree && t.crop.is_none());
            let r = CLEAR_RANGE as i32;
            let near = (-r..=r).flat_map(|q| (-r..=r).map(move |r| Hex::new(self.yard.pos.q + q, self.yard.pos.r + r)));
            let near = near.filter(|h| h.distance(self.yard.pos) <= CLEAR_RANGE);
            let cover = near.filter(|h| bare(h) && self.lurkable(*h));
            let cover = cover.filter(|&h| !self.claimed(i, h)).min_by_key(|&h| (h.distance(s.pos), h.q, h.r));
            options.extend(cover.map(|h| (Goal::Fell(h), CLEAR_WEIGHT)));
        }

        // Горючая руда жарче дров, но сперва надо узнать, какая горит.
        let held = s.ore.map(|o| s.knows_burning(o));
        let coal = || {
            let dug = knows(Tool::Stone, Thing::Vein) && self.can_arm(s, Tool::Stone, true) && held.is_none();
            held == Some(true) || (dug && self.nearest_lode(s, s.pos, true).is_some())
        };
        let low = 1.0 - self.fire().fuel / self.fire().capacity();
        let wants = s.assays.iter().any(|a| s.knows_burning(a.ore)) && safe && s.carry.is_none();
        if wants && low > 0.35 && coal() {
            let begun = if s.goal == Goal::Stoke { 0.1 } else { 0.0 };
            options.push((Goal::Stoke, 0.75 * low.max(fuel) + begun));
        }

        if burns || knows(Tool::Hand, Thing::Tree) {
            let dire = burns && self.firewood() == 0.0;
            let desperate = dire && self.fire().fuel < 18.0;
            self.weigh_trip(i, safe, Quest::Wood, fuel.max(sticks), nearby, (dire, desperate), options);
        }
    }

    /// Достанет ли человек такой инструмент: он уже за поясом или его есть из чего сделать.
    pub(crate) fn can_arm(&self, s: &Settler, tool: Tool, rock: bool) -> bool {
        let knows = |tool, thing| s.holds(Truth::Yields(tool, thing));
        // Клин без камня не вогнать.
        if tool == Tool::Wedge && !self.can_arm(s, Tool::Stone, rock) {
            return false;
        }
        s.wields(tool)
            || match tool {
                Tool::Hand => true,
                Tool::Stick => self.stock(Item::Wood(Cut::Stick)) > 0,
                Tool::Stone => rock && knows(Tool::Hand, Thing::Rock),
                Tool::Flake => rock && knows(Tool::Stone, Thing::Rock) && self.can_arm(s, Tool::Stone, rock),
                Tool::Axe => s.holds(Truth::Axe) && self.makes(s, Craft::Binding) && self.has_parts(s, rock),
                Tool::Adze => s.holds(Truth::Adze) && self.can_blade(s, rock) && self.can_haft(s, rock),
                Tool::Wedge => s.holds(Truth::Wedge) && self.makes(s, Craft::Wedging) && self.can_whittle(s, rock),
            }
    }

    /// Есть ли из чего и чем выстрогать клин.
    pub(crate) fn can_whittle(&self, s: &Settler, rock: bool) -> bool {
        self.can_arm(s, Tool::Flake, rock) && self.can_arm(s, Tool::Stick, rock)
    }

    /// Чем этот человек расколет бревно: сперва тем, что за поясом, а новое делают только дома.
    pub(crate) fn splitter(&self, s: &Settler, safe: bool, rock: bool) -> Option<Tool> {
        let able = |t: &Tool| s.holds(Truth::Yields(*t, Thing::Log)) && self.can_arm(s, *t, rock);
        let ours = [Tool::Axe, Tool::Wedge].into_iter().filter(able);
        ours.clone().find(|&t| s.wields(t)).or_else(|| ours.clone().find(|&t| safe || t == Tool::Axe))
    }

    /// Есть ли из чего связать топор.
    pub(crate) fn has_parts(&self, s: &Settler, rock: bool) -> bool {
        self.can_arm(s, Tool::Flake, rock) && self.can_haft(s, rock)
    }

    /// Есть ли палка и верёвка или хотя бы волокно на неё.
    pub(crate) fn can_haft(&self, s: &Settler, rock: bool) -> bool {
        let twist = s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.stock(Item::Fiber) >= ROPE_FIBER;
        self.can_arm(s, Tool::Stick, rock) && (s.has_rope || twist)
    }

    /// Есть ли лезвие или из чего его выковать.
    fn can_blade(&self, s: &Settler, rock: bool) -> bool {
        let vein = || s.holds(Truth::Yields(Tool::Stone, Thing::Vein)) && self.nearest_lode(s, s.pos, false).is_some();
        s.blade.is_some()
            || (s.holds(Truth::Blade)
                && self.makes(s, Craft::Smithing)
                && self.can_arm(s, Tool::Stone, rock)
                && (s.ore.is_some_and(|o| !s.knows_burning(o) && !s.knows_soft(o) && self.hot_enough(s, o)) || vein()))
    }

    /// Ближний голый ствол, с которого ещё не сняли кору.
    pub(crate) fn nearest_bark(&self, i: usize) -> Option<(u32, i32, i32)> {
        let s = &self.settlers[i];
        let barked = |h: &Hex| self.tiles.get(h).is_some_and(|t| !t.bare && Thing::at(t) == Some(Thing::Trunk));
        let near = self.reachable(s.pos, s.torch > 0 || s.heedless()).into_iter();
        near.filter(|(h, _)| barked(h) && !self.claimed(i, *h)).map(|(h, d)| (d, h.q, h.r)).min()
    }

    /// Кора под знаки и верёвка себе за пояс.
    fn weigh_crafts(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if s.goal == Goal::Twist {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() {
            return;
        }
        let beds = self.kin().any(|o| self.lacks_at_home(o.id) == Some(Piece::Bed));
        let spare = ROPE_FIBER + if beds { BED_FIBER } else { 0 };
        let twists = !s.has_rope && s.holds(Truth::Yields(Tool::Hand, Thing::Fiber));
        if twists && self.stock(Item::Fiber) >= spare && !self.awaits_fiber(s) {
            options.push((Goal::Twist, 0.28));
        }
        // Мастер вяжет и для тех, кто не умеет.
        let rock = self.nearest_rock(s.pos).is_some();
        if s.has_axe && s.master_of(Craft::Binding) && self.axeless(s.id).is_some() && self.has_parts(s, rock) {
            options.push((Goal::Bind, if s.goal == Goal::Bind { 0.5 } else { 0.34 }));
        }
        let gift = s.has_wedge && s.master_of(Craft::Wedging) && self.wedgeless(s.id).is_some();
        if gift && self.can_whittle(s, rock) {
            options.push((Goal::Whittle, if s.goal == Goal::Whittle { 0.48 } else { 0.32 }));
        }
        let bark = Item::Wood(Cut::Bark);
        let signs = self.stock(bark) == 0 && (self.note_from(s).is_some() || self.wants_lid(s));
        let wanted = !self.is_high() && (signs || (self.spare_bark() == 0 && self.wants_supple(s)));
        let others = self.others_after(i, |g| matches!(g, Goal::Gather(Item::Wood(Cut::Bark), _))) > 0.0;
        let able = s.holds(Truth::Yields(Tool::Flake, Thing::Trunk));
        if wanted
            && !others
            && able
            && self.can_arm(s, Tool::Flake, rock)
            && let Some((d, q, r)) = self.nearest_bark(i)
        {
            // За корой под знак идут так же охотно, как и вырезают его.
            let urge = if signs { self.urge_for_bark(s) } else { 0.0 };
            options.push((Goal::Gather(bark, Hex::new(q, r)), urge.max(0.36) - 0.01 * d as f32));
        } else if !wanted
            && !others
            && able
            && !self.is_high()
            && self.stock(bark) < self.bark_to_keep(s)
            && s.has_flake
            && let Some((d, q, r)) = self.nearest_bark(i)
            && d <= BARK_NEAR
        {
            // Впрок ходят недалеко и со своим сколом, а оказавшись у самого ствола, снимают кору заодно.
            let passing = if d <= 2 { 0.12 } else { 0.0 };
            options.push((Goal::Gather(bark, Hex::new(q, r)), 0.42 + passing - 0.01 * d as f32));
        }
    }

    /// Сколько ещё людей заняты тем же.
    pub(crate) fn others_after(&self, i: usize, same: impl Fn(Goal) -> bool) -> f32 {
        let hearth = self.settlers[i].hearth;
        let near = |(j, o): &(usize, &Settler)| *j != i && o.hearth == hearth && same(o.goal);
        self.settlers.iter().enumerate().filter(near).count() as f32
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

    /// Что делать, когда костёр погас: нести в него дрова, а у кого нет огня, держаться того, у кого он есть.
    /// Человек с факелом дальше решает сам, но возвращаться ему уже некуда.
    fn save_fire(&self, s: &Settler) -> Option<Goal> {
        let wood = |(item, _): (Item, u32)| matches!(item, Item::Wood(_));
        if s.holds(Truth::Burns(Fuel::Wood)) && (s.carry.is_some_and(wood) || self.firewood() > 0.0) {
            return Some(Goal::Tend(self.yard.pos));
        }
        if s.torch > 0 || s.smoulder.is_some_and(|m| m.1 > self.tick) {
            return None;
        }
        let bearer = self.settlers.iter().filter(|o| o.id != s.id && o.torch > 0 && o.pos.distance(s.pos) <= 3);
        if let Some(o) = bearer.min_by_key(|o| o.pos.distance(s.pos)) {
            return Some(Goal::Escort(o.id));
        }
        // Огня нет ни у кого: остаётся на ощупь добежать до ближнего дерева и назад.
        let left = FEAR_MAX.saturating_sub(s.fear) / STEP_TICKS as u32;
        let able = s.holds(Truth::Yields(Tool::Hand, Thing::Tree)) && s.holds(Truth::Burns(Fuel::Wood));
        let trees = self.tiles.iter().filter(|(_, t)| able && t.terrain == Terrain::Tree && t.sticks > 0);
        let (way, q, r) = trees.map(|(h, _)| (h.distance(s.pos) + h.distance(self.yard.pos), h.q, h.r)).min()?;
        (way + 6 < left || s.goal == Goal::Gather(Item::Wood(Cut::Stick), Hex::new(q, r)))
            .then(|| Goal::Gather(Item::Wood(Cut::Stick), Hex::new(q, r)))
    }

    /// Хватит ли огня в руке дойти, сорвать и вернуться. Иначе развернёшься над самой находкой.
    pub(crate) fn light_lasts(&self, s: &Settler, hex: Hex, steps: u32) -> bool {
        let there = steps * STEP_TICKS as u32 + PICK_TICKS;
        s.heedless() || self.is_safe(hex) || s.torch >= there + self.way_back(hex)
    }

    /// Голодному не до хвороста, болтовни и проб. Другое дело, если вот-вот погаснет костёр.
    fn put_food_first(&self, i: usize, options: &mut [(Goal, f32)]) {
        if !self.starving(&self.settlers[i]) || self.fire().fuel < 8.0 {
            return;
        }
        for (goal, score) in options {
            let vital = match goal {
                Goal::Gather(item, _) => matches!(item, Item::Fruit(_)),
                Goal::Explore(quest, _) => *quest == Quest::Food,
                Goal::Fell(_) | Goal::Refuel(_) | Goal::Tend(_) | Goal::Talk(..) | Goal::Bury(..) | Goal::Sleep => {
                    false
                }
                goal => !goal.experiment(),
            };
            if !vital {
                *score *= 0.4;
            }
        }
    }

    /// Собирать и искать плоды: каждый судит о них по тому, что пробовал сам.
    fn weigh_fruit(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let want = self.folk() as f32 * 4.0;
        let meals = self.meals_for(s);
        let others =
            self.others_after(i, |g| matches!(g, Goal::Gather(Item::Fruit(_), _) | Goal::Explore(Quest::Food, _)));
        let stored = meals + self.potfuls(s);
        let mut need = (1.0 - stored / want).max(0.0) / (1.0 + 0.4 * others);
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
            if promise <= 0.0 || !self.light_lasts(s, hex, steps) {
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
                } else if big
                    && s.carry.is_none()
                    && !self.is_safe(hex)
                    && steps <= 3
                    && (friend || self.glows_home(s, hex))
                {
                    (Goal::Gather(item, hex), 1.6)
                } else if big && s.carry.is_none() && !self.is_safe(hex) && crop.place != Grows::Under {
                    let calm = self.sea.tide == Tide::Calm && s.torch > 350;
                    // Пока огонь в опасности, не до пиров.
                    let wood = self.firewood() > 0.0;
                    if !calm || !wood || !someone_home || steps > 8 {
                        continue;
                    }
                    (Goal::Beckon(hex), 0.75)
                } else {
                    continue;
                };
                // Находка, которую одному не унести, голодного не накормит.
                nearby |= matches!(option.0, Goal::Gather(..)) || !self.starving(s);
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
        let desperate = desperate && (s.fatigue < 90.0 || self.starving(s));
        let rested = s.health > 60.0 && s.chill < 40.0 && s.hunger < 60.0 && s.fatigue < 65.0;
        // Кто не знает про тьму, уходит и без огня.
        let torch = s.torch > 0 || self.fire().fuel > TORCH_MIN_FUEL;
        let ready = s.heedless() || (torch && s.knows_torch());
        // В прилив выходят, только когда иначе не дожить до отлива.
        // А приметам верят не все: они ведь врут.
        let heed = match self.sea.tide {
            Tide::Calm => true,
            Tide::Omen => s.cares(Value::Daring) > s.cares(Value::Safety) && !s.abides(Deed::Reckless),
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
        // Зверёк спрятался: с дорогой подождут, если дело терпит.
        if safe && !desperate && self.forewarned(s) {
            score *= 0.35;
        }
        if s.goal.same_kind(Goal::Explore(quest, goal)) && (s.torch > 0 || s.heedless()) {
            // С зажжённым факелом на полпути не передумывают.
            score = score.max(0.6);
        }
        if quest == Quest::Wood && self.fire_is_dying() && s.knows_torch() && s.fatigue < 90.0 {
            // Погаснет костёр — погибнут все.
            score = score.max(1.3);
        }
        options.push((Goal::Explore(quest, goal), score));
    }

    fn weigh_lights(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let has = |item| self.stock(item) + s.carried(item) > 0;
        let holds = |fits: fn(Item) -> bool| s.carry.is_none_or(|c| fits(c.0));
        // В прилив дорогу к дальней лампе может отрезать тьмой.
        let mut known = None;
        let own = self.yard.pos;
        let mut near = |hex: Hex| {
            let dist = known.get_or_insert_with(|| self.reachable(s.pos, s.torch > 0 || s.heedless()));
            hex == own || hex.neighbors().iter().any(|n| dist.contains_key(n))
        };
        // Чужой костёр кормят те, кто у него живёт.
        for lamp in self.lamps.iter().filter(|l| !l.fire || l.pos == own) {
            let empty = 1.0 - lamp.fuel / lamp.capacity();
            let able = match lamp.oil {
                true => holds(|i| i == Item::Oil) && has(Item::Oil),
                false => lamp.fire && holds(|i| matches!(i, Item::Wood(_))) && self.fuel_for(s, 5.0).is_some(),
            };
            // Кто понял, что брошенное кормит тьму, не ждёт, пока дальняя лампа догорит.
            let wary = !lamp.fire && s.holds(Truth::DarkFeeds);
            let low = if wary { 0.15 } else { 0.3 };
            // Отданную лампу понявший не заправляет: масло нужнее там, где больше дела.
            let given = wary && self.forsaken.contains(&lamp.pos);
            if able
                && !given
                && empty > low
                && s.holds(Truth::Burns(Fuel::Wood))
                && !self.claimed(i, lamp.pos)
                && near(lamp.pos)
            {
                // Погаснет костёр — погибнут все.
                let weight = match lamp.fire {
                    true => 1.7,
                    _ if wary => 1.3,
                    _ => 1.0,
                };
                let goal = if lamp.fire { Goal::Tend(lamp.pos) } else { Goal::Refuel(lamp.pos) };
                options.push((goal, empty * weight));
            }
        }
        let light = s.holds(Truth::FireParts) && s.holds(Truth::Burns(Fuel::Wood));
        let lamp = self.lamp_to_place(s) && holds(|i| i == Item::Lamp);
        // Пока масла не хватает и на стоящие, новых не ставят.
        if lamp
            && self.lamp_to_spare(s)
            && light
            && !self.sites.iter().any(|&h| self.agreed(h))
            && self.forsaken.is_empty()
        {
            let spot = if let Goal::Build(hex) = s.goal { Some(hex) } else { self.lamp_spot(s) };
            options.extend(spot.filter(|&h| !self.claimed(i, h)).map(|h| (Goal::Build(h), 0.45)));
        }
        let stake = has(Item::Wood(Cut::Stick)) && holds(|i| i == Item::Wood(Cut::Stick));
        if (lamp || stake) && light {
            for &site in self.sites.iter().filter(|&&h| !self.claimed(i, h) && self.wills(s, h)) {
                if !near(site) {
                    continue;
                }
                options.push((Goal::Build(site), 0.6));
            }
        }
    }

    fn weigh_cooking(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.crock().is_none() {
            return;
        }
        let busy = self.settlers.iter().any(|o| o.id != s.id && o.goal == Goal::Cook);
        let filled = self.yard.pot.is_some() || self.pot_choice(s).is_some();
        let cooking = s.goal == Goal::Cook;
        if !busy && s.holds(Truth::Burns(Fuel::Wood)) && (cooking || (filled && self.firewood() > 0.0)) {
            let want = self.folk() as f32 * 1.5;
            let stews = Item::foods().filter(|i| matches!(i, Item::Stew(_)) && self.would_eat(s, *i));
            let lack = 1.0 - stews.map(|i| self.stock(i)).sum::<u32>() as f32 / want;
            // Когда сырым есть нечего, котёл важнее прочих дел.
            let pinch = if self.meals_for(s) == 0.0 { s.hunger / 100.0 } else { 0.0 };
            options.push((Goal::Cook, 0.5 * lack.max(0.0) + pinch));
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
        if let Goal::Refit(..) = s.goal {
            return options.push((s.goal, 0.6));
        }
        // Кто умеет вязать бамбук, тот долго на земле не лежит, а потом делает и другим.
        if let Some(hex) = self.lowly(s).filter(|_| s.carry.is_none() && self.can_lash(s, Piece::Bed)) {
            let own = self.owned(s.id, Piece::Bed).is_some_and(|b| b.pos == hex);
            let busy = self.others_after(i, |g| matches!(g, Goal::Refit(_, h, _) if h == hex)) > 0.0;
            if !busy {
                options.push((Goal::Refit(Piece::Bed, hex, Make::Cane), if own { 0.46 } else { 0.35 }));
            }
        }
        let Some(piece) = self.lacks_at_home(s.id) else {
            // Всё есть, но не из досок: у кого есть тесло, тот берётся перебирать.
            let joiner = s.holds(Truth::Yields(Tool::Adze, Thing::Billet));
            if let Some((piece, hex)) = self.rough().filter(|_| joiner && s.carry.is_none()) {
                let n = piece.cost(Make::Plank).1;
                let wood = self.stock(Item::Wood(Cut::Billet)) >= n && self.can_arm(s, Tool::Adze, true);
                let busy =
                    self.settlers.iter().any(|o| o.id != s.id && matches!(o.goal, Goal::Refit(p, ..) if p == piece));
                if !busy && (wood || self.stock(Item::Wood(Cut::Plank)) >= n) {
                    options.push((Goal::Refit(piece, hex, Make::Plank), 0.36));
                }
            }
            return;
        };
        // Стол один на всех, и делает его кто-то один.
        let shared = |o: &Settler| matches!(o.goal, Goal::Furnish(Piece::Table, _));
        if piece == Piece::Table && self.kin().any(shared) {
            return;
        }
        if let Some(hex) = self.spot_for(s, piece).filter(|_| self.can_furnish(s, piece)) {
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
                            || self.assay_for(s, o).is_some()
                            || self.trifle_for(s, o).is_some()
                            || self.cure_for(s, o).is_some()
                            || self.artisan_for(s, o).is_some()
                    }
                    Some(Lore::Ask) => self.puzzled(s),
                    None => true,
                };
                apt && (!talk.loud || quiet)
                    && !(talk.teasing && s.abides(Deed::Tease))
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
        let gathered = self.tick < self.yard.table_until && seated;
        let table_talk = if gathered { 0.3 * (s.loneliness / 50.0).min(1.0) } else { 0.0 };
        options.push((Goal::Talk(talk as u8, o.id), longing * eager + pity + table_talk + news));
    }

    /// Станет ли человек шуметь: кто ценит покой, бережёт чужой сон, а кто обещал — держит слово.
    pub(crate) fn would_disturb(&self, s: &Settler) -> bool {
        self.minded_by(s, |_| true)
    }

    /// То же, но только из-за тех, кто не спит.
    pub(crate) fn would_disturb_waking(&self, s: &Settler) -> bool {
        self.minded_by(s, |o| !o.asleep())
    }

    fn minded_by(&self, s: &Settler, who: impl Fn(&Settler) -> bool) -> bool {
        self.settlers.iter().filter(|o| o.id != s.id && o.pos.distance(s.pos) <= 6 && who(o)).any(|o| {
            let deed = if o.asleep() { Deed::Noise } else { Deed::Song };
            let mindful = s.holds(Truth::NoiseWakes) && s.cares(Value::Quiet) > 0.5;
            // Уговор о тишине бережёт тех, кому она дорога, а у остальных гремят спокойно.
            let pact = s.abides(deed) && (o.asleep() || o.hates_din());
            s.promises.contains(&(o.id, deed)) || pact || (o.asleep() && mindful)
        })
    }

    /// Прихоть: случайна, но держится какое-то время.
    pub(crate) fn whim(&self, s: &Settler, salt: u64, choices: usize) -> usize {
        (noise::hash(self.seed ^ salt, s.id as i64, self.hour(), 0) % choices as u64) as usize
    }

    fn hour(&self) -> i64 {
        (self.tick / 100) as i64
    }

    /// Подбросить нечего, а костёр слабеет: всё остальное подождёт.
    pub(crate) fn fire_is_dying(&self) -> bool {
        self.firewood() == 0.0 && self.fire().fuel < 18.0
    }

    /// Насколько мало дров, если мерить огнём, а не штуками.
    pub(crate) fn fuel_need(&self) -> f32 {
        (1.0 - self.firewood() / 23.0).max(0.0)
    }

    /// Палки нужны на факелы.
    fn stick_need(&self) -> f32 {
        let want = 8.0 + self.sites.iter().filter(|&&h| self.agreed(h)).count() as f32;
        0.8 * (1.0 - self.stock(Item::Wood(Cut::Stick)) as f32 / want).max(0.0)
    }

    /// Сколько досок не хватает дому и сколько есть, считая нетёсаные поленья.
    fn boards(&self) -> (u32, u32) {
        // Доски нужны, только когда есть чем их тесать.
        let adze = self.settlers.iter().any(|s| s.adze.is_some());
        let missing = self.rough().map(|r| r.0).filter(|_| adze);
        let ready = self.stock(Item::Wood(Cut::Billet)).max(self.stock(Item::Wood(Cut::Plank)));
        (missing.map_or(0, |p| p.cost(Make::Plank).1), ready)
    }

    /// Не хватает ли поленьев на доски для стола и лавок.
    fn board_need(&self) -> f32 {
        let (missing, ready) = self.boards();
        if ready < missing { 0.45 } else { 0.0 }
    }

    /// Бамбук нужен на мебель, на плетень и на мост через исхоженный брод, а пока никто не знает,
    /// на что он годен, — на пробу.
    fn cane_need(&self) -> f32 {
        let wise = self.settlers.iter().any(|s| self.lashes(s));
        let rough = |f: &crate::Furniture| f.piece == Piece::Bed && f.make == Make::Grass;
        let bare = self.kin().any(|s| self.lacks_at_home(s.id).is_some());
        let want = match () {
            _ if !wise => 4.0,
            _ if bare || self.furniture.iter().any(|f| rough(f) && self.in_yard(f.pos)) => 12.0,
            // И на брагу пригодится.
            _ if self.settlers.iter().any(|s| s.holds(Truth::Foams)) => 4.0,
            _ => 0.0,
        };
        let want = if wise && self.wants_bridge() { want + Deck::Cane.cost().1 as f32 } else { want };
        let want = want + self.fence_need();
        if want == 0.0 {
            return 0.0;
        }
        0.45 * (1.0 - self.stock(Item::Cane) as f32 / want).max(0.0)
    }

    /// Насколько поселению не хватает ресурса, 0..1.
    fn need(&self, item: Item) -> f32 {
        let lack = |have: u32, want: f32| (1.0 - have as f32 / want).max(0.0);
        // Материал нужен, только если кому-то есть что из него сшить.
        let bare = |item: Item| {
            let lacks = |s: &Settler| Wear::ALL.iter().any(|w| w.cost().0 == item && s.wears(*w).is_none());
            self.kin().any(lacks)
        };
        let lacks = |piece| self.kin().any(|s| self.lacks_at_home(s.id) == Some(piece));
        let twister = |s: &Settler| !s.has_rope && s.holds(Truth::Yields(Tool::Hand, Thing::Fiber));
        let ropeless = self.kin().any(twister);
        match item {
            Item::Fiber if lacks(Piece::Bed) => 0.5 * lack(self.stock(item), 8.0),
            Item::Fiber if bare(item) || ropeless => 0.4 * lack(self.stock(item), 6.0),
            Item::Cane => self.cane_need(),
            Item::Cube(Matter::Clay) => self.clay_need(),
            // Не видно глины — копают глубже: под травой она бывает почти всегда.
            Item::Cube(Matter::Turf) if self.stock(item) < 4 * LAYER => self.turf_need().max(0.7 * self.clay_need()),
            Item::Pelt if bare(item) => 0.8 * lack(self.stock(item), 8.0),
            Item::Pelt if self.wants_hide() => 0.4,
            _ => 0.0,
        }
    }

    pub(crate) fn yields(&self, hex: Hex, item: Item) -> bool {
        self.tiles.get(&hex).is_some_and(|t| match item {
            Item::Fruit(f) => t.harvest().is_some_and(|c| c.kind == f.kind && c.left[f.size as usize] > 0),
            Item::Pelt => t.pelts > 0 && t.terrain.passable(),
            _ => false,
        })
    }

    pub(crate) fn claimed(&self, i: usize, hex: Hex) -> bool {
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
