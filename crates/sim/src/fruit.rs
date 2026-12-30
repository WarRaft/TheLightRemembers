//! Плоды: что это такое, каким рождается закон и кто о нём знает.
//!
//! Плод — это цвет и форма. Остальное выпадает один раз, при сотворении мира,
//! и становится законом: один цвет и одна форма — всегда одно и то же. Но для
//! людей свойства нет, пока его никто не узнал, и само оно себя не выдаёт.

use crate::lore::{Belief, Truth};
use crate::settler::Trait;
use crate::world::GROWTH_MAX;
use crate::{Item, Settler, Terrain, World, noise};

const INEDIBLE: &str = "сырым не съесть";
const FEELING_TICKS: u64 = 1_500;
/// С такого голода еда важнее всего остального, и едят даже то, от чего было плохо.
pub(crate) const STARVING: f32 = 85.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hue {
    Red,
    Orange,
    Yellow,
    Blue,
    Violet,
    White,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Как яблоко.
    Round,
    /// Как баклажан.
    Long,
    /// Как клубника или морковь.
    Sharp,
}

/// Вид плода: то, что видно с одного взгляда.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub hue: Hue,
    pub shape: Shape,
}

impl Kind {
    pub const COUNT: usize = HUES.len() * SHAPES.len();

    pub fn all() -> impl Iterator<Item = Kind> {
        HUES.into_iter().flat_map(|hue| SHAPES.into_iter().map(move |shape| Kind { hue, shape }))
    }

    pub fn index(self) -> usize {
        self.hue as usize * SHAPES.len() + self.shape as usize
    }

    pub fn label(self) -> String {
        let hue = match self.hue {
            Hue::Red => "красный",
            Hue::Orange => "рыжий",
            Hue::Yellow => "жёлтый",
            Hue::Blue => "синий",
            Hue::Violet => "лиловый",
            Hue::White => "белый",
        };
        let shape = match self.shape {
            Shape::Round => "круглый",
            Shape::Long => "вытянутый",
            Shape::Sharp => "острый",
        };
        format!("{hue} и {shape}")
    }
}

pub(crate) const HUES: [Hue; 6] = [Hue::Red, Hue::Orange, Hue::Yellow, Hue::Blue, Hue::Violet, Hue::White];
pub(crate) const SHAPES: [Shape; 3] = [Shape::Round, Shape::Long, Shape::Sharp];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Как вишня: в руке помещается несколько.
    Small,
    /// Как яблоко: в руке один.
    Plain,
    /// Как арбуз: нужны обе руки.
    Big,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Plain, Size::Big];

    /// Сколько таких унесут эти руки.
    pub fn fits(self, hands: u32) -> u32 {
        match self {
            Size::Small => hands * 4,
            Size::Plain => hands,
            Size::Big => hands / 2,
        }
    }

    /// Сколько таких идёт в котёл.
    pub(crate) fn per_pot(self) -> u32 {
        self.fits(2).div_ceil(if self == Size::Small { 2 } else { 1 })
    }

    /// Сколько это еды на глаз.
    pub(crate) fn portion(self) -> f32 {
        [0.5, 1.0, 2.0][self as usize]
    }

    /// Каким плод выпал. У каждого вида есть свой размер, но изредка рождаются
    /// девианты. Обычный с равным шансом мельчает или вырастает, а крайние идут
    /// к другому краю через обычный: на каждый шаг свой бросок.
    pub fn deviate(self, chance: f32, mut roll: impl FnMut() -> f32) -> Size {
        match self {
            Size::Plain if roll() < chance => {
                if roll() < 0.5 {
                    Size::Small
                } else {
                    Size::Big
                }
            }
            Size::Plain => Size::Plain,
            edge if roll() >= chance => edge,
            _ if roll() >= chance => Size::Plain,
            Size::Small => Size::Big,
            Size::Big => Size::Small,
        }
    }
}

/// В каком плод виде. Видно это сразу, и кроме вида ничего о нём не скрыто.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Fresh,
    Wilted,
    Rotten,
    Dried,
    /// Полежал в воде.
    Soaked,
}

impl State {
    pub const ALL: [State; 5] = [State::Fresh, State::Wilted, State::Rotten, State::Dried, State::Soaked];

    /// Какую долю сытности сохраняет.
    pub(crate) fn worth(self) -> f32 {
        [1.0, 0.75, 0.2, 0.6, 1.0][self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fruit {
    pub kind: Kind,
    pub size: Size,
    pub state: State,
}

/// Где растёт.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Bush,
    Tree,
    Ground,
    /// Сверху только цветок: цвет его выдаёт, а форму нет.
    Under,
}

/// То, что о виде говорит первый взгляд.
#[derive(Clone, Copy, Debug)]
pub struct Nature {
    pub size: Size,
    pub place: Place,
    /// Как часто рождаются девианты.
    pub deviance: f32,
    /// Во сколько раз плод сильнее соседнего меньшего размера.
    pub step: f32,
}

/// На что действует съеденное.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift {
    /// Бодрит или клонит в сон.
    Vigor,
    /// Греет или холодит.
    Warmth,
    /// Лечит или травит.
    Health,
    /// Успокаивает или тревожит.
    Calm,
    /// Освежает или вызывает жажду.
    Juice,
}

/// То, что узнаёшь, только попробовав.
#[derive(Clone, Copy, Debug)]
pub struct Savour {
    /// Бывает, что в таком виде плод не разжевать. Варёное съедобно всегда.
    pub edible: bool,
    /// Насколько утоляет голод плод обычного размера.
    pub satiety: f32,
    /// От -1, горечи, до 1, сладости.
    pub taste: f32,
    pub gift: Gift,
    /// От -1, вреда, до 1, пользы.
    pub force: f32,
    /// Жирный: из такого давят масло. Сырой и варёный одинаково пачкают пальцы.
    pub oily: bool,
}

impl Savour {
    /// Вода уносит горечь и вред, а заодно понемногу сладость и пользу.
    pub(crate) fn steeped(self, leach: f32) -> Savour {
        let wash = |x: f32| x * if x < 0.0 { 1.0 - leach } else { 1.0 - 0.4 * leach };
        Savour { taste: wash(self.taste), force: wash(self.force), ..self }
    }

    pub fn label(&self) -> String {
        if !self.edible {
            return if self.oily { format!("{INEDIBLE}, жирный") } else { INEDIBLE.into() };
        }
        let taste = match self.taste {
            t if t > 0.35 => Some("сладкий"),
            t if t < -0.35 => Some("горький"),
            _ => None,
        };
        let filling = match self.satiety {
            s if s < 35.0 => "почти не сытный",
            _ => "утоляет голод",
        };
        let fat = self.oily.then_some("жирный");
        let parts: Vec<&str> = [self.effect(), Some(filling), taste, fat].into_iter().flatten().collect();
        parts.join(", ")
    }

    /// Самое важное одним словом.
    pub fn gist(&self) -> &'static str {
        self.effect().unwrap_or("утоляет голод")
    }

    /// Заметное действие, если оно есть.
    pub fn effect(&self) -> Option<&'static str> {
        if !self.edible {
            return Some(INEDIBLE);
        }
        Some(match (self.gift, self.force) {
            (_, f) if f.abs() < 0.12 => return None,
            (Gift::Vigor, f) if f > 0.0 => "бодрит",
            (Gift::Vigor, _) => "клонит в сон",
            (Gift::Warmth, f) if f > 0.0 => "греет",
            (Gift::Warmth, _) => "холодит",
            (Gift::Health, f) if f > 0.0 => "лечит",
            (Gift::Health, _) => "крутит живот",
            (Gift::Calm, f) if f > 0.0 => "успокаивает",
            (Gift::Calm, _) => "тревожит",
            (Gift::Juice, f) if f > 0.0 => "освежает",
            (Gift::Juice, _) => "вызывает жажду",
        })
    }
}

/// Что с плодом сделали, прежде чем съесть. Для языка это три разные еды.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prep {
    Raw,
    /// Полежал в воде.
    Soaked,
    Stewed,
}

impl Prep {
    pub const ALL: [Prep; 3] = [Prep::Raw, Prep::Soaked, Prep::Stewed];

    /// Как это добавить к виду плода. О сыром не говорят.
    pub fn label(self) -> Option<&'static str> {
        [None, Some("замоченный"), Some("варёный")][self as usize]
    }
}

/// Еда глазами того, кто её знает: вид и то, что с ним сделали.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Food {
    pub kind: Kind,
    pub prep: Prep,
}

impl Food {
    pub fn raw(kind: Kind) -> Self {
        Self { kind, prep: Prep::Raw }
    }

    pub fn soaked(kind: Kind) -> Self {
        Self { kind, prep: Prep::Soaked }
    }

    pub fn stewed(kind: Kind) -> Self {
        Self { kind, prep: Prep::Stewed }
    }

    pub fn label(self) -> String {
        let kind = self.kind.label();
        self.prep.label().map_or(kind.clone(), |how| format!("{kind}, {how}"))
    }
}

/// Закон мира об одном виде. Выпадает один раз, при сотворении, и нерушим:
/// что одинаково нарисовано, то одинаково и действует.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Law {
    pub(crate) nature: Nature,
    raw: Savour,
    soaked: Savour,
    stewed: Savour,
    /// Пробовал ли кто-нибудь, по `Prep as usize`.
    tried: [bool; 3],
}

impl Law {
    #[cfg(test)]
    pub(crate) fn sweeten(&mut self, taste: f32) {
        for savour in [&mut self.raw, &mut self.soaked, &mut self.stewed] {
            (savour.edible, savour.taste, savour.satiety, savour.force) = (true, taste, 40.0, 0.0);
        }
    }

    pub(crate) fn all(seed: u64) -> [Law; Kind::COUNT] {
        // До первого горшка живут тем, чего больше всего и что уносят в одной руке: иначе никто бы не дожил.
        let handy = |k: &Kind| size_of(seed, k.index()) != Size::Big;
        let staples = [staple(seed, |_| true), staple(seed, handy)];
        // Хоть один нередкий вид жирный в любом мире: иначе до лампы не дойти.
        let mut common: Vec<Kind> = Kind::all().collect();
        common.sort_by(|a, b| abundance(seed, *b).total_cmp(&abundance(seed, *a)));
        let oily = Some(common[(noise::hash(seed ^ 349, 0, 0, 0) % 4) as usize].index());
        std::array::from_fn(|i| {
            let roll = |salt: u64, k| noise::hash01(seed ^ salt, i as i64, k, 0);
            let nature = Nature {
                size: size_of(seed, i),
                place: [Place::Bush, Place::Tree, Place::Ground, Place::Under][(roll(211, 1) * 4.0) as usize],
                deviance: crate::odds::Law::Deviance.of(seed, i as i64),
                step: crate::odds::Law::Step.of(seed, i as i64),
            };
            // Сырой и сваренный плод — разное: у каждого свои сытость, вкус и сила.
            let savour = |stewed: bool| {
                let (salt, key) = (if stewed { 223 } else { 227 }, 2 * i as i64 + stewed as i64);
                let gifts = [Gift::Vigor, Gift::Warmth, Gift::Health, Gift::Calm, Gift::Juice];
                Savour {
                    edible: true,
                    satiety: if stewed { crate::odds::Law::StewSatiety } else { crate::odds::Law::RawSatiety }
                        .of(seed, i as i64),
                    taste: crate::odds::Law::Taste.of(seed, key),
                    gift: gifts[(roll(salt, 2) * 5.0) as usize],
                    force: crate::odds::Law::Force.of(seed, key),
                    oily: oily == Some(i) || roll(347, 0) < crate::odds::Law::Oily.of(seed, 0),
                }
            };
            // В одном мире сырым не съесть каждый седьмой вид, в другом почти каждый второй.
            let tough = crate::odds::Law::Tough.of(seed, 0);
            let raw = match staples.iter().all(|s| s.is_none_or(|s| s.index() != i)) && roll(337, 0) < tough {
                true => Savour {
                    edible: false,
                    satiety: 0.0,
                    taste: 0.0,
                    gift: Gift::Vigor,
                    force: 0.0,
                    oily: savour(true).oily,
                },
                false => savour(false),
            };
            // Из твёрдых в воде размокают не все, а у прочих она вымывает горечь и вред.
            let leach = crate::odds::Law::Leaches.of(seed, 0);
            let softens = roll(367, 0) < crate::odds::Law::Softens.of(seed, 0);
            let soaked = if raw.edible || softens { savour(false).steeped(leach) } else { raw };
            Law { nature, raw, soaked, stewed: savour(true), tried: [false; 3] }
        })
    }
}

/// Плоды, висящие или лежащие на одном гексе.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crop {
    pub kind: Kind,
    pub place: Place,
    /// Сколько каких, по `Size as usize`.
    pub left: [u32; 3],
}

impl Crop {
    pub fn count(&self) -> u32 {
        self.left.iter().sum()
    }

    pub fn fruits(self) -> impl Iterator<Item = (Fruit, u32)> {
        let some = move |size: Size| (Fruit { kind: self.kind, size, state: State::Fresh }, self.left[size as usize]);
        Size::ALL.into_iter().map(some).filter(|f| f.1 > 0)
    }

    pub(crate) fn terrain(&self) -> Terrain {
        match self.place {
            Place::Bush => Terrain::Bush,
            Place::Tree => Terrain::Tree,
            Place::Ground | Place::Under => Terrain::Grass,
        }
    }

    /// На кустах и деревьях плоды зреют заново, остальное вырастает один раз.
    pub(crate) fn perennial(&self) -> bool {
        matches!(self.place, Place::Bush | Place::Tree)
    }

    /// Урожай рождается целиком, и каждый плод бросает за себя сам.
    pub(crate) fn fill(&mut self, nature: Nature, seed: u64) {
        let mut n = 0;
        let mut roll = || {
            n += 1;
            noise::hash01(seed, n, 0, 0)
        };
        let (few, many) = match nature.size {
            Size::Small => (4.0, 10.0),
            Size::Plain => (2.0, 5.0),
            Size::Big => (1.0, 2.0),
        };
        let count = (few + (many - few) * roll()) as u32;
        self.left = [0; 3];
        for _ in 0..count {
            self.left[nature.size.deviate(nature.deviance, &mut roll) as usize] += 1;
        }
    }
}

/// Как охотно тьма рождает этот вид. В каждом мире одни виды сплошь и рядом,
/// другие попадаются раз в жизни, а третьих не встретить вовсе.
pub(crate) fn abundance(seed: u64, kind: Kind) -> f32 {
    crate::odds::Law::Abundance.of(seed, kind.index() as i64)
}

fn size_of(seed: u64, kind: usize) -> Size {
    Size::ALL[(noise::hash01(seed ^ 211, kind as i64, 0, 0) * 3.0) as usize]
}

/// Чего вокруг больше всего среди таких.
pub(crate) fn staple(seed: u64, fits: impl Fn(&Kind) -> bool) -> Option<Kind> {
    let often = |k: &Kind| abundance(seed, *k);
    Kind::all().filter(fits).max_by(|a, b| often(a).total_cmp(&often(b)))
}

/// Что выросло там, где тьма расщедрилась.
pub(crate) fn pick_kind(seed: u64, roll: f32) -> Kind {
    let total: f32 = Kind::all().map(|k| abundance(seed, k)).sum();
    let mut left = roll * total;
    Kind::all()
        .find(|&k| {
            left -= abundance(seed, k);
            left < 0.0
        })
        .unwrap_or(Kind { hue: Hue::Red, shape: Shape::Round })
}

impl World {
    /// Закон о вкусе. Людям и игроку он неведом: они видят только `Settler::lore`.
    pub(crate) fn savour(&self, food: Food) -> &Savour {
        let law = &self.laws[food.kind.index()];
        match food.prep {
            Prep::Raw => &law.raw,
            Prep::Soaked => &law.soaked,
            Prep::Stewed => &law.stewed,
        }
    }

    /// Насколько сильно действует порция: чем крупнее плод, тем сильнее.
    pub fn power(&self, item: Item) -> f32 {
        match item {
            Item::Fruit(f) => {
                let step = self.laws[f.kind.index()].nature.step;
                step.powi(f.size as i32 - 1)
            }
            _ => 1.0,
        }
    }

    pub(crate) fn would_eat(&self, s: &Settler, item: Item) -> bool {
        item.food().is_some_and(|food| match s.belief(food) {
            // Кто знает, что от гнилого бывает, терпит до последнего.
            _ if item.state() == State::Rotten => {
                s.hunger > if s.holds(Truth::RotGripes) { crate::gut::LAST_RESORT } else { STARVING }
            }
            // Жевать это бесполезно, хоть умирай.
            Some(b) if !b.savour.edible && b.told_by.is_none() => false,
            _ if food.prep == Prep::Raw && s.touch(food.kind).is_some_and(|t| t.tough) => false,
            _ => s.hunger > STARVING || self.esteem(s, food) > 0.0,
        })
    }

    /// Стоит ли нести домой: если сырым противно, может, хоть сварить.
    pub(crate) fn worth_carrying(&self, s: &Settler, kind: Kind) -> f32 {
        let (raw, stewed) = (self.esteem(s, Food::raw(kind)), self.esteem(s, Food::stewed(kind)));
        // Замочить тоже способ, если знают, что из этого выйдет.
        let soaked = self.soak_hope(s, kind);
        // Жирное несут, каким бы оно ни было на вкус: кто умеет — на масло, а кто видел, как жир горит, — разобраться.
        if (s.holds(Truth::Press) || s.holds(Truth::FatBurns)) && s.knows_fat(kind) {
            return raw.max(stewed).max(0.5);
        }
        // Варить не в чем, а сырым не съесть: такое и нести незачем, если только оно не размокнет.
        if self.crock().is_none() && self.too_tough(s, kind) {
            return soaked.unwrap_or(0.0).max(0.0);
        }
        let good = raw.max(stewed).max(soaked.unwrap_or(stewed));
        // Раз голодный такое съест, то и сорвёт, если нет ничего лучше.
        if s.hunger > STARVING && !self.too_tough(s, kind) { good.max(0.2) } else { good }
    }

    /// Что человек думает о том, что растёт на гексе. Под цветком плода не видно:
    /// остаётся вспомнить, что попадалось под такими же.
    pub(crate) fn promise(&self, s: &Settler, crop: &Crop) -> f32 {
        if crop.place != Place::Under {
            return self.worth_carrying(s, crop.kind);
        }
        let alike = |k: &Kind| {
            k.hue == crop.kind.hue
                && self.laws[k.index()].nature.place == Place::Under
                && Prep::ALL.into_iter().any(|prep| s.belief(Food { kind: *k, prep }).is_some())
        };
        let known: Vec<f32> = Kind::all().filter(alike).map(|k| self.worth_carrying(s, k)).collect();
        if known.is_empty() { 0.5 } else { known.iter().sum::<f32>() / known.len() as f32 }
    }

    /// Сколько порций в запасе этот человек согласен есть.
    pub(crate) fn meals_for(&self, s: &Settler) -> f32 {
        let portion = |item: Item| match item {
            Item::Fruit(f) => f.size.portion() * f.state.worth(),
            _ => 1.0,
        };
        // Гнилое за еду не считают, хотя с голоду съедят и его.
        Item::foods()
            .filter(|&i| self.stock(i) > 0 && i.state() != State::Rotten && self.would_eat(s, i))
            .map(|i| self.stock(i) as f32 * portion(i))
            .sum()
    }

    /// Голодает, а в запасе нет ничего, что стал бы есть: дома ждать нечего.
    pub(crate) fn starving(&self, s: &Settler) -> bool {
        s.hunger > STARVING && self.meals_for(s) <= 0.0
    }

    /// Знает ли человек, что сырым это не съесть.
    pub(crate) fn too_tough(&self, s: &Settler, kind: Kind) -> bool {
        s.belief(Food::raw(kind)).is_some_and(|b| !b.savour.edible) || s.touch(kind).is_some_and(|t| t.tough)
    }

    /// Сколько порций выйдет из того, что сырым не съесть, когда есть в чём варить.
    pub(crate) fn potfuls(&self, s: &Settler) -> f32 {
        let raw = Item::foods().filter_map(|item| match item {
            Item::Fruit(f)
                if !matches!(f.state, State::Rotten | State::Soaked)
                    && self.too_tough(s, f.kind)
                    && self.worth_carrying(s, f.kind) > 0.0 =>
            {
                Some(self.stock(item) as f32 * f.size.portion())
            }
            _ => None,
        });
        raw.sum()
    }

    /// Сколько порций в запасе годится хоть кому-то.
    pub(crate) fn meals(&self) -> f32 {
        self.kin().map(|s| self.meals_for(s)).fold(0.0, f32::max)
    }

    /// Что этот человек бросил бы в котёл и сколько.
    pub(crate) fn pot_choice(&self, s: &Settler) -> Option<(Item, u32)> {
        let ready = Item::foods().filter_map(|item| match item {
            // Замоченное и так готово.
            Item::Fruit(f)
                if !matches!(f.state, State::Rotten | State::Soaked) && self.stock(item) >= f.size.per_pot() =>
            {
                let hope = self.esteem(s, Food::stewed(f.kind));
                let wish = hope + self.for_others(s, f.kind);
                (hope > 0.0).then_some((
                    item,
                    f.size.per_pot(),
                    wish + Self::thrift(item) + 0.02 * self.stock(item) as f32,
                ))
            }
            _ => None,
        });
        ready.max_by(|a, b| a.2.total_cmp(&b.2)).map(|(item, n, _)| (item, n))
    }

    /// С голоду съедят и гнилое, но радости в этом мало, а потом может скрутить живот.
    fn swallow_rot(&mut self, i: usize, item: Item) {
        let (sated, until) = (30.0 * State::Rotten.worth() * self.power(item), self.tick + FEELING_TICKS);
        let s = &mut self.settlers[i];
        s.hunger = (s.hunger - sated).max(0.0);
        s.feel(("гнилая еда", -8.0), until);
        s.speech = Some(("Лучше уж это, чем ничего…", self.tick + 40));
        self.ate_rot(i, self.power(item));
    }

    /// Порция проглочена: закон действует, а съевший узнаёт его на себе.
    pub(crate) fn ingest(&mut self, i: usize, item: Item) {
        let Some(food) = item.food() else { return };
        let (now, until) = (self.tick, self.tick + FEELING_TICKS);
        if item.state() == State::Rotten {
            return self.swallow_rot(i, item);
        }
        let savour = *self.savour(food);
        let tried = &mut self.laws[food.kind.index()].tried[food.prep as usize];
        let unheard = !std::mem::replace(tried, true);
        let power = self.power(item);
        if item.state() != State::Dried {
            self.moisten(i, food.prep == Prep::Stewed, power);
        }
        let s = &mut self.settlers[i];
        let novel = !s.tasted(food);
        let told = s.belief(food).copied().filter(|b| b.told_by.is_some());
        let hoped = told.map(|b| b.savour).or(s.guess(food).map(|g| g.alike.savour)).map(|s| s.force);
        // Осторожные незнакомое сперва лизнут.
        let sip =
            novel && s.belief(food).is_none() && s.is(Trait::Careful) && (savour.force < 0.0 || savour.taste < -0.35);
        let dose = if sip { 0.3 } else { 1.0 } * power;

        let nudge = |need: &mut f32, by: f32| *need = (*need - by).clamp(0.0, 100.0);
        nudge(&mut s.hunger, savour.satiety * dose * item.state().worth());
        if item.state() == State::Dried {
            // Вода ушла, и теперь её хочется.
            nudge(&mut s.thirst, -18.0 * power);
        }
        let force = savour.force * dose;
        match savour.gift {
            Gift::Vigor => nudge(&mut s.fatigue, 35.0 * force),
            Gift::Warmth => nudge(&mut s.chill, 45.0 * force),
            Gift::Calm => nudge(&mut s.strain, 18.0 * force),
            Gift::Juice => nudge(&mut s.thirst, 60.0 * force),
            // Отравиться насмерть нельзя, но слечь — вполне.
            Gift::Health if force < 0.0 => s.health = s.health.min((s.health + 35.0 * force).max(20.0)),
            Gift::Health => s.health = (s.health + 35.0 * force).min(100.0),
        }
        let pang = match savour.gift {
            Gift::Health if force < -0.1 => Some(("живот крутит", -8.0)),
            Gift::Calm if force < -0.1 => Some(("тревожная еда", -5.0)),
            Gift::Juice if force > 0.1 => Some(("свежесть", 5.0)),
            _ => None,
        };
        let pang = if savour.edible { pang } else { Some(("зубы обломать можно", -4.0)) };
        let flavour = match savour.taste {
            t if t > 0.35 => Some(("сладкая еда", 7.0)),
            t if t < -0.35 => Some(("горечь во рту", -4.0)),
            _ => None,
        };
        for feeling in [flavour, pang].into_iter().flatten() {
            s.feel(feeling, until);
        }
        if !novel {
            return;
        }
        s.lore.retain(|b| b.food != food);
        s.lore.push(Belief { food, savour, told_by: None, sure: true, carved: false });
        // Догадка по сходству была, а вышло наоборот.
        let wrong = hoped.is_some_and(|h| h * savour.force < 0.0 && (h - savour.force).abs() > 0.3);
        let line = match (savour.effect().unwrap_or(""), savour.taste) {
            _ if wrong && told.is_some() => "А говорили совсем другое!",
            _ if wrong => "Вот тебе и похож!",
            (INEDIBLE, _) => "Тьфу, не разжевать!",
            ("крутит живот", _) => "Ох… живот…",
            ("бодрит", _) => "Сна ни в одном глазу!",
            ("клонит в сон", _) => "Что-то глаза слипаются…",
            ("греет", _) => "Внутри как печка!",
            ("холодит", _) => "Бр-р, холодит!",
            ("лечит", _) => "И болеть перестало!",
            ("успокаивает", _) => "Как-то спокойнее стало",
            ("освежает", _) => "Как воды напиться!",
            ("вызывает жажду", _) => "Пить… срочно пить…",
            ("тревожит", _) => "Сердце колотится…",
            (_, t) if t > 0.35 => "Сладко!",
            (_, t) if t < -0.35 => "Тьфу, горечь!",
            _ => "Есть можно",
        };
        s.speech = Some((line, now + 40));
        let (me, name) = (s.id, s.name);
        self.stats.surprised += wrong as u32;
        if told.is_none() {
            self.recall_bite(i, food);
        }
        // Слово проверено делом: доверие к рассказчику крепнет или тает.
        if let Some((by, lie)) = told.and_then(|b| b.told_by.map(|by| (by, b.savour.gist() != savour.gist()))) {
            self.change_regard(me, by, (0.0, if lie { -4.0 } else { 2.0 }, 0.0));
            if lie {
                self.stats.refuted += 1;
                self.log(format!("{name}, слух не подтвердился: {} = {}", food.label(), savour.label()));
            }
        }
        if unheard {
            self.stats.tasted += 1;
            self.log(format!("{name}, новый вкус: {} = {}", food.label(), savour.label()));
        }
        match food.prep {
            Prep::Raw => {
                self.heed_nose(i, food.kind);
                self.rue_beast(i, food.kind);
            }
            Prep::Soaked => self.heed_soak(i, food.kind),
            Prep::Stewed => {}
        }
    }
}

impl crate::Tile {
    /// Плоды, которые уже можно брать.
    pub fn harvest(&self) -> Option<Crop> {
        self.crop.filter(|c| c.count() > 0 && (!c.perennial() || self.growth >= GROWTH_MAX))
    }
}
