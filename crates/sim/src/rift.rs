//! Раскол: когда говорили уже не раз, а болит всё сильнее, расходятся к разным кострам.
//!
//! Уходит тот, кому больно, и только туда, где можно жить: к уже горящему второму костру или в лес,
//! который ещё помнит, с дровами и факелом. От обиды не гибнут: в прилив, больным или голодным не уходят,
//! и дом без людей не бросают. Обратно ведёт то же, что и всегда мирит: время или тот, кто пришёл
//! через тьму просить прощения.

use crate::camp::{APART, ARMFUL, CAMP_ROOM, ENOUGH_HOME, KINDLE_TICKS, SETTLED, WOODS};
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::{TORCH_TICKS, Trait};
use crate::world::STEP_TICKS;
use crate::{Cut, Goal, Hex, Item, Settler, Tide, World};

/// Обида слабее этой жить рядом уже не мешает.
const MENDED: f32 = 10.0;
/// Столько тиков после ухода оба остывают: раньше мириться не идут.
const APART_TICKS: u64 = 1_800;
/// Насколько приятен должен быть ушедший, чтобы по нему скучали и без вины.
const MISSED: f32 = 10.0;
/// Сколько гость ждёт, пока с ним смогут поговорить.
const GUEST_TICKS: u64 = 600;
const FEELING_TICKS: u64 = 1_500;

impl World {
    /// С кем у одного огня больше невмоготу: из-за обиды или из-за веры.
    pub(crate) fn unbearable(&self, s: &Settler) -> Option<u32> {
        self.fed_up(s).or_else(|| self.heretic(s))
    }

    /// Обида глубока, её уже высказали в лицо, и всё без толку.
    fn fed_up(&self, s: &Settler) -> Option<u32> {
        // Гость скоро уйдёт сам, от него не бегут.
        let kin = || self.settlers.iter().filter(|o| o.id != s.id && o.hearth == s.hearth && o.guest.is_none());
        let nature = 1.0 + 0.2 * (s.is(Trait::Kind) as i32 - s.is(Trait::Grumpy) as i32) as f32;
        let limit = self.law(Law::RiftAt) * nature;
        let aired = |id: u32| s.grudges.iter().any(|g| g.by == id && g.aired > 0);
        let worst = kin().filter(|o| aired(o.id)).max_by(|a, b| s.hurt_by(a.id).total_cmp(&s.hurt_by(b.id)))?;
        // Ради тех, кто дорог, терпят дольше.
        let dear = kin().filter(|o| o.id != worst.id).map(|o| self.bond(s.id, o.id)).fold(0.0, f32::max);
        (s.hurt_by(worst.id) > limit + dear / 8.0).then_some(worst.id)
    }

    /// Обижен ли человек ещё на того, от кого ушёл, или по-прежнему верит в обратное.
    pub(crate) fn sulks(&self, s: &Settler) -> bool {
        s.left.and_then(|id| self.person(id)).is_some_and(|o| s.hurt_by(o.id) > MENDED || (s.schism && s.opposes(o)))
    }

    /// Ушёл от этого человека и живёт порознь, даже если тот сейчас в гостях.
    pub(crate) fn keeps_away(&self, s: &Settler, id: u32) -> bool {
        s.left == Some(id) && self.person(id).is_some_and(|o| o.hearth != s.hearth || o.guest.is_some())
    }

    /// С кем этот человек сейчас живёт порознь из-за обиды или веры.
    pub fn estranged(&self, s: &Settler) -> Option<&'static str> {
        let id = s.left.filter(|&id| self.keeps_away(s, id) && self.sulks(s))?;
        self.name_of(id)
    }

    /// Причина, по которой ушёл, исчезла: простил, или того человека больше нет.
    pub(crate) fn mended(&self, s: &Settler) -> bool {
        s.left.is_some() && !self.sulks(s)
    }

    fn apart(&self, s: &Settler, id: u32) -> bool {
        self.person(id).is_some_and(|o| o.hearth != s.hearth)
    }

    /// После очередной ссоры впустую приходит мысль: огонь ведь можно развести и отдельно.
    pub(crate) fn muse_on_rift(&mut self, i: usize) {
        let s = &self.settlers[i];
        if s.holds(Truth::Camp) || self.unbearable(s).is_none() {
            return;
        }
        let odds = self.odds(Chance::RiftIdea);
        if self.dawns(i, Glimpse::Truth(Truth::Camp), odds) {
            self.discover(i, Truth::Camp, "догадка");
            self.settlers[i].speech = Some(("Хоть свой костёр разводи…", self.tick + 50));
        }
    }

    /// Уйти от того, с кем рядом невмоготу.
    pub(crate) fn weigh_rift(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Kindle(_)) && self.yards.is_empty() {
            // Дрова уже в руках, решение принято.
            return options.push((s.goal, 2.5));
        }
        let fit = s.health > 60.0 && s.hunger < 55.0 && s.fatigue < 60.0 && s.knows_torch() && !s.heedless();
        let calm = self.sea.tide == Tide::Calm && self.tick > s.moved_at + SETTLED;
        if !fit || !calm || self.on_watch(s.id) || matches!(s.goal, Goal::Move(_)) {
            return;
        }
        let Some(foe) = self.unbearable(s) else { return };
        let lives = |id: u32, at: Hex| self.person(id).is_some_and(|o| o.hearth == at);
        if let Some(yard) = self.yards.iter().find(|y| self.burning(y.pos)) {
            let there = self.settlers.iter().filter(|o| o.hearth == yard.pos).count();
            let room = yard.pos == Hex::ORIGIN || there < CAMP_ROOM && self.folk() >= ENOUGH_HOME - 1;
            // И там не должно быть того, от кого уже уходили.
            if room && !lives(foe, yard.pos) && !s.left.is_some_and(|id| lives(id, yard.pos) && s.hurt_by(id) > MENDED)
            {
                options.push((Goal::Move(yard.pos), 0.8));
            }
        } else if s.holds(Truth::Camp)
            && let Some(hex) = self.rift_site(s)
        {
            options.push((Goal::Kindle(hex), 0.8));
        }
    }

    /// Куда уйти со своим огнём: в тот лес, который ещё помнят и до которого хватит факела.
    fn rift_site(&self, s: &Settler) -> Option<Hex> {
        let spare = self.folk() >= ENOUGH_HOME && self.fire().fuel > 12.0;
        if !spare || !self.yards.is_empty() || self.armload(s).is_none() {
            return None;
        }
        let lasts = |steps: u32| steps * STEP_TICKS as u32 * 8 / 5 + 2 * KINDLE_TICKS < TORCH_TICKS;
        let way = self.reachable(s.pos, true);
        let near = |h: &Hex| h.neighbors().iter().filter_map(|n| way.get(n)).min().copied();
        let fit = |h: &&Hex| APART.contains(&self.to_fire(**h)) && !self.is_safe(**h) && self.campable(**h);
        let sites = way.keys().filter(fit).filter_map(|h| near(h).filter(|&d| lasts(d)).map(|d| (d, *h)));
        sites.filter(|x| self.woods(x.1) >= WOODS).min_by_key(|&(d, h)| (d, h.q, h.r)).map(|x| x.1)
    }

    /// Сколько дров взять с собой, чтобы разжечь огонь, и не последние ли они дома.
    pub(crate) fn armload(&self, s: &Settler) -> Option<(Item, u32)> {
        if s.carry.is_some() {
            return s.carry.filter(|_| Self::armful(s) >= ARMFUL);
        }
        let loads =
            [Cut::Billet, Cut::Stick].map(|cut| (cut, self.stock(Item::Wood(cut)).min(Item::Wood(cut).fits(1))));
        let heat = |&(cut, n): &(Cut, u32)| n as f32 * cut.fire();
        let best = loads.into_iter().max_by(|a, b| heat(a).total_cmp(&heat(b)))?;
        (heat(&best) >= ARMFUL && self.firewood() > heat(&best)).then_some((Item::Wood(best.0), best.1))
    }

    /// Поселился отдельно: запомнить, от кого ушёл. `foe` узнают до переезда.
    pub(crate) fn part_ways(&mut self, i: usize, foe: Option<u32>) {
        // До обиды, от которой уходят, здесь далеко: значит, развела вера.
        let limit = 0.8 * self.law(Law::RiftAt);
        let s = &mut self.settlers[i];
        (s.left, s.schism) = (foe, foe.is_some_and(|id| s.hurt_by(id) <= limit));
        let Some(o) = foe.and_then(|id| self.person(id)) else { return };
        let (name, other, id, now) = (self.settlers[i].name, o.name, o.id, self.tick);
        let about = match self.settlers[i].schism {
            true => "не сошлись, добрый ли дух",
            false => self.sorest(i, id).map_or("", |k| self.settlers[i].grudges[k].deed.judgement().label),
        };
        self.stats.rifts += 1;
        self.log(format!("{name} и {other}: теперь у разных костров, {about}"));
        self.settlers[i].speech = Some(("Здесь мне спокойнее", now + 50));
        self.settlers[i].feel(("наконец-то тихо", 5.0), now + FEELING_TICKS);
        if let Some(j) = self.settlers.iter().position(|s| s.id == id) {
            self.settlers[j].feel(("ушли из-за меня", -5.0), now + FEELING_TICKS);
        }
    }

    /// Вернулся туда, откуда ушёл. Кто простил, тому и тому, другому, легче.
    pub(crate) fn reunite(&mut self, i: usize) {
        let Some(id) = self.settlers[i].left.take() else { return };
        let schism = std::mem::take(&mut self.settlers[i].schism);
        let Some(j) = self.settlers.iter().position(|o| o.id == id) else { return };
        let (a, b, now) = (&self.settlers[i], &self.settlers[j], self.tick);
        if a.hearth != b.hearth || a.hurt_by(id) > MENDED || (schism && a.opposes(b)) {
            return;
        }
        let me = a.id;
        let line = format!("{} и {}: снова у одного костра", a.name, b.name);
        self.stats.reunions += 1;
        self.log(line);
        self.settlers[i].disputes.retain(|d| d.with != id);
        self.settlers[j].disputes.retain(|d| d.with != me);
        for k in [i, j] {
            self.settlers[k].feel(("снова вместе", 8.0), now + FEELING_TICKS);
        }
    }

    // --- тот, из-за кого ушли ---

    /// Хочет ли человек мириться с тем, кто от него ушёл: чувствует вину или скучает.
    pub(crate) fn regrets(&self, s: &Settler, o: &Settler) -> bool {
        let guilty = |g: &crate::society::Grudge| g.by == s.id && (g.softened || s.verdict(g.deed) < -4.0);
        let cooled = self.tick > o.moved_at + APART_TICKS;
        let ready = o.grudges.iter().filter(|g| g.by == s.id).all(|g| g.cool_until < self.tick);
        let moved = o.grudges.iter().any(guilty) || self.regard(s.id, o.id).liking > MISSED;
        // Вера не вина: прощения за неё не просят.
        self.keeps_away(o, s.id) && o.hurt_by(s.id) > MENDED && cooled && ready && moved
    }

    /// Пойти к чужому костру просить прощения.
    pub(crate) fn weigh_visit(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Visit(id) = s.goal {
            if self.person(id).is_some_and(|o| self.apart(s, id) && self.burning(o.hearth)) {
                options.push((s.goal, 2.5));
            }
            return;
        }
        let fit = s.health > 60.0 && s.hunger < 55.0 && s.fatigue < 60.0 && s.carry.is_none() && s.knows_torch();
        // Огонь дома не бросают: кто-то должен остаться при нём.
        let spare = self.folk() >= 2 && self.fire().fuel > 12.0;
        if !fit || !spare || s.heedless() || self.sea.tide != Tide::Calm || self.on_watch(s.id) {
            return;
        }
        let up = |o: &&Settler| !o.asleep() && self.is_safe(o.pos) && self.burning(o.hearth);
        let gone = self.settlers.iter().filter(up).filter(|o| self.apart(s, o.id) && self.regrets(s, o));
        options.extend(gone.map(|o| (Goal::Visit(o.id), 0.62)));
    }

    /// Пришёл мириться: у чужого костра это гость, а не новый жилец.
    pub(crate) fn as_guest(&mut self, i: usize) {
        let s = &self.settlers[i];
        let host = self.settlers.iter().any(|o| o.left == Some(s.id) && o.hearth == s.hearth);
        self.settlers[i].guest = (host && s.hearth != Hex::ORIGIN).then_some(self.tick + GUEST_TICKS);
    }

    /// Пришёл ли этот человек через тьму к тому, кто от него ушёл.
    pub(crate) fn came_far(&self, o: &Settler, by: u32) -> bool {
        o.left == Some(by) && self.person(by).is_some_and(|s| s.pos.distance(o.hearth) <= crate::yard::SPAN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camp::tests::{camped, woodland};
    use crate::society::{Answer, Deed, Grudge};
    use crate::{Action, odds};

    fn sore(world: &mut World, i: usize, by: usize, hurt: f32) {
        let by = world.settlers[by].id;
        let grudge = Grudge {
            by,
            deed: Deed::Noise,
            hurt,
            times: 3,
            told_by: None,
            mistaken: false,
            aired: 1,
            softened: false,
            cool_until: 0,
        };
        world.settlers[i].grudges = vec![grudge];
    }

    /// Все у старого костра, а первый до предела обижен на второго.
    fn bitter() -> World {
        let mut world = woodland();
        world.regards.clear();
        world.tick = SETTLED + 1;
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.carry) = (Hex::new(1, 0), 0, None);
        sore(&mut world, 0, 1, 59.0);
        world
    }

    fn offers(world: &World, i: usize) -> Vec<Goal> {
        let mut options = Vec::new();
        world.weigh_rift(i, &mut options);
        world.weigh_visit(i, &mut options);
        options.into_iter().map(|o| o.0).collect()
    }

    /// Первый ушёл от второго ко второму костру, и с тех пор оба остыли.
    fn parted() -> (World, Hex) {
        let mut world = woodland();
        world.regards.clear();
        sore(&mut world, 0, 1, 59.0);
        let hex = world.camp_site(&world.settlers[0]).expect("место есть");
        assert!(world.found(0, hex));
        world.settlers[0].grudges[0].hurt = 30.0;
        world.tick += APART_TICKS + 1;
        world.relight();
        (world, hex)
    }

    #[test]
    fn one_leaves_only_after_talking_in_vain() {
        let mut world = bitter();
        assert_eq!(world.unbearable(&world.settlers[0]), Some(world.settlers[1].id));
        world.settlers[0].grudges[0].aired = 0;
        assert!(world.unbearable(&world.settlers[0]).is_none(), "сперва говорят в лицо");
        world.settlers[0].grudges[0].aired = 1;
        world.settlers[0].grudges[0].hurt = odds::Law::RiftAt.range().0 * 0.7;
        assert!(world.unbearable(&world.settlers[0]).is_none(), "малую обиду терпят");
    }

    #[test]
    fn a_quarrel_in_vain_brings_the_thought_of_ones_own_fire() {
        let mut world = bitter();
        world.settlers[0].truths.retain(|t| t.0 != Truth::Camp);
        assert!(offers(&world, 0).is_empty());
        for _ in 0..60 {
            world.tick += 1;
            world.settle_quarrel(0, 1, Answer::Stubborn);
        }
        assert!(world.settlers[0].holds(Truth::Camp));
    }

    #[test]
    fn the_sore_one_takes_wood_and_fire_to_the_woods() {
        let mut world = bitter();
        let goals = offers(&world, 0);
        let &[Goal::Kindle(hex)] = goals.as_slice() else { panic!("{goals:?}") };
        assert!(APART.contains(&hex.distance(Hex::ORIGIN)) && world.woods(hex) >= WOODS);
        let plan = world.plan(&world.settlers[0], Goal::Kindle(hex)).expect("дорога есть");
        let at = |f: fn(&Action) -> bool| plan.iter().position(f).unwrap_or_else(|| panic!("{plan:?}"));
        let (take, light) = (at(|a| matches!(a, Action::Take(..))), at(|a| *a == Action::LightTorch));
        assert!(take.max(light) < at(|a| matches!(a, Action::Kindle(_))));
        // В прилив, голодным и когда дома мало людей не уходят.
        world.sea.tide = Tide::Omen;
        assert!(offers(&world, 0).is_empty());
        (world.sea.tide, world.settlers[0].hunger) = (Tide::Calm, 80.0);
        assert!(offers(&world, 0).is_empty());
        world.settlers[0].hunger = 10.0;
        world.settlers.truncate(ENOUGH_HOME - 1);
        assert!(offers(&world, 0).is_empty());
    }

    #[test]
    fn if_a_second_fire_burns_one_moves_there_unless_the_other_lives_there() {
        let (mut world, hex) = camped();
        world.regards.clear();
        world.tick = SETTLED + 1;
        sore(&mut world, 2, 1, 59.0);
        assert_eq!(offers(&world, 2), [Goal::Move(hex)]);
        assert!(world.arrive(2, hex));
        assert!(world.stats.rifts == 1 && world.estranged(&world.settlers[2]).is_some());
        sore(&mut world, 3, 0, 59.0);
        world.settlers[2].hearth = Hex::ORIGIN;
        assert!(offers(&world, 3).is_empty(), "тот, от кого уходят, живёт там же, где костёр");
    }

    #[test]
    fn forgiven_people_come_home_and_the_sore_ones_do_not() {
        let (mut world, hex) = parted();
        let home = |w: &mut World| {
            w.visit(hex);
            w.yard.woodpile[Cut::Stick as usize][0] = 9;
            w.settlers[0].loneliness = 90.0;
            let mut options = Vec::new();
            w.weigh_move(0, &mut options);
            w.visit(Hex::ORIGIN);
            options.iter().any(|o| o.0 == Goal::Move(Hex::ORIGIN))
        };
        assert!(!home(&mut world), "пока болит, тоска не гонит домой");
        world.settlers[0].grudges.clear();
        assert!(home(&mut world) && world.estranged(&world.settlers[0]).is_none());
        assert!(world.arrive(0, Hex::ORIGIN));
        assert_eq!((world.stats.reunions, world.settlers[0].left), (1, None));
    }

    #[test]
    fn the_guilty_one_walks_through_the_dark_to_apologise() {
        let (mut world, hex) = parted();
        world.lamps.iter_mut().for_each(|l| l.fuel = if l.pos == hex { 2.0 } else { 13.0 });
        world.relight();
        world.settlers[1].pos = Hex::new(1, 0);
        world.settlers[1].carry = None;
        let id = world.settlers[0].id;
        assert!(offers(&world, 1).is_empty(), "ни вины, ни тоски");
        world.settlers[0].grudges[0].softened = true;
        assert_eq!(offers(&world, 1), [Goal::Visit(id)]);
        let plan = world.plan(&world.settlers[1], Goal::Visit(id)).expect("дорога есть");
        assert!(plan.contains(&Action::LightTorch) && plan.contains(&Action::Apologize(id)), "{plan:?}");
        // Прийти через тьму — уже половина прощения.
        let me = world.settlers[1].id;
        let yes = |w: &World| (0..400).filter(|&t| w.accepts(0, me, t)).count();
        let shouted = yes(&world);
        world.settlers[1].pos = Hex::new(hex.q - 1, hex.r);
        assert!(yes(&world) > shouted + 80);
        // Поговорив, гость собирается домой.
        world.settlers[1].hearth = hex;
        world.as_guest(1);
        assert!(world.keeps_away(&world.settlers[0], me));
        world.settlers[0].grudges[0].hurt = 59.0;
        assert!(world.unbearable(&world.settlers[0]).is_none(), "от гостя не бегут");
        world.make_up(1, 0, true);
        assert!(world.settlers[1].guest == Some(world.tick) && world.mended(&world.settlers[0]));
    }

    #[test]
    fn a_third_fire_is_never_lit() {
        let (mut world, hex) = camped();
        let s = &mut world.settlers[1];
        (s.pos, s.torch, s.carry) = (Hex::new(hex.q, hex.r + 3), TORCH_TICKS, Some((Item::Wood(Cut::Stick), 8)));
        assert!(!world.found(1, Hex::new(hex.q - 1, hex.r + 3)) && world.yards.len() == 1);
    }
}
