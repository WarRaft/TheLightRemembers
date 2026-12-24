//! Барабан. Кто складно стучал по горшку, тот однажды примерит на него мех.
//!
//! Горшок для этого нужен второй: единственный варит еду. Мех берёт тот, кто сам уже в плаще.
//! Барабан один на всех, гудит громче всего остального, а кожа на нём со временем лопается.
//! Горшок при этом цел, и натянуть можно новую.

use crate::act::ROPE_FIBER;
use crate::clay::Crock;
use crate::craft::{Aspect, Craft};
use crate::lore::{Thing, Tool, Truth};
use crate::settler::Wear;
use crate::{Goal, Item, Settler, World};

/// Натянутая на горшок кожа.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drum {
    body: Crock,
    /// Сколько раз по нему уже стучали.
    played: u32,
}

impl World {
    /// Износ кожи от 0 до 1, из какой глины горшок и блестит ли он.
    pub fn drum(&self) -> Option<(f32, u8, bool)> {
        self.yard.drum.map(|d| (d.played as f32 / self.skin_lasts() as f32, d.body.grade, d.body.glazed))
    }

    /// Сколько раз можно постучать, пока кожа не лопнет.
    fn skin_lasts(&self) -> u32 {
        crate::odds::Law::DrumSkin.whole(self.seed, 0)
    }

    /// Найдётся ли мех. Кто сам в плаще, возьмёт и последний, а остальным сперва нужно одеться.
    fn spare_pelt(&self, s: &Settler) -> bool {
        self.stock(Item::Pelt) >= if s.wears(Wear::Cloak).is_some() { 1 } else { 3 }
    }

    /// Горшок уже ждёт, а натянуть на него нечего.
    pub(crate) fn wants_hide(&self) -> bool {
        let ready = self.yard.drum.is_none() && self.second_crock().is_some() && self.stock(Item::Pelt) == 0;
        ready && self.settlers.iter().any(|s| self.fancies_drum(s))
    }

    /// Приходила ли человеку в голову такая мысль: слушал стук по горшку или знает о барабане.
    fn fancies_drum(&self, s: &Settler) -> bool {
        s.holds(Truth::Drum) || s.holds(Truth::Beat) && s.tapped
    }

    /// Нужен ли кому-нибудь второй горшок.
    pub(crate) fn wants_shell(&self) -> bool {
        let idle = self.yard.drum.is_none() && self.second_crock().is_none() && self.crock().is_some();
        idle && self.settlers.iter().any(|s| self.fancies_drum(s))
    }

    pub(crate) fn weigh_drum(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if s.goal == Goal::Stretch {
            return options.push((s.goal, 0.6));
        }
        let rope =
            s.has_rope || s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.stock(Item::Fiber) >= ROPE_FIBER;
        let parts = rope && self.second_crock().is_some() && self.spare_pelt(s);
        let rival = self.others_after(i, |g| g == Goal::Stretch) > 0.0;
        if !parts || rival || s.carry.is_some() || self.is_high() {
            return;
        }
        if !self.fancies_drum(s) || !self.makes(s, Craft::Drumming) {
            return;
        }
        let eager = if s.holds(Truth::Drum) { Some(0.40) } else { self.urge(s, Craft::Drumming) };
        options.extend(eager.map(|e| (Goal::Stretch, e)));
    }

    /// Натянуть мех на горшок. Верёвку режут в любом случае, а мех пропадает, только если его сожгли или порвали.
    pub(crate) fn stretch(&mut self, i: usize) -> bool {
        let s = &self.settlers[i];
        let held = s.carried(Item::Pelt);
        if !s.has_rope || held == 0 || self.second_crock().is_none() || self.yard.drum.is_some() {
            return false;
        }
        let ways = [self.hunch_at(i, Aspect::Hide), self.hunch_at(i, Aspect::Tension)];
        let made = self.outcome(i, Craft::Drumming, &ways);
        let ruined = ways.into_iter().find(|&w| w != 0) == Some(2);
        let s = &mut self.settlers[i];
        s.has_rope = false;
        if made || ruined {
            s.carry = (held > 1).then_some((Item::Pelt, held - 1));
        }
        if !made {
            return false;
        }
        self.yard.drum = self.take_spare().map(|body| Drum { body, played: 0 });
        self.stats.drums += 1;
        let (name, first) = (self.settlers[i].name, !self.settlers[i].holds(Truth::Drum));
        self.settlers[i].speech = Some(("Слышите, как гудит?", self.tick + 50));
        self.witness(i, Truth::Drum);
        if !first {
            self.log(format!("{name}: барабан готов"));
        }
        true
    }

    /// Каждый раз кожа слабеет.
    pub(crate) fn wear_drum(&mut self) {
        let lasts = self.skin_lasts();
        let Some(drum) = &mut self.yard.drum else { return };
        drum.played += 1;
        if drum.played >= lasts {
            let body = drum.body;
            self.yard.drum = None;
            self.put_spare(body);
            self.log("Кожа на барабане лопнула, горшок цел".into());
        }
    }
}
