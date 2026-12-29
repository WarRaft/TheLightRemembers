//! Вечер у костра. Часов у людей нет: вечер наступает, когда кто-то устал и соскучился.
//!
//! Он садится к огню и зовёт остальных. Подсаживаются те, кто и сам устал или кому одиноко, а бодрый
//! скорее займётся делом. Пока сидят вместе, рассказы идут один за другим, поют и говорят.
//! Насидевшись, расходятся спать, и ложатся поэтому примерно в одно время.

use crate::body::Slots;
use crate::odds::Law;
use crate::plan::Fact;
use crate::sleep::SLEEPY;
use crate::social::{PASTIMES, Place, TALKS};
use crate::{Action, Goal, Hex, Settler, World};

/// Как часто оглядывают круг и сколько надо просидеть, чтобы это был вечер.
const GLANCE: u64 = 10;
const STAYED: u32 = 100;
/// Сколько ждут, пока кто-нибудь подсядет.
const WAIT: u64 = 200;
/// С какой усталости уже не зовут к делам, а с какой человек свеж.
const TIRED_TOO: f32 = 30.0;
const FRESH: f32 = 20.0;
/// На сколько шагов слышно, что зовут, и как близко к огню сидят.
const CALL: u32 = 14;
const CIRCLE: u32 = 3;
/// Перехватить кусок на ходу — ещё не сесть есть.
const BITE: u32 = 3;
/// Насколько охотнее у общего огня рассказывают, слушают, говорят и поют.
const COSY: f32 = 0.4;

/// Мелкая работа, которую держат на коленях: шьют, вяжут, строгают. Кожу на бревно натягивают стоя.
fn lap_work(action: &Action) -> bool {
    matches!(
        action,
        Action::Sew(_) | Action::Twist | Action::Ply | Action::Bend | Action::Bind | Action::Whittle | Action::Haft
    )
}

/// Можно ли это делать сидя: мастерить на коленях, есть, пить, говорить или слушать без дела.
fn at_ease(s: &Settler) -> bool {
    match s.plan.front() {
        Some(Action::Eat(_) | Action::Quaff(_)) => s.work > BITE,
        Some(&Action::Talk(t, _)) => s.work > 0 && !TALKS[t as usize].slots.overlaps(Slots::LEGS),
        Some(a) if lap_work(a) => s.work > 0,
        _ => lends_an_ear(s),
    }
}

/// Слушает без дела. Кто собрался уходить, тот из вежливости дослушает.
fn lends_an_ear(s: &Settler) -> bool {
    let leaves = |a: &Action| a.slots() == Slots::LEGS && s.goal.leisurely();
    s.listening.is_some() && s.plan.front().is_none_or(leaves)
}

/// Вечер, который ещё не кончился.
#[derive(Clone, Debug)]
pub(crate) struct Evening {
    pub since: u64,
    pub until: u64,
    /// Кто сидел и сколько тиков.
    pub came: Vec<(u32, u32)>,
}

impl World {
    /// Можно ли сейчас посидеть: не до того в прилив, в дозоре и на голодный желудок. Ношу сперва кладут.
    fn idle_enough(&self, s: &Settler) -> bool {
        let able = !s.asleep() && !s.heedless() && s.hunger <= 75.0 && self.is_safe(s.pos);
        able && !self.is_high() && !self.on_watch(s.id) && s.pos.distance(self.yard.pos) <= CALL
    }

    /// Хочет ли человек позвать всех к огню: устал, соскучился и сегодня ещё не сидел.
    fn longs(&self, s: &Settler) -> bool {
        let tired = (self.law(Law::EveningTired)..SLEEPY).contains(&s.fatigue);
        if s.mellow || !tired || s.loneliness < self.law(Law::EveningLonely) || !self.idle_enough(s) {
            return false;
        }
        // Гаснущий костёр и пустой запас важнее.
        let calm = self.hot() && self.firewood() > 0.0 && self.meals() > 0.0;
        let mate = |o: &Settler| o.id != s.id && o.fatigue >= TIRED_TOO && self.idle_enough(o) && !self.avoids(s, o.id);
        calm && self.kin().any(mate)
    }

    /// Посидеть у огня: позвать самому или подсесть. А кто уже сидит, тому хочется рассказов, разговоров и песен.
    pub(crate) fn weigh_evening(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.yard.evening.is_none() {
            if self.longs(s) {
                options.push((Goal::Gathering, 0.45 + 0.3 * s.loneliness / 100.0));
            }
            return;
        }
        if !self.idle_enough(s) {
            return;
        }
        let pull = 0.30 + 0.25 * (s.fatigue / SLEEPY).min(1.0) + 0.25 * s.loneliness / 100.0;
        options.push((Goal::Gathering, if s.fatigue < FRESH { 0.6 * pull } else { pull }));
        if s.pos.distance(self.yard.pos) <= CIRCLE {
            let shared = |g: Goal| match g {
                Goal::Tale(_) | Goal::Recall(_) | Goal::Talk(..) | Goal::Drum | Goal::Join(_) => true,
                Goal::Pastime(p) => PASTIMES[p as usize].place == Place::Seat,
                _ => false,
            };
            options.iter_mut().filter(|o| shared(o.0) && o.1 < 0.9).for_each(|o| o.1 += COSY);
        }
    }

    /// Сел к огню. Если вечера ещё нет, а хочется, зовёт остальных.
    pub(crate) fn open_evening(&mut self, i: usize) {
        if self.yard.evening.is_some() || !self.longs(&self.settlers[i]) {
            return;
        }
        let (now, lasts) = (self.tick, self.law(Law::EveningLasts) as u64);
        self.yard.evening = Some(Evening { since: now, until: now + lasts, came: Vec::new() });
        self.settlers[i].speech = Some(("Посидим перед сном?", now + 40));
    }

    /// Где сесть, если лавок нет: вокруг огня, а не кучей. Кто уже сидит, не пересаживается.
    pub(crate) fn place_by_fire(&self, s: &Settler) -> Option<Hex> {
        let fire = self.yard.pos;
        if self.in_circle(s, fire) && s.pos.distance(fire) <= 2 {
            return Some(s.pos);
        }
        let others = || self.settlers.iter().filter(|o| o.id != s.id);
        let free = |h: &Hex| {
            let open = self.tiles.get(h).is_some_and(|t| t.plain()) && self.is_safe(*h) && !self.built_on(*h);
            open && !self.occupied(*h, s.id) && !self.spoken_for(s, *h)
        };
        let crowd = |h: &Hex| others().filter(|o| o.pos.distance(*h) <= 1).count() as u32;
        let spots = fire.neighbors().into_iter().filter(free);
        spots.min_by_key(|h| (3 * crowd(h) + h.distance(s.pos), h.q, h.r))
    }

    /// Петь и слушать садятся в круг, а не там, где застали. Места у огня нет — хотя бы рядом.
    pub(crate) fn in_the_ring(&self, s: &Settler, action: Action) -> Vec<Fact> {
        let bench = self.seat_for(s).filter(|h| h.distance(self.yard.pos) <= 2);
        let place = bench.or_else(|| self.place_by_fire(s)).map(|h| Fact::Near(h, 0));
        [Fact::HandsFree].into_iter().chain(place).chain([Fact::Done(action)]).collect()
    }

    /// Устроился ли на земле у огня: взялся за мелкую работу, подсел к тем, кто уже сидит, или разговорился с тем,
    /// кому не надо стоять.
    /// У пустого костра и на ходу едят стоя, а обнять и сплясать сидя нельзя.
    pub fn joins_the_seated(&self, s: &Settler) -> bool {
        let near = |o: &Settler| o.hearth == s.hearth && o.pos.distance(s.hearth) <= 2;
        let ground = near(s) && (s.path.is_empty() || lends_an_ear(s)) && self.is_dry(s.pos) && !self.is_bench(s.pos);
        let crafts = |o: &Settler| o.plan.front().is_some_and(lap_work);
        let resting = |o: &Settler| {
            let sits = matches!(o.plan.front(), Some(Action::Linger | Action::Recall(_) | Action::Tale(_)));
            o.work > 0 && (sits || crafts(o)) || o.drumming().is_some()
        };
        let mate = match s.plan.front() {
            Some(&Action::Talk(_, id)) => Some(id),
            _ => s.listening.map(|l| l.0),
        };
        // Кто занят делом на ногах, слушает стоя, и говорят с ним стоя.
        let company = |o: &Settler| resting(o) || Some(o.id) == mate && at_ease(o);
        let joined = || self.settlers.iter().any(|o| o.id != s.id && near(o) && company(o));
        ground && at_ease(s) && (crafts(s) || joined())
    }

    /// Незачем ли вставать: между двумя словами и двумя кусками не вскакивают.
    pub fn stays_seated(&self, s: &Settler) -> bool {
        let still = match s.plan.front() {
            Some(Action::Eat(_) | Action::Quaff(_) | Action::Linger | Action::Recall(_) | Action::Tale(_)) => true,
            Some(&Action::Talk(t, _)) => !TALKS[t as usize].slots.overlaps(Slots::LEGS),
            Some(a) if lap_work(a) => true,
            _ => s.plan.is_empty() || lends_an_ear(s),
        };
        let place = s.pos.distance(s.hearth) <= 2 && self.is_dry(s.pos) && !self.is_bench(s.pos);
        still && place && !s.asleep()
    }

    /// Сидит ли у общего огня и занят тем, ради чего собрались.
    fn in_circle(&self, s: &Settler, fire: Hex) -> bool {
        let here = !s.asleep() && s.path.is_empty() && s.pos.distance(fire) <= CIRCLE;
        let company = matches!(s.goal, Goal::Gathering | Goal::Tale(_) | Goal::Talk(..) | Goal::Eat | Goal::Quaff);
        let music = matches!(s.goal, Goal::Recall(_) | Goal::Drum | Goal::Join(_) | Goal::Pastime(_));
        here && (company || music)
    }

    /// Кто сидит у этого костра и не пора ли расходиться.
    pub(crate) fn tend_evening(&mut self) {
        let now = self.tick;
        if !now.is_multiple_of(GLANCE) {
            return;
        }
        let Some(mut e) = self.yard.evening.take() else { return };
        let fire = self.yard.pos;
        let here: Vec<u32> = self.settlers.iter().filter(|s| self.in_circle(s, fire)).map(|s| s.id).collect();
        for &id in &here {
            match e.came.iter_mut().find(|c| c.0 == id) {
                Some(c) => c.1 += GLANCE as u32,
                None => e.came.push((id, GLANCE as u32)),
            }
        }
        let alone = here.len() < 2 && now > e.since + WAIT;
        if now < e.until && !alone && !self.is_high() {
            self.yard.evening = Some(e);
            return;
        }
        // Рассказ в самом разгаре дослушают и без вечера.
        let guests: Vec<u32> = e.came.iter().filter(|c| c.1 >= STAYED).map(|c| c.0).collect();
        if guests.len() < 2 {
            return;
        }
        self.stats.evenings += 1;
        self.stats.guests += guests.len() as u32;
        let mut names = vec![];
        for s in self.settlers.iter_mut().filter(|s| guests.contains(&s.id)) {
            s.mellow = true;
            names.push(s.name);
        }
        for (k, &a) in guests.iter().enumerate() {
            for &b in &guests[k + 1..] {
                self.change_bond(a, b, 1.0);
            }
        }
        if let Some(s) = self.settlers.iter_mut().find(|s| here.contains(&s.id) && s.speech.is_none()) {
            s.speech = Some(("Ну, пора и спать", now + 40));
        }
        self.log(format!("Вечер у костра: {}", names.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;

    /// Трое у огня, все устали и соскучились.
    fn dusk() -> World {
        let mut world = World::new(1);
        world.settlers.truncate(3);
        world.enlighten();
        world.shades.clear();
        world.yard.woodpile[crate::Cut::Stick as usize][0] += 40;
        world.lamps.iter_mut().for_each(|l| l.fuel = 30.0);
        for (k, s) in world.settlers.iter_mut().enumerate() {
            (s.pos, s.carry, s.torch, s.hunger) = (Hex::new(1, k as i32 - 1), None, 0, 0.0);
            (s.fatigue, s.loneliness, s.goal) = (55.0, 80.0, Goal::Idle);
        }
        world.relight();
        world
    }

    fn offered(world: &World, i: usize) -> Option<f32> {
        let mut options = vec![];
        world.weigh_evening(i, &mut options);
        options.iter().find(|o| o.0 == Goal::Gathering).map(|o| o.1)
    }

    fn sit(world: &mut World, who: &[usize]) {
        for &i in who {
            (world.settlers[i].goal, world.settlers[i].plan) = (Goal::Gathering, [Action::Linger].into());
            world.settlers[i].path.clear();
        }
    }

    fn pass(world: &mut World, ticks: u64) {
        for _ in 0..ticks {
            world.tick += 1;
            world.tend_evening();
        }
    }

    #[test]
    fn the_tired_and_lonely_call_the_rest() {
        let mut world = dusk();
        assert!(offered(&world, 0).is_some());
        for (fatigue, loneliness) in [(10.0, 80.0), (55.0, 5.0)] {
            (world.settlers[0].fatigue, world.settlers[0].loneliness) = (fatigue, loneliness);
            assert_eq!(offered(&world, 0), None, "{fatigue} {loneliness}");
        }
        // Но на чужой зов подсядет и он, хоть и не так охотно.
        world.open_evening(1);
        assert!(world.yard.evening.is_some());
        assert!(offered(&world, 0).unwrap() < offered(&world, 2).unwrap());
    }

    #[test]
    fn those_who_sat_together_go_to_bed_together() {
        let mut world = dusk();
        let before = world.bedtime(&world.settlers[0]);
        world.open_evening(0);
        sit(&mut world, &[0, 1]);
        pass(&mut world, Law::EveningLasts.range().1 as u64 + GLANCE);
        assert!(world.yard.evening.is_none());
        assert_eq!((world.stats.evenings, world.stats.guests), (1, 2));
        assert!(world.settlers[0].mellow && !world.settlers[2].mellow);
        assert!(world.bedtime(&world.settlers[0]) < before);
        assert_eq!(offered(&world, 0), None, "за один день дважды не сидят");
        world.wake(0);
        assert!(!world.settlers[0].mellow);
    }

    #[test]
    fn they_sit_around_the_fire_and_not_in_a_heap() {
        let mut world = dusk();
        world.settlers[1].pos = Hex::new(1, 0);
        world.settlers[2].pos = Hex::new(5, 0);
        sit(&mut world, &[1]);
        let fire = world.yard.pos;
        let spot = world.place_by_fire(&world.settlers[2]).unwrap();
        assert!(spot.distance(fire) == 1 && spot.distance(Hex::new(1, 0)) > 1, "{spot:?}");
        assert_eq!(world.place_by_fire(&world.settlers[1]), Some(Hex::new(1, 0)));
    }

    #[test]
    fn those_who_eat_and_talk_sit_down_with_the_seated() {
        let mut world = dusk();
        let meal = Action::Eat(crate::Item::Wood(crate::Cut::Stick));
        let hug = TALKS.iter().position(|t| t.verb == "обнимать").unwrap() as u8;
        let mate = world.settlers[1].id;
        let mut does = |action: Action, work| {
            (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Eat, [action].into());
            world.settlers[0].work = work;
            world.joins_the_seated(&world.settlers[0])
        };
        assert!(!does(meal, 9), "никто не сидит");
        sit(&mut world, &[1]);
        world.settlers[1].work = 1;
        let mut does = |action: Action, work| {
            (world.settlers[0].plan, world.settlers[0].work) = ([action].into(), work);
            world.joins_the_seated(&world.settlers[0])
        };
        assert!(does(meal, 9));
        assert!(!does(meal, 1), "перехватил на ходу");
        assert!(does(Action::Talk(0, mate), 1) && !does(Action::Talk(hug, mate), 1));
        assert!(!does(Action::WarmUp, 9), "у кого дело, тот стоит");
        world.settlers[0].plan = [Action::Talk(0, mate)].into();
        world.settlers[0].pos = Hex::new(5, 0);
        assert!(!world.joins_the_seated(&world.settlers[0]), "далеко от огня");
    }

    #[test]
    fn two_who_talk_by_the_fire_sit_down_together() {
        let mut world = dusk();
        let (a, b) = (world.settlers[0].id, world.settlers[1].id);
        (world.settlers[0].plan, world.settlers[0].work) = ([Action::Talk(0, b)].into(), 1);
        world.settlers[1].listening = Some((a, world.tick + 40));
        let sit = |world: &World| [0, 1, 2].map(|i| world.joins_the_seated(&world.settlers[i]));
        assert_eq!(sit(&world), [true, true, false]);
        (world.settlers[1].plan, world.settlers[1].work) = ([Action::Cook].into(), 5);
        assert_eq!(sit(&world), [false; 3], "с занятым говорят стоя");
        world.settlers[1].goal = Goal::Gather(crate::Item::Wood(crate::Cut::Stick), Hex::new(4, 0));
        world.settlers[1].plan = [Action::Go { to: Hex::new(4, 0), reach: 1 }].into();
        assert_eq!(sit(&world), [true, true, false], "собрался уйти, но дослушает");
        world.settlers[1].plan.clear();
        world.settlers[1].pos = Hex::new(5, 0);
        assert_eq!(sit(&world), [false; 3], "далеко от огня");
    }

    #[test]
    fn sewing_and_whittling_is_done_sitting_by_the_fire() {
        let mut world = dusk();
        let does = |world: &mut World, action: Action, work| {
            (world.settlers[0].plan, world.settlers[0].work) = ([action].into(), work);
            world.joins_the_seated(&world.settlers[0])
        };
        for action in [Action::Sew(crate::Wear::Scarf), Action::Twist, Action::Bind, Action::Whittle, Action::Haft] {
            assert!(does(&mut world, action, 1) && !does(&mut world, action, 0), "{action:?}");
        }
        assert!(!does(&mut world, Action::Stretch, 9) && !does(&mut world, Action::Forge, 9));
        // Рядом с мастером присядут и поговорить.
        does(&mut world, Action::Whittle, 9);
        let id = world.settlers[0].id;
        (world.settlers[1].plan, world.settlers[1].work) = ([Action::Talk(0, id)].into(), 1);
        assert!(world.joins_the_seated(&world.settlers[1]));
        world.settlers[0].pos = Hex::new(5, 0);
        assert!(!does(&mut world, Action::Whittle, 9), "далеко от огня");
    }

    #[test]
    fn nobody_came_so_there_was_no_evening() {
        let mut world = dusk();
        world.open_evening(0);
        sit(&mut world, &[0]);
        pass(&mut world, WAIT + 2 * GLANCE);
        assert!(world.yard.evening.is_none() && world.stats.evenings == 0 && !world.settlers[0].mellow);
    }
}
