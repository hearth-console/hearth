//! A home whose consoles are never on together: all that one knows of the other goes through
//! the service. Each console has its real library, on a node of its own.

use std::fs;
use std::io::{BufRead, BufReader, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bathynomos_container::{Medium, Snapshot, Store};
use bathynomos_game_files::format::GameTypes;
use bathynomos_game_files::interrupt::Interrupt;
use bathynomos_id::{GameId, ProfileId, SystemId};
use bathynomos_library::{DISC_READER, HomeStore, Library, Place, ProfileAnswer};
use bathynomos_peer::{
    Answer, Device, DeviceKind, Event, GameList, Introduction, Node, NodeSettings, Part, PublicKey,
    Request, RequestError, Services, TransferState,
};
use bathynomos_save::{self as save, Contents};
use bathynomos_test_save::kept;
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{sleep, timeout};

use super::running::{Outcome, Running, program, text};

/// How long anything may take. Nothing waits for it to pass unless a test fails.
const LIMIT: Duration = Duration::from_secs(20);

struct NoServices;

impl Services for NoServices {
    fn answer(&self, _: &PublicKey, _: &str, _: &str) -> Option<String> {
        None
    }
}

struct Console {
    kind: DeviceKind,
    library: Arc<Library>,
    player: ProfileId,
    on: Option<(Node, UnboundedReceiver<Event>)>,
    dir: TempDir,
}

impl Console {
    fn new(name: &str) -> Outcome<Self> {
        let dir = tempfile::tempdir()?;
        for made in ["data", "drive"] {
            fs::create_dir(dir.path().join(made))?;
        }
        let library = Library::open(
            &dir.path().join("data"),
            &dir.path().join("catalog"),
            Path::new(DISC_READER),
        )?;
        assert!(library.set_device_name(name)?);
        let player = library.create_profile("cat")?.id;
        Ok(Self {
            kind: DeviceKind::Console,
            library: Arc::new(library),
            player,
            on: None,
            dir,
        })
    }

    fn introduction(&self) -> Outcome<Introduction> {
        let told = self.library.introduction()?;
        let transport = self.library.home_transport()?;
        let introduction = self.library.change_devices(|_, key| {
            Ok(Introduction::new(key, &transport, self.kind, &told.name))
        })??;
        Ok(introduction)
    }

    /// An application that is on. It keeps what it knows of its home as a console does.
    async fn application(name: &str) -> Outcome<Self> {
        let mut application = Self::new(name)?;
        application.kind = DeviceKind::Application;
        application.turn_on().await?;
        Ok(application)
    }

    async fn turn_on(&mut self) -> Outcome {
        let settings = NodeSettings {
            transport: self.library.home_transport()?,
            introduction: self.introduction()?,
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
            is_announced: false,
            allowed: Vec::new(),
        };
        let store = Arc::new(HomeStore::new(Arc::clone(&self.library)));
        self.on = Some(Node::start(settings, store, Arc::new(NoServices)).await?);
        Ok(())
    }

    /// Turns the console on and connects it to the service at `service`.
    async fn join(&mut self, service: SocketAddr) -> Outcome {
        self.turn_on().await?;
        self.node()?.pair_at(service);
        self.hears(|event| matches!(event, Event::Online { .. }))
            .await?;
        Ok(())
    }

    async fn turn_off(&mut self) {
        if let Some((node, _)) = self.on.take() {
            node.stop().await;
        }
    }

    fn node(&self) -> Outcome<&Node> {
        let (node, _) = self.on.as_ref().ok_or("the console is off")?;
        Ok(node)
    }

    /// What `device` answers. Two devices that were just paired connect to each other at once, and
    /// drop one of the two connections: a request that was on that one is asked again.
    async fn asks(&self, device: &PublicKey, request: Request) -> Outcome<Answer> {
        let node = self.node()?;
        let asked = async {
            loop {
                match node.request(device, request.clone()).await {
                    Err(RequestError::Offline | RequestError::Lost) => {
                        sleep(Duration::from_millis(20)).await;
                    }
                    answered => return answered,
                }
            }
        };
        Ok(timeout(LIMIT, asked).await??)
    }

    /// The next event that `is_it` holds for.
    async fn hears(&mut self, is_it: impl Fn(&Event) -> bool) -> Outcome<Event> {
        let (_, events) = self.on.as_mut().ok_or("the console is off")?;
        let heard = async {
            loop {
                let event = events.recv().await.ok_or("the node ended")?;
                if is_it(&event) {
                    return Ok(event);
                }
            }
        };
        timeout(LIMIT, heard).await?
    }

    /// Waits until the service has the list of the games of this console, with one game.
    async fn told_its_game(&self) -> Outcome {
        let own = self.device()?.key;
        let known = self.library.device_list()?;
        let service = known
            .devices()
            .find(|it| it.kind == DeviceKind::HomeService);
        let service = service.ok_or("no service")?.key;
        let is_told = async {
            loop {
                let answer = self.node()?.request(&service, Request::Games(own)).await?;
                if let Answer::Games(Some(list)) = answer
                    && GameList::said_by(&own, &list).is_some_and(|list| list.games.len() == 1)
                {
                    return Ok(());
                }
                sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(LIMIT, is_told).await?
    }

    fn device(&self) -> Outcome<Device> {
        device(
            self.introduction()?,
            self.library.home_transport()?.public(),
        )
    }

    fn adds(&self, device: &Device) -> Outcome {
        self.library
            .change_devices(|list, key| list.add(key, device).map(drop))??;
        Ok(())
    }

    fn import(&self, content: &[u8]) -> Outcome<GameId> {
        let drive = self.dir.path().join("drive");
        fs::write(drive.join("Quest.gba"), content)?;
        let interrupt = Interrupt::new();
        let types = GameTypes::known(&[SystemId::Gba]);
        let found = self.library.scan(&[drive], &types, &interrupt, |_| {})?;
        let games = found.ok_or("interrupted")?.games;
        let report = self
            .library
            .import(&games, Place::Console, &interrupt, |_| {});
        self.library.list_games(&|| false)?;
        report.imported.first().copied().ok_or("no game".into())
    }

    /// Plays `game` for an hour, in which `progress` is saved.
    fn play(&self, game: &GameId, progress: &[u8]) -> Outcome {
        let hour = Duration::from_secs(3600);
        let session = self.library.begin_session(&self.player, game)?;
        let mut save = Store::open(&session.ok_or("no such player")?.save_dir)?;
        let mut media = Snapshot::default();
        media.update(Medium::SaveRam, progress, 0);
        save.commit(&media)?;
        drop(save);
        self.library
            .record_session(&self.player, game, SystemTime::now(), hour)?;
        self.library.end_session(&self.player, game, true)?;
        Ok(())
    }

    fn save_dir(&self, game: &GameId) -> PathBuf {
        let saves = self.dir.path().join("data/saves");
        saves.join(self.player.to_string()).join(game.to_string())
    }

    /// Whether the game, once it is here, goes on from `progress`.
    fn goes_on_from(&self, game: &GameId, progress: &[u8]) -> Outcome<bool> {
        self.library.waiting_saves(&self.player, game)?;
        let newest = bathynomos_container::newest(&self.save_dir(game))?;
        Ok(newest.is_some_and(|(_, media)| media.get(Medium::SaveRam) == Some(progress)))
    }
}

/// What the engine wrote of a save, without what the library adds for itself.
fn written(save_dir: &Path) -> std::io::Result<Contents> {
    Contents::read(save_dir, |path| {
        Ok(match path.starts_with('.') {
            true => save::Part::None,
            false => save::Part::Whole,
        })
    })
}

fn device(introduction: Introduction, transport: PublicKey) -> Outcome<Device> {
    Ok(Device {
        key: introduction.key,
        transport,
        proof: introduction.proof,
        kind: introduction.kind,
        name: introduction.name,
        version: 1,
    })
}

/// Waits until `is_so`.
async fn until(what: &str, mut is_so: impl FnMut() -> Outcome<bool>) -> Outcome {
    let reached = async {
        while !is_so()? {
            sleep(Duration::from_millis(20)).await;
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    };
    timeout(LIMIT, reached)
        .await
        .map_err(|_| format!("not in time: {what}"))?
}

/// A command that a person answers.
struct Asking {
    process: Child,
    said: BufReader<ChildStdout>,
    answers: ChildStdin,
}

impl Asking {
    fn start(data: &Path, command: &str, option: Option<&str>) -> Outcome<Self> {
        let mut process = program(data, command)
            .args(option)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            said: BufReader::new(process.stdout.take().ok_or("no output")?),
            answers: process.stdin.take().ok_or("no input")?,
            process,
        })
    }

    /// The next line that `is_it` holds for.
    fn line(&mut self, is_it: impl Fn(&str) -> bool) -> Outcome<String> {
        let mut line = String::new();
        while self.said.read_line(&mut line)? > 0 {
            if is_it(line.trim()) {
                return Ok(line.trim().to_owned());
            }
            line.clear();
        }
        Err("the command ended".into())
    }
}

/// A service that runs, with its directory.
struct Service {
    root: TempDir,
    _books: TempDir,
    running: Running,
}

impl Service {
    fn start(root: TempDir) -> Outcome<Self> {
        let books = tempfile::tempdir()?;
        let running = Running::start(
            program(root.path(), "serve")
                .args(["--name", "Attic"])
                .env("BATHYNOMOS_HOME_BOOKS", books.path())
                .env("RUST_LOG", "bathynomos_home=debug,info")
                .env("NO_COLOR", "1"),
        )?;
        Ok(Self {
            root,
            _books: books,
            running,
        })
    }

    /// Where it listens, once it is on the network.
    async fn address(&self) -> Outcome<SocketAddr> {
        self.logs("on the network", 0).await?;
        let status = self.says(&["status"])?;
        let port = status.lines().find_map(|line| line.strip_prefix("Port:"));
        let port = port.and_then(|port| port.trim().split(' ').next());
        let port = port.ok_or("no port")?.parse()?;
        Ok(SocketAddr::from(([127, 0, 0, 1], port)))
    }

    /// Waits until the log says `what` after its first `from` bytes.
    async fn logs(&self, what: &str, from: usize) -> Outcome {
        until(what, || {
            let log = self.running.log();
            Ok(log.get(from..).is_some_and(|new| new.contains(what)))
        })
        .await
    }

    /// Waits until the consoles taught it something of `part`.
    async fn learns(&self, part: Part, from: usize) -> Outcome {
        self.logs(&format!("new part={part:?}"), from).await
    }

    /// Waits until `console` is connected, and the service has looked at all that it had then.
    async fn is_joined_by(&self, console: &mut Console) -> Outcome {
        let told = self.running.log().len();
        console.join(self.address().await?).await?;
        self.learns(Part::Wanted, told).await
    }

    fn says(&self, command: &[&str]) -> Outcome<String> {
        let (name, rest) = command.split_first().ok_or("no command")?;
        let output = program(self.root.path(), name).args(rest).output()?;
        Ok(text(&output.stdout) + &text(&output.stderr))
    }

    /// Pairs `console`, whose player compares the digits and adds what it was paired with.
    async fn pair(&self, console: &mut Console) -> Outcome<PublicKey> {
        let command = self.asks_for(console.kind)?;
        self.pair_with(command, console).await
    }

    /// A command that waits for a device of this kind.
    fn asks_for(&self, kind: DeviceKind) -> Outcome<Asking> {
        let option = (kind == DeviceKind::Application).then_some("--application");
        let mut command = Asking::start(self.root.path(), "pair", option)?;
        command.line(|line| line.contains(" choose"))?;
        Ok(command)
    }

    async fn pair_with(&self, mut command: Asking, console: &mut Console) -> Outcome<PublicKey> {
        console.node()?.open_pairing(None);
        console.node()?.pair_at(self.address().await?);
        let compare = console
            .hears(|event| matches!(event, Event::Compare { .. }))
            .await?;
        let Event::Compare { digits, with } = compare else {
            return Err("no digits".into());
        };
        assert_eq!((with.kind, &*with.name), (DeviceKind::HomeService, "Attic"));
        let shown = command.line(|line| line.len() == 7 && line.replace(' ', "").len() == 6)?;
        assert_eq!(shown.replace(' ', ""), digits.to_string());
        command.answers.write_all(b"y\n")?;
        console.node()?.answer_pairing(digits, true);
        let paired = console
            .hears(|event| matches!(event, Event::Paired { .. }))
            .await?;
        let Event::Paired {
            with, transport, ..
        } = paired
        else {
            return Err("not paired".into());
        };
        let key = with.key;
        console.adds(&device(*with, transport)?)?;
        console.node()?.devices_changed();
        command.line(|line| line.starts_with("Paired with"))?;
        assert!(command.process.wait()?.success());
        Ok(key)
    }
}

/// Two consoles of a home whose players are the same person, and that know the service. The
/// second one is off, and has met neither.
async fn home(service: &Service) -> Outcome<(Console, Console)> {
    let (mut salon, bedroom) = (Console::new("Salon")?, Console::new("Bedroom")?);
    salon.turn_on().await?;
    let attic = service.pair(&mut salon).await?;
    salon
        .hears(|event| matches!(event, Event::Online { device, .. } if *device == attic))
        .await?;
    salon.adds(&bedroom.device()?)?;
    salon.node()?.devices_changed();
    bedroom.adds(&salon.device()?)?;
    let known = salon.library.device_list()?.statements();
    bedroom.library.learn_devices(&known)?;
    until("the service knows both", || {
        Ok(service.says(&["devices"])?.contains("Bedroom"))
    })
    .await?;
    Ok((salon, bedroom))
}

#[tokio::test(flavor = "multi_thread")]
async fn two_consoles_never_on_together_share_all_through_the_service() -> Outcome {
    let service = Service::start(tempfile::tempdir()?)?;
    let (mut salon, mut bedroom) = home(&service).await?;
    let quest = salon.import(&[1; 4096])?;
    salon.play(&quest, b"one")?;
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::Add)?;
    let told = service.running.log().len();
    salon.node()?.changed();
    for part in [Part::Players, Part::Saves] {
        service.learns(part, told).await?;
    }
    salon.told_its_game().await?;
    salon.turn_off().await;

    service.is_joined_by(&mut bedroom).await?;
    until("the players are known", || {
        Ok(!bedroom.library.home_players()?.is_empty())
    })
    .await?;
    let answer = ProfileAnswer::SameAs(salon.player);
    assert!(
        bedroom
            .library
            .answer_for_profile(&bedroom.player, answer)?
    );
    bedroom.node()?.changed();
    bedroom
        .hears(|event| matches!(event, Event::Learnt(Part::Saves)))
        .await?;

    // The game is on a console that is off: the service brings it once that one is back.
    let elsewhere = || bedroom.library.games_elsewhere(&|_| true);
    until("the game is listed", || Ok(!elsewhere()?.is_empty())).await?;
    let key = elsewhere()?[0].versions[0].key.clone();
    let told = service.running.log().len();
    assert!(bedroom.library.want_game(&key)?);
    bedroom.node()?.changed();
    service.learns(Part::Wanted, told).await?;
    bedroom.turn_off().await;

    salon.join(service.address().await?).await?;
    service.logs("a game came", 0).await?;
    salon.turn_off().await;

    bedroom.join(service.address().await?).await?;
    bedroom.node()?.fetch(key.clone(), None);
    bedroom
        .hears(|event| {
            matches!(event, Event::Transfer { game, state: TransferState::Done } if *game == key)
        })
        .await?;
    assert!(bedroom.goes_on_from(&quest, b"one")?);
    bedroom.play(&quest, b"two")?;
    let told = service.running.log().len();
    bedroom.node()?.changed();
    service.learns(Part::Saves, told).await?;
    bedroom.turn_off().await;

    salon.join(service.address().await?).await?;
    until("the save came back", || salon.goes_on_from(&quest, b"two")).await
}

/// A game of one system stands for them all, as in the test of the library that sends these saves
/// from one console to another. That each is then read by its game is for the tests of the engines.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_save_of_each_system_comes_back_whole_from_the_service() -> Outcome {
    let service = Service::start(tempfile::tempdir()?)?;
    let (mut salon, mut bedroom) = home(&service).await?;
    let mut saves = Vec::new();
    for (number, system) in (0..).zip(SystemId::ALL) {
        let content = [number; 4096];
        let game = salon.import(&content)?;
        assert_eq!(bedroom.import(&content)?, game);
        let save_dir = salon.save_dir(&game);
        fs::create_dir_all(&save_dir)?;
        kept::restore(system.as_str(), &save_dir)?;
        saves.push((system, game, written(&save_dir)?));
    }
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::Add)?;
    salon.node()?.changed();
    let known = salon.library.device_list()?;
    let attic = (known.devices()).find(|it| it.kind == DeviceKind::HomeService);
    let attic = attic.ok_or("no service")?.key;
    let all_are_there = async {
        loop {
            let answer = salon.asks(&attic, Request::Saves).await?;
            if matches!(answer, Answer::Saves(there) if there.len() == saves.len()) {
                return Ok::<_, Box<dyn std::error::Error>>(());
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(LIMIT, all_are_there).await??;
    salon.turn_off().await;

    bedroom.join(service.address().await?).await?;
    until("the players are known", || {
        Ok(!bedroom.library.home_players()?.is_empty())
    })
    .await?;
    let answer = ProfileAnswer::SameAs(salon.player);
    assert!(
        bedroom
            .library
            .answer_for_profile(&bedroom.player, answer)?
    );
    bedroom.node()?.changed();
    for (system, game, expected) in saves {
        until(&format!("the save of {system} is here"), || {
            bedroom.library.waiting_saves(&bedroom.player, &game)?;
            let save_dir = bedroom.save_dir(&game);
            Ok(save_dir.exists() && written(&save_dir)? == expected)
        })
        .await?;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_that_a_console_no_longer_asks_for_leaves_the_service() -> Outcome {
    let service = Service::start(tempfile::tempdir()?)?;
    let (mut salon, mut bedroom) = home(&service).await?;
    salon.import(&[1; 4096])?;
    salon.node()?.changed();
    salon.told_its_game().await?;
    salon.turn_off().await;

    service.is_joined_by(&mut bedroom).await?;
    let elsewhere = || bedroom.library.games_elsewhere(&|_| true);
    until("the game is listed", || Ok(!elsewhere()?.is_empty())).await?;
    let key = elsewhere()?[0].versions[0].key.clone();
    let told = service.running.log().len();
    bedroom.library.want_game(&key)?;
    bedroom.node()?.changed();
    service.learns(Part::Wanted, told).await?;
    bedroom.turn_off().await;

    salon.join(service.address().await?).await?;
    service.logs("a game came", 0).await?;
    salon.turn_off().await;

    bedroom.library.unwant_game(&key)?;
    bedroom.join(service.address().await?).await?;
    service.logs("a game that passed through leaves", 0).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_is_taken_out_and_the_service_changes_home() -> Outcome {
    let service = Service::start(tempfile::tempdir()?)?;
    let (salon, mut bedroom) = home(&service).await?;

    let removed = service.says(&["remove", "Bedroom"])?;
    assert!(
        removed.contains("\"Bedroom\" is out of the home"),
        "{removed}"
    );
    let devices = service.says(&["devices"])?;
    assert!(!devices.contains("Bedroom"), "{devices}");
    bedroom.turn_on().await?;
    bedroom.node()?.pair_at(service.address().await?);
    bedroom
        .hears(|event| matches!(event, Event::RemovedFromHome { .. }))
        .await?;

    let list = salon.library.device_list()?;
    let attic = list
        .devices()
        .find(|device| device.kind == DeviceKind::HomeService)
        .ok_or("no service")?
        .key;
    let told = service.running.log().len();
    salon
        .library
        .change_devices(|list, key| list.remove(key, &attic))??;
    salon.node()?.devices_changed();
    service.logs("on the network", told).await?;
    let mut other = Console::new("Kitchen")?;
    other.turn_on().await?;
    assert_ne!(service.pair(&mut other).await?, attic);
    let devices = service.says(&["devices"])?;
    assert!(
        devices.contains("Kitchen") && !devices.contains("Salon"),
        "{devices}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn applications_are_paired_with_or_without_a_console() -> Outcome {
    let service = Service::start(tempfile::tempdir()?)?;
    let mut phone = Console::application("Phone").await?;
    let mut thief = Console::new("Thief")?;
    thief.turn_on().await?;
    let command = service.asks_for(DeviceKind::Application)?;
    thief.node()?.open_pairing(None);
    thief.node()?.pair_at(service.address().await?);
    // It is no application, and the command goes on waiting for one.
    thief
        .hears(|event| matches!(event, Event::PairingFailed(_)))
        .await?;
    thief.turn_off().await;
    let attic = service.pair_with(command, &mut phone).await?;
    phone
        .hears(|event| matches!(event, Event::Online { device, .. } if *device == attic))
        .await?;
    let books = Request::Books {
        known: None,
        from: 0,
    };
    let is_told = async {
        loop {
            match phone.asks(&attic, books.clone()).await? {
                Answer::Books(None) => sleep(Duration::from_millis(20)).await,
                answer => return Ok::<_, Box<dyn std::error::Error>>(answer),
            }
        }
    };
    let answer = timeout(LIMIT, is_told).await??;
    assert!(matches!(answer, Answer::Books(Some(_))), "{answer:?}");
    for refused in [Request::Overview, Request::Players, Request::Saves] {
        assert_eq!(phone.asks(&attic, refused).await?, Answer::Refused);
    }

    let places = phone.asks(&attic, Request::Places { known: None });
    assert!(matches!(places.await?, Answer::Places(_)));
    let nobody = service.says(&["reader", "Phone", "Ana"])?;
    assert!(nobody.contains("No player is known yet"), "{nobody}");

    // A console comes, and the phone stays; then another reader, but no other console.
    let mut salon = Console::new("Salon")?;
    salon.turn_on().await?;
    service.pair(&mut salon).await?;
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::Add)?;
    let told = service.running.log().len();
    salon.node()?.changed();
    service.learns(Part::Players, told).await?;
    let devices = service.says(&["devices"])?;
    assert!(devices.contains("\"Player 1\" reads on it"), "{devices}");
    let chosen = service.says(&["reader", "Phone", "Player 1"])?;
    assert!(
        chosen.contains("\"Player 1\" reads on \"Phone\""),
        "{chosen}"
    );
    let mut reader = Console::application("Reader").await?;
    service.pair(&mut reader).await?;
    let known = salon.library.device_list()?;
    assert!(known.devices().all(|it| it.kind == DeviceKind::HomeService));
    let again = service.says(&["pair"])?;
    assert!(again.contains("a home that has a console"), "{again}");
    let known = phone.library.device_list()?;
    assert!(known.devices().all(|it| it.key == attic));

    // The word of an application takes nothing out; that of the terminal does.
    phone
        .library
        .change_devices(|list, key| list.remove(key, &attic))??;
    phone.node()?.devices_changed();
    until("the phone left", || {
        let devices = service.says(&["devices"])?;
        Ok(devices
            .lines()
            .any(|it| it.contains("Phone") && it.contains("not connected")))
    })
    .await?;
    let removed = service.says(&["remove", "Reader"])?;
    assert!(
        removed.contains("\"Reader\" is out of the home"),
        "{removed}"
    );
    reader
        .hears(|event| matches!(event, Event::RemovedFromHome { .. }))
        .await?;
    let devices = service.says(&["devices"])?;
    assert!(
        devices.contains("Salon") && !devices.contains("Reader"),
        "{devices}"
    );
    assert_eq!(
        service
            .pair(&mut Console::application("Tablet").await?)
            .await?,
        attic
    );
    Ok(())
}
