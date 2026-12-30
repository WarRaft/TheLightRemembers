//! Тени: живут там, где ничего нет, и тают на свету, как люди во тьме.
//!
//! Их приманивает тьма, съедающая гексы: кто сидит у костра, тому они почти не докучают,
//! а за бегущим с факелом тянутся следом. Одни гасят факелы, другие хватают и тащат во тьму,
//! и вторым без первых делать нечего. Жизнью тень дорожит: обожглась — отступает.
//! Ударом её можно только отогнать. Погибает она от одного света.
//!
//! Тьма одна на всех, и она крепнет от того, что ей отдали: от забытых мест и поглощённых людей.
//! Чем она сильнее, тем больше теней и тем они крупнее, а со временем у них появляются повадки:
//! ходить парами, выскакивать на свет. Повадку знает вся тьма разом: одинаковые на вид тени
//! и умеют одно и то же. Учится она и на людях: где засаду раз за разом раскрывают, туда больше не ложится.

use crate::lore::Truth;
use crate::moat::Moat;
use crate::odds::{Chance, Law};
use crate::settler::{FEAR_MAX, Wear};
use crate::society::Deed;
use crate::tale::Outcome;
use crate::{Goal, Hex, Terrain, World, noise};

const STEP_TICKS: u64 = 4;
const SPAWN_TICKS: u64 = 80;
const SNUFF_TICKS: u32 = 8;
const GRAB_TICKS: u32 = 14;
const STUN_TICKS: u32 = 16;
/// Сколько меха остаётся от растаявшей.
const PELTS: u32 = 4;
/// Сколько тиков после неудачи об охоте не думают.
pub(crate) const REST: u64 = 1_200;
/// Сколько тиков тащит ношу на один гекс.
const DRAG_TICKS: u64 = 10;
/// Как часто пойманный пробует вырваться.
pub(crate) const WRESTLE_TICKS: u32 = 10;
/// Ближе этого тень без нужды не подходит.
const WARY_DISTANCE: u32 = 5;
/// А в прилив подбирается к самой кромке.
const TIDE_DISTANCE: u32 = 2;
/// Сколько дров тень высасывает из лампы за тик: сытого хватает ненадолго.
const SIP: f32 = 1.0 / 40.0;
/// Издалека ли тень чует лампу.
const THIRST_RANGE: u32 = 24;
const LOSE_INTEREST: u32 = 26;
/// Сколько тиков тень бродит рядом, если ей ничего не досталось.
const PATIENCE: u64 = 2_400;
/// Столько съеденных гексов приманивают одну тень.
const MORSELS: f32 = 130.0;
const MAX_SHADES: usize = 4;
/// Сколько теней сверх обычного может привести сильная тьма.
const EXTRA_SHADES: usize = 6;
/// Насколько светлое место у кромки по силам той, что научилась выскакивать на свет, и с какого расстояния.
const DASH_DARE: f32 = 0.6;
const DASH_REACH: u32 = 6;
/// Где держится тень, которая идёт за гасящей.
const ESCORT_DISTANCE: u32 = 3;
/// В тени дерева притаившаяся не тает, пока свет там не ярче этого.
const LURK_DARE: f32 = 0.5;
/// Как далеко она ищет дерево и как часто.
const LURK_RANGE: i32 = 10;
const LURK_TICKS: u64 = 20;
/// Докуда от места, где засаду раскрыли, деревья кажутся тьме хуже.
const LESSON_RANGE: u32 = 3;
/// Дерево, которое кажется хуже на столько шагов, не годится совсем.
const LESSON_BAN: f32 = 10.0;
/// Раскрыли снова раньше этого срока — тот же случай, а не новый урок.
const LESSON_REST: u64 = 300;
/// Урок слабее этого забыт.
const LESSON_GONE: f32 = 0.05;
/// Как часто и издалека люди сравнивают теней с теми, что видели прежде, и насколько крупнее
/// должна быть тень, чтобы это бросилось в глаза.
const SIZE_TICKS: u64 = 10;
const SIZE_SIGHT: u32 = 8;
const LOOKS_BIGGER: f32 = 0.15;
/// Насколько гуще должна стать чернота у кромки, чтобы это бросилось в глаза, и откуда кромку видно.
const LOOKS_THICKER: f32 = 0.2;
const EDGE_SIGHT: i32 = 4;
/// Столько брошенного, чтобы связать его с окрепшими тенями было проще всего.
const PLENTY_GIVEN: f32 = 40.0;
/// Брошенная лампа или посадка тьме сытнее голой земли, и заметнее людям.
const LOST_WEIGHS: f32 = 4.0;
/// Откуда и как часто люди могут заметить, что у дерева не та тень.
const SPOT_RANGE: u32 = 4;
const SPOT_TICKS: u64 = 10;
/// Откуда зовут вторую тень на обратную дорогу и докуда она стережёт.
const GUARD_RANGE: u32 = 10;
/// Насколько растаяв, тень бросает затею, и насколько — добычу, которую уже тащит.
const PRUDENCE: f32 = 0.55;
const GREED: f32 = 0.75;
/// Светлее этого места в круге костра она не сунется.
const DARE: f32 = 0.35;
pub const MELT_MAX: f32 = FEAR_MAX as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ilk {
    /// Гасит факелы, а в прилив пьёт лампы.
    Snuffer,
    /// Хватает тех, кто остался без света.
    Snatcher,
}

/// Повадки, которым тьма учится, когда крепнет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knack {
    /// Хватающая идёт за гасящей и бросается, как только факел погас.
    Pairs,
    /// Тень терпит свет недолго: выскакивает к кромке, хватает и уносит.
    Dash,
    /// Двое гасят факелы у тех, кто идёт вместе, третья хватает.
    Trios,
    /// Тень распластывается у дерева, выдаёт себя за его тень и хватает подошедшего.
    Ambush,
    /// Там, где засаду раскрывали, больше не прячется. Этому учит не сила, а люди.
    Shift,
}

/// Место, где засаду раскрыли: осветили, срубили дерево или заметили.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lesson {
    pub(crate) at: Hex,
    /// Сколько раз раскрыли, с поправкой на забытое, и когда в последний раз.
    times: f32,
    last: u64,
}

#[derive(Clone, Debug)]
pub struct Shade {
    pub id: u32,
    pub pos: Hex,
    pub ilk: Ilk,
    /// Сила, как и у людей, около 1. По ней же и рост.
    pub might: f32,
    /// Насколько растаяла, до `MELT_MAX`.
    pub melt: f32,
    /// 0..100. На сотне тень бросается.
    pub nerve: f32,
    /// Замах, в тиках: время ударить первым.
    pub windup: u32,
    /// Сколько тиков ещё оглушена.
    pub stun: u32,
    /// Сколько тиков ещё бежит прочь.
    pub scare: u32,
    /// Обожглась и отсиживается в темноте.
    pub burnt: bool,
    /// Кого тащит.
    pub grip: Option<u32>,
    /// Кто её поймал.
    pub held: Option<u32>,
    /// Фонарь, из которого пьёт свет.
    pub drinks: Option<Hex>,
    /// Кого зовёт чужим голосом и до какого тика.
    pub calls: Option<(u32, u64)>,
    /// За кем она идёт следом за гасящей, а гасящая — чей факел гасить первым.
    pub escort: Option<u32>,
    /// Дерево, в тени которого она притаилась или к которому крадётся.
    pub lurk: Option<Hex>,
    /// Выбрала это дерево потому, что на лучшем месте её раскрывали.
    pub(crate) shifted: bool,
    /// Схватила из засады: держит крепче.
    pub(crate) ambushed: bool,
    /// Кому она стережёт обратную дорогу к костру.
    pub guards: Option<u32>,
    /// Бежала ли и была ли близко к людям в прошлый тик: так замечают перемену.
    pub(crate) seen: (bool, bool),
    /// Сколько тиков подряд стоит у самой воды.
    pub(crate) bank: u32,
    /// Когда ей надоест.
    pub(crate) until: u64,
}

impl Shade {
    pub(crate) fn new(id: u32, pos: Hex) -> Self {
        let ilk = if id.is_multiple_of(2) { Ilk::Snuffer } else { Ilk::Snatcher };
        Self {
            id,
            pos,
            ilk,
            might: 1.0,
            melt: 0.0,
            nerve: 0.0,
            windup: 0,
            stun: 0,
            scare: 0,
            burnt: false,
            grip: None,
            held: None,
            drinks: None,
            calls: None,
            escort: None,
            lurk: None,
            shifted: false,
            ambushed: false,
            guards: None,
            seen: (false, false),
            bank: 0,
            until: u64::MAX,
        }
    }

    /// Лежит в тени дерева и выдаёт себя за неё.
    pub fn hidden(&self) -> bool {
        self.lurk == Some(self.pos)
    }

    fn recoil(&mut self, stun: u32, scare: u32) {
        (self.nerve, self.windup, self.grip) = (0.0, 0, None);
        (self.lurk, self.ambushed, self.guards) = (None, false, None);
        (self.stun, self.scare) = (stun, self.scare.max(scare));
    }
}

impl Lesson {
    /// Сколько от урока осталось.
    fn weight(&self, now: u64, fades: f32) -> f32 {
        self.times * 0.5_f32.powf((now - self.last) as f32 / fades)
    }
}

impl World {
    pub(crate) fn haunt(&mut self) {
        self.bait *= 1.0 - 1.0 / 3_000.0;
        self.bait = (self.bait + self.hark_bait()).min(MORSELS * (MAX_SHADES + 1) as f32);
        self.spawn_shade();
        for k in 0..self.shades.len() {
            self.stalk(k);
            self.watch_bank(k);
            self.spot_lurker(k);
        }
        self.sense_growth();
        self.sense_thickening();
        self.dissolve();
        let (people, now) = (&self.settlers, self.tick);
        self.shades.retain(|s| {
            let near = people.iter().map(|p| p.pos.distance(s.pos)).min().unwrap_or(u32::MAX);
            near <= if s.until < now && s.grip.is_none() { 10 } else { LOSE_INTEREST }
        });
    }

    /// Тьма съела эти места: на крошки сходятся тени.
    pub(crate) fn feast(&mut self, eaten: Vec<Hex>) {
        self.bait = (self.bait + eaten.len() as f32).min(MORSELS * (MAX_SHADES + 1) as f32);
        self.crumbs.extend(eaten);
        let extra = self.crumbs.len().saturating_sub(48);
        self.crumbs.drain(..extra);
    }

    /// Тень приходит туда, где тьма только что что-то съела.
    fn spawn_shade(&mut self) {
        let limit = self.shade_limit();
        if !self.tick.is_multiple_of(SPAWN_TICKS) || self.shades.len() >= limit {
            return;
        }
        let gap = |h: Hex| self.settlers.iter().map(|s| s.pos.distance(h)).min().unwrap_or(0);
        let dens: Vec<Hex> =
            self.crumbs.iter().copied().filter(|&h| self.light(h) == 0.0 && (6..=20).contains(&gap(h))).collect();
        let roll = |salt| noise::hash(self.seed ^ 31, self.tick as i64, salt, 0);
        let Some(&pos) = dens.get(roll(0) as usize % dens.len().max(1)) else {
            return;
        };
        // Сытая тьма родит крупных.
        let grown = (0.25 * self.dark / self.law(Law::Ripen)).min(0.5);
        let might = (1.0 + grown + 0.2 * noise::normal(self.seed ^ 37, self.tick as i64, 0, 0)).clamp(0.6, 1.5 + grown);
        // Гасить и хватать должен кто-то разный, поэтому приходят те, кого не хватает.
        let snuffers = self.shades.iter().filter(|s| s.ilk == Ilk::Snuffer).count();
        let ilk = match (2 * snuffers).cmp(&self.shades.len()) {
            std::cmp::Ordering::Less => Ilk::Snuffer,
            std::cmp::Ordering::Greater => Ilk::Snatcher,
            _ if roll(1).is_multiple_of(2) => Ilk::Snuffer,
            _ => Ilk::Snatcher,
        };
        let (id, until) = (self.fresh_id(), self.tick + PATIENCE);
        self.shades.push(Shade { ilk, might, until, ..Shade::new(id, pos) });
    }

    /// Сколько теней сходится на крошки: сильная тьма приводит больше и на меньшее.
    pub(crate) fn shade_limit(&self) -> usize {
        let extra = self.dark / self.law(Law::PerShade);
        let most = MAX_SHADES + (extra as usize).min(EXTRA_SHADES);
        ((self.bait / MORSELS * (1.0 + extra)) as usize).min(most)
    }

    /// Насколько тьма окрепла, на глаз: 0 — ещё голодна, 1 — переняла все повадки, каким учит сила.
    pub fn darkness(&self) -> f32 {
        let last = [Law::PairsAt, Law::DashAt, Law::TriosAt, Law::AmbushAt].map(|l| self.law(l));
        (self.dark / last.into_iter().fold(0.0, f32::max)).clamp(0.0, 1.0)
    }

    /// Знает ли уже тьма эту повадку.
    pub(crate) fn knows(&self, knack: Knack) -> bool {
        self.dark
            >= self.law(match knack {
                Knack::Shift => return !self.lessons.is_empty(),
                Knack::Pairs => Law::PairsAt,
                Knack::Dash => Law::DashAt,
                Knack::Trios => Law::TriosAt,
                Knack::Ambush => Law::AmbushAt,
            })
    }

    /// Кто-то из людей впервые видит новую повадку теней.
    fn notice_knack(&mut self, knack: Knack, at: Hex) {
        if self.noticed.contains(&knack) {
            return;
        }
        let Some(i) = self.settlers.iter().position(|s| !s.asleep() && s.pos.distance(at) <= 8) else {
            return;
        };
        self.noticed.push(knack);
        let line = match knack {
            Knack::Pairs => "Они теперь ходят парами!",
            Knack::Dash => "Она выскочила прямо на свет!",
            Knack::Trios => "Гасят у обоих разом, а третья хватает!",
            Knack::Ambush => "Она пряталась в тени дерева!",
            Knack::Shift => "Она теперь ждёт в другом месте!",
        };
        self.settlers[i].speech = Some((line, self.tick + 40));
        let name = self.settlers[i].name;
        self.log(format!("{name}: «{line}»"));
    }

    /// Как быстро тень тает в этом месте, за тик. Костёр жжёт сильнее факела.
    pub(crate) fn glare(&self, hex: Hex) -> f32 {
        match self.light(hex) {
            _ if self.cold.contains(&hex) => 0.0,
            // Земля, которую человек помнит под собой, — ещё не свет.
            l if l <= 0.06 => 0.0,
            l if self.is_safe(hex) => 2.0 + 4.0 * l,
            l => 0.4 + 2.6 * l,
        }
    }

    /// Какая тень держит этого человека.
    pub fn gripped(&self, id: u32) -> Option<&Shade> {
        self.shades.iter().find(|s| s.grip == Some(id))
    }

    /// Какую тень держит этот человек.
    pub fn captive(&self, id: u32) -> Option<&Shade> {
        self.shades.iter().find(|s| s.held == Some(id))
    }

    fn stalk(&mut self, k: usize) {
        let glare = self.scorch(k);
        let (now, dash) = (self.tick, self.knows(Knack::Dash));
        let shade = &mut self.shades[k];
        shade.drinks = None;
        shade.scare = shade.scare.saturating_sub(1);
        shade.calls = shade.calls.filter(|c| c.1 > now);
        shade.melt = if glare > 0.0 { shade.melt + glare } else { (shade.melt - 0.4).max(0.0) };
        // Выскочившая на свет за добычей терпит, как та, что уже тащит.
        let limit = if shade.grip.is_some() || (dash && shade.nerve >= 100.0) { GREED } else { PRUDENCE };
        if shade.melt > limit * MELT_MAX {
            shade.burnt = true;
            let (id, dropped) = (shade.id, shade.grip);
            shade.recoil(0, 0);
            if let Some(who) = dropped {
                self.singed(who, id);
            }
        } else if shade.melt < 0.1 * MELT_MAX {
            shade.burnt = false;
        }
        let (pos, melt) = (self.shades[k].pos, self.shades[k].melt);
        if melt > 0.25 * MELT_MAX {
            self.notice_melting(pos);
        }
        let shade = &mut self.shades[k];
        if shade.held.is_some() {
            return self.wriggle(k);
        }
        if shade.stun > 0 {
            shade.stun -= 1;
            return;
        }
        if shade.grip.is_some() {
            return self.drag(k);
        }
        if self.guard_way(k) || self.wait_in_tree(k) {
            return;
        }
        self.prowl(k);
    }

    /// Как быстро тает эта тень там, где стоит: в тени дерева притаившуюся неяркий свет не берёт.
    fn scorch(&self, k: usize) -> f32 {
        let shade = &self.shades[k];
        if shade.hidden() && self.light(shade.pos) <= LURK_DARE { 0.0 } else { self.glare(shade.pos) }
    }

    /// Годится ли дерево, чтобы в его тени притаиться.
    pub(crate) fn lurkable(&self, hex: Hex) -> bool {
        let tree = self.tiles.get(&hex).is_some_and(|t| t.terrain == Terrain::Tree && !t.young);
        tree && !self.is_fire(hex) && self.light(hex) <= LURK_DARE && !self.bars_shades(hex)
    }

    /// Засаду здесь раскрыли, и вся тьма это запомнила.
    pub(crate) fn learn_place(&mut self, at: Hex) {
        let (now, fades) = (self.tick, self.law(Law::LessonFades));
        self.lessons.retain(|l| l.weight(now, fades) > LESSON_GONE);
        match self.lessons.iter_mut().find(|l| l.at == at) {
            Some(l) if now - l.last < LESSON_REST => {}
            Some(l) => (l.times, l.last) = (l.weight(now, fades) + 1.0, now),
            None => self.lessons.push(Lesson { at, times: 1.0, last: now }),
        }
    }

    /// На сколько шагов хуже кажется тьме это дерево из-за того, что рядом её раскрывали.
    fn dread_of(&self, tree: Hex) -> f32 {
        let fades = self.law(Law::LessonFades);
        let near = self.lessons.iter().filter(|l| l.at.distance(tree) <= LESSON_RANGE);
        let felt =
            near.map(|l| l.weight(self.tick, fades) * (1.0 - l.at.distance(tree) as f32 / (LESSON_RANGE + 1) as f32));
        felt.sum::<f32>() * self.law(Law::LessonCosts)
    }

    /// Дерево поближе к костру: туда люди и ходят за палками. Но не там, где засаду раскрывали.
    /// И правда ли, что уроки увели тень с лучшего места.
    pub(crate) fn pick_tree(&self, k: usize) -> Option<(Hex, bool)> {
        let pos = self.shades[k].pos;
        let taken = |h: Hex| self.shades.iter().any(|x| x.lurk == Some(h));
        let trees: Vec<Hex> = (-LURK_RANGE..=LURK_RANGE)
            .flat_map(|q| (-LURK_RANGE..=LURK_RANGE).map(move |r| Hex::new(pos.q + q, pos.r + r)))
            .filter(|&h| h.distance(pos) <= LURK_RANGE as u32 && self.lurkable(h) && !taken(h))
            .collect();
        let plain = trees.iter().copied().min_by_key(|&h| (self.to_fire(h), h.q, h.r))?;
        let judged = trees.into_iter().map(|h| (h, self.dread_of(h))).filter(|&(_, dread)| dread < LESSON_BAN);
        let cost = |(h, dread): (Hex, f32)| self.to_fire(h) as f32 + dread;
        let best = judged.min_by(|&a, &b| cost(a).total_cmp(&cost(b)).then((a.0.q, a.0.r).cmp(&(b.0.q, b.0.r))));
        best.map(|(h, _)| (h, h != plain))
    }

    /// Крадётся к своему дереву или ждёт под ним, не шелохнувшись. Подошедшего вплотную без огня хватает сразу.
    fn wait_in_tree(&mut self, k: usize) -> bool {
        let Shade { lurk, pos, burnt, scare, until, .. } = self.shades[k];
        let Some(tree) = lurk else {
            return false;
        };
        if burnt || scare > 0 || until < self.tick || self.is_high() || !self.lurkable(tree) {
            self.shades[k].lurk = None;
            // Не сама ушла и не прилив согнал: осветили или срубили дерево.
            if pos == tree && scare == 0 && !self.is_high() && !self.lurkable(tree) {
                self.learn_place(tree);
            }
            return false;
        }
        if pos != tree {
            if (self.tick + k as u64).is_multiple_of(STEP_TICKS) {
                self.creep(k, tree, 0, false);
            }
            return true;
        }
        let near = |s: &crate::Settler| s.pos.distance(tree) <= 1 && s.torch == 0 && !self.bars_shades(s.pos);
        let prey = (0..self.settlers.len())
            .filter(|&i| near(&self.settlers[i]) && self.gripped(self.settlers[i].id).is_none())
            .min_by_key(|&i| self.settlers[i].id);
        if let Some(i) = prey {
            let (known, shifted) = (self.noticed.contains(&Knack::Ambush), self.shades[k].shifted);
            self.shades[k].ambushed = true;
            self.pounce(k, i);
            self.shades[k].lurk = None;
            if self.shades[k].grip.is_some() {
                // Сработало — значит, место хорошее.
                self.lessons.retain(|l| l.at.distance(tree) > LESSON_RANGE);
                if known && shifted {
                    self.notice_knack(Knack::Shift, tree);
                }
            }
        }
        true
    }

    /// Засада сработала: ближайшая свободная тень встаёт на обратную дорогу, лучше хватающая.
    fn call_a_warden(&mut self, k: usize, i: usize) {
        let (victim, at) = (self.settlers[i].id, self.settlers[i].pos);
        let free = |x: &Shade| x.grip.is_none() && x.held.is_none() && !x.burnt && x.scare == 0 && x.guards.is_none();
        let warden = (0..self.shades.len())
            .filter(|&j| j != k && free(&self.shades[j]) && self.shades[j].pos.distance(at) <= GUARD_RANGE)
            .min_by_key(|&j| (self.shades[j].ilk != Ilk::Snatcher, self.shades[j].pos.distance(at), self.shades[j].id));
        if let Some(j) = warden {
            (self.shades[j].guards, self.shades[j].lurk) = (Some(victim), None);
        }
    }

    /// Стережёт обратную дорогу: держится между схваченным и костром. Вырвавшегося хватающая хватает снова,
    /// а гасящая задувает огонь тому, кто бежит на выручку.
    fn guard_way(&mut self, k: usize) -> bool {
        let Shade { guards, pos, burnt, scare, ilk, .. } = self.shades[k];
        let Some(id) = guards else {
            return false;
        };
        let victim = self.settlers.iter().position(|s| s.id == id).filter(|_| !burnt && scare == 0);
        let Some(i) = victim.filter(|&i| {
            let at = self.settlers[i].pos;
            at.distance(pos) <= GUARD_RANGE && !(self.is_safe(at) && self.light(at) > DARE)
        }) else {
            self.shades[k].guards = None;
            return false;
        };
        let at = self.settlers[i].pos;
        if ilk == Ilk::Snuffer
            && let Some(j) = self.settlers.iter().position(|o| o.id != id && o.torch > 0 && o.pos.distance(pos) <= 1)
        {
            self.snuff(k, j);
            return true;
        }
        let loose = self.gripped(id).is_none() && self.settlers[i].torch == 0 && !self.bars_shades(at);
        if ilk == Ilk::Snatcher && loose && at.distance(pos) <= 1 {
            self.shades[k].ambushed = true;
            self.pounce(k, i);
            self.shades[k].guards = None;
            if self.shades[k].grip == Some(id) {
                let s = &mut self.settlers[i];
                s.speech = Some(("Не пускает назад!", self.tick + 30));
                let name = s.name;
                self.log(format!("{name}: тень не пускает назад"));
            }
            return true;
        }
        let way = at
            .neighbors()
            .into_iter()
            .filter(|&h| !self.is_fire(h) && !self.rocky(h) && !self.bars_shades(h))
            .min_by_key(|&h| (self.to_fire(h), h.q, h.r));
        if let Some(way) = way
            && pos != way
            && (self.tick + k as u64).is_multiple_of(STEP_TICKS)
        {
            self.creep(k, way, 0, false);
        }
        true
    }

    /// Стоящий рядом может заметить, что у дерева не та тень: огней много, а она одна и не дрожит.
    /// Знающий примету замечает вчетверо вернее, а незнающий, насмотревшись, догадывается сам.
    fn spot_lurker(&mut self, k: usize) {
        if !self.shades[k].hidden() || !(self.tick + k as u64).is_multiple_of(SPOT_TICKS) {
            return;
        }
        let tree = self.shades[k].pos;
        let gloom = self.gloom();
        let lamps = self.lamps.iter().filter(|l| l.radius(gloom).is_some_and(|r| r >= l.pos.distance(tree))).count();
        let torches = self.settlers.iter().filter(|s| s.torch > 0 && s.glow() >= s.pos.distance(tree)).count();
        let odds = self.odds(Chance::SpotLurk) * (lamps + torches).max(1) as f32;
        let id = self.shades[k].id;
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            // Кого насторожил зверёк, тот вглядывается дальше и пристальнее.
            let (range, odds) = if self.forewarned(s) { (SPOT_RANGE + 2, 3.0 * odds) } else { (SPOT_RANGE, odds) };
            if s.asleep() || s.pos.distance(tree) > range {
                continue;
            }
            let seen = if s.holds(Truth::Lurker) {
                self.fate(s.id, 6 + id as i64) < (4.0 * odds).min(1.0)
            } else if self.dawns(i, crate::odds::Glimpse::Truth(Truth::Lurker), odds) {
                self.discover(i, Truth::Lurker, "догадка");
                true
            } else {
                false
            };
            if seen {
                self.shades[k].recoil(0, 120);
                self.learn_place(tree);
                let s = &mut self.settlers[i];
                s.speech = Some(("У дерева не та тень — там она!", self.tick + 40));
                let name = s.name;
                self.log(format!("{name} замечает тень в засаде"));
                return;
            }
        }
    }

    /// Человек видит тень крупнее прежних или больше теней разом и вспоминает, сколько земли
    /// с тех пор отдали тьме. Чем больше брошено, тем скорее одно свяжется с другим.
    pub(crate) fn sense_growth(&mut self) {
        if !self.tick.is_multiple_of(SIZE_TICKS) {
            return;
        }
        let given = self.stats.eaten_hexes as f32 + LOST_WEIGHS * self.stats.lost as f32;
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            if s.asleep() {
                continue;
            }
            let near = self.shades.iter().filter(|x| x.held.is_none() && !x.hidden());
            let near = near.filter(|x| x.pos.distance(s.pos) <= SIZE_SIGHT);
            let (might, count) = near.fold((0.0_f32, 0), |(m, c), x| (m.max(x.might), c + 1));
            if count == 0 {
                continue;
            }
            let taken = self.stats.swallowed;
            let Some((peak, most, then, were)) = s.dark_seen else {
                self.settlers[i].dark_seen = Some((might, count, given, taken));
                continue;
            };
            if might <= peak + LOOKS_BIGGER && count <= most {
                continue;
            }
            // Потерю человека помнят, пока не поймут, к чему она была; брошенную землю — нет.
            self.settlers[i].dark_seen = Some((peak.max(might), most.max(count), given, were));
            self.link_growth(i, given - then, taken - were);
        }
    }

    /// Чернота у кромки гуще, чем человек её помнит. Он говорит об этом вслух и вспоминает, что с тех пор
    /// отдали тьме: догадаться можно и не видя теней.
    pub(crate) fn sense_thickening(&mut self) {
        if !self.tick.is_multiple_of(SIZE_TICKS) {
            return;
        }
        let (thick, taken) = (self.darkness(), self.stats.swallowed);
        let given = self.stats.eaten_hexes as f32 + LOST_WEIGHS * self.stats.lost as f32;
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            if s.asleep() {
                continue;
            }
            let Some((was, then, were)) = s.edge_seen else {
                if self.sees_edge(s.pos) {
                    self.settlers[i].edge_seen = Some((thick, given, taken));
                }
                continue;
            };
            if thick < was + LOOKS_THICKER || !self.sees_edge(s.pos) {
                continue;
            }
            self.settlers[i].edge_seen = Some((thick, given, were));
            // Вслух об этом говорит первый, кто заметил: остальные видят то же самое.
            if thick >= self.remarked + LOOKS_THICKER {
                self.remarked = thick;
                let s = &mut self.settlers[i];
                s.speech = Some(("Чернота стала гуще", self.tick + 40));
                let name = s.name;
                self.log(format!("{name}: чернота у кромки стала гуще"));
            }
            self.link_growth(i, given - then, taken - were);
        }
    }

    /// Видна ли отсюда кромка света.
    fn sees_edge(&self, pos: Hex) -> bool {
        let r = EDGE_SIGHT;
        let around = (-r..=r).flat_map(|q| (-r..=r).map(move |k| Hex::new(pos.q + q, pos.r + k)));
        let lit = |h: &Hex| self.tiles.get(h).is_some_and(|t| t.dark_since.is_none());
        around.filter(|h| h.distance(pos) <= r as u32).any(|h| !lit(&h))
    }

    /// Тьма на глазах окрепла, а с тех пор ей отдали столько земли и людей: одно связывают с другим.
    fn link_growth(&mut self, i: usize, fed: f32, lost: u32) {
        if fed > 0.0 && !self.settlers[i].holds(Truth::DarkFeeds) {
            let odds = self.odds(Chance::SenseFeeds) * (fed / PLENTY_GIVEN).min(1.0);
            if self.dawns(i, crate::odds::Glimpse::Truth(Truth::DarkFeeds), odds) {
                self.discover(i, Truth::DarkFeeds, "догадка");
                self.settlers[i].speech = Some(("Бросили землю — вот тьма и окрепла", self.tick + 40));
            }
        }
        // Её и связывают с окрепшими тенями куда охотнее.
        if lost > 0 && !self.settlers[i].holds(Truth::TakenFeeds) {
            let odds = self.odds(Chance::SenseTaken) * lost as f32;
            if self.dawns(i, crate::odds::Glimpse::Truth(Truth::TakenFeeds), odds) {
                self.discover(i, Truth::TakenFeeds, "догадка");
                self.settlers[i].speech = Some(("Тьма забрала нашего — и окрепла", self.tick + 40));
            }
        }
    }

    fn prowl(&mut self, k: usize) {
        let pos = self.shades[k].pos;
        let Some((prey, gain)) = (0..self.settlers.len())
            .map(|i| (i, self.craving(k, i)))
            .min_by_key(|&(i, gain)| (gain <= 0.0, self.settlers[i].pos.distance(pos), self.settlers[i].id))
        else {
            return;
        };
        // Гасящая из тройки сперва гасит тот факел, что ей достался.
        let focus = (self.shades[k].ilk == Ilk::Snuffer)
            .then_some(self.shades[k].escort)
            .flatten()
            .and_then(|id| self.settlers.iter().position(|s| s.id == id))
            .filter(|&p| self.craving(k, p) > 0.0);
        let (prey, gain) = focus.map_or((prey, gain), |p| (p, self.craving(k, p)));
        let escort = (gain <= 0.0).then(|| self.escorted(k)).flatten();
        self.shades[k].escort = focus.or(escort).map(|p| self.settlers[p].id);
        // Хватающей некого схватить и не за кем идти — прячется в тени дерева у кромки.
        let idle = gain <= 0.0 && escort.is_none() && self.shades[k].ilk == Ilk::Snatcher;
        let free = !self.shades[k].burnt && self.shades[k].scare == 0 && self.shades[k].until >= self.tick;
        if idle
            && free
            && !self.is_high()
            && self.knows(Knack::Ambush)
            && (self.tick + k as u64).is_multiple_of(LURK_TICKS)
            && let Some((tree, shifted)) = self.pick_tree(k)
        {
            (self.shades[k].lurk, self.shades[k].shifted) = (Some(tree), shifted);
            return;
        }
        let goal = self.settlers[escort.unwrap_or(prey)].pos;
        let quick = self.knows(Knack::Dash) && self.glare(pos) > 0.0;
        let (heard, loudest) = self.shade_hears(pos);
        self.spook(k, heard);
        let away = self.shades[k].burnt || self.shades[k].scare > 0 || self.shades[k].until < self.tick;
        let gain = if away { -1.0 } else { gain };
        let gain = if gain > 0.0 && self.is_high() { gain * 1.8 } else { gain };
        let gain = self.hark_gain(gain, heard);
        self.watch_shade(k);
        let shade = &mut self.shades[k];
        if gain < 0.0 || goal.distance(pos) < 10 {
            shade.nerve = (shade.nerve + gain).clamp(0.0, 100.0);
        }
        let attacking = shade.nerve >= 100.0;
        if attacking && pos.distance(goal) <= 1 {
            shade.windup += 1;
            match shade.ilk {
                Ilk::Snuffer if shade.windup >= SNUFF_TICKS => self.snuff(k, prey),
                Ilk::Snatcher if shade.windup >= if quick { GRAB_TICKS / 2 } else { GRAB_TICKS } => {
                    self.pounce(k, prey)
                }
                _ => {}
            }
            return;
        }
        shade.windup = 0;
        let lamp = self.lamp_to_drink(k);
        if let Some(lamp) = lamp {
            self.sip(k, lamp);
        }
        if (self.tick + k as u64).is_multiple_of(STEP_TICKS) {
            let wanted = match (attacking, self.is_high()) {
                (true, _) => 0,
                _ if escort.is_some() => ESCORT_DISTANCE,
                (false, true) => TIDE_DISTANCE,
                (false, false) => WARY_DISTANCE,
            } + if attacking { 0 } else { self.hark_berth(heard) };
            let pull = self.hark_pull(heard, loudest).filter(|_| gain <= 0.0);
            // Живая добыча во тьме дороже света.
            match lamp.filter(|_| gain <= 0.0) {
                Some((at, radius)) => self.creep(k, at, radius + 1, away),
                None => self.creep(k, pull.unwrap_or(goal), if pull.is_some() { 1 } else { wanted }, away),
            }
        }
        self.stare(k);
    }

    /// Насколько этой тени хочется броситься на этого человека; меньше нуля — не хочется.
    pub(crate) fn craving(&self, k: usize, i: usize) -> f32 {
        let (shade, s) = (&self.shades[k], &self.settlers[i]);
        // Через воду, которая её держит, тень и не дотянется.
        if self.gripped(s.id).is_some() || self.bars_shades(s.pos) {
            return -1.0;
        }
        let safe = self.is_safe(s.pos);
        let (dare, reach) = if self.knows(Knack::Dash) { (DASH_DARE, DASH_REACH) } else { (DARE, 4) };
        match shade.ilk {
            Ilk::Snuffer if !safe && s.torch > 0 => 0.45,
            Ilk::Snatcher if !safe && s.torch == 0 && !self.lit_by_friend(s) => 2.0,
            // С самой кромки утащат только того, кто там один.
            Ilk::Snatcher if safe && self.light(s.pos) <= dare && s.pos.distance(shade.pos) <= reach => {
                let alone = !self.settlers.iter().any(|o| o.id != s.id && o.pos.distance(s.pos) <= 4);
                if alone { 0.5 } else { -1.0 }
            }
            _ => -1.0,
        }
    }

    /// За кем идти хватающей, которой самой пока некого схватить: за добычей ближайшей гасящей.
    fn escorted(&self, k: usize) -> Option<usize> {
        let me = &self.shades[k];
        if me.ilk != Ilk::Snatcher || !self.knows(Knack::Pairs) {
            return None;
        }
        let stalking = |j: usize| {
            let x = &self.shades[j];
            let hunts = x.ilk == Ilk::Snuffer && x.nerve > 0.0 && x.held.is_none() && x.pos.distance(me.pos) <= 12;
            hunts.then(|| (0..self.settlers.len()).find(|&i| self.craving(j, i) > 0.0)).flatten()
        };
        (0..self.shades.len())
            .filter_map(|j| Some((j, stalking(j)?)))
            .min_by_key(|&(j, _)| (self.shades[j].pos.distance(me.pos), self.shades[j].id))
            .map(|(_, i)| i)
    }

    fn fate(&self, id: u32, salt: i64) -> f32 {
        noise::hash01(self.seed ^ 331, self.tick as i64, id as i64, salt)
    }

    fn snuff(&mut self, k: usize, i: usize) {
        let focused = self.shades[k].escort == Some(self.settlers[i].id);
        let odds = self.odds(crate::odds::Chance::Snuff) * self.shades[k].might / self.settlers[i].might()
            * self.frailty(&self.settlers[i]);
        // Тлеет дольше, чем живут во тьме.
        let until = self.tick + 1_000;
        if self.fate(self.shades[k].id, 0) >= odds {
            self.shades[k].recoil(STUN_TICKS / 2, 40);
            self.settlers[i].speech = Some(("Прочь от огня!", self.tick + 20));
            return;
        }
        self.shades[k].recoil(0, 60);
        let s = &mut self.settlers[i];
        // Палка прогорает и тлея, а масло в лампе цело.
        let lamp = s.lamp.is_some();
        s.torch = if lamp { s.torch } else { s.torch * 4 / 5 };
        s.smoulder = Some((s.torch, until));
        s.put_out();
        s.speech = Some((if lamp { "Лампа!" } else { "Факел!" }, self.tick + 20));
        s.feel(("погасший факел", -8.0), until);
        let line = format!("{}: тень погасила {}", s.name, if lamp { "лампу" } else { "факел" });
        self.stats.doused += 1;
        self.log(line);
        if lamp {
            self.discover(i, Truth::LampFrail, "открытие");
        }
        self.rethink(i);
        // Хватающая, что шла следом, бросается сразу, пока факел не раздули.
        let (victim, at) = (self.settlers[i].id, self.settlers[i].pos);
        let mut paired = false;
        for x in self.shades.iter_mut().filter(|x| x.escort == Some(victim) && x.grip.is_none() && x.held.is_none()) {
            (x.nerve, x.scare) = (100.0, 0);
            paired = true;
        }
        if paired {
            self.notice_knack(Knack::Pairs, at);
        }
        if focused {
            self.notice_knack(Knack::Trios, at);
        }
        self.call_a_third(k, i);
    }

    /// Погасили одному, а светит ещё друг: тройка зовёт другую гасящую на его факел.
    fn call_a_third(&mut self, k: usize, i: usize) {
        if !self.knows(Knack::Trios) {
            return;
        }
        let (victim, at) = (self.settlers[i].id, self.settlers[i].pos);
        let Some(friend) = self.settlers.iter().find(|o| o.id != victim && o.torch > 0 && o.pos.distance(at) <= 3)
        else {
            return;
        };
        let (friend, there) = (friend.id, friend.pos);
        let other = (0..self.shades.len())
            .filter(|&j| j != k && self.shades[j].ilk == Ilk::Snuffer && self.shades[j].grip.is_none())
            .filter(|&j| self.shades[j].held.is_none() && self.shades[j].pos.distance(there) <= 12)
            .min_by_key(|&j| (self.shades[j].pos.distance(there), self.shades[j].id));
        if let Some(j) = other {
            (self.shades[j].escort, self.shades[j].nerve, self.shades[j].scare) = (Some(friend), 100.0, 0);
        }
    }

    fn pounce(&mut self, k: usize, i: usize) {
        self.blindsided(k, i);
        let s = &self.settlers[i];
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        let odds = self.odds(crate::odds::Chance::Pounce) * (1.0 - 0.5 * armor) * self.shades[k].might / s.might();
        if self.fate(self.shades[k].id, 1) >= odds {
            self.shades[k].recoil(STUN_TICKS, 40);
            self.settlers[i].speech = Some(("Не трогай!", self.tick + 20));
            return;
        }
        let torn = (self.fate(self.shades[k].id, 2) * 5.0) as usize % 5;
        let until = self.tick + 1_500;
        (self.shades[k].nerve, self.shades[k].windup) = (0.0, 0);
        self.shades[k].grip = Some(self.settlers[i].id);
        self.break_spell(i);
        self.rethink(i);
        let s = &mut self.settlers[i];
        s.health -= 6.0 * (1.0 - armor);
        s.side = None;
        s.listening = None;
        s.feel(("хватка тени", -16.0), until);
        s.speech = Some(("А-а-а!", self.tick + 15));
        if let Some(g) = s.garments.iter_mut().find(|g| g.kind == Wear::ALL[torn]) {
            g.state -= 0.2;
        }
        let line = format!("{}: тень тащит во тьму!", s.name);
        let at = s.pos;
        let bright = self.light(at) > DARE && self.is_safe(at);
        self.stats.seized += 1;
        self.log(line);
        if bright && self.knows(Knack::Dash) {
            self.notice_knack(Knack::Dash, at);
        }
        // Кто видел засаду со стороны, понимает, чем она выдала себя.
        if self.shades[k].ambushed {
            let victim = self.settlers[i].id;
            let near = |s: &crate::Settler| s.id != victim && !s.asleep() && s.pos.distance(at) <= 8;
            for s in self.settlers.iter_mut().filter(|s| near(s)) {
                s.realize(Truth::Lurker, crate::lore::Source::Seen);
            }
            self.notice_knack(Knack::Ambush, at);
            self.call_a_warden(k, i);
        }
        self.stress(i, 8.0);
        self.claw(i, self.shades[k].might);
    }

    /// Тащит добычу туда, где темнее.
    fn drag(&mut self, k: usize) {
        let id = self.shades[k].grip;
        let Some(i) = self.settlers.iter().position(|s| Some(s.id) == id) else {
            return self.shades[k].recoil(0, 0);
        };
        if self.shades[k].scare > 0 {
            return self.shades[k].recoil(0, 0);
        }
        if !self.tick.is_multiple_of(DRAG_TICKS) {
            return;
        }
        let from = self.settlers[i].pos;
        let gloom = |w: &World, h: Hex| w.glare(h) - w.to_fire(h) as f32;
        let mut ways = from.neighbors();
        ways.sort_by(|&a, &b| gloom(self, a).total_cmp(&gloom(self, b)));
        for to in ways.into_iter().take(3) {
            if self.is_fire(to) || self.occupied(to, u32::MAX) || !self.test_ground(to) || self.bars_shades(to) {
                continue;
            }
            self.settlers[i].pos = to;
            self.plough(i, from, to);
            self.scrape(i);
            self.wade(i);
            let next = to.neighbors().into_iter().filter(|&h| h != from && !self.rocky(h) && !self.bars_shades(h));
            if let Some(next) = next.min_by(|&a, &b| gloom(self, a).total_cmp(&gloom(self, b))) {
                self.shades[k].pos = next;
            }
            return;
        }
    }

    fn rocky(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_some_and(|t| t.terrain == Terrain::Rock)
    }

    /// Пойманная рвётся из рук, пока не растает.
    fn wriggle(&mut self, k: usize) {
        let (id, held) = (self.shades[k].id, self.shades[k].held);
        // Только что поймал — ещё не успел решить, куда тащить.
        let holds = |g: Goal| matches!(g, Goal::Haul(_) | Goal::Catch(_) | Goal::Idle);
        let holder = self.settlers.iter().position(|s| Some(s.id) == held && holds(s.goal));
        let Some(i) = holder else {
            self.shades[k].held = None;
            return self.shades[k].recoil(0, 100);
        };
        let (pos, at) = (self.shades[k].pos, self.settlers[i].pos);
        if pos.distance(at) != 1 {
            let spots = at.neighbors().into_iter().filter(|&h| !self.is_fire(h) && !self.rocky(h));
            self.shades[k].pos = spots.min_by_key(|h| (h.distance(pos), h.q, h.r)).unwrap_or(pos);
        }
        let odds = self.odds(crate::odds::Chance::SlipFree) * self.shades[k].might / self.settlers[i].might()
            * (1.0 - self.shades[k].melt / MELT_MAX);
        if self.tick.is_multiple_of(WRESTLE_TICKS as u64) && self.fate(id, 3) < odds {
            self.shades[k].held = None;
            self.shades[k].recoil(0, 120);
            self.settlers[i].speech = Some(("Вырвалась!", self.tick + 25));
        }
    }

    /// Человек пробует вырваться. Чем он сильнее и чем крепче одет, тем вернее.
    pub(crate) fn wrest(&mut self, i: usize) -> bool {
        let s = &self.settlers[i];
        let (id, name) = (s.id, s.name);
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        let Some(k) = self.shades.iter().position(|x| x.grip == Some(id)) else {
            return true;
        };
        let firm = if self.shades[k].ambushed { 0.5 } else { 1.0 };
        if self.fate(id, 4)
            >= self.odds(crate::odds::Chance::Wrest) * (1.0 + armor) * s.might() / self.shades[k].might * firm
        {
            return false;
        }
        self.shades[k].recoil(STUN_TICKS * 2, 120);
        self.stats.freed += 1;
        self.live_through(i, Outcome::Torn);
        self.log(format!("{name} вырывается из хватки тени"));
        true
    }

    /// Схватить тень голыми руками. Занятую или оглушённую — легче.
    pub(crate) fn seize(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.shades.iter().position(|s| s.id == id && s.held.is_none()) else {
            return false;
        };
        let (me, name, might) = (self.settlers[i].id, self.settlers[i].name, self.settlers[i].might());
        let shade = &self.shades[k];
        if shade.pos.distance(self.settlers[i].pos) > 1 {
            return false;
        }
        let busy = if shade.stun > 0 || shade.grip.is_some() { 0.3 } else { 0.0 };
        if self.fate(id, 5) >= self.odds(crate::odds::Chance::Seize) * might / shade.might + busy {
            self.shades[k].recoil(0, 60);
            let rest = self.tick + REST;
            self.settlers[i].given_up.push((Goal::Catch(id), rest));
            self.settlers[i].speech = Some(("Ускользнула!", self.tick + 25));
            return false;
        }
        let freed = self.shades[k].grip;
        self.shades[k].recoil(0, 0);
        (self.shades[k].held, self.shades[k].calls) = (Some(me), None);
        let s = &mut self.settlers[i];
        // Держат обеими руками, и факелу места нет.
        s.put_out();
        s.speech = Some(("Попалась! На свет её!", self.tick + 30));
        self.stats.caught += 1;
        self.log(format!("{name} ловит тень"));
        if let Some(friend) = freed {
            self.deed(i, Deed::Aid, freed);
            self.let_go(friend, Outcome::Saved(me));
        }
        true
    }

    /// Удар человека: тень отпускает добычу и бежит, но не гибнет.
    pub(crate) fn strike(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.shades.iter().position(|s| s.id == id) else {
            return false;
        };
        if self.shades[k].pos.distance(self.settlers[i].pos) > 1 {
            return false;
        }
        let freed = self.shades[k].grip;
        self.shades[k].recoil(STUN_TICKS, 150);
        self.stats.repelled += 1;
        if let Some(friend) = freed {
            self.deed(i, Deed::Aid, Some(friend));
            self.let_go(friend, Outcome::Saved(self.settlers[i].id));
            let name = self.name_of(friend).unwrap_or("друг");
            self.log(format!("{}: тень отпустила ({name})", self.settlers[i].name));
        }
        true
    }

    /// Кто видит, как тень дымится на свету, понимает, чего она боится.
    fn notice_melting(&mut self, at: Hex) {
        let near = |s: &crate::Settler| s.pos.distance(at) <= 5 && !s.asleep();
        if let Some(i) = self.settlers.iter().position(|s| near(s) && !s.holds(Truth::LightMelts)) {
            self.discover(i, Truth::LightMelts, "открытие");
        }
    }

    /// Растаявшие до конца. После них остаётся мех и то, что они унесли.
    fn dissolve(&mut self) {
        while let Some(k) = self.shades.iter().position(|s| s.melt >= MELT_MAX) {
            let shade = self.shades.remove(k);
            self.notice_melting(shade.pos);
            let holder = self.settlers.iter().position(|s| Some(s.id) == shade.held);
            let pos = holder.map_or(shade.pos, |i| self.settlers[i].pos);
            self.remember(pos);
            if let Some(tile) = self.tiles.get_mut(&pos) {
                tile.pelts += PELTS;
            }
            self.stats.kills += 1;
            self.dark = (self.dark - self.law(Law::ShadeCost)).max(0.0);
            self.recover();
            // В прилив не до того, а начатого повода новый не перебивает.
            if !self.is_high() && self.moment.is_none() {
                self.mark(crate::custom::Occasion::Slain);
            }
            let Some(i) = holder else {
                self.log("Тень растаяла на свету".into());
                continue;
            };
            let until = self.tick + 2_000;
            self.settlers[i].feel(("победа над тенью", 14.0), until);
            self.prey_melted(i);
            // Кто светил или стоял рядом, с тем и во тьму не страшно.
            let (me, here) = (self.settlers[i].id, self.settlers[i].pos);
            let near = |o: &&crate::Settler| o.id != me && !o.asleep() && o.pos.distance(here) <= 4;
            let friends: Vec<u32> = self.settlers.iter().filter(near).map(|o| o.id).collect();
            for id in friends {
                self.deed(i, Deed::Aid, Some(id));
            }
            self.rethink(i);
            let line = format!("{}: тень растаяла на свету", self.settlers[i].name);
            self.log(line);
        }
    }

    /// Лампа, к которой тянет эту тень, и круг его света.
    /// Костёр тени не по зубам, а жажда бывает только у гасящих и только в прилив.
    fn lamp_to_drink(&self, k: usize) -> Option<(Hex, u32)> {
        let Shade { ilk, pos, scare, calls, burnt, .. } = self.shades[k];
        if !self.is_high() || scare > 0 || burnt || calls.is_some() || ilk != Ilk::Snuffer {
            return None;
        }
        let gloom = self.gloom();
        self.lamps
            .iter()
            .filter(|l| !l.fire && l.pos.distance(pos) <= THIRST_RANGE)
            .filter_map(|l| Some((l.pos, l.radius(gloom)?)))
            .min_by_key(|(h, _)| (h.distance(pos), h.q, h.r))
    }

    fn sip(&mut self, k: usize, (at, radius): (Hex, u32)) {
        if self.shades[k].pos.distance(at) > radius + 2 {
            return;
        }
        self.shades[k].drinks = Some(at);
        let Some(lamp) = self.lamps.iter_mut().find(|l| l.pos == at) else {
            return;
        };
        lamp.fuel = (lamp.fuel - SIP).max(0.0);
        if lamp.fuel == 0.0 {
            self.stats.snuffed += 1;
            self.log("Тень выпила свет лампы".into());
        }
    }

    /// В прилив глаза на кромке света видны всем, кто не спит.
    fn stare(&mut self, k: usize) {
        if !self.is_high() {
            return;
        }
        let (pos, until) = (self.shades[k].pos, self.tick + 300);
        for s in self.settlers.iter_mut().filter(|s| s.pos.distance(pos) <= 4 && !s.asleep()) {
            s.feel(("взгляд из темноты", -5.0), until);
        }
    }

    /// Шаг: в броске — сквозь свет, а иначе только по темноте.
    pub(crate) fn creep(&mut self, k: usize, goal: Hex, wanted: u32, away: bool) {
        let Shade { id, pos, .. } = self.shades[k];
        let bold = wanted == 0 && !away;
        let hurts = !bold && self.glare(pos) > 0.0;
        let away = away || hurts;
        let drift = |h: Hex| noise::hash01(id as u64, h.q as i64, h.r as i64, (self.tick / 30) as i64);
        let cost = |h: Hex| {
            if away {
                self.glare(h) * 10.0 - h.distance(goal) as f32
            } else {
                h.distance(goal).abs_diff(wanted) as f32 + drift(h) * 0.9
            }
        };
        // Если вода проступила прямо под ней, выбирается как придётся.
        let stuck = self.bars_shades(pos);
        let next = pos
            .neighbors()
            .into_iter()
            .filter(|&h| !self.is_fire(h) && !self.rocky(h) && (stuck || !self.bars_shades(h)))
            .filter(|&h| hurts || bold || self.glare(h) == 0.0)
            .min_by(|&a, &b| cost(a).total_cmp(&cost(b)));
        if let Some(next) = next
            && (away || cost(next) < cost(pos))
        {
            let ford = self.is_ford(next);
            // Вброд и тень идёт вдвое медленнее, а кому глубина нипочём, тому и мель не помеха.
            if ford && self.moat == Moat::Wades && ((self.tick + k as u64) / STEP_TICKS).is_multiple_of(2) {
                return;
            }
            let enters = !stuck && self.tiles.contains_key(&pos) && self.is_dry(pos) && !self.is_dry(next);
            self.shades[k].pos = next;
            if enters && self.depth(next).is_some_and(|d| d > 0) {
                self.shade_wades(next);
            }
        }
    }

    /// Тень, от которой этому человеку сейчас есть чего бояться.
    pub(crate) fn threat_to(&self, i: usize) -> Option<&Shade> {
        let s = &self.settlers[i];
        let safe = self.is_safe(s.pos);
        if safe && s.asleep() {
            return None;
        }
        let near = |x: &Shade| x.pos.distance(s.pos);
        let bold = |x: &Shade| match () {
            _ if x.grip.is_some() => true,
            _ if safe => x.nerve >= 100.0 && near(x) <= 2,
            _ => x.nerve > 40.0 || near(x) <= 2,
        };
        self.shades
            .iter()
            .filter(|x| x.held.is_none() && x.scare == 0 && !x.burnt && !x.hidden() && near(x) <= 4 && bold(x))
            .min_by_key(|x| (x.grip.is_none(), near(x), x.id))
    }
}
