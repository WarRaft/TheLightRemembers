//! Знания: что человек пробовал, что услышал и о чём догадывается.
//!
//! Общей для всех книги нет. Опыт лежит в голове того, кто его получил, и уходит
//! вместе с ним, если не успел разойтись в разговорах. О незнакомом судят по
//! сходству — цвету и форме — и поэтому нередко ошибаются.

use crate::fruit::{Food, Gift, Kind, Savour};
use crate::{Item, Settler, Terrain, Tile, Value, World};

/// С какого расстояния видно, что у соседа получилось.
const SIGHT: u32 = 4;

/// То, в чём человек уверен.
#[derive(Clone, Copy, Debug)]
pub struct Belief {
    pub food: Food,
    pub savour: Savour,
    /// Кто рассказал; `None` — свой опыт.
    pub told_by: Option<u32>,
}

/// То, к чему можно приложить руки. «Добывать» — один глагол на всё:
/// что из этого выйдет, узнают, только попробовав.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Tree,
    Grass,
    Rock,
    Water,
}

impl Thing {
    /// Что здесь можно тронуть. Плоды берут иначе, их не добывают.
    pub fn at(tile: &Tile) -> Option<Thing> {
        match tile.terrain {
            _ if tile.crop.is_some() => None,
            Terrain::Tree => Some(Thing::Tree),
            Terrain::Grass if tile.lush() => Some(Thing::Grass),
            Terrain::Rock => Some(Thing::Rock),
            Terrain::Water => Some(Thing::Water),
            _ => None,
        }
    }

    /// Что из этого выходит и сколько; камень и вода голым рукам не даются.
    pub(crate) fn gives(self) -> Option<(Item, u32)> {
        match self {
            Thing::Tree => Some((Item::Wood, 4)),
            Thing::Grass => Some((Item::Fiber, 2)),
            Thing::Rock | Thing::Water => None,
        }
    }

    /// Из чего добывают эту вещь.
    pub(crate) fn source_of(item: Item) -> Option<Thing> {
        [Thing::Tree, Thing::Grass].into_iter().find(|t| t.gives().is_some_and(|g| g.0 == item))
    }

    /// С какого расстояния дотянуться: на скалу и в воду не встать.
    pub(crate) fn reach(self) -> u32 {
        matches!(self, Thing::Rock | Thing::Water) as u32
    }

    pub(crate) fn effort(self) -> u32 {
        match self {
            Thing::Tree => 35,
            Thing::Grass | Thing::Water => 20,
            Thing::Rock => 45,
        }
    }

    pub fn object(self) -> &'static str {
        match self {
            Thing::Tree => "из дерева",
            Thing::Grass => "из травы",
            Thing::Rock => "из камня",
            Thing::Water => "из воды",
        }
    }
}

/// То, что можно бросить в огонь.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fuel {
    Wood,
    Fiber,
    Pelt,
    Fruit,
}

impl Fuel {
    pub fn of(item: Item) -> Option<Fuel> {
        match item {
            Item::Wood => Some(Fuel::Wood),
            Item::Fiber => Some(Fuel::Fiber),
            Item::Pelt => Some(Fuel::Pelt),
            Item::Fruit(_) => Some(Fuel::Fruit),
            Item::Stew(_) => None,
        }
    }

    /// Сколько огня в том, что не дрова: у дров это решает порода.
    pub(crate) fn fire(self) -> f32 {
        if self == Fuel::Fiber { 0.2 } else { 0.0 }
    }
}

/// Простые истины о мире: вещь и её свойство. Кто не знает, тот так и не поступит.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Truth {
    /// Этого боятся все, ещё ничего не зная о мире.
    Vanishing,
    /// Без этого не берут факел и не ставят фонарь.
    FireParts,
    /// Без этого выходят во тьму без света, как в соседнюю комнату.
    DarkTakes,
    /// Что выходит, если добывать.
    Yields(Thing),
    /// Что выходит, если бросить в огонь.
    Burns(Fuel),
}

impl Truth {
    /// С чем приходят люди. Остальное придётся узнать на ощупь.
    pub const INBORN: [Truth; 2] = [Truth::Vanishing, Truth::FireParts];
    /// Без чего не выжить. Об этом рассказывают раньше всего остального.
    pub const VITAL: [Truth; 5] = [
        Truth::DarkTakes,
        Truth::Burns(Fuel::Wood),
        Truth::FireParts,
        Truth::Yields(Thing::Tree),
        Truth::Yields(Thing::Grass),
    ];

    /// Вещь и её свойство.
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Truth::Vanishing => ("исчезнуть", "большая опасность"),
            Truth::FireParts => ("огонь", "разгоняет тьму"),
            Truth::DarkTakes => ("тьма", "исчезновение"),
            Truth::Yields(Thing::Tree) => ("дерево", "даёт дрова"),
            Truth::Yields(Thing::Grass) => ("трава", "даёт волокно"),
            Truth::Yields(Thing::Rock) => ("камень", "не поддаётся рукам"),
            Truth::Yields(Thing::Water) => ("вода", "утекает сквозь пальцы"),
            Truth::Burns(Fuel::Wood) => ("дерево", "горит"),
            Truth::Burns(Fuel::Fiber) => ("трава", "вспыхивает и гаснет"),
            Truth::Burns(Fuel::Pelt) => ("тёмный мех", "чадит и не горит"),
            Truth::Burns(Fuel::Fruit) => ("плод", "шипит и не горит"),
        }
    }
}

/// Откуда человек это знает.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Помнит с тех времён, о которых больше не помнит ничего.
    Before,
    Seen,
    Told(u32),
}

/// Догадка по сходству.
#[derive(Clone, Copy, Debug)]
pub struct Guess {
    pub food: Food,
    /// На что это похоже и чего поэтому ждут.
    pub alike: Belief,
    /// Насколько в неё верят, 0..1.
    pub faith: f32,
}

/// Насколько одно напоминает другое. Цвет бросается в глаза раньше формы.
fn likeness(a: Food, b: Food) -> f32 {
    let features = match (a.kind.hue == b.kind.hue, a.kind.shape == b.kind.shape) {
        (true, true) => 0.7,
        (true, false) => 0.45,
        (false, true) => 0.25,
        (false, false) => 0.0,
    };
    features * if a.stewed == b.stewed || a.kind == b.kind { 1.0 } else { 0.5 }
}

impl Settler {
    pub fn holds(&self, truth: Truth) -> bool {
        self.truths.iter().any(|t| t.0 == truth)
    }

    /// Не знает, что тьма забирает: ходит в неё без света и без страха.
    pub fn heedless(&self) -> bool {
        !self.holds(Truth::DarkTakes)
    }

    /// Когда человек замечает, что исчезает. Смелый смотрит на свои руки дольше.
    pub(crate) fn alarm(&self) -> u32 {
        (10.0 + 25.0 * self.courage()) as u32
    }

    pub(crate) fn realize(&mut self, truth: Truth, source: Source) {
        if !self.holds(truth) {
            self.truths.push((truth, source));
        }
    }

    pub fn belief(&self, food: Food) -> Option<&Belief> {
        self.lore.iter().find(|b| b.food == food)
    }

    /// Пробовал ли сам.
    pub fn tasted(&self, food: Food) -> bool {
        self.belief(food).is_some_and(|b| b.told_by.is_none())
    }

    /// Чего ждать от незнакомой еды, если судить по самой похожей из знакомых.
    pub fn guess(&self, food: Food) -> Option<Guess> {
        if self.belief(food).is_some() {
            return None;
        }
        // Из одинаково похожих вспоминается та, от которой было хуже.
        let key = |b: &Belief| (likeness(food, b.food), -b.savour.force);
        let alike = *self.lore.iter().max_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        })?;
        let faith = likeness(food, alike.food);
        (faith > 0.0).then_some(Guess { food, alike, faith })
    }

    /// Поверить рассказанному. Свой опыт чужими словами не перебить.
    fn hear(&mut self, belief: Belief, from: u32) {
        if self.belief(belief.food).is_none() {
            self.lore.push(Belief { told_by: Some(from), ..belief });
        }
    }
}

impl World {
    /// Чего эта еда стоит в глазах человека; ниже нуля — есть не станет.
    pub(crate) fn esteem(&self, s: &Settler, food: Food) -> f32 {
        // Неизвестное манит смелых и пугает осторожных.
        let nerve = s.cares(Value::Daring) - s.cares(Value::Safety);
        let unknown = 0.5 + 0.25 * nerve + if food.stewed { 0.2 } else { 0.0 };
        let (savour, faith) = match (s.belief(food), s.guess(food)) {
            (Some(b), _) => {
                // Слову верят настолько, насколько верят человеку.
                let trust = b.told_by.map_or(1.0, |id| 0.75 + self.regard(s.id, id).trust / 400.0);
                (b.savour, trust)
            }
            (None, Some(g)) => (g.alike.savour, g.faith),
            (None, None) => return unknown,
        };
        faith * worth(s, &savour) + (1.0 - faith) * unknown
    }

    /// О какой еде первый мог бы рассказать второму. Начинают с самого важного.
    pub(crate) fn news_for(&self, from: &Settler, to: &Settler) -> Option<Belief> {
        let fresh = from.lore.iter().filter(|b| to.belief(b.food).is_none() && b.told_by != Some(to.id));
        let weight = |b: &Belief| b.savour.force.abs() + b.savour.taste.abs() * 0.3;
        fresh.max_by(|a, b| weight(a).total_cmp(&weight(b))).copied()
    }

    /// Лежит ли в запасе что-то, о чём стоило бы спросить.
    pub(crate) fn puzzled(&self, s: &Settler) -> bool {
        self.larder().any(|f| s.belief(f).is_none())
    }

    /// Что второй знает о загадках первого.
    pub(crate) fn answer_for(&self, asking: &Settler, knowing: &Settler) -> Option<Belief> {
        self.larder().filter(|&f| asking.belief(f).is_none()).find_map(|f| knowing.belief(f).copied())
    }

    /// Виды еды в запасе, без размеров.
    pub fn larder(&self) -> impl Iterator<Item = Food> {
        Kind::all()
            .flat_map(|kind| [false, true].map(|stewed| Food { kind, stewed }))
            .filter(|&food| Item::foods().any(|item| item.food() == Some(food) && self.stock(item) > 0))
    }

    /// Открытие на глазах у всех, кто рядом и не спит.
    pub(crate) fn witness(&mut self, i: usize, truth: Truth) {
        let (pos, name) = (self.settlers[i].pos, self.settlers[i].name);
        let news = !self.settlers.iter().any(|s| s.holds(truth));
        for (j, s) in self.settlers.iter_mut().enumerate() {
            if j == i || (s.pos.distance(pos) <= SIGHT && !s.asleep()) {
                s.realize(truth, Source::Seen);
            }
        }
        if news {
            let (what, how) = truth.label();
            self.log(format!("{name}, открытие: {what} = {how}"));
        }
    }

    /// Человек видит, как исчезают его руки, и делает вывод: это тьма.
    pub(crate) fn dawn_on(&mut self, i: usize) {
        self.witness(i, Truth::DarkTakes);
        let now = self.tick;
        self.rethink(i);
        let s = &mut self.settlers[i];
        s.side = None;
        s.speech = Some(("Руки… Я исчезаю!", now + 40));
        s.feel(("руки таяли во тьме", -10.0), now + 1_500);
        self.stress(i, 12.0);
    }

    /// Простая истина, которую первый знает, а второй нет. Сперва жизненно важное.
    pub(crate) fn truth_for(&self, from: &Settler, to: &Settler) -> Option<Truth> {
        Truth::VITAL.into_iter().find(|&t| from.holds(t) && !to.holds(t))
    }

    /// Не так важно, но тоже знание: чего трогать незачем.
    pub(crate) fn trifle_for(&self, from: &Settler, to: &Settler) -> Option<Truth> {
        from.truths.iter().map(|t| t.0).find(|&t| !to.holds(t))
    }

    pub(crate) fn teach_truth(&mut self, from: usize, to: usize, truth: Truth) {
        let (teacher, name) = (self.settlers[from].id, self.settlers[from].name);
        self.settlers[to].realize(truth, Source::Told(teacher));
        self.stats.taught += 1;
        let (what, how) = truth.label();
        self.log(format!("{name} и {}, о главном: {what} = {how}", self.settlers[to].name));
    }

    /// Знание переходит из головы в голову — только так.
    pub(crate) fn teach(&mut self, from: usize, to: usize, belief: Belief) {
        let (teacher, name) = (self.settlers[from].id, self.settlers[from].name);
        self.settlers[to].hear(belief, teacher);
        self.stats.taught += 1;
        let pupil = self.settlers[to].name;
        self.log(format!("{name} и {pupil}, о еде: {} = {}", belief.food.label(), belief.savour.label()));
    }
}

/// Чего стоит такая еда этому человеку сейчас.
fn worth(s: &Settler, savour: &Savour) -> f32 {
    let weight = match savour.gift {
        Gift::Vigor => (s.fatigue - 30.0) / 70.0,
        Gift::Warmth => 0.1 + s.chill / 100.0,
        Gift::Health if savour.force < 0.0 => 3.0,
        Gift::Health => 0.1 + (100.0 - s.health) / 50.0,
        Gift::Calm => 0.2 + s.strain / 100.0,
        Gift::Juice => 0.5 + s.thirst / 100.0,
    };
    savour.satiety / 60.0 + 0.3 * savour.taste + savour.force * weight
}
