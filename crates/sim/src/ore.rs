//! Руда. Форма у неё одна на всех, гранёная друза, и только она в этом мире блестит.
//! Какая это руда, видно по цвету и узору, а на что она годится, покажет огонь:
//! одна вспыхивает и греет, другая растекается на любом костре, а из третьей выходит металл
//! на инструмент, но только на древесном угле. Какие руды есть в мире, насколько
//! они редки и прочны, выпадает один раз, при сотворении. Названий у них нет.

use crate::lore::{Tool, Truth};
use crate::{Goal, Hex, Settler, Thing, World, noise};

const SIGHT: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ginger,
    Gold,
    White,
    Blue,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    Smooth,
    Speckled,
    Banded,
}

/// Цвет и узор остаются теми же в скале, в куске и в лезвии.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ore {
    pub tone: Tone,
    pub grain: Grain,
}

impl Ore {
    pub const COUNT: usize = 15;

    pub fn all() -> [Ore; Self::COUNT] {
        std::array::from_fn(|i| Ore {
            tone: [Tone::Ginger, Tone::Gold, Tone::White, Tone::Blue, Tone::Dark][i / 3],
            grain: [Grain::Smooth, Grain::Speckled, Grain::Banded][i % 3],
        })
    }

    pub fn index(self) -> usize {
        self.tone as usize * 3 + self.grain as usize
    }

    pub fn label(self) -> String {
        let tone = match self.tone {
            Tone::Ginger => "рыжая",
            Tone::Gold => "жёлтая",
            Tone::White => "белая",
            Tone::Blue => "синяя",
            Tone::Dark => "тёмная",
        };
        let grain = match self.grain {
            Grain::Smooth => "гладкая",
            Grain::Speckled => "крапчатая",
            Grain::Banded => "слоистая",
        };
        format!("{tone} {grain}")
    }
}

/// Что из руды выходит.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate {
    /// Горит; сколько огня в одном куске.
    Burns(f32),
    /// Мягкая: плавится на простом костре, но инструмента из неё не выйдет.
    Soft,
    /// Металл: во сколько раз он износостойче среднего.
    Metal { wear: f32 },
}

impl Fate {
    pub fn label(self) -> &'static str {
        match self {
            Fate::Burns(f) if f < 7.0 => "горит слабо",
            Fate::Burns(f) if f < 13.0 => "горит жарко",
            Fate::Burns(_) => "горит жарко и долго",
            Fate::Soft => "плавится в костре, мягкая",
            Fate::Metal { wear, .. } => match wear {
                w if w < 0.6 => "металл, стирается сразу",
                w if w < 0.85 => "металл, стирается быстро",
                w if w < 1.15 => "металл, держится сносно",
                w if w < 1.4 => "металл, держится долго",
                _ => "металл, почти не стирается",
            },
        }
    }
}

/// Жила в скале: какая руда и сколько кусков ещё осталось.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lode {
    pub ore: Ore,
    pub left: u8,
}

/// Законы о рудах этого мира.
#[derive(Clone, Debug)]
pub(crate) struct Ores {
    /// Руда, её природа и доля среди жил.
    kinds: Vec<(Ore, Fate, f32)>,
    /// Как часто в скале попадается жила.
    share: f32,
}

impl Ores {
    pub(crate) fn new(seed: u64) -> Self {
        let seed = seed ^ 313;
        let mut order = Ore::all().map(|o| (noise::hash(seed, o.tone as i64, o.grain as i64, 1), o));
        order.sort_by_key(|o| o.0);
        let count = 3 + (noise::hash(seed, 0, 0, 2) % 4) as usize;
        let burning = crate::odds::Law::OreBurns.of(seed, 0);
        let soft = burning + crate::odds::Law::OreSoft.of(seed, 0);
        // Мир без твёрдого металла пересоздают: дальше камня в нём не уйти.
        let natures = (0..).map(|again| -> Vec<Fate> {
            let nature = |k: i64| {
                let bell = noise::normal(seed, k, again, 5);
                let lot = noise::hash01(seed, k, again, 4);
                if lot < burning {
                    Fate::Burns((10.0 + 3.0 * bell).clamp(3.0, 18.0))
                } else if lot < soft {
                    Fate::Soft
                } else {
                    Fate::Metal { wear: (1.0 + 0.3 * bell).clamp(0.3, 1.8) }
                }
            };
            (0..count as i64).map(nature).collect()
        });
        let mut natures = natures.filter(|all| all.iter().any(|n| matches!(n, Fate::Metal { .. })));
        let natures = natures.next().expect("бесконечный перебор");
        let part = |k: usize| 0.05 + noise::hash01(seed, k as i64, 0, 6).powi(2);
        let kinds = natures.into_iter().enumerate().map(|(k, n)| (order[k].1, n, part(k))).collect();
        Self { kinds, share: crate::odds::Law::VeinShare.of(seed, 0) }
    }

    /// Жила, которой случилось быть в этой скале.
    pub(crate) fn sprout(&self, roll: u64) -> Option<Lode> {
        if noise::hash01(roll, 3, 0, 0) >= self.share {
            return None;
        }
        let mut left = noise::hash01(roll, 4, 0, 0) * self.kinds.iter().map(|k| k.2).sum::<f32>();
        let found = self.kinds.iter().find(|k| {
            left -= k.2;
            left < 0.0
        });
        let ore = found.unwrap_or(&self.kinds[0]).0;
        Some(Lode { ore, left: 1 + (noise::hash(roll, 5, 0, 0) % 3) as u8 })
    }

    pub(crate) fn nature(&self, ore: Ore) -> Fate {
        self.kinds.iter().find(|k| k.0 == ore).map_or(Fate::Metal { wear: 1.0 }, |k| k.1)
    }

    #[cfg(test)]
    pub(crate) fn only(ore: Ore, nature: Fate) -> Self {
        Self { kinds: vec![(ore, nature, 1.0)], share: 0.1 }
    }

    #[cfg(test)]
    pub(crate) fn kinds(&self) -> impl Iterator<Item = (Ore, Fate)> {
        self.kinds.iter().map(|k| (k.0, k.1))
    }
}

/// Что человек знает о руде.
#[derive(Clone, Copy, Debug)]
pub struct Assay {
    pub ore: Ore,
    pub nature: Fate,
    /// Довели ли дело до конца. Если нет, известно лишь, что огню не хватило жара.
    pub worked: bool,
    /// Кто рассказал; `None` — видел сам.
    pub told_by: Option<u32>,
}

impl Assay {
    pub fn label(&self) -> &'static str {
        if self.worked { self.nature.label() } else { "этому огню не поддаётся" }
    }
}

impl Settler {
    pub fn assay(&self, ore: Ore) -> Option<&Assay> {
        self.assays.iter().find(|a| a.ore == ore)
    }

    pub(crate) fn knows_soft(&self, ore: Ore) -> bool {
        self.assay(ore).is_some_and(|a| a.nature == Fate::Soft)
    }

    /// Кусок, из которого всё равно ничего не выковать, за поясом не носят, пока не умеют лить.
    fn drop_soft(&mut self) {
        if !self.holds(Truth::Casts) && self.soft_ore().is_some() {
            self.ore = None;
        }
    }

    pub(crate) fn knows_burning(&self, ore: Ore) -> bool {
        self.assay(ore).is_some_and(|a| matches!(a.nature, Fate::Burns(_)))
    }
}

impl World {
    pub fn sweltering(&self) -> bool {
        self.tick < self.yard.swelter_until && self.fire().fuel > 0.0
    }

    /// Хватит ли огня на эту руду, насколько человек знает. Костёр варит и сушит, а твёрдому металлу
    /// нужна печь на древесном угле.
    pub(crate) fn hot_enough(&self, s: &Settler, ore: Ore) -> bool {
        s.assay(ore).is_none_or(|a| match a.nature {
            Fate::Metal { .. } => self.furnace().is_some() && self.has_char(),
            _ => true,
        })
    }

    /// Ждёт ли кузнеца руда, которой этот огонь слаб.
    pub(crate) fn lacks_heat(&self, s: &Settler) -> bool {
        s.ore.is_some_and(|o| !self.hot_enough(s, o)) || s.assays.iter().any(|a| !a.worked)
    }

    /// Ближняя жила: для огня — та, что горит, для ковки — любая другая.
    /// Из знакомых металлов за прочным не лень пройти и дальше.
    pub(crate) fn nearest_lode(&self, s: &Settler, from: Hex, fuel: bool) -> Option<Hex> {
        let near = self.reachable(from, false);
        let ore = |h: Hex| self.tiles.get(&h).and_then(|t| t.vein).map(|v| v.ore);
        let cost = |d: u32, ore: Ore| {
            let wear = match s.assay(ore).map(|a| a.nature) {
                Some(Fate::Metal { wear, .. }) => wear,
                _ => 1.0,
            };
            d as f32 - 12.0 * wear
        };
        let spots = near.iter().flat_map(|(h, &d)| h.neighbors().map(|n| (d, n)));
        let spots = spots.filter_map(|(d, n)| ore(n).map(|o| (cost(d, o), n, o)));
        let spots =
            spots.filter(|x| s.knows_burning(x.2) == fuel && !s.knows_soft(x.2) && (fuel || self.hot_enough(s, x.2)));
        spots.min_by(|a, b| a.0.total_cmp(&b.0).then((a.1.q, a.1.r).cmp(&(b.1.q, b.1.r)))).map(|x| x.1)
    }

    /// Проходя мимо жилы, отбить от неё кусок: незнакомый — из любопытства, мягкий — если есть что отлить.
    /// Специально за этим во тьму не ходят, а мимо блестящего не проходят.
    pub(crate) fn chip(&mut self, i: usize) {
        let s = &self.settlers[i];
        let able = s.has_stone && s.ore.is_none() && s.holds(Truth::Yields(Tool::Stone, Thing::Vein));
        if !able || s.goal == Goal::Flee || self.threat_to(i).is_some() {
            return;
        }
        let tempting = |o: Ore| s.assay(o).is_none() || (s.knows_soft(o) && self.casts_for(s));
        let vein = |h: &Hex| self.tiles.get(h).and_then(|t| t.vein).is_some_and(|v| tempting(v.ore));
        let Some(hex) = s.pos.neighbors().into_iter().find(vein) else { return };
        self.break_vein(i, hex);
        self.settlers[i].speech = Some(("Возьму с собой, вон как блестит", self.tick + 40));
    }

    /// Отколоть от жилы один кусок.
    pub(crate) fn break_vein(&mut self, i: usize, hex: Hex) {
        let Some(tile) = self.tiles.get_mut(&hex) else { return };
        self.settlers[i].ore = tile.vein.map(|v| v.ore);
        tile.vein = tile.vein.filter(|v| v.left > 1).map(|v| Lode { left: v.left - 1, ..v });
    }

    /// Видна ли на свету руда, о которой человек ещё ничего не знает.
    pub(crate) fn strange_lode(&self, s: &Settler) -> bool {
        let found = s.holds(Truth::Yields(Tool::Stone, Thing::Vein)).then(|| self.nearest_lode(s, s.pos, false));
        let ore = found.flatten().and_then(|h| self.tiles.get(&h)?.vein).map(|v| v.ore);
        ore.is_some_and(|o| s.assay(o).is_none())
    }

    /// Увиденное у огня узнают все, кто рядом.
    pub(crate) fn assess(&mut self, i: usize, ore: Ore, worked: bool) {
        let (pos, name) = (self.settlers[i].pos, self.settlers[i].name);
        let assay = Assay { ore, nature: self.ores.nature(ore), worked, told_by: None };
        if self.settlers.iter().all(|s| s.assay(ore).is_none_or(|a| worked && !a.worked)) {
            self.log(format!("{name}, новая руда: {} = {}", ore.label(), assay.label()));
        }
        for s in self.settlers.iter_mut().filter(|s| s.pos.distance(pos) <= SIGHT && !s.asleep()) {
            if s.assay(ore).is_none_or(|a| worked || !a.worked) {
                s.assays.retain(|a| a.ore != ore);
                s.assays.push(assay);
                s.drop_soft();
            }
        }
    }

    /// Бросить горючую руду в костёр или, если на ней пробовали ковать, в печь.
    pub(crate) fn stoke(&mut self, i: usize, place: Hex) -> bool {
        let Some(ore) = self.settlers[i].ore else { return false };
        let Fate::Burns(fire) = self.ores.nature(ore) else { return false };
        self.settlers[i].ore = None;
        self.stats.smouldered += 1;
        match self.yard.kiln.as_mut().filter(|k| k.done && k.pos == place) {
            Some(kiln) => kiln.feed(fire),
            None => {
                let at = self.fire_at();
                self.lamps[at].feed(fire);
                self.yard.swelter_until = self.tick + (fire * 60.0) as u64;
            }
        }
        self.assess(i, ore, true);
        true
    }

    /// Руда, о которой первый знает, а второй нет.
    pub(crate) fn assay_for(&self, from: &Settler, to: &Settler) -> Option<Assay> {
        from.assays.iter().find(|a| to.assay(a.ore).is_none_or(|b| a.worked && !b.worked)).copied()
    }

    pub(crate) fn teach_ore(&mut self, from: usize, to: usize, assay: Assay) {
        let (teacher, name, pupil) = (self.settlers[from].id, self.settlers[from].name, self.settlers[to].name);
        self.settlers[to].assays.retain(|a| a.ore != assay.ore);
        self.settlers[to].assays.push(Assay { told_by: Some(teacher), ..assay });
        self.settlers[to].drop_soft();
        self.stats.taught += 1;
        self.log(format!("{name} и {pupil}, о рудах: {} = {}", assay.ore.label(), assay.label()));
    }
}
