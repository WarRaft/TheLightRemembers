//! Знания: что человек пробовал, что услышал и о чём догадывается.
//!
//! Общей для всех книги нет. Опыт лежит в голове того, кто его получил, и уходит
//! вместе с ним, если не успел разойтись в разговорах. О незнакомом судят по
//! сходству — цвету и форме — и поэтому нередко ошибаются.

use crate::fruit::{Food, Gift, Kind, Prep, Savour, State};
use crate::mound::CHAR_FIRE;
use crate::oil::OIL_FIRE;
use crate::sense::Rub;
use crate::soil::{LAYER, Matter};
use crate::wood::{BILLETS_PER_LOG, Cut};
use crate::{Item, Settler, Terrain, Tile, Value, World};

/// С какого расстояния видно, что у соседа получилось.
/// Насколько верят слуху — как самой близкой догадке.
const HEARSAY: f32 = 0.7;
/// Догадку слабее этой держат при себе: одной общей формы мало.
const WORTH_SAYING: f32 = 0.3;
/// Сколько горечи, по прикидке людей, уносит вода. Сколько на самом деле, решает мир.
const EXPECTED_LEACH: f32 = 0.6;

/// То, в чём человек уверен.
#[derive(Clone, Copy, Debug)]
pub struct Belief {
    pub food: Food,
    pub savour: Savour,
    /// Кто рассказал; `None` — свой опыт.
    pub told_by: Option<u32>,
    /// Узнано от того, кто ел сам, или на себе. Иначе это слух: за ним может
    /// стоять и чужой опыт, и просто чья-то догадка, а отличить их нельзя.
    pub sure: bool,
    /// Прочитано на резной доске.
    pub carved: bool,
}

/// Чем щупают мир. Всё, кроме рук, носят за поясом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Hand,
    Stick,
    Stone,
    /// Острый скол камня.
    Flake,
    /// Скол, привязанный к палке верёвкой.
    Axe,
    /// Тесло: металлическое лезвие на палке.
    Adze,
    /// Деревянный клин: его вгоняют в трещину камнем.
    Wedge,
}

impl Tool {
    pub const ALL: [Tool; 7] = [Tool::Hand, Tool::Stick, Tool::Stone, Tool::Flake, Tool::Axe, Tool::Adze, Tool::Wedge];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Hand => "рукой",
            Tool::Stick => "палкой",
            Tool::Stone => "камнем",
            Tool::Flake => "сколом",
            Tool::Axe => "топором",
            Tool::Adze => "теслом",
            Tool::Wedge => "клином",
        }
    }

    /// Придёт ли в голову пробовать это на таком. Острым не машут по воде и камню.
    pub(crate) fn tries(self, thing: Thing) -> bool {
        match self {
            // Жилу из скалы руками не выковырять, это видно сразу.
            _ if thing == Thing::Vein => self == Tool::Stone,
            Tool::Adze => false,
            Tool::Wedge => thing == Thing::Log,
            Tool::Flake => matches!(thing, Thing::Trunk | Thing::Log | Thing::Grass | Thing::Bamboo),
            Tool::Axe => matches!(thing, Thing::Trunk | Thing::Log | Thing::Bamboo),
            Tool::Stick | Tool::Stone => !matches!(thing, Thing::Clay | Thing::Turf),
            Tool::Hand => true,
        }
    }
}

/// То, к чему можно приложить руки. «Добывать» — один глагол на всё:
/// что из этого выйдет, узнают, только попробовав.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// Дерево, на котором ещё есть ветки.
    Tree,
    /// Голый ствол.
    Trunk,
    /// Бревно, лежащее на земле.
    Log,
    /// Полено: его обтёсывают у костра.
    Billet,
    /// Волокно: его скручивают у костра.
    Fiber,
    Grass,
    Rock,
    Water,
    /// Земля, с которой срезана или ещё не поднялась трава.
    Turf,
    Clay,
    /// Жила руды в скале.
    Vein,
    /// Стоящий бамбук.
    Bamboo,
    /// Срезанный: его связывают у костра.
    Cane,
}

impl Thing {
    pub const COUNT: usize = 13;
    /// То, что встречается под открытым небом.
    pub(crate) const WILD: [Thing; 10] = [
        Thing::Turf,
        Thing::Tree,
        Thing::Trunk,
        Thing::Log,
        Thing::Grass,
        Thing::Rock,
        Thing::Water,
        Thing::Clay,
        Thing::Vein,
        Thing::Bamboo,
    ];

    /// Что здесь можно тронуть. Плоды берут иначе, их не добывают.
    pub fn at(tile: &Tile) -> Option<Thing> {
        match tile.terrain {
            _ if tile.crop.is_some() => None,
            _ if tile.logs > 0 => Some(Thing::Log),
            Terrain::Tree if tile.sticks > 0 => Some(Thing::Tree),
            Terrain::Tree => Some(Thing::Trunk),
            Terrain::Grass if tile.lush() => Some(Thing::Grass),
            Terrain::Grass => Some(Thing::Turf),
            Terrain::Rock if tile.vein.is_some() => Some(Thing::Vein),
            Terrain::Rock => Some(Thing::Rock),
            Terrain::Bamboo if tile.lush() => Some(Thing::Bamboo),
            Terrain::Water => Some(Thing::Water),
            Terrain::Clay => Some(Thing::Clay),
            _ => None,
        }
    }

    /// Выйдет ли что-нибудь, если приложить к этому такой инструмент.
    pub fn yields_to(self, tool: Tool) -> bool {
        matches!(
            (tool, self),
            (
                Tool::Hand,
                Thing::Tree
                    | Thing::Log
                    | Thing::Fiber
                    | Thing::Cane
                    | Thing::Grass
                    | Thing::Rock
                    | Thing::Clay
                    | Thing::Turf
            ) | (Tool::Stick, Thing::Tree)
                | (Tool::Stone, Thing::Rock | Thing::Vein)
                | (Tool::Flake, Thing::Trunk | Thing::Grass | Thing::Bamboo)
                | (Tool::Axe, Thing::Trunk | Thing::Log | Thing::Bamboo)
                | (Tool::Adze, Thing::Billet)
                | (Tool::Wedge, Thing::Log)
        )
    }

    /// Что при этом окажется в руках.
    pub(crate) fn gives(self, tool: Tool) -> Option<(Item, u32)> {
        Some(match (tool, self) {
            (Tool::Hand, Thing::Tree) => (Item::Wood(Cut::Stick), 3),
            (Tool::Stick, Thing::Tree) => (Item::Wood(Cut::Stick), 6),
            (Tool::Hand, Thing::Log) => (Item::Wood(Cut::Log), 1),
            (Tool::Axe | Tool::Wedge, Thing::Log) => (Item::Wood(Cut::Billet), BILLETS_PER_LOG),
            (Tool::Flake, Thing::Trunk) => (Item::Wood(Cut::Bark), 3),
            (Tool::Hand, Thing::Grass) => (Item::Fiber, 2),
            (Tool::Flake, Thing::Grass) => (Item::Fiber, 4),
            (Tool::Flake, Thing::Bamboo) => (Item::Cane, 4),
            (Tool::Axe, Thing::Bamboo) => (Item::Cane, 6),
            (Tool::Hand, Thing::Clay) => (Item::Cube(Matter::Clay), LAYER),
            (Tool::Hand, Thing::Turf) => (Item::Cube(Matter::Turf), LAYER),
            _ => return None,
        })
    }

    /// С какого расстояния дотянуться: на скалу и в воду не встать.
    pub(crate) fn reach(self) -> u32 {
        matches!(self, Thing::Rock | Thing::Water | Thing::Vein) as u32
    }

    pub(crate) fn effort(self, tool: Tool) -> u32 {
        match (tool, self) {
            (Tool::Stone, Thing::Vein) => 120,
            // Клин вгоняют понемногу, вдвое дольше топора.
            (Tool::Axe, Thing::Trunk) | (Tool::Wedge, Thing::Log) => 90,
            (Tool::Stone, Thing::Rock) => 60,
            (Tool::Axe, Thing::Log) | (Tool::Flake, Thing::Bamboo) => 45,
            (Tool::Hand, Thing::Rock) => 45,
            (Tool::Hand | Tool::Stick, Thing::Tree) => 30,
            _ => 20,
        }
    }

    /// «Добывать — …»
    pub fn object(self) -> &'static str {
        match self {
            Thing::Tree => "из дерева",
            Thing::Trunk => "из ствола",
            Thing::Log => "из бревна",
            Thing::Billet => "из полена",
            Thing::Fiber => "из волокна",
            Thing::Grass => "из травы",
            Thing::Rock => "из скалы",
            Thing::Water => "из воды",
            Thing::Clay => "из глины",
            Thing::Turf => "из земли",
            Thing::Vein => "из жилы",
            Thing::Bamboo => "из зарослей",
            Thing::Cane => "из бамбука",
        }
    }

    /// «Палкой по …»
    pub fn struck(self) -> &'static str {
        match self {
            Thing::Tree => "по дереву",
            Thing::Trunk => "по стволу",
            Thing::Log => "по бревну",
            Thing::Billet => "по полену",
            Thing::Fiber => "по волокну",
            Thing::Grass => "по траве",
            Thing::Rock => "по скале",
            Thing::Water => "по воде",
            Thing::Clay => "по глине",
            Thing::Turf => "по земле",
            Thing::Vein => "по жиле",
            Thing::Bamboo => "по бамбуку",
            Thing::Cane => "по срезанному бамбуку",
        }
    }
}

/// То, что можно бросить в огонь.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fuel {
    Wood,
    Fiber,
    Cane,
    Pelt,
    Fruit,
    Rot,
    Dried,
    Stew,
    Oil,
    Brick,
    Char,
    Turf,
    /// Не горит, а каменеет.
    Clay,
}

impl Fuel {
    pub fn of(item: Item) -> Option<Fuel> {
        match item {
            Item::Wood(_) => Some(Fuel::Wood),
            Item::Fiber => Some(Fuel::Fiber),
            Item::Cane => Some(Fuel::Cane),
            Item::Pelt => Some(Fuel::Pelt),
            Item::Fruit(f) => Some(match f.state {
                State::Rotten => Fuel::Rot,
                State::Dried => Fuel::Dried,
                _ => Fuel::Fruit,
            }),
            Item::Stew(_) => Some(Fuel::Stew),
            Item::Oil => Some(Fuel::Oil),
            Item::Char => Some(Fuel::Char),
            Item::Cube(Matter::Brick) => Some(Fuel::Brick),
            Item::Cube(Matter::Turf) => Some(Fuel::Turf),
            Item::Cube(Matter::Clay) => Some(Fuel::Clay),
            Item::Lamp | Item::Brew(_) | Item::Water | Item::Herb(_) | Item::Sheaf(_) => None,
        }
    }

    /// Сколько огня в том, что не дрова: у дров это решает порода.
    pub(crate) fn fire(self) -> f32 {
        match self {
            Fuel::Fiber | Fuel::Cane => 0.2,
            Fuel::Dried => 0.3,
            Fuel::Oil => OIL_FIRE,
            Fuel::Char => CHAR_FIRE,
            _ => 0.0,
        }
    }
}

/// Простые истины о мире: вещь и её свойство. Кто не знает, тот так и не поступит.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Truth {
    /// Этого боятся все, ещё ничего не зная о мире.
    Vanishing,
    /// Без этого не берут факел и не ставят свет.
    FireParts,
    /// Без этого выходят во тьму без света, как в соседнюю комнату.
    DarkTakes,
    /// Что выходит, если добывать этим из этого.
    Yields(Tool, Thing),
    /// Палка, скол и верёвка, связанные вместе.
    Axe,
    /// Палка, заострённая сколом и обожжённая.
    Wedge,
    /// Руда, уголь и камень.
    Blade,
    /// Лезвие, палка и верёвка.
    Adze,
    /// Сырой горшок в огне.
    WetCracks,
    /// Сухой горшок в огне.
    DryHardens,
    /// Что выходит, если бросить в огонь.
    Burns(Fuel),
    /// Из плода в земле вырастает такой же.
    Sprouts,
    /// На тёмной земле растёт быстрее.
    RichSoil,
    /// Тёмная глина крепче.
    DenseClay,
    /// Шум будит спящих.
    NoiseWakes,
    /// В стороне от шума спится крепче.
    SleepApart,
    /// Когда спят все, шуметь некому.
    SleepTogether,
    /// Тень на свету исчезает, как человек во тьме.
    LightMelts,
    /// Кирпич копит жар.
    BrickHolds,
    /// Жирный плод в огне.
    FatBurns,
    /// Жирный плод под камнем.
    Press,
    /// Плошка, масло и фитиль.
    Lamp,
    /// Дерево, тлевшее без воздуха.
    Char,
    /// Лежалая еда.
    Rots,
    /// Плод, повисевший у костра.
    Dries,
    /// Гнилое в земле.
    Compost,
    /// Сладкая похлёбка, которая запенилась.
    Foams,
    /// Сладкое, нарочно поставленное бродить.
    Brew,
    /// Стук, который сложился.
    Beat,
    /// Горшок с натянутой кожей.
    Drum,
    /// Мокрая одежда холодит.
    WetChills,
    /// Лапти, снятые перед бродом, остаются сухими.
    Barefoot,
    /// Кашель и озноб проходят в тепле и покое.
    ColdPasses,
    /// От гнилого крутит живот.
    RotGripes,
    /// От стоячей воды тоже.
    StillGripes,
    /// А от кипячёной — нет.
    BoiledSafe,
    /// Грязная рана воспаляется.
    DirtFesters,
    /// Промытая заживает чисто.
    WashHeals,
    /// Усталая рука срывается, и режешься.
    TiredCuts,
    /// О ком заботятся, тот выздоравливает скорее.
    CareHeals,
    /// Пучок травы, высохший у огня, не вянет.
    HerbsKeep,
    /// Глина в глубине холодная: там и плоды полежат дольше.
    ClayCool,
    /// Похлёбка под крышкой киснет не так скоро.
    LidKeeps,
    /// Еда в дыму портится не так скоро.
    SmokeKeeps,
    /// Растёкшийся металл застывает, какой была ямка.
    Casts,
    /// Отливка, пустая внутри, звенит.
    Rings,
    /// Бубенец на краю двора выдаёт того, кто прошёл мимо.
    BellGuards,
    /// Что едко пахнет, то не к добру.
    NoseWarns,
    /// Что пахнет сладко, то и на вкус сладкое.
    NoseInvites,
    /// Твёрдый плод в воде размокает.
    Softens,
    /// Горечь и вред уходят из плода в воду.
    Leaches,
    /// Размокшее волокно вьётся легко, размокшая кора гнётся.
    SuppleFiber,
    SuppleBark,
    /// Мех и трава в земле истлевают.
    EarthEats,
    /// Глина и уголь лежат в земле, какими были.
    EarthSpares,
    /// Дерево в земле трухлявеет и светится.
    EarthGlows,
    /// Кора в земле не гниёт.
    BarkLasts,
    /// Плод в земле держится дольше.
    EarthKeeps,
    /// Сок и сажа с пальцев остаются на вещи следом.
    Marks,
    /// Краску на жиру вода не берёт.
    OilBinds,
    /// Что выходит, если растереть в пальцах.
    Rubs(Rub),
    /// Знак на коре хранит знание: письменность.
    Writing,
    /// У дерева одна тень, хотя огней много: это притаилась тень.
    Lurker,
    /// Бросили землю — и тени крупнее и чаще: брошенное кормит тьму.
    DarkFeeds,
    /// Тьма поглотила человека — и тени крупнее и чаще: поглощённый кормит тьму.
    TakenFeeds,
    /// За тенью в темноту не угнаться: она уводит от света.
    Lures,
    /// Где одна тень, там и другие: охотнику нужен кто-то с огнём.
    Pack,
    /// Борозда на земле: здесь кого-то утащили.
    Dragged,
    /// Огонёк лампы тень задувает легче, чем факел.
    LampFrail,
    /// Лампа горит дольше палки.
    LampLasts,
    /// Трухлявое бревно, которое светится само.
    Foxfire,
    /// Огонь можно развести и вдали от дома.
    Camp,
    /// Зверёк замер и юркнул в нору: рядом тень.
    BeastSenses,
    /// Зверёк зарывает плоды: так можно и с людской едой.
    BeastHoards,
    /// Что ест зверёк, то и людям годится. Верно не всегда.
    BeastTastes,
    /// Живот у зверька свой: предыдущее опровергнуто.
    BeastOwnGut,
    /// Еду, что лежит на виду, таскают.
    BeastSteals,
    /// Щетина у роюна дыбом: сейчас бросится.
    RooterBristles,
    /// Он приходит на гнилое.
    RooterRot,
    /// Огня он боится.
    RooterFire,
    /// И шума тоже, если таков этот мир.
    RooterDin,
    /// Зря он не роет: там клад, плод или посаженное.
    RooterFinds,
    /// Тронул плешивого зверя — зачесалось.
    BaldItches,
    /// Плешивеет он от гнилого.
    RotBalds,
    /// Взрыхлённая земля родит гуще.
    LooseGrows,
    /// За плетень ему не попасть.
    Wattle,
}

impl Truth {
    /// С чем приходят люди. Остальное придётся узнать на ощупь.
    pub const INBORN: [Truth; 2] = [Truth::Vanishing, Truth::FireParts];
    /// Без чего не выжить. Об этом рассказывают раньше всего остального.
    pub const VITAL: [Truth; 104] = [
        Truth::DarkTakes,
        Truth::Burns(Fuel::Wood),
        Truth::FireParts,
        Truth::Yields(Tool::Hand, Thing::Tree),
        Truth::Yields(Tool::Hand, Thing::Rock),
        Truth::Yields(Tool::Hand, Thing::Log),
        Truth::Yields(Tool::Stick, Thing::Tree),
        Truth::Yields(Tool::Hand, Thing::Grass),
        Truth::Yields(Tool::Stone, Thing::Rock),
        Truth::Yields(Tool::Hand, Thing::Fiber),
        Truth::Yields(Tool::Flake, Thing::Trunk),
        Truth::Wedge,
        Truth::Yields(Tool::Wedge, Thing::Log),
        Truth::Axe,
        Truth::Yields(Tool::Axe, Thing::Trunk),
        Truth::Yields(Tool::Axe, Thing::Log),
        Truth::Yields(Tool::Flake, Thing::Grass),
        Truth::Yields(Tool::Hand, Thing::Clay),
        Truth::Yields(Tool::Flake, Thing::Bamboo),
        Truth::Yields(Tool::Hand, Thing::Cane),
        Truth::LightMelts,
        Truth::NoiseWakes,
        Truth::SleepApart,
        Truth::SleepTogether,
        Truth::WetCracks,
        Truth::DryHardens,
        Truth::Yields(Tool::Hand, Thing::Turf),
        Truth::Sprouts,
        Truth::RichSoil,
        Truth::Burns(Fuel::Clay),
        Truth::DenseClay,
        Truth::Yields(Tool::Stone, Thing::Vein),
        Truth::Rots,
        Truth::Dries,
        Truth::Compost,
        Truth::Foams,
        Truth::Brew,
        Truth::Beat,
        Truth::Drum,
        Truth::Char,
        Truth::Blade,
        Truth::Adze,
        Truth::Yields(Tool::Adze, Thing::Billet),
        Truth::BrickHolds,
        Truth::FatBurns,
        Truth::Press,
        Truth::Lamp,
        Truth::WetChills,
        Truth::Barefoot,
        Truth::ColdPasses,
        Truth::RotGripes,
        Truth::StillGripes,
        Truth::BoiledSafe,
        Truth::DirtFesters,
        Truth::WashHeals,
        Truth::TiredCuts,
        Truth::CareHeals,
        Truth::HerbsKeep,
        Truth::ClayCool,
        Truth::LidKeeps,
        Truth::SmokeKeeps,
        Truth::BellGuards,
        Truth::Casts,
        Truth::Rings,
        Truth::NoseWarns,
        Truth::NoseInvites,
        Truth::Softens,
        Truth::Leaches,
        Truth::SuppleFiber,
        Truth::SuppleBark,
        Truth::EarthEats,
        Truth::EarthSpares,
        Truth::EarthGlows,
        Truth::BarkLasts,
        Truth::EarthKeeps,
        Truth::Marks,
        Truth::OilBinds,
        Truth::Rubs(Rub::Herb),
        Truth::Rubs(Rub::Fruit),
        Truth::Writing,
        Truth::Lurker,
        Truth::DarkFeeds,
        Truth::TakenFeeds,
        Truth::Lures,
        Truth::Pack,
        Truth::Dragged,
        Truth::LampFrail,
        Truth::LampLasts,
        Truth::Foxfire,
        Truth::Camp,
        Truth::BeastSenses,
        Truth::BeastOwnGut,
        Truth::BeastHoards,
        Truth::BeastSteals,
        Truth::BeastTastes,
        Truth::RooterBristles,
        Truth::RooterFire,
        Truth::RooterDin,
        Truth::RooterRot,
        Truth::RooterFinds,
        Truth::BaldItches,
        Truth::RotBalds,
        Truth::LooseGrows,
        Truth::Wattle,
    ];

    /// Узнали, что ничего не выйдет.
    pub fn futile(self) -> bool {
        match self {
            Truth::Yields(tool, thing) => !thing.yields_to(tool),
            Truth::Burns(fuel) => !matches!(fuel, Fuel::Wood | Fuel::Clay | Fuel::Fruit | Fuel::Oil | Fuel::Char),
            _ => false,
        }
    }

    /// Знание о том, что делают руками: в карточке оно рядом с секретами ремёсел.
    pub fn of_craft(self) -> bool {
        matches!(
            self,
            Truth::Axe
                | Truth::Wedge
                | Truth::Blade
                | Truth::Adze
                | Truth::WetCracks
                | Truth::DryHardens
                | Truth::DenseClay
                | Truth::BrickHolds
                | Truth::Press
                | Truth::Lamp
                | Truth::Char
                | Truth::Casts
                | Truth::Rings
                | Truth::Dries
                | Truth::Brew
                | Truth::Drum
                | Truth::LooseGrows
                | Truth::Wattle
                | Truth::Yields(Tool::Hand, Thing::Cane)
                | Truth::Burns(Fuel::Clay)
        )
    }

    /// Вещь и её свойство.
    pub fn label(self) -> (String, &'static str) {
        let (what, how) = match self {
            Truth::Vanishing => ("исчезнуть", "большая опасность"),
            Truth::FireParts => ("огонь", "разгоняет тьму"),
            Truth::DarkTakes => ("тьма", "исчезновение"),
            Truth::Yields(Tool::Hand, Thing::Tree) => ("дерево", "даёт палки"),
            Truth::Axe => ("палка, скол, верёвка", "топор"),
            Truth::Wedge => ("палка, скол, огонь", "клин"),
            Truth::Blade => ("руда, уголь, камень", "лезвие"),
            Truth::Adze => ("лезвие, палка, верёвка", "тесло"),
            Truth::Yields(Tool::Hand, Thing::Fiber) => ("волокно", "верёвка"),
            Truth::Yields(Tool::Hand, Thing::Clay) => ("глина", "мнётся в руках"),
            Truth::Yields(Tool::Hand, Thing::Turf) => ("земля", "копается руками"),
            Truth::Sprouts => ("плод в земле", "росток"),
            Truth::RichSoil => ("тёмная земля", "растёт быстрее"),
            Truth::DenseClay => ("тёмная глина", "крепче"),
            Truth::LightMelts => ("тень на свету", "тает"),
            Truth::BrickHolds => ("кирпич у огня", "копит жар"),
            Truth::FatBurns => ("жирный плод в огне", "вспыхивает"),
            Truth::Press => ("жирный плод под камнем", "масло"),
            Truth::Char => ("дрова под землёй", "уголь, жарче дров"),
            Truth::Lamp => ("плошка, масло, фитиль", "лампа"),
            Truth::NoiseWakes => ("шум", "будит спящих"),
            Truth::SleepApart => ("постель в стороне", "крепкий сон"),
            Truth::SleepTogether => ("сон всем разом", "никто не шумит"),
            Truth::Yields(Tool::Hand, Thing::Cane) => ("бамбук и верёвка", "крепкий каркас"),
            Truth::WetCracks => ("сырая глина в огне", "трескается"),
            Truth::DryHardens => ("сухая глина в огне", "горшок"),
            Truth::Yields(Tool::Hand, Thing::Grass) => ("трава", "даёт волокно"),
            Truth::Yields(Tool::Hand, Thing::Rock) => ("скала", "даёт камень"),
            Truth::Yields(Tool::Hand, Thing::Log) => ("бревно", "несут двумя руками"),
            Truth::Yields(tool, thing) => {
                let how = match (tool, thing) {
                    (Tool::Stick, Thing::Tree) => "больше палок",
                    (Tool::Stone, Thing::Rock) => "острый скол",
                    (Tool::Flake, Thing::Trunk) => "кора",
                    (Tool::Flake, Thing::Grass) => "больше волокна",
                    (Tool::Flake | Tool::Axe, Thing::Bamboo) => "лёгкие жерди",
                    (Tool::Axe, Thing::Trunk) => "брёвна",
                    (Tool::Axe | Tool::Wedge, Thing::Log) => "поленья",
                    (Tool::Adze, Thing::Billet) => "доска",
                    (Tool::Stone, Thing::Vein) => "кусок руды",
                    _ => "ничего не выходит",
                };
                return (format!("{} {}", tool.label(), thing.struck()), how);
            }
            Truth::Burns(Fuel::Wood) => ("палка", "горит и светит"),
            Truth::Burns(Fuel::Fiber) => ("трава", "вспыхивает и гаснет"),
            Truth::Burns(Fuel::Cane) => ("бамбук", "трещит и гаснет"),
            Truth::Burns(Fuel::Turf) => ("земля", "глушит огонь"),
            Truth::Burns(Fuel::Clay) => ("ком глины в огне", "кирпич"),
            Truth::Burns(Fuel::Pelt) => ("тёмный мех", "чадит и не горит"),
            Truth::Burns(Fuel::Fruit) => ("плод у огня", "сморщивается и сохнет"),
            Truth::Burns(Fuel::Rot) => ("гнилой плод", "воняет и не горит"),
            Truth::Burns(Fuel::Dried) => ("сушёный плод", "вспыхивает и гаснет"),
            Truth::Burns(Fuel::Stew) => ("похлёбка", "шипит и заливает огонь"),
            Truth::Burns(Fuel::Oil) => ("масло", "горит жарко"),
            Truth::Burns(Fuel::Brick) => ("кирпич", "краснеет и остывает"),
            Truth::Burns(Fuel::Char) => ("древесный уголь", "горит жарко и без дыма"),
            Truth::Rots => ("лежалая еда", "гниёт"),
            Truth::Dries => ("ломти плода у костра", "сохнут и не гниют"),
            Truth::Foams => ("сладкое, что запенилось", "веселит"),
            Truth::Beat => ("стук с повтором", "ритм"),
            Truth::Drum => ("горшок, мех и верёвка", "барабан"),
            Truth::Brew => ("сладкие плоды в бамбуке у огня", "бродят в брагу"),
            Truth::Compost => ("гниль в земле", "тёмная земля"),
            Truth::WetChills => ("мокрая одежда", "холодит"),
            Truth::Barefoot => ("лапти в руке вброд", "остаются сухими"),
            Truth::ColdPasses => ("кашель и озноб", "проходят в тепле и покое"),
            Truth::RotGripes => ("гнилая еда", "крутит живот"),
            Truth::StillGripes => ("стоячая вода", "крутит живот"),
            Truth::BoiledSafe => ("вода, что кипела", "живот не крутит"),
            Truth::DirtFesters => ("грязная рана", "краснеет и горит"),
            Truth::WashHeals => ("промытая рана", "заживает чисто"),
            Truth::TiredCuts => ("усталая рука", "срывается и режется"),
            Truth::HerbsKeep => ("пучок травы у огня", "сохнет и не вянет"),
            Truth::ClayCool => ("глина в глубине", "всегда холодная"),
            Truth::LidKeeps => ("похлёбка под крышкой", "киснет не так скоро"),
            Truth::SmokeKeeps => ("дым над едой", "гонит мух, и она лежит дольше"),
            Truth::Casts => ("мягкий металл в ямке", "застывает, какой была ямка"),
            Truth::Rings => ("отливка, пустая внутри", "звенит"),
            Truth::BellGuards => ("бубенец на краю двора", "выдаёт, кто идёт мимо"),
            Truth::NoseWarns => ("едкий запах", "не к добру"),
            Truth::NoseInvites => ("сладкий запах", "сладкий и на вкус"),
            Truth::Softens => ("твёрдый плод в воде", "размокает"),
            Truth::Leaches => ("горечь и вред плода", "уходят в воду"),
            Truth::SuppleFiber => ("волокно из воды", "вьётся легко"),
            Truth::SuppleBark => ("кора из воды", "гнётся и не трескается"),
            Truth::EarthEats => ("мех и трава в земле", "истлевают"),
            Truth::EarthSpares => ("глина и уголь в земле", "лежат, какими были"),
            Truth::EarthGlows => ("дерево в земле", "трухлявеет и светится"),
            Truth::BarkLasts => ("кора в земле", "не гниёт"),
            Truth::EarthKeeps => ("плод, зарытый в землю", "дольше не вянет"),
            Truth::Marks => ("цветная рука на вещи", "оставляет след"),
            Truth::OilBinds => ("краска с жиром", "вода её не берёт"),
            Truth::Rubs(Rub::Fruit) => ("растёртый плод", "красит пальцы"),
            Truth::Rubs(Rub::Herb) => ("растёртая трава", "пускает сок"),
            Truth::Rubs(Rub::Char) => ("растёртый уголь", "пачкает чёрным"),
            Truth::CareHeals => ("больной под присмотром", "выздоравливает скорее"),
            Truth::Writing => ("знак на коре", "хранит знание"),
            Truth::Lurker => ("одна тень у дерева", "там притаилась тень"),
            Truth::DarkFeeds => ("брошенная земля", "кормит тьму"),
            Truth::TakenFeeds => ("поглощённый тьмой", "кормит её"),
            Truth::Lures => ("погоня за тенью", "уводит от света"),
            Truth::Pack => ("где одна тень", "там и другие"),
            Truth::Dragged => ("борозда на земле", "кого-то утащили"),
            Truth::LampFrail => ("огонёк лампы", "тень задувает легко"),
            Truth::LampLasts => ("лампа в дороге", "горит дольше палки"),
            Truth::Foxfire => ("гнилушка", "светит без огня, руки свободны"),
            Truth::Camp => ("факел и охапка дров", "второй костёр в лесу"),
            Truth::BeastSenses => ("зверёк замер и юркнул в нору", "рядом тень"),
            Truth::BeastHoards => ("зверёк зарывает плоды", "и нам можно прятать в землю"),
            Truth::BeastTastes => ("что ест зверёк", "то и нам годится"),
            Truth::BeastOwnGut => ("живот у зверька свой", "ему можно, а нам не всё"),
            Truth::BeastSteals => ("еда на виду", "её таскают"),
            Truth::RooterBristles => ("щетина у зверя дыбом", "сейчас бросится"),
            Truth::RooterRot => ("куча гнилого", "на неё приходит зверь с рылом"),
            Truth::RooterFire => ("зверь с рылом", "боится огня"),
            Truth::RooterDin => ("звон и стук", "пугают зверя с рылом"),
            Truth::RooterFinds => ("где роет зверь", "там что-то есть"),
            Truth::BaldItches => ("зверь с рылом облез", "тронешь — зачешется рука"),
            Truth::RotBalds => ("зверь с рылом плешивеет", "это он от гнилого"),
            Truth::LooseGrows => ("рыхлая земля", "на ней растёт гуще"),
            Truth::Wattle => ("плетень", "зверю его не перейти"),
        };
        (what.into(), how)
    }
}

/// Откуда человек это знает.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Помнит с тех времён, о которых больше не помнит ничего.
    Before,
    Seen,
    Told(u32),
    /// Прочёл на доске, которую вырезал этот человек.
    Carved(u32),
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
    // Вода меняет вкус, но по сырому о замоченном ещё можно гадать, хоть и с оглядкой.
    let soaked = [a, b].iter().any(|f| f.prep == Prep::Soaked);
    features * if a.prep == b.prep || a.kind == b.kind && !soaked { 1.0 } else { 0.5 }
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

    /// Умеет ли зажечь факел: знает, что палка горит, а огонь разгоняет тьму.
    pub(crate) fn knows_torch(&self) -> bool {
        self.holds(Truth::FireParts) && self.holds(Truth::Burns(Fuel::Wood))
    }

    pub(crate) fn realize(&mut self, truth: Truth, source: Source) {
        if self.lacks(truth) {
            self.truths.push((truth, source));
        }
        if truth == Truth::BeastOwnGut {
            self.truths.retain(|t| t.0 != Truth::BeastTastes);
        }
    }

    /// Было бы это для него новостью. Того, что сам опроверг, уже не примет.
    pub(crate) fn lacks(&self, truth: Truth) -> bool {
        !self.holds(truth) && !(truth == Truth::BeastTastes && self.holds(Truth::BeastOwnGut))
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
        let faith = |b: &Belief| likeness(food, b.food) * if b.sure { 1.0 } else { HEARSAY };
        let key = |b: &Belief| (faith(b), -b.savour.force);
        // То, что сырым не съесть, о варёном и замоченном ничего не говорит, и наоборот.
        let telling = self.lore.iter().filter(|b| b.savour.edible || food.prep == Prep::Raw);
        let alike = *telling.max_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        })?;
        let faith = faith(&alike);
        (faith > 0.0).then_some(Guess { food, alike, faith })
    }

    /// Переубедит ли такой рассказ. Свой опыт чужими словами не перебить,
    /// а слух уступает тому, кто ел сам.
    pub(crate) fn convinced_by(&self, news: &Belief) -> bool {
        self.belief(news.food)
            .is_none_or(|b| !b.sure && news.told_by.is_none() && b.savour.gist() != news.savour.gist())
    }

    /// Догадка, которую не стыдно произнести вслух.
    fn surmise(&self, food: Food) -> Option<Guess> {
        self.guess(food).filter(|g| g.faith > WORTH_SAYING)
    }
}

impl World {
    /// Чего эта еда стоит в глазах человека; ниже нуля — есть не станет.
    pub(crate) fn esteem(&self, s: &Settler, food: Food) -> f32 {
        // Неизвестное манит смелых и пугает осторожных.
        let nerve = s.cares(Value::Daring) - s.cares(Value::Safety);
        // Твёрдое, как камень, и пробовать незачем.
        if food.prep == Prep::Raw && !s.tasted(food) && s.touch(food.kind).is_some_and(|t| t.tough) {
            return -0.6 + s.fancy(food.kind);
        }
        let unknown = 0.5 + 0.25 * nerve + if food.prep == Prep::Stewed { 0.2 } else { 0.0 };
        let whiff = s.whiff(food);
        let (savour, faith) = match (s.belief(food), s.guess(food)) {
            (Some(b), _) => {
                // Слову верят настолько, насколько верят человеку.
                let trust = b.told_by.map_or(1.0, |id| 0.75 + self.regard(s.id, id).trust / 400.0);
                (b.savour, if b.sure { trust } else { trust * HEARSAY })
            }
            // Кто знает, что горечь уходит в воду, ждёт от замоченного лучшего, чем от сырого.
            (None, Some(g))
                if food.prep == Prep::Soaked && g.alike.food.prep == Prep::Raw && s.holds(Truth::Leaches) =>
            {
                (g.alike.savour.steeped(EXPECTED_LEACH), g.faith)
            }
            (None, Some(g)) => (g.alike.savour, g.faith),
            (None, None) => return unknown + s.fancy(food.kind) + whiff,
        };
        faith * worth(s, &savour) + (1.0 - faith) * unknown + s.fancy(food.kind) + whiff
    }

    /// О какой еде первый мог бы рассказать второму. Начинают с самого важного,
    /// а когда знания кончились, делятся догадками.
    pub(crate) fn news_for(&self, from: &Settler, to: &Settler) -> Option<Belief> {
        let fresh = from.lore.iter().filter(|b| b.told_by != Some(to.id) && to.convinced_by(b));
        let weight = |b: &Belief| b.savour.force.abs() + b.savour.taste.abs() * 0.3;
        let known = fresh.max_by(|a, b| weight(a).total_cmp(&weight(b))).copied();
        known.or_else(|| self.larder().find_map(|food| self.hunch_for(from, to, food)))
    }

    /// Догадка первого, если у второго нет своей, не хуже.
    fn hunch_for(&self, from: &Settler, to: &Settler, food: Food) -> Option<Belief> {
        let hunch = from.surmise(food)?;
        let open = to.belief(food).is_none() && to.guess(food).is_none_or(|own| own.faith < hunch.faith);
        open.then_some(Belief { food, savour: hunch.alike.savour, told_by: None, sure: false, carved: false })
    }

    /// Лежит ли в запасе что-то, о чём стоило бы спросить.
    pub(crate) fn puzzled(&self, s: &Settler) -> bool {
        self.larder().any(|f| s.belief(f).is_none())
    }

    /// Что второй знает о загадках первого.
    pub(crate) fn answer_for(&self, asking: &Settler, knowing: &Settler) -> Option<Belief> {
        let riddles = || self.larder().filter(|&f| asking.belief(f).is_none());
        let known = riddles().find_map(|f| knowing.belief(f).copied());
        known.or_else(|| riddles().find_map(|f| self.hunch_for(knowing, asking, f)))
    }

    /// Виды еды в запасе, без размеров.
    pub fn larder(&self) -> impl Iterator<Item = Food> {
        Kind::all().flat_map(|kind| Prep::ALL.map(|prep| Food { kind, prep })).filter(|&food| {
            Item::foods().any(|item| item.food() == Some(food) && item.state() != State::Rotten && self.stock(item) > 0)
        })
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
        Truth::VITAL.into_iter().find(|&t| from.holds(t) && to.lacks(t))
    }

    /// Не так важно, но тоже знание: чего трогать незачем.
    pub(crate) fn trifle_for(&self, from: &Settler, to: &Settler) -> Option<Truth> {
        from.truths.iter().map(|t| t.0).find(|&t| to.lacks(t))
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
        let (food, savour) = (belief.food, belief.savour);
        let (hunch, sure) = (self.settlers[from].belief(food).is_none(), self.settlers[from].tasted(food));
        let s = &mut self.settlers[to];
        let pupil = s.name;
        let refuted = s.belief(food).is_some();
        s.lore.retain(|b| b.food != food);
        // «Наверное» до слушателя не доходит: запоминают само утверждение.
        s.lore.push(Belief { food, savour, told_by: Some(teacher), sure, carved: false });
        self.stats.taught += 1;
        self.stats.rumours += hunch as u32;
        self.log(match (hunch, refuted) {
            (true, _) => format!("{name} и {pupil}, догадка: {} = {}?", food.label(), savour.gist()),
            (_, true) => format!("{name} и {pupil}, слух неверен: {} = {}", food.label(), savour.label()),
            _ => format!("{name} и {pupil}, о еде: {} = {}", food.label(), savour.label()),
        });
    }
}

/// Чего стоит такая еда этому человеку сейчас.
fn worth(s: &Settler, savour: &Savour) -> f32 {
    if !savour.edible {
        return -0.6;
    }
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
