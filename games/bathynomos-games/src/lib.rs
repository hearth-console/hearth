//! Game lifecycle for BathynomOS's shell.
//!
//! Engines are described by manifests; each game runs in a transient user unit started
//! through the systemd D-Bus API, sandboxed and reached through `org.bathynomos.Game1`, as
//! `protocols/engine-manifest.md` specifies. The unit is the only record of a running game,
//! so a restarted shell recovers it with [`Games::recover`].
//!
//! The API is async and executor-agnostic.

mod bounded;
mod buttons;
mod control;
mod fetch;
mod games;
mod installation;
mod manifest;
mod player_engine;
mod requirements;
mod retroachievements;
mod security_context;
mod systemd;
mod unit;
mod unit_file;
mod words;

pub use bathynomos_id::{
    DISC_LIMIT, DeclaredSystem, GameId, InstallerKind, InvalidGameId, InvalidProfileId, ProfileId,
    SystemId, TITLE_LIMIT, UnknownSystem, is_bidi_format, is_storable,
};
pub use buttons::{
    BackButton, BackButtons, ButtonLayout, ButtonMarks, ButtonPlaces, ButtonsError, ConsoleButtons,
    ControllerHints, GameButton, PadButton, Position, SeenButtons,
};
pub use control::{AchievementProgress, DiscDrive, SaveError, Speed, Unlocked};
pub use fetch::Fetch;
pub use games::{
    App, Closing, Error, Game, GameEvent, GameSettings, GameState, Games, Launch, PausedSave,
    Recovered, Result,
};
pub use installation::{Installation, OpenInstaller, Packed, Preparation, Unpacking};
pub use manifest::{
    ENGINES_DIR, Engine, Engines, ManifestError, Picture, PictureSettings, ProgramSettings,
    RefusedManifest, SaveMedium, Surround, SystemSaves, is_engine_id,
};
pub use player_engine::{
    DeclaredConsole, ENGINE_ID_LIMIT, ENGINE_MANIFEST, PlayerEngine, PlayerEngineDirs,
    PlayerEngineError, PlayerEngines,
};
pub use security_context::SecurityContextError;
pub use unit::{DRIVES_DIR, Exit, Termination, UnitName};
pub use words::{Words, WordsError, in_language};

/// Bytes that what the console keeps always leaves free on its storage, so that games can
/// still save ([feedback.md](../../../docs/design/feedback.md#storage)).
pub const STORAGE_RESERVE: u64 = 512_000_000;
