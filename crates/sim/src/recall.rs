//! Песни павших у огня. Как поёт сосед, запоминается само: слышали его за работой, под стук —
//! и напев остался в памяти. Когда человека не станет, его песню поют у костра.
//!
//! Поют её такой, какой помнят, и не переделывают: свои напевы меняются, а эта нет. Кто подсел
//! и подпевал, тот уносит её с собой, даже если человека не застал. Если такой песни никто
//! не слышал, поют ту, что сложили у столбика.
//!
//! Запевают не просто так: вернулся от столбика, и человек не идёт из головы, или все сидят вечером у огня,
//! или самому одиноко. Песню, которой у огня ещё
//! не было, хочется спеть сильнее. Если рядом спят или видна тень, а шума боятся, поют вполголоса. Кто сидит
//! без дела, подсаживается охотно, а занятого певец ждёт и поёт круг за кругом. Не с кем спеть и некому помнить —
//! песни больше нет.

use crate::odds::Law;
use crate::omen::Rite;
use crate::rhythm::BAR;
use crate::song::{Melody, Song, Theme};
use crate::{Action, Goal, Settler, World, noise};

/// Сколько тиков поют у огня.
pub(crate) const RECALL_TICKS: u32 = 10 * BAR;
/// Сколько кругов надо услышать, чтобы напев запомнился.
const FAMILIAR: u32 = 6;
/// Сколько своих должно быть рядом, чтобы запеть: песню поют для кого-то, но хватит и одного.
const COMPANY: usize = 1;
/// Начатую песню мелкие дела не перебивают, только беда.
const ENGROSSED: f32 = 0.9;
/// На общем вечере сперва поминают, а потом рассказывают.
const EVENING: f32 = 0.2;
/// Насколько тянет запеть после столбика.
const FROM_GRAVE: f32 = 0.25;
/// Песню, которую у огня ещё ни разу не пели, хочется спеть сильнее: её пора вернуть.
const UNSUNG: f32 = 0.2;
/// За сколько шагов слышно, что запели, и откуда подсаживаются.
const EARSHOT: u32 = 8;
/// Насколько охотнее подсаживается тот, кто и так сидит без дела: петь лучше, чем молчать рядом.
const AT_LEISURE: f32 = 0.35;
/// До какого тика песни ещё подсаживаются.
const LATE: u32 = RECALL_TICKS * 2 / 3;
/// Пока ждут остальных, круги повторяют: дойдя до одного, возвращаются к другому.
const ROUND_END: u32 = 6 * BAR;
const ROUND_START: u32 = 3 * BAR;
/// Кто спит в стольких шагах, при том поют вполголоса.
const BESIDE: u32 = 6;
/// Подпевая, запоминают быстрее.
const LEARNED: u32 = 4;
/// Как часто у костра вспоминают песней, и как долго не повторяют одну и ту же.
const REST: u64 = 3_000;
const AGAIN: u64 = 9_000;
const FEELING_TICKS: u64 = 2_000;

/// Чужая песня в памяти.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Refrain {
    /// Чья она.
    pub who: u32,
    pub melody: Melody,
    pub theme: Theme,
    /// Так этот человек пел сам. Иначе её сложили о нём у столбика.
    pub own: bool,
    /// Сколько кругов слышали.
    pub heard: u32,
}

impl Settler {
    /// Песня, которая помнит этого человека: сперва его собственная, потом сложенная о нём.
    pub(crate) fn refrain(&self, who: u32) -> Option<Refrain> {
        let known = self.refrains.iter().filter(|r| r.who == who && r.heard >= FAMILIAR);
        known.max_by_key(|r| r.own).copied()
    }

    /// Что этот человек поёт о нём прямо сейчас: выученное или подхваченное.
    pub(crate) fn recalled(&self, who: u32) -> Option<Refrain> {
        self.learning.filter(|r| r.who == who).or_else(|| self.refrain(who))
    }

    fn keep(&mut self, r: Refrain) {
        match self.refrains.iter_mut().find(|x| (x.who, x.own) == (r.who, r.own)) {
            Some(x) => *x = Refrain { heard: x.heard.max(r.heard), ..r },
            None => self.refrains.push(r),
        }
    }

    /// Услышать круг чужого напева. Помнится то, как пели в последний раз.
    pub(crate) fn catch_refrain(&mut self, who: u32, song: Song) {
        let heard = self.refrains.iter().find(|r| r.who == who && r.own).map_or(0, |r| r.heard) + 1;
        self.keep(Refrain { who, melody: song.melody, theme: song.theme, own: true, heard });
    }

    /// Запомнить песню, сложенную о погибшем.
    pub(crate) fn keep_lament(&mut self, who: u32, melody: Melody, name: &'static str) {
        self.keep(Refrain { who, melody, theme: Theme::Fallen(name), own: false, heard: FAMILIAR });
    }
}

impl World {
    /// Кого из погибших этот человек помнит песней.
    pub fn sung_names(&self, s: &Settler) -> Vec<&'static str> {
        self.fallen.iter().filter(|f| s.refrain(f.id).is_some()).map(|f| f.name).collect()
    }

    /// Помнит ли кто-нибудь, как этот человек пел сам.
    pub fn still_sung(&self, id: u32) -> bool {
        self.settlers.iter().any(|s| s.refrain(id).is_some_and(|r| r.own))
    }

    /// Кто сейчас поёт песню этого человека у того же огня, что и `i`. Первый ведёт. У другого костра свой круг.
    pub(crate) fn circle(&self, i: usize, id: u32) -> Vec<usize> {
        let fire = self.settlers[i].hearth;
        let sings = |s: &Settler| s.hearth == fire && s.plan.front() == Some(&Action::Recall(id)) && s.work > 0;
        (0..self.settlers.len()).filter(|&j| sings(&self.settlers[j])).collect()
    }

    /// Поют ли сейчас у огня о ком-то или собираются.
    pub(crate) fn recalling(&self) -> bool {
        self.settlers.iter().any(|s| matches!(s.goal, Goal::Recall(_)))
    }

    /// Спит ли кто-нибудь рядом или страшно приманить тень: тогда поют вполголоса.
    fn sings_low(&self, s: &Settler) -> bool {
        let wary = s.believes(Rite::NoiseLures) && self.shade_in_sight(s.pos);
        wary || self.settlers.iter().any(|o| o.id != s.id && o.asleep() && o.pos.distance(s.pos) <= BESIDE)
    }

    /// Может ли `o` подсесть к `s`, если тот запоёт: живёт у того же костра, не спит, не ложится и не уходит в темноту.
    fn may_join(&self, s: &Settler, o: &Settler) -> bool {
        let leaving = matches!(o.goal, Goal::Sleep | Goal::Explore(..) | Goal::Break(_));
        o.hearth == s.hearth && !o.asleep() && !leaving && self.is_safe(o.pos) && !self.on_watch(o.id)
    }

    /// Стоит ли спеть ещё круг: кто-то уже идёт к огню, или поют в одиночку, а рядом есть кому подсесть.
    fn sings_on(&self, i: usize, id: u32) -> bool {
        let began = self.fallen_by_id(id).and_then(|f| f.sung_at);
        if began.is_none_or(|at| self.tick >= at + self.law(Law::SongWaits) as u64) {
            return false;
        }
        let circle = self.circle(i, id);
        let me = &self.settlers[i];
        let alone = circle.iter().all(|&j| j == i);
        let others = self.settlers.iter().enumerate().filter(|(j, _)| *j != i && !circle.contains(j));
        let near = |o: &Settler| o.pos.distance(me.pos) <= EARSHOT;
        others.into_iter().any(|(_, o)| {
            let coming = o.goal == Goal::Recall(id) && o.hearth == me.hearth;
            coming || alone && near(o) && self.may_join(me, o)
        })
    }

    /// Нельзя ли здесь петь даже вполголоса.
    fn must_be_silent(&self, s: &Settler) -> bool {
        self.would_disturb(s) && (self.would_disturb_waking(s) || self.hum_wakes(s))
    }

    /// Тихо у костра, и кто-то вспоминает песню того, кого нет. Остальные подсаживаются.
    pub(crate) fn weigh_recall(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.is_high() || s.carry.is_some() || s.hunger > 75.0 || self.cry_from_dark() {
            return;
        }
        if let Goal::Recall(_) = s.goal {
            return options.push((s.goal, ENGROSSED));
        }
        if s.fatigue > 80.0 {
            return;
        }
        // Подпевают и те, кто песни не знает. К концу уже не подсаживаются.
        let sung = self.settlers.iter().find_map(|o| match (o.goal, o.plan.front()) {
            (Goal::Recall(id), Some(Action::Recall(_))) if (1..LATE).contains(&o.work) => {
                (o.hearth == s.hearth && o.pos.distance(s.pos) <= EARSHOT).then_some(id)
            }
            _ => None,
        });
        if let Some(id) = sung {
            let dear = self.bond(s.id, id).max(0.0) / 100.0;
            let idle = matches!(s.goal, Goal::Idle | Goal::Gathering | Goal::Pastime(_) | Goal::Drum | Goal::Join(_));
            let leisure = if idle { AT_LEISURE } else { 0.0 };
            let pull = 0.52 + leisure + 0.25 * dear + 0.15 * s.loneliness / 100.0 + 0.15 * s.boredom / 100.0;
            return options.push((Goal::Recall(id), pull));
        }
        let loud = |g: Goal| matches!(g, Goal::Drum | Goal::Recall(_) | Goal::Tale(_));
        let last = self.fallen.iter().filter_map(|f| f.sung_at).max();
        if self.settlers.iter().any(|o| loud(o.goal))
            || last.is_some_and(|at| self.tick < at + REST)
            || self.must_be_silent(s)
        {
            return;
        }
        // Вспоминают после поминок: у свежей утраты своя песня, у столбика.
        let due = |f: &&crate::Fallen| {
            // Оборванную песню не считают спетой: переждали беду и поют снова.
            let pause = if f.sung { AGAIN } else { REST };
            f.mourned && self.tick > f.at + REST && f.sung_at.is_none_or(|at| self.tick > at + pause)
        };
        let known = self.fallen.iter().filter(due).filter(|f| s.refrain(f.id).is_some());
        let liking = |f: &crate::Fallen| {
            let whim = noise::hash01(self.seed ^ 521, s.id as i64, f.id as i64, (self.tick / 1_000) as i64);
            self.bond(s.id, f.id) / 100.0 + 0.5 * whim
        };
        let Some(f) = known.max_by(|a, b| liking(a).total_cmp(&liking(b))) else { return };
        let near = |o: &Settler| o.id != s.id && self.may_join(s, o) && o.pos.distance(s.pos) <= EARSHOT;
        // Песню поют для кого-то: чем больше своих рядом, тем охотнее. Когда все разошлись, её берегут.
        let company = self.settlers.iter().filter(|o| near(o)).count().min(4);
        if company < COMPANY.min(self.folk() - 1) {
            return;
        }
        let dear = self.bond(s.id, f.id).max(0.0) / 100.0;
        let calm = 0.18 + 0.05 * company as f32 + 0.20 * dear + 0.10 * s.ardour;
        let longing = 0.15 * s.loneliness / 100.0 + 0.25 * s.boredom / 100.0;
        // Был у столбика — и человек не идёт из головы.
        let lingers = self.law(Law::GraveLingers) as u64;
        let grave = if s.visited_at.is_some_and(|at| self.tick <= at + lingers) { FROM_GRAVE } else { 0.0 };
        let unsung = if f.sung { 0.0 } else { UNSUNG };
        let evening = if self.yard.evening.is_some() { EVENING } else { 0.0 };
        options.push((Goal::Recall(f.id), calm + longing + grave + evening + unsung));
    }

    /// Петь у огня. Подсевший вступает с той же доли и подхватывает то, что поют.
    pub(crate) fn recall(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let lead = self.circle(i, id).into_iter().find(|&j| j != i);
        if *work == 0 {
            let Some(k) = self.fallen.iter().position(|f| f.id == id) else { return Some(false) };
            let mine = self.settlers[i].refrain(id);
            let led = lead.and_then(|j| self.settlers[j].recalled(id));
            // Подсесть хотели, а песня уже кончилась.
            if led.is_none() && self.fallen[k].sung_at.is_some_and(|at| self.tick < at + REST) {
                return Some(false);
            }
            let Some(refrain) = led.or(mine) else { return Some(false) };
            let line = match (led.is_some(), mine.is_some()) {
                (false, _) => "Помните эту песню?",
                (true, true) => "Помню…",
                (true, false) => "Чья это песня?",
            };
            self.settlers[i].speech = Some((line, self.tick + 40));
            if led.is_none() {
                self.fallen[k].sung_at = Some(self.tick);
                self.stats.recalls += 1;
                let (singer, name) = (self.settlers[i].name, self.fallen[k].name);
                self.log(match refrain.own {
                    true => format!("{singer} поёт у огня песню, которая помнит имя: {name}"),
                    false => format!("{singer} поёт у огня песню в память: {name}"),
                });
            }
            // Поют одно и то же, и своё воспоминание поправляют по общему.
            self.settlers[i].learning = mine.is_none().then_some(Refrain { heard: 0, ..refrain });
            if mine.is_some() {
                self.settlers[i].keep(refrain);
            }
            *work = lead.map_or(1, |j| self.in_step(i, j).max(1));
        } else {
            let first = self.circle(i, id).first().copied().filter(|&j| j != i);
            *work = first.map_or(*work + 1, |j| self.in_step(i, j));
            if first.is_none() && *work == 2 * BAR {
                let line = self.settlers[i].recalled(id).map(|r| r.theme.line());
                self.settlers[i].speech = line.map(|l| (l, self.tick + 2 * BAR as u64));
            }
            if *work == ROUND_END && self.sings_on(i, id) {
                *work = ROUND_START;
            }
        }
        if *work == 1 || work.is_multiple_of(BAR) {
            self.settlers[i].undertone = self.sings_low(&self.settlers[i]);
        }
        if work.is_multiple_of(BAR) {
            let s = &mut self.settlers[i];
            s.hush = (s.hush - 5.0).max(0.0);
            s.boredom = (s.boredom - 3.0).max(0.0);
            // Кто песни не знал, тот через несколько кругов уже знает.
            if let Some(mut r) = s.learning.take() {
                r.heard += 1;
                if r.heard < LEARNED {
                    s.learning = Some(r);
                } else {
                    s.keep(Refrain { heard: FAMILIAR, ..r });
                    let (pupil, name) = (s.name, self.fallen_by_id(id).map_or("", |f| f.name));
                    self.stats.handed += 1;
                    self.log(format!("{pupil} запоминает песню, которая помнит имя: {name}"));
                }
            }
        }
        if *work < RECALL_TICKS {
            return None;
        }
        self.sung_through(i, id);
        Some(true)
    }

    /// Допели. Горе легчает, а спевшие вместе становятся ближе.
    fn sung_through(&mut self, i: usize, id: u32) {
        let me = self.settlers[i].id;
        let company: Vec<u32> =
            self.circle(i, id).into_iter().filter(|&j| j != i).map(|j| self.settlers[j].id).collect();
        for &other in &company {
            self.change_bond(me, other, 1.5);
        }
        let knew = self.bond(me, id) != 0.0;
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        if let Some(f) = self.fallen.iter_mut().find(|f| f.id == id) {
            (f.sung_at, f.sung) = (Some(now), true);
        }
        let s = &mut self.settlers[i];
        for m in s.moodlets.iter_mut().filter(|m| m.label == "утрата") {
            m.value *= 0.6;
        }
        s.strain = (s.strain - if knew { 6.0 } else { 3.0 }).max(0.0);
        s.loneliness = (s.loneliness - if company.is_empty() { 8.0 } else { 25.0 }).max(0.0);
        s.sang_at = Some(now);
        s.feel(
            if knew {
                ("голос, который помнят", 9.0)
            } else {
                ("песня тех, кто был до нас", 5.0)
            },
            until,
        );
    }

    /// Вместе с человеком могла уйти и песня, которую больше никто не помнил.
    pub(crate) fn songs_lost(&mut self, dead: &Settler) {
        let gone = |f: &&crate::Fallen| dead.refrain(f.id).is_some_and(|r| r.own) && !self.still_sung(f.id);
        let names: Vec<&str> = self.fallen.iter().filter(gone).map(|f| f.name).collect();
        for name in names {
            self.stats.silenced += 1;
            self.log(format!("Песню, которая помнила имя {name}, больше никто не знает"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hex;
    use crate::evening::Evening;

    /// Двое у костра, и первый помнит песню третьего, которого уже нет.
    fn bereaved() -> (World, u32) {
        let mut world = World::new(1);
        world.settlers.truncate(3);
        world.enlighten();
        for (k, s) in world.settlers.iter_mut().enumerate() {
            (s.pos, s.carry, s.hunger, s.fatigue) = (Hex::new(1, k as i32 - 1), None, 0.0, 0.0);
            (s.boredom, s.loneliness) = (0.0, 0.0);
            s.promises.clear();
        }
        let dead = world.settlers.pop().unwrap();
        let (gone, name) = (dead.id, dead.name);
        world.settlers[0].keep_lament(gone, Melody { notes: [1, 2, 3, 0, 1, 2, 3, 1] }, name);
        world.mourn(dead);
        (world.fallen[0].mourned, world.tick) = (true, world.tick + 2 * REST);
        world.relight();
        (world, gone)
    }

    fn pull(world: &World) -> Option<f32> {
        let mut options = vec![];
        world.weigh_recall(0, &mut options);
        options.first().map(|o| o.1)
    }

    #[test]
    fn a_visit_to_the_grave_and_a_common_evening_call_for_the_song() {
        let (mut world, _) = bereaved();
        let plain = pull(&world).expect("хватит и одного слушателя");
        world.settlers[0].visited_at = Some(world.tick);
        assert!(pull(&world).unwrap() > plain + 0.2);
        world.tick += Law::GraveLingers.range().1 as u64 + 1;
        assert!((pull(&world).unwrap() - plain).abs() < 0.1, "отлегло");
        world.yard.evening = Some(Evening { since: world.tick, until: world.tick + 900, came: vec![] });
        assert!(pull(&world).unwrap() > plain + 0.1);
        world.settlers[1].pos = Hex::new(30, 0);
        assert_eq!(pull(&world), None, "петь некому");
    }

    /// Первый уже поёт, а второй слышит.
    fn begun() -> (World, u32) {
        let (mut world, gone) = bereaved();
        (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Recall(gone), [Action::Recall(gone)].into());
        world.fallen[0].sung_at = Some(world.tick);
        world.settlers[0].work = BAR;
        (world, gone)
    }

    #[test]
    fn whoever_sits_idle_joins_the_singer_sooner_than_the_busy() {
        let (mut world, gone) = begun();
        let mut pull = |goal| {
            world.settlers[1].goal = goal;
            let mut options = vec![];
            world.weigh_recall(1, &mut options);
            assert_eq!(options[0].0, Goal::Recall(gone));
            options[0].1
        };
        assert!(pull(Goal::Gathering) > pull(Goal::Cook) + 0.3);
    }

    #[test]
    fn each_fire_has_its_own_circle() {
        let (mut world, gone) = begun();
        world.settlers[1].hearth = Hex::new(13, 0);
        let mut options = vec![];
        world.weigh_recall(1, &mut options);
        assert!(options.is_empty(), "поют у чужого огня");
        (world.settlers[1].goal, world.settlers[1].plan) = (Goal::Recall(gone), [Action::Recall(gone)].into());
        world.settlers[1].work = 5;
        assert_eq!((world.circle(0, gone), world.circle(1, gone)), (vec![0], vec![1]));
    }

    #[test]
    fn they_sit_down_in_a_ring_by_the_fire() {
        let (mut world, gone) = begun();
        world.settlers[1].pos = Hex::new(3, 0);
        let plan = world.plan(&world.settlers[1], Goal::Recall(gone)).unwrap();
        let Some(&Action::Go { to, reach: 0 }) = plan.front() else { panic!("{plan:?}") };
        assert_eq!(to.distance(world.yard.pos), 1);
        assert_ne!(to, world.settlers[0].pos);
    }

    #[test]
    fn a_lone_singer_repeats_the_round_while_someone_may_come() {
        let after = |setup: fn(&mut World)| {
            let (mut world, gone) = begun();
            setup(&mut world);
            let mut work = ROUND_END - 1;
            world.settlers[0].work = work;
            assert_eq!(world.recall(0, gone, &mut work), None);
            work
        };
        assert_eq!(after(|_| ()), ROUND_START, "рядом есть кому подсесть");
        assert_eq!(after(|w| w.settlers[1].goal = Goal::Sleep), ROUND_END, "он уже ложится");
        assert_eq!(after(|w| w.tick += Law::SongWaits.range().1 as u64 + 1), ROUND_END, "вечно не ждут");
    }

    #[test]
    fn a_song_cut_short_is_not_yet_sung() {
        let (mut world, gone) = begun();
        (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Idle, Default::default());
        world.tick += REST + 1;
        let cut = pull(&world).expect("поют снова");
        world.sung_through(0, gone);
        world.tick += REST + 1;
        assert_eq!(pull(&world), None, "допетую так скоро не повторяют");
        world.tick += AGAIN;
        assert!(cut > pull(&world).unwrap());
    }

    #[test]
    fn beside_sleepers_they_sing_in_an_undertone() {
        for (asleep, din) in [(false, 4), (true, crate::voice::HUM_DIN)] {
            let (mut world, gone) = bereaved();
            world.settlers[1].pos = Hex::new(-3, 0);
            if asleep {
                world.settlers[1].plan = [Action::Sleep].into();
                world.settlers[1].work = 1;
            }
            assert_eq!(world.settlers[1].asleep(), asleep);
            (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Recall(gone), [Action::Recall(gone)].into());
            let mut work = 0;
            assert_eq!(world.recall(0, gone, &mut work), None);
            world.settlers[0].work = work;
            assert_eq!(world.settlers[0].din(), din);
        }
    }
}
