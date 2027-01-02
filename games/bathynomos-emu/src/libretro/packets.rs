//! The link between the games of several consoles, through libretro's packet interface.
#![allow(unsafe_code)]

use std::ffi::CStr;

use super::core::{Core, poll_packets, send_packet};
use super::{Frontend, ffi};

/// What a console sent to this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    /// The number of the console that sent it.
    pub from: u16,
    pub data: Vec<u8>,
}

/// The functions of the core that link its console to others.
pub(super) struct PacketInterface {
    callbacks: ffi::NetpacketCallback,
    pub(super) receive: ffi::NetpacketReceiveFn,
    start: ffi::NetpacketStartFn,
    /// What the other console must speak too.
    protocol: String,
}

impl PacketInterface {
    /// The interface that the core declares; `None` when it lacks what a link takes.
    ///
    /// # Safety
    /// `protocol_version` is null or a NUL-terminated string.
    pub(super) unsafe fn from_raw(callbacks: ffi::NetpacketCallback) -> Option<PacketInterface> {
        if callbacks.protocol_version.is_null() {
            return None;
        }
        // SAFETY: guaranteed by the caller.
        let protocol = unsafe { CStr::from_ptr(callbacks.protocol_version) };
        Some(PacketInterface {
            callbacks,
            receive: callbacks.receive?,
            start: callbacks.start?,
            protocol: protocol.to_str().ok()?.to_owned(),
        })
    }
}

// SAFETY, for every call below: the core gave the functions for as long as it is loaded, and
// `Core` has its game loaded; they are called on the thread that runs the core.
impl Core {
    /// What the core of another console must speak too for their games to be linked; `None` when
    /// this one links none.
    pub fn link_protocol(&self) -> Option<&str> {
        let interface = self.library.environment.packets.as_ref()?;
        Some(&interface.protocol)
    }

    /// Links the game to that of another console, through the packets of `frontend`. The two
    /// consoles have the numbers 0 and 1, of which `number` is this one's. Whether the core does.
    pub fn link(&mut self, number: u16, frontend: &mut dyn Frontend) -> bool {
        self.unlink(frontend);
        let Some(interface) = &self.library.environment.packets else {
            return false;
        };
        let (start, connected) = (interface.start, interface.callbacks.connected);
        self.linked_as = Some(number);
        // The console numbered 0 is told of the other one apart.
        let accepted = self.library.call(Some(frontend), || unsafe {
            start(number, send_packet, poll_packets);
            number != 0 || connected.is_none_or(|connected| connected(1))
        });
        if !accepted {
            self.unlink(frontend);
        }
        accepted
    }

    /// Ends the link, as a cable pulled out does.
    pub fn unlink(&mut self, frontend: &mut dyn Frontend) {
        self.stop_link(Some(frontend));
    }

    pub(super) fn stop_link<'s>(&'s mut self, frontend: Option<&'s mut (dyn Frontend + 's)>) {
        let (Some(number), Some(interface)) =
            (self.linked_as.take(), &self.library.environment.packets)
        else {
            return;
        };
        let callbacks = interface.callbacks;
        self.library.call(frontend, || unsafe {
            if let Some(disconnected) = callbacks.disconnected.filter(|_| number == 0) {
                disconnected(1);
            }
            if let Some(stop) = callbacks.stop {
                stop();
            }
        });
    }

    /// Gives the core the packets that have come, between two frames: the game may run on with
    /// them.
    pub fn receive_packets(&mut self, frontend: &mut dyn Frontend) -> anyhow::Result<()> {
        if self.linked_as.is_none() {
            return Ok(());
        }
        self.library.enter_hardware()?;
        self.library
            .call(Some(frontend), || unsafe { poll_packets() });
        self.library.leave_hardware().map(drop)
    }

    /// Lets a linked core send what it does once a frame.
    pub(super) fn poll_link(&mut self, frontend: &mut dyn Frontend) {
        if self.linked_as.is_some()
            && let Some(interface) = &self.library.environment.packets
            && let Some(poll) = interface.callbacks.poll
        {
            self.library.call(Some(frontend), || unsafe { poll() });
        }
    }
}
