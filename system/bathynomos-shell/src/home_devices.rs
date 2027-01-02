//! What the shell shows of the devices of the home, and what it asks of them
//! ([ADR 0070](../../../docs/adr/0070-one-home-of-paired-devices.md)).
//!
//! The state machine sends a [`Command`] and is told by [`Report`]s. What answers them keeps the
//! list of the devices, signs its entries and speaks to the program that faces the network: none
//! of its keys, addresses or messages come here.

use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bathynomos_games::{GameId, ProfileId, SystemId};
use bathynomos_library::{Game, ProfileName};

/// The longest name of a device, in characters.
pub const MAX_NAME: usize = 32;

/// A device of the home, by the number that it keeps for as long as it is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(pub [u8; 32]);

/// What a device is. Another kind takes no part in what the console shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    Console,
    /// A server of the home, without a screen or a player of its own.
    Server,
}

/// When a device last answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Seen {
    Now,
    At(SystemTime),
    /// It never did since this console knows it.
    Never,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Device {
    pub id: DeviceId,
    pub kind: DeviceKind,
    pub name: String,
    pub seen: Seen,
    /// The devices without which it would not be in the home, the one that added it first; none
    /// when this console added it, or several did.
    pub depends_on: Vec<DeviceId>,
}

/// A console of a friend, outside the home. Only this console knows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Friend {
    pub id: DeviceId,
    pub name: String,
    pub seen: Seen,
}

/// A device taken out of the home, until every other one knows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Removed {
    pub name: String,
    /// The names of those that still accept it.
    pub accepted_by: Vec<String>,
}

/// A player that the home knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub id: ProfileId,
    pub name: ProfileName,
    pub avatar: String,
}

/// A player that was not matched yet: until then, nothing of theirs is shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownPlayer {
    pub player: Player,
    pub plays_on: PlaysOn,
    /// Those that they may be.
    pub same_as: Vec<Player>,
}

/// Where an [`UnknownPlayer`] plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaysOn {
    ThisConsole,
    /// The only other console of the home, by its name.
    Console(String),
    /// One of the others: nothing tells which.
    AnotherConsole,
}

/// Who an [`UnknownPlayer`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerAnswer {
    SameAs(ProfileId),
    /// They play on this console and on the others.
    Add,
    /// They stay on the console that they play on.
    KeepApart,
}

/// This console and the devices that it shares with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Home {
    /// The name that the others give this console.
    pub name: String,
    /// Whether they are told which games it has.
    pub shows_games: bool,
    /// By their names.
    pub devices: Vec<Device>,
    pub friends: Vec<Friend>,
    pub removed: Vec<Removed>,
    /// Those that only a removed device had added: they share nothing until the player says
    /// whether they stay.
    pub undecided: Vec<Device>,
    pub players: Vec<UnknownPlayer>,
}

/// A device that looks for others, as this console does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Found {
    pub id: FoundId,
    pub name: String,
}

/// By its place in the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FoundId(pub u64);

/// The six digits that both screens show.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Digits(pub [u8; 6]);

impl fmt::Debug for Digits {
    /// They stay out of the journal.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Digits(..)")
    }
}

/// The device at the other end, as it presents itself: only the player knows what it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Other {
    pub kind: DeviceKind,
    pub name: String,
}

/// What the player adds a device as. Its rights follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddAs {
    /// Of the home, of the kind that it presents itself as.
    Member,
    /// The console of a friend.
    Friend,
}

/// Why a device was not added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotAdded {
    /// A player said that the digits differ.
    DigitsDiffer,
    /// The other end gave up.
    Refused,
    /// Both are copies of the same console.
    SameConsole,
    Lost,
    /// Nothing answers at the address typed.
    NotFound,
    /// It belongs to another home, which it has to leave first.
    InAnotherHome,
    /// The console could not keep it.
    Failed,
}

/// What the shell asks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Command {
    /// Names this console.
    Rename(String),
    /// Names another device of the home.
    RenameDevice(DeviceId, String),
    ShowGames(bool),
    /// Lets the devices that also look for others find this console, and looks for them.
    /// [`Report::Found`] tells which.
    Look,
    /// Ends it, and what was begun with one of them.
    StopLooking,
    Meet(FoundId),
    /// The same with the one at an address that the player typed.
    MeetAt(String),
    /// Whether the digits are the same on both screens.
    Compared(bool),
    Add(AddAs),
    /// Takes a device out for ever, with those it had added that do not stay.
    Remove {
        device: DeviceId,
        with: Vec<DeviceId>,
    },
    ForgetFriend(DeviceId),
    /// Keeps one of [`Home::undecided`], or takes it out.
    Decide {
        device: DeviceId,
        stays: bool,
    },
    Leave,
    Match(ProfileId, PlayerAnswer),
    /// Readies the save that the player starts the game with. [`Report::Save`] answers it.
    PrepareSave(ProfileId, GameId),
    /// The same, once the player has chosen one of [`SaveState::Differ`]. The others go to the
    /// earlier saves.
    ChooseSave(ProfileId, GameId, SaveId),
    /// The earlier saves of this game show, or none do any more. [`Report::EarlierSaves`]
    /// answers, and again after each change of them.
    FollowEarlierSaves(Option<(ProfileId, GameId)>),
    /// Goes back to one of them, by its number, here and on the other consoles. The save that it
    /// replaces goes to the earlier ones.
    ReturnToSave(ProfileId, GameId, u64),
    /// Deletes what the player saved of a game, with its earlier saves, on every device.
    /// [`Report::DeletedEverywhere`] answers it: it is not done if one came from another device
    /// that is not among those `known` to the player.
    DeleteSaveEverywhere {
        player: ProfileId,
        game: GameId,
        known: BTreeSet<SaveId>,
    },
    /// Asks the devices that answer for the full covers of these games of
    /// [`Report::Elsewhere`], which shows them large.
    ReadCovers(Vec<GameId>),
    /// Brings this version of a game from whichever device has it, now or once one answers.
    /// [`Report::Transfers`] tells what becomes of it.
    Fetch(GameId, VersionId),
    /// Asks the player of another console, or of a friend's, to take this game.
    SendGame(GameId, DeviceId),
    /// Whether the player takes one of [`Report::Proposed`]. It then comes as those of
    /// [`Self::Fetch`].
    AnswerProposed {
        from: DeviceId,
        game: GameId,
        version: VersionId,
        takes: bool,
    },
    /// Gives it up. What was received of it goes.
    StopFetching(GameId, VersionId),
    /// Whether the games wait for a program in front that uses the network.
    HoldGames(bool),
}

impl Command {
    /// The answer to it when nothing carries commands out any more: no game waits for its save,
    /// and the player is told what was not done.
    pub fn undone(&self) -> Option<Report> {
        match *self {
            Self::PrepareSave(player, game) | Self::ChooseSave(player, game, _) => {
                Some(Report::Save(player, game, SaveState::Ready))
            }
            Self::Look | Self::Meet(_) | Self::MeetAt(_) | Self::Compared(true) | Self::Add(_) => {
                Some(Report::NotAdded(NotAdded::Failed))
            }
            Self::StopLooking
            | Self::Compared(false)
            | Self::FollowEarlierSaves(_)
            | Self::ReadCovers(_)
            | Self::HoldGames(_)
            | Self::AnswerProposed { takes: false, .. } => None,
            Self::ReturnToSave(_, game, _) => Some(Report::News(News::NotReturned(game))),
            Self::DeleteSaveEverywhere { .. } => Some(Report::DeletedEverywhere(false)),
            Self::Rename(_)
            | Self::RenameDevice(..)
            | Self::ShowGames(_)
            | Self::Remove { .. }
            | Self::ForgetFriend(_)
            | Self::Decide { .. }
            | Self::Leave
            | Self::Match(..)
            | Self::Fetch(..)
            | Self::StopFetching(..)
            | Self::SendGame(..)
            | Self::AnswerProposed { takes: true, .. } => Some(Report::News(News::NotChanged)),
        }
    }
}

/// What the shell is told.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    /// All that it shows, after each change of it.
    Home(Box<Home>),
    /// The devices found, by their names; the whole list each time.
    Found(Vec<Found>),
    /// A meeting begins, whichever end chose the other.
    Compare(Digits, Other),
    /// Both players said that the digits are the same.
    Agreed(Other),
    NotAdded(NotAdded),
    /// The device is in [`Report::Home`], which came before.
    Added(DeviceId),
    /// Something to tell the player, whatever shows.
    News(News),
    Save(ProfileId, GameId, SaveState),
    /// Another console changed the players of this one, or what they did.
    PlayersChanged,
    /// Another console changed the buttons of games.
    LayoutsChanged,
    /// A newer save of a game that is open here came from the console of this name; none once
    /// it is no longer the newer, as when the player saved here since.
    WentFurther(ProfileId, GameId, Option<String>),
    /// The last one replaced first.
    EarlierSaves(ProfileId, GameId, Vec<EarlierSave>),
    /// Whether the save that the player deleted on every device is gone from this one.
    DeletedEverywhere(bool),
    /// The bytes that the saves of the games that only other devices have take here.
    Carried(u64),
    /// The games that the other devices have and this console does not, after each change.
    Elsewhere(Arc<[ElsewhereGame]>),
    /// Those that were asked for and are not here yet, in the order they were; the whole list
    /// each time.
    Transfers(Vec<HomeTransfer>),
    /// The games that other consoles send, which the player did not answer about yet, one at
    /// most for each console; the whole list each time.
    Proposed(Vec<ProposedGame>),
    /// This game came whole from another device.
    Arrived(Box<Game>),
}

/// A change that another device made, or something that was not done.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum News {
    DeviceAdded(DeviceId, String),
    DeviceRemoved(DeviceId, String),
    /// Another device, of this name, took this console out of the home.
    TakenOut(String),
    /// A newer save of this game waits until there is room to keep both.
    NoRoomForSave(GameId),
    /// The save that the player chose could not take the place of the one here.
    NotReturned(GameId),
    /// Another device has a save of this game that only a newer BathynomOS can use.
    NeedsNewerVersion(GameId),
    /// The console of this name asks its player whether to take this game.
    GameProposed(GameId, String),
    /// The files of the game are read before it goes to the console of this name.
    GameMadeReady(GameId, String),
    /// It takes the game, which goes there now.
    GameSent(GameId, String),
    GameNotTaken(GameId, String, NotTaken),
    /// The game could not be proposed there, or not given.
    GameNotSent(GameId, String),
    /// The game has files that cannot leave this console.
    GameStays(GameId),
    /// What the player asked of the devices could not be kept.
    NotChanged,
}

/// Why another console does not take a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotTaken {
    /// Its player said no.
    Declined,
    AlreadyThere,
    CannotRun,
}

/// A game that another console sends to this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedGame {
    pub from: DeviceId,
    /// The name of that console.
    pub console: String,
    pub game: GameId,
    pub version: VersionId,
    pub title: String,
    pub cover: Option<PathBuf>,
    /// In bytes.
    pub size: u64,
}

impl ProposedGame {
    /// Whether both are the same question to the player, whatever is told of them.
    pub fn is_same(&self, other: &Self) -> bool {
        (self.from, self.game, self.version) == (other.from, other.game, other.version)
    }
}

/// A state of a save, by the number that all the devices give it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SaveId(pub [u8; 16]);

/// A save of a game, as the player tells it from another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HomeSave {
    pub id: SaveId,
    /// The name of the console where it was made; none for this one.
    pub console: Option<String>,
    /// By the clock of that console.
    pub written: SystemTime,
    /// How long the player had played the game.
    pub played: Duration,
    /// Whether it says that the save was deleted everywhere.
    pub is_deletion: bool,
}

/// A save that another took the place of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EarlierSave {
    /// Its number among those of its game.
    pub number: u64,
    /// As in [`HomeSave`].
    pub console: Option<String>,
    pub written: SystemTime,
    pub played: Duration,
}

/// What is known of the save of a game that is about to start.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SaveState {
    /// The game can start: the newest save is here, or none is known to be newer.
    Ready,
    /// A newer one comes from the console of this name. Another report follows, whether it
    /// arrives or not.
    Arriving(String),
    /// None is the newer: the player chooses.
    Differ(Vec<HomeSave>),
}

/// The files of a version of a game, by their digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VersionId(pub [u8; 32]);

/// A game that other devices have and this console does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElsewhereGame {
    pub id: GameId,
    pub title: String,
    /// None for one that this version of BathynomOS does not know.
    pub system: Option<SystemId>,
    pub runs: Runs,
    /// The best cover received so far.
    pub cover: Option<PathBuf>,
    /// One, or more where a disc or an update makes a difference: the player picks.
    pub versions: Vec<ElsewhereVersion>,
    /// What the players did with it, on whichever device.
    pub plays: Vec<ElsewherePlay>,
}

/// A game as some devices have it, with the same files on each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElsewhereVersion {
    pub id: VersionId,
    /// In bytes.
    pub size: u64,
    /// When the first of the devices got it, by its clock.
    pub added: SystemTime,
    pub devices: Vec<DeviceId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElsewherePlay {
    pub player: ProfileId,
    pub last: SystemTime,
    pub time: Duration,
    /// The name of the console where it was played last.
    pub console: String,
}

/// Whether this console runs a game of another device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Runs {
    Yes,
    /// The machine cannot, or has no engine for it.
    No,
    /// This version of BathynomOS knows neither its console nor its saves.
    WithNewerBathynomos,
}

/// A game that comes from another device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeTransfer {
    pub game: GameId,
    pub version: VersionId,
    pub title: String,
    pub cover: Option<PathBuf>,
    /// In bytes.
    pub size: u64,
    pub received: u64,
    /// The name of the device that it comes from, or that it waits for.
    pub from: String,
    pub state: HomeTransferState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HomeTransferState {
    /// For its turn.
    Queued,
    /// For a device that has it.
    WaitingForDevice,
    Copying,
    Installing,
    Failed(HomeTransferFailure),
}

/// Why a game did not come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HomeTransferFailure {
    NoRoom,
    /// No device has it any more.
    Gone,
    /// The device did not give it, or not whole.
    Failed,
}
