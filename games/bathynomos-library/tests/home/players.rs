//! Profiles that are one player, favourites, play times and layouts.

use std::fs;
use std::time::Duration;

use bathynomos_library::{PlayerAnswer, PlayerQuestion, ProfileAnswer, ProfileName};
use bathynomos_peer::Store as _;
use rusqlite::Connection;
use serde_json::json;

use crate::console::{Console, TestResult, assert_settled, exchange, home, paired};

fn name_of(console: &Console) -> TestResult<ProfileName> {
    let profiles = console.library.profiles()?;
    let profile = profiles.into_iter().find(|one| one.id == console.player);
    Ok(profile.ok_or("no profile")?.name)
}

fn theme_of(console: &Console) -> TestResult<String> {
    let profiles = console.library.profiles()?;
    let profile = profiles.into_iter().find(|one| one.id == console.player);
    Ok(profile.ok_or("no profile")?.theme)
}

#[test]
fn nothing_is_told_of_a_profile_before_the_player_has_said_who_it_is() -> TestResult {
    let (salon, bedroom) = paired()?;
    let game = salon.import_gba(1)?;
    salon.play(&game, b"one")?;
    salon.library.set_favourite(&salon.player, &game, true)?;
    let questions = salon.library.player_questions()?;
    assert_eq!(
        questions,
        [PlayerQuestion::Profile {
            profile: salon.player,
            same_as: None
        }]
    );
    let nothing = |salon: &Console| -> TestResult<bool> {
        let store = &salon.store;
        Ok(store.players()?.is_empty() && store.saves()?.is_empty() && store.marks()?.is_empty())
    };
    assert!(nothing(&salon)?);
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::KeepHere)?;
    assert!(salon.library.player_questions()?.is_empty());
    assert!(nothing(&salon)?);
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::Add)?;
    assert!(!nothing(&salon)?);
    bedroom.learn_from(&salon)?;
    // The save of a player whom this console does not know yet is not taken.
    assert_eq!(bedroom.library.carried_size()?, 0);
    let questions = bedroom.library.player_questions()?;
    assert!(
        matches!(&questions[..], [PlayerQuestion::Profile { .. }, PlayerQuestion::Player(player)]
            if player.id == salon.player),
        "{questions:?}"
    );
    Ok(())
}

#[test]
fn a_player_can_be_added_or_said_not_to_be_here_and_is_asked_about_once() -> TestResult {
    let (salon, bedroom) = paired()?;
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::Add)?;
    bedroom
        .library
        .answer_for_profile(&bedroom.player, ProfileAnswer::Add)?;
    exchange(&salon, &bedroom)?;
    let answer = PlayerAnswer::NotHere;
    assert_eq!(
        salon.library.answer_for_player(&bedroom.player, answer)?,
        None
    );
    let added = bedroom
        .library
        .answer_for_player(&salon.player, PlayerAnswer::Add)?;
    assert!(added.is_some());
    exchange(&salon, &bedroom)?;
    for console in [&salon, &bedroom] {
        assert!(console.library.player_questions()?.is_empty());
        assert_eq!(console.store.players()?.len(), 2);
    }
    assert_eq!(bedroom.library.profiles()?.len(), 2);
    assert_eq!(salon.library.profiles()?.len(), 1);
    Ok(())
}

#[test]
fn a_new_name_follows_the_player() -> TestResult {
    let (salon, bedroom) = home()?;
    salon.library.rename_profile(&salon.player, "Ada")?;
    exchange(&salon, &bedroom)?;
    assert_eq!(name_of(&bedroom)?, ProfileName::Chosen("Ada".to_owned()));
    bedroom.library.rename_profile(&bedroom.player, "Grace")?;
    exchange(&salon, &bedroom)?;
    assert_eq!(name_of(&salon)?, ProfileName::Chosen("Grace".to_owned()));
    // Both at once: any of them, the same on both.
    salon.library.rename_profile(&salon.player, "One")?;
    bedroom.library.rename_profile(&bedroom.player, "Two")?;
    exchange(&salon, &bedroom)?;
    assert_eq!(name_of(&salon)?, name_of(&bedroom)?);
    assert_settled(&salon, &bedroom)
}

#[test]
fn a_theme_follows_the_player_and_a_player_without_one_takes_it() -> TestResult {
    let (salon, bedroom) = paired()?;
    salon.library.rename_profile(&salon.player, "Ada")?;
    assert!(bedroom.library.set_theme(&bedroom.player, "light")?);
    salon
        .library
        .answer_for_profile(&salon.player, ProfileAnswer::Add)?;
    bedroom.learn_from(&salon)?;
    bedroom
        .library
        .answer_for_profile(&bedroom.player, ProfileAnswer::SameAs(salon.player))?;
    exchange(&salon, &bedroom)?;
    for console in [&salon, &bedroom] {
        assert_eq!(name_of(console)?, ProfileName::Chosen("Ada".to_owned()));
        assert_eq!(theme_of(console)?, "light");
    }
    // One that only a newer version has.
    assert!(salon.library.set_theme(&salon.player, "aurora")?);
    exchange(&salon, &bedroom)?;
    assert_eq!(theme_of(&bedroom)?, "aurora");
    assert_settled(&salon, &bedroom)
}

#[test]
fn a_profile_that_is_separated_is_known_to_nobody_and_keeps_its_saves() -> TestResult {
    let (salon, mut bedroom) = home()?;
    let game = salon.import_gba(1)?;
    bedroom.import_gba(1)?;
    salon.play(&game, b"one")?;
    exchange(&salon, &bedroom)?;
    bedroom.play(&game, b"two")?;
    let old = bedroom.player;
    assert!(bedroom.library.set_theme(&old, "light")?);
    let new = bedroom
        .library
        .separate_profile(&old)?
        .ok_or("no such profile")?;
    assert_ne!(new, old);
    bedroom.player = new;
    assert_eq!(bedroom.library.profiles()?[0].theme, "light");
    assert_eq!(bedroom.progress(&game)?.as_deref(), Some(&b"two"[..]));
    assert_eq!(bedroom.library.is_shared_profile(&new)?, Some(false));
    exchange(&salon, &bedroom)?;
    assert_eq!(salon.progress(&game)?.as_deref(), Some(&b"one"[..]));
    assert!(bedroom.store.saves()?.is_empty());
    assert!(bedroom.library.player_questions()?.is_empty());
    Ok(())
}

#[test]
fn a_power_cut_while_a_profile_is_separated_is_completed() -> TestResult {
    let (salon, bedroom) = home()?;
    let game = bedroom.import_gba(1)?;
    bedroom.play(&game, b"two")?;
    let (old, new) = (bedroom.player, bathynomos_games::ProfileId::generate());
    // Cut after the saves moved, and before the database was changed.
    let mut bedroom = bedroom.restarted(|data| {
        let db = Connection::open(data.join("library/library.sqlite"))?;
        db.execute(
            "INSERT INTO profile_moves (profile, new) VALUES (?1, ?2)",
            [old.to_string(), new.to_string()],
        )?;
        let saves = data.join("saves");
        Ok(fs::rename(
            saves.join(old.to_string()),
            saves.join(new.to_string()),
        )?)
    })?;
    let profiles = bedroom.library.profiles()?;
    assert_eq!(profiles.iter().map(|one| one.id).collect::<Vec<_>>(), [new]);
    bedroom.player = new;
    assert_eq!(bedroom.progress(&game)?.as_deref(), Some(&b"two"[..]));
    assert_eq!(bedroom.library.earlier_saves(&new, &game)?.len(), 0);
    let play = bedroom.library.history(&new)?;
    assert_eq!(play[&game].play_time, Duration::from_secs(3600));
    salon.learn_from(&bedroom)?;
    assert!(salon.store.saves()?.is_empty());
    Ok(())
}

#[test]
fn a_profile_that_is_removed_here_stays_elsewhere() -> TestResult {
    let (salon, bedroom) = home()?;
    let game = salon.import_gba(1)?;
    salon.play(&game, b"one")?;
    exchange(&salon, &bedroom)?;
    bedroom.library.create_profile("fox")?;
    bedroom.library.remove_profile(&bedroom.player)?;
    exchange(&salon, &bedroom)?;
    assert_eq!(salon.progress(&game)?.as_deref(), Some(&b"one"[..]));
    assert_eq!(salon.store.players()?.len(), 1);
    assert_eq!(bedroom.library.carried_size()?, 0);
    assert!(
        !bedroom
            .library
            .player_questions()?
            .iter()
            .any(|question| matches!(question, PlayerQuestion::Player(_)))
    );
    Ok(())
}

#[test]
fn hours_add_up_and_none_counts_twice() -> TestResult {
    let (salon, bedroom) = home()?;
    let game = salon.import_gba(1)?;
    bedroom.import_gba(1)?;
    salon.play(&game, b"one")?;
    exchange(&salon, &bedroom)?;
    bedroom.play(&game, b"two")?;
    for _ in 0..3 {
        exchange(&salon, &bedroom)?;
    }
    for console in [&salon, &bedroom] {
        let play = console.library.history(&console.player)?[&game];
        assert_eq!(play.play_time, Duration::from_secs(7200));
        assert!(play.last_played.is_some());
    }
    assert_settled(&salon, &bedroom)
}

#[test]
fn a_favourite_follows_its_last_change_and_a_tie_keeps_it() -> TestResult {
    let (salon, bedroom) = home()?;
    let game = salon.import_gba(1)?;
    bedroom.import_gba(1)?;
    let is_favourite = |console: &Console| -> TestResult<bool> {
        let history = console.library.history(&console.player)?;
        Ok(history.get(&game).is_some_and(|play| play.favourite))
    };
    salon.library.set_favourite(&salon.player, &game, true)?;
    exchange(&salon, &bedroom)?;
    assert!(is_favourite(&bedroom)?);
    bedroom
        .library
        .set_favourite(&bedroom.player, &game, false)?;
    exchange(&salon, &bedroom)?;
    assert!(!is_favourite(&salon)?);
    // Both changed it since: one twice, back to what it was.
    salon.library.set_favourite(&salon.player, &game, true)?;
    salon.store.marks()?;
    salon.library.set_favourite(&salon.player, &game, false)?;
    salon.store.marks()?;
    bedroom
        .library
        .set_favourite(&bedroom.player, &game, true)?;
    exchange(&salon, &bedroom)?;
    assert!(is_favourite(&salon)? && is_favourite(&bedroom)?);
    Ok(())
}

#[test]
fn a_layout_is_shared_by_the_whole_home() -> TestResult {
    let (salon, bedroom) = home()?;
    let game = salon.import_gba(1)?;
    salon.library.set_layout(&game, Some(json!({"a": "b"})))?;
    exchange(&salon, &bedroom)?;
    assert_eq!(bedroom.library.layouts()?[&game], json!({"a": "b"}));
    bedroom.library.set_layout(&game, None)?;
    exchange(&salon, &bedroom)?;
    assert!(salon.library.layouts()?.is_empty());
    Ok(())
}
