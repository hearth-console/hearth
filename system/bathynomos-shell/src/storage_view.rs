//! The part of the view that shows what fills the console's storage
//! (`docs/design/content.md`, "Storage").

use bathynomos_library::Save;
use cxx_qt_lib::{QList, QString, QVariant};

use crate::bridge::controller::ffi;
use crate::controller::{
    ProfileView, QVariantMap, ShellController, byte_list, bytes, index, list, map, maps, system,
};
use crate::state::{Room, Shell};

#[derive(Clone, PartialEq)]
pub struct StorageView {
    /// The largest first.
    games: Vec<i32>,
    /// The games, of the console or of a drive, that nothing on the console runs.
    unrun: Vec<i32>,
    /// What each takes, in bytes, as for the other sizes.
    games_sizes: Vec<u64>,
    /// None until the storage is measured.
    usage: Option<UsageView>,
    /// What the saves carried for the other devices take.
    carried: u64,
    /// The consoles whose system software the player brought, and what it takes.
    system_software: Vec<i32>,
    system_software_size: u64,
    room: ffi::StorageRoom,
    /// The saves of the games that are not on the console.
    kept_saves: Vec<SaveView>,
    /// The one that a dialog asks to delete.
    asked: Option<SaveView>,
    /// Whether that one may go from the other devices too.
    asked_is_shared: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct UsageView {
    saves: u64,
    other: u64,
    free: u64,
    total: u64,
}

#[derive(Clone, PartialEq)]
struct SaveView {
    /// Empty when the title of the game is lost.
    title: String,
    size: u64,
    /// The player who made it.
    profile: Option<ProfileView>,
}

impl StorageView {
    pub fn of(shell: &Shell) -> Self {
        let games = shell.storage_games();
        Self {
            games_sizes: games.iter().map(|&game| shell.size_taken(game)).collect(),
            games: games.into_iter().map(index).collect(),
            unrun: shell
                .library()
                .kept()
                .into_iter()
                .filter(|&game| shell.library().row(game).is_none())
                .map(index)
                .collect(),
            usage: shell.storage_usage().map(|usage| {
                let saves = usage.saves.iter().map(|save| save.size).sum();
                UsageView {
                    saves,
                    other: shell.storage_other(),
                    free: shell.storage_free(),
                    total: usage.total,
                }
            }),
            carried: shell.carried_saves(),
            system_software: (shell.system_software().iter())
                .map(|software| system(software.system).repr)
                .collect(),
            system_software_size: shell.system_software_size(),
            room: match shell.storage_room() {
                Room::Enough => ffi::StorageRoom::EnoughRoom,
                Room::AlmostFull => ffi::StorageRoom::AlmostFull,
                Room::Full => ffi::StorageRoom::FullStorage,
            },
            kept_saves: shell
                .kept_saves()
                .iter()
                .map(|save| SaveView::of(save, shell))
                .collect(),
            asked: shell.save_asked().map(|save| SaveView::of(save, shell)),
            asked_is_shared: shell.asked_save_is_shared(),
        }
    }

    /// As it follows `before`: the dialogs about a save and about the system software keep what
    /// they say while they fade out.
    pub fn after(mut self, before: &Self) -> Self {
        if self.asked.is_none() {
            self.asked.clone_from(&before.asked);
            self.asked_is_shared = before.asked_is_shared;
        }
        if self.system_software.is_empty() {
            self.system_software.clone_from(&before.system_software);
        }
        self
    }

    fn size(&self, part: impl Fn(&UsageView) -> u64) -> f64 {
        self.usage.as_ref().map_or(-1.0, |usage| bytes(part(usage)))
    }
}

impl SaveView {
    fn of(save: &Save, shell: &Shell) -> Self {
        Self {
            title: save.title.clone().unwrap_or_default(),
            size: save.size,
            profile: shell
                .profiles()
                .listed()
                .find(|profile| profile.id == save.profile)
                .map(ProfileView::of),
        }
    }

    fn entries(&self) -> [(&'static str, QVariant); 3] {
        let profile = self.profile.as_ref().map(ProfileView::to_map);
        [
            ("title", QVariant::from(&QString::from(self.title.as_str()))),
            ("size", QVariant::from(&bytes(self.size))),
            ("profile", QVariant::from(&profile.unwrap_or_default())),
        ]
    }
}

impl ShellController {
    pub(crate) fn storage_games_sizes(&self) -> QList<f64> {
        byte_list(&self.storage_view().games_sizes)
    }

    pub(crate) fn storage_games(&self) -> QList<i32> {
        list(self.storage_view().games.iter().copied())
    }

    pub(crate) fn unrun_games(&self) -> QList<i32> {
        list(self.storage_view().unrun.iter().copied())
    }

    pub(crate) fn storage_saves(&self) -> f64 {
        self.storage_view().size(|usage| usage.saves)
    }

    pub(crate) fn storage_other(&self) -> f64 {
        self.storage_view().size(|usage| usage.other)
    }

    pub(crate) fn storage_carried(&self) -> f64 {
        bytes(self.storage_view().carried)
    }

    pub(crate) fn system_software(&self) -> QList<i32> {
        list(self.storage_view().system_software.iter().copied())
    }

    pub(crate) fn system_software_bytes(&self) -> f64 {
        bytes(self.storage_view().system_software_size)
    }

    pub(crate) fn storage_free(&self) -> f64 {
        self.storage_view().size(|usage| usage.free)
    }

    pub(crate) fn storage_total(&self) -> f64 {
        self.storage_view().size(|usage| usage.total)
    }

    pub(crate) fn storage_room(&self) -> ffi::StorageRoom {
        self.storage_view().room
    }

    pub(crate) fn kept_saves(&self) -> QList<QVariant> {
        maps(self.storage_view().kept_saves.iter().map(SaveView::entries))
    }

    pub(crate) fn asked_save(&self) -> QVariantMap {
        let asked = self.storage_view().asked.as_ref();
        asked.map(|save| map(save.entries())).unwrap_or_default()
    }

    pub(crate) fn asked_save_is_shared(&self) -> bool {
        self.storage_view().asked_is_shared
    }
}
