//! The games of the other devices, for "All my games", and those that come from them.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use bathynomos_games::GameId;
use bathynomos_library::{self as library, CanRun, Error, Library};
use bathynomos_peer::{
    self as peer, CoverSize, GameKey, ListedGame, PublicKey, Request, TransferFailure,
    TransferState,
};
use bathynomos_save::Digest;
use futures_util::FutureExt as _;
use futures_util::future::join_all;
use tracing::{error, info, warn};

use super::{Answer, Keeper, device_id};
use crate::home_devices::{
    DeviceId, ElsewhereGame, ElsewherePlay, ElsewhereVersion, HomeTransfer, HomeTransferFailure,
    HomeTransferState, News, Report, Runs, VersionId,
};
use crate::io_priority;

/// What the keeper knows of the games of the home.
#[derive(Default)]
pub(super) struct Games {
    /// What the shell was told of last, by the ids of the games.
    elsewhere: Arc<[ElsewhereGame]>,
    /// Those asked for that did not come, in the order they were.
    coming: Vec<Coming>,
    /// Whether they wait for a program that uses the network.
    are_held: bool,
    /// Those asked for that the shell was not told are here, given up or not.
    due: BTreeSet<GameId>,
    /// The reading of the games of this console, while it goes on.
    reading: Option<Reading>,
    /// The number of the last one.
    readings: u64,
}

struct Coming {
    key: GameKey,
    title: String,
    size: u64,
    received: u64,
    state: TransferState,
    /// The console that sent it, whose list may not have it.
    sender: Option<PublicKey>,
}

/// It stops once dropped.
struct Reading {
    is_stopped: Arc<AtomicBool>,
    /// Whether something changed since it began.
    is_outdated: bool,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl<R: Fn(Report)> Keeper<R> {
    /// Works out what the other devices are told of the games of this console, which reads
    /// those that are new. The others wait for none of it.
    pub(super) fn read_games(&mut self) {
        if let Some(reading) = &mut self.games.reading {
            reading.is_outdated = true;
            return;
        }
        if self.program.is_none() {
            return;
        }
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (library, stopped) = (Arc::clone(&self.library), Arc::clone(&is_stopped));
        let read = read_apart(move || {
            let is_changed = library.list_games(&|| stopped.load(Ordering::Relaxed));
            is_changed.unwrap_or_else(|error| {
                error!(%error, "the other devices may not know the games of this console");
                false
            })
        });
        self.games.readings += 1;
        let number = self.games.readings;
        let read =
            read.map(move |is_changed| Answer::GamesRead(number, is_changed.unwrap_or(false)));
        self.awaited_answers.push(read.boxed());
        self.games.reading = Some(Reading {
            is_stopped,
            is_outdated: false,
        });
    }

    pub(super) fn games_read(&mut self, number: u64, is_changed: bool) {
        if let Some(client) = self.client().filter(|_| is_changed) {
            client.changed();
        }
        if number != self.games.readings {
            // It was stopped, and another one goes on.
            return;
        }
        let reading = self.games.reading.take();
        if reading.is_some_and(|reading| reading.is_outdated) {
            self.read_games();
        }
    }

    pub(super) fn stop_reading_games(&mut self) {
        self.games.reading = None;
    }

    /// Tells the shell which games the other devices have, if that changed, and which came.
    pub(super) fn tell_elsewhere(&mut self) {
        let has_come = self.tell_arrivals();
        self.settle_proposed();
        let games = match self.games_elsewhere() {
            Ok(games) => games,
            Err(error) => {
                error!(%error, "cannot read the games of the other devices");
                return;
            }
        };
        let is_changed = *games != *self.games.elsewhere;
        if is_changed {
            self.games.elsewhere = Arc::clone(&games);
            self.tell(Report::Elsewhere(games));
        }
        if is_changed || has_come {
            self.tell_transfers();
        }
    }

    /// Tells the shell of the games asked for that are here now, whichever way they came: from
    /// a device, even after the player gave them up, or from a drive. Whether any is.
    fn tell_arrivals(&mut self) -> bool {
        let mut has_come = false;
        for id in self.games.due.clone() {
            let game = match self.library.game_known_as(&id) {
                Ok(Some(game)) => game,
                Ok(None) => continue,
                Err(error) => {
                    error!(game = %id, %error, "cannot tell whether a game came");
                    continue;
                }
            };
            info!(game = %id, "a game that was asked for is here");
            self.games.due.remove(&id);
            self.forget_wishes(|coming| coming.key.game == id);
            self.tell(Report::Arrived(Box::new(game)));
            // What was played of it elsewhere counts here.
            self.tell(Report::PlayersChanged);
            has_come = true;
        }
        has_come
    }

    /// Whether the wishes that `is_over` picks are all forgotten.
    fn forget_wishes(&mut self, is_over: impl Fn(&Coming) -> bool) -> bool {
        let coming = std::mem::take(&mut self.games.coming);
        let (over, mut kept): (Vec<_>, Vec<_>) = coming.into_iter().partition(is_over);
        let mut is_done = true;
        for coming in over {
            if let Err(error) = self.library.unwant_game(&coming.key) {
                error!(game = %coming.key.game, %error, "a game is still asked for");
                is_done = false;
                kept.push(coming);
            } else if let Some(client) = self.client() {
                client.stop_fetching(coming.key, true);
            }
        }
        self.games.coming = kept;
        is_done
    }

    /// The devices that left take with them the wishes for what they alone had. Called before
    /// their lists are forgotten.
    pub(super) fn forget_wishes_with(&mut self, left: &BTreeSet<DeviceId>) {
        let elsewhere = Arc::clone(&self.games.elsewhere);
        self.forget_wishes(|coming| {
            let listed = listed(&elsewhere, &coming.key);
            let listed = listed
                .into_iter()
                .flat_map(|version| version.devices.clone());
            let sender = coming.sender.as_ref().map(device_id);
            let mut givers = listed.chain(sender).peekable();
            givers.peek().is_some() && givers.all(|device| left.contains(&device))
        });
        for coming in &mut self.games.coming {
            coming
                .sender
                .take_if(|sender| left.contains(&device_id(sender)));
        }
        self.tell_transfers();
    }

    /// This console is out of its home.
    pub(super) fn forget_games(&mut self) {
        self.games.coming.clear();
        self.games.due.clear();
        self.tell_transfers();
    }

    fn games_elsewhere(&self) -> Result<Arc<[ElsewhereGame]>, Error> {
        let runs = (self.runs)();
        let games = self
            .library
            .games_elsewhere(&|system| runs.contains(&system))?;
        let own = self.library.home_keys()?;
        let own_name = self.library.device_name()?;
        let shown = games.into_iter().map(|game| {
            let plays = game.plays.into_iter().map(|play| ElsewherePlay {
                player: play.profile,
                last: play.last,
                time: play.time,
                console: if own.contains(&play.console) {
                    own_name.clone()
                } else {
                    self.name_of(&play.console)
                },
            });
            ElsewhereGame {
                id: game.game,
                cover: game
                    .versions
                    .iter()
                    .find_map(|version| self.library.cover_elsewhere(version)),
                title: game.title,
                system: game.system,
                runs: match game.can_run {
                    CanRun::Yes => Runs::Yes,
                    CanRun::No => Runs::No,
                    CanRun::NeedsNewerVersion => Runs::WithNewerBathynomos,
                },
                plays: plays.collect(),
                versions: game.versions.iter().map(shown_version).collect(),
            }
        });
        Ok(shown.collect())
    }

    /// Asks the devices that answer for the full covers that are not here.
    pub(super) fn read_covers(&self, games: &[GameId]) {
        let Some(client) = self.client() else {
            return;
        };
        let asked = games.iter().filter_map(|game| {
            let (key, device) = self.online_version(game)?;
            let known = self.library.home_cover(&key, CoverSize::Full);
            if !matches!(known, Ok(None)) {
                return None;
            }
            let size = CoverSize::Full;
            Some(client.request(&device, Request::Cover { game: key, size }))
        });
        let asked: Vec<_> = asked.collect();
        if asked.is_empty() {
            return;
        }
        let came = join_all(asked).map(|answers| {
            let is_any = answers.iter().any(|answer| match answer {
                Ok(answer) => matches!(answer, peer::Answer::Bytes(_)),
                Err(error) => {
                    warn!(%error, "a cover does not come");
                    false
                }
            });
            Answer::CoversRead(is_any)
        });
        self.awaited_answers.push(came.boxed());
    }

    /// A version of `game` that a device which answers has, with that device.
    fn online_version(&self, game: &GameId) -> Option<(GameKey, PublicKey)> {
        let game = self.games.elsewhere.iter().find(|it| it.id == *game)?;
        game.versions.iter().find_map(|version| {
            let device = self.online_with(version)?;
            Some((key_of(game.id, version.id), device))
        })
    }

    fn online_with(&self, version: &ElsewhereVersion) -> Option<PublicKey> {
        let devices = version.devices.iter().map(|&device| super::key(device));
        devices
            .into_iter()
            .find(|device| self.online.contains(device))
    }

    /// Goes on with the games that were asked for. The program that brings them has just
    /// started.
    pub(super) fn go_on_with_games(&mut self) {
        let wanted = match self.library.wanted_games() {
            Ok(wanted) => wanted,
            Err(error) => {
                error!(%error, "cannot read which games were asked for");
                return;
            }
        };
        let games = &mut self.games;
        games.coming.retain(|coming| wanted.contains(&coming.key));
        for key in wanted {
            games.due.insert(key.game);
            if games.coming.iter().all(|coming| coming.key != key) {
                let coming = Coming::new(key, &self.library, &games.elsewhere);
                games.coming.push(coming);
            }
        }
        self.tell_arrivals();
        if let Some(client) = self.client() {
            client.hold_games(self.games.are_held);
            for coming in &self.games.coming {
                if !matches!(coming.state, TransferState::Failed(_)) {
                    client.fetch(coming.key.clone(), coming.sender);
                }
            }
        }
        self.tell_transfers();
    }

    /// `sender` answers again: what it sent may not have begun to come.
    pub(super) fn go_on_with_games_of(&self, sender: &PublicKey) {
        let Some(client) = self.client() else {
            return;
        };
        let coming = self.games.coming.iter();
        for coming in coming.filter(|coming| coming.sender.as_ref() == Some(sender)) {
            if !matches!(coming.state, TransferState::Failed(_)) {
                client.fetch(coming.key.clone(), coming.sender);
            }
        }
    }

    pub(super) fn hold_games(&mut self, are_held: bool) {
        self.games.are_held = are_held;
        if let Some(client) = self.client() {
            client.hold_games(are_held);
        }
    }

    pub(super) fn fetch(&mut self, game: GameId, version: VersionId) {
        let key = key_of(game, version);
        if !self.expect(&key, |library| library.want_game(&key)) {
            self.tell(Report::News(News::NotChanged));
            return;
        }
        let sender = self.coming(&key).and_then(|coming| coming.sender);
        if let Some(client) = self.client() {
            client.fetch(key, sender);
            // A device that is off gives it once it hears of it.
            client.changed();
        }
    }

    /// Has a game that another console sends come, once that one gives it. Whether it can.
    pub(super) fn expect_from(&mut self, from: PublicKey, game: &ListedGame) -> bool {
        self.expect(&game.key, |library| library.accept_game(game, &from))
    }

    /// Notes that a game is to come, as `wants` keeps it. False when it cannot be kept.
    fn expect(
        &mut self,
        key: &GameKey,
        wants: impl FnOnce(&Library) -> Result<bool, Error>,
    ) -> bool {
        // One version of a game is brought at a time.
        self.forget_wishes(|other| other.key.game == key.game && other.key != *key);
        let is_kept = match wants(&self.library) {
            Ok(true) => true,
            result => {
                error!(game = %key.game, ?result, "a game is not asked for");
                false
            }
        };
        if is_kept {
            self.games.due.insert(key.game);
            let coming = Coming::new(key.clone(), &self.library, &self.games.elsewhere);
            match self.coming(key) {
                Some(known) => {
                    (known.sender, known.size) = (coming.sender, coming.size);
                    if matches!(known.state, TransferState::Failed(_)) {
                        known.state = coming.state;
                    }
                }
                None => self.games.coming.push(coming),
            }
        }
        self.tell_transfers();
        is_kept
    }

    /// Whether the player asked for this version of a game, and `from` may give it without
    /// another question.
    pub(super) fn is_expected(&self, from: &PublicKey, game: &ListedGame) -> bool {
        let mut coming = self.games.coming.iter();
        coming.any(|coming| {
            coming.key == game.key
                && (self.is_of_home(from)
                    || coming.sender == Some(*from) && game.size <= coming.size)
        })
    }

    /// A game that is to come waits again, if it had failed.
    pub(super) fn try_again(&mut self, key: &GameKey) {
        if let Some(coming) = self.coming(key)
            && matches!(coming.state, TransferState::Failed(_))
        {
            coming.state = TransferState::Waiting;
            self.tell_transfers();
        }
    }

    /// Asks for a game that is to come, which no console gives by itself.
    pub(super) fn go_on_with(&mut self, key: &GameKey) {
        self.try_again(key);
        let Some(sender) = self.coming(key).map(|coming| coming.sender) else {
            return;
        };
        if let Some(client) = self.client() {
            client.fetch(key.clone(), sender);
        }
    }

    /// The cover known of a game of the other devices.
    pub(super) fn cover_of(&self, game: &GameId) -> Option<PathBuf> {
        let mut games = self.games.elsewhere.iter();
        games.find(|it| it.id == *game)?.cover.clone()
    }

    pub(super) fn stop_fetching(&mut self, game: GameId, version: VersionId) {
        let key = key_of(game, version);
        if !self.forget_wishes(|other| other.key == key) {
            self.tell(Report::News(News::NotChanged));
        }
        if let Some(client) = self.client() {
            client.changed();
        }
        self.tell_transfers();
        self.retry_without_room();
    }

    /// Something was removed here, perhaps: tries again those that lacked room and have it now.
    pub(super) fn retry_without_room(&self) {
        let Some(client) = self.client() else {
            return;
        };
        let no_room = TransferState::Failed(TransferFailure::NoRoom);
        for coming in self.games.coming.iter().filter(|it| it.state == no_room) {
            match self.library.has_room_for_game(&coming.key, coming.size) {
                Ok(true) => client.fetch(coming.key.clone(), coming.sender),
                Ok(false) => {}
                Err(error) => error!(%error, "cannot tell whether a game has room"),
            }
        }
    }

    fn coming(&mut self, key: &GameKey) -> Option<&mut Coming> {
        let mut coming = self.games.coming.iter_mut();
        coming.find(|coming| coming.key == *key)
    }

    pub(super) fn game_moves(&mut self, key: &GameKey, state: TransferState) {
        let Some(coming) = self.coming(key) else {
            // The player gave it up, or it came another way.
            return;
        };
        if let TransferState::Copying { received, size, .. } = state {
            (coming.received, coming.size) = (received, size);
        }
        if state == TransferState::Done {
            self.tell_elsewhere();
            if let Some(coming) = self.coming(key) {
                error!(game = %key.game, "a game that came is not in the library");
                coming.state = TransferState::Failed(TransferFailure::Failed);
            }
        } else {
            if let TransferState::Failed(why) = state {
                warn!(game = %key.game, ?why, "a game that was asked for did not come");
            }
            coming.state = state;
        }
        self.tell_transfers();
    }

    /// The name of a device of the home, or of the console of a friend.
    fn giver_name(&self, giver: &PublicKey) -> String {
        let name = self.name_of(giver);
        if name.is_empty() {
            return self.console_name(giver).unwrap_or_default();
        }
        name
    }

    pub(super) fn tell_transfers(&self) {
        let games = &self.games;
        let transfers = games.coming.iter().map(|coming| {
            let elsewhere = games.elsewhere.iter().find(|it| it.id == coming.key.game);
            let listed = listed(&games.elsewhere, &coming.key);
            let sender = coming.sender;
            let online = listed
                .and_then(|version| self.online_with(version))
                .or(sender.filter(|sender| self.online.contains(sender)));
            let last = listed.and_then(|version| version.devices.first());
            let from = match &coming.state {
                TransferState::Copying { from, .. } => Some(*from),
                _ => online.or(last.map(|&device| super::key(device))).or(sender),
            };
            HomeTransfer {
                game: coming.key.game,
                version: version_id(&coming.key),
                title: coming.title.clone(),
                cover: elsewhere.and_then(|game| game.cover.clone()),
                size: coming.size,
                received: coming.received,
                from: from.map_or_else(String::new, |from| self.giver_name(&from)),
                state: match &coming.state {
                    TransferState::Waiting if listed.is_none() && sender.is_none() => {
                        HomeTransferState::Failed(HomeTransferFailure::Gone)
                    }
                    TransferState::Waiting if online.is_some() => HomeTransferState::Queued,
                    TransferState::Waiting => HomeTransferState::WaitingForDevice,
                    TransferState::Copying { .. } => HomeTransferState::Copying,
                    TransferState::Installing | TransferState::Done => {
                        HomeTransferState::Installing
                    }
                    TransferState::Failed(why) => HomeTransferState::Failed(match why {
                        TransferFailure::NoRoom => HomeTransferFailure::NoRoom,
                        TransferFailure::Gone => HomeTransferFailure::Gone,
                        TransferFailure::Refused
                        | TransferFailure::Damaged
                        | TransferFailure::Failed => HomeTransferFailure::Failed,
                    }),
                },
            }
        });
        self.tell(Report::Transfers(transfers.collect()));
    }
}

/// What `read` tells of the files of games, read in a thread of its own: the disk serves
/// whatever else reads it first. `None` when it cannot be.
pub(super) fn read_apart<T: Send + 'static>(
    read: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Option<T>> + Send + 'static {
    let (sender, told) = async_channel::bounded(1);
    let started = thread::Builder::new()
        .name("home-games".into())
        .spawn(move || {
            if let Err(error) = io_priority::set_idle() {
                warn!(%error, "the games are read as fast as a game that runs");
            }
            // The keeper may have ended.
            let _ = sender.try_send(read());
        });
    if let Err(error) = started {
        error!(%error, "cannot read the games of this console");
    }
    async move { told.recv().await.ok() }
}

impl Coming {
    fn new(key: GameKey, library: &Library, elsewhere: &[ElsewhereGame]) -> Self {
        let version = listed(elsewhere, &key);
        let title = library.wanted_title(&key).unwrap_or_else(|error| {
            error!(%error, "cannot read the title of a game that was asked for");
            None
        });
        let sent = library.sender_of(&key).unwrap_or_else(|error| {
            error!(%error, "cannot read who sent a game");
            None
        });
        let size = version.map(|version| version.size);
        Self {
            title: title.unwrap_or_default(),
            size: size.or(sent.map(|(_, size)| size)).unwrap_or(0),
            received: 0,
            state: TransferState::Waiting,
            sender: sent.map(|(sender, _)| sender),
            key,
        }
    }
}

/// The version that `key` names, if a device has it.
fn listed<'a>(games: &'a [ElsewhereGame], key: &GameKey) -> Option<&'a ElsewhereVersion> {
    let game = games.iter().find(|game| game.id == key.game)?;
    let version = version_id(key);
    game.versions.iter().find(|it| it.id == version)
}

fn shown_version(version: &library::ElsewhereVersion) -> ElsewhereVersion {
    ElsewhereVersion {
        id: version_id(&version.key),
        size: version.size,
        added: UNIX_EPOCH + Duration::from_secs(u64::try_from(version.added).unwrap_or(0)),
        devices: version.devices.iter().map(device_id).collect(),
    }
}

pub(super) fn version_id(key: &GameKey) -> VersionId {
    VersionId(*key.version.as_bytes())
}

pub(super) fn key_of(game: GameId, version: VersionId) -> GameKey {
    GameKey {
        game,
        version: Digest::from_bytes(version.0),
    }
}
