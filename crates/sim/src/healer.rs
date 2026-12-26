//! Лекарь. Его, как и знахаря, никто не назначает: у кого на глазах у всех чаще проходило, к тому больные
//! и идут сами.
//!
//! Слава растёт от исхода: вылечился сам, вылечил другого, выходил больного. Не полегчало — тает. Но болезнь
//! проходит и без лечения, поэтому прославиться можно и с пустой травой, пока она не подведёт.
//! Кубика здесь нет. Лекарь даёт то, во что верит, а если верить не во что, пробует траву, какой ещё не давал.

use crate::herb::{Ail, Cure, HUNCH, Remedy};
use crate::odds::Law;
use crate::{Goal, Settler, World};

/// Сколько славы в том, что вылечил другого, вылечился сам или был рядом с больным до конца.
const HEALED: f32 = 1.0;
const SELF_HEALED: f32 = 0.6;
const NURSED: f32 = 0.4;
/// Своя неудача заметна меньше: на себе и пробуют.
const SELF_FAILED: f32 = 0.4;
/// Насколько надо опережать другого, чтобы шли к тебе. Болеют редко, поэтому запоминается и один случай.
const LEAD: f32 = 0.3;
/// Сколько тиков больной ждёт, пока лекарь соберётся, и через сколько просит снова.
const WAIT_TICKS: u64 = 900;
const AGAIN_TICKS: u64 = 1_500;
pub(crate) const COMPLAIN_TICKS: u32 = 40;

/// Просьба больного к лекарю.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plea {
    to: u32,
    at: u64,
}

impl Settler {
    /// Во что из трав верит крепче всего: её лекарь носит на поясе.
    pub fn staple(&self) -> Option<crate::Herb> {
        let herbs = self.physic.credos.iter().filter(|c| c.faith >= HUNCH);
        let best = herbs.filter(|c| c.herb().is_some()).max_by(|a, b| a.faith.total_cmp(&b.faith));
        best.and_then(|c| c.herb())
    }
}

impl World {
    /// Сколько человек ходит за лечением к этому.
    pub fn patients_of(&self, id: u32) -> usize {
        self.settlers.iter().filter(|s| s.healer == Some(id)).count()
    }

    /// Ждёт ли больной помощи от этого лекаря.
    pub(crate) fn pleads(&self, o: &Settler, to: u32) -> bool {
        o.physic.plea.is_some_and(|p| p.to == to && self.tick < p.at + WAIT_TICKS)
    }

    /// Ждёт ли больной лекаря: пока ждёт, сам незнакомого не жуёт.
    pub(crate) fn awaits_healer(&self, o: &Settler) -> bool {
        o.healer.is_some_and(|id| self.person(id).is_some() && self.pleads(o, id))
    }

    /// Пойти к лекарю. Кто крепко верит в своё средство, лечится сам.
    pub(crate) fn weigh_plea(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let Some(id) = s.healer else { return };
        if !Ail::ALL.into_iter().any(|a| self.curable(s, a)) {
            return;
        }
        let lately = s.physic.plea.is_some_and(|p| self.tick < p.at + AGAIN_TICKS);
        let fit = s.carry.is_none() && s.torch == 0 && !self.on_watch(s.id) && !self.is_high();
        if fit && !lately && self.within_call(s, id) {
            options.push((Goal::Complain(id), 0.52 + 0.2 * s.illness() / 100.0));
        }
    }

    /// Рассказал лекарю, что болит. `false` — слушать некому.
    pub(crate) fn complain(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.settlers.iter().position(|o| o.id == id && !o.asleep() && o.spell.is_none()) else {
            return false;
        };
        let now = self.tick;
        self.settlers[i].physic.plea = Some(Plea { to: id, at: now });
        self.settlers[k].speech = Some(("Сейчас что-нибудь найду", now + 40));
        self.stats.pleas += 1;
        let (name, healer) = (self.settlers[i].name, self.settlers[k].name);
        self.log(format!("{name}: просьба о лечении ({healer})"));
        true
    }

    /// Лечение чем-то кончилось, и это видели все.
    pub(crate) fn renown(&mut self, i: usize, c: &Cure, helped: bool) {
        let Some(k) = self.settlers.iter().position(|o| o.id == c.by) else { return };
        let loss = self.law(Law::FameFades);
        let by = match (helped, k == i) {
            (true, true) => SELF_HEALED,
            (true, false) => HEALED,
            (false, true) => -SELF_FAILED * loss,
            (false, false) => -loss,
        };
        self.settlers[k].fame = (self.settlers[k].fame + by).max(0.0);
        if k != i {
            let (me, healer) = (self.settlers[i].id, c.by);
            self.change_regard(me, healer, if helped { (3.0, 6.0, 8.0) } else { (0.0, -3.0, -5.0) });
            self.stats.doctored += 1;
        }
        // Одно лечение кончилось, а болит ещё и другое: второй раз просить не надо, лекарь берётся за следующее.
        let now = self.tick;
        let s = &mut self.settlers[i];
        let more = Ail::ALL.into_iter().any(|a| a != c.ail && s.suffers(a) > 0.0);
        s.physic.plea = s.physic.plea.filter(|p| more && p.to == c.by).map(|p| Plea { at: now, ..p });
    }

    /// Выходил больного: это тоже видят.
    pub(crate) fn renown_of_care(&mut self, k: usize) {
        self.settlers[k].fame += NURSED;
    }

    /// К кому идти лечиться: к тому своему, у кого чаще проходило.
    pub(crate) fn tend_healers(&mut self) {
        if self.settlers.iter().all(|s| s.fame == 0.0 && s.healer.is_none()) {
            return;
        }
        let least = self.law(Law::HealerAt);
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            self.settlers[i].healer = self.guide(s, s.healer, (least, LEAD), |o| o.fame);
        }
        for i in 0..self.settlers.len() {
            let sought = self.patients_of(self.settlers[i].id) > 0;
            let s = &mut self.settlers[i];
            s.heals = sought;
            // Объявляют один раз, хотя ходить могут то к одному, то к другому.
            if sought && !std::mem::replace(&mut s.physic.famed, true) {
                let name = s.name;
                self.stats.healers += 1;
                self.log(format!("{name}: теперь больные идут лечиться сюда"));
            }
        }
    }

    /// Чем лекарь поможет тому, кто попросил: верным, а нет такого — тем, чего ещё не пробовал.
    pub(crate) fn prescribe(&self, s: &Settler, o: &Settler, ail: Ail) -> Option<Remedy> {
        self.trusted(s, o, ail).map(|x| x.0).or_else(|| self.untried(s, ail).map(Remedy::Herb))
    }
}
