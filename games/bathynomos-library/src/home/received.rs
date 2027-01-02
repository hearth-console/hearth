//! Taking a game from another device: what is offered is checked before a byte of it comes,
//! and once its files are here they pass the checks of an import, so that nothing gets into
//! the library that a drive could not have brought.
//!
//! The id of a game is worked out again from its files. That of a game which an installer
//! wrote cannot be: it is the digest of the installer, which is not here. Nor can that of one
//! whose files a newer version took the place of. They are taken as the player asked for them.
//!
//! The home service also gives games as a drive has them: this console imports those.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::SystemTime;

use bathynomos_games::{GameId, SystemId};
use bathynomos_peer::{CoverSize, GameKey, GameOffer, Item, Offer, PublicKey, Reception};
use bathynomos_save::{Contents, Digest, Entry};
use tracing::{info, warn};

use super::games::GameRecord;
use super::incoming::Incoming;
use super::kept::lay_out;
use crate::additions::{Added, AddedTitle, remember_additions};
use crate::chd::DiscReader;
use crate::cover::{ArtFormat, COVER_LIMIT};
use crate::discs;
use crate::files::{self, DriveFolder, Folder as _};
use crate::format::{self, GameFormat, GameTypes};
use crate::import::{COPY_STAGING, STORAGE_RESERVE, Staging};
use crate::installers;
use crate::interrupt::Interrupt;
use crate::library::{CONTENT_DIR, Installed, Library, Result, SETUP_DIR, lock};
use crate::places::Place;
use crate::region::Region;
use crate::system_software;
use crate::title;
use crate::titles::{self, Holds};
use crate::tree;
use crate::whole::{read_whole, write_new};
use crate::windows;

/// Files and directories of a game at most, and how deep, as an import has them.
const MAX_ENTRIES: usize = 400_000;
const MAX_FILES: usize = 200_000;
const MAX_DEPTH: usize = 32;

/// Longest target of a link.
const MAX_TARGET: usize = 4096;

/// The discs of a set of which each part is tried as the game that a set completed. One of
/// more has the id of all its discs, or of one.
const MAX_COMPLETED: usize = 12;

/// What the files of a game are.
struct Identified {
    extension: Cow<'static, str>,
    /// For a game on discs, the digests of its data files.
    disc_files: Vec<[u8; 32]>,
    region: Option<Region>,
}

impl Library {
    /// Says what of a game that `from` offers this console lacks. Only a game that was asked
    /// for here is taken.
    pub(super) fn receive_game(&self, from: &PublicKey, offer: GameOffer) -> Result<Reception> {
        let key = offer.listed.key.clone();
        if self.is_in_library(&self.other_ids()?.here(&key.game))? {
            self.unwant_game(&key)?;
            return Ok(Reception::AlreadyHere);
        }
        if !self.wanted_games()?.contains(&key) {
            return Ok(Reception::Refused);
        }
        let accepted = self.sender_of(&key)?;
        if accepted.is_some_and(|(sender, size)| sender == *from && offer.contents.size() > size) {
            warn!(%from, game = %key.game, "refusing a game larger than the player was told");
            return Ok(Reception::Refused);
        }
        let may_give = self.may_give(from, &key)?;
        let system = offer.listed.system.parse::<SystemId>().ok();
        let is_sound = if offer.is_to_import() {
            system.is_some() && is_importable(&offer.contents)
        } else {
            offer.contents.digest() == key.version
                && record_of(&offer)
                    .zip(system)
                    .is_some_and(|(record, system)| is_acceptable(system, &offer.contents, &record))
        };
        let is_good = may_give && offer.listed.save_format.is_none() && is_sound;
        if !is_good {
            warn!(%from, game = %key.game, "refusing a game");
            return Ok(Reception::Refused);
        }
        // An import writes the game beside the files that it reads.
        let imported = offer.is_to_import().then_some(offer.listed.size);
        let size = offer.contents.size();
        if !self.has_room_for_game(&key, size.saturating_add(imported.unwrap_or(0)))? {
            return Ok(Reception::NoRoom);
        }
        let reception = self.begin_receiving(from, Offer::Game(offer), 0, |_| None)?;
        Ok(reception.unwrap_or(Reception::NoRoom))
    }

    /// Whether what is still to come of a game of `size` bytes fits beside the other games on
    /// their way.
    pub fn has_room_for_game(&self, key: &GameKey, size: u64) -> Result<bool> {
        let item = Item::Game(key.clone());
        let here = self.incoming(&item)?;
        let held = here.map_or(Ok(0), |incoming| incoming.held())?;
        let needed = size
            .saturating_sub(held)
            .saturating_add(self.games_coming_beside(&item)?)
            .saturating_add(STORAGE_RESERVE);
        self.has_free(needed)
    }

    /// Whether a game that a device sends without being asked is taken: only once the player
    /// said so here, which [`Library::want_game`] notes.
    pub(super) fn takes_game(&self, from: &PublicKey, key: &GameKey) -> Result<bool> {
        Ok(self.may_give(from, key)?
            && self.wanted_games()?.contains(key)
            && !self.is_in_library(&key.game)?)
    }

    /// Puts a game whose files are all here in the library, in one step. False when it is not
    /// the game it was said to be; it is then deleted.
    pub(super) fn commit_game(&self, incoming: &Incoming) -> Result<bool> {
        let Offer::Game(offer) = &incoming.offer else {
            return Ok(false);
        };
        let key = &offer.listed.key;
        let item = incoming.offer.item();
        let is_put = self.is_in_library(&key.game)?
            || self.wanted_games()?.contains(key)
                && if offer.is_to_import() {
                    self.import_game(incoming, offer)?
                } else {
                    self.put_game(incoming, offer)?
                };
        self.drop_incoming(&item)?;
        if is_put {
            self.forget_answered_wishes()?;
        } else {
            warn!(game = %key.game, "a game that arrived is not what it was said to be");
        }
        Ok(is_put)
    }

    /// Imports a game whose files came as a drive has them. False when they are not that game.
    fn import_game(&self, incoming: &Incoming, offer: &GameOffer) -> Result<bool> {
        let key = &offer.listed.key;
        let Ok(system) = offer.listed.system.parse::<SystemId>() else {
            return Ok(false);
        };
        let staging = Staging::create(&incoming.directory, COPY_STAGING)?;
        lay_out_game(incoming, &offer.contents, staging.path())?;
        let (types, interrupt) = (GameTypes::known(&[system]), Interrupt::new());
        let drive = [staging.path().to_owned()];
        let found = self.scan(&drive, &types, &interrupt, |_| {})?;
        // An archive can hold several games.
        for mut candidate in found.into_iter().flat_map(|found| found.games) {
            candidate.awaited = Some(key.game);
            let report = self.import(&[candidate], Place::Console, &interrupt, |_| {});
            if !report.imported.is_empty() || report.already_on_console > 0 {
                // A set of discs can have completed a game, which kept its own id.
                self.unwant_game(key)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn put_game(&self, incoming: &Incoming, offer: &GameOffer) -> Result<bool> {
        let key = &offer.listed.key;
        let system = offer.listed.system.parse::<SystemId>().ok();
        let Some((record, system)) = record_of(offer).zip(system) else {
            return Ok(false);
        };
        let root = self.console();
        let staging = Staging::create(&incoming.directory, COPY_STAGING)?;
        lay_out_game(incoming, &offer.contents, staging.path())?;
        let identified = self.identify(staging.path(), key, system, &record, &offer.contents)?;
        let Some(identified) = identified else {
            return Ok(false);
        };
        let added = SystemTime::now();
        if record.entry.is_none() {
            let game = staging.path().join(format!("game.{}", record.extension));
            File::open(game)?.set_modified(added)?;
        }
        if let Some(region) = identified.region {
            system_software::write_region(staging.path(), region)?;
        }
        let cover = self.lay_cover(key, staging.path())?;
        let title = title::sanitize(&offer.listed.title);
        let size = offer.contents.size();
        let mut state = record.state.clone();
        if let Some(state) = &mut state {
            state.size = size;
            self.keep_own_additions(&key.game, state)?;
            state.write(staging.path())?;
        }
        staging.sync_all()?;
        let game = Installed {
            id: key.game,
            system,
            title: &title,
            extension: &identified.extension,
            entry: record.entry.as_deref(),
            is_setup: record.is_setup,
            cover,
            size,
            added,
            disc_files: &identified.disc_files,
            program: None,
        };
        let commit = lock(&self.commit_lock);
        // A drive can have brought it meanwhile.
        if !self.is_in_library(&key.game)? {
            let game = self.put_in_place(&game, None, &root, staging, None)?;
            if let Some(state) = &state {
                remember_additions(&self.db(), &game.id, state)?;
            }
            self.remember_received(&game, &offer.contents)?;
            info!(game = %game.id, "a game arrived from another device");
        }
        drop(commit);
        Ok(true)
    }

    /// Finds again what the import of the game laid out in `directory` would, and checks that
    /// it is what was said.
    fn identify(
        &self,
        directory: &Path,
        key: &GameKey,
        system: SystemId,
        record: &GameRecord,
        contents: &Contents,
    ) -> Result<Option<Identified>> {
        let Some(entry) = &record.entry else {
            let name = format!("game.{}", record.extension);
            let found = self.files_of(directory, &name, system)?;
            let [id] = digests_of(contents)[..] else {
                return Ok(None);
            };
            return Ok(found
                .filter(|(_, files)| files.is_empty() && GameId::from_digest(id) == key.game)
                .map(|(format, _)| Identified {
                    extension: format.extension,
                    region: format.region,
                    disc_files: if discs::SYSTEMS.contains(&system) {
                        vec![id]
                    } else {
                        Vec::new()
                    },
                }));
        };
        if system == SystemId::Pc {
            let files = directory.join(directory_of(record));
            let is_program = if record.is_setup {
                installers::is_started_by(&files, entry)?
            } else {
                windows::has_window(&files.join(entry))?.is_some()
            };
            let origin = record
                .state
                .as_ref()
                .and_then(|state| state.origin.as_ref());
            let id = origin.map_or(Some(key.game), |origin| origin.parse().ok());
            let is_said = record.is_setup
                || windows::files_of(&files, entry, &Interrupt::new())
                    .ok()
                    .flatten()
                    .is_some_and(|found| {
                        let data = digests_of(contents);
                        found.len() == data.len() && Some(GameId::of_files(data)) == id
                    });
            return Ok((is_program && is_said).then_some(Identified {
                extension: Cow::Borrowed(windows::PROGRAM_EXTENSION),
                disc_files: Vec::new(),
                region: None,
            }));
        }
        let content = directory.join(CONTENT_DIR);
        let Some((format, files)) = self.files_of(&content, entry, system)? else {
            return Ok(None);
        };
        let digests = by_path(contents);
        let titles = record.state.iter().flat_map(|state| &state.additions);
        let titles: Vec<_> = titles
            .filter_map(|added| Some((added, added.title.as_ref()?)))
            .collect();
        if !titles.is_empty() {
            let number = titles::number_of(system, &content.join(entry))
                .ok()
                .flatten();
            let is_for_it = |(added, there): &(&Added, &AddedTitle)| {
                let digest = digests.get(there.file.as_str());
                digest.is_some_and(|digest| digest.to_string() == added.digest)
                    && titles::read(system, &content.join(&there.file)).is_ok_and(|title| {
                        title.file == there.file
                            && title.kind == there.kind
                            && number == Some(title.game)
                    })
            };
            if !titles.iter().all(is_for_it) {
                return Ok(None);
            }
        }
        let titles = titles.iter().map(|(_, title)| title.file.as_str());
        // A game of one file is in a directory once something was added to it.
        let is_one = files.is_empty() && record.state.is_some();
        let of_game = files.iter().map(|file| file.path.as_str());
        let all: HashSet<_> = of_game
            .chain(is_one.then_some(entry.as_str()))
            .chain(titles)
            .collect();
        if all != digests.keys().copied().collect() {
            return Ok(None);
        }
        let data: Vec<_> = if is_one {
            let whole = digests.get(entry.as_str());
            whole.map(|digest| *digest.as_bytes()).into_iter().collect()
        } else {
            data_of(&files, &digests).into_values().collect()
        };
        let is_said = if format.is_set() {
            // The engine reads the list as the import wrote it.
            let list = files.first().and_then(|list| match &list.found.at {
                files::At::Written(text) => Some(Digest::of(text.as_bytes())),
                _ => None,
            });
            list.is_some()
                && list.as_ref() == digests.get(entry.as_str()).copied()
                && self.is_of_set(&content, entry, key.game, &digests)
        } else {
            GameId::of_files(data.clone()) == key.game
        };
        Ok(is_said.then(|| Identified {
            extension: format.extension,
            region: format.region,
            disc_files: if discs::SYSTEMS.contains(&system) {
                data
            } else {
                Vec::new()
            },
        }))
    }

    /// The type and the files of the game that `entry` opens in `directory`, by the rules of
    /// an import; `None` when it is no game for `system`.
    fn files_of(
        &self,
        directory: &Path,
        entry: &str,
        system: SystemId,
    ) -> Result<Option<(GameFormat, Vec<files::GameFile>)>> {
        let Some(kind) = format::file_type(entry) else {
            return Ok(None);
        };
        let interrupt = Interrupt::new();
        let mut folder = DriveFolder::new(directory.to_owned(), self.disc_reader(&interrupt));
        let found = folder
            .find(entry)
            .and_then(|found| found.ok_or(crate::package::PackageError::Damaged))
            .and_then(|found| files::of_game(&kind, entry, &found, &mut folder));
        Ok(match found {
            // What an import keeps is the game alone.
            Ok(found) if found.format.system == system && matches!(found.holds, Holds::Game(_)) => {
                Some((found.format, found.files))
            }
            Ok(_) => None,
            Err(error) => {
                warn!(%error, "a game that arrived cannot be imported");
                None
            }
        })
    }

    /// Whether the set of discs that `list` opens in `directory` has the id `game`: the one
    /// of all its discs, or the one of the game that it once completed.
    fn is_of_set(
        &self,
        directory: &Path,
        list: &str,
        game: GameId,
        digests: &HashMap<&str, &Digest>,
    ) -> bool {
        let interrupt = Interrupt::new();
        let mut folder = DriveFolder::new(directory.to_owned(), self.disc_reader(&interrupt));
        let Ok((_, discs)) = discs::discs_of_list(list, &mut folder) else {
            return false;
        };
        let discs: Vec<_> = discs.iter().map(|files| data_of(files, digests)).collect();
        let is_game = |discs: &mut dyn Iterator<Item = &BTreeMap<&str, [u8; 32]>>| {
            // Two discs can share a track, which is one file.
            let data: BTreeMap<_, _> = discs.flatten().collect();
            GameId::of_files(data.into_values().copied().collect()) == game
        };
        if is_game(&mut discs.iter()) || discs.iter().any(|disc| is_game(&mut [disc].into_iter())) {
            return true;
        }
        discs.len() <= MAX_COMPLETED
            && (1u32..1 << discs.len()).any(|chosen| {
                let chosen = discs
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| chosen & (1 << index) != 0);
                is_game(&mut chosen.map(|(_, disc)| disc))
            })
    }

    fn disc_reader<'a>(&'a self, interrupt: &'a Interrupt) -> DiscReader<'a> {
        DiscReader {
            program: &self.disc_reader,
            interrupt,
        }
    }

    /// Writes the best cover that is known of a game beside its files.
    fn lay_cover(&self, key: &GameKey, directory: &Path) -> Result<Option<ArtFormat>> {
        for size in [CoverSize::Full, CoverSize::Small] {
            let Some(path) = self.home_cover(key, size)? else {
                continue;
            };
            let image = read_whole(&path, COVER_LIMIT)?;
            if let Some(art) = ArtFormat::of(&image) {
                write_new(&directory.join(art.file_name()), &image)?;
                return Ok(Some(art));
            }
        }
        Ok(None)
    }
}

/// `None` for a record that only another version understands.
fn record_of(offer: &GameOffer) -> Option<GameRecord> {
    serde_json::from_value(offer.record.clone().into()).ok()
}

fn directory_of(record: &GameRecord) -> &'static str {
    if record.is_setup {
        SETUP_DIR
    } else {
        CONTENT_DIR
    }
}

/// Whether the files of a game that a drive has can be laid out here to be imported.
fn is_importable(contents: &Contents) -> bool {
    let is_plain = |entry: &Entry| {
        matches!(
            entry,
            Entry::File { .. } | Entry::Directory { is_opaque: false }
        )
    };
    let files = contents
        .entries()
        .filter(|(_, entry)| matches!(entry, Entry::File { .. }))
        .map(|(path, _)| path);
    contents.entries().take(MAX_ENTRIES + 1).count() <= MAX_ENTRIES
        && digests_of(contents).len() <= MAX_FILES
        && contents
            .entries()
            .all(|(path, entry)| is_plain(entry) && path.matches('/').count() <= MAX_DEPTH)
        && files::go_together(files)
        && are_whole(contents)
}

/// Whether a game can go from one device to another, by what is said of it: a file, or a
/// directory of files that go together, and nothing else beside them.
pub(super) fn is_acceptable(system: SystemId, contents: &Contents, record: &GameRecord) -> bool {
    let is_there = |path: &str| {
        contents
            .entries()
            .any(|(of, entry)| of == path && matches!(entry, Entry::File { .. }))
    };
    let count = contents.entries().take(MAX_ENTRIES + 1).count();
    if count > MAX_ENTRIES || digests_of(contents).len() > MAX_FILES {
        return false;
    }
    let Some(entry) = &record.entry else {
        let name = format!("game.{}", record.extension);
        return !record.is_setup
            && record.state.is_none()
            && count == 1
            && is_there(&name)
            && are_whole(contents);
    };
    let top = directory_of(record);
    let is_below = |path: &str| {
        path.strip_prefix(top)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let is_plain = |path: &str, entry: &Entry| match entry {
        Entry::File { .. } => true,
        Entry::Directory { is_opaque } => !is_opaque || record.is_setup,
        Entry::Hidden => record.is_setup,
        // Its path counts the directory of the game's files, which it must not leave.
        Entry::Link { target } => {
            record.is_setup
                && (1..=MAX_TARGET).contains(&target.len())
                && !target.contains('\0')
                && tree::stays_within(
                    Path::new(target),
                    path.matches('/').count().saturating_sub(1),
                )
        }
    };
    let files = contents
        .entries()
        .filter(|(_, entry)| matches!(entry, Entry::File { .. }))
        .map(|(path, _)| path);
    (!record.is_setup || system == SystemId::Pc)
        && (record.state.iter()).all(|state| state.is_sound(system, entry))
        && is_there(&format!("{top}/{entry}"))
        && contents.entries().all(|(path, entry)| {
            is_below(path) && path.matches('/').count() <= MAX_DEPTH && is_plain(path, entry)
        })
        && (record.is_setup || files::go_together(files))
        && are_whole(contents)
}

/// Whether the sizes make sense: one for each digest, and none that means something else than
/// its bytes.
fn are_whole(contents: &Contents) -> bool {
    let empty = Digest::of(b"");
    let files = contents.files();
    let distinct: HashSet<_> = files.iter().map(|(digest, _)| *digest).collect();
    let mut total = Some(0u64);
    for (_, size) in &files {
        total = total.and_then(|total| total.checked_add(*size));
    }
    distinct.len() == files.len()
        && total.is_some_and(|total| i64::try_from(total).is_ok())
        && files
            .iter()
            .all(|(digest, size)| (*size == 0) == (*digest == empty))
        && contents.entries().all(|(_, entry)| {
            !matches!(
                entry,
                Entry::File {
                    meaning: Some(_),
                    ..
                }
            )
        })
}

/// The digest of each file of a game of several, by its path below `content/`.
fn by_path(contents: &Contents) -> HashMap<&str, &Digest> {
    let files = contents.entries().filter_map(|(path, entry)| match entry {
        Entry::File { digest, .. } => {
            let path = path.strip_prefix(CONTENT_DIR)?.strip_prefix('/')?;
            Some((path, digest))
        }
        _ => None,
    });
    files.collect()
}

/// The digests of the data files among `files`, by their paths.
fn data_of<'a>(
    files: &'a [files::GameFile],
    digests: &HashMap<&str, &Digest>,
) -> BTreeMap<&'a str, [u8; 32]> {
    let data = files.iter().filter(|file| file.data).filter_map(|file| {
        let path = file.path.as_str();
        Some((path, *digests.get(path)?.as_bytes()))
    });
    data.collect()
}

fn digests_of(contents: &Contents) -> Vec<[u8; 32]> {
    let digests = contents.entries().filter_map(|(_, entry)| match entry {
        Entry::File { digest, .. } => Some(*digest.as_bytes()),
        _ => None,
    });
    digests.collect()
}

/// Lays a game out in the empty directory `to`, with links to the files that were received:
/// a game that is put in place is never written again.
fn lay_out_game(incoming: &Incoming, contents: &Contents, to: &Path) -> io::Result<()> {
    let mut modes = HashMap::new();
    lay_out(contents, to, |digest, is_executable, path| {
        let file = incoming.file(digest);
        // A link has the mode of the file that it leads to.
        let is_same = *modes.entry(*digest).or_insert(is_executable) == is_executable;
        if is_same && fs::hard_link(&file, path).is_ok() {
            return Ok(());
        }
        fs::copy(&file, path).map(drop)
    })
}
