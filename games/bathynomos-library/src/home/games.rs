//! The games of the home: the list that this console tells of its own, the last lists of the
//! others, and the files that it gives
//! ([ADR 0070](../../../../docs/adr/0070-one-home-of-paired-devices.md#all-the-players-games-on-one-page)).
//!
//! A game is told by its files, whose digests take minutes to work out for a large one. That
//! is done once, by [`Library::list_games`], and kept in the table `game_states` with what
//! the file system said of the game: until then the others do not see the game.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bathynomos_games::{GameId, ProfileId, SystemId};
use bathynomos_peer::{
    ANSWER_LIMIT, GameKey, GameList, GameOffer, Item, ListedGame, PublicKey, Statement,
};
use bathynomos_save::{Contents, Digest, Entry, Part};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tracing::{error, info, warn};

use super::digest_of;
use super::players::{read_json, to_json};
use super::received::is_acceptable;
use super::sent_games::shown_game;
use super::sources::Sources;
use crate::additions::{self, Unchanged};
use crate::library::{Error, Game, IN_LIBRARY, Library, Result, decoded, lock, unix_seconds};
use crate::system_software;

/// The games that a device tells of at most.
const MAX_GAMES: usize = 20_000;

/// Characters of the name of a system or of a format that this version may not know.
const MAX_WORD: usize = 64;

/// Bytes of the list of the files of a game: it goes in one message, with room for the rest.
const MAX_DESCRIPTION: usize = ANSWER_LIMIT - (1 << 20);

/// The games that are asked for at once at most.
pub(super) const MAX_WANTED: usize = 1000;

/// What the directory of a game has beside its files: its cover, what an import noted, what
/// was added, which [`GameRecord`] tells, and the way back to a version before (ADR 0055),
/// which stays on the console that made it.
const BESIDE: [&str; 7] = [
    "cover.png",
    "cover.jpg",
    "sha1",
    system_software::REGION_FILE,
    "store.json",
    additions::FILE,
    additions::PREVIOUS_DIR,
];

/// What the files of a game cannot tell.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GameRecord {
    pub extension: String,
    /// For a game of several files, the path of the one that its engine opens, below their
    /// directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// Whether an installer wrote them.
    pub is_setup: bool,
    /// What they are, for a game that an installer wrote or that something changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<additions::State>,
}

/// The directories of the last games that were given, and the paths of their files: a game of
/// many files is asked for in many requests.
pub(super) type Given = HashMap<GameKey, Arc<Sources>>;

/// The games whose paths are held at once.
const MAX_HELD: usize = 8;

/// Whether this console could run a game of another device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CanRun {
    Yes,
    /// The machine cannot, or has no engine for it.
    No,
    /// This version does not know its system or the format of its saves.
    NeedsNewerVersion,
}

/// A game that devices of the home have and this console does not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ElsewhereGame {
    pub game: GameId,
    pub title: String,
    /// `None` for one that this version does not know.
    pub system: Option<SystemId>,
    pub can_run: CanRun,
    /// More than one where a disc or an update makes a difference: the player picks one.
    pub versions: Vec<ElsewhereVersion>,
    /// What the profiles of this console did with it, on whichever console.
    pub plays: Vec<ElsewherePlay>,
}

/// What a profile did with a game, on all the consoles of the home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ElsewherePlay {
    pub profile: ProfileId,
    pub time: Duration,
    pub last: SystemTime,
    /// The console where it was played last.
    pub console: PublicKey,
}

/// A game as some devices have it, with the same files on each.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ElsewhereVersion {
    pub key: GameKey,
    /// In bytes.
    pub size: u64,
    /// When the first of the devices got it, by its clock, in seconds since 1970.
    pub added: i64,
    pub devices: Vec<PublicKey>,
    /// Whether it was asked for here, and is not here yet.
    pub is_wanted: bool,
    /// Its small cover, by its digest.
    pub(super) cover: Option<Digest>,
}

/// What this console told of a game when its files were last read.
struct State {
    seen: String,
    version: Digest,
    cover: Option<Digest>,
}

impl Library {
    /// Works out what the other devices are told of the games that are new or changed, until
    /// `is_stopped`. Reads their files: call it off the UI thread, once the library is open
    /// and after an import or a removal. True when the list of the games changed.
    pub fn list_games(&self, is_stopped: &dyn Fn() -> bool) -> Result<bool> {
        let before = self.own_games()?.revision;
        let mut present = BTreeSet::new();
        for game in self.games()? {
            if is_stopped() {
                return Ok(self.own_games()?.revision != before);
            }
            present.insert(game.id.to_string());
            self.read_game(&game)?;
        }
        self.forget_states_but(&present)?;
        self.tidy_covers()?;
        Ok(self.own_games()?.revision != before)
    }

    /// Works out what the others are told of `game`, unless that is known.
    pub(super) fn read_game(&self, game: &Game) -> Result<()> {
        let Some(directory) = self.directory_given(game) else {
            return Ok(());
        };
        // The game can be removed meanwhile.
        let Some(seen) = seen(&directory, game)? else {
            return Ok(());
        };
        if self.was_seen(&game.id, &seen)? {
            return Ok(());
        }
        let contents = match contents_of(&directory, game) {
            Ok(contents) => {
                let is_short = to_json(&contents)?.len() <= MAX_DESCRIPTION;
                let record = match self.record_of(game) {
                    Ok(record) => record.filter(|_| is_short),
                    Err(error) => {
                        warn!(game = %game.id, %error, "cannot tell what a game is made of");
                        return Ok(());
                    }
                };
                Some(contents).filter(|contents| {
                    record.is_some_and(|record| is_acceptable(game.system, contents, &record))
                })
            }
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::InvalidData => {
                warn!(game = %game.id, %error, "a game has files that cannot be sent");
                None
            }
            Err(error) => {
                warn!(game = %game.id, %error, "a game cannot be read");
                return Ok(());
            }
        };
        if contents.is_none() {
            info!(game = %game.id, "a game stays on this console");
        }
        self.remember_state(game, &seen, contents.as_ref())
    }

    /// Notes what `game` holds, or that it cannot leave this console.
    fn remember_state(&self, game: &Game, seen: &str, contents: Option<&Contents>) -> Result<()> {
        let _covers = lock(&self.home.covers);
        let cover = match contents {
            Some(_) => self.make_small_cover(game.cover.clone())?,
            None => None,
        };
        let version = contents.map(|contents| contents.digest().to_string());
        self.db().execute(
            "INSERT OR REPLACE INTO game_states (game, seen, version, contents, cover)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                game.id.to_string(),
                seen,
                version.unwrap_or_default(),
                contents.map(to_json).transpose()?.unwrap_or_default(),
                cover.map(|cover| cover.to_string()),
            ],
        )?;
        Ok(())
    }

    /// Notes what a game that was just received holds, which was checked.
    pub(super) fn remember_received(&self, game: &Game, contents: &Contents) -> Result<()> {
        let Some(directory) = self.directory_given(game) else {
            return Ok(());
        };
        match seen(&directory, game)? {
            Some(seen) => self.remember_state(game, &seen, Some(contents)),
            None => Ok(()),
        }
    }

    fn was_seen(&self, game: &GameId, seen: &str) -> Result<bool> {
        let db = self.db();
        let mut statement =
            db.prepare("SELECT 1 FROM game_states WHERE game = ?1 AND seen = ?2")?;
        Ok(statement.exists([&game.to_string(), seen])?)
    }

    /// Whether its files, as they are now, were read and cannot leave this console.
    pub(super) fn was_read_as_staying(&self, game: &Game) -> Result<bool> {
        let Some(directory) = self.directory_given(game) else {
            return Ok(false);
        };
        let Some(seen) = seen(&directory, game)? else {
            return Ok(false);
        };
        Ok(self.was_seen(&game.id, &seen)? && self.state_of(&game.id)?.is_none())
    }

    /// Forgets what was told of the games that are gone.
    fn forget_states_but(&self, present: &BTreeSet<String>) -> Result<()> {
        let db = self.db();
        let known: Vec<String> = db
            .prepare("SELECT game FROM game_states")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for game in known.iter().filter(|game| !present.contains(*game)) {
            db.execute("DELETE FROM game_states WHERE game = ?1", [game])?;
        }
        Ok(())
    }

    /// The list that this console tells of its games.
    pub(super) fn own_games(&self) -> Result<GameList> {
        let mut games = Vec::new();
        if self.shows_games()? {
            for game in self.games()? {
                if let Some(listed) = self.listed(&game)? {
                    games.push(listed);
                }
            }
        }
        games.sort_by(|a, b| a.key.cmp(&b.key));
        games.truncate(MAX_GAMES);
        let listed = digest_of(&games)?;
        let revision = self.with_own(|own| own.games_revision(listed))?;
        Ok(GameList { revision, games })
    }

    /// What the others are told of `game`; `None` when it cannot leave this console, or when
    /// its files were not read yet.
    pub(super) fn listed(&self, game: &Game) -> Result<Option<ListedGame>> {
        let Some(directory) = self.directory_given(game) else {
            return Ok(None);
        };
        let state = self.state_of(&game.id)?;
        let Some(state) = state.filter(|_| directory.is_dir()) else {
            return Ok(None);
        };
        if seen(&directory, game)?.as_ref() != Some(&state.seen) {
            return Ok(None);
        }
        Ok(Some(ListedGame {
            key: GameKey {
                game: game.id,
                version: state.version,
            },
            title: game.title.clone(),
            system: game.system.as_str().to_owned(),
            size: game.size,
            added: unix_seconds(game.added),
            cover: state.cover,
            // Every engine writes the first format of its system.
            save_format: None,
        }))
    }

    /// The directory of a game that may leave this console; a drive that is away gives nothing.
    fn directory_given(&self, game: &Game) -> Option<PathBuf> {
        if !game.can_leave() {
            return None;
        }
        Some(self.root_of(game.place)?.game_dir(&game.id))
    }

    fn state_of(&self, game: &GameId) -> Result<Option<State>> {
        Ok(self
            .db()
            .query_row(
                "SELECT seen, version, cover FROM game_states WHERE game = ?1",
                [game.to_string()],
                |row| {
                    let version = decoded(row.get::<_, String>(1))?;
                    let cover = decoded(row.get::<_, Option<String>>(2))?.flatten();
                    let state = decoded(row.get(0))?.zip(version.and_then(|v| v.parse().ok()));
                    Ok(state.map(|(seen, version)| State {
                        seen,
                        version,
                        cover: cover.and_then(|cover| cover.parse().ok()),
                    }))
                },
            )
            .optional()?
            .flatten())
    }

    /// Whether this console has a game in this version, and may give it.
    pub(super) fn listed_here(&self, key: &GameKey) -> Result<bool> {
        let Some(game) = self.game(&key.game)? else {
            return Ok(false);
        };
        Ok(self.listed(&game)?.is_some_and(|listed| listed.key == *key))
    }

    /// The game `key` with all that another console needs, and the directory of its files.
    pub(super) fn offer_game(&self, key: &GameKey) -> Result<Option<(GameOffer, PathBuf)>> {
        let Some(game) = self.game(&key.game)? else {
            return Ok(None);
        };
        let Some(listed) = self.listed(&game)?.filter(|listed| listed.key == *key) else {
            return Ok(None);
        };
        let Some(directory) = self.directory_given(&game) else {
            return Ok(None);
        };
        let contents: Option<Contents> = self
            .db()
            .query_row(
                "SELECT contents FROM game_states WHERE game = ?1",
                [game.id.to_string()],
                |row| read_json(row.get(0)),
            )
            .optional()?
            .flatten();
        let Some(contents) = contents.filter(|contents| contents.digest() == key.version) else {
            return Ok(None);
        };
        let record = match self.record_of(&game) {
            Ok(Some(record)) => record,
            Ok(None) => return Ok(None),
            Err(error) => {
                warn!(game = %game.id, %error, "cannot tell what a game is made of");
                return Ok(None);
            }
        };
        let record = match serde_json::to_value(record).map_err(io::Error::from)? {
            Value::Object(record) => record,
            _ => Map::new(),
        };
        let offer = GameOffer {
            listed,
            contents,
            record,
        };
        Ok(Some((offer, directory)))
    }

    /// `None` when the files of `game` are away.
    fn record_of(&self, game: &Game) -> Result<Option<GameRecord>, Unchanged> {
        let (Some(files), Some(directory)) = (&game.files, self.directory_given(game)) else {
            return Ok(None);
        };
        let entry = files.content_dir.as_ref().and_then(|directory| {
            let entry = files.content.strip_prefix(directory).ok()?;
            entry.to_str().map(str::to_owned)
        });
        let extension = files.content.extension().and_then(|end| end.to_str());
        Ok(Some(GameRecord {
            extension: extension.unwrap_or_default().to_owned(),
            entry,
            is_setup: game.installed,
            state: additions::State::read(&directory)?,
        }))
    }

    /// Where the files of a game that this console gives are.
    pub(super) fn game_sources(&self, key: &GameKey) -> Result<Option<Arc<Sources>>> {
        let Some(game) = self.game(&key.game)? else {
            return Ok(None);
        };
        if self.listed(&game)?.is_none_or(|listed| listed.key != *key) {
            return Ok(None);
        }
        if let Some(given) = lock(&self.home.given).get(key) {
            return Ok(Some(Arc::clone(given)));
        }
        let Some((offer, directory)) = self.offer_game(key)? else {
            return Ok(None);
        };
        let given = Arc::new(Sources::of(directory, &offer.contents));
        let mut held = lock(&self.home.given);
        if held.len() >= MAX_HELD {
            held.clear();
        }
        held.insert(key.clone(), Arc::clone(&given));
        Ok(Some(given))
    }

    /// The last list of games of `device`, or that of this console, as its device signed it.
    pub(super) fn games_of(&self, device: &PublicKey) -> Result<Option<Statement>> {
        if self.home_key()? == *device {
            let list = self.own_games()?;
            return self.with_own(|own| own.sign_games(&list)).map(Some);
        }
        Ok(read_list(&self.db(), device)?)
    }

    /// The revision of the list of each device that this console knows, its own among them.
    pub(super) fn game_revisions(&self) -> Result<BTreeMap<PublicKey, u64>> {
        let mut revisions = BTreeMap::from([(self.home_key()?, self.own_games()?.revision)]);
        let db = self.db();
        // One that cannot be read is asked for again.
        let mut statement = db.prepare("SELECT device, revision, games FROM home_games")?;
        let rows = statement.query_map([], |row| {
            let device = decoded(row.get::<_, String>(0))?.and_then(|key| key.parse().ok());
            let list: Option<Statement> = read_json(row.get(2))?;
            Ok(device
                .zip(decoded(row.get::<_, i64>(1))?)
                .filter(|_| list.is_some()))
        })?;
        for row in rows {
            if let Some((device, revision)) = row? {
                revisions.insert(device, revision.cast_unsigned());
            }
        }
        Ok(revisions)
    }

    /// Takes in the list of the games of `device`, as it told it or as another passes it on.
    pub(super) fn learn_games(&self, device: &PublicKey, signed: &Statement) -> Result<()> {
        let said = GameList::said_by(device, signed);
        let is_own = *device == self.home_key()?;
        if let Some(list) = said.as_ref().filter(|_| is_own) {
            return self.with_own(|own| own.pass_games_revision(list.revision));
        }
        let is_known = self.with_own(|own| {
            Ok(own.list.device(device).is_some() && !own.keys().contains(device))
        })?;
        let Some(list) = said.filter(|list| is_known && list.games.len() <= MAX_GAMES) else {
            warn!(%device, "refusing a list of games");
            return Ok(());
        };
        {
            let db = self.db();
            // Only the device changes its list, so the later one is its own.
            db.execute(
                "INSERT INTO home_games (device, revision, games) VALUES (?1, ?2, ?3)
                 ON CONFLICT (device) DO UPDATE SET revision = excluded.revision,
                     games = excluded.games WHERE excluded.revision > revision",
                params![
                    device.to_string(),
                    i64::try_from(list.revision).unwrap_or(i64::MAX),
                    to_json(signed)?
                ],
            )?;
        }
        self.tidy_covers()
    }

    /// Forgets the games of the devices that are no longer in the home, and when they were
    /// seen. What was played on them stays. They are out whether this is done or not, so a
    /// failure is only logged.
    pub(super) fn forget_absent_devices(&self) {
        if let Err(error) = self.delete_absent_devices() {
            error!(%error, "the games of a device that left the home stay for now");
        }
    }

    fn delete_absent_devices(&self) -> Result<()> {
        let present: BTreeSet<_> = self.with_own(|own| {
            let devices = own.list.devices();
            Ok(devices.map(|device| device.key.to_string()).collect())
        })?;
        {
            let db = self.db();
            for table in ["home_games", "home_devices"] {
                let known: Vec<String> = db
                    .prepare(&format!("SELECT device FROM {table}"))?
                    .query_map([], |row| row.get(0))?
                    .collect::<Result<_, _>>()?;
                for device in known.iter().filter(|device| !present.contains(*device)) {
                    db.execute(&format!("DELETE FROM {table} WHERE device = ?1"), [device])?;
                }
            }
        }
        self.tidy_covers()
    }

    /// The games that the other devices have and this console does not, one entry for each,
    /// for the page of all the games. `can_run` says whether the machine and its engines run
    /// the games of a system.
    pub fn games_elsewhere(
        &self,
        can_run: &dyn Fn(SystemId) -> bool,
    ) -> Result<Vec<ElsewhereGame>> {
        let here: BTreeSet<GameId> = self.games()?.into_iter().map(|game| game.id).collect();
        let ids = self.other_ids()?;
        let wanted: BTreeSet<GameKey> = self.wanted_games()?.into_iter().collect();
        let mut plays = self.plays_everywhere()?;
        let mut elsewhere: BTreeMap<GameId, ElsewhereGame> = BTreeMap::new();
        let mut versions: BTreeMap<GameKey, ElsewhereVersion> = BTreeMap::new();
        for (device, list) in self.known_lists()? {
            for listed in list.games {
                if here.contains(&ids.here(&listed.key.game)) {
                    continue;
                }
                let system: Option<SystemId> = listed.system.parse().ok();
                let runs = match system {
                    Some(system) if listed.save_format.is_none() => match can_run(system) {
                        true => CanRun::Yes,
                        false => CanRun::No,
                    },
                    _ => CanRun::NeedsNewerVersion,
                };
                elsewhere
                    .entry(listed.key.game)
                    .or_insert_with(|| ElsewhereGame {
                        game: listed.key.game,
                        title: listed.title.clone(),
                        system,
                        can_run: runs,
                        versions: Vec::new(),
                        plays: plays
                            .remove(&ids.here(&listed.key.game))
                            .unwrap_or_default(),
                    });
                let version =
                    versions
                        .entry(listed.key.clone())
                        .or_insert_with(|| ElsewhereVersion {
                            is_wanted: wanted.contains(&listed.key),
                            key: listed.key,
                            size: listed.size,
                            added: listed.added,
                            devices: Vec::new(),
                            cover: listed.cover,
                        });
                version.added = version.added.min(listed.added);
                version.devices.push(device);
            }
        }
        for version in versions.into_values() {
            if let Some(game) = elsewhere.get_mut(&version.key.game) {
                game.versions.push(version);
            }
        }
        Ok(elsewhere.into_values().collect())
    }

    /// Asks for a game of another device. It is taken from whichever has it when one answers,
    /// and only a game that was asked for here is taken at all. False when too many are.
    pub fn want_game(&self, game: &GameKey) -> Result<bool> {
        let lists = self.known_lists()?;
        let mut listed = lists.iter().flat_map(|(_, list)| &list.games);
        let title = listed
            .find(|listed| listed.key == *game)
            .map_or("", |listed| &listed.title);
        let wanted = self.wanted_games()?;
        if wanted.contains(game) {
            return Ok(true);
        }
        if wanted.len() >= MAX_WANTED {
            return Ok(false);
        }
        self.db().execute(
            "INSERT INTO wanted_games (game, version, title) VALUES (?1, ?2, ?3)
             ON CONFLICT DO NOTHING",
            [&game.game.to_string(), &game.version.to_string(), title],
        )?;
        Ok(true)
    }

    /// The title that a game had when it was asked for: its console may be out of the home, or
    /// list it no more.
    pub fn wanted_title(&self, game: &GameKey) -> Result<Option<String>> {
        let title = self
            .db()
            .query_row(
                "SELECT title FROM wanted_games WHERE game = ?1 AND version = ?2",
                [game.game.to_string(), game.version.to_string()],
                |row| decoded(row.get(0)),
            )
            .optional()?;
        Ok(title.flatten())
    }

    /// The game that another console knows as `game`, if it is here, where a set of discs may
    /// have another id.
    pub fn game_known_as(&self, game: &GameId) -> Result<Option<Game>> {
        self.game(&self.other_ids()?.here(game))
    }

    /// No longer asks for a game. What was received of it is deleted.
    pub fn unwant_game(&self, game: &GameKey) -> Result<()> {
        self.db().execute(
            "DELETE FROM wanted_games WHERE game = ?1 AND version = ?2",
            [game.game.to_string(), game.version.to_string()],
        )?;
        self.forget_senders()?;
        self.drop_incoming(&Item::Game(game.clone()))
    }

    /// No longer asks for the games that are here now, whichever way they came.
    pub(super) fn forget_answered_wishes(&self) -> Result<()> {
        self.db().execute(
            &format!(
                "DELETE FROM wanted_games WHERE game IN (SELECT id FROM games WHERE {IN_LIBRARY})"
            ),
            [],
        )?;
        self.forget_senders()
    }

    /// Forgets who sent the games that are no longer asked for.
    fn forget_senders(&self) -> Result<()> {
        self.db().execute(
            "DELETE FROM sent_games WHERE (game, version) NOT IN
                 (SELECT game, version FROM wanted_games)",
            [],
        )?;
        Ok(())
    }

    /// The games that were asked for here and have not come.
    pub fn wanted_games(&self) -> Result<Vec<GameKey>> {
        let db = self.db();
        let mut statement =
            db.prepare("SELECT game, version FROM wanted_games ORDER BY game, version")?;
        let rows = statement.query_map([], |row| {
            let game = decoded(row.get::<_, String>(0))?.and_then(|game| game.parse().ok());
            let version = decoded(row.get::<_, String>(1))?.and_then(|digest| digest.parse().ok());
            Ok(game
                .zip(version)
                .map(|(game, version)| GameKey { game, version }))
        })?;
        let wanted: Result<Vec<_>, _> = rows.filter_map(Result::transpose).collect();
        Ok(wanted?)
    }

    /// The digest of the small cover of a game that is here or that a device told of.
    pub(super) fn listed_cover(&self, key: &GameKey) -> Result<Option<Digest>> {
        if let Some(state) = self.state_of(&key.game)?
            && state.version == key.version
        {
            return Ok(state.cover);
        }
        let lists = self.known_lists()?;
        let mut listed = lists.iter().flat_map(|(_, list)| &list.games);
        Ok(listed
            .find(|game| game.key == *key)
            .and_then(|game| game.cover))
    }

    /// The digests of the small covers of every game that is known.
    pub(super) fn known_covers(&self) -> Result<BTreeSet<Digest>> {
        let mut covers = BTreeSet::new();
        for (_, list) in self.known_lists()? {
            covers.extend(list.games.iter().filter_map(|game| game.cover));
        }
        let db = self.db();
        let mut statement = db.prepare("SELECT cover FROM game_states")?;
        let rows = statement.query_map([], |row| {
            decoded(row.get::<_, Option<String>>(0)).map(Option::flatten)
        })?;
        for row in rows {
            covers.extend(row?.and_then(|cover| cover.parse::<Digest>().ok()));
        }
        Ok(covers)
    }

    /// The last list of games of another device, as this version can show it.
    pub(super) fn known_list(&self, device: &PublicKey) -> Result<Option<GameList>> {
        Ok(read_list(&self.db(), device)?.and_then(|signed| listed_in(&signed)))
    }

    fn known_lists(&self) -> Result<Vec<(PublicKey, GameList)>> {
        let db = self.db();
        let devices: Vec<Option<String>> = db
            .prepare("SELECT device FROM home_games ORDER BY device")?
            .query_map([], |row| decoded(row.get(0)))?
            .collect::<Result<_, _>>()?;
        let mut lists = Vec::new();
        for device in devices.into_iter().flatten() {
            let Ok(device) = device.parse() else {
                continue;
            };
            if let Some(list) = read_list(&db, &device)?.and_then(|signed| listed_in(&signed)) {
                lists.push((device, list));
            }
        }
        Ok(lists)
    }
}

fn read_list(db: &rusqlite::Connection, device: &PublicKey) -> rusqlite::Result<Option<Statement>> {
    Ok(db
        .query_row(
            "SELECT games FROM home_games WHERE device = ?1",
            [device.to_string()],
            |row| read_json(row.get(0)),
        )
        .optional()?
        .flatten())
}

/// The games that a list names, which was checked when it came, with titles that can be shown.
fn listed_in(signed: &Statement) -> Option<GameList> {
    let mut list: GameList = serde_json::from_str(&signed.body).ok()?;
    list.games = list.games.into_iter().filter_map(shown_game).collect();
    Some(list)
}

/// Whether the list of another device can name such a game. The system and the format of the
/// saves may be ones that only a newer version knows.
pub(super) fn is_listable(game: &ListedGame) -> bool {
    let is_word = |word: &str| {
        (1..=MAX_WORD).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_graphic())
    };
    game.title.len() <= 4 * bathynomos_games::TITLE_LIMIT
        && is_word(&game.system)
        && game.save_format.as_deref().is_none_or(is_word)
        && i64::try_from(game.size).is_ok()
}

/// What the file system says of a game, whose files never change in place: a new version comes
/// in a new directory. `None` once it is gone.
fn seen(directory: &Path, game: &Game) -> io::Result<Option<String>> {
    let said = |path: &Path| -> io::Result<Option<(u64, i64, i64)>> {
        match fs::metadata(path) {
            Ok(data) => Ok(Some((data.ino(), data.ctime(), data.ctime_nsec()))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    };
    let Some(files) = said(directory)? else {
        return Ok(None);
    };
    let cover = match &game.cover {
        Some(cover) => said(cover)?,
        None => None,
    };
    Ok(Some(format!("{files:?} {cover:?} {}", game.size)))
}

/// The files of a game, by their paths in its directory.
fn contents_of(directory: &Path, game: &Game) -> Result<Contents> {
    if let Some(files) = &game.files
        && files.content_dir.is_none()
        && let Some(name) = files.content.file_name().and_then(|name| name.to_str())
    {
        // The id of a game of one file is its digest.
        let file = Entry::File {
            digest: Digest::from_bytes(*game.id.as_bytes()),
            size: fs::metadata(&files.content)?.len(),
            is_executable: false,
            meaning: None,
        };
        let contents = BTreeMap::from([(name.to_owned(), file)]);
        let contents = Contents::try_from(contents);
        return Ok(contents.map_err(|it| io::Error::new(io::ErrorKind::InvalidData, it))?);
    }
    Ok(Contents::read(directory, |path| {
        Ok(match BESIDE.contains(&path) {
            true => Part::None,
            false => Part::Whole,
        })
    })?)
}
