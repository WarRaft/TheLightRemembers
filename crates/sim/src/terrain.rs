//! Что тьма выдаёт, когда в неё приходит свет.

use crate::{Hex, noise};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Grass,
    Dirt,
    /// Глина: полоса вдоль воды.
    Clay,
    Tree,
    /// Куст: плоды на нём спелые, когда `growth` полон.
    Bush,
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
}

/// Время — третья ось шума. Гексы, рождённые почти одновременно, стыкуются
/// друг с другом, а то же место спустя `drift` >= 1 — уже другое место.
/// `Bush` здесь значит «тьма расщедрилась»: что именно выросло и где, решает `fruit`.
pub fn generate(seed: u64, hex: Hex, drift: f32) -> Terrain {
    let (x, y) = hex.to_plane();
    let field = |salt: u64, scale: f32| {
        let s = seed.wrapping_add(salt);
        0.7 * noise::value3(s, x / scale, y / scale, drift)
            + 0.3 * noise::value3(s ^ 0xA5A5, x / scale * 2.3, y / scale * 2.3, drift)
    };
    let height = field(1, 9.0);
    let moisture = field(2, 13.0);
    let roll = noise::hash01(seed ^ 3, hex.q as i64, hex.r as i64, drift as i64);

    if height > 0.64 {
        Terrain::Rock
    } else if height < 0.30 {
        Terrain::Water
    } else if height < 0.315 {
        Terrain::Clay
    } else if roll < (moisture - 0.35) * 1.2 {
        Terrain::Tree
    } else if moisture < 0.38 {
        Terrain::Dirt
    } else if roll > 0.93 {
        Terrain::Bush
    } else {
        Terrain::Grass
    }
}
