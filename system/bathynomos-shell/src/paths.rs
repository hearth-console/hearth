//! Where the shell finds engines, the player's data, the catalog and the
//! pictures of profiles and of themes, and keeps settings.

use std::path::{Path, PathBuf};

/// Catalog files installed by the image (ADR 0018).
pub const CATALOG_DIR: &str = "/usr/share/bathynomos/catalog";
/// Pictures of profiles installed by the image (`bathynomos_design::avatars`).
pub const AVATARS_DIR: &str = "/usr/share/bathynomos/avatars";
/// Pictures of themes installed by the image (`bathynomos_design::themes`).
pub const THEMES_DIR: &str = "/usr/share/bathynomos/themes";

/// Sheets of the controls of machines (`protocols/controller-sheet.md`).
pub const CONTROLLERS_DIR: &str = "/usr/share/bathynomos/controllers";

/// The list of BathynomOS's own apps installed by the image, with its keys (ADR 0052).
pub const BATHYNOMOS_APPS_DIR: &str = "/usr/share/bathynomos/apps";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The player's data, which `bathynomos-library` lays out, and which game
    /// units see only their own part of.
    pub data: PathBuf,
    /// Engine manifests (`protocols/engine-manifest.md`).
    pub engines: PathBuf,
    /// Catalog files that name games by their hash.
    pub catalog: PathBuf,
    /// The program that reads discs for the library.
    pub disc_reader: PathBuf,
    /// The list of BathynomOS's own apps that the image has.
    pub bathynomos_apps: PathBuf,
    /// The files of the pictures that profiles have.
    pub avatars: PathBuf,
    /// The pictures of games that the player took.
    pub album: PathBuf,
    /// The pictures of achievements that the console fetched, which it can fetch again.
    pub achievements: PathBuf,
    /// The files of the pictures of the themes.
    pub themes: PathBuf,
    /// The console-wide settings the player changed.
    pub settings: PathBuf,
    /// The update of the system applied last.
    pub update: PathBuf,
    /// The record of the first boot.
    pub first_boot: PathBuf,
}

impl Paths {
    /// Paths of an installed system: engines, catalog, reader of discs,
    /// BathynomOS's own apps and pictures from the image, player data under `data`, normally
    /// `/var/lib/bathynomos`.
    pub fn new(
        engines: PathBuf,
        catalog: PathBuf,
        disc_reader: PathBuf,
        bathynomos_apps: PathBuf,
        avatars: PathBuf,
        themes: PathBuf,
        data: &Path,
    ) -> Self {
        Self {
            data: data.to_owned(),
            engines,
            catalog,
            disc_reader,
            bathynomos_apps,
            avatars,
            album: data.join("album"),
            achievements: data.join("achievements"),
            themes,
            settings: data.join("settings.toml"),
            update: data.join("update.toml"),
            first_boot: data.join("first-boot.toml"),
        }
    }
}
