//! Все шансы и законы мира в одном месте.
//!
//! Ни один шанс и ни один закон не задан одним числом: у каждого — диапазон, а где в нём он окажется,
//! мир решает по сиду, один раз. Сам по себе шанс ничего не значит: на месте его домножают
//! или дополняют причинами — сколько человек выпил, как устал, насколько дружен с другим.
//! Беспричинных событий нет: бросок только мерит, чем кончилось то, что сделали.

use crate::{World, noise};

/// Шанс чего-то, что может случиться, а может и обойтись.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chance {
    // Номер — навсегда: от него зависит, какой шанс выпал миру. Новые — только в конец, со следующим номером.
    // --- сон ---
    /// Шум над самым ухом будит спящего за тик, при обычной чуткости.
    Wake = 0,
    /// Разбуженный не в первый раз догадывается, как с этим быть.
    Hush = 1,
    // --- люди ---
    /// Разговор задался, если ни дружба, ни настроение не тянут в другую сторону.
    TalkGoes = 2,
    /// Сорвавшийся уходит прочь, а не плачет, не молчит и не злится. Растёт с одиночеством.
    Leave = 3,
    /// У столбика с именем погибшего приходит мысль, что вырезать можно и знание. За шаг рядом.
    NameKeeps = 4,
    /// След на глине остался, а человек ушёл: так и знак может остаться. За шаг по глине.
    Footprint = 5,
    /// Утешаемый раскрывается, если не доверяет ни больше, ни меньше обычного.
    OpenUp = 6,
    /// Извинение принимают.
    Accept = 7,
    /// Обиженный соглашается выслушать посредника.
    Heard = 8,
    // --- хмель ---
    /// Под хмельком прощают обиду.
    MakePeace = 9,
    /// Под хмельком вспоминают обиду вслух.
    Gossip = 10,
    /// Сильно пьяный засыпает там, где стоит. Растёт с выпитым.
    PassOut = 11,
    /// Перепившего мутит.
    Retch = 12,
    /// Пьяный икает, лезет обниматься, жалуется на землю.
    Hiccup = 13,
    Fond = 14,
    Wobble = 15,
    /// Пьяный стоит, покачиваясь, вместо шага, или шагает не туда. Растёт с выпитым.
    Stagger = 16,
    Reel = 17,
    /// У пьяного руки не слушаются. Растёт с выпитым.
    Fumble = 18,
    // --- ремесло и открытия ---
    /// Глядя на чужую работу, подмечают тонкость, если ремесло по душе.
    Heed = 19,
    /// Проходя у ростка там, где ели, вспоминают об этом.
    Sprout = 20,
    /// Брошенный огрызок прорастает.
    SeedTakes = 21,
    /// Случай открывает то, чего не искали: обычное и редкое. У каждой вещи свой шанс в этих пределах.
    Accident = 22,
    RareAccident = 23,
    /// Из горшка с жирным капает в огонь.
    Drip = 24,
    // --- тени ---
    /// Тень вздрагивает от громкого шума.
    Startle = 25,
    /// Верящий пропускает мимо то, что его вере не сходится.
    Doubt = 26,
    /// Тень с факелом гасит огонь у человека, хватает его, вырывается из рук.
    Snuff = 27,
    Pounce = 28,
    SlipFree = 29,
    /// Человек вырывается из хватки, ловит тень руками.
    Wrest = 30,
    Seize = 31,
    // --- чары ---
    /// Тьма достаёт того, кому тяжело: кошмар, сон, уводящий от огня, зовущий голос.
    Omen = 32,
    /// Насколько осторожнее тьма, пока дозорный не спит.
    Guarded = 33,
    /// Человек не идёт на зовущий голос.
    Resist = 34,
    /// Примета прилива не сбывается.
    OmenPasses = 35,
    // --- песни и стук ---
    /// Сажая, напевают. Растёт с музыкальностью.
    SowSong = 36,
    /// Напевают за работой. Растёт с музыкальностью.
    Hum = 37,
    /// Ожидая, отсчитывают время песней. Растёт с музыкальностью.
    CountBySong = 38,
    /// Перенимают чужой стук или напев. Растёт с музыкальностью.
    TakeUp = 39,
    /// Недовольный стуком ворчит вслух. Растёт с усталостью и скукой.
    Grumble = 40,
    // --- тело ---
    /// Набравший простуды до предела закашляет за бросок.
    Cold = 41,
}

impl Chance {
    pub const ALL: [Chance; 42] = [
        Chance::Wake,
        Chance::Hush,
        Chance::TalkGoes,
        Chance::Leave,
        Chance::NameKeeps,
        Chance::Footprint,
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
            Chance::NameKeeps => (0.002, 0.006),
            Chance::Footprint => (0.0003, 0.0009),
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

/// Что человек видел, но ещё не понял: истину или тонкость ремесла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glimpse {
    Truth(crate::Truth),
    Aspect(crate::craft::Aspect),
}

/// Закон мира: величина, которую мир выбирает по сиду один раз, в своих пределах. Одни законы
/// ложатся куда угодно в диапазоне, у других («колокол») чаще середина, а края — редкость.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Law {
    // Номер — навсегда, как и у шансов. Новые — только в конец.
    /// Сколько раз надо увидеть одно и то же, чтобы догадаться о нём вдвое вернее.
    Familiar = 0,
    /// Сколько тиков плод лежит свежим, у каждого вида своё. Колокол.
    FruitKeeps = 1,
    /// Сколько тиков сохнет плод на палке у огня.
    FruitDries = 2,
    /// Сколько тиков бродит брага.
    Ferments = 3,
    /// Сколько работ выдерживает топор и сколько брёвен — клин.
    AxeLasts = 4,
    WedgeLasts = 5,
    /// Сколько раз можно постучать в барабан, пока кожа не лопнет.
    DrumSkin = 6,
    /// Сколько тиков тлеет угольная куча и сколько остывает потом.
    MoundBurns = 7,
    MoundCools = 8,
    /// Какую долю тепла теряет намокшая трава и намокший мех. Колокол.
    SoakGrass = 9,
    SoakFur = 10,
    /// Сколько надо намёрзнуться в мокром, чтобы простуда стала вероятной. Колокол.
    ColdDose = 11,
    /// Сколько брёвен даёт поваленный ствол, у каждой породы своё.
    TrunkLogs = 12,
    /// Насколько жарко горит порода, к среднему. Колокол.
    WoodHeat = 13,
    /// Через сколько тиков придёт первый прилив тьмы.
    FirstTide = 14,
    /// Сколько тиков сохнет сырой горшок.
    ClayDries = 15,
    /// Какую долю видов плодов сырыми не съесть.
    Tough = 16,
    /// Где прибило валежник: доля открытых мест.
    Deadwood = 17,
    /// Какая доля скал прячет руду, и какие из руд горят, а какие мягкие.
    VeinShare = 18,
    OreBurns = 19,
    OreSoft = 20,
    /// Свойства плодов, у каждого вида свои. Насколько вид обычен: большинство редки. Чем гуще, тем чаще.
    Abundance = 21,
    /// Насколько плоды одного вида разнятся размером и на сколько шагов растут.
    Deviance = 22,
    Step = 23,
    /// Насколько сытен плод сырым и сваренным.
    RawSatiety = 24,
    StewSatiety = 25,
    /// Вкус: от гадкого до чудесного.
    Taste = 26,
    /// Сила действия: вред или польза. Сильное встречается реже слабого.
    Force = 27,
    /// Какая доля видов жирна: из жирного давят масло для лампы.
    Oily = 28,
}

/// Как ложатся значения закона в его пределах.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Любое место равновероятно.
    Even,
    /// Чаще середина, края редки.
    Bell,
    /// Чаще середина, а к краям всё реже: сильное реже слабого.
    Mild,
    /// Чаще всего у нижнего края: почти всё скудно, щедрое — редкость.
    Scarce,
}

impl Law {
    pub const ALL: [Law; 29] = [
        Law::Familiar,
        Law::FruitKeeps,
        Law::FruitDries,
        Law::Ferments,
        Law::AxeLasts,
        Law::WedgeLasts,
        Law::DrumSkin,
        Law::MoundBurns,
        Law::MoundCools,
        Law::SoakGrass,
        Law::SoakFur,
        Law::ColdDose,
        Law::TrunkLogs,
        Law::WoodHeat,
        Law::FirstTide,
        Law::ClayDries,
        Law::Tough,
        Law::Deadwood,
        Law::VeinShare,
        Law::OreBurns,
        Law::OreSoft,
        Law::Abundance,
        Law::Deviance,
        Law::Step,
        Law::RawSatiety,
        Law::StewSatiety,
        Law::Taste,
        Law::Force,
        Law::Oily,
    ];

    /// В каких пределах закон.
    pub fn range(self) -> (f32, f32) {
        match self {
            Law::Familiar => (5.0, 15.0),
            Law::FruitKeeps => (6_000.0, 26_000.0),
            Law::FruitDries => (700.0, 1_600.0),
            Law::Ferments => (1_500.0, 3_000.0),
            Law::AxeLasts => (18.0, 45.0),
            Law::WedgeLasts => (4.0, 12.0),
            Law::DrumSkin => (14.0, 28.0),
            Law::MoundBurns => (1_200.0, 2_400.0),
            Law::MoundCools => (400.0, 1_200.0),
            Law::SoakGrass => (0.73, 0.97),
            Law::SoakFur => (0.25, 0.65),
            Law::ColdDose => (450.0, 1_350.0),
            Law::TrunkLogs => (1.0, 3.0),
            Law::WoodHeat => (0.44, 1.56),
            Law::FirstTide => (1_800.0, 3_300.0),
            Law::ClayDries => (500.0, 1_500.0),
            Law::Tough => (0.15, 0.40),
            Law::Deadwood => (0.01, 0.04),
            Law::VeinShare => (0.08, 0.20),
            Law::OreBurns => (0.15, 0.50),
            Law::OreSoft => (0.10, 0.35),
            Law::Abundance => (0.0, 1.0),
            Law::Deviance => (0.02, 0.12),
            Law::Step => (1.5, 2.5),
            Law::RawSatiety => (20.0, 70.0),
            Law::StewSatiety => (45.0, 85.0),
            Law::Taste => (-1.0, 1.0),
            Law::Force => (-1.0, 1.0),
            Law::Oily => (0.12, 0.28),
        }
    }

    /// Как ложатся значения.
    pub fn shape(self) -> Shape {
        match self {
            Law::FruitKeeps | Law::SoakGrass | Law::SoakFur | Law::ColdDose | Law::WoodHeat => Shape::Bell,
            Law::Force => Shape::Mild,
            Law::Abundance => Shape::Scarce,
            _ => Shape::Even,
        }
    }

    /// Закон для одной вещи из многих (`key`) в мире с этим сидом.
    pub fn of(self, seed: u64, key: i64) -> f32 {
        let (lo, hi) = self.range();
        let salt = seed ^ 601;
        let even = noise::hash01(salt, self as i64, key, 0);
        let k = match self.shape() {
            Shape::Even => even,
            // Два сигмы — до края.
            Shape::Bell => (0.5 + 0.25 * noise::normal(salt, self as i64, key, 0)).clamp(0.0, 1.0),
            Shape::Mild => {
                let swing = 2.0 * even - 1.0;
                0.5 + 0.5 * swing * swing.abs()
            }
            Shape::Scarce => even.powi(4),
        };
        lo + (hi - lo) * k
    }

    /// Целое: каждое из чисел диапазона выпадает одинаково часто.
    pub fn whole(self, seed: u64, key: i64) -> u32 {
        let (lo, hi) = self.range();
        let k = noise::hash01(seed ^ 601, self as i64, key, 0);
        (lo + ((hi - lo + 1.0) * k).floor()).min(hi) as u32
    }
}

impl World {
    /// Закон этого мира.
    pub fn law(&self, l: Law) -> f32 {
        l.of(self.seed, 0)
    }

    /// Закон для одной вещи из многих: у каждой своё место в том же диапазоне.
    pub fn law_of(&self, l: Law, key: i64) -> f32 {
        l.of(self.seed, key)
    }

    /// Человек снова видит то, о чём ещё не догадался: чем чаще видел, тем вернее догадка.
    /// `odds` — шанс с первого раза, уже с причинами.
    pub(crate) fn dawns(&mut self, i: usize, key: Glimpse, odds: f32) -> bool {
        let familiar = self.law(Law::Familiar);
        let s = &mut self.settlers[i];
        let seen = match s.seen.iter_mut().find(|x| x.0 == key) {
            Some(x) => {
                x.1 += 1;
                x.1
            }
            None => {
                s.seen.push((key, 1));
                1
            }
        };
        let odds = (odds * (1.0 + (seen - 1) as f32 / familiar)).min(1.0);
        noise::hash01(self.seed ^ 607, self.tick as i64, s.id as i64, seen as i64) < odds
    }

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
        for l in Law::ALL {
            let (lo, hi) = l.range();
            assert!(lo < hi, "{l:?}");
            for seed in 0..50 {
                assert!((lo..=hi).contains(&l.of(seed, 3)), "{l:?}");
                assert!((lo as u32..=hi as u32).contains(&l.whole(seed, 3)), "{l:?}");
            }
        }
    }

    #[test]
    fn numbers_stay_in_order_so_new_odds_never_reroll_old_worlds() {
        // Номер у каждого свой и подряд: новый шанс в конце не сдвигает тех, что были.
        for (k, c) in Chance::ALL.iter().enumerate() {
            assert_eq!(*c as usize, k, "{c:?}");
        }
        for (k, l) in Law::ALL.iter().enumerate() {
            assert_eq!(*l as usize, k, "{l:?}");
        }
    }

    #[test]
    fn seen_again_and_again_the_guess_comes_surer() {
        let mut world = World::new(1);
        // С шансом в одну сотую с первого раза к сотому разу догадаться уже легко.
        let first = (0..200u64)
            .filter(|&k| {
                world.tick = k;
                world.settlers[0].seen.clear();
                world.dawns(0, Glimpse::Truth(crate::Truth::Sprouts), 0.01)
            })
            .count();
        world.settlers[0].seen.clear();
        let mut later = 0;
        for k in 0..200u64 {
            world.tick = 1_000 + k;
            later += world.dawns(0, Glimpse::Truth(crate::Truth::Sprouts), 0.01) as usize;
        }
        assert!(later > 5 * first.max(1), "{first} {later}");
    }
}
