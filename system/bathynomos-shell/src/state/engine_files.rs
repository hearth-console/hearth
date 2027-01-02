//! The page that imports the files that an engine needs, which the player picks in the
//! folders of a USB drive (`docs/design/content.md`, "Import files").

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bathynomos_library::{
    DriveEntry, DriveFolder, EngineFiles, ImportEnd, Interruption, NotCopied, Reason,
};

use super::engine_pages::{Copy, UnderWay, Work};
use super::settings::{EngineRow, Place};
use super::{Act, Confirm, Effect, NoticeKind, Screen, Shell, Subject, step_in};
use crate::drives::{Drive, DriveId};
use crate::player_engines::ListingId;

/// What a folder of a drive holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    Reading(ListingId),
    Unreadable,
    Read(DriveFolder),
}

/// A folder open on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Folder {
    path: PathBuf,
    /// The row to focus once it is read: that of the folder opened from it last.
    row: usize,
}

/// The folders that the player goes through, and what they chose in the last one.
#[derive(Debug, Clone)]
pub struct FileBrowser {
    engine: String,
    drive: Option<DriveId>,
    /// From the root of the drive to the one shown; none on the list of the drives.
    folders: Vec<Folder>,
    listing: Listing,
    /// The places in the listing of the files chosen.
    chosen: BTreeSet<usize>,
    /// The files of this folder that the last import left out.
    left_out: BTreeMap<PathBuf, Reason>,
}

impl FileBrowser {
    fn new(engine: String) -> Self {
        Self {
            engine,
            drive: None,
            folders: Vec::new(),
            listing: Listing::Read(DriveFolder::default()),
            chosen: BTreeSet::new(),
            left_out: BTreeMap::new(),
        }
    }

    /// The drive whose folders show.
    pub fn drive(&self) -> Option<DriveId> {
        self.drive
    }

    /// The folder shown; none on the list of the drives.
    pub fn folder(&self) -> Option<&Path> {
        self.folders.last().map(|folder| folder.path.as_path())
    }

    /// How many folders are open, that of the drive included.
    pub fn level(&self) -> usize {
        self.folders.len()
    }

    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    pub fn entries(&self) -> &[DriveEntry] {
        match &self.listing {
            Listing::Read(folder) => &folder.entries,
            Listing::Reading(_) | Listing::Unreadable => &[],
        }
    }

    pub fn has_chosen(&self, entry: usize) -> bool {
        self.chosen.contains(&entry)
    }

    /// The files chosen.
    pub fn chosen(&self) -> impl Iterator<Item = &DriveEntry> {
        let entries = self.entries();
        self.chosen.iter().filter_map(|&entry| entries.get(entry))
    }

    /// The bytes of the files chosen.
    pub fn chosen_size(&self) -> u64 {
        let sizes = self.chosen().map(|file| file.size);
        sizes.fold(0, u64::saturating_add)
    }

    /// Why the last import left out the file at `path`, if it did.
    pub fn left_out(&self, path: &Path) -> Option<Reason> {
        self.left_out.get(path).copied()
    }

    /// Whether it shows folders of a file system of these drives.
    fn is_on<'a>(&self, mut roots: impl Iterator<Item = (&'a Drive, &'a Path)>) -> bool {
        let root = self.folders.first().map(|folder| folder.path.as_path());
        roots.any(|(drive, path)| Some(drive.id) == self.drive && Some(path) == root)
    }

    fn enter(&mut self, path: PathBuf) {
        self.folders.push(Folder { path, row: 1 });
    }

    /// Goes back to the list of the drives.
    fn leave_drive(&mut self) {
        self.drive = None;
        self.folders.clear();
        self.listing = Listing::Read(DriveFolder::default());
        self.chosen.clear();
        self.left_out.clear();
    }
}

impl Shell {
    /// The page that imports the files that an engine needs, while it is open.
    pub fn file_browser(&self) -> Option<&FileBrowser> {
        self.file_browser
            .as_ref()
            .filter(|_| self.settings_open())
            .filter(|_| matches!(self.settings_screen.place(), Place::EngineFiles(_)))
    }

    /// Whether the page is in front, so that the player sees its focus move.
    fn files_in_front(&self) -> bool {
        matches!(self.screen, Screen::Settings { dialog: None, .. }) && !self.system_layer_open()
    }

    /// Reads the last of the folders, which shows once it is.
    fn read_folder(&mut self) -> Vec<Effect> {
        let Some(browser) = &mut self.file_browser else {
            return Vec::new();
        };
        let Some(folder) = browser.folders.last() else {
            return Vec::new();
        };
        let path = folder.path.clone();
        self.last_listing.0 = self.last_listing.0.wrapping_add(1);
        browser.listing = Listing::Reading(self.last_listing);
        browser.chosen.clear();
        browser.left_out.clear();
        vec![Effect::ListFolder(self.last_listing, path)]
    }

    /// The id of the engine whose files are imported there.
    pub(super) fn supplied_engine(&self) -> Option<&str> {
        self.file_browser().map(|browser| browser.engine.as_str())
    }

    /// Where the connected drives are mounted, with their drives.
    pub fn drive_roots(&self) -> impl Iterator<Item = (&Drive, &Path)> {
        self.import.drives().flat_map(|drive| {
            let mounts = drive.mounts.iter();
            mounts.map(move |mount| (drive, mount.as_path()))
        })
    }

    /// The files being copied for an engine, with the drive that holds them.
    pub fn files_to_supply(
        &self,
    ) -> Option<(DriveId, &bathynomos_games::PlayerEngine, &[PathBuf])> {
        match &self.engine_work.under_way.as_ref()?.work {
            Work::Supply {
                drive,
                engine,
                files,
                ..
            } => Some((*drive, engine, files)),
            Work::Install { .. } | Work::Remove => None,
        }
    }

    /// The bytes copied for the engine `id`, and those of the whole, while files are.
    pub fn supply_progress(&self, id: &str) -> Option<(u64, u64)> {
        let under_way = self.engine_work.under_way.as_ref()?;
        match &under_way.work {
            Work::Supply { copy, .. } if under_way.id == id => Some((copy.copied, copy.total)),
            _ => None,
        }
    }

    /// A on "Import files", on the page of an engine.
    pub(super) fn open_engine_files(&mut self) -> Vec<Effect> {
        let Some(engine) = self.shown_engine() else {
            return Vec::new();
        };
        self.file_browser = Some(FileBrowser::new(engine.id.clone()));
        self.settings_screen.place = Place::EngineFiles(0);
        self.stop_repeat();
        self.enter_only_drive()
    }

    /// The list of the drives shows only when there is a choice.
    fn enter_only_drive(&mut self) -> Vec<Effect> {
        let mut roots = self.drive_roots();
        let (Some((drive, path)), None) = (roots.next(), roots.next()) else {
            return Vec::new();
        };
        let (drive, path) = (drive.id, path.to_owned());
        drop(roots);
        self.enter_drive(drive, path)
    }

    fn enter_drive(&mut self, drive: DriveId, path: PathBuf) -> Vec<Effect> {
        if self.album.copies_to(drive) {
            self.ask_to_wait();
            return Vec::new();
        }
        let Some(browser) = &mut self.file_browser else {
            return Vec::new();
        };
        browser.drive = Some(drive);
        browser.enter(path);
        self.settings_screen.place = Place::EngineFiles(0);
        self.read_folder()
    }

    /// How many rows the page has: the drives, or the one that imports and what the
    /// folder holds.
    fn file_rows(&self) -> usize {
        match self.file_browser() {
            Some(browser) if browser.folder().is_some() => browser.entries().len() + 1,
            _ => self.drive_roots().count(),
        }
    }

    pub(super) fn act_engine_files(
        &mut self,
        row: usize,
        action: Act,
        repeat: bool,
    ) -> Vec<Effect> {
        match action {
            Act::Move(direction) => {
                let rows: Vec<_> = (0..self.file_rows()).collect();
                match step_in(&rows, Some(row), direction) {
                    Some(row) => {
                        self.settings_screen.place = Place::EngineFiles(row);
                        Vec::new()
                    }
                    None => self.boundary(Some(direction), repeat),
                }
            }
            Act::Back => {
                self.stop_repeat();
                self.leave_folder()
            }
            Act::Accept => self.accept_file_row(row),
        }
    }

    /// B goes up a folder, then to the list of the drives if it showed, then to the page of
    /// the engine.
    fn leave_folder(&mut self) -> Vec<Effect> {
        let mounts: Vec<_> = self
            .drive_roots()
            .map(|(_, path)| path.to_owned())
            .collect();
        let Some(browser) = &mut self.file_browser else {
            return Vec::new();
        };
        let left = browser.folders.pop();
        if !browser.folders.is_empty() {
            self.settings_screen.place = Place::EngineFiles(0);
            return self.read_folder();
        }
        if let Some(left) = left.filter(|_| mounts.len() > 1) {
            browser.leave_drive();
            let row = mounts.iter().position(|mount| *mount == left.path);
            self.settings_screen.place = Place::EngineFiles(row.unwrap_or_default());
            return Vec::new();
        }
        self.close_engine_files()
    }

    fn close_engine_files(&mut self) -> Vec<Effect> {
        let Some(FileBrowser { engine: id, .. }) = self.file_browser.take() else {
            return Vec::new();
        };
        let mut installed = self.library.installed_engines().iter();
        let Some(engine) = installed.position(|engine| engine.id == id) else {
            self.settings_screen.place = Place::Engines(0);
            return Vec::new();
        };
        self.settings_screen.place = Place::Engine(engine, EngineRow::ImportFiles);
        vec![Effect::MeasureEngine(id)]
    }

    fn accept_file_row(&mut self, row: usize) -> Vec<Effect> {
        let Some(browser) = &mut self.file_browser else {
            return Vec::new();
        };
        let Some(folder) = browser.folders.last_mut() else {
            let root = self.drive_roots().nth(row);
            let root = root.map(|(drive, path)| (drive.id, path.to_owned()));
            self.stop_repeat();
            return root.map_or_else(Vec::new, |(drive, path)| self.enter_drive(drive, path));
        };
        let Some(entry) = row.checked_sub(1) else {
            return self.act_import_files();
        };
        let Listing::Read(DriveFolder { entries, .. }) = &browser.listing else {
            return Vec::new();
        };
        match entries.get(entry) {
            Some(DriveEntry {
                path, folder: true, ..
            }) => {
                folder.row = row;
                let path = path.clone();
                browser.enter(path);
                self.settings_screen.place = Place::EngineFiles(0);
                self.stop_repeat();
                self.read_folder()
            }
            Some(_) => {
                if !browser.chosen.remove(&entry) {
                    browser.chosen.insert(entry);
                }
                Vec::new()
            }
            None => Vec::new(),
        }
    }

    /// A on the row that imports: copies the files chosen, or asks to stop the copy.
    fn act_import_files(&mut self) -> Vec<Effect> {
        let Some(id) = self.supplied_engine().map(str::to_owned) else {
            return Vec::new();
        };
        if self.supply_progress(&id).is_some() {
            if !self.stops_engine() {
                self.show_settings_dialog(Some(Confirm::StopFiles));
            }
        } else if self.writing() {
            self.ask_to_wait();
        } else if let Some((game, closing)) = self.engine_held_by(&id) {
            self.tell_held(game, closing);
        } else if self
            .file_browser()
            .is_some_and(|browser| browser.chosen.is_empty())
        {
            self.notify(NoticeKind::NoFileChosen, Subject::Engines);
        } else {
            return self.supply_engine();
        }
        Vec::new()
    }

    fn supply_engine(&mut self) -> Vec<Effect> {
        let Some(shown) = self.shown_engine() else {
            return Vec::new();
        };
        let (id, name) = (shown.id.clone(), shown.name().to_owned());
        let player = shown.engine.as_ref().and_then(|engine| engine.player());
        let Some(engine) = player.cloned() else {
            return Vec::new();
        };
        let Some(browser) = &mut self.file_browser else {
            return Vec::new();
        };
        let Some(drive) = browser.drive else {
            return Vec::new();
        };
        let total = browser.chosen_size();
        let files = browser.chosen().map(|file| file.path.clone()).collect();
        browser.chosen.clear();
        browser.left_out.clear();
        self.engine_work.under_way = Some(UnderWay {
            id,
            name,
            work: Work::Supply {
                drive,
                engine: Box::new(engine),
                files,
                copy: Copy::of(total),
            },
        });
        vec![Effect::SupplyEngine]
    }

    /// The copy of the files ended. The page, if it still shows their folder, tells which
    /// were left out.
    pub(super) fn files_supplied(&mut self, report: EngineFiles) -> Vec<Effect> {
        let Some(UnderWay {
            id,
            work: Work::Supply { files, .. },
            ..
        }) = self.end_engine_work()
        else {
            return Vec::new();
        };
        let imported = report.copied;
        let notice = match report.end {
            ImportEnd::Interrupted(Interruption::DriveRemoved) => {
                Some(NoticeKind::FilesInterrupted { imported })
            }
            // The player stopped it: the files that it did not come to are no news.
            ImportEnd::Interrupted(Interruption::Stopped)
                if imported == 0 && report.not_copied.is_empty() =>
            {
                None
            }
            ImportEnd::Interrupted(Interruption::Stopped)
            | ImportEnd::Completed
            | ImportEnd::StorageFull => Some(NoticeKind::FilesImported {
                imported,
                not_imported: report.not_copied.len(),
            }),
        };
        if let Some(notice) = notice {
            self.notify(notice, Subject::Engines);
        }
        if let Some(browser) = &mut self.file_browser
            && browser.engine == id
            && files.first().and_then(|file| file.parent()) == browser.folder()
        {
            let left_out = report.not_copied.into_iter();
            browser.left_out = left_out
                .map(|NotCopied { path, reason }| (path, reason))
                .collect();
        }
        self.measure_shown_engine()
    }

    /// What the folder of the request `id` holds is known.
    pub(super) fn folder_listed(&mut self, id: ListingId, folder: Option<DriveFolder>) {
        let under_dialog = self.settings_dialog().is_some();
        let browser = self.file_browser.as_mut();
        let Some(browser) = browser.filter(|it| it.listing == Listing::Reading(id)) else {
            return;
        };
        browser.listing = folder.map_or(Listing::Unreadable, Listing::Read);
        // A dialog over the page comes from its first row, and returns to it.
        if under_dialog {
            return;
        }
        let row = browser.folders.last().map_or(0, |folder| folder.row);
        let row = row.min(browser.entries().len());
        self.settings_screen.place = Place::EngineFiles(row);
        if self.files_in_front() {
            self.swallow_accept();
        }
    }

    /// The mount of the drive in focus, on the list of the drives.
    pub(super) fn focused_root(&self) -> Option<PathBuf> {
        let browser = self.file_browser()?;
        match self.settings_screen.place() {
            Place::EngineFiles(row) if browser.folder().is_none() => {
                Some(self.drive_roots().nth(row)?.1.to_owned())
            }
            _ => None,
        }
    }

    /// The drives changed, and `focused` was the one in focus on their list: the page leaves
    /// the folders of a drive, or of a file system of one, that went.
    pub(super) fn follow_drive_roots(&mut self, focused: Option<&Path>) -> Vec<Effect> {
        let Some(browser) = self.file_browser() else {
            return Vec::new();
        };
        if browser.is_on(self.drive_roots()) {
            return Vec::new();
        }
        if let Some(browser) = &mut self.file_browser {
            browser.leave_drive();
        }
        let row = self
            .drive_roots()
            .position(|(_, path)| Some(path) == focused);
        self.settings_screen.place = Place::EngineFiles(row.unwrap_or_default());
        if row.is_none() && self.files_in_front() {
            self.swallow_accept();
        }
        self.enter_only_drive()
    }
}
