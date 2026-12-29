//! Двор — всё, что лежит и стоит вокруг одного костра: запасы, дрова, горшок, кладка, палки с плодами.
//!
//! Костров может быть несколько, и у каждого свой двор: что лежит у одного огня, того у другого нет.
//! Человек живёт у своего костра (`Settler::hearth`) и о нехватках судит по его двору. Поэтому мир
//! всегда смотрит от какого-то одного огня: `World::yard` — двор, у которого сейчас решают и работают,
//! а остальные ждут в `World::yards`. Вне чьего-то хода это двор главного костра.

use crate::clay::Ware;
use crate::soil::Pile;
use crate::wood::Logs;
use crate::{Airing, Cube, Cut, Garment, Hex, HexSet, Item, Kiln, Kind, Lamp, Mound, Rack, Settler, Vat, World};

/// На сколько шагов от костра тянется его двор: дальше постели и лавки уже чужие.
pub(crate) const SPAN: u32 = 6;

#[derive(Clone, Debug)]
pub struct Yard {
    /// Где горит костёр.
    pub pos: Hex,
    /// Запас у костра, по `Item as usize`.
    pub(crate) stock: [u32; Item::COUNT],
    /// Запас почвы у костра, по `Cube::index`.
    pub(crate) cubes: Pile,
    /// Запас дров по породам.
    pub(crate) woodpile: [Logs; Cut::ALL.len()],
    /// Кирпичи, которыми обложен костёр.
    pub hearth: Vec<Cube>,
    /// Всё, что вылепили из глины.
    pub(crate) ware: Ware,
    /// Что засыпано в горшок.
    pub(crate) pot: Option<Kind>,
    /// Стоит ли в горшке вода и сколько кружек уже вскипело.
    pub(crate) water: bool,
    pub(crate) boiled: u32,
    /// Остатки масла, которых не хватает на целую меру.
    pub(crate) dregs: f32,
    /// До какого тика костёр раскалён горючей рудой.
    pub(crate) swelter_until: u64,
    /// До какого тика горн раскалён древесным углём.
    pub(crate) coal_until: u64,
    pub kiln: Option<Kiln>,
    pub mound: Option<Mound>,
    /// Палки с плодами у костра.
    pub racks: Vec<Rack>,
    /// Туески с водой: в одном мокнут плоды, в другом волокно или кора.
    pub tubs: Vec<crate::Tub>,
    /// Пучки травы, которые сохнут на жерди.
    pub(crate) sheaves: Vec<crate::Sheaf>,
    /// Яма для плодов и сколько раз вместо неё докопались до скалы.
    pub pit: Option<crate::Pit>,
    pub(crate) delved: u8,
    /// Накрыт ли горшок и до какого тика в костре чадит дёрн.
    pub(crate) lidded: bool,
    pub(crate) smoky_until: u64,
    /// Мягкая руда, застывшая у огня, и бубенцы вокруг двора.
    pub(crate) spill: Option<crate::Ore>,
    pub(crate) bells: Vec<crate::Bell>,
    pub airing: Vec<Airing>,
    pub vats: Vec<Vat>,
    pub(crate) drum: Option<crate::drum::Drum>,
    /// Сшитое, но ещё никем не надетое.
    pub(crate) wardrobe: Vec<Garment>,
    /// До какого тика длится посиделка.
    pub(crate) feast_until: u64,
    /// До какого тика все званы к столу.
    pub(crate) table_until: u64,
    /// Когда здесь в последний раз рассказывали.
    pub(crate) told_at: u64,
    /// Вечер, на который сошлись к этому огню.
    pub(crate) evening: Option<crate::evening::Evening>,
}

impl Yard {
    /// Голое место, где только что развели огонь.
    pub(crate) fn new(pos: Hex) -> Self {
        Self {
            pos,
            stock: [0; Item::COUNT],
            cubes: Pile::default(),
            woodpile: Default::default(),
            hearth: Vec::new(),
            ware: Ware::default(),
            pot: None,
            water: false,
            boiled: 0,
            dregs: 0.0,
            swelter_until: 0,
            coal_until: 0,
            kiln: None,
            mound: None,
            racks: Vec::new(),
            tubs: Vec::new(),
            sheaves: Vec::new(),
            pit: None,
            delved: 0,
            lidded: false,
            smoky_until: 0,
            spill: None,
            bells: Vec::new(),
            airing: Vec::new(),
            vats: Vec::new(),
            drum: None,
            wardrobe: Vec::new(),
            feast_until: 0,
            table_until: 0,
            told_at: 0,
            evening: None,
        }
    }
}

impl World {
    /// Смотреть на мир от костра в `pos`. Возвращает, откуда смотрели раньше.
    pub fn visit(&mut self, pos: Hex) -> Hex {
        let before = self.yard.pos;
        if before != pos
            && let Some(k) = self.yards.iter().position(|y| y.pos == pos)
        {
            std::mem::swap(&mut self.yard, &mut self.yards[k]);
        }
        before
    }

    /// Сделать одно и то же у каждого костра.
    pub(crate) fn at_every_fire(&mut self, act: impl Fn(&mut World)) {
        act(self);
        for pos in self.other_fires() {
            let before = self.visit(pos);
            act(self);
            self.visit(before);
        }
    }

    pub(crate) fn other_fires(&self) -> Vec<Hex> {
        self.yards.iter().map(|y| y.pos).collect()
    }

    /// Все дворы, сперва тот, от которого смотрят.
    pub fn yards(&self) -> impl Iterator<Item = &Yard> {
        std::iter::once(&self.yard).chain(&self.yards)
    }

    /// Который из огней — костёр этого двора.
    pub(crate) fn fire_at(&self) -> usize {
        self.lamps.iter().position(|l| l.fire && l.pos == self.yard.pos).unwrap_or(0)
    }

    /// Костёр этого двора.
    pub(crate) fn fire(&self) -> &Lamp {
        &self.lamps[self.fire_at()]
    }

    /// Стоит ли здесь костёр, пусть и погасший.
    pub fn is_fire(&self, hex: Hex) -> bool {
        self.yards().any(|y| y.pos == hex)
    }

    /// Сколько шагов до ближайшего костра.
    pub(crate) fn to_fire(&self, hex: Hex) -> u32 {
        self.yards().map(|y| y.pos.distance(hex)).min().unwrap_or(u32::MAX)
    }

    /// То же, но до такого, что ещё горит: к погасшему не бегут. Не горит ни один — до своего.
    pub(crate) fn to_burning(&self, hex: Hex) -> u32 {
        let lit = self.lamps.iter().filter(|l| l.fire && l.fuel > 0.0);
        lit.map(|l| l.pos.distance(hex)).min().unwrap_or_else(|| self.yard.pos.distance(hex))
    }

    /// Те, кто живёт у этого костра.
    pub(crate) fn kin(&self) -> impl Iterator<Item = &Settler> {
        self.settlers.iter().filter(|s| s.hearth == self.yard.pos)
    }

    pub(crate) fn folk(&self) -> usize {
        self.kin().count()
    }

    /// Стоит ли эта вещь в этом дворе.
    pub(crate) fn in_yard(&self, hex: Hex) -> bool {
        self.yards.is_empty() || hex.distance(self.yard.pos) <= SPAN
    }

    /// Места, куда по свету можно дойти от какого-нибудь костра.
    pub(crate) fn around_fires(&self) -> HexSet {
        let mut all = self.around_fire(u32::MAX);
        for y in &self.yards {
            all.extend(self.lit_around(y.pos, u32::MAX));
        }
        all
    }
}
