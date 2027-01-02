//! Starting, pausing, stopping and recovering game units.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_io::Timer;
use async_lock::OnceCell;
use bathynomos_achievements::watch::Session;
use bathynomos_id::DISC_LIMIT;
use futures_util::future::{self, Either};
use futures_util::stream::{self, BoxStream, SelectAll};
use futures_util::{FutureExt, Stream, StreamExt};
use zbus::proxy::CacheProperties;
use zbus::{Connection, OwnedObjectPath, Variant};

use crate::control::{AchievementProgress, DiscDrive, Game1Proxy, SaveError, Speed, Unlocked};
use crate::manifest::{Control, Placeholders};
use crate::security_context::{ProgramKind, SecurityContext, SecurityContextError};
use crate::systemd::{ManagerProxy, ServiceProxy, UnitProxy};
use crate::unit::{
    ACHIEVEMENTS, ENV_ACHIEVEMENTS, ENV_CONTROL, ENV_ENGINE, ENV_GAME, ENV_PROFILE,
    INSTALLATION_PATTERN, NO_CONTROL, PATTERN, RuntimePaths, UnitName, UnitPlan, is_apart,
};
use crate::unit_file::UnitFile;
use crate::{
    ControllerHints, Engine, Exit, GameId, PictureSettings, ProfileId, ProgramSettings, SystemId,
    Termination,
};

/// The time an engine has to write its save on a storage that is slow to take it.
const SAVE_GRACE: Duration = Duration::from_secs(60);

/// How long a stopping unit has to end, whether it was told to or says so itself: the 5 s of
/// the unit, then the time that an honest engine asks for to write its save.
const STOP_GRACE: Duration = SAVE_GRACE.saturating_add(Duration::from_secs(5));

/// Time a cooperative engine has to answer the shell.
const COOPERATION_BUDGET: Duration = Duration::from_secs(2);

/// `SIGKILL`, as `KillUnit` takes it.
const KILL_SIGNAL: i32 = 9;

/// D-Bus error systemd returns for a unit that is not loaded.
const NO_SUCH_UNIT: &str = "org.freedesktop.systemd1.NoSuchUnit";

/// D-Bus error systemd returns to `Unref` from a client that holds no reference.
const NOT_REFERENCED: &str = "org.freedesktop.systemd1.NotReferenced";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("XDG_RUNTIME_DIR is not set to an absolute UTF-8 path")]
    NoRuntimeDir,
    #[error(
        "neither XDG_CACHE_HOME nor HOME is set to an absolute UTF-8 path, so there is no cache root"
    )]
    NoCacheRoot,
    #[error(
        "the cache root {0} is not a normalized absolute UTF-8 path apart from the runtime directory, /run, /dev, /proc and /sys"
    )]
    InvalidCacheRoot(PathBuf),
    #[error("D-Bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("the service manager closed the connection")]
    ManagerGone,
    #[error("game unit {0} is still loaded")]
    Busy(UnitName),
    #[error("engine {engine} does not run system {system}")]
    UnsupportedSystem { engine: String, system: SystemId },
    #[error("engine {engine} needs the system software of {system}")]
    NoSystemSoftware { engine: String, system: SystemId },
    #[error("{0} is not an absolute UTF-8 path")]
    InvalidPath(PathBuf),
    #[error(transparent)]
    SecurityContext(#[from] SecurityContextError),
    #[error("I/O: {0}")]
    Io(#[from] io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("engine {0} installs no games")]
    InstallsNothing(String),
    #[error("the installer failed")]
    InstallerFailed,
    #[error("the installer waits for an answer")]
    InstallerAsks,
    #[error("engine {0} prepares no files")]
    PreparesNothing(String),
    /// With the end of what the program said.
    #[error("the program refused the player's files")]
    PreparationRefused(String),
    #[error("the installation failed: {0:?}")]
    InstallationFailed(Exit),
    #[error("the program that deals with a service of achievements failed: {0:?}")]
    ServiceFailed(Termination),
    #[error("the server cannot be reached, or stopped answering")]
    Unreachable,
    #[error("the server does not give the file, or gives a longer one")]
    NotGiven,
    #[error("the game ended before it was ready: {0:?}")]
    StartFailed(Exit),
    /// Its engine may still write the save.
    #[error("the game is ending")]
    Ending,
    #[error("the game ended: {0:?}")]
    Ended(Exit),
    #[error("game unit {0} lacks {ENV_GAME}, {ENV_PROFILE} or {ENV_ENGINE}")]
    ForeignUnit(UnitName),
    #[error("the engine of {0} did not accept a control connection within {COOPERATION_BUDGET:?}")]
    ControlTimeout(UnitName),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What to start.
#[derive(Clone, Copy, Debug)]
pub struct Launch<'a> {
    pub engine: &'a Engine,
    pub system: SystemId,
    pub game: GameId,
    /// The profile that plays, which the unit belongs to.
    pub profile: ProfileId,
    /// Absolute path of the content file.
    pub content: &'a Path,
    /// Absolute directory of the files of a game of several, `content` among them. The game
    /// sees all of it, and nothing of the console beside `content` when there is none.
    pub content_dir: Option<&'a Path>,
    /// Whether an installer wrote that directory.
    pub installed: bool,
    /// Absolute directory for the profile's saves of the game, which must exist.
    pub save_dir: &'a Path,
    /// Absolute path of the system software of the console, if the player brought it. The game
    /// sees it when the engine needs it.
    pub system_software: Option<&'a Path>,
    /// The shell's picture settings, which the engine starts with.
    pub picture: PictureSettings,
    /// Whether the game may make controllers vibrate.
    pub vibration: bool,
    /// The raw power of the GPU in billions of operations a second, if known.
    pub gpu_power: Option<u32>,
    /// What the GPU and its driver call themselves, if it is known.
    pub gpu: Option<&'a str>,
    /// Whether a driver offers Vulkan 1.1, if it is known.
    pub vulkan: Option<bool>,
    /// What a native program can be told besides.
    pub program: &'a ProgramSettings,
    /// The file of the achievements to watch (`protocols/achievements.md`), if there are any,
    /// and whose they are. An engine that watches none does without.
    pub achievements: Option<(&'a str, &'a Session)>,
    /// Whether a program of a recipe has the console's network. An engine of the player says so
    /// itself.
    pub network: bool,
    /// What it can do as an app; none for a game.
    pub app: Option<App>,
}

/// What an app can do that no game does.
#[derive(Clone, Copy, Debug)]
pub struct App {
    /// Whether it reads the USB drives that are mounted, in [`DRIVES_DIR`](crate::DRIVES_DIR).
    pub drives: bool,
    /// Whether the player has their history kept, which an app may keep among its saves.
    pub keeps_history: bool,
}

/// A game unit found by [`Games::recover`].
#[derive(Debug)]
pub enum Recovered {
    /// The game runs.
    Running(Game),
    /// The game was paused: frozen, or paused by its engine in a unit left thawed. It has
    /// been paused again, and frozen.
    Paused(Game, PausedSave),
    /// The unit ended while no shell watched it.
    Exited {
        game: GameId,
        profile: ProfileId,
        engine: String,
        exit: Exit,
    },
}

/// The user's service manager, through which games start. Clones share one connection;
/// `start` and `recover` run one at a time.
#[derive(Clone, Debug)]
pub struct Games(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    manager: ManagerProxy<'static>,
    paths: RuntimePaths,
    exclusive: async_lock::Mutex<()>,
}

impl Games {
    /// Connects to the user's service manager on the session bus. `player_data` is the
    /// directory of the player's data (`/var/lib/bathynomos` on the console): every game unit sees
    /// it empty but for its own content and save directory, bound back in. It must be a
    /// normalized absolute UTF-8 path other than `/`, apart from the runtime directory,
    /// `/run`, `/dev`, `/proc` and `/sys`; otherwise [`Error::InvalidPath`]. The cache root
    /// (`$XDG_CACHE_HOME`, else `$HOME/.cache`) must be apart in the same way, otherwise
    /// [`Error::InvalidCacheRoot`], and [`Error::NoCacheRoot`] if it cannot be resolved. The
    /// shell resolves it from its own `XDG_CACHE_HOME` and `HOME`, which are the user
    /// manager's because the shell runs under it; where they differ, the manager creates
    /// `CacheDirectory=` elsewhere than the unit binds, and a game unit fails to start.
    pub async fn connect(player_data: &Path) -> Result<Self> {
        let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
            .and_then(|dir| dir.into_string().ok())
            .filter(|dir| Path::new(dir).is_absolute())
            .ok_or(Error::NoRuntimeDir)?;
        let runtime_dir = runtime_dir.trim_end_matches('/').to_owned();
        let cache_root = cache_root().ok_or(Error::NoCacheRoot)?;
        if !is_apart(&cache_root, &runtime_dir) {
            return Err(Error::InvalidCacheRoot(cache_root.into()));
        }
        let player_data = absolute_utf8(player_data)?.trim_end_matches('/').to_owned();
        if !is_apart(&player_data, &runtime_dir) {
            return Err(Error::InvalidPath(player_data.into()));
        }
        let bus = Connection::session().await?;
        let manager = ManagerProxy::new(&bus).await?;
        manager.subscribe().await?;
        Ok(Self(Arc::new(Shared {
            manager,
            paths: RuntimePaths::new(runtime_dir, cache_root, player_data),
            exclusive: async_lock::Mutex::new(()),
        })))
    }

    /// Directory where the games of `engine` keep their cache, for its removal.
    pub fn engine_cache_dir(&self, engine: &str) -> PathBuf {
        self.0.paths.engine_cache_dir(engine).into()
    }

    /// Starts a game. Returns once the engine is ready and its control socket connected.
    /// Refused while another game unit is loaded. A unit whose start fails is stopped
    /// before this returns, and so is one whose start is `cancelled` before it is ready,
    /// which fails with [`Error::Cancelled`]; if the future is dropped, the unit is stopped in the
    /// background, and `start` answers `Busy` until it has ended.
    pub async fn start(
        &self,
        launch: Launch<'_>,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Game> {
        let Launch {
            engine,
            system,
            game,
            profile,
            content,
            content_dir,
            installed,
            save_dir,
            system_software,
            picture,
            vibration,
            gpu,
            gpu_power,
            vulkan,
            program,
            achievements,
            network,
            app,
        } = launch;
        if !engine.systems().contains(&system) {
            return Err(Error::UnsupportedSystem {
                engine: engine.id().to_owned(),
                system,
            });
        }
        let files = content_dir.unwrap_or(content);
        if !content.starts_with(files) {
            return Err(Error::InvalidPath(content.to_owned()));
        }
        let files = absolute_utf8(files)?;
        let content = absolute_utf8(content)?;
        let save_dir = absolute_utf8(save_dir)?;
        let system_software = if engine.needs_system_software(system) {
            let software = system_software.ok_or_else(|| Error::NoSystemSoftware {
                engine: engine.id().to_owned(),
                system,
            })?;
            Some(absolute_utf8(software)?)
        } else {
            None
        };

        let _exclusive = self.0.exclusive.lock().await;
        if let Some((loaded, _)) = self.loaded_units().await?.into_iter().next() {
            return Err(Error::Busy(loaded));
        }

        let unit = UnitName::generate();
        let paths = &self.0.paths;
        if let Some(player) = engine.player() {
            fs::create_dir_all(player.data_dir())?;
        }
        let kind = match app {
            Some(_) => ProgramKind::App,
            None => ProgramKind::Game,
        };
        let security_context = self.security_context(kind, engine, &unit).await?;
        let achievements_file = paths.achievements_file(&unit);
        let achievements = achievements
            .filter(|_| engine.watches_achievements())
            .and_then(|(text, session)| {
                UnitFile::write(achievements_file.clone().into(), text)
                    .inspect_err(|error| {
                        tracing::error!(%unit, "the game starts without achievements: {error}");
                    })
                    .map(|file| (file, session))
                    .ok()
            });
        let (achievements, session) = achievements.unzip();
        let files_of_unit = UnitFiles {
            _security_context: security_context,
            _achievements: achievements,
        };
        let properties = UnitPlan {
            unit: &unit,
            system,
            program: engine.program(),
            command: engine.command(&Placeholders {
                system,
                content,
                files,
                installed,
                save_dir,
                system_software,
                picture,
                vibration,
                gpu,
                gpu_power,
                vulkan,
                program,
                achievements: session.map(|_| ACHIEVEMENTS),
            }),
            game,
            profile,
            engine: engine.id(),
            control: engine.control(),
            player: engine.player(),
            files,
            system_software,
            save_dir,
            achievements: session.map(|session| (achievements_file.as_str(), session)),
            drives: app.is_some_and(|app| app.drives),
            history_off: app.is_some_and(|app| !app.keeps_history),
            network,
            paths,
        }
        .properties();

        let mut abandoned = AbandonedUnit::new(self, &unit);
        let start = async {
            let handle = self
                .start_unit(&unit, &properties, Some(files_of_unit))
                .await?;
            match handle.settle().await? {
                Settled::Active => {
                    let identity = Identity {
                        game,
                        profile,
                        engine: engine.id().to_owned(),
                        control: engine.control(),
                        achievements: session.cloned(),
                    };
                    Game::attach(handle, identity, paths).await
                }
                Settled::Exited(exit) => Err(Error::StartFailed(exit)),
            }
        };
        let started = match future::select(pin!(start), pin!(cancelled)).await {
            Either::Left((started, _)) => started,
            Either::Right(_) => Err(Error::Cancelled),
        };
        match &started {
            Ok(_) => tracing::info!(%unit, %game, %profile, engine = engine.id(), "game started"),
            Err(Error::StartFailed(_)) => {}
            Err(Error::Cancelled) => {
                tracing::info!(%unit, "game start cancelled, stopping its unit");
                self.end_unit(&unit).await;
            }
            Err(error) => {
                tracing::error!(%unit, "game start failed, stopping its unit: {error}");
                self.end_unit(&unit).await;
            }
        }
        abandoned.unit = None;
        started
    }

    /// Creates the security context through which `unit` reaches the compositor.
    pub(crate) async fn security_context(
        &self,
        kind: ProgramKind,
        engine: &Engine,
        unit: &UnitName,
    ) -> Result<SecurityContext> {
        let paths = &self.0.paths;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(paths.wayland_dir())?;
        let socket = paths.wayland_socket(unit);
        let app_id = engine.id().to_owned();
        let instance_id = unit.as_str().to_owned();
        let context = blocking::unblock(move || {
            SecurityContext::create(Path::new(&socket), kind, &app_id, &instance_id)
        });
        Ok(context.await?)
    }

    /// Starts `unit` and waits until its start job is done, whether or not it succeeded.
    pub(crate) async fn start_unit(
        &self,
        unit: &UnitName,
        properties: &[(&str, Variant<'_>)],
        files: Option<UnitFiles>,
    ) -> Result<UnitHandle> {
        let manager = &self.0.manager;
        let mut jobs = manager.receive_job_removed().await?;
        let job = manager
            .start_transient_unit(unit.as_str(), "fail", properties, &[])
            .await?;
        loop {
            let signal = jobs.next().await.ok_or(Error::ManagerGone)?;
            if signal.args()?.job == job {
                break;
            }
        }
        let path = manager.load_unit(unit.as_str()).await?;
        UnitHandle::open(manager, unit.clone(), path, files).await
    }

    /// Gives the units started from now on the locale `locale`: the service manager read the
    /// one of the system when it started.
    pub async fn set_locale(&self, locale: &str) -> Result<()> {
        let assignment = format!("LANG={locale}");
        self.0.manager.set_environment(&[&assignment]).await?;
        Ok(())
    }

    /// Finds the game units left by a previous shell, then ends the installations it left, so
    /// that they write no more. Units that are starting or stopping are waited for; ended
    /// units are read, then released. A frozen game is thawed for as long as it takes to
    /// connect to it and ask it to pause, then frozen again. A running game whose engine
    /// reports itself paused, or does not answer, is paused again and frozen. Each step has
    /// the 2 s cooperation budget, so one unit can take about 6 s, or up to [`STOP_GRACE`]
    /// if it is starting or stopping, and is killed after it. A unit that cannot be recovered
    /// is stopped.
    pub async fn recover(&self) -> Result<Vec<Recovered>> {
        let _exclusive = self.0.exclusive.lock().await;
        let recovered = self.recover_games().await;
        if let Err(error) = self.end_installations().await {
            tracing::error!("cannot end the installations of a previous shell: {error}");
        }
        recovered
    }

    async fn recover_games(&self) -> Result<Vec<Recovered>> {
        let paths = &self.0.paths;
        let mut recovered = Vec::new();
        let mut live = HashSet::new();
        for (unit, path) in self.loaded_units().await? {
            live.insert(unit.clone());
            match self.recover_one(unit.clone(), path).await {
                Ok(Some(game)) => recovered.push(game),
                Ok(None) => {}
                Err(error) => {
                    tracing::error!(%unit, "cannot recover a game unit, stopping it: {error}");
                    if let Err(error) = self.stop_and_release(&unit).await {
                        tracing::error!(%unit, "cannot stop the unit: {error}");
                    }
                }
            }
        }
        if let Err(error) = remove_stale_files(Path::new(&paths.wayland_dir()), &live) {
            tracing::warn!("cannot remove the files of ended games: {error}");
        }
        Ok(recovered)
    }

    async fn end_installations(&self) -> Result<()> {
        let units = self.units(INSTALLATION_PATTERN).await?;
        for (name, _) in units {
            let Some(unit) = UnitName::parse_installation(&name) else {
                continue;
            };
            tracing::info!(%unit, "ending the installation of a previous shell");
            self.end_unit(&unit).await;
        }
        Ok(())
    }

    /// Recovers one listed unit; `None` if it was collected after it was listed.
    async fn recover_one(
        &self,
        unit: UnitName,
        path: OwnedObjectPath,
    ) -> Result<Option<Recovered>> {
        let manager = &self.0.manager;
        let paths = &self.0.paths;
        let files = UnitFiles::adopt(paths, &unit);
        let handle = UnitHandle::open(manager, unit, path, Some(files)).await?;
        handle.unit.add_ref().await?;
        if handle.unit.load_state().await? == "not-found" {
            handle.release().await?;
            return Ok(None);
        }
        let identity = handle.identity().await?;
        Ok(Some(match handle.settle_unattended().await? {
            Settled::Exited(exit) => identity.exited(exit),
            Settled::Active => {
                let frozen = handle.frozen().await?;
                if identity.control == Control::None {
                    let game = Game::attach(handle, identity, paths).await?;
                    return Ok(Some(if frozen {
                        Recovered::Paused(game, PausedSave::Unanswered)
                    } else {
                        Recovered::Running(game)
                    }));
                }
                // A frozen engine cannot accept the control connection.
                if frozen {
                    manager.thaw_unit(handle.name.as_str()).await?;
                }
                let game = Game::attach(handle, identity, paths).await?;
                // A shell that ended between `Pause` and the freeze left the engine paused
                // in a thawed unit: that game is paused too, as is one whose engine does
                // not say, which `pause` then freezes whatever the engine does.
                let paused = frozen || game.engine_paused().await != Some(false);
                if !paused {
                    return Ok(Some(Recovered::Running(game)));
                }
                match game.pause(future::pending()).await {
                    Ok(save) => Recovered::Paused(game, save),
                    Err(Error::Ended(exit)) => game.0.identity.clone().exited(exit),
                    Err(error) => return Err(error),
                }
            }
        }))
    }

    /// Game units that are not inactive, with their object paths.
    async fn loaded_units(&self) -> Result<Vec<(UnitName, OwnedObjectPath)>> {
        Ok(self
            .units(PATTERN)
            .await?
            .into_iter()
            .filter_map(|(name, path)| Some((UnitName::parse(&name)?, path)))
            .collect())
    }

    /// The names and object paths of the units of `pattern` that are not inactive.
    async fn units(&self, pattern: &str) -> Result<Vec<(String, OwnedObjectPath)>> {
        Ok(self
            .0
            .manager
            .list_units_by_patterns(&[], &[pattern])
            .await?
            .into_iter()
            .filter(|unit| unit.3 != "inactive")
            .map(|unit| (unit.0, unit.6))
            .collect())
    }

    /// The directory that holds one directory for the cache of each engine.
    pub fn engines_cache(&self) -> PathBuf {
        self.0.paths.engines_cache_dir().into()
    }

    pub(crate) fn paths(&self) -> &RuntimePaths {
        &self.0.paths
    }

    /// Stops a unit that is of no use, or has it killed if it cannot be.
    pub(crate) async fn end_unit(&self, unit: &UnitName) {
        let Err(error) = self.stop_and_release(unit).await else {
            return;
        };
        tracing::error!(%unit, "cannot stop the unit, killing it: {error}");
        let ended = async {
            let killed = self.0.manager.kill_unit(unit.as_str(), "all", KILL_SIGNAL);
            ignore_unloaded(killed.await)?;
            self.stop_and_release(unit).await
        };
        if let Err(error) = ended.await {
            tracing::error!(%unit, "cannot end the unit: {error}");
        }
    }

    /// Stops a unit no [`Game`] owns, waits until it has ended and releases it.
    async fn stop_and_release(&self, unit: &UnitName) -> Result<()> {
        let manager = &self.0.manager;
        let path = manager.load_unit(unit.as_str()).await?;
        let handle = UnitHandle::open(manager, unit.clone(), path, None).await?;
        handle.stop().await?;
        Ok(())
    }
}

/// Stops the unit of a `start` or an `install` whose future was dropped before it returned.
/// The library has no executor of its own, so the stop runs on a blocking thread.
pub(crate) struct AbandonedUnit {
    games: Games,
    /// Cleared once the unit is another's to end, or has ended.
    pub(crate) unit: Option<UnitName>,
}

impl AbandonedUnit {
    pub(crate) fn new(games: &Games, unit: &UnitName) -> Self {
        Self {
            games: games.clone(),
            unit: Some(unit.clone()),
        }
    }
}

impl Drop for AbandonedUnit {
    fn drop(&mut self) {
        if let Some(unit) = self.unit.take() {
            tracing::warn!(%unit, "abandoned, stopping the unit");
            let games = self.games.clone();
            blocking::unblock(move || {
                if let Err(error) = zbus::block_on(games.stop_and_release(&unit)) {
                    tracing::error!(%unit, "cannot stop an abandoned unit: {error}");
                }
            })
            .detach();
        }
    }
}

/// The cache root of the user manager, where it creates `CacheDirectory=`: `$XDG_CACHE_HOME`,
/// else `$HOME/.cache`. Absolute UTF-8, without a trailing slash.
fn cache_root() -> Option<String> {
    let absolute_var = |name: &str| {
        env::var_os(name)
            .and_then(|dir| dir.into_string().ok())
            .filter(|dir| Path::new(dir).is_absolute())
    };
    let root = absolute_var("XDG_CACHE_HOME").or_else(|| {
        absolute_var("HOME").map(|home| format!("{}/.cache", home.trim_end_matches('/')))
    })?;
    Some(root.trim_end_matches('/').to_owned())
}

/// Accepts normalized absolute UTF-8 paths: systemd refuses bind mounts of others.
pub(crate) fn absolute_utf8(path: &Path) -> Result<&str> {
    path.to_str()
        .filter(|text| {
            text.starts_with('/')
                && !text.contains("//")
                && !text
                    .split('/')
                    .any(|component| component == "." || component == "..")
        })
        .ok_or_else(|| Error::InvalidPath(path.to_owned()))
}

/// What the shell keeps beside a unit until it has ended.
#[derive(Debug)]
pub(crate) struct UnitFiles {
    pub _security_context: SecurityContext,
    pub _achievements: Option<UnitFile>,
}

impl UnitFiles {
    /// Takes over those of a unit that a previous shell started.
    fn adopt(paths: &RuntimePaths, unit: &UnitName) -> Self {
        let socket = UnitFile::adopt(paths.wayland_socket(unit).into());
        let achievements = UnitFile::adopt(paths.achievements_file(unit).into());
        Self {
            _security_context: SecurityContext::adopt(socket),
            _achievements: Some(achievements),
        }
    }
}

/// Removes the files left by games that ended while no shell ran, and by the installations of
/// a previous shell: their security context sockets and achievements.
fn remove_stale_files(dir: &Path, live: &HashSet<UnitName>) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let path = entry?.path();
        let unit = path
            .file_name()
            .and_then(|name| {
                let name = name.to_str()?;
                name.strip_suffix(".wayland")
                    .or_else(|| name.strip_suffix(".achievements"))
            })
            .and_then(|name| UnitName::parse(name).or_else(|| UnitName::parse_installation(name)));
        if unit.is_some_and(|unit| !live.contains(&unit)) {
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }
    Ok(())
}

fn read_unlocked(property: &[(u32, u64)]) -> Vec<Unlocked> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Unlocked::from_property(property, now)
}

/// Where a unit came to rest.
enum Settled {
    Active,
    Exited(Exit),
}

/// What a unit was started with, which its environment records.
#[derive(Clone, Debug)]
struct Identity {
    game: GameId,
    profile: ProfileId,
    engine: String,
    control: Control,
    achievements: Option<Session>,
}

impl Identity {
    fn exited(self, exit: Exit) -> Recovered {
        Recovered::Exited {
            game: self.game,
            profile: self.profile,
            engine: self.engine,
            exit,
        }
    }
}

/// How the program of a unit with this environment is controlled.
fn control_of(environment: &[String]) -> Control {
    let none = format!("{ENV_CONTROL}={NO_CONTROL}");
    if environment.contains(&none) {
        Control::None
    } else {
        Control::Game1
    }
}

/// How a unit ended.
#[derive(Clone, Copy, Debug)]
struct End {
    termination: Termination,
    exit: Exit,
}

/// A loaded game unit, kept loaded by a reference of this client until its exit is read.
#[derive(Debug)]
pub(crate) struct UnitHandle {
    name: UnitName,
    manager: ManagerProxy<'static>,
    /// Cached: its property streams wake the waits below.
    watch: UnitProxy<'static>,
    /// Uncached: decisions read the service manager's current state, not a cache that a
    /// `PropertiesChanged` signal may not have updated yet.
    unit: UnitProxy<'static>,
    service: ServiceProxy<'static>,
    /// Whether this client asked for the end of the unit.
    end_asked: AtomicBool,
    files: Mutex<Option<UnitFiles>>,
    end: OnceCell<End>,
    released: OnceCell<()>,
    /// When the unit was first told to stop, or seen stopping.
    stopping_since: OnceLock<Instant>,
}

impl UnitHandle {
    async fn open(
        manager: &ManagerProxy<'static>,
        name: UnitName,
        path: OwnedObjectPath,
        files: Option<UnitFiles>,
    ) -> Result<Self> {
        let bus = manager.inner().connection();
        let watch = UnitProxy::builder(bus)
            .path(path.clone())
            .cache_properties(CacheProperties::Yes)
            .build()
            .await?;
        let unit = UnitProxy::builder(bus)
            .path(path.clone())
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        let service = ServiceProxy::builder(bus)
            .path(path)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        Ok(Self {
            name,
            manager: manager.clone(),
            watch,
            unit,
            service,
            end_asked: AtomicBool::new(false),
            files: Mutex::new(files),
            end: OnceCell::new(),
            released: OnceCell::new(),
            stopping_since: OnceLock::new(),
        })
    }

    /// What the main process says with `STATUS=`, from now on.
    pub(crate) async fn status_texts(&self) -> Result<impl Stream<Item = String> + use<>> {
        let service = ServiceProxy::builder(self.manager.inner().connection())
            .path(self.service.inner().path().to_owned())
            .cache_properties(CacheProperties::Yes)
            .build()
            .await?;
        Ok(service
            .receive_status_text_changed()
            .await
            .filter_map(async |change| change.get().await.ok()))
    }

    async fn identity(&self) -> Result<Identity> {
        let environment = self.service.environment().await?;
        let value = |key: &str| {
            environment
                .iter()
                .find_map(|entry| entry.strip_prefix(key)?.strip_prefix('='))
        };
        let game = value(ENV_GAME).and_then(|game| game.parse().ok());
        let profile = value(ENV_PROFILE).and_then(|profile| profile.parse().ok());
        let engine = value(ENV_ENGINE);
        match (game, profile, engine) {
            (Some(game), Some(profile), Some(engine)) => Ok(Identity {
                game,
                profile,
                engine: engine.to_owned(),
                control: control_of(&environment),
                achievements: value(ENV_ACHIEVEMENTS)
                    .and_then(|session| serde_json::from_str(session).ok()),
            }),
            _ => Err(Error::ForeignUnit(self.name.clone())),
        }
    }

    /// Waits until the unit's active state satisfies `done`, and returns it.
    async fn wait_active_state(&self, done: impl Fn(&str) -> bool) -> Result<String> {
        let mut changes = self.watch.receive_active_state_changed().await;
        loop {
            let state = self.unit.active_state().await?;
            if done(&state) {
                return Ok(state);
            }
            changes.next().await.ok_or(Error::ManagerGone)?;
        }
    }

    /// Waits until the unit is active, or has ended. One that says it is stopping is held to
    /// [`STOP_GRACE`].
    async fn settle(&self) -> Result<Settled> {
        let state = self
            .wait_active_state(|state| state != "activating")
            .await?;
        match state.as_str() {
            "deactivating" | "inactive" | "failed" => Ok(Settled::Exited(self.ended().await?)),
            _ => Ok(Settled::Active),
        }
    }

    /// [`UnitHandle::settle`] for a unit whose start no player can give up: it is killed if it
    /// is still starting once [`STOP_GRACE`] is over.
    async fn settle_unattended(&self) -> Result<Settled> {
        let started = pin!(self.wait_active_state(|state| state != "activating"));
        if let Either::Right(_) = future::select(started, Timer::after(STOP_GRACE)).await {
            tracing::warn!(unit = %self.name, "still starting, killing it");
            self.kill_overdue().await?;
        }
        self.settle().await
    }

    /// Waits until the unit has begun to end, and returns its state then.
    async fn ending(&self) -> Result<String> {
        let state = self
            .wait_active_state(|state| matches!(state, "deactivating" | "inactive" | "failed"))
            .await?;
        if state == "deactivating" {
            self.stopping_since.get_or_init(Instant::now);
        }
        Ok(state)
    }

    /// Stops the unit, thawed first if frozen, and waits until it has ended.
    async fn stop(&self) -> Result<Exit> {
        if self.frozen().await? {
            ignore_unloaded(self.manager.thaw_unit(self.name.as_str()).await)?;
        }
        self.end_asked.store(true, Ordering::Relaxed);
        ignore_unloaded(self.manager.stop_unit(self.name.as_str(), "replace").await)?;
        self.stopping_since.get_or_init(Instant::now);
        self.ended().await
    }

    /// Has systemd kill every process of the unit, frozen or not.
    pub(crate) async fn kill(&self) -> Result<()> {
        self.end_asked.store(true, Ordering::Relaxed);
        self.kill_processes().await
    }

    /// Waits until the unit has ended.
    pub(crate) async fn ended(&self) -> Result<Exit> {
        self.wait_inactive().await?;
        self.exit().await
    }

    /// Waits until the unit has ended, whose program need not be an engine.
    pub(crate) async fn terminated(&self) -> Result<Termination> {
        self.wait_inactive().await?;
        Ok(self.end().await?.termination)
    }

    /// Waits until the unit has ended. Once it is stopping, whoever asked, it has
    /// [`STOP_GRACE`] to end, and is killed after it.
    async fn wait_inactive(&self) -> Result<()> {
        if self.end.get().is_some() {
            return Ok(());
        }
        if self.stopping_since.get().is_none() && self.ending().await? != "deactivating" {
            return Ok(());
        }
        let since = *self.stopping_since.get_or_init(Instant::now);
        let ended = pin!(self.wait_active_state(is_inactive));
        let grace = Timer::at(since + STOP_GRACE);
        match future::select(ended, grace).await {
            Either::Left((ended, _)) => ended?,
            Either::Right((_, ended)) => {
                tracing::warn!(unit = %self.name, "still there, killing it");
                self.kill_overdue().await?;
                ended.await?
            }
        };
        Ok(())
    }

    /// Kills a unit that took too long. Those who wait for it may all do so: it does not
    /// matter that it has ended meanwhile.
    async fn kill_overdue(&self) -> Result<()> {
        if let Err(error) = self.kill_processes().await
            && !is_inactive(&self.unit.active_state().await?)
        {
            return Err(error);
        }
        Ok(())
    }

    async fn kill_processes(&self) -> Result<()> {
        let killed = self
            .manager
            .kill_unit(self.name.as_str(), "all", KILL_SIGNAL);
        ignore_unloaded(killed.await)?;
        Ok(())
    }

    async fn exit(&self) -> Result<Exit> {
        Ok(self.end().await?.exit)
    }

    /// How the ended unit's main process terminated, read once, then the unit is released.
    async fn end(&self) -> Result<End> {
        let end = *self
            .end
            .get_or_try_init(|| async {
                let code = self.service.exec_main_code().await?;
                let status = self.service.exec_main_status().await?;
                let termination = Termination::of_main_process(code, status);
                let exit = match control_of(&self.service.environment().await?) {
                    Control::Game1 => Exit::from(termination),
                    Control::None => {
                        Exit::of_program(code, status, self.end_asked.load(Ordering::Relaxed))
                    }
                };
                tracing::info!(unit = %self.name, ?termination, ?exit, "game ended");
                Ok::<_, Error>(End { termination, exit })
            })
            .await?;
        self.release().await?;
        Ok(end)
    }

    /// Drops this client's reference on the ended unit, resets it if it failed, and removes
    /// its files. Idempotent.
    async fn release(&self) -> Result<()> {
        self.released
            .get_or_try_init(|| async {
                if self.unit.active_state().await? == "failed" {
                    ignore_unloaded(self.manager.reset_failed_unit(self.name.as_str()).await)?;
                }
                match self.unit.remove_ref().await {
                    Err(zbus::Error::MethodError(name, _, _))
                        if name.as_str() == NOT_REFERENCED => {}
                    result => ignore_unloaded(result)?,
                }
                self.files
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                Ok::<_, Error>(())
            })
            .await
            .copied()
    }

    async fn frozen(&self) -> Result<bool> {
        Ok(is_frozen(&self.unit.freezer_state().await?))
    }

    /// What the engine answers to `call` within the cooperation budget, if it does.
    /// [`Error::Ended`] if the game ended instead.
    async fn obeyed<T>(
        &self,
        method: &str,
        call: impl Future<Output = zbus::Result<T>>,
    ) -> Result<Option<T>> {
        let budget = async_io::Timer::after(COOPERATION_BUDGET);
        self.obeyed_before(budget, method, call).await
    }

    /// As [`Self::obeyed`], until `limit` ends.
    async fn obeyed_before<T>(
        &self,
        limit: impl Future,
        method: &str,
        call: impl Future<Output = zbus::Result<T>>,
    ) -> Result<Option<T>> {
        // A failed call still waits out the budget: an engine that is exiting answers
        // nothing, and its exit status says more than the error.
        let answer = pin!(async {
            match call.await {
                Ok(answer) => Some(answer),
                Err(error) => {
                    tracing::warn!(unit = %self.name, "{method} failed: {error}");
                    async_io::Timer::after(COOPERATION_BUDGET).await;
                    None
                }
            }
        });
        let ended = pin!(self.ended());
        match future::select(future::select(answer, pin!(limit)), ended).await {
            Either::Left((Either::Left((answer, _)), _)) => Ok(answer),
            Either::Left((Either::Right(_), _)) => {
                tracing::warn!(unit = %self.name, "{method} not acknowledged in time");
                Ok(None)
            }
            Either::Right((exit, _)) => Err(Error::Ended(exit?)),
        }
    }

    pub(crate) async fn thaw(&self) -> Result<()> {
        match self.manager.thaw_unit(self.name.as_str()).await {
            Ok(()) => Ok(()),
            Err(error) => Err(self.refused(error).await?),
        }
    }

    pub(crate) async fn freeze(&self) -> Result<()> {
        match self.manager.freeze_unit(self.name.as_str()).await {
            Ok(()) => Ok(()),
            Err(error) => Err(self.refused(error).await?),
        }
    }

    pub(crate) fn name(&self) -> &UnitName {
        &self.name
    }

    /// Why systemd refused to freeze or thaw the unit: its end, when it is ending or has just
    /// ended.
    async fn refused(&self, error: zbus::Error) -> Result<Error> {
        Ok(match self.unit.active_state().await?.as_str() {
            "deactivating" => Error::Ending,
            "inactive" | "failed" => Error::Ended(self.exit().await?),
            _ => error.into(),
        })
    }
}

/// Freezer states that mean the unit's processes do not run, including the
/// `*-by-parent` states of systemd 256 and later.
fn is_frozen(freezer_state: &str) -> bool {
    freezer_state.starts_with("frozen") || freezer_state.starts_with("freezing")
}

/// Whether a unit in this active state has ended.
fn is_inactive(active_state: &str) -> bool {
    matches!(active_state, "inactive" | "failed")
}

/// Treats "the unit is not loaded" as success: the unit already ended.
fn ignore_unloaded(result: zbus::Result<impl Sized>) -> zbus::Result<()> {
    match result {
        Ok(_) => Ok(()),
        Err(zbus::Error::MethodError(name, _, _)) if name.as_str() == NO_SUCH_UNIT => Ok(()),
        Err(error) => Err(error),
    }
}

/// Whether a game's processes run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameState {
    Running,
    /// Paused: the unit's cgroup is frozen.
    Frozen,
}

impl GameState {
    fn of(freezer_state: &str) -> Self {
        if is_frozen(freezer_state) {
            Self::Frozen
        } else {
            Self::Running
        }
    }
}

/// What [`Game::pause`] learned of the game's save.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PausedSave {
    /// The engine made the save durable before the unit froze.
    Written,
    /// The engine paused without making the save durable.
    Unwritten(SaveError),
    /// The engine did not answer `Pause` and report its save in time.
    Unanswered,
    /// The unit was frozen already: it was left as it is, and its engine was not asked.
    AlreadyPaused,
}

/// What became of a game that was asked to close.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Closing {
    Ended(Exit),
    /// Its save could not be written: the game is still open, paused and frozen.
    Unsaved(SaveError),
}

/// A change reported by [`Game::events`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameEvent {
    State(GameState),
    /// Seconds of emulation, pauses excluded; updated on every pause.
    PlayTime(u64),
    /// Why the engine's last save failed, or `None` while saves reach the storage.
    Save(Option<SaveError>),
    /// The unit ended; the stream ends after this event.
    Exited(Exit),
}

/// The settings that an open game takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GameSettings {
    pub picture: PictureSettings,
    /// Whether the game may make controllers vibrate.
    pub vibration: bool,
    pub controller: ControllerHints,
    /// Whether the console does work of its own, during which nothing is measured of the game.
    pub console_busy: bool,
}

/// A game unit and the engine's control connection, if it has one: an engine without it is
/// paused by the freeze alone, and takes nothing that it could be told. Clones share the unit.
#[derive(Clone, Debug)]
pub struct Game(Arc<GameInner>);

#[derive(Debug)]
struct GameInner {
    unit: UnitHandle,
    identity: Identity,
    link: Option<Link>,
    /// Pause, resume, configure, change of disc, close and stop each read the freezer state,
    /// then act on it.
    operation: async_lock::Mutex<()>,
}

/// The control connection of an engine.
#[derive(Debug)]
struct Link {
    /// Cached from the moment it connects: its property streams feed [`Game::events`],
    /// [`Game::save_errors`], [`Game::speed`], [`Game::disc_drive`], [`Game::unlocked`] and
    /// [`Game::progress`], also while the engine is frozen and cannot be asked.
    watch: Game1Proxy<'static>,
    /// Uncached: `SaveError` is read as the engine holds it when `Pause` returns, which a
    /// cache, updated from signals on another task, does not guarantee.
    control: Game1Proxy<'static>,
}

impl Link {
    /// Connects to the engine that listens on `socket`.
    async fn connect(socket: String) -> Result<Self> {
        let stream = blocking::unblock(move || UnixStream::connect(socket)).await?;
        let connection = zbus::connection::Builder::unix_stream(stream)
            .p2p()
            .build()
            .await?;
        let watch = Game1Proxy::builder(&connection)
            .cache_properties(CacheProperties::Yes)
            .build()
            .await?;
        let control = Game1Proxy::builder(&connection)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        Ok(Self { watch, control })
    }
}

impl Game {
    /// Connects to the engine of a running unit, within the cooperation budget. The unit is
    /// thawed, unless nothing can be asked of its engine.
    async fn attach(unit: UnitHandle, identity: Identity, paths: &RuntimePaths) -> Result<Self> {
        let link = match identity.control {
            Control::None => None,
            Control::Game1 => {
                let connect = Link::connect(paths.control_socket(&unit.name));
                let budget = async_io::Timer::after(COOPERATION_BUDGET);
                match future::select(pin!(connect), budget).await {
                    Either::Left((link, _)) => Some(link?),
                    Either::Right(_) => return Err(Error::ControlTimeout(unit.name.clone())),
                }
            }
        };
        Ok(Self(Arc::new(GameInner {
            unit,
            identity,
            link,
            operation: async_lock::Mutex::new(()),
        })))
    }

    /// The unit's name, also the instance id of the game's Wayland security context.
    pub fn unit(&self) -> &UnitName {
        &self.0.unit.name
    }

    pub fn id(&self) -> GameId {
        self.0.identity.game
    }

    /// The profile that started the game.
    pub fn profile(&self) -> ProfileId {
        self.0.identity.profile
    }

    pub fn engine(&self) -> &str {
        &self.0.identity.engine
    }

    /// Whose achievements the game was started with, if it watches any.
    pub fn achievements(&self) -> Option<&Session> {
        self.0.identity.achievements.as_ref()
    }

    /// Whether the engine reports itself paused, read within the cooperation budget; `None`
    /// if it did not answer.
    async fn engine_paused(&self) -> Option<bool> {
        let link = self.0.link.as_ref()?;
        let budget = async_io::Timer::after(COOPERATION_BUDGET);
        match future::select(pin!(link.control.state()), budget).await {
            Either::Left((Ok(state), _)) => Some(state == "paused"),
            Either::Left((Err(error), _)) => {
                tracing::warn!(unit = %self.0.unit.name, "State failed: {error}");
                None
            }
            Either::Right(_) => {
                tracing::warn!(unit = %self.0.unit.name, "State not read within {COOPERATION_BUDGET:?}");
                None
            }
        }
    }

    pub async fn state(&self) -> Result<GameState> {
        Ok(GameState::of(&self.0.unit.unit.freezer_state().await?))
    }

    /// Pauses in two phases: `Pause` within 2 s if the engine cooperates, then the unit's
    /// cgroup is frozen whatever the engine did. An engine that stopped the game in time but
    /// still writes the save has [`SAVE_GRACE`] more, or until the game is `wanted` for
    /// something else. Returns what the engine says of the save once `Pause` returns. An
    /// already frozen unit is left as it is. Fails with [`Error::Ended`] if the game ended
    /// instead.
    pub async fn pause(&self, wanted: impl Future<Output = ()>) -> Result<PausedSave> {
        let _operation = self.0.operation.lock().await;
        let unit = &self.0.unit;
        if unit.frozen().await? {
            return Ok(PausedSave::AlreadyPaused);
        }
        let save = self.write_save(self.pause_limit(wanted)).await?;
        unit.freeze().await?;
        Ok(save)
    }

    /// Has the engine of a thawed unit pause, if it is not paused already, and write the
    /// save, until `limit` ends. Never [`PausedSave::AlreadyPaused`].
    async fn write_save(&self, limit: impl Future) -> Result<PausedSave> {
        let answer = match &self.0.link {
            Some(Link { control, .. }) => {
                let save = async {
                    control.pause().await?;
                    control.save_error().await
                };
                self.0.unit.obeyed_before(limit, "Pause", save).await?
            }
            None => None,
        };
        Ok(match answer {
            Some(error) => match SaveError::from_property(&error) {
                None => PausedSave::Written,
                Some(error) => PausedSave::Unwritten(error),
            },
            None => PausedSave::Unanswered,
        })
    }

    /// Ends when the engine has had its time to pause. One whose `State` changes to "paused"
    /// before it answers is writing the save: frozen then, it would leave the storage without
    /// it. One that was "paused" before may not answer at all.
    async fn pause_limit(&self, wanted: impl Future<Output = ()>) {
        let budget = async_io::Timer::after(COOPERATION_BUDGET);
        let Some(Link { watch, .. }) = &self.0.link else {
            return;
        };
        let paused = pin!(async {
            let was_paused = matches!(watch.cached_state(), Ok(Some(state)) if state == "paused");
            let mut changes = watch.receive_state_changed().await;
            while let Some(change) = changes.next().await {
                if !was_paused && change.get().await.is_ok_and(|state| state == "paused") {
                    return;
                }
            }
            future::pending().await
        });
        if let Either::Left(((), budget)) = future::select(paused, budget).await {
            budget.await;
            tracing::warn!(unit = %self.0.unit.name, "the save takes long to write");
            future::select(pin!(wanted), async_io::Timer::after(SAVE_GRACE)).await;
        }
    }

    /// Thaws the unit, then asks the engine to take the settings it is `owed`, if any, and
    /// to resume, each within 2 s. Returns whether it took them. [`Error::Ended`] if the game
    /// ended instead.
    pub async fn resume(&self, owed: Option<GameSettings>) -> Result<bool> {
        let _operation = self.0.operation.lock().await;
        let unit = &self.0.unit;
        if unit.frozen().await? {
            unit.thaw().await?;
        }
        let taken = match owed {
            Some(settings) => self.write(settings).await?,
            None => true,
        };
        if let Some(link) = &self.0.link {
            unit.obeyed("Resume", link.control.resume()).await?;
        }
        Ok(taken)
    }

    /// Gives the open game its settings within 2 s, and returns whether its engine took them.
    /// A frozen unit is thawed for that time: a paused engine stays paused, and draws the
    /// picture the game comes back with. [`Error::Ended`] if the game ended instead.
    pub async fn configure(&self, settings: GameSettings) -> Result<bool> {
        if self.0.link.is_none() {
            return Ok(true);
        }
        self.thawed(self.write(settings)).await
    }

    /// Asks the engine within 2 s for `disc`, from 1, in the drive of the game's console, and
    /// returns whether it took the request; [`Game::disc_drive`] tells what comes of it. A
    /// paused game changes it once resumed. [`Error::Ended`] if the game ended instead.
    pub async fn change_disc(&self, disc: u32) -> Result<bool> {
        let Some(link) = &self.0.link else {
            return Ok(false);
        };
        let write = link.control.set_disc(disc);
        let write = self.0.unit.obeyed("Setting the disc", write);
        Ok(self.thawed(write).await?.is_some())
    }

    /// What `request` answers, a frozen unit being thawed for that time.
    async fn thawed<T>(&self, request: impl Future<Output = Result<T>>) -> Result<T> {
        let _operation = self.0.operation.lock().await;
        let unit = &self.0.unit;
        let frozen = unit.frozen().await?;
        if frozen {
            unit.thaw().await?;
        }
        let answer = request.await?;
        if frozen {
            unit.freeze().await?;
        }
        Ok(answer)
    }

    /// Writes the settings to the engine's properties; returns whether it took them all. An
    /// engine that nothing can be asked of has none to take.
    async fn write(&self, settings: GameSettings) -> Result<bool> {
        let Some(Link { control, .. }) = &self.0.link else {
            return Ok(true);
        };
        let GameSettings {
            picture,
            vibration,
            controller,
            console_busy,
        } = settings;
        let writes = async {
            control.set_picture(picture.picture.as_str()).await?;
            control.set_surround(picture.surround.as_str()).await?;
            control.set_fill_screen(picture.fill_screen).await?;
            control.set_vibration(vibration).await?;
            control.set_button_labels(controller.marks.as_str()).await?;
            control
                .set_confirm_button(controller.confirm_button())
                .await?;
            control.set_console_busy(console_busy).await
        };
        let taken = self.0.unit.obeyed("Setting the properties", writes).await?;
        Ok(taken.is_some())
    }

    /// Closes the game as [`Game::stop`] does, unless its engine says that the save cannot
    /// be written: the game then stays open, paused.
    pub async fn close(&self) -> Result<Closing> {
        let _operation = self.0.operation.lock().await;
        if self.0.link.is_some() {
            match self.keep_unsaved().await {
                Ok(Some(error)) => return Ok(Closing::Unsaved(error)),
                Ok(None) | Err(Error::Ending) => {}
                Err(Error::Ended(exit)) => return Ok(Closing::Ended(exit)),
                Err(error) => return Err(error),
            }
        }
        self.0.unit.stop().await.map(Closing::Ended)
    }

    /// Has the engine write the save. When it cannot, the unit is left frozen and the reason
    /// returned.
    async fn keep_unsaved(&self) -> Result<Option<SaveError>> {
        let unit = &self.0.unit;
        if unit.frozen().await? {
            unit.thaw().await?;
        }
        // One that needs longer has it as it stops.
        let budget = async_io::Timer::after(COOPERATION_BUDGET);
        let PausedSave::Unwritten(error) = self.write_save(budget).await? else {
            return Ok(None);
        };
        unit.freeze().await?;
        Ok(Some(error))
    }

    /// Stops the unit and waits until it has ended. The engine gets SIGTERM and 5 s, or
    /// the time it asks for to write its save; systemd then kills every process left in the
    /// unit. An engine that keeps asking for more is killed after [`STOP_GRACE`], as is one
    /// that stops by itself and does not end.
    pub async fn stop(&self) -> Result<Exit> {
        let _operation = self.0.operation.lock().await;
        self.0.unit.stop().await
    }

    /// Has systemd kill every process of the unit, without the time [`Game::stop`] gives the
    /// engine; [`Game::ended`] then tells when it has ended.
    pub async fn kill(&self) -> Result<()> {
        self.0.unit.kill().await
    }

    /// Waits until the unit begins to end: its engine may still write the save.
    pub async fn ending(&self) -> Result<()> {
        self.0.unit.ending().await?;
        Ok(())
    }

    /// Waits until the unit ends by itself.
    pub async fn ended(&self) -> Result<Exit> {
        self.0.unit.ended().await
    }

    /// Why the engine's last save failed, or `None` while saves reach the storage: as it
    /// stands when the stream starts, then at each change.
    pub async fn save_errors(
        &self,
    ) -> impl Stream<Item = zbus::Result<Option<SaveError>>> + Send + use<> {
        let changes = match &self.0.link {
            Some(link) => link.watch.receive_save_error_changed().await.left_stream(),
            None => stream::empty().right_stream(),
        };
        changes.then(|change| async move { Ok(SaveError::from_property(&change.get().await?)) })
    }

    /// Whether the console keeps up with the game, or `None` while its engine cannot tell: as
    /// it stands when the stream starts, then at each change.
    pub async fn speed(&self) -> impl Stream<Item = zbus::Result<Option<Speed>>> + Send + use<> {
        let changes = match &self.0.link {
            Some(link) => link.watch.receive_speed_changed().await.left_stream(),
            None => stream::empty().right_stream(),
        };
        changes.then(|change| async move { Ok(Speed::from_property(&change.get().await?)) })
    }

    /// The achievements unlocked since the game started, oldest first: all of them when the
    /// stream starts, then at each change; nothing from an engine that has none.
    pub async fn unlocked(&self) -> impl Stream<Item = zbus::Result<Vec<Unlocked>>> + Send + use<> {
        let changes = match &self.0.link {
            Some(link) => link.watch.receive_unlocked_changed().await.left_stream(),
            None => stream::empty().right_stream(),
        };
        changes.then(|change| async move { Ok(read_unlocked(&change.get().await?)) })
    }

    /// Those that the engine last reported, for what [`unlocked`](Self::unlocked) had yet to
    /// tell when the game ended.
    pub fn last_unlocked(&self) -> Vec<Unlocked> {
        let last = self
            .0
            .link
            .as_ref()
            .and_then(|link| link.watch.cached_unlocked().ok().flatten());
        last.map(|unlocked| read_unlocked(&unlocked))
            .unwrap_or_default()
    }

    /// How far the player was at the last pause in the achievements that count something: as
    /// it stands when the stream starts, then at each change; nothing from an engine that has
    /// none.
    pub async fn progress(
        &self,
    ) -> impl Stream<Item = zbus::Result<Vec<AchievementProgress>>> + Send + use<> {
        let changes = match &self.0.link {
            Some(link) => link.watch.receive_progress_changed().await.left_stream(),
            None => stream::empty().right_stream(),
        };
        changes.then(|change| async move {
            Ok(AchievementProgress::from_property(&change.get().await?))
        })
    }

    /// The disc drive of the game's console, as it stands when the stream starts, then at each
    /// change; nothing from an engine that has none.
    pub async fn disc_drive(&self) -> impl Stream<Item = zbus::Result<DiscDrive>> + Send + use<> {
        let Some(Link { watch, .. }) = &self.0.link else {
            return stream::empty().left_stream();
        };
        let watch = watch.clone();
        let disc = watch.receive_disc_changed().await.map(drop);
        let error = watch.receive_disc_error_changed().await.map(drop);
        let drive = stream::select(disc, error).then(move |()| {
            let watch = watch.clone();
            async move { read_disc_drive(&watch).await }
        });
        drive.right_stream()
    }

    /// The current state first, then changes of state, play time and save errors, then the
    /// exit. Play time and the save error are each reported once as they stand when the
    /// stream starts.
    pub async fn events(&self) -> Result<impl Stream<Item = Result<GameEvent>> + Send + use<>> {
        enum Change {
            Freezer,
            PlayTime(u64),
            Save(Option<SaveError>),
        }

        let mut changes: SelectAll<BoxStream<'static, zbus::Result<Change>>> = SelectAll::new();
        changes.push(
            self.0
                .unit
                .watch
                .receive_freezer_state_changed()
                .await
                .map(|_| Ok(Change::Freezer))
                .boxed(),
        );
        if let Some(link) = &self.0.link {
            changes.push(
                link.watch
                    .receive_play_time_changed()
                    .await
                    .then(|change| async move { change.get().await.map(Change::PlayTime) })
                    .boxed(),
            );
        }
        changes.push(
            self.save_errors()
                .await
                .map(|error| error.map(Change::Save))
                .boxed(),
        );
        let state = self.state().await?;
        let game = self.clone();
        let ended = async move { game.ended().await }.boxed();

        struct Events {
            game: Game,
            changes: SelectAll<BoxStream<'static, zbus::Result<Change>>>,
            ended: Option<future::BoxFuture<'static, Result<Exit>>>,
            state: GameState,
        }

        let events = stream::unfold(
            Events {
                game: self.clone(),
                changes,
                ended: Some(ended),
                state,
            },
            |mut events| async move {
                loop {
                    let ended = events.ended.as_mut()?;
                    let change = if events.changes.is_empty() {
                        Either::Left(ended.await)
                    } else {
                        match future::select(ended, pin!(events.changes.next())).await {
                            Either::Left((exit, _)) => Either::Left(exit),
                            Either::Right((change, _)) => Either::Right(change),
                        }
                    };
                    let change = match change {
                        Either::Left(exit) => {
                            events.ended = None;
                            return Some((exit.map(GameEvent::Exited), events));
                        }
                        Either::Right(None) => continue,
                        Either::Right(Some(Err(error))) => {
                            return Some((Err(error.into()), events));
                        }
                        Either::Right(Some(Ok(change))) => change,
                    };
                    match change {
                        Change::PlayTime(seconds) => {
                            return Some((Ok(GameEvent::PlayTime(seconds)), events));
                        }
                        Change::Save(error) => {
                            return Some((Ok(GameEvent::Save(error)), events));
                        }
                        Change::Freezer => match events.game.state().await {
                            Ok(state) if state == events.state => {}
                            Ok(state) => {
                                events.state = state;
                                return Some((Ok(GameEvent::State(state)), events));
                            }
                            Err(error) => return Some((Err(error), events)),
                        },
                    }
                }
            },
        );
        Ok(stream::once(future::ready(Ok(GameEvent::State(state)))).chain(events))
    }
}

/// The disc drive that the engine `game` reports. Its number of discs becomes a list in the
/// shell, so one over [`DISC_LIMIT`] is refused.
async fn read_disc_drive(game: &Game1Proxy<'_>) -> zbus::Result<DiscDrive> {
    let discs = game.discs().await?;
    if discs > DISC_LIMIT {
        return Err(zbus::Error::Failure(format!(
            "{discs} discs, over {DISC_LIMIT}"
        )));
    }
    Ok(DiscDrive {
        discs,
        disc: game.disc().await?,
        failed: game.disc_error().await?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_of_ended_games_are_removed() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let live = UnitName::generate();
        let ended = UnitName::generate();
        let names = |unit: &UnitName| [format!("{unit}.wayland"), format!("{unit}.achievements")];
        let other = "other.achievements".to_owned();
        for name in names(&live).iter().chain(&names(&ended)).chain([&other]) {
            fs::write(dir.path().join(name), b"")?;
        }
        remove_stale_files(dir.path(), &HashSet::from([live.clone()]))?;
        for kept in names(&live).iter().chain([&other]) {
            assert!(dir.path().join(kept).exists(), "{kept}");
        }
        for removed in names(&ended) {
            assert!(!dir.path().join(&removed).exists(), "{removed}");
        }
        remove_stale_files(&dir.path().join("absent"), &HashSet::new())
    }

    #[test]
    fn only_normalized_absolute_paths_are_accepted() {
        for accepted in ["/games/a.gba", "/home/player/Saves/$Money", "/a b/c"] {
            assert!(absolute_utf8(Path::new(accepted)).is_ok(), "{accepted}");
        }
        for refused in [
            "games/a.gba",
            "/a/./b",
            "/a/.",
            "/a/../b",
            "//a",
            "/a//b",
            "",
        ] {
            assert!(absolute_utf8(Path::new(refused)).is_err(), "{refused}");
        }
    }

    /// A drive of as many discs as it says.
    struct Engine(u32);

    #[zbus::interface(name = "org.bathynomos.Game1")]
    impl Engine {
        #[zbus(property)]
        fn discs(&self) -> u32 {
            self.0
        }

        #[zbus(property)]
        fn disc(&self) -> u32 {
            1
        }

        #[zbus(property)]
        fn disc_error(&self) -> bool {
            false
        }
    }

    /// What is read of an engine that reports `discs` discs, over a connection of its own.
    fn read_from(discs: u32) -> zbus::Result<DiscDrive> {
        zbus::block_on(async {
            let (engine, shell) = UnixStream::pair()?;
            let engine = zbus::connection::Builder::unix_stream(engine)
                .server(zbus::Guid::generate())
                .p2p()
                .serve_at("/org/bathynomos/Game1", Engine(discs))
                .build();
            let shell = zbus::connection::Builder::unix_stream(shell).p2p().build();
            let (_engine, shell) = future::try_join(engine, shell).await?;
            read_disc_drive(&Game1Proxy::new(&shell).await?).await
        })
    }

    #[test]
    fn a_drive_of_more_discs_than_a_game_can_have_is_refused() {
        let read = read_from(DISC_LIMIT).map(|drive| drive.discs);
        assert_eq!(read.ok(), Some(DISC_LIMIT));
        for discs in [DISC_LIMIT + 1, u32::MAX] {
            assert!(read_from(discs).is_err(), "{discs}");
        }
    }
}
