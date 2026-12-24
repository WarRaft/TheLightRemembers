//! Спор о вере. Один твёрдо знает, что дух добрый, другой — что злой, и оба судят по тому, что пережили сами.
//!
//! Переубедить друг друга словами они не могут, поэтому спорят: за разговором и над каждым знаком.
//! Споры копятся и понемногу забываются. Когда их слишком много, тот, чьей веры здесь не больше половины, уходит
//! к другому огню, и у того огня будет свой знахарь и свой обряд. Как уходят, решает `rift.rs`.
//!
//! Мирит их только сам дух: стоит одному из двоих усомниться, и спорить больше не о чем.

use crate::odds::Law;
use crate::settler::Trait;
use crate::summons::SURE;
use crate::{Settler, World};

/// Сколько тиков после спора к нему не возвращаются.
const BREATHER: u64 = 500;
/// Споры слабее этого уже забыты.
const FORGOTTEN: f32 = 0.05;
const FEELING_TICKS: u64 = 1_500;

/// Сколько раз спорили с этим человеком о духе, считая, что старое забывается.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dispute {
    pub with: u32,
    pub heat: f32,
    /// Когда спорили последний раз.
    at: u64,
}

impl Settler {
    /// Твёрдо ли уверен, что дух добрый или что злой.
    pub(crate) fn spirit_is_good(&self) -> Option<bool> {
        self.esteem.filter(|e| e.abs() >= SURE).map(|e| e > 0.0)
    }

    /// Верят ли эти двое в прямо противоположное.
    pub(crate) fn opposes(&self, o: &Settler) -> bool {
        matches!((self.spirit_is_good(), o.spirit_is_good()), (Some(a), Some(b)) if a != b)
    }

    pub(crate) fn dispute_heat(&self, id: u32) -> f32 {
        self.disputes.iter().find(|d| d.with == id).map_or(0.0, |d| d.heat)
    }

    fn remember_dispute(&mut self, with: u32, at: u64) {
        match self.disputes.iter_mut().find(|d| d.with == with) {
            Some(d) => (d.heat, d.at) = (d.heat + 1.0, at),
            None => self.disputes.push(Dispute { with, heat: 1.0, at }),
        }
    }
}

impl World {
    /// Поспорить о духе, если верят в разное. `false` — спорить не о чем.
    pub(crate) fn argue(&mut self, i: usize, j: usize) -> bool {
        let (a, b, now) = (&self.settlers[i], &self.settlers[j], self.tick);
        if !a.opposes(b) {
            return false;
        }
        let (ids, names) = ((a.id, b.id), (a.name, b.name));
        if a.disputes.iter().any(|d| d.with == ids.1 && now < d.at + BREATHER) {
            return true;
        }
        for (k, other) in [(i, ids.1), (j, ids.0)] {
            let s = &mut self.settlers[k];
            s.remember_dispute(other, now);
            s.feel(("спор о духе", -2.0), now + FEELING_TICKS);
            let line = match s.spirit_is_good() {
                Some(true) => "Дух нас хранит, как ты не видишь!",
                _ => "Он нас погубит, а ты ему веришь!",
            };
            s.speech = Some((line, now + 60));
        }
        self.change_bond(ids.0, ids.1, -2.0);
        self.stats.disputes += 1;
        self.log(format!("{} и {} спорят, добрый ли дух", names.0, names.1));
        // О своём огне задумывается тот, кому первому стало невмоготу.
        self.muse_on_rift(i);
        self.muse_on_rift(j);
        true
    }

    /// Сколько споров этот человек стерпит от того.
    fn patience_for(&self, s: &Settler, o: &Settler) -> f32 {
        let nature = 1.0 + 0.2 * (s.is(Trait::Kind) as i32 - s.is(Trait::Grumpy) as i32) as f32;
        self.law(Law::SchismAt) * nature + self.bond(s.id, o.id).max(0.0) / 40.0
    }

    /// Больше ли здесь тех, кто верит в обратное, или хотя бы столько же.
    fn outnumbered(&self, s: &Settler) -> bool {
        let kin = || self.settlers.iter().filter(|o| o.hearth == s.hearth && o.guest.is_none());
        let against = kin().filter(|o| s.opposes(o)).count();
        against >= kin().filter(|o| o.spirit_is_good() == s.spirit_is_good()).count()
    }

    /// С кем у одного огня не ужиться из-за веры.
    pub(crate) fn heretic(&self, s: &Settler) -> Option<u32> {
        s.spirit_is_good()?;
        let kin = self.settlers.iter().filter(|o| o.id != s.id && o.hearth == s.hearth && o.guest.is_none());
        let sick = kin.filter(|o| s.opposes(o) && s.dispute_heat(o.id) >= self.patience_for(s, o));
        let worst = sick.max_by(|a, b| s.dispute_heat(a.id).total_cmp(&s.dispute_heat(b.id)))?;
        self.outnumbered(s).then_some(worst.id)
    }

    /// Тянет ли к тому огню вера: там свои, а здесь спорят и до ухода уже недалеко.
    pub(crate) fn kindred_at(&self, s: &Settler, fire: crate::Hex) -> bool {
        let there = || self.settlers.iter().filter(|o| o.hearth == fire && o.guest.is_none());
        let here = || self.settlers.iter().filter(|o| o.hearth == s.hearth);
        s.spirit_is_good().is_some()
            && there().any(|o| o.spirit_is_good() == s.spirit_is_good())
            && !there().any(|o| s.opposes(o))
            && here().any(|o| s.opposes(o) && s.dispute_heat(o.id) >= 0.5 * self.patience_for(s, o))
            && self.outnumbered(s)
    }

    /// С кем спорит о духе чаще всего.
    pub fn at_odds(&self, s: &Settler) -> Option<&'static str> {
        let live = s.disputes.iter().filter(|d| self.person(d.with).is_some_and(|o| s.opposes(o)));
        self.name_of(live.max_by(|a, b| a.heat.total_cmp(&b.heat))?.with)
    }

    /// Старые споры забываются.
    pub(crate) fn cool_disputes(&mut self) {
        let fades = 0.5f32.powf(1.0 / self.law(Law::SoreFades));
        for s in self.settlers.iter_mut().filter(|s| !s.disputes.is_empty()) {
            s.disputes.iter_mut().for_each(|d| d.heat *= fades);
            s.disputes.retain(|d| d.heat >= FORGOTTEN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camp::tests::{camped, woodland};
    use crate::{Goal, Hex, Tide};

    /// Первый боится духа, остальные в него верят, и споров было столько.
    fn torn(heat: f32) -> World {
        let mut world = woodland();
        world.regards.clear();
        world.tick = 50_000;
        for (k, s) in world.settlers.iter_mut().enumerate() {
            s.esteem = Some(if k == 0 { -0.6 } else { 0.6 });
            (s.pos, s.torch, s.carry) = (Hex::new(1, 0), 0, None);
            (s.grudges, s.traits) = (Vec::new(), [Trait::Chatty, Trait::Careful]);
        }
        let (a, b) = (world.settlers[0].id, world.settlers[1].id);
        world.settlers[0].disputes = vec![Dispute { with: b, heat, at: 0 }];
        world.settlers[1].disputes = vec![Dispute { with: a, heat, at: 0 }];
        world
    }

    #[test]
    fn the_sure_argue_instead_of_agreeing() {
        let mut world = torn(0.0);
        world.tell_of_spirit(0, 1);
        assert_eq!(world.settlers[0].esteem, Some(-0.6), "словами не переубедить");
        let id = world.settlers[1].id;
        assert!(world.settlers[0].dispute_heat(id) == 1.0 && world.stats.disputes == 1);
        // Сразу к спору не возвращаются.
        world.tell_of_spirit(1, 0);
        assert_eq!(world.stats.disputes, 1);
        // А неуверенный по-прежнему прислушивается.
        world.settlers[0].esteem = Some(-0.1);
        world.tell_of_spirit(0, 1);
        assert!(world.settlers[0].esteem > Some(-0.1));
    }

    #[test]
    fn only_the_minority_leaves_and_only_when_fed_up() {
        let world = torn(9.0);
        assert_eq!(world.unbearable(&world.settlers[0]), Some(world.settlers[1].id));
        assert_eq!(world.unbearable(&world.settlers[1]), None, "верящих здесь больше");
        let world = torn(1.0);
        assert_eq!(world.unbearable(&world.settlers[0]), None, "один спор ещё терпят");
    }

    #[test]
    fn faith_parts_people_and_a_change_of_heart_brings_them_back() {
        let mut world = torn(9.0);
        // Уже в лесу, с огнём и дровами.
        let ready = woodland().settlers[0].clone();
        let s = &mut world.settlers[0];
        (s.pos, s.torch, s.carry) = (ready.pos, ready.torch, ready.carry);
        let hex = world.camp_site(&world.settlers[0]).expect("место есть");
        assert!(world.found(0, hex));
        assert!(world.stats.rifts == 1 && world.settlers[0].schism && world.settlers[0].left.is_some());
        assert!(!world.mended(&world.settlers[0]) && world.estranged(&world.settlers[0]).is_some());
        // Дух показал себя иначе, и делить больше нечего.
        world.settlers[0].esteem = Some(0.0);
        assert!(world.mended(&world.settlers[0]));
        assert!(world.arrive(0, Hex::ORIGIN));
        assert!(world.stats.reunions == 1 && !world.settlers[0].schism && world.settlers[0].disputes.is_empty());
    }

    #[test]
    fn whoever_shares_the_faith_follows_to_the_other_fire() {
        let (mut world, hex) = camped();
        world.regards.clear();
        world.tick = 50_000;
        world.sea.tide = Tide::Calm;
        for s in &mut world.settlers {
            s.esteem = Some(if s.hearth == hex { -0.6 } else { 0.6 });
        }
        world.settlers[2].esteem = Some(-0.6);
        assert!(!world.kindred_at(&world.settlers[2], hex), "пока не спорили, и дома хорошо");
        let foe = world.settlers.iter().position(|s| s.hearth != hex && s.spirit_is_good() == Some(true)).unwrap();
        for _ in 0..4 {
            world.tick += BREATHER;
            assert!(world.argue(2, foe));
        }
        assert!(world.kindred_at(&world.settlers[2], hex));
        let mut options = Vec::new();
        let s = &mut world.settlers[2];
        (s.health, s.hunger, s.fatigue, s.carry, s.moved_at) = (100.0, 10.0, 10.0, None, 0);
        world.weigh_move(2, &mut options);
        assert!(options.iter().any(|o| o.0 == Goal::Move(hex)));
    }

    #[test]
    fn old_disputes_are_forgotten() {
        let mut world = torn(1.0);
        for _ in 0..100 {
            world.cool_disputes();
        }
        let id = world.settlers[1].id;
        assert!(world.settlers[0].dispute_heat(id) < 1.0);
    }
}
