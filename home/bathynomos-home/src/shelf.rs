//! The games of a directory that the owner of the machine names, which is only read.
//!
//! A look finds them as an import from a drive does, and tells for each what a console needs
//! to import the same one: the files, which keep their places below the folder of the game,
//! and the digest of each. Digests are remembered from one look to the next, over restarts
//! too, so that only what changed is read again.
//!
//! The owner may be copying a file while the service looks. A game is offered once its files
//! are as they were a minute ago, which the service counts itself rather than believe the
//! dates: the clock of the machine may be wrong, and a copy may keep the date of its source.

mod digests;
mod look;
mod sources;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{self, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use bathynomos_game_files::format::GameTypes;
use bathynomos_game_files::interrupt::Interrupt;
use bathynomos_game_files::scan::{FoundGame, MAX_DEPTH, Search};
use bathynomos_id::{GameId, SystemId};
use bathynomos_save::{Contents, Digest};
use tracing::{debug, info};

use crate::named::{self, LOOK_EVERY, READ_FOR, SETTLED_AFTER, Stamp};
use digests::Digests;
use look::{Looking, Reading, Seen, Unread, place_of};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the directory of games: {0}")]
    Directory(#[from] io::Error),
    #[error("cannot keep the digests of the games: {0}")]
    Digests(#[from] rusqlite::Error),
}

/// Why a file of a game is not given.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// The list no longer has it, or the file is not as it was when the list was made.
    #[error("the file changed since the list was made")]
    Changed,
    #[error("cannot read a file of a game: {0}")]
    Unreadable(#[from] io::Error),
}

/// The files of a game by their paths below its folder, and how each was at the look.
type Sources = BTreeMap<String, Stamp>;

/// A game of the directory.
#[derive(Debug)]
pub struct Game {
    id: GameId,
    version: Digest,
    contents: Contents,
    added: SystemTime,
    found: FoundGame,
    /// The folder that its sources are below, itself below the directory.
    folder: PathBuf,
    sources: Arc<Sources>,
}

impl Game {
    /// The id that a console gives the game.
    pub fn id(&self) -> GameId {
        self.id
    }

    /// The digest of the files that an import of [`Game::contents`] writes: a console that has
    /// the game tells of the same version.
    pub fn version(&self) -> Digest {
        self.version
    }

    /// The files that a console needs to import the game. An archive that holds several games
    /// is that of each.
    pub fn contents(&self) -> &Contents {
        &self.contents
    }

    /// The title of its package, or that its file name gives. A console that knows the game
    /// by its data has its own.
    pub fn title(&self) -> &str {
        self.found.title()
    }

    pub fn system(&self) -> SystemId {
        self.found.system()
    }

    /// Size of the game on a console, in bytes, which is not that of an archive it is sent in.
    pub fn size(&self) -> u64 {
        self.found.size()
    }

    /// When its file came to the directory, or was last written where the file system does
    /// not tell.
    pub fn added(&self) -> SystemTime {
        self.added
    }

    /// Whether it comes with a cover, readable or not.
    pub fn has_cover(&self) -> bool {
        self.found.has_cover()
    }
}

/// The games of the directory as a look found them.
#[derive(Debug)]
pub struct List {
    number: u64,
    games: Vec<Game>,
}

impl List {
    /// Two lists that differ have different numbers, and one that is found again after a
    /// restart has the same. It says nothing of their order.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// By title, each id once.
    pub fn games(&self) -> &[Game] {
        &self.games
    }

    pub fn game(&self, id: &GameId, version: &Digest) -> Option<&Game> {
        self.games
            .iter()
            .find(|game| game.id == *id && game.version == *version)
    }

    fn new(mut games: Vec<Game>) -> Self {
        games.sort_by_cached_key(|game| (game.title().to_lowercase(), game.id));
        let mut described = String::new();
        for game in &games {
            let added = game.added.duration_since(SystemTime::UNIX_EPOCH);
            described.push_str(&format!(
                "{} {} {} {} {} {} {}\n",
                game.id,
                game.version,
                game.system(),
                game.size(),
                added.map_or(0, |since| since.as_secs()),
                game.has_cover(),
                game.title(),
            ));
        }
        let [a, b, c, d, e, f, g, h, ..] = *Digest::of(described.as_bytes()).as_bytes();
        Self {
            number: u64::from_le_bytes([a, b, c, d, e, f, g, h]),
            games,
        }
    }
}

/// What a look gives.
#[derive(Debug)]
pub struct Look {
    pub list: Arc<List>,
    /// How long to wait before the next one: not at all when files are left to read, a short
    /// while when some have just changed.
    pub next: Duration,
}

/// The directory. One thread looks while others read the list and the files.
pub struct Shelf {
    directory: PathBuf,
    disc_reader: PathBuf,
    list: Mutex<Arc<List>>,
    /// Held for the whole of a look.
    looked: Mutex<Looked>,
}

/// What is kept from one look to the next.
struct Looked {
    digests: Digests,
    /// By the path of the game.
    seen: HashMap<PathBuf, Seen>,
}

impl Shelf {
    /// The games of `directory`, none before the first look. `data` is the service's own
    /// directory, where `shelf.db` keeps the digests: without it, everything is read again.
    /// `disc_reader` is the program that runs [`bathynomos_game_files::read_disc`].
    pub fn open(directory: &Path, data: &Path, disc_reader: &Path) -> Result<Self, Error> {
        Ok(Self {
            directory: directory.to_owned(),
            disc_reader: disc_reader.to_owned(),
            list: Mutex::new(Arc::new(List::new(Vec::new()))),
            looked: Mutex::new(Looked {
                digests: Digests::open(&data.join("shelf.db"))?,
                seen: HashMap::new(),
            }),
        })
    }

    /// The list of the last look.
    pub fn list(&self) -> Arc<List> {
        Arc::clone(&lock(&self.list))
    }

    /// Looks at what the directory holds. `None` when `interrupt` was set. The list stays as
    /// it was then, and when the directory cannot be read.
    pub fn look(&self, interrupt: &Interrupt) -> Result<Option<Look>, Error> {
        self.look_at(Instant::now(), READ_FOR, interrupt)
    }

    pub(crate) fn look_at(
        &self,
        now: Instant,
        read_for: Duration,
        interrupt: &Interrupt,
    ) -> Result<Option<Look>, Error> {
        let looked = &mut *lock(&self.looked);
        let search = Search {
            folders: std::slice::from_ref(&self.directory),
            depth: MAX_DEPTH,
            may_be_games: false,
            types: &GameTypes::known(&SystemId::ALL),
            // What an installer leaves is only known once it has run.
            installers: false,
            system_software: false,
            listed: &[],
            disc_reader: &self.disc_reader,
        };
        let Some(findings) = search.run(interrupt, |_| {})? else {
            return Ok(None);
        };
        let mut found = Vec::new();
        for examined in findings.examined {
            for refused in &examined.refused {
                debug!(?refused, "not a game to offer");
            }
            // An update or an add-on is of no use without the import that puts it in a game.
            let games = examined.games.into_iter();
            found.extend(games.filter(|game| game.title_kind().is_none()));
        }
        // Of copies of one game, one with a cover is kept, always the same.
        found.sort_by_cached_key(|game| (!game.has_cover(), place_of(game)));

        let mut seen = HashMap::new();
        let mut games: Vec<Game> = Vec::new();
        let mut ids = HashSet::new();
        let mut next = LOOK_EVERY;
        let mut looking = Looking {
            now,
            before: &looked.seen,
            seen: &mut seen,
            reading: Reading {
                directory: &self.directory,
                digests: &mut looked.digests,
                interrupt,
                until: Instant::now() + read_for,
            },
        };
        for game in found {
            match looking.offer(game) {
                Ok(game) => {
                    if ids.insert(game.id) {
                        games.push(game);
                    }
                }
                Err(Unread::Interrupted) => return Ok(None),
                Err(Unread::Later) => next = Duration::ZERO,
                Err(Unread::Changed) => next = next.min(SETTLED_AFTER),
                Err(Unread::Unusable) => {}
                Err(Unread::Digests(error)) => return Err(error.into()),
            }
        }
        looked.seen = seen;
        let list = Arc::new(List::new(games));
        let before = std::mem::replace(&mut *lock(&self.list), Arc::clone(&list));
        if before.number != list.number {
            info!(games = list.games.len(), "the directory of games changed");
        }
        Ok(Some(Look { list, next }))
    }

    /// Opens a file of a game at `offset`, by its path in [`Game::contents`]. What is read
    /// from it may still change under the reader, who checks its digest.
    pub fn open_file(
        &self,
        id: &GameId,
        version: &Digest,
        path: &str,
        offset: u64,
    ) -> Result<File, OpenError> {
        let list = self.list();
        let game = list.game(id, version).ok_or(OpenError::Changed)?;
        let stamp = game.sources.get(path).ok_or(OpenError::Changed)?;
        let mut file = self.open_as(&game.folder.join(path), stamp)?;
        file.seek(SeekFrom::Start(offset))?;
        Ok(file)
    }

    /// The cover of a game, PNG or JPEG; `None` when it has none that can be shown.
    pub fn cover(&self, id: &GameId, version: &Digest) -> Result<Option<Vec<u8>>, OpenError> {
        let list = self.list();
        let game = list.game(id, version).ok_or(OpenError::Changed)?;
        let Some(source) = sources::of_cover(&game.found) else {
            return Ok(None);
        };
        let cover = game.found.read_cover();
        let path = source.strip_prefix(sources::folder(&game.found)).ok();
        let path = path.and_then(Path::to_str).ok_or(OpenError::Changed)?;
        let stamp = game.sources.get(path).ok_or(OpenError::Changed)?;
        self.open_as(&game.folder.join(path), stamp)?;
        Ok(cover)
    }

    /// Opens the file at `path` of the directory if it is still as `stamp` says.
    fn open_as(&self, path: &Path, stamp: &Stamp) -> Result<File, OpenError> {
        let file = named::open(&self.directory, path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => OpenError::Changed,
            _ => error.into(),
        })?;
        if Stamp::of(&file.metadata()?) != *stamp {
            return Err(OpenError::Changed);
        }
        Ok(file)
    }
}

/// Panics abort the process, so a lock is never poisoned in practice.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
