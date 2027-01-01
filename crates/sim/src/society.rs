//! Сообщество: поступки, как их судят, обиды и примирение.
//!
//! Ссоры без причины не бывает. Есть поступок, есть тот, кто о нём узнал, и есть
//! то, что ему дорого. Одно и то же дело одного задевает, а другого восхищает,
//! поэтому двое могут не сойтись, хотя никто из них не злодей.

use crate::settler::Trait;
use crate::{Goal, Settler, World, noise};

/// Что человеку дорого.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Fairness,
    Quiet,
    Duty,
    Safety,
    Daring,
    Joy,
}

impl Value {
    pub const ALL: [Value; 6] = [Value::Fairness, Value::Quiet, Value::Duty, Value::Safety, Value::Daring, Value::Joy];

    pub fn label(self) -> &'static str {
        match self {
            Value::Fairness => "справедливость",
            Value::Quiet => "покой",
            Value::Duty => "долг",
            Value::Safety => "осторожность",
            Value::Daring => "смелость",
            Value::Joy => "веселье",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    LastPortion,
    Noise,
    /// Громкая песня или пляска при тех, кто не спит.
    Song,
    /// Отмахнуться от того, кто пришёл поговорить.
    Brushoff,
    Seat,
    Reckless,
    SleptOnPost,
    Carefree,
    Tease,
    Shout,
    Meddle,
    Rescue,
    Aid,
    Haul,
    Share,
    Comfort,
    /// Помочь больному.
    Nurse,
    Table,
    Vigil,
    Name,
    /// Угостить тем, что человек любит.
    Treat,
    /// Отказаться от угощения.
    Spurn,
    /// Доесть чужое любимое, зная об этом.
    Snatch,
    /// Сварить то, чего другой не любит, хотя было из чего выбрать.
    OwnTaste,
    /// Расписать общую вещь.
    Adorn,
    /// Спрятать еду и молчать, пока другие голодают.
    Stash,
    /// Кормить зверька и гонять его.
    Pamper,
    Shoo,
    /// Прикармливать роюна, гнать его и бросать гниль там, где он роет.
    Fatten,
    Rout,
    Litter,
}

/// Как судят поступок. Новый поступок — вариант в `Deed` и запись здесь.
pub struct Judgement {
    /// Чем задел или чем хорош.
    pub label: &'static str,
    /// С чего начнётся ссора.
    pub line: &'static str,
    /// Какие ценности затронуты и насколько: минус — попраны, плюс — поддержаны.
    marks: &'static [(Value, f32)],
    /// На что ложится: симпатия, доверие, уважение.
    axes: (f32, f32, f32),
}

impl Deed {
    pub fn judgement(self) -> Judgement {
        use Value::*;
        let j = |label, line, marks, axes| Judgement { label, line, marks, axes };
        match self {
            Deed::LastPortion => j(
                "последняя порция, пока другие голодны",
                "Это было последнее! А другие?",
                &[(Fairness, -10.0)],
                (1.0, 0.7, 0.5),
            ),
            Deed::Noise => j("шум над спящими", "Дай же людям поспать!", &[(Quiet, -8.0), (Joy, 2.0)], (1.0, 0.1, 0.4)),
            Deed::Song => {
                j("вечный гам у костра", "Можно хоть немного тишины?", &[(Quiet, -5.5), (Joy, 4.0)], (1.0, 0.0, 0.2))
            }
            Deed::Brushoff => {
                j("отворачивается от разговора", "С тобой говоришь как со стеной", &[(Joy, -6.5)], (1.0, 0.2, 0.3))
            }
            Deed::Seat => {
                j("чужое место за столом", "Это моё место!", &[(Fairness, -3.5), (Quiet, -3.0)], (1.0, 0.0, 0.4))
            }
            Deed::Reckless => j(
                "вылазка под самый прилив",
                "Мы тут места себе не находили!",
                &[(Safety, -7.0), (Daring, 6.0)],
                (0.4, 0.5, 1.0),
            ),
            Deed::SleptOnPost => {
                j("сон на посту", "На тебя же понадеялись!", &[(Duty, -10.0), (Safety, -5.0)], (0.5, 1.4, 1.0))
            }
            Deed::Carefree => j(
                "веселье, пока костёр гаснет",
                "Костёр гаснет, а тебе весело?",
                &[(Duty, -7.0), (Joy, 2.0)],
                (0.6, 0.6, 1.0),
            ),
            Deed::Tease => {
                j("обидная шутка", "Это было не смешно", &[(Fairness, -5.0), (Quiet, -4.0)], (1.2, 0.2, 0.2))
            }
            Deed::Shout => {
                j("крик в лицо", "Не смей на меня кричать", &[(Quiet, -6.0), (Fairness, -4.0)], (1.0, 0.4, 0.6))
            }
            Deed::Meddle => j("непрошеный совет", "Не лезь, куда не звали", &[(Quiet, -8.0)], (0.8, 0.2, 0.3)),
            Deed::Rescue => j("спасение на краю", "", &[(Safety, 10.0), (Duty, 6.0)], (0.8, 1.6, 1.0)),
            Deed::Aid => j("помощь во тьме", "", &[(Daring, 6.0), (Duty, 5.0)], (0.6, 1.5, 1.2)),
            Deed::Haul => j("добыча для всех", "", &[(Duty, 3.0), (Daring, 1.5)], (0.2, 0.5, 1.2)),
            Deed::Share => j("еда из своих рук", "", &[(Fairness, 9.0)], (1.0, 1.2, 0.6)),
            Deed::Comfort => j("плечо рядом", "", &[(Quiet, 4.0), (Joy, 4.0)], (1.2, 1.0, 0.2)),
            Deed::Nurse => j("забота о больном", "", &[(Fairness, 4.0), (Duty, 4.0)], (1.1, 1.3, 0.8)),
            Deed::Table => j("стол для всех", "", &[(Duty, 4.0), (Joy, 3.0)], (0.6, 0.3, 1.2)),
            Deed::Vigil => j("честный дозор", "", &[(Duty, 4.0), (Safety, 4.0)], (0.2, 1.2, 0.8)),
            Deed::Treat => j("угощение по вкусу", "", &[(Joy, 4.0), (Fairness, 4.0)], (1.4, 0.8, 0.4)),
            Deed::Spurn => {
                j("воротит нос от угощения", "Я же от души!", &[(Fairness, -3.0), (Duty, -3.0)], (1.0, 0.1, 0.3))
            }
            Deed::Snatch => j(
                "съедает чужое любимое",
                "Ты же знаешь, как я это люблю!",
                &[(Fairness, -6.0), (Joy, -3.0)],
                (1.1, 0.6, 0.4),
            ),
            Deed::OwnTaste => j(
                "варит только на свой вкус",
                "Я же говорю: не ем я такое!",
                &[(Fairness, -5.0), (Joy, -4.0)],
                (1.0, 0.3, 0.8),
            ),
            Deed::Adorn => j("узор на общей вещи", "", &[(Joy, 4.0), (Quiet, 1.0)], (0.8, 0.2, 0.9)),
            Deed::Stash => j(
                "еда, спрятанная от голодных",
                "Мы голодаем, а еда в земле?",
                &[(Fairness, -8.0), (Safety, 2.0)],
                (0.8, 1.4, 0.8),
            ),
            Deed::Pamper => j(
                "еда зверьку, а не людям",
                "Самим пригодится, а ты зверька кормишь!",
                &[(Fairness, -4.0), (Duty, -3.0), (Joy, 4.0)],
                (0.9, 0.3, 0.6),
            ),
            Deed::Shoo => j(
                "гоняет зверька",
                "Он же маленький! Чем он тебе мешает?",
                &[(Joy, -5.0), (Fairness, -2.0), (Duty, 3.0)],
                (1.0, 0.3, 0.5),
            ),
            Deed::Fatten => j(
                "прикармливает большого зверя",
                "Ты его кормишь, а он грядки роет!",
                &[(Safety, -4.0), (Fairness, -3.0), (Joy, 4.0)],
                (0.8, 0.6, 0.8),
            ),
            Deed::Rout => j(
                "гонит большого зверя",
                "Он смирный! Зачем ты так с ним?",
                &[(Joy, -3.0), (Fairness, -2.0), (Duty, 2.0)],
                (1.0, 0.3, 0.4),
            ),
            Deed::Litter => j(
                "гниль у самого двора",
                "Твоя гниль его сюда и привела!",
                &[(Duty, -3.5), (Safety, -3.5)],
                (0.6, 0.6, 1.0),
            ),
            Deed::Name => j("имя на столбике", "", &[(Duty, 4.0), (Fairness, 4.0)], (0.6, 0.6, 1.0)),
        }
    }
}

/// Как один относится к другому; каждая ось от -100 до 100.
#[derive(Clone, Copy, Debug, Default)]
pub struct Regard {
    /// Приятно ли рядом.
    pub liking: f32,
    /// Выручит ли в беде.
    pub trust: f32,
    /// Ценю ли то, что человек делает.
    pub respect: f32,
}

#[derive(Clone, Debug)]
pub struct Grudge {
    pub by: u32,
    pub deed: Deed,
    /// Насколько ещё болит.
    pub hurt: f32,
    /// Сколько раз это повторялось.
    pub times: u32,
    /// От кого известно; `None` — своими глазами.
    pub told_by: Option<u32>,
    /// На деле всё было не так, но человек этого не знает.
    pub(crate) mistaken: bool,
    /// Сколько раз высказано в лицо.
    pub aired: u32,
    /// Посредник уговорил выслушать друг друга.
    pub softened: bool,
    /// До какого тика к этому не возвращаются.
    pub(crate) cool_until: u64,
}

/// Слабее этого недовольство проходит само, не став обидой.
pub(crate) const OFFENCE: f32 = -5.0;
/// Насколько хуже осторожный судит о том, что приманивает зверя, раз тот роет посаженное.
const DUG_UP: f32 = 4.0;
const PRAISE: f32 = 3.0;
const FORGOTTEN: f32 = 2.0;
const COOL_TICKS: u64 = 2_400;
const FEELING_TICKS: u64 = 1_500;
pub(crate) const IN_SIGHT: u32 = 8;

impl Settler {
    /// Насколько это для человека важно, 0..2.
    pub fn cares(&self, v: Value) -> f32 {
        let nature = 0.25 + 1.1 * noise::hash01(self.face, v as i64, 7, 0);
        let bent: f32 = self
            .traits
            .iter()
            .map(|t| match (t, v) {
                (Trait::Brave, Value::Daring) | (Trait::Cheerful, Value::Joy) | (Trait::Careful, Value::Safety) => 0.6,
                (Trait::Grumpy | Trait::Sleepy, Value::Quiet) => 0.5,
                (Trait::Kind | Trait::Hungry, Value::Fairness) => 0.35,
                (Trait::Chatty, Value::Joy) | (Trait::Curious, Value::Daring) | (Trait::Idle, Value::Quiet) => 0.3,
                (Trait::Idle, Value::Duty) => -0.5,
                (Trait::Brave, Value::Safety) | (Trait::Careful, Value::Daring) => -0.5,
                (Trait::Chatty | Trait::Cheerful, Value::Quiet) => -0.4,
                _ => 0.0,
            })
            .sum();
        (nature + bent).clamp(0.0, 2.0)
    }

    /// Два самых дорогих для человека.
    pub fn creed(&self) -> [Value; 2] {
        let mut all = Value::ALL;
        all.sort_by(|a, b| self.cares(*b).total_cmp(&self.cares(*a)));
        [all[0], all[1]]
    }

    /// Хорош ли поступок в глазах этого человека.
    pub(crate) fn verdict(&self, deed: Deed) -> f32 {
        let lived = match deed {
            // О зверьке судят и по тому, что с ним пережито: ел с руки или таскал запас, пока люди голодали.
            Deed::Pamper => 6.0 * self.beast_bias - if self.lean_at.is_some() { 3.0 } else { 0.0 },
            Deed::Shoo => -6.0 * self.beast_bias,
            // Кто знает, что он роет посаженное, боится его привадить, и осторожный сильнее прочих.
            Deed::Fatten => 6.0 * self.rooter_bias - self.fears_digging(),
            Deed::Litter => -self.fears_digging(),
            Deed::Rout => -6.0 * self.rooter_bias,
            _ => 0.0,
        };
        lived + deed.judgement().marks.iter().map(|&(v, mark)| mark * self.cares(v)).sum::<f32>()
    }

    fn fears_digging(&self) -> f32 {
        if self.holds(crate::Truth::RooterFinds) { DUG_UP * self.cares(Value::Safety) } else { 0.0 }
    }

    /// Сколько обид на этого человека ещё болит.
    pub fn hurt_by(&self, id: u32) -> f32 {
        self.grudges.iter().filter(|g| g.by == id).map(|g| g.hurt).sum()
    }
}

impl World {
    pub fn regard(&self, from: u32, to: u32) -> Regard {
        self.regards.get(&(from, to)).copied().unwrap_or_default()
    }

    /// Взаимная симпатия, от -100 до 100.
    pub fn bond(&self, a: u32, b: u32) -> f32 {
        (self.regard(a, b).liking + self.regard(b, a).liking) / 2.0
    }

    pub(crate) fn change_bond(&mut self, a: u32, b: u32, by: f32) {
        self.change_regard(a, b, (by, 0.0, 0.0));
        self.change_regard(b, a, (by, 0.0, 0.0));
    }

    pub(crate) fn change_regard(&mut self, from: u32, to: u32, by: (f32, f32, f32)) {
        let r = self.regards.entry((from, to)).or_default();
        for (axis, by) in [(&mut r.liking, by.0), (&mut r.trust, by.1), (&mut r.respect, by.2)] {
            // Чем теплее уже есть, тем труднее теплее.
            let room = if by > 0.0 { 1.0 - axis.max(0.0) / 115.0 } else { 1.0 };
            *axis = (*axis + by * room).clamp(-100.0, 100.0);
        }
    }

    /// Похоже ли то, что этим двоим дорого: от -1 до 1.
    pub fn kinship(&self, a: &Settler, b: &Settler) -> f32 {
        let gap: f32 = Value::ALL.iter().map(|&v| (a.cares(v) - b.cares(v)).abs()).sum();
        (1.0 - gap / 3.4).clamp(-1.0, 1.0)
    }

    /// Держатся ли эти двое порознь.
    pub(crate) fn avoids(&self, s: &Settler, other: u32) -> bool {
        self.regard(s.id, other).liking < -15.0 || s.hurt_by(other) > 12.0
    }

    // --- поступок и суд ---

    /// Поступок совершён. Судят его те, кто видел, и тот, кого он коснулся.
    pub(crate) fn deed(&mut self, i: usize, deed: Deed, touched: Option<u32>) {
        let (actor, pos) = (self.settlers[i].id, self.settlers[i].pos);
        // Сказанное одному остальных не касается.
        let private = touched.is_some()
            && matches!(deed, Deed::Tease | Deed::Brushoff | Deed::Shout | Deed::Seat | Deed::Comfort)
            || matches!(deed, Deed::Treat | Deed::Spurn | Deed::Snatch | Deed::OwnTaste) && touched.is_some();
        let judges = |s: &Settler| {
            let saw = !s.asleep() && s.spell.is_none() && s.pos.distance(pos) <= IN_SIGHT;
            s.id != actor && (touched == Some(s.id) || (saw && !private))
        };
        let witnesses: Vec<usize> = (0..self.settlers.len()).filter(|&w| judges(&self.settlers[w])).collect();
        let (stern, mild) = self.breach(i, deed, &witnesses);
        for w in witnesses {
            let s = &self.settlers[w];
            let score = s.verdict(deed) * if touched == Some(s.id) { 1.5 } else { 1.0 };
            // Уговор нарушен — это задевает и того, кому само дело безразлично.
            let score = match s.abides(deed) {
                true if stern > 0.0 => score.min(-stern),
                true => score * mild,
                false => score,
            };
            self.judge(w, actor, deed, score, None, false);
        }
    }

    pub(crate) fn judge(&mut self, w: usize, actor: u32, deed: Deed, score: f32, told_by: Option<u32>, mistaken: bool) {
        let me = self.settlers[w].id;
        let (liking, trust, respect) = deed.judgement().axes;
        // То же самое в третий раз злит сильнее, чем в первый.
        let again = self.settlers[w].grudges.iter().find(|g| g.by == actor && g.deed == deed).map_or(0, |g| g.times);
        let score = if score < 0.0 { score * (1.0 + 0.2 * again.min(4) as f32) } else { score };
        let weigh = score * 0.5;
        if score <= OFFENCE {
            self.change_regard(me, actor, (weigh * liking, weigh * trust, weigh * respect));
            let until = self.tick + FEELING_TICKS;
            let s = &mut self.settlers[w];
            s.feel(("обида", score.max(-9.0) * 0.6), until);
            match s.grudges.iter_mut().find(|g| g.by == actor && g.deed == deed) {
                Some(g) => {
                    // Повтор бередит и то, что уже почти забылось.
                    g.hurt = (g.hurt - score).min(60.0);
                    g.times += 1;
                    g.mistaken &= mistaken;
                }
                None => s.grudges.push(Grudge {
                    by: actor,
                    deed,
                    hurt: -score,
                    times: 1,
                    told_by,
                    mistaken,
                    aired: 0,
                    softened: false,
                    cool_until: self.tick + 100,
                }),
            }
        } else if score >= PRAISE {
            self.change_regard(me, actor, (weigh * liking, weigh * trust, weigh * respect));
            // Доброе дело теплит и старую обиду.
            for g in self.settlers[w].grudges.iter_mut().filter(|g| g.by == actor) {
                g.hurt -= score * 0.4;
            }
        }
    }

    /// Обиды тускнеют. Вдвое — примерно за два сна.
    pub(crate) fn soften(&mut self, i: usize) {
        for g in &mut self.settlers[i].grudges {
            g.hurt *= 0.999_88;
        }
        self.settlers[i].grudges.retain(|g| g.hurt > FORGOTTEN);
    }

    /// Взята последняя порция. Для кого она — со стороны не видно.
    pub(crate) fn last_portion(&mut self, i: usize) {
        let s = &self.settlers[i];
        let (me, pos, hunger) = (s.id, s.pos, s.hunger);
        let starving = |o: &Settler| o.id != me && o.hunger > 45.0 && o.hunger > hunger;
        if self.meals() > 0.0 || !self.settlers.iter().any(starving) {
            return;
        }
        if !matches!(s.goal, Goal::Feed(_)) {
            return self.deed(i, Deed::LastPortion, None);
        }
        for w in 0..self.settlers.len() {
            let o = &self.settlers[w];
            if o.id != me && !o.asleep() && o.pos.distance(pos) <= IN_SIGHT {
                let score = o.verdict(Deed::LastPortion);
                self.judge(w, me, Deed::LastPortion, score, None, true);
            }
        }
    }

    /// Увидев, кому отдали еду, перестают думать дурное.
    pub(crate) fn clear_up(&mut self, i: usize) {
        let (me, pos) = (self.settlers[i].id, self.settlers[i].pos);
        for o in self.settlers.iter_mut().filter(|o| o.pos.distance(pos) <= IN_SIGHT && !o.asleep()) {
            o.grudges.retain(|g| !(g.mistaken && g.by == me));
        }
    }

    /// Насколько верит чужим словам: чем больше доверия, тем крепче.
    pub(crate) fn belief(&self, listener: u32, teller: u32) -> f32 {
        0.6 + self.regard(listener, teller).trust / 200.0
    }

    /// Пересказать другому, что болит самому.
    pub(crate) fn tell_tales(&mut self, i: usize, j: usize) {
        let (me, listener) = (self.settlers[i].id, self.settlers[j].id);
        let worst =
            self.settlers[i].grudges.iter().filter(|g| g.by != listener).max_by(|a, b| a.hurt.total_cmp(&b.hurt));
        let Some((by, deed)) = worst.map(|g| (g.by, g.deed)) else {
            return;
        };
        if self.settlers[j].grudges.iter().any(|g| g.by == by && g.deed == deed) {
            return;
        }
        // С чужих слов задевает слабее, а тому, кому веришь, веришь.
        let belief = self.belief(listener, me);
        let score = self.settlers[j].verdict(deed).min(0.0) * belief;
        self.judge(j, by, deed, score, Some(me), false);
    }

    // --- ссора и мир ---

    /// Можно ли сейчас с этим человеком объясниться.
    pub(crate) fn within_call(&self, s: &Settler, id: u32) -> bool {
        self.person(id).is_some_and(|o| {
            !o.asleep()
                && o.spell.is_none()
                && o.outburst.is_none()
                && self.is_safe(o.pos)
                && o.pos.distance(s.pos) <= 14
        })
    }

    pub(crate) fn weigh_society(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Quarrel(id) | Goal::Amend(id) | Goal::Mediate(id, _) = s.goal
            && self.within_call(s, id)
        {
            // Начатый разговор доводят до конца.
            return options.push((s.goal, 0.75));
        }
        // Пока тьма давит, счёты откладывают.
        if self.is_high() && s.strain < 75.0 {
            return;
        }
        let nature = |t, by| if s.is(t) { by } else { 0.0 };
        let patience = 13.0 + nature(Trait::Kind, 5.0) + nature(Trait::Careful, 3.0)
            - nature(Trait::Grumpy, 4.0)
            - s.strain * 0.06
            - s.fatigue * 0.03
            // Пьяному любая обида кажется последней каплей.
            - if s.drunk() { s.tipsy * 0.12 } else { 0.0 };
        let sore = s
            .grudges
            .iter()
            // Сказанное уже не раз и без толку говорить всё меньше смысла: остаётся холодный мир.
            .filter(|g| {
                // Кто ушёл, тот своё сказал.
                !self.keeps_away(s, g.by)
                    && g.hurt > patience + 9.0 * g.aired as f32
                    && g.cool_until < self.tick
                    && self.within_call(s, g.by)
            })
            .max_by(|a, b| a.hurt.total_cmp(&b.hurt));
        if let Some(g) = sore {
            options.push((Goal::Quarrel(g.by), 0.6));
        }
        for o in self.settlers.iter().filter(|o| o.id != s.id && self.within_call(s, o.id)) {
            let known = |g: &&Grudge| g.by == s.id && g.cool_until < self.tick;
            // Виноват ли, человек решает по себе — или слушает посредника.
            let sorry = |g: &Grudge| g.softened || ((g.aired > 0 || g.deed == Deed::Shout) && s.verdict(g.deed) < -4.0);
            if o.grudges.iter().filter(known).any(sorry) || self.regrets(s, o) {
                options.push((Goal::Amend(o.id), 0.55));
            }
            for g in &o.grudges {
                let stuck = g.aired > 0 && !g.softened && g.hurt > 8.0 && g.cool_until < self.tick + COOL_TICKS * 2 / 3;
                let close = self.regard(s.id, o.id).liking.min(self.regard(s.id, g.by).liking);
                let willing = g.by != s.id && (s.is(Trait::Kind) || close > 10.0);
                let taken = self.settlers.iter().any(|x| x.id != s.id && matches!(x.goal, Goal::Mediate(..)));
                if stuck && willing && !taken && self.person(g.by).is_some() {
                    options.push((Goal::Mediate(o.id, g.by), 0.42 + nature(Trait::Kind, 0.15)));
                }
            }
        }
    }

    /// О чём этот человек пришёл говорить: самое больное.
    pub(crate) fn sorest(&self, i: usize, by: u32) -> Option<usize> {
        let grudges = &self.settlers[i].grudges;
        (0..grudges.len()).filter(|&k| grudges[k].by == by).max_by(|&a, &b| grudges[a].hurt.total_cmp(&grudges[b].hurt))
    }

    fn luck(&self, a: u32, b: u32, start: u64) -> f32 {
        noise::hash01(self.seed ^ 97, a as i64, b as i64, start as i64)
    }

    /// Как ответит обвинённый. Решено с начала разговора.
    pub(crate) fn answer(&self, i: usize, j: usize, start: u64) -> Option<Answer> {
        let (a, b) = (&self.settlers[i], &self.settlers[j]);
        let g = &a.grudges[self.sorest(i, b.id)?];
        if g.mistaken {
            return Some(Answer::Explained);
        }
        let regard = self.regard(b.id, a.id);
        let nature = b.is(Trait::Kind) as i32 as f32 * 0.15 - b.is(Trait::Grumpy) as i32 as f32 * 0.15;
        let chance = -b.verdict(g.deed) / 18.0
            + (regard.liking + regard.respect) / 300.0
            + nature
            + if g.softened { 0.35 } else { 0.0 }
            - b.strain / 300.0;
        Some(if self.luck(a.id, b.id, start) < chance { Answer::Sorry } else { Answer::Stubborn })
    }

    pub(crate) fn settle_quarrel(&mut self, i: usize, j: usize, answer: Answer) {
        let (a, b) = (self.settlers[i].id, self.settlers[j].id);
        let Some(k) = self.sorest(i, b) else { return };
        let until = self.tick + FEELING_TICKS;
        let cool = self.tick + COOL_TICKS;
        let deed = self.settlers[i].grudges[k].deed;
        let label = deed.judgement().label;
        let (first, second) = (self.settlers[i].name, self.settlers[j].name);
        self.stats.quarrels += 1;
        let end = match answer {
            Answer::Explained => {
                self.settlers[i].grudges.remove(k);
                self.change_bond(a, b, 5.0);
                self.settlers[i].feel(("всё было не так", 5.0), until);
                "недоразумение"
            }
            Answer::Sorry => {
                let g = &mut self.settlers[i].grudges[k];
                (g.hurt, g.cool_until) = (g.hurt * 0.2, cool);
                let promise = (a, g.deed);
                if !self.settlers[j].promises.contains(&promise) {
                    self.settlers[j].promises.push(promise);
                }
                self.change_regard(a, b, (5.0, 3.0, 6.0));
                self.change_regard(b, a, (2.0, 2.0, 3.0));
                self.settlers[i].feel(("честный разговор", 6.0), until);
                self.stats.amends += 1;
                "сошлись на извинении"
            }
            Answer::Stubborn => {
                let g = &mut self.settlers[i].grudges[k];
                g.aired += 1;
                (g.softened, g.cool_until) = (false, cool);
                self.change_regard(a, b, (-5.0, -1.0, -3.0));
                let score = self.settlers[j].verdict(Deed::Shout);
                self.judge(j, a, Deed::Shout, score, None, false);
                for s in [i, j] {
                    self.settlers[s].feel(("тяжёлая ссора", -7.0), until);
                    self.stress(s, 4.0);
                }
                "каждый при своём"
            }
        };
        self.log(format!("{first} и {second}, ссора: {label} — {end}"));
        self.cool_down(i, b, cool);
        self.cool_down(j, a, cool);
        if answer != Answer::Explained {
            self.recur(i, deed);
        }
        if answer == Answer::Stubborn {
            self.muse_on_rift(i);
        }
    }

    /// После ссоры обоим нужно время, о чём бы ещё ни хотелось сказать.
    fn cool_down(&mut self, i: usize, other: u32, until: u64) {
        for g in self.settlers[i].grudges.iter_mut().filter(|g| g.by == other) {
            g.cool_until = g.cool_until.max(until);
        }
    }

    /// Извинение. Принять его обиженный не обязан.
    pub(crate) fn accepts(&self, j: usize, by: u32, start: u64) -> bool {
        let o = &self.settlers[j];
        let regard = self.regard(o.id, by);
        let softened = o.grudges.iter().any(|g| g.by == by && g.softened);
        let chance = self.odds(crate::odds::Chance::Accept) + (regard.liking + regard.trust) / 250.0
            - o.hurt_by(by) / 110.0
            + if softened { 0.25 } else { 0.0 }
            + if self.came_far(o, by) { self.odds(crate::odds::Chance::CameFar) } else { 0.0 };
        self.luck(by, o.id, start) < chance
    }

    pub(crate) fn make_up(&mut self, i: usize, j: usize, accepted: bool) {
        let (a, b) = (self.settlers[i].id, self.settlers[j].id);
        let until = self.tick + FEELING_TICKS;
        let cool = self.tick + COOL_TICKS;
        // Поговорили — гостю пора домой.
        if let Some(until) = &mut self.settlers[i].guest {
            *until = self.tick;
        }
        for g in self.settlers[j].grudges.iter_mut().filter(|g| g.by == a) {
            g.cool_until = cool;
            if accepted {
                g.hurt *= 0.15;
            }
        }
        let (first, second) = (self.settlers[i].name, self.settlers[j].name);
        if accepted {
            self.change_bond(a, b, 8.0);
            self.change_regard(b, a, (0.0, 3.0, 6.0));
            for s in [i, j] {
                self.settlers[s].feel(("камень с души", 9.0), until);
                self.settlers[s].strain = (self.settlers[s].strain - 8.0).max(0.0);
            }
            self.stats.amends += 1;
            self.log(format!("{first} и {second}: примирение"));
        } else {
            self.settlers[i].feel(("непринятое извинение", -5.0), until);
            self.log(format!("{first} и {second}: ещё не время мириться"));
        }
    }

    /// Третий уговаривает обиженного выслушать другую сторону.
    pub(crate) fn mediate(&mut self, i: usize, j: usize, other: u32, start: u64) {
        let (me, sore) = (self.settlers[i].id, self.settlers[j].id);
        let regard = self.regard(sore, me);
        let heard = self.luck(me, sore, start)
            < self.odds(crate::odds::Chance::Heard) + regard.trust / 150.0 + regard.respect / 250.0;
        let cool = self.tick + COOL_TICKS;
        for g in self.settlers[j].grudges.iter_mut().filter(|g| g.by == other) {
            if heard {
                // Теперь слово за другой стороной.
                (g.softened, g.hurt, g.cool_until) = (true, g.hurt * 0.75, self.tick);
            } else {
                g.cool_until = cool;
            }
        }
        self.settlers[i].fatigue = (self.settlers[i].fatigue + 3.0).min(100.0);
        let name = self.settlers[i].name;
        let pair = format!("{} и {}", self.settlers[j].name, self.person(other).map_or("", |p| p.name));
        if heard {
            self.stats.mediated += 1;
            self.log(format!("{name} мирит других: {pair}"));
        } else {
            let score = self.settlers[j].verdict(Deed::Meddle);
            self.judge(j, me, Deed::Meddle, score, None, false);
            self.log(format!("{name} мирит других, но зря: {pair}"));
        }
    }

    /// Смерть обрывает ссору, но не примиряет.
    pub(crate) fn unresolved(&mut self, i: usize, dead: u32) {
        let hurt = self.settlers[i].hurt_by(dead);
        self.settlers[i].grudges.retain(|g| g.by != dead);
        if hurt > 6.0 {
            self.settlers[i].feel(("так и не помирились", -9.0), self.tick + 4_000);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Explained,
    Sorry,
    Stubborn,
}

impl Answer {
    pub fn line(self) -> &'static str {
        match self {
            Answer::Explained => "Да это не для меня было!",
            Answer::Sorry => "Прости. Больше не буду",
            Answer::Stubborn => "А что такого?",
        }
    }
}
