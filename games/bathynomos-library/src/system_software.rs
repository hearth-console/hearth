//! The system software of the consoles that start no game without it, which the player copies
//! from their own console
//! ([ADR 0084](../../../docs/adr/0084-the-system-software-of-the-players-console.md)).
//!
//! ```text
//! <data>/system-software/<system id>/<region>  beside the library
//! ```
//!
//! The region of a game is kept beside the game's files, so that a launch reads no disc.

use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};

use bathynomos_game_files::system_software::{SYSTEMS, Software, SoftwareFile};
use bathynomos_games::SystemId;
use tracing::{error, info, warn};

use crate::files::At;
use crate::import::{self, CopyFailure, Failure, ImportEnd, ImportReport};
use crate::interrupt::{Interrupt, REMOVAL_REPORTED_WITHIN};
use crate::kept::remove_dir;
use crate::library::{Game, Library, Result, lock, sync_dir};
use crate::package;
use crate::region::Region;
use crate::scan::{NotImported, Reason};

/// The file of a game's directory that has its region.
pub(crate) const REGION_FILE: &str = "region";

/// The system software of a console found on a drive, for one region or several.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SystemSoftware {
    system: SystemId,
    /// One for each region.
    copies: Vec<SoftwareCopy>,
}

/// The software of one region on a drive.
#[derive(Clone, PartialEq, Eq, Debug)]
struct SoftwareCopy {
    file: SoftwareFile,
    already_on_console: bool,
}

impl SystemSoftware {
    pub fn system(&self) -> SystemId {
        self.system
    }

    /// What its import copies, in bytes, or what is on the console already.
    pub fn size(&self) -> u64 {
        let all = self.already_on_console();
        self.copies
            .iter()
            .filter(|copy| all || !copy.already_on_console)
            .map(|copy| copy.file.found.size)
            .sum()
    }

    /// The console has the same files.
    pub fn already_on_console(&self) -> bool {
        self.copies.iter().all(|copy| copy.already_on_console)
    }
}

/// The system software of a console that BathynomOS has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstalledSoftware {
    pub system: SystemId,
    /// Of every region, in bytes.
    pub size: u64,
}

impl Library {
    /// The software among `copies` that the player can import: for each region of a console the
    /// newest, or of several the one that is there already.
    pub(crate) fn offered_software(&self, files: Vec<SoftwareFile>) -> Vec<SystemSoftware> {
        let mut copies: Vec<_> = files
            .into_iter()
            .map(|file| SoftwareCopy {
                already_on_console: self.has_software(&file),
                file,
            })
            .collect();
        copies.sort_by_cached_key(|copy| {
            let software = &copy.file.software;
            (
                software.system.to_string(),
                software.region,
                Reverse((software.version.clone(), copy.already_on_console)),
                copy.file.path.clone(),
            )
        });
        copies.dedup_by_key(|copy| (copy.file.software.system, copy.file.software.region));
        copies
            .chunk_by(|a, b| a.file.software.system == b.file.software.system)
            .map(|copies| SystemSoftware {
                system: copies[0].file.software.system,
                copies: copies.to_vec(),
            })
            .collect()
    }

    /// Whether the console has the same file. One that cannot be read is another.
    fn has_software(&self, file: &SoftwareFile) -> bool {
        let there = self.software_path(&file.software);
        fs::metadata(&there).is_ok_and(|there| there.len() == file.found.size)
            && file
                .found
                .at
                .read(&file.path, None, file.found.size)
                .is_ok_and(|bytes| fs::read(&there).is_ok_and(|there| there == bytes))
    }

    /// Copies `software`, found by [`Library::scan`], to the console, in place of any of the
    /// same region, until done or until `interrupt` is set. `progress` gets the bytes copied so
    /// far. Another import waits for this one to end.
    pub fn import_system_software(
        &self,
        software: &SystemSoftware,
        interrupt: &Interrupt,
        mut progress: impl FnMut(u64),
    ) -> ImportReport {
        let _import = match self.import_turn(interrupt) {
            Ok(turn) => turn,
            Err(interruption) => return ImportReport::of(ImportEnd::Interrupted(interruption)),
        };
        let mut report = ImportReport::of(ImportEnd::Completed);
        // The console may have changed since the scan.
        let missing: Vec<_> = (software.copies.iter())
            .filter(|copy| !self.has_software(&copy.file))
            .collect();
        if missing.is_empty() {
            report.system_software_there = 1;
            return report;
        }
        let mut copied = 0;
        for copy in missing {
            let failure = match self.import_copy(&copy.file, interrupt, &mut |bytes| {
                progress(copied + bytes);
            }) {
                Ok(()) => {
                    info!(system = %software.system, region = %copy.file.software.region,
                        "system software imported");
                    report.system_software = 1;
                    copied += copy.file.found.size;
                    continue;
                }
                Err(failure) => failure,
            };
            let reason = match failure {
                Failure::Skip(reason) => {
                    // The drive may have gone, which a read error does not tell.
                    if reason == Reason::Unreadable
                        && let Some(interruption) = interrupt.wait(REMOVAL_REPORTED_WITHIN)
                    {
                        report.end = ImportEnd::Interrupted(interruption);
                        return report;
                    }
                    Some(reason)
                }
                // Only an installer is held.
                Failure::Hold(_) => None,
                Failure::End(end, reason) => {
                    report.end = end;
                    reason
                }
                Failure::Library(error) => {
                    error!(%error, "cannot keep system software");
                    Some(Reason::NotCopied)
                }
            };
            let not_imported = |reason| NotImported::new(copy.file.file_name(), reason);
            report.not_imported.extend(reason.map(not_imported));
            if report.end != ImportEnd::Completed {
                return report;
            }
            copied += copy.file.found.size;
        }
        report
    }

    fn import_copy(
        &self,
        copy: &SoftwareFile,
        interrupt: &Interrupt,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), Failure> {
        let console = self.console();
        let size = copy.found.size;
        self.make_room(&console, size.saturating_add(self.promised(console.place)?))?;
        let staged = console.incoming_dir().join("system-software");
        let mut destination = File::create(&staged)?;
        let mut copy_from = |source: &mut dyn Read| {
            import::copy(source, &mut destination, size, interrupt, progress)
        };
        let copied = match copy.found.at {
            At::Entry(index) => package::open(&copy.path)
                .map_err(CopyFailure::from)
                .and_then(|mut archive| {
                    let mut entry = archive.by_index(index).map_err(package::from_zip)?;
                    copy_from(&mut entry)
                }),
            At::File(_) | At::Written(_) => File::open(&copy.path)
                .map_err(CopyFailure::Read)
                .and_then(|mut file| copy_from(&mut file)),
        };
        let copied = copied.and_then(|_| destination.sync_all().map_err(CopyFailure::Write));
        if let Err(failure) = copied {
            fs::remove_file(&staged)?;
            return Err(failure.at(&copy.path));
        }
        let place = self.software_path(&copy.software);
        let dir = self.software_dir(copy.software.system);
        let _commit = lock(&self.commit_lock);
        fs::create_dir_all(&dir)?;
        fs::rename(staged, place)?;
        for dir in [&dir, &self.system_software] {
            sync_dir(dir)?;
        }
        Ok(())
    }

    /// The system software on the console, one for each of its consoles.
    pub fn system_software(&self) -> Result<Vec<InstalledSoftware>> {
        let mut installed = Vec::new();
        for system in SYSTEMS {
            let mut size = 0;
            for region in self.regions(system)? {
                size += fs::metadata(self.software_dir(system).join(region.to_string()))?.len();
            }
            if size > 0 {
                installed.push(InstalledSoftware { system, size });
            }
        }
        Ok(installed)
    }

    /// Removes the system software of `system`, of every region. A game that runs has its own
    /// copy.
    pub fn remove_system_software(&self, system: SystemId) -> Result<()> {
        let _commit = lock(&self.commit_lock);
        let removed = self.console().incoming_dir().join("removed-software");
        remove_dir(&removed)?;
        match fs::rename(self.software_dir(system), &removed) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            moved => moved?,
        }
        sync_dir(&self.system_software)?;
        if let Err(error) = remove_dir(&removed) {
            warn!(%error, "what is left of system software stays until the next start");
        }
        Ok(())
    }

    /// The system software that starts `game`: that of its region, or else any other. None when
    /// the console has none for its system.
    pub fn system_software_of(&self, game: &Game) -> Result<Option<PathBuf>> {
        let regions = self.regions(game.system)?;
        let own = self.region_of(game).filter(|own| regions.contains(own));
        Ok(own
            .or(regions.first().copied())
            .map(|region| self.software_dir(game.system).join(region.to_string())))
    }

    /// The region of a game, if its disc gave one.
    fn region_of(&self, game: &Game) -> Option<Region> {
        let dir = self.root_of(game.place)?.game_dir(&game.id);
        fs::read_to_string(dir.join(REGION_FILE)).ok()?.parse().ok()
    }

    /// The regions of the software kept for `system`, in order.
    fn regions(&self, system: SystemId) -> Result<Vec<Region>> {
        let entries = match fs::read_dir(self.software_dir(system)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut regions = Vec::new();
        for entry in entries {
            regions.extend(
                entry?
                    .file_name()
                    .to_str()
                    .and_then(|name| name.parse::<Region>().ok()),
            );
        }
        regions.sort_unstable();
        Ok(regions)
    }

    fn software_dir(&self, system: SystemId) -> PathBuf {
        self.system_software.join(system.as_str())
    }

    fn software_path(&self, software: &Software) -> PathBuf {
        self.software_dir(software.system)
            .join(software.region.to_string())
    }
}

/// Writes the region of the game staged in `dir`, whose system software follows it.
pub(crate) fn write_region(dir: &Path, region: Region) -> io::Result<()> {
    let mut file = File::create(dir.join(REGION_FILE))?;
    file.write_all(region.to_string().as_bytes())?;
    file.sync_all()
}
