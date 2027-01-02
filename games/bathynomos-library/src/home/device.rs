//! What this console is to the others: its keys, its name, and the devices it knows.
//!
//! ```text
//! <data>/home/device.json   all of it, which only the user of the session reads
//! ```
//!
//! It is a file of its own rather than rows of the database: a database repaired in part
//! could have lost the removal of a stolen device. One write replaces all of it, so that a
//! console is in one home or in another, never in between.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bathynomos_peer::{
    Changes, Device, DeviceKind, DeviceList, GameList, Introduction, KeyError, ListError,
    PublicKey, SecretKey, Statement, Statements, digest_as_sent, is_device_name,
};
use bathynomos_save::Digest;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tracing::error;

use crate::library::{
    Error, Library, Result, decoded, from_unix_seconds, lock, sync_dir, unix_seconds,
};
use crate::whole::read_whole;

const DEVICE_FILE: &str = "device.json";

/// Room for the longest list of devices, whose statements have two kilobytes at most.
const FILE_LIMIT: u64 = 16 * 1024 * 1024;

/// What a console without a name says to the others.
const DEFAULT_NAME: &str = "BathynomOS";

/// The consoles of friends that this one remembers at most.
const MAX_FRIENDS: usize = 64;

/// A console paired with this one alone, outside the home.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct FriendConsole {
    pub key: PublicKey,
    pub transport: PublicKey,
    pub name: String,
    /// When it last answered, in seconds since the Unix epoch by the clock of this console.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<i64>,
}

impl FriendConsole {
    pub fn last_seen(&self) -> Option<SystemTime> {
        self.seen.map(from_unix_seconds)
    }
}

/// A device that this console took out of the home, until every other one knows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RemovedDevice {
    pub name: String,
    /// Those that did not answer since, and still accept it.
    pub accepted_by: Vec<Device>,
}

/// A device of the home, as "My devices" shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HomeDevice {
    pub device: Device,
    /// When it last answered, by the clock of this console.
    pub last_seen: Option<SystemTime>,
    /// The devices without which none would vouch for it, the nearest first; none when this
    /// console or several do.
    pub depends_on: Vec<PublicKey>,
    /// Whether only devices that were removed vouch for it: the player keeps it or not.
    pub is_undecided: bool,
}

/// A removal that some devices have yet to hear of.
#[derive(Clone, Serialize, Deserialize)]
struct Untold {
    name: String,
    devices: BTreeSet<PublicKey>,
}

/// The file, whose keys are in hexadecimal digits.
#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    identity: Secret,
    transport: Secret,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    shows_games: bool,
    list: Statements,
    friends: Vec<FriendConsole>,
    /// The removals that the player decided here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    untold: Vec<Untold>,
    /// The keys that this console had in homes that it left. What it played under them is
    /// still its own.
    former: BTreeSet<PublicKey>,
    /// The revision of the list of games. It outlives the database, or the others would take
    /// a new list for an old one.
    games: u64,
    /// The digest of the list that has this revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    listed: Option<Digest>,
    /// A home was left, and what it had given is still being forgotten.
    is_forgetting: bool,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

/// A private key as it is written: PKCS #8, in hexadecimal digits.
#[derive(Clone, Serialize, Deserialize)]
struct Secret(String);

impl Secret {
    fn of(key: &SecretKey) -> Self {
        Self(
            key.to_pkcs8()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }

    fn key(&self) -> Result<SecretKey, KeyError> {
        let (pairs, rest) = self.0.as_bytes().as_chunks::<2>();
        let bytes = pairs.iter().map(|pair| {
            let digits = str::from_utf8(pair).ok()?;
            u8::from_str_radix(digits, 16).ok()
        });
        let bytes: Vec<u8> = bytes.collect::<Option<_>>().ok_or(KeyError::Invalid)?;
        if !rest.is_empty() {
            return Err(KeyError::Invalid);
        }
        SecretKey::from_pkcs8(&bytes)
    }
}

/// This console among the others, as the file has it.
pub(super) struct Own {
    path: PathBuf,
    stored: Stored,
    identity: SecretKey,
    pub list: DeviceList,
}

impl Own {
    /// Reads the file in `directory`, or gives this console its first keys. A damaged file is
    /// set aside: the console then starts again as a new one, and has to be paired again.
    fn open(directory: &Path) -> Result<Self> {
        let path = directory.join(DEVICE_FILE);
        match read_whole(&path, FILE_LIMIT) {
            Ok(bytes) => {
                let read = serde_json::from_slice(&bytes)
                    .map_err(io::Error::from)
                    .map_err(Error::from)
                    .and_then(|stored| Self::of(path.clone(), stored));
                match read {
                    Ok(own) => return Ok(own),
                    Err(error) => {
                        error!(%error, "what this console is to the others is damaged");
                        fs::rename(&path, path.with_extension("json.damaged"))?;
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        if let Some(parent) = directory.parent() {
            sync_dir(parent)?;
        }
        let own = Self::of(path, Stored::generate()?)?;
        own.write(&own.stored)?;
        Ok(own)
    }

    fn of(path: PathBuf, stored: Stored) -> Result<Self> {
        let identity = stored.identity.key()?;
        // A damaged one is found here rather than when the network starts.
        stored.transport.key()?;
        Ok(Self {
            path,
            list: DeviceList::restore(identity.public(), stored.list.clone()),
            identity,
            stored,
        })
    }

    pub fn key(&self) -> PublicKey {
        self.identity.public()
    }

    /// The one that the home gives it, or else the one that was chosen here.
    pub fn name(&self) -> &str {
        let given = self.list.own_entry().map(|entry| entry.name.as_str());
        given
            .or(self.stored.name.as_deref())
            .unwrap_or(DEFAULT_NAME)
    }

    /// The keys of this console, now and before it left a home.
    pub fn keys(&self) -> BTreeSet<PublicKey> {
        let mut keys = self.stored.former.clone();
        keys.insert(self.key());
        keys
    }

    pub fn shows_games(&self) -> bool {
        self.stored.shows_games
    }

    /// The revision of the list of games whose digest is `listed`, a new one if the last list
    /// was another.
    pub fn games_revision(&mut self, listed: Digest) -> Result<u64> {
        if self.stored.listed != Some(listed) {
            self.change(|stored| {
                stored.listed = Some(listed);
                stored.games += 1;
            })?;
        }
        Ok(self.stored.games)
    }

    /// Makes the next revision newer than `known`, which another device has of the list of this
    /// console: its disk was replaced by an older one.
    pub fn pass_games_revision(&mut self, known: u64) -> Result<()> {
        if known <= self.stored.games {
            return Ok(());
        }
        self.change(|stored| {
            stored.listed = None;
            stored.games = known;
        })
    }

    pub fn sign_games(&self, list: &GameList) -> Result<Statement> {
        Ok(list.sign(&self.identity).map_err(io::Error::other)?)
    }

    fn change(&mut self, change: impl FnOnce(&mut Stored)) -> Result<()> {
        let mut stored = self.stored.clone();
        change(&mut stored);
        self.write(&stored)?;
        self.stored = stored;
        Ok(())
    }

    fn write(&self, stored: &Stored) -> Result<()> {
        let beside = self.path.with_extension("json.new");
        match fs::remove_file(&beside) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&beside)?;
        file.write_all(&serde_json::to_vec(stored).map_err(io::Error::from)?)?;
        file.sync_all()?;
        fs::rename(&beside, &self.path)?;
        if let Some(directory) = self.path.parent() {
            sync_dir(directory)?;
        }
        Ok(())
    }
}

impl Stored {
    fn generate() -> Result<Self> {
        Ok(Self {
            identity: Secret::of(&SecretKey::generate()?),
            transport: Secret::of(&SecretKey::generate()?),
            name: None,
            shows_games: true,
            list: Statements::default(),
            friends: Vec::new(),
            untold: Vec::new(),
            former: BTreeSet::new(),
            games: 0,
            listed: None,
            is_forgetting: false,
            unknown: Map::new(),
        })
    }

    /// The devices of the home are those of `list`. The console of a friend that joined it is
    /// no longer that of a friend.
    fn follow(&mut self, list: &DeviceList) {
        self.list = list.statements();
        self.friends
            .retain(|friend| list.device(&friend.key).is_none());
    }
}

impl Library {
    /// Runs `work` on what this console is to the others, which is read, or made, the first
    /// time.
    pub(super) fn with_own<T>(&self, work: impl FnOnce(&mut Own) -> Result<T>) -> Result<T> {
        let mut own = lock(&self.home.own);
        let own = match &mut *own {
            Some(own) => own,
            none => none.insert(Own::open(&self.home.directory)?),
        };
        work(own)
    }

    /// The key that names this console, which it makes the first time it is asked.
    pub fn home_key(&self) -> Result<PublicKey> {
        self.with_own(|own| Ok(own.key()))
    }

    /// That key, with those that named this console in the homes that it was in before.
    pub fn home_keys(&self) -> Result<BTreeSet<PublicKey>> {
        self.with_own(|own| Ok(own.keys()))
    }

    /// The key that the program that faces the network proves itself with. It is given nothing
    /// else, and signs no entry of the list with it.
    pub fn home_transport(&self) -> Result<SecretKey> {
        self.with_own(|own| Ok(own.stored.transport.key()?))
    }

    /// What this console says of itself to one that pairs with it.
    pub fn introduction(&self) -> Result<Introduction> {
        self.with_own(|own| {
            let transport = own.stored.transport.key()?;
            let kind = DeviceKind::Console;
            Ok(Introduction {
                is_in_a_home: own.list.devices().any(|device| device.key != own.key()),
                ..Introduction::new(&own.identity, &transport, kind, own.name())
            })
        })
    }

    pub fn device_name(&self) -> Result<String> {
        self.with_own(|own| Ok(own.name().to_owned()))
    }

    /// Names this console, for every device of its home. False for what is no name.
    pub fn set_device_name(&self, name: &str) -> Result<bool> {
        let name = name.trim();
        if !is_device_name(name) {
            return Ok(false);
        }
        self.with_own(|own| {
            let mut list = own.list.clone();
            let key = own.key();
            if list.own_entry().is_some()
                && let Err(error) = list.rename(&own.identity, &key, name.to_owned())
            {
                error!(%error, "the other devices do not learn the name of this console");
                return Ok(false);
            }
            own.change(|stored| {
                stored.name = Some(name.to_owned());
                stored.list = list.statements();
            })?;
            own.list = list;
            Ok(true)
        })
    }

    /// Whether the other devices are told of the games of this console.
    pub fn shows_games(&self) -> Result<bool> {
        self.with_own(|own| Ok(own.shows_games()))
    }

    pub fn set_shows_games(&self, shown: bool) -> Result<()> {
        self.with_own(|own| own.change(|stored| stored.shows_games = shown))
    }

    /// The other devices of the home, with those that the player has to decide on.
    pub fn home_devices(&self) -> Result<Vec<HomeDevice>> {
        let mut devices = self.with_own(|own| {
            let mut needed: BTreeMap<PublicKey, Vec<PublicKey>> = BTreeMap::new();
            for by in own.list.devices() {
                for device in own.list.depending_on(&by.key) {
                    needed.entry(device.key).or_default().push(by.key);
                }
            }
            // Of two that a device needs, the nearest needs the other one.
            let depth = |key: &PublicKey| needed.get(key).map_or(0, Vec::len);
            let depends_on = |key: &PublicKey| {
                let mut keys = needed.get(key).cloned().unwrap_or_default();
                keys.sort_by_key(|key| Reverse(depth(key)));
                keys
            };
            let device = |device: &Device, is_undecided| HomeDevice {
                device: device.clone(),
                last_seen: None,
                depends_on: depends_on(&device.key),
                is_undecided,
            };
            let of_the_home = own.list.devices().map(|known| device(known, false));
            let undecided = own.list.undecided().map(|(known, _)| device(known, true));
            Ok(of_the_home.chain(undecided).collect::<Vec<_>>())
        })?;
        let db = self.db();
        let mut statement = db.prepare("SELECT seen FROM home_devices WHERE device = ?1")?;
        for known in &mut devices {
            let mut rows = statement.query([known.device.key.to_string()])?;
            if let Some(row) = rows.next()? {
                last_seen(known, decoded(row.get(0))?);
            }
        }
        Ok(devices)
    }

    /// Those that the player took out here, for as long as another device may not know.
    pub fn removed_devices(&self) -> Result<Vec<RemovedDevice>> {
        self.with_own(|own| {
            let removed = own.stored.untold.iter().map(|untold| RemovedDevice {
                name: untold.name.clone(),
                accepted_by: (own.list.devices())
                    .filter(|device| untold.devices.contains(&device.key))
                    .cloned()
                    .collect(),
            });
            Ok(removed
                .filter(|removed| !removed.accepted_by.is_empty())
                .collect())
        })
    }

    /// Notes that a device of the home has the list of this one: it knows who was taken out.
    pub fn told_device(&self, device: &PublicKey) -> Result<()> {
        self.with_own(|own| {
            let is_told = |untold: &Untold| !untold.devices.contains(device);
            if own.stored.untold.iter().all(is_told) {
                return Ok(());
            }
            own.change(|stored| {
                for untold in &mut stored.untold {
                    untold.devices.remove(device);
                }
                stored.untold.retain(|untold| !untold.devices.is_empty());
            })
        })
    }

    /// Notes that a device, of the home or of a friend, answered at `seen`.
    pub fn saw_device(&self, device: &PublicKey, seen: SystemTime) -> Result<()> {
        let is_of_the_home = self.with_own(|own| {
            if own.list.device(device).is_none() {
                let friends = &own.stored.friends;
                if friends.iter().any(|friend| friend.key == *device) {
                    own.change(|stored| {
                        for friend in &mut stored.friends {
                            if friend.key == *device {
                                friend.seen = Some(unix_seconds(seen));
                            }
                        }
                    })?;
                }
                return Ok(false);
            }
            Ok(true)
        })?;
        if !is_of_the_home {
            return Ok(());
        }
        self.db().execute(
            "INSERT INTO home_devices (device, seen) VALUES (?1, ?2)
             ON CONFLICT (device) DO UPDATE SET seen = excluded.seen",
            params![device.to_string(), unix_seconds(seen)],
        )?;
        Ok(())
    }

    /// The list of the devices of the home, to look at.
    pub fn device_list(&self) -> Result<DeviceList> {
        self.with_own(|own| Ok(own.list.clone()))
    }

    /// Changes the list of devices as the player asked: `change` gets the key that signs what
    /// it says. The list is stored before this returns, and stays as it was when it fails.
    pub fn change_devices<T>(
        &self,
        change: impl FnOnce(&mut DeviceList, &SecretKey) -> Result<T, ListError>,
    ) -> Result<Result<T, ListError>> {
        let changed = self.with_own(|own| {
            let mut list = own.list.clone();
            let changed = change(&mut list, &own.identity);
            if changed.is_ok() {
                let left: BTreeSet<_> = list.devices().map(|device| device.key).collect();
                let gone = own
                    .list
                    .devices()
                    .filter(|device| !left.contains(&device.key));
                let untold = gone.map(|device| Untold {
                    name: device.name.clone(),
                    devices: left.clone(),
                });
                let untold: Vec<_> = untold.collect();
                own.change(|stored| {
                    stored.follow(&list);
                    stored.untold.extend(untold);
                    stored.untold.retain(|untold| !untold.devices.is_empty());
                })?;
                own.list = list;
            }
            Ok(changed)
        })?;
        if changed.is_ok() {
            self.forget_games_given_to_former_friends();
            self.forget_absent_devices();
        }
        Ok(changed)
    }

    /// Takes in the list of another device, and tells who came and who went.
    pub fn learn_devices(&self, statements: &Statements) -> Result<Changes> {
        let changes = self.with_own(|own| {
            let mut list = own.list.clone();
            let changes = list.merge(statements);
            if changes.changed {
                own.change(|stored| stored.follow(&list))?;
                own.list = list;
            }
            Ok(changes)
        })?;
        if changes.changed {
            self.forget_games_given_to_former_friends();
        }
        if !changes.removed.is_empty() {
            self.forget_absent_devices();
        }
        Ok(changes)
    }

    /// The consoles of friends, which are not in the home.
    pub fn friends(&self) -> Result<Vec<FriendConsole>> {
        self.with_own(|own| Ok(own.stored.friends.clone()))
    }

    /// Remembers the console of a friend that was just paired. False when it cannot be one,
    /// or when there are too many.
    pub fn add_friend(&self, friend: &FriendConsole) -> Result<bool> {
        self.with_own(|own| {
            let mut friends = own.stored.friends.clone();
            friends.retain(|known| known.key != friend.key);
            let is_valid = is_device_name(&friend.name)
                && friend.key != friend.transport
                && !own.keys().contains(&friend.key)
                && own.list.device(&friend.key).is_none()
                && friends.len() < MAX_FRIENDS;
            if is_valid {
                friends.push(friend.clone());
                own.change(|stored| stored.friends = friends)?;
            }
            Ok(is_valid)
        })
    }

    /// False when there is no such friend.
    pub fn remove_friend(&self, key: &PublicKey) -> Result<bool> {
        self.forget_games_of(key)?;
        self.with_own(|own| {
            let is_friend = own.stored.friends.iter().any(|friend| friend.key == *key);
            if is_friend {
                own.change(|stored| stored.friends.retain(|friend| friend.key != *key))?;
            }
            Ok(is_friend)
        })
    }

    pub(super) fn is_friend(&self, key: &PublicKey) -> Result<bool> {
        self.with_own(|own| Ok(own.stored.friends.iter().any(|friend| friend.key == *key)))
    }

    /// Whether games may come from a device of the home: one that keeps them.
    pub(super) fn may_give_games(&self, from: &PublicKey) -> Result<bool> {
        self.with_own(|own| {
            let device = own.list.device(from);
            Ok(device.is_some_and(|device| device.kind.is_keeper()))
        })
    }

    /// Leaves the home: this console takes new keys and forgets what came from the others.
    /// What was played here stays, and so do the saves that wait beside one. Friends knew the
    /// old keys, and are to be paired again.
    ///
    /// The others are told with [`Library::change_devices`] before, by the removal of this
    /// console, which the list then has to be sent with.
    pub fn leave_home(&self) -> Result<()> {
        self.with_own(|own| {
            if own.stored.is_forgetting && own.list.devices().next().is_none() {
                // It is out, and has its new keys: only what came from the others is left.
                return Ok(());
            }
            let new = Stored::generate()?;
            let mut former = own.stored.former.clone();
            former.insert(own.key());
            let stored = Stored {
                name: own.stored.name.clone(),
                shows_games: own.stored.shows_games,
                former,
                games: own.stored.games,
                is_forgetting: true,
                unknown: own.stored.unknown.clone(),
                ..new
            };
            own.write(&stored)?;
            *own = Own::of(own.path.clone(), stored)?;
            Ok(())
        })?;
        self.finish_leaving()
    }

    /// Forgets what the home that this console left had given, if it is not done yet.
    pub(crate) fn finish_leaving(&self) -> Result<()> {
        if !self.home.directory.join(DEVICE_FILE).try_exists()?
            || !self.with_own(|own| Ok(own.stored.is_forgetting))?
        {
            return Ok(());
        }
        self.forget_home()?;
        self.with_own(|own| own.change(|stored| stored.is_forgetting = false))
    }

    pub(super) fn devices_digest(&self) -> Result<Digest> {
        self.with_own(|own| Ok(digest_as_sent(&own.stored.list)?))
    }
}

fn last_seen(known: &mut HomeDevice, seen: Option<i64>) {
    known.last_seen = seen.map(from_unix_seconds);
}
