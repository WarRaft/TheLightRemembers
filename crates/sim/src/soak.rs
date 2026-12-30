//! Замочить. Плод, который не разжевать или который горчит, кладут в туесок с водой у костра и ждут.
//!
//! Твёрдый размокает, хотя и не всякий: какая доля поддастся, решает мир. Из горького и вредного вода
//! вымывает дурное, а заодно и часть сладости, поэтому хороший плод мочить незачем. Забытое в воде закисает.
//!
//! Мысль приходит на досуге тому, у кого такой плод лежит без толку. А бывает, что плод сам упал с ветки
//! в воду, и видно, что из этого вышло. Что вода уносит горечь, узнают только на вкус: надо помнить, каким был сырой.
//! Волокно и кору мочат в том же туеске, см. `supple.rs`.

use crate::fruit::{Prep, State};
use crate::larder::BARK;
use crate::lore::Truth;
use crate::odds::Law;
use crate::plan::{Fact, Into};
use crate::sense::{Scent, nasty};
use crate::supple::Stuff;
use crate::{Action, Food, Fruit, Goal, Hex, Item, Kind, Settler, Terrain, World};

/// Насколько лучше должен стать вкус, чтобы это заметить.
const BETTER: f32 = 0.15;

/// Больше коры впрок не носят.
const BARK_KEPT: u32 = 4;
/// Сколько туесков стоит у костра: один под плоды, другой под волокно и кору. Второй ставят, только когда первый занят.
const TUBS: usize = 2;

/// Туесок с водой у костра.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tub {
    /// Что в нём мокнет и сколько.
    pub load: Option<(Item, u32)>,
    /// Сколько уже мокнет: с 1 пора вынимать.
    pub done: f32,
    /// С какой стороны от огня стоит.
    pub slot: u8,
}

impl Tub {
    /// Вынули или раскисло: остаётся туесок с водой.
    pub(crate) fn clear(&mut self) {
        (self.load, self.done) = (None, 0.0);
    }

    fn fill(&mut self, item: Item, n: u32) {
        (self.load, self.done) = (Some((item, n)), 0.0);
    }

    /// Мокнут ли в нём плоды и какие.
    pub fn fruit(&self) -> Option<(Fruit, u32)> {
        self.load.and_then(|(item, n)| if let Item::Fruit(f) = item { Some((f, n)) } else { None })
    }
}

impl World {
    pub fn tubs(&self) -> &[Tub] {
        &self.yard.tubs
    }

    /// Стоит ли у костра туесок с водой, в котором ещё ничего не мокнет.
    pub(crate) fn empty_tub(&self) -> bool {
        self.yard.tubs.iter().any(|t| t.load.is_none())
    }

    /// Мокнут ли уже плоды.
    fn fruit_soaking(&self) -> bool {
        self.yard.tubs.iter().any(|t| t.fruit().is_some())
    }

    /// Плоды, которые пора вынимать.
    fn fruit_ready(&self) -> Option<(usize, Fruit, u32)> {
        let ready = |(k, t): (usize, &Tub)| t.fruit().filter(|_| t.done >= 1.0).map(|(f, n)| (k, f, n));
        self.yard.tubs.iter().enumerate().find_map(ready)
    }

    /// Мокнет само, огонь для этого не нужен. А забытое закисает.
    pub(crate) fn steep(&mut self) {
        for k in 0..self.yard.tubs.len() {
            self.steep_tub(k);
        }
    }

    fn steep_tub(&mut self, k: usize) {
        let Some((item, n)) = self.yard.tubs[k].load else { return };
        let span = match item {
            Item::Fruit(f) => self.law_of(Law::Soaks, f.kind.index() as i64),
            _ => self.law(Stuff::of(item).map_or(Law::Soaks, Stuff::soaks)),
        };
        let sours = self.law(Law::SoakSours);
        let tub = &mut self.yard.tubs[k];
        tub.done += 1.0 / span;
        if tub.done < sours {
            return;
        }
        let Item::Fruit(fruit) = item else {
            tub.clear();
            self.stats.mush += 1;
            return self.log(format!("Забытое в воде раскисло: {}", item.label()));
        };
        if fruit.state != State::Rotten {
            tub.load = Some((Item::Fruit(Fruit { state: State::Rotten, ..fruit }), n));
            self.stats.soured_wet += n;
            self.log("Плоды, забытые в воде, закисли".into());
        }
    }

    /// Лежат ли рядом упавшие в воду плоды: на ветке твёрдые, а здесь размякли.
    pub(crate) fn fallen_in_water(&self, pos: Hex) -> bool {
        let ripe = |h: &Hex| {
            let crop = self.tiles.get(h)?.harvest().filter(|c| c.perennial())?;
            (!self.savour(Food::raw(crop.kind)).edible && self.savour(Food::soaked(crop.kind)).edible).then_some(())
        };
        let wet = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water);
        ripe(&pos).is_some() && pos.neighbors().iter().any(wet)
    }

    /// Чем плох сырой плод такого вида и какое знание говорит, что вода поможет.
    fn trouble(&self, s: &Settler, kind: Kind) -> Option<Truth> {
        let foul = s.belief(Food::raw(kind)).is_some_and(|b| nasty(&b.savour));
        let reeks = s.scent(kind) == Some(Scent::Acrid) && s.holds(Truth::NoseWarns) && s.holds(Truth::Leaches);
        match () {
            _ if self.too_tough(s, kind) => Some(Truth::Softens),
            _ if foul || reeks => Some(Truth::Leaches),
            _ => None,
        }
    }

    /// Стоит ли такой плод мочить. `Some(true)` — знает, что выйдет, `Some(false)` — только гадает.
    fn worth_soaking(&self, s: &Settler, kind: Kind) -> Option<bool> {
        let trouble = self.trouble(s, kind)?;
        let Some(known) = s.belief(Food::soaked(kind)) else { return Some(s.holds(trouble)) };
        let (raw, soaked) = (self.esteem(s, Food::raw(kind)), self.esteem(s, Food::soaked(kind)));
        (known.savour.edible && soaked > raw.max(0.0)).then_some(true)
    }

    /// Чего стоит такой плод, если его замочить. `None` — мочить незачем или неизвестно, выйдет ли что.
    pub(crate) fn soak_hope(&self, s: &Settler, kind: Kind) -> Option<f32> {
        self.worth_soaking(s, kind).filter(|&sure| sure).map(|_| self.esteem(s, Food::soaked(kind)))
    }

    /// Что замочить и сколько, и знает ли человек, что из этого выйдет.
    fn fruit_to_soak(&self, s: &Settler) -> Option<(Item, u32, bool)> {
        // Туесок и вода в руках не мешают: за плодом очередь дойдёт потом.
        let held = s.carry.filter(|c| matches!(c.0, Item::Fruit(_)));
        let worth = |item: Item| {
            let Item::Fruit(f) = item else { return None };
            let n = held.map_or_else(|| self.stock(item), |_| s.carried(item)).min(item.fits(2));
            let sound = matches!(f.state, State::Fresh | State::Wilted) && n > 0;
            // Жирное пойдёт на масло.
            let spoken = s.holds(Truth::Press) && s.knows_fat(f.kind);
            let sure = (sound && !spoken).then(|| self.worth_soaking(s, f.kind)).flatten()?;
            Some((item, n, sure))
        };
        Item::foods().filter_map(worth).max_by_key(|x| (x.2, self.stock(x.0)))
    }

    /// Сколько коры можно пустить на туески и короб: один кусок оставляют тому, кто собрался вырезать знак.
    pub(crate) fn spare_bark(&self) -> u32 {
        let writes = |o: &Settler| o.holds(Truth::Writing) && self.note_from(o).is_some();
        self.stock(BARK).saturating_sub(self.kin().any(writes) as u32)
    }

    /// Сколько коры человек держал бы у костра. Чем больше ей знают применений, тем больше запас.
    pub(crate) fn bark_to_keep(&self, s: &Settler) -> u32 {
        let any = |truths: &[Truth]| truths.iter().any(|&t| s.holds(t)) as u32;
        let signs = 2 * any(&[Truth::Writing]);
        let water = any(&[Truth::Softens, Truth::Leaches, Truth::SuppleFiber]);
        let wraps = any(&[Truth::LidKeeps]) + any(&[Truth::SuppleBark]) + any(&[Truth::BarkLasts]);
        (signs + water + wraps).min(BARK_KEPT)
    }

    /// Во что налить воду, чтобы замочить: туесок так у костра и останется.
    pub(crate) fn tub_vessel(&self, s: &Settler) -> Option<Item> {
        match self.vessel(s)? {
            BARK if s.carried(BARK) == 0 && self.spare_bark() == 0 => {
                (self.stock(Item::Cane) > 0).then_some(Item::Cane)
            }
            vessel => Some(vessel),
        }
    }

    /// Есть ли в чём мочить: вода уже стоит у костра или её есть чем и откуда принести.
    pub(crate) fn soak_from(&self, s: &Settler) -> Option<Option<Hex>> {
        match () {
            _ if self.empty_tub() => Some(None),
            _ if self.yard.tubs.len() >= TUBS || self.tub_vessel(s).is_none() => None,
            _ => self.water_for(s).map(|w| Some(w.0)),
        }
    }

    fn may_soak(&self, i: usize, sure: bool) -> Option<Goal> {
        let s = &self.settlers[i];
        let free = s.carry.is_none() && s.torch == 0 && !self.is_high();
        if !free || self.fruit_soaking() || self.others_after(i, |g| matches!(g, Goal::Soak(_) | Goal::Steep(..))) > 0.0
        {
            return None;
        }
        let from = self.soak_from(s)?;
        self.fruit_to_soak(s).filter(|x| x.2 == sure).map(|_| Goal::Soak(from))
    }

    /// Какая доля плодов в запасе лежит без толку: не разжевать или противно.
    fn useless(&self, s: &Settler) -> f32 {
        let (mut idle, mut all) = (0.0, 0.0);
        for item in Item::foods() {
            let Item::Fruit(f) = item else { continue };
            if self.stock(item) == 0 || !matches!(f.state, State::Fresh | State::Wilted) {
                continue;
            }
            let much = self.stock(item) as f32 * f.size.portion();
            all += much;
            idle += if self.trouble(s, f.kind).is_some() { much } else { 0.0 };
        }
        if all > 0.0 { idle / all } else { 0.0 }
    }

    /// Пока не знают, что выйдет, мочат на досуге, и тем охотнее, чем больше еды лежит без толку.
    /// А кому есть нечего, тому не до досуга: попробует и так.
    fn soak_on_a_guess(&self, i: usize) -> Option<(Goal, f32)> {
        let goal = self.may_soak(i, false)?;
        let s = &self.settlers[i];
        let need = 0.25 * self.useless(s);
        let hungry = s.hunger > 40.0 && self.meals_for(s) <= 0.0;
        if hungry { Some((goal, 0.25 + need)) } else { s.leisure(self.tick).map(|l| (goal, l + need)) }
    }

    pub(crate) fn weigh_soak(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Soak(_) | Goal::Unsoak) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || s.torch > 0 || self.is_high() {
            return;
        }
        if self.fruit_ready().is_some() && self.others_after(i, |g| g == Goal::Unsoak) == 0.0 {
            options.push((Goal::Unsoak, 0.42));
        }
        options.extend(self.soak_on_a_guess(i));
        if let Some(goal) = self.may_soak(i, true) {
            // Когда есть больше нечего, это уже не прихоть. А есть горшок — твёрдое проще сварить.
            let hungry = s.hunger > 40.0 && self.meals_for(s) <= 0.0;
            options.push((
                goal,
                if hungry {
                    0.55
                } else if self.crock().is_some() {
                    0.28
                } else {
                    0.34
                },
            ));
        }
    }

    /// Чем кончается каждое из этих дел.
    pub(crate) fn soak_steps(&self, s: &Settler, goal: Goal) -> Option<Vec<Fact>> {
        let done = Fact::Done;
        if goal == Goal::Unsoak {
            let (_, fruit, n) = self.fruit_ready()?;
            let fruit = if fruit.state == State::Rotten { fruit } else { Fruit { state: State::Soaked, ..fruit } };
            let item = Item::Fruit(fruit);
            // Вынув, тут же пробуют: иначе не узнать, вышло ли что.
            let taste = fruit.state == State::Soaked && !s.tasted(Food::soaked(fruit.kind));
            let taste = taste.then_some(done(Action::Eat(item)));
            return Some([done(Action::Unsoak(fruit, n))].into_iter().chain(taste).collect());
        }
        let Goal::Soak(from) = goal else { return None };
        if self.fruit_soaking() {
            return None;
        }
        let (item, n, _) = self.fruit_to_soak(s)?;
        let mut steps = self.water_steps(s, from)?;
        steps.push(done(Action::Put(item, n, Into::Tub)));
        Some(steps)
    }

    /// Поставить у костра туесок с водой, если свободного там ещё нет.
    pub(crate) fn water_steps(&self, s: &Settler, from: Option<Hex>) -> Option<Vec<Fact>> {
        let pour = Fact::Done(Action::Put(Item::Water, 1, Into::Tub));
        Some(match from {
            _ if self.empty_tub() => vec![],
            _ if s.carried(Item::Water) > 0 => vec![pour],
            _ => vec![Fact::Done(Action::Scoop(self.tub_vessel(s)?, from?)), pour],
        })
    }

    /// Поставить туесок с водой или опустить в него плоды, волокно, кору.
    pub(crate) fn immerse(&mut self, i: usize, item: Item, n: u32) -> bool {
        let empty = self.yard.tubs.iter().position(|t| t.load.is_none());
        match (item, empty) {
            (Item::Water, None) if self.yard.tubs.len() < TUBS => {
                self.stats.second_tubs += !self.yard.tubs.is_empty() as u32;
                let slot = self.yard.tubs.iter().any(|t| t.slot == 0) as u8;
                self.yard.tubs.push(Tub { slot, ..Tub::default() });
            }
            (Item::Fruit(f), Some(k)) if matches!(f.state, State::Fresh | State::Wilted) => {
                self.yard.tubs[k].fill(item, n);
                self.stats.soaked += n;
                self.settlers[i].speech = Some(("Пусть полежит в воде", self.tick + 40));
            }
            (_, Some(k)) if Stuff::of(item).is_some() => {
                self.yard.tubs[k].fill(item, n);
                self.stats.wetted += 1;
                self.settlers[i].speech = Some(("Пусть размокнет", self.tick + 40));
            }
            _ => return false,
        }
        true
    }

    /// Вынуть. Размяк ли твёрдый, чувствуют пальцы, а воду выплёскивают.
    pub(crate) fn unsoak(&mut self, i: usize, fruit: Fruit, n: u32) -> bool {
        let Some((k, wet, have)) = self.fruit_ready() else { return false };
        let same = (wet.kind, wet.size, have) == (fruit.kind, fruit.size, n)
            && (wet.state == State::Rotten) == (fruit.state == State::Rotten);
        if !same || self.settlers[i].carry.is_some() {
            return false;
        }
        self.yard.tubs.remove(k);
        self.settlers[i].carry = Some((Item::Fruit(fruit), n));
        self.settlers[i].rinse_hands();
        let until = self.tick + 50;
        if fruit.state == State::Rotten {
            self.settlers[i].speech = Some(("Фу, закисло… Забыли!", until));
            return true;
        }
        self.stats.steeped += n;
        let hard = |food| !self.savour(food).edible;
        let line = match (hard(Food::raw(fruit.kind)), hard(Food::soaked(fruit.kind))) {
            (true, false) => {
                self.witness(i, Truth::Softens);
                "Размяк! Был твёрдый, а размяк!"
            }
            (true, true) => "Всё такой же твёрдый…",
            _ => "Вода-то какая стала!",
        };
        self.settlers[i].speech = Some((line, until));
        true
    }

    /// Впервые съел замоченное. Кто помнит, каким был сырой, сравнит.
    pub(crate) fn heed_soak(&mut self, i: usize, kind: Kind) {
        let now = *self.savour(Food { kind, prep: Prep::Soaked });
        let s = &self.settlers[i];
        let Some(raw) = s.belief(Food::raw(kind)).map(|b| b.savour).filter(|r| nasty(r) && now.edible) else { return };
        let better = (now.taste - raw.taste).max(now.force - raw.force) > BETTER;
        if !better || s.holds(Truth::Leaches) {
            return;
        }
        self.witness(i, Truth::Leaches);
        self.settlers[i].speech = Some(("Горечь-то в воду ушла!", self.tick + 50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruit::{STARVING, Size};
    use crate::lore::{Belief, Source};
    use crate::settler::Trait;

    fn learnt(world: &World, food: Food) -> Belief {
        Belief { food, savour: *world.savour(food), told_by: None, sure: true, carved: false }
    }

    /// Мир, где нашёлся такой плод. Он лежит у огня, а сырым его уже пробовали.
    fn with(fits: impl Fn(&World, Kind) -> bool) -> (World, Fruit) {
        for seed in 1..300 {
            let mut world = World::new(seed);
            let Some(kind) = Kind::all().find(|&k| fits(&world, k)) else { continue };
            for item in Item::foods() {
                *world.stock_mut(item) = 0;
            }
            let fruit = Fruit { kind, size: Size::Plain, state: State::Fresh };
            *world.stock_mut(Item::Fruit(fruit)) = 6;
            let raw = learnt(&world, Food::raw(kind));
            let s = &mut world.settlers[0];
            (s.pos, s.carry, s.torch, s.hunger) = (Hex::new(1, 0), None, 0, 50.0);
            (s.traits, s.lore) = ([Trait::Curious, Trait::Brave], vec![raw]);
            s.truths.retain(|t| !matches!(t.0, Truth::Softens | Truth::Leaches | Truth::Press));
            return (world, fruit);
        }
        panic!("такого плода нет ни в одном мире");
    }

    fn yielding(w: &World, k: Kind) -> bool {
        !w.savour(Food::raw(k)).edible && w.savour(Food::soaked(k)).edible
    }

    fn bitter(w: &World, k: Kind) -> bool {
        let raw = w.savour(Food::raw(k));
        raw.edible && raw.taste < -0.6
    }

    /// Опустить плоды и дождаться.
    fn soak(world: &mut World, fruit: Fruit) -> Fruit {
        assert!(!world.immerse(0, Item::Fruit(fruit), 2), "без воды не мочат");
        assert!(world.immerse(0, Item::Water, 1) && world.immerse(0, Item::Fruit(fruit), 2));
        let wet = Fruit { state: State::Soaked, ..fruit };
        assert!(!world.unsoak(0, wet, 2), "рано");
        while world.yard.tubs[0].done < 1.0 {
            world.steep();
        }
        wet
    }

    #[test]
    fn water_softens_many_and_carries_the_bitterness_away() {
        let (mut soft, mut hard) = (0, 0);
        for seed in 0..60 {
            let world = World::new(seed);
            for kind in Kind::all() {
                let (raw, wet) = (world.savour(Food::raw(kind)), world.savour(Food::soaked(kind)));
                if !raw.edible {
                    *if wet.edible { &mut soft } else { &mut hard } += 1;
                    continue;
                }
                assert!(wet.edible && wet.taste.abs() <= raw.taste.abs() && wet.force.abs() <= raw.force.abs());
                assert!(raw.taste > -0.35 || wet.taste > raw.taste + 0.1);
            }
        }
        assert!(soft > hard && hard > 0, "{soft} {hard}");
    }

    #[test]
    fn a_hard_fruit_softens_and_becomes_food() {
        let (mut world, fruit) = with(yielding);
        world.settlers[0].hunger = STARVING + 5.0;
        assert!(!world.would_eat(&world.settlers[0], Item::Fruit(fruit)), "сырым не разжевать, хоть умирай");
        let wet = soak(&mut world, fruit);
        assert!(world.unsoak(0, wet, 2));
        assert!(world.settlers[0].holds(Truth::Softens) && world.yard.tubs.is_empty());
        assert_eq!(world.settlers[0].carried(Item::Fruit(wet)), 2);
        assert!(world.would_eat(&world.settlers[0], Item::Fruit(wet)));
        world.ingest(0, Item::Fruit(wet));
        assert!(world.settlers[0].hunger < STARVING + 5.0);
        // Замоченное для людей другая еда: о сыром они своего мнения не меняют.
        assert!(world.settlers[0].tasted(Food::soaked(fruit.kind)));
        assert!(!world.settlers[0].belief(Food::raw(fruit.kind)).unwrap().savour.edible);
    }

    #[test]
    fn only_one_who_remembers_the_raw_taste_learns_that_bitterness_leaves() {
        let (mut world, fruit) = with(bitter);
        let wet = soak(&mut world, fruit);
        assert!(world.unsoak(0, wet, 2));
        assert!(!world.settlers[0].holds(Truth::Leaches), "на глаз горечи не видно");
        world.settlers.truncate(1);
        let mut other = world.settlers[0].clone();
        world.ingest(0, Item::Fruit(wet));
        assert!(world.settlers[0].holds(Truth::Leaches));
        other.lore.clear();
        world.settlers[0] = other;
        world.ingest(0, Item::Fruit(wet));
        assert!(!world.settlers[0].holds(Truth::Leaches), "сравнить не с чем");
    }

    #[test]
    fn the_idea_needs_a_useless_fruit_and_the_plan_brings_the_water_first() {
        let (mut world, fruit) = with(yielding);
        world.yard.tubs = vec![Tub::default()];
        // Есть больше нечего: пробуют и наугад, а сытый — только на досуге.
        assert!(world.soak_on_a_guess(0).is_some_and(|x| x.0 == Goal::Soak(None) && x.1 > 0.4));
        let mut options = Vec::new();
        world.settlers[0].realize(Truth::Softens, Source::Seen);
        world.weigh_soak(0, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Soak(None)) && world.soak_on_a_guess(0).is_none());
        let plan = world.plan(&world.settlers[0], Goal::Soak(None)).unwrap();
        assert_eq!(plan.back(), Some(&Action::Put(Item::Fruit(fruit), 2, Into::Tub)), "{plan:?}");
        // Воды у костра нет: сперва за ней с туеском.
        world.yard.tubs.clear();
        let bark = Item::Wood(crate::Cut::Bark);
        world.settlers[0].carry = Some((bark, 1));
        let river = Hex::new(2, 0);
        world.tiles.get_mut(&river).unwrap().terrain = Terrain::Water;
        let plan: Vec<Action> = world.plan(&world.settlers[0], Goal::Soak(Some(river))).unwrap().into();
        let at = |a| plan.iter().position(|x| *x == a).unwrap_or_else(|| panic!("{plan:?}"));
        let pour = at(Action::Put(Item::Water, 1, Into::Tub));
        assert!(at(Action::Scoop(bark, river)) < pour);
        assert!(pour < at(Action::Put(Item::Fruit(fruit), 2, Into::Tub)));
        // Сладкий и мягкий мочить незачем.
        let (world, _) = with(|w, k| w.savour(Food::raw(k)).edible && !nasty(w.savour(Food::raw(k))));
        assert!(world.fruit_to_soak(&world.settlers[0]).is_none());
    }

    #[test]
    fn the_fresh_result_is_tasted_and_the_forgotten_one_sours() {
        let (mut world, fruit) = with(yielding);
        let wet = soak(&mut world, fruit);
        let plan = world.plan(&world.settlers[0], Goal::Unsoak).unwrap();
        assert_eq!(plan.back(), Some(&Action::Eat(Item::Fruit(wet))), "{plan:?}");
        while world.stats.soured_wet == 0 {
            world.steep();
        }
        let sour = Fruit { state: State::Rotten, ..fruit };
        assert!(!world.unsoak(0, wet, 2) && world.unsoak(0, sour, 2));
        assert!(!world.settlers[0].holds(Truth::Softens));
    }

    #[test]
    fn a_fruit_fallen_from_the_branch_into_water_gives_the_hint() {
        let (mut world, fruit) = with(yielding);
        let (tree, pool) = (Hex::new(2, 0), Hex::new(3, 0));
        let crop = crate::fruit::Crop { kind: fruit.kind, place: crate::fruit::Place::Tree, left: [0, 3, 0] };
        let tile = world.tiles.get_mut(&tree).unwrap();
        (tile.terrain, tile.crop, tile.growth) = (Terrain::Tree, Some(crop), crate::world::GROWTH_MAX);
        for h in tree.neighbors() {
            if let Some(t) = world.tiles.get_mut(&h) {
                t.terrain = Terrain::Grass;
            }
        }
        assert!(!world.fallen_in_water(tree));
        world.tiles.get_mut(&pool).unwrap().terrain = Terrain::Water;
        assert!(world.fallen_in_water(tree));
        world.settlers[0].pos = tree;
        for _ in 0..3_000 {
            world.tick += 1;
            world.stumble(0);
        }
        assert!(world.settlers[0].holds(Truth::Softens));
    }
}
