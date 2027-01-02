//! Profiles, their play history and their saves, against real files.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bathynomos_games::{GameId, ProfileId, SystemId};
use bathynomos_library::{
    Error, GameTypes, Interrupt, Library, MAX_PROFILE_NAME, MAX_PROFILES, Place, Play, Profile,
    ProfileName, Save,
};
use tempfile::TempDir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The start, the end, the seconds and the clock's lead on UTC of a session.
type Spent = (i64, i64, i64, i64);

struct Console {
    dir: TempDir,
    library: Library,
}

impl Console {
    /// A console without a profile, which holds a game for each of `games`, titled and
    /// filled with its name.
    fn new(games: &[&str]) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let library = open(dir.path())?;
        let console = Self { dir, library };
        console.import(games)?;
        Ok(console)
    }

    fn import(&self, games: &[&str]) -> TestResult {
        let drive = tempfile::tempdir()?;
        for game in games {
            fs::write(drive.path().join(format!("{game}.gba")), game)?;
        }
        let interrupt = Interrupt::new();
        let contents = self
            .library
            .scan(
                &[drive.path().to_owned()],
                &GameTypes::known(&[SystemId::Gba]),
                &interrupt,
                |_| {},
            )?
            .ok_or("scan interrupted")?;
        let report = self
            .library
            .import(&contents.games, Place::Console, &interrupt, |_| {});
        assert_eq!(report.imported.len(), games.len());
        Ok(())
    }

    fn profile(&self, name: &str) -> Result<ProfileId, Error> {
        let id = self.library.create_profile("cat")?.id;
        self.library.rename_profile(&id, name)?;
        Ok(id)
    }

    fn names(&self) -> Result<Vec<ProfileName>, Error> {
        let profiles = self.library.profiles()?;
        Ok(profiles.into_iter().map(|profile| profile.name).collect())
    }

    fn current(&self) -> Result<Option<ProfileId>, Error> {
        Ok(self.library.current_profile()?.map(|profile| profile.id))
    }

    fn is_favourite(&self, profile: &ProfileId, name: &str) -> Result<bool, Error> {
        let history = self.library.history(profile)?;
        Ok(history.get(&id_of(name)).is_some_and(|play| play.favourite))
    }

    fn saves_dir(&self) -> PathBuf {
        self.dir.path().join("saves")
    }

    fn save_dir(&self, profile: &ProfileId, game: &str) -> PathBuf {
        self.saves_dir()
            .join(profile.to_string())
            .join(id_of(game).to_string())
    }

    /// Saves `bytes` as `profile` playing `game`.
    fn save(&self, profile: &ProfileId, game: &str, bytes: &[u8]) -> TestResult {
        let dir = self
            .library
            .create_save_dir(profile, &id_of(game), None)?
            .ok_or("no such profile")?;
        assert_eq!(dir, self.save_dir(profile, game));
        fs::write(dir.join("save.0"), bytes)?;
        Ok(())
    }

    /// The saves, ordered by title.
    fn saves(&self) -> Result<Vec<Save>, Error> {
        let mut saves = self.library.saves()?;
        saves.sort_by(|a, b| (&a.title, a.size).cmp(&(&b.title, b.size)));
        Ok(saves)
    }

    /// The rows of a table.
    fn rows(&self, table: &str) -> Result<i64, Box<dyn std::error::Error>> {
        let (_copy, database) = self.database_copy()?;
        Ok(
            database.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })?,
        )
    }

    fn activity(&self, profile: &ProfileId) -> Result<Vec<Spent>, Box<dyn std::error::Error>> {
        let (_copy, database) = self.database_copy()?;
        let rows = database
            .prepare(
                "SELECT started, ended, seconds, ahead FROM activity_sessions
                 WHERE profile = ?1 ORDER BY started",
            )?
            .query_map([profile.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// A copy of the database, to read it while the library has its own to itself.
    fn database_copy(
        &self,
    ) -> Result<(tempfile::TempDir, rusqlite::Connection), Box<dyn std::error::Error>> {
        let copy = tempfile::tempdir()?;
        for name in ["library.sqlite", "library.sqlite-wal"] {
            fs::copy(
                self.dir.path().join("library").join(name),
                copy.path().join(name),
            )?;
        }
        let database = rusqlite::Connection::open(copy.path().join("library.sqlite"))?;
        Ok((copy, database))
    }

    fn reopen(self) -> Result<Self, Box<dyn std::error::Error>> {
        self.reopen_after(|_| Ok(()))
    }

    /// Closes the library, calls `change` with the path of its database, and opens it
    /// again.
    fn reopen_after(
        self,
        change: impl FnOnce(&Path) -> TestResult,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let Self { dir, library } = self;
        drop(library);
        change(&dir.path().join("library/library.sqlite"))?;
        let library = open(dir.path())?;
        Ok(Self { dir, library })
    }

    /// Changes the row of a profile while the library is closed.
    fn change_row(
        self,
        update: &str,
        profile: &ProfileId,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        self.reopen_after(|database| {
            let changed =
                rusqlite::Connection::open(database)?.execute(update, [profile.to_string()])?;
            assert_eq!(changed, 1);
            Ok(())
        })
    }

    fn removed_is_empty(&self) -> std::io::Result<bool> {
        Ok(fs::read_dir(self.saves_dir().join(".removed"))?
            .next()
            .is_none())
    }
}

fn open(data: &Path) -> Result<Library, Error> {
    Library::open(
        data,
        &data.join("catalog"),
        Path::new(bathynomos_library::DISC_READER),
    )
}

fn id_of(content: &str) -> GameId {
    use sha2::Digest as _;
    GameId::from_digest(sha2::Sha256::digest(content.as_bytes()).into())
}

fn chosen(name: &str) -> ProfileName {
    ProfileName::Chosen(name.to_owned())
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

#[test]
fn the_first_profile_created_is_current_and_profiles_keep_their_order() -> TestResult {
    let mut console = Console::new(&[])?;
    assert_eq!(console.library.current_profile()?, None);
    assert!(console.library.profiles()?.is_empty());

    let ada = console.library.create_profile("cat")?;
    assert_eq!(
        (&ada.name, ada.avatar.as_str()),
        (&ProfileName::Default(1), "cat")
    );
    let grace = console.library.create_profile("dog")?;
    let alan = console.library.create_profile("owl")?;
    // A console whose clock was set back meanwhile.
    console = console.change_row("UPDATE profiles SET created = 0 WHERE id = ?1", &alan.id)?;
    let alan = Profile {
        created: at(0),
        ..alan
    };
    assert_eq!(
        console.library.profiles()?,
        [ada.clone(), grace.clone(), alan]
    );
    assert_eq!(console.library.current_profile()?, Some(ada));

    assert!(console.library.set_current_profile(&grace.id)?);
    assert_eq!(console.library.current_profile()?, Some(grace.clone()));
    assert!(
        !console
            .library
            .set_current_profile(&ProfileId::generate())?
    );
    assert_eq!(console.library.current_profile()?, Some(grace));
    Ok(())
}

#[test]
fn a_console_has_at_most_eight_profiles() -> TestResult {
    let console = Console::new(&[])?;
    for n in 1..=MAX_PROFILES {
        console.profile(&format!("Player {n}"))?;
    }
    assert!(matches!(
        console.profile("Player 9"),
        Err(Error::TooManyProfiles)
    ));
    let first = console.library.profiles()?[0].id;
    assert!(console.library.remove_profile(&first)?);
    console.profile("Player 9")?;
    assert_eq!(console.library.profiles()?.len(), MAX_PROFILES);
    Ok(())
}

#[test]
fn a_profile_changes_name_and_avatar() -> TestResult {
    let console = Console::new(&[])?;
    let id = console.profile("Player 1")?;
    assert!(console.library.rename_profile(&id, "\tAda ")?);
    assert!(console.library.set_avatar(&id, "owl")?);
    let longest = "x".repeat(MAX_PROFILE_NAME);
    for refused in ["", "  ", "a\nb", &format!("{longest}x")] {
        assert!(matches!(
            console.library.rename_profile(&id, refused),
            Err(Error::InvalidProfileName)
        ));
    }
    let profile = console.library.current_profile()?.ok_or("no profile")?;
    assert_eq!(
        (profile.name, profile.avatar.as_str()),
        (chosen("Ada"), "owl")
    );
    assert!(console.library.rename_profile(&id, &longest)?);

    let unknown = ProfileId::generate();
    assert!(!console.library.rename_profile(&unknown, "Ada")?);
    assert!(!console.library.set_avatar(&unknown, "owl")?);
    Ok(())
}

#[test]
fn a_profile_keeps_its_theme_until_it_is_removed() -> TestResult {
    let console = Console::new(&[])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    let themes = |console: &Console| -> Result<Vec<String>, Error> {
        let profiles = console.library.profiles()?.into_iter();
        Ok(profiles.map(|profile| profile.theme).collect())
    };
    assert_eq!(themes(&console)?, ["", ""], "until it chooses one");
    assert!(console.library.set_theme(&ada, "canyon")?);
    assert!(console.library.set_theme(&alan, "coast")?);
    assert!(console.library.set_theme(&alan, "forest")?);
    let console = console.reopen_after(|_| Ok(()))?;
    assert_eq!(themes(&console)?, ["canyon", "forest"]);

    assert!(console.library.remove_profile(&ada)?);
    assert_eq!(themes(&console)?, ["forest"]);
    for gone in [ada, ProfileId::generate()] {
        assert!(!console.library.set_theme(&gone, "coast")?);
    }
    console.reopen_after(|database| {
        let database = rusqlite::Connection::open(database)?;
        let rows: u32 = database.query_row("SELECT count(*) FROM themes", [], |row| row.get(0))?;
        assert_eq!(rows, 1);
        Ok(())
    })?;
    Ok(())
}

#[test]
fn a_damaged_theme_costs_no_profile() -> TestResult {
    let console = Console::new(&[])?;
    let ada = console.profile("Ada")?;
    assert!(console.library.set_theme(&ada, "canyon")?);
    let console = console.change_row(
        "UPDATE themes SET theme = CAST(x'ff' AS TEXT) WHERE profile = ?1",
        &ada,
    )?;
    let profile = console.library.current_profile()?.ok_or("no profile")?;
    assert_eq!((profile.name, profile.theme.as_str()), (chosen("Ada"), ""));
    Ok(())
}

#[test]
fn each_profile_has_its_own_history() -> TestResult {
    let console = Console::new(&["a", "b"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    let library = &console.library;
    let hour = Duration::from_secs(3600);
    let a = id_of("a");
    library.set_favourite(&ada, &a, true)?;
    library.record_session(&ada, &a, at(100), hour)?;
    let adas = library.record_session(&ada, &a, at(200), hour)?;
    assert_eq!(
        adas,
        Some(Play {
            favourite: true,
            play_time: 2 * hour,
            last_played: Some(at(200)),
        })
    );
    let alans = library.record_session(&alan, &a, at(300), hour)?;
    assert_eq!(
        alans,
        Some(Play {
            favourite: false,
            play_time: hour,
            last_played: Some(at(300)),
        })
    );

    // Neither has played the other game.
    for (profile, play) in [(ada, adas), (alan, alans)] {
        let expected: HashMap<_, _> = play.map(|play| (a, play)).into_iter().collect();
        assert_eq!(library.history(&profile)?, expected);
    }
    Ok(())
}

#[test]
fn each_session_is_kept_until_the_profile_goes() -> TestResult {
    let console = Console::new(&["a"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    let library = &console.library;
    let a = id_of("a");
    library.set_wall_clock(|_| 7200);
    let minute = Duration::from_secs(60);
    library.record_session(&ada, &a, at(1_060), minute)?;
    // Taken up again fifteen minutes later, then a second more than that later.
    library.record_session(&ada, &a, at(2_020), minute)?;
    library.record_session(&ada, &a, at(2_981), minute)?;
    // A run too short to count, then the clock set back into an earlier session.
    library.record_session(&ada, &a, at(9_000), Duration::ZERO)?;
    library.record_session(&ada, &a, at(1_100), minute)?;
    library.record_session(&alan, &a, at(5_000), Duration::from_secs(5))?;
    let kept = console.activity(&ada)?;
    assert_eq!(
        kept,
        [
            (1_000, 2_020, 120, 7200),
            (1_040, 1_100, 60, 7200),
            (2_921, 2_981, 60, 7200)
        ]
    );
    let (_copy, database) = console.database_copy()?;
    let titles: (String, String) =
        database.query_row("SELECT title, details FROM activity_titles", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    assert_eq!(titles, ("a".to_owned(), r#"{"system":"gba"}"#.to_owned()));

    assert!(library.remove_profile(&ada)?);
    assert_eq!(console.activity(&ada)?, []);
    assert_eq!(console.activity(&alan)?, [(4_995, 5_000, 5, 7200)]);
    assert_eq!(console.rows("activity_titles")?, 1);
    assert!(console.profile("Grace").is_ok());
    assert!(library.remove_profile(&alan)?);
    assert_eq!(console.rows("activity_titles")?, 0);
    Ok(())
}

#[test]
fn erasing_a_history_erases_what_the_applications_keep_of_it() -> TestResult {
    let console = Console::new(&["a"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    let state = |profile, name: &str| {
        let dir = console.save_dir(profile, "a").join("home/.local/state");
        dir.join(name)
    };
    let kept = [
        state(&ada, "bathynomos-cinema/activity/off"),
        state(&ada, "bathynomos-cinema/position.json"),
        state(&ada, "another/activity/2026-12.json"),
        state(&alan, "bathynomos-cinema/activity/2026-12.json"),
    ];
    let erased = state(&ada, "bathynomos-cinema/activity/2026-12.json");
    for file in kept.iter().chain([&erased]) {
        fs::create_dir_all(file.parent().ok_or("no directory")?)?;
        fs::write(file, "")?;
    }

    // A link that a program made leads nowhere.
    let linked = console.save_dir(&ada, "b").join("home/.local");
    fs::create_dir_all(&linked)?;
    symlink(
        console.save_dir(&alan, "a").join("home/.local/state"),
        linked.join("state"),
    )?;

    assert!(console.library.erase_activity(&ada)?);
    assert!(!erased.exists());
    assert_eq!(kept.map(|file| file.exists()), [true; 4]);
    Ok(())
}

#[test]
fn a_game_that_the_console_does_not_keep_up_with_is_known_until_it_does() -> TestResult {
    let console = Console::new(&["a", "b"])?;
    let library = &console.library;
    let slow = || -> Result<Vec<_>, bathynomos_library::Error> {
        let games = library.games()?;
        Ok(games
            .into_iter()
            .filter(|game| game.slow)
            .map(|game| game.id)
            .collect())
    };
    assert_eq!(slow()?, []);
    for _ in 0..2 {
        library.set_slow(&id_of("a"), true)?;
        assert_eq!(slow()?, [id_of("a")]);
    }
    library.set_slow(&id_of("absent"), true)?;
    library.set_slow(&id_of("a"), false)?;
    assert_eq!(slow()?, []);
    Ok(())
}

#[test]
fn only_a_profile_and_a_game_of_the_console_get_a_history() -> TestResult {
    let console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    for (profile, game) in [(ada, "absent"), (ProfileId::generate(), "a")] {
        let (library, game) = (&console.library, id_of(game));
        assert_eq!(library.set_favourite(&profile, &game, true)?, None);
        assert_eq!(
            library.record_session(&profile, &game, at(1), Duration::from_secs(1))?,
            None
        );
    }
    assert_eq!(console.rows("plays")?, 0);
    Ok(())
}

#[test]
fn a_save_is_listed_with_its_profile_title_size_and_date() -> TestResult {
    let console = Console::new(&["a", "b"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    console.save(&ada, "a", b"12345")?;
    console.save(&alan, "a", b"1234567")?;
    let dir = console.save_dir(&ada, "a");
    fs::create_dir(dir.join("core"))?;
    fs::write(dir.join("core/card"), b"123")?;
    for (file, seconds) in [("save.0", 100), ("core/card", 200)] {
        fs::File::options()
            .write(true)
            .open(dir.join(file))?
            .set_modified(at(seconds))?;
    }
    // Links are measured themselves, never followed out of the save.
    symlink("/", dir.join("core/root"))?;
    let link = fs::symlink_metadata(dir.join("core/root"))?;
    // Started, but nothing written yet.
    console
        .library
        .create_save_dir(&ada, &id_of("b"), None)?
        .ok_or("no such profile")?;
    fs::create_dir(console.save_dir(&ada, "b").join("core"))?;

    let saves = console.saves()?;
    assert_eq!(saves.len(), 2);
    assert_eq!(
        saves[0],
        Save {
            profile: alan,
            game: id_of("a"),
            title: Some("a".into()),
            installed: true,
            size: 7,
            written: fs::metadata(console.save_dir(&alan, "a").join("save.0"))?.modified()?,
            arrived: BTreeSet::new(),
        }
    );
    assert_eq!((saves[1].profile, saves[1].size), (ada, 8 + link.len()));
    assert_eq!(saves[1].written, link.modified()?);
    fs::remove_file(dir.join("core/root"))?;
    assert_eq!(console.saves()?[1].written, at(200));

    // Creating the directory again leaves the save as it is.
    console.library.create_save_dir(&ada, &id_of("a"), None)?;
    assert_eq!(fs::read(dir.join("save.0"))?, b"12345");
    Ok(())
}

#[test]
fn a_game_can_read_what_the_player_saved_in_the_others_of_its_console() -> TestResult {
    let console = Console::new(&["a", "b", "c", "d"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    for game in ["a", "b", "c"] {
        console.save(&ada, game, b"save")?;
    }
    console.save(&alan, "d", b"another player's")?;
    console
        .library
        .create_save_dir(&ada, &id_of("d"), Some("example-runner"))?
        .ok_or("no such profile")?;
    let of_console = |system| {
        let saves = console.library.console_saves(&ada, system, &id_of("a"))?;
        Ok::<_, bathynomos_library::Error>(BTreeSet::from_iter(saves))
    };
    let others = BTreeSet::from(["b", "c"].map(|game| console.save_dir(&ada, game)));
    assert_eq!(of_console(SystemId::Gba)?, others);
    assert!(of_console(SystemId::Psp)?.is_empty());
    console.library.remove(&id_of("b"), |_| {})?;
    assert_eq!(of_console(SystemId::Gba)?, others);
    Ok(())
}

#[test]
fn what_an_engine_keeps_goes_with_the_game_or_the_player() -> TestResult {
    let console = Console::new(&["a", "b"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    let engines = console.dir.path().join("engines");
    console.library.clear_caches(&engines)?;
    let kept = |game: &str, profile: &ProfileId| {
        let programs = engines.join("native/programs");
        programs.join(format!("{}/{profile}", id_of(game)))
    };
    let all = [("a", ada), ("a", alan), ("b", ada), ("b", alan)];
    for (game, profile) in all {
        fs::create_dir_all(kept(game, &profile).join("shaders"))?;
    }
    fs::create_dir_all(engines.join("pc/environment"))?;
    let left = || all.map(|(game, profile)| kept(game, &profile).exists());

    console.library.clear_caches(&engines)?;
    assert_eq!(left(), [true; 4]);
    console.library.remove(&id_of("a"), |_| {})?;
    console.library.clear_caches(&engines)?;
    assert_eq!(left(), [false, false, true, true]);
    console.library.remove_profile(&alan)?;
    console.library.clear_caches(&engines)?;
    assert_eq!(left(), [false, false, true, false]);
    assert!(engines.join("pc/environment").exists());
    Ok(())
}

#[test]
fn a_link_in_the_cache_of_an_engine_leads_nowhere() -> TestResult {
    let console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    let engines = console.dir.path().join("engines");
    let outside = console.dir.path().join("outside");
    fs::create_dir_all(outside.join("kept"))?;
    fs::create_dir_all(engines.join("linked"))?;
    symlink(&outside, engines.join("linked/programs"))?;
    let programs = engines.join("native/programs");
    fs::create_dir_all(&programs)?;
    let game = programs.join(id_of("a").to_string());
    symlink(&outside, &game)?;
    let gone = [
        programs.join("a file"),
        programs.join(id_of("b").to_string()),
    ];
    fs::write(&gone[0], "")?;
    symlink(&outside, &gone[1])?;

    console.library.clear_caches(&engines)?;
    assert!(outside.join("kept").exists());
    assert!(gone.iter().all(|path| fs::symlink_metadata(path).is_err()));

    fs::remove_file(&game)?;
    fs::create_dir(&game)?;
    fs::create_dir(game.join(ada.to_string()))?;
    fs::write(game.join("a file"), "")?;
    symlink(&outside, game.join("a link"))?;
    console.library.clear_caches(&engines)?;
    assert_eq!(fs::read_dir(&game)?.count(), 1);
    assert!(outside.join("kept").exists());
    Ok(())
}

#[test]
fn a_removed_game_keeps_the_saves_and_history_of_every_profile() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    for profile in [ada, alan] {
        console.save(&profile, "a", b"save")?;
        console.library.set_favourite(&profile, &id_of("a"), true)?;
    }
    assert!(console.library.remove(&id_of("a"), |_| {})?);
    console = console.reopen()?;
    let saves = console.saves()?;
    assert_eq!(saves.len(), 2);
    for save in saves {
        assert_eq!(save.title.as_deref(), Some("a"));
        assert!(!save.installed);
    }

    console.import(&["a"])?;
    for profile in [ada, alan] {
        assert!(console.is_favourite(&profile, "a")?);
    }
    Ok(())
}

#[test]
fn deleting_a_save_leaves_the_others_and_the_history() -> TestResult {
    let console = Console::new(&["a", "b"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    console.save(&ada, "a", b"1")?;
    console.save(&ada, "b", b"22")?;
    console.save(&alan, "a", b"333")?;
    console.library.set_favourite(&ada, &id_of("a"), true)?;

    assert!(
        !console.library.delete_save(&ada, &id_of("a"))?,
        "its game is on the console"
    );
    assert!(console.library.remove(&id_of("a"), |_| {})?);
    assert!(console.library.delete_save(&ada, &id_of("a"))?);
    assert!(!console.library.delete_save(&ada, &id_of("a"))?);
    assert!(
        !console
            .library
            .delete_save(&ProfileId::generate(), &id_of("a"))?
    );
    assert!(!console.save_dir(&ada, "a").exists());
    let left: Vec<_> = console.saves()?.iter().map(|save| save.size).collect();
    assert_eq!(left, [3, 2]);
    assert!(console.is_favourite(&ada, "a")?);
    assert!(console.removed_is_empty()?);
    Ok(())
}

#[test]
fn each_engine_keeps_its_own_save_of_a_game() -> TestResult {
    let console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    console.save(&ada, "a", b"1")?;
    let of_player = |engine| {
        let dir = console
            .library
            .create_save_dir(&ada, &id_of("a"), Some(engine))?;
        dir.ok_or_else(|| Box::<dyn std::error::Error>::from("no such profile"))
    };
    let (one, other) = (of_player("one-runner")?, of_player("other-runner")?);
    assert!(
        fs::read_dir(&one)?.next().is_none(),
        "it is not BathynomOS's"
    );
    fs::write(one.join("state"), b"22")?;
    fs::write(other.join("state"), b"333")?;
    let sizes: Vec<_> = console.saves()?.iter().map(|save| save.size).collect();
    assert_eq!(sizes, [6], "one save to the player");
    let unknown = console
        .saves_dir()
        .join(ada.to_string())
        .join(format!("{}.of a later version", id_of("a")));
    fs::create_dir(&unknown)?;
    fs::write(unknown.join("state"), b"4444")?;

    assert!(console.library.remove(&id_of("a"), |_| {})?);
    assert!(console.library.delete_save(&ada, &id_of("a"))?);
    for dir in [&console.save_dir(&ada, "a"), &one, &other] {
        assert!(!dir.exists(), "{}", dir.display());
    }
    assert!(unknown.exists(), "not one that this version writes");
    assert!(console.removed_is_empty()?);
    Ok(())
}

#[test]
fn a_save_that_one_engine_keeps_from_being_deleted_stays_whole() -> TestResult {
    let console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    let mut dirs = Vec::new();
    for engine in [None, Some("one-runner"), Some("other-runner")] {
        let dir = console.library.create_save_dir(&ada, &id_of("a"), engine)?;
        let dir = dir.ok_or("no such profile")?;
        fs::write(dir.join("state"), b"1")?;
        dirs.push(dir);
    }
    assert!(console.library.remove(&id_of("a"), |_| {})?);
    // Whatever the order of the directories, one of them is moved before another fails.
    for dir in &dirs {
        let name = dir.file_name().ok_or("no name")?.to_string_lossy();
        let in_the_way = console.saves_dir().join(format!(".removed/{ada}-{name}"));
        fs::write(&in_the_way, b"")?;
        assert!(console.library.delete_save(&ada, &id_of("a")).is_err());
        assert!(dirs.iter().all(|dir| dir.join("state").exists()), "{name}");
        fs::remove_file(in_the_way)?;
        assert!(console.removed_is_empty()?);
    }
    Ok(())
}

#[test]
fn opening_completes_the_deletion_of_a_save() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    console.save(&ada, "a", b"1")?;
    let removed = console
        .saves_dir()
        .join(format!(".removed/{ada}-{}", id_of("a")));
    fs::rename(console.save_dir(&ada, "a"), &removed)?;
    assert!(console.saves()?.is_empty());
    assert!(console.library.remove(&id_of("a"), |_| {})?);

    // A new save of the game is not kept from being deleted by what is left of the first.
    console.save(&ada, "a", b"2")?;
    assert!(console.library.delete_save(&ada, &id_of("a"))?);
    assert!(console.removed_is_empty()?);

    fs::create_dir_all(removed.join("core"))?;
    console = console.reopen()?;
    assert!(console.removed_is_empty()?);
    assert!(console.saves()?.is_empty());
    Ok(())
}

#[test]
fn removing_a_profile_deletes_its_saves_and_history_only() -> TestResult {
    let console = Console::new(&["a"])?;
    let (ada, alan, grace) = (
        console.profile("Ada")?,
        console.profile("Alan")?,
        console.profile("Grace")?,
    );
    for profile in [ada, alan, grace] {
        console.save(&profile, "a", b"save")?;
        console.library.set_favourite(&profile, &id_of("a"), true)?;
    }
    assert!(console.library.remove_profile(&alan)?);
    assert_eq!(console.current()?, Some(ada), "another profile was removed");
    assert!(!console.library.remove_profile(&alan)?);
    assert!(!console.library.set_current_profile(&alan)?);
    assert_eq!(
        console.library.create_save_dir(&alan, &id_of("a"), None)?,
        None
    );
    assert!(!console.saves_dir().join(alan.to_string()).exists());

    assert!(console.library.remove_profile(&ada)?);
    assert_eq!(console.current()?, Some(grace));
    assert!(matches!(
        console.library.remove_profile(&grace),
        Err(Error::LastProfile)
    ));
    assert_eq!(console.current()?, Some(grace), "it is still there");
    assert_eq!(console.names()?, [chosen("Grace")]);
    assert_eq!(console.saves()?.len(), 1);
    assert_eq!((console.rows("profiles")?, console.rows("plays")?), (1, 1));
    Ok(())
}

#[test]
fn opening_completes_the_removal_of_a_profile_from_every_step() -> TestResult {
    type Step = fn(&Path) -> std::io::Result<()>;
    let steps: [(&str, Step); 2] = [
        ("the row is marked", |_| Ok(())),
        ("the saves are moved away", |saves| {
            let name = saves.file_name().unwrap_or_default();
            fs::rename(saves, saves.with_file_name(".removed").join(name))
        }),
    ];
    for (step, done) in steps {
        let mut console = Console::new(&["a", "b"])?;
        let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
        for profile in [ada, alan] {
            for game in ["a", "b"] {
                console.save(&profile, game, b"save")?;
                console
                    .library
                    .set_favourite(&profile, &id_of(game), true)?;
            }
        }
        let saves = console.saves_dir().join(alan.to_string());
        console = console.reopen_after(|database| {
            rusqlite::Connection::open(database)?.execute(
                "UPDATE profiles SET removed = 1 WHERE id = ?1",
                [alan.to_string()],
            )?;
            Ok(done(&saves)?)
        })?;
        assert_eq!(console.names()?, [chosen("Ada")], "{step}");
        assert!(!saves.exists(), "{step}");
        assert!(console.removed_is_empty()?, "{step}");
        assert_eq!(console.saves()?.len(), 2, "{step}");
        assert_eq!(
            (console.rows("profiles")?, console.rows("plays")?),
            (1, 2),
            "{step}"
        );
    }
    Ok(())
}

#[test]
fn a_removal_that_cannot_move_the_saves_is_completed_later() -> TestResult {
    let mut console = Console::new(&[])?;
    console.profile("Ada")?;
    let alan = console.profile("Alan")?;
    fs::create_dir_all(console.save_dir(&alan, "a"))?;
    let in_the_way = console.saves_dir().join(".removed").join(alan.to_string());
    fs::write(&in_the_way, b"")?;

    assert!(console.library.remove_profile(&alan)?);
    assert_eq!(console.names()?, [chosen("Ada")]);
    console = console.reopen()?;
    assert_eq!(console.names()?, [chosen("Ada")]);
    assert_eq!(console.rows("profiles")?, 2, "still marked");

    fs::remove_file(&in_the_way)?;
    console = console.reopen()?;
    assert_eq!(console.rows("profiles")?, 1);
    Ok(())
}

#[test]
fn a_lost_database_gives_every_save_a_profile_again() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let mut players = Vec::new();
    for name in ["Ada", "Alan", "Edsger", "Grace", "Linus"] {
        let profile = console.profile(name)?;
        console.save(&profile, "a", b"save")?;
        players.push(profile);
        // Longer than a tick of the kernel's clock, the resolution of file times.
        std::thread::sleep(Duration::from_millis(20));
    }
    console = console.reopen_after(|database| Ok(fs::remove_file(database)?))?;

    let profiles = console.library.profiles()?;
    let ids: Vec<_> = profiles.iter().map(|profile| profile.id).collect();
    assert_eq!(ids, players, "in the order of their first saves");
    let names: Vec<_> = (1..=5).map(ProfileName::Default).collect();
    assert_eq!(console.names()?, names);
    assert_eq!(console.current()?, Some(players[0]));
    assert_eq!(console.saves()?.len(), players.len());

    console = console.reopen()?;
    assert_eq!(console.library.profiles()?, profiles, "recovered once");
    Ok(())
}

#[test]
fn a_new_profile_takes_the_first_free_number() -> TestResult {
    let console = Console::new(&[])?;
    let first = console.library.create_profile("cat")?;
    console.library.create_profile("cat")?;
    assert!(console.library.remove_profile(&first.id)?);
    console.library.create_profile("cat")?;
    assert_eq!(
        console.names()?,
        [ProfileName::Default(2), ProfileName::Default(1)]
    );
    Ok(())
}

#[test]
fn a_save_that_cannot_be_moved_away_is_not_reported_deleted() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    for profile in [ada, alan] {
        console.save(&profile, "a", b"save")?;
    }
    fs::remove_dir(console.saves_dir().join(".removed"))?;
    assert!(console.library.remove(&id_of("a"), |_| {})?);

    assert!(console.library.delete_save(&ada, &id_of("a")).is_err());
    assert_eq!(console.saves()?.len(), 2);
    assert!(console.library.remove_profile(&alan)?);
    console = console.reopen()?;
    assert_eq!(
        console.names()?,
        [chosen("Ada")],
        "the removal is completed"
    );
    assert_eq!(console.saves()?.len(), 1);
    Ok(())
}

#[test]
fn files_named_like_ids_are_neither_profiles_nor_saves() -> TestResult {
    let mut console = Console::new(&["a", "b"])?;
    let ada = console.profile("Ada")?;
    console.save(&ada, "a", b"save")?;
    let files = [
        console.saves_dir().join(ProfileId::generate().to_string()),
        console.save_dir(&ada, "b"),
    ];
    for file in &files {
        fs::write(file, b"x")?;
    }
    console = console.reopen()?;
    assert_eq!(console.names()?, [chosen("Ada")]);
    assert_eq!(console.saves()?.len(), 1);
    assert!(files.iter().all(|file| file.is_file()));
    Ok(())
}

#[test]
fn directories_that_are_not_saves_are_left_in_place() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    console.save(&ada, "a", b"save")?;
    let unknown = [
        console.saves_dir().join(id_of("a").to_string()),
        console.saves_dir().join(ada.to_string()).join("notes"),
    ];
    for dir in &unknown {
        fs::create_dir(dir)?;
        fs::write(dir.join("file"), b"x")?;
    }
    console = console.reopen()?;
    assert_eq!(console.saves()?.len(), 1);
    for dir in &unknown {
        assert!(dir.join("file").exists());
    }

    // The save of a game the library never recorded has no title.
    console.save(&ada, "unrecorded", b"save")?;
    let saves = console.saves()?;
    assert_eq!(
        (saves[0].title.as_deref(), saves[0].installed),
        (None, false)
    );
    Ok(())
}

#[test]
fn a_profile_outlives_damage_to_its_row() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let (ada, alan) = (console.profile("Ada")?, console.profile("Alan")?);
    for profile in [ada, alan] {
        console.save(&profile, "a", b"save")?;
    }
    assert!(console.library.set_current_profile(&alan)?);
    console = console.change_row(
        "UPDATE profiles SET name = CAST(x'41ff61' AS TEXT), avatar = CAST(x'ff' AS TEXT)
         WHERE id = ?1",
        &ada,
    )?;
    let damaged = &console.library.profiles()?[0];
    assert_eq!(damaged.id, ada);
    assert_eq!(damaged.name, chosen("A\u{fffd}a"));
    assert_eq!(damaged.avatar, "");

    console = console.change_row(
        "UPDATE profiles SET id = CAST(x'ff' AS TEXT) WHERE id = ?1",
        &alan,
    )?;
    let ids: Vec<_> = console
        .library
        .profiles()?
        .iter()
        .map(|profile| profile.id)
        .collect();
    assert_eq!(ids, [ada, alan], "recovered from its save");
    assert_eq!(console.current()?, Some(ada));
    assert_eq!(console.saves()?.len(), 2);
    Ok(())
}

/// Flips `bits` of the type of a flag of a profile whose flags are both 0. SQLite keeps the
/// types of a record before its values: 8 stands for 0 and 9 for 1. `column` counts from
/// the last.
fn flip_flag(database: &Path, profile: &ProfileId, column: usize, bits: u8) -> TestResult {
    // Without the freed copies of the records.
    rusqlite::Connection::open(database)?.execute_batch("VACUUM")?;
    let mut bytes = fs::read(database)?;
    let id = profile.to_string();
    let positions: Vec<_> = bytes
        .windows(id.len())
        .enumerate()
        .filter(|(at, window)| *window == id.as_bytes() && bytes[..*at].ends_with(&[8, 8]))
        .map(|(at, _)| at - 1 - column)
        .collect();
    let [flag] = positions[..] else {
        return Err(format!("{} records", positions.len()).into());
    };
    bytes[flag] ^= bits;
    Ok(fs::write(database, bytes)?)
}

#[test]
fn a_damaged_flag_costs_no_profile() -> TestResult {
    const REMOVED: usize = 0;
    const CURRENT: usize = 1;
    let removed = (0..8).map(|bit| (REMOVED, 1 << bit));
    for (column, bits) in removed.chain([(CURRENT, 1)]) {
        let mut console = Console::new(&["a"])?;
        let (ada, grace) = (console.profile("Ada")?, console.profile("Grace")?);
        assert!(console.library.set_current_profile(&ada)?);
        console.save(&grace, "a", b"save")?;
        console
            .library
            .set_favourite(&grace, &id_of("a"), true)?
            .ok_or("no such profile")?;
        console = console.reopen_after(|database| flip_flag(database, &grace, column, bits))?;
        let case = format!("column {column}, bits {bits:#x}");
        assert_eq!(console.names()?, [chosen("Ada"), chosen("Grace")], "{case}");
        assert_eq!(console.current()?, Some(ada), "{case}");
        assert!(console.is_favourite(&grace, "a")?, "{case}");
        assert_eq!(console.saves()?.len(), 1, "{case}");
    }
    Ok(())
}

#[test]
fn a_removal_in_the_database_of_a_newer_version_is_left_to_it() -> TestResult {
    let set_version = |database: &Path, version: i64| {
        rusqlite::Connection::open(database)?.pragma_update(None, "user_version", version)
    };
    let mut current = 0;
    let mut console = Console::new(&["a"])?;
    let (ada, grace) = (console.profile("Ada")?, console.profile("Grace")?);
    console.save(&grace, "a", b"save")?;
    console = console.reopen_after(|database| {
        current =
            rusqlite::Connection::open(database)?
                .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        set_version(database, 99)?;
        flip_flag(database, &grace, 0, 1)
    })?;
    assert_eq!(console.names()?, [chosen("Ada")]);
    assert!(console.save_dir(&grace, "a").join("save.0").exists());

    console = console.reopen_after(|database| Ok(set_version(database, current)?))?;
    assert_eq!(console.names()?, [chosen("Ada"), chosen("Grace")]);
    assert_eq!(console.current()?, Some(ada));
    assert_eq!(console.saves()?.len(), 1);
    Ok(())
}

#[test]
fn a_history_outlives_the_rows_of_its_profile_and_game() -> TestResult {
    let mut console = Console::new(&["a"])?;
    let ada = console.profile("Ada")?;
    console.library.set_favourite(&ada, &id_of("a"), true)?;
    console = console.reopen_after(|database| {
        rusqlite::Connection::open(database)?
            .execute_batch("DELETE FROM sources; DELETE FROM games; DELETE FROM profiles;")?;
        Ok(())
    })?;
    assert_eq!(console.current()?, Some(ada));
    console.import(&["a"])?;
    assert!(console.is_favourite(&ada, "a")?);
    Ok(())
}
