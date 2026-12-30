//! Дом: мебель, которую люди сами мастерят, сами расставляют и считают своей.
//!
//! Спят сперва на охапке травы, потом в кровати из бамбука, а когда есть металл — из досок.
//! Из чего вещь, видно сразу, и одинаковые на вид одинаковы и на деле.

use crate::act::ROPE_FIBER;
use crate::lore::{Thing, Tool};
use crate::plan::Action;
use crate::yard::SPAN;
use crate::{Cut, Hex, Item, Settler, Slots, Truth, World, noise};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Bed,
    Table,
    Bench,
}

/// Из чего вещь сделана: от простого к лучшему.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Make {
    Grass,
    Cane,
    Plank,
}

impl Make {
    pub fn label(self) -> &'static str {
        match self {
            Make::Grass => "из травы",
            Make::Cane => "из бамбука",
            Make::Plank => "из досок",
        }
    }
}

impl Piece {
    /// Что уходит на вещь. На бамбук нужна ещё и верёвка.
    pub fn cost(self, make: Make) -> (Item, u32) {
        let n = match self {
            Piece::Bed | Piece::Table => 6,
            Piece::Bench => 3,
        };
        match make {
            Make::Grass => (Item::Fiber, BED_FIBER),
            Make::Cane => (Item::Cane, n),
            Make::Plank => (Item::Wood(Cut::Plank), if self == Piece::Bench { 2 } else { 4 }),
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

#[derive(Clone, Debug)]
pub struct Furniture {
    pub pos: Hex,
    pub piece: Piece,
    /// Чьё это; стол общий.
    pub owner: Option<u32>,
    /// Слежавшаяся лежанка — уже не постель, пока не постелют свежей травы.
    pub done: bool,
    pub make: Make,
    /// 1 — новая вещь, 0 — развалилась. Доски не изнашиваются.
    pub state: f32,
    /// Узор стойкой краской. С новыми досками пропадает и он.
    pub paint: Option<crate::Paint>,
}

impl World {
    pub fn furniture(&self) -> &[Furniture] {
        &self.furniture
    }

    pub fn furniture_at(&self, hex: Hex) -> Option<&Furniture> {
        self.furniture.iter().find(|f| f.pos == hex)
    }

    /// Стол, что стоит неподалёку, у какого бы костра это ни было.
    pub fn table_by(&self, hex: Hex) -> Option<Hex> {
        let tables = self.furniture.iter().filter(|f| f.piece == Piece::Table).map(|f| f.pos);
        tables.filter(|t| t.distance(hex) <= 2 * SPAN).min_by_key(|t| (t.distance(hex), t.q, t.r))
    }

    pub fn table(&self) -> Option<Hex> {
        self.furniture.iter().find(|f| f.piece == Piece::Table && self.in_yard(f.pos)).map(|f| f.pos)
    }

    /// Вещь этого человека, пусть и недоделанная.
    pub fn owned(&self, id: u32, piece: Piece) -> Option<&Furniture> {
        let home = self.person(id).map_or(self.yard.pos, |s| s.hearth);
        let here = |f: &Furniture| self.yards.is_empty() || f.pos.distance(home) <= SPAN;
        self.furniture.iter().find(|f| f.piece == piece && f.owner == Some(id) && here(f))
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
            .filter(|f| {
                f.piece == Piece::Bench && self.in_yard(f.pos) && self.is_safe(f.pos) && !self.occupied(f.pos, s.id)
            })
            .filter(|f| !self.spoken_for(s, f.pos))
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
                && let Some(k) =
                    self.furniture.iter().position(|f| f.piece == piece && f.owner.is_none() && self.in_yard(f.pos))
            {
                self.furniture[k].owner = Some(id);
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

    /// Что ещё не из досок: у кого тесло, тот перебирает для всех, начиная со стола.
    pub(crate) fn rough(&self) -> Option<(Piece, Hex)> {
        let rough = self.furniture.iter().filter(|f| f.make != Make::Plank && f.done && self.in_yard(f.pos));
        let order = |p| [Piece::Table, Piece::Bench, Piece::Bed].iter().position(|&x| x == p);
        rough.min_by_key(|f| order(f.piece)).map(|f| (f.piece, f.pos))
    }

    /// Чья лежанка просится на бамбук: сперва своя, потом чужие.
    pub(crate) fn lowly(&self, s: &Settler) -> Option<Hex> {
        let beds = self.furniture.iter().filter(|f| f.piece == Piece::Bed && f.make == Make::Grass && f.done);
        let beds = beds.filter(|f| self.in_yard(f.pos));
        let key = |f: &&Furniture| (f.owner != Some(s.id), f.pos.q, f.pos.r);
        beds.filter(|f| !self.occupied(f.pos, s.id)).min_by_key(key).map(|f| f.pos)
    }

    /// Хватает ли запасов, чтобы взяться и закончить.
    pub(crate) fn can_furnish(&self, s: &Settler, piece: Piece) -> bool {
        if piece == Piece::Bed {
            return self.stock(Item::Fiber) >= BED_FIBER;
        }
        self.can_lash(s, piece)
    }

    /// Знает ли человек, как вязать бамбук, и есть ли из чего.
    pub(crate) fn can_lash(&self, s: &Settler, piece: Piece) -> bool {
        let (item, n) = piece.cost(Make::Cane);
        let twist = s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.stock(Item::Fiber) >= ROPE_FIBER;
        self.lashes(s) && self.stock(item) + s.carried(item) >= n && (s.has_rope || twist)
    }

    /// Вещью попользовались ещё раз. Сколько она служит, решает сама трава и сам бамбук этого мира.
    pub(crate) fn wear_out(&mut self, k: usize) {
        let roll = |salt| noise::hash01(self.seed ^ 317, salt, 0, 0);
        let uses = match self.furniture[k].make {
            Make::Grass => 4.0 + 5.0 * roll(0),
            Make::Cane => 30.0 + 40.0 * roll(1),
            Make::Plank => return,
        };
        let f = &mut self.furniture[k];
        f.state = (f.state - 1.0 / uses).max(0.0);
        if f.state > 0.0 {
            return;
        }
        let (piece, make) = (f.piece, f.make);
        if piece == Piece::Bed {
            // От кровати остаётся старая подстилка.
            (f.make, f.done) = (Make::Grass, false);
        } else {
            self.furniture.remove(k);
        }
        if make == Make::Cane {
            self.log(format!("{} {} — больше не держится", piece.label(), make.label()));
        }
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
                    .min_by_key(|h| (h.distance(self.yard.pos), h.distance(s.pos), h.q, h.r))
            }
        }
    }

    /// Ровное свободное место. У самого огня не строят: там готовят и греются.
    pub(crate) fn vacant(&self, hex: Hex) -> bool {
        let open = |t: &crate::Tile| t.plain() && t.heap.is_empty();
        self.to_fire(hex) >= 2
            && self.is_safe(hex)
            && self.tiles.get(&hex).is_some_and(open)
            && self.furniture_at(hex).is_none()
            && !self.heaped(hex)
            && !self.hallowed(hex)
            && !self.sites.contains(&hex)
            && self.chores.iter().all(|c| c.0 != hex)
            && self.lamps.iter().all(|l| l.pos != hex)
            && !self.blocked(hex)
            && self.yards().all(|y| y.pit.as_ref().is_none_or(|p| p.pos != hex))
            && self.bells().all(|b| b.pos != hex)
            && self.hoards.iter().all(|h| h.pos != hex)
            && !self.lined_at(hex)
            && !self.den_at(hex)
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
            let quiet = match h.distance(self.yard.pos) {
                3 => 0.5,
                2 => 0.0,
                // Дальше от огня — только от тесноты.
                _ => -3.0,
            };
            let taste = noise::hash01(self.seed ^ 61, s.id as i64, h.q as i64, h.r as i64);
            // Кто знает, что шум будит, выбирает место потише.
            let hush = if s.holds(Truth::SleepApart) { 8.0 * self.hubbub_at(h) } else { 0.0 };
            company + quiet + 0.4 * taste - hush
        };
        ring(self.yard.pos, 2)
            .chain(ring(self.yard.pos, 3))
            .chain(ring(self.yard.pos, HOME_RADIUS as i32))
            .filter(|&h| self.vacant(h) && home.contains(&h) && table.is_none_or(|t| t.distance(h) > 1))
            .max_by(|&a, &b| cosy(a).total_cmp(&cosy(b)))
    }

    /// Стол непроходим, поэтому он не должен ничего перегородить,
    /// а вокруг него нужно место для лавок.
    pub(crate) fn table_spot(&self) -> Option<Hex> {
        let open = |h: Hex| self.tiles.get(&h).is_some_and(|t| t.terrain.passable()) && !self.blocked(h);
        let home = self.around_fire(HOME_RADIUS);
        ring(self.yard.pos, 3)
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
fn ring(centre: Hex, radius: i32) -> impl Iterator<Item = Hex> {
    let side = -radius..=radius;
    side.clone()
        .flat_map(move |q| side.clone().map(move |r| Hex::new(centre.q + q, centre.r + r)))
        .filter(move |h| h.distance(centre) == radius as u32)
}
