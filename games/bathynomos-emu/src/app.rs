//! The game host's main thread: emulation, presentation and control.

use std::ffi::c_uint;
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant, SystemTime};

use anyhow::ensure;
use bathynomos_engine::control::{Command, LinkState, Publisher, Request, State, Status};
use bathynomos_engine::{
    AchievementProgress, ControllerHints, DiscStatus, Picture, PictureSettings, SaveError,
};
use bathynomos_engine_io::audio::Audio;
use bathynomos_engine_io::input::{Gamepads, Motor};
use bathynomos_engine_io::wayland::{Client, Event, Touch, Wayland};
use calloop::generic::Generic;
use calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction, RegistrationToken};

use crate::achievements::Achievements;
use crate::discs::{self, Changer};
use crate::levels::{Adjustment, Measured};
use crate::libretro::{
    self, ConsoleMemory, Core, Frame, Frontend, Geometry, Memory, Packet, RumbleEffect, Timing,
};
use crate::link::Link;
use crate::pacing::Pacing;
use crate::players::Joining;
use crate::save::{Media, Saves};
use crate::touch::TouchScreen;
use crate::video::{CoreContext, Pace, Screens, TOUCH_SCREEN};

/// How the process ends; the statuses of `protocols/engine-manifest.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// The player closed the game, or the game turned its console off; the
    /// save is written.
    Stopped,
    /// The GPU failed while the game ran.
    Gpu,
    /// The compositor connection broke; the save is written.
    WaylandLost,
    /// The game ended and its save could not be written, or it did not start
    /// because the storage is full.
    SaveFailed,
    /// The game did not start because its save cannot be read or kept safe.
    SaveUnreadable,
}

impl Exit {
    pub const FAILURE: u8 = 1;
    pub const CONTENT: u8 = 2;

    /// The end of a game whose save could not be opened.
    pub fn of_unopened_save(error: &anyhow::Error) -> Exit {
        match SaveError::of(error) {
            SaveError::NoSpace => Exit::SaveFailed,
            SaveError::Failed => Exit::SaveUnreadable,
        }
    }

    pub fn status(self) -> u8 {
        match self {
            Exit::Stopped => 0,
            Exit::Gpu => 4,
            Exit::WaylandLost => 6,
            Exit::SaveFailed => 7,
            Exit::SaveUnreadable => 8,
        }
    }
}

/// What the core reaches while it runs a frame.
pub struct Host {
    pub screens: Screens,
    pub audio: Audio,
    pub gamepads: Gamepads,
    /// The console's touch screen, if it has one.
    touch_screen: Option<TouchScreen>,
    /// Timing the core changed during the frame, applied after it.
    timing: Option<Timing>,
    /// The link to the game of another console.
    link: Option<Link>,
    /// The console was turned off during the frame.
    powered_off: bool,
    /// The last video error, logged once per kind.
    video_error: Option<String>,
}

impl Host {
    pub fn new(
        screens: Screens,
        audio: Audio,
        gamepads: Gamepads,
        touch_screen: Option<TouchScreen>,
    ) -> Host {
        Host {
            screens,
            audio,
            gamepads,
            touch_screen,
            timing: None,
            link: None,
            powered_off: false,
            video_error: None,
        }
    }

    /// Takes what a finger does to the console's touch screen.
    fn touch(&mut self, touch: Touch) {
        let Some(touch_screen) = &mut self.touch_screen else {
            return;
        };
        match touch {
            Touch::Down { screen, id, x, y } => {
                // Beside the picture is beside the console's screen.
                if let Some((x, y)) = self.screens.touch_point(screen, x, y)
                    && (0.0..1.0).contains(&x)
                    && (0.0..1.0).contains(&y)
                {
                    touch_screen.down(id, (x, y));
                }
            }
            Touch::Motion { id, x, y } => {
                if let Some(at) = self.screens.touch_point(TOUCH_SCREEN, x, y) {
                    touch_screen.motion(id, at);
                }
            }
            Touch::Up { id } => touch_screen.up(id),
            Touch::Cancel => touch_screen.cancel(),
        }
    }

    /// Moves the stylus for a frame of the game that lasts `period`, before
    /// the core reads where it touches.
    fn move_stylus(&mut self, period: Duration) {
        if let Some(touch_screen) = &mut self.touch_screen
            && touch_screen.has_stylus()
        {
            self.gamepads.poll();
            touch_screen.move_stylus(&self.gamepads.every_pad(), period);
        }
    }

    fn frame_passed(&mut self) {
        self.screens.frame_passed();
        if let Some(touch_screen) = &mut self.touch_screen {
            touch_screen.frame_passed();
        }
    }

    /// What the console's touch screen feels, as a libretro pointer over the
    /// core's whole picture.
    fn pointer(&self, index: c_uint, id: c_uint) -> i16 {
        let Some(touch_screen) = self.touch_screen.as_ref().filter(|_| index == 0) else {
            return 0;
        };
        let (at, touched) = touch_screen.state();
        let (x, y) = self.screens.pointer(at);
        match id {
            libretro::DEVICE_ID_POINTER_X => x,
            libretro::DEVICE_ID_POINTER_Y => y,
            libretro::DEVICE_ID_POINTER_PRESSED | libretro::DEVICE_ID_POINTER_COUNT => {
                i16::from(touched)
            }
            _ => 0,
        }
    }

    /// Records whether the latest frame reached the windows, and logs a new
    /// error.
    fn shown(&mut self, result: anyhow::Result<()>) {
        match result {
            Ok(()) => self.video_error = None,
            Err(error) => {
                let message = format!("{error:#}");
                if self.video_error.as_ref() != Some(&message) {
                    tracing::error!("cannot show a frame: {message}");
                    self.video_error = Some(message);
                }
            }
        }
    }
}

impl Frontend for Host {
    fn video_frame(&mut self, frame: Option<Frame<'_>>) {
        let Some(frame) = frame else { return };
        let uploaded = self.screens.upload(&frame);
        self.shown(uploaded);
    }

    fn audio(&mut self, samples: &[i16]) {
        self.audio.push(samples);
    }

    fn poll_input(&mut self) {
        self.gamepads.poll();
    }

    fn input(&self, port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
        let Ok(port) = usize::try_from(port) else {
            return 0;
        };
        let pad = self.gamepads.pad(port);
        let stylus_has_stick = || {
            self.touch_screen
                .as_ref()
                .is_some_and(TouchScreen::takes_stick)
        };
        // The low byte is the device type; the rest names a subclass.
        match device & 0xff {
            libretro::DEVICE_JOYPAD if id == libretro::DEVICE_ID_JOYPAD_MASK => {
                i16::from_ne_bytes(pad.buttons.to_ne_bytes())
            }
            libretro::DEVICE_JOYPAD if id < 16 => i16::from(pad.buttons >> id & 1 == 1),
            libretro::DEVICE_ANALOG => {
                let stick = match index {
                    libretro::DEVICE_INDEX_ANALOG_BUTTON => {
                        return u16::try_from(id).map_or(0, |button| pad.travel(button));
                    }
                    libretro::DEVICE_INDEX_ANALOG_LEFT => pad.left,
                    libretro::DEVICE_INDEX_ANALOG_RIGHT if stylus_has_stick() => return 0,
                    libretro::DEVICE_INDEX_ANALOG_RIGHT => pad.right,
                    _ => return 0,
                };
                match id {
                    libretro::DEVICE_ID_ANALOG_X => stick.x,
                    libretro::DEVICE_ID_ANALOG_Y => stick.y,
                    _ => 0,
                }
            }
            libretro::DEVICE_POINTER if port == 0 => self.pointer(index, id),
            _ => 0,
        }
    }

    fn geometry_changed(&mut self, geometry: Geometry) {
        self.screens.set_geometry(geometry);
    }

    fn timing_changed(&mut self, timing: Timing) {
        self.timing = Some(timing);
    }

    fn set_rumble(&mut self, port: c_uint, effect: RumbleEffect, strength: u16) -> bool {
        let Ok(port) = usize::try_from(port) else {
            return false;
        };
        let motor = match effect {
            RumbleEffect::Strong => Motor::Strong,
            RumbleEffect::Weak => Motor::Weak,
        };
        self.gamepads.set_rumble(port, motor, strength)
    }

    fn powered_off(&mut self) {
        self.powered_off = true;
    }

    fn send_packet(&mut self, to: u16, packet: &[u8], reliable: bool) {
        if let Some(link) = &mut self.link {
            link.send(to, packet, reliable);
        }
    }

    fn next_packet(&mut self) -> Option<Packet> {
        self.link.as_mut()?.next()
    }
}

/// The console the game runs on.
pub struct Console {
    core: Core,
    changer: Changer,
    achievements: Option<Achievements>,
    joining: Option<Joining>,
}

impl Console {
    /// `core` with its game, of the discs in `set`, and what is watched in it.
    pub fn new(
        mut core: Core,
        set: discs::Set,
        achievements: Option<Achievements>,
        joining: Option<Joining>,
    ) -> Console {
        let changer = Changer::new(set, discs::status(&mut core));
        Console {
            core,
            changer,
            achievements,
            joining,
        }
    }

    /// The achievements that the frame just run unlocked.
    fn unlocked(&mut self) -> Vec<u32> {
        let Some(achievements) = &mut self.achievements else {
            return Vec::new();
        };
        let Some(ConsoleMemory { memory, found }) = self.core.console_memory(achievements.console)
        else {
            return Vec::new();
        };
        if found {
            achievements.keep_those_in(memory);
        }
        let unlocked = achievements.frame(memory);
        if achievements.is_empty() {
            self.achievements = None;
        }
        unlocked
    }

    /// How far the player is in the achievements that count something.
    fn progress(&self) -> Vec<AchievementProgress> {
        (self.achievements.as_ref()).map_or_else(Vec::new, Achievements::progress)
    }

    /// Connects the controllers of the players who came.
    fn join(&mut self, gamepads: &Gamepads) {
        if let Some(joining) = &mut self.joining {
            let arrivals = joining.arrivals(|player| gamepads.has_player(player));
            self.core.connect(&arrivals);
        }
    }

    /// What the engine of another console must speak too for their games to be linked.
    pub fn link_protocol(&self) -> Option<&str> {
        self.core.link_protocol()
    }

    pub fn discs(&self) -> DiscStatus {
        self.changer.status()
    }

    /// The media of the game, as the console holds them now.
    pub fn media(&self) -> Media<'_> {
        Media {
            save_ram: self.core.memory(Memory::SaveRam),
            rtc: self.core.memory(Memory::Rtc),
            disc: self.changer.path().map(str::as_bytes),
        }
    }
}

pub struct App {
    // Dropped before the windows of `host`: see `start_hardware`.
    console: Console,
    host: Host,
    controller: ControllerHints,
    saves: Saves,
    wayland: Wayland<App>,
    handle: LoopHandle<'static, App>,
    loop_signal: LoopSignal,
    /// What wakes the loop for the link.
    link_source: Option<RegistrationToken>,
    pacing: Pacing,
    adjustment: Adjustment,
    state: State,
    /// Time the game ran before the current run.
    played: Duration,
    running_since: Option<Instant>,
    /// The turn of the frame callback that has been requested and not
    /// delivered yet.
    callback: Option<u32>,
    /// The turn of the last one requested.
    last_turn: u32,
    exit: Option<Exit>,
    publisher: Publisher,
    placement: Placement,
    /// The compositor placed every screen of the game on an output, and the
    /// game has not been started there yet.
    entered: bool,
}

/// Whether the compositor has placed the game on an output. A game that
/// starts with "Original screen" waits for it before it settles the screen.
enum Placement {
    /// Nothing runs and the game is not reported ready: `ready` reports it
    /// once placed, and `held` are the control requests that came before.
    ///
    /// `held` stays short: the requests come from the game manager over one
    /// socket, and each call waits for its answer. A request dropped when the
    /// game exits before its placement is never answered, like any request
    /// that meets an exiting game: its call fails when the process exit
    /// closes the socket, and no caller is told of a state that never was.
    Waiting {
        ready: Box<dyn FnOnce()>,
        held: Vec<Request>,
    },
    Placed,
}

impl Client for App {
    fn wayland(&mut self) -> &mut Wayland<App> {
        &mut self.wayland
    }

    /// The loop must not run, or must end.
    fn exiting(&self) -> bool {
        self.exit.is_some()
    }

    fn connection_lost(&mut self) {
        self.stop(Exit::WaylandLost);
    }

    fn handle_wayland_events(&mut self) {
        let mut redraw = false;
        while let Some(event) = self.wayland.events.pop() {
            match event {
                Event::Size {
                    screen,
                    width,
                    height,
                } => self.host.screens.request_size(screen, width, height),
                Event::Configure { screen, serial } => {
                    match self.host.screens.configure(screen, serial) {
                        Ok(()) => redraw = true,
                        Err(error) => tracing::error!("cannot resize the game: {error:#}"),
                    }
                }
                Event::ScreenChanged => match self.placement {
                    Placement::Waiting { .. } => self.entered = self.wayland.events.placed(),
                    // Drawn on the new screen with the next frame.
                    Placement::Placed => redraw = true,
                },
                Event::FrameDone { turn } => {
                    if self.callback == Some(turn) {
                        self.callback = None;
                        self.display_frame();
                    }
                }
                Event::MainScreenChanged => {
                    // The callback of the other screen may never come.
                    if self.callback.take().is_some() && self.is_playing() {
                        self.present_again();
                    }
                }
                Event::Touch(touch) => self.host.touch(touch),
            }
        }
        if redraw {
            self.redraw_when_paused();
        }
    }
}

impl App {
    pub fn new(
        mut console: Console,
        host: Host,
        saves: Saves,
        wayland: Wayland<App>,
        event_loop: &EventLoop<'static, App>,
        adjustment: Adjustment,
        publisher: Publisher,
    ) -> App {
        let (_, timing) = console.core.av_info();
        App {
            console,
            host,
            saves,
            wayland,
            handle: event_loop.handle(),
            loop_signal: event_loop.get_signal(),
            link_source: None,
            pacing: Pacing::new(timing.fps),
            adjustment,
            state: State::Running,
            played: Duration::ZERO,
            running_since: None,
            callback: None,
            last_turn: 0,
            exit: None,
            publisher,
            controller: ControllerHints::default(),
            placement: Placement::Placed,
            entered: false,
        }
    }

    /// Gives a core that draws with the GPU its rendering context. The game
    /// owns the core and the windows by now, and drops the core first: its
    /// context shares the display and the objects of theirs.
    pub fn start_hardware(&mut self) -> anyhow::Result<()> {
        let Some(version) = self.console.core.hardware_version() else {
            return Ok(());
        };
        let (geometry, _) = self.console.core.av_info();
        let context = CoreContext::new(version, (geometry.max_width, geometry.max_height))?;
        self.console
            .core
            .start_hardware(Box::new(context), &mut self.host)?;
        tracing::info!("the core draws with the GPU");
        Ok(())
    }

    /// The play time is the one at the last pause: it is updated on
    /// pauses only.
    fn status(&self) -> Status {
        Status {
            state: self.state,
            play_time: self.played,
            save_error: self.saves.error(),
            picture: self.host.screens.settings(),
            vibration: self.host.gamepads.vibration(),
            controller: self.controller,
            discs: self.console.discs(),
            speed: self.adjustment.speed(),
            console_busy: self.adjustment.console_busy(),
            link: self.link_state(),
        }
    }

    fn link_state(&self) -> LinkState {
        match &self.host.link {
            None => LinkState::None,
            Some(link) if link.is_held() => LinkState::Held,
            Some(_) => LinkState::Linked,
        }
    }

    /// Whether the game goes on: not while this console is paused, nor the one it is linked to.
    fn is_playing(&self) -> bool {
        self.state == State::Running && self.link_state() != LinkState::Held
    }

    /// The save writer found out that the saves are, or are no longer, on
    /// the storage. Only `SaveError` is announced: the play time is updated
    /// on pauses.
    pub fn save_health_changed(&self) {
        self.publisher.publish_save_error(self.saves.error());
    }

    /// Ends the loop; the caller writes the save and exits with `exit`.
    pub fn stop(&mut self, exit: Exit) {
        if self.exit.is_none() {
            self.exit = Some(exit);
        }
        self.loop_signal.stop();
    }

    /// Shows the first frame, before anything else is: the game is not
    /// visible to the player until the shell shows it, which it does after
    /// the game is reported ready (`Games::start` returns on `READY=1`, and
    /// the compositor stages a game only when the shell asks for it), so
    /// whatever is committed before that is never seen.
    ///
    /// A game that starts with "Original screen" commits one black buffer, no
    /// game frame yet, to map its toplevel, with no frame callback so that
    /// nothing else is drawn, and returns: nothing is emulated or played, and
    /// the loop runs on, so a stop request is obeyed while the compositor has
    /// not placed the game. When it does, [`App::after_dispatch`] settles the
    /// rendering on that output, draws the first frame the player sees with
    /// it, and runs `ready`.
    pub fn start(&mut self, ready: impl FnOnce() + 'static) {
        if self.host.screens.settings().picture == Picture::Original {
            self.placement = Placement::Waiting {
                ready: Box::new(ready),
                held: Vec::new(),
            };
            self.present(false);
            tracing::info!("waiting for the compositor to place the game");
            // EGL may have read the answer while the buffer was presented.
            self.after_dispatch();
        } else {
            self.running_since = Some(Instant::now());
            self.emulate();
            self.present(true);
            if self.exit.is_none() {
                ready();
            }
        }
    }

    /// The compositor placed the game on an output: shows the first frame,
    /// settled on that output, reports the game ready and serves the requests
    /// that waited.
    fn placed(&mut self) {
        let Placement::Waiting { ready, held } =
            std::mem::replace(&mut self.placement, Placement::Placed)
        else {
            return;
        };
        if self.exit.is_some() {
            return;
        }
        self.running_since = Some(Instant::now());
        // The first frame gives the settlement the picture to measure.
        self.emulate();
        self.present(true);
        if self.exit.is_some() {
            return;
        }
        ready();
        for request in held {
            self.control(request);
        }
    }

    /// Runs after every dispatch of the loop, before it sleeps: handles
    /// events read by others (EGL reads the connection while it waits for
    /// a buffer), then sends what is queued for the compositor.
    pub fn after_dispatch(&mut self) {
        self.dispatch_wayland();
        if std::mem::take(&mut self.entered) {
            self.placed();
            self.dispatch_wayland();
        }
        self.flush_wayland();
    }

    /// Ends the game: commits its media, unloads the core, which may write
    /// files of its own as it goes, and makes those durable too. Returns
    /// why the game ended, if something did end it.
    pub fn finish(self) -> anyhow::Result<Option<Exit>> {
        let App {
            console,
            mut saves,
            exit,
            mut host,
            mut adjustment,
            ..
        } = self;
        // The controllers are told to stop first; the saves never wait on
        // them.
        host.gamepads.set_rumble_held(true);
        if let Err(error) = saves.flush(console.media()) {
            tracing::error!("cannot write the save before the core unloads: {error:#}");
        }
        drop(console);
        if exit == Some(Exit::Stopped) {
            adjustment.end();
        } else {
            // The level may be why: the compositor draws with the same GPU.
            adjustment.keep();
        }
        // Tries a failed commit again, so its result is that of every save.
        saves.sync()?;
        drop(host);
        Ok(exit)
    }

    /// Obeys a control request and answers it. Once the engine is exiting,
    /// no request is obeyed and none is answered: a pause must not report
    /// success while the game is ending.
    pub fn control(&mut self, mut request: Request) {
        if self.exit.is_some() {
            return;
        }
        if let Placement::Waiting { held, .. } = &mut self.placement {
            held.push(request);
            return;
        }
        let mut done = true;
        match request.command() {
            Command::Pause => self.pause(),
            Command::Resume => self.resume(),
            // The game ends with the unit, which the shell stops next.
            Command::Quit => {}
            Command::Picture(picture) => {
                self.change_picture(|settings| settings.picture = picture);
            }
            Command::Surround(surround) => {
                self.change_picture(|settings| settings.surround = surround);
            }
            Command::FillScreen(fill_screen) => {
                self.change_picture(|settings| settings.fill_screen = fill_screen);
            }
            Command::Vibration(vibration) => {
                if vibration != self.host.gamepads.vibration() {
                    self.host.gamepads.set_vibration(vibration);
                }
            }
            // The game shows its own marks.
            Command::ButtonLabels(labels) => self.controller.button_labels = labels,
            Command::ConfirmButton(button) => self.controller.confirm_button = button,
            Command::Disc(disc) => self.console.changer.choose(disc),
            Command::ConsoleBusy(busy) => self.adjustment.set_console_busy(busy),
            Command::Link(number) => {
                done = request
                    .take_socket()
                    .is_some_and(|socket| self.link(socket, number));
            }
        }
        // A command that made the engine start exiting (a failed present) is
        // not answered either.
        if self.exit.is_none() {
            if done {
                request.reply(self.status());
            } else {
                request.reply_not_done(self.status());
            }
        }
    }

    /// Stops between two frames: the current one is always finished. The
    /// game stays paused when its save cannot be made durable; the status
    /// then says why, and pausing again tries again.
    fn pause(&mut self) {
        if self.state == State::Paused {
            self.write_save_at_pause();
            return;
        }
        self.state = State::Paused;
        self.stop_or_go_on();
        self.tell_link_paused(true);
        self.publisher.publish_paused(self.played);
        self.write_save_at_pause();
        self.publisher.publish_progress(self.console.progress());
        self.adjustment.paused();
        tracing::info!("paused");
    }

    /// Stops the game when it must not play, and has it go on once it must.
    fn stop_or_go_on(&mut self) {
        match (self.running_since.is_some(), self.is_playing()) {
            (true, false) => self.halt(),
            (false, true) => self.go_on(),
            _ => {}
        }
    }

    /// Stops the clock, the vibration and the sound of the game.
    fn halt(&mut self) {
        if let Some(since) = self.running_since.take() {
            self.played += since.elapsed();
        }
        self.host.gamepads.set_rumble_held(true);
        if let Err(error) = self.host.audio.pause() {
            tracing::error!("cannot pause the audio: {error:#}");
        }
    }

    /// Starts again what [`App::halt`] stopped, and the frames.
    fn go_on(&mut self) {
        self.running_since = Some(Instant::now());
        self.pacing.restart();
        self.adjustment.resumed();
        self.host.gamepads.set_rumble_held(false);
        if let Err(error) = self.host.audio.resume() {
            tracing::error!("cannot resume the audio: {error:#}");
        }
        // A callback still in flight from before the stop drives the next
        // frame; otherwise nothing would.
        if self.callback.is_none() {
            self.display_frame();
        }
    }

    fn write_save_at_pause(&mut self) {
        if let Err(error) = self.saves.flush(self.console.media()) {
            tracing::error!("cannot write the save at pause: {error:#}");
        }
    }

    fn resume(&mut self) {
        if self.state == State::Running {
            return;
        }
        self.state = State::Running;
        if let Some(option) = self.adjustment.lighten_in_pause() {
            self.console.core.change_option(option);
        }
        self.tell_link_paused(false);
        tracing::info!("resumed");
        // The game goes on after this, unless the other console paused meanwhile.
        self.receive_packets();
    }

    /// Links the game to that of another console, through `socket`, in the place of any link before.
    fn link(&mut self, socket: OwnedFd, number: u16) -> bool {
        self.unlink();
        let linked = self.try_link(socket, number);
        if let Err(error) = &linked {
            tracing::error!("cannot link the game: {error:#}");
            self.unlink();
        }
        self.follow_link();
        linked.is_ok()
    }

    fn try_link(&mut self, socket: OwnedFd, number: u16) -> anyhow::Result<()> {
        let link = Link::new(socket, u8::try_from(number)?);
        let readable = Generic::new(link.socket()?, Interest::READ, Mode::Level);
        self.link_source = Some(
            self.handle
                .insert_source(readable, |_, _, app| {
                    app.receive_packets();
                    Ok(PostAction::Continue)
                })
                .map_err(|error| error.error)?,
        );
        self.host.link = Some(link);
        ensure!(
            self.console.core.link(number, &mut self.host),
            "the core refused the other console"
        );
        if self.state == State::Paused {
            self.tell_link_paused(true);
        }
        tracing::info!(number, "linked to another console");
        Ok(())
    }

    /// Ends the link, as a cable pulled out does. The game goes on.
    fn unlink(&mut self) {
        self.console.core.unlink(&mut self.host);
        if let Some(source) = self.link_source.take() {
            self.handle.remove(source);
        }
        if self.host.link.take().is_some() {
            tracing::info!("no longer linked");
        }
    }

    /// Tells the linked console that this one is paused, or no longer. What that one sends waits
    /// meanwhile, since the game must not go on with it.
    fn tell_link_paused(&mut self, paused: bool) {
        let (Some(link), Some(source)) = (&mut self.host.link, &self.link_source) else {
            return;
        };
        link.tell_paused(paused);
        let watched = if paused {
            self.handle.disable(source)
        } else {
            self.handle.enable(source)
        };
        if let Err(error) = watched {
            tracing::error!(%error, "cannot tell the loop of the link");
        }
        self.drop_ended_link();
    }

    /// Takes what the linked console sent between two frames.
    fn receive_packets(&mut self) {
        if self.exit.is_some() {
            return;
        }
        if let Err(error) = self.console.core.receive_packets(&mut self.host) {
            tracing::error!("the core cannot draw with the GPU: {error:#}");
            self.stop(Exit::Gpu);
            return;
        }
        self.core_ran();
    }

    /// Obeys what the core did while it ran, in a frame or for a packet.
    fn core_ran(&mut self) {
        for achievement in self.console.unlocked() {
            tracing::info!(achievement, "achievement unlocked");
            self.publisher
                .publish_unlocked(achievement, SystemTime::now());
        }
        if self.host.powered_off {
            tracing::info!("the game turned the console off");
            self.stop(Exit::Stopped);
            return;
        }
        if let Some(timing) = self.host.timing.take() {
            self.pacing.set_fps(timing.fps);
            self.saves.set_frame_rate(timing.fps);
            self.adjustment.set_period(self.pacing.frame_period());
            self.host.audio.set_source_rate(timing.sample_rate);
        }
        self.follow_link();
    }

    fn drop_ended_link(&mut self) {
        if self.host.link.as_ref().is_some_and(Link::is_over) {
            self.unlink();
        }
    }

    /// Stops the game while the linked console is paused, and ends a link that is over.
    fn follow_link(&mut self) {
        self.drop_ended_link();
        self.publisher.publish_link(self.link_state());
        let was_playing = self.running_since.is_some();
        self.stop_or_go_on();
        if was_playing && self.running_since.is_none() {
            self.write_save_at_pause();
            tracing::info!("waiting for the other console");
        }
    }

    /// Emulates the frames due and shows the latest.
    fn display_frame(&mut self) {
        if !self.is_playing() {
            return;
        }
        self.emulate();
        self.present(true);
    }

    /// Runs the frames due. A game that turns its console off ends as when
    /// the player closes it.
    fn emulate(&mut self) {
        self.pacing
            .set_refresh_rate(self.wayland.events.refresh_rate());
        let now = Instant::now();
        let due = self.pacing.frames_due(now);
        while let Some(time) = self.console.core.drawing_time() {
            self.adjustment.drew(time);
        }
        let rate = self.pacing.shown_rate();
        match self.adjustment.frames(due, rate, now) {
            Some(Measured::Lower(option)) => self.console.core.change_option(option),
            Some(Measured::Stretch) => self.publisher.publish_speed(self.adjustment.speed()),
            None => {}
        }
        for _ in 0..due {
            if !self.is_playing() {
                return;
            }
            self.host.move_stylus(self.pacing.frame_period());
            self.console.join(&self.host.gamepads);
            if self
                .console
                .changer
                .before_frame(&mut self.console.core, self.pacing.frame_period())
            {
                self.publisher.publish_discs(self.console.discs());
            }
            match self.console.core.run(&mut self.host) {
                Ok(Some(frame)) => {
                    let copied = self.host.screens.copy(&frame);
                    self.host.shown(copied);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::error!("the core cannot draw with the GPU: {error:#}");
                    self.stop(Exit::Gpu);
                    return;
                }
            }
            self.host.frame_passed();
            self.saves.frame(self.console.media());
            self.core_ran();
            if self.exit.is_some() {
                return;
            }
        }
        self.host.audio.set_speed(self.pacing.speed());
    }

    /// Shows the latest frame again, without emulating, when the window
    /// changed size while the game is paused: a running game draws the new
    /// size with its next frame.
    fn redraw_when_paused(&mut self) {
        if !self.is_playing() {
            self.present_again();
        }
    }

    /// Applies a change of the picture settings, and has a frame drawn with
    /// it committed before the request is answered, running or paused.
    /// Settings already in force need no new frame.
    fn change_picture(&mut self, change: impl FnOnce(&mut PictureSettings)) {
        let current = self.host.screens.settings();
        let mut settings = current;
        change(&mut settings);
        if settings != current {
            self.host.screens.set_settings(settings);
            self.present_again();
        }
    }

    /// Draws the latest frame again, without emulating, and commits it.
    ///
    /// Frame callbacks drive emulation, one at a time: each is requested
    /// with the commit of the frame that follows its predecessor. A frame
    /// committed in between must not request another, or two chains would
    /// run, each on its own and each requesting its successor forever. It
    /// requests one only when none is pending and the game runs, which then
    /// has none to drive it. A paused game needs none: the pending one, if
    /// any, ends with its event, and `resume` starts the chain again when
    /// none is pending. A callback that is pending fires after the compositor
    /// shows this commit or a later one, so it is not lost.
    fn present_again(&mut self) {
        if !self.is_playing() {
            self.host.screens.frame_stays();
        }
        let paced = self.is_playing() && self.callback.is_none();
        self.present(paced);
    }

    /// Draws the latest frame and commits it. A placed game with "Original
    /// screen" first settles it on the screen it is shown on now, which does
    /// nothing while that is the screen it settled on: a game moved to
    /// another output is settled again at its next frame, whatever order the
    /// compositor told it in. A game that is ending keeps the picture it last
    /// showed: what a core draws once the console is off is not the game's.
    fn present(&mut self, paced: bool) {
        if self.exit.is_some() {
            return;
        }
        if matches!(self.placement, Placement::Placed)
            && self.host.screens.settings().picture == Picture::Original
        {
            let events = &self.wayland.events;
            self.host.screens.settle(|toplevel| events.screen(toplevel));
        }
        let mark = self.host.touch_screen.as_ref().and_then(TouchScreen::mark);
        let pace = paced.then(|| Pace {
            screen: self.wayland.events.main_screen(),
            turn: self.last_turn.wrapping_add(1),
        });
        match self
            .host
            .screens
            .present(&self.wayland.handle(), pace, mark)
        {
            Ok(()) => {
                if let Some(Pace { turn, .. }) = pace {
                    self.callback = Some(turn);
                    self.last_turn = turn;
                }
            }
            Err(error) => {
                // A swap fails when the connection broke under it, or when
                // the GPU did.
                if self.wayland.flush().is_err() {
                    tracing::error!("cannot present, the compositor is gone: {error:#}");
                    self.stop(Exit::WaylandLost);
                } else {
                    tracing::error!("cannot present: {error:#}");
                    self.stop(Exit::Gpu);
                }
            }
        }
    }
}
