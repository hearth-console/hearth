//! The link of the game to that of another console, over the socket that the shell gives
//! (`protocols/game-link.md`).

use std::io;
use std::os::fd::OwnedFd;

use rustix::io::Errno;
use rustix::net::{RecvFlags, SendFlags, recv, send};

use crate::libretro::Packet;

/// Kind, flags, the number of the console that sends and that of the one it sends to.
const HEADER: usize = 4;
const MAX_DATA: usize = 64 * 1024;

const DATA: u8 = 0;
const PAUSED: u8 = 1;
const RESUMED: u8 = 2;

/// The packet must arrive, in the order of the others.
const RELIABLE: u8 = 1;
/// The number that stands for every other console.
const EVERYONE: u8 = 0xFF;

#[derive(Debug)]
pub struct Link {
    socket: OwnedFd,
    /// The number of this console: 0 or 1.
    number: u8,
    buffer: Box<[u8]>,
    held: bool,
    over: bool,
}

impl Link {
    pub fn new(socket: OwnedFd, number: u8) -> Link {
        Link {
            socket,
            number,
            buffer: vec![0; HEADER + MAX_DATA].into_boxed_slice(),
            held: false,
            over: false,
        }
    }

    /// What is readable when a packet has come or the link is over.
    pub fn socket(&self) -> io::Result<OwnedFd> {
        self.socket.try_clone()
    }

    /// Whether the game of the other console is paused, and this one waits for it.
    pub fn is_held(&self) -> bool {
        self.held && !self.over
    }

    /// Whether the other console left, or can no longer be followed.
    pub fn is_over(&self) -> bool {
        self.over
    }

    pub fn tell_paused(&mut self, paused: bool) {
        let kind = if paused { PAUSED } else { RESUMED };
        self.write(kind, RELIABLE, EVERYONE, &[]);
    }

    /// Sends a packet of the core to the console `to`, or to every one.
    pub fn send(&mut self, to: u16, packet: &[u8], reliable: bool) {
        if packet.len() > MAX_DATA {
            tracing::warn!(
                len = packet.len(),
                "the core sends a packet that is too large"
            );
            return;
        }
        let flags = if reliable { RELIABLE } else { 0 };
        let to = u8::try_from(to).unwrap_or(EVERYONE);
        self.write(DATA, flags, to, packet);
    }

    fn write(&mut self, kind: u8, flags: u8, to: u8, data: &[u8]) {
        if self.over {
            return;
        }
        let packet = [&[kind, flags, self.number, to], data].concat();
        match send(
            &self.socket,
            &packet,
            SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
        ) {
            Ok(_) => {}
            Err(Errno::AGAIN) if flags & RELIABLE == 0 => {}
            Err(error) => self.end(&error),
        }
    }

    /// The next packet for the core, if one has come. There is none beyond the pause of the other
    /// console until this is called again.
    pub fn next(&mut self) -> Option<Packet> {
        while !self.over {
            let flags = RecvFlags::DONTWAIT | RecvFlags::TRUNC;
            let len = match recv(&self.socket, &mut self.buffer[..], flags) {
                // The size of the whole message, also of one that does not fit.
                Ok((_, len)) => len,
                Err(Errno::INTR) => continue,
                Err(Errno::AGAIN) => return None,
                Err(error) => {
                    self.end(&error);
                    return None;
                }
            };
            if len == 0 {
                tracing::info!("the other console left");
                self.over = true;
                return None;
            }
            let Some((&[kind, _, from, to], data)) = self
                .buffer
                .get(..len)
                .and_then(|packet| packet.split_first_chunk::<HEADER>())
            else {
                self.end(&"a packet without a header, or too large");
                return None;
            };
            if from != 1 - self.number || ![self.number, EVERYONE].contains(&to) {
                self.end(&"a packet between other consoles");
                return None;
            }
            match (kind, self.held) {
                (DATA, false) => {
                    return Some(Packet {
                        from: from.into(),
                        data: data.to_vec(),
                    });
                }
                // The game stops first, and what follows is read then.
                (PAUSED, false) => {
                    self.held = true;
                    return None;
                }
                (RESUMED, true) => self.held = false,
                _ => self.end(&"a packet that has no place here"),
            }
        }
        None
    }

    fn end(&mut self, error: &dyn std::fmt::Display) {
        tracing::warn!(%error, "the link to the other console ends");
        self.over = true;
    }
}

#[cfg(test)]
mod tests {
    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};

    use super::*;

    fn pair() -> io::Result<(Link, Link)> {
        let (one, other) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        Ok((Link::new(one, 0), Link::new(other, 1)))
    }

    fn from(from: u16, data: &[u8]) -> Option<Packet> {
        Some(Packet {
            from,
            data: data.to_vec(),
        })
    }

    #[test]
    fn packets_arrive_whole_and_in_order() -> io::Result<()> {
        let (mut one, mut other) = pair()?;
        let large = vec![7; MAX_DATA];
        one.send(1, b"first", true);
        one.send(0xFFFF, &large, false);
        other.send(0, b"back", true);
        assert_eq!(other.next(), from(0, b"first"));
        assert_eq!(other.next(), from(0, &large));
        assert_eq!(other.next(), None);
        assert_eq!(one.next(), from(1, b"back"));
        Ok(())
    }

    #[test]
    fn a_console_waits_while_the_other_is_paused() -> io::Result<()> {
        let (mut one, mut other) = pair()?;
        one.send(1, b"before", true);
        one.tell_paused(true);
        assert_eq!(other.next(), from(0, b"before"));
        assert_eq!(other.next(), None);
        assert!(other.is_held());
        one.tell_paused(false);
        assert_eq!(other.next(), None);
        assert!(!other.is_held());
        Ok(())
    }

    #[test]
    fn a_console_that_leaves_ends_the_link_and_what_it_held() -> io::Result<()> {
        let (mut one, mut other) = pair()?;
        one.tell_paused(true);
        drop(one);
        assert_eq!(other.next(), None);
        assert!(other.is_held());
        assert_eq!(other.next(), None);
        assert!(other.is_over() && !other.is_held());
        Ok(())
    }

    #[test]
    fn a_link_that_cannot_keep_its_promise_is_over() -> io::Result<()> {
        let (mut one, _other) = pair()?;
        for _ in 0..1000 {
            one.send(1, &[0; 1024], false);
        }
        assert!(!one.is_over(), "a packet that may be lost ended the link");
        one.send(1, &[0; 1024], true);
        assert!(one.is_over());
        Ok(())
    }

    #[test]
    fn what_is_not_a_packet_ends_the_link() -> io::Result<()> {
        let too_large = vec![0; HEADER + MAX_DATA + 1];
        for bytes in [
            &[DATA][..],
            &[9, 0, 0, EVERYONE],
            &[DATA, 0, 1, 1],
            &[DATA, 0, 0, 2],
            &[RESUMED, RELIABLE, 0, EVERYONE],
            &too_large,
        ] {
            let (one, mut other) = pair()?;
            send(&one.socket, bytes, SendFlags::empty())?;
            assert_eq!(other.next(), None);
            assert!(other.is_over(), "{:?}", &bytes[..bytes.len().min(HEADER)]);
        }
        Ok(())
    }

    #[test]
    fn a_console_that_is_paused_sends_nothing() -> io::Result<()> {
        let (mut one, mut other) = pair()?;
        one.tell_paused(true);
        one.send(1, b"more", true);
        assert_eq!(other.next(), None);
        assert!(!other.is_over());
        assert_eq!(other.next(), None);
        assert!(other.is_over());
        Ok(())
    }
}
