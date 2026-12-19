//! Поселенец: тело, нужды, цель и план.

use std::collections::VecDeque;

use crate::{Action, Hex, Slots};

pub const TORCH_TICKS: u32 = 700;
/// Сколько тиков человек выдерживает в полной темноте.
pub const FEAR_MAX: u32 = 150;
/// Сколько одинаковых предметов можно унести.
pub const CARRY_LIMIT: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Wood,
    Berries,
    Stew,
}

impl Item {
    /// Насколько порция утоляет голод; `None` — несъедобно.
    pub fn nutrition(self) -> Option<f32> {
        match self {
            Item::Wood => None,
            Item::Berries => Some(35.0),
            Item::Stew => Some(70.0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Item::Wood => "дрова",
            Item::Berries => "ягоды",
            Item::Stew => "похлёбка",
        }
    }
}

/// Зачем: мотивация. Как её достичь, решает планировщик (см. `plan`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Idle,
    Eat,
    Sleep,
    Cook,
    /// Вернуться к костру и сложить ношу.
    Return,
    Gather(Item, Hex),
    /// Уйти с факелом во тьму искать предмет.
    Explore(Item, Hex),
    Refuel(Hex),
    Build(Hex),
    /// Факела нет, вокруг тьма.
    Flee,
}

impl Goal {
    /// Место, которое незачем занимать двоим.
    pub fn target(self) -> Option<Hex> {
        match self {
            Goal::Gather(_, h) | Goal::Refuel(h) | Goal::Build(h) => Some(h),
            _ => None,
        }
    }

    /// То же самое стремление, даже если цель уточнилась.
    pub fn same_kind(self, other: Goal) -> bool {
        match (self, other) {
            (Goal::Explore(a, _), Goal::Explore(b, _)) => a == b,
            _ => self == other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Goal::Idle => "отдохнуть у огня",
            Goal::Eat => "утолить голод",
            Goal::Sleep => "выспаться",
            Goal::Cook => "приготовить еду",
            Goal::Return => "вернуться к костру",
            Goal::Gather(Item::Wood, _) => "добыть дров",
            Goal::Gather(..) => "набрать ягод",
            Goal::Explore(Item::Wood, _) => "найти лес во тьме",
            Goal::Explore(..) => "найти еду во тьме",
            Goal::Refuel(Hex::ORIGIN) => "накормить костёр",
            Goal::Refuel(_) => "заправить фонарь",
            Goal::Build(_) => "поставить фонарь",
            Goal::Flee => "бежать к свету",
        }
    }
}

/// Дело, идущее заодно с планом, пока для него свободны слоты тела.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub goal: Goal,
    pub action: Action,
    pub work: u32,
}

#[derive(Clone, Debug)]
pub struct Settler {
    pub id: u32,
    pub name: &'static str,
    pub pos: Hex,
    /// Нужды: 0 — всё хорошо, 100 — предел.
    pub hunger: f32,
    pub fatigue: f32,
    pub health: f32,
    pub fear: u32,
    /// Множитель охоты идти во тьму.
    pub bravery: f32,
    /// Сколько тиков ещё горит факел; 0 — факела нет.
    pub torch: u32,
    pub carry: Option<(Item, u32)>,
    pub goal: Goal,
    /// Оставшиеся действия; первое выполняется сейчас.
    pub plan: VecDeque<Action>,
    /// Сколько тиков вложено в текущее действие.
    pub work: u32,
    pub side: Option<Side>,
    /// Последнее взвешивание целей, от лучшей к худшей.
    pub options: Vec<(Goal, f32)>,
    pub(crate) path: Vec<Hex>,
}

impl Settler {
    pub fn carried(&self, item: Item) -> u32 {
        self.carry.filter(|c| c.0 == item).map_or(0, |c| c.1)
    }

    /// Что сейчас делает эта часть тела.
    pub fn doing(&self, slot: Slots) -> Option<Action> {
        let main = self.plan.front().copied();
        main.filter(|a| a.slots().overlaps(slot))
            .or_else(|| self.active_side().map(|s| s.action).filter(|a| a.slots().overlaps(slot)))
    }

    /// Побочное дело, если план сейчас не занял его слоты.
    pub(crate) fn active_side(&self) -> Option<Side> {
        let busy = self.plan.front().map(|a| a.slots());
        self.side.filter(|s| !busy.is_some_and(|b| b.overlaps(s.action.slots())))
    }

    pub fn asleep(&self) -> bool {
        self.plan.front() == Some(&Action::Sleep) && self.work > 0
    }
}

pub(crate) const NAMES: [&str; 20] = [
    "Мира", "Тихон", "Веста", "Лука", "Ярина", "Остап", "Злата", "Марк", "Дара", "Прохор", "Ника",
    "Гордей", "Лада", "Савва", "Ива", "Демьян", "Рада", "Фома", "Ася", "Клим",
];
