//! Исполнение действий: что каждый глагол делает с миром.

use crate::house::{BED_FIBER, Furniture};
use crate::memory::POST_WOOD;
use crate::plan::{Into, Who};
use crate::settler::{CARRY_LIMIT, Garment, Side, TORCH_TICKS, Trait};
use crate::social::{PASTIMES, TALKS};
use crate::world::{LAMP_COST, Lamp, STEP_TICKS, STEW_PER_POT, TORCH_MIN_FUEL};
use crate::{Action, Goal, Hex, Item, Phase, Piece, Settler, Slots, Terrain, World, noise};

const CHOP_TICKS: u32 = 35;
const PICK_TICKS: u32 = 25;
const COOK_TICKS: u32 = 60;
const EAT_TICKS: u32 = 12;
const TREE_YIELD: u32 = 4;
const BUSH_YIELD: u32 = 4;
const MOW_TICKS: u32 = 20;
const GRASS_YIELD: u32 = 2;
const SEW_TICKS: u32 = 90;
const CRAFT_TICKS: u32 = 80;
const STUFF_TICKS: u32 = 40;
const STRIKE_TICKS: u32 = 8;
const PEER_TICKS: u32 = 35;
const CARVE_TICKS: u32 = 90;
const REMEMBER_TICKS: u32 = 110;
const KNOCK_TICKS: u32 = 16;
const ROUSE_TICKS: u32 = 8;
const GIVE_UP_TICKS: u64 = 60;
const FEELING_TICKS: u64 = 1_500;

enum Progress {
    Going,
    Done,
    /// Мир оказался не таким, как думалось: план придётся строить заново.
    Failed,
    /// Туда нет дороги: цель стоит на время оставить.
    Stuck,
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
                if self.settlers[i].listening.is_none() {
                    self.wander(i);
                }
            } else {
                self.rethink(i);
            }
            return;
        };
        // Вежливый человек дослушает, прежде чем уйти.
        let s = &self.settlers[i];
        if s.listening.is_some() && s.goal.leisurely() && action.slots() == Slots::LEGS {
            return;
        }
        let mut work = s.work;
        let progress = self.perform(i, action, &mut work);
        let seated = self.sitting(&self.settlers[i]);
        let s = &mut self.settlers[i];
        s.work = work;
        match progress {
            Going => {
                // Осталось лишь дожевать — незачем стоять, займёмся чем-то ещё.
                if s.plan.len() == 1 && s.side.is_none() && action.portable() && !seated {
                    s.side = Some(Side { goal: s.goal, action, work });
                    self.rethink(i);
                }
            }
            Failed => self.rethink(i),
            Stuck => {
                let until = self.tick + GIVE_UP_TICKS;
                let goal = s.goal;
                s.given_up.push((goal, until));
                self.rethink(i);
            }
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
    pub(crate) fn rethink(&mut self, i: usize) {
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
            Action::Approach(who) => {
                let Some(at) = self.whereabouts(who) else { return Failed };
                let path = &mut self.settlers[i].path;
                if path.first().is_some_and(|end| end.distance(at) > 1) {
                    path.clear();
                }
                self.go(i, at, 1)
            }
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
                    self.mind_the_seat(i);
                }
                let s = &mut self.settlers[i];
                if !labour(work, EAT_TICKS) {
                    return Going;
                }
                s.hunger = (s.hunger - item.nutrition().unwrap_or(0.0)).max(0.0);
                if item == Item::Stew {
                    s.feel(("горячая еда", 7.0), self.tick + FEELING_TICKS);
                }
                self.savour(i);
                Done
            }
            Action::Sleep => {
                *work += 1;
                self.settlers[i].speech = None;
                if self.settlers[i].fatigue > 2.0 {
                    return Going;
                }
                let rest = if self.in_bed(&self.settlers[i]) {
                    ("сон в своей постели", 9.0)
                } else {
                    ("сон на голой земле", -5.0)
                };
                self.settlers[i].feel(rest, self.tick + FEELING_TICKS);
                Done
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
            Action::Mow(hex) => {
                if !self.yields(hex, Item::Fiber) {
                    return Failed;
                }
                if !labour(work, MOW_TICKS) {
                    return Going;
                }
                self.harvest(i, hex, Item::Fiber, GRASS_YIELD)
            }
            Action::PickUp(hex) => {
                let Some(tile) = self.tiles.get_mut(&hex).filter(|t| t.pelts > 0) else {
                    return Failed;
                };
                let found = std::mem::take(&mut tile.pelts);
                let s = &mut self.settlers[i];
                s.carry = Some((Item::Pelt, (s.carried(Item::Pelt) + found).min(CARRY_LIMIT)));
                Done
            }
            Action::Sew(wear) => {
                let (item, n) = wear.cost();
                if self.settlers[i].carried(item) < n {
                    return Failed;
                }
                if !labour(work, SEW_TICKS) {
                    return Going;
                }
                let left = self.settlers[i].carried(item) - n;
                self.settlers[i].carry = (left > 0).then_some((item, left));
                let dye = (noise::hash(self.seed ^ 53, self.tick as i64, i as i64, 0) % 251) as u8;
                self.wardrobe.push(Garment { kind: wear, dye, state: 1.0, memory: None });
                self.stats.sewn += 1;
                Done
            }
            Action::PutOn(wear) => {
                if !labour(work, 10) {
                    return Going;
                }
                let Some(at) = self.wardrobe.iter().position(|g| g.kind == wear) else {
                    return Failed;
                };
                let garment = self.wardrobe.remove(at);
                let s = &mut self.settlers[i];
                s.garments.retain(|g| g.kind != wear);
                s.garments.push(garment);
                s.feel(("обновка", 9.0), self.tick + FEELING_TICKS);
                let line = format!("{}: обновка — {}", s.name, wear.label());
                self.log(line);
                Done
            }
            Action::WarmUp => {
                *work += 1;
                if self.settlers[i].chill > 5.0 { Going } else { Done }
            }
            Action::Talk(talk, id) => self.talk(i, talk, id, work),
            Action::Pastime(p) => {
                let pastime = &PASTIMES[p as usize];
                let now = self.tick;
                let s = &mut self.settlers[i];
                if *work == 0 {
                    s.speech = pastime.line.map(|line| (line, now + pastime.ticks as u64));
                }
                if !labour(work, pastime.ticks) {
                    return Going;
                }
                s.boredom = (s.boredom - pastime.relief).max(0.0);
                s.feel(pastime.mood, now + FEELING_TICKS);
                Done
            }
            Action::Linger => {
                *work += 1;
                if self.phase() == Phase::Evening {
                    return Going;
                }
                let me = &self.settlers[i];
                let together = |o: &Settler| o.id != me.id && !o.asleep() && o.pos.distance(me.pos) <= 3;
                if *work > 100 && self.settlers.iter().any(together) {
                    let until = self.tick + FEELING_TICKS;
                    self.settlers[i].feel(("вечер вместе", 9.0), until);
                }
                Done
            }
            Action::Strike(id) => {
                let near = self.whereabouts(Who::Shade(id));
                if near.is_none_or(|at| at.distance(self.settlers[i].pos) > 1) {
                    return Failed;
                }
                if !labour(work, STRIKE_TICKS) {
                    return Going;
                }
                if self.strike(i, id) { Done } else { Failed }
            }
            Action::Shout => {
                let now = self.tick;
                let s = &mut self.settlers[i];
                if *work == 0 {
                    s.called_at = Some(now);
                    s.speech = Some(("Помогите!", now + 25));
                }
                if labour(work, 12) { Done } else { Going }
            }
            Action::Peer => {
                if !labour(work, PEER_TICKS) {
                    return Going;
                }
                self.sight(i);
                Done
            }
            Action::Knock => {
                if !labour(work, KNOCK_TICKS) {
                    return Going;
                }
                self.knock(i);
                Done
            }
            Action::Rouse(id) => {
                let at = self.whereabouts(Who::Person(id));
                if at.is_none_or(|at| at.distance(self.settlers[i].pos) > 2) {
                    return Failed;
                }
                if *work == 0 {
                    self.settlers[i].speech = Some((self.wake_call(id), self.tick + 20));
                }
                if !labour(work, ROUSE_TICKS) {
                    return Going;
                }
                if self.rouse(i, id) { Done } else { Failed }
            }
            Action::Carve(id, hex) => {
                let left = self.settlers[i].carried(Item::Wood).checked_sub(POST_WOOD);
                let free = self.is_safe(hex) && self.furniture_at(hex).is_none() && self.grave_at(hex).is_none();
                let (Some(left), true) = (left, free) else { return Failed };
                if !labour(work, CARVE_TICKS) {
                    return Going;
                }
                if !self.raise_post(i, id, hex) {
                    return Failed;
                }
                self.settlers[i].carry = (left > 0).then_some((Item::Wood, left));
                Done
            }
            Action::Remember(id) => {
                if *work == 40 {
                    self.settlers[i].speech = Some((self.words_for(i), self.tick + 40));
                }
                if !labour(work, REMEMBER_TICKS) {
                    return Going;
                }
                if self.remember_fallen(i, id) { Done } else { Failed }
            }
            Action::Stray(_, to) => {
                *work += 1;
                // Ноги под чарами еле идут: вдвое медленнее обычного.
                if !((self.tick + i as u64) / STEP_TICKS).is_multiple_of(2) {
                    return Going;
                }
                let progress = self.go(i, to, 2);
                if !matches!(progress, Going) {
                    self.settlers[i].spell = None;
                }
                progress
            }
            Action::Craft(piece, hex) => self.craft(i, piece, hex, work),
            Action::Stuff(hex) => self.stuff(i, hex, work),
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

    fn craft(&mut self, i: usize, piece: Piece, hex: Hex, work: &mut u32) -> Progress {
        let s = &self.settlers[i];
        let (me, name, left) = (s.id, s.name, s.carried(Item::Wood).checked_sub(piece.wood()));
        let (Some(left), None) = (left, self.furniture_at(hex)) else { return Failed };
        // Место могли занять, пока мастер шёл.
        let taken = self.sites.contains(&hex)
            || self.lamps.iter().any(|l| l.pos == hex)
            || (piece == Piece::Table && self.table().is_some());
        if taken || !self.is_safe(hex) {
            return Failed;
        }
        // Стол непроходим: ждём, пока с этого места сойдут.
        if piece == Piece::Table && self.settlers.iter().any(|o| o.pos == hex) {
            return Going;
        }
        if !labour(work, CRAFT_TICKS) {
            return Going;
        }
        self.settlers[i].carry = (left > 0).then_some((Item::Wood, left));
        if let Some(tile) = self.tiles.get_mut(&hex) {
            (tile.terrain, tile.growth) = (Terrain::Dirt, 0);
        }
        let owner = (piece != Piece::Table).then_some(me);
        self.furniture.push(Furniture { pos: hex, piece, owner, done: piece != Piece::Bed });
        if piece != Piece::Bed {
            self.settlers[i].feel(("дело рук своих", 8.0), self.tick + FEELING_TICKS);
            let what = if piece == Piece::Table { "общий стол готов" } else { "своё место за столом" };
            self.log(format!("{name}: {what}"));
        }
        Done
    }

    fn stuff(&mut self, i: usize, hex: Hex, work: &mut u32) -> Progress {
        let s = &self.settlers[i];
        let (name, left) = (s.name, s.carried(Item::Fiber).checked_sub(BED_FIBER));
        let (Some(left), true) = (left, self.furniture_at(hex).is_some_and(|f| !f.done)) else {
            return Failed;
        };
        if !labour(work, STUFF_TICKS) {
            return Going;
        }
        self.settlers[i].carry = (left > 0).then_some((Item::Fiber, left));
        for f in self.furniture.iter_mut().filter(|f| f.pos == hex) {
            f.done = true;
        }
        self.settlers[i].feel(("дело рук своих", 8.0), self.tick + FEELING_TICKS);
        self.log(format!("{name}: своя постель"));
        Done
    }

    /// Занятое место за столом замечают, и это задевает.
    fn mind_the_seat(&mut self, i: usize) {
        let me = self.settlers[i].id;
        if !self.sitting(&self.settlers[i]) {
            return;
        }
        if let Some(thief) = self.seat_thief(me) {
            let now = self.tick;
            self.change_bond(me, thief, -2.0);
            let s = &mut self.settlers[i];
            s.speech = Some(("Это моё место!", now + 25));
            s.feel(("занятое место", -4.0), now + FEELING_TICKS);
        }
    }

    /// За столом еда вкуснее, а в компании тем более.
    fn savour(&mut self, i: usize) {
        if !self.sitting(&self.settlers[i]) {
            return;
        }
        let me = self.settlers[i].id;
        let company = self.settlers.iter().any(|o| o.id != me && self.sitting(o));
        let until = self.tick + FEELING_TICKS;
        let s = &mut self.settlers[i];
        if company {
            s.loneliness = (s.loneliness - 15.0).max(0.0);
            s.feel(("застолье", 8.0), until);
        } else {
            s.feel(("еда за столом", 4.0), until);
        }
    }

    /// Разговор: собеседник слушает, отвечает, и от него зависит исход.
    fn talk(&mut self, i: usize, talk: u8, id: u32, work: &mut u32) -> Progress {
        let talk = &TALKS[talk as usize];
        let Some(j) = self.settlers.iter().position(|o| o.id == id) else { return Failed };
        let (a, b) = (&self.settlers[i], &self.settlers[j]);
        if a.pos.distance(b.pos) > 2 || b.asleep() || b.spell.is_some() || !self.is_safe(b.pos) {
            return Failed;
        }
        let (me, now) = (a.id, self.tick);
        let bond = self.bond(me, id);
        // Исход решён в начале разговора, но виден только по ответу.
        let start = (now - *work as u64) as i64;
        let luck = noise::hash01(self.seed ^ 59, me as i64, start, id as i64);
        let kind = if a.is(Trait::Kind) || b.is(Trait::Cheerful) { 0.1 } else { 0.0 };
        let sour = if b.is(Trait::Grumpy) { 0.12 } else { 0.0 };
        let chance = if talk.cross { 0.4 } else { 0.72 };
        let good = luck < chance + bond / 400.0 + (b.mood() - 55.0) / 250.0 + kind - sour;

        if *work == 0 {
            self.settlers[i].speech = Some((talk.line, now + talk.ticks as u64 / 2));
            self.settlers[j].listening = Some((me, now + talk.ticks as u64 + 2));
        }
        if *work == talk.ticks / 2 {
            let reply = if good { talk.reply } else { talk.reply_bad };
            self.settlers[j].speech = Some((reply, now + talk.ticks as u64 / 2 + 8));
        }
        if !labour(work, talk.ticks) {
            return Going;
        }
        self.change_bond(me, id, if good { talk.gain } else { talk.loss });
        let feeling = if good { talk.good } else { talk.bad };
        for k in [i, j] {
            let s = &mut self.settlers[k];
            s.feel(feeling, now + FEELING_TICKS);
            s.loneliness = (s.loneliness - 45.0).max(0.0);
            s.boredom = (s.boredom - 12.0).max(0.0);
        }
        self.stats.talks += 1;
        let (a, b) = (self.settlers[i].name, self.settlers[j].name);
        self.log(format!("{a} и {b}: {}", talk.event));
        Done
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
        // Мимо занятого места проходят дальше, к свободному.
        let crowded = reach > 0
            && !self.settlers[i].path.is_empty()
            && self.occupied(pos, self.settlers[i].id);
        if pos.distance(goal) <= reach && !crowded {
            // Пока шёл, на лавку мог сесть кто-то другой.
            let beaten = self.is_bench(goal) && reach == 0 && self.occupied(goal, self.settlers[i].id);
            return if beaten { Failed } else { Done };
        }
        if !(self.tick + i as u64).is_multiple_of(STEP_TICKS) {
            return Going;
        }
        let s = &self.settlers[i];
        let bold = s.torch > 0 || !self.is_safe(pos) || matches!(s.goal, Goal::Flee | Goal::Stray(_));
        let mut path = std::mem::take(&mut self.settlers[i].path);
        // Во тьме карта меняется на ходу, поэтому там путь ищется каждый шаг.
        if path.is_empty() || bold {
            match self.find_path(&self.settlers[i], goal, reach, bold) {
                Some(found) => path = found,
                None => return Stuck,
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
        // То пройдётся, то присядет.
        if (spot / 49).is_multiple_of(2)
            && let Some(seat) = self.seat_for(&self.settlers[i])
        {
            self.go(i, seat, 0);
            return;
        }
        let open = self.furniture_at(goal).is_none()
            && self.grave_at(goal).is_none()
            && self.is_safe(goal) && self.tiles.get(&goal).is_some_and(|t| t.terrain.passable());
        if open && goal != Hex::ORIGIN {
            // Прогулка никуда не ведёт, так что её исход не важен.
            self.go(i, goal, 0);
        }
    }
}
