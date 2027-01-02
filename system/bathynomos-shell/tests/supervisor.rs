//! The supervisor with a service manager, a logind and a compositor that are not the real
//! ones: what it does with a game when one of them, or the game, fails.
//!
//! The supervisor reaches them through its environment, so each test runs again in a process
//! of its own that has it.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::{env, fs};

use async_io::block_on;
use bathynomos_container::{Medium, Snapshot, Store as SaveStore};
use bathynomos_games::{
    ButtonMarks, ControllerHints, Engines, Exit, Games, ProfileId, ProgramSettings, SaveError,
    SystemId, Termination,
};
use bathynomos_library::{
    DISC_READER, Game, GameTypes, HomeStore, Interrupt, Library, Place, ProfileAnswer,
};
use bathynomos_peer::Store as _;
use bathynomos_shell::engines::{InUse, Wanted};
use bathynomos_shell::library::{Library as Shown, Systems};
use bathynomos_shell::paths::Paths;
use bathynomos_shell::profiles;
use bathynomos_shell::settings::Settings;
use bathynomos_shell::state::{Input, RecoveredGame};
use bathynomos_shell::supervisor::{Command, Supervisor};
use bathynomos_test_inputplumber::SystemBus;
use bathynomos_test_systemd::{FakeLogind, FakeSystemd, Request, Start};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The directory of the session, in the process that has it.
const SESSION: &str = "BATHYNOMOS_TEST_SESSION";
const DISPLAY: &str = "wayland-test";
/// Longer than any report takes.
const PATIENCE: Duration = Duration::from_secs(60);

const ENGINE: &str = r#"
systems = ["gba"]
exec = ["/usr/bin/engine", "{content}"]

[buttons.gba.original]
a = "east"
b = "south"
"#;

/// Runs `scenario`, the body of the test `name`, in a process that has a session.
fn in_session(name: &str, scenario: impl FnOnce(Console) -> TestResult) -> TestResult {
    if let Some(dir) = env::var_os(SESSION) {
        return scenario(Console::new(Path::new(&dir))?);
    }
    let dir = tempfile::tempdir()?;
    let at = |name: &str| dir.path().join(name);
    for name in ["run", "data", "cache"] {
        fs::create_dir(at(name))?;
    }
    let bus = SystemBus::start(dir.path())?;
    let output = Process::new(env::current_exe()?)
        .args(["--exact", name])
        .env(SESSION, dir.path())
        .env("DBUS_SESSION_BUS_ADDRESS", bus.address())
        .env("DBUS_SYSTEM_BUS_ADDRESS", bus.address())
        .env("XDG_RUNTIME_DIR", at("run"))
        .env("XDG_CACHE_HOME", at("cache"))
        .env("WAYLAND_DISPLAY", DISPLAY)
        .output()?;
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && report.contains("1 passed"),
        "{}\n{report}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// A console with a game, whose player shares their saves with other devices.
struct Console {
    dir: PathBuf,
    systemd: FakeSystemd,
    logind: FakeLogind,
    player: ProfileId,
    game: Game,
    shell: Shell,
}

/// A supervisor, from its start to its end.
struct Shell {
    library: Arc<Library>,
    commands: async_channel::Sender<Command>,
    reports: Receiver<Input>,
    thread: JoinHandle<Result<(), String>>,
}

fn open_library(dir: &Path) -> TestResult<Library> {
    let catalog = dir.join("catalog");
    Ok(Library::open(
        &dir.join("data"),
        &catalog,
        Path::new(DISC_READER),
    )?)
}

/// The only game of a drive.
fn import(library: &Library, drive: PathBuf) -> TestResult<Game> {
    fs::create_dir(&drive)?;
    fs::write(drive.join("Quest.gba"), [1; 4096])?;
    let types = GameTypes::known(&[SystemId::Gba]);
    let found = library
        .scan(&[drive], &types, &Interrupt::new(), |_| {})?
        .ok_or("interrupted")?;
    library.import(&found.games, Place::Console, &Interrupt::new(), |_| {});
    Ok(library.games()?.pop().ok_or("the game is refused")?)
}

impl Console {
    fn new(dir: &Path) -> TestResult<Self> {
        let address = env::var("DBUS_SESSION_BUS_ADDRESS")?;
        let runtime_dir = dir.join("run");
        bathynomos_test_compositor::spawn(&runtime_dir.join(DISPLAY))?;
        let systemd = FakeSystemd::start(&address, &runtime_dir)?;
        let logind = FakeLogind::start(&address)?;
        let engines = dir.join("engines");
        fs::create_dir(&engines)?;
        fs::write(engines.join("engine.toml"), ENGINE)?;

        let library = open_library(dir)?;
        library.set_device_name("Console")?;
        let player = profiles::open(&library)?.1.profile;
        library.answer_for_profile(&player, ProfileAnswer::Add)?;
        let game = import(&library, dir.join("drive"))?;
        let shell = Shell::start(dir, library)?;
        assert_eq!(shell.next()?, Input::Recovered(None));
        Ok(Self {
            dir: dir.to_owned(),
            systemd,
            logind,
            player,
            game,
            shell,
        })
    }

    /// The console once its shell ended and another started, after `meanwhile`.
    fn restarted(self, meanwhile: impl FnOnce(&FakeSystemd) -> TestResult) -> TestResult<Self> {
        self.shell.end()?;
        meanwhile(&self.systemd)?;
        let shell = Shell::start(&self.dir, open_library(&self.dir)?)?;
        Ok(Self { shell, ..self })
    }

    fn start_command(&self) -> Command {
        Command::Start {
            profile: self.player,
            game: Box::new(self.game.clone()),
            program: ProgramSettings {
                language: "en",
                interface_size: "standard",
                reduced_motion: false,
                controller: ControllerHints::default(),
                player: "Player".into(),
            },
        }
    }

    /// Starts the game and brings it to the front.
    fn play(&self) -> TestResult {
        self.shell.tell(self.start_command())?;
        self.expect_start()?;
        self.shell.tell(Command::Shown)
    }

    fn expect_start(&self) -> TestResult {
        let started = self.shell.next()?;
        let instance = self.unit()?;
        assert_eq!(started, Input::GameStarted { instance });
        // What its engine says at first.
        assert_eq!(self.shell.next()?, Input::SaveError(None));
        Ok(())
    }

    fn unit(&self) -> TestResult<String> {
        Ok(self.systemd.unit().ok_or("no unit")?)
    }

    /// The game that a shell finds as it starts.
    fn found(&self, paused: bool) -> TestResult<Input> {
        Ok(Input::Recovered(Some(RecoveredGame {
            game: 0,
            instance: self.unit()?,
            paused,
            ending: false,
        })))
    }

    fn expect_played(&self) -> TestResult {
        match self.shell.next()? {
            Input::Played { game, play } if game == self.game.id && play.last_played.is_some() => {
                Ok(())
            }
            other => Err(format!("{other:?} in place of the play time").into()),
        }
    }

    fn expect_exit(&self, exit: Exit) -> TestResult {
        assert_eq!(self.shell.next()?, Input::GameExited(exit));
        assert_eq!(self.systemd.unit(), None, "its unit is released");
        Ok(())
    }

    /// Pauses the game, whose save is whole.
    fn pause(&self) -> TestResult {
        self.shell.tell(Command::Pause)?;
        assert_eq!(self.shell.next()?, Input::GameFrozen);
        self.expect_played()?;
        assert!(self.systemd.is_frozen());
        Ok(())
    }

    /// Waits until the commands before are done, which reported nothing that was not read.
    fn settle(&self) -> TestResult {
        self.shell.tell(Command::SetFavourite {
            profile: self.player,
            game: self.game.id,
            favourite: true,
        })?;
        match self.shell.next()? {
            Input::Marked { .. } => Ok(()),
            other => Err(format!("{other:?} was not expected").into()),
        }
    }

    /// The engine writes the save of the game.
    fn save(&self, progress: &[u8]) -> TestResult {
        let mut media = Snapshot::default();
        media.update(Medium::SaveRam, progress, 0);
        let mut store = SaveStore::open(
            &(self.dir.join("data/saves"))
                .join(self.player.to_string())
                .join(self.game.id.to_string()),
        )?;
        store.commit(&media)?;
        Ok(())
    }

    /// Whether the other devices can have the save of the game.
    fn gives_save(&self) -> TestResult<bool> {
        let store = HomeStore::new(Arc::clone(&self.shell.library));
        Ok(!store.saves()?.is_empty())
    }
}

impl Shell {
    fn start(dir: &Path, library: Library) -> TestResult<Self> {
        let library = Arc::new(library);
        let data = dir.join("data");
        let player = profiles::open(&library)?.1;
        let engines = Engines::load(&dir.join("engines"))?;
        let engines = InUse::load(engines, Wanted::default(), &library);
        let systems = Systems::of(&engines.get());
        let shown = Shown::playable(library.games()?, player.history, systems);
        let none = || dir.join("none");
        let paths = Paths::new(none(), none(), none(), none(), none(), none(), &data);
        let (commands, receiver) = async_channel::unbounded();
        let (sender, reports) = mpsc::channel();
        let store = Arc::clone(&library);
        let thread = thread::spawn(move || {
            block_on(async {
                let games = Games::connect(&data)
                    .await
                    .map_err(|error| error.to_string())?;
                let report = move |input| {
                    // A test that failed listens no more.
                    let _ = sender.send(input);
                };
                let settings = Settings::default();
                let mut supervisor =
                    Supervisor::new(games, store, engines, paths, settings, report);
                supervisor.recover(&shown, player.profile).await;
                supervisor.run(receiver).await;
                Ok(())
            })
        });
        Ok(Self {
            library,
            commands,
            reports,
            thread,
        })
    }

    fn tell(&self, command: Command) -> TestResult {
        Ok(self.commands.try_send(command)?)
    }

    /// What the supervisor reports next, but for what comes with every game, or at any moment.
    fn next(&self) -> TestResult<Input> {
        loop {
            let input = self.reports.recv_timeout(PATIENCE)?;
            let is_usual = matches!(
                input,
                Input::AsksForKeyboard(_)
                    | Input::UsesNetwork(_)
                    | Input::OpenButtons(_)
                    | Input::SessionLength { .. }
                    | Input::GameEnding
            );
            if !is_usual {
                return Ok(input);
            }
        }
    }

    /// Waits for `expected`, which comes next but for what is not looked at here.
    fn wait_for(&self, expected: &Input) -> TestResult {
        while self.reports.recv_timeout(PATIENCE)? != *expected {}
        Ok(())
    }

    fn end(self) -> TestResult {
        drop(self.commands);
        let ended = self.thread.join().map_err(|_| "the supervisor panicked")?;
        Ok(ended?)
    }
}

#[test]
fn a_paused_game_gives_its_save_until_it_goes_on_or_closes() -> TestResult {
    let name = "a_paused_game_gives_its_save_until_it_goes_on_or_closes";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        assert!(!console.gives_save()?);
        console.pause()?;
        assert!(console.gives_save()?);

        console.shell.tell(Command::Resume)?;
        console.settle()?;
        assert!(!console.systemd.is_frozen());
        assert!(!console.systemd.is_paused());
        assert!(!console.gives_save()?);

        console.pause()?;
        console.systemd.hold_stops();
        console.shell.tell(Command::Close)?;
        console.shell.wait_for(&Input::GameEnding)?;
        assert!(!console.gives_save()?, "its engine may write it");
        console.systemd.end(0)?;
        console.expect_exit(Exit::Normal)?;
        assert!(console.gives_save()?, "before its end is told");
        Ok(())
    })
}

#[test]
fn the_system_and_the_next_game_wait_for_a_game_that_closes() -> TestResult {
    let name = "the_system_and_the_next_game_wait_for_a_game_that_closes";
    in_session(name, |console| {
        console.play()?;
        console.systemd.hold_stops();
        console.shell.tell(Command::Stop)?;
        console.shell.tell(Command::ReleaseInhibitor)?;
        console.shell.tell(console.start_command())?;
        console.shell.wait_for(&Input::GameEnding)?;
        console.settle()?;
        assert_eq!(console.logind.inhibitors(), 1);

        console.systemd.end(0)?;
        console.expect_played()?;
        assert_eq!(console.shell.next()?, Input::GameExited(Exit::Normal));
        console.expect_start()?;
        assert_eq!(console.logind.inhibitors(), 0);
        console.shell.tell(Command::TakeInhibitor)?;
        console.settle()?;
        assert_eq!(console.logind.inhibitors(), 1);
        Ok(())
    })
}

#[test]
fn a_start_that_fails_or_is_given_up_leaves_the_next_one_free() -> TestResult {
    let name = "a_start_that_fails_or_is_given_up_leaves_the_next_one_free";
    in_session(name, |console| {
        console.systemd.starts(Start::Exits(2));
        console.shell.tell(console.start_command())?;
        let failed = Input::GameStartFailed(Some(Exit::ContentUnreadable));
        assert_eq!(console.shell.next()?, failed);
        assert_eq!(console.systemd.unit(), None);

        console.systemd.starts(Start::Loading);
        console.shell.tell(console.start_command())?;
        let asked = Instant::now();
        while console.systemd.unit().is_none() {
            assert!(asked.elapsed() < PATIENCE, "no unit");
            thread::sleep(Duration::from_millis(10));
        }
        console.shell.tell(Command::Stop)?;
        assert_eq!(console.shell.next()?, Input::GameStartFailed(None));
        assert_eq!(console.systemd.unit(), None);

        console.systemd.starts(Start::Ready);
        console.play()
    })
}

#[test]
fn a_game_whose_save_cannot_be_written_stays_open() -> TestResult {
    let name = "a_game_whose_save_cannot_be_written_stays_open";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        console.systemd.fail_saves("no-space")?;
        let failed = Input::SaveError(Some(SaveError::NoSpace));
        assert_eq!(console.shell.next()?, failed);
        console.shell.tell(Command::Close)?;
        assert_eq!(console.shell.next()?, Input::GameFrozen);
        let unsaved = Input::GameUnsaved(SaveError::NoSpace);
        assert_eq!(console.shell.next()?, unsaved);
        assert!(console.systemd.is_frozen());
        assert!(!console.gives_save()?);

        console.systemd.fail_saves("")?;
        console.shell.tell(Command::Resume)?;
        assert_eq!(console.shell.next()?, Input::SaveError(None));
        console.shell.tell(Command::Close)?;
        console.expect_played()?;
        console.expect_exit(Exit::Normal)?;
        assert!(console.gives_save()?);
        Ok(())
    })
}

#[test]
fn a_game_that_cannot_be_frozen_or_thawed_is_told_of() -> TestResult {
    let name = "a_game_that_cannot_be_frozen_or_thawed_is_told_of";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        console.systemd.refuse(Request::Freeze, true);
        console.shell.tell(Command::Pause)?;
        assert_eq!(console.shell.next()?, Input::GameEffectFailed);
        console.settle()?;
        assert!(!console.gives_save()?, "it may still run");

        console.systemd.refuse(Request::Freeze, false);
        console.pause()?;
        console.systemd.refuse(Request::Thaw, true);
        console.shell.tell(Command::Resume)?;
        assert_eq!(console.shell.next()?, Input::GameEffectFailed);

        console.systemd.refuse(Request::Thaw, false);
        console.shell.tell(Command::Resume)?;
        console.settle()?;
        assert!(!console.systemd.is_frozen());
        Ok(())
    })
}

#[test]
fn a_game_that_cannot_be_stopped_can_be_killed() -> TestResult {
    let name = "a_game_that_cannot_be_stopped_can_be_killed";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        console.systemd.refuse(Request::Stop, true);
        console.shell.tell(Command::Stop)?;
        assert_eq!(console.shell.next()?, Input::GameStopFailed);
        console.settle()?;
        assert!(console.systemd.runs());

        console.shell.tell(Command::Kill)?;
        console.expect_played()?;
        console.expect_exit(Exit::Crashed(Termination::Signal(9)))?;
        assert!(!console.gives_save()?, "it may be half written");
        Ok(())
    })
}

#[test]
fn a_game_that_ends_while_it_is_paused_is_told_of() -> TestResult {
    let name = "a_game_that_ends_while_it_is_paused_is_told_of";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        console.pause()?;
        console.systemd.kill(9)?;
        console.expect_exit(Exit::Crashed(Termination::Signal(9)))?;
        assert!(!console.gives_save()?);
        console.shell.tell(Command::Resume)?;
        console.settle()?;
        console.play()
    })
}

#[test]
fn a_game_whose_state_is_lost_does_not_run_on_unseen() -> TestResult {
    let name = "a_game_whose_state_is_lost_does_not_run_on_unseen";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        console.systemd.lose()?;
        console.expect_played()?;
        assert_eq!(console.shell.next()?, Input::GameLost);
        assert!(!console.systemd.runs());
        assert!(!console.gives_save()?);
        Ok(())
    })
}

#[test]
fn a_paused_game_takes_its_settings_without_going_on() -> TestResult {
    let name = "a_paused_game_takes_its_settings_without_going_on";
    in_session(name, |console| {
        console.play()?;
        console.pause()?;
        console
            .shell
            .tell(Command::TellController(ControllerHints {
                marks: ButtonMarks::Nintendo,
                confirms_right: true,
            }))?;
        console.settle()?;
        assert_eq!(console.systemd.settings().confirm_button, "");
        console.shell.tell(Command::Resume)?;
        console.settle()?;
        let taken = console.systemd.settings();
        assert_eq!(taken.confirm_button, "right");
        assert!(taken.vibration);

        console.pause()?;
        let mut settings = Settings::default();
        settings.preferences.vibration = false;
        console.shell.tell(Command::StoreSettings(settings))?;
        assert_eq!(console.shell.next()?, Input::GameFrozen);
        assert!(!console.systemd.settings().vibration);
        assert!(console.systemd.is_frozen());
        assert!(console.systemd.is_paused());
        Ok(())
    })
}

#[test]
fn a_paused_game_that_is_stopped_writes_its_save() -> TestResult {
    in_session("a_paused_game_that_is_stopped_writes_its_save", |console| {
        console.play()?;
        console.save(b"start")?;
        console.pause()?;
        console.shell.tell(Command::Stop)?;
        console.expect_exit(Exit::Normal)?;
        assert!(console.gives_save()?);
        Ok(())
    })
}

#[test]
fn a_game_that_begins_to_end_cannot_be_paused() -> TestResult {
    in_session("a_game_that_begins_to_end_cannot_be_paused", |console| {
        console.play()?;
        console.save(b"start")?;
        console.systemd.begin_to_end()?;
        console.shell.wait_for(&Input::GameEnding)?;
        console.shell.tell(Command::Pause)?;
        assert_eq!(console.shell.next()?, Input::GameEffectFailed);
        assert!(!console.gives_save()?);
        console.systemd.end(0)?;
        console.expect_played()?;
        console.expect_exit(Exit::Normal)?;
        assert!(console.gives_save()?);
        Ok(())
    })
}

#[test]
fn a_shell_that_starts_again_finds_the_game_as_it_was() -> TestResult {
    let name = "a_shell_that_starts_again_finds_the_game_as_it_was";
    in_session(name, |console| {
        console.play()?;
        console.save(b"start")?;
        let console = console.restarted(|_| Ok(()))?;
        assert_eq!(console.shell.next()?, console.found(false)?);
        assert_eq!(console.shell.next()?, Input::SaveError(None));
        assert!(!console.gives_save()?);
        console.shell.tell(Command::Shown)?;
        console.pause()?;

        let console = console.restarted(|_| Ok(()))?;
        assert_eq!(console.shell.next()?, Input::GameFrozen);
        assert_eq!(console.shell.next()?, console.found(true)?);
        assert_eq!(console.shell.next()?, Input::SaveError(None));
        assert!(console.systemd.is_frozen());
        assert!(console.gives_save()?);
        assert_eq!(console.logind.inhibitors(), 1);
        console.shell.tell(Command::Resume)?;
        console.settle()?;
        assert!(console.systemd.settings().vibration);
        assert!(!console.gives_save()?);

        let console = console.restarted(|systemd| Ok(systemd.end(1)?))?;
        let exit = Exit::Crashed(Termination::Status(1));
        let ended = Input::EndedUnwatched { game: 0, exit };
        assert_eq!(console.shell.next()?, ended);
        assert_eq!(console.shell.next()?, Input::Recovered(None));
        assert_eq!(console.systemd.unit(), None);
        assert!(!console.gives_save()?);
        Ok(())
    })
}
