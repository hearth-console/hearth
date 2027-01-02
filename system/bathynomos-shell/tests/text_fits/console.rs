//! A console without a screen: the real state and its controller, driven by the
//! inputs of a player and of the system.

use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bathynomos_components::{LIST, TEXTS_DIR};
use bathynomos_design::avatars;
use bathynomos_games::{
    ButtonMarks, ENGINE_MANIFEST, Engine, Engines, GameId, PlayerEngineDirs, PlayerEngines,
    SystemId,
};
use bathynomos_library::{
    CatalogueAddress, DriveContents, DriveEntry, DriveFolder, FoundEngine, FoundRecipe, Game,
    GameFiles, GameTypes, InstalledProgram, InstalledSoftware, Interrupt, Offer, Parts,
    Place as GamesPlace, Play, Profile, ProfileName, Reason, RecipeOrigin, Save, Usage,
};
use bathynomos_recipe::{Kind, Recipe};
use bathynomos_shell::audio;
use bathynomos_shell::bridge::controller::ffi::QAbstractListModel;
use bathynomos_shell::clock::{self, Date, Time};
use bathynomos_shell::controller::{Installed, Services, ShellController};
use bathynomos_shell::drives::{Drive, DriveId};
use bathynomos_shell::first_boot::Step;
use bathynomos_shell::home_devices;
use bathynomos_shell::importer::{Found, Place, Report};
use bathynomos_shell::installation::Found as Installation;
use bathynomos_shell::language::Language;
use bathynomos_shell::library::{Library, Systems};
use bathynomos_shell::player_engines::{self, ListingId};
use bathynomos_shell::settings::{Settings, UiScale};
use bathynomos_shell::state::{
    Action, Configuration, Connection, ControllerBattery, ControllerEvent, Display, DisplayEvent,
    Identity, Input, ScanId, Shell, Volume,
};
use bathynomos_shell::storage;
use bathynomos_test_n3ds as n3ds;
use bathynomos_test_playstation2 as playstation2;
use bathynomos_wireless::bluetooth::{self, Device};
use bathynomos_wireless::network::{
    Event, InvalidSsid, Network, NetworkId, Security, Signal, Ssid, State, Wifi, Wired, WiredLink,
};
use cxx::UniquePtr;
use cxx_qt::QObject;
use cxx_qt::casting::Upcast;
use cxx_qt_lib::QObjectMutPtr;

/// The names the console is given, as long as they come.
pub const GAME: &str = "The Extraordinary Voyage of the Lantern Bearers: Return to the Drowned Kingdom of Aldermoor – Definitive Edition";
pub const OTHER_GAME: &str =
    "Rowan Court and the Seventeen Clockmakers of the Old Harbour District";
pub const CONTROLLER: &str = "Sony Interactive Entertainment DualSense Edge Wireless Controller";
pub const HEADPHONES: &str = "Bang & Olufsen Beoplay H100 Wireless Noise Cancelling Headphones";
pub const DISPLAY: &str = "Goldstar Company Ltd OLED65C3PLA Television in the Living Room";
pub const DRIVE: &str = "HOLIDAY BACKUP DRIVE OF THE WHOLE FAMILY 2027";
pub const ARCHIVE: &str = "every game of the attic, sorted and checked twice.bathynomos";
/// What a recipe calls a file of the player's.
pub const FILE: &str = "The main data file of your own copy, original edition";
/// An engine that the player brings, and a system that it runs, as long as their names
/// may be.
pub const ENGINE: &str = "The Extraordinary Lantern Engine of the Old Harbour District";
/// The place among [`engines_added`] of the one that works.
pub const ABLE_ENGINE: usize = 2;
pub const SYSTEM: &str = "Aldermoor Drowned Kingdom Entertainment Computer System 4000";
/// As wide as 16 letters come.
pub const PROFILE: &str = "WWWWWWWWWWWWWWWW";

/// The `index`th profile: every other one has a name of its own.
pub fn profile(index: usize) -> Result<Profile, Box<dyn Error>> {
    Ok(Profile {
        id: format!("0000000000004000{:016x}", (8 << 60) | index).parse()?,
        name: if index.is_multiple_of(2) {
            ProfileName::Default(u32::try_from(index + 1)?)
        } else {
            ProfileName::Chosen(PROFILE.to_owned())
        },
        avatar: avatars::DEFAULT.to_owned(),
        theme: String::new(),
        created: SystemTime::UNIX_EPOCH,
        shows_achievements: false,
        records_activity: true,
    })
}

pub const NETWORK: &str = "The Old Harbour District Library";

/// A network of this kind, under [`NETWORK`].
pub fn network(
    security: Security,
    signal: Option<Signal>,
    known: bool,
) -> Result<Network, InvalidSsid> {
    let ssid = Ssid::new(NETWORK)?;
    Ok(Network {
        id: NetworkId { ssid, security },
        signal,
        known,
    })
}

/// Wi-Fi turned on, not connected.
pub fn wifi(networks: Vec<Network>) -> Wifi {
    Wifi {
        enabled: true,
        hardware_blocked: false,
        ready: true,
        networks,
        connection: None,
        failure: None,
    }
}

/// Every engine manifest of `cores/`, and those of native programs and Windows games.
fn engines() -> Result<Engines, Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir()?;
    for engine in ["native", "proton"] {
        fs::copy(
            root.join("image").join(engine).join("engine.toml"),
            dir.path().join(engine).with_extension("toml"),
        )?;
    }
    for entry in fs::read_dir(root.join("cores"))? {
        let core = entry?;
        let manifest = core.path().join("engine.toml");
        if manifest.exists() {
            let name = dir.path().join(core.file_name()).with_extension("toml");
            fs::copy(manifest, name)?;
        }
    }
    Ok(Engines::load(dir.path())?)
}

/// The manifest of an engine named [`ENGINE`], which has a network and runs two systems.
fn engine_manifest(id: &str) -> String {
    format!(
        r#"
format = 1
id = "{id}"
name = "{ENGINE}"
control = "none"
network = true
systems = ["x-{id}", "x-{id}-2"]
exec = ["{{engine_dir}}/runner", "{{content}}"]

[system.x-{id}]
name = "{SYSTEM}"
extensions = ["{id}"]

[system.x-{id}-2]
name = "{SYSTEM}"
extensions = ["{id}2"]
"#
    )
}

/// The engines in use once the player added one that works, for a system of BathynomOS too, then
/// one refused for each reason.
pub fn engines_added() -> Result<Systems, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let dirs = PlayerEngineDirs {
        engines: dir.path().join("engines"),
        data: dir.path().join("data"),
    };
    let same_games = engine_manifest("same").replace("\"same\"]", "\"twin\"]");
    for (id, manifest) in [
        (
            "able",
            format!("import_dir = \"files\"\n{}", engine_manifest("able"))
                .replace("systems = [", "systems = [\"gba\", "),
        ),
        ("mistake", "format = 1".to_owned()),
        ("newer", "format = 2".to_owned()),
        ("same", same_games),
        ("twin", engine_manifest("twin")),
    ] {
        let engine = dirs.engines.join(id);
        fs::create_dir_all(&engine)?;
        fs::write(engine.join(ENGINE_MANIFEST), manifest)?;
    }
    let shipped = engines()?;
    let player = PlayerEngines::load(&dirs, &shipped, &[], HashMap::new(), None)?;
    Ok(Systems::of(&shipped.with_player_engines(player)))
}

/// What the scan of a drive finds that holds engines alone: one that the player added
/// already, a new one, then those that cannot be added.
pub fn with_engines(scan: ScanId) -> Result<Arc<Found>, Box<dyn Error>> {
    let dirs = PlayerEngineDirs {
        engines: "/var/lib/bathynomos/engines".into(),
        data: "/var/lib/bathynomos/engine-data".into(),
    };
    let drive = Path::new("/run/media/drive");
    let mut engines = Vec::new();
    for id in ["able", "new"] {
        engines.push(FoundEngine {
            path: drive.join(id),
            size: 888_800_000,
            engine: Ok(Engine::parse_player(&engine_manifest(id), &dirs, &[])?),
            recipe: None,
        });
    }
    let refused = [
        Reason::Damaged,
        Reason::NeedsNewerBathynomos,
        Reason::NotForThisConsole,
        Reason::NotRecognised,
    ];
    engines.extend(refused.map(|reason| FoundEngine {
        path: drive.join(ARCHIVE),
        size: 0,
        engine: Err(reason),
        recipe: None,
    }));
    Ok(Arc::new(Found {
        place: Place::Drive(DriveId(1)),
        scan,
        contents: DriveContents {
            engines,
            ..DriveContents::default()
        },
    }))
}

/// Game `index` of the console: long names, then short ones.
pub fn game(index: usize) -> Result<Game, Box<dyn Error>> {
    let title = match index {
        0 => GAME.to_owned(),
        1 => OTHER_GAME.to_owned(),
        _ => format!("Copper Tide {index}"),
    };
    Ok(Game {
        id: format!("{index:064x}").parse()?,
        // The console whose controller has the most buttons.
        system: SystemId::Ps1,
        title,
        place: GamesPlace::Console,
        files: Some(GameFiles {
            content: PathBuf::from(format!("/library/games/{index}/game.chd")),
            content_dir: None,
        }),
        installed: false,
        program: None,
        // One that is no longer there, for the first recent game and for one past that row.
        cover: matches!(index, 0 | 12)
            .then(|| PathBuf::from(format!("/library/games/{index}/cover.png"))),
        size: 734_003_200 - index as u64,
        added: SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        slow: index == 0,
    })
}

/// The longest address of a catalogue, with the longest name of a server.
pub fn longest_address() -> String {
    let server = format!("{}.org/", "m".repeat(63));
    let path = "m".repeat(CatalogueAddress::LIMIT - server.len());
    server + &path
}

/// The recipes of the first apps.
pub const APPS: [&str; 2] = ["example-quest", "example-films"];

/// The same as [`game`], an app of a catalogue.
fn app(index: usize) -> Result<Game, Box<dyn Error>> {
    let address = CatalogueAddress::parse(&longest_address()).ok_or("no address")?;
    let known = game(index)?;
    Ok(Game {
        id: APPS.get(index).map_or(known.id, |id| GameId::of_recipe(id)),
        system: SystemId::Native,
        program: Some(InstalledProgram {
            kind: Kind::App,
            origin: RecipeOrigin::Catalogue(address),
            revision: 1,
            touch: false,
        }),
        ..known
    })
}

/// The same as [`game`], a folder of a Windows game.
pub fn windows_game(index: usize) -> Result<Game, Box<dyn Error>> {
    Ok(Game {
        system: SystemId::Pc,
        ..game(index)?
    })
}

/// What the console holds: apps, then games.
fn titles(games: usize, apps: usize) -> Result<Vec<Game>, Box<dyn Error>> {
    let apps_first = (0..apps).map(app).chain((apps..apps + games).map(game));
    apps_first.collect()
}

/// Platforms of long and short names, one of two screens among them.
pub const PLATFORMS: [SystemId; 4] = [SystemId::Ps1, SystemId::Nds, SystemId::Snes, SystemId::Md];

/// The history of game `index`: the first two were played.
fn play(index: usize) -> Play {
    Play {
        favourite: false,
        play_time: Duration::from_secs(1234 * 3600 + 56 * 60),
        last_played: (index < 2)
            .then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(1_726_000_000 - index as u64)),
    }
}

/// What the scan of a drive with long file names finds: games, one of them on the
/// console already, then files that are none.
pub fn found(scan: ScanId) -> Result<Arc<Found>, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let (library, drive) = (dir.path().join("library"), dir.path().join("drive"));
    let library = bathynomos_library::Library::open(
        &library,
        &dir.path().join("catalog"),
        Path::new(bathynomos_library::DISC_READER),
    )?;
    fs::create_dir(&drive)?;
    let drive = [drive];
    let read = || -> Result<DriveContents, Box<dyn Error>> {
        let contents = library.scan(
            &drive,
            &GameTypes::known(&[SystemId::Gba]),
            &Interrupt::new(),
            |_| {},
        )?;
        Ok(contents.ok_or("the scan was interrupted")?)
    };
    fs::write(drive[0].join(format!("{OTHER_GAME}.gba")), "known")?;
    library.import(
        &read()?.games,
        GamesPlace::Console,
        &Interrupt::new(),
        |_| {},
    );
    for title in [GAME, "Copper Tide", "Moss Hollow", "Opal Ridge", "Quartz"] {
        fs::write(drive[0].join(format!("{title}.gba")), title)?;
    }
    for index in 0..9 {
        let name = format!("{index} {ARCHIVE}");
        fs::write(drive[0].join(name), "not a package")?;
    }
    Ok(Arc::new(Found {
        place: Place::Drive(DriveId(1)),
        scan,
        contents: read()?,
    }))
}

/// The same as [`found`], of a drive with the system software of a console and nothing else.
pub fn system_software(scan: ScanId) -> Result<Arc<Found>, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let library = bathynomos_library::Library::open(
        &dir.path().join("library"),
        &dir.path().join("catalog"),
        Path::new(bathynomos_library::DISC_READER),
    )?;
    let drive = dir.path().join("drive");
    fs::create_dir(&drive)?;
    fs::write(drive.join("dump.bin"), playstation2::system_software())?;
    let contents = library.scan(
        &[drive],
        &GameTypes::known(&[SystemId::Ps2]),
        &Interrupt::new(),
        |_| {},
    )?;
    Ok(Arc::new(Found {
        place: Place::Drive(DriveId(1)),
        scan,
        contents: contents.ok_or("the scan was interrupted")?,
    }))
}

/// What the scan of a drive finds that holds the folders of Windows games with long
/// names, those after the first for the first game of the console.
pub fn folders(scan: ScanId) -> Result<Arc<Found>, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let library = bathynomos_library::Library::open(
        &dir.path().join("library"),
        &dir.path().join("catalog"),
        Path::new(bathynomos_library::DISC_READER),
    )?;
    // The least of a program with windows.
    let mut program = vec![0; 0x100];
    program[..2].copy_from_slice(b"MZ");
    program[0x3c] = 0x40;
    program[0x40..0x46].copy_from_slice(b"PE\0\0\x64\x86");
    program[0x40 + 92] = 2;
    let drive = dir.path().join("drive");
    for name in [OTHER_GAME, GAME] {
        let folder = drive.join(name);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("game.exe"), &program)?;
        fs::write(folder.join("data"), name)?;
    }
    let contents = library.scan(
        &[drive],
        &GameTypes::known(&[SystemId::Pc]),
        &Interrupt::new(),
        |_| {},
    )?;
    let mut contents = contents.ok_or("the scan was interrupted")?;
    for find in contents.games.iter_mut().skip(1) {
        find.send_to(Some(windows_game(0)?.id));
    }
    Ok(Arc::new(Found {
        place: Place::Drive(DriveId(1)),
        scan,
        contents,
    }))
}

/// What the scan of a drive finds that holds a Nintendo 3DS game with its update and its
/// add-on, those of a game of the console, and an update alone.
pub fn titles_for_games(scan: ScanId) -> Result<Arc<Found>, Box<dyn Error>> {
    const TITLES: [(&str, u32, u32); 6] = [
        ("a.cia", n3ds::GAME, 1),
        ("b.cia", n3ds::UPDATE, 1),
        ("c.cia", n3ds::ADD_ON, 1),
        ("d.cia", n3ds::UPDATE, 2),
        ("e.cia", n3ds::ADD_ON, 2),
        ("f.cia", n3ds::UPDATE, 3),
    ];
    let dir = tempfile::tempdir()?;
    let library = bathynomos_library::Library::open(
        &dir.path().join("library"),
        &dir.path().join("catalog"),
        Path::new(bathynomos_library::DISC_READER),
    )?;
    let drive = dir.path().join("drive");
    fs::create_dir(&drive)?;
    for (file, kind, game) in TITLES {
        let title = n3ds::Title {
            kind,
            game,
            version: 0,
            contents: &[(0, &n3ds::program(game))],
            absent: &[],
            name: Some(GAME),
            encrypted: false,
        };
        fs::write(drive.join(file), title.build())?;
    }
    let contents = library.scan(
        &[drive],
        &GameTypes::known(&[SystemId::N3ds]),
        &Interrupt::new(),
        |_| {},
    )?;
    let mut contents = contents.ok_or("the scan was interrupted")?;
    let game = windows_game(0)?.id;
    // Those of the console, in the order of their files.
    for find in &mut contents.games[3..5] {
        find.send_to(Some(game));
    }
    Ok(Arc::new(Found {
        place: Place::Drive(DriveId(1)),
        scan,
        contents,
    }))
}

/// What the scan of a drive finds that holds a recipe alone, with long words: it
/// needs one file, which the drive has twice, and can do without another.
pub fn with_recipe(scan: ScanId) -> Result<Arc<Found>, Box<dyn Error>> {
    let recipe = format!(
        r#"
format = 1
id = "example-quest"
revision = 2
type = "app"
title = "{GAME}"
version = "2027.01.15-preview"
licence = "GPL-3.0-or-later"
sources = "https://quest.example/sources"
build = "modified"
processors = ["x86_64", "aarch64"]
builder = "{PROFILE}"
network = true
drives = true
exec = ["{{program}}/quest", "--name={{player}}", "{{file:original}}", "{{file:patch}}"]

[[download]]
url = "https://quest.example/quest.tar"
size = 98765432100
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
kind = "tar"
unpacked = 98765432100
from = "{NETWORK}"
licence = "MIT"
sources = "https://quest.example/library"

[[file]]
id = "original"
label = "{FILE}"
extensions = ["exa"]

[[file]]
id = "patch"
label = "Its patch"
extensions = ["pat"]
optional = true
"#
    );
    let drive = Path::new("/run/media/drive");
    let copies = vec![drive.join(ARCHIVE), drive.join(format!("2 {ARCHIVE}"))];
    let found = FoundRecipe {
        path: drive.join("quest.bathynomos-recipe"),
        digest: [0; 32],
        recipe: Recipe::parse(&recipe)?,
        origin: RecipeOrigin::Drive,
        parts: Parts {
            downloads: vec![vec![drive.join("quest.tar")]],
            offered: vec![copies, Vec::new()],
        },
        offer: Offer::Current,
    };
    Ok(Arc::new(Found {
        place: Place::Drive(DriveId(1)),
        scan,
        contents: DriveContents {
            recipes: vec![found],
            ..DriveContents::default()
        },
    }))
}

/// The entries of quick access over a game, on a console with every one.
pub const MENU_ENTRIES: usize = 7;
/// The pictures of the profiles.
const AVATARS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../interface/bathynomos-design/assets/avatars"
);
/// The pictures of the themes.
const THEMES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../interface/bathynomos-design/assets/themes"
);
/// The sheets of the controls of machines.
pub const CONTROLLERS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../image/mkosi.extra/usr/share/bathynomos/controllers"
);

/// The device in sysfs of the controller `id`.
fn device(id: u32) -> PathBuf {
    PathBuf::from(format!("/sys/devices/{id}"))
}

/// Which layout a process lays out: the focus moves otherwise in that of a narrow
/// screen.
pub const NARROW: &str = "TEXT_FITS_NARROW";

pub fn is_narrow() -> bool {
    std::env::var_os(NARROW).is_some()
}

pub struct Console {
    pub controller: UniquePtr<ShellController>,
    now: u64,
    /// What is asked of the other devices of the home, which do not answer.
    _asked_of_home: async_channel::Receiver<home_devices::Command>,
    /// How many folders were read.
    listings: u32,
}

impl Console {
    /// The controller as QML takes it.
    pub fn object(&mut self) -> QObjectMutPtr {
        let model: Pin<&mut QAbstractListModel> = self.controller.pin_mut().upcast_pin();
        let object: Pin<&mut QObject> = model.upcast_pin();
        // SAFETY: the only engine that gets it goes before the console does, and uses
        // it while the console runs nothing else.
        #[allow(unsafe_code)]
        unsafe {
            QObjectMutPtr::from_raw(std::ptr::from_mut(object.get_unchecked_mut()))
        }
    }

    /// A console with `games` games and two controllers, at home.
    pub fn new(games: usize, scale: UiScale) -> Result<Self, Box<dyn Error>> {
        Self::prepared(games, scale, |_| {})
    }

    /// A console without games, at `step` of the first boot.
    pub fn first_boot(step: Step, scale: UiScale) -> Result<Self, Box<dyn Error>> {
        Self::started(vec![], 1, scale, Some(Input::FirstBoot(step)), |_| {})
    }

    /// A console that started from the installation medium.
    pub fn installer(scale: UiScale) -> Result<Self, Box<dyn Error>> {
        let found = Input::Installer(Installation::Nothing);
        Self::started(vec![], 1, scale, Some(found), |_| {})
    }

    /// The same as [`Console::new`], with `profiles` profiles.
    pub fn with_profiles(
        games: usize,
        profiles: usize,
        scale: UiScale,
    ) -> Result<Self, Box<dyn Error>> {
        Self::started(titles(games, 0)?, profiles, scale, None, |_| {})
    }

    /// The same as [`Console::with_profiles`], as the console starts and asks who plays.
    pub fn turned_on(profiles: usize, scale: UiScale) -> Result<Self, Box<dyn Error>> {
        Self::started(
            titles(3, 0)?,
            profiles,
            scale,
            Some(Input::PoweredOn),
            |_| {},
        )
    }

    /// The same as [`Console::with_profiles`], with `apps` apps before the games.
    pub fn with_apps(
        apps: usize,
        games: usize,
        profiles: usize,
        scale: UiScale,
    ) -> Result<Self, Box<dyn Error>> {
        Self::started(titles(games, apps)?, profiles, scale, None, |_| {})
    }

    /// A console with a game of two screens.
    pub fn with_two_screens(scale: UiScale) -> Result<Self, Box<dyn Error>> {
        let mut titles = titles(1, 0)?;
        titles[0].system = SystemId::Nds;
        Self::started(titles, 1, scale, None, |_| {})
    }

    /// The same as [`Console::new`], its games in need of system software, which it has or not.
    pub fn needing_software(
        games: usize,
        has: bool,
        scale: UiScale,
    ) -> Result<Self, Box<dyn Error>> {
        let system = SystemId::Ps2;
        let mut titles = titles(games, 0)?;
        for title in &mut titles {
            title.system = system;
        }
        let mut console = Self::started(titles, 1, scale, None, |_| {})?;
        let size = 4_194_304;
        let installed = Vec::from_iter(has.then_some(InstalledSoftware { system, size }));
        console.input(Input::Storage(storage::Report::SystemSoftware(installed)));
        Ok(console)
    }

    /// The same as [`Console::new`], with a game of each of [`PLATFORMS`] first,
    /// and every game a favourite.
    pub fn with_platforms(games: usize, scale: UiScale) -> Result<Self, Box<dyn Error>> {
        let mut titles = titles(games, 0)?;
        for (title, system) in titles.iter_mut().zip(PLATFORMS) {
            title.system = system;
        }
        let ids: Vec<_> = titles.iter().map(|title| title.id).collect();
        let mut console = Self::started(titles, 1, scale, None, |_| {})?;
        let profile = profile(0)?.id;
        for (index, game) in ids.into_iter().enumerate() {
            let play = Play {
                favourite: true,
                ..play(index)
            };
            console.input(Input::Marked {
                profile,
                game,
                play,
            });
        }
        Ok(console)
    }

    /// The end of a session of game `index`.
    pub fn record(&mut self, index: usize) -> Result<(), Box<dyn Error>> {
        let game = game(index)?.id;
        self.input(Input::Played {
            game,
            play: play(0),
        });
        Ok(())
    }

    /// The same as [`Console::with_profiles`], its games for Windows.
    pub fn for_windows(
        games: usize,
        profiles: usize,
        scale: UiScale,
    ) -> Result<Self, Box<dyn Error>> {
        let games = (0..games).map(windows_game).collect::<Result<_, _>>()?;
        Self::started(games, profiles, scale, None, |_| {})
    }

    /// The same as [`Console::new`], its state `prepare`d.
    pub fn prepared(
        games: usize,
        scale: UiScale,
        prepare: impl FnOnce(&mut Shell),
    ) -> Result<Self, Box<dyn Error>> {
        Self::started(titles(games, 0)?, 1, scale, None, prepare)
    }

    /// An app used by touch in front, without a controller.
    pub fn in_a_touch_app(scale: UiScale) -> Result<Self, Box<dyn Error>> {
        let mut app = app(0)?;
        if let Some(program) = &mut app.program {
            program.touch = true;
        }
        let mut console = Self::started(vec![app], 1, scale, None, |_| {})?;
        console.play();
        console.input(Input::TouchScreen(true));
        console.lose_controllers();
        Ok(console)
    }

    fn started(
        games: Vec<Game>,
        profiles: usize,
        scale: UiScale,
        setup: Option<Input>,
        prepare: impl FnOnce(&mut Shell),
    ) -> Result<Self, Box<dyn Error>> {
        let ids = games.iter().map(|game| game.id);
        let history = ids.enumerate().map(|(index, id)| (id, play(index)));
        let history = history.collect();
        let mut settings = Settings::default();
        settings.preferences.ui_scale = scale;
        // Lists are at their place at once.
        settings.preferences.reduced_motion = true;
        let library = Library::playable(games, history, Systems::of(&engines()?));
        let mut shell = Shell::new(settings);
        shell.handle(0, Input::Language(language()));
        if let Some(setup) = setup {
            shell.handle(0, setup);
        }
        for (id, connection) in [(1, Connection::Bluetooth), (2, Connection::BuiltIn)] {
            for event in [
                ControllerEvent::Connected { id },
                ControllerEvent::Named {
                    id,
                    name: CONTROLLER.to_owned(),
                },
                ControllerEvent::Connection { id, connection },
                ControllerEvent::Device {
                    id,
                    syspath: device(id),
                },
                ControllerEvent::Player { id, number: id },
                ControllerEvent::Active { id },
                ControllerEvent::Done,
            ] {
                shell.handle(0, Input::Controller(event));
            }
        }
        let batteries = [1, 2].map(|id| ControllerBattery {
            syspath: device(id).join("power_supply/battery"),
            serial: String::new(),
            percent: 100,
        });
        shell.handle(0, Input::ControllerBatteries(batteries.to_vec()));
        let profiles = (0..profiles).map(profile).collect::<Result<Vec<_>, _>>()?;
        shell.handle(
            0,
            Input::LibraryOpened {
                library,
                current: profiles[0].id,
                profiles,
            },
        );
        shell.handle(0, Input::ScreenReady);
        prepare(&mut shell);
        // Nothing carries the effects out.
        let (home_devices, asked_of_home) = async_channel::unbounded();
        let services = Services {
            supervisor: async_channel::unbounded().0,
            power: async_channel::unbounded().0,
            volume: audio::channel().0,
            sounds: pipewire::channel::channel().0,
            brightness: async_channel::unbounded().0,
            language: async_channel::unbounded().0,
            charge_limit: async_channel::unbounded().0,
            clock: async_channel::unbounded().0,
            catalogues: async_channel::unbounded().0,
            home_devices,
            achievements: async_channel::unbounded().0,
            importer: async_channel::unbounded().0,
            engines: async_channel::unbounded().0,
            storage: async_channel::unbounded().0,
            transfers: async_channel::unbounded().0,
            recipes: async_channel::unbounded().0,
            updates: async_channel::unbounded().0,
            installer: async_channel::unbounded().0,
            bluetooth: async_channel::unbounded().0,
            network: async_channel::unbounded().0,
        };
        let installed = Installed {
            avatars: AVATARS.into(),
            achievements: "".into(),
            themes: THEMES.into(),
            controllers: CONTROLLERS.into(),
            components: LIST.into(),
            licences: TEXTS_DIR.into(),
        };
        let mut console = Self {
            controller: ShellController::create(shell, services, installed),
            now: 10_000,
            _asked_of_home: asked_of_home,
            listings: 0,
        };
        // The controllers are no longer waited for.
        console.input(Input::Tick);
        console.input(Input::Narrow(is_narrow()));
        console.input(Input::Recovered(None));
        console.input(Input::Foreground(None));
        console.input(Input::SleepAvailable(true));
        console.input(Input::Volume(Some(Volume {
            percent: 100,
            muted: true,
        })));
        console.input(Input::Brightness(Some(100)));
        console.input(Input::Marks(ButtonMarks::Unknown));
        console.input(Input::TimeZone(
            "America/Argentina/ComodRivadavia".to_owned(),
        ));
        Ok(console)
    }

    pub fn input(&mut self, input: Input) {
        self.now += 1000;
        let now = self.now;
        self.controller.pin_mut().handle(now, input);
    }

    pub fn press(&mut self, action: Action) {
        self.now += 1000;
        let now = self.now;
        let mut controller = self.controller.pin_mut();
        controller.as_mut().handle(now, Input::Pressed(action));
        controller.handle(now, Input::Released(action));
    }

    pub fn presses(&mut self, actions: &[Action]) {
        for &action in actions {
            self.press(action);
        }
    }

    /// The controllers go, and do not come back.
    pub fn lose_controllers(&mut self) {
        for id in [1, 2] {
            self.input(Input::Controller(ControllerEvent::Removed { id }));
        }
        self.input(Input::Controller(ControllerEvent::Done));
    }

    /// Connects a television beside the console's own panel.
    pub fn connect_display(&mut self) {
        let displays = [
            Display {
                id: 1,
                connector: "eDP-1".to_owned(),
                built_in: true,
                identity: None,
            },
            Display {
                id: 2,
                connector: "HDMI-A-1".to_owned(),
                built_in: false,
                identity: Some(Identity {
                    make: String::new(),
                    model: DISPLAY.to_owned(),
                    serial: String::new(),
                }),
            },
        ];
        self.input(Input::Display(DisplayEvent::LidClosed(false)));
        for display in displays {
            self.input(Input::Display(DisplayEvent::Connected(display)));
            self.configured(0, 1);
        }
        self.configured(1, 2);
    }

    /// The compositor turned on the display `id` alone.
    fn configured(&mut self, serial: u32, id: u32) {
        self.input(Input::Display(DisplayEvent::Configured {
            serial,
            configuration: Configuration {
                enabled: vec![id],
                primary: Some(id),
            },
        }));
    }

    /// Plays the first game of the recent row.
    pub fn play(&mut self) {
        let unit = "game".to_owned();
        self.press(Action::Accept);
        self.input(Input::GameStarted {
            instance: unit.clone(),
        });
        self.input(Input::GameMapped(unit.clone()));
        self.input(Input::Foreground(Some(unit)));
    }

    /// Plays it, then leaves it for home.
    pub fn suspend(&mut self) {
        self.play();
        self.press(Action::Guide);
        self.input(Input::Foreground(None));
    }

    /// Opens Settings on the section after `sections` others.
    pub fn open_section(&mut self, sections: usize) {
        self.presses(&[Action::Down, Action::Right, Action::Accept]);
        for _ in 0..sections {
            self.press(Action::R1);
        }
    }

    /// Opens the page of the focused game, on the action after `options` others.
    pub fn open_options(&mut self, options: usize) {
        self.press(Action::Option);
        self.presses(&vec![Action::Right; options]);
    }

    /// Goes to Power, the last entry of quick access.
    pub fn focus_power(&mut self) {
        self.presses(&[Action::Down; MENU_ENTRIES]);
        if is_narrow() {
            self.presses(&[Action::Right; MENU_ENTRIES]);
        }
    }

    /// Goes to the entry of quick access that closes the game, above Sleep and Power.
    pub fn focus_close(&mut self) {
        self.focus_power();
        let back = if is_narrow() {
            Action::Left
        } else {
            Action::Up
        };
        self.presses(&[back; 2]);
    }

    /// Opens the section of what fills the storage, which holds `saves`.
    pub fn open_storage(&mut self, saves: Vec<Save>, free: i64) {
        self.open_section(3);
        self.input(Input::Storage(storage::Report::Measured(Some(Usage {
            saves,
            previous: HashMap::new(),
            free,
            total: 512_000_000_000,
        }))));
    }

    /// Gives it a network port and an adapter for these networks.
    pub fn networks(&mut self, wifi: Wifi) {
        self.cable(Some(wifi));
    }

    /// Opens Settings > Network on the Wi-Fi of a machine that lacks its files.
    pub fn open_wifi_without_files(&mut self) {
        self.cable(None);
        self.input(Input::WifiLacksFiles(true));
        self.open_section(3);
        // Past Wired connection.
        self.press(Action::Down);
    }

    /// Connects it by cable to a network whose time its clock follows.
    pub fn follow_network_time(&mut self) {
        self.cable(None);
        self.input(Input::NetworkTime(true));
    }

    fn cable(&mut self, wifi: Option<Wifi>) {
        let wired = Some(Wired {
            enabled: true,
            link: WiredLink::Connected,
        });
        self.input(Input::Network(Event::State(Some(State { wifi, wired }))));
    }

    /// Opens the rows of Settings > Network, on the first network.
    pub fn open_networks(&mut self) {
        self.open_section(3);
        // Past Airplane mode, Wired connection and Wi-Fi.
        self.presses(&[Action::Down; 3]);
    }

    /// Gives it a Bluetooth adapter, with which these devices are paired.
    pub fn bluetooth(&mut self, paired: Vec<Device>) {
        for event in [
            bluetooth::Event::Adapter(bluetooth::Adapter::On),
            bluetooth::Event::Paired(paired),
        ] {
            self.input(Input::Bluetooth(event));
        }
    }

    /// Opens the rows of Settings > Controllers, on the first controller.
    pub fn open_controllers(&mut self) {
        self.open_section(2);
    }

    /// Opens the rows of Settings > Controllers, on Change player order.
    pub fn open_order_row(&mut self) {
        self.open_controllers();
        // Past the two controllers, Confirm button, Buttons in games and
        // Vibration.
        self.presses(&[Action::Down; 5]);
    }

    /// Opens the rows of Settings > Controllers, on Pair a controller.
    pub fn open_pairing_row(&mut self) {
        self.open_order_row();
        self.press(Action::Down);
    }

    /// Opens the rows of Settings > Sound, on Pair headphones.
    pub fn open_headphones_row(&mut self) {
        self.open_section(1);
        // Past Volume and Interface sounds.
        self.presses(&[Action::Down; 2]);
    }

    /// Turns developer mode on and opens the page of the engines that the player added.
    pub fn open_engines(&mut self) -> Result<(), Box<dyn Error>> {
        self.open_developer_mode();
        self.presses(&[Action::Accept, Action::Right, Action::Accept]);
        self.input(Input::Systems(engines_added()?));
        self.presses(&[Action::Down, Action::Accept]);
        Ok(())
    }

    /// Opens the page of the files that the one of these engines that works needs.
    pub fn open_engine_files(&mut self) -> Result<(), Box<dyn Error>> {
        self.open_engines()?;
        self.presses(&[Action::Down; ABLE_ENGINE + 1]);
        self.presses(&[Action::Accept; 2]);
        Ok(())
    }

    /// What the root of the drive `drive` holds is known, or cannot be read.
    pub fn folder_read(&mut self, drive: u32, names: Option<&[(&str, bool)]>) {
        let root = Path::new("/run/media").join(format!("drive-{drive}"));
        let entry = |&(name, folder): &(&str, bool)| DriveEntry {
            path: root.join(name),
            folder,
            size: if folder { 0 } else { 888_800_000 },
        };
        let folder = names.map(|names| DriveFolder {
            entries: names.iter().map(entry).collect(),
            cut: true,
        });
        self.listings += 1;
        let listed = player_engines::Report::Listed(ListingId(self.listings), folder);
        self.input(Input::PlayerEngine(listed));
    }

    /// Opens the rows of Settings > System, on Developer mode.
    pub fn open_developer_mode(&mut self) {
        self.open_section(5);
        // Past System update and About.
        self.presses(&[Action::Down; 2]);
    }

    pub fn plug(&mut self, drives: u32) {
        let drives = (1..=drives).map(|id| Drive {
            id: DriveId(id),
            label: (id != 2).then(|| DRIVE.to_owned()),
            size: 2_000_398_934_016,
            mounts: vec![format!("/run/media/drive-{id}").into()],
            labels: (id != 2)
                .then(|| (format!("/run/media/drive-{id}").into(), DRIVE.to_owned()))
                .into_iter()
                .collect(),
            plugged_in: true,
        });
        self.input(Input::Drives(drives.collect()));
    }

    pub fn import(&mut self, report: Report) {
        self.input(Input::Import(report));
    }

    /// Lists the time zones, at noon on the longest date.
    pub fn read_clock(&mut self) -> Result<(), Box<dyn Error>> {
        self.input(Input::TimeZones(clock::time_zones(language())?));
        self.input(Input::Clock {
            date: Date {
                year: 2028,
                month: 9,
                day: 28,
            },
            time: Time {
                hour: 12,
                minute: 58,
            },
        });
        Ok(())
    }
}

/// The language of the process.
pub fn language() -> Language {
    let locale = std::env::var("LC_ALL").unwrap_or_default();
    Language::all()
        .find(|language| locale.starts_with(language.locale()))
        .unwrap_or_default()
}
