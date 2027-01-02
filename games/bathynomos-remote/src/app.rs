//! The main loop: the window, the sound, the gamepads and `org.bathynomos.Game1`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use bathynomos_decoder::Gpu;
use bathynomos_engine::control::{Command as Order, Control, LinkState, Request, State, Status};
use bathynomos_engine::unit::{
    cache_directory, control_socket_path, notify_alive, notify_ready, notify_stopping,
    notify_watchdog,
};
use bathynomos_engine::{ControllerHints, DiscStatus, PictureSettings, network};
use bathynomos_engine_io::audio::{self, Audio};
use bathynomos_engine_io::input::{Gamepads, Layout, Motor};
use bathynomos_engine_io::wayland::{Client, Event as WaylandEvent, Toplevels, Wayland};
use bathynomos_engine_io::window::WindowError;
use calloop::channel::{self, Channel, Sender};
use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction, RegistrationToken};

use crate::Cli;
use crate::bit_rate::{BitRate, Pictures};
use crate::connection::{Connection, Step};
use crate::content::Content;
use crate::controllers::Controllers;
use crate::exit::{Exit, ExitContext as _, Failure};
use crate::gamestream::GameStream;
use crate::link::{Answer, Command, Links};
use crate::plan::{self, Plan};
use crate::reception::{Decoding, News, Reception, lock};
use crate::screen::Screen;
use crate::source::{CONTROLLERS, Interruption, Opening};

/// How long the service manager waits for a sign of life before it kills the engine, once it
/// is ready.
const WATCHDOG: Duration = Duration::from_secs(10);
/// Time between two signs of life.
const TICK: Duration = Duration::from_secs(1);
/// Sound held between the network and the device. Chosen, not measured: packets of 5 ms that
/// a home network brings late now and then.
const SOUND_LATENCY: Duration = Duration::from_millis(50);
/// Time that the computer has to close the game: Sunshine gives the game five seconds to end by
/// itself. The shell waits two seconds more.
const QUIT_PATIENCE: Duration = Duration::from_secs(8);
/// Time that a link has to end with the engine.
const END_PATIENCE: Duration = Duration::from_secs(3);
/// Engine id when the process does not run in a game unit.
const DEFAULT_ENGINE: &str = "remote";

/// What the other threads tell the main loop.
enum Event {
    Answer(Answer),
    News { link: u32, news: News },
}

impl From<Answer> for Event {
    fn from(answer: Answer) -> Self {
        Self::Answer(answer)
    }
}

impl From<(u32, News)> for Event {
    fn from((link, news): (u32, News)) -> Self {
        Self::News { link, news }
    }
}

/// The link that the engine follows. What is told of those before is ignored.
struct Current {
    number: u32,
    reception: Arc<Reception<Event>>,
    is_open: bool,
}

/// What decodes.
struct Decoders {
    libraries: PathBuf,
    library: Arc<bathynomos_decoder::Library>,
    /// Until it fails once.
    gpu: Option<Arc<Gpu>>,
}

struct App {
    screen: Screen,
    /// The thread that brings the sound plays it.
    audio: Arc<Mutex<Audio>>,
    gamepads: Gamepads,
    wayland: Wayland<App>,
    handle: LoopHandle<'static, App>,
    signal: LoopSignal,

    decoders: Decoders,
    links: Links,
    events: Sender<Event>,
    connection: Connection,
    /// The timer of [`Connection::wake`].
    wake: Option<(Instant, RegistrationToken)>,
    current: Option<Current>,
    /// Counts the links.
    last_link: u32,
    bit_rate: BitRate,
    controllers: Controllers,

    state: State,
    /// Time played before the last return.
    played: Duration,
    /// Set with the first picture: the engine is ready from then on.
    running_since: Option<Instant>,
    is_ready: bool,
    /// The compositor has not yet asked for the next picture.
    callback_pending: bool,
    settings: PictureSettings,
    hints: ControllerHints,
    console_busy: bool,
    /// Each is answered when the link that it left has ended.
    pausing: VecDeque<Request>,
    /// Answered when the computer has closed the game, or did not in time.
    quitting: Vec<Request>,
    /// The timer of [`QUIT_PATIENCE`].
    quit_timer: Option<RegistrationToken>,
    exit: Option<Exit>,
}

pub fn run(cli: &Cli) -> Result<Exit, Failure> {
    let mut event_loop: EventLoop<'static, App> = EventLoop::try_new().or_exit(Exit::Failure)?;
    // Before any other thread starts, so that every one inherits the mask. As PID 1 of the
    // unit, SIGTERM has no default action.
    let signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT]).or_exit(Exit::Failure)?;
    let content = Content::read(&cli.content).or_exit(Exit::Content)?;
    let engine = std::env::var("BATHYNOMOS_ENGINE").unwrap_or_else(|_| DEFAULT_ENGINE.to_owned());
    tracing::info!(number = content.number, title = content.title, "starting");
    // Kept until the engine ends. Without it, the computer does not answer.
    let _network = network::join();

    let toplevels = Toplevels::connect(&engine, 1).or_exit(Exit::WaylandLost)?;
    let egl = toplevels.gpu().or_exit(Exit::Gpu)?;
    let handle = event_loop.handle();
    let (wayland, configured) = toplevels.into_wayland(handle.clone());
    let configured = configured
        .into_iter()
        .next()
        .context("no window")
        .or_exit(Exit::WaylandLost)?;
    let screen = Screen::new(&egl, configured).map_err(|error| match error {
        WindowError::Gpu(error) => Failure {
            exit: Exit::Gpu,
            error,
        },
        WindowError::Other(error) => Failure {
            exit: Exit::WaylandLost,
            error,
        },
    })?;

    let library = bathynomos_decoder::Library::load(&cli.libraries.join(bathynomos_decoder::FILE))
        .map(Arc::new)
        .or_exit(Exit::Failure)?;
    // The one that draws, so that a picture stays in its memory.
    let gpu = egl.render_node().and_then(|node| {
        Gpu::open(&library, &node)
            .inspect_err(|error| tracing::warn!(node = %node.display(), %error, "no decoding"))
            .ok()
    });
    let decoders = Decoders {
        libraries: cli.libraries.clone(),
        library,
        gpu: gpu.map(Arc::new),
    };

    let audio = Audio::connect(&audio::Description {
        name: "bathynomos-remote",
        application_id: &engine,
        source_rate: f64::from(bathynomos_decoder::sound::RATE),
        latency: SOUND_LATENCY,
    })
    .or_exit(Exit::Failure)?;
    let mut gamepads = Gamepads::open(cli.vibration, Layout::default()).or_exit(Exit::Failure)?;
    let gamepads_readable = gamepads
        .readable()
        .context("cannot follow the gamepads")
        .or_exit(Exit::Failure)?;

    let size = Plan::new(decoders.gpu.as_deref(), screen.size()).size;
    // Without a game unit, the file is the game.
    let game =
        std::env::var("BATHYNOMOS_GAME").unwrap_or_else(|_| cli.content.display().to_string());
    let bit_rate = BitRate::open(
        cache_directory().as_deref(),
        content.computer.clone(),
        size,
        game,
    );
    let protocol = cli.libraries.join(bathynomos_gamestream::library::FILE);
    let source = GameStream::new(&protocol, &cli.computer, content).or_exit(Exit::Failure)?;
    let (events, from_threads) = channel::channel();
    let links = Links::start(Box::new(source), events.clone()).or_exit(Exit::Failure)?;

    let mut app = App {
        screen,
        audio: Arc::new(Mutex::new(audio)),
        gamepads,
        wayland,
        handle: handle.clone(),
        signal: event_loop.get_signal(),
        decoders,
        links,
        events,
        connection: Connection::start(Instant::now()),
        wake: None,
        current: None,
        last_link: 0,
        bit_rate,
        controllers: Controllers::default(),
        state: State::Running,
        played: Duration::ZERO,
        running_since: None,
        is_ready: false,
        callback_pending: false,
        settings: PictureSettings::default(),
        hints: ControllerHints::default(),
        console_busy: false,
        pausing: VecDeque::new(),
        quitting: Vec::new(),
        quit_timer: None,
        exit: None,
    };
    let (requests, orders) = channel::channel();
    let socket = control_socket_path().or_exit(Exit::Failure)?;
    let (control, _publisher) =
        Control::listen(&socket, app.status(), requests).or_exit(Exit::Failure)?;
    app.wayland().watch().or_exit(Exit::Failure)?;
    watch(&handle, signals, from_threads, orders).or_exit(Exit::Failure)?;
    handle
        .insert_source(
            Generic::new(gamepads_readable, Interest::READ, Mode::Level),
            |_, _, app| {
                app.follow_gamepads();
                Ok(PostAction::Continue)
            },
        )
        .map_err(|error| error.error)
        .or_exit(Exit::Failure)?;

    app.act(Step::Open(Opening::Start));
    let ended = if app.exiting() {
        Ok(())
    } else {
        event_loop.run(None, &mut app, App::after_dispatch)
    };
    notify_stopping();
    let exit = app.finish();
    drop(control);
    ended
        .context("the event loop failed")
        .or_exit(Exit::Failure)?;
    Ok(exit)
}

/// Hands what the main loop waits for to the engine, but for the window and the gamepads.
fn watch(
    handle: &LoopHandle<'static, App>,
    signals: Signals,
    from_threads: Channel<Event>,
    orders: Channel<Request>,
) -> calloop::Result<()> {
    handle.insert_source(signals, |event, _, app| {
        tracing::info!(signal = ?event.signal(), "stopping");
        app.stop(Exit::Stopped);
    })?;
    handle.insert_source(from_threads, |event, _, app| {
        if let channel::Event::Msg(event) = event {
            app.told(event);
        }
    })?;
    handle.insert_source(orders, |event, _, app| {
        if let channel::Event::Msg(request) = event {
            app.obey(request);
        }
    })?;
    handle.insert_source(Timer::from_duration(TICK), |_, _, app| {
        notify_alive();
        app.bit_rate.watch(Instant::now());
        TimeoutAction::ToDuration(TICK)
    })?;
    Ok(())
}

impl Client for App {
    fn wayland(&mut self) -> &mut Wayland<App> {
        &mut self.wayland
    }

    fn exiting(&self) -> bool {
        self.exit.is_some()
    }

    fn connection_lost(&mut self) {
        self.stop(Exit::WaylandLost);
    }

    fn handle_wayland_events(&mut self) {
        while let Some(event) = self.wayland.events.pop() {
            match event {
                WaylandEvent::Size { width, height, .. } => self.screen.request_size(width, height),
                WaylandEvent::Configure { serial, .. } => {
                    if let Err(error) = self.screen.configure(serial) {
                        tracing::error!("cannot resize the picture: {error:#}");
                    } else if self.is_ready {
                        self.present();
                    }
                }
                WaylandEvent::FrameDone { .. } => {
                    self.callback_pending = false;
                    self.show_newest();
                }
                WaylandEvent::ScreenChanged
                // There is one window, without touch.
                | WaylandEvent::MainScreenChanged
                | WaylandEvent::Touch(_) => {}
            }
        }
    }
}

impl App {
    /// Runs after every dispatch of the loop, before it sleeps: EGL may have read events
    /// while it presented.
    fn after_dispatch(&mut self) {
        self.dispatch_wayland();
        self.flush_wayland();
    }

    fn stop(&mut self, exit: Exit) {
        self.exit.get_or_insert(exit);
        self.signal.stop();
    }

    fn finish(mut self) -> Exit {
        self.gamepads.set_rumble_held(true);
        self.current = None;
        self.bit_rate.left();
        self.links.end(END_PATIENCE);
        self.exit.unwrap_or(Exit::Stopped)
    }

    /// What the last request finds, by which the play time is up to date only at a pause.
    fn status(&self) -> Status {
        Status {
            state: self.state,
            play_time: self.played,
            save_error: None,
            picture: self.settings,
            vibration: self.gamepads.vibration(),
            controller: self.hints,
            discs: DiscStatus::default(),
            speed: None,
            console_busy: self.console_busy,
            link: LinkState::None,
        }
    }

    fn obey(&mut self, request: Request) {
        // A pause must not report success while the engine is ending.
        if self.exiting() {
            return;
        }
        match request.command() {
            Order::Pause => {
                self.pause();
                self.pausing.push_back(request);
                return;
            }
            Order::Quit => {
                self.quit(request);
                return;
            }
            Order::Resume => self.resume(),
            Order::Vibration(vibration) => self.gamepads.set_vibration(vibration),
            // The picture is the computer's, and so are the marks of the buttons.
            Order::Picture(picture) => self.settings.picture = picture,
            Order::Surround(surround) => self.settings.surround = surround,
            Order::FillScreen(fill_screen) => self.settings.fill_screen = fill_screen,
            Order::ButtonLabels(labels) => self.hints.button_labels = labels,
            Order::ConfirmButton(button) => self.hints.confirm_button = button,
            Order::Disc(_) | Order::Link(_) => {}
            Order::ConsoleBusy(busy) => self.console_busy = busy,
        }
        if !self.exiting() {
            request.reply(self.status());
        }
    }

    /// Leaves the game, which goes on without the player.
    fn pause(&mut self) {
        if self.state == State::Running {
            self.state = State::Paused;
            if let Some(since) = self.running_since.take() {
                self.played += since.elapsed();
            }
            self.leave();
            tracing::info!("paused");
        }
        self.links.tell(Command::Close);
    }

    /// Stops all that comes from the game, and tries no link any more.
    fn leave(&mut self) {
        self.connection.pause();
        self.arm();
        self.drop_link();
        self.bit_rate.left();
        if let Err(error) = lock(&self.audio).pause() {
            tracing::error!("cannot pause the sound: {error:#}");
        }
    }

    fn resume(&mut self) {
        if self.state == State::Running {
            return;
        }
        self.state = State::Running;
        self.running_since = Some(Instant::now());
        if let Err(error) = lock(&self.audio).resume() {
            tracing::error!("cannot resume the sound: {error:#}");
        }
        self.bit_rate.back();
        let step = self.connection.resume(Instant::now());
        self.act(step);
        tracing::info!("resumed");
    }

    /// Closes the game for good. The engine then waits for its unit to stop.
    fn quit(&mut self, request: Request) {
        self.quitting.push(request);
        if self.quitting.len() > 1 {
            return;
        }
        self.leave();
        self.links.tell(Command::Quit);
        let patience = Timer::from_duration(QUIT_PATIENCE);
        let armed = self.handle.insert_source(patience, |_, _, app| {
            app.quit_timer = None;
            app.has_quit(false);
            TimeoutAction::Drop
        });
        match armed {
            Ok(timer) => self.quit_timer = Some(timer),
            Err(error) => {
                tracing::error!(%error, "the computer has all the time to close the game");
            }
        }
    }

    fn has_quit(&mut self, closed: bool) {
        if let Some(timer) = self.quit_timer.take() {
            self.handle.remove(timer);
        }
        let status = self.status();
        for request in self.quitting.drain(..) {
            if closed {
                request.reply(status);
            } else {
                request.reply_not_done(status);
            }
        }
    }

    fn act(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Open(opening) => self.open(opening),
            Step::Exit(exit) => self.stop(exit),
        }
        self.arm();
    }

    /// Has the loop come back to the connection when it has something to do.
    fn arm(&mut self) {
        let wake = self.connection.wake();
        if wake == self.wake.map(|(at, _)| at) {
            return;
        }
        if let Some((_, timer)) = self.wake.take() {
            self.handle.remove(timer);
        }
        let Some(at) = wake else { return };
        let armed = self
            .handle
            .insert_source(Timer::from_deadline(at), |_, _, app| {
                app.wake = None;
                let step = app.connection.woken(Instant::now());
                app.act(step);
                TimeoutAction::Drop
            });
        match armed {
            Ok(timer) => self.wake = Some((at, timer)),
            Err(error) => {
                tracing::error!(%error, "no timer");
                self.stop(Exit::Failure);
            }
        }
    }

    /// Opens a link, in place of the one before. The last picture stays until the first new one.
    fn open(&mut self, opening: Opening) {
        self.drop_link();
        self.last_link += 1;
        let number = self.last_link;
        let gpu = self.decoders.gpu.as_ref();
        let plan = Plan::new(gpu.map(Arc::as_ref), self.screen.size());
        let refresh_rate = self.wayland.events.refresh_rate();
        let bit_rate = self.bit_rate.of(Pictures {
            size: plan.size,
            rate: plan::rate(refresh_rate),
        });
        let settings = plan.settings(refresh_rate, bit_rate);
        tracing::info!(?opening, ?settings, "asking the computer");
        let decoding = Decoding {
            library: &self.decoders.library,
            gpu: gpu.map(|gpu| (Arc::clone(gpu), plan.on_gpu)),
            sound: &self
                .decoders
                .libraries
                .join(bathynomos_decoder::sound::FILE),
            audio: &self.audio,
        };
        let reception = match Reception::new(number, decoding, self.events.clone()) {
            Ok(reception) => Arc::new(reception),
            Err(error) => {
                tracing::error!(%error, "cannot decode the sound");
                self.stop(Exit::Failure);
                return;
            }
        };
        self.links.tell(Command::Open {
            link: number,
            opening,
            settings,
            receiver: Arc::clone(&reception) as _,
            interruption: Interruption::default(),
        });
        self.current = Some(Current {
            number,
            reception,
            is_open: false,
        });
    }

    /// Follows the link no longer, and forgets what it asked for.
    fn drop_link(&mut self) {
        self.current = None;
        self.bit_rate.link_ended();
        for player in 0..CONTROLLERS {
            self.vibrate(player, 0, 0);
        }
    }

    fn told(&mut self, event: Event) {
        let is_current = |app: &Self, link| {
            app.current
                .as_ref()
                .is_some_and(|current| current.number == link)
        };
        match event {
            Event::Answer(Answer::Closed) => {
                let status = self.status();
                if let Some(request) = self.pausing.pop_front() {
                    request.reply(status);
                }
            }
            Event::Answer(Answer::Quit(quit)) => {
                if let Err(failure) = &quit {
                    tracing::warn!("the game may still be open: {:#}", failure.error);
                }
                self.has_quit(quit.is_ok());
            }
            Event::Answer(Answer::Opened { link }) if is_current(self, link) => self.opened(),
            Event::Answer(Answer::Failed { link, failure }) if is_current(self, link) => {
                tracing::warn!(reason = ?failure.reason, "no link: {:#}", failure.error);
                self.current = None;
                let step = self.connection.failed(failure.reason, Instant::now());
                self.act(step);
            }
            Event::News { link, news } if is_current(self, link) => self.received(news),
            // Of a link that was left.
            Event::Answer(_) | Event::News { .. } => {}
        }
    }

    fn opened(&mut self) {
        if let Some(current) = &mut self.current {
            current.is_open = true;
        }
        self.bit_rate.link_opened(Instant::now());
        self.controllers = Controllers::default();
        self.follow_gamepads();
    }

    fn received(&mut self, news: News) {
        match news {
            News::Picture if self.callback_pending => {}
            News::Picture => self.show_newest(),
            News::Vibrate {
                controller,
                low,
                high,
            } => self.vibrate(controller, low, high),
            News::Quality(good) => {
                tracing::info!(good, "the network");
                self.bit_rate.quality(good);
            }
            News::NotDecoded => self.change_decoder(),
            News::Ended(end) => {
                tracing::info!(?end, "the link ended");
                self.drop_link();
                let step = self.connection.ended(end, Instant::now());
                self.act(step);
            }
        }
    }

    /// Decodes on the processor from now on, which is the last resort. The game is open by then.
    fn change_decoder(&mut self) {
        let step = if self.decoders.gpu.take().is_some() {
            tracing::warn!("the GPU does not decode the picture: the processor does");
            self.connection.replace(Instant::now())
        } else {
            Step::Exit(Exit::Failure)
        };
        self.act(step);
    }

    fn vibrate(&mut self, player: u8, low: u16, high: u16) {
        self.gamepads.set_rumble(player.into(), Motor::Strong, low);
        self.gamepads.set_rumble(player.into(), Motor::Weak, high);
    }

    fn follow_gamepads(&mut self) {
        self.gamepads.poll();
        if self.current.as_ref().is_some_and(|current| current.is_open) {
            for command in self.controllers.follow(|port| self.gamepads.player(port)) {
                self.links.tell(command);
            }
        }
    }

    /// Draws the newest picture, if it was not yet.
    fn show_newest(&mut self) {
        let newest = self
            .current
            .as_ref()
            .and_then(|current| current.reception.take());
        let Some(picture) = newest else { return };
        if let Err(error) = self.screen.show(picture) {
            tracing::error!("cannot take a picture: {error:#}");
            self.change_decoder();
            return;
        }
        self.present();
        if self.exiting() {
            return;
        }
        if self.connection.shown() {
            tracing::info!("the link is back");
        }
        self.arm();
        if !self.is_ready {
            self.is_ready = true;
            self.running_since = Some(Instant::now());
            notify_ready();
            notify_watchdog(WATCHDOG);
            tracing::info!("ready");
        }
    }

    /// Draws the last picture and commits it. One frame callback at most is pending: the
    /// compositor sends it once it shows this commit or a later one.
    fn present(&mut self) {
        let paced = !self.callback_pending;
        match self.screen.present(&self.wayland.handle(), paced) {
            Ok(()) => self.callback_pending = true,
            // The connection broke under it, or the GPU did.
            Err(error) => {
                tracing::error!("cannot present: {error:#}");
                let lost = self.wayland.flush().is_err();
                self.stop(if lost { Exit::WaylandLost } else { Exit::Gpu });
            }
        }
    }
}
