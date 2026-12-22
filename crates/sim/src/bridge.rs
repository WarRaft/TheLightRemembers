//! Мост. Где люди раз за разом бредут через воду, кладут что-нибудь поперёк гекса, с берега на берег.
//! Сперва — бамбук, связанный верёвкой, а кто научится тесать доски, перекладывает его досками.
//! По мосту ходят посуху, и тени тоже: бамбук и доски им не вода.

use crate::lore::{Thing, Tool, Truth};
use crate::moat::MOAT;
use crate::omen::Rite;
use crate::wood::Cut;
use crate::{Goal, Hex, Item, Settler, Terrain, World};

const FEELING_TICKS: u64 = 1_500;

/// Из чего настил.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Deck {
    /// Стволы бамбука вдоль, перехваченные верёвкой.
    Cane,
    /// Доски поперёк.
    Plank,
}

impl Deck {
    /// Что уходит на настил. На бамбук нужна ещё и верёвка.
    pub fn cost(self) -> (Item, u32) {
        match self {
            Deck::Cane => (Item::Cane, 6),
            Deck::Plank => (Item::Wood(Cut::Plank), 4),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Deck::Cane => "Мост из бамбука",
            Deck::Plank => "Мост из досок",
        }
    }
}

/// Мост на гексе: поперёк какой оси он лежит (соседи `k` и `k + 3` — его берега) и из чего.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bridge {
    pub axis: u8,
    pub deck: Deck,
}

/// Сколько раз должны пройти здесь вброд, чтобы захотелось моста.
const WORN: u32 = 6;
/// Насколько хочется класть мост и насколько — перекладывать бамбук досками.
const SPAN_PULL: f32 = 0.34;
const REDECK_PULL: f32 = 0.30;
/// Сколько тиков кладут настил.
pub(crate) const SPAN_TICKS: u32 = 120;

impl World {
    pub fn bridge(&self, hex: Hex) -> Option<Bridge> {
        self.tiles.get(&hex).and_then(|t| t.bridge)
    }

    /// Куда лечь настилу: оба конца — на сушу или на другой мост. Лучший настил кладут поверх худшего.
    pub(crate) fn span_axis(&self, hex: Hex, deck: Deck) -> Option<u8> {
        let tile = self.tiles.get(&hex)?;
        if tile.terrain != Terrain::Water {
            return None;
        }
        if let Some(old) = tile.bridge {
            return (old.deck < deck).then_some(old.axis);
        }
        let n = hex.neighbors();
        let bank = |h: Hex| self.tiles.get(&h).is_some_and(|t| t.terrain.passable() || t.bridge.is_some());
        // Если берегов несколько, кладут туда, куда чаще ходят: к костру.
        (0..3u8).filter(|&k| bank(n[k as usize]) && bank(n[k as usize + 3])).min_by_key(|&k| {
            let (a, b) = (n[k as usize], n[k as usize + 3]);
            a.distance(Hex::ORIGIN).min(b.distance(Hex::ORIGIN))
        })
    }

    /// Самый исхоженный брод, через который можно перекинуть мост. Кто верит, что вода держит
    /// теней, свой ров не перекрывает: для того в нём и оставлен проход.
    fn worn_ford(&self, s: &Settler) -> Option<Hex> {
        let guards = |h: Hex| h.distance(Hex::ORIGIN) == MOAT && s.believes(Rite::WaterHolds);
        let open = |h: Hex| self.tiles[&h].bridge.is_none() && self.span_axis(h, Deck::Cane).is_some();
        self.tiles
            .iter()
            .filter(|(h, t)| t.crossings >= WORN && !guards(**h) && self.is_safe(**h) && open(**h))
            .max_by_key(|(h, t)| (t.crossings, -h.q, -h.r))
            .map(|(h, _)| *h)
    }

    /// Есть ли брод, через который кто-то из умеющих вязать бамбук хотел бы положить мост.
    pub(crate) fn wants_bridge(&self) -> bool {
        self.settlers.iter().any(|s| self.lashes(s) && self.worn_ford(s).is_some())
    }

    /// Из чего этот человек может сложить настил сейчас: из лучшего, что умеет и что есть.
    fn deck_for(&self, s: &Settler) -> Option<Deck> {
        let planks = self.stock(Item::Wood(Cut::Plank)) >= Deck::Plank.cost().1;
        let billets = self.stock(Item::Wood(Cut::Billet)) >= Deck::Plank.cost().1 && self.can_arm(s, Tool::Adze, true);
        if s.holds(Truth::Yields(Tool::Adze, Thing::Billet)) && (planks || billets) {
            return Some(Deck::Plank);
        }
        let twist =
            s.holds(Truth::Yields(Tool::Hand, Thing::Fiber)) && self.stock(Item::Fiber) >= crate::act::ROPE_FIBER;
        let canes = self.stock(Item::Cane) >= Deck::Cane.cost().1;
        (self.lashes(s) && canes && (s.has_rope || twist)).then_some(Deck::Cane)
    }

    /// Кто умеет, тот кладёт мост там, где все мочат ноги, а бамбуковый перекладывает досками.
    pub(crate) fn weigh_bridge(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Span(hex, deck) = s.goal {
            if self.span_axis(hex, deck).is_some() {
                options.push((s.goal, 0.6));
            }
            return;
        }
        if s.carry.is_some() || self.settlers.iter().any(|o| o.id != s.id && matches!(o.goal, Goal::Span(..))) {
            return;
        }
        let Some(deck) = self.deck_for(s) else { return };
        let worn = self.worn_ford(s).map(|h| (h, SPAN_PULL));
        let cane = || {
            let mut old = self.tiles.iter().filter(|(_, t)| t.bridge.is_some_and(|b| b.deck < deck));
            old.next().map(|(h, _)| (*h, REDECK_PULL))
        };
        let Some((hex, pull)) = worn.or_else(cane) else { return };
        let steps = self.reachable(s.pos, false);
        if hex.neighbors().iter().any(|h| steps.contains_key(h)) {
            options.push((Goal::Span(hex, deck), pull));
        }
    }

    /// Положить настил. Мост лёг — брод забыт. Размокший старый бамбук уже ни на что не годен.
    pub(crate) fn span(&mut self, i: usize, hex: Hex, deck: Deck) -> bool {
        let (item, n) = deck.cost();
        let (Some(axis), Some(left)) = (self.span_axis(hex, deck), self.settlers[i].carried(item).checked_sub(n))
        else {
            return false;
        };
        if deck == Deck::Cane && !self.settlers[i].has_rope {
            return false;
        }
        match deck {
            Deck::Cane => self.settlers[i].has_rope = false,
            Deck::Plank => {
                self.spend_logs(i, n, false);
            }
        }
        self.settlers[i].carry = (left > 0).then_some((item, left));
        let tile = self.tiles.get_mut(&hex).expect("ось нашлась, значит, гекс есть");
        let old = tile.bridge.replace(Bridge { axis, deck });
        tile.crossings = 0;
        if old.is_none() {
            self.stats.bridges += 1;
            self.settlers[i].feel(("сухие ноги", 8.0), self.tick + FEELING_TICKS);
        }
        let name = self.settlers[i].name;
        let what =
            if old.is_some() { "мост теперь из досок" } else { "через воду лёг мост" };
        self.log(format!("{name}: {what}"));
        true
    }
}
