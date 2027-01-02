//! The players of this console among those of the home
//! ([ADR 0046](../../../../docs/adr/0046-saves-and-profiles-across-consoles.md#profiles),
//! [ADR 0070](../../../../docs/adr/0070-one-home-of-paired-devices.md)).
//!
//! A profile answers to a set of ids: its own, and those of the profiles that the player said
//! are the same on other consoles. The player says it once for each profile that the home
//! does not know, and for each player of the home that this console does not know. Nothing of
//! a profile leaves before.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bathynomos_games::{ProfileId, is_bidi_format};
use bathynomos_peer::{Player, PlayerLook};
use bathynomos_save::{Revision, Shared};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::{error, info, warn};

use super::marks::join_favourites;
use crate::achievements;
use crate::library::{Error, Library, Result, decoded, lock, sync_dir};
use crate::profiles::{
    MAX_PROFILE_NAME, MAX_PROFILES, Profile, ProfileName, insert_profile, listed,
};

/// The ids that a player has at most: one for each console, with room for those that were
/// separated and joined again.
const MAX_IDS: usize = 256;

/// The players that this console passes on without having them, at most.
const MAX_PLAYERS: usize = 256;

/// Bytes of the name of a picture, or of a theme, at most.
const MAX_ASSET_NAME: usize = 128;

/// The states that a shared value comes from at most. A player who changes one a hundred
/// times a year takes forty years to reach it.
const MAX_ANCESTORS: usize = 4096;

/// What the player is asked once.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PlayerQuestion {
    /// Who a profile of this console is in the home, which does not know it.
    Profile {
        profile: ProfileId,
        /// The player who has the same id already, as after a join through another console or
        /// on a copied disk.
        same_as: Option<ProfileId>,
    },
    /// Whether a player of the home is one of this console, which does not know them.
    Player(HomePlayer),
}

/// A player of the home who has no profile on this console.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HomePlayer {
    /// One of their ids, which names them in the answers.
    pub id: ProfileId,
    pub look: PlayerLook,
}

/// Who a profile of this console is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProfileAnswer {
    /// The same as this player of the home.
    SameAs(ProfileId),
    /// Someone the home does not have yet.
    Add,
    /// Nobody the other devices are told of.
    KeepHere,
}

/// Who a player of the home is on this console.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerAnswer {
    /// The same as this profile.
    SameAs(ProfileId),
    /// Someone to add here.
    Add,
    /// Nobody who plays here.
    NotHere,
}

/// A profile of this console that the other devices know.
#[derive(Clone, Debug)]
pub(super) struct SharedProfile {
    pub profile: ProfileId,
    /// Its own id among them.
    pub ids: BTreeSet<ProfileId>,
    pub look: Shared<PlayerLook>,
}

/// A player that this console only passes on.
#[derive(Clone, Debug)]
struct Absent {
    row: i64,
    player: Player,
    /// The player of this console was asked, and does not have them here.
    is_declined: bool,
}

/// Everyone that this console knows in the home.
#[derive(Debug, Default)]
pub(super) struct Players {
    pub shared: Vec<SharedProfile>,
    absent: Vec<Absent>,
}

impl Players {
    /// The profile of this console that answers to `id`.
    pub fn profile_of(&self, id: &ProfileId) -> Option<ProfileId> {
        let shared = self.shared.iter().find(|shared| shared.ids.contains(id));
        shared.map(|shared| shared.profile)
    }

    /// The id by which this console keeps what it knows of a player: that of the profile, or
    /// the smallest one of a player who is not here. `None` for nobody of the home.
    pub fn canonical(&self, id: &ProfileId) -> Option<ProfileId> {
        self.profile_of(id).or_else(|| {
            let absent = self.absent.iter().find(|one| one.player.ids.contains(id))?;
            absent.player.ids.first().copied()
        })
    }

    /// Everyone, in one order.
    pub fn all(&self) -> Vec<Player> {
        let shared = self.shared.iter().map(|shared| Player {
            ids: shared.ids.clone(),
            look: shared.look.clone(),
        });
        let absent = self.absent.iter().map(|absent| absent.player.clone());
        let mut all: Vec<_> = shared.chain(absent).collect();
        all.sort_by(|a, b| a.ids.cmp(&b.ids));
        all
    }
}

impl Library {
    /// What the player has to say of the profiles and of the players of the home. Nothing
    /// while this console is in no home.
    pub fn player_questions(&self) -> Result<Vec<PlayerQuestion>> {
        if !self.with_own(|own| Ok(own.list.devices().next().is_some()))? {
            return Ok(Vec::new());
        }
        let db = self.db();
        let profiles = listed(&db)?;
        let players = read_players(&db)?;
        let mut questions = Vec::new();
        let mut asked = BTreeSet::new();
        for profile in &profiles {
            if answer_of(&db, &profile.id)?.is_some() {
                continue;
            }
            let ids = ids_of(&db, &profile.id)?;
            let same = players
                .absent
                .iter()
                .find(|absent| !absent.player.ids.is_disjoint(&ids));
            let same = same.and_then(|absent| absent.player.ids.first().copied());
            asked.extend(same);
            questions.push(PlayerQuestion::Profile {
                profile: profile.id,
                same_as: same,
            });
        }
        // The question about a profile that has their id already asks about them too.
        let absent = players.absent.iter().filter(|absent| !absent.is_declined);
        let unknown = absent.filter_map(home_player);
        questions.extend(
            unknown
                .filter(|player| !asked.contains(&player.id))
                .map(PlayerQuestion::Player),
        );
        Ok(questions)
    }

    /// The players of the home without a profile here, whom a profile can be said to be.
    pub fn home_players(&self) -> Result<Vec<HomePlayer>> {
        Ok(self
            .players_known()?
            .absent
            .iter()
            .filter_map(home_player)
            .collect())
    }

    /// The profile here of a player of the home, by any of their ids.
    pub fn profile_of_player(&self, id: &ProfileId) -> Result<Option<ProfileId>> {
        Ok(self.players_known()?.profile_of(id))
    }

    /// Whether the other devices know a profile; `None` until the player has said.
    pub fn is_shared_profile(&self, profile: &ProfileId) -> Result<Option<bool>> {
        answer_of(&self.db(), profile)
    }

    /// Notes who a profile is. It can be answered again. False without such a profile, or
    /// without such a player.
    pub fn answer_for_profile(&self, profile: &ProfileId, answer: ProfileAnswer) -> Result<bool> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        let profiles = listed(&transaction)?;
        let Some(asked) = profiles.iter().find(|known| known.id == *profile) else {
            return Ok(false);
        };
        match answer {
            ProfileAnswer::KeepHere => {
                let ids = ids_of(&transaction, profile)?;
                let look = look_of(&transaction, asked)?;
                write_profile(&transaction, profile, false, &ids, &look)?;
            }
            ProfileAnswer::Add => {
                let ids = ids_of(&transaction, profile)?;
                let look = look_of(&transaction, asked)?;
                write_profile(&transaction, profile, true, &ids, &look)?;
            }
            ProfileAnswer::SameAs(player) => {
                let players = read_players(&transaction)?;
                let Some(absent) = players.holding(&player) else {
                    return Ok(false);
                };
                // A name that a player chose says more than a number, and what the whole home
                // shows more than what one console does.
                join(&transaction, asked, absent, Prefer::Home)?;
            }
        }
        transaction.commit()?;
        Ok(true)
    }

    /// Notes who a player of the home is here, and returns the profile they then have. `None`
    /// when they have none, or when there is no such player or profile.
    pub fn answer_for_player(
        &self,
        player: &ProfileId,
        answer: PlayerAnswer,
    ) -> Result<Option<ProfileId>> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        let profiles = listed(&transaction)?;
        if answer == PlayerAnswer::Add && profiles.len() >= MAX_PROFILES {
            return Err(Error::TooManyProfiles);
        }
        let players = read_players(&transaction)?;
        let Some(absent) = players.holding(player) else {
            return Ok(None);
        };
        let here = match answer {
            PlayerAnswer::NotHere => {
                transaction.execute(
                    "UPDATE home_players SET declined = 1 WHERE id = ?1",
                    [absent.row],
                )?;
                None
            }
            PlayerAnswer::SameAs(profile) => {
                let Some(known) = profiles.iter().find(|known| known.id == profile) else {
                    return Ok(None);
                };
                join(&transaction, known, absent, Prefer::Here)?;
                Some(profile)
            }
            PlayerAnswer::Add => {
                let avatar = &absent.player.look.value.avatar;
                let new = insert_profile(&transaction, ProfileId::generate(), avatar)?;
                join(&transaction, &new, absent, Prefer::Home)?;
                Some(new.id)
            }
        };
        transaction.commit()?;
        Ok(here)
    }

    pub(super) fn players_known(&self) -> Result<Players> {
        read_players(&self.db())
    }

    /// Takes in what another device knows of the players.
    pub(super) fn learn_players(&self, players: Vec<Player>) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        for player in players.into_iter().take(MAX_PLAYERS) {
            if is_valid(&player) {
                learn_player(&transaction, player)?;
            } else {
                warn!("another device tells of a player that cannot be");
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Undoes every join of a profile: it gets a new id on this console, which this returns,
    /// so that nothing recognises it any more, and is kept here until the player says
    /// otherwise. Its saves stay as they are. `None` without such a profile.
    ///
    /// No game of the profile is open meanwhile.
    pub fn separate_profile(&self, profile: &ProfileId) -> Result<Option<ProfileId>> {
        let _saves = lock(&self.saves_lock);
        let profiles = self.profiles()?;
        if !profiles.iter().any(|known| known.id == *profile) {
            return Ok(None);
        }
        let new = ProfileId::generate();
        self.db().execute(
            "INSERT INTO profile_moves (profile, new) VALUES (?1, ?2)",
            params![profile.to_string(), new.to_string()],
        )?;
        self.move_profile(profile, &new)?;
        Ok(Some(new))
    }

    /// Completes the changes of ids that a power cut interrupted. One that fails again keeps
    /// the library from giving its saves to a profile of its own, so it is an error.
    pub(crate) fn complete_profile_moves(&self) -> Result<()> {
        let moves = {
            let db = self.db();
            let mut statement = db.prepare("SELECT profile, new FROM profile_moves")?;
            let rows = statement.query_map([], |row| {
                decoded(row.get(0).and_then(|old| Ok((old, row.get(1)?))))
            })?;
            rows.filter_map(Result::transpose)
                .collect::<Result<Vec<(String, String)>, _>>()?
        };
        for (old, new) in moves {
            if let (Ok(old), Ok(new)) = (old.parse(), new.parse()) {
                info!(profile = %old, "completing the change of the id of a profile");
                self.move_profile(&old, &new)?;
            }
        }
        Ok(())
    }

    /// Moves all that is kept under the id `old` to `new`, whose row was written before. It
    /// can be done again after a power cut at any step.
    fn move_profile(&self, old: &ProfileId, new: &ProfileId) -> Result<()> {
        self.settle_saves_of(old)?;
        for directory in self.directories_of_profiles() {
            move_dir(&directory, &old.to_string(), &new.to_string())?;
        }
        let mut db = self.db();
        let transaction = db.transaction()?;
        let (from, to) = (old.to_string(), new.to_string());
        let player = transaction
            .query_row(
                "SELECT ids, look FROM home_profiles WHERE profile = ?1 AND shared = 1",
                [&from],
                |row| {
                    decoded(
                        row.get::<_, String>(0)
                            .and_then(|ids| Ok((ids, row.get::<_, String>(1)?))),
                    )
                },
            )
            .optional()?
            .flatten();
        // The others still have the player, who is no longer one of this console.
        if let Some((ids, look)) = player {
            transaction.execute(
                "INSERT INTO home_players (ids, look, declined) VALUES (?1, ?2, 1)",
                [ids, look],
            )?;
        }
        // What this console tells of itself stays with the profile, and what the others told
        // stays with the player of the home.
        transaction.execute("DELETE FROM home_profiles WHERE profile = ?1", [&from])?;
        transaction.execute("UPDATE profiles SET id = ?2 WHERE id = ?1", [&from, &to])?;
        transaction.execute(
            "UPDATE plays SET profile = ?2 WHERE profile = ?1",
            [&from, &to],
        )?;
        transaction.execute(
            "UPDATE activity_sessions SET profile = ?2 WHERE profile = ?1",
            [&from, &to],
        )?;
        transaction.execute(
            "UPDATE activity_off SET profile = ?2 WHERE profile = ?1",
            [&from, &to],
        )?;
        transaction.execute(
            "UPDATE themes SET profile = ?2 WHERE profile = ?1",
            [&from, &to],
        )?;
        transaction.execute(
            "UPDATE save_states SET profile = ?2 WHERE profile = ?1",
            [&from, &to],
        )?;
        achievements::move_profile(&transaction, &from, &to)?;
        transaction.execute(
            "INSERT INTO home_profiles (profile, shared, ids, look)
             VALUES (?1, 0, json_array(?1), NULL)",
            [&to],
        )?;
        transaction.execute("DELETE FROM profile_moves WHERE profile = ?1", [&from])?;
        transaction.commit()?;
        Ok(())
    }

    /// The directories that have one of each profile, named by its id.
    fn directories_of_profiles(&self) -> [PathBuf; 4] {
        [
            self.saves_dir().to_owned(),
            self.history.clone(),
            self.waiting_dir(),
            self.carried_dir(),
        ]
    }
}

/// Whose look a player has once a profile here and a player of the home are the same, when
/// neither has a better one.
#[derive(Clone, Copy)]
enum Prefer {
    Here,
    Home,
}

impl Players {
    fn holding(&self, id: &ProfileId) -> Option<&Absent> {
        self.absent.iter().find(|one| one.player.ids.contains(id))
    }
}

fn home_player(absent: &Absent) -> Option<HomePlayer> {
    Some(HomePlayer {
        id: *absent.player.ids.first()?,
        look: absent.player.look.value.clone(),
    })
}

/// Deletes the rows of a profile that leaves this console. The home still has the player,
/// whom this console does not ask about again.
pub(crate) fn forget_profile(db: &Connection, profile: &ProfileId) -> Result<()> {
    let id = profile.to_string();
    db.execute(
        "INSERT INTO home_players (ids, look, declined)
         SELECT ids, look, 1 FROM home_profiles WHERE profile = ?1 AND shared = 1",
        [&id],
    )?;
    db.execute("DELETE FROM home_profiles WHERE profile = ?1", [&id])?;
    db.execute("DELETE FROM save_states WHERE profile = ?1", [&id])?;
    Ok(())
}

/// Everyone of the home, the looks of the profiles brought up to date.
fn read_players(db: &Connection) -> Result<Players> {
    let mut players = Players::default();
    for profile in listed(db)? {
        if answer_of(db, &profile.id)? == Some(true) {
            players.shared.push(SharedProfile {
                profile: profile.id,
                ids: ids_of(db, &profile.id)?,
                look: look_of(db, &profile)?,
            });
        }
    }
    let mut statement = db.prepare("SELECT id, ids, look, declined FROM home_players")?;
    let rows = statement.query_map([], |row| {
        let row_id: i64 = row.get(0)?;
        let (Some(ids), Some(look)) = (read_json(row.get(1))?, read_json(row.get(2))?) else {
            return Ok(None);
        };
        Ok(Some(Absent {
            row: row_id,
            player: Player { ids, look },
            is_declined: decoded(row.get(3))?.unwrap_or_default(),
        }))
    })?;
    for absent in rows {
        players.absent.extend(absent?);
    }
    Ok(players)
}

/// Whether the player said that `profile` is of the home; `None` until then.
fn answer_of(db: &Connection, profile: &ProfileId) -> Result<Option<bool>> {
    Ok(db
        .query_row(
            "SELECT shared FROM home_profiles WHERE profile = ?1",
            [profile.to_string()],
            |row| decoded(row.get(0)),
        )
        .optional()?
        .flatten())
}

/// The ids that `profile` answers to, its own among them.
fn ids_of(db: &Connection, profile: &ProfileId) -> Result<BTreeSet<ProfileId>> {
    let ids: Option<BTreeSet<ProfileId>> = db
        .query_row(
            "SELECT ids FROM home_profiles WHERE profile = ?1",
            [profile.to_string()],
            |row| read_json(row.get(0)),
        )
        .optional()?
        .flatten();
    let mut ids = ids.unwrap_or_default();
    ids.insert(*profile);
    Ok(ids)
}

/// The look of `profile`. One that was changed here since it was last read gets a new
/// revision, whatever version of BathynomOS changed it.
fn look_of(db: &Connection, profile: &Profile) -> Result<Shared<PlayerLook>> {
    let known: Option<Shared<PlayerLook>> = db
        .query_row(
            "SELECT look FROM home_profiles WHERE profile = ?1",
            [profile.id.to_string()],
            |row| read_json(row.get(0)),
        )
        .optional()?
        .flatten();
    let now = shown(profile);
    match known {
        Some(known) if known.value == now => Ok(known),
        known => {
            let look = Shared {
                revision: Revision::from_all(known.iter().map(|known| &known.revision))?,
                value: now,
            };
            db.execute(
                "UPDATE home_profiles SET look = ?2 WHERE profile = ?1",
                params![profile.id.to_string(), to_json(&look)?],
            )?;
            Ok(look)
        }
    }
}

fn shown(profile: &Profile) -> PlayerLook {
    let (name, number) = match &profile.name {
        ProfileName::Chosen(name) => (Some(name.clone()), None),
        ProfileName::Default(number) => (None, Some(*number)),
    };
    PlayerLook {
        name,
        number,
        avatar: profile.avatar.clone(),
        theme: Some(&profile.theme)
            .filter(|theme| !theme.is_empty())
            .cloned(),
    }
}

/// Makes `profile` and `absent` the same player, with the ids and one look for both.
fn join(db: &Connection, profile: &Profile, absent: &Absent, prefer: Prefer) -> Result<()> {
    let here = look_of(db, profile)?;
    let home = &absent.player.look;
    let has_name = |look: &Shared<PlayerLook>| look.value.name.is_some();
    let is_home = match (has_name(&here), has_name(home)) {
        (true, false) => false,
        (false, true) => true,
        _ => matches!(prefer, Prefer::Home),
    };
    let (kept, left) = if is_home {
        (&home.value, &here.value)
    } else {
        (&here.value, &home.value)
    };
    let look = Shared {
        value: PlayerLook {
            // One that was chosen says more than none.
            theme: kept.theme.as_ref().or(left.theme.as_ref()).cloned(),
            ..kept.clone()
        },
        revision: Revision::from_all([&here.revision, &home.revision])?,
    };
    join_favourites(db, &profile.id, &absent.player.ids)?;
    let ids = &ids_of(db, &profile.id)? | &absent.player.ids;
    write_profile(db, &profile.id, true, &ids, &look)?;
    apply_look(db, &profile.id, &look.value)?;
    db.execute("DELETE FROM home_players WHERE id = ?1", [absent.row])?;
    Ok(())
}

fn write_profile(
    db: &Connection,
    profile: &ProfileId,
    is_shared: bool,
    ids: &BTreeSet<ProfileId>,
    look: &Shared<PlayerLook>,
) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO home_profiles (profile, shared, ids, look)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            profile.to_string(),
            is_shared,
            to_json(ids)?,
            to_json(look)?
        ],
    )?;
    Ok(())
}

/// Shows `look` on the profile of this console.
fn apply_look(db: &Connection, profile: &ProfileId, look: &PlayerLook) -> Result<()> {
    db.execute(
        "UPDATE profiles SET name = ?2, number = ?3, avatar = ?4 WHERE id = ?1",
        params![profile.to_string(), look.name, look.number, look.avatar],
    )?;
    match &look.theme {
        Some(theme) => db.execute(
            "INSERT OR REPLACE INTO themes (profile, theme) VALUES (?1, ?2)",
            params![profile.to_string(), theme],
        )?,
        None => db.execute(
            "DELETE FROM themes WHERE profile = ?1",
            [profile.to_string()],
        )?,
    };
    Ok(())
}

/// Takes in one player as another device knows them.
fn learn_player(db: &Connection, mut player: Player) -> Result<()> {
    let players = read_players(db)?;
    let known: Vec<_> = players
        .absent
        .iter()
        .filter(|absent| !absent.player.ids.is_disjoint(&player.ids))
        .collect();
    let mut is_declined = false;
    for absent in &known {
        player.ids.extend(&absent.player.ids);
        player.look = player.look.merged(&absent.player.look, |_| false);
        is_declined |= absent.is_declined;
    }
    if player.ids.len() > MAX_IDS || player.look.revision.ancestors.len() > MAX_ANCESTORS {
        warn!("a player has more ids than there are consoles");
        return Ok(());
    }
    let mut here = players
        .shared
        .iter()
        .filter(|shared| !shared.ids.is_disjoint(&player.ids));
    match (here.next(), here.next()) {
        (Some(_), Some(_)) => {
            // Two profiles of this console would share their saves.
            warn!("another device takes two profiles of this console for the same player");
        }
        (Some(shared), None) => {
            let ids = &shared.ids | &player.ids;
            let look = shared.look.merged(&player.look, |_| false);
            if ids != shared.ids || look != shared.look {
                write_profile(db, &shared.profile, true, &ids, &look)?;
                apply_look(db, &shared.profile, &look.value)?;
            }
            for absent in &known {
                join_favourites(db, &shared.profile, &absent.player.ids)?;
                db.execute("DELETE FROM home_players WHERE id = ?1", [absent.row])?;
            }
        }
        (None, _) => {
            if let [only] = known[..]
                && only.player == player
            {
                return Ok(());
            }
            if known.is_empty() && players.absent.len() >= MAX_PLAYERS {
                warn!("the home has more players than this console passes on");
                return Ok(());
            }
            for absent in &known {
                db.execute("DELETE FROM home_players WHERE id = ?1", [absent.row])?;
            }
            db.execute(
                "INSERT INTO home_players (ids, look, declined) VALUES (?1, ?2, ?3)",
                params![to_json(&player.ids)?, to_json(&player.look)?, is_declined],
            )?;
        }
    }
    Ok(())
}

/// Whether another device can have such a player.
fn is_valid(player: &Player) -> bool {
    let look = &player.look.value;
    let is_name = |name: &String| {
        name.trim() == name
            && (1..=MAX_PROFILE_NAME).contains(&name.chars().count())
            && !name.contains(|c: char| c.is_control() || is_bidi_format(c))
    };
    let is_asset = |name: &String| {
        name.len() <= MAX_ASSET_NAME
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'/' | b'.'))
            && !name.split('/').any(|part| part == "..")
            && !name.starts_with('/')
    };
    let is_theme = |name: &String| !name.is_empty() && is_asset(name);
    (1..=MAX_IDS).contains(&player.ids.len())
        && player.look.revision.ancestors.len() <= MAX_ANCESTORS
        && is_asset(&look.avatar)
        && look.theme.as_ref().is_none_or(is_theme)
        && match (&look.name, look.number) {
            (Some(name), None) => is_name(name),
            (None, Some(number)) => number > 0,
            _ => false,
        }
}

/// Moves the directory `old` of `parent` to `new`, if it is still there.
fn move_dir(parent: &Path, old: &str, new: &str) -> io::Result<()> {
    match fs::rename(parent.join(old), parent.join(new)) {
        Ok(()) => sync_dir(parent),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            error!(parent = %parent.display(), %error, "cannot move what a profile has");
            Err(error)
        }
    }
}

/// A value kept as JSON in a column, or `None`, logged, when it is damaged.
pub(super) fn read_json<T: DeserializeOwned>(
    text: rusqlite::Result<Option<String>>,
) -> rusqlite::Result<Option<T>> {
    let text = decoded(text)?.flatten();
    Ok(text.and_then(|text| {
        serde_json::from_str(&text)
            .inspect_err(|error| warn!(%error, "damaged value in the library database"))
            .ok()
    }))
}

pub(super) fn to_json(value: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(value).map_err(io::Error::from)?)
}
