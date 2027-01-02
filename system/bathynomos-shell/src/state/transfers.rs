//! The list of transfers: which one has its turn, and what the player or its
//! origin makes of it
//! ([ADR 0051](../../../../docs/adr/0051-one-place-to-add-games-and-apps.md)).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bathynomos_games::GameId;
use bathynomos_library::{
    Carrier, GamesDriveId, Hold, Need, Place, Transfer, TransferFailure, TransferId,
    TransferProgress,
};

use crate::drives::DriveId;
use crate::engine_downloads;
use crate::installers;
use crate::moves::Move;
use crate::recipes::Subject;

/// Between two samples of a [`Speed`].
const SAMPLE_MS: u64 = 1000;

/// The samples that a [`Speed`] keeps: a minute.
pub const SPEED_SAMPLES: usize = 60;

/// Those that tell the speed now.
const NOW_SAMPLES: usize = 3;

/// Those that it takes to tell the time left.
const STEADY_SAMPLES: usize = 5;

/// How long a transfer runs before the time left is told.
#[cfg(test)]
pub const REMAINING_AFTER_MS: u64 = SAMPLE_MS * STEADY_SAMPLES as u64;

/// What becomes of a transfer that nothing holds back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    /// For its turn.
    Waiting,
    /// For its origin, which tells when it is back.
    WaitingForOrigin,
    Copying,
    /// Its installer is in front of the player, or behind home.
    Open,
    Installing,
}

impl Phase {
    pub fn has_turn(self) -> bool {
        matches!(self, Self::Copying | Self::Installing)
    }

    /// Whether something works on it now.
    pub fn runs(self) -> bool {
        self == Self::Open || self.has_turn()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Entry {
    pub transfer: Transfer,
    pub phase: Phase,
    /// The program or the game whose files it puts in place, or the game that its installer
    /// goes into, if there is one.
    pub program: Option<GameId>,
    /// The engine that it brings, if it is one.
    pub engine: Option<engine_downloads::Subject>,
    /// Where it takes the game from, if it moves one.
    pub leaves: Option<Place>,
    /// The installer that the player answers, if it has one.
    pub installer: Option<installers::Subject>,
    /// The drive of that installer, once it has opened.
    drive: Option<DriveId>,
    /// Its origin, or a drive that it needs, was told to be back since its run started.
    origin_came: bool,
    /// Room was made since it lacked some.
    retries: bool,
    /// How many times in a row its server did not answer.
    unanswered: usize,
    /// When it asks its server again.
    retry_at_ms: Option<u64>,
}

/// How fast bytes come, a sample a second over the last minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speed {
    /// Bytes a second, the oldest first.
    samples: VecDeque<u64>,
    /// Where the next sample starts, and the bytes that were there then.
    since_ms: u64,
    from: u64,
}

impl Speed {
    pub fn new(now_ms: u64, done: u64) -> Self {
        Self {
            samples: VecDeque::new(),
            since_ms: now_ms,
            from: done,
        }
    }

    /// Takes the samples that are due once `done` bytes are there. Seconds that passed
    /// without a word share what came in them.
    pub fn follow(&mut self, now_ms: u64, done: u64) {
        let elapsed = now_ms.saturating_sub(self.since_ms);
        let seconds = usize::try_from(elapsed / SAMPLE_MS).unwrap_or(usize::MAX);
        if seconds == 0 {
            return;
        }
        let moved = u128::from(done.saturating_sub(self.from));
        let rate = moved * u128::from(SAMPLE_MS) / u128::from(elapsed);
        let rate = u64::try_from(rate).unwrap_or(u64::MAX);
        let new = seconds.min(SPEED_SAMPLES);
        let kept = SPEED_SAMPLES - new;
        self.samples
            .drain(..self.samples.len().saturating_sub(kept));
        self.samples.extend(std::iter::repeat_n(rate, new));
        self.since_ms = now_ms;
        self.from = done;
    }

    /// Follows it when a sample is late.
    pub fn follow_late(&mut self, now_ms: u64, done: u64) {
        if self.late_ms().is_some_and(|at| now_ms >= at) {
            self.follow(now_ms, done);
        }
    }

    /// When a sample is late: nothing told of the bytes for two of them. None once
    /// nothing came for as long as the samples tell.
    pub fn late_ms(&self) -> Option<u64> {
        let told = self.samples.len() < SPEED_SAMPLES || self.samples.iter().any(|&rate| rate > 0);
        told.then(|| self.since_ms + 2 * SAMPLE_MS)
    }

    /// Bytes a second, the oldest first; at most [`SPEED_SAMPLES`].
    pub fn samples(&self) -> impl Iterator<Item = u64> {
        self.samples.iter().copied()
    }

    /// Bytes a second now, over the last samples so that it can be read.
    pub fn now(&self) -> Option<u64> {
        self.mean(NOW_SAMPLES)
    }

    /// The seconds that `left` bytes take; none until the speed is steady, nor while
    /// nothing comes.
    pub fn remaining_seconds(&self, left: u64) -> Option<u64> {
        if self.samples.len() < STEADY_SAMPLES {
            return None;
        }
        left.checked_div(self.mean(SPEED_SAMPLES)?)
    }

    fn mean(&self, last: usize) -> Option<u64> {
        let last = self.samples.len().min(last);
        let sum: u128 = (self.samples.iter().rev().take(last))
            .map(|&sample| u128::from(sample))
            .sum();
        let mean = sum.checked_div(last as u128)?;
        u64::try_from(mean).ok()
    }
}

/// One start of a transfer, which tells what comes from it from what crossed an
/// interruption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunId(u64);

/// The last run of a transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Run {
    pub id: RunId,
    pub speed: Speed,
}

impl RunId {
    /// The first one since the console started.
    pub const FIRST: Self = Self(0);

    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// How far an origin is with a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Progress(TransferProgress),
    /// Everything is there: the drive or the network serves no more.
    Installing,
}

/// Why an origin stopped before the transfer was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// What is left comes through this carrier.
    Carrier(Carrier),
    /// It goes on once the origin is back ([`Transfers::origin_back`]).
    OriginGone,
    /// The player closed its installer: what held it back still does.
    Closed,
    Needs(Need),
    Failed(TransferFailure),
}

/// What a run tells of its transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Step(Step),
    Stopped(Stopped),
    /// What it brought is in the library.
    Done,
}

/// What the list asks of an origin or of the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Order {
    /// Starts a transfer, or goes on with it.
    Start(TransferId),
    /// Opens its installer.
    Open(TransferId),
    /// Interrupts it; its partial files stay.
    Interrupt(TransferId),
    /// Writes down what carries it and what holds it back.
    Record(TransferId),
    /// Writes down that it comes before all the others.
    PutFirst(TransferId),
    /// Interrupts it, deletes its partial files and takes it off the list.
    Remove(TransferId),
}

/// How long a transfer waits, each time, before it asks again a server that does not answer.
/// Past the last, it fails.
const RETRY_AFTER_MS: [u64; 4] = [10_000, 60_000, 300_000, 900_000];

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Transfers {
    /// Those put first, then the others in the order they were asked.
    entries: Vec<Entry>,
    /// The console is connected to a network.
    connected: bool,
    /// A program that uses the network is in front.
    network_taken: bool,
    /// An import copies.
    drive_taken: bool,
    /// The programs that are open, or that start; none until it is known which one a shell
    /// that this one replaces left.
    open: Option<Vec<GameId>>,
    /// The games whose files something else than a transfer changes.
    changing: BTreeSet<GameId>,
    /// The ids of the engines that run what is open, or that something else than a transfer
    /// changes; none while that is not known, as for `open`.
    busy_engines: Option<BTreeSet<String>>,
}

impl Transfers {
    /// The list as the library kept it, whose transfers go on by themselves. What some of them
    /// needed may have come before the list, and a drive for games may have gone: `is_there`
    /// tells.
    pub fn keep(
        &mut self,
        kept: Vec<Transfer>,
        is_there: impl Fn(&Transfer, Need) -> bool,
    ) -> Vec<Order> {
        let mut orders = Vec::new();
        self.entries = kept.into_iter().map(waiting).collect();
        for Entry { transfer, .. } in &mut self.entries {
            let hold = match transfer.hold {
                Some(Hold::Needs(need)) if !is_there(transfer, need) => continue,
                None | Some(Hold::Needs(_)) => {
                    (!is_there(transfer, Need::GamesDrive)).then_some(Hold::Needs(Need::GamesDrive))
                }
                Some(Hold::Paused | Hold::Failed(_)) => continue,
            };
            if hold != transfer.hold {
                transfer.hold = hold;
                orders.push(Order::Record(transfer.id));
            }
        }
        self.then_turns(orders)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The library accepted a transfer.
    pub fn add(&mut self, transfer: Transfer) -> Vec<Order> {
        self.entries.push(waiting(transfer));
        self.give_turns()
    }

    /// The installer of a transfer needs the player: one that an import held back again keeps
    /// its place, and one that is open goes on to where its game goes.
    pub fn hold(&mut self, mut transfer: Transfer) {
        match self.entry(transfer.id) {
            Some(entry) if entry.phase.runs() => {
                transfer.place = entry.transfer.place;
                entry.transfer = transfer;
            }
            Some(entry) => {
                *entry = Entry {
                    phase: entry.phase,
                    drive: entry.drive,
                    origin_came: entry.origin_came,
                    ..waiting(transfer)
                }
            }
            None => self.entries.push(waiting(transfer)),
        }
    }

    /// The player opens the installer of a transfer that it holds back, on `drive`. Its game
    /// goes to `place`, whichever that was when it was imported.
    pub fn open_installer(&mut self, id: TransferId, drive: DriveId, place: Place) -> Vec<Order> {
        match self.entry(id) {
            Some(entry) if entry.installer.is_some() && entry.phase == Phase::Waiting => {
                entry.phase = Phase::Open;
                entry.drive = Some(drive);
                entry.transfer.place = place;
                vec![Order::Open(id)]
            }
            _ => Vec::new(),
        }
    }

    /// `drive` went: the transfer whose installer has ended and whose game was being kept
    /// from it, or on it, which waits again for the player.
    pub fn installer_drive_gone(&mut self, drive: InstallerDrive) -> Option<TransferId> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.phase == Phase::Installing && entry.installer_uses(drive))?;
        entry.phase = Phase::Waiting;
        Some(entry.transfer.id)
    }

    /// Whether the player can pause it: what cannot go on from where it stopped,
    /// or comes from a drive that is to be unplugged, is only removed.
    pub fn can_pause(entry: &Entry) -> bool {
        entry.transfer.hold.is_none()
            && entry.phase == Phase::Copying
            && entry.transfer.carrier == Carrier::Network
            && entry.transfer.resumable
    }

    pub fn pause(&mut self, id: TransferId) -> Vec<Order> {
        match self.entry(id) {
            Some(entry) if Self::can_pause(entry) => {
                entry.transfer.hold = Some(Hold::Paused);
                entry.phase = Phase::Waiting;
                self.then_turns(vec![Order::Interrupt(id), Order::Record(id)])
            }
            _ => Vec::new(),
        }
    }

    /// The player resumes it, tries it again, or gave it what it needed.
    pub fn resume(&mut self, id: TransferId) -> Vec<Order> {
        let held = self.entry(id).and_then(|entry| entry.transfer.hold.take());
        if held.is_none() {
            return Vec::new();
        }
        self.then_turns(vec![Order::Record(id)])
    }

    /// Whether another transfer of the same carrier has the turn that this one waits for,
    /// or comes before it.
    pub fn can_go_first(&self, entry: &Entry) -> bool {
        let ahead = |other: &Entry| {
            other.transfer.carrier == entry.transfer.carrier && other.transfer.hold.is_none()
        };
        let mut before =
            (self.entries.iter()).take_while(|other| other.transfer.id != entry.transfer.id);
        self.can_start(entry)
            && (before.any(ahead)
                || self
                    .entries
                    .iter()
                    .any(|other| Self::can_pause(other) && ahead(other)))
    }

    /// Puts a transfer before all the others. The one that has its turn gives it, if it can
    /// go on later from where it stops, or else keeps it to its end.
    pub fn put_first(&mut self, id: TransferId) -> Vec<Order> {
        let Some(at) = (self.entries.iter())
            .position(|entry| entry.transfer.id == id)
            .filter(|&at| self.can_go_first(&self.entries[at]))
        else {
            return Vec::new();
        };
        self.entries[..=at].rotate_right(1);
        let carrier = self.entries[0].transfer.carrier;
        let mut orders = vec![Order::PutFirst(id)];
        for entry in &mut self.entries {
            if entry.transfer.carrier == carrier && Self::can_pause(entry) {
                entry.phase = Phase::Waiting;
                orders.push(Order::Interrupt(entry.transfer.id));
            }
        }
        self.then_turns(orders)
    }

    /// Whether [`Self::pause_all`] changes something.
    pub fn can_pause_all(&self) -> bool {
        self.entries.iter().any(Self::would_pause)
    }

    /// Pauses what comes over the network: what copies, and what waits to.
    pub fn pause_all(&mut self) -> Vec<Order> {
        let mut orders = Vec::new();
        for entry in &mut self.entries {
            if Self::would_pause(entry) {
                if entry.phase.has_turn() {
                    orders.push(Order::Interrupt(entry.transfer.id));
                }
                orders.extend(entry.hold(Hold::Paused));
            }
        }
        self.then_turns(orders)
    }

    /// Whether the player paused a transfer.
    pub fn can_resume_all(&self) -> bool {
        (self.entries.iter()).any(|entry| entry.transfer.hold == Some(Hold::Paused))
    }

    /// Resumes what the player paused.
    pub fn resume_all(&mut self) -> Vec<Order> {
        self.release(|entry| entry.transfer.hold == Some(Hold::Paused))
    }

    /// Whether a transfer failed for want of storage.
    pub fn lacks_room(&self) -> bool {
        self.entries.iter().any(Entry::lacks_room)
    }

    /// Bytes that the transfers without room at `place` have still to write there.
    pub fn lacking_room(&self, place: Place) -> u64 {
        (self.entries.iter())
            .filter(|entry| entry.lacks_room() && entry.transfer.place == place)
            .map(|entry| entry.transfer.progress.to_write)
            .fold(0, u64::saturating_add)
    }

    /// Something leaves the storage: what lacked room tries again once it fits.
    pub fn storage_freed(&mut self) {
        for entry in &mut self.entries {
            entry.retries = entry.lacks_room();
        }
    }

    /// The places have `free` bytes left beside what the transfers have still to write,
    /// or lack as many.
    pub fn room_read(&mut self, mut free: BTreeMap<Place, i64>) -> Vec<Order> {
        for (place, free) in &mut free {
            *free = free
                .saturating_add_unsigned(self.lacking_room(*place))
                .saturating_sub_unsigned(place.reserve());
        }
        self.release(|entry| {
            let Some(free) = free.get_mut(&entry.transfer.place) else {
                return false;
            };
            let left = free.saturating_sub_unsigned(entry.transfer.progress.to_write);
            let goes_on = entry.retries && entry.lacks_room() && left >= 0;
            if goes_on {
                *free = left;
            }
            goes_on
        })
    }

    pub fn remove(&mut self, id: TransferId) -> Vec<Order> {
        let listed = self.entries.len();
        self.entries.retain(|entry| entry.transfer.id != id);
        if self.entries.len() == listed {
            return Vec::new();
        }
        self.storage_freed();
        self.then_turns(vec![Order::Remove(id)])
    }

    /// Removes those that go to `place`, which is no more, or leave it.
    pub fn remove_about(&mut self, place: Place) -> Vec<Order> {
        self.remove_those(|entry| entry.uses(place))
    }

    /// Removes those of `program`, which leaves the console.
    pub fn remove_of(&mut self, program: &GameId) -> Vec<Order> {
        self.remove_those(|entry| entry.program.as_ref() == Some(program))
    }

    /// Removes those that bring an engine that `is_gone` tells.
    pub fn remove_engines(&mut self, is_gone: impl Fn(&str) -> bool) -> Vec<Order> {
        self.remove_those(|entry| {
            let engine = entry.engine.as_ref();
            engine.is_some_and(|subject| is_gone(&subject.engine))
        })
    }

    fn remove_those(&mut self, is_gone: impl Fn(&Entry) -> bool) -> Vec<Order> {
        let (gone, kept) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition::<Vec<_>, _>(is_gone);
        self.entries = kept;
        self.storage_freed();
        let removed = gone.iter().map(|entry| Order::Remove(entry.transfer.id));
        self.then_turns(removed.collect())
    }

    /// Whether the console has a network, by the last [`Self::set_connected`].
    pub fn connected(&self) -> bool {
        self.connected
    }

    /// Transfers that wait for the network go on once the console is connected.
    pub fn set_connected(&mut self, connected: bool) -> Vec<Order> {
        if std::mem::replace(&mut self.connected, connected) == connected || !connected {
            return Vec::new();
        }
        let entries = self.entries.iter_mut();
        let waiting: Vec<_> = entries
            .filter(|entry| entry.transfer.carrier == Carrier::Network)
            .map(|entry| {
                entry.unanswered = 0;
                entry.transfer.id
            })
            .collect();
        waiting
            .into_iter()
            .flat_map(|id| self.origin_back(id))
            .collect()
    }

    /// Transfers over the network wait while a program that uses it is in front.
    pub fn set_network_taken(&mut self, taken: bool) -> Vec<Order> {
        if taken == self.network_taken {
            return Vec::new();
        }
        self.network_taken = taken;
        let mut orders = Vec::new();
        if taken {
            for entry in &mut self.entries {
                if entry.phase == Phase::Copying && entry.transfer.carrier == Carrier::Network {
                    entry.phase = Phase::Waiting;
                    orders.push(Order::Interrupt(entry.transfer.id));
                }
            }
        }
        self.then_turns(orders)
    }

    /// Transfers from a drive wait while an import or the album copies. One that runs
    /// goes on: the library makes the import wait for it, and no copy of the album starts.
    pub fn set_drive_taken(&mut self, taken: bool) -> Vec<Order> {
        self.drive_taken = taken;
        self.give_turns()
    }

    /// The transfer that replaces the files of an open program waits until it ends.
    pub fn set_open(&mut self, open: Option<Vec<GameId>>) -> Vec<Order> {
        self.open = open;
        self.give_turns()
    }

    /// The transfer that replaces a busy engine waits.
    pub fn set_busy_engines(&mut self, busy: Option<BTreeSet<String>>) -> Vec<Order> {
        self.busy_engines = busy;
        self.give_turns()
    }

    /// The engines last told to [`Self::set_busy_engines`].
    pub fn busy_engines(&self) -> Option<&BTreeSet<String>> {
        self.busy_engines.as_ref()
    }

    /// The transfers that bring the engine `id`.
    pub fn of_engine(&self, id: &str) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |entry| {
            let engine = entry.engine.as_ref();
            engine.is_some_and(|subject| subject.engine == id)
        })
    }

    /// A game whose files change neither starts nor moves meanwhile.
    pub fn set_changing(&mut self, game: GameId, changes: bool) -> Vec<Order> {
        if changes {
            self.changing.insert(game);
            Vec::new()
        } else {
            self.changing.remove(&game);
            self.give_turns()
        }
    }

    pub fn is_changing(&self, game: &GameId) -> bool {
        self.changing.contains(game)
    }

    /// The programs last told to [`Self::set_open`].
    pub fn open(&self) -> Option<&[GameId]> {
        self.open.as_deref()
    }

    /// The origin of a transfer is there again, or the drive that it needed is.
    pub fn origin_back(&mut self, id: TransferId) -> Vec<Order> {
        let orders = self
            .entry(id)
            .and_then(|entry| entry.comes_back(Need::Drive));
        self.then_turns(orders.into_iter().collect())
    }

    /// The drive for games `id` is connected: the transfers that go there, or leave it, can.
    pub fn drive_back(&mut self, id: GamesDriveId) -> Vec<Order> {
        let there = Place::Drive(id);
        let entries = self.entries.iter_mut();
        let orders = entries
            .filter(|entry| entry.uses(there))
            .filter_map(|entry| entry.comes_back(Need::GamesDrive))
            .collect();
        self.then_turns(orders)
    }

    /// Whether a transfer writes to `place` now, or takes a game from it.
    pub fn use_now(&self, place: Place) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.phase.runs() && entry.uses(place))
    }

    /// Whether a game is on its way to another place.
    pub fn moves_now(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.phase.has_turn() && entry.leaves.is_some())
    }

    /// When the next transfer asks its server again.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.entries
            .iter()
            .filter_map(|entry| entry.retry_at_ms)
            .min()
    }

    /// The transfers whose time has come ask their servers again.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Order> {
        let is_due = |entry: &&Entry| entry.retry_at_ms.is_some_and(|at| at <= now_ms);
        let due = self.entries.iter().filter(is_due);
        let due: Vec<_> = due.map(|entry| entry.transfer.id).collect();
        due.into_iter()
            .flat_map(|id| self.origin_back(id))
            .collect()
    }

    /// An event that crossed an interruption or a removal is dropped.
    pub fn event(&mut self, id: TransferId, event: Event, now_ms: u64) -> Vec<Order> {
        let connected = self.connected;
        let Some(entry) = self.entry(id) else {
            return Vec::new();
        };
        // What it brought is there, whatever crossed it.
        if event != Event::Done && !entry.phase.runs() {
            return Vec::new();
        }
        if matches!(event, Event::Stopped(_)) {
            if !entry.transfer.resumable {
                entry.transfer.progress = entry.transfer.progress.from_the_start();
            }
            // An import may have held it back again meanwhile, for another game.
            (entry.program, entry.installer) = asked_for(&entry.transfer);
        }
        let orders = match event {
            // Its run may have looked for what it needs, or failed for want of it, just before
            // it came.
            Event::Stopped(
                Stopped::OriginGone
                | Stopped::Needs(Need::Drive | Need::GamesDrive)
                | Stopped::Failed(TransferFailure::CannotPrepare | TransferFailure::UnreadableDrive),
            ) if entry.origin_came => {
                entry.phase = Phase::Waiting;
                Vec::new()
            }
            Event::Step(Step::Progress(progress)) => {
                if progress.received > entry.transfer.progress.received {
                    entry.unanswered = 0;
                }
                entry.transfer.progress = progress;
                return Vec::new();
            }
            Event::Step(Step::Installing) => {
                entry.phase = Phase::Installing;
                return Vec::new();
            }
            Event::Stopped(Stopped::Carrier(carrier)) => {
                // It waits for its turn on the other carrier as any other.
                entry.transfer.carrier = carrier;
                entry.phase = Phase::Waiting;
                vec![Order::Record(id)]
            }
            // Nothing would tell when a server is back.
            Event::Stopped(Stopped::OriginGone)
                if connected && entry.transfer.carrier == Carrier::Network =>
            {
                let Some(after) = RETRY_AFTER_MS.get(entry.unanswered) else {
                    let failed = entry.hold(Hold::Failed(TransferFailure::NotDownloaded));
                    return self.then_turns(failed);
                };
                entry.unanswered += 1;
                entry.retry_at_ms = Some(now_ms + after);
                entry.phase = Phase::WaitingForOrigin;
                Vec::new()
            }
            Event::Stopped(Stopped::OriginGone) => {
                entry.phase = Phase::WaitingForOrigin;
                Vec::new()
            }
            Event::Stopped(Stopped::Closed) => {
                entry.phase = Phase::Waiting;
                Vec::new()
            }
            Event::Stopped(Stopped::Needs(need)) => entry.hold(Hold::Needs(need)),
            Event::Stopped(Stopped::Failed(failure)) => entry.hold(Hold::Failed(failure)),
            Event::Done => {
                let moved = entry.leaves.is_some();
                self.entries.retain(|entry| entry.transfer.id != id);
                if moved {
                    self.storage_freed();
                }
                vec![Order::Remove(id)]
            }
        };
        self.then_turns(orders)
    }

    /// Whether sleep and power off wait: a copy from a drive would be lost.
    pub fn blocks_power(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.phase == Phase::Copying && entry.transfer.carrier == Carrier::Drive)
    }

    /// Whether the console stays awake when nobody touches it.
    pub fn holds_sleep_timer(&self, on_battery: bool) -> bool {
        self.entries.iter().any(|entry| match entry.phase {
            Phase::Installing => true,
            Phase::Copying => entry.transfer.carrier == Carrier::Drive || !on_battery,
            Phase::Waiting | Phase::WaitingForOrigin | Phase::Open => false,
        })
    }

    pub fn get(&self, id: TransferId) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.transfer.id == id)
    }

    /// Whether a transfer puts the files of `program` in place.
    pub fn brings(&self, id: TransferId, program: &GameId) -> bool {
        (self.get(id)).is_some_and(|entry| entry.program.as_ref() == Some(program))
    }

    fn entry(&mut self, id: TransferId) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|entry| entry.transfer.id == id)
    }

    fn would_pause(entry: &Entry) -> bool {
        entry.transfer.hold.is_none()
            && entry.transfer.carrier == Carrier::Network
            && (Self::can_pause(entry) || !entry.phase.has_turn())
    }

    /// Lets go on those that `goes_on` tells.
    fn release(&mut self, mut goes_on: impl FnMut(&Entry) -> bool) -> Vec<Order> {
        let mut orders = Vec::new();
        for entry in &mut self.entries {
            if goes_on(entry) {
                // An installer starts only with the player.
                entry.transfer.hold =
                    (entry.installer.is_some()).then_some(Hold::Needs(Need::Answer));
                orders.push(Order::Record(entry.transfer.id));
            }
        }
        self.then_turns(orders)
    }

    fn then_turns(&mut self, mut orders: Vec<Order>) -> Vec<Order> {
        orders.extend(self.give_turns());
        orders
    }

    /// Whether a transfer goes on as soon as its carrier is free: what replaces the
    /// files of a program that may be open waits for its end, or for that of what else changes
    /// them, as what replaces an engine does.
    fn can_start(&self, entry: &Entry) -> bool {
        let open = self.open.as_deref();
        let program = entry.program.as_ref();
        let may_be_open =
            program.is_some_and(|program| open.is_none_or(|open| open.contains(program)));
        let is_busy = entry.engine.as_ref().is_some_and(|subject| {
            let busy = self.busy_engines.as_ref();
            busy.is_none_or(|busy| busy.contains(&subject.engine))
        });
        let changes = |other: &Entry| other.phase.runs() && other.program == entry.program;
        let is_changing = program
            .is_some_and(|program| self.is_changing(program) || self.entries.iter().any(changes));
        entry.phase == Phase::Waiting
            && entry.transfer.hold.is_none()
            && !may_be_open
            && !is_changing
            && !is_busy
    }

    /// One transfer from a drive and one over the network run side by side, each
    /// the first of the list that can.
    fn give_turns(&mut self) -> Vec<Order> {
        let mut orders = Vec::new();
        for carrier in [Carrier::Drive, Carrier::Network] {
            let of_carrier = |entry: &Entry| entry.transfer.carrier == carrier;
            let taken = match carrier {
                Carrier::Drive => self.drive_taken,
                Carrier::Network => self.network_taken,
            } || (self.entries.iter())
                .any(|entry| of_carrier(entry) && entry.phase.has_turn());
            if taken {
                continue;
            }
            let next =
                (self.entries.iter()).position(|entry| of_carrier(entry) && self.can_start(entry));
            if let Some(entry) = next.map(|at| &mut self.entries[at]) {
                entry.phase = Phase::Copying;
                entry.origin_came = false;
                orders.push(Order::Start(entry.transfer.id));
            }
        }
        orders
    }
}

/// A drive that an installer needs until its game is on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallerDrive {
    /// It has the files of the installer.
    From(DriveId),
    /// The game goes there.
    To(GamesDriveId),
}

impl Entry {
    fn uses(&self, place: Place) -> bool {
        self.transfer.place == place || self.leaves == Some(place)
    }

    /// Whether its installer, which was opened, needs `drive`.
    pub fn installer_uses(&self, drive: InstallerDrive) -> bool {
        match drive {
            InstallerDrive::From(id) => self.drive == Some(id),
            InstallerDrive::To(id) => {
                self.installer.is_some() && self.transfer.place == Place::Drive(id)
            }
        }
    }

    /// What the transfer waited for is there: `need`, or its origin.
    fn comes_back(&mut self, need: Need) -> Option<Order> {
        self.origin_came = self.phase.has_turn();
        if self.transfer.hold == Some(Hold::Needs(need)) {
            self.transfer.hold = None;
            return Some(Order::Record(self.transfer.id));
        }
        if self.phase == Phase::WaitingForOrigin && need == Need::Drive {
            self.phase = Phase::Waiting;
            self.retry_at_ms = None;
        }
        None
    }

    fn lacks_room(&self) -> bool {
        self.transfer.hold == Some(Hold::Failed(TransferFailure::NotEnoughSpace))
    }

    fn hold(&mut self, hold: Hold) -> Vec<Order> {
        self.transfer.hold = Some(hold);
        self.unanswered = 0;
        self.retry_at_ms = None;
        self.phase = Phase::Waiting;
        self.retries = false;
        vec![Order::Record(self.transfer.id)]
    }
}

/// The game or the app that a transfer brings or changes, if that is known, and the installer
/// that the player answers.
fn asked_for(transfer: &Transfer) -> (Option<GameId>, Option<installers::Subject>) {
    let moved = Move::of(transfer).map(|moved| moved.game);
    let recipe = || Subject::of(transfer).map(|subject| GameId::of_recipe(&subject.id));
    let installer = installers::Subject::of(transfer);
    let program = moved.or_else(recipe).or_else(|| installer.as_ref()?.game());
    (program, installer)
}

fn waiting(transfer: Transfer) -> Entry {
    let (program, installer) = asked_for(&transfer);
    Entry {
        program,
        engine: engine_downloads::Subject::of(&transfer),
        leaves: Move::of(&transfer).map(|moved| moved.from),
        installer,
        transfer,
        phase: Phase::Waiting,
        drive: None,
        origin_came: false,
        retries: false,
        unanswered: 0,
        retry_at_ms: None,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use bathynomos_library::{DISC_READER, Library, TransferRequest};

    use super::*;

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// Transfers through these carriers, as the library gives them.
    pub(crate) fn asked(carriers: &[Carrier]) -> TestResult<Vec<Transfer>> {
        let dir = tempfile::tempdir()?;
        let library = Library::open(
            &dir.path().join("library"),
            &dir.path().join("catalog"),
            Path::new(DISC_READER),
        )?;
        for &carrier in carriers {
            library.add_transfer(
                &TransferRequest {
                    title: "A game".to_owned(),
                    cover: None,
                    origin: "A catalogue".to_owned(),
                    subject: String::new(),
                    carrier,
                    resumable: true,
                    place: Place::Console,
                    size: 10,
                    room: 10,
                    hold: None,
                },
                &[],
            )?;
        }
        Ok(library.transfers()?)
    }

    fn list<const N: usize>(
        carriers: [Carrier; N],
    ) -> TestResult<(Transfers, [TransferId; N], Vec<Order>)> {
        let kept = asked(&carriers)?;
        let ids: Vec<_> = kept.iter().map(|transfer| transfer.id).collect();
        let mut transfers = Transfers::default();
        let orders = transfers.keep(kept, |_, need| need == Need::GamesDrive);
        let ids = ids.try_into().map_err(|_| "a transfer was refused")?;
        Ok((transfers, ids, orders))
    }

    #[test]
    fn a_drive_and_a_network_each_have_a_turn() -> TestResult {
        use Carrier::{Drive, Network};
        let (mut transfers, [a, b, c, d], orders) = list([Network, Network, Drive, Drive])?;
        assert_eq!(orders, [Order::Start(c), Order::Start(a)]);
        assert!(transfers.blocks_power());
        assert_eq!(
            transfers.event(c, Event::Done, 0),
            [Order::Remove(c), Order::Start(d)]
        );
        assert_eq!(
            transfers.remove(a),
            [Order::Remove(a), Order::Start(b)],
            "the next one takes the turn of one removed"
        );
        assert_eq!(transfers.remove(a), []);
        Ok(())
    }

    #[test]
    fn the_one_put_first_takes_the_turn_of_a_download() -> TestResult {
        let (mut transfers, [a, b, c], _) = list([Carrier::Network; 3])?;
        assert!(!transfers.can_go_first(&transfers.entries()[0]));
        assert_eq!(
            transfers.put_first(c),
            [Order::PutFirst(c), Order::Interrupt(a), Order::Start(c)]
        );
        assert_eq!(transfers.put_first(c), [], "it has the turn");
        transfers.event(c, Event::Step(Step::Installing), 0);
        assert_eq!(
            transfers.put_first(b),
            [Order::PutFirst(b)],
            "one that installs keeps its turn"
        );
        assert_eq!(
            transfers.event(c, Event::Done, 0),
            [Order::Remove(c), Order::Start(b)]
        );
        Ok(())
    }

    #[test]
    fn a_copy_from_a_drive_keeps_its_turn() -> TestResult {
        let (mut transfers, [_, b, c], _) = list([Carrier::Drive; 3])?;
        assert_eq!(transfers.put_first(c), [Order::PutFirst(c)]);
        assert_eq!(transfers.entries()[0].transfer.id, c);
        assert!(!transfers.can_go_first(&transfers.entries()[0]));
        assert_eq!(transfers.remove(b), [Order::Remove(b)]);
        Ok(())
    }

    #[test]
    fn all_the_downloads_pause_and_resume_at_once() -> TestResult {
        use Carrier::{Drive, Network};
        let (mut transfers, [a, b, c], _) = list([Network, Network, Drive])?;
        assert!(transfers.can_pause_all() && !transfers.can_resume_all());
        assert_eq!(
            transfers.pause_all(),
            [Order::Interrupt(a), Order::Record(a), Order::Record(b)]
        );
        assert!(!transfers.can_pause_all() && transfers.can_resume_all());
        assert!(transfers.blocks_power(), "the drive goes on");
        transfers.remove(c);
        assert_eq!(
            transfers.resume_all(),
            [Order::Record(a), Order::Record(b), Order::Start(a)]
        );
        Ok(())
    }

    #[test]
    fn what_starts_from_the_beginning_only_waits_while_it_is_paused() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Network; 2])?;
        transfers.entries[1].transfer.resumable = false;
        assert_eq!(
            transfers.pause_all(),
            [Order::Interrupt(a), Order::Record(a), Order::Record(b)],
            "none takes the turn of the other"
        );
        transfers.remove(a);
        transfers.resume_all();
        assert!(!transfers.can_pause_all(), "it would start over");
        Ok(())
    }

    #[test]
    fn nothing_gives_its_turn_to_the_update_of_an_open_program() -> TestResult {
        let (mut transfers, [_, b], _) = list([Carrier::Network; 2])?;
        let program = GameId::of_recipe("example");
        transfers.entries[1].program = Some(program);
        transfers.set_open(Some(vec![program]));
        assert_eq!(transfers.put_first(b), []);
        transfers.set_open(Some(Vec::new()));
        assert!(transfers.can_go_first(&transfers.entries()[1]));
        Ok(())
    }

    #[test]
    fn what_lacked_room_goes_on_once_it_fits() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Network; 2])?;
        let full = Event::Stopped(Stopped::Failed(TransferFailure::NotEnoughSpace));
        transfers.event(a, full, 0);
        transfers.pause(b);
        let reserve = i64::try_from(Place::Console.reserve())?;
        let beside = |bytes| BTreeMap::from([(Place::Console, reserve + bytes)]);
        assert_eq!(transfers.room_read(beside(0)), [], "nothing was freed");
        transfers.storage_freed();
        assert_eq!(transfers.room_read(beside(-1)), [], "too little");
        assert_eq!(transfers.room_read(BTreeMap::new()), [], "elsewhere");
        let goes_on = [Order::Record(a), Order::Start(a)];
        assert_eq!(transfers.room_read(beside(0)), goes_on);
        transfers.event(a, full, 0);
        assert_eq!(transfers.room_read(beside(0)), [], "it tried since");
        Ok(())
    }

    #[test]
    fn a_game_that_moved_leaves_its_room_to_what_lacked_some() -> TestResult {
        let mut kept = asked(&[Carrier::Drive, Carrier::Network])?;
        kept[0].place = Place::Drive(GamesDriveId::from_bytes([1; 16]));
        kept[0].subject = Move {
            game: GameId::of_recipe("example"),
            from: Place::Console,
        }
        .subject()?;
        let [moved, full] = [kept[0].id, kept[1].id];
        let mut transfers = Transfers::default();
        transfers.keep(kept, |_, _| true);
        transfers.set_open(Some(Vec::new()));
        let stopped = Stopped::Failed(TransferFailure::NotEnoughSpace);
        transfers.event(full, Event::Stopped(stopped), 0);
        transfers.event(moved, Event::Done, 0);
        let free = BTreeMap::from([(Place::Console, i64::try_from(Place::Console.reserve())?)]);
        let goes_on = [Order::Record(full), Order::Start(full)];
        assert_eq!(transfers.room_read(free), goes_on);
        Ok(())
    }

    #[test]
    fn room_for_one_goes_to_the_first_that_lacked_it() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Network, Carrier::Drive])?;
        let full = Event::Stopped(Stopped::Failed(TransferFailure::NotEnoughSpace));
        for id in [a, b] {
            transfers.event(id, full, 0);
        }
        transfers.storage_freed();
        let needs = transfers.entries()[1].transfer.progress.to_write;
        let left = i64::try_from(Place::Console.reserve())? - i64::try_from(needs)?;
        let free = BTreeMap::from([(Place::Console, left)]);
        assert_eq!(
            transfers.room_read(free),
            [Order::Record(a), Order::Start(a)]
        );
        Ok(())
    }

    #[test]
    fn the_speed_has_a_sample_a_second_over_the_last_minute() {
        let mut speed = Speed::new(0, 100);
        assert_eq!((speed.now(), speed.remaining_seconds(10)), (None, None));
        speed.follow(999, 150);
        assert_eq!(speed.samples().count(), 0);
        speed.follow(1000, 200);
        speed.follow(3000, 600);
        assert_eq!(speed.samples().collect::<Vec<_>>(), [100, 200, 200]);
        assert_eq!(speed.now(), Some(166));
        assert_eq!(speed.remaining_seconds(500), None, "too early to tell");
        speed.follow(5000, 600);
        assert_eq!(speed.now(), Some(66));
        assert_eq!(speed.remaining_seconds(500), Some(5));
        assert_eq!(speed.late_ms(), Some(7000));
        speed.follow(1_000_000, 600);
        assert_eq!(speed.samples().count(), SPEED_SAMPLES);
        assert_eq!(speed.remaining_seconds(500), None, "nothing comes");
        assert_eq!(speed.late_ms(), None, "nothing more to tell");
        speed.follow(1_001_000, 700);
        assert_eq!(speed.late_ms(), Some(1_003_000));
    }

    #[test]
    fn what_does_not_move_gives_its_turn() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Network; 2])?;
        assert_eq!(
            transfers.pause(a),
            [Order::Interrupt(a), Order::Record(a), Order::Start(b)]
        );
        let late = Event::Stopped(Stopped::Failed(TransferFailure::DamagedFile));
        assert_eq!(transfers.event(a, late, 0), [], "it was interrupted");
        assert_eq!(transfers.resume(a), [Order::Record(a)], "b has the turn");
        assert_eq!(
            transfers.event(b, Event::Stopped(Stopped::OriginGone), 0),
            [Order::Start(a)]
        );
        assert_eq!(transfers.origin_back(b), []);
        assert_eq!(
            transfers.event(
                a,
                Event::Stopped(Stopped::Failed(TransferFailure::DamagedFile)),
                0
            ),
            [Order::Record(a), Order::Start(b)]
        );
        assert_eq!(
            transfers.event(b, Event::Stopped(Stopped::Needs(Need::OtherFiles)), 0),
            [Order::Record(b)]
        );
        assert_eq!(transfers.resume(a), [Order::Record(a), Order::Start(a)]);
        Ok(())
    }

    #[test]
    fn a_transfer_that_goes_on_over_the_network_waits_for_its_turn_there() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Network, Carrier::Drive])?;
        assert!(!Transfers::can_pause(&transfers.entries()[1]));
        assert_eq!(transfers.pause(b), []);
        assert_eq!(
            transfers.event(b, Event::Stopped(Stopped::Carrier(Carrier::Network)), 0),
            [Order::Record(b)]
        );
        assert!(!transfers.blocks_power());
        assert_eq!(
            transfers.event(a, Event::Done, 0),
            [Order::Remove(a), Order::Start(b)]
        );
        Ok(())
    }

    #[test]
    fn a_transfer_goes_on_once_the_drive_it_needs_is_there() -> TestResult {
        let (mut transfers, [a], _) = list([Carrier::Drive])?;
        assert_eq!(
            transfers.event(a, Event::Stopped(Stopped::Needs(Need::Drive)), 0),
            [Order::Record(a)]
        );
        assert_eq!(
            transfers.origin_back(a),
            [Order::Record(a), Order::Start(a)]
        );
        transfers.event(a, Event::Stopped(Stopped::Needs(Need::OtherFiles)), 0);
        assert_eq!(transfers.origin_back(a), []);
        Ok(())
    }

    #[test]
    fn a_program_that_uses_the_network_comes_first() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Network, Carrier::Drive])?;
        assert_eq!(transfers.set_network_taken(true), [Order::Interrupt(a)]);
        assert_eq!(transfers.event(b, Event::Done, 0), [Order::Remove(b)]);
        assert_eq!(transfers.set_network_taken(false), [Order::Start(a)]);
        transfers.event(a, Event::Step(Step::Installing), 0);
        assert_eq!(transfers.set_network_taken(true), [], "nothing is received");
        assert!(transfers.holds_sleep_timer(true));
        Ok(())
    }

    #[test]
    fn a_transfer_from_a_drive_waits_for_the_import() -> TestResult {
        let (mut transfers, [a, b], _) = list([Carrier::Drive; 2])?;
        assert_eq!(transfers.set_drive_taken(true), []);
        assert_eq!(transfers.event(a, Event::Done, 0), [Order::Remove(a)]);
        assert_eq!(transfers.set_drive_taken(false), [Order::Start(b)]);
        Ok(())
    }

    #[test]
    fn a_transfer_that_starts_over_promises_all_its_room_again() -> TestResult {
        let mut kept = asked(&[Carrier::Drive])?;
        kept[0].resumable = false;
        let (id, whole) = (kept[0].id, kept[0].progress);
        let mut transfers = Transfers::default();
        transfers.keep(kept, |_, need| need == Need::GamesDrive);
        let most = TransferProgress {
            received: 9,
            to_write: 1,
        };
        transfers.event(id, Event::Step(Step::Progress(most)), 0);
        transfers.event(id, Event::Stopped(Stopped::OriginGone), 0);
        assert_eq!(transfers.entries()[0].transfer.progress, whole);
        Ok(())
    }

    #[test]
    fn an_origin_that_comes_while_a_run_looks_for_it_is_not_missed() -> TestResult {
        let (mut transfers, [a], _) = list([Carrier::Drive])?;
        let gone = Event::Stopped(Stopped::OriginGone);
        assert_eq!(transfers.origin_back(a), []);
        assert_eq!(transfers.event(a, gone, 0), [Order::Start(a)]);
        assert_eq!(
            transfers.event(a, gone, 0),
            [],
            "once for each time it comes"
        );
        assert_eq!(transfers.origin_back(a), [Order::Start(a)]);

        let needs = Event::Stopped(Stopped::Needs(Need::Drive));
        assert_eq!(transfers.origin_back(a), []);
        let begun = TransferProgress {
            received: 1,
            to_write: 9,
        };
        transfers.event(a, Event::Step(Step::Progress(begun)), 0);
        assert_eq!(transfers.event(a, needs, 0), [Order::Start(a)]);
        assert_eq!(transfers.event(a, needs, 0), [Order::Record(a)]);
        Ok(())
    }

    #[test]
    fn a_pause_ends_the_wait_for_a_server() -> TestResult {
        let (mut transfers, [a], _) = list([Carrier::Network])?;
        transfers.set_connected(true);
        let gone = Event::Stopped(Stopped::OriginGone);
        assert_eq!(transfers.event(a, gone, 0), [Order::Start(a)]);
        assert_eq!(transfers.event(a, gone, 0), []);
        assert_eq!(transfers.next_deadline_ms(), Some(RETRY_AFTER_MS[0]));
        assert_eq!(transfers.pause_all(), [Order::Record(a)]);
        assert_eq!(transfers.next_deadline_ms(), None);
        assert_eq!(transfers.resume_all(), [Order::Record(a), Order::Start(a)]);
        assert_eq!(transfers.tick(RETRY_AFTER_MS[0]), []);
        assert_eq!(transfers.event(a, gone, 0), [], "it waits again");
        Ok(())
    }

    #[test]
    fn a_transfer_that_keeps_its_carrier_goes_on() -> TestResult {
        let (mut transfers, [a], _) = list([Carrier::Network])?;
        assert_eq!(
            transfers.event(a, Event::Stopped(Stopped::Carrier(Carrier::Network)), 0),
            [Order::Record(a), Order::Start(a)]
        );
        Ok(())
    }

    #[test]
    fn a_download_on_the_battery_lets_the_console_sleep() -> TestResult {
        let (transfers, _, _) = list([Carrier::Network])?;
        assert!(!transfers.blocks_power());
        assert!(transfers.holds_sleep_timer(false));
        assert!(!transfers.holds_sleep_timer(true));
        Ok(())
    }
}
