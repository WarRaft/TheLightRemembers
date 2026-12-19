//! Как поселенец выбирает цель.
//!
//! Каждая доступная цель получает оценку полезности, побеждает лучшая,
//! к которой удалось построить план.
//! Приказов нет: поселение держится на том, что общие нехватки (дрова, еда,
//! гаснущий свет) видны каждому и превращаются в личные оценки.

use std::collections::VecDeque;

use crate::settler::{CARRY_LIMIT, Side};
use crate::world::{LAMP_COST, POT_SIZE, STEP_TICKS, TORCH_MIN_FUEL};
use crate::{Action, Goal, Hex, Item, Slots, Terrain, World, noise};

/// Во сколько раз новое дело должно быть важнее, чтобы бросить текущее.
const STUBBORNNESS: f32 = 1.25;
const EXPLORE_DISTANCE: f32 = 45.0;

impl World {
    pub(crate) fn decide(&mut self, i: usize) {
        let mut options = self.weigh(i);
        let current = self.settlers[i].goal;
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
            .find_map(|(at, &(goal, _))| Some((at, goal, self.fits_aside(i, goal)?)));
        if let Some((at, goal, action)) = aside {
            options.remove(at);
            self.settlers[i].side = Some(Side { goal, action, work: 0 });
        }
        // Недостижимое отпадает; у `Idle` план есть всегда.
        while !options[0].0.same_kind(current) {
            let best = options[0].0;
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
        let name = s.name;
        if let Goal::Explore(item, _) = goal
            && self.is_safe(self.settlers[i].pos)
        {
            let what = if item == Item::Wood { "за дровами" } else { "за едой" };
            self.log(format!("{name}: во тьму {what}"));
        }
    }

    /// Всё, что поселенец мог бы делать, с оценками. Список никогда не пуст.
    fn weigh(&self, i: usize) -> Vec<(Goal, f32)> {
        let s = &self.settlers[i];
        let safe = self.is_safe(s.pos);
        if !safe && s.torch == 0 {
            return vec![(Goal::Flee, 10.0)];
        }

        let mut options = vec![(Goal::Idle, 0.05)];
        let hunger = s.hunger / 100.0;
        let fatigue = s.fatigue / 100.0;

        if hunger > 0.35 && s.side.is_none() && self.food_for(s).is_some() {
            options.push((Goal::Eat, hunger.powf(1.5) * 1.6));
        }
        let sleeping = s.goal == Goal::Sleep;
        if safe && (sleeping || fatigue > 0.5) {
            // Начав спать, досыпает, а не вскакивает на полпути.
            let depth = if sleeping { fatigue.max(0.7) } else { fatigue };
            options.push((Goal::Sleep, depth.powf(2.0) * 1.2));
        }

        // Хватит ли факела на дорогу домой, с запасом на обходы.
        let way_home = s.pos.distance(Hex::ORIGIN) * STEP_TICKS as u32;
        let must_turn_back = !safe && s.torch < way_home * 8 / 5 + 80;
        if must_turn_back {
            options.push((Goal::Return, 5.0));
            return options;
        }
        if let Some((_, amount)) = s.carry {
            let full = amount >= CARRY_LIMIT;
            options.push((Goal::Return, if full { 0.95 } else { 0.5 }));
        } else if s.torch > 0 {
            options.push((Goal::Return, if safe { 0.06 } else { 0.1 }));
        }

        self.weigh_gathering(i, safe, &mut options);
        if safe {
            self.weigh_lights(i, &mut options);
            self.weigh_cooking(i, &mut options);
        }
        options
    }

    fn weigh_gathering(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let dist = self.reachable(s.pos, s.torch > 0);
        for item in [Item::Wood, Item::Berries] {
            // В руках одно — за другим не тянемся.
            if s.carry.is_some_and(|(k, n)| k != item || n >= CARRY_LIMIT) {
                continue;
            }
            let others = self
                .settlers
                .iter()
                .enumerate()
                .filter(|&(j, o)| {
                    j != i && matches!(o.goal, Goal::Gather(k, _) | Goal::Explore(k, _) if k == item)
                })
                .count() as f32;
            let mut need = self.need(item) / (1.0 + 0.4 * others);
            if item == Item::Berries && self.meals() == 0 {
                need = need.max(s.hunger / 100.0 * 1.5);
            }

            let nearest = dist
                .iter()
                .filter(|&(&h, _)| self.yields(h, item) && !self.claimed(i, h))
                .map(|(&h, &d)| (d, h.q, h.r))
                .min();
            if let Some((d, q, r)) = nearest {
                let mut score = need - d as f32 * 0.01;
                if !safe {
                    // Во тьму ходят не ради одной ветки.
                    score = score.max(0.6);
                } else if s.carry.is_some() && d <= 6 {
                    score = score.max(0.55);
                }
                options.push((Goal::Gather(item, Hex::new(q, r)), score));
            }

            let rested = s.hunger < 60.0 && s.fatigue < 65.0;
            let desperate = item == Item::Berries && self.meals() == 0 && s.fatigue < 90.0;
            let torch = s.torch > 0 || self.lamps[0].fuel > TORCH_MIN_FUEL;
            let can_leave = torch && (!safe || rested || desperate);
            if can_leave && s.carry.is_none() && need > 0.15 {
                // Если рядом есть что собирать, тьма подождёт.
                let patience = if nearest.is_some() { 0.45 } else { 0.9 };
                let goal = self.explore_goal(i);
                options.push((Goal::Explore(item, goal), need * patience * s.bravery));
            }
        }
    }

    fn weigh_lights(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let wood = self.stock(Item::Wood) + s.carried(Item::Wood);
        if s.carry.is_some_and(|c| c.0 != Item::Wood) || wood == 0 {
            return;
        }
        for lamp in &self.lamps {
            let empty = 1.0 - lamp.fuel / lamp.capacity();
            if empty > 0.3 && !self.claimed(i, lamp.pos) {
                // Погаснет костёр — погибнут все.
                let weight = if lamp.pos == Hex::ORIGIN { 1.7 } else { 1.0 };
                options.push((Goal::Refuel(lamp.pos), empty * weight));
            }
        }
        if wood >= LAMP_COST {
            for &site in self.sites.iter().filter(|&&h| !self.claimed(i, h)) {
                options.push((Goal::Build(site), 0.6));
            }
        }
    }

    fn weigh_cooking(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let busy = self.settlers.iter().enumerate().any(|(j, o)| j != i && o.goal == Goal::Cook);
        let berries = self.pot || self.stock(Item::Berries) >= POT_SIZE;
        let cooking = self.settlers[i].goal == Goal::Cook;
        if !busy && (cooking || (berries && self.stock(Item::Wood) > 0)) {
            let want = self.settlers.len() as f32 * 1.5;
            let lack = 1.0 - self.stock(Item::Stew) as f32 / want;
            options.push((Goal::Cook, 0.5 * lack.max(0.0)));
        }
    }

    /// Сколько порций любой еды в запасе.
    fn meals(&self) -> u32 {
        self.stock(Item::Berries) + self.stock(Item::Stew)
    }

    /// Насколько поселению не хватает ресурса, 0..1.
    fn need(&self, item: Item) -> f32 {
        let people = self.settlers.len() as f32;
        let (have, want) = match item {
            Item::Wood => (self.stock(Item::Wood), 15.0 + 10.0 * self.lamps.len() as f32),
            _ => (self.meals(), people * 4.0),
        };
        (1.0 - have as f32 / want).max(0.0)
    }

    pub(crate) fn yields(&self, hex: Hex, item: Item) -> bool {
        self.tiles.get(&hex).is_some_and(|t| match item {
            Item::Wood => t.terrain == Terrain::Tree,
            Item::Berries => t.terrain == Terrain::Bush && t.ripe(),
            Item::Stew => false,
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
