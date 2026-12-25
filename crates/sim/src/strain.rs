//! Напряжение. Копится долго, снимается сном, близкими и удачей.
//!
//! До срыва доходят редко, и случается он обычно не в самой беде, а когда она
//! отступила. Перед этим видны признаки, и кто-то может подсесть вовремя.

use crate::settler::Trait;
use crate::society::Deed;
use crate::{Goal, Settler, World, noise};

/// С этого места заметно, что человеку тяжело.
pub const TROUBLED: f32 = 60.0;
const LIMIT: f32 = 100.0;
const AFTERMATH: f32 = 42.0;
const COMFORT_AGAIN: u64 = 700;
const FEELING_TICKS: u64 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outburst {
    Cry,
    Rage,
    Silence,
    /// Уйти к самой кромке и сидеть там одному.
    Leave,
}

impl Outburst {
    pub fn label(self) -> &'static str {
        match self {
            Outburst::Cry => "выплакаться",
            Outburst::Rage => "выкричаться",
            Outburst::Silence => "никого не видеть",
            Outburst::Leave => "уйти от всех",
        }
    }

    fn news(self) -> &'static str {
        match self {
            Outburst::Cry => "слёзы, больше нет сил держаться",
            Outburst::Rage => "срыв на крик, накипело",
            Outburst::Silence => "молчание, будто никого вокруг",
            Outburst::Leave => "прочь от всех, к самой кромке",
        }
    }
}

impl Settler {
    /// Выносливость у всех разная, и по лицу её не прочесть.
    pub(crate) fn frailty_now(&self) -> f32 {
        self.frailty()
    }

    fn frailty(&self) -> f32 {
        0.75 + 0.6 * noise::hash01(self.face, 11, 0, 0)
    }
}

impl World {
    pub(crate) fn stress(&mut self, i: usize, by: f32) {
        let s = &mut self.settlers[i];
        s.strain = (s.strain + by * s.frailty()).clamp(0.0, LIMIT);
    }

    pub(crate) fn bear(&mut self, i: usize) {
        self.weather(i);
        let safe = self.is_safe(self.settlers[i].pos);
        let racket = self.annoyance(&self.settlers[i]);
        // Пока опасно, люди держатся: срываются потом.
        let holding = !safe || self.is_high() || self.fire().fuel < 6.0;
        let s = &mut self.settlers[i];
        let over = |need: f32, rate: f32| if need > 85.0 { rate } else { 0.0 };
        let own = |m: &&crate::settler::Moodlet| !crate::spirit::WEATHER.contains(&m.label);
        let sum = |sign: f32| s.moodlets.iter().filter(own).map(|m| (m.value * sign).max(0.0)).sum::<f32>();
        let sore: f32 = s.grudges.iter().map(|g| g.hurt).sum();
        // Сама жизнь у кромки понемногу тянет силы, и это никогда не прекращается.
        let load = 0.006
            + racket
            + over(s.fatigue, 0.022)
            + over(s.hunger, 0.026)
            + over(s.chill, 0.012)
            + over(s.loneliness, 0.008)
            + if safe || s.torch > 0 { 0.0 } else { 0.05 }
            + sum(-1.0) * 0.000_8
            + sore * 0.000_3
            - sum(1.0) * 0.000_05;
        // Чем больше накопилось, тем больше отпускает: до предела доводит только беда за бедой.
        let relief = s.strain * if s.asleep() { 0.001_4 } else { 0.000_32 };
        s.strain = (s.strain + load * s.frailty() - relief).clamp(0.0, LIMIT);
        match s.outburst {
            Some((_, until)) if self.tick >= until => self.recover_from(i),
            None if s.strain >= LIMIT - 1.0 && !holding && !s.asleep() && s.spell.is_none() => self.burst(i),
            _ => {}
        }
    }

    pub(crate) fn burst(&mut self, i: usize) {
        let s = &self.settlers[i];
        let roll = noise::hash01(self.seed ^ 101, s.id as i64, self.tick as i64, 0);
        // Уйти тянет того, кому одиноко и среди людей.
        let leave = self.odds(crate::odds::Chance::Leave) * (0.5 + s.loneliness / 100.0);
        let kind = match () {
            _ if roll < leave => Outburst::Leave,
            _ if s.is(Trait::Grumpy) || s.is(Trait::Brave) => Outburst::Rage,
            _ if s.is(Trait::Kind) || s.is(Trait::Chatty) => Outburst::Cry,
            _ => Outburst::Silence,
        };
        self.rethink(i);
        let s = &mut self.settlers[i];
        s.outburst = Some((kind, self.tick + 320));
        (s.side, s.listening) = (None, None);
        self.stats.outbursts += 1;
        self.log(format!("{}: {}", self.settlers[i].name, kind.news()));
        if kind == Outburst::Rage {
            let s = &self.settlers[i];
            let near = |o: &&Settler| o.id != s.id && !o.asleep() && o.pos.distance(s.pos) <= 4;
            let near: Vec<u32> = self.settlers.iter().filter(near).map(|o| o.id).collect();
            for id in near {
                self.deed(i, Deed::Shout, Some(id));
            }
        }
    }

    fn recover_from(&mut self, i: usize) {
        let until = self.tick + FEELING_TICKS;
        let s = &mut self.settlers[i];
        let shame = match s.outburst.take() {
            Some((Outburst::Rage, _)) => ("стыд за крик", -6.0),
            _ => ("опустошённость", -4.0),
        };
        s.strain = s.strain.min(AFTERMATH);
        s.feel(shame, until);
        self.rethink(i);
    }

    /// Чужую беду замечают: подсаживаются, приносят поесть.
    pub(crate) fn weigh_care(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Comfort(_) | Goal::Feed(_) = s.goal {
            return options.push((s.goal, 0.8));
        }
        let kind = if s.is(Trait::Kind) { 0.2 } else { 0.0 };
        for o in self.settlers.iter().filter(|o| o.id != s.id && !o.asleep() && self.is_safe(o.pos)) {
            let regard = self.regard(s.id, o.id);
            let warmth = kind + regard.liking / 400.0 + regard.trust / 400.0;
            let taken = |goal: Goal| self.settlers.iter().any(|x| x.id != s.id && x.goal == goal);
            let alone = o.comforted_at.is_none_or(|at| self.tick - at > COMFORT_AGAIN);
            let heavy = o.strain > TROUBLED || o.outburst.is_some();
            if heavy && alone && s.outburst.is_none() && !self.avoids(s, o.id) && !taken(Goal::Comfort(o.id)) {
                options.push((Goal::Comfort(o.id), 0.5 + warmth + if o.outburst.is_some() { 0.2 } else { 0.0 }));
            }
            let weak = o.hunger > 70.0 && (o.health < 70.0 || o.outburst.is_some() || o.strain > TROUBLED);
            // Больного кормят, не дожидаясь, пока оголодает.
            let weak = weak || o.ailing() && o.hunger > 45.0 && (o.goal.leisurely() || o.sapped.is_some());
            if weak
                && s.hunger < 60.0
                && self.treat_for(s, o, false).is_some()
                && !taken(Goal::Feed(o.id))
                && o.goal != Goal::Eat
            {
                // В беде кормят и тех, кого не любят.
                let urgent = if o.sapped.is_some() { 0.15 } else { 0.0 };
                options.push((Goal::Feed(o.id), 0.7 + kind + urgent));
            }
        }
    }

    pub(crate) fn comfort(&mut self, i: usize, j: usize, start: u64) {
        let (me, id) = (self.settlers[i].id, self.settlers[j].id);
        let trust = self.regard(id, me).trust;
        let open = noise::hash01(self.seed ^ 103, me as i64, id as i64, start as i64)
            < self.odds(crate::odds::Chance::OpenUp) + trust / 150.0;
        let now = self.tick;
        let o = &mut self.settlers[j];
        o.comforted_at = Some(now);
        o.strain = (o.strain - if open { 24.0 } else { 6.0 }).max(0.0);
        if !open {
            o.speech = Some(("Не сейчас… но спасибо", now + 30));
            return;
        }
        o.loneliness = (o.loneliness - 40.0).max(0.0);
        o.feel(("кто-то рядом", 10.0), now + FEELING_TICKS);
        if o.outburst.is_some() {
            self.recover_from(j);
        }
        self.deed(i, Deed::Comfort, Some(id));
        self.stats.comforted += 1;
        self.log(format!("{} рядом, когда тяжело ({})", self.settlers[i].name, self.settlers[j].name));
    }
}
