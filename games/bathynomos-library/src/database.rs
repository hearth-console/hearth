//! The file of the library database: its schema, how it is opened, and what happens to a
//! damaged one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{
    Connection, ErrorCode, MAIN_DB, OptionalExtension, Rows, Statement, ffi, params_from_iter,
};
use tracing::{error, warn};

use crate::library::{Result, sync_dir};

/// Version of the database schema this version writes. Schema changes are additive (new
/// tables, new columns with defaults) and in SQL the SQLite of the previous version parses,
/// so that a version rolled back to reads and writes a database a newer version created.
const SCHEMA: i64 = 1;

/// `disc_files` keeps the SHA-256 of the data files of a game on discs in one value, so that
/// damage never leaves a part of them, which another set would complete.
///
/// `is_setup` says that an installer wrote the files of a game. `programs` lists the games that
/// a recipe installed, with what each is, where its recipe came from, which revision it was and
/// whether it can be used by touch alone, and `slow_games` those that the console did not keep
/// up with the last times they were played.
///
/// `additions` has the digest of all that was ever added to a game, itself told by its id.
/// `installed` is about the console's own storage. A game on a drive is in `drive_games`
/// instead.
///
/// `themes` holds the theme of each profile whose player chose one.
///
/// `activity_sessions` has each session of each profile, `activity_titles` what each was spent
/// on, and `activity_off` the profiles that keep none (ADR 0109). Like `plays`, they declare no
/// reference.
///
/// `transfers` never gives an id twice, since partial files are named after it, unless a repair
/// lost the last rows. `transfers_first` holds those that the player put before the others, the
/// last one put there first.
/// `achievement_types` holds what some achievements of a list show of their game being beaten.
/// `achievement_games` holds the key by which a source of achievements knows a game, null for
/// one it cannot know. `achievements` are the lists by that key, which several games can
/// share, and `achievement_lists` those that a profile got for its account. The id of an
/// achievement is its own in the whole of its source. `achievement_conditions` are those of
/// RetroAchievements, by its digests, each list as the compressed file of an engine. A row of
/// `achievement_accounts` without a token is that of a player who has to sign in again.
///
/// The tables of the home (`crate::home`) hold what the other devices told, and what tells
/// the revision of a value from one that was changed since. All of it comes again from the
/// others, or is asked again, once it is lost, but for `layouts`, the buttons of the games, of
/// a console that has no home. `save_states` and `game_states` are what a save and a game held
/// when their files were last read, and `profile_moves` the profiles whose id is being
/// changed, with the new one.
///
/// `plays` declares no reference, so that a history outlives a damaged row of its profile or
/// game, which the library writes anew; nor do the accounts, lists, unlocks and progress of
/// the profiles in achievements. The index of removed profiles is there for
/// `integrity_check`, which sees a damaged `removed` disagree with it.
const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS games (
    id TEXT PRIMARY KEY,
    system TEXT NOT NULL,
    title TEXT NOT NULL,
    extension TEXT NOT NULL,
    entry TEXT,
    cover TEXT,
    size INTEGER NOT NULL,
    added INTEGER NOT NULL,
    is_setup INTEGER NOT NULL,
    installed INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS sources (
    name TEXT NOT NULL,
    size INTEGER NOT NULL,
    game TEXT NOT NULL REFERENCES games (id),
    PRIMARY KEY (name, size)
) STRICT;
CREATE TABLE IF NOT EXISTS disc_files (
    game TEXT PRIMARY KEY REFERENCES games (id),
    digests BLOB NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS programs (
    game TEXT PRIMARY KEY REFERENCES games (id),
    kind TEXT NOT NULL,
    origin TEXT NOT NULL,
    revision INTEGER NOT NULL,
    touch INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS additions (
    digest TEXT PRIMARY KEY,
    game TEXT NOT NULL REFERENCES games (id)
) STRICT;
CREATE TABLE IF NOT EXISTS slow_games (
    game TEXT PRIMARY KEY REFERENCES games (id)
) STRICT;
CREATE TABLE IF NOT EXISTS drives (
    id TEXT PRIMARY KEY,
    model TEXT NOT NULL,
    size INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS drive_games (
    game TEXT PRIMARY KEY REFERENCES games (id),
    drive TEXT NOT NULL REFERENCES drives (id)
) STRICT;
CREATE TABLE IF NOT EXISTS kept_files (
    copy TEXT NOT NULL,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    sha256 BLOB NOT NULL,
    sha1 BLOB NOT NULL,
    PRIMARY KEY (copy, path)
) STRICT;
CREATE TABLE IF NOT EXISTS profiles (
    id TEXT PRIMARY KEY,
    name TEXT,
    number INTEGER,
    avatar TEXT NOT NULL,
    created INTEGER NOT NULL,
    shows_achievements INTEGER NOT NULL DEFAULT 0,
    current INTEGER NOT NULL DEFAULT 0,
    removed INTEGER NOT NULL DEFAULT 0,
    CHECK ((name IS NULL) <> (number IS NULL))
) STRICT;
CREATE INDEX IF NOT EXISTS removed_profiles ON profiles (id) WHERE removed <> 0;
CREATE TABLE IF NOT EXISTS themes (
    profile TEXT PRIMARY KEY,
    theme TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS plays (
    profile TEXT NOT NULL,
    game TEXT NOT NULL,
    favourite INTEGER NOT NULL DEFAULT 0,
    play_seconds INTEGER NOT NULL DEFAULT 0,
    last_played INTEGER,
    PRIMARY KEY (profile, game)
) STRICT;
CREATE TABLE IF NOT EXISTS activity_sessions (
    profile TEXT NOT NULL,
    kind TEXT NOT NULL,
    item TEXT NOT NULL,
    started INTEGER NOT NULL,
    ended INTEGER NOT NULL,
    seconds INTEGER NOT NULL,
    ahead INTEGER NOT NULL,
    details TEXT NOT NULL CHECK (json_valid(details)),
    PRIMARY KEY (profile, kind, item, started)
) STRICT;
CREATE TABLE IF NOT EXISTS activity_titles (
    kind TEXT NOT NULL,
    item TEXT NOT NULL,
    title TEXT NOT NULL,
    details TEXT NOT NULL CHECK (json_valid(details)),
    PRIMARY KEY (kind, item)
) STRICT;
CREATE TABLE IF NOT EXISTS activity_off (
    profile TEXT PRIMARY KEY
) STRICT;
CREATE TABLE IF NOT EXISTS achievement_games (
    game TEXT NOT NULL REFERENCES games (id),
    source TEXT NOT NULL,
    key TEXT,
    PRIMARY KEY (game, source)
) STRICT;
CREATE INDEX IF NOT EXISTS achievement_games_by_key ON achievement_games (source, key);
CREATE TABLE IF NOT EXISTS achievements (
    source TEXT NOT NULL,
    key TEXT NOT NULL,
    id TEXT NOT NULL,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    picture TEXT,
    PRIMARY KEY (source, key, id)
) STRICT;
CREATE TABLE IF NOT EXISTS achievement_types (
    source TEXT NOT NULL,
    key TEXT NOT NULL,
    id TEXT NOT NULL,
    toward TEXT NOT NULL,
    PRIMARY KEY (source, key, id)
) STRICT;
CREATE TABLE IF NOT EXISTS achievement_conditions (
    digest TEXT NOT NULL PRIMARY KEY,
    conditions BLOB NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS achievement_accounts (
    profile TEXT NOT NULL,
    source TEXT NOT NULL,
    user TEXT NOT NULL,
    name TEXT NOT NULL,
    token TEXT,
    PRIMARY KEY (profile, source)
) STRICT;
CREATE TABLE IF NOT EXISTS achievement_lists (
    profile TEXT NOT NULL,
    source TEXT NOT NULL,
    key TEXT NOT NULL,
    fetched INTEGER,
    PRIMARY KEY (profile, source, key)
) STRICT;
CREATE TABLE IF NOT EXISTS achievement_unlocks (
    profile TEXT NOT NULL,
    source TEXT NOT NULL,
    user TEXT NOT NULL,
    achievement TEXT NOT NULL,
    key TEXT NOT NULL,
    at INTEGER,
    waiting INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (profile, source, user, achievement)
) STRICT;
CREATE INDEX IF NOT EXISTS waiting_unlocks ON achievement_unlocks (profile, source, user)
    WHERE waiting <> 0;
CREATE TABLE IF NOT EXISTS achievement_progress (
    profile TEXT NOT NULL,
    source TEXT NOT NULL,
    user TEXT NOT NULL,
    achievement TEXT NOT NULL,
    value INTEGER NOT NULL,
    target INTEGER NOT NULL,
    PRIMARY KEY (profile, source, user, achievement)
) STRICT;
CREATE TABLE IF NOT EXISTS transfers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    cover BLOB,
    origin TEXT NOT NULL,
    subject TEXT NOT NULL,
    carrier TEXT NOT NULL,
    resumable INTEGER NOT NULL,
    size INTEGER NOT NULL,
    received INTEGER NOT NULL DEFAULT 0,
    to_write INTEGER NOT NULL,
    hold TEXT,
    drive TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS transfers_first (
    rank INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer INTEGER NOT NULL UNIQUE REFERENCES transfers (id) ON DELETE CASCADE
) STRICT;
CREATE TABLE IF NOT EXISTS home_devices (
    device TEXT PRIMARY KEY,
    seen INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS home_profiles (
    profile TEXT PRIMARY KEY,
    shared INTEGER NOT NULL,
    ids TEXT NOT NULL,
    look TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS home_players (
    id INTEGER PRIMARY KEY,
    ids TEXT NOT NULL,
    look TEXT NOT NULL,
    declined INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE IF NOT EXISTS profile_moves (
    profile TEXT PRIMARY KEY,
    new TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS home_favourites (
    player TEXT NOT NULL,
    game TEXT NOT NULL,
    favourite TEXT NOT NULL,
    PRIMARY KEY (player, game)
) STRICT;
CREATE TABLE IF NOT EXISTS home_plays (
    player TEXT NOT NULL,
    game TEXT NOT NULL,
    console TEXT NOT NULL,
    seconds INTEGER NOT NULL,
    last_played INTEGER,
    PRIMARY KEY (player, game, console)
) STRICT;
CREATE TABLE IF NOT EXISTS layouts (
    game TEXT PRIMARY KEY,
    buttons TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS save_states (
    profile TEXT NOT NULL,
    game TEXT NOT NULL,
    seen TEXT NOT NULL,
    contents TEXT NOT NULL,
    PRIMARY KEY (profile, game)
) STRICT;
CREATE TABLE IF NOT EXISTS game_states (
    game TEXT PRIMARY KEY,
    seen TEXT NOT NULL,
    version TEXT NOT NULL,
    contents TEXT NOT NULL,
    cover TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS home_games (
    device TEXT PRIMARY KEY,
    revision INTEGER NOT NULL,
    games TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS wanted_games (
    game TEXT NOT NULL,
    version TEXT NOT NULL,
    title TEXT NOT NULL,
    PRIMARY KEY (game, version)
) STRICT;
CREATE TABLE IF NOT EXISTS sent_games (
    game TEXT NOT NULL,
    version TEXT NOT NULL,
    sender TEXT NOT NULL,
    size INTEGER NOT NULL,
    PRIMARY KEY (game, version)
) STRICT;
CREATE TABLE IF NOT EXISTS given_games (
    friend TEXT NOT NULL,
    game TEXT NOT NULL,
    version TEXT NOT NULL,
    PRIMARY KEY (friend, game, version)
) STRICT;
";

/// A table as this version reads it.
struct Table {
    name: &'static str,
    columns: &'static str,
}

/// Every table, a referenced one before those that refer to it.
const TABLES: &[Table] = &[
    Table {
        name: "games",
        columns: "id, system, title, extension, entry, cover, size, added, is_setup, installed",
    },
    Table {
        name: "sources",
        columns: "name, size, game",
    },
    Table {
        name: "disc_files",
        columns: "game, digests",
    },
    Table {
        name: "programs",
        columns: "game, kind, origin, revision, touch",
    },
    Table {
        name: "additions",
        columns: "digest, game",
    },
    Table {
        name: "slow_games",
        columns: "game",
    },
    Table {
        name: "drives",
        columns: "id, model, size",
    },
    Table {
        name: "drive_games",
        columns: "game, drive",
    },
    Table {
        name: "kept_files",
        columns: "copy, path, size, sha256, sha1",
    },
    Table {
        name: "profiles",
        // Without `removed`: a removal that damage made up would delete a player's saves,
        // and one undone can be asked for again.
        columns: "id, name, number, avatar, created, current, shows_achievements",
    },
    Table {
        name: "themes",
        columns: "profile, theme",
    },
    Table {
        name: "plays",
        columns: "profile, game, favourite, play_seconds, last_played",
    },
    Table {
        name: "activity_sessions",
        columns: "profile, kind, item, started, ended, seconds, ahead, details",
    },
    Table {
        name: "activity_titles",
        columns: "kind, item, title, details",
    },
    Table {
        name: "activity_off",
        columns: "profile",
    },
    Table {
        name: "achievement_games",
        columns: "game, source, key",
    },
    Table {
        name: "achievements",
        columns: "source, key, id, position, title, description, picture",
    },
    Table {
        name: "achievement_types",
        columns: "source, key, id, toward",
    },
    Table {
        name: "achievement_conditions",
        columns: "digest, conditions",
    },
    Table {
        name: "achievement_accounts",
        columns: "profile, source, user, name, token",
    },
    Table {
        name: "achievement_lists",
        // Without `fetched`: a list that lost a part is asked for again.
        columns: "profile, source, key",
    },
    Table {
        name: "achievement_unlocks",
        columns: "profile, source, user, achievement, key, at, waiting",
    },
    Table {
        name: "achievement_progress",
        columns: "profile, source, user, achievement, value, target",
    },
    Table {
        name: "transfers",
        columns: "id, title, cover, origin, subject, carrier, resumable, size, received, \
                  to_write, hold, drive",
    },
    Table {
        name: "transfers_first",
        columns: "rank, transfer",
    },
    Table {
        name: "home_devices",
        columns: "device, seen",
    },
    Table {
        name: "home_profiles",
        columns: "profile, shared, ids, look",
    },
    Table {
        name: "home_players",
        columns: "id, ids, look, declined",
    },
    Table {
        name: "profile_moves",
        columns: "profile, new",
    },
    Table {
        name: "home_favourites",
        columns: "player, game, favourite",
    },
    Table {
        name: "home_plays",
        columns: "player, game, console, seconds, last_played",
    },
    Table {
        name: "layouts",
        columns: "game, buttons",
    },
    Table {
        name: "save_states",
        columns: "profile, game, seen, contents",
    },
    Table {
        name: "game_states",
        columns: "game, seen, version, contents, cover",
    },
    Table {
        name: "home_games",
        columns: "device, revision, games",
    },
    Table {
        name: "wanted_games",
        columns: "game, version, title",
    },
    Table {
        name: "sent_games",
        columns: "game, version, sender, size",
    },
    Table {
        name: "given_games",
        columns: "friend, game, version",
    },
];

/// How many rowids are tried in the damaged parts of a table: far more than a page of it
/// holds, few enough to take well under a second.
const ROWIDS_TRIED: u32 = 100_000;

/// What `sqlite3_backup_step` takes for all the pages at once.
const ALL_PAGES: std::ffi::c_int = -1;

/// Opens the library database at `path`, creating it if needed. A damaged database is
/// replaced by a new one that holds the rows SQLite can still reach, and is set aside,
/// never deleted. A database a newer version wrote is never set aside, because what looks
/// like damage may be a schema this version cannot parse. That failure and any other, such
/// as an I/O error, are returned and the file left alone.
pub(crate) fn open(path: &Path) -> Result<Connection> {
    let new = with_suffix(path, ".new");
    if new.try_exists()? {
        install(&new, path)?;
    }
    let db = connect(path)?;
    let damage = match prepare(&db, path) {
        Err(error) if is_damage(&error) => error,
        prepared => return Ok(prepared.map(|()| db)?),
    };
    let copy = copy_pages(&db)?;
    if is_of_newer_version(&copy)? {
        return Err(damage.into());
    }
    error!(error = %damage, "damaged library database");
    let salvaged = salvage(&copy)?;
    drop(db);
    let partial = with_suffix(path, ".partial");
    remove_if_exists(&partial)?;
    write_pages(&salvaged, &mut Connection::open(&partial)?)?;
    fs::rename(&partial, &new)?;
    install(&new, path)?;
    let db = connect(path)?;
    prepare(&db, path)?;
    Ok(db)
}

/// Connects to the database without reading it.
///
/// The connection is the only one to the database for as long as it lives. SQLite then
/// keeps the index of the write-ahead log in memory rather than in a `-shm` file, which
/// could not be created on a full storage.
fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    Ok(db)
}

/// The schema version of the database. SQLite reads it without parsing the schema.
fn user_version(db: &Connection) -> rusqlite::Result<i64> {
    db.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// Whether a newer version wrote the database, which is then opened without the checks of
/// [`prepare`].
pub(crate) fn is_of_newer_version(db: &Connection) -> rusqlite::Result<bool> {
    Ok(user_version(db)? > SCHEMA)
}

/// Configures the connection, creates the tables that do not exist and checks the database.
fn prepare(db: &Connection, path: &Path) -> rusqlite::Result<()> {
    let newer = is_of_newer_version(db)?;
    // SQLite only reads a file whose header asks for a later file format.
    if db.is_readonly(MAIN_DB)? && fs::File::options().write(true).open(path).is_ok() {
        return Err(corrupt("a header that forbids writing"));
    }
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    create_tables(db)?;
    if newer { Ok(()) } else { check(db) }
}

/// Checks that the tables are those this version creates, and that they, their indexes and
/// their references agree. A value changed inside a row without breaking a constraint is
/// not found, and is dealt with by whoever reads the row.
fn check(db: &Connection) -> rusqlite::Result<()> {
    let expected = Connection::open_in_memory()?;
    create_tables(&expected)?;
    for table in TABLES {
        if layout(db, table)? != layout(&expected, table)? {
            return Err(corrupt("a table with other columns"));
        }
    }
    let fault: Option<String> = db
        .query_row(
            "SELECT integrity_check FROM pragma_integrity_check(1) WHERE integrity_check <> 'ok'
             UNION ALL SELECT 'a reference to no game' FROM pragma_foreign_key_check
             LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    fault.map_or(Ok(()), |fault| Err(corrupt(&fault)))
}

/// The columns and the references of a table.
fn layout(db: &Connection, table: &Table) -> rusqlite::Result<Vec<String>> {
    db.prepare(
        "SELECT concat_ws(' ', name, type, \"notnull\", pk, dflt_value) FROM pragma_table_info(?1)
         UNION ALL
         SELECT concat_ws(' ', \"from\", \"table\", \"to\") FROM pragma_foreign_key_list(?1)",
    )?
    .query_map([table.name], |row| row.get(0))?
    .collect()
}

fn corrupt(fault: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_CORRUPT), Some(fault.into()))
}

fn create_tables(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(SCHEMA_SQL)?;
    if user_version(db)? < SCHEMA {
        db.pragma_update(None, "user_version", SCHEMA)?;
    }
    Ok(())
}

/// Whether `error`, from the constant SQL of this module, shows damage: SQLite refuses that
/// SQL, and names in the schema do not decode, only when the schema in the file is damaged,
/// and a value is too big only when the header of its record is. SQLite also reports as
/// damage a page a statement could not read; [`copy_pages`] tells them apart.
fn is_damage(error: &rusqlite::Error) -> bool {
    match error {
        rusqlite::Error::SqlInputError { .. } | rusqlite::Error::Utf8Error(..) => true,
        rusqlite::Error::SqliteFailure(error, _) => {
            matches!(
                error.code,
                ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase | ErrorCode::TooBig
            ) || error.extended_code.get() & 0xff == ffi::SQLITE_ERROR
        }
        _ => false,
    }
}

/// Copies every page of a damaged database, its write-ahead log applied, into memory, where
/// no later read can fail. A page that cannot be read is an I/O error here, because the
/// backup interface runs no statement. The copy is empty when the header is unusable.
fn copy_pages(damaged: &Connection) -> rusqlite::Result<Connection> {
    let mut copy = Connection::open_in_memory()?;
    // Lets SQLite use a file shorter than its header says and the tables of a schema that
    // does not parse whole.
    for db in [damaged, &copy] {
        db.pragma_update(None, "writable_schema", true)?;
    }
    match write_pages(damaged, &mut copy) {
        Err(error) if !is_damage(&error) => Err(error),
        _ => Ok(copy),
    }
}

fn write_pages(from: &Connection, to: &mut Connection) -> rusqlite::Result<()> {
    match Backup::new(from, to)?.step(ALL_PAGES)? {
        StepResult::Done => Ok(()),
        _ => Err(rusqlite::Error::SqliteFailure(
            ffi::Error::new(ffi::SQLITE_BUSY),
            None,
        )),
    }
}

/// A new database, in memory, with the rows that can be read from `damaged`.
fn salvage(damaged: &Connection) -> rusqlite::Result<Connection> {
    let new = Connection::open_in_memory()?;
    new.pragma_update(None, "foreign_keys", true)?;
    create_tables(&new)?;
    for table in TABLES {
        match copy_table(table, damaged, &new) {
            Err(error) if is_damage(&error) => {
                warn!(%error, table = table.name, "damaged table left out");
            }
            copied => copied?,
        }
    }
    Ok(new)
}

/// Copies the rows of `table`: upwards, trying one rowid after the other where the table is
/// damaged, then, if it was, down from its end, for the rows beyond the rowids tried.
fn copy_table(table: &Table, damaged: &Connection, new: &Connection) -> rusqlite::Result<()> {
    let Table { name, columns, .. } = table;
    let values = vec!["?"; columns.split(',').count()].join(", ");
    let mut insert = new.prepare(&format!(
        "INSERT INTO {name} ({columns}) VALUES ({values}) ON CONFLICT DO NOTHING"
    ))?;
    let query = format!("SELECT rowid, {columns} FROM {name} NOT INDEXED WHERE rowid >= ?1");
    let mut upwards = damaged.prepare(&format!("{query} ORDER BY rowid"))?;
    let mut next = i64::MIN;
    for tried in 0..ROWIDS_TRIED {
        match copy_rows(upwards.query([next])?, &mut insert, &mut next) {
            Err(error) if is_damage(&error) => {
                if tried == 0 {
                    warn!(%error, table = name, "damaged table read in part");
                }
                next = next.max(0).saturating_add(1);
            }
            Ok(()) if tried == 0 => return Ok(()),
            copied => {
                copied?;
                break;
            }
        }
    }
    let mut downwards = damaged.prepare(&format!("{query} ORDER BY rowid DESC"))?;
    match copy_rows(downwards.query([i64::MIN])?, &mut insert, &mut next) {
        Err(error) if !is_damage(&error) => Err(error),
        _ => Ok(()),
    }
}

/// Copies `rows`, their rowid first, as they are stored, up to the first that cannot be
/// read, and raises `next` past the rowids read. A row the new table refuses is left out.
fn copy_rows(
    mut rows: Rows<'_>,
    insert: &mut Statement<'_>,
    next: &mut i64,
) -> rusqlite::Result<()> {
    while let Some(row) = rows.next()? {
        let rowid: i64 = row.get(0)?;
        *next = rowid.saturating_add(1).max(*next);
        let values = (1..=insert.parameter_count())
            .map(|column| row.get_ref(column))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        match insert.execute(params_from_iter(values)) {
            Err(error) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
                warn!(%error, rowid, "damaged row left out");
            }
            inserted => {
                inserted?;
            }
        }
    }
    Ok(())
}

/// Puts the complete database at `new` in the place of the damaged one at `path`, which
/// goes, with its write-ahead log if one is left, to the first `<name>.damaged-<n>` not
/// taken. The log moves first: SQLite would apply it to the new database. As long as `new`
/// exists the replacement is not over, and calling this again completes it from any step.
fn install(new: &Path, path: &Path) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    sync_dir(dir)?;
    let mut number = 1u32;
    let aside = loop {
        let aside = with_suffix(path, &format!(".damaged-{number}"));
        if !aside.try_exists()? {
            break aside;
        }
        number += 1;
    };
    rename_if_exists(&with_suffix(path, "-wal"), &with_suffix(&aside, "-wal"))?;
    rename_if_exists(path, &aside)?;
    sync_dir(dir)?;
    fs::rename(new, path)?;
    sync_dir(dir)?;
    warn!(aside = %aside.display(), "damaged library database replaced");
    Ok(())
}

fn rename_if_exists(from: &Path, to: &Path) -> io::Result<()> {
    ignore_missing(fs::rename(from, to))
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    ignore_missing(fs::remove_file(path))
}

fn ignore_missing(done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}
