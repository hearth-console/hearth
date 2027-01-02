//! Drives the console through a USB gamepad, for level 3 scenarios.
//!
//! The gamepad is a USB gadget on a virtual host controller of the guest with the
//! descriptors of a wired Xbox 360 controller, so the kernel's xpad driver
//! binds it and InputPlumber takes it exactly as they take that controller
//! plugged into a USB port (see `gadget.rs`). It either replays a recording,
//! or plays a scenario that waits for what the shell and the game host log
//! before each next step (see `drive.rs`).

mod controller;
mod damage;
mod drive;
mod endurance;
mod gadget;
mod home_list;
mod home_service;
mod journal;
mod listeners;
mod recording;
mod rest;
mod stranger;
mod usage;
mod xpad;

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};

use crate::controller::{Controller, Press};
use crate::drive::{CANYON, COAST, Driver, INPUT_PLUMBER, SceneEnd, THIRD_CONSOLE, systemctl};
use crate::gadget::DRIVER_TIMEOUT;
use crate::home_service::Pairing;
use crate::recording::Recording;

/// Made by systemd in the boot that carried out a factory reset.
const RESET_COMPLETE: &str = "/run/systemd/factory-reset-complete";

/// Times the gamepad is unplugged: InputPlumber hears of it from the device and from udev, in
/// either order.
const UNPLUGS: u32 = 10;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    machine: Machine,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Drive(Mode),
    /// Unplugs the gamepad of the process that drives the console, which can then be ended.
    Unplug,
}

/// The virtual machine that the console runs on.
#[derive(clap::Args, Clone, Copy)]
struct Machine {
    /// It has a controller of its own.
    #[arg(long)]
    handheld: bool,
    /// Its processor is emulated: the console gets ten times longer to answer.
    #[arg(long)]
    emulated: bool,
}

impl Machine {
    /// How long to wait here for what may take `time` on a real processor.
    fn wait_time(self, time: Duration) -> Duration {
        if self.emulated { time * 10 } else { time }
    }
}

#[derive(Subcommand)]
enum Mode {
    /// Plugs the gamepad in without InputPlumber, checks that the player's session cannot read
    /// it, then starts InputPlumber and replays a recording once.
    Replay {
        /// See `recording.rs` for the format.
        recording: PathBuf,
    },
    /// Starts the first game, plays it with a recording replayed in a loop, then leaves the
    /// gamepad alone and checks that the shell and InputPlumber are at rest.
    Play {
        recording: PathBuf,
        /// How long to play.
        #[arg(long, value_parser = parse_seconds)]
        seconds: Duration,
    },
    /// Starts the first game, which has two screens, has the console use both the television
    /// and its own panel, and plays. Then the television is unplugged and plugged in again, with
    /// the recording replayed once each time, and at last its screens trade places, and back. A
    /// picture is taken after each part.
    TwoScreens {
        recording: PathBuf,
        /// How long to play before the television is unplugged.
        #[arg(long, value_parser = parse_seconds)]
        seconds: Duration,
    },
    /// Starts the first game, goes from it to home and back, with
    /// pictures of the first trip, then plays on.
    RoundTrips {
        recording: PathBuf,
        #[arg(long)]
        count: u32,
    },
    /// Starts the first game, kills the shell during play, plays on, and goes
    /// to home and back through the new shell.
    KillShell { recording: PathBuf },
    /// Chooses the language, the time zone and the time format of a new console, imports the
    /// games of the USB drive, of which it refuses the damaged one, starts the first of them,
    /// plays it, closes it and restarts the console; then checks these choices, starts the game
    /// again from home and plays it.
    Import { recording: PathBuf },
    /// Has the empty console prepare a second drive for games, imports the games of the USB
    /// drive to it, plays the first one until the harness unplugs the second drive, and
    /// restarts the console; then chooses the game without its drive, and with it, and plays
    /// it.
    GamesDrive { recording: PathBuf },
    /// Installs the Windows game of the USB drive on the empty console, starts it, plays it,
    /// goes to home and back, with pictures, plays on, closes it and restarts the console; then
    /// starts it again from home and plays it.
    WindowsGame { recording: PathBuf },
    /// Imports the games of the USB drive into the empty console, which refuses to start the second,
    /// plays the first for as long as its picture takes to become larger, starts it again at that
    /// size, and restarts the console. Then starts it once more, still at that size, has it draw
    /// far more than the machine can, until its picture is smaller, and again, until the console
    /// says that it does not keep up.
    MachineFit,
    /// Imports the game of two discs of the USB drive into the empty console, starts it and
    /// changes to its second disc.
    TwoDiscs,
    /// Imports the games of the USB drive into the empty console, then starts each, closes it,
    /// and starts it again, with a picture of each start.
    SeveralConsoles {
        /// The names of the pictures of the games' first starts, in the order of home.
        #[arg(required = true)]
        names: Vec<String>,
    },
    /// Applies the update of the USB drive from Settings, then restarts the console.
    Update {
        /// Downloads the update instead, without a USB drive.
        #[arg(long)]
        online: bool,
        /// Asks for a picture of the update that is ready.
        #[arg(long)]
        pictured: bool,
    },
    /// As `update`, from the USB drive, on a console that has a game: a new one plays and closes it
    /// before.
    UpdateWithSave { recording: PathBuf },
    /// Installs the system from the installation medium, then restarts the console.
    Install,
    /// Goes through the first boot, has the console erase everything from Settings while it
    /// writes an update, then goes through the first boot of the console made new again.
    FactoryReset,
    /// Goes through the first boot and has the console erase everything from Settings, then goes
    /// through the first boot of the console made new again and restarts it.
    ResetAgain,
    /// Erases everything from the failure screen, then goes through the first boot of the
    /// console made new again.
    Recover,
    /// Names the player of the console with the gamepad and a second one by touch, chooses a
    /// theme as each and restarts the console. The first then plays the first game, then the
    /// second, then the first again.
    Profiles { recording: PathBuf },
    /// Turns achievements on, signs in to their service, unlocks one in the first game and closes
    /// it, looks at what the console tells of it, then plays the game again.
    Achievements { recording: PathBuf },
    /// Installs the program of the recipe on the USB drive on the empty console, then goes on as
    /// `profiles` does, without a theme nor a restart, and types into the program.
    NativeGame { recording: PathBuf },
    /// Installs the app of the recipe on the USB drive on the empty console, then opens and quits
    /// it by touch, with the gamepad unplugged.
    TouchApp,
    /// Imports the games of the USB drive into the empty console and installs its app, then plays
    /// each, sleeps, installs the app again and leaves the console alone, over and over, and
    /// measures what the console uses after each round. A console that has them goes on from there.
    Endurance {
        recording: PathBuf,
        /// How long to go on; the last round is played to its end.
        #[arg(long, value_parser = parse_seconds)]
        seconds: Duration,
    },
    /// Installs the program that BathynomOS offers as an app on the empty console, by the list of a
    /// server, then starts and plays it.
    BathynomosApp { recording: PathBuf },
    /// Adds the catalogue whose address is on the USB drive, installs its one app on the empty
    /// console, then starts and plays it.
    Catalogue { recording: PathBuf },
    /// Turns on developer mode on the empty console, adds the engine of the USB drive, imports the
    /// file that it needs and its game, starts that game, plays it, goes to home and back, plays
    /// on, closes it and restarts the console; then starts it again from home and plays it.
    PlayerEngine { recording: PathBuf },
    /// Checks that nothing listens on the console, then makes one home of three of them, by the
    /// digits that both show: the first adds the second, then the third, and their players are
    /// one. The first sends its game to the others, and that player then plays it on each in turn,
    /// going on from the save of the one before.
    MyDevices {
        recording: PathBuf,
        /// The number of this console.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=3))]
        console: u32,
    },
    /// After `my-devices`, on the same three consoles: goes on from the saves of each other while
    /// they are not all connected, chooses between two saves that both moved forward, brings back
    /// a game of a console that was away, whose copy is damaged at first, and takes the third
    /// console out of the home. The favourite of the first is that of all, and a device that is
    /// of no home is refused.
    DevicesApart {
        recording: PathBuf,
        /// The number of this console.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=3))]
        console: u32,
    },
    /// Pairs the home service of this machine with the first console, then waits until both
    /// consoles are connected to it, until it has the save of the first, and until both are off.
    HomeServer {
        /// The step that says that they are.
        #[arg(long)]
        until: String,
    },
    /// Joins the home of the service: the first console by the digits that the service shows, and
    /// the other by those of the first.
    HomePairing {
        /// The number of this console on the network, where the service has the first.
        #[arg(long, value_parser = clap::value_parser!(u32).range(2..=3))]
        machine: u32,
    },
    /// Plays the first game once, and closes it.
    HomeTurn {
        recording: PathBuf,
        /// First waits for the save of another console.
        #[arg(long)]
        goes_on: bool,
    },
    /// Starts the first game, kills InputPlumber during play, plays on once it is
    /// back, unplugs the gamepad and plugs it in several times, and goes to home and back.
    KillInputPlumber { recording: PathBuf },
    /// Starts the first game, plays it, then drains the simulated battery until the console warns
    /// and, without an answer, goes to sleep.
    DrainBattery { recording: PathBuf },
}

fn main() -> Result<()> {
    let Args { machine, command } = Args::parse();
    let mode = match command {
        Command::Drive(mode) => mode,
        Command::Unplug => return gadget::unplug(),
    };
    let _controller = drive(machine, mode)?;
    println!("done");
    // A player's gamepad stays plugged in: a game whose own goes is paused.
    loop {
        thread::park();
    }
}

/// Does what `mode` asks for, and returns the gamepad, still plugged in.
fn drive(machine: Machine, mode: Mode) -> Result<Controller> {
    let driver = match mode {
        Mode::Replay { recording } => {
            let recording = read(&recording)?;
            systemctl(&[], &["stop", INPUT_PLUMBER])?;
            let mut controller = Controller::connect()?;
            controller.check_out_of_reach(machine.wait_time(DRIVER_TIMEOUT))?;
            systemctl(&[], &["start", INPUT_PLUMBER])?;
            controller.replay(&recording)?;
            return Ok(controller);
        }
        Mode::Play { recording, seconds } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.launch_first_game()?;
            driver.play(&recording, seconds)?;
            driver.check_rest()?;
            driver
        }
        Mode::TwoScreens { recording, seconds } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.launch_first_game()?;
            driver.use_both_displays()?;
            driver.play(&recording, seconds)?;
            driver.capture_play("both-outputs")?;
            driver.unplug_television()?;
            driver.replay(&recording)?;
            driver.capture_play("panel-alone")?;
            driver.plug_television_in()?;
            driver.replay(&recording)?;
            driver.capture_play("both-outputs-again")?;
            driver.swap_screens()?;
            driver.capture_play("swapped")?;
            driver.swap_screens()?;
            driver
        }
        Mode::RoundTrips { recording, count } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.launch_first_game()?;
            driver.round_trip_with_pictures()?;
            for _ in 1..count {
                driver.round_trip()?;
            }
            println!("{count} round trips");
            driver.replay(&recording)?;
            driver
        }
        Mode::KillShell { recording } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.launch_first_game()?;
            driver.replay(&recording)?;
            driver.kill_shell()?;
            driver.replay(&recording)?;
            driver.round_trip()?;
            driver
        }
        Mode::Install => {
            let mut driver = Driver::start_installer(machine)?;
            driver.install()?;
            driver.restart()?;
            driver
        }
        Mode::FactoryReset => {
            let mut driver = Driver::start_with_update(machine)?;
            if !Path::new(RESET_COMPLETE).exists() {
                driver.open_reset_dialog()?;
                driver.write_update()?;
                driver.erase()?;
            }
            driver
        }
        Mode::ResetAgain => {
            let set_up = Driver::is_set_up();
            let mut driver = Driver::start(machine)?;
            if Path::new(RESET_COMPLETE).exists() {
                driver.restart()?;
            } else if !set_up {
                driver.open_reset_dialog()?;
                driver.erase()?;
            }
            driver
        }
        Mode::Recover => {
            if Path::new(RESET_COMPLETE).exists() {
                Driver::start(machine)?
            } else {
                let mut driver = Driver::start_on_failure(machine)?;
                driver.erase_after_failure()?;
                driver
            }
        }
        Mode::Import { recording } => {
            let recording = read(&recording)?;
            if Driver::is_set_up() {
                let mut driver = Driver::start(machine)?;
                Driver::check_choices()?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver
            } else {
                let mut driver = Driver::start_with_drive_and_choices(machine)?;
                driver.import_beside_a_damaged_game()?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver.close_game()?;
                driver.remove_and_import_again()?;
                driver.restart()?;
                driver
            }
        }
        Mode::GamesDrive { recording } => {
            let recording = read(&recording)?;
            if Driver::is_set_up() {
                let mut driver = Driver::start(machine)?;
                driver.choose_game_without_its_drive()?;
                driver.plug_games_drive_in()?;
                driver.move_first_game_to_the_console()?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver
            } else {
                let mut driver = Driver::start_with_drive(machine)?;
                driver.prepare_games_drive()?;
                Driver::check_mounts()?;
                driver.import_games_from_add()?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver.unplug_games_drive()?;
                driver.restart()?;
                driver
            }
        }
        Mode::WindowsGame { recording } => {
            let recording = read(&recording)?;
            if Driver::is_set_up() {
                let mut driver = Driver::start(machine)?;
                driver.launch_windows_game_again()?;
                driver.replay(&recording)?;
                driver
            } else {
                let mut driver = Driver::start_with_drive(machine)?;
                driver.import_beside_a_game_that_asks()?;
                driver.answer_the_game_that_asks()?;
                driver.launch_first_windows_game()?;
                driver.replay(&recording)?;
                driver.round_trip_with_pictures()?;
                driver.replay(&recording)?;
                driver.close_game()?;
                driver.restart()?;
                driver
            }
        }
        Mode::MachineFit => {
            if Driver::is_set_up() {
                let mut driver = Driver::start(machine)?;
                driver.launch_at_second_size()?;
                driver.play_too_heavy_a_scene(SceneEnd::Smaller)?;
                driver.close_game()?;
                driver.launch_at_first_size()?;
                driver.play_too_heavy_a_scene(SceneEnd::Late)?;
                driver.close_game()?;
                driver.launch_at_first_size()?;
                driver.play_too_heavy_a_scene(SceneEnd::SaidSlow)?;
                driver.close_game()?;
                driver.capture_game_page("too-slow")?;
                driver.launch_at_first_size()?;
                driver
            } else {
                let mut driver = Driver::start_with_drive(machine)?;
                driver.import_with_a_refused_game()?;
                driver.refuse_second_game()?;
                driver.launch_at_first_size()?;
                driver.play_a_light_scene();
                driver.close_game()?;
                driver.launch_at_second_size()?;
                driver.close_game()?;
                driver.restart()?;
                driver
            }
        }
        Mode::TwoDiscs => {
            let mut driver = Driver::start_with_drive(machine)?;
            driver.import_games()?;
            driver.launch_first_game()?;
            driver.capture_disc("first-disc")?;
            driver.change_to_second_disc()?;
            driver.capture_disc("second-disc")?;
            driver
        }
        Mode::SeveralConsoles { names } => {
            let mut driver = Driver::start_with_drive(machine)?;
            driver.import_games()?;
            for (played, name) in names.iter().enumerate() {
                if played > 0 {
                    driver.close_game()?;
                }
                driver.launch_game_after(played)?;
                driver.capture_start(name)?;
                driver.close_game()?;
                driver.launch_game_after(0)?;
                driver.capture_start(&format!("{name}-again"))?;
            }
            driver
        }
        Mode::Update { online, pictured } => {
            let mut driver = if online {
                let mut driver = Driver::start(machine)?;
                driver.apply_update_online()?;
                driver
            } else {
                let mut driver = Driver::start_with_update(machine)?;
                driver.apply_update()?;
                driver
            };
            driver.restart_updated(pictured)?;
            driver
        }
        Mode::UpdateWithSave { recording } => {
            let recording = read(&recording)?;
            let is_new = !Driver::is_set_up();
            let mut driver = Driver::start_with_update(machine)?;
            if is_new {
                play_once(&mut driver, &recording)?;
            }
            driver.apply_update()?;
            driver.restart_updated(false)?;
            driver
        }
        Mode::Profiles { recording } => {
            let recording = read(&recording)?;
            if Driver::is_set_up() {
                let mut driver = Driver::start(machine)?;
                driver.go_on_as_last_player("who-plays-at-start")?;
                driver.capture("first-theme-kept")?;
                play_in_turn(&mut driver, &recording, Some("second-theme-kept"))?;
                driver
            } else {
                let mut driver = Driver::start(machine)?;
                add_the_players(&mut driver)?;
                driver.choose_theme(CANYON, "first-theme")?;
                driver.choose_player(Press::Right)?;
                driver.choose_theme(COAST, "second-theme")?;
                driver.choose_player(Press::Left)?;
                driver.restart()?;
                driver
            }
        }
        Mode::NativeGame { recording } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start_with_drive(machine)?;
            listeners::ensure_none()?;
            listeners::listen_for_the_console_alone()?;
            driver.install_program()?;
            add_the_players(&mut driver)?;
            play_in_turn(&mut driver, &recording, None)?;
            driver.type_into_the_program()?;
            driver
        }
        Mode::TouchApp => {
            let mut driver = Driver::start_with_drive(machine)?;
            driver.install_program()?;
            driver.use_app_by_touch()?;
            driver
        }
        Mode::Endurance { recording, seconds } => {
            let recording = read(&recording)?;
            let is_set_up = Driver::is_set_up();
            let mut driver = Driver::start_with_drive(machine)?;
            if !is_set_up {
                driver.import_games()?;
                driver.install_app()?;
            }
            endurance::play(&mut driver, &recording, seconds)?;
            driver
        }
        Mode::BathynomosApp { recording } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.install_bathynomos_app()?;
            driver.launch_first_game()?;
            driver.replay(&recording)?;
            driver
        }
        Mode::Catalogue { recording } => {
            let recording = read(&recording)?;
            if Driver::is_set_up() {
                let mut driver = Driver::start_with_installation(machine)?;
                driver.add_engine_of_the_catalogue()?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver
            } else {
                let mut driver = Driver::start_with_drive(machine)?;
                driver.install_from_a_catalogue()?;
                driver.restart()?;
                driver
            }
        }
        Mode::Achievements { recording } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.sign_in_to_achievements()?;
            driver.launch_first_game()?;
            driver.unlock_an_achievement()?;
            driver.replay(&recording)?;
            driver.close_game_with_an_unlock()?;
            driver.look_at_the_achievements()?;
            driver.launch_first_game()?;
            driver.replay(&recording)?;
            driver
        }
        Mode::PlayerEngine { recording } => {
            let recording = read(&recording)?;
            if Driver::is_set_up() {
                let mut driver = Driver::start(machine)?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver
            } else {
                let mut driver = Driver::start_with_drive(machine)?;
                driver.add_engine()?;
                driver.import_engine_file()?;
                driver.import_game_of_engine()?;
                driver.launch_first_game()?;
                driver.replay(&recording)?;
                driver.round_trip()?;
                driver.replay(&recording)?;
                driver.close_game()?;
                driver.restart()?;
                driver
            }
        }
        Mode::MyDevices { recording, console } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            listeners::ensure_none()?;
            make_one_home(&mut driver, console)?;
            share_the_game(&mut driver, console)?;
            play_on_each_console(&mut driver, &recording, console)?;
            driver
        }
        Mode::DevicesApart { recording, console } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            match console {
                1 => first_apart(&mut driver, &recording)?,
                2 => second_apart(&mut driver, &recording)?,
                _ => third_apart(&mut driver, &recording)?,
            }
            driver
        }
        Mode::HomeServer { until } => {
            let mut driver = Driver::start(machine)?;
            serve_the_home(&mut driver, &until)?;
            driver
        }
        Mode::HomePairing { machine: number } => {
            let mut driver = Driver::start(machine)?;
            let is_first = number == 2;
            join_the_home_of_the_service(&mut driver, is_first)?;
            driver
        }
        Mode::HomeTurn { recording, goes_on } => {
            let recording = read(&recording)?;
            let mut driver = if goes_on {
                Driver::start_with_save(machine)?
            } else {
                Driver::start(machine)?
            };
            driver.launch_first_game()?;
            driver.replay(&recording)?;
            driver.close_game()?;
            if !goes_on {
                driver.wait_for_step("save-kept")?;
            }
            driver
        }
        Mode::KillInputPlumber { recording } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.launch_first_game()?;
            driver.replay(&recording)?;
            driver.kill_input_plumber()?;
            driver.replay(&recording)?;
            for _ in 0..UNPLUGS {
                driver.unplug_during_play()?;
            }
            driver.round_trip()?;
            driver
        }
        Mode::DrainBattery { recording } => {
            let recording = read(&recording)?;
            let mut driver = Driver::start(machine)?;
            driver.launch_first_game()?;
            driver.replay(&recording)?;
            driver.drain_battery()?;
            driver
        }
    };
    Ok(driver.into_controller())
}

/// Names the player of the console and adds a second one. The first stays the current one.
fn add_the_players(driver: &mut Driver) -> Result<()> {
    driver.name_the_first_player()?;
    driver.add_a_player_by_touch()
}

/// The first player plays the first game, then the second, then the first again. `second_home`
/// names the picture taken of the home of the second, if any.
fn play_in_turn(
    driver: &mut Driver,
    recording: &Recording,
    second_home: Option<&str>,
) -> Result<()> {
    driver.launch_first_game()?;
    driver.replay(recording)?;
    driver.change_player(Press::Right)?;
    if let Some(name) = second_home {
        driver.capture(name)?;
    }
    driver.launch_first_game()?;
    driver.replay(recording)?;
    driver.change_player(Press::Left)?;
    driver.launch_first_game()?;
    driver.replay(recording)
}

/// The first console adds the others, one after the other.
fn make_one_home(driver: &mut Driver, console: u32) -> Result<()> {
    if console == 1 {
        driver.open_my_devices()?;
        for (known, other) in [2, 3].into_iter().enumerate() {
            driver.look_for_a_device(known)?;
            Driver::reach(&format!("looking-for-{other}"))?;
            driver.add_the_device_met((known == 0).then_some("digits"))?;
            if known == 0 {
                driver.say_who_plays("who-is-it")?;
                Driver::reach("player-known")?;
            }
            driver.wait_for_step(&format!("joined-{other}"))?;
        }
    } else {
        driver.wait_for_step(&format!("looking-for-{console}"))?;
        driver.open_my_devices()?;
        driver.look_for_a_device(0)?;
        driver.meet_the_device_found()?;
        driver.add_the_device_met(Some("digits"))?;
        driver.wait_for_step("player-known")?;
        driver.wait_for_its_players()?;
        driver.say_who_plays("who-is-it")?;
        Driver::reach(&format!("joined-{console}"))?;
        driver.wait_for_step("joined-3")?;
    }
    driver.capture("my-devices")?;
    driver.leave_my_devices()
}

/// The part of the machine of the home service, whose steps the consoles wait for. The last step
/// is `over`, before which the others have to come.
fn serve_the_home(driver: &mut Driver, over: &str) -> Result<()> {
    let mut wait_until = |what: &str, is_so: &mut dyn FnMut() -> Result<bool>| {
        driver.wait_at_home_until(what, || {
            ensure!(!Driver::is_reached(over), "the consoles are off before");
            is_so()
        })
    };
    wait_until("the service answers", &mut home_service::answers)?;
    let mut pairing = Pairing::start()?;
    wait_until("a console can choose it", &mut || {
        pairing.said("Add a console")
    })?;
    Driver::reach("service-waits")?;
    wait_until("there are digits", &mut || {
        pairing.said("has to show the same digits")
    })?;
    pairing.agree()?;
    wait_until("it is paired", &mut || pairing.said("Paired with"))?;
    pairing.end()?;
    wait_until("both consoles are connected", &mut || {
        Ok(home_service::consoles()? == 2)
    })?;
    Driver::reach("consoles-connected")?;
    wait_until("it has a save", &mut home_service::has_a_save)?;
    Driver::reach("save-kept")?;
    driver.wait_at_home_until("the consoles are off", || Ok(Driver::is_reached(over)))
}

/// The first console adds the second, once the service is of its home.
fn join_the_home_of_the_service(driver: &mut Driver, is_first: bool) -> Result<()> {
    if is_first {
        driver.wait_for_step("service-waits")?;
        driver.open_my_devices()?;
        driver.look_for_a_device(0)?;
        driver.meet_the_device_found()?;
        driver.add_the_device_met(Some("digits"))?;
        driver.say_who_plays("who-is-it")?;
        Driver::reach("player-known")?;
        driver.look_for_a_device(1)?;
        Driver::reach("looking-for-another")?;
        driver.add_the_device_met(None)?;
    } else {
        driver.wait_for_step("looking-for-another")?;
        driver.open_my_devices()?;
        driver.look_for_a_device(0)?;
        driver.meet_the_device_found()?;
        driver.add_the_device_met(Some("digits"))?;
        driver.wait_for_step("player-known")?;
        driver.wait_for_its_players()?;
        driver.say_who_plays("who-is-it")?;
    }
    driver.wait_for_step("consoles-connected")?;
    driver.capture("my-devices")?;
    driver.leave_my_devices()
}

/// The first console, which alone has the game, sends it to each other.
fn share_the_game(driver: &mut Driver, console: u32) -> Result<()> {
    if console == 1 {
        for other in [2, 3] {
            driver.wait_for_step(&format!("home-of-{other}"))?;
        }
        for (place, picture) in ["first-receiver", "second-receiver"]
            .into_iter()
            .enumerate()
        {
            driver.send_first_game(place, picture)?;
        }
    } else {
        Driver::reach(&format!("home-of-{console}"))?;
        driver.take_the_game_sent()?;
        Driver::reach(&format!("game-on-{console}"))?;
    }
    for other in [2, 3] {
        driver.wait_for_step(&format!("game-on-{other}"))?;
    }
    Ok(())
}

/// The consoles play in the order of their numbers. Each has the save of every other in the
/// end, as soon as the game is paused there.
fn play_on_each_console(driver: &mut Driver, recording: &Recording, console: u32) -> Result<()> {
    for playing in 1..=3 {
        if playing == console {
            driver.launch_first_game()?;
            driver.replay(recording)?;
            driver.pause_game()?;
        } else {
            driver.wait_for_a_save()?;
        }
        Driver::reach(&format!("turn-{playing}-seen-by-{console}"))?;
        for other in 1..=3 {
            driver.wait_for_step(&format!("turn-{playing}-seen-by-{other}"))?;
        }
        if playing == console {
            driver.resume_game()?;
            driver.close_game()?;
            Driver::reach(&format!("turn-{playing}-over"))?;
        } else {
            driver.wait_for_step(&format!("turn-{playing}-over"))?;
        }
    }
    Ok(())
}

/// The first of the consoles that are not always connected. The starts of the game are counted
/// from the first one of `play_on_each_console`.
fn first_apart(driver: &mut Driver, recording: &Recording) -> Result<()> {
    driver.wait_for_save_of(3)?;
    driver.wait_at_home_until("the third console has its name", || {
        home_list::knows(THIRD_CONSOLE.0)
    })?;
    driver.plug_network(false)?;
    Driver::reach("first-is-apart")?;
    // The others hear of it with the saves that follow.
    driver.mark_first_game()?;

    // The save of the third, which the second carries.
    driver.wait_for_step("third-is-apart")?;
    driver.plug_network(true)?;
    driver.wait_for_save_of(4)?;
    play_once(driver, recording)?;
    Driver::reach("first-went-on")?;

    // The choice of the third is the newest for all.
    driver.wait_for_save_of(6)?;
    Driver::reach("choice-on-first")?;

    driver.wait_for_step("game-removed")?;
    driver.plug_network(false)?;
    Driver::reach("first-is-away")?;
    driver.wait_for_step("game-asked-for")?;
    let damage = Driver::damage_the_game()?;
    driver.plug_network(true)?;
    driver.wait_for_step("damage-refused")?;
    damage.repair()?;
    Driver::reach("game-repaired")?;
    driver.wait_for_save_of(7)?;

    driver.wait_for_step("third-is-away")?;
    driver.open_my_devices()?;
    driver.remove_the_first_device()?;
    driver.capture("console-removed")?;
    driver.leave_my_devices()?;
    driver.wait_for_step("removal-on-second")?;
    driver.plug_network(false)?;
    Driver::reach("first-is-off")?;
    // The machine of this console leads the others to each other.
    driver.wait_for_step("third-is-out")
}

/// The second one, which is always connected to one of the others, but for a while alone.
fn second_apart(driver: &mut Driver, recording: &Recording) -> Result<()> {
    driver.wait_for_save_of(4)?;
    Driver::reach("save-on-second")?;
    driver.wait_for_step("first-went-on")?;
    driver.wait_for_save_of(5)?;
    Driver::reach("first-save-on-second")?;
    driver.wait_for_save_of(6)?;

    for other in ["first", "third"] {
        driver.wait_for_step(&format!("choice-on-{other}"))?;
    }
    driver.remove_first_game()?;
    Driver::reach("game-removed")?;
    driver.wait_until_alone(2)?;
    driver.ask_for_a_game_elsewhere()?;
    Driver::reach("game-asked-for")?;
    driver.wait_for_a_damaged_game()?;
    Driver::reach("damage-refused")?;
    driver.wait_for_step("game-repaired")?;
    driver.ask_again_for_the_game()?;
    driver.wait_for_the_game_asked_for()?;
    Driver::reach("game-back")?;
    driver.plug_network(false)?;
    play_once(driver, recording)?;
    driver.plug_network(true)?;

    driver.wait_at_home_until("the removal is known here", home_list::has_a_removal)?;
    Driver::reach("removal-on-second")?;
    Driver::reach_with_address("second-is-at")?;
    driver.wait_for_step("third-is-out")
}

/// The third one, which goes on by itself, then is taken out.
fn third_apart(driver: &mut Driver, recording: &Recording) -> Result<()> {
    driver.open_my_devices()?;
    driver.name_this_console(&THIRD_CONSOLE.1)?;
    driver.leave_my_devices()?;
    driver.wait_for_step("first-is-apart")?;
    play_once(driver, recording)?;
    driver.wait_for_step("save-on-second")?;
    driver.plug_network(false)?;
    Driver::reach("third-is-apart")?;

    // Both go on from the same save. This one is started, and hardly played.
    driver.launch_first_game()?;
    driver.close_game()?;
    driver.wait_for_step("first-save-on-second")?;
    driver.plug_network(true)?;
    driver.wait_for_a_save()?;
    driver.launch_with_the_save_of_another()?;
    driver.replay(recording)?;
    driver.close_game()?;
    driver.look_at_the_earlier_saves()?;
    Driver::reach("choice-on-third")?;

    driver.wait_for_step("game-removed")?;
    driver.plug_network(false)?;
    driver.wait_for_step("first-is-away")?;
    // The game comes from the first alone, and the save of the second from either.
    driver.wait_for_step("game-asked-for")?;
    driver.wait_for_step("game-back")?;
    driver.plug_network(true)?;
    driver.wait_for_save_of(7)?;
    driver.plug_network(false)?;
    Driver::reach("third-is-away")?;

    // The second alone is there, and knows that the first took this console out.
    driver.wait_for_step("first-is-off")?;
    ensure!(
        home_list::has_others()?,
        "the console is out of its home before another one told it"
    );
    driver.plug_network(true)?;
    driver.wait_at_home_until("it is out of its home", || Ok(!home_list::has_others()?))?;
    driver.wait_at_home_until("nothing listens on it", || {
        Ok(listeners::ensure_none().is_ok())
    })?;
    driver.capture("taken-out")?;
    let second = driver.address_at("second-is-at")?;
    stranger::ensure_refused(second)?;
    Driver::reach("third-is-out")
}

fn play_once(driver: &mut Driver, recording: &Recording) -> Result<()> {
    driver.launch_first_game()?;
    driver.replay(recording)?;
    driver.close_game()
}

fn read(path: &Path) -> Result<Recording> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Recording::parse(&text).with_context(|| format!("parsing {}", path.display()))
}

fn parse_seconds(text: &str) -> Result<Duration, std::num::ParseIntError> {
    text.parse().map(Duration::from_secs)
}
