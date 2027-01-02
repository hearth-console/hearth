//! Keeps the devices of the home: answers what the shell asks of them ([`home_devices`]), signs
//! what the player decides, and runs the program that faces the network for as long as there is
//! a device to speak to, or one is being added
//! ([ADR 0070](../../../docs/adr/0070-one-home-of-paired-devices.md)).
//!
//! It has a thread of its own, on which the calls of the library may take their time.
//!
//! [`home_devices`]: crate::home_devices

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::mem;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs as _};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use async_channel::{Receiver, Sender};
use async_io::Timer;
use bathynomos_games::{GameId, ProfileId, SystemId};
use bathynomos_library::{
    Error, FriendConsole, HomePlayer, HomeStore, Library, PlayerAnswer as WhoPlays, PlayerQuestion,
    Profile, ProfileAnswer, ProfileName, SaveVersion,
};
use bathynomos_peer::{
    self as peer, CandidateId, Event, GameKey, Introduction, ListError, ListedGame, NodeSettings,
    PORT, PairingFailure, Part, PublicKey, Request, Statements,
};
use bathynomos_save::{Made, RevisionId};
use bathynomos_sync::{Client, Notice, SOCKET_NAME, Stop};
use bathynomos_system::bus::CALL_TIMEOUT;
use bathynomos_system::system_units;
use futures_util::future::{self, BoxFuture, Either, FutureExt as _};
use futures_util::stream::{FuturesUnordered, StreamExt as _};
use tracing::{error, info, warn};

use crate::clock;
use crate::home_devices::{
    AddAs, Command, Device, DeviceId, DeviceKind, Digits, EarlierSave, Found, FoundId, Friend,
    Home, HomeSave, News, NotAdded, Other, Player, PlayerAnswer, PlaysOn, Removed, Report, SaveId,
    SaveState, Seen, UnknownPlayer,
};
use crate::state::{Input, TransferEvent};
use crate::{importer, profiles, storage};

use games::Games;
use sent::{Heard, Mailbox, Sent, Word};

mod games;
mod sent;

/// The unit of the program, which its socket starts.
const UNIT: &str = "bathynomos-sync.service";

/// How long the other devices have to hear that this console leaves them. Those that do not find
/// out when they next look for it.
const FAREWELL: Duration = Duration::from_secs(5);

/// How long the program has to end, which systemd kills well before.
const STOPPING: Duration = Duration::from_secs(20);

/// How long to wait before trying again to forget a home that this console is out of, doubled
/// each time up to the second one.
const LEAVE_AGAIN: Duration = Duration::from_secs(1);
const LEAVE_AGAIN_AT_MOST: Duration = Duration::from_secs(300);

/// The words of the other consoles about games that wait to be read; one more is not heard.
const MAX_WORDS: usize = 32;

/// Until the time zone is known.
const UTC: &str = "UTC";

/// How the program is reached, and where it listens for the other devices.
pub struct Network {
    pub socket: PathBuf,
    pub stop: fn() -> Stop,
    pub address: SocketAddr,
    /// Whether the consoles of the network find each other by themselves.
    pub is_announced: bool,
}

impl Network {
    /// That of the image, whose sockets are in `runtime_dir`.
    pub fn of_the_console(runtime_dir: &Path) -> Self {
        Self {
            socket: runtime_dir.join(SOCKET_NAME),
            stop: || Box::new(|| async_io::block_on(stop_unit())),
            address: SocketAddr::new(IpAddr::from([0u16; 8]), PORT),
            is_announced: true,
        }
    }
}

async fn stop_unit() -> io::Result<()> {
    let stopping = async {
        let bus = zbus::Connection::session()
            .await
            .map_err(io::Error::other)?;
        system_units::stop(&bus, UNIT)
            .await
            .map_err(io::Error::other)
    };
    match future::select(pin!(stopping), Timer::after(STOPPING + CALL_TIMEOUT)).await {
        Either::Left((stopped, _)) => stopped,
        Either::Right(_) => Err(io::ErrorKind::TimedOut.into()),
    }
}

/// What happens on this console, beside what the shell asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Local {
    /// The library holds something else that the other devices may want.
    Changed,
    /// The time zone of the console, by its id.
    TimeZone(String),
    /// What this console runs is not what it was.
    Runs,
    /// The room that is taken was measured, as after something was deleted.
    Measured,
}

impl Local {
    /// What a report to the shell changes for the other devices.
    pub fn of(report: &Input) -> Option<Self> {
        match report {
            Input::TimeZone(zone) => Some(Self::TimeZone(zone.clone())),
            Input::Beyond(_) => Some(Self::Runs),
            Input::Storage(storage::Report::Measured(_)) => Some(Self::Measured),
            // It comes from them.
            Input::Profile(profiles::Report::ReadAgain(..)) => None,
            Input::Profile(_)
            | Input::Marked { .. }
            | Input::LayoutStored(_)
            | Input::Played { .. }
            | Input::Recovered(_)
            | Input::GameExited(_)
            | Input::GameLost
            | Input::Import(
                importer::Report::Imported(_)
                | importer::Report::Updated(_)
                | importer::Report::WentBack { .. }
                | importer::Report::Removed { .. },
            )
            | Input::Transfer(_, _, TransferEvent::Done) => Some(Self::Changed),
            _ => None,
        }
    }
}

/// The program that faces the network.
struct Program {
    client: Client,
    notices: Receiver<Notice>,
    /// Whether it is on the network.
    is_up: bool,
    /// Who it says that this console is.
    introduction: Introduction,
}

/// The device at the other end, while one is being added.
struct Met {
    introduction: Introduction,
    digits: peer::Digits,
    /// Known once both players said that the digits are the same.
    transport: Option<PublicKey>,
}

/// Tells the systems that this console runs.
type RunsHere = Box<dyn Fn() -> Vec<SystemId> + Send>;

struct Keeper<R> {
    library: Arc<Library>,
    runs: RunsHere,
    network: Network,
    report: R,
    zone: String,
    program: Option<Program>,
    /// Whether the stage that adds a device is open.
    is_looking: bool,
    found: Vec<(FoundId, CandidateId)>,
    met: Option<Met>,
    /// The number of the last meeting that the player began or gave up.
    meeting: u64,
    /// Whether it goes on without a word of the device yet.
    is_meeting: bool,
    /// What was asked of something that takes its time.
    awaited_answers: FuturesUnordered<BoxFuture<'static, Answer>>,
    /// While this console is out of its home and could not forget it. Nothing faces the network
    /// meanwhile.
    leaving: Option<Leaving>,
    online: BTreeSet<PublicKey>,
    /// Those of the home that the player was told of.
    known: Vec<(PublicKey, String)>,
    /// The saves on their way, each with the device that sends it.
    arriving: BTreeSet<(ProfileId, GameId, PublicKey)>,
    /// The save that the start of a game waits for.
    awaited: Option<(ProfileId, GameId)>,
    /// The saves of [`Library::gone_further`] that the player was told of.
    further: BTreeMap<(ProfileId, GameId), RevisionId>,
    /// The game whose earlier saves the shell shows.
    earlier: Option<(ProfileId, GameId)>,
    /// The size of the carried saves that the shell was told of.
    carried: u64,
    games: Games,
    sent: Sent,
    /// What the other consoles say of the games that go from one to another.
    words: (Sender<Heard>, Receiver<Heard>),
}

/// When to try again to forget the home, and how long that was put off.
#[derive(Clone, Copy)]
struct Leaving {
    at: Instant,
    wait: Duration,
}

enum Answer {
    /// This device of the home has this list of the devices.
    Told(PublicKey, Statements),
    /// It did not answer.
    NotTold,
    /// Where the machine is that the player typed the name of, for the meeting of this number.
    Address(u64, Option<SocketAddr>),
    /// The games of this console were read, for the reading of this number, and their list
    /// changed or not.
    GamesRead(u64, bool),
    /// The covers asked for came, or none did.
    CoversRead(bool),
    /// The files of this game were read, to send it to this device.
    ReadToSend(PublicKey, GameId, Option<Box<ListedGame>>),
    /// This device heard a word or not.
    WordSaid(PublicKey, Word, bool),
    /// It takes the game that is sent to it, or not.
    GameTaken(PublicKey, GameKey, bool),
}

enum Next {
    Command(Command),
    Local(Local),
    Notice(Notice),
    Answer(Answer),
    Word(PublicKey, Word),
    /// It is time to forget the home again.
    Leave,
    /// The shell closes.
    Over,
}

/// Starts the keeper, which ends once `commands` closes and the program is gone. `runs` tells
/// the systems that this console runs.
pub fn start(
    library: Arc<Library>,
    runs: impl Fn() -> Vec<SystemId> + Send + 'static,
    network: Network,
    commands: Receiver<Command>,
    local: Receiver<Local>,
    report: impl Fn(Report) + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new().name("home".into()).spawn(move || {
        Keeper::new(library, Box::new(runs), network, report).serve(&commands, &local);
    })
}

impl<R: Fn(Report)> Keeper<R> {
    fn new(library: Arc<Library>, runs: RunsHere, network: Network, report: R) -> Self {
        Self {
            library,
            runs,
            network,
            report,
            zone: UTC.to_owned(),
            program: None,
            is_looking: false,
            found: Vec::new(),
            met: None,
            meeting: 0,
            is_meeting: false,
            awaited_answers: FuturesUnordered::new(),
            leaving: None,
            online: BTreeSet::new(),
            known: Vec::new(),
            arriving: BTreeSet::new(),
            awaited: None,
            further: BTreeMap::new(),
            earlier: None,
            carried: 0,
            games: Games::default(),
            sent: Sent::default(),
            words: async_channel::bounded(MAX_WORDS),
        }
    }

    fn serve(mut self, commands: &Receiver<Command>, local: &Receiver<Local>) {
        self.known = self.names().unwrap_or_default();
        self.show_home();
        self.tell_carried();
        self.tell_elsewhere();
        self.go_on_with_games();
        loop {
            // A search that ends and begins again keeps the program.
            if commands.is_empty() {
                self.follow_need();
            }
            match async_io::block_on(self.next(commands, local)) {
                Next::Command(command) => self.obey(command),
                Next::Local(Local::Changed) => self.changed_here(),
                Next::Local(Local::TimeZone(zone)) => {
                    self.zone = zone;
                    self.follow_clock();
                }
                Next::Local(Local::Runs) => self.tell_elsewhere(),
                Next::Local(Local::Measured) => self.retry_without_room(),
                Next::Notice(notice) => self.hear(notice),
                Next::Answer(answer) => self.answered(answer),
                Next::Word(from, word) => self.hear_word(from, word),
                Next::Leave => self.forget_home(),
                Next::Over => break,
            }
        }
        self.end_program();
    }

    async fn next(&mut self, commands: &Receiver<Command>, local: &Receiver<Local>) -> Next {
        let command = async { commands.recv().await.map_or(Next::Over, Next::Command) };
        let local = async {
            match local.recv().await {
                Ok(local) => Next::Local(local),
                Err(_) => future::pending().await,
            }
        };
        let program = self.program.as_ref();
        let notice = async {
            let Some(program) = program else {
                return future::pending().await;
            };
            match program.notices.recv().await {
                Ok(notice) => Next::Notice(notice),
                Err(_) => future::pending().await,
            }
        };
        let awaited = &mut self.awaited_answers;
        let answer = async {
            match awaited.next().await {
                Some(answer) => Next::Answer(answer),
                None => future::pending().await,
            }
        };
        let words = &self.words.1;
        let word = async {
            match words.recv().await {
                Ok((from, word)) => Next::Word(from, word),
                Err(_) => future::pending().await,
            }
        };
        let leaving = self.leaving;
        let leave = async {
            match leaving {
                Some(leaving) => Timer::at(leaving.at).await,
                None => future::pending().await,
            };
            Next::Leave
        };
        let awaited = [
            command.boxed_local(),
            local.boxed_local(),
            notice.boxed_local(),
            answer.boxed_local(),
            word.boxed_local(),
            leave.boxed_local(),
        ];
        future::select_all(awaited).await.0
    }

    fn answered(&mut self, answer: Answer) {
        match answer {
            Answer::Told(device, told) => {
                let now = self.library.device_list().map(|list| list.statements());
                if !now.is_ok_and(|now| now == told) {
                    // It is told of the next one too.
                    return;
                }
                if let Err(error) = self.library.told_device(&device) {
                    warn!(%error, "cannot note that a device knows who left");
                }
                self.show_home();
            }
            Answer::NotTold | Answer::CoversRead(false) => {}
            Answer::CoversRead(true) => self.tell_elsewhere(),
            Answer::ReadToSend(to, game, listed) => self.read_to_send(to, game, listed),
            Answer::WordSaid(to, word, is_heard) => self.word_said(to, word, is_heard),
            Answer::GameTaken(by, game, is_taken) => self.game_taken(by, game, is_taken),
            Answer::GamesRead(number, is_changed) => self.games_read(number, is_changed),
            Answer::Address(meeting, address) => {
                if meeting != self.meeting || !self.is_meeting {
                    return;
                }
                let program = self.program.as_ref().filter(|program| program.is_up);
                match (address, program) {
                    (Some(address), Some(program)) => program.client.pair_at(address),
                    (None, _) => self.not_met(NotAdded::NotFound),
                    (_, None) => self.not_met(NotAdded::Failed),
                }
            }
        }
    }

    fn not_met(&mut self, why: NotAdded) {
        self.met = None;
        self.is_meeting = false;
        self.tell(Report::NotAdded(why));
    }

    fn tell(&self, report: Report) {
        (self.report)(report);
    }

    fn client(&self) -> Option<&Client> {
        self.program.as_ref().map(|program| &program.client)
    }

    /// Has the program run while there is a device to speak to, or one is being added.
    fn follow_need(&mut self) {
        if self.leaving.is_some() {
            self.end_program();
            self.not_looking();
            return;
        }
        let is_needed = self.is_looking
            || match self.is_paired() {
                Ok(is_paired) => is_paired,
                Err(error) => {
                    error!(%error, "cannot read the devices of the home");
                    self.program.is_some()
                }
            };
        if !is_needed {
            self.end_program();
        } else if self.program.is_none() {
            match self.start_program() {
                Ok(program) => self.program = Some(program),
                Err(error) => {
                    error!(%error, "cannot speak to the devices of the home");
                    self.not_looking();
                }
            }
        }
    }

    /// The search for other devices cannot go on.
    fn not_looking(&mut self) {
        if mem::take(&mut self.is_looking) {
            self.not_met(NotAdded::Failed);
        }
    }

    fn is_paired(&self) -> Result<bool, Error> {
        Ok(!self.library.home_devices()?.is_empty() || !self.library.friends()?.is_empty())
    }

    fn start_program(&self) -> Result<Program, Error> {
        let introduction = self.library.introduction()?;
        let settings = NodeSettings {
            transport: self.library.home_transport()?,
            introduction: introduction.clone(),
            address: self.network.address,
            is_announced: self.network.is_announced,
            allowed: Vec::new(),
        };
        let (client, notices) = Client::start(
            self.network.socket.clone(),
            (self.network.stop)(),
            &settings,
            Arc::new(HomeStore::new(Arc::clone(&self.library))),
            Arc::new(Mailbox(self.words.0.clone())),
        )?;
        Ok(Program {
            client,
            notices,
            is_up: false,
            introduction,
        })
    }

    /// Whether the program says something else of this console than what it is now.
    fn is_changed(&self) -> bool {
        let now = self.library.introduction();
        (self.program.as_ref()).is_some_and(|program| {
            !now.is_ok_and(|now| {
                (&now.name, now.is_in_a_home)
                    == (
                        &program.introduction.name,
                        program.introduction.is_in_a_home,
                    )
            })
        })
    }

    fn end_program(&mut self) {
        let Some(program) = self.program.take() else {
            return;
        };
        self.stop_reading_games();
        if let Err(error) = program.client.end() {
            error!(%error, "bathynomos-sync may still run");
        }
        self.went_offline();
    }

    /// Nobody is connected any more.
    fn went_offline(&mut self) {
        let now = SystemTime::now();
        for device in std::mem::take(&mut self.online) {
            self.saw(&device, now);
        }
        self.found.clear();
        if self.met.is_some() || self.is_meeting {
            self.not_met(NotAdded::Lost);
        }
        self.arriving.clear();
        self.forget_sent(|_| true);
        if let Some((player, game)) = self.awaited {
            self.report_save(player, game);
        }
        self.show_home();
    }

    fn saw(&self, device: &PublicKey, when: SystemTime) {
        if let Err(error) = self.library.saw_device(device, when) {
            warn!(%error, "cannot note when a device answered");
        }
    }

    fn follow_clock(&self) {
        let zone = self.zone.clone();
        self.library
            .set_wall_clock(move |at| clock::ahead_of_utc(&zone, at));
    }

    fn changed_here(&mut self) {
        self.look_further();
        self.saves_changed();
        self.tell_elsewhere();
        self.retry_without_room();
        self.read_games();
        if let Some(client) = self.client() {
            client.changed();
            self.show_home();
        }
    }

    fn hear(&mut self, notice: Notice) {
        match notice {
            Notice::Started { port } => {
                info!(port, "on the network of the home");
                if let Some(program) = &mut self.program {
                    program.is_up = true;
                }
                self.give_friends();
                self.go_on_with_games();
                self.read_games();
                if let Some(client) = self.client().filter(|_| self.is_looking) {
                    client.open_pairing();
                }
            }
            Notice::Ended => {
                if let Some(program) = &mut self.program {
                    program.is_up = false;
                }
                self.went_offline();
            }
            Notice::Event(event) => self.happened(event),
        }
    }

    fn happened(&mut self, event: Event) {
        match event {
            Event::Candidates(candidates) => {
                let before = std::mem::take(&mut self.found);
                let mut next = before.iter().map(|(id, _)| id.0 + 1).max().unwrap_or(0);
                let mut found = Vec::new();
                for candidate in candidates {
                    let known = before.iter().find(|(_, of)| *of == candidate.id);
                    let id = known.map_or(FoundId(next), |(id, _)| *id);
                    next = next.max(id.0 + 1);
                    self.found.push((id, candidate.id));
                    found.push(Found {
                        id,
                        name: candidate.name,
                    });
                }
                info!(devices = found.len(), "devices found");
                self.tell(Report::Found(found));
            }
            Event::Compare { digits, with } => self.compare(digits, *with),
            Event::Paired {
                with, transport, ..
            } => {
                if let Some(met) = (self.met.as_mut()).filter(|met| met.introduction == *with) {
                    met.transport = Some(transport);
                    if let Some(other) = other(&with) {
                        info!("both players see the same digits");
                        self.tell(Report::Agreed(other));
                    }
                }
            }
            Event::PairingFailed(why) => {
                info!(?why, "a device is not added");
                let is_expected = self.is_meeting || self.met.is_some();
                if !is_expected && why != PairingFailure::SameKey {
                    // The player gave it up, or never heard of it.
                    return;
                }
                self.not_met(match why {
                    PairingFailure::Different => NotAdded::DigitsDiffer,
                    PairingFailure::Refused => NotAdded::Refused,
                    PairingFailure::SameKey => NotAdded::SameConsole,
                    PairingFailure::Lost | PairingFailure::TooMany => NotAdded::Lost,
                    PairingFailure::NotFound => NotAdded::NotFound,
                });
            }
            Event::Online { device, .. } => {
                if self.online.insert(device) && self.is_of_home(&device) {
                    info!("a device of the home answers");
                }
                self.saw(&device, SystemTime::now());
                // It may have been away when one was taken out.
                self.tell_devices_to(&[device]);
                self.show_home();
                self.go_on_with_games_of(&device);
                self.tell_transfers();
            }
            Event::Offline { device } => {
                if self.online.remove(&device) && self.is_of_home(&device) {
                    info!("a device of the home no longer answers");
                }
                self.saw(&device, SystemTime::now());
                self.forget_sent(|away| *away == device);
                self.show_home();
                self.tell_transfers();
            }
            Event::RemovedFromHome { by } => self.taken_out(&by),
            Event::Learnt(part) => self.learnt(part),
            Event::SavesArriving {
                from,
                player,
                game,
                is_over,
            } => self.save_arrives(from, &player, game, is_over),
            Event::Transfer { game, state } => self.game_moves(&game, state),
        }
    }

    fn compare(&mut self, digits: peer::Digits, with: Introduction) {
        self.is_meeting = false;
        let Some(other) = other(&with) else {
            // An application is not added as a console is.
            if let Some(client) = self.client() {
                client.answer_pairing(digits, false);
            }
            self.tell(Report::NotAdded(NotAdded::Failed));
            return;
        };
        self.met = Some(Met {
            introduction: with,
            digits,
            transport: None,
        });
        let mut shown = [0; 6];
        for (digit, shown) in digits.to_string().bytes().zip(&mut shown) {
            *shown = digit - b'0';
        }
        info!("digits to compare");
        self.tell(Report::Compare(Digits(shown), other));
    }

    fn learnt(&mut self, part: Part) {
        info!(?part, "learnt from the home");
        match part {
            Part::Devices => {
                self.give_friends();
                self.tell_of_devices();
                self.show_home();
                self.tell_elsewhere();
            }
            Part::Players => {
                self.tell(Report::PlayersChanged);
                self.show_home();
                self.tell_elsewhere();
            }
            Part::Marks => {
                self.tell(Report::PlayersChanged);
                self.tell_elsewhere();
            }
            Part::Games => self.tell_elsewhere(),
            Part::Saves => {
                self.look_further();
                self.saves_changed();
            }
            Part::Layouts => self.tell(Report::LayoutsChanged),
            Part::Wanted => {}
        }
    }

    /// What another device added or took out.
    fn tell_of_devices(&mut self) {
        let names = match self.names() {
            Ok(names) => names,
            Err(error) => {
                error!(%error, "cannot read the devices of the home");
                return;
            }
        };
        let is_in = |list: &[(PublicKey, String)], key| list.iter().any(|(known, _)| *known == key);
        for (key, name) in &names {
            if !is_in(&self.known, *key) {
                let news = News::DeviceAdded(device_id(key), name.clone());
                self.tell(Report::News(news));
            }
        }
        for (key, name) in &self.known {
            if !is_in(&names, *key) {
                let news = News::DeviceRemoved(device_id(key), name.clone());
                self.tell(Report::News(news));
            }
        }
        self.now_known(names);
    }

    /// The devices of the home are these now.
    fn now_known(&mut self, names: Vec<(PublicKey, String)>) {
        let before = std::mem::replace(&mut self.known, names);
        let is_in = |key: &PublicKey| self.known.iter().any(|(known, _)| known == key);
        let left = before.iter().map(|(key, _)| key).filter(|key| !is_in(key));
        let left: BTreeSet<_> = left.map(device_id).collect();
        if !left.is_empty() {
            self.forget_wishes_with(&left);
        }
    }

    fn names(&self) -> Result<Vec<(PublicKey, String)>, Error> {
        let devices = self.library.home_devices()?.into_iter();
        Ok(devices
            .map(|known| (known.device.key, known.device.name))
            .collect())
    }

    /// Another device of the home took this console out: it goes on alone, under a new key.
    fn taken_out(&mut self, by: &PublicKey) {
        let name = self.name_of(by);
        self.end_program();
        self.forget_home();
        self.tell(Report::News(News::TakenOut(name)));
    }

    /// Goes on alone, with other keys.
    fn forget_home(&mut self) {
        self.leaving = match self.library.leave_home() {
            Ok(()) => None,
            Err(error) => {
                let next = |wait: Duration| (2 * wait).min(LEAVE_AGAIN_AT_MOST);
                let wait = self
                    .leaving
                    .map_or(LEAVE_AGAIN, |leaving| next(leaving.wait));
                error!(%error, ?wait, "cannot forget the home that this console is out of");
                Some(Leaving {
                    at: Instant::now() + wait,
                    wait,
                })
            }
        };
        self.known = self.names().unwrap_or_default();
        self.show_home();
        self.forget_games();
        self.tell_elsewhere();
        self.go_on_with_games();
    }

    fn is_of_home(&self, key: &PublicKey) -> bool {
        self.known.iter().any(|(known, _)| known == key)
    }

    fn name_of(&self, key: &PublicKey) -> String {
        let known = self.known.iter().find(|(known, _)| known == key);
        known.map_or_else(String::new, |(_, name)| name.clone())
    }

    fn show_home(&self) {
        match self.home() {
            Ok(home) => self.tell(Report::Home(Box::new(home))),
            Err(error) => error!(%error, "cannot read the devices of the home"),
        }
    }

    fn home(&self) -> Result<Home, Error> {
        let library = &self.library;
        let seen = |key: &PublicKey, last: Option<SystemTime>| {
            if self.online.contains(key) {
                Seen::Now
            } else {
                last.map_or(Seen::Never, Seen::At)
            }
        };
        let (mut devices, mut undecided) = (Vec::new(), Vec::new());
        for known in library.home_devices()? {
            // An application has a page of its own to come.
            let Some(kind) = kind(known.device.kind) else {
                continue;
            };
            let device = Device {
                id: device_id(&known.device.key),
                kind,
                name: known.device.name,
                seen: seen(&known.device.key, known.last_seen),
                depends_on: known.depends_on.iter().map(device_id).collect(),
            };
            if known.is_undecided {
                undecided.push(device);
            } else {
                devices.push(device);
            }
        }
        let mut friends: Vec<_> = (library.friends()?.into_iter())
            .map(|friend| Friend {
                id: device_id(&friend.key),
                seen: seen(&friend.key, friend.last_seen()),
                name: friend.name,
            })
            .collect();
        for list in [&mut devices, &mut undecided] {
            list.sort_by_cached_key(|device| device.name.to_lowercase());
        }
        friends.sort_by_cached_key(|friend| friend.name.to_lowercase());
        let removed = library.removed_devices()?.into_iter().map(|removed| {
            let accepted_by = removed.accepted_by.into_iter().map(|device| device.name);
            Removed {
                name: removed.name,
                accepted_by: accepted_by.collect(),
            }
        });
        Ok(Home {
            name: library.device_name()?,
            shows_games: library.shows_games()?,
            removed: removed.collect(),
            players: self.unknown_players(&devices)?,
            devices,
            friends,
            undecided,
        })
    }

    fn unknown_players(&self, devices: &[Device]) -> Result<Vec<UnknownPlayer>, Error> {
        let questions = self.library.player_questions()?;
        if questions.is_empty() {
            return Ok(Vec::new());
        }
        let profiles = self.library.profiles()?;
        let elsewhere: Vec<_> = (self.library.home_players()?.into_iter())
            .map(player_elsewhere)
            .collect();
        // A server has no player of its own.
        let mut consoles = devices
            .iter()
            .filter(|device| device.kind == DeviceKind::Console);
        let there = match (consoles.next(), consoles.next()) {
            (Some(only), None) => PlaysOn::Console(only.name.clone()),
            _ => PlaysOn::AnotherConsole,
        };
        let unknown = questions.into_iter().filter_map(|question| match question {
            PlayerQuestion::Profile { profile, same_as } => {
                let known = profiles.iter().find(|known| known.id == profile)?;
                let mut same = elsewhere.clone();
                // The likeliest first.
                same.sort_by_key(|player| Some(player.id) != same_as);
                Some(UnknownPlayer {
                    player: player_here(known),
                    plays_on: PlaysOn::ThisConsole,
                    same_as: same,
                })
            }
            PlayerQuestion::Player(player) => Some(UnknownPlayer {
                player: player_elsewhere(player),
                plays_on: there.clone(),
                same_as: profiles.iter().map(player_here).collect(),
            }),
        });
        Ok(unknown.collect())
    }

    fn obey(&mut self, command: Command) {
        let is_done = match command {
            Command::Look => {
                self.is_looking = true;
                // The program says who this console is to the one that it meets.
                if self.is_changed() {
                    self.end_program();
                }
                if let Some(program) = self.program.as_ref().filter(|program| program.is_up) {
                    program.client.open_pairing();
                }
                return;
            }
            Command::StopLooking => {
                self.is_looking = false;
                self.met = None;
                self.meeting += 1;
                self.is_meeting = false;
                self.found.clear();
                if let Some(client) = self.client() {
                    client.close_pairing();
                }
                return;
            }
            Command::Meet(id) => return self.meet(id),
            Command::MeetAt(address) => return self.meet_at(address),
            Command::Compared(are_the_same) => {
                if let (Some(client), Some(met)) = (self.client(), &self.met) {
                    client.answer_pairing(met.digits, are_the_same);
                }
                if !are_the_same {
                    self.met = None;
                }
                return;
            }
            Command::Add(kind) => return self.add(kind),
            Command::ReadCovers(games) => return self.read_covers(&games),
            Command::Fetch(game, version) => return self.fetch(game, version),
            Command::SendGame(game, to) => return self.send_game(game, to),
            Command::AnswerProposed {
                from,
                game,
                version,
                takes,
            } => return self.answer_proposed(from, game, version, takes),
            Command::StopFetching(game, version) => return self.stop_fetching(game, version),
            Command::HoldGames(are_held) => return self.hold_games(are_held),
            Command::PrepareSave(player, game) => return self.report_save(player, game),
            Command::ChooseSave(player, game, save) => {
                return self.choose_save(player, game, save);
            }
            Command::FollowEarlierSaves(of) => {
                self.earlier = of;
                self.tell_earlier_saves();
                return;
            }
            Command::ReturnToSave(player, game, number) => {
                return self.return_to_save(player, game, number);
            }
            Command::DeleteSaveEverywhere {
                player,
                game,
                known,
            } => return self.delete_save_everywhere(player, game, &known),
            Command::Rename(name) => self.rename(&name),
            Command::RenameDevice(device, name) => self.rename_device(device, name),
            Command::ShowGames(shown) => self.library.set_shows_games(shown).map(|()| true),
            Command::Remove { device, with } => self.remove(device, &with),
            Command::ForgetFriend(device) => {
                self.forget_sent(|left| *left == key(device));
                self.forget_wishes_with(&BTreeSet::from([device]));
                let forgotten = self.library.remove_friend(&key(device));
                self.give_friends();
                forgotten
            }
            Command::Decide { device, stays } => {
                let device = key(device);
                self.change_devices(|list, own| {
                    if stays {
                        list.keep(own, &device).map(drop)
                    } else {
                        list.remove(own, &device)
                    }
                })
            }
            Command::Leave => self.leave(),
            Command::Match(player, answer) => self.match_player(player, answer),
        };
        let why = match is_done {
            Ok(true) => None,
            Ok(false) => Some("it is no longer possible".to_owned()),
            Err(error) => Some(error.to_string()),
        };
        if let Some(why) = why {
            error!(why, "what the player asked of the devices is not kept");
            self.tell(Report::News(News::NotChanged));
        }
        match self.names() {
            Ok(names) => self.now_known(names),
            Err(error) => error!(%error, "cannot read the devices of the home"),
        }
        if let Some(client) = self.client() {
            client.changed();
        }
        self.show_home();
        self.tell_elsewhere();
    }

    fn meet(&mut self, id: FoundId) {
        self.meeting += 1;
        self.is_meeting = true;
        let found = self.found.iter().find(|(known, _)| *known == id);
        match (found, self.client()) {
            (Some((_, candidate)), Some(client)) => client.pair(*candidate),
            _ => self.not_met(NotAdded::Lost),
        }
    }

    /// A name can take long to give an address, which nothing else waits for.
    fn meet_at(&mut self, typed: String) {
        self.meeting += 1;
        self.is_meeting = true;
        let meeting = self.meeting;
        let address = blocking::unblock(move || address_of(&typed));
        let answer = address.map(move |address| Answer::Address(meeting, address));
        self.awaited_answers.push(answer.boxed());
    }

    /// Adds the device that both players just confirmed.
    fn add(&mut self, kind: AddAs) {
        let met = self.met.take();
        let Some((with, transport)) = met.and_then(|met| Some((met.introduction, met.transport?)))
        else {
            self.tell(Report::NotAdded(NotAdded::Lost));
            return;
        };
        if matches!(kind, AddAs::Member) && self.has_another_home(&with) {
            self.tell(Report::NotAdded(NotAdded::InAnotherHome));
            return;
        }
        let added = match kind {
            AddAs::Member => self.change_devices(|list, own| {
                let device = peer::Device {
                    key: with.key,
                    transport,
                    proof: with.proof,
                    kind: with.kind,
                    name: with.name.clone(),
                    version: 1,
                };
                list.add(own, &device).map(drop)
            }),
            AddAs::Friend => self
                .library
                .add_friend(&FriendConsole {
                    key: with.key,
                    transport,
                    name: with.name.clone(),
                    seen: None,
                })
                .inspect(|_| self.give_friends()),
        };
        match added {
            Ok(true) => {
                self.known = self.names().unwrap_or_default();
                self.show_home();
                info!(?kind, "device added");
                self.tell(Report::Added(device_id(&with.key)));
            }
            Ok(false) => self.tell(Report::NotAdded(NotAdded::Failed)),
            Err(error) => {
                error!(%error, "a device cannot be kept");
                self.tell(Report::NotAdded(NotAdded::Failed));
            }
        }
    }

    /// Whether this console and that one each share with others. Two homes do not become one.
    fn has_another_home(&self, with: &Introduction) -> bool {
        with.is_in_a_home
            && !self.known.is_empty()
            && self.known.iter().all(|(known, _)| *known != with.key)
    }

    /// Changes the list and tells those connected. False when the list does not take the change.
    fn change_devices(
        &self,
        change: impl FnOnce(&mut peer::DeviceList, &peer::SecretKey) -> Result<(), ListError>,
    ) -> Result<bool, Error> {
        if let Err(error) = self.library.change_devices(change)? {
            warn!(%error, "the list of devices stays as it is");
            return Ok(false);
        }
        // One that joins the home is no friend's.
        self.give_friends();
        if let Some(client) = self.client() {
            client.devices_changed();
        }
        self.tell_devices_to(&self.online.iter().copied().collect::<Vec<_>>());
        Ok(true)
    }

    /// Gives the list of the devices to some of them, and notes which ones took it.
    fn tell_devices_to(&self, devices: &[PublicKey]) {
        let list = match self.library.device_list() {
            Ok(list) => list,
            Err(error) => {
                error!(%error, "cannot read the devices of the home");
                return;
            }
        };
        let Some(client) = self.client() else {
            return;
        };
        let statements = list.statements();
        // The consoles of friends are online too, and are told nothing of the home.
        for &device in devices.iter().filter(|key| list.device(key).is_some()) {
            let told = client.request(&device, Request::Devices(statements.clone()));
            let statements = statements.clone();
            let answer = told.map(move |told| match told {
                Ok(peer::Answer::Devices(_)) => Answer::Told(device, statements),
                Ok(answer) => {
                    warn!(?answer, "a device does not take the list of the devices");
                    Answer::NotTold
                }
                Err(error) => {
                    warn!(%error, "a device may not know who left the home");
                    Answer::NotTold
                }
            });
            self.awaited_answers.push(answer.boxed());
        }
    }

    /// Tells the program which friends may connect, and what they may get.
    fn give_friends(&self) {
        let Some(client) = self.client() else {
            return;
        };
        let known = (self.library.friends()).and_then(|it| Ok((it, self.library.given_games()?)));
        match known {
            Ok((friends, mut given)) => client.set_friends(
                (friends.into_iter())
                    .map(|friend| peer::Friend {
                        games: given.remove(&friend.key).unwrap_or_default(),
                        key: friend.key,
                        transport: friend.transport,
                        name: friend.name,
                    })
                    .collect(),
            ),
            Err(error) => error!(%error, "cannot read the consoles of friends"),
        }
    }

    fn rename(&self, name: &str) -> Result<bool, Error> {
        let is_named = self.library.set_device_name(name)?;
        if let Some(client) = self.client() {
            client.devices_changed();
        }
        Ok(is_named)
    }

    fn rename_device(&self, device: DeviceId, name: String) -> Result<bool, Error> {
        let device = key(device);
        self.change_devices(|list, own| list.rename(own, &device, name).map(drop))
    }

    /// Those that `device` had added and that stay are vouched for by this console.
    fn remove(&self, device: DeviceId, with: &[DeviceId]) -> Result<bool, Error> {
        let device = key(device);
        let with: Vec<_> = with.iter().copied().map(key).collect();
        self.change_devices(|list, own| {
            let added: Vec<_> = list.depending_on(&device).map(|added| added.key).collect();
            for added in added.iter().filter(|added| !with.contains(added)) {
                list.keep(own, added)?;
            }
            for gone in with.iter().chain([&device]) {
                list.remove(own, gone)?;
            }
            Ok(())
        })
    }

    /// The others are told first, as long as they answer.
    fn leave(&mut self) -> Result<bool, Error> {
        let own = self.library.home_key()?;
        let list = self.library.device_list()?;
        if !self.change_devices(|list, key| list.remove(key, &own))? {
            return Ok(false);
        }
        let statements = self.library.device_list()?.statements();
        if let Some(client) = self.client() {
            let others = self.online.iter().filter(|key| list.device(key).is_some());
            let told = others.map(async |device| {
                let request = Request::Devices(statements.clone());
                if let Err(error) = client.request(device, request).await {
                    warn!(%error, "a device does not hear that this console leaves");
                }
            });
            let told = pin!(future::join_all(told));
            async_io::block_on(future::select(told, Timer::after(FAREWELL)));
        }
        self.end_program();
        self.forget_home();
        Ok(true)
    }

    fn match_player(&self, id: ProfileId, answer: PlayerAnswer) -> Result<bool, Error> {
        let is_here = (self.library.profiles()?.iter()).any(|profile| profile.id == id);
        let is_done = if is_here {
            let answer = match answer {
                PlayerAnswer::SameAs(player) => ProfileAnswer::SameAs(player),
                PlayerAnswer::Add => ProfileAnswer::Add,
                PlayerAnswer::KeepApart => ProfileAnswer::KeepHere,
            };
            self.library.answer_for_profile(&id, answer)?
        } else {
            let answer = match answer {
                PlayerAnswer::SameAs(profile) => WhoPlays::SameAs(profile),
                PlayerAnswer::Add => WhoPlays::Add,
                PlayerAnswer::KeepApart => WhoPlays::NotHere,
            };
            let profile = self.library.answer_for_player(&id, answer)?;
            profile.is_some() || answer == WhoPlays::NotHere
        };
        self.tell(Report::PlayersChanged);
        Ok(is_done)
    }

    fn save_arrives(&mut self, from: PublicKey, player: &ProfileId, game: GameId, is_over: bool) {
        let profile = match self.library.profile_of_player(player) {
            Ok(Some(profile)) => profile,
            Ok(None) => return,
            Err(error) => {
                error!(%error, "cannot tell whose save arrives");
                return;
            }
        };
        let arrival = (profile, game, from);
        if is_over {
            self.arriving.remove(&arrival);
        } else {
            self.arriving.insert(arrival);
        }
        if self.awaited == Some((profile, game)) {
            self.report_save(profile, game);
        }
    }

    /// Tells the start of a game what is known of its save.
    fn report_save(&mut self, player: ProfileId, game: GameId) {
        let mut arriving = self.arriving.iter();
        if let Some((.., from)) = arriving.find(|(of, it, _)| (*of, *it) == (player, game)) {
            let state = SaveState::Arriving(self.name_of(from));
            self.awaited = Some((player, game));
            self.tell(Report::Save(player, game, state));
            return;
        }
        self.awaited = None;
        let state = match self.library.waiting_saves(&player, &game) {
            Ok(waiting) => {
                if waiting.lacks_room {
                    self.tell(Report::News(News::NoRoomForSave(game)));
                }
                if !waiting.needing_newer_bathynomos.is_empty() {
                    self.tell(Report::News(News::NeedsNewerVersion(game)));
                }
                self.to_choose(&waiting.choices)
            }
            Err(error) => {
                warn!(%game, %error, "a game starts without a look at the saves of the others");
                SaveState::Ready
            }
        };
        if matches!(state, SaveState::Differ(_)) {
            info!("a game waits for the player to choose its save");
        }
        self.tell(Report::Save(player, game, state));
    }

    fn to_choose(&self, choices: &[SaveVersion]) -> SaveState {
        if choices.is_empty() {
            return SaveState::Ready;
        }
        let saves = choices.iter().map(|save| HomeSave {
            id: SaveId(*save.revision.as_bytes()),
            console: self.maker(&save.made, save.sent_by.as_deref()),
            written: clock::when_shown(&self.zone, save.made.written),
            played: Duration::from_secs(save.made.play_time),
            is_deletion: save.is_deletion,
        });
        let mut saves: Vec<_> = saves.collect();
        // The first one has the focus.
        saves.sort_by_key(|save| save.is_deletion);
        SaveState::Differ(saves)
    }

    /// The name of the console that made a save, which the device `sent_by` sent if one did;
    /// none for this one. It has the name that the player knows, not the one that the save
    /// says: a device that sends one as made by this console, or by one that is not in the
    /// home, is named itself.
    fn maker(&self, made: &Made, sent_by: Option<&str>) -> Option<String> {
        let sent_by = sent_by?;
        let known = |console: &str| {
            let mut known = self.known.iter();
            known.find(|(key, _)| key.to_string() == console)
        };
        let name = known(&made.console).or_else(|| known(sent_by));
        Some(name.map_or_else(|| made.console_name.clone(), |(_, name)| name.clone()))
    }

    fn choose_save(&mut self, player: ProfileId, game: GameId, save: SaveId) {
        let chosen = (self.library).choose_save(&player, &game, RevisionId::from_bytes(save.0));
        match chosen {
            Ok(true) => {
                if let Some(client) = self.client() {
                    client.changed();
                }
            }
            // They changed since they were shown.
            Ok(false) => {}
            Err(error) => {
                error!(%game, %error, "the save that the player chose is not taken");
                self.tell(Report::News(match error {
                    Error::NoRoom => News::NoRoomForSave(game),
                    _ => News::NotReturned(game),
                }));
            }
        }
        self.report_save(player, game);
    }

    /// What the shell shows of the saves is told again.
    fn saves_changed(&mut self) {
        self.tell_earlier_saves();
        self.tell_carried();
    }

    fn tell_earlier_saves(&self) {
        let Some((player, game)) = self.earlier else {
            return;
        };
        let saves = match self.library.earlier_saves(&player, &game) {
            Ok(saves) => saves,
            Err(error) => {
                error!(%game, %error, "cannot read the earlier saves");
                Vec::new()
            }
        };
        let saves = saves.into_iter().map(|save| EarlierSave {
            number: save.number,
            console: self.maker(&save.made, save.sent_by.as_deref()),
            written: clock::when_shown(&self.zone, save.made.written),
            played: Duration::from_secs(save.made.play_time),
        });
        self.tell(Report::EarlierSaves(player, game, saves.collect()));
    }

    fn tell_carried(&mut self) {
        match self.library.carried_size() {
            Ok(size) if size != self.carried => {
                self.carried = size;
                self.tell(Report::Carried(size));
            }
            Ok(_) => {}
            Err(error) => error!(%error, "cannot measure the saves of the other consoles"),
        }
    }

    fn return_to_save(&mut self, player: ProfileId, game: GameId, number: u64) {
        match self.library.return_to_save(&player, &game, number) {
            Ok(true) => self.changed_here(),
            result => {
                error!(%game, ?result, "the save that the player went back to is not taken");
                self.tell(Report::News(News::NotReturned(game)));
                self.saves_changed();
            }
        }
    }

    fn delete_save_everywhere(
        &mut self,
        player: ProfileId,
        game: GameId,
        known: &BTreeSet<SaveId>,
    ) {
        let known = known
            .iter()
            .map(|id| RevisionId::from_bytes(id.0))
            .collect();
        let deleted = (self.library).delete_save_everywhere(&player, &game, &known);
        let is_done = matches!(deleted, Ok(true));
        if is_done {
            self.changed_here();
        } else {
            error!(%game, ?deleted, "the save is not deleted everywhere");
        }
        self.tell(Report::DeletedEverywhere(is_done));
    }

    /// Tells of the open games that went on elsewhere, and of those that no longer did.
    fn look_further(&mut self) {
        let further = match self.library.gone_further() {
            Ok(further) => further,
            Err(error) => {
                error!(%error, "cannot tell whether a game went on elsewhere");
                return;
            }
        };
        let mut before = mem::take(&mut self.further);
        for (player, game, save) in further {
            if before.remove(&(player, game)) != Some(save.revision) {
                let console = self.maker(&save.made, save.sent_by.as_deref());
                self.tell(Report::WentFurther(player, game, console));
            }
            self.further.insert((player, game), save.revision);
        }
        for (player, game) in before.into_keys() {
            self.tell(Report::WentFurther(player, game, None));
        }
    }
}

/// `None` for what this version cannot add from here.
fn kind(kind: peer::DeviceKind) -> Option<DeviceKind> {
    match kind {
        peer::DeviceKind::Console => Some(DeviceKind::Console),
        peer::DeviceKind::HomeService => Some(DeviceKind::Server),
        peer::DeviceKind::Application | peer::DeviceKind::Unknown => None,
    }
}

fn other(with: &Introduction) -> Option<Other> {
    Some(Other {
        kind: kind(with.kind)?,
        name: with.name.clone(),
    })
}

fn device_id(key: &PublicKey) -> DeviceId {
    DeviceId(*key.as_bytes())
}

fn key(device: DeviceId) -> PublicKey {
    PublicKey::from_bytes(device.0)
}

fn player_here(profile: &Profile) -> Player {
    Player {
        id: profile.id,
        name: profile.name.clone(),
        avatar: profile.avatar.clone(),
    }
}

fn player_elsewhere(player: HomePlayer) -> Player {
    let number = player.look.number.unwrap_or(1);
    let name = player.look.name;
    Player {
        id: player.id,
        name: name.map_or(ProfileName::Default(number), ProfileName::Chosen),
        avatar: player.look.avatar,
    }
}

/// The address that the player typed: of the machine, by its number or its name, with a port
/// or not.
fn address_of(typed: &str) -> Option<SocketAddr> {
    let typed = typed.trim();
    if let Ok(address) = typed.parse() {
        return Some(address);
    }
    if let Ok(machine) = typed.parse::<IpAddr>() {
        return Some(SocketAddr::new(machine, PORT));
    }
    let (name, port) = match typed.rsplit_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (typed, PORT),
    };
    (name, port).to_socket_addrs().ok()?.next()
}

#[cfg(test)]
mod tests;
