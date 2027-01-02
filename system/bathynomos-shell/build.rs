//! Builds the Qt side of the shell: the cxx and cxx-qt bridges, the C++
//! host, the `bathynomos_shell_v1` client generated from the protocol XML, and
//! the `BathynomOS.Shell` QML module.
//!
//! ICU, which formats the time and date and knows the time zones, is found
//! through pkg-config.

use std::error::Error;
use std::path::Path;

use bathynomos_qt_build::Qt;
use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

const PROTOCOLS: [&str; 4] = [
    "../../protocols/wayland/bathynomos-shell-v1.xml",
    "protocols/ext-idle-notify-v1.xml",
    "protocols/input-method-unstable-v2.xml",
    "protocols/virtual-keyboard-unstable-v1.xml",
];

/// The `BathynomOS.Shell` QML module.
const QML_FILES: [&str; 179] = [
    "qml/BathynomOS/Shell/ShellWindow.qml",
    "qml/BathynomOS/Shell/WindowContent.qml",
    "qml/BathynomOS/Shell/HomeScreen.qml",
    "qml/BathynomOS/Shell/InstallerView.qml",
    "qml/BathynomOS/Shell/InstallDialog.qml",
    "qml/BathynomOS/Shell/FirstFinger.qml",
    "qml/BathynomOS/Shell/QuickAccess.qml",
    "qml/BathynomOS/Shell/GameAdditions.qml",
    "qml/BathynomOS/Shell/GoBackDialog.qml",
    "qml/BathynomOS/Shell/DeletePreviousDialog.qml",
    "qml/BathynomOS/Shell/AlbumView.qml",
    "qml/BathynomOS/Shell/AlbumOptions.qml",
    "qml/BathynomOS/Shell/PlayerTemplate.qml",
    "qml/BathynomOS/Shell/AlbumPlayer.qml",
    "qml/BathynomOS/Shell/DeletePicturesDialog.qml",
    "qml/BathynomOS/Shell/CopyDriveDialog.qml",
    "qml/BathynomOS/Shell/CopyPicturesDialog.qml",
    "qml/BathynomOS/Shell/PanelGameHeader.qml",
    "qml/BathynomOS/Shell/NoticeLayer.qml",
    "qml/BathynomOS/Shell/Notice.qml",
    "qml/BathynomOS/Shell/SleepEye.qml",
    "qml/BathynomOS/Shell/NoController.qml",
    "qml/BathynomOS/Shell/Companion.qml",
    "qml/BathynomOS/Shell/RecentView.qml",
    "qml/BathynomOS/Shell/JumpLetter.qml",
    "qml/BathynomOS/Shell/LibraryView.qml",
    "qml/BathynomOS/Shell/FocusedTitle.qml",
    "qml/BathynomOS/Shell/TitleWords.qml",
    "qml/BathynomOS/Shell/NameInText.qml",
    "qml/BathynomOS/Shell/GameActions.qml",
    "qml/BathynomOS/Shell/GamePage.qml",
    "qml/BathynomOS/Shell/EarlierSaves.qml",
    "qml/BathynomOS/Shell/ItemPage.qml",
    "qml/BathynomOS/Shell/AchievementsPage.qml",
    "qml/BathynomOS/Shell/AllAchievements.qml",
    "qml/BathynomOS/Shell/LatestUnlocks.qml",
    "qml/BathynomOS/Shell/ProgressLines.qml",
    "qml/BathynomOS/Shell/EvenList.qml",
    "qml/BathynomOS/Shell/AchievementPicture.qml",
    "qml/BathynomOS/Shell/LaunchCover.qml",
    "qml/BathynomOS/Shell/QuickAccessRow.qml",
    "qml/BathynomOS/Shell/QuickAccessSheet.qml",
    "qml/BathynomOS/Shell/SettingsView.qml",
    "qml/BathynomOS/Shell/SettingsPreview.qml",
    "qml/BathynomOS/Shell/Backdrop.qml",
    "qml/BathynomOS/Shell/ThemeFade.qml",
    "qml/BathynomOS/Shell/ThemePreview.qml",
    "qml/BathynomOS/Shell/PicturePreview.qml",
    "qml/BathynomOS/Shell/KeyboardPreview.qml",
    "qml/BathynomOS/Shell/AboutPage.qml",
    "qml/BathynomOS/Shell/TextPage.qml",
    "qml/BathynomOS/Shell/ScrollFade.qml",
    "qml/BathynomOS/Shell/LicencePages.qml",
    "qml/BathynomOS/Shell/FactoryResetStage.qml",
    "qml/BathynomOS/Shell/FirstBootView.qml",
    "qml/BathynomOS/Shell/TimeZonePages.qml",
    "qml/BathynomOS/Shell/ClockRow.qml",
    "qml/BathynomOS/Shell/DateRow.qml",
    "qml/BathynomOS/Shell/TimeRow.qml",
    "qml/BathynomOS/Shell/AddView.qml",
    "qml/BathynomOS/Shell/CataloguesView.qml",
    "qml/BathynomOS/Shell/EntryList.qml",
    "qml/BathynomOS/Shell/AskingCatalogueDialog.qml",
    "qml/BathynomOS/Shell/AddCatalogueDialog.qml",
    "qml/BathynomOS/Shell/NoCatalogueDialog.qml",
    "qml/BathynomOS/Shell/CatalogueRefusedDialog.qml",
    "qml/BathynomOS/Shell/RemoveCatalogueDialog.qml",
    "qml/BathynomOS/Shell/DownloadDetails.qml",
    "qml/BathynomOS/Shell/DownloadRow.qml",
    "qml/BathynomOS/Shell/DownloadsView.qml",
    "qml/BathynomOS/Shell/SpeedGraph.qml",
    "qml/BathynomOS/Shell/ChooseSaveDialog.qml",
    "qml/BathynomOS/Shell/WentFurtherDialog.qml",
    "qml/BathynomOS/Shell/ReturnToSaveDialog.qml",
    "qml/BathynomOS/Shell/SendGameDialog.qml",
    "qml/BathynomOS/Shell/TakeGameDialog.qml",
    "qml/BathynomOS/Shell/TileGrid.qml",
    "qml/BathynomOS/Shell/TileMark.qml",
    "qml/BathynomOS/Shell/TileStrip.qml",
    "qml/BathynomOS/Shell/SortingHint.qml",
    "qml/BathynomOS/Shell/ElsewhereView.qml",
    "qml/BathynomOS/Shell/ElsewhereTile.qml",
    "qml/BathynomOS/Shell/ElsewherePage.qml",
    "qml/BathynomOS/Shell/ChooseVersionDialog.qml",
    "qml/BathynomOS/Shell/ImportView.qml",
    "qml/BathynomOS/Shell/ImportChoice.qml",
    "qml/BathynomOS/Shell/ImportHelp.qml",
    "qml/BathynomOS/Shell/DestinationPage.qml",
    "qml/BathynomOS/Shell/RecipePage.qml",
    "qml/BathynomOS/Shell/ReplaceProgramDialog.qml",
    "qml/BathynomOS/Shell/StopImportDialog.qml",
    "qml/BathynomOS/Shell/OptionsPanel.qml",
    "qml/BathynomOS/Shell/SidePanel.qml",
    "qml/BathynomOS/Shell/SortingPanel.qml",
    "qml/BathynomOS/Shell/PanelHeader.qml",
    "qml/BathynomOS/Shell/OpenInstallerDialog.qml",
    "qml/BathynomOS/Shell/PanelTransferHeader.qml",
    "qml/BathynomOS/Shell/RemoveTransferDialog.qml",
    "qml/BathynomOS/Shell/TransferOptions.qml",
    "qml/BathynomOS/Shell/UpdateStage.qml",
    "qml/BathynomOS/Shell/ProfilesView.qml",
    "qml/BathynomOS/Shell/ProfileTiles.qml",
    "qml/BathynomOS/Shell/ProfilePage.qml",
    "qml/BathynomOS/Shell/ProfileSheet.qml",
    "qml/BathynomOS/Shell/AvatarGrid.qml",
    "qml/BathynomOS/Shell/RemoveGameDialog.qml",
    "qml/BathynomOS/Shell/DeleteSaveDialog.qml",
    "qml/BathynomOS/Shell/EngineDialog.qml",
    "qml/BathynomOS/Shell/EnginePages.qml",
    "qml/BathynomOS/Shell/StorageUsage.qml",
    "qml/BathynomOS/Shell/RemoveProfileDialog.qml",
    "qml/BathynomOS/Shell/EraseActivityDialog.qml",
    "qml/BathynomOS/Shell/StageTemplate.qml",
    "qml/BathynomOS/Shell/StepDots.qml",
    "qml/BathynomOS/Shell/ProgressBar.qml",
    "qml/BathynomOS/Shell/ScrollIndicator.qml",
    "qml/BathynomOS/Shell/DialogTemplate.qml",
    "qml/BathynomOS/Shell/DialogHeader.qml",
    "qml/BathynomOS/Shell/QuestionDialog.qml",
    "qml/BathynomOS/Shell/ConfirmDialog.qml",
    "qml/BathynomOS/Shell/ResetDialog.qml",
    "qml/BathynomOS/Shell/JoinDialog.qml",
    "qml/BathynomOS/Shell/JoinFailedDialog.qml",
    "qml/BathynomOS/Shell/ForgetNetworkDialog.qml",
    "qml/BathynomOS/Shell/NetworkPage.qml",
    "qml/BathynomOS/Shell/ControllerPage.qml",
    "qml/BathynomOS/Shell/ControllerTestPage.qml",
    "qml/BathynomOS/Shell/PlayerOrderStage.qml",
    "qml/BathynomOS/Shell/ForgetDeviceDialog.qml",
    "qml/BathynomOS/Shell/RowsPage.qml",
    "qml/BathynomOS/Shell/MyDevicesPages.qml",
    "qml/BathynomOS/Shell/AddDeviceStage.qml",
    "qml/BathynomOS/Shell/RemoveDeviceDialog.qml",
    "qml/BathynomOS/Shell/LeaveDevicesDialog.qml",
    "qml/BathynomOS/Shell/ForgetDriveDialog.qml",
    "qml/BathynomOS/Shell/PairingStage.qml",
    "qml/BathynomOS/Shell/CompareCodeDialog.qml",
    "qml/BathynomOS/Shell/TypeCodeDialog.qml",
    "qml/BathynomOS/Shell/CriticalBattery.qml",
    "qml/BathynomOS/Shell/PowerMenu.qml",
    "qml/BathynomOS/Shell/PrepareDriveDialog.qml",
    "qml/BathynomOS/Shell/TextEntryScreen.qml",
    "qml/BathynomOS/Shell/ProgramKeyboard.qml",
    "qml/BathynomOS/Shell/GameButtons.qml",
    "qml/BathynomOS/Shell/ButtonCallout.qml",
    "qml/BathynomOS/Shell/PrintedMark.qml",
    "qml/BathynomOS/Shell/CalloutLine.qml",
    "qml/BathynomOS/Shell/ControllerDrawing.qml",
    "qml/BathynomOS/Shell/ChooseButtonDialog.qml",
    "qml/BathynomOS/Shell/GameTile.qml",
    "qml/BathynomOS/Shell/GamePicture.qml",
    "qml/BathynomOS/Shell/LibraryTile.qml",
    "qml/BathynomOS/Shell/EmptySlot.qml",
    "qml/BathynomOS/Shell/ProfileButton.qml",
    "qml/BathynomOS/Shell/ProfileTile.qml",
    "qml/BathynomOS/Shell/Avatar.qml",
    "qml/BathynomOS/Shell/StatusBar.qml",
    "qml/BathynomOS/Shell/StatusGroup.qml",
    "qml/BathynomOS/Shell/BatteryLevel.qml",
    "qml/BathynomOS/Shell/Clock.qml",
    "qml/BathynomOS/Shell/ControllerStatus.qml",
    "qml/BathynomOS/Shell/DiscMenu.qml",
    "qml/BathynomOS/Shell/DisplayModeIcon.qml",
    "qml/BathynomOS/Shell/PlayerDot.qml",
    "qml/BathynomOS/Shell/ToneIcon.qml",
    "qml/BathynomOS/Shell/MenuRow.qml",
    "qml/BathynomOS/Shell/MenuRuler.qml",
    "qml/BathynomOS/Shell/LevelRow.qml",
    "qml/BathynomOS/Shell/LevelIndicator.qml",
    "qml/BathynomOS/Shell/LevelValue.qml",
    "qml/BathynomOS/Shell/LongLaunch.qml",
    "qml/BathynomOS/Shell/LostControllers.qml",
    "qml/BathynomOS/Shell/SystemDialog.qml",
    "qml/BathynomOS/Shell/ChoiceRow.qml",
    "qml/BathynomOS/Shell/CaptureTile.qml",
    "qml/BathynomOS/Shell/ChoiceList.qml",
    "qml/BathynomOS/Shell/ChoicePage.qml",
    "qml/BathynomOS/Shell/EditedRow.qml",
    "qml/BathynomOS/Shell/ButtonStack.qml",
];

fn main() -> Result<(), Box<dyn Error>> {
    let qt = Qt::find()?;
    let protocols = PROTOCOLS
        .into_iter()
        .map(|protocol| qt.wayland_client(Path::new(protocol)))
        .collect::<Result<Vec<_>, _>>()?;
    // Probed without its link flags, which follow Qt's below: a system
    // directory in ICU's flags must not take precedence over Qt's own.
    let icu = ["icu-i18n", "icu-uc"]
        .into_iter()
        .map(|library| {
            pkg_config::Config::new()
                .cargo_metadata(false)
                .probe(library)
        })
        .collect::<Result<Vec<_>, _>>()?;

    bathynomos_qt_build::compile_translations()?;
    bathynomos_qt_build::forget_types_of_last_build("BathynomOS.Shell")?;
    let module = QmlModule::new("BathynomOS.Shell")
        .depend("QtQuick")
        .depend("BathynomOS.Design")
        .depend("QtQuick.Shapes")
        .qml_file(QmlFile::from("qml/BathynomOS/Shell/Strings.qml").singleton(true))
        .qml_files(QML_FILES);
    let builder = CxxQtBuilder::new_qml_module(module)
        // Only the directory of the headers: cxx-qt-build watches it for changes, and
        // writes `.qmlls.ini` at the root, so the second build would start over.
        .crate_include_root(Some("cpp".to_owned()))
        .qt_module("Quick")
        .qt_module("WaylandClient")
        .files([
            "src/bridge/clock.rs",
            "src/bridge/input.rs",
            "src/bridge/language.rs",
            "src/bridge/controller.rs",
            "src/bridge/host.rs",
        ])
        .cpp_file("cpp/cover_provider.h")
        .cpp_file("cpp/cover_provider.cpp")
        .cpp_file("cpp/home_window.h")
        .cpp_file("cpp/home_window.cpp")
        .cpp_file("cpp/language.h")
        .cpp_file("cpp/language.cpp")
        .cpp_file("cpp/library_tab.h")
        .cpp_file("cpp/library_tab.cpp")
        .cpp_file("cpp/program_keyboard.h")
        .cpp_file("cpp/program_keyboard.cpp")
        .cpp_file("cpp/shell_host.h")
        .cpp_file("cpp/shell_host.cpp")
        .cpp_file("cpp/time_zone.h")
        .cpp_file("cpp/time_zone.cpp")
        .cpp_file("cpp/wall_clock.h")
        .cpp_file("cpp/wall_clock.cpp");
    // SAFETY: only source files and include directories are added; cxx-qt's own
    // settings are left as they are.
    #[allow(unsafe_code)]
    let builder = unsafe {
        builder.cc_builder(|cc| {
            // Not a `cpp_file`, which cxx-qt-build watches: this script writes the
            // files, so every build would run it again.
            for protocol in &protocols {
                cc.file(&protocol.source);
                cc.includes(&protocol.includes);
            }
            for library in &icu {
                cc.includes(&library.include_paths);
            }
        })
    };
    builder.build();
    for library in &icu {
        for path in &library.link_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
        for name in &library.libs {
            println!("cargo:rustc-link-lib={name}");
        }
    }

    println!("cargo:rerun-if-changed=qml");
    Ok(())
}
