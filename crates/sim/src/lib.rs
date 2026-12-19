//! Симуляция мира, в котором существует только освещённое.
//! Ничего не знает о графике и вводе.

mod act;
pub mod body;
pub mod day;
pub mod hex;
pub mod house;
pub mod memory;
mod mind;
pub mod night;
pub mod noise;
mod path;
pub mod plan;
pub mod settler;
pub mod shade;
pub mod social;
pub mod terrain;
pub mod world;

pub use body::Slots;
pub use day::Phase;
pub use hex::{Hex, HexMap, HexSet};
pub use house::{Furniture, Piece};
pub use memory::Fallen;
pub use night::Spell;
pub use plan::Action;
pub use settler::{Goal, Item, Settler, Wear};
pub use shade::Shade;
pub use terrain::Terrain;
pub use world::{Lamp, Tile, World};
