//! Древесный уголь. Металл, годный на инструмент, дровам не поддаётся: нужен уголь, а он выходит
//! из дерева, которое тлело без воздуха. Дрова укрывают землёй и ждут: сперва валит белый дым,
//! потом он синеет и редеет, а когда пропадёт, кучу раскапывают.
//!
//! К мысли этой приходят те, кто видел, что дерево горит, а земля глушит огонь.

use crate::craft::Craft;
use crate::lore::{Fuel, Truth};
use crate::soil::{LAYER, Matter};
use crate::wood::{Logs, TORCH_STICKS};
use crate::{Breed, Cube, Cut, Fate, Goal, Hex, Item, Ore, Settler, World};

/// Столько тиков горн держит жар на одном угле.
const GLOW: u64 = 900;
/// Сколько огня даёт уголь сам по себе.
pub(crate) const CHAR_FIRE: f32 = 2.0;
/// Про запас держат столько.
const RESERVE: u32 = 2;

/// Куча дров под землёй.
#[derive(Clone, Debug)]
pub struct Mound {
    pub pos: Hex,
    pub cut: Cut,
    pub wood: Logs,
    /// Чем укрыта. Пусто — дрова ещё лежат открыто.
    pub cover: Vec<Cube>,
    /// С какого тика тлеет и когда дотлеет.
    pub(crate) since: u64,
    pub(crate) until: u64,
}

/// Что видно над кучей. По дыму и судят, пора ли её раскапывать.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoke {
    /// Дрова ещё не укрыты.
    Bare,
    White,
    Blue,
    Gone,
}

/// Сколько дров такого вида укладывают в кучу: ровно охапка.
fn armful(cut: Cut) -> u32 {
    cut.fits(2).min(8)
}

impl World {
    pub fn mound(&self) -> Option<&Mound> {
        self.yard.mound.as_ref()
    }

    pub fn smoke(&self) -> Smoke {
        match &self.yard.mound {
            Some(m) if m.cover.is_empty() => Smoke::Bare,
            Some(m) if self.tick >= m.until => Smoke::Gone,
            Some(m) if 2 * (self.tick - m.since) < m.until - m.since => Smoke::White,
            Some(_) => Smoke::Blue,
            None => Smoke::Gone,
        }
    }

    /// Раскалён ли горн углём.
    pub fn coaled(&self) -> bool {
        self.tick < self.yard.coal_until
    }

    /// Есть ли уголь или жар от него.
    pub(crate) fn has_char(&self) -> bool {
        self.coaled() || self.stock(Item::Char) > 0
    }

    /// Подложить уголь в печь.
    pub(crate) fn feed_char(&mut self, hex: Hex, n: u32) -> bool {
        let Some(kiln) = self.yard.kiln.as_mut().filter(|k| k.done && k.pos == hex) else { return false };
        kiln.feed(CHAR_FIRE * n as f32);
        self.yard.coal_until = self.yard.coal_until.max(self.tick) + GLOW * n as u64;
        true
    }

    /// Нужен ли для ближайшей ковки уголь. Незнакомую руду сперва суют просто в огонь.
    pub(crate) fn needs_char(&self, s: &Settler) -> bool {
        let found = || self.nearest_lode(s, s.pos, false).and_then(|h| self.tiles.get(&h)?.vein).map(|v| v.ore);
        let metal = |o: Ore| s.assay(o).is_some_and(|a| matches!(a.nature, Fate::Metal { .. }));
        !self.coaled() && s.ore.or_else(found).is_some_and(metal)
    }

    /// Ждёт ли угля металл: его видели, а инструмента из него нет.
    fn craves_char(&self) -> bool {
        let metal = |s: &Settler| s.assays.iter().any(|a| matches!(a.nature, Fate::Metal { .. }));
        self.stock(Item::Char) < RESERVE
            && self.settlers.iter().any(metal)
            && self.settlers.iter().any(|s| s.adze.is_none() && s.blade.is_none())
    }

    /// Мог бы додуматься: дерево горит, а земля глушит огонь.
    fn guesses_char(&self, s: &Settler) -> bool {
        let smothers = [Fuel::Turf, Fuel::Clay].into_iter().any(|f| s.holds(Truth::Burns(f)));
        s.stung_by(Craft::Charring) || s.holds(Truth::Burns(Fuel::Wood)) && smothers
    }

    /// Не хватает ли земли, чтобы укрыть дрова.
    pub(crate) fn wants_cover(&self) -> bool {
        match &self.yard.mound {
            Some(m) => m.cover.is_empty(),
            None => self.craves_char() && self.settlers.iter().any(|s| self.guesses_char(s)),
        }
    }

    fn cover_at_hand(&self) -> Option<Matter> {
        [Matter::Turf, Matter::Clay].into_iter().find(|&m| self.spare(m) >= LAYER)
    }

    /// Какие дрова не жалко: костёр голодать не должен.
    fn char_wood(&self) -> Option<Cut> {
        let spare = |cut: Cut| {
            let kept = if cut == Cut::Stick { TORCH_STICKS } else { 0 };
            let left = self.firewood() - armful(cut) as f32 * cut.fire();
            self.stock(Item::Wood(cut)) >= armful(cut) + kept && left >= 2.0
        };
        [Cut::Billet, Cut::Stick].into_iter().find(|&c| spare(c))
    }

    /// Что нести к куче: сперва дрова, потом землю. `None` — осталось ждать или раскапывать.
    pub(crate) fn mound_load(&self, s: &Settler) -> Option<(Item, u32)> {
        let bare = self.yard.mound.as_ref().is_some_and(|m| m.cover.is_empty());
        match s.carry {
            Some((Item::Cube(m), n)) if bare && m != Matter::Brick && n >= LAYER => Some((Item::Cube(m), LAYER)),
            Some((Item::Wood(cut), n)) if self.yard.mound.is_none() && n >= armful(cut) && cut != Cut::Log => {
                Some((Item::Wood(cut), armful(cut)))
            }
            Some(_) => None,
            None if bare => self.cover_at_hand().map(|m| (Item::Cube(m), LAYER)),
            None if self.yard.mound.is_none() => self.char_wood().map(|c| (Item::Wood(c), armful(c))),
            None => None,
        }
    }

    pub(crate) fn weigh_char(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        // Начатое доводят до конца, если не нашёлся умелец.
        if let Goal::Char(_) = s.goal
            && (self.smoke() == Smoke::Bare || self.makes(s, Craft::Charring))
        {
            return options.push((s.goal, 0.6));
        }
        if s.carry.is_some() || self.is_high() || self.others_after(i, |g| matches!(g, Goal::Char(_))) > 0.0 {
            return;
        }
        if let Some(mound) = &self.yard.mound {
            // Начатое доделает любой, а раскапывает тот, кто в этом смыслит.
            let score = match self.smoke() {
                Smoke::Bare if self.cover_at_hand().is_some() => 0.42,
                Smoke::Gone if self.makes(s, Craft::Charring) => 0.45,
                _ => return,
            };
            return options.push((Goal::Char(mound.pos), score));
        }
        let ready = self.fire().fuel > 12.0 && self.cover_at_hand().is_some() && self.char_wood().is_some();
        if !ready || !self.makes(s, Craft::Charring) {
            return;
        }
        let eager = match (s.holds(Truth::Char), self.craves_char()) {
            (true, true) => Some(0.40),
            (true, false) => None,
            // Руде мало жара, и мысль ищет, где взять больше.
            (false, true) if self.guesses_char(s) => Some(0.34),
            (false, _) if self.guesses_char(s) => self.urge(s, Craft::Charring),
            _ => None,
        };
        let site = || self.nook(3..=4);
        options.extend(eager.and_then(|e| site().map(|hex| (Goal::Char(hex), e))));
    }

    /// Сложить дрова на месте будущей кучи.
    pub(crate) fn stack_mound(&mut self, i: usize, cut: Cut, n: u32, hex: Hex) -> bool {
        let taken = self.yard.mound.is_some() || self.built_on(hex) || self.settlers.iter().any(|s| s.pos == hex);
        if taken || !self.is_safe(hex) || n < armful(cut) {
            return false;
        }
        if let Some(tile) = self.tiles.get_mut(&hex) {
            (tile.growth, tile.crop, tile.logs) = (0, None, 0);
        }
        let wood = self.spend_logs(i, n, false);
        self.yard.mound = Some(Mound { pos: hex, cut, wood, cover: Vec::new(), since: 0, until: 0 });
        true
    }

    /// Укрыть дрова землёй, подложив под низ уголёк из костра.
    pub(crate) fn cover_mound(&mut self, i: usize, matter: Matter, n: u32, hex: Hex) -> bool {
        let bare = self.yard.mound.as_ref().is_some_and(|m| m.pos == hex && m.cover.is_empty());
        if !bare || matter == Matter::Brick || n < LAYER || self.fire().fuel <= 0.0 {
            return false;
        }
        let cover = self.spend_cubes(i, matter, LAYER);
        // Сколько тлеет куча, решает мир.
        let span = self.law(crate::odds::Law::MoundBurns) as u64;
        let now = self.tick;
        if let Some(mound) = &mut self.yard.mound {
            (mound.cover, mound.since, mound.until) = (cover, now, now + span);
        }
        self.log(format!("{}: дрова тлеют под землёй", self.settlers[i].name));
        true
    }

    /// Раскопать остывшую кучу. Чем жарче порода, тем больше от неё остаётся.
    pub(crate) fn unearth(&mut self, i: usize, hex: Hex) -> bool {
        if self.smoke() != Smoke::Gone || self.settlers[i].carry.is_some() {
            return false;
        }
        let Some(mound) = self.yard.mound.take_if(|m| m.pos == hex) else { return false };
        if !self.attempt(i, Craft::Charring) {
            return false;
        }
        let fire = |b: Breed| mound.wood[b.index()] as f32 * self.heats[b.index()].0 * mound.cut.fire();
        let fire: f32 = Breed::all().into_iter().map(fire).sum();
        // Раскопали горячей — ворвался воздух, и часть угля сгорела.
        let cool = self.cooling();
        let cooled = self.tick >= mound.until + cool;
        let share = if cooled { 1.0 } else { 0.35 + 0.65 * (self.tick - mound.until) as f32 / cool as f32 };
        let n = ((0.6 * fire * share).round() as u32).clamp(1, Item::Char.fits(2));
        if !cooled {
            self.log(format!("{}: уголь вспыхнул на воздухе, часть ушла в пепел", self.settlers[i].name));
        }
        self.reckon(i, cooled);
        self.settlers[i].carry = Some((Item::Char, n));
        self.stats.charred += n;
        self.witness(i, Truth::Char);
        true
    }
}
