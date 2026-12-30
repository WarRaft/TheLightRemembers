//! Нюх и пальцы. Вещь раскрывается не сразу: одно в ней видно, другое чуют носом, третье узнают на ощупь,
//! и только вкус расскажет остальное.
//!
//! Многое дурное пахнет едко, многое сладкое — сладко, но не всё: какая доля выдаёт себя запахом, решает мир.
//! К чему этот запах, люди сперва не знают. Кто понюхал, съел и пожалел, связывает одно с другим, и дальше
//! нос бережёт его живот. Нюхать перед едой привыкает осторожный и тот, кто уже обжёгся на незнакомом.
//!
//! Растирая, узнают, жирный ли плод и поддастся ли он зубам. Сок красит пальцы, пока его не смоет вода,
//! а растёртая трава пускает сок и лечит вернее.

use crate::fruit::{Hue, Prep, STARVING, Savour, State};
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::Trait;
use crate::{Food, Fruit, Goal, Herb, Item, Kind, Settler, World, noise};

/// Сколько тиков нюхают и сколько растирают.
pub(crate) const SNIFF_TICKS: u32 = 25;
pub(crate) const RUB_TICKS: u32 = 40;
/// С такого вкуса и вреда у плода есть повод пахнуть.
const STRONG: f32 = 0.35;
const HARM: f32 = 0.12;
/// Насколько едкий запах отталкивает сам по себе, а сладкий манит, и насколько — когда уже знают, к чему он.
const REPELS: f32 = 0.25;
const LURES: f32 = 0.10;
const WARNED: f32 = 1.2;
const INVITED: f32 = 0.30;
/// Насколько манит то, что ел зверёк, если ему верят.
const FOLLOWED: f32 = 0.35;

/// Чем пахнет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scent {
    /// Почти ничем.
    Faint,
    Sweet,
    Acrid,
}

/// Что узнали пальцы.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    /// Не раздавить, а значит, и не разжевать.
    pub tough: bool,
    pub oily: bool,
}

/// Что человек знает о сыром плоде, ещё не попробовав.
#[derive(Clone, Copy, Debug)]
pub struct Sense {
    pub kind: Kind,
    pub scent: Option<Scent>,
    pub touch: Option<Touch>,
}

impl Sense {
    /// Одной строкой, для карточки.
    pub fn label(&self) -> String {
        let scent = self.scent.map(|s| match s {
            Scent::Faint => "почти не пахнет",
            Scent::Sweet => "пахнет сладко",
            Scent::Acrid => "пахнет едко",
        });
        let touch = self.touch.map(|t| match (t.tough, t.oily) {
            (true, _) => "твёрдый",
            (_, true) => "жирный",
            _ => "мягкий",
        });
        scent.into_iter().chain(touch).collect::<Vec<_>>().join(", ")
    }
}

/// Что растирали в пальцах.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rub {
    Fruit,
    Herb,
    Char,
}

impl Rub {
    pub(crate) fn of(item: Item) -> Option<Rub> {
        match item {
            Item::Fruit(_) => Some(Rub::Fruit),
            Item::Herb(_) => Some(Rub::Herb),
            Item::Char => Some(Rub::Char),
            _ => None,
        }
    }
}

/// Чем испачканы пальцы.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stain {
    Juice(Hue),
    Sap,
    Soot,
}

fn edible_raw(f: Fruit) -> bool {
    matches!(f.state, State::Fresh | State::Wilted)
}

fn raw(kind: Kind) -> Food {
    Food::raw(kind)
}

/// Вредит или не жуётся: просто горечь не в счёт.
pub(crate) fn harmful(s: &Savour) -> bool {
    !s.edible || s.force < -HARM
}

pub(crate) fn nasty(s: &Savour) -> bool {
    s.edible && (s.force < -HARM || s.taste < -STRONG)
}

impl Settler {
    pub(crate) fn sense(&self, kind: Kind) -> Option<&Sense> {
        self.senses.iter().find(|x| x.kind == kind)
    }

    pub(crate) fn scent(&self, kind: Kind) -> Option<Scent> {
        self.sense(kind).and_then(|x| x.scent)
    }

    pub(crate) fn touch(&self, kind: Kind) -> Option<Touch> {
        self.sense(kind).and_then(|x| x.touch)
    }

    /// Что он учуял и нащупал в плодах, которых ещё не ел сырыми.
    pub fn sensed(&self) -> impl Iterator<Item = &Sense> {
        self.senses.iter().filter(|x| !self.tasted(raw(x.kind)))
    }

    fn sense_mut(&mut self, kind: Kind) -> &mut Sense {
        let at = self.senses.iter().position(|x| x.kind == kind).unwrap_or_else(|| {
            self.senses.push(Sense { kind, scent: None, touch: None });
            self.senses.len() - 1
        });
        &mut self.senses[at]
    }

    /// Обжёгся ли уже на незнакомом: после этого сперва нюхают.
    fn burnt(&self) -> bool {
        self.lore.iter().any(|b| b.told_by.is_none() && b.food.prep == Prep::Raw && nasty(&b.savour))
    }

    /// Понюхает ли это, прежде чем съесть.
    pub(crate) fn sniffs_first(&self, item: Item) -> Option<Fruit> {
        let Item::Fruit(f) = item else { return None };
        let wary = self.is(Trait::Careful) || self.holds(Truth::NoseWarns) || self.burnt();
        let strange = !self.tasted(raw(f.kind)) && self.scent(f.kind).is_none();
        (wary && strange && edible_raw(f) && self.hunger < STARVING).then_some(f)
    }

    /// Видел ли, что это ест зверёк, и верит ли его вкусу.
    pub(crate) fn follows_beast(&self, kind: Kind) -> bool {
        self.holds(Truth::BeastTastes) && self.beast_fare.contains(&kind)
    }

    /// Насколько запах и пример зверька меняют ожидания от сырого плода, которого сам не ел.
    pub(crate) fn whiff(&self, food: Food) -> f32 {
        if food.prep != Prep::Raw || self.tasted(food) {
            return 0.0;
        }
        let fare = if self.follows_beast(food.kind) { FOLLOWED } else { 0.0 };
        fare + match self.scent(food.kind) {
            Some(Scent::Acrid) if self.holds(Truth::NoseWarns) => -WARNED,
            Some(Scent::Acrid) => -REPELS,
            Some(Scent::Sweet) if self.holds(Truth::NoseInvites) => INVITED,
            Some(Scent::Sweet) => LURES,
            _ => 0.0,
        }
    }

    /// Всё уже понюхал, и ничем не пахло.
    #[cfg(test)]
    pub(crate) fn sniff_all(&mut self) {
        Kind::all().for_each(|k| self.sense_mut(k).scent = Some(Scent::Faint));
    }

    /// Вода смывает с пальцев всё.
    pub(crate) fn rinse_hands(&mut self) {
        (self.stain, self.grease) = (None, None);
    }

    /// Пальцы в жиру: блестят, а краска на них становится стойкой.
    pub fn greasy(&self) -> bool {
        self.grease.is_some()
    }

    /// `greasy` — сок жирный: водой его не смоешь с того, к чему он прилип. Жир, что уже был на пальцах, остаётся.
    pub(crate) fn soil_hands(&mut self, stain: Stain, until: u64, greasy: bool) {
        self.stain = Some((stain, until));
        if greasy {
            self.grease = Some(until);
        }
    }
}

impl World {
    /// Чем пахнет сырой плод. Закон мира: дурное и сладкое выдаёт себя запахом не всегда.
    pub(crate) fn smell(&self, kind: Kind) -> Scent {
        let s = self.savour(raw(kind));
        let gives_away = |salt, law| noise::hash01(self.seed ^ salt, kind.index() as i64, 0, 0) < self.law(law);
        match () {
            _ if nasty(s) && gives_away(653, Law::Reeks) => Scent::Acrid,
            _ if s.edible && s.taste > STRONG && gives_away(659, Law::Fragrant) => Scent::Sweet,
            _ => Scent::Faint,
        }
    }

    /// Поднёс к носу. `true` — после этого есть уже не хочется.
    pub(crate) fn sniff(&mut self, i: usize, fruit: Fruit) -> bool {
        let (scent, now) = (self.smell(fruit.kind), self.tick);
        let s = &mut self.settlers[i];
        s.sense_mut(fruit.kind).scent = Some(scent);
        let line = match scent {
            Scent::Faint => "Почти не пахнет",
            Scent::Sweet => "Ммм, сладко пахнет!",
            Scent::Acrid if s.holds(Truth::NoseWarns) => "Едкий! Такое не ем",
            Scent::Acrid => "Фу, в нос шибает!",
        };
        s.speech = Some((line, now + 40));
        if scent != Scent::Faint {
            s.pull_face(fruit.kind, scent == Scent::Sweet, now + 40);
        }
        self.stats.sniffed += 1;
        let spared = scent == Scent::Acrid && !self.would_eat(&self.settlers[i], Item::Fruit(fruit));
        self.stats.spared += (spared && self.settlers[i].goal == Goal::Eat) as u32;
        spared
    }

    /// Съел то, что нюхал: сошёлся ли запах со вкусом.
    pub(crate) fn heed_nose(&mut self, i: usize, kind: Kind) {
        let savour = *self.savour(raw(kind));
        let (truth, line) = match self.settlers[i].scent(kind) {
            Some(Scent::Acrid) if nasty(&savour) => (Truth::NoseWarns, "А ведь нос предупреждал!"),
            Some(Scent::Sweet) if savour.taste > STRONG => (Truth::NoseInvites, "Каким пахло, таким и вышло!"),
            _ => return,
        };
        if self.settlers[i].holds(truth) || !self.dawns(i, Glimpse::Truth(truth), self.odds(Chance::ScentLink)) {
            return;
        }
        self.discover(i, truth, "догадка");
        self.settlers[i].speech = Some((line, self.tick + 50));
    }

    /// Растёр в пальцах то, что в руках. `false` — в руках этого нет.
    pub(crate) fn rub(&mut self, i: usize, item: Item) -> bool {
        let Some(rub) = Rub::of(item).filter(|_| self.settlers[i].carried(item) > 0) else { return false };
        self.stats.rubbed += 1;
        let now = self.tick;
        let mut line = match rub {
            Rub::Fruit => "Мягкий, липкий…",
            Rub::Herb => "Сок так и течёт, и пахнет!",
            Rub::Char => "Пальцы чёрные!",
        };
        let stain = match item {
            Item::Fruit(f) => (f.kind.hue != Hue::White).then_some(Stain::Juice(f.kind.hue)),
            Item::Herb(_) => Some(Stain::Sap),
            _ => Some(Stain::Soot),
        };
        if let Item::Fruit(f) = item {
            let savour = self.savour(raw(f.kind));
            let touch = Touch { tough: !savour.edible, oily: savour.oily && savour.edible };
            self.settlers[i].sense_mut(f.kind).touch = Some(touch);
            if touch.tough {
                // Такой не раздавить: остался цел.
                self.settlers[i].speech = Some(("Твёрдый, не раздавить", now + 40));
                return true;
            }
            line = match f.kind.hue {
                _ if touch.oily => "Жирный! Пальцы блестят",
                Hue::Red => "Пальцы красные!",
                Hue::Orange => "Пальцы рыжие!",
                Hue::Yellow => "Пальцы жёлтые!",
                Hue::Blue => "Пальцы синие!",
                Hue::Violet => "Пальцы лиловые!",
                Hue::White => line,
            };
        }
        let until = now + self.law(Law::StainLasts) as u64;
        let fat = matches!(item, Item::Fruit(f) if self.savour(raw(f.kind)).oily);
        let s = &mut self.settlers[i];
        s.carry = s.carry.filter(|c| c.1 > 1).map(|(k, n)| (k, n - 1));
        if let Some(stain) = stain {
            s.soil_hands(stain, until, fat);
            self.witness(i, Truth::Rubs(rub));
        }
        self.settlers[i].speech = Some((line, now + 50));
        self.wipe_hands(i);
        true
    }

    /// Траву для больного растирают, если знают, что она пускает сок.
    pub(crate) fn mash(&mut self, i: usize) {
        let until = self.tick + self.law(Law::StainLasts) as u64;
        self.settlers[i].soil_hands(Stain::Sap, until, false);
        self.stats.mashed += 1;
    }

    /// Что из запаса хочется понюхать и что — растереть.
    pub(crate) fn curious_of(&self, s: &Settler) -> [Option<Goal>; 2] {
        let strange = |item: Item| match item {
            Item::Fruit(f) if self.stock(item) > 0 && edible_raw(f) && !s.tasted(raw(f.kind)) => Some(f),
            _ => None,
        };
        let fruits = || Item::foods().filter_map(strange);
        let fresh: Vec<Fruit> = fruits().filter(|f| s.scent(f.kind).is_none()).collect();
        let sniff = (!fresh.is_empty()).then(|| Goal::Sniff(fresh[self.whim(s, 71, fresh.len())]));
        // Растёртого уже не съесть: последнее так не тратят.
        let plenty = self.meals() > self.folk() as f32;
        let new = |rub| !s.holds(Truth::Rubs(rub));
        // Пока не знают, что выйдет, мнут и знакомый плод, а потом только тот, которого не ели.
        let odd = |f: &Fruit| (new(Rub::Fruit) || !s.tasted(raw(f.kind))) && s.touch(f.kind).is_none();
        let ripe = Item::foods().filter_map(|item| match item {
            Item::Fruit(f) if self.stock(item) > 0 && edible_raw(f) => Some(f),
            _ => None,
        });
        let whole = ripe.filter(|f| plenty && odd(f)).map(Item::Fruit);
        let herbs = Herb::ALL.into_iter().map(Item::Herb).filter(|&h| new(Rub::Herb) && self.stock(h) > 0);
        let char = [Item::Char].into_iter().filter(|&c| new(Rub::Char) && self.stock(c) > 2);
        let stuff: Vec<Item> = whole.chain(herbs).chain(char).collect();
        let rub = (!stuff.is_empty()).then(|| Goal::Rub(stuff[self.whim(s, 73, stuff.len())]));
        [sniff, rub]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruit::Size;
    use crate::lore::Source;
    use crate::{Action, Ail, Hex, Remedy};

    /// Мир, где есть плод с таким запахом, и он лежит у огня. Первый — любопытный и осторожный.
    fn with(scent: Scent) -> (World, Fruit) {
        for seed in 1..200 {
            let mut world = World::new(seed);
            let Some(kind) = Kind::all().find(|&k| world.smell(k) == scent && world.savour(raw(k)).edible) else {
                continue;
            };
            world.enlighten();
            let fruit = Fruit { kind, size: Size::Plain, state: State::Fresh };
            *world.stock_mut(Item::Fruit(fruit)) = 30;
            let s = &mut world.settlers[0];
            (s.pos, s.carry, s.torch, s.hunger) = (Hex::new(1, 0), None, 0, 50.0);
            (s.traits, s.lore, s.senses) = ([Trait::Curious, Trait::Careful], Vec::new(), Vec::new());
            s.truths.retain(|t| !matches!(t.0, Truth::NoseWarns | Truth::NoseInvites | Truth::Rubs(_)));
            return (world, fruit);
        }
        panic!("такого запаха нет ни в одном мире");
    }

    fn learn(world: &mut World, kind: Kind) {
        let mut n = 0;
        while !world.settlers[0].holds(Truth::NoseWarns) && !world.settlers[0].holds(Truth::NoseInvites) {
            world.tick += 1;
            world.heed_nose(0, kind);
            n += 1;
            assert!(n < 60, "так и не связал запах со вкусом");
        }
    }

    #[test]
    fn a_smell_never_lies_but_often_keeps_silent() {
        let (mut told, mut silent) = (0, 0);
        for seed in 0..60 {
            let world = World::new(seed);
            for kind in Kind::all() {
                let savour = world.savour(raw(kind));
                match world.smell(kind) {
                    Scent::Acrid => assert!(nasty(savour)),
                    Scent::Sweet => assert!(savour.edible && savour.taste > STRONG),
                    Scent::Faint => silent += nasty(savour) as u32,
                }
                told += (world.smell(kind) == Scent::Acrid) as u32;
            }
        }
        assert!(told > silent && silent > 0, "{told} {silent}");
    }

    #[test]
    fn the_careful_and_the_burnt_sniff_before_eating() {
        let (mut world, fruit) = with(Scent::Acrid);
        let item = Item::Fruit(fruit);
        assert_eq!(world.settlers[0].sniffs_first(item), Some(fruit));
        let plan: Vec<Action> = {
            // Других плодов нет: выбирать не из чего.
            for k in Item::foods().filter(|&k| k != item) {
                *world.stock_mut(k) = 0;
            }
            world.plan(&world.settlers[0], Goal::Eat).unwrap().into()
        };
        let at = |a| plan.iter().position(|x| *x == a).unwrap_or_else(|| panic!("{plan:?}"));
        assert!(at(Action::Sniff(fruit)) < at(Action::Eat(item)));
        world.settlers[0].traits = [Trait::Curious, Trait::Brave];
        assert_eq!(world.settlers[0].sniffs_first(item), None, "беспечный ест так");
        let bad = Kind::all().find(|&k| k != fruit.kind && nasty(world.savour(raw(k)))).unwrap();
        world.ingest(0, Item::Fruit(Fruit { kind: bad, ..fruit }));
        assert_eq!(world.settlers[0].sniffs_first(item), Some(fruit), "обжёгся — теперь нюхает");
        world.settlers[0].hunger = 99.0;
        assert_eq!(world.settlers[0].sniffs_first(item), None, "голодному не до того");
    }

    #[test]
    fn an_acrid_smell_warns_only_those_who_learnt_its_meaning() {
        let (mut world, fruit) = with(Scent::Acrid);
        let (item, food) = (Item::Fruit(fruit), raw(fruit.kind));
        let before = world.esteem(&world.settlers[0], food);
        world.sniff(0, fruit);
        let after = world.esteem(&world.settlers[0], food);
        assert!(after < before);
        learn(&mut world, fruit.kind);
        assert!(world.settlers[0].holds(Truth::NoseWarns));
        assert!(!world.would_eat(&world.settlers[0], item));
        assert!(world.sniff(0, fruit), "учуял — и раздумал");
        world.settlers[0].hunger = 99.0;
        assert!(world.would_eat(&world.settlers[0], item), "с голоду съест и такое");
    }

    #[test]
    fn a_sweet_smell_lures() {
        let (mut world, fruit) = with(Scent::Sweet);
        let before = world.esteem(&world.settlers[0], raw(fruit.kind));
        assert!(!world.sniff(0, fruit));
        assert!(world.esteem(&world.settlers[0], raw(fruit.kind)) > before);
        learn(&mut world, fruit.kind);
        assert!(world.settlers[0].holds(Truth::NoseInvites));
    }

    #[test]
    fn rubbing_tells_the_fat_and_the_tough_and_water_washes_the_juice_off() {
        let (mut fat, mut tough) = (false, false);
        for seed in 1..40 {
            let mut world = World::new(seed);
            for kind in Kind::all() {
                let savour = *world.savour(raw(kind));
                let fruit = Item::Fruit(Fruit { kind, size: Size::Plain, state: State::Fresh });
                let s = &mut world.settlers[0];
                (s.carry, s.stain) = (Some((fruit, 1)), None);
                (s.lore, s.senses) = (Vec::new(), Vec::new());
                assert!(world.rub(0, fruit));
                let s = &world.settlers[0];
                if !savour.edible {
                    tough = true;
                    assert!(s.carried(fruit) == 1 && s.stain.is_none() && !world.would_eat(s, fruit));
                    continue;
                }
                fat |= savour.oily;
                assert_eq!((s.carried(fruit), s.knows_fat(kind)), (0, savour.oily));
                assert_eq!(s.stain.is_some(), kind.hue != Hue::White);
                world.settlers[0].rinse_hands();
                assert!(world.settlers[0].stain.is_none());
            }
        }
        assert!(fat && tough);
    }

    #[test]
    fn a_rubbed_herb_helps_sooner() {
        let mut world = World::new(1);
        let herb = world.healing(Ail::Belly);
        world.settlers[0].gut = 60.0;
        world.settlers[0].traits = [Trait::Curious, Trait::Careful];
        let mut eases = Vec::new();
        for wise in [false, true] {
            if wise {
                world.settlers[0].realize(Truth::Rubs(Rub::Herb), Source::Seen);
            }
            (world.settlers[0].carry, world.settlers[0].physic.cure) = (Some((Item::Herb(herb), 1)), None);
            let (id, mut work) = (world.settlers[0].id, 0);
            while world.administer(0, id, Ail::Belly, Remedy::Herb(herb), &mut work) == Some(false) {}
            assert_eq!(world.settlers[0].stain.is_some(), wise, "пальцы в соку");
            eases.push(world.eases(0, Ail::Belly));
        }
        assert!(eases[1] > eases[0] && eases[0] > 1.0, "{eases:?}");
    }

    #[test]
    fn left_with_strange_things_people_sniff_and_rub_them() {
        let (mut world, fruit) = with(Scent::Faint);
        // Масло и лампа тут ни при чём: они отвлекли бы от незнакомого.
        for s in &mut world.settlers {
            s.truths.retain(|t| !matches!(t.0, Truth::FatBurns | Truth::Press | Truth::Lamp));
        }
        for _ in 0..12_000 {
            world.settlers.iter_mut().for_each(|s| (s.hunger, s.idea_at) = (10.0, 0));
            *world.stock_mut(Item::Fruit(fruit)) = 30;
            world.lamps[0].fuel = 40.0;
            world.tick();
            if world.stats.sniffed > 0 && world.stats.rubbed > 0 {
                return;
            }
        }
        panic!("{} {}", world.stats.sniffed, world.stats.rubbed);
    }
}
