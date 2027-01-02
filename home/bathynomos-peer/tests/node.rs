//! Devices of a home that meet over the loopback interface.

mod home;

use std::net::SocketAddr;
use std::os::unix::fs::FileExt as _;
use std::sync::Arc;

use bathynomos_peer::{
    Answer, BookDetails, BookList, BookPart, CandidateId, ChosenReader, CoverSize, DeviceKind,
    Event, GameKey, GameList, Guests, Item, Moved, PairingFailure, Part, Place, PlaceMove, Player,
    PlayerLook, PublicKey, Request, RequestError, SMALL_FILES_COUNT, Statements, Store as _,
    TransferFailure, TransferState, Transport, TransportError, Use,
};
use bathynomos_save::{Digest, Revision, Shared};
use home::relay::Relay;
use home::store::{Called, MemoryStore};
use home::{
    Error, Member, OneBook, READER, TestResult, bytes, connect, game, introduce, kept, list_of,
    player, two_connected,
};

const MIB: usize = 1 << 20;

/// Both players add a device, and one of them types the address of the other.
async fn both_look(one: &Member, other: &Member) -> TestResult {
    one.node()?.open_pairing(None);
    other.node()?.open_pairing(None);
    one.node()?.pair_at(other.address());
    Ok(())
}

async fn wait_paired(member: &mut Member) -> Result<PublicKey, Error> {
    member
        .wait_for("the end of the pairing", |event| match event {
            Event::Paired { with, .. } => Some(with.key),
            _ => None,
        })
        .await
}

async fn wait_failure(member: &mut Member) -> Result<PairingFailure, Error> {
    member
        .wait_for("the failure of the pairing", |event| match event {
            Event::PairingFailed(failure) => Some(failure),
            _ => None,
        })
        .await
}

/// Waits for the state of a transfer that `pick` takes.
async fn wait_transfer(
    member: &mut Member,
    of: &GameKey,
    mut pick: impl FnMut(&TransferState) -> bool,
) -> Result<TransferState, Error> {
    member
        .wait_for("the transfer", |event| match event {
            Event::Transfer { game, state } if game == *of && pick(&state) => Some(state),
            _ => None,
        })
        .await
}

fn is_over(state: &TransferState) -> bool {
    matches!(state, TransferState::Done | TransferState::Failed(_))
}

#[tokio::test]
async fn two_devices_pair_and_stay_connected() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut other = Member::console("Other").await?;
    both_look(&one, &other).await?;
    let (digits, with) = one.wait_digits().await?;
    assert_eq!((with.key, with.name.as_str()), (other.id(), "Other"));
    let (same, with) = other.wait_digits().await?;
    assert_eq!(digits, same);
    assert_eq!(with.key, one.id());

    one.node()?.answer_pairing(digits, true);
    other.node()?.answer_pairing(digits, true);
    assert_eq!(wait_paired(&mut one).await?, other.id());
    // One end leaves the page at once: the other still learns that both agreed.
    one.node()?.close_pairing();
    assert_eq!(wait_paired(&mut other).await?, one.id());
    other.node()?.close_pairing();

    introduce(&one, &other)?;
    let (one_id, other_id) = (one.id(), other.id());
    one.wait_online(&other_id).await?;
    other.wait_online(&one_id).await?;
    // Again after one was off, from the address where it was.
    other.stop().await;
    one.wait_offline(&other_id).await?;
    other.start().await?;
    one.wait_online(&other_id).await?;
    Ok(())
}

#[tokio::test]
async fn a_player_who_says_no_ends_it_for_both() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut other = Member::console("Other").await?;
    both_look(&one, &other).await?;
    let (digits, _) = one.wait_digits().await?;
    other.wait_digits().await?;
    one.node()?.answer_pairing(digits, true);
    other.node()?.answer_pairing(digits, false);
    assert_eq!(wait_failure(&mut one).await?, PairingFailure::Different);
    assert_eq!(wait_failure(&mut other).await?, PairingFailure::Different);

    // The devices still see each other, and the next attempt has other digits.
    let id = candidate(&mut other, "One").await?;
    other.node()?.pair(id);
    one.wait_digits().await?;
    other.wait_digits().await?;
    // A page that closes ends it for the other, with no word here.
    other.node()?.close_pairing();
    assert_eq!(wait_failure(&mut one).await?, PairingFailure::Refused);
    one.node()?.pair_at(other.address());
    assert_eq!(wait_failure(&mut one).await?, PairingFailure::Refused);
    // A device that stops is lost.
    other.node()?.open_pairing(None);
    one.node()?.pair_at(other.address());
    one.wait_digits().await?;
    other.stop().await;
    assert_eq!(wait_failure(&mut one).await?, PairingFailure::Lost);
    Ok(())
}

/// The candidate of this name. An attempt at pairing makes both ends list each other.
async fn candidate(member: &mut Member, name: &str) -> Result<CandidateId, Error> {
    // The list is told again with each connection, so that of a third device is enough.
    let mut third = Member::console("Third").await?;
    third.node()?.open_pairing(None);
    third.node()?.pair_at(member.address());
    let found = member
        .wait_for("the list of candidates", |event| match event {
            Event::Candidates(all) => all.iter().find(|one| one.name == name).map(|one| one.id),
            _ => None,
        })
        .await;
    third.stop().await;
    found
}

#[tokio::test]
async fn two_players_who_choose_each_other_at_once_pair_once() -> TestResult {
    for _ in 0..5 {
        let mut one = Member::console("One").await?;
        let mut other = Member::console("Other").await?;
        both_look(&one, &other).await?;
        other.node()?.pair_at(one.address());
        let (digits, _) = one.wait_digits().await?;
        let (same, _) = other.wait_digits().await?;
        assert_eq!(digits, same);
        one.node()?.answer_pairing(digits, true);
        other.node()?.answer_pairing(digits, true);
        for member in [&mut one, &mut other] {
            let outcome = member.wait_for("the end of the pairing", |event| match event {
                Event::Paired { .. } => Some(Ok(())),
                Event::PairingFailed(failure) => Some(Err(failure)),
                Event::Compare { .. } => Some(Err(PairingFailure::Different)),
                _ => None,
            });
            assert_eq!(outcome.await?, Ok(()));
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_console_carries_the_save_of_another_to_a_third() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut carrier = Member::console("Carrier").await?;
    let mut third = Member::off("Third", DeviceKind::Console)?;
    introduce(&one, &carrier)?;
    introduce(&carrier, &third)?;
    let files = [("save.srm", bytes(1, 40_000)), ("empty", Vec::new())];
    let key = one.store.play(player(), game("A"), &files)?;
    connect(&mut carrier, &mut one).await?;
    carrier
        .wait_until("the save", |store| store.has_save(&key))
        .await?;
    one.stop().await;

    third.start().await?;
    connect(&mut carrier, &mut third).await?;
    let id = third.id();
    third
        .wait_until("the save", |store| store.has_save(&key))
        .await?;
    assert_eq!(third.store.read(&Digest::of(&files[0].1))?, files[0].1);
    // It knows the first console too, which it never met.
    third
        .wait_until("the first console", |store| {
            store.with_devices(|list| list.device(&one.id()).is_some())
        })
        .await?;

    // A save made while they are connected follows, and what goes round ends.
    let later = third.store.play(player(), game("B"), &files)?;
    third.node()?.changed();
    carrier
        .wait_until("the later save", |store| store.has_save(&later))
        .await?;
    one.start().await?;
    let carrier_id = carrier.id();
    one.wait_online(&carrier_id).await?;
    one.wait_until("the later save", |store| store.has_save(&later))
        .await?;
    for member in [&one, &carrier, &third] {
        assert!(member.store.learnt() < 20, "{}", member.store.learnt());
        let node = member.node()?.clone();
        assert!(node.port() != 0 && member.address().port() == node.port());
    }
    assert_ne!(id, carrier_id);
    Ok(())
}

#[tokio::test]
async fn a_save_that_was_cut_goes_on_where_it_stopped() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut other = Member::console("Other").await?;
    introduce(&one, &other)?;
    let relay = Relay::before(one.address(), 3 * MIB).await?;
    let files = [("large", bytes(2, 12 * MIB)), ("small", bytes(3, 100))];
    let large = Digest::of(&files[0].1);
    let (who, what) = (player(), game("A"));
    let key = one.store.play(who, what, &files)?;
    let arriving = |over: bool| {
        move |event| match event {
            Event::SavesArriving {
                player,
                game,
                is_over,
                ..
            } if (player, game, is_over) == (who, what, over) => Some(()),
            _ => None,
        }
    };
    other.node()?.pair_at(relay.address);
    other
        .wait_for("the save on its way", arriving(false))
        .await?;
    relay.holds().await?;
    tokio::join!(one.stop(), async { relay.go_on() });
    other
        .wait_for("the end of the transfer", arriving(true))
        .await?;
    let held = other.store.arrived(&large);
    assert!(held > 0 && held < files[0].1.len() as u64, "{held}");
    assert!(!other.store.has_save(&key));

    one.start().await?;
    other
        .wait_until("the save", |store| store.has_save(&key))
        .await?;
    assert_eq!(other.store.read(&large)?, files[0].1);
    let sinks: Vec<_> = other
        .store
        .called()
        .into_iter()
        .filter(|called| matches!(called, Called::Sink(digest, _) if *digest == large))
        .collect();
    assert_eq!(sinks, [Called::Sink(large, 0), Called::Sink(large, held)]);
    Ok(())
}

#[tokio::test]
async fn a_corrupt_file_is_refused() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut other = Member::console("Other").await?;
    introduce(&one, &other)?;
    let (damaged, sound) = (bytes(4, 5000), bytes(5, 5000));
    let digest = Digest::of(&damaged);
    let who = player();
    let wrong = one.store.play(who, game("A"), &[("a", damaged.clone())])?;
    let right = one.store.play(who, game("B"), &[("b", sound)])?;
    one.store.set_corrupt(digest, true);
    connect(&mut one, &mut other).await?;
    // The other save comes all the same.
    other
        .wait_until("the sound save", |store| store.has_save(&right))
        .await?;
    other
        .wait_until("the second try", |store| {
            store
                .called()
                .iter()
                .filter(|called| **called == Called::Damaged(digest))
                .count()
                == 2
        })
        .await?;
    assert!(!other.store.has_save(&wrong));
    assert_eq!(other.store.arrived(&digest), 0);
    // Once the console is whole again, a change there is enough.
    one.store.set_corrupt(digest, false);
    one.store.play(who, game("C"), &[("c", bytes(6, 10))])?;
    one.node()?.changed();
    other
        .wait_until("the repaired save", |store| store.has_save(&wrong))
        .await?;
    assert_eq!(other.store.read(&digest)?, damaged);
    Ok(())
}

#[tokio::test]
async fn a_device_that_is_not_paired_gets_nothing() -> TestResult {
    let (mut one, mut other) = two_connected().await?;
    let stranger = bathynomos_peer::SecretKey::generate()?;
    let guests = Arc::new(Guests::default());
    guests.set([one.device().transport], []);
    let transport = Transport::open_at(
        &stranger,
        guests,
        SocketAddr::from(([127, 0, 0, 1], 0)),
        &[],
    )?;
    let refusal = match transport.connect(one.address(), Use::Exchange).await {
        Ok(connection) => connection.closed().await,
        Err(error) => error,
    };
    assert!(matches!(refusal, TransportError::Refused), "{refusal:?}");
    // Nor does one that knows this one, and that this one does not know.
    let hopeful = Member::console("Hopeful").await?;
    hopeful.sign(&one.device())?;
    hopeful.node()?.pair_at(one.address());
    // The others go on meanwhile.
    let key = one
        .store
        .play(player(), game("A"), &[("a", bytes(7, 10))])?;
    one.node()?.changed();
    other
        .wait_until("the save", |store| store.has_save(&key))
        .await?;
    assert!(!hopeful.store.has_save(&key));
    assert!(matches!(
        one.node()?.request(&hopeful.id(), Request::Overview).await,
        Err(RequestError::Offline)
    ));
    one.stop().await;
    Ok(())
}

#[tokio::test]
async fn a_removed_device_is_refused_by_each_that_heard_of_it() -> TestResult {
    let (mut one, mut other) = two_connected().await?;
    let mut gone = Member::console("Gone").await?;
    introduce(&one, &gone)?;
    connect(&mut one, &mut gone).await?;
    let (one_id, other_id, gone_id) = (one.id(), other.id(), gone.id());
    // The other learns of it through the first, and both ends can then call each other.
    for (member, id) in [(&mut other, gone_id), (&mut gone, other_id)] {
        member
            .wait_until("the third console", |store| {
                store.with_devices(|list| list.device(&id).is_some())
            })
            .await?;
    }
    connect(&mut gone, &mut other).await?;

    one.remove(&gone_id)?;
    one.wait_offline(&gone_id).await?;
    // It was connected to both, and is told by both.
    let mut by = Vec::new();
    while by.len() < 2 {
        let device = gone.wait_for("the refusal", |event| match event {
            Event::RemovedFromHome { by } => Some(by),
            _ => None,
        });
        by.push(device.await?);
    }
    by.sort_unstable();
    let mut both = [one_id, other_id];
    both.sort_unstable();
    assert_eq!(by, both);

    // Restored from an old disk, it is refused still.
    let key = one
        .store
        .play(player(), game("A"), &[("a", bytes(8, 10))])?;
    gone.stop().await;
    gone.start().await?;
    gone.node()?.pair_at(other.address());
    let by = gone.wait_for("the refusal", |event| match event {
        Event::RemovedFromHome { by } => Some(by),
        _ => None,
    });
    assert_eq!(by.await?, other_id);
    one.node()?.changed();
    other
        .wait_until("the save", |store| store.has_save(&key))
        .await?;
    assert!(!gone.store.has_save(&key));
    Ok(())
}

#[tokio::test]
async fn a_game_goes_on_from_another_device_when_the_first_goes_away() -> TestResult {
    let mut first = Member::console("First").await?;
    let mut second = Member::off("Second", DeviceKind::HomeService)?;
    let mut to = Member::console("To").await?;
    introduce(&first, &to)?;
    introduce(&to, &second)?;
    let files = [
        ("disc.bin", bytes(9, 12 * MIB)),
        ("track.cue", bytes(10, 50)),
    ];
    let key = first.store.install("Disc", &files)?;
    assert_eq!(second.store.install("Disc", &files)?, key);
    let relay = Relay::before(first.address(), 4 * MIB).await?;

    to.node()?.fetch(key.clone(), None);
    let waiting = wait_transfer(&mut to, &key, |_| true).await?;
    assert_eq!(waiting, TransferState::Waiting);
    to.node()?.pair_at(relay.address);
    relay.holds().await?;
    second.start().await?;
    connect(&mut second, &mut to).await?;
    tokio::join!(first.stop(), async { relay.go_on() });
    let size: u64 = files.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    let second_id = second.id();
    let from_second = wait_transfer(
        &mut to,
        &key,
        |state| matches!(state, TransferState::Copying { from, .. } if *from == second_id),
    );
    let TransferState::Copying {
        received, size: of, ..
    } = from_second.await?
    else {
        return Err("not a copy".into());
    };
    assert_eq!(of, size);
    assert!(received > MIB as u64, "it began again: {received}");
    assert_eq!(
        wait_transfer(&mut to, &key, is_over).await?,
        TransferState::Done
    );
    assert!(to.store.has_game(&key));
    assert_eq!(to.store.read(&Digest::of(&files[0].1))?, files[0].1);
    // The device that gave it sees it in the list of the other, with its cover.
    second
        .wait_until("the list of the other", |store| {
            store.games(&to.id()).is_ok_and(|list| {
                list.and_then(|list| GameList::said_by(&to.id(), &list))
                    .is_some_and(|list| list.games.iter().any(|listed| listed.key == key))
            })
        })
        .await?;
    Ok(())
}

#[tokio::test]
async fn small_files_come_many_at_a_time() -> TestResult {
    let (one, mut other) = two_connected().await?;
    let mut files: Vec<_> = (0..SMALL_FILES_COUNT + 100)
        .map(|number| (format!("small {number}"), number.to_be_bytes().to_vec()))
        .collect();
    let large = bytes(12, 2_000_000);
    files.push(("empty".to_owned(), Vec::new()));
    files.push(("large".to_owned(), large.clone()));
    let files: Vec<_> = files
        .iter()
        .map(|(name, file)| (name.as_str(), file.clone()))
        .collect();
    let key = one.store.install("Game", &files)?;
    other.node()?.fetch(key.clone(), None);
    other
        .wait_until("the game", |store| store.has_game(&key))
        .await?;
    let called = other.store.called();
    let large = Called::Sink(Digest::of(&large), 0);
    let together = [SMALL_FILES_COUNT, 101].map(Called::SmallFiles);
    assert_eq!(called, [&together[..], &[large]].concat());
    Ok(())
}

#[tokio::test]
async fn a_game_that_cannot_come_says_why() -> TestResult {
    let (one, mut other) = two_connected().await?;
    let file = bytes(11, 100_000);
    let digest = Digest::of(&file);
    let key = one.store.install("Game", &[("rom", file)])?;
    one.store.set_corrupt(digest, true);
    other.node()?.fetch(key.clone(), None);
    assert_eq!(
        wait_transfer(&mut other, &key, is_over).await?,
        TransferState::Failed(TransferFailure::Damaged)
    );
    one.store.set_corrupt(digest, false);
    other.store.set_room(1000);
    other.node()?.fetch(key.clone(), None);
    assert_eq!(
        wait_transfer(&mut other, &key, is_over).await?,
        TransferState::Failed(TransferFailure::NoRoom)
    );
    other.store.set_room(u64::MAX);

    // The other knows the list, with this game, and the game is gone since.
    one.node()?.changed();
    let id = one.id();
    other
        .wait_until("the list of games", |store| {
            store.games(&id).is_ok_and(|list| list.is_some())
        })
        .await?;
    one.node()?
        .request(
            &other.id(),
            Request::Ask {
                service: "echo".to_owned(),
                body: String::new(),
            },
        )
        .await?;
    let before = other.store.games(&id)?;
    one.store.uninstall(&key);
    assert_eq!(other.store.games(&id)?, before);
    other.node()?.fetch(key.clone(), None);
    assert_eq!(
        wait_transfer(&mut other, &key, is_over).await?,
        TransferState::Failed(TransferFailure::Gone)
    );
    Ok(())
}

#[tokio::test]
async fn a_game_waits_behind_the_one_that_is_played() -> TestResult {
    let (one, mut other) = two_connected().await?;
    let file = bytes(12, 3 * MIB);
    let key = one.store.install("Game", &[("rom", file.clone())])?;
    other.node()?.hold_games(true);
    other.node()?.fetch(key.clone(), None);
    assert_eq!(
        wait_transfer(&mut other, &key, |_| true).await?,
        TransferState::Waiting
    );
    // Saves go on.
    let save = one
        .store
        .play(player(), game("A"), &[("a", bytes(13, 10))])?;
    one.node()?.changed();
    other
        .wait_until("the save", |store| store.has_save(&save))
        .await?;
    assert!(other.store.called().iter().all(|called| {
        !matches!(called, Called::Sink(digest, _) if *digest == Digest::of(&file))
    }));
    // The device that gives it holds it back too.
    one.node()?.hold_games(true);
    other.node()?.hold_games(false);
    one.node()?.hold_games(false);
    assert_eq!(
        wait_transfer(&mut other, &key, is_over).await?,
        TransferState::Done
    );
    Ok(())
}

#[tokio::test]
async fn a_game_that_is_no_longer_wanted_is_dropped() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut other = Member::console("Other").await?;
    introduce(&one, &other)?;
    let file = bytes(14, 8 * MIB);
    let digest = Digest::of(&file);
    let key = one.store.install("Game", &[("rom", file)])?;
    let relay = Relay::before(one.address(), 2 * MIB).await?;
    other.node()?.fetch(key.clone(), None);
    other.node()?.pair_at(relay.address);
    relay.holds().await?;
    let of = key.clone();
    other.node()?.stop_fetching(&key, false);
    other.node()?.stop_fetching(&key, true);
    relay.go_on();
    // Only the store hears of it: another save tells when the node went on.
    let save = one
        .store
        .play(player(), game("A"), &[("a", bytes(15, 10))])?;
    one.node()?.changed();
    other
        .wait_until("the save", |store| {
            store.has_save(&save)
                && store
                    .called()
                    .contains(&Called::Abandoned(Item::Game(of.clone())))
        })
        .await?;
    assert!(other.store.called().contains(&Called::Sink(digest, 0)));
    assert_eq!(other.store.arrived(&digest), 0);
    assert!(!other.store.has_game(&key));
    one.stop().await;
    Ok(())
}

#[tokio::test]
async fn a_program_answers_another_device() -> TestResult {
    let (one, other) = two_connected().await?;
    let ask = |service: &str, body: String| Request::Ask {
        service: service.to_owned(),
        body,
    };
    let (node, to) = (one.node()?, other.id());
    let answer = node.request(&to, ask("echo", "hello".to_owned())).await?;
    assert_eq!(answer, Answer::Told("HELLO".to_owned()));
    let answer = node.request(&to, ask("nobody", String::new())).await?;
    assert_eq!(answer, Answer::Unsupported);
    let largest = ask("echo", "a".repeat(bathynomos_peer::ASK_LIMIT));
    let answer = node.request(&to, largest).await?;
    assert_eq!(answer, Answer::Told("A".repeat(bathynomos_peer::ASK_LIMIT)));
    let too_large = ask("echo", "a".repeat(bathynomos_peer::ASK_LIMIT + 1));
    assert!(matches!(
        node.request(&to, too_large).await,
        Err(RequestError::TooLarge)
    ));
    assert_eq!(
        node.request(&to, ask("long", String::new())).await?,
        Answer::Failed
    );
    let stranger = bathynomos_peer::SecretKey::generate()?.public();
    assert!(matches!(
        node.request(&stranger, Request::Overview).await,
        Err(RequestError::Offline)
    ));
    Ok(())
}

#[tokio::test]
async fn an_application_learns_of_keepers_alone() -> TestResult {
    let (mut one, other) = two_connected().await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    let tablet = Member::off("Tablet", DeviceKind::Application)?;
    one.sign(&tablet.device())?;
    introduce(&one, &phone)?;
    let key = one
        .store
        .play(player(), game("A"), &[("a", bytes(16, 10))])?;
    connect(&mut phone, &mut one).await?;
    phone
        .wait_until("the other console", |store| {
            store.with_devices(|list| list.device(&other.id()).is_some())
        })
        .await?;
    assert!(
        phone
            .store
            .with_devices(|list| list.device(&tablet.id()).is_none())
    );
    let (node, to) = (phone.node()?, one.id());
    let game = GameKey {
        game: key.game,
        version: Digest::of(b""),
    };
    for request in [
        Request::Overview,
        Request::Players,
        Request::Marks,
        Request::Layouts,
        Request::Saves,
        Request::EarlierSaves(key.clone()),
        Request::Games(to),
        Request::Wanted,
        Request::Offer(Item::Save(key.clone())),
        Request::Cover {
            game: game.clone(),
            size: CoverSize::Small,
        },
        Request::TakeGame(game.clone()),
        Request::KeepsGame(game.clone()),
        Request::RemoveGame(game),
    ] {
        assert_eq!(
            node.request(&to, request.clone()).await?,
            Answer::Refused,
            "{request:?}"
        );
    }
    let asked = Request::Ask {
        service: "echo".to_owned(),
        body: "hello".to_owned(),
    };
    assert_eq!(
        node.request(&to, asked).await?,
        Answer::Told("HELLO".to_owned())
    );

    // A console that joins later is told to it, and what it signs is taken by nobody.
    let new = Member::off("New", DeviceKind::Console)?;
    one.sign(&new.device())?;
    phone
        .wait_until("the new console", |store| {
            store.with_devices(|list| list.device(&new.id()).is_some())
        })
        .await?;
    // It is told no more when the whole list is given to it.
    let whole = one.store.with_devices(|list| list.statements());
    one.node()?
        .request(&phone.id(), Request::Devices(whole))
        .await?;
    assert!(
        phone
            .store
            .with_devices(|list| list.device(&tablet.id()).is_none())
    );
    // It leaves by itself.
    phone.remove(&phone.id())?;
    let id = phone.id();
    one.wait_offline(&id).await?;
    Ok(())
}

#[tokio::test]
async fn an_application_reads_the_books_of_a_service() -> TestResult {
    let content = bytes(21, 600_000);
    let mut attic = Member::off("Attic", DeviceKind::HomeService)?;
    attic.book = Some(OneBook::new(&content)?);
    attic.start().await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    introduce(&attic, &phone)?;
    connect(&mut phone, &mut attic).await?;
    let (node, to) = (phone.node()?, attic.id());
    let list = list_of(&content);
    let books = |known, from| Request::Books { known, from };
    let version = list.version;
    let told = Answer::Books(Some(list.clone()));
    assert_eq!(node.request(&to, books(None, 0)).await?, told);
    let same = BookList {
        series: Vec::new(),
        ..list
    };
    let answer = node.request(&to, books(Some(version), 0)).await?;
    assert_eq!(answer, Answer::Books(Some(same)));
    let answer = node.request(&to, Request::Book(version)).await?;
    assert_eq!(answer, Answer::Book(BookDetails::default()));
    let nothing = Digest::of(b"nothing");
    let answer = node.request(&to, Request::Book(nothing)).await?;
    assert_eq!(answer, Answer::Gone);

    for (offset, length) in [
        (0, u64::MAX),
        (0, 10),
        (599_990, 100),
        (700_000, 1),
        (u64::MAX, 1),
    ] {
        let part = BookPart {
            file: version,
            offset,
            length,
        };
        let (answer, mut coming) = node.read(&to, part).await?;
        let mut came = Vec::new();
        while let Some(bytes) = coming.next().await? {
            came.extend(bytes);
        }
        let start = usize::try_from(offset)?.min(content.len());
        let end = usize::try_from(length)?.saturating_add(start);
        let expected = &content[start..end.min(content.len())];
        assert_eq!(answer, Answer::Bytes(expected.len() as u64));
        assert!(came == expected, "from {offset}, {length} bytes");
    }
    let part = BookPart {
        file: nothing,
        offset: 0,
        length: 1,
    };
    let (answer, mut coming) = node.read(&to, part).await?;
    assert_eq!((answer, coming.next().await?), (Answer::Gone, None));
    assert!(matches!(
        node.request(&to, Request::BookPart(part)).await,
        Err(RequestError::NotAlone)
    ));

    let (answer, mut coming) = node.book_cover(&to, version).await?;
    let mut came = Vec::new();
    while let Some(bytes) = coming.next().await? {
        came.extend(bytes);
    }
    assert_eq!(answer, Answer::Bytes(content.len() as u64));
    assert!(came == content);
    let (answer, mut coming) = node.book_cover(&to, nothing).await?;
    assert_eq!((answer, coming.next().await?), (Answer::Gone, None));
    Ok(())
}

#[tokio::test]
async fn an_application_moves_the_place_of_its_reader() -> TestResult {
    let content = bytes(25, 100);
    let mut attic = Member::off("Attic", DeviceKind::HomeService)?;
    attic.book = Some(OneBook::new(&content)?);
    attic.start().await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    introduce(&attic, &phone)?;
    connect(&mut phone, &mut attic).await?;
    let (node, to) = (phone.node()?, attic.id());
    let page = |page| Place {
        part: page,
        share: 0,
        through: 500_000_000,
        is_finished: false,
    };
    let asked = PlaceMove {
        reader: READER,
        book: Digest::of(&content),
        from: None,
        to: Some(page(4)),
    };
    let answer = |is_done| {
        Answer::PlaceMoved(Moved {
            is_done,
            kept: Some(kept(page(4))),
        })
    };
    let moved = node.request(&to, Request::MovePlace(asked)).await?;
    assert_eq!(moved, answer(true));
    // It was not told of the fourth page before it moved.
    let late = PlaceMove {
        to: Some(page(2)),
        ..asked
    };
    let refused = node.request(&to, Request::MovePlace(late)).await?;
    assert_eq!(refused, answer(false));
    let answer = node.request(&to, Request::Places { known: None }).await?;
    let Answer::Places(list) = answer else {
        return Err(format!("{answer:?}").into());
    };
    assert_eq!(list.places[0].kept, kept(page(4)));

    let too_far = Place {
        share: 1_000_000_001,
        ..page(0)
    };
    for (refused, why) in [
        (
            PlaceMove {
                to: Some(too_far),
                ..asked
            },
            Answer::Refused,
        ),
        (
            PlaceMove {
                reader: ChosenReader(2),
                ..asked
            },
            Answer::NoReader,
        ),
        (
            PlaceMove {
                book: Digest::of(b"nothing"),
                ..asked
            },
            Answer::Gone,
        ),
    ] {
        assert_eq!(node.request(&to, Request::MovePlace(refused)).await?, why);
    }
    Ok(())
}

#[tokio::test]
async fn a_book_that_changes_while_it_is_sent_is_not_given_whole() -> TestResult {
    let content = bytes(23, 16 * MIB);
    let book = OneBook::new(&content)?;
    let mut attic = Member::off("Attic", DeviceKind::HomeService)?;
    attic.book = Some(book.clone());
    attic.start().await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    introduce(&attic, &phone)?;
    connect(&mut phone, &mut attic).await?;
    let part = BookPart {
        file: Digest::of(&content),
        offset: 0,
        length: u64::MAX,
    };
    // More than the connection holds is still to be read when the file changes.
    let (_, mut coming) = phone.node()?.read(&attic.id(), part).await?;
    assert!(coming.next().await?.is_some());
    book.file.as_file().write_all_at(&bytes(24, 100), 0)?;
    let ended = loop {
        match coming.next().await {
            Ok(Some(_)) => {}
            ended => break ended,
        }
    };
    assert!(matches!(ended, Err(RequestError::Lost)), "{ended:?}");
    Ok(())
}

#[tokio::test]
async fn a_service_tells_an_application_of_no_other_device() -> TestResult {
    let mut attic = Member::new("Attic", DeviceKind::HomeService).await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    let console = Member::off("Console", DeviceKind::Console)?;
    attic.sign(&console.device())?;
    introduce(&attic, &phone)?;
    connect(&mut phone, &mut attic).await?;
    let asked = Request::Devices(Statements::default());
    let answer = phone.node()?.request(&attic.id(), asked).await?;
    assert_eq!(answer, Answer::Devices(Statements::default()));
    Ok(())
}

#[tokio::test]
async fn a_device_without_books_and_one_without_the_right_are_told_apart() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    introduce(&one, &phone)?;
    connect(&mut phone, &mut one).await?;
    let asked = Request::Books {
        known: None,
        from: 0,
    };
    let answer = phone.node()?.request(&one.id(), asked.clone()).await?;
    assert_eq!(answer, Answer::Unsupported);

    let mut attic = Member::off("Attic", DeviceKind::HomeService)?;
    attic.book = Some(OneBook::new(&bytes(22, 10))?);
    attic.start().await?;
    let mut friend = Member::console("Friend").await?;
    attic.node()?.set_friends(vec![friend.as_friend(&[])]);
    friend.node()?.set_friends(vec![attic.as_friend(&[])]);
    connect(&mut friend, &mut attic).await?;
    let answer = friend.node()?.request(&attic.id(), asked).await?;
    assert_eq!(answer, Answer::Refused);
    Ok(())
}

#[tokio::test]
async fn an_application_takes_no_device_out_of_its_home() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut phone = Member::new("Phone", DeviceKind::Application).await?;
    introduce(&one, &phone)?;
    connect(&mut phone, &mut one).await?;
    phone.remove(&one.id())?;
    let is_left = one.wait_for("the end of the connection", |event| match event {
        Event::RemovedFromHome { .. } => Some(false),
        Event::Offline { .. } => Some(true),
        _ => None,
    });
    assert!(is_left.await?, "the word of an application counts");
    Ok(())
}

#[tokio::test]
async fn a_friend_gets_the_game_that_was_sent_to_it_alone() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut friend = Member::console("Friend").await?;
    one.node()?.set_friends(vec![friend.as_friend(&[])]);
    friend.node()?.set_friends(vec![one.as_friend(&[])]);
    let offered = one
        .store
        .install("Offered", &[("rom", bytes(17, 100_000))])?;
    let other = one.store.install("Other", &[("rom", bytes(18, 1000))])?;
    let save = one
        .store
        .play(player(), game("A"), &[("a", bytes(19, 10))])?;
    connect(&mut one, &mut friend).await?;

    let (node, to) = (friend.node()?, one.id());
    for request in [
        Request::Devices(bathynomos_peer::Statements::default()),
        Request::Overview,
        Request::Saves,
        Request::Offer(Item::Save(save)),
        Request::Offer(Item::Game(offered.clone())),
        Request::KeepsGame(offered.clone()),
        Request::RemoveGame(offered.clone()),
    ] {
        assert_eq!(
            node.request(&to, request.clone()).await?,
            Answer::Refused,
            "{request:?}"
        );
    }
    let games = [offered.clone()];
    one.node()?.set_friends(vec![friend.as_friend(&games)]);
    let sent = one
        .node()?
        .request(&friend.id(), Request::TakeGame(offered.clone()))
        .await?;
    assert_eq!(sent, Answer::Yes);
    assert_eq!(
        wait_transfer(&mut friend, &offered, is_over).await?,
        TransferState::Done
    );
    assert_eq!(
        friend.store.called()[0],
        Called::Taken(one.id(), offered.clone())
    );
    let node = friend.node()?;
    let answer = node.request(&to, Request::Offer(Item::Game(other))).await?;
    assert_eq!(answer, Answer::Refused);
    assert_eq!(friend.store.learnt() + one.store.learnt(), 0);
    // No longer a friend.
    one.node()?.set_friends(Vec::new());
    let id = one.id();
    friend.wait_offline(&id).await?;
    Ok(())
}

#[tokio::test]
async fn a_device_with_an_old_disk_hears_of_its_last_list_of_games() -> TestResult {
    let (mut one, mut other) = two_connected().await?;
    let id = other.id();
    other.store.install("First", &[("a.gba", bytes(1, 10))])?;
    let old = other.store.games(&id)?.ok_or("no list")?;
    other.store.install("Second", &[("b.gba", bytes(2, 10))])?;
    let revision = other.store.overview()?.games.get(&id).copied();
    other.node()?.changed();
    let has_the_last = move |store: &MemoryStore| {
        store
            .overview()
            .is_ok_and(|overview| overview.games.get(&id).copied() == revision)
    };
    one.wait_until("the list", has_the_last).await?;
    other.stop().await;
    one.wait_offline(&id).await?;

    other.store.learn_games(&id, old)?;
    assert!(!has_the_last(&other.store));
    other.start().await?;
    connect(&mut one, &mut other).await?;
    other.wait_until("its own list", has_the_last).await?;
    assert!(has_the_last(&one.store));
    Ok(())
}

#[tokio::test]
async fn a_cover_comes_with_the_list_of_games() -> TestResult {
    let (one, mut other) = two_connected().await?;
    let key = one.store.install("Game", &[("rom", bytes(20, 10))])?;
    one.node()?.changed();
    other
        .wait_for("the games", |event| {
            (event == Event::Learnt(Part::Games)).then_some(())
        })
        .await?;
    let small = other.store.cover(&key, CoverSize::Small)?;
    assert_eq!(small.as_deref(), Some(&b"Game"[..]));
    let full = Request::Cover {
        game: key,
        size: CoverSize::Full,
    };
    assert_eq!(
        other.node()?.request(&one.id(), full).await?,
        Answer::Bytes(4)
    );
    Ok(())
}

#[tokio::test]
async fn what_the_players_share_reaches_every_console() -> TestResult {
    let (one, mut other) = two_connected().await?;
    let mut third = Member::console("Third").await?;
    introduce(&other, &third)?;
    connect(&mut third, &mut other).await?;
    let id = player();
    one.store.set_players(vec![Player {
        ids: [id].into(),
        look: Shared {
            value: PlayerLook {
                name: Some("Ada".to_owned()),
                number: None,
                avatar: "fox".to_owned(),
            },
            revision: Revision::from_all([])?,
        },
    }]);
    let wanted = GameKey {
        game: game("A"),
        version: Digest::of(b"A"),
    };
    let by = one.id();
    one.node()?.changed();
    for member in [&mut other, &mut third] {
        member
            .wait_until("the player", |store| {
                let players = store.players();
                players.is_ok_and(|all| all.iter().any(|it| it.ids.contains(&id)))
            })
            .await?;
    }
    // A request is told by who asks alone, as is its end.
    for games in [vec![wanted], Vec::new()] {
        one.store.set_wanted(games.clone());
        one.node()?.changed();
        other
            .wait_until("the request", |store| store.wanted_by(&by) == games)
            .await?;
    }
    assert!(third.store.wanted_by(&by).is_empty());
    Ok(())
}

#[tokio::test]
async fn a_request_that_changes_while_it_is_read_and_changes_back_is_learnt() -> TestResult {
    let (one, mut other) = two_connected().await?;
    let by = one.id();
    let request = |name: &str| {
        vec![GameKey {
            game: game(name),
            version: Digest::of(name.as_bytes()),
        }]
    };
    one.store.set_wanted(request("before"));
    one.node()?.changed();
    other
        .wait_until("an earlier request", |store| {
            store.wanted_by(&by) == request("before")
        })
        .await?;
    one.store.set_wanted(request("A"));
    one.store.set_wanted_while_read(request("B"));
    one.node()?.changed();
    other
        .wait_until("the request", |store| store.wanted_by(&by) == request("B"))
        .await?;
    one.store.set_wanted(request("A"));
    one.node()?.changed();
    other
        .wait_until("the first request", |store| {
            store.wanted_by(&by) == request("A")
        })
        .await
}

#[tokio::test]
async fn a_game_removed_from_the_home_service_leaves_its_list() -> TestResult {
    let mut one = Member::console("One").await?;
    let mut service = Member::new("Service", DeviceKind::HomeService).await?;
    introduce(&one, &service)?;
    let key = service.store.install("Game", &[("rom", bytes(16, 100))])?;
    connect(&mut one, &mut service).await?;
    let id = service.id();
    let lists = |store: &MemoryStore, count: usize| {
        let list = store.games(&id).ok().flatten();
        list.and_then(|list| GameList::said_by(&id, &list))
            .is_some_and(|list| list.games.len() == count)
    };
    one.wait_until("the game", |store| lists(store, 1)).await?;
    let removed = one.node()?.request(&id, Request::RemoveGame(key)).await?;
    assert_eq!(removed, Answer::Yes);
    one.wait_until("the shorter list", |store| lists(store, 0))
        .await
}

#[tokio::test]
async fn two_consoles_that_call_each_other_at_once_keep_one_connection() -> TestResult {
    for _ in 0..5 {
        let mut one = Member::console("One").await?;
        let mut other = Member::console("Other").await?;
        introduce(&one, &other)?;
        one.node()?.pair_at(other.address());
        other.node()?.pair_at(one.address());
        let (one_id, other_id) = (one.id(), other.id());
        one.wait_online(&other_id).await?;
        other.wait_online(&one_id).await?;
        let key = one
            .store
            .play(player(), game("A"), &[("a", bytes(21, 10))])?;
        one.node()?.changed();
        other
            .wait_for("the save, with no end before it", |event| match event {
                Event::Learnt(Part::Saves) => Some(true),
                Event::Offline { .. } | Event::Online { .. } => Some(false),
                _ => None,
            })
            .await?
            .then_some(())
            .ok_or("the connection was lost")?;
        assert!(other.store.has_save(&key));
    }
    Ok(())
}
