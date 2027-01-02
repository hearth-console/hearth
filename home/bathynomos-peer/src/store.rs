//! What a device keeps of its home. The library of a console and the home service each have
//! their own; this crate says when to read and to write it.

use std::collections::BTreeMap;
use std::fs::File;
use std::io;

use bathynomos_save::Digest;
use serde::{Deserialize, Serialize};

use crate::devices::{Statement, Statements};
use crate::key::PublicKey;
use crate::shared::{
    CoverSize, GameKey, GameOffer, Layout, Marks, Player, SaveHead, SaveKey, SaveOffer,
};

/// The digest of a value as it is sent, which tells whether it changed.
pub fn digest_as_sent(value: &(impl Serialize + ?Sized)) -> io::Result<Digest> {
    Ok(Digest::of(&serde_json::to_vec(value)?))
}

/// The digest of each part of what a device holds, as [`digest_as_sent`] makes it: another
/// device asks only for those that changed since it last did.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Overview {
    pub devices: Digest,
    pub players: Digest,
    pub marks: Digest,
    pub layouts: Digest,
    pub saves: Digest,
    pub wanted: Digest,
    /// The revision of the list of games of each device, as far as this one knows it.
    pub games: BTreeMap<PublicKey, u64>,
}

/// Something made of files that goes from one device to another.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Item {
    Save(SaveKey),
    Game(GameKey),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Offer {
    Save(SaveOffer),
    Game(GameOffer),
}

impl Offer {
    pub fn item(&self) -> Item {
        match self {
            Self::Save(offer) => Item::Save(offer.key()),
            Self::Game(offer) => Item::Game(offer.listed.key.clone()),
        }
    }
}

/// What a store answers to an offer.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reception {
    /// It takes it, and lacks these files. None is missing when it has them all from other
    /// saves or games.
    Missing(Vec<MissingFile>),
    /// It has it, or something newer.
    AlreadyHere,
    NoRoom,
    /// It does not want it, or cannot use it.
    Refused,
}

/// Bytes of a file at most that comes with others, in one request.
pub const SMALL_FILE: u64 = 1 << 20;

/// Bytes of the files of one request at most, and how many they are: few enough for a hard disk
/// that seeks each to be done before the other device gives up.
pub const SMALL_FILES_BYTES: u64 = 4 << 20;
pub const SMALL_FILES_COUNT: usize = 256;

/// A file to fetch, from where a transfer that was cut stopped.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MissingFile {
    pub digest: Digest,
    pub size: u64,
    /// The bytes that are already there.
    pub held: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("no room left")]
    NoRoom,
    /// The bytes are not those that were announced. What was received is deleted.
    #[error("a file is damaged")]
    Damaged,
    #[error("not here any more")]
    Gone,
    #[error("{0}")]
    Other(String),
}

pub type StoreResult<T> = Result<T, StoreError>;

/// Where a device keeps what it shares. Its calls block, and may come from several threads at
/// once. What it takes in is durable when a call returns. Nothing it is given was checked,
/// but for the device it comes from.
pub trait Store: Send + Sync + 'static {
    fn overview(&self) -> StoreResult<Overview>;

    fn devices(&self) -> StoreResult<Statements>;
    /// Takes in the list of another device.
    fn learn_devices(&self, statements: Statements) -> StoreResult<()>;

    /// The players that this device shares, and those it only passes on.
    fn players(&self) -> StoreResult<Vec<Player>>;
    fn learn_players(&self, players: Vec<Player>) -> StoreResult<()>;

    fn marks(&self) -> StoreResult<Vec<Marks>>;
    fn learn_marks(&self, marks: Vec<Marks>) -> StoreResult<()>;

    fn layouts(&self) -> StoreResult<Vec<Layout>>;
    fn learn_layouts(&self, layouts: Vec<Layout>) -> StoreResult<()>;

    /// Every save that this device can give, those that wait for a choice included.
    fn saves(&self) -> StoreResult<Vec<SaveHead>>;
    /// Those of `heads`, which `from` tells of, that this device lacks, most useful first.
    fn lacking(&self, from: &PublicKey, heads: Vec<SaveHead>) -> StoreResult<Vec<SaveKey>>;
    /// The earlier saves of a player for a game.
    fn earlier_saves(&self, of: &SaveKey) -> StoreResult<Vec<SaveOffer>>;

    /// The last list of games that this device has of `device`.
    fn games(&self, device: &PublicKey) -> StoreResult<Option<Statement>>;
    /// Takes in a list that is said to be that of `device`: [`GameList::said_by`] tells.
    ///
    /// [`GameList::said_by`]: crate::GameList::said_by
    fn learn_games(&self, device: &PublicKey, list: Statement) -> StoreResult<()>;
    /// The small covers of the known lists that this device lacks.
    fn lacking_covers(&self, device: &PublicKey) -> StoreResult<Vec<GameKey>>;
    fn cover(&self, game: &GameKey, size: CoverSize) -> StoreResult<Option<Vec<u8>>>;
    fn learn_cover(&self, game: &GameKey, size: CoverSize, image: Vec<u8>) -> StoreResult<()>;

    /// The games that a player asked for on this device, and that did not come yet.
    fn wanted(&self) -> StoreResult<Vec<GameKey>>;
    /// Takes in all that `from` asks for now, in the place of what it asked for before.
    fn learn_wanted(&self, from: &PublicKey, games: Vec<GameKey>) -> StoreResult<()>;

    /// What this device gives of `item`; `None` once it has it no more.
    fn offer(&self, item: &Item) -> StoreResult<Option<Offer>>;
    /// A file of `item`, to read.
    fn source(&self, item: &Item, digest: &Digest) -> StoreResult<File>;
    /// The bytes of small files of `item`, one file after the other, each of the size that the
    /// offer tells: one that changed since only spoils itself. It fails for more than
    /// [`SMALL_FILES_BYTES`] of them.
    fn small_files(&self, item: &Item, digests: &[Digest]) -> StoreResult<Vec<u8>>;

    /// Says what of an offer from `from` it lacks, and makes ready to receive it. An offer
    /// that was cut is taken up again where it stopped.
    fn receive(&self, from: &PublicKey, offer: Offer) -> StoreResult<Reception>;
    /// A missing file of an item being received, open for writing, which goes on after the
    /// bytes already held.
    fn sink(&self, item: &Item, digest: &Digest) -> StoreResult<File>;
    /// Checks a file that was received whole.
    fn received(&self, item: &Item, digest: &Digest) -> StoreResult<()>;
    /// Keeps missing files of an item being received, whose bytes come one file after the other.
    /// When one is damaged, it keeps the others.
    fn learn_small_files(&self, item: &Item, digests: &[Digest], bytes: Vec<u8>)
    -> StoreResult<()>;
    /// Puts in place an item whose files are all there.
    fn commit(&self, item: &Item) -> StoreResult<()>;
    /// Drops what was received of an item that is no longer wanted.
    fn abandon(&self, item: &Item) -> StoreResult<()>;

    /// A console sends a game here, which is to be fetched from it. False without room, or on
    /// a device that takes none.
    fn take_game(&self, from: &PublicKey, game: &GameKey) -> StoreResult<bool>;
    /// Whether the game is here whole, in a store that the device alone manages, so that the
    /// console that sent it may delete its own.
    fn keeps_game(&self, game: &GameKey) -> StoreResult<bool>;
    /// Deletes a game, as a console asks of the home service. False when it is not its own to
    /// delete.
    fn remove_game(&self, game: &GameKey) -> StoreResult<bool>;
}
