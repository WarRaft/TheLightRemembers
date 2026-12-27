//! Краски. Руки пачкает работа: нарезанный плод, сорванная трава, уголь. Испачканные пальцы оставляют след на всём,
//! чего коснутся. Кто это заметил, метит вещи нарочно.
//!
//! У каждого свой знак, и берётся он от любимого дела. Кто расписывает первым, повторяет его трижды.
//! Следующий берёт узор, который видит у себя во дворе, и вписывает свой знак на место повтора. Так узор двора
//! складывается сам, и в нём остаются люди, даже когда их уже нет. А на новом дворе знак того, кто остался
//! у старого огня, сменяют своим, и узоры расходятся.
//!
//! Краска не вечна: сок выцветает, уголь держится дольше, а вода смывает и то и другое.
//!
//! Жирную краску вода не берёт. Жирный плод оставляет такой след сам, и однажды это замечают. Тогда краску
//! замешивают на масле нарочно и расписывают то, что стоит долго: столы, лавки и столбики с именами.

use crate::fruit::{Hue, State};
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::plan::{Fact, Into};
use crate::sense::{Rub, Stain};
use crate::{Action, Deed, Food, Fruit, Goal, Herb, Hex, Item, Piece, Pursuit, Settler, Wear, World};

/// Сколько тиков расписывают.
pub(crate) const PAINT_TICKS: u32 = 120;
/// Как часто краска выцветает на глаз.
const CHECK: u64 = 100;
/// С какого расстояния видно, что рисуют.
const SIGHT: u32 = 4;
const FEELING_TICKS: u64 = 1_500;
/// За сколько шагов по глубокой воде рубаху отстирает.
const RINSES: u64 = 6;
/// Сколько тиков замешивают краску на масле.
pub(crate) const GREASE_TICKS: u32 = 60;
/// Свет важнее узоров: столько масла не трогают.
const OIL_KEPT: u32 = 2;
/// Бледнее этого узор подновляют стойкой краской.
const PALE: f32 = 0.5;
/// Дальше от огня ради росписи не ходят.
const FAR: u32 = 10;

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
    /// На жиру: вода не берёт, а узор на вещи и не выцветает.
    pub greasy: bool,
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

    /// Останется ли навсегда. С кожи сходит всякая краска, а отпечаток слишком тонок.
    fn lasting(&self, canvas: Canvas) -> bool {
        self.greasy && self.motif.is_some() && canvas != Canvas::Face
    }

    fn fade(paint: &mut Option<Paint>, canvas: Canvas) {
        if paint.is_some_and(|p| p.lasting(canvas)) {
            return;
        }
        *paint = paint.and_then(|p| Some(Paint { left: p.left.checked_sub(CHECK).filter(|&l| l > 0)?, ..p }));
    }
}

/// Что расписывают.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Canvas {
    Pot,
    Shirt,
    Face,
    /// Стол или лавка, что стоит здесь.
    Seat(Hex),
    /// Столбик с именем.
    Post(Hex),
}

impl Canvas {
    /// Куда идти, если это не у костра.
    pub fn place(self) -> Option<Hex> {
        if let Canvas::Seat(hex) | Canvas::Post(hex) = self { Some(hex) } else { None }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Canvas::Pot => "горшок",
            Canvas::Shirt => "рубаху",
            Canvas::Face => "лицо",
            Canvas::Seat(_) => "лавку",
            Canvas::Post(_) => "столбик с именем",
        }
    }
}

impl Settler {
    /// Чем подпишется: любимым делом, а если такой знак в узоре уже есть, то следующим по душе.
    pub(crate) fn mark_for(&self, motif: Option<&Motif>) -> Mark {
        let free = |m: &Mark| motif.is_none_or(|x| x.0.iter().all(|y| y.0 != *m));
        let [first, second] = self.leanings().map(Mark::of);
        [first, second].into_iter().chain(Mark::ALL).find(free).unwrap_or(first)
    }

    pub(crate) fn shirt_paint(&self) -> Option<&Paint> {
        self.wears(Wear::Shirt).and_then(|g| g.paint.as_ref())
    }

    /// Окунулся: с лица краску смывает сразу, с рубахи понемногу. Жирную вода не берёт.
    pub(crate) fn rinse_paint(&mut self) {
        self.paint = self.paint.filter(|p| p.greasy);
        for paint in self.garments.iter_mut().filter(|g| g.kind == Wear::Shirt).map(|g| &mut g.paint) {
            *paint = paint.and_then(|p| {
                let washed = if p.greasy { 0 } else { p.whole / RINSES };
                Some(Paint { left: p.left.checked_sub(washed).filter(|&l| l > 0)?, ..p })
            });
        }
    }

    /// Знает ли, что бывает жирным: иначе и связать не с чем.
    fn knows_grease(&self) -> bool {
        self.holds(Truth::Press) || self.holds(Truth::FatBurns) || crate::Kind::all().any(|k| self.knows_fat(k))
    }
}

impl World {
    // --- след ---

    fn paint(&self, motif: Option<Motif>, stain: Stain, greasy: bool, canvas: Canvas) -> Paint {
        // Отпечаток жиже узора: сходит так же скоро, как с кожи.
        let thin = canvas == Canvas::Face || motif.is_none() && !greasy;
        let base = if thin { Law::StainLasts } else { Law::PaintLasts };
        let soot = if stain == Stain::Soot { self.law(Law::SootHolds) } else { 1.0 };
        let whole = (self.law(base) * soot) as u64;
        Paint { motif, stain, greasy, left: whole, whole, since: self.tick }
    }

    fn painted(&self, s: &Settler, canvas: Canvas) -> Option<Paint> {
        match canvas {
            Canvas::Pot => self.pot_paint(),
            Canvas::Shirt => s.shirt_paint().copied(),
            Canvas::Face => s.paint,
            Canvas::Seat(hex) => self.furniture_at(hex).and_then(|f| f.paint),
            Canvas::Post(hex) => self.grave_at(hex).and_then(|f| f.paint),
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
            Canvas::Seat(hex) => {
                let Some(f) = self.furniture.iter_mut().find(|f| f.pos == hex) else { return false };
                f.paint = Some(paint);
            }
            Canvas::Post(hex) => {
                let Some(f) = self.fallen.iter_mut().find(|f| f.grave == Some(hex)) else { return false };
                f.paint = Some(paint);
            }
        }
        true
    }

    /// Коснулся вещи грязными пальцами: остаётся отпечаток, а расписанного он не портит.
    fn touch_with_stain(&mut self, i: usize, canvas: Canvas) {
        let Some((stain, _)) = self.settlers[i].stain else { return };
        if self.painted(&self.settlers[i], canvas).is_some() {
            return;
        }
        let print = self.paint(None, stain, self.settlers[i].greasy(), canvas);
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
            _ => "На лице след? И правда!",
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
        let fat = |f: Fruit| self.savour(Food::raw(f.kind)).oily;
        let greasy = match action {
            Action::Press(..) => true,
            Action::Put(Item::Fruit(f), ..) => fat(f),
            _ => false,
        };
        let Some(stain) = stain else { return };
        let until = self.tick + self.law(Law::StainLasts) as u64;
        self.settlers[i].soil_hands(stain, until, greasy);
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
        // Брызги бегут по боку, а краска под ними цела.
        if self.pot_paint().is_some_and(|p| p.greasy) {
            self.heed_grease(i);
        }
        if self.pot_paint().is_some_and(|p| p.motif.is_some()) {
            self.settlers[i].feel(("расписной горшок", 3.0), self.tick + FEELING_TICKS);
        }
    }

    /// Прошёл по глубокой воде. Что после этого осталось от краски, видно сразу.
    pub(crate) fn wash_through(&mut self, i: usize) {
        self.settlers[i].rinse_paint();
        let s = &self.settlers[i];
        if s.paint.or(s.shirt_paint().copied()).is_some_and(|p| p.greasy) {
            self.heed_grease(i);
        }
    }

    /// Вода стекла, а краска осталась. Кто знает, что такое жир, однажды поймёт, в чём дело.
    fn heed_grease(&mut self, i: usize) {
        let s = &self.settlers[i];
        if s.holds(Truth::OilBinds) || !s.holds(Truth::Marks) || !s.knows_grease() {
            return;
        }
        if self.dawns(i, Glimpse::Truth(Truth::OilBinds), self.odds(Chance::GreaseSeen)) {
            self.discover(i, Truth::OilBinds, "наблюдение");
            self.settlers[i].speech = Some(("Вода стекла, а краска цела. Жирная!", self.tick + 50));
        }
    }

    /// Замешать краску на пальцах с маслом.
    pub(crate) fn mix_grease(&mut self, i: usize) -> bool {
        let lasts = self.law(Law::StainLasts) as u64;
        let s = &mut self.settlers[i];
        let left = s.carried(Item::Oil).checked_sub(1);
        let (Some(left), true) = (left, s.stain.is_some()) else { return false };
        s.carry = (left > 0).then_some((Item::Oil, left));
        s.grease = Some(self.tick + lasts);
        self.stats.oil_paint += 1;
        true
    }

    /// Краски выцветают.
    pub(crate) fn fade_paint(&mut self) {
        if !self.tick.is_multiple_of(CHECK) {
            return;
        }
        for s in &mut self.settlers {
            Paint::fade(&mut s.paint, Canvas::Face);
            s.garments.iter_mut().for_each(|g| Paint::fade(&mut g.paint, Canvas::Shirt));
        }
        self.at_every_fire(|w| w.each_pot_paint(|p| Paint::fade(p, Canvas::Pot)));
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

    /// Что сделать, чтобы на пальцах оказалась жирная краска. `None` — не знает как или не из чего.
    fn greasing(&self, s: &Settler) -> Option<Vec<Action>> {
        if !s.holds(Truth::OilBinds) {
            return None;
        }
        if s.stain.is_some() && s.greasy() {
            return Some(vec![]);
        }
        // Жирный цветной плод — готовая краска, и масла на неё не нужно.
        let plenty = self.meals() > 1.3 * self.folk() as f32;
        let ready = |item: Item| {
            let Item::Fruit(f) = item else { return false };
            let sound = matches!(f.state, State::Fresh | State::Wilted) && f.kind.hue != Hue::White;
            sound && s.knows_fat(f.kind) && s.touch(f.kind).is_none_or(|t| !t.tough)
        };
        let held = s.carry.map(|c| c.0);
        let soft = |f: &Item| f.food().and_then(|x| s.belief(x)).is_some_and(|b| b.savour.edible);
        let fruit = match held {
            Some(item) => Some(item).filter(|&i| ready(i)),
            None => Item::foods().find(|&i| plenty && self.stock(i) > 1 && ready(i) && soft(&i)),
        };
        if let Some(item) = fruit {
            return Some(vec![Action::Rub(item)]);
        }
        if held != Some(Item::Oil) && self.stock(Item::Oil) <= OIL_KEPT {
            return None;
        }
        let rub = if s.stain.is_some() { None } else { Some(Action::Rub(self.pigment(s)?)) };
        Some(rub.into_iter().chain([Action::Grease]).collect())
    }

    /// Что стоит долго и просит стойкой краски: столбик близкого, стол, лавка.
    fn enduring(&self, s: &Settler) -> Option<Canvas> {
        let near = |h: Hex| self.is_safe(h) && h.distance(self.yard.pos) <= FAR;
        let graves = self.fallen.iter().filter(|f| f.paint.is_none() && f.mourned);
        let graves = graves.filter_map(|f| Some((f.grave.filter(|&h| near(h))?, self.bond(s.id, f.id))));
        let post = graves.max_by(|a, b| a.1.total_cmp(&b.1)).map(|g| Canvas::Post(g.0));
        let seats = self.furniture.iter().filter(|f| f.piece != Piece::Bed && f.paint.is_none() && near(f.pos));
        // Стол общий, с него и начинают.
        let seat = seats.min_by_key(|f| (f.piece != Piece::Table, f.pos.q, f.pos.r)).map(|f| Canvas::Seat(f.pos));
        post.or(seat)
    }

    /// Что ещё не расписано: сперва общее, потом своё. Лицо красят, когда на душе легко.
    fn blank(&self, s: &Settler) -> Option<Canvas> {
        // Кто умеет делать стойкую краску, подновляет и поблёкшее.
        let able = self.greasing(s).is_some();
        let worn = |p: Paint| able && !p.greasy && p.strength() < PALE;
        let bare = |c: &Canvas| self.painted(s, *c).is_none_or(|p| p.motif.is_none() || worn(p));
        let pot = self.crock().is_some().then_some(Canvas::Pot);
        let shirt = s.wears(Wear::Shirt).map(|_| Canvas::Shirt);
        let face = (s.mood() > 65.0).then_some(Canvas::Face);
        let enduring = if able { self.enduring(s) } else { None };
        [pot, enduring, shirt, face].into_iter().flatten().find(bare)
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
        let Some(canvas) = self.blank(s).filter(|&c| self.paint_steps(s, c).is_some()) else { return };
        // Случайный след просится, чтобы его дорисовали, а пальцы уже в краске.
        let print = self.painted(s, canvas).is_some() || s.stain.is_some();
        let bonus = if print { 0.12 } else { 0.05 };
        options.extend(s.leisure(self.tick).map(|l| (Goal::Paint(canvas), l + bonus)));
    }

    pub(crate) fn paint_steps(&self, s: &Settler, canvas: Canvas) -> Option<Vec<Fact>> {
        let rub = match (self.greasing(s), s.stain) {
            // На лицо масла не тратят: с кожи сойдёт и оно.
            (Some(steps), _) if canvas != Canvas::Face => steps,
            _ if canvas.place().is_some() => return None,
            (_, Some(_)) => vec![],
            _ => vec![Action::Rub(self.pigment(s)?)],
        };
        Some(rub.into_iter().chain([Action::Paint(canvas)]).map(Fact::Done).collect())
    }

    /// Расписать. Узор запоминают все, кто это видел у своего огня.
    pub(crate) fn adorn(&mut self, i: usize, canvas: Canvas) -> bool {
        let Some((stain, _)) = self.settlers[i].stain else { return false };
        let greasy = self.settlers[i].greasy();
        if let Canvas::Post(hex) = canvas {
            return self.adorn_post(i, hex, stain);
        }
        let motif = self.next_motif(&self.settlers[i]);
        let paint = self.paint(Some(motif), stain, greasy, canvas);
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
        self.stats.lasting += u32::from(greasy && canvas != Canvas::Face);
        if matches!(canvas, Canvas::Pot | Canvas::Seat(_)) {
            self.stats.seats += u32::from(canvas != Canvas::Pot);
            self.deed(i, Deed::Adorn, None);
        }
        true
    }

    /// Расписать столбик. Это уже не забава: знак ушедшего остаётся на свету.
    fn adorn_post(&mut self, i: usize, hex: Hex, stain: Stain) -> bool {
        let Some(motif) = self.grave_at(hex).map(|f| Motif([(f.mark, f.id); 3])) else { return false };
        let paint = self.paint(Some(motif), stain, self.settlers[i].greasy(), Canvas::Post(hex));
        let named = self.grave_at(hex).map(|f| f.name);
        let (Some(whose), true) = (named, self.apply(i, Canvas::Post(hex), paint)) else { return false };
        let now = self.tick;
        let s = &mut self.settlers[i];
        s.feel(("знак ушедшего на столбике", 6.0), now + FEELING_TICKS);
        s.speech = Some(("Пусть и твой знак останется", now + 60));
        s.muse(now);
        let name = s.name;
        (self.stats.painted, self.stats.lasting, self.stats.posts) =
            (self.stats.painted + 1, self.stats.lasting + 1, self.stats.posts + 1);
        self.log(format!("{name}: столбик расписан, на нём знак — {whose}"));
        self.deed(i, Deed::Adorn, None);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lore::Source;
    use crate::settler::Trait;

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
        let whole = |w: &World, stain| w.paint(None, stain, false, Canvas::Pot).whole;
        assert!(whole(&world, Stain::Soot) > whole(&world, Stain::Sap));
        stain(&mut world, 0);
        assert!(world.adorn(0, Canvas::Pot) && world.adorn(0, Canvas::Face));
        world.settlers[0].rinse_paint();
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
    fn grease_outlives_water_and_time_and_is_noticed_by_those_who_know_fat() {
        let mut world = yard();
        for s in &mut world.settlers {
            s.truths.retain(|t| !matches!(t.0, Truth::OilBinds | Truth::Press | Truth::FatBurns));
            (s.lore, s.senses) = (Vec::new(), Vec::new());
        }
        (world.settlers[0].stain, world.settlers[0].grease) = (Some((Stain::Sap, u64::MAX)), Some(u64::MAX));
        assert!(world.adorn(0, Canvas::Pot) && world.adorn(0, Canvas::Face));
        world.settlers[0].rinse_paint();
        assert!(world.settlers[0].paint.is_some(), "жирную вода не берёт");
        world.tick = 0;
        for _ in 0..1_000 {
            world.tick += CHECK;
            world.fade_paint();
        }
        assert!(world.pot_paint().is_some_and(|p| p.strength() == 1.0) && world.settlers[0].paint.is_none());
        let cook = |w: &mut World| {
            for _ in 0..300 {
                w.tick += 1;
                w.handle_pot(0, Action::Cook);
            }
            w.settlers[0].holds(Truth::OilBinds)
        };
        assert!(!cook(&mut world), "о жире ещё не знают: связать не с чем");
        world.settlers[0].realize(Truth::Press, Source::Seen);
        assert!(cook(&mut world));
    }

    #[test]
    fn oil_goes_into_paint_only_from_plenty_and_the_dead_keep_their_mark() {
        let mut world = yard();
        for item in Item::foods() {
            *world.stock_mut(item) = 0;
        }
        let pos = Hex::new(2, 0);
        let table = |paint| crate::Furniture {
            pos,
            piece: Piece::Table,
            owner: None,
            done: true,
            make: crate::Make::Plank,
            state: 1.0,
            paint,
        };
        world.furniture = vec![table(None)];
        world.settlers[0].realize(Truth::OilBinds, Source::Seen);
        stain(&mut world, 0);
        *world.stock_mut(Item::Oil) = OIL_KEPT;
        let seat = Canvas::Seat(pos);
        assert!(world.paint_steps(&world.settlers[0], seat).is_none(), "последнее масло — на свет");
        *world.stock_mut(Item::Oil) = OIL_KEPT + 1;
        let plan: Vec<Action> = world.plan(&world.settlers[0], Goal::Paint(seat)).unwrap().into();
        let mix = plan.iter().position(|a| *a == Action::Grease);
        assert!(mix.is_some_and(|k| k < plan.len() - 1) && plan.last() == Some(&Action::Paint(seat)), "{plan:?}");
        world.settlers[0].carry = Some((Item::Oil, 1));
        assert!(world.mix_grease(0) && world.settlers[0].carry.is_none());
        assert!(world.adorn(0, seat) && world.furniture[0].paint.is_some_and(|p| p.greasy));
        // Столбик: посередине знак того, кого уже нет.
        let dead = world.settlers[1].id;
        let gone = world.settlers.remove(1);
        world.mourn(gone);
        let grave = Hex::new(0, 2);
        let fallen = world.fallen.iter_mut().find(|f| f.id == dead).unwrap();
        (fallen.grave, fallen.mourned) = (Some(grave), true);
        let mark = fallen.mark;
        assert!(world.adorn(0, Canvas::Post(grave)));
        assert_eq!(world.grave_at(grave).unwrap().paint.unwrap().motif.unwrap().0[1], (mark, dead));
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
