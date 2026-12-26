//! Вкусы: кому какой цвет и какая форма по душе и как об этом узнают другие.
//!
//! Вкус у человека свой и с рождения, к свойствам плода он отношения не имеет.
//! О чужом вкусе не знает никто, пока не предложит поесть или не поест рядом. До тех пор человек
//! судит по себе: несёт то, что любит сам, и поэтому промахивается.

use crate::act::TABLE_TICKS;
use crate::fruit::State;
use crate::fruit::{HUES, Hue, SHAPES, Shape, Size};
use crate::settler::Trait;
use crate::society::{Deed, IN_SIGHT, Value};
use crate::{Action, Goal, Item, Kind, Settler, Slots, World, noise};

/// С такой силы вкус заметен самому человеку и другим.
const STRONG: f32 = 0.35;
/// Насколько вкус меняет цену еды. Выбирать он помогает, а голодать не заставляет.
const SWAY: f32 = 0.35;
/// Голоднее этого от угощения не отказываются.
const PICKY: f32 = 65.0;
const PECKISH: f32 = 35.0;
/// Как часто одного и того же человека угощают.
const TREAT_AGAIN: u64 = 5_000;
/// Терпимый голод, который один не торопится утолить.
const ALONE: f32 = 0.75;
/// Откуда слышно зов к еде и как часто зовут.
const CALL: u32 = 14;
const CALL_AGAIN: u64 = 2_000;
const JUST_ATE: u64 = 200;
const FEELING_TICKS: u64 = 1_500;

/// То, что в еде можно любить или не любить.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Hue(Hue),
    Shape(Shape),
}

impl Feature {
    pub fn all() -> impl Iterator<Item = Feature> {
        HUES.into_iter().map(Feature::Hue).chain(SHAPES.into_iter().map(Feature::Shape))
    }

    pub fn of(kind: Kind) -> [Feature; 2] {
        [Feature::Hue(kind.hue), Feature::Shape(kind.shape)]
    }

    fn index(self) -> i64 {
        match self {
            Feature::Hue(h) => h as i64,
            Feature::Shape(s) => (HUES.len() + s as usize) as i64,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Feature::Hue(Hue::Red) => "красное",
            Feature::Hue(Hue::Orange) => "рыжее",
            Feature::Hue(Hue::Yellow) => "жёлтое",
            Feature::Hue(Hue::Blue) => "синее",
            Feature::Hue(Hue::Violet) => "лиловое",
            Feature::Hue(Hue::White) => "белое",
            Feature::Shape(Shape::Round) => "круглое",
            Feature::Shape(Shape::Long) => "вытянутое",
            Feature::Shape(Shape::Sharp) => "острое",
        }
    }

    /// Что скажет тот, кому это предложили.
    fn line(self, likes: bool) -> &'static str {
        match (self, likes) {
            (Feature::Hue(Hue::Red), true) => "Красное! Моё любимое!",
            (Feature::Hue(Hue::Red), false) => "Красное? Видеть не могу",
            (Feature::Hue(Hue::Orange), true) => "Рыжее! Обожаю!",
            (Feature::Hue(Hue::Orange), false) => "Фу, рыжее…",
            (Feature::Hue(Hue::Yellow), true) => "Жёлтое, как солнце!",
            (Feature::Hue(Hue::Yellow), false) => "Жёлтое? Нет уж",
            (Feature::Hue(Hue::Blue), true) => "Синее! Вот это да!",
            (Feature::Hue(Hue::Blue), false) => "Еда не бывает синей!",
            (Feature::Hue(Hue::Violet), true) => "Лиловое! Вкуснотища!",
            (Feature::Hue(Hue::Violet), false) => "Терпеть не могу лиловое",
            (Feature::Hue(Hue::White), true) => "Белое! Как раз по мне",
            (Feature::Hue(Hue::White), false) => "Белое… бледное какое-то",
            (Feature::Shape(Shape::Round), true) => "Люблю, когда круглое!",
            (Feature::Shape(Shape::Round), false) => "Круглое в горло не лезет",
            (Feature::Shape(Shape::Long), true) => "Вытянутое! Самое то!",
            (Feature::Shape(Shape::Long), false) => "Опять эти длинные…",
            (Feature::Shape(Shape::Sharp), true) => "Острое! Обожаю хрустеть!",
            (Feature::Shape(Shape::Sharp), false) => "Острое? Само ешь!",
        }
    }
}

/// Что один знает о вкусе другого.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palate {
    pub of: u32,
    pub feature: Feature,
    pub likes: bool,
}

/// Гримаса или улыбка над едой: видно без слов.
#[derive(Clone, Copy, Debug)]
pub struct Relish {
    pub kind: Kind,
    pub likes: bool,
    pub(crate) until: u64,
}

impl Settler {
    /// Вкус от -1 до 1. Сильное встречается реже слабого.
    pub fn taste(&self, feature: Feature) -> f32 {
        let swing = 2.0 * noise::hash01(self.face ^ 307, feature.index(), 0, 0) - 1.0;
        swing * swing.abs()
    }

    /// Заметные вкусы, от самого сильного.
    pub fn tastes(&self) -> Vec<(Feature, bool)> {
        let mut all: Vec<_> = Feature::all().map(|f| (f, self.taste(f))).filter(|t| t.1.abs() > STRONG).collect();
        all.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        all.into_iter().map(|(f, t)| (f, t > 0.0)).collect()
    }

    /// Насколько такая еда по вкусу, от -1 до 1.
    pub fn savours(&self, kind: Kind) -> f32 {
        Feature::of(kind).map(|f| self.taste(f)).iter().sum::<f32>().clamp(-1.0, 1.0)
    }

    /// Сколько вкус прибавляет к цене еды.
    pub(crate) fn fancy(&self, kind: Kind) -> f32 {
        SWAY * self.savours(kind)
    }

    /// Нравится, не нравится или всё равно.
    fn reaction(&self, kind: Kind) -> Option<bool> {
        let savours = self.savours(kind);
        (savours.abs() > STRONG).then_some(savours > 0.0)
    }

    /// Что именно в этой еде так нравится или не нравится.
    fn reason(&self, kind: Kind, likes: bool) -> Feature {
        let [hue, shape] = Feature::of(kind);
        let sign = if likes { 1.0 } else { -1.0 };
        if self.taste(hue) * sign >= self.taste(shape) * sign { hue } else { shape }
    }

    /// Что этот человек знает о чужом вкусе к такой еде; `None` — ничего.
    pub(crate) fn recalls(&self, of: u32, kind: Kind) -> Option<f32> {
        let known = self.palates.iter().filter(|p| p.of == of && Feature::of(kind).contains(&p.feature));
        known.map(|p| if p.likes { 1.0 } else { -1.0 }).reduce(|a: f32, b| a + b)
    }

    /// Насколько с чужим вкусом считаются: обещание сильнее характера.
    fn considerate(&self, of: u32, deed: Deed) -> f32 {
        if self.promises.contains(&(of, deed)) || self.abides(deed) { 2.0 } else { 0.4 * self.cares(Value::Fairness) }
    }

    pub(crate) fn pull_face(&mut self, kind: Kind, likes: bool, until: u64) {
        self.relish = Some(Relish { kind, likes, until });
    }
}

impl World {
    /// Поправка повара и садовода на тех, чей вкус им известен.
    pub(crate) fn for_others(&self, s: &Settler, kind: Kind) -> f32 {
        let known = self.settlers.iter().filter(|o| o.id != s.id).filter_map(|o| {
            let wish = s.recalls(o.id, kind)?.clamp(-1.0, 1.0);
            Some(wish * s.considerate(o.id, Deed::OwnTaste))
        });
        SWAY * known.sum::<f32>()
    }

    /// Кому дорого то, чего в запасе всего `left`, если человек об этом знает.
    fn robbed_of(&self, s: &Settler, item: Item, left: u32) -> impl Iterator<Item = &Settler> {
        let kind = item.food().map(|f| f.kind);
        let s_id = s.id;
        let beloved = kind
            .filter(|&k| self.stock_of(k) == left)
            .map(|k| self.settlers.iter().filter(move |o| o.id != s_id && s.recalls(o.id, k).is_some_and(|w| w > 0.0)));
        beloved.into_iter().flatten()
    }

    fn stock_of(&self, kind: Kind) -> u32 {
        Item::foods().filter(|i| i.food().is_some_and(|f| f.kind == kind)).map(|i| self.stock(i)).sum()
    }

    /// Насколько жаль съесть чужое любимое.
    pub(crate) fn reluctance(&self, s: &Settler, item: Item) -> f32 {
        self.robbed_of(s, item, 1).map(|o| 0.5 * s.considerate(o.id, Deed::Snatch)).sum()
    }

    /// Из запаса взяли порцию. Если это было последнее любимое другого, тот обидится.
    pub(crate) fn snatch(&mut self, i: usize, item: Item) {
        let s = &self.settlers[i];
        let robbed: Vec<u32> = self.robbed_of(s, item, 0).filter(|o| self.watches(i, o)).map(|o| o.id).collect();
        for id in robbed {
            self.stats.snatched += 1;
            self.deed(i, Deed::Snatch, Some(id));
        }
    }

    fn watches(&self, i: usize, o: &Settler) -> bool {
        !o.asleep() && o.spell.is_none() && o.pos.distance(self.settlers[i].pos) <= IN_SIGHT
    }

    /// Сварено то, чего кто-то терпеть не может. Не знать об этом не грех, и нет
    /// вины, когда больше варить не из чего. Но знать, иметь выбор и не подумать…
    pub(crate) fn served(&mut self, i: usize, kind: Kind) {
        let s = &self.settlers[i];
        let other = |o: &Settler| {
            Item::foods().any(|item| match item {
                Item::Fruit(f)
                    if f.kind != kind && f.state != State::Rotten && self.stock(item) >= f.size.per_pot() =>
                {
                    let food = crate::Food { kind: f.kind, stewed: true };
                    self.esteem(s, food) > 0.0 && s.recalls(o.id, f.kind).is_none_or(|w| w >= 0.0)
                }
                _ => false,
            })
        };
        let slighted = |o: &&Settler| {
            o.id != s.id && self.watches(i, o) && s.recalls(o.id, kind).is_some_and(|w| w < 0.0) && other(o)
        };
        let slighted: Vec<u32> = self.settlers.iter().filter(slighted).map(|o| o.id).collect();
        for id in slighted {
            self.stats.slighted += 1;
            self.deed(i, Deed::OwnTaste, Some(id));
        }
    }

    // --- угощение ---

    /// Чем угостить: вспоминая чужой вкус, а если он неизвестен — по себе.
    pub(crate) fn treat_for(&self, s: &Settler, o: &Settler, picky: bool) -> Option<Item> {
        let hope = |item: Item| {
            let food = item.food().filter(|_| item.state() != State::Rotten)?;
            let wish = s.recalls(o.id, food.kind);
            if picky && wish.is_some_and(|w| w < 0.0) {
                return None;
            }
            let wish = wish.map_or(0.6 * s.savours(food.kind), |w| 0.9 * w);
            let merit = self.esteem(s, food) - s.fancy(food.kind);
            // Арбузом не угощают: это на всех.
            let big = matches!(item, Item::Fruit(f) if f.size == Size::Big);
            (merit > 0.0 && !(picky && big)).then_some((item, merit + wish + Self::thrift(item).min(0.0)))
        };
        if let Some((item, _)) = s.carry.filter(|c| c.0.food().is_some()) {
            return hope(item).map(|h| h.0);
        }
        let stocked = Item::foods().filter(|&i| self.stock(i) > 0).filter_map(hope);
        stocked.max_by(|a, b| a.1.total_cmp(&b.1)).map(|h| h.0)
    }

    pub(crate) fn treat_of(&self, s: &Settler, id: u32, goal: Goal) -> Option<Item> {
        self.treat_for(s, self.person(id)?, matches!(goal, Goal::Treat(_)))
    }

    /// Когда еды хватает, ею делятся просто из приязни.
    pub(crate) fn weigh_treat(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let open = |o: &Settler| !o.asleep() && o.spell.is_none() && o.outburst.is_none() && self.is_safe(o.pos);
        if let Goal::Treat(id) = s.goal
            && self.person(id).is_some_and(open)
        {
            return options.push((s.goal, 0.6));
        }
        let idle_hands = s.carry.is_none() && s.torch == 0 && s.hunger < 60.0;
        if !idle_hands || self.is_high() || self.meals() <= self.folk() as f32 {
            return;
        }
        let nature = if s.is(Trait::Kind) { 0.12 } else { 0.0 };
        for o in self.settlers.iter().filter(|o| o.id != s.id && open(o)) {
            let due = o.treated_at.is_none_or(|at| self.tick - at > TREAT_AGAIN);
            let peckish = (PECKISH..PICKY).contains(&o.hunger) && o.carry.is_none() && o.goal != Goal::Eat;
            let taken = self.settlers.iter().any(|x| x.id != s.id && x.goal == Goal::Treat(o.id));
            let near = o.pos.distance(s.pos) <= 10 && !self.avoids(s, o.id);
            if due && peckish && near && !taken && self.treat_for(s, o, true).is_some() {
                let regard = self.regard(s.id, o.id);
                // Протянуть миску соседу по столу проще всего.
                let seated = if self.sitting(o) { 0.1 } else { 0.0 };
                options.push((Goal::Treat(o.id), 0.34 + nature + seated + (regard.liking + regard.trust) / 500.0));
            }
        }
    }

    /// С какими словами протягивают еду.
    pub(crate) fn offer_line(&self, i: usize, id: u32, kind: Kind) -> &'static str {
        let s = &self.settlers[i];
        match s.recalls(id, kind) {
            Some(w) if w > 0.0 => "Держи, твоё любимое!",
            _ if s.savours(kind) > STRONG => "Попробуй, вкуснее не бывает!",
            _ => "Поешь",
        }
    }

    /// Еду предложили. Возвращает, взяли ли её. Здесь и узнают чужой вкус.
    pub(crate) fn offered(&mut self, i: usize, j: usize, item: Item) -> bool {
        let Some(food) = item.food() else { return false };
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        let (me, id) = (self.settlers[i].id, self.settlers[j].id);
        let o = &self.settlers[j];
        let reaction = o.reaction(food.kind);
        let starved = o.hunger > PICKY;
        let trusts = self.would_eat(o, item);
        let takes = starved || (trusts && reaction != Some(false));
        self.settlers[j].treated_at = Some(now);
        let Some(likes) = reaction else {
            let line = if takes { "Спасибо!" } else { "Нет, мне от этого плохо" };
            self.settlers[j].speech = Some((line, now + 40));
            return takes;
        };
        let feature = self.settlers[j].reason(food.kind, likes);
        let o = &mut self.settlers[j];
        o.speech = Some((feature.line(likes), now + 50));
        o.pull_face(food.kind, likes, now + 60);
        let fresh = self.learn_palate(i, id, feature, likes);
        if likes {
            self.settlers[j].feel(("угощение в самую точку", 6.0), until);
            self.deed(i, Deed::Treat, Some(id));
            // Одинаковый вкус сближает.
            if fresh && self.settlers[i].taste(feature) > STRONG {
                self.change_bond(me, id, 4.0);
                self.settlers[i].speech = Some(("И я такое люблю!", now + 50));
            }
        } else if !takes {
            self.stats.refused += 1;
            self.settlers[i].feel(("от угощения отказались", -4.0), until);
            self.deed(j, Deed::Spurn, Some(me));
        }
        takes
    }

    fn learn_palate(&mut self, i: usize, of: u32, feature: Feature, likes: bool) -> bool {
        let palate = Palate { of, feature, likes };
        if self.settlers[i].palates.contains(&palate) {
            return false;
        }
        self.settlers[i].palates.push(palate);
        self.stats.palates += 1;
        let (name, who) = (self.settlers[i].name, self.name_of(of).unwrap_or("кто-то"));
        let verb = if likes { "любит" } else { "не любит" };
        self.log(format!("{name} теперь знает: {who} {verb} {}", feature.label()));
        true
    }

    // --- общая еда ---

    /// Позвали есть, и все, кто голоден, едят вместе.
    pub(crate) fn mealtime(&self) -> bool {
        self.tick < self.yard.table_until
    }

    /// Насколько хочется есть одному, когда рядом есть с кем.
    pub(crate) fn solitude(&self, s: &Settler) -> f32 {
        let company = |o: &Settler| o.id != s.id && !o.asleep() && self.is_safe(o.pos) && !self.avoids(s, o.id);
        if s.hunger < PICKY && self.settlers.iter().any(company) { ALONE } else { 1.0 }
    }

    /// Взявшись за еду, зовут тех, кто тоже проголодался.
    pub(crate) fn invite(&mut self, i: usize) {
        let s = &self.settlers[i];
        let hungry = |o: &Settler| {
            o.id != s.id && !o.asleep() && o.hunger > 28.0 && o.pos.distance(s.pos) <= CALL && self.is_safe(o.pos)
        };
        let due = self.tick > self.yard.table_until + CALL_AGAIN || self.yard.table_until == 0;
        // Последним не пируют: вместе едят, когда хватит на всех.
        let scarce = self.meals() < self.folk() as f32;
        if self.is_high() || scarce || !due || !self.settlers.iter().any(hungry) {
            return;
        }
        self.yard.table_until = self.tick + TABLE_TICKS;
        self.settlers[i].speech = Some(("Давайте есть вместе!", self.tick + 40));
    }

    /// Кто сейчас ест рядом или только что поел.
    fn messmates(&self, i: usize) -> Vec<usize> {
        let s = &self.settlers[i];
        let eats = |o: &Settler| {
            let chewing = matches!(o.doing(Slots::HEAD), Some(Action::Eat(_)));
            chewing || self.sitting(o) || o.ate_at.is_some_and(|at| self.tick - at < JUST_ATE)
        };
        let near = |o: &Settler| o.id != s.id && !o.asleep() && o.pos.distance(s.pos) <= 3 && eats(o);
        (0..self.settlers.len()).filter(|&k| near(&self.settlers[k])).collect()
    }

    /// Порция съедена. Важно, что ели, где и с кем.
    pub(crate) fn dine(&mut self, i: usize, item: Item) {
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        let mates = self.messmates(i);
        let seated = self.sitting(&self.settlers[i]);
        let by_fire = self.settlers[i].pos.distance(self.yard.pos) <= 2;
        let s = &mut self.settlers[i];
        s.ate_at = Some(now);
        // Место обеда радует само, а в компании ещё больше.
        match (seated, by_fire) {
            (true, _) => s.feel(("еда за столом", 4.0), until),
            (_, true) => s.feel(("еда у огня", 2.0), until),
            _ => {}
        }
        if !mates.is_empty() {
            s.loneliness = (s.loneliness - 15.0).max(0.0);
            s.feel(if seated { ("застолье", 8.0) } else { ("поели вместе", 5.0) }, until);
        }
        self.stats.eaten += 1;
        self.stats.dined += !mates.is_empty() as u32;
        if let Some(food) = item.food().filter(|f| self.savour(*f).edible) {
            self.chew_over(i, food.kind, &mates);
        }
    }

    /// Любимое радует, нелюбимое портит настроение, а соседям по столу видно и то и другое.
    fn chew_over(&mut self, i: usize, kind: Kind, mates: &[usize]) {
        let now = self.tick;
        let s = &mut self.settlers[i];
        let Some(likes) = s.reaction(kind) else { return };
        s.feel(if likes { ("еда по вкусу", 5.0) } else { ("нелюбимая еда", -5.0) }, now + FEELING_TICKS);
        s.pull_face(kind, likes, now + 40);
        let (id, name, feature) = (s.id, s.name, s.reason(kind, likes));
        let palate = Palate { of: id, feature, likes };
        let fresh: Vec<usize> =
            mates.iter().copied().filter(|&k| !self.settlers[k].palates.contains(&palate)).collect();
        if fresh.is_empty() {
            return;
        }
        self.settlers[i].speech = Some((feature.line(likes), now + 50));
        self.stats.palates += fresh.len() as u32;
        for k in fresh {
            self.settlers[k].palates.push(palate);
        }
        let verb = if likes { "любит" } else { "не любит" };
        self.log(format!("За едой узнали: {name} {verb} {}", feature.label()));
    }
}
