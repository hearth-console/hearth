//! The saves that go from one console to another: what this one can give, what it lacks, and
//! what it takes.

use std::collections::{BTreeMap, BTreeSet, btree_map};
use std::fs::{self, File};
use std::io;
use std::path::PathBuf;

use bathynomos_container::SlotError;
use bathynomos_games::{GameId, ProfileId, TITLE_LIMIT};
use bathynomos_peer::{Offer, PublicKey, Reception, SaveHead, SaveKey, SaveOffer, is_device_name};
use bathynomos_save::{
    Contents, Digest, Entry, LocalRecord, MAX_ANCESTORS, Record, Relation, RevisionId,
};
use tracing::{info, warn};

use super::choices::{create_durably, is_readable};
use super::incoming::{Incoming, OFFER_FILE};
use super::kept::KeptSave;
use super::saves::{CurrentSave, Found, is_of_this_console, meaning};
use super::sent::sender;
use super::sources::Sources;
use crate::STORAGE_RESERVE;
use crate::library::{Error, Library, Result, lock, sync_dir};
use crate::saves::{delete_dir, directory_name, entries};
use crate::title;

/// The saves that a device tells of at most.
const MAX_HEADS: usize = 20_000;

/// What a save holds at most, as a game of several files does.
const MAX_ENTRIES: usize = 200_000;

/// The states that a choice put aside at most, far above those that can wait.
const MAX_REPLACED: usize = 1024;

/// Bytes of what this version does not know of a save.
const MAX_UNKNOWN: usize = 64 * 1024;

/// Bytes of the target of a link, below what any file system of a console can hold.
const MAX_TARGET: usize = 1000;

/// Characters of the name of a format, and of a console's key.
const MAX_WORD: usize = 128;

/// A save that this console can give.
enum Given {
    /// One that is there as the game has it, in this directory.
    Whole(PathBuf, CurrentSave),
    Kept(KeptSave),
}

/// What this console already knows of a save that another has.
enum Known {
    No,
    /// It is here, or a newer one that comes from it.
    Yes,
    /// Another save is here under its revision. A device made one of the two up.
    AsAnother,
}

/// Whether `revision` is that of one of `records`, or one that they come from.
fn have(records: &[Record], revision: &RevisionId) -> bool {
    records.iter().any(|record| {
        record.revision.id == *revision || record.revision.ancestors.contains(revision)
    })
}

impl Library {
    /// The profile and the game here that a save of another console is of; `None` for a player
    /// this console does not have, or for data that stays where it is.
    fn save_of(&self, player: &ProfileId, game: &GameId) -> Result<Option<(ProfileId, GameId)>> {
        let game = self.other_ids()?.here(game);
        if self.keeps_sign_ins(&game)? {
            return Ok(None);
        }
        let profile = self.players_known()?.profile_of(player);
        Ok(profile.map(|profile| (profile, game)))
    }

    /// Every save that this console can give: those of the players of the home, with what
    /// waits or is carried. A deletion is one of them.
    pub(super) fn save_heads(&self) -> Result<Vec<SaveHead>> {
        let players = self.players_known()?;
        let mut heads = Vec::new();
        for shared in &players.shared {
            let player = shared.profile;
            let head = |game: GameId, record: &Record, size| SaveHead {
                key: SaveKey {
                    player,
                    game,
                    revision: record.revision.id,
                },
                content: record.content,
                size,
            };
            for game in self.games_with_saves(&player)? {
                // Held for one game at a time: the first look at a save reads it whole, and a
                // game may be about to start.
                let _saves = lock(&self.saves_lock);
                if self.keeps_sign_ins(&game)? {
                    continue;
                }
                match self.given_current(&player, &game) {
                    Ok(Found::Save(save)) => {
                        heads.push(head(game, &save.record.save, save.contents.size()));
                    }
                    Ok(found) => {
                        heads.extend(found.record().map(|local| head(game, &local.save, 0)));
                    }
                    // The others are told of the rest.
                    Err(error) => warn!(%game, %error, "a save cannot be read"),
                }
                for save in self.kept_beside(&player, &game)? {
                    let size = save.offer.contents.size();
                    heads.push(head(game, &save.offer.record, size));
                }
            }
        }
        heads.sort_by(|a, b| a.key.cmp(&b.key));
        heads.truncate(MAX_HEADS);
        Ok(heads)
    }

    /// The games for which `profile` has something, here or carried.
    fn games_with_saves(&self, profile: &ProfileId) -> Result<BTreeSet<GameId>> {
        let mut games = BTreeSet::new();
        for directory in [self.saves_dir(), &self.waiting_dir(), &self.carried_dir()] {
            let saves = entries(&directory.join(profile.to_string()))?;
            games.extend(saves.iter().filter_map(directory_name::<GameId>));
        }
        Ok(games)
    }

    /// The current save if it may leave: not while its game runs, nor when a run of it may
    /// have cut it short.
    fn given_current(&self, profile: &ProfileId, game: &GameId) -> Result<Found> {
        if self.is_running(profile, game) {
            return Ok(Found::Unsettled);
        }
        let found = self.current_save(profile, game, None)?;
        Ok(match found {
            Found::Save(save) if save.record.is_in_use => Found::Unsettled,
            // With its record lost, an app looks like a game, and has sign-ins in its data.
            Found::Save(save) if !has_container(&save.contents) && !self.is_recorded(game)? => {
                Found::Unsettled
            }
            found => found,
        })
    }

    fn kept_beside(&self, profile: &ProfileId, game: &GameId) -> Result<Vec<KeptSave>> {
        let mut kept = self.kept_in(&self.waiting_dir_of(profile, game))?;
        kept.extend(self.kept_in(&self.carried_dir_of(profile, game))?);
        Ok(kept)
    }

    /// The records of what this console has of a save, those that wait or are carried
    /// included, whether its game runs or not.
    fn states(&self, profile: &ProfileId, game: &GameId) -> Result<Vec<Record>> {
        let mut present = Vec::new();
        let found = match self.is_running(profile, game) {
            true => Found::Unsettled,
            false => self.current_save(profile, game, None)?,
        };
        if matches!(found, Found::Unsettled) {
            // As it was when it could last be read.
            let local = LocalRecord::read(&self.save_dir(profile, game))
                .ok()
                .flatten();
            present.extend(local.map(|local| local.save));
        } else {
            present.extend(found.record().map(|local| local.save.clone()));
        }
        let kept = self.kept_beside(profile, game)?;
        present.extend(kept.into_iter().map(|save| save.offer.record));
        Ok(present)
    }

    /// Those of `heads` that this console lacks and has a use for, first those of the games
    /// that are here, the last played before the others.
    pub(super) fn lacking_saves(
        &self,
        from: &PublicKey,
        heads: Vec<SaveHead>,
    ) -> Result<Vec<SaveKey>> {
        let players = self.players_known()?;
        let mut last_played = BTreeMap::new();
        for shared in &players.shared {
            for (game, play) in self.history(&shared.profile)? {
                last_played.insert((shared.profile, game), play.last_played);
            }
        }
        let ids = self.other_ids()?;
        let _saves = lock(&self.saves_lock);
        let mut carried_left = self.carried_left(&self.sent_saves()?, &from.to_string());
        let mut states: BTreeMap<(ProfileId, GameId), (Vec<Record>, bool)> = BTreeMap::new();
        let mut lacking = Vec::new();
        for head in heads.into_iter().take(MAX_HEADS) {
            let Some(profile) = players.profile_of(&head.key.player) else {
                continue;
            };
            let of = (profile, ids.here(&head.key.game));
            if self.keeps_sign_ins(&of.1)? {
                continue;
            }
            let (states, is_used) = match states.entry(of) {
                btree_map::Entry::Occupied(known) => known.into_mut(),
                btree_map::Entry::Vacant(unknown) => {
                    let is_used = self.is_running(&profile, &of.1)
                        || self.is_in_library(&of.1)?
                        || self.is_played_here(&profile, &of.1)?;
                    unknown.insert((self.states(&profile, &of.1)?, is_used))
                }
            };
            if have(states, &head.key.revision) {
                continue;
            }
            let last_played = last_played.get(&of).copied().flatten();
            lacking.push((!*is_used, std::cmp::Reverse(last_played), head));
        }
        lacking.sort_by_key(|(is_extra, last_played, head)| (*is_extra, *last_played, head.size));
        let mut keys = Vec::new();
        for (is_extra, _, head) in lacking {
            if is_extra {
                if head.size > super::MAX_CARRIED_SAVE || head.size > carried_left {
                    continue;
                }
                carried_left -= head.size;
            }
            keys.push(head.key);
        }
        Ok(keys)
    }

    /// The earlier saves of a player for a game, for a device that keeps more of them.
    pub(super) fn earlier_offers(&self, of: &SaveKey) -> Result<Vec<SaveOffer>> {
        let Some((profile, game)) = self.save_of(&of.player, &of.game)? else {
            return Ok(Vec::new());
        };
        let _saves = lock(&self.saves_lock);
        let mut offers = Vec::new();
        for entry in self.earlier_entries(&profile, &game)? {
            if let Some(save) = self.earlier_save(&game, &entry)? {
                offers.push(self.offer_of_save(&profile, &game, &save)?);
            }
        }
        Ok(offers)
    }

    /// The save `revision`: the current one, or one that is kept beside it or in the history. The
    /// caller holds `saves_lock`.
    fn given(
        &self,
        profile: &ProfileId,
        game: &GameId,
        revision: &RevisionId,
    ) -> Result<Option<Given>> {
        let is_asked = |record: &Record| record.revision.id == *revision;
        let found = self.given_current(profile, game)?;
        let dir = self.save_dir(profile, game);
        match found {
            Found::Save(save) if is_asked(&save.record.save) => {
                return Ok(Some(Given::Whole(dir, save)));
            }
            Found::Nothing(Some(record))
                if record.save.content.is_none() && is_asked(&record.save) =>
            {
                let contents = Contents::default();
                return Ok(Some(Given::Whole(dir, CurrentSave { record, contents })));
            }
            _ => {}
        }
        let beside = self.kept_beside(profile, game)?;
        if let Some(save) = beside.into_iter().find(|save| is_asked(&save.offer.record)) {
            return Ok(Some(Given::Kept(save)));
        }
        let earlier = self.earlier_entries(profile, game)?;
        let earlier = earlier
            .into_iter()
            .find(|entry| entry.record.as_ref().is_some_and(is_asked));
        let Some(entry) = earlier else {
            return Ok(None);
        };
        let save = self.earlier_save(game, &entry)?;
        Ok(save.map(|save| Given::Whole(entry.save(), save)))
    }

    pub(super) fn offer_save(&self, key: &SaveKey) -> Result<Option<SaveOffer>> {
        let Some((profile, game)) = self.save_of(&key.player, &key.game)? else {
            return Ok(None);
        };
        let _saves = lock(&self.saves_lock);
        Ok(match self.given(&profile, &game, &key.revision)? {
            Some(Given::Whole(_, save)) => Some(self.offer_of_save(&profile, &game, &save)?),
            Some(Given::Kept(save)) => Some(as_given(save.offer, profile, game)),
            None => None,
        })
    }

    /// Where the files of the save `key` are. Whoever receives one checks that it is the one it
    /// was offered: a game can start meanwhile.
    pub(super) fn save_sources(&self, key: &SaveKey) -> Result<Option<Sources>> {
        let Some((profile, game)) = self.save_of(&key.player, &key.game)? else {
            return Ok(None);
        };
        let _saves = lock(&self.saves_lock);
        let given = self.given(&profile, &game, &key.revision)?;
        Ok(given.map(|given| match given {
            Given::Whole(dir, save) => Sources::of(dir, &save.contents),
            Given::Kept(save) => Sources::kept(save.directory, &save.offer.contents),
        }))
    }

    /// Says what of a save that `from` offers this console lacks.
    pub(super) fn receive_save(&self, from: &PublicKey, offer: SaveOffer) -> Result<Reception> {
        let is_of_the_home = self.with_own(|own| {
            let device = own.list.device(from);
            Ok(device.is_some_and(|device| device.kind.is_keeper()))
        })?;
        let Some((profile, game)) = self.save_of(&offer.player, &offer.game)? else {
            return Ok(Reception::Refused);
        };
        if !is_of_the_home || !is_acceptable(&offer) {
            warn!(%from, game = %offer.game, "refusing a save");
            return Ok(Reception::Refused);
        }
        let _receiving = lock(&self.home.receiving);
        let saves = lock(&self.saves_lock);
        match self.learn_record(&profile, &game, &offer.record)? {
            Known::No => {}
            Known::Yes => return Ok(Reception::AlreadyHere),
            Known::AsAnother => {
                warn!(%from, %game, "refusing a save that says it is another one");
                return Ok(Reception::Refused);
            }
        }
        let size = offer.contents.size();
        let is_extra = !self.is_played_here(&profile, &game)? && !self.is_in_library(&game)?;
        let beside = self.kept_beside(&profile, &game)?;
        let places: Vec<PathBuf> = beside.into_iter().map(|save| save.directory).collect();
        let share = if size > self.largest_save(&game)? {
            None
        } else {
            self.share_of(&from.to_string(), &places, size, is_extra)?
        };
        let Some(share) = share else {
            warn!(%from, %game, size, "a console sends more than its share");
            return Ok(if is_extra {
                Reception::Refused
            } else {
                Reception::NoRoom
            });
        };
        let offer = Offer::Save(offer);
        let here = self.incoming(&offer.item())?;
        let held = here.map_or(Ok(0), |incoming| incoming.held())?;
        let needed = size.saturating_sub(held).saturating_add(STORAGE_RESERVE);
        if !self.has_free(needed)? {
            warn!(%from, %game, size, "no room for a save of another console");
            return Ok(Reception::NoRoom);
        }
        // Most of two states of a large save is the same.
        let mut whole = Vec::new();
        for entry in self.earlier_entries(&profile, &game)? {
            whole.extend(
                self.earlier_save(&game, &entry)?
                    .map(|save| (entry.save(), save)),
            );
        }
        if !self.is_running(&profile, &game)
            && let Found::Save(save) = self.current_save(&profile, &game, None)?
        {
            whole.push((self.save_dir(&profile, &game), save));
        }
        let mut here = BTreeMap::new();
        for (dir, save) in &whole {
            for (path, entry) in save.contents.entries() {
                if let Entry::File { digest, .. } = entry {
                    here.insert(*digest, dir.join(path));
                }
            }
        }
        // What is copied from here is checked, so a game that starts meanwhile does no harm.
        drop(saves);
        let held = |digest: &Digest| {
            let kept = places
                .iter()
                .map(|place| super::kept::file_in(place, digest));
            kept.chain(here.get(digest).cloned())
                .find(|file| file.is_file())
        };
        let reception = self.begin_receiving(from, offer, share, held)?;
        Ok(reception.unwrap_or(Reception::NoRoom))
    }

    /// Whether this console has the save of `record` already. One with the same content as a
    /// save here is the same save, and both end with one revision.
    fn learn_record(&self, profile: &ProfileId, game: &GameId, record: &Record) -> Result<Known> {
        let states = self.states(profile, game)?;
        let is_another = |present: &Record| {
            record.revision.id == present.revision.id && record.content != present.content
        };
        if states.iter().any(is_another) {
            return Ok(Known::AsAnother);
        }
        for present in states {
            match record.relation(&present) {
                Relation::Older => return Ok(Known::Yes),
                Relation::Newer | Relation::Apart => {}
                Relation::Same => {
                    self.join_records(profile, game, record)?;
                    return Ok(Known::Yes);
                }
            }
        }
        Ok(Known::No)
    }

    /// Joins `record` to the ones of the same content.
    fn join_records(&self, profile: &ProfileId, game: &GameId, record: &Record) -> Result<()> {
        for mut save in self.kept_beside(profile, game)? {
            if save.offer.record.content == record.content {
                save.offer.record = save.offer.record.joined(record);
                save.describe()?;
            }
        }
        // The engine never writes the record, so the one of a game that runs is as it was.
        let dir = self.save_dir(profile, game);
        if let Some(local) = LocalRecord::read(&dir).ok().flatten()
            && local.save.content == record.content
        {
            let joined = local.save.joined(record);
            if joined != local.save {
                LocalRecord {
                    save: joined,
                    ..local
                }
                .write(&dir)?;
            }
        }
        Ok(())
    }

    /// Puts a save whose files are all here where it goes: beside the current one of its game,
    /// which it replaces when it is newer, or among those that are carried. False when it is
    /// not what it was said to be; it is then deleted.
    pub(super) fn commit_save(&self, incoming: &Incoming) -> Result<bool> {
        let Offer::Save(offer) = &incoming.offer else {
            return Ok(false);
        };
        let item = incoming.offer.item();
        let Some((profile, game)) = self.save_of(&offer.player, &offer.game)? else {
            self.drop_incoming(&item)?;
            return Ok(false);
        };
        let save = KeptSave {
            directory: incoming.directory.clone(),
            offer: as_given(offer.clone(), profile, game),
        };
        if !save.is_whole() || !means_what_it_says(&save) {
            warn!(game = %offer.game, "a save that arrived is not what it was said to be");
            self.drop_incoming(&item)?;
            return Ok(false);
        }
        // Before the saves are held: a game may be about to start.
        save.describe()?;
        rustix::fs::syncfs(File::open(&save.directory)?).map_err(io::Error::from)?;
        let _saves = lock(&self.saves_lock);
        let record = &save.offer.record;
        let known = self.learn_record(&profile, &game, record)?;
        if !matches!(known, Known::No) {
            self.drop_incoming(&item)?;
            return Ok(matches!(known, Known::Yes));
        }
        let is_carried = !self.is_played_here(&profile, &game)?;
        // Others may have come since it was offered.
        let states = self.kept_beside(&profile, &game)?;
        let states: Vec<PathBuf> = states.into_iter().map(|save| save.directory).collect();
        let is_extra = is_carried && !self.is_in_library(&game)?;
        let from = sender(&save.directory);
        let share = self.share_of(&from, &states, save.offer.contents.size(), is_extra)?;
        if share.is_none() {
            self.drop_incoming(&item)?;
            return Err(Error::NoRoom);
        }
        let beside = if is_carried {
            self.carried_dir_of(&profile, &game)
        } else {
            self.waiting_dir_of(&profile, &game)
        };
        create_durably(&beside)?;
        let place = beside.join(record.revision.id.to_string());
        delete_dir(&place)?;
        fs::rename(&save.directory, &place)?;
        for parent in [place.parent(), save.directory.parent()] {
            parent.map_or(Ok(()), sync_dir)?;
        }
        fs::remove_file(place.join(OFFER_FILE))?;
        info!(%profile, %game, is_carried, "a save arrived");
        if is_carried {
            self.tidy_carried(&profile, &game)?;
        } else if !self.is_save_open(&profile, &game) {
            self.settle_newest(&profile, &game, false)?;
        }
        Ok(true)
    }
}

/// A save as this console has it: under the ids of its own profile and of its own game.
fn as_given(offer: SaveOffer, player: ProfileId, game: GameId) -> SaveOffer {
    SaveOffer {
        player,
        game,
        title: title::sanitize(&offer.title),
        ..offer
    }
}

/// Whether a save is one of the console's own engine, whose games are all games.
fn has_container(contents: &Contents) -> bool {
    let mut entries = contents.entries();
    entries.any(|(path, _)| bathynomos_container::SLOTS.contains(&path))
}

/// Whether a save can be one of another console, before any of its files is there. The paths
/// were checked when the message was read.
fn is_acceptable(offer: &SaveOffer) -> bool {
    let record = &offer.record;
    let made = &record.made;
    let is_word = |word: &str| word.len() <= MAX_WORD && !word.contains(char::is_control);
    let unknown = serde_json::to_vec(&record.unknown).map_or(usize::MAX, |unknown| unknown.len());
    let is_content = match record.content {
        Some(content) => !offer.contents.is_empty() && offer.contents.digest() == content,
        None => offer.contents.is_empty(),
    };
    is_content
        && offer.title.chars().count() <= TITLE_LIMIT
        && record.revision.ancestors.len() <= MAX_ANCESTORS
        && !record.revision.ancestors.contains(&record.revision.id)
        && record.replaced.len() <= MAX_REPLACED
        && record.together.len() <= MAX_WORD
        && record.format.as_deref().is_none_or(is_word)
        && is_word(&made.console)
        && is_device_name(&made.console_name)
        && unknown <= MAX_UNKNOWN
        && are_entries_acceptable(&offer.contents)
}

fn are_entries_acceptable(contents: &Contents) -> bool {
    let empty = Digest::of(b"");
    let mut total = Some(0u64);
    let mut containers = 0;
    let are_good = contents
        .entries()
        .enumerate()
        .all(|(index, (path, entry))| {
            let is_slot = bathynomos_container::SLOTS.contains(&path);
            let top = path.split('/').next().unwrap_or(path);
            index < MAX_ENTRIES
                && !is_of_this_console(top)
                && is_slot <= matches!(entry, Entry::File { .. })
                && match entry {
                    Entry::File {
                        digest,
                        size,
                        meaning,
                        ..
                    } => {
                        total = total.and_then(|total| total.checked_add(*size));
                        // Only the container of a console says something else than its bytes.
                        containers += usize::from(is_slot);
                        (*size > 0) != (*digest == empty) && meaning.is_some() == is_slot
                    }
                    Entry::Link { target } => {
                        (1..=MAX_TARGET).contains(&target.len()) && !target.contains('\0')
                    }
                    Entry::Directory { .. } | Entry::Hidden => true,
                }
        });
    are_good && total.is_some() && containers <= 1
}

/// Whether the container of a save says what the offer said of it: the files were checked by
/// their bytes, and this one is compared by its meaning. That of another version is not read:
/// the save waits for one that can.
fn means_what_it_says(save: &KeptSave) -> bool {
    let said = save
        .offer
        .contents
        .entries()
        .find_map(|(_, entry)| match entry {
            Entry::File {
                digest,
                meaning: Some(meaning),
                ..
            } => Some((digest, meaning)),
            _ => None,
        });
    let Some((digest, said)) = said else {
        return true;
    };
    match bathynomos_container::read(&save.file(digest)) {
        Ok(Some((_, media))) => meaning(&media) == *said,
        Err(SlotError::OtherVersion(_)) => !is_readable(&save.offer.record),
        Ok(None) | Err(_) => false,
    }
}
