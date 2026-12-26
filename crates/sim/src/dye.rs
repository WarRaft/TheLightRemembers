//! Краски. Руки пачкает работа: нарезанный плод, сорванная трава, уголь. Испачканные пальцы оставляют след на всём,
//! чего коснутся. Кто это заметил, метит вещи нарочно.
//!
//! У каждого свой знак, и берётся он от любимого дела. Кто расписывает первым, повторяет его трижды.
//! Следующий берёт узор, который видит у себя во дворе, и вписывает свой знак на место повтора. Так узор двора
//! складывается сам, и в нём остаются люди, даже когда их уже нет. А на новом дворе знак того, кто остался
//! у старого огня, сменяют своим, и узоры расходятся.
//!
//! Краска не вечна: сок выцветает, уголь держится дольше, а с лица всё смывает вода.

use crate::fruit::{Hue, State};
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::plan::{Fact, Into};
use crate::sense::{Rub, Stain};
use crate::{Action, Deed, Food, Goal, Herb, Item, Pursuit, Settler, Wear, World};

/// Сколько тиков расписывают.
pub(crate) const PAINT_TICKS: u32 = 120;
/// Как часто краска выцветает на глаз.
const CHECK: u64 = 100;
/// С какого расстояния видно, что рисуют.
const SIGHT: u32 = 4;
const FEELING_TICKS: u64 = 1_500;

/// Знак, которым человек метит вещи.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Notches,
    Ring,
    Wave,
    Cross,
    Dots,
    Arch,
    Zigzag,
    Twig,
    Star,
}

impl Mark {
    pub const ALL: [Mark; 9] = [
        Mark::Notches,
        Mark::Ring,
        Mark::Wave,
        Mark::Cross,
        Mark::Dots,
        Mark::Arch,
        Mark::Zigzag,
        Mark::Twig,
        Mark::Star,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mark::Notches => "зарубки",
            Mark::Ring => "кольцо",
            Mark::Wave => "волна",
            Mark::Cross => "крест",
            Mark::Dots => "точки",
            Mark::Arch => "дуга",
            Mark::Zigzag => "зигзаг",
            Mark::Twig => "веточка",
            Mark::Star => "звезда",
        }
    }

    /// Рисуют то, что чаще всего перед глазами.
    fn of(pursuit: Pursuit) -> Mark {
        match pursuit {
            // След топора, ягода, пар над горшком.
            Pursuit::Wood => Mark::Notches,
            Pursuit::Forage => Mark::Ring,
            Pursuit::Cooking => Mark::Wave,
            // Связанные палки, искры опытов, двое рядом.
            Pursuit::Making => Mark::Cross,
            Pursuit::Trials => Mark::Dots,
            Pursuit::Company => Mark::Arch,
            Pursuit::Leisure => Mark::Zigzag,
            Pursuit::Records => Mark::Twig,
            // Чужой огонь вдали.
            Pursuit::Roaming => Mark::Star,
        }
    }
}

/// Узор: три знака подряд, и чей каждый из них.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motif(pub [(Mark, u32); 3]);

impl Motif {
    fn has(&self, id: u32) -> bool {
        self.0.iter().any(|m| m.1 == id)
    }

    /// Место, где тот же человек уже повторился.
    fn repeat(&self) -> Option<usize> {
        (0..3).rev().find(|&k| self.0[..k].iter().any(|m| m.1 == self.0[k].1))
    }
}

/// Краска на вещи или на коже.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// `None` — случайный отпечаток.
    pub motif: Option<Motif>,
    pub stain: Stain,
    /// Сколько тиков ещё продержится и сколько держалась бы новая.
    left: u64,
    whole: u64,
    /// Когда нанесли.
    since: u64,
}

impl Paint {
    /// 1 — свежая, 0 — выцвела.
    pub fn strength(&self) -> f32 {
        self.left as f32 / self.whole.max(1) as f32
    }

    fn fade(paint: &mut Option<Paint>) {
        *paint = paint.and_then(|p| Some(Paint { left: p.left.checked_sub(CHECK).filter(|&l| l > 0)?, ..p }));
    }
}

/// Что расписывают.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Canvas {
    Pot,
    Shirt,
    Face,
}

impl Canvas {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Canvas::Pot => "горшок",
            Canvas::Shirt => "рубаху",
            Canvas::Face => "лицо",
        }
    }
}

impl Settler {
    /// Чем подпишется: любимым делом, а если такой знак в узоре уже есть, то следующим по душе.
    fn mark_for(&self, motif: Option<&Motif>) -> Mark {
        let free = |m: &Mark| motif.is_none_or(|x| x.0.iter().all(|y| y.0 != *m));
        let [first, second] = self.leanings().map(Mark::of);
        [first, second].into_iter().chain(Mark::ALL).find(free).unwrap_or(first)
    }

    pub(crate) fn shirt_paint(&self) -> Option<&Paint> {
        self.wears(Wear::Shirt).and_then(|g| g.paint.as_ref())
    }

    /// С лица краску смывает вода.
    pub(crate) fn rinse_face(&mut self) {
        self.paint = None;
    }
}

impl World {
    // --- след ---

    fn paint(&self, motif: Option<Motif>, stain: Stain, canvas: Canvas) -> Paint {
        // Отпечаток жиже узора: сходит так же скоро, как с кожи.
        let thin = canvas == Canvas::Face || motif.is_none();
        let base = if thin { Law::StainLasts } else { Law::PaintLasts };
        let soot = if stain == Stain::Soot { self.law(Law::SootHolds) } else { 1.0 };
        let whole = (self.law(base) * soot) as u64;
        Paint { motif, stain, left: whole, whole, since: self.tick }
    }

    fn painted(&self, s: &Settler, canvas: Canvas) -> Option<Paint> {
        match canvas {
            Canvas::Pot => self.pot_paint(),
            Canvas::Shirt => s.shirt_paint().copied(),
            Canvas::Face => s.paint,
        }
    }

    /// Нанести краску. `false` — не на что.
    fn apply(&mut self, i: usize, canvas: Canvas, paint: Paint) -> bool {
        match canvas {
            Canvas::Pot => return self.paint_pot(paint),
            Canvas::Shirt => {
                let shirt = self.settlers[i].garments.iter_mut().find(|g| g.kind == Wear::Shirt);
                let Some(shirt) = shirt else { return false };
                shirt.paint = Some(paint);
            }
            Canvas::Face => self.settlers[i].paint = Some(paint),
        }
        true
    }

    /// Коснулся вещи грязными пальцами: остаётся отпечаток, а расписанного он не портит.
    fn touch_with_stain(&mut self, i: usize, canvas: Canvas) {
        let Some((stain, _)) = self.settlers[i].stain else { return };
        if self.painted(&self.settlers[i], canvas).is_some() {
            return;
        }
        let print = self.paint(None, stain, canvas);
        if !self.apply(i, canvas, print) {
            return;
        }
        self.stats.prints += 1;
        if self.settlers[i].holds(Truth::Marks)
            || !self.dawns(i, Glimpse::Truth(Truth::Marks), self.odds(Chance::PrintSeen))
        {
            return;
        }
        self.discover(i, Truth::Marks, "наблюдение");
        // Глядя на след, понимают и то, чем испачкались.
        let source = match stain {
            Stain::Juice(_) => Rub::Fruit,
            Stain::Sap => Rub::Herb,
            Stain::Soot => Rub::Char,
        };
        self.discover(i, Truth::Rubs(source), "наблюдение");
        let line = match canvas {
            Canvas::Pot => "Ой, на горшке мои пальцы!",
            Canvas::Shirt => "Рука отпечаталась. А красиво!",
            Canvas::Face => "На лице след? И правда!",
        };
        self.settlers[i].speech = Some((line, self.tick + 50));
    }

    /// Работа пачкает руки: сок от нарезанного и раздавленного, зелень от сорванной травы, сажа от угля.
    pub(crate) fn dirty_hands(&mut self, i: usize, action: Action) {
        let stain = match action {
            Action::Put(Item::Fruit(f), _, Into::Pot | Into::Rack | Into::Vat) | Action::Press(f, _) => {
                let soft = self.savour(Food::raw(f.kind)).edible && f.kind.hue != Hue::White;
                soft.then_some(Stain::Juice(f.kind.hue))
            }
            Action::Cull(..) => Some(Stain::Sap),
            Action::Unearth(_) | Action::Put(Item::Char, ..) => Some(Stain::Soot),
            _ => None,
        };
        let Some(stain) = stain else { return };
        let until = self.tick + self.law(Law::StainLasts) as u64;
        self.settlers[i].soil_hands(stain, until);
        // У горшка след останется на горшке, а в остальных делах руку вытирают о себя.
        if !matches!(action, Action::Put(_, _, Into::Pot)) {
            self.wipe_hands(i);
        }
    }

    /// Растёр в пальцах и вытер руку о себя. Кто красит нарочно, тот не вытирает.
    pub(crate) fn wipe_hands(&mut self, i: usize) {
        if matches!(self.settlers[i].goal, Goal::Paint(_)) || self.settlers[i].stain.is_none() {
            return;
        }
        let shirt = self.settlers[i].wears(Wear::Shirt).is_some();
        self.touch_with_stain(i, if shirt { Canvas::Shirt } else { Canvas::Face });
    }

    /// Взялся за горшок. Грязная рука оставит след, а расписной горшок и варить веселее.
    pub(crate) fn handle_pot(&mut self, i: usize, action: Action) {
        if !matches!(action, Action::Cook | Action::Boil | Action::Put(_, _, Into::Pot)) {
            return;
        }
        self.touch_with_stain(i, Canvas::Pot);
        if self.pot_paint().is_some_and(|p| p.motif.is_some()) {
            self.settlers[i].feel(("расписной горшок", 3.0), self.tick + FEELING_TICKS);
        }
    }

    /// Краски выцветают.
    pub(crate) fn fade_paint(&mut self) {
        if !self.tick.is_multiple_of(CHECK) {
            return;
        }
        for s in &mut self.settlers {
            Paint::fade(&mut s.paint);
            s.garments.iter_mut().for_each(|g| Paint::fade(&mut g.paint));
        }
        self.at_every_fire(|w| w.each_pot_paint(Paint::fade));
    }

    // --- узор ---

    /// Узор, который сейчас в ходу у этого огня: самый свежий на горшке и на рубахах, а если всё выцвело — по памяти.
    fn motif_here(&self, s: &Settler) -> Option<Motif> {
        let worn = self.settlers.iter().filter(|o| o.hearth == s.hearth);
        let worn = worn.flat_map(|o| o.paint.into_iter().chain(o.shirt_paint().copied()));
        let seen = worn.chain(self.pot_paint()).filter_map(|p| Some((p.since, p.motif?)));
        seen.max_by_key(|x| x.0).map(|x| x.1).or(s.motif)
    }

    /// Какой узор выйдет из-под этой руки.
    pub(crate) fn next_motif(&self, s: &Settler) -> Motif {
        let Some(mut m) = self.motif_here(s) else { return Motif([(s.mark_for(None), s.id); 3]) };
        if m.has(s.id) {
            return m;
        }
        // Знак живого, который ушёл к другому огню, сменяют. Знак умершего берегут.
        let left = |id: u32| self.person(id).is_some_and(|o| o.hearth != s.hearth);
        if let Some(k) = m.repeat().or_else(|| m.0.iter().position(|x| left(x.1))) {
            m.0[k] = (s.mark_for(Some(&m)), s.id);
        }
        m
    }

    /// Узор двора словами: знак и чей он.
    pub fn motif_label(&self, motif: &Motif) -> String {
        let mut all: Vec<String> = Vec::new();
        for (mark, id) in motif.0 {
            let one = format!("{} ({})", mark.label(), self.name_of(id).unwrap_or("кто-то"));
            if !all.contains(&one) {
                all.push(one);
            }
        }
        all.join(", ")
    }

    // --- замысел ---

    /// Чем красить: тем, про что знают, что оно пачкает, и чего не жалко.
    fn pigment(&self, s: &Settler) -> Option<Item> {
        if let Some((item, _)) = s.carry {
            return Rub::of(item).map(|_| item);
        }
        let plenty = self.meals() > 1.3 * self.folk() as f32;
        let juicy = |item: &Item| {
            let Item::Fruit(f) = *item else { return false };
            let food = Food::raw(f.kind);
            // Твёрдый не раздавить, и это уже знают на зуб или на ощупь.
            let soft = s.touch(f.kind).is_some_and(|t| !t.tough) || s.belief(food).is_some_and(|b| b.savour.edible);
            matches!(f.state, State::Fresh | State::Wilted) && f.kind.hue != Hue::White && soft && self.stock(*item) > 0
        };
        // Вкусного жалко: на краску идёт то, что едят хуже всего.
        let taste = |item: &Item| item.food().map_or(0.0, |f| self.esteem(s, f));
        let fruit = Item::foods()
            .filter(|i| plenty && s.holds(Truth::Rubs(Rub::Fruit)) && juicy(i))
            .min_by(|a, b| taste(a).total_cmp(&taste(b)));
        let herb =
            Herb::ALL.into_iter().map(Item::Herb).find(|&h| s.holds(Truth::Rubs(Rub::Herb)) && self.stock(h) > 1);
        let char = Some(Item::Char).filter(|&c| s.holds(Truth::Rubs(Rub::Char)) && self.stock(c) > 2);
        let all: Vec<Item> = fruit.into_iter().chain(herb).chain(char).collect();
        (!all.is_empty()).then(|| all[self.whim(s, 89, all.len())])
    }

    /// Что ещё не расписано: сперва общее, потом своё. Лицо красят, когда на душе легко.
    fn blank(&self, s: &Settler) -> Option<Canvas> {
        let bare = |c: &Canvas| self.painted(s, *c).is_none_or(|p| p.motif.is_none());
        let pot = self.crock().is_some().then_some(Canvas::Pot);
        let shirt = s.wears(Wear::Shirt).map(|_| Canvas::Shirt);
        let face = (s.mood() > 65.0).then_some(Canvas::Face);
        [pot, shirt, face].into_iter().flatten().find(bare)
    }

    pub(crate) fn weigh_paint(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Paint(_)) {
            return options.push((s.goal, 0.6));
        }
        let free = s.carry.is_none() && s.torch == 0 && !self.is_high() && !self.fire_is_dying();
        if !free || !s.holds(Truth::Marks) || self.others_after(i, |g| matches!(g, Goal::Paint(_))) > 0.0 {
            return;
        }
        let Some(canvas) = self.blank(s).filter(|_| s.stain.is_some() || self.pigment(s).is_some()) else { return };
        // Случайный след просится, чтобы его дорисовали, а пальцы уже в краске.
        let print = self.painted(s, canvas).is_some() || s.stain.is_some();
        let bonus = if print { 0.12 } else { 0.05 };
        options.extend(s.leisure(self.tick).map(|l| (Goal::Paint(canvas), l + bonus)));
    }

    pub(crate) fn paint_steps(&self, s: &Settler, canvas: Canvas) -> Option<Vec<Fact>> {
        let rub = match s.stain {
            Some(_) => None,
            None => Some(Action::Rub(self.pigment(s)?)),
        };
        Some(rub.into_iter().chain([Action::Paint(canvas)]).map(Fact::Done).collect())
    }

    /// Расписать. Узор запоминают все, кто это видел у своего огня.
    pub(crate) fn adorn(&mut self, i: usize, canvas: Canvas) -> bool {
        let Some((stain, _)) = self.settlers[i].stain else { return false };
        let motif = self.next_motif(&self.settlers[i]);
        let paint = self.paint(Some(motif), stain, canvas);
        if !self.apply(i, canvas, paint) {
            return false;
        }
        let s = &self.settlers[i];
        let (now, pos, hearth, name) = (self.tick, s.pos, s.hearth, s.name);
        let news = s.motif != Some(motif);
        for s in self.settlers.iter_mut().filter(|o| o.hearth == hearth) {
            if s.pos.distance(pos) <= SIGHT && !s.asleep() {
                s.motif = Some(motif);
            }
        }
        let s = &mut self.settlers[i];
        s.motif = Some(motif);
        s.feel(("узор своей рукой", 6.0), now + FEELING_TICKS);
        s.speech = Some((if news { "А это мой знак!" } else { "Вот так, по-нашему" }, now + 50));
        s.muse(now);
        self.stats.painted += 1;
        if news {
            self.stats.motifs += 1;
            self.log(format!("{name}: узор двора — {}", self.motif_label(&motif)));
        }
        if canvas == Canvas::Pot {
            self.deed(i, Deed::Adorn, None);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lore::Source;
    use crate::settler::Trait;
    use crate::{Fruit, Hex};

    /// Двор с горшком, где все у огня и знают, что сок оставляет след.
    fn yard() -> World {
        let mut world = World::new(7);
        world.give_crock();
        for s in &mut world.settlers {
            (s.pos, s.carry, s.torch, s.hunger, s.paint, s.motif) = (Hex::new(1, 0), None, 0, 10.0, None, None);
            s.traits = [Trait::Curious, Trait::Brave];
            s.garments.iter_mut().for_each(|g| g.paint = None);
            s.realize(Truth::Marks, Source::Seen);
        }
        world
    }

    fn stain(world: &mut World, i: usize) {
        world.settlers[i].stain = Some((Stain::Soot, u64::MAX));
    }

    #[test]
    fn a_dirty_hand_leaves_a_print_and_in_time_it_is_noticed() {
        let mut world = yard();
        world.settlers.iter_mut().for_each(|s| s.truths.retain(|t| t.0 != Truth::Marks));
        world.handle_pot(0, Action::Cook);
        assert!(world.pot_paint().is_none(), "чистые руки следа не оставляют");
        stain(&mut world, 0);
        let mut n = 0;
        while !world.settlers[0].holds(Truth::Marks) {
            world.tick += 1;
            world.each_pot_paint(|p| *p = None);
            world.handle_pot(0, Action::Cook);
            assert!(world.pot_paint().is_some_and(|p| p.motif.is_none()));
            n += 1;
            assert!(n < 100);
        }
    }

    #[test]
    fn work_colours_the_hands() {
        let mut world = yard();
        let soft = |w: &World, k: &crate::Kind| k.hue != Hue::White && w.savour(Food::raw(*k)).edible;
        let kind = crate::Kind::all().find(|k| soft(&world, k)).unwrap();
        let fruit = Fruit { kind, size: crate::fruit::Size::Plain, state: State::Fresh };
        world.dirty_hands(0, Action::Put(Item::Fruit(fruit), 1, Into::Stock));
        assert!(world.settlers[0].stain.is_none(), "целый плод рук не красит");
        world.dirty_hands(0, Action::Put(Item::Fruit(fruit), 1, Into::Rack));
        assert_eq!(world.settlers[0].stain.map(|s| s.0), Some(Stain::Juice(kind.hue)));
        let canvas = if world.settlers[0].wears(Wear::Shirt).is_some() { Canvas::Shirt } else { Canvas::Face };
        assert!(world.painted(&world.settlers[0], canvas).is_some_and(|p| p.motif.is_none()), "вытер о себя");
        world.dirty_hands(0, Action::Unearth(Hex::new(2, 0)));
        assert_eq!(world.settlers[0].stain.map(|s| s.0), Some(Stain::Soot));
    }

    #[test]
    fn the_pattern_gathers_the_marks_of_those_who_paint() {
        let mut world = yard();
        while world.settlers.len() < 4 {
            let id = world.fresh_id();
            let mut s = Settler::new(7, id, Hex::new(1, 0));
            s.torch = 0;
            world.settlers.push(s);
        }
        let ids: Vec<u32> = world.settlers.iter().map(|s| s.id).collect();
        for i in 0..4 {
            stain(&mut world, i);
            world.tick += 1;
            assert!(world.adorn(i, Canvas::Pot));
        }
        let m = world.pot_paint().unwrap().motif.unwrap();
        let mut authors = m.0.map(|x| x.1);
        authors.sort();
        assert_eq!(authors[..], ids[..3], "места хватило первым троим, четвёртый перенял как есть");
        assert!(m.0[0].0 != m.0[1].0 && m.0[1].0 != m.0[2].0 && m.0[0].0 != m.0[2].0);
        assert!(world.settlers.iter().all(|s| s.motif == Some(m)), "все были рядом и запомнили");
        // Ушёл к другому огню — знак сменят. Умер — сберегут.
        world.settlers[0].hearth = Hex::new(30, 0);
        let next = world.next_motif(&world.settlers[3]);
        assert!(!next.has(ids[0]) && next.has(ids[3]) && next.has(ids[1]) && next.has(ids[2]));
        world.settlers.remove(0);
        assert_eq!(world.next_motif(&world.settlers[2]), m);
    }

    #[test]
    fn juice_fades_soot_holds_and_water_washes_the_face() {
        let mut world = yard();
        let whole = |w: &World, stain| w.paint(None, stain, Canvas::Pot).whole;
        assert!(whole(&world, Stain::Soot) > whole(&world, Stain::Sap));
        stain(&mut world, 0);
        assert!(world.adorn(0, Canvas::Pot) && world.adorn(0, Canvas::Face));
        world.settlers[0].rinse_face();
        assert!(world.settlers[0].paint.is_none() && world.pot_paint().is_some());
        let whole = world.pot_paint().unwrap().whole;
        world.tick = 0;
        for _ in 0..=whole / CHECK {
            world.tick += CHECK;
            world.fade_paint();
        }
        assert!(world.pot_paint().is_none());
        assert!(world.settlers[0].motif.is_some(), "краска сошла, а узор помнят");
    }

    #[test]
    fn the_plan_rubs_the_least_loved_fruit_and_then_paints() {
        let mut world = yard();
        for item in Item::foods().chain(Herb::ALL.map(Item::Herb)).chain([Item::Char]) {
            *world.stock_mut(item) = 0;
        }
        let good = |w: &World, k: &crate::Kind| k.hue != Hue::White && w.savour(Food::raw(*k)).edible;
        let kinds: Vec<_> = crate::Kind::all().filter(|k| good(&world, k)).take(2).collect();
        for s in &mut world.settlers {
            s.realize(Truth::Rubs(Rub::Fruit), Source::Seen);
        }
        for &kind in &kinds {
            let fruit = Fruit { kind, size: crate::fruit::Size::Plain, state: State::Fresh };
            *world.stock_mut(Item::Fruit(fruit)) = 60;
            let savour = *world.savour(Food::raw(kind));
            for s in &mut world.settlers {
                s.lore.retain(|b| b.food != Food::raw(kind));
                let food = Food::raw(kind);
                s.lore.push(crate::Belief { food, savour, told_by: None, sure: true, carved: false });
            }
        }
        let s = &world.settlers[0];
        let worst = kinds.iter().map(|k| world.esteem(s, Food::raw(*k))).fold(f32::MAX, f32::min);
        let plan: Vec<Action> = world.plan(s, Goal::Paint(Canvas::Pot)).unwrap().into();
        assert_eq!(plan.last(), Some(&Action::Paint(Canvas::Pot)), "{plan:?}");
        let rubbed = plan.iter().find_map(|a| if let Action::Rub(item) = a { item.food() } else { None }).unwrap();
        assert_eq!(world.esteem(s, rubbed), worst);
        // Пальцы уже в краске — растирать незачем.
        stain(&mut world, 0);
        let plan = world.plan(&world.settlers[0], Goal::Paint(Canvas::Pot)).unwrap();
        assert!(!plan.iter().any(|a| matches!(a, Action::Rub(_))));
        // Чего не знают, того и не хотят.
        let wants = |w: &World| {
            let mut options = Vec::new();
            w.weigh_paint(0, &mut options);
            !options.is_empty()
        };
        world.settlers[0].idea_at = 0;
        assert!(wants(&world));
        world.settlers[0].truths.retain(|t| t.0 != Truth::Marks);
        assert!(!wants(&world));
    }
}
