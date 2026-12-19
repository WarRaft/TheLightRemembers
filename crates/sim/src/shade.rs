//! Тени: живут там, где ничего нет, и боятся света.
//!
//! В круг костра или фонаря тень не войдёт никогда. Свет факела слабее: тень
//! кружит у его края, набирается смелости и наконец бросается.

use crate::settler::Wear;
use crate::{Hex, Terrain, World, noise};

const STEP_TICKS: u64 = 4;
const SPAWN_TICKS: u64 = 80;
const BITE: f32 = 17.0;
const WINDUP_TICKS: u32 = 14;
const STUN_TICKS: u32 = 16;
/// Ближе этого трусливая тень не подходит.
const WARY_DISTANCE: u32 = 5;
/// А ночью подбирается к самой кромке.
const NIGHT_DISTANCE: u32 = 2;
const LOSE_INTEREST: u32 = 26;
pub const SHADE_HEALTH: f32 = 2.0;

#[derive(Clone, Debug)]
pub struct Shade {
    pub id: u32,
    pub pos: Hex,
    pub health: f32,
    /// 0..100. На сотне тень нападает.
    pub nerve: f32,
    /// Замах перед укусом, в тиках: время ударить первым.
    pub windup: u32,
    /// Сколько тиков ещё оглушена ударом.
    pub stun: u32,
}

impl World {
    pub(crate) fn haunt(&mut self) {
        self.spawn_shade();
        for k in 0..self.shades.len() {
            self.stalk(k);
        }
        let people = &self.settlers;
        self.shades.retain(|s| {
            s.health > 0.0 && people.iter().any(|p| p.pos.distance(s.pos) <= LOSE_INTEREST)
        });
    }

    /// Чем старше поселение, тем больше теней его замечает, а ночью их вдвое больше.
    fn spawn_shade(&mut self) {
        let calm = (1 + self.tick / 6_000).min(3) as usize;
        let limit = if self.is_night() { calm * 2 } else { calm };
        if !self.tick.is_multiple_of(SPAWN_TICKS) || self.shades.len() >= limit {
            return;
        }
        let roll = noise::hash(self.seed ^ 31, self.tick as i64, 0, 0);
        // Вышедшие во тьму приманивают сильнее сидящих у костра.
        let outside = self.settlers.iter().find(|s| !self.is_safe(s.pos));
        let Some(prey) = outside.or_else(|| self.settlers.first()) else { return };
        let turn = (roll % 628) as f32 / 100.0;
        let (x, y) = prey.pos.to_plane();
        let pos = Hex::from_plane(x + turn.cos() * 20.0, y + turn.sin() * 20.0);
        if self.light(pos) > 0.0 {
            return;
        }
        let id = self.fresh_id();
        self.shades.push(Shade { id, pos, health: SHADE_HEALTH, nerve: 0.0, windup: 0, stun: 0 });
    }

    fn stalk(&mut self, k: usize) {
        let pos = self.shades[k].pos;
        if self.shades[k].stun > 0 {
            self.shades[k].stun -= 1;
            return;
        }
        if self.is_safe(pos) {
            // Фонарь зажёгся прямо над ней.
            self.shades[k].health -= 0.05;
            self.shades[k].nerve = 0.0;
        }
        // Одинокая жертва во тьме манит сильнее всего.
        let Some(prey) = (0..self.settlers.len()).min_by_key(|&i| {
            let s = &self.settlers[i];
            (self.is_safe(s.pos), s.pos.distance(pos), s.id)
        }) else {
            return;
        };
        let target = &self.settlers[prey];
        let reachable = !self.is_safe(target.pos);
        let gain = match (reachable, target.torch > 0) {
            (false, _) => -1.0,
            (true, true) => 0.8,
            (true, false) => 2.0,
        };
        let gain = if gain > 0.0 && self.is_night() { gain * 1.8 } else { gain };
        let near = target.pos.distance(pos) < 10;
        let goal = target.pos;
        let shade = &mut self.shades[k];
        if near || gain < 0.0 {
            shade.nerve = (shade.nerve + gain).clamp(0.0, 100.0);
        }
        let attacking = shade.nerve >= 100.0;
        if attacking && pos.distance(goal) <= 1 {
            shade.windup += 1;
            if shade.windup >= WINDUP_TICKS {
                (shade.nerve, shade.windup) = (0.0, 0);
                self.bite(prey);
            }
            return;
        }
        shade.windup = 0;
        if (self.tick + k as u64).is_multiple_of(STEP_TICKS) {
            self.creep(k, goal, attacking);
        }
        self.stare(k);
    }

    /// Ночью глаза на кромке света видны всем, кто не спит.
    fn stare(&mut self, k: usize) {
        if !self.is_night() {
            return;
        }
        let (pos, until) = (self.shades[k].pos, self.tick + 300);
        for s in self.settlers.iter_mut().filter(|s| s.pos.distance(pos) <= 4 && !s.asleep()) {
            s.feel(("взгляд из темноты", -5.0), until);
        }
    }

    fn creep(&mut self, k: usize, goal: Hex, attacking: bool) {
        let Shade { id, pos, nerve, .. } = self.shades[k];
        let bearable = 0.10 + nerve * 0.009;
        let hurts = self.light(pos) > bearable || self.is_safe(pos);
        let wanted = match (attacking, self.is_night()) {
            (true, _) => 0,
            (false, true) => NIGHT_DISTANCE,
            (false, false) => WARY_DISTANCE,
        };
        let drift = |h: Hex| noise::hash01(id as u64, h.q as i64, h.r as i64, (self.tick / 30) as i64);
        let cost = |h: Hex| {
            if hurts {
                self.light(h) * 10.0 + self.is_safe(h) as i32 as f32 * 10.0 - h.distance(goal) as f32
            } else {
                h.distance(goal).abs_diff(wanted) as f32 + drift(h) * 0.9
            }
        };
        let next = pos
            .neighbors()
            .into_iter()
            .filter(|&h| self.tile(h).is_none_or(|t| t.terrain != Terrain::Rock))
            .filter(|&h| hurts || (!self.is_safe(h) && self.light(h) <= bearable))
            .min_by(|&a, &b| cost(a).total_cmp(&cost(b)));
        if let Some(next) = next
            && (hurts || cost(next) < cost(pos))
        {
            self.shades[k].pos = next;
        }
    }

    fn bite(&mut self, i: usize) {
        let until = self.tick + 1_500;
        let torn = (noise::hash(self.seed, self.tick as i64, i as i64, 3) % 5) as usize;
        let s = &mut self.settlers[i];
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        s.health -= BITE * (1.0 - armor);
        s.feel(("укус тени", -16.0), until);
        s.speech = Some(("А-а-а!", self.tick + 15));
        if let Some(g) = s.garments.iter_mut().find(|g| g.kind == Wear::ALL[torn]) {
            g.state -= 0.3;
        }
        let line = format!("{}: укус тени", s.name);
        self.stats.bites += 1;
        self.log(line);
    }

    /// Удар человека по тени.
    pub(crate) fn strike(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.shades.iter().position(|s| s.id == id) else { return false };
        let pos = self.shades[k].pos;
        if pos.distance(self.settlers[i].pos) > 1 {
            return false;
        }
        let shade = &mut self.shades[k];
        (shade.nerve, shade.windup, shade.stun) = (0.0, 0, STUN_TICKS);
        shade.health -= 1.0;
        if self.shades[k].health <= 0.0 {
            self.shades.remove(k);
            self.remember(pos);
            if let Some(tile) = self.tiles.get_mut(&pos) {
                tile.pelts += 2;
            }
            self.stats.kills += 1;
            let until = self.tick + 2_000;
            self.settlers[i].feel(("победа над тенью", 14.0), until);
            let line = format!("{}: тень рассеяна", self.settlers[i].name);
            self.log(line);
        }
        true
    }

    /// Тень, от которой этому человеку сейчас есть чего бояться.
    pub(crate) fn threat_to(&self, i: usize) -> Option<&Shade> {
        let pos = self.settlers[i].pos;
        if self.is_safe(pos) {
            return None;
        }
        self.shades
            .iter()
            .filter(|s| s.pos.distance(pos) <= 4 && (s.nerve > 40.0 || s.pos.distance(pos) <= 2))
            .min_by_key(|s| (s.pos.distance(pos), s.id))
    }
}
