//! Сон и шум.
//!
//! Часов у людей нет, но тело живёт кругом: прошёл круг — снова клонит в сон. Круг делится
//! на 24 части, как наши сутки, и норма сна у каждого своя. Люди спят 7–9 частей из 24,
//! в среднем восемь, а кому-то хватает шести или мало и десяти.
//!
//! Всё, что делают, слышно на сколько-то шагов вокруг. Под шум спят хуже и просыпаются,
//! а разбуженный помнит, кто его разбудил. Из этого и выводят: либо ложиться в стороне,
//! либо всем разом, либо шуметь потом.

use crate::lore::{Source, Thing, Tool, Truth};
use crate::rhythm::Surface;
use crate::settler::Trait;
use crate::social::{PASTIMES, TALKS};
use crate::society::{Deed, Value};
use crate::{Action, Goal, Hex, Make, Outburst, Piece, Settler, World, noise};

/// Двадцать четвёртая часть круга. За круг трижды хочется есть.
pub const HOUR: f32 = 200.0;
/// За столько часов бодрствования голод доходит от сытости до предела.
pub(crate) const STARVE: f32 = 18.5;
const ROUND: f32 = 24.0;
/// При такой усталости ложатся, если никто не мешает и никто не зовёт.
pub(crate) const SLEEPY: f32 = 66.0;
/// Со всеми ложатся и чуть раньше, а разбуженный досыпает.
const WITH_ALL: f32 = 40.0;
const DROWSY: f32 = 12.0;
/// С какой громкости работа рядом раздражает и того, кто не спит.
const RACKET: u32 = 5;
const FEELING_TICKS: u64 = 1_500;
const SHIFT_TICKS: u32 = 40;
/// Как быстро место приобретает славу тихого или шумного, за тик.
const FAME: f32 = 0.000_4;
const FAME_EVERY: u64 = 10;

/// Насколько громко это в стольких шагах, 0..1.
pub fn carries(din: u32, steps: f32) -> f32 {
    if din == 0 || steps > din as f32 + 0.5 { 0.0 } else { 1.0 - steps / (din + 1) as f32 }
}

impl Action {
    /// На сколько шагов это слышно.
    pub fn din(self) -> u32 {
        match self {
            Action::Shout | Action::Beckon | Action::Forge => 8,
            Action::Extract(Tool::Axe, ..) | Action::Break(Outburst::Rage) => 7,
            Action::Extract(Tool::Stone | Tool::Adze | Tool::Wedge, ..) | Action::Hew(_) => 6,
            Action::Drum(Surface::Drum) => 8,
            Action::Drum(_) => 6,
            Action::Chant(_) => 5,
            Action::Recall(_) | Action::Cure(_, _, crate::Remedy::Chant) => 4,
            // Колыбельную поют так, чтобы не будить.
            Action::Lull(_) => 0,
            Action::Pastime(p) if PASTIMES[p as usize].loud => 6,
            Action::Talk(t, _) if TALKS[t as usize].loud => 5,
            Action::Craft(..)
            | Action::Refit(..)
            | Action::Span(..)
            | Action::Build(..)
            | Action::Strike(_)
            | Action::Confront(_) => 5,
            Action::Seize(_) | Action::Struggle => 5,
            // Зовут вполголоса: спящие рядом ни при чём.
            Action::Press(..) | Action::Rally => 4,
            Action::Extract(Tool::Stick, ..) | Action::Knock | Action::Persuade(..) | Action::Break(Outburst::Cry) => 4,
            Action::Talk(..)
            | Action::Tale(_)
            | Action::Shoo(_)
            | Action::Fence(..)
            | Action::Bind
            | Action::Whittle
            | Action::Stretch
            | Action::Unearth(_)
            | Action::Hoard(..)
            | Action::Line(_)
            | Action::Unhoard(_)
            | Action::Carve(..)
            | Action::Inscribe(_)
            | Action::Shift(_) => 3,
            Action::Hoist(_) | Action::Kindle(_) => 2,
            Action::Plead(crate::custom::Way::Drum) => 5,
            Action::Plead(crate::custom::Way::Song | crate::custom::Way::Dance) => 3,
            Action::Consult(_)
            | Action::Complain(_)
            | Action::Show(..)
            | Action::Extract(..)
            | Action::Cook
            | Action::Boil
            | Action::Inquire(_)
            | Action::Apologize(_)
            | Action::Rouse(_) => 2,
            Action::Pastime(p) if PASTIMES[p as usize].line.is_some() => 2,
            Action::Go { .. }
            | Action::Approach(_)
            | Action::Search(..)
            | Action::Stray(..)
            | Action::Haul(_)
            | Action::Bear(_) => 1,
            Action::Take(..)
            | Action::Draw(..)
            | Action::Sink(_)
            | Action::Put(..)
            | Action::Lay(..)
            | Action::Stuff(_) => 1,
            _ => 0,
        }
    }

    /// Шумят не от беды, а потому что не подумали.
    fn thoughtless(self) -> bool {
        !matches!(
            self,
            Action::Struggle
                | Action::Seize(_)
                | Action::Haul(_)
                | Action::Bear(_)
                | Action::Shout
                | Action::Beckon
                | Action::Rally
                | Action::Strike(_)
                | Action::Knock
                | Action::Plead(_)
                | Action::Rouse(_)
                | Action::Stray(..)
        )
    }
}

impl Goal {
    /// Насколько громким будет само дело, а не дорога к нему.
    pub(crate) fn din(self) -> u32 {
        match self {
            Goal::Forge => 8,
            Goal::Drum | Goal::Join(_) | Goal::Chant(_) => 6,
            Goal::Fell(_) | Goal::Probe(Tool::Axe, ..) => 7,
            Goal::Probe(Tool::Stone | Tool::Adze | Tool::Wedge, ..) => 6,
            Goal::Pastime(p) => Action::Pastime(p).din(),
            Goal::Plead(way) => Action::Plead(way).din(),
            Goal::Talk(t, _) => Action::Talk(t, 0).din(),
            Goal::Refit(..) | Goal::Span(..) | Goal::Build(_) | Goal::Quarrel(_) => 5,
            Goal::Furnish(piece, _) if piece != Piece::Bed => 5,
            Goal::Probe(Tool::Stick, ..) | Goal::Press | Goal::Recall(_) => 4,
            Goal::Tale(_) | Goal::Bind | Goal::Whittle | Goal::Haft | Goal::Inscribe(_) | Goal::Bury(..) => 3,
            _ => 0,
        }
    }
}

impl Settler {
    /// Сколько частей круга из 24 нужно этому человеку на сон.
    pub fn sleep_need(&self) -> f32 {
        let nature = 8.0 + 0.9 * noise::normal(self.face ^ 307, 0, 0, 0);
        (nature + if self.is(Trait::Sleepy) { 1.0 } else { 0.0 }).clamp(6.0, 10.0)
    }

    /// Насколько чутко спит, около 1. Чем больше устал, тем крепче.
    pub fn light_sleeper(&self) -> f32 {
        let nature = 0.4 + 1.2 * noise::hash01(self.face ^ 311, 0, 0, 0);
        nature * (1.3 - self.fatigue / 100.0)
    }

    /// Как растёт усталость наяву.
    pub(crate) fn tiring(&self) -> f32 {
        SLEEPY / ((ROUND - self.sleep_need()) * HOUR)
    }

    /// Как она проходит во сне, если постель удобна и вокруг тихо.
    pub(crate) fn resting(&self) -> f32 {
        SLEEPY / (self.sleep_need() * HOUR)
    }

    /// Делает ли сейчас то, за что принялся. На месте не слышно и дороги.
    fn busy(&self, action: Action) -> bool {
        if matches!(action, Action::Go { .. } | Action::Approach(_) | Action::Search(..)) {
            !self.path.is_empty()
        } else {
            self.work > 0
        }
    }

    /// Самое громкое из того, чем человек занят.
    fn loudest(&self) -> Option<Action> {
        let main = self.plan.front().copied().filter(|&a| self.busy(a));
        let side = self.active_side().map(|s| s.action);
        main.into_iter().chain(side).max_by_key(|a| a.din())
    }

    /// На сколько шагов его сейчас слышно.
    pub fn din(&self) -> u32 {
        let hum = if self.hum > 0 { crate::voice::HUM_DIN } else { 0 };
        let din = |a: Action| match a {
            Action::Recall(_) if self.undertone => crate::voice::HUM_DIN,
            _ => a.din(),
        };
        if self.asleep() { 0 } else { self.loudest().map_or(!self.path.is_empty() as u32, din).max(hum) }
    }
}

impl World {
    /// Кого лучше всего слышно в этом месте и насколько громко.
    pub fn heard(&self, hex: Hex, me: u32) -> Option<(u32, f32)> {
        let all = self.settlers.iter().filter(|o| o.id != me);
        let level = all.map(|o| (o.id, self.loudness(o.din(), o.pos, hex))).filter(|l| l.1 > 0.0);
        level.max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Кому из спящих мешает этот человек.
    pub fn disturbs(&self, s: &Settler) -> bool {
        let din = s.din();
        self.settlers.iter().any(|o| o.id != s.id && o.asleep() && self.loudness(din, s.pos, o.pos) > 0.0)
    }

    /// Насколько здесь хорошо лежать. На земле высыпаются дольше.
    pub(crate) fn softness(&self, s: &Settler) -> f32 {
        let bed = self.furniture_at(s.pos).filter(|f| f.piece == Piece::Bed && f.done);
        match bed.map(|b| b.make) {
            None => 0.78,
            Some(Make::Grass) => 0.92,
            Some(Make::Cane) => 1.0,
            Some(Make::Plank) => 1.08,
        }
    }

    /// Сколько усталости снимает этот тик сна.
    pub(crate) fn repose(&self, s: &Settler) -> f32 {
        let noise = self.heard(s.pos, s.id).map_or(0.0, |h| h.1);
        s.resting() * self.softness(s) * (1.0 - 0.6 * noise)
    }

    /// Когда этому человеку пора ложиться.
    pub(crate) fn bedtime(&self, s: &Settler) -> f32 {
        let others = self.folk().saturating_sub(1);
        let asleep = self.kin().filter(|o| o.id != s.id && o.asleep()).count();
        match () {
            _ if s.drowsy => DROWSY,
            // Насидевшись у огня, расходятся спать.
            _ if s.mellow && self.yard.evening.is_none() => self.law(crate::odds::Law::EveningSleep),
            _ if s.holds(Truth::SleepTogether) && asleep > 0 && 2 * asleep >= others => WITH_ALL,
            _ => SLEEPY,
        }
    }

    /// Не разбудил ли кого-нибудь шум.
    pub(crate) fn toss(&mut self, i: usize) {
        let s = &self.settlers[i];
        if !s.asleep() {
            return;
        }
        let Some((who, level)) = self.heard(s.pos, s.id) else { return };
        let roll = noise::hash01(self.seed ^ 107, self.tick as i64, s.id as i64, 0);
        if roll < self.odds(crate::odds::Chance::Wake) * level * s.light_sleeper()
            && let Some(j) = self.settlers.iter().position(|o| o.id == who)
        {
            self.startle(i, j);
        }
    }

    /// Первый проснулся от шума, который поднял второй.
    pub(crate) fn startle(&mut self, i: usize, j: usize) {
        let (me, noisy, now) = (self.settlers[i].id, self.settlers[j].id, self.tick);
        let blame = self.settlers[j].loudest().is_some_and(Action::thoughtless);
        self.rethink(i);
        let s = &mut self.settlers[i];
        s.drowsy = true;
        s.given_up.push((Goal::Sleep, now + 60));
        s.speech = Some(("Что за шум?..", now + 30));
        self.stress(i, 2.0);
        self.stats.woken += 1;
        if !blame {
            return;
        }
        self.deed(j, Deed::Noise, Some(me));
        self.learn_hush(i);
        let o = &self.settlers[j];
        if o.pos.distance(self.settlers[i].pos) <= 4 || self.regard(noisy, me).liking > 0.0 {
            self.settlers[j].realize(Truth::NoiseWakes, Source::Seen);
        }
    }

    /// Чему учит прерванный сон. Сперва — что шум будит, а потом — как с этим быть:
    /// любящий покой ищет место в стороне, а любящий людей ложится со всеми.
    fn learn_hush(&mut self, i: usize) {
        let s = &self.settlers[i];
        if !s.holds(Truth::NoiseWakes) {
            return self.discover(i, Truth::NoiseWakes, "открытие");
        }
        let apart = s.cares(Value::Quiet) >= s.cares(Value::Joy);
        let ideas = [Truth::SleepApart, Truth::SleepTogether];
        let ideas = if apart { ideas } else { [ideas[1], ideas[0]] };
        let Some(truth) = ideas.into_iter().find(|&t| !s.holds(t)) else { return };
        // Каждый прерванный сон — ещё один повод задуматься.
        let odds = self.odds(crate::odds::Chance::Hush);
        if self.dawns(i, crate::odds::Glimpse::Truth(truth), odds) {
            self.discover(i, truth, "открытие");
        }
    }

    /// Сон кончился: каким он был и что стало с постелью.
    pub(crate) fn wake(&mut self, i: usize) {
        let s = &self.settlers[i];
        let bed = self.furniture.iter().position(|f| f.pos == s.pos && f.piece == Piece::Bed && f.done);
        let rest = match bed.map(|b| self.furniture[b].make) {
            None => ("сон на голой земле", -5.0),
            Some(Make::Grass) => ("сон на траве", 3.0),
            Some(Make::Cane) => ("сон в бамбуковой кровати", 7.0),
            Some(Make::Plank) => ("сон в ровной кровати", 10.0),
        };
        let until = self.tick + FEELING_TICKS;
        let s = &mut self.settlers[i];
        s.feel(rest, until);
        if std::mem::take(&mut s.drowsy) {
            s.feel(("сон урывками", -5.0), until);
        }
        s.sleeps += 1;
        s.mellow = false;
        self.woke_lulled(i);
        if let Some(b) = bed {
            self.wear_out(b);
        }
    }

    /// Шум рядом понемногу раздражает и того, кто не спит, если ему дорог покой.
    pub(crate) fn annoyance(&self, s: &Settler) -> f32 {
        if s.asleep() {
            return 0.0;
        }
        let loud = self.settlers.iter().filter(|o| o.id != s.id && o.din() >= RACKET);
        let level = loud.map(|o| self.loudness(o.din(), o.pos, s.pos)).fold(0.0, f32::max);
        0.02 * level * s.cares(Value::Quiet)
    }

    /// Во сколько раз меньше хочется шуметь, пока рядом спят. Кто не знает, что шум будит, не думает об этом.
    pub(crate) fn courtesy(&self, s: &Settler, goal: Goal) -> f32 {
        // Уже начатое слышно и так, даже если по замыслу оно тихое.
        // А песню павшего рядом со спящими поют вполголоса.
        let din = match goal {
            Goal::Recall(_) => crate::voice::HUM_DIN,
            _ if goal.same_kind(s.goal) => goal.din().max(s.din()),
            _ => goal.din(),
        };
        // Хмельному море по колено, и о спящих он не вспоминает.
        let aware = s.holds(Truth::NoiseWakes) || s.abides(Deed::Noise);
        if din == 0 || !aware || s.merry() {
            return 1.0;
        }
        let place = match goal {
            Goal::Talk(..) | Goal::Pastime(_) | Goal::Quarrel(_) => s.pos,
            _ => goal.target().unwrap_or(self.yard.pos),
        };
        let care = |o: &Settler| {
            let level = self.loudness(din, place, o.pos);
            let promised = s.promises.contains(&(o.id, Deed::Noise)) || s.abides(Deed::Noise);
            let heed = 0.5 + 0.35 * s.cares(Value::Quiet) + self.regard(s.id, o.id).liking / 200.0;
            (1.6 * level).min(1.0) * if promised { 1.0 } else { heed.clamp(0.0, 0.95) }
        };
        let sleepers = self.settlers.iter().filter(|o| o.id != s.id && o.asleep());
        1.0 - sleepers.map(care).fold(0.0, f32::max)
    }

    /// Где у костра бывает тихо, а где шумно: это видят все, кто здесь живёт.
    pub(crate) fn listen(&mut self) {
        if !self.tick.is_multiple_of(FAME_EVERY) {
            return;
        }
        let sources: Vec<(Hex, u32)> = self.settlers.iter().map(|s| (s.pos, s.din())).filter(|s| s.1 > 1).collect();
        let waves: Vec<_> = sources.iter().map(|&(at, din)| (din, self.wave(at, din as f32 + 0.5))).collect();
        let home = crate::house::HOME_RADIUS as i32;
        let fires: Vec<Hex> = self.yards().map(|y| y.pos).collect();
        for fire in fires {
            let around = (-home..=home).flat_map(|q| (-home..=home).map(move |r| Hex::new(fire.q + q, fire.r + r)));
            for hex in around.filter(|h| h.distance(fire) <= home as u32) {
                let reached = waves.iter().filter_map(|(din, w)| w.ears.get(&hex).map(|e| carries(*din, e.0)));
                let level = reached.fold(0.0, f32::max);
                let fame = self.hubbub.entry(hex).or_insert(0.0);
                *fame += (level - *fame) * FAME * FAME_EVERY as f32;
            }
        }
    }

    pub(crate) fn hubbub_at(&self, hex: Hex) -> f32 {
        self.hubbub.get(&hex).copied().unwrap_or(0.0)
    }

    /// Разбуженный не раз оттаскивает постель туда, где тише, по шагу за приём.
    pub(crate) fn weigh_shift(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if !s.holds(Truth::SleepApart) || s.carry.is_some() {
            return;
        }
        let Some(bed) = self.owned(s.id, Piece::Bed).filter(|b| b.done) else { return };
        let here = self.hubbub_at(bed.pos);
        if here < 0.02 || self.occupied(bed.pos, s.id) {
            return;
        }
        let home = self.around_fire(crate::house::HOME_RADIUS);
        let table = self.table();
        let free = |h: &Hex| {
            (self.vacant(*h) || s.goal == Goal::Shift(*h))
                && home.contains(h)
                && table.is_none_or(|t| t.distance(*h) > 1)
                && self.hubbub_at(*h) < 0.92 * here
        };
        let quiet = |a: &Hex, b: &Hex| self.hubbub_at(*a).total_cmp(&self.hubbub_at(*b));
        if let Some(hex) = bed.pos.neighbors().into_iter().filter(free).min_by(quiet) {
            options.push((Goal::Shift(hex), if s.goal == Goal::Shift(hex) { 0.5 } else { 0.34 }));
        }
    }

    /// Вкладывает тик; `None` — не вышло, `true` — постель на новом месте.
    pub(crate) fn shift_bed(&mut self, i: usize, to: Hex, work: &mut u32) -> Option<bool> {
        let id = self.settlers[i].id;
        let bed = self.furniture.iter().position(|f| f.piece == Piece::Bed && f.owner == Some(id))?;
        let from = self.furniture[bed].pos;
        let open = self.tiles.get(&to).is_some_and(|t| t.plain() && t.heap.is_empty());
        let taken = self.built_on(to) || self.occupied(from, id) || !self.is_safe(to);
        if from.distance(to) != 1 || !open || taken {
            return None;
        }
        *work += 1;
        if *work < SHIFT_TICKS {
            return Some(false);
        }
        self.furniture[bed].pos = to;
        self.stats.shifted += 1;
        self.log(format!("{}: постель подальше от шума", self.settlers[i].name));
        Some(true)
    }

    /// Знает ли человек, что из бамбука выходит каркас.
    pub(crate) fn lashes(&self, s: &Settler) -> bool {
        s.holds(Truth::Yields(Tool::Hand, Thing::Cane))
    }
}
