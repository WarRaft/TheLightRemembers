//! Брага. Сладкая похлёбка, забытая в запасе, не скисает, а пенится, и от неё шумит в голове.
//! Кто это распробовал, ставит бродить нарочно: плоды в бамбуке у тёплого бока костра.
//!
//! Бродит только сладкое, и чем оно слаще, тем хмель крепче: это решает мир, а видно по цвету.
//! Хмель развязывает язык. Чаще от этого мирятся, иногда выбалтывают лишнее.

use crate::craft::{Aspect, Craft};
use crate::fruit::State;
use crate::lore::Truth;
use crate::settler::{FEAR_MAX, Trait};
use crate::{Action, Food, Fruit, Goal, Hex, Item, Kind, Settler, World, noise};

/// Столько стволов бамбука уходит на одну посудину.
pub(crate) const VAT_CANE: u32 = 2;
/// Сколько кружек выходит из одной закладки.
const CUPS: u32 = 4;
const VATS: u8 = 2;
/// Слабее этого сладость не бродит.
const FAINT: f32 = 0.1;
/// После скольких долей хмеля человек останавливается, а горюющий — нет.
const ENOUGH: f32 = 32.0;
const SORROW: f32 = 64.0;
/// С такого хмеля наутро болит голова.
const TOO_MUCH: f32 = 58.0;
/// С такого хмеля ноги заплетаются, а с такого уже не держат.
const DRUNK: f32 = 45.0;
const SODDEN: f32 = 78.0;
const SOBERING: f32 = 0.018;
/// Сколько тиков не тянет выпить снова.
const THIRST_AGAIN: u64 = 5_000;
/// Сколько длится посиделка.
const FEAST_TICKS: u64 = 700;
const FEELING_TICKS: u64 = 1_500;

/// Посудина, в которой бродит.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vat {
    pub slot: u8,
    pub kind: Kind,
    /// Что подмешали и где поставили: см. `Aspect::Leaven` и `Aspect::Warmth`. Это видно сразу.
    pub ways: [u8; 2],
    /// Сколько уже бродит, 0..1.
    pub done: f32,
}

impl Settler {
    /// Заметно ли, что выпил.
    pub fn merry(&self) -> bool {
        self.tipsy > 12.0
    }

    /// Пьян: шатается, путает слова и дела.
    pub fn drunk(&self) -> bool {
        self.tipsy > DRUNK
    }

    /// Насколько пьян сверх того, когда начинает шатать: 0 — только что, 1 — в стельку.
    pub fn drunkenness(&self) -> f32 {
        ((self.tipsy - DRUNK) / (100.0 - DRUNK)).clamp(0.0, 1.0)
    }
}

impl World {
    pub fn vats(&self) -> &[Vat] {
        &self.yard.vats
    }

    /// Крепость браги из такого плода. Несладкое не бродит вовсе.
    pub(crate) fn strength(&self, kind: Kind) -> Option<f32> {
        let taste = |food| Some(self.savour(food)).filter(|s| s.edible).map_or(0.0, |s| s.taste);
        let sugar = taste(Food::raw(kind)).max(taste(Food::stewed(kind)));
        (sugar > FAINT).then_some(0.4 + 0.6 * sugar)
    }

    /// Похлёбка в запасе испортилась. Сладкая запенилась, остальную вылили.
    pub(crate) fn turn(&mut self, kind: Kind, n: u32) {
        if self.strength(kind).is_none() {
            self.stats.soured += n;
            self.stew_turned();
            return self.log("Похлёбка скисла, её вылили".into());
        }
        *self.stock_mut(Item::Brew(kind)) += n;
        self.stats.foamed += n;
        if !self.settlers.iter().any(|s| s.holds(Truth::Foams)) {
            self.log("Похлёбка не скисла, а запенилась".into());
        }
    }

    /// Бродит, пока тепло, а хмель понемногу выветривается.
    pub(crate) fn ferment(&mut self) {
        let span = self.law(crate::odds::Law::Ferments);
        if self.fire().fuel > 0.0 {
            for vat in &mut self.yard.vats {
                vat.done = (vat.done + 1.0 / span).min(1.0);
            }
        }
        let until = self.tick + 2 * FEELING_TICKS;
        for s in self.settlers.iter_mut().filter(|s| s.tipsy > 0.0) {
            s.revelry = s.revelry.max(s.tipsy);
            s.tipsy = (s.tipsy - SOBERING).max(0.0);
            if s.tipsy > 0.0 {
                continue;
            }
            let peak = std::mem::take(&mut s.revelry);
            if peak > TOO_MUCH {
                let heavy = peak > SODDEN;
                s.feel(if heavy { ("тяжёлое похмелье", -12.0) } else { ("похмелье", -7.0) }, until);
                s.fatigue = (s.fatigue + if heavy { 20.0 } else { 8.0 }).min(100.0);
                s.thirst = (s.thirst + 30.0).min(100.0);
                s.speech = Some(("Ох, голова…", self.tick + 50));
            }
        }
    }

    fn cups(&self) -> u32 {
        Kind::all().map(|k| self.stock(Item::Brew(k))).sum()
    }

    /// Из чего сейчас наливают: берут ту брагу, которой больше.
    pub fn cup(&self) -> Option<Kind> {
        Kind::all().filter(|&k| self.stock(Item::Brew(k)) > 0).max_by_key(|&k| self.stock(Item::Brew(k)))
    }

    /// Сладкие плоды, без которых обойдутся. Вялые идут первыми: для браги они не хуже.
    pub(crate) fn fruit_to_brew(&self, s: &Settler) -> Option<(Item, u32)> {
        let sweet = |kind| {
            let known = |food| s.belief(food).filter(|b| b.savour.edible).map(|b| b.savour.taste);
            known(Food::raw(kind)).into_iter().chain(known(Food::stewed(kind))).fold(0.0, f32::max)
        };
        let worth = |item: Item| {
            let Item::Fruit(f) = item else { return None };
            let sound = matches!(f.state, State::Fresh | State::Wilted);
            let (n, have) = (f.size.per_pot(), self.stock(item) + s.carried(item));
            let hurry = if f.state == State::Wilted { 1.0 } else { 0.0 };
            (sound && have >= n && sweet(f.kind) > FAINT).then_some((item, n, hurry + sweet(f.kind)))
        };
        let best = Item::foods().filter_map(worth).max_by(|a, b| a.2.total_cmp(&b.2));
        // Начатую ношу не меняют на другую.
        match s.carry {
            Some((held, _)) if s.goal == Goal::Ferment => worth(held).map(|x| (x.0, x.1)),
            _ => best.map(|x| (x.0, x.1)),
        }
    }

    pub(crate) fn weigh_brew(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Ferment | Goal::Broach(_) | Goal::Quaff) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || self.is_high() {
            return;
        }
        self.weigh_cup(s, options);
        if !s.holds(Truth::Foams) || !self.makes(s, Craft::Brewing) {
            return;
        }
        let taken = |slot: u8| self.others_after(i, |g| g == Goal::Broach(slot)) > 0.0;
        if let Some(vat) = self.yard.vats.iter().find(|v| v.done >= 1.0 && !taken(v.slot)) {
            options.push((Goal::Broach(vat.slot), 0.41));
        }
        // Брагу ставят с излишка, а не вместо обеда.
        let people = self.folk();
        let room = if s.master_of(Craft::Brewing) { VATS as usize } else { 1 };
        let busy = self.others_after(i, |g| g == Goal::Ferment) > 0.0;
        let enough = self.cups() as usize + self.yard.vats.len() * CUPS as usize >= people;
        let spare = self.meals() > 2.0 * people as f32 && self.stock(Item::Cane) >= VAT_CANE;
        if busy || enough || !spare || !self.hot() || self.yard.vats.len() >= room {
            return;
        }
        let eager = if s.holds(Truth::Brew) { Some(0.35) } else { self.urge(s, Craft::Brewing) };
        if self.fruit_to_brew(s).is_some() {
            options.extend(eager.map(|e| (Goal::Ferment, e)));
        }
    }

    /// Выпить с остальными, с тоски или из любопытства.
    fn weigh_cup(&self, s: &Settler, options: &mut Vec<(Goal, f32)>) {
        let feast = self.tick < self.yard.feast_until;
        let rested = s.drank_at.is_none_or(|at| self.tick > at + THIRST_AGAIN || self.tick < at + FEAST_TICKS);
        let sorrow = s.strain > 55.0 || s.mood() < 30.0;
        let limit = if sorrow || s.is(Trait::Cheerful) && feast { SORROW } else { ENOUGH };
        // Кто уже пьян, меры не знает, и остановится не всякий.
        let limit = if s.drunk() && self.whim(s, 449, 2) == 0 { 100.0 } else { limit };
        // В дозоре не пьют, голодным и больным не до того.
        let fit = s.hunger < 60.0 && s.fatigue < 75.0 && s.health > 50.0 && !self.on_watch(s.id);
        if self.cups() == 0 || !fit || s.tipsy >= limit || !(rested || feast) {
            return;
        }
        let score = if s.holds(Truth::Foams) {
            let woe = if sorrow { 0.12 } else { 0.0 };
            Some(0.22 + 0.14 * s.boredom / 100.0 + woe + if feast { 0.16 } else { 0.0 })
        } else {
            // Пену пробует тот, кому больше всех надо.
            s.leisure(self.tick).filter(|_| !s.is(Trait::Careful))
        };
        options.extend(score.map(|e| (Goal::Quaff, e)));
    }

    /// Заложить плоды в бамбук. Что подмешали и где поставили, видно сразу.
    pub(crate) fn set_vat(&mut self, i: usize, fruit: Fruit, n: u32) -> bool {
        let slot = (0..VATS).find(|&k| self.yard.vats.iter().all(|v| v.slot != k));
        let sound = matches!(fruit.state, State::Fresh | State::Wilted) && n >= fruit.size.per_pot();
        let Some(slot) = slot.filter(|_| sound && self.stock(Item::Cane) >= VAT_CANE) else { return false };
        *self.stock_mut(Item::Cane) -= VAT_CANE;
        let ways = [self.hunch_at(i, Aspect::Leaven), self.hunch_at(i, Aspect::Warmth)];
        self.yard.vats.push(Vat { slot, kind: fruit.kind, ways, done: 0.0 });
        true
    }

    /// Открыть и разлить.
    pub(crate) fn broach(&mut self, i: usize, slot: u8) -> bool {
        let Some(k) = self.yard.vats.iter().position(|v| v.slot == slot && v.done >= 1.0) else { return false };
        let vat = self.yard.vats.remove(k);
        if !self.outcome(i, Craft::Brewing, &vat.ways) || self.strength(vat.kind).is_none() {
            return false;
        }
        *self.stock_mut(Item::Brew(vat.kind)) += CUPS;
        self.stats.brewed += CUPS;
        self.witness(i, Truth::Brew);
        true
    }

    /// Выпить кружку.
    pub(crate) fn quaff(&mut self, i: usize, kind: Kind) -> bool {
        let Some(left) = self.stock(Item::Brew(kind)).checked_sub(1) else { return false };
        *self.stock_mut(Item::Brew(kind)) = left;
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        let kick = 34.0 * self.strength(kind).unwrap_or(0.4);
        let news = !self.settlers[i].holds(Truth::Foams);
        if now >= self.yard.feast_until && !news && self.cups() > 0 {
            self.yard.feast_until = now + FEAST_TICKS;
            self.settlers[i].speech = Some(("Кому пенного?", now + 40));
        }
        let s = &mut self.settlers[i];
        s.drank_at = Some(now);
        s.tipsy = (s.tipsy + kick).min(100.0);
        s.boredom = (s.boredom - 30.0).max(0.0);
        s.strain = (s.strain - 5.0).max(0.0);
        s.thirst = (s.thirst - 8.0).max(0.0);
        s.feel(("хмель", 6.0), until);
        self.stats.drunk += 1;
        if news {
            self.settlers[i].speech = Some(("В голове зашумело!", now + 50));
            self.discover(i, Truth::Foams, "опыт");
        }
        self.loosen(i);
        true
    }

    /// Хмельные друг с другом откровеннее трезвых.
    fn loosen(&mut self, i: usize) {
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        let (me, pos) = (self.settlers[i].id, self.settlers[i].pos);
        let near = |o: &Settler| o.id != me && o.merry() && !o.asleep() && o.pos.distance(pos) <= 3;
        let mates: Vec<usize> = (0..self.settlers.len()).filter(|&j| near(&self.settlers[j])).collect();
        if mates.is_empty() {
            return;
        }
        self.settlers[i].loneliness = (self.settlers[i].loneliness - 15.0).max(0.0);
        self.settlers[i].feel(("посидели душевно", 6.0), until);
        let roll = |salt: i64| noise::hash01(self.seed ^ 389, me as i64, now as i64, salt);
        let (talk, peace, gossip) = (roll(0), roll(1), roll(2));
        let j = mates[(talk * mates.len() as f32) as usize % mates.len()];
        let other = self.settlers[j].id;
        self.change_bond(me, other, 2.0);
        // Обиды под хмельком прощают легче, но не любую и не всегда.
        let sore = (self.settlers[i].hurt_by(other), self.settlers[j].hurt_by(me));
        if sore.0.max(sore.1) > 0.0 && peace < self.odds(crate::odds::Chance::MakePeace) {
            let (a, b) = if sore.1 >= sore.0 { (i, j) } else { (j, i) };
            self.make_up(a, b, true);
            self.settlers[i].speech = Some(("Да ладно тебе, забыли!", now + 50));
        } else if let Some(trust) = self.artisan_for(&self.settlers[i], &self.settlers[j]) {
            self.recommend(j, trust);
            self.settlers[i].speech = Some(("А знаешь, кто у нас умелец?", now + 50));
        } else if gossip < self.odds(crate::odds::Chance::Gossip)
            && self.settlers[i].grudges.iter().any(|g| g.by != other)
        {
            // Что у трезвого на уме.
            self.settlers[i].speech = Some(("А я ведь не забыл обиду…", now + 50));
            self.tell_tales(i, j);
        }
    }

    /// Что творят пьяные.
    pub(crate) fn carouse(&mut self) {
        // Раз в несколько секунд у каждого что-нибудь да случится.
        const SPELL: u64 = 40;
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            let due = (self.tick + 11 * i as u64).is_multiple_of(SPELL);
            if !due || !s.drunk() || s.asleep() || !self.is_safe(s.pos) || s.spell.is_some() {
                continue;
            }
            let (now, until, name) = (self.tick, self.tick + FEELING_TICKS, s.name);
            let (me, sodden, drunk) = (s.id, s.tipsy > SODDEN, s.drunkenness());
            let roll = noise::hash01(self.seed ^ 457, me as i64, now as i64, 0);
            // Чем больше выпил, тем чаще чудит.
            let much = 0.5 + drunk;
            let [retch, hiccup, fond, wobble] = [
                crate::odds::Chance::Retch,
                crate::odds::Chance::Hiccup,
                crate::odds::Chance::Fond,
                crate::odds::Chance::Wobble,
            ]
            .map(|c| self.odds(c) * much);
            let fell = roll < self.odds(crate::odds::Chance::PassOut) * much * 2.0;
            // Ноги больше не держат: спят там, где упали. Уставшего валит наверняка, а бодрого — смотря сколько выпил.
            if (sodden && (s.fatigue > 55.0 || fell)) && s.outburst.is_none() && s.carry.is_none() {
                self.rethink(i);
                let s = &mut self.settlers[i];
                (s.goal, s.plan) = (Goal::Sleep, [Action::Sleep].into());
                s.fatigue = s.fatigue.max(25.0);
                self.stats.floored += 1;
                self.log(format!("{name}: сон там, где свалил хмель"));
                continue;
            }
            let line = match () {
                _ if sodden && roll < retch => {
                    let s = &mut self.settlers[i];
                    s.hunger = (s.hunger + 18.0).min(100.0);
                    s.thirst = (s.thirst + 15.0).min(100.0);
                    s.tipsy -= 18.0;
                    s.feel(("всё обратно", -6.0), until);
                    "Ой… мне нехорошо…"
                }
                _ if roll < retch + hiccup => "Ик!",
                _ if roll < retch + hiccup + fond => {
                    let pos = self.settlers[i].pos;
                    let near = |o: &&Settler| o.id != me && !o.asleep() && o.pos.distance(pos) <= 3;
                    let Some(dear) = self.settlers.iter().find(near).map(|o| o.id) else { continue };
                    self.change_bond(me, dear, 2.0);
                    "Я вас всех так люблю!"
                }
                _ if roll < retch + hiccup + fond + wobble => "Земля, стой смирно…",
                _ => continue,
            };
            self.settlers[i].speech = Some((line, now + 30));
        }
    }

    /// Шаг не туда. Возвращает, потрачен ли на это ход.
    pub(crate) fn reel_aside(&mut self, i: usize) -> bool {
        let s = &self.settlers[i];
        if !s.drunk() || !self.is_safe(s.pos) {
            return false;
        }
        let roll = noise::hash(self.seed ^ 461, s.id as i64, self.tick as i64, 0);
        let (much, odds) = (0.5 + s.drunkenness(), noise::hash01(roll, 1, 0, 0));
        let (stand, reel) =
            (self.odds(crate::odds::Chance::Stagger) * much, self.odds(crate::odds::Chance::Reel) * much);
        match () {
            _ if odds < stand => true,
            _ if odds < stand + reel => {
                let aside = s.pos.neighbors()[(roll % 6) as usize];
                let open = self.tiles.get(&aside).is_some_and(|t| t.terrain.passable());
                // К огню и во тьму ноги всё же не несут.
                if open && self.is_safe(aside) && !self.blocked(aside) && !self.is_fire(aside) {
                    self.settlers[i].pos = aside;
                    self.settlers[i].path.clear();
                }
                true
            }
            _ => false,
        }
    }

    /// Навеселе во тьму не ходят, если только не припрёт.
    pub(crate) fn too_merry(&self, s: &Settler, goal: Goal, score: f32) -> bool {
        s.tipsy > ENOUGH / 2.0
            && s.fear < FEAR_MAX / 10
            && score < 0.9
            && match goal {
                Goal::Explore(..) | Goal::Catch(_) => true,
                _ => goal.target().is_some_and(|h: Hex| !self.is_safe(h)),
            }
    }
}
