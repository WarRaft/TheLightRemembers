//! След: борозда от пяток того, кого тень волокла по земле.
//!
//! Крик слышен недалеко и недолго, а борозда лежит полдня. Кто понял, что она значит, оглядывается,
//! все ли на месте, говорит остальным и идёт с огнём по следу: в конце может быть раненый, тело или ничего.

use crate::act::Progress;
use crate::lore::{Source, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::{TORCH_TICKS, Trait};
use crate::{Goal, Hex, Settler, Terrain, World};

/// На сколько шагов вокруг видно, кто рядом, и что лежит на земле в свете факела.
const SIGHT: u32 = 8;
/// На сколько шагов слышно, что сказал нашедший.
const TOLD: u32 = 6;
/// Дольше этого тень не медлит: дальше это уже другая борозда.
const PAUSE: u64 = 40;
/// Как часто смотрят под ноги.
const GLANCE: u64 = 10;

/// Одна борозда: от места хватки туда, куда утащили.
#[derive(Clone, Debug)]
pub struct Trail {
    pub(crate) id: u32,
    pub(crate) who: u32,
    /// Гексы по порядку. Где камень или вода, там пропуск.
    pub(crate) path: Vec<Hex>,
    /// Когда её пропахали.
    pub(crate) at: u64,
    /// Кто её уже заметил или услышал о ней.
    pub(crate) seen: Vec<u32>,
    /// Кто с тех пор видел того, кого тащили, целым на свету: им искать некого.
    pub(crate) calm: Vec<u32>,
    /// По ней уже прошли до конца.
    pub(crate) walked: bool,
}

impl World {
    /// Остаётся ли здесь борозда: на камне, в воде и на мосту — нет.
    pub fn takes_marks(&self, hex: Hex) -> bool {
        let hard = |t: Terrain| matches!(t, Terrain::Rock | Terrain::Water | Terrain::Floor);
        self.tiles.get(&hex).is_some_and(|t| !hard(t.terrain)) && self.bridge(hex).is_none()
    }

    /// Тень проволокла человека на шаг.
    pub(crate) fn plough(&mut self, i: usize, from: Hex, to: Hex) {
        let (who, now) = (self.settlers[i].id, self.tick);
        // Кто сам пахал землю пятками или видел это, борозду ни с чем не спутает.
        for s in self.settlers.iter_mut().filter(|s| s.id == who || !s.asleep() && s.pos.distance(to) <= SIGHT) {
            s.realize(Truth::Dragged, Source::Seen);
        }
        let k = match self.trails.iter().position(|t| t.who == who && now - t.at <= PAUSE) {
            Some(k) => k,
            None => {
                let id = self.trails.last().map_or(0, |t| t.id + 1);
                self.trails.push(Trail {
                    id,
                    who,
                    path: vec![],
                    at: now,
                    seen: vec![who],
                    calm: vec![who],
                    walked: false,
                });
                self.trails.len() - 1
            }
        };
        self.trails[k].at = now;
        for hex in [from, to] {
            if self.takes_marks(hex) && self.trails[k].path.last() != Some(&hex) {
                self.trails[k].path.push(hex);
            }
        }
    }

    /// Борозды заравниваются, тьма стирает их вместе с землёй, а люди смотрят под ноги.
    pub(crate) fn tend_trails(&mut self) {
        if self.trails.is_empty() || !self.tick.is_multiple_of(GLANCE) {
            return;
        }
        let (now, keeps) = (self.tick, self.law(Law::FurrowKeeps) as u64);
        let tiles = &self.tiles;
        for t in &mut self.trails {
            t.path.retain(|h| tiles.contains_key(h));
        }
        self.trails.retain(|t| now - t.at <= keeps && (!t.path.is_empty() || now - t.at <= PAUSE));
        for k in 0..self.trails.len() {
            let who = self.trails[k].who;
            let Some(at) = self.person(who).map(|o| o.pos).filter(|&at| self.is_safe(at)) else { continue };
            if self.gripped(who).is_some() {
                continue;
            }
            for s in self.settlers.iter().filter(|s| !s.asleep() && s.pos.distance(at) <= SIGHT) {
                if !self.trails[k].calm.contains(&s.id) {
                    self.trails[k].calm.push(s.id);
                }
            }
        }
        for i in 0..self.settlers.len() {
            for k in 0..self.trails.len() {
                if self.spots(&self.settlers[i], &self.trails[k]) {
                    self.come_upon(i, k);
                }
            }
        }
    }

    /// Видит ли человек эту борозду впервые: вблизи, на свету или при своём огне.
    fn spots(&self, s: &Settler, t: &Trail) -> bool {
        let able = !s.asleep() && !s.heedless() && s.spell.is_none() && self.gripped(s.id).is_none();
        let near = |h: &Hex| s.pos.distance(*h) as f32 <= self.law(Law::FurrowSeen);
        able && !t.seen.contains(&s.id) && t.path.iter().any(|h| near(h) && (s.torch > 0 || self.is_safe(*h)))
    }

    fn come_upon(&mut self, i: usize, k: usize) {
        let (id, pos, until) = (self.settlers[i].id, self.settlers[i].pos, self.tick + 40);
        self.trails[k].seen.push(id);
        // Все на глазах или уже вернулись — значит, обошлось.
        let t = &self.trails[k];
        if t.walked || t.calm.contains(&id) || self.in_sight(pos, t.who) {
            return;
        }
        self.stats.furrows += 1;
        if !self.settlers[i].holds(Truth::Dragged) {
            let odds = self.odds(Chance::FurrowLink);
            if !self.dawns(i, Glimpse::Truth(Truth::Dragged), odds) {
                self.settlers[i].speech = Some(("Что за борозда?", until));
                return;
            }
            self.discover(i, Truth::Dragged, "догадка");
        }
        self.settlers[i].speech = Some(("Борозда! Кого-то утащили!", until));
        self.log(format!("{}: борозда на земле, кого-то утащили", self.settlers[i].name));
        for s in self.settlers.iter().filter(|s| !s.asleep() && s.pos.distance(pos) <= TOLD) {
            if !self.trails[k].seen.contains(&s.id) {
                self.trails[k].seen.push(s.id);
            }
        }
    }

    /// Видно ли отсюда этого человека живым и на свободе.
    fn in_sight(&self, from: Hex, who: u32) -> bool {
        self.person(who).is_some_and(|o| o.pos.distance(from) <= SIGHT) && self.gripped(who).is_none()
    }

    /// Пойти по следу: двоих хватит, и факела должно хватить туда и обратно.
    pub(crate) fn weigh_trails(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        let unfit = s.health < 50.0 || s.hunger > 75.0 || s.fatigue > 92.0 || s.carry.is_some();
        if !s.holds(Truth::Dragged) || !s.knows_torch() || s.heedless() || unfit || self.is_high() {
            return;
        }
        for t in self.trails.iter().filter(|t| !t.walked && t.seen.contains(&s.id) && !t.calm.contains(&s.id)) {
            let Some(&end) = t.path.last() else { continue };
            let going = s.goal == Goal::Track(t.id);
            let others = self.settlers.iter().filter(|o| o.id != s.id && o.goal == Goal::Track(t.id)).count();
            let far = 2 * self.way_back(end) > TORCH_TICKS;
            if !going && (others >= 2 || far || self.in_sight(s.pos, t.who)) {
                continue;
            }
            let kind = if s.is(Trait::Kind) { 1.4 } else { 1.0 };
            let feeds = if s.holds(Truth::TakenFeeds) { 1.3 } else { 1.0 };
            options.push((Goal::Track(t.id), 1.5 * s.courage() * kind * feeds));
        }
    }

    /// Шаг по следу. Кончился он или нашёлся тот, кого искали, — дальше решают заново.
    pub(crate) fn trace(&mut self, i: usize, id: u32) -> Progress {
        let Some(k) = self.trails.iter().position(|t| t.id == id && !t.path.is_empty()) else {
            return Progress::Done;
        };
        if self.trails[k].calm.contains(&self.settlers[i].id) {
            self.settlers[i].speech = Some(("Цел! А я по следу иду…", self.tick + 40));
            return Progress::Done;
        }
        let (pos, who) = (self.settlers[i].pos, self.trails[k].who);
        let until = self.tick + 40;
        let alive = self.person(who).is_some_and(|o| o.pos.distance(pos) <= SIGHT);
        if alive || self.bodies.iter().any(|b| b.id == who && b.pos.distance(pos) <= SIGHT) {
            self.trails[k].walked = true;
            self.stats.traced += 1;
            // Уже вышел на свет сам — значит, не нашли, а встретили.
            if self.person(who).is_some_and(|o| alive && !self.is_safe(o.pos)) {
                self.let_go(who, crate::tale::Outcome::Found(self.settlers[i].id));
            }
            self.settlers[i].speech = Some((if alive { "Вот ты где! Держись!" } else { "Нет… Не успели…" }, until));
            self.log(format!("{}: след привёл куда надо", self.settlers[i].name));
            return Progress::Done;
        }
        let path = &self.trails[k].path;
        // Ближайшее место борозды, а от него — дальше, к её концу.
        let near = (0..path.len()).rev().min_by_key(|&n| path[n].distance(pos)).unwrap_or(0);
        let off = path[near].distance(pos) > 1;
        let ahead = path[near..].iter().copied().find(|h| off || h.distance(pos) > 1);
        let Some(next) = ahead else {
            self.trails[k].walked = true;
            self.stats.lost_trails += 1;
            let s = &mut self.settlers[i];
            s.speech = Some(("Дальше следа нет…", until));
            s.feel(("оборвавшийся след", -6.0), until + 1_500);
            return Progress::Done;
        };
        match self.go(i, next, 1) {
            Progress::Done => Progress::Going,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Body;

    /// Борозда уходит от света во тьму, а того, кого тащили, рядом нет.
    fn furrow() -> World {
        let mut world = World::new(1);
        world.enlighten();
        world.relight();
        let out = (0..60).find(|&q| !world.is_safe(Hex::new(q, 0))).unwrap();
        for q in 0..out + 12 {
            world.remember(Hex::new(q, 0));
            let tile = world.tiles.get_mut(&Hex::new(q, 0)).unwrap();
            (tile.terrain, tile.dark_since) = (Terrain::Grass, None);
        }
        for s in &mut world.settlers {
            (s.pos, s.carry, s.hunger, s.fatigue) = (Hex::new(out - 2, 0), None, 0.0, 0.0);
            s.truths.retain(|t| t.0 != Truth::Dragged);
        }
        let who = world.settlers[0].id;
        world.settlers[0].pos = Hex::new(out + 11, 0);
        let path = (out - 2..out + 6).map(|q| Hex::new(q, 0)).collect();
        world.trails =
            vec![Trail { id: 7, who, path, at: world.tick, seen: vec![who], calm: vec![who], walked: false }];
        world
    }

    fn tracks(world: &World, i: usize) -> bool {
        let mut options = vec![];
        world.weigh_trails(i, &mut options);
        options.iter().any(|o| o.0 == Goal::Track(7))
    }

    #[test]
    fn dragging_leaves_a_furrow_and_teaches_what_it_means() {
        let mut world = furrow();
        world.trails.clear();
        let (a, b) = (world.settlers[1].pos, world.settlers[1].pos);
        let next = Hex::new(b.q + 1, 0);
        world.plough(1, a, next);
        world.plough(1, next, Hex::new(b.q + 2, 0));
        assert_eq!(world.trails.len(), 1);
        assert_eq!(world.trails[0].path.len(), 3);
        assert!(world.settlers[1].holds(Truth::Dragged) && world.settlers[2].holds(Truth::Dragged));
        world.tiles.get_mut(&next).unwrap().terrain = Terrain::Floor;
        assert!(!world.takes_marks(next), "на голой скале следа нет");
    }

    #[test]
    fn only_who_understands_the_furrow_follows_it() {
        let mut world = furrow();
        assert!(!tracks(&world, 1), "ещё не заметил");
        world.trails[0].seen.push(world.settlers[1].id);
        assert!(!tracks(&world, 1), "заметил, но не понял");
        world.settlers[1].realize(Truth::Dragged, Source::Seen);
        assert!(tracks(&world, 1));
        world.settlers[0].pos = world.settlers[1].pos;
        assert!(!tracks(&world, 1), "все на месте — искать некого");
        // Вернулся на свет, а потом снова ушёл: кто его видел, по старой борозде не пойдёт.
        world.settlers[0].pos = Hex::new(1, 0);
        world.settlers[1].pos = Hex::new(2, 0);
        world.tick = world.tick.next_multiple_of(GLANCE);
        world.tend_trails();
        world.settlers[0].pos = Hex::new(40, 0);
        assert!(!tracks(&world, 1), "видел его целым");
    }

    #[test]
    fn the_finder_tells_those_around() {
        let mut world = furrow();
        world.settlers[1].realize(Truth::Dragged, Source::Seen);
        world.come_upon(1, 0);
        assert!(world.trails[0].seen.contains(&world.settlers[2].id));
        assert_eq!(world.stats.furrows, 1);
    }

    #[test]
    fn the_furrow_leads_to_the_lost_one_or_breaks_off() {
        for found in [true, false] {
            let mut world = furrow();
            let who = world.settlers.remove(0);
            if found {
                world.bodies.push(Body { id: who.id, name: who.name, pos: who.pos, bearer: None });
            }
            (world.settlers[0].torch, world.settlers[0].goal) = (600, Goal::Track(7));
            for _ in 0..200 {
                world.tick += 1;
                if matches!(world.trace(0, 7), Progress::Done) {
                    break;
                }
            }
            assert!(world.trails[0].walked);
            assert_eq!((world.stats.traced, world.stats.lost_trails), (found as u32, !found as u32));
        }
    }

    #[test]
    fn the_furrow_wears_away_and_the_dark_takes_it_with_the_land() {
        let mut world = furrow();
        let end = *world.trails[0].path.last().unwrap();
        world.tiles.remove(&end);
        world.tick = world.tick.next_multiple_of(GLANCE);
        world.tend_trails();
        assert_ne!(world.trails[0].path.last(), Some(&end));
        world.tick += 10 * (world.law(Law::FurrowKeeps) as u64 / 10 + 1);
        world.tend_trails();
        assert!(world.trails.is_empty());
    }
}
