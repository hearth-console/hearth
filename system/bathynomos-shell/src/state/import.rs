//! Importing games from a USB drive: the drives and what they hold, the
//! steps of the Import screen, and the copy, which goes on while the screen
//! is closed (`docs/design/content.md`, "Import"). The screen also lists
//! BathynomOS's own apps ("BathynomOS apps").

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use bathynomos_games::{GameId, SystemId};
use bathynomos_library::{
    Candidate, CatalogueAddress, FoundEngine, FoundRecipe, ImportEnd, ImportReport, Interruption,
    NotImported, Offer, Place as GamesPlace, RecipeOrigin, SystemSoftware, TransferId, arrange,
};
use bathynomos_recipe::Recipe;

use super::destination::DestinationPage;
use super::games_drives::DriveFocus;
use super::options::Options;
use super::recipe::{RecipePage, RecipeRow};
use super::settings::{Place as SettingsPlace, SettingsScreen};
use super::transfers::{InstallerDrive, Speed};
use super::{
    Accepts, Act, Confirm, Dialog, Direction, Effect, MenuOver, NoticeKind, Screen, Shell, Slot,
    Subject, step_in,
};
use crate::drives::{Drive, DriveId};
use crate::importer::{Found, Place, Report};
use crate::installers;
use crate::library::Library;
use crate::recipes::{Find, Subject as Wanted};
use crate::storage::Command;

/// One scan of a drive: a drive read again has another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ScanId(pub u32);

/// Reading a drive.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scan {
    Running {
        id: ScanId,
        /// Those examined so far.
        files: u64,
        /// What the scan before this one found, while the drive stays.
        before: Option<Arc<Found>>,
    },
    /// The drive cannot be read.
    Unreadable,
    Ended(Arc<Found>),
}

/// A connected drive.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    drive: Drive,
    scan: Scan,
    /// The engines that its last scan found, which stay listed while it is read again.
    engines: Vec<FoundEngine>,
    /// The result of the scan has yet to be announced.
    announce: bool,
}

impl Scan {
    /// What the last scan that ended found.
    fn last_found(&self) -> Option<&Arc<Found>> {
        match self {
            Self::Running { before, .. } => before.as_ref(),
            Self::Unreadable => None,
            Self::Ended(found) => Some(found),
        }
    }
}

impl Source {
    /// Whether it holds what an import copies.
    fn holds_imports(&self) -> bool {
        matches!(&self.scan, Scan::Ended(found)
            if !found.contents.games.is_empty() || !found.contents.system_software.is_empty())
    }

    /// The addresses of catalogues that it holds.
    fn catalogues(&self) -> impl Iterator<Item = &CatalogueAddress> {
        let found = match &self.scan {
            Scan::Ended(found) => Some(found),
            Scan::Running { .. } | Scan::Unreadable => None,
        };
        found
            .into_iter()
            .flat_map(|found| &found.contents.catalogues)
    }

    /// How many of its games are not on the console yet.
    fn new_games(&self) -> usize {
        match &self.scan {
            Scan::Ended(found) => found.contents.new_games().count(),
            Scan::Running { .. } | Scan::Unreadable => 0,
        }
    }

    /// Whether it holds system software that is not on the console yet.
    fn has_new_software(&self) -> bool {
        matches!(&self.scan, Scan::Ended(found)
            if found.contents.new_system_software().next().is_some())
    }
}

/// What is chosen on a drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Choice {
    /// Positions among the system software found.
    software: BTreeSet<usize>,
    /// Positions among the games found.
    included: BTreeSet<usize>,
    focus: ChoiceFocus,
    /// The game that the player has a find go into, or none for a new one, where they chose.
    pub(super) destinations: BTreeMap<usize, Option<GameId>>,
    /// The list of those it may go into, while it is open.
    pub(super) destination: Option<DestinationPage>,
}

/// Where the focus is while the player chooses games.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceFocus {
    /// The button that imports them.
    Start,
    ManageStorage,
    /// A position among the system software found.
    Software(usize),
    /// A position among the games found, after the system software.
    Game(usize),
    /// A position among the recipes found, after the games.
    Recipe(usize),
    /// A position among the catalogues found, after the recipes.
    Catalogue(usize),
}

/// What was chosen on a drive that is read again since.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chosen {
    drive: DriveId,
    found: Arc<Found>,
    /// The consoles whose system software was.
    software: HashSet<SystemId>,
    /// Positions among the games found.
    games: BTreeSet<usize>,
    /// What the player had the finds go into, by their positions.
    destinations: BTreeMap<usize, Option<GameId>>,
}

impl Chosen {
    /// What the player had the find that `game` is go into, if they did.
    fn destination(&self, game: &Candidate) -> Option<Option<GameId>> {
        let games = &self.found.contents.games;
        self.destinations
            .iter()
            .find(|&(&at, _)| games.get(at).is_some_and(|it| it.is_same_source(game)))
            .map(|(_, &into)| into)
    }

    fn holds(&self, game: &Candidate) -> bool {
        let games = &self.found.contents.games;
        self.games
            .iter()
            .filter_map(|&chosen| games.get(chosen))
            .any(|chosen| chosen.is_same_source(game))
    }
}

/// An import that copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copying {
    drive: DriveId,
    label: Option<String>,
    found: Arc<Found>,
    /// What is copied before the games.
    software: Arc<[SystemSoftware]>,
    /// Positions among the games found, in the order of the import.
    games: Vec<usize>,
    /// The same games, each for the game of the console that it goes into.
    candidates: Arc<[Candidate]>,
    /// What the player had the finds go into, by their positions.
    destinations: BTreeMap<usize, Option<GameId>>,
    /// Where the new ones go.
    place: GamesPlace,
    /// That of what is copied, among the system software and then the games.
    index: usize,
    copied: u64,
    /// Bytes of `copied` that were there when the import started, which took no
    /// time.
    kept: u64,
    total: u64,
    speed: Speed,
    /// The player stopped it: it is about to end.
    stopping: bool,
    /// The drive that the games go to went.
    place_gone: bool,
    /// How many of its games wait for the player, in the transfers.
    held: usize,
    /// How many went into a game of the console.
    added: usize,
    /// The drive connected last when the one it reads went.
    last_before_removal: Option<DriveId>,
}

impl Copying {
    /// The game being copied: its position among those found.
    pub fn game(&self) -> Option<usize> {
        let index = self.index.checked_sub(self.software.len())?;
        self.games.get(index).copied()
    }

    /// Its position, from 0, among the games of the import.
    pub fn index(&self) -> usize {
        self.index.saturating_sub(self.software.len())
    }

    /// The console whose system software is being copied.
    pub fn software(&self) -> Option<SystemId> {
        self.software.get(self.index).map(SystemSoftware::system)
    }

    /// The system software of the import, copied before its games.
    pub fn all_software(&self) -> &Arc<[SystemSoftware]> {
        &self.software
    }

    /// The games of the import: positions among those found.
    pub fn games(&self) -> &[usize] {
        &self.games
    }

    pub fn candidates(&self) -> &Arc<[Candidate]> {
        &self.candidates
    }

    pub fn drive(&self) -> DriveId {
        self.drive
    }

    /// The label of the drive.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Where the games go.
    pub fn place(&self) -> GamesPlace {
        self.place
    }

    /// What the scan that the games were chosen from found.
    pub fn found(&self) -> &Arc<Found> {
        &self.found
    }

    /// Bytes copied, and those of the whole import.
    pub fn progress(&self) -> (u64, u64) {
        (self.copied, self.total)
    }

    fn follow_late(&mut self, now_ms: u64) {
        let done = self.copied.saturating_sub(self.kept);
        self.speed.follow_late(now_ms, done);
    }

    pub fn speed(&self) -> &Speed {
        &self.speed
    }
}

/// How an import ended, for the screen that says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum End {
    /// Every game was handled, or the player stopped.
    Done,
    DriveRemoved,
    /// The drive that the games went to was removed.
    PlaceRemoved,
    StorageFull,
}

/// An import that ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    drive: DriveId,
    /// Where the games went.
    place: GamesPlace,
    end: End,
    /// The consoles whose system software was imported.
    software: usize,
    /// Those whose system software was there already.
    software_there: usize,
    /// Those that went into a game of the console included.
    imported: usize,
    /// The games of the console that changed, when nothing else was imported.
    updated: usize,
    already_on_console: usize,
    held: usize,
    /// The games of the import.
    games: usize,
    not_imported: Arc<[NotImported]>,
    /// The first line of the list that shows.
    first_line: usize,
    /// The drive connected last when that of the import went, or when the
    /// import ended.
    last_drive: DriveId,
    /// Whether the row that makes room has the focus, rather than the button.
    manages_storage: bool,
    /// Whether the player removed a game since.
    made_room: bool,
}

impl Outcome {
    /// `last_drive` is the drive connected last.
    fn new(copying: &Copying, report: ImportReport, last_drive: DriveId) -> Self {
        let end = match report.end {
            ImportEnd::Completed | ImportEnd::Interrupted(Interruption::Stopped) => End::Done,
            ImportEnd::Interrupted(Interruption::DriveRemoved) if copying.place_gone => {
                End::PlaceRemoved
            }
            ImportEnd::Interrupted(Interruption::DriveRemoved) => End::DriveRemoved,
            ImportEnd::StorageFull => End::StorageFull,
        };
        let mut not_imported = report.not_imported;
        not_imported.extend(copying.found.contents.refused.iter().cloned());
        Self {
            drive: copying.drive,
            place: copying.place,
            end,
            software: report.system_software,
            software_there: report.system_software_there,
            imported: report.imported.len() + copying.added,
            updated: if report.imported.is_empty() {
                report.updated.len()
            } else {
                0
            },
            already_on_console: report.already_on_console,
            held: copying.held,
            games: copying.games.len(),
            not_imported: not_imported.into(),
            first_line: 0,
            last_drive: copying.last_before_removal.unwrap_or(last_drive),
            manages_storage: true,
            made_room: false,
        }
    }

    /// The drive the games came from.
    #[cfg(test)]
    pub(super) fn drive(&self) -> DriveId {
        self.drive
    }

    /// Whether the drive that the games went to was removed.
    pub fn lost_its_place(&self) -> bool {
        self.end == End::PlaceRemoved
    }

    /// The consoles whose system software was imported.
    pub fn software(&self) -> usize {
        self.software
    }

    /// Those whose system software was there already.
    pub fn software_there(&self) -> usize {
        self.software_there
    }

    pub fn imported(&self) -> usize {
        self.imported
    }

    pub fn updated(&self) -> usize {
        self.updated
    }

    pub fn already_on_console(&self) -> usize {
        self.already_on_console
    }

    /// The games that wait for the player, in the transfers.
    pub fn held(&self) -> usize {
        self.held
    }

    pub fn games(&self) -> usize {
        self.games
    }

    /// Whether nothing is to be told but the games that wait for the player.
    fn is_only_held(&self) -> bool {
        self.held > 0 && self.imported == 0 && self.not_imported.is_empty()
    }

    /// What tells of an import that left `not_imported` games out.
    fn finished(&self, not_imported: usize) -> NoticeKind {
        if self.games == 0 {
            self.software_finished()
        } else if self.updated > 0 {
            NoticeKind::GamesUpdated {
                updated: self.updated,
                not_imported,
            }
        } else {
            NoticeKind::ImportFinished {
                imported: self.imported,
                not_imported,
            }
        }
    }

    /// The same, of an import without a game.
    fn software_finished(&self) -> NoticeKind {
        match self.software + self.software_there {
            0 => NoticeKind::SystemSoftwareNotImported,
            _ => NoticeKind::SystemSoftwareImported,
        }
    }

    /// The files that were not imported, and why.
    pub fn not_imported(&self) -> &Arc<[NotImported]> {
        &self.not_imported
    }

    pub fn first_line(&self) -> usize {
        self.first_line
    }
}

/// Where the Import screen is; what a drive holds decides what
/// [`Step::Drive`] shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    NoDrive,
    SeveralDrives {
        focus: DriveId,
    },
    Drive {
        id: DriveId,
        choice: Choice,
    },
    /// BathynomOS's own apps, with the position of the focused one.
    BathynomosApps {
        focus: usize,
    },
    Copy,
    Ended(Outcome),
}

/// What the Import screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImportStep {
    NoDrive,
    Reading,
    Unreadable,
    NothingFound,
    SeveralDrives,
    Choose,
    /// The list of BathynomOS's own apps.
    BathynomosApps,
    Copy,
    Done,
    DriveRemoved,
    StorageFull,
    /// The help on preparing a drive, over the step that opened it.
    Help,
    /// The page of a recipe, and the list of what can be supplied for one of its
    /// files, over Choose or the list of BathynomOS's own apps.
    Recipe,
    RecipeFile,
    /// The list of the games that a find may go into, over Choose.
    Destination,
}

/// What A does on the Import screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ImportAccept {
    Help,
    /// Reads the drive.
    Drive(DriveId),
    /// Copies the games chosen, or says why it cannot.
    Start,
    /// Opens the games of the place that is full.
    ManageStorage,
    /// Includes the system software of a console, or leaves it out.
    ToggleSoftware(usize),
    /// Includes the game, or leaves it out.
    Toggle(usize),
    /// Opens the page of the recipe at this position.
    Recipe(usize),
    /// Shows the catalogue at this position among the others.
    Catalogue(usize),
    /// An element of that page, or what can be supplied for its file.
    RecipeRow(RecipeRow),
    Supply(usize),
    /// Has the find go into this element of the list of games.
    Destination(usize),
    /// Asks whether to stop the copy.
    Stop,
    /// Closes the screen, whose import has ended.
    Finish,
}

#[derive(Debug, Clone, Default)]
pub struct Import {
    /// In the order they were connected.
    drives: Vec<Source>,
    /// BathynomOS's own apps, those whose recipe the console has; none while their list has none.
    bathynomos_apps: Option<Arc<Found>>,
    copying: Option<Copying>,
    /// While the screen is open.
    step: Option<Step>,
    /// The game whose page opened the screen, for the system software it needs.
    opener: Option<GameId>,
    /// Whether the help shows over the step.
    help: bool,
    /// What stays chosen on the drive that is read again.
    chosen: Option<Chosen>,
    /// The page of a recipe, while it shows over the step.
    pub(super) recipe: Option<RecipePage>,
    /// How many looks at what the console has for a recipe were asked for.
    pub(super) looks: u64,
    /// The transfer whose recipe is read, for its page to open.
    pub(super) reading_kept: Option<(ScanId, TransferId)>,
    /// The lines of a list that the view shows at once.
    visible_lines: usize,
    /// The last scan asked for.
    last_scan: ScanId,
    /// The games that are leaving the console. The drives wait for them to be
    /// gone, to be read only once.
    removing: HashSet<GameId>,
}

impl Import {
    /// Follows a copy that tells nothing.
    pub(super) fn follow_late_copy(&mut self, now_ms: u64) {
        if let Some(copying) = &mut self.copying {
            copying.follow_late(now_ms);
        }
    }

    /// A scan of `drive`, which takes the place of any before, and what asks
    /// for it, unless it waits.
    fn scan(&mut self, drive: &Drive, before: Option<Arc<Found>>) -> (Scan, Option<Effect>) {
        let id = self.next_scan();
        let effect = Effect::ScanDrive {
            drive: drive.id,
            scan: id,
            mounts: drive.mounts.clone(),
        };
        let effect = self.removing.is_empty().then_some(effect);
        let scan = Scan::Running {
            id,
            files: 0,
            before,
        };
        (scan, effect)
    }

    /// Whether this game is leaving the console.
    pub(super) fn removes(&self, id: &GameId) -> bool {
        self.removing.contains(id)
    }

    /// Whether games are leaving the console.
    pub(super) fn removes_games(&self) -> bool {
        !self.removing.is_empty()
    }

    pub(super) fn next_scan(&mut self) -> ScanId {
        self.last_scan.0 += 1;
        self.last_scan
    }

    /// The scan of `drive` under way.
    #[cfg(test)]
    pub(super) fn running_scan(&self, drive: DriveId) -> Option<ScanId> {
        match self.source(drive)?.scan {
            Scan::Running { id, .. } => Some(id),
            Scan::Unreadable | Scan::Ended(_) => None,
        }
    }

    /// The scan of `drive` under way, if it is `scan`: a report of an
    /// earlier one no longer counts.
    fn running(&mut self, drive: DriveId, scan: ScanId) -> Option<&mut Source> {
        self.source_mut(drive)
            .filter(|source| matches!(source.scan, Scan::Running { id, .. } if id == scan))
    }

    /// What the connected drives hold, as far as they are read.
    pub(super) fn found_on_drives(&self) -> Vec<Arc<Found>> {
        let found = self.drives.iter().filter_map(|source| match &source.scan {
            Scan::Ended(found) => Some(Arc::clone(found)),
            Scan::Running { .. } | Scan::Unreadable => None,
        });
        found.collect()
    }

    fn source(&self, id: DriveId) -> Option<&Source> {
        self.drives.iter().find(|source| source.drive.id == id)
    }

    fn source_mut(&mut self, id: DriveId) -> Option<&mut Source> {
        self.drives.iter_mut().find(|source| source.drive.id == id)
    }

    /// The step that the drives, or the copy under way, lead to.
    fn opening(&self, library: &Library) -> Step {
        if self.copying.is_some() {
            return Step::Copy;
        }
        match self.drives.as_slice() {
            [] => Step::NoDrive,
            [only] => self.reading(only.drive.id, library),
            [first, ..] => Step::SeveralDrives {
                focus: first.drive.id,
            },
        }
    }

    /// The step of a drive. Every new game on it that the console runs is chosen at
    /// first, and those that were chosen once it is read again.
    fn reading(&self, id: DriveId, library: &Library) -> Step {
        let chosen = self.chosen.as_ref().filter(|chosen| chosen.drive == id);
        let included = match self.source(id).map(|source| &source.scan) {
            Some(Scan::Ended(found)) => found
                .contents
                .games
                .iter()
                .enumerate()
                .filter(|(_, game)| !game.already_on_console())
                .filter(|(_, game)| {
                    chosen.map_or_else(
                        || library.runs(game.system()) && !found.contents.lacks_its_game(game),
                        |chosen| chosen.holds(game),
                    )
                })
                .map(|(index, _)| index)
                .collect(),
            _ => BTreeSet::new(),
        };
        let software = match self.source(id).map(|source| &source.scan) {
            Some(Scan::Ended(found)) => (found.contents.system_software.iter().enumerate())
                .filter(|(_, software)| !software.already_on_console())
                .filter(|(_, software)| {
                    chosen.is_none_or(|chosen| chosen.software.contains(&software.system()))
                })
                .map(|(index, _)| index)
                .collect(),
            _ => BTreeSet::new(),
        };
        let destinations = match (chosen, self.source(id).map(|source| &source.scan)) {
            (Some(chosen), Some(Scan::Ended(found))) => (found.contents.games.iter().enumerate())
                .filter_map(|(index, game)| Some((index, chosen.destination(game)?)))
                // The player may have removed that game to make room.
                .filter(|(_, into)| into.is_none_or(|id| library.position(&id).is_some()))
                .collect(),
            _ => BTreeMap::new(),
        };
        Step::Drive {
            id,
            choice: Choice {
                software,
                included,
                focus: self.first_focus(id),
                destinations,
                destination: None,
            },
        }
    }

    /// The focus on a drive just read: on the button when it has something new to import, then
    /// on what else the drive brings.
    fn first_focus(&self, id: DriveId) -> ChoiceFocus {
        match self.source(id).map(|source| {
            (
                source.new_games() > 0 || source.has_new_software(),
                &source.scan,
            )
        }) {
            Some((false, Scan::Ended(found))) => {
                if !found.contents.recipes.is_empty() {
                    ChoiceFocus::Recipe(0)
                } else if !found.contents.catalogues.is_empty() {
                    ChoiceFocus::Catalogue(0)
                } else {
                    ChoiceFocus::Start
                }
            }
            _ => ChoiceFocus::Start,
        }
    }

    /// The recipe that a transfer asks for, on the connected drive that has it.
    pub(super) fn find_recipe(&self, subject: &Wanted) -> Option<(DriveId, Find)> {
        self.drives.iter().find_map(|source| {
            let Scan::Ended(found) = &source.scan else {
                return None;
            };
            let mut recipes = found.contents.recipes.iter();
            let position =
                recipes.position(|found| subject.is_in(found) && found.origin == subject.origin)?;
            let found = Arc::clone(found);
            Some((source.drive.id, Find { found, position }))
        })
    }

    /// The installer that `subject` describes, on a connected drive, read again or not.
    pub(super) fn find_installer(
        &self,
        subject: &installers::Subject,
    ) -> Option<(DriveId, &Candidate)> {
        self.drives.iter().find_map(|source| {
            let found = source.scan.last_found()?;
            let mut games = found.contents.games.iter();
            Some((source.drive.id, games.find(|game| subject.is_of(game))?))
        })
    }

    /// What the screen shows; none while it is closed.
    pub fn step(&self) -> Option<ImportStep> {
        if self.help {
            return Some(ImportStep::Help);
        }
        if let Some(page) = &self.recipe {
            return Some(match page.choosing() {
                Some(_) => ImportStep::RecipeFile,
                None => ImportStep::Recipe,
            });
        }
        if self.destination().is_some() {
            return Some(ImportStep::Destination);
        }
        Some(match self.step.as_ref()? {
            Step::NoDrive => ImportStep::NoDrive,
            Step::SeveralDrives { .. } => ImportStep::SeveralDrives,
            Step::Drive { id, .. } => match self.source(*id).map(|source| &source.scan) {
                Some(Scan::Running { .. }) | None => ImportStep::Reading,
                Some(Scan::Unreadable) => ImportStep::Unreadable,
                Some(Scan::Ended(found)) if !found.holds_something() => ImportStep::NothingFound,
                Some(Scan::Ended(_)) => ImportStep::Choose,
            },
            Step::BathynomosApps { .. } => ImportStep::BathynomosApps,
            Step::Copy => ImportStep::Copy,
            Step::Ended(outcome) => match outcome.end {
                End::Done | End::PlaceRemoved => ImportStep::Done,
                End::DriveRemoved => ImportStep::DriveRemoved,
                End::StorageFull => ImportStep::StorageFull,
            },
        })
    }

    /// The connected drives, in the order they were connected.
    pub fn drives(&self) -> impl ExactSizeIterator<Item = &Drive> {
        self.drives.iter().map(|source| &source.drive)
    }

    /// The engines on the connected drives, with their drives.
    pub fn engines(&self) -> impl Iterator<Item = (DriveId, &FoundEngine)> {
        self.drives.iter().flat_map(|source| {
            let id = source.drive.id;
            source.engines.iter().map(move |engine| (id, engine))
        })
    }

    /// Whether a drive is being read.
    pub fn reads(&self) -> bool {
        let mut scans = self.drives.iter().map(|source| &source.scan);
        scans.any(|scan| matches!(scan, Scan::Running { .. }))
    }

    /// The position of the focused drive, of several.
    pub fn focused_drive(&self) -> Option<usize> {
        let Some(Step::SeveralDrives { focus }) = &self.step else {
            return None;
        };
        self.drives().position(|drive| drive.id == *focus)
    }

    /// The drive the screen reads.
    fn read(&self) -> Option<&Source> {
        match &self.step {
            Some(Step::Drive { id, .. }) => self.source(*id),
            _ => None,
        }
    }

    pub fn drive(&self) -> Option<&Drive> {
        self.read().map(|source| &source.drive)
    }

    /// How many games not yet on the console the drives hold.
    pub fn new_games(&self) -> usize {
        self.drives.iter().map(Source::new_games).sum()
    }

    /// Whether the drives hold system software that is not on the console yet.
    pub fn has_new_software(&self) -> bool {
        self.copying.is_none() && self.drives.iter().any(Source::has_new_software)
    }

    /// How many games not yet on the console they hold, once no drive is being read; none
    /// when no drive could be read, nor while an import takes some of them.
    pub fn counted_new_games(&self) -> Option<usize> {
        let scans = || self.drives.iter().map(|source| &source.scan);
        let known = scans().any(|scan| matches!(scan, Scan::Ended(_)))
            && !scans().any(|scan| matches!(scan, Scan::Running { .. }));
        (known && self.copying.is_none()).then(|| self.new_games())
    }

    /// The files examined so far on the drive being read.
    pub fn files_checked(&self) -> u64 {
        match self.read().map(|source| &source.scan) {
            Some(Scan::Running { files, .. }) => *files,
            _ => 0,
        }
    }

    /// What the scan of the drive found, or BathynomOS's own apps in their list.
    pub fn found(&self) -> Option<&Arc<Found>> {
        if let Some(Step::BathynomosApps { .. }) = self.step {
            return self.bathynomos_apps.as_ref();
        }
        match &self.read()?.scan {
            Scan::Ended(found) => Some(found),
            Scan::Running { .. } | Scan::Unreadable => None,
        }
    }

    pub(super) fn games(&self) -> &[Candidate] {
        self.found().map_or(&[], |found| &found.contents.games)
    }

    pub(super) fn choice(&self) -> Option<&Choice> {
        match &self.step {
            Some(Step::Drive { choice, .. }) => Some(choice),
            _ => None,
        }
    }

    pub(super) fn choice_mut(&mut self) -> Option<&mut Choice> {
        match &mut self.step {
            Some(Step::Drive { choice, .. }) => Some(choice),
            _ => None,
        }
    }

    /// The system software on the drive that the screen shows.
    fn software(&self) -> &[SystemSoftware] {
        self.found()
            .map_or(&[], |found| &found.contents.system_software)
    }

    pub fn includes_software(&self, software: usize) -> bool {
        self.choice()
            .is_some_and(|choice| choice.software.contains(&software))
    }

    pub fn is_included(&self, game: usize) -> bool {
        self.choice()
            .is_some_and(|choice| choice.included.contains(&game))
    }

    /// The focus of the choice; none on another step.
    fn choice_focus(&self) -> Option<ChoiceFocus> {
        Some(self.choice()?.focus)
    }

    /// The focused system software of the choice.
    pub fn focused_software(&self) -> Option<usize> {
        match self.choice_focus()? {
            ChoiceFocus::Software(software) => Some(software),
            _ => None,
        }
    }

    /// The focused game of the choice.
    pub fn focused_game(&self) -> Option<usize> {
        match self.choice_focus()? {
            ChoiceFocus::Game(game) => Some(game),
            _ => None,
        }
    }

    /// The focused recipe.
    pub fn focused_recipe(&self) -> Option<usize> {
        if let Some(Step::BathynomosApps { focus }) = self.step {
            let apps = &self.bathynomos_apps.as_ref()?.contents.recipes;
            return Some(focus).filter(|focus| *focus < apps.len());
        }
        match self.choice_focus()? {
            ChoiceFocus::Recipe(recipe) => Some(recipe),
            _ => None,
        }
    }

    /// The focused catalogue that a drive gives the address of.
    pub fn focused_source(&self) -> Option<usize> {
        match self.choice_focus()? {
            ChoiceFocus::Catalogue(catalogue) => Some(catalogue),
            _ => None,
        }
    }

    fn recipes(&self) -> usize {
        self.found().map_or(0, |found| found.contents.recipes.len())
    }

    /// The addresses of catalogues on the drives that were read.
    pub(super) fn sources(&self) -> impl Iterator<Item = &CatalogueAddress> {
        self.drives.iter().flat_map(Source::catalogues)
    }

    /// Whether the row that makes room has the focus.
    pub fn storage_focused(&self) -> bool {
        match &self.step {
            Some(Step::Drive { choice, .. }) => choice.focus == ChoiceFocus::ManageStorage,
            Some(Step::Ended(outcome)) => {
                outcome.end == End::StorageFull && outcome.manages_storage
            }
            _ => false,
        }
    }

    /// The row that makes room goes: the button takes its focus.
    fn hide_storage(&mut self) {
        match &mut self.step {
            Some(Step::Drive { choice, .. }) if choice.focus == ChoiceFocus::ManageStorage => {
                choice.focus = ChoiceFocus::Start;
            }
            Some(Step::Ended(outcome)) => outcome.manages_storage = false,
            _ => {}
        }
    }

    /// Keeps what is chosen for when its drive has been read again.
    fn keep_chosen(&mut self) {
        if let (Some(Step::Drive { id, choice }), Some(found)) = (&self.step, self.found()) {
            self.chosen = Some(Chosen {
                drive: *id,
                found: Arc::clone(found),
                software: (self.selected_software().iter())
                    .map(SystemSoftware::system)
                    .collect(),
                games: choice.included.clone(),
                destinations: choice.destinations.clone(),
            });
        }
    }

    /// How many games are chosen, and the bytes of all that is.
    pub fn selection(&self) -> (usize, u64) {
        let games = self.games();
        let software: u64 = self
            .selected_software()
            .iter()
            .map(SystemSoftware::size)
            .sum();
        self.choice().map_or((0, 0), |choice| {
            let sizes = choice.included.iter().filter_map(|&game| games.get(game));
            let bytes = sizes
                .map(Candidate::size)
                .fold(software, u64::saturating_add);
            (choice.included.len(), bytes)
        })
    }

    /// The system software chosen.
    pub fn selected_software(&self) -> Vec<SystemSoftware> {
        let software = self.software();
        let chosen = self.choice().into_iter().flat_map(|it| &it.software);
        chosen.filter_map(|&at| software.get(at).cloned()).collect()
    }

    /// The drive that the import copies to went.
    pub(super) fn place_goes(&mut self) {
        if let Some(copying) = &mut self.copying {
            copying.place_gone = true;
        }
    }

    /// Whether an import copies new games to `place`.
    pub(super) fn copies_to(&self, place: GamesPlace) -> bool {
        self.copying().is_some_and(|copying| copying.place == place)
    }

    /// The import that copies, whether its screen is open or not.
    pub fn copying(&self) -> Option<&Copying> {
        self.copying.as_ref()
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        match &self.step {
            Some(Step::Ended(outcome)) => Some(outcome),
            _ => None,
        }
    }

    pub(super) fn accepts(&self) -> Option<ImportAccept> {
        Some(match self.step()? {
            ImportStep::NoDrive | ImportStep::Unreadable | ImportStep::NothingFound => {
                ImportAccept::Help
            }
            ImportStep::Reading | ImportStep::Help => return None,
            ImportStep::Recipe => ImportAccept::RecipeRow(self.recipe.as_ref()?.focus()?),
            ImportStep::RecipeFile => ImportAccept::Supply(self.recipe.as_ref()?.choosing()?.1),
            ImportStep::Destination => ImportAccept::Destination(self.destination()?.focus()),
            ImportStep::SeveralDrives => match self.step {
                Some(Step::SeveralDrives { focus }) => ImportAccept::Drive(focus),
                _ => return None,
            },
            ImportStep::BathynomosApps => ImportAccept::Recipe(self.focused_recipe()?),
            ImportStep::Choose => match self.choice_focus()? {
                ChoiceFocus::Start => ImportAccept::Start,
                ChoiceFocus::ManageStorage => ImportAccept::ManageStorage,
                ChoiceFocus::Software(software) => ImportAccept::ToggleSoftware(software),
                ChoiceFocus::Game(game) => ImportAccept::Toggle(game),
                ChoiceFocus::Recipe(recipe) => ImportAccept::Recipe(recipe),
                ChoiceFocus::Catalogue(catalogue) => ImportAccept::Catalogue(catalogue),
            },
            ImportStep::Copy if self.copying.as_ref().is_some_and(|copy| copy.stopping) => {
                return None;
            }
            ImportStep::Copy => ImportAccept::Stop,
            ImportStep::StorageFull if self.storage_focused() => ImportAccept::ManageStorage,
            ImportStep::Done | ImportStep::DriveRemoved | ImportStep::StorageFull => {
                ImportAccept::Finish
            }
        })
    }

    /// Moves the focus, or the list; false at an edge. `manages` tells whether the
    /// row that makes room shows.
    fn move_focus(&mut self, direction: Direction, manages: bool) -> bool {
        if self.help || !matches!(direction, Direction::Up | Direction::Down) {
            return false;
        }
        let ids: Vec<_> = self.drives().map(|drive| drive.id).collect();
        let software = self.software().len();
        let games = self.games().len();
        let recipes = self.recipes();
        let sources = self.read().map_or(0, |source| source.catalogues().count());
        // A drive with nothing to copy has no button.
        let mut choices = Vec::from_iter((software + games > 0).then_some(ChoiceFocus::Start));
        choices.extend(manages.then_some(ChoiceFocus::ManageStorage));
        choices.extend((0..software).map(ChoiceFocus::Software));
        choices.extend((0..games).map(ChoiceFocus::Game));
        choices.extend((0..recipes).map(ChoiceFocus::Recipe));
        choices.extend((0..sources).map(ChoiceFocus::Catalogue));
        let visible = self.visible_lines.max(1);
        match &mut self.step {
            Some(Step::SeveralDrives { focus }) => step_in(&ids, Some(*focus), direction)
                .inspect(|&drive| *focus = drive)
                .is_some(),
            Some(Step::Drive { choice, .. }) => step_in(&choices, Some(choice.focus), direction)
                .inspect(|&focus| choice.focus = focus)
                .is_some(),
            Some(Step::Ended(outcome)) if outcome.end == End::StorageFull && manages => {
                let rows = [true, false];
                step_in(&rows, Some(outcome.manages_storage), direction)
                    .inspect(|&focused| outcome.manages_storage = focused)
                    .is_some()
            }
            Some(Step::BathynomosApps { focus }) => {
                let all: Vec<_> = (0..recipes).collect();
                step_in(&all, Some(*focus), direction)
                    .inspect(|&app| *focus = app)
                    .is_some()
            }
            Some(Step::Ended(outcome)) if outcome.end == End::Done => {
                let last = outcome.not_imported.len().saturating_sub(visible);
                let next = match direction {
                    Direction::Up => outcome.first_line.checked_sub(1),
                    _ => Some(outcome.first_line + 1).filter(|&line| line <= last),
                };
                next.inspect(|&line| outcome.first_line = line).is_some()
            }
            Some(Step::NoDrive | Step::Copy | Step::Ended(_)) | None => false,
        }
    }

    /// Whether the step on screen already shows what a drive brings.
    fn shows(&self, id: DriveId) -> bool {
        match &self.step {
            Some(Step::NoDrive | Step::SeveralDrives { .. }) => true,
            Some(Step::Drive { id: shown, .. }) => *shown == id,
            Some(Step::BathynomosApps { .. } | Step::Copy | Step::Ended(_)) | None => false,
        }
    }

    /// Whether the console offers apps of BathynomOS's own.
    pub fn has_bathynomos_apps(&self) -> bool {
        self.bathynomos_apps.is_some()
    }

    /// BathynomOS's own apps in the list that the console has.
    pub(super) fn bathynomos_apps(&self) -> &[FoundRecipe] {
        let found = self.bathynomos_apps.as_ref();
        found.map_or(&[], |found| &found.contents.recipes)
    }

    /// Whether the step is their list.
    pub(super) fn shows_bathynomos_apps(&self) -> bool {
        matches!(self.step, Some(Step::BathynomosApps { .. }))
    }

    pub(super) fn set_visible_lines(&mut self, lines: usize) {
        self.visible_lines = lines;
        if let Some(Step::Ended(outcome)) = &mut self.step {
            let last = outcome.not_imported.len().saturating_sub(lines.max(1));
            outcome.first_line = outcome.first_line.min(last);
        }
    }

    pub(super) fn close(&mut self) {
        self.step = None;
        self.opener = None;
        self.help = false;
        self.chosen = None;
        self.recipe = None;
    }
}

impl Shell {
    pub fn import(&self) -> &Import {
        &self.import
    }

    /// Whether the Import screen shows, under quick access or not.
    pub fn import_open(&self) -> bool {
        matches!(
            self.screen,
            Screen::Import { .. }
                | Screen::QuickAccess {
                    over: MenuOver::Import { .. },
                    ..
                }
        )
    }

    /// Whether the import that copies has something for `place`.
    pub(super) fn import_writes_to(&self, place: GamesPlace) -> bool {
        self.import.copying().is_some_and(|copying| {
            let mut candidates = copying.candidates.iter();
            copying.place == place
                || candidates.any(|candidate| self.place_of(candidate.goes_into()) == Some(place))
        })
    }

    /// Where a game of the console is.
    pub(super) fn place_of(&self, game: Option<&GameId>) -> Option<GamesPlace> {
        let game = self.library.position(game?)?;
        Some(self.library.get(game)?.place)
    }

    /// Bytes that the games chosen take where they go, and those free there once known: at
    /// the first place that they do not fit, or else where new games go.
    pub fn selection_room(&self) -> (u64, Option<u64>) {
        let new_games = self.new_games_place();
        let mut needed = BTreeMap::from([(new_games, 0u64)]);
        for software in self.import.selected_software() {
            *needed.entry(GamesPlace::Console).or_default() += software.size();
        }
        let included = self.import.choice().map(|choice| &choice.included);
        for &game in included.into_iter().flatten() {
            let into = self.import.goes_into(game);
            let place = self.place_of(into.as_ref()).unwrap_or(new_games);
            // What a folder shares with the game is not written again: only the import
            // knows how much that is.
            let size = (self.import.games().get(game))
                .filter(|candidate| into.is_none() || !candidate.is_folder())
                .map_or(0, Candidate::size);
            let needed = needed.entry(place).or_default();
            *needed = needed.saturating_add(size);
        }
        let needed_by_new = needed.get(&new_games).copied().unwrap_or_default();
        let mut places = needed
            .iter()
            .map(|(&place, &bytes)| (bytes, self.free_in(place)));
        places
            .find(|(bytes, free)| free.is_some_and(|free| *bytes > free))
            .unwrap_or_else(|| (needed_by_new, self.free_in(new_games)))
    }

    /// Whether the games chosen fit where they go; the import itself has the last word.
    pub fn selection_fits(&self) -> bool {
        let (needed, free) = self.selection_room();
        free.is_none_or(|free| needed <= free)
    }

    /// Where the games of the step on screen go, or went.
    pub(super) fn import_place(&self) -> GamesPlace {
        match (&self.import.step, &self.import.copying) {
            (Some(Step::Ended(outcome)), _) => outcome.place,
            (Some(Step::Copy), Some(copying)) => copying.place,
            _ => self.new_games_place(),
        }
    }

    /// Whether the row that makes room for the games shows: only for a place whose
    /// games can be removed.
    pub fn import_manages_storage(&self) -> bool {
        let lacks_room = match self.import.step() {
            Some(ImportStep::Choose) => !self.selection_fits(),
            Some(ImportStep::StorageFull) => true,
            _ => false,
        };
        let place = self.import_place();
        let connected = match place {
            GamesPlace::Console => true,
            GamesPlace::Drive(id) => self.drive_connected(id),
        };
        lacks_room && connected && !self.games_in(place).is_empty()
    }

    /// Whether the games of a place show in Settings in place of the import that
    /// lacks room, under quick access or not.
    pub fn makes_room(&self) -> bool {
        self.settings_open() && self.import.step.is_some()
    }

    /// Shows the games of the place that is full, the largest first.
    fn make_room(&mut self) {
        let place = self.import_place();
        let Some(&largest) = self.games_in(place).first() else {
            return;
        };
        let page = match place {
            GamesPlace::Console => SettingsPlace::StorageGames(largest),
            GamesPlace::Drive(id) => SettingsPlace::GamesDrive {
                id,
                focus: DriveFocus::Game(largest),
            },
        };
        self.settings_screen = SettingsScreen::on_storage(page);
        self.screen = Screen::SETTINGS;
        self.stop_repeat();
    }

    /// Import takes the place of the page that makes room once that page closes, and
    /// its own row that opens it goes once there is room.
    pub(super) fn settle_import(&mut self) {
        let page = self.settings_screen.place();
        if self.makes_room()
            && !matches!(
                page,
                SettingsPlace::StorageGames(_) | SettingsPlace::GamesDrive { .. }
            )
        {
            self.return_to_import();
        }
        if self.import_open() && !self.import_manages_storage() {
            self.import.hide_storage();
        }
    }

    fn return_to_import(&mut self) {
        match &mut self.screen {
            Screen::QuickAccess { over, .. } => *over = MenuOver::Import { dialog: None },
            current => *current = Screen::Import { dialog: None },
        }
        // What the import left out may fit once the player has made room.
        if let Some(Step::Ended(outcome)) = &self.import.step
            && outcome.end == End::StorageFull
            && outcome.made_room
        {
            self.import.step = Some(self.import.reading(outcome.drive, &self.library));
        }
    }

    /// What the transfers have still to write changed: the room of the open page does too.
    pub(super) fn read_free_space_again(&self) -> Option<Effect> {
        self.import.step.is_some().then_some(Effect::ReadFreeSpace)
    }

    /// Why the games chosen cannot be imported.
    fn import_refusal(&self) -> Option<NoticeKind> {
        if self.import.selection().0 == 0 && self.import.selected_software().is_empty() {
            Some(if self.import.games().is_empty() {
                NoticeKind::NoSystemSoftwareSelected
            } else {
                NoticeKind::NothingSelected
            })
        } else if !self.selection_fits() {
            Some(NoticeKind::NotEnoughSpace)
        } else {
            None
        }
    }

    /// The seconds the copy still takes; none until its rate is steady.
    pub fn import_remaining(&self) -> Option<u64> {
        let copying = self.import.copying()?;
        let left = copying.total.saturating_sub(copying.copied);
        copying.speed.remaining_seconds(left)
    }

    pub(super) fn open_import(&mut self) -> Vec<Effect> {
        self.import.step = Some(self.import.opening(&self.library));
        self.screen = Screen::Import { dialog: None };
        vec![Effect::ReadFreeSpace]
    }

    /// The console whose system software the game that opened Import lacks.
    pub fn import_needs(&self) -> Option<SystemId> {
        let game = self.library.position(&self.import.opener?)?;
        let lacks = self.lacks_system_software(game);
        self.library
            .get(game)
            .filter(|_| lacks)
            .map(|game| game.system)
    }

    /// The same, from the page of `game`, which takes its place back.
    pub(super) fn open_import_for(&mut self, game: usize) -> Vec<Effect> {
        self.import.opener = self.library.get(game).map(|game| game.id);
        self.open_import()
    }

    /// Opens the list of BathynomOS's own apps, and looks for a newer one.
    pub(super) fn open_bathynomos_apps(&mut self) -> Vec<Effect> {
        self.import.step = Some(Step::BathynomosApps { focus: 0 });
        self.screen = Screen::Import { dialog: None };
        let mut effects = vec![Effect::ReadFreeSpace];
        if self.connected() {
            effects.push(self.look_for_bathynomos_apps());
        }
        effects
    }

    pub(super) fn look_for_bathynomos_apps(&mut self) -> Effect {
        Effect::LookForBathynomosApps(self.import.next_scan())
    }

    /// Reads the list of BathynomOS's own apps.
    pub(super) fn read_bathynomos_apps(&mut self) -> Effect {
        Effect::ReadBathynomosApps(self.import.next_scan())
    }

    /// BathynomOS's own apps are now those of `found`: what shows follows.
    fn bathynomos_apps_read(&mut self, found: Option<Arc<Found>>) {
        self.app_updates.changed();
        let before = std::mem::replace(&mut self.import.bathynomos_apps, found);
        let now = self.import.bathynomos_apps.clone();
        self.follow_add_rows();
        if let Some(Step::BathynomosApps { focus }) = &mut self.import.step {
            let Some(now) = &now else {
                self.leave_import();
                return;
            };
            let mut apps = now.contents.recipes.iter();
            let focused = before
                .as_ref()
                .and_then(|before| before.contents.recipes.get(*focus));
            let place = focused.and_then(|app| apps.position(|now| now.recipe.id == app.recipe.id));
            let last = now.contents.recipes.len().saturating_sub(1);
            *focus = place.unwrap_or((*focus).min(last));
            self.import.follow_recipe(Place::BathynomosApps, Some(now));
            if self.import.recipe.is_none() {
                self.dismiss_import_dialog();
            }
        }
    }

    /// What a drive holds, or the recipe kept for a transfer, is known by another list of
    /// BathynomOS's own apps.
    fn rechecked(&mut self, found: Arc<Found>) {
        let Place::Drive(id) = found.place else {
            self.import.follow_recipe(found.place, Some(&found));
            return;
        };
        if let Some(source) = self.import.source_mut(id)
            && let Scan::Ended(before) = &mut source.scan
            && before.scan == found.scan
        {
            *before = Arc::clone(&found);
            if matches!(self.import.step, Some(Step::Drive { id: read, .. }) if read == id) {
                self.import.follow_recipe(found.place, Some(&found));
            }
        }
    }

    /// The Import screen gives way to the one that opened it, the page "Add",
    /// that of a game or home, under quick access if it is open.
    pub(super) fn leave_import(&mut self) {
        self.show_import_opener();
        self.import.close();
    }

    /// Shows the screen that opened Import, or the page of a recipe over it: the page "Add"
    /// holds the catalogues, which home may have led to by a drive.
    pub(super) fn show_import_opener(&mut self) {
        let (screen, under_menu) = if self.add.is_some() || self.catalogues_open() {
            (Screen::Add { dialog: None }, MenuOver::Add { dialog: None })
        } else {
            let game = self.import.opener.and_then(|id| self.library.position(&id));
            let options = game.map(|game| Options::new(game, &self.game_conditions(game)));
            let dialog = None;
            (Screen::home(options), MenuOver::Home { options, dialog })
        };
        match &mut self.screen {
            Screen::QuickAccess { over, .. } => *over = under_menu,
            current => *current = screen,
        }
    }

    /// The catalogues give way to the page of the drive that opened them, if it is still
    /// connected, or to what opened that.
    pub(super) fn leave_catalogues(&mut self) {
        self.close_catalogues();
        if self.import.step.is_some() {
            self.screen = Screen::Import { dialog: None };
        } else {
            self.show_import_opener();
        }
    }

    /// Opens the screen on what a drive holds.
    pub(super) fn show_drive(&mut self, id: DriveId) {
        self.screen = Screen::Import { dialog: None };
        self.import.step = Some(self.import.reading(id, &self.library));
    }

    pub(super) fn act_import(&mut self, action: Act, repeat: bool) -> Vec<Effect> {
        if self.import.recipe.is_some() {
            return self.act_recipe(action, repeat);
        }
        if self.import.destination().is_some() {
            return self.act_destination(action, repeat);
        }
        match action {
            Act::Back => {
                if !std::mem::take(&mut self.import.help) {
                    self.leave_import();
                }
                Vec::new()
            }
            Act::Accept => match self.import.accepts() {
                Some(accept) => self.accept_import(accept),
                None => Vec::new(),
            },
            Act::Move(direction) => {
                let manages = self.import_manages_storage();
                if self.import.move_focus(direction, manages) {
                    Vec::new()
                } else {
                    self.boundary(Some(direction), repeat)
                }
            }
        }
    }

    fn accept_import(&mut self, accept: ImportAccept) -> Vec<Effect> {
        match accept {
            ImportAccept::Help => self.import.help = true,
            ImportAccept::Drive(id) => {
                self.import.step = Some(self.import.reading(id, &self.library))
            }
            ImportAccept::Start => return self.start_import(),
            ImportAccept::Toggle(game) => {
                if let Some(Step::Drive { choice, .. }) = &mut self.import.step
                    && !choice.included.remove(&game)
                {
                    choice.included.insert(game);
                }
            }
            ImportAccept::ToggleSoftware(software) => {
                if let Some(Step::Drive { choice, .. }) = &mut self.import.step
                    && !choice.software.remove(&software)
                {
                    choice.software.insert(software);
                }
            }
            ImportAccept::Stop => {
                self.screen = Screen::Import {
                    dialog: Some(Dialog::new(Confirm::StopImport)),
                };
            }
            ImportAccept::ManageStorage => self.make_room(),
            ImportAccept::Finish => self.leave_import(),
            ImportAccept::Recipe(position) => {
                if let Some(found) = self.import.found().cloned() {
                    return self.open_recipe(Find { found, position }, false);
                }
            }
            ImportAccept::Catalogue(position) => {
                let source = self.import.read();
                let address = source.and_then(|source| source.catalogues().nth(position));
                let address = address.cloned();
                self.screen = Screen::Add { dialog: None };
                return self.open_catalogues(address);
            }
            // The page of a recipe acts on its own.
            ImportAccept::RecipeRow(_) | ImportAccept::Supply(_) => {}
            // So does the list of games.
            ImportAccept::Destination(_) => {}
        }
        Vec::new()
    }

    fn start_import(&mut self) -> Vec<Effect> {
        if self.engine_work.is_under_way() {
            self.ask_to_wait();
            return Vec::new();
        }
        let (_, total) = self.import.selection();
        if let Some(kind) = self.import_refusal() {
            self.notify(kind, Subject::Import);
            return Vec::new();
        }
        let (Some(Step::Drive { id, choice }), Some(found)) =
            (&self.import.step, self.import.found())
        else {
            return Vec::new();
        };
        let included: Vec<_> = choice.included.iter().copied().collect();
        let candidates: Vec<_> = included
            .iter()
            .filter_map(|&game| self.import.destined(game))
            .collect();
        let mut order: Vec<_> = (0..candidates.len()).collect();
        arrange(&candidates, &mut order);
        self.import.copying = Some(Copying {
            drive: *id,
            label: self.import.drive().and_then(|drive| drive.label.clone()),
            destinations: choice.destinations.clone(),
            found: Arc::clone(found),
            software: self.import.selected_software().into(),
            games: order.iter().map(|&at| included[at]).collect(),
            candidates: order.iter().map(|&at| candidates[at].clone()).collect(),
            place: self.new_games_place(),
            index: 0,
            copied: 0,
            kept: 0,
            total,
            speed: Speed::new(self.now_ms, 0),
            stopping: false,
            place_gone: false,
            held: 0,
            added: 0,
            last_before_removal: None,
        });
        self.import.step = Some(Step::Copy);
        vec![Effect::StartImport]
    }

    /// The player confirmed that the copy stops; the importer reports its
    /// end.
    pub(super) fn stop_import(&mut self) -> Vec<Effect> {
        self.dismiss_dialog();
        match &mut self.import.copying {
            Some(copying) => {
                copying.stopping = true;
                vec![Effect::StopImport]
            }
            None => Vec::new(),
        }
    }

    /// The drives are now `drives`: new ones are scanned, and the screen
    /// follows those it reads.
    pub(super) fn drives_changed(&mut self, drives: Vec<Drive>) -> Vec<Effect> {
        let mut effects = Vec::new();
        let offered = self.offered_catalogues().into_iter().cloned().collect();
        let mut before = std::mem::take(&mut self.import.drives);
        let last_before = before.iter().map(|source| source.drive.id).max();
        let focus = self.import.step.as_ref().and_then(|step| match step {
            Step::SeveralDrives { focus } => {
                before.iter().position(|source| source.drive.id == *focus)
            }
            _ => None,
        });
        let mut unreadable = Vec::new();
        for drive in drives {
            let known = before
                .iter()
                .position(|source| source.drive.id == drive.id)
                .map(|index| before.remove(index));
            let source = match known {
                Some(known) if known.drive.mounts == drive.mounts => Source { drive, ..known },
                _ => {
                    let scan = if drive.mounts.is_empty() {
                        unreadable.push(drive.id);
                        Scan::Unreadable
                    } else {
                        let (scan, effect) = self.import.scan(&drive, None);
                        effects.extend(effect);
                        scan
                    };
                    Source {
                        announce: drive.plugged_in,
                        drive,
                        scan,
                        engines: Vec::new(),
                    }
                }
            };
            self.import.drives.push(source);
        }
        let has_gone = !before.is_empty();
        for gone in before {
            let id = gone.drive.id;
            if let Some(copying) = &mut self.import.copying
                && copying.drive == id
            {
                copying.last_before_removal = last_before;
            }
            if let Some(Step::Ended(outcome)) = &mut self.import.step
                && outcome.drive == id
                && let Some(last) = last_before
            {
                outcome.last_drive = last;
            }
            effects.push(Effect::ForgetDrive(id));
            effects.extend(self.installer_drive_gone(InstallerDrive::From(id)));
            self.notices.remove(Subject::Drive(id));
        }
        self.follow_drives(focus.unwrap_or(0));
        self.follow_offered(offered);
        for id in unreadable {
            self.scanned(id);
        }
        if has_gone {
            effects.extend(self.follow_drives_of_recipe());
        }
        effects
    }

    /// The step reads a drive that went, or waited for one that came. The
    /// focused drive of several was at `focus`.
    fn follow_drives(&mut self, focus: usize) {
        let ids: Vec<_> = self.import.drives().map(|drive| drive.id).collect();
        let connected = |id| ids.contains(&id);
        match &mut self.import.step {
            Some(Step::Drive { id, .. }) if !connected(*id) => {
                let id = *id;
                if self.catalogues_open() {
                    // What the player reads there comes from elsewhere.
                    self.import.step = None;
                } else {
                    self.leave_import();
                }
                self.notify(NoticeKind::DriveRemoved, Subject::Drive(id));
            }
            Some(Step::NoDrive) if !ids.is_empty() => {
                self.import.help = false;
                self.import.step = Some(self.import.opening(&self.library));
            }
            Some(Step::SeveralDrives { focus: id }) => {
                if ids.len() < 2 {
                    self.import.step = Some(self.import.opening(&self.library));
                } else if !connected(*id) {
                    *id = ids[focus.min(ids.len() - 1)];
                }
            }
            Some(Step::Ended(outcome))
                if outcome.end == End::StorageFull && !connected(outcome.drive) =>
            {
                outcome.end = End::DriveRemoved;
                if self.makes_room() {
                    self.return_to_import();
                }
            }
            _ => {}
        }
    }

    /// The result of the scan of a drive is known: the screen that waits for
    /// it shows it, or a notice announces it.
    fn scanned(&mut self, id: DriveId) {
        let waits = match &self.import.step {
            Some(Step::Drive { id: read, .. }) => *read == id,
            // The rest of the games, once the drive is plugged back in: a
            // drive connected since the removal.
            Some(Step::Ended(outcome)) => {
                outcome.end == End::DriveRemoved
                    && id > outcome.last_drive
                    && self.import.source(id).is_some_and(Source::holds_imports)
            }
            _ => false,
        };
        if waits {
            self.import.step = Some(self.import.reading(id, &self.library));
            let found = self.import.found().cloned();
            self.import.follow_recipe(Place::Drive(id), found.as_ref());
            if self.import.recipe.is_none() {
                self.dismiss_import_dialog();
            }
        }
        self.announce_scan(id);
    }

    /// Whether the games of the import that shows go to a drive, or went to one.
    pub fn imports_to_drive(&self) -> bool {
        self.import_place() != GamesPlace::Console
    }

    /// Tells what the scan of a drive that was plugged in found, unless the
    /// screen does. A drive without games may be one that holds an update.
    pub(super) fn announce_scan(&mut self, id: DriveId) {
        // The last step of the first boot shows a button for the games.
        let offered = self.focused_games_button().is_some()
            && self
                .import
                .source(id)
                .is_some_and(|source| source.new_games() > 0);
        let shown = self.import.shows(id) || offered;
        let holds_update = self.update.holds_one(id);
        let language = self.language().code();
        let programs = self.programs_to_install(id);
        let programs: Vec<_> = programs
            .map(|recipe| recipe.title.in_language(language).to_owned())
            .collect();
        let source = self.import.source(id);
        let sources = source.into_iter().flat_map(Source::catalogues);
        let catalogues = sources
            .filter(|address| !self.has_catalogue(address))
            .count();
        let Some(source) = self.import.source_mut(id) else {
            return;
        };
        let kind = match &source.scan {
            Scan::Running { .. } => return,
            Scan::Unreadable => Some(NoticeKind::DriveUnreadable),
            Scan::Ended(_) if source.new_games() == 0 && source.has_new_software() => {
                Some(NoticeKind::SystemSoftwareToImport)
            }
            Scan::Ended(found)
                if !programs.is_empty() && found.contents.new_games().count() == 0 =>
            {
                Some(match programs.as_slice() {
                    [only] => NoticeKind::ProgramFound(only.clone()),
                    several => NoticeKind::ProgramsToInstall(several.len()),
                })
            }
            Scan::Ended(found) if catalogues > 0 && found.contents.new_games().count() == 0 => {
                Some(NoticeKind::CataloguesToAdd(catalogues))
            }
            Scan::Ended(found) if !found.holds_something() => match holds_update {
                None if !shown => return,
                Some(false) => Some(NoticeKind::NoGamesFound),
                _ => None,
            },
            Scan::Ended(found) => {
                let new = found.contents.new_games().count();
                Some(NoticeKind::GamesToImport(new))
            }
        };
        if std::mem::take(&mut source.announce)
            && !shown
            && let Some(kind) = kind
        {
            self.notify(kind, Subject::Drive(id));
        }
    }

    /// The recipes of the programs that a drive brings and the console lacks.
    fn programs_to_install(&self, id: DriveId) -> impl Iterator<Item = &Recipe> {
        let found = match self.import.source(id).map(|source| &source.scan) {
            Some(Scan::Ended(found)) => found.contents.recipes.as_slice(),
            _ => &[],
        };
        let current = found.iter().filter(|found| found.offer == Offer::Current);
        let recipes = current.map(|found| &found.recipe);
        recipes.filter(|recipe| !self.has_program(recipe))
    }

    /// Whether the console has a version of the program of a recipe.
    pub fn has_program(&self, recipe: &Recipe) -> bool {
        self.has_installed(&GameId::of_recipe(&recipe.id))
    }

    /// Whether that version is older than the one of the recipe, whatever brought it.
    pub fn has_older_program(&self, recipe: &Recipe) -> bool {
        let game = self.library.position(&GameId::of_recipe(&recipe.id));
        let installed = game.and_then(|game| self.library.get(game)?.program.as_ref());
        installed.is_some_and(|program| program.revision < recipe.revision)
    }

    pub fn has_installed(&self, program: &GameId) -> bool {
        self.library.position(program).is_some()
    }

    /// How many programs the USB drives bring that the console lacks.
    pub fn programs_on_drives(&self) -> usize {
        let drives = self.import.drives().map(|drive| drive.id);
        let recipes = drives.flat_map(|id| self.programs_to_install(id));
        // Two drives may bring the same one.
        recipes
            .map(|recipe| &recipe.id)
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub(super) fn import_reported(&mut self, report: Report) -> Vec<Effect> {
        match report {
            Report::Checked { drive, scan, files } => {
                if let Some(Source {
                    scan: Scan::Running { files: checked, .. },
                    ..
                }) = self.import.running(drive, scan)
                {
                    *checked = files;
                }
            }
            Report::Scanned { drive, scan, found } => {
                if let Some(source) = self.import.running(drive, scan) {
                    source.engines = found
                        .as_ref()
                        .map_or_else(Vec::new, |found| found.contents.engines.clone());
                    source.scan = found.clone().map_or(Scan::Unreadable, Scan::Ended);
                    self.scanned(drive);
                    // A list of BathynomOS's own apps may come with one.
                    let brings_apps = found.as_ref().is_some_and(|found| {
                        let mut recipes = found.contents.recipes.iter();
                        recipes.any(|found| found.recipe.has_ids_of_bathynomos())
                    });
                    let mut effects =
                        found.map_or_else(Vec::new, |found| self.recipes_found(&found));
                    if brings_apps {
                        effects.push(self.read_bathynomos_apps());
                    }
                    effects.extend(self.follow_drives_of_recipe());
                    return effects;
                }
            }
            Report::FreeSpace(free) => {
                self.drives.set_free(free);
                return self.free_space_read();
            }
            Report::BathynomosApps(found) => self.bathynomos_apps_read(found),
            Report::BathynomosAppsAnswered => {
                self.app_updates.answered(&RecipeOrigin::BathynomosApps)
            }
            Report::Rechecked(found) => self.rechecked(found),
            Report::Copying { index } => {
                if let Some(copying) = &mut self.import.copying {
                    copying.index = index;
                }
            }
            Report::Progress {
                copied,
                kept,
                total,
            } => {
                if let Some(copying) = &mut self.import.copying {
                    copying.copied = copied;
                    copying.kept = kept;
                    copying.total = total;
                    copying
                        .speed
                        .follow(self.now_ms, copied.saturating_sub(kept));
                }
            }
            // Its removal has yet to come: it goes again.
            Report::Imported(game) if self.import.removing.contains(&game.id) => {}
            Report::Imported(game) => {
                let id = game.id;
                let index = self.library.position(&id);
                let left = index
                    .and_then(|index| self.library.get(index))
                    .is_some_and(|before| before.place != game.place);
                let row = index
                    .filter(|&index| left && self.focused_listed_game() == Some(index))
                    .and_then(|index| self.listed_game(index));
                let mut effects = self.add_game(game);
                if let Some(row) = row {
                    self.swallow_settings_accept();
                    self.listed_game_removed(row);
                }
                if left {
                    // The open page of a recipe may take files from where the game was.
                    effects.extend(self.look_again());
                }
                if index.is_some() {
                    // The answered installer of an update ends here too.
                    effects.extend(self.read_shown_additions(&id));
                }
                effects.extend(self.storage_game_added(id));
                return effects;
            }
            Report::Updating(game) => {
                return self.change_transfers(|transfers| transfers.set_changing(game, true));
            }
            Report::Left(game) => {
                return self.change_transfers(|transfers| transfers.set_changing(game, false));
            }
            Report::Updated(game) => {
                if let Some(copying) = &mut self.import.copying {
                    copying.added += 1;
                }
                return self.game_changed(game);
            }
            Report::Additions { id, additions } => self.additions_read(id, additions),
            Report::WentBack { id, game } => return self.went_back(id, game),
            Report::PreviousDeleted { id, deleted } => return self.previous_deleted(id, deleted),
            Report::Held(transfer) => {
                if let Some(copying) = &mut self.import.copying {
                    copying.held += 1;
                }
                return self.transfer_held(transfer);
            }
            Report::Removed { id, kept } => return self.game_removed(id, kept),
            Report::Finished(report) => return self.import_ended(report),
        }
        Vec::new()
    }

    /// The end shows in place of the copy, and leads to the games imported, or
    /// in a notice when its screen is closed, lists BathynomOS's own apps or shows a
    /// recipe. The drives are read again: what they hold may be on the console now.
    fn import_ended(&mut self, report: ImportReport) -> Vec<Effect> {
        let listed = self.listed_if_open();
        let Some(copying) = self.import.copying.take() else {
            return Vec::new();
        };
        self.follow_list(&listed);
        let refused = copying.found.contents.refused.len();
        let last_drive = self.import.drives().map(|drive| drive.id).max();
        let imported = report.imported.clone();
        let read_software = report.system_software > 0;
        let mut outcome = Outcome::new(&copying, report, last_drive.unwrap_or(copying.drive));
        if outcome.end == End::StorageFull && self.import.source(outcome.drive).is_none() {
            outcome.end = End::DriveRemoved;
        }
        if outcome.end == End::DriveRemoved && self.import.source(copying.drive).is_none() {
            self.forget_update_drive(copying.drive);
        }
        let is_shown = self.import_open()
            && self.import.recipe.is_none()
            && !self.import.shows_bathynomos_apps();
        if is_shown {
            self.dismiss_import_dialog();
            self.import.chosen = Some(Chosen {
                drive: copying.drive,
                found: copying.found,
                software: (copying.software.iter().map(SystemSoftware::system)).collect(),
                destinations: copying.destinations,
                games: copying.games.into_iter().collect(),
            });
            self.import.step = Some(Step::Ended(outcome));
            self.focus_imported(&imported);
        } else if outcome.end != End::Done || !outcome.is_only_held() {
            let kind = match outcome.end {
                End::DriveRemoved if outcome.games == 0 => outcome.software_finished(),
                End::DriveRemoved => NoticeKind::RemovedDuringImport {
                    imported: outcome.imported,
                    games: outcome.games,
                },
                End::StorageFull | End::PlaceRemoved => outcome.finished(
                    refused
                        + outcome.games.saturating_sub(
                            outcome.imported + outcome.already_on_console + outcome.held,
                        ),
                ),
                End::Done => outcome.finished(outcome.not_imported.len()),
            };
            self.notify(kind, Subject::Import);
        }
        let mut effects = self.measure_storage();
        effects.extend(self.scan_drives_again());
        effects.extend(read_software.then_some(Effect::Storage(Command::ReadSystemSoftware)));
        effects
    }

    /// A game starts to leave the console: what the drives hold is known again
    /// once it is gone.
    pub(super) fn import_removes(&mut self, id: GameId) {
        self.import.removing.insert(id);
        if let Some(Step::Ended(outcome)) = &mut self.import.step {
            outcome.made_room = true;
        }
        self.scan_drives_unless_copying();
    }

    /// What the drives hold for the console changed: they are read again, at the end of
    /// the import if one runs.
    pub(super) fn scan_drives_unless_copying(&mut self) -> Vec<Effect> {
        if self.import.copying.is_none() {
            self.scan_drives_again()
        } else {
            Vec::new()
        }
    }

    /// The removal of a game ended; one that could not go shows again.
    fn game_removed(&mut self, id: GameId, kept: Option<bathynomos_library::Game>) -> Vec<Effect> {
        self.import.removing.remove(&id);
        let removed = kept.is_none();
        if let Some(game) = kept {
            self.add_game(game);
            if let Some(game) = self.library.index_of(&id) {
                self.notify(NoticeKind::NotRemoved, Subject::Game(game));
            }
        }
        if removed {
            self.transfers.storage_freed();
        }
        let mut effects = self.measure_storage();
        effects.extend(self.scan_drives_unless_copying());
        effects
    }

    pub(super) fn scan_drives_again(&mut self) -> Vec<Effect> {
        self.import.keep_chosen();
        let mut effects = Vec::new();
        let mut drives = std::mem::take(&mut self.import.drives);
        for source in &mut drives {
            if !source.drive.mounts.is_empty() {
                let before = source.scan.last_found().cloned();
                let (scan, effect) = self.import.scan(&source.drive, before);
                source.scan = scan;
                effects.extend(effect);
            }
        }
        self.import.drives = drives;
        effects
    }

    /// Home will show with the focus on the first of the games `imported`.
    fn focus_imported(&mut self, imported: &[GameId]) {
        let first = self.recent().filled().iter().position(|slot| match *slot {
            Slot::Game(game) => {
                (self.library.get(game)).is_some_and(|game| imported.contains(&game.id))
            }
            _ => false,
        });
        if let Some(slot) = first {
            self.home.show_recent(slot);
        }
    }

    /// Closes the dialog of the Import screen, under quick access or not.
    fn dismiss_import_dialog(&mut self) {
        if let Screen::Import { dialog }
        | Screen::QuickAccess {
            over: MenuOver::Import { dialog },
            ..
        } = &mut self.screen
        {
            *dialog = None;
        }
    }

    pub(super) fn import_accepts(&self) -> Accepts {
        self.import
            .accepts()
            .filter(|&accept| match accept {
                ImportAccept::Start => self.import_refusal().is_none(),
                ImportAccept::RecipeRow(RecipeRow::Install) => self.recipe_refusal().is_none(),
                _ => true,
            })
            .map_or(Accepts::Nothing, Accepts::Import)
    }
}
