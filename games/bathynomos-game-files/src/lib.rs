//! The files of games, as a player has them: which files of a folder, a drive or an archive
//! are games, what goes with each, and what a `.bathynomos` package says.
//!
//! The library of the console imports what it finds with this crate, and the preparation
//! tool, on the player's computer, writes packages that it reads back with it, so that both
//! agree on every game. Decisions are recorded in `docs/adr/0018-game-library.md`, covers in
//! `docs/adr/0021-game-visuals.md`, games of several files in
//! `docs/adr/0031-games-of-several-files.md`, Windows games in
//! `docs/adr/0037-the-engine-for-windows-games.md`, updates and add-ons in
//! `docs/adr/0055-updates-and-add-ons-of-imported-games.md`, the system software of a console in
//! `docs/adr/0084-the-system-software-of-the-players-console.md`.
//!
//! The API is blocking.

pub mod catalog;
pub mod chd;
pub mod cover;
mod cue;
mod disc;
pub mod discs;
pub mod files;
pub mod format;
mod gdi;
pub mod installers;
pub mod interrupt;
mod n3ds;
pub mod package;
pub mod pe;
pub mod region;
pub mod scan;
pub mod system_software;
pub mod title;
pub mod titles;
pub mod windows;

pub use chd::{DISC_READER, read_disc};
