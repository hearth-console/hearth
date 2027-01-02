//! What this console shares with the other devices of its home
//! ([ADR 0070](../../../../docs/adr/0070-one-home-of-paired-devices.md)).
//!
//! ```text
//! <data>/home/device.json   its keys, its name and the devices it knows (`device`)
//! <data>/home/waiting/      saves that wait for the player's choice (`choices`)
//! <data>/home/carried/      saves of games that are not here (`carried`)
//! <data>/home/incoming/     saves that are being received (`incoming`)
//! <data>/home/covers/       covers of the games of the others (`covers`)
//! <data>/home/open.json     the games that run (`open`)
//! <library>/incoming/home/  games that are being received (`incoming`)
//! ```
//!
//! [`HomeStore`] is what the program that speaks to the others sees of it, and trusts nothing
//! that it is given. The rest is for the shell.

mod carried;
mod choices;
mod covers;
mod device;
mod exchange;
mod games;
mod incoming;
mod kept;
mod marks;
mod open;
mod players;
mod received;
mod saves;
mod sent;
mod sent_games;
mod sets;
mod sources;
mod store;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use tracing::error;

pub use carried::{MAX_CARRIED, MAX_CARRIED_SAVE};
pub use choices::{EarlierSave, SaveVersion, Session, WaitingSaves};
pub use device::{FriendConsole, HomeDevice, RemovedDevice};
pub use games::{CanRun, ElsewhereGame, ElsewherePlay, ElsewhereVersion};
pub(crate) use incoming::GAMES_DIR;
pub(crate) use marks::sum;
pub(crate) use players::forget_profile;
pub use players::{HomePlayer, PlayerAnswer, PlayerQuestion, ProfileAnswer};
pub use sent_games::shown_game;
pub use store::HomeStore;

use crate::library::{Library, Result, lock, remove_tree};
use crate::saves::delete_dir;

/// The part of the [`Library`] that belongs to the home.
pub(crate) struct Home {
    directory: PathBuf,
    /// What this console is to the others, once it was asked for.
    own: Mutex<Option<device::Own>>,
    /// The games that run.
    open: Mutex<open::OpenGames>,
    coming: Mutex<incoming::Coming>,
    /// Held while an offer is looked at, whose files may be copied from saves that are here.
    receiving: Mutex<()>,
    /// Held while a small cover is written and noted, or those of no game are deleted.
    covers: Mutex<()>,
    given: Mutex<games::Given>,
    clock: Mutex<WallClock>,
}

/// How many seconds the clock on the wall was ahead of UTC at a moment.
type WallClock = Box<dyn Fn(SystemTime) -> i32 + Send + Sync>;

impl Home {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            open: Mutex::new(open::OpenGames::read(&directory)),
            directory,
            own: Mutex::default(),
            coming: Mutex::default(),
            receiving: Mutex::default(),
            covers: Mutex::default(),
            given: Mutex::default(),
            clock: Mutex::new(Box::new(|_| 0)),
        }
    }

    pub(crate) fn wall_clock(&self, moment: SystemTime) -> i64 {
        lock(&self.clock)(moment).into()
    }
}

impl Library {
    /// Tells how many seconds the clock on the wall was ahead of UTC at any moment. The dates
    /// of the saves and of the activity are those that the player saw, wherever they are shown.
    pub fn set_wall_clock(&self, ahead: impl Fn(SystemTime) -> i32 + Send + Sync + 'static) {
        *lock(&self.home.clock) = Box::new(ahead);
    }

    /// Finishes what a power cut left of the exchanges with other consoles. The library opens
    /// whatever becomes of it.
    pub(crate) fn open_home(&self) {
        if !self.home.directory.is_dir() {
            return;
        }
        let limit_carried = || {
            let _saves = lock(&self.saves_lock);
            self.limit_carried()
        };
        for done in [
            self.finish_leaving(),
            self.forget_answered_wishes(),
            self.clear_incoming(),
            self.tidy_covers(),
            self.settle_waiting_saves(),
            limit_carried(),
        ] {
            if let Err(error) = done {
                error!(%error, "what a power cut left of the home stays for now");
            }
        }
    }

    /// Forgets all that came from the home, but for the saves that wait beside one that was
    /// played here.
    fn forget_home(&self) -> Result<()> {
        {
            let mut db = self.db();
            let transaction = db.transaction()?;
            for table in [
                "home_devices",
                "home_profiles",
                "home_players",
                "home_favourites",
                "home_plays",
                "home_games",
                "wanted_games",
                "sent_games",
                "given_games",
            ] {
                transaction.execute(&format!("DELETE FROM {table}"), [])?;
            }
            transaction.commit()?;
        }
        lock(&self.home.coming).clear();
        let _saves = lock(&self.saves_lock);
        delete_dir(&self.carried_dir())?;
        delete_dir(&self.home.directory.join("incoming"))?;
        for directory in [
            self.console().incoming_dir().join(GAMES_DIR),
            self.covers_dir(),
        ] {
            if directory.try_exists()? {
                remove_tree(&directory)?;
            }
        }
        Ok(())
    }
}
