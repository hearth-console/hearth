//! The page of a game, and those it opens (`docs/design/content.md`, "Game page",
//! "Buttons of a game" and "Earlier saves").

use bathynomos_games::{ButtonMarks, GameButton, PadButton};
use bathynomos_library::Place;

use super::{Direction, step_in};
use crate::callouts::{Callouts, Side};

/// What can be done with a game, on the line of its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GameOption {
    /// Resumes the game when it is the suspended one. Shows for a game that the console runs.
    Play,
    /// Opens Import, in place of Play. Shows for a game that lacks the system software of its
    /// console.
    ImportSystemSoftware,
    /// Shows while the game is the suspended one.
    Close,
    /// Shows for a game while the library shows.
    Favourite,
    /// Shows for a game whose engine places the buttons of its console.
    Buttons,
    /// Shows while the current player has some of the game.
    EarlierSaves,
    /// Shows for a game that something was added to.
    Additions,
    /// Shows for a game that another console can have, while there is one.
    Send,
    /// Copies the game to this place, then takes it away from its own. Shows for each other
    /// place that is connected, while the game has no unit.
    Move(Place),
    /// Shows while the game has no unit.
    Remove,
    /// Under the line. Shows while the game has achievements for the current player.
    Achievements,
}

/// What the entries that do not always show depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GameConditions {
    pub(super) suspended: bool,
    /// The machine runs its system.
    pub(super) runs: bool,
    pub(super) lacks_system_software: bool,
    pub(super) removable: bool,
    pub(super) markable: bool,
    pub(super) has_buttons: bool,
    pub(super) has_earlier_saves: bool,
    pub(super) has_achievements: bool,
    pub(super) sendable: bool,
    pub(super) moves_to: Vec<Place>,
    pub(super) has_additions: bool,
}

/// A page over that of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GamePage {
    /// What was added to the game.
    Additions(AdditionsPage),
    Buttons(ButtonsPage),
    /// The earlier saves of the game, with the focus on that of this number.
    EarlierSaves(u64),
    /// The achievements of the game, with the focus on the one at this place.
    Achievements(usize),
}

/// The page of what was added to a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AdditionsPage {
    /// Has the focus while there is a previous version.
    pub focus: PreviousRow,
    /// The first line that shows of the list of what was added.
    pub first_line: usize,
}

impl AdditionsPage {
    pub(super) const OPENED: Self = Self {
        focus: PreviousRow::GoBack,
        first_line: 0,
    };
}

/// What can be done with the previous version of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviousRow {
    GoBack,
    Delete,
}

/// The page of the buttons of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ButtonsPage {
    pub focus: ButtonsFocus,
    /// The list over the page, while the player chooses what the focused
    /// button does.
    pub choice: Option<ButtonChoice>,
}

/// The buttons of the game's console, to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ButtonChoice {
    /// None for nothing, which a button on the back can do.
    pub focus: Option<GameButton>,
    /// The marks of the controller that opened the list, which the places on
    /// screen are for: the choice may come from another one.
    pub marks: ButtonMarks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonsFocus {
    /// Left and right change it.
    Layout,
    /// A button of the player's controller: A lists what it can do.
    Button(PadButton),
}

impl ButtonsFocus {
    /// The next one in `direction` among `callouts`; none at an edge. The
    /// layout is above both sides, and leads to the left one if it has buttons.
    pub(super) fn step(self, direction: Direction, callouts: &Callouts) -> Option<Self> {
        let (left, right) = (callouts.side(Side::Left), callouts.side(Side::Right));
        let Self::Button(button) = self else {
            let first = left.first().or(right.first());
            let first = first.filter(|_| direction == Direction::Down);
            return first.copied().map(Self::Button);
        };
        let row = |side: &[PadButton]| side.iter().position(|&it| it == button);
        let (side, other, across, row) = match row(&left) {
            Some(row) => (&left, &right, Direction::Right, row),
            None => (&right, &left, Direction::Left, row(&right)?),
        };
        match direction {
            Direction::Up if row == 0 => Some(Self::Layout),
            Direction::Up | Direction::Down => {
                step_in(side, Some(button), direction).map(Self::Button)
            }
            _ if direction == across => other.get(row).or(other.last()).copied().map(Self::Button),
            _ => None,
        }
    }
}

impl ButtonsPage {
    pub(super) const OPENED: Self = Self {
        focus: ButtonsFocus::Layout,
        choice: None,
    };
}

/// The page of `game`, from its opening until it closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Options {
    pub game: usize,
    pub focus: GameOption,
    /// The entry of the line that the focus left for the achievements under it.
    pub(super) left: Option<GameOption>,
    pub page: Option<GamePage>,
}

impl Options {
    pub(super) fn new(game: usize, conditions: &GameConditions) -> Self {
        Self {
            game,
            focus: Self::entries(conditions)
                .first()
                .copied()
                .unwrap_or(GameOption::Play),
            left: None,
            page: None,
        }
    }

    pub(super) fn entries(conditions: &GameConditions) -> Vec<GameOption> {
        let moves = conditions
            .moves_to
            .iter()
            .map(|&place| (GameOption::Move(place), true));
        let (runs, lacks) = (conditions.runs, conditions.lacks_system_software);
        let first = [
            (GameOption::Play, conditions.suspended || runs && !lacks),
            (
                GameOption::ImportSystemSoftware,
                !conditions.suspended && runs && lacks,
            ),
            (GameOption::Close, conditions.suspended),
            (GameOption::Favourite, conditions.markable),
            (GameOption::Buttons, conditions.has_buttons),
            (GameOption::EarlierSaves, conditions.has_earlier_saves),
            (GameOption::Additions, conditions.has_additions),
            (GameOption::Send, conditions.sendable),
        ];
        let last = [
            (GameOption::Remove, conditions.removable),
            (GameOption::Achievements, conditions.has_achievements),
        ];
        (first.into_iter().chain(moves).chain(last))
            .filter_map(|(entry, shows)| shows.then_some(entry))
            .collect()
    }

    /// Moves along the line, to the entry before or after; false at an end.
    pub(super) fn move_focus(&mut self, direction: Direction, conditions: &GameConditions) -> bool {
        if self.focus == GameOption::Achievements {
            return false;
        }
        let mut line = Self::entries(conditions);
        line.retain(|&entry| entry != GameOption::Achievements);
        step_in(&line, Some(self.focus), direction)
            .inspect(|&entry| self.focus = entry)
            .is_some()
    }

    /// Moves down from the line to the achievements, or back up to the entry left; false where
    /// there is nothing.
    pub(super) fn leave_line(&mut self, direction: Direction, conditions: &GameConditions) -> bool {
        let entries = Self::entries(conditions);
        let is_under = self.focus == GameOption::Achievements;
        let next = match direction {
            Direction::Down if !is_under && entries.contains(&GameOption::Achievements) => {
                self.left = Some(self.focus);
                Some(GameOption::Achievements)
            }
            Direction::Up if is_under => (self.left.filter(|left| entries.contains(left)))
                .or(entries.first().copied())
                .filter(|&entry| entry != self.focus),
            _ => None,
        };
        next.inspect(|&entry| self.focus = entry).is_some()
    }

    /// Focus leaves an entry that went for the first one, and not for Remove
    /// game, which may have come in its place.
    pub(super) fn settle(&mut self, conditions: &GameConditions) {
        let entries = Self::entries(conditions);
        if !entries.contains(&self.focus) {
            self.focus = entries.first().copied().unwrap_or(self.focus);
        }
    }

    pub fn buttons_page(&self) -> Option<ButtonsPage> {
        match self.page {
            Some(GamePage::Buttons(page)) => Some(page),
            _ => None,
        }
    }

    /// The list of what a button does is closed.
    pub(super) fn without_choice(mut self) -> Self {
        if let Some(GamePage::Buttons(page)) = &mut self.page {
            page.choice = None;
        }
        self
    }
}
