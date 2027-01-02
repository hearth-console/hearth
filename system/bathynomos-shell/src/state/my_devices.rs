//! The page "My devices" of Settings: the consoles and the server that share with this one, and
//! the pages that add one, remove one and tell who a player is
//! (`docs/design/content.md`, "My devices").

use std::collections::BTreeSet;

use bathynomos_design::sounds::Sound;
use bathynomos_design::text_entry::{Charset, Kind, Limit, Request};
use bathynomos_games::ProfileId;

use super::add::{neighbour, vertical};
use super::settings::{Place, Section, SettingsRow, SettingsScreen};
use super::{
    Accepts, Act, Confirm, Effect, NoticeKind, Screen, Shell, Sleep, Subject, TextAnswer,
    TextSubject,
};
use crate::home_devices::{
    AddAs, Command, Device, DeviceId, DeviceKind, Digits, Found, FoundId, Friend, Home, MAX_NAME,
    News, NotAdded, Other, PlayerAnswer, PlaysOn, Report, UnknownPlayer,
};
use crate::profiles::Request as ProfileRequest;

/// The longest address that the player types: that of a device by its name.
const MAX_ADDRESS: usize = 253;

/// Where the focus is on the page or on those that it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DevicesPlace {
    List(DevicesRow),
    /// On the page of a device.
    Device(DeviceId, DeviceRow),
    /// On the page that asks which of the devices that this one had added stay.
    Removing(DeviceId, RemovalRow),
    /// On the stage that adds a device, in place of the whole screen; none while it only waits.
    Adding(Option<AddingChoice>),
    /// On the page that asks who a player is.
    Player(ProfileId, PlayerAnswer),
}

/// A row of the page, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DevicesRow {
    /// Opens the page that asks who this player is.
    Player(ProfileId),
    /// Opens the page of a device of the home.
    Device(DeviceId),
    Add,
    /// Opens that of a friend's console.
    Friend(DeviceId),
    /// Asks for the name of this console.
    Name,
    ShowGames,
    /// Shows while there is a device to leave.
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceRow {
    Name,
    /// Shows for a device that waits for the player to say whether it stays.
    Keep,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemovalRow {
    /// Whether this device stays.
    Stays(DeviceId),
    Remove,
}

/// How far the stage that adds a device is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AddingStep {
    Looking,
    /// With the one of this name, or the one at this address.
    Meeting(String),
    Compare(Digits, Other),
    /// The player at the other end has yet to compare.
    WaitingForOther(Other),
    /// The player says what it is added as.
    AskingKind(Other),
    Keeping(Other),
    /// What the other end presented itself as, once it did.
    Failed(NotAdded, Option<Other>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddingChoice {
    Found(FoundId),
    Address,
    DigitsDiffer,
    DigitsAreTheSame,
    As(AddAs),
    TryAgain,
}

#[derive(Debug, Clone)]
pub(super) struct Adding {
    step: AddingStep,
    found: Vec<Found>,
    /// The address typed last.
    typed: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct MyDevices {
    home: Home,
    /// Whether something keeps it, and told of it.
    is_known: bool,
    /// While the stage that adds a device is open.
    adding: Option<Adding>,
    /// Those that go with the device whose removal is asked.
    going: BTreeSet<DeviceId>,
}

/// What a device is to this console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Member,
    /// It waits for the player to say whether it stays.
    Undecided,
    Friend,
}

impl MyDevices {
    pub(super) fn is_known(&self) -> bool {
        self.is_known
    }
}

impl AddingStep {
    fn choices(&self, found: &[Found]) -> Vec<AddingChoice> {
        match self {
            Self::Looking => {
                let found = found.iter().map(|found| AddingChoice::Found(found.id));
                found.chain([AddingChoice::Address]).collect()
            }
            Self::Compare(..) => vec![AddingChoice::DigitsAreTheSame, AddingChoice::DigitsDiffer],
            Self::AskingKind(other) => {
                let friend = (other.kind == DeviceKind::Console).then_some(AddAs::Friend);
                [AddAs::Member]
                    .into_iter()
                    .chain(friend)
                    .map(AddingChoice::As)
                    .collect()
            }
            Self::Failed(..) => vec![AddingChoice::TryAgain],
            Self::Meeting(_) | Self::WaitingForOther(_) | Self::Keeping(_) => Vec::new(),
        }
    }

    fn other(&self) -> Option<&Other> {
        match self {
            Self::Compare(_, other)
            | Self::WaitingForOther(other)
            | Self::AskingKind(other)
            | Self::Keeping(other) => Some(other),
            Self::Failed(_, other) => other.as_ref(),
            Self::Looking | Self::Meeting(_) => None,
        }
    }

    /// Nobody says without looking that the digits are the same.
    fn first_choice(&self, found: &[Found]) -> Option<AddingChoice> {
        match self {
            Self::Compare(..) => Some(AddingChoice::DigitsDiffer),
            _ => self.choices(found).first().copied(),
        }
    }
}

impl Shell {
    pub fn home_devices(&self) -> &Home {
        &self.my_devices.home
    }

    /// Where the focus is on "My devices"; none while Settings shows something else.
    pub fn devices_place(&self) -> Option<DevicesPlace> {
        match self.settings_screen.place() {
            Place::MyDevices(place) if self.settings_open() => Some(place),
            _ => None,
        }
    }

    pub fn devices_rows(&self) -> Vec<DevicesRow> {
        let home = &self.my_devices.home;
        let players = home.players.iter();
        let devices = home.undecided.iter().chain(&home.devices);
        let friends = home.friends.iter();
        let leaves = !home.devices.is_empty();
        players
            .map(|unknown| DevicesRow::Player(unknown.player.id))
            .chain(devices.map(|device| DevicesRow::Device(device.id)))
            .chain([DevicesRow::Add])
            .chain(friends.map(|friend| DevicesRow::Friend(friend.id)))
            .chain([DevicesRow::Name, DevicesRow::ShowGames])
            .chain(leaves.then_some(DevicesRow::Leave))
            .collect()
    }

    /// The device `id` of the home, and whether it waits for the player.
    pub fn home_device(&self, id: DeviceId) -> Option<(&Device, Standing)> {
        let home = &self.my_devices.home;
        let is_it = |device: &&Device| device.id == id;
        let undecided = home.undecided.iter().find(is_it);
        undecided
            .map(|device| (device, Standing::Undecided))
            .or_else(|| {
                let member = home.devices.iter().find(is_it)?;
                Some((member, Standing::Member))
            })
    }

    pub fn friend(&self, id: DeviceId) -> Option<&Friend> {
        let mut friends = self.my_devices.home.friends.iter();
        friends.find(|friend| friend.id == id)
    }

    /// The rows of the page of a device, or of a friend's console.
    pub fn device_rows(&self, id: DeviceId) -> &'static [DeviceRow] {
        match self.home_device(id) {
            Some((_, Standing::Undecided)) => &[DeviceRow::Keep, DeviceRow::Remove],
            Some(_) => &[DeviceRow::Name, DeviceRow::Remove],
            None if self.friend(id).is_some() => &[DeviceRow::Remove],
            None => &[],
        }
    }

    /// The devices that `id` had added, or that one of those had, and whether each stays once it is removed.
    pub fn added_by(&self, id: DeviceId) -> Vec<(&Device, bool)> {
        let added = self.my_devices.home.devices.iter();
        added
            .filter(|device| device.depends_on.contains(&id))
            .map(|device| (device, !self.my_devices.going.contains(&device.id)))
            .collect()
    }

    fn removal_rows(&self, id: DeviceId) -> Vec<RemovalRow> {
        let added = self.added_by(id).into_iter();
        let stay = added.map(|(device, _)| RemovalRow::Stays(device.id));
        stay.chain([RemovalRow::Remove]).collect()
    }

    /// How far the stage that adds a device is, while it is open.
    pub fn adding_device(&self) -> Option<&AddingStep> {
        Some(&self.my_devices.adding.as_ref()?.step)
    }

    /// The devices found, by their names.
    pub fn devices_found(&self) -> &[Found] {
        let adding = self.my_devices.adding.as_ref();
        adding.map_or(&[], |adding| &adding.found)
    }

    /// What the player can choose on that stage.
    pub fn adding_choices(&self) -> Vec<AddingChoice> {
        let adding = self.my_devices.adding.as_ref();
        adding.map_or_else(Vec::new, |adding| adding.step.choices(&adding.found))
    }

    pub fn unknown_player(&self, id: ProfileId) -> Option<&UnknownPlayer> {
        let mut players = self.my_devices.home.players.iter();
        players.find(|unknown| unknown.player.id == id)
    }

    /// Who this player can be. A console that has all the profiles that it can keep gets no
    /// other one.
    pub fn player_answers(&self, unknown: &UnknownPlayer) -> Vec<PlayerAnswer> {
        let same = unknown
            .same_as
            .iter()
            .map(|one| PlayerAnswer::SameAs(one.id));
        let has_room = unknown.plays_on == PlaysOn::ThisConsole || self.profiles.add_tile();
        same.chain(has_room.then_some(PlayerAnswer::Add))
            .chain([PlayerAnswer::KeepApart])
            .collect()
    }

    fn show_devices(&mut self, place: DevicesPlace) {
        self.settings_screen.place = Place::MyDevices(place);
        self.stop_repeat();
    }

    pub(super) fn open_my_devices(&mut self) {
        let first = self.devices_rows().first().copied();
        self.show_devices(DevicesPlace::List(first.unwrap_or(DevicesRow::Add)));
    }

    /// Opens the page from another screen: going back leads to the rows of the network.
    pub(super) fn show_my_devices(&mut self) {
        self.settings_screen = SettingsScreen::default();
        self.settings_screen
            .show_row(Section::Network, SettingsRow::MyDevices);
        self.storage.forget();
        self.screen = Screen::SETTINGS;
        self.open_my_devices();
    }

    pub(super) fn my_devices_accepts(&self, place: DevicesPlace) -> Accepts {
        match place {
            DevicesPlace::Adding(None) => Accepts::Nothing,
            place => Accepts::MyDevices(place),
        }
    }

    pub(super) fn act_my_devices(
        &mut self,
        place: DevicesPlace,
        action: Act,
        repeat: bool,
    ) -> Vec<Effect> {
        match action {
            Act::Back => self.leave_devices_place(place),
            Act::Move(direction) => {
                let next = match place {
                    DevicesPlace::List(row) => {
                        vertical(&self.devices_rows(), row, direction).map(DevicesPlace::List)
                    }
                    DevicesPlace::Device(id, row) => vertical(self.device_rows(id), row, direction)
                        .map(|row| DevicesPlace::Device(id, row)),
                    DevicesPlace::Removing(id, row) => {
                        vertical(&self.removal_rows(id), row, direction)
                            .map(|row| DevicesPlace::Removing(id, row))
                    }
                    DevicesPlace::Adding(choice) => choice
                        .and_then(|choice| vertical(&self.adding_choices(), choice, direction))
                        .map(|choice| DevicesPlace::Adding(Some(choice))),
                    DevicesPlace::Player(id, answer) => self
                        .unknown_player(id)
                        .and_then(|unknown| {
                            vertical(&self.player_answers(unknown), answer, direction)
                        })
                        .map(|answer| DevicesPlace::Player(id, answer)),
                };
                match next {
                    Some(place) => {
                        self.settings_screen.place = Place::MyDevices(place);
                        Vec::new()
                    }
                    None => self.boundary(Some(direction), repeat),
                }
            }
            Act::Accept => match place {
                DevicesPlace::List(row) => self.act_devices_row(row),
                DevicesPlace::Device(id, row) => self.act_device_row(id, row),
                DevicesPlace::Removing(_, row) => self.act_removal_row(row),
                DevicesPlace::Adding(Some(choice)) => self.act_adding(choice),
                DevicesPlace::Adding(None) => Vec::new(),
                DevicesPlace::Player(id, answer) => self.answer_player(id, answer),
            },
        }
    }

    fn leave_devices_place(&mut self, place: DevicesPlace) -> Vec<Effect> {
        let row = match place {
            DevicesPlace::List(_) => {
                self.settings_screen.place = Place::Rows;
                self.stop_repeat();
                return Vec::new();
            }
            DevicesPlace::Device(id, _) if self.friend(id).is_some() => DevicesRow::Friend(id),
            DevicesPlace::Device(id, _) => DevicesRow::Device(id),
            DevicesPlace::Removing(id, _) => {
                self.show_devices(DevicesPlace::Device(id, DeviceRow::Remove));
                return Vec::new();
            }
            DevicesPlace::Adding(_) => match self.adding_device() {
                Some(AddingStep::Looking | AddingStep::Failed(..)) | None => DevicesRow::Add,
                Some(_) => return self.look_for_others_again(),
            },
            DevicesPlace::Player(id, _) => DevicesRow::Player(id),
        };
        self.show_devices(DevicesPlace::List(row));
        Vec::new()
    }

    fn act_devices_row(&mut self, row: DevicesRow) -> Vec<Effect> {
        match row {
            DevicesRow::Player(id) => {
                self.ask_who_plays_there(id);
                Vec::new()
            }
            DevicesRow::Device(id) | DevicesRow::Friend(id) => {
                if let Some(&row) = self.device_rows(id).first() {
                    self.show_devices(DevicesPlace::Device(id, row));
                }
                Vec::new()
            }
            DevicesRow::Add => {
                self.show_devices(DevicesPlace::Adding(Some(AddingChoice::Address)));
                Vec::new()
            }
            DevicesRow::Name => {
                let name = self.my_devices.home.name.clone();
                self.ask_device_name(TextSubject::ConsoleName, name, |_, name| {
                    let named = name.map(|name| Effect::HomeDevices(Command::Rename(name)));
                    named.into_iter().collect()
                });
                Vec::new()
            }
            DevicesRow::ShowGames => {
                let shows = &mut self.my_devices.home.shows_games;
                *shows = !*shows;
                vec![Effect::HomeDevices(Command::ShowGames(*shows))]
            }
            DevicesRow::Leave => {
                self.show_settings_dialog(Some(Confirm::LeaveDevices));
                Vec::new()
            }
        }
    }

    fn act_device_row(&mut self, id: DeviceId, row: DeviceRow) -> Vec<Effect> {
        match row {
            DeviceRow::Name => {
                let name = (self.home_device(id)).map(|(device, _)| device.name.clone());
                let name = name.unwrap_or_default();
                self.ask_device_name(TextSubject::DeviceName, name, |shell, name| {
                    match (shell.devices_place(), name) {
                        (Some(DevicesPlace::Device(id, _)), Some(name)) => {
                            vec![Effect::HomeDevices(Command::RenameDevice(id, name))]
                        }
                        _ => Vec::new(),
                    }
                });
                Vec::new()
            }
            DeviceRow::Keep => {
                self.show_devices(DevicesPlace::List(DevicesRow::Device(id)));
                vec![Effect::HomeDevices(Command::Decide {
                    device: id,
                    stays: true,
                })]
            }
            DeviceRow::Remove => {
                self.my_devices.going.clear();
                match self.removal_rows(id).first() {
                    Some(&first @ RemovalRow::Stays(_)) => {
                        self.show_devices(DevicesPlace::Removing(id, first));
                    }
                    _ => self.show_settings_dialog(Some(Confirm::RemoveDevice)),
                }
                Vec::new()
            }
        }
    }

    fn act_removal_row(&mut self, row: RemovalRow) -> Vec<Effect> {
        match row {
            RemovalRow::Stays(added) => {
                let going = &mut self.my_devices.going;
                if !going.remove(&added) {
                    going.insert(added);
                }
            }
            RemovalRow::Remove => self.show_settings_dialog(Some(Confirm::RemoveDevice)),
        }
        Vec::new()
    }

    /// The device whose removal a dialog asks, whether a menu is over it or not.
    pub fn device_leaving(&self) -> Option<DeviceId> {
        self.settings_dialog()
            .filter(|&confirm| confirm == Confirm::RemoveDevice)?;
        self.device_of_page()
    }

    fn device_of_page(&self) -> Option<DeviceId> {
        match self.devices_place()? {
            DevicesPlace::Device(id, _) | DevicesPlace::Removing(id, _) => Some(id),
            _ => None,
        }
    }

    pub(super) fn remove_home_device(&mut self) -> Vec<Effect> {
        let leaving = self.device_of_page();
        self.show_settings_dialog(None);
        let Some(device) = leaving else {
            return Vec::new();
        };
        let standing = self.home_device(device).map(|(_, standing)| standing);
        let command = match standing {
            Some(Standing::Undecided) => Command::Decide {
                device,
                stays: false,
            },
            Some(_) => Command::Remove {
                device,
                with: std::mem::take(&mut self.my_devices.going)
                    .into_iter()
                    .collect(),
            },
            None => Command::ForgetFriend(device),
        };
        // Its row goes with the new list.
        let row = match standing {
            Some(_) => DevicesRow::Device(device),
            None => DevicesRow::Friend(device),
        };
        self.show_devices(DevicesPlace::List(row));
        vec![Effect::HomeDevices(command)]
    }

    pub(super) fn leave_devices(&mut self) -> Vec<Effect> {
        self.show_settings_dialog(None);
        self.show_devices(DevicesPlace::List(DevicesRow::Add));
        vec![Effect::HomeDevices(Command::Leave)]
    }

    fn ask_device_name(&mut self, subject: TextSubject, text: String, answer: TextAnswer) {
        let request = Request {
            text,
            kind: Kind::Name,
            min_chars: 1,
            max: Limit::Chars(MAX_NAME),
            charset: Charset::Any,
        };
        self.ask_text(subject, request, answer);
    }

    fn ask_who_plays_there(&mut self, id: ProfileId) {
        let unknown = self.unknown_player(id);
        let answers = unknown.map(|unknown| self.player_answers(unknown));
        if let Some(first) = answers.and_then(|answers| answers.first().copied()) {
            self.show_devices(DevicesPlace::Player(id, first));
        }
    }

    /// The next player that nobody recognised has the page, or the list shows again.
    fn answer_player(&mut self, id: ProfileId, answer: PlayerAnswer) -> Vec<Effect> {
        let players = &mut self.my_devices.home.players;
        let place = players.iter().position(|unknown| unknown.player.id == id);
        if let Some(place) = place {
            players.remove(place);
        }
        let next = place
            .and_then(|place| players.get(place))
            .or(players.last());
        let next = next.map(|unknown| unknown.player.id);
        match next {
            Some(next) => self.ask_who_plays_there(next),
            None => self.open_my_devices(),
        }
        vec![Effect::HomeDevices(Command::Match(id, answer))]
    }

    fn show_adding_step(&mut self, step: AddingStep) {
        let Some(adding) = &mut self.my_devices.adding else {
            return;
        };
        adding.step = step;
        let first = adding.step.first_choice(&adding.found);
        self.show_devices(DevicesPlace::Adding(first));
    }

    /// Ends what was begun with another device.
    fn look_for_others_again(&mut self) -> Vec<Effect> {
        if let Some(adding) = &mut self.my_devices.adding {
            adding.found.clear();
        }
        self.show_adding_step(AddingStep::Looking);
        vec![
            Effect::HomeDevices(Command::StopLooking),
            Effect::HomeDevices(Command::Look),
        ]
    }

    fn act_adding(&mut self, choice: AddingChoice) -> Vec<Effect> {
        let Some(adding) = &self.my_devices.adding else {
            return Vec::new();
        };
        match (choice, adding.step.clone()) {
            (AddingChoice::Found(id), _) => {
                let mut found = adding.found.iter();
                let Some(name) = found.find(|found| found.id == id).map(|it| it.name.clone())
                else {
                    return Vec::new();
                };
                self.show_adding_step(AddingStep::Meeting(name));
                vec![Effect::HomeDevices(Command::Meet(id))]
            }
            (AddingChoice::Address, _) => {
                let request = Request {
                    text: adding.typed.clone(),
                    kind: Kind::Address,
                    min_chars: 1,
                    max: Limit::Chars(MAX_ADDRESS),
                    charset: Charset::VisibleAscii,
                };
                self.ask_text(TextSubject::DeviceAddress, request, |shell, typed| {
                    typed.map_or_else(Vec::new, |typed| shell.meet_at(typed))
                });
                Vec::new()
            }
            (AddingChoice::DigitsAreTheSame, AddingStep::Compare(_, other)) => {
                self.show_adding_step(AddingStep::WaitingForOther(other));
                vec![Effect::HomeDevices(Command::Compared(true))]
            }
            (AddingChoice::DigitsDiffer, _) => {
                self.adding_failed(NotAdded::DigitsDiffer);
                vec![Effect::HomeDevices(Command::Compared(false))]
            }
            (AddingChoice::As(kind), AddingStep::AskingKind(other)) => {
                self.show_adding_step(AddingStep::Keeping(other));
                vec![Effect::HomeDevices(Command::Add(kind))]
            }
            (AddingChoice::TryAgain, _) => self.look_for_others_again(),
            (AddingChoice::DigitsAreTheSame | AddingChoice::As(_), _) => Vec::new(),
        }
    }

    fn meet_at(&mut self, address: String) -> Vec<Effect> {
        let Some(adding) = &mut self.my_devices.adding else {
            return Vec::new();
        };
        adding.typed.clone_from(&address);
        self.show_adding_step(AddingStep::Meeting(address.clone()));
        vec![Effect::HomeDevices(Command::MeetAt(address))]
    }

    fn adding_failed(&mut self, why: NotAdded) {
        let other = self.adding_device().and_then(AddingStep::other).cloned();
        self.show_adding_step(AddingStep::Failed(why, other));
        self.sound = Some(Sound::Error);
    }

    pub(super) fn devices_reported(&mut self, report: Report) -> Vec<Effect> {
        match report {
            Report::Home(home) => {
                let before = self.devices_rows();
                self.my_devices.home = *home;
                self.my_devices.is_known = true;
                self.settle_my_devices(&before);
                self.settle_elsewhere();
                self.settle_receivers();
                self.follow_add_rows();
            }
            Report::Found(found) => self.devices_are_found(found),
            Report::Compare(digits, other) => {
                if self.my_devices.adding.is_some() {
                    // The other end chose this console while an address was typed.
                    self.asked_text
                        .take_if(|asked| asked.subject == TextSubject::DeviceAddress);
                    self.show_adding_step(AddingStep::Compare(digits, other));
                }
            }
            Report::Agreed(other) => {
                if matches!(self.adding_device(), Some(AddingStep::WaitingForOther(_))) {
                    self.show_adding_step(AddingStep::AskingKind(other));
                }
            }
            // One failure is told once: the digits that differ are told as the player says so.
            Report::NotAdded(why) => match self.adding_device() {
                None | Some(AddingStep::Failed(..)) => {}
                Some(_) => self.adding_failed(why),
            },
            Report::Added(id) => self.device_added(id),
            Report::Save(player, game, state) => return self.save_reported(player, game, state),
            Report::LayoutsChanged => return vec![Effect::ReadLayouts],
            Report::PlayersChanged => return vec![Effect::Profile(ProfileRequest::ReadAgain)],
            Report::WentFurther(player, game, console) => self.went_further(player, game, console),
            Report::EarlierSaves(player, game, saves) => {
                self.earlier_saves_reported(player, game, saves);
            }
            Report::DeletedEverywhere(is_done) => return self.deleted_everywhere(is_done),
            Report::Carried(size) => return self.saves_are_carried(size),
            Report::Elsewhere(games) => self.elsewhere_reported(&games),
            Report::Transfers(transfers) => self.home_transfers_reported(transfers),
            Report::Proposed(games) => self.games_are_proposed(games),
            Report::Arrived(game) => {
                let (id, title) = (game.id, game.title.clone());
                let is_known = self.library.position(&id).is_some();
                let effects = self.add_game(*game);
                if is_known {
                    // It came another way, which told it.
                    return effects;
                }
                let subject =
                    (self.library.position(&id)).map_or(Subject::HomeDevices, Subject::Game);
                self.notify(NoticeKind::TransferAdded(title), subject);
                return effects;
            }
            Report::News(news) => {
                match news {
                    News::NotReturned(game) => self.save_not_returned(game),
                    News::NotChanged => self.forget_asked_games(),
                    _ => {}
                }
                let subject = match news {
                    News::DeviceAdded(id, _) | News::DeviceRemoved(id, _) => {
                        Subject::HomeDevice(id)
                    }
                    News::NoRoomForSave(game)
                    | News::NotReturned(game)
                    | News::NeedsNewerVersion(game)
                    | News::GameProposed(game, _)
                    | News::GameMadeReady(game, _)
                    | News::GameSent(game, _)
                    | News::GameNotTaken(game, ..)
                    | News::GameStays(game)
                    | News::GameNotSent(game, _) => match self.library.position(&game) {
                        Some(game) => Subject::Game(game),
                        None => return Vec::new(),
                    },
                    News::TakenOut(_) | News::NotChanged => Subject::HomeDevices,
                };
                self.notify(NoticeKind::HomeDevices(news), subject);
            }
        }
        Vec::new()
    }

    /// The players that nobody recognised yet come next.
    fn device_added(&mut self, id: DeviceId) {
        if self.my_devices.adding.is_none() {
            return;
        }
        let row = if self.friend(id).is_some() {
            DevicesRow::Friend(id)
        } else {
            DevicesRow::Device(id)
        };
        self.show_devices(DevicesPlace::List(row));
        let first = self.my_devices.home.players.first();
        if let Some(id) = first.map(|unknown| unknown.player.id) {
            self.ask_who_plays_there(id);
        }
    }

    /// The focus stays on its device, or goes to the one that took its place.
    fn devices_are_found(&mut self, found: Vec<Found>) {
        let Some(adding) = &mut self.my_devices.adding else {
            return;
        };
        let before = std::mem::replace(&mut adding.found, found);
        if adding.step != AddingStep::Looking {
            return;
        }
        let choices = adding.step.choices(&adding.found);
        let Place::MyDevices(DevicesPlace::Adding(Some(focus))) = self.settings_screen.place()
        else {
            return;
        };
        if before.is_empty() || !choices.contains(&focus) {
            let place = before
                .iter()
                .position(|one| AddingChoice::Found(one.id) == focus);
            let next = choices.get(place.unwrap_or(0)).or(choices.last()).copied();
            self.settings_screen.place = Place::MyDevices(DevicesPlace::Adding(next));
            self.swallow_settings_accept();
        }
    }

    /// What has the focus may have gone with the rows of `before`: its page closes, and the row
    /// next to its own has the focus.
    fn settle_my_devices(&mut self, before: &[DevicesRow]) {
        let Place::MyDevices(place) = self.settings_screen.place() else {
            return;
        };
        let rows = self.devices_rows();
        let of_device = |id| {
            let mut rows = [DevicesRow::Device(id), DevicesRow::Friend(id)].into_iter();
            rows.find(|row| before.contains(row))
        };
        let (is_there, opener) = match place {
            DevicesPlace::List(row) => (rows.contains(&row), Some(row)),
            DevicesPlace::Device(id, row) => (self.device_rows(id).contains(&row), of_device(id)),
            DevicesPlace::Removing(id, row) => {
                let is_there =
                    self.home_device(id).is_some() && self.removal_rows(id).contains(&row);
                (is_there, of_device(id))
            }
            DevicesPlace::Adding(_) => return,
            DevicesPlace::Player(id, answer) => {
                let is_there = (self.unknown_player(id))
                    .is_some_and(|unknown| self.player_answers(unknown).contains(&answer));
                (is_there, Some(DevicesRow::Player(id)))
            }
        };
        if is_there {
            return;
        }
        if self
            .settings_dialog()
            .is_some_and(|confirm| matches!(confirm, Confirm::RemoveDevice | Confirm::LeaveDevices))
        {
            self.show_settings_dialog(None);
        }
        self.asked_text
            .take_if(|asked| asked.subject == TextSubject::DeviceName);
        let next = opener.and_then(|opener| neighbour(before, &rows, opener));
        self.show_devices(DevicesPlace::List(next.unwrap_or(DevicesRow::Add)));
        self.swallow_settings_accept();
    }

    /// The console looks for others, and can be found, while the stage that adds one is open.
    pub(super) fn follow_my_devices(&mut self) -> Vec<Effect> {
        let place = self.settings_screen.place();
        let opens = matches!(place, Place::MyDevices(DevicesPlace::Adding(_)));
        let is_open = opens && self.settings_open() && self.sleep != Sleep::Asleep;
        match (is_open, self.my_devices.adding.is_some()) {
            (true, false) => {
                self.my_devices.adding = Some(Adding {
                    step: AddingStep::Looking,
                    found: Vec::new(),
                    typed: String::new(),
                });
                self.show_adding_step(AddingStep::Looking);
                vec![Effect::HomeDevices(Command::Look)]
            }
            (false, true) => {
                self.my_devices.adding = None;
                vec![Effect::HomeDevices(Command::StopLooking)]
            }
            _ => Vec::new(),
        }
    }
}
