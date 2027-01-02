//! Drives the console with the gamepad alone, as a player would, waiting
//! for what the shell and the game host log before each next press.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use std::{fs, io, mem, thread};

use anyhow::{Context, Result, bail, ensure};
use bathynomos_test_save::RomCounts;

use crate::Machine;
use crate::controller::{Controller, Press};
use crate::journal::{Event, Journal};
use crate::recording::Recording;
use crate::rest::{self, Service};

const HOME_SHOWN: Event = shell("home shown");
const GAME_LAUNCHED: Event = shell("game launched");
/// The unit of the game is gone.
const GAME_ENDED: Event = shell("game ended");
const GAME_RESUMED: Event = shell("game resumed");
const SHELL_READY: Event = shell("ready");
/// The disks that may be erased, when the shell starts and each time one comes or goes.
const DISKS_LISTED: Event = shell("disks");
const GAMES_DRIVE_CONNECTED: Event = shell("drive for games connected");
const GAMES_DRIVE_GONE: Event = shell("drive for games disconnected");
const DRIVE_READ: Event = shell("USB drive read");
const PICTURE_SAVED: Event = shell("picture saved");
const PICTURES_COPIED: Event = Event {
    fields: &[("CAN_BE_REMOVED", "true")],
    ..shell("copy of the album finished")
};
const PICTURES_DELETED: Event = shell("pictures deleted");
const IMPORT_FINISHED: Event = shell("import finished");
const DAMAGED_GAME_REFUSED: Event = Event {
    fields: &[("REASON", "Damaged")],
    ..shell("a game was not imported")
};
const TWO_OF_THREE_IMPORTED: Event = Event {
    fields: &[("IMPORTED", "2"), ("FAILED", "1")],
    ..IMPORT_FINISHED
};
const BOTH_IMPORTED: Event = Event {
    fields: &[("IMPORTED", "2"), ("FAILED", "0")],
    ..IMPORT_FINISHED
};
const SAID_SLOW: Event = Event {
    fields: &[("SLOW", "true")],
    ..shell("whether the console keeps up is recorded")
};
const GAME_REMOVED: Event = shell("game removed");
const GAME_MOVED: Event = shell("game moved");
/// The other game is already there, and the package is as damaged as before.
const REMOVED_GAME_IMPORTED: Event = Event {
    fields: &[("IMPORTED", "1"), ("FAILED", "1")],
    ..IMPORT_FINISHED
};
const ONE_IMPORTED: Event = Event {
    fields: &[("IMPORTED", "1"), ("FAILED", "0")],
    ..IMPORT_FINISHED
};
const ENGINE_ADDED: Event = Event {
    fields: &[("PLAYER_ENGINES", "1")],
    ..shell("engines loaded")
};
/// The drive was read again, for the games of the engine that was added.
const GAME_OF_ENGINE_FOUND: Event = Event {
    fields: &[("GAMES", "1")],
    ..DRIVE_READ
};
const ENGINE_FILE_IMPORTED: Event = Event {
    fields: &[("FILES", "1")],
    ..shell("files imported for an engine")
};
const DEVICE_FOUND: Event = Event {
    fields: &[("DEVICES", "1")],
    ..shell("devices found")
};
const DIGITS_TO_COMPARE: Event = shell("digits to compare");
const DIGITS_ARE_THE_SAME: Event = shell("both players see the same digits");
const DEVICE_ADDED: Event = shell("device added");
const PLAYERS_LEARNT: Event = Event {
    fields: &[("PART", "Players")],
    ..shell("learnt from the home")
};
const SAVE_ARRIVED: Event = shell("a save arrived");
const SAVE_ASKED_ABOUT: Event = shell("a game waits for the player to choose its save");
const SAVE_CHOSEN: Event = shell("the player chose a save");
const DEVICE_AWAY: Event = shell("a device of the home no longer answers");
const GAME_TAKEN: Event = shell("another console takes a game");
const GAME_PROPOSED: Event = shell("a console sends a game");
const GAME_ARRIVED: Event = shell("a game that was asked for is here");
const ONE_GAME_WAITS: Event = Event {
    fields: &[("IMPORTED", "1"), ("UPDATED", "1"), ("FAILED", "0")],
    ..IMPORT_FINISHED
};
const SIGNED_IN: Event = shell("signed in to the service of achievements");
const LIST_FETCHED: Event = Event {
    fields: &[("GAMES", "1")],
    ..shell("the service of achievements answered")
};
const PICTURES_FETCHED: Event = Event {
    fields: &[("PICTURES", "2")],
    ..LIST_FETCHED
};
const UNLOCK_SENT: Event = Event {
    fields: &[("UNLOCKS", "1")],
    ..LIST_FETCHED
};
const ACHIEVEMENT_TOLD: Event = shell("achievement told");
const ACHIEVEMENTS_SHOWN: Event = Event {
    fields: &[("UNLOCKED", "1"), ("TOTAL", "2")],
    ..shell("achievements shown")
};
const INSTALLER_WAITS: Event = shell("an installer waits for an answer");
const INSTALLER_SHOWN: Event = shell("installer shown");
const GAME_INSTALLED: Event = shell("game installed");
const PROGRAM_INSTALLED: Event = shell("a program is installed");
const NEWER_LIST: Event = shell("a newer list of BathynomOS's apps is offered");
const CATALOGUE_OFFERED: Event = shell("a catalogue is offered");
const RECIPE_GIVEN: Event = shell("a catalogue gave a recipe");
const ENGINE_RECIPE_GIVEN: Event = shell("a catalogue gave the recipe of an engine");
const ENGINE_INSTALLED: Event = shell("a catalogue gave an engine");
const UPDATE_FOUND: Event = shell("an update is on the USB drive");
const UPDATE_ONLINE: Event = shell("an update is online");
const UPDATE_READY: Event = shell("the update is ready");
const INSTALLED: Event = shell("installed");
const ENVIRONMENT_PREPARED: Event = Engine::Windows.event("preparing the environment");
/// A display of 720 lines is offered, the least there is, since no driver tells the power of its
/// GPU.
const SMALL_DISPLAY_OFFERED: Event = Event {
    fields: &[("F_HEIGHT", "720")],
    ..Engine::Windows.event("size of display chosen")
};
/// The picture of a 3D game has the size of the console's, or twice that.
const FIRST_SIZE: Event = Event {
    fields: &[("F_SCALE", "1")],
    ..Engine::GameHost.event("level chosen")
};
const SECOND_SIZE: Event = Event {
    fields: &[("F_SCALE", "2")],
    ..FIRST_SIZE
};
const SIZE_LOWERED: Event = Event {
    fields: &[("F_SCALE", "1")],
    ..Engine::GameHost.event("level lowered in play")
};
const GOING_TO_SLEEP: Event = Event {
    fields: &[("PHASE", "Sleep"), ("UNDER_WAY", "true")],
    ..shell("logind prepares")
};
const AWAKE: Event = Event {
    fields: &[("PHASE", "Sleep"), ("UNDER_WAY", "false")],
    ..GOING_TO_SLEEP
};
const DISC_CHANGED: Event = Engine::GameHost.event("disc changed");

const UPDATE_BEING_WRITTEN: Event = Event {
    identifier: "bathynomos-vm-write-update",
    message: "update being written",
    fields: &[],
};

/// The unit of InputPlumber.
pub const INPUT_PLUMBER: &str = "inputplumber.service";

const SHELL: &str = "bathynomos-shell.service";

/// The content of the files of a folder, but not of those in its own folders.
fn files(folder: &Path) -> Result<BTreeSet<Vec<u8>>> {
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
        let path = entry?.path();
        if path.is_file() {
            files.insert(fs::read(&path).with_context(|| format!("reading {}", path.display()))?);
        }
    }
    Ok(files)
}

/// The USB drive holds a copy of each picture of the album, and is read-only again.
fn check_copies() -> Result<()> {
    let mounts = fs::read_to_string("/proc/self/mounts").context("reading the mounts")?;
    let drive = mounts.lines().find_map(|mount| {
        let (_, mount) = mount.split_once(' ')?;
        let (at, mount) = mount.split_once(' ')?;
        let (_, options) = mount.split_once(' ')?;
        (at.starts_with(READ_ONLY_MOUNTS) && options.starts_with("ro,")).then_some(at)
    });
    let drive = drive.context("no USB drive is mounted read-only")?;
    let pictures = files(Path::new(ALBUM))?;
    ensure!(
        pictures.len() == PICTURES,
        "the album holds {} different pictures",
        pictures.len()
    );
    ensure!(
        files(&Path::new(drive).join(COPIES))? == pictures,
        "the USB drive does not hold the pictures of the album"
    );
    Ok(())
}

/// The options of systemctl that select the player's service manager.
const PLAYER: [&str; 2] = ["--user", "--machine=bathynomos@.host"];

const INPUT_PLUMBER_GONE: Event =
    compositor("InputPlumber went away; controllers wait for it", &[]);
const GAMEPAD_GONE: Event = compositor("controller disconnected", &[]);
const GAMEPAD_REGISTERED: Event = compositor("controller registered", &[GAMEPAD_NAME]);

/// The charge of the battery that the kernel simulates, in percent.
const BATTERY_CHARGE: &str = "/sys/module/test_power/parameters/battery_capacity";
const BATTERY_ALARM_SET: Event = shell("alarm set for the battery");

const DISPLAY_CONNECTED: Event = compositor("display connected", &[]);
const DISPLAY_DISCONNECTED: Event = compositor("display disconnected", &[]);

/// The gamepad's input goes to the shell, or to the game. A press made earlier goes where
/// input went before.
const INPUT_TO_GAME: Event = compositor("intercept mode set", &[GAMEPAD_NAME, ("F_MODE", "1")]);
const INPUT_TO_SHELL: Event = compositor("intercept mode set", &[GAMEPAD_NAME, ("F_MODE", "3")]);

/// The compositor logs the name InputPlumber gives each controller; another one, such as a
/// handheld's own, may be there at the same time.
const GAMEPAD_NAME: (&str, &str) = ("F_NAME", "Microsoft X-Box 360 pad");

/// InputPlumber creates the controllers again in player order; presses made meanwhile are
/// lost.
const CONTROLLERS_REORDERED: Event = Event {
    identifier: "inputplumber",
    message: "Finished reordering target devices",
    fields: &[],
};

const FAILURE_SHOWN: Event = Event {
    identifier: "bathynomos-recovery",
    message: "failure screen shown",
    fields: &[],
};

/// The shell names its fields without the `F_` that the other programs put before theirs.
const fn shell(message: &'static str) -> Event {
    Event {
        identifier: "bathynomos-shell",
        message,
        fields: &[],
    }
}

const fn first_boot_step(fields: &'static [(&'static str, &'static str)]) -> Event {
    Event {
        fields,
        ..shell("first boot step")
    }
}

/// What runs the game.
#[derive(Clone, Copy)]
enum Engine {
    GameHost,
    Windows,
    Native,
    /// One that the player brought, which knows nothing of BathynomOS.
    Players,
}

impl Engine {
    const fn event(self, message: &'static str) -> Event {
        Event {
            identifier: match self {
                Self::GameHost => "bathynomos-emu",
                Self::Windows => "bathynomos-pc",
                Self::Native => "bathynomos-native",
                // The first program of its unit, which starts it.
                Self::Players => "catatonit",
            },
            message,
            fields: &[],
        }
    }

    /// What it logs once it is paused; one of the player is frozen, and tells nothing.
    const fn paused(self) -> Option<Event> {
        match self {
            Self::Players => None,
            _ => Some(self.event("paused")),
        }
    }

    /// The same, once it runs again.
    const fn resumed(self) -> Option<Event> {
        match self {
            Self::Players => None,
            _ => Some(self.event("resumed")),
        }
    }

    /// The game ended as the player asked, its save written.
    const fn closed(self) -> Event {
        match self {
            Self::GameHost => Event {
                fields: &[("F_EXIT", "Stopped")],
                ..self.event("save written; exiting")
            },
            Self::Windows | Self::Native => Event {
                fields: &[("F_EXIT", "Ended")],
                ..self.event("exiting")
            },
            Self::Players => self.event("exiting"),
        }
    }
}

const fn compositor(
    message: &'static str,
    fields: &'static [(&'static str, &'static str)],
) -> Event {
    Event {
        identifier: "bathynomos-compositor",
        message,
        fields,
    }
}

/// The steps of a new console's first boot, by the name the shell records each under once
/// it is done.
const FIRST_BOOT: [(&str, Event); 6] = [
    ("language", first_boot_step(&[("COMPLETED", "Language")])),
    (
        "controller",
        first_boot_step(&[("COMPLETED", "Controller")]),
    ),
    (
        "date-and-time",
        first_boot_step(&[("COMPLETED", "DateAndTime")]),
    ),
    (
        "interface-size",
        first_boot_step(&[("COMPLETED", "InterfaceSize")]),
    ),
    ("profile", first_boot_step(&[("COMPLETED", "Profile")])),
    ("games", first_boot_step(&[("COMPLETED", "Games")])),
];

/// What takes a player through each step.
type FirstBootPresses = [&'static [Press]; FIRST_BOOT.len()];

/// Changes nothing, from the focus each step starts with: A on the language, A twice to check
/// the controller and go on, down to Next under the clock's rows, A on the size, A on Next
/// under the profile, and A on Go to home, or on Import with games on a drive.
const KEEP_EVERYTHING: FirstBootPresses = [
    &[Press::A],
    &[Press::A, Press::A],
    &[Press::Down, Press::Down, Press::Down, Press::Down, Press::A],
    &[Press::A],
    &[Press::A],
    &[Press::A],
];

/// As `KEEP_EVERYTHING`, but chooses French, two after English, then the time of
/// Paris, whose region and city the lists start on in French, and hours counted to twelve.
const CHOOSE_FRENCH_AND_PARIS: FirstBootPresses = [
    &[Press::Down, Press::Down, Press::A],
    &[Press::A, Press::A],
    &[
        Press::A,
        Press::A,
        Press::A,
        Press::Down,
        Press::Down,
        Press::Down,
        Press::Right,
        Press::Down,
        Press::A,
    ],
    &[Press::A],
    &[Press::A],
    &[Press::A],
];

/// Where the system and the shell keep these choices.
const LOCALE: &str = "/etc/locale.conf";
const TIME_ZONE: &str = "/etc/localtime";
const SETTINGS: &str = "/var/lib/bathynomos/settings.toml";

/// Where the drives for games are mounted, and where the others are, which apps may read.
const GAMES_MOUNTS: &str = "/media/";
const READ_ONLY_MOUNTS: &str = "/run/media/";
/// The pictures that the player took, and the folder of a drive that their copies go to.
const ALBUM: &str = "/var/lib/bathynomos/album";
const COPIES: &str = "BathynomOS";
/// What the player takes in the album scenario.
const PICTURES: usize = 2;

/// The shell's record of the first boot.
const FIRST_BOOT_RECORD: &str = "/var/lib/bathynomos/first-boot.toml";

/// The saves of every profile.
const SAVES: &str = "/var/lib/bathynomos/saves";
/// Where the library keeps what a transfer downloads.
const TRANSFERS: &str = "/var/lib/bathynomos/library/transfers";

/// The network cards, among them those of a cable.
const NETWORK_CARDS: &str = "/sys/class/net";

/// Waits from power on.
const BOOT_TIMEOUT: Duration = Duration::from_secs(180);
/// Waits for a step the shell or the game host takes on a press.
const STEP_TIMEOUT: Duration = Duration::from_secs(60);
/// The console counts a minute before it sleeps on a battery almost empty.
const LOW_BATTERY_TIMEOUT: Duration = Duration::from_secs(120);
/// Waits until the games of a drive are imported, the installer of one run to its end.
const IMPORT_TIMEOUT: Duration = Duration::from_secs(300);
/// Waits until the first Windows game of a console is in front.
const WINDOWS_START_TIMEOUT: Duration = Duration::from_secs(300);
/// Waits until an update is written to the disk.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(180);
/// Waits until the system is copied to a disk.
const INSTALLATION_TIMEOUT: Duration = Duration::from_secs(300);

/// Longer than any transition of the shell, so that a picture shows a screen at rest.
const REST_TIME: Duration = Duration::from_secs(2);
/// The drive of a PlayStation takes some six seconds to start and to read what the game of two
/// discs shows; this leaves room for a slow machine.
const DISC_READ_TIME: Duration = Duration::from_secs(15);
/// The game of a Wii shows its picture once it has connected the Wii Remotes, after some four
/// seconds; this leaves room for a slow machine.
const CONSOLE_START_TIME: Duration = Duration::from_secs(10);
/// Longer than the play that `bathynomos-emu` takes to tell that the machine has power to spare, five
/// minutes, and that a start is too slow, two minutes, each by stretches of 15 seconds, the first
/// ten seconds left out. A tenth of the light stretches may miss frames, which happens on a busy
/// host: more of them allow for more. None may be late because of the drawing.
const LIGHT_PLAY: Duration = Duration::from_secs(480);
const LATE_PLAY: Duration = Duration::from_secs(165);
/// Characters of the name a profile starts with, "Profile <n>".
const DEFAULT_NAME_LENGTH: usize = 9;
/// Keys of the on-screen keyboard in QWERTY, by row and column from its top left corner.
const BACKSPACE: Key = (0, 10);
const E: Key = (1, 2);
const O: Key = (1, 8);
const Z: Key = (3, 2);
const DONE: Key = (4, 10);
/// The one that has the focus at first.
const G: Key = (2, 4);
/// "github.com", the address of the catalogue of the tests.
const CATALOGUE_ADDRESS: [Key; 10] = [
    G,
    (1, 7),
    (1, 4),
    (2, 5),
    (1, 6),
    (3, 6),
    (3, 10),
    (3, 4),
    O,
    (3, 8),
];

const A: Key = (2, 0);
const D: Key = (2, 2);
/// The account of `tests/online/achievements.py`.
const ACCOUNT_NAME: [Key; 3] = [A, D, A];
const ACCOUNT_PASSWORD: [Key; 3] = [A, D, D];

/// What the player calls the third of three consoles, and the keys that type it. It comes before
/// the name that the others keep, on the page that lists them by name.
pub const THIRD_CONSOLE: (&str, [Key; 3]) = ("ada", [A, D, A]);
/// More than the letters of the name that a console has at first.
const CONSOLE_NAME_LENGTH: usize = 12;

/// The places of the themes that the players choose, on the list that Settings opens on the first.
pub const CANYON: usize = 3;
pub const COAST: usize = 4;

/// Takes the pointer from the middle of the screen onto the button of `tests/windows/question.c`,
/// which starts at a fifteenth of the height of the screen from there and is ten times as wide:
/// the pointer crosses a little more than that height in a second.
const PUSH_TO_BUTTON: Duration = Duration::from_millis(250);

/// More than a list but that of the themes, a row or the tabs of the settings hold, so that as many presses
/// end on the last item.
const LIST_END: usize = 10;
/// Longer than the delay after which a new console turns its screens off.
const IDLE_TIME: Duration = Duration::from_secs(330);
/// Where the drives of several consoles tell each other how far they are.
const STEPS: &str = "/run/steps";
/// Waits for the drive of another console, which boots, pairs with a third one or plays
/// meanwhile.
const OTHER_CONSOLE_TIMEOUT: Duration = Duration::from_secs(600);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
/// The same for what a command tells.
const OTHERS_POLL_INTERVAL: Duration = Duration::from_secs(1);
/// A press this often keeps the screen of a console on.
const IN_USE_TIME: Duration = Duration::from_secs(60);

/// What a paused download has to stop, under the minute after which it stops by itself.
const DOWNLOAD_STOP_TIME: Duration = Duration::from_secs(20);

/// The displays, as the kernel shows them.
const CONNECTORS: &str = "/sys/class/drm";

/// Directory shared with the harness, which creates `captured-<name>` there once it has
/// taken the picture that `capture <name>` asked for.
pub const RESULTS_DIR: &str = "/run/bathynomosvm";
/// File that it creates there once a finger has touched what `touch <target>` asked for.
const TOUCHED: &str = "touched";

type Key = (u8, u8);

/// When a scene that no machine draws in time has been played enough.
pub enum SceneEnd {
    /// The picture is smaller, and the start is one that was too slow.
    Smaller,
    /// The start is one that was too slow.
    Late,
    /// The console says that it does not keep up.
    SaidSlow,
}

/// The presses from one row, or one column, to another.
fn steps(from: u8, to: u8, back: Press, on: Press) -> Vec<Press> {
    let press = if to < from { back } else { on };
    vec![press; from.abs_diff(to).into()]
}

pub struct Driver {
    machine: Machine,
    controller: Controller,
    journal: Journal,
    engine: Engine,
    /// See [`Self::take_answer_time`].
    answer_time: Duration,
    /// The end of what `answer_time` counts.
    answered: Instant,
}

impl Driver {
    /// Waits for the shell, plugs the gamepad in and waits until the shell can be driven
    /// with it, then goes through what is left of the first boot, to home. On a handheld,
    /// the gamepad must first have become the first player, before the built-in controller.
    pub fn start(machine: Machine) -> Result<Self> {
        Self::start_after(&[HOME_SHOWN], machine)
    }

    /// As `start`, with a USB drive in the console, which the shell has read for games: the
    /// first boot leads to Import.
    pub fn start_with_drive(machine: Machine) -> Result<Self> {
        Self::start_after(&[HOME_SHOWN, DRIVE_READ], machine)
    }

    /// As `start_with_drive`, for a player who chooses another language, time zone and time
    /// format than those of a new console.
    pub fn start_with_drive_and_choices(machine: Machine) -> Result<Self> {
        let mut driver = Self::plug_in_after(&[HOME_SHOWN, DRIVE_READ], machine)?;
        driver.complete_first_boot(CHOOSE_FRENCH_AND_PARIS)?;
        Ok(driver)
    }

    /// The choices of `start_with_drive_and_choices` outlived the restart of the console.
    pub fn check_choices() -> Result<()> {
        for (file, line) in [
            (LOCALE, "LANG=fr_FR.UTF-8"),
            (SETTINGS, "time-format = \"twelve\""),
        ] {
            let content = fs::read_to_string(file).with_context(|| format!("reading {file}"))?;
            if !content.lines().any(|other| other == line) {
                bail!("{file} does not hold `{line}`");
            }
        }
        let zone = fs::read_link(TIME_ZONE).with_context(|| format!("reading {TIME_ZONE}"))?;
        if !zone.ends_with("Europe/Paris") {
            bail!("the time zone is {}", zone.display());
        }
        Ok(())
    }

    /// As `start`, with a USB drive in the console, on which the shell has found an update.
    pub fn start_with_update(machine: Machine) -> Result<Self> {
        Self::start_after(&[HOME_SHOWN, UPDATE_FOUND], machine)
    }

    /// As `start`, once a save of another console has come.
    pub fn start_with_save(machine: Machine) -> Result<Self> {
        Self::start_after(&[HOME_SHOWN, SAVE_ARRIVED], machine)
    }

    fn start_after(events: &[Event], machine: Machine) -> Result<Self> {
        let mut driver = Self::plug_in_after(events, machine)?;
        driver.complete_first_boot(KEEP_EVERYTHING)?;
        Ok(driver)
    }

    /// As `start`, on the installation medium, up to its choice of the language, once the
    /// shell has found the disk of the console.
    pub fn start_installer(machine: Machine) -> Result<Self> {
        Self::plug_in_after(&[HOME_SHOWN, DISKS_LISTED], machine)
    }

    /// As `start`, on a console whose shell cannot start, up to the failure screen.
    pub fn start_on_failure(machine: Machine) -> Result<Self> {
        Self::plug_in_after(&[FAILURE_SHOWN], machine)
    }

    fn plug_in_after(events: &[Event], machine: Machine) -> Result<Self> {
        let mut journal = Journal::follow()?;
        journal.wait(events, machine.wait_time(BOOT_TIMEOUT))?;
        let mut driver = Self {
            machine,
            controller: Controller::connect()?,
            journal,
            engine: Engine::GameHost,
            answer_time: Duration::ZERO,
            answered: Instant::now(),
        };
        driver.wait(&[GAMEPAD_REGISTERED, INPUT_TO_SHELL])?;
        if machine.handheld {
            driver.wait(&[CONTROLLERS_REORDERED])?;
        }
        Ok(driver)
    }

    /// The gamepad, still plugged in.
    pub fn into_controller(self) -> Controller {
        self.controller
    }

    /// Whether an earlier boot went through the first steps of a new console.
    pub fn is_set_up() -> bool {
        Path::new(FIRST_BOOT_RECORD).exists()
    }

    fn complete_first_boot(&mut self, presses: FirstBootPresses) -> Result<()> {
        let record = match fs::read_to_string(FIRST_BOOT_RECORD) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            record => record.with_context(|| format!("reading {FIRST_BOOT_RECORD}"))?,
        };
        let done = FIRST_BOOT
            .iter()
            .position(|(name, _)| record.contains(&format!("\"{name}\"")))
            .map_or(0, |last| last + 1);
        for ((_, step), presses) in FIRST_BOOT.into_iter().zip(presses).skip(done) {
            self.press_all(presses)?;
            self.wait(&[step])?;
        }
        Ok(())
    }

    /// From the choice of the language, installs the system in French on the only disk of the
    /// console, with a picture of each screen on the way.
    pub fn install(&mut self) -> Result<()> {
        // French is two after English.
        self.press_all(&[Press::Down; 2])?;
        self.capture("installer-language")?;
        self.controller.press(Press::A)?;
        self.wait(&[first_boot_step(&[("COMPLETED", "Language")])])?;
        self.capture("installer-disk")?;
        // Install, which has the focus, then the button of the dialog that erases.
        self.press_all(&[Press::A, Press::Right])?;
        self.capture("installer-dialog")?;
        self.controller.press(Press::A)?;
        self.capture("installer-writing")?;
        println!("waiting for: {}", INSTALLED.message);
        self.journal
            .wait(&[INSTALLED], self.machine.wait_time(INSTALLATION_TIMEOUT))?;
        self.capture("installer-done")
    }

    /// Restarts the console, as turning it off, then on again would.
    pub fn restart(&self) -> Result<()> {
        systemctl(&[], &["reboot"])
    }

    /// A on the first game of home's row, which has the focus when home first shows.
    pub fn launch_first_game(&mut self) -> Result<()> {
        self.controller.press(Press::A)?;
        self.wait(&[GAME_LAUNCHED, INPUT_TO_GAME])?;
        println!("game launched");
        Ok(())
    }

    /// As `launch_first_game`, for the game `tiles` to the right of it. A game that has just
    /// been closed comes first on home.
    pub fn launch_game_after(&mut self, tiles: usize) -> Result<()> {
        self.focus_after(tiles)?;
        self.launch_first_game()
    }

    /// From the first tile of home, once a game has been closed, goes to that `tiles` to the right.
    pub fn focus_after(&mut self, tiles: usize) -> Result<()> {
        // The shell stores the time played, by which home orders the games.
        self.rest();
        for _ in 0..tiles {
            self.controller.press(Press::Right)?;
        }
        Ok(())
    }

    /// As `launch_first_game`, for a Windows game, the first of the console: the environment
    /// it needs is prepared first.
    pub fn launch_first_windows_game(&mut self) -> Result<()> {
        self.engine = Engine::Windows;
        self.controller.press(Press::A)?;
        self.journal.wait(
            &[GAME_LAUNCHED, INPUT_TO_GAME, SMALL_DISPLAY_OFFERED],
            self.machine.wait_time(WINDOWS_START_TIMEOUT),
        )?;
        println!("Windows game launched");
        Ok(())
    }

    /// As `launch_first_game`, for a Windows game, whose environment is there from an earlier
    /// start.
    pub fn launch_windows_game_again(&mut self) -> Result<()> {
        self.engine = Engine::Windows;
        self.controller.press(Press::A)?;
        self.wait_without(
            &[GAME_LAUNCHED, INPUT_TO_GAME, SMALL_DISPLAY_OFFERED],
            &[ENVIRONMENT_PREPARED],
        )?;
        println!("Windows game launched again");
        Ok(())
    }

    /// From Import, which the first boot opens when a USB drive holds games, imports every
    /// one of them, with a picture of each screen on the way, and goes to home, where the
    /// first of them has the focus.
    pub fn import_games(&mut self) -> Result<()> {
        self.import(&[], &[IMPORT_FINISHED])?;
        self.capture("home-imported")
    }

    /// As `import_games`, with two games on the drive and a package that proves damaged once it is
    /// copied, which the console refuses.
    pub fn import_beside_a_damaged_game(&mut self) -> Result<()> {
        self.import(&[], &[DAMAGED_GAME_REFUSED, TWO_OF_THREE_IMPORTED])?;
        self.capture("home-imported")
    }

    /// As `import_games`, from the page "Add", which Import goes back to.
    pub fn import_games_from_add(&mut self) -> Result<()> {
        self.import(&[], &[IMPORT_FINISHED])?;
        self.controller.press(Press::Home)?;
        self.capture("home-imported")
    }

    /// From home, removes the game in focus, then imports it again from the USB drive, which
    /// stayed plugged in and is read again.
    pub fn remove_and_import_again(&mut self) -> Result<()> {
        self.ask_to_remove()?;
        self.capture("game-to-remove")?;
        self.controller.press(Press::A)?;
        self.wait(&[GAME_REMOVED, DRIVE_READ])?;
        // Add is under the recent row, and its page has the focus on the USB drive.
        self.press_all(&[Press::Down, Press::A, Press::A])?;
        self.capture("import-again")?;
        self.controller.press(Press::A)?;
        println!("waiting for: {}", REMOVED_GAME_IMPORTED.message);
        self.journal.wait(
            &[REMOVED_GAME_IMPORTED],
            self.machine.wait_time(IMPORT_TIMEOUT),
        )?;
        self.press_all(&[Press::A, Press::Home])
    }

    /// As `import_games`, with two games and a patch of the first on the drive. The patch goes
    /// into its game, and the other game, which asks a question before it installs, waits for
    /// the player in the downloads.
    pub fn import_beside_a_game_that_asks(&mut self) -> Result<()> {
        self.import(&[], &[INSTALLER_WAITS, ONE_GAME_WAITS])?;
        self.capture("home-imported")
    }

    /// From home, opens what the game that waits in the downloads asks, types the word it wants
    /// with the on-screen keyboard and clicks its button with the pointer, which installs it.
    /// The first game imported keeps the focus, behind it.
    pub fn answer_the_game_that_asks(&mut self) -> Result<()> {
        // Add is under the recent row, and Downloads over the drive, its first row.
        self.press_all(&[Press::Down, Press::A, Press::Up, Press::A])?;
        self.capture("downloads")?;
        // A on the game that waits, the first entry, offers its questions, with the focus on Cancel.
        self.controller.press(Press::A)?;
        self.capture("question-offered")?;
        self.press_all(&[Press::Right, Press::A])?;
        println!("waiting for: {}", INSTALLER_SHOWN.message);
        self.journal
            .wait(&[INSTALLER_SHOWN, INPUT_TO_GAME], WINDOWS_START_TIMEOUT)?;
        self.capture("question")?;
        // Over the entry that stops the installer, Downloads, Sleep and Power.
        self.open_keyboard(4)?;
        self.capture("question-keyboard")?;
        // From G, on the row of A and S: G, A, S.
        self.controller.press(Press::A)?;
        self.press_all(&[Press::Left; 4])?;
        self.press_all(&[Press::A, Press::Right, Press::A, Press::B])?;
        self.wait(&[INPUT_TO_GAME])?;
        self.capture("question-answered")?;
        self.controller.push_right(PUSH_TO_BUTTON)?;
        self.controller.press(Press::A)?;
        println!("waiting for: {}", GAME_INSTALLED.message);
        self.journal
            .wait(&[GAME_INSTALLED, INPUT_TO_SHELL], IMPORT_TIMEOUT)?;
        self.capture("home-answered")
    }

    /// From home, opens the dialog that removes the game in focus, on the button that does.
    fn ask_to_remove(&mut self) -> Result<()> {
        // Remove is the last action of the game's page, and the dialog has the focus on Cancel.
        self.controller.press(Press::Menu)?;
        self.press_all(&[Press::Right; LIST_END])?;
        self.press_all(&[Press::A, Press::Right])
    }

    /// As `import_games`, with two games on the drive, the second of which the console cannot run:
    /// it is not chosen until the player does.
    pub fn import_with_a_refused_game(&mut self) -> Result<()> {
        // The games are under the button.
        let choose = [Press::Down, Press::Down, Press::A, Press::Up, Press::Up];
        self.import(&choose, &[BOTH_IMPORTED])?;
        self.capture("home-imported")
    }

    /// From the first tile of home, tries to start the second game, which the console cannot run,
    /// and goes back to the first.
    pub fn refuse_second_game(&mut self) -> Result<()> {
        self.press_all(&[Press::Right, Press::A])?;
        self.capture("refused")?;
        self.journal
            .refuse(&[GAME_LAUNCHED])
            .context("a game that the console cannot run was started")?;
        self.controller.press(Press::Left)
    }

    /// As `launch_first_game`, for a 3D game drawn at its console's size.
    pub fn launch_at_first_size(&mut self) -> Result<()> {
        self.launch_at(FIRST_SIZE)
    }

    /// As `launch_first_game`, for a 3D game drawn at twice its console's size.
    pub fn launch_at_second_size(&mut self) -> Result<()> {
        self.launch_at(SECOND_SIZE)
    }

    fn launch_at(&mut self, size: Event) -> Result<()> {
        self.controller.press(Press::A)?;
        self.wait(&[GAME_LAUNCHED, INPUT_TO_GAME, size])
    }

    /// Lets the 3D game run for as long as its picture takes to be larger at the next start.
    pub fn play_a_light_scene(&self) {
        println!("a light scene for {}s", LIGHT_PLAY.as_secs());
        thread::sleep(LIGHT_PLAY);
    }

    /// Holds the button with which the 3D game draws far more, until `end`.
    pub fn play_too_heavy_a_scene(&mut self, end: SceneEnd) -> Result<()> {
        println!("a scene that is too heavy");
        self.controller.set(Press::Y, true)?;
        match end {
            SceneEnd::Smaller => {
                self.wait(&[SIZE_LOWERED])?;
                thread::sleep(LATE_PLAY);
            }
            SceneEnd::Late => thread::sleep(LATE_PLAY),
            SceneEnd::SaidSlow => {
                println!("waiting for: {}", SAID_SLOW.message);
                self.journal.wait(
                    &[SAID_SLOW],
                    LATE_PLAY + self.machine.wait_time(STEP_TIMEOUT),
                )?;
            }
        }
        self.controller.set(Press::Y, false)
    }

    /// From home, takes a picture of the page of the focused game under `name`.
    pub fn capture_game_page(&mut self, name: &str) -> Result<()> {
        self.controller.press(Press::Menu)?;
        self.capture(name)?;
        self.controller.press(Press::B)
    }

    fn import(&mut self, choose: &[Press], finished: &[Event]) -> Result<()> {
        self.copy_games(choose, finished)?;
        // OK.
        self.controller.press(Press::A)
    }

    /// From the choice of the games of Import to the one that tells what became of them.
    fn copy_games(&mut self, choose: &[Press], finished: &[Event]) -> Result<()> {
        self.capture("import")?;
        // Every new game that the console runs is chosen, and the button that imports them has the
        // focus.
        self.press_all(choose)?;
        self.controller.press(Press::A)?;
        let messages: Vec<&str> = finished.iter().map(|event| event.message).collect();
        println!("waiting for: {}", messages.join(", "));
        self.journal
            .wait(finished, self.machine.wait_time(IMPORT_TIMEOUT))?;
        self.capture("import-done")
    }

    /// From Import, which the first boot opens, has the harness plug a second drive in, has the
    /// console prepare it for games from Settings, and opens Import from the page "Add".
    pub fn prepare_games_drive(&mut self) -> Result<()> {
        println!("plug the drive for games in");
        self.wait(&[DISKS_LISTED])?;
        self.controller.press(Press::Home)?;
        self.open_settings()?;
        // Storage is before Region and System; the disks are its last rows, the new one the last.
        self.press_all(&[Press::L1, Press::L1])?;
        self.press_all(&[Press::Down; LIST_END])?;
        // The dialog has the focus on Cancel.
        self.press_all(&[Press::A, Press::Right])?;
        self.capture("drive-to-erase")?;
        self.controller.press(Press::A)?;
        self.wait(&[GAMES_DRIVE_CONNECTED])?;
        self.capture("drive-ready")?;
        // Album, then Add, are left of Settings, which has the focus again under the recent row,
        // and the page "Add" has the focus on the USB drive.
        self.press_all(&[Press::Home, Press::Down, Press::Left, Press::Left])?;
        self.press_all(&[Press::A, Press::A])
    }

    /// The drive for games is mounted apart from the drives that an app may read, and is the only
    /// one that can be written to.
    pub fn check_mounts() -> Result<()> {
        let mounts = fs::read_to_string("/proc/self/mounts").context("reading the mounts")?;
        let (mut for_games, mut read_only) = (0, 0);
        for mount in mounts.lines() {
            let [_, at, _, options, ..] = mount.split(' ').collect::<Vec<_>>()[..] else {
                bail!("`{mount}` is not a mount");
            };
            let is_written = options.split(',').any(|option| option == "rw");
            if at.starts_with(GAMES_MOUNTS) && is_written {
                for_games += 1;
            } else if at.starts_with(READ_ONLY_MOUNTS) && !is_written {
                read_only += 1;
            } else if at.starts_with(GAMES_MOUNTS) || at.starts_with(READ_ONLY_MOUNTS) {
                bail!("`{mount}` is mounted in the wrong place");
            }
        }
        if (for_games, read_only) != (1, 1) {
            bail!("{for_games} drives for games and {read_only} others are mounted");
        }
        Ok(())
    }

    /// From the game, which goes on, takes a picture with HOME and R1, then one with quick access.
    pub fn take_pictures(&mut self) -> Result<()> {
        self.controller.press_with(Press::Home, Press::R1)?;
        self.wait(&[PICTURE_SAVED])?;
        self.rest();
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        // Over Close game, Sleep and Power, the last entries.
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::Up, Press::Up, Press::Up])?;
        self.capture("picture-to-take")?;
        self.controller.press(Press::A)?;
        self.wait(&[PICTURE_SAVED])?;
        self.controller.press(Press::B)?;
        self.wait(&[INPUT_TO_GAME])
    }

    /// From home, finds in the album the pictures taken before the console restarted, looks at
    /// one, copies them all to the USB drive, then deletes them, and goes back to the recent row.
    pub fn empty_the_album(&mut self) -> Result<()> {
        // Album is beside Add, under the recent row.
        self.press_all(&[Press::Down, Press::Right, Press::A])?;
        self.capture("album")?;
        // A hides the title and the buttons, which come with the picture.
        self.press_all(&[Press::A, Press::A])?;
        self.capture("picture-alone")?;
        self.press_all(&[Press::B, Press::Y, Press::A, Press::Right, Press::A])?;
        self.capture("pictures-selected")?;
        self.press_all(&[Press::Menu, Press::A])?;
        self.wait(&[PICTURES_COPIED])?;
        self.capture("pictures-copied")?;
        check_copies()?;
        self.press_all(&[Press::A, Press::Y, Press::A, Press::Left, Press::A])?;
        // Delete is under Copy, and the dialog has the focus on Cancel.
        self.press_all(&[Press::Menu, Press::Down, Press::A, Press::Right])?;
        self.capture("pictures-to-delete")?;
        self.controller.press(Press::A)?;
        self.wait(&[PICTURES_DELETED])?;
        ensure!(
            files(Path::new(ALBUM))?.is_empty(),
            "the album is not empty"
        );
        self.capture("album-empty")?;
        self.press_all(&[Press::B, Press::Up])
    }

    /// Has the harness unplug the drive of the game being played, and waits for home.
    pub fn unplug_games_drive(&mut self) -> Result<()> {
        println!("unplug the drive for games");
        self.wait(&[GAME_ENDED, HOME_SHOWN, INPUT_TO_SHELL])?;
        self.capture("home-without-drive")
    }

    /// A on the first game of home's row, whose drive is away: the console asks for it.
    pub fn choose_game_without_its_drive(&mut self) -> Result<()> {
        self.controller.press(Press::A)?;
        self.capture("drive-asked-for")
    }

    /// Has the harness plug the drive for games in, and waits until its games can be played.
    pub fn plug_games_drive_in(&mut self) -> Result<()> {
        println!("plug the drive for games in");
        self.wait(&[GAMES_DRIVE_CONNECTED])
    }

    /// Moves the first game of home's row from its drive to the console, and has the harness
    /// unplug the drive.
    pub fn move_first_game_to_the_console(&mut self) -> Result<()> {
        // Move is before Remove, the last on the line of the page.
        self.controller.press(Press::Menu)?;
        self.press_all(&[Press::Right; LIST_END])?;
        self.controller.press(Press::Left)?;
        self.capture("game-to-move")?;
        self.controller.press(Press::A)?;
        self.wait(&[GAME_MOVED])?;
        println!("unplug the drive for games");
        self.wait(&[GAMES_DRIVE_GONE])
    }

    /// From the home of a console without games, installs the program of the one recipe of the
    /// USB drive, with a picture of each screen on the way, and goes back to home, where it has
    /// the focus.
    pub fn install_program(&mut self) -> Result<()> {
        self.engine = Engine::Native;
        // Add is under the recent row, where the drive has the focus, and the recipe that of Import.
        self.press_all(&[Press::Down, Press::A, Press::A])?;
        self.capture("recipes")?;
        self.controller.press(Press::A)?;
        self.install_from_its_page(2)
    }

    /// As `install_program`, for the one app that BathynomOS offers, once its newer list came from
    /// the server.
    pub fn install_bathynomos_app(&mut self) -> Result<()> {
        self.engine = Engine::Native;
        // BathynomOS's own apps are under the USB drive and the games of the other consoles.
        self.press_all(&[Press::Down, Press::A, Press::Down, Press::Down, Press::A])?;
        self.wait(&[NEWER_LIST])?;
        self.capture("bathynomos-apps")?;
        self.controller.press(Press::A)?;
        self.install_from_its_page(2)
    }

    /// As `install_program`, for the one app of the catalogue whose address is the only thing on
    /// the USB drive, once the player added that. Its address is typed first, and what is found
    /// there is not added. The download of the app, of which the server holds some back, is
    /// paused and resumed, and left going.
    pub fn install_from_a_catalogue(&mut self) -> Result<()> {
        self.engine = Engine::Native;
        self.press_all(&[Press::Down, Press::A, Press::A])?;
        self.capture("catalogue-on-a-drive")?;
        // The list of the catalogues has it too, with the focus, over the row that adds another.
        self.press_all(&[Press::A, Press::Down, Press::A])?;
        self.type_keys(&CATALOGUE_ADDRESS)?;
        self.capture("catalogue-address")?;
        self.controller.press(Press::Menu)?;
        self.wait(&[CATALOGUE_OFFERED])?;
        // The shell leaves A alone for a moment once a dialog changes by itself.
        self.rest();
        self.press_all(&[Press::B, Press::Up, Press::A])?;
        self.wait(&[CATALOGUE_OFFERED])?;
        self.capture("add-catalogue")?;
        // Cancel has the focus.
        self.press_all(&[Press::Right, Press::A, Press::A])?;
        self.capture("catalogue")?;
        self.controller.press(Press::A)?;
        self.wait(&[RECIPE_GIVEN])?;
        self.capture("recipe")?;
        self.controller.press(Press::A)?;
        let part = self.wait_for_a_part(0)?;
        // The page of the catalogue, the list, the drive and Add.
        self.press_all(&[Press::B; 4])?;
        // Add, then the downloads, which have the focus while one goes on.
        self.press_all(&[Press::A, Press::A])?;
        ensure!(is_downloading()?, "no program downloads");
        // Pause, on the one download.
        self.controller.press(Press::A)?;
        self.wait_for_the_download_to_stop()?;
        self.capture("download-paused")?;
        // Resume.
        self.controller.press(Press::A)?;
        self.wait_for_a_part(part)?;
        Ok(())
    }

    /// As `start`, on a console that restarted during a download, up to the app it was of being
    /// installed without a press, which may come before home does anything else.
    pub fn start_with_installation(machine: Machine) -> Result<Self> {
        let mut driver = Self::start_after(&[HOME_SHOWN, PROGRAM_INSTALLED], machine)?;
        driver.engine = Engine::Native;
        driver.capture("home-installed")?;
        Ok(driver)
    }

    /// Waits until no program downloads, well before one would give up a silent server.
    fn wait_for_the_download_to_stop(&self) -> Result<()> {
        let deadline = Instant::now() + DOWNLOAD_STOP_TIME;
        while is_downloading()? {
            if Instant::now() >= deadline {
                bail!("the download goes on {DOWNLOAD_STOP_TIME:?} after it was paused");
            }
            thread::sleep(POLL_INTERVAL);
        }
        Ok(())
    }

    /// Waits until the one download holds more than `bytes` and grows no more, as where the
    /// server holds the rest back, and returns what it holds.
    fn wait_for_a_part(&self, bytes: u64) -> Result<u64> {
        let deadline = Instant::now() + self.machine.wait_time(STEP_TIMEOUT);
        let mut held = 0;
        loop {
            self.rest();
            let now = downloaded()?;
            if now > bytes && now == held {
                println!("{now} bytes are downloaded");
                return Ok(now);
            }
            if Instant::now() >= deadline {
                bail!("the download stayed at {now} bytes");
            }
            held = now;
        }
    }

    /// From the page of a recipe, installs its program and goes back to home, `depth` pages
    /// below.
    fn install_from_its_page(&mut self, depth: usize) -> Result<()> {
        self.capture("recipe")?;
        // Install has the focus, with the one file of a drive that can be the player's.
        self.install_recipe(&[Press::A], depth)?;
        self.capture("home-installed")
    }

    /// From a recipe, whose Install has the focus, installs its program with the presses `confirm`
    /// and goes back to home, `depth` pages below.
    fn install_recipe(&mut self, confirm: &[Press], depth: usize) -> Result<()> {
        self.press_all(confirm)?;
        self.wait_up_to(IMPORT_TIMEOUT, &[PROGRAM_INSTALLED], &[])?;
        self.press_all(&vec![Press::B; depth])?;
        self.controller.press(Press::Up)
    }

    /// From home, installs the app of the one recipe of the USB drive, which holds games too, and
    /// goes back to home, where it has the focus.
    pub fn install_app(&mut self) -> Result<()> {
        self.install_app_with(&[Press::A])
    }

    /// Does as [`Self::install_app`] with an app that has been removed. Its data was kept, which a
    /// dialog says, with the focus on Cancel.
    pub fn install_app_again(&mut self) -> Result<()> {
        self.install_app_with(&[Press::A, Press::Right, Press::A])
    }

    fn install_app_with(&mut self, confirm: &[Press]) -> Result<()> {
        // Add is under the recent row, where the drive has the focus. The recipe is under the
        // games.
        self.press_all(&[Press::Down, Press::A, Press::A])?;
        self.rest();
        self.press_all(&[Press::Down; LIST_END])?;
        self.controller.press(Press::A)?;
        self.rest();
        self.install_recipe(confirm, 2)?;
        // The app came first, and the focus stayed on the tile where it was.
        self.press_all(&[Press::Left; LIST_END])
    }

    /// From home, removes the program in focus, whose recipe the USB drive holds.
    pub fn remove_program(&mut self) -> Result<()> {
        self.ask_to_remove()?;
        self.controller.press(Press::A)?;
        self.wait(&[GAME_REMOVED, DRIVE_READ])
    }

    /// As `launch_first_game`, for an app.
    pub fn launch_first_app(&mut self) -> Result<()> {
        self.engine = Engine::Native;
        self.launch_first_game()
    }

    /// As `launch_game_after`, on a console that also has apps.
    pub fn launch_emulated_game_after(&mut self, tiles: usize) -> Result<()> {
        self.engine = Engine::GameHost;
        self.launch_game_after(tiles)
    }

    /// From the game, puts the console to sleep from quick access, and waits until it woke up and
    /// the game goes on.
    pub fn sleep_during_play(&mut self) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        self.choose_sleep()?;
        self.wait_for_the_game()
    }

    /// As `sleep_during_play`, from home and back to it.
    pub fn sleep_on_home(&mut self) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.rest();
        self.choose_sleep()?;
        self.rest();
        Ok(())
    }

    fn choose_sleep(&mut self) -> Result<()> {
        // Over Power, the last entry.
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::Up, Press::A])?;
        self.wait(&[GOING_TO_SLEEP])?;
        // How long the machine sleeps is no answer of the console.
        let answer_time = self.answer_time;
        self.wait(&[AWAKE])?;
        self.answer_time = answer_time;
        Ok(())
    }

    /// Leaves the console alone on home until its screens are off, and lights them again.
    pub fn leave_alone(&mut self) -> Result<()> {
        println!("left alone for {}s", IDLE_TIME.as_secs());
        thread::sleep(IDLE_TIME);
        check_screens(false)?;
        // The console swallows the press that lights its screens.
        self.controller.press(Press::B)?;
        self.rest();
        check_screens(true)
    }

    /// From the home of a console without games, turns on developer mode in Settings, and adds the
    /// one engine of the USB drive, up to the list that it was on.
    pub fn add_engine(&mut self) -> Result<()> {
        self.engine = Engine::Players;
        self.find_engines()?;
        self.capture("engine-found")?;
        self.press_all(&[Press::A, Press::Right, Press::A])?;
        self.wait(&[ENGINE_ADDED, GAME_OF_ENGINE_FOUND])?;
        self.capture("engine-added")
    }

    /// From home, turns on developer mode in Settings, and opens the page that adds an engine.
    fn find_engines(&mut self) -> Result<()> {
        self.open_settings()?;
        // Over Factory reset, the last row, as long as the mode is off: Engines comes between.
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::Up, Press::A])?;
        self.capture("developer-mode")?;
        // Turn on, right of Cancel, then Engines, the row under developer mode, and its first
        // row, which adds one.
        self.press_all(&[Press::Right, Press::A, Press::Down, Press::A, Press::A])
    }

    /// From home, turns on developer mode, adds the engine that the one catalogue lists, and goes
    /// back to the first tile of home.
    pub fn add_engine_of_the_catalogue(&mut self) -> Result<()> {
        self.find_engines()?;
        self.capture("engine-listed")?;
        self.controller.press(Press::A)?;
        self.wait(&[ENGINE_RECIPE_GIVEN])?;
        self.capture("add-engine")?;
        self.press_all(&[Press::Right, Press::A])?;
        self.wait_up_to(IMPORT_TIMEOUT, &[ENGINE_INSTALLED], &[])?;
        self.capture("engine-added")?;
        // The engines, the rows of Settings, then home, on Settings.
        self.press_all(&[Press::B; 3])?;
        self.controller.press(Press::Up)
    }

    /// From there, imports for the engine the last file of the USB drive, and goes back to home.
    pub fn import_engine_file(&mut self) -> Result<()> {
        // The engine is under the row that adds one, and importing files is the first row of its
        // page.
        self.press_all(&[Press::B, Press::Down, Press::A, Press::A])?;
        self.capture("engine-files")?;
        self.press_all(&[Press::Down; LIST_END])?;
        self.controller.press(Press::A)?;
        self.press_all(&[Press::Up; LIST_END])?;
        self.controller.press(Press::A)?;
        self.wait(&[ENGINE_FILE_IMPORTED])?;
        self.capture("engine-file-imported")?;
        // The page of the engine, the engines, the rows of Settings, then home.
        self.press_all(&[Press::B; 4])
    }

    /// From home, with the focus on Settings, imports the one game of the USB drive, and goes back
    /// to home, where it has the focus.
    pub fn import_game_of_engine(&mut self) -> Result<()> {
        // Album, then Add, are left of Settings, and the drive is the one row of Add.
        self.press_all(&[Press::Left, Press::Left, Press::A, Press::A])?;
        self.copy_games(&[], &[ONE_IMPORTED])?;
        // OK, then from Add to home, which now shows the game.
        self.press_all(&[Press::A, Press::B])?;
        self.capture("home-imported")
    }

    /// Replays `recording` over and over for `length`, then to its end.
    pub fn play(&mut self, recording: &Recording, length: Duration) -> Result<()> {
        let end = Instant::now() + length;
        while Instant::now() < end {
            self.controller.replay(recording)?;
        }
        println!("played for {}s", length.as_secs());
        Ok(())
    }

    /// Checks that the console leaves the processor and the memory to the game in front.
    pub fn check_rest(&self) -> Result<()> {
        self.rest();
        rest::check(&[
            Service {
                name: SHELL,
                manager: &PLAYER,
            },
            Service {
                name: INPUT_PLUMBER,
                manager: &[],
            },
        ])?;
        rest::check_memory()
    }

    /// From the game to home with a press of HOME, and back with A on its tile.
    pub fn round_trip(&mut self) -> Result<()> {
        self.pause_game()
            .context("a press of HOME did not show home; a slow machine can make it a hold")?;
        self.resume_game()?;
        println!("HOME left the game and A came back to it");
        Ok(())
    }

    /// From the game to the menu, which a hold of HOME opens over it, to home with a press of
    /// HOME, and back with A, with a picture of each screen on the way.
    pub fn round_trip_with_pictures(&mut self) -> Result<()> {
        self.capture("game")?;
        self.controller.hold(Press::Home)?;
        self.wait_without(&[INPUT_TO_SHELL], self.engine.paused().as_slice())
            .context("the menu did not open over the running game")?;
        self.capture("quick-access")?;
        self.journal
            .refuse(self.engine.paused().as_slice())
            .context("the game stopped under the menu")?;
        self.controller.press(Press::Home)?;
        self.wait_with(&[HOME_SHOWN], self.engine.paused())?;
        self.capture("home")?;
        // The suspended game has the focus when home shows.
        self.controller.press(Press::A)?;
        self.wait_for_the_game()
    }

    /// From the game to home, with Close game of quick access, whose dialog has the focus on
    /// Cancel.
    pub fn close_game(&mut self) -> Result<()> {
        self.close_game_until(&[])
    }

    /// As `close_game`, for a game that unlocked an achievement, until the service has it. The
    /// console sends it as soon as home is in front, while the game still ends.
    pub fn close_game_with_an_unlock(&mut self) -> Result<()> {
        self.close_game_until(&[UNLOCK_SENT])
    }

    fn close_game_until(&mut self, events: &[Event]) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        // Over Sleep and Power, the last two entries.
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::Up, Press::Up, Press::A, Press::Right, Press::A])?;
        let closed = [self.engine.closed(), GAME_ENDED, HOME_SHOWN];
        self.wait(&[&closed, events].concat())?;
        println!("game closed");
        Ok(())
    }

    /// From the game to home, where it stays paused.
    pub fn pause_game(&mut self) -> Result<()> {
        self.controller.press(Press::Home)?;
        self.wait_for_home()
    }

    /// From home, back to the paused game.
    pub fn resume_game(&mut self) -> Result<()> {
        self.controller.press(Press::A)?;
        self.wait_for_the_game()
    }

    /// From the program, types the letter that has the focus, G, and Enter with the on-screen
    /// keyboard of quick access, and closes the keyboard.
    pub fn type_into_the_program(&mut self) -> Result<()> {
        // Over the entry that ends the program, Sleep and Power.
        self.open_keyboard(3)?;
        self.capture("program-keyboard")?;
        self.press_all(&[Press::A, Press::Menu, Press::B])?;
        self.wait(&[INPUT_TO_GAME])
    }

    /// From the program in front, opens the on-screen keyboard over it, from its entry in quick
    /// access, which has `under` others below.
    fn open_keyboard(&mut self, under: usize) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&vec![Press::Up; under])?;
        self.controller.press(Press::A)
    }

    /// From a game on the television, chooses Both in the menu's Screen row, which is under
    /// the volume, and goes back to the game, which applies the choice.
    pub fn use_both_displays(&mut self) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        // From External, past This screen.
        self.press_all(&[Press::Down, Press::Right, Press::Right])?;
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_GAME])
    }

    /// From a game of two screens, makes them trade places, with quick access.
    pub fn swap_screens(&mut self) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        // Over Close game, Sleep and Power, the last three entries.
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::Up, Press::Up, Press::Up, Press::A])?;
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_GAME])
    }

    /// From the game of two discs on its first one, puts the second in the drive, from
    /// Change disc of quick access, which is under the volume and Take a picture.
    pub fn change_to_second_disc(&mut self) -> Result<()> {
        self.controller.hold(Press::Home)?;
        self.wait(&[INPUT_TO_SHELL])?;
        // The disc in the drive has the focus.
        self.press_all(&[Press::Down, Press::Down, Press::A, Press::Down])?;
        self.capture("disc-menu")?;
        self.controller.press(Press::A)?;
        self.wait(&[INPUT_TO_GAME, DISC_CHANGED])
    }

    /// Tells the drives of the other consoles that this one is at `step`.
    pub fn reach(step: &str) -> Result<()> {
        println!("reached: {step}");
        let path = Path::new(STEPS).join(step);
        fs::write(&path, "").with_context(|| format!("writing {}", path.display()))
    }

    /// Whether the drive of another console, or the harness, is at `step`.
    pub fn is_reached(step: &str) -> bool {
        Path::new(STEPS).join(step).exists()
    }

    /// Waits on home for what others do. The console does not turn its screen off, nor sleep, as
    /// it does when nobody uses it.
    pub fn wait_at_home_until(
        &mut self,
        what: &str,
        mut is_so: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        println!("waiting until {what}");
        let limit = self.machine.wait_time(OTHER_CONSOLE_TIMEOUT);
        let deadline = Instant::now() + limit;
        let mut pressed = Instant::now();
        while !is_so()? {
            ensure!(Instant::now() < deadline, "not within {limit:?}: {what}");
            if pressed.elapsed() >= IN_USE_TIME {
                // It does nothing on home.
                self.controller.press(Press::B)?;
                pressed = Instant::now();
            }
            thread::sleep(OTHERS_POLL_INTERVAL);
        }
        Ok(())
    }

    /// Waits until the drive of another console is at `step`.
    pub fn wait_for_step(&self, step: &str) -> Result<()> {
        println!("waiting for the step: {step}");
        let limit = self.machine.wait_time(OTHER_CONSOLE_TIMEOUT);
        let deadline = Instant::now() + limit;
        while !Self::is_reached(step) {
            if Instant::now() >= deadline {
                bail!("no other console was at `{step}` within {limit:?}");
            }
            thread::sleep(POLL_INTERVAL);
        }
        // What it did there shows on its screen, and here.
        self.rest();
        Ok(())
    }

    /// From home: the page of the devices of the home.
    pub fn open_my_devices(&mut self) -> Result<()> {
        self.open_settings()?;
        // Before Storage, Region and System, and the last row of its section without Wi-Fi.
        self.press_all(&[Press::L1; 3])?;
        self.press_all(&[Press::Down; LIST_END])?;
        self.controller.press(Press::A)
    }

    /// From the page of the devices, back to the first slot of home's row.
    pub fn leave_my_devices(&mut self) -> Result<()> {
        self.press_all(&[Press::B, Press::B, Press::Up])
    }

    /// From the page of the devices, whose first rows are the `known` ones, has this console
    /// look for another one and be found.
    pub fn look_for_a_device(&mut self, known: usize) -> Result<()> {
        self.press_all(&[Press::Up; LIST_END])?;
        self.press_all(&vec![Press::Down; known])?;
        self.controller.press(Press::A)
    }

    /// Chooses the one console found.
    pub fn meet_the_device_found(&mut self) -> Result<()> {
        self.wait(&[DEVICE_FOUND])?;
        self.rest();
        self.controller.press(Press::A)
    }

    /// Says that the digits of both consoles are the same, once both show them, and that the
    /// other one is of this home.
    pub fn add_the_device_met(&mut self, picture: Option<&str>) -> Result<()> {
        self.wait(&[DIGITS_TO_COMPARE])?;
        match picture {
            Some(picture) => self.capture(picture)?,
            None => self.rest(),
        }
        // The focus is on the answer that they differ.
        self.press_all(&[Press::Up, Press::A])?;
        self.wait_for(OTHER_CONSOLE_TIMEOUT, DIGITS_ARE_THE_SAME)?;
        self.rest();
        self.controller.press(Press::A)?;
        self.wait(&[DEVICE_ADDED])?;
        println!("device added");
        Ok(())
    }

    /// Waits for the players of the home that this console has just joined.
    pub fn wait_for_its_players(&mut self) -> Result<()> {
        self.wait_for(OTHER_CONSOLE_TIMEOUT, PLAYERS_LEARNT)
    }

    /// Gives the first answer to who the player of this console is: a player of the home, or a
    /// new one while there is none.
    pub fn say_who_plays(&mut self, picture: &str) -> Result<()> {
        self.capture(picture)?;
        self.press_all(&[Press::Up; LIST_END])?;
        self.controller.press(Press::A)
    }

    /// Waits for the save of the game from another console.
    pub fn wait_for_a_save(&mut self) -> Result<()> {
        self.wait_for(OTHER_CONSOLE_TIMEOUT, SAVE_ARRIVED)
    }

    /// From home, sends the first game to the console that is `place` rows down in the list of
    /// the others, once its player takes it. `picture` names the picture of the list.
    pub fn send_first_game(&mut self, place: usize, picture: &str) -> Result<()> {
        self.controller.press(Press::Menu)?;
        // Before Remove, which is the last action of the game's page.
        self.press_all(&[Press::Right; LIST_END])?;
        self.press_all(&[Press::Left, Press::A])?;
        self.press_all(&[Press::Up; LIST_END])?;
        self.press_all(&vec![Press::Down; place])?;
        self.capture(picture)?;
        self.controller.press(Press::A)?;
        self.wait_for(OTHER_CONSOLE_TIMEOUT, GAME_TAKEN)?;
        println!("game sent");
        // The list closed; the page is still there.
        self.controller.press(Press::B)
    }

    /// On home, takes the game that another console sends, and waits until it is here.
    pub fn take_the_game_sent(&mut self) -> Result<()> {
        self.wait_for(OTHER_CONSOLE_TIMEOUT, GAME_PROPOSED)?;
        self.capture("game-sent")?;
        // The focus is on Decline.
        self.press_all(&[Press::Right, Press::A])?;
        self.wait_for(OTHER_CONSOLE_TIMEOUT, GAME_ARRIVED)?;
        println!("game received");
        self.capture("game-received")
    }

    /// From the page of the devices, whose last rows are its name, whether it shows its games and
    /// the one that leaves the home, gives this console another name.
    pub fn name_this_console(&mut self, keys: &[Key]) -> Result<()> {
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::Up, Press::Up, Press::A])?;
        self.press_all(&[Press::X; CONSOLE_NAME_LENGTH])?;
        self.type_keys(keys)?;
        self.controller.press(Press::Menu)
    }

    /// From the page of the devices, takes the first one out of the home.
    pub fn remove_the_first_device(&mut self) -> Result<()> {
        self.press_all(&[Press::Up; LIST_END])?;
        // Under its name. The dialog has the focus on Cancel.
        self.press_all(&[Press::A, Press::Down, Press::A])?;
        self.capture("console-to-remove")?;
        self.press_all(&[Press::Right, Press::A])
    }

    /// Has the harness unplug the cable of the network, or plug it in, and waits until the kernel
    /// has seen it.
    pub fn plug_network(&mut self, is_plugged: bool) -> Result<()> {
        println!(
            "{}",
            if is_plugged {
                "plug the network cable in"
            } else {
                "unplug the network cable"
            }
        );
        self.wait_at_home_until("the cable is as asked", || Ok(has_a_cable()? == is_plugged))
    }

    /// Waits until no other device of the home answers, of the `count` that did.
    pub fn wait_until_alone(&mut self, count: usize) -> Result<()> {
        for _ in 0..count {
            self.wait(&[DEVICE_AWAY])?;
        }
        Ok(())
    }

    /// Waits on home until the game goes on here from a save that tells of `starts` of it.
    pub fn wait_for_save_of(&mut self, starts: u32) -> Result<()> {
        self.wait_at_home_until(&format!("the save tells of {starts} starts"), || {
            Ok(starts_saved()? == Some(starts))
        })
    }

    /// From home, starts the first game, which asks which of two saves to continue, and goes on
    /// from that of the other console.
    pub fn launch_with_the_save_of_another(&mut self) -> Result<()> {
        self.controller.press(Press::A)?;
        self.wait(&[SAVE_ASKED_ABOUT])?;
        self.capture("two-saves")?;
        // The focus is on the save of this console.
        self.press_all(&[Press::Down, Press::A])?;
        self.wait(&[SAVE_CHOSEN, GAME_LAUNCHED, INPUT_TO_GAME])
    }

    /// From home, takes a picture of the earlier saves of the first game.
    pub fn look_at_the_earlier_saves(&mut self) -> Result<()> {
        self.controller.press(Press::Menu)?;
        // Before Send and Remove, the last actions of the game's page.
        self.press_all(&[Press::Right; LIST_END])?;
        self.press_all(&[Press::Left, Press::Left, Press::A])?;
        self.capture("earlier-saves")?;
        self.press_all(&[Press::B, Press::B])
    }

    /// From home, removes the first game.
    pub fn remove_first_game(&mut self) -> Result<()> {
        self.ask_to_remove()?;
        self.controller.press(Press::A)?;
        self.wait(&[GAME_REMOVED])
    }

    /// From home, asks for the first of the games of the other consoles, which are away.
    pub fn ask_for_a_game_elsewhere(&mut self) -> Result<()> {
        // Add is the first button under the recent row, and All my games the third row of its page.
        self.controller.press(Press::Down)?;
        self.press_all(&[Press::Left; LIST_END])?;
        self.controller.press(Press::A)?;
        self.press_all(&[Press::Up; LIST_END])?;
        self.press_all(&[Press::Down, Press::Down, Press::A])?;
        self.capture("game-elsewhere")?;
        self.controller.press(Press::A)?;
        self.capture("game-asked-for")?;
        self.controller.press(Press::Home)
    }

    /// Waits until the game that was asked for is here.
    pub fn wait_for_the_game_asked_for(&mut self) -> Result<()> {
        self.wait_for(OTHER_CONSOLE_TIMEOUT, GAME_ARRIVED)?;
        self.capture("game-arrived")
    }

    fn wait_for(&mut self, time: Duration, event: Event) -> Result<()> {
        self.wait_up_to(time, &[event], &[])
    }

    /// From home, calls the current profile "Ada", with the gamepad alone.
    pub fn name_the_first_player(&mut self) -> Result<()> {
        // The profile button is over the recent row, and the name is the first row of the page.
        self.press_all(&[Press::Up, Press::A, Press::Y, Press::A])?;
        self.capture("name-to-change")?;
        self.press_all(&[Press::X; DEFAULT_NAME_LENGTH])?;
        // From G, along its row: A, D and A.
        self.press_all(&[Press::Left; 4])?;
        self.press_all(&[Press::A, Press::Right, Press::Right, Press::A])?;
        self.press_all(&[Press::Left, Press::Left, Press::A])?;
        self.capture("name-by-controller")?;
        // To Profiles, then to home.
        self.press_all(&[Press::Menu, Press::B, Press::B, Press::Down])
    }

    /// From home, adds a second profile with the second picture, and calls it "Zoe" with a
    /// finger.
    pub fn add_a_player_by_touch(&mut self) -> Result<()> {
        self.press_all(&[Press::Up, Press::A, Press::Right, Press::A])?;
        self.capture("profile-pictures")?;
        self.press_all(&[Press::Right, Press::A])?;
        self.capture("profile-added")?;
        for _ in 0..DEFAULT_NAME_LENGTH {
            self.touch(BACKSPACE)?;
        }
        for key in [Z, O, E] {
            self.touch(key)?;
        }
        self.capture("name-by-touch")?;
        self.touch(DONE)?;
        self.capture("profiles")?;
        self.press_all(&[Press::B, Press::Down])
    }

    /// From home, turns achievements on for the player, signs in to their service, and waits until
    /// the console has the list and the pictures of its game.
    pub fn sign_in_to_achievements(&mut self) -> Result<()> {
        // The profile button is over the recent row, and the switch under the name and the picture.
        self.press_all(&[Press::Up, Press::A, Press::Y])?;
        self.press_all(&[Press::Down, Press::Down, Press::A])?;
        self.capture("achievements-on")?;
        // Under all the achievements.
        self.press_all(&[Press::Down, Press::Down, Press::A])?;
        self.type_keys(&ACCOUNT_NAME)?;
        self.capture("account-name")?;
        self.controller.press(Press::Menu)?;
        self.type_keys(&ACCOUNT_PASSWORD)?;
        self.controller.press(Press::Menu)?;
        self.wait(&[SIGNED_IN, LIST_FETCHED, PICTURES_FETCHED])?;
        self.capture("signed-in")?;
        // To Profiles, then to home.
        self.press_all(&[Press::B, Press::B, Press::Down])
    }

    /// Holds a first button in the game that has just been launched, which unlocks an achievement.
    pub fn unlock_an_achievement(&mut self) -> Result<()> {
        // An achievement whose condition holds from the start of a game is not unlocked.
        self.rest();
        self.controller.set(Press::A, true)?;
        self.wait(&[ACHIEVEMENT_TOLD])?;
        self.capture("unlocked")?;
        self.controller.set(Press::A, false)
    }

    /// From home, opens the page of all the games, then the list of the one that was closed, and
    /// goes back.
    pub fn look_at_the_achievements(&mut self) -> Result<()> {
        // After Add and Album, under the recent row.
        self.press_all(&[Press::Down, Press::Right, Press::Right, Press::A])?;
        self.capture("all-achievements")?;
        self.press_all(&[Press::Down, Press::A])?;
        self.wait(&[ACHIEVEMENTS_SHOWN])?;
        self.capture("achievements-of-the-game")?;
        // To the page, to the system row, then to the recent row.
        self.press_all(&[Press::B; 3])
    }

    /// From home, gives the current profile the theme at `place` in place of the first one, then
    /// takes the picture `name` of home.
    pub fn choose_theme(&mut self, place: usize, name: &str) -> Result<()> {
        self.open_first_settings()?;
        // Theme is the first row.
        self.controller.press(Press::A)?;
        for _ in 0..place {
            self.controller.press(Press::Down)?;
        }
        self.controller.press(Press::A)?;
        // To the system row, then to the recent row.
        self.press_all(&[Press::B, Press::B])?;
        // The picture of a theme loads behind home, which shows without it meanwhile.
        self.rest();
        self.capture(name)
    }

    /// From home, without an open game, to the home of the profile that is beside the current
    /// one on Profiles.
    pub fn choose_player(&mut self, side: Press) -> Result<()> {
        self.press_all(&[Press::Up, Press::A, side, Press::A])?;
        // The shell stores the choice, and home shows.
        self.rest();
        Ok(())
    }

    /// On a console with several profiles, which has just started and asks who plays: the last
    /// one who played goes on. `picture` names the picture of the question.
    pub fn go_on_as_last_player(&mut self, picture: &str) -> Result<()> {
        self.capture(picture)?;
        self.controller.press(Press::A)
    }

    /// From the game to the home of the profile that is beside the current one on Profiles,
    /// which closes the game.
    pub fn change_player(&mut self, side: Press) -> Result<()> {
        self.controller.press(Press::Home)?;
        self.wait_for_home()?;
        // On the dialog that asks to close the game, Cancel has the focus.
        self.press_all(&[Press::Up, Press::A, side, Press::A, Press::Right, Press::A])?;
        self.wait(&[GAME_ENDED])?;
        // The shell then stores the time played and the profile, and home shows.
        self.rest();
        Ok(())
    }

    /// Without a controller or a keyboard, opens the app that has the focus on home, and quits it,
    /// with a finger alone. The gamepad then comes back.
    pub fn use_app_by_touch(&mut self) -> Result<()> {
        self.controller.unplug()?;
        self.wait(&[GAMEPAD_GONE])?;
        self.capture("no-controller")?;
        // A tap anywhere closes the state that asks for a controller.
        self.ask("touch the middle", TOUCHED)?;
        self.capture("home-without-controller")?;
        self.ask("touch the first tile", TOUCHED)?;
        self.wait(&[GAME_LAUNCHED])?;
        self.capture("server-video")?;
        self.ask("touch the middle", TOUCHED)?;
        self.capture("drive-video")?;
        self.ask("touch the middle", TOUCHED)?;
        self.wait(&[GAME_ENDED])?;
        self.capture("home-after-app")?;
        self.controller.plug_in()?;
        self.wait(&[GAMEPAD_REGISTERED, INPUT_TO_SHELL])
    }

    /// Types `keys`, one column wide each, on the on-screen keyboard that just opened.
    fn type_keys(&mut self, keys: &[Key]) -> Result<()> {
        let mut focus = G;
        for &key in keys {
            let rows = steps(focus.0, key.0, Press::Up, Press::Down);
            let columns = steps(focus.1, key.1, Press::Left, Press::Right);
            self.press_all(&[rows, columns, vec![Press::A]].concat())?;
            focus = key;
        }
        Ok(())
    }

    /// Has the harness press `key` of the on-screen keyboard with a finger.
    fn touch(&mut self, (row, column): Key) -> Result<()> {
        self.ask(&format!("touch {row} {column}"), TOUCHED)
    }

    /// As `capture`, once the game has read the disc in the drive.
    pub fn capture_disc(&mut self, name: &str) -> Result<()> {
        thread::sleep(DISC_READ_TIME);
        self.capture(name)
    }

    /// As `capture`, once the game that has just been launched shows its picture.
    pub fn capture_start(&mut self, name: &str) -> Result<()> {
        thread::sleep(CONSOLE_START_TIME);
        self.capture(name)
    }

    /// As `capture`, with A held, which the game shows.
    pub fn capture_play(&mut self, name: &str) -> Result<()> {
        self.controller.set(Press::A, true)?;
        self.capture(name)?;
        self.controller.set(Press::A, false)
    }

    /// Has the harness unplug the television, and waits until the console has seen it.
    pub fn unplug_television(&mut self) -> Result<()> {
        println!("unplug the television");
        self.wait(&[DISPLAY_DISCONNECTED])
    }

    /// Has the harness plug the television in again, and waits until the console has seen it.
    pub fn plug_television_in(&mut self) -> Result<()> {
        println!("plug the television in");
        self.wait(&[DISPLAY_CONNECTED])
    }

    /// Waits until the suspended game is back in front and running.
    fn wait_for_the_game(&mut self) -> Result<()> {
        self.wait_with(&[GAME_RESUMED, INPUT_TO_GAME], self.engine.resumed())
    }

    /// Waits until the game is suspended and home in its place.
    fn wait_for_home(&mut self) -> Result<()> {
        self.wait_with(&[HOME_SHOWN, INPUT_TO_SHELL], self.engine.paused())?;
        match self.engine {
            Engine::Players => check_frozen(),
            _ => Ok(()),
        }
    }

    /// Waits for `events`, and for what the engine logs of the same step, if it does.
    fn wait_with(&mut self, events: &[Event], of_engine: Option<Event>) -> Result<()> {
        let events: Vec<_> = events.iter().copied().chain(of_engine).collect();
        self.wait(&events)
    }

    /// Starts writing the update on the USB drive to the slot that is not running.
    pub fn write_update(&mut self) -> Result<()> {
        systemctl(
            &PLAYER,
            &["start", "--no-block", "bathynomos-vm-write-update.service"],
        )?;
        self.wait(&[UPDATE_BEING_WRITTEN])
    }

    /// From home, applies the update on the USB drive from Settings.
    pub fn apply_update(&mut self) -> Result<()> {
        self.open_update()?;
        self.accept_update()
    }

    /// From home, once the console told of an update online, has Settings find it, and
    /// applies it.
    pub fn apply_update_online(&mut self) -> Result<()> {
        self.wait(&[UPDATE_ONLINE])?;
        self.capture("update-online-notice")?;
        self.open_update()?;
        self.wait(&[UPDATE_ONLINE])?;
        self.capture("update-online")?;
        self.accept_update()
    }

    /// From home: System update in Settings, the first row of its section.
    fn open_update(&mut self) -> Result<()> {
        self.open_settings()?;
        self.controller.press(Press::A)
    }

    /// Update on its stage, until it is ready.
    fn accept_update(&mut self) -> Result<()> {
        self.controller.press(Press::A)?;
        println!("waiting for: {}", UPDATE_READY.message);
        self.journal
            .wait(&[UPDATE_READY], self.machine.wait_time(UPDATE_TIMEOUT))
    }

    /// A on Restart, which has the focus once the update is ready, after a picture of it if
    /// `pictured`.
    pub fn restart_updated(&mut self, pictured: bool) -> Result<()> {
        if pictured {
            self.capture("update-ready")?;
        } else {
            self.rest();
        }
        self.controller.press(Press::A)
    }

    /// From home: Settings, on its last section.
    fn open_settings(&mut self) -> Result<()> {
        self.open_first_settings()?;
        self.press_all(&[Press::R1; LIST_END])
    }

    /// From home: Settings, its first section, the first row of it.
    fn open_first_settings(&mut self) -> Result<()> {
        // Settings is under the recent row, right of Add and Album, in a row that remembers its
        // focus.
        self.controller.press(Press::Down)?;
        self.press_all(&[Press::Left; LIST_END])?;
        self.press_all(&[Press::Right, Press::Right, Press::A])
    }

    /// From home: the last row of Settings, Factory reset, the button that erases, then the
    /// same one in the dialog, which takes the focus.
    pub fn open_reset_dialog(&mut self) -> Result<()> {
        self.open_settings()?;
        self.press_all(&[Press::Down; LIST_END])?;
        self.press_all(&[Press::A, Press::Down, Press::A, Press::Right])
    }

    /// A on the button of the dialog that erases.
    pub fn erase(&mut self) -> Result<()> {
        self.controller.press(Press::A)
    }

    /// From the failure screen, whose first row has the focus, has the console erase
    /// everything.
    pub fn erase_after_failure(&mut self) -> Result<()> {
        self.capture("failure")?;
        self.press_all(&[Press::Down, Press::A, Press::Right])?;
        self.capture("failure-dialog")?;
        self.controller.press(Press::A)
    }

    fn press_all(&mut self, presses: &[Press]) -> Result<()> {
        presses
            .iter()
            .try_for_each(|&press| self.controller.press(press))
    }

    /// Leaves the console alone until its screen is at rest, which takes an emulated processor many
    /// times longer: it draws the screen too.
    fn rest(&self) {
        thread::sleep(self.machine.wait_time(REST_TIME));
    }

    /// Has the harness take a picture of the screen, once at rest, under `name`.
    pub fn capture(&mut self, name: &str) -> Result<()> {
        self.rest();
        self.ask(&format!("capture {name}"), &format!("captured-{name}"))
    }

    /// Asks the harness for `request`, and waits until it creates the file `answer`.
    fn ask(&self, request: &str, answer: &str) -> Result<()> {
        let answer = Path::new(RESULTS_DIR).join(answer);
        // The answer to an earlier request.
        match fs::remove_file(&answer) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                return Err(err).with_context(|| format!("removing {}", answer.display()));
            }
            _ => {}
        }
        println!("{request}");
        let limit = self.machine.wait_time(STEP_TIMEOUT);
        let deadline = Instant::now() + limit;
        while !answer.exists() {
            if Instant::now() >= deadline {
                bail!("the harness did not answer `{request}` within {limit:?}");
            }
            thread::sleep(POLL_INTERVAL);
        }
        Ok(())
    }

    /// Replays `recording` once.
    pub fn replay(&mut self, recording: &Recording) -> Result<()> {
        self.controller.replay(recording)
    }

    /// Waits for `events`, saying so first, so that the journal shows where a failed drive
    /// stopped.
    fn wait(&mut self, events: &[Event]) -> Result<()> {
        self.wait_without(events, &[])
    }

    /// Waits as [`Self::wait`] does, and fails if any of `refused` is logged first.
    fn wait_without(&mut self, events: &[Event], refused: &[Event]) -> Result<()> {
        self.wait_up_to(STEP_TIMEOUT, events, refused)
    }

    /// Waits as [`Self::wait_without`] does, for `time` on a machine of ordinary speed.
    fn wait_up_to(&mut self, time: Duration, events: &[Event], refused: &[Event]) -> Result<()> {
        let messages: Vec<&str> = events.iter().map(|event| event.message).collect();
        println!("waiting for: {}", messages.join(", "));
        self.journal
            .wait_without(events, refused, self.machine.wait_time(time))?;
        self.answer_time += self.controller.pressed().max(self.answered).elapsed();
        self.answered = Instant::now();
        Ok(())
    }

    /// How long the console took, since this was last asked, to do what presses asked for.
    pub fn take_answer_time(&mut self) -> Duration {
        mem::take(&mut self.answer_time)
    }

    /// Kills the shell as a crash would, and waits for its replacement.
    pub fn kill_shell(&mut self) -> Result<()> {
        systemctl(&PLAYER, &["kill", "--signal=SIGKILL", SHELL])?;
        println!("shell killed");
        self.wait(&[SHELL_READY])
    }

    /// Kills InputPlumber as a crash would, and waits until the game can be played with the
    /// gamepad again.
    pub fn kill_input_plumber(&mut self) -> Result<()> {
        systemctl(&[], &["kill", "--signal=SIGKILL", INPUT_PLUMBER])?;
        println!("InputPlumber killed");
        self.wait(&[INPUT_PLUMBER_GONE])?;
        self.wait(&[GAMEPAD_REGISTERED, INPUT_TO_GAME])
    }

    /// Unplugs the gamepad, the only one, during play, which pauses the game, and plugs it in
    /// again, which resumes it.
    pub fn unplug_during_play(&mut self) -> Result<()> {
        self.controller.unplug()?;
        self.wait_with(&[GAMEPAD_GONE], self.engine.paused())?;
        self.controller.plug_in()?;
        self.wait_with(&[GAMEPAD_REGISTERED, INPUT_TO_GAME], self.engine.resumed())
    }

    /// During play, drains the battery to the level at which the console pauses the game and
    /// warns, and lets its count end, which puts the console to sleep. The gamepad goes first, as
    /// Linux refuses to sleep with one on its virtual host controller.
    pub fn drain_battery(&mut self) -> Result<()> {
        fs::write(BATTERY_CHARGE, "3").with_context(|| format!("writing {BATTERY_CHARGE}"))?;
        self.wait_with(&[], self.engine.paused())?;
        self.controller.unplug()?;
        self.wait(&[GAMEPAD_GONE])?;
        println!("waiting for: {}", BATTERY_ALARM_SET.message);
        self.journal.wait(
            &[BATTERY_ALARM_SET],
            self.machine.wait_time(LOW_BATTERY_TIMEOUT),
        )
    }
}

/// Fails if a display of the console is not lit as `lit` says.
fn check_screens(lit: bool) -> Result<()> {
    let expected = if lit { "On" } else { "Off" };
    for connector in fs::read_dir(CONNECTORS)? {
        let connector = connector?.path();
        // The graphics card itself has no such file.
        let Ok(power) = fs::read_to_string(connector.join("dpms")) else {
            continue;
        };
        let power = power.trim();
        if power != expected {
            bail!("{} is {power}, not {expected}", connector.display());
        }
    }
    Ok(())
}

/// Fails if the test engine still runs: it adds to `played`, in its save, ten times a second.
fn check_frozen() -> Result<()> {
    thread::sleep(REST_TIME);
    let before = time_played()?;
    thread::sleep(REST_TIME);
    ensure!(
        time_played()? == before,
        "the engine still runs behind home"
    );
    Ok(())
}

/// The length of the one file `played` of the saves.
fn time_played() -> Result<u64> {
    for profile in fs::read_dir(SAVES).with_context(|| format!("reading {SAVES}"))? {
        for save in fs::read_dir(profile?.path())? {
            let played = save?.path().join("played");
            if played.exists() {
                return Ok(fs::metadata(played)?.len());
            }
        }
    }
    bail!("the engine saved nothing")
}

/// Whether the program that downloads for the console runs.
fn is_downloading() -> Result<bool> {
    let processes = fs::read_dir("/proc").context("reading /proc")?;
    // A process that ended meanwhile has no name any more.
    Ok(processes
        .flatten()
        .any(|process| fs::read(process.path().join("comm")).is_ok_and(|name| name == b"curl\n")))
}

/// Bytes that the console holds of the first download of the one transfer that has one.
fn downloaded() -> Result<u64> {
    let transfers = match fs::read_dir(TRANSFERS) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        transfers => transfers.with_context(|| format!("reading {TRANSFERS}"))?,
    };
    for transfer in transfers {
        match fs::metadata(transfer?.path().join("0/download")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            download => return Ok(download.context("reading a download")?.len()),
        }
    }
    Ok(0)
}

/// Has the service manager that `manager`, options of systemctl, selects do `command`.
pub fn systemctl(manager: &[&str], command: &[&str]) -> Result<()> {
    let status = Command::new("systemctl")
        .args(manager)
        .args(command)
        .status()
        .context("running systemctl")?;
    if !status.success() {
        bail!("systemctl {} failed with {status}", command.join(" "));
    }
    Ok(())
}

/// How many times the save of the test ROM on this console says that it was started. None
/// without such a save, or while the library puts another one in its place.
fn starts_saved() -> Result<Option<u32>> {
    let mut starts = None;
    for player in directories(Path::new(SAVES))? {
        for game in directories(&player)? {
            starts = starts.max(RomCounts::read(&game).map(|counts| counts.boots));
        }
    }
    Ok(starts)
}

fn directories(of: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(of) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.with_context(|| format!("listing {}", of.display()))?,
    };
    let paths = entries.map(|entry| Ok(entry?.path()));
    let paths: Vec<_> = paths.collect::<io::Result<_>>()?;
    Ok(paths.into_iter().filter(|path| path.is_dir()).collect())
}

/// Whether the cable of a network card is plugged in.
fn has_a_cable() -> Result<bool> {
    for card in directories(Path::new(NETWORK_CARDS))? {
        if card.join("device").exists() {
            let carrier = card.join("carrier");
            let carrier = fs::read_to_string(&carrier)
                .with_context(|| format!("reading {}", carrier.display()))?;
            return Ok(carrier.trim() == "1");
        }
    }
    bail!("the machine has no network card")
}
