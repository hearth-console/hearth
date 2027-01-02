//! Test support: the service manager of the player's session, as the supervisor of games sees
//! it, and logind, for its inhibitors.
//!
//! The manager has one unit at a time, as the shell starts them. No process runs in it: the
//! manager itself serves the control interface of its engine (`protocols/engine-manifest.md`).
//! A test says which requests fail and when the game ends.

mod engine;
mod logind;
mod manager;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_io::block_on;
use zbus::Connection;
use zbus::connection::Builder;

pub use engine::Settings;
pub use logind::FakeLogind;
pub use manager::{Request, Start};

use manager::{Manager, State};

/// `org.freedesktop.systemd1` on a bus, until it is dropped.
pub struct FakeSystemd {
    bus: Connection,
    state: Arc<Mutex<State>>,
}

impl FakeSystemd {
    /// Starts it on the bus at `address`, for units whose runtime directories are in
    /// `runtime_dir`.
    pub fn start(address: &str, runtime_dir: &Path) -> zbus::Result<Self> {
        let state = Arc::new(Mutex::new(State::new(runtime_dir)));
        let bus = Builder::address(address)
            .serve_at(manager::PATH, Manager(Arc::clone(&state)))
            .name(manager::NAME)
            .build();
        let bus = block_on(bus)?;
        Ok(Self { bus, state })
    }

    /// What the units started from now on do.
    pub fn starts(&self, start: Start) {
        locked(&self.state).start = start;
    }

    /// Has `request` fail from now on, or no longer.
    pub fn refuse(&self, request: Request, refused: bool) {
        let refusals = &mut locked(&self.state).refused;
        if refused {
            refusals.insert(request);
        } else {
            refusals.remove(&request);
        }
    }

    /// Has the units that are told to stop write their save until [`Self::end`].
    pub fn hold_stops(&self) {
        locked(&self.state).holds_stops = true;
    }

    /// The name of the unit that is loaded.
    pub fn unit(&self) -> Option<String> {
        Some(self.loaded()?.name().to_owned())
    }

    /// Whether the unit has processes.
    pub fn runs(&self) -> bool {
        self.loaded().is_some_and(|unit| unit.runs())
    }

    pub fn is_frozen(&self) -> bool {
        self.loaded().is_some_and(|unit| unit.is_frozen())
    }

    /// Whether the engine has the game paused, frozen or not.
    pub fn is_paused(&self) -> bool {
        self.loaded().is_some_and(|unit| unit.engine().is_paused())
    }

    /// The main process of the unit says that it is stopping.
    pub fn begin_to_end(&self) -> zbus::Result<()> {
        self.with_unit(async |unit| unit.stopping(&self.bus).await)
    }

    /// The main process of the unit exits with `status`.
    pub fn end(&self, status: i32) -> zbus::Result<()> {
        self.with_unit(async |unit| unit.exited(&self.bus, status).await)
    }

    /// Another than the shell ends the processes of the unit with `signal`.
    pub fn kill(&self, signal: i32) -> zbus::Result<()> {
        self.with_unit(async |unit| unit.killed(&self.bus, signal).await)
    }

    /// The state of the unit cannot be read any more, though it runs on.
    pub fn lose(&self) -> zbus::Result<()> {
        self.with_unit(async |unit| unit.lose(&self.bus).await)
    }

    /// The engine cannot write the save from now on, for the reason `error` of its `SaveError`
    /// property; empty when it can. One that is frozen tells it once it goes on.
    pub fn fail_saves(&self, error: &str) -> zbus::Result<()> {
        self.with_unit(async |unit| unit.engine().fail_saves(error).await)
    }

    /// The settings that the engine took since it started.
    pub fn settings(&self) -> Settings {
        let unit = self.loaded();
        unit.map(|unit| unit.engine().settings())
            .unwrap_or_default()
    }

    fn loaded(&self) -> Option<manager::Unit> {
        locked(&self.state).unit.clone()
    }

    fn with_unit(
        &self,
        act: impl AsyncFnOnce(manager::Unit) -> zbus::Result<()>,
    ) -> zbus::Result<()> {
        let unit = self
            .loaded()
            .ok_or_else(|| zbus::Error::Failure("no unit is loaded".into()))?;
        block_on(act(unit))
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
