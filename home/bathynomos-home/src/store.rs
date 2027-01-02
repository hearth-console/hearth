//! What the service answers to the other devices of the home: [`bathynomos_peer::Store`] over its
//! stores of saves and of games, and what the devices share beside these.
//!
//! The service has no player and plays nothing, so it never adds to what the devices tell
//! each other: it merges what each says with what it knows, by the rules that they all
//! follow, and gives the result to the next one. Two consoles that are never on together so
//! hear of each other.
//!
//! Every call blocks, and several can run at once. The locks here are held to look something
//! up or for a transaction of `home.db`, never while another file is read, written or synced.
//! They are taken in this order: what the service is, the claims of the saves, the database.

mod covers;
mod games;
#[cfg(test)]
mod imports;
mod saves;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use bathynomos_game_files::interrupt::Interrupt;
use bathynomos_peer::{
    CoverSize, Device, DeviceKind, DeviceList, GameKey, GameList, GameOffer, Item, Layout,
    ListError, Marks, MissingFile, Offer, Overview, Player, PublicKey, Reception, SaveHead,
    SaveKey, SaveOffer, SecretKey, Statement, Statements, Store, StoreError, StoreResult,
    digest_as_sent,
};
use bathynomos_save::Digest;
use rusqlite::Connection;
use tracing::{error, info, warn};

use self::covers::{Covers, SMALL};
use crate::database::{self, Database, Keys};
use crate::games::{Answer, Commit, Games, Purpose, Transfer, is_picture};
use crate::saves::{Arrival, Outcome, Saves};
use crate::shared::{devices, layouts, lists, marks, players, readers};
use crate::shelf::Shelf;

/// How long nothing comes of an item before its reception gives up its place to another one,
/// when the disk has no room for both. The bytes that came stay as long as there is room.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// The store of the home service.
pub struct HomeStore {
    database: Database,
    saves: Saves,
    games: Games,
    shelf: Option<Shelf>,
    /// Whether the list of the service's own games can be told: not before the first look at
    /// the directory that its owner names, whose games would seem gone.
    is_listed: AtomicBool,
    covers: Covers,
    own: Mutex<Own>,
    receiving: Mutex<HashMap<Item, Reserved>>,
    /// The digests of an overview, with the count of changes of `home.db` that they were made
    /// at.
    digests: Mutex<Option<(u64, Digests)>>,
}

/// What the service is to the other devices of its home.
struct Own {
    keys: Keys,
    list: DeviceList,
}

/// A device that the service knows, as the terminal shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HomeDevice {
    pub device: Device,
    /// Whether only devices that were removed vouch for it: nothing is exchanged with it until
    /// a player decides on a console.
    pub is_undecided: bool,
}

/// A player who can read on an application.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reader {
    row: i64,
    pub player: Player,
}

/// A game to bring here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Awaited {
    pub game: GameKey,
    /// Whether a player sends it here, to stay.
    pub is_sent: bool,
    /// The consoles that wait for it.
    pub wanted_by: BTreeSet<PublicKey>,
}

/// An item being received.
struct Reserved {
    /// When a device last asked something about it.
    used: Instant,
    incoming: Arc<Incoming>,
}

struct Incoming {
    what: What,
    /// The files that the device was told to send, and from which byte on.
    missing: Mutex<BTreeMap<Digest, MissingFile>>,
}

enum What {
    Save(Box<Arrival>),
    Game(Box<Transfer>),
}

/// What an overview says of the parts that `home.db` holds, but for the devices.
#[derive(Clone, Copy)]
struct Digests {
    players: Digest,
    marks: Digest,
    layouts: Digest,
    saves: Digest,
    wanted: Digest,
}

impl HomeStore {
    /// Opens every store in the directory `data`. `shelf` is the directory of games that the
    /// owner of the service names, and the files that only earlier saves have take at most
    /// `earlier_limit` bytes.
    pub fn open(data: &Path, shelf: Option<Shelf>, earlier_limit: u64) -> StoreResult<Self> {
        let database = Database::open(data)?;
        let saves = Saves::open(data, database.clone(), earlier_limit)?;
        let (keys, statements) = {
            let db = database.lock();
            (Keys::stored(&db)?, devices::statements(&db)?)
        };
        let list = DeviceList::restore(keys.identity.public(), statements);
        let store = Self {
            saves,
            games: Games::open(data)?,
            is_listed: AtomicBool::new(shelf.is_none()),
            shelf,
            covers: Covers::open(data).map_err(from_io)?,
            own: Mutex::new(Own { keys, list }),
            receiving: Mutex::default(),
            digests: Mutex::default(),
            database,
        };
        // What a stop kept from being done after a game came or left.
        let mut covers = lists::own_covers(&store.database.lock())?;
        covers.retain(|_, cover| cover.is_some_and(|cover| store.covers.has(&cover)));
        for game in store.games.list()?.games {
            let key = games::peer_key(&game.key());
            if !covers.contains_key(&key) {
                store.adopt_cover(&key)?;
            }
        }
        store.release_passing()?;
        if store.shelf.is_none() {
            store.forget_covers()?;
        }
        store.drop_covers()?;
        Ok(store)
    }

    /// `home.db`, for the parts of the service that no other device asks this store about.
    pub(crate) fn database(&self) -> Database {
        self.database.clone()
    }

    /// The two private keys of the service, which it proves itself with.
    pub fn keys(&self) -> StoreResult<Keys> {
        Ok(Keys::stored(&self.database.lock())?)
    }

    /// The other devices of the home, with those that nobody in the home vouches for.
    pub fn home_devices(&self) -> Vec<HomeDevice> {
        let own = lock(&self.own);
        let of = |device: &Device, is_undecided| HomeDevice {
            device: device.clone(),
            is_undecided,
        };
        let devices = own.list.devices().map(|device| of(device, false));
        let undecided = own.list.undecided().map(|(device, _)| of(device, true));
        devices.chain(undecided).collect()
    }

    /// The players who can be the reader of an application.
    pub fn readers(&self) -> StoreResult<Vec<Reader>> {
        let known = players::by_row(&self.database.lock())?;
        let readers = known
            .into_iter()
            .map(|(row, player)| Reader { row, player });
        Ok(readers.collect())
    }

    /// The reader who was chosen for each application, by the terminal or as the only one.
    pub fn chosen_readers(&self) -> StoreResult<HashMap<PublicKey, Reader>> {
        let (chosen, known) = {
            let db = self.database.lock();
            (readers::all(&db)?, players::by_row(&db)?)
        };
        let of = |(device, row)| {
            let player = known.get(&row)?.clone();
            Some((device, Reader { row, player }))
        };
        Ok(chosen.into_iter().filter_map(of).collect())
    }

    pub fn choose_reader(&self, device: &PublicKey, reader: &Reader) -> StoreResult<()> {
        self.change(|db| Ok(readers::choose(db, device, reader.row)?))
    }

    /// Whether a console is in the home, or waits for a player to say if it stays.
    pub fn has_a_console(&self) -> bool {
        let mut devices = self.home_devices().into_iter();
        devices.any(|known| known.device.kind == DeviceKind::Console)
    }

    /// Signs the entry of a device that the service was just paired with, which counts
    /// for the service alone. What a console says of the devices of the home is believed from
    /// then on.
    pub fn pair_with(&self, device: &Device) -> StoreResult<()> {
        self.change_devices(|list, key| list.add(key, device).map(drop))
    }

    /// Takes a device out of the home for ever. The service vouches for those that only this
    /// one had brought in, which it returns: they stay.
    pub fn remove_device(&self, device: &PublicKey) -> StoreResult<Vec<Device>> {
        let kept = self.change_devices(|list, key| {
            let kept: Vec<Device> = list.depending_on(device).cloned().collect();
            for kept in &kept {
                list.keep(key, &kept.key)?;
            }
            list.remove(key, device)?;
            Ok(kept)
        })?;
        self.forget_absent()?;
        Ok(kept)
    }

    fn change_devices<T>(
        &self,
        change: impl FnOnce(&mut DeviceList, &SecretKey) -> Result<T, ListError>,
    ) -> StoreResult<T> {
        let mut own = lock(&self.own);
        let mut list = own.list.clone();
        let changed = change(&mut list, &own.keys.identity).map_err(from_list)?;
        self.set_devices(&mut own, list)?;
        Ok(changed)
    }

    /// Stores `list`, and forgets what the devices that it removes said of games.
    fn set_devices(&self, own: &mut Own, list: DeviceList) -> StoreResult<()> {
        self.change(|db| {
            devices::set_statements(db, &list.statements())?;
            readers::forget_devices(db, |key| list.is_removed(key))?;
            Ok(lists::forget_devices(db, |key| list.is_removed(key))?)
        })?;
        own.list = list;
        Ok(())
    }

    /// Drops what was here for devices that are in the home no more.
    fn forget_absent(&self) -> StoreResult<()> {
        self.release_passing()?;
        self.drop_covers()
    }

    /// Whether another device took the service out of the home.
    pub fn is_removed(&self) -> bool {
        let own = lock(&self.own);
        own.list.is_removed(&own.list.own())
    }

    /// Forgets the devices of a home that the service is out of, and takes new keys, since
    /// that home never takes the old ones back. The saves and the games stay, for whichever
    /// home it is paired with next.
    pub fn leave_home(&self) -> StoreResult<()> {
        {
            let mut own = lock(&self.own);
            let keys = Keys::generate().map_err(database::Error::from)?;
            self.change(|db| {
                keys.replace(db)?;
                devices::set_statements(db, &Statements::default())?;
                readers::forget_devices(db, |_| true)?;
                Ok(lists::forget_devices(db, |_| true)?)
            })?;
            own.list = DeviceList::new(keys.identity.public());
            own.keys = keys;
        }
        self.forget_absent()
    }

    /// The games that a player sends here or that consoles wait for, but for those that are
    /// here already.
    pub fn awaited(&self) -> StoreResult<Vec<Awaited>> {
        let mut awaited: BTreeMap<GameKey, Awaited> = BTreeMap::new();
        let (wanted, sent) = {
            let db = self.database.lock();
            (lists::wanted(&db)?, lists::sent(&db)?)
        };
        let entry = |game: &GameKey| Awaited {
            game: game.clone(),
            is_sent: false,
            wanted_by: BTreeSet::new(),
        };
        for game in sent {
            let of = awaited.entry(game).or_insert_with_key(entry);
            of.is_sent = true;
        }
        for (game, console) in wanted {
            let of = awaited.entry(game).or_insert_with_key(entry);
            of.wanted_by.insert(console);
        }
        let is_here = |awaited: &Awaited| {
            let shelf = self.shelf.as_ref();
            games::is_here(
                &self.games,
                shelf.filter(|_| !awaited.is_sent),
                &awaited.game,
            )
        };
        Ok(awaited.into_values().filter(|it| !is_here(it)).collect())
    }

    /// Reads the games whose files changed since they came, and offers those that are whole.
    /// Takes minutes for large ones.
    pub fn check_doubtful(&self) {
        self.games.check_doubtful();
    }

    /// The revision of the list of the service's own games, once it can be told.
    pub fn list_revision(&self) -> StoreResult<Option<u64>> {
        Ok(self.own_list()?.map(|list| list.revision))
    }

    /// Looks at the directory of games that the owner names, and gives the time to wait
    /// before the next look. `None` without such a directory, or once `interrupt` is set.
    pub fn look(&self, interrupt: &Interrupt) -> StoreResult<Option<Duration>> {
        let Some(shelf) = &self.shelf else {
            return Ok(None);
        };
        let looked = shelf.look(interrupt);
        if !matches!(looked, Ok(None)) {
            // A directory that cannot be read has no games to give either.
            self.is_listed.store(true, Ordering::Relaxed);
        }
        let Some(look) = looked? else {
            return Ok(None);
        };
        let known = lists::own_covers(&self.database.lock())?;
        for game in look.list.games() {
            let key = GameKey {
                game: game.id(),
                version: game.version(),
            };
            if game.has_cover() && !known.contains_key(&key) {
                if interrupt.get().is_some() {
                    return Ok(None);
                }
                let cover = games::cover(&self.games, Some(shelf), &key)?;
                self.keep_if_small(&key, cover.as_deref())?;
            }
        }
        self.forget_covers()?;
        self.drop_covers()?;
        Ok(Some(look.next))
    }

    /// Forgets the small covers of own games that are here no more.
    fn forget_covers(&self) -> StoreResult<()> {
        let known = lists::own_covers(&self.database.lock())?;
        let listed = games::list(&self.games, self.shelf.as_ref(), &|_| None)?;
        let own: HashSet<GameKey> = listed.into_iter().map(|game| game.key).collect();
        self.change(|db| {
            for key in known.keys().filter(|key| !own.contains(key)) {
                lists::forget_own_cover(db, key)?;
            }
            Ok(())
        })
    }

    /// Runs `change` in one transaction of `home.db`.
    fn change<T>(&self, change: impl FnOnce(&Connection) -> StoreResult<T>) -> StoreResult<T> {
        let mut db = self.database.lock();
        let transaction = db.transaction().map_err(from_sql)?;
        let changed = change(&transaction)?;
        transaction.commit().map_err(from_sql)?;
        Ok(changed)
    }

    /// The list of the games of the service itself, with a revision that grows each time that
    /// the list is another one.
    fn own_list(&self) -> StoreResult<Option<GameList>> {
        if !self.is_listed.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let covers = lists::own_covers(&self.database.lock())?;
        let cover = |key: &GameKey| covers.get(key).copied().flatten();
        let games = games::list(&self.games, self.shelf.as_ref(), &cover)?;
        let digest = digest_as_sent(&games)?;
        let revision = lists::own_revision(&self.database.lock(), &digest)?;
        Ok(Some(GameList { revision, games }))
    }

    fn is_own(&self, device: &PublicKey) -> bool {
        lock(&self.own).list.own() == *device
    }

    fn digests(&self) -> StoreResult<Digests> {
        // Read first: a change that comes meanwhile makes these digests too old, never too new.
        let changes = self.database.lock().total_changes();
        if let Some((at, digests)) = *lock(&self.digests)
            && at == changes
        {
            return Ok(digests);
        }
        let digests = Digests {
            players: digest_as_sent(&self.players()?)?,
            marks: digest_as_sent(&self.marks()?)?,
            layouts: digest_as_sent(&self.layouts()?)?,
            saves: digest_as_sent(&self.saves()?)?,
            wanted: digest_as_sent(&self.wanted()?)?,
        };
        *lock(&self.digests) = Some((changes, digests));
        Ok(digests)
    }

    /// Takes a small cover that is here for the service's own copy of a game, so that it
    /// stays when the console that gave it no longer has the game.
    fn adopt_cover(&self, key: &GameKey) -> StoreResult<()> {
        if !self.games.keeps(&games::own_key(key)) {
            return Ok(());
        }
        self.change(|db| {
            let cover = lists::covers_of_game(db, key)?
                .into_iter()
                .find(|cover| self.covers.has(cover));
            match cover {
                Some(cover) => Ok(lists::set_own_cover(db, key, Some(&cover))?),
                None => Ok(()),
            }
        })
    }

    /// Uses the full cover of an own game as its small one, if it is small enough. This
    /// program reads no picture, so it cannot make a smaller one of it.
    fn keep_if_small(&self, key: &GameKey, cover: Option<&[u8]>) -> StoreResult<()> {
        let small = cover.filter(|image| image.len() <= SMALL && is_picture(image));
        let kept = match small {
            Some(image) => {
                let digest = Digest::of(image);
                let is_kept = self.covers.keep(digest, image).map_err(from_io)?;
                is_kept.then_some(digest)
            }
            None => None,
        };
        Ok(lists::set_own_cover(
            &self.database.lock(),
            key,
            kept.as_ref(),
        )?)
    }

    /// Deletes the small covers of games that no list has any more.
    fn drop_covers(&self) -> StoreResult<()> {
        let named = lists::named_covers(&self.database.lock())?;
        self.covers.retain(&named);
        Ok(())
    }

    /// Deletes the games that only pass through and that nobody waits for any more: each
    /// console that asked for one has it, or left the home.
    fn release_passing(&self) -> StoreResult<()> {
        for key in self.games.passing()? {
            let peer_key = games::peer_key(&key);
            self.keep_sent(&peer_key)?;
            let is_awaited = {
                let db = self.database.lock();
                lists::is_wanted(&db, &peer_key)? || lists::is_sent(&db, &peer_key)?
            };
            if !is_awaited && self.games.forget_passing(&key)? {
                info!(game = %key.id, "a game that passed through leaves");
            }
        }
        Ok(())
    }

    fn receive_once(&self, offer: &Offer) -> StoreResult<Result<Incoming, Reception>> {
        match offer {
            Offer::Save(offer) => self.receive_save(offer),
            Offer::Game(offer) => self.receive_game(offer),
        }
    }

    fn receive_save(&self, offer: &SaveOffer) -> StoreResult<Result<Incoming, Reception>> {
        use crate::saves::Answer;
        let mut answer = saves::receive(&self.saves, offer)?;
        // What came of a game can come again.
        if let Answer::NoRoom { lacking } = answer
            && self.games.give_up(lacking)?
        {
            answer = saves::receive(&self.saves, offer)?;
        }
        Ok(match answer {
            Answer::Wanted(arrival) => {
                let missing = arrival.missing().into_iter().map(|file| MissingFile {
                    digest: file.digest,
                    size: file.size,
                    held: file.received,
                });
                Ok(Incoming::new(missing, What::Save(arrival)))
            }
            Answer::AlreadyHere | Answer::Older => Err(Reception::AlreadyHere),
            Answer::NoRoom { .. } => Err(Reception::NoRoom),
            Answer::Refused(_) => Err(Reception::Refused),
        })
    }

    fn receive_game(&self, offer: &GameOffer) -> StoreResult<Result<Incoming, Reception>> {
        let key = &offer.listed.key;
        if offer.contents.digest() != key.version {
            error!(game = %key.game, "a game is refused: its version is not that of its files");
            return Ok(Err(Reception::Refused));
        }
        let (is_sent, is_wanted) = {
            let db = self.database.lock();
            (lists::is_sent(&db, key)?, lists::is_wanted(&db, key)?)
        };
        let purpose = match (is_sent, is_wanted) {
            (true, _) => Purpose::Kept,
            (false, true) => Purpose::Passing,
            (false, false) => return Ok(Err(Reception::Refused)),
        };
        Ok(
            match self.games.offer(&games::to_store(offer.clone()), purpose)? {
                Answer::Accepted(transfer) => {
                    let missing = transfer.missing().into_iter().map(|file| MissingFile {
                        digest: file.digest,
                        size: file.size,
                        held: file.offset,
                    });
                    Ok(Incoming::new(missing, What::Game(transfer)))
                }
                Answer::AlreadyHere => {
                    self.game_came(key)?;
                    Err(Reception::AlreadyHere)
                }
                Answer::UnderWay => return Err(crate::games::Error::Busy.into()),
                Answer::NoRoom { needed, room } => {
                    warn!(game = %key.game, needed, room, "no room for a game");
                    Err(Reception::NoRoom)
                }
                Answer::Refused(refusal) => {
                    error!(game = %key.game, %refusal, "a game is refused");
                    lists::forget_sent(&self.database.lock(), key)?;
                    Err(Reception::Refused)
                }
            },
        )
    }

    /// What is left to do once a game is in the store.
    fn game_came(&self, key: &GameKey) -> StoreResult<()> {
        self.keep_sent(key)?;
        // Its console may have found it elsewhere meanwhile.
        self.release_passing()
    }

    /// Makes a game stay that is here, if a player sends it. It may have come before that, to
    /// pass through.
    fn keep_sent(&self, key: &GameKey) -> StoreResult<()> {
        let is_sent = lists::is_sent(&self.database.lock(), key)?;
        if !is_sent {
            return Ok(());
        }
        let is_kept = match self.games.keep(&games::own_key(key)) {
            // It is looked at again once it came, and whenever a game leaves.
            Err(crate::games::Error::Busy) => false,
            kept => kept?,
        };
        if is_kept {
            self.adopt_cover(key)?;
            lists::forget_sent(&self.database.lock(), key)?;
        }
        Ok(())
    }

    /// Gives up the receptions of which nothing came for a while, but not the bytes that did.
    /// False when there is none.
    fn drop_idle(&self) -> bool {
        let now = SystemTime::now();
        let is_idle = |reserved: &Reserved| {
            let written = reserved.incoming.written();
            reserved.used.elapsed() >= IDLE
                && written.is_none_or(|at| now.duration_since(at).is_ok_and(|age| age >= IDLE))
        };
        let idle: Vec<Reserved> = lock(&self.receiving)
            .extract_if(|_, reserved| is_idle(reserved))
            .map(|(_, reserved)| reserved)
            .collect();
        !idle.is_empty()
    }

    fn incoming(&self, item: &Item) -> StoreResult<Arc<Incoming>> {
        let mut receiving = lock(&self.receiving);
        let reserved = receiving.get_mut(item).ok_or(StoreError::Gone)?;
        reserved.used = Instant::now();
        Ok(reserved.incoming.clone())
    }

    /// Ends the reception of an item. What it holds is given up when the caller drops it.
    fn end(&self, item: &Item) -> Option<Arc<Incoming>> {
        let ended = lock(&self.receiving).remove(item);
        ended.map(|reserved| reserved.incoming)
    }
}

impl Incoming {
    fn new(missing: impl Iterator<Item = MissingFile>, what: What) -> Self {
        let missing = missing.map(|file| (file.digest, file)).collect();
        Self {
            what,
            missing: Mutex::new(missing),
        }
    }

    fn missing(&self) -> Vec<MissingFile> {
        lock(&self.missing).values().cloned().collect()
    }

    fn missing_file(&self, digest: &Digest) -> StoreResult<MissingFile> {
        let file = lock(&self.missing).get(digest).cloned();
        file.ok_or(StoreError::Gone)
    }

    fn sink(&self, digest: &Digest) -> StoreResult<File> {
        let held = self.missing_file(digest)?.held;
        Ok(match &self.what {
            What::Save(arrival) => arrival.sink(digest, held)?,
            What::Game(transfer) => transfer.sink(digest, held)?,
        })
    }

    fn received(&self, digest: &Digest) -> StoreResult<()> {
        let received: StoreResult<()> = match &self.what {
            What::Save(arrival) => arrival.received(digest).map_err(Into::into),
            What::Game(transfer) => transfer.received(digest).map_err(Into::into),
        };
        if let Some(file) = lock(&self.missing).get_mut(digest) {
            match received {
                Ok(()) => file.held = file.size,
                // What came of it is deleted: it comes again from its start.
                Err(StoreError::Damaged) => file.held = 0,
                Err(_) => {}
            }
        }
        received
    }

    /// Keeps the bytes of small files, which come one after the other.
    fn learn(&self, digests: &[Digest], mut bytes: &[u8]) -> StoreResult<()> {
        let mut is_damaged = false;
        for digest in digests {
            let file = self.missing_file(digest)?;
            let size = usize::try_from(file.size).map_err(|_| StoreError::Damaged)?;
            let held = usize::try_from(file.held).map_err(|_| StoreError::Damaged)?;
            let (whole, rest) = bytes.split_at_checked(size).ok_or(StoreError::Damaged)?;
            let to_come = whole.get(held..).ok_or(StoreError::Damaged)?;
            if !to_come.is_empty() {
                self.sink(digest)?.write_all(to_come).map_err(from_io)?;
            }
            match self.received(digest) {
                Err(StoreError::Damaged) => is_damaged = true,
                received => received?,
            }
            bytes = rest;
        }
        if is_damaged {
            Err(StoreError::Damaged)
        } else {
            Ok(())
        }
    }

    fn written(&self) -> Option<SystemTime> {
        match &self.what {
            What::Save(arrival) => arrival.written(),
            What::Game(transfer) => transfer.written(),
        }
    }
}

impl Store for HomeStore {
    fn overview(&self) -> StoreResult<Overview> {
        let own = self.own_list()?;
        let key = lock(&self.own).list.own();
        let digests = self.digests()?;
        let mut games = lists::revisions(&self.database.lock())?;
        games.extend(own.map(|list| (key, list.revision)));
        Ok(Overview {
            devices: digest_as_sent(&self.devices()?)?,
            players: digests.players,
            marks: digests.marks,
            layouts: digests.layouts,
            saves: digests.saves,
            wanted: digests.wanted,
            games,
        })
    }

    fn devices(&self) -> StoreResult<Statements> {
        Ok(lock(&self.own).list.statements())
    }

    fn learn_devices(&self, statements: Statements) -> StoreResult<()> {
        {
            let mut own = lock(&self.own);
            let mut merged = own.list.clone();
            if !merged.merge(&statements).changed {
                return Ok(());
            }
            self.set_devices(&mut own, merged)?;
        }
        self.forget_absent()
    }

    fn players(&self) -> StoreResult<Vec<Player>> {
        Ok(players::all(&self.database.lock())?)
    }

    fn learn_players(&self, players: Vec<Player>) -> StoreResult<()> {
        Ok(self.saves.change(|db| players::learn(db, &players))?)
    }

    fn marks(&self) -> StoreResult<Vec<Marks>> {
        Ok(marks::all(&self.database.lock())?)
    }

    fn learn_marks(&self, marks: Vec<Marks>) -> StoreResult<()> {
        self.change(|db| Ok(marks::learn(db, &marks)?))
    }

    fn layouts(&self) -> StoreResult<Vec<Layout>> {
        Ok(layouts::all(&self.database.lock())?)
    }

    fn learn_layouts(&self, layouts: Vec<Layout>) -> StoreResult<()> {
        self.change(|db| Ok(layouts::learn(db, &layouts)?))
    }

    fn saves(&self) -> StoreResult<Vec<SaveHead>> {
        saves::heads(&self.saves)
    }

    fn lacking(&self, _from: &PublicKey, heads: Vec<SaveHead>) -> StoreResult<Vec<SaveKey>> {
        saves::lacking(&self.saves, heads)
    }

    fn earlier_saves(&self, of: &SaveKey) -> StoreResult<Vec<SaveOffer>> {
        saves::earlier(&self.saves, of)
    }

    fn games(&self, device: &PublicKey) -> StoreResult<Option<Statement>> {
        if self.is_own(device) {
            let Some(list) = self.own_list()? else {
                return Ok(None);
            };
            let signed = list.sign(&lock(&self.own).keys.identity);
            return Ok(Some(signed.map_err(from_list)?));
        }
        Ok(lists::list(&self.database.lock(), device)?)
    }

    fn learn_games(&self, device: &PublicKey, list: Statement) -> StoreResult<()> {
        if self.is_own(device) {
            let Some(list) = GameList::said_by(device, &list) else {
                return Ok(());
            };
            return self.change(|db| Ok(lists::pass_own_revision(db, list.revision)?));
        }
        {
            let own = lock(&self.own);
            if own.list.is_removed(device) {
                return Ok(());
            }
            self.change(|db| Ok(lists::learn(db, device, &list)?))?;
        }
        self.forget_absent()
    }

    fn lacking_covers(&self, device: &PublicKey) -> StoreResult<Vec<GameKey>> {
        let named = lists::covers_of_device(&self.database.lock(), device)?;
        let lacking = named
            .into_iter()
            .filter(|(_, cover)| self.covers.lacks(cover));
        Ok(lacking.map(|(key, _)| key).collect())
    }

    fn cover(&self, game: &GameKey, size: CoverSize) -> StoreResult<Option<Vec<u8>>> {
        if size == CoverSize::Full {
            return games::cover(&self.games, self.shelf.as_ref(), game);
        }
        let named = lists::covers_of_game(&self.database.lock(), game)?;
        for cover in named {
            if let Some(image) = self.covers.read(&cover).map_err(from_io)? {
                return Ok(Some(image));
            }
        }
        // A lost one is no longer told of; the next look makes that of a named game again.
        lists::forget_own_cover(&self.database.lock(), game)?;
        Ok(None)
    }

    fn learn_cover(&self, game: &GameKey, size: CoverSize, image: Vec<u8>) -> StoreResult<()> {
        if size == CoverSize::Full {
            self.games.set_cover(&games::own_key(game), &image)?;
            return if lists::covers_of_game(&self.database.lock(), game)?.is_empty() {
                self.keep_if_small(game, Some(&image))
            } else {
                Ok(())
            };
        }
        let digest = Digest::of(&image);
        if !lists::covers_of_game(&self.database.lock(), game)?.contains(&digest) {
            return Err(StoreError::Damaged);
        }
        if image.len() > SMALL || !is_picture(&image) {
            self.covers.refuse(digest);
            return Err(StoreError::Other("not a small cover".to_owned()));
        }
        if !self.covers.keep(digest, &image).map_err(from_io)? {
            return Err(StoreError::NoRoom);
        }
        self.adopt_cover(game)
    }

    /// Nobody plays here, so nothing is asked for.
    fn wanted(&self) -> StoreResult<Vec<GameKey>> {
        Ok(Vec::new())
    }

    fn learn_wanted(&self, from: &PublicKey, games: Vec<GameKey>) -> StoreResult<()> {
        {
            let own = lock(&self.own);
            if own.list.is_removed(from) {
                return Ok(());
            }
            self.change(|db| Ok(lists::learn_wanted(db, from, &games)?))?;
        }
        self.release_passing()
    }

    fn offer(&self, item: &Item) -> StoreResult<Option<Offer>> {
        match item {
            Item::Save(key) => {
                let Some(save) = saves::find(&self.saves, key)? else {
                    return Ok(None);
                };
                Ok(saves::offer(&self.saves, key, save)?.map(Offer::Save))
            }
            Item::Game(key) => {
                let covers = lists::own_covers(&self.database.lock())?;
                let cover = |key: &GameKey| covers.get(key).copied().flatten();
                let offer = games::offer(&self.games, self.shelf.as_ref(), key, &cover)?;
                Ok(offer.map(Offer::Game))
            }
        }
    }

    fn source(&self, item: &Item, digest: &Digest) -> StoreResult<File> {
        match item {
            Item::Save(key) => {
                let save = saves::find(&self.saves, key)?.ok_or(StoreError::Gone)?;
                let contents = self.saves.contents(save.id)?.ok_or(StoreError::Gone)?;
                if !contents.files().iter().any(|(file, _)| file == digest) {
                    return Err(StoreError::Gone);
                }
                Ok(self.saves.open_file(digest)?)
            }
            Item::Game(key) => games::source(&self.games, self.shelf.as_ref(), key, digest),
        }
    }

    fn small_files(&self, item: &Item, digests: &[Digest]) -> StoreResult<Vec<u8>> {
        match item {
            Item::Save(key) => {
                let save = saves::find(&self.saves, key)?.ok_or(StoreError::Gone)?;
                let contents = self.saves.contents(save.id)?.ok_or(StoreError::Gone)?;
                games::read_small(&contents, digests, |digest, _| {
                    Ok(self.saves.open_file(digest)?)
                })
            }
            Item::Game(key) => games::small_files(&self.games, self.shelf.as_ref(), key, digests),
        }
    }

    fn receive(&self, _from: &PublicKey, offer: Offer) -> StoreResult<Reception> {
        let item = offer.item();
        // The device that sent it before was cut, or another one takes over from it.
        drop(self.end(&item));
        let mut answer = self.receive_once(&offer)?;
        if matches!(answer, Err(Reception::NoRoom)) && self.drop_idle() {
            answer = self.receive_once(&offer)?;
        }
        let incoming = match answer {
            Ok(incoming) => incoming,
            Err(reception) => return Ok(reception),
        };
        let missing = incoming.missing();
        let reserved = Reserved {
            used: Instant::now(),
            incoming: Arc::new(incoming),
        };
        let replaced = lock(&self.receiving).insert(item, reserved);
        drop(replaced);
        Ok(Reception::Missing(missing))
    }

    fn sink(&self, item: &Item, digest: &Digest) -> StoreResult<File> {
        self.incoming(item)?.sink(digest)
    }

    fn received(&self, item: &Item, digest: &Digest) -> StoreResult<()> {
        self.incoming(item)?.received(digest)
    }

    fn learn_small_files(
        &self,
        item: &Item,
        digests: &[Digest],
        bytes: Vec<u8>,
    ) -> StoreResult<()> {
        self.incoming(item)?.learn(digests, &bytes)
    }

    fn commit(&self, item: &Item) -> StoreResult<()> {
        let incoming = self.end(item).ok_or(StoreError::Gone)?;
        match (&incoming.what, item) {
            (What::Save(arrival), _) => match arrival.commit()? {
                Outcome::Kept | Outcome::AlreadyHere | Outcome::Older => Ok(()),
                Outcome::Incomplete => Err(StoreError::Other("a file is missing".to_owned())),
                Outcome::Refused(refusal) => Err(StoreError::Other(refusal.to_string())),
            },
            (What::Game(transfer), Item::Game(key)) => {
                if let Commit::Missing(missing) = transfer.commit()? {
                    warn!(game = %key.game, files = missing.len(), "a game lacks files");
                    return Err(StoreError::Damaged);
                }
                drop(incoming);
                self.game_came(key)
            }
            (What::Game(_), Item::Save(_)) => Err(StoreError::Gone),
        }
    }

    fn abandon(&self, item: &Item) -> StoreResult<()> {
        let incoming = self.end(item);
        if let Some(What::Save(arrival)) = incoming.as_deref().map(|incoming| &incoming.what) {
            arrival.abandon()?;
        }
        drop(incoming);
        if let Item::Game(key) = item {
            lists::forget_sent(&self.database.lock(), key)?;
            self.games.discard(&games::own_key(key))?;
        }
        Ok(())
    }

    fn take_game(&self, from: &PublicKey, game: &GameKey) -> StoreResult<bool> {
        if !self.games.has(&games::own_key(game)) {
            let room = self.games.room()?;
            // Without a list that has it, the offer tells its size.
            let size = lists::listed_size(&self.database.lock(), from, game)?;
            if size.is_some_and(|size| size > room) {
                return Ok(false);
            }
        }
        {
            let own = lock(&self.own);
            if own.list.is_removed(from) || !lists::expect_sent(&self.database.lock(), from, game)?
            {
                return Ok(false);
            }
        }
        self.keep_sent(game)?;
        Ok(true)
    }

    fn keeps_game(&self, game: &GameKey) -> StoreResult<bool> {
        let key = games::own_key(game);
        Ok(self.games.keeps(&key) && self.games.verify(&key)? && self.games.keeps(&key))
    }

    fn remove_game(&self, game: &GameKey) -> StoreResult<bool> {
        let key = games::own_key(game);
        if !self.games.holds(&key) {
            return Ok(false);
        }
        self.games.remove(&key)?;
        lists::forget_own_cover(&self.database.lock(), game)?;
        self.drop_covers()?;
        Ok(true)
    }
}

fn from_list(error: ListError) -> StoreError {
    StoreError::Other(error.to_string())
}

fn from_io(error: io::Error) -> StoreError {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => StoreError::NoRoom,
        _ => StoreError::Io(error),
    }
}

fn from_sql(error: rusqlite::Error) -> StoreError {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DiskFull) => StoreError::NoRoom,
        _ => StoreError::Other(error.to_string()),
    }
}

impl From<database::Error> for StoreError {
    fn from(error: database::Error) -> Self {
        match error {
            database::Error::Io(error) => from_io(error),
            database::Error::Sql(error) => from_sql(error),
            error => Self::Other(error.to_string()),
        }
    }
}

/// A panic elsewhere leaves nothing half done here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
