//! The page "Add": the places games come from, and the page of the downloads
//! (`docs/design/content.md`, "Add" and "Downloads").

use bathynomos_games::GameId;
use bathynomos_library::{Candidate, Hold, Need, Place, Transfer, TransferFailure, TransferId};

use super::settings::{SettingsRow, SettingsScreen};
use super::transfers::{
    Entry, Event, InstallerDrive, Order, Phase, Run, RunId, Speed, Step, Stopped, Transfers,
};
use super::{
    Accepts, Act, AfterStop, CLOSING_WAIT_MS, Confirm, Dialog, Direction, Effect, MenuOver,
    NoticeKind, Program, Screen, Section, Session, Shell, Sleep, Slot, Subject, step_in,
};
use crate::drives::DriveId;
use crate::home_devices::{HomeTransfer, HomeTransferFailure, HomeTransferState};
use crate::moves::{Move, NotMoved};
use crate::recipes::Subject as Asked;

/// How many of the games that came last the page of the downloads shows.
const FINISHED: usize = 10;

/// How many games that come have a tile on home.
const TILES_COMING: usize = 2;

/// A row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddRow {
    /// Opens the page of the downloads.
    Transfers,
    /// Opens Import.
    UsbDrive,
    /// Opens the list of BathynomOS's own apps, while there is one.
    BathynomosApps,
    /// Opens the games of the other devices, once this console may share with some.
    AllMyGames,
    /// Opens the list of the catalogues that the player added.
    Catalogues,
}

/// An entry of the page of the downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Listed {
    /// The import that copies.
    Import,
    Transfer(TransferId),
    /// A game that comes from another device.
    FromHome(GameId),
    /// A game or an app that came to the console.
    Finished(GameId),
}

/// The part of the page that an entry is in, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// They do not go on without the player.
    NeedsPlayer,
    Current,
    Next,
    Finished,
}

/// An entry of the options of a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferAction {
    /// Opens the storage in Settings.
    FreeSpace,
    /// Resumes a transfer paused, goes on with one that needed the player, or
    /// tries again one that failed.
    GoOn,
    /// Opens the installer that needs the player, or goes back to it.
    Open,
    Pause,
    PutFirst,
    PauseAll,
    ResumeAll,
    Remove,
}

/// The page while it is open, under Import or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Add {
    focus: AddRow,
    /// The page of the downloads, while it shows in place of the rows.
    list: Option<List>,
}

/// What opened the page of the downloads, which B returns to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Opener {
    Add,
    /// With the transfer whose tile was pressed, if one was.
    Home(Option<TransferId>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct List {
    /// None while the page is empty: its button has the focus.
    focus: Option<Listed>,
    /// The focus of the options of the focused transfer, while they are open.
    options: Option<TransferAction>,
    opener: Opener,
}

impl Shell {
    /// Whether the page or its list shows, under quick access or not.
    pub fn add_open(&self) -> bool {
        matches!(
            self.screen,
            Screen::Add { .. }
                | Screen::QuickAccess {
                    over: MenuOver::Add { .. },
                    ..
                }
        )
    }

    /// Whether the page of the downloads is open, with no catalogue over it.
    pub fn transfers_open(&self) -> bool {
        self.add.is_some_and(|add| add.list.is_some()) && !self.catalogues_open()
    }

    /// Whether that page shows, with nothing but its dialog over it.
    pub(super) fn downloads_shown(&self) -> bool {
        matches!(self.screen, Screen::Add { .. }) && self.transfers_open()
    }

    /// Whether someone may look at it: the console is awake, its picture on.
    pub(super) fn downloads_seen(&self) -> bool {
        self.downloads_shown() && self.sleep != Sleep::Asleep && !self.idle.is_idle()
    }

    pub fn transfers(&self) -> &Transfers {
        &self.transfers
    }

    /// The entries of the page: by group, the import first, then the transfers in
    /// the order of their turns, then the games that came last and have no transfer.
    pub fn listed(&self) -> Vec<Listed> {
        let import = self.import.copying().map(|_| Listed::Import);
        let transfers = self.transfers.entries().iter();
        let transfers = transfers.map(|entry| Listed::Transfer(entry.transfer.id));
        let mut listed: Vec<_> = import.into_iter().chain(transfers).collect();
        let from_home = self.home_transfers().iter();
        listed.extend(from_home.map(|transfer| Listed::FromHome(transfer.game)));
        listed.sort_by_key(|&entry| self.group(entry));
        let entries = self.transfers.entries();
        let finished = (self.library.by_date_added().into_iter())
            .filter_map(|game| Some(self.library.get(game)?.id))
            .filter(|&id| entries.iter().all(|entry| entry.program != Some(id)))
            .take(FINISHED);
        listed.extend(finished.map(Listed::Finished));
        listed
    }

    pub fn group(&self, listed: Listed) -> Group {
        match listed {
            Listed::Import => Group::Current,
            Listed::Finished(_) => Group::Finished,
            Listed::FromHome(id) => self.home_transfer(&id).map_or(Group::Next, Group::of_home),
            Listed::Transfer(id) if self.installer_waits(id) => Group::NeedsPlayer,
            Listed::Transfer(id) => self.transfers.get(id).map_or(Group::Next, Group::of),
        }
    }

    pub fn listed_focus(&self) -> Option<Listed> {
        self.add?.list?.focus
    }

    /// The games that come and have a tile on home: the first ones that go on by
    /// themselves, but for what is in the library: new versions, and games that move.
    pub(super) fn coming(&self) -> impl Iterator<Item = TransferId> {
        let is_new = |entry: &&Entry| {
            let known = entry.program.as_ref().map(|id| self.library.position(id));
            known.flatten().is_none()
        };
        let mut entries: Vec<_> = (self.transfers.entries().iter())
            .filter(|entry| entry.transfer.hold.is_none() && entry.engine.is_none())
            .filter(is_new)
            .collect();
        entries.sort_by_key(|entry| Group::of(entry));
        let coming = entries.into_iter().take(TILES_COMING);
        coming.map(|entry| entry.transfer.id)
    }

    /// Whether something is on its way to the console or to another drive, or waits to be.
    pub fn is_downloading(&self) -> bool {
        self.import.copying().is_some()
            || !self.transfers.entries().is_empty()
            || !self.home_transfers().is_empty()
    }

    /// Bytes that came, of all those that are to come.
    pub fn download_progress(&self) -> (u64, u64) {
        let import = self.import.copying().map(|copying| copying.progress());
        let transfers = (self.transfers.entries().iter())
            .map(|entry| (entry.transfer.progress.received, entry.transfer.size));
        let from_home = (self.home_transfers().iter()).map(|it| (it.received, it.size));
        (import.into_iter().chain(transfers).chain(from_home))
            .fold((0_u64, 0_u64), |sum, (done, total)| {
                (sum.0.saturating_add(done), sum.1.saturating_add(total))
            })
    }

    /// The transfer whose options are open, and the focused one.
    pub fn transfer_options(&self) -> Option<(Listed, TransferAction)> {
        let list = self.add?.list?;
        Some((list.focus?, list.options?))
    }

    pub fn add_rows(&self) -> Vec<AddRow> {
        let bathynomos_apps = self
            .import
            .has_bathynomos_apps()
            .then_some(AddRow::BathynomosApps);
        let mut rows = vec![AddRow::Transfers, AddRow::UsbDrive];
        rows.extend(self.my_devices.is_known().then_some(AddRow::AllMyGames));
        rows.extend(bathynomos_apps);
        rows.push(AddRow::Catalogues);
        rows
    }

    /// The focus on a row that went moves to the USB drive's.
    pub(super) fn follow_add_rows(&mut self) {
        let rows = self.add_rows();
        if let Some(add) = &mut self.add
            && !rows.contains(&add.focus)
        {
            add.focus = AddRow::UsbDrive;
        }
    }

    /// The focused row; none while the page is closed or shows a list.
    pub fn add_focus(&self) -> Option<AddRow> {
        self.add
            .filter(|add| add.list.is_none() && !self.catalogues_open() && !self.elsewhere_open())
            .map(|add| add.focus)
    }

    fn listed_transfer(&self, listed: Listed) -> Option<&Entry> {
        match listed {
            Listed::Import | Listed::FromHome(_) | Listed::Finished(_) => None,
            Listed::Transfer(id) => self.transfers.get(id),
        }
    }

    /// What can be done with an entry of the list, the likeliest first.
    pub fn listed_actions(&self, listed: Listed) -> Vec<TransferAction> {
        match listed {
            Listed::Import | Listed::Finished(_) => Vec::new(),
            Listed::Transfer(id) => {
                let entry = self.transfers.get(id);
                entry.map_or_else(Vec::new, |entry| self.transfer_actions(entry))
            }
            Listed::FromHome(game) => {
                let transfer = self.home_transfer(&game);
                transfer.map_or_else(Vec::new, |transfer| actions_from_home(transfer).to_vec())
            }
        }
    }

    pub(super) fn open_add(&mut self) {
        let from_drive = self.import.copying().is_none() && self.import.new_games() > 0;
        let focus = if self.is_downloading() && !from_drive {
            AddRow::Transfers
        } else {
            AddRow::UsbDrive
        };
        self.add = Some(Add { focus, list: None });
        self.screen = Screen::Add { dialog: None };
    }

    /// Opens the page of the downloads over home, on the transfer whose tile was
    /// pressed or else on its first entry.
    pub(super) fn open_downloads(&mut self, tile: Option<TransferId>) {
        let pressed = tile.map(Listed::Transfer);
        self.close_catalogues();
        self.add = Some(Add {
            focus: AddRow::Transfers,
            list: Some(List {
                focus: pressed.or_else(|| self.listed().first().copied()),
                options: None,
                opener: Opener::Home(tile),
            }),
        });
        self.screen = Screen::Add { dialog: None };
    }

    pub(super) fn add_accepts(&self) -> Accepts {
        if let Some(accepts) = self.catalogues_accept() {
            return accepts;
        }
        if self.elsewhere_is_shown() {
            return self.elsewhere_accept();
        }
        let Some(add) = self.add else {
            return Accepts::Nothing;
        };
        let Some(list) = add.list else {
            return Accepts::AddRow(add.focus);
        };
        let Some(listed) = list.focus else {
            return Accepts::AddRow(AddRow::UsbDrive);
        };
        let action = list.options.or_else(|| self.main_action(listed));
        action.map_or(Accepts::Listed(listed), |action| {
            Accepts::TransferAction(listed, action)
        })
    }

    /// What can be done with a transfer, the likeliest first.
    pub fn transfer_actions(&self, entry: &Entry) -> Vec<TransferAction> {
        let id = entry.transfer.id;
        let hold = entry.transfer.hold;
        let several = self.transfers.entries().len() > 1;
        let full = Hold::Failed(TransferFailure::NotEnoughSpace);
        // Whether its installer is open, or its game is being kept.
        let installs = entry.installer.is_some() && entry.phase != Phase::Waiting;
        let opens = if installs {
            self.installer_waits(id)
        } else {
            hold != Some(Hold::Failed(TransferFailure::DoesNotGoWith))
                && self.find_installer(id).is_some()
                && !self.installer_lacks_games_drive(id)
                && !self.recovering
        };
        [
            (
                TransferAction::FreeSpace,
                hold == Some(full) && (opens || entry.installer.is_none()),
            ),
            (TransferAction::Open, opens),
            (
                TransferAction::GoOn,
                hold.is_some() && entry.installer.is_none(),
            ),
            (TransferAction::Pause, Transfers::can_pause(entry)),
            (TransferAction::PutFirst, self.transfers.can_go_first(entry)),
            (
                TransferAction::PauseAll,
                several && self.transfers.can_pause_all(),
            ),
            (
                TransferAction::ResumeAll,
                several && self.transfers.can_resume_all(),
            ),
            (TransferAction::Remove, !installs),
        ]
        .into_iter()
        .filter_map(|(action, offered)| offered.then_some(action))
        .collect()
    }

    /// What A does at once on a transfer: the likeliest of its actions, if it
    /// concerns that one alone and can be undone. None when A opens its options.
    pub fn main_action(&self, listed: Listed) -> Option<TransferAction> {
        let first = *self.listed_actions(listed).first()?;
        match first {
            TransferAction::FreeSpace
            | TransferAction::Open
            | TransferAction::GoOn
            | TransferAction::Pause
            | TransferAction::PutFirst => Some(first),
            TransferAction::PauseAll | TransferAction::ResumeAll | TransferAction::Remove => None,
        }
    }

    /// ≡ opens the options of the focused transfer, or closes them.
    pub(super) fn toggle_transfer_options(&mut self) {
        if !matches!(self.screen, Screen::Add { dialog: None }) || self.system_layer_open() {
            return;
        }
        let list = self.add.and_then(|add| add.list);
        let Some(list) = list.filter(|_| self.transfers_open()) else {
            return;
        };
        let first = (list.focus).and_then(|focus| self.listed_actions(focus).first().copied());
        self.set_list(Some(List {
            options: first.filter(|_| list.options.is_none()),
            ..list
        }));
    }

    pub(super) fn act_add(&mut self, action: Act, repeat: bool) -> Vec<Effect> {
        if self.catalogues_open() {
            return self.act_catalogues(action, repeat);
        }
        if self.elsewhere_is_shown() {
            return self.act_elsewhere(action, repeat);
        }
        let Some(add) = self.add else {
            return Vec::new();
        };
        match (add.list, action) {
            (Some(list), _) => self.act_list(list, action, repeat),
            (None, Act::Back) => {
                self.screen = Screen::HOME;
                Vec::new()
            }
            (None, Act::Accept) => match add.focus {
                AddRow::Transfers => {
                    self.set_list(Some(List {
                        focus: self.listed().first().copied(),
                        options: None,
                        opener: Opener::Add,
                    }));
                    Vec::new()
                }
                AddRow::UsbDrive => self.open_import(),
                AddRow::BathynomosApps => self.open_bathynomos_apps(),
                AddRow::AllMyGames => self.open_elsewhere(),
                AddRow::Catalogues => {
                    let all = self.catalogues().iter().map(|one| &one.address);
                    let first = all.chain(self.offered_catalogues()).next().cloned();
                    self.open_catalogues(first)
                }
            },
            (None, Act::Move(direction)) => {
                match vertical(&self.add_rows(), add.focus, direction) {
                    Some(focus) => {
                        self.add = Some(Add { focus, ..add });
                        Vec::new()
                    }
                    None => self.boundary(Some(direction), repeat),
                }
            }
        }
    }

    fn act_list(&mut self, list: List, action: Act, repeat: bool) -> Vec<Effect> {
        let actions = (list.focus).map_or_else(Vec::new, |focus| self.listed_actions(focus));
        let next = match (list.options, action) {
            (Some(_), Act::Back) => List {
                options: None,
                ..list
            },
            (None, Act::Back) => {
                self.set_list(None);
                if let Opener::Home(tile) = list.opener {
                    self.screen = Screen::HOME;
                    self.follow_in_row(tile.map(Slot::Transfer));
                }
                return Vec::new();
            }
            (Some(chosen), Act::Accept) => return self.act_transfer(list, chosen),
            (None, Act::Accept) => return self.accept_listed(list, repeat),
            (Some(option), Act::Move(direction)) => match vertical(&actions, option, direction) {
                Some(option) => List {
                    options: Some(option),
                    ..list
                },
                None => return self.boundary(Some(direction), repeat),
            },
            (None, Act::Move(direction)) => {
                let next =
                    (list.focus).and_then(|focus| vertical(&self.listed(), focus, direction));
                match next {
                    Some(focus) => List {
                        focus: Some(focus),
                        ..list
                    },
                    None => return self.boundary(Some(direction), repeat),
                }
            }
        };
        self.set_list(Some(next));
        Vec::new()
    }

    /// A on the page of the downloads.
    fn accept_listed(&mut self, list: List, repeat: bool) -> Vec<Effect> {
        match list.focus {
            None => {
                self.home.show_recent(0);
                self.close_elsewhere();
                self.add = Some(Add {
                    focus: AddRow::UsbDrive,
                    list: None,
                });
                Vec::new()
            }
            Some(Listed::Import) => self.open_import(),
            Some(listed @ (Listed::Transfer(_) | Listed::FromHome(_))) => {
                match self.main_action(listed) {
                    Some(action) => self.act_transfer(list, action),
                    // Its installer opens, or its game is being kept.
                    None if self.listed_actions(listed).is_empty() => self.boundary(None, repeat),
                    None => {
                        self.toggle_transfer_options();
                        Vec::new()
                    }
                }
            }
            Some(Listed::Finished(id)) => match self.library.position(&id) {
                Some(game)
                    if self.recovering
                        || self.open_game() != Some(game) && self.refuses_to_start(game) =>
                {
                    Vec::new()
                }
                Some(game) => {
                    self.screen = Screen::HOME;
                    self.focus_on_home(game);
                    self.activate(game)
                }
                None => Vec::new(),
            },
        }
    }

    fn act_transfer(&mut self, list: List, action: TransferAction) -> Vec<Effect> {
        if let Some(Listed::FromHome(game)) = list.focus {
            return self.act_home_transfer(list, game, action);
        }
        let Some(entry) = list.focus.and_then(|focus| self.listed_transfer(focus)) else {
            return Vec::new();
        };
        let id = entry.transfer.id;
        let received = entry.transfer.progress.received > 0;
        if action == TransferAction::Remove && received {
            self.screen = Screen::Add {
                dialog: Some(Dialog::new(Confirm::RemoveTransfer)),
            };
            return Vec::new();
        }
        if action == TransferAction::Open && entry.phase != Phase::Open {
            if self.installer_awaits_its_game(id) {
                return Vec::new();
            }
            self.screen = Screen::Add {
                dialog: Some(Dialog::new(Confirm::OpenInstaller)),
            };
            return Vec::new();
        }
        self.set_list(Some(List {
            options: None,
            ..list
        }));
        match action {
            TransferAction::FreeSpace => {
                let place = self.transfers.get(id).map(|entry| entry.transfer.place);
                self.open_storage(place);
                Vec::new()
            }
            TransferAction::Open => self.resume_from_home(),
            TransferAction::GoOn => match self.choose_other_files(id) {
                Some(effects) => effects,
                None => self.change_transfers(|transfers| transfers.resume(id)),
            },
            TransferAction::Pause => self.change_transfers(|transfers| transfers.pause(id)),
            TransferAction::PutFirst => self.change_transfers(|transfers| transfers.put_first(id)),
            TransferAction::PauseAll => self.change_transfers(Transfers::pause_all),
            TransferAction::ResumeAll => self.change_transfers(Transfers::resume_all),
            TransferAction::Remove => self.change_transfers(|transfers| transfers.remove(id)),
        }
    }

    /// Opens Settings on the games that take the room of a transfer.
    fn open_storage(&mut self, place: Option<Place>) {
        let drive =
            (self.games_drives().iter()).position(|drive| place == Some(Place::Drive(drive.id)));
        let row = drive.map_or(SettingsRow::GamesOnConsole, SettingsRow::GamesDrive);
        self.settings_screen = SettingsScreen::at(Section::Storage, row);
        self.storage.forget();
        self.home.show_recent(0);
        self.screen = Screen::SETTINGS;
    }

    /// A on a place where a game can move: the panel closes, and the library
    /// answers with the transfer.
    pub(super) fn ask_to_move(&mut self, game: usize, to: Place) -> Vec<Effect> {
        self.screen = Screen::HOME;
        let game = self.library.get(game);
        game.map(|game| Effect::MoveGame { game: game.id, to })
            .into_iter()
            .collect()
    }

    pub(super) fn move_refused(&mut self, game: &GameId, why: NotMoved) {
        let Some(index) = self.library.position(game) else {
            return;
        };
        let title = self.library.get(index).map(|game| game.title.clone());
        let kind = match why {
            NotMoved::NoRoom => NoticeKind::NoRoomToMove,
            NotMoved::Unreadable => NoticeKind::MoveFailed(title.unwrap_or_default()),
        };
        self.notify(kind, Subject::Game(index));
    }

    fn act_home_transfer(
        &mut self,
        list: List,
        game: GameId,
        action: TransferAction,
    ) -> Vec<Effect> {
        let received = (self.home_transfer(&game)).is_some_and(|transfer| transfer.received > 0);
        if action == TransferAction::Remove && received {
            self.screen = Screen::Add {
                dialog: Some(Dialog::new(Confirm::RemoveTransfer)),
            };
            return Vec::new();
        }
        self.set_list(Some(List {
            options: None,
            ..list
        }));
        match action {
            TransferAction::FreeSpace => {
                self.open_storage(Some(Place::Console));
                Vec::new()
            }
            TransferAction::Remove => self.stop_home_transfer(game),
            _ => self.retry_home_transfer(game),
        }
    }

    /// Whether the list of the transfers takes the presses, on `id`.
    pub(super) fn is_on_transfer(&self, id: TransferId) -> bool {
        let list = self.add.and_then(|add| add.list);
        self.add_is_in_front()
            && list.is_some_and(|list| {
                list.focus == Some(Listed::Transfer(id)) && list.options.is_none()
            })
    }

    /// Whether nothing shows over the page, which the player sees.
    pub(super) fn add_is_in_front(&self) -> bool {
        self.screen == Screen::Add { dialog: None }
            && !self.system_layer_open()
            && !self.no_controller.is_open()
            && self.sleep != Sleep::Asleep
    }

    /// The player confirmed the removal of the focused transfer.
    pub(super) fn remove_transfer(&mut self) -> Vec<Effect> {
        match self.listed_focus() {
            Some(Listed::Transfer(id)) => self.change_transfers(|transfers| transfers.remove(id)),
            Some(Listed::FromHome(game)) => self.stop_home_transfer(game),
            Some(Listed::Import | Listed::Finished(_)) | None => Vec::new(),
        }
    }

    /// The game of the console that the installer of a transfer goes into.
    fn installer_game(&self, id: TransferId) -> Option<GameId> {
        self.transfers.get(id)?.installer.as_ref()?.game()
    }

    /// Whether the files of the game that an installer goes into are being replaced, which the
    /// player is told.
    fn installer_awaits_its_game(&mut self, id: TransferId) -> bool {
        self.installer_game(id)
            .and_then(|game| self.library.position(&game))
            .is_some_and(|game| self.awaits_its_files(game))
    }

    /// Whether the drive for games of the game that an installer goes into is away.
    pub fn installer_lacks_games_drive(&self, id: TransferId) -> bool {
        let game = self.installer_game(id);
        game.and_then(|game| self.library.position(&game))
            .is_some_and(|game| self.missing_drive(game).is_some())
    }

    /// The installer of a transfer, on a connected drive.
    pub fn installer_of(&self, id: TransferId) -> Option<Candidate> {
        let (_, installer) = self.find_installer(id)?;
        let mut installer = installer.clone();
        installer.send_to(self.transfers.get(id)?.program);
        Some(installer)
    }

    /// Whether the installer of a transfer has yet to show its first window.
    pub fn installer_opening(&self, id: TransferId) -> bool {
        let session = self.session.as_ref();
        session.is_some_and(|session| {
            session.program == Program::Installer(id)
                && !session.launched
                && session.stopping.is_none()
        })
    }

    /// Whether the installer of a transfer waits for the player, behind home.
    pub fn installer_waits(&self, id: TransferId) -> bool {
        self.suspended_program() == Some(Program::Installer(id))
    }

    fn find_installer(&self, id: TransferId) -> Option<(DriveId, &Candidate)> {
        let subject = self.transfers.get(id)?.installer.as_ref()?;
        self.import.find_installer(subject)
    }

    /// An import held back the installer of a game.
    pub(super) fn transfer_held(&mut self, transfer: Transfer) -> Vec<Effect> {
        let (id, title) = (transfer.id, transfer.title.clone());
        // The player already answers it.
        let is_open = (self.transfers.get(id)).is_some_and(|entry| entry.phase.runs());
        let kind = match transfer.hold {
            Some(Hold::Failed(_)) => NoticeKind::TransferFailed(title),
            _ => NoticeKind::TransferNeedsPlayer(title),
        };
        let effects = self.change_transfers(|transfers| {
            transfers.hold(transfer);
            Vec::new()
        });
        if !is_open {
            self.tell_of_transfer(id, kind);
        }
        effects
    }

    /// Unless the list tells it, as it does all but that a game was moved.
    fn tell_of_transfer(&mut self, id: TransferId, kind: NoticeKind) {
        let is_listed = self.transfers_open() && !matches!(kind, NoticeKind::GameMoved(_));
        if !(self.add_open() && is_listed) {
            self.notify(kind, Subject::Transfer(id));
        }
    }

    pub(super) fn tell_installer_waits(&mut self, id: TransferId) {
        if let Some(entry) = self.transfers.get(id) {
            let kind = NoticeKind::TransferNeedsPlayer(entry.transfer.title.clone());
            self.tell_of_transfer(id, kind);
        }
    }

    /// The player confirmed that the installer of the focused transfer opens, once what is
    /// open has ended.
    pub(super) fn open_installer(&mut self) -> Vec<Effect> {
        self.screen = Screen::Add { dialog: None };
        self.close_transfer_options();
        let Some(Listed::Transfer(id)) = self.listed_focus() else {
            return Vec::new();
        };
        let Some(session) = &mut self.session else {
            return self.begin_installer(id);
        };
        let closing = session.stopping.replace(AfterStop::Start {
            program: Program::Installer(id),
            by: self.now_ms + CLOSING_WAIT_MS,
        });
        match closing {
            Some(_) => Vec::new(),
            None => vec![self.close_game()],
        }
    }

    pub(super) fn begin_installer(&mut self, id: TransferId) -> Vec<Effect> {
        let Some((drive, _)) = self.find_installer(id) else {
            self.tell_installer_waits(id);
            return Vec::new();
        };
        if self.installer_awaits_its_game(id) {
            return Vec::new();
        }
        // A game that it goes into stays where it is.
        let place = self
            .installer_game(id)
            .and_then(|game| self.place_of(Some(&game)))
            .unwrap_or_else(|| self.new_games_place());
        let effects = self.change_transfers(|transfers| transfers.open_installer(id, drive, place));
        if !effects.is_empty() {
            self.session = Some(Session::new(Program::Installer(id), None));
        }
        effects
    }

    /// The installer has a window: it comes to the front of the list that it was opened
    /// from, or of home if its last window was there, or waits behind what the player went to
    /// meanwhile.
    pub(super) fn installer_opened(&mut self) -> Vec<Effect> {
        let on_list = self.transfers_open()
            && matches!(
                self.screen,
                Screen::Add { dialog: None }
                    | Screen::QuickAccess {
                        over: MenuOver::Add { dialog: None },
                        dialog: None,
                    }
            );
        let (Some(id), Some(instance)) = (self.session_installer(), self.shown_instance()) else {
            return Vec::new();
        };
        let Some(session) = self
            .session
            .as_mut()
            .filter(|session| session.stopping.is_none())
        else {
            return Vec::new();
        };
        session.launched = true;
        let comes_back = std::mem::take(&mut session.comes_back)
            && matches!(
                self.screen,
                Screen::Home { .. }
                    | Screen::QuickAccess {
                        over: MenuOver::Home { .. },
                        ..
                    }
            );
        if on_list || comes_back {
            self.bring_forward(instance)
        } else {
            self.tell_installer_waits(id);
            self.pause()
        }
    }

    /// The installer has no window left: it may go on so long before it ends, or open the
    /// next one at once. One that was paused as its window went is not left so.
    pub(super) fn installer_hidden(&mut self) {
        if self.screen.shows_the_game() {
            self.resume_due |= self
                .awaited
                .as_ref()
                .is_some_and(|awaited| awaited.effects.contains(&Effect::ResumeGame));
            if let Some(session) = &mut self.session {
                session.comes_back = true;
            }
            self.leave_game(false);
        } else {
            self.resume_due = true;
        }
    }

    /// The player does something else: the next window of an installer waits for them.
    pub(super) fn keep_installer_behind(&mut self) {
        if let Some(session) = &mut self.session {
            session.comes_back = false;
        }
    }

    /// The installer ended: the library still has to find its game and to keep it.
    pub(super) fn installer_ended(&mut self) -> Vec<Effect> {
        let Some(id) = self.session_installer() else {
            return Vec::new();
        };
        let Some(session) = self.session.take() else {
            return Vec::new();
        };
        self.leave_game(false);
        let mut effects = Vec::new();
        if session.stopping.is_none() {
            let installing = Event::Step(Step::Installing);
            let now_ms = self.now_ms;
            effects = self.change_transfers(|transfers| transfers.event(id, installing, now_ms));
        } else if let Some(failed) = session.failed {
            self.tell_of_transfer(id, failed);
        }
        effects.extend(self.follow_stop(session.stopping));
        effects
    }

    /// A drive went that an installer may need. An open one cannot go on. The library may
    /// still keep the game of one that has ended, if it was all there.
    pub(super) fn installer_drive_gone(&mut self, drive: InstallerDrive) -> Vec<Effect> {
        let notice = || match drive {
            InstallerDrive::From(_) => NoticeKind::DriveRemoved,
            InstallerDrive::To(_) => NoticeKind::DriveRemovedInGame,
        };
        if let Some(id) = self.transfers.installer_drive_gone(drive) {
            self.transfer_runs.remove(&id);
            self.tell_of_transfer(id, notice());
        }
        let is_open = self.session.as_ref().is_some_and(|session| {
            session.stopping.is_none()
                && matches!(session.program, Program::Installer(id)
                    if self.transfers.get(id).is_some_and(|entry| entry.installer_uses(drive)))
        });
        if !is_open {
            return Vec::new();
        }
        let mut effects = self.bring_home();
        effects.extend(self.game_failed(notice()));
        effects
    }

    pub(super) fn keep_transfers(&mut self, kept: Vec<Transfer>) -> Vec<Effect> {
        for transfer in &kept {
            self.version_asked(transfer);
        }
        self.app_updates.transfers_known();
        let connected = self.places();
        let found = self.import.found_on_drives();
        self.change_transfers(|transfers| {
            transfers.keep(kept, |transfer, need| match need {
                Need::GamesDrive => {
                    let leaves = Move::of(transfer).map(|moved| moved.from);
                    let mut used = std::iter::once(transfer.place).chain(leaves);
                    used.all(|place| connected.contains(&place))
                }
                Need::Drive => found.iter().any(|found| found.has_origin_of(transfer)),
                Need::OtherFiles | Need::Answer => false,
            })
        })
    }

    /// The player needs no notice of the version that `transfer` brings.
    fn version_asked(&mut self, transfer: &Transfer) {
        if let Some(asked) = Asked::of(transfer) {
            let program = GameId::of_recipe(&asked.id);
            self.app_updates.asked(program, asked.revision);
        }
    }

    pub(super) fn add_transfer(&mut self, transfer: Transfer) -> Vec<Effect> {
        let id = transfer.id;
        if let Some(game) = Move::of(&transfer).and_then(|it| self.library.position(&it.game)) {
            self.notify(NoticeKind::BeingMoved, Subject::Game(game));
        }
        self.version_asked(&transfer);
        let mut effects = self.change_transfers(|transfers| transfers.add(transfer));
        effects.extend(self.program_asked(id));
        effects.extend(self.engine_asked(id));
        effects.extend(self.read_free_space_again());
        effects
    }

    /// Opens the page of the downloads on an entry, over the page "Add" and what it opened.
    pub(super) fn show_listed(&mut self, focus: Listed) {
        self.set_list(Some(List {
            focus: Some(focus),
            options: None,
            opener: Opener::Add,
        }));
    }

    /// Moves the focus of the list, if it is open, to a transfer.
    pub(super) fn focus_transfer(&mut self, id: TransferId) {
        if let Some(Add {
            list: Some(list), ..
        }) = &mut self.add
        {
            list.focus = Some(Listed::Transfer(id));
        }
    }

    /// An import or an album that copies has the turn of the transfers from a drive.
    pub(super) fn set_drive_taken(&mut self, taken: bool) -> Vec<Effect> {
        self.change_transfers(|transfers| transfers.set_drive_taken(taken))
    }

    pub(super) fn transfer_origin_back(&mut self, id: TransferId) -> Vec<Effect> {
        self.change_transfers(|transfers| transfers.origin_back(id))
    }

    /// The run of a transfer that has its turn.
    pub fn transfer_run(&self, id: TransferId) -> Option<RunId> {
        self.transfer_runs.get(&id).map(|run| run.id)
    }

    pub(super) fn transfer_reported(
        &mut self,
        id: TransferId,
        run: RunId,
        event: Event,
    ) -> Vec<Effect> {
        // Another run took the place of the one that tells it.
        if event != Event::Done && self.transfer_run(id) != Some(run) {
            return Vec::new();
        }
        // It comes several times a second, and changes no order.
        if let Event::Step(Step::Progress(progress)) = event {
            if let Some(run) = self.transfer_runs.get_mut(&id) {
                run.speed.follow(self.now_ms, progress.received);
            }
            return (self.transfers.event(id, event, self.now_ms).into_iter())
                .map(Effect::Transfer)
                .collect();
        }
        let before = self.transfers.get(id).map(|entry| {
            let title = entry.transfer.title.clone();
            let is_engine = entry.engine.is_some();
            (title, entry.phase.runs(), entry.leaves.is_some(), is_engine)
        });
        let now_ms = self.now_ms;
        let mut effects = self.change_transfers(|transfers| transfers.event(id, event, now_ms));
        let hold = (self.transfers.get(id)).and_then(|entry| entry.transfer.hold);
        let notice = before.and_then(|(title, ran, moves, is_engine)| match (event, hold) {
            (Event::Done, _) if is_engine => Some(NoticeKind::EngineReady(title)),
            (Event::Done, _) if moves => Some(NoticeKind::GameMoved(title)),
            (Event::Done, _) => Some(NoticeKind::TransferAdded(title)),
            (Event::Step(_) | Event::Stopped(Stopped::Closed), _) => None,
            // It came too late.
            _ if !ran => None,
            (_, Some(Hold::Needs(_))) => Some(NoticeKind::TransferNeedsPlayer(title)),
            (_, Some(Hold::Failed(_))) if moves => Some(NoticeKind::MoveFailed(title)),
            (_, Some(Hold::Failed(_))) => Some(NoticeKind::TransferFailed(title)),
            (_, Some(Hold::Paused) | None) => None,
        });
        if let Some(notice) = notice {
            self.tell_of_transfer(id, notice);
        }
        if event == Event::Done {
            self.app_updates.changed();
            effects.push(Effect::ReadFreeSpace);
            effects.extend(self.measure_shown_engine());
            effects.extend(self.measure_storage());
        }
        effects
    }

    /// How fast a transfer that copies goes.
    pub fn transfer_speed(&self, id: TransferId) -> Option<&Speed> {
        let copies = self.transfers.get(id)?.phase == Phase::Copying;
        let run = self.transfer_runs.get(&id).filter(|_| copies)?;
        Some(&run.speed)
    }

    /// The seconds that a transfer still takes; none until its speed is steady.
    pub fn transfer_remaining(&self, id: TransferId) -> Option<u64> {
        let transfer = &self.transfers.get(id)?.transfer;
        let left = transfer.size.saturating_sub(transfer.progress.received);
        self.transfer_speed(id)?.remaining_seconds(left)
    }

    /// When the page that shows has to tell that nothing comes any more.
    pub(super) fn late_download_ms(&self) -> Option<u64> {
        if !self.downloads_seen() {
            return None;
        }
        let import = self.import.copying().map(|copying| copying.speed());
        let transfers = (self.transfers.entries().iter())
            .filter_map(|entry| self.transfer_speed(entry.transfer.id));
        import
            .into_iter()
            .chain(transfers)
            .filter_map(Speed::late_ms)
            .chain(self.late_home_transfer_ms())
            .min()
    }

    /// Follows the downloads that tell nothing, on the page that shows them.
    pub(super) fn follow_late_downloads(&mut self) {
        if self.late_download_ms().is_none_or(|at| self.now_ms < at) {
            return;
        }
        self.import.follow_late_copy(self.now_ms);
        self.follow_late_home_transfers();
        for entry in self.transfers.entries() {
            if let Some(run) = self.transfer_runs.get_mut(&entry.transfer.id)
                && entry.phase == Phase::Copying
            {
                run.speed
                    .follow_late(self.now_ms, entry.transfer.progress.received);
            }
        }
    }

    /// Changes the transfers, which the list then follows.
    pub(super) fn change_transfers(
        &mut self,
        change: impl FnOnce(&mut Transfers) -> Vec<Order>,
    ) -> Vec<Effect> {
        let before = self.listed_if_open();
        let in_row = self.recent().slot(self.home.recent_focus);
        let orders = change(&mut self.transfers);
        self.follow_in_row(in_row);
        self.follow_list(&before);
        for order in &orders {
            match *order {
                Order::Start(id) | Order::Open(id) => {
                    let resumed = self
                        .transfers
                        .get(id)
                        .filter(|entry| entry.transfer.resumable);
                    let received = resumed.map_or(0, |entry| entry.transfer.progress.received);
                    let run = Run {
                        id: self.next_run,
                        speed: Speed::new(self.now_ms, received),
                    };
                    self.next_run = self.next_run.next();
                    self.transfer_runs.insert(id, run);
                }
                Order::Interrupt(id) => {
                    self.transfer_runs.remove(&id);
                }
                Order::Remove(id) => {
                    self.transfer_runs.remove(&id);
                    self.refused_files.remove(&id);
                    // It hid what its list has since.
                    self.app_updates.changed();
                }
                Order::Record(_) | Order::PutFirst(_) => {}
            }
        }
        orders.into_iter().map(Effect::Transfer).collect()
    }

    /// The entries that the page has, under what it opened too; none while it is closed.
    pub(super) fn listed_if_open(&self) -> Vec<Listed> {
        if self.add.is_some_and(|add| add.list.is_some()) {
            self.listed()
        } else {
            Vec::new()
        }
    }

    /// What was `listed` changed: focus stays on what is still there, or goes to
    /// the next entry, or else to the previous one, and from a transfer to a
    /// finished game only when nothing else is left. What is open over an entry that ended closes.
    pub(super) fn follow_list(&mut self, listed: &[Listed]) {
        let Some(list) = self.add.and_then(|add| add.list) else {
            return;
        };
        let now = self.listed();
        let at = listed.iter().position(|&entry| Some(entry) == list.focus);
        let (before, after) = listed.split_at(at.unwrap_or(0));
        let is_finished = |entry: &Listed| matches!(entry, Listed::Finished(_));
        let from_finished = list.focus.as_ref().is_some_and(is_finished);
        let focus = (after.iter().chain(before.iter().rev()))
            .filter(|entry| from_finished || !is_finished(entry))
            .find(|entry| now.contains(entry))
            .or(now.first())
            .copied();
        if focus != list.focus {
            self.dismiss_transfer_dialog();
        }
        self.set_list(Some(List {
            focus,
            options: list.options.filter(|_| focus == list.focus),
            ..list
        }));
        self.settle_transfer_options();
    }

    /// The options of a transfer lose what can no longer be done: focus goes to the first of
    /// the others, and the dialog closes with what it asks about.
    pub(super) fn settle_transfer_options(&mut self) {
        let Some(list) = self.add.and_then(|add| add.list) else {
            return;
        };
        let actions = (list.focus).map_or_else(Vec::new, |focus| self.listed_actions(focus));
        let asked = match self.transfer_dialog().map(|dialog| dialog.confirm) {
            Some(Confirm::RemoveTransfer) => Some(TransferAction::Remove),
            Some(Confirm::OpenInstaller) => Some(TransferAction::Open),
            _ => None,
        };
        if asked.is_some_and(|asked| !actions.contains(&asked)) {
            self.dismiss_transfer_dialog();
        }
        let options = list.options.and_then(|option| {
            let kept = actions.iter().find(|&&action| action == option);
            kept.or(actions.first()).copied()
        });
        self.set_list(Some(List { options, ..list }));
    }

    /// The dialog of the page, under quick access or not.
    fn transfer_dialog(&self) -> Option<Dialog> {
        match self.screen {
            Screen::Add { dialog }
            | Screen::QuickAccess {
                over: MenuOver::Add { dialog },
                ..
            } => dialog,
            _ => None,
        }
    }

    /// The transfer that the dialog of the page is about.
    pub fn transfer_asked_about(&self) -> Option<Listed> {
        self.transfer_dialog()?;
        self.listed_focus()
    }

    /// Closes the dialog of the page, under quick access or not.
    fn dismiss_transfer_dialog(&mut self) {
        if let Screen::Add { dialog }
        | Screen::QuickAccess {
            over: MenuOver::Add { dialog },
            ..
        } = &mut self.screen
        {
            *dialog = None;
        }
    }

    pub(super) fn close_transfer_options(&mut self) {
        if let Some(Add {
            list: Some(list), ..
        }) = &mut self.add
        {
            list.options = None;
        }
    }

    fn set_list(&mut self, list: Option<List>) {
        if let Some(add) = &mut self.add {
            add.list = list;
        }
    }
}

impl Add {
    /// Whether the options of a transfer are open.
    pub(super) fn options_open(self) -> bool {
        self.list.is_some_and(|list| list.options.is_some())
    }
}

impl Group {
    fn of_home(transfer: &HomeTransfer) -> Self {
        match transfer.state {
            HomeTransferState::Failed(_) => Self::NeedsPlayer,
            HomeTransferState::Queued | HomeTransferState::WaitingForDevice => Self::Next,
            HomeTransferState::Copying | HomeTransferState::Installing => Self::Current,
        }
    }

    fn of(entry: &Entry) -> Self {
        match (entry.transfer.hold, entry.phase) {
            // What held an installer back stays until its game is on the console.
            (_, Phase::Open | Phase::Installing) => Self::Current,
            (Some(Hold::Needs(_) | Hold::Failed(_)), _) => Self::NeedsPlayer,
            (Some(Hold::Paused), _) | (None, Phase::Waiting | Phase::WaitingForOrigin) => {
                Self::Next
            }
            (None, Phase::Copying) => Self::Current,
        }
    }
}

/// What takes the focus of `focused` in the list that follows `before`: itself, or if it went,
/// the next one that is left, then the one before.
pub(super) fn neighbour<T: Copy + PartialEq>(before: &[T], after: &[T], focused: T) -> Option<T> {
    let place = before.iter().position(|&one| one == focused)?;
    let (earlier, later) = before.split_at(place);
    let mut nearest = later.iter().chain(earlier.iter().rev()).copied();
    nearest.find(|one| after.contains(one))
}

fn actions_from_home(transfer: &HomeTransfer) -> &'static [TransferAction] {
    match transfer.state {
        HomeTransferState::Failed(HomeTransferFailure::NoRoom) => &[
            TransferAction::FreeSpace,
            TransferAction::GoOn,
            TransferAction::Remove,
        ],
        HomeTransferState::Failed(_) => &[TransferAction::GoOn, TransferAction::Remove],
        _ => &[TransferAction::Remove],
    }
}

/// The next one down or up a list.
pub(super) fn vertical<T: Copy + PartialEq>(
    list: &[T],
    focused: T,
    direction: Direction,
) -> Option<T> {
    matches!(direction, Direction::Up | Direction::Down)
        .then(|| step_in(list, Some(focused), direction))
        .flatten()
}
