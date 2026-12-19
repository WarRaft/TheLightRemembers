//! Дом: мебель, которую люди сами мастерят, сами расставляют и считают своей.

use crate::plan::Action;
use crate::{Cut, Hex, Item, Settler, Slots, Terrain, World, noise};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Bed,
    Table,
    Bench,
}

impl Piece {
    /// Сколько дров уходит на саму вещь.
    /// Каркас постели вяжут из палок, а стол и лавку сбивают из поленьев.
    /// Когда появятся доски, столько же их уйдёт, чтобы перебрать грубое.
    pub fn wood(self) -> (Cut, u32) {
        match self {
            Piece::Bed => (Cut::Stick, 6),
            Piece::Table => (Cut::Billet, 4),
            Piece::Bench => (Cut::Billet, 2),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Piece::Bed => "постель",
            Piece::Table => "стол",
            Piece::Bench => "лавка",
        }
    }

    /// Кого, что: для «мастерить — …».
    pub(crate) fn object(self) -> &'static str {
        if self == Piece::Bench { "лавку" } else { self.label() }
    }
}

/// Этот круг костёр освещает, даже догорая.
pub(crate) const HOME_RADIUS: u32 = 4;
/// Травы на набивку одной постели.
pub const BED_FIBER: u32 = 4;
/// Дрова, которые мастера не трогают: они для костра.
const WOOD_RESERVE: u32 = 4;

#[derive(Clone, Debug)]
pub struct Furniture {
    pub pos: Hex,
    pub piece: Piece,
    /// Чьё это; стол общий.
    pub owner: Option<u32>,
    /// Постель без набивки — ещё не постель.
    pub done: bool,
    /// Из ровных досок, а не из поленьев: и видно, и сидеть приятнее.
    pub fine: bool,
}

impl World {
    pub fn furniture(&self) -> &[Furniture] {
        &self.furniture
    }

    pub fn furniture_at(&self, hex: Hex) -> Option<&Furniture> {
        self.furniture.iter().find(|f| f.pos == hex)
    }

    pub fn table(&self) -> Option<Hex> {
        self.furniture.iter().find(|f| f.piece == Piece::Table).map(|f| f.pos)
    }

    /// Вещь этого человека, пусть и недоделанная.
    pub fn owned(&self, id: u32, piece: Piece) -> Option<&Furniture> {
        self.furniture.iter().find(|f| f.piece == piece && f.owner == Some(id))
    }

    pub(crate) fn is_bench(&self, hex: Hex) -> bool {
        self.furniture_at(hex).is_some_and(|f| f.piece == Piece::Bench)
    }

    /// Сидит на лавке, а не проходит мимо неё.
    pub fn sitting(&self, s: &Settler) -> bool {
        let leaving = s.plan.front().is_some_and(|a| {
            *a != Action::Linger && (a.slots() == Slots::LEGS || matches!(a, Action::Search(..) | Action::Stray(..)))
        });
        !leaving && s.path.is_empty() && self.is_bench(s.pos)
    }

    /// Лежит ли в постели, а не на голой земле.
    pub fn in_bed(&self, s: &Settler) -> bool {
        s.asleep() && self.furniture_at(s.pos).is_some_and(|f| f.piece == Piece::Bed && f.done)
    }

    pub(crate) fn bed_for(&self, s: &Settler) -> Option<Hex> {
        let bed = self.owned(s.id, Piece::Bed)?;
        (bed.done && self.is_safe(bed.pos) && !self.occupied(bed.pos, s.id)).then_some(bed.pos)
    }

    /// Куда сесть: на своё место, а если его нет или оно занято — на любое.
    pub(crate) fn seat_for(&self, s: &Settler) -> Option<Hex> {
        self.furniture
            .iter()
            .filter(|f| f.piece == Piece::Bench && self.is_safe(f.pos) && !self.occupied(f.pos, s.id))
            .min_by_key(|f| {
                let foe = |o: &Settler| o.pos.distance(f.pos) <= 1 && o.id != s.id && self.avoids(s, o.id);
                let beside_foe = self.settlers.iter().any(foe);
                (beside_foe, f.owner != Some(s.id), f.pos.distance(s.pos), f.pos.q, f.pos.r)
            })
            .map(|f| f.pos)
    }

    /// Кто расселся на чужом месте.
    pub(crate) fn seat_thief(&self, id: u32) -> Option<u32> {
        let mine = self.owned(id, Piece::Bench)?.pos;
        self.settlers.iter().find(|o| o.id != id && o.pos == mine && self.sitting(o)).map(|o| o.id)
    }

    /// Оставшееся без хозяина переходит тому, у кого такого нет.
    pub(crate) fn inherit(&mut self, i: usize) {
        let id = self.settlers[i].id;
        for piece in [Piece::Bed, Piece::Bench] {
            if self.owned(id, piece).is_none()
                && let Some(f) = self.furniture.iter_mut().find(|f| f.piece == piece && f.owner.is_none())
            {
                f.owner = Some(id);
            }
        }
    }

    /// Чего этому человеку не хватает в доме, в порядке важности.
    pub(crate) fn lacks_at_home(&self, id: u32) -> Option<Piece> {
        if self.owned(id, Piece::Bed).is_none_or(|b| !b.done) {
            Some(Piece::Bed)
        } else if self.table().is_none() {
            Some(Piece::Table)
        } else if self.owned(id, Piece::Bench).is_none() {
            Some(Piece::Bench)
        } else {
            None
        }
    }

    /// Что ещё грубое: у кого тесло, тот перебирает для всех, начиная со стола.
    pub(crate) fn rough(&self) -> Option<(Piece, Hex)> {
        let rough = self.furniture.iter().filter(|f| f.piece != Piece::Bed && !f.fine);
        rough.min_by_key(|f| f.piece != Piece::Table).map(|f| (f.piece, f.pos))
    }

    /// Хватает ли запасов, чтобы взяться и закончить.
    pub(crate) fn can_furnish(&self, piece: Piece, hex: Hex) -> bool {
        let framed = self.furniture_at(hex).is_some();
        let have = |cut| self.stock(Item::Wood(cut));
        let enough = match piece.wood() {
            (Cut::Billet, n) => have(Cut::Billet) >= n,
            (cut, n) => have(cut) >= n + WOOD_RESERVE,
        };
        (framed || enough) && (piece != Piece::Bed || self.stock(Item::Fiber) >= BED_FIBER)
    }

    /// Где человек поставил бы эту вещь.
    pub(crate) fn spot_for(&self, s: &Settler, piece: Piece) -> Option<Hex> {
        match piece {
            Piece::Bed => self.bed_spot(s),
            Piece::Table => self.table_spot(),
            Piece::Bench => {
                let around = self.table()?.neighbors();
                let home = self.around_fire(HOME_RADIUS);
                around
                    .into_iter()
                    .filter(|&h| self.vacant(h) && home.contains(&h))
                    .min_by_key(|h| (h.distance(Hex::ORIGIN), h.distance(s.pos), h.q, h.r))
            }
        }
    }

    /// Ровное свободное место. У самого огня не строят: там готовят и греются.
    pub(crate) fn vacant(&self, hex: Hex) -> bool {
        let open = |t: &crate::Tile| {
            matches!(t.terrain, Terrain::Grass | Terrain::Dirt) && t.pelts == 0 && t.logs == 0 && t.crop.is_none()
        };
        hex.distance(Hex::ORIGIN) >= 2
            && self.is_safe(hex)
            && self.tiles.get(&hex).is_some_and(open)
            && self.furniture_at(hex).is_none()
            && !self.hallowed(hex)
            && !self.sites.contains(&hex)
            && self.lamps.iter().all(|l| l.pos != hex)
            && self.settlers.iter().all(|s| s.goal.target() != Some(hex))
    }

    /// Постель ставят подальше от стола и поближе к тем, кто дорог.
    fn bed_spot(&self, s: &Settler) -> Option<Hex> {
        if let Some(frame) = self.owned(s.id, Piece::Bed) {
            return Some(frame.pos);
        }
        let table = self.table().or_else(|| self.table_spot());
        // В прилив круг сжимается: дорога к постели должна идти у самого огня.
        let home = self.around_fire(HOME_RADIUS);
        let cosy = |h: Hex| {
            let neighbours = self.furniture.iter().filter(|f| f.piece == Piece::Bed && f.pos.distance(h) <= 2);
            let company: f32 = neighbours.filter_map(|f| f.owner).map(|o| self.bond(s.id, o) / 100.0).sum();
            let quiet = match h.distance(Hex::ORIGIN) {
                3 => 0.5,
                2 => 0.0,
                // Дальше от огня — только от тесноты.
                _ => -3.0,
            };
            let taste = noise::hash01(self.seed ^ 61, s.id as i64, h.q as i64, h.r as i64);
            company + quiet + 0.4 * taste
        };
        ring(2)
            .chain(ring(3))
            .chain(ring(HOME_RADIUS as i32))
            .filter(|&h| self.vacant(h) && home.contains(&h) && table.is_none_or(|t| t.distance(h) > 1))
            .max_by(|&a, &b| cosy(a).total_cmp(&cosy(b)))
    }

    /// Стол непроходим, поэтому он не должен ничего перегородить,
    /// а вокруг него нужно место для лавок.
    fn table_spot(&self) -> Option<Hex> {
        let open = |h: Hex| self.tiles.get(&h).is_some_and(|t| t.terrain.passable());
        let home = self.around_fire(HOME_RADIUS);
        ring(3)
            .filter(|&h| self.vacant(h) && home.contains(&h) && self.settlers.iter().all(|s| s.pos != h))
            .filter(|h| {
                // Свободные соседи идут одной дугой — значит обойти можно всегда.
                let around = h.neighbors();
                (0..6).filter(|&k| open(around[k]) && !open(around[(k + 1) % 6])).count() <= 1
            })
            .map(|h| (h.neighbors().into_iter().filter(|&n| self.vacant(n) && home.contains(&n)).count(), h.q, h.r))
            .filter(|&(seats, ..)| seats >= 3)
            .max()
            .map(|(_, q, r)| Hex::new(q, r))
    }
}

/// Гексы ровно в стольких шагах от костра.
fn ring(radius: i32) -> impl Iterator<Item = Hex> {
    let side = -radius..=radius;
    side.clone()
        .flat_map(move |q| side.clone().map(move |r| Hex::new(q, r)))
        .filter(move |h| h.distance(Hex::ORIGIN) == radius as u32)
}
