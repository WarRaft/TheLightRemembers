//! Симуляция мира, в котором существует только освещённое.
//! Ничего не знает о графике и вводе.

mod act;
pub mod body;
mod clay;
pub mod craft;
pub mod fruit;
pub mod hex;
pub mod house;
pub mod lore;
pub mod memory;
mod mind;
pub mod noise;
mod path;
pub mod plan;
pub mod pursuit;
pub mod record;
pub mod settler;
pub mod shade;
pub mod social;
pub mod society;
pub mod strain;
pub mod terrain;
pub mod tide;
pub mod vigil;
mod wonder;
pub mod wood;
pub mod world;

pub use body::Slots;
pub use craft::{Aspect, Craft, Knack};
pub use fruit::{Food, Fruit, Kind};
pub use hex::{Hex, HexMap, HexSet};
pub use house::{Furniture, Piece};
pub use lore::{Belief, Fuel, Guess, Thing, Tool, Truth};
pub use memory::Fallen;
pub use plan::Action;
pub use pursuit::Pursuit;
pub use record::{Note, Sign, Tablet};
pub use settler::{Goal, Item, Quest, Settler, Wear};
pub use shade::Shade;
pub use society::{Deed, Regard, Value};
pub use strain::Outburst;
pub use terrain::Terrain;
pub use tide::Tide;
pub use vigil::Spell;
pub use wood::{Breed, Cut};
pub use world::{Lamp, Tile, World};
