//! Как люди живут с щеканом: кормят, гоняют, спорят о нём и скучают.
//!
//! Зверёк помнит каждого человека отдельно. Кто его угощает, к тому он подходит всё ближе: сперва берёт брошенное,
//! потом то, что положили рядом, а потом и с руки. Кто гоняет, того он обходит. Без угощений и окриков помнит всё слабее.
//!
//! Кормят добрые, любопытные, весёлые и одинокие, и только когда еды вдоволь. Гоняют те, кто помнит голод или видел кражу.
//! Правых тут нет, поэтому один и тот же поступок одного радует, а другого злит, и двор может договориться
//! зверька не кормить или, наоборот, не гонять (`pact.rs`).

use crate::beast::{Beast, Mood, SIGHT};
use crate::fruit::{Size, State};
use crate::odds::Law;
use crate::settler::Trait;
use crate::society::Deed;
use crate::tale::Outcome;
use crate::{Action, Fruit, Goal, Hex, Item, Settler, World};

/// С такой привычки человек его не пугает, а с такой он ест с руки. 1 — ближе некуда.
pub(crate) const TRUSTS: f32 = 0.3;
pub(crate) const HAND: f32 = 0.6;
/// С такой неприязни он обходит человека, даже если тот сидит.
const DREADS: f32 = -0.2;
/// Сколько тиков ждут, что он подойдёт, и сколько машут руками.
pub(crate) const COAX_TICKS: u32 = 260;
pub(crate) const SHOO_TICKS: u32 = 24;
/// Сколько брошенный плод ещё считается угощением.
const LIES: u64 = 600;
/// Как далеко идут кормить, с какого расстояния гоняют и как близко к костру его терпят.
const WALK: u32 = 10;
const SHOUT: u32 = 4;
const YARD: u32 = 5;
/// Скучают вдвоём хуже, чем со зверьком под боком: с такой тоски о нём и вспоминают.
const LONELY: f32 = 55.0;
/// Насколько легче от него рядом за десять тиков.
const SOLACE: f32 = 1.4;
const FEELING_TICKS: u64 = 1_500;

/// Угощение: лежит на земле или протянуто на ладони.
#[derive(Clone, Copy, Debug)]
pub struct Treat {
    /// Куда зверьку подойти.
    pub pos: Hex,
    pub fruit: Fruit,
    pub by: u32,
    pub hand: bool,
    pub(crate) until: u64,
}

impl Beast {
    /// Как он относится к этому человеку: от −1, обходит стороной, до 1, ест с руки.
    pub fn tie(&self, id: u32) -> f32 {
        self.ties.iter().find(|t| t.0 == id).map_or(0.0, |t| t.1)
    }

    /// Берёт ли с руки у этого человека.
    pub fn tame_to(&self, id: u32) -> bool {
        self.tie(id) >= HAND
    }

    /// Обходит ли этого человека.
    pub fn shuns(&self, id: u32) -> bool {
        self.tie(id) <= DREADS
    }

    fn warm(&mut self, id: u32, by: f32) {
        match self.ties.iter_mut().find(|t| t.0 == id) {
            Some(t) => t.1 = (t.1 + by).clamp(-1.0, 1.0),
            None => self.ties.push((id, by.clamp(-1.0, 1.0))),
        }
    }

    /// Пугает ли его этот человек: чужой — на ходу и вплотную, свой — никогда, а кто гонял — и сидя, и издали.
    pub(crate) fn dreads(&self, s: &Settler) -> bool {
        if s.asleep() {
            return false;
        }
        let (tie, gap) = (self.tie(s.id), s.pos.distance(self.pos));
        if tie <= DREADS {
            gap <= 1 + (2.0 * -tie).ceil() as u32
        } else {
            tie < TRUSTS && !s.path.is_empty() && gap <= 1
        }
    }
}

impl World {
    /// Угощения, которые лежат на земле.
    pub fn treats(&self) -> impl Iterator<Item = &Treat> {
        self.fauna.treats.iter().filter(|t| !t.hand)
    }

    fn beast_by(&self, id: u32) -> Option<&Beast> {
        self.fauna.beasts.iter().find(|b| b.id == id)
    }

    /// Жалко ли этому человеку еды для зверька: помнит голод или видел кражу. Добрый и тогда не сердится.
    fn begrudges(&self, s: &Settler) -> bool {
        let robbed = s.robbed_at.is_some_and(|at| ((self.tick - at) as f32) < self.law(Law::BeastOffence));
        !s.is(Trait::Kind) && (robbed || self.recalls_hunger(s))
    }

    /// Можно ли сейчас подманить этого зверька. Спящему кладут у норы, на запах он выглянет, а испуганного не трогают.
    fn lurable(&self, s: &Settler, b: &Beast) -> bool {
        !matches!(b.mood, Mood::Flees | Mood::Hides | Mood::Alert) && !b.shuns(s.id) && self.is_safe(b.pos)
    }

    /// Чем угостить: лучше тем, что он при этом человеке ел, потом тем, что вкусно самому, и точно не тем,
    /// от чего он воротил нос.
    pub(crate) fn lure_for(&self, s: &Settler) -> Option<Item> {
        let fits = |i: &Item| matches!(i, Item::Fruit(f) if f.size != Size::Big && f.state != State::Rotten && !s.beast_shuns.contains(&f.kind));
        if let Some((item, _)) = s.carry {
            return Some(item).filter(fits);
        }
        let liked = |i: Item| matches!(i, Item::Fruit(f) if s.beast_fare.contains(&f.kind));
        // Кто с ним уже подружился, тот знает, что ему по вкусу, и не пробует наугад.
        let friend = self.fauna.beasts.iter().any(|b| b.tie(s.id) >= TRUSTS);
        let tasty = |i: Item| i.food().is_some_and(|f| self.esteem(s, f) > 0.0);
        let stored = Item::foods().filter(fits).filter(|&i| self.loose(i) > 0 && (!friend || liked(i)));
        stored.max_by_key(|&i| (liked(i), tasty(i), self.loose(i), i.index()))
    }

    /// Подкормить или прогнать: каждому своё.
    pub(crate) fn weigh_beast(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.fauna.beasts.is_empty() || !self.beast_known(s.id) {
            return;
        }
        if let Goal::Coax(id) = s.goal
            && (self.fauna.treats.iter().any(|t| t.by == s.id) || self.beast_by(id).is_some_and(|b| self.lurable(s, b)))
        {
            return options.push((s.goal, 0.8));
        }
        if self.is_high() || s.carry.is_some() || s.torch > 0 || s.hunger > 60.0 {
            return;
        }
        let near = |b: &&Beast, range: u32| b.pos.distance(s.pos) <= range;
        if self.begrudges(s) {
            let out = |b: &&Beast| matches!(b.mood, Mood::Calm | Mood::Eats | Mood::Digs) && b.tie(s.id) < TRUSTS;
            let ours = |b: &&Beast| self.yards().any(|y| y.pos.distance(b.pos) <= YARD);
            let b = self.fauna.beasts.iter().filter(|b| near(b, SHOUT)).filter(out).find(ours);
            if let Some(b) = b.filter(|_| !s.abides(Deed::Shoo)) {
                options.push((Goal::Shoo(b.id), 0.5));
            }
            return;
        }
        let tie = self.fauna.beasts.iter().map(|b| b.tie(s.id)).fold(0.0, f32::max);
        // Любопытному интересно, возьмёт ли, а весёлому с ним весело.
        let drawn = [Trait::Kind, Trait::Curious, Trait::Cheerful].into_iter().any(|t| s.is(t));
        let fond = drawn || s.loneliness > LONELY || tie >= TRUSTS;
        let due = s.coaxed_at.is_none_or(|at| ((self.tick - at) as f32) > self.law(Law::BeastTreats));
        let spare = self.meals() > self.folk() as f32 * self.law(Law::BeastSpare);
        if !fond || !due || !spare || s.abides(Deed::Pamper) {
            return;
        }
        let taken = |b: &&Beast| self.settlers.iter().any(|o| o.id != s.id && o.goal == Goal::Coax(b.id));
        let free = self.fauna.beasts.iter().filter(|b| near(b, WALK) && self.lurable(s, b) && !taken(b));
        let pick = free.min_by_key(|b| (!b.tame_to(s.id), b.pos.distance(s.pos), b.id));
        if let Some(b) = pick.filter(|_| self.lure_for(s).is_some()) {
            let kind = if s.is(Trait::Kind) { 0.08 } else { 0.0 };
            options.push((Goal::Coax(b.id), 0.46 + kind + 0.15 * s.loneliness / 100.0 + 0.12 * tie));
        }
    }

    /// Как близко к нему подходят: чем больше он привык, тем ближе.
    pub(crate) fn coax_reach(&self, s: &Settler, id: u32) -> Option<(Hex, u32)> {
        let b = self.beast_by(id)?;
        let tie = b.tie(s.id);
        Some((
            b.pos,
            if tie >= HAND {
                2
            } else if tie >= TRUSTS {
                3
            } else {
                4
            },
        ))
    }

    /// Бросить плод и ждать или протянуть на ладони. `None` — ещё ждёт.
    pub(crate) fn coax(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let now = self.tick;
        let (me, pos) = (self.settlers[i].id, self.settlers[i].pos);
        if *work == 0 {
            let Some((Item::Fruit(fruit), n)) = self.settlers[i].carry else { return Some(false) };
            let Some(b) = self.beast_by(id).filter(|b| b.pos.distance(pos) <= 6) else { return Some(false) };
            let (tie, at) = (b.tie(me), b.pos);
            let hand = tie >= HAND;
            // Незнакомому бросают подальше от себя, привычному кладут рядом.
            let gap = if tie >= TRUSTS { 1 } else { 2 };
            let free = |h: &Hex| {
                self.treadable(*h) && self.is_safe(*h) && self.settlers.iter().all(|s| s.pos != *h || s.id == me)
            };
            let ring = pos.neighbors().into_iter().flat_map(|h| h.neighbors().into_iter().chain([h]));
            let spot = ring.filter(|h| h.distance(pos) == gap && free(h)).min_by_key(|h| (h.distance(at), h.q, h.r));
            let Some(spot) = spot else { return Some(false) };
            self.fauna.treats.retain(|t| t.by != me);
            self.fauna.treats.push(Treat { pos: spot, fruit, by: me, hand, until: now + LIES });
            let line = match () {
                _ if hand => "Иди, иди сюда, маленький…",
                _ if gap == 1 => "Не бойся, это тебе",
                _ => "На, угощайся!",
            };
            let s = &mut self.settlers[i];
            if !hand {
                s.carry = (n > 1).then_some((Item::Fruit(fruit), n - 1));
            }
            (s.speech, s.coaxed_at) = (Some((line, now + 60)), Some(now));
            self.stats.beast_treats += 1;
            // Он и так собирался за едой, а эта ближе.
            if let Some(b) = self.fauna.beasts.iter_mut().find(|b| b.id == id && b.mood == Mood::Calm) {
                b.rethink();
            }
            self.deed(i, Deed::Pamper, None);
        }
        *work += 1;
        let Some(at) = self.fauna.treats.iter().position(|t| t.by == me) else {
            return Some(true);
        };
        if *work < COAX_TICKS {
            return None;
        }
        // Не вышел или нос воротит: плод забирают.
        let t = self.fauna.treats.swap_remove(at);
        // Испуганному не до еды, а если он спокоен или спит у самого угощения, значит, такое не ест.
        let looks = self.beast_by(id).is_some_and(|b| !matches!(b.mood, Mood::Hides | Mood::Flees | Mood::Alert));
        if looks {
            for j in self.beast_watchers(t.pos, |_| SIGHT) {
                let s = &mut self.settlers[j];
                if !s.beast_shuns.contains(&t.fruit.kind) {
                    s.beast_shuns.push(t.fruit.kind);
                }
            }
        }
        let s = &mut self.settlers[i];
        if looks {
            // Попробует предложить что-нибудь другое, не откладывая.
            s.coaxed_at = None;
        }
        s.speech = Some((if looks { "Не по вкусу? Ну, как знаешь" } else { "Боится ещё…" }, now + 50));
        if !t.hand && s.carry.is_none() {
            s.carry = Some((Item::Fruit(t.fruit), 1));
        }
        Some(true)
    }

    /// Прогнать: топнуть и замахать руками.
    pub(crate) fn shoo(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let (me, pos) = (self.settlers[i].id, self.settlers[i].pos);
        if *work == 0 {
            let harm = self.law(Law::BeastEstranges);
            let near = |b: &Beast| b.id == id && !b.hidden() && b.pos.distance(pos) <= SHOUT + 1;
            let Some(k) = self.fauna.beasts.iter().position(near) else { return Some(false) };
            let b = &mut self.fauna.beasts[k];
            b.warm(me, -harm);
            b.startle();
            self.settlers[i].speech = Some(("Кыш! Самим мало!", self.tick + 50));
            self.stats.beast_shooed += 1;
            self.deed(i, Deed::Shoo, None);
        }
        *work += 1;
        (*work >= SHOO_TICKS).then_some(true)
    }

    /// Стоит ли ему идти за этим угощением: с руки берёт, только если ладонь ещё протянута.
    pub(crate) fn tempts(&self, b: &Beast, t: &Treat) -> bool {
        let held = || {
            self.person(t.by).is_some_and(|s| {
                matches!(s.plan.front(), Some(Action::Coax(_)))
                    && s.work > 0
                    && s.carried(Item::Fruit(t.fruit)) > 0
                    && b.tame_to(t.by)
            })
        };
        !b.shuns(t.by) && self.beast_eats(t.fruit.kind) && (!t.hand || held())
    }

    /// Взял угощение: к тому, кто угостил, он привыкает.
    pub(crate) fn take_treat(&mut self, k: usize) -> Option<Fruit> {
        let b = &self.fauna.beasts[k];
        let at = self.fauna.treats.iter().position(|t| t.pos == b.pos && self.tempts(b, t))?;
        let t = self.fauna.treats.swap_remove(at);
        let (before, wins, now) = (b.tie(t.by), self.law(Law::BeastWins), self.tick);
        self.fauna.beasts[k].warm(t.by, wins);
        self.stats.beast_fed += 1;
        self.stats.beast_hand += t.hand as u32;
        let named = self.beast_named();
        let Some(i) = self.settlers.iter().position(|s| s.id == t.by) else { return Some(t.fruit) };
        let s = &mut self.settlers[i];
        s.beast_bias = (s.beast_bias + 0.34).min(1.0);
        s.loneliness = (s.loneliness - 12.0).max(0.0);
        if !t.hand {
            s.feel(("зверёк взял угощение", 4.0), now + FEELING_TICKS);
            if before < HAND && before + wins >= HAND {
                s.speech = Some(("Совсем рядом сидит, не боится!", now + 60));
            }
            return Some(t.fruit);
        }
        let left = s.carried(Item::Fruit(t.fruit)) - 1;
        s.carry = (left > 0).then_some((Item::Fruit(t.fruit), left));
        s.feel(("зверёк ест с руки", 8.0), now + FEELING_TICKS);
        s.strain = (s.strain - 4.0).max(0.0);
        if !s.beast_friend {
            s.beast_friend = true;
            s.speech = Some(("С руки взял! Щекотно!", now + 60));
            let (name, who) = (s.name, if named { "щекан" } else { "зверёк" });
            self.stats.beast_tamed += 1;
            self.log(format!("{name}: {who} берёт еду с руки"));
            self.live_openly(i, Outcome::Tamed);
        }
        Some(t.fruit)
    }

    /// Свой человек, к которому можно подсесть, и место рядом с ним.
    pub(crate) fn beast_company(&self, b: &Beast, range: u32) -> impl Iterator<Item = Hex> {
        let sits = move |s: &&Settler| {
            !s.asleep()
                && s.path.is_empty()
                && b.tame_to(s.id)
                && s.pos.distance(b.home) <= range
                && self.is_safe(s.pos)
        };
        self.settlers.iter().filter(sits).flat_map(|s| s.pos.neighbors())
    }

    /// Угощения лежат не вечно, привычка без повода слабеет, а рядом со своим зверьком легче.
    pub(crate) fn tend_ties(&mut self) {
        if !self.tick.is_multiple_of(10) || self.fauna.beasts.is_empty() && self.fauna.treats.is_empty() {
            return;
        }
        let now = self.tick;
        for t in std::mem::take(&mut self.fauna.treats) {
            let waits = |s: &Settler| matches!(s.plan.front(), Some(Action::Coax(_)));
            let held = self.person(t.by).is_some_and(waits);
            if held || !t.hand && now < t.until && self.tiles.contains_key(&t.pos) {
                self.fauna.treats.push(t);
            } else if !t.hand {
                self.litter(t.pos, t.fruit.kind);
            }
        }
        if now.is_multiple_of(100) {
            let fade = 0.5f32.powf(100.0 / self.law(Law::BeastForgives));
            for b in &mut self.fauna.beasts {
                b.ties.iter_mut().for_each(|t| t.1 *= fade);
                b.ties.retain(|t| t.1.abs() > 0.02);
            }
        }
        for s in self.settlers.iter_mut().filter(|s| !s.asleep()) {
            let close = |b: &Beast| {
                !matches!(b.mood, Mood::Sleeps | Mood::Hides) && b.tie(s.id) >= TRUSTS && b.pos.distance(s.pos) < SIGHT
            };
            if self.fauna.beasts.iter().any(close) {
                s.loneliness = (s.loneliness - SOLACE).max(0.0);
                s.strain = (s.strain - 0.1).max(0.0);
                s.feel(("свой зверёк рядом", 4.0), now + 300);
            }
        }
    }

    /// Зверька не стало вместе с норой: те, к кому он привык, скучают.
    pub(crate) fn miss_beasts(&mut self, gone: &[Beast]) {
        for i in 0..self.settlers.len() {
            let id = self.settlers[i].id;
            if !gone.iter().any(|b| b.tie(id) >= TRUSTS) {
                continue;
            }
            self.settlers[i].feel(("зверька больше нет", -6.0), self.tick + 2 * FEELING_TICKS);
            self.settlers[i].speech = Some(("А где же наш зверёк?", self.tick + 60));
            self.stats.beast_missed += 1;
            self.live_through(i, Outcome::Missed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;
    use crate::act::Progress;
    use crate::beast::tests::{HOME, pass, watched};

    /// Человек со своим зверьком и полным запасом того, что тот ест.
    fn yard() -> (World, Item) {
        let mut world = watched();
        let kind = Kind::all().find(|&k| world.beast_eats(k)).unwrap();
        let item = Item::Fruit(Fruit { kind, size: Size::Plain, state: State::Fresh });
        *world.stock_mut(item) = 60;
        let s = &mut world.settlers[0];
        (s.traits, s.hunger, s.carry, s.torch) = ([Trait::Kind, Trait::Brave], 0.0, None, 0);
        let id = s.id;
        world.fauna.meet(id);
        world.fauna.beasts[0].hunger = 0.0;
        (world, item)
    }

    fn offers(world: &World) -> Vec<Goal> {
        let mut options = vec![];
        world.weigh_beast(0, &mut options);
        options.into_iter().map(|o| o.0).collect()
    }

    /// Угостить один раз. Взял ли он.
    fn feed(world: &mut World, item: Item) -> bool {
        let (id, before) = (world.fauna.beasts[0].id, world.stats.beast_fed);
        let b = &mut world.fauna.beasts[0];
        (b.pos, b.cheeks) = (Hex::new(3, 0), None);
        b.rethink();
        world.fauna.caches.clear();
        let s = &mut world.settlers[0];
        (s.carry, s.plan) = (Some((item, 1)), [Action::Coax(id)].into());
        let mut work = 0;
        for _ in 0..=COAX_TICKS {
            let step = world.perform(0, Action::Coax(id), &mut work);
            world.settlers[0].work = work;
            pass(world, 1);
            if !matches!(step, Progress::Going) {
                break;
            }
        }
        world.settlers[0].plan.clear();
        world.stats.beast_fed > before
    }

    #[test]
    fn it_comes_closer_with_every_treat_and_at_last_eats_from_the_hand() {
        let (mut world, item) = yard();
        let me = world.settlers[0].id;
        assert_eq!(offers(&world), [Goal::Coax(world.fauna.beasts[0].id)]);
        let mut times = 0;
        while !world.fauna.beasts[0].tame_to(me) {
            assert!(feed(&mut world, item) && world.stats.beast_hand == 0, "раз {times}");
            times += 1;
        }
        assert!((2..=5).contains(&times), "{times}");
        assert!(feed(&mut world, item));
        assert_eq!((world.stats.beast_hand, world.stats.beast_tamed), (1, 1));
        assert!(world.settlers[0].carry.is_none(), "плод достался зверьку");
        assert!(world.settlers[0].tales.iter().any(|t| t.what == Outcome::Tamed));
        // Свой его больше не пугает, даже проходя вплотную.
        let b = world.fauna.beasts[0].clone();
        let s = &mut world.settlers[0];
        (s.pos, s.path) = (b.pos.neighbors()[0], vec![b.pos.neighbors()[1]]);
        assert!(!b.dreads(&world.settlers[0]));
        let mut stranger = world.settlers[0].clone();
        stranger.id = 99;
        assert!(b.dreads(&stranger));
    }

    #[test]
    fn a_tame_one_visits_its_friend_and_eases_loneliness() {
        let (mut world, _) = yard();
        let me = world.settlers[0].id;
        let b = &mut world.fauna.beasts[0];
        b.warm(me, 0.9);
        b.pos = HOME;
        b.rethink();
        world.settlers[0].loneliness = 60.0;
        world.settlers[0].pos = Hex::new(-1, 0);
        pass(&mut world, 400);
        assert!(world.stats.beast_visits > 0);
        assert!(world.settlers[0].loneliness < 40.0, "{}", world.settlers[0].loneliness);
    }

    #[test]
    fn who_was_robbed_shoos_it_and_it_keeps_away_from_that_one_only() {
        let (mut world, _) = yard();
        world.settlers[0].traits = [Trait::Brave; 2];
        world.settlers[0].loneliness = 0.0;
        assert!(offers(&world).is_empty(), "без причины не гоняют и не кормят");
        world.settlers[0].robbed_at = Some(world.tick);
        let id = world.fauna.beasts[0].id;
        assert_eq!(offers(&world), [Goal::Shoo(id)]);
        for _ in 0..2 {
            let b = &mut world.fauna.beasts[0];
            b.pos = Hex::new(2, 0);
            b.rethink();
            assert!(matches!(world.perform(0, Action::Shoo(id), &mut 0), Progress::Going));
            assert_eq!(world.fauna.beasts[0].mood, Mood::Alert);
        }
        let b = &world.fauna.beasts[0];
        assert!(b.shuns(world.settlers[0].id) && b.dreads(&world.settlers[0]), "обходит, даже когда тот сидит");
        let mut other = world.settlers[0].clone();
        other.id = 99;
        assert!(!b.dreads(&other));
        // Страх забывается.
        world.settlers.clear();
        let long = 3 * world.law(Law::BeastForgives) as u32;
        pass(&mut world, long);
        assert!(world.fauna.beasts[0].ties.iter().all(|t| t.1 > DREADS));
    }

    #[test]
    fn a_promise_holds_both_hands_and_only_one_such_rule_fits_the_yard() {
        let (mut world, _) = yard();
        world.settlers[0].pacts = vec![crate::pact::Pact { deed: Deed::Pamper, agreed: true, shamed: 0 }];
        assert!(offers(&world).is_empty());
        world.rules = vec![Deed::Pamper];
        for _ in 0..20 {
            world.recur(0, Deed::Shoo);
        }
        assert!(world.sores.iter().all(|s| s.0 != Deed::Shoo));
    }

    #[test]
    fn who_fed_it_and_who_was_robbed_judge_differently() {
        let (world, _) = yard();
        let with = |bias| {
            let mut s = world.settlers[0].clone();
            s.beast_bias = bias;
            (s.verdict(Deed::Pamper), s.verdict(Deed::Shoo))
        };
        let (friend, robbed) = (with(1.0), with(-1.0));
        assert!(friend.0 > robbed.0 && friend.1 < robbed.1);
    }

    #[test]
    fn it_is_missed_when_the_dark_takes_the_den() {
        let (mut world, _) = yard();
        let me = world.settlers[0].id;
        let b = &mut world.fauna.beasts[0];
        b.warm(me, 0.5);
        b.pos = HOME;
        world.tiles.remove(&HOME);
        pass(&mut world, 1);
        assert!(world.beasts().is_empty() && world.stats.beast_missed == 1);
        assert!(world.settlers[0].tales.iter().any(|t| t.what == Outcome::Missed));
    }

    #[test]
    fn a_treat_it_dislikes_is_taken_back_and_not_offered_again() {
        let (mut world, item) = yard();
        let Some(bad) = Kind::all().find(|&k| !world.beast_eats(k)) else { return };
        world.yard.stock.fill(0);
        let bad = Item::Fruit(Fruit { kind: bad, size: Size::Plain, state: State::Fresh });
        *world.stock_mut(bad) = 60;
        world.fauna.beasts[0].hunger = 1.0;
        assert!(!feed(&mut world, bad));
        assert_eq!(world.settlers[0].carry, Some((bad, 1)), "плод не пропал");
        world.settlers[0].carry = None;
        assert_eq!(world.lure_for(&world.settlers[0]), None);
        *world.stock_mut(item) = 5;
        assert_eq!(world.lure_for(&world.settlers[0]), Some(item));
    }
}
