//! Свет как снаряжение: у каждого огня свои сильные и слабые стороны.
//!
//! Факел светит дальше всех и держится на ветру, но сгорает быстро. Лампа горит долго,
//! зато огонёк у неё слабый: тень задувает его легче. Гнилушка — кусок сырого трухлявого бревна,
//! который светится сам. Задувать в ней нечего, рук она не занимает, но светит на один шаг,
//! хватающую не пугает и у костра сохнет. Что брать с собой, решает тот, кто уже обжёгся.

use crate::hex::HexSet;
use crate::lore::Truth;
use crate::odds::Law;
use crate::plan::Fact;
use crate::settler::{TORCH_TICKS, Trait};
use crate::{Goal, Hex, Settler, Tile, World};

/// На сколько шагов свернут с дороги к гнилушке.
const DETOUR: u32 = 4;
/// Меньше этой доли свежей — пора искать новую.
const STALE: f32 = 0.4;
/// С какого расстояния видно, что тени рядом и огонь будут задувать.
const SIGHT: u32 = 12;
/// В скольких шагах от костра свой огонь уже ни к чему.
const AT_HOME: u32 = 4;
/// С каким запасом огня друга поворачивают домой: пока соберутся и дойдут.
const TO_SPARE: u32 = 40;

impl Tile {
    /// Светится ли здесь трухлявое бревно.
    pub fn glows(&self) -> bool {
        self.foxfire && self.logs > 0
    }
}

impl Goal {
    /// Надолго ли это у огня и нужен ли при этом свой свет.
    fn settles_in(self) -> bool {
        let company = matches!(self, Goal::Gathering | Goal::Tale(_) | Goal::Recall(_));
        company || matches!(self, Goal::Drum | Goal::Join(_) | Goal::Pastime(_) | Goal::Warm | Goal::Sleep)
    }
}

impl Settler {
    /// Есть ли при нём хоть какой-то свет, живой или холодный.
    pub fn lit(&self) -> bool {
        self.torch > 0 || self.foxfire > 0
    }
}

impl World {
    /// Взять ли в дорогу факел, хотя есть лампа. Кто ещё не видел, чем они отличаются, берёт лампу: она горит дольше палки.
    pub(crate) fn prefers_torch(&self, s: &Settler) -> bool {
        let shades = self.shades.iter().any(|x| x.held.is_none() && !x.hidden() && x.pos.distance(s.pos) <= SIGHT);
        let far = s.goal.destination().is_some_and(|h| 2 * self.way_back(h) > TORCH_TICKS);
        s.holds(Truth::LampFrail) && shades && !(far && s.holds(Truth::LampLasts))
    }

    /// Кто устраивается у своего костра надолго, тот гасит факел, чтобы не сгорел впустую. Садятся и гасят,
    /// а если место поодаль, то гасят по дороге. Когда костёр слаб, огонь оставляют в руке.
    pub(crate) fn spare_the_torch(&self, s: &Settler, goal: Goal, facts: &mut Vec<Fact>) {
        let fire = self.yard.pos;
        let home = s.torch > 0 && self.is_safe(s.pos) && s.pos.distance(fire) <= AT_HOME;
        if !home || !goal.settles_in() || facts.contains(&Fact::TorchOut) || !self.hot() {
            return;
        }
        let aside = facts.iter().any(|f| matches!(f, Fact::Near(h, _) if h.distance(fire) > 2));
        let at = if aside { 0 } else { facts.len().saturating_sub(1) };
        facts.insert(at, Fact::TorchOut);
    }

    /// Идёт ли человек при одном чужом факеле, которого уже еле хватит на дорогу назад. Светящий его не бросит,
    /// и без этого все стояли бы рядом, пока не догорит последний огонь. Схваченного сперва отбивают.
    pub(crate) fn friends_light_ends(&self, s: &Settler) -> bool {
        if s.torch > 0 || s.heedless() || self.fire().fuel <= 0.0 {
            return false;
        }
        let beside = |o: &&Settler| o.id != s.id && o.torch > 0 && o.pos.distance(s.pos) <= 3;
        let Some(left) = self.settlers.iter().filter(beside).map(|o| o.torch).max() else { return false };
        let lamp = || self.lamps.iter().any(|l| l.fuel > 0.0 && l.pos.distance(s.pos) <= 3);
        let grip = || self.shades.iter().any(|x| x.grip.is_some() && x.pos.distance(s.pos) <= SIGHT);
        left <= self.way_back(s.pos) + TO_SPARE && !self.around_fires().contains(&s.pos) && !lamp() && !grip()
    }

    /// Во сколько раз легче задуть этот огонь, чем факел.
    pub(crate) fn frailty(&self, s: &Settler) -> f32 {
        if s.lamp.is_some() { self.law(Law::LampFrail) } else { 1.0 }
    }

    /// Дойдёт ли до дома при одной гнилушке, если огонь придётся бросить.
    pub(crate) fn glows_home(&self, s: &Settler, from: Hex) -> bool {
        s.foxfire > self.way_back(from) && s.holds(Truth::Foxfire)
    }

    /// Свернуть к светящемуся бревну. Впервые к нему подходят любопытные, а остальные — когда узнают, зачем оно.
    pub(crate) fn weigh_foxfire(&self, i: usize, safe: bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let drawn = s.holds(Truth::Foxfire) || s.is(Trait::Curious);
        if safe || !drawn || s.heedless() || s.foxfire as f32 > STALE * self.law(Law::FoxfireGlows) {
            return;
        }
        let reachable = self.reachable(s.pos, true).into_iter();
        let near = reachable
            .filter(|&(h, d)| d <= DETOUR && self.tiles.get(&h).is_some_and(Tile::glows))
            .filter(|&(h, d)| self.light(h) > 0.0 && !self.claimed(i, h) && self.light_lasts(s, h, d));
        options.extend(near.min_by_key(|&(h, d)| (d, h.q, h.r)).map(|(h, _)| (Goal::Glean(h), 0.75)));
    }

    /// Отломить светящийся кусок и повесить на грудь.
    pub(crate) fn glean(&mut self, i: usize, hex: Hex) -> bool {
        let Some(tile) = self.tiles.get_mut(&hex).filter(|t| t.glows()) else { return false };
        tile.foxfire = false;
        self.settlers[i].foxfire = self.law(Law::FoxfireGlows) as u32;
        self.stats.gleaned += 1;
        self.discover(i, Truth::Foxfire, "находка");
        self.log(format!("{} берёт с собой гнилушку", self.settlers[i].name));
        true
    }

    /// Гнилушка понемногу гаснет, а у костра сохнет. Ночник из лампы, что пережил бы любой факел, — тоже урок.
    pub(crate) fn wane(&mut self, i: usize, by_fire: bool) {
        let loss = if by_fire { self.law(Law::FoxfireDries) as u32 } else { 1 };
        let s = &mut self.settlers[i];
        s.foxfire = s.foxfire.saturating_sub(loss);
        let long = s.lamp.is_some() && s.torch > 0 && s.lamp_since + (TORCH_TICKS as u64) < self.tick;
        if long && !s.holds(Truth::LampLasts) {
            self.discover(i, Truth::LampLasts, "открытие");
        }
    }

    /// Холодный свет показывает дорогу, но теней не жжёт: запоминаем, где светит только он.
    pub(crate) fn shed_cold(&mut self) {
        self.cold = HexSet::default();
        let bearers: Vec<Hex> = self.settlers.iter().filter(|s| s.torch == 0 && s.foxfire > 0).map(|s| s.pos).collect();
        for pos in bearers {
            let around = std::iter::once(pos).chain(pos.neighbors());
            let only: Vec<Hex> = around.filter(|&h| self.light(h) <= 0.06).collect();
            self.cold.extend(only);
            self.flood(pos, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shade::{Ilk, Shade};
    use crate::wood::STUB;
    use crate::{Action, Item};

    /// Один человек далеко от костра, вокруг голая глина.
    fn afield() -> World {
        let mut world = World::new(3);
        world.enlighten();
        world.settlers.truncate(1);
        world.settlers[0].pos = Hex::new(16, 0);
        for q in 0..=24 {
            for r in -8..=8 {
                let h = Hex::new(q, r);
                world.remember(h);
                let tile = world.tiles.get_mut(&h).unwrap();
                (tile.terrain, tile.crop, tile.logs, tile.foxfire) = (crate::Terrain::Clay, None, 0, false);
            }
        }
        world
    }

    #[test]
    fn whoever_settles_by_the_fire_puts_out_the_torch() {
        let doused = |goal: Goal, setup: fn(&mut World)| {
            let mut world = World::new(1);
            world.settlers.truncate(2);
            (world.settlers[0].pos, world.settlers[0].carry, world.settlers[0].torch) = (Hex::new(1, 0), None, 500);
            world.relight();
            setup(&mut world);
            let plan = world.plan(&world.settlers[0], goal).unwrap();
            let at = plan.iter().position(|a| *a == Action::DouseTorch);
            assert!(at.is_none_or(|at| at + 1 < plan.len()), "{plan:?}");
            at.is_some()
        };
        for goal in [Goal::Gathering, Goal::Tale(0), Goal::Drum, Goal::Warm, Goal::Sleep] {
            assert!(doused(goal, |_| ()), "{goal:?}");
            assert!(!doused(goal, |w| w.settlers[0].torch = 0), "гасить нечего");
            let fade = |w: &mut World| {
                let fire = w.fire_at();
                w.lamps[fire].fuel = 0.5;
            };
            assert!(!doused(goal, fade), "костёр вот-вот погаснет: {goal:?}");
        }
        assert!(!doused(Goal::Idle, |_| ()));
        // Палку берегут: ею зажгут огонь перед дорогой.
        let mut world = World::new(1);
        (world.settlers[0].pos, world.settlers[0].torch, world.settlers[0].has_stick) = (Hex::new(1, 0), 500, false);
        world.perform(0, Action::DouseTorch, &mut 0);
        assert_eq!((world.settlers[0].torch, world.settlers[0].has_stick), (0, true));
    }

    #[test]
    fn a_burnt_stick_remembers_how_much_is_left() {
        let mut world = World::new(1);
        world.settlers.truncate(1);
        world.settlers[0].pos = Hex::new(1, 0);
        world.yard.woodpile = Default::default();
        let act = |world: &mut World, action| {
            world.perform(0, action, &mut 0);
            let s = &world.settlers[0];
            (s.torch, s.has_stick, s.stub)
        };
        world.settlers[0].has_stick = true;
        assert_eq!(act(&mut world, Action::LightTorch), (TORCH_TICKS, false, 0), "целая горит весь срок");
        world.settlers[0].torch = 400;
        assert_eq!(act(&mut world, Action::DouseTorch), (0, true, 400));
        assert_eq!(act(&mut world, Action::LightTorch), (400, false, 0), "горелая — сколько осталось");
        // Огарок бросают в костёр.
        world.settlers[0].torch = STUB;
        let fuel = world.fire().fuel;
        assert_eq!(act(&mut world, Action::DouseTorch), (0, false, 0));
        assert!(world.fire().fuel > fuel);
        // В дальнюю дорогу берут целую, а начатая идёт в костёр.
        (world.settlers[0].has_stick, world.settlers[0].stub) = (true, 400);
        world.settlers[0].goal = Goal::Explore(crate::Quest::Food, Hex::new(30, 0));
        world.yard.woodpile[crate::Cut::Stick as usize][0] = 1;
        assert_eq!(act(&mut world, Action::LightTorch), (TORCH_TICKS, false, 0));
        assert_eq!(world.stock(Item::Wood(crate::Cut::Stick)), 0);
    }

    #[test]
    fn a_hunter_turns_home_before_the_friends_torch_burns_out() {
        let mut world = afield();
        let at = Hex::new(12, 0);
        world.settlers[0].pos = at;
        let mut friend = world.settlers[0].clone();
        friend.id += 1;
        friend.pos = Hex::new(at.q, 1);
        world.settlers.push(friend);
        world.shades = vec![Shade { ilk: Ilk::Snatcher, might: 0.5, ..Shade::new(99, Hex::new(at.q + 3, 0)) }];
        for (left, home) in [(TORCH_TICKS, false), (world.way_back(at) + 20, true)] {
            world.settlers[1].torch = left;
            world.settlers[0].goal = Goal::Catch(99);
            world.relight();
            let options = world.weigh(0);
            let goal = if home { Goal::Return } else { Goal::Catch(99) };
            assert_eq!(options, [(goal, 10.0)], "{left}");
        }
        // Друга в хватке не бросают.
        world.shades[0].grip = Some(world.settlers[1].id);
        assert!(!world.friends_light_ends(&world.settlers[0]));
    }

    #[test]
    fn cold_light_keeps_a_person_but_does_not_burn_shades() {
        let mut world = afield();
        let at = world.settlers[0].pos;
        for _ in 0..40 {
            world.settlers[0].pos = at;
            world.live(0);
        }
        world.settlers[0].pos = at;
        assert!(world.settlers[0].fear > 0);
        world.settlers[0].foxfire = 500;
        for _ in 0..40 {
            world.settlers[0].pos = at;
            world.live(0);
        }
        world.settlers[0].pos = at;
        assert_eq!((world.settlers[0].fear, world.settlers[0].foxfire), (0, 460));
        world.relight();
        assert!(world.light(Hex::new(17, 0)) > 0.0 && world.glare(Hex::new(17, 0)) == 0.0);
        // Задувать нечего, а хватающая холодного света не боится.
        world.shades = vec![
            Shade { ilk: Ilk::Snuffer, ..Shade::new(98, Hex::new(18, 0)) },
            Shade { ilk: Ilk::Snatcher, ..Shade::new(99, Hex::new(18, 1)) },
        ];
        assert!(world.craving(0, 0) < 0.0 && world.craving(1, 0) > 0.0);
        // Схватив, она закрывает гнилушку собой, и человек тает.
        world.shades[1].grip = Some(world.settlers[0].id);
        world.settlers[0].pos = at;
        world.live(0);
        assert!(world.settlers[0].fear > 0);
        world.shades[1].grip = None;
        world.settlers[0].pos = at;
        // Настоящий огонь жжёт, как и раньше.
        world.settlers[0].torch = 300;
        world.relight();
        assert!(world.glare(at) > 0.0 && world.craving(1, 0) < 0.0);
        // У костра гнилушка сохнет, рук она не занимает.
        (world.settlers[0].pos, world.settlers[0].torch) = (Hex::new(1, 0), 0);
        world.relight();
        world.live(0);
        assert!(world.settlers[0].foxfire < 458 && world.settlers[0].free_hands() == 2);
    }

    #[test]
    fn the_curious_break_off_a_glowing_piece_and_others_do_once_they_know() {
        let mut world = afield();
        let log = Hex::new(17, 0);
        let tile = world.tiles.get_mut(&log).unwrap();
        (tile.logs, tile.foxfire) = (1, true);
        let s = &mut world.settlers[0];
        (s.torch, s.traits) = (TORCH_TICKS, [Trait::Brave, Trait::Grumpy]);
        s.truths.retain(|t| t.0 != Truth::Foxfire);
        world.relight();
        let drawn = |w: &World| {
            let mut options = Vec::new();
            w.weigh_foxfire(0, false, &mut options);
            options.iter().any(|o| o.0 == Goal::Glean(log))
        };
        assert!(!drawn(&world));
        world.settlers[0].traits = [Trait::Curious, Trait::Brave];
        assert!(drawn(&world));
        assert!(world.glean(0, log) && !world.glean(0, log));
        assert!(world.settlers[0].holds(Truth::Foxfire) && world.settlers[0].foxfire > 0);
        // Бревно на месте, но больше не светится, и вторая гнилушка пока ни к чему.
        assert!(world.tiles[&log].logs == 1 && !world.tiles[&log].glows() && !drawn(&world));
    }

    #[test]
    fn whoever_saw_a_lamp_blown_out_takes_a_torch_against_shades() {
        let mut world = afield();
        world.settlers[0].pos = Hex::new(1, 0);
        *world.stock_mut(Item::Lamp) = 1;
        *world.stock_mut(Item::Oil) = 1;
        world.shades = vec![Shade::new(99, Hex::new(11, 0))];
        world.settlers[0].goal = Goal::Glean(Hex::new(6, 0));
        world.settlers[0].truths.retain(|t| t.0 != Truth::LampFrail);
        assert!(!world.prefers_torch(&world.settlers[0]));
        world.settlers[0].realize(Truth::LampFrail, crate::lore::Source::Seen);
        assert!(world.prefers_torch(&world.settlers[0]));
        let mut work = 0;
        world.settlers[0].plan = [Action::LightTorch].into();
        world.perform(0, Action::LightTorch, &mut work);
        assert!(world.settlers[0].torch > 0 && world.settlers[0].lamp.is_none());
        // В дальнюю дорогу всё равно берут лампу: факела не хватит.
        world.settlers[0].goal = Goal::Glean(Hex::new(40, 0));
        assert!(!world.prefers_torch(&world.settlers[0]));
        // Теней нет — и бояться нечего.
        world.settlers[0].goal = Goal::Glean(Hex::new(6, 0));
        world.shades.clear();
        assert!(!world.prefers_torch(&world.settlers[0]));
    }

    #[test]
    fn a_long_walk_with_a_lamp_teaches_that_it_lasts() {
        let mut world = afield();
        world.settlers[0].truths.retain(|t| t.0 != Truth::LampLasts);
        (world.settlers[0].lamp, world.settlers[0].torch) = (Some(0), 1_500);
        world.tick = TORCH_TICKS as u64;
        world.wane(0, false);
        assert!(!world.settlers[0].holds(Truth::LampLasts));
        world.tick += 1;
        world.wane(0, false);
        assert!(world.settlers[0].holds(Truth::LampLasts));
        assert!(world.frailty(&world.settlers[0]) > 1.0);
    }
}
