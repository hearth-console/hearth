//! The achievements: the page of a profile, that of all the games, the list of one and the
//! notices.

use std::slice;

use bathynomos_achievements::talk::{Account, End};
use bathynomos_library::{Achievement, AchievementCount, AchievementState};

use super::*;
use crate::achievements::{
    Command, LATEST, NotSignedIn, Overview, Report, Shown, Signed, Situation,
};
use crate::profiles::{Report as ProfileReport, Request};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const COMMAND: fn(Command) -> Effect = Effect::Achievements;

fn achievement(id: u32, is_unlocked: bool) -> Achievement {
    Achievement {
        source: "retroachievements".into(),
        id: id.to_string(),
        position: id,
        title: format!("Achievement {id}"),
        description: String::new(),
        picture: None,
        state: if is_unlocked {
            AchievementState::Unlocked(Some(SystemTime::UNIX_EPOCH))
        } else {
            AchievementState::Locked(None)
        },
    }
}

/// Two of the three achievements of each of `games` are unlocked.
fn overview(games: &[GameId]) -> Overview {
    let count = AchievementCount {
        unlocked: 2,
        total: 3,
    };
    Overview {
        account: Some(Signed {
            name: "ada".into(),
            is_refused: false,
        }),
        all: count,
        games: games.iter().map(|&game| (game, count)).collect(),
        latest: (games.iter().enumerate())
            .flat_map(|(place, &game)| {
                let first = 10 * u32::try_from(place).unwrap_or_default();
                [first, first + 1].map(|id| (game, achievement(id, true)))
            })
            .collect(),
    }
}

impl Console {
    fn id(&self, game: usize) -> Result<GameId, &'static str> {
        Ok(self.shell.library().get(game).ok_or("no game")?.id)
    }

    fn learns(&mut self, report: Report) {
        self.input(Input::Achievements(report));
        // The focus may have moved, which keeps a press from what the player did not see.
        self.settle();
    }

    fn overview_is(&mut self, overview: Overview) {
        self.learns(Report::Overview(profile(0).id, Box::new(overview)));
    }

    fn turns_off(&mut self, player: usize) -> Vec<Effect> {
        let effects = self.input(Input::Profile(ProfileReport::AchievementsShown {
            profile: profile(player).id,
            shown: false,
        }));
        self.settle();
        effects
    }

    fn focus_row(&mut self, row: ProfileRow) {
        while self.shell.profile_row() != row {
            self.press(Action::Down);
            self.settle();
        }
    }

    /// Opens the page of the first profile from home.
    fn open_profile_page(&mut self) -> Vec<Effect> {
        self.open_profiles();
        self.press(Action::Action)
    }
}

/// At home, with `games` games and the achievements of the player on.
fn with_achievements(games: usize) -> Result<Console, Box<dyn std::error::Error>> {
    let mut console = Console::new(games)?;
    let player = profile(0).id;
    let shown = ProfileReport::AchievementsShown {
        profile: player,
        shown: true,
    };
    let followed = COMMAND(Command::Follow(Situation {
        player: Some(player),
        ..Situation::default()
    }));
    assert_eq!(
        console.input(Input::Profile(shown)),
        [followed, COMMAND(Command::Look)]
    );
    Ok(console)
}

/// On the page of all the games, opened from home.
fn on_all_achievements(games: usize) -> Result<Console, Box<dyn std::error::Error>> {
    let mut console = with_achievements(games)?;
    console.press(Action::Down);
    console.presses(Action::Right, 2);
    assert_eq!(
        console.shell.home().system_focus,
        Some(SystemButton::Achievements)
    );
    let shown = Shown::Overview(profile(0).id);
    assert_eq!(
        console.press(Action::Accept),
        [COMMAND(Command::Show(Some(shown)))]
    );
    assert_eq!(*console.screen(), Screen::Achievements);
    Ok(console)
}

#[test]
fn nothing_shows_until_a_profile_turns_achievements_on() -> TestResult {
    let mut console = Console::new(1)?;
    console.press(Action::Down);
    console.presses(Action::Right, 2);
    let focused = |console: &Console| console.shell.home().system_focus;
    assert_eq!(focused(&console), Some(SystemButton::Settings));
    assert_eq!(console.press(Action::Option), []);

    assert_eq!(console.open_profile_page(), []);
    let rows = [
        ProfileRow::Name,
        ProfileRow::Picture,
        ProfileRow::ShowAchievements,
        ProfileRow::RecordActivity,
        ProfileRow::EraseActivity,
    ];
    assert_eq!(console.shell.profile_rows(), rows);
    console.focus_row(ProfileRow::ShowAchievements);
    let player = profile(0).id;
    let switch = |shown| {
        [Effect::Profile(Request::ShowAchievements {
            profile: player,
            shown,
        })]
    };
    assert_eq!(console.press(Action::Accept), switch(true));
    let turned = |shown| {
        Input::Profile(ProfileReport::AchievementsShown {
            profile: player,
            shown,
        })
    };
    let effects = console.input(turned(true));
    assert!(effects.contains(&COMMAND(Command::Show(Some(Shown::Overview(player))))));
    console.overview_is(Overview::default());
    assert_eq!(
        console.shell.profile_rows()[3..],
        [
            ProfileRow::AllAchievements,
            ProfileRow::SignIn,
            ProfileRow::RecordActivity,
            ProfileRow::EraseActivity,
        ]
    );

    assert_eq!(console.press(Action::Accept), switch(false));
    let effects = console.input(turned(false));
    assert!(effects.contains(&COMMAND(Command::Show(None))));
    assert!(effects.contains(&COMMAND(Command::Follow(Situation::default()))));
    assert_eq!(console.shell.profile_rows(), rows);
    Ok(())
}

#[test]
fn the_button_of_home_goes_with_the_achievements() -> TestResult {
    let mut console = with_achievements(1)?;
    console.press(Action::Down);
    console.presses(Action::Right, 2);
    assert_eq!(
        console.shell.home().system_focus,
        Some(SystemButton::Achievements)
    );
    console.input(Input::Profile(ProfileReport::AchievementsShown {
        profile: profile(0).id,
        shown: false,
    }));
    assert_eq!(console.shell.home().system_focus, None);
    console.settle();
    console.press(Action::Down);
    assert_eq!(console.shell.home().system_focus, Some(SystemButton::Add));
    Ok(())
}

#[test]
fn a_profile_signs_in_and_out_on_its_page() -> TestResult {
    let mut console = with_achievements(1)?;
    console.open_profile_page();
    console.overview_is(Overview::default());
    console.focus_row(ProfileRow::SignIn);
    let player = profile(0).id;

    console.press(Action::Accept);
    console.type_text("ada");
    let subject = |console: &Console| console.shell.text_entry().map(|(subject, _)| subject);
    assert_eq!(subject(&console), Some(TextSubject::AccountPassword));
    let account = Account::Password {
        user: "ada".into(),
        password: "secret".into(),
    };
    let signs_in = COMMAND(Command::SignIn(player, account));
    assert_eq!(console.type_text("secret"), slice::from_ref(&signs_in));
    assert_eq!(console.shell.account_state(), Some(AccountState::SigningIn));
    console.settle();
    console.press(Action::Accept);
    assert_eq!(subject(&console), None);

    let refused = NotSignedIn::Service(End::Refused);
    console.learns(Report::SignedIn(player, Err(refused)));
    let notices = console.shell.notices();
    assert_eq!(
        notices.last().map(|it| &it.kind),
        Some(&NoticeKind::NotSignedIn(refused))
    );
    // The name is there again, not the password.
    console.press(Action::Accept);
    assert_eq!(subject(&console), Some(TextSubject::AccountName));
    assert_eq!(console.type_text(""), []);
    assert_eq!(subject(&console), Some(TextSubject::AccountPassword));
    assert_eq!(console.type_text("secret"), [signs_in]);

    console.learns(Report::SignedIn(player, Ok(())));
    console.overview_is(overview(&[]));
    assert_eq!(console.shell.account_state(), Some(AccountState::SignedIn));
    // The row that took the place of the other.
    assert_eq!(console.shell.profile_row(), ProfileRow::SignOut);
    assert_eq!(
        console.press(Action::Accept),
        [COMMAND(Command::SignOut(player))]
    );
    console.overview_is(Overview::default());
    assert_eq!(console.shell.profile_row(), ProfileRow::SignIn);
    Ok(())
}

#[test]
fn an_account_that_is_refused_can_sign_in_again_or_leave() -> TestResult {
    let mut console = with_achievements(1)?;
    console.open_profile_page();
    let mut told = overview(&[]);
    if let Some(account) = &mut told.account {
        account.is_refused = true;
    }
    console.overview_is(told);
    assert_eq!(console.shell.account_state(), Some(AccountState::Refused));
    assert_eq!(
        console.shell.profile_rows()[3..],
        [
            ProfileRow::AllAchievements,
            ProfileRow::SignIn,
            ProfileRow::SignOut,
            ProfileRow::RecordActivity,
            ProfileRow::EraseActivity
        ]
    );
    Ok(())
}

#[test]
fn the_page_of_all_the_games_lists_them_and_leads_to_each() -> TestResult {
    let mut console = on_all_achievements(3)?;
    assert_eq!(console.shell.has_achievements(), None);
    assert_eq!(console.press(Action::Accept), []);
    let (first, second) = (console.id(0)?, console.id(1)?);
    console.overview_is(overview(&[second, first]));
    let listed: Vec<_> = (console.shell.games_with_achievements().iter())
        .map(|(game, _)| *game)
        .collect();
    assert_eq!(listed, [1, 0]);
    assert_eq!(console.shell.achievements_row(), 0);
    assert_eq!(console.shell.latest_unlocks().len(), LATEST);
    assert_eq!(console.press(Action::Accept), []);
    assert_eq!(console.shell.achievement_list(), None);

    console.press(Action::Down);
    console.settle();
    assert_eq!(console.shell.achievements_row(), 1);
    let latest = console.shell.latest_unlocks();
    assert!(latest.len() == 2 && latest.iter().all(|(game, _)| *game == 1));

    let player = profile(0).id;
    let shown = Shown::Game(player, second);
    assert_eq!(
        console.press(Action::Accept),
        [COMMAND(Command::Show(Some(shown)))]
    );
    let list = vec![achievement(1, true), achievement(2, false)];
    console.milestones();
    for _ in ["opened", "told again"] {
        console.learns(Report::Game(player, second, list.clone()));
    }
    let shown = Milestone::AchievementsShown {
        unlocked: 1,
        total: 2,
    };
    assert_eq!(console.milestones(), [shown]);
    console.press(Action::Down);
    console.press(Action::Down);
    assert_eq!(console.shell.achievement_list(), Some((1, &list[..], 1)));

    console.press(Action::Back);
    assert_eq!(console.shell.achievement_list(), None);
    assert_eq!(console.shell.achievements_row(), 1);
    // The order changes under the focused game, which keeps the focus.
    console.overview_is(overview(&[first, second]));
    assert_eq!(console.shell.achievements_row(), 2);
    assert_eq!(console.press(Action::Back), [COMMAND(Command::Show(None))]);
    assert_eq!(*console.screen(), Screen::HOME);
    assert_eq!(
        console.shell.home().system_focus,
        Some(SystemButton::Achievements)
    );
    Ok(())
}

#[test]
fn an_achievement_that_two_games_share_is_the_latest_once() -> TestResult {
    let mut console = on_all_achievements(2)?;
    let mut told = overview(&[console.id(0)?, console.id(1)?]);
    for (_, achievement) in &mut told.latest {
        achievement.id = "1".into();
    }
    console.overview_is(told);
    assert_eq!(console.shell.latest_unlocks().len(), 1);
    Ok(())
}

#[test]
fn without_an_account_the_page_leads_to_the_row_that_signs_in() -> TestResult {
    let mut console = on_all_achievements(1)?;
    console.overview_is(Overview::default());
    assert_eq!(console.shell.has_achievements(), Some(false));
    console.press(Action::Accept);
    assert_eq!(*console.screen(), profiles());
    assert_eq!(console.shell.profile_row(), ProfileRow::SignIn);
    console.settle();
    console.press(Action::Back);
    console.press(Action::Back);
    assert_eq!(*console.screen(), Screen::HOME);

    // With an account there is nothing to choose.
    let mut console = on_all_achievements(1)?;
    console.overview_is(overview(&[]));
    assert_eq!(console.press(Action::Accept), []);
    assert_eq!(*console.screen(), Screen::Achievements);
    Ok(())
}

#[test]
fn the_page_goes_back_to_the_profile_that_opened_it() -> TestResult {
    let mut console = with_achievements(1)?;
    console.open_profile_page();
    let game = console.id(0)?;
    console.overview_is(overview(&[game]));
    console.focus_row(ProfileRow::AllAchievements);
    assert_eq!(console.press(Action::Accept), []);
    assert_eq!(*console.screen(), Screen::Achievements);
    assert_eq!(console.shell.has_achievements(), Some(true));
    console.press(Action::Back);
    assert_eq!(*console.screen(), profiles());
    assert_eq!(console.shell.profile_row(), ProfileRow::AllAchievements);
    Ok(())
}

#[test]
fn quick_access_opens_over_the_page_and_goes_back_to_it() -> TestResult {
    let mut console = on_all_achievements(2)?;
    let game = console.id(1)?;
    console.overview_is(overview(&[game]));
    console.press(Action::Down);
    console.press(Action::Quick);
    assert!(console.shell.achievements_open());
    console.settle();
    console.press(Action::Back);
    assert_eq!(*console.screen(), Screen::Achievements);
    assert_eq!(console.shell.achievements_row(), 1);
    // The game leaves the console.
    console.overview_is(overview(&[]));
    assert_eq!(console.shell.achievements_row(), 0);
    assert_eq!(console.press(Action::Accept), []);
    assert_eq!(console.shell.achievement_list(), None);
    Ok(())
}

#[test]
fn a_game_that_loses_its_achievements_gives_the_focus_back() -> TestResult {
    let mut console = on_all_achievements(2)?;
    let (first, second) = (console.id(0)?, console.id(1)?);
    let player = profile(0).id;
    console.overview_is(overview(&[first, second]));
    console.press(Action::Down);
    console.overview_is(overview(&[second]));
    assert_eq!(console.shell.achievements_row(), 0);
    console.press(Action::Down);
    assert_eq!(console.shell.achievements_row(), 1);

    console.press(Action::Accept);
    console.learns(Report::Game(player, second, vec![achievement(1, true)]));
    assert!(console.shell.achievement_list().is_some());
    console.learns(Report::Game(player, second, vec![]));
    assert_eq!(console.shell.achievement_list(), None);
    assert_eq!(console.shell.achievements_row(), 0);
    Ok(())
}

#[test]
fn the_page_closes_when_its_profile_turns_achievements_off() -> TestResult {
    let mut console = on_all_achievements(1)?;
    console.overview_is(overview(&[console.id(0)?]));
    let effects = console.turns_off(0);
    assert!(effects.contains(&COMMAND(Command::Show(None))));
    assert_eq!(*console.screen(), Screen::HOME);
    Ok(())
}

#[test]
fn turning_achievements_off_calls_off_a_sign_in() -> TestResult {
    let mut console = with_achievements(1)?;
    console.open_profile_page();
    console.overview_is(Overview::default());
    console.focus_row(ProfileRow::SignIn);
    console.press(Action::Accept);
    console.type_text("ada");
    console.type_text("secret");
    let player = profile(0).id;
    let effects = console.turns_off(0);
    assert!(effects.contains(&COMMAND(Command::StopSigningIn(player))));
    let refused = NotSignedIn::Service(End::Refused);
    console.learns(Report::SignedIn(player, Err(refused)));
    assert!(console.shell.notices().is_empty());

    // Nothing that was typed is there for the next one.
    console.input(Input::Profile(ProfileReport::AchievementsShown {
        profile: player,
        shown: true,
    }));
    console.overview_is(Overview::default());
    console.focus_row(ProfileRow::SignIn);
    console.press(Action::Accept);
    let typed = console.shell.text_entry();
    assert_eq!(
        typed.map(|(_, entry)| entry.text().to_owned()),
        Some(String::new())
    );
    Ok(())
}

#[test]
fn a_sign_in_that_ends_leaves_what_another_profile_types() -> TestResult {
    let mut console = Console::with_profiles(1, 2)?;
    let (first, second) = (profile(0).id, profile(1).id);
    for profile in [first, second] {
        let shown = true;
        let turned_on = ProfileReport::AchievementsShown { profile, shown };
        console.input(Input::Profile(turned_on));
    }
    console.open_profile_page();
    console.overview_is(Overview::default());
    console.focus_row(ProfileRow::SignIn);
    console.press(Action::Accept);
    console.type_text("ada");
    console.type_text("secret");

    console.press(Action::Back);
    console.press(Action::Right);
    console.press(Action::Action);
    console.learns(Report::Overview(second, Box::default()));
    console.focus_row(ProfileRow::SignIn);
    console.press(Action::Accept);
    console.type_text("bo");
    console.learns(Report::SignedIn(first, Ok(())));
    let account = Account::Password {
        user: "bo".into(),
        password: "other".into(),
    };
    assert_eq!(
        console.type_text("other"),
        [COMMAND(Command::SignIn(second, account))]
    );
    Ok(())
}

#[test]
fn the_page_of_a_game_has_its_achievements_under_its_line() -> TestResult {
    let mut console = with_achievements(2)?;
    let (player, game) = (profile(0).id, console.id(0)?);
    let shown = Shown::Game(player, game);
    assert!(
        console
            .press(Action::Option)
            .contains(&COMMAND(Command::Show(Some(shown))))
    );
    let shows = |console: &Console| {
        let entries = console.shell.option_entries();
        entries.contains(&GameOption::Achievements)
    };
    assert!(!shows(&console));
    let first = console.focused_option();
    let list = vec![achievement(1, true), achievement(2, false)];
    console.learns(Report::Game(player, game, list.clone()));
    assert!(shows(&console));

    // Along the line, nothing leads to them.
    for _ in console.shell.option_entries() {
        console.press(Action::Right);
    }
    let left = console.focused_option();
    assert!(left != first && left != Some(GameOption::Achievements));
    console.press(Action::Down);
    assert_eq!(console.focused_option(), Some(GameOption::Achievements));
    console.press(Action::Left);
    assert_eq!(console.focused_option(), Some(GameOption::Achievements));
    console.press(Action::Accept);
    console.press(Action::Down);
    assert_eq!(console.shell.achievement_list(), Some((0, &list[..], 1)));
    console.press(Action::Back);
    assert_eq!(console.shell.achievement_list(), None);
    assert_eq!(console.focused_option(), Some(GameOption::Achievements));
    console.press(Action::Up);
    assert_eq!(console.focused_option(), left);

    // Another profile's switch changes nothing here; this one's closes the list.
    console.press(Action::Down);
    console.press(Action::Accept);
    console.input(Input::Profile(ProfileReport::AchievementsShown {
        profile: player,
        shown: false,
    }));
    assert!(!shows(&console));
    assert_eq!(console.shell.achievement_list(), None);
    assert_eq!(console.focused_option(), Some(GameOption::Play));
    Ok(())
}

#[test]
fn each_unlock_has_its_notice() -> TestResult {
    let mut console = with_achievements(1)?;
    let titles = |console: &Console| {
        (console.shell.notices().iter())
            .filter_map(|notice| match &notice.kind {
                NoticeKind::AchievementUnlocked(unlock) => Some(unlock.title.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let unlocked = vec![achievement(1, true), achievement(2, true)];
    console.milestones();
    let effects = console.input(Input::AchievementsUnlocked(unlocked.clone()));
    assert!(effects.contains(&COMMAND(Command::Look)), "they are sent");
    assert_eq!(titles(&console).len(), 2);
    assert_eq!(console.milestones(), [Milestone::AchievementTold; 2]);

    let mut console = Console::new(1)?;
    console.milestones();
    assert_eq!(console.input(Input::AchievementsUnlocked(unlocked)), []);
    assert!(titles(&console).is_empty());
    assert_eq!(console.milestones(), []);
    Ok(())
}
