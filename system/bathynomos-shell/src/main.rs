//! bathynomos-shell: the home screen and quick access process of BathynomOS.
//!
//! The Qt event loop runs on the main thread, where the state machine
//! lives; the game supervisor runs on its own thread and reports back
//! through the Qt event loop.

use std::env;
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};

use anyhow::{Context, anyhow};
use bathynomos_album::Album;
use bathynomos_games::{Engines, Games, ProfileId, SystemId};
use bathynomos_library::{BathynomosApps, Catalogues, Profile};
use bathynomos_shell::album_copy::AlbumCopier;
use bathynomos_shell::bridge::host::Host;
use bathynomos_shell::catalogues;
use bathynomos_shell::controller::{Installed, Services, ShellController};
use bathynomos_shell::covers::Covers;
use bathynomos_shell::engine_downloads::EngineDownloads;
use bathynomos_shell::engines::{InUse, Wanted};
use bathynomos_shell::first_boot::Step;
use bathynomos_shell::home_keeper::{self, Local, Network};
use bathynomos_shell::importer::{Finds, Importer};
use bathynomos_shell::installation::Found;
use bathynomos_shell::installers::{Fetchers, Installers, Preparers, Unpackers};
use bathynomos_shell::language;
use bathynomos_shell::library::{Library, Systems};
use bathynomos_shell::logind::Inhibit;
use bathynomos_shell::moves::Moves;
use bathynomos_shell::paths::{
    AVATARS_DIR, BATHYNOMOS_APPS_DIR, CATALOG_DIR, CONTROLLERS_DIR, Paths, THEMES_DIR,
};
use bathynomos_shell::profiles;
use bathynomos_shell::recipes::{self, Recipes};
use bathynomos_shell::settings::Settings;
use bathynomos_shell::state::{Input, Shell};
use bathynomos_shell::supervisor::{Command, Supervisor};
use bathynomos_shell::transfers::Transfers;
use bathynomos_shell::{
    achievements, album, audio, backlight, clock, drives, first_boot, home_devices, installation,
    logind, machine, player_engines, storage, updates, upower, wifi_files,
};
use bathynomos_system::{journal, service};
use bathynomos_wireless::{bluetooth, network};
use clap::Parser;
use cxx_qt::CxxQtThread;
use cxx_qt_lib::QGuiApplication;
use futures_util::future::{self, Either};
use tracing::{error, info, warn};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Player data: the library and saves.
    #[arg(long, value_name = "DIR", default_value = "/var/lib/bathynomos")]
    data_dir: PathBuf,

    /// Catalog files that name games.
    #[arg(long, value_name = "DIR", default_value = CATALOG_DIR)]
    catalog: PathBuf,

    /// Pictures that profiles have.
    #[arg(long, value_name = "DIR", default_value = AVATARS_DIR)]
    avatars: PathBuf,

    /// Sheets of the controls of machines.
    #[arg(long, value_name = "DIR", default_value = CONTROLLERS_DIR)]
    controllers: PathBuf,

    /// The list of what the console is made of.
    #[arg(long, value_name = "FILE", default_value = bathynomos_components::LIST)]
    components: PathBuf,

    /// The texts of its licences.
    #[arg(long, value_name = "DIR", default_value = bathynomos_components::TEXTS_DIR)]
    licences: PathBuf,

    /// Pictures of the themes.
    #[arg(long, value_name = "DIR", default_value = THEMES_DIR)]
    themes: PathBuf,

    /// The program that reads discs.
    #[arg(long, value_name = "FILE", default_value = bathynomos_library::DISC_READER)]
    disc_reader: PathBuf,

    /// The list of BathynomOS's own apps, with its keys.
    #[arg(long, value_name = "DIR", default_value = BATHYNOMOS_APPS_DIR)]
    bathynomos_apps: PathBuf,

    /// Engine manifests.
    #[arg(long, value_name = "DIR", default_value = bathynomos_games::ENGINES_DIR)]
    engines: PathBuf,

    /// Where the system looks for updates: a link that the shell makes to the
    /// USB drive that holds one.
    #[arg(long, value_name = "LINK", default_value = updates::SOURCE)]
    updates: PathBuf,

    /// The kernel command line, which tells the installation medium.
    #[arg(long, value_name = "FILE", default_value = installation::KERNEL_COMMAND_LINE)]
    kernel_command_line: PathBuf,

    /// What the installer shares with the unit that installs the system.
    #[arg(long, value_name = "DIR", default_value = installation::DIRECTORY)]
    installation: PathBuf,

    /// Where the system tells that the Wi-Fi of the machine lacks its files.
    #[arg(long, value_name = "DIR", default_value = wifi_files::DIRECTORY)]
    wifi: PathBuf,
}

fn main() -> ExitCode {
    journal::init();
    match run(Cli::parse()) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => {
            error!(code, "the event loop failed");
            ExitCode::FAILURE
        }
        Err(error) => {
            error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Whether no shell ran before this one in the session, which the runtime
/// directory of the unit remembers.
fn is_first_start() -> anyhow::Result<bool> {
    let directory = env::var_os("RUNTIME_DIRECTORY").context("RUNTIME_DIRECTORY is not set")?;
    match File::create_new(Path::new(&directory).join("started")) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error).context("cannot write in the runtime directory"),
    }
}

fn run(cli: Cli) -> anyhow::Result<i32> {
    let mut paths = Paths::new(
        cli.engines,
        cli.catalog,
        cli.disc_reader,
        cli.bathynomos_apps,
        cli.avatars,
        cli.themes,
        &cli.data_dir,
    );
    let installs = installation::is_offered(&cli.kernel_command_line)
        .context("cannot read the kernel command line")?;
    if installs {
        paths.first_boot = installation::first_boot_record(&cli.installation);
    }
    let first_start = is_first_start().unwrap_or_else(|error| {
        warn!("cannot tell a start from a restart: {error:#}");
        false
    });
    let (avatars, themes) = (paths.avatars.clone(), paths.themes.clone());
    let pictures = paths.achievements.clone();
    let album_files = Album::at(&paths.album);
    let copied_album = album_files.clone();
    let album_dir = paths.album.clone();
    let settings = Settings::load(&paths.settings);

    // The supervisor thread opens the library and connects to systemd while
    // Qt starts and shows the boot scene.
    let (commands, receiver) = async_channel::unbounded::<Command>();
    let (volume, volumes) = audio::channel();
    let (brightness, brightnesses) = async_channel::unbounded();
    let (power, power_commands) = async_channel::unbounded();
    let (language_choice, languages) = async_channel::unbounded();
    let (charge_limit, charge_limits) = async_channel::unbounded();
    let (clock, clock_commands) = async_channel::unbounded();
    let (bluetooth, bluetooth_commands) = async_channel::unbounded();
    let (network, network_commands) = async_channel::unbounded();
    let (importer, imports) = async_channel::unbounded();
    let (engine_work, engine_commands) = async_channel::unbounded();
    let (storage, storage_commands) = async_channel::unbounded();
    let (transfers, orders) = async_channel::unbounded();
    let (recipes, recipe_commands) = async_channel::unbounded();
    let (catalogues, catalogue_commands) = async_channel::unbounded();
    let (updates, update_commands) = async_channel::unbounded();
    let (shots, asked_shots) = async_channel::unbounded();
    let (album, album_commands) = async_channel::unbounded();
    let (album_copies, album_copy_commands) = async_channel::unbounded();
    let (installer, disks) = async_channel::unbounded();
    let (home_devices, home_commands) = async_channel::unbounded();
    let (unlocks, achievement_commands) = async_channel::unbounded();
    let (changes, changed) = async_channel::unbounded();
    let under_way = installer.clone();
    let finds = Finds::default();
    let supervised = settings.clone();
    let wanted = Wanted::by(&settings);
    let update_files = updates::Files {
        source: cli.updates,
        record: paths.update.clone(),
    };
    let covers = Covers::new(finds.clone());
    let opened_covers = covers.clone();
    let (bound, controller_ready) = mpsc::sync_channel::<CxxQtThread<ShellController>>(1);
    let supervisor = thread::Builder::new()
        .name("supervisor".into())
        .spawn(move || {
            let keepers = async_io::block_on(async move {
                let (opened, language, installation) =
                    future::join3(open(&paths, wanted), language::current(), async {
                        if installs {
                            Some(installation::found().await)
                        } else {
                            None
                        }
                    })
                    .await;
                let Ok(qt_thread) = controller_ready.recv() else {
                    return Vec::new();
                };
                let Opened {
                    engines,
                    games,
                    store,
                    catalogues,
                    library,
                    profiles,
                    player,
                    first_step,
                } = match opened {
                    Ok(opened) => opened,
                    Err(error) => {
                        error!("{error:#}");
                        if qt_thread.queue(ShellController::start_failed).is_err() {
                            warn!("the library failed to open after the shell closed");
                        }
                        return Vec::new();
                    }
                };
                info!(games = library.len(), "library opened");
                opened_covers.open(Arc::clone(&store));
                let report = move |input| {
                    if let Some(change) = Local::of(&input)
                        && changes.try_send(change).is_err()
                    {
                        warn!("nothing tells the other devices what changed");
                    }
                    if qt_thread
                        .queue(move |controller| controller.handle_now(input))
                        .is_err()
                    {
                        warn!("a report arrived after the shell closed");
                    }
                };
                if first_start {
                    report(Input::PoweredOn);
                }
                match language {
                    Ok(language) => report(Input::Language(language)),
                    Err(error) => error!(%error, "cannot read the system locale"),
                }
                if let Some(found) = installation {
                    if let Found::UnderWay(disk) = &found
                        && under_way.try_send(disk.clone()).is_err()
                    {
                        error!("nothing follows the installation");
                    }
                    report(Input::Installer(found));
                } else if let Some(step) = first_step {
                    report(Input::FirstBoot(step));
                }
                report(Input::LibraryOpened {
                    library: library.clone(),
                    profiles,
                    current: player,
                });
                let keepers = if installs {
                    Vec::new()
                } else {
                    let home_report = report.clone();
                    let engines = engines.clone();
                    let runs = move || machine::runs(&engines.get());
                    let home = keep_home(
                        Arc::clone(&store),
                        runs,
                        home_commands,
                        changed,
                        move |report| {
                            home_report(Input::HomeDevices(report));
                        },
                    )
                    .inspect_err(|error| error!("no other device is spoken to: {error:#}"));
                    let unlocks_report = report.clone();
                    let achievements = achievements::start(
                        Arc::clone(&store),
                        games.clone(),
                        paths.achievements.clone(),
                        achievement_commands,
                        move |report| unlocks_report(Input::Achievements(report)),
                    )
                    .inspect_err(|error| error!(%error, "nothing keeps the achievements"));
                    home.ok().into_iter().chain(achievements.ok()).collect()
                };
                let sound_report = report.clone();
                let audio = audio::follow(volumes, move |event| {
                    sound_report(match event {
                        audio::Event::Volume(volume) => Input::Volume(volume),
                        audio::Event::Output(output) => Input::SoundOutput(output),
                    });
                });
                if let Err(error) = audio {
                    error!(%error, "cannot follow the sound output");
                }
                let update_report = report.clone();
                if let Err(error) = updates::start(update_files, update_commands, move |update| {
                    update_report(Input::Update(update));
                }) {
                    error!(%error, "cannot update the system");
                }
                let stay_awake = || {
                    async_io::block_on(logind::inhibit(Inhibit::Sleep)).inspect_err(
                        |error| warn!(%error, "the console may sleep while games are copied"),
                    )
                };
                let importer = Importer::new(
                    Arc::clone(&store),
                    library.types().clone(),
                    finds.clone(),
                    games.engines_cache(),
                    report.clone(),
                    stay_awake,
                );
                let catalogue_finds = finds.clone();
                let recipe_finds = finds.clone();
                let carried = Transfers::new(
                    Arc::clone(&store),
                    EngineDownloads::new(
                        Arc::clone(&store),
                        engines.clone(),
                        report.clone(),
                        Moves::new(
                            Arc::clone(&store),
                            Recipes::new(Arc::clone(&store), finds, report.clone()),
                        ),
                    ),
                    report.clone(),
                    stay_awake,
                );
                let engine_report = report.clone();
                let engine_games = games.clone();
                let player_engines = player_engines::serve(
                    Arc::clone(&store),
                    engines.clone(),
                    engine_commands,
                    report.clone(),
                    move |report| engine_report(Input::PlayerEngine(report)),
                    stay_awake,
                    move |id| engine_games.engine_cache_dir(id),
                );
                let engine_dirs = store.engine_dirs();
                let recipe_store = Arc::clone(&store);
                let recipe_report = report.clone();
                let catalogue_report = report.clone();
                let fetchers = Fetchers(games.clone());
                let language_report = report.clone();
                let language_answer = report.clone();
                let language_games = games.clone();
                let clock_answer = report.clone();
                let zone_report = report.clone();
                let followed = if installs {
                    drives::Kind::Installable
                } else {
                    drives::Kind::Player
                };
                let install_report = report.clone();
                let (recovered, recovery) = async_channel::bounded::<()>(1);
                let bluetooth_report = report.clone();
                let network_report = report.clone();
                let network_time_report = report.clone();
                let storage_report = report.clone();
                let (holds, held) = async_channel::unbounded();
                let album_report = report.clone();
                let shot_report = report.clone();
                let copy_report = report.clone();
                let album_copier = AlbumCopier::new(
                    copied_album,
                    holds.clone(),
                    move |report| copy_report(Input::AlbumCopy(report)),
                    || {
                        async_io::block_on(logind::inhibit(Inhibit::Sleep)).inspect_err(
                            |error| warn!(%error, "the console may sleep during a copy"),
                        )
                    },
                );
                let storage = storage::Storage {
                    library: Arc::clone(&store),
                    holds,
                    open_drive: drives::open_root,
                };
                let follow_system = future::join5(
                    future::join3(
                        logind::serve(power_commands, report.clone()),
                        logind::watch_power(report.clone()),
                        logind::watch_lid(report.clone()),
                    ),
                    future::join4(
                        backlight::serve(brightnesses, report.clone()),
                        upower::watch(report.clone()),
                        upower::limit_charge(charge_limits, report.clone()),
                        machine::watch(engines.clone(), report.clone()),
                    ),
                    future::join(
                        language::serve(languages, language_games, move |language, taken| {
                            language_answer(Input::LanguageAnswered { language, taken });
                        }),
                        language::watch(move |language| language_report(Input::Language(language))),
                    ),
                    future::join3(
                        clock::serve(clock_commands, move |command, taken| {
                            clock_answer(Input::ClockAnswered { command, taken });
                        }),
                        clock::watch(move |zone| zone_report(Input::TimeZone(zone))),
                        clock::watch_network_time(move |set| {
                            network_time_report(Input::NetworkTime(set));
                        }),
                    ),
                    future::join4(
                        future::join5(
                            async {
                                // An installation of a shell before this one may still write.
                                let _ = recovery.recv().await;
                                future::join5(
                                    importer.serve(imports),
                                    player_engines,
                                    carried.serve(orders),
                                    recipes::serve(
                                        recipe_store,
                                        recipe_finds,
                                        recipe_commands,
                                        recipe_report,
                                    ),
                                    catalogues::serve(
                                        catalogues,
                                        fetchers,
                                        catalogue_finds,
                                        engine_dirs,
                                        catalogue_commands,
                                        catalogue_report,
                                    ),
                                )
                                .await;
                            },
                            storage::serve(storage, storage_commands, move |report| {
                                storage_report(Input::Storage(report))
                            }),
                            album::take(asked_shots, move |report| {
                                shot_report(Input::Album(report));
                            }),
                            album::serve(album_dir, album_commands, move |report| {
                                album_report(Input::Album(report));
                            }),
                            album_copier.serve(album_copy_commands),
                        ),
                        future::join(
                            installation::serve(cli.installation, disks, move |report| {
                                install_report(Input::Installation(report));
                            }),
                            drives::follow(followed, held, report.clone()),
                        ),
                        bluetooth::serve(bluetooth_commands, move |event| {
                            bluetooth_report(Input::Bluetooth(event));
                        }),
                        future::join(
                            network::serve(network_commands, move |event| {
                                network_report(Input::Network(event));
                            }),
                            wifi_files::watch(&cli.wifi, report.clone()),
                        ),
                    ),
                );
                let mut supervisor =
                    Supervisor::new(games, store, engines, paths, supervised, report);
                // The system is followed for as long as the supervisor serves.
                let served = Box::pin(async move {
                    supervisor.recover(&library, player).await;
                    drop(recovered);
                    supervisor.run(receiver).await;
                });
                if let Either::Right((_, served)) =
                    future::select(served, Box::pin(follow_system)).await
                {
                    served.await;
                }
                keepers
            });
            // The programs that face the network end with the shell.
            for keeper in keepers {
                if keeper.join().is_err() {
                    error!("the thread of a program that faces the network failed");
                }
            }
        })
        .context("cannot start the supervisor thread")?;

    bathynomos_shell::bridge::init();
    let mut app = QGuiApplication::new();
    let shell = Shell::new(settings);
    let services = Services {
        supervisor: commands,
        power,
        volume,
        sounds: bathynomos_sounds::play("bathynomos-shell")
            .context("cannot start the interface sounds")?,
        brightness,
        language: language_choice,
        charge_limit,
        clock,
        importer,
        engines: engine_work,
        recipes,
        storage,
        transfers,
        catalogues,
        home_devices,
        achievements: unlocks,
        updates,
        shots,
        album,
        album_copies,
        installer,
        bluetooth,
        network,
    };
    let installed = Installed {
        album: album_files,
        avatars,
        achievements: pictures,
        themes,
        controllers: cli.controllers,
        components: cli.components,
        licences: cli.licences,
    };
    let controller = ShellController::create(shell, services, installed);
    let mut host = Host::bind(controller, covers)?;
    let qt_thread = host
        .qt_thread()
        .ok_or_else(|| anyhow!("the shell controller is gone"))?;
    bound
        .send(qt_thread)
        .map_err(|_| anyhow!("the supervisor thread ended"))?;

    if let Some(interval_ms) = service::watchdog_interval_ms() {
        host.start_watchdog(interval_ms);
        info!(interval_ms, "watchdog enabled");
    }
    host.load()?;
    let code = match app.as_mut() {
        Some(app) => app.exec(),
        None => return Err(anyhow!("the Qt application could not be created")),
    };
    drop(host);
    if supervisor.join().is_err() {
        error!("the supervisor thread failed");
    }
    Ok(code)
}

/// Speaks to the other devices of the home, for as long as the shell runs.
fn keep_home(
    library: Arc<bathynomos_library::Library>,
    runs: impl Fn() -> Vec<SystemId> + Send + 'static,
    commands: async_channel::Receiver<home_devices::Command>,
    changes: async_channel::Receiver<Local>,
    report: impl Fn(home_devices::Report) + Send + 'static,
) -> anyhow::Result<JoinHandle<()>> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    let network = Network::of_the_console(Path::new(&runtime_dir));
    home_keeper::start(library, runs, network, commands, changes, report)
        .context("cannot start its thread")
}

/// What the supervisor works with, and what the interface starts with.
struct Opened {
    engines: InUse,
    games: Games,
    store: Arc<bathynomos_library::Library>,
    /// The console does without them if they cannot be read.
    catalogues: Option<Catalogues>,
    library: Library,
    profiles: Vec<Profile>,
    player: ProfileId,
    first_step: Option<Step>,
}

/// Loads the engines, with the player's in developer mode, opens the library
/// and connects to systemd: without them the shell has nothing to offer. Reads
/// the games, the profiles with the current one's history, and the first
/// boot's record.
async fn open(paths: &Paths, wanted: Wanted) -> anyhow::Result<Opened> {
    let engines = Engines::load(&paths.engines)
        .with_context(|| format!("cannot load the engines in {}", paths.engines.display()))?;
    let (data, catalog) = (paths.data.clone(), paths.catalog.clone());
    let disc_reader = paths.disc_reader.clone();
    let bathynomos_apps = paths.bathynomos_apps.clone();
    let store = blocking::unblock(move || {
        let store = bathynomos_library::Library::open(&data, &catalog, &disc_reader)?;
        Ok::<_, bathynomos_library::Error>(match open_bathynomos_apps(&bathynomos_apps, &data) {
            Some(apps) => store.with_bathynomos_apps(apps),
            None => store,
        })
    })
    .await
    .with_context(|| format!("cannot open the library in {}", paths.data.display()))?;
    let games = Games::connect(&paths.data)
        .await
        .context("cannot reach systemd")?;
    let store = store
        .with_fetcher(Fetchers(games.clone()))
        .with_unpacker(Unpackers(games.clone()));
    let store = match Preparers::new(games.clone(), &engines) {
        Some(preparers) => store.with_preparer(preparers),
        None => store,
    };
    let store = Arc::new(match Installers::new(games.clone(), &engines) {
        Some(installers) => store.with_installers(installers),
        None => store,
    });
    let reader = Arc::clone(&store);
    let shelf = paths.data.join("catalogues");
    let catalogues = blocking::unblock(move || Catalogues::open(&shelf))
        .await
        .inspect_err(|error| error!(%error, "cannot open the catalogues"))
        .ok();
    let ((profiles, player), titles, engines) = blocking::unblock(move || {
        let profiles = profiles::open(&reader)?;
        let engines = InUse::load(engines, wanted, &reader);
        Ok::<_, bathynomos_library::Error>((profiles, reader.games()?, engines))
    })
    .await
    .context("cannot read the library")?;
    Ok(Opened {
        library: Library::playable(titles, player.history, Systems::of(&engines.get())),
        profiles,
        player: player.profile,
        engines,
        games,
        store,
        catalogues,
        first_step: first_boot::first_step(&paths.first_boot),
    })
}

/// BathynomOS's own apps by the list of the image in `shipped`, or a newer one kept
/// with the player's `data`; none without one. The console does without them.
fn open_bathynomos_apps(shipped: &Path, data: &Path) -> Option<BathynomosApps> {
    let keyring = shipped.join("keyring.pgp");
    BathynomosApps::open(shipped, &keyring, &data.join("bathynomos-apps"))
        .inspect_err(|error| error!(%error, "cannot open the list of BathynomOS's apps"))
        .ok()?
}
