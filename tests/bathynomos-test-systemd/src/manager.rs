//! `org.freedesktop.systemd1`: its manager and the object of a unit.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use zbus::fdo::Properties;
use zbus::names::InterfaceName;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, ObjectPath, ObjectServer, OwnedObjectPath, OwnedVariant};

use crate::engine::Engine;
use crate::locked;

pub const NAME: &str = "org.freedesktop.systemd1";
pub const PATH: &str = "/org/freedesktop/systemd1";

/// `CLD_EXITED` and `CLD_KILLED`, in `ExecMainCode`.
const EXITED: i32 = 1;
const KILLED: i32 = 2;

/// What a unit does once it is started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    /// Its engine is ready at once.
    Ready,
    /// Its engine never is.
    Loading,
    /// Its engine exits with this status before it is ready.
    Exits(i32),
}

/// What the manager can refuse.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Request {
    Stop,
    Freeze,
    Thaw,
}

pub struct State {
    runtime_dir: PathBuf,
    jobs: u32,
    pub start: Start,
    pub refused: HashSet<Request>,
    pub holds_stops: bool,
    /// Until it has ended and nothing refers to it.
    pub unit: Option<Unit>,
}

impl State {
    pub fn new(runtime_dir: &Path) -> Self {
        Self {
            runtime_dir: runtime_dir.to_owned(),
            jobs: 0,
            start: Start::Ready,
            refused: HashSet::new(),
            holds_stops: false,
            unit: None,
        }
    }

    fn next_job(&mut self) -> zbus::Result<(u32, OwnedObjectPath)> {
        self.jobs += 1;
        let path = ObjectPath::try_from(format!("{PATH}/job/{}", self.jobs))?;
        Ok((self.jobs, path.into()))
    }
}

/// One entry of `ListUnitsByPatterns`.
type UnitEntry = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

type Settings = Vec<(String, OwnedVariant)>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.systemd1")]
enum Refusal {
    #[zbus(error)]
    Bus(zbus::Error),
    NoSuchUnit(String),
    UnitExists(String),
    UnitInactive(String),
    BadUnitSetting(String),
}

pub struct Manager(pub Arc<Mutex<State>>);

impl Manager {
    fn unit(&self, name: &str) -> Result<Unit, Refusal> {
        let unit = locked(&self.0).unit.clone();
        unit.filter(|unit| unit.name() == name)
            .ok_or_else(|| Refusal::NoSuchUnit(format!("Unit {name} not loaded.")))
    }

    fn allow(&self, request: Request) -> Result<(), Refusal> {
        if locked(&self.0).refused.contains(&request) {
            return Err(zbus::Error::Failure(format!("{request:?} refused")).into());
        }
        Ok(())
    }
}

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl Manager {
    fn subscribe(&self) {}

    async fn start_transient_unit(
        &self,
        name: String,
        _mode: String,
        properties: Settings,
        _aux: Vec<(String, Settings)>,
        #[zbus(object_server)] server: &ObjectServer,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<OwnedObjectPath, Refusal> {
        let environment = properties
            .into_iter()
            .find_map(|(property, value)| (property == "Environment").then_some(value))
            .and_then(|value| Vec::<String>::try_from(value).ok())
            .ok_or_else(|| Refusal::BadUnitSetting("Environment".into()))?;
        let (unit, start, (id, job), runtime_dir) = {
            let mut state = locked(&self.0);
            if state.unit.is_some() {
                return Err(Refusal::UnitExists(name));
            }
            let job = state.next_job()?;
            let unit = Unit::new(&name, environment, Arc::clone(&self.0))?;
            (unit, state.start, job, state.runtime_dir.join(&name))
        };
        server.at(unit.path(), unit.clone()).await?;
        server.at(unit.path(), Service(unit.clone())).await?;
        locked(&self.0).unit = Some(unit.clone());
        let result = match start {
            Start::Loading => return Ok(job),
            Start::Ready => {
                let listening = fs::create_dir(&runtime_dir)
                    .and_then(|()| unit.0.engine.listen(&runtime_dir.join("game.sock")));
                listening.map_err(zbus::Error::from)?;
                unit.become_state(emitter.connection(), "active").await?;
                "done"
            }
            Start::Exits(status) => {
                unit.exited(emitter.connection(), status).await?;
                "failed"
            }
        };
        Self::job_removed(&emitter, id, job.clone(), &name, result).await?;
        Ok(job)
    }

    async fn stop_unit(
        &self,
        name: String,
        _mode: String,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<OwnedObjectPath, Refusal> {
        let unit = self.unit(&name)?;
        self.allow(Request::Stop)?;
        let ((_, job), is_held) = {
            let mut state = locked(&self.0);
            (state.next_job()?, state.holds_stops)
        };
        if unit.runs() {
            unit.stopping(bus).await?;
            // One that is frozen does not even get the signal.
            if !is_held && !unit.is_frozen() {
                unit.exited(bus, 0).await?;
            }
        }
        Ok(job)
    }

    async fn kill_unit(
        &self,
        name: String,
        _whom: String,
        signal: i32,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refusal> {
        Ok(self.unit(&name)?.killed(bus, signal).await?)
    }

    async fn freeze_unit(
        &self,
        name: String,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refusal> {
        let unit = self.unit(&name)?;
        self.allow(Request::Freeze)?;
        if !unit.is_active() {
            return Err(Refusal::UnitInactive(name));
        }
        Ok(unit.set_frozen(bus, true).await?)
    }

    async fn thaw_unit(
        &self,
        name: String,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refusal> {
        let unit = self.unit(&name)?;
        self.allow(Request::Thaw)?;
        Ok(unit.set_frozen(bus, false).await?)
    }

    fn reset_failed_unit(&self, name: &str) -> Result<(), Refusal> {
        let unit = self.unit(name)?;
        let mut facts = locked(&unit.0.facts);
        if facts.active == "failed" {
            facts.active = "inactive";
        }
        Ok(())
    }

    fn load_unit(&self, name: &str) -> Result<OwnedObjectPath, Refusal> {
        Ok(self.unit(name)?.path().clone())
    }

    fn list_units_by_patterns(
        &self,
        _states: Vec<String>,
        patterns: Vec<String>,
    ) -> zbus::fdo::Result<Vec<UnitEntry>> {
        let unit = locked(&self.0).unit.clone();
        let listed = unit.filter(|unit| {
            patterns.iter().any(|pattern| {
                let (start, end) = pattern.split_once('*').unwrap_or((pattern, ""));
                unit.name().starts_with(start) && unit.name().ends_with(end)
            })
        });
        let none = ObjectPath::try_from("/")?;
        let entry = |unit: Unit| {
            (
                unit.name().to_owned(),
                String::new(),
                "loaded".to_owned(),
                locked(&unit.0.facts).active.to_owned(),
                String::new(),
                String::new(),
                unit.path().clone(),
                0,
                String::new(),
                none.into(),
            )
        };
        Ok(listed.map(entry).into_iter().collect())
    }

    #[zbus(signal)]
    async fn job_removed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        job: OwnedObjectPath,
        unit: &str,
        result: &str,
    ) -> zbus::Result<()>;
}

struct Facts {
    active: &'static str,
    /// `ExecMainCode` and `ExecMainStatus`.
    main: (i32, i32),
    is_lost: bool,
}

struct Parts {
    name: String,
    path: OwnedObjectPath,
    environment: Vec<String>,
    engine: Engine,
    facts: Mutex<Facts>,
    manager: Arc<Mutex<State>>,
}

/// A unit that runs a game. Clones share it.
#[derive(Clone)]
pub struct Unit(Arc<Parts>);

impl Unit {
    fn new(name: &str, environment: Vec<String>, manager: Arc<Mutex<State>>) -> zbus::Result<Self> {
        let object = name.replace(['-', '.'], "_");
        Ok(Self(Arc::new(Parts {
            name: name.to_owned(),
            path: ObjectPath::try_from(format!("{PATH}/unit/{object}"))?.into(),
            environment,
            engine: Engine::default(),
            facts: Mutex::new(Facts {
                active: "activating",
                main: (0, 0),
                is_lost: false,
            }),
            manager,
        })))
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    fn path(&self) -> &OwnedObjectPath {
        &self.0.path
    }

    pub fn engine(&self) -> &Engine {
        &self.0.engine
    }

    pub fn runs(&self) -> bool {
        !matches!(locked(&self.0.facts).active, "inactive" | "failed")
    }

    fn is_active(&self) -> bool {
        locked(&self.0.facts).active == "active"
    }

    pub fn is_frozen(&self) -> bool {
        self.0.engine.is_frozen()
    }

    async fn become_state(&self, bus: &Connection, active: &'static str) -> zbus::Result<()> {
        let is_lost = {
            let mut facts = locked(&self.0.facts);
            facts.active = active;
            facts.is_lost
        };
        if is_lost {
            return Ok(());
        }
        let emitter = SignalEmitter::new(bus, self.path())?;
        self.active_state_changed(&emitter).await
    }

    pub async fn stopping(&self, bus: &Connection) -> zbus::Result<()> {
        self.become_state(bus, "deactivating").await
    }

    pub async fn exited(&self, bus: &Connection, status: i32) -> zbus::Result<()> {
        self.ended(bus, EXITED, status).await
    }

    pub async fn killed(&self, bus: &Connection, signal: i32) -> zbus::Result<()> {
        self.ended(bus, KILLED, signal).await
    }

    async fn ended(&self, bus: &Connection, code: i32, status: i32) -> zbus::Result<()> {
        if !self.runs() {
            return Ok(());
        }
        locked(&self.0.facts).main = (code, status);
        self.0.engine.end().await?;
        let is_clean = (code, status) == (EXITED, 0);
        self.become_state(bus, if is_clean { "inactive" } else { "failed" })
            .await
    }

    async fn set_frozen(&self, bus: &Connection, frozen: bool) -> zbus::Result<()> {
        self.0.engine.set_frozen(frozen).await?;
        let emitter = SignalEmitter::new(bus, self.path())?;
        self.freezer_state_changed(&emitter).await
    }

    pub async fn lose(&self, bus: &Connection) -> zbus::Result<()> {
        locked(&self.0.facts).is_lost = true;
        let emitter = SignalEmitter::new(bus, self.path())?;
        let interface = InterfaceName::try_from("org.freedesktop.systemd1.Unit")?;
        let changed = ["ActiveState"].as_slice().into();
        Properties::properties_changed(&emitter, interface, HashMap::new(), changed).await
    }

    /// What its objects answer, unless it is lost.
    fn read<T>(&self, read: impl FnOnce(&Facts) -> T) -> zbus::fdo::Result<T> {
        let facts = locked(&self.0.facts);
        if facts.is_lost {
            return Err(zbus::fdo::Error::Failed("the unit is lost".into()));
        }
        Ok(read(&facts))
    }
}

#[zbus::interface(name = "org.freedesktop.systemd1.Unit")]
impl Unit {
    #[zbus(name = "Ref")]
    fn add_ref(&self) {}

    /// The shell is the only one to refer to it. One that failed stays until it is reset.
    #[zbus(name = "Unref")]
    fn remove_ref(&self) {
        if locked(&self.0.facts).active == "inactive" {
            let mut manager = locked(&self.0.manager);
            manager.unit.take_if(|unit| unit.name() == self.name());
        }
    }

    #[zbus(property)]
    fn load_state(&self) -> zbus::fdo::Result<&str> {
        self.read(|_| "loaded")
    }

    #[zbus(property)]
    fn active_state(&self) -> zbus::fdo::Result<&str> {
        self.read(|facts| facts.active)
    }

    #[zbus(property)]
    fn freezer_state(&self) -> zbus::fdo::Result<&str> {
        let state = if self.is_frozen() {
            "frozen"
        } else {
            "running"
        };
        self.read(|_| state)
    }
}

struct Service(Unit);

#[zbus::interface(name = "org.freedesktop.systemd1.Service")]
impl Service {
    #[zbus(property)]
    fn environment(&self) -> Vec<String> {
        self.0.0.environment.clone()
    }

    #[zbus(property)]
    fn status_text(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn exec_main_code(&self) -> zbus::fdo::Result<i32> {
        self.0.read(|facts| facts.main.0)
    }

    #[zbus(property)]
    fn exec_main_status(&self) -> zbus::fdo::Result<i32> {
        self.0.read(|facts| facts.main.1)
    }
}
