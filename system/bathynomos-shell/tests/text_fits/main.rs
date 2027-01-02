//! Every text of the interface fits its frame (`docs/design/design-system.md`,
//! "Room for text"): the views of the shell, over its real state, at each
//! interface size, laid out at the sizes of screens the design targets, with names as
//! long as they come. `check.qml` measures them; no picture is drawn.
//!
//! This target is not part of `cargo test --workspace`; run it with
//! `cargo test -p bathynomos-shell --test text_fits` for English and French, and
//! with `-- translations` for the other languages, at the largest size alone. A part
//! at the end, as `-- 1/3`, checks only the first third.

mod console;

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bathynomos_achievements::talk::End;
use bathynomos_album::Copied;
use bathynomos_components::Component;
use bathynomos_design::avatars::COLLECTIONS;
use bathynomos_design::text_entry::{self, Charset, Kind, Limit, Phase, Request};
use bathynomos_design::themes::THEMES;
use bathynomos_games::{Exit, GameId, Position, SaveError, Termination};
use bathynomos_library::{
    Achievement, AchievementCount, AchievementProgress, AchievementState, Addition, Additions,
    Answer, Carrier, Catalogue, CatalogueAddress, DISC_READER, DriveContents, EngineFiles,
    FromGame, Game, GamesDrive, GamesDriveId, Hold, ImportEnd, ImportReport, InstallSizes,
    Interruption, KnownProgram, Library, MAX_PROFILES, Need, NotCopied, NotImported,
    Place as GamesPlace, PreviousVersion, Prospect, Reason, RecipeOrigin, STORAGE_RESERVE, Save,
    TitleKind, Transfer, TransferFailure, TransferProgress, TransferRequest,
};
use bathynomos_shell::achievements::{LATEST, NotSignedIn, Overview, Report as Unlocks, Signed};
use bathynomos_shell::catalogues::{self, NoCatalogue};
use bathynomos_shell::drives::{DriveId, GamesDrives, GamesPartition};
use bathynomos_shell::first_boot::Step;
use bathynomos_shell::home_devices::{self, NotAdded, PlaysOn, Seen};
use bathynomos_shell::importer::{Found, Place, Report};
use bathynomos_shell::installation::{self, Disk};
use bathynomos_shell::language::Language;
use bathynomos_shell::library::Systems;
use bathynomos_shell::moves::{Move, NotMoved};
use bathynomos_shell::player_engines;
use bathynomos_shell::profiles::Report as ProfileReport;
use bathynomos_shell::recipes::{self, Find};
use bathynomos_shell::settings::{ScreenLayout, UiScale};
use bathynomos_shell::sheet;
use bathynomos_shell::state::{
    Action, Battery, Charge, ChargeLimit, Connection, ControllerEvent, Discs, Input, Level,
    LevelKey, PowerRequest, ScanId, SoundOutput, TestAxis, TestEvent, TextSubject, TransferEvent,
    TransferRun, TransferStep, TransferStopped, Warning,
};
use bathynomos_shell::storage::{self, DriveReport};
use bathynomos_shell::updates;
use bathynomos_shell::{album, album_copy};
use cxx::UniquePtr;
use cxx_qt_lib::{
    QGuiApplication, QMap, QMapPair_QString_QVariant, QQmlApplicationEngine, QString, QStringList,
    QUrl, QVariant,
};

use bathynomos_wireless::bluetooth::{self, Code, Device, DeviceId, Event, Failure};
use bathynomos_wireless::network::{self, Link, NetworkId, Security, Signal, Wifi};

use console::{
    ABLE_ENGINE, APPS, ARCHIVE, CONTROLLER, Console, DISPLAY, DRIVE, ENGINE, FILE, GAME,
    HEADPHONES, MENU_ENTRIES, NARROW, NETWORK, OTHER_GAME, PLATFORMS, PROFILE, SYSTEM, folders,
    found, is_narrow, longest_address, network, titles_for_games, wifi, windows_game, with_engines,
    with_recipe,
};

const CHECK: &str = include_str!("check.qml");
/// The languages checked at every interface size, which the project itself writes.
const WRITTEN: [&str; 2] = ["en_GB", "fr_FR"];
/// The argument that checks the others.
const OTHERS: &str = "translations";
/// Which of `UiScale::ALL` a process checks.
const SCALE: &str = "TEXT_FITS_SCALE";
/// A larger handheld, 4:3, 16:9, 21:9 and a television.
const SIZES: [&str; 5] = [
    "1280x800",
    "1024x768",
    "1920x1080",
    "2560x1080",
    "3840x2160",
];
/// The panels of small handhelds, with their millimetres.
const NARROW_SIZES: [&str; 3] = ["640x480@70x53", "720x480@71x48", "720x720@71x71"];
/// The model of a disk, in place of a name.
const DISK: &str = "Western Digital WD_BLACK SN850X NVMe Solid State Drive";
/// What a folder of a drive holds, and whether each is a folder.
const FILES: [(&str, bool); 3] = [
    (
        "The papers of the old harbour district and its lanterns",
        true,
    ),
    ("the-extraordinary-lanterns-of-the-old-harbour-1.bin", false),
    ("the-extraordinary-lanterns-of-the-old-harbour-2.bin", false),
];
/// What a text may be cut short in: names that the interface does not choose.
const NAMES: [&str; 20] = [
    FILES[0].0,
    FILES[1].0,
    FILES[2].0,
    ENGINE,
    SYSTEM,
    GAME,
    OTHER_GAME,
    CONTROLLER,
    HEADPHONES,
    DISPLAY,
    DRIVE,
    FILE,
    ARCHIVE,
    DISK,
    NETWORK,
    PROFILE,
    ADDRESS,
    COMPONENT,
    DEVICE,
    ACHIEVEMENT,
];
/// What a game asks for an achievement.
const ACHIEVEMENT: &str = "Finish the first level of the game in under five minutes without \
                           being hit once, and without the help of anything found on the way";
/// The longest name of a part of the console.
const COMPONENT: &str = "8th Gen Console Vector Gamepad Collection";
/// As many as one of them has.
const LICENCES: [&str; 13] = [
    "GPL-2.0-or-later",
    "GPL-3.0-or-later",
    "GPL-3.0-only",
    "LGPL-2.1-or-later",
    "Apache-2.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Zlib",
    "Libpng",
    "BSL-1.0",
    "OFL-1.1",
    "LicenseRef-public-domain",
];
/// The most slots before the Library tile.
const ROW_SLOTS: usize = 12;
/// Two rows of the album and more.
const PICTURES: usize = 12;
/// As many as play a game together.
const PLAYERS: u32 = 4;
/// The buttons at the left and at the right of the drawing of a controller.
const CONTROLLER_BUTTONS: [usize; 2] = [4, 8];
/// The machines that have a sheet, and how many buttons are on each side; the
/// first one has buttons on its back.
const MACHINES: [(&str, [usize; 2]); 2] = [("steam-deck", [6, 10]), ("rg35xx", [3, 7])];
/// Where a catalogue is, and the server it leads to.
const ADDRESS: &str = "catalogues.games-and-apps.example.org/collections/adventures/2027";
const SERVER: &str = "distribution.games-and-apps.example.net";
/// A console or a server of the player, with a name as long as they can be.
const DEVICE: &str = "The console of the upstairs room";
/// The version that an update brings.
const VERSION: &str = "2027.12.28.1234";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Qt has one language and one application in a process: each language has its own,
/// and each interface size and layout, to share the processors. It also has to stay on the first
/// thread of the process, where the harness of Rust runs no test, so this program is its own.
fn main() -> Result<()> {
    match std::env::var(SCALE) {
        Ok(scale) => fits_at(UiScale::ALL[scale.parse::<usize>()?]),
        Err(_) => {
            let mut arguments = std::env::args().skip(1).peekable();
            let others = arguments.next_if_eq(OTHERS).is_some();
            fits_in(others, Part::named(arguments.next().as_deref())?)
        }
    }
}

/// One of `count` equal parts of the checks, from 0.
struct Part {
    index: usize,
    count: usize,
}

impl Part {
    /// From "1/3" for the first of three; all of them without a name.
    fn named(name: Option<&str>) -> Result<Self> {
        let Some(name) = name else {
            return Ok(Self { index: 0, count: 1 });
        };
        let (place, count) = name
            .split_once('/')
            .ok_or_else(|| format!("{name} is no part, as 1/3 is"))?;
        let (place, count) = (place.parse::<usize>()?, count.parse()?);
        if !(1..=count).contains(&place) {
            return Err(format!("there is no part {name}").into());
        }
        Ok(Self {
            index: place - 1,
            count,
        })
    }
}

/// Checks the languages the project writes, or the `others`.
fn fits_in(others: bool, part: Part) -> Result<()> {
    let largest = UiScale::ALL.len() - 1;
    let scales = if others {
        largest..=largest
    } else {
        0..=largest
    };
    let checks = Language::all()
        .filter(|language| others != WRITTEN.contains(&language.locale()))
        .flat_map(|language| scales.clone().map(move |scale| (language, scale)))
        .flat_map(|(language, scale)| [false, true].map(|narrow| (language, scale, narrow)))
        .skip(part.index)
        .step_by(part.count);
    let checks = checks.map(|(language, scale, narrow)| {
        let check = Command::new(std::env::current_exe()?)
            .envs(narrow.then_some((NARROW, "1")))
            .env("LC_ALL", format!("{}.UTF-8", language.locale()))
            .env(SCALE, scale.to_string())
            .env("QT_QPA_PLATFORM", "offscreen")
            .env("QT_FORCE_STDERR_LOGGING", "1")
            .spawn()?;
        Ok((language, scale, narrow, check))
    });
    let mut fits = true;
    for (language, scale, narrow, mut check) in checks.collect::<Result<Vec<_>>>()? {
        let status = check.wait()?;
        let factor = UiScale::ALL[scale].factor();
        let layout = if narrow { "narrow" } else { "wide" };
        println!("{}, {layout}, at x{factor:.2}: {status}", language.locale());
        fits &= status.success();
    }
    if !fits {
        return Err("a check failed, as listed above".into());
    }
    Ok(())
}

fn fits_at(scale: UiScale) -> Result<()> {
    bathynomos_shell::bridge::init();
    let dir = tempfile::tempdir()?;
    let mut check = Check::new(dir.path())?;
    home(&mut check, scale)?;
    settings(&mut check, scale)?;
    networks(&mut check, scale)?;
    controllers(&mut check, scale)?;
    devices(&mut check, scale)?;
    my_devices(&mut check, scale)?;
    saves_of_consoles(&mut check, scale)?;
    all_my_games(&mut check, scale)?;
    headphones(&mut check, scale)?;
    airplane_mode(&mut check, scale)?;
    system_update(&mut check, scale)?;
    engines(&mut check, scale)?;
    engine_files(&mut check, scale)?;
    library(&mut check, scale)?;
    options(&mut check, scale)?;
    buttons(&mut check, scale)?;
    machines(&mut check, scale)?;
    additions(&mut check, scale)?;
    apps(&mut check, scale)?;
    profiles(&mut check, scale)?;
    achievements(&mut check, scale)?;
    quick_access(&mut check, scale)?;
    the_album(&mut check, scale)?;
    importing(&mut check, scale)?;
    updates_of_games(&mut check, scale)?;
    titles_of_games(&mut check, scale)?;
    recipes(&mut check, scale)?;
    catalogues(&mut check, scale)?;
    downloads(&mut check, scale)?;
    questions(&mut check, scale)?;
    installer(&mut check, scale)?;
    first_boots(&mut check, scale)?;
    text(&mut check, scale)?;
    program_keyboard(&mut check, scale)?;
    notices(&mut check, scale)?;
    no_controller(&mut check, scale)?;
    if check.faults > 0 {
        return Err(format!("{} texts do not fit", check.faults).into());
    }
    Ok(())
}

struct Check {
    app: UniquePtr<QGuiApplication>,
    page: QUrl,
    faults: i32,
}

impl Check {
    /// The engine takes the translation from `i18n`, beside its page.
    fn new(dir: &Path) -> Result<Self> {
        let page = dir.join("check.qml");
        std::fs::write(&page, CHECK)?;
        let language = console::language();
        let translations = dir.join("i18n");
        std::fs::create_dir(&translations)?;
        std::fs::write(
            translations.join(format!("qml_{}.qm", language.locale())),
            language.translation(),
        )?;
        let page = page.to_str().ok_or("the directory is not UTF-8")?;
        Ok(Self {
            app: QGuiApplication::new(),
            page: QUrl::from_local_file(&page.into()),
            faults: 0,
        })
    }

    /// Lays out one view of the console as it is now, in which `shows`, a component,
    /// is to show.
    fn view(&mut self, console: &mut Console, view: &str, shows: &str, scene: &str) {
        let address = longest_address();
        let names: Vec<_> = NAMES.into_iter().chain([address.as_str()]).collect();
        let list = |texts: &[&str]| {
            let texts: Vec<_> = texts.iter().map(|&text| QString::from(text)).collect();
            QVariant::from(&QStringList::from(&cxx_qt_lib::QList::from(texts)))
        };
        let mut properties = QMap::<QMapPair_QString_QVariant>::default();
        for (name, value) in [
            ("shell", QVariant::from(&console.object())),
            ("view", QVariant::from(&QString::from(view))),
            ("shows", QVariant::from(&QString::from(shows))),
            ("scene", QVariant::from(&QString::from(scene))),
            (
                "sizes",
                list(if is_narrow() { &NARROW_SIZES } else { &SIZES }),
            ),
            ("names", list(&names)),
        ] {
            properties.insert(name.into(), value);
        }
        let mut engine = QQmlApplicationEngine::new();
        let mut engine = engine.pin_mut();
        engine.as_mut().set_initial_properties(&properties);
        engine
            .as_mut()
            .on_object_creation_failed(|_, url| panic!("{url} did not load"))
            .release();
        engine.load(&self.page);
        self.faults += self.app.pin_mut().exec();
    }

    fn home(&mut self, console: &mut Console, shows: &str, scene: &str) {
        self.view(console, "HomeScreen", shows, scene);
    }

    fn quick_access(&mut self, console: &mut Console, scene: &str) {
        let shows = if is_narrow() {
            "QuickAccessSheet"
        } else {
            "RowList"
        };
        self.menu(console, shows, scene);
    }

    fn menu(&mut self, console: &mut Console, shows: &str, scene: &str) {
        self.view(console, "QuickAccess", shows, scene);
    }

    fn companion(&mut self, console: &mut Console, scene: &str) {
        self.view(console, "Companion", "Companion", scene);
    }

    /// The companion of home with a title focused, whose art must show.
    fn companion_title(&mut self, console: &mut Console, scene: &str) {
        self.view(console, "Companion", "GameTile", scene);
    }
}

fn home(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(0, scale)?;
    check.home(&mut console, "RecentView", "home without a game");
    check.companion(&mut console, "companion with the clock");

    let mut console = Console::new(3, scale)?;
    check.home(&mut console, "RecentView", "home");
    check.companion_title(&mut console, "companion with a game played");
    console.presses(&[Action::Right; 2]);
    check.companion(&mut console, "companion with a game never played");
    console.press(Action::Down);
    check.home(&mut console, "RecentView", "home on Add");
    console.press(Action::Right);
    check.home(&mut console, "RecentView", "home on Settings");

    let mut console = Console::new(ROW_SLOTS + 3, scale)?;
    console.presses(&[Action::Right; ROW_SLOTS]);
    check.home(&mut console, "RecentView", "home on the Library tile");
    console.press(Action::Accept);
    // The game played last has the longest name.
    check.home(&mut console, "LibraryView", "library on a long name");
    console.press(Action::Down);
    check.home(
        &mut console,
        "LibraryView",
        "library on a game never played",
    );
    console.press(Action::Up);
    // The hints are longer once the game is paused. Home shows then.
    console.suspend();
    console.presses(&[Action::Right; ROW_SLOTS]);
    console.press(Action::Accept);
    check.home(&mut console, "LibraryView", "library on a paused game");

    let mut console = Console::new(3, scale)?;
    console.press(Action::Accept);
    console.input(Input::Tick);
    check.home(&mut console, "Spinner", "a launch that B cancels");
    for _ in 0..30 {
        console.input(Input::Tick);
    }
    check.home(&mut console, "LongLaunch", "a launch longer than usual");
    let mut console = Console::new(3, scale)?;
    console.play();
    check.companion(&mut console, "companion during a game");
    let mut console = Console::new(3, scale)?;
    console.suspend();
    check.home(&mut console, "RecentView", "home with a paused game");
    console.presses(&[Action::Right, Action::Accept]);
    check.home(
        &mut console,
        "ConfirmDialog",
        "closing a game to play another",
    );
    Ok(())
}

fn settings(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.connect_display();
    console.open_section(0);
    console.input(Input::ChargeLimit(Some(ChargeLimit {
        is_on: true,
        percent: Some(80),
    })));
    let sections = [
        ("Display", 10),
        ("Sound", 2),
        ("Controllers", 6),
        ("Storage", 1),
        ("Language and region", 5),
        ("System", 4),
    ];
    for (index, (section, rows)) in sections.into_iter().enumerate() {
        check.home(
            &mut console,
            "SettingsView",
            &format!("settings, {section}"),
        );
        for row in 0..rows {
            check.home(
                &mut console,
                "SettingsView",
                &format!("settings, {section}, row {row}"),
            );
            // On the last row of all, the page it opens.
            console.press(Action::Down);
        }
        if index + 1 < sections.len() {
            console.press(Action::R1);
        }
    }
    console.press(Action::Accept);
    check.home(&mut console, "FactoryResetStage", "settings, factory reset");
    console.presses(&[Action::Down, Action::Accept]);
    check.home(&mut console, "ResetDialog", "confirming the factory reset");
    console.presses(&[Action::Back; 2]);
    console.presses(&[Action::Up, Action::Up, Action::Accept]);
    check.home(&mut console, "AboutPage", "settings, About");
    console.press(Action::Accept);
    check.home(&mut console, "TextPage", "About, legal notices");
    console.presses(&[Action::Back, Action::Down, Action::Accept]);
    console.input(Input::Components(components()));
    check.home(&mut console, "LicencePages", "About, licences");
    console.presses(&[Action::Down, Action::Accept]);
    check.home(&mut console, "TextPage", "About, text of a licence");
    console.presses(&[Action::Back; 2]);
    themes(check, scale)?;
    region(check, scale)?;
    storage(check, scale)?;
    games_drives(check, scale)
}

/// A save of a game that is not on the console.
fn save(player: usize, title: Option<&str>) -> Result<Save> {
    Ok(Save {
        profile: console::profile(player)?.id,
        game: GameId::from_digest([0xff; 32]),
        title: title.map(Into::into),
        installed: false,
        size: 888_800_000,
        written: SystemTime::UNIX_EPOCH,
        arrived: BTreeSet::new(),
    })
}

/// Under one licence, under many, and under its own.
fn components() -> Vec<Component> {
    let licences = [
        ("libfdk-aac", ["LicenseRef-Fraunhofer"].as_slice()),
        (COMPONENT, &LICENCES),
        ("ncurses", &["X11-distribute-modifications-variant"]),
    ];
    let component = |(name, licences): (&str, &[&str])| Component {
        name: name.to_owned(),
        licenses: licences.iter().map(|&licence| licence.to_owned()).collect(),
        texts: Vec::new(),
    };
    licences.into_iter().map(component).collect()
}

/// Settings > Storage, its pages and the dialog about a save.
fn storage(check: &mut Check, scale: UiScale) -> Result<()> {
    for (scene, free) in [
        ("with room", 300_000_000_000),
        ("almost full", 1_900_000_000),
        ("full", 0),
    ] {
        let mut console = Console::new(3, scale)?;
        console.open_storage(vec![save(0, Some(GAME))?], free);
        check.home(
            &mut console,
            "SettingsView",
            &format!("settings, a storage {scene}"),
        );
    }
    let mut console = Console::new(0, scale)?;
    console.open_storage(Vec::new(), 300_000_000_000);
    check.home(
        &mut console,
        // None of its rows takes the focus.
        "Tabs",
        "settings, a storage without a game",
    );

    let mut console = Console::new(3, scale)?;
    console.input(Input::Systems(Systems::default()));
    console.open_storage(Vec::new(), 300_000_000_000);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "ChoicePage",
        "the games that nothing on the console runs",
    );

    let mut console = Console::new(3, scale)?;
    console.suspend();
    console.open_storage(Vec::new(), 300_000_000_000);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "ChoicePage",
        "the games that fill the storage, one of them open",
    );
    console.press(Action::Accept);
    check.view(
        &mut console,
        "NoticeLayer",
        "NoticeLayer",
        "notice of a game to close before it is removed",
    );
    let mut many = Console::new(500, scale)?;
    many.open_storage(Vec::new(), 300_000_000_000);
    many.press(Action::Accept);
    many.presses(&[Action::Down; 40]);
    check.home(&mut many, "ChoicePage", "hundreds of games, scrolled");
    console.input(Input::Storage(storage::Report::SaveNotDeleted));
    check.view(
        &mut console,
        "NoticeLayer",
        "NoticeLayer",
        "notice of a save that is not deleted",
    );
    console.presses(&[Action::Down, Action::Accept]);
    check.home(
        &mut console,
        "RemoveGameDialog",
        "removing a game from the storage",
    );

    for profiles in [1, 2] {
        let mut console = Console::with_profiles(3, profiles, scale)?;
        let saves = vec![save(0, Some(GAME))?, save(profiles - 1, None)?];
        console.open_storage(saves, 300_000_000_000);
        console.presses(&[Action::Down, Action::Accept]);
        check.home(
            &mut console,
            "ChoicePage",
            &format!("the saves without a game, {profiles} profiles"),
        );
        console.press(Action::Accept);
        check.home(
            &mut console,
            "DeleteSaveDialog",
            &format!("deleting a save, {profiles} profiles"),
        );
    }
    Ok(())
}

/// The drives for games in Settings > Storage, their pages and their dialogs.
fn games_drives(check: &mut Check, scale: UiScale) -> Result<()> {
    let id = GamesDriveId::from_bytes([1; 16]);
    let drive = |report| Input::Storage(storage::Report::Drive(report));
    let known = |connected| {
        drive(DriveReport::Known(vec![GamesDrive {
            id,
            model: DISK.into(),
            size: 2_000_398_934_016,
            connected,
        }]))
    };
    let partition = |id, disk: &str| GamesPartition {
        id,
        at: Some("/run/media/games".into()),
        is_damaged: false,
        disk: disk.into(),
        is_removable: true,
    };
    let disk = |name: &str| Disk {
        name: name.into(),
        model: Some(DISK.into()),
        size: 2_000_398_934_016,
        drive: String::new(),
    };
    let found = |partitions| {
        Input::GamesDrives(GamesDrives {
            partitions,
            disks: vec![disk("sda"), disk("sdb")],
        })
    };
    let open = || -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.input(known(false));
        console.input(found(vec![partition(id, "sda")]));
        console.input(known(true));
        console.input(drive(DriveReport::Connected {
            id,
            games: vec![Game {
                place: GamesPlace::Drive(id),
                ..console::game(1)?
            }],
        }));
        Ok(console)
    };

    let mut console = open()?;
    console.input(Input::Import(Report::FreeSpace(vec![
        (GamesPlace::Console, 300_000_000_000),
        (GamesPlace::Drive(id), 1_900_000_000_000),
    ])));
    console.open_storage(Vec::new(), 300_000_000_000);
    console.press(Action::Right);
    for row in ["new games", "a drive", "a disk"] {
        console.press(Action::Down);
        check.home(&mut console, "SettingsView", &format!("settings, {row}"));
    }
    console.press(Action::Accept);
    check.home(&mut console, "PrepareDriveDialog", "erasing a drive");
    console.presses(&[Action::Right, Action::Accept]);
    check.home(&mut console, "SettingsView", "settings, a disk prepared");
    console.presses(&[Action::Up, Action::Accept]);
    check.home(&mut console, "ChoicePage", "the page of a drive");
    console.input(found(Vec::new()));
    console.input(known(false));
    check.home(&mut console, "ChoicePage", "the page of a drive away");
    console.press(Action::Accept);
    check.home(&mut console, "ForgetDriveDialog", "forgetting a drive");
    console.press(Action::Back);
    console.input(found(vec![GamesPartition {
        at: None,
        is_damaged: true,
        ..partition(id, "sda")
    }]));
    check.home(&mut console, "ChoicePage", "the page of a damaged drive");
    console.press(Action::Back);
    check.home(&mut console, "SettingsView", "settings, a damaged drive");

    let mut console = Console::new(1, scale)?;
    let other = GamesDriveId::from_bytes([2; 16]);
    console.input(found(vec![partition(other, "sda")]));
    console.open_storage(Vec::new(), 300_000_000_000);
    console.presses(&[Action::Right, Action::Down, Action::Accept]);
    check.home(
        &mut console,
        "PrepareDriveDialog",
        "erasing the drive of another console",
    );

    for (scene, report) in [
        ("not prepared", DriveReport::NotPrepared),
        ("ejected", DriveReport::Ejected),
        ("not ejected", DriveReport::NotEjected(id)),
        ("not forgotten", DriveReport::NotForgotten),
        ("unreadable", DriveReport::Unreadable(id)),
    ] {
        let mut console = Console::new(1, scale)?;
        console.input(known(false));
        console.input(found(vec![partition(id, "sda")]));
        console.input(drive(report));
        check.view(
            &mut console,
            "NoticeLayer",
            "NoticeLayer",
            &format!("notice of a drive {scene}"),
        );
    }
    let mut console = open()?;
    console.input(found(Vec::new()));
    console.input(known(false));
    console.presses(&[Action::Right, Action::Accept]);
    check.view(
        &mut console,
        "NoticeLayer",
        "NoticeLayer",
        "notice of a game whose drive is away",
    );
    game_page_with_drives(check, scale)?;
    game_moves(check, id, &open)
}

/// The page of a game with everything that can be done with it, and two places to move it to.
fn game_page_with_drives(check: &mut Check, scale: UiScale) -> Result<()> {
    let ids = [[1; 16], [2; 16]].map(GamesDriveId::from_bytes);
    let drives = ids.map(|id| GamesDrive {
        id,
        model: DISK.into(),
        size: 2_000_398_934_016,
        connected: true,
    });
    let partitions = ids.map(|id| GamesPartition {
        id,
        at: Some("/run/media/games".into()),
        is_damaged: false,
        disk: "sda".into(),
        is_removable: true,
    });
    let mut console = Console::new(13, scale)?;
    console.input(Input::GamesDrives(GamesDrives {
        partitions: partitions.into(),
        disks: Vec::new(),
    }));
    let known = DriveReport::Known(drives.to_vec());
    console.input(Input::Storage(storage::Report::Drive(known)));
    let off = Seen::At(SystemTime::now() - Duration::from_secs(9 * 86_400));
    let consoles = [Seen::Never, off, Seen::Now].into_iter().zip(1..);
    let home = home_devices::Home {
        devices: consoles
            .map(|(seen, number)| home_devices::Device {
                id: home_devices::DeviceId([number; 32]),
                kind: home_devices::DeviceKind::Console,
                name: DEVICE.into(),
                seen,
                depends_on: Vec::new(),
            })
            .collect(),
        ..home_devices::Home::default()
    };
    console.input(Input::HomeDevices(home_devices::Report::Home(Box::new(
        home,
    ))));
    console.press(Action::Option);
    console.import(Report::Additions {
        id: console::game(0)?.id,
        additions: Some(Additions {
            version: None,
            added: Vec::new(),
            previous: Some(PreviousVersion {
                version: None,
                size: 123_456_789_000,
            }),
        }),
    });
    let earlier = |number: u64| home_devices::EarlierSave {
        number,
        console: number.is_multiple_of(2).then(|| DEVICE.to_owned()),
        written: SystemTime::now() - Duration::from_secs(number * 9 * 86_400),
        played: Duration::from_secs(4_000_000),
    };
    console.input(Input::HomeDevices(home_devices::Report::EarlierSaves(
        console::profile(0)?.id,
        console::game(0)?.id,
        (1..=12).map(earlier).collect(),
    )));
    console.input(Input::Tick);
    for focus in [
        "play",
        "favourite",
        "buttons",
        "earlier saves",
        "updates",
        "send",
        "move",
        "move elsewhere",
        "remove",
    ] {
        let scene = format!("page of a game among many, {focus}");
        check.home(&mut console, "GamePage", &scene);
        console.press(Action::Right);
    }
    console.presses(&[Action::Left; 3]);
    console.press(Action::Accept);
    for row in 1..=3 {
        console.press(Action::Up);
        let scene = format!("consoles to send a game to, {row} above the last");
        check.home(&mut console, "SendGameDialog", &scene);
    }
    console.press(Action::Accept);
    let scene = "notice of a console that is off";
    check.view(&mut console, "NoticeLayer", "NoticeLayer", scene);
    console.presses(&[Action::Back, Action::Left, Action::Left, Action::Accept]);
    for row in 1..=3 {
        let scene = format!("earlier saves of a game, row {row}");
        check.home(&mut console, "EarlierSaves", &scene);
        console.press(Action::Down);
    }
    console.press(Action::Accept);
    check.home(&mut console, "ReturnToSaveDialog", "going on from a save");
    Ok(())
}

/// The move of a game to the drive `id`, from its page to its end.
fn game_moves(
    check: &mut Check,
    id: GamesDriveId,
    open: &dyn Fn() -> Result<Console>,
) -> Result<()> {
    let to = GamesPlace::Drive(id);
    let game = console::game(0)?.id;
    let dir = tempfile::tempdir()?;
    let library = Library::open(
        &dir.path().join("library"),
        &dir.path().join("catalog"),
        Path::new(DISC_READER),
    )?;
    let subject = Move {
        game,
        from: GamesPlace::Console,
    }
    .subject()?;
    let transfer = library
        .add_transfer(
            &TransferRequest {
                title: GAME.to_owned(),
                cover: None,
                origin: String::new(),
                subject,
                carrier: Carrier::Drive,
                resumable: false,
                place: GamesPlace::Console,
                size: 987_654_321,
                room: 1000,
                hold: None,
            },
            &[],
        )?
        .ok_or("no room for a transfer")?;
    let transfer = Transfer {
        place: to,
        ..transfer
    };
    let told = |event| Input::Transfer(transfer.id, TransferRun::FIRST, event);

    let mut console = open()?;
    console.press(Action::Option);
    check.home(&mut console, "GamePage", "page of a game that can move");
    console.press(Action::Back);
    console.input(Input::TransferAdded(transfer.clone()));
    let mut notice = |console: &mut Console, scene: &str| {
        let scene = format!("notice of a move, {scene}");
        check.view(console, "NoticeLayer", "NoticeLayer", &scene);
    };
    notice(&mut console, "asked");
    let mut console = open()?;
    console.input(Input::NotMoved(game, NotMoved::NoRoom));
    notice(&mut console, "without room");
    let failed = TransferEvent::Stopped(TransferStopped::Failed(TransferFailure::CannotPrepare));
    for event in [TransferEvent::Done, failed] {
        let mut console = open()?;
        console.input(Input::Transfers(vec![transfer.clone()]));
        console.input(told(event));
        notice(&mut console, &format!("{event:?}"));
    }

    let begun = TransferEvent::Step(TransferStep::Progress(TransferProgress {
        received: 7_340_032,
        to_write: 1,
    }));
    let away = TransferEvent::Stopped(TransferStopped::Needs(Need::GamesDrive));
    for event in [begun, away, failed] {
        let mut console = open()?;
        console.input(Input::Transfers(vec![transfer.clone()]));
        console.input(told(event));
        console.presses(&[Action::Down, Action::Accept, Action::Accept]);
        check.home(&mut console, "DownloadsView", &format!("a move, {event:?}"));
        console.press(Action::Option);
        check.home(
            &mut console,
            "TransferOptions",
            &format!("options of a move, {event:?}"),
        );
        if event == begun {
            console.press(Action::Accept);
            check.home(&mut console, "RemoveTransferDialog", "a move being stopped");
        }
    }
    Ok(())
}

/// Developer mode, and the engines that the player brings.
fn engines(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.open_developer_mode();
    check.home(&mut console, "SettingsView", "settings, developer mode");
    console.press(Action::Accept);
    check.home(&mut console, "EngineDialog", "turning on developer mode");
    console.presses(&[Action::Right, Action::Accept, Action::Down]);
    check.home(&mut console, "SettingsView", "settings, the engines");

    let mut console = Console::new(1, scale)?;
    console.open_engines()?;
    check.home(
        &mut console,
        "EnginePages",
        "the engines, on the one to add",
    );
    for engine in 0..5 {
        console.press(Action::Down);
        check.home(
            &mut console,
            "EnginePages",
            &format!("the engines, on number {engine}"),
        );
        console.press(Action::Accept);
        check.home(
            &mut console,
            "EnginePages",
            &format!("the page of engine {engine}"),
        );
        if engine == ABLE_ENGINE {
            console.input(Input::PlayerEngine(player_engines::Report::Measured {
                id: "able".into(),
                size: Some(888_800_000),
            }));
            check.home(
                &mut console,
                "EnginePages",
                "the page of an engine, measured",
            );
            console.press(Action::Down);
        }
        console.press(Action::Accept);
        check.home(
            &mut console,
            "EngineDialog",
            &format!("removing engine {engine}"),
        );
        console.presses(&[Action::Back; 2]);
    }
    for (action, runner) in [
        (Action::Down, "BathynomOS"),
        (Action::Right, "that of the player"),
    ] {
        console.press(action);
        let scene = format!("which engine runs a system, {runner}");
        check.home(&mut console, "EnginePages", &scene);
    }

    let mut console = Console::new(1, scale)?;
    console.open_engines()?;
    console.press(Action::Accept);
    check.home(&mut console, "Tabs", "an engine to add, without a drive");
    console.plug(1);
    check.home(&mut console, "Tabs", "an engine to add, a drive being read");
    console.import(Report::Scanned {
        drive: DriveId(1),
        scan: ScanId(2),
        found: Some(with_engines(ScanId(2))?),
    });
    for (engine, action) in [(0, "replacing"), (1, "adding")] {
        check.home(
            &mut console,
            "EnginePages",
            &format!("the engines of a drive, on number {engine}"),
        );
        console.press(Action::Accept);
        check.home(&mut console, "EngineDialog", &format!("{action} an engine"));
        console.presses(&[Action::Back, Action::Down]);
    }
    for engine in 2..5 {
        check.home(
            &mut console,
            "EnginePages",
            &format!("the engines of a drive, on number {engine}"),
        );
        console.press(Action::Accept);
        check.view(
            &mut console,
            "NoticeLayer",
            "NoticeLayer",
            &format!("notice of an engine that cannot be added, number {engine}"),
        );
        console.press(Action::Down);
    }
    console.presses(&[Action::Up; 4]);
    console.presses(&[Action::Accept, Action::Right, Action::Accept]);
    console.input(Input::PlayerEngine(player_engines::Report::Progress {
        copied: 400_000_000,
        total: 888_800_000,
    }));
    check.home(&mut console, "EnginePages", "an engine being copied");
    console.press(Action::Accept);
    check.home(
        &mut console,
        "EngineDialog",
        "stopping the copy of an engine",
    );
    for result in [
        Ok(()),
        Err(player_engines::Failure::Interrupted(
            Interruption::DriveRemoved,
        )),
        Err(player_engines::Failure::Refused(Reason::NotEnoughSpace)),
    ] {
        let mut console = Console::new(1, scale)?;
        console.open_engines()?;
        console.press(Action::Accept);
        console.plug(1);
        console.import(Report::Scanned {
            drive: DriveId(1),
            scan: ScanId(2),
            found: Some(with_engines(ScanId(2))?),
        });
        console.presses(&[Action::Accept, Action::Right, Action::Accept]);
        let scene = format!("notice of an engine, {result:?}");
        console.input(Input::PlayerEngine(player_engines::Report::Installed(
            result,
        )));
        check.view(&mut console, "NoticeLayer", "NoticeLayer", &scene);
    }
    engines_of_a_catalogue(check, scale)
}

/// The rows of the engines that a catalogue lists.
fn engines_of_a_catalogue(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    let index = format!(
        "format = 1\nname = \"{GAME}\"\n[[recipe]]\nid = \"new\"\ntitle = \"{ENGINE}\"\n\
         type = \"engine\"\nrevision = 1\n\
         processors = [\"x86_64\", \"aarch64\"]\n\
         file = \"new.bathynomos-recipe\"\nsize = 1\n\
         sha256 = \"{:064}\"\n",
        0
    );
    let index = Answer::new(index.into_bytes(), None)?.index;
    console.input(Input::Catalogue(catalogues::Report::All(vec![Catalogue {
        address: CatalogueAddress::parse(&longest_address()).ok_or("no address")?,
        index: Some(index),
    }])));
    console.open_engines()?;
    console.press(Action::Accept);
    let scene = "an engine of a catalogue";
    check.home(&mut console, "EnginePages", scene);
    console.press(Action::Accept);
    let scene = "an engine of a catalogue whose recipe is on its way";
    check.home(&mut console, "EnginePages", scene);
    Ok(())
}

/// The page that imports the files that an engine needs, from no drive to the copy's end.
fn engine_files(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.open_engine_files()?;
    check.home(
        &mut console,
        "Tabs",
        "the files of an engine, without a drive",
    );
    console.plug(2);
    for drive in ["a drive", "one without a name"] {
        let scene = format!("the drives with the files of an engine, on {drive}");
        check.home(&mut console, "EnginePages", &scene);
        console.press(Action::Down);
    }
    console.presses(&[Action::Up, Action::Accept]);
    for (names, scene) in [
        (None, "a folder that cannot be read"),
        (Some([].as_slice()), "an empty folder"),
        (Some(FILES.as_slice()), "a folder with too much"),
    ] {
        console.folder_read(1, names);
        check.home(&mut console, "EnginePages", scene);
        console.presses(&[Action::Back, Action::Accept]);
    }

    let choose = || -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.open_engine_files()?;
        console.plug(1);
        console.folder_read(1, Some(&FILES));
        Ok(console)
    };
    let mut console = Console::new(1, scale)?;
    console.open_engine_files()?;
    console.plug(1);
    check.home(&mut console, "EnginePages", "a folder being read");
    let mut console = choose()?;
    check.home(&mut console, "EnginePages", "files to import, on a folder");
    console.press(Action::Up);
    check.home(&mut console, "EnginePages", "files to import, none chosen");
    console.press(Action::Accept);
    check.view(
        &mut console,
        "NoticeLayer",
        "NoticeLayer",
        "notice that no file is chosen",
    );
    let import = [
        Action::Down,
        Action::Accept,
        Action::Down,
        Action::Accept,
        Action::Up,
        Action::Up,
        Action::Up,
    ];
    let mut console = choose()?;
    console.presses(&import[..4]);
    check.home(
        &mut console,
        "EnginePages",
        "files to import, on one chosen",
    );
    console.presses(&import[4..]);
    check.home(&mut console, "EnginePages", "files to import, all chosen");
    console.press(Action::Accept);
    console.input(Input::PlayerEngine(player_engines::Report::Progress {
        copied: 400_000_000,
        total: 888_800_000,
    }));
    check.home(&mut console, "EnginePages", "files being imported");
    console.press(Action::Accept);
    check.home(&mut console, "EngineDialog", "stopping the import of files");

    for (end, copied, reason) in [
        (ImportEnd::Completed, 2, None),
        (ImportEnd::Completed, 1, Some(Reason::NotCopied)),
        (ImportEnd::StorageFull, 0, Some(Reason::NotEnoughSpace)),
        (ImportEnd::Interrupted(Interruption::DriveRemoved), 1, None),
    ] {
        let mut console = choose()?;
        console.presses(&import);
        console.press(Action::Accept);
        let not_copied = reason.map(|reason| NotCopied {
            path: Path::new("/run/media/drive-1").join(FILES[1].0),
            reason,
        });
        let scene = format!("files imported, {end:?}, {copied} copied");
        console.input(Input::PlayerEngine(player_engines::Report::Supplied(
            EngineFiles {
                end,
                copied,
                not_copied: not_copied.into_iter().collect(),
            },
        )));
        check.view(&mut console, "NoticeLayer", "NoticeLayer", &scene);
        if reason.is_some() {
            console.presses(&[Action::Down; 2]);
            check.home(&mut console, "EnginePages", &scene);
        }
    }
    Ok(())
}

/// Settings > System > System update, from a drive without any to an end.
fn system_update(check: &mut Check, scale: UiScale) -> Result<()> {
    let version = || VERSION.to_owned();
    let found = || updates::Report::Found {
        drive: DriveId(1),
        version: version(),
        directory: "/run/media/drive".into(),
    };
    let open = || -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.open_section(5);
        console.press(Action::Accept);
        console.plug(1);
        Ok(console)
    };
    let mut console = open()?;
    // Nothing to focus there, nor while the update is applied.
    check.home(&mut console, "UiText", "system update, no update");
    console.input(Input::Update(updates::Report::Untrusted(DriveId(1))));
    check.home(&mut console, "UiText", "system update, a damaged one");

    let mut console = open()?;
    console.input(Input::Update(found()));
    check.home(&mut console, "UpdateStage", "the update found");
    refuse_without_charger(check, &mut console, "UpdateStage", "the update found");
    console.press(Action::Accept);
    console.input(Input::Update(updates::Report::Applying {
        version: version(),
        directory: Some("/run/media/drive".into()),
        progress: 100,
    }));
    check.home(&mut console, "ProgressBar", "the update being applied");
    console.input(Input::Update(updates::Report::Ready { version: version() }));
    check.home(&mut console, "UpdateStage", "the update ready");
    console.press(Action::Back);
    console.presses(&[Action::Down; 3]);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "FactoryResetStage",
        "factory reset with an update ready",
    );

    for failure in [updates::Failure::Damaged, updates::Failure::NotWritten] {
        let mut console = open()?;
        console.input(Input::Update(found()));
        console.press(Action::Accept);
        console.input(Input::Update(updates::Report::Stopped(failure)));
        check.home(
            &mut console,
            "UpdateStage",
            &format!("an update that stopped, {failure:?}"),
        );
    }

    // Online, from the look to the end of a download.
    let looks = |answer: Option<updates::Online>| -> Result<Console> {
        let mut console = open()?;
        console.input(cable());
        if let Some(answer) = answer {
            console.input(Input::Update(updates::Report::Online(answer)));
        }
        Ok(console)
    };
    for answer in [
        None,
        Some(updates::Online::UpToDate),
        Some(updates::Online::Unanswered),
    ] {
        let what = format!("the look for an update online, {answer:?}");
        check.home(&mut looks(answer)?, "UiText", &what);
    }
    let mut console = looks(Some(updates::Online::Newer(version())))?;
    check.home(&mut console, "UpdateStage", "the update online");
    console.press(Action::Accept);
    check.home(&mut console, "ProgressBar", "the update being downloaded");
    let stopped = updates::Report::Stopped(updates::Failure::NotWritten);
    console.input(Input::Update(stopped));
    check.home(&mut console, "UpdateStage", "a download that stopped");
    console.presses(&[Action::Accept, Action::Down]);
    check.home(
        &mut console,
        "SettingsView",
        "settings, looking for updates",
    );
    Ok(())
}

/// A network cable, plugged in.
fn cable() -> Input {
    Input::Network(network::Event::State(Some(network::State {
        wifi: None,
        wired: Some(network::Wired {
            enabled: true,
            link: network::WiredLink::Connected,
        }),
    })))
}

/// The page of the themes, on the first and on the last.
fn themes(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.open_section(0);
    console.press(Action::Accept);
    check.home(&mut console, "ChoicePage", "settings, the first theme");
    console.presses(&[Action::Down; THEMES.len() - 1]);
    check.home(&mut console, "ChoicePage", "settings, the last theme");
    console.presses(&[Action::Accept, Action::Back, Action::Up]);
    check.home(&mut console, "RecentView", "home over a picture");
    Ok(())
}

/// The pages of Settings > Language and region.
fn region(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.open_section(4);
    console.press(Action::Accept);
    check.home(&mut console, "ChoicePage", "settings, languages");
    console.presses(&[Action::Back, Action::Down, Action::Down, Action::Accept]);
    console.read_clock()?;
    check.home(
        &mut console,
        "TimeZonePages",
        "settings, regions of the time zones",
    );
    console.press(Action::Accept);
    check.home(&mut console, "TimeZonePages", "settings, cities");
    console.presses(&[Action::Back, Action::Back, Action::Down, Action::Accept]);
    for row in ["date", "time"] {
        check.home(
            &mut console,
            "SettingsView",
            &format!("settings, clock on the {row}"),
        );
        console.press(Action::Accept);
        console.read_clock()?;
        check.home(
            &mut console,
            "SettingsView",
            &format!("settings, editing the {row}"),
        );
        console.presses(&[Action::Back, Action::Down]);
    }
    console.follow_network_time();
    console.press(Action::Accept);
    check.home(
        &mut console,
        "SettingsView",
        "settings, a clock that the network sets",
    );
    Ok(())
}

/// Settings > Network, its pages and its dialogs.
fn networks(check: &mut Check, scale: UiScale) -> Result<()> {
    let link = |network: NetworkId, link| Some(network::Connection { network, link });
    let secured = |known| network(Security::Passphrase, Some(Signal::Good), known);
    let scenes: [(&str, Wifi); 10] = [
        ("searching", wifi(vec![])),
        ("a new network", wifi(vec![secured(false)?])),
        ("a known network", wifi(vec![secured(true)?])),
        (
            "a network out of range",
            wifi(vec![
                network(Security::Passphrase, None, true)?,
                secured(false)?,
            ]),
        ),
        (
            "a network that needs an account",
            wifi(vec![network(
                Security::Enterprise,
                Some(Signal::Weak),
                false,
            )?]),
        ),
        (
            "a network too old",
            wifi(vec![network(
                Security::Outdated,
                Some(Signal::Fair),
                false,
            )?]),
        ),
        ("connecting", {
            let network = secured(true)?;
            Wifi {
                connection: link(network.id.clone(), Link::Connecting),
                ..wifi(vec![network])
            }
        }),
        ("connected", {
            let network = secured(true)?;
            Wifi {
                connection: link(network.id.clone(), Link::Connected),
                ..wifi(vec![network])
            }
        }),
        ("not responding", {
            let network = secured(true)?;
            Wifi {
                connection: link(network.id.clone(), Link::Silent),
                ..wifi(vec![network])
            }
        }),
        (
            "Wi-Fi blocked",
            Wifi {
                hardware_blocked: true,
                ..wifi(vec![])
            },
        ),
    ];
    for (scene, state) in scenes {
        let mut console = Console::new(1, scale)?;
        console.networks(state);
        console.open_networks();
        let mut settings = |console: &mut Console, shows: &str, place: &str| {
            let scene = format!("settings, Network, {scene}, {place}");
            check.home(console, shows, &scene);
        };
        settings(&mut console, "SettingsView", "a network");
        console.press(Action::Up);
        settings(&mut console, "SettingsView", "Wi-Fi");
        console.press(Action::Up);
        settings(&mut console, "SettingsView", "the wired connection");
        console.press(Action::Up);
        settings(&mut console, "SettingsView", "airplane mode");
        console.presses(&[Action::Down; 4]);
        settings(&mut console, "SettingsView", "the last row");
    }

    let mut console = Console::new(1, scale)?;
    console.open_wifi_without_files();
    check.home(
        &mut console,
        "SettingsView",
        "settings, Wi-Fi without its files",
    );

    let mut console = Console::new(1, scale)?;
    console.networks(wifi(vec![]));
    console.open_networks();
    for _ in 0..10 {
        console.input(Input::Tick);
    }
    check.home(
        &mut console,
        "SettingsView",
        "settings, no network in range",
    );

    for (kind, security) in [("secured", Security::Passphrase), ("open", Security::Open)] {
        let known = network(security, Some(Signal::Good), true)?;
        let mut console = Console::new(1, scale)?;
        console.networks(Wifi {
            connection: link(known.id.clone(), Link::Connected),
            ..wifi(vec![known])
        });
        console.open_networks();
        console.press(Action::Accept);
        check.home(
            &mut console,
            "NetworkPage",
            &format!("settings, page of the {kind} network in use"),
        );
        console.press(Action::Down);
        check.home(
            &mut console,
            "NetworkPage",
            &format!("settings, page of the {kind} network, on Forget"),
        );
        console.press(Action::Accept);
        check.home(
            &mut console,
            "ForgetNetworkDialog",
            &format!("forgetting the {kind} network"),
        );
    }
    let silent = secured(true)?;
    let mut console = Console::new(1, scale)?;
    console.networks(Wifi {
        connection: link(silent.id.clone(), Link::Silent),
        ..wifi(vec![silent])
    });
    console.open_networks();
    console.press(Action::Accept);
    check.home(
        &mut console,
        "NetworkPage",
        "settings, page of a network that does not respond",
    );
    joins(check, scale, &wifi(vec![secured(true)?]))
}

fn device(id: &str, kind: bluetooth::Kind) -> Device {
    Device {
        id: DeviceId(id.to_owned()),
        name: CONTROLLER.to_owned(),
        address: id.to_owned(),
        kind,
        connected: false,
        trusted: true,
    }
}

/// The pages of a connected controller, and the order of the players.
fn controllers(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.open_controllers();
    console.press(Action::Accept);
    check.home(&mut console, "ControllerPage", "the page of a controller");
    console.press(Action::Accept);
    for axis in [
        TestAxis::LeftX,
        TestAxis::LeftY,
        TestAxis::RightX,
        TestAxis::RightY,
        TestAxis::L2,
        TestAxis::R2,
    ] {
        let value = if matches!(axis, TestAxis::L2 | TestAxis::R2) {
            100
        } else {
            -100
        };
        console.input(Input::Test(TestEvent::Axis { axis, value }));
    }
    check.home(
        &mut console,
        "ControllerTestPage",
        "the test of a controller",
    );

    let mut console = Console::new(1, scale)?;
    console.suspend();
    console.open_controllers();
    console.press(Action::Accept);
    check.home(
        &mut console,
        "ControllerPage",
        "the page of a controller, with a game open",
    );

    let mut console = Console::new(1, scale)?;
    console.open_order_row();
    console.press(Action::Accept);
    console.input(Input::PressedOn {
        controller: 2,
        action: Action::Accept,
    });
    check.home(&mut console, "PlayerOrderStage", "the order of the players");
    Ok(())
}

/// Settings > Sound with headphones, and the pairing of others.
fn headphones(check: &mut Check, scale: UiScale) -> Result<()> {
    let paired = || vec![device("paired", bluetooth::Kind::Audio)];
    let mut console = Console::new(1, scale)?;
    console.bluetooth(paired());
    console.open_headphones_row();
    check.home(&mut console, "SettingsView", "settings, pairing headphones");
    console.press(Action::Down);
    check.home(&mut console, "SettingsView", "settings, paired headphones");

    let pairing = || -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.bluetooth(paired());
        console.open_headphones_row();
        console.press(Action::Accept);
        Ok(console)
    };
    let mut console = pairing()?;
    check.home(&mut console, "Spinner", "searching for headphones");
    for _ in 0..30 {
        console.input(Input::Tick);
    }
    check.home(&mut console, "Spinner", "no headphones found yet");
    console.input(Input::Bluetooth(Event::SearchFailed(Failure::Other)));
    check.home(&mut console, "UiText", "a search of headphones that failed");
    Ok(())
}

/// Settings > Controllers, the page of a device and the pairing of others.
fn devices(check: &mut Check, scale: UiScale) -> Result<()> {
    let paired = || {
        vec![
            device("paired", bluetooth::Kind::Gamepad),
            device("typed", bluetooth::Kind::Keyboard),
        ]
    };
    let mut console = Console::new(1, scale)?;
    console.bluetooth(paired());
    console.open_pairing_row();
    check.home(
        &mut console,
        "SettingsView",
        "settings, pairing a controller",
    );
    console.press(Action::Down);
    check.home(&mut console, "SettingsView", "settings, a paired device");
    console.press(Action::Accept);
    check.home(&mut console, "ControllerPage", "the page of a device");
    console.press(Action::Accept);
    check.home(&mut console, "ForgetDeviceDialog", "forgetting a device");

    let found = [
        device("found", bluetooth::Kind::Gamepad),
        device("keys", bluetooth::Kind::Keyboard),
    ];
    let pairing = || -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.bluetooth(paired());
        console.open_pairing_row();
        console.press(Action::Accept);
        Ok(console)
    };
    let mut console = pairing()?;
    check.home(&mut console, "Spinner", "searching for controllers");
    for _ in 0..30 {
        console.input(Input::Tick);
    }
    check.home(&mut console, "Spinner", "no controller found yet");
    console.input(Input::Bluetooth(Event::SearchFailed(Failure::Other)));
    check.home(&mut console, "UiText", "a search that failed");
    let mut console = pairing()?;
    console.input(Input::Bluetooth(Event::SearchFailed(Failure::Blocked)));
    check.home(&mut console, "UiText", "Bluetooth blocked");

    let connecting = || -> Result<Console> {
        let mut console = pairing()?;
        console.input(Input::Bluetooth(Event::Found(found.to_vec())));
        console.press(Action::Accept);
        Ok(console)
    };
    check.home(&mut connecting()?, "PairingStage", "pairing a device");
    let mut console = connecting()?;
    console.input(Input::Bluetooth(Event::PairingEnded {
        device: found[0].id.clone(),
        result: Err(Failure::NoAnswer),
    }));
    check.home(&mut console, "PairingStage", "a device not paired");
    let device = found[0].clone();
    let code = Code::new("888888");
    for (event, shows) in [
        (
            Event::Confirm {
                device: device.clone(),
                code: code.clone(),
            },
            "CompareCodeDialog",
        ),
        (Event::ShowCode { device, code }, "TypeCodeDialog"),
    ] {
        let mut console = connecting()?;
        console.input(Input::Bluetooth(event));
        check.home(&mut console, shows, &format!("a code to pair, {shows}"));
    }
    Ok(())
}

/// Settings > Network > My devices, and the screens that add one.
fn my_devices(check: &mut Check, scale: UiScale) -> Result<()> {
    let id = |n| home_devices::DeviceId([n; 32]);
    let device = |n, kind, seen, added_by: Option<_>| home_devices::Device {
        id: id(n),
        kind,
        name: DEVICE.into(),
        seen,
        depends_on: added_by.into_iter().collect(),
    };
    let last_seen = Seen::At(SystemTime::now());
    let player = |n| -> Result<home_devices::Player> {
        let profile = console::profile(n)?;
        Ok(home_devices::Player {
            id: profile.id,
            name: bathynomos_library::ProfileName::Chosen(PROFILE.into()),
            avatar: profile.avatar,
        })
    };
    let unknown = |n, plays_on| -> Result<home_devices::UnknownPlayer> {
        Ok(home_devices::UnknownPlayer {
            player: player(n)?,
            plays_on,
            same_as: vec![player(3)?],
        })
    };
    let console_kind = home_devices::DeviceKind::Console;
    let server_kind = home_devices::DeviceKind::Server;
    let home = home_devices::Home {
        name: DEVICE.into(),
        shows_games: true,
        devices: vec![
            device(1, console_kind, last_seen, None),
            device(2, server_kind, Seen::Now, Some(id(1))),
            device(3, console_kind, Seen::Never, Some(id(1))),
        ],
        friends: vec![home_devices::Friend {
            id: id(4),
            name: DEVICE.into(),
            seen: last_seen,
        }],
        removed: vec![home_devices::Removed {
            name: DEVICE.into(),
            accepted_by: vec![DEVICE.into(), DEVICE.into()],
        }],
        undecided: vec![device(5, console_kind, last_seen, None)],
        players: vec![
            unknown(1, PlaysOn::Console(DEVICE.into()))?,
            unknown(2, PlaysOn::ThisConsole)?,
            unknown(4, PlaysOn::AnotherConsole)?,
        ],
    };
    let report = |report| Input::HomeDevices(report);
    let open = |home: home_devices::Home| -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.networks(wifi(Vec::new()));
        console.input(report(home_devices::Report::Home(Box::new(home))));
        console.open_networks();
        Ok(console)
    };

    let mut console = open(home.clone())?;
    check.home(&mut console, "MenuRow", "settings, Network, my devices");
    console.press(Action::Accept);
    let rows = 12;
    for row in 0..rows {
        let scene = format!("my devices, row {row}");
        check.home(&mut console, "RowsPage", &scene);
        if row != rows - 1 {
            console.press(Action::Down);
        }
    }
    console.press(Action::Accept);
    check.home(&mut console, "LeaveDevicesDialog", "my devices, leaving");
    // The pages of the players, of a device that added others, and of the one that waits
    // for an answer.
    for (row, scene, rows) in [
        (0, "a player of another console", 3),
        (1, "a player of this console", 3),
        (2, "a player of one of the other consoles", 3),
        (3, "a device to keep or not", 2),
        (4, "a device", 2),
    ] {
        let mut console = open(home.clone())?;
        console.press(Action::Accept);
        console.presses(&vec![Action::Down; row]);
        console.press(Action::Accept);
        for place in 0..rows {
            let scene = format!("my devices, {scene}, row {place}");
            check.home(&mut console, "RowsPage", &scene);
            if place != rows - 1 {
                console.press(Action::Down);
            }
        }
    }
    let mut console = open(home)?;
    console.press(Action::Accept);
    console.presses(&[Action::Down; 4]);
    console.presses(&[Action::Accept, Action::Down, Action::Accept]);
    check.home(&mut console, "RowsPage", "my devices, what a device added");
    console.presses(&[Action::Down, Action::Down, Action::Accept]);
    check.home(&mut console, "RemoveDeviceDialog", "my devices, removing");
    adding_a_device(check, &open)
}

/// "All my games", with games of a device that is on, of one that is off, on their way, and
/// that do not run here.
fn all_my_games(check: &mut Check, scale: UiScale) -> Result<()> {
    let now = SystemTime::now();
    let days = |days: u64| now - Duration::from_secs(days * 86_400);
    let id = |n| home_devices::DeviceId([n; 32]);
    let device = |n, kind, seen| home_devices::Device {
        id: id(n),
        kind,
        name: DEVICE.into(),
        seen,
        depends_on: Vec::new(),
    };
    let home = home_devices::Home {
        devices: vec![
            device(1, home_devices::DeviceKind::Console, Seen::Now),
            device(2, home_devices::DeviceKind::Console, Seen::At(days(3))),
            device(3, home_devices::DeviceKind::Server, Seen::At(days(3))),
        ],
        ..home_devices::Home::default()
    };
    let version = |n, on: u8| home_devices::ElsewhereVersion {
        id: home_devices::VersionId([n; 32]),
        size: 987_600_000_000,
        added: days(400),
        devices: vec![id(on)],
    };
    let player = console::profile(0)?.id;
    let game = |n: u8, on: u8, runs| -> Result<home_devices::ElsewhereGame> {
        Ok(home_devices::ElsewhereGame {
            id: format!("{:064x}", 0xe000 + u32::from(n)).parse()?,
            title: GAME.into(),
            system: Some(bathynomos_games::SystemId::Psp),
            runs,
            cover: None,
            versions: vec![version(n, on)],
            plays: Vec::new(),
        })
    };
    let yes = home_devices::Runs::Yes;
    let mut games = vec![
        game(1, 1, yes)?,
        game(2, 2, yes)?,
        game(3, 3, yes)?,
        game(4, 1, yes)?,
        game(5, 1, home_devices::Runs::No)?,
        game(6, 1, home_devices::Runs::WithNewerBathynomos)?,
        game(7, 1, yes)?,
    ];
    for (played, hours) in [(0, 0), (1, 5), (2, 24 * 9), (3, 24 * 400)] {
        games[played].plays.push(home_devices::ElsewherePlay {
            player,
            last: now - Duration::from_secs(hours * 3600),
            time: Duration::from_secs(4_000_000),
            console: DEVICE.into(),
        });
    }
    games[6].versions.push(version(8, 2));
    let transfer = |n: usize, state| home_devices::HomeTransfer {
        game: games[n].id,
        version: games[n].versions[0].id,
        title: GAME.into(),
        cover: None,
        size: 987_600_000_000,
        received: 1,
        from: DEVICE.into(),
        state,
    };
    let open = |home: &home_devices::Home, games: &[home_devices::ElsewhereGame]| {
        let mut console = Console::new(1, scale)?;
        console.input(Input::HomeDevices(home_devices::Report::Home(Box::new(
            home.clone(),
        ))));
        let games = home_devices::Report::Elsewhere(games.into());
        console.input(Input::HomeDevices(games));
        console.presses(&[Action::Down, Action::Accept, Action::Down]);
        Ok::<_, Box<dyn Error>>(console)
    };
    let mut console = open(&home, &games)?;
    check.home(&mut console, "AddView", "all my games, on Add");
    console.press(Action::Accept);
    for place in 0..4 {
        let scene = format!("all my games, continue, tile {place}");
        check.home(&mut console, "ElsewhereView", &scene);
        console.press(Action::Right);
    }
    check.home(&mut console, "LibraryTile", "all my games, see all");
    console.press(Action::Down);
    check.home(&mut console, "ElsewhereView", "all my games, never played");
    console.press(Action::Option);
    check.home(&mut console, "ElsewherePage", "all my games, one of them");
    console.press(Action::Back);
    console.press(Action::R1);
    for place in 0..games.len() {
        let scene = format!("all my games, grid, tile {place}");
        check.home(&mut console, "ElsewhereView", &scene);
        console.press(Action::Right);
    }
    console.press(Action::Action);
    for row in 0..14 {
        let scene = format!("all my games, sorting, row {row}");
        check.home(&mut console, "SortingPanel", &scene);
        console.press(Action::Down);
    }
    let mut console = open(&home, &games[6..])?;
    console.presses(&[Action::Accept, Action::Accept]);
    check.home(
        &mut console,
        "ChooseVersionDialog",
        "all my games, versions",
    );
    let mut console = open(&home, &games[4..5])?;
    console.presses(&[Action::Accept, Action::Accept]);
    check.home(&mut console, "ElsewherePage", "all my games, cannot run");

    let states = [
        home_devices::HomeTransferState::WaitingForDevice,
        home_devices::HomeTransferState::Failed(home_devices::HomeTransferFailure::Gone),
    ];
    for (row, state) in states.into_iter().enumerate() {
        let mut console = open(&home, &games[..1])?;
        let transfers = home_devices::Report::Transfers(vec![transfer(0, state)]);
        console.input(Input::HomeDevices(transfers));
        console.press(Action::Accept);
        let scene = format!("all my games, on its way {row}");
        check.home(&mut console, "ElsewhereView", &scene);
        console.press(Action::Accept);
        check.home(&mut console, "DownloadsView", &scene);
        console.press(Action::Option);
        check.home(&mut console, "TransferOptions", &scene);
    }

    let mut console = open(&home, &games[1..2])?;
    console.presses(&[Action::Accept, Action::R1, Action::R1]);
    check.home(&mut console, "StageTemplate", "all my games, none on");
    for (scene, home) in [
        ("nothing to download", home),
        ("no other device", home_devices::Home::default()),
    ] {
        let mut console = open(&home, &[])?;
        console.press(Action::Accept);
        check.home(
            &mut console,
            "StageTemplate",
            &format!("all my games, {scene}"),
        );
    }
    Ok(())
}

/// The questions about a save that another console made.
fn saves_of_consoles(check: &mut Check, scale: UiScale) -> Result<()> {
    let shared = home_devices::Home {
        devices: vec![home_devices::Device {
            id: home_devices::DeviceId([1; 32]),
            kind: home_devices::DeviceKind::Console,
            name: DEVICE.into(),
            seen: Seen::Now,
            depends_on: Vec::new(),
        }],
        ..home_devices::Home::default()
    };
    let shares = |console: &mut Console| {
        let home = home_devices::Report::Home(Box::new(shared.clone()));
        console.input(Input::HomeDevices(home));
    };
    let game = console::game(0)?.id;
    let player = console::profile(0)?.id;
    let state = |state| Input::HomeDevices(home_devices::Report::Save(player, game, state));
    let save = |number: u8| home_devices::HomeSave {
        id: home_devices::SaveId([number; 16]),
        console: (number > 0).then(|| DEVICE.to_owned()),
        written: SystemTime::now(),
        played: Duration::from_secs(4_000_000),
        is_deletion: number == 1,
    };
    for count in [2, 12] {
        let mut console = Console::new(3, scale)?;
        shares(&mut console);
        console.press(Action::Accept);
        let saves = (0..count).map(save).collect();
        console.input(state(home_devices::SaveState::Differ(saves)));
        for row in 0..count.min(3) {
            let scene = format!("{count} saves to choose from, row {row}");
            check.home(&mut console, "ChooseSaveDialog", &scene);
            console.press(Action::Down);
        }
    }
    let mut console = Console::new(3, scale)?;
    shares(&mut console);
    console.press(Action::Accept);
    console.input(state(home_devices::SaveState::Arriving(DEVICE.into())));
    console.input(Input::Tick);
    check.home(&mut console, "HintBar", "a save on its way");
    let scene = "notice of a save on its way";
    check.view(&mut console, "NoticeLayer", "NoticeLayer", scene);

    let proposed = home_devices::Report::Proposed(vec![home_devices::ProposedGame {
        from: home_devices::DeviceId([1; 32]),
        console: DEVICE.into(),
        game: console::game(4)?.id,
        version: home_devices::VersionId([1; 32]),
        title: GAME.into(),
        cover: None,
        size: 123_456_789_000,
    }]);
    let mut console = Console::new(3, scale)?;
    shares(&mut console);
    console.press(Action::Option);
    console.input(Input::HomeDevices(proposed));
    let scene = "notice of a game that a console sends";
    check.view(&mut console, "NoticeLayer", "NoticeLayer", scene);
    console.press(Action::Back);
    check.home(
        &mut console,
        "TakeGameDialog",
        "a game that a console sends",
    );
    console.press(Action::Right);
    let scene = "a game that a console sends, accepting it";
    check.home(&mut console, "TakeGameDialog", scene);

    let mut console = Console::new(3, scale)?;
    console.suspend();
    shares(&mut console);
    let further = home_devices::Report::WentFurther(player, game, Some(DEVICE.into()));
    console.input(Input::HomeDevices(further));
    console.press(Action::Accept);
    check.home(
        &mut console,
        "WentFurtherDialog",
        "a game that went further",
    );
    console.press(Action::Right);
    let scene = "a game that went further, the other save";
    check.home(&mut console, "WentFurtherDialog", scene);
    storage_in_a_home(check, scale, &shared)
}

/// The storage with the saves of games that only other devices have, and what deleting a save
/// asks beside them.
fn storage_in_a_home(check: &mut Check, scale: UiScale, home: &home_devices::Home) -> Result<()> {
    let mut console = Console::new(3, scale)?;
    for report in [
        home_devices::Report::Home(Box::new(home.clone())),
        home_devices::Report::Carried(987_600_000),
    ] {
        console.input(Input::HomeDevices(report));
    }
    console.open_storage(vec![save(0, Some(GAME))?], 300_000_000_000);
    check.home(&mut console, "SettingsView", "a storage with carried saves");
    console.presses(&[Action::Down, Action::Accept, Action::Accept]);
    for button in ["cancel", "here", "everywhere"] {
        let scene = format!("deleting a save of several devices, {button}");
        check.home(&mut console, "DeleteSaveDialog", &scene);
        console.press(Action::Down);
    }
    Ok(())
}

fn adding_a_device(
    check: &mut Check,
    open: &dyn Fn(home_devices::Home) -> Result<Console>,
) -> Result<()> {
    let report = |report| Input::HomeDevices(report);
    let other = |kind| home_devices::Other {
        kind,
        name: DEVICE.into(),
    };
    let add = || -> Result<Console> {
        let mut console = open(home_devices::Home::default())?;
        console.presses(&[Action::Accept, Action::Accept]);
        Ok(console)
    };
    let mut stage = |console: &mut Console, scene: &str| {
        check.home(
            console,
            "AddDeviceStage",
            &format!("adding a device, {scene}"),
        );
    };
    let mut console = add()?;
    stage(&mut console, "none found");
    console.input(report(home_devices::Report::Found(
        (0..20)
            .map(|n| home_devices::Found {
                id: home_devices::FoundId(n),
                name: DEVICE.into(),
            })
            .collect(),
    )));
    stage(&mut console, "many found");
    console.press(Action::Accept);
    stage(&mut console, "meeting");
    let digits = home_devices::Digits([4, 8, 2, 9, 1, 3]);
    let console_kind = home_devices::DeviceKind::Console;
    console.input(report(home_devices::Report::Compare(
        digits.clone(),
        other(console_kind),
    )));
    stage(&mut console, "the digits");
    console.press(Action::Up);
    stage(&mut console, "the same digits");
    console.press(Action::Accept);
    stage(&mut console, "waiting for the other");
    for (kind, scene) in [
        (console_kind, "a console"),
        (home_devices::DeviceKind::Server, "a server"),
    ] {
        let mut console = add()?;
        console.input(report(home_devices::Report::Compare(
            digits.clone(),
            other(kind),
        )));
        console.presses(&[Action::Up, Action::Accept]);
        console.input(report(home_devices::Report::Agreed(other(kind))));
        stage(&mut console, scene);
        console.press(Action::Down);
        stage(&mut console, &format!("{scene}, the last choice"));
        console.press(Action::Accept);
        stage(&mut console, &format!("{scene}, being kept"));
    }
    for failure in [
        NotAdded::DigitsDiffer,
        NotAdded::Refused,
        NotAdded::SameConsole,
        NotAdded::Lost,
        NotAdded::NotFound,
        NotAdded::InAnotherHome,
        NotAdded::Failed,
    ] {
        let mut console = add()?;
        console.input(report(home_devices::Report::Compare(
            digits.clone(),
            other(console_kind),
        )));
        console.input(report(home_devices::Report::NotAdded(failure)));
        stage(&mut console, &format!("{failure:?}"));
    }
    Ok(())
}

/// What airplane mode changes in Settings.
fn airplane_mode(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(1, scale)?;
    console.networks(wifi(vec![]));
    console.bluetooth(vec![]);
    console.open_section(3);
    console.press(Action::Accept);
    check.home(&mut console, "SettingsView", "settings, in airplane mode");
    console.press(Action::Down);
    check.home(
        &mut console,
        "SettingsView",
        "settings, Bluetooth in airplane mode",
    );
    console.press(Action::Accept);
    console.press(Action::Up);
    check.home(
        &mut console,
        "SettingsView",
        "settings, airplane mode with Bluetooth on",
    );
    Ok(())
}

/// The dialogs of a join and its text entries, from the page of the known network
/// of `wifi`.
fn joins(check: &mut Check, scale: UiScale, wifi: &Wifi) -> Result<()> {
    let joining = || -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.networks(wifi.clone());
        console.open_networks();
        console.presses(&[Action::Accept; 2]);
        Ok(console)
    };
    let joined = &wifi.networks[0];
    check.home(&mut joining()?, "JoinDialog", "joining a network");
    for reason in [
        network::Failure::OutOfRange,
        network::Failure::NoAddress,
        network::Failure::Other,
        network::Failure::WrongPassphrase,
    ] {
        let mut console = joining()?;
        console.networks(Wifi {
            failure: Some(network::JoinFailure {
                network: joined.id.clone(),
                reason,
            }),
            ..wifi.clone()
        });
        let shows = if reason == network::Failure::WrongPassphrase {
            "Keyboard"
        } else {
            "JoinFailedDialog"
        };
        check.home(&mut console, shows, &format!("a join failed, {reason:?}"));
    }
    let refused = |console: &mut Console, refusal| {
        let command = network::Command::Join {
            network: joined.id.clone(),
            passphrase: None,
        };
        console.input(Input::Network(network::Event::Refused(command, refusal)));
    };
    let mut console = joining()?;
    refused(&mut console, network::Refusal::LessProtected);
    check.home(
        &mut console,
        "JoinFailedDialog",
        "a less protected network in range",
    );
    let mut console = joining()?;
    refused(&mut console, network::Refusal::PassphraseNeeded);
    check.home(&mut console, "Keyboard", "text entry, a network's password");

    let mut console = Console::new(1, scale)?;
    console.networks(wifi.clone());
    console.open_networks();
    console.presses(&[Action::Down, Action::Accept]);
    check.home(&mut console, "Keyboard", "text entry, a network's name");
    for typed in NETWORK.chars() {
        console.input(Input::Typing(text_entry::Input::Typed(typed)));
    }
    console.press(Action::Option);
    check.home(&mut console, "JoinDialog", "looking for a network");
    console.input(Input::Network(network::Event::Found {
        ssid: joined.id.ssid.clone(),
        network: None,
    }));
    check.home(&mut console, "JoinFailedDialog", "a name not found");
    Ok(())
}

fn library(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::with_platforms(ROW_SLOTS + 3, scale)?;
    console.presses(&[Action::Right; ROW_SLOTS]);
    console.press(Action::Accept);
    console.open_options(0);
    check.home(&mut console, "GamePage", "page of a favourite");
    console.press(Action::Right);
    check.home(&mut console, "GamePage", "leaving the favourites");
    console.press(Action::Option);
    for tab in ["all games", "favourites", "games added last", "two screens"] {
        check.home(&mut console, "LibraryView", tab);
        console.press(Action::R1);
    }
    console.presses(&[Action::L1; 3]);

    console.press(Action::Action);
    check.home(&mut console, "SortingPanel", "sort and filter");
    console.presses(&[Action::Down; 3]);
    console.press(Action::Accept);
    check.home(&mut console, "SortingPanel", "games never played alone");
    console.press(Action::Action);
    check.home(&mut console, "LibraryView", "library, filtered");
    console.press(Action::Action);
    // Past the filter and the choice of every platform.
    console.presses(&[Action::Down; 5]);
    for _ in PLATFORMS {
        console.press(Action::Accept);
        check.home(&mut console, "SortingPanel", "a platform chosen");
        console.press(Action::Down);
    }
    check.home(&mut console, "SortingPanel", "putting back the library");

    let mut console = Console::new(ROW_SLOTS + 1, scale)?;
    console.presses(&[Action::Right; ROW_SLOTS]);
    console.press(Action::Accept);
    for index in 0..=ROW_SLOTS {
        console.record(index)?;
    }
    console.press(Action::Action);
    console.presses(&[Action::Down; 3]);
    console.presses(&[Action::Accept, Action::Back]);
    check.home(&mut console, "Tabs", "library without a result");
    Ok(())
}

/// Goes from the layout down the left side of the drawing, then across and
/// down the other.
fn controller_buttons(check: &mut Check, console: &mut Console, page: &str, sides: [usize; 2]) {
    let [left, right] = sides;
    console.press(Action::Down);
    for button in 0..left + right {
        check.home(console, "GameButtons", &format!("{page}, button {button}"));
        if button + 1 == left {
            console.press(Action::Right);
            console.presses(&vec![Action::Up; left - 1]);
        } else {
            console.press(Action::Down);
        }
    }
}

/// The page of a game's buttons, on each layout and each button.
fn buttons(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(3, scale)?;
    console.suspend();
    console.open_options(2);
    console.press(Action::Accept);
    for layout in ["the console's", "original", "matching"] {
        check.home(
            &mut console,
            "GameButtons",
            &format!("buttons, {layout} layout"),
        );
        console.press(Action::Right);
    }
    controller_buttons(check, &mut console, "buttons", CONTROLLER_BUTTONS);
    console.press(Action::Accept);
    check.home(&mut console, "ChooseButtonDialog", "choosing a button");
    console.press(Action::Up);
    check.home(
        &mut console,
        "ChooseButtonDialog",
        "choosing the button of another",
    );
    console.press(Action::Accept);
    check.home(&mut console, "GameButtons", "buttons, a layout of its own");
    Ok(())
}

/// The page of the buttons of a machine that has a sheet.
fn machines(check: &mut Check, scale: UiScale) -> Result<()> {
    for (name, sides) in MACHINES {
        let mut console = on_the_buttons_of(name, scale)?;
        let page = format!("buttons of the {name}");
        controller_buttons(check, &mut console, &page, sides);
    }

    // The longest name beside a word.
    let (name, [left, _]) = MACHINES[1];
    let mut console = on_the_buttons_of(name, scale)?;
    console.presses(&vec![Action::Down; left]);
    console.press(Action::Accept);
    // From the first of the list to the one of the top.
    console.presses(&[Action::Up; Position::ALL.len()]);
    console.presses(&[Action::Down; 3]);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "GameButtons",
        "buttons, one with a word moved",
    );

    let (name, [left, _]) = MACHINES[0];
    let mut console = on_the_buttons_of(name, scale)?;
    // The last one on the left is on the back.
    console.presses(&vec![Action::Down; left]);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "ChooseButtonDialog",
        "choosing a button on the back",
    );
    console.press(Action::Down);
    check.home(
        &mut console,
        "ChooseButtonDialog",
        "choosing a button to repeat",
    );
    console.press(Action::Accept);
    check.home(&mut console, "GameButtons", "buttons, one on the back");
    Ok(())
}

fn on_the_buttons_of(machine: &str, scale: UiScale) -> Result<Console> {
    let mut console = Console::new(3, scale)?;
    let machine = sheet::read(Path::new(console::CONTROLLERS), machine)?;
    console.input(Input::Machine(Some(Arc::new(machine))));
    console.open_options(1);
    console.press(Action::Accept);
    Ok(console)
}

fn options(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(3, scale)?;
    console.suspend();
    console.open_options(0);
    check.home(&mut console, "GamePage", "page of a game");

    let mut console = Console::new(3, scale)?;
    console.suspend();
    console.open_options(1);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "ConfirmDialog",
        "closing a game from its page",
    );
    let mut console = Console::new(3, scale)?;
    console.presses(&[Action::Right; 2]);
    console.open_options(0);
    check.home(&mut console, "GamePage", "page of a game never played");
    console.presses(&[Action::Right; 2]);
    console.press(Action::Accept);
    check.home(&mut console, "RemoveGameDialog", "removing a game");

    let mut console = Console::with_profiles(3, 2, scale)?;
    console.open_options(2);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "RemoveGameDialog",
        "removing a game of several players",
    );
    console.presses(&[Action::Right, Action::Accept]);
    check.home(&mut console, "RecentView", "home without the game removed");
    Ok(())
}

/// What was added to a game: the button of its page, the page it opens, and its dialogs.
fn additions(check: &mut Check, scale: UiScale) -> Result<()> {
    const VERSION: &str = "2027.01.15.123456";
    let id = windows_game(1)?.id;
    let addition = |index: usize| Addition {
        name: if index.is_multiple_of(2) {
            GAME.to_owned()
        } else {
            "Island".to_owned()
        },
        kind: [None, Some(TitleKind::Update), Some(TitleKind::AddOn)][index % 3],
        version: index.is_multiple_of(3).then(|| VERSION.to_owned()),
        added: SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    };
    let open = |profiles, added, previous| -> Result<Console> {
        let mut console = Console::for_windows(3, profiles, scale)?;
        console.presses(&[Action::Right, Action::Option]);
        console.import(Report::Additions {
            id,
            additions: Some(Additions {
                version: Some(VERSION.to_owned()),
                added: (0..added).map(addition).collect(),
                previous,
            }),
        });
        Ok(console)
    };
    let previous = |version: Option<&str>| {
        Some(PreviousVersion {
            version: version.map(str::to_owned),
            size: 123_456_789_000,
        })
    };
    for profiles in [1, 2] {
        let mut console = open(profiles, 30, previous(Some(VERSION)))?;
        check.home(
            &mut console,
            "GamePage",
            "the page of a game with additions",
        );
        console.press(Action::Right);
        console.press(Action::Accept);
        check.home(&mut console, "GameAdditions", "what was added to a game");
        console.press(Action::Accept);
        check.home(
            &mut console,
            "GoBackDialog",
            &format!("going back to the previous version, {profiles} profiles"),
        );
        console.presses(&[Action::Back, Action::Down]);
        check.home(&mut console, "GameAdditions", "additions, the second row");
        console.press(Action::Accept);
        check.home(
            &mut console,
            "DeletePreviousDialog",
            "deleting the previous version",
        );
        console.press(Action::Back);
        console.presses(&[Action::Down; 30]);
        check.home(&mut console, "GameAdditions", "additions, scrolled");
    }
    let mut console = open(1, 1, None)?;
    console.presses(&[Action::Right, Action::Accept]);
    check.home(
        &mut console,
        "GameAdditions",
        "additions without a previous version",
    );
    let mut console = open(1, 0, previous(None))?;
    console.presses(&[Action::Right, Action::Accept, Action::Accept]);
    check.home(
        &mut console,
        "GoBackDialog",
        "going back to a version without a number",
    );
    for (report, scene) in [
        (Report::WentBack { id, game: None }, "going back"),
        (
            Report::PreviousDeleted { id, deleted: false },
            "deleting the previous version",
        ),
    ] {
        let mut console = Console::for_windows(3, 1, scale)?;
        console.import(report);
        let scene = format!("notice of {scene}, failed");
        check.view(&mut console, "NoticeLayer", "NoticeLayer", &scene);
    }
    Ok(())
}

fn apps(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::with_apps(3, 1, 2, scale)?;
    check.home(&mut console, "RecentView", "home on an app");
    console.open_options(0);
    check.home(&mut console, "GamePage", "page of an app");
    console.press(Action::Right);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "RemoveGameDialog",
        "removing an app of several players",
    );

    let mut console = Console::with_apps(3, 1, 1, scale)?;
    console.presses(&[Action::Right; 2]);
    console.open_options(0);
    check.home(&mut console, "GamePage", "page of an app never opened");
    console.press(Action::Right);
    console.press(Action::Accept);
    check.home(&mut console, "RemoveGameDialog", "removing an app");

    let mut console = Console::with_apps(3, 1, 1, scale)?;
    check.companion_title(&mut console, "companion with an app opened");
    console.presses(&[Action::Right, Action::Right]);
    check.companion_title(&mut console, "companion with an app never opened");

    let mut console = Console::with_apps(3, 1, 1, scale)?;
    console.play();
    check.companion(&mut console, "companion during an app");
    console.press(Action::Quick);
    check.quick_access(&mut console, "Quick access over an app");
    for error in [SaveError::NoSpace, SaveError::Failed] {
        console.input(Input::SaveError(Some(error)));
        console.focus_close();
        console.press(Action::Accept);
        check.menu(
            &mut console,
            "ConfirmDialog",
            "closing an app that cannot save",
        );
        console.press(Action::Back);
    }

    let mut console = Console::with_apps(3, 1, 1, scale)?;
    console.suspend();
    console.presses(&[Action::Right, Action::Accept]);
    check.home(
        &mut console,
        "ConfirmDialog",
        "closing an app to open another",
    );

    let mut console = Console::with_apps(3, ROW_SLOTS, 1, scale)?;
    console.presses(&[Action::Right; ROW_SLOTS]);
    check.home(
        &mut console,
        "RecentView",
        "home on the Library tile, with apps",
    );
    console.press(Action::Accept);
    check.home(
        &mut console,
        "LibraryView",
        "games beside apps in the library",
    );
    // The last tab.
    console.presses(&[Action::R1; 2]);
    check.home(&mut console, "LibraryView", "apps in the library");
    console.presses(&[Action::Back, Action::Left]);
    check.companion_title(&mut console, "companion with a game, after the apps");
    Ok(())
}

fn profiles(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::with_profiles(3, MAX_PROFILES - 1, scale)?;
    console.press(Action::Up);
    check.home(&mut console, "ProfileButton", "home on the profile button");
    console.press(Action::Accept);
    check.home(&mut console, "ProfileTiles", "profiles");
    console.presses(&[Action::Right, Action::Action]);
    check.home(&mut console, "ProfilePage", "the page of a profile");
    console.presses(&[Action::Down; 5]);
    console.press(Action::Accept);
    check.home(&mut console, "RemoveProfileDialog", "removing a profile");
    console.presses(&[Action::Back, Action::Up, Action::Accept]);
    check.home(
        &mut console,
        "EraseActivityDialog",
        "erasing the activity of a profile",
    );
    console.presses(&[
        Action::Back,
        Action::Up,
        Action::Up,
        Action::Up,
        Action::Accept,
    ]);
    check.home(&mut console, "AvatarGrid", "the first pictures of profiles");
    console.presses(&[Action::R1; COLLECTIONS.len() - 1]);
    check.home(&mut console, "AvatarGrid", "the last pictures of profiles");

    let mut console = Console::with_profiles(3, MAX_PROFILES, scale)?;
    console.suspend();
    console.presses(&[Action::Up, Action::Accept, Action::Right, Action::Accept]);
    check.home(
        &mut console,
        "ConfirmDialog",
        "closing a game to change the profile",
    );

    for profiles in [2, MAX_PROFILES] {
        let mut console = Console::turned_on(profiles, scale)?;
        let scene = format!("who plays, of {profiles} profiles");
        check.home(&mut console, "ProfileTiles", &scene);
        let theme = (THEMES.iter().find(|theme| theme.picture.is_some())).ok_or("no picture")?;
        console.input(Input::Profile(ProfileReport::ThemeSet {
            profile: console::profile(0)?.id,
            theme: theme.name,
        }));
        check.home(
            &mut console,
            "ProfileTiles",
            &format!("{scene}, over a picture"),
        );
    }
    Ok(())
}

/// The achievements of a player who turned them on, from the button of home and from the
/// page of the profile, with an account and without one.
fn achievements(check: &mut Check, scale: UiScale) -> Result<()> {
    let player = console::profile(0)?.id;
    let turned_on = ProfileReport::AchievementsShown {
        profile: player,
        shown: true,
    };
    let account = |is_refused| {
        Some(Signed {
            name: "WWWWWWWWWWWWWWWWWWWW".into(),
            is_refused,
        })
    };
    let overview =
        |account, games| Unlocks::Overview(player, Box::new(Overview { account, ..games }));
    let mut console = Console::new(12, scale)?;
    console.input(Input::Profile(turned_on.clone()));
    console.presses(&[Action::Down, Action::Right]);
    check.home(&mut console, "RecentView", "home on the achievements");
    console.press(Action::Accept);
    console.input(Input::Achievements(overview(None, Overview::default())));
    check.home(
        &mut console,
        "AllAchievements",
        "no achievements, without an account",
    );
    console.input(Input::Achievements(overview(
        account(false),
        Overview::default(),
    )));
    check.home(
        &mut console,
        "AllAchievements",
        "no achievements, with an account",
    );
    console.input(Input::Achievements(overview(account(false), achieved()?)));
    for row in 0..3 {
        let scene = format!("achievements of all the games, row {row}");
        check.home(&mut console, "AllAchievements", &scene);
        console.press(Action::Down);
    }
    console.press(Action::Accept);
    let game = achieved()?.games[2].0;
    console.input(Input::Achievements(Unlocks::Game(player, game, listed())));
    for row in 0..4 {
        let scene = format!("achievements of a game, row {row}");
        check.home(&mut console, "AchievementsPage", &scene);
        console.press(Action::Down);
    }

    let mut console = Console::new(12, scale)?;
    console.input(Input::Profile(turned_on.clone()));
    console.press(Action::Option);
    let game = console::game(0)?.id;
    console.input(Input::Achievements(Unlocks::Game(player, game, listed())));
    console.press(Action::Down);
    check.home(&mut console, "GamePage", "page of a game with achievements");

    let mut console = Console::new(3, scale)?;
    console.input(Input::Profile(turned_on));
    console.presses(&[Action::Up, Action::Accept, Action::Action]);
    console.input(Input::Achievements(overview(None, achieved()?)));
    console.presses(&[Action::Down; 4]);
    check.home(&mut console, "ProfilePage", "a profile without an account");
    console.press(Action::Accept);
    check.home(&mut console, "TextEntryScreen", "the name of an account");
    console.input(Input::Typing(text_entry::Input::Typed('a')));
    console.press(Action::Option);
    check.home(
        &mut console,
        "TextEntryScreen",
        "the password of an account",
    );
    console.press(Action::Back);
    console.input(Input::Achievements(overview(account(true), achieved()?)));
    check.home(
        &mut console,
        "ProfilePage",
        "a profile whose account is refused",
    );
    for end in [
        End::Refused,
        End::Unconfirmed,
        End::Unreachable,
        End::Outdated,
        End::Done,
    ] {
        console.presses(&[Action::Accept]);
        console.input(Input::Typing(text_entry::Input::Typed('a')));
        console.press(Action::Option);
        console.input(Input::Typing(text_entry::Input::Typed('a')));
        console.press(Action::Option);
        let answer = Err(NotSignedIn::Service(end));
        console.input(Input::Achievements(Unlocks::SignedIn(player, answer)));
        let scene = format!("notice of a sign-in that ends {end:?}");
        check.view(&mut console, "NoticeLayer", "NoticeLayer", &scene);
    }
    console.input(Input::AchievementsUnlocked(listed()));
    check.view(
        &mut console,
        "NoticeLayer",
        "NoticeLayer",
        "notices of achievements",
    );
    Ok(())
}

/// The achievements of a game: unlocked, unlocked elsewhere, counted and locked.
fn listed() -> Vec<Achievement> {
    let unlocked_at = SystemTime::now() - Duration::from_secs(200 * 86_400);
    let progress = AchievementProgress {
        value: 999_999,
        target: 1_000_000,
    };
    let states = [
        AchievementState::Unlocked(Some(unlocked_at)),
        AchievementState::Unlocked(None),
        AchievementState::Locked(Some(progress)),
        AchievementState::Locked(None),
    ];
    (0..)
        .zip(states)
        .map(|(position, state)| Achievement {
            source: "retroachievements".into(),
            id: position.to_string(),
            position,
            title: GAME.into(),
            description: ACHIEVEMENT.into(),
            picture: None,
            state,
        })
        .collect()
}

/// What a player has in a few games, one of them completed.
fn achieved() -> Result<Overview> {
    let games = (0..12_u32).map(|game| {
        // As many as a game has, but for a few that have thousands.
        let count = AchievementCount {
            unlocked: 100,
            total: 100 + game,
        };
        Ok((console::game(usize::try_from(game)?)?.id, count))
    });
    let games = games.collect::<Result<Vec<_>>>()?;
    let first = games[0].0;
    let unlocked = listed().remove(0);
    Ok(Overview {
        account: None,
        all: AchievementCount {
            unlocked: 123_456,
            total: 234_567,
        },
        latest: (0..LATEST)
            .map(|place| {
                let id = place.to_string();
                let unlocked = unlocked.clone();
                (first, Achievement { id, ..unlocked })
            })
            .collect(),
        games,
    })
}

fn quick_access(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::new(3, scale)?;
    console.connect_display();
    console.bluetooth(vec![]);
    console.input(Input::Battery(Some(Battery {
        percent: 100,
        charge: Charge::Charging,
        warning: Warning::None,
    })));
    console.play();
    console.press(Action::Quick);
    for entry in 0..MENU_ENTRIES {
        check.quick_access(&mut console, &format!("Quick access, entry {entry}"));
        console.press(Action::Right);
        check.quick_access(
            &mut console,
            &format!("Quick access, entry {entry} changed"),
        );
        console.press(Action::Down);
    }
    console.press(Action::Accept);
    check.menu(&mut console, "PowerMenu", "power menu");
    for error in [SaveError::NoSpace, SaveError::Failed] {
        console.input(Input::SaveError(Some(error)));
        let scene = format!("power menu, {error:?}");
        check.menu(&mut console, "PowerMenu", &scene);
    }
    console.press(Action::Back);
    console.input(Input::SaveError(Some(SaveError::NoSpace)));
    console.focus_close();
    console.press(Action::Accept);
    check.menu(
        &mut console,
        "ConfirmDialog",
        "closing a game that cannot save",
    );

    let mut console = Console::in_a_touch_app(scale)?;
    console.input(Input::SaveError(Some(SaveError::NoSpace)));
    console.input(Input::PowerKey { pressed: true });
    // Past the hold, one second a tick.
    for _ in 0..3 {
        console.input(Input::Tick);
    }
    console.input(Input::PowerKey { pressed: false });
    check.menu(&mut console, "PowerMenu", "power menu over an app");

    let mut console = Console::new(3, scale)?;
    console.play();
    console.input(Input::Discs(Discs {
        numbers: vec![1, 2, 3, 4],
        current: 1,
        failed: false,
    }));
    console.press(Action::Quick);
    // Change disc, after Volume.
    console.press(Action::Down);
    check.quick_access(&mut console, "Quick access on Change disc");
    console.press(Action::Accept);
    check.menu(&mut console, "DiscMenu", "discs of a game");

    let mut console = Console::with_two_screens(scale)?;
    console.play();
    console.press(Action::Quick);
    // Layout, after Volume.
    console.press(Action::Down);
    for layout in ScreenLayout::CHOICES {
        check.quick_access(&mut console, &format!("Quick access, {layout:?}"));
        console.press(Action::Right);
    }
    console.press(Action::Down);
    check.quick_access(&mut console, "Quick access on Swap screens");

    let mut console = Console::new(1, scale)?;
    for id in 3..=PLAYERS {
        for event in [
            ControllerEvent::Connected { id },
            ControllerEvent::Player { id, number: id },
            ControllerEvent::Done,
        ] {
            console.input(Input::Controller(event));
        }
    }
    console.play();
    for id in 2..=PLAYERS {
        console.input(Input::Controller(ControllerEvent::Removed { id }));
        console.input(Input::Controller(ControllerEvent::Done));
        check.menu(
            &mut console,
            "LostControllers",
            &format!("a game that lost {} controllers", id - 1),
        );
    }
    Ok(())
}

fn importing(check: &mut Check, scale: UiScale) -> Result<()> {
    let open = |games| -> Result<Console> {
        let mut console = Console::new(games, scale)?;
        console.presses(&[Action::Down, Action::Accept, Action::Accept]);
        Ok(console)
    };
    let (drive, scan) = (DriveId(1), ScanId(2));
    let found = found(scan)?;
    let scanned = |found| Report::Scanned { drive, scan, found };

    let mut console = open(1)?;
    console.press(Action::Back);
    check.home(&mut console, "AddView", "the origins of games");
    console.plug(1);
    console.import(scanned(Some(Arc::clone(&found))));
    check.home(&mut console, "AddView", "the origins of games with a drive");

    let mut console = open(1)?;
    check.home(&mut console, "ImportView", "import without a drive");
    console.press(Action::Accept);
    check.home(&mut console, "ImportHelp", "import help");
    console.press(Action::Back);
    console.plug(3);
    check.home(&mut console, "ImportView", "import with several drives");

    let mut console = open(1)?;
    console.plug(1);
    console.import(Report::Checked {
        drive,
        scan,
        files: 123_456,
    });
    // Nothing to focus there.
    check.home(&mut console, "StageTemplate", "import reading the drive");
    console.import(scanned(None));
    check.home(
        &mut console,
        "ImportView",
        "import with an unreadable drive",
    );

    let mut console = open(1)?;
    console.plug(1);
    console.import(Report::FreeSpace(vec![(
        GamesPlace::Console,
        (STORAGE_RESERVE + 1_234_567_890).cast_signed(),
    )]));
    console.import(scanned(Some(Arc::clone(&found))));
    check.home(&mut console, "ImportChoice", "import choosing games");
    for row in 0..found.contents.games.len() {
        console.press(Action::Down);
        check.home(
            &mut console,
            "ImportChoice",
            &format!("import on game {row}"),
        );
    }
    console.import(Report::FreeSpace(vec![(
        GamesPlace::Console,
        STORAGE_RESERVE.cast_signed(),
    )]));
    check.home(&mut console, "ImportChoice", "import without room");
    for _ in &found.contents.games {
        console.press(Action::Up);
    }
    check.home(&mut console, "ImportChoice", "import, manage storage");
    console.press(Action::Accept);
    check.home(&mut console, "SettingsView", "import making room");

    // Every game, as the scan chose them, or one of them; then what became of them.
    let copy = |only: Option<&str>| -> Result<Console> {
        let mut console = open(1)?;
        console.plug(1);
        console.import(scanned(Some(Arc::clone(&found))));
        for game in &found.contents.games {
            console.press(Action::Down);
            if only.is_some_and(|title| title != game.title()) && !game.already_on_console() {
                console.press(Action::Accept);
            }
        }
        for _ in &found.contents.games {
            console.press(Action::Up);
        }
        console.press(Action::Accept);
        console.import(Report::Copying { index: 0 });
        for copied in [0, 123_456_789, 734_003_200] {
            console.import(Report::Progress {
                copied,
                kept: 0,
                total: 98_765_432_100,
            });
            console.input(Input::Tick);
        }
        Ok(console)
    };
    let mut console = copy(None)?;
    check.home(&mut console, "ImportView", "import copying");
    console.presses(&[Action::Back, Action::Up]);
    check.home(
        &mut console,
        "AddView",
        "the origins of games during a copy",
    );
    console.press(Action::Accept);
    check.home(&mut console, "DownloadsView", "the downloads during a copy");
    console.press(Action::Accept);
    console.press(Action::Accept);
    check.home(&mut console, "StopImportDialog", "import stopping");
    let mut console = copy(Some(GAME))?;
    console.presses(&[Action::Back, Action::Up, Action::Accept]);
    check.home(&mut console, "DownloadsView", "the copy of one game");
    let refused: Vec<NotImported> = found.contents.refused.clone();
    for (scene, end, not_imported) in [
        ("import done", ImportEnd::Completed, refused),
        ("import done, all of it", ImportEnd::Completed, Vec::new()),
        (
            "import interrupted",
            ImportEnd::Interrupted(Interruption::DriveRemoved),
            Vec::new(),
        ),
        (
            "import on a full storage",
            ImportEnd::StorageFull,
            Vec::new(),
        ),
    ] {
        let mut console = copy(None)?;
        console.import(Report::Finished(ImportReport {
            end,
            imported: Vec::new(),
            updated: Vec::new(),
            already_on_console: not_imported.len(),
            not_imported,
        }));
        check.home(&mut console, "ImportView", scene);
    }
    Ok(())
}

/// The updates and the add-ons on a drive that say which game they are for.
fn titles_of_games(check: &mut Check, scale: UiScale) -> Result<()> {
    let (drive, scan) = (DriveId(1), ScanId(2));
    let found = titles_for_games(scan)?;
    let mut console = Console::for_windows(3, 1, scale)?;
    console.presses(&[Action::Down, Action::Accept, Action::Accept]);
    console.plug(1);
    console.import(Report::Scanned {
        drive,
        scan,
        found: Some(Arc::clone(&found)),
    });
    check.home(&mut console, "ImportChoice", "import with titles");
    for find in 0..found.contents.games.len() {
        console.press(Action::Down);
        let scene = format!("import on title {find}");
        check.home(&mut console, "ImportChoice", &scene);
    }
    Ok(())
}

/// What a drive holds for games of the console: their rows, the list that corrects which
/// game each is for, the copy and its end.
fn updates_of_games(check: &mut Check, scale: UiScale) -> Result<()> {
    let (drive, scan) = (DriveId(1), ScanId(2));
    let found = folders(scan)?;
    let open = || -> Result<Console> {
        let mut console = Console::for_windows(30, 1, scale)?;
        console.presses(&[Action::Down, Action::Accept, Action::Accept]);
        console.plug(1);
        console.import(Report::Scanned {
            drive,
            scan,
            found: Some(Arc::clone(&found)),
        });
        Ok(console)
    };
    let mut console = open()?;
    check.home(&mut console, "ImportChoice", "import with updates");
    for find in 0..found.contents.games.len() {
        console.press(Action::Down);
        check.home(
            &mut console,
            "ImportChoice",
            &format!("import on update {find}"),
        );
        console.press(Action::Option);
        check.home(
            &mut console,
            "DestinationPage",
            &format!("the games that update {find} may be for"),
        );
        console.press(Action::Back);
    }
    console.press(Action::Option);
    console.presses(&[Action::Down; 40]);
    check.home(
        &mut console,
        "DestinationPage",
        "the games an update may be for, scrolled",
    );
    console.press(Action::Back);

    let failure = |reason| NotImported {
        file: found.contents.games[0].file_name(),
        game: Some(GAME.to_owned()),
        reason,
    };
    let failures = [
        Reason::DoesNotGoWith,
        Reason::GameMissing,
        Reason::Older,
        Reason::AfterAnother,
        Reason::GameOpen,
        Reason::ForWhichGame,
    ]
    .map(failure);
    let removed = NotImported {
        game: None,
        ..failure(Reason::DoesNotGoWith)
    };
    let failures = failures.into_iter().chain([removed]).collect::<Vec<_>>();
    for (scene, not_imported) in [("", Vec::new()), (", some not", failures)] {
        let mut console = open()?;
        console.press(Action::Accept);
        console.import(Report::Copying { index: 1 });
        check.home(&mut console, "ImportView", "import copying an update");
        let finish = |console: &mut Console| {
            console.import(Report::Finished(ImportReport {
                end: ImportEnd::Completed,
                imported: Vec::new(),
                updated: vec![GameId::from_digest([0; 32])],
                already_on_console: 0,
                not_imported: not_imported.clone(),
            }));
        };
        finish(&mut console);
        let scene = format!("import done with updates alone{scene}");
        check.home(&mut console, "ImportView", &scene);

        let mut console = open()?;
        console.presses(&[Action::Accept, Action::Back, Action::Back]);
        finish(&mut console);
        let scene = format!("notice of an {scene}");
        check.view(&mut console, "NoticeLayer", "NoticeLayer", &scene);
    }
    Ok(())
}

/// A drive that holds a recipe: its row, its page in each state, the list of what
/// can be supplied and the dialog that replaces a program.
fn recipes(check: &mut Check, scale: UiScale) -> Result<()> {
    let (drive, scan) = (DriveId(1), ScanId(2));
    let looked = |check: &mut Check, known| {
        let found = with_recipe(scan)?;
        let find = Find {
            found: Arc::clone(&found),
            position: 0,
        };
        let mut console = Console::new(1, scale)?;
        console.presses(&[Action::Down, Action::Accept]);
        console.plug(1);
        console.import(Report::FreeSpace(vec![(
            GamesPlace::Console,
            (STORAGE_RESERVE + 987_654_321_000).cast_signed(),
        )]));
        console.import(Report::Scanned {
            drive,
            scan,
            found: Some(found),
        });
        check.home(&mut console, "AddView", "the origins with a recipe");
        console.press(Action::Accept);
        check.home(&mut console, "ImportChoice", "a drive with recipes alone");
        console.press(Action::Accept);
        check.home(&mut console, "RecipePage", "a recipe being read");
        let prospect = Prospect {
            on_drives: Vec::new(),
            place: GamesPlace::Console,
            known,
            offered: vec![
                vec![FromGame {
                    title: GAME.to_owned(),
                    path: format!("/library/{ARCHIVE}").into(),
                }],
                Vec::new(),
            ],
            sizes: InstallSizes {
                copied: 98_765_432_100,
                room: 98_765_432_100,
            },
        };
        let first = recipes::Look {
            find,
            place: GamesPlace::Console,
            number: 1,
        };
        let report = recipes::Report::Prospect(first, Some(prospect));
        console.input(Input::Recipe(report));
        Ok::<_, Box<dyn Error>>(console)
    };
    let mut console = Console::new(1, scale)?;
    let mut apps = with_recipe(scan)?.contents.clone();
    apps.recipes[0].recipe.id = "bathynomos-films".to_owned();
    let apps = Arc::new(Found {
        place: Place::BathynomosApps,
        scan,
        contents: apps,
    });
    let unread = Arc::new(Found {
        place: Place::BathynomosApps,
        scan,
        contents: DriveContents::default(),
    });
    console.import(Report::BathynomosApps(Some(unread)));
    console.presses(&[Action::Down, Action::Accept, Action::Down]);
    check.home(
        &mut console,
        "AddView",
        "the origins with BathynomOS's own apps",
    );
    console.press(Action::Accept);
    let scene = "BathynomOS's own apps without a recipe";
    check.home(&mut console, "StageTemplate", scene);
    console.import(Report::BathynomosApps(Some(Arc::clone(&apps))));
    check.home(&mut console, "ImportChoice", "BathynomOS's own apps");
    console.press(Action::Accept);
    let first = recipes::Look {
        find: Find {
            found: apps,
            position: 0,
        },
        place: GamesPlace::Console,
        number: 1,
    };
    let report = recipes::Report::Prospect(first, Some(Prospect::default()));
    console.input(Input::Recipe(report));
    check.home(&mut console, "RecipePage", "an app of BathynomOS's own");

    let mut console = looked(check, None)?;
    check.home(&mut console, "RecipePage", "a recipe without its file");
    console.press(Action::Down);
    check.home(&mut console, "RecipePage", "a recipe on a file");
    console.press(Action::Accept);
    check.home(&mut console, "RecipePage", "the files for a recipe");
    console.presses(&[Action::Down, Action::Accept, Action::Up]);
    check.home(&mut console, "RecipePage", "a recipe to install");
    console.import(Report::FreeSpace(vec![(
        GamesPlace::Console,
        STORAGE_RESERVE.cast_signed(),
    )]));
    check.home(&mut console, "RecipePage", "a recipe without room");

    for (revision, installed) in [(1, false), (1, true), (3, true)] {
        let known = KnownProgram {
            kind: bathynomos_recipe::Kind::App,
            origin: RecipeOrigin::Drive,
            revision,
            installed,
            files: BTreeMap::new(),
        };
        let mut console = looked(check, Some(known))?;
        console.presses(&[Action::Down, Action::Accept, Action::Accept, Action::Up]);
        console.press(Action::Accept);
        let scene = format!("replacing revision {revision}, installed: {installed}");
        check.home(&mut console, "ReplaceProgramDialog", &scene);
    }
    Ok(())
}

/// The catalogues and the page of one, with what a program of it can be to the console,
/// and what adds and removes one.
fn catalogues(check: &mut Check, scale: UiScale) -> Result<()> {
    let address = CatalogueAddress::parse(ADDRESS).ok_or("no address")?;
    let answer = Arc::new(self::answer(None)?);
    let there = |index| {
        catalogues::Report::All(vec![Catalogue {
            address: address.clone(),
            index,
        }])
    };
    let open = |report| {
        let mut console = Console::new(1, scale)?;
        console.networks(wifi(Vec::new()));
        console.input(Input::Catalogue(report));
        console.presses(&[Action::Down, Action::Accept, Action::Down]);
        Ok::<_, Box<dyn Error>>(console)
    };

    let mut console = open(there(None))?;
    check.home(&mut console, "AddView", "the origins with the catalogues");
    console.press(Action::Accept);
    let scene = "a catalogue that has not answered";
    check.home(&mut console, "EntryList", scene);
    console.press(Action::Accept);
    let scene = "the page of a catalogue that has not answered";
    check.home(&mut console, "EntryList", scene);

    // Without a network, then with one.
    let longest = CatalogueAddress::parse(&longest_address()).ok_or("no address")?;
    let mut console = open(catalogues::Report::All(vec![Catalogue {
        address: longest.clone(),
        index: None,
    }]))?;
    console.presses(&[Action::Accept; 2]);
    let scene = "the page of a catalogue whose server is asked";
    check.home(&mut console, "EntryList", scene);
    for why in [
        NoCatalogue::Unanswered,
        NoCatalogue::Missing,
        NoCatalogue::NotDownloaded,
        NoCatalogue::NeedsNewerBathynomos,
        NoCatalogue::NotBathynomos,
    ] {
        let report = catalogues::Report::NotRenewed(longest.clone(), why);
        console.input(Input::Catalogue(report));
        let scene = format!("the page of a catalogue: {why:?}");
        check.home(&mut console, "EntryList", &scene);
    }
    console.input(Input::Network(network::Event::State(None)));
    let report = catalogues::Report::NotRenewed(longest.clone(), NoCatalogue::Unanswered);
    console.input(Input::Catalogue(report));
    let scene = "the page of a catalogue that waits for a network";
    check.home(&mut console, "EntryList", scene);
    console.presses(&[Action::Accept]);
    let scene = "a catalogue without a name being removed";
    check.home(&mut console, "RemoveCatalogueDialog", scene);

    let mut console = open(there(Some(answer.index.clone())))?;
    console.press(Action::Accept);
    check.home(&mut console, "EntryList", "the catalogues");
    console.press(Action::Accept);
    check.home(&mut console, "EntryList", "the page of a catalogue");
    console.press(Action::Accept);
    let scene = "a program of a catalogue on its way";
    check.home(&mut console, "EntryList", scene);
    console.presses(&[Action::Down, Action::Down, Action::Accept]);
    let scene = "a catalogue being removed";
    check.home(&mut console, "RemoveCatalogueDialog", scene);

    let mut console = open(there(None))?;
    console.press(Action::Accept);
    for why in [
        NoCatalogue::Unanswered,
        NoCatalogue::Missing,
        NoCatalogue::NotDownloaded,
        NoCatalogue::NeedsNewerBathynomos,
        NoCatalogue::NotBathynomos,
    ] {
        let report = catalogues::Report::NotRenewed(address.clone(), why);
        console.input(Input::Catalogue(report));
        let scene = format!("the catalogues with one that gives nothing: {why:?}");
        check.home(&mut console, "EntryList", &scene);
    }

    for address in [address.clone(), longest] {
        catalogue_of_a_drive(check, scale, address)?;
    }

    let type_address = || {
        let mut console = open(catalogues::Report::All(Vec::new()))?;
        console.presses(&[Action::Accept; 2]);
        for typed in ADDRESS.chars() {
            console.input(Input::Typing(text_entry::Input::Typed(typed)));
        }
        Ok::<_, Box<dyn Error>>(console)
    };
    let mut console = type_address()?;
    check.home(&mut console, "Keyboard", "the address of a catalogue");
    console.press(Action::Option);
    let scene = "looking for a catalogue";
    check.home(&mut console, "AskingCatalogueDialog", scene);
    for (view, answer) in [
        ("AddCatalogueDialog", Ok(answer)),
        (
            "AddCatalogueDialog",
            Ok(Arc::new(self::answer(Some(SERVER))?)),
        ),
        ("NoCatalogueDialog", Err(NoCatalogue::Unanswered)),
        ("NoCatalogueDialog", Err(NoCatalogue::Missing)),
        ("NoCatalogueDialog", Err(NoCatalogue::NotDownloaded)),
        ("CatalogueRefusedDialog", Err(NoCatalogue::NotBathynomos)),
        (
            "CatalogueRefusedDialog",
            Err(NoCatalogue::NeedsNewerBathynomos),
        ),
    ] {
        let mut console = type_address()?;
        console.press(Action::Option);
        let scene = format!("what a server answers: {:?}", answer.as_ref().err());
        let report = catalogues::Report::Answered(address.clone(), answer);
        console.input(Input::Catalogue(report));
        check.home(&mut console, view, &scene);
    }
    let mut console = type_address()?;
    console.input(Input::Network(network::Event::State(None)));
    console.press(Action::Option);
    let scene = "adding a catalogue without a network";
    check.home(&mut console, "NoCatalogueDialog", scene);
    Ok(())
}

/// The address of a catalogue on a drive, added without a network.
fn catalogue_of_a_drive(
    check: &mut Check,
    scale: UiScale,
    address: CatalogueAddress,
) -> Result<()> {
    let scan = ScanId(2);
    let mut console = Console::new(1, scale)?;
    console.presses(&[Action::Down, Action::Accept]);
    console.plug(1);
    console.import(Report::Scanned {
        drive: DriveId(1),
        scan,
        found: Some(Arc::new(Found {
            place: Place::Drive(DriveId(1)),
            scan,
            contents: DriveContents {
                catalogues: BTreeSet::from([address]),
                ..DriveContents::default()
            },
        })),
    });
    check.home(
        &mut console,
        "AddView",
        "the origins with a catalogue to add",
    );
    console.press(Action::Accept);
    check.home(
        &mut console,
        "ImportChoice",
        "a drive with a catalogue alone",
    );
    console.press(Action::Accept);
    check.home(&mut console, "EntryList", "a catalogue on a drive");
    console.press(Action::Accept);
    let scene = "adding the catalogue of a drive without a network";
    check.home(&mut console, "AddCatalogueDialog", scene);
    console.presses(&[Action::Right, Action::Accept, Action::Back]);
    let scene = "a drive with a catalogue that was added";
    check.home(&mut console, "ImportChoice", scene);
    Ok(())
}

/// What the server of a catalogue answers, with long names, when the address leads to
/// `other_server`.
fn answer(other_server: Option<&str>) -> Result<Answer> {
    let program = |id: &str, title: &str, kind: &str| {
        format!(
            "[[recipe]]\nid = \"{id}\"\ntitle = \"{title}\"\ntype = \"{kind}\"\nrevision = 1\n\
             processors = [\"x86_64\", \"aarch64\"]\n\
             file = \"{id}.bathynomos-recipe\"\nsize = 1\nsha256 = \"{}\"\n",
            "0".repeat(64)
        )
    };
    let programs = [
        program(APPS[0], GAME, "game"),
        program(APPS[1], OTHER_GAME, "app"),
    ];
    let index = format!("format = 1\nname = \"{GAME}\"\n{}", programs.concat());
    Ok(Answer::new(
        index.into_bytes(),
        other_server.map(str::to_owned),
    )?)
}

/// Transfers in the list, in each state and with the entries of each.
fn downloads(check: &mut Check, scale: UiScale) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let library = Library::open(
        &dir.path().join("library"),
        &dir.path().join("catalog"),
        Path::new(DISC_READER),
    )?;
    let asked = |carrier| -> Result<Transfer> {
        let transfer = library.add_transfer(
            &TransferRequest {
                title: GAME.to_owned(),
                cover: None,
                origin: NETWORK.to_owned(),
                subject: String::new(),
                carrier,
                resumable: true,
                place: GamesPlace::Console,
                size: 987_654_321,
                room: 1000,
                hold: None,
            },
            &[],
        )?;
        transfer.ok_or_else(|| "no room for a transfer".into())
    };
    let first = asked(Carrier::Network)?;
    let transfers = [first.clone(), asked(Carrier::Network)?];
    let id = first.id;
    let open = |transfers: &[Transfer]| -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.input(Input::Transfers(transfers.to_vec()));
        console.import(Report::FreeSpace(vec![(
            GamesPlace::Console,
            12_300_000_000,
        )]));
        console.presses(&[Action::Down, Action::Accept, Action::Accept]);
        Ok(console)
    };
    let received = TransferEvent::Step(TransferStep::Progress(TransferProgress {
        received: 7_340_032,
        to_write: 1,
    }));

    let mut console = open(&transfers)?;
    for _ in 0..3 {
        console.input(Input::Tick);
    }
    console.input(Input::Transfer(id, TransferRun::FIRST, received));
    check.home(&mut console, "DownloadsView", "downloads");
    console.press(Action::Option);
    check.home(&mut console, "TransferOptions", "options of a download");
    console.presses(&[Action::Down, Action::Down, Action::Accept]);
    check.home(
        &mut console,
        "RemoveTransferDialog",
        "a download being removed",
    );

    let told = |event| -> Result<Console> {
        let mut console = open(&transfers)?;
        console.input(Input::Transfer(id, TransferRun::FIRST, event));
        Ok(console)
    };
    let mut scenes = vec![
        (
            "waiting for the network".to_owned(),
            told(TransferEvent::Stopped(TransferStopped::OriginGone))?,
        ),
        (
            "installing".to_owned(),
            told(TransferEvent::Step(TransferStep::Installing))?,
        ),
    ];
    for hold in Hold::ALL {
        let held = Transfer {
            hold: Some(hold),
            ..first.clone()
        };
        scenes.push((format!("{hold:?}"), open(&[held])?));
    }
    for (scene, mut console) in scenes {
        check.home(
            &mut console,
            "DownloadsView",
            &format!("a download, {scene}"),
        );
        console.press(Action::Option);
        check.home(
            &mut console,
            "TransferOptions",
            &format!("options of a download, {scene}"),
        );
    }

    let mut console = open(&transfers)?;
    console.presses(&[Action::Down, Action::Option]);
    check.home(
        &mut console,
        "TransferOptions",
        "options of a download that waits",
    );
    let mut console = Console::new(0, scale)?;
    console.presses(&[Action::Down, Action::Accept, Action::Up, Action::Accept]);
    check.home(&mut console, "DownloadsView", "no downloads");
    let mut console = Console::new(1, scale)?;
    console.presses(&[Action::Down, Action::Accept, Action::Up, Action::Accept]);
    check.home(&mut console, "DownloadsView", "finished downloads");

    for event in [
        TransferEvent::Done,
        TransferEvent::Stopped(TransferStopped::Needs(Need::OtherFiles)),
        TransferEvent::Stopped(TransferStopped::Failed(TransferFailure::DamagedFile)),
    ] {
        let mut console = Console::new(1, scale)?;
        console.input(Input::Transfers(transfers.to_vec()));
        console.input(Input::Transfer(id, TransferRun::FIRST, event));
        check.view(
            &mut console,
            "NoticeLayer",
            "NoticeLayer",
            &format!("notice of a download, {event:?}"),
        );
    }
    Ok(())
}

/// The end of a copy of the album.
fn copied(result: std::result::Result<Copied, album_copy::Failure>, can_be_removed: bool) -> Input {
    Input::AlbumCopy(album_copy::Report::Finished(album_copy::Finished {
        result,
        can_be_removed,
    }))
}

fn the_album(check: &mut Check, scale: UiScale) -> Result<()> {
    use album_copy::Failure;

    let opened = |pictures| -> Result<Console> {
        let mut console = Console::new(3, scale)?;
        console.open_album(Some(console::pictures(pictures)?));
        Ok(console)
    };
    let mut console = opened(0)?;
    check.home(&mut console, "StageTemplate", "the album, empty");
    let mut console = Console::new(3, scale)?;
    console.open_album(None);
    check.home(&mut console, "StageTemplate", "the album, unreadable");

    let mut console = opened(PICTURES)?;
    check.home(&mut console, "AlbumView", "the album");
    console.press(Action::Right);
    check.home(&mut console, "AlbumView", "the album, a short title");
    console.presses(&[Action::Left, Action::Accept]);
    check.home(&mut console, "AlbumPlayer", "a picture of the album");
    console.presses(&[Action::Back, Action::Option]);
    check.home(&mut console, "AlbumOptions", "options without a drive");
    console.presses(&[Action::Down, Action::Accept]);
    check.home(&mut console, "DeletePicturesDialog", "deleting a picture");

    let mut console = opened(PICTURES)?;
    console.press(Action::Action);
    check.home(&mut console, "AlbumView", "selecting pictures, none yet");
    for _ in 0..PICTURES {
        console.presses(&[Action::Accept, Action::Right]);
    }
    check.home(&mut console, "AlbumView", "selecting pictures");
    console.plug(2);
    console.press(Action::Option);
    check.home(&mut console, "AlbumOptions", "options of pictures");
    console.presses(&[Action::Down, Action::Accept]);
    check.home(&mut console, "DeletePicturesDialog", "deleting pictures");
    console.presses(&[Action::Back, Action::Up, Action::Accept]);
    check.home(&mut console, "CopyDriveDialog", "choosing a drive");

    let drive_removed = Failure::Interrupted(Interruption::DriveRemoved);
    let ends = [
        Ok(Copied {
            written: PICTURES,
            already_there: 0,
        }),
        Err(Failure::Busy),
        Err(Failure::ReadOnly),
        Err(Failure::NoRoom),
        Err(Failure::Interrupted(Interruption::Stopped)),
        Err(drive_removed),
        Err(Failure::Failed),
    ];
    for (end, removable) in ends.iter().flat_map(|&end| [(end, true), (end, false)]) {
        let mut console = opened(PICTURES)?;
        console.plug(1);
        console.press(Action::Action);
        for _ in 0..PICTURES {
            console.presses(&[Action::Accept, Action::Right]);
        }
        console.presses(&[Action::Option, Action::Accept]);
        check.home(&mut console, "CopyPicturesDialog", "a copy that starts");
        console.input(Input::AlbumCopy(album_copy::Report::Progress {
            copied: 399_999_999,
            total: 400_000_000,
        }));
        check.home(&mut console, "CopyPicturesDialog", "a copy");
        if end == Err(Failure::Interrupted(Interruption::Stopped)) {
            console.press(Action::Accept);
            check.home(&mut console, "CopyPicturesDialog", "a copy that stops");
        }
        let scene = format!("a copy that ended, {end:?}, removable: {removable}");
        console.input(copied(end, removable));
        check.home(&mut console, "CopyPicturesDialog", &scene);
    }
    Ok(())
}

/// A game that asks questions before it installs: its entry, the dialog that opens it,
/// and what names it while it is open.
fn questions(check: &mut Check, scale: UiScale) -> Result<()> {
    let (drive, scan) = (DriveId(1), ScanId(2));
    let found = found(scan)?;
    let asks = found.contents.games.first().ok_or("no game")?;
    let dir = tempfile::tempdir()?;
    let library = Library::open(
        &dir.path().join("library"),
        &dir.path().join("catalog"),
        Path::new(DISC_READER),
    )?;
    let transfer = library.add_transfer(
        &TransferRequest {
            title: GAME.to_owned(),
            cover: None,
            origin: DRIVE.to_owned(),
            subject: serde_json::json!({
                "installer": asks.file_name().file,
                "size": asks.size(),
            })
            .to_string(),
            carrier: Carrier::Drive,
            resumable: false,
            size: asks.size(),
            place: GamesPlace::Console,
            room: 0,
            hold: Some(Hold::Needs(Need::Answer)),
        },
        &[],
    )?;
    let transfer = transfer.ok_or("no room for a transfer")?;
    let open = |hold| -> Result<Console> {
        let mut console = Console::new(3, scale)?;
        console.plug(1);
        console.import(Report::Scanned {
            drive,
            scan,
            found: Some(Arc::clone(&found)),
        });
        console.input(Input::Transfers(vec![Transfer {
            hold: Some(hold),
            ..transfer.clone()
        }]));
        Ok(console)
    };
    let list = [Action::Down, Action::Accept, Action::Up, Action::Accept];

    for hold in [
        Hold::Needs(Need::Answer),
        Hold::Failed(TransferFailure::NotInstalled),
        Hold::Failed(TransferFailure::DoesNotGoWith),
        Hold::Failed(TransferFailure::SameGames),
    ] {
        let mut console = open(hold)?;
        console.presses(&list);
        check.home(
            &mut console,
            "DownloadsView",
            &format!("a held game, {hold:?}"),
        );
        console.press(Action::Option);
        let options = format!("options of a held game, {hold:?}");
        check.home(&mut console, "TransferOptions", &options);
    }

    let mut console = open(Hold::Needs(Need::Answer))?;
    console.suspend();
    console.presses(&list);
    console.press(Action::Accept);
    check.home(
        &mut console,
        "OpenInstallerDialog",
        "a game that asks questions, over another one",
    );

    let mut console = open(Hold::Needs(Need::Answer))?;
    console.presses(&list);
    console.presses(&[Action::Accept, Action::Right, Action::Accept]);
    check.home(&mut console, "DownloadsView", "a game about to ask");
    let instance = "installer".to_owned();
    console.input(Input::GameStarted {
        instance: instance.clone(),
    });
    console.input(Input::GameMapped(instance.clone()));
    console.input(Input::Foreground(Some(instance)));
    check.companion(&mut console, "companion while a game asks");
    console.press(Action::Quick);
    check.quick_access(&mut console, "Quick access over a game that asks");
    console.focus_power();
    console.press(Action::Accept);
    check.menu(&mut console, "PowerMenu", "power menu while a game asks");
    console.press(Action::Back);
    // Stop installing, above the downloads.
    console.focus_close();
    console.press(if is_narrow() {
        Action::Left
    } else {
        Action::Up
    });
    console.press(Action::Accept);
    check.menu(&mut console, "ConfirmDialog", "stopping a game that asks");
    console.presses(&[Action::Back, Action::Guide]);
    console.input(Input::Foreground(None));
    console.presses(&list);
    check.home(&mut console, "DownloadsView", "a game that asks, paused");
    Ok(())
}

fn first_boots(check: &mut Check, scale: UiScale) -> Result<()> {
    let at = |step| Console::first_boot(step, scale);

    check.home(
        &mut at(Step::Language)?,
        "FirstBootView",
        "first boot, language",
    );
    let mut console = at(Step::Controller)?;
    check.home(&mut console, "FirstBootView", "first boot, controllers");
    console.input(Input::Controller(ControllerEvent::Active { id: 1 }));
    console.press(Action::Accept);
    check.home(
        &mut console,
        "FirstBootView",
        "first boot, a controller that responds",
    );

    let mut console = at(Step::DateAndTime)?;
    for row in ["time zone", "date", "time", "time format", "next"] {
        check.home(
            &mut console,
            "FirstBootView",
            &format!("first boot, clock on the {row}"),
        );
        console.press(Action::Down);
    }
    let mut console = at(Step::DateAndTime)?;
    console.press(Action::Accept);
    console.read_clock()?;
    check.home(
        &mut console,
        "FirstBootView",
        "first boot, regions of the time zones",
    );
    console.press(Action::Accept);
    check.home(&mut console, "FirstBootView", "first boot, cities");
    console.presses(&[Action::Back, Action::Back]);
    for row in ["date", "time"] {
        console.presses(&[Action::Down, Action::Accept]);
        console.read_clock()?;
        check.home(
            &mut console,
            "FirstBootView",
            &format!("first boot, editing the {row}"),
        );
        console.press(Action::Back);
    }
    console.follow_network_time();
    check.home(
        &mut console,
        "FirstBootView",
        "first boot, a clock that the network sets",
    );

    check.home(
        &mut at(Step::InterfaceSize)?,
        "FirstBootView",
        "first boot, interface size",
    );
    let mut console = at(Step::Profile)?;
    check.home(&mut console, "FirstBootView", "first boot, profile");
    console.presses(&[Action::Up, Action::Accept]);
    check.home(&mut console, "FirstBootView", "first boot, pictures");
    let mut console = at(Step::Games)?;
    check.home(&mut console, "FirstBootView", "first boot, games");
    console.plug(1);
    console.import(Report::Scanned {
        drive: DriveId(1),
        scan: ScanId(2),
        found: Some(found(ScanId(2))?),
    });
    check.home(&mut console, "FirstBootView", "first boot, games to import");
    Ok(())
}

/// `scene` with a battery too low for the button in focus, then its notice;
/// the charger is connected again after that.
fn refuse_without_charger(check: &mut Check, console: &mut Console, focus: &str, scene: &str) {
    let battery = |charge| {
        Input::Battery(Some(Battery {
            percent: 20,
            charge,
            warning: Warning::None,
        }))
    };
    console.input(battery(Charge::Discharging));
    check.home(console, focus, &format!("{scene}, a low battery"));
    console.press(Action::Accept);
    let scene = format!("{scene}, refused by a low battery");
    check.view(console, "NoticeLayer", "NoticeLayer", &scene);
    console.input(battery(Charge::Charging));
}

/// The installer, from its choice of a language to each of its ends.
fn installer(check: &mut Check, scale: UiScale) -> Result<()> {
    let disk = |name: &str, model: Option<&str>| Disk {
        name: name.to_owned(),
        model: model.map(str::to_owned),
        size: 2_000_398_934_016,
        drive: String::new(),
    };
    let mut console = Console::installer(scale)?;
    check.home(&mut console, "InstallerView", "installer, language");
    console.press(Action::Accept);
    check.home(&mut console, "InstallerView", "installer, no disk");
    console.input(Input::Disks(vec![disk("nvme0n1", Some(DISK))]));
    check.home(&mut console, "InstallerView", "installer, one disk");
    console.input(Input::Disks(vec![
        disk("mmcblk0", None),
        disk("nvme0n1", Some(DISK)),
    ]));
    check.home(&mut console, "InstallerView", "installer, two disks");
    refuse_without_charger(check, &mut console, "InstallerView", "installer, two disks");
    console.presses(&[Action::Up, Action::Accept, Action::Down, Action::Accept]);
    check.home(&mut console, "InstallDialog", "installer, confirmation");
    console.press(Action::Quick);
    check.home(
        &mut console,
        "InstallDialog",
        "installer, confirmation under quick access",
    );
    console.press(Action::Quick);
    console.presses(&[Action::Right, Action::Accept]);
    console.input(Input::Installation(installation::Report::Progress(100)));
    // Nothing to focus while the system is written.
    check.home(&mut console, "ProgressBar", "installer, writing");
    console.input(Input::PowerKey { pressed: true });
    console.input(Input::PowerKey { pressed: false });
    check.view(
        &mut console,
        "NoticeLayer",
        "NoticeLayer",
        "installer, a refused power key",
    );
    console.input(Input::Installation(installation::Report::Failed));
    check.home(&mut console, "InstallerView", "installer, failed");
    refuse_without_charger(check, &mut console, "InstallerView", "installer, failed");
    console.press(Action::Accept);
    console.input(Input::Installation(installation::Report::Installed));
    check.home(&mut console, "InstallerView", "installer, done");
    Ok(())
}

fn program_keyboard(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut console = Console::with_apps(1, 0, 1, scale)?;
    console.input(Input::AsksForKeyboard(true));
    console.play();
    console.input(Input::ProgramField(true));
    let show = |check: &mut Check, console: &mut Console, scene: &str| {
        let scene = format!("the keyboard over a program, {scene}");
        check.view(console, "ProgramKeyboard", "Keyboard", &scene);
    };
    show(check, &mut console, "letters");
    console.press(Action::R2);
    show(check, &mut console, "symbols");
    for phase in [Phase::Down, Phase::Up] {
        console.input(Input::Typing(text_entry::Input::Touch {
            finger: 0,
            phase,
            x: 0.25,
            y: 0.3,
        }));
    }
    show(check, &mut console, "by touch");
    Ok(())
}

fn text(check: &mut Check, scale: UiScale) -> Result<()> {
    for (subject, kind, text) in [
        (TextSubject::Name, Kind::Name, ""),
        (TextSubject::Name, Kind::Name, GAME),
        (TextSubject::Password, Kind::Password, "short"),
    ] {
        let mut console = Console::prepared(1, scale, |shell| {
            let request = Request {
                text: text.to_owned(),
                kind,
                min_chars: 8,
                max: Limit::Chars(200),
                charset: Charset::Any,
            };
            shell.ask_text(subject, request, |_, _| Vec::new());
        })?;
        check.home(
            &mut console,
            "Keyboard",
            &format!("text entry, {subject:?}"),
        );
        console.press(Action::R2);
        check.home(
            &mut console,
            "Keyboard",
            &format!("text entry, {subject:?}, symbols"),
        );
        let touch = |phase| {
            Input::Typing(text_entry::Input::Touch {
                finger: 0,
                phase,
                x: 0.25,
                y: 0.3,
            })
        };
        console.press(Action::R2);
        console.input(touch(Phase::Down));
        console.input(Input::Tick);
        check.home(
            &mut console,
            "Keyboard",
            &format!("text entry, {subject:?}, forms of a letter"),
        );
        console.input(touch(Phase::Up));
        check.home(
            &mut console,
            "Keyboard",
            &format!("text entry, {subject:?}, by touch"),
        );
    }
    Ok(())
}

fn notices(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut notice = |console: &mut Console, scene: &str| {
        check.view(console, "NoticeLayer", "NoticeLayer", scene);
    };
    for exit in [
        Exit::ContentUnreadable,
        Exit::GpuFailed,
        Exit::DisplayLost,
        Exit::SaveFailed,
        Exit::SaveUnreadable,
        Exit::Crashed(Termination::Unknown),
    ] {
        let mut console = Console::with_apps(3, 0, 1, scale)?;
        console.input(Input::EndedUnwatched { game: 0, exit });
        notice(&mut console, &format!("notice of an app, {exit:?}"));
        let mut console = Console::with_apps(3, 0, 1, scale)?;
        console.play();
        console.input(Input::SaveError(Some(SaveError::Failed)));
        console.input(Input::GameExited(exit));
        notice(
            &mut console,
            &format!("notice of an app, {exit:?} while saves fail"),
        );

        let mut console = Console::new(3, scale)?;
        console.input(Input::EndedUnwatched { game: 0, exit });
        notice(&mut console, &format!("notice of an unwatched {exit:?}"));
        console.press(Action::Quick);
        notice(
            &mut console,
            &format!("the same beside quick access, {exit:?}"),
        );
        let mut console = Console::new(3, scale)?;
        console.play();
        console.input(Input::SaveError(Some(SaveError::Failed)));
        console.input(Input::GameExited(exit));
        notice(
            &mut console,
            &format!("notice of {exit:?} while saves fail"),
        );
    }
    let of_home = || home_devices::DeviceId([1; 32]);
    let not_taken = |why| -> Result<_> {
        let game = console::game(0)?.id;
        Ok(home_devices::News::GameNotTaken(game, DEVICE.into(), why))
    };
    for (scene, news) in [
        (
            "added",
            home_devices::News::DeviceAdded(of_home(), DEVICE.into()),
        ),
        (
            "removed",
            home_devices::News::DeviceRemoved(of_home(), DEVICE.into()),
        ),
        (
            "that took the console out",
            home_devices::News::TakenOut(DEVICE.into()),
        ),
        (
            "whose save has no room",
            home_devices::News::NoRoomForSave(console::game(0)?.id),
        ),
        ("not changed", home_devices::News::NotChanged),
        (
            "that asks whether to take a game",
            home_devices::News::GameProposed(console::game(0)?.id, DEVICE.into()),
        ),
        (
            "that a game is made ready for",
            home_devices::News::GameMadeReady(console::game(0)?.id, DEVICE.into()),
        ),
        (
            "that a game goes to",
            home_devices::News::GameSent(console::game(0)?.id, DEVICE.into()),
        ),
        (
            "that declined a game",
            not_taken(home_devices::NotTaken::Declined)?,
        ),
        (
            "that has the game",
            not_taken(home_devices::NotTaken::AlreadyThere)?,
        ),
        (
            "that cannot run the game",
            not_taken(home_devices::NotTaken::CannotRun)?,
        ),
        (
            "and a game that stays",
            home_devices::News::GameStays(console::game(0)?.id),
        ),
        (
            "that a game could not go to",
            home_devices::News::GameNotSent(console::game(0)?.id, DEVICE.into()),
        ),
        (
            "save not put back",
            home_devices::News::NotReturned(console::game(0)?.id),
        ),
        (
            "with a save for a newer version",
            home_devices::News::NeedsNewerVersion(console::game(0)?.id),
        ),
    ] {
        let mut console = Console::new(1, scale)?;
        console.input(Input::HomeDevices(home_devices::Report::News(news)));
        notice(&mut console, &format!("notice of a device {scene}"));
    }
    for (scene, input) in [
        ("a game that did not start", Input::GameStartFailed(None)),
        (
            "a game with no room to start",
            Input::GameStartFailed(Some(Exit::SaveFailed)),
        ),
        ("a game that does not respond", Input::GameEffectFailed),
        ("a full storage", Input::SaveError(Some(SaveError::NoSpace))),
        (
            "a save that failed",
            Input::SaveError(Some(SaveError::Failed)),
        ),
    ] {
        let mut console = Console::new(3, scale)?;
        if matches!(input, Input::GameStartFailed(_)) {
            console.press(Action::Accept);
        } else {
            console.play();
        }
        // One that does not respond is stopped first.
        let stopped = matches!(input, Input::GameEffectFailed);
        console.input(input);
        if stopped {
            console.input(Input::GameExited(Exit::Normal));
        }
        notice(&mut console, &format!("notice of {scene}"));
    }
    for error in [SaveError::NoSpace, SaveError::Failed] {
        let mut console = Console::with_apps(3, 0, 1, scale)?;
        console.play();
        console.input(Input::SaveError(Some(error)));
        notice(&mut console, &format!("notice of an app, {error:?}"));
    }
    for request in [
        PowerRequest::Sleep,
        PowerRequest::Restart,
        PowerRequest::PowerOff,
    ] {
        let mut console = Console::new(3, scale)?;
        console.input(Input::RequestRefused(request));
        notice(&mut console, &format!("notice of a refused {request:?}"));
    }

    let mut console = Console::new(1, scale)?;
    console.input(cable());
    let newer = updates::Online::Newer(VERSION.to_owned());
    console.input(Input::Update(updates::Report::Online(newer)));
    console.input(Input::Tick);
    notice(&mut console, "notice of an update online");
    let mut index = answer(None)?.index.clone();
    for program in &mut index.recipes {
        program.revision = 2;
    }
    let catalogue = Catalogue {
        address: CatalogueAddress::parse(&longest_address()).ok_or("no address")?,
        index: Some(index),
    };
    for apps in [1, 2] {
        let mut console = Console::with_apps(apps, 0, 1, scale)?;
        console.input(Input::Transfers(Vec::new()));
        let all = catalogues::Report::All(vec![catalogue.clone()]);
        console.input(Input::Catalogue(all));
        notice(&mut console, &format!("notice of updates of {apps} apps"));
    }
    for security in [Security::Enterprise, Security::Outdated] {
        let mut console = Console::new(1, scale)?;
        console.networks(wifi(vec![network(security, Some(Signal::Good), false)?]));
        console.open_networks();
        console.press(Action::Accept);
        notice(&mut console, &format!("notice of a network, {security:?}"));
    }
    let mut console = Console::new(1, scale)?;
    console.networks(Wifi {
        hardware_blocked: true,
        ..wifi(vec![])
    });
    console.open_networks();
    console.press(Action::Accept);
    notice(&mut console, "notice of Wi-Fi blocked");
    let mut console = Console::new(1, scale)?;
    console.open_wifi_without_files();
    console.press(Action::Accept);
    notice(&mut console, "notice of Wi-Fi without its files");
    let in_airplane_mode = |needed: bool| -> Result<Console> {
        let mut console = Console::new(1, scale)?;
        console.bluetooth(vec![]);
        if needed {
            // The one connected by Bluetooth.
            console.input(Input::Controller(ControllerEvent::Active { id: 1 }));
        }
        console.open_section(3);
        console.press(Action::Accept);
        Ok(console)
    };
    let mut console = in_airplane_mode(true)?;
    console.presses(&[Action::Down, Action::Accept]);
    notice(&mut console, "notice of a controller that needs Bluetooth");
    let mut console = in_airplane_mode(false)?;
    console.press(Action::L1);
    console.presses(&[Action::Down; 6]);
    console.press(Action::Accept);
    notice(&mut console, "notice of Bluetooth off");
    let mut console = Console::new(1, scale)?;
    console.input(Input::SoundOutput(SoundOutput::Speakers));
    console.input(Input::Tick);
    console.input(Input::SoundOutput(SoundOutput::Device(
        HEADPHONES.to_owned(),
    )));
    console.input(Input::Tick);
    notice(&mut console, "notice of a sound output with a long name");
    let mut console = Console::new(1, scale)?;
    console.suspend();
    console.open_controllers();
    console.presses(&[Action::Accept, Action::Accept]);
    notice(&mut console, "notice of a game to close to test buttons");
    let mut console = Console::new(1, scale)?;
    console.open_controllers();
    console.presses(&[Action::Accept, Action::Accept]);
    console.input(Input::Test(TestEvent::Ended));
    notice(&mut console, "notice of a test that failed");
    let paired = device("paired", bluetooth::Kind::Gamepad);
    let mut console = Console::new(1, scale)?;
    console.bluetooth(vec![paired.clone()]);
    console.input(Input::Bluetooth(Event::ForgetFailed {
        device: paired.id,
        failure: Failure::Other,
    }));
    notice(&mut console, "notice of a device not forgotten");
    let mut console = Console::new(1, scale)?;
    console.bluetooth(vec![]);
    console.open_pairing_row();
    console.press(Action::Accept);
    console.input(Input::Bluetooth(Event::Found(vec![
        device("found", bluetooth::Kind::Gamepad),
        device("keys", bluetooth::Kind::Keyboard),
    ])));
    console.presses(&[Action::Accept, Action::Down, Action::Accept]);
    notice(&mut console, "notice of a device that waits for another");

    let version = || VERSION.to_owned();
    let drive = DriveId(1);
    for report in [
        updates::Report::Found {
            drive,
            version: version(),
            directory: "/run/media/drive".into(),
        },
        updates::Report::Untrusted(drive),
        updates::Report::Ready { version: version() },
        updates::Report::Stopped(updates::Failure::NotWritten),
        updates::Report::Updated { version: version() },
        updates::Report::RolledBack { version: version() },
    ] {
        let mut console = Console::new(3, scale)?;
        console.plug(1);
        console.input(Input::Update(report.clone()));
        notice(&mut console, &format!("notice of {report:?}"));
    }

    for taken in [
        Ok(()),
        Err(album::TakeError::NoRoom),
        Err(album::TakeError::Failed),
    ] {
        let mut console = Console::new(3, scale)?;
        console.play();
        console.input(Input::Album(album::Report::Taken(taken)));
        notice(&mut console, &format!("notice of a picture, {taken:?}"));
    }
    let copied_all = Ok(Copied {
        written: PICTURES,
        already_there: 0,
    });
    for (end, removable) in [
        (copied_all, true),
        (copied_all, false),
        (Err(album_copy::Failure::Busy), true),
        (Err(album_copy::Failure::ReadOnly), true),
        (Err(album_copy::Failure::NoRoom), true),
        (Err(album_copy::Failure::Failed), true),
        (Err(album_copy::Failure::Failed), false),
        (
            Err(album_copy::Failure::Interrupted(Interruption::DriveRemoved)),
            true,
        ),
    ] {
        let mut console = Console::new(3, scale)?;
        console.open_album(Some(console::pictures(PICTURES)?));
        console.plug(1);
        console.presses(&[Action::Option, Action::Accept, Action::Guide]);
        console.input(copied(end, removable));
        notice(
            &mut console,
            &format!("notice of a copy that ended, {end:?}, removable: {removable}"),
        );
    }
    let mut console = Console::new(3, scale)?;
    console.open_album(Some(console::pictures(PICTURES)?));
    console.plug(1);
    console.presses(&[Action::Option, Action::Accept]);
    console.input(Input::PowerKey { pressed: true });
    console.input(Input::PowerKey { pressed: false });
    notice(&mut console, "notice of a copy to wait for");

    let mut console = Console::new(3, scale)?;
    console.input(Input::ResetRefused);
    notice(&mut console, "notice of a refused factory reset");

    let mut console = Console::new(3, scale)?;
    console.input(Input::ChargeLimitUnchanged);
    notice(
        &mut console,
        "notice of a charge limit that stays as it was",
    );
    for (free, scene) in [(1_400_000_000, "almost full"), (0, "full")] {
        let mut console = Console::new(3, scale)?;
        let free = vec![(GamesPlace::Console, free)];
        console.input(Input::Import(Report::FreeSpace(free)));
        notice(
            &mut console,
            &format!("notice of a storage that is {scene}"),
        );
    }

    let mut console = Console::new(3, scale)?;
    console.connect_display();
    console.plug(1);
    console.import(Report::Scanned {
        drive: DriveId(1),
        scan: ScanId(2),
        found: Some(found(ScanId(2))?),
    });
    notice(&mut console, "notices of a display and a drive");

    let mut console = Console::new(3, scale)?;
    console.input(Input::LevelKey {
        key: LevelKey::Step {
            level: Level::Volume,
            up: false,
        },
        pressed: true,
    });
    check.view(
        &mut console,
        "NoticeLayer",
        "LevelIndicator",
        "level indicator, muted",
    );
    Ok(())
}

fn no_controller(check: &mut Check, scale: UiScale) -> Result<()> {
    let mut shows = |console: &mut Console, shows: &str, scene: &str| {
        check.view(
            console,
            "NoController",
            shows,
            &format!("no controller, {scene}"),
        );
    };
    let gamepad = DeviceId("gamepad".to_owned());
    let found = Device {
        id: gamepad.clone(),
        name: CONTROLLER.to_owned(),
        address: "gamepad".to_owned(),
        kind: bluetooth::Kind::Gamepad,
        connected: false,
        trusted: false,
    };
    let ended = |result| Event::PairingEnded {
        device: gamepad.clone(),
        result,
    };
    let mut console = Console::new(1, scale)?;
    console.lose_controllers();
    shows(&mut console, "DialogCard", "without Bluetooth");
    console.input(Input::Bluetooth(Event::Adapter(bluetooth::Adapter::On)));
    shows(&mut console, "Spinner", "searching");
    console.input(Input::Bluetooth(Event::Found(vec![found.clone()])));
    console.input(Input::Bluetooth(Event::PairingStarted(gamepad.clone())));
    shows(&mut console, "Spinner", "connecting");
    console.input(Input::Bluetooth(ended(Err(Failure::NoAnswer))));
    shows(&mut console, "DialogCard", "failed");
    console.input(Input::Bluetooth(Event::PairingStarted(gamepad.clone())));
    console.input(Input::Bluetooth(Event::Paired(vec![found.clone()])));
    console.input(Input::Bluetooth(ended(Ok(()))));
    for event in [
        ControllerEvent::Connected { id: 3 },
        ControllerEvent::Connection {
            id: 3,
            connection: Connection::Bluetooth,
        },
        ControllerEvent::Address {
            id: 3,
            address: found.address,
        },
        ControllerEvent::Player { id: 3, number: 1 },
        ControllerEvent::Done,
    ] {
        console.input(Input::Controller(event));
    }
    shows(&mut console, "DialogCard", "waiting for a press");
    Ok(())
}
