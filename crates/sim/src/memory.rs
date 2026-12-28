//! Память о погибших: столбик с именем, поминки и вещь, которая досталась близким.
//!
//! Тьма забывает всё, но гекс с именем ей не стереть. Пока по человеку не
//! справили поминки или пока его вещь у теней, они зовут живых его голосом.

use crate::house::HOME_RADIUS;
use crate::lore::{Source, Truth};
use crate::settler::{FEAR_MAX, Garment};
use crate::society::Deed;
use crate::{Goal, Hex, Settler, World};

/// Столько дров уходит на столбик.
pub(crate) const POST_WOOD: u32 = 2;
const VISIT_TICKS: u64 = 2_400;
const FEELING_TICKS: u64 = 1_500;
const GRIEF: &str = "утрата";
/// Дальше этого за телом во тьму не ходят; кто понял, что поглощённый кормит тьму, идёт дальше.
const BODY_RANGE: u32 = 10;
const BODY_RANGE_WARY: u32 = 16;

/// Что говорят у столбика: новая строка — новые слова.
const WORDS: &[&str] = &["Свет помнит тебя", "Нам тебя не хватает", "У нас всё хорошо. Спи", "Я помню твой смех"];

/// Тело того, кто умер вне света. Тьма поглощает его вместе с землёй, на которой оно лежит,
/// а пока эту землю помнят, его можно вынести на свет.
#[derive(Clone, Debug)]
pub struct Body {
    pub id: u32,
    pub name: &'static str,
    pub pos: Hex,
    /// Кто несёт.
    pub bearer: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Fallen {
    pub id: u32,
    pub name: &'static str,
    /// Сколько снов увидено у этого костра: другой меры нет.
    pub sleeps: u32,
    pub(crate) at: u64,
    pub cause: &'static str,
    pub grave: Option<Hex>,
    /// Справлены ли поминки.
    pub mourned: bool,
    /// Вещь, которая ещё никому не досталась.
    pub keepsake: Option<Garment>,
    /// Вещь осталась во тьме, у теней.
    pub taken: bool,
    /// Песня, которую сложили у столбика все вместе, и сколько кругов её пели хором.
    pub song: Option<crate::song::Melody>,
    pub(crate) choir: u32,
    /// Когда у огня в последний раз пели об этом человеке.
    pub(crate) sung_at: Option<u64>,
    /// Допели ли её хоть раз.
    pub(crate) sung: bool,
    /// Каким знаком метил вещи и чем расписан столбик.
    pub(crate) mark: crate::Mark,
    pub paint: Option<crate::Paint>,
}

impl Fallen {
    /// Отпущенного тьма больше не изобразит.
    pub fn at_peace(&self) -> bool {
        self.mourned && self.keepsake.is_none()
    }
}

impl World {
    pub fn fallen(&self) -> &[Fallen] {
        &self.fallen
    }

    pub fn grave_at(&self, hex: Hex) -> Option<&Fallen> {
        self.fallen.iter().find(|f| f.grave == Some(hex))
    }

    pub(crate) fn fallen_by_id(&self, id: u32) -> Option<&Fallen> {
        self.fallen.iter().find(|f| f.id == id)
    }

    /// Провожает тех, кого не стало за этот тик.
    pub(crate) fn part(&mut self) {
        let gone = |s: &Settler| s.fear >= FEAR_MAX || s.health <= 0.0;
        if !self.settlers.iter().any(gone) {
            return;
        }
        let (dead, alive) = std::mem::take(&mut self.settlers).into_iter().partition(gone);
        self.settlers = alive;
        let people = &self.settlers;
        for f in &mut self.furniture {
            f.owner = f.owner.filter(|&id| people.iter().any(|s| s.id == id));
        }
        let dead: Vec<Settler> = dead;
        for s in dead {
            self.mourn(s);
        }
    }

    pub(crate) fn mourn(&mut self, dead: Settler) {
        let (cause, news) = match &dead {
            s if s.fear >= FEAR_MAX => ("тьма", "тьма выпила жизнь"),
            s if s.sapped == Some(crate::Sap::Hunger) => ("болезнь и голод", "болезнь и голод отняли последние силы"),
            s if s.sapped == Some(crate::Sap::Cold) => ("болезнь и холод", "болезнь и холод отняли последние силы"),
            s if s.hunger >= 100.0 => ("голод", "смерть от голода"),
            s if s.chill >= 100.0 => ("холод", "смерть от холода"),
            _ => ("раны", "смерть от ран"),
        };
        // Кто видел, как человека не стало, понимает, чьих это рук дело.
        if cause == "тьма" {
            for s in self.settlers.iter_mut().filter(|s| s.pos.distance(dead.pos) <= 12 && !s.asleep()) {
                s.realize(Truth::DarkTakes, Source::Seen);
            }
        }
        self.stats.deaths += 1;
        self.log(format!("{}: {news}", dead.name));
        // Кто остался лежать вне света, того тьма поглотит вместе с землёй, если не вынести.
        if !self.is_safe(dead.pos) {
            self.bodies.push(Body { id: dead.id, name: dead.name, pos: dead.pos, bearer: None });
        }
        self.songs_lost(&dead);
        self.blame_spirit(&dead);
        for i in 0..self.settlers.len() {
            let bond = self.bond(self.settlers[i].id, dead.id);
            // По близким горюют сильнее, но пусто становится всем.
            let pain = -(14.0 + 0.16 * bond).max(6.0);
            self.settlers[i].feel((GRIEF, pain), self.tick + 4_000);
            self.stress(i, 18.0 + 0.35 * bond.max(0.0));
            self.unresolved(i, dead.id);
        }
        // В память остаётся самая крепкая вещь.
        let own = dead.motif.and_then(|m| m.0.into_iter().find(|x| x.1 == dead.id)).map(|x| x.0);
        let mark = own.unwrap_or_else(|| dead.mark_for(None));
        let mut garments = dead.garments;
        garments.sort_by(|a, b| b.state.total_cmp(&a.state));
        let keepsake = garments.into_iter().next().map(|g| Garment { memory: g.memory.or(Some(dead.name)), ..g });
        self.fallen.push(Fallen {
            id: dead.id,
            name: dead.name,
            sleeps: dead.sleeps,
            at: self.tick,
            cause,
            grave: None,
            mourned: false,
            taken: keepsake.is_some() && !self.is_safe(dead.pos),
            song: None,
            choir: 0,
            sung_at: None,
            sung: false,
            mark,
            paint: None,
            keepsake,
        });
    }

    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Земля под телом забыта: тьма поглощает его и крепнет. Несомое не отдают: под ним свет.
    pub(crate) fn swallow_bodies(&mut self) {
        let (tiles, people) = (&self.tiles, &self.settlers);
        // Схватили несущего, или бросил сам: тело снова лежит на земле.
        let bears = |id: u32, body: u32| people.iter().any(|s| s.id == id && s.goal == Goal::Retrieve(body));
        for b in &mut self.bodies {
            b.bearer = b.bearer.filter(|&id| bears(id, b.id));
        }
        let carried = |b: &Body| b.bearer.is_some();
        let (gone, kept) =
            std::mem::take(&mut self.bodies).into_iter().partition(|b| !carried(b) && !tiles.contains_key(&b.pos));
        self.bodies = kept;
        for b in gone {
            self.dark += self.law(crate::odds::Law::Swallowed);
            self.stats.swallowed += 1;
            self.log(format!("{}: тьма больше не помнит это имя", b.name));
        }
    }

    /// Идти ли за телом во тьму. Своего не бросают, а кто понял, что поглощённый кормит тьму,
    /// идёт охотнее и дальше.
    pub(crate) fn weigh_bodies(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Retrieve(id) = s.goal
            && self.bodies.iter().any(|b| b.id == id && b.bearer.is_none_or(|x| x == s.id))
        {
            return options.push((s.goal, 1.6));
        }
        let unfit = s.health < 50.0 || s.hunger > 75.0 || s.fatigue > 92.0 || s.carry.is_some();
        if !s.knows_torch() || s.heedless() || unfit || self.is_high() {
            return;
        }
        let wary = s.holds(Truth::TakenFeeds);
        let (feeds, range) = if wary { (0.6, BODY_RANGE_WARY) } else { (0.0, BODY_RANGE) };
        for b in self.bodies.iter().filter(|b| b.bearer.is_none() && b.pos.distance(s.pos) <= range) {
            let taken = self.settlers.iter().any(|o| o.id != s.id && o.goal == Goal::Retrieve(b.id));
            if !taken {
                let dear = (self.bond(s.id, b.id) / 400.0).max(0.0);
                options.push((Goal::Retrieve(b.id), (0.7 + dear + feeds) * s.courage()));
            }
        }
    }

    /// Тело на свету: его уже не поглотят, а вещь достанется близким.
    pub(crate) fn lay_body(&mut self, i: usize, k: usize) {
        let body = self.bodies.remove(k);
        let who = self.settlers[i].name;
        self.settlers[i].feel(("вынес своего из тьмы", 8.0), self.tick + FEELING_TICKS);
        self.log(format!("{who} выносит на свет: {}", body.name));
        self.deed(i, Deed::Aid, None);
        if let Some(f) = self.fallen.iter().position(|f| f.id == body.id) {
            self.fallen[f].taken = false;
            if self.fallen[f].grave.is_some() {
                self.hand_down(f);
            }
        }
    }

    /// Чьим голосом тьма ещё может говорить.
    pub(crate) fn restless(&self) -> Option<&'static str> {
        self.fallen.iter().rev().find(|f| !f.at_peace()).map(|f| f.name)
    }

    /// Столбики ставят рядом друг с другом, в стороне от постелей, но на свету.
    pub(crate) fn grave_spot(&self) -> Option<Hex> {
        let lonely = |h: Hex| self.fallen.iter().filter_map(|f| f.grave).map(|g| g.distance(h)).min().unwrap_or(0);
        let crowded = |h: Hex| self.furniture.iter().any(|f| f.pos.distance(h) <= 1);
        self.around_fire(HOME_RADIUS + 1)
            .into_iter()
            .filter(|&h| h.distance(self.yard.pos) >= HOME_RADIUS && self.vacant(h))
            .min_by_key(|&h| (crowded(h), lonely(h), HOME_RADIUS + 1 - h.distance(self.yard.pos), h.q, h.r))
    }

    pub(crate) fn weigh_memory(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        match s.goal {
            Goal::Bury(id, _) if self.fallen_by_id(id).is_some_and(|f| f.grave.is_none()) => {
                return options.push((s.goal, 1.0));
            }
            // Начатые поминки досиживают вместе.
            Goal::Mourn(_) => return options.push((s.goal, 1.1)),
            _ => {}
        }
        if self.is_high() {
            return;
        }
        let unmarked = self.fallen.iter().find(|f| f.grave.is_none());
        let busy = self.settlers.iter().any(|o| matches!(o.goal, Goal::Bury(..)));
        if let Some(f) = unmarked
            && !busy
            && let Some(spot) = self.grave_spot()
        {
            options.push((Goal::Bury(f.id, spot), 0.8 + self.bond(s.id, f.id) / 400.0));
        }
        let wake = self.fallen.iter().find(|f| f.grave.is_some() && !f.mourned);
        if let Some(f) = wake {
            // Ждут, чтобы собралось побольше своих, но не вечно.
            let here = self.settlers.iter().filter(|o| !o.asleep() && self.is_safe(o.pos)).count();
            if here * 4 >= self.settlers.len() * 3 || self.tick - f.at > 1_500 {
                options.push((Goal::Mourn(f.id), 1.1));
            }
            return;
        }
        // Позже приходят поодиночке, к тем, кто был дорог.
        let dear = self
            .fallen
            .iter()
            .filter(|f| f.grave.is_some() && self.bond(s.id, f.id) > 10.0)
            .max_by(|a, b| self.bond(s.id, a.id).total_cmp(&self.bond(s.id, b.id)));
        if let Some(f) = dear
            && s.visited_at.is_none_or(|at| self.tick - at > VISIT_TICKS)
        {
            options.push((Goal::Mourn(f.id), 0.3 + self.bond(s.id, f.id) / 500.0));
        }
    }

    pub(crate) fn raise_post(&mut self, i: usize, id: u32, hex: Hex) -> bool {
        let Some(k) = self.fallen.iter().position(|f| f.id == id && f.grave.is_none()) else {
            return false;
        };
        self.fallen[k].grave = Some(hex);
        let (who, name) = (self.settlers[i].name, self.fallen[k].name);
        self.settlers[i].feel(("последний долг", 6.0), self.tick + FEELING_TICKS);
        self.log(format!("{who} вырезает имя: {name}"));
        self.deed(i, Deed::Name, None);
        if !self.fallen[k].taken {
            self.hand_down(k);
        }
        true
    }

    /// Рассеянная тень роняет то, что тьма отняла у людей.
    pub(crate) fn recover(&mut self) {
        if let Some(k) = self.fallen.iter().position(|f| f.taken) {
            self.fallen[k].taken = false;
            self.log(format!("Тьма вернула вещь, которая помнит имя: {}", self.fallen[k].name));
            self.hand_down(k);
        }
    }

    /// Вещь надевает самый близкий из живых; чужую память ею не заменяют.
    fn hand_down(&mut self, k: usize) {
        let Some(thing) = self.fallen[k].keepsake.take() else {
            return;
        };
        let dead = self.fallen[k].id;
        let free = |s: &&Settler| s.wears(thing.kind).is_none_or(|g| g.memory.is_none());
        let heir = self
            .settlers
            .iter()
            .filter(free)
            .max_by(|a, b| self.bond(a.id, dead).total_cmp(&self.bond(b.id, dead)))
            .map(|s| s.id);
        // Если носить некому, вещь остаётся висеть на столбике.
        let Some(i) = heir.and_then(|id| self.settlers.iter().position(|s| s.id == id)) else {
            return;
        };
        let until = self.tick + 2 * FEELING_TICKS;
        let s = &mut self.settlers[i];
        let line = format!("{}: {} на память ({})", s.name, thing.kind.label(), self.fallen[k].name);
        s.garments.retain(|g| g.kind != thing.kind);
        s.garments.push(thing);
        s.feel(("вещь, которая помнит", 8.0), until);
        self.log(line);
    }

    /// Своё место у столбика: каждому другое, чтобы встать вокруг, а не толпой.
    pub(crate) fn place_by(&self, s: &Settler, grave: Hex) -> Option<Hex> {
        let home = self.around_fires();
        let mut places: Vec<Hex> = grave
            .neighbors()
            .into_iter()
            .filter(|&h| home.contains(&h) && self.furniture_at(h).is_none() && !self.hallowed(h))
            .collect();
        // Сперва те, откуда лицо освещено огнём.
        places.sort_by_key(|h| (h.distance(self.yard.pos), h.q, h.r));
        let rank = self.settlers.iter().position(|o| o.id == s.id)?;
        places.get(rank % places.len().max(1)).copied()
    }

    pub(crate) fn words_for(&self, i: usize) -> &'static str {
        WORDS[(i + self.sea.count as usize) % WORDS.len()]
    }

    /// Вспомнить: горе легчает, а тех, кто пришёл вместе, сближает.
    pub(crate) fn remember_fallen(&mut self, i: usize, id: u32) -> bool {
        let Some(k) = self.fallen.iter().position(|f| f.id == id) else {
            return false;
        };
        let (me, now) = (self.settlers[i].id, self.tick);
        let company: Vec<u32> = self
            .settlers
            .iter()
            .filter(|o| o.id != me && o.goal == Goal::Mourn(id) && o.work > 0)
            .map(|o| o.id)
            .collect();
        if !self.fallen[k].mourned {
            self.fallen[k].mourned = true;
            self.log(format!("Поминки у огня: {}", self.fallen[k].name));
            self.mark(crate::custom::Occasion::Wake);
        }
        for &other in &company {
            self.change_bond(me, other, 4.0);
        }
        let s = &mut self.settlers[i];
        // Спетое у столбика отпускает сильнее сказанного.
        let sang = s.hum > 0;
        for m in s.moodlets.iter_mut().filter(|m| m.label == GRIEF) {
            m.value *= if sang { 0.3 } else { 0.5 };
        }
        s.loneliness = (s.loneliness - if company.is_empty() { 15.0 } else { 40.0 }).max(0.0);
        let together = self.settlers.iter().filter(|o| company.contains(&o.id) && o.hum > 0).count();
        let s = &mut self.settlers[i];
        let feeling = if sang && together > 0 {
            ("пели все вместе", 12.0)
        } else if sang {
            ("песня у столбика", 10.0)
        } else if company.is_empty() {
            ("светлая память", 6.0)
        } else {
            ("поминки вместе", 9.0)
        };
        s.feel(feeling, now + FEELING_TICKS);
        s.visited_at = Some(now);
        true
    }
}
