//! The games the shell shows: the games of `bathynomos-library` that an
//! installed engine runs, in title order, then by id, and the history the
//! current profile has of them.
//!
//! The state refers to a game by its index, which never changes while the
//! shell runs: an import adds games after the others, and a game removed, or
//! that no engine runs any more, keeps its index without being listed. The
//! library lists them in title order, by their row.
//!
//! The engines that the player installed are listed here too, since they
//! change with the games they run.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use bathynomos_games::{
    ConsoleButtons, DeclaredConsole, Engine, Engines, GameId, ManifestError, PlayerEngine,
    PlayerEngineError, SystemId,
};
use bathynomos_library::{Game, GameTypes, Place, Play, game_types};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::settings::LibrarySort;

/// An engine that the player installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledEngine {
    pub id: String,
    /// None when its manifest cannot be read or asks for what BathynomOS does not have.
    pub engine: Option<Engine>,
    /// Why it cannot be used.
    pub problem: Option<Unusable>,
}

impl InstalledEngine {
    fn usable(engine: Engine) -> Self {
        Self {
            id: engine.id().to_owned(),
            engine: Some(engine),
            problem: None,
        }
    }

    /// Whether it wants files that the player imports for it, and may run once it has them.
    pub fn takes_files(&self) -> bool {
        let player = self.engine.as_ref().and_then(Engine::player);
        matches!(self.problem, None | Some(Unusable::SameGamesAs(_)))
            && player.is_some_and(|player| player.import_dir().is_some())
    }

    /// The name that its manifest gives, or its id without one.
    pub fn name(&self) -> &str {
        let player = self.engine.as_ref().and_then(Engine::player);
        player.map_or(&self.id, PlayerEngine::name)
    }
}

/// Why an installed engine cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    NeedsNewerBathynomos,
    /// The engine of this name declares the same games.
    SameGamesAs(String),
    /// The journal has what is wrong in its manifest.
    InvalidManifest,
}

impl From<&ManifestError> for Unusable {
    fn from(error: &ManifestError) -> Self {
        match error {
            ManifestError::Player(PlayerEngineError::NeedsNewerBathynomos) => {
                Self::NeedsNewerBathynomos
            }
            ManifestError::SystemClaimedTwice { other, .. }
            | ManifestError::Player(PlayerEngineError::ExtensionDeclaredTwice { other, .. }) => {
                Self::SameGamesAs(other.clone())
            }
            _ => Self::InvalidManifest,
        }
    }
}

/// What the engines in use run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Systems {
    /// The games that the console takes.
    types: GameTypes,
    /// The systems whose engine needs the system software of their console.
    software: Vec<SystemId>,
    /// The buttons of each system whose engine places them.
    buttons: HashMap<SystemId, ConsoleButtons>,
    /// The engines that the player installed, by name; none out of developer mode.
    installed: Vec<InstalledEngine>,
    /// The systems that several engines run.
    shared: Vec<SharedSystem>,
    /// Those that the player's engines in use declare.
    declared: Vec<DeclaredConsole>,
}

/// A system that several engines run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedSystem {
    pub system: SystemId,
    /// The first runs it until the player chooses.
    pub engines: Vec<Runner>,
}

/// An engine that the player may choose for a system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runner {
    /// BathynomOS's own.
    BathynomOS,
    Player {
        id: String,
        name: String,
    },
}

impl Runner {
    fn of(engine: &Engine) -> Self {
        engine
            .player()
            .map_or(Self::BathynomOS, |player| Self::Player {
                id: engine.id().to_owned(),
                name: player.name().to_owned(),
            })
    }

    /// The id of one of the player's.
    pub fn player_id(&self) -> Option<&str> {
        match self {
            Self::BathynomOS => None,
            Self::Player { id, .. } => Some(id),
        }
    }
}

impl Systems {
    /// These systems, which BathynomOS knows, with no buttons.
    pub(crate) fn known(systems: &[SystemId]) -> Self {
        Self {
            types: GameTypes::known(systems),
            ..Self::default()
        }
    }

    /// The same, with these engines of the player installed.
    #[cfg(test)]
    pub(crate) fn with_installed(self, engines: impl IntoIterator<Item = Engine>) -> Self {
        let installed = engines.into_iter().map(InstalledEngine::usable);
        Self {
            installed: installed.collect(),
            ..self
        }
    }

    /// The same, this system run by BathynomOS's own engine and by the first installed.
    #[cfg(test)]
    pub(crate) fn sharing(mut self, system: SystemId) -> Self {
        let engines = self.installed.iter().filter_map(|it| it.engine.as_ref());
        let shared = engines.take(1).map(|engine| SharedSystem {
            system,
            engines: vec![Runner::BathynomOS, Runner::of(engine)],
        });
        self.shared = shared.collect();
        self
    }

    pub fn of(engines: &Engines) -> Self {
        let shared = engines
            .shared_systems()
            .map(|(system, engines)| SharedSystem {
                system,
                engines: engines.into_iter().map(Runner::of).collect(),
            });
        let buttons = engines.systems().filter_map(|system| {
            let buttons = engines.for_system(system)?.buttons(system)?;
            Some((system, buttons.clone()))
        });
        let software = engines.systems().filter(|&system| {
            let engine = engines.for_system(system);
            engine.is_some_and(|engine| engine.needs_system_software(system))
        });
        let player = engines.player_engines();
        let declared = player.engines().iter().filter_map(Engine::player);
        let declared = declared.flat_map(PlayerEngine::systems).cloned();
        let usable = player.engines().iter().cloned();
        let name = |id: &str| {
            let mut engines = player.refused().iter().filter_map(|it| it.engine.as_ref());
            let engine = engines.find(|engine| engine.id() == id)?;
            Some(engine.player()?.name().to_owned())
        };
        let refused = player.refused().iter().filter_map(|refused| {
            let id = refused.player_engine_id()?;
            let problem = match Unusable::from(&refused.error) {
                Unusable::SameGamesAs(id) => Unusable::SameGamesAs(name(&id).unwrap_or(id)),
                problem => problem,
            };
            Some(InstalledEngine {
                id: id.to_owned(),
                engine: refused.engine.clone(),
                problem: Some(problem),
            })
        });
        let mut installed: Vec<_> = usable.map(InstalledEngine::usable).chain(refused).collect();
        installed.sort_by_cached_key(|engine| (folded(engine.name()), engine.id.clone()));
        Self {
            software: software.collect(),
            buttons: buttons.collect(),
            types: game_types(engines),
            installed,
            shared: shared.collect(),
            declared: declared.collect(),
        }
    }

    /// Whether an engine runs `game`.
    pub fn run(&self, game: &Game) -> bool {
        self.types.include(game.system)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    /// Those that are not listed included.
    games: Vec<Game>,
    /// The index of the game at each row.
    rows: Vec<usize>,
    /// The indexes of the games removed since the shell started.
    removed: BTreeSet<usize>,
    systems: Systems,
    /// The systems that this machine lacks something for.
    beyond: Vec<SystemId>,
    /// What the current profile did with each game it played or marked,
    /// listed or not: a game added later has its history here.
    history: HashMap<GameId, Play>,
}

/// Titles that start with no letter come first; the accents of the others count
/// for nothing.
pub fn order_of(title: &str, id: GameId) -> (bool, String, GameId) {
    let title = folded(title);
    (title.starts_with(char::is_alphabetic), title, id)
}

fn title_order(game: &Game) -> (bool, String, GameId) {
    order_of(&game.title, game.id)
}

/// `text` without case or accents, as titles are sorted.
pub fn folded(text: &str) -> String {
    text.nfd()
        .filter(|&character| !is_combining_mark(character))
        .collect::<String>()
        .to_lowercase()
}

/// The letter that a title is sorted under; none for one that starts with no
/// letter.
pub fn initial(title: &str) -> Option<String> {
    let first = folded(title).chars().next()?;
    first
        .is_alphabetic()
        .then(|| first.to_uppercase().collect())
}

impl Library {
    /// `games`, and the current profile's `history` of them.
    pub fn new(mut games: Vec<Game>, history: HashMap<GameId, Play>) -> Self {
        games.sort_by_cached_key(title_order);
        let rows = (0..games.len()).collect();
        Self {
            games,
            rows,
            removed: BTreeSet::new(),
            systems: Systems::known(&SystemId::ALL),
            beyond: Vec::new(),
            history,
        }
    }

    /// The same, listing those that `systems` run.
    pub fn playable(games: Vec<Game>, history: HashMap<GameId, Play>, systems: Systems) -> Self {
        let mut library = Self::new(games, history);
        library.set_systems(systems);
        library
    }

    /// Lists the games that `systems` run from now on. Returns whether the games that the
    /// console takes changed.
    pub fn set_systems(&mut self, systems: Systems) -> bool {
        let before = std::mem::replace(&mut self.systems, systems);
        self.rows = (0..self.games.len())
            .filter(|index| !self.removed.contains(index))
            .filter(|&index| self.systems.run(&self.games[index]))
            .collect();
        self.rows
            .sort_by_cached_key(|&index| title_order(&self.games[index]));
        before.types != self.systems.types
    }

    /// How many games are listed.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Game> {
        self.games.get(index)
    }

    /// The games that the console takes.
    pub fn types(&self) -> &GameTypes {
        &self.systems.types
    }

    /// The engines that the player installed, by name; none out of developer mode.
    pub fn installed_engines(&self) -> &[InstalledEngine] {
        &self.systems.installed
    }

    /// The systems that a game may be of, each with the name that an engine gives it; empty
    /// for one that BathynomOS knows.
    pub fn platforms(&self) -> impl Iterator<Item = (SystemId, &str)> {
        let declared = self.systems.declared.iter();
        let declared = declared.map(|console| (console.system, console.name.as_str()));
        SystemId::ALL
            .into_iter()
            .map(|system| (system, ""))
            .chain(declared)
    }

    /// The name that an engine gives to `system`; empty for one that BathynomOS knows, and for
    /// one that no engine in use declares.
    pub fn platform_name(&self, system: SystemId) -> &str {
        let mut platforms = self.platforms();
        platforms
            .find(|&(platform, _)| platform == system)
            .map_or("", |(_, name)| name)
    }

    /// The systems that several engines run, in developer mode.
    pub fn shared_systems(&self) -> &[SharedSystem] {
        &self.systems.shared
    }

    /// Whether the player's engine `id` can run the game at `index`, in use for it or not.
    pub fn can_be_run_by(&self, index: usize, id: &str) -> bool {
        let engine = self
            .installed_engines()
            .iter()
            .find(|engine| engine.id == id && engine.problem.is_none());
        let systems = engine
            .and_then(|engine| engine.engine.as_ref())
            .map(Engine::systems);
        self.get(index)
            .zip(systems)
            .is_some_and(|(game, systems)| systems.contains(&game.system))
    }

    /// Which systems this machine lacks something for.
    pub fn set_beyond(&mut self, systems: Vec<SystemId>) {
        self.beyond = systems;
    }

    pub fn beyond(&self) -> &[SystemId] {
        &self.beyond
    }

    /// Whether this machine runs the games of `system`, as far as is known.
    pub fn runs(&self, system: SystemId) -> bool {
        !self.beyond.contains(&system)
    }

    /// Whether the games of `system` start only with the system software of their console.
    pub fn needs_system_software(&self, system: SystemId) -> bool {
        self.systems.software.contains(&system)
    }

    /// The current profile's history of the game at `index`.
    pub fn play(&self, index: usize) -> Play {
        self.get(index)
            .and_then(|game| self.history.get(&game.id))
            .copied()
            .unwrap_or_default()
    }

    /// The buttons of the console of the game at `index`, if the engine that
    /// starts it next places them.
    pub fn buttons(&self, index: usize) -> Option<&ConsoleButtons> {
        self.systems.buttons.get(&self.get(index)?.system)
    }

    /// Lists the engines that the player installed as `systems` have them, and leaves the
    /// games.
    pub fn follow_installed(&mut self, systems: &Systems) {
        self.systems.installed.clone_from(&systems.installed);
        self.systems.shared.clone_from(&systems.shared);
    }

    /// The index of a game on the console, listed or not.
    pub fn index_of(&self, id: &GameId) -> Option<usize> {
        let game = self.games.iter().position(|game| game.id == *id)?;
        (!self.removed.contains(&game)).then_some(game)
    }

    /// Lists the game at `index`, which is open, until [`Library::set_systems`]. Returns the
    /// systems to set then, if no engine runs it any more.
    pub fn list_open(&mut self, index: usize) -> Option<Systems> {
        if self.rows.contains(&index) {
            return None;
        }
        self.rows.push(index);
        self.rows
            .sort_by_cached_key(|&index| title_order(&self.games[index]));
        Some(self.systems.clone())
    }

    /// The index of a game that is listed.
    pub fn position(&self, id: &GameId) -> Option<usize> {
        self.rows
            .iter()
            .copied()
            .find(|&index| self.games[index].id == *id)
    }

    /// The indexes of all the games that are listed, for a caller that looks for many.
    pub fn positions(&self) -> HashMap<GameId, usize> {
        let rows = self.rows.iter();
        rows.map(|&index| (self.games[index].id, index)).collect()
    }

    /// The indexes of the games on the console and its drives, those that no engine runs
    /// among them, in title order.
    pub fn kept(&self) -> Vec<usize> {
        let mut games: Vec<_> = (0..self.games.len())
            .filter(|index| !self.removed.contains(index))
            .collect();
        games.sort_by_cached_key(|&index| title_order(&self.games[index]));
        games
    }

    /// The indexes of the games, in title order.
    pub fn rows(&self) -> &[usize] {
        &self.rows
    }

    /// The row of the game at `index`.
    pub fn row(&self, index: usize) -> Option<usize> {
        self.rows.iter().position(|&game| game == index)
    }

    /// Updates a game already listed, which keeps its title: a set of discs
    /// that completes a game changes its files. Returns the game's index if it
    /// is listed.
    pub fn update(&mut self, game: &Game) -> Option<usize> {
        let index = self.position(&game.id)?;
        self.games[index].clone_from(game);
        Some(index)
    }

    /// Whether the console does not keep up with a game from now on.
    pub fn set_slow(&mut self, id: &GameId, slow: bool) {
        if let Some(index) = self.position(id) {
            self.games[index].slow = slow;
        }
    }

    /// Lists a game that is not; its row, returned, moves those after it down. A game
    /// that no engine runs waits for one.
    pub fn add(&mut self, game: Game) -> Option<usize> {
        if self.position(&game.id).is_some() {
            return None;
        }
        let runs = self.systems.run(&game);
        let key = title_order(&game);
        let known = self.games.iter().position(|known| known.id == game.id);
        let index = match known {
            Some(index) => {
                self.games[index] = game;
                self.removed.remove(&index);
                index
            }
            None => {
                self.games.push(game);
                self.games.len() - 1
            }
        };
        runs.then(|| {
            let row = self
                .rows
                .partition_point(|&listed| title_order(&self.games[listed]) < key);
            self.rows.insert(row, index);
            row
        })
    }

    /// The drive of `place` went: its games stay, without their files.
    pub fn put_out_of_reach(&mut self, place: Place) {
        for game in self.games.iter_mut().filter(|game| game.place == place) {
            game.files = None;
        }
    }

    /// The game at `index`, listed or not, is no longer there; returns its id.
    pub fn remove(&mut self, index: usize) -> Option<GameId> {
        let id = self.games.get(index)?.id;
        if !self.removed.insert(index) {
            return None;
        }
        self.rows.retain(|&listed| listed != index);
        Some(id)
    }

    /// Replaces the profile's history of a game; returns the game's index if
    /// it is listed.
    pub fn set_play(&mut self, id: GameId, play: Play) -> Option<usize> {
        self.history.insert(id, play);
        self.position(&id)
    }

    /// Replaces the history of every game by that of another profile.
    pub fn set_history(&mut self, history: HashMap<GameId, Play>) {
        self.history = history;
    }

    /// Every game, the last added first. Equal times keep the library's order.
    pub fn games_by_date_added(&self) -> Vec<usize> {
        let mut games = self.by_date_added();
        games.retain(|&index| !self.games[index].is_app());
        games
    }

    /// The same, with the apps.
    pub fn by_date_added(&self) -> Vec<usize> {
        let mut games = self.rows.clone();
        games.sort_by_key(|&index| Reverse(self.games[index].added));
        games
    }

    /// The games, without the apps, in the order of the library.
    pub fn games(&self) -> Vec<usize> {
        let mut games = self.rows.clone();
        games.retain(|&index| !self.games[index].is_app());
        games
    }

    /// Those of `games`, which are in title order, by `sort`: the greatest
    /// first, and those never played last. Equal ones keep their order.
    pub fn sorted(&self, mut games: Vec<usize>, sort: LibrarySort) -> Vec<usize> {
        match sort {
            LibrarySort::LastPlayed => {
                games.sort_by_key(|&index| Reverse(self.play(index).last_played));
            }
            LibrarySort::Name => {}
            LibrarySort::PlayTime => {
                games.sort_by_key(|&index| Reverse(self.play(index).play_time));
            }
        }
        games
    }

    /// The apps, the last opened first, then those the profile never opened.
    /// Equal times keep the library's order.
    pub fn apps_by_opening(&self) -> Vec<usize> {
        let mut apps = self.rows.clone();
        apps.retain(|&index| self.games[index].is_app());
        apps.sort_by_key(|&index| Reverse(self.play(index).last_played));
        apps
    }

    /// Every game, most recent activity first: its last play or the
    /// time it was added, whichever is later. Equal times keep the library's
    /// order.
    pub fn by_activity(&self) -> Vec<usize> {
        let mut games = self.rows.clone();
        games.sort_by_key(|&index| {
            Reverse(
                self.play(index)
                    .last_played
                    .max(Some(self.games[index].added)),
            )
        });
        games
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use bathynomos_games::{InvalidGameId, SystemId};
    use bathynomos_library::{GameFiles, InstalledProgram, RecipeOrigin};

    use super::*;

    /// A GBA game titled and identified by `index`.
    pub(crate) fn game(index: usize) -> Result<Game, InvalidGameId> {
        Ok(Game {
            id: format!("{index:064x}").parse()?,
            system: SystemId::Gba,
            title: format!("{index:04}"),
            place: Place::Console,
            files: Some(GameFiles {
                content: PathBuf::from(format!("/library/games/{index:04}/game.gba")),
                content_dir: None,
            }),
            installed: false,
            program: None,
            cover: None,
            size: 0,
            added: SystemTime::UNIX_EPOCH,
            slow: false,
        })
    }

    /// A library of `len` games never played, titled and identified by their
    /// index.
    pub(crate) fn library(len: usize) -> Result<Library, InvalidGameId> {
        Ok(Library::new(
            (0..len).map(game).collect::<Result<_, _>>()?,
            HashMap::new(),
        ))
    }

    /// What an app that a drive brought is.
    pub(crate) fn app() -> InstalledProgram {
        InstalledProgram {
            kind: bathynomos_recipe::Kind::App,
            origin: RecipeOrigin::Drive,
            revision: 1,
            touch: false,
        }
    }

    /// A library of `len` apps, all from recipes.
    pub(crate) fn library_of_apps(len: usize) -> Result<Library, InvalidGameId> {
        let mut apps = (0..len).map(game).collect::<Result<Vec<_>, _>>()?;
        for app in &mut apps {
            app.program = Some(self::app());
        }
        Ok(Library::new(apps, HashMap::new()))
    }

    /// A library of `len` games, one of three made for two screens.
    pub(crate) fn library_of_two_platforms(len: usize) -> Result<Library, InvalidGameId> {
        let mut games = (0..len).map(game).collect::<Result<Vec<_>, _>>()?;
        for game in games.iter_mut().step_by(3) {
            game.system = SystemId::Nds;
        }
        Ok(Library::new(games, HashMap::new()))
    }

    /// Windows game `index`, a folder of files.
    pub(crate) fn windows_game(index: usize) -> Result<Game, InvalidGameId> {
        Ok(Game {
            system: SystemId::Pc,
            ..game(index)?
        })
    }

    /// A library of `len` of them.
    pub(crate) fn library_for_windows(len: usize) -> Result<Library, InvalidGameId> {
        let games = (0..len).map(windows_game).collect::<Result<_, _>>()?;
        Ok(Library::new(games, HashMap::new()))
    }

    /// The history of a game last played `seconds` after the epoch.
    pub(crate) fn played(seconds: u64) -> Play {
        Play {
            last_played: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
            ..Play::default()
        }
    }

    /// Game `index`, added `seconds` after the epoch.
    pub(crate) fn added(index: usize, seconds: u64) -> Result<Game, InvalidGameId> {
        Ok(Game {
            added: SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
            ..game(index)?
        })
    }

    /// Game `index`, with another title.
    fn titled(index: usize, title: &str) -> Result<Game, InvalidGameId> {
        Ok(Game {
            title: title.into(),
            ..game(index)?
        })
    }

    #[test]
    fn games_sort_by_title_whatever_the_case() -> Result<(), InvalidGameId> {
        let library = Library::new(
            vec![
                titled(0, "zelda")?,
                titled(1, "Advance Wars")?,
                titled(2, "Metroid")?,
            ],
            HashMap::new(),
        );
        let titles: Vec<_> = (0..library.len())
            .filter_map(|index| library.get(index))
            .map(|game| game.title.as_str())
            .collect();
        assert_eq!(titles, ["Advance Wars", "Metroid", "zelda"]);
        Ok(())
    }

    #[test]
    fn only_games_an_engine_runs_are_shown() -> Result<(), Box<dyn std::error::Error>> {
        let engines = tempfile::tempdir()?;
        std::fs::write(
            engines.path().join("bathynomos-emu.toml"),
            "systems = [\"gba\"]\nexec = [\"/usr/bin/bathynomos-emu\", \"{content}\"]\n",
        )?;
        let nes = Game {
            system: SystemId::Nes,
            ..game(1)?
        };
        let library = Library::playable(
            vec![game(0)?, nes],
            HashMap::new(),
            Systems::of(&Engines::load(engines.path())?),
        );
        assert_eq!(library.len(), 1);
        assert_eq!(library.position(&game(0)?.id), Some(0));
        Ok(())
    }

    /// `len` GBA games of an engine that reads A at the right and B at the
    /// bottom.
    pub(crate) fn library_with_buttons(len: usize) -> Result<Library, Box<dyn std::error::Error>> {
        played_by(
            len,
            "systems = [\"gba\"]\nexec = [\"/usr/bin/bathynomos-emu\", \"{content}\"]\n\
             [buttons.gba.original]\na = \"east\"\nb = \"south\"\n",
        )
    }

    /// `len` games whose engine needs the system software of their console.
    pub(crate) fn library_needing_software(
        len: usize,
    ) -> Result<Library, Box<dyn std::error::Error>> {
        played_by(
            len,
            "systems = [\"gba\"]\nexec = [\"/usr/bin/bathynomos-emu\", \"--system-software\", \
             \"{system_software}\", \"{content}\"]\n",
        )
    }

    /// `len` games with the engine that `manifest` describes.
    fn played_by(len: usize, manifest: &str) -> Result<Library, Box<dyn std::error::Error>> {
        let engines = tempfile::tempdir()?;
        std::fs::write(engines.path().join("bathynomos-emu.toml"), manifest)?;
        let games = (0..len).map(game).collect::<Result<_, _>>()?;
        Ok(Library::playable(
            games,
            HashMap::new(),
            Systems::of(&Engines::load(engines.path())?),
        ))
    }

    #[test]
    fn a_game_has_the_buttons_its_engine_places() -> Result<(), Box<dyn std::error::Error>> {
        let placed = library_with_buttons(1)?;
        assert!(placed.buttons(0).is_some());
        assert_eq!(placed.buttons(1), None);
        assert_eq!(library(1)?.buttons(0), None);
        Ok(())
    }

    #[test]
    fn games_come_by_last_play_or_by_date_added_and_play_keeps_positions()
    -> Result<(), InvalidGameId> {
        let mut library = Library::new(
            vec![game(0)?, added(1, 10)?, game(2)?, added(3, 25)?],
            HashMap::from([(game(0)?.id, played(20)), (game(2)?.id, played(30))]),
        );
        assert_eq!(
            library.by_activity(),
            [2, 3, 0, 1],
            "a game never played counts from the time it was added"
        );
        assert_eq!(library.set_play(game(3)?.id, played(0)), Some(3));
        assert_eq!(library.by_activity(), [2, 3, 0, 1], "imported again");
        assert_eq!(library.set_play(game(1)?.id, played(40)), Some(1));
        assert_eq!(library.play(1), played(40));
        assert_eq!(library.get(1), Some(&added(1, 10)?));
        assert_eq!(library.by_activity(), [1, 2, 3, 0]);
        Ok(())
    }

    #[test]
    fn a_game_removed_keeps_its_index_for_its_return() -> Result<(), InvalidGameId> {
        let mut library = Library::new(
            vec![titled(0, "Advance Wars")?, titled(1, "Zelda")?],
            HashMap::new(),
        );
        let id = game(0)?.id;
        assert_eq!(library.remove(0), Some(id));
        assert_eq!(library.remove(0), None);
        assert_eq!((library.rows(), library.len()), ([1].as_slice(), 1));
        assert_eq!(library.position(&id), None);
        assert_eq!(library.add(titled(0, "Zoo")?), Some(1));
        assert_eq!(library.rows(), [1, 0]);
        Ok(())
    }

    #[test]
    fn the_games_of_a_system_leave_and_return_with_its_engine() -> Result<(), InvalidGameId> {
        let nes = |index, title| {
            Ok::<_, InvalidGameId>(Game {
                system: SystemId::Nes,
                ..titled(index, title)?
            })
        };
        let mut library = Library::new(
            vec![
                titled(0, "Advance Wars")?,
                nes(1, "Metroid")?,
                nes(2, "Zelda")?,
            ],
            HashMap::new(),
        );
        assert_eq!(library.remove(2), Some(game(2)?.id));
        library.set_systems(Systems::known(&[SystemId::Gba]));
        assert_eq!(library.rows(), [0]);
        assert_eq!(library.position(&game(1)?.id), None);
        assert!(library.get(1).is_some(), "its index stays");
        assert_eq!(library.add(nes(3, "Contra")?), None, "nothing runs it yet");
        assert_eq!(library.kept(), [0, 3, 1], "it is there all the same");
        let mut removing = library.clone();
        assert_eq!(removing.remove(1), Some(game(1)?.id));
        assert_eq!(removing.kept(), [0, 3]);

        library.set_systems(Systems::known(&[SystemId::Gba, SystemId::Nes]));
        assert_eq!(library.rows(), [0, 3, 1], "without the game removed");
        Ok(())
    }

    #[test]
    fn a_game_added_takes_its_row_and_leaves_the_indexes() -> Result<(), InvalidGameId> {
        let mut library = Library::new(
            vec![titled(0, "Advance Wars")?, titled(1, "Zelda")?],
            HashMap::new(),
        );
        let new = titled(2, "metroid")?;
        assert_eq!(library.add(new.clone()), Some(1));
        assert_eq!(library.rows(), [0, 2, 1]);
        assert_eq!(library.position(&new.id), Some(2));
        assert_eq!(library.add(new.clone()), None, "listed once");
        assert_eq!(library.len(), 3);
        let completed = Game {
            size: new.size + 1,
            ..new
        };
        assert_eq!(library.update(&completed), Some(2));
        assert_eq!(library.get(2), Some(&completed));
        assert_eq!(library.update(&game(3)?), None, "not listed");
        assert_eq!(library.by_activity(), [0, 2, 1], "equal times: by title");
        Ok(())
    }

    #[test]
    fn a_game_added_has_the_history_the_profile_kept_of_it() -> Result<(), InvalidGameId> {
        let mut library = Library::new(vec![game(0)?], HashMap::from([(game(1)?.id, played(20))]));
        assert_eq!(library.play(0), Play::default());
        assert_eq!(
            library.set_play(game(2)?.id, played(30)),
            None,
            "not listed"
        );
        library.add(game(1)?);
        library.add(game(2)?);
        assert_eq!((library.play(1), library.play(2)), (played(20), played(30)));
        assert_eq!(library.by_activity(), [2, 1, 0]);
        Ok(())
    }

    #[test]
    fn a_title_is_sorted_under_its_first_letter() -> Result<(), InvalidGameId> {
        let sorted = [
            ("1942", None),
            ("«\u{a0}Zone\u{a0}»", None),
            ("advance", Some("A")),
            ("Echo", Some("E")),
            ("Étoile", Some("E")),
            ("Exit", Some("E")),
            ("Zone", Some("Z")),
        ];
        let mut games = Vec::new();
        for (index, (title, letter)) in sorted.into_iter().enumerate() {
            assert_eq!(initial(title).as_deref(), letter, "{title}");
            games.push(Game {
                title: title.to_owned(),
                ..game(sorted.len() - index)?
            });
        }
        games.reverse();
        let library = Library::new(games, HashMap::new());
        let titles: Vec<_> = library
            .rows()
            .iter()
            .filter_map(|&index| library.get(index))
            .map(|game| game.title.as_str())
            .collect();
        assert_eq!(titles, sorted.map(|(title, _)| title));
        Ok(())
    }

    #[test]
    fn games_with_the_same_activity_keep_title_order() -> Result<(), InvalidGameId> {
        assert_eq!(library(3)?.by_activity(), [0, 1, 2]);

        let games = [titled(1, "METROID")?, titled(2, "Metroid")?];
        let mut reversed = games.clone();
        reversed.reverse();
        for listed in [games.clone(), reversed] {
            let library = Library::new(listed.into(), HashMap::new());
            assert_eq!(library.by_activity(), [0, 1]);
            assert_eq!(
                [library.get(0), library.get(1)],
                [Some(&games[0]), Some(&games[1])],
                "titles that differ only in case go by id, however listed"
            );
        }
        Ok(())
    }
}
