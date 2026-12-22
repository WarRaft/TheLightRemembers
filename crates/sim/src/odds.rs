//! Все шансы мира в одном месте.
//!
//! Ни один шанс не задан одним числом: у каждого — диапазон, а где в нём он окажется,
//! мир решает по сиду, один раз. Сам по себе шанс ничего не значит: на месте его домножают
//! или дополняют причинами — сколько человек выпил, как устал, насколько дружен с другим.
//! Беспричинных событий нет: бросок только мерит, чем кончилось то, что сделали.

use crate::{World, noise};

/// Шанс чего-то, что может случиться, а может и обойтись.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chance {
    // --- сон ---
    /// Шум над самым ухом будит спящего за тик, при обычной чуткости.
    Wake,
    /// Разбуженный не в первый раз догадывается, как с этим быть.
    Hush,
    // --- люди ---
    /// Разговор задался, если ни дружба, ни настроение не тянут в другую сторону.
    TalkGoes,
    /// Сорвавшийся уходит прочь, а не плачет, не молчит и не злится. Растёт с одиночеством.
    Leave,
    /// Утешаемый раскрывается, если не доверяет ни больше, ни меньше обычного.
    OpenUp,
    /// Извинение принимают.
    Accept,
    /// Обиженный соглашается выслушать посредника.
    Heard,
    // --- хмель ---
    /// Под хмельком прощают обиду.
    MakePeace,
    /// Под хмельком вспоминают обиду вслух.
    Gossip,
    /// Сильно пьяный засыпает там, где стоит. Растёт с выпитым.
    PassOut,
    /// Перепившего мутит.
    Retch,
    /// Пьяный икает, лезет обниматься, жалуется на землю.
    Hiccup,
    Fond,
    Wobble,
    /// Пьяный стоит, покачиваясь, вместо шага, или шагает не туда. Растёт с выпитым.
    Stagger,
    Reel,
    /// У пьяного руки не слушаются. Растёт с выпитым.
    Fumble,
    // --- ремесло и открытия ---
    /// Глядя на чужую работу, подмечают тонкость, если ремесло по душе.
    Heed,
    /// Проходя у ростка там, где ели, вспоминают об этом.
    Sprout,
    /// Брошенный огрызок прорастает.
    SeedTakes,
    /// Случай открывает то, чего не искали: обычное и редкое. У каждой вещи свой шанс в этих пределах.
    Accident,
    RareAccident,
    /// Из горшка с жирным капает в огонь.
    Drip,
    // --- тени ---
    /// Тень вздрагивает от громкого шума.
    Startle,
    /// Верящий пропускает мимо то, что его вере не сходится.
    Doubt,
    /// Тень с факелом гасит огонь у человека, хватает его, вырывается из рук.
    Snuff,
    Pounce,
    SlipFree,
    /// Человек вырывается из хватки, ловит тень руками.
    Wrest,
    Seize,
    // --- чары ---
    /// Тьма достаёт того, кому тяжело: кошмар, сон, уводящий от огня, зовущий голос.
    Omen,
    /// Насколько осторожнее тьма, пока дозорный не спит.
    Guarded,
    /// Человек не идёт на зовущий голос.
    Resist,
    /// Примета прилива не сбывается.
    OmenPasses,
    // --- песни и стук ---
    /// Сажая, напевают. Растёт с музыкальностью.
    SowSong,
    /// Напевают за работой. Растёт с музыкальностью.
    Hum,
    /// Ожидая, отсчитывают время песней. Растёт с музыкальностью.
    CountBySong,
    /// Перенимают чужой стук или напев. Растёт с музыкальностью.
    TakeUp,
    /// Недовольный стуком ворчит вслух. Растёт с усталостью и скукой.
    Grumble,
    // --- тело ---
    /// Набравший простуды до предела закашляет за бросок.
    Cold,
}

impl Chance {
    pub const ALL: [Chance; 40] = [
        Chance::Wake,
        Chance::Hush,
        Chance::TalkGoes,
        Chance::Leave,
        Chance::OpenUp,
        Chance::Accept,
        Chance::Heard,
        Chance::MakePeace,
        Chance::Gossip,
        Chance::PassOut,
        Chance::Retch,
        Chance::Hiccup,
        Chance::Fond,
        Chance::Wobble,
        Chance::Stagger,
        Chance::Reel,
        Chance::Fumble,
        Chance::Heed,
        Chance::Sprout,
        Chance::SeedTakes,
        Chance::Accident,
        Chance::RareAccident,
        Chance::Drip,
        Chance::Startle,
        Chance::Doubt,
        Chance::Snuff,
        Chance::Pounce,
        Chance::SlipFree,
        Chance::Wrest,
        Chance::Seize,
        Chance::Omen,
        Chance::Guarded,
        Chance::Resist,
        Chance::OmenPasses,
        Chance::SowSong,
        Chance::Hum,
        Chance::CountBySong,
        Chance::TakeUp,
        Chance::Grumble,
        Chance::Cold,
    ];

    /// В каких пределах шанс.
    pub fn range(self) -> (f32, f32) {
        match self {
            Chance::Wake => (0.0045, 0.0075),
            Chance::Hush => (0.3, 0.5),
            Chance::TalkGoes => (0.62, 0.82),
            Chance::Leave => (0.25, 0.45),
            Chance::OpenUp => (0.5, 0.7),
            Chance::Accept => (0.5, 0.7),
            Chance::Heard => (0.4, 0.6),
            Chance::MakePeace => (0.5, 0.7),
            Chance::Gossip => (0.2, 0.4),
            Chance::PassOut => (0.06, 0.14),
            Chance::Retch => (0.07, 0.13),
            Chance::Hiccup => (0.13, 0.23),
            Chance::Fond => (0.06, 0.10),
            Chance::Wobble => (0.04, 0.08),
            Chance::Stagger => (0.2, 0.4),
            Chance::Reel => (0.15, 0.25),
            Chance::Fumble => (0.3, 0.5),
            Chance::Heed => (0.3, 0.5),
            Chance::Sprout => (0.1, 0.2),
            Chance::SeedTakes => (0.02, 0.10),
            Chance::Accident => (0.05, 0.25),
            Chance::RareAccident => (0.01, 0.04),
            Chance::Drip => (0.25, 0.45),
            Chance::Startle => (0.04, 0.06),
            Chance::Doubt => (0.4, 0.6),
            Chance::Snuff => (0.6, 0.8),
            Chance::Pounce => (0.65, 0.85),
            Chance::SlipFree => (0.08, 0.12),
            Chance::Wrest => (0.12, 0.20),
            Chance::Seize => (0.35, 0.55),
            Chance::Omen => (0.15, 0.30),
            Chance::Guarded => (0.5, 0.7),
            Chance::Resist => (0.2, 0.3),
            Chance::OmenPasses => (0.12, 0.24),
            Chance::SowSong => (0.30, 0.42),
            Chance::Hum => (0.02, 0.03),
            Chance::CountBySong => (0.4, 0.6),
            Chance::TakeUp => (0.4, 0.6),
            Chance::Grumble => (0.04, 0.08),
            Chance::Cold => (0.2, 0.4),
        }
    }
}

impl World {
    /// Шанс в этом мире: место в диапазоне решено по сиду раз и навсегда.
    pub fn odds(&self, c: Chance) -> f32 {
        self.odds_of(c, 0)
    }

    /// Шанс для одной вещи из многих: у каждой своё место в том же диапазоне.
    pub fn odds_of(&self, c: Chance, key: i64) -> f32 {
        let (lo, hi) = c.range();
        lo + (hi - lo) * noise::hash01(self.seed ^ 593, c as i64, key, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chance_is_a_range_and_the_world_picks_inside_it() {
        let worlds = [World::new(1), World::new(2)];
        for c in Chance::ALL {
            let (lo, hi) = c.range();
            assert!(0.0 < lo && lo < hi && hi <= 1.0, "{c:?}");
            for w in &worlds {
                assert!((lo..=hi).contains(&w.odds(c)), "{c:?}");
            }
        }
        // Разные миры — разные шансы.
        assert!(Chance::ALL.iter().any(|&c| worlds[0].odds(c) != worlds[1].odds(c)));
    }
}
