//! Home: the recent row and the library grid, and the focus on each.

use bathynomos_library::TransferId;

use super::{Direction, Filter, SortingRow};

/// Slots of the recent row: games first, then empty slots. Past this many
/// games, the Library tile follows them.
pub const ROW_SLOTS: usize = 12;

/// Which part of home shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HomeView {
    #[default]
    Recent,
    Library,
}

/// A tab of the library, which shows while it holds something.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LibraryTab {
    #[default]
    Games,
    /// The games that the current profile marked.
    Favourites,
    /// The [`ROW_SLOTS`] games added last, the newest first.
    RecentlyAdded,
    /// The games made for two screens.
    TwoScreens,
    /// The last opened first.
    Apps,
}

impl LibraryTab {
    pub const ALL: [Self; 5] = [
        Self::Games,
        Self::Favourites,
        Self::RecentlyAdded,
        Self::TwoScreens,
        Self::Apps,
    ];

    /// Whether the player chooses its order and its filters; the others have an
    /// order of their own.
    pub(super) fn is_sorted(self) -> bool {
        match self {
            Self::Games | Self::Favourites | Self::TwoScreens => true,
            Self::RecentlyAdded | Self::Apps => false,
        }
    }
}

/// A round button of home: the current profile's, above the recent row, then
/// those of the system row, under it, in their order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SystemButton {
    Profile,
    #[default]
    Add,
    Album,
    /// Shows while the current profile has achievements on.
    Achievements,
    Settings,
    /// Opens the power menu.
    Power,
}

impl SystemButton {
    /// All of them, from the top of home.
    const ALL: [Self; 6] = [
        Self::Profile,
        Self::Add,
        Self::Album,
        Self::Achievements,
        Self::Settings,
        Self::Power,
    ];

    /// The system row.
    pub(super) fn row(shows_achievements: bool) -> Vec<Self> {
        let row = Self::ALL.into_iter().skip(1);
        row.filter(|&button| shows_achievements || button != Self::Achievements)
            .collect()
    }
}

/// An element of the recent row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// A game, by its library position.
    Game(usize),
    /// A game that comes to the console: it leads to the downloads.
    Transfer(TransferId),
    /// A slot with no game: focusable, nothing acts on it.
    Empty,
    /// The way into the library, past [`ROW_SLOTS`] games.
    Library,
}

/// The recent row: [`ROW_SLOTS`] slots, the games and those that come first, then
/// the Library tile when there are more than the slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentRow {
    filled: Vec<Slot>,
    library_tile: bool,
}

impl RecentRow {
    /// The row of the games `order`, with those that come after the first of them.
    pub fn new(
        order: impl IntoIterator<Item = usize>,
        coming: impl IntoIterator<Item = TransferId>,
    ) -> Self {
        let mut games = order.into_iter().map(Slot::Game);
        let first = games.next();
        let coming = coming.into_iter().map(Slot::Transfer);
        let mut all = first.into_iter().chain(coming).chain(games);
        Self {
            filled: all.by_ref().take(ROW_SLOTS).collect(),
            library_tile: all.next().is_some(),
        }
    }

    /// The games and those that come, in order, before the empty slots or the
    /// Library tile.
    pub fn filled(&self) -> &[Slot] {
        &self.filled
    }

    pub fn library_tile(&self) -> bool {
        self.library_tile
    }

    /// The elements of the row: never fewer than [`ROW_SLOTS`].
    pub fn elements(&self) -> usize {
        ROW_SLOTS + usize::from(self.library_tile)
    }

    pub fn slot(&self, index: usize) -> Option<Slot> {
        match self.filled.get(index) {
            Some(&slot) => Some(slot),
            None if index == ROW_SLOTS && self.library_tile => Some(Slot::Library),
            None if index < ROW_SLOTS => Some(Slot::Empty),
            None => None,
        }
    }

    /// Where a game, one that comes or the Library tile is.
    pub fn place(&self, slot: Slot) -> Option<usize> {
        match slot {
            Slot::Game(_) | Slot::Transfer(_) => self.filled.iter().position(|&at| at == slot),
            Slot::Library => self.library_tile.then_some(ROW_SLOTS),
            Slot::Empty => None,
        }
    }
}

/// The focus of each home container. Each one keeps its focus while the
/// other shows, so that returning to it restores it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Home {
    pub view: HomeView,
    /// A position in the recent row, kept while a button has the focus.
    pub recent_focus: usize,
    /// The focused button, while the focus is not in the recent row.
    pub system_focus: Option<SystemButton>,
    /// The button that takes the focus when it comes down to the system row:
    /// the one that had it last.
    system_button: SystemButton,
    pub library_tab: LibraryTab,
    /// A place in the tab of the library.
    pub library_focus: usize,
    pub filter: Filter,
    /// The focused row of the panel that sorts and filters the library, while
    /// it is open.
    pub sorting: Option<SortingRow>,
    /// Columns of the library grid, as the view lays it out.
    pub columns: usize,
    /// The rows of the grid that show in full.
    pub rows: usize,
}

impl Home {
    /// Shows the recent row with `focus` focused.
    pub fn show_recent(&mut self, focus: usize) {
        self.leave_library();
        self.system_focus = None;
        self.recent_focus = focus;
    }

    /// Puts the focus of the recent row back on its first slot, whatever part
    /// of home shows.
    pub fn focus_first(&mut self) {
        self.system_focus = None;
        self.recent_focus = 0;
    }

    /// Opens the library on the first tile of `tab`: leaving it by B discards
    /// its focus.
    pub fn open_library(&mut self, tab: LibraryTab) {
        self.view = HomeView::Library;
        self.show_tab(tab);
    }

    /// Shows the recent row as it was. The library forgets its filters.
    pub fn leave_library(&mut self) {
        self.view = HomeView::Recent;
        self.filter = Filter::default();
        self.sorting = None;
    }

    /// Shows a tab of the library on its first tile, without the panel that
    /// sorts if it does not sort that tab.
    pub fn show_tab(&mut self, tab: LibraryTab) {
        self.sorting.take_if(|_| !tab.is_sorted());
        self.library_tab = tab;
        self.library_focus = 0;
    }

    /// Moves along the recent row of `len` elements, up to the profile button,
    /// down to the system row of `buttons` and back; false at an edge.
    pub fn move_recent(
        &mut self,
        direction: Direction,
        len: usize,
        buttons: &[SystemButton],
    ) -> bool {
        match (self.system_focus, direction) {
            (Some(SystemButton::Profile), Direction::Down) => {
                self.system_focus = None;
                return true;
            }
            (Some(SystemButton::Profile), _) => return false,
            (None, Direction::Up) => {
                self.system_focus = Some(SystemButton::Profile);
                return true;
            }
            (Some(_), Direction::Up) => {
                self.system_focus = None;
                return true;
            }
            (Some(button), direction) => {
                let next = step_in_row(buttons, button, direction);
                return next.inspect(|&next| self.focus_button(next)).is_some();
            }
            (None, Direction::Down) => {
                self.focus_button(self.system_button);
                return true;
            }
            (None, _) => {}
        }
        let next = match direction {
            Direction::Left => self.recent_focus.checked_sub(1),
            Direction::Right => Some(self.recent_focus + 1).filter(|&next| next < len),
            Direction::Up | Direction::Down => None,
        };
        next.inspect(|&focus| self.recent_focus = focus).is_some()
    }

    /// Focus leaves the button of the achievements, which went, for the row.
    pub(super) fn leave_achievements_button(&mut self) {
        self.system_focus
            .take_if(|button| *button == SystemButton::Achievements);
        if self.system_button == SystemButton::Achievements {
            self.system_button = SystemButton::default();
        }
    }

    fn focus_button(&mut self, button: SystemButton) {
        self.system_focus = Some(button);
        self.system_button = button;
    }

    /// Focuses the round button at `index`, that of the profile or one of the system row of
    /// `buttons`; false for none.
    pub(super) fn focus_button_at(&mut self, index: usize, buttons: &[SystemButton]) -> bool {
        match SystemButton::ALL.get(index) {
            Some(SystemButton::Profile) => self.system_focus = Some(SystemButton::Profile),
            Some(button) if buttons.contains(button) => self.focus_button(*button),
            _ => return false,
        }
        true
    }

    /// Moves in the grid of a tab of `len` tiles; false at an edge.
    pub fn move_library(&mut self, direction: Direction, len: usize) -> bool {
        step_in_grid(self.library_focus, len, self.columns.max(1), direction)
            .inspect(|&focus| self.library_focus = focus)
            .is_some()
    }

    /// Moves by a page in the grid of a tab of `len` tiles; false on the first and on the
    /// last row.
    pub fn turn_page(&mut self, forward: bool, len: usize) -> bool {
        self.page_from(self.library_focus, forward, len)
            .inspect(|&focus| self.library_focus = focus)
            .is_some()
    }

    /// The tile a page away from `focus`, in the grid of a tab of `len` tiles.
    pub(super) fn page_from(&self, focus: usize, forward: bool, len: usize) -> Option<usize> {
        page_in_grid(focus, len, (self.columns, self.rows), forward)
    }

    /// A library whose games are all in `row` has no view of its own.
    pub fn leave_small_library(&mut self, row: &RecentRow) {
        if self.view == HomeView::Library && !row.library_tile() {
            self.leave_library();
        }
    }

    /// Keeps both focuses on an existing element after the row or the tab of
    /// the library changed length.
    pub fn clamp(&mut self, row_len: usize, tab_len: usize) {
        self.recent_focus = self.recent_focus.min(row_len.saturating_sub(1));
        self.library_focus = self.library_focus.min(tab_len.saturating_sub(1));
    }
}

/// The element of `row` beside `focus`; none at an edge, nor up or down.
fn step_in_row<T: Copy + PartialEq>(row: &[T], focus: T, direction: Direction) -> Option<T> {
    let index = row.iter().position(|&element| element == focus)?;
    let next = match direction {
        Direction::Left => index.checked_sub(1)?,
        Direction::Right => index + 1,
        Direction::Up | Direction::Down => return None,
    };
    row.get(next).copied()
}

/// The tile a page away from `focus`, in a grid of `len` tiles that shows `(columns, rows)`:
/// in the same column, or the last tile when the last row does not reach it; none on the first
/// and on the last row.
pub(super) fn page_in_grid(
    focus: usize,
    len: usize,
    (columns, rows): (usize, usize),
    forward: bool,
) -> Option<usize> {
    let (columns, rows) = (columns.max(1), rows.max(1));
    let (row, column) = (focus / columns, focus % columns);
    let last = len.checked_sub(1)?;
    let to = if forward {
        (row + rows).min(last / columns)
    } else {
        row.saturating_sub(rows)
    };
    (to != row).then(|| (to * columns + column).min(last))
}

/// The element of a grid of `len` elements after `focus` in `direction`; none
/// at an edge. Up and down keep the column; down from a column with no element
/// in the last row goes to the last one.
pub(super) fn step_in_grid(
    focus: usize,
    len: usize,
    columns: usize,
    direction: Direction,
) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let column = focus % columns;
    match direction {
        Direction::Left if column > 0 => Some(focus - 1),
        Direction::Right if column + 1 < columns && focus < last => Some(focus + 1),
        Direction::Up => focus.checked_sub(columns),
        Direction::Down if focus / columns < last / columns => Some((focus + columns).min(last)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_has_twelve_slots_games_first() {
        let row = RecentRow::new([4, 1, 7], []);
        assert_eq!(row.elements(), ROW_SLOTS);
        assert_eq!(row.slot(0), Some(Slot::Game(4)));
        assert_eq!(row.slot(2), Some(Slot::Game(7)));
        assert_eq!(row.slot(3), Some(Slot::Empty));
        assert_eq!(row.slot(ROW_SLOTS - 1), Some(Slot::Empty));
        assert_eq!(row.slot(ROW_SLOTS), None);
        assert!(!row.library_tile());
    }

    #[test]
    fn an_empty_console_has_twelve_empty_slots() {
        let row = RecentRow::new([], []);
        assert_eq!(row.elements(), ROW_SLOTS);
        assert!((0..ROW_SLOTS).all(|index| row.slot(index) == Some(Slot::Empty)));
    }

    #[test]
    fn twelve_games_fill_the_row_without_the_library_tile() {
        let row = RecentRow::new(0..ROW_SLOTS, []);
        assert_eq!(row.elements(), ROW_SLOTS);
        assert!((0..ROW_SLOTS).all(|index| row.slot(index) == Some(Slot::Game(index))));
        assert!(!row.library_tile());
    }

    #[test]
    fn a_game_that_comes_follows_the_first_one() -> Result<(), Box<dyn std::error::Error>> {
        let comes: TransferId = "7".parse()?;
        let row = RecentRow::new([4, 1], [comes]);
        assert_eq!(
            row.filled(),
            [Slot::Game(4), Slot::Transfer(comes), Slot::Game(1)]
        );
        assert_eq!(row.place(Slot::Game(1)), Some(2));
        assert_eq!(
            RecentRow::new([], [comes]).slot(0),
            Some(Slot::Transfer(comes))
        );

        let full = RecentRow::new(0..ROW_SLOTS, [comes]);
        assert!(full.library_tile(), "the last game is in the library alone");
        assert_eq!(full.place(Slot::Game(ROW_SLOTS - 1)), None);
        assert_eq!(full.place(Slot::Library), Some(ROW_SLOTS));
        Ok(())
    }

    #[test]
    fn past_twelve_games_the_twelve_first_then_the_library_tile() {
        let row = RecentRow::new(0..16, []);
        assert_eq!(row.elements(), ROW_SLOTS + 1);
        assert!((0..ROW_SLOTS).all(|index| row.slot(index) == Some(Slot::Game(index))));
        assert_eq!(row.slot(ROW_SLOTS), Some(Slot::Library));
        assert_eq!(row.slot(ROW_SLOTS + 1), None);
    }

    #[test]
    fn the_recent_row_stops_at_its_ends() {
        let mut home = Home::default();
        assert!(!home.move_recent(Direction::Left, ROW_SLOTS, &SystemButton::row(false)));
        for _ in 1..ROW_SLOTS {
            assert!(home.move_recent(Direction::Right, ROW_SLOTS, &SystemButton::row(false)));
        }
        assert_eq!(home.recent_focus, ROW_SLOTS - 1);
        assert!(!home.move_recent(Direction::Right, ROW_SLOTS, &SystemButton::row(false)));
    }

    #[test]
    fn the_system_row_is_under_the_recent_row_which_keeps_its_place() {
        let mut home = Home {
            recent_focus: 3,
            ..Home::default()
        };
        assert!(home.move_recent(Direction::Down, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(home.system_focus, Some(SystemButton::Add));
        for direction in [Direction::Down, Direction::Left] {
            assert!(!home.move_recent(direction, ROW_SLOTS, &SystemButton::row(false)));
        }
        assert!(home.move_recent(Direction::Right, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(home.system_focus, Some(SystemButton::Album));
        assert!(home.move_recent(Direction::Right, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(home.system_focus, Some(SystemButton::Settings));
        assert!(home.move_recent(Direction::Right, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(home.system_focus, Some(SystemButton::Power));
        assert!(!home.move_recent(Direction::Right, ROW_SLOTS, &SystemButton::row(false)));
        assert!(home.move_recent(Direction::Left, ROW_SLOTS, &SystemButton::row(false)));
        assert!(home.move_recent(Direction::Up, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!((home.system_focus, home.recent_focus), (None, 3));
        assert!(home.move_recent(Direction::Down, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(
            home.system_focus,
            Some(SystemButton::Settings),
            "the system row keeps its place too"
        );
    }

    #[test]
    fn the_profile_button_is_above_the_recent_row_which_keeps_its_place() {
        let mut home = Home {
            recent_focus: 3,
            ..Home::default()
        };
        assert!(home.move_recent(Direction::Up, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(home.system_focus, Some(SystemButton::Profile));
        for direction in [Direction::Up, Direction::Left, Direction::Right] {
            assert!(!home.move_recent(direction, ROW_SLOTS, &SystemButton::row(false)));
        }
        assert!(home.move_recent(Direction::Down, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!((home.system_focus, home.recent_focus), (None, 3));
        assert!(home.move_recent(Direction::Down, ROW_SLOTS, &SystemButton::row(false)));
        assert_eq!(home.system_focus, Some(SystemButton::Add));
    }

    #[test]
    fn the_library_opens_on_its_first_tile() {
        let mut home = Home {
            library_focus: 5,
            ..Home::default()
        };
        home.open_library(LibraryTab::Games);
        assert_eq!((home.view, home.library_focus), (HomeView::Library, 0));
    }

    #[test]
    fn the_grid_keeps_the_column_and_never_wraps() {
        let mut home = Home {
            columns: 6,
            ..Home::default()
        };
        assert!(!home.move_library(Direction::Left, 14));
        assert!(!home.move_library(Direction::Up, 14));
        for _ in 0..5 {
            assert!(home.move_library(Direction::Right, 14));
        }
        assert!(!home.move_library(Direction::Right, 14), "no wrap to row 2");
        assert_eq!(home.library_focus, 5);
        assert!(home.move_library(Direction::Down, 14));
        assert_eq!(home.library_focus, 11);
        assert!(home.move_library(Direction::Down, 14));
        assert_eq!(
            home.library_focus, 13,
            "down onto a partial last row lands on its last game"
        );
        assert!(!home.move_library(Direction::Down, 14));
        assert!(home.move_library(Direction::Up, 14));
        assert_eq!(home.library_focus, 7);
    }

    #[test]
    fn a_page_keeps_the_column_and_stops_at_the_ends() {
        let mut home = Home {
            columns: 6,
            rows: 2,
            library_focus: 5,
            ..Home::default()
        };
        assert!(home.turn_page(true, 28));
        assert_eq!(home.library_focus, 17);
        assert!(home.turn_page(true, 28));
        assert_eq!(home.library_focus, 27, "the last row holds four games");
        assert!(!home.turn_page(true, 28));
        assert!(home.turn_page(false, 28));
        assert_eq!(home.library_focus, 15);
        assert!(home.turn_page(false, 28));
        assert_eq!(home.library_focus, 3);
        assert!(!home.turn_page(false, 28));
    }

    #[test]
    fn an_empty_library_has_no_focus_to_move() {
        let mut home = Home::default();
        assert!(!home.turn_page(true, 0) && !home.turn_page(false, 0));
        for direction in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            assert!(!home.move_library(direction, 0));
        }
    }
}
