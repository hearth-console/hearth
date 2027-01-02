//! What a drive has for the console: its games, found as [`bathynomos_game_files`] describes, its
//! recipes, its addresses of catalogues and its engines. A game whose file name and size match
//! the source of one installed earlier is marked as already on the console (a heuristic: the
//! copy decides by game id).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use bathynomos_game_files::scan::{FoundGame, MAX_DEPTH, Refused, Search};
use bathynomos_games::{GameId, SystemId};
use tracing::warn;

use crate::additions::ChangeableGame;
use crate::bathynomos_apps::{ListError, Standing};
use crate::catalogues::{self, CatalogueAddress, SOURCE_EXTENSION};
use crate::format::{self, ENGINE_EXTENSION, GameTypes, RECIPE_EXTENSION};
use crate::interrupt::{Interrupt, REMOVAL_REPORTED_WITHIN};
use crate::library::{Library, Result, lock};
use crate::package::PackageError;
use crate::parts::{self, Needs};
use crate::player_engines::FoundEngine;
use crate::programs::{FoundRecipe, Offer};
use crate::recipe::RecipeFile;
use crate::system_software::SystemSoftware;
use crate::titles::{Effect, Kind as TitleKind, Title};
use crate::updates::Destination;

pub use bathynomos_game_files::scan::FileName;

/// Most recipes taken from a drive.
const RECIPES_LIMIT: usize = 500;

/// Most addresses of catalogues taken from a drive.
const CATALOGUES_LIMIT: usize = 100;
/// Most engines taken from a drive.
const ENGINES_LIMIT: usize = 100;

/// A game found on a drive, and what becomes of it on this console.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Candidate {
    pub(crate) found: FoundGame,
    pub(crate) already_on_console: bool,
    pub(crate) destination: Destination,
    /// The digest of the only game that it may be, for one that was asked for by its id.
    pub(crate) awaited: Option<GameId>,
}

impl From<FoundGame> for Candidate {
    fn from(found: FoundGame) -> Self {
        Self {
            found,
            already_on_console: false,
            destination: Destination::default(),
            awaited: None,
        }
    }
}

impl Candidate {
    /// Whether both are the same file or folder of a drive that was read twice.
    pub fn is_same_source(&self, other: &Self) -> bool {
        self.found.is_same_source(&other.found)
    }

    /// Whether it is an update or an add-on, when it says so.
    pub fn title_kind(&self) -> Option<TitleKind> {
        self.found.title_kind()
    }

    /// Whether it is a game's folder, whose copy over a game shares the files that did not
    /// change.
    pub fn is_folder(&self) -> bool {
        self.found.is_folder()
    }

    /// The title shown before the game is imported.
    pub fn title(&self) -> &str {
        self.found.title()
    }

    pub fn system(&self) -> SystemId {
        self.found.system()
    }

    /// Size of the game on the console, in bytes, as the drive declares it; for a game to be
    /// installed, that of its installer.
    pub fn size(&self) -> u64 {
        self.found.size()
    }

    /// A game of the same file name and size is installed.
    pub fn already_on_console(&self) -> bool {
        self.already_on_console
    }

    /// Whether the drive holds a cover for the game, readable or not.
    pub fn has_cover(&self) -> bool {
        self.found.has_cover()
    }

    /// The game's cover, as [`FoundGame::read_cover`] gives it. Reads the drive: call it off
    /// the UI thread.
    pub fn read_cover(&self) -> Option<Vec<u8>> {
        self.found.read_cover()
    }

    pub fn file_name(&self) -> FileName {
        self.found.file_name()
    }
}

/// Why a file was not imported; each has its own text on the import summary.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Reason {
    /// "Damaged file": a package fails its checks, or a file is truncated.
    Damaged,
    /// "Needs a system update".
    NeedsNewerBathynomos,
    /// "Can't run on this console": its programs are for another processor.
    NotForThisConsole,
    /// "Not a recognised game".
    NotRecognised,
    /// "Encrypted game": the keys of its console still protect it.
    Encrypted,
    /// "Doesn't go with" the game that it was for: its installer fails over it, or changes
    /// nothing of it.
    DoesNotGoWith,
    /// It goes after another one for the same game, which was not added.
    AfterAnother,
    /// "Is not on the console": the game that it is for, which it names.
    GameMissing,
    /// The game that it is for has a newer version of it.
    Older,
    /// The game that it is for is open.
    GameOpen,
    /// Its installer leaves no game, and may be for one of those on the console.
    ForWhichGame,
    /// "Can't be installed here": its installer leaves no game; or what a recipe
    /// downloads is not what the recipe says, or does not go together.
    NotInstalled,
    /// "Couldn't be read".
    Unreadable,
    /// "Not enough space".
    NotEnoughSpace,
    /// "Couldn't be copied": the console's own storage failed.
    NotCopied,
}

impl From<PackageError> for Reason {
    fn from(error: PackageError) -> Self {
        match error {
            PackageError::Damaged => Self::Damaged,
            PackageError::NeedsNewerBathynomos => Self::NeedsNewerBathynomos,
            PackageError::NotRecognised => Self::NotRecognised,
            PackageError::Encrypted => Self::Encrypted,
            PackageError::Unreadable => Self::Unreadable,
        }
    }
}

/// A file, or the folder of a Windows game, that will not be imported, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotImported {
    pub file: FileName,
    pub reason: Reason,
    /// The title of the game that it was for.
    pub game: Option<String>,
}

impl NotImported {
    pub(crate) fn new(file: FileName, reason: Reason) -> Self {
        Self {
            file,
            reason,
            game: None,
        }
    }
}

impl From<Refused> for NotImported {
    fn from(refused: Refused) -> Self {
        Self::new(refused.file, refused.reason.into())
    }
}

/// What a drive holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DriveContents {
    /// Where its file systems are mounted.
    pub mounts: Vec<PathBuf>,
    /// New games by title, then games already on the console by title. Files of the same
    /// name and size are listed once.
    pub games: Vec<Candidate>,
    /// The recipes, by title.
    pub recipes: Vec<FoundRecipe>,
    /// The addresses of catalogues to add, in their order.
    pub catalogues: BTreeSet<CatalogueAddress>,
    /// The files that hold an engine for developer mode, or the recipe of one, by path. They
    /// are nowhere else in this.
    pub engines: Vec<FoundEngine>,
    /// The system software that the games of this console may need, one for each console.
    pub system_software: Vec<SystemSoftware>,
    /// Packages, game files, folders of Windows games, recipes and addresses that BathynomOS
    /// cannot take.
    pub refused: Vec<NotImported>,
}

impl DriveContents {
    /// The games not yet on the console.
    pub fn new_games(&self) -> impl Iterator<Item = &Candidate> {
        self.games.iter().filter(|game| !game.already_on_console)
    }

    /// The system software not yet on the console.
    pub fn new_system_software(&self) -> impl Iterator<Item = &SystemSoftware> {
        self.system_software
            .iter()
            .filter(|software| !software.already_on_console())
    }

    /// The position of the new game that `title`, an update or an add-on, is for.
    pub fn game_of(&self, title: &Candidate) -> Option<usize> {
        self.games
            .iter()
            .position(|game| title.found.is_for(&game.found))
    }

    /// Whether `candidate` is an update or an add-on whose game is neither on the console nor
    /// on the drive.
    pub fn lacks_its_game(&self, candidate: &Candidate) -> bool {
        candidate.title_kind().is_some()
            && !candidate.already_on_console
            && candidate.goes_into().is_none()
            && self.game_of(candidate).is_none()
    }
}

impl Library {
    /// Lists the games on the drive whose file systems are mounted at `mounts`
    /// that `types` takes, calling `checked` with the number of game files, packages and ZIP
    /// archives examined so far. `None` when `interrupt` was set. Fails only when none of
    /// the mounts can be read; unreadable folders below them are logged and skipped.
    /// Blocks on the drive: call it off the UI thread.
    pub fn scan(
        &self,
        mounts: &[PathBuf],
        types: &GameTypes,
        interrupt: &Interrupt,
        checked: impl FnMut(u64),
    ) -> Result<Option<DriveContents>> {
        let listed: &[&str] = if types.include(SystemId::Native) {
            &[RECIPE_EXTENSION, ENGINE_EXTENSION, SOURCE_EXTENSION]
        } else {
            &[RECIPE_EXTENSION, ENGINE_EXTENSION]
        };
        let search = Search {
            folders: mounts,
            depth: MAX_DEPTH,
            may_be_games: false,
            types,
            installers: self.installers.is_some(),
            system_software: true,
            listed,
            disc_reader: &self.disc_reader,
        };
        let Some(found) = search.run(interrupt, checked)? else {
            return Ok(None);
        };
        let mut examined = found.examined;
        let mut unread = found.unread;
        let mut recipes = Vec::new();
        let mut sources = Vec::new();
        let mut engines = Vec::new();
        for path in found.listed {
            let name = path.to_string_lossy();
            match format::extension_of(&name).as_deref() {
                Some(RECIPE_EXTENSION) => recipes.push(path),
                Some(ENGINE_EXTENSION) => engines.push(path),
                _ => sources.push(path),
            }
        }

        let mut contents = DriveContents {
            mounts: mounts.to_vec(),
            ..DriveContents::default()
        };
        let mut read = Vec::new();
        for path in recipes {
            if interrupt.get().is_some() {
                return Ok(None);
            }
            if read.len() == RECIPES_LIMIT {
                warn!("the drive has too many recipes: the others are left out");
                break;
            }
            if RecipeFile::open(&path).is_ok_and(|file| file.is_of_an_engine()) {
                engines.push(path);
                continue;
            }
            if !types.include(SystemId::Native) {
                continue;
            }
            match self.read_recipe(&path) {
                Ok(found) => read.push(found),
                Err(reason) => {
                    unread |= reason == Reason::Unreadable;
                    contents
                        .refused
                        .push(NotImported::new(FileName::of(&path), reason));
                }
            }
        }
        for path in sources {
            if interrupt.get().is_some() {
                return Ok(None);
            }
            if contents.catalogues.len() == CATALOGUES_LIMIT {
                warn!("the drive has too many catalogues: the others are left out");
                break;
            }
            let reason = match catalogues::read_source(&path) {
                Ok(Some(address)) => {
                    contents.catalogues.insert(address);
                    continue;
                }
                Ok(None) => Reason::NotRecognised,
                Err(error) => {
                    warn!(path = %path.display(), %error, "cannot read the address of a catalogue");
                    unread = true;
                    Reason::Unreadable
                }
            };
            contents
                .refused
                .push(NotImported::new(FileName::of(&path), reason));
        }
        engines.sort();
        if engines.len() > ENGINES_LIMIT {
            warn!("the drive has too many player engines: the others are left out");
            engines.truncate(ENGINES_LIMIT);
        }
        for path in engines {
            if interrupt.get().is_some() {
                return Ok(None);
            }
            let is_recipe = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(RECIPE_EXTENSION));
            let found = if is_recipe {
                self.read_engine_recipe(path)
            } else {
                self.read_engine(path)
            };
            unread |= found.engine == Err(Reason::Unreadable);
            contents.engines.push(found);
        }
        // The list beside one may be newer than the list beside another.
        for found in &mut read {
            found.offer = self.offer_of(found);
        }
        let of_programs = read.iter().map(|found| (&found.recipe).into());
        let of_engines = contents.engines.iter().filter_map(|found| {
            let found = found.recipe.as_ref()?;
            Some(Needs::from(&found.recipe))
        });
        let needs: Vec<_> = of_programs.chain(of_engines).collect();
        let Some(parts) = parts::find_parts(&needs, mounts, interrupt) else {
            return Ok(None);
        };
        let mut parts = parts.into_iter();
        contents.recipes = read
            .into_iter()
            .zip(parts.by_ref())
            .map(|(found, parts)| FoundRecipe { parts, ..found })
            .collect();
        let of_engines = contents
            .engines
            .iter_mut()
            .filter_map(|found| found.recipe.as_mut());
        for (found, parts) in of_engines.zip(parts) {
            found.parts = parts;
        }
        let of_programs = contents.recipes.iter().flat_map(FoundRecipe::brought);
        let of_engines = contents.engines.iter().filter_map(|it| it.recipe.as_ref());
        let of_engines = of_engines.flat_map(|found| found.parts.brought(&found.recipe.downloads));
        let brought: HashSet<_> = of_programs.chain(of_engines).collect();
        examined.retain(|found| !brought.contains(found.path.as_path()));

        // The last file may have ended early.
        if interrupt.get().is_some() {
            return Ok(None);
        }
        // What could not be read may be the start of a removal.
        if unread && interrupt.wait(REMOVAL_REPORTED_WITHIN).is_some() {
            return Ok(None);
        }

        contents.system_software = self.offered_software(found.system_software);

        for mut found in examined {
            let games = found.games.drain(..).map(Candidate::from);
            contents.games.extend(games);
            let refused = found.refused.drain(..).map(NotImported::from);
            contents.refused.extend(refused);
        }

        // Of files with the same name and size, listed once, one with an image beside it
        // is kept.
        contents.games.sort_by_key(|game| !game.has_cover());
        let mut seen = HashSet::new();
        contents.games.retain(|game| {
            let title = game.found.holds.title();
            let title = title.map(|it| (it.file.clone(), it.version, it.contents.clone()));
            seen.insert((game.found.source_key(), title))
        });
        let on_console = self.changeable_games()?;
        for game in &mut contents.games {
            let into = Self::destination(game, &on_console);
            game.already_on_console = if let Some(title) = game.found.holds.title() {
                on_console
                    .iter()
                    .any(|there| Some(there.game.id) == into && has_title(there, title))
            } else {
                let (name, size) = game.found.source_key();
                self.has_source(&name, size, &on_console)?
            };
            if !game.already_on_console {
                game.destination.game = into;
            }
        }
        contents
            .games
            .sort_by_cached_key(|game| (game.already_on_console, game.title().to_lowercase()));
        contents
            .recipes
            .sort_by_cached_key(|found| found.recipe.title.in_language("en").to_lowercase());
        Ok(Some(contents))
    }

    /// Reads a recipe of the drive. One with the ids of BathynomOS's own apps is only taken if it
    /// is, or was, in their list.
    fn read_recipe(&self, path: &Path) -> Result<FoundRecipe, Reason> {
        let read = |path: &Path| {
            FoundRecipe::read(path).map_err(|error| {
                warn!(path = %path.display(), %error, "cannot take a recipe");
                Reason::from(error)
            })
        };
        let found = read(path)?;
        if found.recipe.claim_to_be_bathynomos().is_none() {
            return Ok(found);
        }
        let Some(apps) = self.bathynomos_apps() else {
            return Err(Reason::NotRecognised);
        };
        let mut apps = lock(apps);
        let standing = apps.look_at(path).map_err(|error| {
            warn!(path = %path.display(), %error, "cannot look a recipe up in BathynomOS's list");
            match error {
                ListError::Io(_) => Reason::NotCopied,
                _ => Reason::Unreadable,
            }
        })?;
        match standing {
            // The drive may answer one read otherwise than the next.
            Standing::Listed(kept) => {
                let kept = read(&kept)?;
                if !apps.offers(&kept) {
                    return Err(Reason::NotRecognised);
                }
                Ok(FoundRecipe {
                    path: path.to_owned(),
                    ..kept
                })
            }
            Standing::Outdated => Ok(found),
            Standing::NotBathynomos => Err(Reason::NotRecognised),
        }
    }

    /// What a scan found, by the list of BathynomOS's own apps as it is now; none when that changes
    /// nothing.
    pub fn rechecked(&self, contents: &DriveContents) -> Option<DriveContents> {
        let is_stale = |found: &FoundRecipe| found.offer != self.offer_of(found);
        if !contents.recipes.iter().any(is_stale) {
            return None;
        }
        let mut contents = contents.clone();
        for found in &mut contents.recipes {
            found.offer = self.offer_of(found);
        }
        Some(contents)
    }

    /// What the list of BathynomOS's own apps says of a recipe now.
    pub(crate) fn offer_of(&self, found: &FoundRecipe) -> Offer {
        if !found.recipe.has_ids_of_bathynomos() {
            return Offer::Current;
        }
        let apps = self.bathynomos_apps();
        apps.map_or(Offer::Withdrawn, |apps| lock(apps).offer_of(found))
    }
}

/// Whether `game` has all of `title`, or a newer version of it.
fn has_title(game: &ChangeableGame, title: &Title) -> bool {
    match game.version_of(title) {
        Ok(Some(there)) => matches!(title.over(&there), Effect::Same | Effect::Older),
        Ok(None) => false,
        Err(error) => {
            warn!(game = %game.game.id, %error, "cannot read what was added to a game");
            false
        }
    }
}
