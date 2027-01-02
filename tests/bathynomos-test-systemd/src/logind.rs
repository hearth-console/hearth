//! `org.freedesktop.login1`, for what holds back sleep and shutdown.

use std::io::{ErrorKind, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use async_io::block_on;
use zbus::Connection;
use zbus::connection::Builder;

use crate::locked;

const NAME: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";

/// logind on a bus, until it is dropped.
pub struct FakeLogind {
    _bus: Connection,
    inhibitors: Inhibitors,
}

/// The other end of each inhibitor that delays both.
type Inhibitors = Arc<Mutex<Vec<UnixStream>>>;

impl FakeLogind {
    /// Starts it on the bus at `address`.
    pub fn start(address: &str) -> zbus::Result<Self> {
        let inhibitors = Inhibitors::default();
        let bus = Builder::address(address)
            .serve_at(PATH, Manager(Arc::clone(&inhibitors)))
            .name(NAME)
            .build();
        Ok(Self {
            _bus: block_on(bus)?,
            inhibitors,
        })
    }

    /// How many inhibitors delay sleep and shutdown.
    pub fn inhibitors(&self) -> usize {
        let mut inhibitors = locked(&self.inhibitors);
        inhibitors.retain_mut(|inhibitor| {
            let read = inhibitor.read(&mut [0]);
            read.is_err_and(|error| error.kind() == ErrorKind::WouldBlock)
        });
        inhibitors.len()
    }
}

struct Manager(Inhibitors);

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn inhibit(
        &self,
        what: &str,
        _who: &str,
        _why: &str,
        mode: &str,
    ) -> zbus::fdo::Result<zbus::OwnedFd> {
        let failed = |error: std::io::Error| zbus::fdo::Error::IOError(error.to_string());
        let (held, given) = UnixStream::pair().map_err(failed)?;
        held.set_nonblocking(true).map_err(failed)?;
        if (what, mode) == ("sleep:shutdown", "delay") {
            locked(&self.0).push(held);
        }
        Ok(OwnedFd::from(given).into())
    }
}
