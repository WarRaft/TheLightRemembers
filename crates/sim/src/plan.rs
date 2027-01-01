//! От цели к действиям.
//!
//! Действие — это глагол с объектом: «идти → костёр», «взять → дрова».
//! У каждого есть условия (`needs`), у каждого условия — действие, которое его
//! выполняет (`way_to`). Цель задаёт только нужное состояние, а цепочка
//! выводится раскруткой условий назад. Новое умение — это новый глагол с его
//! условиями; прописывать сценарии не нужно.

use std::collections::VecDeque;

use crate::Pursuit;
use crate::act::ROPE_FIBER;
use crate::clay::{CLAY, POT_CLAY};
use crate::craft::Craft;
use crate::fruit::Place as Grows;
use crate::house::BED_FIBER;
use crate::lore::{Fuel, Thing, Tool, Truth};
use crate::memory::POST_WOOD;
use crate::oil::OIL_FIRE;
use crate::settler::{FEAR_MAX, TORCH_TICKS, Wear};
use crate::social::{PASTIMES, Place, TALKS};
use crate::soil::Matter;
use crate::world::{STEADY, STEP_TICKS, TORCH_MIN_FUEL};
use crate::{
    Aid, Ail, Cut, Fruit, Goal, Hex, Item, Make, Outburst, Piece, Quest, Remedy, Settler, Slots, Smoke, Spell, World,
};

/// Столько дров закладывают в печь за раз.
const FIREBOX_LOAD: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Into {
    Stock,
    Pot,
    Lamp(Hex),
    /// Кирпичи вокруг костра.
    Hearth,
    /// Дрова в топку печи или кирпичи в её стенку.
    Kiln(Hex),
    /// Дрова в кучу или земля поверх них.
    Mound(Hex),
    /// На палку у костра.
    Rack,
    /// В туесок у костра: сперва воду, потом плоды.
    Tub,
    /// На жердь у костра, пучком.
    Line,
    /// В бамбук, бродить.
    Vat,
    /// В прохладную яму.
    Pit(Hex),
    /// На горшок, крышкой.
    Lid,
    /// Гнилое в землю.
    Soil(Hex),
}

/// Тот, к кому подходят: он сам ходит, поэтому это не точка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Person(u32),
    Shade(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Подойти не дальше `reach` гексов.
    Go {
        to: Hex,
        reach: u32,
    },
    Approach(Who),
    Take(Item, u32),
    Put(Item, u32, Into),
    Pick(Fruit, Hex),
    /// Добывать: приложить руки и взять, что выйдет.
    Extract(Tool, Thing, Hex),
    /// Обтёсывать поленья в доски.
    Hew(u32),
    /// Заткнуть палку за пояс.
    Arm,
    /// Скрутить волокно в верёвку.
    Twist,
    /// Привязать скол к палке.
    Bind,
    /// Выстрогать клин и подсушить остриё.
    Whittle,
    /// Натянуть кожу на горшок.
    Stretch,
    /// Сидеть одному и думать.
    Brood,
    /// Попросить этого человека сыграть.
    Encore(u32),
    /// Подпевать стучащему.
    Chant(u32),
    /// Петь колыбельную уснувшему.
    Lull(u32),
    /// Петь у огня песню погибшего.
    Recall(u32),
    /// Рассказывать у огня, что было, или слушать этого человека.
    Tale(u32),
    /// Спросить вслух, кто это умеет.
    Inquire(Craft),
    /// Снять с палки высохшее.
    TakeDown(u8),
    /// Вынуть размокшие плоды из туеска.
    Unsoak(Fruit, u32),
    /// Вить верёвку из волокна, размокшего в туеске, и гнуть короб из размокшей коры.
    Ply,
    Bend,
    /// Расписать: краска уже на пальцах.
    Paint(crate::Canvas),
    /// Замешать краску на пальцах с маслом.
    Grease,
    /// Закопать вещь и раскопать закопанное.
    Hoard(Item, u32, Hex),
    Unhoard(Hex),
    /// Выстелить ямку корой.
    Line(Hex),
    /// Снять лампу и забрать с собой.
    Unmount(Hex),
    /// Отломить светящийся кусок трухлявого бревна.
    Glean(Hex),
    /// Поджечь сложенные дрова на новом месте.
    Kindle(Hex),
    /// Поселиться у другого костра.
    Settle(Hex),
    /// Осмотреться там, куда звал дух.
    Attend(Hex),
    /// Просить духа у огня.
    Plead(crate::custom::Way),
    /// Спросить знахаря о знаке.
    Consult(u32),
    /// Рассказать лекарю, что болит.
    Complain(u32),
    /// Достать из ямы.
    Draw(Item, u32, Hex),
    /// Рыть яму.
    Sink(Hex),
    /// Лить в ямку подвеску или, если `true`, бубенец.
    Cast(bool),
    /// Вешать бубенец.
    Rig(Hex),
    /// Дарить подвеску.
    Bestow(u32),
    /// Класть подвеску духу.
    Dedicate(Hex),
    /// Показать траву и сказать, от чего она.
    Show(u32, crate::Herb, Ail),
    /// Положить дар духу.
    Offer(Item, Hex),
    /// Открыть перебродившее.
    Broach(u8),
    /// Выпить кружку пенного.
    Quaff(crate::Kind),
    Drum(crate::rhythm::Surface),
    /// Раскопать кучу, которая дотлела.
    Unearth(Hex),
    /// Ковать руду.
    Forge,
    /// Бросить горючую руду в костёр.
    Stoke,
    /// Насадить лезвие на палку.
    Haft,
    /// Давить жирные плоды камнем.
    Press(Fruit, u32),
    /// Собрать лампу.
    Lamp,
    /// Связать две жерди на пробу.
    Lash,
    /// Переделать вещь из материала получше.
    Refit(Piece, Hex, Make),
    /// Положить доски поперёк воды.
    Span(Hex, crate::bridge::Deck),
    /// Поднять подъёмный мост на ночь.
    Hoist(Hex),
    /// Снять мокрую вещь и повесить на палку у огня.
    Air(Wear),
    /// Оттащить свою постель на соседний гекс.
    Shift(Hex),
    /// Укладывать кубики почвы на гекс.
    Lay(Matter, u32, Hex),
    /// Закопать плод в землю.
    Sow(Fruit, Hex),
    /// Взрыхлить палкой и огородить.
    Till(Hex),
    Fence(Hex, bool),
    /// Положить роюну угощение и почесать ему бок.
    Bait(Hex),
    Scratch(u32),
    /// Обжигать глину, что в руках.
    Bake(u32),
    /// Лепить горшок.
    Mould,
    /// Держать горшок в огне.
    Harden,
    PickUp(Hex),
    Eat(Item),
    /// Поднести к носу.
    Sniff(Fruit),
    /// Растереть в пальцах.
    Rub(Item),
    Sleep,
    Cook,
    LightTorch,
    DouseTorch,
    Search(Quest, Hex),
    /// Звать, пока кто-нибудь не придёт с огнём.
    Beckon,
    /// Звать посветить на охоте.
    Rally,
    /// Держаться с факелом позади охотника и подойти, когда понадобится свет.
    Cover(u32),
    /// Идти вдоль борозды.
    Trace(u32),
    /// Поставить лампу или воткнуть факел.
    Build(Item, Hex),
    Craft(Piece, Hex),
    /// Постелить травы.
    Stuff(Hex),
    Sew(Wear),
    PutOn(Wear),
    WarmUp,
    /// Пить из воды на этом гексе.
    Drink(Hex),
    /// Зачерпнуть отсюда в туесок или бамбук.
    Scoop(Item, Hex),
    /// Кипятить воду, что в горшке.
    Boil,
    /// Выпить кипячёной.
    Sip,
    /// Промыть рану здесь или кипячёной у костра.
    Wash(Option<Hex>),
    Talk(u8, u32),
    Pastime(u8),
    /// Сидеть со всеми, пока не разойдутся: заняты только ноги, есть и болтать не мешает.
    Linger,
    Strike(u32),
    /// Схватить тень голыми руками.
    Seize(u32),
    /// Тащить пойманную тень на свет.
    Haul(u32),
    /// Поднять тело и нести на свет.
    Bear(u32),
    /// Вырываться из хватки тени.
    Struggle,
    /// Раздувать тлеющий факел.
    Fan,
    Shout,
    /// Вглядываться во тьму.
    Peer,
    /// Стучать в колотушку.
    Knock,
    Rouse(u32),
    /// Вырезать имя погибшего на столбике.
    Carve(u32, Hex),
    Remember(u32),
    /// Вырезать знак на доске.
    Inscribe(Hex),
    Read(Hex),
    /// Высказать обиду.
    Confront(u32),
    Apologize(u32),
    /// Уговорить первого выслушать второго.
    Persuade(u32, u32),
    Comfort(u32),
    /// Зачерпнуть кипячёной, чтобы отнести.
    Ladle,
    /// Сорвать приметную траву.
    Cull(crate::Herb, Hex),
    /// Лечить этим средством от этой болезни.
    Cure(u32, Ail, Remedy),
    /// Помочь больному.
    Nurse(u32, Aid),
    /// Отдать еду из рук в руки.
    Give(u32),
    /// Приманить зверька плодом. Плод уже в руках.
    Coax(u32),
    Shoo(u32),
    Break(Outburst),
    /// Идти под чарами.
    Stray(Spell, Hex),
}

/// Состояние, которое может понадобиться действию или цели.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fact {
    Near(Hex, u32),
    Beside(Who),
    Holding(Item, u32),
    HandsFree,
    /// Под рукой есть чем бить.
    Armed(Tool),
    /// За поясом есть верёвка.
    Roped,
    /// При себе горючая руда, любая другая или лезвие.
    Coal,
    Nugget,
    Bladed,
    /// Мягкая руда при себе или лужицей у костра.
    Molten,
    TorchLit,
    TorchOut,
    PotFilled,
    FireStoked,
    /// Костёр горит так, что на нём можно работать.
    Hot,
    /// Там, где куют и обжигают, горит огонь: в печи, а пока её нет, в костре.
    Fired,
    /// В огне, где куют, лежит древесный уголь.
    Coaled(Hex),
    /// Подойти туда, где куют, и туда, куда понесут горючую руду.
    ByForge,
    ByStoke,
    KilnLit(Hex),
    Sewn(Wear),
    /// Результат самого действия: наступает, только когда оно сделано.
    Done(Action),
}

/// Мир глазами планировщика: что изменится, когда план дойдёт до этого места.
struct Sketch<'a> {
    who: &'a Settler,
    /// Его костёр.
    home: Hex,
    pos: Hex,
    /// Насколько `pos` неточна: «где-то в стольких шагах отсюда».
    slack: u32,
    carry: Option<(Item, u32)>,
    torch: bool,
    fresh_torch: bool,
    pot: bool,
    /// Чем наполнить горшок, если он пуст.
    recipe: Option<(Item, u32)>,
    stoked: bool,
    hot: bool,
    kiln: bool,
    /// Дров на эту ковку мало, а лежит ли уголь в огне — следующее поле.
    coaling: bool,
    coaled: bool,
    sewn: Option<Wear>,
    beside: Option<Who>,
    /// Не знает, что во тьме нужен свет.
    heedless: bool,
    knows_torch: bool,
    /// Знает, что из полена выходит доска.
    joiner: bool,
    /// Знает, что глина в огне каменеет.
    baker: bool,
    /// Знает, как отбить скол, скрутить верёвку и связать топор.
    chipper: bool,
    twister: bool,
    binder: bool,
    stick: bool,
    stone: bool,
    flake: bool,
    rope: bool,
    axe: bool,
    wedge: bool,
    /// Сделает ли клин сам.
    carver: bool,
    /// Знает, где взять руду, что из неё куют и куда потом лезвие.
    prospector: bool,
    smith: bool,
    hafter: bool,
    nugget: bool,
    soft: bool,
    coal: bool,
    blade: bool,
    adze: bool,
    plan: VecDeque<Action>,
}

/// Насколько островок света хуже дома, в шагах.
const ISLAND_PENALTY: u32 = 12;

impl Sketch<'_> {
    fn holds(&self, fact: Fact) -> bool {
        match fact {
            Fact::Near(hex, reach) => self.pos.distance(hex) + self.slack <= reach,
            Fact::Holding(item, n) => self.carry.is_some_and(|(i, have)| i == item && have >= n),
            Fact::HandsFree => self.carry.is_none(),
            Fact::TorchLit => self.fresh_torch || self.heedless,
            Fact::TorchOut => !self.torch,
            Fact::Armed(Tool::Hand) => true,
            Fact::Armed(Tool::Stick) => self.stick,
            Fact::Armed(Tool::Stone) => self.stone,
            Fact::Armed(Tool::Flake) => self.flake,
            Fact::Armed(Tool::Axe) => self.axe,
            Fact::Armed(Tool::Adze) => self.adze,
            Fact::Armed(Tool::Wedge) => self.wedge,
            Fact::Nugget => self.nugget,
            Fact::Molten => self.soft,
            Fact::Coal => self.coal,
            Fact::Bladed => self.blade,
            Fact::Roped => self.rope,
            Fact::PotFilled => self.pot,
            Fact::FireStoked => self.stoked,
            Fact::Hot => self.hot || self.stoked,
            Fact::KilnLit(_) => self.kiln,
            Fact::Coaled(_) => self.coaled,
            // Их раскрывает `satisfy`: где сейчас куют, знает только мир.
            Fact::Fired | Fact::ByForge | Fact::ByStoke => false,
            Fact::Sewn(wear) => self.sewn == Some(wear),
            Fact::Beside(who) => self.beside == Some(who),
            Fact::Done(_) => false,
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Go { to, reach } => {
                (self.pos, self.slack) = (to, reach);
                self.beside = None;
            }
            Action::Approach(who) => self.beside = Some(who),
            Action::Sew(wear) => {
                self.sewn = Some(wear);
                self.carry = None;
            }
            Action::Take(item, n) | Action::Draw(item, n, _) => self.carry = Some((item, n)),
            Action::Craft(piece, _) => {
                self.spend(piece.cost(Make::Cane).1);
                self.rope = false;
            }
            Action::Stuff(_) => self.spend(BED_FIBER),
            Action::Carve(..) => self.spend(POST_WOOD),
            Action::Inscribe(_) => self.spend(1),
            Action::Scoop(..) | Action::Ladle => self.carry = Some((Item::Water, 1)),
            Action::Nurse(_, Aid::Drink(_) | Aid::Wash(_)) => self.carry = None,
            Action::Cure(..) => self.carry = None,
            Action::Unsoak(fruit, n) => self.carry = Some((Item::Fruit(fruit), n)),
            Action::Cull(herb, _) => self.carry = Some((Item::Herb(herb), crate::herb::SPRIGS)),
            Action::Put(_, n, into) => {
                self.spend(n);
                self.pot |= into == Into::Pot;
                self.stoked |= into == Into::Lamp(self.home);
                self.kiln |= matches!(into, Into::Kiln(_));
                self.coaled |= matches!(action, Action::Put(Item::Char, ..));
            }
            Action::Extract(Tool::Hand, Thing::Rock, _) => self.stone = true,
            Action::Extract(Tool::Stone, Thing::Rock, _) => self.flake = true,
            Action::Extract(Tool::Stone, Thing::Vein, _) => (self.nugget, self.coal, self.soft) = (true, true, true),
            Action::Stoke => self.coal = false,
            Action::Forge => (self.nugget, self.blade) = (false, true),
            Action::Haft => (self.blade, self.stick, self.rope, self.adze) = (false, false, false, true),
            Action::Span(hex, deck) => {
                self.spend(deck.cost().1);
                self.rope &= !crate::bridge::roped(hex, deck);
            }
            Action::Refit(piece, _, make) => {
                self.spend(piece.cost(make).1);
                self.rope &= make != Make::Cane;
            }
            Action::Arm => self.stick = true,
            Action::Twist => {
                self.spend(ROPE_FIBER);
                self.rope = true;
            }
            Action::Ply => self.rope = true,
            Action::Mould => self.spend(POT_CLAY),
            Action::Press(_, n) => self.spend(n),
            Action::Build(..) => self.spend(1),
            Action::Unmount(_) => self.carry = Some((Item::Lamp, 1)),
            Action::Lamp => {
                self.spend(1);
                self.rope = false;
            }
            Action::Rig(_) => self.rope = false,
            Action::Fence(_, cane) => {
                self.spend(crate::husbandry::FENCE_POLES);
                self.rope &= !cane;
            }
            Action::Bait(_) => self.carry = None,
            Action::Cast(_) => self.soft = false,
            Action::Lay(_, n, _) | Action::Hoard(_, n, _) => self.spend(n),
            Action::Sow(..) | Action::Grease | Action::Line(_) => self.spend(1),
            Action::Bake(_) => self.carry = self.carry.map(|c| (Item::Cube(Matter::Brick), c.1)),
            Action::Whittle => (self.wedge, self.stick) = (true, false),
            Action::Stretch => {
                self.spend(1);
                self.rope = false;
            }
            Action::Bind => (self.axe, self.stick, self.flake, self.rope) = (true, false, false, false),
            Action::Hew(n) => self.carry = Some((Item::Wood(Cut::Plank), n)),
            Action::LightTorch => (self.torch, self.fresh_torch) = (true, true),
            Action::DouseTorch => (self.torch, self.fresh_torch) = (false, false),
            _ => {}
        }
        self.plan.push_back(action);
    }

    fn spend(&mut self, n: u32) {
        self.carry = self.carry.filter(|c| c.1 > n).map(|(item, have)| (item, have - n));
    }
}

impl Action {
    /// Нужна ли для действия эта вещь в руках.
    pub(crate) fn uses(self, item: Item) -> bool {
        self.needs(Hex::ORIGIN).iter().any(|f| matches!(f, Fact::Holding(it, _) if *it == item))
    }

    /// Что должно быть правдой, чтобы взяться за действие. Порядок важен:
    /// сначала добыть вещь, потом нести её к месту. `home` — костёр, у которого живут.
    fn needs(self, home: Hex) -> Vec<Fact> {
        let by_fire = Fact::Near(home, 1);
        match self {
            Action::Go { .. }
            | Action::Approach(_)
            | Action::Shout
            | Action::Linger
            | Action::Peer
            | Action::Beckon
            | Action::Rally
            | Action::Cover(_)
            | Action::Trace(_)
            | Action::Inquire(_)
            | Action::Haul(_)
            | Action::Bear(_)
            | Action::Struggle
            | Action::Fan
            | Action::Coax(_)
            | Action::Shoo(_)
            | Action::Scratch(_)
            | Action::Stray(..) => {
                vec![]
            }
            Action::Knock | Action::Remember(_) => vec![Fact::HandsFree],
            Action::Carve(_, hex) => vec![Fact::Holding(Item::Wood(Cut::Stick), POST_WOOD), Fact::Near(hex, 1)],
            Action::Inscribe(hex) => {
                vec![Fact::Armed(Tool::Flake), Fact::Holding(Item::Wood(Cut::Bark), 1), Fact::Near(hex, 1)]
            }
            Action::Read(hex) => vec![Fact::Near(hex, 1)],
            Action::Rouse(id)
            | Action::Confront(id)
            | Action::Apologize(id)
            | Action::Persuade(id, _)
            | Action::Consult(id)
            | Action::Complain(id)
            | Action::Show(id, ..)
            | Action::Comfort(id) => {
                vec![Fact::Beside(Who::Person(id))]
            }
            Action::Bestow(id) => vec![Fact::HandsFree, Fact::Beside(Who::Person(id))],
            Action::Give(id) | Action::Nurse(id, Aid::Drink(_) | Aid::Wash(_)) => vec![Fact::Beside(Who::Person(id))],
            // Насколько близко подсесть, решает цель.
            Action::Nurse(_, Aid::Sit) | Action::Cure(..) => vec![],
            Action::Cull(_, hex) => vec![Fact::HandsFree, Fact::Near(hex, 0)],
            Action::Ladle => vec![Fact::HandsFree, by_fire],
            Action::Break(_) => vec![],
            Action::Take(..) => vec![Fact::HandsFree, by_fire],
            Action::Draw(_, _, hex) | Action::Sink(hex) => vec![Fact::HandsFree, Fact::Near(hex, 1)],
            Action::Put(item, n, into) => {
                let place =
                    if let Into::Lamp(hex) | Into::Kiln(hex) | Into::Mound(hex) | Into::Soil(hex) | Into::Pit(hex) =
                        into
                    {
                        hex
                    } else {
                        home
                    };
                vec![Fact::Holding(item, n), Fact::Near(place, 1)]
            }
            Action::Extract(Tool::Wedge, thing, hex) => {
                vec![Fact::Armed(Tool::Wedge), Fact::Armed(Tool::Stone), Fact::Near(hex, thing.reach())]
            }
            Action::Extract(tool, thing, hex) => vec![Fact::Armed(tool), Fact::Near(hex, thing.reach())],
            // Сперва тесло, потом поленья: за рудой с охапкой не ходят.
            Action::Hew(n) => vec![Fact::Armed(Tool::Adze), Fact::Holding(Item::Wood(Cut::Billet), n), by_fire],
            Action::Arm => vec![by_fire],
            Action::Twist => vec![Fact::Holding(Item::Fiber, ROPE_FIBER), by_fire],
            Action::TakeDown(_)
            | Action::Unsoak(..)
            | Action::Ply
            | Action::Bend
            | Action::Broach(_)
            | Action::Quaff(_)
            | Action::Drum(_) => {
                vec![Fact::HandsFree, by_fire]
            }
            Action::Paint(canvas) => {
                vec![Fact::HandsFree, canvas.place().map_or(by_fire, |hex| Fact::Near(hex, 1))]
            }
            Action::Grease => vec![Fact::Holding(Item::Oil, 1), by_fire],
            Action::Hoard(item, n, hex) => vec![Fact::Holding(item, n), Fact::Near(hex, 1)],
            Action::Line(hex) => vec![Fact::Holding(crate::larder::BARK, 1), Fact::Near(hex, 1)],
            Action::Unearth(hex) | Action::Unmount(hex) | Action::Unhoard(hex) => {
                vec![Fact::HandsFree, Fact::Near(hex, 1)]
            }
            Action::Brood => vec![],
            Action::Encore(id) | Action::Chant(id) | Action::Lull(id) => vec![Fact::Beside(Who::Person(id))],
            Action::Recall(_) | Action::Tale(_) => vec![Fact::HandsFree, Fact::Near(home, 2)],
            Action::Stretch => vec![Fact::Roped, Fact::Holding(Item::Pelt, 1), by_fire],
            Action::Whittle => vec![Fact::Armed(Tool::Flake), Fact::Armed(Tool::Stick), by_fire],
            Action::Bind => vec![Fact::Armed(Tool::Flake), Fact::Armed(Tool::Stick), Fact::Roped, by_fire],
            Action::Cast(_) => vec![Fact::Molten, Fact::Hot, Fact::HandsFree, by_fire],
            Action::Rig(hex) => vec![Fact::Roped, Fact::HandsFree, Fact::Near(hex, 1)],
            Action::Dedicate(hex) => vec![Fact::HandsFree, Fact::Near(hex, 1)],
            Action::Stoke => vec![Fact::Coal, Fact::ByStoke],
            // Топят в последнюю очередь: пока ходят за рудой, печь прогорела бы впустую.
            Action::Forge => vec![Fact::Nugget, Fact::Armed(Tool::Stone), Fact::HandsFree, Fact::Fired, Fact::ByForge],
            Action::Press(fruit, n) => vec![Fact::Armed(Tool::Stone), Fact::Holding(Item::Fruit(fruit), n), by_fire],
            Action::Lamp => vec![Fact::Roped, Fact::Hot, Fact::Holding(CLAY, 1), by_fire],
            Action::Haft => vec![Fact::Bladed, Fact::Armed(Tool::Stick), Fact::Roped, by_fire],
            Action::Refit(piece, hex, make) => {
                let (item, n) = piece.cost(make);
                let rope = (make == Make::Cane).then_some(Fact::Roped);
                rope.into_iter().chain([Fact::Holding(item, n), Fact::Near(hex, 1)]).collect()
            }
            Action::Span(hex, deck) => {
                let (item, n) = deck.cost();
                let rope = crate::bridge::roped(hex, deck).then_some(Fact::Roped);
                rope.into_iter().chain([Fact::Holding(item, n), Fact::Near(hex, 1)]).collect()
            }
            Action::Hoist(hex) => vec![Fact::Near(hex, 1)],
            Action::Lash => vec![Fact::Roped, Fact::Holding(Item::Cane, 2), by_fire],
            Action::Shift(hex) => vec![Fact::HandsFree, Fact::Near(hex, 1)],
            Action::Mould => vec![Fact::Holding(CLAY, POT_CLAY), by_fire],
            Action::Glean(hex) | Action::Kindle(hex) => vec![Fact::Near(hex, 1)],
            Action::Settle(fire) => vec![Fact::Near(fire, 2)],
            Action::Attend(hex) => vec![Fact::Near(hex, 1)],
            Action::Offer(item, hex) => vec![Fact::Holding(item, 1), Fact::Near(hex, 1)],
            Action::Lay(matter, n, hex) => vec![Fact::Holding(Item::Cube(matter), n), Fact::Near(hex, 1)],
            Action::Sow(fruit, hex) => vec![Fact::Holding(Item::Fruit(fruit), 1), Fact::Near(hex, 1)],
            Action::Bait(hex) => vec![Fact::Near(hex, 1)],
            Action::Till(hex) => vec![Fact::HandsFree, Fact::Armed(Tool::Stick), Fact::Near(hex, 1)],
            Action::Fence(hex, cane) => {
                let poles = Fact::Holding(crate::husbandry::fence_item(cane), crate::husbandry::FENCE_POLES);
                cane.then_some(Fact::Roped).into_iter().chain([poles, Fact::Near(hex, 1)]).collect()
            }
            Action::Bake(n) => vec![Fact::Hot, Fact::Holding(CLAY, n), by_fire],
            Action::Harden => vec![Fact::HandsFree, Fact::Fired, Fact::ByForge],
            Action::Pick(_, hex) | Action::PickUp(hex) => {
                vec![Fact::Near(hex, 0)]
            }
            Action::Sew(wear) => {
                let (item, n) = wear.cost();
                vec![Fact::Holding(item, n), by_fire]
            }
            Action::PutOn(wear) => vec![Fact::HandsFree, Fact::Sewn(wear), by_fire],
            Action::Air(_) => vec![Fact::HandsFree, by_fire],
            Action::WarmUp | Action::Plead(_) => vec![Fact::Near(home, 2)],
            Action::Drink(hex) => vec![Fact::HandsFree, Fact::Near(hex, 1)],
            Action::Scoop(vessel, hex) => vec![Fact::Holding(vessel, 1), Fact::Near(hex, 1)],
            Action::Boil => vec![Fact::Hot, Fact::HandsFree, by_fire],
            Action::Sip | Action::Wash(None) => vec![Fact::HandsFree, by_fire],
            Action::Wash(Some(hex)) => vec![Fact::HandsFree, Fact::Near(hex, 1)],
            Action::Talk(_, id) => vec![Fact::Beside(Who::Person(id))],
            // Свободны ли для удара руки, решает цель.
            Action::Strike(id) => vec![Fact::Beside(Who::Shade(id))],
            Action::Seize(id) => vec![Fact::HandsFree, Fact::Beside(Who::Shade(id))],
            Action::Pastime(p) if PASTIMES[p as usize].place == Place::Fire => {
                vec![Fact::Near(home, 2)]
            }
            Action::Pastime(_) => vec![],
            Action::Eat(item) | Action::Rub(item) => vec![Fact::Holding(item, 1)],
            Action::Sniff(fruit) => vec![Fact::Holding(Item::Fruit(fruit), 1)],
            Action::Sleep => vec![Fact::Near(home, 4)],
            Action::Cook => vec![Fact::PotFilled, Fact::FireStoked, Fact::HandsFree, by_fire],
            Action::LightTorch => vec![by_fire],
            // Затоптать палку можно и не вставая с места.
            Action::DouseTorch => vec![Fact::Near(home, 2)],
            Action::Search(..) => vec![Fact::HandsFree, Fact::TorchLit],
            Action::Build(item, hex) => vec![Fact::Holding(item, 1), Fact::Near(hex, 1)],
            Action::Craft(piece, hex) => {
                let (item, n) = piece.cost(Make::Cane);
                vec![Fact::Roped, Fact::Holding(item, n), Fact::Near(hex, 1)]
            }
            Action::Stuff(hex) => vec![Fact::Holding(Item::Fiber, BED_FIBER), Fact::Near(hex, 1)],
        }
    }

    /// Какие части тела занимает действие.
    pub fn slots(self) -> Slots {
        match self {
            Action::Go { .. } | Action::Approach(_) | Action::Linger | Action::Settle(_) => Slots::LEGS,
            // Искать — значит идти и смотреть по сторонам.
            Action::Search(..) | Action::Attend(_) => Slots::LEGS.and(Slots::HEAD),
            Action::Offer(..)
            | Action::Dedicate(_)
            | Action::Bestow(_)
            | Action::Consult(_)
            | Action::Complain(_)
            | Action::Show(..)
            | Action::Plead(_) => Slots::ALL,
            Action::Take(..)
            | Action::Draw(..)
            | Action::Arm
            | Action::Put(..)
            | Action::LightTorch
            | Action::DouseTorch => Slots::HANDS,
            // Работа руками, но с места не сойти.
            Action::Extract(..)
            | Action::Hew(_)
            | Action::Twist
            | Action::Ply
            | Action::Bend
            | Action::Bind
            | Action::Whittle
            | Action::Stretch
            | Action::Unearth(_)
            | Action::Unmount(_)
            | Action::Glean(_)
            | Action::Kindle(_)
            | Action::TakeDown(_)
            | Action::Unsoak(..)
            | Action::Hoard(..)
            | Action::Line(_)
            | Action::Paint(_)
            | Action::Grease
            | Action::Unhoard(_)
            | Action::Broach(_)
            | Action::Quaff(_)
            | Action::Drum(_)
            | Action::Mould
            | Action::Lay(..)
            | Action::Sow(..)
            | Action::Till(_)
            | Action::Fence(..)
            | Action::Bait(_)
            | Action::Bake(_)
            | Action::Forge
            | Action::Cast(_)
            | Action::Rub(_)
            | Action::Rig(_)
            | Action::Stoke
            | Action::Haft
            | Action::Refit(..)
            | Action::Span(..)
            | Action::Hoist(_)
            | Action::Lash
            | Action::Shift(_)
            | Action::Harden
            | Action::Pick(..)
            | Action::PickUp(_)
            | Action::Cook
            | Action::Build(..)
            | Action::Press(..)
            | Action::Lamp
            | Action::Craft(..)
            | Action::Stuff(_)
            | Action::Carve(..)
            | Action::Inscribe(_)
            | Action::Sew(_)
            | Action::PutOn(_)
            | Action::Air(_)
            | Action::WarmUp
            | Action::Drink(_)
            | Action::Scoop(..)
            | Action::Boil
            | Action::Sip
            | Action::Ladle
            | Action::Cull(..)
            | Action::Sink(_)
            | Action::Wash(_)
            | Action::Seize(_)
            | Action::Strike(_) => Slots::HANDS.and(Slots::LEGS),
            Action::Talk(t, _) => TALKS[t as usize].slots,
            Action::Pastime(p) => PASTIMES[p as usize].slots,
            Action::Shout => Slots::HEAD,
            Action::Eat(_) => Slots::HEAD,
            Action::Sniff(_) => Slots::HEAD.and(Slots::HANDS),
            Action::Peer | Action::Beckon | Action::Rally | Action::Read(_) | Action::Inquire(_) => {
                Slots::LEGS.and(Slots::HEAD)
            }
            Action::Confront(_) | Action::Apologize(_) | Action::Persuade(..) => Slots::ALL,
            // Сидя с больным, можно и поболтать, и поесть.
            Action::Nurse(_, Aid::Sit) => Slots::LEGS,
            Action::Comfort(_) | Action::Nurse(..) | Action::Cure(..) | Action::Give(_) | Action::Break(_) => {
                Slots::ALL
            }
            Action::Remember(_) | Action::Brood | Action::Coax(_) | Action::Shoo(_) | Action::Scratch(_) => Slots::ALL,
            Action::Encore(_) | Action::Chant(_) => Slots::HEAD,
            Action::Lull(_) | Action::Recall(_) | Action::Tale(_) => Slots::HEAD.and(Slots::LEGS),
            Action::Haul(_)
            | Action::Bear(_)
            | Action::Struggle
            | Action::Fan
            | Action::Cover(_)
            | Action::Trace(_) => Slots::ALL,
            Action::Sleep | Action::Stray(..) | Action::Knock | Action::Rouse(_) => Slots::ALL,
        }
    }

    /// Дело, которое можно доделать на ходу, отойдя от места.
    pub(crate) fn portable(self) -> bool {
        match self {
            Action::Eat(_) => true,
            Action::Pastime(p) => self.slots() == Slots::HEAD && PASTIMES[p as usize].place == Place::Anywhere,
            _ => false,
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            Action::Go { .. } => "идти",
            Action::Approach(_) => "подойти",
            Action::Take(..) => "взять",
            Action::Draw(..) => "достать из ямы",
            Action::Sink(_) => "рыть",
            Action::Put(..) => "положить",
            Action::Extract(..) => "добывать",
            Action::Hew(_) => "тесать",
            Action::Arm => "заткнуть",
            Action::Twist | Action::Ply => "скручивать",
            Action::Bend => "гнуть",
            Action::Bind => "вязать",
            Action::Whittle => "строгать",
            Action::Stretch => "натягивать",
            Action::Brood => "сидеть одному",
            Action::Encore(_) => "просить сыграть",
            Action::Chant(_) => "подпевать",
            Action::Lull(_) => "петь колыбельную",
            Action::Recall(_) => "петь у огня",
            Action::Tale(_) => "сидеть за рассказом",
            Action::Unearth(_) | Action::Unhoard(_) => "раскапывать",
            Action::Hoard(..) => "закапывать",
            Action::Line(_) => "выстилать корой",
            Action::Paint(_) => "расписывать",
            Action::Grease => "замешивать",
            Action::TakeDown(_) => "снимать",
            Action::Unsoak(..) => "вынимать",
            Action::Broach(_) => "открывать",
            Action::Quaff(_) => "пить",
            Action::Drum(_) => "стучать по",
            Action::Inquire(_) => "спрашивать",
            Action::Mould => "лепить",
            Action::Lay(..) => "укладывать",
            Action::Sow(..) => "сажать",
            Action::Till(_) => "рыхлить",
            Action::Fence(..) => "плести",
            Action::Bait(_) => "положить",
            Action::Scratch(_) => "чесать",
            Action::Bake(_) => "обжигать",
            Action::Forge => "ковать",
            Action::Cast(_) => "отливать",
            Action::Rig(_) => "вешать",
            Action::Bestow(_) => "подарить",
            Action::Dedicate(_) => "положить",
            Action::Stoke => "подбросить",
            Action::Haft => "насаживать",
            Action::Refit(_, _, Make::Plank) => "перебирать",
            Action::Span(_, crate::bridge::Deck::Cane) => "вязать",
            Action::Span(..) => "класть",
            Action::Hoist(_) => "поднять",
            Action::Refit(..) | Action::Lash => "вязать",
            Action::Shift(_) => "двигать",
            Action::Harden => "обжигать",
            Action::Pick(..) => "собирать",
            Action::PickUp(_) => "поднять",
            Action::Eat(_) => "есть",
            Action::Sniff(_) => "нюхать",
            Action::Rub(_) => "растирать",
            Action::Sleep => "спать",
            Action::Cook => "варить",
            Action::LightTorch => "зажечь",
            Action::DouseTorch => "погасить",
            Action::Search(..) => "искать",
            Action::Beckon | Action::Rally => "звать",
            Action::Cover(_) => "светить",
            Action::Trace(_) => "идти",
            Action::Build(Item::Lamp, _) => "ставить",
            Action::Build(..) => "втыкать",
            Action::Press(..) => "давить",
            Action::Lamp => "собирать",
            Action::Craft(..) => "вязать",
            Action::Stuff(_) => "стелить",
            Action::Sew(_) => "шить",
            Action::PutOn(_) => "надеть",
            Action::Air(_) => "развесить",
            Action::WarmUp => "греть",
            Action::Drink(_) | Action::Sip => "пить",
            Action::Scoop(..) => "черпать",
            Action::Boil => "кипятить",
            Action::Wash(_) => "промывать",
            Action::Talk(t, _) => TALKS[t as usize].verb,
            Action::Pastime(p) => PASTIMES[p as usize].verb,
            Action::Linger => "сидеть",
            Action::Strike(_) => "бить",
            Action::Seize(_) => "хватать",
            Action::Haul(_) => "тащить",
            Action::Bear(_) => "нести",
            Action::Unmount(_) => "снимать",
            Action::Glean(_) => "отламывать",
            Action::Kindle(_) => "разводить",
            Action::Settle(_) => "устроиться",
            Action::Attend(_) => "осмотреть",
            Action::Consult(_) => "спросить о духе:",
            Action::Complain(_) => "просить лечения:",
            Action::Show(..) => "показать траву:",
            Action::Plead(_) => "просить",
            Action::Offer(..) => "положить",
            Action::Struggle => "вырываться",
            Action::Fan => "раздувать",
            Action::Shout => "кричать",
            Action::Peer => "вглядываться",
            Action::Knock => "стучать",
            Action::Rouse(_) => "будить",
            Action::Carve(..) | Action::Inscribe(_) => "вырезать",
            Action::Read(_) => "читать",
            Action::Remember(_) => "вспоминать",
            Action::Confront(_) => "высказать",
            Action::Apologize(_) => "просить",
            Action::Persuade(..) => "уговаривать",
            Action::Comfort(_) => "обнять",
            Action::Cull(..) => "сорвать",
            Action::Cure(_, _, Remedy::Chant) => "отпевать",
            Action::Cure(..) => "лечить",
            Action::Ladle => "зачерпнуть",
            Action::Nurse(_, Aid::Drink(_)) => "поить",
            Action::Nurse(_, Aid::Wash(_)) => "промывать",
            Action::Nurse(_, Aid::Sit) => "сидеть с",
            Action::Give(_) => "предложить",
            Action::Coax(_) => "приманивать",
            Action::Shoo(_) => "гнать",
            Action::Break(Outburst::Cry) => "плакать",
            Action::Break(Outburst::Rage) => "кричать",
            Action::Break(_) => "молчать",
            Action::Stray(..) => "брести",
        }
    }

    pub fn object(self, world: &World) -> String {
        let name = |id| world.person(id).map_or("никто", |p| p.name).to_string();
        match self {
            Action::Go { to, .. } if world.is_fire(to) => "костёр".into(),
            Action::Go { to, .. } => match world.furniture_at(to) {
                Some(f) => f.piece.label().into(),
                None if world.tablet_at(to).is_some() => "резная доска".into(),
                None => format!("точка {}, {}", to.q, to.r),
            },
            Action::Sink(_) => "яму".into(),
            Action::Cast(false) => "подвеску".into(),
            Action::Cast(true) | Action::Rig(_) => "бубенец".into(),
            Action::Bestow(id) => format!("подвеску: {}", name(id)),
            Action::Dedicate(_) => "подвеску духу".into(),
            Action::Take(item, n) | Action::Draw(item, n, _) => format!("{} ×{n}", item.label()),
            Action::Put(item, _, into) => {
                let place = match into {
                    Into::Stock => "запас",
                    Into::Pot => "горшок",
                    Into::Lamp(hex) if world.is_fire(hex) => "костёр",
                    Into::Lamp(_) => "лампу",
                    Into::Kiln(_) => "печь",
                    Into::Mound(_) => "кучу",
                    Into::Rack => "палку у костра",
                    Into::Tub => "туесок у костра",
                    Into::Line => "жердь у костра",
                    Into::Pit(_) => "яму",
                    Into::Lid => "горшок",
                    Into::Vat => "бамбук",
                    Into::Soil(_) => "землю",
                    Into::Hearth => "кладку у костра",
                };
                format!("{} в {place}", item.label())
            }
            Action::Extract(Tool::Hand, thing, _) => thing.object().into(),
            Action::Extract(tool, thing, _) => format!("{} {}", thing.object(), tool.label()),
            Action::Lay(matter, n, _) => format!("{} ×{n}", matter.label()),
            Action::Sow(fruit, _) => Item::Fruit(fruit).label(),
            Action::Till(_) => "землю".into(),
            Action::Fence(..) => "плетень".into(),
            Action::Bait(_) => "угощение зверю".into(),
            Action::Scratch(_) => "зверю бок".into(),
            Action::Bake(_) => "глину".into(),
            Action::Hew(_) => "доски теслом".into(),
            Action::Twist | Action::Ply => "верёвку".into(),
            Action::Bend => "короб из коры".into(),
            Action::Bind => "топор".into(),
            Action::Whittle => "клин".into(),
            Action::Stretch => "кожу".into(),
            Action::Brood => String::new(),
            Action::Unearth(_) => "остывшую кучу".into(),
            Action::Hoard(item, ..) => item.label(),
            Action::Paint(crate::Canvas::Seat(h))
                if world.furniture_at(h).is_some_and(|f| f.piece == crate::Piece::Table) =>
            {
                "стол".into()
            }
            Action::Paint(canvas) => canvas.label().into(),
            Action::Grease => "краску на масле".into(),
            Action::Unhoard(_) => "закопанное".into(),
            Action::Line(_) => "ямку".into(),
            Action::TakeDown(_) => "сушёные плоды".into(),
            Action::Unsoak(..) => "плоды из воды".into(),
            Action::Broach(_) | Action::Quaff(_) => "пенное".into(),
            Action::Drum(surface) => surface.label().into(),
            Action::Inquire(_) => "кто умеет".into(),
            Action::Mould | Action::Harden => "горшок".into(),
            Action::Forge | Action::Stoke => "руду".into(),
            Action::Haft => "лезвие на палку".into(),
            Action::Refit(piece, _, Make::Plank) => format!("{} в доски", piece.object()),
            Action::Refit(..) => "кровать из бамбука".into(),
            Action::Span(..) | Action::Hoist(_) => "мост".into(),
            Action::Lash => "бамбук".into(),
            Action::Arm => "палку за пояс".into(),
            // Пока не выкопан, это просто цветок.
            Action::Pick(_, hex) => match world.tile(hex).and_then(|t| t.crop).map(|c| c.place) {
                Some(Grows::Bush) => "плоды с куста",
                Some(Grows::Tree) => "плоды с дерева",
                Some(Grows::Under) => "плоды из-под цветка",
                _ => "плоды с земли",
            }
            .into(),
            Action::Beckon | Action::Rally => "«посветите!»".into(),
            Action::Cover(_) => "охотнику".into(),
            Action::Trace(_) => "по следу".into(),
            Action::Eat(Item::Stew(_)) => "похлёбку".into(),
            Action::Eat(item) | Action::Rub(item) => item.label(),
            Action::Sniff(fruit) => Item::Fruit(fruit).label(),
            Action::Sleep => "себя".into(),
            Action::Cook => "похлёбку".into(),
            Action::LightTorch if world.lamp_ready() => "лампу".into(),
            Action::LightTorch => "факел".into(),
            Action::DouseTorch | Action::Fan => "огонь".into(),
            Action::Search(Quest::Wood, _) => "лес".into(),
            Action::Search(..) => "еду".into(),
            Action::Build(Item::Lamp, _) | Action::Lamp => "лампу".into(),
            Action::Build(..) => "факел в землю".into(),
            Action::Press(..) => "масло камнем".into(),
            Action::Craft(piece, _) => format!("{} из бамбука", piece.object()),
            Action::Stuff(_) => "траву".into(),
            Action::Shift(_) => "постель".into(),
            Action::Approach(Who::Person(id))
            | Action::Talk(_, id)
            | Action::Rouse(id)
            | Action::Consult(id)
            | Action::Complain(id)
            | Action::Show(id, ..) => name(id),
            Action::Approach(Who::Shade(_)) | Action::Strike(_) | Action::Seize(_) => "тень".into(),
            Action::PickUp(_) => "мех".into(),
            Action::Sew(wear) | Action::PutOn(wear) | Action::Air(wear) => wear.label().into(),
            Action::WarmUp => "руки".into(),
            Action::Drink(_) | Action::Scoop(..) | Action::Boil | Action::Sip => "воду".into(),
            Action::Wash(_) => "рану".into(),
            Action::Pastime(p) => PASTIMES[p as usize].object.into(),
            Action::Linger => "со всеми".into(),
            Action::Haul(_) => "тень на свет".into(),
            Action::Bear(_) => "тело на свет".into(),
            Action::Unmount(_) => "лампу".into(),
            Action::Glean(_) => "гнилушку".into(),
            Action::Kindle(_) => "костёр".into(),
            Action::Settle(_) => "у огня".into(),
            Action::Attend(_) => "место, куда звали".into(),
            Action::Offer(..) => "дар духу".into(),
            Action::Plead(_) => "духа, пусть хранит".into(),
            Action::Struggle => "из хватки".into(),
            Action::Shout => "«помогите!»".into(),
            Action::Carve(id, _) | Action::Remember(id) | Action::Recall(id) => {
                world.fallen_by_id(id).map_or("имя".into(), |f| format!("имя: {}", f.name))
            }
            Action::Tale(id) => format!("что было: {}", name(id)),
            Action::Inscribe(_) => "знак на коре".into(),
            Action::Read(_) => "резную доску".into(),
            Action::Peer => "во тьму".into(),
            Action::Confront(id) => format!("обиду: {}", name(id)),
            Action::Apologize(_) => "прощения".into(),
            Action::Persuade(id, _)
            | Action::Comfort(id)
            | Action::Encore(id)
            | Action::Chant(id)
            | Action::Lull(id) => name(id),
            Action::Cull(..) => "приметную траву".into(),
            Action::Cure(id, _, _) => name(id),
            Action::Ladle => "кипячёной воды".into(),
            Action::Nurse(id, Aid::Wash(_)) => format!("рану: {}", name(id)),
            Action::Nurse(id, _) => name(id),
            Action::Coax(_) | Action::Shoo(_) => "зверька".into(),
            Action::Give(id) => format!("еду: {}", name(id)),
            Action::Break(Outburst::Cry) => "навзрыд".into(),
            Action::Break(Outburst::Rage) => "на всех".into(),
            Action::Break(_) => "в одиночку".into(),
            Action::Knock => "в колотушку".into(),
            Action::Stray(Spell::Dream, _) => "за сном".into(),
            Action::Stray(Spell::Voice(_), _) => "на голос".into(),
        }
    }
}

impl World {
    /// Цепочка действий, ведущая к цели; `None` — сейчас она недостижима.
    pub(crate) fn plan(&self, s: &Settler, goal: Goal) -> Option<VecDeque<Action>> {
        let mut sketch = Sketch {
            pos: s.pos,
            // Из воды сперва выходят на берег, даже если до места рукой подать.
            slack: if self.is_dry(s.pos) { 0 } else { 99 },
            carry: s.carry,
            torch: s.torch > 0,
            // С огарком во тьму не выходят, но уже ушедшие идут с тем, что есть.
            // Новый факел берут от огня. Если он почти погас, идут с тем, что есть.
            fresh_torch: s.torch > TORCH_TICKS / 2
                || (s.torch > 0 && (!self.is_safe(s.pos) || self.fire().fuel <= TORCH_MIN_FUEL)),
            pot: self.yard.pot.is_some(),
            recipe: if goal == Goal::Cook { self.pot_choice(s) } else { None },
            stoked: false,
            hot: self.hot(),
            kiln: self.furnace().is_some_and(|k| k.ready()),
            coaling: goal != Goal::Harden && self.needs_char(s),
            coaled: self.coaled(),
            sewn: None,
            beside: None,
            heedless: s.heedless(),
            knows_torch: s.knows_torch(),
            baker: s.holds(Truth::Burns(Fuel::Clay)),
            joiner: s.holds(Truth::Yields(Tool::Adze, Thing::Billet)),
            prospector: s.holds(Truth::Yields(Tool::Stone, Thing::Vein)),
            smith: s.holds(Truth::Blade) && self.makes(s, Craft::Smithing),
            hafter: s.holds(Truth::Adze),
            nugget: s.ore.is_some_and(|o| !s.knows_burning(o) && !s.knows_soft(o)),
            soft: s.soft_ore().is_some() || self.yard.spill.is_some(),
            coal: s.ore.is_some_and(|o| s.knows_burning(o)),
            blade: s.blade.is_some(),
            adze: s.adze.is_some(),
            who: s,
            home: self.yard.pos,
            chipper: s.holds(Truth::Yields(Tool::Stone, Thing::Rock)),
            twister: s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)),
            binder: s.holds(Truth::Axe) && self.makes(s, Craft::Binding),
            stick: s.has_stick,
            stone: s.has_stone,
            flake: s.has_flake,
            rope: s.has_rope,
            axe: s.has_axe,
            wedge: s.has_wedge,
            carver: s.holds(Truth::Wedge) && self.makes(s, Craft::Wedging),
            plan: VecDeque::new(),
        };
        let mut facts = self.wanted(s, goal)?;
        self.spare_the_torch(s, goal, &mut facts);
        for fact in facts {
            self.satisfy(fact, &mut sketch)?;
        }
        // Незнакомое дело доверяют тому, кто умеет, а не зная такого, сперва спрашивают.
        let mut crafts: Vec<Craft> = Vec::new();
        for craft in sketch.plan.iter().filter_map(|a| a.craft()) {
            if !self.makes(s, craft) {
                return None;
            }
            if !crafts.contains(&craft) && self.should_ask(s, craft) {
                crafts.push(craft);
            }
        }
        for craft in crafts {
            sketch.plan.push_front(Action::Inquire(craft));
        }
        Some(sketch.plan)
    }

    /// Состояние, которого хочет цель.
    fn wanted(&self, s: &Settler, goal: Goal) -> Option<Vec<Fact>> {
        Some(match goal {
            // Кто любит стряпать, тот и без дела крутится у горшка.
            Goal::Idle if s.favourite == Some(Pursuit::Cooking) && self.is_safe(s.pos) => {
                vec![Fact::Near(self.yard.pos, 1)]
            }
            Goal::Idle => vec![],
            Goal::Eat => {
                let food = self.food_for(s)?;
                let eat = Fact::Done(Action::Eat(food));
                let sniff = s.sniffs_first(food).map(|f| Fact::Done(Action::Sniff(f)));
                match self.seat_for(s) {
                    // Что уже в руках, жуют на ходу, а от запаса идут к столу.
                    Some(seat) if s.carried(food) == 0 => {
                        [Fact::Holding(food, 1), Fact::Near(seat, 0)].into_iter().chain(sniff).chain([eat]).collect()
                    }
                    _ => sniff.into_iter().chain([eat]).collect(),
                }
            }
            Goal::Sleep => {
                let bed = self.bed_for(s).map(|bed| Fact::Near(bed, 0));
                bed.into_iter().chain([Fact::Done(Action::Sleep)]).collect()
            }
            // Без горшка не варят.
            Goal::Cook if self.crock().is_none() => return None,
            Goal::Cook => vec![Fact::Done(Action::Cook)],
            Goal::Return => vec![Fact::HandsFree, Fact::Near(self.yard.pos, 1), Fact::TorchOut],
            // Кто знает примету или видел, как спрятался зверёк, к дереву на тёмной кромке без огня не подходит: там может ждать тень.
            // Но когда гаснет костёр, за палками идут и так: зажечь факел больше не от чего.
            Goal::Gather(Item::Wood(Cut::Stick), hex)
                if (s.holds(Truth::Lurker) || self.forewarned(s)) && self.lurkable(hex) && !self.fire_is_dying() =>
            {
                vec![Fact::TorchLit, Fact::Done(Action::Extract(self.stick_tool(s), Thing::Tree, hex))]
            }
            Goal::Gather(item, hex) => vec![Fact::Done(match item {
                Item::Wood(Cut::Stick) => Action::Extract(self.stick_tool(s), Thing::Tree, hex),
                Item::Wood(Cut::Log) => Action::Extract(Tool::Hand, Thing::Log, hex),
                Item::Wood(Cut::Billet) => {
                    let rock = self.nearest_rock(s.pos).is_some();
                    Action::Extract(self.splitter(s, true, rock)?, Thing::Log, hex)
                }
                Item::Wood(Cut::Bark) => Action::Extract(Tool::Flake, Thing::Trunk, hex),
                Item::Wood(Cut::Plank) => return None,
                Item::Fruit(fruit) => Action::Pick(fruit, hex),
                Item::Fiber => {
                    let sharp = s.has_flake && s.holds(Truth::Yields(Tool::Flake, Thing::Grass));
                    Action::Extract(if sharp { Tool::Flake } else { Tool::Hand }, Thing::Grass, hex)
                }
                Item::Cane => {
                    let axe = s.has_axe && s.holds(Truth::Yields(Tool::Axe, Thing::Bamboo));
                    Action::Extract(if axe { Tool::Axe } else { Tool::Flake }, Thing::Bamboo, hex)
                }
                Item::Pelt => Action::PickUp(hex),
                Item::Cube(Matter::Turf) => Action::Extract(Tool::Hand, Thing::Turf, hex),
                Item::Cube(Matter::Clay) => Action::Extract(Tool::Hand, Thing::Clay, hex),
                Item::Cube(Matter::Brick) => return None,
                Item::Stew(_)
                | Item::Brew(_)
                | Item::Oil
                | Item::Lamp
                | Item::Char
                | Item::Water
                | Item::Herb(_)
                | Item::Sheaf(_) => {
                    return None;
                }
            })],
            Goal::Probe(_, Thing::Billet, _) => vec![Fact::Done(Action::Hew(1))],
            Goal::Probe(_, Thing::Cane, _) => vec![Fact::Done(Action::Lash)],
            Goal::Shift(hex) => vec![Fact::Done(Action::Shift(hex))],
            Goal::Twist if self.fiber_ready() => vec![Fact::Done(Action::Ply)],
            Goal::Probe(_, Thing::Fiber, _) | Goal::Twist => vec![Fact::Done(Action::Twist)],
            Goal::Bind => vec![Fact::Done(Action::Bind)],
            Goal::Stretch => vec![Fact::Done(Action::Stretch)],
            Goal::Join(id) => {
                let lead = self.person(id)?;
                let (surface, ..) = lead.drumming()?;
                let mut taken = vec![surface];
                // Третий ищет себе ещё один голос.
                let others = self.settlers.iter().filter(|o| o.id != s.id && o.goal == goal);
                taken.extend(others.filter_map(|o| o.drumming().map(|d| d.0)));
                vec![Fact::Beside(Who::Person(id)), Fact::Done(Action::Drum(self.spare_surface(s, &taken)))]
            }
            Goal::Alone => vec![Fact::Near(self.lonely_spot(s)?, 0), Fact::Done(Action::Brood)],
            Goal::Encore(id) => vec![Fact::Done(Action::Encore(id))],
            Goal::Chant(id) => {
                self.person(id)?.drumming()?;
                vec![Fact::Beside(Who::Person(id)), Fact::Done(Action::Chant(id))]
            }
            Goal::Lull(id) => vec![Fact::Beside(Who::Person(id)), Fact::Done(Action::Lull(id))],
            Goal::Recall(id) => self.in_the_ring(s, Action::Recall(id)),
            Goal::Tale(id) => self.in_the_ring(s, Action::Tale(id)),
            Goal::Whittle => vec![Fact::Done(Action::Whittle)],
            Goal::Lay(hex) => {
                let (matter, n) = self.cubes_for(s, hex)?;
                vec![Fact::Done(Action::Lay(matter, n, hex))]
            }
            Goal::Till(hex) => vec![Fact::Done(Action::Till(hex))],
            Goal::Fence(hex) => vec![Fact::Done(Action::Fence(hex, self.fence_of_cane(s)))],
            Goal::Bait(id) => {
                let (item, n) = self.bait_for(s)?;
                vec![Fact::Holding(item, n), Fact::Done(Action::Bait(self.bait_spot(id)?))]
            }
            Goal::Scratch(id) => {
                let (at, gift) = self.scratch_offer(s, id)?;
                let hold = gift.map(|item| Fact::Holding(item, 1));
                hold.into_iter().chain([Fact::Near(at, 1), Fact::Done(Action::Scratch(id))]).collect()
            }
            Goal::Rout(id) => {
                let (at, reach, fire) = self.rout_from(s, id)?;
                let last = if fire { Fact::Near(at, reach) } else { Fact::Done(Action::Knock) };
                let first = if fire { Fact::TorchLit } else { Fact::Near(at, reach) };
                vec![first, last]
            }
            Goal::Sow(hex) => vec![Fact::Done(Action::Sow(self.seed_for(s)?, hex))],
            Goal::Line => {
                vec![Fact::Done(Action::Put(Item::Cube(Matter::Brick), self.bricks_for(s), Into::Hearth))]
            }
            Goal::Raise(hex) => {
                vec![Fact::Done(Action::Put(Item::Cube(Matter::Brick), self.kiln_bricks(s), Into::Kiln(hex)))]
            }
            Goal::Char(hex) if self.smoke() == Smoke::Gone && self.mound().is_some() => {
                vec![Fact::Done(Action::Unearth(hex))]
            }
            Goal::Char(hex) => {
                let (item, n) = self.mound_load(s)?;
                vec![Fact::Done(Action::Put(item, n, Into::Mound(hex)))]
            }
            Goal::Dry => {
                let (item, n) = self.fruit_to_dry(s)?;
                vec![Fact::Done(Action::Put(item, n, Into::Rack))]
            }
            Goal::Ferment => {
                let (item, n) = self.fruit_to_brew(s)?;
                vec![Fact::Done(Action::Put(item, n, Into::Vat))]
            }
            Goal::Broach(slot) => vec![Fact::Done(Action::Broach(slot))],
            Goal::Drum => vec![Fact::Done(Action::Drum(self.surface(s)))],
            Goal::Quaff => vec![Fact::Done(Action::Quaff(self.cup()?))],
            Goal::TakeDown(slot) => vec![Fact::Done(Action::TakeDown(slot))],
            Goal::Soak(_) | Goal::Unsoak => self.soak_steps(s, goal)?,
            Goal::Steep(..) | Goal::Bend => self.supple_steps(s, goal)?,
            Goal::Paint(canvas) => self.paint_steps(s, canvas)?,
            Goal::Hoard(_) | Goal::Unhoard(_) => self.hoard_steps(s, goal)?,
            Goal::Dump(hex) => {
                let (item, n) = self.rot_to_dump(s)?;
                vec![Fact::Done(Action::Put(item, n, Into::Soil(hex)))]
            }
            Goal::Press => {
                let (fruit, n) = self.fat_fruit(s)?;
                vec![Fact::Done(Action::Press(fruit, n))]
            }
            Goal::Lamp => vec![Fact::Done(Action::Lamp)],
            Goal::Mould => vec![Fact::Done(Action::Mould)],
            Goal::Forge => vec![Fact::Done(Action::Forge)],
            Goal::Stoke => vec![Fact::Done(Action::Stoke)],
            Goal::Haft => vec![Fact::Done(Action::Haft)],
            Goal::Refit(piece, hex, make) => vec![Fact::Done(Action::Refit(piece, hex, make))],
            Goal::Span(hex, deck) => vec![Fact::Done(Action::Span(hex, deck))],
            Goal::Hoist(hex) => vec![Fact::Done(Action::Hoist(hex))],
            Goal::Harden => vec![Fact::Done(Action::Harden)],
            Goal::Probe(tool, thing, hex) => vec![Fact::Done(Action::Extract(tool, thing, hex))],
            Goal::Fell(hex) => vec![Fact::Done(Action::Extract(Tool::Axe, Thing::Trunk, hex))],
            Goal::Sniff(fruit) => vec![Fact::Done(Action::Sniff(fruit))],
            Goal::Rub(item) => vec![Fact::Done(Action::Rub(item))],
            Goal::Burn(item) => vec![Fact::Done(Action::Put(item, 1, Into::Lamp(self.yard.pos)))],
            Goal::Warm => vec![Fact::Done(Action::WarmUp)],
            Goal::Drink(hex) => vec![Fact::Done(Action::Drink(hex))],
            Goal::Sip => vec![Fact::Done(Action::Sip)],
            Goal::Wash(at) => vec![Fact::Done(Action::Wash(at))],
            Goal::Boil(_) if self.crock().is_none() || self.yard.pot.is_some() => return None,
            Goal::Boil(hex) => {
                let pour = Fact::Done(Action::Put(Item::Water, 1, Into::Pot));
                let mut steps = match () {
                    _ if self.yard.water => vec![],
                    _ if s.carried(Item::Water) > 0 => vec![pour],
                    _ => vec![Fact::Done(Action::Scoop(self.vessel(s)?, hex)), pour],
                };
                steps.push(Fact::Done(Action::Boil));
                steps
            }
            Goal::Dress(wear) => vec![Fact::Done(Action::PutOn(wear))],
            Goal::Air(wear) => vec![Fact::Done(Action::Air(wear))],
            Goal::Talk(talk, id) => vec![Fact::Done(Action::Talk(talk, id))],
            Goal::Pastime(p) if PASTIMES[p as usize].place == Place::Seat => {
                vec![Fact::Near(self.seat_for(s)?, 0), Fact::Done(Action::Pastime(p))]
            }
            Goal::Pastime(p) => vec![Fact::Done(Action::Pastime(p))],
            Goal::Gathering => {
                let place = match self.seat_for(s).or_else(|| self.place_by_fire(s)) {
                    Some(seat) => Fact::Near(seat, 0),
                    None => Fact::Near(self.yard.pos, 2),
                };
                // С ношей в руках не сидят.
                vec![Fact::HandsFree, place, Fact::Done(Action::Linger)]
            }
            Goal::Fight(id) => {
                // Друга отбивают факелом и с ношей под мышкой: относить её некогда.
                let urgent = s.torch > 0 && self.shades.iter().any(|x| x.id == id && x.grip.is_some());
                let free = (!urgent).then_some(Fact::HandsFree);
                free.into_iter().chain([Fact::Done(Action::Strike(id))]).collect()
            }
            Goal::Catch(id) => vec![Fact::Done(Action::Seize(id))],
            Goal::Haul(id) => vec![Fact::Done(Action::Haul(id))],
            Goal::Fan => vec![Fact::Done(Action::Fan)],
            Goal::Struggle => vec![Fact::Done(Action::Struggle)],
            Goal::Help(id) => {
                // К схваченному бегут с тем огнём, что в руке, если его хватит и на дорогу назад.
                let there = self.person(id)?.pos;
                let lit = self.gripped(id).is_some() && s.torch > self.way_back(there);
                let torch = (!lit).then_some(Fact::TorchLit);
                torch.into_iter().chain([Fact::Beside(Who::Person(id))]).collect()
            }
            Goal::Track(id) => vec![Fact::TorchLit, Fact::HandsFree, Fact::Done(Action::Trace(id))],
            Goal::Retrieve(id) => vec![Fact::TorchLit, Fact::HandsFree, Fact::Done(Action::Bear(id))],
            Goal::Unmount(hex) => {
                // К погасшей лампе идут уже во тьму.
                let dark = self.lamps.iter().find(|l| l.pos == hex)?.fuel == 0.0;
                let torch = dark.then_some(Fact::TorchLit);
                torch.into_iter().chain([Fact::HandsFree, Fact::Done(Action::Unmount(hex))]).collect()
            }
            Goal::Glean(hex) => vec![Fact::Done(Action::Glean(hex))],
            // Уходя насовсем, дрова и огонь берут из дома.
            Goal::Kindle(hex) => {
                let (item, n) = self.armload(s)?;
                vec![Fact::Holding(item, n), Fact::TorchLit, Fact::Done(Action::Kindle(hex))]
            }
            Goal::Move(fire) => {
                let load = self.move_load(s, fire).map(|(item, n)| Fact::Holding(item, n));
                // Свет двух костров сошёлся — идут и без факела.
                let lit = self.lit_around(fire, u32::MAX).contains(&s.pos);
                let torch = (!lit).then_some(Fact::TorchLit);
                load.into_iter().chain(torch).chain([Fact::Done(Action::Settle(fire))]).collect()
            }
            Goal::Visit(id) => {
                let fire = self.person(id)?.hearth;
                let torch = (!self.lit_around(fire, u32::MAX).contains(&s.pos)).then_some(Fact::TorchLit);
                torch.into_iter().chain([Fact::Near(fire, 2), Fact::Done(Action::Apologize(id))]).collect()
            }
            Goal::Heed(hex) => {
                let free = (self.is_safe(s.pos) && s.carry.is_some()).then_some(Fact::HandsFree);
                let torch = (!self.is_safe(hex)).then_some(Fact::TorchLit);
                free.into_iter().chain(torch).chain([Fact::Done(Action::Attend(hex))]).collect()
            }
            Goal::Plead(way) => vec![Fact::Done(Action::Plead(way))],
            Goal::Complain(id) => vec![Fact::Done(Action::Complain(id))],
            Goal::PutBy(herb) => {
                let held = s.carried(Item::Herb(herb));
                let cull = if held > 0 { None } else { Some(Action::Cull(herb, self.herb_near(s, herb)?)) };
                let n = if held > 0 { held } else { crate::herb::SPRIGS };
                let put = Action::Put(Item::Herb(herb), n, self.herb_place(s));
                cull.into_iter().chain([put]).map(Fact::Done).collect()
            }
            Goal::Sink(_) | Goal::Stow(_) | Goal::Cover | Goal::Smother => {
                vec![Fact::Done(self.larder_step(s, goal)?)]
            }
            Goal::Cast(bell) => vec![Fact::Done(Action::Cast(bell))],
            Goal::Rig(hex) => vec![Fact::Done(Action::Rig(hex))],
            Goal::Bestow(id) => vec![Fact::Done(Action::Bestow(id))],
            Goal::Dedicate(hex) => vec![Fact::Done(Action::Dedicate(hex))],
            Goal::Hang(herb) => {
                let n = (self.stock(Item::Herb(herb)) + s.carried(Item::Herb(herb))).min(crate::herb::SPRIGS);
                vec![Fact::Done(Action::Put(Item::Herb(herb), n, Into::Line))]
            }
            Goal::Show(id, herb, ail) => {
                vec![Fact::Holding(self.herb_item(s, herb)?, 1), Fact::Done(Action::Show(id, herb, ail))]
            }
            Goal::Consult(id) => vec![Fact::Done(Action::Consult(id))],
            Goal::Offer(item, hex) => vec![Fact::Done(Action::Offer(item, hex))],
            Goal::Shout => vec![Fact::Done(Action::Shout)],
            Goal::Watch(post) => {
                vec![Fact::HandsFree, Fact::Near(post, 0), Fact::Done(Action::Peer), Fact::Done(Action::Knock)]
            }
            Goal::Drive(post) => {
                vec![Fact::HandsFree, Fact::Near(post, 0), Fact::Done(Action::Knock)]
            }
            // За ушедшим во тьму — только с огнём.
            Goal::Rouse(id) if !self.is_safe(self.person(id)?.pos) => {
                vec![Fact::TorchLit, Fact::Done(Action::Rouse(id))]
            }
            Goal::Rouse(id) | Goal::Relieve(id) => vec![Fact::Done(Action::Rouse(id))],
            Goal::Bury(id, hex) => vec![Fact::Done(Action::Carve(id, hex))],
            Goal::Mourn(id) => {
                let grave = self.fallen_by_id(id)?.grave?;
                let place = self.place_by(s, grave).map_or(Fact::Near(grave, 2), |h| Fact::Near(h, 0));
                // С ношей к столбику не приходят.
                vec![Fact::HandsFree, place, Fact::Done(Action::Remember(id))]
            }
            Goal::Inscribe(hex) => vec![Fact::Done(Action::Inscribe(hex))],
            Goal::Read(hex) => vec![Fact::Done(Action::Read(hex))],
            Goal::Quarrel(id) => vec![Fact::Done(Action::Confront(id))],
            Goal::Amend(id) => vec![Fact::Done(Action::Apologize(id))],
            Goal::Mediate(id, other) => vec![Fact::Done(Action::Persuade(id, other))],
            Goal::Comfort(id) => vec![Fact::Done(Action::Comfort(id))],
            Goal::Cure(id, ail, remedy) => {
                let get = match remedy {
                    Remedy::Chant => Fact::HandsFree,
                    Remedy::Herb(h) => match self.herb_item(s, h) {
                        Some(item) => Fact::Holding(item, 1),
                        None => Fact::Done(Action::Cull(h, self.herb_near(s, h)?)),
                    },
                };
                let by = (id != s.id).then_some(Fact::Beside(Who::Person(id)));
                [get].into_iter().chain(by).chain([Fact::Done(Action::Cure(id, ail, remedy))]).collect()
            }
            Goal::Nurse(id, aid) => {
                let help = Fact::Done(Action::Nurse(id, aid));
                match aid.source() {
                    Some(None) => vec![Fact::Done(Action::Ladle), help],
                    Some(Some(hex)) => vec![Fact::Done(Action::Scoop(self.vessel(s)?, hex)), help],
                    None => {
                        let o = self.person(id)?;
                        vec![Fact::HandsFree, Fact::Near(o.pos, 1), help]
                    }
                }
            }
            Goal::Feed(id) | Goal::Treat(id) => {
                vec![Fact::Holding(self.treat_of(s, id, goal)?, 1), Fact::Done(Action::Give(id))]
            }
            Goal::Coax(id) => {
                let (at, reach) = self.coax_reach(s, id)?;
                vec![Fact::Holding(self.lure_for(s)?, 1), Fact::Near(at, reach), Fact::Done(Action::Coax(id))]
            }
            Goal::Shoo(id) => vec![Fact::Done(Action::Shoo(id))],
            Goal::Yield(id) => vec![Fact::Near(self.way_off(s, id)?, 0)],
            Goal::Break(kind) => {
                let alone = (kind == Outburst::Leave).then(|| self.lonely_spot(s)).flatten();
                alone.map(|h| Fact::Near(h, 0)).into_iter().chain([Fact::Done(Action::Break(kind))]).collect()
            }
            Goal::Stray(_) => {
                let (spell, to) = s.spell?;
                vec![Fact::Done(Action::Stray(spell, to))]
            }
            Goal::Explore(item, hex) => {
                // Перед дорогой выкапывают гнилушку, которую вырастили сами.
                let glow = self.glow_to_take(s).map(|h| Fact::Done(Action::Unhoard(h)));
                glow.into_iter().chain([Fact::Done(Action::Search(item, hex))]).collect()
            }
            Goal::Beckon(hex) => vec![Fact::Near(hex, 0), Fact::Done(Action::Beckon)],
            Goal::Rally(_) => vec![Fact::Done(Action::Rally)],
            Goal::Back(id) => vec![Fact::TorchLit, Fact::Done(Action::Cover(id))],
            Goal::Escort(id) => vec![Fact::Beside(Who::Person(id))],
            Goal::Refuel(hex) | Goal::Tend(hex) => {
                let lamp = self.lamps.iter().find(|l| l.pos == hex)?;
                if lamp.oil {
                    let have = self.stock(Item::Oil).max(s.carried(Item::Oil)).min(Item::Oil.fits(s.free_hands()));
                    let n = ((lamp.capacity() - lamp.fuel) / OIL_FIRE) as u32;
                    return Some(vec![Fact::Done(Action::Put(Item::Oil, n.min(have).max(1), Into::Lamp(hex)))]);
                }
                let (cut, n) = self.fuel_for(s, lamp.capacity() - lamp.fuel)?;
                vec![Fact::Done(Action::Put(Item::Wood(cut), n, Into::Lamp(hex)))]
            }
            Goal::Build(hex) => {
                let item = if self.lamp_to_place(s) { Item::Lamp } else { Item::Wood(Cut::Stick) };
                vec![Fact::Done(Action::Build(item, hex))]
            }
            Goal::Furnish(Piece::Bed, hex) => vec![Fact::Done(Action::Stuff(hex))],
            Goal::Furnish(piece, hex) => vec![Fact::Done(Action::Craft(piece, hex))],
            Goal::Flee => {
                let haven = self.haven_for(s);
                vec![haven.map_or(Fact::Near(self.yard.pos, 1), |h| Fact::Near(h, 0))]
            }
        })
    }

    fn satisfy(&self, fact: Fact, sketch: &mut Sketch) -> Option<()> {
        let fact = match fact {
            Fact::Fired => {
                let fire = self.furnace().map_or(Fact::Hot, |k| Fact::KilnLit(k.pos));
                if !sketch.coaling {
                    return self.satisfy(fire, sketch);
                }
                self.satisfy(fire, sketch)?;
                Fact::Coaled(self.furnace()?.pos)
            }
            Fact::ByForge => Fact::Near(self.forge_place(), 1),
            Fact::ByStoke => Fact::Near(self.yard.pos, 1),
            other => other,
        };
        let already = match fact {
            Fact::Sewn(wear) => self.has_sewn(wear),
            Fact::Beside(who) => {
                let at = self.whereabouts(who)?;
                // Через стол разговаривают не вставая.
                let seated = self.is_bench(at) && self.is_bench(sketch.pos);
                sketch.slack == 0 && at.distance(sketch.pos) <= if seated { 2 } else { 1 }
            }
            _ => false,
        };
        if already || sketch.holds(fact) {
            return Some(());
        }
        let action = self.way_to(fact, sketch)?;
        for need in action.needs(self.yard.pos) {
            self.satisfy(need, sketch)?;
        }
        sketch.apply(action);
        Some(())
    }

    /// Палкой ветки сбивают быстрее, если об этом знают и палка под рукой.
    fn stick_tool(&self, s: &Settler) -> Tool {
        let at_hand = s.has_stick || (s.pos.distance(self.yard.pos) <= 6 && self.stock(Item::Wood(Cut::Stick)) > 4);
        let knows = s.holds(Truth::Yields(Tool::Stick, Thing::Tree));
        if at_hand && knows && self.is_safe(s.pos) | s.has_stick { Tool::Stick } else { Tool::Hand }
    }

    /// Ближняя скала, до которой можно дойти по свету.
    pub(crate) fn nearest_rock(&self, from: Hex) -> Option<Hex> {
        self.nearest_cliff(from, Thing::Rock)
    }

    pub(crate) fn nearest_cliff(&self, from: Hex, thing: Thing) -> Option<Hex> {
        let near = self.reachable(from, false);
        let rock = |h: &Hex| self.tiles.get(h).and_then(Thing::at) == Some(thing);
        let spots = near.iter().flat_map(|(h, &d)| h.neighbors().map(|n| (d, n))).filter(|(_, n)| rock(n));
        spots.min_by_key(|&(d, n)| (d, n.q, n.r)).map(|s| s.1)
    }

    /// Каким действием добиться состояния.
    fn way_to(&self, fact: Fact, sketch: &Sketch) -> Option<Action> {
        Some(match fact {
            Fact::Near(to, reach) => Action::Go { to, reach },
            Fact::Holding(item, n) if self.stock(item) >= n => self.fetch(item, n),
            Fact::Holding(Item::Wood(Cut::Plank), n) if sketch.joiner => Action::Hew(n),
            Fact::Holding(Item::Cube(Matter::Brick), n) if sketch.baker => Action::Bake(n),
            Fact::Holding(..) => return None,
            Fact::Armed(Tool::Stone) => Action::Extract(Tool::Hand, Thing::Rock, self.nearest_rock(sketch.pos)?),
            Fact::Armed(Tool::Flake) if sketch.chipper => {
                Action::Extract(Tool::Stone, Thing::Rock, self.nearest_rock(sketch.pos)?)
            }
            Fact::Armed(Tool::Axe) if sketch.binder => Action::Bind,
            Fact::Armed(Tool::Adze) if sketch.hafter => Action::Haft,
            Fact::Armed(Tool::Wedge) if sketch.carver => Action::Whittle,
            Fact::Bladed if sketch.smith => Action::Forge,
            Fact::Bladed => return None,
            Fact::Nugget if sketch.prospector => {
                Action::Extract(Tool::Stone, Thing::Vein, self.nearest_lode(sketch.who, sketch.pos, false)?)
            }
            Fact::Coal if sketch.prospector => {
                Action::Extract(Tool::Stone, Thing::Vein, self.nearest_lode(sketch.who, sketch.pos, true)?)
            }
            Fact::Molten if sketch.prospector => {
                Action::Extract(Tool::Stone, Thing::Vein, self.nearest_soft(sketch.who, sketch.pos)?)
            }
            Fact::Coal | Fact::Molten => return None,
            Fact::Nugget => return None,
            Fact::Armed(Tool::Stick) if self.stock(Item::Wood(Cut::Stick)) > 0 => Action::Arm,
            Fact::Armed(_) => return None,
            // Размокшее волокно уже ждёт у костра.
            Fact::Roped if sketch.twister && self.fiber_ready() => Action::Ply,
            Fact::Roped if sketch.twister => Action::Twist,
            Fact::Roped => return None,
            Fact::HandsFree => {
                let (item, n) = sketch.carry?;
                Action::Put(item, n, Into::Stock)
            }
            Fact::TorchLit if !sketch.knows_torch => return None,
            Fact::TorchLit => Action::LightTorch,
            Fact::TorchOut => Action::DouseTorch,
            Fact::PotFilled => {
                let (item, n) = sketch.recipe?;
                Action::Put(item, n, Into::Pot)
            }
            Fact::FireStoked | Fact::Hot => {
                // На слабом огне не сваришь: сперва его раздувают.
                if !sketch.hot {
                    let lack = STEADY + 3.0 - self.fire().fuel;
                    let (cut, n) = self.fuel_for(sketch.who, lack)?;
                    return Some(Action::Put(Item::Wood(cut), n, Into::Lamp(self.yard.pos)));
                }
                let have = |cut: &Cut| self.stock(Item::Wood(*cut)) > 0;
                let cut = [Cut::Stick, Cut::Billet].into_iter().find(have)?;
                Action::Put(Item::Wood(cut), 1, Into::Lamp(self.yard.pos))
            }
            Fact::KilnLit(hex) => {
                let (cut, n) = self.fuel_for(sketch.who, FIREBOX_LOAD)?;
                Action::Put(Item::Wood(cut), n, Into::Kiln(hex))
            }
            Fact::Coaled(hex) => Action::Put(Item::Char, 1, Into::Kiln(hex)),
            Fact::Fired | Fact::ByForge | Fact::ByStoke => return None,
            Fact::Sewn(wear) => Action::Sew(wear),
            Fact::Beside(who) => Action::Approach(who),
            Fact::Done(action) => action,
        })
    }

    /// Куда бежать из темноты. Светлый островок, с которого не дойти до костра,
    /// хуже костра, если тот не слишком далеко.
    pub(crate) fn haven(&self, from: Hex) -> Option<Hex> {
        self.refuge(from, ISLAND_PENALTY)
    }

    /// Кто голоден, тому островок не дом: чем сильнее нужда, тем дальше готовы бежать к костру.
    pub(crate) fn haven_for(&self, s: &Settler) -> Option<Hex> {
        let near = self.haven(s.pos);
        let need = s.hunger.max(s.thirst) - 50.0;
        if need <= 0.0 || near.is_none_or(|h| self.around_fires().contains(&h)) {
            return near;
        }
        let home = self.refuge(s.pos, ISLAND_PENALTY + need as u32)?;
        let left = FEAR_MAX.saturating_sub(s.fear) * 9 / 10 / STEP_TICKS as u32;
        let steps =
            self.find_path(s, home, 0, true).map_or(u32::MAX, |p| p.iter().map(|&h| 1 + self.is_ford(h) as u32).sum());
        // Когда ждать дольше нельзя, бегут и без верной надежды.
        if steps <= left || s.hunger > 97.0 { Some(home) } else { near }
    }

    fn refuge(&self, from: Hex, island: u32) -> Option<Hex> {
        let home = self.around_fires();
        // Освещённая скала — тоже свет, но на неё не взобраться.
        let open = |h: &&Hex| self.tiles.get(h).is_some_and(|t| t.terrain.passable()) && !self.blocked(**h);
        // Считают шаги, а не расстояние: по прямой ближе может быть берег за озером.
        let steps = self.reachable(from, true);
        // Виденной дороги к костру нет, но между островком и домом может лежать одна чернота: через неё и пришли.
        let blind =
            if home.iter().any(|h| steps.contains_key(h)) { crate::HexMap::default() } else { self.gropable(from, 16) };
        let walk = |h: &Hex| {
            let unseen = || blind.get(h).copied().unwrap_or(2 * h.distance(from) + ISLAND_PENALTY);
            steps.get(h).copied().unwrap_or_else(unseen)
        };
        let cost = |h: &Hex| walk(h) + if home.contains(h) { 0 } else { island };
        self.safe.iter().filter(open).min_by_key(|h| (cost(h), h.q, h.r)).copied()
    }

    /// Светлое место подальше от остальных.
    fn lonely_spot(&self, s: &Settler) -> Option<Hex> {
        let gap = |h: Hex| self.settlers.iter().filter(|o| o.id != s.id).map(|o| o.pos.distance(h)).min().unwrap_or(0);
        let near = self.reachable(s.pos, false).into_keys();
        near.filter(|&h| h.distance(self.yard.pos) <= 6).max_by_key(|&h| (gap(h), h.q, h.r))
    }

    pub(crate) fn whereabouts(&self, who: Who) -> Option<Hex> {
        match who {
            Who::Person(id) => self.person(id).map(|p| p.pos),
            Who::Shade(id) => self.shades.iter().find(|s| s.id == id).map(|s| s.pos),
        }
    }

    /// Что этот человек стал бы есть: из рук, а потом то, что больше по душе.
    pub(crate) fn food_for(&self, s: &Settler) -> Option<Item> {
        let in_hands = s.carry.map(|c| c.0).filter(|&i| self.would_eat(s, i));
        in_hands.or_else(|| {
            if !self.is_safe(s.pos) {
                return None;
            }
            let liking = |item: Item| {
                // Целый арбуз на лёгкий голод — расточительство.
                let food = item.food()?;
                let filling = s.belief(food).map_or(45.0, |b| b.savour.satiety);
                let waste = (filling * self.power(item) - s.hunger).max(0.0) / 100.0;
                Some((item, self.esteem(s, food) + Self::thrift(item) - waste - self.reluctance(s, item)))
            };
            let stocked = Item::foods().filter(|&i| self.stock(i) > 0 && self.would_eat(s, i));
            stocked.filter_map(liking).max_by(|a, b| a.1.total_cmp(&b.1)).map(|best| best.0)
        })
    }
}
