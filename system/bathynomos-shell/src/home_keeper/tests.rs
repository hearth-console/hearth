//! Consoles that find each other over the network of this machine, each with its library and its
//! program, asked what the pages ask.

use std::cell::RefCell;
use std::fs;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};
use std::time::Instant;

use async_channel::Sender;
use bathynomos_games::SystemId;
use bathynomos_library::{DISC_READER, FriendConsole, GameTypes, Interrupt, Place};
use tempfile::TempDir;

use super::games::{key_of, version_id};
use super::*;
use crate::home_devices::{
    ElsewhereGame, HomeTransfer, HomeTransferFailure, HomeTransferState, NotTaken, Runs, VersionId,
};
use crate::settings::{GameLayout, LayoutChoice};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// How long anything may take. Nothing waits for it to pass unless a test fails.
const LIMIT: Duration = Duration::from_secs(60);

struct Console {
    name: &'static str,
    library: Arc<Library>,
    player: ProfileId,
    address: IpAddr,
    commands: Option<Sender<Command>>,
    changes: Sender<Local>,
    reports: Receiver<Report>,
    keeper: Option<JoinHandle<()>>,
    /// How many times its program started, and whether it runs.
    starts: Arc<AtomicUsize>,
    is_running: Arc<AtomicBool>,
    dir: TempDir,
}

/// An address that no other test uses, whose port is thus free.
fn address() -> IpAddr {
    static NEXT: AtomicU16 = AtomicU16::new(1);
    let [high, low] = (process::id() as u16).to_be_bytes();
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    IpAddr::from([127, high, low, next as u8 + 1])
}

impl Console {
    fn new(name: &'static str) -> TestResult<Self> {
        let dir = tempfile::tempdir()?;
        for made in ["data", "drive"] {
            fs::create_dir(dir.path().join(made))?;
        }
        let library = Arc::new(Library::open(
            &dir.path().join("data"),
            &dir.path().join("catalog"),
            Path::new(DISC_READER),
        )?);
        assert!(library.set_device_name(name)?);
        let player = library.create_profile("cat")?.id;
        let (starts, is_running) = <(Arc<AtomicUsize>, Arc<AtomicBool>)>::default();
        let listener = UnixListener::bind(dir.path().join(SOCKET_NAME))?;
        let (started, runs) = (Arc::clone(&starts), Arc::clone(&is_running));
        // It ends with the test.
        thread::spawn(move || {
            for link in listener.incoming() {
                let Ok(link) = link else { return };
                started.fetch_add(1, Ordering::SeqCst);
                runs.store(true, Ordering::SeqCst);
                // It fails when its shell leaves.
                let _ = bathynomos_sync::program::serve(link);
                runs.store(false, Ordering::SeqCst);
            }
        });
        let address = address();
        let network = Network {
            socket: dir.path().join(SOCKET_NAME),
            stop: || Box::new(|| Ok(())),
            address: SocketAddr::new(address, PORT),
            is_announced: false,
        };
        let (commands, receiver) = async_channel::unbounded();
        let (changes, changed) = async_channel::unbounded();
        let (sender, reports) = async_channel::unbounded();
        let keeper = start(
            Arc::clone(&library),
            || vec![SystemId::Gba],
            network,
            receiver,
            changed,
            move |report| {
                // The test may be over.
                let _ = sender.try_send(report);
            },
        )?;
        Ok(Self {
            name,
            library,
            player,
            address,
            commands: Some(commands),
            changes,
            reports,
            keeper: Some(keeper),
            starts,
            is_running,
            dir,
        })
    }

    fn ask(&self, command: Command) -> TestResult {
        let commands = self.commands.as_ref().ok_or("the shell is closed")?;
        Ok(commands.try_send(command)?)
    }

    fn id(&self) -> TestResult<DeviceId> {
        Ok(device_id(&self.library.home_key()?))
    }

    /// What `pick` takes of the first report that it takes; those before are dropped.
    fn wait_for<T>(&self, what: &str, mut pick: impl FnMut(Report) -> Option<T>) -> TestResult<T> {
        let begin = Instant::now();
        while begin.elapsed() < LIMIT {
            match self.reports.try_recv() {
                Ok(report) => {
                    if let Some(picked) = pick(report) {
                        return Ok(picked);
                    }
                }
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        Err(format!("{}: {what} never came", self.name).into())
    }

    fn wait_home(&self, what: &str, mut is_it: impl FnMut(&Home) -> bool) -> TestResult<Home> {
        self.wait_for(what, |report| match report {
            Report::Home(home) if is_it(&home) => Some(*home),
            _ => None,
        })
    }

    fn wait_online(&self, names: &[&str]) -> TestResult<Home> {
        self.wait_home("the other consoles", |home| {
            let online = home.devices.iter();
            let online = online.filter(|device| device.seen == Seen::Now);
            online
                .map(|device| device.name.as_str())
                .eq(names.iter().copied())
        })
    }

    fn wait_not_added(&self) -> TestResult<NotAdded> {
        self.wait_for("the refusal", |report| match report {
            Report::NotAdded(why) => Some(why),
            _ => None,
        })
    }

    fn wait_stopped(&self) -> TestResult {
        let begin = Instant::now();
        while self.is_running.load(Ordering::SeqCst) {
            if begin.elapsed() > LIMIT {
                return Err(format!("{}: its program still runs", self.name).into());
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// The first save that is not on its way.
    fn wait_save(&self, game: GameId) -> TestResult<SaveState> {
        self.ask(Command::PrepareSave(self.player, game))?;
        self.wait_for("the save", |report| match report {
            Report::Save(player, of, state)
                if (player, of) == (self.player, game)
                    && !matches!(state, SaveState::Arriving(_)) =>
            {
                Some(state)
            }
            _ => None,
        })
    }

    fn import(&self) -> TestResult<GameId> {
        self.import_of(1)
    }

    /// A game whose bytes are all `byte`.
    fn import_of(&self, byte: u8) -> TestResult<GameId> {
        let drive = self.dir.path().join("drive");
        fs::write(drive.join("Quest.gba"), [byte; 4096])?;
        let types = GameTypes::known(&[SystemId::Gba]);
        let found = self
            .library
            .scan(&[drive], &types, &Interrupt::new(), |_| {})?
            .ok_or("interrupted")?;
        let report = self
            .library
            .import(&found.games, Place::Console, &Interrupt::new(), |_| {});
        Ok(*report.imported.first().ok_or("not imported")?)
    }

    fn save(&self, game: &GameId) -> std::path::PathBuf {
        let saves = self.dir.path().join("data/saves");
        let of_player = saves.join(self.player.to_string());
        of_player.join(game.to_string()).join("progress")
    }

    /// Plays `game`, in which `progress` is saved.
    fn play(&self, game: &GameId, progress: &str) -> TestResult {
        self.library.begin_session(&self.player, game)?;
        fs::write(self.save(game), progress)?;
        let hour = Duration::from_secs(3600);
        self.library
            .record_session(&self.player, game, SystemTime::now(), hour)?;
        self.library.end_session(&self.player, game, true)?;
        Ok(self.changes.try_send(Local::Changed)?)
    }

    fn wait_progress(&self, game: &GameId, progress: &str) -> TestResult {
        let begin = Instant::now();
        // What comes for a game that was never played here waits for its start.
        while self.wait_save(*game)? != SaveState::Ready
            || fs::read_to_string(self.save(game)).ok().as_deref() != Some(progress)
        {
            if begin.elapsed() > LIMIT {
                return Err(format!("{}: {progress} never came", self.name).into());
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(keeper) = self.keeper.take() {
            // A failure of its own is told by the assertions that wait for it.
            let _ = keeper.join();
        }
    }
}

/// Has both show the digits.
fn meet(one: &Console, other: &Console) -> TestResult {
    one.ask(Command::Look)?;
    other.ask(Command::Look)?;
    let begin = Instant::now();
    loop {
        // One of the two may not listen yet.
        one.ask(Command::MeetAt(other.address.to_string()))?;
        let digits = one.wait_for("the digits", |report| match report {
            Report::Compare(digits, with) => Some(Some((digits, with))),
            Report::NotAdded(NotAdded::NotFound | NotAdded::Failed) => Some(None),
            _ => None,
        })?;
        if let Some((digits, with)) = digits {
            assert_eq!(with.name, other.name);
            let shown = other.wait_for("the digits", |report| match report {
                Report::Compare(digits, with) => Some((digits, with)),
                _ => None,
            })?;
            assert_eq!(shown.0, digits);
            assert_eq!(shown.1.name, one.name);
            return Ok(());
        }
        if begin.elapsed() > LIMIT {
            return Err("the other console is never found".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn add(one: &Console, other: &Console, kind: AddAs) -> TestResult {
    meet(one, other)?;
    for console in [one, other] {
        console.ask(Command::Compared(true))?;
    }
    for (console, with) in [(one, other), (other, one)] {
        console.wait_for("the agreement", |report| match report {
            Report::Agreed(agreed) => (agreed.name == with.name).then_some(()),
            _ => None,
        })?;
        console.ask(Command::Add(kind))?;
        let added = console.wait_for("the new device", |report| match report {
            Report::Added(id) => Some(id),
            _ => None,
        })?;
        assert_eq!(added, with.id()?);
        console.ask(Command::StopLooking)?;
    }
    Ok(())
}

/// Leads two consoles of one home to each other, which hear nothing of what they announce.
fn lead(one: &Console, other: &Console) -> TestResult {
    let begin = Instant::now();
    let one_key = one.library.home_key()?;
    while other.library.device_list()?.device(&one_key).is_none() {
        assert!(begin.elapsed() < LIMIT);
        thread::sleep(Duration::from_millis(5));
    }
    one.ask(Command::MeetAt(other.address.to_string()))
}

/// Two consoles of one home.
fn paired() -> TestResult<(Console, Console)> {
    let (salon, bedroom) = (Console::new("Salon")?, Console::new("Bedroom")?);
    add(&salon, &bedroom, AddAs::Member)?;
    salon.wait_online(&["Bedroom"])?;
    bedroom.wait_online(&["Salon"])?;
    Ok((salon, bedroom))
}

/// Two consoles of one home, with one player and one game.
fn shared() -> TestResult<(Console, Console, GameId)> {
    let (salon, bedroom) = paired()?;
    salon.ask(Command::Match(salon.player, PlayerAnswer::Add))?;
    bedroom.wait_home("the question", |home| {
        let mut players = home.players.iter();
        players.any(|unknown| {
            let mut same = unknown.same_as.iter();
            unknown.player.id == bedroom.player && same.any(|same| same.id == salon.player)
        })
    })?;
    bedroom.ask(Command::Match(
        bedroom.player,
        PlayerAnswer::SameAs(salon.player),
    ))?;
    bedroom.wait_home("the answer", |home| home.players.is_empty())?;
    let game = salon.import()?;
    assert_eq!(bedroom.import()?, game);
    for console in [&salon, &bedroom] {
        console.changes.try_send(Local::Changed)?;
    }
    Ok((salon, bedroom, game))
}

#[test]
fn nothing_faces_the_network_until_a_device_is_added() -> TestResult {
    let console = Console::new("Alone")?;
    let home = console.wait_home("the home", |_| true)?;
    assert_eq!(home.name, "Alone");
    console.changes.try_send(Local::Changed)?;
    console.ask(Command::Rename("Salon".into()))?;
    console.wait_home("the new name", |home| home.name == "Salon")?;
    assert_eq!(console.starts.load(Ordering::SeqCst), 0);

    console.ask(Command::Look)?;
    // Nobody is there, which takes a program that runs to tell.
    let begin = Instant::now();
    while !console.is_running.load(Ordering::SeqCst) {
        assert!(begin.elapsed() < LIMIT);
        thread::sleep(Duration::from_millis(5));
    }
    console.ask(Command::StopLooking)?;
    console.wait_stopped()?;
    assert_eq!(console.starts.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn an_address_that_means_nothing_is_not_found() -> TestResult {
    let console = Console::new("Salon")?;
    console.ask(Command::Look)?;
    console.ask(Command::MeetAt("nowhere:at:all".into()))?;
    assert_eq!(console.wait_not_added()?, NotAdded::NotFound);
    Ok(())
}

#[test]
fn two_consoles_with_the_same_digits_make_a_home() -> TestResult {
    let (salon, bedroom) = paired()?;
    salon.ask(Command::RenameDevice(bedroom.id()?, "Attic".into()))?;
    bedroom.wait_home("the name given elsewhere", |home| home.name == "Attic")?;
    salon.wait_online(&["Attic"])?;
    bedroom.ask(Command::Rename("Cellar".into()))?;
    bedroom.wait_home("its own name", |home| home.name == "Cellar")?;
    salon.wait_online(&["Cellar"])?;
    // The shell closes: the program with it, and the other one sees it.
    drop(salon);
    let home = bedroom.wait_home("the end", |home| {
        home.devices.iter().all(|device| device.seen != Seen::Now)
    })?;
    assert!(matches!(home.devices[0].seen, Seen::At(_)));
    Ok(())
}

#[test]
fn digits_that_differ_add_nothing() -> TestResult {
    let (salon, bedroom) = (Console::new("Salon")?, Console::new("Bedroom")?);
    meet(&salon, &bedroom)?;
    salon.ask(Command::Compared(false))?;
    assert_eq!(bedroom.wait_not_added()?, NotAdded::DigitsDiffer);
    bedroom.ask(Command::Add(AddAs::Member))?;
    assert_eq!(bedroom.wait_not_added()?, NotAdded::Lost);
    for console in [&salon, &bedroom] {
        console.ask(Command::StopLooking)?;
        console.wait_stopped()?;
        assert!(console.library.home_devices()?.is_empty());
    }
    Ok(())
}

#[test]
fn a_friend_is_no_device_of_the_home() -> TestResult {
    let (salon, friend) = (Console::new("Salon")?, Console::new("Friend")?);
    add(&salon, &friend, AddAs::Friend)?;
    let home = salon.wait_home("the friend", |home| {
        home.friends.iter().any(|friend| friend.seen == Seen::Now)
    })?;
    assert_eq!(home.friends[0].name, "Friend");
    assert!(home.devices.is_empty());
    salon.ask(Command::ForgetFriend(friend.id()?))?;
    salon.wait_home("the end", |home| home.friends.is_empty())?;
    salon.wait_stopped()
}

#[test]
fn a_console_that_is_taken_out_goes_on_alone() -> TestResult {
    let (salon, bedroom) = paired()?;
    let attic = Console::new("Attic")?;
    add(&bedroom, &attic, AddAs::Member)?;
    let (added, home) = {
        let added = salon.wait_for("the news", |report| match report {
            Report::News(News::DeviceAdded(id, name)) => Some((id, name)),
            _ => None,
        })?;
        lead(&salon, &attic)?;
        (added, salon.wait_online(&["Attic", "Bedroom"])?)
    };
    assert_eq!(added, (attic.id()?, "Attic".into()));
    let by = home.devices.iter().find(|device| device.name == "Attic");
    assert_eq!(
        by.map(|device| &device.depends_on),
        Some(&vec![bedroom.id()?])
    );
    attic.wait_online(&["Bedroom", "Salon"])?;

    // The one that it added stays.
    let was = bedroom.id()?;
    salon.ask(Command::Remove {
        device: was,
        with: Vec::new(),
    })?;
    bedroom.wait_for("the news", |report| match report {
        Report::News(News::TakenOut(by)) => (by == "Salon").then_some(()),
        _ => None,
    })?;
    bedroom.wait_stopped()?;
    assert_ne!(bedroom.id()?, was);
    let home = salon.wait_home("the third one alone", |home| {
        let online = home.devices.iter().filter(|it| it.seen == Seen::Now);
        online.map(|device| device.name.as_str()).eq(["Attic"]) && home.removed.is_empty()
    })?;
    assert_eq!(home.devices.len(), 1);
    assert_eq!(home.devices[0].depends_on, []);
    attic.wait_online(&["Salon"])?;
    Ok(())
}

#[test]
fn those_that_do_not_answer_still_accept_a_device_that_was_removed() -> TestResult {
    let (salon, bedroom) = paired()?;
    let attic = Console::new("Attic")?;
    add(&salon, &attic, AddAs::Member)?;
    bedroom.wait_home("the third one", |home| home.devices.len() == 2)?;
    drop(bedroom);
    salon.wait_online(&["Attic"])?;
    salon.ask(Command::Remove {
        device: attic.id()?,
        with: Vec::new(),
    })?;
    let home = salon.wait_home("the removal", |home| home.devices.len() == 1)?;
    assert_eq!(home.removed.len(), 1);
    assert_eq!(home.removed[0].name, "Attic");
    assert_eq!(home.removed[0].accepted_by, ["Bedroom"]);
    Ok(())
}

#[test]
fn a_console_that_leaves_tells_the_others() -> TestResult {
    let (salon, bedroom) = paired()?;
    salon.ask(Command::Leave)?;
    salon.wait_home("the end", |home| home.devices.is_empty())?;
    let home = bedroom.wait_home("the end", |home| home.devices.is_empty())?;
    assert!(home.removed.is_empty());
    salon.wait_stopped()?;
    bedroom.wait_stopped()
}

#[test]
fn a_save_goes_on_where_it_was_left_on_another_console() -> TestResult {
    let (salon, bedroom, game) = shared()?;
    salon.play(&game, "start")?;
    bedroom.wait_progress(&game, "start")?;

    // Open here, it goes further there.
    salon.library.begin_session(&salon.player, &game)?;
    bedroom.play(&game, "further")?;
    let console = salon.wait_for("the news", |report| match report {
        Report::WentFurther(player, of, console) => {
            ((player, of) == (salon.player, game)).then_some(console)
        }
        _ => None,
    })?;
    assert_eq!(console, Some("Bedroom".to_owned()));

    // Saved here since, neither is the newer.
    fs::write(salon.save(&game), "here")?;
    salon.library.hold_session(&salon.player, &game)?;
    salon.changes.try_send(Local::Changed)?;
    salon.wait_for("the end of the news", |report| {
        (report == Report::WentFurther(salon.player, game, None)).then_some(())
    })
}

#[test]
fn the_buttons_of_a_game_reach_the_other_consoles() -> TestResult {
    let (salon, bedroom, game) = shared()?;
    let layout = GameLayout {
        choice: LayoutChoice::Matching,
        ..GameLayout::default()
    };
    assert!(layout.store(&salon.library, &game)?);
    salon.changes.try_send(Local::Changed)?;
    bedroom.wait_for("the buttons of the game", |report| {
        matches!(report, Report::LayoutsChanged).then_some(())
    })?;
    let kept = GameLayout::all(&bedroom.library)?;
    assert_eq!(kept.get(&game), Some(&layout));
    Ok(())
}

#[test]
fn the_player_chooses_between_two_saves() -> TestResult {
    let (salon, bedroom, game) = shared()?;
    salon.play(&game, "start")?;
    bedroom.wait_progress(&game, "start")?;
    salon.library.begin_session(&salon.player, &game)?;
    bedroom.play(&game, "there")?;
    salon.wait_for("the news", |report| {
        matches!(report, Report::WentFurther(..)).then_some(())
    })?;
    fs::write(salon.save(&game), "here")?;
    salon.library.end_session(&salon.player, &game, true)?;

    let SaveState::Differ(saves) = salon.wait_save(game)? else {
        return Err("the player is not asked".into());
    };
    let consoles: Vec<_> = saves.iter().map(|save| save.console.as_deref()).collect();
    assert_eq!(consoles, [None, Some("Bedroom")]);
    let since = |save: &HomeSave| SystemTime::now().duration_since(save.written);
    assert!(since(&saves[1])? < LIMIT);
    salon.ask(Command::ChooseSave(salon.player, game, saves[1].id))?;
    let state = salon.wait_for("the choice", |report| match report {
        Report::Save(_, _, state) => Some(state),
        _ => None,
    })?;
    assert_eq!(state, SaveState::Ready);
    assert_eq!(fs::read_to_string(salon.save(&game))?, "there");
    Ok(())
}

#[test]
fn a_player_goes_back_to_an_earlier_save_on_every_console() -> TestResult {
    let (salon, bedroom, game) = shared()?;
    let earlier = |what: &str, count: usize| {
        salon.wait_for(what, |report| match report {
            Report::EarlierSaves(player, of, saves) => {
                ((player, of, saves.len()) == (salon.player, game, count)).then_some(saves)
            }
            _ => None,
        })
    };
    salon.play(&game, "start")?;
    bedroom.wait_progress(&game, "start")?;
    salon.ask(Command::FollowEarlierSaves(Some((salon.player, game))))?;
    earlier("no earlier save", 0)?;

    // It is told as it comes.
    bedroom.play(&game, "further")?;
    let saves = earlier("the earlier save", 1)?;
    assert_eq!(saves[0].console, None, "made here");

    let number = saves[0].number;
    salon.ask(Command::ReturnToSave(salon.player, game, number))?;
    bedroom.wait_progress(&game, "start")?;
    assert_eq!(fs::read_to_string(salon.save(&game))?, "start");

    salon.ask(Command::ReturnToSave(salon.player, game, u64::MAX))?;
    salon.wait_for("the refusal", |report| {
        (report == Report::News(News::NotReturned(game))).then_some(())
    })
}

#[test]
fn a_deletion_that_another_console_played_on_is_a_choice() -> TestResult {
    let (salon, bedroom, game) = shared()?;
    salon.play(&game, "start")?;
    bedroom.wait_progress(&game, "start")?;
    bedroom.library.begin_session(&bedroom.player, &game)?;
    salon.ask(Command::DeleteSaveEverywhere {
        player: salon.player,
        game,
        known: BTreeSet::new(),
    })?;
    salon.wait_for("the deletion", |report| {
        (report == Report::DeletedEverywhere(true)).then_some(())
    })?;
    fs::write(bedroom.save(&game), "further")?;
    bedroom.library.end_session(&bedroom.player, &game, true)?;
    bedroom.changes.try_send(Local::Changed)?;

    let begin = Instant::now();
    let saves = loop {
        if let SaveState::Differ(saves) = bedroom.wait_save(game)? {
            break saves;
        }
        assert!(begin.elapsed() < LIMIT, "the deletion never came");
        thread::sleep(Duration::from_millis(20));
    };
    let deletions: Vec<_> = saves.iter().map(|save| save.is_deletion).collect();
    assert_eq!(deletions, [false, true]);
    assert_eq!(saves[1].console.as_deref(), Some("Salon"));
    Ok(())
}

#[test]
fn a_save_is_deleted_on_every_console() -> TestResult {
    let (salon, bedroom, game) = shared()?;
    salon.play(&game, "start")?;
    bedroom.wait_progress(&game, "start")?;
    for is_done in [true, false] {
        salon.ask(Command::DeleteSaveEverywhere {
            player: salon.player,
            game,
            known: BTreeSet::new(),
        })?;
        salon.wait_for("the deletion", |report| {
            (report == Report::DeletedEverywhere(is_done)).then_some(())
        })?;
    }
    let start = Instant::now();
    while bedroom.save(&game).exists() {
        assert!(start.elapsed() < LIMIT, "the other console keeps it");
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

impl Console {
    fn wait_elsewhere(&self, count: usize) -> TestResult<Vec<ElsewhereGame>> {
        self.wait_for("the games of the others", |report| match report {
            Report::Elsewhere(games) if games.len() == count => Some(games.to_vec()),
            _ => None,
        })
    }
}

#[test]
fn a_game_of_another_console_shows_then_comes() -> TestResult {
    let (salon, bedroom) = paired()?;
    let game = salon.import()?;
    salon.changes.try_send(Local::Changed)?;
    let shown = bedroom.wait_elsewhere(1)?.remove(0);
    assert_eq!((shown.id, shown.runs), (game, Runs::Yes));
    assert_eq!(shown.versions.len(), 1);
    assert_eq!(shown.versions[0].devices, [salon.id()?]);
    bedroom.ask(Command::Fetch(game, shown.versions[0].id))?;
    // In either order.
    let (mut arrived, mut is_gone) = (None, false);
    bedroom.wait_for("the game", |report| {
        match report {
            Report::Arrived(game) => arrived = Some(game.id),
            Report::Elsewhere(games) => is_gone = games.is_empty(),
            _ => {}
        }
        (arrived.is_some() && is_gone).then_some(())
    })?;
    assert_eq!(arrived, Some(game));
    assert!(bedroom.library.game(&game)?.is_some());
    bedroom.wait_for("the end of the transfer", |report| match report {
        Report::Transfers(transfers) => transfers.is_empty().then_some(()),
        _ => None,
    })?;
    assert!(bedroom.library.wanted_games()?.is_empty());
    Ok(())
}

#[test]
fn a_game_that_comes_another_way_is_no_longer_asked_for() -> TestResult {
    let (mut salon, bedroom) = paired()?;
    let game = salon.import()?;
    salon.changes.try_send(Local::Changed)?;
    let version = bedroom.wait_elsewhere(1)?.remove(0).versions[0].id;
    salon.commands = None;
    if let Some(keeper) = salon.keeper.take() {
        keeper.join().map_err(|_| "its keeper failed")?;
    }
    bedroom.wait_online(&[])?;
    bedroom.ask(Command::Fetch(game, version))?;
    bedroom.wait_for("the wait", |report| match report {
        Report::Transfers(mut transfers) => transfers.pop(),
        _ => None,
    })?;
    assert_eq!(bedroom.import()?, game);
    bedroom.changes.try_send(Local::Changed)?;
    bedroom.wait_for("the end of the wait", |report| match report {
        Report::Transfers(transfers) => transfers.is_empty().then_some(()),
        _ => None,
    })?;
    assert!(bedroom.library.wanted_games()?.is_empty());
    Ok(())
}

/// A game of `salon` that `bedroom` asked for and holds back.
fn held_game(salon: &Console, bedroom: &Console) -> TestResult<(GameId, VersionId)> {
    let game = salon.import()?;
    salon.changes.try_send(Local::Changed)?;
    let version = bedroom.wait_elsewhere(1)?.remove(0).versions[0].id;
    bedroom.ask(Command::HoldGames(true))?;
    bedroom.ask(Command::Fetch(game, version))?;
    bedroom.wait_for("the wait", |report| match report {
        Report::Transfers(mut transfers) => transfers.pop(),
        _ => None,
    })?;
    Ok((game, version))
}

#[test]
fn a_game_that_no_console_lists_any_more_stays_asked_for() -> TestResult {
    let (salon, bedroom) = paired()?;
    let (game, version) = held_game(&salon, &bedroom)?;
    let title = salon.library.game(&game)?.ok_or("no game")?.title;
    let told_to_be = |state| {
        bedroom.wait_for("its state", |report| match report {
            Report::Transfers(mut transfers) => {
                transfers.pop().filter(|transfer| transfer.state == state)
            }
            _ => None,
        })
    };
    salon.ask(Command::ShowGames(false))?;
    salon.changes.try_send(Local::Changed)?;
    told_to_be(HomeTransferState::Failed(HomeTransferFailure::Gone))?;
    let wanted = key_of(game, version);
    assert!(bedroom.library.wanted_games()?.contains(&wanted));
    assert_eq!(bedroom.library.wanted_title(&wanted)?, Some(title));
    salon.ask(Command::ShowGames(true))?;
    salon.changes.try_send(Local::Changed)?;
    told_to_be(HomeTransferState::Queued)?;
    Ok(())
}

#[test]
fn a_device_that_leaves_takes_the_wishes_for_what_it_alone_had() -> TestResult {
    let (salon, bedroom) = paired()?;
    held_game(&salon, &bedroom)?;
    let (device, with) = (salon.id()?, Vec::new());
    bedroom.ask(Command::Remove { device, with })?;
    bedroom.wait_for("the end of the wait", |report| match report {
        Report::Transfers(transfers) => {
            let is_gone = |it: &HomeTransfer| matches!(it.state, HomeTransferState::Failed(_));
            assert!(
                !transfers.iter().any(is_gone),
                "it is not told to have failed"
            );
            transfers.is_empty().then_some(())
        }
        _ => None,
    })?;
    assert!(bedroom.library.wanted_games()?.is_empty());
    Ok(())
}

#[test]
fn a_game_waits_for_its_console_and_can_be_given_up() -> TestResult {
    let (mut salon, bedroom) = paired()?;
    let game = salon.import()?;
    salon.changes.try_send(Local::Changed)?;
    let version = bedroom.wait_elsewhere(1)?.remove(0).versions[0].id;
    // It is off.
    salon.commands = None;
    if let Some(keeper) = salon.keeper.take() {
        keeper.join().map_err(|_| "its keeper failed")?;
    }
    bedroom.wait_online(&[])?;
    bedroom.ask(Command::Fetch(game, version))?;
    let waits = bedroom.wait_for("the wait", |report| match report {
        Report::Transfers(mut transfers) => transfers.pop(),
        _ => None,
    })?;
    assert_eq!(waits.state, HomeTransferState::WaitingForDevice);
    assert_eq!(waits.from, "Salon");
    bedroom.ask(Command::StopFetching(game, version))?;
    bedroom.wait_for("the end of the wait", |report| match report {
        Report::Transfers(transfers) => transfers.is_empty().then_some(()),
        _ => None,
    })?;
    assert!(bedroom.library.wanted_games()?.is_empty());
    Ok(())
}

/// Has `from` send its game to `to`, which is asked, and says yes or no.
fn propose(from: &Console, to: &Console, takes: bool) -> TestResult<GameId> {
    let game = from.import()?;
    // Its files are read first.
    from.changes.try_send(Local::Changed)?;
    from.ask(Command::SendGame(game, to.id()?))?;
    let asked = to.wait_for("the game sent", |report| match report {
        Report::Proposed(mut games) => games.pop(),
        _ => None,
    })?;
    assert_eq!((asked.console.as_str(), asked.game), (from.name, game));
    assert_eq!((asked.title.as_str(), asked.size), ("Quest", 4096));
    from.wait_news(News::GameProposed(game, to.name.into()))?;
    to.ask(Command::AnswerProposed {
        from: asked.from,
        game,
        version: asked.version,
        takes,
    })?;
    Ok(game)
}

impl Console {
    fn wait_news(&self, expected: News) -> TestResult {
        self.wait_for(&format!("{expected:?}"), |report| {
            (report == Report::News(expected.clone())).then_some(())
        })
    }
}

#[test]
fn a_game_sent_to_a_console_comes_once_its_player_takes_it() -> TestResult {
    let (salon, bedroom) = paired()?;
    let game = propose(&salon, &bedroom, true)?;
    bedroom.wait_for("the game", |report| match report {
        Report::Arrived(arrived) => (arrived.id == game).then_some(()),
        _ => None,
    })?;
    salon.wait_news(News::GameSent(game, "Bedroom".into()))?;
    salon.ask(Command::SendGame(game, bedroom.id()?))?;
    salon.wait_news(News::GameNotTaken(
        game,
        "Bedroom".into(),
        NotTaken::AlreadyThere,
    ))
}

#[test]
fn a_game_that_the_player_declines_never_comes() -> TestResult {
    let (salon, bedroom) = paired()?;
    let game = propose(&salon, &bedroom, false)?;
    salon.wait_news(News::GameNotTaken(
        game,
        "Bedroom".into(),
        NotTaken::Declined,
    ))?;
    assert!(bedroom.library.wanted_games()?.is_empty());
    assert!(bedroom.library.game(&game)?.is_none());
    Ok(())
}

fn friends() -> TestResult<(Console, Console)> {
    let (salon, friend) = (Console::new("Salon")?, Console::new("Friend")?);
    add(&salon, &friend, AddAs::Friend)?;
    for console in [&salon, &friend] {
        console.wait_home("the friend", |home| {
            home.friends.iter().any(|friend| friend.seen == Seen::Now)
        })?;
    }
    Ok((salon, friend))
}

/// The first transfer of `console` that `is_it` takes.
fn wait_transfer(console: &Console, is_it: impl Fn(&HomeTransfer) -> bool) -> TestResult {
    console.wait_for("the transfer", |report| match report {
        Report::Transfers(transfers) => transfers.iter().any(&is_it).then_some(()),
        _ => None,
    })
}

#[test]
fn a_game_of_a_friend_goes_on_once_the_programs_started_again() -> TestResult {
    let (salon, friend) = friends()?;
    friend.ask(Command::HoldGames(true))?;
    let game = propose(&salon, &friend, true)?;
    salon.wait_news(News::GameSent(game, "Friend".into()))?;
    for (console, name) in [(&salon, "Lounge"), (&friend, "Guest")] {
        let starts = console.starts.load(Ordering::SeqCst);
        console.ask(Command::Rename(name.into()))?;
        console.ask(Command::Look)?;
        console.ask(Command::StopLooking)?;
        let begin = Instant::now();
        while console.starts.load(Ordering::SeqCst) == starts {
            assert!(begin.elapsed() < LIMIT, "{name}: the program goes on");
            thread::sleep(Duration::from_millis(5));
        }
        // The other one knows where it was.
        for is_back in [false, true] {
            console.wait_home("the friend", |home| {
                (home.friends[0].seen == Seen::Now) == is_back
            })?;
        }
    }
    friend.ask(Command::HoldGames(false))?;
    friend.wait_for("the game", |report| match report {
        Report::Arrived(arrived) => (arrived.id == game).then_some(()),
        _ => None,
    })
}

#[test]
fn a_game_of_a_friend_who_is_forgotten_no_longer_comes() -> TestResult {
    let (salon, friend) = friends()?;
    friend.ask(Command::HoldGames(true))?;
    propose(&salon, &friend, true)?;
    wait_transfer(&friend, |transfer| transfer.from == "Salon")?;
    friend.ask(Command::ForgetFriend(salon.id()?))?;
    friend.wait_for("the end of the transfer", |report| match report {
        Report::Transfers(transfers) => transfers.is_empty().then_some(()),
        _ => None,
    })?;
    assert!(friend.library.wanted_games()?.is_empty());
    Ok(())
}

#[test]
fn a_game_that_came_another_way_is_asked_about_no_more() -> TestResult {
    let (salon, bedroom) = paired()?;
    let game = salon.import()?;
    salon.changes.try_send(Local::Changed)?;
    salon.ask(Command::SendGame(game, bedroom.id()?))?;
    salon.wait_news(News::GameProposed(game, "Bedroom".into()))?;
    bedroom.import()?;
    bedroom.changes.try_send(Local::Changed)?;
    salon.wait_news(News::GameNotTaken(
        game,
        "Bedroom".into(),
        NotTaken::AlreadyThere,
    ))
}

#[test]
fn a_game_that_is_sent_again_larger_is_asked_about_again() -> TestResult {
    let (salon, friend, other) = (
        Console::new("Salon")?,
        Console::new("Friend")?,
        Console::new("Other")?,
    );
    let game = friend.import()?;
    let told = (friend.library.read_game_to_send(&game)?).ok_or("not to send")?;
    let mut keys = Vec::new();
    for console in [&friend, &other] {
        let device = console.library.introduction()?;
        keys.push(device.key);
        assert!(salon.library.add_friend(&FriendConsole {
            key: device.key,
            transport: console.library.home_transport()?.public(),
            name: device.name,
            seen: None,
        })?);
    }
    let (from, other) = (keys[0], keys[1]);
    let network = Network {
        socket: salon.dir.path().join(SOCKET_NAME),
        stop: || Box::new(|| Ok(())),
        address: SocketAddr::new(salon.address, PORT),
        is_announced: false,
    };
    // Without its program, what it answers is not heard.
    let library = Arc::clone(&salon.library);
    let asked = RefCell::new(Vec::new());
    let mut keeper = Keeper::new(
        library,
        Box::new(|| vec![SystemId::Gba]),
        network,
        |report| {
            if let Report::Proposed(games) = report {
                asked.replace(games);
            }
        },
    );
    let larger = ListedGame {
        size: told.size * 1000,
        ..told.clone()
    };
    keeper.hear_word(from, Word::Sends(Box::new(told.clone())));
    keeper.answer_proposed(device_id(&from), game, version_id(&told.key), true);
    let accepted = Some((from, told.size));
    assert_eq!(salon.library.sender_of(&told.key)?, accepted);
    for (sender, game) in [(from, &told), (from, &larger), (other, &told)] {
        keeper.hear_word(sender, Word::Sends(Box::new(game.clone())));
        let asks = (sender, game) != (from, &told);
        let is_asked = asked
            .borrow()
            .iter()
            .any(|it| it.from == device_id(&sender));
        assert_eq!(is_asked, asks);
        assert_eq!(salon.library.sender_of(&told.key)?, accepted);
    }
    keeper.answer_proposed(device_id(&from), game, version_id(&told.key), true);
    let larger = Some((from, larger.size));
    assert_eq!(salon.library.sender_of(&told.key)?, larger);
    Ok(())
}

#[test]
fn a_console_does_not_ask_without_end() -> TestResult {
    let (salon, bedroom) = paired()?;
    let games = [salon.import_of(1)?, salon.import_of(2)?];
    salon.changes.try_send(Local::Changed)?;
    for turn in 0..=sent::MAX_ASKED {
        let game = games[turn % 2];
        salon.ask(Command::SendGame(game, bedroom.id()?))?;
        salon.wait_news(if turn < sent::MAX_ASKED {
            News::GameProposed(game, "Bedroom".into())
        } else {
            News::GameNotSent(game, "Bedroom".into())
        })?;
    }
    Ok(())
}

#[test]
fn a_friend_takes_a_game_and_learns_of_no_other() -> TestResult {
    let (salon, friend) = friends()?;
    let game = propose(&salon, &friend, true)?;
    friend.wait_for("the game", |report| match report {
        Report::Arrived(arrived) => (arrived.id == game).then_some(()),
        Report::Elsewhere(games) => {
            assert!(games.is_empty(), "a friend tells its games");
            None
        }
        _ => None,
    })
}

#[test]
fn a_game_sent_is_forgotten_with_the_console_that_leaves() -> TestResult {
    let (mut salon, bedroom) = paired()?;
    let game = salon.import()?;
    salon.changes.try_send(Local::Changed)?;
    bedroom.wait_elsewhere(1)?;
    salon.ask(Command::SendGame(game, bedroom.id()?))?;
    salon.wait_news(News::GameProposed(game, "Bedroom".into()))?;
    salon.commands = None;
    if let Some(keeper) = salon.keeper.take() {
        keeper.join().map_err(|_| "its keeper failed")?;
    }
    let mut was_asked = false;
    bedroom.wait_for("the end of the question", |report| match report {
        Report::Proposed(games) => {
            was_asked |= !games.is_empty();
            (was_asked && games.is_empty()).then_some(())
        }
        _ => None,
    })
}
