//! Звук. Он расходится кругами, в камень не проходит и огибает его краем,
//! а там, где мира нет, нет и звука. Отражений нет.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::sleep::carries;
use crate::{Hex, HexMap, World};

/// Расстояние между серединами соседних гексов.
const STEP: f32 = 1.732_050_8;

/// Докуда дошёл звук.
pub struct Wave {
    /// Путь звука в шагах и угол, который он обогнул последним. Без углов это сам источник.
    pub ears: HexMap<(f32, Hex)>,
}

/// По прямой, в шагах.
fn span(a: Hex, b: Hex) -> f32 {
    let ((ax, ay), (bx, by)) = (a.to_plane(), b.to_plane());
    (ax - bx).hypot(ay - by) / STEP
}

impl World {
    fn muffles(&self, hex: Hex) -> bool {
        self.tiles.get(&hex).is_none_or(|t| t.terrain.opaque())
    }

    /// Нет ли камня на прямой между этими местами.
    fn earshot(&self, a: Hex, b: Hex) -> bool {
        let ((ax, ay), (bx, by)) = (a.to_plane(), b.to_plane());
        let n = a.distance(b) * 3;
        (1..n).all(|k| {
            let t = k as f32 / n as f32;
            let hex = Hex::from_plane(ax + (bx - ax) * t, ay + (by - ay) * t);
            hex == a || hex == b || !self.muffles(hex)
        })
    }

    /// Куда и каким путём дойдёт звук, слышный на `reach` шагов.
    pub fn wave(&self, from: Hex, reach: f32) -> Wave {
        let mut ears = HexMap::from_iter([(from, (0.0, from))]);
        let mut heap = BinaryHeap::from([Reverse((0u32, from.q, from.r))]);
        while let Some(Reverse((at, q, r))) = heap.pop() {
            let hex = Hex::new(q, r);
            let (way, corner) = ears[&hex];
            if at > (way * 1_000.0) as u32 {
                continue;
            }
            for next in hex.neighbors() {
                if self.muffles(next) {
                    continue;
                }
                // Пока угол виден напрямую, звук идёт от него, а за поворотом — уже отсюда.
                let corner = if self.earshot(corner, next) { corner } else { hex };
                let way = ears[&corner].0 + span(corner, next);
                if way <= reach && ears.get(&next).is_none_or(|e| way + 0.001 < e.0) {
                    ears.insert(next, (way, corner));
                    heap.push(Reverse(((way * 1_000.0) as u32, next.q, next.r)));
                }
            }
        }
        Wave { ears }
    }

    /// Насколько громко это на новом месте, 0..1.
    pub(crate) fn loudness(&self, din: u32, from: Hex, to: Hex) -> f32 {
        let straight = span(from, to);
        if carries(din, straight) == 0.0 || self.earshot(from, to) {
            return carries(din, straight);
        }
        self.wave(from, din as f32 + 0.5).ears.get(&to).map_or(0.0, |e| carries(din, e.0))
    }
}
