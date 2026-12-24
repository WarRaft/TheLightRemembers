//! Знаки духа. Игрок просит света, ямы или ровной земли, а люди видят, что место засветилось само.
//!
//! Приказа и тут нет. Каждый, кто заметил знак, решает сам, исполнять ли его: по нраву, по мнению о духе
//! и по тому, есть ли в этом толк. За дело берётся только согласный, а знак, который никому не нужен, гаснет.
//!
//! Исполнили — ждут, чем это кончится. Свет открыл куст, воду засыпали, прилив прошёл без беды — дух добрый.
//! Кого-то из послушных схватила тень — дух привёл беду. Связи может и не быть, но людям она видна.

use crate::house::HOME_RADIUS;
use crate::odds::Law;
use crate::society::IN_SIGHT;
use crate::summons::{Debt, HARM, SURE};
use crate::{Chore, Hex, HexSet, Settler, Tide, World};

/// С какого расстояния заметен знак.
const SEEN: u32 = 12;
/// Как часто оглядываются и через сколько тиков передумывают отказавшие.
const GLANCE_TICKS: u64 = 10;
const RETHINK_TICKS: u64 = 600;
/// Столько тиков ждут прилива, а не дождавшись, забывают.
const WATCH_TICKS: u64 = 8_000;
/// Знак надоедает меньше, чем голос, обращённый к тебе одному.
const NUISANCE: f32 = 0.4;
/// Насколько хватает взгляда вокруг нового света.
const REVEALED: u32 = 6;
/// Сколько понимает о духе тот, кто был за, но сам не делал.
const ONLOOKER: f32 = 0.25;
const FEELING_TICKS: u64 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Light,
    Soil(Chore),
}

/// Почему человек решил так.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mind {
    Willing,
    /// Толку в этом нет.
    Useless,
    Weary,
    /// Не доверяет духу.
    Wary,
    /// Сперва спросит у знахаря.
    Asking,
}

#[derive(Clone, Debug)]
pub struct Wish {
    pub hex: Hex,
    pub want: Want,
    /// Кто заметил, что решил и когда.
    minds: Vec<(u32, Mind, u64)>,
    until: u64,
}

/// Человек исполнил знак или поддержал его и ждёт, чем это обернётся.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Watching {
    hex: Hex,
    /// Исполнил сам, а не только был за.
    doer: bool,
    health: f32,
    /// Сколько приливов уже было.
    tides: u32,
    until: u64,
}

impl World {
    /// Дух просит здесь чего-то.
    pub(crate) fn make_wish(&mut self, hex: Hex, want: Want) {
        let until = self.tick + self.law(Law::WishWaits) as u64;
        self.wishes.retain(|w| w.hex != hex);
        self.readings.retain(|r| r.hex != hex);
        self.wishes.push(Wish { hex, want, minds: Vec::new(), until });
    }

    pub(crate) fn asked_of(&self, hex: Hex, chore: Chore) -> bool {
        self.wishes.iter().any(|w| w.hex == hex && w.want == Want::Soil(chore))
    }

    /// Согласен ли этот человек исполнить знак. Просьбу не от духа исполняют все.
    pub(crate) fn wills(&self, s: &Settler, hex: Hex) -> bool {
        let wish = self.wishes.iter().find(|w| w.hex == hex);
        wish.is_none_or(|w| w.minds.iter().any(|m| m.0 == s.id && m.1 == Mind::Willing))
    }

    /// Нашёлся ли хоть один согласный: тогда для знака готовят всё нужное.
    pub(crate) fn agreed(&self, hex: Hex) -> bool {
        self.settlers.iter().any(|s| self.wills(s, hex))
    }

    /// Кто за, кто против и кто ещё хочет спросить у знахаря: для подсказки.
    pub fn opinions(&self, hex: Hex) -> [Vec<&'static str>; 3] {
        let minds = || self.wishes.iter().filter(|w| w.hex == hex).flat_map(|w| &w.minds);
        let names = |fits: fn(Mind) -> bool| {
            minds().filter(|m| fits(m.1)).filter_map(|m| self.person(m.0)).map(|p| p.name).collect()
        };
        [
            names(|m| m == Mind::Willing),
            names(|m| !matches!(m, Mind::Willing | Mind::Asking)),
            names(|m| m == Mind::Asking),
        ]
    }

    /// Какой толк в просьбе с виду: от минуса до плюса.
    pub(crate) fn merit(&self, wish: &Wish) -> f32 {
        let hex = wish.hex;
        match wish.want {
            // Дрова на исходе — не до лишних огней, а у костра и без того светло.
            Want::Light if self.fire_is_dying() => -0.6,
            Want::Light if self.to_fire(hex) <= 3 => -0.25,
            Want::Light => 0.2,
            // Яма во дворе — под ногами у всех.
            Want::Soil(Chore::Dig) if self.to_fire(hex) <= HOME_RADIUS => -0.15,
            Want::Soil(Chore::Dig) => 0.0,
            Want::Soil(Chore::Fill) if self.depth(hex).is_some() => 0.2,
            Want::Soil(Chore::Fill) => 0.1,
        }
    }

    /// Кубика здесь нет, как и в ответе на зов. Но просят о деле на свету, поэтому доверия нужно меньше.
    /// `word` — что добавило к мнению услышанное толкование.
    pub(crate) fn judge_wish(&self, s: &Settler, wish: &Wish, word: f32) -> Mind {
        let esteem = s.esteem.unwrap_or(0.0) + word;
        let trust = 0.45 + s.openness() + 0.8 * esteem;
        let weary = 0.2 * (s.pestered - 1.0).max(0.0);
        let worth = self.merit(wish);
        match () {
            _ if esteem <= -SURE => Mind::Wary,
            _ if trust + worth >= weary => Mind::Willing,
            _ if trust + worth >= 0.0 => Mind::Weary,
            _ if trust >= 0.0 => Mind::Useless,
            _ => Mind::Wary,
        }
    }

    /// Заметить знаки, дождаться последствий и забыть то, что никому не нужно.
    pub(crate) fn tend_wishes(&mut self) {
        self.behold();
        self.await_outcome();
        if self.wishes.is_empty() {
            return;
        }
        let now = self.tick;
        for w in self.wishes.iter().filter(|w| now >= w.until) {
            self.sites.retain(|&h| h != w.hex);
            self.chores.retain(|c| c.0 != w.hex);
        }
        let (sites, chores) = (&self.sites, &self.chores);
        self.wishes.retain(|w| match w.want {
            Want::Light => sites.contains(&w.hex),
            Want::Soil(chore) => chores.contains(&(w.hex, chore)),
        });
        if !now.is_multiple_of(GLANCE_TICKS) {
            return;
        }
        let mut wishes = std::mem::take(&mut self.wishes);
        for wish in &mut wishes {
            for i in 0..self.settlers.len() {
                self.notice(i, wish);
            }
        }
        self.wishes = wishes;
    }

    fn notice(&mut self, i: usize, wish: &mut Wish) {
        let s = &self.settlers[i];
        let told = self.told_at(s.id, wish.hex);
        let before = wish.minds.iter().position(|m| m.0 == s.id);
        let settled = before.is_some_and(|k| {
            let (_, mind, at) = wish.minds[k];
            match mind {
                // Услышал толкование — подумает ещё раз.
                _ if told.is_some_and(|t| t > at) => false,
                Mind::Asking => s.riddle.is_some_and(|r| r.hex == wish.hex),
                Mind::Willing => true,
                _ => self.tick < at + RETHINK_TICKS,
            }
        });
        let sees = !s.asleep() && s.spell.is_none() && s.outburst.is_none() && s.pos.distance(wish.hex) <= SEEN;
        if settled || !sees {
            return;
        }
        if s.revered {
            self.proclaim(i, wish.hex, Some(wish));
        }
        let s = &self.settlers[i];
        let ask = before.is_none() && s.riddle.is_none() && self.would_ask(s, wish.hex);
        let mind = match self.own_reading(s.id, wish.hex) {
            // Своего слова знахарь держится сам.
            Some(true) => Mind::Willing,
            Some(false) => Mind::Wary,
            None if ask => Mind::Asking,
            None => self.judge_wish(s, wish, self.word(s, wish.hex)),
        };
        if ask {
            self.puzzle(i, wish.hex, false);
        }
        let s = &self.settlers[i];
        let entry = (s.id, mind, self.tick);
        // Вслух говорит первый, кто заметил, и всякий, кто решил иначе, чем все до него.
        let news = before.is_none() && wish.minds.iter().all(|m| m.1 != mind);
        match before {
            Some(k) => wish.minds[k] = entry,
            None => wish.minds.push(entry),
        }
        let line = match (mind, wish.want) {
            (Mind::Willing, Want::Light) => "Дух хочет здесь света. Сделаем",
            (Mind::Willing, Want::Soil(Chore::Dig)) => "Дух велит копать. Ладно",
            (Mind::Willing, Want::Soil(Chore::Fill)) => "Дух хочет ровной земли. Ладно",
            (Mind::Useless, _) => "И зачем это духу? Без меня",
            (Mind::Weary, _) => "Опять знак… Хватит уже",
            (Mind::Asking, _) => "Знак… Спрошу, к чему он",
            (Mind::Wary, _) => "Не трогайте! Знак недобрый",
        };
        let now = self.tick;
        let s = &mut self.settlers[i];
        s.think_of_spirit(0.0);
        if before.is_none() {
            s.pestered += NUISANCE;
        }
        if news && s.speech.is_none() {
            s.speech = Some((line, now + 50));
        }
        // Кто за, а кто против, и оба твёрдо знают почему: спорят над самим знаком.
        if matches!(mind, Mind::Willing | Mind::Wary) {
            let pos = self.settlers[i].pos;
            let rival = |m: &&(u32, Mind, u64)| m.1 != mind && matches!(m.1, Mind::Willing | Mind::Wary);
            let near =
                |id| self.settlers.iter().position(|o| o.id == id && !o.asleep() && o.pos.distance(pos) <= IN_SIGHT);
            let rivals: Vec<usize> = wish.minds.iter().filter(rival).filter_map(|m| near(m.0)).collect();
            for j in rivals {
                self.argue(i, j);
            }
        }
    }

    /// Знак исполнен. Ждать последствий будут все, кто был за.
    pub(crate) fn fulfil(&mut self, i: usize, hex: Hex) {
        let Some(k) = self.wishes.iter().position(|w| w.hex == hex) else { return };
        let wish = self.wishes.remove(k);
        self.stats.granted += 1;
        let me = self.settlers[i].id;
        let (tides, until) = (self.sea.count, self.tick + WATCH_TICKS);
        let willing = |id: u32| id == me || wish.minds.iter().any(|m| m.0 == id && m.1 == Mind::Willing);
        for s in self.settlers.iter_mut().filter(|s| willing(s.id)) {
            s.watching = Some(Watching { hex, doer: s.id == me, health: s.health, tides, until });
        }
        match wish.want {
            Want::Light => self.unveiled = Some((hex, self.safe.clone())),
            Want::Soil(_) => {}
        }
    }

    /// На месте воды теперь земля: польза видна сразу.
    pub(crate) fn dried_for_spirit(&mut self, i: usize) {
        if self.settlers[i].watching.is_some() {
            self.bless("дух знал, где пройти");
        }
    }

    /// Что открыл новый свет.
    fn behold(&mut self) {
        // Свет разойдётся только к концу того тика, в который его поставили.
        let Some((hex, before)) = self.unveiled.take() else { return };
        let fresh = |h: &&Hex| h.distance(hex) <= REVEALED && !before.contains(h);
        if self.safe.iter().filter(fresh).any(|h| self.bounteous(*h)) {
            self.bless("свет духа открыл добро");
        }
    }

    fn await_outcome(&mut self) {
        let now = self.tick;
        let mut passed = false;
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            let Some(w) = s.watching else { continue };
            if self.gripped(s.id).is_some() || w.health - s.health > HARM {
                self.curse(i);
            } else if now >= w.until {
                self.settlers[i].watching = None;
            } else if self.sea.tide == Tide::Calm && self.sea.count > w.tides {
                passed = true;
            }
        }
        if passed {
            self.bless("прилив прошёл без беды");
        }
    }

    /// Послушались не зря.
    fn bless(&mut self, why: &'static str) {
        let (by, until) = (0.5 * self.law(Law::CallTakes), self.tick + FEELING_TICKS);
        let (mut places, mut blessed) = (Vec::new(), Vec::new());
        for (i, s) in self.settlers.iter_mut().enumerate() {
            let Some(w) = s.watching.take() else { continue };
            places.push(w.hex);
            blessed.push(i);
            s.insight += if w.doer { 1.0 } else { ONLOOKER };
            s.think_of_spirit(by);
            s.feel((why, 4.0), until);
            // За малое дело благодарят, только если уже верят.
            if s.esteem.is_some_and(|e| e >= SURE) && s.owes.is_none() {
                s.owes = Some(Debt::Thanks);
            }
        }
        for i in blessed {
            self.credit_rite(i);
        }
        self.settle_readings(&places, true);
        self.stats.blessed += 1;
        self.log(format!("Послушали духа: {why}"));
    }

    /// Послушались на свою беду.
    fn curse(&mut self, i: usize) {
        let (by, until) = (-0.5 * self.law(Law::CallTakes), self.tick + FEELING_TICKS);
        let s = &mut self.settlers[i];
        let Some(w) = s.watching.take() else { return };
        s.insight += if w.doer { 1.0 } else { ONLOOKER };
        s.think_of_spirit(by);
        s.feel(("знак духа привёл беду", -5.0), until);
        if s.esteem.is_some_and(|e| e <= -SURE) {
            s.owes = Some(Debt::Fear);
        }
        let name = s.name;
        self.settle_readings(&[w.hex], false);
        self.stats.cursed += 1;
        self.log(format!("{name}: знак духа привёл беду"));
    }

    /// Игрок убрал стоявший огонь: люди видят, как свет погас сам собой.
    pub(crate) fn light_vanished(&mut self, hex: Hex) {
        let (by, until) = (-0.3 * self.law(Law::CallTakes), self.tick + FEELING_TICKS);
        let saw = |s: &&mut Settler| !s.asleep() && s.pos.distance(hex) <= SEEN;
        for s in self.settlers.iter_mut().filter(saw) {
            s.think_of_spirit(by);
            s.feel(("свет погас сам собой", -3.0), until);
        }
        self.log("Свет погас, хотя никто его не трогал".into());
    }
}

pub(crate) type Unveiled = Option<(Hex, HexSet)>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goal;
    use crate::camp::tests::woodland;
    use crate::settler::Trait;

    const RIM: Hex = Hex { q: 7, r: 0 };

    fn home() -> World {
        let mut world = woodland();
        for (k, s) in world.settlers.iter_mut().enumerate() {
            (s.pos, s.torch, s.carry) = (Hex::new(1, k as i32 - 2), 0, None);
            s.traits = [Trait::Kind, Trait::Chatty];
        }
        world.relight();
        assert!(world.is_safe(RIM));
        world
    }

    fn look(world: &mut World) {
        world.tick = world.tick.next_multiple_of(GLANCE_TICKS);
        world.tend_wishes();
    }

    fn wants_light(world: &World, i: usize) -> bool {
        world.weigh(i).iter().any(|o| o.0 == Goal::Build(RIM))
    }

    #[test]
    fn a_wish_is_carried_out_only_by_those_who_agree() {
        let mut world = home();
        world.settlers[1].esteem = Some(-0.6);
        world.toggle_site(RIM);
        assert!(!wants_light(&world, 0), "знака ещё никто не заметил");
        look(&mut world);
        assert!(wants_light(&world, 0) && !wants_light(&world, 1));
        let [yes, no, _] = world.opinions(RIM);
        assert!(yes.contains(&world.settlers[0].name) && no == [world.settlers[1].name]);
    }

    #[test]
    fn a_pointless_wish_finds_no_one() {
        let mut world = home();
        world.settlers.iter_mut().for_each(|s| s.esteem = Some(0.0));
        world.lamps[0].fuel = 1.0;
        world.yard.woodpile = Default::default();
        assert!(world.fire_is_dying());
        let wish = Wish { hex: RIM, want: Want::Light, minds: Vec::new(), until: 0 };
        assert_ne!(world.judge_wish(&world.settlers[0], &wish, 0.0), Mind::Willing);
    }

    #[test]
    fn an_unwanted_wish_fades_and_the_offended_may_change_their_mind() {
        let mut world = home();
        world.settlers.iter_mut().for_each(|s| s.esteem = Some(-0.6));
        world.toggle_site(RIM);
        look(&mut world);
        assert!(!world.agreed(RIM) && world.sites == [RIM]);
        // Помирились с духом — посмотрят на знак иначе.
        world.settlers[0].esteem = Some(0.5);
        world.tick += RETHINK_TICKS;
        look(&mut world);
        assert!(world.agreed(RIM));
        world.tick = world.wishes[0].until;
        world.tend_wishes();
        assert!(world.sites.is_empty() && world.wishes.is_empty());
    }

    #[test]
    fn what_comes_after_is_laid_at_the_spirits_door() {
        let after = |event: fn(&mut World)| {
            let mut world = home();
            world.toggle_site(RIM);
            look(&mut world);
            world.fulfil(0, RIM);
            world.unveiled = None;
            event(&mut world);
            world.tend_wishes();
            world.settlers[0].esteem.unwrap()
        };
        let harm = after(|w| w.settlers[0].health -= HARM + 1.0);
        let tide = after(|w| w.sea.count += 1);
        assert!(harm < 0.0 && tide > 0.0 && after(|_| {}) == 0.0, "{harm} {tide}");
    }

    #[test]
    fn light_that_shows_something_useful_is_a_blessing() {
        let shown = |logs: u32| {
            let mut world = home();
            world.toggle_site(RIM);
            look(&mut world);
            let far = Hex::new(RIM.q + 3, 0);
            world.safe.remove(&far);
            world.fulfil(0, RIM);
            world.safe.insert(far);
            world.tiles.get_mut(&far).unwrap().logs = logs;
            world.tend_wishes();
            world.settlers[0].esteem.unwrap()
        };
        assert!(shown(1) > 0.0 && shown(0) == 0.0);
    }

    #[test]
    fn putting_out_a_light_frightens_people() {
        let mut world = home();
        world.lamps.push(crate::Lamp { pos: RIM, fuel: 5.0, oil: false, fire: false });
        world.toggle_site(RIM);
        assert!(world.lamps.iter().all(|l| l.pos != RIM) && world.settlers[0].esteem.unwrap() < 0.0);
        // Отменить просьбу, которой никто не исполнил, не страшно.
        let mut world = home();
        world.toggle_site(RIM);
        world.toggle_site(RIM);
        assert!(world.sites.is_empty() && world.settlers[0].esteem.is_none());
    }
}
