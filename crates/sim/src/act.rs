//! Исполнение действий: что каждый глагол делает с миром.

use crate::plan::Into;
use crate::settler::{CARRY_LIMIT, Side, TORCH_TICKS};
use crate::world::{LAMP_COST, Lamp, STEP_TICKS, STEW_PER_POT, TORCH_MIN_FUEL};
use crate::{Action, Goal, Hex, Item, Slots, Terrain, World, noise};

const CHOP_TICKS: u32 = 35;
const PICK_TICKS: u32 = 25;
const COOK_TICKS: u32 = 60;
const EAT_TICKS: u32 = 12;
const TREE_YIELD: u32 = 4;
const BUSH_YIELD: u32 = 4;

enum Progress {
    Going,
    Done,
    /// Мир оказался не таким, как думалось: план придётся строить заново.
    Failed,
}
use Progress::*;

/// Вкладывает тик труда; `true`, когда вложено достаточно.
fn labour(work: &mut u32, effort: u32) -> bool {
    *work += 1;
    *work >= effort
}

impl World {
    pub(crate) fn act(&mut self, i: usize) {
        self.act_aside(i);
        let Some(&action) = self.settlers[i].plan.front() else {
            if self.settlers[i].goal == Goal::Idle {
                self.wander(i);
            } else {
                self.rethink(i);
            }
            return;
        };
        let mut work = self.settlers[i].work;
        let progress = self.perform(i, action, &mut work);
        let s = &mut self.settlers[i];
        s.work = work;
        match progress {
            Going => {
                // Осталось лишь дожевать — незачем стоять, займёмся чем-то ещё.
                if s.plan.len() == 1 && s.side.is_none() && action.slots() == Slots::HEAD {
                    s.side = Some(Side { goal: s.goal, action, work });
                    self.rethink(i);
                }
            }
            Failed => self.rethink(i),
            Done => {
                s.plan.pop_front();
                s.work = 0;
                s.path.clear();
                if s.plan.is_empty() {
                    self.rethink(i);
                }
            }
        }
    }

    fn act_aside(&mut self, i: usize) {
        let Some(mut side) = self.settlers[i].active_side() else { return };
        let progress = self.perform(i, side.action, &mut side.work);
        self.settlers[i].side = matches!(progress, Going).then_some(side);
    }

    /// Бросить план; в следующий тик цель выбирается заново.
    fn rethink(&mut self, i: usize) {
        let s = &mut self.settlers[i];
        s.goal = Goal::Idle;
        s.plan.clear();
        s.work = 0;
        s.path.clear();
        s.options.clear();
    }

    fn perform(&mut self, i: usize, action: Action, work: &mut u32) -> Progress {
        match action {
            Action::Go { to, reach } => self.go(i, to, reach),
            Action::Take(item, n) => {
                if self.stock(item) < n {
                    return Failed;
                }
                *self.stock_mut(item) -= n;
                self.settlers[i].carry = Some((item, n));
                Done
            }
            Action::Put(item, n, into) => self.put(i, item, n, into),
            Action::Chop(hex) => {
                if !self.yields(hex, Item::Wood) {
                    return Failed;
                }
                if !labour(work, CHOP_TICKS) {
                    return Going;
                }
                self.harvest(i, hex, Item::Wood, TREE_YIELD)
            }
            Action::Pick(hex) => {
                if !self.yields(hex, Item::Berries) {
                    return Failed;
                }
                if !labour(work, PICK_TICKS) {
                    return Going;
                }
                self.harvest(i, hex, Item::Berries, BUSH_YIELD)
            }
            Action::Eat(item) => {
                let s = &mut self.settlers[i];
                if *work == 0 {
                    // Порция сразу отправляется в рот и освобождает руки.
                    let have = s.carried(item);
                    if have == 0 {
                        return Failed;
                    }
                    s.carry = (have > 1).then_some((item, have - 1));
                }
                if !labour(work, EAT_TICKS) {
                    return Going;
                }
                s.hunger = (s.hunger - item.nutrition().unwrap_or(0.0)).max(0.0);
                Done
            }
            Action::Sleep => {
                *work += 1;
                if self.settlers[i].fatigue > 2.0 { Going } else { Done }
            }
            Action::Cook => {
                if !self.pot || self.lamps[0].fuel == 0.0 {
                    return Failed;
                }
                if !labour(work, COOK_TICKS) {
                    return Going;
                }
                self.pot = false;
                *self.stock_mut(Item::Stew) += STEW_PER_POT;
                Done
            }
            Action::LightTorch => {
                // Факел зажигают от костра, отнимая у него немного огня.
                let fire = &mut self.lamps[0];
                if fire.fuel <= TORCH_MIN_FUEL {
                    return Failed;
                }
                fire.fuel -= 1.0;
                self.settlers[i].torch = TORCH_TICKS;
                Done
            }
            Action::DouseTorch => {
                self.settlers[i].torch = 0;
                Done
            }
            // Находку заметит само мышление и сменит цель; здесь только ходьба.
            Action::Search(_, to) => self.go(i, to, 1),
            Action::Build(hex) => {
                let wood = self.settlers[i].carried(Item::Wood);
                if !self.sites.contains(&hex) || wood < LAMP_COST {
                    return Failed;
                }
                let left = wood - LAMP_COST;
                self.settlers[i].carry = (left > 0).then_some((Item::Wood, left));
                self.sites.retain(|&h| h != hex);
                self.lamps.push(Lamp { pos: hex, fuel: LAMP_COST as f32 });
                let name = self.settlers[i].name;
                self.log(format!("{name}: новый фонарь горит"));
                Done
            }
        }
    }

    fn put(&mut self, i: usize, item: Item, n: u32, into: Into) -> Progress {
        let have = self.settlers[i].carried(item);
        // Часть ноши могли съесть по дороге; в запас годится и остаток.
        let n = if into == Into::Stock { n.min(have) } else { n };
        if have < n {
            return Failed;
        }
        match into {
            Into::Stock => *self.stock_mut(item) += n,
            Into::Pot if self.pot => return Failed,
            Into::Pot => self.pot = true,
            Into::Lamp(hex) => {
                let Some(lamp) = self.lamps.iter_mut().find(|l| l.pos == hex) else {
                    return Failed;
                };
                lamp.fuel = (lamp.fuel + n as f32).min(lamp.capacity());
            }
        }
        self.settlers[i].carry = (have > n).then_some((item, have - n));
        Done
    }

    fn harvest(&mut self, i: usize, hex: Hex, item: Item, amount: u32) -> Progress {
        let s = &mut self.settlers[i];
        s.carry = Some((item, (s.carried(item) + amount).min(CARRY_LIMIT)));
        if let Some(tile) = self.tiles.get_mut(&hex) {
            tile.growth = 0;
            if tile.terrain == Terrain::Tree {
                tile.terrain = Terrain::Grass;
            }
        }
        Done
    }

    fn go(&mut self, i: usize, goal: Hex, reach: u32) -> Progress {
        let pos = self.settlers[i].pos;
        if pos.distance(goal) <= reach {
            return Done;
        }
        if !(self.tick + i as u64).is_multiple_of(STEP_TICKS) {
            return Going;
        }
        let bold = self.settlers[i].torch > 0 || !self.is_safe(pos);
        let mut path = std::mem::take(&mut self.settlers[i].path);
        // Во тьме карта меняется на ходу, поэтому там путь ищется каждый шаг.
        if path.is_empty() || bold {
            match self.find_path(pos, goal, reach, bold) {
                Some(found) => path = found,
                None => return Failed,
            }
        }
        if let Some(next) = path.pop() {
            let lit = self.is_safe(next);
            // На ощупь можно и упереться: земля появляется, когда на неё ступают.
            if (bold || lit) && self.remember(next).passable() {
                self.settlers[i].pos = next;
                if let Some(tile) = self.tiles.get_mut(&next)
                    && tile.terrain == Terrain::Grass
                {
                    tile.growth = tile.growth.saturating_sub(6);
                }
            } else {
                path.clear();
            }
        }
        self.settlers[i].path = path;
        Going
    }

    fn wander(&mut self, i: usize) {
        let id = self.settlers[i].id as i64;
        let spot = noise::hash(self.seed ^ 19, id, (self.tick / 80) as i64, 0);
        let goal = Hex::new((spot % 7) as i32 - 3, (spot / 7 % 7) as i32 - 3);
        let open = self.is_safe(goal) && self.tiles.get(&goal).is_some_and(|t| t.terrain.passable());
        if open && goal != Hex::ORIGIN {
            // Прогулка никуда не ведёт, так что её исход не важен.
            self.go(i, goal, 0);
        }
    }
}
