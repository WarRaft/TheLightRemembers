//! Чему учит роюн и что люди с этим делают.
//!
//! Каждый вывод сделан из увиденного и копится от раза к разу. Поднял щетину — сейчас бросится. Рылся в куче — приходит
//! на гнилое. Шарахнулся от факела или от звона — вот чем его и гнать. Где он рыл, трава встала раньше: значит, рыхлая
//! земля родит гуще, и грядку теперь рыхлят палкой сами. Роет — значит, там что-то есть, и посаженному он тоже враг.
//!
//! Грядку и прохладную яму обносят плетнём из веток: человеку он по колено, а роюну его не перейти. Кто умеет вязать
//! бамбук, тот ставит жерди на верёвке, и такой стоит дольше.

use crate::fruit::Place;
use crate::house::HOME_RADIUS;
use crate::lore::{Source, Thing, Tool, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::rooter::{Loss, ROOTED, Rut, SIGHT, Temper};
use crate::society::Deed;
use crate::soil::Matter;
use crate::wood::TORCH_STICKS;
use crate::{Cut, Goal, Hex, Item, Settler, Tile, World};

pub(crate) const TILL_TICKS: u32 = 60;
pub(crate) const FENCE_TICKS: u32 = 110;
/// Сколько жердей или палок уходит на плетень вокруг одного гекса.
pub(crate) const FENCE_POLES: u32 = 4;
/// Дальше рыхлить поздно: и так вот-вот созреет.
const RIPENS: u8 = 75;
/// С такой высоты трава на рытвине бросается в глаза.
const THICK: u8 = 60;
/// Насколько дальше двора уносят гниль те, кто знает, кого она приманивает.
const AWAY: u32 = 5;
/// На сколько шагов от грядки, клада и ямы его терпят, и как близко к нему подходят с огнём и со стуком.
const GUARDED: u32 = 4;
const CHASE: u32 = 8;
const BRANDISH: u32 = 2;
const CLATTER: u32 = 3;
const FEELING_TICKS: u64 = 1_500;

/// Плетень вокруг грядки или ямы.
#[derive(Clone, Copy, Debug)]
pub struct Fence {
    pub pos: Hex,
    pub by: u32,
    pub since: u64,
    /// Из бамбука на верёвке, а не просто из веток.
    pub cane: bool,
}

pub(crate) fn fence_item(cane: bool) -> Item {
    if cane { Item::Cane } else { Item::Wood(Cut::Stick) }
}

impl Tile {
    /// Молодое посаженное, которое ещё можно вывернуть.
    fn tender(&self) -> bool {
        self.young && self.sown && self.crop.is_some() && self.growth < ROOTED
    }

    /// Куст или росток, которому ещё расти и расти: до урожая или после сбора.
    fn thriving(&self) -> bool {
        self.crop.is_some_and(|c| self.tender() || c.perennial()) && self.growth < RIPENS
    }
}

impl World {
    pub fn fences(&self) -> &[Fence] {
        &self.fences
    }

    pub fn fenced(&self, hex: Hex) -> bool {
        self.fences.iter().any(|f| f.pos == hex)
    }

    /// Насколько плетень обветшал: 0 — только связали, 1 — вот-вот развалится.
    pub fn frail(&self, f: &Fence) -> f32 {
        ((self.tick - f.since) as f32 / self.fence_stands(f)).min(1.0)
    }

    fn fence_stands(&self, f: &Fence) -> f32 {
        self.law(if f.cane { Law::WattleStands } else { Law::BrushStands })
    }

    /// Насколько рыхла здесь земля: 1 — только что взрыхлили, 0 — слежалась.
    pub fn crumbly(&self, tile: &Tile) -> f32 {
        let age = |at: u64| (self.tick - at) as f32 / self.law(Law::TilthLasts);
        tile.loosened.map_or(0.0, |at| (1.0 - age(at)).max(0.0))
    }

    /// Плетни ветшают, а с забытой землёй пропадают.
    pub(crate) fn tend_fences(&mut self) {
        if !self.tick.is_multiple_of(50) || self.fences.is_empty() {
            return;
        }
        let mut fences = std::mem::take(&mut self.fences);
        fences.retain(|f| self.frail(f) < 1.0 && self.tiles.contains_key(&f.pos));
        self.fences = fences;
    }

    // --- догадки ---

    /// Увидели, что он сделал: каждый, кто рядом, может это понять, и тогда поймут все, кто стоит с ним.
    pub(crate) fn guess_from_rooter(&mut self, at: Hex, truth: Truth, chance: Chance, line: &'static str) {
        let odds = self.odds(chance);
        for i in self.beast_watchers(at, |_| SIGHT) {
            if self.settlers[i].lacks(truth) && self.dawns(i, Glimpse::Truth(truth), odds) {
                self.discover(i, truth, "глядя на зверя");
                self.settlers[i].speech = Some((line, self.tick + 50));
                return;
            }
        }
    }

    /// Поднял щетину на того, кто не понимает, к чему это: кто понимает, тот успевает крикнуть.
    pub(crate) fn cry_ware(&mut self, at: Hex) {
        let close = |s: &Settler| !s.asleep() && s.floored == 0 && s.pos.distance(at) <= 1;
        let unaware = |s: &Settler| close(s) && !s.holds(Truth::RooterBristles);
        let Some(j) = self.settlers.iter().position(unaware) else { return };
        let watchers = self.beast_watchers(at, |_| SIGHT);
        let Some(i) = watchers.into_iter().find(|&i| self.settlers[i].holds(Truth::RooterBristles)) else { return };
        self.settlers[i].speech = Some(("Назад! Сейчас бросится!", self.tick + 40));
        self.teach_truth(i, j, Truth::RooterBristles);
        self.rethink(j);
        self.stats.rooter_cried += 1;
    }

    /// Насколько этот шум для него страшен. К шуму он привыкает, а в иных мирах и не боялся никогда.
    pub(crate) fn rooter_minds(&self, inured: f32, loud: f32) -> bool {
        loud >= self.law(Law::RooterEars) + inured
    }

    /// Рытвину запоминает каждый, кто видел её голой, а потом замечает, что трава на ней встала раньше обычного.
    pub(crate) fn heed_regrowth(&mut self, k: usize) {
        let Rut { pos, loss, .. } = self.ruts()[k];
        // На месте кучи и так всё гуще: гниль сама кормит землю.
        if loss == Some(Loss::Heap) {
            return;
        }
        let Some(tile) = self.tiles.get(&pos).filter(|t| t.crop.is_none() && t.loosened.is_some()) else { return };
        let (thick, bare) = (tile.growth >= THICK, tile.growth < THICK / 3);
        if !thick && !bare {
            return;
        }
        for i in self.beast_watchers(pos, |_| SIGHT) {
            let id = self.settlers[i].id;
            let saw = &mut self.fauna.rooters.ruts[k].saw;
            let at = saw.iter().position(|&x| x == id);
            if bare {
                if at.is_none() {
                    saw.push(id);
                }
                continue;
            }
            let Some(at) = at else { continue };
            saw.swap_remove(at);
            let odds = self.odds(Chance::LooseLink);
            if self.settlers[i].lacks(Truth::LooseGrows) && self.dawns(i, Glimpse::Truth(Truth::LooseGrows), odds) {
                self.discover(i, Truth::LooseGrows, "глядя на рытвину");
                self.settlers[i].speech = Some(("Тут же всё изрыто было! А трава уже вон какая!", self.tick + 60));
            }
        }
    }

    /// Он что-то роет, а человек знает, что зря он не роет: место запоминают, чтобы потом проверить.
    pub(crate) fn mark_dig(&mut self, at: Hex) {
        for i in self.beast_watchers(at, |_| SIGHT) {
            let s = &self.settlers[i];
            if s.holds(Truth::RooterFinds) && self.suspect_hoard(i, at) {
                self.settlers[i].speech = Some(("Роет… Значит, там что-то есть!", self.tick + 50));
                self.stats.rooter_shown += 1;
            }
        }
    }

    // --- рыхление и плетень ---

    /// Рыхлят палкой: такая земля под рукой у каждого, кто видел, как на ней растёт.
    pub(crate) fn tills(&self, s: &Settler, hex: Hex) -> bool {
        let turf = |t: &Tile| self.crumbly(t) < 0.5 && t.top().is_some_and(|c| c.matter == Matter::Turf);
        s.holds(Truth::LooseGrows) && self.can_arm(s, Tool::Stick, true) && self.tiles.get(&hex).is_some_and(turf)
    }

    /// Посадка у дома, которой это нужнее всего: самая маленькая.
    fn home_bed(&self, fits: impl Fn(Hex, &Tile) -> bool) -> Option<Hex> {
        let home = self.around_fire(HOME_RADIUS + 1);
        let beds = home.into_iter().filter_map(|h| Some((h, self.tiles.get(&h)?)));
        beds.filter(|(h, t)| fits(*h, t)).min_by_key(|(h, t)| (t.growth, h.q, h.r)).map(|x| x.0)
    }

    /// Что этот человек хотел бы огородить: росток, а если их нет, то яму с едой. Для этого надо знать, что их разроют,
    /// или видеть, как помог плетень.
    fn wants_fence(&self, s: &Settler) -> Option<Hex> {
        let reason = s.holds(Truth::RooterFinds) || s.holds(Truth::Wattle);
        if !reason {
            return None;
        }
        let pit = || self.yard.pit.as_ref().map(|p| p.pos).filter(|&h| !self.fenced(h) && self.is_safe(h));
        self.home_bed(|h, t| t.tender() && !self.fenced(h)).or_else(pit)
    }

    /// Сколько бамбука просит огород.
    pub(crate) fn fence_need(&self) -> f32 {
        let wants = self.kin().any(|s| self.lashes(s) && self.wants_fence(s).is_some());
        if wants { FENCE_POLES as f32 } else { 0.0 }
    }

    pub(crate) fn weigh_husbandry(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::Till(_) | Goal::Fence(_)) {
            return options.push((s.goal, 0.6));
        }
        self.weigh_rooter(i, options);
        self.weigh_rout(i, options);
        if s.carry.is_some() || s.torch > 0 || self.is_high() || self.fire_is_dying() {
            return;
        }
        let free = |same: fn(Goal) -> bool| self.others_after(i, same) == 0.0;
        if free(|g| matches!(g, Goal::Fence(_)))
            && let Some(hex) = self.wants_fence(s)
            && (self.has_wattle(s) || self.has_brush(s))
        {
            options.push((Goal::Fence(hex), s.restless().max(0.42)));
        }
        // Посаженное раньше и обобранные кусты окучивают: рыхлят вокруг.
        if free(|g| matches!(g, Goal::Till(_)))
            && let Some(hex) = self.home_bed(|h, t| t.thriving() && self.tills(s, h))
        {
            options.push((Goal::Till(hex), s.restless()));
        }
    }

    /// Хватит ли палок и на плетень, и на факелы.
    fn has_brush(&self, s: &Settler) -> bool {
        let sticks = Item::Wood(Cut::Stick);
        s.carried(sticks) >= FENCE_POLES || self.stock(sticks) >= FENCE_POLES + TORCH_STICKS
    }

    /// Из чего вязать: бамбук крепче, но для него нужны верёвка и сноровка.
    pub(crate) fn fence_of_cane(&self, s: &Settler) -> bool {
        s.carried(Item::Cane) >= FENCE_POLES && s.has_rope || self.has_wattle(s)
    }

    fn has_wattle(&self, s: &Settler) -> bool {
        let twist = s.holds(Truth::Yields(Tool::Hand, Thing::Fiber));
        let rope = s.has_rope || twist && self.stock(Item::Fiber) >= crate::act::ROPE_FIBER;
        self.lashes(s) && rope && self.stock(Item::Cane) >= FENCE_POLES
    }

    /// Взрыхлить землю палкой.
    pub(crate) fn till(&mut self, i: usize, hex: Hex) -> bool {
        let now = self.tick;
        let Some(tile) = self.tiles.get_mut(&hex) else { return false };
        if tile.top().is_none_or(|c| c.matter != Matter::Turf) {
            return false;
        }
        tile.loosened = Some(now);
        self.stats.tilled += 1;
        self.settlers[i].speech = Some(("Порыхлить — и пойдёт в рост", now + 50));
        self.log(format!("{}: земля взрыхлена палкой", self.settlers[i].name));
        true
    }

    /// Сплести плетень вокруг грядки.
    pub(crate) fn fence(&mut self, i: usize, hex: Hex, cane: bool) -> bool {
        let item = fence_item(cane);
        let left = self.settlers[i].carried(item).checked_sub(FENCE_POLES);
        let open = self.tiles.contains_key(&hex) && !self.fenced(hex) && (!cane || self.settlers[i].has_rope);
        let Some(left) = left.filter(|_| open) else { return false };
        let now = self.tick;
        let s = &mut self.settlers[i];
        s.has_rope &= !cane;
        s.carry = (left > 0).then_some((item, left));
        s.feel(("плетень на совесть", 5.0), now + FEELING_TICKS);
        let (by, name) = (s.id, s.name);
        self.fences.push(Fence { pos: hex, by, since: now, cane });
        self.stats.fences += 1;
        self.discover(i, Truth::Wattle, "своими руками");
        self.settlers[i].speech = Some(("Теперь не доберётся!", now + 50));
        let what =
            if self.yards().any(|y| y.pit.as_ref().is_some_and(|p| p.pos == hex)) { "ямы" } else { "грядки" };
        self.log(format!("{name}: вокруг {what} встал плетень"));
        true
    }

    // --- куда нести гниль и чем гнать ---

    /// Подальше от двора и от всего, что он мог бы вырыть: пусть роется там.
    pub(crate) fn far_midden(&self) -> Option<Hex> {
        let near = self.around_fire(HOME_RADIUS + AWAY);
        let fits = |h: &Hex| {
            let turf = |t: &Tile| t.heap.is_empty() && t.top().is_some_and(|c| c.matter == Matter::Turf);
            h.distance(self.yard.pos) > HOME_RADIUS + 1
                && self.is_safe(*h)
                && !self.built_on(*h)
                && self.tiles.get(h).is_some_and(|t| t.crop.is_none() && turf(t))
        };
        let gap = |h: Hex| self.treasured().map(|x| x.distance(h)).min().unwrap_or(GUARDED).min(GUARDED);
        near.into_iter().filter(fits).max_by_key(|&h| (gap(h), h.distance(self.yard.pos), h.q, h.r))
    }

    /// Что у этого костра жаль отдать: грядки, припрятанное и яма.
    pub(crate) fn treasured(&self) -> impl Iterator<Item = Hex> {
        let close = move |h: &Hex| h.distance(self.yard.pos) <= HOME_RADIUS + AWAY;
        let beds = self.tiles.iter().filter(|(h, t)| t.tender() && !self.fenced(**h)).map(|x| *x.0);
        let hoards = self.hoards().iter().filter(|h| h.remembered()).map(|h| h.pos);
        beds.chain(hoards).chain(self.yard.pit.iter().map(|p| p.pos)).filter(close)
    }

    /// Он бродит у того, что жалко. Кто знает, чего он боится, идёт с факелом, а нет — так со стуком.
    fn weigh_rout(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let (fire, din) = (s.holds(Truth::RooterFire) && s.knows_torch(), s.holds(Truth::RooterDin));
        if s.carry.is_some() || self.is_high() || !fire && !din || s.abides(Deed::Rout) {
            return;
        }
        let taken = |id: u32| self.others_after(i, |g| g == Goal::Rout(id)) > 0.0;
        let bold = |t: Temper| matches!(t, Temper::Calm | Temper::Roots);
        let near = |r: &&crate::Rooter| {
            // Своего он не боится: чужой прогонит, а этот — нет.
            bold(r.temper)
                && !r.trusts(s.id)
                && r.pos != r.home
                && r.pos.distance(s.pos) <= CHASE
                && self.is_safe(r.pos)
                && !taken(r.id)
        };
        let harms = |r: &&crate::Rooter| self.treasured().any(|h| h.distance(r.pos) <= GUARDED);
        if let Some(r) = self.rooters().iter().filter(near).find(harms) {
            options.push((Goal::Rout(r.id), if s.goal == Goal::Rout(r.id) { 0.8 } else { 0.58 }));
        }
    }

    /// Где он, как близко к нему подойти и огнём ли его гнать.
    pub(crate) fn rout_from(&self, s: &Settler, id: u32) -> Option<(Hex, u32, bool)> {
        let r = self.rooters().iter().find(|r| r.id == id)?;
        let fire = s.holds(Truth::RooterFire) && s.knows_torch();
        Some((r.pos, if fire { BRANDISH } else { CLATTER }, fire))
    }

    /// Где бубенец сторожил бы грядку: рядом с ростком, у которого ещё не звенит.
    pub(crate) fn bed_to_ring(&self, s: &Settler) -> Option<Hex> {
        let quiet = |h: Hex, t: &Tile| t.tender() && self.yard.bells.iter().all(|b| b.pos.distance(h) > 2);
        s.holds(Truth::RooterDin).then(|| self.home_bed(quiet)).flatten()
    }

    /// Плод с земли или с грядки за плетнём ему не достать, и новичку это видно.
    pub(crate) fn thwarted(&mut self, hex: Hex) {
        if let Some(i) =
            self.beast_watchers(hex, |_| SIGHT).into_iter().find(|&i| self.settlers[i].lacks(Truth::Wattle))
        {
            self.discover(i, Truth::Wattle, "глядя на зверя");
            self.settlers[i].speech = Some(("Тычется в плетень, а войти не может!", self.tick + 50));
        }
        self.stats.rooter_thwarted += 1;
    }

    /// Манит ли его то, что за плетнём.
    pub(crate) fn fenced_food(&self, hex: Hex) -> bool {
        let tile = self.tiles.get(&hex);
        let bed = tile.is_some_and(|t| t.tender() || t.harvest().is_some_and(|c| c.place == Place::Ground));
        let full = |p: &crate::larder::Pit| p.pos == hex && p.kept.iter().any(|k| k.1 > 0);
        self.fenced(hex) && (bed || self.yards().any(|y| y.pit.as_ref().is_some_and(full)))
    }

    /// Обучить всех, кто видел бросок.
    pub(crate) fn learn_bristles(&mut self, i: usize) {
        self.discover(i, Truth::RooterBristles, "на себе");
        let at = self.settlers[i].pos;
        for j in self.beast_watchers(at, |_| SIGHT) {
            self.settlers[j].realize(Truth::RooterBristles, Source::Seen);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::act::Progress;
    use crate::rooter::tests::{HOME, bristling, pass, rot, yard};
    use crate::{Action, Fruit, Kind, Rooter};

    const BED: Hex = Hex::new(6, -2);

    fn beast(world: &mut World) -> &mut Rooter {
        &mut world.fauna.rooters.all[0]
    }

    fn knows(world: &World, truth: Truth) -> bool {
        world.settlers[0].holds(truth)
    }

    fn learn(world: &mut World, truths: &[Truth]) {
        truths.iter().for_each(|&t| world.settlers[0].realize(t, Source::Seen));
    }

    /// Повторять, пока не поймёт: догадка копится.
    fn until_known(truth: Truth, mut world: World, mut once: impl FnMut(&mut World)) -> World {
        for _ in 0..80 {
            once(&mut world);
            world.tick += 10;
            if knows(&world, truth) {
                return world;
            }
        }
        panic!("так и не понял: {truth:?}");
    }

    fn offers(world: &World) -> Vec<Goal> {
        let mut options = vec![];
        world.weigh_husbandry(0, &mut options);
        options.into_iter().map(|o| o.0).collect()
    }

    pub(crate) fn sown(world: &mut World, hex: Hex) {
        world.plant(hex, Kind::all().next().unwrap());
        world.tiles.get_mut(&hex).unwrap().sower = Some((world.settlers[0].id, false));
    }

    #[test]
    fn who_knows_the_bristles_cries_out_and_the_other_steps_back() {
        let mut world = yard();
        world.spawn(Hex::new(4, -4));
        let s = &mut world.settlers[1];
        (s.pos, s.speech) = (Hex::new(4, -4), None);
        s.realize(Truth::RooterBristles, Source::Seen);
        world.settlers[0].pos = Hex::new(5, -2);
        let r = beast(&mut world);
        (r.pos, r.temper) = (BED, Temper::Calm);
        pass(&mut world, 4);
        assert_eq!(world.rooters()[0].temper, Temper::Bristles);
        assert_eq!(world.settlers[1].speech.map(|s| s.0), Some("Назад! Сейчас бросится!"));
        assert!(knows(&world, Truth::RooterBristles) && world.stats.rooter_cried == 1);
        // А без знающего рядом предупредить некому.
        assert!(!knows(&bristling(), Truth::RooterBristles));
    }

    #[test]
    fn a_heap_rooted_through_shows_what_draws_it_and_rot_goes_farther() {
        let mut world = yard();
        world.settlers[0].pos = Hex::new(3, -2);
        let near = world.settlers[0].pos;
        let item = rot(&world);
        let at = Hex::new(6, -3);
        let mut world = until_known(Truth::RooterRot, world, |w| {
            w.fauna.rooters.heaps.clear();
            w.heap_up(0, at, item, 3);
            w.settlers[0].pos = near;
            w.guess_from_rooter(at, Truth::RooterRot, Chance::RooterLure, "");
        });
        let far = world.far_midden().unwrap();
        assert!(far.distance(Hex::ORIGIN) > HOME_RADIUS + 1);
        // От грядки кучу держат подальше.
        sown(&mut world, far);
        let other = world.far_midden().unwrap();
        assert!(other.distance(far) >= GUARDED);
    }

    #[test]
    fn a_torch_and_a_din_drive_it_off_and_both_are_noticed() {
        let world = yard();
        let world = until_known(Truth::RooterFire, world, |w| {
            let r = beast(w);
            (r.pos, r.temper) = (BED, Temper::Calm);
            (w.settlers[0].pos, w.settlers[0].torch) = (Hex::new(4, -2), 500);
            pass(w, 4);
        });
        assert!(world.stats.rooter_driven > 0);
        // Шум: в мире, где он его боится.
        let mut world = yard();
        world.seed = (0..100).find(|&k| Law::RooterEars.of(k, 0) < 0.5).unwrap();
        world.settlers[0].pos = Hex::new(3, -2);
        let mut world = until_known(Truth::RooterDin, world, |w| {
            let r = beast(w);
            (r.pos, r.temper) = (BED, Temper::Calm);
            w.rooter_hears(0, 1.0);
        });
        // К одному и тому же он привыкает.
        let mut times = 0;
        while {
            beast(&mut world).temper = Temper::Calm;
            world.rooter_hears(0, 0.9)
        } {
            times += 1;
            assert!(times < 60, "так и не привык");
        }
        assert!(times > 0);
    }

    #[test]
    fn it_does_not_mind_a_din_in_a_world_where_it_fears_none() {
        let mut world = yard();
        world.seed = (0..100).find(|&k| Law::RooterEars.of(k, 0) > 1.0).unwrap();
        beast(&mut world).temper = Temper::Calm;
        assert!(!world.rooter_hears(0, 1.0));
    }

    #[test]
    fn who_knows_the_fear_goes_to_rout_it_from_a_bed_but_not_from_a_heap() {
        let mut world = yard();
        learn(&mut world, &[Truth::RooterFire, Truth::FireParts, Truth::Burns(crate::lore::Fuel::Wood)]);
        world.settlers[0].pos = Hex::new(1, 0);
        let r = beast(&mut world);
        (r.pos, r.temper) = (BED, Temper::Roots);
        let id = r.id;
        assert!(offers(&world).is_empty(), "терять тут нечего");
        sown(&mut world, Hex::new(5, -3));
        assert_eq!(offers(&world), [Goal::Rout(id)]);
        assert_eq!(world.rout_from(&world.settlers[0], id), Some((BED, BRANDISH, true)));
        world.settlers[0].truths.retain(|t| t.0 != Truth::RooterFire);
        learn(&mut world, &[Truth::RooterDin]);
        assert_eq!(world.rout_from(&world.settlers[0], id), Some((BED, CLATTER, false)));
    }

    #[test]
    fn where_it_rooted_the_grass_comes_up_sooner_and_that_teaches_to_till() {
        let mut world = yard();
        world.settlers[0].pos = Hex::new(3, -2);
        world.fauna.rooters.all.clear();
        let world = until_known(Truth::LooseGrows, world, |w| {
            let since = w.tick;
            w.tiles.get_mut(&BED).unwrap().loosened = Some(since);
            w.fauna.rooters.ruts = vec![Rut::fresh(BED, since)];
            for growth in [0, 90] {
                w.tiles.get_mut(&BED).unwrap().growth = growth;
                w.heed_regrowth(0);
            }
        });
        // Кто не видел её голой, тому густая трава ничего не скажет.
        let mut other = yard();
        other.settlers[0].pos = Hex::new(3, -2);
        other.tiles.get_mut(&BED).unwrap().loosened = Some(0);
        other.tiles.get_mut(&BED).unwrap().growth = 90;
        other.fauna.rooters.ruts = vec![Rut::fresh(BED, 0)];
        for _ in 0..100 {
            other.heed_regrowth(0);
            other.tick += 10;
        }
        assert!(!knows(&other, Truth::LooseGrows));
        let mut world = world;
        let bed = Hex::new(3, 0);
        sown(&mut world, bed);
        *world.stock_mut(Item::Wood(crate::Cut::Stick)) = 5;
        assert!(offers(&world).contains(&Goal::Till(bed)));
        assert!(world.till(0, bed));
        let bush = Hex::new(-3, 0);
        world.plant(bush, Kind::all().find(|k| world.laws[k.index()].nature.place == Place::Bush).unwrap());
        world.tiles.get_mut(&bush).unwrap().young = false;
        assert!(offers(&world).contains(&Goal::Till(bush)), "обобранный куст тоже окучивают");
        assert!(world.crumbly(&world.tiles[&bed]) > 0.9 && !offers(&world).contains(&Goal::Till(bed)));
    }

    #[test]
    fn on_loose_soil_a_seedling_outgrows_its_twin() {
        let mut world = yard();
        let (loose, plain) = (Hex::new(3, 0), Hex::new(-3, 0));
        [loose, plain].into_iter().for_each(|h| sown(&mut world, h));
        world.fauna.rooters.all.clear();
        world.tiles.get_mut(&loose).unwrap().loosened = Some(world.tick);
        for _ in 0..4_000 {
            world.tick += 1;
            world.lamps[0].fuel = 40.0;
            world.grow();
        }
        let growth = |h: Hex| world.tiles[&h].growth;
        assert!(growth(loose) > growth(plain), "{} {}", growth(loose), growth(plain));
        // Слежалась — и разницы больше нет.
        world.tick += world.law(Law::TilthLasts) as u64;
        world.grow();
        assert!(world.tiles[&loose].loosened.is_none());
    }

    #[test]
    fn a_wattle_keeps_it_from_the_bed_and_it_only_sniffs_along() {
        let mut world = yard();
        sown(&mut world, BED);
        learn(&mut world, &[Truth::RooterFinds, Truth::Yields(Tool::Hand, Thing::Cane)]);
        world.settlers[0].has_rope = true;
        *world.stock_mut(Item::Cane) = 4;
        world.settlers[0].pos = Hex::new(3, 0);
        let bed = Hex::new(3, -1);
        sown(&mut world, bed);
        assert!(offers(&world).contains(&Goal::Fence(bed)));
        world.tiles.get_mut(&bed).unwrap().surface();
        (world.settlers[0].carry, world.settlers[0].pos) = (Some((Item::Cane, 4)), Hex::new(5, -2));
        while matches!(world.perform(0, Action::Fence(BED, true), &mut world.settlers[0].work.clone()), Progress::Going)
        {
            world.settlers[0].work += 1;
            assert!(world.settlers[0].work < 500);
        }
        assert!(world.fenced(BED) && knows(&world, Truth::Wattle));
        assert!(world.settlers[0].carry.is_none() && !world.settlers[0].has_rope);
        world.settlers[0].pos = Hex::new(-2, 0);
        pass(&mut world, 1_200);
        assert!(world.tiles[&BED].crop.is_some() && world.stats.rooter_beds == 0);
        assert!(world.stats.rooter_thwarted > 0, "{:?}", world.rooters());
        // Плетень не вечен.
        world.tick += world.law(Law::WattleStands) as u64;
        world.tick = world.tick.next_multiple_of(50);
        world.tend_fences();
        assert!(!world.fenced(BED));
    }

    #[test]
    fn without_bamboo_or_rope_they_weave_one_of_sticks() {
        let mut world = yard();
        let bed = Hex::new(3, -1);
        sown(&mut world, bed);
        let sticks = Item::Wood(Cut::Stick);
        let pile = |world: &mut World, n: u32| {
            let pile = &mut world.yard.woodpile[Cut::Stick as usize];
            pile.iter_mut().for_each(|x| *x = 0);
            pile[0] = n;
        };
        pile(&mut world, FENCE_POLES + TORCH_STICKS);
        world.settlers[0].pos = Hex::new(3, 0);
        assert!(!offers(&world).contains(&Goal::Fence(bed)), "не знает, от кого огораживать");
        learn(&mut world, &[Truth::RooterFinds]);
        assert!(offers(&world).contains(&Goal::Fence(bed)));
        pile(&mut world, FENCE_POLES + TORCH_STICKS - 1);
        assert!(!offers(&world).contains(&Goal::Fence(bed)), "палки нужны и на факелы");
        world.settlers[0].carry = Some((sticks, FENCE_POLES));
        assert!(!world.fence(0, bed, true) && world.fence(0, bed, false) && world.fenced(bed));
        assert!(world.settlers[0].carry.is_none());
        assert!(Law::BrushStands.range().1 < Law::WattleStands.range().1, "ветки гниют раньше бамбука");
    }

    #[test]
    fn where_it_digs_there_is_something_and_the_place_is_kept_in_mind() {
        let mut world = yard();
        let food = Item::Fruit(Fruit {
            state: crate::fruit::State::Fresh,
            ..match rot(&world) {
                Item::Fruit(f) => f,
                _ => unreachable!(),
            }
        });
        (world.settlers[0].pos, world.settlers[0].carry) = (BED, Some((food, 2)));
        assert!(world.bury_hoard(0, food, 2, BED));
        world.spawn(Hex::new(3, -2));
        (world.settlers[1].pos, world.settlers[1].speech) = (Hex::new(3, -2), None);
        world.mark_dig(BED);
        assert_eq!(world.stats.rooter_shown, 0, "чего ради он роет, ещё не поняли");
        world.settlers[1].realize(Truth::RooterFinds, Source::Seen);
        world.mark_dig(BED);
        world.mark_dig(BED);
        assert_eq!(world.stats.rooter_shown, 1);
        assert!(HOME.distance(BED) <= 9);
    }
}
