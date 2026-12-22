//! Суеверия. Связь показалась, а её нет.
//!
//! Сколько плодов даст куст, решает случай. Но если при посадке напевали, а куст уродил щедро,
//! кажется, что помогла песня. Ещё раз совпало — и человек уже верит. Верящий замечает то, что
//! подтверждает: пели, а уродилось мало — «мало пел»; не пели и уродилось мало — «вот и не родит».
//!
//! Вера стоит времени: при каждой посадке поют целую песню. Её перенимают, глядя на поющих.
//! Разубедить может только опыт: любопытный сажает то с песней, то без и сравнивает.

use crate::fruit::Size;
use crate::reckon::SONG_BARS;
use crate::rhythm::BAR;
use crate::settler::Trait;
use crate::{Settler, World, noise};

/// Сколько поёт верящий, прежде чем посадить.
pub(crate) const SOWING_SONG: u32 = SONG_BARS * BAR;
/// С этого верят и поступают по вере, а слабее — лишь подозревают.
pub(crate) const BELIEF: f32 = 0.5;
pub(crate) const HUNCH: f32 = 0.2;
const FEELING_TICKS: u64 = 1_500;

/// Обряд, в силу которого верят.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rite {
    SowingSong,
    /// Шум гонит теней.
    NoiseWards,
    /// Шум зовёт теней.
    NoiseLures,
    /// Вода держит теней.
    WaterHolds,
}

impl Rite {
    pub fn label(self) -> &'static str {
        match self {
            Rite::SowingSong => "песня при посадке растит урожай",
            Rite::NoiseWards => "шум гонит теней",
            Rite::NoiseLures => "шум зовёт теней",
            Rite::WaterHolds => "вода держит теней",
        }
    }

    pub fn disproof(self) -> &'static str {
        match self {
            Rite::SowingSong => "без песни родит так же",
            Rite::NoiseWards | Rite::NoiseLures => "теням что шум, что тишина",
            Rite::WaterHolds => "тени идут и по воде",
        }
    }

    /// Что знает тот, кто проверил и убедился.
    pub fn proof(self) -> &'static str {
        match self {
            Rite::SowingSong => "песня растит урожай",
            Rite::NoiseWards => "шум и правда гонит теней",
            Rite::NoiseLures => "на шум тени и правда идут",
            Rite::WaterHolds => "в воду тени не идут",
        }
    }
}

/// Вера в обряд и то, что человек сам видел.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Omen {
    pub rite: Rite,
    /// 0..1: от смутной догадки до твёрдой веры.
    pub faith: f32,
    /// Проверено и не подтвердилось.
    pub disproved: bool,
    /// Проверено и подтвердилось.
    pub proven: bool,
    /// Урожаи с песней и без: сумма щедрости и сколько раз. У веры в воду здесь только число случаев.
    pub(crate) sung: (f32, u32),
    pub(crate) plain: (f32, u32),
}

/// Насколько щедро уродил куст, 0..1, если это видно по числу плодов.
pub(crate) fn bounty(size: Size, count: u32) -> Option<f32> {
    let (few, many) = match size {
        Size::Small => (4.0, 10.0),
        Size::Plain => (2.0, 5.0),
        // У крупных плодов на кусте всегда один-два, разницы не видно.
        Size::Big => return None,
    };
    Some(((count as f32 - few) / (many - few - 1.0)).clamp(0.0, 1.0))
}

impl Settler {
    pub(crate) fn omen(&self, rite: Rite) -> Option<&Omen> {
        self.omens.iter().find(|o| o.rite == rite)
    }

    /// Насколько верит в обряд. Проверенное и опровергнутое не в счёт.
    pub fn faith_in(&self, rite: Rite) -> f32 {
        self.omen(rite).filter(|o| !o.disproved).map_or(0.0, |o| o.faith)
    }

    pub fn believes(&self, rite: Rite) -> bool {
        self.faith_in(rite) > BELIEF
    }

    /// Что думает об обрядах: верит, подозревает или проверил.
    pub fn superstitions(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.omens.iter().filter_map(|o| match () {
            _ if o.proven => Some(("Проверено", o.rite.proof())),
            // Что шум теней не зовёт, ясно и так, если теням он вообще безразличен.
            _ if o.disproved && o.rite == Rite::NoiseLures => None,
            _ if o.disproved => Some(("Проверено", o.rite.disproof())),
            _ if o.faith > BELIEF => Some(("Верит", o.rite.label())),
            _ if o.faith > HUNCH => Some(("Подозревает", o.rite.label())),
            _ => None,
        })
    }

    pub(crate) fn omen_mut(&mut self, rite: Rite) -> &mut Omen {
        if let Some(k) = self.omens.iter().position(|o| o.rite == rite) {
            return &mut self.omens[k];
        }
        self.omens.push(Omen { rite, faith: 0.0, disproved: false, proven: false, sung: (0.0, 0), plain: (0.0, 0) });
        self.omens.last_mut().expect("только что добавлено")
    }

    /// Любопытный, если подозревает, проверяет: сажает то с песней, то без.
    fn testing(&self, rite: Rite) -> bool {
        self.is(Trait::Curious) && self.omen(rite).is_some_and(|o| !o.disproved && o.faith > HUNCH)
    }
}

impl World {
    /// Будет ли петь, сажая. Верящий поёт непременно, проверяющий через раз, а иной просто так.
    pub(crate) fn sows_singing(&self, i: usize) -> bool {
        let s = &self.settlers[i];
        if s.song.is_none() {
            return false;
        }
        if s.testing(Rite::SowingSong) {
            let o = s.omen(Rite::SowingSong).expect("проверяет — значит, есть");
            return o.sung.1 <= o.plain.1;
        }
        if s.believes(Rite::SowingSong) {
            return true;
        }
        noise::hash01(self.seed ^ 503, s.id as i64, self.tick as i64, 0)
            < self.odds(crate::odds::Chance::SowSong) * (0.43 + s.musical())
    }

    /// Сколько тиков займёт посадка: верящий сперва поёт.
    pub(crate) fn sowing_ticks(&self, i: usize, plain: u32) -> u32 {
        let s = &self.settlers[i];
        if s.believes(Rite::SowingSong) && !s.testing(Rite::SowingSong) && s.sowing_sung {
            plain + SOWING_SONG
        } else {
            plain
        }
    }

    /// Посажено: кто видел, как поют над посадкой, начинает подозревать, что не зря.
    pub(crate) fn sown_with(&mut self, i: usize, sung: bool) {
        let (pos, now) = (self.settlers[i].pos, self.tick);
        let s = &mut self.settlers[i];
        if !sung && s.believes(Rite::SowingSong) {
            s.feel(("посажено без песни", -2.0), now + FEELING_TICKS);
        }
        if !sung || !s.believes(Rite::SowingSong) {
            return;
        }
        for j in 0..self.settlers.len() {
            let o = &mut self.settlers[j];
            if j != i && !o.asleep() && o.pos.distance(pos) <= 3 && o.omen(Rite::SowingSong).is_none() {
                o.omen_mut(Rite::SowingSong).faith = 0.3;
            }
        }
    }

    /// Посаженный куст уродил. Посадивший сравнивает с тем, пели ли тогда.
    pub(crate) fn ripened(&mut self, by: u32, sung: bool, bounty: f32) {
        let Some(i) = self.settlers.iter().position(|s| s.id == by) else { return };
        let (now, name) = (self.tick, self.settlers[i].name);
        let s = &mut self.settlers[i];
        let known = s.omen(Rite::SowingSong).is_some_and(|o| !o.disproved);
        let rich = bounty > 0.6;
        let poor = bounty < 0.3;
        if !known && !(sung && rich) {
            return;
        }
        if s.omen(Rite::SowingSong).is_some_and(|o| o.disproved) {
            return;
        }
        let was = s.believes(Rite::SowingSong);
        let o = s.omen_mut(Rite::SowingSong);
        let tally = if sung { &mut o.sung } else { &mut o.plain };
        (tally.0, tally.1) = (tally.0 + bounty, tally.1 + 1);
        // Замечают то, что сходится с верой, а несходящееся объясняют.
        o.faith = match (sung, rich, poor) {
            (true, true, _) => o.faith + 0.35 * (1.0 - o.faith),
            (true, _, true) => o.faith - 0.08,
            (false, _, true) => o.faith + 0.12 * (1.0 - o.faith),
            (false, true, _) => o.faith - 0.05,
            _ => o.faith,
        }
        .clamp(0.0, 1.0);
        let (sung_n, plain_n) = (o.sung.1, o.plain.1);
        let mean = |t: (f32, u32)| t.0 / t.1.max(1) as f32;
        let (with, without) = (mean(o.sung), mean(o.plain));
        let curious = s.is(Trait::Curious);
        if s.believes(Rite::SowingSong) && !was {
            s.speech = Some(("С песней посажено — и вон как уродилось!", now + 50));
            self.log(format!("{name} верит: {}", Rite::SowingSong.label()));
            self.stats.omens += 1;
        }
        // Проверивший сравнивает поровну того и другого.
        if curious && sung_n >= 2 && plain_n >= 2 && without >= with - 0.15 {
            self.disprove(i, Rite::SowingSong);
        }
    }

    /// Проверено и не подтвердилось. Кто рядом и верил, верит вполовину.
    fn disprove(&mut self, i: usize, rite: Rite) {
        let (pos, name, now) = (self.settlers[i].pos, self.settlers[i].name, self.tick);
        let s = &mut self.settlers[i];
        let o = s.omen_mut(rite);
        (o.disproved, o.faith) = (true, 0.0);
        s.speech = Some(("Проверено: без песни растёт так же", now + 50));
        self.log(format!("{name}, проверено: {}", rite.disproof()));
        self.stats.disproved += 1;
        for j in 0..self.settlers.len() {
            let o = &mut self.settlers[j];
            if j != i && !o.asleep() && o.pos.distance(pos) <= 4 {
                let omen = o.omen_mut(rite);
                omen.faith *= 0.5;
            }
        }
    }
}
