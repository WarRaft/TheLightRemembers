use std::collections::{HashMap, VecDeque};

use crate::fruit::State;
use crate::fruit::{self, Crop, Law};
use crate::lore::{Source, Truth};
use crate::oil::OIL_BURN;
use crate::ore::Ores;
use crate::settler::{NAMES, TORCH_TICKS, Trait};
use crate::soil::{self, Earth};
use crate::tide::Sea;
use crate::vigil::Watch;
use crate::wood::{Breed, Cut, Heat};
use crate::yard::Yard;
use crate::{Aspect, Chore, Cube, Lode, Matter, Pursuit, sleep};
use crate::{
    Fallen, Fruit, Furniture, Hex, HexMap, HexSet, Item, Kind, Regard, Settler, Shade, Tablet, Terrain, Wear, noise,
    terrain,
};

pub const TICKS_PER_SECOND: u32 = 10;
/// Сколько тиков тьма ещё помнит гекс, с которого ушёл свет.
pub const MEMORY_TICKS: u64 = 20 * TICKS_PER_SECOND as u64;
pub const GROWTH_MAX: u8 = 100;
/// Сколько порций похлёбки выходит из горшка.
pub(crate) const STEW_PER_POT: u32 = 3;
/// С огня слабее этого факел не зажигают.
pub(crate) const TORCH_MIN_FUEL: f32 = 3.0;
/// Докуда достаёт полный круг костра.
const HOME_RANGE: u32 = 9;
pub(crate) const STEP_TICKS: u64 = 5;

const THINK_TICKS: u64 = 10;
const START_PEOPLE: usize = 3;
const START_STICKS: i64 = 32;
const MAX_PEOPLE: usize = 5;

#[derive(Clone, Debug)]
pub struct Tile {
    pub terrain: Terrain,
    /// Густота травы или спелость куста. Растёт только на свету.
    pub growth: u8,
    /// Тик, в который гекс погрузился во тьму; `None` — освещён.
    pub dark_since: Option<u64>,
    /// Мех, оставшийся от рассеянных теней.
    pub pelts: u32,
    pub crop: Option<Crop>,
    /// Росток: ещё ни разу не плодоносил.
    pub young: bool,
    /// Выросло из брошенного или посаженного.
    pub(crate) sown: bool,
    /// Кто посадил и пел ли при этом.
    pub(crate) sower: Option<(u32, bool)>,
    /// Порода дерева, которое здесь растёт или могло бы вырасти.
    pub breed: Breed,
    /// Сколько палок ещё можно наломать; кончатся — останется голый ствол.
    pub sticks: u32,
    /// Лежащие здесь брёвна.
    pub logs: u32,
    /// Кора со ствола снята.
    pub bare: bool,
    /// Жила в скале: блестит, поэтому её видно сразу.
    pub vein: Option<Lode>,
    /// Слои почвы снизу вверх; виден только последний.
    pub(crate) soils: Vec<Cube>,
    /// Под почвой вода, а не скала.
    pub(crate) wet: bool,
    /// Лежащие сверху кубики, которых на слой пока мало.
    pub heap: Vec<Cube>,
    /// Вода пришла в выкопанное: берега у неё ровные.
    pub dug: bool,
    /// Мост поперёк гекса: соседи `k` и `k + 3` — его берега.
    pub bridge: Option<crate::bridge::Bridge>,
    /// Сколько раз здесь шли вброд.
    pub(crate) crossings: u32,
    /// Лежащее бревно истлело и светится в темноте.
    pub(crate) foxfire: bool,
    /// Когда землю здесь взрыхлили, палкой или рылом.
    pub(crate) loosened: Option<u64>,
    /// Приметная трава, которая поднимается здесь вместе с обычной.
    pub(crate) sprig: Option<crate::Herb>,
}

/// Ветвистость у каждого дерева своя.
fn branches(roll: u64) -> u32 {
    5 + (roll / 11 % 6) as u32
}

impl Tile {
    /// Верхний слой почвы. На воде и утёсе его нет.
    pub fn top(&self) -> Option<Cube> {
        self.soils.last().copied()
    }

    /// Трава, годная на пряжу. С запасом: сборщик приминает её, подходя.
    pub fn lush(&self) -> bool {
        self.growth >= GROWTH_MAX / 5 * 4
    }
}

/// Каким огонь видно издалека. Других сведений о костре нет ни у людей, ни у игрока.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Blaze {
    Out,
    /// Одни головешки: вот-вот потухнет.
    Embers,
    /// Огонь поддерживают, но варить на нём нельзя.
    Low,
    /// На таком варят, обжигают и куют.
    Steady,
    /// Переложили дров или бросили горючего. Жарче, но и сгорает вдвое быстрее.
    High,
}

/// С какого запаса от головешек занимается пламя и с какого на нём можно работать.
const EMBERS: f32 = 5.0;
pub(crate) const STEADY: f32 = 24.0;
/// Во сколько раз больше обычного влезает в костёр, если перестараться.
const BRIM: f32 = 1.5;

/// Костёр, лампа или воткнутый в землю факел. Чем меньше осталось гореть, тем теснее круг света.
#[derive(Clone, Debug)]
pub struct Lamp {
    pub pos: Hex,
    /// Сколько огня осталось.
    pub fuel: f32,
    /// Масляная лампа. Факел в земле прогорает так же быстро, как и в руке.
    pub oil: bool,
    /// Костёр: сложен из дров, вокруг него живут.
    pub fire: bool,
}

impl Lamp {
    pub(crate) fn is_fire(&self) -> bool {
        self.fire
    }

    pub fn capacity(&self) -> f32 {
        match self.oil {
            _ if self.is_fire() => 40.0,
            true => 10.0,
            false => Cut::Stick.fire(),
        }
    }

    fn burn_per_tick(&self) -> f32 {
        let blazing = if self.fuel > self.capacity() { 2.0 } else { 1.0 };
        match self.oil {
            _ if self.is_fire() => blazing / 130.0,
            true => OIL_BURN,
            false => Cut::Stick.fire() / TORCH_TICKS as f32,
        }
    }

    /// Подбросить: в костёр можно и лишнего.
    pub(crate) fn feed(&mut self, fire: f32) {
        let brim = self.capacity() * if self.is_fire() { BRIM } else { 1.0 };
        self.fuel = (self.fuel + fire).min(brim.max(self.fuel));
    }

    /// `None` — погас. В прилив тьма давит, и даже сытый огонь светит ближе.
    pub fn radius(&self, gloom: f32) -> Option<u32> {
        let (min, max) = match self.oil {
            _ if self.is_fire() => (4.0, 9.0 - 3.0 * gloom),
            true => (2.0, 5.0 - gloom),
            false => (2.0, 3.0),
        };
        // Полный круг держится до половины запаса, потом сжимается.
        let level = (self.fuel / self.capacity() * 2.0).min(1.0);
        (self.fuel > 0.0).then(|| (min + (max - min) * level).round() as u32)
    }
}

/// Счётчики за всю жизнь поселения.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub trips: u32,
    pub talks: u32,
    pub sewn: u32,
    /// Погашенные тенями факелы; схваченные, вырвавшиеся; отогнанные и пойманные тени.
    pub doused: u32,
    pub rekindled: u32,
    /// Сколько гнилушек взяли с собой и сколько больших находок вынесли при их свете.
    pub gleaned: u32,
    pub by_foxfire: u32,
    pub seized: u32,
    pub freed: u32,
    pub repelled: u32,
    pub caught: u32,
    pub kills: u32,
    /// Удержанные на краю и всё-таки ушедшие во тьму под чарами.
    pub saved: u32,
    pub lured: u32,
    /// Лампы, выпитые тенями.
    pub snuffed: u32,
    pub quarrels: u32,
    pub amends: u32,
    pub mediated: u32,
    pub outbursts: u32,
    pub comforted: u32,
    pub shared: u32,
    /// Узнанные чужие вкусы, отказы от угощения и обиды из-за еды.
    pub palates: u32,
    /// Сколько раз поели и сколько из них в компании.
    pub eaten: u32,
    pub dined: u32,
    pub refused: u32,
    pub snatched: u32,
    pub slighted: u32,
    /// Открытые вкусы и ноши, которые вынесли вдвоём.
    pub tasted: u32,
    /// Знания, переданные в разговоре, и догадки, которые не сбылись.
    pub taught: u32,
    pub surprised: u32,
    /// Догадки, рассказанные вслух, и слухи, которые опровергла проба.
    pub rumours: u32,
    pub refuted: u32,
    /// Знаки на резных досках и знания, которые с них прочли.
    pub carved: u32,
    pub perused: u32,
    pub together: u32,
    /// Сколько узнали по случаю и сколько опытом.
    pub by_chance: u32,
    pub by_trial: u32,
    /// Сколько горючей руды ушло в костёр.
    pub smouldered: u32,
    /// Сколько кусков угля выжгли.
    pub charred: u32,
    /// Сколько плодов сгнило, высушили и похлёбки скисло, сколько раз гнилое ушло в землю.
    pub rotted: u32,
    pub dried: u32,
    pub soured: u32,
    pub composted: u32,
    /// Сколько кружек вышло само, нарочно и сколько выпили.
    pub foamed: u32,
    pub brewed: u32,
    pub drunk: u32,
    /// Сколько раз стучали, переняли ритм и сколько раз кто-то свалился с хмеля.
    pub jams: u32,
    pub drums: u32,
    pub duets: u32,
    /// Сколько раз садился третий и сколько раз втроём выходило складно.
    pub trios: u32,
    pub trio_grooves: u32,
    pub encores: u32,
    pub tunes: u32,
    /// Сколько раз пели под стук и сколько раз перенимали напев.
    pub chants: u32,
    pub songs: u32,
    /// Сколько раз напевали за работой, пели колыбельную и пели у столбика.
    pub hums: u32,
    pub lullabies: u32,
    pub dirges: u32,
    /// Сколько песен сложили у столбиков хором.
    pub choirs: u32,
    /// Сколько раз пели у огня песни павших, сколько раз их переняли и сколько песен забыли совсем.
    pub recalls: u32,
    pub handed: u32,
    pub silenced: u32,
    /// Вечера у костра и сколько человек на них просидело.
    pub evenings: u32,
    pub guests: u32,
    /// Рассказы о хватке, а из них те, где есть кого благодарить.
    pub ordeals: u32,
    pub praises: u32,
    /// Рассказы на вечере о находках и о неудачах.
    pub finds: u32,
    pub mishaps: u32,
    /// Рассказы у костра и сколько раз слушатель вынес из них урок.
    pub tales: u32,
    pub morals: u32,
    /// Сколько раз заметили борозду, не видя того, кого тащили; сколько раз след довёл до него и сколько оборвался.
    pub furrows: u32,
    pub traced: u32,
    pub lost_trails: u32,
    /// Сколько раз уголь вспыхнул от ранней раскопки и сколько раз родилось правило «отпеть и открыть».
    pub flares: u32,
    pub rites: u32,
    /// Сколько раз поверили в обряд и сколько раз проверили и разуверились.
    pub omens: u32,
    pub disproved: u32,
    /// Сколько раз проверили и убедились, что связь есть, и сколько раз стучали против теней.
    pub proven: u32,
    pub wards: u32,
    pub floored: u32,
    /// Сколько обычаев сложилось, сколько раз их сдержали и сколько забыли.
    pub customs: u32,
    pub kept: u32,
    pub dropped: u32,
    /// Сколько раз договорились, нарушили уговор и объяснили его тому, кто не знал.
    pub pacts: u32,
    pub breaches: u32,
    pub pacts_told: u32,
    /// Сколько раз заходили в воду с сухими ногами.
    pub fords: u32,
    /// Сколько раз тени входили в воду и сколько раз от них уходили через брод.
    pub shade_fords: u32,
    pub escapes: u32,
    /// Сколько гексов рва залила вода.
    pub moat: u32,
    /// Сколько мостов положили и сколько раз поднимали подъёмный.
    pub bridges: u32,
    pub hauls: u32,
    /// Сколько раз переходили вброд разувшись и сколько вещей сушили у огня.
    pub barefoot: u32,
    pub aired: u32,
    /// Сколько раз простывали.
    pub colds: u32,
    /// Сколько раз скрутило живот и сколько кружек воды вскипятили.
    pub gripes: u32,
    pub boiled: u32,
    /// Порезы, раны от когтей, сколько воспалилось и сколько промыли.
    pub cuts: u32,
    pub clawed: u32,
    pub festered: u32,
    pub washed: u32,
    /// Сколько раз больному принесли воды или промыли рану, посидели рядом и скольких выходили.
    pub nursed: u32,
    pub sat_by: u32,
    pub recovered: u32,
    /// Сколько раз лечились средством и сколько раз после него полегчало в срок.
    pub cures: u32,
    pub cured: u32,
    /// Сколько человек прослыли лекарями, сколько больных просили о лечении и сколько раз лечили другого.
    pub healers: u32,
    pub pleas: u32,
    pub doctored: u32,
    /// Сколько стеблей завяло в запасе, сколько пучков повесили сушиться и сколько раз показали, чем лечить.
    pub withered: u32,
    pub hung: u32,
    pub shown: u32,
    /// Сколько раз нюхали, раздумали есть из-за запаха, растирали в пальцах и растирали траву для больного.
    pub sniffed: u32,
    pub spared: u32,
    pub rubbed: u32,
    pub mashed: u32,
    /// Сколько плодов замочили, сколько из них вынули размокшими и сколько закисло, забытых в воде.
    pub soaked: u32,
    pub steeped: u32,
    pub soured_wet: u32,
    /// Сколько раз мочили волокно и кору, сколько раскисло, сколько верёвок свили из мокрого и сколько вышло коробов.
    pub wetted: u32,
    pub mush: u32,
    pub plied: u32,
    pub baskets: u32,
    /// Сколько раз к занятому туеску ставили второй.
    pub second_tubs: u32,
    /// Сколько отпечатков оставили грязные руки, сколько раз расписывали и сколько раз узор менялся.
    pub prints: u32,
    /// Сколько раз замешали краску на масле, сколько узоров останется навсегда, из них на мебели и на столбиках.
    pub oil_paint: u32,
    pub lasting: u32,
    pub seats: u32,
    pub posts: u32,
    pub painted: u32,
    pub motifs: u32,
    /// Сколько раз закапывали, из них еду про запас, сколько вещей истлело и сгнило в земле, сколько раз раскопали.
    pub hoarded: u32,
    pub reserves: u32,
    pub mouldered: u32,
    pub dug_up: u32,
    /// Сколько гнилушек вырастили в земле и сколько ямок выстлали корой.
    pub grown_glows: u32,
    pub lined: u32,
    /// Щекан: сколько подобрал огрызков, сорвал и стащил плодов, спрятал в землю, сколько раз поел.
    pub beast_scraps: u32,
    pub beast_picked: u32,
    pub beast_stolen: u32,
    pub beast_hid: u32,
    pub beast_meals: u32,
    /// Сколько раз пугался, из них теней, сколько забытых запасов проросло и сколько зверьков прибавилось.
    pub beast_scares: u32,
    pub beast_warned: u32,
    pub beast_sown: u32,
    pub beast_young: u32,
    /// Сколько раз человек поверил испугу зверька и сколько раз обманулся, глядя, что тот ест.
    pub beast_heeded: u32,
    pub beast_misled: u32,
    /// Сколько раз его угощали, сколько раз он взял, из них с руки, и скольких признал своими.
    pub beast_treats: u32,
    pub beast_fed: u32,
    pub beast_hand: u32,
    pub beast_tamed: u32,
    /// Сколько раз приходил посидеть, сколько раз его гнали и сколько человек по нему скучало.
    pub beast_visits: u32,
    pub beast_shooed: u32,
    pub beast_missed: u32,
    /// Сколько раз выносили гниль в кучу.
    pub heaps: u32,
    /// Роюн: сколько раз поел, из них из кучи, из запасов щекана, из кладов, на грядках и в яме.
    pub rooter_meals: u32,
    pub rooter_heaps: u32,
    pub rooter_caches: u32,
    pub rooter_hoards: u32,
    pub rooter_beds: u32,
    pub rooter_pits: u32,
    /// Сколько раз его спугнул факел, сколько раз поднимал щетину, сколько раз бросился и скольких поранил.
    pub rooter_driven: u32,
    pub rooter_bristles: u32,
    pub rooter_charges: u32,
    pub rooter_gored: u32,
    /// Сколько раз от него отступили.
    pub rooter_yields: u32,
    /// Сколько раз он сменил лёжку.
    pub rooter_moves: u32,
    /// Сколько раз о броске предупредили криком, сколько раз он испугался шума, сколько раз его пошли гнать,
    /// сколько раз по нему нашли чужой клад и сколько раз он упёрся в плетень.
    pub rooter_cried: u32,
    pub rooter_startled: u32,
    pub rooter_routed: u32,
    pub rooter_shown: u32,
    pub rooter_thwarted: u32,
    /// Сколько раз ему клали угощение, сколько плодов он съел, сколько взял с ладони, сколько раз ему чесали бок
    /// и сколько раз искали, кто виноват.
    pub rooter_baits: u32,
    pub rooter_baited: u32,
    pub rooter_hand: u32,
    pub rooter_scratched: u32,
    pub rooter_blamed: u32,
    /// Сколько раз сказали вслух, что зверя не стоит кормить, гнать или приманивать гнилью.
    pub rooter_objected: u32,
    /// Сколько раз роюн плешивел, сколько раз такого трогали, у скольких зачесалось и сколько раз мыли после него руки.
    pub manged: u32,
    pub bald_touched: u32,
    pub rings: u32,
    pub scrubbed: u32,
    /// Сколько раз рыхлили землю и сколько плетней связали.
    pub tilled: u32,
    pub fences: u32,
    /// Сколько раз заметили рыхлую землю и нашли чужое, достали спрятанное для других, обиделись на спрятанное.
    pub spotted: u32,
    pub treasures: u32,
    pub shared_reserves: u32,
    pub stash_grudges: u32,
    /// Сколько забытых в земле плодов проросло.
    pub self_sown: u32,
    /// Хранение еды: вырыто ям, сколько плодов в них снесли, сделано крышек и сколько раз напускали дыма.
    pub pits: u32,
    pub stowed: u32,
    pub lids: u32,
    pub smoked: u32,
    /// Литьё: сколько отлито, подарено и отдано духу, повешено и потеряно бубенцов, сколько раз звенели
    /// и скольких звон не пустил во тьму.
    pub cast: u32,
    pub bestowed: u32,
    pub dedicated: u32,
    pub bells: u32,
    pub bells_lost: u32,
    pub rung: u32,
    pub bell_saved: u32,
    /// Сколько раз спросили, кто умеет, и сколько раз после этого уступили умельцу.
    pub asked: u32,
    pub deferred: u32,
    /// Уложенные слои почвы и обожжённые кирпичи.
    pub paved: u32,
    pub bricks: u32,
    /// Посажено руками и собрано урожаев с посаженного.
    pub sown: u32,
    pub reaped: u32,
    /// Неудачи в ремёслах и утраченные секреты.
    pub flops: u32,
    pub forgotten: u32,
    /// Горшки готовые и треснувшие в огне, и сколько раз варили.
    pub pots: u32,
    pub cracked: u32,
    /// Сложенные печи, давки масла и готовые лампы.
    pub kilns: u32,
    pub pressed: u32,
    pub lamps: u32,
    /// Сколько раз разводили второй костёр и перебирались от огня к огню.
    pub camps: u32,
    /// Сколько раз расходились из-за обид и сколько раз потом сошлись снова.
    pub rifts: u32,
    /// Зовы, на которые пошли, и чем они кончились; дары и сколько из них принял сам игрок.
    pub heeded: u32,
    pub blessed: u32,
    pub cursed: u32,
    pub offered: u32,
    /// Исполненные знаки духа.
    pub granted: u32,
    /// Сколько раз кого-то признавали знахарем, сколько было вопросов, толкований, сбывшихся толкований и споров.
    pub seers: u32,
    /// Сколько раз вместе просили духа.
    pub rituals: u32,
    pub consulted: u32,
    pub readings: u32,
    pub came_true: u32,
    pub disputes: u32,
    pub accepted: u32,
    pub reunions: u32,
    pub moves: u32,
    pub stews: u32,
    /// Сожжено дров: одна из немногих мер прожитого.
    pub burnt: u32,
    /// Прерванные шумом сны и постели, которые от него оттащили.
    pub woken: u32,
    pub shifted: u32,
    pub deaths: u32,
    /// Люди, которых поглотила тьма.
    pub swallowed: u32,
    /// Забытые тьмой гексы и сколько из них было с посадками или постройками.
    pub eaten_hexes: u32,
    pub lost: u32,
}

pub struct World {
    pub(crate) seed: u64,
    /// Что родит тьма. Законы мира от этого не зависят, а решения людей — тем более.
    abyss: u64,
    pub(crate) tick: u64,
    /// Только освещённое и ещё не забытое. Всего остального не существует.
    pub(crate) tiles: HexMap<Tile>,
    /// Яркость освещённых гексов, (0, 1].
    light: HexMap<f32>,
    /// Где светло и без факела.
    pub(crate) safe: HexSet,
    /// Где светит одна гнилушка: видно, но теней не жжёт.
    pub(crate) cold: HexSet,
    pub(crate) lamps: Vec<Lamp>,
    /// Где игрок хочет свет.
    pub(crate) sites: Vec<Hex>,
    /// Закопанное.
    pub(crate) hoards: Vec<crate::Hoard>,
    /// Плетни вокруг грядок.
    pub(crate) fences: Vec<crate::Fence>,
    pub(crate) fauna: crate::beast::Fauna,
    /// Пустые ямки, выстланные корой.
    pub(crate) linings: Vec<(Hex, crate::wood::Logs)>,
    /// Откуда игрок лампу убрал: сами люди туда её больше не поставят.
    pub(crate) spurned: Vec<Lamp>,
    /// Лампы, которые решили больше не заправлять: масла на все не хватит.
    pub(crate) forsaken: Vec<Hex>,
    pub(crate) settlers: Vec<Settler>,
    /// Двор, от которого сейчас смотрят на мир, и все остальные.
    pub(crate) yard: Yard,
    pub(crate) yards: Vec<Yard>,
    /// Где игрок просит копать и мостить.
    pub(crate) chores: Vec<(Hex, Chore)>,
    /// Законы почвы.
    pub(crate) earth: Earth,
    /// Какие секреты ремёсел помнит хоть кто-то, по `Aspect`.
    pub(crate) secrets: [bool; Aspect::COUNT],
    /// Сколько раз кто-либо занимался каждым занятием.
    pub(crate) deeds: [u32; Pursuit::COUNT],
    /// Законы о плодах, по `Kind::index`.
    pub(crate) laws: [Law; Kind::COUNT],
    /// Законы о породах, по `Breed::index`.
    pub(crate) heats: [Heat; Breed::COUNT],
    pub(crate) ores: Ores,
    pub(crate) furniture: Vec<Furniture>,
    /// Насколько шумно бывает у костра, по местам.
    pub(crate) hubbub: HexMap<f32>,
    pub(crate) shades: Vec<Shade>,
    /// Как тени относятся к шуму.
    pub(crate) hark: crate::hark::Hark,
    /// Как тени относятся к воде: у каждого мира своё.
    pub(crate) moat: crate::moat::Moat,
    /// Проход во рву, когда его начали рыть.
    pub(crate) gate: Option<Hex>,
    /// Подъёмные мосты.
    pub(crate) lifts: Vec<Hex>,
    /// Сколько тьма недавно съела гексов и где: на это и сходятся тени.
    pub(crate) bait: f32,
    pub(crate) crumbs: Vec<Hex>,
    /// Сила тьмы: всё, что ей отдали, — забытые места и поглощённые люди. Не выветривается.
    pub(crate) dark: f32,
    /// Какие новые повадки теней люди уже заметили.
    pub(crate) noticed: Vec<crate::shade::Knack>,
    /// При какой густоте черноты о ней в последний раз сказали вслух.
    pub(crate) remarked: f32,
    /// Где засаду раскрыли: тьма помнит это место и ищет другое.
    pub(crate) lessons: Vec<crate::shade::Lesson>,
    pub(crate) watch: Option<Watch>,
    pub(crate) fallen: Vec<Fallen>,
    /// Тела на тёмной земле: пока она помнится, их можно вынести на свет.
    pub(crate) bodies: Vec<crate::memory::Body>,
    /// Борозды от тех, кого волокли тени.
    pub(crate) trails: Vec<crate::trail::Trail>,
    /// Какую игру втроём уже отметили: когда начал ведущий.
    pub(crate) trio_at: Option<u64>,
    pub(crate) tablets: Vec<Tablet>,
    pub(crate) last_sign: u32,
    /// Кто как относится к кому; ключ — от кого и к кому.
    pub(crate) regards: HashMap<(u32, u32), Regard>,
    pub(crate) sea: Sea,
    /// О чём ссорятся снова и снова и насколько это накипело; и о чём уже договорились.
    pub(crate) sores: Vec<(crate::Deed, f32)>,
    pub(crate) rules: Vec<crate::Deed>,
    /// Знаки духа и место, где по знаку только что зажгли свет, с тем, что было освещено до того.
    pub(crate) wishes: Vec<crate::wish::Wish>,
    pub(crate) unveiled: crate::wish::Unveiled,
    /// Как знаки растолковали.
    pub(crate) readings: Vec<crate::seer::Reading>,
    /// Обряды, которые идут сейчас, и у какого огня какой обряд общий и перед какой приметой уже просили.
    pub(crate) rituals: Vec<crate::rite::Ritual>,
    pub(crate) sacred: Vec<(Hex, crate::custom::Way)>,
    pub(crate) pleaded: Vec<(Hex, u64)>,
    /// Еда, оставленная духу у кромки.
    pub(crate) offerings: Vec<crate::summons::Offering>,
    /// Повод, по которому сейчас могут собраться, и обычаи, которые уже держатся.
    pub(crate) moment: Option<crate::custom::Moment>,
    pub(crate) customs: Vec<(crate::custom::Occasion, crate::custom::Way)>,
    pub(crate) stats: Stats,
    next_id: u32,
    log: VecDeque<(u64, String)>,
}

impl World {
    pub fn new(seed: u64) -> Self {
        // Костёр не должен оказаться запертым в скалах или озером. И разводят его там,
        // где у воды есть глина: без горшка одними сырыми плодами не прокормиться.
        let mut world = (0..)
            .map(|attempt| Self::uninhabited(seed.wrapping_add(attempt)))
            .find(World::habitable)
            .expect("бесконечный перебор");
        for i in 0..START_PEOPLE {
            world.spawn(Hex::ORIGIN.neighbors()[i]);
        }
        world
    }

    fn uninhabited(seed: u64) -> Self {
        let mut tiles = HexMap::default();
        for h in Hex::ORIGIN.neighbors().into_iter().chain([Hex::ORIGIN]) {
            // У костра земля как земля, только без деревьев, воды и утёсов.
            let mut soils = soil::strata(seed, h, 0.0);
            if soils.is_empty() {
                soils.push(Cube { matter: Matter::Clay, grade: 0 });
            }
            let mut tile = Tile {
                terrain: Terrain::Clay,
                growth: 0,
                dark_since: None,
                pelts: 0,
                crop: None,
                young: false,
                sown: false,
                sower: None,
                breed: Breed::all()[0],
                sticks: 0,
                logs: 0,
                bare: false,
                vein: None,
                soils,
                wet: false,
                heap: Vec::new(),
                dug: false,
                bridge: None,
                crossings: 0,
                foxfire: false,
                loosened: None,
                sprig: None,
            };
            tile.surface();
            tiles.insert(h, tile);
        }
        let mut world = Self {
            seed,
            abyss: seed,
            tick: 0,
            tiles,
            light: HexMap::default(),
            safe: HexSet::default(),
            cold: HexSet::default(),
            lamps: vec![Lamp { pos: Hex::ORIGIN, fuel: 30.0, oil: false, fire: true }],
            sites: Vec::new(),
            hoards: Vec::new(),
            fences: Vec::new(),
            fauna: Default::default(),
            linings: Vec::new(),
            spurned: Vec::new(),
            forsaken: Vec::new(),
            lessons: Vec::new(),
            settlers: Vec::new(),
            yard: Yard::new(Hex::ORIGIN),
            yards: Vec::new(),
            chores: Vec::new(),
            earth: Earth::new(seed),
            secrets: [false; Aspect::COUNT],
            deeds: [0; Pursuit::COUNT],
            laws: Law::all(seed),
            heats: Heat::all(seed),
            ores: Ores::new(seed),
            furniture: Vec::new(),
            hubbub: HexMap::default(),
            shades: Vec::new(),
            hark: crate::hark::Hark::roll(seed),
            moat: crate::moat::Moat::roll(seed),
            gate: None,
            lifts: Vec::new(),
            bait: 0.0,
            crumbs: Vec::new(),
            dark: 0.0,
            noticed: Vec::new(),
            remarked: 0.0,
            watch: None,
            fallen: Vec::new(),
            bodies: Vec::new(),
            trails: Vec::new(),
            trio_at: None,
            tablets: Vec::new(),
            last_sign: 0,
            regards: HashMap::new(),
            sea: Sea::new(seed),
            sores: Vec::new(),
            rules: Vec::new(),
            wishes: Vec::new(),
            unveiled: None,
            readings: Vec::new(),
            rituals: Vec::new(),
            sacred: Vec::new(),
            pleaded: Vec::new(),
            offerings: Vec::new(),
            moment: None,
            customs: Vec::new(),
            stats: Stats::default(),
            next_id: 0,
            log: VecDeque::new(),
        };
        for k in 0..START_STICKS {
            world.yard.woodpile[Cut::Stick as usize]
                [Breed::sprout(seed, noise::hash01(seed ^ 233, k, 0, 0)).index()] += 1;
        }
        // С собой принесли то, чего вокруг больше всего. Что это, никто не помнит.
        let staple = fruit::staple(seed, |_| true).expect("виды есть всегда");
        let nature = world.laws[staple.index()].nature;
        let mut rolls = (0..).map(|k| noise::hash01(seed ^ 229, k, 0, 0));
        let count = [22.0, 11.0, 5.0][nature.size as usize] * (0.8 + 0.4 * rolls.next().unwrap_or(0.5));
        for _ in 0..count as u32 {
            let size = nature.size.deviate(nature.deviance, || rolls.next().unwrap_or(1.0));
            *world.stock_mut(Item::Fruit(Fruit { kind: staple, size, state: State::Fresh })) += 1;
        }
        world.relight();
        world
    }

    fn habitable(&self) -> bool {
        let near = self.reachable(Hex::new(1, 0), false);
        let clay = |h: &Hex| self.quarry(*h) && self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Clay);
        near.keys().any(|h| h.distance(Hex::ORIGIN) >= 8) && near.keys().any(clay)
    }

    pub(crate) fn spawn(&mut self, pos: Hex) {
        let id = self.fresh_id();
        let mut s = Settler::new(self.seed, id, pos);
        s.name = self.fresh_name(s.name);
        s.muse(self.tick);
        self.settlers.push(s);
    }

    /// Двух людей с одним именем рядом не бывает, и имя погибшего не отдают другому.
    /// Кончатся все имена — вернутся те, которых не носит никто из живых.
    fn fresh_name(&self, wish: &'static str) -> &'static str {
        let start = NAMES.iter().position(|&n| n == wish).unwrap_or(0);
        let names = || (0..NAMES.len()).map(|k| NAMES[(start + k) % NAMES.len()]);
        let worn = |name: &str| self.settlers.iter().any(|s| s.name == name);
        let remembered = |name: &str| self.fallen.iter().any(|f| f.name == name);
        names().find(|n| !worn(n) && !remembered(n)).or_else(|| names().find(|n| !worn(n))).unwrap_or(wish)
    }

    /// Для проверок, где важно не само открытие, а жизнь после него.
    #[cfg(test)]
    pub(crate) fn enlighten(&mut self) {
        self.give_crock();
        for s in &mut self.settlers {
            for truth in Truth::VITAL {
                s.realize(truth, Source::Seen);
            }
        }
        for s in &mut self.settlers {
            for aspect in Aspect::ALL {
                s.retain(aspect, 0, Source::Seen, self.tick, true);
            }
        }
    }

    pub(crate) fn fresh_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn tick(&mut self) {
        self.tick += 1;
        self.breathe();
        self.burn();
        self.choose_land();
        self.at_every_fire(World::spoil);
        self.at_every_fire(World::ferment);
        self.carouse();
        self.at_every_fire(World::dry);
        self.fade();
        self.besiege();
        self.at_every_fire(World::jingle);
        for i in 0..self.settlers.len() {
            self.rehome(i);
            // Каждый судит и работает у своего костра.
            let before = self.visit(self.settlers[i].hearth);
            self.live(i);
            self.note_lean(i);
            self.shiver(i);
            self.ail(i);
            self.digest(i);
            self.knit(i);
            self.itch(i);
            self.convalesce(i);
            self.judge_cures(i);
            self.visit(before);
        }
        self.at_every_fire(World::air_out);
        self.moulder();
        self.tend_beasts();
        self.tend_rooters();
        self.fade_paint();
        self.soak_up_cold();
        self.listen();
        self.observe();
        self.at_every_fire(World::tend_evening);
        self.tend_pacts();
        self.tend_spirit();
        self.tend_wishes();
        self.tend_seers();
        self.tend_healers();
        self.tend_rites();
        self.cool_disputes();
        self.haunt();
        self.tend_hunts();
        self.tend_trails();
        self.haul();
        self.part();
        self.relight();
        self.forget();
        if self.tick.is_multiple_of(100) {
            self.open_the_way();
        }
        self.grow();
    }

    // --- свет и память ---

    /// Каков сейчас костёр.
    pub fn blaze(&self) -> Blaze {
        let fire = self.fire();
        match fire.fuel {
            f if f <= 0.0 => Blaze::Out,
            f if f < EMBERS => Blaze::Embers,
            _ if self.sweltering() => Blaze::High,
            f if f < STEADY => Blaze::Low,
            f if f <= fire.capacity() => Blaze::Steady,
            _ => Blaze::High,
        }
    }

    /// Годится ли костёр для дела.
    pub(crate) fn hot(&self) -> bool {
        self.blaze() >= Blaze::Steady
    }

    fn burn(&mut self) {
        let before = self.blaze();
        let mut died = None;
        let appetites: Vec<_> = self.yards().map(|y| (y.pos, self.hunger_of(&y.hearth))).collect();
        let appetite = |at: Hex| appetites.iter().find(|a| a.0 == at).map_or(1.0, |a| a.1);
        for lamp in &mut self.lamps {
            let was_lit = lamp.fuel > 0.0;
            let rate = if lamp.is_fire() { appetite(lamp.pos) } else { 1.0 };
            lamp.fuel = (lamp.fuel - rate * lamp.burn_per_tick()).max(0.0);
            if was_lit && lamp.fuel == 0.0 {
                died = Some((lamp.is_fire().then_some(lamp.pos), lamp.oil));
            }
        }
        // От факела ничего не остаётся, а погасшую лампу можно заправить.
        self.lamps.retain(|l| l.is_fire() || l.oil || l.fuel > 0.0);
        self.at_every_fire(World::burn_kiln);
        self.at_every_fire(World::shelve_lamps);
        match died {
            Some((Some(Hex::ORIGIN), _)) => self.log("Костёр погас".into()),
            Some((Some(_), _)) => self.log("Второй костёр погас".into()),
            Some((_, true)) => self.log("В лампе кончилось масло".into()),
            Some(_) => self.log("Догорел факел в земле".into()),
            None => {}
        }
        if before > Blaze::Embers && self.blaze() == Blaze::Embers {
            self.log("От костра остались головешки".into());
        }
    }

    pub(crate) fn relight(&mut self) {
        self.light.clear();
        let gloom = self.gloom();
        let lamps: Vec<_> = self.lamps.iter().filter_map(|l| l.radius(gloom).map(|r| (l.pos, r))).collect();
        for (pos, radius) in lamps {
            self.flood(pos, radius);
        }
        self.safe = self.light.keys().copied().collect();

        // Землю под собой человек помнит и без факела.
        let people: Vec<_> = self.settlers.iter().map(|s| (s.pos, s.glow())).collect();
        for (pos, radius) in people {
            if radius > 0 || !self.safe.contains(&pos) {
                self.flood(pos, radius);
            }
        }
        self.shed_cold();

        for (hex, tile) in &mut self.tiles {
            if self.light.contains_key(hex) {
                tile.dark_since = None;
            } else {
                tile.dark_since.get_or_insert(self.tick);
            }
        }
    }

    /// Свет растекается от источника, обтекая скалы. Где пусто — рождает мир.
    pub(crate) fn flood(&mut self, source: Hex, radius: u32) {
        let mut seen = HexSet::from_iter([source]);
        let mut queue = VecDeque::from([(source, 0)]);
        while let Some((hex, dist)) = queue.pop_front() {
            let brightness = if radius == 0 { 0.05 } else { 1.0 - dist as f32 / (radius + 1) as f32 };
            let current = self.light.entry(hex).or_insert(0.0);
            *current = current.max(brightness);

            let opaque = self.remember(hex).opaque();
            if dist == radius || opaque {
                continue;
            }
            for next in hex.neighbors() {
                if seen.insert(next) {
                    queue.push_back((next, dist + 1));
                }
            }
        }
    }

    pub(crate) fn remember(&mut self, hex: Hex) -> Terrain {
        let (seed, dark, tick) = (self.seed, self.abyss, self.tick);
        let (laws, ores) = (&self.laws, &self.ores);
        let (burrows, lairs) = (&mut self.fauna.found, &mut self.fauna.rooters.found);
        self.tiles
            .entry(hex)
            .or_insert_with(|| {
                let drift = tick as f32 / MEMORY_TICKS as f32;
                let terrain = terrain::generate(dark, hex, drift);
                let roll = noise::hash(dark, hex.q as i64, hex.r as i64, tick as i64);
                // Земля у костра отдала своё ещё в первый день: богатства — дальше, во тьме.
                let spent = tick > MEMORY_TICKS && hex.distance(Hex::ORIGIN) <= HOME_RANGE;
                let rich = matches!(terrain, Terrain::Tree | Terrain::Bush);
                let terrain = if spent && rich && roll % 7 > 1 { Terrain::Grass } else { terrain };
                // Вид плода решает, где ему расти, а не наоборот.
                let crop = (terrain == Terrain::Bush).then(|| {
                    let luck = noise::hash(dark ^ 197, hex.q as i64, hex.r as i64, tick as i64);
                    let kind = fruit::pick_kind(seed, noise::hash01(luck, 0, 0, 0));
                    let nature = laws[kind.index()].nature;
                    let mut crop = Crop { kind, place: nature.place, left: [0; 3] };
                    crop.fill(nature, luck);
                    crop
                });
                let terrain = crop.map_or(terrain, |c| c.terrain());
                let growth = match terrain {
                    _ if crop.is_some_and(|c| c.perennial()) && !roll.is_multiple_of(3) => GROWTH_MAX,
                    Terrain::Bamboo => GROWTH_MAX - (roll % 30) as u8,
                    Terrain::Bush if roll.is_multiple_of(3) => (roll % 90) as u8,
                    _ => (roll % 60) as u8,
                };
                let breed = Breed::sprout(seed, noise::hash01(roll, 1, 0, 0));
                // Валежник прибивает к свету и там, где лес уже вырублен.
                let open = terrain.open() && crop.is_none();
                let share = crate::odds::Law::Deadwood.of(seed, 0);
                let fallen = open && hex.distance(Hex::ORIGIN) > 3 && noise::hash01(roll, 2, 0, 0) < share;
                let (sticks, logs) = (branches(roll), fallen as u32);
                let glowing = noise::hash01(roll, 3, 0, 0) < crate::odds::Law::Foxfire.of(seed, 0);
                let foxfire = fallen && glowing;
                if crate::beast::burrow(seed, terrain, roll) {
                    burrows.push(hex);
                } else if crate::rooter::lair(seed, terrain, roll) {
                    lairs.push(hex);
                }
                let vein = ores.sprout(roll).filter(|_| terrain == Terrain::Rock);
                let mut soils = if terrain.passable() { soil::strata(dark, hex, drift) } else { Vec::new() };
                // Где что-то выросло, там есть и земля.
                let rooted = !open && terrain.passable();
                if rooted && soils.last().is_none_or(|c| c.matter != Matter::Turf) {
                    soils.push(Cube { matter: Matter::Turf, grade: 0 });
                }
                let (pelts, bare, wet) = (0, false, terrain == Terrain::Water);
                let mut tile = Tile {
                    terrain,
                    growth,
                    dark_since: None,
                    pelts,
                    crop,
                    young: false,
                    sown: false,
                    sower: None,
                    breed,
                    sticks,
                    logs,
                    bare,
                    vein,
                    soils,
                    wet,
                    heap: Vec::new(),
                    dug: false,
                    bridge: None,
                    crossings: 0,
                    foxfire,
                    loosened: None,
                    sprig: crate::herb::sprout(seed, roll),
                };
                if open {
                    tile.surface();
                    tile.growth = growth;
                }
                tile
            })
            .terrain
    }

    pub(crate) fn forget(&mut self) {
        let now = self.tick;
        // Гекс с именем тьма стереть не может.
        let named: HexSet =
            self.fallen.iter().filter_map(|f| f.grave).chain(self.tablets.iter().map(|t| t.pos)).collect();
        // Где что-то было, там тьме сытнее.
        let built: HexSet = (self.lamps.iter().filter(|l| l.pos != Hex::ORIGIN).map(|l| l.pos))
            .chain(self.sites.iter().copied())
            .chain(self.hoards.iter().map(|h| h.pos))
            .chain(self.fences.iter().map(|f| f.pos))
            .chain(self.yards().flat_map(|y| y.kiln.iter().map(|k| k.pos).chain(y.mound.iter().map(|m| m.pos))))
            .collect();
        let (mut eaten, mut rich) = (Vec::new(), 0);
        self.tiles.retain(|&h, t| {
            let kept = named.contains(&h) || t.dark_since.is_none_or(|since| now - since < MEMORY_TICKS);
            if !kept && t.terrain != Terrain::Rock {
                eaten.push(h);
                rich += usize::from(t.crop.is_some() || built.contains(&h));
            }
            kept
        });
        self.stats.eaten_hexes += eaten.len() as u32;
        self.stats.lost += rich as u32;
        self.dark += eaten.len() as f32 * self.law(crate::odds::Law::HexFeeds)
            + rich as f32 * self.law(crate::odds::Law::BuiltFeeds);
        self.feast(eaten);
        self.swallow_bodies();
        // Вместе с местом забывается и то, что на нём стояло.
        let tiles = &self.tiles;
        self.lamps.retain(|l| l.pos == Hex::ORIGIN || tiles.contains_key(&l.pos));
        self.sites.retain(|h| tiles.contains_key(h));
        self.hoards.retain(|h| tiles.contains_key(&h.pos));
        self.linings.retain(|l| tiles.contains_key(&l.0));
        self.spurned.retain(|l| tiles.contains_key(&l.pos));
        self.forsaken.retain(|h| tiles.contains_key(h));
        // Съеденного места больше нет, и на его месте вырастет другое.
        self.lessons.retain(|l| tiles.contains_key(&l.at));
        for y in std::iter::once(&mut self.yard).chain(&mut self.yards) {
            y.kiln = y.kiln.take().filter(|k| tiles.contains_key(&k.pos));
            y.mound = y.mound.take().filter(|m| tiles.contains_key(&m.pos));
        }
        self.chores.retain(|c| tiles.contains_key(&c.0));
        self.furniture.retain(|f| tiles.contains_key(&f.pos));
        self.forget_fires();
    }

    /// Растительность живёт только на свету.
    pub(crate) fn grow(&mut self) {
        let mut ripe = Vec::new();
        let (helps, lasts) = (self.law(crate::odds::Law::TilthHelps), self.law(crate::odds::Law::TilthLasts));
        for hex in self.light.keys() {
            let Some(tile) = self.tiles.get_mut(hex) else {
                continue;
            };
            let roll = noise::hash(self.seed ^ 7, hex.q as i64, hex.r as i64, self.tick as i64);
            // На средней земле — раз в столько тиков, на жирной чаще.
            // На рыхлой земле всё растёт быстрее, пока она не слежится.
            tile.loosened = tile.loosened.filter(|at| ((self.tick - at) as f32) < lasts);
            let vigour = self.earth.vigour(tile) * if tile.loosened.is_some() { helps } else { 1.0 };
            let thrives = |pause: u64| ((roll % (1_000 * pause)) as f32) < 1_000.0 * vigour;
            match tile.terrain {
                Terrain::Grass | Terrain::Bush | Terrain::Tree if tile.growth < GROWTH_MAX && tile.crop.is_some() => {
                    tile.growth += thrives(60) as u8;
                    // Дозрело: новый урожай, и размеры бросаются заново.
                    if tile.growth == GROWTH_MAX
                        && let Some(crop) = &mut tile.crop
                        && crop.count() == 0
                    {
                        let nature = self.laws[crop.kind.index()].nature;
                        crop.fill(nature, roll);
                        tile.young = false;
                        // Посадивший сравнит, пели ли тогда.
                        if let (Some((by, sung)), Some(b)) =
                            (tile.sower, crate::omen::bounty(nature.size, crop.count()))
                        {
                            ripe.push((by, sung, b));
                        }
                    }
                }
                Terrain::Grass | Terrain::Bamboo if tile.growth < GROWTH_MAX => {
                    tile.growth += thrives(20) as u8;
                }
                // Лес под светом почти не возвращается: за ним ходят во тьму.
                Terrain::Grass if roll.is_multiple_of(500_000) && tile.crop.is_none() && tile.logs == 0 => {
                    (tile.terrain, tile.sticks, tile.bare) = (Terrain::Tree, branches(roll / 500_000), false);
                }
                _ => {}
            }
        }
        for (by, sung, bounty) in ripe {
            self.ripened(by, sung, bounty);
        }
    }

    // --- люди ---

    pub(crate) fn live(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        let safe = self.is_safe(pos);
        let by_fire = safe && self.to_fire(pos) <= 3;
        let now = self.tick;
        let lit = self.lit_by_friend(&self.settlers[i]);
        let gripped = self.gripped(self.settlers[i].id).is_some();
        self.toss(i);
        self.hum(i);
        self.wane(i, by_fire);
        let recovery = self.repose(&self.settlers[i]) * self.settlers[i].itch_rest();
        let (warmth, soggy) = (self.warmth(&self.settlers[i]), crate::damp::soggy(&self.settlers[i]));
        let drying = World::drying_rate(safe, by_fire);
        let sapping = self.sapping(i);
        let s = &mut self.settlers[i];
        let rise = |need: &mut f32, rate: f32| *need = (*need + rate).clamp(0.0, 100.0);

        let (asleep, tiring) = (s.asleep(), s.tiring());
        let appetite = if s.is(Trait::Hungry) { 1.3 } else { 1.0 };
        let metabolism = if asleep { 0.5 } else { 1.0 };
        rise(&mut s.hunger, metabolism * appetite * 100.0 / (sleep::STARVE * sleep::HOUR));
        // Больной устаёт быстрее.
        rise(
            &mut s.fatigue,
            if asleep {
                -recovery
            } else {
                tiring * (1.0 + (s.cold + s.gut + s.wound.map_or(0.0, |w| w.fester)) / 100.0)
            },
        );
        rise(&mut s.loneliness, if asleep { 0.0 } else { 100.0 / 2_400.0 });
        rise(&mut s.boredom, if asleep { 0.0 } else { 100.0 / 2_800.0 });
        rise(
            &mut s.chill,
            match (safe, by_fire) {
                (false, _) => 100.0 / 900.0 * (1.0 - warmth),
                (true, false) => -0.08,
                (true, true) => -0.35,
            } + 0.12 * s.wet / 100.0
                + crate::damp::CHILL * soggy,
        );
        rise(
            &mut s.wet,
            match (safe, by_fire) {
                (false, _) => -0.03,
                (true, false) => -0.06,
                (true, true) => -0.30,
            },
        );
        s.torch = s.torch.saturating_sub(1);
        s.floored = s.floored.saturating_sub(1);
        let suffering = (s.hunger >= 100.0) as u32 + (s.chill >= 100.0) as u32;
        s.health += if suffering > 0 { -0.12 * suffering as f32 } else { 0.05 };
        s.health = (s.health - sapping.map_or(0.0, |x| x.1)).min(100.0);
        if s.sapped.is_none() && sapping.is_some() && !asleep {
            s.speech = Some(("Совсем сил нет…", now + 40));
        }
        s.sapped = sapping.map(|x| x.0);
        if safe && s.fear > 20 {
            // Из тьмы к огню — и она отстала.
            s.realize(Truth::FireParts, Source::Seen);
        }
        // Схвативший закрывает гнилушку собой.
        if safe || s.torch > 0 || (s.foxfire > 0 && !gripped) || lit {
            s.fear = s.fear.saturating_sub(2);
        } else {
            s.fear += 1;
        }
        if matches!(s.goal, crate::Goal::Catch(_)) && s.fear >= crate::settler::FEAR_MAX / 3 {
            // Не вышло: отдышаться и заняться чем-нибудь другим.
            s.given_up.push((s.goal, now + crate::shade::REST));
        }
        let dawning = s.heedless() && s.spell.is_none() && s.fear >= s.alarm() && s.holds(Truth::Vanishing);

        for g in &mut s.garments {
            g.wet = (g.wet - drying).max(0.0);
            // Во тьме вещи рвутся быстрее, а мокрые — ещё быстрее.
            if g.memory.is_some() {
                continue;
            }
            g.state -= (1.0 + g.wet) * if safe { 1.0 / 30_000.0 } else { 1.0 / 8_000.0 };
        }
        s.garments.retain(|g| g.state > 0.0);
        s.moodlets.retain(|m| m.until > now);
        s.speech = s.speech.filter(|&(_, until)| until > now);
        s.relish = s.relish.filter(|r| r.until > now);
        s.stain = s.stain.filter(|x| x.1 > now);
        s.grease = s.grease.filter(|&until| until > now);
        s.listening = s.listening.filter(|&(_, until)| until > now && safe);

        if dawning {
            self.dawn_on(i);
        }
        self.parch(i);
        self.soften(i);
        self.bear(i);

        // На прыгнувшую тень отвечают сразу, не дожидаясь своей очереди думать.
        let pounced = self.threat_to(i).is_some_and(|t| t.windup == 1 || t.stun == 1);
        let turn = (self.tick + i as u64).is_multiple_of(THINK_TICKS);
        if turn || pounced || self.settlers[i].options.is_empty() {
            self.inherit(i);
            self.decide(i);
        }
        self.act(i);
    }

    /// Когда тьма отступает, на свет выходят люди, если поселению есть чем их кормить.
    pub(crate) fn welcome(&mut self) {
        let people = self.settlers.len();
        if people == 0 || people >= MAX_PEOPLE || self.meals() < people as f32 * 1.5 {
            return;
        }
        let edge = self
            .reachable(self.settlers[0].pos, false)
            .into_iter()
            .filter(|(h, _)| self.is_safe(*h))
            .max_by_key(|&(h, d)| (d, h.q, h.r));
        if let Some((hex, _)) = edge {
            self.spawn(hex);
            let name = self.settlers[people].name;
            self.log(format!("{name}: из тьмы на свет"));
            self.mark(crate::custom::Occasion::Guest);
        }
    }

    pub(crate) fn log(&mut self, line: String) {
        self.log.push_back((self.tick, line));
        if self.log.len() > 50 {
            self.log.pop_front();
        }
    }

    // --- просьбы игрока; как их судят — в `wish.rs`, а зов — в `summons.rs` ---

    /// Просит поставить свет, отменяет просьбу или убирает то, что стоит. Пока не придумали лампу,
    /// людям остаётся воткнуть в землю факел, а он скоро прогорит.
    pub fn toggle_site(&mut self, hex: Hex) {
        if self.is_fire(hex) {
            return;
        }
        let before = self.sites.len() + self.lamps.len();
        self.sites.retain(|&h| h != hex);
        if let Some(k) = self.lamps.iter().position(|l| l.pos == hex) {
            let lamp = self.lamps.remove(k);
            self.forsaken.retain(|&h| h != hex);
            if lamp.oil {
                *self.stock_mut(Item::Lamp) += 1;
                self.decant(lamp.fuel);
                self.spurned.push(lamp);
            }
            self.light_vanished(hex);
        }
        let removed = self.sites.len() + self.lamps.len() < before;
        let buildable = self.is_safe(hex) && self.tiles[&hex].terrain.passable() && !self.built_on(hex);
        if !removed && buildable {
            self.spurned.retain(|l| l.pos != hex);
            self.sites.push(hex);
            self.make_wish(hex, crate::wish::Want::Light);
        }
    }

    // --- чтение ---

    pub fn now(&self) -> u64 {
        self.tick
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Hex, &Tile)> {
        self.tiles.iter().map(|(&h, t)| (h, t))
    }

    pub fn tile(&self, hex: Hex) -> Option<&Tile> {
        self.tiles.get(&hex)
    }

    /// Глубина воды, 0..=6: сколько соседних гексов тоже вода. Без соседей это лужа.
    /// О соседях, которых тьма ещё не показала, ничего не известно, и в счёт они не идут.
    pub fn depth(&self, hex: Hex) -> Option<u32> {
        let wet = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water);
        wet(&hex).then(|| hex.neighbors().iter().filter(|h| wet(h)).count() as u32)
    }

    pub fn light(&self, hex: Hex) -> f32 {
        self.light.get(&hex).copied().unwrap_or(0.0)
    }

    /// Светло ли здесь без чьего-либо факела.
    pub fn is_safe(&self, hex: Hex) -> bool {
        self.safe.contains(&hex)
    }

    pub fn known_count(&self) -> usize {
        self.tiles.len()
    }

    /// Первым всегда идёт костёр.
    pub fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    pub fn sites(&self) -> &[Hex] {
        &self.sites
    }

    pub fn settlers(&self) -> &[Settler] {
        &self.settlers
    }

    pub fn stock(&self, item: Item) -> u32 {
        match item {
            Item::Wood(cut) => self.yard.woodpile[cut as usize].iter().sum(),
            Item::Cube(matter) => self.cubes_in_stock(matter),
            _ => self.yard.stock[item.index()],
        }
    }

    /// Дрова и почва лежат отдельно, по сортам: см. `woodpile` и `cubes`.
    pub(crate) fn stock_mut(&mut self, item: Item) -> &mut u32 {
        &mut self.yard.stock[item.index()]
    }

    pub(crate) fn has_sewn(&self, wear: Wear) -> bool {
        self.yard.wardrobe.iter().any(|g| g.kind == wear)
    }

    /// Светит ли кто-то рядом во тьме тому, у кого факела нет.
    pub(crate) fn lit_by_friend(&self, s: &Settler) -> bool {
        self.settlers.iter().any(|o| o.id != s.id && o.torch > 0 && o.pos.distance(s.pos) <= 3)
    }

    pub fn person(&self, id: u32) -> Option<&Settler> {
        self.settlers.iter().find(|s| s.id == id)
    }

    /// Как тени относятся к шуму. Люди этого не знают, и игрок не видит.
    pub fn moat(&self) -> crate::moat::Moat {
        self.moat
    }

    pub fn hark(&self) -> crate::hark::Hark {
        self.hark
    }

    pub fn shades(&self) -> &[Shade] {
        &self.shades
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// Что варится в горшке.
    pub fn pot(&self) -> Option<Kind> {
        self.yard.pot
    }

    pub fn events(&self) -> impl DoubleEndedIterator<Item = &(u64, String)> {
        self.log.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Smoke;
    use crate::act::ROPE_FIBER;
    use crate::clay::POT_CLAY;
    use crate::clay::Ware;
    use crate::craft::Craft;
    use crate::fruit::{Gift, Hue, Nature, Place, Savour, Shape, Size};
    use crate::settler::Side;
    use crate::settler::{FEAR_MAX, Trait};
    use crate::soil::Pile;
    use crate::{Action, Belief, Deed, Food, Fuel, Goal, Note, Outburst, Piece, Slots, Thing, Tide, Tool, Value};
    use crate::{Fate, Ore};
    use crate::{Ilk, Make};

    const ENDLESS: f32 = 1e6;
    const RED_ROUND: Kind = Kind { hue: Hue::Red, shape: Shape::Round };

    /// Мир, где самое важное уже открыли.
    fn wise(seed: u64) -> World {
        let mut world = World::new(seed);
        world.enlighten();
        world
    }

    fn run(world: &mut World, ticks: u64) {
        for _ in 0..ticks {
            world.tick();
        }
    }

    fn snapshot(world: &World, hexes: &[Hex]) -> Vec<Option<Terrain>> {
        hexes.iter().map(|&h| world.tile(h).map(|t| t.terrain)).collect()
    }

    /// Безлюдный мир с неугасимым костром.
    fn still_world() -> World {
        let mut world = wise(1);
        world.settlers.clear();
        world.lamps[0].fuel = ENDLESS;
        world.tick();
        world
    }

    fn light_post(world: &mut World, post: Hex) {
        world.lamps.push(Lamp { pos: post, fuel: ENDLESS, oil: true, fire: false });
        world.tick();
    }

    /// Мир с убранной лампой на краю и гексы, которые держал только он.
    fn abandoned_outpost() -> (World, Hex, Vec<Hex>, Vec<Option<Terrain>>) {
        let mut world = still_world();
        let post = world
            .reachable(Hex::new(1, 0), false)
            .into_keys()
            .filter(|h| h.distance(Hex::ORIGIN) == 8)
            .min_by_key(|h| (h.q, h.r))
            .unwrap();
        let before = world.safe.clone();
        light_post(&mut world, post);
        let outside: Vec<Hex> = world.safe.difference(&before).copied().collect();
        assert!(outside.len() > 10);
        let terrain = snapshot(&world, &outside);
        world.toggle_site(post);
        (world, post, outside, terrain)
    }

    #[test]
    fn quick_return_finds_the_same_place() {
        let (mut world, post, outside, terrain) = abandoned_outpost();
        run(&mut world, MEMORY_TICKS / 2);
        light_post(&mut world, post);
        assert_eq!(snapshot(&world, &outside), terrain);
    }

    #[test]
    fn late_return_finds_another_place() {
        let (mut world, post, outside, terrain) = abandoned_outpost();
        run(&mut world, MEMORY_TICKS + 1);
        assert!(outside.iter().all(|&h| world.tile(h).is_none()));
        light_post(&mut world, post);
        assert_ne!(snapshot(&world, &outside), terrain);
    }

    #[test]
    fn darkness_freezes_growth() {
        let (mut world, _, outside, _) = abandoned_outpost();
        world.tick();
        let growth = |w: &World| -> Vec<u8> { outside.iter().map(|&h| w.tile(h).unwrap().growth).collect() };
        let before = growth(&world);
        run(&mut world, MEMORY_TICKS / 2);
        assert_eq!(growth(&world), before);
    }

    #[test]
    fn light_shrinks_with_fuel_and_dies() {
        let lamp = |fuel| Lamp { pos: Hex::ORIGIN, fuel, oil: false, fire: true }.radius(0.0);
        assert!(lamp(40.0) > lamp(5.0));
        assert_eq!(lamp(0.0), None);
    }

    #[test]
    fn tide_rewrites_the_edge_of_the_world() {
        let mut world = still_world();
        world.tick = 1_000;
        let calm = world.safe.clone();
        world.sea = Sea { tide: Tide::High, until: 1_900, level: 0.0, strength: 1.0, count: 1 };
        run(&mut world, 800);
        let edge: Vec<Hex> = calm.difference(&world.safe).copied().collect();
        assert!(edge.len() > 30 && edge.iter().all(|h| world.tile(*h).is_none()));
        // Дом в прилив остаётся на свету.
        assert!(calm.iter().filter(|h| h.distance(Hex::ORIGIN) <= 4).all(|h| world.is_safe(*h)));
        run(&mut world, 500);
        assert_eq!(world.tide(), Tide::Calm);
        assert!(edge.iter().filter(|h| world.is_safe(**h)).count() > 20);
    }

    #[test]
    fn nobody_is_walled_in() {
        let mut world = still_world();
        let shore: Vec<Hex> = world.tiles.keys().copied().filter(|h| h.distance(Hex::ORIGIN) >= 5).collect();
        for h in shore {
            world.tiles.get_mut(&h).unwrap().terrain = Terrain::Water;
        }
        let way_out = |w: &World| w.find_path(&Settler::new(1, 9, Hex::new(1, 0)), Hex::new(30, 0), 1, true).is_some();
        assert!(!way_out(&world));
        run(&mut world, 100);
        assert!(way_out(&world));
    }

    #[test]
    fn tides_keep_no_rhythm() {
        let mut world = still_world();
        let (mut starts, mut high) = (Vec::new(), false);
        for _ in 0..90_000 {
            world.tick();
            if world.is_high() && !high {
                starts.push(world.tick as f32);
            }
            high = world.is_high();
        }
        let gaps: Vec<f32> = starts.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let spread = (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / gaps.len() as f32).sqrt();
        assert!(gaps.len() > 12 && spread / mean > 0.3, "{gaps:?}");
    }

    #[test]
    fn darkness_takes_those_without_light() {
        let mut world = wise(1);
        world.lamps[0].fuel = 0.0;
        world.yard.woodpile = Default::default();
        // И разжечь костёр нечем: ни палки вокруг.
        for tile in world.tiles.values_mut() {
            tile.sticks = 0;
        }
        run(&mut world, FEAR_MAX as u64 + 5);
        assert!(world.settlers.is_empty());
    }

    #[test]
    fn flight_never_ends_at_a_rock() {
        for seed in 0..10 {
            let mut world = wise(seed);
            for k in 0..60 {
                let angle = k as f32 / 60.0 * std::f32::consts::TAU;
                world.settlers[0].pos = Hex::from_plane(angle.cos() * 22.0, angle.sin() * 22.0);
                let plan = world.plan(&world.settlers[0], Goal::Flee).unwrap();
                let Some(Action::Go { to, .. }) = plan.front() else { panic!("{plan:?}") };
                assert!(world.tiles[to].terrain.passable());
            }
        }
    }

    #[test]
    fn castaways_run_home_through_the_dark() {
        // Ровная дорога от костра и лампа на ней, поодаль от круга света.
        let island = |distance: i32| {
            let mut world = still_world();
            for q in 1..=distance + 1 {
                world.remember(Hex::new(q, 0));
                world.tiles.get_mut(&Hex::new(q, 0)).unwrap().terrain = Terrain::Clay;
            }
            light_post(&mut world, Hex::new(distance, 0));
            world.spawn(Hex::new(distance + 1, 0));
            world.enlighten();
            assert!(world.is_safe(world.settlers[0].pos));
            assert!(!world.around_fire(u32::MAX).contains(&world.settlers[0].pos));
            world
        };
        let mut near = island(16);
        run(&mut near, 120);
        assert!(near.around_fire(u32::MAX).contains(&near.settlers[0].pos));

        let far = island(30);
        assert_eq!(far.haven(far.settlers[0].pos), Some(far.settlers[0].pos));

        // Сытый подождёт на дальнем островке, а голодный побежит и оттуда.
        let mut hungry = island(24);
        assert_eq!(hungry.haven_for(&hungry.settlers[0]), Some(hungry.settlers[0].pos));
        hungry.settlers[0].hunger = 85.0;
        run(&mut hungry, 140);
        assert!(hungry.around_fire(u32::MAX).contains(&hungry.settlers[0].pos));
    }

    #[test]
    fn nobody_besieges_the_unreachable() {
        let mut world = wise(1);
        let den = Hex::new(6, 0);
        for h in den.neighbors().into_iter().chain([den]) {
            world.remember(h);
            world.tiles.get_mut(&h).unwrap().terrain = Terrain::Water;
        }
        world.shades.push(Shade::new(99, den));
        let goal = Goal::Fight(99);
        world.settlers[0].goal = goal;
        world.settlers[0].plan = [Action::Approach(crate::plan::Who::Shade(99))].into();
        for _ in 0..STEP_TICKS {
            world.act(0);
            world.tick += 1;
        }
        assert!(world.settlers[0].given_up.iter().any(|g| g.0 == goal));
        assert_ne!(world.settlers[0].goal, goal);
    }

    /// Дождаться света на этом месте: `true` — лампа, `false` — факел.
    fn world_lit(world: &mut World, site: Hex, ticks: u64) -> Option<bool> {
        for _ in 0..ticks {
            world.tick();
            if let Some(lamp) = world.lamps.iter().find(|l| l.pos == site) {
                return Some(lamp.oil);
            }
        }
        None
    }

    #[test]
    fn requested_light_gets_built() {
        let mut world = wise(1);
        let site = world
            .reachable(Hex::new(1, 0), false)
            .into_keys()
            .filter(|h| h.distance(Hex::ORIGIN) == 5)
            .min_by_key(|h| (h.q, h.r))
            .unwrap();
        world.toggle_site(site);
        let lit = world_lit(&mut world, site, 500);
        assert_eq!(lit, Some(false), "без лампы втыкают факел: {:?}", world.log);
        // А когда лампа есть, ставят её.
        world.lamps.truncate(1);
        world.relight();
        *world.stock_mut(Item::Lamp) += 1;
        *world.stock_mut(Item::Oil) += 4;
        world.toggle_site(site);
        let lit = world_lit(&mut world, site, 3_000);
        assert_eq!(lit, Some(true), "{:?}", world.log);
    }

    fn give_clay(world: &mut World, grades: [u32; 3]) {
        world.settlers[0].cubes = Pile::default();
        for (grade, n) in grades.into_iter().enumerate() {
            world.settlers[0].cubes[Cube { matter: Matter::Clay, grade: grade as u8 }.index()] = n;
        }
        world.settlers[0].carry = Some((Item::Cube(Matter::Clay), grades.iter().sum()));
    }

    const fn turf(grade: u8) -> Cube {
        Cube { matter: Matter::Turf, grade }
    }

    const fn clay(grade: u8) -> Cube {
        Cube { matter: Matter::Clay, grade }
    }

    /// Ровный гекс во дворе с такими слоями.
    fn plot(world: &mut World, hex: Hex, soils: &[Cube]) {
        let tile = world.tiles.get_mut(&hex).unwrap();
        (tile.logs, tile.pelts, tile.vein, tile.wet) = (0, 0, None, false);
        tile.soils = soils.to_vec();
        tile.surface();
    }

    #[test]
    fn layers_lie_in_order() {
        let (mut top, mut all) = ([0u32; 7], 0.0f32);
        for seed in 0..40 {
            for (q, r) in (-20..20).flat_map(|q| (-20..20).map(move |r| (q, r))) {
                let hex = Hex::new(q, r);
                if terrain::generate(seed, hex, 0.0).passable() {
                    let soils = soil::strata(seed, hex, 0.0);
                    // Снизу вверх: Г3 Г2 Г1 Т1 Т2 Т3, и каждого слоя не больше одного.
                    let rank = |c: &Cube| if c.matter == Matter::Clay { 2 - c.grade } else { 3 + c.grade };
                    assert!(soils.windows(2).all(|w| rank(&w[0]) < rank(&w[1])), "{soils:?}");
                    top[soils.last().map_or(6, |c| rank(c) as usize)] += 1;
                    all += 1.0;
                }
            }
        }
        let share = top.map(|n| n as f32 / all);
        println!("Г3 Г2 Г1 Т1 Т2 Т3 скала: {share:.3?}");
        let green: f32 = share[3..6].iter().sum();
        assert!((0.60..0.90).contains(&green) && share[6] < 0.08 && share[..6].iter().all(|&s| s > 0.02), "{share:?}");
    }

    #[test]
    fn digging_ends_at_the_rock() {
        let mut world = wise(1);
        let hex = Hex::new(2, 0);
        plot(&mut world, hex, &[clay(2), clay(0), turf(1)]);
        let mut seen = Vec::new();
        for (matter, want) in [(Matter::Turf, turf(1)), (Matter::Clay, clay(0)), (Matter::Clay, clay(2))] {
            world.settlers[0].carry = None;
            let thing = if matter == Matter::Turf { Thing::Turf } else { Thing::Clay };
            assert!(world.tiles[&hex].offers(thing));
            world.extract(0, hex, Tool::Hand, thing);
            assert_eq!(world.settlers[0].carry, Some((Item::Cube(matter), soil::LAYER)));
            assert_eq!(world.settlers[0].held_cubes(), vec![want; 3]);
            seen.push(world.tiles[&hex].terrain);
        }
        assert_eq!(seen, [Terrain::Clay, Terrain::Clay, Terrain::Floor]);
        // Глубже не копнуть, но ходить по плите можно.
        assert!(Thing::at(&world.tiles[&hex]).is_none() && Terrain::Floor.passable() && !Terrain::Floor.opaque());
    }

    #[test]
    fn any_cubes_make_a_layer_and_the_majority_paints_it() {
        let mut world = wise(1);
        let hex = Hex::new(2, 0);
        plot(&mut world, hex, &[]);
        // Лужа: вокруг сухо.
        for h in hex.neighbors() {
            world.tiles.get_mut(&h).unwrap().terrain = Terrain::Grass;
        }
        world.tiles.get_mut(&hex).unwrap().terrain = Terrain::Water;
        // Два кубика тёмной глины и один земли: в воде вырастает глина.
        world.yard.cubes[turf(0).index()] = 1;
        world.yard.cubes[clay(2).index()] = 2;
        for (matter, n) in [(Matter::Clay, 2), (Matter::Turf, 1)] {
            assert_eq!(world.tiles[&hex].terrain, Terrain::Water);
            world.take_cubes(0, matter, n);
            world.settlers[0].carry = Some((Item::Cube(matter), n));
            assert!(world.lay(0, matter, n, hex));
        }
        assert_eq!((world.tiles[&hex].top(), world.tiles[&hex].terrain), (Some(clay(2)), Terrain::Clay));
        assert!(world.tiles[&hex].heap.is_empty() && world.settlers[0].carry.is_none());
        // Слой отдаёт кубики одного цвета, а под ним снова вода.
        world.extract(0, hex, Tool::Hand, Thing::Clay);
        assert_eq!(world.settlers[0].held_cubes(), vec![clay(2); 3]);
        assert_eq!(world.tiles[&hex].terrain, Terrain::Water);
        assert_eq!(soil::prevailing(&[turf(0), clay(0), clay(1)]), Some(clay(1)), "поровну решает последний");
    }

    #[test]
    fn a_pot_is_as_strong_as_most_of_its_clay() {
        let mut world = wise(1);
        let mut lasts = |clay| {
            world.yard.ware = Ware::default();
            give_clay(&mut world, clay);
            assert!(world.mould(0));
            let grade = world.crock_grades()[0];
            (grade, world.earth.strength(grade))
        };
        let (weak, strong) = (lasts([2, 0, 1]), lasts([1, 0, 2]));
        assert_eq!((weak.0, strong.0), (0, 2));
        assert!(strong.1 > weak.1);
    }

    #[test]
    fn players_request_is_dug_and_filled() {
        let mut world = wise(1);
        world.lamps[0].fuel = ENDLESS;
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        let (from, to) = (Hex::new(3, 0), Hex::new(-3, 0));
        plot(&mut world, from, &[clay(1), turf(2)]);
        plot(&mut world, to, &[clay(0)]);
        world.toggle_chore(from, Chore::Dig);
        until(&mut world, 3_000, "выкопано", |w| w.tiles[&from].top() == Some(clay(1)));
        assert!(world.chores.is_empty());
        world.yard.cubes[turf(2).index()] = 6;
        world.toggle_chore(to, Chore::Fill);
        until(&mut world, 3_000, "уложено", |w| w.chores.is_empty());
        // Мостят тем, чего не жаль: какого сорта земля, решает тот, кто укладывал.
        assert_eq!(world.tiles[&to].top().map(|c| c.matter), Some(Matter::Turf));
        // Повторная просьба отменяет первую, а на костре не копают.
        world.toggle_chore(to, Chore::Dig);
        world.toggle_chore(to, Chore::Dig);
        world.toggle_chore(Hex::ORIGIN, Chore::Dig);
        assert!(world.chores.is_empty());
    }

    #[test]
    fn bricks_make_the_fire_thrifty() {
        let mut world = wise(1);
        world.yard.cubes[clay(2).index()] = 3;
        assert_eq!(
            chain(&world, Goal::Line),
            ["идти костёр", "взять глина ×3", "обжигать глину", "положить кирпич в кладку у костра"]
                .into_iter()
                .skip(1)
                .collect::<Vec<_>>()
        );
        assert_eq!(world.appetite(), 1.0);
        for n in 1..=3 {
            give_clay(&mut world, [0, 0, 3]);
            assert!(world.bake(0) && world.line_hearth(0, 3));
            assert_eq!(world.yard.hearth.len(), 3 * n);
        }
        assert!(world.settlers[0].carry.is_none() && (0.6..0.85).contains(&world.appetite()));
    }

    #[test]
    fn rich_soil_grows_faster() {
        let mut world = still_world();
        let hexes = [Hex::new(2, 0), Hex::new(0, 2), Hex::new(-2, 0)];
        for (hex, soil) in hexes.into_iter().zip([turf(0), turf(2), clay(1)]) {
            plot(&mut world, hex, &[soil]);
        }
        run(&mut world, 1_000);
        let [poor, rich, bare] = hexes.map(|h| world.tiles[&h].growth);
        assert!(rich > poor && poor > 0 && bare == 0, "{poor} {rich} {bare}");
    }

    /// Тихий день у негаснущего костра; весь двор из такой земли, и ничего на нём не растёт.
    fn calm_yard(soil: Cube) -> World {
        let mut world = wise(1);
        world.lamps[0].fuel = ENDLESS;
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        let yard: Vec<Hex> = world.safe.iter().copied().filter(|h| *h != Hex::ORIGIN).collect();
        for hex in yard {
            plot(&mut world, hex, &[soil]);
        }
        world
    }

    fn rule(world: &mut World, place: Place) -> Item {
        world.laws[RED_ROUND.index()].nature = Nature { size: Size::Plain, place, deviance: 0.0, step: 1.0 };
        let savour = Savour { edible: true, satiety: 60.0, taste: 0.8, gift: Gift::Health, force: 0.5, oily: false };
        for s in &mut world.settlers {
            let food = Food::raw(RED_ROUND);
            s.lore.push(Belief { food, savour, told_by: None, sure: true, carved: false });
        }
        Item::Fruit(Fruit { kind: RED_ROUND, size: Size::Plain, state: State::Fresh })
    }

    #[test]
    fn a_dropped_core_teaches_to_plant() {
        let mut world = calm_yard(turf(1));
        rule(&mut world, Place::Bush);
        world.settlers.truncate(1);
        let s = &mut world.settlers[0];
        s.truths.retain(|t| t.0 != Truth::Sprouts);
        s.pos = Hex::new(3, 0);
        let young = |w: &World| w.tiles.iter().find(|(_, t)| t.young).map(|(h, _)| *h);
        let mut eaten = 0;
        while young(&world).is_none() {
            world.tick += 1;
            world.drop_core(0, RED_ROUND);
            eaten += 1;
        }
        assert!((2..400).contains(&eaten), "{eaten}");
        let hex = young(&world).unwrap();
        // Пока не проросло, смотреть не на что.
        let look = |w: &mut World| {
            for _ in 0..200 {
                w.tick += 1;
                w.notice_sprout(0);
            }
            w.settlers[0].holds(Truth::Sprouts)
        };
        assert!(!look(&mut world));
        world.tiles.get_mut(&hex).unwrap().growth = 20;
        assert!(look(&mut world));
    }

    #[test]
    fn what_is_sown_ripens() {
        for place in [Place::Bush, Place::Tree, Place::Ground, Place::Under] {
            let mut world = calm_yard(turf(2));
            let item = rule(&mut world, place);
            *world.stock_mut(item) = 1;
            let hex = Hex::new(3, 0);
            let steps = chain(&world, Goal::Sow(hex));
            assert!(steps.last().unwrap().starts_with("сажать"), "{steps:?}");
            world.settlers[0].carry = Some((item, 1));
            let Item::Fruit(fruit) = item else { unreachable!() };
            assert!(world.sow(0, fruit, hex) && !world.sow(0, fruit, hex));
            world.settlers.clear();
            assert!(world.tiles[&hex].young && world.tiles[&hex].harvest().is_none());
            run(&mut world, 8_000);
            let crop = world.tiles[&hex].harvest().unwrap();
            assert!(crop.count() >= 2 && crop.place == place && !world.tiles[&hex].young, "{crop:?}");
        }
    }

    #[test]
    fn those_who_know_bring_dark_soil_home() {
        let mut world = calm_yard(turf(0));
        let item = rule(&mut world, Place::Bush);
        *world.stock_mut(item) = 60;
        let far = world.safe.iter().copied().find(|h| h.distance(Hex::ORIGIN) == 6).unwrap();
        plot(&mut world, far, &[turf(2)]);
        let sown = |w: &World| w.tiles.values().filter(|t| t.sown).map(|t| t.top().unwrap().grade).collect::<Vec<_>>();
        until(&mut world, 8_000, "посажено", |w| !sown(w).is_empty());
        assert_eq!(sown(&world), [2]);
        assert_eq!(world.tiles[&far].top(), None);

        // Кто не знает, сажает в какую придётся.
        let mut world = calm_yard(turf(0));
        let item = rule(&mut world, Place::Bush);
        *world.stock_mut(item) = 60;
        plot(&mut world, far, &[turf(2)]);
        for s in &mut world.settlers {
            s.truths.retain(|t| t.0 != Truth::RichSoil);
        }
        until(&mut world, 8_000, "посажено", |w| !sown(w).is_empty());
        assert_eq!(sown(&world), [0]);
    }

    #[test]
    fn rich_soil_shows_only_beside_the_poor() {
        let mut world = calm_yard(turf(2));
        let (hex, beside) = (Hex::new(3, 0), Hex::new(4, 0));
        assert!(!world.contrast(hex));
        plot(&mut world, beside, &[turf(0)]);
        assert!(world.contrast(hex) && !world.contrast(beside));
        world.tiles.get_mut(&beside).unwrap().growth = 90;
        assert!(!world.contrast(hex));
    }

    fn chain(world: &World, goal: Goal) -> Vec<String> {
        let plan = world.plan(&world.settlers[0], goal).unwrap();
        plan.iter().map(|a| format!("{} {}", a.verb(), a.object(world))).collect()
    }

    #[test]
    fn a_pot_is_moulded_dried_and_fired() {
        let mut world = wise(1);
        (world.yard.ware, world.settlers[0].carry) = (Ware::default(), None);
        assert!(world.plan(&world.settlers[0], Goal::Cook).is_none(), "без горшка не варят");
        // Сырой горшок огонь разрывает.
        give_clay(&mut world, [0, 0, POT_CLAY]);
        assert!(world.mould(0) && world.settlers[0].carry.is_none());
        assert!(world.fire_clay(0) && world.crock().is_none() && world.shards());
        assert!(!world.fire_clay(0), "обжигать больше нечего");
        // Сухой становится горшком.
        give_clay(&mut world, [0, 0, POT_CLAY]);
        world.mould(0);
        while world.drying().unwrap() < 1.0 {
            world.dry();
        }
        assert!(world.fire_clay(0) && world.crock() == Some(0.0));
        assert!(world.plan(&world.settlers[0], Goal::Cook).is_some());
        // Он стареет на глазах и однажды раскалывается.
        let mut wear = 0.0;
        while let Some(now) = world.crock() {
            assert!(now >= wear);
            wear = now;
            world.wear_crock();
        }
        assert!(wear > 0.8 && world.shards());
    }

    #[test]
    fn cooking_unfolds_into_verbs() {
        let mut world = wise(1);
        world.settlers[0].pos = Hex::new(4, 0);
        // Какой плод сварят, решает мир; цепочка у всех одна.
        let steps = chain(&world, Goal::Cook);
        let fruit = steps[1].strip_prefix("взять ").and_then(|s| s.rsplit_once(" ×")).unwrap().0.to_string();
        assert!(fruit.ends_with("плод"), "{steps:?}");
        assert_eq!(steps[0], "идти костёр");
        assert_eq!(steps[2], format!("положить {fruit} в горшок"));
        assert_eq!(steps[3..], ["взять палки ×1", "положить палки в костёр", "варить похлёбку"]);
    }

    #[test]
    fn clothes_are_sewn_when_there_are_none() {
        let mut world = wise(1);
        world.settlers[0].pos = Hex::new(4, 0);
        *world.stock_mut(Item::Pelt) = 2;
        assert_eq!(
            chain(&world, Goal::Dress(Wear::Cloak)),
            ["идти костёр", "взять тёмный мех ×2", "шить плащ", "надеть плащ"]
        );
    }

    fn furnish(world: &mut World, piece: Piece, pos: Hex, owner: Option<u32>) {
        world.furniture.push(Furniture { pos, piece, owner, done: true, make: Make::Cane, state: 1.0, paint: None });
    }

    #[test]
    fn a_bed_grows_from_grass_to_cane() {
        let mut world = wise(1);
        world.settlers[0].pos = Hex::new(1, 0);
        *world.stock_mut(Item::Fiber) = 4 + ROPE_FIBER;
        let spot = world.spot_for(&world.settlers[0], Piece::Bed).unwrap();
        let there = format!("идти точка {}, {}", spot.q, spot.r);
        assert_eq!(chain(&world, Goal::Furnish(Piece::Bed, spot)), ["взять трава ×4", &there, "стелить траву"]);
        furnish(&mut world, Piece::Bed, spot, Some(0));
        world.furniture[0].make = Make::Grass;
        *world.stock_mut(Item::Cane) = 6;
        assert_eq!(world.lowly(&world.settlers[0]), Some(spot));
        let cane = chain(&world, Goal::Refit(Piece::Bed, spot, Make::Cane));
        assert_eq!(cane[..2], ["взять трава ×3", "скручивать верёвку"]);
        assert_eq!(cane.last().unwrap(), "вязать кровать из бамбука");
        // Лежанка слёживается, а от старой кровати остаётся подстилка.
        for make in [Make::Cane, Make::Grass] {
            (world.furniture[0].make, world.furniture[0].done) = (make, true);
            for _ in 0..80 {
                world.furniture[0].done.then(|| world.wear_out(0));
            }
            assert!(!world.furniture[0].done && world.furniture[0].make == Make::Grass);
            world.furniture[0].state = 1.0;
        }
        // Доски служат всегда.
        (world.furniture[0].make, world.furniture[0].done) = (Make::Plank, true);
        (0..500).for_each(|_| world.wear_out(0));
        assert!(world.furniture[0].done);
    }

    #[test]
    fn cane_is_cut_with_an_edge_and_grows_back() {
        let mut world = wise(1);
        let hex = Hex::new(2, 0);
        let tile = world.tiles.get_mut(&hex).unwrap();
        (tile.terrain, tile.crop, tile.logs, tile.growth) = (Terrain::Bamboo, None, 0, GROWTH_MAX);
        world.extract(0, hex, Tool::Hand, Thing::Bamboo);
        assert!(world.settlers[0].carry.is_none(), "руками не взять");
        world.settlers[0].has_flake = true;
        world.extract(0, hex, Tool::Flake, Thing::Bamboo);
        assert_eq!(world.settlers[0].carry, Some((Item::Cane, 4)));
        assert!(Thing::at(&world.tiles[&hex]).is_none());
        world.lamps[0].fuel = ENDLESS;
        world.settlers.clear();
        run(&mut world, 12_000);
        assert_eq!(Thing::at(&world.tiles[&hex]), Some(Thing::Bamboo));
    }

    #[test]
    fn everyone_has_their_own_norm_of_sleep() {
        let people: Vec<Settler> = (0..500).map(|id| Settler::new(1, id, Hex::ORIGIN)).collect();
        let needs: Vec<f32> = people.iter().map(Settler::sleep_need).collect();
        let mean = needs.iter().sum::<f32>() / 500.0;
        let usual = needs.iter().filter(|n| (7.0..=9.0).contains(*n)).count();
        assert!((7.8..8.5).contains(&mean) && needs.iter().all(|n| (6.0..=10.0).contains(n)), "{mean}");
        assert!((280..420).contains(&usual), "в обычную норму укладываются {usual} из 500");

        let mut world = pair_of([Trait::Kind, Trait::Careful], [Trait::Kind, Trait::Careful]);
        world.settlers.truncate(1);
        let pos = world.settlers[0].pos;
        furnish(&mut world, Piece::Bed, pos, Some(0));
        let s = &mut world.settlers[0];
        (s.fatigue, s.plan, s.work) = (crate::sleep::SLEEPY, [Action::Sleep].into(), 1);
        let need = s.sleep_need() * crate::sleep::HOUR;
        let took = crate::sleep::SLEEPY / world.repose(&world.settlers[0]);
        assert!((took - need).abs() < 5.0, "{took} вместо {need}");
        world.furniture.clear();
        assert!(crate::sleep::SLEEPY / world.repose(&world.settlers[0]) > 1.2 * need, "на земле не выспаться");
    }

    /// Первый у костра куёт, второй спит в стольких шагах от него.
    fn smithy(steps: i32) -> World {
        let mut world = pair_of([Trait::Kind, Trait::Careful], [Trait::Grumpy, Trait::Careful]);
        world.settlers[0].pos = Hex::new(1, 0);
        world.settlers[1].pos = Hex::new(1 + steps, 0);
        for (s, action) in world.settlers.iter_mut().zip([Action::Forge, Action::Sleep]) {
            (s.plan, s.work, s.fatigue) = ([action].into(), 1, 60.0);
            s.truths.retain(|t| !matches!(t.0, Truth::NoiseWakes | Truth::SleepApart | Truth::SleepTogether));
        }
        world
    }

    #[test]
    fn noise_wakes_and_teaches() {
        let mut world = smithy(2);
        let quiet = { world.settlers[1].resting() * 0.78 };
        assert!(world.disturbs(&world.settlers[0]) && world.repose(&world.settlers[1]) < quiet);
        for _ in 0..2_000 {
            world.tick += 1;
            world.toss(1);
        }
        let s = &world.settlers[1];
        assert!(!s.asleep() && s.drowsy && s.holds(Truth::NoiseWakes) && world.settlers[0].holds(Truth::NoiseWakes));
        assert!(s.grudges.iter().any(|g| g.deed == Deed::Noise && g.by == 0), "{:?}", s.grudges);
        assert!(world.bedtime(s) < crate::sleep::SLEEPY, "разбуженный досыпает");
        // Теперь, пока рядом спят, первому меньше хочется греметь.
        (world.settlers[1].plan, world.settlers[1].work) = ([Action::Sleep].into(), 1);
        assert!(world.courtesy(&world.settlers[0], Goal::Forge) < 0.6);
        assert_eq!(world.courtesy(&world.settlers[0], Goal::Twist), 1.0);
        // Не слышно — не мешает.
        let mut world = smithy(9);
        (0..2_000).for_each(|_| {
            world.tick += 1;
            world.toss(1);
        });
        assert!(world.settlers[1].asleep() && !world.disturbs(&world.settlers[0]));
    }

    #[test]
    fn people_learn_to_sleep_apart_or_together() {
        let mut world = pair_of([Trait::Kind, Trait::Careful], [Trait::Kind, Trait::Careful]);
        (world.settlers[1].plan, world.settlers[1].work) = ([Action::Sleep].into(), 1);
        assert!(world.bedtime(&world.settlers[0]) < crate::sleep::SLEEPY);
        world.settlers[0].truths.retain(|t| t.0 != Truth::SleepTogether);
        assert_eq!(world.bedtime(&world.settlers[0]), crate::sleep::SLEEPY);

        let bed = world.spot_for(&world.settlers[0], Piece::Bed).unwrap();
        furnish(&mut world, Piece::Bed, bed, Some(0));
        world.hubbub = world.tiles.keys().map(|&h| (h, 1.0 - 0.1 * h.distance(Hex::ORIGIN) as f32)).collect();
        for _ in 0..3 {
            let mut options = Vec::new();
            world.weigh_shift(0, &mut options);
            let Some(&(Goal::Shift(to), _)) = options.first() else { break };
            let mut work = 0;
            while world.shift_bed(0, to, &mut work) == Some(false) {}
        }
        assert!(world.furniture[0].pos.distance(Hex::ORIGIN) > bed.distance(Hex::ORIGIN).min(3), "постель не уехала");
        world.settlers[0].truths.retain(|t| t.0 != Truth::SleepApart);
        world.hubbub.values_mut().for_each(|v| *v *= 2.0);
        let mut options = Vec::new();
        world.weigh_shift(0, &mut options);
        assert!(options.is_empty());
    }

    #[test]
    fn meals_are_taken_to_the_table() {
        let mut world = wise(1);
        world.settlers[0].pos = Hex::new(1, 0);
        let table = world.spot_for(&world.settlers[0], Piece::Table).unwrap();
        furnish(&mut world, Piece::Table, table, None);
        let bench = world.spot_for(&world.settlers[0], Piece::Bench).unwrap();
        furnish(&mut world, Piece::Bench, bench, Some(0));
        world.settlers[0].sniff_all();
        let steps = chain(&world, Goal::Eat);
        let fruit = steps[0].strip_prefix("взять ").and_then(|s| s.strip_suffix(" ×1")).unwrap().to_string();
        assert_eq!(steps, [format!("взять {fruit} ×1"), "идти лавка".into(), format!("есть {fruit}")]);
        world.settlers[1].pos = bench;
        assert_eq!(chain(&world, Goal::Eat), [format!("взять {fruit} ×1"), format!("есть {fruit}")]);
    }

    #[test]
    fn things_of_the_dead_are_inherited() {
        let mut world = wise(1);
        furnish(&mut world, Piece::Bed, Hex::new(3, 0), Some(0));
        world.settlers[0].health = -5.0;
        run(&mut world, 12);
        assert!(world.furniture[0].owner.is_some_and(|id| id != 0));
    }

    /// Ровная поляна во тьме: костёр, дорога в `far` гексов и человек на её конце.
    fn wilds(far: i32) -> World {
        let mut world = wise(1);
        world.settlers.truncate(1);
        for q in -far - 8..=far + 8 {
            for r in -far - 8..=far + 8 {
                let hex = Hex::new(q, r);
                if hex.distance(Hex::ORIGIN) <= far as u32 + 8 {
                    world.remember(hex);
                    let tile = world.tiles.get_mut(&hex).unwrap();
                    (tile.terrain, tile.crop, tile.logs, tile.heap) = (Terrain::Grass, None, 0, Vec::new());
                }
            }
        }
        world.settlers[0].pos = Hex::new(far, 0);
        world.relight();
        world
    }

    fn mighty(might: impl Fn(f32) -> bool) -> u64 {
        (0..).find(|&face| might(Settler { face, ..Settler::new(1, 0, Hex::ORIGIN) }.might())).unwrap()
    }

    #[test]
    fn shades_value_their_lives() {
        let mut world = wise(3);
        for _ in 0..12_000 {
            world.tick();
            for s in world.shades.iter().filter(|s| s.held.is_none() && s.stun == 0) {
                assert!(s.melt < crate::shade::MELT_MAX, "сама на свет не полезет: {s:?}");
            }
        }
    }

    #[test]
    fn darkness_eating_the_land_lures_shades() {
        let mut world = wise(1);
        world.lamps[0].fuel = ENDLESS;
        let hex = Hex::new(14, 0);
        world.settlers.iter_mut().for_each(|s| s.pos = Hex::new(1, 0));
        (0..10).for_each(|_| {
            world.tick = (world.tick / 80 + 1) * 80;
            world.haunt();
        });
        assert!(world.shades.is_empty(), "у костра тихо");
        world.feast(vec![hex; 300]);
        world.tick = (world.tick / 80 + 1) * 80;
        world.haunt();
        assert_eq!(world.shades.len(), 1);
        assert!(world.shades[0].pos.distance(hex) <= 1);
    }

    #[test]
    fn one_shade_snuffs_and_another_drags() {
        let mut world = wilds(16);
        let at = world.settlers[0].pos;
        world.settlers[0].torch = 400;
        world.relight();
        // Пока факел горит, хватать некого, а гасить есть что.
        world.shades.push(Shade { nerve: 100.0, ilk: Ilk::Snatcher, might: 1.5, ..Shade::new(98, Hex::new(22, 0)) });
        world.shades.push(Shade { nerve: 100.0, ilk: Ilk::Snuffer, might: 1.5, ..Shade::new(99, Hex::new(21, 0)) });
        for _ in 0..200 {
            world.haunt();
            world.relight();
            world.tick += 1;
            if world.shades.iter().any(|s| s.grip.is_some()) {
                break;
            }
            // Промахнулись — пробуют снова.
            for s in &mut world.shades {
                s.nerve = 100.0;
            }
        }
        assert_eq!((world.settlers[0].torch, world.stats.doused, world.stats.seized), (0, 1, 1));
        for _ in 0..60 {
            world.haunt();
            world.relight();
            world.tick += 1;
        }
        let gone = world.settlers[0].pos;
        assert!(gone.distance(Hex::ORIGIN) >= at.distance(Hex::ORIGIN) + 4, "{gone:?}");
        assert_eq!(world.weigh(0), [(Goal::Struggle, 10.0)]);
        // Вырвавшегося тень какое-то время не трогает.
        (0..4_000).any(|_| {
            world.tick += 1;
            world.wrest(0)
        });
        assert!(world.gripped(world.settlers[0].id).is_none() && world.threat_to(0).is_none());
    }

    #[test]
    fn only_light_kills_a_shade() {
        let mut world = wilds(14);
        world.settlers[0].face = mighty(|m| m > 1.4);
        world.shades.push(Shade { might: 0.6, ..Shade::new(99, Hex::new(15, 0)) });
        for _ in 0..5 {
            assert!(world.strike(0, 99));
        }
        assert_eq!((world.stats.kills, world.shades.len()), (0, 1));
        until(&mut world, 1, "хватка", |_| true);
        while !world.seize(0, 99) {
            world.tick += 1;
            world.shades[0].pos = Hex::new(15, 0);
        }
        (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Haul(99), [Action::Haul(99)].into());
        world.shades[0].might = 0.01;
        until(&mut world, 400, "тень на свету", |w| w.stats.kills == 1);
        assert!(world.is_safe(world.settlers[0].pos) && world.settlers[0].fear < FEAR_MAX);
        assert_eq!(world.tiles.values().map(|t| t.pelts).sum::<u32>(), 4);
    }

    #[test]
    fn a_friend_with_a_torch_makes_up_for_strength() {
        let mut world = wilds(16);
        world.settlers[0].face = mighty(|m| (0.95..1.0).contains(&m));
        let shade = Shade { stun: 5, ..Shade::new(99, Hex::new(17, 0)) };
        assert_eq!(world.hunts(&world.settlers[0], &shade), None);
        world.spawn(Hex::new(15, 0));
        world.settlers[1].torch = 500;
        assert!(world.hunts(&world.settlers[0], &shade).is_some());
        world.settlers[0].truths.retain(|t| t.0 != Truth::LightMelts);
        assert_eq!(world.hunts(&world.settlers[0], &shade), None);
    }

    #[test]
    fn stone_stops_sound_but_not_around_the_corner() {
        let mut world = wilds(6);
        let (here, behind) = (Hex::new(-2, 0), Hex::new(2, 0));
        let open = world.loudness(6, here, behind);
        // Стена из трёх камней: обойти можно, но звук слабее.
        for h in [Hex::new(0, 0), Hex::new(0, 1), Hex::new(1, -1)] {
            world.tiles.get_mut(&h).unwrap().terrain = Terrain::Rock;
        }
        let bent = world.loudness(6, here, behind);
        assert!(bent > 0.0 && bent < open, "{bent} {open}");
        assert!(!world.wave(here, 6.5).ears.contains_key(&Hex::new(0, 0)));
        // Каменный мешок не пропускает ничего.
        for h in behind.neighbors() {
            world.tiles.get_mut(&h).unwrap().terrain = Terrain::Rock;
        }
        assert_eq!(world.loudness(8, here, behind), 0.0);
    }

    #[test]
    fn the_fire_speaks_for_itself() {
        let mut world = wise(1);
        let mut at = |fuel| {
            world.lamps[0].fuel = fuel;
            world.blaze()
        };
        assert_eq!(
            [0.0, 3.0, 10.0, 30.0, 45.0].map(&mut at),
            [Blaze::Out, Blaze::Embers, Blaze::Low, Blaze::Steady, Blaze::High]
        );
        // Лишнее влезает, но не без предела.
        world.lamps[0].feed(1_000.0);
        assert_eq!(world.lamps[0].fuel, 60.0);
        // На слабом огне не варят: сперва подбрасывают.
        world.lamps[0].fuel = 8.0;
        world.yard.woodpile[Cut::Billet as usize][0] += 20;
        assert!(!world.hot());
        let plan = world.plan(&world.settlers[0], Goal::Harden).unwrap();
        assert!(matches!(
            plan.iter().find(|a| matches!(a, Action::Put(..))),
            Some(Action::Put(_, _, crate::plan::Into::Lamp(_)))
        ));
    }

    #[test]
    fn talking_builds_bonds() {
        let mut world = wise(1);
        run(&mut world, 6_000);
        assert!(world.stats.talks > 5, "{:?}", world.stats);
        assert!(world.regards.values().any(|r| r.liking.abs() > 5.0));
    }

    #[test]
    fn busy_hands_are_freed_first() {
        let mut world = wise(1);
        world.settlers[0].pos = Hex::new(4, 0);
        world.settlers[0].carry = Some((Item::Wood(Cut::Stick), 4));
        world.settlers[0].sniff_all();
        let meal = world.food_for(&Settler::new(1, 0, Hex::new(1, 0))).unwrap().label();
        assert_eq!(
            chain(&world, Goal::Eat),
            ["идти костёр", "положить палки в запас", &format!("взять {meal} ×1"), &format!("есть {meal}")]
        );
    }

    #[test]
    fn eats_on_the_go_but_not_asleep() {
        let mut world = wise(1);
        world.settlers.truncate(1);
        let eat = Side { goal: Goal::Eat, action: Action::Eat(Item::Stew(RED_ROUND)), work: 1 };
        let s = &mut world.settlers[0];
        s.hunger = 50.0;
        s.side = Some(eat);
        s.plan = [Action::Sleep].into();
        assert_eq!(s.doing(Slots::HEAD), Some(Action::Sleep));
        world.act(0);
        assert_eq!(world.settlers[0].side.unwrap().work, 1);

        world.settlers[0].plan = [Action::Go { to: Hex::new(50, 0), reach: 0 }].into();
        assert!(matches!(world.settlers[0].doing(Slots::LEGS), Some(Action::Go { .. })));
        assert_eq!(world.settlers[0].doing(Slots::HEAD), Some(eat.action));
        world.act(0);
        assert_eq!(world.settlers[0].side.unwrap().work, 2);
    }

    /// Разгар прилива, все спят у костра, теней нет. Столько он ещё продлится.
    fn onslaught(people: usize, left: u64) -> World {
        let mut world = wise(1);
        world.settlers.truncate(people);
        world.tick = 2_400;
        world.sea = Sea { tide: Tide::High, until: 2_400 + left, level: 1.0, strength: 1.0, count: 1 };
        world.lamps[0].fuel = ENDLESS;
        world.relight();
        for s in &mut world.settlers {
            (s.hunger, s.loneliness, s.fatigue) = (0.0, 0.0, 60.0);
            s.goal = Goal::Sleep;
            s.plan = [Action::Sleep].into();
            s.work = 1;
        }
        world
    }

    #[test]
    fn sentinel_holds_the_sleepwalker() {
        let mut world = onslaught(2, 600);
        world.tick();
        let guard = world.watch.unwrap().who;
        let other = world.settlers.iter().position(|s| s.id != guard).unwrap();
        assert!(world.settlers[other].asleep());
        world.sleepwalk(other);
        run(&mut world, 150);
        assert_eq!((world.stats.saved, world.stats.lured), (1, 0), "{:?}", world.log);
    }

    #[test]
    fn nobody_holds_the_lonely_sleepwalker() {
        let mut world = onslaught(1, 600);
        world.tick();
        assert!(world.watch.is_none());
        world.sleepwalk(0);
        run(&mut world, 300);
        assert_eq!((world.stats.saved, world.stats.lured), (0, 1), "{:?}", world.log);
        // Проснуться успевают раньше, чем потеряться насовсем.
        assert!(world.settlers.len() == 1 && world.is_safe(world.settlers[0].pos));
    }

    #[test]
    fn watch_is_handed_over() {
        let mut world = onslaught(3, 750);
        world.tick();
        let first = world.watch.unwrap().who;
        run(&mut world, 500);
        assert_ne!(world.watch.unwrap().who, first);
        run(&mut world, 300);
        assert!(world.watch.is_none());
    }

    #[test]
    fn shades_drink_lanterns_until_the_knock() {
        // Одному сторожить некого ставить, а вдвоём кто-то не спит.
        let night = |people: usize| {
            let mut world = onslaught(people, 600);
            let post = world
                .reachable(Hex::new(1, 0), false)
                .into_keys()
                .filter(|h| h.distance(Hex::ORIGIN) == 6)
                .min_by_key(|h| (h.q, h.r))
                .unwrap();
            world.lamps.push(Lamp { pos: post, fuel: 10.0, oil: true, fire: false });
            let (x, y) = post.to_plane();
            world.shades.push(Shade::new(100, Hex::from_plane(x * 2.0, y * 2.0)));
            run(&mut world, 550);
            world
        };
        let (dark, lit) = (night(1), night(2));
        assert_eq!(dark.stats.snuffed, 1, "{:?}", dark.log);
        assert_eq!(lit.stats.snuffed, 0, "{:?}", lit.log);
    }

    fn until(world: &mut World, ticks: u64, what: &str, done: impl Fn(&World) -> bool) {
        for _ in 0..ticks {
            if done(world) {
                return;
            }
            world.tick();
        }
        panic!("не дождались: {what}; {:?} {:?}", world.fallen, world.log);
    }

    #[test]
    fn the_dead_are_named_mourned_and_inherited() {
        let mut world = wise(1);
        run(&mut world, 300);
        world.change_bond(0, 1, 60.0);
        world.settlers[0].health = -5.0;
        (world.settlers[0].hunger, world.settlers[0].chill) = (0.0, 0.0);
        world.settlers[0].pos = Hex::new(1, 0);
        let name = world.settlers[0].name;
        world.tick();
        assert_eq!((world.fallen[0].cause, world.fallen[0].taken), ("раны", false));
        assert_eq!(world.restless(), Some(name));
        until(&mut world, 1_500, "столбик", |w| w.fallen[0].grave.is_some());
        let heir = world.settlers.iter().find(|s| s.garments.iter().any(|g| g.memory == Some(name)));
        assert_eq!(heir.map(|s| s.id), Some(1));
        until(&mut world, 3_000, "поминки", |w| w.fallen[0].mourned);
        assert_eq!(world.restless(), None);
    }

    #[test]
    fn writing_is_first_guessed_by_a_name_post_and_then_read_off_the_bark() {
        let mut world = wise(1);
        run(&mut world, 300);
        for s in &mut world.settlers {
            s.truths.retain(|t| t.0 != Truth::Writing);
        }
        world.yard.woodpile[Cut::Bark as usize][0] = 5;
        // Кто не додумался до письма, коры не режет.
        let mut options = Vec::new();
        world.weigh_records(1, &mut options);
        assert!(!options.iter().any(|o| matches!(o.0, Goal::Inscribe(_))));
        // Столбик с именем у огня: ходящему мимо однажды приходит мысль.
        world.settlers[0].health = -5.0;
        world.settlers[0].pos = Hex::new(1, 0);
        world.tick();
        until(&mut world, 1_500, "столбик", |w| w.fallen[0].grave.is_some());
        let grave = world.fallen[0].grave.unwrap();
        let mut steps = 0;
        while !world.settlers[0].holds(Truth::Writing) {
            world.tick += 1;
            world.settlers[0].pos = grave.neighbors()[steps % 6];
            world.notice_marks(0);
            steps += 1;
            assert!(steps < 5_000, "не догадались");
        }
        assert!(world.log.iter().any(|l| l.1.contains("знак на коре = хранит знание")));
        // А новичок узнаёт о письме, прочтя первый же знак.
        world.spawn(Hex::new(1, 0));
        let k = world.settlers.len() - 1;
        world.settlers[k].truths.retain(|t| t.0 != Truth::Writing);
        let pos = Hex::new(-2, 1);
        world.tablets.push(Tablet {
            pos,
            signs: vec![crate::record::Sign { id: 1, note: Note::Truth(Truth::FireParts), by: 0 }],
        });
        world.peruse(k, pos);
        assert!(world.settlers[k].holds(Truth::Writing));
    }

    #[test]
    fn who_has_something_to_write_looks_for_bark_and_rare_knowledge_presses_harder() {
        let mut world = wise(1);
        let cuts = Truth::Yields(Tool::Flake, Thing::Trunk);
        let trunk = Hex::new(2, 0);
        let tile = world.tiles.get_mut(&trunk).unwrap();
        (tile.terrain, tile.bare, tile.sticks, tile.logs, tile.crop) = (Terrain::Tree, false, 0, 0, None);
        assert_eq!(Thing::at(&world.tiles[&trunk]), Some(Thing::Trunk));
        world.yard.woodpile[Cut::Bark as usize] = Default::default();
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch, s.has_flake, s.goal) = (Hex::new(1, 0), None, 0, true, Goal::Idle);
            s.truths.retain(|t| t.0 != cuts && t.0 != Truth::Writing);
        }
        let options = |w: &World| {
            let mut options = Vec::new();
            w.weigh_records(0, &mut options);
            options
        };
        assert!(options(&world).is_empty(), "до письма не додумались");
        // Писать есть что, а не на чем: пробуют скол на стволе.
        world.settlers[0].realize(Truth::Writing, Source::Seen);
        assert!(options(&world).iter().any(|o| matches!(o.0, Goal::Probe(Tool::Flake, Thing::Trunk, _))));
        world.yard.woodpile[Cut::Bark as usize][0] = 5;
        let common = options(&world).iter().find(|o| matches!(o.0, Goal::Inscribe(_))).unwrap().1;
        // Это помнит он один — тянет записать сильнее.
        let Some(Note::Truth(main)) = world.note_from(&world.settlers[0]) else { panic!("писать нечего") };
        for s in world.settlers.iter_mut().skip(1) {
            s.truths.retain(|t| t.0 != main);
        }
        let rare = options(&world).iter().find(|o| matches!(o.0, Goal::Inscribe(_))).unwrap().1;
        assert!(rare > common, "{rare} {common}");
        // Чем дольше откладывают, тем сильнее тянет, а вырежут — и отпустит. Но сперва стелют постель.
        world.brood(0);
        world.tick += 2_400;
        world.brood(0);
        let pull = |w: &World| {
            let carve = |o: (Goal, f32)| if let Goal::Inscribe(hex) = o.0 { Some((hex, o.1)) } else { None };
            options(w).into_iter().find_map(carve).unwrap()
        };
        assert_eq!(pull(&world).1, rare, "спать не на чем, не до знаков");
        let owner = world.settlers[0].id;
        furnish(&mut world, Piece::Bed, Hex::new(-2, 0), Some(owner));
        let (hex, late) = pull(&world);
        assert!(late > rare + 0.05, "{late} {rare}");
        assert!(world.inscribe(0, hex) && world.settlers[0].unsaid.is_none());
    }

    #[test]
    fn who_has_nothing_to_carve_with_scratches_the_rock() {
        let mut world = wise(1);
        let rock = Hex::new(2, 0);
        let tile = world.tiles.get_mut(&rock).unwrap();
        (tile.terrain, tile.sticks, tile.logs, tile.crop) = (Terrain::Rock, 0, 0, None);
        assert_eq!(Thing::at(&world.tiles[&rock]), Some(Thing::Rock));
        world.yard.woodpile[Cut::Bark as usize][0] = 5;
        let chips = Truth::Yields(Tool::Stone, Thing::Rock);
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch, s.has_flake, s.has_stone) = (Hex::new(1, 0), None, 0, false, true);
            s.goal = Goal::Idle;
            s.truths.retain(|t| t.0 != chips);
        }
        world.settlers[0].realize(Truth::Writing, Source::Seen);
        let wants = |w: &World| {
            let mut options = Vec::new();
            w.weigh_records(0, &mut options);
            options
        };
        // Кора есть, а скола никто не видел: вырезать нечем, и камнем царапают скалу.
        let found = wants(&world);
        assert!(matches!(found[..], [(Goal::Probe(Tool::Stone, Thing::Rock, _), _)]), "{found:?}");
        // Кто знает про скол, тот отобьёт его по дороге.
        world.settlers[0].realize(chips, Source::Seen);
        assert!(matches!(wants(&world)[..], [(Goal::Inscribe(_), _)]));
    }

    #[test]
    fn bark_is_kept_in_store_by_those_who_know_its_uses() {
        let mut world = wise(1);
        let tile = world.tiles.get_mut(&Hex::new(2, 0)).unwrap();
        (tile.terrain, tile.bare, tile.sticks, tile.logs, tile.crop) = (Terrain::Tree, false, 0, 0, None);
        let uses = [
            Truth::Writing,
            Truth::LidKeeps,
            Truth::SuppleBark,
            Truth::SuppleFiber,
            Truth::Softens,
            Truth::Leaches,
            Truth::BarkLasts,
        ];
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch, s.has_flake, s.goal) = (Hex::new(1, 0), None, 0, true, Goal::Idle);
            s.truths.retain(|t| !uses.contains(&t.0));
        }
        world.settlers[0].realize(Truth::Yields(Tool::Flake, Thing::Trunk), Source::Seen);
        world.yard.woodpile[Cut::Bark as usize] = Default::default();
        world.yard.woodpile[Cut::Bark as usize][0] = 1;
        let goes = |w: &World| w.weigh(0).iter().any(|o| matches!(o.0, Goal::Gather(Item::Wood(Cut::Bark), _)));
        assert!(!goes(&world), "не знает, зачем она");
        world.settlers[0].realize(Truth::Writing, Source::Seen);
        assert!(goes(&world));
        world.yard.woodpile[Cut::Bark as usize][0] = 2;
        assert!(!goes(&world), "на знаки хватит");
        for t in uses {
            world.settlers[0].realize(t, Source::Seen);
        }
        assert_eq!(world.bark_to_keep(&world.settlers[0]), 4);
        world.yard.woodpile[Cut::Bark as usize][0] = 4;
        assert!(!goes(&world), "лишнего не носят");
    }

    #[test]
    fn a_quiet_carver_finishes_the_sign() {
        let mut world = wise(1);
        let hex = Hex::new(2, 1);
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.has_flake) = (Hex::new(1, 1), 0, true);
        s.carry = Some((Item::Wood(Cut::Bark), 1));
        (s.goal, s.plan) = (Goal::Inscribe(hex), [Action::Inscribe(hex)].into());
        let options = world.weigh(0);
        let score = |goal| options.iter().find(|o| o.0 == goal).unwrap().1;
        // Рядом спят, и режут вполсилы. Кору всё равно не уносят обратно.
        assert!(0.7 * score(Goal::Inscribe(hex)) > score(Goal::Return));
    }

    #[test]
    fn shades_keep_what_the_dark_took() {
        let mut world = wise(1);
        world.settlers[0].pos = Hex::new(25, 0);
        world.settlers[0].fear = FEAR_MAX;
        world.tick();
        assert!(world.fallen[0].taken && world.fallen[0].cause == "тьма");
        world.fallen[0].mourned = true;
        assert!(world.restless().is_some());
        let pos = world.settlers[0].pos;
        world.shades.push(Shade { melt: crate::shade::MELT_MAX, ..Shade::new(99, pos) });
        world.haunt();
        assert!(world.restless().is_none());
        assert!(world.settlers.iter().any(|s| s.garments.iter().any(|g| g.memory.is_some())));
    }

    #[test]
    fn the_dark_grows_on_what_it_is_given() {
        use crate::odds::Law;
        let mut world = wise(1);
        let (plain, rich) = (Hex::new(30, 0), Hex::new(32, 0));
        for h in [plain, rich] {
            world.remember(h);
            world.tiles.get_mut(&h).unwrap().dark_since = Some(0);
        }
        world.sites.push(rich);
        world.tick = MEMORY_TICKS + 1;
        world.forget();
        let fed = 2.0 * world.law(Law::HexFeeds) + world.law(Law::BuiltFeeds);
        assert!((world.dark - fed).abs() < 1e-3, "где что-то было, там сытнее: {}", world.dark);
        // Человек, оставшийся во тьме, кормит её больше любых мест, когда забудут землю под ним.
        let lies = Hex::new(25, 0);
        world.remember(lies);
        world.settlers[0].pos = lies;
        world.settlers[0].fear = FEAR_MAX;
        world.part();
        assert_eq!((world.stats.swallowed, world.bodies.len()), (0, 1), "тело лежит, пока земля помнится");
        world.tiles.get_mut(&lies).unwrap().dark_since = Some(0);
        world.forget();
        assert_eq!((world.stats.swallowed, world.bodies.len()), (1, 0));
        assert!((world.dark - fed - world.law(Law::Swallowed)).abs() < 1e-2);
        // А с каждой растаявшей тенью слабеет.
        let before = world.dark;
        world.shades.push(Shade { melt: crate::shade::MELT_MAX, ..Shade::new(99, Hex::new(3, 0)) });
        world.haunt();
        assert!((before - world.dark - world.law(Law::ShadeCost)).abs() < 1e-2);
        // Умерший у костра ей не достаётся.
        world.settlers[0].pos = Hex::new(1, 0);
        world.settlers[0].hunger = 100.0;
        world.settlers[0].health = 0.0;
        let before = world.dark;
        world.part();
        assert_eq!((world.stats.swallowed, world.dark), (1, before));
    }

    #[test]
    fn a_stronger_dark_sends_more_and_bigger_shades() {
        let mut world = wise(1);
        let per = world.law(crate::odds::Law::PerShade);
        world.bait = 130.0;
        assert_eq!(world.shade_limit(), 1);
        world.bait = 650.0;
        assert_eq!(world.shade_limit(), 4);
        world.dark = 3.0 * per;
        assert_eq!(world.shade_limit(), 7, "сильная тьма приводит больше");
        world.bait = 130.0;
        assert_eq!(world.shade_limit(), 4, "и на меньшее");
        // Тихо сидящих у костра не тревожит и сильная.
        world.bait = 0.0;
        assert_eq!(world.shade_limit(), 0);
        world.lamps[0].fuel = ENDLESS;
        world.settlers.iter_mut().for_each(|s| s.pos = Hex::new(1, 0));
        world.dark = 2.0 * world.law(crate::odds::Law::Ripen);
        world.feast(vec![Hex::new(14, 0); 300]);
        world.tick = (world.tick / 80 + 1) * 80;
        world.haunt();
        assert!(world.shades[0].might > 1.0, "сытая тьма родит крупных: {}", world.shades[0].might);
    }

    #[test]
    fn paired_snatcher_strikes_once_the_torch_is_out() {
        let douse = |dark: f32| {
            let mut world = wilds(16);
            world.dark = dark;
            world.settlers[0].torch = 400;
            world.relight();
            world.shades.push(Shade { ilk: Ilk::Snatcher, ..Shade::new(98, Hex::new(24, 0)) });
            world.shades.push(Shade { nerve: 100.0, ilk: Ilk::Snuffer, might: 1.5, ..Shade::new(99, Hex::new(17, 0)) });
            for _ in 0..400 {
                world.haunt();
                world.relight();
                world.tick += 1;
                if world.stats.doused > 0 {
                    break;
                }
                world.shades[1].nerve = 100.0;
            }
            assert_eq!(world.stats.doused, 1);
            world
        };
        let alone = douse(0.0);
        assert!(alone.shades[0].nerve < 100.0 && alone.noticed.is_empty());
        let paired = douse(paired_dark());
        assert_eq!(paired.shades[0].escort, Some(paired.settlers[0].id), "шла следом");
        assert!(paired.shades[0].nerve >= 100.0, "и бросается сразу");
        assert_eq!(paired.noticed, [crate::shade::Knack::Pairs]);
    }

    fn paired_dark() -> f32 {
        World::new(1).law(crate::odds::Law::PairsAt)
    }

    #[test]
    fn dashing_shades_reach_further_into_the_light() {
        let mut world = wise(1);
        world.lamps[0].fuel = ENDLESS;
        world.relight();
        let edge = |l: f32| l > 0.35 && l <= 0.6;
        let spot = world.safe.iter().copied().filter(|&h| edge(world.light(h))).min_by_key(|h| (h.q, h.r)).unwrap();
        world.settlers.truncate(1);
        world.settlers[0].pos = spot;
        world.shades.push(Shade { ilk: Ilk::Snatcher, ..Shade::new(99, spot) });
        assert!(world.craving(0, 0) < 0.0, "так светло у кромки не суются");
        world.dark = world.law(crate::odds::Law::DashAt);
        assert!(world.craving(0, 0) > 0.0, "а научившись выскакивать — суются");
    }

    #[test]
    fn a_trio_douses_both_and_the_third_grabs() {
        let douse = |dark: f32| {
            let mut world = wilds(16);
            world.dark = dark;
            world.spawn(Hex::new(17, 0));
            for s in &mut world.settlers {
                s.torch = 400;
            }
            world.relight();
            world.shades.push(Shade { nerve: 100.0, might: 1.5, ..Shade::new(98, Hex::new(15, -1)) });
            world.shades.push(Shade { ilk: Ilk::Snuffer, ..Shade::new(96, Hex::new(24, 0)) });
            for _ in 0..400 {
                world.haunt();
                world.relight();
                world.tick += 1;
                if world.stats.doused > 0 {
                    break;
                }
                world.shades[0].nerve = 100.0;
            }
            assert_eq!(world.stats.doused, 1);
            world
        };
        let lone = douse(0.0);
        let friend = |w: &World| w.settlers.iter().find(|s| s.torch > 0).map(|s| s.id);
        assert!(friend(&lone).is_some(), "друг ещё светит");
        assert_ne!(lone.shades[1].escort, friend(&lone));
        let trio = douse(World::new(1).law(crate::odds::Law::TriosAt));
        assert_eq!(trio.shades[1].escort, friend(&trio), "вторую гасящую зовут на факел друга");
        assert!(trio.shades[1].nerve >= 100.0);
    }

    /// Поле, у кромки темноты одно дерево, рядом хватающая и человек с факелом.
    fn grove(ambush: bool) -> (World, Hex) {
        let mut world = wilds(16);
        let tree = Hex::new(10, 0);
        let tile = world.tiles.get_mut(&tree).unwrap();
        (tile.terrain, tile.young) = (Terrain::Tree, false);
        world.settlers[0].torch = 400;
        world.relight();
        if ambush {
            world.dark = World::new(1).law(crate::odds::Law::AmbushAt);
        }
        world.shades.push(Shade { ilk: Ilk::Snatcher, might: 1.5, ..Shade::new(98, Hex::new(13, 3)) });
        (world, tree)
    }

    fn lurk(world: &mut World) {
        for _ in 0..600 {
            world.haunt();
            world.tick += 1;
            if world.shades[0].hidden() {
                return;
            }
        }
    }

    #[test]
    fn a_shade_hides_in_a_trees_shadow_and_grabs_whoever_comes_close() {
        let (mut plain, _) = grove(false);
        lurk(&mut plain);
        assert!(!plain.shades[0].hidden(), "не научившись, не прячутся");
        let (mut world, tree) = grove(true);
        world.spawn(Hex::new(14, 0));
        world.settlers[1].torch = 400;
        world.relight();
        lurk(&mut world);
        assert_eq!(world.shades[0].pos, tree, "легла в тени дерева");
        assert!(world.threat_to(0).is_none() && !world.shade_in_sight(Hex::new(13, 0)), "и её не видно");
        // Пошёл за палками без огня.
        world.settlers[0].put_out();
        world.settlers[0].pos = Hex::new(11, 0);
        world.relight();
        world.haunt();
        world.tick += 1;
        let shade = &world.shades[0];
        assert_eq!(shade.grip, Some(world.settlers[0].id));
        assert!(shade.ambushed && !shade.hidden());
        assert!(world.settlers[1].holds(Truth::Lurker), "кто видел со стороны, понял");
        assert_eq!(world.noticed, [crate::shade::Knack::Ambush]);
    }

    #[test]
    fn how_strong_the_dark_is_shows_and_says_nothing_it_does_not_know() {
        for seed in 0..20 {
            let mut world = World::uninhabited(seed);
            assert_eq!(world.darkness(), 0.0, "голодная тьма ничем себя не выдаёт");
            let mut last = 0.0;
            for dark in [2_000.0, 6_000.0, 12_000.0, 40_000.0] {
                world.dark = dark;
                assert!(world.darkness() > last, "чем сильнее, тем заметнее");
                last = world.darkness();
                // Гуще некуда — значит, и повадки силы переняты все.
                assert_eq!(
                    last >= 1.0,
                    world.knows(crate::shade::Knack::Ambush) && world.knows(crate::shade::Knack::Trios)
                );
            }
            assert_eq!(last, 1.0);
        }
    }

    /// Роща из двух деревьев, ближнее и дальнее: к ближнему раз за разом приходят с факелом.
    #[test]
    fn a_shade_found_out_again_and_again_looks_for_another_tree() {
        let (mut world, near) = grove(true);
        let far = Hex::new(9, 6);
        let tile = world.tiles.get_mut(&far).unwrap();
        (tile.terrain, tile.young) = (Terrain::Tree, false);
        // Осветили засаду: человек с факелом подошёл к дереву и ушёл.
        let foil = |world: &mut World| {
            (world.shades[0].pos, world.shades[0].lurk) = (near, Some(near));
            world.settlers[0].torch = 400;
            world.settlers[0].pos = Hex::new(9, 0);
            world.relight();
            world.haunt();
            assert!(!world.shades[0].hidden(), "на свету не улежишь");
            world.settlers[0].pos = Hex::new(1, 0);
            world.settlers[0].put_out();
            world.relight();
            world.shades[0].lurk = None;
            world.tick += 400;
        };
        assert_eq!(world.pick_tree(0), Some((near, false)));
        for _ in 0..3 {
            foil(&mut world);
        }
        assert_eq!(world.pick_tree(0), Some((far, true)), "обожглась — ищет другое место");
        // Одно и то же посещение — один урок.
        assert_eq!(world.lessons.len(), 1);
        // Перестали ходить с огнём — урок забывается.
        world.tick += 200_000;
        assert_eq!(world.pick_tree(0), Some((near, false)));
    }

    #[test]
    fn the_dark_learns_only_from_what_happened_to_it() {
        // Срубили дерево, под которым она лежала, — урок. Срубили пустое — нет.
        for hidden in [true, false] {
            let (mut world, tree) = grove(true);
            if hidden {
                (world.shades[0].pos, world.shades[0].lurk) = (tree, Some(tree));
            }
            world.tiles.get_mut(&tree).unwrap().terrain = Terrain::Grass;
            world.haunt();
            assert_eq!(!world.lessons.is_empty(), hidden);
        }
        // Удалась хватка — место снова хорошее.
        let (mut world, tree) = grove(true);
        world.learn_place(tree);
        (world.shades[0].pos, world.shades[0].lurk, world.shades[0].might) = (tree, Some(tree), 9.0);
        world.settlers[0].put_out();
        world.settlers[0].pos = Hex::new(11, 0);
        world.relight();
        world.haunt();
        assert!(world.shades[0].grip.is_some() && world.lessons.is_empty());
    }

    /// Человек раз за разом видит тени крупнее прежних; бросали ли за это время землю.
    fn sees_them_grow(given: bool) -> bool {
        let mut world = wilds(8);
        world.settlers[0].truths.retain(|t| t.0 != Truth::DarkFeeds);
        world.shades.push(Shade { ilk: Ilk::Snatcher, might: 1.0, ..Shade::new(98, Hex::new(5, 0)) });
        for n in 0..300 {
            world.tick = 10 * n;
            world.stats.eaten_hexes += if given { 40 } else { 0 };
            world.shades[0].might = 1.0 + 0.2 * n as f32;
            world.sense_growth();
            if world.settlers[0].holds(Truth::DarkFeeds) {
                return true;
            }
        }
        false
    }

    #[test]
    fn what_was_taken_for_work_is_not_carried_back_to_the_stock() {
        let mut world = wise(1);
        let fruit = Fruit { kind: RED_ROUND, size: Size::Plain, state: State::Fresh };
        let s = &mut world.settlers[0];
        let n = Item::Fruit(fruit).fits(s.free_hands());
        (s.carry, s.goal) = (Some((Item::Fruit(fruit), n)), Goal::Press);
        s.plan = [Action::Press(fruit, n)].into();
        assert_eq!(world.settlers[0].room(Item::Fruit(fruit)), 0, "руки полны");
        let back = world.weigh(0).into_iter().find(|o| o.0 == Goal::Return).map(|o| o.1);
        assert!(back.is_some_and(|w| w < 0.6), "плоды несут под камень, а не в запас: {back:?}");
    }

    /// Две полупустые лампы: у поля и на голой земле. Масла хватит только на одну, давить нечего.
    fn two_lamps(knows: bool) -> World {
        let mut world = wilds(12);
        world.settlers[0].truths.retain(|t| t.0 != Truth::DarkFeeds && t.0 != Truth::Press);
        if knows {
            world.settlers[0].realize(Truth::DarkFeeds, crate::lore::Source::Seen);
        }
        world.settlers[0].pos = Hex::new(1, 0);
        world.tiles.get_mut(&Hex::new(-10, 0)).unwrap().sown = true;
        for pos in [Hex::new(9, 0), Hex::new(-9, 0)] {
            world.lamps.push(Lamp { pos, fuel: 2.0, oil: true, fire: false });
        }
        *world.stock_mut(Item::Oil) = 4;
        world.relight();
        world
    }

    #[test]
    fn whoever_knows_forgotten_land_feeds_the_dark_keeps_the_light_where_there_is_work() {
        let refuels = |w: &World, hex| w.weigh(0).iter().any(|o| o.0 == Goal::Refuel(hex));
        let mut world = two_lamps(true);
        world.tick = 50;
        world.choose_land();
        assert_eq!(world.forsaken, [Hex::new(9, 0)], "голую землю отдают");
        assert!(world.log.iter().any(|l| l.1.contains("масла на все лампы не хватит")));
        assert!(refuels(&world, Hex::new(-9, 0)) && !refuels(&world, Hex::new(9, 0)));
        // Масла снова вдоволь — держат всё.
        *world.stock_mut(Item::Oil) = 20;
        world.tick = 100;
        world.choose_land();
        assert!(world.forsaken.is_empty());
        let mut plain = two_lamps(false);
        plain.tick = 50;
        plain.choose_land();
        assert!(plain.forsaken.is_empty(), "не понявшие не выбирают");
        assert!(refuels(&plain, Hex::new(-9, 0)) && refuels(&plain, Hex::new(9, 0)));
    }

    #[test]
    fn given_up_land_stays_given_until_there_is_oil_to_spare() {
        let mut world = two_lamps(true);
        let choose = |w: &mut World| {
            w.tick += 50;
            w.choose_land();
            w.forsaken.len()
        };
        world.tick = 0;
        assert_eq!(choose(&mut world), 1);
        // Понявший уснул: решение остаётся в силе.
        world.settlers[0].goal = Goal::Sleep;
        (world.settlers[0].plan, world.settlers[0].work) = ([Action::Sleep].into(), 1);
        assert!(world.settlers[0].asleep());
        assert_eq!(choose(&mut world), 1, "сон не отменяет решённого");
        (world.settlers[0].goal, world.settlers[0].work) = (Goal::Idle, 0);
        world.settlers[0].plan.clear();
        // Нашёлся плод на масло, но самого масла ещё нет.
        let kind = Kind::all().find(|&k| world.savour(Food::raw(k)).oily).unwrap();
        let (food, fruit) = (Food::raw(kind), Fruit { kind, size: Size::Plain, state: State::Fresh });
        let savour = *world.savour(food);
        world.settlers[0].lore.push(Belief { food, savour, told_by: None, sure: true, carved: false });
        world.settlers[0].realize(Truth::Press, crate::lore::Source::Seen);
        *world.stock_mut(Item::Fruit(fruit)) = 40;
        assert!(world.fat_fruit(&world.settlers[0]).is_some());
        assert_eq!(choose(&mut world), 1, "плод — ещё не масло");
        // Обеим не хватает шестнадцати: семь долей масла — впритык, девять — с запасом на давку.
        *world.stock_mut(Item::Oil) = 7;
        assert_eq!(choose(&mut world), 1, "масла впритык — рано брать обратно");
        *world.stock_mut(Item::Oil) = 9;
        assert_eq!(choose(&mut world), 0);
        assert_eq!(world.log.iter().filter(|l| l.1.contains("масла на все лампы не хватит")).count(), 1);
    }

    #[test]
    fn a_lamp_on_given_up_land_is_taken_home_before_the_dark_eats_it() {
        let outcome = |knows: bool| {
            let mut world = two_lamps(knows);
            *world.stock_mut(Item::Oil) = 0;
            world.lamps[1].fuel = 10.0;
            world.lamps[2].fuel = 0.5;
            for _ in 0..400 {
                world.tick();
            }
            let saved = world.stock(Item::Lamp) + world.settlers.iter().map(|s| s.carried(Item::Lamp)).sum::<u32>();
            (saved, world.lamps.iter().any(|l| l.pos == Hex::new(-9, 0)), world)
        };
        let (saved, standing, world) = outcome(true);
        assert!(world.log.iter().any(|l| l.1.contains("снимает лампу с брошенной земли")));
        assert!(saved == 1 && !standing, "лампу унесли к костру, а не оставили тьме");
        let (saved, standing, _) = outcome(false);
        assert!(saved == 0 && standing, "не понявший оставил её догорать");
    }

    /// Тело лежит во тьме в шести шагах от света; один живой у костра, с факелом.
    fn body_out_there(knows: bool) -> World {
        let mut world = wilds(8);
        world.settlers[0].truths.retain(|t| t.0 != Truth::TakenFeeds);
        if knows {
            world.settlers[0].realize(Truth::TakenFeeds, crate::lore::Source::Seen);
        }
        world.settlers[0].torch = 2_000;
        world.bodies.push(crate::memory::Body { id: 77, name: "Ина", pos: Hex::new(9, 0), bearer: None });
        world.relight();
        world
    }

    #[test]
    fn whoever_knows_the_swallowed_feed_the_dark_carries_the_body_into_the_light() {
        let mut world = body_out_there(true);
        for _ in 0..1_500 {
            world.tick();
        }
        assert!(world.bodies.is_empty(), "тело вынесли или поглотили");
        assert_eq!(world.stats.swallowed, 0, "тьме его не отдали");
        assert!(world.log.iter().any(|l| l.1.contains("выносит на свет: Ина")));
    }

    #[test]
    fn a_body_left_in_the_dark_is_swallowed_with_the_land() {
        let mut world = body_out_there(false);
        world.settlers[0].torch = 0;
        world.tiles.get_mut(&Hex::new(9, 0)).unwrap().dark_since = Some(0);
        world.tick = MEMORY_TICKS + 1;
        world.forget();
        assert!(world.bodies.is_empty());
        assert_eq!(world.stats.swallowed, 1);
        assert!(world.log.iter().any(|l| l.1.contains("Ина: тьма больше не помнит это имя")));
    }

    /// Тени окрепли разом, после того как тьма поглотила человека (или нет).
    fn sees_them_grow_after_a_loss(lost: bool) -> bool {
        let mut world = wilds(8);
        world.settlers[0].truths.retain(|t| t.0 != Truth::TakenFeeds);
        world.shades.push(Shade { ilk: Ilk::Snatcher, might: 1.0, ..Shade::new(98, Hex::new(5, 0)) });
        for n in 0..60 {
            world.tick = 10 * n;
            world.stats.swallowed += u32::from(lost && n % 10 == 0);
            world.shades[0].might = 1.0 + 0.2 * n as f32;
            world.sense_growth();
            if world.settlers[0].holds(Truth::TakenFeeds) {
                return true;
            }
        }
        false
    }

    #[test]
    fn people_guess_that_the_swallowed_feed_the_dark() {
        assert!(sees_them_grow_after_a_loss(true), "забрали человека, и тени окрепли: догадаются");
        assert!(!sees_them_grow_after_a_loss(false), "никого не теряли — не с чем и связать");
    }

    #[test]
    fn people_guess_that_forgotten_land_feeds_the_dark() {
        assert!(sees_them_grow(true), "тени крепнут, пока бросают землю: догадаются");
        assert!(!sees_them_grow(false), "ничего не бросали — не с чем и связать");
    }

    #[test]
    fn people_notice_the_blackness_thicken_and_may_guess_why() {
        // Тьма крепнет, теней не видно. Стоит ли человек у кромки и бросали ли за это время землю.
        let watch = |seed: u32, at: Hex, given: bool| {
            let mut world = wilds(8);
            world.shades.clear();
            world.settlers[0].truths.retain(|t| t.0 != Truth::DarkFeeds);
            (world.settlers[0].id, world.settlers[0].pos) = (seed, at);
            let full = crate::odds::Law::ALL.iter().map(|&l| world.law(l)).fold(0.0, f32::max);
            for n in 0..200 {
                world.tick = 10 * n;
                world.dark = full * n as f32 / 200.0;
                world.stats.eaten_hexes += if given { 5 } else { 0 };
                world.sense_thickening();
            }
            let said = world.log.iter().filter(|l| l.1.contains("чернота у кромки стала гуще")).count();
            (said, world.settlers[0].holds(Truth::DarkFeeds))
        };
        let edge = {
            let world = wilds(8);
            let lit = |h: &Hex| world.tiles[h].dark_since.is_none();
            world.tiles.keys().copied().filter(lit).max_by_key(|h| (h.distance(Hex::ORIGIN), h.q, h.r)).unwrap()
        };
        assert!((3..=5).contains(&watch(1, edge, true).0), "говорят, только когда разница видна");
        assert!((0..60).any(|k| watch(k, edge, true).1), "бросали землю — кто-нибудь догадается");
        assert!((0..60).all(|k| !watch(k, edge, false).1), "не бросали — не с чем связать");
    }

    /// Дерево на тёмной опушке, в котором может притаиться тень; человек у костра без огня.
    fn edge_tree(knows: bool, sticks: u32) -> (World, Hex) {
        let mut world = wilds(16);
        let tree = Hex::new(7, 0);
        let tile = world.tiles.get_mut(&tree).unwrap();
        (tile.terrain, tile.young, tile.sticks) = (Terrain::Tree, false, sticks);
        (world.settlers[0].torch, world.settlers[0].pos) = (0, Hex::new(1, 0));
        world.settlers[0].truths.retain(|t| t.0 != Truth::Lurker);
        if knows {
            world.settlers[0].realize(Truth::Lurker, crate::lore::Source::Seen);
        }
        world.relight();
        assert!(world.lurkable(tree));
        (world, tree)
    }

    #[test]
    fn whoever_knows_the_sign_goes_to_an_edge_tree_only_with_fire() {
        let lights = |knows| {
            let (world, tree) = edge_tree(knows, 3);
            let plan = world.plan(&world.settlers[0], Goal::Gather(Item::Wood(Cut::Stick), tree)).unwrap();
            plan.contains(&Action::LightTorch)
        };
        assert!(lights(true), "знающий примету берёт огонь");
        assert!(!lights(false), "не знающий идёт как есть");
    }

    #[test]
    fn whoever_knows_the_sign_clears_the_trees_where_a_shade_could_hide() {
        let fells = |knows| {
            let (mut world, tree) = edge_tree(knows, 3);
            world.settlers[0].has_axe = true;
            let wants = world.weigh(0).iter().any(|o| o.0 == Goal::Fell(tree) && o.1 >= 0.5);
            for _ in 0..1_500 {
                world.tick();
            }
            (wants, world.tiles[&tree].terrain != Terrain::Tree)
        };
        assert_eq!(fells(true), (true, true), "знающий валит дерево на опушке, даже не обобрав палки");
        assert!(!fells(false).0, "не знающий валит, только когда нужны дрова");
    }

    #[test]
    fn a_second_shade_guards_the_way_back() {
        let ambushed = |ilk: Ilk| {
            let (mut world, _) = grove(true);
            world.shades.push(Shade { ilk, might: 3.0, ..Shade::new(97, Hex::new(14, -3)) });
            lurk(&mut world);
            world.settlers[0].put_out();
            world.settlers[0].pos = Hex::new(11, 0);
            world.relight();
            world.haunt();
            world.tick += 1;
            assert_eq!(world.shades[0].grip, Some(world.settlers[0].id));
            assert_eq!(world.shades[1].guards, Some(world.settlers[0].id), "вторая встаёт на обратную дорогу");
            world
        };
        // Вырвался — а дорогу назад стережёт хватающая.
        let mut world = ambushed(Ilk::Snatcher);
        let (victim, at) = (world.settlers[0].id, world.settlers[0].pos);
        (world.shades[0].grip, world.shades[0].scare) = (None, 120);
        world.shades[1].pos = at.neighbors().into_iter().min_by_key(|h| h.distance(Hex::ORIGIN)).unwrap();
        world.haunt();
        world.tick += 1;
        assert_eq!(world.shades[1].grip, Some(victim), "вырвавшегося хватают снова");
        assert!(world.log.iter().any(|l| l.1.contains("не пускает назад")));
        // А гасящая задувает огонь тому, кто бежит на выручку.
        let mut world = ambushed(Ilk::Snuffer);
        let warden = world.shades[1].pos;
        world.spawn(warden.neighbors()[0]);
        world.settlers[1].torch = 400;
        world.relight();
        world.haunt();
        assert_eq!((world.stats.doused, world.settlers[1].torch), (1, 0));
    }

    #[test]
    fn whoever_knows_the_sign_spots_the_wrong_shadow() {
        let (mut world, tree) = grove(true);
        lurk(&mut world);
        assert!(world.shades[0].hidden());
        world.settlers[0].put_out();
        world.settlers[0].pos = Hex::new(13, 0);
        world.settlers[0].realize(Truth::Lurker, Source::Seen);
        world.relight();
        let spotted = (0..3_000).any(|_| {
            world.haunt();
            world.tick += 1;
            !world.shades.iter().any(|s| s.pos == tree && s.hidden())
        });
        assert!(spotted && world.log.iter().any(|l| l.1.contains("замечает тень в засаде")));
    }

    #[test]
    fn darkness_cannot_erase_a_name() {
        let (mut world, _, outside, _) = abandoned_outpost();
        let grave = outside[0];
        let mut dead = Settler::new(1, 50, grave);
        dead.health = -1.0;
        world.settlers.push(dead);
        world.part();
        world.fallen[0].grave = Some(grave);
        let terrain = world.tile(grave).unwrap().terrain;
        run(&mut world, MEMORY_TICKS * 3);
        assert_eq!(world.tile(grave).map(|t| t.terrain), Some(terrain));
        assert!(outside[1..].iter().all(|&h| world.tile(h).is_none()));
    }

    #[test]
    fn what_looks_the_same_works_the_same() {
        let food = Food::raw(RED_ROUND);
        let item = |size| Item::Fruit(Fruit { kind: RED_ROUND, size, state: State::Fresh });
        let mut world = wise(1);
        let law = |w: &World| {
            let s = w.savour(food);
            (s.satiety, s.taste, s.force)
        };
        let born = law(&world);
        assert!(world.settlers[0].belief(food).is_none(), "до первой пробы о свойстве не знает никто");
        for (k, size) in Size::ALL.into_iter().enumerate() {
            world.tick += 5_000;
            world.ingest(k % 2, item(size));
            let known = world.settlers[k % 2].belief(food).unwrap().savour;
            assert_eq!((known.satiety, known.taste, known.force), born);
        }
        // Размер виден глазом, и от него зависит только сила.
        let power = Size::ALL.map(|size| world.power(item(size)));
        assert!(power[0] < power[1] && power[1] == 1.0 && power[1] < power[2]);
        // А в другом мире те же плоды уже другие.
        assert_ne!(law(&wise(2)), born);
    }

    #[test]
    fn deviants_are_rare_and_extremes_rarer() {
        let mut n = 0;
        let mut roll = || {
            n += 1;
            noise::hash01(5, n, 0, 0)
        };
        let mut spread = |size: Size| {
            let mut count = [0; 3];
            for _ in 0..100_000 {
                count[size.deviate(0.1, &mut roll) as usize] += 1;
            }
            count
        };
        let close = |n: i32, want: i32| (n - want).abs() < want / 8 + 60;
        let [small, _, big] = spread(Size::Plain);
        assert!(close(small, 5_000) && close(big, 5_000), "{small} {big}");
        // Через край два броска подряд: десятая часть от десятой.
        let [_, plain, big] = spread(Size::Small);
        assert!(close(plain, 9_000) && close(big, 1_000), "{plain} {big}");
        let [small, plain, _] = spread(Size::Big);
        assert!(close(plain, 9_000) && close(small, 1_000), "{small} {plain}");
    }

    #[test]
    fn knowledge_travels_only_by_word() {
        let mut world = pair_of([Trait::Brave, Trait::Cheerful], [Trait::Careful, Trait::Kind]);
        let food = Food::raw(RED_ROUND);
        world.ingest(0, Item::Fruit(Fruit { kind: RED_ROUND, size: Size::Plain, state: State::Fresh }));
        assert!(world.settlers[0].tasted(food));
        run(&mut world, 5);
        assert!(world.settlers[1].belief(food).is_none(), "само знание не разлетается");
        let news = world.news_for(&world.settlers[0], &world.settlers[1]).unwrap();
        world.teach(0, 1, news);
        assert_eq!(world.settlers[1].belief(food).unwrap().told_by, Some(0));
        assert!(!world.settlers[1].tasted(food));
        assert!(world.news_for(&world.settlers[1], &world.settlers[0]).is_none());
    }

    #[test]
    fn names_do_not_repeat() {
        let mut world = wise(1);
        while world.settlers.len() < 12 {
            world.spawn(Hex::new(1, 0));
        }
        // Погибших помнят, и их имён новым людям не дают.
        for _ in 0..30 {
            let dead = world.settlers.remove(0);
            world.mourn(dead);
            world.spawn(Hex::new(1, 0));
        }
        let mut names: Vec<_> = world.settlers.iter().map(|s| s.name).collect();
        names.extend(world.fallen.iter().map(|f| f.name));
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn a_wrong_hunch_spreads_until_someone_tastes() {
        let mut world = pair_of([Trait::Brave, Trait::Cheerful], [Trait::Careful, Trait::Kind]);
        world.spawn(Hex::new(0, 1));
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        // Красный и острый лежит в запасе, а пробовали только красный и круглый.
        let sharp = Kind { hue: Hue::Red, shape: Shape::Sharp };
        let (food, fruit) =
            (Food::raw(sharp), Item::Fruit(Fruit { kind: sharp, size: Size::Plain, state: State::Fresh }));
        *world.stock_mut(fruit) = 3;
        let truth = *world.savour(food);
        let force = if truth.force > 0.0 { -0.9 } else { 0.9 };
        let wrong = Savour { edible: true, satiety: 60.0, taste: 0.5, gift: Gift::Health, force, oily: false };
        let round = Food::raw(RED_ROUND);
        world.settlers[0].lore = vec![Belief { food: round, savour: wrong, told_by: None, sure: true, carved: false }];
        let pass = |w: &mut World, from: usize, to: usize| {
            while let Some(news) = w.news_for(&w.settlers[from], &w.settlers[to]) {
                w.teach(from, to, news);
            }
        };
        // Первый вслух гадает, второй пересказывает уже как правду.
        let hunch = world.answer_for(&world.settlers[1], &world.settlers[0]).unwrap();
        world.teach(0, 1, hunch);
        assert!(world.settlers[0].belief(food).is_none(), "для самого это всё ещё догадка");
        pass(&mut world, 1, 2);
        let heard = *world.settlers[2].belief(food).unwrap();
        assert!(!heard.sure && heard.told_by == Some(world.settlers[1].id));
        assert_eq!(heard.savour.force, force);
        // Третий попробовал: слух опровергнут, и доверия к рассказчику меньше.
        let (me, teller) = (world.settlers[2].id, world.settlers[1].id);
        let before = world.regard(me, teller).trust;
        world.ingest(2, fruit);
        assert!(world.settlers[2].tasted(food) && world.regard(me, teller).trust < before);
        assert_eq!(world.stats.refuted, 1);
        // Слух сам не исчезает: его надо опровергнуть словом, и назад он уже не вернётся.
        assert_eq!(world.settlers[1].belief(food).unwrap().savour.force, force);
        pass(&mut world, 2, 1);
        pass(&mut world, 1, 2);
        for k in [1, 2] {
            let known = world.settlers[k].belief(food).unwrap();
            assert!(known.sure && known.savour.force == truth.force);
        }
    }

    #[test]
    fn carved_knowledge_outlives_people() {
        let mut world = wise(10);
        // Здесь речь о досках: пусть тени к шуму будут равнодушны, как было, когда этот мир выбирали.
        world.hark = crate::hark::Hark::Deaf;
        until(&mut world, 40_000, "главное вырезано", |w| {
            w.tablets.iter().flat_map(|t| &t.signs).any(|s| matches!(s.note, Note::Truth(Truth::DarkTakes)))
        });
        // Никого из прежних не осталось, а новый человек подходит и читает.
        let hex = world.tablets[0].pos;
        let author = world.tablets[0].signs[0].by;
        while !world.settlers.is_empty() {
            let dead = world.settlers.remove(0);
            world.mourn(dead);
        }
        world.spawn(Hex::new(1, 0));
        assert!(world.settlers[0].heedless());
        assert!(world.name_of(author).is_some(), "имя того, кто вырезал, помнят");
        until(&mut world, 3_000, "новичок прочёл", |w| !w.settlers[0].heedless());
        let source = world.settlers[0].truths.iter().find(|t| t.0 == Truth::DarkTakes).unwrap().1;
        assert_eq!(source, Source::Carved(author));
        // Даже без света резная доска не исчезает.
        world.settlers.clear();
        world.lamps[0].fuel = 0.0;
        run(&mut world, 2 * MEMORY_TICKS);
        assert!(world.tile(hex).is_some() && world.tablet_at(hex).is_some());
    }

    #[test]
    fn a_carved_mistake_is_corrected_by_who_tasted() {
        let mut world = pair_of([Trait::Brave, Trait::Cheerful], [Trait::Careful, Trait::Kind]);
        world.spawn(Hex::new(0, 1));
        let food = Food::raw(RED_ROUND);
        let truth = *world.savour(food);
        let force = if truth.force > 0.0 { -0.9 } else { 0.9 };
        let savour = Savour { edible: true, satiety: 60.0, taste: 0.5, gift: Gift::Health, force, oily: false };
        for s in &mut world.settlers {
            s.truths.clear();
            s.knacks.clear();
        }
        // Первый верит слуху и вырезает его, второй читает.
        world.settlers[0].lore.push(Belief { food, savour, told_by: Some(9), sure: false, carved: false });
        let hex = Hex::new(2, 1);
        world.tablets.push(Tablet { pos: hex, signs: Vec::new() });
        assert!(world.inscribe(0, hex) && !world.inscribe(0, hex), "дважды одно и то же не пишут");
        assert!(world.note_from(&world.settlers[1]).is_none(), "сперва читают, потом пишут");
        assert!(world.peruse(1, hex));
        let read = *world.settlers[1].belief(food).unwrap();
        assert!(read.carved && !read.sure && read.savour.force == force);
        // Третий пробовал сам: доске он не верит и исправляет её.
        world.ingest(2, Item::Fruit(Fruit { kind: RED_ROUND, size: Size::Plain, state: State::Fresh }));
        assert!(world.peruse(2, hex) && world.settlers[2].tasted(food));
        assert!(world.inscribe(2, hex));
        assert_eq!(world.tablets[0].signs.len(), 1);
        // Кто знал это с доски, перечитав, узнаёт правду.
        assert!(world.peruse(1, hex));
        assert_eq!(world.settlers[1].belief(food).unwrap().savour.force, truth.force);
    }

    #[test]
    fn the_familiar_on_a_sign_is_known_at_a_glance_and_the_new_is_read() {
        let mut world = wise(1);
        let hex = Hex::new(2, 1);
        let sign = |id, note| crate::record::Sign { id, note, by: 90 };
        let signs = vec![
            sign(1, Note::Truth(Truth::DarkTakes)),
            sign(2, Note::Truth(Truth::FireParts)),
            sign(3, Note::Way(Aspect::ALL[0])),
        ];
        world.tablets = vec![Tablet { pos: hex, signs }];
        assert!(world.is_safe(hex));
        let s = &mut world.settlers[0];
        s.truths.retain(|t| t.0 != Truth::FireParts && t.0 != Truth::Writing);
        s.knacks.clear();
        // Издали не разглядеть.
        s.pos = Hex::new(-2, 0);
        world.glance_at_signs(0);
        assert_eq!(world.settlers[0].unread(&world.tablets[0]), 3);
        let pull = |w: &World| {
            let mut options = Vec::new();
            w.weigh_records(0, &mut options);
            options.iter().find(|o| matches!(o.0, Goal::Read(_))).unwrap().1
        };
        let strange = pull(&world);
        world.settlers[0].realize(Truth::FireParts, Source::Seen);
        world.tablets[0].signs[2].note = Note::Truth(Truth::FireParts);
        assert!(pull(&world) < strange, "знакомое не так манит");
        world.settlers[0].truths.retain(|t| t.0 != Truth::FireParts);
        world.tablets[0].signs[2].note = Note::Way(Aspect::ALL[0]);
        // Мимоходом узнают своё, а с ним и то, зачем нужны знаки. Нового так не выучить.
        world.settlers[0].pos = Hex::new(1, 1);
        world.glance_at_signs(0);
        let s = &world.settlers[0];
        assert!(s.unread(&world.tablets[0]) == 2 && s.holds(Truth::Writing) && !s.holds(Truth::FireParts));
        assert!(world.peruse(0, hex) && world.settlers[0].holds(Truth::FireParts));
        // Чтобы понять письмо, хватает и одного предостережения мастера.
        world.tablets[0].signs.remove(0);
        world.tablets[0].signs.remove(0);
        world.settlers[1].truths.retain(|t| t.0 != Truth::Writing);
        assert!(world.peruse(1, hex) && world.settlers[1].holds(Truth::Writing));
    }

    #[test]
    fn simple_truths_drive_deeds() {
        let mut world = pair_of([Trait::Brave, Trait::Cheerful], [Trait::Careful, Trait::Kind]);
        world.lamps[0].fuel = 6.0;
        world.yard.woodpile = Default::default();
        world.yard.woodpile[Cut::Stick as usize][0] = 9;
        let refuels = |w: &World| w.weigh(0).iter().any(|o| matches!(o.0, Goal::Tend(_)));
        assert!(refuels(&world));
        world.settlers[0].truths.clear();
        assert!(!refuels(&world));
        // Рассказали — и человек снова может то же, что другие.
        while let Some(truth) = world.truth_for(&world.settlers[1], &world.settlers[0]) {
            world.teach_truth(1, 0, truth);
        }
        assert!(refuels(&world));
    }

    #[test]
    fn newcomers_know_neither_wood_nor_the_dark() {
        let world = World::new(1);
        for s in &world.settlers {
            assert!(s.holds(Truth::FireParts) && s.holds(Truth::Vanishing));
            assert!(
                s.heedless() && !s.holds(Truth::Burns(Fuel::Wood)) && !s.holds(Truth::Yields(Tool::Hand, Thing::Tree))
            );
        }
        // Кто не знает, уходит без факела, а кто знает — только с огнём.
        let goal = Goal::Explore(crate::Quest::Wood, Hex::new(30, 0));
        let lights = |w: &World| w.plan(&w.settlers[0], goal).unwrap().contains(&Action::LightTorch);
        assert!(!lights(&world) && lights(&wise(1)));
    }

    #[test]
    fn an_axe_takes_many_small_steps() {
        let mut world = wise(1);
        let tree = Hex::new(2, 0);
        let tile = world.tiles.get_mut(&tree).unwrap();
        (tile.terrain, tile.crop, tile.sticks) = (Terrain::Tree, None, 0);
        let [log, billet, plank, bark] = [Cut::Log, Cut::Billet, Cut::Plank, Cut::Bark].map(Item::Wood);
        // Камень отбивает от скалы острый скол, но ствола не берёт.
        world.extract(0, tree, Tool::Hand, Thing::Rock);
        world.extract(0, tree, Tool::Stone, Thing::Trunk);
        assert_eq!(world.tiles[&tree].logs, 0);
        world.extract(0, tree, Tool::Stone, Thing::Rock);
        assert!(world.settlers[0].has_flake);
        // Скол снимает со ствола кору, и только раз.
        world.extract(0, tree, Tool::Flake, Thing::Trunk);
        assert_eq!(world.settlers[0].carried(bark), 3);
        assert!(world.tiles[&tree].bare && world.tiles[&tree].logs == 0);
        world.settlers[0].carry = None;
        // С верёвкой охапка больше, а на топор уходит всё сразу.
        let sticks = world.settlers[0].room(Item::Wood(Cut::Stick));
        world.settlers[0].carry = Some((Item::Fiber, ROPE_FIBER));
        assert!(world.twist(0) && world.settlers[0].carry.is_none());
        assert!(world.settlers[0].room(Item::Wood(Cut::Stick)) > sticks);
        world.settlers[0].has_stick = true;
        assert!(world.bind(0) && !world.bind(0), "на второй топор нужно всё заново");
        let s = &world.settlers[0];
        assert!(s.has_axe && !s.has_stick && !s.has_flake && !s.has_rope);
        assert!(!s.wields(Tool::Adze), "доску каменным топором не вытесать");
        world.extract(0, tree, Tool::Axe, Thing::Trunk);
        world.tiles.get_mut(&tree).unwrap().logs = 2;
        // С факелом бревна не поднять, зато можно расколоть на месте.
        world.settlers[0].torch = 100;
        assert_eq!(world.settlers[0].room(log), 0);
        world.extract(0, tree, Tool::Axe, Thing::Log);
        assert_eq!(world.settlers[0].carried(billet), 4);
        assert!(4.0 * Cut::Billet.fire() < Cut::Log.fire(), "колют с потерями");
        // Доску берёт только металл: его куют, насаживают на палку и тешут.
        let metal = world.ores.kinds().find(|k| matches!(k.1, Fate::Metal { .. })).unwrap().0;
        world.settlers[0].ore = Some(metal);
        world.give_kiln(Hex::new(2, 0));
        assert!(world.feed_char(Hex::new(2, 0), 1));
        assert!(world.forge(0) && world.settlers[0].blade == Some(metal));
        (world.settlers[0].has_stick, world.settlers[0].has_rope) = (true, true);
        assert!(world.haft(0) && world.settlers[0].wields(Tool::Adze));
        world.hew(0);
        assert_eq!(world.settlers[0].carried(plank), 4);
        (world.settlers[0].torch, world.settlers[0].carry) = (0, None);
        world.extract(0, tree, Tool::Hand, Thing::Log);
        assert_eq!((world.settlers[0].carried(log), world.settlers[0].room(log)), (1, 0));
        assert_eq!(world.tiles[&tree].logs, 0);
    }

    #[test]
    fn ore_is_a_law_of_the_world() {
        let mut burning = 0;
        for seed in 0..200 {
            let (a, b) = (Ores::new(seed), Ores::new(seed));
            assert!(a.kinds().eq(b.kinds()), "закон бросают один раз");
            assert!((3..=6).contains(&a.kinds().count()));
            assert!(a.kinds().any(|k| matches!(k.1, Fate::Metal { .. })));
            burning += a.kinds().any(|k| matches!(k.1, Fate::Burns(_))) as u32;
        }
        assert!((60..195).contains(&burning), "горючая руда есть не везде: {burning}");

        // Горючая руда в горне вспыхивает, лезвия из неё не выйдет, а в огонь она годится.
        let seed = (0..).find(|&n| Ores::new(n).kinds().any(|k| matches!(k.1, Fate::Burns(_)))).unwrap();
        let mut world = wise(1);
        world.ores = Ores::new(seed);
        let coal = world.ores.kinds().find(|k| matches!(k.1, Fate::Burns(_))).unwrap().0;
        let fuel = world.lamps[0].fuel;
        (world.settlers[0].ore, world.settlers[0].has_stone) = (Some(coal), true);
        assert!(!world.forge(0) && world.settlers[0].blade.is_none() && world.settlers[0].ore.is_none());
        assert!(world.lamps[0].fuel > fuel && world.settlers[0].knows_burning(coal));
        world.settlers[0].ore = Some(coal);
        let plan = world.plan(&world.settlers[0], Goal::Stoke).unwrap();
        assert_eq!(plan.back(), Some(&Action::Stoke));
    }

    #[test]
    fn hard_metal_yields_only_to_a_kiln_on_charcoal() {
        let mut world = wise(1);
        let ore = Ore::all()[0];
        world.ores = Ores::only(ore, Fate::Metal { wear: 1.0 });
        world.lamps[0].fuel = 40.0;
        (world.settlers[0].ore, world.settlers[0].has_stone) = (Some(ore), true);
        assert!(!world.forge(0) && world.settlers[0].ore == Some(ore), "костру металл не поддаётся, но руда цела");
        assert!(!world.settlers[0].assay(ore).unwrap().worked && !world.hot_enough(&world.settlers[0], ore));
        // Ни уголь без печи, ни костёр, раскалённый горючей рудой, не помогут.
        (world.yard.coal_until, world.yard.swelter_until) = (world.tick + 100, world.tick + 100);
        assert!(!world.hot_enough(&world.settlers[0], ore) && !world.forge(0));
        // И печь на одних дровах тоже.
        world.yard.coal_until = 0;
        world.give_kiln(Hex::new(2, 0));
        assert!(!world.forge(0) && !world.hot_enough(&world.settlers[0], ore));
        assert!(!world.feed_char(Hex::ORIGIN, 1) && world.feed_char(Hex::new(2, 0), 1));
        assert!(world.hot_enough(&world.settlers[0], ore));
        assert!(world.forge(0) && world.settlers[0].blade == Some(ore));
        assert!(world.settlers[0].assay(ore).unwrap().worked);
    }

    #[test]
    fn a_stronger_metal_lasts_longer() {
        let mut world = wise(1);
        let mut lasts = |strength: f32| {
            let ore = Ore::all()[0];
            world.ores = Ores::only(ore, Fate::Metal { wear: strength });
            world.settlers[0].adze = Some(ore);
            let mut n = 0;
            while world.settlers[0].adze.is_some() {
                world.wear_adze(0);
                n += 1;
            }
            n
        };
        assert!(lasts(1.5) > 2 * lasts(0.5));
    }

    /// Люди знают о местности то же, что игрок. Если подменить скрытое во тьме,
    /// ни одно решение не изменится.
    #[test]
    fn nobody_peeks_into_the_dark() {
        for seed in [3, 8, 21] {
            let (mut a, mut b) = (wise(seed), wise(seed));
            for _ in 0..4 {
                run(&mut a, 700);
                run(&mut b, 700);
                let kept = b.abyss;
                b.abyss ^= 0xDEAD;
                for i in 0..a.settlers.len() {
                    let (x, y) = (a.weigh(i), b.weigh(i));
                    assert_eq!(format!("{x:?}"), format!("{y:?}"));
                    for (goal, _) in x {
                        assert_eq!(a.plan(&a.settlers[i], goal), b.plan(&b.settlers[i], goal), "{goal:?}");
                    }
                    let far = Hex::new(30, -12);
                    let path = |w: &World| w.find_path(&w.settlers[i], far, 0, true);
                    assert_eq!(path(&a), path(&b));
                }
                b.abyss = kept;
            }
        }
    }

    #[test]
    fn a_visible_way_round_beats_a_step_into_the_dark() {
        let mut world = World::new(1);
        world.tiles.clear();
        world.safe.clear();
        // Короткий путь лежит через черноту, а чуть длиннее — по виденной земле.
        let (from, to) = (Hex::new(10, 0), Hex::new(14, 0));
        let around = [(10, 0), (10, 1), (11, 1), (12, 1), (13, 1), (14, 0)].map(|(q, r)| Hex::new(q, r));
        let sample = World::new(1).tiles[&Hex::ORIGIN].clone();
        for hex in around {
            world.tiles.insert(hex, sample.clone());
        }
        world.settlers[0].pos = from;
        let path = world.find_path(&world.settlers[0], to, 0, true).unwrap();
        assert!(path.iter().all(|h| around.contains(h)), "{path:?}");
        // Совсем далеко в обход не пойдут.
        world.tiles.retain(|h, _| *h == from || *h == to);
        assert_eq!(world.find_path(&world.settlers[0], to, 0, true).unwrap().len(), 4);
    }

    #[test]
    fn a_lost_secret_throws_the_colony_back() {
        let mut world = World::new(1);
        world.settlers.truncate(2);
        world.settlers[1].pos = world.settlers[0].pos;
        let mut tries = 0;
        while !world.settlers[0].has_axe {
            (world.settlers[0].has_stick, world.settlers[0].has_flake, world.settlers[0].has_rope) = (true, true, true);
            world.tick += 1;
            world.bind(0);
            // Верёвка пропадает и при неудаче.
            assert!(!world.settlers[0].has_rope);
            tries += 1;
            assert!(tries <= 5, "отвергнутое не повторяют");
        }
        assert!(world.settlers[0].master_of(Craft::Binding));
        // Кто смотрел со стороны, за раз подметил не больше одного, а слова лишь предостерегают.
        assert!(!world.settlers[1].master_of(Craft::Binding));
        let knows = |w: &World| w.settlers[1].knacks.iter().filter(|k| k.right()).count();
        assert!(knows(&world) <= 1);
        while let Some(aspect) = world.knack_for(&world.settlers[0], &world.settlers[1]) {
            world.teach_knack(0, 1, aspect);
        }
        assert!(knows(&world) <= 1 && !world.makes(&world.settlers[1], Craft::Binding));
        // Мастер вяжет и для того, кто не умеет.
        (world.settlers[0].has_stick, world.settlers[0].has_flake, world.settlers[0].has_rope) = (true, true, true);
        assert!(world.bind(0) && world.settlers.iter().all(|s| s.has_axe));
        // Работа стирает топор, и однажды он разваливается.
        while world.settlers[0].has_axe {
            world.wear_axe(0);
        }
        // Без дела секрет забывается: сперва тем, кто лишь видел, потом и мастером.
        assert!(world.secrets[Aspect::Soak as usize]);
        world.tick = 50 * 2_000;
        world.fade();
        assert!(world.settlers.iter().all(|s| s.knacks.is_empty()) && !world.secrets[Aspect::Soak as usize]);
        assert_eq!(world.stats.forgotten, 2);
        // Что топор бывает, ещё помнят. Как его вязать — уже нет.
        assert!(world.settlers[0].holds(Truth::Axe) && !world.settlers[0].master_of(Craft::Binding));
    }

    #[test]
    fn a_board_unfolds_down_to_a_vein_in_the_rock() {
        let mut world = wise(1);
        for (hex, vein) in [(Hex::new(0, 4), None), (Hex::new(1, 4), Some(Lode { ore: Ore::all()[4], left: 1 }))] {
            let tile = world.tiles.get_mut(&hex).unwrap();
            (tile.terrain, tile.crop, tile.logs, tile.vein) = (Terrain::Rock, None, 0, vein);
        }
        *world.stock_mut(Item::Fiber) = ROPE_FIBER;
        world.yard.woodpile[Cut::Billet as usize][0] = 4;
        let table = Hex::new(3, 0);
        furnish(&mut world, Piece::Table, table, None);
        let plan = world.plan(&world.settlers[0], Goal::Refit(Piece::Table, table, Make::Plank)).unwrap();
        let at = |want: &dyn Fn(&Action) -> bool| plan.iter().position(want).unwrap_or_else(|| panic!("{plan:?}"));
        let steps = [
            at(&|a| matches!(a, Action::Extract(Tool::Stone, Thing::Vein, _))),
            at(&|a| *a == Action::Forge),
            at(&|a| *a == Action::Haft),
            at(&|a| matches!(a, Action::Hew(_))),
            at(&|a| matches!(a, Action::Refit(..))),
        ];
        assert!(steps.is_sorted(), "{plan:?}");
    }

    #[test]
    fn need_of_a_trunk_unfolds_down_to_bare_hands() {
        let mut world = wise(1);
        let (trunk, rock) = (Hex::new(4, 0), Hex::new(0, 4));
        for (hex, terrain) in [(trunk, Terrain::Tree), (rock, Terrain::Rock)] {
            let tile = world.tiles.get_mut(&hex).unwrap();
            (tile.terrain, tile.crop, tile.sticks, tile.logs) = (terrain, None, 0, 0);
        }
        *world.stock_mut(Item::Fiber) = ROPE_FIBER;
        let plan = world.plan(&world.settlers[0], Goal::Fell(trunk)).unwrap();
        let verbs: Vec<_> = plan.iter().filter(|a| !matches!(a, Action::Go { .. } | Action::Take(..))).collect();
        assert!(
            matches!(
                verbs[..],
                [
                    Action::Extract(Tool::Hand, Thing::Rock, _),
                    Action::Extract(Tool::Stone, Thing::Rock, _),
                    Action::Arm,
                    Action::Twist,
                    Action::Bind,
                    Action::Extract(Tool::Axe, Thing::Trunk, _),
                ]
            ),
            "{plan:?}"
        );
        // Кто не знает ни скола, ни верёвки, тому ствол не свалить.
        world.settlers[0].truths.retain(|t| t.0 != Truth::Yields(Tool::Stone, Thing::Rock));
        assert!(world.plan(&world.settlers[0], Goal::Fell(trunk)).is_none());
    }

    #[test]
    fn vanishing_teaches_to_fear_the_dark() {
        let mut world = World::new(1);
        world.settlers.truncate(2);
        world.lamps[0].fuel = ENDLESS;
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        for q in 1..=20 {
            world.remember(Hex::new(q, 0));
            let tile = world.tiles.get_mut(&Hex::new(q, 0)).unwrap();
            (tile.terrain, tile.crop) = (Terrain::Clay, None);
        }
        world.settlers[0].pos = Hex::new(20, 0);
        until(&mut world, 60, "прозрение", |w| !w.settlers[0].heedless());
        assert!(world.settlers[1].heedless(), "знает только тот, кто исчезал");
        until(&mut world, 120, "бегство к свету", |w| w.is_safe(w.settlers[0].pos));
        assert_eq!(world.settlers.len(), 2);
        assert_eq!(world.truth_for(&world.settlers[0], &world.settlers[1]), Some(Truth::DarkTakes));
    }

    #[test]
    fn hands_and_fire_question_the_world() {
        let mut world = World::new(1);
        let tree = Hex::new(2, 0);
        let tile = world.tiles.get_mut(&tree).unwrap();
        (tile.terrain, tile.crop, tile.growth, tile.sticks) = (Terrain::Tree, None, 0, 5);
        world.settlers[0].pos = tree;
        world.settlers[1].pos = Hex::new(9, 0);
        let sticks = Item::Wood(Cut::Stick);
        world.extract(0, tree, Tool::Hand, Thing::Tree);
        assert_eq!(world.settlers[0].carried(sticks), 3);
        assert!(world.settlers[0].holds(Truth::Yields(Tool::Hand, Thing::Tree)));
        assert!(!world.settlers[1].holds(Truth::Yields(Tool::Hand, Thing::Tree)), "издалека не видно");
        // Палки кончаются, остаётся голый ствол, и руками его не взять.
        world.extract(0, tree, Tool::Hand, Thing::Tree);
        assert_eq!(world.settlers[0].carried(sticks), 5);
        assert_eq!(Thing::at(&world.tiles[&tree]), Some(Thing::Trunk));
        world.extract(0, tree, Tool::Hand, Thing::Trunk);
        assert_eq!(Thing::at(&world.tiles[&tree]), Some(Thing::Trunk));
        assert!(world.settlers[0].holds(Truth::Yields(Tool::Hand, Thing::Trunk)));
        // И сами, без подсказок, они догадаются подбросить дров раньше, чем погаснет костёр.
        let mut world = World::new(1);
        until(&mut world, 3_900, "дерево горит", |w| {
            w.settlers.iter().any(|s| s.holds(Truth::Burns(Fuel::Wood)))
        });
    }

    #[test]
    fn inclinations_bend_desires_and_habits_grow() {
        let mut world = wise(1);
        let s = &mut world.settlers[0];
        let chore = Goal::Gather(Item::Fiber, Hex::ORIGIN);
        s.traits = [Trait::Kind, Trait::Careful];
        let (plain, work, rest) = (s.curiosity(), s.sway(chore, 0.5), s.sway(Goal::Pastime(0), 0.5));
        // Праздность сдвигает выбор, но работу не отменяет, а беда важнее любых склонностей.
        s.traits = [Trait::Kind, Trait::Idle];
        assert!(s.sway(chore, 0.5) < work && s.sway(chore, 0.5) > 0.35);
        assert!(s.sway(Goal::Pastime(0), 0.5) > rest);
        assert_eq!(s.sway(chore, 1.5), 1.5);
        // Опыты бывают у каждого, просто любознательному затеи приходят чаще.
        s.muse(0);
        let (rare, now) = (s.idea_at, s.idea_at);
        assert!(s.leisure(now).is_some() && s.leisure(now - 1).is_none());
        s.traits = [Trait::Curious, Trait::Careful];
        assert!(s.curiosity() > plain + 0.3);
        s.muse(0);
        assert!(s.idea_at < rare);
        // Что делают часто, то и становится любимым.
        let before = s.sway(chore, 0.5);
        for _ in 0..60 {
            world.practise(0, chore);
        }
        assert_eq!(world.settlers[0].favourite, Some(crate::Pursuit::Forage));
        assert!(world.settlers[0].sway(chore, 0.5) > before);
    }

    #[test]
    fn things_reveal_themselves_by_chance() {
        let mut world = World::new(1);
        let clay = Hex::new(2, 0);
        world.tiles.get_mut(&clay).unwrap().terrain = Terrain::Clay;
        world.settlers.truncate(1);
        world.settlers[0].pos = clay;
        let truth = Truth::Yields(Tool::Hand, Thing::Clay);
        world.stumble(0);
        let mut steps = 1;
        while !world.settlers[0].holds(truth) {
            world.tick += 1;
            world.stumble(0);
            steps += 1;
        }
        assert!(steps > 1 && steps < 3_000, "{steps}");
        assert_eq!(world.stats.by_chance, 1);
    }

    #[test]
    fn likeness_makes_a_hypothesis_and_it_may_be_wrong() {
        let mut world = pair_of([Trait::Brave, Trait::Cheerful], [Trait::Careful, Trait::Kind]);
        let savour = |force| Savour { edible: true, satiety: 60.0, taste: 0.5, gift: Gift::Health, force, oily: false };
        let food = |hue, shape| Food::raw(Kind { hue, shape });
        let red_sharp = food(Hue::Red, Shape::Sharp);
        let blank = world.esteem(&world.settlers[0], red_sharp);
        world.settlers[0].lore.push(Belief {
            food: food(Hue::Red, Shape::Round),
            savour: savour(-0.9),
            told_by: None,
            sure: true,
            carved: false,
        });
        let guess = world.settlers[0].guess(red_sharp).unwrap();
        assert_eq!(guess.alike.food.kind, RED_ROUND);
        // Обжёгшись на красном, к красному тянутся меньше.
        assert!(world.esteem(&world.settlers[0], red_sharp) < blank);
        assert!(world.settlers[0].guess(food(Hue::Blue, Shape::Long)).is_none());
        // Проба превращает догадку в знание.
        world.ingest(0, Item::Fruit(Fruit { kind: red_sharp.kind, size: Size::Plain, state: State::Fresh }));
        assert!(world.settlers[0].guess(red_sharp).is_none() && world.settlers[0].tasted(red_sharp));
    }

    #[test]
    fn heat_leans_to_the_middle_but_reaches_the_edges() {
        let heats: Vec<f32> = (0..4_000).flat_map(Heat::all).map(|h| h.0).collect();
        let share =
            |low: f32, high: f32| heats.iter().filter(|h| (low..high).contains(*h)).count() as f32 / heats.len() as f32;
        assert!((share(0.72, 1.28) - 0.68).abs() < 0.02);
        assert!(share(0.0, 0.5) > 0.01 && share(1.5, 9.0) > 0.01);
        assert!((heats.iter().sum::<f32>() / heats.len() as f32 - 1.0).abs() < 0.01);
    }

    #[test]
    fn logs_of_one_breed_burn_alike() {
        let mut world = wise(1);
        let breeds = Breed::all();
        let mut burn = |breed: Breed, tick| {
            world.tick = tick;
            world.settlers[0].logs[breed.index()] = 4;
            world.kindle(0, Cut::Stick, 4, 99.0).1
        };
        assert_eq!(burn(breeds[3], 1), burn(breeds[3], 900));
        assert_ne!(burn(breeds[3], 1), burn(breeds[4], 1));
        assert!(world.settlers[0].ember(breeds[3]).is_some() && world.settlers[1].ember(breeds[3]).is_none());
    }

    #[test]
    fn torch_takes_a_hand() {
        let mut s = Settler::new(1, 0, Hex::new(1, 0));
        let room = |s: &Settler| {
            Size::ALL.map(|size| s.room(Item::Fruit(Fruit { kind: RED_ROUND, size, state: State::Fresh })))
        };
        assert_eq!(room(&s), [8, 2, 1]);
        s.torch = 100;
        assert_eq!(room(&s), [4, 1, 0]);
    }

    #[test]
    fn big_find_is_carried_by_two() {
        let mut world = pair_of([Trait::Brave, Trait::Kind], [Trait::Brave, Trait::Kind]);
        world.lamps[0].fuel = ENDLESS;
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        // Прямая дорога во тьму, в конце которой лежит большой плод.
        let find = Hex::new(14, 0);
        for q in 1..=14 {
            world.remember(Hex::new(q, 0));
            let tile = world.tiles.get_mut(&Hex::new(q, 0)).unwrap();
            (tile.terrain, tile.crop) = (Terrain::Clay, None);
        }
        let nature = Nature { size: Size::Big, place: Place::Ground, deviance: 0.0, step: 2.0 };
        world.laws[RED_ROUND.index()].nature = nature;
        world.tiles.get_mut(&find).unwrap().crop =
            Some(Crop { kind: RED_ROUND, place: Place::Ground, left: [0, 0, 1] });
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        world.settlers[0].pos = Hex::new(13, 0);
        world.settlers[0].torch = 890;
        // Немного еды есть: не до мелочи, но от большой находки не откажутся.
        *world.stock_mut(Item::Stew(RED_ROUND)) = 5;
        until(&mut world, 600, "вынесли вдвоём", |w| {
            // Донести могли и не целым: по дороге плод позволено съесть.
            w.stats.together == 1 && w.settlers.iter().all(|s| w.is_safe(s.pos))
        });
        assert_eq!(world.settlers.len(), 2);
    }

    /// Двое рядом у костра: первому дорого первое, второму второе.
    fn pair_of(a: [Trait; 2], b: [Trait; 2]) -> World {
        let mut world = wise(1);
        world.settlers.truncate(2);
        (world.settlers[0].traits, world.settlers[1].traits) = (a, b);
        for (s, q) in world.settlers.iter_mut().zip([1, 2]) {
            s.pos = Hex::new(q, 0);
            (s.hunger, s.fatigue) = (0.0, 0.0);
        }
        world
    }

    #[test]
    fn no_quarrel_without_a_cause() {
        let mut world = pair_of([Trait::Brave, Trait::Grumpy], [Trait::Brave, Trait::Grumpy]);
        world.settlers[0].strain = 95.0;
        world.change_bond(0, 1, -90.0);
        let quarrel = |w: &World| {
            let mut options = Vec::new();
            w.weigh_society(0, &mut options);
            options.iter().any(|o| matches!(o.0, Goal::Quarrel(_)))
        };
        // Можно не выносить друг друга и быть на пределе, но ссориться не о чем.
        assert!(!quarrel(&world));
        world.settlers[1].hunger = 10.0;
        world.deed(1, Deed::Shout, Some(0));
        world.deed(1, Deed::Shout, Some(0));
        world.tick += 200;
        assert!(quarrel(&world));
    }

    #[test]
    fn one_deed_two_verdicts() {
        let mut world = pair_of([Trait::Brave, Trait::Cheerful], [Trait::Careful, Trait::Kind]);
        for s in &mut world.settlers {
            // Одинаковая природа, разница только в чертах.
            s.face = 12_345;
        }
        let (bold, wary) = (&world.settlers[0], &world.settlers[1]);
        assert!(bold.cares(Value::Daring) > wary.cares(Value::Daring));
        assert!(bold.verdict(Deed::Reckless) > wary.verdict(Deed::Reckless) + 5.0);
    }

    #[test]
    fn unseen_is_unjudged_and_misread_is_cleared() {
        let mut world = pair_of([Trait::Kind, Trait::Careful], [Trait::Kind, Trait::Grumpy]);
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        world.settlers[1].hunger = 80.0;
        world.settlers[1].pos = Hex::new(5, 0);
        world.settlers[1].face = 0;
        world.settlers[0].goal = Goal::Feed(1);
        world.settlers[1].plan = [Action::Sleep].into();
        world.settlers[1].work = 1;
        world.last_portion(0);
        assert!(world.settlers[1].grudges.is_empty(), "спящий ничего не видел");
        world.settlers[1].plan.clear();
        world.last_portion(0);
        assert!(world.settlers[1].grudges.iter().all(|g| g.mistaken) && !world.settlers[1].grudges.is_empty());
        world.clear_up(0);
        assert!(world.settlers[1].grudges.is_empty());
    }

    #[test]
    fn grudge_is_aired_then_forgiven() {
        let mut world = pair_of([Trait::Kind, Trait::Cheerful], [Trait::Kind, Trait::Cheerful]);
        world.judge(0, 1, Deed::LastPortion, -20.0, None, false);
        let before = world.regard(0, 1);
        assert!(before.liking < 0.0 && before.trust < 0.0);
        world.settle_quarrel(0, 1, crate::society::Answer::Sorry);
        assert!(world.settlers[0].hurt_by(1) < 5.0 && world.regard(0, 1).liking > before.liking);
        world.settle_quarrel(0, 1, crate::society::Answer::Stubborn);
        assert!(world.settlers[0].grudges[0].aired == 1);
    }

    #[test]
    fn people_break_after_the_danger_not_in_it() {
        let mut world = onslaught(2, 400);
        for s in &mut world.settlers {
            s.plan.clear();
            s.fatigue = 0.0;
        }
        world.settlers[0].traits = [Trait::Kind, Trait::Cheerful];
        world.settlers[0].strain = 100.0;
        world.bear(0);
        assert!(world.settlers[0].outburst.is_none());
        world.sea.tide = Tide::Calm;
        world.settlers[0].strain = 100.0;
        world.bear(0);
        assert!(matches!(world.settlers[0].outburst, Some((Outburst::Cry | Outburst::Leave, _))));
        // И это проходит.
        until(&mut world, 400, "успокоение", |w| w.settlers[0].outburst.is_none());
        assert!(world.settlers[0].strain < 60.0);
    }

    /// Главное обещание игры: люди справляются без игрока.
    /// Полчаса игрового времени, шестнадцать разных миров: на восьми итог решало, повезло ли с сидами.
    #[test]
    fn colonies_survive_on_their_own() {
        let results: Vec<_> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..16).map(|seed| s.spawn(move || half_an_hour(seed * 100))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        for r in &results {
            println!("{}", r.2);
        }
        let alive = results.iter().filter(|r| r.0 > 0).count();
        let total = |f: fn(&Stats) -> u32| results.iter().map(|r| f(&r.1)).sum::<u32>();
        assert!(total(|s| s.talks) > 400 && total(|s| s.sewn) > 20 && total(|s| s.kills) > 10);
        // Тысячи вылазок — это не жизнь, а метание между целями.
        assert!(results.iter().all(|r| r.1.trips < 400), "люди мечутся");
        assert!(total(|s| s.trips) > 160, "во тьму незачем ходить");
        assert!(alive >= 14, "выжило поселений: {alive} из 16");
        assert!(total(|s| s.saved) > total(|s| s.lured), "дозор никого не бережёт");
        assert!(total(|s| s.quarrels) > 0 && total(|s| s.amends) > 0, "ни ссор, ни примирений");
        // Срыв — редкость: в большинстве поселений его не бывает вовсе. Считают поселения, а не срывы:
        // одна затяжная вражда даёт их десяток, и общий счёт решает, повезло ли с сидами.
        let shaken = results.iter().filter(|r| r.1.outbursts > 0).count();
        assert!(shaken <= 6, "срывы в {shaken} поселениях из 16");
        // Лежанки слёживаются и стелются заново, поэтому смотрят не на последний миг, а на всё время.
        let bedded = results.iter().map(|r| r.3).sum::<f32>() / results.len() as f32;
        println!("постель есть {bedded:.2} времени");
        assert!(bedded >= 0.75, "людям не на чем спать: постель есть лишь {bedded:.2} времени");
    }

    fn half_an_hour(seed: u64) -> (usize, Stats, String, f32) {
        let mut world = World::new(seed);
        let mut settled = None;
        // Доли человеко-времени: сон и лавки, а ещё сколько времени спят не все и не никто.
        let (mut asleep, mut seated, mut apart) = (0.0, 0.0, 0.0);
        let mut tabled = 0.0;
        // Доля людей с постелью, когда первые хлопоты уже позади.
        let mut bedded = 0.0;
        let (mut max_tiles, mut low_fire, mut mood, mut strain) = (0, f32::MAX, 0.0, 0.0);
        for _ in 0..18_000 {
            world.tick();
            // С одной лавкой на всех за столом не посидишь.
            let benches = world.furniture.iter().filter(|f| f.piece == Piece::Bench && f.done).count();
            tabled += (world.table().is_some() && benches > 1) as i32 as f32;
            max_tiles = max_tiles.max(world.known_count());
            low_fire = low_fire.min(world.lamps[0].fuel);
            if settled.is_none() && world.settlers.iter().all(|s| world.lacks_at_home(s.id).is_none()) {
                settled = Some(world.tick / 600);
            }
            let people = world.settlers.len().max(1) as f32;
            let sleepers = world.settlers.iter().filter(|s| s.asleep()).count() as f32;
            asleep += sleepers / people / 18_000.0;
            if world.tick > 6_000 {
                let beds = world.settlers.iter().filter(|s| world.lacks_at_home(s.id) != Some(Piece::Bed)).count();
                bedded += beds as f32 / people / 12_000.0;
            }
            apart += (sleepers > 0.0 && sleepers < people) as i32 as f32 / 18_000.0;
            seated += world.settlers.iter().filter(|s| world.sitting(s)).count() as f32 / people / 18_000.0;
            mood += world.settlers.iter().map(Settler::mood).sum::<f32>() / people / 18_000.0;
            strain += world.settlers.iter().map(|s| s.strain).sum::<f32>() / people / 18_000.0;
        }
        assert!(max_tiles < 8_000);
        let wearing: usize = world.settlers.iter().map(|s| s.garments.len()).sum();
        println!("сон {asleep:.2}, вразнобой {apart:.2}, за столом {seated:.2}, напряжение {strain:.0}");
        if world.settlers.len() > 2 {
            // Миры выпадают разные: в голодном за столом почти не сидят.
            // Бывает и так, что собрались одни малоспящие, а бывает, что одни сони: до 0.47 от мира к миру.
            // Вразнобой обычно больше 0.4, но вчетвером изредка засыпают почти всегда разом: до 0.19.
            assert!((0.05..0.5).contains(&asleep) && apart > 0.15, "жизнь разладилась");
            // До стола нужно дорасти, но где он давно стоит, там за ним и сидят.
            assert!(tabled < 6_000.0 || seated > 0.005, "стол стоит без дела");
        }
        // Ушедшие ко второму костру ставят постели у него, а между кострами бывает темно.
        let doors = world.yards().flat_map(|y| y.pos.neighbors());
        let reachable: Vec<_> = doors.filter(|&h| world.is_dry(h)).map(|h| world.reachable(h, true)).collect();
        for f in world.furniture.iter().filter(|f| f.piece != Piece::Table) {
            assert!(reachable.iter().any(|r| r.contains_key(&f.pos)), "отрезано: {f:?}");
        }
        let report = format!(
            "{} человек, дом за {settled:?} мин из {} вещей, запас {:?}, настроение {mood:.0}, одежды {wearing}, костёр от {low_fire:.0}, связи {:.0?}, {:?}",
            world.settlers.len(),
            world.furniture.len(),
            (Cut::ALL.map(|c| world.stock(Item::Wood(c))), world.meals()),
            world.regards.values().map(|r| r.liking).collect::<Vec<_>>(),
            world.stats
        );
        (world.settlers.len(), world.stats, report, bedded)
    }

    const BLUE_LONG: Kind = Kind { hue: Hue::Blue, shape: Shape::Long };

    /// Лицо, которому такие плоды по вкусу именно настолько.
    fn palate(fits: impl Fn(&Settler) -> bool) -> u64 {
        let mut s = Settler::new(1, 0, Hex::ORIGIN);
        (0..100_000)
            .find(|&face| {
                s.face = face;
                fits(&s)
            })
            .expect("такой человек найдётся")
    }

    /// Двое за сытым запасом: первый любит красное круглое, второй его терпеть не может.
    fn hosts() -> World {
        let mut world = pair_of([Trait::Kind, Trait::Cheerful], [Trait::Kind, Trait::Cheerful]);
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        let savour = Savour { edible: true, satiety: 60.0, taste: 0.0, gift: Gift::Health, force: 0.0, oily: false };
        for s in &mut world.settlers {
            for kind in [RED_ROUND, BLUE_LONG] {
                for prep in crate::fruit::Prep::ALL {
                    s.lore.push(Belief { food: Food { kind, prep }, savour, told_by: None, sure: true, carved: false });
                }
            }
        }
        world.settlers[0].face = palate(|s| s.savours(RED_ROUND) > 0.6 && s.savours(BLUE_LONG).abs() < 0.1);
        world.settlers[1].face =
            palate(|s| s.savours(RED_ROUND) < -0.6 && s.savours(BLUE_LONG) > 0.6 && s.cares(Value::Fairness) > 1.2);
        world.settlers[1].hunger = 50.0;
        world
    }

    fn plain(kind: Kind) -> Item {
        Item::Fruit(Fruit { kind, size: Size::Plain, state: State::Fresh })
    }

    #[test]
    fn tastes_are_learned_by_offering_food() {
        let mut world = hosts();
        assert!(world.settlers.iter().all(|s| s.palates.is_empty()), "поначалу о чужих вкусах не знает никто");
        for kind in [RED_ROUND, BLUE_LONG] {
            *world.stock_mut(plain(kind)) = 6;
        }
        let treat = |w: &World| w.treat_for(&w.settlers[0], &w.settlers[1], true);
        assert_eq!(treat(&world), Some(plain(RED_ROUND)), "не зная чужого вкуса, судят по себе");
        assert!(!world.offered(0, 1, plain(RED_ROUND)), "нелюбимое не берут");
        let known = world.settlers[0].palates.clone();
        assert!(known.len() == 1 && !known[0].likes && known[0].of == world.settlers[1].id);
        assert!(world.settlers[1].palates.is_empty(), "узнаёт только тот, кто предлагал");
        assert_eq!(treat(&world), Some(plain(BLUE_LONG)), "второй раз так не ошибутся");
        assert!(world.offered(0, 1, plain(BLUE_LONG)));
        assert!(world.regard(world.settlers[1].id, world.settlers[0].id).liking > 0.0);
        // Голодному не до капризов.
        world.settlers[1].hunger = 80.0;
        assert!(world.offered(0, 1, plain(RED_ROUND)));
    }

    #[test]
    fn a_treat_happens_by_itself() {
        let mut world = hosts();
        world.lamps[0].fuel = ENDLESS;
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        *world.stock_mut(plain(RED_ROUND)) = 20;
        *world.stock_mut(plain(BLUE_LONG)) = 20;
        until(&mut world, 12_000, "кто-то угостил", |w| w.stats.palates > 0);
    }

    #[test]
    fn taste_offends_only_those_who_were_known() {
        let mut world = hosts();
        *world.stock_mut(plain(BLUE_LONG)) = 6;
        let sore = |w: &World, deed| w.settlers[1].grudges.iter().any(|g| g.deed == deed);
        world.served(0, RED_ROUND);
        assert!(!sore(&world, Deed::OwnTaste), "повар не знал");
        world.offered(0, 1, plain(RED_ROUND));
        world.served(0, RED_ROUND);
        assert!(sore(&world, Deed::OwnTaste));
        // Чужое любимое: сначала по незнанию, потом нет.
        *world.stock_mut(plain(BLUE_LONG)) = 0;
        world.snatch(0, plain(BLUE_LONG));
        assert!(!sore(&world, Deed::Snatch));
        world.offered(0, 1, plain(BLUE_LONG));
        world.snatch(0, plain(BLUE_LONG));
        assert!(sore(&world, Deed::Snatch));
    }

    #[test]
    fn promised_cook_minds_the_others() {
        let mut world = hosts();
        for kind in [RED_ROUND, BLUE_LONG] {
            *world.stock_mut(plain(kind)) = 6;
        }
        let pot = |w: &World| w.pot_choice(&w.settlers[0]).and_then(|p| p.0.food()).map(|f| f.kind);
        assert_eq!(pot(&world), Some(RED_ROUND));
        world.offered(0, 1, plain(RED_ROUND));
        let id = world.settlers[1].id;
        world.settlers[0].promises.push((id, Deed::OwnTaste));
        world.offered(0, 1, plain(BLUE_LONG));
        assert_eq!(pot(&world), Some(BLUE_LONG));
    }

    #[test]
    fn some_fruit_is_only_for_the_pot() {
        for seed in 0..40 {
            let world = World::new(seed);
            let tough = Kind::all().filter(|&kind| !world.savour(Food::raw(kind)).edible).count();
            assert!(tough < 15, "{tough}");
            let light = |k: &Kind| world.laws[k.index()].nature.size != Size::Big;
            for kind in [fruit::staple(world.seed, |_| true), fruit::staple(world.seed, light)].into_iter().flatten() {
                assert!(world.savour(Food::raw(kind)).edible, "до горшка ещё нужно дожить");
            }
            let fed = Item::foods().filter(|&i| world.stock(i) > 0).all(|i| world.savour(i.food().unwrap()).edible);
            assert!(fed, "с собой несли то, что можно съесть сразу");
        }
        let mut world = wise(1);
        let seed = (0..).find(|&s| !World::new(s).savour(Food::raw(RED_ROUND)).edible).unwrap();
        world.laws = World::new(seed).laws;
        *world.stock_mut(plain(RED_ROUND)) = 8;
        world.settlers[0].hunger = 95.0;
        world.ingest(0, plain(RED_ROUND));
        let s = &world.settlers[0];
        assert_eq!(s.hunger, 95.0, "не насытило");
        assert!(!world.would_eat(s, plain(RED_ROUND)), "второй раз жевать не станет даже голодный");
        assert!(world.worth_carrying(s, RED_ROUND) > 0.0 && world.potfuls(s) > 0.0, "но в горшок годится");
        world.yard.ware = Ware::default();
        assert!(world.worth_carrying(&world.settlers[0], RED_ROUND) > 0.0, "кто знает толк, замочит");
        world.settlers[0].truths.retain(|t| t.0 != Truth::Softens);
        assert!(world.worth_carrying(&world.settlers[0], RED_ROUND) <= 0.0, "без горшка незачем и нести");
    }

    #[test]
    fn tastes_show_at_the_common_meal() {
        let mut world = hosts();
        *world.stock_mut(plain(BLUE_LONG)) = 10;
        world.settlers[0].hunger = 40.0;
        world.invite(0);
        assert!(world.mealtime(), "голодного соседа зовут с собой");
        world.settlers[0].ate_at = Some(world.tick);
        world.dine(1, plain(BLUE_LONG));
        assert!(world.settlers[0].palates.iter().any(|p| p.likes), "сосед по еде видит, что понравилось");
        assert!(world.settlers[1].moodlets.iter().any(|m| m.label == "поели вместе"));
        // Кто не ел рядом, тот ничего и не узнал.
        let mut world = hosts();
        world.dine(1, plain(BLUE_LONG));
        assert!(world.settlers[0].palates.is_empty());
    }

    #[test]
    fn a_stake_burns_out_but_a_lamp_lasts() {
        let mut world = wise(1);
        let site = Hex::new(4, 0);
        world.remember(site);
        let tile = world.tiles.get_mut(&site).unwrap();
        (tile.terrain, tile.crop, tile.logs) = (Terrain::Grass, None, 0);
        world.lamps[0].fuel = ENDLESS;
        world.relight();
        // Лампы ещё нет: остаётся воткнуть палку, а она горит не дольше, чем в руке.
        world.sites.push(site);
        let plan = world.plan(&world.settlers[0], Goal::Build(site)).unwrap();
        let stick = Item::Wood(Cut::Stick);
        assert_eq!(plan.back(), Some(&Action::Build(stick, site)));
        world.settlers.clear();
        world.lamps.push(Lamp { pos: site, fuel: Cut::Stick.fire(), oil: false, fire: false });
        run(&mut world, TORCH_TICKS as u64 + 5);
        assert_eq!(world.lamps.len(), 1, "от факела ничего не остаётся");
        world.lamps.push(Lamp { pos: site, fuel: 10.0, oil: true, fire: false });
        run(&mut world, 10 * TORCH_TICKS as u64);
        assert!(world.lamps[1].fuel > 0.0);
        // Лампу убирают целиком и могут поставить снова.
        world.toggle_site(site);
        assert_eq!((world.lamps.len(), world.stock(Item::Lamp)), (1, 1));
    }

    #[test]
    fn a_lamp_takes_fat_fruit_stone_and_craft() {
        for seed in 0..60 {
            let laws = Law::all(seed);
            let fat = |stewed| Kind::all().map(move |k| (k, stewed));
            let world = World::uninhabited(seed);
            let oily = fat(false).filter(|f| world.savour(Food::raw(f.0)).oily).count();
            assert!((1..laws.len()).contains(&oily), "жирное есть в каждом мире");
        }
        let mut world = wise(1);
        let kind = Kind::all().find(|&k| world.savour(Food::raw(k)).oily).unwrap();
        let fruit = Fruit { kind, size: Size::Plain, state: State::Fresh };
        assert!(!world.settlers[0].knows_fat(kind), "жирный ли плод, с виду не понять");
        let savour = *world.savour(Food::raw(kind));
        let food = Food::raw(kind);
        world.settlers[0].lore.push(Belief { food, savour, told_by: None, sure: true, carved: false });
        assert!(world.settlers[0].knows_fat(kind));
        world.settlers[0].carry = Some((Item::Fruit(fruit), 2));
        assert!(world.press(0, fruit, 2) && world.stock(Item::Oil) == 2);
        give_clay(&mut world, [1, 0, 0]);
        world.settlers[0].has_rope = true;
        assert!(world.make_lamp(0) && world.stock(Item::Lamp) == 1 && world.stock(Item::Oil) == 2);
        assert!(!world.settlers[0].has_rope && world.settlers[0].carry.is_none());
    }

    /// Один человек со всем, что нужно на лампу, и с такими неудачами за плечами.
    fn lampwright(flops: &[(Aspect, u8)]) -> World {
        let mut world = wise(1);
        world.settlers.truncate(1);
        let s = &mut world.settlers[0];
        s.truths.retain(|t| t.0 != Truth::Lamp);
        s.knacks.retain(|k| !Craft::Lampwork.aspects().contains(&k.aspect));
        for &(aspect, choice) in flops {
            s.retain(aspect, choice, Source::Seen, 0, true);
        }
        s.has_rope = true;
        let id = s.id;
        furnish(&mut world, Piece::Bed, Hex::new(2, 0), Some(id));
        *world.stock_mut(Item::Oil) = 1;
        world
    }

    #[test]
    fn whoever_ruled_out_every_wrong_way_makes_the_lamp_as_work() {
        let all = [(Aspect::Wick, 1), (Aspect::Wick, 2), (Aspect::Bowl, 1), (Aspect::Bowl, 2)];
        let wish = |flops: &[(Aspect, u8)]| {
            let mut world = lampwright(flops);
            give_clay(&mut world, [1, 0, 0]);
            world.settlers[0].carry = None;
            world.yard.cubes = std::mem::take(&mut world.settlers[0].cubes);
            world.settlers[0].idea_at = u64::MAX;
            world.weigh(0).into_iter().find(|o| o.0 == Goal::Lamp).map(|o| o.1)
        };
        assert!(wish(&all).is_some_and(|w| w >= 0.5), "угадывать нечего — это работа");
        assert!(wish(&all[..3]).is_some_and(|w| w < 0.5), "ещё гадает — это затея");
        assert_eq!(wish(&[]), None, "не до затей");
        let mut idle = lampwright(&[]);
        give_clay(&mut idle, [1, 0, 0]);
        idle.settlers[0].carry = None;
        idle.yard.cubes = std::mem::take(&mut idle.settlers[0].cubes);
        (idle.settlers[0].idea_at, idle.settlers[0].boredom) = (0, 0.0);
        let lamp = idle.weigh(0).into_iter().find(|o| o.0 == Goal::Lamp).map(|o| o.1);
        assert!(lamp > idle.settlers[0].leisure(idle.tick), "масло без дела весомее прочих затей");
        idle.furniture.clear();
        assert!(idle.weigh(0).iter().all(|o| o.0 != Goal::Lamp), "сначала постель, потом фитиль");
        let mut world = lampwright(&all);
        give_clay(&mut world, [1, 0, 0]);
        assert!(world.make_lamp(0), "остался один способ, и он верный");
    }

    #[test]
    fn clay_is_worth_a_trip_when_only_the_bowl_is_missing() {
        let mut world = lampwright(&[]);
        assert!(world.clay_need() >= 0.5, "масло и фитиль есть, дело за глиной");
        *world.stock_mut(Item::Oil) = 0;
        assert!(world.clay_need() < 0.5, "без масла глина подождёт");
        *world.stock_mut(Item::Oil) = 1;
        world.yard.cubes[Cube { matter: Matter::Clay, grade: 0 }.index()] = 1;
        assert!(world.clay_need() < 0.5, "на плошку уже хватает");
    }

    #[test]
    fn oil_is_poured_back_from_a_failed_lamp_unless_it_spilled() {
        let left = |flops: &[(Aspect, u8)]| {
            let mut world = lampwright(flops);
            give_clay(&mut world, [1, 0, 0]);
            // Верный способ пока не приходит в голову.
            world.tick = (0..)
                .find(|&t| {
                    world.tick = t;
                    world.hunch_at(0, Aspect::Wick) + world.hunch_at(0, Aspect::Bowl) > 0
                })
                .unwrap();
            assert!(!world.make_lamp(0) && world.stock(Item::Oil) == 0);
            world.yard.dregs
        };
        assert_eq!(left(&[(Aspect::Wick, 0), (Aspect::Bowl, 2)]), 0.0, "из плоской растеклось");
        let deep = left(&[(Aspect::Wick, 0), (Aspect::Bowl, 1)]);
        assert!((0.5..1.0).contains(&(deep / crate::oil::OIL_FIRE)), "из глубокой слили: {deep}");
    }

    #[test]
    fn a_kiln_is_hotter_than_any_fire() {
        let mut world = wise(1);
        let ore = Ore::all()[0];
        world.ores = Ores::only(ore, Fate::Metal { wear: 1.4 });
        world.lamps[0].fuel = 40.0;
        (world.settlers[0].ore, world.settlers[0].has_stone) = (Some(ore), true);
        assert!(!world.forge(0), "костру не хватает жара");
        world.yard.hearth = vec![Cube { matter: Matter::Brick, grade: 0 }; soil::HEARTH];
        assert!(world.wants_kiln());
        let mut options = Vec::new();
        world.yard.cubes[Cube { matter: Matter::Brick, grade: 0 }.index()] = 9;
        world.settlers[0].carry = None;
        world.weigh_kiln(0, &mut options);
        let Some(&(Goal::Raise(hex), _)) = options.first() else { panic!("печь не нужна: {options:?}") };
        for _ in 0..3 {
            world.settlers[0].carry = Some((Item::Cube(Matter::Brick), 3));
            world.settlers[0].cubes = Pile::default();
            world.settlers[0].cubes[Cube { matter: Matter::Brick, grade: 0 }.index()] = 3;
            assert!(world.raise_kiln(0, 3, hex));
        }
        assert!(world.furnace().is_some() && world.blocked(hex));
        // Холодную печь сперва топят, и план это знает.
        assert!(!world.forge(0) && world.settlers[0].ore == Some(ore));
        world.yard.woodpile[Cut::Billet as usize][0] = 10;
        assert!(world.plan(&world.settlers[0], Goal::Forge).is_none(), "без угля ковать незачем");
        *world.stock_mut(Item::Char) = 1;
        let plan = world.plan(&world.settlers[0], Goal::Forge).unwrap();
        let puts = plan.iter().filter(|a| matches!(a, Action::Put(_, _, crate::plan::Into::Kiln(_))));
        assert_eq!(puts.count(), 2, "и дрова, и уголь: {plan:?}");
        world.yard.kiln.as_mut().unwrap().fuel = 5.0;
        assert!(!world.forge(0) && world.feed_char(hex, 1));
        assert!(world.forge(0) && world.settlers[0].blade == Some(ore));
    }

    #[test]
    fn a_lamp_in_hand_outlasts_a_torch_and_wastes_no_oil() {
        let mut world = wise(1);
        let site = Hex::new(1, 0);
        world.settlers.truncate(1);
        world.settlers[0].pos = site;
        let light = |world: &mut World, action| {
            world.settlers[0].plan = [action].into();
            let mut work = 0;
            world.perform(0, action, &mut work);
        };
        // Без масла лампа ни к чему: берут палку.
        *world.stock_mut(Item::Lamp) = 1;
        light(&mut world, Action::LightTorch);
        assert_eq!((world.settlers[0].torch, world.settlers[0].lamp), (TORCH_TICKS, None));
        let torch = world.settlers[0].glow();
        light(&mut world, Action::DouseTorch);
        *world.stock_mut(Item::Oil) = 1;
        light(&mut world, Action::LightTorch);
        let s = &world.settlers[0];
        assert!(s.torch > 3 * TORCH_TICKS && s.glow() < torch && s.free_hands() == 1);
        assert_eq!((world.stock(Item::Lamp), world.stock(Item::Oil)), (0, 0));
        // Что не сгорело, возвращается, а сгоревшее — нет.
        world.settlers[0].torch -= 250;
        light(&mut world, Action::DouseTorch);
        let s = &world.settlers[0];
        assert_eq!((s.torch, s.lamp, world.stock(Item::Lamp), world.stock(Item::Oil)), (0, None, 1, 0));
        assert!(world.yard.dregs > 2.0 && world.yard.dregs < 2.5);
        // Тень гасит и лампу, но масло остаётся, и её можно раздуть.
        light(&mut world, Action::LightTorch);
        let left = world.settlers[0].torch;
        world.settlers[0].put_out();
        assert_eq!((world.settlers[0].torch, world.settlers[0].lamp), (0, Some(left)));
        // У костра потухшую ставят к запасам.
        world.shelve_lamps();
        assert_eq!((world.settlers[0].lamp, world.stock(Item::Lamp)), (None, 1));
    }

    #[test]
    fn the_starving_go_for_food_and_do_not_dither() {
        let mut world = wise(1);
        world.lamps[0].fuel = ENDLESS;
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        world.shades.clear();
        // Плод во тьме, дорога к нему прямая, а сил почти не осталось.
        let find = Hex::new(14, 0);
        for q in 1..=14 {
            world.remember(Hex::new(q, 0));
            let tile = world.tiles.get_mut(&Hex::new(q, 0)).unwrap();
            (tile.terrain, tile.crop, tile.logs) = (Terrain::Clay, None, 0);
        }
        world.settlers.truncate(2);
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.hunger, s.health, s.fatigue) = (Hex::new(12, 0), 500, 100.0, 30.0, 93.0);
        world.relight();
        for tile in world.tiles.values_mut() {
            tile.crop = None;
        }
        world.tiles.get_mut(&find).unwrap().crop =
            Some(Crop { kind: RED_ROUND, place: Place::Ground, left: [0, 2, 0] });
        assert!(!world.is_safe(world.settlers[0].pos) && world.starving(&world.settlers[0]));
        let goal = |world: &World| {
            let options = world.weigh(0);
            options.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
        };
        let plum = Goal::Gather(Item::Fruit(Fruit { kind: RED_ROUND, size: Size::Plain, state: State::Fresh }), find);
        assert_eq!(goal(&world), plum, "{:?}", world.weigh(0));
        // Но если на обратный путь огня не хватит, туда и незачем.
        world.settlers[0].torch = 190;
        assert_ne!(goal(&world), plum);
        // А когда дома есть что поесть, слабый возвращается.
        world.settlers[0].torch = 500;
        *world.stock_mut(Item::Stew(RED_ROUND)) = 3;
        assert_eq!(goal(&world), Goal::Return);
    }

    #[test]
    fn a_dead_fire_is_lit_again() {
        // С факелом в руке, на ощупь и когда дрова лежат тут же.
        for (torch, logs) in [(300, 0), (0, 0), (0, 2)] {
            let mut world = wise(1);
            world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
            let site = Hex::new(6, 0);
            for q in 1..=6 {
                world.remember(Hex::new(q, 0));
                let tile = world.tiles.get_mut(&Hex::new(q, 0)).unwrap();
                (tile.terrain, tile.crop, tile.logs) = (Terrain::Grass, None, 0);
            }
            let tree = world.tiles.get_mut(&site).unwrap();
            tree.sticks = 8;
            tile_tree(tree);
            world.yard.woodpile = Default::default();
            world.yard.woodpile[Cut::Billet as usize][0] = logs;
            world.lamps[0].fuel = 0.0;
            for (s, at) in world.settlers.iter_mut().zip(Hex::ORIGIN.neighbors()) {
                (s.pos, s.carry, s.fatigue, s.hunger) = (at, None, 20.0, 20.0);
            }
            world.settlers[0].torch = torch;
            let people = world.settlers.len();
            world.relight();
            until(&mut world, 250, "костёр горит снова", |w| w.lamps[0].fuel > 0.0);
            assert_eq!(world.settlers.len(), people, "факел {torch}, поленьев {logs}");
        }
    }

    #[test]
    fn who_needs_wood_tries_the_tree_at_hand() {
        let mut world = wise(1);
        world.settlers.truncate(1);
        world.settlers[0].truths.retain(|t| !matches!(t.0, Truth::Yields(_, Thing::Tree | Thing::Log | Thing::Trunk)));
        world.yard.woodpile = Default::default();
        world.lamps[0].fuel = 14.0;
        let s = &mut world.settlers[0];
        (s.pos, s.hunger, s.fatigue, s.carry) = (Hex::new(1, 0), 10.0, 20.0, None);
        let tile = world.tiles.get_mut(&Hex::new(3, 0)).unwrap();
        (tile.crop, tile.sticks, tile.logs) = (None, 8, 0);
        tile_tree(tile);
        let best = world.weigh(0).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
        assert!(matches!(best, Goal::Probe(_, Thing::Tree | Thing::Log, _)), "{best:?}");
    }

    fn tile_tree(tile: &mut Tile) {
        tile.terrain = Terrain::Tree;
    }

    #[test]
    fn a_wedge_splits_a_log_without_an_axe() {
        let mut world = wise(1);
        world.settlers.truncate(1);
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        let site = Hex::new(3, 0);
        let tile = world.tiles.get_mut(&site).unwrap();
        (tile.terrain, tile.crop, tile.logs) = (Terrain::Grass, None, 1);
        let s = &mut world.settlers[0];
        (s.has_stone, s.has_flake, s.has_axe, s.carry) = (true, true, false, None);
        (s.hunger, s.fatigue) = (10.0, 10.0);
        s.truths.retain(|t| t.0 != Truth::Axe);
        // Секреты уже найдены, иначе первая палка могла бы пропасть.
        for &aspect in Craft::Wedging.aspects() {
            world.settlers[0].retain(aspect, 0, Source::Seen, 0, true);
        }
        *world.stock_mut(Item::Wood(Cut::Stick)) = 6;
        let goal = Goal::Gather(Item::Wood(Cut::Billet), site);
        let plan = world.plan(&world.settlers[0], goal).unwrap();
        let at = |a: Action| plan.iter().position(|&b| b == a).unwrap_or_else(|| panic!("{a:?} {plan:?}"));
        assert!(at(Action::Whittle) < at(Action::Extract(Tool::Wedge, Thing::Log, site)));
        world.settlers[0].has_stick = true;
        assert!(world.whittle(0) && world.settlers[0].has_wedge && !world.settlers[0].has_stick);
        world.extract(0, site, Tool::Wedge, Thing::Log);
        assert!(world.settlers[0].carried(Item::Wood(Cut::Billet)) > 0 && world.tiles[&site].logs == 0);
        // Дерево по дереву служит недолго, и без камня клин бесполезен.
        let mut blows = 1;
        while world.settlers[0].has_wedge {
            world.wear_wedge(0);
            blows += 1;
        }
        assert!((4..=12).contains(&blows), "{blows}");
        world.settlers[0].has_wedge = true;
        assert!(world.can_arm(&world.settlers[0], Tool::Wedge, false));
        world.settlers[0].has_stone = false;
        assert!(!world.can_arm(&world.settlers[0], Tool::Wedge, false));
    }

    #[test]
    fn the_wedge_is_made_for_those_who_cannot() {
        let mut world = wise(1);
        world.settlers.truncate(2);
        world.settlers[1].pos = world.settlers[0].pos;
        for s in &mut world.settlers {
            (s.has_axe, s.has_wedge) = (false, false);
        }
        for _ in 0..2 {
            for &aspect in Craft::Wedging.aspects() {
                world.settlers[0].retain(aspect, 0, Source::Seen, 0, true);
            }
            (world.settlers[0].has_stick, world.settlers[0].has_flake) = (true, true);
            assert!(world.whittle(0));
        }
        assert!(world.settlers.iter().all(|s| s.has_wedge) && world.settlers[0].has_flake);
    }

    #[test]
    fn hunger_wakes_even_a_sleepyhead() {
        let mut world = wise(1);
        world.settlers.truncate(1);
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        *world.stock_mut(Item::Stew(RED_ROUND)) = 5;
        let s = &mut world.settlers[0];
        s.traits = [Trait::Sleepy, Trait::Sleepy];
        (s.hunger, s.fatigue, s.carry) = (80.0, 90.0, None);
        (s.goal, s.plan) = (Goal::Sleep, [Action::Sleep].into());
        // Просто голодный досыпает, а голодающий встаёт поесть.
        world.tick();
        assert!(world.settlers[0].asleep());
        world.settlers[0].hunger = 90.0;
        until(&mut world, 200, "встал и поел", |w| w.settlers[0].hunger < 70.0);
    }

    #[test]
    fn an_island_of_light_is_not_a_trap() {
        // Дорогу домой уже забыла тьма, но до костра рукой подать.
        let mut world = wise(1);
        world.settlers.truncate(1);
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        let here = Hex::new(6, 0);
        world.remember(here);
        (world.settlers[0].pos, world.settlers[0].torch) = (here, 0);
        world.safe = Hex::ORIGIN.neighbors().into_iter().chain([here]).collect();
        world.tiles.retain(|h, _| h.distance(Hex::ORIGIN) <= 1 || *h == here);
        for h in Hex::ORIGIN.neighbors() {
            let tile = world.tiles.get_mut(&h).unwrap();
            (tile.terrain, tile.crop) = (Terrain::Grass, None);
        }
        let haven = world.haven(here).unwrap();
        assert!(haven.distance(Hex::ORIGIN) == 1, "{haven:?}");
        assert!(world.weigh(0).iter().any(|o| o.0 == Goal::Flee));
    }

    #[test]
    fn soft_ore_melts_in_a_plain_fire_and_makes_no_tool() {
        let mut world = wise(1);
        let ore = Ore::all()[0];
        world.ores = Ores::only(ore, Fate::Soft);
        (world.settlers[0].ore, world.settlers[0].has_stone) = (Some(ore), true);
        assert!(!world.forge(0) && world.settlers[0].ore.is_none() && world.settlers[0].blade.is_none());
        assert!(world.settlers[0].knows_soft(ore) && !world.lacks_heat(&world.settlers[0]));
    }

    /// Двое у костра и мягкая руда, известная обоим.
    fn foundry() -> (World, Ore) {
        let mut world = pair_of([Trait::Careful, Trait::Curious], [Trait::Careful, Trait::Curious]);
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        world.lamps[0].fuel = 40.0;
        let ore = Ore::all()[4];
        world.ores = Ores::only(ore, Fate::Soft);
        for s in &mut world.settlers {
            s.truths.retain(|t| !matches!(t.0, Truth::Casts | Truth::Rings | Truth::BellGuards));
            (s.carry, s.torch, s.goal, s.owes) = (None, 0, Goal::Idle, None);
        }
        world.relight();
        (world, ore)
    }

    fn bauble_goals(world: &World, i: usize) -> Vec<Goal> {
        let mut options = Vec::new();
        world.weigh_bauble(i, &mut options);
        options.into_iter().map(|o| o.0).collect()
    }

    #[test]
    fn a_frozen_spill_teaches_to_cast_and_a_pendant_goes_to_the_dear_one() {
        let (mut world, ore) = foundry();
        (world.settlers[0].ore, world.settlers[0].has_stone) = (Some(ore), true);
        assert!(!world.forge(0) && world.spill() == Some(ore), "растеклась и застыла у огня");
        assert!(bauble_goals(&world, 0).is_empty(), "не зная, не льют");
        let mut n = 0;
        while !world.settlers.iter().any(|s| s.holds(Truth::Casts)) {
            world.tick = (world.tick / 400 + 1) * 400;
            world.jingle();
            n += 1;
            assert!(n < 300);
        }
        world.settlers[0].realize(Truth::Casts, Source::Seen);
        assert_eq!(bauble_goals(&world, 0), [Goal::Cast(false)]);
        assert!(world.plan(&world.settlers[0], Goal::Cast(false)).is_some());
        // Первую оставляет себе. Пустая внутри звенит, и тогда это бубенец.
        while world.settlers[0].charm.is_none() {
            world.tick += 1;
            (world.yard.spill, world.settlers[0].casting) = (Some(ore), None);
            world.settlers[0].truths.retain(|t| t.0 != Truth::Rings);
            assert!(world.cast(0, false) && world.spill().is_none());
        }
        // Вторую дарит, если есть кому.
        world.settlers[0].casting = Some(crate::Casting { ore, bell: false });
        assert!(bauble_goals(&world, 0).is_empty(), "дарить пока некому");
        world.change_bond(0, 1, 60.0);
        let id = world.settlers[1].id;
        assert_eq!(bauble_goals(&world, 0), [Goal::Bestow(id)]);
        let bond = world.bond(0, 1);
        assert!(world.bestow(0, id) && world.bond(0, 1) > bond);
        assert_eq!(world.settlers[1].charm, Some(crate::Charm { ore, by: world.settlers[0].id }));
        assert!(world.settlers[0].casting.is_none() && !world.bestow(0, id));
    }

    #[test]
    fn nobody_walks_past_a_strange_shiny_stone() {
        let (mut world, ore) = foundry();
        let hex = world.settlers[0].pos.neighbors()[0];
        let tile = world.tiles.get_mut(&hex).unwrap();
        (tile.terrain, tile.vein) = (Terrain::Rock, Some(crate::Lode { ore, left: 3 }));
        world.shades.clear();
        (world.settlers[0].ore, world.settlers[0].has_stone) = (None, true);
        world.stumble(0);
        assert_eq!((world.settlers[0].ore, world.tiles[&hex].vein.unwrap().left), (Some(ore), 2));
        // Знакомую мягкую берёт только тот, кто умеет лить.
        world.assess(0, ore, true);
        assert!(world.settlers[0].ore.is_none());
        world.stumble(0);
        assert!(world.settlers[0].ore.is_none());
        world.settlers[0].realize(Truth::Casts, Source::Seen);
        world.stumble(0);
        assert_eq!(world.settlers[0].ore, Some(ore));
    }

    #[test]
    fn a_pendant_pleases_the_spirit_more_than_food() {
        let (mut world, ore) = foundry();
        world.settlers[0].realize(Truth::Casts, Source::Seen);
        world.settlers[0].owes = Some(crate::summons::Debt::Thanks);
        world.settlers[0].casting = Some(crate::Casting { ore, bell: false });
        let &[Goal::Dedicate(hex)] = bauble_goals(&world, 0).as_slice() else { panic!("не несёт духу") };
        assert!(world.dedicate(0, hex) && world.settlers[0].owes.is_none() && world.settlers[0].casting.is_none());
        let gift = world.offerings()[0];
        assert_eq!(gift.gift, crate::summons::Gift::Charm(ore));
        assert!(world.worth_of(gift.gift) > 1.2);
        assert!(world.accept(hex) && world.settlers[0].esteem.unwrap() > 0.0);
    }

    #[test]
    fn a_bell_at_the_edge_of_the_yard_betrays_a_shade_and_a_sleepwalker() {
        let (mut world, ore) = foundry();
        world.settlers[0].realize(Truth::Casts, Source::Seen);
        world.settlers[0].realize(Truth::Rings, Source::Seen);
        world.settlers[0].has_rope = true;
        world.settlers[0].casting = Some(crate::Casting { ore, bell: true });
        let &[Goal::Rig(hex)] = bauble_goals(&world, 0).as_slice() else { panic!("не вешает") };
        assert!(world.rig(0, hex) && world.built_on(hex) && !world.settlers[0].has_rope);
        world.settlers[0].pos = hex;
        world.shades.clear();
        world.jingle();
        assert_eq!(world.stats.rung, 0, "свои не задевают");
        // Тень у верёвки: звон, решимость пропала, и понятно, зачем он.
        world.tick += 1_000;
        let mut shade = Shade::new(900, hex);
        shade.nerve = 90.0;
        world.shades.push(shade);
        world.jingle();
        assert_eq!((world.stats.rung, world.shades[0].nerve), (1, 0.0));
        assert!(world.settlers[0].holds(Truth::BellGuards) && world.alarm() == Some(hex));
        world.jingle();
        assert_eq!(world.stats.rung, 1, "стоит и не шевелится — тихо");
        world.knock(0);
        assert!(world.alarm().is_none(), "отогнали");
        // Уходящего во сне звон рано или поздно приводит в себя.
        world.shades.clear();
        let mut n = 0;
        while world.stats.bell_saved == 0 {
            world.tick += 1_000;
            world.settlers[1].pos = Hex::ORIGIN;
            world.jingle();
            world.settlers[1].pos = hex;
            world.settlers[1].spell = Some((crate::vigil::Spell::Dream, Hex::new(30, 0)));
            world.jingle();
            n += 1;
            assert!(n < 60);
        }
        assert!(world.settlers[1].spell.is_none());
    }

    #[test]
    fn wood_smoulders_into_charcoal_under_the_ground() {
        let mut world = wise(1);
        world.settlers.truncate(1);
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        world.lamps[0].fuel = 40.0;
        world.yard.woodpile[Cut::Billet as usize] = [12, 0, 0, 0, 0, 0];
        for grade in 0..3 {
            world.store_cubes(&[Cube { matter: Matter::Turf, grade }; 2]);
        }
        let ore = Ore::all()[0];
        world.ores = Ores::only(ore, Fate::Metal { wear: 1.0 });
        let s = &mut world.settlers[0];
        (s.hunger, s.fatigue, s.carry, s.ore) = (10.0, 10.0, None, Some(ore));
        s.truths.retain(|t| t.0 != Truth::Char);
        s.truths.push((Truth::Burns(Fuel::Turf), Source::Seen));
        for &aspect in Craft::Charring.aspects() {
            world.settlers[0].retain(aspect, 0, Source::Seen, 0, true);
        }
        world.assess(0, ore, false);

        // Руде мало жара, и приходит мысль укрыть дрова землёй.
        let mut options = Vec::new();
        world.weigh_char(0, &mut options);
        let Some(&(Goal::Char(hex), _)) = options.first() else { panic!("{options:?}") };
        assert!(world.settlers[0].carry.is_none());
        let step = |w: &mut World| {
            let goal = Goal::Char(hex);
            let plan = w.plan(&w.settlers[0], goal).unwrap_or_else(|| panic!("{:?}", w.yard.mound));
            (w.settlers[0].goal, w.settlers[0].plan, w.settlers[0].work) = (goal, plan, 0);
            for _ in 0..600 {
                if w.settlers[0].plan.is_empty() || w.settlers[0].goal != goal {
                    break;
                }
                w.settlers[0].hunger = 10.0;
                w.act(0);
                w.tick += 1;
            }
        };
        step(&mut world);
        assert_eq!(world.smoke(), Smoke::Bare);
        assert!(world.blocked(hex));
        step(&mut world);
        assert_eq!(world.smoke(), Smoke::White);
        // Пока дымит, не раскапывают.
        let mut options = Vec::new();
        world.settlers[0].goal = Goal::Idle;
        world.weigh_char(0, &mut options);
        assert!(options.is_empty() && !world.unearth(0, hex));
        let (since, until) = world.yard.mound.as_ref().map(|m| (m.since, m.until)).unwrap();
        world.tick = (2 * until + since) / 3;
        assert_eq!(world.smoke(), Smoke::Blue);
        world.tick = until;
        assert_eq!(world.smoke(), Smoke::Gone);
        step(&mut world);
        let n = world.settlers[0].carried(Item::Char);
        assert!(n > 0 && world.yard.mound.is_none() && world.settlers[0].holds(Truth::Char));

        // С углём и печью металл наконец поддаётся, и план об этом знает.
        let kiln = world.nook(2..=3).unwrap();
        world.give_kiln(kiln);
        world.settlers[0].carry = None;
        *world.stock_mut(Item::Char) = n;
        world.settlers[0].has_stone = true;
        let plan = world.plan(&world.settlers[0], Goal::Forge).unwrap();
        let coal = plan.iter().position(|a| matches!(a, Action::Put(Item::Char, 1, _)));
        assert!(coal.is_some() && coal < plan.iter().position(|a| *a == Action::Forge), "{plan:?}");
    }

    #[test]
    fn craft_is_left_to_who_is_known_to_master_it() {
        let mut world = wise(1);
        world.settlers.truncate(3);
        for s in &mut world.settlers {
            (s.pos, s.spell, s.outburst) = (Hex::new(1, 0), None, None);
            s.knacks.clear();
            s.trusts.clear();
            s.asked.clear();
            s.plan.clear();
        }
        let craft = Craft::Charring;
        let teach = |s: &mut Settler| craft.aspects().iter().for_each(|&a| s.retain(a, 0, Source::Seen, 0, true));
        // Умелец есть, но о нём не знают, и знание само в голову не приходит.
        teach(&mut world.settlers[0]);
        assert!(world.makes(&world.settlers[1], craft) && world.should_ask(&world.settlers[1], craft));
        // На вопрос он отзывается, и слышат это все, кто рядом.
        assert!(!world.inquire(1, craft));
        assert_eq!(world.artisan(&world.settlers[1], craft), Some(world.settlers[0].id));
        assert!(!world.makes(&world.settlers[2], craft) && world.makes(&world.settlers[0], craft));
        // Умелец всё забыл и сам в этом признаётся: ждать его больше незачем.
        world.settlers[0].knacks.clear();
        assert!(world.inquire(1, craft) && world.makes(&world.settlers[2], craft));
        assert!(!world.should_ask(&world.settlers[1], craft), "дважды подряд не спрашивают");
        // Не умеет никто, зато обжёгшийся расскажет, чего не делать.
        world.settlers[2].retain(Aspect::Smoke, 1, Source::Seen, 0, true);
        assert!(world.inquire(1, craft));
        assert!(world.settlers[1].knacks.iter().any(|k| k.aspect == Aspect::Smoke && k.choice == 1));
        // Далёкий ответа не даст, и человек решает за себя сам.
        teach(&mut world.settlers[0]);
        world.settlers[0].pos = Hex::new(20, 0);
        world.settlers[2].pos = Hex::new(-20, 0);
        assert!(world.inquire(1, craft) && world.artisan(&world.settlers[1], craft).is_none());
        // Вернувшись, о себе расскажет в разговоре, а погибшего не ждут.
        let trust = world.artisan_for(&world.settlers[0], &world.settlers[1]).unwrap();
        world.recommend(1, trust);
        assert!(!world.makes(&world.settlers[1], craft));
        world.settlers.remove(0);
        assert!(world.makes(&world.settlers[0], craft));
    }

    #[test]
    fn a_plan_asks_before_an_unknown_craft() {
        let mut world = wise(1);
        for s in &mut world.settlers {
            s.knacks.retain(|k| !Craft::Binding.aspects().contains(&k.aspect));
            (s.asked, s.trusts) = (Vec::new(), Vec::new());
        }
        let s = &mut world.settlers[0];
        (s.has_stick, s.has_flake, s.has_rope, s.has_axe) = (true, true, true, false);
        let plan = world.plan(&world.settlers[0], Goal::Bind).unwrap();
        assert_eq!(plan.front(), Some(&Action::Inquire(Craft::Binding)));
        let id = world.settlers[1].id;
        for &a in Craft::Binding.aspects() {
            world.settlers[1].retain(a, 0, Source::Seen, 0, true);
        }
        world.settlers[0].rely(Craft::Binding, id, 0);
        assert!(world.plan(&world.settlers[0], Goal::Bind).is_none(), "есть кому");
    }

    /// Мир без похода за едой: в запасе только то, что положат.
    fn pantry() -> (World, Fruit) {
        let mut world = wise(1);
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        let edible = |k: &Kind| world.savour(Food::raw(*k)).edible;
        let kind = Kind::all().find(|k| edible(k) && world.esteem(&world.settlers[0], Food::raw(*k)) > 0.0).unwrap();
        (world, Fruit { kind, size: Size::Plain, state: State::Fresh })
    }

    #[test]
    fn food_wilts_then_rots_but_dried_food_keeps() {
        let (mut world, fruit) = pantry();
        let of = |state| Item::Fruit(Fruit { state, ..fruit });
        *world.stock_mut(of(State::Fresh)) = 300;
        *world.stock_mut(of(State::Dried)) = 40;
        let life = world.keeps(of(State::Fresh)).unwrap();
        let wait = |world: &mut World, ticks: u64| {
            for _ in 0..ticks {
                world.tick += 1;
                world.spoil();
            }
        };
        wait(&mut world, life as u64);
        let left = world.stock(of(State::Fresh));
        // Без гнили осталась бы треть, но сгнившее подгоняет остальных.
        assert!((45..110).contains(&left), "за свой срок осталось {left}");
        assert!(world.stock(of(State::Wilted)) > 0 && world.stock(of(State::Rotten)) > 0);
        assert!(world.settlers.iter().any(|s| s.holds(Truth::Rots)));
        wait(&mut world, 12 * life as u64);
        // Какой большой ни собери запас, вечным будет только сушёное.
        assert_eq!(world.stock(of(State::Fresh)) + world.stock(of(State::Wilted)), 0);
        assert_eq!(world.stock(of(State::Dried)), 40);
    }

    #[test]
    fn a_pit_a_lid_and_smoke_each_keep_food_longer() {
        #[derive(Clone, Copy, PartialEq)]
        enum Way {
            None,
            Pit,
            Lid,
            Smoke,
        }
        // Сколько свежего и сколько похлёбки останется за один и тот же срок.
        let left = |way: Way| {
            let (mut world, fruit) = pantry();
            let (fresh, stew) = (Item::Fruit(fruit), Item::Stew(fruit.kind));
            world.settlers.clear();
            *world.stock_mut(fresh) = 200;
            *world.stock_mut(stew) = 200;
            if way == Way::Pit {
                world.give_pit(Hex::new(3, 0));
                world.keep(fresh, 200);
            }
            world.yard.lidded = way == Way::Lid;
            let life = world.keeps(fresh).unwrap() as u64;
            for _ in 0..life / 2 {
                world.tick += 1;
                world.lamps[0].fuel = 25.0;
                if way == Way::Smoke && !world.smoky() {
                    world.smother();
                }
                world.spoil();
                assert!(world.kept(fresh) <= world.stock(fresh));
            }
            (world.stock(fresh), world.stock(stew))
        };
        let bare = left(Way::None);
        let (pit, lid, smoke) = (left(Way::Pit), left(Way::Lid), left(Way::Smoke));
        assert!(pit.0 > bare.0 + 20 && smoke.0 > bare.0 + 10, "{bare:?} {pit:?} {smoke:?}");
        assert!(lid.1 > bare.1 + 20 && lid.0 == bare.0, "{bare:?} {lid:?}");
    }

    #[test]
    fn rot_does_not_stay_in_the_pit() {
        let (mut world, fruit) = pantry();
        let of = |state| Item::Fruit(Fruit { state, ..fruit });
        *world.stock_mut(of(State::Fresh)) = 20;
        world.give_pit(Hex::new(3, 0));
        world.keep(of(State::Fresh), 20);
        let (mut wilted, mut n) = (0, 0);
        while world.stock(of(State::Rotten)) == 0 {
            world.tick += 1;
            world.spoil();
            wilted = wilted.max(world.kept(of(State::Wilted)));
            n += 1;
            assert!(n < 400_000);
        }
        assert!(wilted > 0, "вянут и в яме");
        assert_eq!(world.kept(of(State::Rotten)), 0);
    }

    #[test]
    fn whoever_felt_cold_clay_digs_a_pit_and_eats_from_it() {
        let (mut world, fruit) = pantry();
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        world.settlers.truncate(1);
        let fresh = Item::Fruit(fruit);
        *world.stock_mut(fresh) = 40;
        let goals = |world: &World| {
            let mut options = Vec::new();
            world.weigh_larder(0, &mut options);
            options.into_iter().map(|o| o.0).collect::<Vec<_>>()
        };
        world.settlers[0].carry = None;
        world.settlers[0].goal = Goal::Idle;
        world.settlers[0].truths.retain(|t| t.0 != Truth::ClayCool);
        assert!(!goals(&world).iter().any(|g| matches!(g, Goal::Sink(_))), "не зная, не роют");
        world.settlers[0].realize(Truth::ClayCool, Source::Seen);
        let site = goals(&world).into_iter().find_map(|g| if let Goal::Sink(h) = g { Some(h) } else { None }).unwrap();
        world.tiles.get_mut(&site).unwrap().soils = vec![
            crate::soil::Cube { matter: Matter::Clay, grade: 1 },
            crate::soil::Cube { matter: Matter::Clay, grade: 0 },
        ];
        world.tiles.get_mut(&site).unwrap().surface();
        let clay = world.stock(Item::Cube(Matter::Clay));
        assert!(world.sink(0, site) && !world.sink(0, site), "второй ямы не роют");
        assert_eq!(world.stock(Item::Cube(Matter::Clay)), clay + 3, "глина идёт в дело");
        assert!(world.built_on(site) && !world.vacant(site));
        // Плоды носят в яму, а когда у костра кончатся, достают оттуда.
        let plan = world.plan(&world.settlers[0], Goal::Stow(site)).unwrap();
        assert!(matches!(plan.back(), Some(Action::Put(_, _, crate::plan::Into::Pit(h))) if *h == site), "{plan:?}");
        assert!(matches!(world.fetch(fresh, 1), Action::Take(..)));
        world.keep(fresh, 40);
        assert_eq!((world.loose(fresh), world.fetch(fresh, 2)), (0, Action::Draw(fresh, 2, site)));
        world.settlers[0].goal = Goal::Eat;
        world.settlers[0].hunger = 80.0;
        world.settlers[0].plan = world.plan(&world.settlers[0], Goal::Eat).unwrap();
        world.settlers[0].work = 0;
        until(&mut world, 600, "еда из ямы", |w| w.kept(fresh) < 40);
    }

    #[test]
    fn soured_stew_suggests_a_lid_and_smoke_drives_flies_away() {
        let (mut world, fruit) = pantry();
        for s in &mut world.settlers {
            s.pos = Hex::new(1, 0);
            s.truths.retain(|t| !matches!(t.0, Truth::LidKeeps | Truth::SmokeKeeps));
        }
        let mut n = 0;
        while !world.settlers[0].holds(Truth::LidKeeps) {
            world.tick += 50;
            world.stew_turned();
            n += 1;
            assert!(n < 100);
        }
        *world.stock_mut(crate::larder::BARK) = 0;
        assert!(world.wants_lid(&world.settlers[0]));
        *world.stock_mut(Item::Fruit(fruit)) = 30;
        world.lamps[0].fuel = 25.0;
        world.tick = 400;
        world.watch_smoke();
        assert!(!world.settlers.iter().any(|s| s.holds(Truth::SmokeKeeps)), "дыма нет — и видеть нечего");
        let mut n = 0;
        while !world.settlers.iter().any(|s| s.holds(Truth::SmokeKeeps)) {
            if !world.smoky() {
                world.smother();
            }
            world.tick += 400;
            world.watch_smoke();
            n += 1;
            assert!(n < 400);
        }
        assert!(world.wants_smoke_turf() || world.smoky());
    }

    #[test]
    fn looks_tell_how_filling_a_fruit_is() {
        let eat = |state| {
            let (mut w, fruit) = pantry();
            (w.settlers[0].hunger, w.settlers[0].thirst, w.settlers[0].health) = (90.0, 30.0, 100.0);
            w.ingest(0, Item::Fruit(Fruit { state, ..fruit }));
            (90.0 - w.settlers[0].hunger, w.settlers[0].thirst, w.settlers[0].rot_dose)
        };
        let (fresh, wilted, dried, rotten) =
            (eat(State::Fresh), eat(State::Wilted), eat(State::Dried), eat(State::Rotten));
        assert!(fresh.0 > wilted.0 && wilted.0 > dried.0 && dried.0 > rotten.0 && rotten.0 > 0.0);
        assert!(dried.1 > fresh.1, "от сушёного хочется пить");
        assert!(rotten.2 > 0.0 && fresh.2 == 0.0, "от гнилого копится боль в животе");
        // Гнилое едят только с большого голода.
        let (mut w, fruit) = pantry();
        let rot = Item::Fruit(Fruit { state: State::Rotten, ..fruit });
        w.settlers[0].hunger = 60.0;
        assert!(!w.would_eat(&w.settlers[0], rot));
    }

    #[test]
    fn slices_dry_by_the_fire_once_the_secrets_are_known() {
        let (mut world, fruit) = pantry();
        world.settlers.truncate(1);
        world.sea = Sea { tide: Tide::Calm, until: 100_000, level: 0.0, strength: 1.0, count: 1 };
        world.lamps[0].fuel = 25.0;
        let fresh = Item::Fruit(fruit);
        *world.stock_mut(fresh) = 10;
        world.ingest(0, fresh);
        // Плод в огне сморщился, а лежалый сгнил: отсюда и мысль.
        for truth in [Truth::Burns(Fuel::Fruit), Truth::Rots] {
            world.settlers[0].truths.push((truth, Source::Seen));
        }
        let mut options = Vec::new();
        world.weigh_spoil(0, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Dry), "{options:?}");
        let mut tries = 0;
        while world.stats.dried == 0 {
            tries += 1;
            assert!(tries <= 5, "отвергнутое не повторяют");
            world.settlers[0].carry = Some((fresh, 2));
            assert!(world.hang(0, fruit, 2));
            world.settlers[0].carry = None;
            let slot = world.yard.racks[0].slot;
            assert!(!world.take_down(0, slot), "сырое не снимают");
            for _ in 0..2_000 {
                world.tick += 1;
                world.lamps[0].fuel = 25.0;
                world.spoil();
            }
            world.take_down(0, slot);
            assert!(world.yard.racks.is_empty());
        }
        assert_eq!(world.settlers[0].carried(Item::Fruit(Fruit { state: State::Dried, ..fruit })), 2);
        assert!(world.settlers[0].holds(Truth::Dries) && world.settlers[0].master_of(Craft::Drying));
    }

    #[test]
    fn rot_goes_into_the_soil_and_darkens_it() {
        let (mut world, fruit) = pantry();
        let rot = Item::Fruit(Fruit { state: State::Rotten, ..fruit });
        *world.stock_mut(rot) = 5;
        world.settlers[0].carry = None;
        let mut options = Vec::new();
        world.weigh_spoil(0, &mut options);
        let hex = options.iter().find_map(|o| if let Goal::Dump(h) = o.0 { Some(h) } else { None }).unwrap();
        let plan = world.plan(&world.settlers[0], Goal::Dump(hex)).unwrap();
        assert!(
            matches!(plan.back(), Some(Action::Put(item, _, crate::plan::Into::Soil(h))) if *item == rot && *h == hex)
        );
        let grade = world.tiles[&hex].top().unwrap().grade;
        assert!(world.heap_up(0, hex, rot, 2));
        assert_eq!((world.heaps()[0].n, world.tiles[&hex].top().unwrap().grade), (2, grade), "сперва лежит кучей");
        world.settlers[0].pos = hex;
        for _ in 0..8_000 {
            world.tick += 1;
            world.tend_rooters();
        }
        assert!(world.heaps().is_empty());
        assert_eq!(world.tiles[&hex].top().unwrap().grade, grade + 1);
        assert!(world.settlers[0].holds(Truth::Compost));
    }

    /// Мир, где этот вид сладкий, а соседний горький.
    fn brewery() -> (World, Kind, Kind) {
        let (mut world, _) = pantry();
        let (sweet, bitter) = (Kind::all().next().unwrap(), Kind::all().nth(1).unwrap());
        for (kind, taste) in [(sweet, 0.9), (bitter, -0.9)] {
            world.laws[kind.index()].sweeten(taste);
        }
        (world, sweet, bitter)
    }

    #[test]
    fn only_sweet_stew_foams_and_the_strength_is_in_the_kind() {
        let (mut world, sweet, bitter) = brewery();
        assert!(world.strength(sweet).unwrap() > 0.9 && world.strength(bitter).is_none());
        for kind in [sweet, bitter] {
            *world.stock_mut(Item::Stew(kind)) = 4;
        }
        for _ in 0..100_000 {
            world.tick += 1;
            world.spoil();
            if world.stock(Item::Stew(sweet)) + world.stock(Item::Stew(bitter)) == 0 {
                break;
            }
        }
        assert_eq!((world.stats.foamed, world.stats.soured), (4, 4));
        assert_eq!(world.stock(Item::Brew(bitter)), 0);
    }

    #[test]
    fn a_cup_cheers_and_too_many_hurt_in_the_morning() {
        let (mut world, sweet, _) = brewery();
        *world.stock_mut(Item::Brew(sweet)) = 5;
        assert!(world.quaff(0, sweet) && world.settlers[0].holds(Truth::Foams) && world.settlers[0].merry());
        let sober = |world: &mut World| {
            for _ in 0..8_000 {
                world.tick += 1;
                world.ferment();
            }
            assert_eq!(world.settlers[0].tipsy, 0.0);
            world.settlers[0].moodlets.iter().any(|m| m.label == "похмелье")
        };
        assert!(!sober(&mut world), "с одной кружки голова не болит");
        assert!(world.quaff(0, sweet) && world.quaff(0, sweet));
        // Навеселе в темноту не тянет, но умирать от жажды у костра никто не станет.
        let far = Goal::Explore(crate::Quest::Wood, Hex::new(30, 0));
        let s = &world.settlers[0];
        assert!(world.too_merry(s, far, 0.5) && !world.too_merry(s, far, 2.0) && !world.too_merry(s, Goal::Eat, 0.5));
        assert!(sober(&mut world));
    }

    #[test]
    fn the_drunk_reel_botch_and_drop_where_they_stand() {
        let (mut world, _, _) = brewery();
        world.settlers.truncate(1);
        world.lamps[0].fuel = 40.0;
        let s = &mut world.settlers[0];
        (s.tipsy, s.fatigue, s.hunger, s.carry) = (60.0, 10.0, 10.0, None);
        assert!(s.drunk());
        // Чем больше выпил, тем больше шатает.
        let reel = |world: &mut World, tipsy: f32| {
            world.settlers[0].tipsy = tipsy;
            let mut slips = 0;
            for _ in 0..400 {
                world.tick += 1;
                slips += world.reel_aside(0) as u32;
                assert!(world.is_safe(world.settlers[0].pos), "во тьму ноги не несут");
            }
            slips
        };
        let (tipsy, sodden) = (reel(&mut world, 50.0), reel(&mut world, 95.0));
        assert!(tipsy > 40 && sodden > tipsy + 60, "{tipsy} {sodden}");
        world.settlers[0].tipsy = 60.0;
        // И мастер с пьяных глаз ошибается.
        for aspect in Craft::Brewing.aspects() {
            world.settlers[0].retain(*aspect, 0, Source::Seen, 1, true);
        }
        let botched = |world: &mut World| {
            (0..100)
                .filter(|_| {
                    world.tick += 1;
                    world.hunch_at(0, Aspect::Leaven) != 0
                })
                .count()
        };
        assert!((20..60).contains(&botched(&mut world)));
        world.settlers[0].tipsy = 20.0;
        assert_eq!(botched(&mut world), 0);
        // А вусмерть пьяный валится с ног.
        (world.settlers[0].tipsy, world.settlers[0].fatigue) = (95.0, 60.0);
        for _ in 0..40 {
            world.tick += 1;
            world.carouse();
        }
        assert!(world.settlers[0].goal == Goal::Sleep && world.stats.floored == 1);
    }

    #[test]
    fn a_drum_needs_a_second_pot_and_two_secrets() {
        let mut world = wise(1);
        world.settlers.truncate(1);
        world.give_crock();
        world.give_spare();
        world.lamps[0].fuel = 25.0;
        *world.stock_mut(Item::Pelt) = 9;
        *world.stock_mut(Item::Fiber) = 60;
        let s = &mut world.settlers[0];
        (s.pos, s.carry, s.has_rope, s.hunger) = (Hex::new(1, 0), None, false, 10.0);
        s.truths.retain(|t| t.0 != Truth::Drum);
        s.realize(Truth::Beat, Source::Seen);
        s.knacks.clear();
        let wants = |world: &World| {
            let mut options = Vec::new();
            world.weigh_drum(0, &mut options);
            options.iter().any(|o| o.0 == Goal::Stretch)
        };
        world.settlers[0].idea_at = 0;
        assert!(!wants(&world), "кто не стучал по горшку, тому и мысль не придёт");
        world.settlers[0].tapped = true;
        assert!(wants(&world));
        let plan = world.plan(&world.settlers[0], Goal::Stretch).unwrap();
        assert!(plan.contains(&Action::Twist) && plan.back() == Some(&Action::Stretch), "{plan:?}");
        for tries in 0.. {
            assert!(tries < 5, "отвергнутое не повторяют");
            let s = &mut world.settlers[0];
            (s.has_rope, s.carry) = (true, Some((Item::Pelt, 1)));
            world.tick += 7;
            if world.stretch(0) {
                break;
            }
            assert!(world.second_crock().is_some() && !world.settlers[0].has_rope);
        }
        assert!(world.drum().is_some() && world.second_crock().is_none() && world.crock().is_some());
        assert!(world.settlers[0].holds(Truth::Drum) && world.settlers[0].carry.is_none());
        assert_eq!(world.surface(&world.settlers[0]), crate::rhythm::Surface::Drum);
        // Кожа не вечна, а горшок остаётся.
        let mut played = 0;
        while world.drum().is_some() {
            world.wear_drum();
            played += 1;
        }
        assert!((14..=28).contains(&played) && world.second_crock().is_some());
    }

    #[test]
    fn spirits_rise_and_fall_and_people_learn_what_helps() {
        let world = wise(3);
        // Хандра приходит волнами, и у переменчивых она глубже.
        let mut people: Vec<_> = world.settlers.iter().collect();
        people.sort_by(|a, b| a.temper().total_cmp(&b.temper()));
        let dark = |s: &Settler| (0..40_000u64).step_by(100).filter(|&t| s.gloom(t) > 0.15).count();
        let (steady, moody) = (people[0], people[people.len() - 1]);
        assert!(dark(moody) > dark(steady) && dark(moody) > 20 && dark(moody) < 300, "{}", dark(moody));

        let mut world = wise(3);
        world.settlers.truncate(1);
        let s = &mut world.settlers[0];
        let best =
            crate::spirit::Solace::ALL.into_iter().max_by(|a, b| s.efficacy(*a).total_cmp(&s.efficacy(*b))).unwrap();
        // Кто ещё не пробовал, тот ничего о себе не знает.
        assert!(s.solace_known().next().is_none());
        let goal = match best {
            crate::spirit::Solace::Music => Goal::Drum,
            crate::spirit::Solace::Drink => Goal::Quaff,
            crate::spirit::Solace::Company => Goal::Gathering,
            crate::spirit::Solace::Solitude | crate::spirit::Solace::Work => Goal::Alone,
        };
        (s.goal, s.work, s.strain) = (goal, 1, 80.0);
        for _ in 0..400 {
            world.tick += 1;
            world.weather(0);
        }
        let s = &world.settlers[0];
        assert!(
            s.strain < 80.0 && s.solace_known().any(|k| k.1 == s.efficacy(crate::spirit::Solace::of(goal, s).unwrap()))
        );
        // Узнав, что помогает, в следующий раз за это и берутся.
        let s = &mut world.settlers[0];
        s.strain = 90.0;
        let k = crate::spirit::Solace::of(goal, s).unwrap();
        let mut options = vec![(goal, 0.2)];
        world.seek_solace(&world.settlers[0], &mut options);
        assert_eq!(options[0].1 > 0.2, world.settlers[0].efficacy(k) > 0.6);
    }

    #[test]
    fn a_second_drummer_joins_in_time_and_stops_with_the_lead() {
        use crate::rhythm::Surface;
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        let lead = world.settlers[0].id;
        (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Drum, [Action::Drum(Surface::Stone)].into());
        let mut lw = 0;
        for _ in 0..27 {
            world.perform(0, Action::Drum(Surface::Stone), &mut lw);
            world.settlers[0].work = lw;
        }
        (world.settlers[1].goal, world.settlers[1].plan) = (Goal::Join(lead), [Action::Drum(Surface::Stone)].into());
        let mut fw = 0;
        world.perform(1, Action::Drum(Surface::Stone), &mut fw);
        world.settlers[1].work = fw;
        assert_eq!(fw, lw, "вступает с той же доли");
        // Ведущий закончил, и второй умолкает.
        world.settlers[0].goal = Goal::Idle;
        assert!(matches!(world.perform(1, Action::Drum(Surface::Stone), &mut fw), crate::act::Progress::Done));
        assert_eq!(world.stats.duets, 1);
    }

    /// Ровная земля, а поперёк неё вода шириной в столько гексов.
    fn river(width: i32) -> World {
        let mut world = still_world();
        let sample = world.tiles[&Hex::ORIGIN].clone();
        for (q, r) in (-14..=14).flat_map(|q| (-14..=14).map(move |r| (q, r))) {
            let mut tile = sample.clone();
            tile.terrain = if (4..4 + width).contains(&q) { Terrain::Water } else { Terrain::Grass };
            world.tiles.insert(Hex::new(q, r), tile);
            world.safe.insert(Hex::new(q, r));
        }
        world.settlers.truncate(1);
        if world.settlers.is_empty() {
            world.spawn(Hex::new(3, 0));
        }
        (world.settlers[0].pos, world.settlers[0].carry) = (Hex::new(3, 0), None);
        world
    }

    #[test]
    fn a_bridge_is_laid_over_a_worn_ford_and_crossed_dry() {
        use crate::bridge::{Bridge, Deck};
        use crate::moat::Moat;
        let mut world = river(1);
        let ford = Hex::new(4, 0);
        world.yard.woodpile[Cut::Plank as usize][0] = 4;
        world.settlers[0].realize(Truth::Yields(Tool::Adze, Thing::Billet), Source::Seen);
        // Пока бродили мало, о мосте не думают.
        world.tiles.get_mut(&ford).unwrap().crossings = 2;
        run(&mut world, 300);
        assert_eq!(world.bridge(ford), None);
        world.tiles.get_mut(&ford).unwrap().crossings = 6;
        until(&mut world, 4_000, "мост", |w| w.bridge(ford).is_some());
        // Доски легли поперёк реки, с берега на берег.
        assert_eq!(world.bridge(ford), Some(Bridge { axis: 0, deck: Deck::Plank, lift: None }));
        assert!(world.is_dry(ford) && !world.is_ford(ford) && world.built_on(ford));
        assert_eq!(world.depth(ford), Some(2), "вода под мостом никуда не делась");
        world.moat = Moat::Holds;
        assert!(!world.bars_shades(ford), "по доскам пройдёт и тень");
        // Теперь реку переходят посуху и вдвое быстрее.
        let to = Hex::new(5, 0);
        world.settlers[0].wet = 0.0;
        assert_eq!(world.reachable(Hex::new(3, 0), false).get(&to), Some(&2));
        assert!(world.find_path(&world.settlers[0], to, 0, false).is_some_and(|p| p.contains(&ford)));
    }

    #[test]
    fn bamboo_is_lashed_across_first_and_planked_over_later() {
        use crate::bridge::{Bridge, Deck};
        let mut world = river(1);
        let ford = Hex::new(4, 0);
        world.settlers[0].realize(Truth::Yields(Tool::Hand, Thing::Cane), Source::Seen);
        world.settlers[0].realize(Truth::Yields(Tool::Hand, Thing::Fiber), Source::Seen);
        // Хватит и на мост, и на кровать: кровать нужнее, и её свяжут первой.
        *world.stock_mut(Item::Cane) = 24;
        *world.stock_mut(Item::Fiber) = 30;
        world.tiles.get_mut(&ford).unwrap().crossings = 6;
        until(&mut world, 6_000, "бамбуковый мост", |w| w.bridge(ford).is_some());
        assert_eq!(world.bridge(ford), Some(Bridge { axis: 0, deck: Deck::Cane, lift: None }));
        assert!(world.is_dry(ford));
        // Научились тесать доски — перекладывают, но мост остаётся тем же и лежит так же.
        world.settlers[0].realize(Truth::Yields(Tool::Adze, Thing::Billet), Source::Seen);
        // Досок хватит и на мебель: её перебирают первой.
        world.yard.woodpile[Cut::Plank as usize][0] = 40;
        until(&mut world, 8_000, "мост из досок", |w| w.bridge(ford).is_some_and(|b| b.deck == Deck::Plank));
        assert_eq!(world.bridge(ford), Some(Bridge { axis: 0, deck: Deck::Plank, lift: None }));
        assert_eq!(world.stats.bridges, 1);
    }

    #[test]
    fn a_bridge_over_the_moat_is_raised_when_a_shade_comes() {
        use crate::moat::Moat;
        use crate::omen::Rite;
        let mut world = river(1);
        world.moat = Moat::Holds;
        // Река пересекает кольцо рва: этот гекс и есть ров.
        let ford = Hex::new(4, 2);
        assert_eq!(ford.distance(Hex::ORIGIN), crate::moat::MOAT);
        world.settlers[0].realize(Truth::Yields(Tool::Hand, Thing::Cane), Source::Seen);
        world.settlers[0].realize(Truth::Yields(Tool::Hand, Thing::Fiber), Source::Seen);
        let o = world.settlers[0].omen_mut(Rite::WaterHolds);
        (o.proven, o.faith) = (true, 1.0);
        *world.stock_mut(Item::Cane) = 24;
        *world.stock_mut(Item::Fiber) = 30;
        world.tiles.get_mut(&ford).unwrap().crossings = 6;
        until(&mut world, 6_000, "подъёмный мост", |w| w.bridge(ford).is_some());
        assert!(world.bridge(ford).unwrap().lift.is_some(), "через ров мост подъёмный");
        world.settlers[0].plan.clear();
        (world.settlers[0].pos, world.settlers[0].goal) = (Hex::new(3, 2), Goal::Idle);
        // Ни тени, ни прилива — мост опущен, по нему ходят посуху.
        world.shades.clear();
        world.sea.tide = crate::tide::Tide::Calm;
        world.haul();
        assert!(world.bridge(ford).unwrap().down() && world.is_dry(ford) && !world.bars_shades(ford));
        // Тень подошла: кто рядом и верит в ров, поднимает мост, и тени через него не пройти.
        let hauls = world.stats.hauls;
        // Тень бродит поодаль — мост не трогают. Подошла — поднимают.
        world.shades.push(Shade::new(99, Hex::new(9, 2)));
        world.haul();
        assert!(world.bridge(ford).unwrap().down());
        world.shades[0].pos = Hex::new(7, 2);
        world.haul();
        assert_eq!(world.bridge(ford).unwrap().lift, Some(true));
        assert!(!world.is_dry(ford) && world.bars_shades(ford) && world.stats.hauls == hauls + 1);
        // Отошла на шаг — ещё держат. Ушла дальше — опускают.
        world.shades[0].pos = Hex::new(9, 2);
        world.haul();
        assert!(!world.bridge(ford).unwrap().down());
        world.shades[0].pos = Hex::new(11, 2);
        world.haul();
        assert!(world.bridge(ford).unwrap().down());
    }

    #[test]
    fn before_sleep_the_drawbridge_is_raised_and_stays_up_while_anyone_sleeps() {
        use crate::bridge::{Bridge, Deck};
        use crate::moat::Moat;
        use crate::omen::Rite;
        let mut world = river(1);
        world.moat = Moat::Holds;
        let ford = Hex::new(4, 2);
        let axis = world.span_axis(ford, Deck::Cane).unwrap();
        world.tiles.get_mut(&ford).unwrap().bridge = Some(Bridge { axis, deck: Deck::Cane, lift: Some(false) });
        world.lifts.push(ford);
        let o = world.settlers[0].omen_mut(Rite::WaterHolds);
        (o.proven, o.faith) = (true, 1.0);
        // Скоро спать: прежде чем лечь, верящий в ров идёт к мосту.
        world.settlers[0].fatigue = crate::sleep::SLEEPY - 2.0;
        world.sea.tide = crate::tide::Tide::Calm;
        world.shades.clear();
        until(&mut world, 3_000, "мост на ночь", |w| !w.bridge(ford).unwrap().down());
        assert!(world.log.iter().any(|l| l.1.ends_with("мост поднят на ночь")), "{:?}", world.log);
        until(&mut world, 3_000, "сон", |w| w.settlers[0].asleep());
        // Ни тени, ни прилива, но человек спит — мост остаётся поднятым.
        for _ in 0..200 {
            world.shades.clear();
            world.tick();
        }
        assert!(world.settlers[0].asleep() && !world.bridge(ford).unwrap().down());
        // Выспался — и, проходя мимо, опускает.
        (world.settlers[0].plan, world.settlers[0].goal, world.settlers[0].fatigue) =
            (Default::default(), Goal::Idle, 0.0);
        world.settlers[0].pos = Hex::new(3, 2);
        (world.sea.tide, world.shades) = (crate::tide::Tide::Calm, Vec::new());
        world.haul();
        assert!(world.bridge(ford).unwrap().down());
    }

    #[test]
    fn wading_soaks_what_goes_under_and_wet_clothes_warm_less() {
        use crate::settler::{Garment, Wear};
        let mut world = river(1);
        let g = |kind| Garment { kind, dye: 0, state: 1.0, memory: None, wet: 0.0, paint: None };
        world.settlers[0].garments = vec![g(Wear::Boots), g(Wear::Shirt), g(Wear::Cloak), g(Wear::Hat)];
        let dry = world.warmth(&world.settlers[0]);
        world.settlers[0].pos = Hex::new(4, 0);
        let depth = world.depth(Hex::new(4, 0)).unwrap();
        world.soak_through(0, 3);
        let wet = |w: &World, k| w.settlers[0].wears(k).unwrap().wet;
        assert_eq!([Wear::Boots, Wear::Shirt, Wear::Cloak, Wear::Hat].map(|k| wet(&world, k)), [1.0, 1.0, 0.0, 0.0]);
        assert!(world.warmth(&world.settlers[0]) < dry && depth >= 1);
        // Мех, намокнув, держит тепло лучше травы.
        assert!(world.soak(Wear::Cloak) < world.soak(Wear::Shirt));
        // Мокрое холодит и у огня: остывает медленнее, чем сухой.
        let mut cold = river(1);
        cold.settlers[0].garments =
            world.settlers[0].garments.iter().map(|g| Garment { wet: 0.0, ..g.clone() }).collect();
        for w in [&mut world, &mut cold] {
            w.settlers[0].pos = Hex::new(1, 0);
            w.settlers[0].chill = 50.0;
        }
        for _ in 0..50 {
            world.live(0);
            cold.live(0);
        }
        assert!(world.settlers[0].chill > cold.settlers[0].chill);
        assert!(wet(&world, Wear::Shirt) < 1.0, "у огня сохнет");
    }

    #[test]
    fn who_knows_crosses_barefoot_and_keeps_the_boots_dry() {
        use crate::settler::{Garment, Wear};
        let mut world = river(1);
        world.settlers[0].garments =
            vec![Garment { kind: Wear::Boots, dye: 0, state: 1.0, memory: None, wet: 0.0, paint: None }];
        world.settlers[0].realize(Truth::Barefoot, Source::Seen);
        world.soak_through(0, 2);
        assert_eq!(world.settlers[0].wears(Wear::Boots).unwrap().wet, 0.0);
        assert_eq!(world.stats.barefoot, 1);
        // С ношей лапти в руку не взять.
        world.settlers[0].carry = Some((Item::Fiber, 1));
        world.soak_through(0, 2);
        assert_eq!(world.settlers[0].wears(Wear::Boots).unwrap().wet, 1.0);
    }

    #[test]
    fn shivering_in_wet_teaches_and_the_wet_shirt_is_hung_by_the_fire() {
        use crate::settler::{Garment, Wear};
        let mut world = river(1);
        world.settlers[0].garments =
            vec![Garment { kind: Wear::Shirt, dye: 0, state: 1.0, memory: None, wet: 1.0, paint: None }];
        (world.settlers[0].chill, world.settlers[0].pos) = (40.0, Hex::new(1, 0));
        world.shiver(0);
        assert!(world.settlers[0].holds(Truth::WetChills));
        until(&mut world, 2_000, "рубаха на палке", |w| !w.airing().is_empty());
        assert!(world.settlers[0].wears(Wear::Shirt).is_none() && world.stats.aired == 1);
        // Высохла — хозяин надевает её снова.
        until(&mut world, 3_000, "сухая рубаха", |w| w.settlers[0].wears(Wear::Shirt).is_some());
        assert!(world.airing().is_empty() && world.settlers[0].wears(Wear::Shirt).unwrap().wet == 0.0);
    }

    #[test]
    fn sitting_wet_in_the_cold_risks_a_cough_and_drying_takes_the_risk_away() {
        use crate::settler::{Garment, Wear};
        let mut world = river(1);
        let g = |kind| Garment { kind, dye: 0, state: 1.0, memory: None, wet: 1.0, paint: None };
        world.settlers[0].garments = vec![g(Wear::Shirt), g(Wear::Boots)];
        world.settlers[0].pos = Hex::new(10, 0);
        // В мокром на холоде копится быстрее, чем в сухом.
        world.settlers[0].chill = 80.0;
        world.soak_up_cold();
        let wet = world.settlers[0].chill_dose;
        for g in &mut world.settlers[0].garments {
            g.wet = 0.0;
        }
        world.soak_up_cold();
        assert!(wet > 2.0 * (world.settlers[0].chill_dose - wet));
        // Высушился и согрелся — накопленное уходит.
        world.settlers[0].chill_dose = 300.0;
        world.settlers[0].chill = 10.0;
        for _ in 0..100 {
            world.soak_up_cold();
        }
        assert!(world.settlers[0].chill_dose < 300.0 - 40.0);
        // Долго в мокром на холоде — рано или поздно закашляет.
        world.settlers[0].chill_dose = 0.0;
        for k in 1..=20_000 {
            world.tick = k;
            world.settlers[0].chill = 80.0;
            for g in &mut world.settlers[0].garments {
                g.wet = 1.0;
            }
            world.soak_up_cold();
            if world.settlers[0].cold > 0.0 {
                break;
            }
        }
        assert!(world.settlers[0].cold > 0.0 && world.stats.colds == 1, "в мокром на холоде простывают");
        // В холоде хуже.
        let start = world.settlers[0].cold;
        for _ in 0..100 {
            world.settlers[0].chill = 100.0;
            world.ail(0);
        }
        assert!(world.settlers[0].cold > start);
        // Больной устаёт быстрее.
        let fatigue = world.settlers[0].fatigue;
        world.settlers[0].chill = 0.0;
        world.settlers[0].pos = Hex::new(1, 0);
        world.live(0);
        let sick = world.settlers[0].fatigue - fatigue;
        assert!(sick > world.settlers[0].tiring() * 1.2, "{sick}");
        // В тепле проходит.
        for _ in 0..20_000 {
            world.settlers[0].chill = 0.0;
            world.ail(0);
            world.tick += 1;
            if world.settlers[0].cold == 0.0 {
                break;
            }
        }
        assert_eq!(world.settlers[0].cold, 0.0);
    }

    #[test]
    fn a_cough_stays_with_its_owner_and_rest_is_learned_from_recovery() {
        let mut world = river(1);
        world.spawn(Hex::new(2, 0));
        (world.settlers[0].pos, world.settlers[1].pos) = (Hex::new(1, 0), Hex::new(2, 0));
        world.settlers[0].cold = 80.0;
        for k in 1..=20_000 {
            world.tick = k;
            world.settlers[0].cold = 80.0;
            world.soak_up_cold();
        }
        assert_eq!(world.settlers[1].cold, 0.0, "сухой и в тепле рядом с кашляющим не заболеет");
        // Переболев в тепле, понимают, что простуда проходит в покое.
        for episode in 0..20 {
            for s in &mut world.settlers {
                (s.cold, s.chill) = (20.0, 0.0);
            }
            for _ in 0..10_000 {
                world.ail(0);
                world.ail(1);
                world.tick += 1;
                if world.settlers.iter().all(|s| s.cold == 0.0) {
                    break;
                }
            }
            if world.settlers.iter().any(|s| s.holds(Truth::ColdPasses)) {
                break;
            }
            assert!(episode < 19, "так и не поняли");
        }
        // Знающий больной во тьму не рвётся, а идёт к огню.
        let i = world.settlers.iter().position(|s| s.holds(Truth::ColdPasses)).unwrap();
        (world.settlers[i].cold, world.settlers[i].pos) = (60.0, Hex::new(9, 0));
        let mut options = vec![(Goal::Idle, 0.05), (Goal::Explore(crate::Quest::Food, Hex::new(20, 0)), 0.5)];
        world.rest_when_ill(i, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Return && o.1 > 0.4));
        assert!(options.iter().any(|o| matches!(o.0, Goal::Explore(..)) && o.1 < 0.2));
    }

    /// Лужа на один гекс у самого костра и человек рядом.
    fn puddle() -> (World, Hex) {
        let mut world = river(0);
        let pool = Hex::new(2, 0);
        world.tiles.get_mut(&pool).unwrap().terrain = Terrain::Water;
        world.settlers[0].pos = Hex::new(1, 0);
        (world, pool)
    }

    #[test]
    fn a_puddle_and_a_ditch_stand_still_but_a_river_does_not() {
        let (mut world, pool) = puddle();
        assert!(world.still(pool) && !world.still(Hex::ORIGIN));
        // Берег уходит в темноту — о такой воде ничего не скажешь.
        world.tiles.remove(&Hex::new(3, 0));
        assert!(!world.still(pool));
        let mut world = river(1);
        let ford = Hex::new(4, 0);
        assert!(!world.still(ford));
        world.tiles.get_mut(&ford).unwrap().dug = true;
        assert!(world.still(ford));
    }

    #[test]
    fn still_water_and_rot_may_gripe_the_belly_and_clean_water_never_does() {
        let sick = |dose: f32, seed: u64| {
            let mut world = World::new(seed);
            world.settlers[0].pool_dose = dose;
            for k in 1..=5_000 {
                world.tick = k;
                world.digest(0);
                if world.settlers[0].gut > 0.0 {
                    return true;
                }
            }
            false
        };
        let count = |dose| (0..60).filter(|&k| sick(dose, k)).count();
        let (none, little, much) = (count(0.0), count(12.0), count(60.0));
        assert!(none == 0 && 0 < little && little < 40 && much > 55, "{none} {little} {much}");
        // Глоток из реки ничего не копит, а из лужи копит, и больному от него хуже.
        let mut clean = river(1);
        clean.sip_from(0, Hex::new(4, 0));
        assert_eq!(clean.settlers[0].pool_dose, 0.0);
        let (mut world, pool) = puddle();
        world.sip_from(0, pool);
        assert!(world.settlers[0].pool_dose > 0.0);
        world.settlers[0].gut = 40.0;
        world.sip_from(0, pool);
        assert!(world.settlers[0].gut > 40.0);
    }

    #[test]
    fn a_sick_belly_thirsts_tires_teaches_and_heals() {
        let (mut world, _) = puddle();
        for k in 1..50 {
            world.tick = k;
            world.fall_sick(0, false);
        }
        assert!(world.settlers[0].holds(Truth::StillGripes) && !world.settlers[0].holds(Truth::RotGripes));
        let thirst = |world: &mut World, gut: f32| {
            (world.settlers[0].gut, world.settlers[0].thirst) = (gut, 0.0);
            (0..100).for_each(|_| world.parch(0));
            world.settlers[0].thirst
        };
        assert!(thirst(&mut world, 40.0) > 1.5 * thirst(&mut world, 0.0));
        // Без воды и сил болезнь всё равно проходит и не убивает.
        (world.settlers[0].gut, world.settlers[0].thirst) = (100.0, 100.0);
        for _ in 0..60_000 {
            world.digest(0);
        }
        assert!(world.settlers[0].gut == 0.0 && world.settlers[0].health > 90.0);
        // Больного не тянет в дорогу.
        world.settlers[0].gut = 80.0;
        let mut options = vec![(Goal::Explore(crate::Quest::Food, Hex::new(20, 0)), 0.5)];
        world.stay_in(0, &mut options);
        assert!(options[0].1 < 0.3);
    }

    #[test]
    fn the_wary_walk_past_a_puddle_to_running_water() {
        let mut world = river(1);
        let pool = Hex::new(2, 0);
        world.tiles.get_mut(&pool).unwrap().terrain = Terrain::Water;
        (world.settlers[0].pos, world.settlers[0].thirst) = (Hex::new(1, 0), 40.0);
        let drink = |world: &World| {
            let mut options = Vec::new();
            world.weigh_water(0, &mut options);
            options.into_iter().find_map(|o| if let Goal::Drink(h) = o.0 { Some(h) } else { None })
        };
        assert_eq!(drink(&world), Some(pool));
        world.settlers[0].realize(Truth::StillGripes, Source::Seen);
        assert!(drink(&world).is_some_and(|h| h.q == 4));
    }

    #[test]
    fn water_is_fetched_boiled_and_drunk_by_all() {
        let (mut world, pool) = puddle();
        world.enlighten();
        world.lamps[0].fuel = world.lamps[0].capacity();
        world.yard.stock[Item::Cane.index()] = 1;
        world.settlers[0].thirst = 40.0;
        let mut options = Vec::new();
        world.weigh_water(0, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Boil(pool)), "{options:?}");
        let steps = chain(&world, Goal::Boil(pool));
        let at =
            |verb: &str| steps.iter().position(|s| s.contains(verb)).unwrap_or_else(|| panic!("{verb}: {steps:?}"));
        assert!(at("черпать") < at("кипятить"));
        until(&mut world, 6_000, "кипячёная вода", |w| w.stats.boiled > 0);
        until(&mut world, 3_000, "выпитая кружка", |w| w.yard.boiled < w.stats.boiled);
        assert_eq!(world.settlers[0].pool_dose, 0.0);
    }

    #[test]
    fn soup_from_the_same_water_hints_that_boiling_helps() {
        let (mut world, _) = puddle();
        // Кто не связал живот с лужей, тому похлёбка ни о чём не говорит.
        for k in 0..300 {
            world.tick = k;
            world.moisten(0, true, 1.0);
        }
        assert!(!world.settlers[0].holds(Truth::BoiledSafe));
        world.settlers[0].realize(Truth::StillGripes, Source::Seen);
        for k in 0..300 {
            world.tick = k;
            world.moisten(0, true, 1.0);
        }
        assert!(world.settlers[0].holds(Truth::BoiledSafe));
    }

    #[test]
    fn the_dark_reaches_only_those_already_troubled() {
        let mut world = river(1);
        world.spawn(Hex::new(2, 0));
        for (k, s) in world.settlers.iter_mut().enumerate() {
            (s.strain, s.loneliness, s.pos) = (0.0, 0.0, Hex::new(1 + k as i32, 0));
        }
        // Спокойным и бодрым у огня тьме не за что зацепиться.
        for k in 1..=2_000 {
            world.tick = k * 50;
            world.omen();
        }
        assert!(world.settlers.iter().all(|s| s.spell.is_none()) && !world.log.iter().any(|l| l.1.contains("кошмар")));
        // Измученный бедами, уснувший на голой земле, видит кошмар.
        let s = &mut world.settlers[0];
        (s.strain, s.plan, s.work) = (90.0, [Action::Sleep].into(), 1);
        for k in 2_001..=6_000 {
            world.tick = k * 50;
            world.settlers[0].work = 1;
            world.omen();
            if world.log.iter().any(|l| l.1.contains("кошмар")) {
                break;
            }
        }
        assert!(world.log.iter().any(|l| l.1.contains("кошмар")));
    }

    #[test]
    fn shallows_are_forded_slowly_and_wet_the_feet() {
        let mut world = river(1);
        let (from, to) = (Hex::new(3, 0), Hex::new(6, -1));
        assert!(world.is_ford(Hex::new(4, 0)));
        let near = world.reachable(from, false);
        // Шаг в воду стоит двух, а стоять в ней негде.
        assert_eq!((near.get(&Hex::new(5, 0)), near.get(&Hex::new(4, 0))), (Some(&3), None));
        world.settlers[0].plan = [Action::Go { to, reach: 0 }].into();
        let mut waded = false;
        for _ in 0..STEP_TICKS * 8 {
            world.act(0);
            world.tick += 1;
            waded |= !world.is_dry(world.settlers[0].pos);
            if world.settlers[0].pos == to {
                break;
            }
        }
        let s = &world.settlers[0];
        assert!(waded && s.pos == to && s.wet >= 60.0 && world.stats.fords == 1, "{:?} {}", s.pos, s.wet);
        assert!(s.moodlets.iter().any(|m| m.label == "мокрые ноги"));
    }

    #[test]
    fn deep_water_takes_far_more_cubes() {
        use crate::soil::filling;
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(filling), [3, 4, 7, 12, 19, 28, 39]);
        let mut world = river(3);
        let hex = Hex::new(4, 0);
        // У берега реки шириной в три гекса мокрых соседей четверо.
        assert_eq!((world.depth(hex), world.missing(hex)), (Some(4), 19));
        let throw = |world: &mut World, n: u32| {
            world.yard.cubes[turf(0).index()] = n;
            world.settlers[0].carry = None;
            world.take_cubes(0, Matter::Turf, n);
            world.settlers[0].carry = Some((Item::Cube(Matter::Turf), n));
            assert!(world.lay(0, Matter::Turf, n, hex));
        };
        for left in [13, 7, 1] {
            throw(&mut world, 6);
            assert_eq!((world.missing(hex), world.is_dry(hex)), (left, false));
        }
        // Соседа засыпали, стало мельче, и брошенного хватило с избытком: последний кубик всё решает.
        let near = hex.neighbors().into_iter().find(|&h| !world.is_dry(h)).unwrap();
        world.tiles.get_mut(&near).unwrap().terrain = Terrain::Clay;
        assert_eq!(world.missing(hex), 1);
        throw(&mut world, 1);
        assert!(world.is_dry(hex) && world.tiles[&hex].heap.is_empty());
    }

    #[test]
    fn people_fill_the_deep_in_several_trips() {
        let mut world = wise(2);
        let near = world.reachable(Hex::new(1, 0), false);
        let shore = |h: &Hex| h.neighbors().iter().any(|n| near.contains_key(n));
        let deep: Vec<Hex> = world.tiles.keys().copied().filter(|h| world.depth(*h) == Some(3) && shore(h)).collect();
        let hex = deep.into_iter().filter(|h| world.is_safe(*h)).min_by_key(|h| (h.distance(Hex::ORIGIN), h.q, h.r));
        let hex = hex.expect("вода глубины 3 у берега");
        world.yard.cubes[turf(0).index()] = 40;
        world.toggle_chore(hex, Chore::Fill);
        let mut most = 0;
        for _ in 0..6_000 {
            world.tick();
            most = most.max(world.tiles.get(&hex).map_or(0, |t| t.heap.len()));
            if world.chores.is_empty() {
                break;
            }
        }
        assert!(world.chores.is_empty() && world.is_dry(hex) && most >= 6, "{most} {:?}", world.log);
    }

    #[test]
    fn water_seeps_into_what_is_dug_down_to_the_plate() {
        let mut world = river(1);
        let (dug, plate, far) = (Hex::new(3, 0), Hex::new(2, 0), Hex::new(0, 2));
        plot(&mut world, dug, &[turf(0)]);
        plot(&mut world, plate, &[]);
        plot(&mut world, far, &[]);
        world.settlers[0].pos = Hex::new(3, -1);
        assert_eq!(world.tiles[&plate].terrain, Terrain::Floor);
        world.dig(0, dug);
        // Вода затекает в выкопанное и дальше по голой плите, но не туда, куда плита не ведёт.
        assert!(!world.is_dry(dug) && !world.is_dry(plate) && world.is_dry(far));
        assert!(world.log.iter().any(|l| l.1.contains("затекла")));
        // Засыпать можно и это.
        assert_eq!(world.depth(plate), Some(1));
    }

    #[test]
    fn believers_dig_a_moat_from_the_water_and_leave_a_gate() {
        use crate::moat::{MOAT, Moat};
        use crate::omen::Rite;
        let mut world = river(1);
        world.moat = Moat::Holds;
        let ring: Vec<Hex> = world.tiles.keys().copied().filter(|h| h.distance(Hex::ORIGIN) == MOAT).collect();
        for &h in &ring {
            if world.is_dry(h) {
                plot(&mut world, h, &[turf(0)]);
            }
        }
        world.tiles.get_mut(&Hex::new(-6, 3)).unwrap().terrain = Terrain::Tree;
        world.settlers[0].pos = Hex::new(1, 0);
        let gate = world.gate().unwrap();
        assert!(gate.distance(Hex::new(-6, 3)) <= 3 && !world.moat_planned(gate));
        assert!(world.weigh(0).iter().all(|o| !matches!(o.0, Goal::Gather(Item::Cube(_), _))), "не верят — не роют");
        let o = world.settlers[0].omen_mut(Rite::WaterHolds);
        (o.proven, o.faith) = (true, 1.0);
        assert!(world.moat_planned(Hex::new(3, 3)));
        until(&mut world, 6_000, "ров", |w| w.stats.moat >= 3);
        // Роют вдоль кольца от того места, где его пересекает река, и проход остаётся сухим.
        let wet: Vec<Hex> = ring.iter().copied().filter(|h| !world.is_dry(*h) && h.q != 4).collect();
        let from_river = |h: &Hex| h.distance(Hex::new(4, -6)).min(h.distance(Hex::new(4, 2)));
        assert!(wet.len() >= 3 && wet.iter().all(|h| from_river(h) <= 3) && world.is_dry(gate), "{wet:?}");
        assert_eq!(world.gate(), Some(gate));
    }

    #[test]
    fn worlds_disagree_on_whether_water_holds_shades() {
        use crate::moat::Moat;
        let laws: std::collections::HashSet<_> = (0..20).map(|s| format!("{:?}", World::new(s).moat())).collect();
        assert_eq!(laws.len(), 3);
        // Тень на одном берегу, человек на другом: дойдёт ли она до него.
        let crosses = |law: Moat, width: i32| {
            let mut world = river(width);
            world.moat = law;
            world.safe.clear();
            world.light.clear();
            world.settlers[0].pos = Hex::new(2, 0);
            world.shades = vec![Shade::new(99, Hex::new(6 + width, 0))];
            for _ in 0..400 {
                let goal = world.settlers[0].pos;
                world.creep(0, goal, 0, false);
                world.tick += 1;
            }
            world.shades[0].pos.q < 4
        };
        let all = |width| [Moat::Holds, Moat::Wades, Moat::Floats].map(|law| crosses(law, width));
        assert_eq!((all(1), all(5)), ([false, true, true], [false, false, true]));
    }

    #[test]
    fn many_cases_teach_that_water_holds_and_one_breaks_it() {
        use crate::moat::Moat;
        use crate::omen::Rite;
        let mut world = river(1);
        world.moat = Moat::Holds;
        world.settlers[0].traits = [Trait::Kind, Trait::Grumpy];
        for _ in 0..4 {
            world.saw_bank(0);
        }
        assert!(!world.settlers[0].believes(Rite::WaterHolds));
        world.saw_bank(0);
        assert!(world.settlers[0].believes(Rite::WaterHolds) && world.stats.omens == 1);
        // Верящий уходит от тени прямо через брод, а в воде она его не достанет.
        let (from, to) = (Hex::new(3, 0), Hex::new(6, 0));
        world.settlers[0].pos = from;
        world.safe.clear();
        assert!(!world.trusts_water(&world.settlers[0]));
        world.shades = vec![Shade { ilk: Ilk::Snatcher, ..Shade::new(99, Hex::new(1, 0)) }];
        assert!(world.trusts_water(&world.settlers[0]));
        let path = world.find_path(&world.settlers[0], to, 0, true).unwrap();
        assert!(path.len() == 3 && path.iter().any(|&h| world.is_ford(h)));
        assert!(world.craving(0, 0) > 0.0);
        world.settlers[0].pos = Hex::new(4, 0);
        assert!(world.craving(0, 0) < 0.0);
        world.moat = Moat::Wades;
        assert!(world.craving(0, 0) > 0.0);
        // Один раз увидел её в воде, и веры больше нет.
        world.shade_wades(Hex::new(4, 1));
        let lines: Vec<_> = world.settlers[0].superstitions().collect();
        assert_eq!(lines, [("Проверено", Rite::WaterHolds.disproof())]);
        world.saw_bank(0);
        assert!(!world.settlers[0].believes(Rite::WaterHolds));
        // Любопытный насмотрелся и говорит наверняка.
        let s = &mut world.settlers[0];
        s.omens.clear();
        s.traits = [Trait::Curious, Trait::Kind];
        for _ in 0..12 {
            world.saw_bank(0);
        }
        assert!(world.settlers[0].superstitions().any(|x| x == ("Проверено", Rite::WaterHolds.proof())));
    }

    #[test]
    fn deep_water_stops_people_and_nobody_lingers_in_the_shallows() {
        let world = river(5);
        assert!(!world.reachable(Hex::new(3, 0), false).contains_key(&Hex::new(9, 0)));
        // Застигнутый посреди брода сперва выходит на берег, а потом берётся за дело.
        let mut world = river(1);
        world.settlers[0].pos = Hex::new(4, 0);
        (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Alone, [Action::Brood].into());
        for _ in 0..STEP_TICKS * 3 {
            world.act(0);
            world.tick += 1;
        }
        assert!(world.is_dry(world.settlers[0].pos) && world.settlers[0].work > 0);
    }

    #[test]
    fn people_feel_for_the_bottom_before_they_step() {
        let mut world = river(5);
        // Глубина посреди реки, а вокруг неё чернота: по виду не скажешь.
        let middle = Hex::new(6, 0);
        for h in middle.neighbors() {
            world.tiles.remove(&h);
        }
        assert_eq!(world.depth(middle), Some(0));
        world.test_ground(middle);
        assert!(middle.neighbors().iter().all(|h| world.tiles.contains_key(h)));
    }

    #[test]
    fn water_is_as_deep_as_it_has_wet_neighbors() {
        let mut world = World::new(1);
        let pond = Hex::new(2, 0);
        let flood = |world: &mut World, h: Hex, terrain| world.tiles.get_mut(&h).unwrap().terrain = terrain;
        for h in pond.neighbors().into_iter().chain([pond]) {
            flood(&mut world, h, Terrain::Grass);
        }
        assert_eq!(world.depth(pond), None, "на суше глубины нет");
        flood(&mut world, pond, Terrain::Water);
        assert_eq!(world.depth(pond), Some(0), "без соседей это лужа");
        for (k, h) in pond.neighbors().into_iter().enumerate() {
            flood(&mut world, h, Terrain::Water);
            assert_eq!(world.depth(pond), Some(k as u32 + 1));
        }
        // Засыпали берег, и рядом стало мельче.
        flood(&mut world, pond.neighbors()[0], Terrain::Clay);
        assert_eq!(world.depth(pond), Some(terrain::DEEPEST - 1));
    }

    #[test]
    fn a_third_drummer_hears_both_and_takes_another_voice() {
        use crate::rhythm::Surface;
        let mut world = wise(1);
        world.settlers.truncate(3);
        for s in &mut world.settlers {
            (s.pos, s.carry, s.boredom) = (Hex::new(1, 0), None, 80.0);
        }
        let lead = world.settlers[0].id;
        let mut works = [0; 3];
        let surfaces = [Surface::Stone, Surface::Log, Surface::Cane];
        let mut ready = false;
        for k in 0..2_400 {
            world.tick += 1;
            if k == 0 || k == 30 || k == 70 {
                let i = [0, 30, 70].iter().position(|&x| x == k).unwrap();
                let goal = if i == 0 { Goal::Drum } else { Goal::Join(lead) };
                (world.settlers[i].goal, world.settlers[i].plan) = (goal, [Action::Drum(surfaces[i])].into());
            }
            for i in 0..3 {
                let surface = surfaces[i];
                world.yard.woodpile[Cut::Log as usize][0] = 5;
                world.yard.stock[Item::Cane.index()] = 5;
                if !world.settlers[i].plan.is_empty() {
                    // Ведущий играет без конца, чтобы было время сыграться.
                    let mut work = if i == 0 && works[0] >= 140 { works[0] - 120 } else { works[i] };
                    assert!(matches!(world.perform(i, Action::Drum(surface), &mut work), crate::act::Progress::Going));
                    (works[i], world.settlers[i].work) = (work, work);
                }
            }
            ready |= world.band_of(0).len() == 2;
        }
        assert!(ready && works[0] == works[1] && works[1] == works[2], "{works:?}");
        assert_eq!((world.stats.duets, world.stats.trios, world.stats.trio_grooves), (1, 1, 1));
        assert!(world.settlers.iter().all(|s| s.moodlets.iter().any(|m| m.label == "сыграли втроём")));
        // Четвёртому места нет, а у третьего голос свой.
        let taken = [Surface::Stone, Surface::Log];
        assert!(!taken.contains(&world.spare_surface(&world.settlers[2], &taken)));
    }

    #[test]
    fn a_song_outlives_its_singer_by_the_fire() {
        let mut world = wise(1);
        world.settlers.truncate(3);
        for s in &mut world.settlers {
            (s.pos, s.carry, s.boredom, s.loneliness) = (Hex::new(1, 0), None, 80.0, 50.0);
        }
        // Сосед слышал напев за работой, а новенький нет.
        with_song(&mut world.settlers[2]);
        let theirs = world.settlers[2].song.unwrap();
        let gone = world.settlers[2].id;
        world.change_bond(world.settlers[0].id, gone, 30.0);
        for _ in 0..8 {
            world.settlers[0].catch_refrain(gone, theirs);
        }
        let dead = world.settlers.pop().unwrap();
        world.mourn(dead);
        (world.fallen[0].mourned, world.tick) = (true, world.tick + 20_000);
        let mut options = vec![];
        world.weigh_recall(1, &mut options);
        assert!(options.is_empty(), "чего не слышали, того не споют");
        world.weigh_recall(0, &mut options);
        assert_eq!(options[0].0, Goal::Recall(gone));
        // Своё при этом не забывают.
        with_song(&mut world.settlers[0]);
        world.settlers[0].song.as_mut().unwrap().melody.notes = [6, 5, 4, 0, 6, 5, 4, 1];
        let mut works = [0; 2];
        let mut together = false;
        for k in 0..crate::recall::RECALL_TICKS {
            world.tick += 1;
            for i in 0..2 {
                if k == 0 || (k == 40 && i == 1) {
                    let mut options = vec![];
                    world.weigh_recall(i, &mut options);
                    if let Some(&(goal, _)) = options.first() {
                        (world.settlers[i].goal, world.settlers[i].plan) = (goal, [Action::Recall(gone)].into());
                    }
                }
                if world.settlers[i].plan.is_empty() {
                    continue;
                }
                let step = world.perform(i, Action::Recall(gone), &mut works[i]);
                world.settlers[i].work = works[i];
                let sung = world.settlers[i].singing().unwrap();
                assert_eq!(sung.melody, theirs.melody);
                if matches!(step, crate::act::Progress::Done) {
                    world.settlers[i].goal = Goal::Idle;
                }
            }
            together |= works[0] == works[1];
        }
        assert!(together && works[0] == works[1] && (world.stats.recalls, world.stats.handed) == (1, 1), "{works:?}");
        assert!(world.settlers[0].song.unwrap().melody != theirs.melody);
        assert_eq!(world.settlers[1].refrain(gone).unwrap().melody, theirs.melody);
        assert!(world.settlers[0].moodlets.iter().any(|m| m.label == "голос, который помнят"));
        // Пока помнит хоть кто-то, песня жива, а потом её не споёт никто.
        let first = world.settlers.remove(0);
        world.mourn(first);
        assert!(world.still_sung(gone) && world.stats.silenced == 0);
        let last = world.settlers.pop().unwrap();
        world.mourn(last);
        assert!(!world.still_sung(gone) && world.stats.silenced == 1);
    }

    #[test]
    fn a_singer_joins_the_drum_and_sings_of_the_fallen() {
        use crate::rhythm::Surface;
        let mut world = wise(1);
        world.settlers.truncate(3);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        let gone = world.settlers.pop().unwrap();
        world.mourn(gone.clone());
        let lead = world.settlers[0].id;
        (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Drum, [Action::Drum(Surface::Stone)].into());
        let mut lw = 0;
        for _ in 0..13 {
            world.perform(0, Action::Drum(Surface::Stone), &mut lw);
            world.settlers[0].work = lw;
        }
        (world.settlers[1].goal, world.settlers[1].plan) = (Goal::Chant(lead), [Action::Chant(lead)].into());
        let (mut fw, mut seen) = (0, false);
        for _ in 0..200 {
            world.perform(0, Action::Drum(Surface::Stone), &mut lw);
            world.settlers[0].work = lw;
            world.perform(1, Action::Chant(lead), &mut fw);
            world.settlers[1].work = fw;
            assert_eq!(fw, lw, "поёт в одном круге со стуком");
            seen |= world.settlers[1].singing().is_some();
        }
        let song = world.settlers[1].song.expect("напев");
        assert!(seen && song.verses >= 9 && song.theme == crate::song::Theme::Fallen(gone.name), "{song:?}");
        world.settlers[0].goal = Goal::Idle;
        assert!(matches!(world.perform(1, Action::Chant(lead), &mut fw), crate::act::Progress::Done));
        assert_eq!(world.stats.chants, 1);
    }

    fn with_song(s: &mut Settler) {
        s.song = Some(crate::song::Song {
            melody: crate::song::Melody { notes: [1, 2, 3, 0, 1, 2, 3, 1] },
            draft: None,
            by: s.id,
            theme: crate::song::Theme::Light,
            verses: 0,
            stale: 0,
        });
    }

    #[test]
    fn people_hum_at_work_but_not_over_sleepers() {
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        world.settlers[1].pos = Hex::new(9, 0);
        with_song(&mut world.settlers[0]);
        world.settlers[0].ardour = 1.0;
        (world.settlers[0].plan, world.settlers[0].work) = ([Action::Twist].into(), 5);
        for _ in 0..20_000 {
            world.tick += 1;
            world.hum(0);
            if world.settlers[0].hum > 0 {
                break;
            }
        }
        assert!(world.settlers[0].hum > 0 && world.settlers[0].singing().is_some_and(|v| v.lead.is_none()));
        assert!(world.settlers[0].din() >= crate::voice::HUM_DIN);
        // Рядом легли спать, и напев смолкает.
        (world.settlers[1].pos, world.settlers[1].plan, world.settlers[1].work) =
            (Hex::new(1, 0), [Action::Sleep].into(), 1);
        world.hum(0);
        assert_eq!(world.settlers[0].hum, 0);
    }

    #[test]
    fn a_friend_sings_the_grieving_to_sleep() {
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        let (a, b) = (world.settlers[0].id, world.settlers[1].id);
        world.change_bond(a, b, 40.0);
        with_song(&mut world.settlers[0]);
        let until = world.tick + 4_000;
        let o = &mut world.settlers[1];
        (o.plan, o.work, o.strain) = ([Action::Sleep].into(), 1, 60.0);
        o.feel(("утрата", -20.0), until);
        let mut options = vec![];
        world.weigh_lull(0, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Lull(b)), "{options:?}");
        let mut work = 0;
        let mut done = false;
        for _ in 0..crate::voice::LULL_TICKS {
            done = matches!(world.perform(0, Action::Lull(b), &mut work), crate::act::Progress::Done);
        }
        assert!(done && world.settlers[1].strain < 50.0 && world.stats.lullabies == 1);
        // Колыбельная никого не будит.
        assert_eq!(Action::Lull(b).din(), 0);
        let bond = world.bond(b, a);
        world.wake(1);
        assert!(world.settlers[1].moodlets.iter().any(|m| m.label == "уснуть под колыбельную"));
        assert!(world.bond(b, a) > bond);
    }

    #[test]
    fn at_the_post_a_song_gets_new_words() {
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        let gone = world.settlers.pop().unwrap();
        world.mourn(gone.clone());
        with_song(&mut world.settlers[0]);
        world.settlers[0].plan = [Action::Remember(gone.id)].into();
        let mut work = 0;
        for _ in 0..200 {
            let step = world.perform(0, Action::Remember(gone.id), &mut work);
            world.settlers[0].work = work;
            world.hum(0);
            if matches!(step, crate::act::Progress::Done) {
                break;
            }
        }
        let s = &world.settlers[0];
        assert_eq!(s.song.unwrap().theme, crate::song::Theme::Fallen(gone.name));
        assert!(s.moodlets.iter().any(|m| m.label == "песня у столбика") && world.stats.dirges == 1);
    }

    #[test]
    fn everyone_at_the_post_sings_one_song_and_it_stays() {
        let mut world = wise(1);
        world.settlers.truncate(3);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        let gone = world.settlers.pop().unwrap();
        world.mourn(gone.clone());
        let mut third = world.settlers[1].clone();
        (third.id, third.face, third.song) = (999, third.face ^ 0x5eed, None);
        world.settlers.push(third);
        with_song(&mut world.settlers[0]);
        for s in &mut world.settlers {
            (s.goal, s.plan) = (Goal::Mourn(gone.id), [Action::Remember(gone.id)].into());
        }
        let mut works = [0; 3];
        let mut most = 0;
        for _ in 0..300 {
            world.tick += 1;
            for i in 0..3 {
                if world.settlers[i].plan.is_empty() {
                    continue;
                }
                let step = world.perform(i, Action::Remember(gone.id), &mut works[i]);
                world.settlers[i].work = works[i];
                if matches!(step, crate::act::Progress::Done) {
                    world.settlers[i].plan.clear();
                }
            }
            for i in 0..3 {
                world.hum(i);
            }
            most = most.max(world.choir(gone.id).len());
        }
        let f = world.fallen_by_id(gone.id).unwrap();
        assert!(most == 3 && f.song.is_some() && world.stats.choirs == 1, "{most} {:?}", f.song);
        // Все унесли одну и ту же песню.
        let kept = f.song.unwrap();
        assert!(world.settlers.iter().all(|s| s.song.is_some_and(|x| x.melody == kept)));
        assert!(world.settlers[1].moodlets.iter().any(|m| m.label == "пели все вместе"));
        // Пришедший потом поёт ту песню, что сложили вместе.
        world.settlers[2].song = None;
        with_song(&mut world.settlers[2]);
        world.settlers[2].plan = [Action::Remember(gone.id)].into();
        world.dirge(2, gone.id);
        assert_eq!(world.settlers[2].song.unwrap().melody, kept);
    }

    #[test]
    fn songs_keep_time_where_the_eye_fails() {
        use crate::craft::Aspect;
        use crate::lore::Source;
        use crate::mound::Mound;
        use crate::soil::{Cube, Matter};
        let mut world = wise(1);
        world.settlers.truncate(2);
        world.tick = 10_000;
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
            for aspect in [Aspect::Cover, Aspect::Smoke] {
                s.retain(aspect, 0, Source::Seen, 10_000, true);
            }
        }
        with_song(&mut world.settlers[0]);
        world.settlers[0].hush = 0.0;
        let hex = Hex::new(2, 0);
        // Сложить кучу, у которой только что ушёл дым, и раскапывать её. Вернёт, вспыхнул ли уголь.
        let dig = |w: &mut World| {
            let now = w.tick;
            let cover = vec![Cube { matter: Matter::Turf, grade: 0 }];
            w.yard.mound = Some(Mound {
                pos: hex,
                cut: Cut::Billet,
                wood: [3; Breed::COUNT],
                cover,
                since: now - 900,
                until: now,
            });
            let flares = w.stats.flares;
            w.settlers[0].carry = None;
            w.settlers[0].plan = [Action::Unearth(hex)].into();
            let mut work = 0;
            for _ in 0..20_000 {
                let step = w.perform(0, Action::Unearth(hex), &mut work);
                w.settlers[0].work = work;
                if !matches!(step, crate::act::Progress::Going) {
                    break;
                }
                w.tick += 1;
            }
            w.tick += 3_000;
            w.stats.flares > flares
        };
        // Сперва раскапывают сразу, как ушёл дым, и уголь вспыхивает.
        assert!(dig(&mut world));
        assert!(world.settlers[0].reckoning.burned && world.settlers[0].reckoning.felt > 0.0);
        // Потом ждут и учатся. Кто пел, тот запоминает правило, и с ним больше не обжигается.
        let mut rule_at = None;
        for k in 0..12 {
            let flared = dig(&mut world);
            if rule_at.is_some() {
                assert!(!flared, "правило не подводит");
            }
            if world.settlers[0].reckoning.songs.is_some() && rule_at.is_none() {
                rule_at = Some(k);
                world.settlers[1].pos = Hex::new(2, 1);
            }
        }
        assert!(rule_at.is_some() && world.stats.rites == 1, "{:?}", world.settlers[0].reckoning);
        // Кто был рядом, перенял правило вместе с песней.
        let other = &world.settlers[1];
        assert!(other.reckoning.songs.is_some() && other.song.is_some());
        let n = world.settlers[0].reckoning.songs.unwrap().0;
        assert!(n * crate::reckon::SONG_BARS * crate::rhythm::BAR >= world.cooling() as u32, "{n}");
    }

    #[test]
    fn a_lucky_song_breeds_a_belief_and_only_testing_breaks_it() {
        use crate::omen::Rite;
        use crate::settler::Trait;
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
            with_song(s);
            s.traits = [Trait::Kind, Trait::Brave];
        }
        let (a, b) = (world.settlers[0].id, world.settlers[1].id);
        // Спели при посадке, и дважды уродилось щедро: кажется, что помогла песня.
        world.ripened(a, true, 0.9);
        assert!(!world.settlers[0].believes(Rite::SowingSong) && world.settlers[0].faith_in(Rite::SowingSong) > 0.2);
        world.ripened(a, true, 0.8);
        assert!(world.settlers[0].believes(Rite::SowingSong) && world.stats.omens == 1);
        // Верящий объясняет неудачи и поёт при каждой посадке, а посадка от этого дольше.
        world.ripened(a, true, 0.1);
        world.ripened(a, false, 0.1);
        assert!(world.settlers[0].believes(Rite::SowingSong) && world.sows_singing(0));
        world.settlers[0].sowing_sung = true;
        assert!(world.sowing_ticks(0, 45) > 45);
        // Глядя на поющего над посадкой, второй начинает подозревать.
        world.sown_with(0, true);
        assert!(world.settlers[1].faith_in(Rite::SowingSong) > 0.2 && !world.settlers[1].believes(Rite::SowingSong));
        // Сколько урожаев ни будь у верящего, без проверки вера держится.
        for k in 0..20 {
            world.ripened(a, true, (k % 3) as f32 / 2.0);
        }
        assert!(world.settlers[0].believes(Rite::SowingSong));
        // Любопытный сажает то с песней, то без и разуверяется.
        world.settlers[1].traits = [Trait::Curious, Trait::Kind];
        let singing: Vec<bool> = (0..4)
            .map(|k| {
                let sing = world.sows_singing(1);
                world.ripened(b, sing, [0.9, 0.6, 0.5, 0.7][k]);
                sing
            })
            .collect();
        assert!(singing.contains(&true) && singing.contains(&false), "{singing:?}");
        assert!(world.stats.disproved == 1 && world.settlers[1].faith_in(Rite::SowingSong) == 0.0);
        assert!(world.settlers[1].superstitions().any(|x| x.0 == "Проверено"));
        // Стоявший рядом верящий верит уже вполовину.
        assert!(world.settlers[0].faith_in(Rite::SowingSong) < 0.6);
    }

    #[test]
    fn worlds_disagree_on_what_noise_does_to_shades() {
        use crate::hark::Hark;
        let laws: Vec<Hark> = (0..60).map(Hark::roll).collect();
        for law in [Hark::Flee, Hark::Draw, Hark::Deaf] {
            assert!(laws.contains(&law), "{law:?}");
        }
        // Стук рядом с тенью: где шум гонит, ей уже не хочется бросаться, где зовёт — хочется сильнее.
        let mut world = wise(1);
        world.settlers.truncate(1);
        let s = &mut world.settlers[0];
        (s.pos, s.goal, s.plan, s.work) =
            (Hex::new(1, 0), Goal::Drum, [Action::Drum(crate::rhythm::Surface::Stone)].into(), 5);
        let (heard, from) = world.din_at(Hex::new(4, 0));
        assert!(heard > crate::hark::HEED && from == Some(Hex::new(1, 0)), "{heard}");
        let gains: Vec<f32> = [Hark::Flee, Hark::Draw, Hark::Deaf]
            .into_iter()
            .map(|law| {
                world.hark = law;
                world.hark_gain(2.0, heard)
            })
            .collect();
        assert!(gains[0] == 2.0 && gains[1] > 2.0 && gains[2] == 2.0, "{gains:?}");
        // Вдали от шума тени живут как жили.
        world.hark = Hark::Flee;
        assert_eq!(world.hark_gain(2.0, world.din_at(Hex::new(15, 0)).0), 2.0);
    }

    #[test]
    fn a_shade_bolting_at_the_noise_breeds_belief_and_the_curious_check_it() {
        use crate::omen::Rite;
        use crate::settler::Trait;
        use crate::shade::Shade;
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry, s.traits) = (Hex::new(1, 0), None, [Trait::Kind, Trait::Brave]);
            // Тени давно на виду, и в тишине они то и дело подбирались.
            (s.heed.loud.ticks, s.heed.quiet.ticks, s.heed.quiet.came) = (600.0, 3_000.0, 5.0);
        }
        // Шумели, и тень шарахнулась: кажется, что её прогнал шум.
        world.saw_shade(0, true, true);
        assert!(world.settlers[0].believes(Rite::NoiseWards) && world.stats.omens == 1);
        // Верящий стучит, когда тень на виду, даже в прилив.
        world.shades.push(Shade::new(99, Hex::new(6, 0)));
        let mut options = Vec::new();
        assert!(world.weigh_ward(0, &mut options) && options.iter().any(|o| o.0 == Goal::Drum));
        // Расшумелись, и тень подобралась: второй верит в обратное и при тенях молчит.
        for _ in 0..5 {
            world.saw_shade(1, true, false);
        }
        assert!(
            world.settlers[1].believes(Rite::NoiseLures) && !world.settlers[1].believes(Rite::NoiseWards),
            "{:?} {:?}",
            world.settlers[1].omens,
            world.settlers[1].heed
        );
        let mut options = Vec::new();
        assert!(world.weigh_ward(1, &mut options) && options.is_empty());
        // Любопытный замечает всё: при шуме тень раз за разом шарахается, а в тишине почти никогда.
        world.settlers[1].traits = [Trait::Curious, Trait::Kind];
        for k in 0..8 {
            world.saw_shade(1, true, true);
            world.saw_shade(1, false, k == 0);
        }
        assert!(world.stats.proven == 1, "{:?} {:?}", world.settlers[1].omens, world.settlers[1].heed);
        assert!(world.settlers[1].superstitions().any(|x| x == ("Проверено", Rite::NoiseWards.proof())));
        assert!(!world.settlers[1].believes(Rite::NoiseLures));
        // Проверенное больше не шатается, а кто стоял рядом, знает это от проверившего.
        world.saw_shade(1, true, false);
        assert!(world.settlers[1].faith_in(Rite::NoiseWards) == 1.0);
        assert!(world.settlers[0].superstitions().any(|x| x == ("Проверено", Rite::NoiseWards.proof())));
    }

    #[test]
    fn checking_can_show_the_shades_do_not_care() {
        use crate::omen::Rite;
        use crate::settler::Trait;
        let mut world = wise(1);
        world.settlers.truncate(1);
        let s = &mut world.settlers[0];
        (s.pos, s.traits) = (Hex::new(1, 0), [Trait::Curious, Trait::Kind]);
        (s.heed.loud.ticks, s.heed.quiet.ticks) = (2_000.0, 2_000.0);
        // Поначалу совпало, и закралось подозрение.
        world.saw_shade(0, true, true);
        world.saw_shade(0, true, true);
        assert!(world.settlers[0].faith_in(Rite::NoiseWards) > 0.2);
        // А потом поровну: и при шуме, и в тишине тени ведут себя одинаково.
        world.saw_shade(0, false, true);
        world.saw_shade(0, false, true);
        for k in 0..12 {
            world.saw_shade(0, true, k % 2 == 0);
            world.saw_shade(0, false, k % 2 == 0);
        }
        assert!(world.stats.disproved == 1 && world.stats.proven == 0, "{:?}", world.settlers[0].heed);
        let lines: Vec<_> = world.settlers[0].superstitions().collect();
        assert_eq!(lines, [("Проверено", Rite::NoiseWards.disproof())]);
    }

    #[test]
    fn music_lovers_miss_it_and_ask_for_it() {
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            (s.pos, s.carry) = (Hex::new(1, 0), None);
        }
        world.settlers[1].tune = Some(crate::rhythm::Tune {
            beats: crate::rhythm::Rhythm { low: 1 | 1 << 8, high: 1 << 4 | 1 << 12 },
            draft: None,
            by: world.settlers[1].id,
            bars: 0,
        });
        world.settlers[0].ardour = 0.8;
        for _ in 0..6_000 {
            world.tick += 1;
            world.weather(0);
        }
        assert!(world.settlers[0].misses_music());
        let mut options = Vec::new();
        world.weigh_spirit(0, &mut options);
        let id = world.settlers[1].id;
        assert!(options.iter().any(|o| o.0 == Goal::Encore(id)), "{options:?}");
        assert!(world.ask_encore(0, id) && world.settlers[1].encore.is_some());
        // А кто к музыке равнодушен, тот и не скучает.
        world.settlers[1].ardour = 0.0;
        world.weather(1);
        assert!(!world.settlers[1].misses_music());
    }

    #[test]
    fn drumming_grows_from_noise_and_never_settles() {
        let mut world = wise(1);
        world.settlers.truncate(2);
        for s in &mut world.settlers {
            s.pos = Hex::new(1, 0);
        }
        let mut songs = Vec::new();
        for _ in 0..40 {
            (world.settlers[0].goal, world.settlers[0].plan) =
                (Goal::Drum, [Action::Drum(crate::rhythm::Surface::Stone)].into());
            let mut work = 0;
            while !matches!(
                world.perform(0, Action::Drum(crate::rhythm::Surface::Stone), &mut work),
                crate::act::Progress::Done
            ) {
                world.tick += 1;
                world.settlers[0].work = work;
            }
            songs.push(world.settlers[0].tune.unwrap().beats);
        }
        let ear = world.settlers[0].ear();
        assert!(songs[39].harmony(ear) > 0.75 && songs[39].harmony(ear) > songs[0].harmony(ear));
        assert!(world.settlers[0].holds(Truth::Beat) && world.settlers[1].tune.is_some(), "услышавший перенимает");
        // Ритм надоедает и меняется.
        let mut late = songs[20..].to_vec();
        late.sort_by_key(|r| (r.low, r.high));
        late.dedup();
        assert!(late.len() > 8, "{}", late.len());
    }

    #[test]
    fn those_who_drink_together_forgive() {
        let mut forgiven = 0;
        for n in 0..20 {
            let (mut world, sweet, _) = brewery();
            let here = world.settlers[0].pos;
            world.settlers[1].pos = here;
            (world.settlers[1].tipsy, world.tick) = (30.0, n * 77);
            let by = world.settlers[0].id;
            world.judge(1, by, Deed::Noise, -20.0, None, false);
            let before = world.settlers[1].hurt_by(by);
            assert!(before > 0.0);
            *world.stock_mut(Item::Brew(sweet)) = 2;
            world.quaff(0, sweet);
            forgiven += (world.settlers[1].hurt_by(by) < before / 2.0) as u32;
        }
        assert!((6..19).contains(&forgiven), "прощают часто, но не всегда: {forgiven}");
    }

    #[test]
    fn brew_is_set_on_purpose_once_its_secrets_are_found() {
        let (mut world, sweet, _) = brewery();
        world.settlers.truncate(1);
        world.lamps[0].fuel = 25.0;
        let fruit = Fruit { kind: sweet, size: Size::Small, state: State::Wilted };
        *world.stock_mut(Item::Fruit(fruit)) = 60;
        *world.stock_mut(Item::Cane) = 20;
        world.ingest(0, Item::Fruit(fruit));
        let s = &mut world.settlers[0];
        s.truths.push((Truth::Foams, Source::Seen));
        (s.carry, s.idea_at, s.hunger, s.goal) = (None, 0, 10.0, Goal::Idle);
        let mut options = Vec::new();
        world.weigh_brew(0, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Ferment), "{options:?}");
        let plan = world.plan(&world.settlers[0], Goal::Ferment).unwrap();
        assert!(matches!(plan.back(), Some(Action::Put(Item::Fruit(_), _, crate::plan::Into::Vat))), "{plan:?}");
        for tries in 0.. {
            assert!(tries < 5, "отвергнутое не повторяют");
            assert!(world.set_vat(0, fruit, fruit.size.per_pot()));
            assert!(!world.broach(0, 0), "ещё бродит");
            for _ in 0..3_001 {
                world.lamps[0].fuel = 25.0;
                world.ferment();
            }
            if world.broach(0, 0) {
                break;
            }
            assert!(world.yard.vats.is_empty());
        }
        assert_eq!(world.stock(Item::Brew(sweet)), 4);
        assert!(world.settlers[0].holds(Truth::Brew) && world.settlers[0].master_of(Craft::Brewing));
    }

    #[test]
    fn a_rested_sober_hand_never_slips_and_a_tired_one_may() {
        let cuts = |fatigue: f32, tipsy: f32| {
            let mut world = World::new(3);
            for k in 1..=400 {
                world.tick = k;
                let s = &mut world.settlers[0];
                (s.fatigue, s.tipsy, s.chill, s.wound, s.health) = (fatigue, tipsy, 0.0, None, 100.0);
                world.mishap(0, Action::Hew(1));
            }
            (world.stats.cuts, world.settlers[0].holds(Truth::TiredCuts))
        };
        assert_eq!(cuts(20.0, 0.0), (0, false));
        let (few, many) = (cuts(65.0, 0.0), cuts(95.0, 0.0));
        assert!(0 < few.0 && few.0 < many.0 && many.0 < 200, "{few:?} {many:?}");
        assert!(many.1);
        // Пьяный режется не от усталости и ничего о ней не узнаёт.
        let drunk = cuts(10.0, 95.0);
        assert!(drunk.0 > 0 && !drunk.1);
        // Без лезвия не режутся вовсе.
        let mut world = World::new(3);
        world.settlers[0].fatigue = 99.0;
        for k in 1..400 {
            world.tick = k;
            world.mishap(0, Action::Twist);
        }
        assert_eq!(world.stats.cuts, 0);
    }

    #[test]
    fn a_dirty_wound_may_fester_and_a_clean_one_never_does() {
        let festers = |dirt: f32, seed: u64| {
            let mut world = World::new(seed);
            world.hurt(0, 35.0, dirt);
            for k in 1..=8_000 {
                world.tick = k;
                world.knit(0);
            }
            assert!(world.settlers[0].health >= 45.0);
            world.stats.festered > 0
        };
        let count = |dirt| (0..40).filter(|&k| festers(dirt, k)).count();
        let (clean, some, filthy) = (count(0.05), count(0.3), count(1.0));
        assert!(clean == 0 && some < filthy && filthy > 35, "{clean} {some} {filthy}");
    }

    #[test]
    fn running_water_cleans_a_wound_and_a_puddle_fouls_it() {
        let mut river = river(1);
        let ford = Hex::new(4, 0);
        river.hurt(0, 30.0, 0.8);
        assert!(river.wash(0, Some(ford)) && river.settlers[0].wound.unwrap().clean());
        // Пока пьёшь из реки, рана промывается сама.
        river.settlers[0].wound = None;
        river.hurt(0, 30.0, 0.5);
        (0..25).for_each(|_| river.splash(0, ford));
        assert!(river.settlers[0].wound.unwrap().clean());
        // Зажило — и к кому-то приходит догадка.
        let mut seen = false;
        for k in 0..40_000 {
            river.tick = k;
            if river.settlers[0].wound.is_none() {
                river.hurt(0, 16.0, 0.5);
                river.wash(0, Some(ford));
            }
            river.knit(0);
            seen |= river.settlers[0].holds(Truth::WashHeals);
        }
        assert!(seen && river.stats.festered == 0);
        let (mut world, pool) = puddle();
        world.hurt(0, 30.0, 0.2);
        assert!(world.wash(0, Some(pool)) && world.settlers[0].wound.unwrap().dirt > 0.5);
        // Кипячёной не хватает — не промыть, а хватает — чище некуда.
        assert!(!world.wash(0, None));
        world.yard.boiled = 1;
        assert!(world.wash(0, None) && world.settlers[0].wound.unwrap().dirt == 0.0 && world.yard.boiled == 0);
    }

    #[test]
    fn a_wound_heals_with_a_scar_and_never_kills() {
        let mut world = World::new(5);
        world.settlers[0].health = 3.0;
        world.hurt(0, 60.0, 1.0);
        assert!(world.settlers[0].health > 0.0);
        world.inflame(0);
        for k in 1..60_000 {
            world.tick = k;
            world.knit(0);
        }
        let s = &world.settlers[0];
        assert!(s.wound.is_none() && s.scars == 1 && s.health > 0.0);
        // Мелкий чистый порез следа не оставляет.
        world.hurt(0, 16.0, 0.0);
        for k in 60_000..70_000 {
            world.tick = k;
            world.knit(0);
        }
        assert!(world.settlers[0].wound.is_none() && world.settlers[0].scars == 1);
    }

    #[test]
    fn who_knows_about_dirt_goes_to_wash_and_the_wary_wait_for_boiled() {
        let washes = |world: &World| {
            let mut options = Vec::new();
            world.weigh_wash(0, &mut options);
            options.first().map(|o| o.0)
        };
        let mut world = river(1);
        world.hurt(0, 30.0, 0.6);
        assert_eq!(washes(&world), None);
        world.settlers[0].realize(Truth::DirtFesters, Source::Seen);
        assert!(matches!(washes(&world), Some(Goal::Wash(Some(h))) if h.q == 4));
        until(&mut world, 3_000, "промытая рана", |w| w.stats.washed > 0);
        let (mut world, pool) = puddle();
        world.hurt(0, 30.0, 0.6);
        world.settlers[0].realize(Truth::DirtFesters, Source::Seen);
        assert_eq!(washes(&world), Some(Goal::Wash(Some(pool))));
        // Лужа рану не очистила, но второй раз подряд её не моют.
        assert!(world.wash(0, Some(pool)) && !world.settlers[0].wound.unwrap().clean());
        assert_eq!(washes(&world), None);
        world.tick += 2_000;
        assert_eq!(washes(&world), Some(Goal::Wash(Some(pool))));
        world.settlers[0].realize(Truth::StillGripes, Source::Seen);
        assert_eq!(washes(&world), None);
        world.yard.boiled = 2;
        assert_eq!(washes(&world), Some(Goal::Wash(None)));
    }

    #[test]
    fn claws_tear_bare_skin_and_the_ground_soils_it() {
        let torn = |cloak: bool| {
            let mut world = World::new(9);
            world.settlers[0].garments.clear();
            if cloak {
                world.settlers[0].garments.push(crate::Garment {
                    kind: Wear::Cloak,
                    dye: 0,
                    state: 1.0,
                    memory: None,
                    wet: 0.0,
                    paint: None,
                });
            }
            for k in 1..=300 {
                (world.tick, world.settlers[0].health) = (k, 100.0);
                world.claw(0, 1.0);
            }
            world.stats.clawed
        };
        let (bare, cloaked) = (torn(false), torn(true));
        assert!((60..240).contains(&bare) && cloaked < bare, "{bare} {cloaked}");
        let mut world = World::new(9);
        world.scrape(0);
        assert!(world.settlers[0].wound.is_none());
        world.hurt(0, 30.0, 0.3);
        (0..5).for_each(|_| world.scrape(0));
        assert!(world.settlers[0].wound.unwrap().dirt > 0.5);
    }

    /// Больной у огня и здоровый рядом, до реки рукой подать.
    fn ward() -> World {
        let mut world = river(1);
        world.spawn(Hex::new(2, 0));
        world.yard.woodpile[Cut::Bark as usize][0] = 5;
        world.lamps[0].fuel = 25.0;
        for s in &mut world.settlers {
            (s.hunger, s.fatigue, s.thirst, s.carry, s.torch, s.goal) = (10.0, 10.0, 0.0, None, 0, Goal::Idle);
            s.traits = [Trait::Curious, Trait::Careful];
        }
        world.settlers[1].realize(Truth::DarkTakes, Source::Seen);
        world
    }

    fn aid_for(world: &World, i: usize) -> Vec<crate::Aid> {
        let mut options = Vec::new();
        world.weigh_nursing(i, &mut options);
        options.into_iter().filter_map(|o| if let Goal::Nurse(_, aid) = o.0 { Some(aid) } else { None }).collect()
    }

    /// Доделать помощь до конца; `false` — не вышло.
    fn help_with(world: &mut World, aid: crate::Aid) -> bool {
        let (id, mut work) = (world.settlers[0].id, 0);
        if aid != crate::Aid::Sit {
            world.settlers[1].carry = Some((Item::Water, 1));
        }
        loop {
            match world.nurse(1, id, aid, &mut work) {
                Some(false) => world.tick += 1,
                done => return done.is_some(),
            }
        }
    }

    #[test]
    fn the_sick_are_brought_water_and_the_healthy_are_not() {
        use crate::Aid;
        let mut world = ward();
        world.settlers[0].thirst = 40.0;
        assert_eq!(aid_for(&world, 1), vec![]);
        world.settlers[0].gut = 50.0;
        assert!(matches!(aid_for(&world, 1)[..], [Aid::Drink(Some(_)), Aid::Sit]), "{:?}", aid_for(&world, 1));
        // Сам больной пока ждёт, если к нему уже идут.
        let id = world.settlers[0].id;
        world.settlers[1].goal = Goal::Nurse(id, Aid::Drink(Some(Hex::new(4, 0))));
        let mut own = Vec::new();
        world.weigh_water(0, &mut own);
        assert_eq!(own, vec![]);
        world.settlers[1].goal = Goal::Idle;
        // Кто сам слёг, тот не сиделка.
        world.settlers[1].gut = 50.0;
        assert_eq!(aid_for(&world, 1), vec![]);
        world.settlers[1].gut = 0.0;
        // Промыть рану предложит только тот, кто знает зачем.
        world.settlers[0].gut = 0.0;
        world.hurt(0, 40.0, 0.7);
        assert!(!aid_for(&world, 1).iter().any(|a| matches!(a, Aid::Wash(_))));
        world.settlers[1].realize(Truth::WashHeals, Source::Seen);
        let aid = *aid_for(&world, 1).iter().find(|a| matches!(a, Aid::Wash(_))).unwrap();
        assert!(help_with(&mut world, aid) && world.settlers[0].wound.unwrap().clean());
        assert!(world.settlers[1].carry.is_none() && world.settlers[0].care.now > 0.0);
    }

    #[test]
    fn water_from_a_puddle_harms_and_who_knows_it_brings_none() {
        use crate::Aid;
        let (mut world, pool) = puddle();
        world.spawn(Hex::new(0, 1));
        world.yard.woodpile[Cut::Bark as usize][0] = 5;
        world.lamps[0].fuel = 25.0;
        world.settlers[1].realize(Truth::DarkTakes, Source::Seen);
        (world.settlers[0].gut, world.settlers[0].thirst) = (50.0, 40.0);
        (world.settlers[1].hunger, world.settlers[1].fatigue, world.settlers[1].carry) = (0.0, 0.0, None);
        world.settlers[0].goal = Goal::Idle;
        assert!(aid_for(&world, 1).contains(&Aid::Drink(Some(pool))));
        assert!(help_with(&mut world, Aid::Drink(Some(pool))));
        let s = &world.settlers[0];
        assert!(s.gut > 50.0 && s.thirst < 5.0, "{} {}", s.gut, s.thirst);
        world.settlers[0].thirst = 40.0;
        world.settlers[1].realize(Truth::StillGripes, Source::Seen);
        assert!(!aid_for(&world, 1).iter().any(|a| matches!(a, Aid::Drink(_))));
        world.yard.boiled = 1;
        assert!(aid_for(&world, 1).contains(&Aid::Drink(None)));
    }

    #[test]
    fn the_nursed_recover_sooner_grow_closer_and_may_learn_why() {
        let sick = |seed: u64, nursed: bool| {
            let mut world = ward();
            world.seed = seed;
            world.settlers[0].gut = 60.0;
            let (id, me) = (world.settlers[0].id, world.settlers[1].id);
            let mut k = 0;
            while world.settlers[0].gut > 0.0 {
                if nursed && k % 1_000 == 0 && world.settlers[0].ailing() {
                    help_with(&mut world, crate::Aid::Sit);
                }
                (k, world.tick) = (k + 1, world.tick + 1);
                world.digest(0);
                world.convalesce(0);
            }
            (k, world.regard(id, me).trust, world.settlers.iter().any(|s| s.holds(Truth::CareHeals)))
        };
        let (alone, helped) = (sick(1, false), sick(1, true));
        assert!((helped.0 as f32) < 0.95 * alone.0 as f32, "{helped:?} {alone:?}");
        assert!(helped.1 > 5.0 && alone.1 == 0.0 && !alone.2);
        let learned = (0..40).filter(|&s| sick(s, true).2).count();
        assert!((5..40).contains(&learned), "{learned}");
    }

    #[test]
    fn a_nurse_carries_the_water_there() {
        let mut world = ward();
        (world.settlers[0].gut, world.settlers[0].thirst) = (80.0, 30.0);
        let id = world.settlers[0].id;
        world.change_bond(id, world.settlers[1].id, 80.0);
        let river = Some(Hex::new(4, 0));
        for aid in [crate::Aid::Drink(river), crate::Aid::Drink(None)] {
            world.yard.boiled = aid.source().unwrap().is_none() as u32;
            let plan = world.plan(&world.settlers[1], Goal::Nurse(id, aid)).unwrap();
            assert_eq!(plan.back(), Some(&Action::Nurse(id, aid)), "{plan:?}");
        }
        world.yard.boiled = 0;
        until(&mut world, 4_000, "уход за больным", |w| w.stats.nursed + w.stats.sat_by > 0);
    }

    /// Лечат снова и снова одним и тем же и смотрят, во что верят в конце.
    fn faith_after(seed: u64, remedy: crate::Remedy, rounds: u32) -> (f32, u32) {
        let mut world = ward();
        world.seed = seed;
        let (id, ail) = (world.settlers[0].id, crate::Ail::Belly);
        let mut ticks = 0;
        for _ in 0..rounds {
            world.settlers[0].gut = 45.0;
            while world.settlers[0].gut >= crate::gut::GRIPE {
                if world.settlers[0].physic.cure.is_none() {
                    if let crate::Remedy::Herb(h) = remedy {
                        world.settlers[0].carry = Some((Item::Herb(h), 1));
                    }
                    let mut work = 0;
                    while world.administer(0, id, ail, remedy, &mut work) == Some(false) {}
                }
                (ticks, world.tick) = (ticks + 1, world.tick + 1);
                world.digest(0);
                world.judge_cures(0);
            }
            world.settlers[0].gut = 0.0;
        }
        (world.settlers[0].credits(remedy, ail), ticks / rounds)
    }

    #[test]
    fn the_right_herb_shortens_the_illness_and_earns_more_faith() {
        use crate::{Ail, Herb, Remedy};
        let (mut right, mut wrong) = ((0.0, 0), (0.0, 0));
        let mut fooled = 0;
        for seed in 0..24 {
            let mut world = still_world();
            world.seed = seed;
            let true_one = world.healing(Ail::Belly);
            let false_one = Herb::ALL.into_iter().find(|&h| h != true_one).unwrap();
            let (a, b) = (faith_after(seed, Remedy::Herb(true_one), 6), faith_after(seed, Remedy::Herb(false_one), 6));
            right = (right.0 + a.0 / 24.0, right.1 + a.1 / 24);
            wrong = (wrong.0 + b.0 / 24.0, wrong.1 + b.1 / 24);
            fooled += (b.0 >= crate::herb::HUNCH) as u32;
        }
        assert!(2 * right.1 < wrong.1, "{right:?} {wrong:?}");
        // Веру мерят сразу после выздоровления, когда и пустой траве верят крепче всего.
        assert!(right.0 > 0.7 && wrong.0 < right.0 - 0.3, "{right:?} {wrong:?}");
        // Но и пустая трава обманывает: болезнь ведь проходит сама.
        assert!(fooled > 0);
    }

    #[test]
    fn the_sick_try_a_herb_and_treat_others_only_with_what_they_trust() {
        use crate::{Ail, Herb, Remedy};
        let offers = |world: &World, i: usize| {
            let mut options = Vec::new();
            world.weigh_cures(i, &mut options);
            options.first().map(|o| o.0)
        };
        let mut world = ward();
        world.settlers[0].gut = 60.0;
        assert_eq!(offers(&world, 0), None, "травы рядом нет");
        let spot = Hex::new(1, 1);
        let tile = world.tiles.get_mut(&spot).unwrap();
        (tile.sprig, tile.growth) = (Some(Herb::Star), GROWTH_MAX);
        tile.soils = vec![crate::soil::Cube { matter: Matter::Turf, grade: 1 }];
        let (id, trial) = (world.settlers[0].id, Remedy::Herb(Herb::Star));
        assert_eq!(offers(&world, 0), Some(Goal::Cure(id, Ail::Belly, trial)));
        assert_eq!(offers(&world, 1), None, "на другом не пробуют");
        world.teach_cure(0, 1, (trial, Ail::Belly));
        assert_eq!(offers(&world, 1), None, "пустым словам не верят");
        world.settlers[1].physic.credos[0].faith = 0.6;
        assert_eq!(offers(&world, 1), Some(Goal::Cure(id, Ail::Belly, trial)));
        // Знание расходится в разговоре, но слабее.
        let news = world.cure_for(&world.settlers[1], &world.settlers[0]).unwrap();
        world.teach_cure(1, 0, news);
        assert!((world.settlers[0].credits(trial, Ail::Belly) - 0.36).abs() < 0.01);
        until(&mut world, 3_000, "лечение травой", |w| w.stats.cures > 0);
        assert!(world.tiles[&spot].herb().is_none(), "траву сорвали");
        until(&mut world, 3_000, "остаток в запасе", |w| w.stock(Item::Herb(Herb::Star)) > 0);
    }

    #[test]
    fn those_who_trust_a_chant_sing_over_the_sick_and_it_heals_nothing() {
        use crate::{Ail, Remedy};
        let mut world = ward();
        world.settlers[0].gut = 60.0;
        let plain = world.eases(0, Ail::Belly);
        with_song(&mut world.settlers[1]);
        world.believe(1, Remedy::Chant, Ail::Belly, true);
        world.settlers[1].physic.credos[0].faith = 0.6;
        until(&mut world, 3_000, "напев над больным", |w| {
            w.settlers[0].treated().is_some_and(|x| x.0 == Remedy::Chant)
        });
        world.settlers[0].care = Default::default();
        assert_eq!(world.eases(0, Ail::Belly), plain);
    }

    #[test]
    fn a_song_may_get_the_credit_for_a_cold_that_passed_by_itself() {
        use crate::{Ail, Remedy};
        let thanked = |sung: bool| {
            let mut world = World::new(4);
            let mut n = 0;
            for k in 1..=60u64 {
                world.tick = 2_000 * k;
                let s = &mut world.settlers[0];
                (s.cold, s.physic) = (40.0, Default::default());
                world.judge_cures(0);
                world.settlers[0].physic.sung_at = sung.then_some(world.tick);
                world.settlers[0].cold = 0.0;
                world.judge_cures(0);
                n += (world.settlers[0].credits(Remedy::Chant, Ail::Cough) > 0.0) as u32;
            }
            n
        };
        assert_eq!(thanked(false), 0);
        assert!((3..60).contains(&thanked(true)));
    }

    #[test]
    fn illness_kills_only_together_with_hunger_or_cold() {
        use crate::Sap;
        // Сколько тиков проживёт с такими бедами; `None` — живёт дальше.
        let lasts = |gut: f32, hunger: f32, chill: f32, care: f32| {
            let mut world = ward();
            for k in 0..4_000 {
                let s = &mut world.settlers[0];
                (s.gut, s.hunger, s.chill, s.care.now) = (gut, hunger, chill, care);
                world.live(0);
                if world.settlers[0].health <= 0.0 {
                    return Some((k, world.settlers[0].sapped));
                }
            }
            None
        };
        assert_eq!(lasts(100.0, 60.0, 60.0, 0.0), None, "сама болезнь не губит");
        assert_eq!(lasts(0.0, 98.0, 98.0, 0.0), None, "здоровый терпит до предела");
        let healthy = lasts(0.0, 100.0, 0.0, 0.0).unwrap();
        let (ill, tended) = (lasts(80.0, 100.0, 0.0, 0.0).unwrap(), lasts(80.0, 100.0, 0.0, 1.0).unwrap());
        assert_eq!((healthy.1, ill.1), (None, Some(Sap::Hunger)));
        assert!(ill.0 < tended.0 && tended.0 < healthy.0, "{ill:?} {tended:?} {healthy:?}");
        assert_eq!(lasts(80.0, 0.0, 100.0, 0.0).unwrap().1, Some(Sap::Cold));
        let mut world = ward();
        (world.settlers[0].sapped, world.settlers[0].health) = (Some(Sap::Cold), 0.0);
        world.part();
        assert_eq!(world.fallen[0].cause, "болезнь и холод");
    }

    #[test]
    fn people_hurry_to_a_fading_patient() {
        let pull = |sapped: Option<crate::Sap>| {
            let mut world = ward();
            let s = &mut world.settlers[0];
            (s.gut, s.hunger, s.sapped) = (60.0, 90.0, sapped);
            let mut options = Vec::new();
            world.weigh_nursing(1, &mut options);
            options.into_iter().map(|o| o.1).fold(0.0, f32::max)
        };
        assert!(pull(Some(crate::Sap::Hunger)) > pull(None) && pull(None) > 0.0);
    }

    #[test]
    fn the_sick_turn_to_whoever_cured_most_even_by_an_empty_herb() {
        use crate::{Ail, Cure, Herb, Remedy};
        let mut world = ward();
        let healer = world.settlers[1].id;
        let empty = Herb::ALL.into_iter().find(|&h| h != world.healing(Ail::Belly)).unwrap();
        let cure = Cure { remedy: Remedy::Herb(empty), ail: Ail::Belly, mashed: false, by: healer, until: 0 };
        for _ in 0..3 {
            world.cure_over(0, cure, true);
            world.tend_healers();
        }
        assert_eq!((world.settlers[0].healer, world.settlers[1].heals), (Some(healer), true));
        assert_eq!((world.settlers[1].healer, world.patients_of(healer)), (None, 1));
        // Лекарь даёт то, во что верит, а больной только просит.
        world.settlers[0].physic.credos.clear();
        world.settlers[0].gut = 60.0;
        *world.stock_mut(Item::Herb(empty)) = 2;
        until(&mut world, 3_000, "лекарь помог", |w| {
            w.settlers[0].physic.cure.is_some_and(|c| c.by == healer)
        });
        assert!(world.stats.pleas > 0);
        assert_eq!(world.settlers[0].treated(), Some((Remedy::Herb(empty), Ail::Belly)));
        // Подвёл раз, другой, третий — и к нему больше не ходят.
        for _ in 0..6 {
            world.cure_over(0, cure, false);
            world.tend_healers();
        }
        assert_eq!((world.settlers[0].healer, world.settlers[1].heals), (None, false));
    }

    #[test]
    fn a_healer_asked_for_help_may_try_an_unknown_herb() {
        use crate::{Ail, Herb, Remedy};
        let mut world = ward();
        *world.stock_mut(Item::Herb(Herb::Fuzzy)) = 1;
        world.settlers[0].gut = 60.0;
        let offers = |world: &World| {
            let mut options = Vec::new();
            world.weigh_cures(1, &mut options);
            options.first().map(|o| o.0)
        };
        assert_eq!(offers(&world), None, "без просьбы на другом не пробуют");
        let (id, healer) = (world.settlers[0].id, world.settlers[1].id);
        assert!(world.complain(0, healer));
        assert_eq!(offers(&world), Some(Goal::Cure(id, Ail::Belly, Remedy::Herb(Herb::Fuzzy))));
        world.settlers[0].healer = Some(healer);
        let mut own = Vec::new();
        world.weigh_cures(0, &mut own);
        assert!(own.is_empty(), "пока ждёт лекаря, сам не пробует");
    }

    #[test]
    fn illnesses_add_up_but_never_past_the_limit() {
        let ill = |gut: f32, cold: f32, fester: f32| {
            let mut world = ward();
            let s = &mut world.settlers[0];
            (s.gut, s.cold) = (gut, cold);
            s.wound.insert(Default::default()).fester = fester;
            s.illness()
        };
        let (one, two, all) = (ill(50.0, 0.0, 0.0), ill(50.0, 50.0, 0.0), ill(50.0, 50.0, 50.0));
        assert!((one - 50.0).abs() < 0.01 && (two - 75.0).abs() < 0.01 && (all - 87.5).abs() < 0.01);
        assert!(ill(100.0, 100.0, 100.0) <= 100.0);
        assert_eq!(ill(0.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn a_healer_treats_every_illness_one_at_a_time() {
        use crate::{Ail, Herb, Remedy};
        let mut world = practice();
        let (id, healer) = (world.settlers[0].id, world.settlers[1].id);
        world.settlers[0].healer = Some(healer);
        (world.settlers[0].gut, world.settlers[0].cold) = (50.0, 80.0);
        let offer = |world: &World| {
            let mut options = Vec::new();
            world.weigh_cures(1, &mut options);
            assert!(options.len() <= 1, "за раз одна болезнь: {options:?}");
            options.first().map(|o| o.0)
        };
        *world.stock_mut(Item::Herb(Herb::Round)) = 4;
        let belly = Goal::Cure(id, Ail::Belly, Remedy::Herb(Herb::Round));
        assert_eq!(offer(&world), Some(belly), "от кашля средства не знает, но живот вылечит");
        world.believe(1, Remedy::Herb(Herb::Star), Ail::Cough, true);
        *world.stock_mut(Item::Herb(Herb::Star)) = 4;
        assert!(world.complain(0, healer));
        assert_eq!(offer(&world), Some(Goal::Cure(id, Ail::Cough, Remedy::Herb(Herb::Star))), "сперва худшее");
        // Пока лечат одно, за другое не берутся.
        let cure = crate::Cure {
            remedy: Remedy::Herb(Herb::Star),
            ail: Ail::Cough,
            mashed: false,
            by: healer,
            until: u64::MAX,
        };
        world.settlers[0].physic.cure = Some(cure);
        assert_eq!(offer(&world), None);
        // Кашель прошёл не скоро, но просить заново не нужно.
        world.tick += 5_000;
        world.settlers[0].cold = 0.0;
        world.cure_over(0, cure, true);
        assert!(world.pleads(&world.settlers[0], healer));
        assert_eq!(offer(&world), Some(belly));
        world.settlers[0].gut = 0.0;
        world.cure_over(0, crate::Cure { ail: Ail::Belly, ..cure }, true);
        assert!(!world.pleads(&world.settlers[0], healer), "всё прошло — просьба закрыта");
    }

    /// Палата, где второй прослыл лекарем и верит в круглолистную траву от живота.
    fn practice() -> World {
        use crate::{Ail, Herb, Remedy};
        let mut world = ward();
        world.settlers[1].heals = true;
        world.believe(1, Remedy::Herb(Herb::Round), Ail::Belly, true);
        world.settlers[1].physic.credos[0].faith = 0.8;
        world
    }

    fn days(world: &World, i: usize) -> Vec<Goal> {
        let mut options = Vec::new();
        world.weigh_days(i, &mut options);
        options.into_iter().map(|o| o.0).collect()
    }

    #[test]
    fn a_healer_puts_herbs_by_and_hangs_them_only_after_learning_how() {
        use crate::Herb;
        for wise in [false, true] {
            let mut world = practice();
            // Вешать сушить догадываются не сразу, поэтому в первом случае догадку не ждут.
            if wise {
                world.settlers[1].realize(Truth::HerbsKeep, Source::Seen);
            }
            assert!(days(&world, 1).is_empty(), "травы рядом нет");
            let spot = Hex::new(1, 1);
            let tile = world.tiles.get_mut(&spot).unwrap();
            (tile.sprig, tile.growth) = (Some(Herb::Round), GROWTH_MAX);
            tile.soils = vec![crate::soil::Cube { matter: Matter::Turf, grade: 1 }];
            assert!(days(&world, 0).is_empty(), "готовится только лекарь");
            assert_eq!(days(&world, 1), [Goal::PutBy(Herb::Round)]);
            world.settlers[1].goal = Goal::PutBy(Herb::Round);
            let plan = world.plan(&world.settlers[1], Goal::PutBy(Herb::Round)).unwrap();
            let place = if wise { crate::plan::Into::Line } else { crate::plan::Into::Stock };
            assert!(
                matches!(plan.back(), Some(Action::Put(Item::Herb(Herb::Round), _, to)) if *to == place),
                "{plan:?}"
            );
            until(&mut world, 3_000, "трава дома", |w| w.herbs(Herb::Round) > 0 || !w.sheaves().is_empty());
            assert_eq!(world.stats.hung > 0, wise);
        }
    }

    #[test]
    fn a_hung_bunch_dries_by_the_fire_and_never_withers() {
        use crate::{Ail, Herb, Remedy};
        let mut world = practice();
        world.lamps[0].fuel = 0.0;
        assert!(!world.hang_herb(1, Herb::Round, 2), "без огня не сушат");
        world.lamps[0].fuel = 25.0;
        assert!(world.hang_herb(1, Herb::Round, 2));
        *world.stock_mut(Item::Herb(Herb::Star)) = 20;
        for _ in 0..60_000 {
            world.tick += 1;
            world.spoil();
        }
        assert!(world.sheaves().is_empty());
        assert_eq!((world.stock(Item::Sheaf(Herb::Round)), world.stock(Item::Herb(Herb::Star))), (2, 0));
        assert_eq!((world.stats.withered, world.hanging().len()), (20, 1));
        // Сушёная лечит, как свежая.
        world.settlers[0].gut = 60.0;
        world.settlers[1].goal = Goal::Idle;
        until(&mut world, 3_000, "лечение сушёной травой", |w| {
            w.settlers[0].treated() == Some((Remedy::Herb(Herb::Round), Ail::Belly))
        });
        assert_eq!(world.stock(Item::Herb(Herb::Round)), 0);
    }

    #[test]
    fn withered_herbs_teach_those_who_needed_them() {
        let mut world = practice();
        world.settlers[0].pos = Hex::new(9, 0);
        world.settlers[1].pos = Hex::new(1, 0);
        world.settlers[1].realize(Truth::Dries, Source::Seen);
        world.herbs_withered(1);
        assert!(world.settlers[1].holds(Truth::HerbsKeep), "кто сушил плоды, догадается сразу");
        let mut world = practice();
        for s in &mut world.settlers {
            s.pos = Hex::new(1, 0);
        }
        let mut n = 0;
        while !world.settlers[1].holds(Truth::HerbsKeep) {
            world.tick += 50;
            world.herbs_withered(1);
            n += 1;
            assert!(n < 60);
        }
        let mut world = ward();
        (0..60).for_each(|_| world.herbs_withered(1));
        assert!(!world.settlers.iter().any(|s| s.holds(Truth::HerbsKeep)), "кому трава не нужна, тому всё равно");
    }

    #[test]
    fn a_healer_shows_the_herb_to_someone_who_never_heard_of_it() {
        use crate::{Ail, Herb, Remedy};
        let mut world = practice();
        let remedy = Remedy::Herb(Herb::Round);
        assert!(days(&world, 1).is_empty(), "показать нечего");
        *world.stock_mut(Item::Sheaf(Herb::Round)) = 4;
        world.settlers[1].realize(Truth::HerbsKeep, Source::Seen);
        let id = world.settlers[0].id;
        assert_eq!(days(&world, 1), [Goal::Show(id, Herb::Round, Ail::Belly)]);
        until(&mut world, 6_000, "урок", |w| w.stats.shown > 0);
        // Показанному верят больше, чем рассказанному.
        assert!((world.settlers[0].credits(remedy, Ail::Belly) - 0.64).abs() < 0.01);
        assert!(world.settlers[0].holds(Truth::HerbsKeep));
        assert!(!days(&world, 1).iter().any(|g| matches!(g, Goal::Show(..))), "второй раз не учат");
    }
}
