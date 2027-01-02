//! bathynomos-native: BathynomOS's engine for native games and apps.
//!
//! One process runs the program of one recipe
//! ([ADR 0041](../../../docs/adr/0041-recipes.md)), over layers that keep what
//! each player's program writes apart from its files. It waits until no
//! process of the program is left, and serves `org.bathynomos.Game1` on a
//! peer-to-peer D-Bus socket. The windows, the sound and the controllers are
//! the program's own.

mod app;
mod compositor;
mod link;
mod preparation;

use std::path::PathBuf;
use std::process::ExitCode;

use bathynomos_engine::unit::init_logging;
use bathynomos_program::{Exit, exit_code};
use bathynomos_recipe_run::Settings;
use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run a program, as the main process of its unit.
    Run(Run),
    /// Have a program prepare the player's files, as the main process of an
    /// installation unit.
    Prepare(Prepare),
}

#[derive(Debug, Args)]
pub struct Prepare {
    /// Directory of what was installed, whose `setup/` receives what the
    /// program writes.
    #[arg(long, value_name = "DIR")]
    content_dir: PathBuf,

    /// The recipe of the program, in that directory.
    recipe: PathBuf,
}

#[derive(Debug, Args)]
pub struct Run {
    /// Directory of what the program writes for the player, owned by the
    /// engine.
    #[arg(long, value_name = "DIR")]
    save_dir: PathBuf,

    /// Directory of what was installed.
    #[arg(long, value_name = "DIR")]
    content_dir: PathBuf,

    #[command(flatten)]
    settings: Settings,

    /// The recipe of the program, in the directory of what was installed.
    recipe: PathBuf,
}

fn main() -> ExitCode {
    init_logging();
    exit_code(match Cli::parse().command {
        Command::Run(run) => app::run(&run).map(Exit::status),
        Command::Prepare(prepare) => preparation::run(&prepare),
    })
}
