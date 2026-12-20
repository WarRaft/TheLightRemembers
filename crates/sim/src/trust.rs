//! Кто что умеет. В чужую голову не заглянуть: о мастере узнают, увидев его за делом, услышав
//! от других или спросив. Кто сам не умеет, но знает умельца, за дело не берётся. Кто умельца
//! не знает, спрашивает вслух, а если не умеет никто, пробует сам. Так появляются специалисты.

use crate::craft::Craft;
use crate::lore::Source;
use crate::plan::Into;
use crate::{Action, Cut, Item, Matter, Settler, World, noise};

/// На сколько гексов слышен вопрос.
const EARSHOT: u32 = 6;
/// Сколько тиков длятся вопрос и ответы.
pub(crate) const INQUIRE_TICKS: u32 = 36;

/// «Он умеет»: что человек думает о другом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trust {
    pub craft: Craft,
    pub who: u32,
    /// Когда в этом последний раз убедились. С чужих слов время прежнее, чтобы слух не жил вечно.
    pub(crate) at: u64,
}

impl Action {
    /// Какое ремесло нужно, чтобы это вышло.
    pub(crate) fn craft(self) -> Option<Craft> {
        Some(match self {
            // Насаживают лезвие всегда себе, и ждать с ним некого.
            Action::Bind => Craft::Binding,
            Action::Whittle => Craft::Wedging,
            Action::Stretch => Craft::Drumming,
            Action::Forge => Craft::Smithing,
            Action::Harden => Craft::Pottery,
            Action::Lamp => Craft::Lampwork,
            Action::Put(Item::Cube(Matter::Brick), _, Into::Kiln(_)) => Craft::Masonry,
            Action::Unearth(_) | Action::Put(Item::Wood(Cut::Stick | Cut::Billet), _, Into::Mound(_)) => {
                Craft::Charring
            }
            Action::TakeDown(_) | Action::Put(Item::Fruit(_), _, Into::Rack) => Craft::Drying,
            Action::Broach(_) | Action::Put(Item::Fruit(_), _, Into::Vat) => Craft::Brewing,
            _ => return None,
        })
    }
}

impl Settler {
    /// Сколько тиков помнят, что кто-то умелец.
    fn faith(&self) -> u64 {
        9_000 + (9_000.0 * noise::hash01(self.face, 23, 0, 0)) as u64
    }

    /// Сколько тиков не переспрашивают.
    fn patience(&self) -> u64 {
        2_000 + (3_000.0 * noise::hash01(self.face, 29, 0, 0)) as u64
    }

    pub(crate) fn rely(&mut self, craft: Craft, who: u32, at: u64) {
        if who == self.id {
            return;
        }
        match self.trusts.iter_mut().find(|t| t.craft == craft && t.who == who) {
            Some(t) => t.at = t.at.max(at),
            None => self.trusts.push(Trust { craft, who, at }),
        }
    }
}

impl World {
    /// Кого этот человек считает умельцем.
    pub fn artisan(&self, s: &Settler, craft: Craft) -> Option<u32> {
        let fresh = |t: &&Trust| t.craft == craft && self.tick < t.at + s.faith() && self.person(t.who).is_some();
        s.trusts.iter().filter(fresh).max_by_key(|t| t.at).map(|t| t.who)
    }

    /// Браться ли самому: да, если умеет или не знает никого, кто умел бы.
    pub(crate) fn makes(&self, s: &Settler, craft: Craft) -> bool {
        s.master_of(craft) || self.artisan(s, craft).is_none()
    }

    /// Пора ли спросить, прежде чем браться за незнакомое.
    pub(crate) fn should_ask(&self, s: &Settler, craft: Craft) -> bool {
        !s.master_of(craft) && !s.asked.iter().any(|a| a.0 == craft && self.tick < a.1 + s.patience())
    }

    /// Кто услышит вопрос и сможет ответить.
    pub(crate) fn within_earshot(&self, i: usize) -> Vec<usize> {
        let pos = self.settlers[i].pos;
        let hears =
            |o: &Settler| !o.asleep() && o.spell.is_none() && o.outburst.is_none() && o.pos.distance(pos) <= EARSHOT;
        (0..self.settlers.len()).filter(|&j| j != i && hears(&self.settlers[j])).collect()
    }

    /// Ответы звучат, пока вопрос ещё висит в воздухе.
    pub(crate) fn reply_all(&mut self, i: usize, craft: Craft) {
        let until = self.tick + INQUIRE_TICKS as u64;
        for j in self.within_earshot(i) {
            let o = &self.settlers[j];
            let line = if o.master_of(craft) {
                "Я умею!"
            } else if self.artisan(o, craft).is_some_and(|who| who != self.settlers[i].id) {
                "Есть у нас умелец!"
            } else if o.stung_by(craft) {
                "Было дело, не вышло…"
            } else {
                continue;
            };
            self.settlers[j].speech = Some((line, until));
        }
    }

    /// Вопрос задан и выслушан. Возвращает, браться ли теперь самому.
    pub(crate) fn inquire(&mut self, i: usize, craft: Craft) -> bool {
        let now = self.tick;
        let near = self.within_earshot(i);
        if near.is_empty() {
            return self.makes(&self.settlers[i], craft);
        }
        let circle: Vec<usize> = near.iter().copied().chain([i]).collect();
        let able = |w: &World, j: usize| w.settlers[j].master_of(craft);
        let humble: Vec<u32> = circle.iter().filter(|&&j| !able(self, j)).map(|&j| self.settlers[j].id).collect();
        // Каждый называет себя или того, кого считает умельцем.
        let mut named = Vec::new();
        for &j in &near {
            let o = &self.settlers[j];
            if able(self, j) {
                named.push((o.id, now));
            } else {
                let known = o.trusts.iter().filter(|t| t.craft == craft && now < t.at + o.faith());
                named.extend(known.map(|t| (t.who, t.at)));
            }
        }
        // Кто сам здесь и говорит, что не умеет или забыл, тому больше не приписывают.
        named.retain(|n| !humble.contains(&n.0));
        for &j in &circle {
            let s = &mut self.settlers[j];
            s.trusts.retain(|t| t.craft != craft || !humble.contains(&t.who));
            for &(who, at) in &named {
                s.rely(craft, who, at);
            }
        }
        // Неудачами делятся: чего не делать, расскажет каждый, кто обжёгся сам.
        let mut heard = Vec::new();
        for &j in near.iter().filter(|&&j| !able(self, j)) {
            let o = &self.settlers[j];
            let wrong = o.knacks.iter().filter(|k| craft.aspects().contains(&k.aspect) && !k.right());
            heard.extend(wrong.map(|k| (k.aspect, k.choice, o.id)));
        }
        let s = &mut self.settlers[i];
        for (aspect, choice, from) in heard {
            if !s.knacks.iter().any(|k| k.aspect == aspect && k.choice == choice) {
                s.retain(aspect, choice, Source::Told(from), now, false);
            }
        }
        s.asked.retain(|a| a.0 != craft);
        s.asked.push((craft, now));
        self.stats.asked += 1;
        let s = &self.settlers[i];
        match self.artisan(s, craft).and_then(|who| self.name_of(who)) {
            Some(who) if !s.master_of(craft) => {
                self.log(format!("{} узнаёт, что {who} умеет {}", s.name, craft.label().to_lowercase()));
                self.stats.deferred += 1;
                self.settlers[i].speech = Some(("Вот кому и делать", now + 30));
                false
            }
            _ => {
                self.settlers[i].speech = Some(("Что ж, попробую", now + 30));
                true
            }
        }
    }

    /// О каком умельце первый может рассказать второму, в том числе о себе.
    pub(crate) fn artisan_for(&self, from: &Settler, to: &Settler) -> Option<Trust> {
        Craft::ALL.into_iter().find_map(|craft| {
            if to.master_of(craft) || self.artisan(to, craft).is_some() {
                return None;
            }
            if from.master_of(craft) {
                return Some(Trust { craft, who: from.id, at: self.tick });
            }
            let who = self.artisan(from, craft).filter(|&who| who != to.id)?;
            from.trusts.iter().find(|t| t.craft == craft && t.who == who).copied()
        })
    }

    pub(crate) fn recommend(&mut self, to: usize, trust: Trust) {
        self.settlers[to].rely(trust.craft, trust.who, trust.at);
        self.stats.taught += 1;
    }
}
