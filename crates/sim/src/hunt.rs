//! Охота на тень. Убивает её один свет, поэтому её ловят голыми руками и втаскивают к огню.
//!
//! Осторожности никто не учит, она приходит от последствий. Погнался в темноту и вернулся ни с чем —
//! понял, что далеко за ней не угнаться. Кинулась сбоку другая — понял, что где одна, там и ещё,
//! и в следующий раз сперва осмотрится и позовёт кого-нибудь посветить.

use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::{FEAR_MAX, Wear};
use crate::{Goal, Item, Settler, Shade, World};

/// Сколько тиков после погони чужая тень ещё считается бедой этой охоты.
const AFTERMATH: u64 = 300;
/// Докуда охотник видит других теней.
const LOOK_AROUND: u32 = 8;
/// Откуда видно, что случилось с охотником.
const WITNESS: u32 = 8;

/// Погоня, из которой человек ещё не вернулся на свет.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chase {
    /// За какой тенью.
    shade: u32,
    /// Когда гнался в последний раз.
    last: u64,
    /// Руки успели начать таять.
    deep: bool,
    caught: bool,
}

impl World {
    /// Стоит ли ловить эту тень голыми руками. Сильный управится сам, если свет недалеко,
    /// а слабому нужен кто-то с факелом рядом. Кто не видел, как тени тают, о таком не думает.
    pub(crate) fn hunts(&self, s: &Settler, shade: &Shade) -> Option<f32> {
        // Схваченного друга выручают без оглядки.
        let rescue = shade.grip.is_some();
        let alone = !self.lit_by_friend(s) && !rescue;
        if alone && s.holds(Truth::Pack) && self.has_company(s, shade) {
            return None;
        }
        self.tempting(s, shade).filter(|_| !alone || !self.too_far_out(s))
    }

    /// Обжёгшийся на погоне один далеко от света не отходит.
    fn too_far_out(&self, s: &Settler) -> bool {
        let steps = || self.haven(s.pos).map_or(u32::MAX, |h| h.distance(s.pos));
        s.holds(Truth::Lures) && steps() as f32 > self.law(Law::ChaseReach)
    }

    /// Видит ли охотник рядом с собой или с добычей других теней.
    fn has_company(&self, s: &Settler, prey: &Shade) -> bool {
        let near = |x: &Shade| x.pos.distance(s.pos).min(x.pos.distance(prey.pos)) <= LOOK_AROUND;
        self.shades.iter().any(|x| x.id != prey.id && x.held.is_none() && !x.burnt && !x.hidden() && near(x))
    }

    /// Насколько эта тень по силам и нужна.
    fn tempting(&self, s: &Settler, shade: &Shade) -> Option<f32> {
        if !s.holds(Truth::LightMelts) || s.carry.is_some() {
            return None;
        }
        let edge = s.might() / shade.might;
        let lit = self.lit_by_friend(s);
        // Вдвое медленнее обычного шага, и надо успеть, пока тьма не забрала самого.
        let steps = self.haven(s.pos).map_or(u32::MAX, |h| h.distance(s.pos));
        let close = steps < 10;
        // Далеко в черноту за тенью не гонятся: она там дома.
        if steps > 14 {
            return None;
        }
        if !(lit || (close && edge > 1.0)) {
            return None;
        }
        let pelts = if self.stock(Item::Pelt) < 4 { 0.5 } else { 0.0 };
        let busy = if shade.grip.is_some() || shade.stun > 0 { 0.3 } else { 0.0 };
        Some((1.2 + pelts + busy) * edge.min(1.4))
    }

    /// Сильный выходит за тенью, что бродит у самой кромки: до света её потом рукой подать.
    /// Если тень не одна, знающий сперва зовёт кого-нибудь посветить.
    pub(crate) fn weigh_hunt(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let fit = s.health > 70.0 && s.hunger < 65.0 && s.fatigue < 60.0 && s.torch == 0;
        let hunting = |o: &Settler| matches!(o.goal, Goal::Catch(_) | Goal::Haul(_) | Goal::Rally(_));
        let others = self.settlers.iter().any(|o| o.id != s.id && hunting(o));
        // Выходят за мехом, а не ради славы.
        let cold = self.settlers.iter().any(|o| o.wears(Wear::Cloak).is_none());
        let wanted = self.stock(Item::Pelt) < 4 && cold || self.wants_hide();
        if !fit || others || !wanted || s.heedless() || self.on_watch(s.id) {
            return;
        }
        let rim = |x: &Shade| self.safe.iter().map(|h| h.distance(x.pos)).min().unwrap_or(u32::MAX);
        let calm =
            |x: &&Shade| x.held.is_none() && x.scare == 0 && !x.burnt && !x.hidden() && x.pos.distance(s.pos) <= 10;
        for shade in self.shades.iter().filter(calm).filter(|x| rim(x) <= 4) {
            if let Some(eager) = self.hunts(s, shade) {
                // Второй уже светит: ради этого и звали.
                let ready = if s.goal == Goal::Rally(shade.id) { 1.5 } else { 0.0 };
                options.push((Goal::Catch(shade.id), 0.3 * eager * s.courage() + ready));
            } else if s.holds(Truth::Pack)
                && self.someone_to_light(s)
                && let Some(eager) = self.tempting(s, shade)
            {
                options.push((Goal::Rally(shade.id), 0.3 * eager * s.courage()));
            }
        }
    }

    /// Есть ли дома кто-то, кто умеет обращаться с факелом и не спит.
    fn someone_to_light(&self, s: &Settler) -> bool {
        let able = |o: &Settler| o.id != s.id && !o.asleep() && o.knows_torch() && !o.heedless();
        self.settlers.iter().any(|o| able(o) && self.is_safe(o.pos) && o.pos.distance(s.pos) <= LOOK_AROUND)
    }

    /// Охотники вспоминают, чем кончилась погоня.
    pub(crate) fn tend_hunts(&mut self) {
        let now = self.tick;
        for i in 0..self.settlers.len() {
            let safe = self.is_safe(self.settlers[i].pos);
            let s = &mut self.settlers[i];
            if let Goal::Catch(shade) | Goal::Haul(shade) = s.goal {
                let caught = matches!(s.goal, Goal::Haul(_));
                let old = s.chase.filter(|c| c.shade == shade);
                let deep = !safe && s.fear >= FEAR_MAX / 3 || old.is_some_and(|c| c.deep);
                s.chase = Some(Chase { shade, last: now, deep, caught: caught || old.is_some_and(|c| c.caught) });
                continue;
            }
            let Some(chase) = s.chase else { continue };
            if !safe && now - chase.last <= AFTERMATH {
                continue;
            }
            s.chase = None;
            if !safe || !chase.deep || chase.caught || s.holds(Truth::Lures) {
                continue;
            }
            let odds = self.odds(Chance::ChaseLink);
            if self.dawns(i, Glimpse::Truth(Truth::Lures), odds) {
                self.discover(i, Truth::Lures, "догадка");
                self.settlers[i].speech = Some(("В темноте за ней не угнаться", now + 40));
            }
        }
    }

    /// На охотника кинулась не та тень, за которой он гнался. Понимает и он, и кто это видел.
    pub(crate) fn blindsided(&mut self, k: usize, i: usize) {
        let recent = |c: &Chase| c.shade != self.shades[k].id && self.tick - c.last <= AFTERMATH;
        if !self.settlers[i].chase.as_ref().is_some_and(recent) {
            return;
        }
        let at = self.settlers[i].pos;
        let odds = self.odds(Chance::PackLink);
        for j in 0..self.settlers.len() {
            let s = &self.settlers[j];
            if s.asleep() || s.holds(Truth::Pack) || s.pos.distance(at) > WITNESS {
                continue;
            }
            if self.dawns(j, Glimpse::Truth(Truth::Pack), odds) {
                self.discover(j, Truth::Pack, "догадка");
                if j != i {
                    self.settlers[j].speech = Some(("Сбоку вторая!", self.tick + 40));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hex;
    use crate::lore::Source;
    use crate::shade::Ilk;

    /// Двое у костра, оба знают, что свет плавит тени, но на охоте ещё не обжигались.
    fn camp() -> World {
        let mut world = World::new(1);
        world.settlers.truncate(2);
        for (k, s) in world.settlers.iter_mut().enumerate() {
            for t in [Truth::LightMelts, Truth::DarkTakes, Truth::FireParts, Truth::Burns(crate::lore::Fuel::Wood)] {
                s.realize(t, Source::Seen);
            }
            s.truths.retain(|t| !matches!(t.0, Truth::Pack | Truth::Lures));
            (s.pos, s.carry, s.torch, s.hunger, s.fatigue) = (Hex::new(1 + k as i32, 0), None, 0, 0.0, 0.0);
        }
        world.settlers[0].face =
            (0..).find(|&face| Settler { face, ..Settler::new(1, 0, Hex::ORIGIN) }.might() > 1.2).unwrap();
        world.relight();
        world
    }

    /// Ближайшее тёмное место в `far` шагах от света.
    fn dark(world: &World, far: u32) -> Hex {
        let rim = |h: Hex| world.safe.iter().map(|x| x.distance(h)).min().unwrap();
        (0..60).map(|q| Hex::new(q, 0)).find(|&h| rim(h) == far).unwrap()
    }

    fn shade(id: u32, pos: Hex) -> Shade {
        Shade { ilk: Ilk::Snatcher, might: 0.8, ..Shade::new(id, pos) }
    }

    #[test]
    fn who_was_blindsided_looks_around_and_calls_for_light() {
        let mut world = camp();
        let at = dark(&world, 2);
        world.shades = vec![shade(91, at), shade(93, Hex::new(at.q + 2, 0))];
        let goals = |w: &World| {
            let mut options = vec![];
            w.weigh_hunt(0, &mut options);
            options.into_iter().map(|o| o.0).collect::<Vec<_>>()
        };
        world.settlers[0].pos = Hex::new(at.q - 3, 0);
        assert!(goals(&world).contains(&Goal::Catch(91)), "не обжёгшись, идёт один");
        world.settlers[0].realize(Truth::Pack, Source::Seen);
        world.settlers[1].pos = Hex::new(at.q - 4, 0);
        assert!(goals(&world).contains(&Goal::Rally(91)), "сперва зовёт");
        assert!(!goals(&world).contains(&Goal::Catch(91)));
        world.settlers[1].torch = 400;
        assert!(goals(&world).contains(&Goal::Catch(91)), "второй светит — можно");
        // Одна-единственная тень помощи не требует.
        world.settlers[1].torch = 0;
        world.shades.pop();
        assert!(goals(&world).contains(&Goal::Catch(91)));
    }

    #[test]
    fn a_friend_answers_the_hunters_call_with_a_torch() {
        let mut world = camp();
        world.settlers[0].goal = Goal::Rally(91);
        world.settlers[0].called_at = Some(world.tick);
        let mut options = vec![];
        world.weigh_help(1, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Help(world.settlers[0].id)));
        // Просто крик у костра никого с факелом не поднимет.
        world.settlers[0].goal = Goal::Idle;
        options.clear();
        world.weigh_help(1, &mut options);
        assert!(options.is_empty());
    }

    #[test]
    fn an_empty_chase_in_the_deep_teaches_to_stay_near_the_light() {
        let mut world = camp();
        let (home, out) = (Hex::new(1, 0), dark(&world, 7));
        world.shades = vec![shade(91, Hex::new(out.q + 1, 0))];
        let chase = |world: &mut World, fear: u32| {
            let s = &mut world.settlers[0];
            (s.pos, s.goal, s.fear) = (out, Goal::Catch(91), fear);
            world.tend_hunts();
            (world.settlers[0].pos, world.settlers[0].goal) = (home, Goal::Idle);
            world.tick += 400;
            world.tend_hunts();
        };
        for _ in 0..100 {
            chase(&mut world, 0);
        }
        assert!(!world.settlers[0].holds(Truth::Lures), "сбегал недалеко — учиться нечему");
        for _ in 0..200 {
            chase(&mut world, FEAR_MAX / 2);
        }
        assert!(world.settlers[0].holds(Truth::Lures));
        world.settlers[0].pos = out;
        assert_eq!(world.hunts(&world.settlers[0], &world.shades[0]), None, "далеко больше не гонится");
        // А друга из хватки выручает и там.
        world.shades[0].grip = Some(world.settlers[1].id);
        assert!(world.hunts(&world.settlers[0], &world.shades[0]).is_some());
    }

    #[test]
    fn only_another_shade_teaches_that_they_come_in_numbers() {
        let mut world = camp();
        let out = dark(&world, 2);
        world.shades = vec![shade(91, out), shade(93, out)];
        world.settlers[0].goal = Goal::Catch(91);
        world.tend_hunts();
        for _ in 0..100 {
            world.tick += 1;
            world.tend_hunts();
            world.blindsided(0, 0);
        }
        assert!(!world.settlers[0].holds(Truth::Pack), "схватила та самая");
        for _ in 0..100 {
            world.tick += 1;
            world.tend_hunts();
            world.blindsided(1, 0);
        }
        assert!(world.settlers[0].holds(Truth::Pack));
    }
}
