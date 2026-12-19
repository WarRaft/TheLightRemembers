//! От цели к действиям.
//!
//! Действие — это глагол с объектом: «идти → костёр», «взять → дрова».
//! У каждого есть условия (`needs`), у каждого условия — действие, которое его
//! выполняет (`way_to`). Цель задаёт только нужное состояние, а цепочка
//! выводится раскруткой условий назад. Новое умение — это новый глагол с его
//! условиями; прописывать сценарии не нужно.

use std::collections::VecDeque;

use crate::settler::{CARRY_LIMIT, TORCH_TICKS, Wear};
use crate::social::{PASTIMES, TALKS};
use crate::world::{LAMP_COST, POT_SIZE};
use crate::{Goal, Hex, Item, Settler, Slots, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Into {
    Stock,
    Pot,
    Lamp(Hex),
}

/// Тот, к кому подходят: он сам ходит, поэтому это не точка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Person(u32),
    Shade(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Подойти не дальше `reach` гексов.
    Go { to: Hex, reach: u32 },
    Approach(Who),
    Take(Item, u32),
    Put(Item, u32, Into),
    Chop(Hex),
    Pick(Hex),
    Mow(Hex),
    PickUp(Hex),
    Eat(Item),
    Sleep,
    Cook,
    LightTorch,
    DouseTorch,
    Search(Item, Hex),
    Build(Hex),
    Sew(Wear),
    PutOn(Wear),
    WarmUp,
    Talk(u8, u32),
    Pastime(u8),
    Strike(u32),
    Shout,
}

/// Состояние, которое может понадобиться действию или цели.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fact {
    Near(Hex, u32),
    Beside(Who),
    Holding(Item, u32),
    HandsFree,
    TorchLit,
    TorchOut,
    PotFilled,
    FireStoked,
    Sewn(Wear),
    /// Результат самого действия: наступает, только когда оно сделано.
    Done(Action),
}

/// Мир глазами планировщика: что изменится, когда план дойдёт до этого места.
struct Sketch {
    pos: Hex,
    /// Насколько `pos` неточна: «где-то в стольких шагах отсюда».
    slack: u32,
    carry: Option<(Item, u32)>,
    torch: bool,
    fresh_torch: bool,
    pot: bool,
    stoked: bool,
    sewn: Option<Wear>,
    beside: Option<Who>,
    plan: VecDeque<Action>,
}

impl Sketch {
    fn holds(&self, fact: Fact) -> bool {
        match fact {
            Fact::Near(hex, reach) => self.pos.distance(hex) + self.slack <= reach,
            Fact::Holding(item, n) => self.carry.is_some_and(|(i, have)| i == item && have >= n),
            Fact::HandsFree => self.carry.is_none(),
            Fact::TorchLit => self.fresh_torch,
            Fact::TorchOut => !self.torch,
            Fact::PotFilled => self.pot,
            Fact::FireStoked => self.stoked,
            Fact::Sewn(wear) => self.sewn == Some(wear),
            Fact::Beside(who) => self.beside == Some(who),
            Fact::Done(_) => false,
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Go { to, reach } => {
                (self.pos, self.slack) = (to, reach);
                self.beside = None;
            }
            Action::Approach(who) => self.beside = Some(who),
            Action::Sew(wear) => {
                self.sewn = Some(wear);
                self.carry = None;
            }
            Action::Take(item, n) => self.carry = Some((item, n)),
            Action::Put(item, n, into) => {
                let left = self.carry.map_or(0, |c| c.1).saturating_sub(n);
                self.carry = (left > 0).then_some((item, left));
                self.pot |= into == Into::Pot;
                self.stoked |= into == Into::Lamp(Hex::ORIGIN);
            }
            Action::LightTorch => (self.torch, self.fresh_torch) = (true, true),
            Action::DouseTorch => (self.torch, self.fresh_torch) = (false, false),
            _ => {}
        }
        self.plan.push_back(action);
    }
}

impl Action {
    /// Что должно быть правдой, чтобы взяться за действие. Порядок важен:
    /// сначала добыть вещь, потом нести её к месту.
    fn needs(self) -> Vec<Fact> {
        const BY_FIRE: Fact = Fact::Near(Hex::ORIGIN, 1);
        match self {
            Action::Go { .. } | Action::Approach(_) | Action::Shout => vec![],
            Action::Take(..) => vec![Fact::HandsFree, BY_FIRE],
            Action::Put(item, n, into) => {
                let place = if let Into::Lamp(hex) = into { hex } else { Hex::ORIGIN };
                vec![Fact::Holding(item, n), Fact::Near(place, 1)]
            }
            Action::Chop(hex) | Action::Pick(hex) | Action::Mow(hex) | Action::PickUp(hex) => {
                vec![Fact::Near(hex, 0)]
            }
            Action::Sew(wear) => {
                let (item, n) = wear.cost();
                vec![Fact::Holding(item, n), BY_FIRE]
            }
            Action::PutOn(wear) => vec![Fact::HandsFree, Fact::Sewn(wear), BY_FIRE],
            Action::WarmUp => vec![Fact::Near(Hex::ORIGIN, 2)],
            Action::Talk(_, id) => vec![Fact::Beside(Who::Person(id))],
            Action::Strike(id) => vec![Fact::HandsFree, Fact::Beside(Who::Shade(id))],
            Action::Pastime(p) if PASTIMES[p as usize].by_fire => vec![Fact::Near(Hex::ORIGIN, 2)],
            Action::Pastime(_) => vec![],
            Action::Eat(item) => vec![Fact::Holding(item, 1)],
            Action::Sleep => vec![Fact::Near(Hex::ORIGIN, 3)],
            Action::Cook => vec![Fact::PotFilled, Fact::FireStoked, Fact::HandsFree, BY_FIRE],
            Action::LightTorch | Action::DouseTorch => vec![BY_FIRE],
            Action::Search(..) => vec![Fact::HandsFree, Fact::TorchLit],
            Action::Build(hex) => vec![Fact::Holding(Item::Wood, LAMP_COST), Fact::Near(hex, 1)],
        }
    }

    /// Какие части тела занимает действие.
    pub fn slots(self) -> Slots {
        match self {
            Action::Go { .. } | Action::Approach(_) => Slots::LEGS,
            // Искать — значит идти и смотреть по сторонам.
            Action::Search(..) => Slots::LEGS.and(Slots::HEAD),
            Action::Take(..) | Action::Put(..) | Action::LightTorch | Action::DouseTorch => {
                Slots::HANDS
            }
            // Работа руками, но с места не сойти.
            Action::Chop(_)
            | Action::Pick(_)
            | Action::Mow(_)
            | Action::PickUp(_)
            | Action::Cook
            | Action::Build(_)
            | Action::Sew(_)
            | Action::PutOn(_)
            | Action::WarmUp
            | Action::Strike(_) => Slots::HANDS.and(Slots::LEGS),
            Action::Talk(t, _) => TALKS[t as usize].slots,
            Action::Pastime(p) => PASTIMES[p as usize].slots,
            Action::Shout => Slots::HEAD,
            Action::Eat(_) => Slots::HEAD,
            Action::Sleep => Slots::ALL,
        }
    }

    /// Дело, которое можно доделать на ходу, отойдя от места.
    pub(crate) fn portable(self) -> bool {
        match self {
            Action::Eat(_) => true,
            Action::Pastime(p) => self.slots() == Slots::HEAD && !PASTIMES[p as usize].by_fire,
            _ => false,
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            Action::Go { .. } => "идти",
            Action::Approach(_) => "подойти",
            Action::Take(..) => "взять",
            Action::Put(..) => "положить",
            Action::Chop(_) => "рубить",
            Action::Pick(_) | Action::Mow(_) => "собирать",
            Action::PickUp(_) => "поднять",
            Action::Eat(_) => "есть",
            Action::Sleep => "спать",
            Action::Cook => "варить",
            Action::LightTorch => "зажечь",
            Action::DouseTorch => "погасить",
            Action::Search(..) => "искать",
            Action::Build(_) => "ставить",
            Action::Sew(_) => "шить",
            Action::PutOn(_) => "надеть",
            Action::WarmUp => "греть",
            Action::Talk(t, _) => TALKS[t as usize].verb,
            Action::Pastime(p) => PASTIMES[p as usize].verb,
            Action::Strike(_) => "бить",
            Action::Shout => "кричать",
        }
    }

    pub fn object(self, world: &World) -> String {
        let name = |id| world.person(id).map_or("никто", |p| p.name).to_string();
        match self {
            Action::Go { to: Hex::ORIGIN, .. } => "костёр".into(),
            Action::Go { to, .. } => format!("точка {}, {}", to.q, to.r),
            Action::Take(item, n) => format!("{} ×{n}", item.label()),
            Action::Put(item, _, into) => {
                let place = match into {
                    Into::Stock => "запас",
                    Into::Pot => "котёл",
                    Into::Lamp(Hex::ORIGIN) => "костёр",
                    Into::Lamp(_) => "фонарь",
                };
                format!("{} в {place}", item.label())
            }
            Action::Chop(_) => "дерево".into(),
            Action::Pick(_) => "куст".into(),
            Action::Eat(item) => if item == Item::Stew { "похлёбку" } else { item.label() }.into(),
            Action::Sleep => "себя".into(),
            Action::Cook => "похлёбку".into(),
            Action::LightTorch | Action::DouseTorch => "факел".into(),
            Action::Search(Item::Wood, _) => "лес".into(),
            Action::Search(..) => "еду".into(),
            Action::Build(_) => "фонарь".into(),
            Action::Approach(Who::Person(id)) | Action::Talk(_, id) => name(id),
            Action::Approach(Who::Shade(_)) | Action::Strike(_) => "тень".into(),
            Action::Mow(_) => "траву".into(),
            Action::PickUp(_) => "мех".into(),
            Action::Sew(wear) | Action::PutOn(wear) => wear.label().into(),
            Action::WarmUp => "руки".into(),
            Action::Pastime(p) => PASTIMES[p as usize].object.into(),
            Action::Shout => "«помогите!»".into(),
        }
    }
}

impl World {
    /// Цепочка действий, ведущая к цели; `None` — сейчас она недостижима.
    pub(crate) fn plan(&self, s: &Settler, goal: Goal) -> Option<VecDeque<Action>> {
        let mut sketch = Sketch {
            pos: s.pos,
            slack: 0,
            carry: s.carry,
            torch: s.torch > 0,
            // С огарком во тьму не выходят, но уже ушедшие идут с тем, что есть.
            fresh_torch: s.torch > TORCH_TICKS / 2 || (s.torch > 0 && !self.is_safe(s.pos)),
            pot: self.pot,
            stoked: false,
            sewn: None,
            beside: None,
            plan: VecDeque::new(),
        };
        for fact in self.wanted(s, goal)? {
            self.satisfy(fact, &mut sketch)?;
        }
        Some(sketch.plan)
    }

    /// Состояние, которого хочет цель.
    fn wanted(&self, s: &Settler, goal: Goal) -> Option<Vec<Fact>> {
        Some(match goal {
            Goal::Idle => vec![],
            Goal::Eat => vec![Fact::Done(Action::Eat(self.food_for(s)?))],
            Goal::Sleep => vec![Fact::Done(Action::Sleep)],
            Goal::Cook => vec![Fact::Done(Action::Cook)],
            Goal::Return => vec![Fact::HandsFree, Fact::Near(Hex::ORIGIN, 1), Fact::TorchOut],
            Goal::Gather(item, hex) => vec![Fact::Done(match item {
                Item::Wood => Action::Chop(hex),
                Item::Berries => Action::Pick(hex),
                Item::Fiber => Action::Mow(hex),
                Item::Pelt => Action::PickUp(hex),
                Item::Stew => return None,
            })],
            Goal::Warm => vec![Fact::Done(Action::WarmUp)],
            Goal::Dress(wear) => vec![Fact::Done(Action::PutOn(wear))],
            Goal::Talk(talk, id) => vec![Fact::Done(Action::Talk(talk, id))],
            Goal::Pastime(p) => vec![Fact::Done(Action::Pastime(p))],
            Goal::Fight(id) => vec![Fact::Done(Action::Strike(id))],
            Goal::Help(id) => vec![Fact::TorchLit, Fact::Beside(Who::Person(id))],
            Goal::Shout => vec![Fact::Done(Action::Shout)],
            Goal::Explore(item, hex) => vec![Fact::Done(Action::Search(item, hex))],
            Goal::Refuel(hex) => {
                let lamp = self.lamps.iter().find(|l| l.pos == hex)?;
                let wanted = (lamp.capacity() - lamp.fuel).floor() as u32;
                let in_hands = s.carried(Item::Wood);
                let available = if in_hands > 0 { in_hands } else { self.stock(Item::Wood) };
                let n = wanted.min(available).min(CARRY_LIMIT);
                if n == 0 {
                    return None;
                }
                vec![Fact::Done(Action::Put(Item::Wood, n, Into::Lamp(hex)))]
            }
            Goal::Build(hex) => vec![Fact::Done(Action::Build(hex))],
            Goal::Flee => {
                let haven = self.safe.iter().min_by_key(|h| (h.distance(s.pos), h.q, h.r));
                vec![Fact::Near(haven.copied().unwrap_or(Hex::ORIGIN), 0)]
            }
        })
    }

    fn satisfy(&self, fact: Fact, sketch: &mut Sketch) -> Option<()> {
        let already = match fact {
            Fact::Sewn(wear) => self.has_sewn(wear),
            Fact::Beside(who) => {
                sketch.slack == 0 && self.whereabouts(who)?.distance(sketch.pos) <= 1
            }
            _ => false,
        };
        if already || sketch.holds(fact) {
            return Some(());
        }
        let action = self.way_to(fact, sketch)?;
        for need in action.needs() {
            self.satisfy(need, sketch)?;
        }
        sketch.apply(action);
        Some(())
    }

    /// Каким действием добиться состояния.
    fn way_to(&self, fact: Fact, sketch: &Sketch) -> Option<Action> {
        Some(match fact {
            Fact::Near(to, reach) => Action::Go { to, reach },
            Fact::Holding(item, n) if self.stock(item) >= n => Action::Take(item, n),
            Fact::Holding(..) => return None,
            Fact::HandsFree => {
                let (item, n) = sketch.carry?;
                Action::Put(item, n, Into::Stock)
            }
            Fact::TorchLit => Action::LightTorch,
            Fact::TorchOut => Action::DouseTorch,
            Fact::PotFilled => Action::Put(Item::Berries, POT_SIZE, Into::Pot),
            Fact::FireStoked => Action::Put(Item::Wood, 1, Into::Lamp(Hex::ORIGIN)),
            Fact::Sewn(wear) => Action::Sew(wear),
            Fact::Beside(who) => Action::Approach(who),
            Fact::Done(action) => action,
        })
    }

    pub(crate) fn whereabouts(&self, who: Who) -> Option<Hex> {
        match who {
            Who::Person(id) => self.person(id).map(|p| p.pos),
            Who::Shade(id) => self.shades.iter().find(|s| s.id == id).map(|s| s.pos),
        }
    }

    /// Что этот человек стал бы есть: из рук, потом горячее, потом сырое.
    pub(crate) fn food_for(&self, s: &Settler) -> Option<Item> {
        let in_hands = s.carry.map(|c| c.0).filter(|i| i.nutrition().is_some());
        in_hands.or_else(|| {
            let mut stocked = [Item::Stew, Item::Berries].into_iter();
            stocked.find(|&i| self.is_safe(s.pos) && self.stock(i) > 0)
        })
    }
}
