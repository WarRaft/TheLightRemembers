//! Запись знаний: знаки на коре переживают тех, кто их вырезал.
//!
//! Знак режут сколом на куске коры. Тьма вырезанного не стирает, но и правды знак не
//! обещает: вырезать можно и слух. Чтобы узнать, что там, нужно подойти и прочесть.

use crate::fruit::Savour;
use crate::house::HOME_RADIUS;
use crate::lore::{Belief, Source, Thing, Truth};
use crate::odds::{Chance, Glimpse};
use crate::society::Value;
use crate::{Aspect, Cut, Food, Goal, Hex, Item, Settler, Tool, World};

/// Сколько знаков помещается на одном месте.
pub const SIGNS: usize = 8;
/// О более слабом действии еды не пишут.
const NOTEWORTHY: f32 = 0.35;
const FEELING_TICKS: u64 = 1_500;
/// С какого расстояния узнают вырезанное, если и так это знают.
const GLANCE: u32 = 2;
/// За сколько незаписанное начинает донимать в полную силу и насколько сильно.
const BROOD_TICKS: u64 = 4_800;
const BROOD: f32 = 0.15;

#[derive(Clone, Copy, Debug)]
pub enum Note {
    Truth(Truth),
    Food(Food, Savour),
    /// Предостережение мастера: чего не делать. Сам секрет словами не передать.
    Way(Aspect),
}

impl Note {
    /// Об одном ли и том же речь, пусть и по-разному.
    fn same_subject(&self, other: &Note) -> bool {
        match (self, other) {
            (Note::Truth(a), Note::Truth(b)) => a == b,
            (Note::Food(a, _), Note::Food(b, _)) => a == b,
            (Note::Way(a), Note::Way(b)) => a == b,
            _ => false,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Note::Truth(truth) => {
                let (what, how) = truth.label();
                format!("{what} = {how}")
            }
            Note::Food(food, savour) => format!("{} = {}", food.label(), savour.gist()),
            Note::Way(aspect) => aspect.warning(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sign {
    pub(crate) id: u32,
    pub note: Note,
    /// Кто вырезал.
    pub by: u32,
}

/// Место, где стоят резные доски.
#[derive(Clone, Debug)]
pub struct Tablet {
    pub pos: Hex,
    pub signs: Vec<Sign>,
}

impl Settler {
    /// Сколько знаков здесь человек ещё не читал.
    pub(crate) fn unread(&self, tablet: &Tablet) -> usize {
        tablet.signs.iter().filter(|s| !self.read.contains(&s.id)).count()
    }

    /// Знает ли человек то же самое и без доски: такое узнают с одного взгляда.
    fn recognizes(&self, note: &Note) -> bool {
        match note {
            Note::Truth(truth) => self.holds(*truth),
            Note::Food(food, savour) => self.belief(*food).is_some_and(|b| b.savour.gist() == savour.gist()),
            Note::Way(aspect) => self.warned(*aspect),
        }
    }

    /// Неправда на доске видна только тому, кто пробовал сам.
    fn disproves(&self, note: &Note) -> bool {
        let Note::Food(food, savour) = note else { return false };
        self.tasted(*food) && self.belief(*food).is_some_and(|b| b.savour.gist() != savour.gist())
    }
}

impl World {
    pub fn tablets(&self) -> &[Tablet] {
        &self.tablets
    }

    pub fn tablet_at(&self, hex: Hex) -> Option<&Tablet> {
        self.tablets.iter().find(|t| t.pos == hex)
    }

    /// Стоит ли здесь то, что тьме не стереть: столбик с именем или резная доска.
    pub(crate) fn hallowed(&self, hex: Hex) -> bool {
        self.grave_at(hex).is_some() || self.tablet_at(hex).is_some()
    }

    /// Имя и живого, и погибшего.
    pub fn name_of(&self, id: u32) -> Option<&'static str> {
        self.person(id).map(|p| p.name).or_else(|| self.fallen_by_id(id).map(|f| f.name))
    }

    /// Что человек вырезал бы: сперва исправил бы неправду, потом записал главное,
    /// потом — чем полезна и чем опасна еда. Пока не прочёл чужого, своего не пишет.
    pub(crate) fn note_from(&self, s: &Settler) -> Option<Note> {
        if self.tablets.iter().any(|t| s.unread(t) > 0) {
            return None;
        }
        let carved = || self.tablets.iter().flat_map(|t| &t.signs).map(|s| &s.note);
        if let Some(&Note::Food(food, _)) = carved().find(|n| s.disproves(n)) {
            return s.belief(food).map(|b| Note::Food(food, b.savour));
        }
        let fresh = |note: &Note| !carved().any(|n| n.same_subject(note));
        let learnt = Truth::VITAL.into_iter().filter(|t| !Truth::INBORN.contains(t) && s.holds(*t));
        let ways = Aspect::ALL.into_iter().filter(|&a| s.knows_how(a)).map(Note::Way);
        learnt.map(Note::Truth).chain(ways).find(fresh).or_else(|| {
            let strong = s.lore.iter().filter(|b| b.savour.force.abs() > NOTEWORTHY || !b.savour.edible);
            let strong = strong.filter(|b| fresh(&Note::Food(b.food, b.savour)));
            let best = strong.max_by(|a, b| a.savour.force.abs().total_cmp(&b.savour.force.abs()))?;
            Some(Note::Food(best.food, best.savour))
        })
    }

    /// Уже начатое место: там, где написана неправда, или там, где ещё есть куда писать.
    fn begun_for(&self, note: &Note) -> Option<Hex> {
        let wrong = self.tablets.iter().find(|t| t.signs.iter().any(|s| s.note.same_subject(note)));
        wrong.or_else(|| self.tablets.iter().find(|t| t.signs.len() < SIGNS)).map(|t| t.pos)
    }

    /// Где вырезать: на начатом месте, а если такого нет — на новом.
    fn place_for(&self, note: &Note) -> Option<Hex> {
        if let Some(pos) = self.begun_for(note) {
            return self.is_safe(pos).then_some(pos);
        }
        let near = |h: Hex| self.furniture.iter().filter(|f| f.pos.distance(h) <= 1).count();
        let table = self.table();
        self.around_fire(HOME_RADIUS)
            .into_iter()
            .filter(|&h| self.vacant(h) && table.is_none_or(|t| t.distance(h) > 1))
            .min_by_key(|&h| (near(h), h.distance(self.yard.pos), h.q, h.r))
    }

    /// Насколько тянет записать это. Чем меньше своих это помнит, тем скорее оно забудется, а кто уже терял людей,
    /// тот знает, как это бывает. Пока знаков мало, каждый дорог, потом к ним привыкают. А то, что так и не записали,
    /// не даёт покоя: чем дольше откладывают, тем сильнее.
    fn urge_to_write(&self, s: &Settler, note: &Note) -> f32 {
        let remembers = |o: &&Settler| match note {
            Note::Truth(t) => o.holds(*t),
            Note::Food(food, _) => o.belief(*food).is_some(),
            Note::Way(a) => o.knows_how(*a),
        };
        let kept = self.kin().filter(remembers).count() as f32 / self.folk().max(1) as f32;
        let loss = if self.fallen.is_empty() { 0.0 } else { 0.1 };
        let signs: usize = self.tablets.iter().map(|t| t.signs.len()).sum();
        let news = 0.16 * (1.0 - signs as f32 / SIGNS as f32).max(0.0);
        // Кому спать не на чем, тому сперва постель, а потом уж знаки.
        let settled = self.lacks_at_home(s.id) != Some(crate::house::Piece::Bed);
        let brooding =
            s.unsaid.filter(|_| settled).map_or(0, |since| self.tick.saturating_sub(since)).min(BROOD_TICKS) as f32;
        let brooding = BROOD * brooding / BROOD_TICKS as f32;
        0.26 + 0.1 * s.cares(Value::Duty) + loss + 0.1 * (1.0 - kept).max(0.0) + news + brooding
    }

    /// То же, пока знак ещё не на чем вырезать.
    pub(crate) fn urge_for_bark(&self, s: &Settler) -> f32 {
        let note = self.note_from(s).filter(|_| s.holds(Truth::Writing));
        note.map_or(0.0, |note| self.urge_to_write(s, &note))
    }

    /// Писать есть что, а нечем или не на чем. Знак царапают камнем прямо по скале, и от неё отлетает скол,
    /// а потом пробуют скол на стволе. Что из этого выйдет, заранее не знают.
    fn seek_means(&self, i: usize) -> Option<(Goal, f32)> {
        let s = &self.settlers[i];
        if s.carry.is_some() {
            return None;
        }
        let rock = self.nearest_rock(s.pos);
        let tries = [(Tool::Hand, Thing::Rock), (Tool::Stone, Thing::Rock), (Tool::Flake, Thing::Trunk)];
        let (tool, thing) = tries.into_iter().find(|&(tool, thing)| !s.holds(Truth::Yields(tool, thing)))?;
        let busy = self.others_after(i, |g| matches!(g, Goal::Probe(a, b, _) if (a, b) == (tool, thing))) > 0.0;
        if busy || !self.can_arm(s, tool, rock.is_some()) {
            return None;
        }
        let hex = match thing {
            Thing::Rock => rock?,
            _ => self.nearest_bark(i).map(|(_, q, r)| Hex::new(q, r))?,
        };
        let urge = self.urge_to_write(s, &self.note_from(s)?);
        Some((Goal::Probe(tool, thing, hex), urge - 0.01 * s.pos.distance(hex) as f32))
    }

    pub(crate) fn weigh_records(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        match s.goal {
            // Кто режет вполсилы, чтобы не будить других, всё равно доводит до конца, а не уносит кору обратно.
            Goal::Inscribe(_) => return options.push((s.goal, 0.8)),
            Goal::Read(_) => return options.push((s.goal, 0.6)),
            _ => {}
        }
        let unread = self.tablets.iter().filter(|t| self.is_safe(t.pos)).map(|t| (s.unread(t), t.pos));
        if let Some((n, pos)) = unread.filter(|u| u.0 > 0).max_by_key(|&(n, h)| (n, h.q, h.r)) {
            // Чем меньше человек знает о мире, тем важнее ему зарубки.
            let need = if s.heedless() { 0.35 } else { 0.0 };
            // Незнакомый рисунок манит, а то, что и так знаешь, подождёт.
            let signs = self.tablet_at(pos).map_or(&[][..], |t| &t.signs);
            let strange = signs.iter().any(|x| !s.read.contains(&x.id) && !s.recognizes(&x.note));
            let lure = if strange { 0.15 } else { 0.0 };
            options.push((Goal::Read(pos), 0.25 + 0.05 * n as f32 + need + lure));
            return;
        }
        let busy = self.settlers.iter().any(|o| matches!(o.goal, Goal::Inscribe(_)));
        // Кто не додумался, что знак хранит знание, коры не режет.
        if busy || !s.holds(Truth::Writing) || self.is_high() {
            return;
        }
        let blunt = !s.has_flake && !s.holds(Truth::Yields(Tool::Stone, Thing::Rock));
        if blunt || self.stock(Item::Wood(Cut::Bark)) == 0 {
            return options.extend(self.seek_means(i));
        }
        if let Some((hex, urge)) =
            self.note_from(s).and_then(|note| Some((self.place_for(&note)?, self.urge_to_write(s, &note))))
        {
            options.push((Goal::Inscribe(hex), urge));
        }
    }

    /// Вырезать знак. Что именно, решают уже со сколом в руке.
    pub(crate) fn inscribe(&mut self, i: usize, hex: Hex) -> bool {
        let fits = |n: &Note| self.begun_for(n).is_none_or(|begun| begun == hex);
        let Some(note) = self.note_from(&self.settlers[i]).filter(fits) else {
            return false;
        };
        let (me, name) = (self.settlers[i].id, self.settlers[i].name);
        self.last_sign += 1;
        let sign = Sign { id: self.last_sign, note, by: me };
        self.settlers[i].read.push(sign.id);
        self.settlers[i].unsaid = None;
        let k = self.tablets.iter().position(|t| t.pos == hex).unwrap_or_else(|| {
            self.tablets.push(Tablet { pos: hex, signs: Vec::new() });
            self.tablets.len() - 1
        });
        let signs = &mut self.tablets[k].signs;
        let old = signs.iter().position(|s| s.note.same_subject(&note));
        match old {
            Some(at) => signs[at] = sign,
            None => signs.push(sign),
        }
        self.stats.carved += 1;
        self.settlers[i].feel(("след на дереве", 6.0), self.tick + FEELING_TICKS);
        let verb =
            if old.is_some() { "исправляет на доске" } else { "вырезает на доске" };
        self.log(format!("{name} {verb}: {}", note.label()));
        true
    }

    /// Как додумываются до письма. Знаки уже есть — столбик с именем над могилой и след на глине:
    /// человека нет, а память о нём осталась. Мысль, что так можно сохранить и знание, приходит тому,
    /// кому есть что хранить, и тем вернее, чем чаще он такое видел.
    pub(crate) fn notice_marks(&mut self, i: usize) {
        let s = &self.settlers[i];
        let worth = Truth::VITAL.iter().any(|t| !Truth::INBORN.contains(t) && s.holds(*t));
        if s.holds(Truth::Writing) || s.asleep() || !worth {
            return;
        }
        let pos = s.pos;
        let grave = pos.neighbors().into_iter().chain([pos]).any(|h| self.grave_at(h).is_some());
        let clay = self.tiles.get(&pos).and_then(Thing::at) == Some(Thing::Clay);
        let (chance, line) = match () {
            _ if grave => (Chance::NameKeeps, "Имя на столбике помнит… А если вырезать и то, что знаем?"),
            _ if clay => (Chance::Footprint, "След остался, а того, кто прошёл, уже нет… Так и знак останется!"),
            _ => return,
        };
        if self.dawns(i, Glimpse::Truth(Truth::Writing), self.odds(chance)) {
            self.discover(i, Truth::Writing, "догадка");
            self.settlers[i].speech = Some((line, self.tick + 60));
        }
    }

    /// Есть что записать — мысль об этом сидит в голове, пока её не вырежут. Записывать нечего — не о чем и думать.
    pub(crate) fn brood(&mut self, i: usize) {
        let s = &self.settlers[i];
        let since = s.unsaid.unwrap_or(self.tick);
        let has = s.holds(Truth::Writing) && self.note_from(s).is_some();
        // Пока на доске есть непрочитанное, своё не забывают, а откладывают.
        let waits = s.unsaid.is_some() && self.tablets.iter().any(|t| s.unread(t) > 0);
        self.settlers[i].unsaid = (has || waits).then_some(since);
    }

    /// Проходя мимо доски, знакомое узнают сразу. Садиться и читать приходится только новое.
    pub(crate) fn glance_at_signs(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        for k in 0..self.tablets.len() {
            let hex = self.tablets[k].pos;
            if hex.distance(pos) > GLANCE || !self.is_safe(hex) {
                continue;
            }
            let s = &mut self.settlers[i];
            for sign in &self.tablets[k].signs {
                if !s.read.contains(&sign.id) && s.recognizes(&sign.note) {
                    s.read.push(sign.id);
                    s.realize(Truth::Writing, Source::Carved(sign.by));
                }
            }
        }
    }

    /// Прочесть всё, чего ещё не читал. Своему опыту верят больше, чем доске.
    pub(crate) fn peruse(&mut self, i: usize, hex: Hex) -> bool {
        let Some(tablet) = self.tablet_at(hex) else { return false };
        let s = &self.settlers[i];
        let (me, name) = (s.id, s.name);
        let fresh: Vec<Sign> = tablet.signs.iter().filter(|x| !s.read.contains(&x.id)).cloned().collect();
        let mut learnt = Vec::new();
        let mut lie = false;
        for sign in fresh {
            // Прочёл знак — понял, что знак хранит знание.
            self.settlers[i].realize(Truth::Writing, Source::Carved(sign.by));
            if let Note::Way(aspect) = sign.note {
                self.settlers[i].read.push(sign.id);
                if self.read_knack(i, aspect, sign.by) {
                    learnt.push(sign);
                }
                continue;
            }
            let s = &mut self.settlers[i];
            s.read.push(sign.id);
            lie |= s.disproves(&sign.note);
            let news = match sign.note {
                Note::Truth(truth) => {
                    let news = !s.holds(truth);
                    s.realize(truth, Source::Carved(sign.by));
                    news
                }
                Note::Way(_) => false,
                Note::Food(food, savour) => {
                    // Исправленный знак переубеждает того, кто знал это с доски.
                    let news = s.belief(food).is_none_or(|b| b.carved && b.savour.gist() != savour.gist());
                    if news {
                        s.lore.retain(|b| b.food != food);
                        s.lore.push(Belief { food, savour, told_by: Some(sign.by), sure: false, carved: true });
                    }
                    news
                }
            };
            if news {
                learnt.push(sign);
            }
        }
        let until = self.tick + FEELING_TICKS;
        let mut line = None;
        if let Some(first) = learnt.first() {
            for sign in &learnt {
                self.change_regard(me, sign.by, (0.0, 0.0, 3.0));
            }
            let more = if learnt.len() > 1 { format!(" и ещё {}", learnt.len() - 1) } else { String::new() };
            self.stats.perused += learnt.len() as u32;
            self.log(format!("{name} узнаёт с доски: {}{more}", first.note.label()));
            let gone = learnt.iter().any(|s| self.person(s.by).is_none());
            let feeling =
                if gone { ("голос тех, кого нет", 8.0) } else { ("чужая мудрость", 5.0) };
            self.settlers[i].feel(feeling, until);
            line = Some("Вот оно что!");
        }
        if lie {
            line = Some("Да это же неправда!");
        }
        if let Some(line) = line {
            self.settlers[i].speech = Some((line, self.tick + 40));
        }
        true
    }
}
