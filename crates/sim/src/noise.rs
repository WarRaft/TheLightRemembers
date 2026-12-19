//! Детерминированный хеш и трёхмерный шум значений.

pub fn hash(seed: u64, x: i64, y: i64, z: i64) -> u64 {
    let mut h = seed;
    for v in [x, y, z] {
        // splitmix64
        h = (h ^ v as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
    }
    h
}

/// Хеш, приведённый к [0, 1).
pub fn hash01(seed: u64, x: i64, y: i64, z: i64) -> f32 {
    (hash(seed, x, y, z) >> 40) as f32 / (1u64 << 24) as f32
}

/// Нормально распределённое число: среднее 0, отклонение 1.
pub fn normal(seed: u64, x: i64, y: i64, z: i64) -> f32 {
    let (u, v) = (hash01(seed, x, y, z), hash01(seed ^ 0x5A5A, x, y, z));
    (-2.0 * (1.0 - u).ln()).sqrt() * (v * std::f32::consts::TAU).cos()
}

/// Гладкий шум в [0, 1].
pub fn value3(seed: u64, x: f32, y: f32, z: f32) -> f32 {
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (tx, ty, tz) = (smooth(x - fx), smooth(y - fy), smooth(z - fz));
    let at = |dx: i64, dy: i64, dz: i64| hash01(seed, fx as i64 + dx, fy as i64 + dy, fz as i64 + dz);
    let plane = |dz| lerp(lerp(at(0, 0, dz), at(1, 0, dz), tx), lerp(at(0, 1, dz), at(1, 1, dz), tx), ty);
    lerp(plane(0), plane(1), tz)
}
