//! Выручка: к схваченному бегут.
//!
//! Тень утаскивает человека всё дальше, а во тьме он тает, и времени у него — считаные секунды.
//! Шагом не догнать. Поэтому на крик бросаются ближайшие, бегут с огнём в руке и с полпути не сворачивают.

use crate::lore::Truth;
use crate::mind::HEARING;
use crate::odds::Law;
use crate::settler::Trait;
use crate::world::STEP_TICKS;
use crate::{Goal, Settler, World};

impl World {
    /// Схваченному остались считаные секунды: к нему бросают всё и бегут, пока он в руках у тени.
    pub(crate) fn rush(&self, s: &Settler, o: &Settler) -> Option<(Goal, f32)> {
        let goal = Goal::Help(o.id);
        let distance = o.pos.distance(s.pos);
        // Отбиться хватит двоих, и это должны быть ближайшие. Кто уже бежит, не гадает.
        let going = |x: &Settler| matches!(x.goal, Goal::Help(id) | Goal::Escort(id) | Goal::Back(id) if id == o.id);
        let closer = |x: &&Settler| x.id != s.id && going(x) && x.pos.distance(o.pos) <= distance;
        let enough = if self.fire_is_dying() { 1 } else { 2 };
        // С ношей за факелом не возвращаются: выручит тот, кто с огнём.
        let burdened = s.carry.is_some() && s.torch == 0 && !self.is_safe(s.pos);
        if distance > HEARING || burdened || s.goal != goal && self.settlers.iter().filter(closer).count() >= enough {
            return None;
        }
        let regard = self.regard(s.id, o.id);
        let care = 1.0 + (regard.liking + 2.0 * regard.trust) / 300.0;
        let kind = if s.is(Trait::Kind) { 1.4 } else { 1.0 };
        // Кто понял, что поглощённый кормит тьму, схваченного не отдаёт.
        let feeds = if s.holds(Truth::TakenFeeds) { 1.3 } else { 1.0 };
        Some((goal, 3.0 * s.courage() * care * kind * feeds))
    }

    /// Бегут на выручку, когда огонь освещает дорогу, а руки не заняты ношей.
    pub fn running(&self, s: &Settler) -> bool {
        let rescue = match s.goal {
            Goal::Help(id) | Goal::Escort(id) => self.gripped(id).is_some(),
            Goal::Fight(id) | Goal::Catch(id) => self.shades.iter().any(|x| x.id == id && x.grip.is_some()),
            _ => false,
        };
        rescue && s.carry.is_none() && (s.torch > 0 || self.is_safe(s.pos)) && !s.path.is_empty()
    }

    /// Пора ли сделать шаг. Бегущий шагает чаще, но и устаёт.
    pub(crate) fn steps_now(&mut self, i: usize) -> bool {
        let at = self.tick + i as u64;
        if !self.running(&self.settlers[i]) {
            return at.is_multiple_of(STEP_TICKS);
        }
        let pace = self.law(Law::RunPace) as f64 / STEP_TICKS as f64;
        let steps = |tick: u64| (tick as f64 * pace) as u64;
        let now = steps(at + 1) > steps(at);
        if now {
            let tires = self.law(Law::RunTires);
            let s = &mut self.settlers[i];
            s.fatigue = (s.fatigue + tires).min(100.0);
            s.speech = s.speech.or(Some(("Держись! Бегу!", at + 25)));
        }
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Hex, Ilk, Shade};

    /// Первый схвачен в темноте, в `far` шагах от остальных, а те стоят на свету с факелами.
    fn seized(far: i32) -> World {
        let mut world = World::new(1);
        world.enlighten();
        while world.settlers.len() < 4 {
            world.spawn(Hex::new(1, 0));
        }
        world.enlighten();
        world.relight();
        let out = (0..60).map(|q| Hex::new(q, 0)).find(|h| world.safe.iter().all(|x| x.distance(*h) > 3)).unwrap();
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch) = (Hex::new(out.q - far, 0), None, 800);
            (s.hunger, s.fatigue, s.goal) = (0.0, 0.0, Goal::Idle);
        }
        (world.settlers[0].pos, world.settlers[0].torch) = (out, 0);
        let grip = Some(world.settlers[0].id);
        world.shades = vec![Shade { ilk: Ilk::Snatcher, grip, ..Shade::new(91, Hex::new(out.q + 1, 0)) }];
        world
    }

    fn answers(world: &World, i: usize) -> bool {
        let mut options = vec![];
        world.weigh_help(i, &mut options);
        options.iter().any(|o| o.0 == Goal::Help(world.settlers[0].id))
    }

    #[test]
    fn a_seized_friend_is_answered_even_with_a_load_and_after_the_cry_fades() {
        let mut world = seized(10);
        world.settlers[0].called_at = None;
        assert!(answers(&world, 1), "видит, что схвачен, и без нового крика");
        world.settlers[1].carry = Some((crate::Item::Wood(crate::Cut::Stick), 2));
        assert!(answers(&world, 1), "с ношей и огнём тоже идёт");
        world.settlers[1].torch = 0;
        world.settlers[1].pos = Hex::new(world.settlers[0].pos.q - 2, 0);
        assert!(!answers(&world, 1), "с ношей, но без огня во тьме не помощник");
        world.shades.clear();
        (world.settlers[1].torch, world.settlers[0].called_at) = (800, Some(world.tick));
        assert!(!answers(&world, 1), "просто на зов с ношей не ходят");
    }

    #[test]
    fn the_nearest_two_run_and_nobody_turns_back() {
        let mut world = seized(10);
        let friend = world.settlers[0].id;
        assert!(world.settlers.len() >= 4);
        for k in [1, 2] {
            world.settlers[k].goal = Goal::Help(friend);
        }
        assert!(!answers(&world, 3), "двое уже бегут, и они не дальше");
        world.settlers[3].pos = Hex::new(world.settlers[0].pos.q - 5, 0);
        assert!(answers(&world, 3), "ближний нужнее дальних");
        world.settlers[3].goal = Goal::Help(friend);
        assert!(answers(&world, 1), "кто уже бежит, с полпути не сворачивает");
    }

    #[test]
    fn running_is_faster_than_walking_and_tires() {
        let mut world = seized(12);
        let friend = world.settlers[0].id;
        let s = &mut world.settlers[1];
        (s.goal, s.path) = (Goal::Help(friend), vec![Hex::new(1, 0)]);
        let steps = |world: &mut World| {
            let from = world.tick;
            let n = (0..100).filter(|k| {
                world.tick = from + k;
                world.steps_now(1)
            });
            n.count()
        };
        let ran = steps(&mut world);
        let tired = world.settlers[1].fatigue;
        world.shades.clear();
        let walked = steps(&mut world);
        assert_eq!(walked, 20);
        assert!((29..=39).contains(&ran), "бегом {ran}");
        assert!(tired > 0.0 && world.settlers[1].fatigue == tired, "устаёт только бегущий");
    }

    #[test]
    fn help_reaches_the_seized_before_the_dark_takes_them() {
        let mut world = seized(12);
        world.settlers.truncate(3);
        // Охотник уже пробыл во тьме половину срока, а сам из хватки не вырвется.
        world.settlers[0].fear = crate::settler::FEAR_MAX / 2;
        world.shades[0].might = 1_000.0;
        let friend = world.settlers[0].id;
        for _ in 0..200 {
            world.tick();
            if world.gripped(friend).is_none() {
                break;
            }
        }
        assert!(world.person(friend).is_some_and(|_| world.gripped(friend).is_none()), "успели и отбили");
    }
}
