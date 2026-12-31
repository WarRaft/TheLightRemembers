//! Прилив тьмы: дозор и то, от чего он бережёт.
//!
//! Спящих тьма зовёт к себе: кого-то во сне, кого-то знакомым голосом.
//! Дорогу к кромке человек под чарами проходит медленно, и всё решает,
//! есть ли рядом кто-то, кто не спит.

use crate::house::HOME_RADIUS;
use crate::odds::Chance;
use crate::settler::Trait;
use crate::society::Deed;
use crate::{Goal, Hex, Piece, Settler, World, noise};

/// Чем тьма достаёт: кошмаром, сном, что уводит от огня, или знакомым голосом.
#[derive(Clone, Copy)]
enum Woe {
    Nightmare,
    Walk,
    Call,
}

const SHIFT_TICKS: u64 = 375;
const OMEN_TICKS: u64 = 50;
/// Сколько тиков чары держатся в полной темноте.
const SPELL_IN_DARK: u32 = 35;
const VOICE_RANGE: u32 = 18;
/// Дальше в полутьме не разглядеть, кто куда идёт.
const NOTICE_RANGE: u32 = 8;
/// Докуда слышно колотушку.
const KNOCK_RANGE: u32 = 8;
const SCARE_TICKS: u32 = 150;
const FEELING_TICKS: u64 = 1_500;

/// Чары, под которыми человек сам идёт во тьму.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spell {
    /// Ходит во сне.
    Dream,
    /// Идёт на голос этой тени.
    Voice(u32),
}

/// Кто стережёт и с какого тика.
#[derive(Clone, Copy, Debug)]
pub struct Watch {
    pub who: u32,
    pub since: u64,
}

/// Что может увидеть дозорный, вглядываясь во тьму: строка — новая встреча.
const SIGHTS: &[(&str, (&str, f32))] = &[
    ("Огонёк… или нет?", ("чей-то огонёк вдалеке", 7.0)),
    ("Тихо-то как", ("глухая тишина", 4.0)),
    ("Тьма дышит", ("дыхание тьмы", -4.0)),
    ("Там был мой дом", ("память о доме", -5.0)),
    ("Показалось", ("шорох за кромкой", -2.0)),
];

impl World {
    pub(crate) fn besiege(&mut self) {
        if !self.is_high() {
            if let Some(watch) = self.watch.take() {
                self.end_watch(watch.who);
            }
            for i in 0..self.settlers.len() {
                if self.settlers[i].spell.is_some() {
                    self.break_spell(i);
                }
            }
            return;
        }
        self.post_watch();
        self.fray_spells();
        if self.sea.count > 1 && self.tick.is_multiple_of(OMEN_TICKS) {
            self.omen();
        }
    }

    // --- дозор ---

    pub fn watch(&self) -> Option<Watch> {
        self.watch
    }

    pub(crate) fn on_watch(&self, id: u32) -> bool {
        self.watch.is_some_and(|w| w.who == id)
    }

    /// Дозорный, который и правда бодрствует.
    fn sentinel(&self) -> Option<&Settler> {
        self.person(self.watch?.who).filter(|s| !s.asleep() && s.spell.is_none())
    }

    fn post_watch(&mut self) {
        let Some(watch) = self.watch.filter(|w| self.person(w.who).is_some()) else {
            self.watch = None;
            if let Some(next) = self.next_watch(None) {
                self.begin_watch(next);
            }
            return;
        };
        // Уснувшего на посту сменят, только когда выйдет его срок.
        if self.watch_is_due() && self.person(watch.who).is_some_and(Settler::asleep) {
            self.watch = None;
        }
    }

    fn watch_is_due(&self) -> bool {
        self.watch.is_some_and(|w| self.tick - w.since >= SHIFT_TICKS)
    }

    /// Кого дозорному пора будить себе на смену.
    pub(crate) fn relief(&self, id: u32) -> Option<u32> {
        (self.on_watch(id) && self.watch_is_due()).then(|| self.next_watch(Some(id)))?
    }

    /// Стеречь идёт самый бодрый из тех, кто давно не стоял.
    fn next_watch(&self, not: Option<u32>) -> Option<u32> {
        if self.folk() < 2 {
            return None;
        }
        let fit = |s: &&Settler| {
            Some(s.id) != not
                && self.is_safe(s.pos)
                && s.spell.is_none()
                // Не зная, чем грозит тьма, стеречь нечего.
                && !s.heedless()
                && s.health > 50.0
                && s.hunger < 80.0
                && s.fatigue < 75.0
        };
        let burden = |s: &Settler| {
            let rested = (self.tick - s.watched_at).min(6_000) as f32 / 60.0;
            let nature = s.is(Trait::Sleepy) as i32 - s.is(Trait::Brave) as i32;
            // Лучше тот, кого не надо будить.
            s.fatigue - rested + 15.0 * nature as f32 + if s.asleep() { 35.0 } else { 0.0 }
        };
        self.kin().filter(fit).min_by(|a, b| burden(a).total_cmp(&burden(b))).map(|s| s.id)
    }

    fn begin_watch(&mut self, id: u32) {
        self.watch = Some(Watch { who: id, since: self.tick });
        let Some(i) = self.settlers.iter().position(|s| s.id == id) else {
            return;
        };
        self.settlers[i].watched_at = self.tick;
        if self.settlers[i].asleep() {
            self.rethink(i);
        }
        self.log(format!("{}: в дозоре", self.settlers[i].name));
    }

    fn end_watch(&mut self, id: u32) {
        let until = self.tick + FEELING_TICKS;
        if let Some(i) = self.settlers.iter().position(|s| s.id == id) {
            let dozed = self.settlers[i].asleep();
            let feeling = if dozed { ("сон на посту", -6.0) } else { ("дозор до конца", 7.0) };
            self.settlers[i].feel(feeling, until);
            self.deed(i, if dozed { Deed::SleptOnPost } else { Deed::Vigil }, None);
        }
    }

    /// Где дозорному встать: у лампы, которую пьют, а если тихо — дальше по кругу.
    pub(crate) fn duty(&self, s: &Settler) -> Option<(Goal, f32)> {
        let near = self.reachable(s.pos, false);
        // Лампу, которую пьют, видно, а о тени у двора скажет бубенец.
        let drunk = self.shades.iter().find_map(|x| x.drinks).or(self.alarm()).map(|h| h.to_plane());
        let turn = (self.tick / 90) as f32 * std::f32::consts::FRAC_PI_3;
        let (x, y) = drunk.unwrap_or((turn.cos() * 8.5, turn.sin() * 8.5));
        let off = |h: &Hex| {
            let at = h.to_plane();
            (at.0 - x).powi(2) + (at.1 - y).powi(2)
        };
        let post = near
            .into_keys()
            .filter(|&h| self.furniture_at(h).is_none() && !self.hallowed(h) && !self.occupied(h, s.id))
            .min_by(|a, b| off(a).total_cmp(&off(b)).then((a.q, a.r).cmp(&(b.q, b.r))))?;
        Some(if drunk.is_some() { (Goal::Drive(post), 1.5) } else { (Goal::Watch(post), 0.75) })
    }

    /// Дозорный вглядывается во тьму и что-то в ней находит.
    pub(crate) fn sight(&mut self, i: usize) {
        let (pos, now) = (self.settlers[i].pos, self.tick);
        let roll = noise::hash(self.seed ^ 67, now as i64, i as i64, 0);
        let (line, feeling) = if self.shades.iter().any(|x| !x.hidden() && x.pos.distance(pos) <= KNOCK_RANGE) {
            ("Кто там?", None)
        } else if roll.is_multiple_of(3) {
            let (line, feeling) = SIGHTS[(roll / 3 % SIGHTS.len() as u64) as usize];
            (line, Some(feeling))
        } else {
            return;
        };
        let s = &mut self.settlers[i];
        s.speech = Some((line, now + 25));
        if let Some(feeling) = feeling {
            s.feel(feeling, now + FEELING_TICKS);
        }
    }

    /// Стук колотушки: тени шарахаются, а спящим спокойнее.
    pub(crate) fn knock(&mut self, i: usize) {
        let (pos, now) = (self.settlers[i].pos, self.tick);
        let mut scared = false;
        for shade in self.shades.iter_mut().filter(|x| x.pos.distance(pos) <= KNOCK_RANGE) {
            (shade.nerve, shade.windup, shade.scare) = (0.0, 0, SCARE_TICKS);
            (shade.drinks, shade.calls) = (None, None);
            scared = true;
        }
        self.quell(pos, KNOCK_RANGE);
        for s in self.settlers.iter_mut().filter(|s| s.asleep()) {
            s.feel(("сон под охраной", 4.0), now + FEELING_TICKS);
        }
        let s = &mut self.settlers[i];
        s.boredom = (s.boredom - 8.0).max(0.0);
        let line = match () {
            _ if scared => "Прочь от света!",
            _ if matches!(s.goal, Goal::Rout(_)) => "Кыш отсюда!",
            _ => "Всё спокойно!",
        };
        s.speech = Some((line, now + 25));
    }

    // --- чары ---

    /// Тьма достаёт того, кому и так тяжело, и у каждых чар своя причина. Кошмар снится тому,
    /// у кого неспокойно на душе, и тому, кто спит на голой земле. Сон уводит того, кто лёг у самого края
    /// света. Голос зовёт того, кто тоскует, а голосом неотпущенного погибшего — тем вернее.
    /// Бросок только мерит, достала ли: спокойного, сытого сном в постели у огня она не трогает.
    pub(crate) fn omen(&mut self) {
        if self.settlers.iter().any(|s| s.spell.is_some()) {
            return;
        }
        // Пока кто-то не спит, тьма осторожнее.
        let guard = if self.sentinel().is_some() { self.odds(Chance::Guarded) } else { 1.0 };
        let restless = if self.restless().is_some() { 0.3 } else { 0.0 };
        let mut worst: Option<(f32, usize, Woe)> = None;
        for (i, s) in self.settlers.iter().enumerate() {
            let bare = self.furniture_at(s.pos).is_none_or(|f| f.piece != Piece::Bed || !f.done);
            let bare = if bare { 0.3 } else { 0.0 };
            let edge = (self.to_fire(s.pos) as f32 / HOME_RADIUS as f32).min(1.5);
            let woes = [
                (s.asleep(), s.strain / 100.0 + bare, Woe::Nightmare),
                (s.asleep(), 0.6 * edge + 0.5 * bare, Woe::Walk),
                (self.is_safe(s.pos), s.loneliness / 100.0 + restless, Woe::Call),
            ];
            for (open, dread, woe) in woes {
                if open && worst.is_none_or(|w| dread > w.0) {
                    worst = Some((dread, i, woe));
                }
            }
        }
        let Some((dread, i, woe)) = worst else { return };
        let roll = noise::hash01(self.seed ^ 71, self.tick as i64, 0, 0);
        if roll >= self.odds(Chance::Omen) * guard * dread {
            return;
        }
        match woe {
            Woe::Nightmare => self.nightmare(i),
            Woe::Walk => self.sleepwalk(i),
            Woe::Call => self.call(i),
        }
    }

    pub(crate) fn nightmare(&mut self, i: usize) {
        let now = self.tick;
        self.rethink(i);
        let s = &mut self.settlers[i];
        // Сразу не уснуть, и одному не по себе.
        s.given_up.push((Goal::Sleep, now + 120));
        s.loneliness = s.loneliness.max(70.0);
        s.speech = Some(("Нет!.. Это был сон", now + 30));
        s.feel(("кошмар", -8.0), now + FEELING_TICKS);
        let line = format!("{}: кошмар", s.name);
        self.log(line);
    }

    pub(crate) fn sleepwalk(&mut self, i: usize) {
        let pos = self.settlers[i].pos;
        // Куда уведёт сон, не угадать: может, и мимо дозорного.
        let turn = noise::hash01(self.seed ^ 73, self.tick as i64, i as i64, 0) * std::f32::consts::TAU;
        let (x, y) = pos.to_plane();
        let to = Hex::from_plane(x + turn.cos() * 28.0, y + turn.sin() * 28.0);
        self.enchant(i, Spell::Dream, to, "Солнце… вижу солнце…");
        self.log(format!("{}: сон ведёт прочь от огня", self.settlers[i].name));
    }

    /// Ближняя тень зовёт человека голосом того, кто ему дорог.
    pub(crate) fn call(&mut self, i: usize) {
        let s = &self.settlers[i];
        let (id, name, pos, now) = (s.id, s.name, s.pos, self.tick);
        let near = |x: &&mut crate::Shade| x.scare == 0 && !x.hidden() && x.pos.distance(pos) <= VOICE_RANGE;
        let dear = self
            .settlers
            .iter()
            .filter(|o| o.id != id)
            .max_by(|a, b| self.bond(id, a.id).total_cmp(&self.bond(id, b.id)))
            .map(|o| o.name);
        // Голосами неотпущенных погибших тьма говорит охотнее всего.
        let Some(voice) = self.restless().or(dear) else {
            return;
        };
        let Some(shade) = self.shades.iter_mut().filter(near).min_by_key(|x| (x.pos.distance(pos), x.id)) else {
            return;
        };
        shade.calls = Some((id, now + 60));
        let (shade, to) = (shade.id, shade.pos);

        let s = &self.settlers[i];
        let wits = if s.asleep() { 0.0 } else { 0.8 };
        // Вещь погибшего на плечах напоминает, что тьма лжёт.
        let keepsake = if s.garments.iter().any(|g| g.memory.is_some()) { 1.0 } else { 0.0 };
        let careful = if s.is(Trait::Careful) { 1.0 } else { 0.0 };
        // Подарок на шее напоминает о тех, кто у огня.
        let token = if s.charm.is_some_and(|c| c.by != id) { 0.6 } else { 0.0 };
        let odds = self.odds(Chance::Resist) * (s.courage() + wits + careful + keepsake + token);
        let resists = noise::hash01(self.seed ^ 79, now as i64, id as i64, 0) < odds;
        if resists {
            let s = &mut self.settlers[i];
            s.feel(("голос из тьмы", -5.0), now + FEELING_TICKS);
            if !s.asleep() {
                s.speech = Some(("Нет. Тебя там нет", now + 30));
            }
            self.log(format!("{name}: тьма зовёт голосом ({voice}), но зря"));
        } else {
            self.enchant(i, Spell::Voice(shade), to, "Иду… я сейчас…");
            self.log(format!("{name}: из тьмы зовёт знакомый голос ({voice})"));
        }
    }

    fn enchant(&mut self, i: usize, spell: Spell, to: Hex, line: &'static str) {
        self.rethink(i);
        let until = self.tick + 40;
        let s = &mut self.settlers[i];
        s.spell = Some((spell, to));
        (s.side, s.listening) = (None, None);
        s.speech = Some((line, until));
    }

    pub(crate) fn break_spell(&mut self, i: usize) {
        if self.settlers[i].spell.take().is_some() {
            self.rethink(i);
        }
    }

    /// Холод и темнота будят сами, но поздно: вокруг уже ничего нет.
    fn fray_spells(&mut self) {
        for i in 0..self.settlers.len() {
            let s = &self.settlers[i];
            let Some((spell, _)) = s.spell else { continue };
            let met = |id| {
                let shade = self.shades.iter().find(|x| x.id == id);
                !self.is_safe(s.pos) && shade.is_some_and(|x| x.pos.distance(s.pos) <= 2)
            };
            let caught = matches!(spell, Spell::Voice(id) if met(id));
            if s.fear < SPELL_IN_DARK && !caught {
                continue;
            }
            let name = s.name;
            self.break_spell(i);
            let (line, feeling, news) = match spell {
                Spell::Dream => ("Где я?!", "пробуждение во тьме", "пробуждение посреди тьмы"),
                Spell::Voice(id) => {
                    // Притворяться больше незачем.
                    for x in self.shades.iter_mut().filter(|x| x.id == id) {
                        (x.nerve, x.calls) = (100.0, None);
                    }
                    ("Это не ты!", "обман тьмы", "голос оказался тенью")
                }
            };
            let now = self.tick;
            let s = &mut self.settlers[i];
            s.speech = Some((line, now + 25));
            s.feel((feeling, -12.0), now + FEELING_TICKS);
            self.stats.lured += 1;
            self.stress(i, 10.0);
            self.log(format!("{name}: {news}"));
        }
    }

    /// Разбудить: того, кто уходит, — чтобы удержать, а сменщика — чтобы сменил.
    pub(crate) fn rouse(&mut self, i: usize, id: u32) -> bool {
        let (me, name, now) = (self.settlers[i].id, self.settlers[i].name, self.tick);
        let Some(j) = self.settlers.iter().position(|o| o.id == id) else {
            return false;
        };
        if self.settlers[j].spell.is_some() {
            self.break_spell(j);
            self.change_bond(me, id, 4.0);
            self.deed(i, Deed::Rescue, Some(id));
            self.settlers[i].feel(("спасение на самом краю", 10.0), now + FEELING_TICKS);
            let other = &mut self.settlers[j];
            other.speech = Some(("А?.. Куда это я?", now + 30));
            other.feel(("рука на плече", 8.0), now + FEELING_TICKS);
            let line = format!("{name} не даёт уйти во тьму ({})", other.name);
            self.stats.saved += 1;
            self.log(line);
            return true;
        }
        if !self.on_watch(me) || self.relief(me).is_none() {
            return false;
        }
        self.end_watch(me);
        self.begin_watch(id);
        self.settlers[j].speech = Some(("Уже иду…", now + 25));
        true
    }

    /// Что крикнет тот, кто будит.
    pub(crate) fn wake_call(&self, id: u32) -> &'static str {
        match self.person(id).and_then(|o| o.spell) {
            Some((Spell::Dream, _)) => "Проснись! Там тьма!",
            Some((Spell::Voice(_), _)) => "Не ходи, это тень!",
            None => "Твоя смена",
        }
    }

    /// Увидевший, как кто-то уходит во тьму, бросает всё.
    pub(crate) fn weigh_rescue(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if s.asleep() || s.heedless() {
            return;
        }
        for o in self.settlers.iter().filter(|o| o.id != s.id && o.spell.is_some()) {
            let helped = self.settlers.iter().any(|x| x.id != s.id && x.goal == Goal::Rouse(o.id));
            if !helped && o.pos.distance(s.pos) <= NOTICE_RANGE {
                let weight = if self.is_safe(o.pos) { 3.0 } else { 2.2 * s.courage() };
                options.push((Goal::Rouse(o.id), weight));
            }
        }
    }
}
