//! BathynomOS's game library: the games on the console, their titles and covers, import from
//! USB drives, and the player profiles with their play history, achievements and saves.
//!
//! A game is identified by its game id, the SHA-256 of its data
//! (`protocols/engine-manifest.md`). Games come from a mounted drive as raw game files,
//! game files inside ZIP archives, or `.bathynomos` packages; titles come from a package, from
//! the catalog files of the image, or from the file name. Decisions are recorded in
//! `docs/adr/0018-game-library.md`, covers in `docs/adr/0021-game-visuals.md`,
//! games of several files in `docs/adr/0031-games-of-several-files.md`,
//! recipes in `docs/adr/0041-recipes.md`,
//! engines of the player in `docs/adr/0020-offline-first-and-player-engines.md`,
//! profiles in `docs/adr/0029-player-profiles.md`, transfers in
//! `docs/adr/0051-one-place-to-add-games-and-apps.md`, achievements in
//! `docs/adr/0090-achievements.md`, the system software of a console in
//! `docs/adr/0084-the-system-software-of-the-players-console.md`.
//!
//! The API is blocking: the shell calls it from worker threads.

mod achievements;
mod activity;
mod additions;
mod bathynomos_apps;
mod caches;
mod catalogues;
mod database;
mod downloads;
mod fetch;
mod home;
mod import;
mod installers;
mod kept;
mod library;
mod limits;
mod matching;
mod moves;
mod overlay;
mod parts;
mod places;
mod player_engines;
mod preparation;
mod profiles;
mod programs;
mod recipe;
mod saves;
mod scan;
mod store_notes;
mod system_software;
mod transfers;
mod tree;
mod unpack;
mod updates;
mod whole;

use bathynomos_game_files::{
    catalog, chd, cover, discs, files, format, interrupt, package, region, title, titles, windows,
};

pub use achievements::{
    Achievement, AchievementAccount, AchievementCount, AchievementProgress, AchievementState,
};
pub use additions::{Addition, Additions, PreviousVersion, Unchanged, takes_additions};
pub use bathynomos_apps::{BathynomosApps, ListError, LookError, Standing};
pub use bathynomos_game_files::{DISC_READER, read_disc};
pub use catalogues::{
    Answer, Catalogue, CatalogueAddress, CatalogueError, Catalogues, SOURCE_EXTENSION,
};
pub use fetch::{FetchFailed, Fetcher};
pub use format::{
    ENGINE_EXTENSION, GameTypes, PACKAGE_EXTENSION, RECIPE_EXTENSION, known_extensions,
};
pub use home::{
    CanRun, EarlierSave, ElsewhereGame, ElsewherePlay, ElsewhereVersion, FriendConsole, HomeDevice,
    HomePlayer, HomeStore, MAX_CARRIED, MAX_CARRIED_SAVE, PlayerAnswer, PlayerQuestion,
    ProfileAnswer, RemovedDevice, SaveVersion, Session, WaitingSaves, shown_game,
};
pub use import::{ImportEnd, ImportEvent, ImportReport, STORAGE_RESERVE};
pub use installers::{InstallerFailed, InstallerRun, InstallerRunner};
pub use interrupt::{Interrupt, Interruption};
pub use library::{Error, Game, GameFiles, InstalledProgram, Library, Play, Result};
pub use moves::{MoveEnd, MoveSize};
pub use parts::Parts;
pub use places::{GamesDrive, GamesDriveId, InvalidDriveId, Place};
pub use player_engines::{
    DriveEntry, DriveFolder, EngineFiles, FoundEngine, FoundEngineRecipe, NotCopied, game_types,
    list_folder,
};
pub use preparation::{PreparationFailed, Preparer};
pub use profiles::{MAX_PROFILE_NAME, MAX_PROFILES, Profile, ProfileName};
pub use programs::{
    FoundRecipe, FromGame, InstallProgress, InstallSizes, KnownProgram, NotInstalled, Offer,
    Prospect, RecipeOrigin, UnknownOrigin,
};
pub use recipe::{AnyRecipe, RecipeFileError, read_recipe};
pub use saves::{Cause, NewSave, Replacement, Save, SaveState, Usage};
pub use scan::{Candidate, DriveContents, FileName, NotImported, Reason};
pub use system_software::{InstalledSoftware, SystemSoftware};
pub use titles::Kind as TitleKind;
pub use transfers::{
    Carrier, Hold, Need, Transfer, TransferFailure, TransferId, TransferProgress, TransferRequest,
};
pub use unpack::{UnpackFailed, Unpacker};
pub use updates::arrange;
