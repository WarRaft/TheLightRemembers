//! Травы и ложные средства. На свету растут четыре приметные травы, и от каждой болезни помогает ровно одна,
//! а какая, решает мир. Остальные просто горькие.
//!
//! Больной жуёт незнакомую траву и смотрит, скоро ли полегчает. Полегчало в срок — значит, помогла. Но болезнь
//! проходит и сама, поэтому хвалят и пустую траву, и напев, если пели рядом. Не помогло в срок — верят слабее,
//! а кто верит крепко, тот скажет, что мало съел. Настоящее средство отличается одним: оно помогает чаще,
//! и видно это не с первого раза.

use crate::cold::COUGH;
use crate::gut::GRIPE;
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::rhythm::BAR;
use crate::sense::Rub;
use crate::settler::Trait;
use crate::society::{Deed, Value};
use crate::world::GROWTH_MAX;
use crate::{Goal, Hex, Item, Settler, Terrain, Tile, World, noise};

/// С такой веры средство пробуют на других и рассказывают о нём, а с такой — уже не сомневаются вслух.
pub(crate) const HUNCH: f32 = 0.15;
const FIRM: f32 = 0.5;
/// С такой веры неудачу объясняют тем, что мало съел.
const STUBBORN: f32 = 0.7;
/// Какая доля веры доходит со словами.
const HEARSAY: f32 = 0.6;
/// Сколько тиков жуют или прикладывают траву и сколько поют над больным.
const DOSE_TICKS: u32 = 45;
const CHANT_TICKS: u32 = 4 * BAR;
pub(crate) const CULL_TICKS: u32 = 25;
/// Сколько стеблей срывают за раз.
pub(crate) const SPRIGS: u32 = 2;
/// Как далеко ходят за травой.
const REACH: u32 = 16;
/// Сколько тиков помнят, что рядом пели, и с какого расстояния это слышно.
const RECENT: u64 = 2_000;
const EARSHOT: u32 = 6;
/// Сколько заботы в том, что лечит другой.
const TENDED: f32 = 0.20;
/// Мельче этого рана уже не беспокоит, и со стороны её не видно.
const DEEP: f32 = 22.0;

/// Трава, какой её видно. Названий у неё нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Herb {
    Round,
    Feather,
    Fuzzy,
    Star,
}

impl Herb {
    pub const ALL: [Herb; 4] = [Herb::Round, Herb::Feather, Herb::Fuzzy, Herb::Star];

    pub fn label(self) -> &'static str {
        match self {
            Herb::Round => "круглолистная трава",
            Herb::Feather => "перистая трава",
            Herb::Fuzzy => "пушистая трава",
            Herb::Star => "звёздчатая трава",
        }
    }
}

/// От чего лечат.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ail {
    Cough,
    Belly,
    Wound,
    /// Кольцо на руке.
    Ring,
}

impl Ail {
    pub const ALL: [Ail; 4] = [Ail::Cough, Ail::Belly, Ail::Wound, Ail::Ring];

    /// «Помогает …»
    pub fn against(self) -> &'static str {
        match self {
            Ail::Cough => "от кашля",
            Ail::Belly => "от боли в животе",
            Ail::Wound => "от раны",
            Ail::Ring => "от зуда",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    Herb(Herb),
    /// Напев над больным.
    Chant,
}

impl Remedy {
    pub fn label(self) -> &'static str {
        match self {
            Remedy::Herb(h) => h.label(),
            Remedy::Chant => "напев",
        }
    }
}

/// Чем лечатся сейчас. Ждут до `until`: не полегчало — значит, не помогло.
#[derive(Clone, Copy, Debug)]
pub struct Cure {
    pub remedy: Remedy,
    pub ail: Ail,
    /// Растёрта ли трава.
    pub(crate) mashed: bool,
    /// Кто лечит: его вера тоже зависит от исхода.
    pub(crate) by: u32,
    pub(crate) until: u64,
}

/// Что человек думает о средстве.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Credo {
    remedy: Remedy,
    ail: Ail,
    /// От 0 до 1.
    pub faith: f32,
    /// Сколько раз видел исход сам; 0 — знает с чужих слов.
    tries: u32,
}

/// Чем болеет и чем лечится.
#[derive(Clone, Debug, Default)]
pub struct Physic {
    pub cure: Option<Cure>,
    pub(crate) credos: Vec<Credo>,
    ill: [bool; Ail::ALL.len()],
    /// Когда рядом пели в последний раз за эту болезнь.
    pub(crate) sung_at: Option<u64>,
    /// Кого просил о лечении.
    pub(crate) plea: Option<crate::healer::Plea>,
    /// Прослыл ли лекарем хоть раз.
    pub(crate) famed: bool,
    /// Когда в последний раз показывал кому-то траву.
    pub(crate) shown_at: Option<u64>,
}

impl Credo {
    pub(crate) fn herb(&self) -> Option<Herb> {
        if let Remedy::Herb(h) = self.remedy { Some(h) } else { None }
    }
}

impl Tile {
    /// Трава, которая здесь поднялась и которую можно сорвать.
    pub fn herb(&self) -> Option<Herb> {
        let open = self.terrain == Terrain::Grass && self.crop.is_none() && self.logs == 0 && self.heap.is_empty();
        let open = open && self.top().is_some_and(|c| c.matter == crate::Matter::Turf);
        self.sprig.filter(|_| open && self.lush())
    }
}

/// Что из трав прорастает на этом гексе.
pub(crate) fn sprout(seed: u64, roll: u64) -> Option<Herb> {
    let grows = noise::hash01(roll, 4, 0, 0) < Law::HerbShare.of(seed, 0);
    grows.then(|| Herb::ALL[(noise::hash(roll, 5, 0, 0) % 4) as usize])
}

impl Settler {
    /// Насколько мучает эта болезнь; 0 — со стороны уже не заметно.
    pub(crate) fn suffers(&self, ail: Ail) -> f32 {
        match ail {
            Ail::Cough if self.cold >= COUGH => self.cold,
            Ail::Belly if self.gut >= GRIPE => self.gut,
            Ail::Wound => self.wound.map_or(0.0, |w| if w.depth >= DEEP { w.depth.max(w.fester) } else { w.fester }),
            Ail::Ring if self.ringed() => self.ring,
            _ => 0.0,
        }
    }

    fn credo(&self, remedy: Remedy, ail: Ail) -> Option<&Credo> {
        self.physic.credos.iter().find(|c| (c.remedy, c.ail) == (remedy, ail))
    }

    pub(crate) fn credits(&self, remedy: Remedy, ail: Ail) -> f32 {
        self.credo(remedy, ail).map_or(0.0, |c| c.faith)
    }

    /// Есть ли у него своё мнение об этом средстве.
    pub(crate) fn has_view(&self, remedy: Remedy, ail: Ail) -> bool {
        self.credo(remedy, ail).is_some()
    }

    /// Какой траве верит от этой болезни крепче всего, есть она под рукой или нет.
    pub(crate) fn best_herb(&self, ail: Ail) -> Option<Herb> {
        let known = self.physic.credos.iter().filter(|c| c.ail == ail && c.faith >= HUNCH && c.herb().is_some());
        known.max_by(|a, b| a.faith.total_cmp(&b.faith)).and_then(|c| c.herb())
    }

    /// Что от чего помогает, по мнению этого человека.
    pub fn cures(&self) -> impl Iterator<Item = (&'static str, Remedy, Ail)> + '_ {
        let known = self.physic.credos.iter().filter(|c| c.faith >= HUNCH);
        known.map(|c| (if c.faith >= FIRM { "Верит" } else { "Думает" }, c.remedy, c.ail))
    }

    /// Чем и от чего лечится прямо сейчас.
    pub fn treated(&self) -> Option<(Remedy, Ail)> {
        self.physic.cure.map(|c| (c.remedy, c.ail))
    }

    /// Свой опыт убедил его, что это не помогает.
    fn scorns(&self, remedy: Remedy, ail: Ail) -> bool {
        self.credo(remedy, ail).is_some_and(|c| c.tries > 0 && c.faith < HUNCH)
    }
}

impl World {
    /// Какая трава и правда помогает от этой болезни. Закон мира, людям он неизвестен.
    pub(crate) fn healing(&self, ail: Ail) -> Herb {
        Herb::ALL[(noise::hash(self.seed ^ 641, ail as i64, 0, 0) % 4) as usize]
    }

    /// Во сколько раз быстрее отпускает болезнь: от ухода и от верной травы.
    pub(crate) fn eases(&self, i: usize, ail: Ail) -> f32 {
        let right = Remedy::Herb(self.healing(ail));
        let works = self.settlers[i].physic.cure.filter(|c| (c.ail, c.remedy) == (ail, right));
        let helps = works.map_or(0.0, |c| {
            self.law_of(Law::HerbHeals, ail as i64) * if c.mashed { self.law(Law::MashHelps) } else { 1.0 }
        });
        self.nursed(i) * (1.0 + helps)
    }

    /// Ближняя такая трава на свету.
    pub(crate) fn herb_near(&self, s: &Settler, herb: Herb) -> Option<Hex> {
        let near = self.reachable(s.pos, false).into_iter();
        let grown = near.filter(|(h, d)| *d <= REACH && self.tiles.get(h).and_then(|t| t.herb()) == Some(herb));
        grown.min_by_key(|&(h, d)| (d, h.q, h.r)).map(|x| x.0)
    }

    /// Под рукой ли это средство.
    fn at_hand(&self, s: &Settler, remedy: Remedy) -> bool {
        match remedy {
            Remedy::Herb(h) => self.herbs(h) > 0 || self.herb_near(s, h).is_some(),
            Remedy::Chant => s.song.is_some(),
        }
    }

    /// Можно ли этого человека сейчас лечить от этого.
    pub(crate) fn curable(&self, o: &Settler, ail: Ail) -> bool {
        !o.asleep()
            && o.spell.is_none()
            && o.outburst.is_none()
            && self.is_safe(o.pos)
            && o.suffers(ail) > 0.0
            && o.physic.cure.is_none()
    }

    /// Во что верит крепче всего из того, что под рукой.
    pub(crate) fn trusted(&self, s: &Settler, o: &Settler, ail: Ail) -> Option<(Remedy, f32)> {
        let known = s.physic.credos.iter().filter(|c| c.ail == ail && c.faith >= HUNCH);
        let mut known: Vec<_> = known.filter(|c| !o.scorns(c.remedy, ail)).map(|c| (c.remedy, c.faith)).collect();
        known.sort_by(|a, b| b.1.total_cmp(&a.1));
        known.into_iter().find(|&(r, _)| self.at_hand(s, r))
    }

    /// Какую траву попробовать: ту, что пробовали меньше всего, а из них ближнюю.
    pub(crate) fn untried(&self, s: &Settler, ail: Ail) -> Option<Herb> {
        let reach = |h: Herb| {
            if self.herbs(h) > 0 { Some(0) } else { self.herb_near(s, h).map(|at| at.distance(s.pos)) }
        };
        let tries = |h: Herb| s.credo(Remedy::Herb(h), ail).map_or(0, |c| c.tries);
        let near = Herb::ALL.into_iter().filter_map(|h| reach(h).map(|d| (h, d)));
        near.min_by_key(|&(h, d)| (tries(h), d, h as usize)).map(|x| x.0)
    }

    /// Полечиться самому или полечить другого. Другого лечат только тем, во что верят.
    pub(crate) fn weigh_cures(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Cure(id, ail, _) = s.goal
            && self.person(id).is_some_and(|o| self.curable(o, ail))
        {
            return options.push((s.goal, 0.75));
        }
        let fit = s.carry.is_none() && s.torch == 0 && s.hunger < 80.0;
        if !fit || self.fire_is_dying() || self.on_watch(s.id) {
            return;
        }
        for o in self.settlers.iter().filter(|o| o.pos.distance(s.pos) <= REACH) {
            let taken = |x: &Settler| x.id != s.id && matches!(x.goal, Goal::Cure(id, ..) if id == o.id);
            if self.settlers.iter().any(taken) {
                continue;
            }
            // Болеть можно всем сразу, а лечат по одной. Нечем помочь от худшей — берутся за другую.
            let ails = Ail::ALL.into_iter().filter(|&a| self.curable(o, a));
            let ways = ails.filter_map(|a| self.treatment(s, o, a));
            options.extend(ways.max_by(|a, b| a.1.total_cmp(&b.1)));
        }
    }

    /// Чем этот человек взялся бы лечить того от этой болезни и насколько его к этому тянет.
    fn treatment(&self, s: &Settler, o: &Settler, ail: Ail) -> Option<(Goal, f32)> {
        let mine = o.id == s.id;
        // Сначала к тому, кому хуже всех, а у него — от того, что мучает сильнее.
        let hurts = 0.1 * (o.suffers(ail) + o.illness()) / 100.0;
        let (remedy, pull) = if !mine && self.pleads(o, s.id) {
            // Попросили сами: можно дать и то, в чём не уверен.
            (self.prescribe(s, o, ail)?, 0.68)
        } else if let Some((remedy, faith)) = self.trusted(s, o, ail) {
            let regard = self.regard(s.id, o.id);
            let warmth = if s.is(Trait::Kind) { 0.1 } else { 0.0 } + (regard.liking + regard.trust) / 500.0;
            (remedy, 0.40 + 0.25 * faith + if mine { 0.1 } else { warmth })
        } else if mine && !self.awaits_healer(s) {
            // Незнакомое жуёт смелый и любопытный, а осторожный терпит дольше.
            let nerve = 0.1 * (s.cares(Value::Daring) - s.cares(Value::Safety));
            let curious = if s.is(Trait::Curious) { 0.15 } else { 0.0 };
            (Remedy::Herb(self.untried(s, ail)?), 0.34 + nerve + curious)
        } else {
            return None;
        };
        Some((Goal::Cure(o.id, ail, remedy), pull + hurts))
    }

    /// Сорвать траву на этом гексе.
    pub(crate) fn cull(&mut self, i: usize, hex: Hex) -> bool {
        let Some(tile) = self.tiles.get_mut(&hex) else { return false };
        let Some(herb) = tile.herb() else { return false };
        tile.growth = GROWTH_MAX / 10;
        self.settlers[i].carry = Some((Item::Herb(herb), SPRIGS));
        true
    }

    /// Вкладывает тик; `None` — не вышло, `true` — средство дано.
    pub(crate) fn administer(&mut self, i: usize, id: u32, ail: Ail, remedy: Remedy, work: &mut u32) -> Option<bool> {
        let j = self.settlers.iter().position(|o| o.id == id)?;
        let near = self.settlers[j].pos.distance(self.settlers[i].pos) <= 2;
        let (now, me) = (self.tick, self.settlers[i].id);
        if !near || !self.curable(&self.settlers[j], ail) {
            return None;
        }
        let ticks = match remedy {
            Remedy::Herb(h) if ![Item::Herb(h), Item::Sheaf(h)].iter().any(|&k| self.settlers[i].carried(k) > 0) => {
                return None;
            }
            Remedy::Herb(_) => DOSE_TICKS,
            Remedy::Chant if self.settlers[i].song.is_none() => return None,
            Remedy::Chant => CHANT_TICKS,
        };
        if *work == 0 {
            let line = match (remedy, ail) {
                (Remedy::Chant, _) => "Уходи, хворь, во тьму…",
                (_, Ail::Wound | Ail::Ring) => "Приложу травы",
                _ if i == j => "Горькая какая…",
                _ => "Пожуй, полегчает",
            };
            self.settlers[i].speech = Some((line, now + 40));
            if i != j {
                self.settlers[j].listening = Some((me, now + ticks as u64 + 2));
            }
        }
        *work += 1;
        if remedy == Remedy::Chant && work.is_multiple_of(BAR) {
            self.sing_round(i, None);
        }
        if *work < ticks {
            return Some(false);
        }
        // Сухая крошится, а сока не даёт.
        let fresh = matches!(self.settlers[i].carry, Some((Item::Herb(_), _)));
        if let (Remedy::Herb(_), Some((item, n))) = (remedy, self.settlers[i].carry) {
            self.settlers[i].carry = (n > 1).then_some((item, n - 1));
        }
        let mashed = matches!(remedy, Remedy::Herb(_)) && fresh && self.settlers[i].holds(Truth::Rubs(Rub::Herb));
        if mashed {
            self.mash(i);
        }
        let until = now + self.law(Law::CureWaits) as u64;
        self.settlers[j].physic.cure = Some(Cure { remedy, ail, mashed, by: me, until });
        self.stats.cures += 1;
        let (name, other) = (self.settlers[i].name, self.settlers[j].name);
        let what = format!("{name}: {} {}", remedy.label(), ail.against());
        if i == j {
            self.log(what);
        } else {
            self.credit(i, j, TENDED);
            self.deed(i, Deed::Nurse, Some(id));
            self.log(format!("{what} ({other})"));
        }
        Some(true)
    }

    /// Полегчало ли от средства и что об этом подумали.
    pub(crate) fn judge_cures(&mut self, i: usize) {
        let now = self.tick;
        let s = &self.settlers[i];
        if s.physic.cure.is_none() && !s.physic.ill.contains(&true) && !s.ailing() && !s.ringed() {
            return;
        }
        let pos = s.pos;
        let sung = self.settlers.iter().any(|o| o.pos.distance(pos) <= EARSHOT && o.singing().is_some());
        if sung {
            self.settlers[i].physic.sung_at = Some(now);
        }
        for ail in Ail::ALL {
            let s = &mut self.settlers[i];
            let ill = s.suffers(ail) > 0.0;
            let was = std::mem::replace(&mut s.physic.ill[ail as usize], ill);
            let cure = s.physic.cure.filter(|c| c.ail == ail);
            match cure {
                Some(c) if !ill => self.cure_over(i, c, true),
                Some(c) if now >= c.until => self.cure_over(i, c, false),
                None if was && !ill => self.thank_song(i, ail),
                _ => {}
            }
        }
        let s = &mut self.settlers[i];
        if !s.physic.ill.contains(&true) {
            s.physic.sung_at = None;
        }
    }

    /// Прошло без всяких средств, но рядом пели: кому-то покажется, что от этого.
    fn thank_song(&mut self, i: usize, ail: Ail) {
        let recent = self.settlers[i].physic.sung_at.is_some_and(|at| self.tick <= at + RECENT);
        if recent && self.dawns(i, Glimpse::Cure(Remedy::Chant, ail), self.odds(Chance::CureLink)) {
            self.believe(i, Remedy::Chant, ail, true);
        }
    }

    /// Исход виден и больному, и тому, кто лечил.
    pub(crate) fn cure_over(&mut self, i: usize, c: Cure, helped: bool) {
        self.settlers[i].physic.cure = None;
        self.stats.cured += (helped) as u32;
        self.renown(i, &c, helped);
        let healer = self.settlers.iter().position(|o| o.id == c.by).filter(|&k| k != i);
        for k in healer.into_iter().chain([i]) {
            self.believe(k, c.remedy, c.ail, helped);
        }
    }

    pub(crate) fn believe(&mut self, i: usize, remedy: Remedy, ail: Ail, helped: bool) {
        let (takes, fades, now) = (self.law(Law::CureTakes), self.law(Law::CureFades), self.tick);
        let s = &mut self.settlers[i];
        let was = s.credits(remedy, ail);
        let faith = match helped {
            true => was + takes * (1.0 - was),
            // Кто верит крепко, скажет, что мало съел.
            false if was >= STUBBORN => was * (1.0 - 0.5 * fades),
            false => was * (1.0 - fades),
        };
        match s.physic.credos.iter_mut().find(|c| (c.remedy, c.ail) == (remedy, ail)) {
            Some(c) => (c.faith, c.tries) = (faith, c.tries + 1),
            None => s.physic.credos.push(Credo { remedy, ail, faith, tries: 1 }),
        }
        let name = s.name;
        let line = match (helped, was >= HUNCH, faith >= HUNCH) {
            (true, false, true) => ("Помогло!", "помогает"),
            (false, true, false) => ("Нет, не от этого проходит…", "не помогает"),
            _ => return,
        };
        s.speech = Some((line.0, now + 40));
        self.log(format!("{name} думает: {} {} {}", remedy.label(), line.1, ail.against()));
    }

    /// О каком средстве первый мог бы рассказать второму. Чужие слова слабее своего опыта.
    pub(crate) fn cure_for(&self, from: &Settler, to: &Settler) -> Option<(Remedy, Ail)> {
        let news = |c: &&Credo| HEARSAY * c.faith >= HUNCH && to.credo(c.remedy, c.ail).is_none();
        let best = from.physic.credos.iter().filter(news).max_by(|a, b| a.faith.total_cmp(&b.faith));
        best.map(|c| (c.remedy, c.ail))
    }

    pub(crate) fn teach_cure(&mut self, from: usize, to: usize, cure: (Remedy, Ail)) {
        self.pass_cure(from, to, cure, HEARSAY);
    }

    /// Передать знание о средстве; `share` — какая доля веры дойдёт.
    pub(crate) fn pass_cure(&mut self, from: usize, to: usize, (remedy, ail): (Remedy, Ail), share: f32) {
        let faith = share * self.settlers[from].credits(remedy, ail);
        self.settlers[to].physic.credos.push(Credo { remedy, ail, faith, tries: 0 });
        self.stats.taught += 1;
        let (name, pupil) = (self.settlers[from].name, self.settlers[to].name);
        self.log(format!("{name} и {pupil}, о лечении: {} помогает {}", remedy.label(), ail.against()));
    }
}
