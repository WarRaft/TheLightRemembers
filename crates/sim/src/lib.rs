//! Симуляция мира, в котором существует только освещённое.
//! Ничего не знает о графике и вводе.

pub mod hex;
pub mod noise;
pub mod terrain;
pub mod world;

pub use hex::Hex;
pub use terrain::Terrain;
pub use world::{Tile, World};
