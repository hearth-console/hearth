//! The saves that this console carries for the others: those of its players for games that it
//! does not have, or that were never played here
//! ([ADR 0070](../../../../docs/adr/0070-one-home-of-paired-devices.md#consoles-carry-the-saves-of-the-others)).
//!
//! ```text
//! <data>/home/carried/<profile id>/<game id>/<revision>/   as `super::kept` describes
//! ```
//!
//! They are extras: one that is dropped is still where it came from, and nobody is told that
//! it was deleted. Once the game is played here they are saves like any other.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use bathynomos_games::{GameId, ProfileId};
use bathynomos_save::{Relation, RevisionId};
use tracing::info;

use super::choices::create_durably;
use super::kept::KeptSave;
use super::saves::Found;
use crate::STORAGE_RESERVE;
use crate::import::space;
use crate::library::{Library, Result, lock, sync_dir};
use crate::saves::{delete_dir, directory_name, entries};

/// Bytes of a save that is carried for a game that is not here, and of all of them, at most.
pub const MAX_CARRIED_SAVE: u64 = 16 * 1024 * 1024;
pub const MAX_CARRIED: u64 = 512 * 1024 * 1024;

impl Library {
    /// Bytes that the saves carried for other consoles take, for the page of the storage.
    pub fn carried_size(&self) -> Result<u64> {
        let _saves = lock(&self.saves_lock);
        let carried = self.sent_in(&self.carried_dir(), true)?;
        Ok(carried.iter().map(|save| save.size).sum())
    }

    /// Whether `profile` has a save of `game` here, or had one: what arrives for it is then
    /// never an extra. The caller holds `saves_lock`.
    pub(super) fn is_played_here(&self, profile: &ProfileId, game: &GameId) -> Result<bool> {
        if self.is_save_open(profile, game)
            || !entries(&self.waiting_dir_of(profile, game))?.is_empty()
            || !entries(&self.history_dir(profile, game))?.is_empty()
        {
            return Ok(true);
        }
        Ok(!matches!(
            self.current_save(profile, game, None)?,
            Found::Nothing(None)
        ))
    }

    /// Drops the states of a carried save that others come from, and what is over the limits.
    /// The caller holds `saves_lock`.
    pub(super) fn tidy_carried(&self, profile: &ProfileId, game: &GameId) -> Result<()> {
        let mut newest: Vec<KeptSave> = Vec::new();
        for mut save in self.kept_in(&self.carried_dir_of(profile, game))? {
            let mut is_dropped = false;
            for other in std::mem::take(&mut newest) {
                match save.offer.record.relation(&other.offer.record) {
                    Relation::Same if !is_dropped => {
                        save.offer.record = save.offer.record.joined(&other.offer.record);
                        save.describe()?;
                        delete_dir(&other.directory)?;
                    }
                    Relation::Newer if !is_dropped => delete_dir(&other.directory)?,
                    Relation::Older if !is_dropped => {
                        delete_dir(&save.directory)?;
                        is_dropped = true;
                        newest.push(other);
                    }
                    _ => newest.push(other),
                }
            }
            if !is_dropped {
                newest.push(save);
            }
        }
        self.limit_carried()
    }

    /// Drops what is over the limits, and what the console has no room for. The saves of the
    /// devices that left the home go first, then the largest. Those of a game that is here go
    /// last of all: it may be played next.
    pub(crate) fn limit_carried(&self) -> Result<()> {
        let mut carried = self.sent_in(&self.carried_dir(), true)?;
        let members = self.with_own(|own| {
            let keys = own.list.devices().map(|device| device.key.to_string());
            Ok(keys.collect::<BTreeSet<_>>())
        })?;
        carried.sort_by_key(|save| {
            let is_of_the_home = members.contains(&save.from);
            (!save.is_extra, is_of_the_home, Reverse(save.size))
        });
        let extras = carried.iter().filter(|save| save.is_extra);
        let mut total: u64 = extras.map(|save| save.size).sum();
        for save in carried {
            let is_short = space(self.saves_dir())?.free < STORAGE_RESERVE;
            let is_over = save.is_extra && (save.size > MAX_CARRIED_SAVE || total > MAX_CARRIED);
            if is_over || is_short {
                info!(game = %save.game, "dropping a save that was carried for another console");
                delete_dir(&save.directory)?;
                total = total.saturating_sub(save.size);
            }
        }
        Ok(())
    }

    /// Makes what is carried for `game` wait beside the save of `profile`, as anything that
    /// arrives for a game that is played here.
    pub(super) fn adopt_carried(&self, profile: &ProfileId, game: &GameId) -> Result<()> {
        let carried = self.carried_dir_of(profile, game);
        for entry in entries(&carried)? {
            let Some(name) = directory_name::<RevisionId>(&entry).map(|name| name.to_string())
            else {
                continue;
            };
            let waiting = self.waiting_dir_of(profile, game);
            create_durably(&waiting)?;
            let place = waiting.join(name);
            delete_dir(&place)?;
            fs::rename(entry.path(), &place)?;
            sync_dir(&waiting)?;
        }
        Ok(delete_dir(&carried)?)
    }

    /// Deletes what waits and what is carried for a profile that leaves this console.
    pub(crate) fn delete_home_saves(&self, profile: &ProfileId) -> Result<()> {
        delete_dir(&self.waiting_dir().join(profile.to_string()))?;
        Ok(delete_dir(&self.carried_dir().join(profile.to_string()))?)
    }

    pub(super) fn carried_dir(&self) -> PathBuf {
        self.home.directory.join("carried")
    }

    pub(super) fn carried_dir_of(&self, profile: &ProfileId, game: &GameId) -> PathBuf {
        self.carried_dir()
            .join(profile.to_string())
            .join(game.to_string())
    }
}
