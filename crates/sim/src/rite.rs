//! Обряды. Дух оказался добр, а незадолго до того у огня пели — значит, песня ему по душе.
//!
//! Связи нет, но людям она видна. Запоминается при этом необычное: едят и пьют каждый день, чуда в этом нет. В следующий раз,
//! когда пламя ляжет или кому-то идти на зов во тьму, это повторят нарочно. Ведёт знахарь, а нет его —
//! тот, кто верит крепче всех.
//!
//! Помогает ли обряд, никто не знает. Точно одно: вместе не так страшно. Обошлось — верят крепче, случилась
//! беда — слабее, а твёрдо верящий скажет, что плохо просили. Кто на обряд не пришёл и попал в беду, тот
//! тоже сделает вывод. Перенимают обряд, встав рядом с остальными.

use crate::custom::{HOME, NEAR, TOGETHER, Way};
use crate::odds::Law;
use crate::summons::HARM;
use crate::{Action, Goal, Hex, Settler, Tide, World};

/// Чем просят духа.
const WAYS: [Way; 4] = [Way::Song, Way::Drum, Way::Dance, Way::Circle];
/// С такой веры обряд начинают, а с такой — без него не могут.
const HUNCH: f32 = 0.12;
const FIRM: f32 = 0.5;
/// С такой веры беду объясняют тем, что плохо просили.
const STUBBORN: f32 = 0.7;
/// Сколько тиков помнят, что делали у огня перед тем, как дух помог.
const RECENT: u64 = 2_000;
/// Сколько длится обряд и сколько на него должно остаться времени.
const RITE_TICKS: u64 = 260;
const LEAST_TICKS: u64 = 60;
const GLANCE: u32 = 5;
const FEELING_TICKS: u64 = 1_500;
/// Что достаётся тому, кто просто постоял рядом: ещё не вера, но уже знание, как это делают.
const SHOWN: f32 = 0.15;

/// Перед чем просят духа.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// Пламя легло: идёт прилив.
    Tide,
    /// Этому человеку идти на зов во тьму.
    Call(u32),
}

#[derive(Clone, Debug)]
pub(crate) struct Ritual {
    pub hearth: Hex,
    pub way: Way,
    pub why: Cause,
    lead: u32,
    until: u64,
    /// Кто и сколько тиков делал это вместе с другими.
    joined: Vec<(u32, u32)>,
}

impl Ritual {
    fn attended(&self, id: u32) -> bool {
        self.joined.iter().any(|j| j.0 == id && j.1 >= TOGETHER)
    }
}

/// Человек ждёт, помог ли обряд.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Vow {
    way: Way,
    why: Cause,
    /// Был ли на обряде сам.
    attended: bool,
    health: f32,
}

impl Settler {
    pub(crate) fn devotion(&self, way: Way) -> f32 {
        self.devotions.iter().find(|d| d.0 == way).map_or(0.0, |d| d.1)
    }

    fn devote(&mut self, way: Way, to: f32) {
        match self.devotions.iter_mut().find(|d| d.0 == way) {
            Some(d) => d.1 = to.clamp(0.0, 1.0),
            None => self.devotions.push((way, to.clamp(0.0, 1.0))),
        }
    }

    /// Просит ли духа прямо сейчас и как.
    pub fn pleading(&self) -> Option<Way> {
        match self.plan.front() {
            Some(&Action::Plead(way)) if self.work > 0 => Some(way),
            _ => None,
        }
    }

    /// В какие обряды верит, а какие только подозревает.
    pub fn rites(&self) -> impl Iterator<Item = (&'static str, Way)> + '_ {
        let known = self.devotions.iter().filter(|d| d.1 >= HUNCH);
        known.map(|d| (if d.1 >= FIRM { "Верит" } else { "Думает" }, d.0))
    }

    /// Дух помог. Что перед этим делали у огня? Вспоминается самое необычное, а знакомый обряд — прежде всего.
    fn trace_kindness(&self, now: u64) -> Option<Way> {
        let recent = WAYS.into_iter().filter(|&w| {
            let (at, times) = self.doings[w as usize];
            times > 0 && now <= at + RECENT
        });
        recent.min_by(|&a, &b| {
            let rare = |w: Way| self.doings[w as usize].1;
            self.devotion(b).total_cmp(&self.devotion(a)).then(rare(a).cmp(&rare(b)))
        })
    }
}

impl World {
    /// У каких огней сейчас идёт обряд и какая доля живущих там в нём занята.
    pub fn rituals(&self) -> impl Iterator<Item = (Hex, f32)> + '_ {
        self.rituals.iter().map(|r| {
            let kin = || self.settlers.iter().filter(|s| s.hearth == r.hearth);
            let busy = kin().filter(|s| s.pleading().is_some()).count();
            (r.hearth, busy as f32 / kin().count().max(1) as f32)
        })
    }

    fn ritual_at(&self, hearth: Hex) -> Option<&Ritual> {
        self.rituals.iter().find(|r| r.hearth == hearth)
    }

    /// Дух оказался добр к этому человеку: он ищет, чем заслужил.
    pub(crate) fn credit_rite(&mut self, i: usize) {
        let (now, takes) = (self.tick, self.law(Law::RiteTakes));
        let s = &mut self.settlers[i];
        // Кто ждёт, помог ли обряд, тот рассудит по его исходу.
        if s.vow.is_some() {
            return;
        }
        let Some(way) = s.trace_kindness(now) else { return };
        let was = s.devotion(way);
        s.devote(way, was + takes * (1.0 - was));
        if was < HUNCH {
            let name = s.name;
            self.log(format!("{name} думает: дух добр, когда {}", way.label()));
        }
    }

    /// Обряд, начало и конец, и что из него вышло.
    pub(crate) fn tend_rites(&mut self) {
        if self.tick.is_multiple_of(GLANCE as u64) {
            self.recall_doings();
            self.attend_rituals();
            for hearth in self.yards().map(|y| y.pos).collect::<Vec<_>>() {
                if self.ritual_at(hearth).is_none() {
                    self.begin_ritual(hearth);
                }
            }
        }
        self.judge_rites();
    }

    /// Кто что делает у своего огня.
    fn recall_doings(&mut self) {
        let now = self.tick;
        for s in &mut self.settlers {
            if let Some(way) = Way::seen(s).filter(|_| !s.asleep() && s.pos.distance(s.hearth) <= HOME) {
                let (at, times) = &mut s.doings[way as usize];
                // Одно занятие считают за один раз.
                *times += (*times == 0 || now > *at + 3 * GLANCE as u64) as u32;
                *at = now;
            }
        }
    }

    /// Перед чем сейчас стоило бы попросить духа и сколько на это есть времени.
    fn dread(&self, hearth: Hex) -> Option<(Cause, u64)> {
        let (now, sea) = (self.tick, &self.sea);
        if sea.tide == Tide::Omen && !self.pleaded.contains(&(hearth, sea.until)) && now + LEAST_TICKS <= sea.until {
            return Some((Cause::Tide, sea.until.min(now + RITE_TICKS)));
        }
        let leaving = self.settlers.iter().find(|s| {
            let dark = s.summons.as_ref().is_some_and(|c| !c.arrived && !c.pleaded && !self.is_safe(c.hex));
            dark && s.hearth == hearth && self.is_safe(s.pos) && s.torch == 0 && s.pos.distance(s.hearth) <= HOME
        });
        leaving.filter(|_| sea.tide == Tide::Calm).map(|s| (Cause::Call(s.id), now + RITE_TICKS))
    }

    fn can_plead(&self, s: &Settler, hearth: Hex) -> bool {
        s.hearth == hearth
            && !s.asleep()
            && s.spell.is_none()
            && s.outburst.is_none()
            && s.carry.is_none()
            && self.is_safe(s.pos)
            && s.pos.distance(hearth) <= HOME
    }

    /// Кто поведёт и что станут делать: знахарь впереди всех, даже если обряд помнят только те, кто его слушает.
    fn leader(&self, hearth: Hex) -> Option<(usize, Way)> {
        let free = |s: &Settler| self.can_plead(s, hearth);
        let ready = |i: &usize| {
            let s = &self.settlers[*i];
            free(s) && self.settlers.iter().any(|o| o.id != s.id && free(o) && !self.avoids(s, o.id))
        };
        let best = |i: usize| {
            let s = &self.settlers[i];
            let known = |w: Way| {
                let led = self.settlers.iter().filter(|o| s.revered && o.seer == Some(s.id));
                led.map(|o| o.devotion(w)).fold(s.devotion(w), f32::max)
            };
            let ways = WAYS.into_iter().map(|w| (w, known(w)));
            let ways = ways.filter(|w| w.1 >= HUNCH);
            ways.max_by(|a, b| a.1.total_cmp(&b.1)).map(|(w, faith)| (i, w, faith))
        };
        let able = (0..self.settlers.len()).filter(ready).filter_map(best);
        let rank = |x: &(usize, Way, f32)| x.2 + if self.settlers[x.0].revered { 1.0 } else { 0.0 };
        able.max_by(|a, b| rank(a).total_cmp(&rank(b))).map(|(i, w, _)| (i, w))
    }

    fn begin_ritual(&mut self, hearth: Hex) {
        if self.settlers.iter().all(|s| s.devotions.is_empty()) {
            return;
        }
        let Some((why, until)) = self.dread(hearth) else { return };
        let Some((i, way)) = self.leader(hearth) else { return };
        match why {
            Cause::Tide => {
                self.pleaded.retain(|p| p.0 != hearth);
                self.pleaded.push((hearth, self.sea.until));
            }
            Cause::Call(id) => {
                let k = self.settlers.iter().position(|s| s.id == id).expect("его зовут");
                let call = self.settlers[k].summons.as_mut().expect("на зов согласились");
                call.pleaded = true;
                call.until += RITE_TICKS;
                self.rethink(k);
            }
        }
        let now = self.tick;
        let s = &mut self.settlers[i];
        s.speech = Some((way.plea(), now + 60));
        let (lead, name) = (s.id, s.name);
        self.log(format!("{name} зовёт к огню просить духа"));
        self.rituals.push(Ritual { hearth, way, why, lead, until, joined: Vec::new() });
        // Зовущий бросает всё, а остальные — то, что может подождать.
        for k in 0..self.settlers.len() {
            let s = &self.settlers[k];
            if self.can_plead(s, hearth) && (k == i || s.goal.leisurely()) {
                self.rethink(k);
            }
        }
    }

    /// Кто уже встал рядом с другими. Обряд кончается, когда просили все или вышло время.
    fn attend_rituals(&mut self) {
        for r in std::mem::take(&mut self.rituals) {
            self.attend_ritual(r);
        }
    }

    fn attend_ritual(&mut self, mut r: Ritual) {
        let busy = |s: &&Settler| s.hearth == r.hearth && s.pleading() == Some(r.way);
        let there: Vec<(u32, Hex)> = self.settlers.iter().filter(busy).map(|s| (s.id, s.pos)).collect();
        for &(id, pos) in &there {
            if there.iter().any(|o| o.0 != id && o.1.distance(pos) <= NEAR) {
                match r.joined.iter_mut().find(|j| j.0 == id) {
                    Some(j) => j.1 += GLANCE,
                    None => r.joined.push((id, GLANCE)),
                }
            }
        }
        let waiting = self.settlers.iter().any(|s| self.can_plead(s, r.hearth) && !r.attended(s.id));
        if self.tick >= r.until || self.is_high() || !waiting {
            self.close_ritual(&r);
        } else {
            self.rituals.push(r);
        }
    }

    fn close_ritual(&mut self, r: &Ritual) {
        let until = self.tick + FEELING_TICKS;
        let mut n = 0;
        for s in self.settlers.iter_mut().filter(|s| s.hearth == r.hearth) {
            let attended = r.attended(s.id);
            if attended {
                n += 1;
                s.feel(("просили духа вместе", 5.0), until);
                s.strain = (s.strain - 8.0).max(0.0);
                s.loneliness = (s.loneliness - 15.0).max(0.0);
                // Сами обратились к духу: его знаки теперь в ответ, а не некстати.
                s.think_of_spirit(0.0);
                s.pestered *= 0.5;
                s.devote(r.way, s.devotion(r.way).max(SHOWN));
            } else if s.devotion(r.way) >= FIRM && !s.asleep() {
                s.feel(("без обряда тревожно", -2.0), until);
            }
            if attended || s.devotion(r.way) >= HUNCH {
                s.vow = Some(Vow { way: r.way, why: r.why, attended, health: s.health });
            }
        }
        if n == 0 {
            self.settlers.iter_mut().filter(|s| s.vow.is_some_and(|v| v.why == r.why)).for_each(|s| s.vow = None);
            return;
        }
        self.stats.rituals += 1;
        self.log(format!("Просили духа хранить их: {}", r.way.label()));
        self.settle_sacred(r.hearth, r.way);
    }

    /// Общим становится обряд, который проводят и в который твёрдо верит половина, не меньше двоих.
    fn settle_sacred(&mut self, hearth: Hex, way: Way) {
        let folk = self.settlers.iter().filter(|s| s.hearth == hearth).count();
        let firm = self.settlers.iter().filter(|s| s.hearth == hearth && s.devotion(way) >= FIRM).count();
        if !self.sacred.contains(&(hearth, way)) && firm >= 2 && 2 * firm >= folk {
            self.sacred.retain(|x| x.0 != hearth);
            self.sacred.push((hearth, way));
            self.log(format!("Теперь это обряд: просят духа, когда страшно, и {}", way.label()));
        }
    }

    /// Прилив прошёл или схватила тень: каждый судит об обряде по себе.
    fn judge_rites(&mut self) {
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            let Some(v) = s.vow else { continue };
            let harmed = self.gripped(s.id).is_some() || v.health - s.health > HARM;
            match v.why {
                Cause::Tide if harmed => self.weigh_faith(i, v, false),
                Cause::Tide if self.sea.tide == Tide::Calm => self.weigh_faith(i, v, true),
                // Зов кончился ничем: и судить не о чем.
                Cause::Call(id) if self.person(id).is_none_or(|o| o.summons.is_none()) => self.settlers[i].vow = None,
                _ => {}
            }
        }
    }

    /// Чем кончился зов, перед которым просили духа.
    pub(crate) fn call_answered(&mut self, id: u32, good: bool) {
        for i in 0..self.settlers.len() {
            if let Some(v) = self.settlers[i].vow.filter(|v| v.why == Cause::Call(id)) {
                self.weigh_faith(i, v, good);
            }
        }
    }

    fn weigh_faith(&mut self, i: usize, v: Vow, good: bool) {
        let (takes, fades) = (self.law(Law::RiteTakes), self.law(Law::RiteFades));
        let now = self.tick;
        let s = &mut self.settlers[i];
        s.vow = None;
        let was = s.devotion(v.way);
        let faith = match (v.attended, good) {
            (true, true) => was + takes * (1.0 - was),
            (true, false) if was >= STUBBORN => was * (1.0 - 0.3 * fades),
            (true, false) => was * (1.0 - fades),
            // Не просил и поплатился — вот и доказательство.
            (false, false) => was + 0.5 * takes * (1.0 - was),
            (false, true) => was * (1.0 - 0.3 * fades),
        };
        s.devote(v.way, faith);
        let line = match (v.attended, good) {
            (true, true) if was < FIRM && faith >= FIRM => "Дух услышал нас!",
            (true, false) if was >= STUBBORN => "Плохо просили…",
            (true, false) => "Не помогло…",
            (false, false) => "Надо было просить со всеми",
            _ => "",
        };
        if !line.is_empty() && !s.asleep() && s.speech.is_none() {
            s.speech = Some((line, now + 50));
        }
        s.devotions.retain(|d| d.1 >= 0.05);
        if v.attended {
            self.settle_sacred(self.settlers[i].hearth, v.way);
        }
    }

    /// Ждёт ли человек обряда, прежде чем идти на зов.
    pub(crate) fn awaits_rite(&self, s: &Settler) -> bool {
        self.ritual_at(s.hearth).is_some_and(|r| r.why == Cause::Call(s.id) && !r.attended(s.id))
    }

    /// Идёт ли у этого огня обряд, на который человек встал: ждут остальных, но не вечно.
    pub(crate) fn still_pleading(&self, s: &Settler, way: Way) -> bool {
        self.ritual_at(s.hearth).is_some_and(|r| r.way == way)
    }

    /// На обряд зовёт вера, а кого не она — того знахарь, дружба и страх. Голод и усталость важнее.
    pub(crate) fn weigh_rite(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let Some(r) = self.ritual_at(s.hearth) else { return };
        let spent = s.fatigue > 85.0 || s.hunger > 75.0;
        if spent || s.carry.is_some() || self.on_watch(s.id) || (r.lead != s.id && self.avoids(s, r.lead)) {
            return;
        }
        let near = match r.lead == s.id || r.why == Cause::Call(s.id) {
            true => 0.4,
            false => 0.1 * self.bond(s.id, r.lead).max(0.0) / 100.0,
        };
        let heeds = if s.seer == Some(r.lead) { 0.2 } else { 0.0 };
        // Перед бедой зовут настойчивее, чем просто посидеть. Кто уже просил, остаётся, если нет дел.
        let pull = if r.attended(s.id) { 0.4 } else { 0.6 + near + heeds + 0.3 * s.devotion(r.way) };
        options.push((Goal::Plead(r.way), pull));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camp::tests::woodland;

    const DARK: Hex = Hex { q: 12, r: 0 };

    fn home() -> World {
        let mut world = woodland();
        world.lamps[0].fuel = 14.0;
        for (s, pos) in world.settlers.iter_mut().zip(Hex::ORIGIN.neighbors()) {
            (s.pos, s.torch, s.carry, s.hunger, s.fatigue, s.vow) = (pos, 0, None, 10.0, 10.0, None);
        }
        world.relight();
        world.tick = 100;
        world.sea.tide = Tide::Calm;
        world.sea.until = 100_000;
        world
    }

    fn sit(world: &mut World, who: &[usize]) {
        for &i in who {
            let s = &mut world.settlers[i];
            (s.goal, s.work, s.plan) = (Goal::Plead(Way::Circle), 1, [Action::Plead(Way::Circle)].into());
        }
    }

    fn pass(world: &mut World, ticks: u64) {
        for _ in 0..ticks {
            world.tick += 1;
            world.tend_rites();
        }
    }

    /// Пламя легло, и первый верит, что духа просят, сидя вместе.
    fn omen(faith: f32) -> World {
        let mut world = home();
        world.settlers[0].devote(Way::Circle, faith);
        (world.sea.tide, world.sea.until) = (Tide::Omen, world.tick + 300);
        pass(&mut world, 5);
        world
    }

    #[test]
    fn kindness_is_traced_to_the_least_usual_thing_done_by_the_fire() {
        let mut world = home();
        let s = &mut world.settlers[0];
        s.doings[Way::Meal as usize] = (90, 9);
        s.doings[Way::Song as usize] = (60, 1);
        world.credit_rite(0);
        assert!(world.settlers[0].devotion(Way::Song) > 0.0 && world.settlers[0].devotion(Way::Meal) == 0.0);
        // Давнее не вспоминают, а кто ничего не делал, тому и думать не о чем.
        world.settlers[1].doings[Way::Song as usize] = (60, 1);
        world.tick += RECENT;
        world.credit_rite(1);
        world.credit_rite(2);
        assert!(world.settlers[1..].iter().all(|s| s.devotions.is_empty()));
    }

    #[test]
    fn everyday_meals_are_no_miracle() {
        let mut world = home();
        world.settlers[0].doings[Way::Meal as usize] = (90, 1);
        world.credit_rite(0);
        assert!(world.settlers[0].devotions.is_empty());
    }

    #[test]
    fn people_wait_for_each_other_by_the_fire() {
        let mut world = omen(0.4);
        let plan = world.plan(&world.settlers[0], Goal::Plead(Way::Circle)).expect("огонь рядом");
        assert_eq!(plan.back(), Some(&Action::Plead(Way::Circle)));
        assert!(world.still_pleading(&world.settlers[0], Way::Circle));
        // Никто не пришёл: обряда не вышло.
        sit(&mut world, &[0]);
        pass(&mut world, 295);
        assert!(!world.still_pleading(&world.settlers[0], Way::Circle) && world.stats.rituals == 0);
        assert!(world.settlers.iter().all(|s| s.vow.is_none()));
    }

    #[test]
    fn a_rite_becomes_common_only_when_it_is_held() {
        let mut world = omen(0.9);
        world.settlers[1].devote(Way::Circle, 0.9);
        for s in &mut world.settlers {
            s.devote(Way::Song, 0.95);
        }
        world.settlers.truncate(4);
        sit(&mut world, &[0, 1]);
        pass(&mut world, 295);
        assert_eq!(world.sacred, [(world.yard.pos, Way::Circle)]);
    }

    #[test]
    fn when_the_flame_lies_down_believers_call_the_rest() {
        let world = omen(0.4);
        let r = world.rituals[0].clone();
        assert!(r.why == Cause::Tide && r.lead == world.settlers[0].id);
        assert!(world.weigh(0).iter().any(|o| o.0 == Goal::Plead(Way::Circle) && o.1 > 0.8));
        assert!(world.weigh(1).iter().any(|o| o.0 == Goal::Plead(Way::Circle)), "зовут и тех, кто не верит");
        let mut plain = home();
        (plain.sea.tide, plain.sea.until) = (Tide::Omen, plain.tick + 300);
        pass(&mut plain, 5);
        assert!(plain.rituals.is_empty(), "без веры нет и обряда");
    }

    #[test]
    fn praying_together_calms_and_teaches() {
        let mut world = omen(0.4);
        world.settlers.iter_mut().for_each(|s| s.strain = 40.0);
        sit(&mut world, &[0, 1]);
        pass(&mut world, 295);
        assert!(world.rituals.is_empty() && world.stats.rituals == 1);
        assert!(world.settlers[1].strain < 40.0 && world.settlers[1].devotion(Way::Circle) >= SHOWN);
        assert!(world.settlers[2].strain == 40.0 && world.settlers[2].devotions.is_empty());
        // На ту же примету второй раз не просят.
        assert!(world.dread(world.yard.pos).is_none());
    }

    #[test]
    fn faith_follows_what_happened_after() {
        let after = |faith: f32, harmed: bool| {
            let mut world = omen(faith);
            sit(&mut world, &[0, 1]);
            pass(&mut world, 295);
            world.sea.tide = Tide::High;
            pass(&mut world, 5);
            if harmed {
                world.settlers[0].health -= HARM + 1.0;
            } else {
                world.sea.tide = Tide::Calm;
            }
            pass(&mut world, 1);
            assert!(world.settlers[0].vow.is_none());
            world.settlers[0].devotion(Way::Circle) / faith
        };
        assert!(after(0.4, false) > 1.0 && after(0.4, true) < 1.0);
        assert!(after(0.9, true) > after(0.4, true), "твёрдо верящего беда не разубедит");
    }

    #[test]
    fn the_seer_leads_even_a_rite_that_others_remember() {
        let mut world = home();
        let seer = world.settlers[2].id;
        world.settlers[2].revered = true;
        for i in [0, 1] {
            world.settlers[i].seer = Some(seer);
            world.settlers[i].devote(Way::Circle, 0.9);
        }
        assert_eq!(world.leader(world.yard.pos), Some((2, Way::Circle)));
    }

    #[test]
    fn whoever_is_called_into_the_dark_waits_for_the_rite() {
        let mut world = home();
        world.settlers[0].esteem = Some(0.9);
        world.settlers[1].devote(Way::Circle, 0.6);
        let id = world.settlers[0].id;
        world.beckon(id, DARK);
        let heeds = |w: &World| w.weigh(0).iter().any(|o| matches!(o.0, Goal::Heed(_)));
        assert!(heeds(&world));
        pass(&mut world, 5);
        assert!(!world.rituals.is_empty() && !heeds(&world), "сперва просят духа");
        sit(&mut world, &[0, 1]);
        pass(&mut world, 60);
        assert!(heeds(&world), "а потом идёт");
        pass(&mut world, RITE_TICKS);
        assert!(world.rituals.is_empty() && world.settlers[1].vow.is_some());
        let was = world.settlers[1].devotion(Way::Circle);
        world.call_answered(id, true);
        assert!(world.settlers[1].devotion(Way::Circle) > was);
    }

    #[test]
    fn each_fire_holds_its_own_rite() {
        let (mut world, hex) = crate::camp::tests::camped();
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch) = (s.hearth.neighbors()[s.id as usize % 6], None, 0);
        }
        world.settlers[1].hearth = hex;
        world.settlers[1].pos = hex.neighbors()[0];
        world.settlers[0].devote(Way::Song, 0.6);
        world.settlers[2].devote(Way::Circle, 0.6);
        world.relight();
        (world.sea.tide, world.sea.until) = (Tide::Omen, world.tick + 300);
        pass(&mut world, 5);
        let mut held: Vec<_> = world.rituals.iter().map(|r| (r.hearth == hex, r.way)).collect();
        held.sort_by_key(|h| h.0);
        assert_eq!(held, [(false, Way::Circle), (true, Way::Song)]);
    }
}
