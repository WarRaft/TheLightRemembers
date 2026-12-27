//! Охота на тень. Убивает её один свет, поэтому её ловят голыми руками и втаскивают к огню.
//!
//! Осторожности никто не учит, она приходит от последствий. Погнался в темноту и вернулся ни с чем —
//! понял, что далеко за ней не угнаться. Кинулась сбоку другая — понял, что где одна, там и ещё,
//! и в следующий раз сперва осмотрится и позовёт кого-нибудь посветить.
//!
//! Вдвоём охотятся так: один идёт за тенью с пустыми руками, второй с факелом держится позади,
//! чтобы не спугнуть её раньше времени, и подходит, когда тень поймана или друга схватили.

use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::{FEAR_MAX, Wear};
use crate::tale::Outcome;
use crate::{Goal, Item, Settler, Shade, World};

/// Сколько тиков после погони чужая тень ещё считается бедой этой охоты.
const AFTERMATH: u64 = 300;
/// Докуда охотник видит других теней.
const LOOK_AROUND: u32 = 8;
/// На столько шагов держится позади охотника тот, кто светит, и с такого расстояния он ещё подмога.
pub(crate) const BEHIND: u32 = 4;
const BACKED: u32 = 6;
/// Как далеко должна уйти тень, чтобы сговорившиеся махнули на неё рукой.
const SLIPPED: u32 = 12;
/// Столько тиков охотник переводит дух между делами, и уговор от этого не рвётся.
const BREATH: u64 = 20;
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
    /// Кинулась другая.
    struck: bool,
    /// Добычу дотащили до света, и она растаяла.
    slain: bool,
}

impl World {
    /// Стоит ли ловить эту тень голыми руками. Сильный управится сам, если свет недалеко,
    /// а слабому нужен кто-то с факелом рядом. Кто не видел, как тени тают, о таком не думает.
    pub(crate) fn hunts(&self, s: &Settler, shade: &Shade) -> Option<f32> {
        // Схваченного друга выручают без оглядки.
        let rescue = shade.grip.is_some();
        let helped = self.lit_by_friend(s) || self.backed(s);
        let alone = !helped && !rescue;
        if alone && s.holds(Truth::Pack) && self.has_company(s, shade) {
            return None;
        }
        self.tempting(s, shade, helped).filter(|_| !alone || !self.too_far_out(s))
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

    /// Стоит ли у охотника за спиной кто-то с факелом.
    pub(crate) fn backed(&self, s: &Settler) -> bool {
        let behind = |o: &Settler| o.goal == Goal::Back(s.id) && o.torch > 0 && o.pos.distance(s.pos) <= BACKED;
        self.settlers.iter().any(behind)
    }

    /// Охотятся ли ещё вместе: пока уговор в силе, второй охотника не бросает и провожает до света.
    pub(crate) fn on_the_hunt(&self, id: u32) -> bool {
        self.person(id).is_some_and(|o| self.in_accord(o))
    }

    fn in_accord(&self, s: &Settler) -> bool {
        matches!(s.goal, Goal::Rally(_)) || s.accord.is_some_and(|at| self.tick - at <= BREATH)
    }

    /// Уговор живёт, пока охотник зовёт, ловит, тащит, вырывается или ещё не вернулся на свет.
    fn keep_accord(&mut self, i: usize, safe: bool) {
        let kept = self.in_accord(&self.settlers[i]);
        let s = &mut self.settlers[i];
        let busy = !safe || matches!(s.goal, Goal::Catch(_) | Goal::Haul(_) | Goal::Struggle);
        if matches!(s.goal, Goal::Rally(_)) || kept && busy {
            s.accord = Some(self.tick);
        } else if !kept {
            s.accord = None;
        }
    }

    /// Нужен ли охотнику свет вплотную: он держит тень, его самого схватили или к нему крадётся другая.
    pub(crate) fn needs_light_now(&self, id: u32) -> bool {
        let Some(o) = self.person(id) else { return false };
        let prey = match o.goal {
            Goal::Catch(prey) => Some(prey),
            _ => None,
        };
        let creeps = |x: &Shade| {
            Some(x.id) != prey
                && x.held.is_none()
                && !x.burnt
                && !x.hidden()
                && x.scare == 0
                && x.pos.distance(o.pos) <= 3
        };
        let out = !self.is_safe(o.pos);
        self.captive(id).is_some() || self.gripped(id).is_some() || out && self.shades.iter().any(creeps)
    }

    /// Чем занят тот, кто вызвался светить: держится за охотником, а схваченного отбивает.
    pub(crate) fn still_backing(&self, s: &Settler) -> Option<Goal> {
        let Goal::Back(id) = s.goal else { return None };
        let able = s.health > 50.0 && (s.torch > self.way_back(s.pos) || self.is_safe(s.pos));
        if !able || !self.on_the_hunt(id) {
            return None;
        }
        Some(self.gripped(id).filter(|_| s.torch > 0).map_or(s.goal, |x| Goal::Fight(x.id)))
    }

    /// Насколько эта тень по силам и нужна. `helped` — светит ли кто-нибудь: растопить её поможет факел.
    fn tempting(&self, s: &Settler, shade: &Shade, helped: bool) -> Option<f32> {
        if !s.holds(Truth::LightMelts) || s.carry.is_some() {
            return None;
        }
        let edge = s.might() / shade.might;
        // Вдвое медленнее обычного шага, и надо успеть, пока тьма не забрала самого.
        let steps = self.haven(s.pos).map_or(u32::MAX, |h| h.distance(s.pos));
        let close = steps < 10;
        // Далеко в черноту за тенью не гонятся: она там дома.
        if steps > 14 {
            return None;
        }
        if !(helped || (close && edge > 1.0)) {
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
        let seen = |x: &Shade| x.held.is_none() && !x.burnt && !x.hidden();
        let calm = |x: &Shade| seen(x) && x.scare == 0 && x.pos.distance(s.pos) <= 10 && rim(x) <= 4;
        // Уже позвал: не бросают затею оттого, что тень отошла на шаг.
        let agreed = |x: &Shade| s.goal == Goal::Rally(x.id) && seen(x) && x.pos.distance(s.pos) <= SLIPPED;
        for shade in self.shades.iter().filter(|x| calm(x) || agreed(x)) {
            if let Some(eager) = self.hunts(s, shade) {
                // Второй уже светит: ради этого и звали.
                let ready = if self.in_accord(s) && self.backed(s) { 1.5 } else { 0.0 };
                options.push((Goal::Catch(shade.id), 0.3 * eager * s.courage() + ready));
            } else if s.holds(Truth::Pack)
                && self.someone_to_light(s)
                && let Some(eager) = self.tempting(s, shade, true)
            {
                let agreed = if agreed(shade) { 1.0 } else { 0.0 };
                options.push((Goal::Rally(shade.id), 0.3 * eager * s.courage() + agreed));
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
            self.keep_accord(i, safe);
            let s = &mut self.settlers[i];
            if let Goal::Catch(shade) | Goal::Haul(shade) = s.goal {
                let caught = matches!(s.goal, Goal::Haul(_));
                let old = s.chase.filter(|c| c.shade == shade);
                let deep = !safe && s.fear >= FEAR_MAX / 3 || old.is_some_and(|c| c.deep);
                let (struck, slain) = old.map_or((false, false), |c| (c.struck, c.slain));
                let caught = caught || old.is_some_and(|c| c.caught);
                s.chase = Some(Chase { shade, last: now, deep, caught, struck, slain });
                continue;
            }
            let Some(chase) = s.chase else { continue };
            // О таком не забывают, пока не доберутся до своих.
            if !safe && (chase.struck || chase.slain || now - chase.last <= AFTERMATH) {
                continue;
            }
            s.chase = None;
            let empty = safe && chase.deep && !chase.caught;
            let known = s.holds(Truth::Lures);
            let tale = match () {
                _ if chase.struck => Some(Outcome::Struck),
                _ if chase.slain => Some(Outcome::Slain),
                _ => empty.then_some(Outcome::Empty),
            };
            if let Some(what) = tale {
                self.live_through(i, what);
            }
            if !empty || known {
                continue;
            }
            let odds = self.odds(Chance::ChaseLink);
            if self.dawns(i, Glimpse::Truth(Truth::Lures), odds) {
                self.discover(i, Truth::Lures, "догадка");
                self.settlers[i].speech = Some(("В темноте за ней не угнаться", now + 40));
            }
        }
    }

    /// Добыча растаяла в руках.
    pub(crate) fn prey_melted(&mut self, i: usize) {
        if let Some(c) = &mut self.settlers[i].chase {
            c.slain = true;
        }
    }

    /// На охотника кинулась не та тень, за которой он гнался. Понимает и он, и кто это видел.
    pub(crate) fn blindsided(&mut self, k: usize, i: usize) {
        let recent = |c: &Chase| c.shade != self.shades[k].id && self.tick - c.last <= AFTERMATH;
        if !self.settlers[i].chase.as_ref().is_some_and(recent) {
            return;
        }
        if let Some(c) = &mut self.settlers[i].chase {
            c.struck = true;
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
        (world.settlers[1].torch, world.settlers[1].goal) = (400, Goal::Back(world.settlers[0].id));
        assert!(goals(&world).contains(&Goal::Catch(91)), "второй светит — можно");
        // Уговор держится, даже если тень отошла от кромки.
        world.settlers[1].torch = 0;
        world.settlers[0].goal = Goal::Rally(91);
        world.shades[0].pos = dark(&world, 6);
        assert!(goals(&world).contains(&Goal::Rally(91)));
        world.shades[0].pos = at;
        world.settlers[0].goal = Goal::Idle;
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
        assert!(options.iter().any(|o| o.0 == Goal::Back(world.settlers[0].id)));
        // Просто крик у костра никого с факелом не поднимет.
        world.settlers[0].goal = Goal::Idle;
        options.clear();
        world.weigh_help(1, &mut options);
        assert!(options.is_empty());
    }

    #[test]
    fn the_second_keeps_behind_until_the_shade_is_caught() {
        let mut world = camp();
        let at = dark(&world, 3);
        world.shades = vec![shade(91, Hex::new(at.q + 5, 0))];
        let (hunter, second) = (world.settlers[0].id, world.settlers[1].id);
        (world.settlers[0].pos, world.settlers[0].goal) = (at, Goal::Catch(91));
        world.settlers[0].accord = Some(world.tick);
        (world.settlers[1].torch, world.settlers[1].goal) = (800, Goal::Back(hunter));
        world.relight();
        assert!(!world.needs_light_now(hunter));
        assert_eq!(world.still_backing(&world.settlers[1]), Some(Goal::Back(hunter)));
        // Крадётся другая — пора подойти.
        world.shades.push(shade(93, Hex::new(at.q + 2, 0)));
        assert!(world.needs_light_now(hunter));
        // Схватила — отбивают.
        world.shades[1].grip = Some(hunter);
        world.settlers[0].goal = Goal::Struggle;
        assert_eq!(world.still_backing(&world.settlers[1]), Some(Goal::Fight(93)));
        world.shades.pop();
        // Поймал — светят вплотную.
        (world.settlers[0].goal, world.shades[0].held) = (Goal::Haul(91), Some(hunter));
        assert!(world.needs_light_now(hunter));
        // Замешкался на миг — уговор в силе, а вернулся к огню и занялся другим — охота кончилась.
        world.settlers[0].goal = Goal::Idle;
        world.shades.clear();
        assert!(world.on_the_hunt(hunter));
        world.settlers[0].pos = Hex::new(1, 0);
        for _ in 0..30 {
            world.tick += 1;
            world.tend_hunts();
        }
        assert_eq!(world.still_backing(world.person(second).unwrap()), None);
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
