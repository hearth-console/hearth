//! The tests of the core of the Dreamcast, with the game that `bathynomos-test-dreamcast` makes.

use std::fs;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context as _, bail, ensure};
use bathynomos_engine::DiscStatus;
use bathynomos_games::{GameButton, SystemId};
use bathynomos_test_dreamcast::{
    AGAIN, COLOURS, Course, DISC_AT, FIRST, Game, LANGUAGE_AT, NO_DISC, PICTURE, PLAYERS, Region,
    Rgb, SAVE_AT, SIGNATURE, TOP,
};
use rustix::process::Signal;

use crate::controls::{self, Control};
use crate::discs::{self, Changer, Set};
use crate::games::BLACK;
use crate::machine::Machine;
use crate::support::harness::{
    self, Frame, Game as Running, GameHost as _, Launch, Session, wait_until,
};
use crate::support::kept::{Run, read_kept_save};
use crate::video::layout;
use crate::{Played, SERIAL, core_library, game_loaded_field, manifest_arguments, run_alone};

pub const CORE: &str = "flycast";
const SYSTEM: SystemId = SystemId::Dc;
const FILE_NAME: &str = "game.chd";

/// The save in the directory that the host gives the core.
const SAVE: &str = "vmu_save_A1.bin";

/// The power of a GPU, as the shell gives it to the game host, that draws twice the console's
/// picture, which covers the output's.
const GPU_POWER: &str = "1638";

/// What a controller tells the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Told {
    /// The buttons as the console has them, but for one that is pressed being 1.
    buttons: u16,
    /// How far L and R are pressed.
    triggers: [u8; 2],
    /// From left to right and from top to bottom.
    stick: [u8; 2],
}

const CENTRE: u8 = 0x80;
const AT_REST: Told = pressed(0);

const fn pressed(buttons: u16) -> Told {
    Told {
        buttons,
        triggers: [0; 2],
        stick: [CENTRE; 2],
    }
}

const fn stick(stick: [u8; 2]) -> Told {
    Told {
        stick,
        ..pressed(0)
    }
}

const fn triggers(triggers: [u8; 2]) -> Told {
    Told {
        triggers,
        ..pressed(0)
    }
}

const B: u16 = 1 << 1;
const A: u16 = 1 << 2;
const START: u16 = 1 << 3;
const Y: u16 = 1 << 9;
const X: u16 = 1 << 10;

/// Every control of the player's controller, and what the console's own tells.
const CONTROLS: [(Control, Told); 24] = [
    (controls::SOUTH, pressed(A)),
    (controls::EAST, pressed(B)),
    (controls::WEST, pressed(X)),
    (controls::NORTH, pressed(Y)),
    (controls::START, pressed(START)),
    (controls::UP, pressed(1 << 4)),
    (controls::DOWN, pressed(1 << 5)),
    (controls::LEFT, pressed(1 << 6)),
    (controls::RIGHT, pressed(1 << 7)),
    (controls::L2, triggers([0xFF, 0])),
    (controls::R2, triggers([0, 0xFF])),
    (controls::L1, AT_REST),
    (controls::R1, AT_REST),
    (controls::L3, AT_REST),
    (controls::R3, AT_REST),
    (controls::SELECT, AT_REST),
    (controls::STICK_UP, stick([CENTRE, 0])),
    (controls::STICK_DOWN, stick([CENTRE, 0xFF])),
    (controls::STICK_LEFT, stick([0, CENTRE])),
    (controls::STICK_RIGHT, stick([0xFF, CENTRE])),
    (controls::RIGHT_STICK_UP, AT_REST),
    (controls::RIGHT_STICK_DOWN, AT_REST),
    (controls::RIGHT_STICK_LEFT, AT_REST),
    (controls::RIGHT_STICK_RIGHT, AT_REST),
];

/// The buttons by their mark. The two triggers, which are none to the console, come after.
pub const MARKS: [(GameButton, u32); 7] = [
    (GameButton::A, A as u32),
    (GameButton::B, B as u32),
    (GameButton::X, X as u32),
    (GameButton::Y, Y as u32),
    (GameButton::Start, START as u32),
    (GameButton::L, 1 << 16),
    (GameButton::R, 1 << 17),
];

/// What each control presses, as [`MARKS`] has it.
pub fn controls() -> [(Control, u32); 24] {
    CONTROLS.map(|(control, told)| {
        let [left, right] = told.triggers.map(|trigger| u32::from(trigger > 0));
        (control, u32::from(told.buttons) | left << 16 | right << 17)
    })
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
        let height = (PICTURE.1 - TOP) / COLOURS as u32;
        Screen {
            top: colour(width / 2, TOP / 2),
            players: std::array::from_fn(|player| {
                let x = width * player as u32 + width / 2;
                std::array::from_fn(|byte| {
                    let row = byte as u32 / 3;
                    colour(x, TOP + height * row + height / 2)[byte % 3]
                })
            }),
        }
    }

    /// The picture that the core of `machine` drew last, if it did.
    fn drawn(machine: &Machine) -> anyhow::Result<Option<Screen>> {
        let Some((width, pixels)) = machine.drawn()? else {
            return Ok(None);
        };
        let height = pixels.len() as u32 / width;
        Ok(Some(Screen::read(|x, y| {
            let (x, y) = (x * width / PICTURE.0, y * height / PICTURE.1);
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
        const IS_THERE: u8 = 8;
        self.players.map(|bytes| {
            (bytes[0] == IS_THERE).then(|| Told {
                buttons: !u16::from_le_bytes([bytes[8], bytes[9]]),
                triggers: [bytes[11], bytes[10]],
                stick: [bytes[12], bytes[13]],
            })
        })
    }
}

/// Runs frames until the game shows what `expected` accepts.
fn run_until(machine: &mut Machine, expected: impl Fn(&Screen) -> bool) -> anyhow::Result<Screen> {
    const LIMIT: usize = 600;
    let mut seen = None;
    for _ in 0..LIMIT {
        machine.run(1)?;
        seen = Screen::drawn(machine)?;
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
    let pads = (0..2)
        .map(|_| controls::controller(played()))
        .collect::<Result<_, _>>()?;
    let mut machine = Machine::load(played(), FILE_NAME, game.disc(), pads)?;
    run_until(&mut machine, |screen| {
        screen.top == FIRST && screen.told() == [Some(AT_REST), Some(AT_REST), None, None]
    })?;
    Ok(machine)
}

/// Starts the game host on `game` as the shell does.
fn host(session: &Session, game: Game, gpu_power: &str, cache: &Path) -> anyhow::Result<Running> {
    let mut arguments = manifest_arguments(played())?;
    arguments.extend(["--gpu-power", gpu_power].map(str::to_owned));
    session.start_game(&Launch {
        core: &core_library(CORE)?,
        system: SYSTEM.as_str(),
        file_name: FILE_NAME,
        content: &game.disc(),
        options: &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
        cache: Some(cache),
        console_saves: None,
    })
}

/// Where an output shows the picture.
fn picture() -> layout::Rect {
    let (width, height) = harness::OUTPUT_SIZE;
    layout::fit(width, height, 4.0 / 3.0)
}

/// Whether the save is there and whole.
fn is_saved(session: &Session) -> bool {
    session.save_dir().is_ok_and(|directory| {
        fs::read(directory.join("core").join(SAVE))
            .is_ok_and(|unit| unit.len() == 128 << 10 && unit[SAVE_AT..].starts_with(&SIGNATURE))
    })
}

#[test]
fn players_join_a_dreamcast_game_in_play() -> anyhow::Result<()> {
    run_alone("flycast::joining_a_dreamcast_game")
}

#[test]
#[ignore = "run by `players_join_a_dreamcast_game_in_play`"]
fn joining_a_dreamcast_game() -> anyhow::Result<()> {
    let game = Game::new().disc();
    let pads = vec![controls::controller(played())?];
    let mut machine = Machine::load(played(), FILE_NAME, game, pads)?;
    for players in [1, 2, 4] {
        while machine.player.pads.len() < players {
            let pad = controls::controller(played())?;
            machine.player.pads.push(pad);
        }
        let expected = std::array::from_fn(|player| (player < players).then_some(AT_REST));
        run_until(&mut machine, |screen| screen.told() == expected)
            .with_context(|| format!("{players} players"))?;
    }
    Ok(())
}

#[test]
fn dreamcast_controls() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    for player in 0..2 {
        for (control, told) in CONTROLS {
            for (pressed, told) in [(true, told), (false, AT_REST)] {
                machine.player.pads[player].apply(control.event(pressed));
                let mut expected = [Some(AT_REST), Some(AT_REST), None, None];
                expected[player] = Some(told);
                run_until(&mut machine, |screen| screen.told() == expected)
                    .with_context(|| format!("player {player}, {control:?}, {pressed}"))?;
            }
        }
    }
    Ok(())
}

/// A trigger pressed halfway is, as the games of the console tell.
#[test]
fn a_dreamcast_trigger_is_as_far_as_the_player_presses_it() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    let halfway = Control::Axis(evdev::AbsoluteAxisCode::ABS_Z, 100);
    machine.player.pads[0].apply(halfway.event(true));
    run_until(&mut machine, |screen| {
        screen.told()[0].is_some_and(|told| {
            told.buttons == 0 && told.triggers[0].abs_diff(100) < 4 && told.triggers[1] == 0
        })
    })?;
    Ok(())
}

#[test]
fn a_dreamcast_game_is_told_the_language_of_the_player() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // The console does not speak Dutch.
    for (code, language) in [("ja", 0), ("en", 1), ("fr", 3), ("nl", 1)] {
        let mut machine = Machine::load_in_language(played(), FILE_NAME, Game::new().disc(), code)?;
        run_until(&mut machine, |screen| {
            screen.players[0][LANGUAGE_AT] == language
        })
        .context(code)?;
    }
    Ok(())
}

#[test]
fn dreamcast_speed_and_sound() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    controls::check_machine_speed_and_sound(&mut machine, 59.94)
}

/// A game sold in Europe runs at the speed of its televisions.
#[test]
fn a_european_dreamcast_game_runs_at_its_speed() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game {
        region: Region::Europe,
        ..Game::new()
    })?;
    controls::check_machine_speed_and_sound(&mut machine, 50.0)
}

#[test]
fn a_dreamcast_game_makes_the_controller_vibrate() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = start(Game::new())?;
    machine.run(10)?;
    ensure!(machine.player.vibrates);
    Ok(())
}

#[test]
fn flycast_runs_a_game_and_finds_its_save_again() -> anyhow::Result<()> {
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
        let players = [Some(AT_REST), None, None, None];
        session
            .capture_until(|frame| {
                let screen = Screen::shown(frame, rect);
                screen.top == top
                    && screen.told() == players
                    && [rect.x, rect.right() - 1].map(|x| frame.pixel(x, rect.y)) == [top; 2]
                    && frame.pixel(rect.x - 1, rect.y) == BLACK
            })
            .with_context(|| format!("log:\n{}", game.log()))?;
        wait_until(|| is_saved(&session), "the save file")?;
        game.signal(Signal::TERM)?;
        ensure!(game.exit_code()? == 0, "log:\n{}", game.log());
        ensure!(is_saved(&session), "the save is gone after the game");
        for entry in fs::read_dir(session.save_dir()?.join("core"))? {
            let name = entry?.file_name();
            ensure!(name == SAVE, "{name:?} is in the saves");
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

#[test]
fn a_kept_dreamcast_save_is_read() -> anyhow::Result<()> {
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
fn a_dreamcast_game_pauses_and_resumes() -> anyhow::Result<()> {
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

/// A game that goes back to the console's menu ends as if the player had closed it.
#[test]
fn a_dreamcast_game_that_quits_ends() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let game = Game {
        course: Course::Quits,
        ..Game::new()
    };
    let cache = tempfile::tempdir()?;
    let mut game = host(&session, game, GPU_POWER, cache.path())?;
    let status = game.wait_own_exit()?;
    ensure!(status.success(), "{status}; log:\n{}", game.log());
    ensure!(is_saved(&session), "the save is gone");
    Ok(())
}

/// A crash, which the shell tells the player, is not the end of the game.
#[test]
fn a_dreamcast_game_that_crashes_is_a_crash() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let game = Game {
        course: Course::Crashes,
        ..Game::new()
    };
    let cache = tempfile::tempdir()?;
    let mut game = host(&session, game, GPU_POWER, cache.path())?;
    let status = game.wait_own_exit()?;
    ensure!(
        status.signal() == Some(libc::SIGABRT),
        "{status}; log:\n{}",
        game.log()
    );
    ensure!(is_saved(&session), "the save is gone");
    Ok(())
}

/// The player never sees a save that the game did not make.
#[test]
fn a_dreamcast_game_that_keeps_nothing_has_no_save() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let machine = start(Game {
        course: Course::KeepsNothing,
        ..Game::new()
    })?;
    ensure!(!machine.save_directory().join(SAVE).exists());
    Ok(())
}

/// What a power cut may leave of a memory unit does not stop the saves after it.
#[test]
fn a_dreamcast_save_completes_a_file_that_was_cut_short() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let directory = session.save_dir()?.join("core");
    fs::create_dir_all(&directory)?;
    fs::write(directory.join(SAVE), [0xFF; 1000])?;
    let unfinished = directory.join(format!("{SAVE}.tmp"));
    fs::write(&unfinished, [0xFF; 1000])?;
    let cache = tempfile::tempdir()?;
    let mut game = host(&session, Game::new(), GPU_POWER, cache.path())?;
    game.connect()?;
    wait_until(|| is_saved(&session), "the save file")?;
    ensure!(!unfinished.exists());
    game.signal(Signal::TERM)?;
    ensure!(game.exit_code()? == 0, "log:\n{}", game.log());
    Ok(())
}

/// A game of two discs, and what changes them.
struct TwoDiscs {
    machine: Machine,
    changer: Changer,
}

impl TwoDiscs {
    /// Starts it with the disc `first`, from 1, in the drive.
    fn start(first: u32) -> anyhow::Result<TwoDiscs> {
        let discs = [0, 1].map(|disc| {
            let game = Game {
                disc,
                ..Game::new()
            };
            game.disc()
        });
        let mut machine = Machine::load_set(played(), "chd", &discs, first, Vec::new())?;
        let changer = Changer::new(Set::default(), discs::status(&mut machine.core));
        Ok(TwoDiscs { machine, changer })
    }

    /// Runs frames until the game finds the disc `number` in the drive.
    fn run_until_disc(&mut self, number: u8) -> anyhow::Result<()> {
        const LIMIT: usize = 600;
        const FRAME: Duration = Duration::from_nanos(16_683_350);
        let mut seen = None;
        for _ in 0..LIMIT {
            self.changer.before_frame(&mut self.machine.core, FRAME);
            self.machine.run(1)?;
            seen = Screen::drawn(&self.machine)?.filter(|screen| screen.top == FIRST);
            if seen.is_some_and(|screen| screen.players[0][DISC_AT] == number) {
                return Ok(());
            }
        }
        bail!("no disc {number} within {LIMIT} frames, but {seen:02x?}")
    }

    fn check_status(&self, disc: u32, error: bool) -> anyhow::Result<()> {
        let expected = DiscStatus {
            discs: 2,
            disc,
            error,
        };
        let status = self.changer.status();
        ensure!(status == expected, "{status:?}");
        Ok(())
    }
}

#[test]
fn a_dreamcast_game_reads_the_disc_the_player_changes_to() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut game = TwoDiscs::start(1)?;
    game.check_status(1, false)?;
    game.run_until_disc(0)?;
    game.changer.choose(2);
    game.run_until_disc(NO_DISC)?;
    game.run_until_disc(1)?;
    game.check_status(2, false)
}

#[test]
fn a_dreamcast_disc_that_is_gone_gives_way_to_the_one_before() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut game = TwoDiscs::start(1)?;
    game.run_until_disc(0)?;
    fs::remove_file(game.machine.save_directory().join("2.chd"))?;
    game.changer.choose(2);
    game.run_until_disc(NO_DISC)?;
    game.run_until_disc(0)?;
    game.check_status(1, true)
}

#[test]
fn a_dreamcast_game_starts_with_the_disc_that_was_in_the_drive() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut game = TwoDiscs::start(2)?;
    game.check_status(2, false)?;
    game.run_until_disc(1)?;
    // The unit is that of the first disc too.
    ensure!(game.machine.save_directory().join(SAVE).exists());
    Ok(())
}

#[test]
fn a_file_that_holds_no_disc_is_refused() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let arguments = manifest_arguments(played())?;
    let mut game = session.start_game(&Launch {
        core: &core_library(CORE)?,
        system: SYSTEM.as_str(),
        file_name: FILE_NAME,
        content: &[0xA5; 0x1000],
        options: &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
        cache: None,
        console_saves: None,
    })?;
    ensure!(game.exit_code()? == 2, "log:\n{}", game.log());
    Ok(())
}

/// A host that cannot open its window unloads the game before a first frame.
#[test]
fn a_dreamcast_game_closes_before_its_first_frame() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new().disc();
    drop(Machine::load(played(), FILE_NAME, game, Vec::new())?);
    Ok(())
}

#[test]
fn flycast_draws_at_the_scale_of_each_level() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    Machine::check_levels(played(), FILE_NAME, &Game::new().disc(), PICTURE)
}

#[test]
fn flycast_goes_down_a_level_in_play() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    Machine::check_levels_go_down(played(), FILE_NAME, &Game::new().disc(), PICTURE)
}
