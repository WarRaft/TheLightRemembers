//! Тени и вода. В одном мире вода теней держит, в другом они переходят её вброд, как люди,
//! а в третьем идут и по глубокой. Лужа не останавливает никого.
//!
//! Люди закона не знают. Тень раз за разом топчется на том берегу, и кажется, что вода её держит.
//! Веру укрепляет каждый такой случай, а рушит один: стоит увидеть, как тень сама шагнула в воду.
//! Верящий, если рядом тень, не боится промочить ноги и уходит через брод, а дома роет ров.

use crate::house::HOME_RADIUS;
use crate::omen::Rite;
use crate::settler::Trait;
use crate::soil::LAYER;
use crate::terrain::FORD;
use crate::{Goal, Hex, Item, Settler, Terrain, World, noise};

/// Со стольких шагов видно, что делает тень у воды.
pub(crate) const SIGHT: u32 = 8;
/// Сколько тиков тень должна простоять на берегу, чтобы это бросилось в глаза.
const LINGER: u32 = 20;
/// Насколько каждый такой случай убеждает и сколько их нужно любопытному, чтобы сказать наверняка.
const HINT: f32 = 0.15;
const CASES: u32 = 12;

/// Как тени относятся к воде в этом мире.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moat {
    /// Вода их держит.
    Holds,
    /// Идут вброд, а глубокое обходят.
    Wades,
    /// Идут по любой воде.
    Floats,
}

impl Moat {
    pub(crate) fn roll(seed: u64) -> Self {
        match noise::hash01(seed ^ 523, 0, 0, 0) {
            x if x < 0.4 => Moat::Holds,
            x if x < 0.7 => Moat::Wades,
            _ => Moat::Floats,
        }
    }
}

impl World {
    /// Останавливает ли эта вода теней.
    pub(crate) fn bars_shades(&self, hex: Hex) -> bool {
        if self.bridge(hex).is_some_and(|b| b.down()) {
            return false;
        }
        self.depth(hex).is_some_and(|d| match self.moat {
            Moat::Holds => d > 0,
            Moat::Wades => d > FORD,
            Moat::Floats => false,
        })
    }

    /// Уходит ли этот человек от тени через воду.
    pub(crate) fn trusts_water(&self, s: &Settler) -> bool {
        s.believes(Rite::WaterHolds)
            && self
                .shades
                .iter()
                .any(|x| x.held.is_none() && !x.hidden() && x.pos.distance(s.pos) <= SIGHT && !self.is_safe(s.pos))
    }

    /// Кто не спит и видит это место.
    fn onlookers(&self, at: Hex) -> Vec<usize> {
        let sees = |j: &usize| !self.settlers[*j].asleep() && self.settlers[*j].pos.distance(at) <= SIGHT;
        (0..self.settlers.len()).filter(sees).collect()
    }

    /// Тень шагнула с берега в воду. Кто это видел, тот больше на воду не надеется.
    pub(crate) fn shade_wades(&mut self, at: Hex) {
        self.stats.shade_fords += 1;
        let now = self.tick;
        for j in self.onlookers(at) {
            let s = &mut self.settlers[j];
            if s.omen(Rite::WaterHolds).is_some_and(|o| o.disproved) {
                continue;
            }
            let trusted = s.believes(Rite::WaterHolds);
            let o = s.omen_mut(Rite::WaterHolds);
            (o.disproved, o.proven, o.faith) = (true, false, 0.0);
            if trusted {
                s.speech = Some(("Она идёт по воде!", now + 50));
                let name = s.name;
                self.stats.disproved += 1;
                self.log(format!("{name} видит: {}", Rite::WaterHolds.disproof()));
            }
        }
    }

    /// Тень топчется на том берегу и не идёт в воду.
    pub(crate) fn watch_bank(&mut self, k: usize) {
        let shade = &self.shades[k];
        let at = shade.pos;
        let shores: Vec<Hex> = at.neighbors().into_iter().filter(|&h| self.depth(h).is_some_and(|d| d > 0)).collect();
        // Обожжённая и испуганная от людей бежит, и вода тут ни при чём.
        let calm = shade.held.is_none() && shade.grip.is_none() && !shade.burnt && shade.scare == 0;
        if !calm || shores.is_empty() || !self.is_dry(at) {
            self.shades[k].bank = 0;
            return;
        }
        self.shades[k].bank += 1;
        if self.shades[k].bank != LINGER {
            return;
        }
        for j in self.onlookers(at) {
            // Вода должна лежать между человеком и тенью.
            let me = self.settlers[j].pos;
            if shores.iter().any(|h| h.distance(me) < at.distance(me)) {
                self.saw_bank(j);
            }
        }
    }

    pub(crate) fn saw_bank(&mut self, j: usize) {
        let now = self.tick;
        let s = &mut self.settlers[j];
        if s.omen(Rite::WaterHolds).is_some_and(|o| o.disproved || o.proven) {
            return;
        }
        let (was, name, pos) = (s.believes(Rite::WaterHolds), s.name, s.pos);
        let o = s.omen_mut(Rite::WaterHolds);
        o.faith += HINT * (1.0 - o.faith);
        o.plain.1 += 1;
        let seen = o.plain.1;
        if s.believes(Rite::WaterHolds) && !was {
            s.speech = Some(("Воды боится, не идёт!", now + 50));
            self.stats.omens += 1;
            self.log(format!("{name} верит: {}", Rite::WaterHolds.label()));
        } else if s.is(Trait::Curious) && seen >= CASES {
            s.speech = Some(("Проверено: в воду тени не идут", now + 50));
            self.stats.proven += 1;
            self.log(format!("{name}, проверено: {}", Rite::WaterHolds.proof()));
            for i in 0..self.settlers.len() {
                let o = &mut self.settlers[i];
                let near = i == j || (!o.asleep() && o.pos.distance(pos) <= 4);
                // Кто сам видел тень в воде, того не переубедить.
                if near && o.omen(Rite::WaterHolds).is_none_or(|o| !o.disproved) {
                    let o = o.omen_mut(Rite::WaterHolds);
                    (o.proven, o.faith) = (true, 1.0);
                }
            }
        }
    }
}

// Ров. Кто уверился, что вода держит теней, роет кольцо за двором, у кромки, до которой
// сжимается свет в прилив. Начинают от самой воды: докопали гекс до плиты, и вода затекает.
// Один гекс оставляют проходом в сторону леса, чтобы ходить, не мочась.

/// На таком расстоянии от костра роют ров.
pub const MOAT: u32 = HOME_RADIUS + 2;
/// Насколько хочется рыть ров.
const DIG_PULL: f32 = 0.32;
/// Больше этого вода за раз не разливается.
const SPILL: usize = 40;

impl World {
    /// Гексы кольца, где ров уже есть или будет.
    fn moat_ring(&self) -> impl Iterator<Item = Hex> + '_ {
        let r = MOAT as i32;
        (-r..=r).flat_map(move |q| (-r..=r).map(move |s| Hex::new(q, s))).filter(|h| h.distance(Hex::ORIGIN) == MOAT)
    }

    /// Проход: сухой гекс кольца, за которым больше всего деревьев.
    pub fn gate(&self) -> Option<Hex> {
        self.gate.or_else(|| {
            let trees = |h: Hex| {
                let near = |(t, tile): (&Hex, &crate::Tile)| {
                    tile.terrain == Terrain::Tree && t.distance(h) <= 3 && t.distance(Hex::ORIGIN) > MOAT
                };
                self.tiles.iter().filter(|&x| near(x)).count()
            };
            let open = |h: &Hex| self.is_dry(*h) && self.tiles.get(h).is_some_and(|t| t.terrain.passable());
            self.moat_ring().filter(open).max_by_key(|&h| (trees(h), -h.q, -h.r))
        })
    }

    /// Роют ли здесь ров: кто-то верит, что вода держит теней.
    pub fn moat_planned(&self, hex: Hex) -> bool {
        hex.distance(Hex::ORIGIN) == MOAT
            && self.is_dry(hex)
            && Some(hex) != self.gate()
            && self.settlers.iter().any(|s| s.believes(Rite::WaterHolds))
    }

    /// Где копать ров дальше: у самой воды, и сперва то, что уже начали.
    fn moat_spot(&self) -> Option<Hex> {
        let gate = self.gate();
        let water =
            |h: Hex| h.neighbors().iter().any(|n| self.tiles.get(n).is_some_and(|t| t.terrain == Terrain::Water));
        let fit = |h: &Hex| {
            let Some(tile) = self.tiles.get(h) else { return false };
            Some(*h) != gate
                && tile.plain()
                && tile.heap.is_empty()
                && !tile.soils.is_empty()
                && self.is_safe(*h)
                && self.quarry(*h)
                && water(*h)
        };
        self.moat_ring().filter(fit).min_by_key(|h| (self.tiles[h].soils.len(), h.q, h.r))
    }

    /// Верящий роет ров, если есть где.
    pub(crate) fn weigh_moat(&self, i: usize, reach: impl Fn(Hex) -> bool, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if !s.believes(Rite::WaterHolds) || s.carry.is_some_and(|c| !matches!(c.0, Item::Cube(_))) {
            return;
        }
        let Some(hex) = self.moat_spot().filter(|&h| reach(h)) else { return };
        let Some(top) = self.tiles[&hex].soils.last() else { return };
        let goal = Goal::Gather(Item::Cube(top.matter), hex);
        let busy = self.others_after(i, |g| g == goal) > 0.0;
        if !busy && s.room(Item::Cube(top.matter)) >= LAYER {
            options.push((goal, DIG_PULL));
        }
    }

    /// Выкопали до самой плиты: если рядом вода, она затекает сюда и дальше по выкопанному.
    pub(crate) fn seep(&mut self, i: usize, hex: Hex) {
        let wet = |w: &World, h: Hex| {
            h.neighbors().iter().any(|n| w.tiles.get(n).is_some_and(|t| t.terrain == Terrain::Water))
        };
        let gate = self.gate();
        let bare = |w: &World, h: Hex| {
            h != Hex::ORIGIN
                && Some(h) != gate
                && !w.built_on(h)
                && w.tiles.get(&h).is_some_and(|t| t.terrain == Terrain::Floor && t.plain() && t.heap.is_empty())
        };
        // Проход выбирают, когда начинают рыть, и потом уже не меняют.
        if self.gate.is_none() && hex.distance(Hex::ORIGIN) == MOAT {
            self.gate = gate;
        }
        if !bare(self, hex) || !wet(self, hex) {
            return;
        }
        let (mut spill, mut queue) = (vec![hex], std::collections::VecDeque::from([hex]));
        while let Some(h) = queue.pop_front() {
            for n in h.neighbors() {
                if spill.len() < SPILL && !spill.contains(&n) && bare(self, n) {
                    spill.push(n);
                    queue.push_back(n);
                }
            }
        }
        // Рвом это зовут, только если его рыли нарочно: глину тут могли брать и для горшков.
        let meant = self.settlers.iter().any(|s| s.believes(Rite::WaterHolds));
        let ditch = if meant { spill.iter().filter(|h| h.distance(Hex::ORIGIN) == MOAT).count() as u32 } else { 0 };
        for h in &spill {
            let tile = self.tiles.get_mut(h).expect("только что видели");
            (tile.wet, tile.dug) = (true, true);
            tile.surface();
        }
        self.stats.moat += ditch;
        let name = self.settlers[i].name;
        let line = if ditch > 0 {
            "вода затекла в ров"
        } else {
            "в выкопанное затекла вода"
        };
        self.log(format!("{name}: {line}"));
    }
}
