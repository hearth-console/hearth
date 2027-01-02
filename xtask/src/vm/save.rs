//! The save of the test ROM, of the Windows or native test game or of the test engine, exported
//! from the guest as it powers off. It proves what the journal cannot: that the game ran, that
//! the gamepad reached it, and that the save was written.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Context, Result, bail, ensure};
use bathynomos_games::{GameId, ProfileId};
use bathynomos_library::{DISC_READER, Library, Play};
use bathynomos_test_save::RomCounts;

use super::guest::PLAY_SECONDS;
use super::scenario::{HOME_CONSOLES, Scenario};

/// Length of `tests/gamepad/recordings/play.rec`, and the buttons it presses.
pub const RECORDING_SECONDS: u32 = 27;
const RECORDING_PRESSES: u32 = 42;

/// What follows the id of a game in the name of its save directory for the engine of
/// `tests/program`.
const ENGINE_SUFFIX: &str = ".test-engine";

/// Ticks of `tests/windows/game.c` and `tests/program`, which add a byte to `played` at each.
const TICKS_PER_SECOND: u32 = 10;

#[derive(Debug, PartialEq, Eq)]
pub struct Save {
    boots: u32,
    pub seconds: u32,
    presses: u32,
}

impl Save {
    /// Reads the save that the test ROM left in `game`, its save directory.
    pub fn read(game: &Path) -> Result<Self> {
        let counts = RomCounts::read(game)
            .with_context(|| format!("{} holds no save of the test ROM", game.display()))?;
        Ok(Self {
            boots: counts.boots,
            seconds: counts.seconds,
            presses: counts.presses,
        })
    }

    /// Reads the save of the Windows test game, the one game under `saves`.
    fn read_windows(saves: &Path) -> Result<Self> {
        let game = one_save::<GameId>(saves)?;
        Self::read_lengths(
            &bathynomos_test_save::installed_windows_picture(&game),
            &bathynomos_test_save::windows_data(&game, "played"),
            &bathynomos_test_save::windows_data(&game, "presses"),
        )
    }

    /// Reads the save that the native test game left in `game`, its save directory.
    pub fn read_native(game: &Path) -> Result<Self> {
        let home = game.join("home");
        Self::read_lengths(
            &game.join("program/picture"),
            &home.join("played"),
            &home.join("presses"),
        )
    }

    /// Reads the save of the game of the test engine, the one that engine has under `saves`.
    fn read_engine(saves: &Path) -> Result<Self> {
        let game = one_save::<GameOfEngine>(saves)?;
        Self::read_lengths(
            &game.join("picture"),
            &game.join("played"),
            &game.join("presses"),
        )
    }

    /// What was typed into the native test game that left its save in `game`.
    pub fn typed(game: &Path) -> Result<String> {
        let path = game.join("home/typed");
        match fs::read_to_string(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
            read => read.with_context(|| format!("failed to read {}", path.display())),
        }
    }

    /// Reads the save of a test game that adds a byte to the file of what it counts.
    fn read_lengths(boots: &Path, played: &Path, presses: &Path) -> Result<Self> {
        // The game creates each file with its first byte.
        let length = |path: &Path| -> Result<u32> {
            match fs::metadata(path) {
                Ok(metadata) => Ok(u32::try_from(metadata.len())?),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
                Err(error) => {
                    Err(error).with_context(|| format!("failed to read {}", path.display()))
                }
            }
        };
        Ok(Self {
            boots: length(boots)?,
            seconds: length(played)? / TICKS_PER_SECOND,
            presses: length(presses)?,
        })
    }

    /// Checks that the game started `starts` times and was played with the recording for
    /// `played` seconds. It must have run for nine tenths of them and seen nine tenths of the
    /// presses, which leaves room for a slow virtual machine.
    pub fn check(&self, starts: u32, played: u32) -> Result<()> {
        if self.boots != starts {
            bail!("the save tells of {} starts, expected {starts}", self.boots);
        }
        if self.seconds < played * 9 / 10 {
            bail!("the game ran for {}s of {played}s of play", self.seconds);
        }
        let presses = played * RECORDING_PRESSES / RECORDING_SECONDS;
        if self.presses < presses * 9 / 10 {
            bail!("the game saw {} of {presses} button presses", self.presses);
        }
        Ok(())
    }
}

/// The name of the save directory of a game for the test engine.
struct GameOfEngine;

impl FromStr for GameOfEngine {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> Result<Self> {
        let game = name.strip_suffix(ENGINE_SUFFIX);
        game.context("the save is of another engine")?
            .parse::<GameId>()?;
        Ok(Self)
    }
}

/// The one directory `<profile id>/<name>/` under `saves` whose name is a `Name`.
fn one_save<Name: FromStr>(saves: &Path) -> Result<PathBuf> {
    let mut games = Vec::new();
    for profile in directories_of::<ProfileId>(saves)? {
        games.extend(directories_of::<Name>(&profile)?);
    }
    match <[PathBuf; 1]>::try_from(games) {
        Ok([game]) => Ok(game),
        Err(games) => bail!("{} games have saves, expected one", games.len()),
    }
}

/// The entries of `dir` named by an id.
fn directories_of<Id: FromStr>(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut directories = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("failed to read {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| name.parse::<Id>().is_ok()) {
            directories.push(entry.path());
        }
    }
    Ok(directories)
}

/// How many times the player has played the game, on all the consoles, by the end of `scenario`.
fn turns(scenario: Scenario) -> u32 {
    match scenario {
        Scenario::MyDevices => HOME_CONSOLES,
        // Those of my devices, then four whose saves went on to the others.
        Scenario::DevicesApart => HOME_CONSOLES + 4,
        Scenario::HomeSecondTurn => 2,
        _ => 1,
    }
}

/// Seconds for which `scenario` replays the recording to the game.
fn played(scenario: Scenario) -> u32 {
    match scenario {
        Scenario::Play => PLAY_SECONDS,
        // Whole replays until the time is over, then one on the panel and one on both.
        Scenario::TwoScreens => (PLAY_SECONDS.div_ceil(RECORDING_SECONDS) + 2) * RECORDING_SECONDS,
        // Once before the console restarts, or the game does, and once after it.
        Scenario::ShellKilled
        | Scenario::Achievements
        | Scenario::InputPlumberKilled
        | Scenario::Import
        | Scenario::GamesDrive => 2 * RECORDING_SECONDS,
        // Twice before the console restarts, then once.
        Scenario::WindowsGame | Scenario::PlayerEngine => 3 * RECORDING_SECONDS,
        _ if scenario.shares_its_save() => turns(scenario) * RECORDING_SECONDS,
        _ => RECORDING_SECONDS,
    }
}

/// Checks the save that `scenario`, which plays, left under `saves`, and returns the
/// seconds the game ran on this console.
pub fn check(scenario: Scenario, saves: &Path) -> Result<u32> {
    let (save, starts) = match scenario {
        Scenario::WindowsGame => (Save::read_windows(saves)?, 2),
        Scenario::PlayerEngine => (Save::read_engine(saves)?, 2),
        Scenario::BathynomosApp | Scenario::Catalogue => {
            (Save::read_native(&one_save::<GameId>(saves)?)?, 1)
        }
        Scenario::Import | Scenario::GamesDrive | Scenario::Achievements => {
            (Save::read(&one_save::<GameId>(saves)?)?, 2)
        }
        _ => (Save::read(&one_save::<GameId>(saves)?)?, turns(scenario)),
    };
    save.check(starts, played(scenario))?;
    // The save tells of the play on the others too.
    Ok(save.seconds / turns(scenario))
}

/// Checks that `data`, a copy of the player's data, still holds the game `rom`, and the save and the
/// history of the one time it was played.
pub fn check_kept(scenario: Scenario, data: &Path, rom: &Path) -> Result<()> {
    check(scenario, &data.join("saves"))?;
    let library = open_library(data)?;
    let games = library.games()?;
    let [game] = games.as_slice() else {
        bail!("the library has {} games, expected one", games.len());
    };
    let files = game.files.as_ref().context("the game has no files")?;
    let read =
        |path: &Path| fs::read(path).with_context(|| format!("failed to read {}", path.display()));
    ensure!(
        read(&files.content)? == read(rom)?,
        "the game is not what was imported"
    );
    let played = plays(&library)?;
    ensure!(
        played.len() == 1,
        "the library tells of {} games played, expected one",
        played.len()
    );
    Ok(())
}

/// Checks that the one game played is a favourite in `data`, a copy of the player's data.
pub fn check_favourite(data: &Path) -> Result<()> {
    let played = plays(&open_library(data)?)?;
    let favourites: Vec<_> = played.iter().map(|play| play.favourite).collect();
    ensure!(
        favourites == [true],
        "whether each game played is a favourite: {favourites:?}, expected one that is"
    );
    Ok(())
}

/// What the current profile of `library` did in each game that it played.
fn plays(library: &Library) -> Result<Vec<Play>> {
    let profile = library
        .current_profile()?
        .context("the console has no current profile")?;
    let history = library.history(&profile.id)?;
    let played = |play: &Play| !play.play_time.is_zero();
    Ok(history.into_values().filter(played).collect())
}

/// The library of `data`, a copy of the player's data.
pub fn open_library(data: &Path) -> Result<Library> {
    // The catalog only names games on their way in.
    Library::open(data, &data.join("catalog"), Path::new(DISC_READER))
        .context("failed to open the exported library")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_must_show_the_starts_the_time_played_and_the_presses() {
        let check = |starts, [boots, seconds, presses]: [u32; 3]| {
            Save {
                boots,
                seconds,
                presses,
            }
            .check(starts, 600)
        };
        assert!(check(1, [1, 597, 930]).is_ok());
        assert!(check(1, [2, 597, 930]).is_err());
        assert!(check(1, [1, 300, 930]).is_err());
        assert!(check(1, [1, 597, 600]).is_err());
        assert!(check(2, [2, 597, 930]).is_ok());
        assert!(check(2, [1, 597, 930]).is_err());
    }

    #[test]
    fn the_recording_has_the_length_and_presses_expected_of_it() -> Result<()> {
        let recording = include_str!("../../../tests/gamepad/recordings/play.rec");
        let (mut milliseconds, mut presses) = (0, 0);
        for line in recording.lines().filter(|line| !line.starts_with('#')) {
            let [delay, control, value] = line.split(' ').collect::<Vec<_>>()[..] else {
                bail!("unexpected line {line:?}");
            };
            milliseconds += delay.parse::<u32>()?;
            let button = control.starts_with("BTN_") || control.starts_with("ABS_HAT0");
            presses += u32::from(button && value != "0");
        }
        assert_eq!(milliseconds, RECORDING_SECONDS * 1000);
        assert_eq!(presses, RECORDING_PRESSES);
        Ok(())
    }

    #[test]
    fn exactly_one_game_must_have_a_save() -> Result<()> {
        let saves = tempfile::tempdir()?;
        let read = |saves: &Path| one_save::<GameId>(saves).and_then(|game| Save::read(&game));
        let error = |saves: &Path| read(saves).err().map(|error| error.to_string());
        let none = Some("0 games have saves, expected one".to_owned());
        assert_eq!(error(saves.path()), none);
        fs::create_dir(saves.path().join(".removed"))?;
        assert_eq!(
            error(saves.path()),
            none,
            "saves being deleted do not count"
        );
        let profile = saves.path().join(ProfileId::generate().to_string());
        fs::create_dir_all(profile.join("0".repeat(64)))?;
        assert!(error(saves.path()).is_some_and(|error| error.contains("holds no save")));
        let other = saves.path().join(ProfileId::generate().to_string());
        fs::create_dir_all(other.join("1".repeat(64)))?;
        assert_eq!(
            error(saves.path()).as_deref(),
            Some("2 games have saves, expected one")
        );
        assert!(read(&saves.path().join("missing")).is_err());

        let of_engine = profile.join(format!("{}{ENGINE_SUFFIX}", "0".repeat(64)));
        fs::create_dir(&of_engine)?;
        fs::create_dir(profile.join(format!("{}.other", "0".repeat(64))))?;
        assert_eq!(one_save::<GameOfEngine>(saves.path())?, of_engine);
        Ok(())
    }
}
