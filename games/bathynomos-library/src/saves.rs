//! The save directories of the profiles.
//!
//! ```text
//! <data>/saves/<profile id>/<game id>/              BathynomOS's engine's, for one profile and game
//! <data>/saves/<profile id>/<game id>.<engine id>/  the same, of an engine of the player
//! <data>/saves/.removed/                            being deleted, emptied when the library opens
//! <data>/saves/.arriving/                  saves that take the place of others
//! <data>/history/<profile id>/<game id>/   earlier saves, which others replaced
//! ```
//!
//! The library creates, measures and deletes these directories. What is inside belongs to
//! the engine ([engine manifest](../../../protocols/engine-manifest.md#saves)), but for the
//! names that begin with a point.

mod content;
mod history;
mod replacement;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::SystemTime;

use bathynomos_games::{GameId, InvalidGameId, ProfileId, SystemId, is_engine_id};
use bathynomos_save::RevisionId;
use rusqlite::OptionalExtension;
use tracing::{error, warn};

use crate::import::space;
use crate::library::{IN_LIBRARY, Library, Result, decoded, lock, sync_dir};
pub use content::SaveState;
pub(crate) use content::{copy, read};
pub(crate) use history::EarlierEntry;
use replacement::ARRIVING;
pub(crate) use replacement::Prepared;
pub use replacement::{Cause, NewSave, Replacement};

/// Directory of the saves being deleted, under the saves; no profile id has this form.
pub(crate) const REMOVED: &str = ".removed";

/// What a profile's game has saved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Save {
    pub profile: ProfileId,
    pub game: GameId,
    /// The game's last known title; `None` when the library has no readable record of the
    /// game.
    pub title: Option<String>,
    /// Whether the game is in the library, on the console or on a drive.
    pub installed: bool,
    /// Size of the files, in bytes, those of the earlier saves and of the ones that wait for the
    /// player's choice included.
    pub size: u64,
    /// When a file was last written.
    pub written: SystemTime,
    /// The states of it that other devices sent, for [`Library::delete_save_everywhere`].
    pub arrived: BTreeSet<RevisionId>,
}

/// What fills the console's storage.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Usage {
    /// The saves of every profile.
    pub saves: Vec<Save>,
    /// What the previous version of each game that keeps one takes, on the console and on the
    /// connected drives.
    pub previous: HashMap<GameId, u64>,
    /// Bytes free on the console, as [`Library::free_space`] counts them.
    pub free: i64,
    /// Bytes that the console can fill, those used included.
    pub total: u64,
}

/// A directory moved to `.removed/`, durably out of place, to delete.
#[must_use]
pub(crate) struct Removed(PathBuf);

impl Removed {
    pub(crate) fn delete(self) -> io::Result<()> {
        delete_dir(&self.0)
    }
}

impl Library {
    /// The directory where `profile` saves `game`, created durably if needed: that of the
    /// player's engine of id `player_engine`, or of BathynomOS's own. `None` when the console has
    /// no such profile. It fails while a save that takes the place of this one cannot do so: the
    /// game would play on with the earlier one.
    pub fn create_save_dir(
        &self,
        profile: &ProfileId,
        game: &GameId,
        player_engine: Option<&str>,
    ) -> Result<Option<PathBuf>> {
        let _saves = lock(&self.saves_lock);
        self.make_save_dir(profile, game, player_engine)
    }

    /// As [`Library::create_save_dir`], for a caller that holds `saves_lock`.
    pub(crate) fn make_save_dir(
        &self,
        profile: &ProfileId,
        game: &GameId,
        player_engine: Option<&str>,
    ) -> Result<Option<PathBuf>> {
        if !self.profiles()?.iter().any(|known| known.id == *profile) {
            return Ok(None);
        }
        self.settle_save(profile, game)?;
        let profile_dir = self.profile_saves_dir(profile);
        let name = SaveName {
            game: *game,
            player_engine: player_engine.map(str::to_owned),
        };
        let save_dir = profile_dir.join(name.to_string());
        fs::create_dir_all(&save_dir)?;
        sync_dir(&profile_dir)?;
        sync_dir(self.saves_dir())?;
        Ok(Some(save_dir))
    }

    /// The save directories of the games of `system` that `profile` played, but for `game`, with
    /// BathynomOS's own engine: what a game of that console can read of the others, in no
    /// particular order. One that left the library is among them, as its save is.
    pub fn console_saves(
        &self,
        profile: &ProfileId,
        system: SystemId,
        game: &GameId,
    ) -> Result<Vec<PathBuf>> {
        let games: HashSet<String> = self
            .db()
            .prepare("SELECT id FROM games WHERE system = ?1")?
            .query_map([system.as_str()], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let _saves = lock(&self.saves_lock);
        self.settle_readable_saves_of(profile)?;
        let saves = entries(&self.profile_saves_dir(profile))?
            .into_iter()
            .filter(|entry| {
                directory_name::<SaveName>(entry).is_some_and(|save| {
                    save.player_engine.is_none()
                        && save.game != *game
                        && games.contains(&save.game.to_string())
                })
            })
            .map(|entry| entry.path())
            .collect();
        Ok(saves)
    }

    /// The saves of every profile, in no particular order, those of which only earlier ones or
    /// waiting ones are left included. What several engines keep of a game is one save. A game
    /// that was started but never wrote a file has no save, and one that cannot be read is
    /// logged and left out.
    pub fn saves(&self) -> Result<Vec<Save>> {
        let _saves = lock(&self.saves_lock);
        let mut saves = Vec::new();
        for profile in self.profiles()? {
            let dir = self.profile_saves_dir(&profile.id);
            let games = entries(&dir).unwrap_or_else(|error| {
                error!(path = %dir.display(), %error, "cannot list the saves of a profile");
                Vec::new()
            });
            let history = self.profile_history_dir(&profile.id);
            let earlier = entries(&history).unwrap_or_else(|error| {
                error!(path = %history.display(), %error, "cannot list earlier saves");
                Vec::new()
            });
            let waiting =
                entries(&self.waiting_dir_of_profile(&profile.id)).unwrap_or_else(|error| {
                    error!(profile = %profile.id, %error, "cannot list the saves that wait");
                    Vec::new()
                });
            let (mut present, unreadable) = measure_by_game(&games);
            let (mut earlier, _) = measure_by_game(&earlier);
            let (mut waiting, _) = measure_by_game(&waiting);
            // A game whose only saves cannot be read is left out, earlier ones or not.
            for beside in [&mut earlier, &mut waiting] {
                beside.retain(|game, _| present.contains_key(game) || !unreadable.contains(game));
            }
            let games: HashSet<GameId> = present
                .keys()
                .chain(earlier.keys())
                .chain(waiting.keys())
                .copied()
                .collect();
            for game in games {
                let present = present.remove(&game);
                let earlier = earlier.remove(&game);
                let waiting = waiting.remove(&game);
                let Some((_, written)) = present.or(earlier).or(waiting) else {
                    continue;
                };
                let size = [present, earlier, waiting]
                    .iter()
                    .flatten()
                    .map(|(size, _)| size)
                    .sum();
                let record: Option<(Option<String>, bool)> = self
                    .db()
                    .query_row(
                        &format!("SELECT title, {IN_LIBRARY} FROM games WHERE id = ?1"),
                        [game.to_string()],
                        |row| Ok((decoded(row.get(0))?, row.get(1)?)),
                    )
                    .optional()?;
                let installed = record.as_ref().is_some_and(|(_, installed)| *installed);
                saves.push(Save {
                    profile: profile.id,
                    game,
                    title: record.and_then(|(title, _)| title),
                    installed,
                    size,
                    written,
                    arrived: self.arrived_saves(&profile.id, &game)?,
                });
            }
        }
        Ok(saves)
    }

    /// Measures the saves and the room around them, which takes the time to list every
    /// save.
    pub fn usage(&self) -> Result<Usage> {
        Ok(Usage {
            saves: self.saves()?,
            previous: self.previous_sizes()?,
            free: self.free_at(&self.console())?,
            total: space(self.root())?.total,
        })
    }

    /// Deletes what `profile` saved of `game`, which is not in the library, with every
    /// engine. False when there is no such save, or when the game has come back.
    ///
    /// The save is gone once its directories are all moved to `.removed/`: a failure to
    /// delete one after that is logged, and the deletion completed when the library next
    /// opens. If one cannot be moved, the others are put back.
    pub fn delete_save(&self, profile: &ProfileId, game: &GameId) -> Result<bool> {
        let _commit = lock(&self.commit_lock);
        if self.is_in_library(game)? {
            return Ok(false);
        }
        let _saves = lock(&self.saves_lock);
        if let Err(error) = self.settle_save(profile, game) {
            warn!(%profile, %game, %error, "a save is deleted before the new one took its place");
        }
        let profile_dir = self.profile_saves_dir(profile);
        let history = self.profile_history_dir(profile);
        let earlier = (
            history,
            game.to_string(),
            format!("{profile}-{game}-history"),
        );
        let waiting = (
            self.waiting_dir_of_profile(profile),
            game.to_string(),
            format!("{profile}-{game}-waiting"),
        );
        let saves = entries(&profile_dir)?;
        let saves = saves.iter().filter_map(directory_name::<SaveName>);
        let saves = saves.filter(|save| save.game == *game).map(|save| {
            let name = save.to_string();
            let removed_name = format!("{profile}-{name}");
            (profile_dir.clone(), name, removed_name)
        });
        let mut removed = Vec::new();
        for (parent, name, removed_name) in [earlier, waiting].into_iter().chain(saves) {
            match self.set_aside(&parent, &name, &removed_name) {
                Ok(None) => {}
                Ok(Some(aside)) => removed.push((parent.join(name), aside)),
                Err(error) => {
                    for (place, Removed(aside)) in removed {
                        if let Err(error) = fs::rename(aside, &place) {
                            error!(path = %place.display(), %error, "cannot put a save back");
                        }
                    }
                    return Err(error.into());
                }
            }
        }
        let deleted = !removed.is_empty();
        for (place, removed) in removed {
            if let Err(error) = removed.delete() {
                error!(path = %place.display(), %error, "cannot delete a removed save");
            }
        }
        Ok(deleted)
    }

    /// Deletes what `profile` saved of `game` with the engines that the player brought, which
    /// no other console has. False without any. The caller holds `saves_lock`.
    pub(crate) fn delete_saves_of_player_engines(
        &self,
        profile: &ProfileId,
        game: &GameId,
    ) -> Result<bool> {
        let profile_dir = self.profile_saves_dir(profile);
        let mut is_any = false;
        for entry in entries(&profile_dir)? {
            let Some(save) = directory_name::<SaveName>(&entry)
                .filter(|save| save.game == *game && save.player_engine.is_some())
            else {
                continue;
            };
            let name = save.to_string();
            if let Some(removed) =
                self.set_aside(&profile_dir, &name, &format!("{profile}-{name}"))?
            {
                is_any = true;
                removed.delete()?;
            }
        }
        Ok(is_any)
    }

    /// Moves every save of a profile to `.removed/`, the earlier ones first.
    pub(crate) fn set_aside_profile_saves(&self, profile: &ProfileId) -> Result<Vec<Removed>> {
        let name = profile.to_string();
        let earlier = self.set_aside(&self.history, &name, &format!("{name}-history"))?;
        let saves = self.set_aside(self.saves_dir(), &name, &name)?;
        Ok(earlier.into_iter().chain(saves).collect())
    }

    /// Moves the directory `name` of `parent` to `.removed/`, as `removed_name`; `None`
    /// when there is none. Left in place if the move cannot be made durable.
    fn set_aside(
        &self,
        parent: &Path,
        name: &str,
        removed_name: &str,
    ) -> io::Result<Option<Removed>> {
        let dir = parent.join(name);
        let removed_dir = self.saves_dir().join(REMOVED);
        let removed = removed_dir.join(removed_name);
        delete_dir(&removed)?;
        if !dir.try_exists()? {
            return Ok(None);
        }
        fs::rename(&dir, &removed)?;
        if let Err(error) = sync_dir(&removed_dir).and_then(|()| sync_dir(parent)) {
            fs::rename(&removed, &dir)?;
            return Err(error);
        }
        Ok(Some(Removed(removed)))
    }

    /// Creates `.removed/`, or empties it. What cannot be deleted there does not keep the
    /// library from opening.
    pub(crate) fn empty_removed_saves(&self) -> Result<()> {
        let removed = self.saves_dir().join(REMOVED);
        fs::create_dir_all(&removed)?;
        sync_dir(self.saves_dir())?;
        for entry in entries(&removed)? {
            if let Err(error) = delete_dir(&entry.path()) {
                error!(path = %entry.path().display(), %error, "cannot delete a removed save");
            }
        }
        Ok(())
    }

    /// The profiles that have saves, their directories in the order they were created.
    pub(crate) fn profiles_with_saves(&self) -> Result<Vec<ProfileId>> {
        let mut profiles = Vec::new();
        for entry in entries(self.saves_dir())? {
            if let Some(id) = directory_name::<ProfileId>(&entry) {
                let created = entry.metadata().and_then(|metadata| metadata.created());
                profiles.push((created.ok(), id));
            }
        }
        profiles.sort_by_key(|&(created, id)| (created, id.to_string()));
        Ok(profiles.into_iter().map(|(_, id)| id).collect())
    }

    /// Logs what is not a save among the saves. It is left in place.
    pub(crate) fn report_unknown_saves(&self) -> Result<()> {
        for profile in entries(self.saves_dir())? {
            let name = profile.file_name();
            if name == REMOVED || name == ARRIVING {
                continue;
            }
            if directory_name::<ProfileId>(&profile).is_none() {
                warn!(?name, "not the saves of a profile; left in place");
                continue;
            }
            match entries(&profile.path()) {
                Ok(saves) => {
                    for save in saves.iter().filter(|save| game_of(save).is_none()) {
                        warn!(path = %save.path().display(), "not the save of a game; left in place");
                    }
                }
                Err(error) => warn!(?name, %error, "cannot read the saves of a profile"),
            }
        }
        Ok(())
    }

    pub(crate) fn profile_saves_dir(&self, profile: &ProfileId) -> PathBuf {
        self.saves_dir().join(profile.to_string())
    }

    pub(crate) fn save_dir(&self, profile: &ProfileId, game: &GameId) -> PathBuf {
        self.profile_saves_dir(profile).join(game.to_string())
    }

    fn profile_history_dir(&self, profile: &ProfileId) -> PathBuf {
        self.history.join(profile.to_string())
    }

    pub(crate) fn history_dir(&self, profile: &ProfileId, game: &GameId) -> PathBuf {
        self.profile_history_dir(profile).join(game.to_string())
    }
}

/// The name of the directory where an engine saves a game.
struct SaveName {
    game: GameId,
    /// The id of an engine of the player; none for BathynomOS's own.
    player_engine: Option<String>,
}

impl fmt::Display for SaveName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.game)?;
        match &self.player_engine {
            Some(engine) => write!(f, ".{engine}"),
            None => Ok(()),
        }
    }
}

impl FromStr for SaveName {
    type Err = InvalidGameId;

    fn from_str(name: &str) -> std::result::Result<Self, InvalidGameId> {
        let (game, player_engine) = match name.split_once('.') {
            Some((game, engine)) if is_engine_id(engine) => (game, Some(engine.to_owned())),
            _ => (name, None),
        };
        Ok(Self {
            game: game.parse()?,
            player_engine,
        })
    }
}

/// The game whose save directory `entry` is, whichever engine writes it.
fn game_of(entry: &fs::DirEntry) -> Option<GameId> {
    directory_name(entry).map(|save: SaveName| save.game)
}

/// The size of the saves of each game among `entries`, and the time the last file was written,
/// with the games of which one cannot be read.
fn measure_by_game(
    entries: &[fs::DirEntry],
) -> (HashMap<GameId, (u64, SystemTime)>, HashSet<GameId>) {
    let mut measured = HashMap::new();
    let mut unreadable = HashSet::new();
    for entry in entries {
        let Some(game) = game_of(entry) else {
            continue;
        };
        match measure(&entry.path()) {
            Ok(Some((size, written))) => {
                let save = measured.entry(game).or_insert((0_u64, written));
                *save = (save.0.saturating_add(size), save.1.max(written));
            }
            Ok(None) => {}
            Err(error) => {
                error!(path = %entry.path().display(), %error, "cannot measure a save");
                unreadable.insert(game);
            }
        }
    }
    (measured, unreadable)
}

/// The id that names `entry`, if it is a directory.
pub(crate) fn directory_name<Id: FromStr>(entry: &fs::DirEntry) -> Option<Id> {
    if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
        return None;
    }
    entry.file_name().to_str()?.parse().ok()
}

/// The entries of a directory; none when it does not exist.
pub(crate) fn entries(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    match fs::read_dir(dir) {
        Ok(entries) => entries.collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// The directory at `path`, empty.
pub(crate) fn emptied(path: &Path) -> io::Result<()> {
    delete_dir(path)?;
    fs::create_dir(path)
}

/// The size of the files under `dir`.
pub(crate) fn size_of(dir: &Path) -> io::Result<u64> {
    Ok(measure(dir)?.map_or(0, |(size, _)| size))
}

/// Deletes a directory with its content, if it exists.
pub(crate) fn delete_dir(dir: &Path) -> io::Result<()> {
    let deleted = match fs::remove_dir_all(dir) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            open_up(dir)?;
            fs::remove_dir_all(dir)
        }
        result => result,
    };
    match deleted {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Gives access to every directory under `dir`: overlays leave one that nobody can open in
/// the save of a game whose engine was killed.
fn open_up(dir: &Path) -> io::Result<()> {
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            open_up(&entry.path())?;
        }
    }
    Ok(())
}

/// The size of the files under `dir` and the time the last one was written; `None` without
/// any file. A running game may replace files meanwhile: one that is gone is not counted. The
/// library's own records at the top are not either.
fn measure(top: &Path) -> io::Result<Option<(u64, SystemTime)>> {
    let mut measured: Option<(u64, SystemTime)> = None;
    let mut pending = vec![top.to_owned()];
    while let Some(dir) = pending.pop() {
        let listed = match entries(&dir) {
            // Nothing a game saved: see `open_up`.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => continue,
            listed => listed?,
        };
        for entry in listed {
            if content::is_record(top, &entry.path()) {
                continue;
            }
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if metadata.is_dir() {
                pending.push(entry.path());
                continue;
            }
            let written = metadata.modified()?;
            measured = Some(match measured {
                None => (metadata.len(), written),
                Some((size, latest)) => (size.saturating_add(metadata.len()), latest.max(written)),
            });
        }
    }
    Ok(measured)
}
