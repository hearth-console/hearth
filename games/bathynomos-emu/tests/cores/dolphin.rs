//! The tests of the core of the GameCube and the Wii, with the game that
//! `bathynomos-test-gamecube-wii` makes for both.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, bail, ensure};
use bathynomos_engine::DiscStatus;
use bathynomos_games::{GameButton, SystemId};
use bathynomos_test_gamecube_wii::{
    AGAIN, COLOURS, DISC_AT, FIRST, Game, NO_DISC, PICTURE, PLAYERS, Region, SIGNATURE, System, TOP,
};
use rustix::process::Signal;

use crate::controls::{self, Control};
use crate::discs::{self, Changer, Set};
use crate::games::{BLACK, Rgb};
use crate::machine::Machine;
use crate::support::harness::{
    self, Frame, Game as Running, GameHost as _, Launch, Session, wait_until,
};
use crate::support::kept::{Run, read_kept_save};
use crate::video::layout;
use crate::{Played, SERIAL, core_library, game_loaded_field, manifest_arguments, run_alone};

pub const CORE: &str = "dolphin";
const FILE_NAME: &str = "game.iso";

/// The size of the picture that both consoles draw, which the core reports for the most lines
/// that a game may use.
const DRAWN: (u32, u32) = (640, 528);

/// The power of a GPU, as the shell gives it to the game host, that draws twice the console's
/// picture, which covers the output's.
const GPU_POWER: &str = "1638";

/// What differs between the two consoles.
pub struct Console {
    pub game: System,
    system: SystemId,
    /// Width to height of the picture as the screen shows it.
    aspect: f32,
    /// Its save in the directory that the host gives the core, for a game sold in America.
    save: &'static str,
    /// Where the signature of the game is in it.
    signature_at: usize,
    controls: [(Control, Told); 24],
}

pub const GAMECUBE: Console = Console {
    game: System::GameCube,
    system: SystemId::Gc,
    aspect: 4.0 / 3.0,
    save: "User/GC/USA/Card A/01-GHTE-save.gci",
    signature_at: 64,
    controls: GAMECUBE_CONTROLS,
};

pub const WII: Console = Console {
    game: System::Wii,
    system: SystemId::Wii,
    aspect: 16.0 / 9.0,
    save: "User/Wii/save.bin",
    signature_at: 0,
    controls: WII_CONTROLS,
};

/// What a controller tells the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Told {
    /// The buttons as the console has them, and on a Wii [`Z`] and those that follow it.
    buttons: u32,
    /// From left to right and from bottom to top.
    stick: [u8; 2],
    /// The second stick of a GameCube.
    second_stick: [u8; 2],
    /// How far L and R of a GameCube are pressed.
    triggers: [u8; 2],
}

const CENTRE: [u8; 2] = [0x80; 2];
const AT_REST: Told = pressed(0);

/// The buttons of a Nunchuk, and whether the Remote or the Nunchuk is shaken.
const Z: u32 = 1 << 16;
const C: u32 = 1 << 17;
const SHAKEN: u32 = 1 << 18;
const NUNCHUK_SHAKEN: u32 = 1 << 19;

const fn pressed(buttons: u32) -> Told {
    Told {
        buttons,
        stick: CENTRE,
        second_stick: CENTRE,
        triggers: [0; 2],
    }
}

const fn stick(stick: [u8; 2]) -> Told {
    Told {
        stick,
        ..pressed(0)
    }
}

const fn second_stick(second_stick: [u8; 2]) -> Told {
    Told {
        second_stick,
        ..pressed(0)
    }
}

const fn trigger(buttons: u32, triggers: [u8; 2]) -> Told {
    Told {
        triggers,
        ..pressed(buttons)
    }
}

/// Every control of the player's controller, and what the console's own tells.
const GAMECUBE_CONTROLS: [(Control, Told); 24] = [
    (controls::SOUTH, pressed(0x0100)),
    (controls::WEST, pressed(0x0200)),
    (controls::EAST, pressed(0x0400)),
    (controls::NORTH, pressed(0x0800)),
    (controls::START, pressed(0x1000)),
    (controls::LEFT, pressed(0x0001)),
    (controls::RIGHT, pressed(0x0002)),
    (controls::DOWN, pressed(0x0004)),
    (controls::UP, pressed(0x0008)),
    (controls::R1, pressed(0x0010)),
    (controls::R2, trigger(0x0020, [0, 0xFF])),
    (controls::L2, trigger(0x0040, [0xFF, 0])),
    (controls::L1, AT_REST),
    (controls::L3, AT_REST),
    (controls::R3, AT_REST),
    (controls::SELECT, AT_REST),
    (controls::STICK_UP, stick([0x80, 0xFF])),
    (controls::STICK_DOWN, stick([0x80, 1])),
    (controls::STICK_LEFT, stick([1, 0x80])),
    (controls::STICK_RIGHT, stick([0xFF, 0x80])),
    (controls::RIGHT_STICK_UP, second_stick([0x80, 0xFF])),
    (controls::RIGHT_STICK_DOWN, second_stick([0x80, 1])),
    (controls::RIGHT_STICK_LEFT, second_stick([1, 0x80])),
    (controls::RIGHT_STICK_RIGHT, second_stick([0xFF, 0x80])),
];

/// The right stick, which moves the pointer, has a test of its own.
const WII_CONTROLS: [(Control, Told); 24] = [
    (controls::LEFT, pressed(0x0100)),
    (controls::RIGHT, pressed(0x0200)),
    (controls::DOWN, pressed(0x0400)),
    (controls::UP, pressed(0x0800)),
    (controls::START, pressed(0x1000)),
    (controls::EAST, pressed(0x0001)),
    (controls::NORTH, pressed(0x0002)),
    (controls::R2, pressed(0x0004)),
    (controls::SOUTH, pressed(0x0008)),
    (controls::SELECT, pressed(0x0010)),
    (controls::L2, pressed(Z)),
    (controls::L1, pressed(C)),
    (controls::WEST, pressed(SHAKEN)),
    (controls::R1, pressed(NUNCHUK_SHAKEN)),
    (controls::L3, AT_REST),
    (controls::R3, AT_REST),
    (controls::STICK_UP, stick([0x80, 0xFF])),
    (controls::STICK_DOWN, stick([0x80, 0])),
    (controls::STICK_LEFT, stick([0, 0x80])),
    (controls::STICK_RIGHT, stick([0xFF, 0x80])),
    (controls::RIGHT_STICK_UP, AT_REST),
    (controls::RIGHT_STICK_DOWN, AT_REST),
    (controls::RIGHT_STICK_LEFT, AT_REST),
    (controls::RIGHT_STICK_RIGHT, AT_REST),
];

const GAMECUBE_MARKS: [(GameButton, u32); 8] = [
    (GameButton::A, 0x0100),
    (GameButton::B, 0x0200),
    (GameButton::X, 0x0400),
    (GameButton::Y, 0x0800),
    (GameButton::Start, 0x1000),
    (GameButton::Z, 0x0010),
    (GameButton::R, 0x0020),
    (GameButton::L, 0x0040),
];

const WII_MARKS: [(GameButton, u32); 10] = [
    (GameButton::Plus, 0x1000),
    (GameButton::Two, 0x0001),
    (GameButton::One, 0x0002),
    (GameButton::B, 0x0004),
    (GameButton::A, 0x0008),
    (GameButton::Minus, 0x0010),
    (GameButton::Z, Z),
    (GameButton::C, C),
    (GameButton::Shake, SHAKEN),
    (GameButton::ShakeNunchuk, NUNCHUK_SHAKEN),
];

/// The buttons of a console: by their mark, and by the control that presses them.
pub struct Buttons {
    pub system: &'static str,
    pub marks: &'static [(GameButton, u32)],
    pub controls: [(Control, u32); 24],
}

pub fn buttons() -> [Buttons; 2] {
    let pressed =
        |controls: [(Control, Told); 24]| controls.map(|(control, told)| (control, told.buttons));
    [
        Buttons {
            system: "gc",
            marks: &GAMECUBE_MARKS,
            controls: pressed(GAMECUBE_CONTROLS),
        },
        Buttons {
            system: "wii",
            marks: &WII_MARKS,
            controls: pressed(WII_CONTROLS),
        },
    ]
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

    /// What the controller of `player` tells the game of `system`, if there is one.
    fn told(&self, system: System, player: usize) -> Option<Told> {
        let bytes = &self.players[player];
        match system {
            System::GameCube => {
                const NONE: u8 = 0x80;
                (bytes[0] & NONE == 0).then(|| Told {
                    // Of the other bits, one is always on, and one says that there was no
                    // controller before.
                    buttons: (u32::from(bytes[0]) << 8 | u32::from(bytes[1])) & 0x1F7F,
                    stick: [bytes[2], bytes[3]],
                    second_stick: [bytes[4], bytes[5]],
                    triggers: [bytes[6], bytes[7]],
                })
            }
            System::Wii => {
                // The other bits of the first two are of the motion.
                let buttons = u32::from(bytes[0] & 0x1F) << 8 | u32::from(bytes[1] & 0x1F);
                let extension = &bytes[15..];
                let held = [(1, Z), (2, C)]
                    .into_iter()
                    .filter(|(bit, _)| extension[5] & bit == 0)
                    .fold(buttons, |all, (_, button)| all | button);
                let shaken = [(&bytes[2..5], SHAKEN), (&extension[2..5], NUNCHUK_SHAKEN)]
                    .into_iter()
                    .filter(|(motion, _)| is_shaken(motion))
                    .fold(held, |all, (_, button)| all | button);
                (bytes[2] != 0).then_some(Told {
                    buttons: shaken,
                    stick: [extension[0], extension[1]],
                    second_stick: CENTRE,
                    triggers: [0; 2],
                })
            }
        }
    }

    /// Where the camera of the first player's Wii Remote sees a light under the television,
    /// from left to right and from top to bottom, if it does.
    fn pointer(&self) -> Option<(i32, i32)> {
        let [x, y, high] = self.players[0][5..8] else {
            return None;
        };
        let light = (
            i32::from(high >> 4 & 3) << 8 | i32::from(x),
            i32::from(high >> 6) << 8 | i32::from(y),
        );
        (light != (0x3FF, 0x3FF)).then_some(light)
    }
}

/// Whether what a controller tells of its motion is far from what it does at rest, where it
/// only feels its weight.
fn is_shaken(motion: &[u8]) -> bool {
    let sides = &motion[..2];
    sides.iter().any(|side| side.abs_diff(0x80) > 0x30)
}

/// Runs frames until the game shows what `expected` accepts.
fn run_until(machine: &mut Machine, expected: impl Fn(&Screen) -> bool) -> anyhow::Result<Screen> {
    const LIMIT: usize = 900;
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

/// The files in `directory` and those under it, by their path from there.
fn files(directory: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![directory.to_owned()];
    while let Some(parent) = pending.pop() {
        for entry in fs::read_dir(parent)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path.strip_prefix(directory)?.to_owned());
            }
        }
    }
    Ok(files)
}

impl Console {
    fn played(&self) -> Played<'static> {
        (CORE, self.system).into()
    }

    /// Starts `game` with two controllers at rest.
    pub fn start(&self, game: Game) -> anyhow::Result<Machine> {
        let pads = (0..2)
            .map(|_| controls::controller(self.played()))
            .collect::<Result<_, _>>()?;
        let mut machine = Machine::load(self.played(), FILE_NAME, game.disc(), pads)?;
        run_until(&mut machine, |screen| {
            screen.top == FIRST && self.told(screen) == [Some(AT_REST), Some(AT_REST), None, None]
        })?;
        Ok(machine)
    }

    fn told(&self, screen: &Screen) -> [Option<Told>; PLAYERS] {
        std::array::from_fn(|player| screen.told(self.game, player))
    }

    fn check_controls(&self) -> anyhow::Result<()> {
        let mut machine = self.start(Game::new(self.game))?;
        for player in 0..2 {
            for (control, told) in self.controls {
                for (pressed, told) in [(true, told), (false, AT_REST)] {
                    machine.player.pads[player].apply(control.event(pressed));
                    let mut expected = [Some(AT_REST), Some(AT_REST), None, None];
                    expected[player] = Some(told);
                    run_until(&mut machine, |screen| self.told(screen) == expected)
                        .with_context(|| format!("player {player}, {control:?}, {pressed}"))?;
                }
            }
        }
        Ok(())
    }

    /// A player who takes a controller in play has one in the game from then on.
    fn check_joining(&self) -> anyhow::Result<()> {
        let mut machine = Machine::load(
            self.played(),
            FILE_NAME,
            Game::new(self.game).disc(),
            vec![controls::controller(self.played())?],
        )?;
        for players in [1, 2, 4] {
            while machine.player.pads.len() < players {
                let pad = controls::controller(self.played())?;
                machine.player.pads.push(pad);
            }
            let expected = std::array::from_fn(|player| (player < players).then_some(AT_REST));
            run_until(&mut machine, |screen| self.told(screen) == expected)
                .with_context(|| format!("{players} players"))?;
        }
        Ok(())
    }

    /// Starts the game host on `game` as the shell does.
    fn host(
        &self,
        session: &Session,
        game: Game,
        gpu_power: &str,
        cache: &Path,
    ) -> anyhow::Result<Running> {
        let mut arguments = manifest_arguments(self.played())?;
        arguments.extend(["--gpu-power", gpu_power].map(str::to_owned));
        session.start_game(&Launch {
            core: &core_library(CORE)?,
            system: self.system.as_str(),
            file_name: FILE_NAME,
            content: &game.disc(),
            options: &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
            cache: Some(cache),
            console_saves: None,
        })
    }

    /// Where an output shows the picture.
    fn picture(&self) -> layout::Rect {
        let (width, height) = harness::OUTPUT_SIZE;
        layout::fit(width, height, self.aspect)
    }

    /// Whether the save file is there and whole.
    fn is_saved(&self, session: &Session) -> bool {
        session.save_dir().is_ok_and(|directory| {
            fs::read(directory.join("core").join(self.save))
                .is_ok_and(|bytes| bytes[self.signature_at..].starts_with(&SIGNATURE))
        })
    }

    fn check_picture_and_save(&self) -> anyhow::Result<()> {
        let session = Session::start()?;
        let rect = self.picture();
        for (top, gpu_power, scale) in [(FIRST, "unknown", 1), (AGAIN, GPU_POWER, 2)] {
            let cache = tempfile::tempdir()?;
            let mut game = self.host(&session, Game::new(self.game), gpu_power, cache.path())?;
            game.connect()?;
            let size = (
                game_loaded_field(&game, "width")? as u32,
                game_loaded_field(&game, "height")? as u32,
            );
            ensure!(size == (DRAWN.0 * scale, DRAWN.1 * scale), "{size:?}");
            // The first player has a controller without having touched it.
            let players = [Some(AT_REST), None, None, None];
            session
                .capture_until(|frame| {
                    let screen = Screen::shown(frame, rect);
                    screen.top == top
                        && self.told(&screen) == players
                        && [rect.x, rect.right() - 1].map(|x| frame.pixel(x, rect.y)) == [top; 2]
                        && (rect.x == 0 || frame.pixel(rect.x - 1, rect.y) == BLACK)
                })
                .with_context(|| format!("log:\n{}", game.log()))?;
            wait_until(|| self.is_saved(&session), "the save file")?;
            game.signal(Signal::TERM)?;
            ensure!(game.exit_code()? == 0, "log:\n{}", game.log());
            ensure!(self.is_saved(&session), "the save is gone after the game");
            // What the console writes for itself is no save.
            let files = files(&session.save_dir()?.join("core"))?;
            ensure!(
                files == [Path::new(self.save)],
                "{files:?} are in the saves"
            );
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

    fn check_kept_save(&self) -> anyhow::Result<()> {
        let rect = self.picture();
        let cache = tempfile::tempdir()?;
        read_kept_save(
            self.system.as_str(),
            |session, run| {
                let game = self.host(session, Game::new(self.game), "unknown", cache.path())?;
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
            |session| self.is_saved(session),
        )
    }

    /// A game can write its save elsewhere first, then put it in the place of the one before.
    fn check_replaced_save(&self) -> anyhow::Result<()> {
        let session = Session::start()?;
        let core = session.save_dir()?.join("core");
        let save = core.join(self.save);
        fs::create_dir_all(save.parent().context("a save without a directory")?)?;
        fs::write(&save, "written before")?;
        // A session has its saves and its cache mounted apart, where no file moves to the other.
        let cache = tempfile::tempdir_in("/dev/shm")?;
        ensure!(
            fs::metadata(cache.path())?.dev() != fs::metadata(&save)?.dev(),
            "the saves and the cache are on one file system"
        );
        let mut game = self.host(&session, Game::new(self.game), GPU_POWER, cache.path())?;
        game.connect()?;
        wait_until(|| self.is_saved(&session), "the save file")?;
        game.signal(Signal::TERM)?;
        ensure!(game.exit_code()? == 0, "log:\n{}", game.log());
        ensure!(fs::read(&save)? == SIGNATURE, "the save is not the new one");
        let files = files(&core)?;
        ensure!(
            files == [Path::new(self.save)],
            "{files:?} are in the saves"
        );
        Ok(())
    }

    fn check_pause(&self) -> anyhow::Result<()> {
        let session = Session::start()?;
        let game = Game {
            step: 0x0100, // blue goes up by one
            ..Game::new(self.game)
        };
        let cache = tempfile::tempdir()?;
        let game = self.host(&session, game, GPU_POWER, cache.path())?;
        let client = game.connect()?;
        let rect = self.picture();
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
}

#[test]
fn players_join_a_gamecube_game_in_play() -> anyhow::Result<()> {
    run_alone("dolphin::joining_a_gamecube_game")
}

#[test]
fn players_join_a_wii_game_in_play() -> anyhow::Result<()> {
    run_alone("dolphin::joining_a_wii_game")
}

#[test]
#[ignore = "run by `players_join_a_gamecube_game_in_play`"]
fn joining_a_gamecube_game() -> anyhow::Result<()> {
    GAMECUBE.check_joining()
}

#[test]
#[ignore = "run by `players_join_a_wii_game_in_play`"]
fn joining_a_wii_game() -> anyhow::Result<()> {
    WII.check_joining()
}

#[test]
fn gamecube_controls() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    GAMECUBE.check_controls()
}

#[test]
fn wii_controls() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    WII.check_controls()
}

/// A trigger pressed halfway is, on a console whose games tell.
#[test]
fn a_gamecube_trigger_is_as_far_as_the_player_presses_it() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = GAMECUBE.start(Game::new(System::GameCube))?;
    let halfway = Control::Axis(evdev::AbsoluteAxisCode::ABS_Z, 100);
    machine.player.pads[0].apply(halfway.event(true));
    run_until(&mut machine, |screen| {
        screen.told(System::GameCube, 0).is_some_and(|told| {
            told.buttons == 0 && told.triggers[0].abs_diff(100) < 4 && told.triggers[1] == 0
        })
    })?;
    Ok(())
}

/// The right stick moves the pointer, which stays where it is left.
#[test]
fn a_stick_moves_the_pointer_of_a_wii() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    /// For how long the pointer is watched at rest, in frames.
    const REST: usize = 400;
    /// How far what the camera sees moves at least, of 1024 points.
    const FAR: i32 = 30;
    /// And how far it still may, once the player lets go.
    const STILL: i32 = 3;

    let mut machine = WII.start(Game::new(System::Wii))?;
    let pointer = |machine: &mut Machine| {
        let screen = run_until(machine, |screen| screen.pointer().is_some())?;
        screen.pointer().context("no pointer")
    };
    // To the camera, the lights go the other way.
    for (control, [right, down]) in [
        (controls::RIGHT_STICK_LEFT, [1, 0]),
        (controls::RIGHT_STICK_RIGHT, [-1, 0]),
        (controls::RIGHT_STICK_UP, [0, -1]),
        (controls::RIGHT_STICK_DOWN, [0, 1]),
    ] {
        let before = pointer(&mut machine)?;
        for pressed in [true, false] {
            machine.player.pads[0].apply(control.event(pressed));
            machine.run(10)?;
        }
        let after = pointer(&mut machine)?;
        let moved = [after.0 - before.0, after.1 - before.1];
        ensure!(
            moved[0] * right + moved[1] * down > FAR
                && (moved[0] * down).abs() + (moved[1] * right).abs() <= STILL,
            "{control:?} moves {before:?} to {after:?}"
        );
        machine.run(REST)?;
        let rested = Screen::drawn(&machine)?.and_then(|screen| screen.pointer());
        ensure!(
            rested == Some(after),
            "{after:?} is at {rested:?} in the end"
        );
    }
    Ok(())
}

/// The number that the game finds for the language of a player who speaks that of `code`.
fn language_told(console: &Console, region: Region, code: &str) -> anyhow::Result<u8> {
    let game = Game {
        region,
        tells_language: true,
        ..Game::new(console.game)
    };
    let mut machine = Machine::load_in_language(console.played(), FILE_NAME, game.disc(), code)?;
    // Red, as the game has no save yet, with the number in its green.
    let screen = run_until(&mut machine, |screen| {
        [screen.top[0], screen.top[2]] == [FIRST[0], FIRST[2]]
    })?;
    Ok(screen.top[1])
}

/// Each console has the language of the player if the region of the disc does, else English,
/// and Japanese for a disc of Japan. A GameCube numbers English 0, a Wii 1.
#[test]
fn games_are_told_the_language_of_the_player() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use Region::{America, Europe};
    for (console, region, code, language) in [
        (&GAMECUBE, Europe, "fr", 2),
        (&GAMECUBE, Europe, "nl", 5),
        (&GAMECUBE, Europe, "ja", 0),
        (&GAMECUBE, America, "fr", 0),
        (&WII, Europe, "de", 2),
        (&WII, Europe, "pl", 1),
        (&WII, America, "fr", 3),
        (&WII, America, "de", 1),
    ] {
        let told = language_told(console, region, code)
            .with_context(|| format!("{:?} {region:?} {code}", console.system))?;
        ensure!(
            told == language,
            "{:?} {region:?} {code}: {told}",
            console.system
        );
    }
    Ok(())
}

#[test]
fn gamecube_speed_and_sound() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = GAMECUBE.start(Game::new(System::GameCube))?;
    controls::check_machine_speed_and_sound(&mut machine, 59.94)
}

#[test]
fn wii_speed_and_sound() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut machine = WII.start(Game::new(System::Wii))?;
    controls::check_machine_speed_and_sound(&mut machine, 59.94)
}

/// A game sold in Europe runs at the speed of its televisions.
#[test]
fn european_games_run_at_their_speed() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for console in [GAMECUBE, WII] {
        let game = Game {
            region: Region::Europe,
            ..Game::new(console.game)
        };
        let mut machine = console.start(game)?;
        controls::check_machine_speed_and_sound(&mut machine, 50.0)
            .with_context(|| format!("{:?}", console.system))?;
    }
    Ok(())
}

#[test]
fn games_make_the_controller_vibrate() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for console in [GAMECUBE, WII] {
        let mut machine = console.start(Game::new(console.game))?;
        machine.run(10)?;
        ensure!(machine.player.vibrates, "{:?}", console.system);
    }
    Ok(())
}

#[test]
fn dolphin_runs_a_gamecube_game_and_finds_its_save_again() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    GAMECUBE.check_picture_and_save()
}

#[test]
fn dolphin_runs_a_wii_game_and_finds_its_save_again() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    WII.check_picture_and_save()
}

#[test]
fn a_kept_gamecube_save_is_read() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    GAMECUBE.check_kept_save()
}

#[test]
fn a_kept_wii_save_is_read() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    WII.check_kept_save()
}

#[test]
fn a_wii_game_replaces_its_save() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    WII.check_replaced_save()
}

#[test]
fn a_gamecube_game_pauses_and_resumes() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    GAMECUBE.check_pause()
}

#[test]
fn a_wii_game_pauses_and_resumes() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    WII.check_pause()
}

/// A GameCube game of two discs, and what changes them.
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
                ..Game::new(System::GameCube)
            };
            game.disc()
        });
        let mut machine = Machine::load_set(GAMECUBE.played(), "iso", &discs, first, Vec::new())?;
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
fn a_gamecube_game_reads_the_disc_the_player_changes_to() -> anyhow::Result<()> {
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
fn a_gamecube_disc_that_is_gone_gives_way_to_the_one_before() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut game = TwoDiscs::start(1)?;
    game.run_until_disc(0)?;
    fs::remove_file(game.machine.save_directory().join("2.iso"))?;
    game.changer.choose(2);
    game.run_until_disc(NO_DISC)?;
    game.run_until_disc(0)?;
    game.check_status(1, true)
}

#[test]
fn a_gamecube_game_starts_with_the_disc_that_was_in_the_drive() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut game = TwoDiscs::start(2)?;
    game.check_status(2, false)?;
    game.run_until_disc(1)
}

/// A Wii game that goes back to the console's menu ends as if the player had closed it.
#[test]
fn a_wii_game_that_quits_ends() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let game = Game {
        quits: true,
        ..Game::new(System::Wii)
    };
    let cache = tempfile::tempdir()?;
    let mut game = WII.host(&session, game, GPU_POWER, cache.path())?;
    let status = game.wait_own_exit()?;
    ensure!(status.success(), "{status}; log:\n{}", game.log());
    ensure!(WII.is_saved(&session), "the save is gone");
    Ok(())
}

#[test]
fn a_disc_that_is_not_one_is_refused() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let arguments = manifest_arguments(GAMECUBE.played())?;
    let mut game = session.start_game(&Launch {
        core: &core_library(CORE)?,
        system: "gc",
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
fn a_gamecube_game_closes_before_its_first_frame() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new(System::GameCube).disc();
    drop(Machine::load(
        GAMECUBE.played(),
        FILE_NAME,
        game,
        Vec::new(),
    )?);
    Ok(())
}

#[test]
fn dolphin_draws_at_the_scale_of_each_level() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new(System::GameCube).disc();
    Machine::check_levels(GAMECUBE.played(), FILE_NAME, &game, DRAWN)
}

#[test]
fn dolphin_goes_down_a_level_in_play() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new(System::GameCube).disc();
    Machine::check_levels_go_down(GAMECUBE.played(), FILE_NAME, &game, DRAWN)
}
