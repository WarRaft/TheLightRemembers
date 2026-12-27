//! Обычаи. Никто их не назначает: был повод, что-то сделали вместе, и на душе полегчало.
//! В следующий раз тянет сделать так же, и мало-помалу так становится заведено.
//!
//! Повод — то, что случается со всеми: отступил прилив, прошли поминки, вышел из тьмы новый человек,
//! растаяла тень. Что делать по этому поводу, каждый решает сам, а связывает одно с другим только тот,
//! кто был вместе с другими и кому стало легче. Помогло ли именно это, никто не проверяет.
//!
//! Кому в прошлый раз полегчало, тот и зовёт остальных: «давайте как тогда». Без зова каждый занят своим.
//! Новенький обычая не знает, но подсаживается к остальным и перенимает его на себе.
//! Повод прошёл, а обычай не сдержали — привычка слабеет, и со временем его забывают.

use crate::odds::Law;
use crate::settler::Settler;
use crate::social::PASTIMES;
use crate::{Action, Goal, Slots, World};

/// С такой привычки знают: так заведено. А слабее — просто вошло в привычку.
pub(crate) const KEPT: f32 = 0.5;
const HUNCH: f32 = 0.10;
/// Слабее этого привычка забыта.
const FORGOTTEN: f32 = 0.06;
/// Сколько тиков надо пробыть вместе, чтобы это запомнилось.
pub(crate) const TOGETHER: u32 = 35;
/// Рядом — это столько шагов.
pub(crate) const NEAR: u32 = 4;
/// Собираются у костра, а не где придётся.
pub(crate) const HOME: u32 = 6;
/// Насколько должно полегчать, чтобы это заметили, и от чего облегчение уже полное.
const RELIEF: f32 = 3.0;
const RELIEVED: f32 = 12.0;
/// Как часто смотрят, кто чем занят.
const GLANCE: u32 = 5;
/// Сколько сидят вместе по обычаю.
const SIT: u32 = 260;
const FEELING_TICKS: u64 = 1_500;

/// По какому поводу.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occasion {
    /// Тьма отступила.
    Ebb,
    /// Прошли поминки.
    Wake,
    /// Из тьмы вышел новый человек.
    Guest,
    /// Растаяла тень.
    Slain,
}

impl Occasion {
    pub fn label(self) -> &'static str {
        match self {
            Occasion::Ebb => "после прилива",
            Occasion::Wake => "после поминок",
            Occasion::Guest => "с новичком",
            Occasion::Slain => "когда растает тень",
        }
    }
}

/// Что делают вместе.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Meal,
    Song,
    Drum,
    Dance,
    Cup,
    Circle,
}

impl Way {
    pub const ALL: [Way; 6] = [Way::Meal, Way::Song, Way::Drum, Way::Dance, Way::Cup, Way::Circle];

    pub fn label(self) -> &'static str {
        match self {
            Way::Meal => "едят вместе",
            Way::Song => "поют",
            Way::Drum => "стучат",
            Way::Dance => "пляшут",
            Way::Cup => "пьют пенное",
            Way::Circle => "сидят все вместе",
        }
    }

    fn call(self) -> &'static str {
        match self {
            Way::Meal => "Поедим вместе, как всегда",
            Way::Song => "Споём, как у нас заведено",
            Way::Drum => "Постучим, как всегда?",
            Way::Dance => "А ну, в круг!",
            Way::Cup => "По кружке, как заведено",
            Way::Circle => "Посидим, как всегда",
        }
    }

    /// Зов к обряду.
    pub(crate) fn plea(self) -> &'static str {
        match self {
            Way::Song => "Споём духу, пусть хранит нас",
            Way::Drum => "Постучим, чтобы дух услышал",
            Way::Dance => "Спляшем духу, пусть хранит нас",
            _ => "Сядем вместе, попросим духа",
        }
    }

    /// Обычаем это ещё не стало: просто в прошлый раз было хорошо.
    fn again(self) -> &'static str {
        match self {
            Way::Meal => "Поедим вместе, как тогда?",
            Way::Song => "Споём? Как в прошлый раз",
            Way::Drum => "Постучим, как тогда?",
            Way::Dance => "Спляшем, как в прошлый раз?",
            Way::Cup => "По кружке, как тогда?",
            Way::Circle => "Посидим все вместе, как тогда?",
        }
    }

    /// Чем это желание исполняют.
    fn of(goal: Goal) -> Option<Way> {
        Some(match goal {
            Goal::Eat => Way::Meal,
            Goal::Chant(_) | Goal::Recall(_) => Way::Song,
            Goal::Drum | Goal::Join(_) => Way::Drum,
            Goal::Quaff => Way::Cup,
            Goal::Gathering | Goal::Tale(_) => Way::Circle,
            Goal::Pastime(p) if PASTIMES[p as usize].verb == "петь" => Way::Song,
            Goal::Pastime(p) if PASTIMES[p as usize].verb == "плясать" => Way::Dance,
            _ => return None,
        })
    }

    /// Занят ли этим человек прямо сейчас.
    pub(crate) fn seen(s: &Settler) -> Option<Way> {
        if matches!(s.doing(Slots::HEAD), Some(Action::Eat(_))) {
            return Some(Way::Meal);
        }
        if s.work == 0 {
            return None;
        }
        match s.plan.front()? {
            // По дороге к делу ещё не заняты им.
            Action::Pastime(_)
            | Action::Recall(_)
            | Action::Tale(_)
            | Action::Drum(_)
            | Action::Quaff(_)
            | Action::Linger => Way::of(s.goal),
            _ => (matches!(s.goal, Goal::Chant(_)) && s.singing().is_some()).then_some(Way::Song),
        }
    }

    /// Занятие от скуки, которым обычай можно сдержать всегда, даже если ничего другого нет под рукой.
    fn pastime(self) -> Option<Goal> {
        let verb = match self {
            Way::Song => "петь",
            Way::Dance => "плясать",
            _ => return None,
        };
        PASTIMES.iter().position(|p| p.verb == verb).map(|p| Goal::Pastime(p as u8))
    }
}

/// Привычка одного человека.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habit {
    pub occasion: Occasion,
    pub way: Way,
    /// 0..1: от первого раза до «иначе и быть не может».
    pub(crate) grip: f32,
}

/// Повод, который ещё не остыл.
#[derive(Clone, Debug)]
pub(crate) struct Moment {
    pub occasion: Occasion,
    pub since: u64,
    pub until: u64,
    /// Кто чем был занят вместе с другими.
    shared: Vec<Shared>,
    /// Кто и на что позвал остальных.
    call: Option<(u32, Way)>,
    /// Уже отметили, что обычай сдержали.
    kept: bool,
}

/// Сколько тиков человек делал это с другими, как тяжело ему было вначале и как легко стало потом.
#[derive(Clone, Copy, Debug)]
struct Shared {
    who: u32,
    way: Way,
    ticks: u32,
    before: f32,
    eased: f32,
}

impl Moment {
    /// Чем человек был занят с другими дольше всего, если успел по-настоящему.
    fn deed_of(&self, id: u32) -> Option<Shared> {
        let mine = self.shared.iter().filter(|x| x.who == id && x.ticks >= TOGETHER);
        mine.max_by_key(|x| x.ticks).copied()
    }
}

impl Settler {
    /// Самая крепкая привычка на этот случай.
    pub(crate) fn habit(&self, occasion: Occasion) -> Option<Habit> {
        let mine = self.habits.iter().filter(|h| h.occasion == occasion);
        mine.max_by(|a, b| a.grip.total_cmp(&b.grip)).copied()
    }

    /// Знает ли, что так заведено.
    pub fn keeps(&self, occasion: Occasion, way: Way) -> bool {
        self.habits.iter().any(|h| (h.occasion, h.way) == (occasion, way) && h.grip >= KEPT)
    }

    /// Что для него заведено, а что только входит в привычку.
    pub fn customs(&self) -> impl Iterator<Item = (&'static str, Habit)> + '_ {
        self.habits.iter().filter(|h| h.grip >= HUNCH).map(|h| {
            let verdict = if h.grip >= KEPT { "Заведено" } else { "Привычка" };
            (verdict, *h)
        })
    }

    /// Насколько тяжело: плохое настроение, напряжение и одиночество вместе.
    fn burden(&self) -> f32 {
        100.0 - self.mood() + 0.5 * self.strain + 0.3 * self.loneliness
    }

    /// Полегчало после того, что делали вместе: привычка крепнет, а другие на тот же случай уступают.
    fn take_to(&mut self, occasion: Occasion, way: Way, by: f32) {
        for h in self.habits.iter_mut().filter(|h| h.occasion == occasion && h.way != way) {
            h.grip *= 1.0 - 0.5 * by;
        }
        match self.habits.iter_mut().find(|h| (h.occasion, h.way) == (occasion, way)) {
            Some(h) => h.grip += by * (1.0 - h.grip),
            None => self.habits.push(Habit { occasion, way, grip: by }),
        }
    }
}

impl World {
    /// Обычаи, которые держатся в поселении: знает хотя бы половина и не меньше двоих.
    pub fn customs(&self) -> &[(Occasion, Way)] {
        &self.customs
    }

    /// Случилось то, что касается всех.
    pub(crate) fn mark(&mut self, occasion: Occasion) {
        // Гость приходит с отливом, и важнее гость.
        if self.moment.as_ref().is_some_and(|m| m.since != self.tick) {
            self.close_moment(false);
        }
        let until = self.tick + self.law(Law::MomentLasts) as u64;
        self.moment = Some(Moment { occasion, since: self.tick, until, shared: Vec::new(), call: None, kept: false });
    }

    /// Пока повод не остыл, замечают, кто чем занят вместе.
    pub(crate) fn observe(&mut self) {
        let Some(m) = &self.moment else { return };
        if self.is_high() {
            // Снова навалилась тьма: не до обычаев, и никто не виноват.
            return self.close_moment(false);
        }
        if self.tick >= m.until {
            return self.close_moment(true);
        }
        if !self.tick.is_multiple_of(GLANCE as u64) {
            return;
        }
        let busy: Vec<(usize, Way)> = (0..self.settlers.len())
            .filter(|&i| !self.settlers[i].asleep() && self.settlers[i].pos.distance(self.yard.pos) <= HOME)
            .filter_map(|i| Some((i, Way::seen(&self.settlers[i])?)))
            .collect();
        let with = |&(i, way): &(usize, Way)| {
            let near = |j: usize| self.settlers[i].pos.distance(self.settlers[j].pos) <= NEAR;
            busy.iter().any(|&(j, w)| j != i && w == way && near(j))
        };
        let together: Vec<(usize, Way)> = busy.iter().copied().filter(with).collect();
        let Some(mut m) = self.moment.take() else { return };
        for &(i, way) in &together {
            let (who, before) = (self.settlers[i].id, self.settlers[i].burden());
            match m.shared.iter_mut().find(|x| (x.who, x.way) == (who, way)) {
                Some(x) => x.ticks += GLANCE,
                None => m.shared.push(Shared { who, way, ticks: GLANCE, before, eased: before }),
            }
            if !m.kept && self.settlers[i].keeps(m.occasion, way) {
                m.kept = true;
                self.log(format!("Как заведено, {} {}", m.occasion.label(), way.label()));
            }
        }
        // Радость приходит, когда дело сделано, и потом гаснет: помнится, как хорошо было.
        for x in &mut m.shared {
            if let Some(s) = self.settlers.iter().find(|s| s.id == x.who) {
                x.eased = x.eased.min(s.burden());
            }
        }
        if m.call.is_none()
            && let Some((i, way)) = self.caller(m.occasion)
        {
            m.call = Some((self.settlers[i].id, way));
            let line = if self.settlers[i].keeps(m.occasion, way) { way.call() } else { way.again() };
            self.settlers[i].speech = Some((line, self.tick + 60));
        }
        self.moment = Some(m);
    }

    /// Кто зовёт остальных: тот, кому это помнится лучше всех, если есть кого звать и он сам свободен.
    fn caller(&self, occasion: Occasion) -> Option<(usize, Way)> {
        let free = |s: &Settler| {
            !s.asleep() && s.carry.is_none() && self.is_safe(s.pos) && s.pos.distance(self.yard.pos) <= HOME
        };
        let ready = |i: &usize| {
            let s = &self.settlers[*i];
            free(s) && self.settlers.iter().any(|o| o.id != s.id && free(o) && !self.avoids(s, o.id))
        };
        let recalls = |i: usize| {
            let h = self.settlers[i].habit(occasion).filter(|h| h.grip >= HUNCH)?;
            self.custom_goal(&self.settlers[i], h.way)?;
            Some((i, h))
        };
        let best = (0..self.settlers.len()).filter(ready).filter_map(recalls);
        best.max_by(|a, b| a.1.grip.total_cmp(&b.1.grip)).map(|(i, h)| (i, h.way))
    }

    /// Повод остыл: каждый запоминает, стало ли ему легче. `missed` — было ли время сдержать обычай.
    fn close_moment(&mut self, missed: bool) {
        let Some(m) = self.moment.take() else { return };
        let (takes, fades) = (self.law(Law::HabitTakes), self.law(Law::HabitFades));
        let until = self.tick + FEELING_TICKS;
        let mut kept = false;
        for s in &mut self.settlers {
            if let Some(Shared { way, before, eased, .. }) = m.deed_of(s.id) {
                if s.keeps(m.occasion, way) {
                    kept = true;
                    s.feel(("всё как заведено", 6.0), until);
                }
                let relief = before - eased;
                if relief >= RELIEF {
                    s.take_to(m.occasion, way, takes * (relief / RELIEVED).clamp(0.4, 1.0));
                }
            } else if missed && !s.asleep() {
                if s.habits.iter().any(|h| h.occasion == m.occasion && h.grip >= KEPT) {
                    s.feel(("обычай не сдержали", -3.0), until);
                }
                for h in s.habits.iter_mut().filter(|h| h.occasion == m.occasion) {
                    h.grip *= 1.0 - fades;
                }
            }
            s.habits.retain(|h| h.grip >= FORGOTTEN);
        }
        self.stats.kept += kept as u32;
        self.settle_customs();
    }

    /// Что из привычек стало общим, а что забыли.
    fn settle_customs(&mut self) {
        let holders = |o, w| self.settlers.iter().filter(|s| s.keeps(o, w)).count();
        let (mut fresh, mut gone) = (Vec::new(), Vec::new());
        for occasion in [Occasion::Ebb, Occasion::Wake, Occasion::Guest, Occasion::Slain] {
            for way in Way::ALL {
                let (n, known) = (holders(occasion, way), self.customs.contains(&(occasion, way)));
                if !known && n >= 2 && n * 2 >= self.settlers.len() {
                    fresh.push((occasion, way));
                } else if known && n == 0 {
                    gone.push((occasion, way));
                }
            }
        }
        for (o, w) in fresh {
            self.customs.push((o, w));
            self.stats.customs += 1;
            self.log(format!("Так повелось: {} {}", o.label(), w.label()));
        }
        for (o, w) in gone {
            self.customs.retain(|&c| c != (o, w));
            self.stats.dropped += 1;
            self.log(format!("Обычай забыт: {} больше не {}", o.label(), w.label()));
        }
    }

    /// К чему сейчас зовёт обычай и насколько сильно: свой или тот, что на глазах держат другие.
    fn called_to(&self, s: &Settler) -> Option<(Way, f32)> {
        let m = self.moment.as_ref()?;
        if m.deed_of(s.id).is_some() {
            return None;
        }
        let own = s.habit(m.occasion).filter(|h| h.grip >= HUNCH);
        // Позвали — откликаются, и тем охотнее, чем роднее зовущий и чем самому тоскливее.
        if let Some((who, way)) = m.call
            && (who == s.id || !self.avoids(s, who))
        {
            let grip = s.habits.iter().find(|h| (h.occasion, h.way) == (m.occasion, way)).map_or(0.0, |h| h.grip);
            let warm = match who == s.id {
                true => 0.3,
                false => 0.15 + 0.15 * s.loneliness / 100.0 + 0.1 * self.bond(s.id, who).max(0.0) / 100.0,
            };
            return Some((way, warm + 0.4 * grip));
        }
        let own = own.map(|h| (h.way, 0.1 + 0.4 * h.grip));
        // Кто своего обычая не знает, глядит на тех, кто знает.
        let shown = || {
            let keeper = |o: &&Settler| o.id != s.id && o.pos.distance(s.pos) <= HOME && !self.avoids(s, o.id);
            let way = |o: &Settler| Way::seen(o).filter(|&w| o.keeps(m.occasion, w));
            self.settlers.iter().filter(keeper).find_map(way).map(|w| (w, 0.3))
        };
        own.or_else(shown)
    }

    /// Обычай тянет к тому, что делали в прошлый раз. Нужду он не перевешивает.
    pub(crate) fn weigh_custom(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.is_high() || s.carry.is_some() || s.fatigue > 85.0 || self.on_watch(s.id) {
            return;
        }
        let Some((way, pull)) = self.called_to(s) else { return };
        let starved = s.hunger > 75.0 && way != Way::Meal;
        if starved {
            return;
        }
        let quiet = matches!(way, Way::Meal | Way::Circle | Way::Cup);
        if !quiet && self.would_disturb(s) {
            return;
        }
        for o in options.iter_mut().filter(|o| Way::of(o.0) == Some(way) && o.1 < 1.0) {
            o.1 += pull;
        }
        let listed = options.iter().any(|o| Way::of(o.0) == Some(way));
        if let Some(goal) = self.custom_goal(s, way).filter(|_| !listed) {
            options.push((goal, 0.12 + pull));
        }
    }

    /// Чем сейчас можно сдержать обычай.
    fn custom_goal(&self, s: &Settler, way: Way) -> Option<Goal> {
        match way {
            Way::Circle => Some(Goal::Gathering),
            // Есть садятся, если хоть немного голодны и еды хватит на всех.
            Way::Meal => {
                let enough = self.meals() >= self.settlers.len() as f32;
                (s.hunger > 18.0 && s.side.is_none() && !self.leaves_last(s) && enough && self.food_for(s).is_some())
                    .then_some(Goal::Eat)
            }
            Way::Cup => self.cup().map(|_| Goal::Quaff),
            // Кто не умеет стучать, того учит сам стук: берутся за то, что под рукой.
            Way::Drum => s.tune.is_some().then_some(Goal::Drum),
            Way::Song | Way::Dance => way.pastime(),
        }
    }

    /// Сидит ли по обычаю: ждёт остальных, но не вечно.
    pub(crate) fn sits_by_custom(&self, i: usize, work: u32) -> bool {
        let s = &self.settlers[i];
        let sat = |m: &Moment| m.shared.iter().any(|x| (x.who, x.way) == (s.id, Way::Circle));
        work < SIT && (self.called_to(s).is_some_and(|c| c.0 == Way::Circle) || self.moment.as_ref().is_some_and(sat))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hex;

    /// Трое у костра, и тьма только что отступила.
    fn three() -> World {
        let mut world = World::new(3);
        world.settlers.truncate(3);
        for (s, pos) in world.settlers.iter_mut().zip(Hex::ORIGIN.neighbors()) {
            s.pos = pos;
        }
        world
    }

    /// Повод прошёл: эти сидели вместе, и к концу на душе стало вот так.
    fn pass(world: &mut World, sat: &[usize], after: f32) {
        world.tick += 10;
        world.mark(Occasion::Ebb);
        for (i, s) in world.settlers.iter_mut().enumerate() {
            s.strain = 60.0;
            let sits = sat.contains(&i);
            (s.goal, s.work) = (if sits { Goal::Gathering } else { Goal::Idle }, sits as u32);
            s.plan = if sits { [Action::Linger].into() } else { Default::default() };
        }
        let until = world.moment.as_ref().unwrap().until;
        while world.tick < until {
            world.tick += 1;
            if world.tick + 100 == until {
                world.settlers.iter_mut().for_each(|s| s.strain = after);
            }
            world.observe();
        }
        assert!(world.moment.is_none());
    }

    #[test]
    fn what_helped_together_becomes_a_custom_and_neglect_wears_it_off() {
        let mut world = three();
        let ways = |w: &World| w.customs().to_vec();
        pass(&mut world, &[0, 1], 0.0);
        // С одного раза обычаем не становится, а кто сидел в стороне, ничего не запомнил.
        assert!(ways(&world).is_empty() && world.settlers[0].habit(Occasion::Ebb).is_some());
        assert!(world.settlers[2].habits.is_empty());
        for _ in 0..8 {
            pass(&mut world, &[0, 1], 0.0);
        }
        assert_eq!(ways(&world), [(Occasion::Ebb, Way::Circle)]);
        assert!(
            world.stats.customs == 1 && world.stats.kept > 0 && world.settlers[0].keeps(Occasion::Ebb, Way::Circle)
        );
        // Забросили — и со временем забыли.
        for _ in 0..80 {
            pass(&mut world, &[], 0.0);
        }
        assert!(ways(&world).is_empty() && world.stats.dropped == 1 && world.settlers[0].habits.is_empty());
    }

    #[test]
    fn no_relief_or_no_company_makes_no_custom() {
        let mut world = three();
        for _ in 0..8 {
            pass(&mut world, &[0, 1], 60.0);
            pass(&mut world, &[2], 0.0);
        }
        assert!(world.settlers.iter().all(|s| s.habits.is_empty()) && world.customs().is_empty());
    }

    #[test]
    fn who_remembers_calls_and_the_newcomer_comes() {
        let mut world = three();
        for _ in 0..6 {
            pass(&mut world, &[0, 1], 0.0);
        }
        world.tick += 5 - world.tick % 5;
        let pull = |w: &World, i: usize| {
            let mut options = Vec::new();
            w.weigh_custom(i, &mut options);
            options.first().map(|o: &(Goal, f32)| (o.0, o.1))
        };
        // Без повода обычай никуда не тянет.
        assert_eq!(pull(&world, 0), None);
        for s in &mut world.settlers {
            (s.goal, s.plan, s.work, s.hunger) = (Goal::Idle, Default::default(), 0, 10.0);
        }
        world.mark(Occasion::Ebb);
        assert_eq!(pull(&world, 2), None);
        world.observe();
        assert!(world.moment.as_ref().unwrap().call.is_some_and(|c| c.1 == Way::Circle && c.0 != world.settlers[2].id));
        let (own, new) = (pull(&world, 0).unwrap(), pull(&world, 2).unwrap());
        assert!(own.0 == Goal::Gathering && new.0 == Goal::Gathering && own.1 > new.1);
        // Голод и новый прилив важнее любого обычая.
        world.settlers[2].hunger = 90.0;
        assert_eq!(pull(&world, 2), None);
        world.sea.tide = crate::Tide::High;
        assert_eq!(pull(&world, 0), None);
        world.observe();
        assert!(world.moment.is_none() && world.settlers[0].keeps(Occasion::Ebb, Way::Circle));
    }
}
