//! Поселенец: тело, характер, нужды, одежда, цель и план.

use std::collections::VecDeque;

use crate::craft::Craft;
use crate::fruit::State;
use crate::fruit::{Food, Fruit, Kind, Size};
use crate::lore::{Belief, Source, Thing, Tool, Truth};
use crate::reckon::{Reckoning, Watch};
use crate::rhythm::{Rhythm, Tune};
use crate::society::{Deed, Grudge};
use crate::soil::{LAYER, Matter, Pile};
use crate::song::Song;
use crate::taste::{Palate, Relish};
use crate::wood::{Cut, Ember, Logs};
use crate::{Action, Aid, Ail, Herb, Hex, Make, Outburst, Piece, Remedy, Slots, Spell, noise};
use crate::{Assay, Knack, Ore, Pursuit, Trust};

/// Палка горит быстро, и в руке, и воткнутая в землю.
pub const TORCH_TICKS: u32 = 600;
/// Факел яркий, а лампа с одной мерой масла светит как такая же на земле.
const TORCH_RADIUS: u32 = 4;
const LAMP_RADIUS: u32 = 3;
/// Сколько тиков человек выдерживает в полной темноте.
pub const FEAR_MAX: u32 = 150;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Wood(Cut),
    Fiber,
    Pelt,
    /// Срезанный бамбук.
    Cane,
    /// Кубики почвы или кирпичи; каких они сортов, см. `Settler::cubes`.
    Cube(Matter),
    Fruit(Fruit),
    /// Порция похлёбки из плодов этого вида.
    Stew(Kind),
    /// Кружка браги из плодов этого вида. Крепость видна по цвету.
    Brew(Kind),
    /// Мера масла.
    Oil,
    /// Лампа, которую ещё не поставили.
    Lamp,
    /// Кусок древесного угля.
    Char,
    /// Вода в туеске, как зачерпнули. В запас её не кладут: только в горшок.
    Water,
    /// Стебли приметной травы.
    Herb(Herb),
    /// Они же, высушенные у огня.
    Sheaf(Herb),
}

impl Item {
    const PLAIN: usize = Cut::ALL.len() + 9 + Herb::ALL.len();
    pub const COUNT: usize = Self::PLAIN + Kind::COUNT * Self::FOODS + 1 + Herb::ALL.len();
    /// Три размера в пяти состояниях, похлёбка и брага.
    const FOODS: usize = 17;

    pub fn index(self) -> usize {
        match self {
            Item::Wood(cut) => cut as usize,
            Item::Fiber => Cut::ALL.len(),
            Item::Pelt => Cut::ALL.len() + 1,
            Item::Cube(matter) => Cut::ALL.len() + 2 + matter as usize,
            Item::Cane => Self::PLAIN - 1,
            Item::Oil => Self::PLAIN - 2,
            Item::Lamp => Self::PLAIN - 3,
            Item::Char => Self::PLAIN - 4,
            Item::Fruit(f) => Self::PLAIN + f.kind.index() * Self::FOODS + f.state as usize * 3 + f.size as usize,
            Item::Stew(kind) => Self::PLAIN + kind.index() * Self::FOODS + 15,
            Item::Brew(kind) => Self::PLAIN + kind.index() * Self::FOODS + 16,
            Item::Water => Self::PLAIN + Kind::COUNT * Self::FOODS,
            Item::Sheaf(h) => Self::COUNT - 1 - h as usize,
            Item::Herb(h) => Self::PLAIN - 5 - h as usize,
        }
    }

    /// Всё, что можно есть.
    pub fn foods() -> impl Iterator<Item = Item> {
        Kind::all().flat_map(|kind| {
            let sizes = move |state| Size::ALL.into_iter().map(move |size| Item::Fruit(Fruit { kind, size, state }));
            let fruits = State::ALL.into_iter().flat_map(sizes);
            fruits.chain([Item::Stew(kind)])
        })
    }

    /// Насколько это свежо. Похлёбку едят горячей, а скисшую сразу выливают.
    pub fn state(self) -> State {
        if let Item::Fruit(f) = self { f.state } else { State::Fresh }
    }

    pub fn food(self) -> Option<Food> {
        match self {
            Item::Fruit(f) if f.state == State::Soaked => Some(Food::soaked(f.kind)),
            Item::Fruit(f) => Some(Food::raw(f.kind)),
            Item::Stew(kind) => Some(Food::stewed(kind)),
            _ => None,
        }
    }

    /// Сколько унесёт тот, у кого свободно столько рук.
    pub fn fits(self, hands: u32) -> u32 {
        match self {
            // Охапку зажимают и под мышкой.
            Item::Wood(cut) => cut.fits(hands),
            Item::Fiber | Item::Pelt => 4 + 4 * hands,
            Item::Cane | Item::Char | Item::Herb(_) | Item::Sheaf(_) => 4 * hands,
            // Высохшее легче и меньше.
            Item::Fruit(f) if f.state == State::Dried => 2 * f.size.fits(hands),
            Item::Fruit(f) => f.size.fits(hands),
            Item::Stew(_) | Item::Brew(_) | Item::Lamp | Item::Water => hands,
            Item::Oil => 2 * hands,
            Item::Cube(_) => LAYER * hands,
        }
    }

    pub fn label(self) -> String {
        match self {
            Item::Wood(cut) => cut.label().into(),
            Item::Fiber => "трава".into(),
            Item::Pelt => "тёмный мех".into(),
            Item::Cane => "бамбук".into(),
            Item::Cube(matter) => matter.label().into(),
            Item::Fruit(f) => {
                let size = match f.size {
                    Size::Small => "мелкий ",
                    Size::Plain => "",
                    Size::Big => "огромный ",
                };
                let state = ["", "вялый ", "гнилой ", "сушёный ", "замоченный "][f.state as usize];
                format!("{state}{size}{} плод", f.kind.label())
            }
            Item::Stew(_) => "похлёбка".into(),
            Item::Brew(_) => "пенное".into(),
            Item::Oil => "масло".into(),
            Item::Lamp => "лампа".into(),
            Item::Char => "древесный уголь".into(),
            Item::Water => "вода".into(),
            Item::Herb(h) => h.label().into(),
            Item::Sheaf(h) => format!("сушёная {}", h.label()),
        }
    }
}

/// За чем уходят во тьму. Какая еда там найдётся, заранее не знает никто.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quest {
    Wood,
    Food,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    Shirt,
    Boots,
    Scarf,
    Hat,
    Cloak,
}

impl Wear {
    pub const ALL: [Wear; 5] = [Wear::Shirt, Wear::Cloak, Wear::Boots, Wear::Hat, Wear::Scarf];

    /// Из чего и сколько нужно, чтобы сшить.
    pub fn cost(self) -> (Item, u32) {
        match self {
            Wear::Shirt => (Item::Fiber, 4),
            Wear::Boots | Wear::Scarf => (Item::Fiber, 3),
            Wear::Hat => (Item::Pelt, 1),
            Wear::Cloak => (Item::Pelt, 2),
        }
    }

    /// Доля холода, которую вещь не пропускает.
    pub fn warmth(self) -> f32 {
        match self {
            Wear::Shirt => 0.10,
            Wear::Boots | Wear::Scarf => 0.12,
            Wear::Hat => 0.16,
            Wear::Cloak => 0.30,
        }
    }

    /// Доля урона, которую вещь принимает на себя.
    pub fn armor(self) -> f32 {
        match self {
            Wear::Shirt | Wear::Hat => 0.10,
            Wear::Cloak => 0.30,
            _ => 0.03,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Wear::Shirt => "рубаха",
            Wear::Boots => "лапти",
            Wear::Scarf => "шарф",
            Wear::Hat => "шапка",
            Wear::Cloak => "плащ",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Garment {
    pub kind: Wear,
    /// Номер краски; цвет выбирает отрисовка.
    pub dye: u8,
    /// 1 — новая вещь, 0 — рассыпалась.
    pub state: f32,
    /// Чьё имя хранит вещь погибшего. Такую берегут, и она не ветшает.
    pub memory: Option<&'static str>,
    /// Насколько промокла: 0 — сухая, 1 — насквозь.
    pub wet: f32,
    /// Узор или случайный отпечаток.
    pub paint: Option<crate::Paint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    Brave,
    Careful,
    Chatty,
    Grumpy,
    Kind,
    Cheerful,
    Sleepy,
    Hungry,
    /// Любит сводить действие с предметом и смотреть, что выйдет.
    Curious,
    /// Умеет проводить досуг и за лишнюю работу не хватается.
    Idle,
}

impl Trait {
    const ALL: [Trait; 10] = [
        Trait::Brave,
        Trait::Chatty,
        Trait::Kind,
        Trait::Sleepy,
        Trait::Curious,
        Trait::Careful,
        Trait::Grumpy,
        Trait::Cheerful,
        Trait::Idle,
        Trait::Hungry,
    ];

    /// Две черты из разных половин списка не противоречат друг другу, а стоящие друг
    /// напротив друга вместе не выпадают: смелость с осторожностью, сонливость с праздностью.
    fn pair(roll: u64) -> [Trait; 2] {
        let first = (roll % 5) as usize;
        let second = 5 + (first + 1 + (roll / 5 % 4) as usize) % 5;
        [Self::ALL[first], Self::ALL[second]]
    }

    pub fn label(self) -> &'static str {
        match self {
            Trait::Brave => "смелость",
            Trait::Careful => "осторожность",
            Trait::Chatty => "болтливость",
            Trait::Grumpy => "ворчливость",
            Trait::Kind => "доброта",
            Trait::Cheerful => "весёлый нрав",
            Trait::Sleepy => "любовь поспать",
            Trait::Hungry => "большой аппетит",
            Trait::Curious => "любознательность",
            Trait::Idle => "праздность",
        }
    }
}

/// Событие, которое ещё какое-то время греет или гложет.
#[derive(Clone, Debug)]
pub struct Moodlet {
    pub label: &'static str,
    pub value: f32,
    pub until: u64,
}

/// Зачем: мотивация. Как её достичь, решает планировщик (см. `plan`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Idle,
    Eat,
    Sleep,
    Cook,
    Warm,
    Drink(Hex),
    /// Выпить кипячёной у костра.
    Sip,
    /// Принести воды отсюда и вскипятить в горшке.
    Boil(Hex),
    /// Промыть рану в этой воде, а без места — кипячёной у костра.
    Wash(Option<Hex>),
    Dress(Wear),
    /// Вид общения из `social::TALKS` и собеседник.
    Talk(u8, u32),
    /// Занятие из `social::PASTIMES`.
    Pastime(u8),
    /// Посидеть со всеми за столом или у огня, раз позвали.
    Gathering,
    /// Вернуться к костру и сложить ношу.
    Return,
    Gather(Item, Hex),
    /// Приложить руки к незнакомому и посмотреть, что выйдет.
    Probe(Tool, Thing, Hex),
    /// Повалить голый ствол.
    Fell(Hex),
    /// Скрутить себе верёвку.
    Twist,
    /// Выковать лезвие и насадить его на палку.
    Forge,
    Haft,
    /// Накормить костёр горючей рудой.
    Stoke,
    /// Переделать вещь из материала получше.
    Refit(Piece, Hex, Make),
    /// Перекинуть мост через исхоженный брод.
    Span(Hex, crate::bridge::Deck),
    /// Снять мокрую вещь и развесить у огня.
    Air(Wear),
    /// Поднять подъёмный мост перед сном.
    Hoist(Hex),
    /// Оттащить постель туда, где тише.
    Shift(Hex),
    /// Уложить кубики почвы на гекс.
    Lay(Hex),
    /// Посадить плод.
    Sow(Hex),
    /// Взрыхлить землю палкой.
    Till(Hex),
    /// Поставить плетень вокруг грядки или ямы.
    Fence(Hex),
    /// Прогнать роюна огнём или стуком.
    Rout(u32),
    /// Положить роюну угощение в стороне и почесать ему бок.
    Bait(u32),
    Scratch(u32),
    /// Обложить костёр кирпичом.
    Line,
    /// Сложить печь.
    Raise(Hex),
    /// Укрыть дрова землёй, а потом раскопать.
    Char(Hex),
    /// Повесить плоды сушиться, снять высохшие, вынести гнилые.
    Dry,
    TakeDown(u8),
    Dump(Hex),
    /// Замочить плоды: откуда черпать, если туеска с водой у костра ещё нет. И вынуть размокшие.
    Soak(Option<Hex>),
    Unsoak,
    /// Размочить волокно или кору и согнуть из коры короб.
    Steep(crate::Stuff, Option<Hex>),
    Bend,
    /// Расписать горшок, рубаху или лицо.
    Paint(crate::Canvas),
    /// Закопать вещь и раскопать закопанное.
    Hoard(Hex),
    Unhoard(Hex),
    /// Поставить брагу, открыть готовую, выпить.
    Ferment,
    Broach(u8),
    Quaff,
    /// Стучать по тому, что под рукой.
    Drum,
    /// Выдавить масло.
    Press,
    /// Сделать лампу.
    Lamp,
    /// Слепить горшок.
    Mould,
    /// Поставить горшок в огонь.
    Harden,
    /// Связать палку, скол и верёвку и посмотреть, что выйдет.
    Bind,
    /// Выстрогать клин и подсушить остриё.
    Whittle,
    /// Натянуть мех на второй горшок.
    Stretch,
    /// Подыграть тому, кто уже стучит.
    Join(u32),
    /// Отойти и побыть одному.
    Alone,
    /// Попросить сыграть.
    Encore(u32),
    Chant(u32),
    Lull(u32),
    /// Спеть у огня песню того, кого нет.
    Recall(u32),
    /// Рассказать у огня, что было на охоте, или послушать этого человека.
    Tale(u32),
    /// Бросить в огонь и посмотреть, что будет.
    Burn(Item),
    /// Понюхать незнакомый плод.
    Sniff(crate::Fruit),
    /// Растереть в пальцах и посмотреть, что будет.
    Rub(Item),
    /// Уйти с факелом во тьму искать предмет.
    Explore(Quest, Hex),
    /// Позвать кого-нибудь посветить: находку не унести одной рукой.
    Beckon(Hex),
    /// Позвать кого-нибудь посветить на охоте: тень там не одна.
    Rally(u32),
    /// Идти с факелом позади охотника.
    Back(u32),
    /// Светить тому, у кого заняты обе руки.
    Escort(u32),
    /// Заправить лампу и накормить костёр.
    Refuel(Hex),
    Tend(Hex),
    /// Развести второй костёр и перебраться к другому огню.
    Kindle(Hex),
    Move(Hex),
    /// Прийти к чужому костру мириться с тем, кто от тебя ушёл.
    Visit(u32),
    /// Пойти туда, куда зовёт дух.
    Heed(Hex),
    /// Просить духа вместе со всеми.
    Plead(crate::custom::Way),
    /// Спросить знахаря, что значит знак.
    Consult(u32),
    /// Пойти к лекарю и рассказать, что болит.
    Complain(u32),
    /// Собрать траву впрок.
    PutBy(Herb),
    /// Вырыть в глине прохладную яму.
    Sink(Hex),
    /// Отнести плоды в яму.
    Stow(Hex),
    /// Накрыть горшок.
    Cover,
    /// Положить в костёр дёрн, чтобы дымил.
    Smother,
    /// Отлить подвеску или, если `true`, бубенец.
    Cast(bool),
    /// Повесить бубенец на краю двора.
    Rig(Hex),
    /// Подарить подвеску.
    Bestow(u32),
    /// Отдать подвеску духу.
    Dedicate(Hex),
    /// Повесить траву сушиться у огня.
    Hang(Herb),
    /// Показать человеку траву и сказать, от чего она.
    Show(u32, Herb, crate::Ail),
    /// Оставить духу еду у кромки света.
    Offer(Item, Hex),
    Build(Hex),
    /// Обзавестись мебелью.
    Furnish(Piece, Hex),
    Fight(u32),
    /// Поймать тень и вытащить её на свет.
    Catch(u32),
    Haul(u32),
    /// Вырваться из её хватки.
    Struggle,
    /// Раздуть погашенный факел.
    Fan,
    Help(u32),
    Shout,
    /// Обойти кромку света, пока тьма давит.
    Watch(Hex),
    /// Отогнать стуком тень от лампы; место, откуда слышно.
    Drive(Hex),
    /// Удержать того, кто уходит во тьму.
    Rouse(u32),
    /// Разбудить себе смену.
    Relieve(u32),
    /// Не своя воля: сон или голос ведёт прочь от света.
    Stray(Spell),
    /// Поставить столбик с именем погибшего.
    Bury(u32, Hex),
    /// Вынести тело из тьмы на свет, пока она его не поглотила.
    Retrieve(u32),
    /// Идти по борозде: искать того, кого утащили.
    Track(u32),
    /// Снять догорающую лампу с отданной земли, пока тьма не забрала её вместе с землёй.
    Unmount(Hex),
    /// Отломить кусок светящегося бревна.
    Glean(Hex),
    /// Прийти к столбику и вспомнить.
    Mourn(u32),
    /// Вырезать на доске то, что знаешь.
    Inscribe(Hex),
    /// Прочесть, что вырезали другие.
    Read(Hex),
    /// Высказать обиду в лицо.
    Quarrel(u32),
    /// Попросить прощения.
    Amend(u32),
    /// Уговорить первого выслушать второго.
    Mediate(u32, u32),
    Comfort(u32),
    /// Отнести еду тому, кто совсем плох.
    Feed(u32),
    /// Помочь больному: попить, промыть рану, посидеть рядом.
    Nurse(u32, Aid),
    /// Полечить от этой болезни этим средством; себя тоже.
    Cure(u32, Ail, Remedy),
    /// Угостить просто так.
    Treat(u32),
    /// Подкормить зверька и прогнать его.
    Coax(u32),
    Shoo(u32),
    /// Отступить от зверя, который сейчас бросится.
    Yield(u32),
    Break(Outburst),
    /// Факела нет, вокруг тьма.
    Flee,
}

impl Goal {
    /// Куда ведёт дорога.
    pub(crate) fn destination(self) -> Option<Hex> {
        match self {
            Goal::Explore(_, h) | Goal::Move(h) | Goal::Heed(h) => Some(h),
            _ => self.target(),
        }
    }

    /// Место, которое незачем занимать двоим.
    pub fn target(self) -> Option<Hex> {
        match self {
            Goal::Paint(crate::Canvas::Seat(h) | crate::Canvas::Post(h))
            | Goal::Gather(_, h)
            | Goal::Probe(_, _, h)
            | Goal::Fell(h)
            | Goal::Refuel(h)
            | Goal::Tend(h)
            | Goal::Kindle(h)
            | Goal::Unmount(h)
            | Goal::Glean(h)
            | Goal::Build(h)
            | Goal::Furnish(_, h)
            | Goal::Shift(h)
            | Goal::Inscribe(h)
            | Goal::Lay(h)
            | Goal::Sow(h)
            | Goal::Till(h)
            | Goal::Fence(h)
            | Goal::Raise(h)
            | Goal::Char(h)
            | Goal::Dump(h)
            | Goal::Sink(h)
            | Goal::Hoard(h)
            | Goal::Unhoard(h)
            | Goal::Rig(h)
            | Goal::Bury(_, h) => Some(h),
            _ => None,
        }
    }

    /// То же самое стремление, даже если цель уточнилась.
    pub fn same_kind(self, other: Goal) -> bool {
        match (self, other) {
            (Goal::Explore(a, _), Goal::Explore(b, _)) => a == b,
            (Goal::Probe(a, b, _), Goal::Probe(c, d, _)) => (a, b) == (c, d),
            (Goal::Burn(_), Goal::Burn(_)) => true,
            (Goal::Steep(a, _), Goal::Steep(b, _)) => a == b,
            (Goal::Soak(_), Goal::Soak(_)) | (Goal::Hoard(_), Goal::Hoard(_)) => true,
            (Goal::Sniff(_), Goal::Sniff(_)) | (Goal::Rub(_), Goal::Rub(_)) => true,
            (Goal::Furnish(a, _), Goal::Furnish(b, _)) => a == b,
            (Goal::Talk(..), Goal::Talk(..)) => true,
            (Goal::Drink(_), Goal::Drink(_)) | (Goal::Boil(_), Goal::Boil(_)) | (Goal::Wash(_), Goal::Wash(_)) => true,
            (Goal::Bury(a, _), Goal::Bury(b, _)) => a == b,
            (Goal::Cure(a, x, _), Goal::Cure(b, y, _)) => a == b && x == y,
            (Goal::Nurse(a, x), Goal::Nurse(b, y)) => a == b && x.same_kind(y),
            (Goal::Pastime(_), Goal::Pastime(_)) => true,
            (Goal::Join(_), Goal::Join(_)) | (Goal::Encore(_), Goal::Encore(_)) | (Goal::Chant(_), Goal::Chant(_)) => {
                true
            }
            (Goal::Lull(_), Goal::Lull(_)) | (Goal::Recall(_), Goal::Recall(_)) => true,
            (Goal::Tale(_), Goal::Tale(_)) => true,
            (Goal::Coax(_), Goal::Coax(_)) | (Goal::Shoo(_), Goal::Shoo(_)) => true,
            (Goal::Read(_), Goal::Read(_)) | (Goal::Inscribe(_), Goal::Inscribe(_)) => true,
            (Goal::Fight(_), Goal::Fight(_)) | (Goal::Catch(_), Goal::Catch(_)) => true,
            (Goal::Rally(_), Goal::Rally(_)) => true,
            (Goal::Lay(_), Goal::Lay(_)) | (Goal::Sow(_), Goal::Sow(_)) => true,
            (Goal::Watch(_), Goal::Watch(_)) => true,
            (Goal::Drive(_), Goal::Drive(_)) => true,
            _ => self == other,
        }
    }

    /// Можно ли ненадолго отвлечь человека разговором.
    pub(crate) fn leisurely(self) -> bool {
        matches!(
            self,
            Goal::Idle
                | Goal::Pastime(_)
                | Goal::Talk(..)
                | Goal::Cook
                | Goal::Boil(_)
                | Goal::Dress(_)
                | Goal::Warm
                | Goal::Furnish(..)
                | Goal::Inscribe(_)
                | Goal::Read(_)
                | Goal::Gathering
                | Goal::Gather(..)
                | Goal::Probe(..)
                | Goal::Fell(_)
                | Goal::Twist
                | Goal::Bind
                | Goal::Whittle
                | Goal::Stretch
                | Goal::Mould
                | Goal::Lay(_)
                | Goal::Sow(_)
                | Goal::Till(_)
                | Goal::Fence(_)
                | Goal::Line
                | Goal::Raise(_)
                | Goal::Char(_)
                | Goal::Dry
                | Goal::TakeDown(_)
                | Goal::Soak(_)
                | Goal::Unsoak
                | Goal::Steep(..)
                | Goal::Bend
                | Goal::Hoard(_)
                | Goal::Paint(_)
                | Goal::Unhoard(_)
                | Goal::PutBy(_)
                | Goal::Hang(_)
                | Goal::Sink(_)
                | Goal::Stow(_)
                | Goal::Cover
                | Goal::Smother
                | Goal::Cast(_)
                | Goal::Rig(_)
                | Goal::Bestow(_)
                | Goal::Dump(_)
                | Goal::Ferment
                | Goal::Broach(_)
                | Goal::Quaff
                | Goal::Drum
                | Goal::Join(_)
                | Goal::Alone
                | Goal::Encore(_)
                | Goal::Chant(_)
                | Goal::Lull(_)
                | Goal::Recall(_)
                | Goal::Tale(_)
                | Goal::Press
                | Goal::Lamp
                | Goal::Forge
                | Goal::Stoke
                | Goal::Haft
                | Goal::Refit(..)
                | Goal::Span(..)
                | Goal::Watch(_)
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Goal::Idle => "отдохнуть у огня",
            Goal::Eat => "утолить голод",
            Goal::Sleep => "выспаться",
            Goal::Cook => "приготовить еду",
            Goal::Warm => "согреться",
            Goal::Drink(_) | Goal::Sip => "напиться",
            Goal::Boil(_) => "вскипятить воды",
            Goal::Wash(_) => "промыть рану",
            Goal::Dress(_) => "приодеться",
            Goal::Air(_) => "просушить одежду",
            Goal::Talk(..) => "побыть с кем-то",
            Goal::Pastime(_) => "развеяться",
            Goal::Gathering => "посидеть со всеми",
            Goal::Return => "вернуться к костру",
            Goal::Gather(Item::Wood(Cut::Stick), _) => "набрать палок",
            Goal::Gather(Item::Wood(Cut::Log), _) => "унести бревно",
            Goal::Gather(Item::Wood(Cut::Bark), _) => "снять кору",
            Goal::Gather(Item::Wood(_), _) => "наколоть поленьев",
            Goal::Fell(_) => "повалить ствол",
            Goal::Twist => "скрутить верёвку",
            Goal::Bind => "связать палку и скол",
            Goal::Whittle => "выстрогать клин",
            Goal::Stretch => "натянуть мех на горшок",
            Goal::Mould => "слепить горшок",
            Goal::Lay(_) => "замостить землю",
            Goal::Sow(_) => "посадить плод",
            Goal::Till(_) => "взрыхлить землю",
            Goal::Fence(_) => "поставить плетень",
            Goal::Rout(_) => "прогнать зверя",
            Goal::Bait(_) => "прикормить зверя в стороне",
            Goal::Scratch(_) => "почесать зверю бок",
            Goal::Line => "обложить костёр",
            Goal::Raise(_) => "сложить печь",
            Goal::Char(_) => "жечь дрова под землёй",
            Goal::Dry => "засушить плоды",
            Goal::TakeDown(_) => "снять сушёное",
            Goal::Soak(_) => "замочить плоды",
            Goal::Unsoak => "вынуть замоченное",
            Goal::Steep(crate::Stuff::Fiber, _) => "размочить траву",
            Goal::Steep(crate::Stuff::Bark, _) => "размочить кору",
            Goal::Bend => "согнуть короб",
            Goal::Paint(_) => "расписать узором",
            Goal::Hoard(_) => "закопать вещь",
            Goal::Unhoard(_) => "раскопать закопанное",
            Goal::Dump(_) => "вынести гнилое",
            Goal::Ferment => "поставить плоды бродить",
            Goal::Broach(_) => "открыть пенное",
            Goal::Quaff => "выпить пенного",
            Goal::Drum => "постучать",
            Goal::Join(_) => "подыграть",
            Goal::Alone => "побыть одному",
            Goal::Encore(_) => "попросить сыграть",
            Goal::Chant(_) => "подпевать",
            Goal::Lull(_) => "убаюкать",
            Goal::Recall(_) => "спеть о павшем",
            Goal::Tale(_) => "рассказ у огня",
            Goal::Press => "выдавить масло",
            Goal::Lamp => "сделать лампу",
            Goal::Forge => "испытать руду огнём",
            Goal::Stoke => "подбросить горючей руды",
            Goal::Haft => "насадить тесло",
            Goal::Refit(_, _, Make::Plank) => "перебрать в доски",
            Goal::Refit(..) => "связать кровать",
            Goal::Span(_, crate::bridge::Deck::Plank) => "настелить мост из досок",
            Goal::Span(..) => "связать мост из бамбука",
            Goal::Hoist(_) => "поднять мост на ночь",
            Goal::Shift(_) => "спать подальше от шума",
            Goal::Gather(Item::Cane, _) => "нарезать бамбука",
            Goal::Harden => "обжечь горшок",
            Goal::Gather(Item::Cube(Matter::Clay), _) => "накопать глины",
            Goal::Gather(Item::Cube(_), _) => "накопать земли",
            Goal::Gather(Item::Fiber, _) => "нарвать травы",
            Goal::Gather(Item::Pelt, _) => "подобрать мех",
            Goal::Gather(..) => "собрать плоды",
            Goal::Probe(Tool::Stick, ..) => "пустить в дело палку",
            Goal::Probe(Tool::Stone, ..) => "пустить в дело камень",
            Goal::Probe(Tool::Flake, ..) => "пустить в дело скол",
            Goal::Probe(Tool::Axe, ..) => "испытать топор",
            Goal::Probe(Tool::Adze, ..) => "испытать тесло",
            Goal::Probe(Tool::Wedge, ..) => "испытать клин",
            Goal::Probe(_, Thing::Fiber, _) => "скрутить волокно",
            Goal::Probe(_, Thing::Cane, _) => "связать бамбук",
            Goal::Probe(_, Thing::Bamboo, _) => "потрогать бамбук",
            Goal::Probe(_, Thing::Tree, _) => "потрогать дерево",
            Goal::Probe(_, Thing::Trunk, _) => "потрогать ствол",
            Goal::Probe(_, Thing::Log | Thing::Billet, _) => "потрогать бревно",
            Goal::Probe(_, Thing::Grass, _) => "потрогать траву",
            Goal::Probe(_, Thing::Rock, _) => "потрогать скалу",
            Goal::Probe(_, Thing::Water, _) => "потрогать воду",
            Goal::Probe(_, Thing::Clay, _) => "помять глину",
            Goal::Probe(_, Thing::Turf, _) => "поковырять землю",
            Goal::Probe(_, Thing::Vein, _) => "расковырять жилу",
            Goal::Sniff(_) => "понюхать незнакомое",
            Goal::Rub(_) => "растереть в пальцах",
            Goal::Burn(_) => "узнать, горит ли это",
            Goal::Beckon(_) => "позвать на подмогу",
            Goal::Rally(_) => "позвать на охоту",
            Goal::Back(_) => "посветить на охоте",
            Goal::Escort(_) => "посветить",
            Goal::Explore(Quest::Wood, _) => "найти лес во тьме",
            Goal::Explore(..) => "найти еду во тьме",
            Goal::Kindle(_) => "развести огонь здесь",
            Goal::Move(Hex::ORIGIN) => "вернуться к старому костру",
            Goal::Move(_) => "перебраться ко второму костру",
            Goal::Visit(_) => "пойти мириться к другому костру",
            Goal::Heed(_) => "пойти на зов",
            Goal::Plead(_) => "просить духа",
            Goal::Complain(_) => "спросить, чем лечиться",
            Goal::PutBy(_) => "собрать травы впрок",
            Goal::Hang(_) => "засушить траву",
            Goal::Sink(_) => "вырыть прохладную яму",
            Goal::Stow(_) => "сложить плоды в яму",
            Goal::Cover => "накрыть горшок",
            Goal::Smother => "напустить дыма",
            Goal::Cast(true) => "отлить бубенец",
            Goal::Cast(false) => "отлить подвеску",
            Goal::Rig(_) => "повесить бубенец",
            Goal::Bestow(_) => "подарить подвеску",
            Goal::Dedicate(_) => "отдать подвеску духу",
            Goal::Show(..) => "показать, чем лечить",
            Goal::Consult(_) => "спросить, чего хочет дух",
            Goal::Offer(..) => "оставить дар духу",
            Goal::Tend(_) => "накормить костёр",
            Goal::Refuel(_) => "заправить лампу",
            Goal::Build(_) => "поставить свет",
            Goal::Furnish(Piece::Bed, _) => "обзавестись постелью",
            Goal::Furnish(Piece::Table, _) => "сделать общий стол",
            Goal::Furnish(Piece::Bench, _) => "сделать себе лавку",
            Goal::Fight(_) => "прогнать тень",
            Goal::Catch(_) => "поймать тень",
            Goal::Haul(_) => "вытащить тень на свет",
            Goal::Struggle => "вырваться",
            Goal::Fan => "раздуть огонь",
            Goal::Help(_) => "прийти на помощь",
            Goal::Retrieve(_) => "вынести тело на свет",
            Goal::Track(_) => "пойти по следу",
            Goal::Glean(_) => "взять светящийся кусок",
            Goal::Unmount(_) => "снять лампу с брошенной земли",
            Goal::Shout => "позвать на помощь",
            Goal::Watch(_) => "стеречь кромку",
            Goal::Drive(_) => "отогнать тень от света",
            Goal::Rouse(_) => "не отдать тьме",
            Goal::Relieve(_) => "сдать дозор",
            Goal::Stray(Spell::Dream) => "дойти до солнца",
            Goal::Stray(Spell::Voice(_)) => "идти на голос",
            Goal::Bury(..) => "проводить в память",
            Goal::Mourn(_) => "вспомнить",
            Goal::Inscribe(_) => "записать, что знает",
            Goal::Read(_) => "прочесть доску",
            Goal::Quarrel(_) => "высказать обиду",
            Goal::Amend(_) => "помириться",
            Goal::Mediate(..) => "помирить других",
            Goal::Comfort(_) => "побыть рядом",
            Goal::Feed(_) => "накормить",
            Goal::Cure(_, _, Remedy::Chant) => "отпеть болезнь",
            Goal::Cure(..) => "полечить травой",
            Goal::Nurse(_, Aid::Drink(_)) => "напоить больного",
            Goal::Nurse(_, Aid::Wash(_)) => "промыть чужую рану",
            Goal::Nurse(_, Aid::Sit) => "посидеть с больным",
            Goal::Treat(_) => "угостить",
            Goal::Coax(_) => "подкормить зверька",
            Goal::Shoo(_) => "прогнать зверька",
            Goal::Yield(_) => "отойти от зверя",
            Goal::Break(kind) => kind.label(),
            Goal::Flee => "бежать к свету",
        }
    }
}

/// Дело, идущее заодно с планом, пока для него свободны слоты тела.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub goal: Goal,
    pub action: Action,
    pub work: u32,
}

#[derive(Clone, Debug)]
pub struct Settler {
    pub id: u32,
    pub name: &'static str,
    /// Из этого числа отрисовка выводит лицо и волосы.
    pub face: u64,
    pub traits: [Trait; 2],
    pub pos: Hex,
    /// У какого костра живёт.
    pub hearth: Hex,
    pub(crate) moved_at: u64,
    /// От кого ушёл жить к другому костру.
    pub left: Option<u32>,
    /// Пришёл мириться и живёт здесь гостем: до какого тика ждёт разговора.
    pub(crate) guest: Option<u64>,
    /// Что думает о духе, от -1 до 1; `None` — ничего о нём не слышал.
    pub esteem: Option<f32>,
    /// Зов, на который пошёл.
    pub summons: Option<crate::summons::Summons>,
    /// Куда звали во сне: проснувшись, об этом вспомнят.
    pub(crate) dreamt: Option<Hex>,
    /// Насколько дух надоел: сколько раз звал за последнее время.
    pub(crate) pestered: f32,
    /// Исполнил знак духа и ждёт, чем это обернётся.
    pub(crate) watching: Option<crate::wish::Watching>,
    /// Насколько понимает духа: сколько дел с ним имел сам и сколько раз верно толковал.
    pub(crate) insight: f32,
    /// У кого спрашивает, чего хочет дух.
    pub seer: Option<u32>,
    /// К кому ходит лечиться, сколько у него самого удачных лечений и ходят ли лечиться к нему.
    pub healer: Option<u32>,
    pub(crate) fame: f32,
    pub heals: bool,
    /// Спрашивают ли у него самого.
    pub revered: bool,
    /// О чём хочет спросить.
    pub(crate) riddle: Option<crate::seer::Riddle>,
    /// Какими обрядами просит духа и насколько в них верит, 0..1.
    pub(crate) devotions: Vec<(crate::custom::Way, f32)>,
    /// Когда последний раз делал каждое из общих занятий у огня и сколько раз.
    pub(crate) doings: [(u64, u32); crate::custom::Way::ALL.len()],
    /// Просил духа и ждёт, помогло ли.
    pub(crate) vow: Option<crate::rite::Vow>,
    /// С кем и сколько спорил о духе.
    pub(crate) disputes: Vec<crate::creed::Dispute>,
    /// Ушёл к другому огню из-за веры, а не из-за обиды.
    pub schism: bool,
    /// За что надо задобрить или поблагодарить духа.
    pub owes: Option<crate::summons::Debt>,
    /// Нужды: 0 — всё хорошо, 100 — предел.
    pub hunger: f32,
    pub fatigue: f32,
    pub loneliness: f32,
    pub boredom: f32,
    /// Насколько человек втянулся в каждое занятие, 0..1.
    pub(crate) practice: [f32; Pursuit::COUNT],
    pub favourite: Option<Pursuit>,
    /// Когда в голову придёт новая затея.
    pub(crate) idea_at: u64,
    pub chill: f32,
    /// Насколько промок, 0..=100. Мокрому холоднее, а у огня сохнут.
    pub wet: f32,
    /// Простуда: 0 — здоров, 100 — совсем плохо.
    pub cold: f32,
    /// Сколько тиков болеет и сколько из них в тепле и покое.
    pub(crate) cold_ticks: u32,
    pub(crate) cold_rest: u32,
    /// Сколько намёрз с тех пор, как отпустило.
    pub(crate) chill_dose: f32,
    /// Что видел, но ещё не понял: сколько раз. Чем чаще, тем вернее догадка.
    pub(crate) seen: Vec<(crate::odds::Glimpse, u32)>,
    /// Самая крупная тень и больше всего теней разом, что видел, и сколько тогда было брошено земли
    /// и поглощено людей.
    pub(crate) dark_seen: Option<(f32, usize, f32, u32)>,
    /// Какой густой помнит черноту у кромки и сколько тогда было брошено земли и поглощено людей.
    pub(crate) edge_seen: Option<(f32, f32, u32)>,
    /// Болен и притом голоден или замёрз: тает на глазах.
    pub sapped: Option<crate::Sap>,
    /// Живот: 0 — здоров, 100 — совсем плохо.
    pub gut: f32,
    /// Сколько накопилось от гнилого и от стоячей воды, пока не отпустило.
    pub(crate) rot_dose: f32,
    pub(crate) pool_dose: f32,
    /// Рана на руке и сколько шрамов осталось от прежних.
    pub wound: Option<crate::wound::Wound>,
    pub scars: u8,
    /// Кольцо на руке: 0 — чисто, 100 — совсем плохо. И сколько накопилось от плешивого зверя, пока не смыло.
    pub ring: f32,
    pub(crate) ring_dose: f32,
    /// Как о нём заботятся, пока он болен.
    pub care: crate::care::Care,
    /// Чем лечится и во что верит.
    pub physic: crate::herb::Physic,
    /// Растёт понемногу у всех, быстрее от сушёного, похмелья и больного живота.
    pub thirst: f32,
    pub health: f32,
    pub fear: u32,
    pub moodlets: Vec<Moodlet>,
    pub garments: Vec<Garment>,
    /// Сколько тиков ещё горит огонь в руке, факел или лампа; 0 — огня нет.
    pub torch: u32,
    /// Лампа при себе и на сколько тиков в ней масла, пока она не горит. Горящая лежит в руке, и счёт ведёт `torch`.
    pub lamp: Option<u32>,
    /// Сколько ещё прогорит погашенный тенью факел, если его раздуть, и до какого тика он тлеет.
    pub smoulder: Option<(u32, u64)>,
    /// Когда зажёг лампу, которую несёт.
    pub(crate) lamp_since: u64,
    /// Сколько ещё светит гнилушка на груди; 0 — нет её.
    pub foxfire: u32,
    pub carry: Option<(Item, u32)>,
    /// Что человек знает сам и что ему рассказали.
    pub lore: Vec<Belief>,
    pub truths: Vec<(Truth, Source)>,
    pub embers: Vec<Ember>,
    /// И о рудах.
    pub assays: Vec<Assay>,
    /// Какие знаки на резных досках уже прочитаны.
    pub(crate) read: Vec<u32>,
    /// С каких пор носит в голове то, что хотел бы вырезать на доске.
    pub(crate) unsaid: Option<u64>,
    /// Каких пород дрова в руках.
    pub(crate) logs: Logs,
    /// Каких сортов почва в руках.
    pub(crate) cubes: Pile,
    /// Что заткнуто за пояс.
    pub has_stick: bool,
    /// Палка за поясом уже горела: на сколько тиков её ещё хватит. Ноль — целая.
    pub stub: u32,
    pub has_stone: bool,
    pub has_flake: bool,
    pub has_rope: bool,
    /// До какого тика верёвка за поясом ещё мокрая.
    pub(crate) rope_wet: u64,
    /// Короб из коры за спиной.
    pub basket: Option<crate::Basket>,
    pub has_axe: bool,
    pub has_wedge: bool,
    /// Сколько тиков ещё сидит на земле: сбили с ног.
    pub floored: u32,
    /// Когда на глазах испугался зверёк и что он при этом человеке ел.
    pub(crate) beast_alarm: Option<u64>,
    pub(crate) beast_fare: Vec<crate::Kind>,
    /// Чего он из этих рук не взял, когда его последний раз кормили и когда он на глазах стащил еду.
    pub(crate) beast_shuns: Vec<crate::Kind>,
    pub(crate) coaxed_at: Option<u64>,
    pub(crate) robbed_at: Option<u64>,
    /// Ел ли он с этой руки и что к нему нажито: от -1, вор, до 1, друг.
    pub(crate) beast_friend: bool,
    pub(crate) beast_bias: f32,
    /// Что нажито к роюну, даёт ли он себя чесать, когда его кормили и чесали в последний раз.
    pub(crate) rooter_bias: f32,
    pub(crate) rooter_friend: bool,
    pub(crate) baited_at: Option<u64>,
    pub(crate) scratched_at: Option<u64>,
    /// Кусок руды, лезвие и тесло. По ним видно, из чего они.
    pub ore: Option<Ore>,
    pub blade: Option<Ore>,
    pub adze: Option<Ore>,
    /// Подвеска на шее и отливка, которой ещё не нашли места.
    pub charm: Option<crate::Charm>,
    pub casting: Option<crate::Casting>,
    /// Износ, 0..1. Новый ещё надо суметь сделать.
    pub axe_wear: f32,
    pub wedge_wear: f32,
    pub adze_wear: f32,
    /// Секреты ремёсел, которые человек помнит.
    pub knacks: Vec<Knack>,
    /// Кого считает умельцем и когда о каком ремесле в последний раз расспрашивал.
    pub trusts: Vec<Trust>,
    pub(crate) asked: Vec<(Craft, u64)>,
    pub goal: Goal,
    /// Оставшиеся действия; первое выполняется сейчас.
    pub plan: VecDeque<Action>,
    /// Сколько тиков вложено в текущее действие.
    pub work: u32,
    pub side: Option<Side>,
    /// Реплика и тик, до которого она висит над головой.
    pub speech: Option<(&'static str, u64)>,
    /// Кого слушает и до какого тика.
    pub listening: Option<(u32, u64)>,
    /// Когда в последний раз звал на помощь.
    pub called_at: Option<u64>,
    /// Погоня за тенью, из которой ещё не вернулся на свет.
    pub(crate) chase: Option<crate::hunt::Chase>,
    /// Когда уговор охотиться вдвоём был ещё в силе.
    pub(crate) accord: Option<u64>,
    /// Что было на охоте или в хватке и о чём рассказывает сейчас.
    pub(crate) tales: Vec<crate::tale::Tale>,
    pub(crate) telling: Option<crate::tale::Outcome>,
    /// Уже посидел вечером со всеми и с тех пор не спал.
    pub(crate) mellow: bool,
    /// Чары и место, куда они ведут.
    pub spell: Option<(Spell, Hex)>,
    /// Сколько снов увидено у этого костра.
    pub sleeps: u32,
    /// Разбудили посреди сна: надо досыпать.
    pub drowsy: bool,
    /// Накопленное напряжение: на сотне человек не выдерживает.
    pub strain: f32,
    /// Срыв и тик, в который он кончится.
    pub outburst: Option<(Outburst, u64)>,
    /// Сколько хмеля в голове, сколько его было за эту посиделку и когда пил в последний раз.
    pub tipsy: f32,
    pub(crate) revelry: f32,
    pub(crate) drank_at: Option<u64>,
    /// Свой ритм, приевшиеся ритмы и когда в последний раз стучал.
    pub tune: Option<Tune>,
    pub(crate) worn: Vec<(Rhythm, f32)>,
    pub(crate) drummed_at: Option<u64>,
    /// Свой напев и когда в последний раз пел под стук.
    pub song: Option<Song>,
    /// Чужие песни, которые помнит, и та, которую подхватывает у огня.
    pub(crate) refrains: Vec<crate::recall::Refrain>,
    pub(crate) learning: Option<crate::recall::Refrain>,
    /// Поёт у огня вполголоса: рядом спят или страшно приманить тень.
    pub(crate) undertone: bool,
    pub(crate) sang_at: Option<u64>,
    /// Сколько тиков напевает без стука, и кто пел колыбельную уснувшему.
    pub(crate) hum: u32,
    pub(crate) lulled_by: Option<u32>,
    /// Как судит, остыла ли угольная куча, и ожидание у неё.
    pub reckoning: Reckoning,
    pub(crate) watch: Option<Watch>,
    /// Во что верит без проверки, и пел ли, начав сажать.
    pub omens: Vec<crate::omen::Omen>,
    pub(crate) sowing_sung: bool,
    /// Когда в последний раз хотелось есть, а было нечего.
    pub(crate) lean_at: Option<u64>,
    /// Что видел за тенями при шуме и в тишине.
    pub(crate) heed: crate::hark::Heed,
    /// Слышал ли, как гудит горшок.
    pub(crate) tapped: bool,
    /// Любовь к музыке, 0..1, и тоска по ней, 0..100.
    pub ardour: f32,
    pub hush: f32,
    /// Кто попросил сыграть и до каких пор просьба в силе.
    pub(crate) encore: Option<(u32, u64)>,
    /// Что помогает, когда тяжело, по своему опыту, и сколько тиков это пробовал.
    pub solace: [Option<f32>; 5],
    pub(crate) trials: [u32; 5],
    /// Что по какому поводу привык делать вместе со всеми.
    pub(crate) habits: Vec<crate::custom::Habit>,
    pub grudges: Vec<Grudge>,
    /// Что известно о чужих вкусах.
    pub palates: Vec<Palate>,
    /// Что сейчас написано на лице о еде.
    pub relish: Option<Relish>,
    /// Что учуял и нащупал в плодах.
    pub(crate) senses: Vec<crate::Sense>,
    /// Чем испачканы пальцы и до какого тика.
    pub stain: Option<(crate::Stain, u64)>,
    /// До какого тика пальцы в жиру: от плода, который ели, мяли или давили.
    pub grease: Option<u64>,
    /// Краска на лице и узор двора, каким его помнит.
    pub paint: Option<crate::Paint>,
    pub motif: Option<crate::Motif>,
    /// Когда в последний раз ел.
    pub(crate) ate_at: Option<u64>,
    /// Когда в последний раз угощали.
    pub(crate) treated_at: Option<u64>,
    /// Чего и ради кого обещано больше не делать.
    pub(crate) promises: Vec<(u32, Deed)>,
    /// О чём договорились все вместе.
    pub(crate) pacts: Vec<crate::pact::Pact>,
    pub(crate) comforted_at: Option<u64>,
    /// Когда в последний раз был у столбика с именем.
    pub(crate) visited_at: Option<u64>,
    /// Когда в последний раз заступал в дозор.
    pub(crate) watched_at: u64,
    /// Последнее взвешивание целей, от лучшей к худшей.
    pub options: Vec<(Goal, f32)>,
    pub(crate) path: Vec<Hex>,
    /// Цели, к которым не нашлось дороги, и до какого тика о них не думать.
    pub(crate) given_up: Vec<(Goal, u64)>,
}

impl Settler {
    pub(crate) fn new(seed: u64, id: u32, pos: Hex) -> Self {
        let roll = |salt| noise::hash01(seed ^ 13, id as i64, salt, 0);
        let face = noise::hash(seed ^ 23, id as i64, 0, 0);
        let offset = (noise::hash(seed, 17, 0, 0) % NAMES.len() as u64) as usize;
        let garment = |kind, salt| Garment {
            kind,
            dye: (noise::hash(seed ^ 29, id as i64, salt, 0) % 251) as u8,
            state: 0.5 + 0.4 * roll(salt + 10),
            memory: None,
            wet: 0.0,
            paint: None,
        };
        let extra = [Wear::Scarf, Wear::Boots, Wear::Hat][(face / 64 % 3) as usize];
        Self {
            id,
            name: NAMES[(offset + id as usize) % NAMES.len()],
            face,
            // Подряд идущие люди получают разные характеры.
            traits: Trait::pair((offset + id as usize) as u64),
            pos,
            hearth: Hex::ORIGIN,
            moved_at: 0,
            left: None,
            guest: None,
            esteem: None,
            summons: None,
            dreamt: None,
            pestered: 0.0,
            watching: None,
            insight: 0.0,
            seer: None,
            healer: None,
            fame: 0.0,
            heals: false,
            revered: false,
            riddle: None,
            devotions: Vec::new(),
            doings: Default::default(),
            vow: None,
            disputes: Vec::new(),
            schism: false,
            owes: None,
            hunger: 10.0 + 30.0 * roll(0),
            fatigue: 40.0 * roll(1),
            loneliness: 30.0 + 30.0 * roll(2),
            boredom: 40.0 * roll(3),
            practice: [0.0; Pursuit::COUNT],
            favourite: None,
            idea_at: 0,
            chill: 0.0,
            wet: 0.0,
            cold: 0.0,
            cold_ticks: 0,
            cold_rest: 0,
            chill_dose: 0.0,
            seen: Vec::new(),
            dark_seen: None,
            edge_seen: None,
            sapped: None,
            gut: 0.0,
            ring: 0.0,
            ring_dose: 0.0,
            rot_dose: 0.0,
            pool_dose: 0.0,
            wound: None,
            scars: 0,
            care: Default::default(),
            physic: Default::default(),
            thirst: 0.0,
            health: 100.0,
            fear: 0,
            moodlets: Vec::new(),
            garments: vec![garment(Wear::Shirt, 1), garment(extra, 2)],
            torch: 0,
            lamp_since: 0,
            foxfire: 0,
            lamp: None,
            smoulder: None,
            carry: None,
            lore: Vec::new(),
            truths: Truth::INBORN.map(|t| (t, Source::Before)).to_vec(),
            embers: Vec::new(),
            assays: Vec::new(),
            read: Vec::new(),
            unsaid: None,
            logs: Logs::default(),
            cubes: Pile::default(),
            has_stick: false,
            stub: 0,
            has_stone: false,
            has_flake: false,
            has_rope: false,
            rope_wet: 0,
            basket: None,
            has_axe: false,
            has_wedge: false,
            floored: 0,
            beast_alarm: None,
            beast_fare: Vec::new(),
            beast_shuns: Vec::new(),
            coaxed_at: None,
            robbed_at: None,
            beast_friend: false,
            beast_bias: 0.0,
            rooter_bias: 0.0,
            rooter_friend: false,
            baited_at: None,
            scratched_at: None,
            ore: None,
            blade: None,
            charm: None,
            casting: None,
            adze: None,
            axe_wear: 0.0,
            wedge_wear: 0.0,
            adze_wear: 0.0,
            knacks: Vec::new(),
            trusts: Vec::new(),
            asked: Vec::new(),
            goal: Goal::Idle,
            plan: VecDeque::new(),
            work: 0,
            side: None,
            speech: None,
            listening: None,
            called_at: None,
            chase: None,
            accord: None,
            tales: Vec::new(),
            telling: None,
            mellow: false,
            spell: None,
            sleeps: 0,
            drowsy: false,
            strain: 10.0 + 10.0 * roll(4),
            outburst: None,
            tipsy: 0.0,
            revelry: 0.0,
            drank_at: None,
            tune: None,
            worn: Vec::new(),
            drummed_at: None,
            song: None,
            refrains: Vec::new(),
            learning: None,
            undertone: false,
            sang_at: None,
            hum: 0,
            lulled_by: None,
            reckoning: Reckoning::default(),
            watch: None,
            omens: Vec::new(),
            sowing_sung: false,
            lean_at: None,
            heed: Default::default(),
            tapped: false,
            ardour: 0.0,
            hush: 0.0,
            encore: None,
            solace: [None; 5],
            habits: Vec::new(),
            trials: [0; 5],
            grudges: Vec::new(),
            palates: Vec::new(),
            relish: None,
            senses: Vec::new(),
            stain: None,
            grease: None,
            paint: None,
            motif: None,
            ate_at: None,
            treated_at: None,
            promises: Vec::new(),
            pacts: Vec::new(),
            comforted_at: None,
            visited_at: None,
            watched_at: 0,
            options: Vec::new(),
            path: Vec::new(),
            given_up: Vec::new(),
        }
    }

    pub fn carried(&self, item: Item) -> u32 {
        self.carry.filter(|c| c.0 == item).map_or(0, |c| c.1)
    }

    /// Далеко ли светит огонь в руке. Лампа горит ровно, но тусклее палки.
    pub fn glow(&self) -> u32 {
        match self.lamp {
            _ if self.torch == 0 => 0,
            Some(_) => LAMP_RADIUS,
            None => TORCH_RADIUS,
        }
    }

    /// Убрать огонь из руки: палку за пояс, а лампу на пояс вместе с маслом.
    pub(crate) fn put_out(&mut self) {
        let left = std::mem::take(&mut self.torch);
        match &mut self.lamp {
            Some(oil) => *oil += left,
            None => self.tuck(left),
        }
    }

    /// Заткнуть недогоревшую палку за пояс. Если там уже есть палка получше, эту бросают.
    fn tuck(&mut self, left: u32) {
        let worse = !self.has_stick || (1..left).contains(&self.stub);
        if left > 0 && worse {
            (self.has_stick, self.stub) = (true, left.min(TORCH_TICKS - 1));
        }
    }

    /// Вынуть палку из-за пояса: на сколько тиков её хватит.
    pub(crate) fn draw_stick(&mut self) -> Option<u32> {
        let left = std::mem::take(&mut self.stub);
        std::mem::take(&mut self.has_stick).then_some(if left > 0 { left } else { TORCH_TICKS })
    }

    /// Факел занимает руку, и лампа тоже.
    pub fn free_hands(&self) -> u32 {
        if self.torch > 0 { 1 } else { 2 }
    }

    /// Сколько ещё таких предметов поместится в руках.
    pub fn room(&self, item: Item) -> u32 {
        match self.carry {
            Some((held, n)) if held == item => self.load(item).saturating_sub(n),
            Some(_) => 0,
            None => self.load(item),
        }
    }

    /// Перевязанная верёвкой охапка больше: ничего не рассыпается. А плодов больше входит в короб.
    fn load(&self, item: Item) -> u32 {
        let n = item.fits(self.free_hands());
        let tied = self.has_rope && matches!(item, Item::Wood(Cut::Stick | Cut::Billet) | Item::Fiber | Item::Cane);
        match self.basket {
            Some(b) if matches!(item, Item::Fruit(_)) => (n as f32 * b.holds).round() as u32,
            _ if tied => n * 3 / 2,
            _ => n,
        }
    }

    /// Есть ли это при себе.
    pub fn wields(&self, tool: Tool) -> bool {
        match tool {
            Tool::Hand => true,
            Tool::Stick => self.has_stick,
            Tool::Stone => self.has_stone,
            Tool::Flake => self.has_flake,
            Tool::Axe => self.has_axe,
            Tool::Adze => self.adze.is_some(),
            Tool::Wedge => self.has_wedge,
        }
    }

    pub fn is(&self, t: Trait) -> bool {
        self.traits.contains(&t)
    }

    pub fn wears(&self, kind: Wear) -> Option<&Garment> {
        self.garments.iter().find(|g| g.kind == kind)
    }

    /// Настроение, 0..100: нужды давят, события прибавляют и отнимают.
    pub fn mood(&self) -> f32 {
        let nature = self.is(Trait::Cheerful) as i32 as f32 * 10.0 - self.is(Trait::Grumpy) as i32 as f32 * 7.0;
        let weigh = |need: f32| (need - 60.0).max(0.0) * 0.4;
        let burden = weigh(self.hunger)
            + weigh(self.fatigue)
            + weigh(self.loneliness)
            + weigh(self.boredom)
            + weigh(self.chill)
            + (self.thirst - 20.0).max(0.0) * 0.15
            + (100.0 - self.health) * 0.15;
        let sum = |sign: f32| self.moodlets.iter().map(|m| (m.value * sign).max(0.0)).sum::<f32>();
        // Десятая радость за день греет слабее первой, а беды — нет.
        let (joys, woes) = (sum(1.0), sum(-1.0));
        (58.0 + nature - burden + joys / (1.0 + joys / 45.0) - woes).clamp(0.0, 100.0)
    }

    /// Готовность рисковать, около 1.
    /// Сила: у каждого своя, в среднем 1. Видна по ширине плеч.
    pub fn might(&self) -> f32 {
        (1.0 + 0.2 * noise::normal(self.face ^ 331, 0, 0, 0)).clamp(0.6, 1.5)
    }

    pub fn courage(&self) -> f32 {
        let nature = if self.is(Trait::Brave) {
            1.3
        } else if self.is(Trait::Careful) {
            0.7
        } else {
            1.0
        };
        nature * (0.75 + self.mood() / 240.0)
    }

    pub(crate) fn feel(&mut self, (label, value): (&'static str, f32), until: u64) {
        // Повтор освежает впечатление, а не удваивает его.
        self.moodlets.retain(|m| m.label != label);
        self.moodlets.push(Moodlet { label, value, until });
    }

    /// Что сейчас делает эта часть тела.
    pub fn doing(&self, slot: Slots) -> Option<Action> {
        let main = self.plan.front().copied();
        main.filter(|a| a.slots().overlaps(slot))
            .or_else(|| self.active_side().map(|s| s.action).filter(|a| a.slots().overlaps(slot)))
    }

    /// Побочное дело, если план сейчас не занял его слоты.
    pub(crate) fn active_side(&self) -> Option<Side> {
        let busy = self.plan.front().map(|a| a.slots());
        self.side.filter(|s| !busy.is_some_and(|b| b.overlaps(s.action.slots())))
    }

    pub fn asleep(&self) -> bool {
        self.plan.front() == Some(&Action::Sleep) && self.work > 0
    }
}

pub(crate) const NAMES: [&str; 60] = [
    "Мира",
    "Тихон",
    "Веста",
    "Лука",
    "Ярина",
    "Остап",
    "Злата",
    "Марк",
    "Дара",
    "Прохор",
    "Ника",
    "Гордей",
    "Лада",
    "Савва",
    "Ива",
    "Демьян",
    "Рада",
    "Фома",
    "Ася",
    "Клим",
    "Зоя",
    "Матвей",
    "Улита",
    "Егор",
    "Агата",
    "Назар",
    "Майя",
    "Лев",
    "Аглая",
    "Архип",
    "Тася",
    "Богдан",
    "Весна",
    "Глеб",
    "Рута",
    "Захар",
    "Мила",
    "Игнат",
    "Нонна",
    "Кузьма",
    "Олеся",
    "Мирон",
    "Инга",
    "Нестор",
    "Есения",
    "Потап",
    "Фаина",
    "Родион",
    "Устинья",
    "Степан",
    "Варя",
    "Тимур",
    "Белла",
    "Ефим",
    "Стеша",
    "Ян",
    "Юна",
    "Платон",
    "Липа",
    "Влас",
];
