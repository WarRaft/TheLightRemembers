//! Симуляция мира, в котором существует только освещённое.
//! Ничего не знает о графике и вводе.

mod act;
pub mod body;
pub mod hex;
mod mind;
pub mod noise;
mod path;
pub mod plan;
pub mod settler;
pub mod shade;
pub mod social;
pub mod terrain;
pub mod world;

pub use body::Slots;
pub use hex::{Hex, HexMap, HexSet};
pub use plan::Action;
pub use settler::{Goal, Item, Settler, Wear};
pub use shade::Shade;
pub use terrain::Terrain;
pub use world::{Lamp, Tile, World};
