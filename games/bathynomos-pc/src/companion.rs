//! The program that a recipe runs beside its game, such as the server the game
//! plays on ([ADR 0114](../../../docs/adr/0114-windows-games-from-recipes.md)).

use std::process::Stdio;
use std::thread;
use std::time::Duration;

use anyhow::Context as _;
use bathynomos_program::{Exit, Failure, StatusContext as _};
use bathynomos_recipe::Command;
use bathynomos_recipe_run::{each_line, process, spawn};
use calloop::channel::{Channel, channel};
use rustix::process::{Pid, Signal, kill_process};

/// What it says once the game may start.
const READY: &str = "ready";

/// A companion that runs.
#[derive(Debug)]
pub struct Companion(Pid);

impl Companion {
    /// Time it has until the game may start, and after the game to write what it
    /// keeps.
    pub const START_TIMEOUT: Duration = Duration::from_secs(60);
    pub const STOP_TIMEOUT: Duration = Duration::from_secs(15);

    /// Starts `command`. The channel tells when the companion is ready.
    pub fn start(command: &Command) -> Result<(Companion, Channel<()>), Failure> {
        let (reader, writer) = std::io::pipe().status(Exit::FAILURE)?;
        let mut process = process(command)
            .context("the companion starts nothing")
            .status(Exit::CONTENT)?;
        process.stdin(Stdio::null()).stdout(writer);
        let child = spawn(&mut process)?;
        let (ready, told) = channel();
        thread::spawn(move || {
            each_line(reader, |line| match line.as_str() {
                // The engine may be ending, and listen no more.
                READY => drop(ready.send(())),
                _ => tracing::info!("{line}"),
            });
        });
        let pid = Pid::from_child(&child);
        Ok((Companion(pid), told))
    }

    pub fn is(&self, pid: Pid) -> bool {
        self.0 == pid
    }

    /// Tells it to end. What it started in turn is for it to end.
    pub fn stop(&self) -> anyhow::Result<()> {
        kill_process(self.0, Signal::TERM).context("cannot tell the companion to end")
    }
}
