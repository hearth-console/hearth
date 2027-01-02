//! The engine's main thread: the programs of a game, from the preparation of
//! their environment to their end, and its control.

use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use bathynomos_engine::control::{Command, Request};
use bathynomos_engine::unit::{
    cache_directory, extend_timeout, notify_stopping, runtime_directory,
};
use bathynomos_engine::{ControllerHints, PictureSettings, SaveError};
use bathynomos_program::child::spawn;
use bathynomos_program::layers::{Directory, Saves, Scratch};
use bathynomos_program::{Exit, Failure, Session, StatusContext as _, namespace, network};
use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use rustix::process::{Pid, WaitOptions, waitpid};

use crate::companion::Companion;
use crate::compositor::{Compositor, Size};
use crate::crash::Reports;
use crate::display::{Console, Display, STRETCH};
use crate::environment::{Environment, Preparation};
use crate::gpu::Usage;
use crate::layers::Layers;
use crate::proton::{Proton, Server, ServerWatch};
use crate::registry::{Changes, settle_player};
use crate::title::Title;
use crate::{Run, Vulkan};

/// Time Proton may take to prepare the environment, beyond the unit's
/// `TimeoutStartSec=`. It takes seconds; a slow storage has room.
const PREPARATION_TIMEOUT: Duration = Duration::from_secs(300);

/// What the engine waits for.
#[derive(Debug)]
enum Stage {
    /// The companion is not ready for the game yet.
    Accompanying,
    /// Proton prepares the environment.
    Preparing(Preparation),
    /// The registry of the new environment is being written.
    Settling(Preparation),
    /// Proton's script runs the game's first program.
    Playing(ServerWatch),
    /// That program has ended; others may be left.
    Emptying,
    /// The programs were told to end.
    Stopping,
    /// The companion was, once no Windows program was left.
    Leaving,
}

/// Where the game's files are, and what they are run with.
struct Game {
    title: Title,
    proton: Proton,
    environment: Environment,
    cache: PathBuf,
    /// The same directory, still in reach once the layers hide it.
    open_cache: Directory,
    saves: Saves,
    scratch: Scratch,
}

struct App {
    game: Game,
    compositor: Compositor,
    /// The size of display offered to the game. None without a display.
    display: Option<Display>,
    /// Mounted once the environment is there.
    layers: Option<Layers>,
    stage: Stage,
    /// The process that this stage ends with, if it is one of Proton's.
    child: Option<Child>,
    companion: Option<Companion>,
    /// How the engine ends, once it does.
    exit: Option<Result<Exit, Failure>>,
    session: Session,
    reports: Reports,
    /// Nothing is left to wait for.
    is_over: bool,
    handle: LoopHandle<'static, App>,
}

pub fn run(run: &Run) -> Result<Exit, Failure> {
    let mut event_loop: EventLoop<'static, App> = EventLoop::try_new().status(Exit::FAILURE)?;
    // Blocks the signals before any other thread starts, so that every thread
    // inherits the mask. As PID 1 of the unit, SIGTERM has no default action.
    let signals =
        Signals::new(&[Signal::SIGTERM, Signal::SIGINT, Signal::SIGCHLD]).status(Exit::FAILURE)?;

    let title = Title::open(run).status(Exit::CONTENT)?;
    // Kept until the engine ends.
    let _network = title.has_network().then(network::join).flatten();
    // While the process has a single thread.
    namespace::enter().status(Exit::FAILURE)?;
    tracing::info!(content = %run.content.display(), "starting");
    let mut compositor = Compositor::connect().status(Exit::WaylandLost.status())?;
    let readable = compositor.readable().status(Exit::FAILURE)?;
    let reports = Reports::listen().status(Exit::FAILURE)?;
    let reported = reports.socket().status(Exit::FAILURE)?;
    let game = Game::new(run, title)?;
    let display = compositor
        .display()
        .map(|display| game.choose_display(run, display))
        .transpose()
        .status(Exit::FAILURE)?;
    if let Some(height) = display.as_ref().and_then(Display::offered) {
        compositor
            .offer(height)
            .status(Exit::WaylandLost.status())?;
    }
    let (requests, receiver) = calloop::channel::channel();
    let handle = event_loop.handle();
    let mut app = App {
        game,
        compositor,
        display,
        layers: None,
        // That of an engine with nothing to wait for, until it begins.
        stage: Stage::Emptying,
        child: None,
        companion: None,
        exit: None,
        session: Session::new(
            requests,
            PictureSettings::default(),
            run.settings.vibration,
            ControllerHints::default(),
        ),
        reports,
        is_over: false,
        handle: handle.clone(),
    };

    handle
        .insert_source(signals, |event, (), app| match event.signal() {
            Signal::SIGCHLD => app.reap(),
            signal => {
                tracing::info!(?signal, "stopping");
                app.stop(Exit::Ended);
            }
        })
        .map_err(|e| e.error)
        .status(Exit::FAILURE)?;
    handle
        .insert_source(receiver, |event, (), app| {
            if let calloop::channel::Event::Msg(request) = event {
                app.control(request);
            }
        })
        .map_err(|e| e.error)
        .status(Exit::FAILURE)?;
    handle
        .insert_source(
            Generic::new(readable, Interest::READ, Mode::Level),
            |_, _, app| Ok(app.compositor_readable()),
        )
        .map_err(|e| e.error)
        .status(Exit::FAILURE)?;
    handle
        .insert_source(
            Generic::new(reported, Interest::READ, Mode::Level),
            |_, _, app| {
                app.reports.collect(app.session.play_time());
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.error)
        .status(Exit::FAILURE)?;
    handle
        .insert_source(
            Timer::from_duration(Session::SYNC_INTERVAL),
            |_, (), app| {
                app.session.sync(&app.game.saves);
                TimeoutAction::ToDuration(Session::SYNC_INTERVAL)
            },
        )
        .map_err(|e| e.error)
        .status(Exit::FAILURE)?;
    handle
        .insert_source(Timer::from_duration(STRETCH), |_, (), app| {
            app.measure();
            TimeoutAction::ToDuration(STRETCH)
        })
        .map_err(|e| e.error)
        .status(Exit::FAILURE)?;
    if let Err(failure) = app.begin() {
        app.end(Err(failure));
    }
    // A child that ended before the loop watched for it.
    app.reap();

    while !app.is_over {
        event_loop
            .dispatch(None, &mut app)
            .context("the event loop failed")
            .status(Exit::FAILURE)?;
    }
    notify_stopping();
    app.finish()
}

impl Game {
    fn new(run: &Run, title: Title) -> Result<Game, Failure> {
        let saves = Saves::open(&run.save_dir, title.player_layers()).map_err(|error| Failure {
            status: Exit::of_unopened_save(&error).status(),
            error,
        })?;
        let cache = cache_directory()
            .context("CACHE_DIRECTORY is not set")
            .status(Exit::FAILURE)?;
        let open_cache = Directory::open(&cache).status(Exit::FAILURE)?;
        let unit = runtime_directory().status(Exit::FAILURE)?;
        let name = unit
            .file_name()
            .and_then(|name| name.to_str())
            .context("RUNTIME_DIRECTORY has no name")
            .status(Exit::FAILURE)?;
        let scratch = Scratch::create(&cache, name).status(Exit::FAILURE)?;
        let proton = match run.vulkan {
            Vulkan::False => Proton::new(&run.proton).without_vulkan(),
            Vulkan::True | Vulkan::Unknown => Proton::new(&run.proton),
        };
        let environment = Environment::of(&proton, &cache).status(Exit::FAILURE)?;
        Ok(Game {
            title,
            proton,
            environment,
            cache,
            open_cache,
            saves,
            scratch,
        })
    }

    /// Chooses the size of display that the game is offered on `display`.
    fn choose_display(&self, run: &Run, display: Size) -> anyhow::Result<Display> {
        let console = Console {
            display,
            gpu: run.gpu.clone(),
            gpu_power: run.gpu_power,
            pixel_power: run.pixel_power,
            proton: self.proton.version()?,
            cache: &self.open_cache.path(),
        };
        Ok(Display::choose(&console, &self.title.path))
    }

    /// Has Proton prepare the environment.
    fn prepare(&self) -> anyhow::Result<(Stage, Child)> {
        extend_timeout(PREPARATION_TIMEOUT);
        let preparation = Preparation::new(self.scratch.path(), &std::env::current_exe()?)?;
        let child = spawn(&mut preparation.prepare(&self.proton))?;
        tracing::info!("preparing the environment");
        Ok((Stage::Preparing(preparation), child))
    }

    /// Mounts what the game sees.
    fn mount(&self) -> Result<Layers, Failure> {
        if self.title.is_from_installer() {
            let changes = Changes::of_game(&self.title.directory).status(Exit::FAILURE)?;
            settle_player(&self.saves, &changes).map_err(|error| Failure {
                status: Exit::of_unopened_save(&error).status(),
                error,
            })?;
        }
        let mount = || {
            let mut layers = Layers::mount(
                &self.environment,
                self.title.content(),
                &self.saves,
                &self.scratch,
                &self.cache,
            )?;
            if self.title.has_network() {
                layers.hide_network()?;
            }
            anyhow::Ok(layers)
        };
        mount().map_err(|error| Failure {
            status: match SaveError::of(&error) {
                SaveError::NoSpace => Exit::SaveFailed.status(),
                SaveError::Failed => Exit::FAILURE,
            },
            error,
        })
    }
}

impl App {
    /// Starts the game, or first what it needs.
    fn begin(&mut self) -> Result<(), Failure> {
        if self.game.environment.is_prepared() {
            return self.open();
        }
        let (stage, child) = self.game.prepare().status(Exit::FAILURE)?;
        self.stage = stage;
        self.child = Some(child);
        Ok(())
    }

    /// Mounts what the game sees, and starts it once its companion is ready.
    fn open(&mut self) -> Result<(), Failure> {
        self.layers = Some(self.game.mount()?);
        let Some(command) = self.game.title.companion() else {
            return self.play();
        };
        extend_timeout(Companion::START_TIMEOUT);
        let (companion, ready) = Companion::start(&command)?;
        self.companion = Some(companion);
        self.stage = Stage::Accompanying;
        self.handle
            .insert_source(ready, |event, (), app| {
                if let calloop::channel::Event::Msg(()) = event {
                    app.accompanied();
                }
            })
            .map_err(|e| e.error)
            .status(Exit::FAILURE)?;
        Ok(())
    }

    /// The companion is ready for the game.
    fn accompanied(&mut self) {
        if self.exit.is_none()
            && matches!(self.stage, Stage::Accompanying)
            && let Err(failure) = self.play()
        {
            self.end(Err(failure));
        }
    }

    /// Starts the game's program.
    fn play(&mut self) -> Result<(), Failure> {
        let watch = ServerWatch::new(self.data()).status(Exit::FAILURE)?;
        let mut program = (self.game.title)
            .start(&self.game.proton, self.data())
            .status(Exit::CONTENT)?;
        self.child = Some(spawn(&mut program).status(Exit::FAILURE)?);
        self.stage = Stage::Playing(watch);
        self.started().status(Exit::FAILURE)
    }

    /// The game's program was started.
    fn started(&mut self) -> anyhow::Result<()> {
        self.session.listen()?;
        if let Some(display) = &mut self.display {
            display.started();
        }
        self.session.started();
        Ok(())
    }

    /// Collects every process that has ended: as PID 1 of the unit, the engine
    /// is given those whose parent is gone.
    fn reap(&mut self) {
        while let Ok(Some((pid, status))) = waitpid(None, WaitOptions::NOHANG) {
            let status = std::os::unix::process::ExitStatusExt::from_raw(status.as_raw());
            let is_child = |child: &mut Child| Pid::from_child(child) == pid;
            if self.child.take_if(is_child).is_some() {
                self.child_ended(status);
            } else if self.companion.take_if(|it| it.is(pid)).is_some() {
                self.companion_ended(status);
            }
        }
    }

    fn child_ended(&mut self, status: ExitStatus) {
        if self.exit.is_some() && !matches!(self.stage, Stage::Stopping) {
            return;
        }
        if let Err(failure) = self.advance(status) {
            self.end(Err(failure));
        }
    }

    /// Goes to the next stage, the child of this one having ended.
    fn advance(&mut self, status: ExitStatus) -> Result<(), Failure> {
        match std::mem::replace(&mut self.stage, Stage::Emptying) {
            Stage::Preparing(preparation) => {
                succeeded(status, "Proton could not prepare the environment")?;
                let settling =
                    spawn(&mut preparation.settle(&self.game.proton)).status(Exit::FAILURE)?;
                self.child = Some(settling);
                self.stage = Stage::Settling(preparation);
            }
            Stage::Settling(preparation) => {
                succeeded(status, "the environment's registry may not be written")?;
                self.game
                    .environment
                    .install(preparation)
                    .status(Exit::FAILURE)?;
                tracing::info!("environment prepared");
                self.open()?;
            }
            Stage::Playing(mut watch) => {
                if !status.success() && !watch.saw_server().status(Exit::FAILURE)? {
                    succeeded(status, "Proton could not start the game")?;
                }
                tracing::info!(%status, "the game's first program ended");
                let emptying = spawn(&mut self.game.proton.server(self.data(), Server::Wait))
                    .status(Exit::FAILURE)?;
                self.child = Some(emptying);
            }
            Stage::Emptying => {
                succeeded(status, "cannot tell whether Windows programs are left")?;
                let play_time = self.session.play_time();
                self.reports.collect(play_time);
                let crashed = self.reports.ended_the_game(play_time);
                self.end(Ok(if crashed { Exit::Crashed } else { Exit::Ended }));
            }
            Stage::Stopping => self.leave(),
            // Neither has a child of its own.
            Stage::Accompanying | Stage::Leaving => {}
        }
        Ok(())
    }

    /// Ends the Windows programs, then the engine with `exit`.
    fn stop(&mut self, exit: Exit) {
        if self.exit.is_some() {
            return;
        }
        self.exit = Some(Ok(exit));
        // Nothing of a player is in an environment being prepared, and no Windows
        // program runs before the companion is ready.
        if self.layers.is_none() || matches!(self.stage, Stage::Accompanying) {
            self.leave();
            return;
        }
        let stopping =
            spawn(&mut self.game.proton.server(self.data(), Server::Kill)).and_then(|child| {
                self.child = Some(child);
                self.stage = Stage::Stopping;
                self.handle
                    .insert_source(Timer::from_duration(Session::STOP_TIMEOUT), |_, (), app| {
                        if matches!(app.stage, Stage::Stopping) {
                            tracing::warn!("the Windows programs did not end in time");
                            app.leave();
                        }
                        TimeoutAction::Drop
                    })
                    .map_err(|e| e.error)
                    .context("cannot set a time limit")
            });
        if let Err(error) = stopping {
            tracing::error!("cannot end the Windows programs: {error:#}");
            self.leave();
        }
    }

    fn end(&mut self, exit: Result<Exit, Failure>) {
        self.exit = Some(exit);
        self.leave();
    }

    /// Ends the companion, now that the game needs it no more, then the engine.
    fn leave(&mut self) {
        let Some(companion) = &self.companion else {
            self.is_over = true;
            return;
        };
        self.stage = Stage::Leaving;
        // It may have much of the player's to write.
        notify_stopping();
        let stopping = companion.stop().and_then(|()| {
            self.handle
                .insert_source(
                    Timer::from_duration(Companion::STOP_TIMEOUT),
                    |_, (), app| {
                        tracing::warn!("the companion did not end in time");
                        app.is_over = true;
                        TimeoutAction::Drop
                    },
                )
                .map_err(|e| e.error)
                .context("cannot set a time limit")
        });
        if let Err(error) = stopping {
            tracing::error!("{error:#}");
            self.is_over = true;
        }
    }

    /// A game cannot go on without its companion, which outlives it.
    fn companion_ended(&mut self, status: ExitStatus) {
        match self.stage {
            Stage::Leaving => self.is_over = true,
            Stage::Accompanying => self.end(
                Err(anyhow::anyhow!("the companion is not ready: {status}")).status(Exit::FAILURE),
            ),
            _ if self.exit.is_none() => {
                tracing::error!(%status, "the companion ended before the game");
                self.stop(Exit::Crashed);
            }
            _ => {}
        }
    }

    fn data(&self) -> &Path {
        self.layers
            .as_ref()
            .map_or(self.game.environment.path(), Layers::data)
    }

    fn compositor_readable(&mut self) -> PostAction {
        match self.compositor.read() {
            Ok(frames) => {
                if let Some(frames) = frames {
                    self.measured(frames);
                }
                PostAction::Continue
            }
            Err(error) => {
                tracing::warn!("the compositor is gone: {error:#}");
                self.stop(Exit::WaylandLost);
                PostAction::Remove
            }
        }
    }

    /// Asks the compositor how many pictures of the game it has shown.
    fn measure(&self) {
        if self.session.is_running()
            && let Err(error) = self.compositor.count_frames()
        {
            tracing::warn!("cannot ask the compositor for the game's pictures: {error:#}");
        }
    }

    fn measured(&mut self, frames: u32) {
        if !self.session.is_running() {
            return;
        }
        let (Some(display), Some(real)) = (&mut self.display, self.compositor.display()) else {
            return;
        };
        let usage = Usage::read(Path::new("/proc"));
        if let Some(speed) = display.measured(real, frames, usage, Instant::now()) {
            self.session.set_speed(speed);
        }
    }

    /// Obeys a control request. Once the engine is exiting, none is answered:
    /// a pause must not report success while the game ends.
    fn control(&mut self, request: Request) {
        if self.exit.is_some() {
            return;
        }
        if let Some(display) = &mut self.display {
            match request.command() {
                Command::Pause => display.paused(),
                Command::Resume => display.resumed(Instant::now()),
                Command::ConsoleBusy(busy) => display.set_console_busy(busy),
                _ => {}
            }
        }
        self.session.answer(request, &self.game.saves);
    }

    /// Leaves the player's files on the storage and nothing in the cache.
    fn finish(mut self) -> Result<Exit, Failure> {
        self.session.sync(&self.game.saves);
        if let Some(layers) = self.layers.take()
            && let Err(error) = layers
                .unmount()
                .and_then(|()| self.game.saves.remove_work())
        {
            tracing::warn!("{error:#}");
        }
        if let Err(error) = self.game.scratch.remove() {
            tracing::warn!("{error:#}");
        }
        // Only what the picture may have caused counts against its size.
        if !matches!(self.exit, Some(Ok(Exit::Crashed | Exit::WaylandLost)))
            && let Some(display) = self.display
        {
            display.end();
        }
        let exit = self.exit.unwrap_or(Ok(Exit::Ended))?;
        Ok(self.session.end(exit))
    }
}

fn succeeded(status: ExitStatus, failure: &'static str) -> Result<(), Failure> {
    if status.success() {
        return Ok(());
    }
    Err(anyhow::anyhow!("{failure}: {status}")).status(Exit::FAILURE)
}
