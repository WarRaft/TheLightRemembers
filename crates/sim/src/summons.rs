//! Зов духа. Игрок показывает человеку место, а человек слышит, что его туда тянет.
//!
//! Кто зовёт, не знает никто. Идти или нет, человек решает сам: по характеру, по тому, что видит вокруг,
//! и по тому, чем кончались прежние зовы. Приказа здесь нет, есть просьба того, кого не видно.
//!
//! О духе судят по последствиям. Сходил и нашёл плоды — добрый. Пошёл и угодил к теням — злой, даже если
//! это совпадение. Своё мнение люди пересказывают. Злого задабривают, доброго благодарят: оставляют еду
//! у кромки света и ждут, примет ли. Забрать дар может игрок, а может и тьма, и отличить их нельзя.

use crate::odds::Law;
use crate::settler::{TORCH_TICKS, Trait};
use crate::society::IN_SIGHT;
use crate::world::STEP_TICKS;
use crate::{Goal, Hex, Item, Settler, Tide, World};

/// Сколько тиков зов тянет и сколько ещё ждут, чем всё обернётся.
const CALL_TICKS: u64 = 1_000;
const AFTER_TICKS: u64 = 400;
/// Сколько здоровья надо потерять, чтобы винить духа.
pub(crate) const HARM: f32 = 8.0;
/// С такого мнения духа считают добрым, а с обратного — злым.
pub const SURE: f32 = 0.3;
/// Столько опасности — и звать туда может только злой дух.
const DEADLY: f32 = 0.65;
/// Сколько тиков место во тьме, прежде чем с него пропадёт дар.
const DARK_TAKES: u64 = 100;
pub(crate) const LOOK_TICKS: u32 = 40;
pub(crate) const OFFER_TICKS: u32 = 50;
const FEELING_TICKS: u64 = 1_500;

/// Зов, на который человек пошёл.
#[derive(Clone, Debug)]
pub struct Summons {
    pub hex: Hex,
    /// До какого тика идут, а придя — до какого ждут последствий.
    pub(crate) until: u64,
    pub arrived: bool,
    /// Нашлось ли там что-нибудь дельное.
    pub(crate) found: bool,
    /// Перед дорогой уже просили духа.
    pub(crate) pleaded: bool,
    /// Здоровье, с которым шёл.
    health: f32,
    /// Кто слышал, что человек пошёл на зов.
    heard: Vec<u32>,
}

/// За что человек в долгу перед духом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Debt {
    /// Задобрить злого.
    Fear,
    /// Поблагодарить доброго.
    Thanks,
}

/// Что оставляют духу.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift {
    Food(Item),
    /// Подвеска из этой руды.
    Charm(crate::Ore),
}

impl Gift {
    pub fn label(self) -> String {
        match self {
            Gift::Food(item) => item.label(),
            Gift::Charm(_) => "подвеска".into(),
        }
    }
}

/// Дар, оставленный духу у кромки света.
#[derive(Clone, Copy, Debug)]
pub struct Offering {
    pub hex: Hex,
    pub gift: Gift,
    pub by: u32,
    pub why: Debt,
    pub(crate) until: u64,
}

/// Что человек ответил на зов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Goes,
    /// Спит, и зов ему приснился. Решит, когда проснётся.
    Dreams,
    /// Есть дела важнее.
    Busy,
    /// Слишком часто зовут.
    Weary,
    Doubts,
    /// Сперва спросит у знахаря.
    Asks,
    /// Туда может звать только злой дух.
    Evil,
}

impl Settler {
    /// Насколько по характеру склонен слушать голоса.
    pub(crate) fn openness(&self) -> f32 {
        let nature = |t, by| if self.is(t) { by } else { 0.0 };
        0.2 * self.curiosity() + nature(Trait::Curious, 0.15) + nature(Trait::Brave, 0.12)
            - nature(Trait::Careful, 0.15)
            - nature(Trait::Grumpy, 0.12)
    }

    /// Что думает о духе, если о нём знает.
    pub fn view_of_spirit(&self) -> Option<&'static str> {
        Some(match self.esteem? {
            e if e >= SURE => "Верит: дух добрый",
            e if e <= -SURE => "Боится: дух злой",
            _ => "Не знает, добрый ли дух",
        })
    }

    pub(crate) fn think_of_spirit(&mut self, by: f32) {
        self.esteem = Some((self.esteem.unwrap_or(0.0) + by).clamp(-1.0, 1.0));
    }
}

impl World {
    pub fn offerings(&self) -> &[Offering] {
        &self.offerings
    }

    /// Позвать человека в это место. `None` — он не слышит: под чарами или сорвался.
    pub fn beckon(&mut self, id: u32, hex: Hex) -> Option<Reply> {
        let i = self.settlers.iter().position(|s| s.id == id)?;
        let now = self.tick;
        let s = &self.settlers[i];
        if s.spell.is_some() || s.outburst.is_some() {
            return None;
        }
        if s.asleep() {
            let s = &mut self.settlers[i];
            s.think_of_spirit(0.0);
            s.dreamt = Some(hex);
            s.speech = Some(("Мм… кто зовёт?..", now + 40));
            return Some(Reply::Dreams);
        }
        // Показать другое место тому, кто уже идёт, — тот же зов, а не новый.
        let going = s.summons.as_ref().is_some_and(|c| !c.arrived);
        let reply = match self.judge_call(s, hex) {
            Reply::Doubts if self.would_ask(s, hex) => Reply::Asks,
            reply => reply,
        };
        let first = s.esteem.is_none();
        let line = match reply {
            Reply::Goes if first => "Кто-то зовёт… Схожу",
            Reply::Goes => "Дух зовёт. Иду",
            Reply::Dreams | Reply::Busy => "Не до духов сейчас",
            Reply::Weary => "Оставь меня, дух!",
            Reply::Doubts if first => "Кто здесь?.. Чудится",
            Reply::Doubts => "Не пойду. Мало ли кто зовёт",
            Reply::Asks => "Спрошу сперва, что это значит",
            Reply::Evil => "Там погибель. Это злой дух!",
        };
        let takes = self.law(Law::CallTakes);
        let heard = self.listeners(i);
        let s = &mut self.settlers[i];
        s.think_of_spirit(0.0);
        s.speech = Some((line, now + 50));
        if !going {
            s.pestered += 1.0;
        }
        match reply {
            Reply::Goes => {
                let health = s.health;
                s.summons = Some(Summons {
                    hex,
                    until: now + CALL_TICKS,
                    arrived: false,
                    found: false,
                    pleaded: false,
                    health,
                    heard,
                });
                s.given_up.retain(|g| !matches!(g.0, Goal::Heed(_)));
                self.stats.heeded += 1;
                self.rethink(i);
            }
            Reply::Asks => {
                self.puzzle(i, hex, true);
                self.rethink(i);
            }
            Reply::Evil => {
                s.think_of_spirit(-0.4 * takes);
                s.insight += 0.5;
                // Задабривают того, кого уже есть за что бояться, а не за одно слово.
                if s.esteem.is_some_and(|e| e <= -SURE) {
                    s.owes = Some(Debt::Fear);
                }
                s.feel(("дурной зов", -4.0), now + FEELING_TICKS);
            }
            _ => {}
        }
        Some(reply)
    }

    /// Кто не спит и рядом.
    fn listeners(&self, i: usize) -> Vec<u32> {
        let me = &self.settlers[i];
        let near = |s: &&Settler| s.id != me.id && !s.asleep() && s.pos.distance(me.pos) <= IN_SIGHT;
        self.settlers.iter().filter(near).map(|s| s.id).collect()
    }

    /// Насколько опасно туда идти, если судить по тому, что видно человеку. От единицы — верная гибель.
    pub(crate) fn peril(&self, s: &Settler, hex: Hex) -> f32 {
        if self.is_safe(hex) {
            return 0.0;
        }
        // Кто не знает, как ходить с огнём, во тьму не сунется, но зла в зове не видит.
        if !s.knows_torch() {
            return DEADLY - 0.01;
        }
        let steps = s.pos.distance(hex);
        // Туда и обратно одного факела должно хватить: новый зажигают только у костра.
        let light = if self.is_safe(s.pos) { TORCH_TICKS } else { s.torch };
        let there = steps * STEP_TICKS as u32 * 8 / 5 + LOOK_TICKS;
        if light < there + self.way_back(hex) {
            return 1.0;
        }
        let tide = match self.sea.tide {
            Tide::Calm => 0.0,
            Tide::Omen => 0.3,
            Tide::High => 0.8,
        };
        let seen = |x: &&crate::Shade| !x.hidden() && x.pos.distance(hex).min(x.pos.distance(s.pos)) <= 6;
        let shades = 0.35 * self.shades.iter().filter(seen).count() as f32;
        let frail = if s.health < 50.0 { 0.3 } else { 0.0 };
        0.1 + steps as f32 / 60.0 + tide + shades + frail
    }

    /// Идти ли на зов. Кубика здесь нет: только нрав, опыт и то, что вокруг.
    fn judge_call(&self, s: &Settler, hex: Hex) -> Reply {
        let peril = self.peril(s, hex);
        let esteem = s.esteem.unwrap_or(0.0) + self.word(s, hex);
        let weary = 0.2 * (s.pestered - 1.0).max(0.0);
        let trust = 0.15 + s.openness() + 0.8 * esteem;
        match () {
            _ if peril >= DEADLY || (peril > 0.25 && esteem <= -SURE) => Reply::Evil,
            _ if s.hunger > 75.0 || s.fatigue > 85.0 || s.health < 35.0 || self.on_watch(s.id) => Reply::Busy,
            _ if trust >= peril + weary => Reply::Goes,
            _ if trust >= peril => Reply::Weary,
            _ => Reply::Doubts,
        }
    }

    pub(crate) fn weigh_summons(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Some(call) = s.summons.as_ref().filter(|c| !c.arrived && !self.awaits_rite(s)) {
            options.push((Goal::Heed(call.hex), 1.4));
        }
        if s.owes.is_none() || !self.is_safe(s.pos) || self.is_high() || s.hunger > 60.0 {
            return;
        }
        if let Goal::Offer(..) = s.goal {
            return options.push((s.goal, 0.75));
        }
        if s.carry.is_none()
            && let Some(item) = self.gift()
            && let Some(hex) = self.altar(s)
        {
            options.push((Goal::Offer(item, hex), 0.55));
        }
    }

    /// Что не жалко отдать: еды должно остаться на всех.
    fn gift(&self) -> Option<Item> {
        if self.meals() < self.folk() as f32 + 1.0 {
            return None;
        }
        let good = |i: &Item| matches!(i, Item::Fruit(f) if f.state != crate::fruit::State::Rotten);
        let have = Item::foods().filter(good).filter(|&i| self.stock(i) > 1);
        have.max_by_key(|&i| (self.stock(i), i.index()))
    }

    /// Дар кладут на самой кромке, где свет уже кончается.
    pub(crate) fn altar(&self, s: &Settler) -> Option<Hex> {
        let rim = |h: &Hex| h.neighbors().iter().any(|n| !self.is_safe(*n));
        let bare = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.plain() && t.heap.is_empty()) && !self.built_on(*h);
        let taken = |h: &Hex| self.offerings.iter().any(|o| o.hex == *h);
        let reach = self.reachable(s.pos, false).into_iter().filter(|(h, _)| rim(h) && bare(h) && !taken(h));
        reach.min_by_key(|&(h, d)| (d, h.q, h.r)).map(|x| x.0)
    }

    /// Есть ли здесь то, ради чего стоило прийти.
    pub(crate) fn bounteous(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_some_and(|t| {
            t.crop.is_some_and(|c| c.left.iter().any(|&n| n > 0)) || t.logs > 0 || t.pelts > 0 || t.vein.is_some()
        })
    }

    /// Дошёл и осмотрелся.
    pub(crate) fn attend(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        let useful = |h: &Hex| !self.is_safe(*h) && self.bounteous(*h);
        let found = useful(&pos) || pos.neighbors().iter().any(useful);
        let line =
            if found { "Вот зачем ты звал!" } else { "Ну вот, пришли. И что здесь?" };
        let now = self.tick;
        let s = &mut self.settlers[i];
        s.speech = Some((line, now + 50));
        if let Some(call) = &mut s.summons {
            (call.arrived, call.found, call.until) = (true, found, now + AFTER_TICKS);
        }
    }

    /// Чем обернулся зов: по этому о духе и судят.
    fn conclude(&mut self, i: usize, sign: f32) {
        let Some(call) = self.settlers[i].summons.take() else { return };
        let by = sign * self.law(Law::CallTakes);
        self.wiser(i, sign.abs());
        self.settle_readings(&[call.hex], sign > 0.0);
        if sign.abs() >= 1.0 {
            self.call_answered(self.settlers[i].id, sign > 0.0);
        }
        if sign >= 1.0 {
            self.credit_rite(i);
        }
        let until = self.tick + FEELING_TICKS;
        let s = &mut self.settlers[i];
        s.think_of_spirit(by);
        let name = s.name;
        if sign >= 1.0 {
            s.owes = Some(Debt::Thanks);
            s.feel(("дух не обманул", 6.0), until);
            self.stats.blessed += 1;
            self.log(format!("{name}: зов привёл к добру"));
        } else if sign <= -1.0 {
            s.owes = Some(Debt::Fear);
            s.feel(("дух завёл в беду", -6.0), until);
            self.stats.cursed += 1;
            self.log(format!("{name}: зов привёл к беде"));
        } else {
            s.feel(("зря послушал зов", -2.0), until);
        }
        // Кто слышал, как человек уходил, тот делает выводы и для себя.
        for s in self.settlers.iter_mut().filter(|s| call.heard.contains(&s.id)) {
            s.think_of_spirit(0.4 * by);
        }
    }

    /// Ушёл на зов и не вернулся.
    pub(crate) fn blame_spirit(&mut self, dead: &Settler) {
        let Some(call) = &dead.summons else { return };
        self.settle_readings(&[call.hex], false);
        self.call_answered(dead.id, false);
        let (by, until) = (-1.5 * self.law(Law::CallTakes), self.tick + 2 * FEELING_TICKS);
        for s in self.settlers.iter_mut().filter(|s| call.heard.contains(&s.id)) {
            s.think_of_spirit(by);
            s.owes = Some(Debt::Fear);
            s.feel(("дух увёл человека", -8.0), until);
        }
    }

    /// Положил дар у кромки.
    pub(crate) fn lay_offering(&mut self, i: usize, item: Item, hex: Hex) -> bool {
        let s = &mut self.settlers[i];
        let Some((have, n)) = s.carry else { return false };
        if have != item || s.owes.is_none() {
            return false;
        }
        s.carry = (n > 1).then_some((item, n - 1));
        self.lay_gift(i, Gift::Food(item), hex)
    }

    /// Что бы ни положили, ждут от этого одного и того же.
    pub(crate) fn lay_gift(&mut self, i: usize, gift: Gift, hex: Hex) -> bool {
        let waits = self.law(Law::GiftWaits) as u64;
        let s = &mut self.settlers[i];
        let Some(why) = s.owes else { return false };
        s.owes = None;
        let (by, name) = (s.id, s.name);
        self.offerings.push(Offering { hex, gift, by, why, until: self.tick + waits });
        self.stats.offered += 1;
        let what =
            if why == Debt::Fear { "задобрить духа" } else { "поблагодарить духа" };
        let thing = if let Gift::Food(_) = gift { "еда" } else { "подвеска" };
        self.log(format!("{name}: {thing} у кромки, чтобы {what}"));
        true
    }

    /// Принять дар. `false` — здесь его нет.
    pub fn accept(&mut self, hex: Hex) -> bool {
        let Some(k) = self.offerings.iter().position(|o| o.hex == hex) else { return false };
        let gift = self.offerings.remove(k);
        let by = self.law(Law::GiftPleases) * self.worth_of(gift.gift);
        self.answered(gift, by, "дух принял дар", 6.0);
        self.stats.accepted += 1;
        true
    }

    /// Дар пропал или остался лежать: это видят и тот, кто его принёс, и те, кто рядом.
    fn answered(&mut self, gift: Offering, by: f32, label: &'static str, value: f32) {
        let until = self.tick + FEELING_TICKS;
        let near = |s: &Settler| s.id == gift.by || (!s.asleep() && s.pos.distance(gift.hex) <= IN_SIGHT);
        for s in self.settlers.iter_mut().filter(|s| near(s)) {
            s.think_of_spirit(if s.id == gift.by { by } else { 0.5 * by });
            s.insight += if s.id == gift.by { 0.5 } else { 0.0 };
            s.feel((label, value), until);
            if by > 0.0 {
                s.pestered = 0.0;
                s.strain = (s.strain - 5.0).max(0.0);
            }
        }
        if let Some(name) = self.name_of(gift.by) {
            self.log(format!("{name}: {label}"));
        }
    }

    /// Последствия зовов, забывание назойливости и судьба даров.
    pub(crate) fn tend_spirit(&mut self) {
        let now = self.tick;
        let fades = 0.5f32.powf(1.0 / self.law(Law::CallFades));
        for i in 0..self.settlers.len() {
            self.settlers[i].pestered *= fades;
            if !self.settlers[i].asleep()
                && let Some(hex) = self.settlers[i].dreamt.take()
            {
                self.settlers[i].feel(("снилось, что зовут", -1.0), now + FEELING_TICKS);
                self.beckon(self.settlers[i].id, hex);
            }
            let s = &self.settlers[i];
            let Some(call) = &s.summons else { continue };
            let harmed = self.gripped(s.id).is_some() || call.health - s.health > HARM;
            let over = now >= call.until;
            let sign = match () {
                _ if harmed => -1.0,
                _ if !over => continue,
                _ if call.found => 1.0,
                _ if call.arrived => -0.2,
                // Не дошёл: винить некого.
                _ => 0.0,
            };
            if sign == 0.0 {
                self.settlers[i].summons = None;
            } else {
                self.conclude(i, sign);
            }
        }
        if self.offerings.is_empty() {
            return;
        }
        let gone = |w: &World, o: &Offering| {
            let dark = |t: &crate::Tile| t.dark_since.is_some_and(|at| now > at + DARK_TAKES);
            w.tiles.get(&o.hex).is_none_or(dark)
        };
        let (taken, left): (Vec<_>, Vec<_>) = self.offerings.iter().partition(|o| gone(self, o));
        let (spurned, waiting): (Vec<_>, Vec<_>) = left.into_iter().partition(|o: &Offering| now >= o.until);
        self.offerings = waiting;
        for gift in taken {
            // Взяла тьма, но с виду — принял дух.
            let by = self.law(Law::GiftPleases) * self.worth_of(gift.gift);
            self.answered(gift, by, "дух принял дар", 6.0);
        }
        for gift in spurned {
            self.answered(gift, -0.5 * self.law(Law::GiftPleases), "дух не взял дар", -4.0);
        }
    }

    /// За разговором мнения о духе сближаются, а кто о нём не слышал, тот узнаёт.
    pub(crate) fn tell_of_spirit(&mut self, i: usize, j: usize) {
        // Кто твёрдо уверен в обратном, тот не слушает, а спорит.
        if self.argue(i, j) {
            return;
        }
        let (a, b) = (self.settlers[i].esteem, self.settlers[j].esteem);
        for (listener, own, other) in [(i, a, b), (j, b, a)] {
            if let Some(other) = other {
                let own = own.unwrap_or(0.0);
                let s = &mut self.settlers[listener];
                // Чем больше пережил сам, тем меньше верит рассказам.
                s.esteem = Some(own + 0.15 / (1.0 + s.insight) * (other - own));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;
    use crate::act::Progress;
    use crate::camp::tests::woodland;

    const DARK: Hex = Hex { q: 12, r: 0 };

    /// Первый стоит дома, сыт и бодр, а нрав у него обычный.
    fn home() -> World {
        let mut world = woodland();
        world.lamps[0].fuel = 14.0;
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.carry) = (Hex::new(1, 0), 0, None);
        s.traits = [Trait::Kind, Trait::Chatty];
        world.relight();
        assert!(!world.is_safe(DARK));
        world
    }

    fn call(world: &mut World, hex: Hex) -> Reply {
        world.beckon(world.settlers[0].id, hex).expect("слышит")
    }

    #[test]
    fn whether_to_go_depends_on_danger_and_on_what_the_spirit_did_before() {
        let mut world = home();
        assert_eq!(call(&mut world, Hex::new(2, 0)), Reply::Goes, "по свету сходить не страшно");
        let mut world = home();
        world.settlers[0].esteem = Some(0.9);
        assert_eq!(call(&mut world, DARK), Reply::Goes);
        world = home();
        world.settlers[0].esteem = Some(-0.9);
        assert_eq!(call(&mut world, DARK), Reply::Evil);
        // Даже доброму духу не верят, если он зовёт в прилив или туда, откуда не вернуться.
        world = home();
        world.settlers[0].esteem = Some(0.9);
        world.sea.tide = Tide::High;
        assert_eq!(call(&mut world, DARK), Reply::Evil);
        world.sea.tide = Tide::Calm;
        assert_eq!(call(&mut world, Hex::new(80, 0)), Reply::Evil);
        assert!(world.settlers[0].owes.is_none() && world.settlers[0].summons.is_none());
        // Задабривать берутся, когда дурных зовов накопилось.
        while world.settlers[0].owes.is_none() {
            assert_eq!(call(&mut world, Hex::new(80, 0)), Reply::Evil);
        }
        assert!(world.settlers[0].esteem.unwrap() <= -SURE);
        world.settlers[0].hunger = 90.0;
        assert_eq!(call(&mut world, Hex::new(2, 0)), Reply::Busy);
    }

    #[test]
    fn a_spirit_that_calls_too_often_is_told_off() {
        let mut world = home();
        let mut replies = Vec::new();
        for _ in 0..8 {
            replies.push(call(&mut world, Hex::new(2, 0)));
            world.settlers[0].summons = None;
        }
        assert!(replies[0] == Reply::Goes && replies[7] == Reply::Weary, "{replies:?}");
        for _ in 0..20_000 {
            world.tend_spirit();
        }
        assert_eq!(call(&mut world, Hex::new(2, 0)), Reply::Goes);
    }

    #[test]
    fn the_one_who_heeds_takes_a_torch_and_goes() {
        let mut world = home();
        world.settlers[0].esteem = Some(0.9);
        call(&mut world, DARK);
        world.decide(0);
        let s = &world.settlers[0];
        assert_eq!(s.goal, Goal::Heed(DARK));
        assert!(s.plan.contains(&Action::LightTorch) && s.plan.contains(&Action::Attend(DARK)), "{:?}", s.plan);
        // Без зова об этом и не думают.
        assert!(world.settlers[1].summons.is_none() && world.settlers[1].esteem.is_none());
    }

    #[test]
    fn people_judge_the_spirit_by_what_came_of_it() {
        let outcome = |found: bool, hurt: bool| {
            let mut world = home();
            world.settlers[0].esteem = Some(0.5);
            call(&mut world, DARK);
            world.settlers[0].pos = DARK;
            if found {
                world.tiles.get_mut(&DARK).unwrap().logs = 1;
            }
            world.attend(0);
            if hurt {
                world.settlers[0].health -= HARM + 1.0;
            }
            world.tick += AFTER_TICKS + 1;
            world.tend_spirit();
            assert!(world.settlers[0].summons.is_none());
            (world.settlers[0].esteem.unwrap(), world.settlers[0].owes)
        };
        let (good, thanks) = outcome(true, false);
        let (bad, fear) = outcome(true, true);
        let (idle, none) = outcome(false, false);
        assert!(good > 0.5 && idle < 0.5 && bad < idle, "{good} {idle} {bad}");
        assert_eq!((thanks, fear, none), (Some(Debt::Thanks), Some(Debt::Fear), None));
    }

    #[test]
    fn those_who_heard_blame_the_spirit_for_the_lost() {
        let mut world = home();
        world.settlers[0].esteem = Some(0.9);
        world.settlers[1].pos = Hex::new(0, 1);
        call(&mut world, DARK);
        let dead = world.settlers.remove(0);
        world.mourn(dead);
        assert!(world.settlers[0].esteem.unwrap() < 0.0 && world.settlers[0].owes == Some(Debt::Fear));
    }

    #[test]
    fn a_gift_is_left_at_the_rim_and_the_answer_is_noticed() {
        let mut world = home();
        let Some(food) = Item::foods().find(|i| matches!(i, Item::Fruit(_))) else { panic!() };
        *world.stock_mut(food) = 40;
        (world.settlers[0].owes, world.settlers[0].esteem) = (Some(Debt::Fear), Some(-0.5));
        let mut options = Vec::new();
        world.weigh_summons(0, &mut options);
        let &[(Goal::Offer(item, hex), _)] = options.as_slice() else { panic!("{options:?}") };
        assert!(world.is_safe(hex) && hex.neighbors().iter().any(|n| !world.is_safe(*n)));
        assert!(world.plan(&world.settlers[0], Goal::Offer(item, hex)).is_some());
        let lay = |world: &mut World| {
            (world.settlers[0].pos, world.settlers[0].carry) = (hex, Some((item, 1)));
            world.settlers[0].owes = Some(Debt::Fear);
            let mut work = OFFER_TICKS;
            assert!(matches!(world.perform(0, Action::Offer(item, hex), &mut work), Progress::Done));
            assert!(world.offerings.len() == 1 && world.settlers[0].carry.is_none());
        };
        lay(&mut world);
        assert!(world.accept(hex) && !world.accept(hex));
        let pleased = world.settlers[0].esteem.unwrap();
        assert!(pleased > -0.5);
        // Не принял никто — страшно.
        lay(&mut world);
        world.tick = world.offerings[0].until;
        world.tend_spirit();
        let uneasy = world.settlers[0].esteem.unwrap();
        assert!(uneasy < pleased && world.offerings.is_empty());
        // Взяла тьма, но люди-то думают на духа.
        lay(&mut world);
        world.tiles.remove(&hex);
        world.tend_spirit();
        assert!(world.settlers[0].esteem.unwrap() > uneasy && world.offerings.is_empty());
    }

    #[test]
    fn a_call_heard_in_sleep_is_answered_on_waking() {
        let mut world = home();
        world.settlers[0].goal = Goal::Sleep;
        (world.settlers[0].plan, world.settlers[0].work) = ([Action::Sleep].into(), 1);
        assert!(world.settlers[0].asleep());
        assert_eq!(call(&mut world, Hex::new(2, 0)), Reply::Dreams);
        world.tend_spirit();
        assert!(world.settlers[0].summons.is_none(), "спящего зов не поднимает");
        world.rethink(0);
        world.tend_spirit();
        assert!(world.settlers[0].summons.is_some() && world.settlers[0].dreamt.is_none());
    }

    #[test]
    fn opinions_spread_in_talk() {
        let mut world = home();
        world.settlers[0].esteem = Some(-1.0);
        world.tell_of_spirit(0, 1);
        assert!(world.settlers[1].esteem.unwrap() < 0.0);
        world.settlers[0].esteem = None;
        world.settlers[1].esteem = None;
        world.tell_of_spirit(0, 1);
        assert!(world.settlers[1].esteem.is_none());
    }
}
