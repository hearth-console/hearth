//! What is being received, one directory for each save or game:
//!
//! ```text
//! offer.json             what it is, as it was offered
//! from                   the device that offered it
//! files/<digest>         a file that was received and checked
//! files/<digest>.part    one that is still coming
//! ```
//!
//! A transfer that was cut goes on from there, with any device that has the same item: the
//! name of the directory is the digest of the item. Saves are in `<data>/home/incoming/`,
//! and games in `<library>/incoming/home/`, on the storage where they go.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bathynomos_peer::{Item, MissingFile, Offer, PublicKey, Reception, digest_as_sent};
use bathynomos_save::{Contents, Digest};
use tracing::warn;

use super::choices::create_durably;
use super::kept::{FILES_DIR, file_in, is_file, write_json};
use super::sent::{FROM_FILE, sender};
use crate::import::STORAGE_RESERVE;
use crate::library::{Error, Library, Result, lock, sync_dir};
use crate::saves::{delete_dir, entries};
use crate::whole::read_whole;

pub(super) const OFFER_FILE: &str = "offer.json";

/// Largest offer read again, above what a message between devices holds.
const OFFER_LIMIT: u64 = 64 * 1024 * 1024;

/// The games that are being received at once at most. Each was asked for here.
const MAX_GAMES: usize = 64;

/// The saves that are being received from one device at once at most.
const MAX_SAVES: usize = 16;

/// How long what was received of an item waits for the rest.
const PATIENCE: Duration = Duration::from_secs(30 * 86_400);

/// The directory of the games being received, among the imports in progress.
pub(crate) const GAMES_DIR: &str = "home";

/// An item that is being received.
pub(super) struct Incoming {
    pub directory: PathBuf,
    pub offer: Offer,
    sizes: HashMap<Digest, u64>,
}

/// The items that are being received, as their descriptions have them: that of a game of many
/// files takes too long to read for each of them.
pub(super) type Coming = HashMap<Item, Arc<Incoming>>;

/// The descriptions that are held at once.
const MAX_HELD: usize = 8;

/// What came of files that were received.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Checked {
    Whole,
    /// Bytes are not the ones announced, and are deleted.
    Damaged,
    /// Nothing of it was asked for.
    Unknown,
}

impl Incoming {
    fn new(directory: PathBuf, offer: Offer) -> Self {
        Self {
            sizes: contents_of(&offer).files().into_iter().collect(),
            directory,
            offer,
        }
    }

    fn contents(&self) -> &Contents {
        contents_of(&self.offer)
    }

    pub fn file(&self, digest: &Digest) -> PathBuf {
        file_in(&self.directory, digest)
    }

    fn part(&self, digest: &Digest) -> PathBuf {
        self.file(digest).with_extension("part")
    }

    /// The size of the file with this digest; `None` when the item has no such file.
    fn size_of(&self, digest: &Digest) -> Option<u64> {
        self.sizes.get(digest).copied()
    }

    /// Deletes the files of an earlier offer that this one has not.
    fn delete_others(&self) -> io::Result<()> {
        for entry in entries(&self.directory.join(FILES_DIR))? {
            let path = entry.path();
            let digest = path
                .file_stem()
                .and_then(|name| name.to_str()?.parse().ok());
            if digest.is_none_or(|digest: Digest| !self.sizes.contains_key(&digest)) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    /// Whether every file is there. What is there was checked.
    pub fn is_whole(&self) -> io::Result<bool> {
        for (digest, _) in self.contents().files() {
            if !self.file(&digest).try_exists()? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Copies the files that `held` finds on this console, if they are still what they were, and
    /// makes the empty ones.
    fn copy(&self, held: impl Fn(&Digest) -> Option<PathBuf>) -> io::Result<()> {
        let files = File::open(self.directory.join(FILES_DIR))?;
        let mut copied = Vec::new();
        for (digest, size) in self.contents().files() {
            if self.file(&digest).try_exists()? {
                continue;
            }
            if size == 0 {
                // After a power cut, it is made again if it is lost.
                File::create(self.file(&digest))?;
                continue;
            }
            let Some(there) = held(&digest) else {
                continue;
            };
            let part = self.part(&digest);
            delete(&part)?;
            match fs::copy(there, &part) {
                Ok(_) if is_file(&part, &digest, size)? => copied.push(digest),
                Ok(_) => fs::remove_file(&part)?,
                // Its save was moved or deleted meanwhile.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        self.keep(&files, &copied)
    }

    /// The files that are still to come.
    fn missing(&self) -> io::Result<Vec<MissingFile>> {
        let mut missing = Vec::new();
        for (digest, size) in self.contents().files() {
            if self.file(&digest).try_exists()? {
                continue;
            }
            let part = self.part(&digest);
            let mut held = match fs::metadata(&part) {
                Ok(part) => part.len(),
                Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
                Err(error) => return Err(error),
            };
            if held > size {
                fs::remove_file(&part)?;
                held = 0;
            }
            missing.push(MissingFile { digest, size, held });
        }
        Ok(missing)
    }

    /// Makes the parts of these files, which were checked, the files: all in one write to the
    /// disk, which takes about as long for one as for a thousand. `files` is their directory,
    /// opened before they were written: it tells of an error of the disk since.
    fn keep(&self, files: &File, checked: &[Digest]) -> io::Result<()> {
        if checked.is_empty() {
            return Ok(());
        }
        rustix::fs::syncfs(files)?;
        for digest in checked {
            fs::rename(self.part(digest), self.file(digest))?;
        }
        files.sync_all()
    }

    /// Keeps small files whose bytes are one after the other, but for those that are damaged.
    fn learn(&self, digests: &[Digest], mut bytes: &[u8]) -> io::Result<Checked> {
        let mut each = BTreeMap::new();
        for digest in digests {
            let Some(size) = self.size_of(digest) else {
                return Ok(Checked::Unknown);
            };
            let size = usize::try_from(size).unwrap_or(usize::MAX);
            let Some((file, others)) = bytes.split_at_checked(size) else {
                return Ok(Checked::Damaged);
            };
            each.insert(digest, file);
            bytes = others;
        }
        let files = File::open(self.directory.join(FILES_DIR))?;
        let mut whole = Vec::new();
        let mut is_damaged = !bytes.is_empty();
        for (digest, bytes) in each {
            if Digest::of(bytes) != *digest {
                is_damaged = true;
            } else if !self.file(digest).try_exists()? {
                let part = self.part(digest);
                delete(&part)?;
                File::create_new(part)?.write_all(bytes)?;
                whole.push(*digest);
            }
        }
        self.keep(&files, &whole)?;
        Ok(if is_damaged {
            Checked::Damaged
        } else {
            Checked::Whole
        })
    }

    /// Makes the part of a file the file, if it is whole. Otherwise deletes it.
    fn check(&self, digest: &Digest, size: u64) -> io::Result<bool> {
        let part = self.part(digest);
        if !is_file(&part, digest, size)? {
            fs::remove_file(part)?;
            return Ok(false);
        }
        File::open(&part)?.sync_all()?;
        fs::rename(part, self.file(digest))?;
        sync_dir(&self.directory.join(FILES_DIR))?;
        Ok(true)
    }
}

/// Deletes the part of a file that was begun, if there is one. It may still be open: what is
/// written next must be another file.
fn delete(part: &Path) -> io::Result<()> {
    match fs::remove_file(part) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(super) fn contents_of(offer: &Offer) -> &Contents {
    match offer {
        Offer::Save(offer) => &offer.contents,
        Offer::Game(offer) => &offer.contents,
    }
}

impl Library {
    /// Makes ready to receive `offer` of the device `from`, which was found acceptable, or goes
    /// on with it. `None` when too many games are being received already. Of too many saves of
    /// one device, or of more than `beside` bytes of them beside this one, those that it offered
    /// first are dropped: it offers them again.
    pub(super) fn begin_receiving(
        &self,
        from: &PublicKey,
        offer: Offer,
        beside: u64,
        held: impl Fn(&Digest) -> Option<PathBuf>,
    ) -> Result<Option<Reception>> {
        let item = offer.item();
        let directory = self.incoming_dir_of(&item)?;
        let mut coming = entries(&self.incoming_dir(&item))?;
        coming.retain(|entry| entry.path() != directory);
        match item {
            Item::Game(_) if coming.len() >= MAX_GAMES => {
                warn!("too many games are being received at once");
                return Ok(None);
            }
            Item::Game(_) => {}
            Item::Save(_) => self.limit_saves_of(from, coming, beside)?,
        }
        create_durably(&directory.join(FILES_DIR))?;
        fs::write(directory.join(FROM_FILE), from.to_string())?;
        write_json(&directory, OFFER_FILE, &offer)?;
        let incoming = Incoming::new(directory, offer);
        incoming.delete_others()?;
        incoming.copy(held)?;
        let missing = incoming.missing()?;
        self.hold_incoming(item, incoming);
        Ok(Some(Reception::Missing(missing)))
    }

    /// Makes room for one more save of `from` among `coming`, the directories of the saves that
    /// are being received.
    fn limit_saves_of(
        &self,
        from: &PublicKey,
        coming: Vec<fs::DirEntry>,
        beside: u64,
    ) -> Result<()> {
        let from = from.to_string();
        let mut of_device = Vec::new();
        for entry in coming {
            let path = entry.path();
            // A power cut may have left one without a word of where it comes from.
            let offered_by = sender(&path);
            if offered_by.is_empty() || offered_by == from {
                let size = read(path.clone())?.map_or(0, |incoming| incoming.contents().size());
                of_device.push((entry.metadata()?.modified()?, path, size));
            }
        }
        of_device.sort();
        let mut count = of_device.len();
        let sizes = of_device.iter().map(|(.., size)| *size);
        let mut total = sizes.fold(0, u64::saturating_add);
        for (_, path, size) in of_device {
            if count < MAX_SAVES && total <= beside {
                break;
            }
            warn!(from, "dropping a save that did not come whole");
            lock(&self.home.coming).retain(|_, incoming| incoming.directory != path);
            delete_dir(&path)?;
            count -= 1;
            total = total.saturating_sub(size);
        }
        Ok(())
    }

    /// Bytes still to come of the games, each asked for here, but for the game `item`.
    pub(super) fn games_coming_beside(&self, item: &Item) -> Result<u64> {
        let own = self.incoming_dir_of(item)?;
        let [_, games] = self.incoming_dirs();
        let mut bytes = 0u64;
        for entry in entries(&games)? {
            if entry.path() == own {
                continue;
            }
            if let Some(incoming) = read(entry.path())? {
                bytes = bytes.saturating_add(incoming.left()?);
            }
        }
        Ok(bytes)
    }

    /// Where the saves and the games are received.
    fn incoming_dirs(&self) -> [PathBuf; 2] {
        [
            self.home.directory.join("incoming"),
            self.console().incoming_dir().join(GAMES_DIR),
        ]
    }

    pub(super) fn incoming(&self, item: &Item) -> Result<Option<Arc<Incoming>>> {
        if let Some(incoming) = lock(&self.home.coming).get(item) {
            return Ok(Some(Arc::clone(incoming)));
        }
        let incoming = read(self.incoming_dir_of(item)?)?;
        let incoming = incoming.filter(|incoming| incoming.offer.item() == *item);
        Ok(incoming.map(|incoming| self.hold_incoming(item.clone(), incoming)))
    }

    fn hold_incoming(&self, item: Item, incoming: Incoming) -> Arc<Incoming> {
        let incoming = Arc::new(incoming);
        let mut coming = lock(&self.home.coming);
        if coming.len() >= MAX_HELD {
            coming.clear();
        }
        coming.insert(item, Arc::clone(&incoming));
        incoming
    }

    /// The part of a file of `item`, open after the bytes that are there. `None` when nothing
    /// of it was asked for, and [`Error::NoRoom`] without room for the rest.
    pub(super) fn open_part(&self, item: &Item, digest: &Digest) -> Result<Option<File>> {
        let Some(incoming) = self.incoming(item)? else {
            return Ok(None);
        };
        let Some(size) = incoming.size_of(digest) else {
            return Ok(None);
        };
        if incoming.file(digest).try_exists()? {
            return Ok(None);
        }
        let part = File::options()
            .append(true)
            .create(true)
            .open(incoming.part(digest))?;
        // What was only announced takes nothing from the others, so there may be less room now.
        let left = size.saturating_sub(part.metadata()?.len());
        if !self.has_free(left.saturating_add(STORAGE_RESERVE))? {
            return Err(Error::NoRoom);
        }
        Ok(Some(part))
    }

    /// Checks the part of a file of `item` once it was received whole.
    pub(super) fn check_part(&self, item: &Item, digest: &Digest) -> Result<Checked> {
        let Some(incoming) = self.incoming(item)? else {
            return Ok(Checked::Unknown);
        };
        let Some(size) = incoming.size_of(digest) else {
            return Ok(Checked::Unknown);
        };
        if incoming.file(digest).try_exists()? {
            return Ok(Checked::Whole);
        }
        if !incoming.part(digest).try_exists()? {
            return Ok(Checked::Unknown);
        }
        Ok(if incoming.check(digest, size)? {
            Checked::Whole
        } else {
            Checked::Damaged
        })
    }

    /// Keeps small files of `item`, whose bytes are one after the other.
    pub(super) fn learn_small_files(
        &self,
        item: &Item,
        digests: &[Digest],
        bytes: &[u8],
    ) -> Result<Checked> {
        let Some(incoming) = self.incoming(item)? else {
            return Ok(Checked::Unknown);
        };
        if !self.has_free((bytes.len() as u64).saturating_add(STORAGE_RESERVE))? {
            return Err(Error::NoRoom);
        }
        Ok(incoming.learn(digests, bytes)?)
    }

    pub(super) fn drop_incoming(&self, item: &Item) -> Result<()> {
        lock(&self.home.coming).remove(item);
        Ok(delete_dir(&self.incoming_dir_of(item)?)?)
    }

    /// Deletes what was received of items whose rest never came, or that nobody asks for any
    /// more.
    pub(crate) fn clear_incoming(&self) -> Result<()> {
        let now = SystemTime::now();
        let wanted = self.wanted_games()?;
        for directory in self.incoming_dirs() {
            for entry in entries(&directory)? {
                let offered = fs::metadata(entry.path().join(OFFER_FILE));
                let offered = offered.and_then(|offer| offer.modified());
                let is_late = offered.is_ok_and(|offered| {
                    now.duration_since(offered).is_ok_and(|age| age > PATIENCE)
                });
                let is_wanted = read(entry.path())?.is_some_and(|incoming| match incoming.offer {
                    Offer::Save(_) => true,
                    Offer::Game(offer) => wanted.contains(&offer.listed.key),
                });
                if is_late || !is_wanted {
                    delete_dir(&entry.path())?;
                }
            }
        }
        Ok(())
    }

    fn incoming_dir(&self, item: &Item) -> PathBuf {
        let [saves, games] = self.incoming_dirs();
        match item {
            Item::Save(_) => saves,
            Item::Game(_) => games,
        }
    }

    fn incoming_dir_of(&self, item: &Item) -> Result<PathBuf> {
        Ok(self
            .incoming_dir(item)
            .join(digest_as_sent(item)?.to_string()))
    }
}

impl Incoming {
    /// Bytes that are here.
    pub fn held(&self) -> io::Result<u64> {
        let all = self.sizes.values().copied().fold(0, u64::saturating_add);
        Ok(all.saturating_sub(self.left()?))
    }

    /// Bytes that are still to come.
    pub fn left(&self) -> io::Result<u64> {
        let missing = self.missing()?;
        Ok(missing
            .iter()
            .map(|file| file.size.saturating_sub(file.held))
            .fold(0, u64::saturating_add))
    }
}

fn read(directory: PathBuf) -> Result<Option<Incoming>> {
    let text = match read_whole(&directory.join(OFFER_FILE), OFFER_LIMIT) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    match serde_json::from_slice(&text) {
        Ok(offer) => Ok(Some(Incoming::new(directory, offer))),
        Err(error) => {
            warn!(path = %directory.display(), %error, "what was being received is damaged");
            Ok(None)
        }
    }
}
