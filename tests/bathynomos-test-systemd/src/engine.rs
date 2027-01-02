//! `org.bathynomos.Game1`, as the engine of a game serves it on the socket of its unit.

use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use async_io::{Timer, block_on};
use zbus::connection::Builder;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, Guid};

use crate::locked;

const PATH: &str = "/org/bathynomos/Game1";

/// What the shell tells an engine.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Settings {
    pub picture: String,
    pub surround: String,
    pub fill_screen: bool,
    pub vibration: bool,
    pub button_labels: String,
    pub confirm_button: String,
    pub console_busy: bool,
}

#[derive(Default)]
struct State {
    /// Its processes do not run: what it is told to do waits.
    frozen: bool,
    paused: bool,
    save_error: String,
    /// A change of `save_error`, told once it is not frozen.
    untold_save_error: Option<String>,
    settings: Settings,
}

/// The engine of a unit. Clones share it.
#[derive(Clone, Default)]
pub struct Engine {
    state: Arc<Mutex<State>>,
    connections: Arc<Mutex<Vec<Connection>>>,
}

impl Engine {
    /// Serves each shell that connects to `socket`.
    pub fn listen(&self, socket: &Path) -> io::Result<()> {
        let listener = UnixListener::bind(socket)?;
        let engine = self.clone();
        thread::spawn(move || {
            for shell in listener.incoming().flatten() {
                // Held meanwhile: a shell that is connected is told of every change.
                let mut connections = locked(&engine.connections);
                // A shell that is gone already is not served.
                connections.extend(block_on(engine.serve(shell)));
            }
        });
        Ok(())
    }

    async fn serve(&self, shell: UnixStream) -> zbus::Result<Connection> {
        Builder::unix_stream(shell)
            .server(Guid::generate())
            .p2p()
            .serve_at(PATH, self.clone())
            .build()
            .await
    }

    /// Its process ends.
    pub async fn end(&self) -> zbus::Result<()> {
        let connections = std::mem::take(&mut *locked(&self.connections));
        for connection in connections {
            connection.close().await?;
        }
        Ok(())
    }

    pub async fn set_frozen(&self, frozen: bool) -> zbus::Result<()> {
        locked(&self.state).frozen = frozen;
        self.tell_saves().await
    }

    pub fn is_paused(&self) -> bool {
        locked(&self.state).paused
    }

    pub fn is_frozen(&self) -> bool {
        locked(&self.state).frozen
    }

    pub fn settings(&self) -> Settings {
        locked(&self.state).settings.clone()
    }

    pub async fn fail_saves(&self, error: &str) -> zbus::Result<()> {
        locked(&self.state).untold_save_error = Some(error.into());
        self.tell_saves().await
    }

    /// Finds out whether the save can be written, once it is not frozen.
    async fn tell_saves(&self) -> zbus::Result<()> {
        {
            let mut state = locked(&self.state);
            if state.frozen {
                return Ok(());
            }
            let Some(error) = state.untold_save_error.take() else {
                return Ok(());
            };
            state.save_error = error;
        }
        let connections = locked(&self.connections).clone();
        for connection in connections {
            let emitter = SignalEmitter::new(&connection, PATH)?;
            self.save_error_changed(&emitter).await?;
        }
        Ok(())
    }

    /// Changes what it holds, once it is not frozen.
    async fn change(&self, change: impl FnOnce(&mut State)) {
        while self.is_frozen() {
            Timer::after(Duration::from_millis(10)).await;
        }
        change(&mut locked(&self.state));
    }
}

#[zbus::interface(name = "org.bathynomos.Game1")]
impl Engine {
    async fn pause(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.change(|engine| engine.paused = true).await;
        Ok(self.state_changed(&emitter).await?)
    }

    async fn resume(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.change(|engine| engine.paused = false).await;
        Ok(self.state_changed(&emitter).await?)
    }

    #[zbus(property)]
    fn state(&self) -> &str {
        if locked(&self.state).paused {
            "paused"
        } else {
            "running"
        }
    }

    #[zbus(property)]
    fn play_time(&self) -> u64 {
        0
    }

    #[zbus(property)]
    fn save_error(&self) -> String {
        locked(&self.state).save_error.clone()
    }

    #[zbus(property)]
    fn picture(&self) -> String {
        self.settings().picture
    }

    #[zbus(property)]
    async fn set_picture(&self, value: String) {
        self.change(|engine| engine.settings.picture = value).await;
    }

    #[zbus(property)]
    fn surround(&self) -> String {
        self.settings().surround
    }

    #[zbus(property)]
    async fn set_surround(&self, value: String) {
        self.change(|engine| engine.settings.surround = value).await;
    }

    #[zbus(property)]
    fn fill_screen(&self) -> bool {
        self.settings().fill_screen
    }

    #[zbus(property)]
    async fn set_fill_screen(&self, value: bool) {
        self.change(|engine| engine.settings.fill_screen = value)
            .await;
    }

    #[zbus(property)]
    fn vibration(&self) -> bool {
        self.settings().vibration
    }

    #[zbus(property)]
    async fn set_vibration(&self, value: bool) {
        self.change(|engine| engine.settings.vibration = value)
            .await;
    }

    #[zbus(property)]
    fn button_labels(&self) -> String {
        self.settings().button_labels
    }

    #[zbus(property)]
    async fn set_button_labels(&self, value: String) {
        self.change(|engine| engine.settings.button_labels = value)
            .await;
    }

    #[zbus(property)]
    fn confirm_button(&self) -> String {
        self.settings().confirm_button
    }

    #[zbus(property)]
    async fn set_confirm_button(&self, value: String) {
        self.change(|engine| engine.settings.confirm_button = value)
            .await;
    }

    #[zbus(property)]
    fn console_busy(&self) -> bool {
        self.settings().console_busy
    }

    #[zbus(property)]
    async fn set_console_busy(&self, value: bool) {
        self.change(|engine| engine.settings.console_busy = value)
            .await;
    }

    /// The game has none to change to.
    #[zbus(property(emits_changed_signal = "const"))]
    fn discs(&self) -> u32 {
        0
    }

    #[zbus(property)]
    fn disc(&self) -> u32 {
        0
    }

    #[zbus(property)]
    fn disc_error(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn speed(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn unlocked(&self) -> Vec<(u32, u64)> {
        Vec::new()
    }

    #[zbus(property)]
    fn progress(&self) -> Vec<(u32, u32, u32)> {
        Vec::new()
    }
}
