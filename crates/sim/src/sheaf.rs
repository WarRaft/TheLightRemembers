//! Будни лекаря. Пока все здоровы, он готовится: собирает траву впрок, сушит её у огня и показывает другим,
//! чем лечить.
//!
//! Сорванная трава в запасе вянет, и это видят. Кто сушил плоды, догадывается сразу, остальные не с первого раза:
//! стебли, что лежали ближе к огню, не сопрели, а высохли. Пучки вешают вниз головой на жердь у костра.
//! Сушёная лечит не хуже свежей и лежит сколько угодно. Хороша ли она вообще, лекарь знает не лучше остальных.

use crate::herb::{Ail, HUNCH, Herb, Remedy, SPRIGS};
use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::plan::Into;
use crate::settler::Trait;
use crate::{Goal, Item, Settler, World};

/// Сколько пучков помещается на жерди: и сохнущих, и готовых.
pub const PEGS: usize = 6;
/// Сколько стеблей каждой верной травы лекарь держит под рукой.
const HOARD: u32 = 4;
/// Сколько тиков показывают траву и как часто за это берутся.
pub(crate) const SHOW_TICKS: u32 = 60;
const SHOW_AGAIN: u64 = 1_200;
/// Какая доля веры доходит, когда траву показали, а не описали словами.
const SHOWN: f32 = 0.8;
/// С какого расстояния видно, что трава завяла.
const SIGHT: u32 = 4;

/// Пучок сохнет на жерди у костра.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheaf {
    pub herb: Herb,
    pub n: u32,
    /// Сколько уже сохнет, 0..1.
    pub done: f32,
}

impl World {
    /// Пучки, которые ещё сохнут.
    pub fn sheaves(&self) -> &[Sheaf] {
        &self.yard.sheaves
    }

    /// Всё, что висит на жерди: какая трава и насколько высохла.
    pub fn hanging(&self) -> Vec<(Herb, f32)> {
        let dry = Herb::ALL.into_iter().flat_map(|h| {
            let bunches = self.stock(Item::Sheaf(h)).div_ceil(SPRIGS) as usize;
            std::iter::repeat_n((h, 1.0), bunches)
        });
        dry.chain(self.yard.sheaves.iter().map(|x| (x.herb, x.done))).take(PEGS).collect()
    }

    /// Сколько стеблей этой травы в запасе, свежих и сушёных.
    pub(crate) fn herbs(&self, herb: Herb) -> u32 {
        self.stock(Item::Herb(herb)) + self.stock(Item::Sheaf(herb))
    }

    /// В каком виде взять эту траву: что уже в руках, потом свежую, пока не завяла, потом сушёную.
    pub(crate) fn herb_item(&self, s: &Settler, herb: Herb) -> Option<Item> {
        let kinds = [Item::Herb(herb), Item::Sheaf(herb)];
        let held = kinds.into_iter().find(|&k| s.carried(k) > 0);
        held.or_else(|| kinds.into_iter().find(|&k| self.stock(k) > 0))
    }

    /// Есть ли куда повесить пучок.
    fn pegs_free(&self) -> bool {
        self.fire().fuel > 0.0 && self.hanging().len() < PEGS
    }

    /// Куда нести сорванное впрок.
    pub(crate) fn herb_place(&self, s: &Settler) -> Into {
        if s.holds(Truth::HerbsKeep) && self.pegs_free() { Into::Line } else { Into::Stock }
    }

    /// Какой травы не хватает: верной нужно впрок, а если верить не во что, хоть немного той, что ещё не пробовал.
    fn herb_short(&self, s: &Settler) -> Option<Herb> {
        let have = |h: Herb| self.herbs(h) + self.yard.sheaves.iter().filter(|x| x.herb == h).map(|x| x.n).sum::<u32>();
        let need = |ail: Ail| match s.best_herb(ail) {
            Some(h) => Some((h, HOARD)),
            // О зуде и не думают, пока ни у кого не чешется.
            None if ail == Ail::Ring && !self.settlers.iter().any(|o| o.ringed()) => None,
            None => self.untried(s, ail).map(|h| (h, SPRIGS)),
        };
        let short =
            Ail::ALL.into_iter().filter_map(need).filter(|&(h, n)| have(h) < n && self.herb_near(s, h).is_some());
        short.min_by_key(|&(h, _)| (have(h), h as usize)).map(|x| x.0)
    }

    /// Чем лекарь занят, пока его не зовут.
    pub(crate) fn weigh_days(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if matches!(s.goal, Goal::PutBy(_) | Goal::Hang(_)) {
            return options.push((s.goal, 0.65));
        }
        if let Goal::Show(id, ..) = s.goal {
            if self.within_call(s, id) {
                options.push((s.goal, 0.65));
            }
            return;
        }
        let calm = !self.is_high() && !self.fire_is_dying() && !self.on_watch(s.id) && !s.ailing();
        if !s.heals || s.carry.is_some() || s.torch > 0 || s.hunger > 70.0 || !calm {
            return;
        }
        if let Some(herb) = self.herb_short(s)
            && self.others_after(i, |g| g == Goal::PutBy(herb)) == 0.0
        {
            options.push((Goal::PutBy(herb), if self.herbs(herb) == 0 { 0.56 } else { 0.47 }));
        }
        let fresh = Herb::ALL.into_iter().find(|&h| self.stock(Item::Herb(h)) > 0);
        if let Some(herb) = fresh.filter(|_| s.holds(Truth::HerbsKeep) && self.pegs_free())
            && self.others_after(i, |g| matches!(g, Goal::Hang(_))) == 0.0
        {
            options.push((Goal::Hang(herb), 0.52));
        }
        if s.physic.shown_at.is_none_or(|at| self.tick >= at + SHOW_AGAIN)
            && let Some((id, herb, ail)) = self.lesson_in_herbs(s)
        {
            let warmth = if s.is(Trait::Kind) || s.is(Trait::Chatty) { 0.08 } else { 0.0 };
            options.push((Goal::Show(id, herb, ail), 0.44 + warmth));
        }
    }

    /// Кому и что показать: тому, кто об этой траве ещё не слышал и никуда не спешит.
    fn lesson_in_herbs(&self, s: &Settler) -> Option<(u32, Herb, Ail)> {
        let known = Ail::ALL.into_iter().filter_map(|a| s.best_herb(a).map(|h| (h, a)));
        let known: Vec<_> = known
            .filter(|&(h, a)| self.herb_item(s, h).is_some() && SHOWN * s.credits(Remedy::Herb(h), a) >= HUNCH)
            .collect();
        let free = |o: &&Settler| {
            o.id != s.id
                && o.hearth == s.hearth
                && o.goal.leisurely()
                && self.within_call(s, o.id)
                && !self.avoids(s, o.id)
        };
        let pupils = self.settlers.iter().filter(free);
        let lessons = pupils.filter_map(|o| {
            let new = known.iter().find(|&&(h, a)| !o.has_view(Remedy::Herb(h), a))?;
            Some((o, *new))
        });
        let best = lessons.max_by(|a, b| self.bond(s.id, a.0.id).total_cmp(&self.bond(s.id, b.0.id)));
        best.map(|(o, (h, a))| (o.id, h, a))
    }

    /// Показал траву и сказал, от чего она. `false` — нечего показать.
    pub(crate) fn show_herb(&mut self, i: usize, j: usize, herb: Herb, ail: Ail) -> bool {
        let s = &self.settlers[i];
        let dry = s.carried(Item::Sheaf(herb)) > 0;
        if !dry && s.carried(Item::Herb(herb)) == 0 {
            return false;
        }
        let now = self.tick;
        self.settlers[i].physic.shown_at = Some(now);
        // Пока шёл, тот мог услышать об этом от другого.
        if self.settlers[j].has_view(Remedy::Herb(herb), ail) {
            return true;
        }
        self.pass_cure(i, j, (Remedy::Herb(herb), ail), SHOWN);
        // Сухой пучок сам говорит, что траву можно сберечь.
        if dry && self.settlers[i].holds(Truth::HerbsKeep) && !self.settlers[j].holds(Truth::HerbsKeep) {
            self.teach_truth(i, j, Truth::HerbsKeep);
        }
        let (healer, pupil) = (self.settlers[i].id, self.settlers[j].id);
        self.change_regard(pupil, healer, (1.0, 2.0, 3.0));
        self.settlers[j].speech = Some(("Запомню", now + 40));
        self.stats.shown += 1;
        true
    }

    /// Повесить пучок на жердь у огня.
    pub(crate) fn hang_herb(&mut self, i: usize, herb: Herb, n: u32) -> bool {
        if n == 0 || !self.pegs_free() {
            return false;
        }
        self.yard.sheaves.push(Sheaf { herb, n, done: 0.0 });
        self.stats.hung += 1;
        let name = self.settlers[i].name;
        self.log(format!("{name}: {} сохнет у огня", herb.label()));
        true
    }

    /// Пучки сохнут, пока горит огонь. Высохший там же и висит.
    pub(crate) fn cure_sheaves(&mut self) {
        if self.yard.sheaves.is_empty() || self.fire().fuel <= 0.0 {
            return;
        }
        let span = self.law(Law::HerbDries);
        self.yard.sheaves.iter_mut().for_each(|x| x.done += 1.0 / span);
        let ready: Vec<Sheaf> = self.yard.sheaves.extract_if(.., |x| x.done >= 1.0).collect();
        for x in ready {
            *self.stock_mut(Item::Sheaf(x.herb)) += x.n;
        }
    }

    /// Трава в запасе завяла. Кому она была нужна, задумается, как её сберечь.
    pub(crate) fn herbs_withered(&mut self, n: u32) {
        self.stats.withered += n;
        let at = self.yard.pos;
        let cares = |s: &Settler| {
            s.pos.distance(at) <= SIGHT
                && !s.asleep()
                && (s.heals || s.staple().is_some())
                && !s.holds(Truth::HerbsKeep)
        };
        let seers: Vec<usize> = (0..self.settlers.len()).filter(|&i| cares(&self.settlers[i])).collect();
        for i in seers {
            self.settlers[i].speech = Some(("Эх, трава завяла…", self.tick + 40));
            // Кто сушил плоды, тому и догадываться не о чем.
            if self.settlers[i].holds(Truth::Dries) {
                return self.discover(i, Truth::HerbsKeep, "догадка");
            }
            if self.dawns(i, Glimpse::Truth(Truth::HerbsKeep), self.odds(Chance::HerbLink)) {
                return self.discover(i, Truth::HerbsKeep, "наблюдение");
            }
        }
    }
}
