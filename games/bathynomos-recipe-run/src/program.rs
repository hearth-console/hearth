//! The program of a recipe, as a child process.

use std::fs;
use std::path::Path;
use std::process::{Child, Command};

use anyhow::Context as _;
use bathynomos_program::{Exit, Failure, child};
use bathynomos_recipe::{HOME, PROGRAM, Processor, Recipe};
use rustix::io::Errno;

use crate::layers::CACHE;

/// The variables of the engine that the program gets too. The others are the
/// engine's own, such as its sockets.
const INHERITED: [&str; 7] = [
    "BATHYNOMOS_HISTORY",
    "LANG",
    "LOGNAME",
    "PATH",
    "USER",
    "WAYLAND_DISPLAY",
    "XDG_RUNTIME_DIR",
];

pub fn read_recipe(path: &Path) -> anyhow::Result<Recipe> {
    let read = || {
        let recipe = Recipe::parse(&fs::read_to_string(path)?)?.on(Processor::HERE);
        recipe.context("its programs are not for the processor of this console")
    };
    read().with_context(|| format!("cannot read {}", path.display()))
}

/// Starts a program. When it cannot, what is installed is wrong, unless the
/// console lacks something.
pub fn spawn(process: &mut Command) -> Result<Child, Failure> {
    child::spawn(process).map_err(|error| Failure {
        status: match error.downcast_ref().and_then(Errno::from_io_error) {
            Some(Errno::NOENT | Errno::ACCESS) => Exit::CONTENT,
            _ => Exit::FAILURE,
        },
        error,
    })
}

/// The process of `command`, which runs in the directory of the program.
/// `None` for a command line without a program, which no recipe gives.
pub fn process(command: &bathynomos_recipe::Command) -> Option<Command> {
    let (program, arguments) = command.arguments.split_first()?;
    let mut process = Command::new(program);
    process
        .args(arguments)
        .current_dir(PROGRAM)
        .env_clear()
        .envs(
            INHERITED
                .iter()
                .filter_map(|&name| Some((name, std::env::var_os(name)?))),
        )
        .env("HOME", HOME)
        .env("XDG_CACHE_HOME", CACHE)
        // The sandbox has no udev to tell of the controllers; SDL (ADR 0032) and
        // gilrs, which BathynomOS's applications use, then follow /dev/input.
        .env("SDL_JOYSTICK_DISABLE_UDEV", "1")
        .env("GILRS_DISABLE_UDEV", "1")
        .envs(&command.environment);
    Some(process)
}
