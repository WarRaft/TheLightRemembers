//! Исполнение действий: что каждый глагол делает с миром.

use crate::clay::{CLAY, POT_CLAY};
use crate::craft::Craft;
use crate::fruit::{Place, Size, State};
use crate::house::{BED_FIBER, Furniture};
use crate::lore::{Fuel, Source, Thing, Tool, Truth};
use crate::memory::POST_WOOD;
use crate::oil::OIL_FIRE;
use crate::plan::{Into, Who};
use crate::rhythm::{BAR, Surface};
use crate::settler::{Garment, Side, TORCH_TICKS, Trait};
use crate::shade::WRESTLE_TICKS;
use crate::social::{Lore, PASTIMES, TALKS};
use crate::society::{Deed, Value};
use crate::trust::INQUIRE_TICKS;
use crate::wood::STUB;
use crate::world::{Lamp, STEP_TICKS, STEW_PER_POT, TORCH_MIN_FUEL};
use crate::{Action, Cut, Fruit, Goal, Hex, Item, Make, Outburst, Piece, Settler, Slots, Terrain, World, noise};

pub(crate) const PICK_TICKS: u32 = 25;
/// Копать дольше, чем срывать.
const DIG_TICKS: u32 = 45;
/// Сколько ждут подмоги и когда зовут снова, если никто не пришёл.
const BECKON_TICKS: u32 = 220;
/// Сколько ждут второго на охоту.
const RALLY_TICKS: u32 = 100;
const BECKON_PAUSE: u64 = 900;
const COOK_TICKS: u32 = 60;
const WATCH_FIRE_TICKS: u32 = 30;
const HEW_TICKS: u32 = 20;
const TWIST_TICKS: u32 = 70;
const BIND_TICKS: u32 = 100;
const WHITTLE_TICKS: u32 = 80;
const STRETCH_TICKS: u32 = 110;
const BROOD_TICKS: u32 = 260;
const SLICE_TICKS: u32 = 50;
const TAKE_DOWN_TICKS: u32 = 25;
const BROACH_TICKS: u32 = 40;
const QUAFF_TICKS: u32 = 90;
const SCOOP_TICKS: u32 = 20;
const BOIL_TICKS: u32 = 60;
const UNEARTH_TICKS: u32 = 90;
const MOULD_TICKS: u32 = 120;
const FORGE_TICKS: u32 = 160;
const STOKE_TICKS: u32 = 15;
const PRESS_TICKS: u32 = 110;
const LAMP_TICKS: u32 = 130;
const STAKE_TICKS: u32 = 20;
const HARDEN_TICKS: u32 = 120;
const BAKE_TICKS: u32 = 140;
const SOW_TICKS: u32 = 45;
/// На один кубик.
const LAY_TICKS: u32 = 12;
/// Столько волокна уходит на верёвку.
pub(crate) const ROPE_FIBER: u32 = 3;
/// Нет палки — факелом служит головня, и костру это дороже.
const EMBER_FUEL: f32 = 1.0;
const EAT_TICKS: u32 = 12;
const MEAL_TICKS: u32 = 45;
const OFFER_TICKS: u32 = 24;
const SEW_TICKS: u32 = 90;
const CRAFT_TICKS: u32 = 80;
const STUFF_TICKS: u32 = 40;
const STRIKE_TICKS: u32 = 8;
const SEIZE_TICKS: u32 = 6;
const FAN_TICKS: u32 = 40;
const PEER_TICKS: u32 = 35;
const CARVE_TICKS: u32 = 90;
/// На один знак.
const READ_TICKS: u32 = 15;
const REMEMBER_TICKS: u32 = 110;
const QUARREL_TICKS: u32 = 60;
const APOLOGY_TICKS: u32 = 50;
const PERSUADE_TICKS: u32 = 60;
const COMFORT_TICKS: u32 = 70;
/// Как надолго зовут к столу и как часто.
pub(crate) const TABLE_TICKS: u64 = 420;
const TABLE_PAUSE: u64 = 1_500;
const KNOCK_TICKS: u32 = 16;
const ROUSE_TICKS: u32 = 8;
const GIVE_UP_TICKS: u64 = 60;
const FEELING_TICKS: u64 = 1_500;

pub(crate) enum Progress {
    Going,
    Done,
    /// Мир оказался не таким, как думалось: план придётся строить заново.
    Failed,
    /// Туда нет дороги: цель стоит на время оставить.
    Stuck,
}
use Progress::*;

/// Вкладывает тик труда; `true`, когда вложено достаточно.
fn labour(work: &mut u32, effort: u32) -> bool {
    *work += 1;
    *work >= effort
}

impl World {
    pub(crate) fn act(&mut self, i: usize) {
        // Обессиленный не сходит с ума, а просто делает всё медленнее.
        let s = &self.settlers[i];
        let weak = s.hunger > 92.0 || s.fatigue > 96.0 || s.health < 35.0;
        if weak && self.tick.is_multiple_of(3) && self.is_safe(s.pos) {
            return;
        }
        // Сбитый с ног сперва приходит в себя.
        if self.settlers[i].floored > 0 {
            return;
        }
        self.act_aside(i);
        if self.wade_out(i) {
            return;
        }
        let Some(&action) = self.settlers[i].plan.front() else {
            if self.settlers[i].goal == Goal::Idle {
                if self.settlers[i].listening.is_none() {
                    self.wander(i);
                }
            } else {
                self.rethink(i);
            }
            return;
        };
        // Вежливый человек дослушает, прежде чем уйти.
        let s = &self.settlers[i];
        if s.listening.is_some() && s.goal.leisurely() && action.slots() == Slots::LEGS && !self.starving(s) {
            return;
        }
        let mut work = s.work;
        let progress = self.perform(i, action, &mut work);
        let seated = self.sitting(&self.settlers[i]);
        let shared = self.mealtime() && self.is_safe(self.settlers[i].pos);
        let s = &mut self.settlers[i];
        s.work = work;
        match progress {
            Going => {
                // Осталось лишь дожевать — незачем стоять, займёмся чем-то ещё.
                if s.plan.len() == 1 && s.side.is_none() && action.portable() && !seated && !shared {
                    s.side = Some(Side { goal: s.goal, action, work });
                    self.rethink(i);
                }
            }
            Failed => self.rethink(i),
            Stuck => {
                let until = self.tick + GIVE_UP_TICKS;
                let goal = s.goal;
                s.given_up.push((goal, until));
                self.rethink(i);
            }
            Done => {
                s.plan.pop_front();
                s.work = 0;
                s.path.clear();
                if s.plan.is_empty() && s.goal.experiment() {
                    // Любопытство утолено до следующей затеи.
                    s.muse(self.tick);
                    s.boredom = (s.boredom - 25.0).max(0.0);
                }
                let done = s.plan.is_empty().then_some(s.goal);
                self.dirty_hands(i, action);
                self.handle_pot(i, action);
                self.mishap(i, action);
                self.surprise(i, action);
                if let Some(goal) = done {
                    self.practise(i, goal);
                }
                let s = &self.settlers[i];
                if s.plan.is_empty() {
                    self.rethink(i);
                }
            }
        }
    }

    /// В воде не стоят без дела: сперва на берег. `true` — ещё выходит.
    fn wade_out(&mut self, i: usize) -> bool {
        let s = &self.settlers[i];
        let pos = s.pos;
        let pressing = matches!(
            s.plan.front(),
            Some(
                Action::Go { .. }
                    | Action::Approach(_)
                    | Action::Search(..)
                    | Action::Trace(_)
                    | Action::Stray(..)
                    | Action::Struggle
                    | Action::Strike(_)
                    | Action::Seize(_)
                    | Action::Haul(_)
                    | Action::Bear(_)
                    | Action::Shout
                    | Action::Rouse(_)
            )
        );
        !pressing && !self.is_dry(pos) && matches!(self.go(i, pos, 4), Going)
    }

    fn act_aside(&mut self, i: usize) {
        let Some(mut side) = self.settlers[i].active_side() else {
            return;
        };
        let progress = self.perform(i, side.action, &mut side.work);
        if matches!(progress, Done) {
            self.practise(i, side.goal);
        }
        self.settlers[i].side = matches!(progress, Going).then_some(side);
    }

    /// Бросить план; в следующий тик цель выбирается заново.
    pub(crate) fn rethink(&mut self, i: usize) {
        let s = &mut self.settlers[i];
        s.goal = Goal::Idle;
        s.plan.clear();
        s.work = 0;
        s.path.clear();
        s.options.clear();
        s.watch = None;
    }

    pub(crate) fn perform(&mut self, i: usize, action: Action, work: &mut u32) -> Progress {
        match action {
            Action::Go { to, reach } => self.go(i, to, reach),
            Action::Approach(who) => {
                let Some(at) = self.whereabouts(who) else {
                    return Failed;
                };
                let path = &mut self.settlers[i].path;
                if path.first().is_some_and(|end| end.distance(at) > 1) {
                    path.clear();
                }
                self.go(i, at, 1)
            }
            Action::Sink(hex) => {
                if !labour(work, crate::larder::SINK_TICKS) {
                    return Going;
                }
                if self.sink(i, hex) { Done } else { Failed }
            }
            Action::Cast(bell) => {
                if !labour(work, crate::bauble::CAST_TICKS) {
                    return Going;
                }
                if self.cast(i, bell) { Done } else { Failed }
            }
            Action::Rig(hex) => {
                if !labour(work, crate::bauble::RIG_TICKS) {
                    return Going;
                }
                if self.rig(i, hex) { Done } else { Failed }
            }
            Action::Bestow(id) => {
                let until = self.tick + crate::bauble::BESTOW_TICKS as u64;
                if *work == 0 {
                    self.settlers[i].speech = Some(("Это тебе. Для тебя и отливалось", until));
                    let me = self.settlers[i].id;
                    if let Some(o) = self.settlers.iter_mut().find(|o| o.id == id) {
                        o.listening = Some((me, until + 2));
                    }
                }
                if !labour(work, crate::bauble::BESTOW_TICKS) {
                    return Going;
                }
                if self.bestow(i, id) { Done } else { Failed }
            }
            Action::Dedicate(hex) => {
                if *work == 0 {
                    self.settlers[i].speech = Some(("Гляди, дух, как блестит. Это тебе", self.tick + 60));
                }
                if !labour(work, crate::summons::OFFER_TICKS) {
                    return Going;
                }
                if self.dedicate(i, hex) { Done } else { Failed }
            }
            Action::Take(item, n) | Action::Draw(item, n, _) => {
                let below = matches!(action, Action::Draw(..));
                if self.stock(item) < n || below && self.kept(item) < n {
                    return Failed;
                }
                if below {
                    self.unkeep(item, n);
                }
                if let Item::Wood(cut) = item {
                    let for_fire = matches!(self.settlers[i].goal, Goal::Tend(_) | Goal::Cook | Goal::Burn(_));
                    self.take_logs(i, cut, n, for_fire);
                } else if let Item::Cube(matter) = item {
                    self.take_cubes(i, matter, n);
                } else {
                    *self.stock_mut(item) -= n;
                }
                self.settlers[i].carry = Some((item, n));
                if self.settlers[i].goal == Goal::Eat {
                    self.invite(i);
                    self.snatch(i, item);
                }
                if item.food().is_some() && matches!(self.settlers[i].goal, Goal::Eat | Goal::Feed(_)) {
                    self.last_portion(i);
                }
                Done
            }
            Action::Put(item, n, into) => {
                // С незнакомым медлят у огня: что-то сейчас будет.
                let trying = matches!(self.settlers[i].goal, Goal::Burn(_)) && matches!(into, Into::Lamp(_));
                if trying && !labour(work, WATCH_FIRE_TICKS) {
                    return Going;
                }
                if matches!(into, Into::Rack | Into::Line | Into::Vat) && !labour(work, SLICE_TICKS) {
                    return Going;
                }
                let progress = self.put(i, item, n, into);
                if trying && matches!(progress, Done) {
                    let line = if matches!(item, Item::Wood(_)) {
                        "Смотрите, горит!"
                    } else if item == CLAY {
                        "Ком стал как камень!"
                    } else if self.settlers[i].speech.is_some_and(|s| s.0 == "Жир вспыхнул!") {
                        "Жир вспыхнул!"
                    } else {
                        match Fuel::of(item) {
                            Some(Fuel::Fruit) => "Сморщился… и обуглился!",
                            Some(Fuel::Rot) => "Фу, ну и вонь!",
                            Some(Fuel::Stew) => "Зашипело… и обеда нет",
                            Some(Fuel::Brick) => "Покраснел и остыл",
                            Some(Fuel::Oil | Fuel::Char | Fuel::Dried) => "Ух, как занялось!",
                            _ => "Нет, это не горит",
                        }
                    };
                    self.settlers[i].speech = Some((line, self.tick + 40));
                }
                progress
            }
            Action::Extract(tool, thing, hex) => {
                // Кору снимают один раз.
                let bare = (tool, thing) == (Tool::Flake, Thing::Trunk) && self.tiles.get(&hex).is_some_and(|t| t.bare);
                let dug = matches!(thing, Thing::Clay | Thing::Turf) && self.built_on(hex);
                // Топору ветки не помеха: валят и дерево, с которого ещё не обобрали палки.
                let felled = (tool, thing) == (Tool::Axe, Thing::Trunk);
                let there =
                    self.tiles.get(&hex).is_some_and(|t| t.offers(thing) || felled && t.terrain == Terrain::Tree);
                let s = &self.settlers[i];
                let armed = s.wields(tool) && (tool != Tool::Wedge || s.has_stone);
                if bare || dug || !there || !armed {
                    return Failed;
                }
                // Раненая рука работает медленнее, и та, что чешется, тоже.
                let s = &self.settlers[i];
                let sore = 1.0 + 0.5 * s.wound.map_or(0.0, |w| w.depth.max(w.fester) / 100.0) + s.itch_slows();
                if !labour(work, (sore * self.toil(tool, thing, hex) as f32) as u32) {
                    return Going;
                }
                self.extract(i, hex, tool, thing);
                self.muse_on_camp(i);
                Done
            }
            Action::Hew(n) => {
                let s = &self.settlers[i];
                if s.adze.is_none() || s.carried(Item::Wood(Cut::Billet)) < n {
                    return Failed;
                }
                if !labour(work, 20 + HEW_TICKS * n) {
                    return Going;
                }
                self.hew(i);
                Done
            }
            Action::Twist => {
                if self.settlers[i].carried(Item::Fiber) < ROPE_FIBER {
                    return Failed;
                }
                if !labour(work, TWIST_TICKS) {
                    return Going;
                }
                if self.twist(i) { Done } else { Failed }
            }
            Action::Ply => {
                if !self.fiber_ready() {
                    return Failed;
                }
                if !labour(work, self.ply_ticks()) {
                    return Going;
                }
                if self.ply(i) { Done } else { Failed }
            }
            Action::Bend => {
                if !labour(work, crate::supple::BEND_TICKS) {
                    return Going;
                }
                if self.bend(i) { Done } else { Failed }
            }
            Action::Forge => {
                if self.settlers[i].ore.is_none() || !self.forge_lit() {
                    return Failed;
                }
                if !labour(work, FORGE_TICKS) {
                    return Going;
                }
                if self.forge(i) { Done } else { Failed }
            }
            Action::Stoke => {
                if !labour(work, STOKE_TICKS) {
                    return Going;
                }
                if self.stoke(i, self.yard.pos) { Done } else { Failed }
            }
            Action::Press(fruit, n) => {
                if self.settlers[i].carried(Item::Fruit(fruit)) < n || !self.settlers[i].has_stone {
                    return Failed;
                }
                if !labour(work, PRESS_TICKS) {
                    return Going;
                }
                if self.press(i, fruit, n) { Done } else { Failed }
            }
            Action::Lamp => {
                if self.settlers[i].carried(CLAY) == 0 || !self.hot() {
                    return Failed;
                }
                if !labour(work, LAMP_TICKS) {
                    return Going;
                }
                if self.make_lamp(i) { Done } else { Failed }
            }
            Action::Haft => {
                if self.settlers[i].blade.is_none() {
                    return Failed;
                }
                if !labour(work, BIND_TICKS) {
                    return Going;
                }
                if self.haft(i) { Done } else { Failed }
            }
            Action::Lash => {
                if self.settlers[i].carried(Item::Cane) < 2 || !self.settlers[i].has_rope {
                    return Failed;
                }
                if !labour(work, TWIST_TICKS) {
                    return Going;
                }
                self.settlers[i].speech = Some(("Лёгкий, а держит!", self.tick + 40));
                self.witness(i, Truth::Yields(Tool::Hand, Thing::Cane));
                Done
            }
            Action::Shift(hex) => match self.shift_bed(i, hex, work) {
                Some(true) => Done,
                Some(false) => Going,
                None => Failed,
            },
            Action::Refit(piece, hex, make) => {
                let (item, n) = piece.cost(make);
                let rough = self.furniture.iter().position(|f| f.pos == hex && f.piece == piece && f.make < make);
                let left = self.settlers[i].carried(item).checked_sub(n);
                let (Some(at), Some(left)) = (rough, left) else { return Failed };
                let tied = make != Make::Cane || self.settlers[i].has_rope;
                // Из-под спящего кровать не вынимают.
                if !tied || self.settlers.iter().any(|o| o.pos == hex && o.asleep()) {
                    return Failed;
                }
                if !labour(work, CRAFT_TICKS) {
                    return Going;
                }
                if make == Make::Plank {
                    self.spend_logs(i, n, false);
                } else {
                    self.settlers[i].has_rope = false;
                }
                self.settlers[i].carry = (left > 0).then_some((item, left));
                (self.furniture[at].make, self.furniture[at].state) = (make, 1.0);
                self.furniture[at].paint = None;
                let joy = if make == Make::Plank { "ровная доска" } else { "крепкий узел" };
                self.settlers[i].feel((joy, 8.0), self.tick + FEELING_TICKS);
                let name = self.settlers[i].name;
                self.log(format!("{name}: {} теперь {}", piece.label(), make.label()));
                Done
            }
            Action::Air(wear) => {
                if !labour(work, crate::damp::AIR_TICKS) {
                    return Going;
                }
                if self.air(i, wear) { Done } else { Failed }
            }
            Action::Hoist(hex) => {
                if !labour(work, crate::bridge::HOIST_TICKS) {
                    return Going;
                }
                if self.hoist(i, hex) { Done } else { Failed }
            }
            Action::Span(hex, deck) => {
                if !labour(work, crate::bridge::SPAN_TICKS) {
                    return Going;
                }
                if self.span(i, hex, deck) { Done } else { Failed }
            }
            Action::Lay(matter, n, hex) => {
                if !labour(work, LAY_TICKS * n) {
                    return Going;
                }
                if self.lay(i, matter, n, hex) { Done } else { Failed }
            }
            Action::Sow(fruit, hex) => {
                // Сажая, кто-то напевает: просто так или потому, что верит, будто песня растит.
                if *work == 0 {
                    let sing = self.sows_singing(i) && !self.hum_wakes(&self.settlers[i]);
                    let s = &mut self.settlers[i];
                    s.sowing_sung = sing;
                    if sing && s.hum == 0 {
                        s.hum = 1;
                    }
                }
                if !labour(work, self.sowing_ticks(i, SOW_TICKS)) {
                    return Going;
                }
                if self.sow(i, fruit, hex) { Done } else { Failed }
            }
            Action::Bake(_) => {
                if self.settlers[i].carried(CLAY) == 0 || !self.hot() {
                    return Failed;
                }
                if !labour(work, BAKE_TICKS) {
                    return Going;
                }
                if self.bake(i) { Done } else { Failed }
            }
            Action::Mould => {
                if self.settlers[i].carried(CLAY) < POT_CLAY || self.drying().is_some() {
                    return Failed;
                }
                if !labour(work, MOULD_TICKS) {
                    return Going;
                }
                if self.mould(i) { Done } else { Failed }
            }
            Action::Harden => {
                if self.drying().is_none() || !self.forge_lit() {
                    return Failed;
                }
                if !labour(work, HARDEN_TICKS) {
                    return Going;
                }
                if self.fire_clay(i) { Done } else { Failed }
            }
            Action::Bind => {
                let s = &self.settlers[i];
                if !(s.has_stick && s.has_flake && s.has_rope) {
                    return Failed;
                }
                if !labour(work, BIND_TICKS) {
                    return Going;
                }
                if self.bind(i) { Done } else { Failed }
            }
            Action::Whittle => {
                let s = &self.settlers[i];
                if !(s.has_stick && s.has_flake) {
                    return Failed;
                }
                if !labour(work, WHITTLE_TICKS) {
                    return Going;
                }
                if self.whittle(i) { Done } else { Failed }
            }
            Action::Brood => {
                if !labour(work, BROOD_TICKS) {
                    return Going;
                }
                Done
            }
            Action::Encore(id) => {
                if !labour(work, 20) {
                    return Going;
                }
                if self.ask_encore(i, id) { Done } else { Failed }
            }
            Action::Till(hex) => {
                if !labour(work, crate::husbandry::TILL_TICKS) {
                    return Going;
                }
                if self.till(i, hex) { Done } else { Failed }
            }
            Action::Fence(hex, cane) => {
                if !labour(work, crate::husbandry::FENCE_TICKS) {
                    return Going;
                }
                if self.fence(i, hex, cane) { Done } else { Failed }
            }
            Action::Bait(hex) => {
                if !labour(work, crate::neighbour::BAIT_TICKS) {
                    return Going;
                }
                if self.lay_bait(i, hex) { Done } else { Failed }
            }
            Action::Scratch(id) => match self.scratch(i, id, work) {
                None => Going,
                Some(true) => Done,
                Some(false) => Failed,
            },
            Action::Coax(id) => match self.coax(i, id, work) {
                None => Going,
                Some(true) => Done,
                Some(false) => Failed,
            },
            Action::Shoo(id) => match self.shoo(i, id, work) {
                None => Going,
                Some(true) => Done,
                Some(false) => Failed,
            },
            Action::Lull(id) => match self.lull(i, id, work) {
                None => Going,
                Some(true) => Done,
                Some(false) => Failed,
            },
            Action::Recall(id) => match self.recall(i, id, work) {
                None => Going,
                Some(true) => Done,
                Some(false) => Failed,
            },
            Action::Tale(id) => match self.tale(i, id, work) {
                None => Going,
                Some(true) => Done,
                Some(false) => Failed,
            },
            Action::Chant(_) => {
                let lead = self.chant_lead(i);
                if *work == 0 {
                    if lead.is_none() {
                        return Failed;
                    }
                    self.make_merry(i, true);
                    self.strike_song(i);
                    self.stats.chants += 1;
                }
                let Some(beats) = lead.and_then(|j| self.settlers[j].drumming()).map(|d| d.1) else {
                    self.pass_song(i, Some(("пели под стук", 5.0)));
                    return Done;
                };
                *work = lead.map_or(*work + 1, |j| self.in_step(i, j));
                if work.is_multiple_of(BAR) {
                    self.sing_round(i, Some(beats));
                }
                Going
            }
            Action::Stretch => {
                let s = &self.settlers[i];
                if !s.has_rope || s.carried(Item::Pelt) == 0 || self.second_crock().is_none() {
                    return Failed;
                }
                if !labour(work, STRETCH_TICKS) {
                    return Going;
                }
                if self.stretch(i) { Done } else { Failed }
            }
            Action::Inquire(craft) => {
                if *work == 0 {
                    if self.within_earshot(i).is_empty() {
                        return if self.inquire(i, craft) { Done } else { Failed };
                    }
                    self.settlers[i].speech = Some(("Кто-нибудь такое умеет?", self.tick + INQUIRE_TICKS as u64 / 2));
                }
                if *work == INQUIRE_TICKS / 2 {
                    self.reply_all(i, craft);
                }
                if !labour(work, INQUIRE_TICKS) {
                    return Going;
                }
                if self.inquire(i, craft) { Done } else { Failed }
            }
            Action::Broach(slot) => {
                if !labour(work, BROACH_TICKS) {
                    return Going;
                }
                if self.broach(i, slot) { Done } else { Failed }
            }
            Action::Drum(surface) => {
                // Кожа могла лопнуть, а горшок понадобиться для еды.
                if !self.sounds(surface) {
                    return Failed;
                }
                let lead = self.lead_of(i);
                if *work == 0 {
                    self.make_merry(i, true);
                    self.strike_up(i);
                    self.ward_off(i);
                    if let Some(j) = lead {
                        let second = self.band_of(j).iter().any(|&k| k != i);
                        self.stats.duets += !second as u32;
                        self.stats.trios += second as u32;
                    }
                }
                // Ведущий умолк, и подыгрывать больше некому.
                if self.settlers[i].goal != Goal::Drum && lead.is_none() {
                    self.pass_on(i);
                    return Done;
                }
                // Подыгрывающий держится доли ведущего.
                *work = lead.map_or(*work + 1, |j| self.in_step(i, j));
                if work.is_multiple_of(BAR) {
                    self.turn_around(i, surface);
                }
                if lead.is_some() || *work < BAR * self.bars(&self.settlers[i]) {
                    return Going;
                }
                self.pass_on(i);
                self.settlers[i].tapped |= surface == Surface::Pot;
                if surface == Surface::Drum {
                    self.wear_drum();
                }
                self.settlers[i].feel(("настучались всласть", 5.0), self.tick + FEELING_TICKS);
                Done
            }
            Action::Quaff(kind) => {
                if self.stock(Item::Brew(kind)) == 0 {
                    return Failed;
                }
                if !labour(work, QUAFF_TICKS) {
                    return Going;
                }
                if self.quaff(i, kind) { Done } else { Failed }
            }
            Action::Grease => {
                if !labour(work, crate::dye::GREASE_TICKS) {
                    return Going;
                }
                if self.mix_grease(i) { Done } else { Failed }
            }
            Action::Paint(canvas) => {
                if !labour(work, crate::dye::PAINT_TICKS) {
                    return Going;
                }
                if self.adorn(i, canvas) { Done } else { Failed }
            }
            Action::Hoard(item, n, hex) => {
                if !labour(work, crate::hoard::HOARD_TICKS) {
                    return Going;
                }
                if self.bury_hoard(i, item, n, hex) { Done } else { Failed }
            }
            Action::Line(hex) => {
                if !labour(work, crate::hoard::HOARD_TICKS) {
                    return Going;
                }
                if self.line_pit(i, hex) { Done } else { Failed }
            }
            Action::Unhoard(hex) => {
                if !labour(work, crate::hoard::HOARD_TICKS) {
                    return Going;
                }
                if self.dig_hoard(i, hex) { Done } else { Failed }
            }
            Action::Unsoak(fruit, n) => {
                if !labour(work, TAKE_DOWN_TICKS) {
                    return Going;
                }
                if self.unsoak(i, fruit, n) { Done } else { Failed }
            }
            Action::TakeDown(slot) => {
                if !labour(work, TAKE_DOWN_TICKS) {
                    return Going;
                }
                if self.take_down(i, slot) { Done } else { Failed }
            }
            Action::Unearth(hex) => {
                if self.mound().is_none_or(|m| m.pos != hex) {
                    self.settlers[i].watch = None;
                    return Failed;
                }
                // Дым ушёл, но внутри ещё может быть жар: ждут, кто на глаз, кто песнями.
                if *work == 0 && self.smoke() == crate::Smoke::Gone && !self.wait_cool(i) {
                    return Going;
                }
                if !labour(work, UNEARTH_TICKS) {
                    return Going;
                }
                if self.unearth(i, hex) { Done } else { Failed }
            }
            Action::Arm => {
                if !self.settlers[i].has_stick {
                    let found = self.pile_stick(i);
                    self.settlers[i].has_stick = found;
                }
                if self.settlers[i].has_stick { Done } else { Failed }
            }
            Action::Pick(fruit, hex) => {
                if !self.yields(hex, Item::Fruit(fruit)) {
                    return Failed;
                }
                let under = self.tiles[&hex].crop.is_some_and(|c| c.place == Place::Under);
                if !labour(work, if under { DIG_TICKS } else { PICK_TICKS }) {
                    return Going;
                }
                self.gather(i, hex, fruit)
            }
            Action::Eat(item) => {
                let s = &mut self.settlers[i];
                if *work == 0 {
                    // Порция сразу отправляется в рот и освобождает руки.
                    let have = s.carried(item);
                    if have == 0 {
                        return Failed;
                    }
                    s.carry = (have > 1).then_some((item, have - 1));
                    self.mind_the_seat(i);
                }
                // За общей едой не торопятся.
                let s = &self.settlers[i];
                let slow = self.sitting(s) || (self.mealtime() && s.pos.distance(self.yard.pos) <= 2);
                if !labour(work, if slow { MEAL_TICKS } else { EAT_TICKS }) {
                    return Going;
                }
                let (pos, seated) = (self.settlers[i].pos, self.sitting(&self.settlers[i]));
                let seat = self.furniture.iter().position(|f| f.pos == pos && f.piece == Piece::Bench);
                let fine = seat.is_some_and(|k| self.furniture[k].make == Make::Plank);
                if let Some(k) = seat.filter(|_| seated) {
                    self.wear_out(k);
                }
                let s = &mut self.settlers[i];
                if fine {
                    s.feel(("еда за ровным столом", 5.0), self.tick + FEELING_TICKS);
                }
                if matches!(item, Item::Stew(_)) {
                    s.feel(("горячая еда", 7.0), self.tick + FEELING_TICKS);
                }
                self.ingest(i, item);
                self.dine(i, item);
                if let Item::Fruit(f) = item
                    && matches!(f.state, State::Fresh | State::Wilted)
                {
                    self.drop_core(i, f.kind);
                    self.lick_fingers(i, f.kind);
                }
                Done
            }
            Action::Sniff(fruit) => {
                if self.settlers[i].carried(Item::Fruit(fruit)) == 0 {
                    return Failed;
                }
                if !labour(work, crate::sense::SNIFF_TICKS) {
                    return Going;
                }
                // Учуяв дурное, есть раздумывают: выбирать придётся заново.
                if self.sniff(i, fruit) && self.settlers[i].goal == Goal::Eat { Failed } else { Done }
            }
            Action::Rub(item) => {
                if self.settlers[i].carried(item) == 0 {
                    return Failed;
                }
                if !labour(work, crate::sense::RUB_TICKS) {
                    return Going;
                }
                if self.rub(i, item) { Done } else { Failed }
            }
            Action::Sleep => {
                *work += 1;
                self.settlers[i].speech = None;
                if self.settlers[i].fatigue > 2.0 {
                    return Going;
                }
                self.wake(i);
                Done
            }
            Action::Cook => {
                let Some(kind) = self.yard.pot.filter(|_| self.hot() && self.crock().is_some()) else {
                    return Failed;
                };
                if !labour(work, COOK_TICKS) {
                    return Going;
                }
                self.yard.pot = None;
                *self.stock_mut(Item::Stew(kind)) += STEW_PER_POT;
                self.stats.stews += 1;
                self.served(i, kind);
                self.drip(i, kind);
                self.notice_brick(i);
                self.wear_crock();
                if !self.is_high() && self.tick > self.yard.table_until + TABLE_PAUSE {
                    self.yard.table_until = self.tick + TABLE_TICKS;
                    self.settlers[i].speech = Some(("К столу!", self.tick + 40));
                    self.log(format!("{} зовёт всех к столу", self.settlers[i].name));
                }
                Done
            }
            Action::LightTorch => {
                // Факел — это горящая палка.
                if self.fire().fuel <= TORCH_MIN_FUEL {
                    return Failed;
                }
                self.stow_lamp(i);
                if self.lamp_ready() && !self.prefers_torch(&self.settlers[i]) {
                    self.take_lamp(i);
                    return Done;
                }
                let left = self.torch_stick(i);
                if left.is_none() {
                    let fire = self.fire_at();
                    self.lamps[fire].fuel -= EMBER_FUEL;
                }
                let s = &mut self.settlers[i];
                (s.torch, s.smoulder) = (left.unwrap_or(TORCH_TICKS), None);
                Done
            }
            Action::DouseTorch => {
                if self.settlers[i].lamp.is_some() {
                    self.stow_lamp(i);
                    return Done;
                }
                // Недогоревшую палку затыкают за пояс: ещё пригодится. А огарок — в костёр.
                if self.settlers[i].torch > STUB {
                    self.settlers[i].put_out();
                } else {
                    let left = std::mem::take(&mut self.settlers[i].torch);
                    self.burn_stub(left);
                }
                Done
            }
            // Находку заметит само мышление и сменит цель; здесь только ходьба.
            Action::Search(_, to) => self.go(i, to, 1),
            Action::Beckon => {
                let me = &self.settlers[i];
                let (pos, now) = (me.pos, self.tick);
                let helped = self.settlers.iter().any(|o| o.id != me.id && o.torch > 0 && o.pos.distance(pos) <= 2);
                if helped {
                    return Done;
                }
                if work.is_multiple_of(60) {
                    let s = &mut self.settlers[i];
                    s.called_at = Some(now);
                    s.speech = Some(("Сюда! Одному не унести!", now + 40));
                }
                if !labour(work, BECKON_TICKS) {
                    return Going;
                }
                let s = &mut self.settlers[i];
                s.given_up.push((s.goal, now + BECKON_PAUSE));
                s.feel(("находка осталась во тьме", -5.0), now + FEELING_TICKS);
                s.speech = Some(("Эх… не унести", now + 40));
                Failed
            }
            Action::Rally => {
                let (pos, now) = (self.settlers[i].pos, self.tick);
                if self.backed(&self.settlers[i]) || self.lit_by_friend(&self.settlers[i]) {
                    return Done;
                }
                if work.is_multiple_of(60) {
                    let s = &mut self.settlers[i];
                    s.called_at = Some(now);
                    s.speech = Some(("Там не одна! Посветите!", now + 40));
                }
                // Кто-то уже зажигает или идёт — его дожидаются.
                let me = self.settlers[i].id;
                let coming = self.settlers.iter().any(|o| o.goal == Goal::Back(me) && o.pos.distance(pos) <= 12);
                if !labour(work, if coming { 3 * RALLY_TICKS } else { RALLY_TICKS }) {
                    return Going;
                }
                let s = &mut self.settlers[i];
                s.given_up.push((s.goal, now + crate::shade::REST));
                s.speech = Some(("Один не пойду", now + 40));
                Failed
            }
            Action::Trace(id) => self.trace(i, id),
            Action::Cover(id) => {
                let Some(at) = self.person(id).map(|o| o.pos).filter(|_| self.on_the_hunt(id)) else {
                    return Done;
                };
                if self.settlers[i].torch == 0 {
                    return Failed;
                }
                // Издалека, чтобы не спугнуть, а когда нужно — вплотную.
                let close = self.needs_light_now(id);
                if close && self.captive(id).is_some() && self.settlers[i].speech.is_none() {
                    self.settlers[i].speech = Some(("Держи! Свечу!", self.tick + 30));
                }
                match self.go(i, at, if close { 1 } else { crate::hunt::BEHIND }) {
                    Stuck => Stuck,
                    _ => Going,
                }
            }
            Action::PickUp(hex) => {
                let Some(tile) = self.tiles.get_mut(&hex).filter(|t| t.pelts > 0) else {
                    return Failed;
                };
                let found = std::mem::take(&mut tile.pelts);
                let s = &mut self.settlers[i];
                s.carry = Some((Item::Pelt, s.carried(Item::Pelt) + found.min(s.room(Item::Pelt))));
                Done
            }
            Action::Sew(wear) => {
                let (item, n) = wear.cost();
                if self.settlers[i].carried(item) < n {
                    return Failed;
                }
                if !labour(work, SEW_TICKS) {
                    return Going;
                }
                let left = self.settlers[i].carried(item) - n;
                self.settlers[i].carry = (left > 0).then_some((item, left));
                let dye = (noise::hash(self.seed ^ 53, self.tick as i64, i as i64, 0) % 251) as u8;
                self.yard.wardrobe.push(Garment { kind: wear, dye, state: 1.0, memory: None, wet: 0.0, paint: None });
                self.stats.sewn += 1;
                Done
            }
            Action::PutOn(wear) => {
                if !labour(work, 10) {
                    return Going;
                }
                let Some(at) = self.yard.wardrobe.iter().position(|g| g.kind == wear) else {
                    return Failed;
                };
                let garment = self.yard.wardrobe.remove(at);
                let s = &mut self.settlers[i];
                s.garments.retain(|g| g.kind != wear);
                s.garments.push(garment);
                s.feel(("обновка", 9.0), self.tick + FEELING_TICKS);
                let line = format!("{}: обновка — {}", s.name, wear.label());
                self.log(line);
                Done
            }
            Action::WarmUp => {
                *work += 1;
                if self.settlers[i].chill > 5.0 { Going } else { Done }
            }
            Action::Drink(hex) => {
                if self.tiles.get(&hex).is_none_or(|t| t.terrain != Terrain::Water) {
                    return Failed;
                }
                self.sip_from(i, hex);
                self.splash(i, hex);
                let s = &mut self.settlers[i];
                s.thirst = (s.thirst - 2.0).max(0.0);
                *work += 1;
                if s.thirst > 0.0 { Going } else { Done }
            }
            Action::Scoop(vessel, hex) => {
                let there = self.tiles.get(&hex).is_some_and(|t| t.terrain == Terrain::Water);
                if !there || self.settlers[i].carried(vessel) != 1 {
                    return Failed;
                }
                if !labour(work, SCOOP_TICKS) {
                    return Going;
                }
                self.settlers[i].carry = Some((Item::Water, 1));
                self.settlers[i].rinse_hands();
                Done
            }
            Action::Boil => {
                if !self.yard.water || !self.hot() || self.crock().is_none() {
                    return Failed;
                }
                if !labour(work, BOIL_TICKS) {
                    return Going;
                }
                self.boil_up(i);
                Done
            }
            Action::Sip => {
                if self.yard.boiled == 0 {
                    return Failed;
                }
                if !labour(work, QUAFF_TICKS) {
                    return Going;
                }
                if self.drink_boiled(i) { Done } else { Failed }
            }
            Action::Wash(at) => {
                let s = &self.settlers[i];
                if s.wound.is_none() && s.ring_dose <= 0.0 || at.is_none() && self.yard.boiled == 0 {
                    return Failed;
                }
                if !labour(work, crate::wound::WASH_TICKS) {
                    return Going;
                }
                if self.wash(i, at) { Done } else { Failed }
            }
            Action::Talk(talk, id) => self.talk(i, talk, id, work),
            Action::Pastime(p) => {
                let pastime = &PASTIMES[p as usize];
                let now = self.tick;
                if *work == 0 {
                    self.make_merry(i, pastime.loud);
                }
                let s = &mut self.settlers[i];
                if *work == 0 {
                    s.speech = pastime.line.map(|line| (line, now + pastime.ticks as u64));
                }
                if !labour(work, pastime.ticks) {
                    return Going;
                }
                s.boredom = (s.boredom - pastime.relief).max(0.0);
                s.feel(pastime.mood, now + FEELING_TICKS);
                Done
            }
            Action::Plead(way) => {
                if *work == 0 {
                    let line = match way {
                        crate::custom::Way::Song => Some("Храни огонь, храни дом…"),
                        crate::custom::Way::Drum => Some("Тум… тум-тум…"),
                        crate::custom::Way::Dance => Some("Гляди, дух! Эх!"),
                        _ => None,
                    };
                    if let Some(line) = line.filter(|_| self.settlers[i].speech.is_none()) {
                        self.settlers[i].speech = Some((line, self.tick + 60));
                    }
                }
                *work += 1;
                if self.still_pleading(&self.settlers[i], way) { Going } else { Done }
            }
            Action::Linger => {
                if *work == 0 {
                    self.open_evening(i);
                }
                *work += 1;
                if self.tick < self.yard.table_until || self.yard.evening.is_some() || self.sits_by_custom(i, *work) {
                    return Going;
                }
                let me = &self.settlers[i];
                let together = |o: &Settler| o.id != me.id && !o.asleep() && o.pos.distance(me.pos) <= 3;
                if *work > 100 && self.settlers.iter().any(together) {
                    let until = self.tick + FEELING_TICKS;
                    let s = &mut self.settlers[i];
                    s.loneliness = (s.loneliness - 20.0).max(0.0);
                    s.feel(("посидели вместе", 9.0), until);
                }
                Done
            }
            Action::Strike(id) => {
                let near = self.whereabouts(Who::Shade(id));
                if near.is_none_or(|at| at.distance(self.settlers[i].pos) > 1) {
                    return Failed;
                }
                if !labour(work, STRIKE_TICKS) {
                    return Going;
                }
                if self.strike(i, id) { Done } else { Failed }
            }
            Action::Seize(id) => {
                let near = self.whereabouts(Who::Shade(id));
                if near.is_none_or(|at| at.distance(self.settlers[i].pos) > 1) {
                    return Failed;
                }
                if !labour(work, SEIZE_TICKS) {
                    return Going;
                }
                if self.seize(i, id) { Done } else { Failed }
            }
            Action::Haul(id) => {
                let me = self.settlers[i].id;
                let Some(at) = self.captive(me).filter(|s| s.id == id).map(|s| s.pos) else {
                    return Done;
                };
                if work.is_multiple_of(60) && !self.is_safe(self.settlers[i].pos) {
                    let now = self.tick;
                    let s = &mut self.settlers[i];
                    (s.called_at, s.speech) = (Some(now), Some(("Держу! Посветите!", now + 30)));
                }
                *work += 1;
                // Под чужим факелом или у костра держат на месте, пока не растает.
                let bright = self.glare(at) > 1.5;
                if !bright && (self.tick / STEP_TICKS).is_multiple_of(2) {
                    let pos = self.settlers[i].pos;
                    // Кромки мало: втащить на свет надо саму тень.
                    let home = (self.yard.pos, 2);
                    let (to, reach) = if self.is_safe(pos) { home } else { self.haven(pos).map_or(home, |h| (h, 0)) };
                    if let Stuck = self.go(i, to, reach) {
                        return Stuck;
                    }
                }
                Going
            }
            Action::Bear(id) => {
                let me = self.settlers[i].id;
                let Some(k) = self.bodies.iter().position(|b| b.id == id) else { return Done };
                let body = &self.bodies[k];
                if body.bearer.is_some_and(|x| x != me) {
                    return Failed;
                }
                let pos = self.settlers[i].pos;
                if body.bearer.is_none() {
                    if body.pos != pos {
                        return match self.go(i, body.pos, 0) {
                            Stuck => Stuck,
                            _ => Going,
                        };
                    }
                    self.bodies[k].bearer = Some(me);
                    let (now, who, name) = (self.tick, self.settlers[i].name, self.bodies[k].name);
                    self.settlers[i].speech = Some(("Не отдам тебя ей", now + 40));
                    self.log(format!("{who} поднимает тело: {name}"));
                }
                if self.is_safe(pos) {
                    self.lay_body(i, k);
                    return Done;
                }
                *work += 1;
                // С ношей идут вдвое медленнее.
                if (self.tick / STEP_TICKS).is_multiple_of(2) {
                    let to = self.haven(pos).unwrap_or(self.yard.pos);
                    if let Stuck = self.go(i, to, 0) {
                        return Stuck;
                    }
                }
                self.bodies[k].pos = self.settlers[i].pos;
                Going
            }
            Action::Fan => {
                let s = &mut self.settlers[i];
                let Some((left, until)) = s.smoulder else { return Failed };
                if until <= self.tick {
                    s.smoulder = None;
                    return Failed;
                }
                if !labour(work, FAN_TICKS) {
                    return Going;
                }
                let until = self.tick + 25;
                let s = &mut self.settlers[i];
                (s.torch, s.smoulder) = (left, None);
                match &mut s.lamp {
                    Some(oil) => *oil = 0,
                    // Тлеет та, что горела, а целую палку за поясом не трогают.
                    None if s.stub > 0 => drop(s.draw_stick()),
                    None => {}
                }
                s.speech = Some(("Гори, гори…", until));
                self.stats.rekindled += 1;
                Done
            }
            Action::Struggle => {
                let now = self.tick;
                let s = &mut self.settlers[i];
                if work.is_multiple_of(40) {
                    (s.called_at, s.speech) = (Some(now), Some(("Помогите!", now + 25)));
                }
                *work += 1;
                if work.is_multiple_of(WRESTLE_TICKS) && self.wrest(i) { Done } else { Going }
            }
            Action::Shout => {
                let now = self.tick;
                let s = &mut self.settlers[i];
                if *work == 0 {
                    s.called_at = Some(now);
                    s.speech = Some(("Помогите!", now + 25));
                }
                if labour(work, 12) { Done } else { Going }
            }
            Action::Peer => {
                if !labour(work, PEER_TICKS) {
                    return Going;
                }
                self.sight(i);
                Done
            }
            Action::Knock => {
                if !labour(work, KNOCK_TICKS) {
                    return Going;
                }
                self.knock(i);
                Done
            }
            Action::Rouse(id) => {
                let at = self.whereabouts(Who::Person(id));
                if at.is_none_or(|at| at.distance(self.settlers[i].pos) > 2) {
                    return Failed;
                }
                if *work == 0 {
                    self.settlers[i].speech = Some((self.wake_call(id), self.tick + 20));
                }
                if !labour(work, ROUSE_TICKS) {
                    return Going;
                }
                if self.rouse(i, id) { Done } else { Failed }
            }
            Action::Carve(id, hex) => {
                let left = self.settlers[i].carried(Item::Wood(Cut::Stick)).checked_sub(POST_WOOD);
                let free = self.is_safe(hex) && self.furniture_at(hex).is_none() && !self.hallowed(hex);
                let (Some(left), true) = (left, free) else {
                    return Failed;
                };
                if !labour(work, CARVE_TICKS) {
                    return Going;
                }
                if !self.raise_post(i, id, hex) {
                    return Failed;
                }
                self.spend_logs(i, POST_WOOD, false);
                self.settlers[i].carry = (left > 0).then_some((Item::Wood(Cut::Stick), left));
                Done
            }
            Action::Inscribe(hex) => {
                let piece = Item::Wood(Cut::Bark);
                let left = self.settlers[i].carried(piece).checked_sub(1);
                let free = self.is_safe(hex) && self.furniture_at(hex).is_none() && self.grave_at(hex).is_none();
                let (Some(left), true, true) = (left, free, self.settlers[i].has_flake) else {
                    return Failed;
                };
                if !labour(work, CARVE_TICKS) {
                    return Going;
                }
                if !self.inscribe(i, hex) {
                    return Failed;
                }
                self.spend_logs(i, 1, false);
                self.settlers[i].carry = (left > 0).then_some((piece, left));
                Done
            }
            Action::Read(hex) => {
                let Some(tablet) = self.tablet_at(hex) else {
                    return Failed;
                };
                let ticks = READ_TICKS * (1 + self.settlers[i].unread(tablet) as u32);
                if !labour(work, ticks) {
                    return Going;
                }
                if self.peruse(i, hex) { Done } else { Failed }
            }
            Action::Remember(id) => {
                if *work == crate::voice::DIRGE_FROM {
                    let words = self.dirge(i, id).unwrap_or_else(|| self.words_for(i));
                    self.settlers[i].speech = Some((words, self.tick + 40));
                }
                // Пока поют, поминки не кончаются.
                let ticks = if self.settlers[i].hum > 0 {
                    crate::voice::DIRGE_FROM + crate::voice::CHOIR_BARS * BAR
                } else {
                    REMEMBER_TICKS
                };
                if !labour(work, ticks) {
                    return Going;
                }
                if self.remember_fallen(i, id) { Done } else { Failed }
            }
            Action::Confront(id) => {
                let Some(j) = self.listener(i, id) else {
                    return Failed;
                };
                let start = self.tick - *work as u64;
                let (Some(k), Some(answer)) = (self.sorest(i, id), self.answer(i, j, start)) else {
                    return Failed;
                };
                let line = self.settlers[i].grudges[k].deed.judgement().line;
                self.converse(i, j, *work, QUARREL_TICKS, line, answer.line());
                if !labour(work, QUARREL_TICKS) {
                    return Going;
                }
                self.settle_quarrel(i, j, answer);
                Done
            }
            Action::Apologize(id) => {
                let Some(j) = self.listener(i, id) else {
                    return Failed;
                };
                if self.settlers[j].hurt_by(self.settlers[i].id) == 0.0 {
                    return Failed;
                }
                let accepted = self.accepts(j, self.settlers[i].id, self.tick - *work as u64);
                let reply = if accepted { "Ладно. Забыли" } else { "Мне нужно время" };
                self.converse(i, j, *work, APOLOGY_TICKS, "Прости меня", reply);
                if !labour(work, APOLOGY_TICKS) {
                    return Going;
                }
                self.make_up(i, j, accepted);
                Done
            }
            Action::Persuade(id, other) => {
                let Some(j) = self.listener(i, id) else {
                    return Failed;
                };
                if self.settlers[j].hurt_by(other) == 0.0 {
                    return Failed;
                }
                self.converse(i, j, *work, PERSUADE_TICKS, "Нам всем жить у одного огня", "…");
                if !labour(work, PERSUADE_TICKS) {
                    return Going;
                }
                self.mediate(i, j, other, self.tick);
                Done
            }
            Action::Comfort(id) => {
                let Some(j) = self.settlers.iter().position(|o| o.id == id) else {
                    return Failed;
                };
                if self.settlers[j].asleep() || self.settlers[j].pos.distance(self.settlers[i].pos) > 2 {
                    return Failed;
                }
                self.converse(i, j, *work, COMFORT_TICKS, "Я рядом", "…");
                if !labour(work, COMFORT_TICKS) {
                    return Going;
                }
                self.comfort(i, j, self.tick);
                Done
            }
            Action::Ladle => {
                if self.yard.boiled == 0 {
                    return Failed;
                }
                if !labour(work, SCOOP_TICKS) {
                    return Going;
                }
                self.yard.boiled -= 1;
                self.settlers[i].carry = Some((Item::Water, 1));
                Done
            }
            Action::Cull(_, hex) => {
                if !labour(work, crate::herb::CULL_TICKS) {
                    return Going;
                }
                if self.cull(i, hex) { Done } else { Failed }
            }
            Action::Cure(id, ail, remedy) => match self.administer(i, id, ail, remedy, work) {
                None => Failed,
                Some(false) => Going,
                Some(true) => Done,
            },
            Action::Nurse(id, aid) => match self.nurse(i, id, aid, work) {
                None => Failed,
                Some(false) => Going,
                Some(true) => Done,
            },
            Action::Give(id) => {
                let Some((item, n)) = self.settlers[i].carry.filter(|c| c.0.food().is_some()) else {
                    return Failed;
                };
                let Some(j) = self.settlers.iter().position(|o| o.id == id) else {
                    return Failed;
                };
                if self.settlers[j].pos.distance(self.settlers[i].pos) > 2 {
                    return Failed;
                }
                if *work == 0 {
                    let line = item.food().map_or("Поешь", |f| self.offer_line(i, id, f.kind));
                    self.settlers[i].speech = Some((line, self.tick + OFFER_TICKS as u64));
                    self.settlers[j].listening = Some((self.settlers[i].id, self.tick + OFFER_TICKS as u64 + 2));
                }
                if !labour(work, OFFER_TICKS) {
                    return Going;
                }
                if !self.offered(i, j, item) {
                    return Done;
                }
                self.settlers[i].carry = (n > 1).then_some((item, n - 1));
                let until = self.tick + FEELING_TICKS;
                self.ingest(j, item);
                self.settlers[j].feel(("еда из чужих рук", 8.0), until);
                if self.settlers[j].ailing() {
                    self.credit(i, j, crate::care::FED);
                }
                self.deed(i, Deed::Share, Some(id));
                self.clear_up(i);
                self.stats.shared += 1;
                Done
            }
            Action::Break(kind) => {
                if *work == 0 {
                    let line = match kind {
                        Outburst::Rage => "Да сколько можно!!",
                        Outburst::Cry => "Я больше не могу…",
                        _ => "…",
                    };
                    self.settlers[i].speech = Some((line, self.tick + 40));
                }
                *work += 1;
                if self.settlers[i].outburst.is_some() { Going } else { Done }
            }
            Action::Stray(_, to) => {
                *work += 1;
                // Ноги под чарами еле идут: вдвое медленнее обычного.
                if !((self.tick + i as u64) / STEP_TICKS).is_multiple_of(2) {
                    return Going;
                }
                let progress = self.go(i, to, 2);
                if !matches!(progress, Going) {
                    self.settlers[i].spell = None;
                }
                progress
            }
            Action::Craft(piece, hex) => self.craft(i, piece, hex, work),
            Action::Stuff(hex) => self.stuff(i, hex, work),
            Action::Glean(hex) => {
                if !labour(work, PICK_TICKS) {
                    return Going;
                }
                if self.glean(i, hex) { Done } else { Failed }
            }
            Action::Kindle(hex) => {
                if !labour(work, crate::camp::KINDLE_TICKS) {
                    return Going;
                }
                if self.found(i, hex) { Done } else { Failed }
            }
            Action::Attend(_) => {
                if !labour(work, crate::summons::LOOK_TICKS) {
                    return Going;
                }
                self.attend(i);
                Done
            }
            Action::Complain(id) => {
                let Some(j) = self.listener(i, id) else { return Failed };
                if *work == 0 {
                    let (me, until) = (self.settlers[i].id, self.tick + crate::healer::COMPLAIN_TICKS as u64 + 2);
                    self.settlers[i].speech = Some(("Худо мне. Чем лечиться?", self.tick + 30));
                    self.settlers[j].listening = Some((me, until));
                }
                if !labour(work, crate::healer::COMPLAIN_TICKS) {
                    return Going;
                }
                if self.complain(i, id) { Done } else { Failed }
            }
            Action::Show(id, herb, ail) => {
                let Some(j) = self.listener(i, id) else { return Failed };
                if *work == 0 {
                    let (me, until) = (self.settlers[i].id, self.tick + crate::sheaf::SHOW_TICKS as u64 + 2);
                    self.settlers[i].speech = Some(("Смотри, вот эта помогает", self.tick + 45));
                    self.settlers[j].listening = Some((me, until));
                }
                if !labour(work, crate::sheaf::SHOW_TICKS) {
                    return Going;
                }
                if self.show_herb(i, j, herb, ail) { Done } else { Failed }
            }
            Action::Consult(id) => {
                let Some(j) = self.listener(i, id) else { return Failed };
                if *work == 0 {
                    let (me, until) = (self.settlers[i].id, self.tick + crate::seer::CONSULT_TICKS as u64 + 2);
                    self.settlers[i].speech = Some(("Скажи, чего хочет дух?", self.tick + 30));
                    self.settlers[j].listening = Some((me, until));
                }
                if !labour(work, crate::seer::CONSULT_TICKS) {
                    return Going;
                }
                if self.consult(i, id) { Done } else { Failed }
            }
            Action::Offer(item, hex) => {
                if *work == 0 {
                    let fear = self.settlers[i].owes == Some(crate::summons::Debt::Fear);
                    let line = if fear {
                        "Возьми, только не трогай нас"
                    } else {
                        "Это тебе. Спасибо, дух"
                    };
                    self.settlers[i].speech = Some((line, self.tick + 60));
                }
                if !labour(work, crate::summons::OFFER_TICKS) {
                    return Going;
                }
                if self.lay_offering(i, item, hex) { Done } else { Failed }
            }
            Action::Settle(fire) => {
                if self.arrive(i, fire) {
                    Done
                } else {
                    Failed
                }
            }
            Action::Unmount(hex) => {
                let Some(k) = self.lamps.iter().position(|l| l.pos == hex && l.oil) else { return Failed };
                if self.settlers[i].carry.is_some() {
                    return Failed;
                }
                if !labour(work, STAKE_TICKS) {
                    return Going;
                }
                let lamp = self.lamps.remove(k);
                self.decant(lamp.fuel);
                self.spurned.push(lamp);
                self.forsaken.retain(|&h| h != hex);
                self.settlers[i].carry = Some((Item::Lamp, 1));
                self.settlers[i].speech = Some(("Тьме её не оставим", self.tick + 40));
                let name = self.settlers[i].name;
                self.log(format!("{name} снимает лампу с брошенной земли"));
                Done
            }
            Action::Build(item, hex) => {
                let asked = self.sites.contains(&hex);
                let free =
                    self.is_safe(hex) && self.lamps.iter().all(|l| l.pos != hex) && self.furniture_at(hex).is_none();
                let lamp = item == Item::Lamp;
                let Some(left) = self.settlers[i].carried(item).checked_sub(1) else { return Failed };
                if !free || !(asked || lamp) || (lamp && !self.lamp_to_place(&self.settlers[i])) {
                    return Failed;
                }
                if !labour(work, STAKE_TICKS) {
                    return Going;
                }
                let fuel = if lamp { self.fill_lamp() } else { self.kindle(i, Cut::Stick, 1, f32::MAX).1 };
                self.settlers[i].carry = (left > 0).then_some((item, left));
                self.sites.retain(|&h| h != hex);
                self.fulfil(i, hex);
                self.lamps.push(Lamp { pos: hex, fuel, oil: lamp, fire: false });
                let name = self.settlers[i].name;
                self.log(format!("{name}: {}", if lamp { "лампа горит" } else { "факел воткнут в землю" }));
                Done
            }
        }
    }

    /// Горит ли огонь там, где куют и обжигают.
    fn forge_lit(&self) -> bool {
        self.furnace().map_or_else(|| self.hot(), |k| k.lit())
    }

    /// Тот, с кем говорят, если он здесь и в состоянии слушать.
    fn listener(&self, i: usize, id: u32) -> Option<usize> {
        let j = self.settlers.iter().position(|o| o.id == id)?;
        let o = &self.settlers[j];
        let able = !o.asleep() && o.spell.is_none() && o.outburst.is_none() && self.is_safe(o.pos);
        (able && o.pos.distance(self.settlers[i].pos) <= 2).then_some(j)
    }

    /// Реплика в начале, ответ в середине.
    pub(crate) fn converse(
        &mut self,
        i: usize,
        j: usize,
        work: u32,
        ticks: u32,
        line: &'static str,
        reply: &'static str,
    ) {
        let (now, half) = (self.tick, ticks as u64 / 2);
        let me = self.settlers[i].id;
        if work == 0 {
            self.settlers[i].speech = Some((line, now + half));
            self.settlers[j].listening = Some((me, now + ticks as u64 + 2));
        }
        if work == ticks / 2 {
            self.settlers[j].speech = Some((reply, now + half + 8));
        }
    }

    /// Веселье слышно всем, и кого-то злит, если не ко времени. О спящих см. `toss`.
    fn make_merry(&mut self, i: usize, loud: bool) {
        if self.fire().fuel < 12.0 && self.firewood() > 0.0 {
            self.deed(i, Deed::Carefree, None);
        }
        if !loud {
            return;
        }
        self.deed(i, Deed::Song, None);
    }

    fn craft(&mut self, i: usize, piece: Piece, hex: Hex, work: &mut u32) -> Progress {
        let s = &self.settlers[i];
        let (item, cost) = piece.cost(Make::Cane);
        let (me, name, left) = (s.id, s.name, s.carried(item).checked_sub(cost).filter(|_| s.has_rope));
        let (Some(left), None) = (left, self.furniture_at(hex)) else {
            return Failed;
        };
        // Место могли занять, пока мастер шёл.
        let taken = self.sites.contains(&hex)
            || self.lamps.iter().any(|l| l.pos == hex)
            || (piece == Piece::Table && self.table().is_some());
        if taken || !self.is_safe(hex) {
            return Failed;
        }
        // Стол непроходим: ждём, пока с этого места сойдут.
        if piece == Piece::Table && self.settlers.iter().any(|o| o.pos == hex) {
            return Going;
        }
        if !labour(work, CRAFT_TICKS) {
            return Going;
        }
        (self.settlers[i].carry, self.settlers[i].has_rope) = ((left > 0).then_some((item, left)), false);
        if let Some(tile) = self.tiles.get_mut(&hex) {
            (tile.growth, tile.crop, tile.logs) = (0, None, 0);
        }
        let owner = (piece != Piece::Table).then_some(me);
        self.furniture.push(Furniture {
            pos: hex,
            piece,
            owner,
            done: true,
            make: Make::Cane,
            state: 1.0,
            paint: None,
        });
        self.settlers[i].feel(("дело рук своих", 8.0), self.tick + FEELING_TICKS);
        let what = if piece == Piece::Table {
            "общий стол готов"
        } else {
            "своё место за столом"
        };
        self.log(format!("{name}: {what}"));
        if piece == Piece::Table {
            self.deed(i, Deed::Table, None);
        }
        Done
    }

    fn stuff(&mut self, i: usize, hex: Hex, work: &mut u32) -> Progress {
        let s = &self.settlers[i];
        let (me, name, left) = (s.id, s.name, s.carried(Item::Fiber).checked_sub(BED_FIBER));
        let old = self.furniture.iter().position(|f| f.pos == hex);
        let worn = old.is_some_and(|k| !self.furniture[k].done);
        let free = old.is_none() && !self.built_on(hex) && self.is_safe(hex);
        let (Some(left), true) = (left, worn || free) else {
            return Failed;
        };
        if !labour(work, STUFF_TICKS) {
            return Going;
        }
        self.settlers[i].carry = (left > 0).then_some((Item::Fiber, left));
        let bed = |owner| Furniture {
            pos: hex,
            piece: Piece::Bed,
            owner,
            done: true,
            make: Make::Grass,
            state: 1.0,
            paint: None,
        };
        if let Some(k) = old {
            self.furniture[k] = bed(self.furniture[k].owner);
            return Done;
        }
        if let Some(tile) = self.tiles.get_mut(&hex) {
            (tile.growth, tile.crop, tile.logs) = (0, None, 0);
        }
        self.furniture.push(bed(Some(me)));
        self.settlers[i].feel(("дело рук своих", 5.0), self.tick + FEELING_TICKS);
        self.log(format!("{name}: лежанка из травы"));
        Done
    }

    /// Занятое место за столом замечают, и это задевает.
    fn mind_the_seat(&mut self, i: usize) {
        let me = self.settlers[i].id;
        if !self.sitting(&self.settlers[i]) {
            return;
        }
        if let Some(thief) = self.seat_thief(me) {
            let now = self.tick;
            if let Some(j) = self.settlers.iter().position(|o| o.id == thief) {
                self.deed(j, Deed::Seat, Some(me));
            }
            let s = &mut self.settlers[i];
            s.speech = Some(("Это моё место!", now + 25));
            s.feel(("занятое место", -4.0), now + FEELING_TICKS);
        }
    }

    /// Разговор: собеседник слушает, отвечает, и от него зависит исход.
    fn talk(&mut self, i: usize, talk: u8, id: u32, work: &mut u32) -> Progress {
        let talk = &TALKS[talk as usize];
        let Some(j) = self.settlers.iter().position(|o| o.id == id) else {
            return Failed;
        };
        let (a, b) = (&self.settlers[i], &self.settlers[j]);
        if a.pos.distance(b.pos) > 2 || b.asleep() || b.spell.is_some() || !self.is_safe(b.pos) {
            return Failed;
        }
        let (me, now) = (a.id, self.tick);
        let bond = self.bond(me, id);
        // Исход решён в начале разговора, но виден только по ответу.
        let start = (now - *work as u64) as i64;
        let luck = noise::hash01(self.seed ^ 59, me as i64, start, id as i64);
        let kind = if a.is(Trait::Kind) || b.is(Trait::Cheerful) { 0.1 } else { 0.0 };
        let sour = if b.is(Trait::Grumpy) { 0.12 } else { 0.0 };
        let good = luck
            < self.odds(crate::odds::Chance::TalkGoes)
                + bond / 400.0
                + 0.15 * self.kinship(a, b)
                + (b.mood() - 55.0) / 250.0
                + kind
                - sour;

        // Рассказать можно только то, что знаешь, а спросить — только у того, кто знает.
        let lesson = match talk.lore {
            Some(Lore::Tell) => self.news_for(a, b).map(|belief| (i, j, belief)),
            Some(Lore::Ask) => self.answer_for(a, b).map(|belief| (j, i, belief)),
            None => None,
        };
        let good = if talk.lore == Some(Lore::Ask) { lesson.is_some() } else { good };

        // Ни один из них этого не ел: вслух прозвучит догадка.
        let hunch = lesson.is_some_and(|(from, _, b)| self.settlers[from].belief(b.food).is_none())
            && (talk.lore == Some(Lore::Ask) || self.truth_for(a, b).is_none());
        let line =
            if hunch && talk.lore == Some(Lore::Tell) { "Есть у меня догадка…" } else { talk.line };
        let reply = if hunch && talk.lore == Some(Lore::Ask) {
            "Точно не знаю, но похоже…"
        } else {
            talk.reply
        };

        if *work == 0 {
            self.make_merry(i, talk.loud);
            self.settlers[i].speech = Some((line, now + talk.ticks as u64 / 2));
            self.settlers[j].listening = Some((me, now + talk.ticks as u64 + 2));
        }
        if *work == talk.ticks / 2 {
            // Кто дал слово не отворачиваться, тот отказывает по-людски, и обижаться не на что.
            let polite = !talk.teasing && self.settlers[j].abides(Deed::Brushoff);
            let reply = match good {
                true => reply,
                false if polite => "Давай потом, ладно?",
                false => talk.reply_bad,
            };
            self.settlers[j].speech = Some((reply, now + talk.ticks as u64 / 2 + 8));
        }
        if !labour(work, talk.ticks) {
            return Going;
        }
        // Непохожие могут мило поболтать, но близкими от этого не становятся.
        let gain = if good {
            let ceiling = 45.0 + 55.0 * self.kinship(&self.settlers[i], &self.settlers[j]);
            talk.gain * ((ceiling - self.bond(me, id)) / 60.0).clamp(0.0, 1.0)
        } else {
            talk.loss
        };
        self.change_bond(me, id, gain);
        if !good
            && !talk.teasing
            && talk.lore != Some(Lore::Ask)
            && self.settlers[j].cares(Value::Quiet) > 0.8
            && !self.settlers[j].abides(Deed::Brushoff)
        {
            self.deed(j, Deed::Brushoff, Some(me));
        }
        // Сперва главное, потом еда, а о дровах — когда больше нечего рассказать.
        let truth = self.truth_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        let ember = self.ember_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        let trifle = self.trifle_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        let cure = self.cure_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        let assay = self.assay_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        let knack = self.knack_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        let artisan = self.artisan_for(&self.settlers[i], &self.settlers[j]).filter(|_| talk.lore == Some(Lore::Tell));
        if let Some(truth) = truth.filter(|_| good) {
            self.teach_truth(i, j, truth);
        } else if let Some((from, to, belief)) = lesson.filter(|_| good) {
            self.teach(from, to, belief);
        } else if let Some(ember) = ember.filter(|_| good) {
            self.teach_wood(i, j, ember);
        } else if let Some(assay) = assay.filter(|_| good) {
            self.teach_ore(i, j, assay);
        } else if let Some(cure) = cure.filter(|_| good) {
            self.teach_cure(i, j, cure);
        } else if let Some(truth) = trifle.filter(|_| good) {
            self.teach_truth(i, j, truth);
        } else if let Some(aspect) = knack.filter(|_| good) {
            self.teach_knack(i, j, aspect);
        } else if let Some(trust) = artisan.filter(|_| good) {
            self.recommend(j, trust);
        }
        if talk.teasing && !good {
            self.deed(i, Deed::Tease, Some(id));
        }
        if good {
            self.tell_of_spirit(i, j);
        }
        if good && talk.verb == "сплетничать" {
            self.tell_tales(i, j);
        }
        let feeling = if good { talk.good } else { talk.bad };
        for k in [i, j] {
            let s = &mut self.settlers[k];
            s.feel(feeling, now + FEELING_TICKS);
            s.loneliness = (s.loneliness - 45.0).max(0.0);
            s.boredom = (s.boredom - 12.0).max(0.0);
        }
        self.stats.talks += 1;
        let (a, b) = (self.settlers[i].name, self.settlers[j].name);
        if (lesson.is_none()
            && cure.is_none()
            && ember.is_none()
            && assay.is_none()
            && trifle.is_none()
            && knack.is_none())
            || !good
        {
            self.log(format!("{a} и {b}: {}", talk.event));
        }
        Done
    }

    fn put(&mut self, i: usize, item: Item, n: u32, into: Into) -> Progress {
        let have = self.settlers[i].carried(item);
        // Часть ноши могли съесть по дороге; в запас годится и остаток.
        let mut n = if into == Into::Stock { n.min(have) } else { n };
        if have < n {
            return Failed;
        }
        if let Item::Cube(matter) = item {
            let useful = into == Into::Stock && item == CLAY && n >= POT_CLAY;
            if useful && self.settlers[i].goal == Goal::Return {
                self.deed(i, Deed::Haul, None);
            }
            return if self.put_cubes(i, matter, n, into) { Done } else { Failed };
        }
        match into {
            // Незачем хранить сырую: выливают.
            Into::Stock if item == Item::Water => {}
            Into::Stock => {
                // То, что ни сырым, ни варёным есть нельзя, в запас не кладут.
                let trash = item.food().is_some_and(|f| self.worth_carrying(&self.settlers[i], f.kind) <= 0.0);
                if let Item::Wood(cut) = item {
                    let logs = self.spend_logs(i, n, false);
                    self.pile_up(cut, logs);
                } else if !trash {
                    *self.stock_mut(item) += n;
                }
                let useful = match item {
                    Item::Wood(Cut::Log) => true,
                    Item::Wood(_) | Item::Pelt | Item::Cane => n >= 4,
                    Item::Fruit(f) => !trash && (n >= 4 || f.size == Size::Big),
                    _ => false,
                };
                if self.settlers[i].goal == Goal::Return && useful {
                    self.deed(i, Deed::Haul, None);
                }
            }
            Into::Hearth => return Failed,
            Into::Kiln(hex) if item == Item::Char => {
                if !self.feed_char(hex, n) {
                    return Failed;
                }
            }
            Into::Mound(hex) => {
                let Item::Wood(cut) = item else { return Failed };
                if !self.stack_mound(i, cut, n, hex) {
                    return Failed;
                }
            }
            Into::Kiln(hex) => {
                let Item::Wood(cut) = item else { return Failed };
                if self.furnace().is_none_or(|k| k.pos != hex) {
                    return Failed;
                }
                let (used, fire) = self.kindle(i, cut, n, f32::MAX);
                n = used;
                if let Some(kiln) = &mut self.yard.kiln {
                    kiln.feed(fire);
                }
            }
            Into::Rack => {
                let Item::Fruit(f) = item else { return Failed };
                if !self.hang(i, f, n) {
                    return Failed;
                }
            }
            Into::Tub => {
                if !self.immerse(i, item, n) {
                    return Failed;
                }
            }
            Into::Line => {
                let Item::Herb(h) = item else { return Failed };
                if !self.hang_herb(i, h, n) {
                    return Failed;
                }
            }
            Into::Pit(hex) => {
                if self.pit().is_none_or(|p| p.pos != hex) {
                    return Failed;
                }
                *self.stock_mut(item) += n;
                self.keep(item, n);
                self.stats.stowed += n;
            }
            Into::Lid => {
                if item != crate::larder::BARK || self.crock().is_none() || self.lidded() {
                    return Failed;
                }
                self.spend_logs(i, n, false);
                self.yard.lidded = true;
                self.stats.lids += 1;
                self.log(format!("{}: горшок накрыт корой", self.settlers[i].name));
            }
            Into::Vat => {
                let Item::Fruit(f) = item else { return Failed };
                if !self.set_vat(i, f, n) {
                    return Failed;
                }
            }
            Into::Soil(hex) => {
                if !self.heap_up(i, hex, item, n) {
                    return Failed;
                }
            }
            Into::Pot if self.crock().is_none() => return Failed,
            Into::Pot => match (self.yard.pot, item) {
                // Вода, если она там есть, идёт в похлёбку.
                (None, Item::Fruit(f)) => (self.yard.pot, self.yard.water) = (Some(f.kind), false),
                (None, Item::Water) => self.yard.water = true,
                _ => return Failed,
            },
            Into::Lamp(hex) => {
                let Some(k) = self.lamps.iter().position(|l| l.pos == hex) else {
                    return Failed;
                };
                // Лампа горит маслом, а факел в земле не кормят: его проще сменить.
                if !self.lamps[k].fire && (item != Item::Oil || !self.lamps[k].oil) {
                    return Failed;
                }
                let fire = match (item, Fuel::of(item)) {
                    (Item::Oil, _) if !self.lamps[k].fire => OIL_FIRE * n as f32,
                    (Item::Fruit(f), _)
                        if matches!(f.state, State::Fresh | State::Wilted)
                            && self.savour(crate::Food::raw(f.kind)).oily =>
                    {
                        self.flare(i);
                        0.6 * n as f32
                    }
                    (Item::Wood(cut), _) => {
                        self.stoke_with_grease(i);
                        // Сколько поленьев понадобится, заранее не угадать: подбрасывают по одному.
                        let (used, fire) = self.kindle(i, cut, n, self.lamps[k].capacity() - self.lamps[k].fuel);
                        n = used;
                        fire
                    }
                    (_, Some(fuel)) => {
                        self.witness(i, Truth::Burns(fuel));
                        fuel.fire() * n as f32
                    }
                    (_, None) => return Failed,
                };
                let lamp = &mut self.lamps[k];
                lamp.feed(fire);
            }
        }
        self.settlers[i].carry = (have > n).then_some((item, have - n));
        Done
    }

    pub(crate) fn extract(&mut self, i: usize, hex: Hex, tool: Tool, thing: Thing) {
        self.witness(i, Truth::Yields(tool, thing));
        if !thing.yields_to(tool) {
            // Тоже ответ, хоть и с пустыми руками.
            self.settlers[i].speech = Some(("Нет, не выходит", self.tick + 30));
            return;
        }
        if matches!(thing, Thing::Clay | Thing::Turf) {
            return self.dig(i, hex);
        }
        let logs = self.tiles.get(&hex).map_or(1, |t| self.trunk_logs(t.breed));
        let s = &mut self.settlers[i];
        let Some(tile) = self.tiles.get_mut(&hex) else { return };
        match (tool, thing) {
            (Tool::Stone, Thing::Vein) => self.break_vein(i, hex),
            (Tool::Stone, Thing::Rock) => s.has_flake = true,
            (_, Thing::Rock) => s.has_stone = true,
            (Tool::Axe, Thing::Trunk) => {
                tile.surface();
                (tile.logs, tile.sticks) = (logs, 0);
            }
            _ => {
                let Some((item, amount)) = thing.gives(tool) else { return };
                let mut n = amount.min(s.room(item));
                match thing {
                    Thing::Tree => {
                        n = n.min(tile.sticks);
                        tile.sticks -= n;
                    }
                    Thing::Log if n > 0 => tile.logs -= 1,
                    Thing::Trunk => tile.bare = true,
                    _ => tile.growth = 0,
                }
                if matches!(item, Item::Wood(_)) {
                    s.logs[tile.breed.index()] += n;
                }
                if n > 0 {
                    s.carry = Some((item, s.carried(item) + n));
                }
            }
        }
        if tool == Tool::Axe {
            self.wear_axe(i);
        }
        if tool == Tool::Wedge {
            self.wear_wedge(i);
        }
    }

    /// Волокно в руках становится верёвкой.
    pub(crate) fn twist(&mut self, i: usize) -> bool {
        let Some(left) = self.settlers[i].carried(Item::Fiber).checked_sub(ROPE_FIBER) else {
            return false;
        };
        self.witness(i, Truth::Yields(Tool::Hand, Thing::Fiber));
        let s = &mut self.settlers[i];
        s.carry = (left > 0).then_some((Item::Fiber, left));
        s.has_rope = true;
        true
    }

    /// Палка, скол и верёвка становятся топором.
    pub(crate) fn bind(&mut self, i: usize) -> bool {
        let s = &mut self.settlers[i];
        if !(s.has_stick && s.has_flake && s.has_rope) {
            return false;
        }
        // Верёвка испорчена в любом случае, а палка и скол дождутся новой.
        s.has_rope = false;
        if !self.attempt(i, Craft::Binding) {
            return false;
        }
        let s = &mut self.settlers[i];
        s.draw_stick();
        s.has_flake = false;
        if s.has_axe {
            // Свой топор уже есть: этот — тому, у кого нет.
            let (me, name) = (s.id, s.name);
            if let Some(j) = self.axeless(me) {
                let until = self.tick + FEELING_TICKS;
                let o = &mut self.settlers[j];
                (o.has_axe, o.axe_wear) = (true, 0.0);
                o.realize(Truth::Axe, Source::Told(me));
                o.feel(("топор в подарок", 7.0), until);
                let (id, other) = (o.id, o.name);
                self.settlers[i].feel(("сделано для другого", 5.0), until);
                self.change_regard(id, me, (4.0, 2.0, 6.0));
                self.log(format!("{name} делает топор — новый хозяин: {other}"));
            }
            self.witness(i, Truth::Axe);
            return true;
        }
        (s.has_axe, s.axe_wear) = (true, 0.0);
        s.feel(("первый настоящий инструмент", 8.0), self.tick + FEELING_TICKS);
        self.witness(i, Truth::Axe);
        true
    }

    /// Поленья в руках становятся досками.
    pub(crate) fn hew(&mut self, i: usize) {
        self.witness(i, Truth::Yields(Tool::Adze, Thing::Billet));
        self.wear_adze(i);
        let s = &mut self.settlers[i];
        let n = s.carried(Item::Wood(Cut::Billet));
        s.carry = (n > 0).then_some((Item::Wood(Cut::Plank), n));
    }

    /// Берут столько, сколько помещается в руках; остальное ждёт на ветке.
    fn gather(&mut self, i: usize, hex: Hex, fruit: Fruit) -> Progress {
        let item = Item::Fruit(fruit);
        let friend = !self.is_safe(hex) && self.lit_by_friend(&self.settlers[i]);
        let alone = !friend && !self.is_safe(hex) && self.glows_home(&self.settlers[i], hex);
        let dropped = alone && self.settlers[i].room(item) == 0;
        let s = &mut self.settlers[i];
        // Когда рядом светят, свой факел можно бросить, а лампу повесить на пояс, и взяться обеими руками.
        if (friend || alone) && s.room(item) == 0 {
            match s.lamp {
                Some(_) => s.put_out(),
                None => s.torch = 0,
            }
        }
        let room = s.room(item);
        let Some(tile) = self.tiles.get_mut(&hex).filter(|_| room > 0) else {
            return Failed;
        };
        let Some(crop) = &mut tile.crop else { return Failed };
        let left = &mut crop.left[fruit.size as usize];
        let n = room.min(*left);
        *left -= n;
        if crop.count() == 0 {
            self.stats.reaped += (tile.sown && self.safe.contains(&hex)) as u32;
            tile.growth = 0;
            if !crop.perennial() {
                (tile.crop, tile.sown, tile.sower) = (None, false, None);
            }
        }
        s.carry = Some((item, s.carried(item) + n));
        if dropped {
            self.stats.by_foxfire += 1;
            self.log(format!("{}: огонь бросить, гнилушка доведёт, а руки нужны обе", self.settlers[i].name));
        }
        if friend && fruit.size == Size::Big {
            self.stats.together += 1;
            self.log(format!("{}: находка, которую не унести одной рукой", self.settlers[i].name));
        }
        Done
    }

    pub(crate) fn go(&mut self, i: usize, goal: Hex, reach: u32) -> Progress {
        let pos = self.settlers[i].pos;
        // Мимо занятого места проходят дальше, к свободному.
        let busy = !self.settlers[i].path.is_empty() && self.occupied(pos, self.settlers[i].id);
        // Посреди воды тоже не останавливаются.
        let crowded = reach > 0 && (busy || !self.is_dry(pos));
        if pos.distance(goal) <= reach && !crowded {
            // Пока шёл, на лавку мог сесть кто-то другой.
            let beaten = self.is_bench(goal) && reach == 0 && self.occupied(goal, self.settlers[i].id);
            return if beaten { Failed } else { Done };
        }
        if !self.steps_now(i) {
            return Going;
        }
        if self.reel_aside(i) {
            return Going;
        }
        let s = &self.settlers[i];
        let bold = s.lit()
            || s.heedless()
            || !self.is_safe(pos)
            || matches!(s.goal, Goal::Flee | Goal::Stray(_) | Goal::Haul(_) | Goal::Catch(_));
        let mut path = std::mem::take(&mut self.settlers[i].path);
        // Во тьме карта меняется на ходу, поэтому там путь ищется каждый шаг.
        if path.is_empty() || bold {
            match self.find_path(&self.settlers[i], goal, reach, bold) {
                Some(found) => path = found,
                None => return Stuck,
            }
        }
        // Каждый шаг вброд идёт за два.
        if path.last().is_some_and(|&h| self.is_ford(h)) && ((self.tick + i as u64) / STEP_TICKS).is_multiple_of(2) {
            self.settlers[i].path = path;
            return Going;
        }
        if let Some(next) = path.pop() {
            let lit = self.is_safe(next);
            // На ощупь можно и упереться: земля появляется, когда на неё ступают.
            if (bold || lit) && self.test_ground(next) {
                self.settlers[i].pos = next;
                let ford = self.is_ford(next);
                self.wade(i);
                if let Some(tile) = self.tiles.get_mut(&next).filter(|_| ford) {
                    tile.crossings += 1;
                }
                if let Some(tile) = self.tiles.get_mut(&next)
                    && tile.terrain == Terrain::Grass
                    && !tile.young
                {
                    tile.growth = tile.growth.saturating_sub(6);
                }
                self.stumble(i);
                self.notice_sprout(i);
                self.notice_hoard(i);
                self.notice_marks(i);
                self.glance_at_signs(i);
                self.brood(i);
            } else {
                path.clear();
            }
        }
        self.settlers[i].path = path;
        Going
    }

    fn wander(&mut self, i: usize) {
        let id = self.settlers[i].id as i64;
        let spot = noise::hash(self.seed ^ 19, id, (self.tick / 80) as i64, 0);
        let at = self.yard.pos;
        let goal = Hex::new(at.q + (spot % 7) as i32 - 3, at.r + (spot / 7 % 7) as i32 - 3);
        // То пройдётся, то присядет.
        if (spot / 49).is_multiple_of(2)
            && let Some(seat) = self.seat_for(&self.settlers[i])
        {
            self.go(i, seat, 0);
            return;
        }
        let open = self.furniture_at(goal).is_none()
            && !self.hallowed(goal)
            && self.is_safe(goal)
            && self.tiles.get(&goal).is_some_and(|t| t.terrain.passable());
        if open && !self.is_fire(goal) {
            // Прогулка никуда не ведёт, так что её исход не важен.
            self.go(i, goal, 0);
        }
    }
}
