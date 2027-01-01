//! Рассказы у костра: об охоте и о спасении, а на общем вечере и о будничном (`story.rs`). Кто вернулся живым, тому есть что рассказать, а остальные подсаживаются.
//!
//! Рассказывают то, что было, а не готовый вывод. Если рассказчик сам всё понял, он это и скажет,
//! и дослушавшие запомнят. Не понял — догадаться может любой из слушателей, а то и сам рассказчик,
//! пока говорит. Один и тот же случай дважды одному человеку не рассказывают, а старый забывается.
//!
//! О спасении рассказывают того, кто отбил или нашёл. Рассказчик снова благодарен, а слушатели узнают,
//! на кого можно положиться, даже если сами ничего не видели.

use crate::craft::{Aspect, SIGHT};
use crate::fruit::Food;
use crate::lore::{Source, Truth};
use crate::odds::{Chance, Glimpse, Law};
use crate::settler::Trait;
use crate::society::Deed;
use crate::story::{self, Script};
use crate::{Action, Goal, Settler, World};

/// Сколько тиков длится рассказ и сколько из них ждут, пока подсядут.
pub(crate) const TALE_TICKS: u32 = 240;
const HUSH_TICKS: u32 = 60;
/// Сколько ещё ждут того, кто уже идёт к огню.
const PATIENCE: u64 = 150;
/// Подсевший позже начала уже не поймёт, и столько надо прослушать, чтобы было о чём подумать.
const LATE: u32 = 120;
const HEARD: u32 = 100;
/// Сколько своих должно быть рядом, чтобы рассказывать об охоте. О спасении расскажут и одному.
const COMPANY: usize = 2;
/// Начатый рассказ мелкие дела не перебивают, только беда.
const ENGROSSED: f32 = 0.95;
/// Как долго у костра не рассказывают снова.
const REST: u64 = 1_500;
/// На общем вечере рассказы идут один за другим.
const BREATH: u64 = 100;
/// А если слушать было некому, пробуют снова через столько.
const AGAIN: u64 = 400;
/// Столько тиков зов из темноты ещё стоит в ушах.
const CRY: u64 = 80;
const FEELING_TICKS: u64 = 1_500;
/// Кого нашли по следу и тут же отбили, для того это один случай.
const SAME: u64 = 300;
/// На сколько шагов от схваченного факел своего ещё жжёт тень.
const TORCHLIT: u32 = 4;

/// Что было: чем кончилась охота или хватка, что нашлось и что не вышло.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Ушёл за тенью далеко, руки начали таять, вернулся ни с чем.
    Empty,
    /// Гнался за одной, а кинулась другая.
    Struck,
    /// Тень растаяла на свету.
    Slain,
    /// Вырвался из хватки сам.
    Torn,
    /// Тень тащила через свет, обожглась и выпустила.
    Scorched,
    /// Отбил вот этот человек.
    Saved(u32),
    /// Нашёл по борозде вот этот человек.
    Found(u32),
    /// Попробовал новый плод, и вышло хорошо или плохо.
    Bite(Food, bool),
    /// Скрутило живот: от гнилого или от лужи.
    Gripe(bool),
    /// Сырой горшок треснул в огне.
    Crack,
    /// Порезался: рука устала.
    Cut,
    /// Не вышло в ремесле: что делал и как.
    Flop(Aspect, u8),
    /// Нашёл то, чего ещё никто не знал.
    Find(Truth),
    /// Зверёк взял еду с руки, и зверька не стало вместе с норой.
    Tamed,
    Missed,
    /// Большой зверь дал почесать бок, сбил с ног, вывернул грядку.
    Scratched,
    Gored,
    Uprooted,
    /// Тронул плешивого зверя, и рука зачесалась.
    Itch,
}

impl Outcome {
    /// Чему учит такой случай. О вкусе плода и о ремесле учат по-своему.
    fn moral(self) -> Option<Truth> {
        Some(match self {
            Outcome::Empty => Truth::Lures,
            Outcome::Struck => Truth::Pack,
            Outcome::Slain | Outcome::Scorched => Truth::LightMelts,
            Outcome::Torn | Outcome::Saved(_) | Outcome::Found(_) => Truth::Dragged,
            Outcome::Gripe(true) => Truth::RotGripes,
            Outcome::Gripe(false) => Truth::StillGripes,
            Outcome::Crack => Truth::WetCracks,
            Outcome::Cut => Truth::TiredCuts,
            Outcome::Find(truth) => truth,
            Outcome::Gored => Truth::RooterBristles,
            Outcome::Uprooted => Truth::RooterFinds,
            Outcome::Itch => Truth::BaldItches,
            Outcome::Bite(..) | Outcome::Flop(..) | Outcome::Tamed | Outcome::Missed | Outcome::Scratched => {
                return None;
            }
        })
    }

    /// Кому рассказчик обязан спасением.
    fn savior(self) -> Option<u32> {
        match self {
            Outcome::Saved(id) | Outcome::Found(id) => Some(id),
            _ => None,
        }
    }

    /// Из хватки ли эта история.
    fn is_grip(self) -> bool {
        matches!(self, Outcome::Torn | Outcome::Scorched | Outcome::Saved(_) | Outcome::Found(_))
    }

    /// Будничное: ради такого от дел не отрывают, оно ждёт общего вечера.
    fn is_everyday(self) -> bool {
        !self.is_grip() && !matches!(self, Outcome::Empty | Outcome::Struck | Outcome::Slain)
    }

    /// Удача ли это, если о будничном.
    fn is_lucky(self) -> bool {
        matches!(self, Outcome::Find(_) | Outcome::Bite(_, true) | Outcome::Tamed | Outcome::Scratched)
    }

    /// О том же ли это: из всех хваток рассказывают последнюю, чем бы она ни кончилась. Так же и с неудачами
    /// в ремесле, и с новыми плодами, хорошими и плохими порознь.
    fn alike(self, other: Outcome) -> bool {
        match (self, other) {
            (Outcome::Bite(_, a), Outcome::Bite(_, b)) => a == b,
            (Outcome::Flop(..), Outcome::Flop(..)) => true,
            _ => self == other || self.is_grip() && other.is_grip(),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Outcome::Empty => "как тень уводила в темноту",
            Outcome::Struck => "как сбоку кинулась вторая тень",
            Outcome::Slain => "как тень растаяла на свету",
            Outcome::Torn => "как удалось вырваться из хватки",
            Outcome::Scorched => "как тень обожглась и выпустила",
            Outcome::Saved(_) => "как пришла помощь",
            Outcome::Found(_) => "как нашли по следу",
            Outcome::Bite(_, true) => "какой вкусный нашёлся плод",
            Outcome::Bite(_, false) => "какой негодный попался плод",
            Outcome::Gripe(_) => "как скрутило живот",
            Outcome::Crack => "как треснул горшок",
            Outcome::Cut => "как сорвалась усталая рука",
            Outcome::Flop(..) => "как не вышло",
            Outcome::Find(_) => "о находке",
            Outcome::Tamed => "как зверёк взял еду с руки",
            Outcome::Missed => "о зверьке, которого больше нет",
            Outcome::Scratched => "как зверь подставил бок",
            Outcome::Gored => "как зверь сбил с ног",
            Outcome::Uprooted => "как вывернули грядку",
            Outcome::Itch => "как зачесалась рука",
        }
    }
}

/// Случай, который человек пережил сам.
#[derive(Clone, Debug)]
pub(crate) struct Tale {
    pub what: Outcome,
    pub at: u64,
    /// Кто его уже слышал.
    pub heard: Vec<u32>,
}

impl World {
    /// Рассказ по частям и то, что говорит сделавший вывод.
    fn script(&self, what: Outcome) -> Script {
        let (lines, insight) = match what {
            Outcome::Bite(food, _) => return self.bite_script(food),
            Outcome::Gripe(rotten) => return story::gripe_script(rotten),
            Outcome::Crack => return story::CRACK,
            Outcome::Cut => return story::CUT,
            Outcome::Tamed => return story::TAMED,
            Outcome::Missed => return story::MISSED,
            Outcome::Scratched => return story::SCRATCHED,
            Outcome::Gored => return story::GORED,
            Outcome::Uprooted => return story::UPROOTED,
            Outcome::Itch => return story::ITCH,
            Outcome::Flop(aspect, choice) => return story::flop_script(aspect, choice),
            Outcome::Find(truth) => {
                return story::find_script(truth).expect("рассказывают только то, о чём есть история");
            }
            Outcome::Empty => (
                ["Тень — от меня, я — за ней…", "Гляжу: огня уже не видно", "Руки тают… и бегом домой!"],
                "В темноте за ней не угнаться",
            ),
            Outcome::Struck => (
                ["Иду за одной, она уже рядом…", "И тут сбоку — вторая!", "Еле ноги уношу…"],
                "Значит, по одной они не ходят",
            ),
            Outcome::Slain => (
                ["Хватаю её, а она рвётся!", "Держу, тащу на свет…", "Дымится — и нет её!"],
                "Так вот чего они боятся!",
            ),
            Outcome::Scorched => (
                ["Схватила — не вырваться!", "Держит, а сама дымится…", "Обожглась — и выпустила!"],
                "Так вот чего они боятся!",
            ),
            Outcome::Torn => (
                ["Схватила — и во тьму!", "Упираюсь, рвусь из лап…", "Ещё рывок — и на воле!"],
                "Увидите борозду — ищите по ней",
            ),
            Outcome::Saved(_) => (
                ["Схватила — и во тьму!", "Кричу, а сил уже нет…", "И тут свои! Отбили меня!"],
                "Увидите борозду — ищите по ней",
            ),
            Outcome::Found(_) => (
                ["Темно, огня не видно…", "Куда идти — не знаю…", "Вдруг факел! Нашли по следу!"],
                "Увидите борозду — ищите по ней",
            ),
        };
        Script { lines, insight }
    }

    /// Запомнить случай. Такой же прежний он вытесняет: рассказывают последний.
    pub(crate) fn live_through(&mut self, i: usize, what: Outcome) {
        let (at, fades) = (self.tick, self.law(Law::TaleFades) as u64);
        let tales = &mut self.settlers[i].tales;
        let found = |t: &Tale| matches!(t.what, Outcome::Found(_)) && at - t.at <= SAME;
        if what.is_grip() && tales.iter().any(found) {
            return;
        }
        tales.retain(|t| !t.what.alike(what) && at < t.at + fades);
        tales.push(Tale { what, at, heard: Vec::new() });
    }

    /// Хватка кончилась, и человек жив: будет что рассказать.
    pub(crate) fn let_go(&mut self, who: u32, what: Outcome) {
        if let Some(i) = self.settlers.iter().position(|s| s.id == who) {
            self.live_through(i, what);
        }
    }

    /// Тень обожглась и выпустила добычу. Светил ли ей в глаза тот, кто прибежал на помощь?
    pub(crate) fn singed(&mut self, who: u32, shade: u32) {
        let Some(at) = self.person(who).map(|s| s.pos) else { return };
        let comes = |g: Goal| match g {
            Goal::Help(id) | Goal::Escort(id) | Goal::Back(id) => id == who,
            Goal::Fight(id) | Goal::Catch(id) => id == shade,
            _ => false,
        };
        let lit = |s: &&Settler| s.id != who && s.torch > 0 && comes(s.goal) && s.pos.distance(at) <= TORCHLIT;
        let friend = self.settlers.iter().filter(lit).min_by_key(|s| (s.pos.distance(at), s.id)).map(|s| s.id);
        self.let_go(who, friend.map_or(Outcome::Scorched, Outcome::Saved));
    }

    /// Самый свежий случай, которого кто-то из сидящих рядом ещё не слышал, и сколько таких.
    /// Будничное рассказывают на общем вечере и после того, что пострашнее.
    fn tale_to_tell(&self, s: &Settler) -> Option<(Outcome, usize)> {
        let fades = self.law(Law::TaleFades) as u64;
        let near = |o: &&Settler| {
            o.id != s.id
                && !o.asleep()
                && o.hearth == s.hearth
                && self.is_safe(o.pos)
                && o.pos.distance(s.pos) <= SIGHT
                && !self.avoids(o, s.id)
        };
        let around: Vec<u32> = self.settlers.iter().filter(near).map(|o| o.id).collect();
        // Рассказ об охоте — для круга, но новым он может быть хоть для одного.
        let circle = around.len() >= COMPANY.min(self.folk() - 1).max(1);
        let evening = self.yard.evening.is_some();
        let fits = |t: &&Tale| match t.what {
            // Пока живот болит, о нём не рассказывают, а жалуются.
            Outcome::Gripe(_) if s.gut > 0.0 => false,
            what if what.is_everyday() => evening,
            what => circle || what.is_grip(),
        };
        let fresh = || s.tales.iter().rev().filter(|t| self.tick < t.at + fades).filter(fits);
        let ordered = fresh().filter(|t| !t.what.is_everyday()).chain(fresh().filter(|t| t.what.is_everyday()));
        ordered.map(|t| (t.what, around.iter().filter(|id| !t.heard.contains(id)).count())).find(|&(_, new)| new > 0)
    }

    /// Рассказывает ли сейчас этот человек, и сколько уже.
    fn telling(&self, id: u32) -> Option<u32> {
        let tells = |s: &&Settler| s.id == id && s.goal == Goal::Tale(id) && s.plan.front() == Some(&Action::Tale(id));
        self.settlers.iter().find(tells).map(|s| s.work).filter(|&w| w > 0)
    }

    /// Кто сидит и слушает.
    fn audience(&self, id: u32) -> Vec<usize> {
        let hears = |s: &Settler| s.id != id && s.plan.front() == Some(&Action::Tale(id)) && s.work > 0;
        (0..self.settlers.len()).filter(|&j| hears(&self.settlers[j])).collect()
    }

    /// Зовёт ли кто-то из темноты: тут не до рассказов и не до песен.
    pub(crate) fn cry_from_dark(&self) -> bool {
        let calls = |o: &Settler| !self.is_safe(o.pos) && o.called_at.is_some_and(|at| self.tick - at <= CRY);
        self.settlers.iter().any(calls)
    }

    /// Рассказать, что с ним было, или подсесть к тому, кто рассказывает.
    pub(crate) fn weigh_tale(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if self.is_high() || s.carry.is_some() || s.hunger > 75.0 {
            return;
        }
        if self.cry_from_dark() {
            return;
        }
        if let Goal::Tale(_) = s.goal {
            return options.push((s.goal, ENGROSSED));
        }
        if s.fatigue > 80.0 || self.on_watch(s.id) {
            return;
        }
        // У другого костра свой рассказчик: через тьму не слушают.
        let ours = |o: &Settler| o.id != s.id && o.hearth == s.hearth;
        let near = |o: &Settler| ours(o) && o.pos.distance(s.pos) <= SIGHT && !self.avoids(s, o.id);
        let teller = self.settlers.iter().find(|o| near(o) && self.telling(o.id).is_some_and(|w| w < LATE));
        if let Some(o) = teller {
            let pull = 0.55 + 0.15 * s.loneliness / 100.0 + 0.20 * s.boredom / 100.0 + 0.10 * s.curiosity();
            return options.push((Goal::Tale(o.id), pull));
        }
        let busy = |g: Goal| matches!(g, Goal::Drum | Goal::Recall(_) | Goal::Tale(_));
        let rest = if self.yard.evening.is_some() { BREATH } else { REST };
        if self.settlers.iter().any(|o| busy(o.goal)) || self.tick < self.yard.told_at + rest || self.would_disturb(s) {
            return;
        }
        let Some((_, listeners)) = self.tale_to_tell(s) else { return };
        // За общим столом рассказывают охотнее всего.
        let table = if self.tick < self.yard.table_until { 0.15 } else { 0.0 };
        let chatty = if s.is(Trait::Chatty) { 0.12 } else { 0.0 };
        options.push((Goal::Tale(s.id), 0.38 + 0.05 * listeners.min(4) as f32 + table + chatty));
    }

    /// Рассказывать самому или слушать другого. `None` — ещё не конец.
    pub(crate) fn tale(&mut self, i: usize, id: u32, work: &mut u32) -> Option<bool> {
        let now = self.tick;
        if self.settlers[i].id != id {
            // Дослушавшему выводы достались ещё от рассказчика.
            let Some(told) = self.telling(id) else { return Some(*work > 0) };
            *work += 1;
            let s = &mut self.settlers[i];
            if work.is_multiple_of(24) {
                (s.boredom, s.hush) = ((s.boredom - 3.0).max(0.0), (s.hush - 3.0).max(0.0));
            }
            if told == HUSH_TICKS + 40 + 3 * (i as u32 % 5) {
                s.speech = Some(("А дальше?", now + 30));
            }
            return None;
        }
        if *work == 0 {
            let Some((what, _)) = self.tale_to_tell(&self.settlers[i]) else { return Some(false) };
            self.yard.told_at = now;
            let s = &mut self.settlers[i];
            (s.telling, s.speech) = (Some(what), Some(("Слушайте, что было!", now + 50)));
        }
        let Some(what) = self.settlers[i].telling else { return Some(false) };
        // Ещё идут — не начинают.
        let coming = |o: &Settler| o.id != id && o.goal == Goal::Tale(id) && o.plan.front() != Some(&Action::Tale(id));
        if *work + 1 == HUSH_TICKS
            && now < self.yard.told_at + HUSH_TICKS as u64 + PATIENCE
            && self.settlers.iter().any(coming)
        {
            return None;
        }
        *work += 1;
        if *work == HUSH_TICKS && self.audience(id).is_empty() {
            self.yard.told_at = (now + AGAIN).saturating_sub(REST);
            let s = &mut self.settlers[i];
            (s.telling, s.speech) = (None, Some(("Ладно, потом расскажу", now + 40)));
            return Some(false);
        }
        let part = (TALE_TICKS - HUSH_TICKS) / 3;
        if *work >= HUSH_TICKS && *work < TALE_TICKS && (*work - HUSH_TICKS).is_multiple_of(part) {
            let line = self.script(what).lines[((*work - HUSH_TICKS) / part) as usize];
            self.settlers[i].speech = Some((line, now + part as u64 - 5));
        }
        if *work < TALE_TICKS {
            return None;
        }
        self.told(i, what);
        Some(true)
    }

    /// Досказали: слушатели делают выводы, а пережитое вместе уже не так страшно.
    fn told(&mut self, i: usize, what: Outcome) {
        let (me, name, now) = (self.settlers[i].id, self.settlers[i].name, self.tick);
        let heard: Vec<usize> = self.audience(me).into_iter().filter(|&j| self.settlers[j].work >= HEARD).collect();
        let ids: Vec<u32> = heard.iter().map(|&j| self.settlers[j].id).collect();
        self.yard.told_at = now;
        self.settlers[i].telling = None;
        if let Some(t) = self.settlers[i].tales.iter_mut().find(|t| t.what == what) {
            t.heard.extend(&ids);
        }
        if ids.is_empty() {
            return;
        }
        self.stats.tales += 1;
        self.stats.ordeals += what.is_grip() as u32;
        if what.is_everyday() {
            *(if what.is_lucky() { &mut self.stats.finds } else { &mut self.stats.mishaps }) += 1;
        }
        let about = match what {
            Outcome::Bite(food, _) => Some(food.label()),
            Outcome::Flop(aspect, choice) => Some(format!("{}: {}", aspect.label(), aspect.way(choice).0)),
            Outcome::Find(truth) => Some(truth.label().0),
            _ => what.savior().and_then(|id| self.name_of(id)).map(String::from),
        };
        let about = about.map_or(String::new(), |a| format!(" ({a})"));
        self.log(format!("{name} рассказывает у огня, {}{about}", what.label()));
        self.draw_moral(i, what, &heard);
        for &j in &heard {
            let s = &mut self.settlers[j];
            s.loneliness = (s.loneliness - 20.0).max(0.0);
            s.feel(("рассказ у костра", 6.0), now + FEELING_TICKS);
        }
        for &id in &ids {
            self.change_bond(me, id, 1.5);
        }
        if let Some(hero) = what.savior() {
            self.praise(i, hero, &heard);
        }
        let s = &mut self.settlers[i];
        (s.strain, s.loneliness) = ((s.strain - 6.0).max(0.0), (s.loneliness - 25.0).max(0.0));
        s.feel(("выслушали", 8.0), now + FEELING_TICKS);
    }

    /// Что вынесли из рассказа: готовый вывод рассказчика, а если он сам не понял, то чья-то догадка.
    fn draw_moral(&mut self, i: usize, what: Outcome, heard: &[usize]) {
        let (now, insight) = (self.tick, self.script(what).insight);
        let Some(moral) = what.moral() else {
            // О том, что сам ел или испортил, рассказчик знает всё.
            self.settlers[i].speech = Some((insight, now + 60));
            for &j in heard {
                self.stats.morals += self.heed_story(i, j, what) as u32;
            }
            return;
        };
        let odds = self.odds(Chance::TaleLink);
        // Кого не волокли, тому и про борозду сказать нечего: догадываться тут не о чем.
        let clue = moral != Truth::Dragged;
        // Говоря вслух, иной раз и сам понимаешь, что это было.
        if clue && !self.settlers[i].holds(moral) && self.dawns(i, Glimpse::Truth(moral), odds) {
            self.settlers[i].realize(moral, Source::Seen);
        }
        let known = self.settlers[i].holds(moral);
        let mut spoke = known;
        if known {
            self.settlers[i].speech = Some((insight, now + 60));
        }
        for &j in heard {
            if self.settlers[j].lacks(moral) && (known || clue && self.dawns(j, Glimpse::Truth(moral), odds)) {
                self.teach_truth(i, j, moral);
                self.stats.morals += 1;
                if !spoke {
                    self.settlers[j].speech = Some((insight, now + 60));
                    spoke = true;
                }
            }
        }
    }

    /// Рассказ о том, кто спас: рассказчик снова благодарен, слушатели верят ему на слово, а сам спаситель смущён.
    fn praise(&mut self, i: usize, hero: u32, heard: &[usize]) {
        let (me, now) = (self.settlers[i].id, self.tick);
        self.stats.praises += 1;
        self.change_regard(me, hero, (4.0, 3.0, 2.0));
        for &j in heard {
            let id = self.settlers[j].id;
            if id == hero {
                self.change_regard(hero, me, (4.0, 0.0, 0.0));
                let s = &mut self.settlers[j];
                s.feel(("помнят добро", 8.0), now + FEELING_TICKS);
                s.speech = Some(("Да ладно, чего там…", now + 60));
            } else {
                let score = self.settlers[j].verdict(Deed::Aid) * self.belief(id, me);
                self.judge(j, hero, Deed::Aid, score, Some(me), false);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Hex;
    use crate::act::Progress;

    /// Трое у костра: с первым что-то было.
    pub(crate) fn fireside(what: Outcome) -> World {
        let mut world = World::new(1);
        world.settlers.truncate(3);
        for (k, s) in world.settlers.iter_mut().enumerate() {
            s.truths.retain(|t| Some(t.0) != what.moral());
            (s.pos, s.carry, s.hunger, s.fatigue) = (Hex::new(1, k as i32 - 1), None, 0.0, 0.0);
        }
        world.tick = 10_000;
        world.relight();
        world.live_through(0, what);
        world
    }

    pub(crate) fn offers(world: &World, i: usize) -> Option<Goal> {
        let mut options = vec![];
        world.weigh_tale(i, &mut options);
        options.first().map(|o| o.0)
    }

    /// Рассказать один раз; `who` слушает.
    pub(crate) fn tell(world: &mut World, who: &[usize]) -> bool {
        let id = world.settlers[0].id;
        let mut works = [0; 3];
        let all: Vec<usize> = [0].into_iter().chain(who.iter().copied()).collect();
        for &i in &all {
            (world.settlers[i].goal, world.settlers[i].plan) = (Goal::Tale(id), [Action::Tale(id)].into());
        }
        let mut ended = false;
        for _ in 0..=TALE_TICKS {
            world.tick += 1;
            for &i in &all {
                if world.settlers[i].plan.is_empty() {
                    continue;
                }
                let step = world.perform(i, Action::Tale(id), &mut works[i]);
                world.settlers[i].work = works[i];
                if !matches!(step, Progress::Going) {
                    ended |= i == 0 && matches!(step, Progress::Done);
                    (world.settlers[i].goal, world.settlers[i].work) = (Goal::Idle, 0);
                    world.settlers[i].plan.clear();
                }
            }
        }
        ended
    }

    #[test]
    fn who_understood_tells_the_moral_and_nobody_hears_it_twice() {
        let mut world = fireside(Outcome::Struck);
        let id = world.settlers[0].id;
        assert_eq!(
            (offers(&world, 0), offers(&world, 1)),
            (Some(Goal::Tale(id)), None),
            "рассказывает тот, с кем было"
        );
        world.settlers[0].realize(Truth::Pack, Source::Seen);
        assert!(tell(&mut world, &[1, 2]));
        assert!(world.settlers.iter().all(|s| s.holds(Truth::Pack)));
        assert_eq!((world.stats.tales, world.stats.morals), (1, 2));
        world.tick += REST;
        assert_eq!(offers(&world, 0), None, "все уже слышали");
    }

    #[test]
    fn listeners_may_see_what_the_teller_did_not() {
        let guessed = (0..60).any(|k| {
            let mut world = fireside(Outcome::Empty);
            world.tick += 1_000 * k;
            world.live_through(0, Outcome::Empty);
            tell(&mut world, &[1, 2]);
            !world.settlers[0].holds(Truth::Lures) && world.settlers[1].holds(Truth::Lures)
        });
        assert!(guessed);
    }

    #[test]
    fn a_tale_of_rescue_praises_the_one_who_came() {
        let mut world = fireside(Outcome::Torn);
        let [me, hero, other] = [0, 1, 2].map(|i| world.settlers[i].id);
        world.settlers[0].realize(Truth::Dragged, Source::Seen);
        world.tick += SAME;
        world.live_through(0, Outcome::Saved(hero));
        assert_eq!(world.settlers[0].tales.len(), 1, "последняя хватка вытесняет прежнюю");
        let before = [(me, hero), (other, hero)].map(|(a, b)| world.regard(a, b).trust);
        assert!(tell(&mut world, &[1, 2]));
        let after = [(me, hero), (other, hero)].map(|(a, b)| world.regard(a, b).trust);
        assert!(after[0] > before[0] && after[1] > before[1], "{before:?} {after:?}");
        assert!(world.settlers[1].speech.is_some_and(|s| s.0 == "Да ладно, чего там…"));
        assert!(world.settlers[2].holds(Truth::Dragged), "теперь поймёт борозду");
        assert_eq!((world.stats.tales, world.stats.ordeals, world.stats.praises), (1, 1, 1));
    }

    #[test]
    fn who_was_not_dragged_teaches_nothing_about_furrows() {
        for k in 0..30 {
            let mut world = fireside(Outcome::Torn);
            world.tick += 1_000 * k;
            world.live_through(0, Outcome::Torn);
            tell(&mut world, &[1, 2]);
            assert!(world.settlers.iter().all(|s| !s.holds(Truth::Dragged)));
        }
    }

    #[test]
    fn teller_and_listeners_sit_in_one_ring() {
        let mut world = fireside(Outcome::Slain);
        let id = world.settlers[0].id;
        world.settlers[0].pos = Hex::new(2, 0);
        world.settlers[1].pos = Hex::new(3, -1);
        for i in [0, 1] {
            let plan = world.plan(&world.settlers[i], Goal::Tale(id)).unwrap();
            let Some(&Action::Go { to, reach: 0 }) = plan.front() else { panic!("{plan:?}") };
            assert_eq!(to.distance(world.yard.pos), 1);
            world.settlers[i].pos = to;
        }
        assert_ne!(world.settlers[0].pos, world.settlers[1].pos);
    }

    #[test]
    fn each_fire_has_its_own_teller() {
        for (hearth, comes) in [(Hex::new(0, 0), true), (Hex::new(13, 0), false)] {
            let mut world = fireside(Outcome::Slain);
            let id = world.settlers[0].id;
            (world.settlers[0].goal, world.settlers[0].plan) = (Goal::Tale(id), [Action::Tale(id)].into());
            world.settlers[0].work = 5;
            world.settlers[1].hearth = hearth;
            assert_eq!(offers(&world, 1) == Some(Goal::Tale(id)), comes);
        }
    }

    #[test]
    fn a_rescue_is_told_even_to_one() {
        for (what, told) in [(Outcome::Slain, false), (Outcome::Torn, true)] {
            let mut world = fireside(what);
            world.settlers[2].pos = Hex::new(40, 0);
            assert_eq!(offers(&world, 0).is_some(), told, "{what:?}");
        }
    }

    #[test]
    fn found_by_the_trail_and_then_freed_is_one_tale() {
        let mut world = fireside(Outcome::Slain);
        world.live_through(0, Outcome::Found(7));
        world.tick += SAME / 2;
        world.live_through(0, Outcome::Saved(7));
        let kept: Vec<_> = world.settlers[0].tales.iter().map(|t| t.what).collect();
        assert_eq!(kept, [Outcome::Slain, Outcome::Found(7)]);
        world.tick += SAME;
        world.live_through(0, Outcome::Torn);
        assert_eq!(world.settlers[0].tales.last().unwrap().what, Outcome::Torn);
    }

    #[test]
    fn every_way_out_of_the_grip_is_remembered() {
        let grip = |torch: u32| {
            let mut world = fireside(Outcome::Slain);
            let id = world.settlers[0].id;
            world.settlers[0].tales.clear();
            let at = Hex::new(2, 0);
            world.shades = vec![crate::Shade { grip: Some(id), ..crate::Shade::new(91, at) }];
            (world.settlers[1].torch, world.settlers[1].goal) = (torch, Goal::Help(id));
            world.settlers[1].pos = Hex::new(2, -1);
            world
        };
        let last = |w: &World| w.settlers[0].tales.last().map(|t| t.what);
        let mut world = grip(0);
        let hero = world.settlers[1].id;
        assert!(world.strike(1, 91));
        assert_eq!(last(&world), Some(Outcome::Saved(hero)));
        for (torch, what) in [(0, Outcome::Scorched), (500, Outcome::Saved(hero))] {
            let mut world = grip(torch);
            let id = world.settlers[0].id;
            world.singed(id, 91);
            assert_eq!(last(&world), Some(what));
        }
        let mut world = grip(0);
        world.shades[0].might = 0.01;
        while !world.wrest(0) {
            world.tick += 1;
        }
        assert_eq!(last(&world), Some(Outcome::Torn));
    }

    #[test]
    fn a_cry_from_the_dark_ends_the_tale() {
        let mut world = fireside(Outcome::Slain);
        assert!(offers(&world, 0).is_some());
        (world.settlers[2].pos, world.settlers[2].called_at) = (Hex::new(40, 0), Some(world.tick));
        for i in 0..2 {
            world.settlers[i].goal = Goal::Tale(world.settlers[0].id);
            assert_eq!(offers(&world, i), None);
        }
    }

    #[test]
    fn a_tale_needs_ears_and_grows_old() {
        let mut world = fireside(Outcome::Slain);
        assert!(!tell(&mut world, &[]), "никто не подсел");
        assert_eq!(world.stats.tales, 0);
        world.tick += REST;
        assert!(offers(&world, 0).is_some(), "расскажет в другой раз");
        world.tick += Law::TaleFades.range().1 as u64;
        assert_eq!(offers(&world, 0), None, "давно это было");
    }
}
