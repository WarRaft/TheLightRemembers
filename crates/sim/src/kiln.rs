//! Печь. Костёр отдаёт жар всем сторонам сразу, а кирпичный свод его копит, поэтому только печь,
//! и только на древесном угле, берёт твёрдые металлы. На костре варят, сушат и обжигают. Света она почти не даёт: он заперт внутри вместе с жаром.
//!
//! Додумываются до неё у костра, обложенного кирпичом: кирпич раскаляется и не остывает.
//! Сложить свод — ремесло со своими секретами, неудачный оседает.

use std::ops::RangeInclusive;

use crate::craft::Craft;
use crate::lore::{Fuel, Truth};
use crate::soil::{HEARTH, LAYER, Matter};
use crate::{Cube, Goal, Hex, Item, Settler, World};

/// Столько кирпичей уходит на печь.
pub const KILN: usize = 9;
/// Сколько кирпичей пропадает, когда свод оседает.
const RUBBLE: usize = 3;
/// Сколько огня влезает в топку.
const FIREBOX: f32 = 8.0;
/// Меньше этого на одно дело не хватит.
const ENOUGH: f32 = 3.0;

#[derive(Clone, Debug)]
pub struct Kiln {
    pub pos: Hex,
    pub bricks: Vec<Cube>,
    /// Свод стоит, можно топить.
    pub done: bool,
    /// Огонь в топке.
    pub fuel: f32,
}

impl Kiln {
    pub fn lit(&self) -> bool {
        self.fuel > 0.0
    }

    /// Хватит ли огня, чтобы довести дело до конца.
    pub(crate) fn ready(&self) -> bool {
        self.fuel >= ENOUGH
    }

    pub(crate) fn feed(&mut self, fire: f32) {
        self.fuel = (self.fuel + fire).min(FIREBOX);
    }

    /// Тёмный кирпич плотнее, и дров на тот же жар уходит меньше.
    fn appetite(&self) -> f32 {
        let dense = self.bricks.iter().map(|b| b.grade as f32).sum::<f32>() / self.bricks.len().max(1) as f32;
        1.0 / (90.0 + 25.0 * dense)
    }
}

impl World {
    /// Печь или то, что от неё уже сложили.
    pub fn kiln(&self) -> Option<&Kiln> {
        self.yard.kiln.as_ref()
    }

    /// Печь, которой уже можно пользоваться.
    pub(crate) fn furnace(&self) -> Option<&Kiln> {
        self.yard.kiln.as_ref().filter(|k| k.done)
    }

    /// Где куют и обжигают.
    pub fn forge_place(&self) -> Hex {
        self.furnace().map_or(self.yard.pos, |k| k.pos)
    }

    /// Не пройти: здесь стол, печь или куча дров.
    pub(crate) fn blocked(&self, hex: Hex) -> bool {
        self.furniture.iter().any(|f| f.piece == crate::Piece::Table && f.pos == hex)
            || self.yards().any(|y| {
                y.kiln.as_ref().is_some_and(|k| k.pos == hex) || y.mound.as_ref().is_some_and(|m| m.pos == hex)
            })
    }

    fn kiln_site(&self) -> Option<Hex> {
        self.yard.kiln.as_ref().map_or_else(|| self.nook(2..=3), |k| Some(k.pos))
    }

    /// Место недалеко от огня, где можно поставить непроходимое и ничего не перегородить.
    pub(crate) fn nook(&self, far: RangeInclusive<u32>) -> Option<Hex> {
        let open = |h: Hex| self.tiles.get(&h).is_some_and(|t| t.terrain.passable()) && !self.blocked(h);
        let fits = |h: &Hex| {
            let around = h.neighbors();
            let gaps = (0..6).filter(|&k| open(around[k]) && !open(around[(k + 1) % 6])).count();
            far.contains(&h.distance(self.yard.pos)) && self.vacant(*h) && gaps <= 1 && around.into_iter().any(open)
        };
        let seats = |h: Hex| self.furniture.iter().filter(|f| f.pos.distance(h) <= 1).count();
        self.around_fire(far.end() + 1)
            .into_iter()
            .filter(fits)
            .min_by_key(|&h| (h.distance(self.yard.pos), seats(h), h.q, h.r))
    }

    /// Хочет ли кто-нибудь печь.
    pub(crate) fn wants_kiln(&self) -> bool {
        self.furnace().is_none()
            && self.yard.hearth.len() == HEARTH
            && self.settlers.iter().any(|s| s.holds(Truth::BrickHolds))
    }

    /// Сколько кирпичей нести к печи за раз.
    pub(crate) fn kiln_bricks(&self, s: &Settler) -> u32 {
        let space = (KILN - self.yard.kiln.as_ref().map_or(0, |k| k.bricks.len())) as u32;
        self.load_of_bricks(s, space)
    }

    /// Складывать печь: ради неё же и обжигают кирпич.
    pub(crate) fn weigh_kiln(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let knows = s.holds(Truth::BrickHolds) && self.makes(s, Craft::Masonry);
        let busy = self.others_after(i, |g| matches!(g, Goal::Raise(_))) > 0.0;
        if !knows || busy || !self.wants_kiln() || s.carry.is_some() || !self.hot() {
            return;
        }
        let clay = self.stock(Item::Cube(Matter::Clay)) >= LAYER && s.holds(Truth::Burns(Fuel::Clay));
        if self.stock(Item::Cube(Matter::Brick)) == 0 && (!clay || self.potless()) {
            return;
        }
        // Кто уже видел, что руде мало жара, тот знает, зачем печь.
        let need = if self.lacks_heat(s) { 0.46 } else { 0.36 };
        options.extend(self.kiln_site().map(|hex| (Goal::Raise(hex), need)));
    }

    /// Уложить кирпичи. С последним решается, удержится ли свод.
    pub(crate) fn raise_kiln(&mut self, i: usize, n: u32, hex: Hex) -> bool {
        let begun = self.yard.kiln.as_ref().map(|k| (k.pos, k.done, k.bricks.len()));
        let free = begun.map_or(self.is_safe(hex) && !self.built_on(hex), |k| k.0 == hex && !k.1);
        if !free || self.settlers.iter().any(|s| s.pos == hex) {
            return false;
        }
        let space = (KILN - begun.map_or(0, |k| k.2)) as u32;
        let bricks = self.spend_cubes(i, Matter::Brick, n.min(space));
        if bricks.is_empty() {
            return false;
        }
        if let Some(tile) = self.tiles.get_mut(&hex) {
            (tile.growth, tile.crop, tile.logs) = (0, None, 0);
        }
        let fresh = || Kiln { pos: hex, bricks: Vec::new(), done: false, fuel: 0.0 };
        let kiln = self.yard.kiln.get_or_insert_with(fresh);
        kiln.bricks.extend(bricks);
        if kiln.bricks.len() < KILN {
            return true;
        }
        let stands = self.attempt(i, Craft::Masonry);
        if let Some(kiln) = &mut self.yard.kiln {
            kiln.done = stands;
            if !stands {
                kiln.bricks.truncate(KILN - RUBBLE);
            }
        }
        if stands {
            self.stats.kilns += 1;
            let name = self.settlers[i].name;
            self.log(format!("{name}: печь стоит, жар в ней сильнее, чем в костре"));
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn give_kiln(&mut self, pos: Hex) {
        let bricks = vec![Cube { matter: Matter::Brick, grade: 0 }; KILN];
        self.yard.kiln = Some(Kiln { pos, bricks, done: true, fuel: FIREBOX });
    }

    /// Работая у обложенного костра, замечают, что кирпич раскаляется и держит жар.
    pub(crate) fn notice_brick(&mut self, i: usize) {
        if self.yard.hearth.len() == HEARTH && !self.settlers[i].holds(Truth::BrickHolds) {
            self.witness(i, Truth::BrickHolds);
            self.settlers[i].speech = Some(("Огонь спал, а кирпич всё красный!", self.tick + 40));
        }
    }

    pub(crate) fn burn_kiln(&mut self) {
        if let Some(kiln) = &mut self.yard.kiln {
            kiln.fuel = (kiln.fuel - kiln.appetite()).max(0.0);
        }
    }
}
