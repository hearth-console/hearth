//! What BathynomOS's engines share to run what a recipe installed
//! ([ADR 0041](../../../docs/adr/0041-recipes.md)): `bathynomos-native` runs the
//! programs for Linux, and `bathynomos-pc` those for Windows.

mod layers;
mod output;
mod program;
mod settings;

pub use layers::{Installed, PLAYER_LAYERS, SETUP, own_cache};
pub use output::each_line;
pub use program::{process, read_recipe, spawn};
pub use settings::Settings;
