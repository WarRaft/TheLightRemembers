//! Гексы в осевых координатах, остриём вверх.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Словари гексов — самое горячее место симуляции, а защита от
/// подобранных ключей ей не нужна. Порядок обхода заодно становится постоянным.
pub type HexMap<V> = HashMap<Hex, V, BuildHasherDefault<HexHasher>>;
pub type HexSet = HashSet<Hex, BuildHasherDefault<HexHasher>>;

#[derive(Default)]
pub struct HexHasher(u64);

impl Hasher for HexHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_i32(b as i32);
        }
    }

    fn write_i32(&mut self, v: i32) {
        self.0 = (self.0.rotate_left(5) ^ v as u32 as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    }

    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hex {
    pub q: i32,
    pub r: i32,
}

const SQRT_3: f32 = 1.732_050_8;

impl Hex {
    pub const ORIGIN: Hex = Hex::new(0, 0);

    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    pub fn neighbors(self) -> [Hex; 6] {
        [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)]
            .map(|(q, r)| Hex::new(self.q + q, self.r + r))
    }

    pub fn distance(self, other: Hex) -> u32 {
        let (q, r) = (self.q - other.q, self.r - other.r);
        (q.unsigned_abs() + r.unsigned_abs() + (q + r).unsigned_abs()) / 2
    }

    /// Центр гекса на плоскости при радиусе описанной окружности 1.
    pub fn to_plane(self) -> (f32, f32) {
        let (q, r) = (self.q as f32, self.r as f32);
        (SQRT_3 * (q + r / 2.0), 1.5 * r)
    }

    /// Гекс, которому принадлежит точка плоскости.
    pub fn from_plane(x: f32, y: f32) -> Hex {
        let r = y / 1.5;
        let q = x / SQRT_3 - r / 2.0;
        let s = -q - r;
        let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
        let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
        if dq > dr && dq > ds {
            rq = -rr - rs;
        } else if dr > ds {
            rr = -rq - rs;
        }
        Hex::new(rq as i32, rr as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_round_trip() {
        for q in -20..20 {
            for r in -20..20 {
                let (x, y) = Hex::new(q, r).to_plane();
                assert_eq!(Hex::from_plane(x + 0.4, y - 0.4), Hex::new(q, r));
            }
        }
    }

    #[test]
    fn neighbors_are_adjacent() {
        let h = Hex::new(3, -7);
        assert!(h.neighbors().iter().all(|n| n.distance(h) == 1));
        assert_eq!(Hex::new(0, 0).distance(Hex::new(2, -5)), 5);
    }
}
