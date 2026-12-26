//! hearth-app-network: gives the network of one program its way out.
//!
//! A program of a recipe runs in a network of its own that leads nowhere
//! ([ADR 0083](../../../docs/adr/0083-the-network-of-a-program.md)). When its
//! recipe has `network`, the engine connects to the socket of this service.
//! `pasta` then joins the network of the engine to the console's, until the
//! connection ends.

use std::io::{self, Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::process::{Child, ChildStdout, Command, ExitCode, Stdio};

use anyhow::{Context as _, ensure};
use hearth_engine::unit::init_logging;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::retry_on_intr;
use rustix::net::sockopt::socket_peercred;
use rustix::process::Pid;

/// Where the program finds the console's resolver, as
/// `/usr/lib/hearth/program-resolv.conf` says: an address that no network uses.
const RESOLVER: &str = "169.254.1.1";

/// The console's resolver, systemd-resolved.
const CONSOLE_RESOLVER: &str = "127.0.0.53";

fn main() -> ExitCode {
    init_logging();
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> anyhow::Result<()> {
    // systemd gives the connection as standard input.
    let connection = io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .context("no connection")?;
    let engine = socket_peercred(&connection)
        .context("cannot tell which engine asks")?
        .pid;
    let mut pasta = join(engine)?;
    let mut output = pasta.stdout.take().context("pasta has no output")?;
    let carried = carry(connection.into(), &mut output);
    pasta.kill().context("cannot stop pasta")?;
    let status = pasta.wait().context("cannot wait for pasta")?;
    carried.with_context(|| format!("pasta ended with {status}"))
}

/// Starts to join the network of `engine` to the console's.
fn join(engine: Pid) -> anyhow::Result<Child> {
    Command::new("pasta")
        .args(["--foreground", "--quiet", "--config-net", "--no-netns-quit"])
        // It writes its process number once the network is ready.
        .args(["--pid", "/proc/self/fd/1"])
        // The program does not reach the loopback addresses of the console, and
        // what it listens on is offered to nobody.
        .args(["--no-map-gw", "--map-host-loopback", "none"])
        .args(["--map-guest-addr", "none"])
        .args(["--tcp-ports", "none", "--udp-ports", "none"])
        .args(["--tcp-ns", "none", "--udp-ns", "none"])
        .args(["--dns-forward", RESOLVER, "--dns-host", CONSOLE_RESOLVER])
        .arg(engine.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .context("cannot start pasta")
}

/// Tells the engine when its network is ready, then waits for its end.
fn carry(mut engine: UnixStream, pasta: &mut ChildStdout) -> anyhow::Result<()> {
    ensure!(
        first(&engine, pasta)? == Side::Pasta,
        "the engine left before its network was ready"
    );
    let mut number = [0; 32];
    let length = pasta.read(&mut number).context("cannot read pasta")?;
    ensure!(length > 0, "pasta failed");
    engine
        .write_all(b"1")
        .context("the engine left as its network was ready")?;
    ensure!(
        first(&engine, pasta)? == Side::Engine,
        "the program has no network any more"
    );
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Side {
    Engine,
    Pasta,
}

/// Which side speaks or ends first. The engine never speaks.
fn first(engine: &UnixStream, pasta: &ChildStdout) -> anyhow::Result<Side> {
    let mut sides = [
        PollFd::new(engine, PollFlags::IN),
        PollFd::new(pasta, PollFlags::IN),
    ];
    retry_on_intr(|| poll(&mut sides, None)).context("cannot wait for the engine and pasta")?;
    Ok(if sides[0].revents().is_empty() {
        Side::Pasta
    } else {
        Side::Engine
    })
}
