//! Свет как снаряжение: у каждого огня свои сильные и слабые стороны.
//!
//! Факел светит дальше всех и держится на ветру, но сгорает быстро. Лампа горит долго,
//! зато огонёк у неё слабый: тень задувает его легче. Гнилушка — кусок сырого трухлявого бревна,
//! который светится сам. Задувать в ней нечего, рук она не занимает, но светит на один шаг,
//! хватающую не пугает и у костра сохнет. Что брать с собой, решает тот, кто уже обжёгся.

use crate::hex::HexSet;
use crate::lore::Truth;
use crate::mind::way_back;
use crate::odds::Law;
use crate::settler::{TORCH_TICKS, Trait};
use crate::{Goal, Hex, Settler, Tile, World};

/// На сколько шагов свернут с дороги к гнилушке.
const DETOUR: u32 = 4;
/// Меньше этой доли свежей — пора искать новую.
const STALE: f32 = 0.4;
/// С какого расстояния видно, что тени рядом и огонь будут задувать.
const SIGHT: u32 = 12;

impl Tile {
    /// Светится ли здесь трухлявое бревно.
    pub fn glows(&self) -> bool {
        self.foxfire && self.logs > 0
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
        let far = s.goal.destination().is_some_and(|h| 2 * way_back(h) > TORCH_TICKS);
        s.holds(Truth::LampFrail) && shades && !(far && s.holds(Truth::LampLasts))
    }

    /// Во сколько раз легче задуть этот огонь, чем факел.
    pub(crate) fn frailty(&self, s: &Settler) -> f32 {
        if s.lamp.is_some() { self.law(Law::LampFrail) } else { 1.0 }
    }

    /// Дойдёт ли до дома при одной гнилушке, если огонь придётся бросить.
    pub(crate) fn glows_home(&self, s: &Settler, from: Hex) -> bool {
        s.foxfire > way_back(from) && s.holds(Truth::Foxfire)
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
