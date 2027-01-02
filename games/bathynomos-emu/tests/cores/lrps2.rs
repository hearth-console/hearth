//! The tests of the core of the PlayStation 2, with the game and the system software that
//! `bathynomos-test-playstation2` makes.

use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context as _, bail, ensure};
use bathynomos_games::{GameButton, SystemId};
use bathynomos_test_playstation2::{
    AGAIN, COLOUR_LINES, COLOURS, DISC_AT, FIRST, Game, NO_DISC, PLAYERS, Region, Rgb, SAVE_AT,
    SIGNATURE, TOP, system_software,
};
use rustix::process::Signal;

use crate::controls::{self, Control};
use crate::games::BLACK;
use crate::machine::Machine;
use crate::support::harness::{
    self, Frame, Game as Running, GameHost as _, Launch, Session, wait_until,
};
use crate::support::kept::{Run, read_kept_save};
use crate::two_discs::TwoDiscs;
use crate::video::layout;
use crate::{Played, SERIAL, core_library, game_loaded_field, manifest_arguments, run_alone};

pub const CORE: &str = "lrps2";
const SYSTEM: SystemId = SystemId::Ps2;
const FILE_NAME: &str = "game.iso";

/// The memory card in the directory that the host gives the core.
const CARD: &str = "game.ps2";

/// The power of a GPU, as the shell gives it to the game host, that draws twice the console's
/// picture.
const GPU_POWER: &str = "1638";

/// The picture of a console sold in America.
const PICTURE: (u32, u32) = Region::America.picture();

/// What a controller tells the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Told {
    /// The buttons as the console has them, but for one that is pressed being 1.
    buttons: u16,
    /// The right stick, then the left one, from left to right and from top to bottom.
    sticks: [u8; 4],
    /// How far each of the buttons that tell it is pressed.
    pressures: [u8; 12],
}

const CENTRE: u8 = 0x80;
const AT_REST: Told = Told {
    buttons: 0,
    sticks: [CENTRE; 4],
    pressures: [0; 12],
};

/// A button that is only pressed or not.
const fn pressed(button: u16) -> Told {
    Told {
        buttons: button,
        ..AT_REST
    }
}

/// A button that tells how far it is pressed, at this place among them.
const fn pushed(button: u16, place: usize) -> Told {
    let mut told = pressed(button);
    told.pressures[place] = 0xFF;
    told
}

/// An axis of the sticks, at one of its ends.
const fn stick(axis: usize, end: u8) -> Told {
    let mut told = AT_REST;
    told.sticks[axis] = end;
    told
}

const SELECT: u16 = 1 << 0;
const L3: u16 = 1 << 1;
const R3: u16 = 1 << 2;
const START: u16 = 1 << 3;
const L2: u16 = 1 << 8;
const R2: u16 = 1 << 9;
const L1: u16 = 1 << 10;
const R1: u16 = 1 << 11;
const TRIANGLE: u16 = 1 << 12;
const CIRCLE: u16 = 1 << 13;
const CROSS: u16 = 1 << 14;
const SQUARE: u16 = 1 << 15;

/// Every control of the player's controller, and what the console's own tells.
const CONTROLS: [(Control, Told); 24] = [
    (controls::SOUTH, pushed(CROSS, 6)),
    (controls::EAST, pushed(CIRCLE, 5)),
    (controls::WEST, pushed(SQUARE, 7)),
    (controls::NORTH, pushed(TRIANGLE, 4)),
    (controls::START, pressed(START)),
    (controls::SELECT, pressed(SELECT)),
    (controls::UP, pushed(1 << 4, 2)),
    (controls::DOWN, pushed(1 << 6, 3)),
    (controls::LEFT, pushed(1 << 7, 1)),
    (controls::RIGHT, pushed(1 << 5, 0)),
    (controls::L1, pushed(L1, 8)),
    (controls::R1, pushed(R1, 9)),
    (controls::L2, pushed(L2, 10)),
    (controls::R2, pushed(R2, 11)),
    (controls::L3, pressed(L3)),
    (controls::R3, pressed(R3)),
    (controls::RIGHT_STICK_LEFT, stick(0, 0)),
    (controls::RIGHT_STICK_RIGHT, stick(0, 0xFF)),
    (controls::RIGHT_STICK_UP, stick(1, 0)),
    (controls::RIGHT_STICK_DOWN, stick(1, 0xFF)),
    (controls::STICK_LEFT, stick(2, 0)),
    (controls::STICK_RIGHT, stick(2, 0xFF)),
    (controls::STICK_UP, stick(3, 0)),
    (controls::STICK_DOWN, stick(3, 0xFF)),
];

/// The buttons by their mark.
pub const MARKS: [(GameButton, u32); 12] = [
    (GameButton::Cross, CROSS as u32),
    (GameButton::Circle, CIRCLE as u32),
    (GameButton::Square, SQUARE as u32),
    (GameButton::Triangle, TRIANGLE as u32),
    (GameButton::L1, L1 as u32),
    (GameButton::R1, R1 as u32),
    (GameButton::L2, L2 as u32),
    (GameButton::R2, R2 as u32),
    (GameButton::L3, L3 as u32),
    (GameButton::R3, R3 as u32),
    (GameButton::Select, SELECT as u32),
    (GameButton::Start, START as u32),
];

/// What each control presses, as [`MARKS`] has it.
pub fn controls() -> [(Control, u32); 24] {
    CONTROLS.map(|(control, told)| (control, told.buttons.into()))
}

/// The picture of the game.
#[derive(Clone, Copy, Debug)]
struct Screen {
    top: Rgb,
    players: [[u8; 3 * COLOURS]; PLAYERS],
}

impl Screen {
    /// Reads it from the colours at its points, in pixels of the game.
    fn read(colour: impl Fn(u32, u32) -> Rgb) -> Screen {
        let width = PICTURE.0 / PLAYERS as u32;
        Screen {
            top: colour(width / 2, TOP / 2),
            players: std::array::from_fn(|player| {
                let x = width * player as u32 + width / 2;
                std::array::from_fn(|byte| {
                    let row = byte as u32 / 3;
                    colour(x, TOP + COLOUR_LINES * row + COLOUR_LINES / 2)[byte % 3]
                })
            }),
        }
    }

    /// The picture that the core of `machine` drew last, if it did, of a console sold in
    /// `region`.
    fn drawn(machine: &Machine, region: Region) -> anyhow::Result<Option<Screen>> {
        let Some((width, pixels)) = machine.drawn()? else {
            return Ok(None);
        };
        let height = pixels.len() as u32 / width;
        let size = region.picture();
        Ok(Some(Screen::read(|x, y| {
            let (x, y) = (x * width / size.0, y * height / size.1);
            pixels[(y * width + x) as usize]
        })))
    }

    /// The picture that an output shows at `rect`.
    fn shown(frame: &Frame, rect: layout::Rect) -> Screen {
        Screen::read(|x, y| {
            frame.pixel(
                rect.x + x * rect.width / PICTURE.0,
                rect.y + y * rect.height / PICTURE.1,
            )
        })
    }

    /// What the controller of each player tells, if there is one.
    fn told(&self) -> [Option<Told>; PLAYERS] {
        /// The answer of a controller that tells how far everything is pressed.
        const IS_THERE: [u8; 3] = [0xFF, 0x79, 0x5A];
        self.players.map(|bytes| {
            bytes.starts_with(&IS_THERE).then(|| Told {
                buttons: !u16::from_le_bytes([bytes[3], bytes[4]]),
                sticks: std::array::from_fn(|axis| bytes[5 + axis]),
                pressures: std::array::from_fn(|button| bytes[9 + button]),
            })
        })
    }
}

/// Runs frames until the game, sold in `region`, shows what `expected` accepts.
fn run_until(
    machine: &mut Machine,
    region: Region,
    expected: impl Fn(&Screen) -> bool,
) -> anyhow::Result<Screen> {
    const LIMIT: usize = 900;
    let mut seen = None;
    for _ in 0..LIMIT {
        machine.run(1)?;
        seen = Screen::drawn(machine, region)?;
        if let Some(screen) = seen.filter(&expected) {
            return Ok(screen);
        }
    }
    bail!("not what is expected within {LIMIT} frames, but {seen:02x?}")
}

fn played() -> Played<'static> {
    (CORE, SYSTEM).into()
}

/// Starts `game` with two controllers at rest.
pub fn start(game: Game) -> anyhow::Result<Machine> {
    let pads = (0..PLAYERS)
        .map(|_| controls::controller(played()))
        .collect::<Result<_, _>>()?;
    let mut machine = Machine::load(played(), FILE_NAME, game.disc(), pads)?;
    run_until(&mut machine, game.region, |screen| {
        screen.top == FIRST && screen.told() == [Some(AT_REST); PLAYERS]
    })?;
    Ok(machine)
}

/// Starts the game host on `game` as the shell does.
fn host(session: &Session, game: Game, gpu_power: &str, cache: &Path) -> anyhow::Result<Running> {
    let software = session.dir().join("system-software");
    fs::write(&software, system_software())?;
    let software = software.to_str().context("a path that is not text")?;
    let mut arguments = manifest_arguments(played())?;
    arguments.extend(["--gpu-power", gpu_power, "--system-software", software].map(str::to_owned));
    session.start_game(&Launch {
        core: &core_library(CORE)?,
        system: SYSTEM.as_str(),
        file_name: FILE_NAME,
        content: &game.disc(),
        options: &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
        cache: Some(cache),
    })
}

/// Where an output shows the picture.
fn picture() -> layout::Rect {
    let (width, height) = harness::OUTPUT_SIZE;
    layout::fit(width, height, 4.0 / 3.0)
}

/// Whether the save is there.
fn is_saved(session: &Session) -> bool {
    session.save_dir().is_ok_and(|directory| {
        fs::read(directory.join("core").join(CARD)).is_ok_and(|card| {
            card.get(SAVE_AT..)
                .is_some_and(|save| save.starts_with(&SIGNATURE))
        })
    })
}

#[test]
fn players_join_a_playstation_2_game_in_play() -> anyhow::Result<()> {
    run_alone("lrps2::joining_a_playstation_2_game")
}

#[test]
#[ignore = "run by `players_join_a_playstation_2_game_in_play`"]
fn joining_a_playstation_2_game() -> anyhow::Result<()> {
    let pads = vec![controls::controller(played())?];
    let mut machine = Machine::load(played(), FILE_NAME, Game::new().disc(), pads)?;
    run_until(&mut machine, Region::America, |screen| {
        screen.told() == [Some(AT_REST), None]
    })?;
    machine.player.pads.push(controls::controller(played())?);
    run_until(&mut machine, Region::America, |screen| {
        screen.told() == [Some(AT_REST); PLAYERS]
    })?;
    Ok(())
}

#[test]
fn playstation_2_controls() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    for player in 0..PLAYERS {
        for (control, told) in CONTROLS {
            for (pressed, told) in [(true, told), (false, AT_REST)] {
                machine.player.pads[player].apply(control.event(pressed));
                let mut expected = [Some(AT_REST); PLAYERS];
                expected[player] = Some(told);
                run_until(&mut machine, Region::America, |screen| {
                    screen.told() == expected
                })
                .with_context(|| format!("player {player}, {control:?}, {pressed}"))?;
            }
        }
    }
    Ok(())
}

#[test]
fn playstation_2_speed_and_sound() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    controls::check_machine_speed_and_sound(&mut machine, 59.94)
}

/// A game sold in Europe runs at the speed of its televisions.
#[test]
fn a_european_playstation_2_game_runs_at_its_speed() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game {
        region: Region::Europe,
        ..Game::new()
    })?;
    controls::check_machine_speed_and_sound(&mut machine, 50.0)
}

#[test]
fn a_playstation_2_game_makes_the_controller_vibrate() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    machine.run(10)?;
    ensure!(machine.player.vibrates());
    Ok(())
}

#[test]
fn lrps2_runs_a_game_and_finds_its_save_again() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let rect = picture();
    for (top, gpu_power, scale) in [(FIRST, "unknown", 1), (AGAIN, GPU_POWER, 2)] {
        let cache = tempfile::tempdir()?;
        let mut game = host(&session, Game::new(), gpu_power, cache.path())?;
        game.connect()?;
        let size = (
            game_loaded_field(&game, "width")? as u32,
            game_loaded_field(&game, "height")? as u32,
        );
        ensure!(size == (PICTURE.0 * scale, PICTURE.1 * scale), "{size:?}");
        // The first player has a controller without having touched it.
        session
            .capture_until(|frame| {
                let screen = Screen::shown(frame, rect);
                screen.top == top
                    && screen.told() == [Some(AT_REST), None]
                    && [rect.x, rect.right() - 1].map(|x| frame.pixel(x, rect.y)) == [top; 2]
                    && frame.pixel(rect.x - 1, rect.y) == BLACK
            })
            .with_context(|| format!("log:\n{}", game.log()))?;
        wait_until(|| is_saved(&session), "the save")
            .with_context(|| format!("log:\n{}", game.log()))?;
        game.signal(Signal::TERM)?;
        ensure!(game.exit_code()? == 0, "log:\n{}", game.log());
        ensure!(is_saved(&session), "the save is gone after the game");
        for entry in fs::read_dir(session.save_dir()?.join("core"))? {
            let name = entry?.file_name();
            ensure!(name == CARD, "{name:?} is in the saves");
        }
        ensure!(
            !game.log().contains("core message"),
            "the core has something to say:\n{}",
            game.log()
        );
        let warnings = crate::environment_warnings(&game);
        ensure!(warnings.is_empty(), "{}", warnings.join("\n"));
    }
    Ok(())
}

/// The card takes what it missed once it can be written, at the latest when the game ends.
#[test]
fn a_playstation_2_save_that_could_not_be_written_is_written_later() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let rect = picture();
    let cache = tempfile::tempdir()?;
    // A directory where the core writes the new card before it takes its name.
    let obstacle = session.save_dir()?.join("core").join(format!("{CARD}.tmp"));
    fs::create_dir_all(&obstacle)?;
    let mut game = host(&session, Game::new(), GPU_POWER, cache.path())?;
    game.connect()?;
    wait_until(
        || game.log().contains("Could not write a memory card"),
        "the failure",
    )
    .with_context(|| format!("log:\n{}", game.log()))?;
    ensure!(!is_saved(&session));
    fs::remove_dir(&obstacle)?;
    game.signal(Signal::TERM)?;
    ensure!(game.exit_code()? == 0, "log:\n{}", game.log());
    ensure!(is_saved(&session), "log:\n{}", game.log());

    let again = host(&session, Game::new(), GPU_POWER, cache.path())?;
    again.connect()?;
    session.capture_until(|frame| Screen::shown(frame, rect).top == AGAIN)?;
    Ok(())
}

#[test]
fn a_kept_playstation_2_save_is_read() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let rect = picture();
    let cache = tempfile::tempdir()?;
    read_kept_save(
        SYSTEM.as_str(),
        |session, run| {
            let game = host(session, Game::new(), "unknown", cache.path())?;
            game.connect()?;
            let top = match run {
                Run::First => FIRST,
                Run::Kept => AGAIN,
            };
            session
                .capture_until(|frame| Screen::shown(frame, rect).top == top)
                .with_context(|| format!("log:\n{}", game.log()))?;
            Ok(game)
        },
        is_saved,
    )
}

#[test]
fn a_playstation_2_game_pauses_and_resumes() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let game = Game {
        step: 0x0100, // green goes up by one
        ..Game::new()
    };
    let cache = tempfile::tempdir()?;
    let game = host(&session, game, GPU_POWER, cache.path())?;
    let client = game.connect()?;
    let rect = picture();
    let top = |frame: &Frame| Screen::shown(frame, rect).top;
    let runs = || -> anyhow::Result<()> {
        let before = top(&session.capture()?);
        session.capture_until(|frame| ![BLACK, before].contains(&top(frame)))?;
        Ok(())
    };
    runs()?;
    client.pause()?;
    // The last frame may still be on its way to the screen.
    std::thread::sleep(Duration::from_millis(200));
    let paused = top(&session.capture()?);
    std::thread::sleep(Duration::from_millis(200));
    ensure!(top(&session.capture()?) == paused, "it runs while paused");
    client.resume()?;
    runs()
}

/// The game of two discs, whose picture shows the one in the drive.
fn two_discs() -> TwoDiscs {
    TwoDiscs {
        played: played(),
        extension: "iso",
        discs: [0, 1].map(|disc| {
            let game = Game {
                disc,
                ..Game::new()
            };
            game.disc()
        }),
        shown: |machine| {
            let screen = Screen::drawn(machine, Region::America)?;
            Ok(screen
                .filter(|screen| screen.top == FIRST)
                .map(|screen| screen.players[0][DISC_AT]))
        },
        none: NO_DISC,
    }
}

#[test]
fn a_playstation_2_game_reads_the_disc_the_player_changes_to() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    two_discs().check_change()
}

#[test]
fn a_playstation_2_disc_that_is_gone_gives_way_to_the_one_before() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    two_discs().check_gone()
}

#[test]
fn a_playstation_2_game_starts_with_the_disc_that_was_in_the_drive() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let machine = two_discs().check_second_first()?;
    // The card is that of the first disc too.
    ensure!(machine.save_directory().join(CARD).exists());
    Ok(())
}

/// A host that cannot open its window unloads the game before a first frame.
#[test]
fn a_playstation_2_game_closes_before_its_first_frame() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new().disc();
    drop(Machine::load(played(), FILE_NAME, game, Vec::new())?);
    Ok(())
}

#[test]
fn lrps2_draws_at_the_scale_of_each_level() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    Machine::check_levels(played(), FILE_NAME, &Game::new().disc(), PICTURE)
}

#[test]
fn lrps2_goes_down_a_level_in_play() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    Machine::check_levels_go_down(played(), FILE_NAME, &Game::new().disc(), PICTURE)
}
