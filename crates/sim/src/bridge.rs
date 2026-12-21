//! Мост. Где люди раз за разом бредут через воду, тот, кто умеет тесать доски, кладёт их
//! поперёк гекса, с берега на берег. По мосту ходят посуху, и тени тоже: доски им не вода.

use crate::lore::{Thing, Tool, Truth};
use crate::moat::MOAT;
use crate::omen::Rite;
use crate::wood::Cut;
use crate::{Goal, Hex, Item, Settler, Terrain, World};

const FEELING_TICKS: u64 = 1_500;

/// Сколько досок ложится на мост.
pub const SPAN_PLANKS: u32 = 4;
/// Сколько раз должны пройти здесь вброд, чтобы захотелось моста.
const WORN: u32 = 6;
/// Насколько хочется класть мост.
const SPAN_PULL: f32 = 0.34;
/// Сколько тиков кладут доски.
pub(crate) const SPAN_TICKS: u32 = 120;

impl World {
    /// Поперёк какой оси лежит мост на этом гексе: соседи `k` и `k + 3` — его берега.
    pub fn bridge(&self, hex: Hex) -> Option<u8> {
        self.tiles.get(&hex).and_then(|t| t.bridge)
    }

    /// Куда класть доски: оба конца должны лечь на сушу или на другой мост.
    pub(crate) fn span_axis(&self, hex: Hex) -> Option<u8> {
        let tile = self.tiles.get(&hex)?;
        if tile.terrain != Terrain::Water || tile.bridge.is_some() {
            return None;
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
    /// теней, свой ров досками не перекрывает: для того в нём и оставлен проход.
    fn worn_ford(&self, s: &Settler) -> Option<Hex> {
        let guards = |h: Hex| h.distance(Hex::ORIGIN) == MOAT && s.believes(Rite::WaterHolds);
        self.tiles
            .iter()
            .filter(|(h, t)| t.crossings >= WORN && !guards(**h) && self.is_safe(**h) && self.span_axis(**h).is_some())
            .max_by_key(|(h, t)| (t.crossings, -h.q, -h.r))
            .map(|(h, _)| *h)
    }

    /// Кто умеет тесать доски, тот кладёт мост там, где все мочат ноги.
    pub(crate) fn weigh_bridge(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        if let Goal::Span(hex) = s.goal {
            if self.span_axis(hex).is_some() {
                options.push((s.goal, 0.6));
            }
            return;
        }
        if s.carry.is_some() || !s.holds(Truth::Yields(Tool::Adze, Thing::Billet)) {
            return;
        }
        let Some(hex) = self.worn_ford(s) else { return };
        let busy = self.settlers.iter().any(|o| o.id != s.id && matches!(o.goal, Goal::Span(_)));
        let wood = self.stock(Item::Wood(Cut::Billet)) >= SPAN_PLANKS && self.can_arm(s, Tool::Adze, true);
        if busy || !(wood || self.stock(Item::Wood(Cut::Plank)) >= SPAN_PLANKS) {
            return;
        }
        let steps = self.reachable(s.pos, false);
        if hex.neighbors().iter().any(|h| steps.contains_key(h)) {
            options.push((Goal::Span(hex), SPAN_PULL));
        }
    }

    /// Положить доски. Мост лёг — брод забыт.
    pub(crate) fn span(&mut self, i: usize, hex: Hex) -> bool {
        let plank = Item::Wood(Cut::Plank);
        let (Some(axis), Some(left)) = (self.span_axis(hex), self.settlers[i].carried(plank).checked_sub(SPAN_PLANKS))
        else {
            return false;
        };
        self.spend_logs(i, SPAN_PLANKS, false);
        self.settlers[i].carry = (left > 0).then_some((plank, left));
        let tile = self.tiles.get_mut(&hex).expect("ось нашлась, значит, гекс есть");
        (tile.bridge, tile.crossings) = (Some(axis), 0);
        self.stats.bridges += 1;
        self.settlers[i].feel(("сухие ноги", 8.0), self.tick + FEELING_TICKS);
        let name = self.settlers[i].name;
        self.log(format!("{name}: через воду лёг мост"));
        true
    }
}
