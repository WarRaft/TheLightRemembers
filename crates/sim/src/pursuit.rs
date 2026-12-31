//! Склонности и любимые занятия. Выживают все одинаково: нужное делает каждый.
//! Но из равных дел человек чаще берётся за то, к чему лежит душа, а чем чаще берётся,
//! тем больше привязывается. Так у людей и складываются любимые занятия.

use crate::settler::Trait;
use crate::{Cut, Goal, Item, Settler, World, noise};

const FEELING_TICKS: u64 = 1_500;
/// Насколько нужно втянуться, чтобы занятие стало любимым.
const HOOKED: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pursuit {
    Wood,
    Forage,
    Cooking,
    Making,
    Trials,
    Company,
    Leisure,
    Records,
    Roaming,
}

impl Pursuit {
    pub const COUNT: usize = 9;
    pub const ALL: [Pursuit; Self::COUNT] = [
        Pursuit::Wood,
        Pursuit::Forage,
        Pursuit::Cooking,
        Pursuit::Making,
        Pursuit::Trials,
        Pursuit::Company,
        Pursuit::Leisure,
        Pursuit::Records,
        Pursuit::Roaming,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Pursuit::Wood => "добывать дерево",
            Pursuit::Forage => "собирать",
            Pursuit::Cooking => "варить",
            Pursuit::Making => "мастерить",
            Pursuit::Trials => "ставить опыты",
            Pursuit::Company => "беседовать",
            Pursuit::Leisure => "петь, плясать и играть",
            Pursuit::Records => "вырезать и читать знаки",
            Pursuit::Roaming => "ходить во тьму",
        }
    }

    /// К какому занятию относится цель. Сон, еда и бегство занятиями не бывают.
    pub fn of(goal: Goal) -> Option<Pursuit> {
        Some(match goal {
            Goal::Gather(Item::Wood(Cut::Bark), _) | Goal::Inscribe(_) | Goal::Read(_) => Pursuit::Records,
            Goal::Gather(Item::Wood(_), _) | Goal::Fell(_) | Goal::Stoke | Goal::Kindle(_) => Pursuit::Wood,
            Goal::Gather(..) | Goal::Sow(_) | Goal::PutBy(_) => Pursuit::Forage,
            Goal::Cook | Goal::Boil(_) => Pursuit::Cooking,
            Goal::Furnish(..)
            | Goal::Twist
            | Goal::Dress(_)
            | Goal::Mould
            | Goal::Lay(_)
            | Goal::Till(_)
            | Goal::Fence(_)
            | Goal::Line
            | Goal::Raise(_)
            | Goal::Dry
            | Goal::TakeDown(_)
            | Goal::Soak(_)
            | Goal::Unsoak
            | Goal::Steep(..)
            | Goal::Bend
            | Goal::Hoard(_)
            | Goal::Paint(_)
            | Goal::Unhoard(_)
            | Goal::Hang(_)
            | Goal::Sink(_)
            | Goal::Stow(_)
            | Goal::Cover
            | Goal::Smother
            | Goal::Dump(_)
            | Goal::Ferment
            | Goal::Broach(_)
            | Goal::Char(_)
            | Goal::Press
            | Goal::Lamp
            | Goal::Harden
            | Goal::Build(_)
            | Goal::Forge
            | Goal::Haft
            | Goal::Cast(_)
            | Goal::Rig(_)
            | Goal::Whittle
            | Goal::Stretch
            | Goal::Shift(_)
            | Goal::Refit(..)
            | Goal::Span(..) => Pursuit::Making,
            Goal::Probe(..) | Goal::Burn(_) | Goal::Sniff(_) | Goal::Rub(_) | Goal::Bind => Pursuit::Trials,
            Goal::Talk(..)
            | Goal::Gathering
            | Goal::Tale(_)
            | Goal::Quaff
            | Goal::Treat(_)
            | Goal::Bestow(_)
            | Goal::Nurse(..)
            | Goal::Cure(..)
            | Goal::Complain(_)
            | Goal::Show(..) => Pursuit::Company,
            Goal::Pastime(_) | Goal::Drum | Goal::Join(_) | Goal::Chant(_) | Goal::Recall(_) => Pursuit::Leisure,
            Goal::Explore(..) => Pursuit::Roaming,
            _ => return None,
        })
    }
}

impl Settler {
    /// Склонность, с которой человек пришёл. Черты её только сдвигают.
    fn inclination(&self, p: Pursuit) -> f32 {
        let nature = 0.5 * noise::hash01(self.face, 11, p as i64, 0);
        let bent = self.traits.iter().map(|t| match (t, p) {
            (Trait::Curious, Pursuit::Trials) => 0.5,
            (Trait::Idle, Pursuit::Leisure) | (Trait::Brave, Pursuit::Roaming) => 0.4,
            (Trait::Chatty, Pursuit::Company) | (Trait::Hungry, Pursuit::Cooking) => 0.4,
            (Trait::Curious, Pursuit::Records) | (Trait::Cheerful, Pursuit::Leisure) => 0.2,
            (Trait::Kind, Pursuit::Cooking | Pursuit::Company) | (Trait::Careful, Pursuit::Making) => 0.2,
            (Trait::Idle, Pursuit::Wood | Pursuit::Forage | Pursuit::Making) => -0.3,
            (Trait::Grumpy, Pursuit::Company) | (Trait::Careful, Pursuit::Roaming) => -0.3,
            _ => 0.0,
        });
        nature + bent.sum::<f32>()
    }

    /// Насколько занятие по душе: склонность и привычка вместе.
    pub fn fondness(&self, p: Pursuit) -> f32 {
        (self.inclination(p) + 0.6 * self.practice[p as usize]).clamp(-0.3, 1.2)
    }

    /// К чему душа лежит больше всего.
    pub fn leanings(&self) -> [Pursuit; 2] {
        let mut all = Pursuit::ALL;
        all.sort_by(|a, b| self.fondness(*b).total_cmp(&self.fondness(*a)));
        [all[0], all[1]]
    }

    /// Тяга к опытам, 0..1.
    pub fn curiosity(&self) -> f32 {
        self.fondness(Pursuit::Trials).clamp(0.0, 1.0)
    }

    /// Насколько хочется сейчас что-нибудь попробовать. Затеи приходят в голову каждому,
    /// любознательному чаще, и ждут свободной минуты: любое нужное дело важнее.
    pub(crate) fn leisure(&self, now: u64) -> Option<f32> {
        (now >= self.idea_at).then(|| 0.15 + 0.3 * self.curiosity() + 0.2 * self.boredom / 100.0)
    }

    /// Вес мысли, которая не даёт покоя: дело стоит перед глазами. Любопытного тянет сильнее.
    pub(crate) fn restless(&self) -> f32 {
        0.34 + 0.25 * self.curiosity()
    }

    /// Когда придёт следующая затея.
    pub(crate) fn muse(&mut self, now: u64) {
        let pause = 300.0 + 1_800.0 * (1.0 - self.curiosity());
        let roll = noise::hash01(self.face ^ 17, now as i64, 0, 0);
        self.idea_at = now + (pause * (0.5 + roll)) as u64;
    }

    /// Склонность слегка меняет вес желания. Беду она не отменяет.
    pub(crate) fn sway(&self, goal: Goal, score: f32) -> f32 {
        // Тяга к опытам уже учтена в том, как часто до них доходят руки.
        match Pursuit::of(goal).filter(|&p| score < 0.9 && p != Pursuit::Trials) {
            Some(p) => score * (0.9 + 0.3 * self.fondness(p)),
            None => score,
        }
    }
}

impl Settler {
    /// Чем человек занят, когда ему нечего делать: любимым, хотя бы понарошку.
    pub fn dabbling(&self) -> Option<Pursuit> {
        let free = self.goal == Goal::Idle
            && self.plan.is_empty()
            && self.carry.is_none()
            && self.torch == 0
            && self.listening.is_none();
        self.favourite.filter(|_| free && !self.asleep())
    }
}

impl Pursuit {
    /// Как это выглядит в свободную минуту.
    pub fn idling(self) -> &'static str {
        match self {
            Pursuit::Wood => "поигрывать поленцем",
            Pursuit::Forage => "нюхать травинку",
            Pursuit::Cooking => "крутиться у горшка",
            Pursuit::Making => "строгать деревяшку",
            Pursuit::Trials => "разглядывать камешек",
            Pursuit::Company => "махать своим",
            Pursuit::Leisure => "подбрасывать камешек",
            Pursuit::Records => "чертить на коре",
            Pursuit::Roaming => "всматриваться в край",
        }
    }
}

impl World {
    /// Дело сделано: к нему привыкают, а давно заброшенное отпускает.
    pub(crate) fn practise(&mut self, i: usize, goal: Goal) {
        let Some(done) = Pursuit::of(goal) else { return };
        let now = self.tick;
        // Редкое дело запоминается сильнее: иначе болтовня, которой больше всего, забила бы остальное.
        self.deeds[done as usize] += 1;
        let mean = self.deeds.iter().sum::<u32>() as f32 / Pursuit::COUNT as f32;
        let rarity = (mean / self.deeds[done as usize] as f32).clamp(0.2, 3.0);
        let s = &mut self.settlers[i];
        for p in Pursuit::ALL {
            let habit = &mut s.practice[p as usize];
            if p == done {
                // Кто-то втягивается с первого раза, а кому-то всё равно.
                *habit += (1.0 - *habit) * (0.02 + 0.08 * noise::hash01(s.face, 13, p as i64, 0)) * rarity;
            } else {
                *habit *= 0.998;
            }
        }
        let hooked = Pursuit::ALL.into_iter().filter(|&p| s.practice[p as usize] > HOOKED);
        let Some(top) = hooked.max_by(|&a, &b| s.fondness(a).total_cmp(&s.fondness(b))) else { return };
        // Любимое не меняют из-за пустяка.
        let changed = s.favourite.is_none_or(|old| s.fondness(top) > s.fondness(old) + 0.1);
        if changed {
            s.favourite = Some(top);
            let line = format!("{}, любимое занятие: {}", s.name, top.label());
            self.log(line);
        } else if s.favourite == Some(done) {
            s.boredom = (s.boredom - 6.0).max(0.0);
            s.feel(("любимое занятие", 6.0), now + FEELING_TICKS);
        }
    }
}
