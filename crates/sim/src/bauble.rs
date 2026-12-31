//! Литьё: подвески и бубенцы. Мягкий металл на инструмент не годится, зато плавится на простом костре.
//!
//! Растёкшаяся руда застывает у огня блестящей лужицей, и по ней догадываются: металл держит ту форму,
//! в какой остыл. Подвеску носят сами, дарят тому, кто дорог, или кладут духу. Отливка с пустотой внутри
//! звенит, и так приходят к бубенцу. Его вешают на верёвке на краю двора ради звона, а когда он впервые
//! выдаст тень или того, кого уводит сон, понимают, что это сторож.

use crate::house::HOME_RADIUS;
use crate::lore::{Source, Thing, Tool, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::Trait;
use crate::summons::Gift;
use crate::{Craft, Goal, Hex, Item, Ore, Settler, World, noise};

pub(crate) const CAST_TICKS: u32 = 70;
pub(crate) const RIG_TICKS: u32 = 50;
pub(crate) const BESTOW_TICKS: u32 = 45;
/// На сколько шагов слышен бубенец.
const BELL_DIN: u32 = 9;
/// На сколько шагов в стороны тянется верёвка с бубенцом.
const CORD: u32 = 2;
/// Сколько тиков бубенец молчит, отзвенев: верёвка успокаивается.
const REST: u64 = 200;
/// Столько тиков дозорный идёт на звон.
const ALARM: u64 = 150;
/// Один вешают ради звона, а сторожей ставят вокруг двора.
const GUARDS: usize = 3;
/// С такой симпатии дарят.
const DEAR: f32 = 25.0;
/// Как часто взгляд падает на застывшую лужицу и с какого расстояния.
const LOOK: u64 = 400;
const SIGHT: u32 = 3;
const FEELING_TICKS: u64 = 1_500;

/// Подвеска на шее.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charm {
    pub ore: Ore,
    /// Кто её отлил.
    pub by: u32,
}

/// Отливка за поясом, которой ещё не нашли места.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Casting {
    pub ore: Ore,
    pub bell: bool,
}

/// Бубенец на верёвке.
#[derive(Clone, Copy, Debug)]
pub struct Bell {
    pub pos: Hex,
    pub ore: Ore,
    pub by: u32,
    /// Когда звенел в последний раз.
    pub rang_at: Option<u64>,
    /// Звенел из-за тени, и никто её ещё не отогнал.
    alarm: bool,
    /// Кто-то сейчас у верёвки: звенит, когда её задевают, а не пока стоят рядом.
    touched: bool,
}

impl Settler {
    pub(crate) fn soft_ore(&self) -> Option<Ore> {
        self.ore.filter(|&o| self.knows_soft(o))
    }
}

impl World {
    /// Бубенцы всех дворов.
    pub fn bells(&self) -> impl Iterator<Item = &Bell> {
        self.yards().flat_map(|y| &y.bells)
    }

    /// Сколько секунд назад этот бубенец звенел.
    pub fn since_ring(&self, bell: &Bell) -> Option<f32> {
        bell.rang_at.map(|at| self.tick.saturating_sub(at) as f32 / crate::world::TICKS_PER_SECOND as f32)
    }

    /// Мягкая руда, застывшая лужицей у костра.
    pub fn spill(&self) -> Option<Ore> {
        self.yard.spill
    }

    /// Всё, что звенит и блестит у этого костра, за один тик.
    pub(crate) fn jingle(&mut self) {
        self.ponder_spill();
        self.chime();
    }

    // --- догадки ---

    /// Лужица лежит и блестит, и кто-то задумывается, почему она такая.
    fn ponder_spill(&mut self) {
        if !self.tick.is_multiple_of(LOOK) || self.yard.spill.is_none() {
            return;
        }
        let at = self.yard.pos;
        let sees = |s: &Settler| s.pos.distance(at) <= SIGHT && !s.asleep() && !s.holds(Truth::Casts);
        let Some(i) = (0..self.settlers.len())
            .filter(|&i| sees(&self.settlers[i]))
            .max_by(|&a, &b| self.settlers[a].curiosity().total_cmp(&self.settlers[b].curiosity()))
        else {
            return;
        };
        if self.dawns(i, Glimpse::Truth(Truth::Casts), self.odds(Chance::CastHint)) {
            self.discover(i, Truth::Casts, "наблюдение");
            self.settlers[i].speech = Some(("Застыла лужицей… А если в ямку?", self.tick + 60));
        }
    }

    // --- отливка ---

    pub(crate) fn nearest_soft(&self, s: &Settler, from: Hex) -> Option<Hex> {
        let near = self.reachable(from, false);
        let soft = |h: Hex| self.tiles.get(&h).and_then(|t| t.vein).is_some_and(|v| s.knows_soft(v.ore));
        let spots = near.iter().flat_map(|(h, &d)| h.neighbors().map(|n| (d, n))).filter(|x| soft(x.1));
        spots.min_by_key(|&(d, n)| (d, n.q, n.r)).map(|x| x.1)
    }

    /// Есть ли что плавить или хотя бы где это добыть. Другой кусок за поясом ради этого не бросают.
    fn has_metal(&self, s: &Settler) -> bool {
        self.yard.spill.is_some()
            || s.soft_ore().is_some()
            || (s.ore.is_none()
                && s.holds(Truth::Yields(Tool::Stone, Thing::Vein))
                && self.can_arm(s, Tool::Stone, true)
                && self.nearest_soft(s, s.pos).is_some())
    }

    /// Сколько бубенцов нужно этому двору, на взгляд человека.
    fn bells_wanted(&self, s: &Settler) -> usize {
        // Ещё один — к грядке, если знают, что зверь пугается звона.
        let bed = self.bed_to_ring(s).is_some() as usize;
        match () {
            _ if !s.holds(Truth::Rings) => 0,
            _ if s.holds(Truth::BellGuards) => GUARDS + bed,
            _ => 1 + bed,
        }
    }

    /// Самый дорогой из тех, кто рядом и ещё без подвески.
    fn dear(&self, s: &Settler) -> Option<u32> {
        let taken = |id: u32| self.settlers.iter().any(|x| x.id != s.id && x.goal == Goal::Bestow(id));
        let liking = |o: &Settler| self.regard(s.id, o.id).liking;
        let fit = |o: &&Settler| {
            o.id != s.id && o.charm.is_none() && liking(o) >= DEAR && self.within_call(s, o.id) && !taken(o.id)
        };
        self.settlers.iter().filter(fit).max_by(|a, b| liking(a).total_cmp(&liking(b))).map(|o| o.id)
    }

    /// Себе или другому: добрый сперва думает о других.
    fn keeps_charm(&self, s: &Settler) -> bool {
        s.charm.is_none() && s.owes.is_none() && !(s.is(Trait::Kind) && self.dear(s).is_some())
    }

    /// Умеет ли лить и есть ли ему что отлить.
    pub(crate) fn casts_for(&self, s: &Settler) -> bool {
        s.holds(Truth::Casts) && s.casting.is_none() && self.to_cast(s).is_some()
    }

    /// Что отлить: `true` — бубенец.
    fn to_cast(&self, s: &Settler) -> Option<bool> {
        let made = self.kin().filter(|o| o.casting.is_some_and(|c| c.bell)).count();
        if self.yard.bells.len() + made < self.bells_wanted(s) && self.can_rope(s) {
            return Some(true);
        }
        (s.charm.is_none() || s.owes.is_some() || self.dear(s).is_some()).then_some(false)
    }

    pub(crate) fn weigh_bauble(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        match s.goal {
            Goal::Bestow(id) if !self.within_call(s, id) => {}
            Goal::Cast(_) | Goal::Rig(_) | Goal::Bestow(_) | Goal::Dedicate(_) => {
                return options.push((s.goal, 0.6));
            }
            _ => {}
        }
        if s.carry.is_some() || s.torch > 0 || self.is_high() || self.fire_is_dying() || !self.is_safe(s.pos) {
            return;
        }
        if let Some(made) = s.casting {
            if made.bell {
                let site = self.can_rope(s).then(|| self.bell_site(s)).flatten();
                options.extend(site.map(|hex| (Goal::Rig(hex), 0.40)));
            } else if s.owes.is_some() {
                // Блестящее дарят духу охотнее, чем еду.
                options.extend(self.altar(s).map(|hex| (Goal::Dedicate(hex), 0.57)));
            } else {
                options.extend(self.dear(s).map(|id| (Goal::Bestow(id), 0.42)));
            }
            return;
        }
        if s.holds(Truth::Casts)
            && self.others_after(i, |g| matches!(g, Goal::Cast(_))) == 0.0
            && let Some(bell) = self.to_cast(s)
            && self.has_metal(s)
        {
            options.push((Goal::Cast(bell), 0.35));
        }
    }

    /// Расплавить и вылить в ямку.
    pub(crate) fn cast(&mut self, i: usize, bell: bool) -> bool {
        if !self.hot() || self.settlers[i].casting.is_some() {
            return false;
        }
        let ore = match self.settlers[i].soft_ore() {
            Some(ore) => {
                self.settlers[i].ore = None;
                ore
            }
            None => match self.yard.spill.take() {
                Some(ore) => ore,
                None => return false,
            },
        };
        let now = self.tick;
        self.stats.cast += 1;
        // Вышло с пустотой внутри и звякнуло о камень.
        let hollow = !bell
            && !self.settlers[i].holds(Truth::Rings)
            && self.dawns(i, Glimpse::Truth(Truth::Rings), self.odds(Chance::RingHint));
        if hollow {
            self.discover(i, Truth::Rings, "случай");
        }
        let bell = bell || hollow;
        let keeps = !bell && self.keeps_charm(&self.settlers[i]);
        let s = &mut self.settlers[i];
        if keeps {
            s.charm = Some(Charm { ore, by: s.id });
            s.feel(("своя подвеска", 5.0), now + 2 * FEELING_TICKS);
        } else {
            s.casting = Some(Casting { ore, bell });
        }
        s.speech = Some((if bell { "Звенит!" } else { "Гляди, как блестит!" }, now + 50));
        let line = format!("{}: из мягкого металла отлит{}", s.name, if bell { " бубенец" } else { "а подвеска" });
        self.log(line);
        true
    }

    // --- подвеска ---

    pub(crate) fn bestow(&mut self, i: usize, id: u32) -> bool {
        let Some(j) = self.settlers.iter().position(|o| o.id == id && o.charm.is_none()) else { return false };
        if self.settlers[j].asleep() || self.settlers[j].pos.distance(self.settlers[i].pos) > 2 {
            return false;
        }
        let Some(made) = self.settlers[i].casting.take_if(|c| !c.bell) else { return false };
        let (by, now) = (self.settlers[i].id, self.tick);
        let until = now + 2 * FEELING_TICKS;
        self.settlers[i].feel(("подарок по душе", 4.0), until);
        let o = &mut self.settlers[j];
        o.charm = Some(Charm { ore: made.ore, by });
        o.feel(("подвеска в подарок", 8.0), until);
        o.speech = Some(("Это мне? Какая красота!", now + 50));
        self.change_bond(by, id, 7.0);
        self.stats.bestowed += 1;
        self.log(format!("Подвеска в подарок: {} от {}", self.settlers[j].name, self.settlers[i].name));
        true
    }

    /// Положить подвеску духу.
    pub(crate) fn dedicate(&mut self, i: usize, hex: Hex) -> bool {
        if self.settlers[i].owes.is_none() {
            return false;
        }
        let Some(made) = self.settlers[i].casting.take_if(|c| !c.bell) else { return false };
        self.stats.dedicated += 1;
        self.lay_gift(i, Gift::Charm(made.ore), hex)
    }

    /// Во сколько раз такой дар приятнее еды.
    pub(crate) fn worth_of(&self, gift: Gift) -> f32 {
        if let Gift::Charm(_) = gift { self.law(Law::CharmPleases) } else { 1.0 }
    }

    // --- бубенец ---

    /// Есть ли верёвка или волокно на неё.
    fn can_rope(&self, s: &Settler) -> bool {
        let twist = s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.makes(s, Craft::Binding);
        s.has_rope || (twist && self.stock(Item::Fiber) >= crate::act::ROPE_FIBER)
    }

    /// Вешают на краю двора, подальше от других бубенцов. У самой кромки нельзя: свет то и дело отступает,
    /// и бубенец пропал бы.
    fn bell_site(&self, s: &Settler) -> Option<Hex> {
        let edge = |h: &Hex| (HOME_RADIUS - 1..=HOME_RADIUS).contains(&h.distance(self.yard.pos));
        let apart = |h: Hex| self.yard.bells.iter().map(|b| b.pos.distance(h)).min().unwrap_or(0);
        let spots = self.reachable(s.pos, false).into_iter().filter(|(h, _)| self.vacant(*h));
        if let Some(bed) = self.bed_to_ring(s) {
            let beside = spots.filter(|(h, _)| h.distance(bed) <= CORD);
            return beside.min_by_key(|&(h, d)| (h.distance(bed), d, h.q, h.r)).map(|x| x.0);
        }
        spots.filter(|(h, _)| edge(h)).min_by_key(|&(h, d)| (std::cmp::Reverse(apart(h)), d, h.q, h.r)).map(|x| x.0)
    }

    pub(crate) fn rig(&mut self, i: usize, hex: Hex) -> bool {
        if !self.is_safe(hex) || self.built_on(hex) || !self.settlers[i].has_rope {
            return false;
        }
        let Some(made) = self.settlers[i].casting.take_if(|c| c.bell) else { return false };
        let (s, now) = (&mut self.settlers[i], self.tick);
        s.has_rope = false;
        s.speech = Some(("Пусть звенит на ветру", now + 50));
        let bell = Bell { pos: hex, ore: made.ore, by: s.id, rang_at: None, alarm: false, touched: true };
        let line = format!("{}: на краю двора висит бубенец", s.name);
        self.yard.bells.push(bell);
        self.stats.bells += 1;
        self.log(line);
        true
    }

    /// Не задел ли кто верёвку. Свои её обходят, а тени, роюн и идущие под чарами её не замечают.
    fn chime(&mut self) {
        if self.yard.bells.is_empty() {
            return;
        }
        // Забытое место тьма забирает вместе с бубенцом.
        let before = self.yard.bells.len();
        let tiles = &self.tiles;
        self.yard.bells.retain(|b| tiles.contains_key(&b.pos));
        if self.yard.bells.len() < before {
            self.stats.bells_lost += (before - self.yard.bells.len()) as u32;
            self.log("Бубенец пропал во тьме".into());
        }
        for k in 0..self.yard.bells.len() {
            let bell = self.yard.bells[k];
            let shade = self.shades.iter().position(|x| x.held.is_none() && x.pos.distance(bell.pos) <= CORD);
            let dreamer = self.settlers.iter().position(|s| s.spell.is_some() && s.pos.distance(bell.pos) <= CORD);
            let up = |r: &crate::Rooter| r.temper != crate::Temper::Sleeps && r.pos.distance(bell.pos) <= CORD;
            let rooter = self.rooters().iter().position(up);
            let touched = shade.is_some() || dreamer.is_some() || rooter.is_some();
            self.yard.bells[k].touched = touched;
            let rested = bell.rang_at.is_none_or(|at| self.tick >= at + REST);
            if touched && !bell.touched && rested {
                (self.yard.bells[k].rang_at, self.yard.bells[k].alarm) = (Some(self.tick), shade.is_some());
                self.ring(bell.pos, shade, dreamer);
                if let Some(k) = rooter {
                    let at = self.rooters()[k].pos;
                    self.rooter_hears(k, self.loudness(BELL_DIN, bell.pos, at));
                }
            }
        }
    }

    fn ring(&mut self, at: Hex, shade: Option<usize>, dreamer: Option<usize>) {
        let now = self.tick;
        self.stats.rung += 1;
        if let Some(k) = shade {
            // Тень вздрагивает и теряет решимость.
            (self.shades[k].nerve, self.shades[k].windup) = (0.0, 0);
        }
        let roll = |w: &World, id: u32| noise::hash01(w.seed ^ 743, now as i64, id as i64, 0);
        if let Some(i) = dreamer
            && roll(self, self.settlers[i].id) < self.odds(Chance::BellBreaks)
        {
            self.break_spell(i);
            let s = &mut self.settlers[i];
            s.speech = Some(("Звенит?.. Куда это я?", now + 40));
            let line = format!("{}: бубенец не дал уйти во тьму", s.name);
            self.stats.bell_saved += 1;
            self.log(line);
        }
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            let loud = self.loudness(BELL_DIN, at, s.pos);
            if loud == 0.0 || !s.asleep() || roll(self, s.id) >= self.odds(Chance::BellWakes) * loud * s.light_sleeper()
            {
                continue;
            }
            self.rethink(i);
            let s = &mut self.settlers[i];
            s.drowsy = true;
            s.given_up.push((Goal::Sleep, now + 60));
            s.speech = Some(("Бубенец!..", now + 30));
        }
        // Кто не спит и знает о тьме, тот понимает, о чём звон.
        let hears =
            |s: &Settler| !s.asleep() && s.spell.is_none() && !s.heedless() && self.loudness(BELL_DIN, at, s.pos) > 0.0;
        let ears: Vec<usize> = (0..self.settlers.len()).filter(|&i| hears(&self.settlers[i])).collect();
        let Some(&near) = ears.iter().min_by_key(|&&i| self.settlers[i].pos.distance(at)) else { return };
        self.settlers[near].speech = Some(("Звенит! Кто там?", now + 40));
        self.discover(near, Truth::BellGuards, "звон");
        for i in ears {
            self.settlers[i].realize(Truth::BellGuards, Source::Seen);
        }
    }

    /// Где только что звенело из-за тени.
    pub(crate) fn alarm(&self) -> Option<Hex> {
        let fresh = |b: &&Bell| b.alarm && b.rang_at.is_some_and(|at| self.tick < at + ALARM);
        self.yard.bells.iter().filter(fresh).max_by_key(|b| b.rang_at).map(|b| b.pos)
    }

    /// Тень отогнали.
    pub(crate) fn quell(&mut self, near: Hex, reach: u32) {
        for b in self.yard.bells.iter_mut().filter(|b| b.pos.distance(near) <= reach) {
            b.alarm = false;
        }
    }
}
