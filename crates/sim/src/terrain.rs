//! Что тьма выдаёт, когда в неё приходит свет.

use crate::{Hex, noise};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Grass,
    /// Глина, с которой сошла трава.
    Clay,
    /// Голая скала под почвой: ровная плита, по ней ходят.
    Floor,
    Tree,
    /// Куст: плоды на нём спелые, когда `growth` полон.
    Bush,
    /// Заросли бамбука. Режут, когда `growth` велик, и он отрастает.
    Bamboo,
    /// Утёс: стоит стеной.
    Rock,
    Water,
}

impl Terrain {
    pub fn passable(self) -> bool {
        !matches!(self, Terrain::Rock | Terrain::Water)
    }

    /// Непрозрачный гекс освещается сам, но свет дальше не пускает.
    pub fn opaque(self) -> bool {
        self == Terrain::Rock
    }

    /// Открытое место: поверхность задаёт верхний слой почвы.
    pub fn open(self) -> bool {
        matches!(self, Terrain::Grass | Terrain::Clay | Terrain::Floor)
    }
}

/// Глубин семь: от лужи, 0, до открытой воды, у которой мокрые все шесть соседей.
pub const DEEPEST: u32 = 6;
/// До этой глубины видно дно, и воду переходят вброд.
pub const FORD: u32 = 3;

const LAKE: f32 = 0.30;
/// Выше этого бамбуку сухо.
const MARSH: f32 = 0.44;
/// Ниже этого трава не держится: полоса глины вдоль воды.
pub(crate) const SHORE: f32 = 0.315;

/// Время — третья ось шума. Гексы, рождённые почти одновременно, стыкуются
/// друг с другом, а то же место спустя `drift` >= 1 — уже другое место.
pub(crate) fn field(seed: u64, salt: u64, scale: f32, hex: Hex, drift: f32) -> f32 {
    let (x, y) = hex.to_plane();
    let s = seed.wrapping_add(salt);
    0.7 * noise::value3(s, x / scale, y / scale, drift)
        + 0.3 * noise::value3(s ^ 0xA5A5, x / scale * 2.3, y / scale * 2.3, drift)
}

pub(crate) fn height(seed: u64, hex: Hex, drift: f32) -> f32 {
    field(seed, 1, 9.0, hex, drift)
}

pub(crate) fn moisture(seed: u64, hex: Hex, drift: f32) -> f32 {
    field(seed, 2, 13.0, hex, drift)
}

/// `Grass` здесь значит просто «открытое место»: что на поверхности, решают слои почвы.
/// `Bush` — «тьма расщедрилась»: что именно выросло и где, решает `fruit`.
pub fn generate(seed: u64, hex: Hex, drift: f32) -> Terrain {
    let (height, moisture) = (height(seed, hex, drift), moisture(seed, hex, drift));
    let roll = noise::hash01(seed ^ 3, hex.q as i64, hex.r as i64, drift as i64);

    if height > 0.64 {
        Terrain::Rock
    } else if height < LAKE {
        Terrain::Water
    } else if height < SHORE {
        Terrain::Grass
    } else if height < MARSH && field(seed, 6, 4.5, hex, drift) > 0.62 {
        Terrain::Bamboo
    } else if roll < (moisture - 0.35) * 1.2 {
        Terrain::Tree
    } else if moisture >= 0.38 && roll > 0.93 {
        Terrain::Bush
    } else {
        Terrain::Grass
    }
}
