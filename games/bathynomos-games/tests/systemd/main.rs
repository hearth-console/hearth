//! Game units under a real systemd user manager.
//!
//! Not part of `cargo test`: it needs a user service manager with cgroup delegation and
//! unprivileged user namespaces, and runs from a path a sandboxed unit can execute (outside
//! `/home`, `/tmp`, `/var` and `/run`). CI runs `level2`, which serves a stand-in for the compositor's security context
//! manager; the VM scenario runs `run` against the real compositor. Both take a directory
//! standing for the player data, inside which the run keeps its content and saves.
//!
//! Each check logs `check=<name> result=pass|fail|blocked[ detail=<text>]`, then the run logs
//! `done passed=<n> failed=<n> blocked=<n>`.

mod engine;
mod installer;
mod runner;
mod server;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use bathynomos_test_compositor as compositor;
use clap::{Parser, Subcommand};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Mode,
}

#[derive(Subcommand)]
enum Mode {
    /// Serves a stand-in security context manager, then runs the checks against it.
    Level2 {
        /// Stands for `/var/lib/bathynomos`: an existing directory, writable by the user, outside
        /// `/home`, `/tmp`, `/var/tmp` and `/run`, which the sandbox replaces. It may lie in
        /// the rest of `/var`, which the sandbox empties: a game's own files are bound back.
        player_data: PathBuf,
    },
    /// Runs the checks against the compositor named by `WAYLAND_DISPLAY`.
    Run {
        /// As for `level2`.
        player_data: PathBuf,
        #[command(flatten)]
        windows: Option<runner::WindowsPrograms>,
    },
    /// Starts one probe game and exits without stopping it, as a crashing shell would.
    StartAndLeave {
        /// As for `level2`.
        player_data: PathBuf,
        /// Directory of the run's content and saves, inside `player_data`.
        root: PathBuf,
        /// Probe engine options, passed through.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        options: Vec<String>,
    },
    /// The probe engine, run by game units.
    Engine(engine::Options),
    /// The probe engine, run by installation units.
    Install(installer::Options),
    /// A child of the probe engine that ignores SIGTERM.
    StubbornChild,
}

fn main() -> ExitCode {
    let outcome = match Cli::parse().command {
        Mode::Level2 { player_data } => level2(&player_data),
        Mode::Run {
            player_data,
            windows,
        } => runner::run(player_data, windows.as_ref()),
        Mode::StartAndLeave {
            player_data,
            root,
            options,
        } => runner::start_and_leave(player_data, root, options),
        Mode::Engine(options) => engine::run(options).map(|()| true),
        Mode::Install(options) => installer::run(&options).map(|()| true),
        Mode::StubbornChild => engine::stubborn_child().map(|()| true),
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            println!("error detail={error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Socket name of the stand-in compositor, under `$XDG_RUNTIME_DIR`.
const LEVEL2_DISPLAY: &str = "wayland-bathynomos-level2";

fn level2(player_data: &std::path::Path) -> anyhow::Result<bool> {
    let runtime_dir = PathBuf::from(
        std::env::var_os("XDG_RUNTIME_DIR")
            .ok_or_else(|| anyhow::anyhow!("XDG_RUNTIME_DIR unset"))?,
    );
    let socket = runtime_dir.join(LEVEL2_DISPLAY);
    let contexts = compositor::spawn(&socket)?;
    let passed = Command::new(std::env::current_exe()?)
        .arg("run")
        .arg(player_data)
        .env("WAYLAND_DISPLAY", &socket)
        .status()?
        .success();

    let contexts = contexts
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let malformed: Vec<_> = contexts
        .iter()
        .filter(|context| {
            let instance = context.instance_id.as_deref().unwrap_or_default();
            // An installer that the player answers has a pointer.
            let sandbox_engine = if instance.starts_with("bathynomos-install-") {
                "org.bathynomos.pointer"
            } else {
                "org.bathynomos"
            };
            !context.committed
                || !context.closed
                || context.sandbox_engine.as_deref() != Some(sandbox_engine)
                || !context
                    .app_id
                    .as_deref()
                    .is_some_and(|id| runner::ENGINE_IDS.contains(&id))
                || !(instance.starts_with("bathynomos-game-")
                    || instance.starts_with("bathynomos-install-"))
                || !instance.ends_with(".service")
        })
        .collect();
    let contexts_valid = !contexts.is_empty() && malformed.is_empty();
    if contexts_valid {
        println!("check=security-contexts result=pass");
    } else {
        println!(
            "check=security-contexts result=fail detail={} contexts, malformed: {malformed:?}",
            contexts.len()
        );
    }
    Ok(passed && contexts_valid)
}
