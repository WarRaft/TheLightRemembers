//! Шум и тени. Как тени относятся к шуму, решает мир: в одном шум их гонит, в другом зовёт,
//! а в третьем им всё равно.
//!
//! Где шум гонит, тень от него вздрагивает и отбегает. Где зовёт, тени слышат его издалека,
//! сходятся на него и подбираются к самой кромке света. Слышат они дальше людей.
//!
//! Люди этого не знают и судят по тому, что видели с безопасного места: шумели, и тень шарахнулась.
//! Каждый ведёт свой счёт: сколько тень была на виду при шуме и в тишине и что она тогда делала.
//! Вера следует из счёта, и поначалу её легко рождают пара совпадений. Верящий половину того,
//! что вере противоречит, пропускает мимо. Тень шарахается и по своим причинам, обжёгшись,
//! так что верить можно и там, где закона нет.
//!
//! Верящий, что шум гонит, стучит, пока тени рядом, даже в прилив и даже если разбудит спящих.
//! Верящий в обратное при тенях молчит.
//!
//! Правду выясняет любопытный. Он замечает всё, и когда увидел достаточно, сравнивает, во сколько раз
//! чаще тень шарахается или подбирается при шуме. Проверенное знают и те, кто стоял рядом.

use crate::omen::Rite;
use crate::settler::Trait;
use crate::{Goal, Hex, Settler, World, noise};

/// С этой громкости тень шум замечает.
pub(crate) const HEED: f32 = 0.25;
/// Откуда тень видно.
const SIGHT: u32 = 8;
/// Ближе этого тень уже «подобралась».
const CLOSE: u32 = 3;
/// Шумно или тихо, если слышно так.
const LOUD: f32 = 0.2;
const QUIET: f32 = 0.05;
/// Как часто прислушиваются, шумно ли сейчас, пока тень на виду.
const HARK_EVERY: u64 = 10;
/// Сколько тиков с тенью на виду, при шуме и в тишине, нужно проверяющему, и сколько случаев.
const TRIALS: f32 = 600.0;
const CASES: f32 = 6.0;
/// Во сколько раз чаще при шуме тень должна шарахаться или подбираться, чтобы проверяющий признал связь,
/// и в каких пределах разница кажется случайной.
const PROOF: f32 = 1.6;
const NO_LINK: (f32, f32) = (0.75, 1.33);
/// С чем человек приходит к счёту: будто уже видел столько случаев, поровну по времени при шуме и в тишине.
const PRIOR: f32 = 4.0;
/// Столько тьма прибавляет на крошки за тик от каждого громкого, когда тени идут на шум.
const LURE: f32 = 0.1;
/// С этого шум слышен как шум, а не как шаги и вполголоса.
const NOISY: u32 = 4;
/// На сколько шагов дальше людей слышат тени.
const KEEN: u32 = 3;
/// Как часто тень вздрагивает от шума, за тик при шуме над самым ухом, и сколько потом бежит.
const STARTLED: u32 = 40;

/// Как тени относятся к шуму в этом мире.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hark {
    /// Шум их гонит.
    Flee,
    /// Шум их зовёт.
    Draw,
    /// Им всё равно.
    Deaf,
}

impl Hark {
    pub(crate) fn roll(seed: u64) -> Self {
        match noise::hash01(seed ^ 509, 0, 0, 0) {
            x if x < 0.35 => Hark::Flee,
            x if x < 0.6 => Hark::Draw,
            _ => Hark::Deaf,
        }
    }
}

/// Что человек видел за тенями: при шуме и в тишине.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heed {
    pub(crate) loud: Tally,
    pub(crate) quiet: Tally,
}

/// Сколько тиков тень была на виду, сколько раз шарахнулась и сколько подобралась.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tally {
    pub(crate) ticks: f32,
    pub(crate) went: f32,
    pub(crate) came: f32,
}

impl Heed {
    /// Во сколько раз чаще при шуме, чем в тишине, тень шарахается и подбирается.
    /// Пока видено мало, разница кажется меньше, чем есть.
    fn ratios(&self) -> (f32, f32) {
        let (l, q) = (self.loud, self.quiet);
        let total = l.ticks + q.ticks;
        if total == 0.0 {
            return (1.0, 1.0);
        }
        let (lt, qt) = (l.ticks.max(HARK_EVERY as f32), q.ticks.max(HARK_EVERY as f32));
        let ratio = |a: f32, b: f32| ((a + PRIOR * l.ticks / total) / lt) / ((b + PRIOR * q.ticks / total) / qt);
        (ratio(l.went, q.went), ratio(l.came, q.came))
    }
}

impl Settler {
    /// Проверил ли уже, как тени относятся к шуму.
    fn settled_hark(&self) -> bool {
        self.omens.iter().any(|o| matches!(o.rite, Rite::NoiseWards | Rite::NoiseLures) && (o.proven || o.disproved))
    }
}

impl World {
    /// Насколько громко в этом месте и откуда громче всего. Шаги не в счёт, только настоящий шум.
    pub(crate) fn din_at(&self, hex: Hex) -> (f32, Option<Hex>) {
        let awake = self.settlers.iter().filter(|s| !s.asleep() && s.din() >= NOISY);
        awake
            .map(|s| (self.loudness(s.din(), s.pos, hex), Some(s.pos)))
            .fold((0.0, None), |a, b| if b.0 > a.0 { b } else { a })
    }

    /// Насколько тени теперь хочется броситься, если вокруг так шумно.
    pub(crate) fn hark_gain(&self, gain: f32, heard: f32) -> f32 {
        match self.hark {
            Hark::Draw if heard > HEED && gain > 0.0 => gain * (1.0 + heard),
            _ => gain,
        }
    }

    /// Как громко шум доносится до тени. Тени слышат дальше людей.
    pub(crate) fn shade_hears(&self, hex: Hex) -> (f32, Option<Hex>) {
        let awake = self.settlers.iter().filter(|s| !s.asleep() && s.din() >= NOISY);
        awake
            .map(|s| (self.loudness(s.din() + KEEN, s.pos, hex), Some(s.pos)))
            .fold((0.0, None), |a, b| if b.0 > a.0 { b } else { a })
    }

    /// Где шум гонит теней, тень от него вздрагивает и отбегает. Та, что уже бросается, не слышит.
    pub(crate) fn spook(&mut self, k: usize, heard: f32) {
        let shade = &self.shades[k];
        if self.hark != Hark::Flee || heard <= HEED || shade.nerve >= 100.0 || shade.grip.is_some() {
            return;
        }
        if noise::hash01(self.seed ^ 511, self.tick as i64, shade.id as i64, 0)
            < self.odds(crate::odds::Chance::Startle) * heard
        {
            self.shades[k].scare = self.shades[k].scare.max(STARTLED);
        }
    }

    /// Насколько дальше обычного тень держится от людей.
    pub(crate) fn hark_berth(&self, heard: f32) -> u32 {
        if self.hark == Hark::Flee && heard > HEED { 4 } else { 0 }
    }

    /// Куда тянет тень шум, если ей нечем больше заняться.
    pub(crate) fn hark_pull(&self, heard: f32, from: Option<Hex>) -> Option<Hex> {
        from.filter(|_| self.hark == Hark::Draw && heard > HEED)
    }

    /// Где тени идут на шум, громкие у костра зовут их, как тьма, съедающая гексы.
    pub(crate) fn hark_bait(&self) -> f32 {
        if self.hark != Hark::Draw {
            return 0.0;
        }
        LURE * self.settlers.iter().filter(|s| !s.asleep() && s.din() >= 6).count() as f32
    }

    /// Есть ли тень на глазах у этого места.
    pub(crate) fn shade_in_sight(&self, at: Hex) -> bool {
        self.shades.iter().any(|x| x.held.is_none() && !x.hidden() && x.pos.distance(at) <= SIGHT)
    }

    /// Человек замечает яркое: тень шарахнулась прочь или подобралась близко. И помнит, шумели ли тогда.
    /// Шумно ли было, судят по тому, что слышно самим, а не тени.
    pub(crate) fn watch_shade(&mut self, k: usize) {
        let shade = &self.shades[k];
        // Притаившуюся не видно: она для глаз — тень дерева.
        if shade.hidden() {
            return;
        }
        let (pos, fled) = (shade.pos, shade.scare > 0 || shade.burnt);
        // Спокойно смотреть можно только с безопасного места, а не в работе на кромке.
        let looks = self.settlers.iter().enumerate().filter(|(_, s)| !s.asleep() && s.pos.distance(pos) <= SIGHT);
        let near = looks.min_by_key(|(_, s)| (s.pos.distance(pos), s.id)).map(|(i, s)| (i, s.pos.distance(pos)));
        let close = near.is_some_and(|n| n.1 <= CLOSE);
        let (was_fled, was_close) = std::mem::replace(&mut self.shades[k].seen, (fled, close));
        let Some((i, _)) = near.filter(|n| self.is_safe(self.settlers[n.0].pos)) else { return };
        let (went, came) = (fled && !was_fled, close && !was_close && !fled);
        let every = self.tick.is_multiple_of(HARK_EVERY);
        if !went && !came && !every {
            return;
        }
        let heard = self.din_at(self.settlers[i].pos).0;
        if (QUIET..=LOUD).contains(&heard) || self.settlers[i].settled_hark() {
            return;
        }
        if every {
            let heed = &mut self.settlers[i].heed;
            if heard > LOUD { &mut heed.loud } else { &mut heed.quiet }.ticks += HARK_EVERY as f32;
        }
        if went || came {
            self.saw_shade(i, heard > LOUD, went);
        }
    }

    /// Человек видел, как тень шарахнулась или подобралась, при шуме или в тишине, и ведёт этому счёт.
    /// Вера следует из счёта: несколько совпадений поначалу легко её рождают.
    pub(crate) fn saw_shade(&mut self, i: usize, loud: bool, went: bool) {
        let (now, name) = (self.tick, self.settlers[i].name);
        let roll = noise::hash01(self.seed ^ 513, self.tick as i64, self.settlers[i].id as i64, 0);
        let doubt = self.odds(crate::odds::Chance::Doubt);
        let s = &mut self.settlers[i];
        if s.settled_hark() {
            return;
        }
        let was = (s.believes(Rite::NoiseWards), s.believes(Rite::NoiseLures));
        // Верящий половину несходящегося пропускает мимо, а любопытный замечает всё.
        let against = (was.0 && loud != went) || (was.1 && loud == went);
        if against && !s.is(Trait::Curious) && roll < doubt {
            return;
        }
        let tally = if loud { &mut s.heed.loud } else { &mut s.heed.quiet };
        *if went { &mut tally.went } else { &mut tally.came } += 1.0;
        // Верят в то, что видится сильнее: тени разом и бегут от шума, и идут на него — так не бывает.
        let (wards, lures) = s.heed.ratios();
        let (wards, lures) = ((wards - 1.0).max(0.0), (lures - 1.0).max(0.0));
        let (wards, lures) = if wards >= lures { (wards, 0.0) } else { (0.0, lures) };
        for (rite, faith) in [(Rite::NoiseWards, wards), (Rite::NoiseLures, lures)] {
            if faith > 0.0 || s.omens.iter().any(|o| o.rite == rite) {
                s.omen_mut(rite).faith = faith.min(1.0);
            }
        }
        for (rite, said) in [
            (Rite::NoiseWards, "Шумели — и тень шарахнулась!"),
            (Rite::NoiseLures, "Расшумелись — вот она и подобралась"),
        ] {
            let before = if rite == Rite::NoiseWards { was.0 } else { was.1 };
            if self.settlers[i].believes(rite) && !before {
                self.settlers[i].speech = Some((said, now + 50));
                self.log(format!("{name} верит: {}", rite.label()));
                self.stats.omens += 1;
            }
        }
        self.weigh_evidence(i);
    }

    /// Любопытный, когда видел достаточно и того, и другого, решает, есть ли связь.
    /// Если разница ни то ни сё, смотрит дальше.
    fn weigh_evidence(&mut self, i: usize) {
        let s = &self.settlers[i];
        // Раз заподозрив, проверяют до конца, даже если подозрение потом ослабло.
        let hunch = s.omens.iter().any(|o| matches!(o.rite, Rite::NoiseWards | Rite::NoiseLures));
        let (l, q) = (s.heed.loud, s.heed.quiet);
        if !s.is(Trait::Curious) || !hunch || l.ticks < TRIALS || q.ticks < TRIALS {
            return;
        }
        // По одному-двум случаям не судят: нужно видеть, как это повторяется.
        let (wards, lures) = s.heed.ratios();
        let chance = |r: f32| (NO_LINK.0..=NO_LINK.1).contains(&r);
        match () {
            _ if wards >= PROOF && wards >= lures && l.went >= CASES => self.prove(i, Rite::NoiseWards),
            _ if lures >= PROOF && l.came >= CASES => self.prove(i, Rite::NoiseLures),
            _ if l.went + l.came < CASES || q.went + q.came < CASES => {}
            _ if chance(wards) && chance(lures) => self.find_deaf(i),
            _ => {}
        }
    }

    /// Связь подтвердилась.
    fn prove(&mut self, i: usize, rite: Rite) {
        let (pos, name, now) = (self.settlers[i].pos, self.settlers[i].name, self.tick);
        let rival = if rite == Rite::NoiseWards { Rite::NoiseLures } else { Rite::NoiseWards };
        let s = &mut self.settlers[i];
        let o = s.omen_mut(rite);
        (o.proven, o.faith) = (true, 1.0);
        s.omens.retain(|o| o.rite != rival);
        let said = if rite == Rite::NoiseWards {
            "Проверено: шум гонит теней"
        } else {
            "Проверено: на шум тени идут"
        };
        s.speech = Some((said, now + 50));
        self.log(format!("{name}, проверено: {}", rite.proof()));
        self.stats.proven += 1;
        // Проверившему верят: кто рядом, знает это теперь и сам.
        for j in self.hearers(i, pos) {
            let o = &mut self.settlers[j];
            o.omens.retain(|o| o.rite != rival);
            let o = o.omen_mut(rite);
            (o.proven, o.faith) = (true, 1.0);
        }
    }

    /// Теням что шум, что тишина. Проверившему верят и тут.
    fn find_deaf(&mut self, i: usize) {
        let (pos, name, now) = (self.settlers[i].pos, self.settlers[i].name, self.tick);
        let s = &mut self.settlers[i];
        for rite in [Rite::NoiseWards, Rite::NoiseLures] {
            let o = s.omen_mut(rite);
            (o.disproved, o.faith) = (true, 0.0);
        }
        s.speech = Some(("Проверено: теням что шум, что тишина", now + 50));
        self.log(format!("{name}, проверено: {}", Rite::NoiseWards.disproof()));
        self.stats.disproved += 1;
        for j in self.hearers(i, pos) {
            for rite in [Rite::NoiseWards, Rite::NoiseLures] {
                let o = self.settlers[j].omen_mut(rite);
                (o.disproved, o.faith) = (true, 0.0);
            }
        }
    }

    /// Кто рядом не спит и сам ещё не проверял.
    fn hearers(&self, i: usize, pos: Hex) -> Vec<usize> {
        let near = |(j, o): &(usize, &Settler)| *j != i && !o.asleep() && o.pos.distance(pos) <= 4 && !o.settled_hark();
        self.settlers.iter().enumerate().filter(near).map(|(j, _)| j).collect()
    }

    /// Верящий, что шум гонит теней, стучит, пока они рядом. Верящий в обратное молчит.
    pub(crate) fn weigh_ward(&self, i: usize, options: &mut Vec<(Goal, f32)>) -> bool {
        let s = &self.settlers[i];
        if s.asleep() || !self.shade_in_sight(s.pos) {
            return false;
        }
        if s.believes(Rite::NoiseLures) {
            return true;
        }
        let drummer = self.settlers.iter().any(|o| o.id != s.id && o.goal == Goal::Drum && o.drumming().is_some());
        if s.believes(Rite::NoiseWards) && s.carry.is_none() && s.fatigue < 85.0 && !drummer {
            options.push((Goal::Drum, 0.5 + 0.4 * s.faith_in(Rite::NoiseWards)));
            return true;
        }
        false
    }

    /// Взялся стучать против теней.
    pub(crate) fn ward_off(&mut self, i: usize) {
        let s = &self.settlers[i];
        if s.goal == Goal::Drum && s.believes(Rite::NoiseWards) && self.shade_in_sight(s.pos) {
            self.settlers[i].speech = Some(("Стучу — не сунется!", self.tick + 40));
            self.stats.wards += 1;
        }
    }
}
