//! Размочить волокно и кору. Сухая верёвка на изгибе лопается, сухая кора трескается, а полежавшие в воде гнутся.
//!
//! Из мокрого волокна верёвку вьют прямо у туеска, и дело спорится. Пока такая верёвка не просохла, она ложится
//! плотно, поэтому первый удачный топор и открывает секрет обвязки: мокрое было под рукой не случайно.
//! Из мокрой коры сгибают короб за спину, и плодов за раз уносят больше. Короб рассыхается, и нужен новый.
//!
//! Мысль приходит от того, что видели: лопнула сухая верёвка, размок твёрдый плод, трава у самой воды
//! гнётся и не ломается. На пустом месте мочить не станет никто.

use crate::act::ROPE_FIBER;
use crate::craft::{Aspect, Craft};
use crate::larder::BARK;
use crate::lore::Truth;
use crate::odds::Law;
use crate::plan::{Fact, Into};
use crate::{Action, Goal, Hex, Item, Settler, Terrain, Tool, Tub, World, lore::Thing};

pub(crate) const PLY_TICKS: u32 = 70;
pub(crate) const BEND_TICKS: u32 = 110;

/// Что ещё, кроме плодов, кладут в воду.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Fiber,
    Bark,
}

impl Stuff {
    pub const ALL: [Stuff; 2] = [Stuff::Fiber, Stuff::Bark];

    pub fn of(item: Item) -> Option<Stuff> {
        Self::ALL.into_iter().find(|s| s.load().0 == item)
    }

    /// Сколько кладут за раз: на верёвку или на короб.
    pub(crate) fn load(self) -> (Item, u32) {
        match self {
            Stuff::Fiber => (Item::Fiber, ROPE_FIBER),
            Stuff::Bark => (BARK, 1),
        }
    }

    pub(crate) fn truth(self) -> Truth {
        match self {
            Stuff::Fiber => Truth::SuppleFiber,
            Stuff::Bark => Truth::SuppleBark,
        }
    }

    pub(crate) fn soaks(self) -> Law {
        match self {
            Stuff::Fiber => Law::FiberSoaks,
            Stuff::Bark => Law::BarkSoaks,
        }
    }

    /// Умеет ли человек с этим что-то делать хотя бы сухим.
    fn familiar(self, s: &Settler) -> bool {
        s.holds(match self {
            Stuff::Fiber => Truth::Yields(Tool::Hand, Thing::Fiber),
            Stuff::Bark => Truth::Yields(Tool::Flake, Thing::Trunk),
        })
    }

    /// Нужно ли ему то, что из этого выйдет.
    fn wanted(self, s: &Settler) -> bool {
        match self {
            Stuff::Fiber => !s.has_rope,
            Stuff::Bark => s.basket.is_none(),
        }
    }
}

/// Короб за спиной: во сколько раз больше плодов в нём унести и до какого тика он цел.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basket {
    pub holds: f32,
    pub(crate) until: u64,
}

impl Tub {
    /// Размокли ли в нём волокно или кора.
    pub fn supple(&self) -> Option<Stuff> {
        self.load.filter(|_| self.done >= 1.0).and_then(|(item, _)| Stuff::of(item))
    }
}

impl World {
    /// Размокло ли у костра волокно на верёвку: вить из него проще, чем из сухого.
    pub(crate) fn fiber_ready(&self) -> bool {
        self.supple_tub(Stuff::Fiber).is_some()
    }

    /// В каком туеске это уже размокло.
    fn supple_tub(&self, stuff: Stuff) -> Option<usize> {
        self.yard.tubs.iter().position(|t| t.supple() == Some(stuff))
    }

    /// Что из волокна и коры сейчас в воде, готовое или нет.
    fn stuff_soaking(&self) -> Option<Stuff> {
        self.yard.tubs.iter().find_map(|t| Stuff::of(t.load?.0))
    }

    /// Что навело на мысль размочить: лопнувшая сухая верёвка или другое, что в воде уже размякло.
    fn hinted(&self, s: &Settler, stuff: Stuff) -> bool {
        let snapped = s.knacks.iter().any(|k| k.aspect == Aspect::Soak && k.choice == 1);
        let kin = Stuff::ALL.into_iter().any(|o| o != stuff && s.holds(o.truth()));
        s.holds(Truth::Softens) || kin || (stuff == Stuff::Fiber && snapped)
    }

    /// Есть ли что положить и во что. Кора нужна и на короб, и на туесок, если свободного ещё нет.
    fn enough(&self, s: &Settler, stuff: Stuff) -> bool {
        let (item, n) = stuff.load();
        let vessel = !self.empty_tub() && self.tub_vessel(s) == Some(item);
        let have = if item == BARK { self.spare_bark() } else { self.stock(item) };
        have >= n + vessel as u32
    }

    /// Нужна ли этому человеку кора: на короб или на туесок, чтобы размочить волокно.
    pub(crate) fn wants_supple(&self, s: &Settler) -> bool {
        let basket = s.holds(Truth::SuppleBark) && s.basket.is_none();
        let dry = s.holds(Truth::SuppleFiber) && !s.has_rope && self.stock(Item::Fiber) >= ROPE_FIBER;
        self.stuff_soaking().is_none() && (basket || (dry && !self.empty_tub() && self.tub_vessel(s).is_none()))
    }

    /// Мокнет ли волокно на верёвку: кто знает, зачем, тот подождёт и сухую вить не станет.
    pub(crate) fn awaits_fiber(&self, s: &Settler) -> bool {
        self.stuff_soaking() == Some(Stuff::Fiber) && s.holds(Truth::SuppleFiber)
    }

    /// Годится ли место у воды, чтобы заметить это без всякого туеска.
    pub(crate) fn supple_by_water(&self, s: &Settler) -> Option<(Truth, &'static str)> {
        let thing = Thing::at(self.tiles.get(&s.pos)?)?;
        let (stuff, line) = match thing {
            Thing::Grass => (Stuff::Fiber, "Мокрая трава гнётся, а сухая ломалась!"),
            Thing::Trunk => (Stuff::Bark, "Кора у воды намокла и гнётся!"),
            _ => return None,
        };
        let wet = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.terrain == Terrain::Water);
        let fits = stuff.familiar(s) && !s.holds(stuff.truth()) && s.pos.neighbors().iter().any(wet);
        fits.then_some((stuff.truth(), line))
    }

    pub(crate) fn weigh_supple(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Steep(..) | Goal::Bend) {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || s.torch > 0 || self.is_high() {
            return;
        }
        // Размокшее ждать не станет: закиснет.
        match self.yard.tubs.iter().find_map(|t| t.supple()) {
            Some(Stuff::Fiber)
                if !s.has_rope && Stuff::Fiber.familiar(s) && self.others_after(i, |g| g == Goal::Twist) == 0.0 =>
            {
                return options.push((Goal::Twist, 0.42));
            }
            Some(Stuff::Bark) if s.basket.is_none() && self.others_after(i, |g| g == Goal::Bend) == 0.0 => {
                return options.push((Goal::Bend, 0.42));
            }
            _ => {}
        }
        let busy = self.others_after(i, |g| matches!(g, Goal::Soak(_) | Goal::Steep(..))) > 0.0;
        if busy || self.stuff_soaking().is_some() {
            return;
        }
        let Some(from) = self.soak_from(s) else { return };
        for stuff in Stuff::ALL {
            if !(stuff.wanted(s) && stuff.familiar(s) && self.enough(s, stuff)) {
                continue;
            }
            let goal = Goal::Steep(stuff, from);
            if s.holds(stuff.truth()) {
                // Положить в воду недолго, а верёвка вечно нужна посреди другого дела: мочат загодя.
                options.push((goal, if stuff == Stuff::Fiber { 0.44 } else { 0.38 }));
            } else if self.hinted(s, stuff) {
                options.extend(s.leisure(self.tick).map(|l| (goal, l + 0.06)));
            }
        }
    }

    pub(crate) fn supple_steps(&self, s: &Settler, goal: Goal) -> Option<Vec<Fact>> {
        let done = Fact::Done;
        let Goal::Steep(stuff, from) = goal else {
            return self.supple_tub(Stuff::Bark).map(|_| vec![done(Action::Bend)]);
        };
        if self.stuff_soaking().is_some() {
            return None;
        }
        let (item, n) = stuff.load();
        let mut steps = self.water_steps(s, from)?;
        steps.push(done(Action::Put(item, n, Into::Tub)));
        Some(steps)
    }

    /// Сколько вить из мокрого: спорится по-разному, как решит мир.
    pub(crate) fn ply_ticks(&self) -> u32 {
        (PLY_TICKS as f32 * self.law(Law::PlyQuick)).round() as u32
    }

    /// Свить верёвку прямо из воды.
    pub(crate) fn ply(&mut self, i: usize) -> bool {
        let Some(k) = self.supple_tub(Stuff::Fiber).filter(|_| !self.settlers[i].has_rope) else { return false };
        self.yard.tubs[k].clear();
        let news = !self.settlers[i].holds(Truth::SuppleFiber);
        self.witness(i, Truth::Yields(Tool::Hand, Thing::Fiber));
        self.witness(i, Truth::SuppleFiber);
        let dries = self.law(Law::RopeDries) as u64;
        let s = &mut self.settlers[i];
        (s.has_rope, s.rope_wet) = (true, self.tick + dries);
        s.rinse_hands();
        if news {
            s.speech = Some(("Мокрая-то вьётся сама!", self.tick + 50));
        }
        self.stats.plied += 1;
        true
    }

    /// Согнуть короб из размокшей коры.
    pub(crate) fn bend(&mut self, i: usize) -> bool {
        let bare = self.settlers[i].basket.is_none();
        let Some(k) = self.supple_tub(Stuff::Bark).filter(|_| bare) else { return false };
        self.yard.tubs[k].clear();
        self.witness(i, Truth::SuppleBark);
        let basket = Basket { holds: self.law(Law::BasketHolds), until: self.tick + self.law(Law::BasketLasts) as u64 };
        let s = &mut self.settlers[i];
        s.basket = Some(basket);
        s.rinse_hands();
        s.speech = Some(("Гнётся! Будет короб за спину", self.tick + 50));
        let name = s.name;
        self.stats.baskets += 1;
        self.log(format!("{name}: из мокрой коры согнут короб"));
        true
    }

    /// Рассохшийся короб разваливается.
    pub(crate) fn wear_baskets(&mut self) {
        for i in 0..self.settlers.len() {
            let s = &mut self.settlers[i];
            if s.basket.is_some_and(|b| b.until <= self.tick) {
                s.basket = None;
                s.speech = Some(("Короб рассохся и треснул…", self.tick + 50));
            }
        }
    }

    /// Мокрой ли верёвкой сейчас вяжут: такая ложится верно, даже если вяжущий о том не знает.
    pub(crate) fn binds_wet(&self, s: &Settler, aspect: Aspect) -> bool {
        aspect == Aspect::Soak && Craft::Binding.aspects().contains(&aspect) && s.rope_wet > self.tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruit::{Fruit, Kind, Size, State};
    use crate::lore::Source;
    use crate::settler::Trait;

    fn yard() -> World {
        let mut world = World::new(7);
        world.settlers.truncate(1);
        world.yard.tubs = vec![Tub::default()];
        let s = &mut world.settlers[0];
        (s.pos, s.carry, s.torch, s.has_rope) = (Hex::new(1, 0), None, 0, false);
        s.traits = [Trait::Curious, Trait::Brave];
        s.realize(Truth::Yields(Tool::Hand, Thing::Fiber), Source::Seen);
        s.realize(Truth::Yields(Tool::Flake, Thing::Trunk), Source::Seen);
        s.truths.retain(|t| !matches!(t.0, Truth::SuppleFiber | Truth::SuppleBark | Truth::Softens));
        *world.stock_mut(Item::Fiber) = 20;
        world.yard.woodpile[crate::Cut::Bark as usize][0] = 3;
        world
    }

    fn soaked(world: &mut World, stuff: Stuff) {
        let (item, n) = stuff.load();
        assert!(world.immerse(0, item, n));
        assert!(!world.ply(0) && !world.bend(0), "рано");
        while world.yard.tubs[0].done < 1.0 {
            world.steep();
        }
    }

    fn steeps(world: &World) -> Vec<Stuff> {
        let mut options = Vec::new();
        world.weigh_supple(0, &mut options);
        let stuff = options.iter().filter_map(|o| if let Goal::Steep(x, _) = o.0 { Some(x) } else { None });
        stuff.collect()
    }

    #[test]
    fn nobody_soaks_without_a_reason_and_a_snapped_rope_is_one() {
        let mut world = yard();
        // Досуг бывает не всякий тик, поэтому смотрят на знающего и на незнающего.
        for tick in 0..200 {
            world.tick = tick * 37;
            assert!(steeps(&world).is_empty(), "повода не было");
        }
        world.settlers[0].retain(Aspect::Soak, 1, Source::Seen, 0, true);
        assert!(world.hinted(&world.settlers[0], Stuff::Fiber) && !world.hinted(&world.settlers[0], Stuff::Bark));
        world.settlers[0].realize(Truth::SuppleFiber, Source::Seen);
        assert!(world.hinted(&world.settlers[0], Stuff::Bark));
        assert!(steeps(&world).contains(&Stuff::Fiber));
        world.settlers[0].has_rope = true;
        assert!(!steeps(&world).contains(&Stuff::Fiber), "верёвка уже есть");
    }

    #[test]
    fn a_wet_rope_is_plied_faster_and_teaches_the_binding() {
        let mut world = yard();
        soaked(&mut world, Stuff::Fiber);
        assert!(world.ply_ticks() < PLY_TICKS);
        let plan = world.plan(&world.settlers[0], Goal::Twist).unwrap();
        assert_eq!(plan.back(), Some(&Action::Ply), "{plan:?}");
        assert!(world.ply(0) && !world.fiber_ready());
        assert!(world.settlers[0].has_rope && world.settlers[0].holds(Truth::SuppleFiber));
        assert!(world.empty_tub(), "вода остаётся");
        world.settlers[0].knacks.clear();
        for tick in 0..60 {
            world.tick = tick;
            assert_eq!(world.hunch_at(0, Aspect::Soak), 0);
        }
        // Просохла — и снова наугад.
        let dry = world.settlers[0].rope_wet;
        assert!((dry..dry + 60).any(|t| {
            world.tick = t;
            world.hunch_at(0, Aspect::Soak) != 0
        }));
    }

    #[test]
    fn soaked_bark_becomes_a_basket_that_holds_more_fruit_until_it_cracks() {
        let mut world = yard();
        let plum = Item::Fruit(Fruit { kind: Kind::all().next().unwrap(), size: Size::Small, state: State::Fresh });
        let bare = world.settlers[0].room(plum);
        soaked(&mut world, Stuff::Bark);
        assert_eq!(world.plan(&world.settlers[0], Goal::Bend).unwrap().back(), Some(&Action::Bend));
        assert!(world.bend(0) && world.settlers[0].holds(Truth::SuppleBark));
        assert!(world.settlers[0].room(plum) > bare);
        assert_eq!(world.settlers[0].room(Item::Pelt), Item::Pelt.fits(2), "мех в короб не кладут");
        world.tick = world.settlers[0].basket.unwrap().until;
        world.wear_baskets();
        assert!(world.settlers[0].basket.is_none() && world.settlers[0].room(plum) == bare);
    }

    #[test]
    fn what_is_forgotten_in_water_turns_to_mush() {
        let mut world = yard();
        soaked(&mut world, Stuff::Bark);
        for _ in 0..20_000 {
            world.steep();
        }
        assert!(world.empty_tub() && world.stats.mush == 1);
    }

    #[test]
    fn a_second_tub_is_set_only_when_the_first_is_taken() {
        let mut world = yard();
        let river = Hex::new(2, 0);
        world.tiles.get_mut(&river).unwrap().terrain = Terrain::Water;
        world.settlers[0].realize(Truth::SuppleFiber, Source::Seen);
        assert!(!world.immerse(0, Item::Water, 1), "первый ещё пуст");
        let plum = Fruit { kind: Kind::all().next().unwrap(), size: Size::Small, state: State::Fresh };
        assert!(world.immerse(0, Item::Fruit(plum), 2));
        // Плоды мокнут, а волокну нужен свой туесок: сперва за водой.
        assert!(steeps(&world).contains(&Stuff::Fiber));
        let plan: Vec<Action> = world.plan(&world.settlers[0], Goal::Steep(Stuff::Fiber, Some(river))).unwrap().into();
        assert!(plan.contains(&Action::Put(Item::Water, 1, Into::Tub)), "{plan:?}");
        assert!(world.immerse(0, Item::Water, 1) && world.immerse(0, Item::Fiber, ROPE_FIBER));
        assert!(!world.immerse(0, Item::Water, 1) && steeps(&world).is_empty(), "третьего не ставят");
        while !world.fiber_ready() {
            world.steep();
        }
        // Верёвку вьют из своего туеска, а плоды вынимают из своего.
        assert!(world.ply(0) && world.yard.tubs[0].fruit().is_some());
        while world.yard.tubs[0].done < 1.0 {
            world.steep();
        }
        assert!(world.unsoak(0, Fruit { state: State::Soaked, ..plum }, 2));
        assert!(world.yard.tubs.len() == 1 && world.empty_tub());
        assert_eq!(world.yard.tubs[0].slot, 1, "второй остался, где стоял");
    }

    #[test]
    fn the_last_bark_is_left_for_the_signs() {
        let mut world = yard();
        world.yard.woodpile[crate::Cut::Bark as usize][0] = 1;
        assert_eq!(world.spare_bark(), 1);
        world.settlers[0].realize(Truth::Writing, Source::Seen);
        assert!(world.note_from(&world.settlers[0]).is_some() && world.spare_bark() == 0);
        assert!(!world.enough(&world.settlers[0], Stuff::Bark));
        // Воду тогда носят в бамбуке.
        (world.yard.tubs, *world.stock_mut(Item::Cane)) = (Vec::new(), 0);
        assert_eq!(world.tub_vessel(&world.settlers[0]), None);
        *world.stock_mut(Item::Cane) = 1;
        assert_eq!(world.tub_vessel(&world.settlers[0]), Some(Item::Cane));
    }

    #[test]
    fn the_plan_fetches_water_and_leaves_bark_for_the_vessel() {
        let mut world = yard();
        world.yard.tubs.clear();
        let river = Hex::new(2, 0);
        world.tiles.get_mut(&river).unwrap().terrain = Terrain::Water;
        let goal = Goal::Steep(Stuff::Bark, Some(river));
        let plan: Vec<Action> = world.plan(&world.settlers[0], goal).unwrap().into();
        assert_eq!(plan.last(), Some(&Action::Put(BARK, 1, Into::Tub)), "{plan:?}");
        assert!(plan.contains(&Action::Put(Item::Water, 1, Into::Tub)), "{plan:?}");
        world.yard.woodpile[crate::Cut::Bark as usize][0] = 1;
        *world.stock_mut(Item::Cane) = 0;
        assert!(!world.enough(&world.settlers[0], Stuff::Bark), "одна кора уйдёт на туесок");
    }
}
