//! Runs game effects, changes the profiles, holds the inhibitor of sleep
//! and shutdown, and stores the settings, one at a time but for the closing of
//! a game, and reports their outcome as [`Input`]s.
//!
//! The supervisor runs on its own thread with its own executor, so a slow D-Bus
//! call never blocks the UI thread. Commands arrive in the order the state
//! machine issued them, so the inhibitor goes after the pause or the stop
//! issued before. A start is answered by `GameStarted` or `GameStartFailed`; a
//! stop that comes before its answer cancels it, and it is then answered once
//! the unit has ended. A close is a stop that leaves the game open, paused,
//! when its save cannot be written, which `GameUnsaved` reports. A pause is
//! answered by the length of its session; a stop by the game's exit, or by
//! `GameStopFailed`. A kill is answered by the game's
//! exit alone. A pause, a resume or a change of the settings or of the disc is
//! answered by `GameEffectFailed` when it fails, or by the game's exit if the
//! game ended instead; a disc that the engine does not take, by `DiscNotTaken`.
//! Each time it has frozen a game, it reports `GameFrozen`. A stop that finds
//! no game is not answered: the game already ended by itself, and that exit was
//! reported. A game whose end can no longer be watched is stopped, or killed if
//! it cannot be, then reported as `GameLost`. While a game is open, `SaveError`
//! reports whether its saves reach the storage, and `Discs` which of its discs
//! is in the drive, at first and at each change. Each time a game stops
//! running, paused or ended, its play time is recorded and `Played` reports the
//! profile's new history of it, before the end if it ended.
//!
//! The library knows when a game may write its save: a run begins before the
//! game starts, is held while a pause keeps the save as it was written, and ends
//! before the end is reported, so that whoever hears of it finds the save ready
//! for the other devices of the home.
//!
//! A game may take a minute to close, so it is stopped beside the commands:
//! a kill, the settings and what leaves the game alone are served meanwhile.
//! What concerns the closing game waits for its end, as do a start, the removal
//! of a profile, and the release and the taking of the inhibitor: the system
//! goes on only once every save is written.
//!
//! An installer that the player answers takes the place of a game: `GameStarted`
//! and what follows a pause, a resume or a stop answer for it too, but for its
//! end, `InstallerEnded`. The library then finishes the installation, and tells
//! what comes of its transfer.
//!
//! A change of the profiles is answered by its
//! [`profiles::Report`](crate::profiles::Report). It keeps its turn among the
//! starts and what follows them, so a game starts for a profile the library
//! already has as the current one. Only a stop that cancels a start goes
//! before the commands that wait for that start: the state asks for no change
//! of the current profile while a game's unit is left, and any other change
//! leaves the game alone.

use std::collections::{BTreeMap, VecDeque};
use std::mem;
use std::pin::pin;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bathynomos_achievements::watch;
use bathynomos_games::{
    AchievementProgress, App, Closing, ConsoleButtons, ControllerHints, DiscDrive, Exit, Game,
    GameId, GameSettings, Games, Launch, OpenInstaller, PausedSave, ProfileId, ProgramSettings,
    Recovered, SaveError, Speed, SystemId, Unlocked,
};
use bathynomos_library::{Achievement, Candidate, Interrupt, Place, TransferId};
use bathynomos_machine_report::Machine;
use bathynomos_recipe::{Kind, Recipe};
use futures_util::future::{self, BoxFuture, Either};
use futures_util::stream::{self, BoxStream, Fuse, FuturesUnordered};
use futures_util::{FutureExt, Stream, StreamExt};
use tracing::{error, info, warn};

use crate::achievements;
use crate::engines::{InUse, Wanted};
use crate::first_boot::{self, Step};
use crate::importer::{Report, clear_caches};
use crate::installers::{self, Opener};
use crate::library::Library;
use crate::logind::{self, Inhibit};
use crate::paths::Paths;
use crate::profiles;
use crate::settings::{GameLayout, Settings};
use crate::state::{Discs, Input, RecoveredGame, TransferEvent, TransferRun, TransferStopped};

#[derive(Debug, Clone)]
pub enum Command {
    /// Starts a game for the profile that plays it.
    Start {
        profile: ProfileId,
        game: Box<bathynomos_library::Game>,
        program: ProgramSettings,
    },
    /// Opens the installer of a transfer, for the player to answer.
    OpenInstaller {
        id: TransferId,
        run: TransferRun,
        candidate: Box<Candidate>,
        place: Place,
    },
    Pause,
    Resume,
    /// Closes what is open, unless it is a game whose save cannot be written.
    Close,
    Stop,
    /// Kills the unit of a game whose stop failed.
    Kill,
    /// The game came to the front: its session counts as play.
    Shown,
    /// Tells the open game whether the console does work of its own from now on,
    /// which can hold it back.
    ConsoleBusy(bool),
    /// Puts the disc at this place in the discs of the open game in the drive.
    ChangeDisc(usize),
    /// Reports how long the open game has been played.
    ReadSession,
    /// Releases the inhibitor of sleep and shutdown: the system may go on.
    ReleaseInhibitor,
    /// Takes the inhibitor again.
    TakeInhibitor,
    /// Changes the profiles.
    Profile(profiles::Request),
    /// Marks a game as a favourite of a profile, or no longer does.
    SetFavourite {
        profile: ProfileId,
        game: GameId,
        favourite: bool,
    },
    /// Gives the open game the buttons of the controller last used.
    TellController(ControllerHints),
    /// Stores the settings, gives the open game those of games, and puts in use the
    /// engines that developer mode asks for.
    StoreSettings(Settings),
    /// Reads the buttons of the games, after the changes asked for before.
    ReadLayouts,
    /// Stores the buttons of a game.
    StoreLayout(GameId, GameLayout),
    /// Records that the first boot is done up to a step.
    RecordFirstBoot(Step),
}

#[derive(Debug, thiserror::Error)]
enum StartError {
    #[error("a game is already running")]
    Busy,
    #[error("no engine runs {0}")]
    NoEngine(SystemId),
    #[error("the console has no profile {0}")]
    NoProfile(ProfileId),
    #[error(transparent)]
    Library(#[from] bathynomos_library::Error),
    #[error(transparent)]
    Games(#[from] bathynomos_games::Error),
}

/// What happens to the current game by itself.
enum Event {
    /// Why its last save failed, or none while its saves reach the storage.
    Save(zbus::Result<Option<SaveError>>),
    /// The disc drive of its console.
    Discs(zbus::Result<DiscDrive>),
    /// Whether the console keeps up with it, if its engine can tell.
    Speed(zbus::Result<Option<Speed>>),
    /// What was unlocked since it started.
    Unlocked(zbus::Result<Vec<Unlocked>>),
    /// How far the player is in the achievements that count something.
    Progress(zbus::Result<Vec<AchievementProgress>>),
    /// It has begun to end by itself, and may still write its save.
    Ending(bathynomos_games::Result<()>),
    Ended(bathynomos_games::Result<Exit>),
    /// The installer that the player answers.
    InstallerEnded(bathynomos_games::Result<()>),
}

/// What the supervisor waits for.
enum Next {
    Command(Result<Command, async_channel::RecvError>),
    Event(Event),
    Closed(Closed),
}

/// What closes beside the commands.
enum Closed {
    /// What is open, which a `Stop` or a `Close` asked to end.
    Stopped(bathynomos_games::Result<End>),
    /// The game that is open, which a `Close` left so: its save cannot be written.
    Unsaved(SaveError),
    /// What is open, whose end could no longer be watched.
    Lost,
    /// A game of a previous shell, which this one cannot show.
    Stray,
}

/// The play time of the current game's session, recorded in the library
/// each time the game stops running, paused or ended, if the game ever came
/// to the front. Time spent paused does not count.
#[derive(Debug)]
struct Session {
    profile: ProfileId,
    game: GameId,
    shown: bool,
    /// The whole session, up to the last pause.
    length: Duration,
    /// What the library does not hold yet, up to the last pause.
    played: Duration,
    /// Whether the game has run since the last record.
    ran: bool,
    running_since: Option<Instant>,
    /// Whether the console does work of its own meanwhile.
    console_busy: bool,
}

impl Session {
    fn new(profile: ProfileId, game: GameId, running: bool) -> Self {
        Self {
            profile,
            game,
            shown: false,
            length: Duration::ZERO,
            played: Duration::ZERO,
            ran: false,
            running_since: running.then(Instant::now),
            console_busy: false,
        }
    }

    fn paused(&mut self) {
        if let Some(since) = self.running_since.take() {
            let ran = since.elapsed();
            self.length += ran;
            self.played += ran;
            self.ran = true;
        }
    }

    /// What the session lasts by now.
    fn length(&self) -> Input {
        let running = self
            .running_since
            .map_or(Duration::ZERO, |since| since.elapsed());
        Input::SessionLength {
            length: self.length + running,
            unrecorded: self.played + running,
        }
    }

    fn is_paused(&self) -> bool {
        self.running_since.is_none()
    }

    fn resumed(&mut self) {
        self.running_since.get_or_insert_with(Instant::now);
    }

    /// The play time to record now, in whole seconds as the library counts
    /// it; none for a game that never came to the front or has not run since
    /// the last record.
    fn unrecorded(&self) -> Option<Duration> {
        (self.shown && self.ran).then(|| Duration::from_secs(self.played.as_secs()))
    }

    /// The library holds `length` more.
    fn recorded(&mut self, length: Duration) {
        self.played -= length;
        self.ran = false;
    }
}

/// What the open game may lack, and is given as it resumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Owed {
    Nothing,
    /// The controller, or whether the console is busy, changed while it was
    /// paused, which does not thaw it.
    Change,
    /// Its engine did not take its settings, or a previous shell started it.
    Settings,
}

impl Owed {
    /// Once every setting was written, which the engine has `taken` or not.
    fn after(taken: bool) -> Self {
        if taken { Self::Nothing } else { Self::Settings }
    }
}

/// How what was open ended.
enum End {
    Game(Exit),
    Installer,
}

impl From<End> for Input {
    fn from(end: End) -> Self {
        match end {
            End::Game(exit) => Self::GameExited(exit),
            End::Installer => Self::InstallerEnded,
        }
    }
}

/// What has a unit that the shell shows.
#[derive(Clone)]
enum Open {
    Game(Game),
    /// An installer that the player answers, for the library, which `interrupt` ends.
    Installer {
        installer: OpenInstaller,
        interrupt: Arc<Interrupt>,
    },
}

impl Open {
    /// Ends it, and returns how it ended.
    async fn stop(&self) -> bathynomos_games::Result<End> {
        match self {
            Self::Game(game) => game.stop().await.map(End::Game),
            Self::Installer {
                installer,
                interrupt,
            } => {
                interrupt.stop();
                close(installer).await.map(|()| End::Installer)
            }
        }
    }

    /// Ends it, unless it is a game whose save cannot be written.
    async fn close(&self) -> Closed {
        let Self::Game(game) = self else {
            return Closed::Stopped(self.stop().await);
        };
        match game.close().await {
            Ok(Closing::Ended(exit)) => Closed::Stopped(Ok(End::Game(exit))),
            Ok(Closing::Unsaved(error)) => Closed::Unsaved(error),
            Err(error) => Closed::Stopped(Err(error)),
        }
    }

    /// Ends it once its end can no longer be watched, so that it does not run on
    /// unseen once forgotten: a unit that cannot be stopped is killed.
    async fn end_lost(self) {
        let game = match self {
            Self::Game(game) => game,
            Self::Installer { installer, .. } => {
                if let Err(error) = installer.close().await {
                    error!(%error, "cannot tell whether the installer lost track of has ended");
                }
                return;
            }
        };
        let unit = game.unit();
        let ended = match game.stop().await {
            Ok(exit) => Ok(exit),
            Err(error) => {
                error!(%unit, %error, "cannot stop the game lost track of");
                match game.kill().await {
                    Ok(()) => game.ended().await,
                    Err(error) => Err(error),
                }
            }
        };
        match ended {
            Ok(exit) => info!(%unit, ?exit, "ended the game lost track of"),
            Err(error) => {
                error!(%unit, %error, "cannot tell whether the game lost track of has ended")
            }
        }
    }
}

pub struct Supervisor<R> {
    games: Games,
    library: Arc<bathynomos_library::Library>,
    engines: InUse,
    paths: Paths,
    settings: Settings,
    controller: ControllerHints,
    owed: Owed,
    current: Option<Open>,
    /// What is being closed.
    closing: FuturesUnordered<BoxFuture<'static, Closed>>,
    /// Whether what is open is one of them.
    closing_current: bool,
    session: Option<Session>,
    /// logind's delay inhibitor for sleep and shutdown, held while the console
    /// is awake.
    inhibitor: Option<zbus::OwnedFd>,
    report: R,
}

impl<R: Fn(Input) + Clone + Send + 'static> Supervisor<R> {
    pub fn new(
        games: Games,
        library: Arc<bathynomos_library::Library>,
        engines: InUse,
        paths: Paths,
        settings: Settings,
        report: R,
    ) -> Self {
        Self {
            games,
            library,
            engines,
            paths,
            settings,
            controller: ControllerHints::default(),
            owed: Owed::Nothing,
            current: None,
            closing: FuturesUnordered::new(),
            closing_current: false,
            session: None,
            inhibitor: None,
            report,
        }
    }

    /// Adopts the game a previous shell left running, if `games` has it, listed or not, and
    /// `player`, the current profile, plays it; others are stopped, since
    /// nothing could show them. A unit that cannot be read is logged and left
    /// to the next recovery. Reports the games that ended meanwhile, then
    /// `Recovered` once, whatever the outcome. Sleep and shutdown wait for the
    /// shell from here on.
    pub async fn recover(&mut self, games: &Library, player: ProfileId) {
        self.take_inhibitor().await;
        let mut adopted = None;
        match self.games.recover().await {
            Ok(recovered) => {
                let mut running = Vec::new();
                for recovered in recovered {
                    match recovered {
                        Recovered::Running(game) => {
                            running.push((game.profile(), game.id()));
                            adopted =
                                adopted.or(self.recover_game(game, false, games, player).await);
                        }
                        Recovered::Paused(game, save) => {
                            log_paused_save(&game, save);
                            (self.report)(Input::GameFrozen);
                            running.push((game.profile(), game.id()));
                            if matches!(save, PausedSave::Written) {
                                self.hold_save(game.profile(), game.id()).await;
                            }
                            adopted =
                                adopted.or(self.recover_game(game, true, games, player).await);
                        }
                        Recovered::Exited {
                            game,
                            profile,
                            engine,
                            exit,
                        } => {
                            info!(%game, %profile, engine, ?exit, "a game ended while no shell ran");
                            end_run(&self.library, profile, game, is_save_whole(exit)).await;
                            if let Some(game) = games.index_of(&game) {
                                (self.report)(Input::EndedUnwatched { game, exit });
                            }
                        }
                    }
                }
                let library = Arc::clone(&self.library);
                blocking::unblock(move || library.end_other_sessions(&running)).await;
            }
            Err(error) => error!(%error, "cannot recover the game of a previous shell"),
        }
        (self.report)(Input::Recovered(adopted));
    }

    /// Adopts `game` if the shell can show it and has no game yet;
    /// otherwise stops it.
    async fn recover_game(
        &mut self,
        game: Game,
        paused: bool,
        games: &Library,
        player: ProfileId,
    ) -> Option<RecoveredGame> {
        let index = games
            .index_of(&game.id())
            .filter(|_| self.current.is_none() && game.profile() == player);
        let Some(index) = index else {
            warn!(unit = %game.unit(), "stopping a game the shell cannot show");
            self.closing
                .push(stop_stray(game, Arc::clone(&self.library)).boxed());
            return None;
        };
        info!(unit = %game.unit(), paused, "recovered a running game");
        let recovered = RecoveredGame {
            game: index,
            instance: game.unit().to_string(),
            paused,
            ending: false,
        };
        let library = Arc::clone(&self.library);
        let title = games.get(index).cloned();
        let recipe = blocking::unblock(move || library.recipe(&title?)).await;
        self.tell_needs(recipe.as_ref());
        let system = games.get(index).map(|title| title.system);
        let buttons = self.buttons_of(game.engine(), system).await;
        (self.report)(Input::OpenButtons(buttons));
        self.session = Some(Session::new(game.profile(), game.id(), !paused));
        self.current = Some(Open::Game(game));
        self.owed = Owed::Settings;
        Some(recovered)
    }

    /// The buttons of `system` as the engine `id` places them, in use or not.
    async fn buttons_of(&self, id: &str, system: Option<SystemId>) -> Option<ConsoleButtons> {
        let system = system?;
        let (engines, library) = (self.engines.clone(), Arc::clone(&self.library));
        let id = id.to_owned();
        blocking::unblock(move || engines.buttons_of(&id, system, &library)).await
    }

    /// Serves commands until the channel closes and every game being closed
    /// has ended, and reports what happens to the game by itself: its saves
    /// failing or reaching the storage again, the start of its end, and its end.
    pub async fn run(mut self, commands: async_channel::Receiver<Command>) {
        let mut waiting = VecDeque::new();
        // Commands that wait for a game to close, in their order.
        let mut held = VecDeque::new();
        let mut open = true;
        let mut events = self.watch().await;
        loop {
            if let Some(command) = waiting.pop_front() {
                if !self.closing.is_empty()
                    && waits_for_closing(&command, self.closing_current, &held)
                {
                    held.push_back(command);
                } else if self.execute(command, &commands, &mut waiting).await {
                    events = self.watch().await;
                }
                continue;
            }
            if !open && self.closing.is_empty() {
                return;
            }
            let next = {
                let received = async {
                    if open {
                        commands.recv().await
                    } else {
                        future::pending().await
                    }
                };
                let event = pin!(next_of(&mut events));
                let closed = pin!(next_of(&mut self.closing));
                let happened = future::select(event, closed);
                match future::select(pin!(received), happened).await {
                    Either::Left((command, _)) => Next::Command(command),
                    Either::Right((Either::Left((event, _)), _)) => Next::Event(event),
                    Either::Right((Either::Right((closed, _)), _)) => Next::Closed(closed),
                }
            };
            let rewatch = match next {
                Next::Command(Ok(command)) => {
                    waiting.push_back(command);
                    false
                }
                Next::Command(Err(_)) => {
                    open = false;
                    false
                }
                Next::Event(event) => self.happened(event).await,
                Next::Closed(closed) => {
                    // Those that wait for another game are held again.
                    waiting = mem::take(&mut held);
                    self.closed(closed).await
                }
            };
            if rewatch {
                events = self.watch().await;
            }
        }
    }

    /// Reports what happened to the current game; returns whether it changed.
    async fn happened(&mut self, event: Event) -> bool {
        match event {
            Event::Save(Ok(error)) => (self.report)(Input::SaveError(error)),
            Event::Save(Err(error)) => {
                warn!(%error, "cannot read whether the game's saves reach the storage");
            }
            Event::Discs(Ok(drive)) => self.report_discs(drive).await,
            Event::Discs(Err(error)) => warn!(%error, "cannot read which disc is in the drive"),
            Event::Speed(Ok(None)) => {}
            Event::Speed(Ok(Some(speed))) => self.record_speed(speed).await,
            Event::Speed(Err(error)) => {
                warn!(%error, "cannot read whether the console keeps up with the game");
            }
            Event::Unlocked(Ok(unlocked)) => {
                self.record_unlocks(unlocked).await;
            }
            Event::Progress(Ok(progress)) => {
                if let Some(game) = self.game() {
                    record_progress(&self.library, game, progress).await;
                }
            }
            Event::Unlocked(Err(error)) | Event::Progress(Err(error)) => {
                warn!(%error, "cannot read what the game unlocked");
            }
            Event::Ending(Ok(())) => (self.report)(Input::GameEnding),
            Event::Ending(Err(error)) => warn!(%error, "cannot tell whether the game is ending"),
            Event::Ended(Ok(exit)) => {
                self.ended(Input::GameExited(exit)).await;
                return true;
            }
            Event::Ended(Err(error)) => {
                error!(%error, "lost track of the game unit");
                self.close_lost();
            }
            Event::InstallerEnded(ended) => {
                info!(?ended, "the installer that the player answers ended");
                if matches!(ended, Err(bathynomos_games::Error::ManagerGone)) {
                    self.close_lost();
                } else {
                    self.ended(Input::InstallerEnded).await;
                    return true;
                }
            }
        }
        false
    }

    /// Ends what is open and whose end can no longer be watched, unless it closes already.
    fn close_lost(&mut self) {
        if let Some(open) = self.current.clone().filter(|_| !self.closing_current) {
            self.release_save();
            self.close_current(open.end_lost().map(|()| Closed::Lost).boxed());
        }
    }

    fn close_current(&mut self, closing: BoxFuture<'static, Closed>) {
        self.closing_current = true;
        self.closing.push(closing);
    }

    /// Reports how a game closed; returns whether the current one changed. One
    /// whose end was watched has been reported already.
    async fn closed(&mut self, closed: Closed) -> bool {
        let input = match closed {
            Closed::Stray => return false,
            Closed::Stopped(Ok(end)) => end.into(),
            Closed::Stopped(Err(error)) => {
                self.closing_current = false;
                if self.current.is_some() {
                    error!(%error, "cannot stop what is open");
                    (self.report)(Input::GameStopFailed);
                }
                return false;
            }
            Closed::Unsaved(error) => {
                self.closing_current = false;
                if self.current.is_some() {
                    warn!(?error, "the game stays open: its save cannot be written");
                    (self.report)(Input::GameFrozen);
                    (self.report)(Input::GameUnsaved(error));
                }
                return false;
            }
            Closed::Lost if matches!(self.current, Some(Open::Installer { .. })) => {
                Input::InstallerEnded
            }
            Closed::Lost => Input::GameLost,
        };
        self.closing_current = false;
        if self.current.is_none() {
            return false;
        }
        self.ended(input).await;
        true
    }

    /// What happens to the current game by itself; nothing without one.
    async fn watch(&self) -> Fuse<BoxStream<'static, Event>> {
        let game = match &self.current {
            Some(Open::Game(game)) => game.clone(),
            Some(Open::Installer { installer, .. }) => {
                let installer = installer.clone();
                let ended = async move { Event::InstallerEnded(installer.ended().await) };
                return ended.into_stream().boxed().fuse();
            }
            None => return stream::pending().boxed().fuse(),
        };
        let saves = game.save_errors().await.map(Event::Save);
        let discs = game.disc_drive().await.map(Event::Discs);
        let speed = game.speed().await.map(Event::Speed);
        let unlocked = game.unlocked().await.map(Event::Unlocked);
        let progress = game.progress().await.map(Event::Progress);
        let achievements = stream::select(unlocked, progress);
        let ending = game.clone();
        let ending = async move { Event::Ending(ending.ending().await) }.into_stream();
        let ended = async move { Event::Ended(game.ended().await) }.into_stream();
        let end = stream::select(ending, ended);
        let state = stream::select(stream::select(saves, discs), speed);
        stream::select(stream::select(state, achievements), end)
            .boxed()
            .fuse()
    }

    /// Runs one command; returns whether the current game changed. The
    /// `commands` that a start leaves for later join those `waiting`.
    async fn execute(
        &mut self,
        command: Command,
        commands: &async_channel::Receiver<Command>,
        waiting: &mut VecDeque<Command>,
    ) -> bool {
        match command {
            Command::Start {
                profile,
                game: title,
                program,
            } => {
                self.controller = program.controller;
                let input = match self
                    .start(profile, &title, &program, stop_asked(commands, waiting))
                    .await
                {
                    Ok(game) => {
                        let instance = game.unit().to_string();
                        self.session = Some(Session::new(profile, game.id(), true));
                        self.owed = Owed::Nothing;
                        self.current = Some(Open::Game(game));
                        Input::GameStarted { instance }
                    }
                    Err(StartError::Games(bathynomos_games::Error::StartFailed(exit))) => {
                        Input::GameStartFailed(Some(exit))
                    }
                    Err(StartError::Games(bathynomos_games::Error::Cancelled)) => {
                        Input::GameStartFailed(None)
                    }
                    Err(error) => {
                        error!(game = %title.id, %error, "cannot start the game");
                        Input::GameStartFailed(None)
                    }
                };
                (self.report)(input);
                self.current.is_some()
            }
            Command::OpenInstaller {
                id,
                run,
                candidate,
                place,
            } => {
                let stopped = stop_asked(commands, waiting);
                self.current = self
                    .open_installer(id, run, *candidate, place, stopped)
                    .await;
                (self.report)(match &self.current {
                    Some(Open::Installer { installer, .. }) => Input::GameStarted {
                        instance: installer.unit().to_string(),
                    },
                    _ => Input::GameStartFailed(None),
                });
                self.current.is_some()
            }
            Command::Shown => {
                if let Some(session) = &mut self.session {
                    session.shown = true;
                }
                false
            }
            Command::ConsoleBusy(busy) => {
                let Some(session) = &mut self.session else {
                    return false;
                };
                session.console_busy = busy;
                // Nothing is measured of a paused game, which learns it as it resumes.
                if session.is_paused() {
                    self.owed = self.owed.max(Owed::Change);
                    return false;
                }
                self.owed != Owed::Settings && self.configure().await
            }
            Command::ChangeDisc(place) => self.change_disc(place).await,
            Command::ReadSession => {
                self.report_session();
                false
            }
            Command::Pause => self.pause(game_wanted(commands, waiting)).await,
            Command::Resume => self.resume().await,
            Command::ReleaseInhibitor => {
                self.inhibitor = None;
                false
            }
            Command::TakeInhibitor => {
                self.take_inhibitor().await;
                false
            }
            Command::Profile(request) => {
                self.change_profiles(request).await;
                false
            }
            Command::SetFavourite {
                profile,
                game,
                favourite,
            } => {
                self.set_favourite(profile, game, favourite).await;
                false
            }
            Command::TellController(controller) => self.tell_controller(controller).await,
            Command::StoreSettings(settings) => self.store(settings).await,
            Command::ReadLayouts => {
                if let Some(layouts) = self.layouts().await {
                    (self.report)(Input::LayoutsRead(layouts));
                }
                false
            }
            Command::StoreLayout(game, layout) => {
                self.store_layout(game, layout).await;
                false
            }
            Command::RecordFirstBoot(step) => {
                self.record_first_boot(step).await;
                false
            }
            Command::Kill => {
                self.kill().await;
                false
            }
            Command::Close => {
                self.release_save();
                if let Some(open) = self.current.clone() {
                    self.close_current(async move { open.close().await }.boxed());
                }
                false
            }
            Command::Stop => {
                // The engine writes as it ends, even a game that is paused.
                self.release_save();
                if let Some(open) = self.current.clone() {
                    let stopped = async move { Closed::Stopped(open.stop().await) };
                    self.close_current(stopped.boxed());
                }
                false
            }
        }
    }

    async fn change_profiles(&self, request: profiles::Request) {
        let library = Arc::clone(&self.library);
        let report = blocking::unblock(move || {
            request.carry_out(&library).unwrap_or_else(|error| {
                error!(?request, %error, "cannot change the profiles");
                profiles::Report::Failed(request)
            })
        })
        .await;
        let is_removal = matches!(report, profiles::Report::Removed { .. });
        (self.report)(Input::Profile(report));
        if is_removal {
            let (library, caches) = (Arc::clone(&self.library), self.games.engines_cache());
            blocking::unblock(move || clear_caches(&library, &caches)).detach();
        }
    }

    async fn set_favourite(&self, profile: ProfileId, game: GameId, favourite: bool) {
        let library = Arc::clone(&self.library);
        match blocking::unblock(move || library.set_favourite(&profile, &game, favourite)).await {
            Ok(Some(play)) => (self.report)(Input::Marked {
                profile,
                game,
                play,
            }),
            Ok(None) => error!(%game, "no such game to mark"),
            Err(error) => error!(%error, "cannot record a favourite"),
        }
    }

    /// Answers with what the library then keeps, whether it took the change or not.
    async fn store_layout(&self, game: GameId, layout: GameLayout) {
        let library = Arc::clone(&self.library);
        let stored = blocking::unblock(move || layout.store(&library, &game)).await;
        match stored {
            Ok(true) => {}
            Ok(false) => error!(%game, "the library takes no more buttons of games"),
            Err(error) => error!(%game, %error, "cannot store the buttons of a game"),
        }
        (self.report)(Input::LayoutStored(self.layouts().await));
    }

    async fn layouts(&self) -> Option<BTreeMap<GameId, GameLayout>> {
        let library = Arc::clone(&self.library);
        blocking::unblock(move || GameLayout::all(&library))
            .await
            .inspect_err(|error| error!(%error, "cannot read the buttons of the games"))
            .ok()
    }

    /// Stores the settings and gives the open game its own; returns whether it
    /// ended instead. A game that did not take the last ones gets them only as
    /// it resumes, so that an engine that does not answer holds up nothing
    /// meanwhile.
    async fn store(&mut self, settings: Settings) -> bool {
        let stored = settings.clone();
        let file = self.paths.settings.clone();
        if let Err(error) = blocking::unblock(move || stored.store(&file)).await {
            error!(%error, "cannot store the settings");
        }
        let before = self.game_settings();
        let wanted = Wanted::by(&settings);
        let changes_engines = wanted != Wanted::by(&self.settings);
        self.settings = settings;
        if changes_engines {
            self.change_engines(wanted).await;
        }
        before != self.game_settings() && self.owed != Owed::Settings && self.configure().await
    }

    /// The open game keeps the engine that it started with.
    async fn change_engines(&self, wanted: Wanted) {
        let (engines, library) = (self.engines.clone(), Arc::clone(&self.library));
        let report = self.report.clone();
        blocking::unblock(move || engines.follow(wanted, &library, report)).await;
    }

    /// Gives the open game the buttons of the controller, once it resumes if it
    /// is paused; returns whether it ended instead.
    async fn tell_controller(&mut self, controller: ControllerHints) -> bool {
        if std::mem::replace(&mut self.controller, controller) == controller {
            return false;
        }
        if self.session.as_ref().is_some_and(Session::is_paused) {
            self.owed = self.owed.max(Owed::Change);
            return false;
        }
        self.configure().await
    }

    async fn record_first_boot(&self, completed: Step) {
        let file = self.paths.first_boot.clone();
        match blocking::unblock(move || first_boot::record(&file, completed)).await {
            Ok(()) => info!(?completed, "first boot step"),
            Err(error) => error!(%error, "cannot record the first boot"),
        }
    }

    /// What an open game takes.
    fn game_settings(&self) -> GameSettings {
        GameSettings {
            picture: self.settings.preferences.picture,
            vibration: self.settings.preferences.vibration,
            controller: self.controller,
            console_busy: self
                .session
                .as_ref()
                .is_some_and(|session| session.console_busy),
        }
    }

    /// Records whether the console keeps up with the open game, whose page says
    /// when it does not.
    async fn record_speed(&self, speed: Speed) {
        let Some(game) = self.game().map(Game::id) else {
            return;
        };
        let slow = speed == Speed::Slow;
        let library = Arc::clone(&self.library);
        match blocking::unblock(move || library.set_slow(&game, slow)).await {
            Ok(()) => {
                info!(%game, slow, "whether the console keeps up is recorded");
                (self.report)(Input::Slow { game, slow });
            }
            Err(error) => error!(%error, "cannot record whether the console keeps up"),
        }
    }

    /// Gives the open game the settings; returns whether it ended instead. A
    /// game that is closing is busy with that, and gets them if it stays.
    async fn configure(&mut self) -> bool {
        let Some(game) = self.game() else {
            return false;
        };
        if self.closing_current {
            self.owed = self.owed.max(Owed::Change);
            return false;
        }
        match game.configure(self.game_settings()).await {
            Ok(taken) => {
                self.owed = Owed::after(taken);
                self.report_refrozen();
                false
            }
            Err(error) => self.out_of_control(error).await,
        }
    }

    /// Asks the open game for another disc; returns whether it ended instead.
    async fn change_disc(&mut self, place: usize) -> bool {
        // The engine may write as it takes the disc, even of a game that is paused.
        self.release_save();
        let Some(game) = self.game() else {
            return false;
        };
        let disc = u32::try_from(place + 1).unwrap_or(u32::MAX);
        match game.change_disc(disc).await {
            Ok(taken) => {
                self.report_refrozen();
                if !taken {
                    (self.report)(Input::DiscNotTaken);
                }
                false
            }
            Err(error) => self.out_of_control(error).await,
        }
    }

    /// Reports that a paused game is frozen again, after a request thawed it.
    fn report_refrozen(&self) {
        if self.session.as_ref().is_some_and(Session::is_paused) {
            (self.report)(Input::GameFrozen);
        }
    }

    /// Reports the discs of the open game under the numbers they have in the
    /// library, unless it has no other to change to.
    async fn report_discs(&self, drive: DiscDrive) {
        let Some(game) = self.game().filter(|_| drive.discs > 1) else {
            return;
        };
        let library = Arc::clone(&self.library);
        let id = game.id();
        let numbers = blocking::unblock(move || {
            let Some(game) = library.game(&id)? else {
                return Ok(None);
            };
            Ok::<_, bathynomos_library::Error>(Some(game.reachable_files()?.disc_numbers()?))
        })
        .await;
        let places = 1..=drive.discs;
        let numbers = match numbers {
            Ok(Some(numbers)) if numbers.len() == places.clone().count() => numbers,
            Ok(_) => places.collect(),
            Err(error) => {
                error!(%error, "cannot read the numbers of the discs");
                places.collect()
            }
        };
        (self.report)(Input::Discs(Discs {
            numbers,
            current: usize::try_from(drive.disc.saturating_sub(1)).unwrap_or(usize::MAX),
            failed: drive.failed,
        }));
    }

    /// The current game could not be paused, resumed or changed; returns
    /// whether it is because it ended, which is then reported like any other
    /// end.
    async fn out_of_control(&mut self, error: bathynomos_games::Error) -> bool {
        if let bathynomos_games::Error::Ended(exit) = error {
            info!(?exit, "the game ended instead of answering");
            let input = match self.current {
                Some(Open::Installer { .. }) => Input::InstallerEnded,
                _ => Input::GameExited(exit),
            };
            self.ended(input).await;
            return true;
        }
        error!(%error, "cannot control the game");
        // The event may still wait behind the command that failed.
        if matches!(error, bathynomos_games::Error::Ending) {
            (self.report)(Input::GameEnding);
        }
        (self.report)(Input::GameEffectFailed);
        false
    }

    /// Has systemd kill the game's unit, whose end is then reported like any
    /// other.
    async fn kill(&self) {
        let killed = match &self.current {
            Some(Open::Game(game)) => game.kill().await,
            Some(Open::Installer { installer, .. }) => installer.close().await,
            None => return,
        };
        if let Err(error) = killed {
            error!(%error, "cannot kill what is open");
        }
    }

    async fn take_inhibitor(&mut self) {
        if self.inhibitor.is_some() {
            return;
        }
        match logind::inhibit(Inhibit::Delay).await {
            Ok(fd) => self.inhibitor = Some(fd),
            Err(error) => {
                error!(%error, "cannot delay sleep and shutdown: games are not saved before them")
            }
        }
    }

    /// Records what the current game unlocked, and reports what is new.
    async fn record_unlocks(&self, unlocked: Vec<Unlocked>) {
        let Some(game) = self.game() else {
            return;
        };
        let mut new = record_unlocks(&self.library, game, unlocked).await;
        if !new.is_empty() {
            let pictures = self.paths.achievements.clone();
            let new = blocking::unblock(move || {
                (new.iter_mut()).for_each(|it| achievements::check_picture(&pictures, it));
                new
            })
            .await;
            (self.report)(Input::AchievementsUnlocked(new));
        }
    }

    /// The current game ended. The profile's new history of it reaches the
    /// state before the end.
    async fn ended(&mut self, input: Input) {
        if let Some(unlocked) = self.game().map(Game::last_unlocked) {
            self.record_unlocks(unlocked).await;
        }
        self.current = None;
        self.record_play().await;
        if let Some(session) = self.session.take() {
            let is_whole = matches!(input, Input::GameExited(exit) if is_save_whole(exit));
            end_run(&self.library, session.profile, session.game, is_whole).await;
            keep_ended(&self.library, session.profile, session.game);
        }
        (self.report)(input);
    }

    /// The save of a paused game is whole, and stays so until it goes on.
    async fn hold_save(&self, profile: ProfileId, game: GameId) {
        let library = Arc::clone(&self.library);
        let held = blocking::unblock(move || library.hold_session(&profile, &game)).await;
        if let Err(error) = held {
            warn!(%game, %error, "the other devices do not get the save of a paused game");
        }
    }

    /// The current game may write its save again.
    fn release_save(&self) {
        let Some(session) = &self.session else {
            return;
        };
        let (profile, game) = (session.profile, session.game);
        self.library.resume_session(&profile, &game);
    }

    /// The current game stopped running: records what it was played since
    /// the last record and reports the profile's new history of it.
    async fn record_play(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        session.paused();
        let Some(length) = session.unrecorded() else {
            return;
        };
        let library = Arc::clone(&self.library);
        let (profile, game) = (session.profile, session.game);
        let recorded = blocking::unblock(move || {
            library.record_session(&profile, &game, SystemTime::now(), length)
        })
        .await;
        match recorded {
            Ok(play) => {
                session.recorded(length);
                if let Some(play) = play {
                    (self.report)(Input::Played { game, play });
                }
            }
            Err(error) => error!(%error, "cannot record the play time"),
        }
    }

    fn report_session(&self) {
        if let Some(session) = &self.session {
            (self.report)(session.length());
        }
    }

    /// Pauses the current game; returns whether it ended instead, as a game
    /// that cannot write its save does. That end is reported like any other. A
    /// save that takes long is not waited for once the game is `wanted`.
    async fn pause(&mut self, wanted: impl Future<Output = ()>) -> bool {
        if let Some(Open::Installer { installer, .. }) = &self.current {
            return match installer.pause().await {
                Ok(()) => false,
                Err(error) => self.out_of_control(error).await,
            };
        }
        let Some(game) = self.game() else {
            return false;
        };
        self.report_session();
        match game.pause(wanted).await {
            Ok(save) => {
                log_paused_save(game, save);
                (self.report)(Input::GameFrozen);
                if matches!(save, PausedSave::Written) {
                    self.hold_save(game.profile(), game.id()).await;
                }
                self.record_play().await;
                false
            }
            Err(error) => self.out_of_control(error).await,
        }
    }

    /// Resumes the current game, with the settings it has yet to take; returns
    /// whether it ended instead.
    async fn resume(&mut self) -> bool {
        if let Some(Open::Installer { installer, .. }) = &self.current {
            return match installer.resume().await {
                Ok(()) => false,
                Err(error) => self.out_of_control(error).await,
            };
        }
        let Some(game) = self.game() else {
            return false;
        };
        self.release_save();
        let owed = (self.owed != Owed::Nothing).then(|| self.game_settings());
        match game.resume(owed).await {
            Ok(taken) => {
                self.owed = Owed::after(taken);
                if let Some(session) = &mut self.session {
                    session.resumed();
                }
                false
            }
            Err(error) => self.out_of_control(error).await,
        }
    }

    fn game(&self) -> Option<&Game> {
        match &self.current {
            Some(Open::Game(game)) => Some(game),
            Some(Open::Installer { .. }) | None => None,
        }
    }

    /// Has the library install the game of the installer `candidate`, which the player
    /// answers; none when it did not open, or was `cancelled` before. What becomes of the
    /// transfer `id` is reported apart, once the library is done.
    async fn open_installer(
        &self,
        id: TransferId,
        run: TransferRun,
        candidate: Candidate,
        place: Place,
        cancelled: impl Future<Output = ()>,
    ) -> Option<Open> {
        let stopped = {
            let report = self.report.clone();
            move |stopped| report(Input::Transfer(id, run, TransferEvent::Stopped(stopped)))
        };
        let engine = self.engines.get().shipped_for(SystemId::Pc).cloned();
        let (None, Some(engine)) = (&self.current, engine) else {
            stopped(TransferStopped::Closed);
            return None;
        };
        self.tell_needs(None);
        let interrupt = Arc::new(Interrupt::new());
        let (opened, opening) = async_channel::bounded(1);
        let spawned = thread::Builder::new().name("installer".into()).spawn({
            let (library, report) = (Arc::clone(&self.library), self.report.clone());
            let (interrupt, stopped) = (Arc::clone(&interrupt), stopped.clone());
            let games = self.games.clone();
            move || {
                let opener = Opener {
                    games,
                    engine,
                    opened,
                };
                match library.install_answered(&candidate, place, &opener, &interrupt) {
                    Ok(game) => {
                        if let Some(game) = game {
                            report(Input::Import(Report::Imported(game)));
                        }
                        report(Input::Transfer(id, run, TransferEvent::Done));
                    }
                    Err(end) => stopped(installers::stopped(end)),
                }
            }
        });
        if let Err(error) = spawned {
            error!(%error, "cannot open an installer");
            stopped(TransferStopped::Closed);
            return None;
        }
        let installer = match future::select(pin!(opening.recv()), pin!(cancelled)).await {
            Either::Left((opened, _)) => opened.ok()?,
            Either::Right(((), opening)) => {
                interrupt.stop();
                if let Ok(installer) = opening.await
                    && let Err(error) = close(&installer).await
                {
                    error!(%error, "cannot close an installer that opened too late");
                }
                return None;
            }
        };
        Some(Open::Installer {
            installer,
            interrupt,
        })
    }

    async fn start(
        &self,
        profile: ProfileId,
        title: &bathynomos_library::Game,
        program: &ProgramSettings,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Game, StartError> {
        if self.current.is_some() {
            return Err(StartError::Busy);
        }
        let engines = self.engines.get();
        let engine = engines
            .for_system(title.system)
            .ok_or(StartError::NoEngine(title.system))?;
        let files = title.reachable_files()?;
        let library = Arc::clone(&self.library);
        let game = title.clone();
        let player_engine = engine.player().map(|_| engine.id().to_owned());
        let (save_dir, recipe, keeps_history) = blocking::unblock(move || {
            // Asked first: nothing is opened yet for a failure to leave behind.
            let keeps_history = library.records_activity(&profile)?;
            let save_dir = match player_engine {
                // Its saves are for no other engine, on no other device.
                Some(engine) => library.create_save_dir(&profile, &game.id, Some(&engine)),
                None => library
                    .begin_session(&profile, &game.id)
                    .map(|session| session.map(|session| session.save_dir)),
            };
            save_dir.map(|save_dir| (save_dir, library.recipe(&game), keeps_history))
        })
        .await?;
        let save_dir = save_dir.ok_or(StartError::NoProfile(profile))?;
        self.tell_needs(recipe.as_ref());
        let achievements = if engine.watches_achievements() {
            self.achievements_to_watch(profile, title.id).await
        } else {
            None
        };
        let buttons = engine.buttons(title.system).cloned();
        (self.report)(Input::OpenButtons(buttons));
        // Read at each start: it is written again when the compositor starts again.
        let machine = Machine::read().unwrap_or_else(|error| {
            warn!(%error, "nothing is known of the machine");
            Machine::default()
        });
        let started = self
            .games
            .start(
                Launch {
                    engine,
                    system: title.system,
                    game: title.id,
                    profile,
                    content: &files.content,
                    content_dir: files.content_dir.as_deref(),
                    installed: title.installed,
                    save_dir: &save_dir,
                    picture: self.settings.preferences.picture,
                    vibration: self.settings.preferences.vibration,
                    gpu: machine.gpu.as_deref(),
                    gpu_power: machine.gpu_power,
                    vulkan: machine.vulkan,
                    program,
                    achievements: achievements
                        .as_ref()
                        .map(|(list, session)| (list.as_str(), session)),
                    network: recipe.as_ref().is_some_and(|recipe| recipe.network),
                    app: recipe
                        .filter(|recipe| recipe.kind == Kind::App)
                        .map(|recipe| App {
                            drives: recipe.drives,
                            keeps_history,
                        }),
                },
                cancelled,
            )
            .await;
        if let Err(error) = &started {
            let is_whole = match error {
                bathynomos_games::Error::StartFailed(exit) => is_save_whole(*exit),
                _ => false,
            };
            end_run(&self.library, profile, title.id, is_whole).await;
        }
        Ok(started?)
    }

    /// The file of the achievements that a game has to watch, and whose they are. A game starts
    /// without them rather than not at all.
    async fn achievements_to_watch(
        &self,
        profile: ProfileId,
        game: GameId,
    ) -> Option<(String, watch::Session)> {
        let library = Arc::clone(&self.library);
        let found = blocking::unblock(move || library.achievements_to_watch(&profile, &game)).await;
        let (session, list) = found
            .inspect_err(|error| error!(%game, %error, "cannot read the achievements of a game"))
            .ok()??;
        let list = list
            .write()
            .inspect_err(|error| error!(%game, %error, "cannot write the achievements of a game"))
            .ok()?;
        Some((list, session))
    }

    /// Tells what the program that runs, that of `recipe` if it has one, needs of the shell.
    fn tell_needs(&self, recipe: Option<&Recipe>) {
        let needs = |need: fn(&Recipe) -> bool| recipe.is_some_and(need);
        (self.report)(Input::AsksForKeyboard(needs(|recipe| {
            recipe.keyboard_on_request
        })));
        (self.report)(Input::UsesNetwork(needs(|recipe| recipe.network)));
    }
}

/// The next item of `stream`; never, while it has none left.
async fn next_of<S: Stream + Unpin>(stream: &mut S) -> S::Item {
    match stream.next().await {
        Some(item) => item,
        None => future::pending().await,
    }
}

/// Whether `command` waits for the games being closed, of which the current one
/// is one or not. `held` are the commands that wait already.
fn waits_for_closing(command: &Command, closing_current: bool, held: &VecDeque<Command>) -> bool {
    let behind_start = held.iter().any(|command| {
        matches!(
            command,
            Command::Start { .. } | Command::OpenInstaller { .. }
        )
    });
    let behind_profile = held
        .iter()
        .any(|command| matches!(command, Command::Profile(_)));
    match command {
        // No game starts, and the system does not go on, while one still writes its save.
        Command::Start { .. }
        | Command::OpenInstaller { .. }
        | Command::ReleaseInhibitor
        | Command::TakeInhibitor => true,
        Command::Pause
        | Command::Resume
        | Command::Close
        | Command::Stop
        | Command::ChangeDisc(_) => closing_current || behind_start,
        // Its saves go with it, and a game may be writing one.
        Command::Profile(profiles::Request::Remove(_)) => true,
        // A start is for the profile that the library had when it was asked.
        Command::Profile(_) => behind_start || behind_profile,
        // A start brings what was known of the controller when it was asked.
        Command::TellController(_) => behind_start,
        Command::Kill
        | Command::Shown
        | Command::ConsoleBusy(_)
        | Command::ReadSession
        | Command::SetFavourite { .. }
        | Command::StoreSettings(_)
        | Command::ReadLayouts
        | Command::StoreLayout(..)
        | Command::RecordFirstBoot(_) => false,
    }
}

async fn stop_stray(game: Game, library: Arc<bathynomos_library::Library>) -> Closed {
    let stopped = game.stop().await;
    record_unlocks(&library, &game, game.last_unlocked()).await;
    match stopped {
        Ok(exit) => {
            info!(unit = %game.unit(), ?exit, "stopped");
            end_run(&library, game.profile(), game.id(), is_save_whole(exit)).await;
        }
        // It may still write.
        Err(error) => error!(unit = %game.unit(), %error, "cannot stop the game"),
    }
    Closed::Stray
}

/// Whether the engine wrote all that the game saved before it ended.
fn is_save_whole(exit: Exit) -> bool {
    matches!(exit, Exit::Normal | Exit::DisplayLost)
}

/// Records what `game` unlocked, for the account and the list it was started with, and returns
/// what its player had not unlocked yet.
async fn record_unlocks(
    library: &Arc<bathynomos_library::Library>,
    game: &Game,
    unlocked: Vec<Unlocked>,
) -> Vec<Achievement> {
    let Some(session) = game
        .achievements()
        .filter(|_| !unlocked.is_empty())
        .cloned()
    else {
        return Vec::new();
    };
    let library = Arc::clone(library);
    let (id, profile) = (game.id(), game.profile());
    let unlocked: Vec<_> = unlocked
        .into_iter()
        .map(|Unlocked { id, at }| (id, at))
        .collect();
    let recorded =
        blocking::unblock(move || library.record_unlocks(&profile, &session, &unlocked)).await;
    match recorded {
        Ok(new) => {
            if !new.is_empty() {
                info!(game = %id, count = new.len(), "achievements unlocked");
            }
            new
        }
        Err(error) => {
            error!(game = %id, %error, "cannot record what the game unlocked");
            Vec::new()
        }
    }
}

/// Records how far the player of `game` is in the achievements that count something.
async fn record_progress(
    library: &Arc<bathynomos_library::Library>,
    game: &Game,
    progress: Vec<AchievementProgress>,
) {
    let Some(session) = game
        .achievements()
        .filter(|_| !progress.is_empty())
        .cloned()
    else {
        return;
    };
    let library = Arc::clone(library);
    let (id, profile) = (game.id(), game.profile());
    let progress: Vec<_> = progress
        .into_iter()
        .map(|AchievementProgress { id, value, target }| (id, value, target))
        .collect();
    let recorded = blocking::unblock(move || {
        library.record_achievement_progress(&profile, &session, &progress)
    })
    .await;
    if let Err(error) = recorded {
        error!(game = %id, %error, "cannot record how far the player is");
    }
}

/// The game no longer writes its save, which goes to the other devices if it `is_whole`.
/// Nothing happens for an engine of the player, whose saves stay here.
async fn end_run(
    library: &Arc<bathynomos_library::Library>,
    profile: ProfileId,
    game: GameId,
    is_whole: bool,
) {
    let library = Arc::clone(library);
    let ended = blocking::unblock(move || library.end_session(&profile, &game, is_whole)).await;
    if let Err(error) = ended {
        error!(%game, %error, "the save of a game stays as it left it");
    }
}

/// Copies the save of a game that ended to its earlier ones, which nothing waits for.
fn keep_ended(library: &Arc<bathynomos_library::Library>, profile: ProfileId, game: GameId) {
    let library = Arc::clone(library);
    let keeping = move || {
        if let Err(error) = library.keep_ended(&profile, &game) {
            warn!(%game, %error, "the next start of a game copies its save");
        }
    };
    blocking::unblock(keeping).detach();
}

/// Ends an installer, whatever it installed.
async fn close(installer: &OpenInstaller) -> bathynomos_games::Result<()> {
    installer.close().await?;
    match installer.ended().await {
        Err(bathynomos_games::Error::ManagerGone) => Err(bathynomos_games::Error::ManagerGone),
        Ok(()) | Err(_) => Ok(()),
    }
}

/// Resolves when a stop comes, or at once if one is `waiting` already; the other
/// commands until then are left in `waiting`. Never once the shell closes: a game
/// that starts then goes on, for the next shell to adopt.
async fn stop_asked(commands: &async_channel::Receiver<Command>, waiting: &mut VecDeque<Command>) {
    let asked = waiting
        .iter()
        .position(|command| matches!(command, Command::Close | Command::Stop));
    if let Some(place) = asked {
        waiting.remove(place);
        return;
    }
    while let Ok(command) = commands.recv().await {
        match command {
            Command::Close | Command::Stop => return,
            command => waiting.push_back(command),
        }
    }
    future::pending().await
}

/// Resolves when a command that ends the pause of the game waits: a save that is
/// still being written then goes on. All commands are left in `waiting`. Never once
/// the shell closes, which then waits for the save: the next one would freeze the
/// game before its end.
async fn game_wanted(commands: &async_channel::Receiver<Command>, waiting: &mut VecDeque<Command>) {
    let ends_pause = |command: &Command| {
        matches!(
            command,
            Command::Resume | Command::Close | Command::Stop | Command::Kill
        )
    };
    while !waiting.iter().any(ends_pause) {
        match commands.recv().await {
            Ok(command) => waiting.push_back(command),
            Err(_) => future::pending().await,
        }
    }
}

/// Logs a pause that did not make the game's save durable; the game keeps
/// it in memory and writes it at its next save.
fn log_paused_save(game: &Game, save: PausedSave) {
    match save {
        PausedSave::Written | PausedSave::AlreadyPaused => {}
        PausedSave::Unwritten(error) => {
            warn!(unit = %game.unit(), ?error, "paused without writing the save");
        }
        PausedSave::Unanswered => {
            warn!(unit = %game.unit(), "paused without the engine reporting its save");
        }
    }
}

#[cfg(test)]
mod tests {
    use bathynomos_games::InvalidGameId;

    use super::*;

    #[test]
    fn a_start_is_cancelled_by_a_stop_and_leaves_the_other_commands_in_order() {
        let (sender, commands) = async_channel::unbounded();
        let added = profiles::Request::Add {
            avatar: "cubes/fox",
        };
        let removed = profiles::Request::Remove(ProfileId::generate());
        for command in [
            Command::TakeInhibitor,
            Command::Profile(added.clone()),
            Command::Shown,
            Command::Profile(removed.clone()),
            Command::Stop,
            Command::ReleaseInhibitor,
        ] {
            assert!(sender.try_send(command).is_ok());
        }
        let mut waiting = VecDeque::new();
        async_io::block_on(stop_asked(&commands, &mut waiting));
        assert!(matches!(
            waiting.make_contiguous(),
            [
                Command::TakeInhibitor,
                Command::Profile(first),
                Command::Shown,
                Command::Profile(second),
            ] if (&*first, &*second) == (&added, &removed)
        ));
        assert!(matches!(commands.try_recv(), Ok(Command::ReleaseInhibitor)));

        drop(sender);
        let asked = stop_asked(&commands, &mut waiting).now_or_never();
        assert_eq!(asked, None, "a shell that closes cancels nothing");
    }

    #[test]
    fn a_stop_that_waited_with_its_start_cancels_it() {
        let (sender, commands) = async_channel::unbounded::<Command>();
        for stop in [Command::Stop, Command::Close] {
            let mut waiting = VecDeque::from([Command::Shown, stop, Command::Pause]);
            async_io::block_on(stop_asked(&commands, &mut waiting));
            assert!(matches!(
                waiting.make_contiguous(),
                [Command::Shown, Command::Pause]
            ));
        }
        drop(sender);
    }

    #[test]
    fn a_pause_is_cut_short_only_by_what_ends_it() {
        let (sender, commands) = async_channel::unbounded();
        let mut waiting = VecDeque::from([Command::ReadSession]);
        assert!(sender.try_send(Command::ReleaseInhibitor).is_ok());
        let wanted = game_wanted(&commands, &mut waiting).now_or_never();
        assert_eq!(wanted, None);

        assert!(sender.try_send(Command::Resume).is_ok());
        async_io::block_on(game_wanted(&commands, &mut waiting));
        assert!(matches!(
            waiting.make_contiguous(),
            [
                Command::ReadSession,
                Command::ReleaseInhibitor,
                Command::Resume
            ]
        ));
        let wanted = game_wanted(&commands, &mut waiting).now_or_never();
        assert_eq!(wanted, Some(()), "it waits already");
    }

    #[test]
    fn a_stream_that_is_over_is_waited_for_and_may_go_on() {
        let mut events = stream::iter([1]).fuse();
        assert_eq!(next_of(&mut events).now_or_never(), Some(1));
        let mut closing = FuturesUnordered::new();
        for _ in ["at first", "later"] {
            assert_eq!(next_of(&mut events).now_or_never(), None);
            assert_eq!(next_of(&mut closing).now_or_never(), None);
        }
        closing.push(future::ready(2));
        assert_eq!(next_of(&mut closing).now_or_never(), Some(2));
    }

    #[test]
    fn a_closing_game_holds_up_only_what_concerns_it() {
        let mut held = VecDeque::new();
        let added = Command::Profile(profiles::Request::Add {
            avatar: "cubes/fox",
        });
        let removed = Command::Profile(profiles::Request::Remove(ProfileId::generate()));
        for command in [
            &Command::Kill,
            &Command::StoreSettings(Settings::default()),
            &added,
        ] {
            assert!(!waits_for_closing(command, true, &held), "{command:?}");
        }
        for command in [
            &Command::ReleaseInhibitor,
            &Command::TakeInhibitor,
            &removed,
        ] {
            assert!(waits_for_closing(command, false, &held), "{command:?}");
        }
        for command in [&Command::Pause, &Command::Close, &Command::Stop] {
            assert!(waits_for_closing(command, true, &held), "{command:?}");
            assert!(!waits_for_closing(command, false, &held), "{command:?}");
        }
        held.push_back(removed);
        assert!(waits_for_closing(&added, false, &held), "out of its turn");
    }

    #[test]
    fn play_time_is_recorded_once_and_keeps_its_fractions() -> Result<(), InvalidGameId> {
        let mut session = Session::new(ProfileId::generate(), format!("{:064x}", 1).parse()?, true);
        session.length = Duration::from_millis(1700);
        session.played = session.length;
        session.paused();
        assert_eq!(session.unrecorded(), None, "it never came to the front");

        session.shown = true;
        let first = Duration::from_secs(1);
        assert_eq!(session.unrecorded(), Some(first));
        assert_eq!(session.unrecorded(), Some(first), "until it is recorded");
        session.recorded(first);
        assert_eq!(session.unrecorded(), None, "it has not run since");
        assert!(session.length >= Duration::from_millis(1700));
        assert_eq!(session.length - session.played, first);

        session.resumed();
        session.played += Duration::from_millis(400);
        session.paused();
        assert_eq!(session.unrecorded(), Some(first));
        Ok(())
    }
}
