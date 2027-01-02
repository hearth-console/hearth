//! A game linked to one of another console, which the test plays, over the socket of
//! `protocols/game-link.md`.

use std::os::fd::{AsFd as _, OwnedFd};
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, ensure};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType, recv, send, socketpair,
};

use crate::support::harness::{GameHost as _, Session, wait_until};
use crate::test_core::{self, TestGames as _};
use crate::{SAVE_FRAME, SERIAL, frame_count, saved_frame};

const DATA: u8 = 0;
const PAUSED: u8 = 1;
const RESUMED: u8 = 2;
const RELIABLE: u8 = 1;
const EVERYONE: u8 = 0xFF;

/// Longer than any frame, and than what a busy machine adds to it.
const PATIENCE: Timespec = Timespec {
    tv_sec: 5,
    tv_nsec: 0,
};

/// The other console.
struct Other(OwnedFd);

impl Other {
    /// With the socket for the game.
    fn new() -> anyhow::Result<(Other, OwnedFd)> {
        let (own, game) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        Ok((Other(own), game))
    }

    fn tell(&self, packet: &[u8]) -> anyhow::Result<()> {
        send(&self.0, packet, SendFlags::empty())?;
        Ok(())
    }

    /// The next packet of the game.
    fn hear(&self) -> anyhow::Result<Vec<u8>> {
        let ready = poll(&mut [PollFd::new(&self.0, PollFlags::IN)], Some(&PATIENCE))?;
        ensure!(ready == 1, "the game sent nothing");
        let mut buffer = vec![0; 1024];
        let (len, _) = recv(&self.0, &mut buffer[..], RecvFlags::empty())?;
        buffer.truncate(len);
        Ok(buffer)
    }

    fn is_silent(&self) -> anyhow::Result<bool> {
        Ok(poll(
            &mut [PollFd::new(&self.0, PollFlags::IN)],
            Some(&Timespec::default()),
        )? == 0)
    }

    /// The next frame number of the game.
    fn hear_frame(&self) -> anyhow::Result<u32> {
        let packet = self.hear()?;
        let (header, frame) = packet.split_at_checked(4).context("no header")?;
        ensure!(header == [DATA, RELIABLE, 0, 1], "{packet:?}");
        Ok(u32::from_le_bytes(frame.try_into()?))
    }
}

#[test]
fn linked_games_exchange_packets_until_one_leaves() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let game = session.launch()?;
    let client = game.connect()?;
    ensure!(client.link_protocol()? == test_core::PROTOCOL);
    ensure!(client.link_state()?.is_empty());

    let (other, socket) = Other::new()?;
    ensure!(client.link(socket.as_fd(), 2).is_err());
    ensure!(client.link(socket.as_fd(), 1)?);
    drop(socket);
    ensure!(client.link_state()? == "linked");
    other.tell(&[DATA, RELIABLE, 0, 1, 1, 2, 3])?;
    ensure!(other.hear()? == [DATA, RELIABLE, 1, 0, 3, 2, 1]);
    other.tell(&[DATA, 0, 0, EVERYONE, 4, 5])?;
    ensure!(other.hear()? == [DATA, RELIABLE, 1, 0, 5, 4]);

    drop(other);
    wait_until(
        || client.link_state().is_ok_and(|state| state.is_empty()),
        "the end of the link",
    )?;
    let log = game.log();
    ensure!(log.contains("linked as 1\n") && log.contains("link over\n"));
    ensure!(!log.contains("joined"), "only the console 0 is joined");
    let first = frame_count(&session.capture()?);
    session.capture_until(|frame| frame_count(frame) > first + 30)?;

    let (other, socket) = Other::new()?;
    ensure!(client.link(socket.as_fd(), 0)?, "a second link");
    other.tell(&[DATA, RELIABLE, 1, 0, 6, 7])?;
    ensure!(other.hear()? == [DATA, RELIABLE, 0, 1, 7, 6]);
    ensure!(game.log().contains("linked as 0\nconsole 1 joined\n"));
    Ok(())
}

#[test]
fn linked_games_pause_together() -> anyhow::Result<()> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let session = Session::start()?;
    let game = session.launch_with(test_core::SEEKER_CONTENT)?;
    let client = game.connect()?;
    let (other, socket) = Other::new()?;
    ensure!(client.link(socket.as_fd(), 0)?);
    drop(socket);

    let saves = session.save_dir()?;
    while other.hear_frame()? <= SAVE_FRAME + 10 {}
    ensure!(saved_frame(&saves).is_none(), "the save came too soon");
    let first = other.hear_frame()?;
    let mut last = other.hear_frame()?;
    ensure!(last == first + 1);

    other.tell(&[PAUSED, RELIABLE, 1, EVERYONE])?;
    wait_until(
        || client.link_state().is_ok_and(|state| state == "held"),
        "the stop beside the other console",
    )?;
    ensure!(client.state()? == "running", "only the other one is paused");
    while !other.is_silent()? {
        last = other.hear_frame()?;
    }
    ensure!(
        saved_frame(&saves).is_some(),
        "no save when the game stopped"
    );
    let recording = session.audio().record(&session.dir().join("held.wav"))?;
    thread::sleep(Duration::from_millis(500));
    let (silence_start, silence_end) = recording
        .stop()?
        .longest_silence(Duration::from_millis(10), 0.001)
        .context("sound without the other console")?;
    ensure!(silence_end - silence_start > Duration::from_millis(200));
    ensure!(other.is_silent()?, "the game went on without the other one");

    // This console pauses and resumes meanwhile, which starts nothing.
    client.pause()?;
    ensure!(other.hear()? == [PAUSED, RELIABLE, 0, EVERYONE]);
    client.resume()?;
    ensure!(other.hear()? == [RESUMED, RELIABLE, 0, EVERYONE]);
    thread::sleep(Duration::from_millis(300));
    ensure!(other.is_silent()?, "the game went on without the other one");

    other.tell(&[RESUMED, RELIABLE, 1, EVERYONE])?;
    ensure!(other.hear_frame()? == last + 1);
    ensure!(client.link_state()? == "linked");

    // What comes during a pause waits for its end.
    client.pause()?;
    while other.hear()? != [PAUSED, RELIABLE, 0, EVERYONE] {}
    other.tell(&[DATA, RELIABLE, 1, 0, 1, 2])?;
    thread::sleep(Duration::from_millis(300));
    ensure!(other.is_silent()?, "the game went on in its pause");
    client.resume()?;
    ensure!(other.hear()? == [RESUMED, RELIABLE, 0, EVERYONE]);
    while other.hear()? != [DATA, RELIABLE, 0, 1, 2, 1] {}

    // The other console pauses during a pause of this one.
    client.pause()?;
    while other.hear()? != [PAUSED, RELIABLE, 0, EVERYONE] {}
    other.tell(&[PAUSED, RELIABLE, 1, EVERYONE])?;
    client.resume()?;
    ensure!(client.link_state()? == "held");
    ensure!(other.hear()? == [RESUMED, RELIABLE, 0, EVERYONE]);
    thread::sleep(Duration::from_millis(300));
    ensure!(other.is_silent()?, "the game went on without the other one");

    // A console that leaves while it is paused holds nobody.
    drop(other);
    let paused = frame_count(&session.capture()?);
    session.capture_until(|frame| frame_count(frame) > paused + 30)?;
    ensure!(client.link_state()?.is_empty());
    Ok(())
}
