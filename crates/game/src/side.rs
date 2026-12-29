//! Что стоит у костра: снимок двора, чтобы нарисовать каждый огонь со всем его хозяйством.

use tlr_sim::brew::Vat;
use tlr_sim::damp::Airing;
use tlr_sim::spoil::Rack;
use tlr_sim::{Blaze, Cube, Hex, Kind, Smoke, World};

pub struct Side {
    pub pos: Hex,
    pub blaze: Blaze,
    pub sweltering: bool,
    pub hearth: Vec<Cube>,
    pub grades: [u8; 2],
    pub baking: bool,
    /// Обжигают в печи, а не в костре.
    pub inside: bool,
    pub drying: Option<f32>,
    pub shards: bool,
    pub crock: Option<f32>,
    pub glazed: bool,
    /// Роспись на горшке и на втором.
    pub painted: [Option<tlr_sim::Paint>; 2],
    pub pot: Option<Kind>,
    /// Стоит ли в горшке вода и сколько кружек уже вскипело.
    pub water: bool,
    pub boiled: u32,
    pub second: Option<(u8, bool)>,
    pub drum: Option<(f32, u8, bool)>,
    pub vats: Vec<Vat>,
    pub racks: Vec<Rack>,
    pub tubs: Vec<tlr_sim::Tub>,
    pub airing: Vec<Airing>,
    /// Пучки травы на жерди и насколько они высохли.
    pub hanging: Vec<(tlr_sim::Herb, f32)>,
    /// Накрыт ли горшок и чадит ли в костре дёрн.
    pub lidded: bool,
    pub smoky: bool,
    /// Что лежит в яме, если она есть.
    pub pit: Option<(Hex, Vec<(tlr_sim::Fruit, u32)>)>,
    /// Мягкая руда, застывшая лужицей.
    pub spill: Option<tlr_sim::Ore>,
    pub smoke: Smoke,
    pub coaled: bool,
}

impl Side {
    /// Двор того костра, от которого сейчас смотрят на мир.
    fn new(world: &World, pos: Hex) -> Side {
        Side {
            pos,
            blaze: world.blaze(),
            sweltering: world.sweltering(),
            hearth: world.hearth().to_vec(),
            grades: world.crock_grades(),
            baking: world.baking(),
            inside: world.baking() && world.forge_place() != pos,
            drying: world.drying(),
            shards: world.shards(),
            crock: world.crock(),
            glazed: world.glazed(),
            painted: [world.pot_paint(), world.second_paint()],
            pot: world.pot(),
            water: world.watered(),
            boiled: world.boiled(),
            second: world.second_crock(),
            drum: world.drum(),
            vats: world.vats().to_vec(),
            racks: world.racks().to_vec(),
            tubs: world.tubs().to_vec(),
            airing: world.airing().to_vec(),
            hanging: world.hanging(),
            lidded: world.lidded(),
            smoky: world.smoky(),
            pit: world.pit().map(|p| (p.pos, world.pit_fruit())),
            spill: world.spill(),
            smoke: world.smoke(),
            coaled: world.coaled(),
        }
    }

    /// Все дворы, сперва старый.
    pub fn all(world: &mut World) -> Vec<Side> {
        let mut fires: Vec<Hex> = world.yards().map(|y| y.pos).collect();
        fires.sort_by_key(|&h| h != Hex::ORIGIN);
        let look = |pos| {
            let before = world.visit(pos);
            let side = Side::new(world, pos);
            world.visit(before);
            side
        };
        fires.into_iter().map(look).collect()
    }
}
