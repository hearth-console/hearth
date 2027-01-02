//! The `ShellController` QObject, implemented in `crate::controller`.

use crate::controller::ShellControllerRust;

#[cxx_qt::bridge]
pub mod ffi {
    // SAFETY: Qt's own class, declared as cxx-qt requires for a base class.
    unsafe extern "C++Qt" {
        include!(<QtCore/QAbstractListModel>);
        #[qobject]
        type QAbstractListModel;
    }

    // SAFETY: types from cxx-qt-lib, declared with the headers that define
    // them.
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        type QList_f64 = cxx_qt_lib::QList<f64>;
        type QList_bool = cxx_qt_lib::QList<bool>;
        type QList_u32 = cxx_qt_lib::QList<u32>;
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    // SAFETY: the shared types of the input bridge, declared with its header.
    #[namespace = "bathynomos"]
    unsafe extern "C++" {
        include!("bathynomos-shell/src/bridge/input.cxx.h");
        type DisplayInfo = crate::bridge::input::DisplayInfo;
        type ShellAction = crate::bridge::input::ShellAction;
        type SystemKey = crate::bridge::input::SystemKey;
        type RawButton = crate::bridge::input::RawButton;
        type RawAxis = crate::bridge::input::RawAxis;
    }

    // SAFETY: a type of the text entry bridge, declared with its header.
    #[namespace = "Qt"]
    unsafe extern "C++" {
        include!("bathynomos-design/src/text_entry_bridge.cxxqt.h");
        type Key = bathynomos_design::text_entry::HardwareKey;
    }

    // SAFETY: the QObject of the text entry bridge, declared with its header.
    #[namespace = "bathynomos"]
    unsafe extern "C++" {
        include!("bathynomos-design/src/text_entry_bridge.cxxqt.h");
        type TextEntryView = bathynomos_design::text_entry::TextEntryView;
    }

    // SAFETY: an enum of the same header. cxx-qt puts those of a QObject in no
    // namespace.
    unsafe extern "C++" {
        include!("bathynomos-design/src/text_entry_bridge.cxxqt.h");
        type TouchPhase = bathynomos_design::text_entry::TouchPhase;
    }

    // SAFETY: the factory is defined in cpp/shell_host.cpp with this
    // signature; it only constructs the object.
    #[namespace = "bathynomos"]
    unsafe extern "C++" {
        include!("bathynomos-shell/controller_factory.h");
        #[rust_name = "new_shell_controller"]
        fn newShellController(setup: ShellSetup) -> UniquePtr<ShellController>;
    }

    // SAFETY: the enums of the bridge of bathynomos-design, declared with its header.
    #[namespace = "bathynomos::Controller"]
    unsafe extern "C++" {
        include!("bathynomos-design/src/bridge.cxxqt.h");
        type ButtonLabels = bathynomos_design::bridge::ButtonLabels;
        type Direction = bathynomos_design::bridge::Direction;
    }

    /// The state a new `ShellController` takes over.
    #[namespace = "bathynomos"]
    struct ShellSetup {
        state: Box<ShellControllerRust>,
    }

    // The view's enums, reached in QML as `Shell.<value>`; value names are
    // unique across them.
    #[qml_element]
    qnamespace!("bathynomos::Shell");

    /// What the primary output shows.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum Screen {
        Starting,
        Home,
        Launching,
        Playing,
        QuickAccess,
        ShuttingDown,
        SettingsScreen,
        FirstBoot,
        ImportScreen,
        InstallerScreen,
        ProfilesScreen,
        AddScreen,
        AchievementsScreen,
        AlbumScreen,
    }

    /// What the page of the album knows of its files.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum AlbumState {
        AlbumReading,
        /// The same, for long enough that a spinner shows.
        AlbumReadingSlowly,
        AlbumUnreadable,
        AlbumRead,
    }

    /// How far a copy of pictures is, or how it ended.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum AlbumCopyState {
        NoAlbumCopy,
        CopyRunning,
        /// The player asked to stop it.
        CopyStopping,
        CopyDone,
        CopyStopped,
        /// Something else reads the drive.
        CopyDriveBusy,
        CopyDriveReadOnly,
        CopyDriveFull,
        CopyDriveRemoved,
        CopyFailed,
    }

    /// A row of the page "Add".
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum AddRow {
        TransfersRow,
        UsbDriveRow,
        BathynomosAppsRow,
        AllMyGamesRow,
        CataloguesRow,
    }

    /// What becomes of a transfer.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum TransferState {
        TransferWaiting,
        TransferWaitingForNetwork,
        TransferCopying,
        TransferPaused,
        TransferInstalling,
        /// For the device that it comes from.
        TransferWaitingForDevice,
        /// What installs the game starts, to show its questions.
        TransferOpening,
        /// It waits behind home.
        TransferOpen,
        TransferNeedsFiles,
        TransferNeedsDrive,
        TransferNeedsGamesDrive,
        TransferDamaged,
        TransferTooLarge,
        TransferTooRecent,
        TransferDriveUnreadable,
        TransferNotDownloaded,
        TransferOutdated,
        TransferWithdrawn,
        TransferNotPrepared,
        /// No device has it any more.
        TransferGone,
        TransferNeedsAnswer,
        TransferNotInstalled,
        TransferDoesNotGoWith,
        TransferSameGames,
        /// The drive that has its installer is away.
        TransferNeedsInstaller,
        /// It is on the console.
        TransferFinished,
    }

    /// The part of the page of the downloads that an entry is in, in their order.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum TransferGroup {
        NeedsPlayerGroup,
        CurrentGroup,
        NextGroup,
        FinishedGroup,
    }

    /// An entry of the options of a transfer.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum TransferOption {
        ResumeTransfer,
        ContinueTransfer,
        RetryTransfer,
        AnswerTransfer,
        OpenTransfer,
        PauseTransfer,
        PutTransferFirst,
        PauseAllTransfers,
        ResumeAllTransfers,
        /// Opens the storage in Settings.
        FreeSpaceForTransfer,
        RemoveTransfer,
    }

    /// The round buttons of home: those of its system row, and the current
    /// profile's.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SystemButton {
        NoButton,
        AddButton,
        AchievementsButton,
        AlbumButton,
        SettingsButton,
        PowerButton,
        ProfileButton,
    }

    /// A list of elements that a finger can tap.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum TouchedList {
        CriticalButtons,
        PowerRows,
        DialogButtons,
        WhoPlaysProfiles,
        RecentRow,
        /// The round buttons: the profile's, then those of the system row.
        HomeButtons,
        LibraryTabs,
        LibraryGrid,
    }

    /// Where the focus is on the Profiles screen: on the row of profiles, on
    /// the page of one, or on the pictures, to change its own or to add a
    /// profile.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ProfilesPlace {
        AtProfiles,
        AtStart,
        AtProfilePage,
        AtProfilePicture,
        AtNewProfile,
    }

    /// The rows of a profile's page.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ProfileRow {
        ProfileNameRow,
        ProfilePictureRow,
        ShowAchievementsRow,
        AllAchievementsRow,
        SignInRow,
        SignOutRow,
        RecordActivityRow,
        EraseActivityRow,
        RemoveProfileRow,
    }

    /// Where the focus is on the Settings screen; on a page, its name.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SettingsPlace {
        AtNoRow,
        AtRows,
        AtNetwork,
        AtController,
        AtControllerTest,
        AtPlayerOrder,
        AtPairing,
        AtMyDevices,
        AtHomeDevice,
        AtRemovingDevice,
        AtAddingDevice,
        AtUnknownPlayer,
        AtStorageGames,
        AtKeptSaves,
        AtGamesDrive,
        AtEngines,
        AtAddEngine,
        AtEngine,
        AtEngineFiles,
        AtTheme,
        AtLanguage,
        AtPhysicalKeyboard,
        AtDateAndTime,
        AtUpdateStage,
        AtAbout,
        AtLegalNotices,
        AtLicences,
        AtLicenceText,
        AtFactoryReset,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SettingsSection {
        DisplaySection,
        SoundSection,
        ControllersSection,
        NetworkSection,
        StorageSection,
        RegionSection,
        SystemSection,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SettingsRow {
        ThemeRow,
        InterfaceSizeRow,
        ScreenOffRow,
        SleepAfterRow,
        SleepAfterOnTvRow,
        PictureRow,
        SurroundRow,
        FillScreenRow,
        DisplayModeRow,
        ConfirmButtonRow,
        ButtonsInGamesRow,
        VolumeSettingRow,
        InterfaceSoundsRow,
        PairHeadphonesRow,
        /// One for each of `headphones`.
        HeadphonesRow,
        VibrationRow,
        FoldedKeyboardRow,
        /// One for each of `unpaired_controllers`.
        ControllerRow,
        PlayerOrderRow,
        PairControllerRow,
        /// One for each of `devices`.
        DeviceRow,
        AirplaneModeRow,
        BluetoothRow,
        WiredRow,
        WifiRow,
        /// One for each of `networks`.
        NetworkRow,
        OtherNetworkRow,
        MyDevicesRow,
        StorageGamesRow,
        SavesRow,
        /// The saves of the games that are not on the console.
        KeptSavesRow,
        /// Those that this console carries for the others of the home.
        CarriedSavesRow,
        SystemDataRow,
        FreeSpaceRow,
        NewGamesPlaceRow,
        /// One for each of `games_drives`.
        GamesDriveRow,
        /// One for each of `disks`.
        DiskRow,
        LanguageRow,
        KeyboardLayoutRow,
        PhysicalKeyboardRow,
        ZoneRow,
        DateAndTimeRow,
        HourCycleRow,
        ReducedMotionRow,
        ChargeLimitRow,
        SystemUpdateRow,
        LookForUpdatesRow,
        AboutRow,
        DeveloperModeRow,
        EnginesRow,
        FactoryResetRow,
    }

    /// The rows of the page of a controller or of a paired device.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ControllerPageRow {
        TestButtonsRow,
        ForgetDeviceRow,
    }

    /// What a network is to the console.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum NetworkStanding {
        NewNetwork,
        /// Joined before, and in range.
        KnownNetwork,
        NetworkOutOfRange,
        ConnectingNetwork,
        ConnectedNetwork,
        /// The console is on it, but nothing the network sends comes through.
        SilentNetwork,
        /// It needs a user account, which the console cannot give.
        AccountNetwork,
        /// Its protection is too old for the console to join it.
        OutdatedNetwork,
    }

    /// What takes the place of an empty list of networks.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum NetworkSearch {
        NoSearch,
        SearchingNetworks,
        NoNetworkInRange,
    }

    /// Why a network could not be joined.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum JoinError {
        NoJoinError,
        JoinOutOfRange,
        /// No network has the name typed.
        NameNotFound,
        LessProtected,
        NoAddress,
        OtherJoinError,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum DeviceKind {
        GamepadDevice,
        KeyboardDevice,
        /// Headphones or a speaker.
        AudioDevice,
    }

    /// What a device found is while the console pairs one.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum FoundState {
        ReadyDevice,
        ConnectingDevice,
        /// It waits for the one that connects.
        WaitingDevice,
        FailedDevice,
    }

    /// What the line under the devices found says.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum PairingHint {
        SearchingDevices,
        /// Nothing is found after a while.
        NoDeviceFound,
        /// The device focused could not be paired.
        TryDeviceAgain,
        /// A switch of the device keeps Bluetooth off.
        BluetoothBlocked,
        CannotSearchDevices,
    }

    /// What the eye of the logo does around a sleep.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum EyePhase {
        EyeAway,
        EyeShuts,
        EyeShut,
        EyeOpens,
    }

    /// What the page of a drive for games offers.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum DriveAction {
        NoDriveAction,
        EjectDrive,
        ForgetDrive,
    }

    /// The room left on the console's storage.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum StorageRoom {
        EnoughRoom,
        AlmostFull,
        FullStorage,
    }

    /// How a display shows its picture (`lightRequested`).
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum DisplayLight {
        Lit,
        Dimmed,
        Off,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum InterfaceSize {
        StandardSize,
        LargeSize,
        LargerSize,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum Picture {
        SharpPicture,
        SoftPicture,
        OriginalPicture,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ButtonLayout {
        OriginalLayout,
        MatchingLabels,
    }

    /// What is printed on the keys of a physical keyboard.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum PhysicalKeyboard {
        /// Follows the arrangement of the on-screen keyboard.
        AutomaticKeyboard,
        EnglishUsKeyboard,
        EnglishUkKeyboard,
        FrenchKeyboard,
        FrenchBelgiumKeyboard,
        FrenchCanadaKeyboard,
        FrenchSwitzerlandKeyboard,
        GermanKeyboard,
        GermanSwitzerlandKeyboard,
        ItalianKeyboard,
        SpanishKeyboard,
        SpanishLatinAmericaKeyboard,
        PortugueseKeyboard,
        PortugueseBrazilKeyboard,
        SwedishKeyboard,
        NorwegianKeyboard,
        DanishKeyboard,
        FinnishKeyboard,
    }

    /// `bathynomos_shell_v1.confirm_choice`.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ConfirmChoice {
        FollowsController,
        AlwaysBottom,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum Surround {
        BlackBars,
        BlurredPicture,
    }

    /// The tabs of the library.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum LibraryTab {
        GamesTab,
        FavouritesTab,
        RecentlyAddedTab,
        TwoScreensTab,
        AppsTab,
    }

    /// The rows of the panel that sorts and filters the library.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SortingRow {
        LastPlayedRow,
        NameRow,
        PlayTimeRow,
        NeverPlayedRow,
        PlatformRow,
        ResetRow,
        AddedRow,
        SearchRow,
        HoldingDeviceRow,
    }

    /// The entries of quick access.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum MenuEntry {
        VolumeRow,
        ScreenRow,
        BrightnessRow,
        AirplaneEntry,
        LayoutRow,
        SwapScreens,
        KeyboardEntry,
        TakePicture,
        ChangeDisc,
        CloseGame,
        DownloadsEntry,
        SleepEntry,
        PowerEntry,
    }

    /// The entries of a game's page.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum GameOption {
        PlayOption,
        FavouriteOption,
        ButtonsOption,
        EarlierSavesOption,
        SendOption,
        MoveOption,
        AdditionsOption,
        CloseOption,
        RemoveOption,
        AchievementsOption,
    }

    /// The layout of the buttons of one game.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum GameLayout {
        ConsoleLayout,
        OriginalGameLayout,
        MatchingGameLayout,
        CustomGameLayout,
    }

    /// A button of the console a game was made for, by the mark on it.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum GameButtonMark {
        MarkOne,
        MarkTwo,
        MarkA,
        MarkB,
        MarkC,
        MarkX,
        MarkY,
        MarkZ,
        MarkL,
        MarkR,
        MarkPlus,
        MarkMinus,
        MarkShake,
        MarkShakeNunchuk,
        MarkMode,
        MarkPause,
        MarkCross,
        MarkCircle,
        MarkSquare,
        MarkTriangle,
        MarkL1,
        MarkR1,
        MarkL2,
        MarkR2,
        MarkL3,
        MarkR3,
        MarkSelect,
        MarkStart,
    }

    /// What a colour of the drawing of a controller stands for.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum DrawingTone {
        NoTone,
        WellTone,
        CapTone,
        BodyTone,
        EdgeTone,
        OutlineTone,
        SignTone,
    }

    /// The platform a game was made for.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum System {
        GameBoyAdvance,
        FirstGameBoy,
        GameBoyColor,
        Nes,
        SuperNes,
        MegaDrive,
        MasterSystem,
        GameGear,
        FirstPlayStation,
        NintendoDs,
        Nintendo3ds,
        PlayStationPortable,
        GameCube,
        Wii,
        Dreamcast,
        Pc,
        Native,
        /// One that BathynomOS does not know: an engine of the player's runs it.
        Declared,
    }

    /// The rows of the power menu.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum PowerRow {
        Sleep,
        Restart,
        PowerOff,
        HomeRow,
    }

    /// Which screens are on beside an external display.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum DisplayMode {
        /// There is no choice: no external display beside a panel of the
        /// console's own.
        NoChoice,
        ExternalScreen,
        ThisScreen,
        BothScreens,
    }

    /// How the two screens of a game share one display, with the values of
    /// `bathynomos_shell_v1.screen_layout`.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ScreenLayout {
        AutomaticLayout,
        SideBySide,
        Stacked,
        LargeAndSmall,
        OneScreen,
    }

    /// A confirm dialog, over the home window, the page of a game or quick
    /// access.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum Dialog {
        NoDialog,
        SwitchDialog,
        CloseDialog,
        RemoveGameDialog,
        GoBackDialog,
        DeletePreviousDialog,
        DeleteSaveDialog,
        ForgetDriveDialog,
        PrepareDriveDialog,
        /// A question about developer mode or an engine (`engineQuestion`).
        EngineDialog,
        StopImportDialog,
        ReplaceProgramDialog,
        RemoveTransferDialog,
        AskingCatalogueDialog,
        AddCatalogueDialog,
        NoCatalogueDialog,
        CatalogueRefusedDialog,
        RemoveCatalogueDialog,
        ChooseSaveDialog,
        WentFurtherDialog,
        SendGameDialog,
        TakeGameDialog,
        ReturnToSaveDialog,
        OpenInstallerDialog,
        DeletePicturesDialog,
        CopyPicturesDialog,
        SwitchProfileDialog,
        RemoveProfileDialog,
        EraseActivityDialog,
        EraseDialog,
        InstallDialog,
        ForgetNetworkDialog,
        JoiningDialog,
        JoinFailedDialog,
        ForgetDeviceDialog,
        RemoveDeviceDialog,
        LeaveDevicesDialog,
        CompareCodeDialog,
        TypeCodeDialog,
    }

    /// What the Import screen shows.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ImportStep {
        ImportNoDrive,
        ImportReading,
        ImportUnreadable,
        ImportNothingFound,
        ImportSeveralDrives,
        ImportChoose,
        ImportBathynomosApps,
        ImportCopy,
        ImportDone,
        ImportDriveRemoved,
        ImportStorageFull,
        ImportHelp,
        /// The page of a recipe.
        ImportRecipe,
        /// What can be supplied for one of its files.
        ImportRecipeFile,
        /// The games of the console that a game found may go into.
        ImportDestination,
    }

    /// What the console has of the program of a recipe.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ProgramStanding {
        NewProgram,
        /// It is in the list of transfers.
        ProgramUnderWay,
        /// The console has an older version.
        ProgramUpdate,
        ProgramOnConsole,
        /// BathynomOS's list has a newer version than the drive.
        ProgramOutdated,
        /// BathynomOS's list has it no more.
        ProgramWithdrawn,
    }

    /// What the console has of a program that a catalogue offers.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum OfferStanding {
        Offered,
        /// Its recipe is on its way.
        OfferOpening,
        /// It is in the list of transfers.
        OfferUnderWay,
        /// The console has an older version, from the same catalogue.
        OfferUpdate,
        OfferOnConsole,
    }

    /// A tab of "All my games".
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ElsewhereTab {
        SelectionTab,
        EveryGameTab,
        /// The games of the devices that answer.
        AvailableTab,
    }

    /// A row of its first tab.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ElsewhereRow {
        GamesToContinue,
        GamesNeverPlayed,
        GamesRecentlyAdded,
    }

    /// What A does with a game of another device.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ElsewhereStanding {
        GameAvailable,
        /// It comes once a device that has it is on.
        GameOnDeviceOff,
        GameComing,
        GameCannotRun,
        /// This version of BathynomOS does not know it.
        GameTooRecent,
    }

    /// A row of "My devices".
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum HomeRow {
        UnknownPlayerRow,
        HomeDeviceRow,
        AddHomeDeviceRow,
        FriendConsoleRow,
        ConsoleNameRow,
        ShowGamesRow,
        LeaveHomeRow,
    }

    /// A row of the page of a device of the home.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum HomeDeviceAction {
        NameHomeDevice,
        KeepHomeDevice,
        RemoveHomeDevice,
    }

    /// How far the stage that adds a device is.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum AddingDeviceStep {
        LookingForDevices,
        MeetingDevice,
        ComparingDigits,
        WaitingForOtherDevice,
        /// The player says what it is added as.
        AskingDeviceKind,
        KeepingDevice,
        DeviceNotAdded,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum AddingDeviceChoice {
        FoundDevice,
        TypeDeviceAddress,
        DigitsAreTheSame,
        DigitsDiffer,
        AddToHome,
        AddAsFriend,
        LookAgain,
    }

    /// Why a device was not added.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum AddingDeviceFailure {
        DeviceDigitsDiffer,
        DeviceRefused,
        /// Both are copies of the same console.
        DeviceIsThisConsole,
        DeviceLost,
        /// Nothing answers at the address typed.
        NoDeviceThere,
        DeviceInAnotherHome,
        /// The console could not keep it.
        DeviceNotKept,
    }

    /// Who a player that nobody recognised is.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum UnknownPlayerAnswer {
        SamePlayer,
        AddPlayer,
        KeepPlayerApart,
    }

    /// What the console knows of a catalogue.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum CatalogueStanding {
        CatalogueAnswered,
        /// Its server never answered, and waits for a network to be asked.
        CatalogueWaits,
        /// The same, while it is asked.
        CatalogueAsked,
        /// The same, once it was asked.
        CatalogueSilent,
        /// Its server has none.
        CatalogueNotFound,
        /// The console could not download it.
        CatalogueNotDownloaded,
        /// It needs a newer BathynomOS.
        CatalogueTooRecent,
        /// It passes itself off as BathynomOS's, and offers nothing.
        CatalogueNotBathynomos,
        /// The console lacks it: a connected drive has its address.
        CatalogueOnDrive,
    }

    /// Why no catalogue was found at an address.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum CatalogueFailure {
        NoCatalogueThere,
        CatalogueNotAnswering,
        /// The console could not download it.
        CatalogueNotBrought,
        ConsoleNotConnected,
        /// It passes itself off as BathynomOS's.
        CatalogueOfAnother,
        CatalogueForNewerBathynomos,
    }

    /// Who built a program, according to its recipe.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ProgramBuild {
        OfficialBuild,
        RebuiltBuild,
        ModifiedBuild,
    }

    /// Where a file that the player can supply is.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SupplyFrom {
        /// There is none.
        FromNowhere,
        /// The console has it since the program was installed.
        FromProgram,
        FromDrive,
        FromGame,
    }

    /// What a title that goes with a game says that it is.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum TitleKind {
        /// A game, or an addition that does not say.
        NoTitle,
        UpdateTitle,
        AddOnTitle,
    }

    /// Why a file was not imported.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ImportFailure {
        DamagedFile,
        NeedsNewerBathynomos,
        NotForThisConsole,
        NotRecognised,
        EncryptedGame,
        DoesNotGoWith,
        GameMissing,
        OlderUpdate,
        AfterAnother,
        GameOpen,
        ForWhichGame,
        NotInstalled,
        UnreadableFile,
        NoSpace,
        NotCopied,
    }

    /// Why an engine that the player installed cannot be used.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum EngineProblem {
        NoProblem,
        EngineNeedsNewerBathynomos,
        EngineTakesSameGames,
        EngineHasMistake,
    }

    /// What is known of the USB drives that may hold engines.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum EngineDrives {
        NoDrives,
        ReadingDrives,
        DrivesRead,
    }

    /// What `EngineDialog` asks.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum EngineQuestion {
        NoQuestion,
        TurnOnDeveloperMode,
        AddEngine,
        ReplaceEngine,
        StopEngine,
        StopFiles,
        RemoveEngine,
    }

    /// What the page that imports files for an engine shows.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum EngineFilesPage {
        NoDriveForFiles,
        DrivesForFiles,
        ReadingFolder,
        UnreadableFolder,
        FolderRead,
        /// Read, but it holds more than what shows.
        FolderCut,
    }

    /// Why the open game's last save failed.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum SaveError {
        NoSaveError,
        StorageFull,
        OtherSaveError,
    }

    /// What a notice says about its subject.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum NoticeKind {
        Crashed,
        DisplayLost,
        SaveFailed,
        SaveUnreadable,
        NoRoomToStart,
        /// The game could not save, for lack of room.
        NotSavedStorageFull,
        /// It could not save, for any other cause.
        NotSaved,
        ClosedUnsaved,
        CrashedUnsaved,
        CrashedUnwatched,
        ContentUnreadable,
        DisplayFailed,
        StartFailed,
        Unresponsive,
        CloseFailed,
        NotRemoved,
        NotWentBack,
        PreviousNotDeleted,
        SaveNotDeleted,
        DriveRemovedInGame,
        /// The game is on the drive named, which is not connected.
        ConnectDrive,
        DriveReady,
        DriveNotPrepared,
        DriveEjected,
        DriveNotEjected,
        DriveNotForgotten,
        ChargeLimitUnchanged,
        GamesDriveUnreadable,
        WaitForDrive,
        WaitForMove,
        EngineRefused,
        EngineTakesGamesOf,
        EngineReady,
        EngineNotAdded,
        EngineDriveRemoved,
        EngineNotRemoved,
        NoFileChosen,
        FilesImported,
        FilesInterrupted,
        WaitForCopy,
        PictureSaved,
        PictureNotSaved,
        PictureNotSavedStorageFull,
        PicturesNotDeleted,
        ConnectUsbDrive,
        PicturesCopied,
        /// The drive could not be made safe to remove.
        PicturesCopiedDriveInUse,
        PicturesNotCopied,
        PicturesNotCopiedDriveInUse,
        NoRoomToCopy,
        DriveReadOnly,
        DriveBusy,
        DriveRemovedDuringCopy,
        DiscNotChanged,
        SleepFailed,
        RestartFailed,
        PowerOffFailed,
        ResetFailed,
        /// The picture moved to the console's panel.
        NowOnThisScreen,
        /// It moved to a display that does not say its name.
        NowOnExternalScreen,
        /// It moved to the display named.
        NowOnDisplay,
        /// The sound moved to the console's speakers.
        SoundOnSpeakers,
        /// It moved to those plugged in.
        SoundOnHeadphones,
        /// It moved to a display that does not say its name.
        SoundOnTv,
        /// It moved to the device or the display named.
        SoundOnDevice,
        SwitchFailed,
        ClockFailed,
        LanguageFailed,
        GamesToImport,
        /// The program named can be installed from a drive.
        ProgramFound,
        ProgramsToInstall,
        CataloguesToAdd,
        NoGamesFound,
        DriveUnreadable,
        DriveRemoved,
        RemovedDuringImport,
        ImportFinished,
        GamesUpdated,
        TransferAdded,
        TransferNeedsPlayer,
        TransferFailed,
        NotEnoughSpace,
        NothingSelected,
        GameBeyondConsole,
        /// The page of a recipe is still reading.
        RecipeBusy,
        RecipeUnreadable,
        /// The drive lacks the file named.
        RecipeLacksDownload,
        /// The player has yet to choose the file named.
        RecipeLacksFile,
        RecipeUnderWay,
        RecipeInstalled,
        /// The program that the console knows is a game, and this one an app, or the
        /// other way.
        RecipeOtherKind,
        RecipeOpen,
        RecipeNoRoom,
        RecipeOutdated,
        RecipeWithdrawn,
        /// The server of a catalogue does not answer.
        CatalogueUnanswered,
        /// It does not have the recipe that its index lists.
        RecipeNotGiven,
        RecipeTooRecent,
        /// The console could not download it.
        RecipeNotDownloaded,
        /// The console could not keep the catalogue that the player added.
        CatalogueNotAdded,
        HomeDeviceAdded,
        HomeDeviceRemoved,
        /// Another device took this console out of the home.
        TakenOutOfHome,
        HomeNotChanged,
        /// The earlier save could not take the place of the one here.
        NotReturned,
        SaveNeedsNewerVersion,
        /// A newer save has no room beside the one that it replaces.
        NoRoomForSave,
        SaveOnItsWay,
        /// Another console sends a game, which home asks about.
        GameComes,
        /// The other console asks its player whether to take the game.
        GameProposed,
        /// Its files are read before it leaves.
        GameMadeReady,
        GameSent,
        GameDeclined,
        GameAlreadyThere,
        /// The other console cannot run it.
        GameBeyondReceiver,
        GameNotSent,
        GameStays,
        ReceiverIsOff,
        NothingToSupply,
        BeingInstalled,
        BeingMoved,
        GameMoved,
        MoveFailed,
        NoRoomToMove,
        WaitForImport,
        ProfileNotAdded,
        ProfileNotChanged,
        ProfileNotRemoved,
        AchievementUnlocked,
        AccountRefused,
        AccountUnconfirmed,
        AccountUnanswered,
        AccountNeedsUpdate,
        AccountNotAdded,
        BatteryLow,
        BatteryAlmostEmpty,
        StorageAlmostFull,
        StorageFilled,
        Charging,
        Charged,
        WaitForUpdate,
        WaitForInstallation,
        WaitForEngine,
        ConnectToUpdate,
        ConnectToInstall,
        UpdateFound,
        UpdateOnline,
        AppUpdate,
        AppUpdates,
        UpdateDamaged,
        UpdateReady,
        UpdateStopped,
        Updated,
        RolledBack,
        ControllerConnected,
        ControllerDisconnected,
        NetworkNeedsAccount,
        NetworkTooOld,
        NetworkSetsClock,
        WifiBlocked,
        WifiLacksFiles,
        BluetoothOff,
        BluetoothNeeded,
        DeviceConnecting,
        WaitForDevice,
        DeviceNotForgotten,
        CloseToTest,
        CloseFirst,
        GameClosing,
        TestFailed,
    }

    /// What the colour of an icon says.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum Tone {
        InfoTone,
        SuccessTone,
        WarningTone,
        DangerTone,
    }

    /// What the stage of the update shows.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum UpdateStep {
        NoUpdateStep,
        UpdateStageWaiting,
        UpdateStageFound,
        UpdateStageApplying,
        UpdateStageReady,
        UpdateStageStopped,
    }

    /// What the look for an update online came to.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum UpdateSearch {
        NoUpdateSearch,
        SearchingUpdate,
        NoNewerUpdate,
        UpdateSearchFailed,
    }

    /// How the last update ended.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum UpdateEnd {
        NoEnd,
        ReadyToRestart,
        UpdateDriveRemoved,
        UpdateNotDownloaded,
        UpdateFilesDamaged,
        UpdateNotWritten,
    }

    /// What the no-controller layer tells the player.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ControllerPrompt {
        /// Only a cable can bring a controller.
        CableController,
        SearchingController,
        ConnectingController,
        /// Paired, it waits for its first press.
        PressController,
        ControllerFailed,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum FirstBootStep {
        LanguageStep,
        ControllerStep,
        DateAndTimeStep,
        InterfaceSizeStep,
        ProfileStep,
        GamesStep,
    }

    /// What the installer shows.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum InstallerStep {
        InstallerLanguage,
        InstallerDisk,
        InstallerNoDisk,
        InstallerWriting,
        InstallerDone,
        InstallerFailed,
    }

    /// The rows of the clock, and the button of its step of the first boot.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ClockRow {
        TimeZoneRow,
        DateRow,
        TimeRow,
        TimeFormatRow,
        NextRow,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ClockField {
        NoField,
        DayField,
        MonthField,
        YearField,
        HourField,
        MinuteField,
    }

    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ZoneRegion {
        Africa,
        America,
        Antarctica,
        Asia,
        Atlantic,
        Australia,
        Europe,
        Indian,
        Pacific,
        UtcRegion,
    }

    /// `bathynomos_controller_v1.connection`. The C++ side asserts that the values
    /// match the protocol's.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum ControllerConnection {
        UnknownConnection,
        BuiltIn,
        Usb,
        Bluetooth,
    }

    /// What the level indicator shows.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum Level {
        VolumeLevel,
        BrightnessLevel,
    }

    /// What text entry asks for.
    #[qenum]
    #[namespace = "bathynomos::Shell"]
    enum TextSubject {
        NameText,
        PasswordText,
        /// The password of the network to join.
        NetworkPasswordText,
        /// The same, after a wrong one.
        WrongPasswordText,
        /// The name of a network that does not show it.
        NetworkNameText,
        CatalogueAddressText,
        /// The name of the account that has the achievements.
        AccountNameText,
        AccountPasswordText,
        ConsoleNameText,
        DeviceNameText,
        DeviceAddressText,
        /// A part of the name of a game.
        GameSearchText,
    }

    // SAFETY: the declarations below are generated into C++ by cxx-qt and
    // implemented in Rust in this file.
    #[auto_cxx_name]
    #[namespace = "bathynomos"]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_uncreatable]
        #[base = QAbstractListModel]
        #[qproperty(Screen, screen, READ = screen, NOTIFY = screen_changed)]
        #[qproperty(bool, library_open, READ = library_open, NOTIFY = library_open_changed)]
        #[qproperty(QList_QVariant, coming_games, READ = coming_games, NOTIFY = coming_games_changed)]
        #[qproperty(i32, download_share, READ = download_share, NOTIFY = download_share_changed)]
        #[qproperty(f64, free_space, READ = free_space, NOTIFY = free_space_changed)]
        #[qproperty(QList_i32, recent_games, READ = recent_games, NOTIFY = recent_games_changed)]
        #[qproperty(i32, recent_focus, READ = recent_focus, NOTIFY = recent_focus_changed)]
        #[qproperty(i32, recent_slots, READ = recent_slots, NOTIFY = recent_slots_changed)]
        #[qproperty(bool, library_tile, READ = library_tile, NOTIFY = library_tile_changed)]
        #[qproperty(i32, library_games, READ = library_games, NOTIFY = library_games_changed)]
        #[qproperty(i32, library_apps, READ = library_apps, NOTIFY = library_apps_changed)]
        #[qproperty(QList_i32, library_tabs, READ = library_tabs, NOTIFY = library_tabs_changed)]
        #[qproperty(LibraryTab, library_tab, READ = library_tab, NOTIFY = library_tab_changed)]
        #[qproperty(i32, library_focus, READ = library_focus, NOTIFY = library_focus_changed)]
        #[qproperty(QList_i32, library_order, READ = library_order, NOTIFY = library_order_changed)]
        #[qproperty(i32, library_total, READ = library_total, NOTIFY = library_total_changed)]
        #[qproperty(bool, library_filtered, READ = library_filtered, NOTIFY = sorting_changed)]
        #[qproperty(bool, sorting_offered, READ = sorting_offered, NOTIFY = sorting_changed)]
        #[qproperty(QList_QVariant, platforms, READ = platforms, NOTIFY = platforms_changed)]
        #[qproperty(QList_QVariant, sorting_rows, READ = sorting_rows, NOTIFY = sorting_changed)]
        #[qproperty(i32, sorting_focus, READ = sorting_focus, NOTIFY = sorting_changed)]
        #[qproperty(i32, library_game, READ = library_game, NOTIFY = library_game_changed)]
        #[qproperty(i32, suspended_game, READ = suspended_game, NOTIFY = suspended_game_changed)]
        #[qproperty(i32, session_game, READ = session_game, NOTIFY = session_game_changed)]
        #[qproperty(QMap_QString_QVariant, session_installer, READ = session_installer, NOTIFY = session_installer_changed)]
        #[qproperty(SaveError, save_error, READ = save_error, NOTIFY = save_error_changed)]
        #[qproperty(i32, launched_game, READ = launched_game, NOTIFY = launched_game_changed)]
        #[qproperty(i32, spinner_game, READ = spinner_game, NOTIFY = spinner_game_changed)]
        #[qproperty(bool, launch_is_long, READ = launch_is_long, NOTIFY = launch_is_long_changed)]
        #[qproperty(bool, launch_cancellable, READ = launch_cancellable, NOTIFY = launch_cancellable_changed)]
        #[qproperty(Dialog, home_dialog, READ = home_dialog, NOTIFY = home_dialog_changed)]
        #[qproperty(i32, home_dialog_focus, READ = home_dialog_focus, NOTIFY = home_dialog_focus_changed)]
        #[qproperty(Dialog, menu_dialog, READ = menu_dialog, NOTIFY = menu_dialog_changed)]
        #[qproperty(i32, menu_dialog_focus, READ = menu_dialog_focus, NOTIFY = menu_dialog_focus_changed)]
        #[qproperty(i32, dialog_target, READ = dialog_target, NOTIFY = dialog_target_changed)]
        #[qproperty(bool, options_open, READ = options_open, NOTIFY = options_open_changed)]
        #[qproperty(i32, options_game, READ = options_game, NOTIFY = options_game_changed)]
        #[qproperty(QList_i32, option_entries, READ = option_entries, NOTIFY = option_entries_changed)]
        #[qproperty(QList_i32, option_places, READ = option_places, NOTIFY = option_entries_changed)]
        #[qproperty(i32, option_focus, READ = option_focus, NOTIFY = option_focus_changed)]
        #[qproperty(QMap_QString_QVariant, option_title, READ = option_title, NOTIFY = option_title_changed)]
        #[qproperty(bool, additions_open, READ = additions_open, NOTIFY = additions_changed)]
        #[qproperty(QString, game_version, READ = game_version, NOTIFY = additions_changed)]
        #[qproperty(QList_QVariant, additions, READ = additions, NOTIFY = additions_changed)]
        #[qproperty(i32, additions_first_line, READ = additions_first_line, NOTIFY = additions_changed)]
        #[qproperty(bool, has_previous, READ = has_previous, NOTIFY = additions_changed)]
        #[qproperty(QString, previous_version, READ = previous_version, NOTIFY = additions_changed)]
        #[qproperty(f64, previous_bytes, READ = previous_bytes, NOTIFY = additions_changed)]
        #[qproperty(i32, previous_focus, READ = previous_focus, NOTIFY = additions_changed)]
        #[qproperty(bool, buttons_open, READ = buttons_open, NOTIFY = buttons_page_changed)]
        #[qproperty(GameLayout, game_layout, READ = game_layout, NOTIFY = buttons_page_changed)]
        #[qproperty(bool, resets_buttons, READ = resets_buttons, NOTIFY = buttons_page_changed)]
        #[qproperty(QList_QVariant, controller_buttons, READ = controller_buttons, NOTIFY = buttons_page_changed)]
        #[qproperty(i32, buttons_focus, READ = buttons_focus, NOTIFY = buttons_page_changed)]
        #[qproperty(bool, choosing_button, READ = choosing_button, NOTIFY = buttons_page_changed)]
        #[qproperty(QList_QVariant, game_button_choices, READ = game_button_choices, NOTIFY = buttons_page_changed)]
        #[qproperty(i32, button_choice_focus, READ = button_choice_focus, NOTIFY = buttons_page_changed)]
        #[qproperty(bool, menu_over_game, READ = menu_over_game, NOTIFY = menu_over_game_changed)]
        #[qproperty(QList_i32, menu_entries, READ = menu_entries, NOTIFY = menu_entries_changed)]
        #[qproperty(QList_i32, adjusted_entries, READ = adjusted_entries, NOTIFY = menu_entries_changed)]
        #[qproperty(i32, menu_focus, READ = menu_focus, NOTIFY = menu_focus_changed)]
        #[qproperty(QList_i32, disc_numbers, READ = disc_numbers, NOTIFY = discs_changed)]
        #[qproperty(i32, current_disc, READ = current_disc, NOTIFY = discs_changed)]
        #[qproperty(i32, disc_focus, READ = disc_focus, NOTIFY = discs_changed)]
        #[qproperty(bool, request_pending, READ = request_pending, NOTIFY = request_pending_changed)]
        #[qproperty(bool, writing, READ = writing, NOTIFY = writing_changed)]
        #[qproperty(QList_i32, power_rows, READ = power_rows, NOTIFY = power_rows_changed)]
        #[qproperty(i32, power_focus, READ = power_focus, NOTIFY = power_focus_changed)]
        #[qproperty(i32, critical_focus, READ = critical_focus, NOTIFY = critical_focus_changed)]
        #[qproperty(bool, system_layer_open, READ = system_layer_open, NOTIFY = system_layer_open_changed)]
        #[qproperty(bool, critical_in_front, READ = critical_in_front, NOTIFY = critical_in_front_changed)]
        #[qproperty(i32, critical_seconds, READ = critical_seconds, NOTIFY = critical_seconds_changed)]
        #[qproperty(i32, critical_request, READ = critical_request, NOTIFY = critical_request_changed)]
        #[qproperty(bool, critical_over_game, READ = critical_over_game, NOTIFY = critical_over_game_changed)]
        #[qproperty(bool, lost_dialog_open, READ = lost_dialog_open, NOTIFY = lost_dialog_open_changed)]
        #[qproperty(bool, lost_dialog_over_power_menu, READ = lost_dialog_over_power_menu, NOTIFY = lost_dialog_over_power_menu_changed)]
        #[qproperty(QList_i32, lost_players, READ = lost_players, NOTIFY = lost_players_changed)]
        #[qproperty(bool, layers_over_game, READ = layers_over_game, NOTIFY = layers_over_game_changed)]
        #[qproperty(bool, system_layers_take_touch, READ = system_layers_take_touch, NOTIFY = system_layers_take_touch_changed)]
        #[qproperty(i32, volume, READ = volume, NOTIFY = volume_changed)]
        #[qproperty(bool, muted, READ = muted, NOTIFY = muted_changed)]
        #[qproperty(i32, battery_percent, READ = battery_percent, NOTIFY = battery_changed)]
        #[qproperty(bool, battery_charging, READ = battery_charging, NOTIFY = battery_changed)]
        #[qproperty(bool, charge_limited, READ = charge_limited, NOTIFY = battery_changed)]
        #[qproperty(i32, charge_limit, READ = charge_limit, NOTIFY = battery_changed)]
        #[qproperty(Tone, battery_tone, READ = battery_tone, NOTIFY = battery_changed)]
        #[qproperty(i32, brightness, READ = brightness, NOTIFY = brightness_changed)]
        #[qproperty(i32, session_seconds, READ = session_seconds, NOTIFY = session_seconds_changed)]
        #[qproperty(i32, played_seconds, READ = played_seconds, NOTIFY = played_seconds_changed)]
        #[qproperty(DisplayMode, screen_choice, READ = screen_choice, NOTIFY = screen_choice_changed)]
        #[qproperty(ScreenLayout, screen_layout, READ = screen_layout, NOTIFY = screen_layout_changed)]
        #[qproperty(QStringList, built_in_panels, READ = built_in_panels, NOTIFY = built_in_panels_changed)]
        #[qproperty(DisplayMode, display_mode, READ = display_mode, NOTIFY = display_mode_changed)]
        #[qproperty(QList_QVariant, notices, READ = notices, NOTIFY = notices_changed)]
        #[qproperty(Level, indicator_level, READ = indicator_level, NOTIFY = indicator_level_changed)]
        #[qproperty(i32, indicator_percent, READ = indicator_percent, NOTIFY = indicator_percent_changed)]
        #[qproperty(bool, indicator_muted, READ = indicator_muted, NOTIFY = indicator_muted_changed)]
        #[qproperty(bool, indicator_shown, READ = indicator_shown, NOTIFY = indicator_shown_changed)]
        #[qproperty(EyePhase, eye_phase, READ = eye_phase, NOTIFY = eye_phase_changed)]
        #[qproperty(QList_i32, players, READ = players, NOTIFY = players_changed)]
        #[qproperty(bool, no_controller_open, READ = no_controller_open, NOTIFY = no_controller_open_changed)]
        #[qproperty(bool, touch_dismisses, READ = touch_dismisses, NOTIFY = touch_dismisses_changed)]
        #[qproperty(bool, touch_acts, READ = touch_acts, NOTIFY = touch_acts_changed)]
        #[qproperty(bool, focus_hidden, READ = focus_hidden, NOTIFY = focus_hidden_changed)]
        #[qproperty(ControllerPrompt, controller_prompt, READ = controller_prompt, NOTIFY = controller_prompt_changed)]
        #[qproperty(QString, prompted_controller, READ = prompted_controller, NOTIFY = prompted_controller_changed)]
        #[qproperty(ButtonLabels, button_labels, READ = button_labels, NOTIFY = button_labels_changed)]
        #[qproperty(bool, confirms_right, READ = confirms_right, NOTIFY = confirms_right_changed)]
        #[qproperty(QMap_QString_QVariant, controller_drawing, READ = controller_drawing, NOTIFY = controller_drawing_changed)]
        #[qproperty(SystemButton, system_focus, READ = system_focus, NOTIFY = system_focus_changed)]
        #[qproperty(bool, first_boot_open, READ = first_boot_open, NOTIFY = first_boot_open_changed)]
        #[qproperty(FirstBootStep, first_boot_step, READ = first_boot_step, NOTIFY = first_boot_step_changed)]
        #[qproperty(i32, first_boot_focus, READ = first_boot_focus, NOTIFY = first_boot_focus_changed)]
        #[qproperty(i32, first_boot_games, READ = first_boot_games, NOTIFY = first_boot_games_changed)]
        #[qproperty(bool, first_boot_help, READ = first_boot_help, NOTIFY = first_boot_help_changed)]
        #[qproperty(i32, first_boot_steps, READ = first_boot_steps, CONSTANT)]
        #[qproperty(QList_i32, interface_sizes, READ = interface_sizes, CONSTANT)]
        #[qproperty(bool, installer_open, READ = installer_open, NOTIFY = installer_changed)]
        #[qproperty(InstallerStep, installer_step, READ = installer_step, NOTIFY = installer_changed)]
        #[qproperty(i32, installer_focus, READ = installer_focus, NOTIFY = installer_changed)]
        #[qproperty(QList_QVariant, installer_disks, READ = installer_disks, NOTIFY = installer_changed)]
        #[qproperty(i32, installer_chosen, READ = installer_chosen, NOTIFY = installer_changed)]
        #[qproperty(i32, installer_percent, READ = installer_percent, NOTIFY = installer_changed)]
        #[qproperty(bool, installation_needs_charger, READ = installation_needs_charger, NOTIFY = installer_changed)]
        #[qproperty(QStringList, themes, READ = themes, CONSTANT)]
        #[qproperty(i32, theme_index, READ = theme_index, NOTIFY = theme_changed)]
        #[qproperty(QStringList, languages, READ = languages, CONSTANT)]
        #[qproperty(i32, language_index, READ = language_index, NOTIFY = language_changed)]
        #[qproperty(QList_QVariant, controllers, READ = controllers, NOTIFY = controllers_changed)]
        #[qproperty(QString, time_zone, READ = time_zone, NOTIFY = time_zone_changed)]
        #[qproperty(bool, network_sets_clock, READ = network_sets_clock, NOTIFY = network_sets_clock_changed)]
        #[qproperty(bool, twelve_hour, READ = twelve_hour, NOTIFY = twelve_hour_changed)]
        #[qproperty(QList_i32, zone_regions, READ = zone_regions, NOTIFY = zone_regions_changed)]
        #[qproperty(i32, zone_region, READ = zone_region, NOTIFY = zone_region_changed)]
        #[qproperty(QList_QVariant, zone_cities, READ = zone_cities, NOTIFY = zone_cities_changed)]
        #[qproperty(i32, zone_city, READ = zone_city, NOTIFY = zone_city_changed)]
        #[qproperty(i32, zone_current_city, READ = zone_current_city, NOTIFY = zone_current_city_changed)]
        #[qproperty(ClockField, edited_field, READ = edited_field, NOTIFY = edited_field_changed)]
        #[qproperty(QList_i32, edited_values, READ = edited_values, NOTIFY = edited_values_changed)]
        #[qproperty(bool, year_first, READ = year_first, NOTIFY = year_first_changed)]
        #[qproperty(bool, settings_open, READ = settings_open, NOTIFY = settings_open_changed)]
        #[qproperty(bool, makes_room, READ = makes_room, NOTIFY = settings_open_changed)]
        #[qproperty(SettingsPlace, settings_place, READ = settings_place, NOTIFY = settings_place_changed)]
        #[qproperty(UpdateStep, update_step, READ = update_step, NOTIFY = update_changed)]
        #[qproperty(QString, update_version, READ = update_version, NOTIFY = update_changed)]
        #[qproperty(i32, update_percent, READ = update_percent, NOTIFY = update_changed)]
        #[qproperty(bool, update_needs_charger, READ = update_needs_charger, NOTIFY = update_changed)]
        #[qproperty(bool, update_damaged, READ = update_damaged, NOTIFY = update_changed)]
        #[qproperty(bool, update_online, READ = update_online, NOTIFY = update_changed)]
        #[qproperty(UpdateSearch, update_search, READ = update_search, NOTIFY = update_changed)]
        #[qproperty(UpdateEnd, update_end, READ = update_end, NOTIFY = update_changed)]
        #[qproperty(SettingsSection, settings_section, READ = settings_section, NOTIFY = settings_section_changed)]
        #[qproperty(QList_i32, settings_rows, READ = settings_rows, NOTIFY = settings_rows_changed)]
        #[qproperty(i32, settings_focus, READ = settings_focus, NOTIFY = settings_focus_changed)]
        #[qproperty(i32, settings_page_focus, READ = settings_page_focus, NOTIFY = settings_page_focus_changed)]
        #[qproperty(bool, add_open, READ = add_open, NOTIFY = add_changed)]
        #[qproperty(i32, add_programs, READ = add_programs, NOTIFY = add_changed)]
        #[qproperty(bool, transfers_open, READ = transfers_open, NOTIFY = add_changed)]
        #[qproperty(QList_i32, add_rows, READ = add_rows, NOTIFY = add_changed)]
        #[qproperty(i32, add_focus, READ = add_focus, NOTIFY = add_changed)]
        #[qproperty(i32, add_new_games, READ = add_new_games, NOTIFY = add_changed)]
        #[qproperty(QList_QVariant, transfers, READ = transfers, NOTIFY = add_changed)]
        #[qproperty(i32, transfer_focus, READ = transfer_focus, NOTIFY = add_changed)]
        #[qproperty(i32, transfer_action, READ = transfer_action, NOTIFY = add_changed)]
        #[qproperty(QList_QVariant, transfer_speeds, READ = transfer_speeds, NOTIFY = transfer_speeds_changed)]
        #[qproperty(bool, transfer_options_open, READ = transfer_options_open, NOTIFY = add_changed)]
        #[qproperty(QMap_QString_QVariant, option_transfer, READ = option_transfer, NOTIFY = add_changed)]
        #[qproperty(QList_i32, transfer_options, READ = transfer_options, NOTIFY = add_changed)]
        #[qproperty(i32, transfer_option_focus, READ = transfer_option_focus, NOTIFY = add_changed)]
        #[qproperty(bool, catalogues_open, READ = catalogues_open, NOTIFY = catalogues_changed)]
        #[qproperty(QList_QVariant, catalogues, READ = catalogues, NOTIFY = catalogues_changed)]
        #[qproperty(i32, catalogues_focus, READ = catalogues_focus, NOTIFY = catalogues_changed)]
        #[qproperty(bool, catalogue_open, READ = catalogue_open, NOTIFY = catalogues_changed)]
        #[qproperty(QMap_QString_QVariant, catalogue, READ = catalogue, NOTIFY = catalogues_changed)]
        #[qproperty(QList_QVariant, catalogue_offers, READ = catalogue_offers, NOTIFY = catalogue_offers_changed)]
        #[qproperty(i32, catalogue_focus, READ = catalogue_focus, NOTIFY = catalogues_changed)]
        #[qproperty(QMap_QString_QVariant, added_catalogue, READ = added_catalogue, NOTIFY = catalogues_changed)]
        #[qproperty(bool, elsewhere_open, READ = elsewhere_open, NOTIFY = elsewhere_changed)]
        #[qproperty(ElsewhereTab, elsewhere_tab, READ = elsewhere_tab, NOTIFY = elsewhere_changed)]
        #[qproperty(bool, elsewhere_filtered, READ = elsewhere_filtered, NOTIFY = elsewhere_changed)]
        #[qproperty(bool, elsewhere_alone, READ = elsewhere_alone, NOTIFY = elsewhere_changed)]
        #[qproperty(QList_QVariant, elsewhere_games, READ = elsewhere_games, NOTIFY = elsewhere_games_changed)]
        #[qproperty(QMap_QString_QVariant, elsewhere_marks, READ = elsewhere_marks, NOTIFY = elsewhere_marks_changed)]
        #[qproperty(QList_QVariant, elsewhere_rows, READ = elsewhere_rows, NOTIFY = elsewhere_order_changed)]
        #[qproperty(QList_i32, elsewhere_order, READ = elsewhere_order, NOTIFY = elsewhere_order_changed)]
        #[qproperty(QList_i32, elsewhere_row_focuses, READ = elsewhere_row_focuses, NOTIFY = elsewhere_changed)]
        #[qproperty(i32, elsewhere_row, READ = elsewhere_row, NOTIFY = elsewhere_changed)]
        #[qproperty(i32, elsewhere_focus, READ = elsewhere_focus, NOTIFY = elsewhere_changed)]
        #[qproperty(QMap_QString_QVariant, elsewhere_game, READ = elsewhere_game, NOTIFY = elsewhere_changed)]
        #[qproperty(bool, elsewhere_details_open, READ = elsewhere_details_open, NOTIFY = elsewhere_changed)]
        #[qproperty(bool, elsewhere_versions_open, READ = elsewhere_versions_open, NOTIFY = elsewhere_changed)]
        #[qproperty(i32, elsewhere_version_focus, READ = elsewhere_version_focus, NOTIFY = elsewhere_changed)]
        #[qproperty(QMap_QString_QVariant, elsewhere_opened, READ = elsewhere_opened, NOTIFY = elsewhere_changed)]
        #[qproperty(QList_QVariant, my_devices, READ = my_devices, NOTIFY = my_devices_changed)]
        #[qproperty(QList_QVariant, removed_devices, READ = removed_devices, NOTIFY = my_devices_changed)]
        #[qproperty(QMap_QString_QVariant, home_device, READ = home_device, NOTIFY = my_devices_changed)]
        #[qproperty(QList_i32, home_device_rows, READ = home_device_rows, NOTIFY = my_devices_changed)]
        #[qproperty(QList_QVariant, added_devices, READ = added_devices, NOTIFY = my_devices_changed)]
        #[qproperty(QMap_QString_QVariant, adding_device, READ = adding_device, NOTIFY = my_devices_changed)]
        #[qproperty(QList_QVariant, adding_choices, READ = adding_choices, NOTIFY = my_devices_changed)]
        #[qproperty(QMap_QString_QVariant, unknown_player, READ = unknown_player, NOTIFY = my_devices_changed)]
        #[qproperty(QList_QVariant, player_answers, READ = player_answers, NOTIFY = my_devices_changed)]
        /// Whether A starts the game that launches with the save that is here, while a newer one
        /// is on its way.
        #[qproperty(bool, starts_without_save, READ = starts_without_save, NOTIFY = starts_without_save_changed)]
        /// The console where the player went further with the open game; empty without one.
        #[qproperty(QString, further_console, READ = further_console, NOTIFY = further_console_changed)]
        #[qproperty(QList_QVariant, saves_to_choose, READ = saves_to_choose, NOTIFY = saves_to_choose_changed)]
        #[qproperty(QList_QVariant, receivers, READ = receivers, NOTIFY = sending_changed)]
        #[qproperty(QMap_QString_QVariant, proposed_game, READ = proposed_game, NOTIFY = sending_changed)]
        #[qproperty(bool, earlier_saves_open, READ = earlier_saves_open, NOTIFY = earlier_saves_changed)]
        #[qproperty(i32, earlier_saves_focus, READ = earlier_saves_focus, NOTIFY = earlier_saves_changed)]
        #[qproperty(QList_QVariant, earlier_saves, READ = earlier_saves, NOTIFY = earlier_saves_changed)]
        #[qproperty(QMap_QString_QVariant, save_to_return_to, READ = save_to_return_to, NOTIFY = earlier_saves_changed)]
        #[qproperty(bool, shows_achievements, READ = shows_achievements, NOTIFY = achievements_place_changed)]
        #[qproperty(bool, achievements_open, READ = achievements_open, NOTIFY = achievements_place_changed)]
        #[qproperty(i32, achievements_focus, READ = achievements_focus, NOTIFY = achievements_place_changed)]
        #[qproperty(QList_QVariant, latest_unlocks, READ = latest_unlocks, NOTIFY = achievements_place_changed)]
        #[qproperty(bool, achievements_known, READ = achievements_known, NOTIFY = achievements_changed)]
        #[qproperty(QMap_QString_QVariant, achievement_counts, READ = achievement_counts, NOTIFY = achievements_changed)]
        #[qproperty(QList_QVariant, achievement_games, READ = achievement_games, NOTIFY = achievements_changed)]
        #[qproperty(QString, achievements_avatar, READ = achievements_avatar, NOTIFY = achievements_changed)]
        #[qproperty(QString, achievements_account, READ = achievements_account, NOTIFY = achievements_changed)]
        #[qproperty(bool, achievements_account_refused, READ = achievements_account_refused, NOTIFY = achievements_changed)]
        #[qproperty(bool, achievements_signing_in, READ = achievements_signing_in, NOTIFY = achievements_changed)]
        #[qproperty(bool, achievement_list_open, READ = achievement_list_open, NOTIFY = achievement_list_changed)]
        #[qproperty(i32, achievement_list_game, READ = achievement_list_game, NOTIFY = achievement_list_changed)]
        #[qproperty(QList_QVariant, achievement_list, READ = achievement_list, NOTIFY = achievement_list_changed)]
        #[qproperty(QMap_QString_QVariant, game_achievement_counts, READ = game_achievement_counts, NOTIFY = achievement_list_changed)]
        #[qproperty(i32, achievement_focus, READ = achievement_focus, NOTIFY = achievement_focus_changed)]
        #[qproperty(bool, import_open, READ = import_open, NOTIFY = import_changed)]
        #[qproperty(ImportStep, import_step, READ = import_step, NOTIFY = import_changed)]
        #[qproperty(QList_QVariant, import_drives, READ = import_drives, NOTIFY = import_changed)]
        #[qproperty(QString, import_drive, READ = import_drive, NOTIFY = import_changed)]
        #[qproperty(i32, import_checked, READ = import_checked, NOTIFY = import_changed)]
        #[qproperty(i32, import_scan, READ = import_scan, NOTIFY = import_changed)]
        #[qproperty(i32, import_found, READ = import_found, NOTIFY = import_changed)]
        #[qproperty(i32, import_new, READ = import_new, NOTIFY = import_changed)]
        #[qproperty(QList_bool, import_included, READ = import_included, NOTIFY = import_changed)]
        #[qproperty(i32, import_focus, READ = import_focus, NOTIFY = import_changed)]
        #[qproperty(i32, import_selected, READ = import_selected, NOTIFY = import_changed)]
        #[qproperty(f64, import_selected_bytes, READ = import_selected_bytes, NOTIFY = import_changed)]
        #[qproperty(f64, import_needed_bytes, READ = import_needed_bytes, NOTIFY = import_changed)]
        #[qproperty(f64, import_free_bytes, READ = import_free_bytes, NOTIFY = import_changed)]
        #[qproperty(bool, import_fits, READ = import_fits, NOTIFY = import_changed)]
        #[qproperty(bool, import_manages_storage, READ = import_manages_storage, NOTIFY = import_changed)]
        #[qproperty(bool, import_storage_focused, READ = import_storage_focused, NOTIFY = import_changed)]
        #[qproperty(i32, import_games, READ = import_games, NOTIFY = import_changed)]
        #[qproperty(i32, import_copying, READ = import_copying, NOTIFY = import_changed)]
        #[qproperty(i32, import_index, READ = import_index, NOTIFY = import_changed)]
        #[qproperty(f64, import_copied_bytes, READ = import_copied_bytes, NOTIFY = import_changed)]
        #[qproperty(f64, import_total_bytes, READ = import_total_bytes, NOTIFY = import_changed)]
        #[qproperty(i32, import_remaining_seconds, READ = import_remaining_seconds, NOTIFY = import_changed)]
        #[qproperty(bool, imports_to_drive, READ = imports_to_drive, NOTIFY = import_changed)]
        #[qproperty(bool, import_lost_drive, READ = import_lost_drive, NOTIFY = import_changed)]
        #[qproperty(i32, import_imported, READ = import_imported, NOTIFY = import_changed)]
        #[qproperty(i32, import_updated, READ = import_updated, NOTIFY = import_changed)]
        #[qproperty(i32, import_already, READ = import_already, NOTIFY = import_changed)]
        #[qproperty(i32, import_held, READ = import_held, NOTIFY = import_changed)]
        #[qproperty(i32, import_failures, READ = import_failures, NOTIFY = import_changed)]
        #[qproperty(i32, import_first_line, READ = import_first_line, NOTIFY = import_changed)]
        #[qproperty(QList_i32, import_programs, READ = import_programs, NOTIFY = import_changed)]
        #[qproperty(QList_QVariant, import_catalogues, READ = import_catalogues, NOTIFY = import_changed)]
        #[qproperty(QList_i32, import_goes_into, READ = import_goes_into, NOTIFY = import_changed)]
        #[qproperty(bool, found_may_go_into_a_game, READ = found_may_go_into_a_game, NOTIFY = import_changed)]
        #[qproperty(i32, destination_find, READ = destination_find, NOTIFY = import_changed)]
        #[qproperty(QList_i32, destinations, READ = destinations, NOTIFY = import_changed)]
        #[qproperty(i32, destination_focus, READ = destination_focus, NOTIFY = import_changed)]
        #[qproperty(QMap_QString_QVariant, recipe, READ = recipe, NOTIFY = import_changed)]
        #[qproperty(QList_QVariant, recipe_files, READ = recipe_files, NOTIFY = import_changed)]
        #[qproperty(QList_QVariant, recipe_supplies, READ = recipe_supplies, NOTIFY = import_changed)]
        #[qproperty(i32, recipe_focus, READ = recipe_focus, NOTIFY = import_changed)]
        #[qproperty(QList_QVariant, profiles, READ = profiles, NOTIFY = profiles_changed)]
        #[qproperty(i32, current_profile, READ = current_profile, NOTIFY = profiles_changed)]
        #[qproperty(bool, profiles_open, READ = profiles_open, NOTIFY = profiles_changed)]
        #[qproperty(ProfilesPlace, profiles_place, READ = profiles_place, NOTIFY = profiles_changed)]
        #[qproperty(i32, profile_focus, READ = profile_focus, NOTIFY = profiles_changed)]
        #[qproperty(i32, profile_spinner, READ = profile_spinner, NOTIFY = profiles_changed)]
        #[qproperty(bool, add_profile_tile, READ = add_profile_tile, NOTIFY = profiles_changed)]
        #[qproperty(QMap_QString_QVariant, chosen_profile, READ = chosen_profile, NOTIFY = profiles_changed)]
        #[qproperty(QList_i32, profile_rows, READ = profile_rows, NOTIFY = profiles_changed)]
        #[qproperty(i32, profile_row_focus, READ = profile_row_focus, NOTIFY = profiles_changed)]
        #[qproperty(QStringList, avatar_tabs, READ = avatar_tabs, CONSTANT)]
        #[qproperty(i32, avatar_tab, READ = avatar_tab, NOTIFY = profiles_changed)]
        #[qproperty(i32, avatar_focus, READ = avatar_focus, NOTIFY = profiles_changed)]
        #[qproperty(QString, avatar_marked, READ = avatar_marked, NOTIFY = profiles_changed)]
        #[qproperty(InterfaceSize, interface_size, READ = interface_size, NOTIFY = interface_size_changed)]
        #[qproperty(f64, ui_scale, READ = ui_scale, NOTIFY = ui_scale_changed)]
        #[qproperty(i32, screen_off_minutes, READ = screen_off_minutes, NOTIFY = screen_off_minutes_changed)]
        #[qproperty(i32, sleep_minutes, READ = sleep_minutes, NOTIFY = sleep_minutes_changed)]
        #[qproperty(i32, sleep_on_tv_minutes, READ = sleep_on_tv_minutes, NOTIFY = sleep_on_tv_minutes_changed)]
        #[qproperty(Picture, picture, READ = picture, NOTIFY = picture_changed)]
        #[qproperty(Surround, surround, READ = surround, NOTIFY = surround_changed)]
        #[qproperty(bool, fill_screen, READ = fill_screen, NOTIFY = fill_screen_changed)]
        #[qproperty(TextSubject, text_subject, READ = text_subject, NOTIFY = text_subject_changed)]
        #[qproperty(ConfirmChoice, confirm_choice, READ = confirm_choice, NOTIFY = confirm_choice_changed)]
        #[qproperty(ButtonLayout, buttons_in_games, READ = buttons_in_games, NOTIFY = buttons_in_games_changed)]
        #[qproperty(bool, interface_sounds, READ = interface_sounds, NOTIFY = interface_sounds_changed)]
        #[qproperty(QString, keyboard_layout, READ = keyboard_layout, NOTIFY = keyboard_layout_changed)]
        #[qproperty(PhysicalKeyboard, physical_keyboard, READ = physical_keyboard, NOTIFY = physical_keyboard_changed)]
        #[qproperty(QList_i32, physical_keyboards, READ = physical_keyboards, CONSTANT)]
        #[qproperty(QString, xkb_layout, READ = xkb_layout, NOTIFY = xkb_changed)]
        #[qproperty(QString, xkb_variant, READ = xkb_variant, NOTIFY = xkb_changed)]
        #[qproperty(QStringList, keyboard_letters, READ = keyboard_letters, NOTIFY = keyboard_layout_changed)]
        #[qproperty(bool, vibration, READ = vibration, NOTIFY = vibration_changed)]
        #[qproperty(bool, turn_off_folded_keyboard, READ = turn_off_folded_keyboard, NOTIFY = turn_off_folded_keyboard_changed)]
        #[qproperty(bool, built_in_keyboards_off, READ = built_in_keyboards_off, NOTIFY = built_in_keyboards_off_changed)]
        #[qproperty(bool, reduced_motion, READ = reduced_motion, NOTIFY = reduced_motion_changed)]
        #[qproperty(bool, look_for_updates, READ = look_for_updates, NOTIFY = look_for_updates_changed)]
        #[qproperty(QList_i32, settings_sections, READ = settings_sections, NOTIFY = settings_sections_changed)]
        #[qproperty(bool, wired_on, READ = wired_on, NOTIFY = network_changed)]
        #[qproperty(bool, wired_connected, READ = wired_connected, NOTIFY = network_changed)]
        #[qproperty(bool, wifi_on, READ = wifi_on, NOTIFY = network_changed)]
        #[qproperty(bool, wifi_blocked, READ = wifi_blocked, NOTIFY = network_changed)]
        #[qproperty(bool, wifi_lacks_files, READ = wifi_lacks_files, NOTIFY = network_changed)]
        #[qproperty(bool, wifi_connected, READ = wifi_connected, NOTIFY = network_changed)]
        #[qproperty(QList_QVariant, networks, READ = networks, NOTIFY = network_changed)]
        #[qproperty(NetworkSearch, network_search, READ = network_search, NOTIFY = network_changed)]
        #[qproperty(QString, joined_network, READ = joined_network, NOTIFY = network_changed)]
        #[qproperty(bool, looks_for_name, READ = looks_for_name, NOTIFY = network_changed)]
        #[qproperty(JoinError, join_error, READ = join_error, NOTIFY = network_changed)]
        #[qproperty(QList_f64, storage_games_sizes, READ = storage_games_sizes, NOTIFY = storage_changed)]
        #[qproperty(QList_i32, storage_games, READ = storage_games, NOTIFY = storage_changed)]
        #[qproperty(QList_i32, unrun_games, READ = unrun_games, NOTIFY = storage_changed)]
        #[qproperty(f64, storage_saves, READ = storage_saves, NOTIFY = storage_changed)]
        #[qproperty(f64, storage_carried, READ = storage_carried, NOTIFY = storage_changed)]
        #[qproperty(f64, storage_other, READ = storage_other, NOTIFY = storage_changed)]
        #[qproperty(f64, storage_free, READ = storage_free, NOTIFY = storage_changed)]
        #[qproperty(f64, storage_total, READ = storage_total, NOTIFY = storage_changed)]
        #[qproperty(StorageRoom, storage_room, READ = storage_room, NOTIFY = storage_changed)]
        #[qproperty(QList_QVariant, kept_saves, READ = kept_saves, NOTIFY = storage_changed)]
        #[qproperty(bool, asked_save_is_shared, READ = asked_save_is_shared, NOTIFY = storage_changed)]
        #[qproperty(QMap_QString_QVariant, asked_save, READ = asked_save, NOTIFY = storage_changed)]
        #[qproperty(QList_i32, away_games, READ = away_games, NOTIFY = drives_changed)]
        #[qproperty(QList_QVariant, games_drives, READ = games_drives, NOTIFY = drives_changed)]
        #[qproperty(i32, page_drive, READ = page_drive, NOTIFY = drives_changed)]
        #[qproperty(i32, new_games_drive, READ = new_games_drive, NOTIFY = drives_changed)]
        #[qproperty(QList_QVariant, disks, READ = disks, NOTIFY = drives_changed)]
        #[qproperty(QMap_QString_QVariant, forgotten_drive, READ = forgotten_drive, NOTIFY = drives_changed)]
        #[qproperty(QMap_QString_QVariant, asked_disk, READ = asked_disk, NOTIFY = drives_changed)]
        #[qproperty(bool, developer_mode, READ = developer_mode, NOTIFY = engines_changed)]
        #[qproperty(QList_QVariant, engines, READ = engines, NOTIFY = engines_changed)]
        #[qproperty(QList_QVariant, chosen_engines, READ = chosen_engines, NOTIFY = engines_changed)]
        #[qproperty(QList_QVariant, found_engines, READ = found_engines, NOTIFY = engines_changed)]
        #[qproperty(EngineDrives, engine_drives, READ = engine_drives, NOTIFY = engines_changed)]
        #[qproperty(QMap_QString_QVariant, shown_engine, READ = shown_engine, NOTIFY = engines_changed)]
        #[qproperty(EngineFilesPage, engine_files_page, READ = engine_files_page, NOTIFY = engines_changed)]
        #[qproperty(QString, engine_folder, READ = engine_folder, NOTIFY = engines_changed)]
        #[qproperty(QList_QVariant, engine_files, READ = engine_files, NOTIFY = engine_files_changed)]
        #[qproperty(QMap_QString_QVariant, focused_file, READ = focused_file, NOTIFY = engines_changed)]
        #[qproperty(i32, chosen_files, READ = chosen_files, NOTIFY = engines_changed)]
        #[qproperty(f64, chosen_files_size, READ = chosen_files_size, NOTIFY = engines_changed)]
        #[qproperty(EngineQuestion, engine_question, READ = engine_question, NOTIFY = engines_changed)]
        #[qproperty(QString, asked_engine, READ = asked_engine, NOTIFY = engines_changed)]
        #[qproperty(bool, asked_engine_network, READ = asked_engine_network, NOTIFY = engines_changed)]
        #[qproperty(bool, album_open, READ = album_open, NOTIFY = album_changed)]
        #[qproperty(AlbumState, album_state, READ = album_state, NOTIFY = album_changed)]
        #[qproperty(i32, album_pictures, READ = album_pictures, NOTIFY = album_changed)]
        #[qproperty(f64, album_bytes, READ = album_bytes, NOTIFY = album_changed)]
        #[qproperty(i32, album_revision, READ = album_revision, NOTIFY = album_changed)]
        #[qproperty(i32, album_focus, READ = album_focus, NOTIFY = album_changed)]
        #[qproperty(bool, album_selecting, READ = album_selecting, NOTIFY = album_changed)]
        #[qproperty(QList_bool, album_picked, READ = album_picked, NOTIFY = album_changed)]
        #[qproperty(i32, album_targets, READ = album_targets, NOTIFY = album_changed)]
        #[qproperty(i32, album_option_focus, READ = album_option_focus, NOTIFY = album_changed)]
        #[qproperty(i32, album_copy_refusal, READ = album_copy_refusal, NOTIFY = album_changed)]
        #[qproperty(QList_QVariant, album_drives, READ = album_drives, NOTIFY = album_changed)]
        #[qproperty(i32, album_drive_focus, READ = album_drive_focus, NOTIFY = album_changed)]
        #[qproperty(bool, picture_open, READ = picture_open, NOTIFY = album_changed)]
        #[qproperty(bool, picture_controls, READ = picture_controls, NOTIFY = album_changed)]
        #[qproperty(AlbumCopyState, album_copy_state, READ = album_copy_state, NOTIFY = album_changed)]
        #[qproperty(i32, album_copy_pictures, READ = album_copy_pictures, NOTIFY = album_changed)]
        #[qproperty(f64, album_copied_bytes, READ = album_copied_bytes, NOTIFY = album_changed)]
        #[qproperty(f64, album_copy_bytes, READ = album_copy_bytes, NOTIFY = album_changed)]
        #[qproperty(bool, album_drive_in_use, READ = album_drive_in_use, NOTIFY = album_changed)]
        #[qproperty(bool, airplane_mode, READ = airplane_mode, NOTIFY = devices_changed)]
        #[qproperty(bool, bluetooth_on, READ = bluetooth_on, NOTIFY = devices_changed)]
        #[qproperty(bool, bluetooth_needed, READ = bluetooth_needed, NOTIFY = devices_changed)]
        #[qproperty(QList_QVariant, devices, READ = devices, NOTIFY = devices_changed)]
        #[qproperty(QList_QVariant, headphones, READ = headphones, NOTIFY = devices_changed)]
        #[qproperty(QList_QVariant, found_devices, READ = found_devices, NOTIFY = devices_changed)]
        #[qproperty(i32, found_focus, READ = found_focus, NOTIFY = devices_changed)]
        #[qproperty(PairingHint, pairing_hint, READ = pairing_hint, NOTIFY = devices_changed)]
        #[qproperty(QString, coded_device, READ = coded_device, NOTIFY = devices_changed)]
        #[qproperty(QString, pairing_code, READ = pairing_code, NOTIFY = devices_changed)]
        #[qproperty(QList_QVariant, unpaired_controllers, READ = unpaired_controllers, NOTIFY = connected_changed)]
        #[qproperty(QList_i32, controller_page_rows, READ = controller_page_rows, NOTIFY = connected_changed)]
        #[qproperty(QMap_QString_QVariant, focused_controller, READ = focused_controller, NOTIFY = connected_changed)]
        #[qproperty(i32, blocker, READ = blocker, NOTIFY = connected_changed)]
        #[qproperty(bool, blocker_closes, READ = blocker_closes, NOTIFY = connected_changed)]
        #[qproperty(i32, player_order_length, READ = player_order_length, NOTIFY = connected_changed)]
        #[qproperty(QStringList, player_order, READ = player_order, NOTIFY = connected_changed)]
        #[qproperty(QList_i32, test_held, READ = test_held, NOTIFY = test_changed)]
        #[qproperty(QList_i32, test_axes, READ = test_axes, NOTIFY = test_changed)]
        #[qproperty(QString, console_version, READ = console_version, CONSTANT)]
        #[qproperty(QString, game_extensions, READ = game_extensions, NOTIFY = library_opened)]
        #[qproperty(QString, processor, READ = processor, CONSTANT)]
        #[qproperty(i32, memory_gb, READ = memory_gb, CONSTANT)]
        #[qproperty(QList_QVariant, components, READ = components, NOTIFY = components_changed)]
        #[qproperty(QStringList, licence_text, READ = licence_text, NOTIFY = licence_text_changed)]
        #[qproperty(*mut TextEntryView, text_entry, READ = text_entry, CONSTANT)]
        #[qproperty(*mut TextEntryView, program_keyboard, READ = program_keyboard, CONSTANT)]
        #[qproperty(bool, program_keyboard_at_top, READ = program_keyboard_at_top, NOTIFY = program_keyboard_at_top_changed)]
        type ShellController = super::ShellControllerRust;

        fn screen(self: &ShellController) -> Screen;
        /// Whether home shows the library grid rather than the recent row.
        fn library_open(self: &ShellController) -> bool;
        /// The games of the recent row; empty slots follow them.
        fn recent_games(self: &ShellController) -> QList_i32;
        /// The games that come to the console and have a tile in the recent row, each
        /// `{ slot: int, title: string, cover: string, percent: int }`, with -1 at
        /// their place in `recentGames`.
        fn coming_games(self: &ShellController) -> QList_QVariant;
        /// How much of all that comes is there, in percents; -1 while nothing comes.
        fn download_share(self: &ShellController) -> i32;
        /// Bytes free on the console for something new; -1 while unknown.
        fn free_space(self: &ShellController) -> f64;
        /// A position in the recent row, of `recentSlots` elements.
        fn recent_focus(self: &ShellController) -> i32;
        /// The elements of the recent row: its slots, then the Library
        /// tile when there is one.
        fn recent_slots(self: &ShellController) -> i32;
        /// Whether the recent row ends with the Library tile.
        fn library_tile(self: &ShellController) -> bool;
        fn library_games(self: &ShellController) -> i32;
        fn library_apps(self: &ShellController) -> i32;
        /// The tabs that hold something, of which `library_tab` shows.
        fn library_tabs(self: &ShellController) -> QList_i32;
        fn library_tab(self: &ShellController) -> LibraryTab;
        fn library_focus(self: &ShellController) -> i32;
        /// The games that the tab shows, in its order.
        fn library_order(self: &ShellController) -> QList_i32;
        /// How many games the tab holds, those that the filters hide included.
        fn library_total(self: &ShellController) -> i32;
        /// Whether the filters may hide some games.
        fn library_filtered(self: &ShellController) -> bool;
        /// Whether the tab can be sorted and filtered.
        fn sorting_offered(self: &ShellController) -> bool;
        /// The systems that a game may be of, as maps: `system`, and the `name` that an
        /// engine gives it, empty for one that BathynomOS knows.
        fn platforms(self: &ShellController) -> QList_QVariant;
        /// The rows of the panel "Sort and filter": `{ row: SortingRow,
        /// platform: System, platformName: string, chosen: bool }`, `platform` -1
        /// for a row that is about none; once it has closed, those it showed last.
        fn sorting_rows(self: &ShellController) -> QList_QVariant;
        /// The focused one of `sortingRows`; -1 while the panel is closed.
        fn sorting_focus(self: &ShellController) -> i32;
        /// The game at `library_focus`; -1 without one.
        fn library_game(self: &ShellController) -> i32;
        /// The game A resumes; -1 for none.
        fn suspended_game(self: &ShellController) -> i32;
        /// The game whose unit is alive, whatever it does; -1 for none.
        fn session_game(self: &ShellController) -> i32;
        /// The transfer whose questions the player answers, as in `transfers`; empty
        /// for none.
        fn session_installer(self: &ShellController) -> QMap_QString_QVariant;
        fn save_error(self: &ShellController) -> SaveError;
        /// The game that home has given way to: launching, in front, or under
        /// quick access; -1 for none.
        fn launched_game(self: &ShellController) -> i32;
        /// The game whose tile shows the spinner; -1 for none.
        fn spinner_game(self: &ShellController) -> i32;
        /// The launch says that it takes longer than usual.
        fn launch_is_long(self: &ShellController) -> bool;
        /// Whether B cancels the launch: once its spinner shows.
        fn launch_cancellable(self: &ShellController) -> bool;
        /// The dialog over the home window, kept under quick access.
        fn home_dialog(self: &ShellController) -> Dialog;
        /// 0 for the safe button, 1 for the other.
        fn home_dialog_focus(self: &ShellController) -> i32;
        /// The dialog over quick access.
        fn menu_dialog(self: &ShellController) -> Dialog;
        /// 0 for the safe button, 1 for the other.
        fn menu_dialog_focus(self: &ShellController) -> i32;
        /// The game that a dialog is about; it stands while the dialog fades
        /// out, and is -1 before the first.
        fn dialog_target(self: &ShellController) -> i32;
        /// Whether the page of a game is open over home, under quick
        /// access or not.
        fn options_open(self: &ShellController) -> bool;
        /// The game of that page; once it has closed, the last one.
        fn options_game(self: &ShellController) -> i32;
        /// What can be done with it, as `GameOption` values.
        fn option_entries(self: &ShellController) -> QList_i32;
        /// Where the entries `MoveOption` lead, in their order: a position among
        /// `gamesDrives`, or -1 for the console.
        fn option_places(self: &ShellController) -> QList_i32;
        /// The focused entry of `optionEntries`.
        fn option_focus(self: &ShellController) -> i32;
        /// What the page tells of the game: `{ system:
        /// System, systemName: string, size: int, added: int, playSeconds: int, lastPlayed: int,
        /// favourite: bool, program: bool, ofBathynomos: bool, catalogue: string }`,
        /// sizes in bytes and moments in milliseconds since the Unix epoch,
        /// without `lastPlayed` for a game never played. `program` tells one that
        /// a recipe installed, which `ofBathynomos` and `catalogue` describe as in
        /// `recipe`; the others have none of the three.
        fn option_title(self: &ShellController) -> QMap_QString_QVariant;
        /// Whether the page of what was added to the game is open over its own.
        fn additions_open(self: &ShellController) -> bool;
        /// The version of the game; empty when it is not known.
        fn game_version(self: &ShellController) -> QString;
        /// What was added to the game, the oldest first: `{ name: string, version:
        /// string, added: int }` each, the version empty when it is not known, and the
        /// moment in milliseconds since the Unix epoch.
        fn additions(self: &ShellController) -> QList_QVariant;
        /// The first of them that shows.
        fn additions_first_line(self: &ShellController) -> i32;
        /// Whether the game can go back to a previous version. Once it cannot, the rest
        /// tells of the last one.
        fn has_previous(self: &ShellController) -> bool;
        /// Its version; empty when it is not known.
        fn previous_version(self: &ShellController) -> QString;
        /// The bytes that deleting it frees.
        fn previous_bytes(self: &ShellController) -> f64;
        /// 0 for the row that goes back to it, and 1 for the one that deletes it.
        fn previous_focus(self: &ShellController) -> i32;
        /// Whether the page of the buttons of that game is open over its own;
        /// once it has closed, the rest tells what it showed last.
        fn buttons_open(self: &ShellController) -> bool;
        fn game_layout(self: &ShellController) -> GameLayout;
        /// Whether that game has another layout than the console's, or buttons
        /// on the back that do something.
        fn resets_buttons(self: &ShellController) -> bool;
        /// The buttons of the controller, each `{ place: ControllerButton, mark:
        /// GameButtonMark, glyph, word: string, left: bool, row, group: int }`:
        /// what it does in the game, -1 for nothing; the glyph or the word
        /// printed on it, the other empty, and both when `buttonLabels` tells
        /// it; and where it is beside the drawing,
        /// with `row` callouts above it and `group` gaps between them.
        fn controller_buttons(self: &ShellController) -> QList_QVariant;
        /// The focused button of `controllerButtons`; -1 for the layout.
        fn buttons_focus(self: &ShellController) -> i32;
        /// Whether the list of what the focused button can do is open.
        fn choosing_button(self: &ShellController) -> bool;
        /// That list, each `{ mark: GameButtonMark, place: ControllerButton,
        /// glyph, word: string, current: bool }`: a button of the game's console,
        /// -1 for nothing; the button that does it now and what is printed on
        /// that one, as in `controllerButtons`; and whether the focused button
        /// does it now.
        fn game_button_choices(self: &ShellController) -> QList_QVariant;
        /// The focused one of `gameButtonChoices`; -1 while the list is closed.
        fn button_choice_focus(self: &ShellController) -> i32;
        /// Whether quick access shows over the game in front.
        fn menu_over_game(self: &ShellController) -> bool;
        /// The entries quick access shows, as `MenuEntry` values.
        fn menu_entries(self: &ShellController) -> QList_i32;
        /// Those of `menuEntries` that left and right change.
        fn adjusted_entries(self: &ShellController) -> QList_i32;
        /// The focused entry of `menuEntries`; -1 for none.
        fn menu_focus(self: &ShellController) -> i32;
        /// The number on each disc of the game in front; none for a game of one.
        fn disc_numbers(self: &ShellController) -> QList_i32;
        /// The place in `discNumbers` of the disc in the drive.
        fn current_disc(self: &ShellController) -> i32;
        /// The focused place of `discNumbers`; -1 while their list is closed.
        fn disc_focus(self: &ShellController) -> i32;
        /// Whether the menu or the dialog that asked something of the system
        /// waits for the answer, its choices held.
        fn request_pending(self: &ShellController) -> bool;
        /// Whether an import copies or an update is applied.
        fn writing(self: &ShellController) -> bool;
        /// The rows of the power menu, as `PowerRow` values.
        fn power_rows(self: &ShellController) -> QList_i32;
        /// The focused row of `powerRows`; -1 while the power menu is closed.
        fn power_focus(self: &ShellController) -> i32;
        /// The focused button of the critical battery dialog; -1 while it is
        /// closed.
        fn critical_focus(self: &ShellController) -> i32;
        /// Whether the power menu or a dialog that an event of the system opens
        /// is open, over the screen and its own layers.
        fn system_layer_open(self: &ShellController) -> bool;
        /// Whether the dialog of a critical battery is the topmost layer.
        fn critical_in_front(self: &ShellController) -> bool;
        /// The seconds before the console sleeps or powers off.
        fn critical_seconds(self: &ShellController) -> i32;
        /// What the dialog leads to, as a `PowerRow` value; -1 during a write,
        /// when it leads to nothing and only its last button shows.
        fn critical_request(self: &ShellController) -> i32;
        /// Whether a game is paused under the dialog.
        fn critical_over_game(self: &ShellController) -> bool;
        /// Whether the dialog about the controllers that went during the game is
        /// open.
        fn lost_dialog_open(self: &ShellController) -> bool;
        /// Whether no power menu is over that dialog.
        fn lost_dialog_over_power_menu(self: &ShellController) -> bool;
        /// The numbers of their players, from 1.
        fn lost_players(self: &ShellController) -> QList_i32;
        /// Whether the power menu or a dialog of the system is over the game
        /// without quick access, in whose window they show.
        fn layers_over_game(self: &ShellController) -> bool;
        /// Whether the power menu and the dialog of a critical battery answer
        /// a finger.
        fn system_layers_take_touch(self: &ShellController) -> bool;
        /// In percent; -1 without an output.
        fn volume(self: &ShellController) -> i32;
        fn muted(self: &ShellController) -> bool;
        /// The charge of the console's battery; -1 on a console without one.
        fn battery_percent(self: &ShellController) -> i32;
        fn battery_charging(self: &ShellController) -> bool;
        /// Whether the battery stops charging before it is full.
        fn charge_limited(self: &ShellController) -> bool;
        /// The charge that it stops at then, in percent; -1 when it is not known.
        fn charge_limit(self: &ShellController) -> i32;
        /// Warns of a low battery, then of one almost empty.
        fn battery_tone(self: &ShellController) -> Tone;
        /// In percent; -1 while no panel with a backlight is on.
        fn brightness(self: &ShellController) -> i32;
        /// How long the open game has been played since it started, as
        /// read when quick access last opened over it or it last paused.
        fn session_seconds(self: &ShellController) -> i32;
        /// How long the open game has been played in all, this session
        /// included.
        fn played_seconds(self: &ShellController) -> i32;
        /// The mode the Screen rows show, before it applies.
        fn screen_choice(self: &ShellController) -> DisplayMode;
        /// How the two screens of the game in front share the only display, as
        /// quick access shows it; automatic when it has no Layout row.
        fn screen_layout(self: &ShellController) -> ScreenLayout;
        /// The connectors of the panels of the machine, by which Qt names their
        /// screens.
        fn built_in_panels(self: &ShellController) -> QStringList;
        /// The mode the screens are in.
        fn display_mode(self: &ShellController) -> DisplayMode;
        /// As they stack, from the top, each `{ kind: NoticeKind, tone:
        /// Tone, subject: int, name: string, count: int, others: int }`:
        /// `subject` identifies the notice, and `name` is the game's title,
        /// the display's name or the battery's percentage, empty without one.
        fn notices(self: &ShellController) -> QList_QVariant;
        /// The level of the indicator, or the one it last showed.
        fn indicator_level(self: &ShellController) -> Level;
        /// The value of that level, negative while there is none.
        fn indicator_percent(self: &ShellController) -> i32;
        /// Whether the indicator shows the volume muted.
        fn indicator_muted(self: &ShellController) -> bool;
        /// Whether the level indicator shows, in the place of the notices.
        fn indicator_shown(self: &ShellController) -> bool;
        /// What the eye of the logo does over the picture, around a sleep.
        fn eye_phase(self: &ShellController) -> EyePhase;
        /// The player numbers of the connected controllers, in order.
        fn players(self: &ShellController) -> QList_i32;
        /// Whether the no-controller layer is open, in whose window the critical
        /// battery dialog then shows.
        fn no_controller_open(self: &ShellController) -> bool;
        /// Whether a tap closes that layer.
        fn touch_dismisses(self: &ShellController) -> bool;
        /// Whether the last finger down may act, and scroll: not one that woke
        /// the console, nor after a press.
        fn touch_acts(self: &ShellController) -> bool;
        /// Whether a finger scrolled the focus of home out of view, until a
        /// press.
        fn focus_hidden(self: &ShellController) -> bool;
        fn controller_prompt(self: &ShellController) -> ControllerPrompt;
        /// The name of the controller that the prompt is about; empty without
        /// one.
        fn prompted_controller(self: &ShellController) -> QString;
        fn button_labels(self: &ShellController) -> ButtonLabels;
        /// Whether the right button of that controller confirms, and not the
        /// bottom one.
        fn confirms_right(self: &ShellController) -> bool;
        /// The drawing of that controller, in units of its own: `{ left, top,
        /// width, height: int, shapes: [{ button: ControllerButton, path:
        /// string, fill: DrawingTone, stroke: DrawingTone }], lines: [{ button:
        /// ControllerButton, x, y, turn: int }], directions: { left: bool, row,
        /// group: int }, signs: bool, faceX, faceY, faceRadius, faceLineX,
        /// faceLineY: int }`. The button is -1 for a shape of none, and for the
        /// line of the directions, whose place is as in `controllerButtons`. A
        /// line ends at `x` and `y`, and leaves the level at `turn` unless
        /// undefined. `signs` is whether those on the face buttons are true.
        fn controller_drawing(self: &ShellController) -> QMap_QString_QVariant;
        /// The focused round button of home; `NoButton` while the focus is
        /// elsewhere.
        fn system_focus(self: &ShellController) -> SystemButton;
        /// Whether the first boot shows, under quick access or not.
        fn first_boot_open(self: &ShellController) -> bool;
        /// The step that shows, or showed last.
        fn first_boot_step(self: &ShellController) -> FirstBootStep;
        /// The focused element of the step, from the top. On the date and time step, a `ClockRow`.
        fn first_boot_focus(self: &ShellController) -> i32;
        /// How many new games the USB drives hold; the last step offers to import
        /// them while there are any.
        fn first_boot_games(self: &ShellController) -> i32;
        /// Whether the help on preparing a drive shows over the last step.
        fn first_boot_help(self: &ShellController) -> bool;
        fn first_boot_steps(self: &ShellController) -> i32;
        /// The sizes of the interface, as `InterfaceSize` values.
        fn interface_sizes(self: &ShellController) -> QList_i32;
        fn installer_open(self: &ShellController) -> bool;
        fn installer_step(self: &ShellController) -> InstallerStep;
        /// The focused row or button of the step, from top to bottom; -1
        /// without one.
        fn installer_focus(self: &ShellController) -> i32;
        /// The disks to install on: `{ model, size }`, the model empty when it
        /// is unknown and the size in bytes.
        fn installer_disks(self: &ShellController) -> QList_QVariant;
        /// The place in `installerDisks` of the disk to install on, or -1.
        fn installer_chosen(self: &ShellController) -> i32;
        /// How much of the system is copied, from 0 to 100.
        fn installer_percent(self: &ShellController) -> i32;
        /// Whether the battery is too low to start an installation.
        fn installation_needs_charger(self: &ShellController) -> bool;
        /// The themes, by their names in `bathynomos_design::themes`.
        fn themes(self: &ShellController) -> QStringList;
        /// The one of `themes` that the current profile has.
        fn theme_index(self: &ShellController) -> i32;
        /// The languages of the interface, each in itself.
        fn languages(self: &ShellController) -> QStringList;
        /// The one of `languages` in use.
        fn language_index(self: &ShellController) -> i32;
        /// The connected controllers in the order of their players, each `{ player:
        /// int, name: string, connection: ControllerConnection, responds: bool }`:
        /// `responds` once it was checked in the first boot.
        fn controllers(self: &ShellController) -> QList_QVariant;
        /// The id of the time zone; empty until it is known.
        fn time_zone(self: &ShellController) -> QString;
        /// Whether the network's time sets the clock, and the player does not.
        fn network_sets_clock(self: &ShellController) -> bool;
        /// Whether the time shows in twelve hours.
        fn twelve_hour(self: &ShellController) -> bool;
        /// The regions of the time zones, as `ZoneRegion` values.
        fn zone_regions(self: &ShellController) -> QList_i32;
        /// The focused or open region of `zoneRegions`; -1 while they are closed.
        fn zone_region(self: &ShellController) -> i32;
        /// The cities of the open region, each `{ name: string, offset: int }`, in
        /// minutes from UTC.
        fn zone_cities(self: &ShellController) -> QList_QVariant;
        /// The focused city of `zoneCities`; -1 while they are closed.
        fn zone_city(self: &ShellController) -> i32;
        /// The city of `zoneCities` whose time zone is in use; -1 for none.
        fn zone_current_city(self: &ShellController) -> i32;
        /// The part of the date or the time being edited.
        fn edited_field(self: &ShellController) -> ClockField;
        /// The day, month, year, hour and minute being edited.
        fn edited_values(self: &ShellController) -> QList_i32;
        /// Whether the date being edited has its year first, before the month and the day.
        fn year_first(self: &ShellController) -> bool;
        /// The city of a time zone, `{ name: string, offset: int }`, the offset
        /// that of a Julian day, in minutes from UTC.
        #[qinvokable]
        fn city_of(self: &ShellController, time_zone: &QString, day: i64) -> QMap_QString_QVariant;
        /// Whether the Settings screen shows, under quick access or not.
        fn settings_open(self: &ShellController) -> bool;
        /// Whether Settings only shows the games of a place, for an import that lacks room.
        fn makes_room(self: &ShellController) -> bool;
        fn game_extensions(self: &ShellController) -> QString;
        /// Whether the page "Add" or its list of transfers shows, under quick
        /// access or not.
        fn add_open(self: &ShellController) -> bool;
        /// Whether the list shows in place of the rows.
        fn transfers_open(self: &ShellController) -> bool;
        /// The rows of the page, as `AddRow`.
        fn add_rows(self: &ShellController) -> QList_i32;
        /// A position among these rows; -1 while the list shows.
        fn add_focus(self: &ShellController) -> i32;
        /// How many new games the USB drives hold; -1 while it is not known.
        fn add_new_games(self: &ShellController) -> i32;
        /// How many programs they bring, from recipes, that the console lacks.
        fn add_programs(self: &ShellController) -> i32;
        /// The entries of the page of the downloads while it is open, each
        /// `{ title: string, games: int, cover: string, origin: string,
        /// drive: string, fromDrive: bool, hasOptions: bool, moves: bool, place: int,
        /// state: TransferState, group: TransferGroup, copied: real,
        /// total: real, room: real, free: real, remaining: int, speed: real,
        /// finished: int, added: int }`. `title` is empty for several games,
        /// `origin` for a drive, `drive` for one without a label. `room` is
        /// what it takes on the storage, and `free` what it may take there, -1
        /// while unknown. `remaining` is in seconds and `speed`
        /// in bytes a second, both -1 while unknown. `finished` is the title
        /// that came, -1 for the others, and `added` when it came, in
        /// milliseconds. One that moves a game takes it to `place`, a position
        /// among `gamesDrives`, or -1 for the console and for the others.
        fn transfers(self: &ShellController) -> QList_QVariant;
        /// A position among them; -1 while the list is closed or empty.
        fn transfer_focus(self: &ShellController) -> i32;
        /// What A does on the focused transfer, as `TransferOption`; -1 for none.
        fn transfer_action(self: &ShellController) -> i32;
        /// The bytes a second of the focused transfer over the last minute, a sample
        /// a second, the oldest first.
        fn transfer_speeds(self: &ShellController) -> QList_QVariant;
        fn transfer_options_open(self: &ShellController) -> bool;
        /// The transfer whose options are open, or were last, as in `transfers`.
        fn option_transfer(self: &ShellController) -> QMap_QString_QVariant;
        /// The entries of its options, as `TransferOption`.
        fn transfer_options(self: &ShellController) -> QList_i32;
        /// A position among these entries.
        fn transfer_option_focus(self: &ShellController) -> i32;
        /// Whether the list of the catalogues, or the page of one, shows in place of
        /// the rows of the page "Add".
        fn catalogues_open(self: &ShellController) -> bool;
        /// The catalogues, then those that the drives give the address of, each `{ name:
        /// string, address: string, standing: CatalogueStanding, offers: int, brought:
        /// bool }`: `name` is the address until its server answered, and `brought` tells
        /// that some of what it offers is in the downloads.
        fn catalogues(self: &ShellController) -> QList_QVariant;
        /// A position among them, or their count for the row that adds one; -1 while the
        /// list does not show.
        fn catalogues_focus(self: &ShellController) -> i32;
        /// Whether the page of a catalogue shows.
        fn catalogue_open(self: &ShellController) -> bool;
        /// The catalogue whose page shows, or showed last, as in `catalogues`.
        fn catalogue(self: &ShellController) -> QMap_QString_QVariant;
        /// What it offers, each `{ title: string, app: bool, standing: OfferStanding }`.
        fn catalogue_offers(self: &ShellController) -> QList_QVariant;
        /// A position among them, or their count for the row that removes the catalogue;
        /// -1 while the page does not show.
        fn catalogue_focus(self: &ShellController) -> i32;
        /// The catalogue that the player adds, or added last, `{ name: string, address:
        /// string, server: string, failure: CatalogueFailure }`: `name` is empty until its
        /// server answered, and `server` unless the address leads to another.
        fn added_catalogue(self: &ShellController) -> QMap_QString_QVariant;
        /// Whether "All my games" shows in place of the rows of the page "Add".
        fn elsewhere_open(self: &ShellController) -> bool;
        fn elsewhere_tab(self: &ShellController) -> ElsewhereTab;
        /// Whether the filters may leave some games out of the grids.
        fn elsewhere_filtered(self: &ShellController) -> bool;
        /// Whether this console shares with no other device.
        fn elsewhere_alone(self: &ShellController) -> bool;
        /// The games of the other devices, by their titles, each `{ name: string, cover: url }`.
        fn elsewhere_games(self: &ShellController) -> QList_QVariant;
        /// By their positions, those that are not simply to download, `{ standing:
        /// ElsewhereStanding, share: real }`.
        fn elsewhere_marks(self: &ShellController) -> QMap_QString_QVariant;
        /// The rows of the first tab, each `{ row: ElsewhereRow, first: int, count: int, total:
        /// int }`: its games are `count` from `first` in `elsewhereOrder`, of `total`.
        fn elsewhere_rows(self: &ShellController) -> QList_QVariant;
        /// The positions of the games of these rows, or of the grid.
        fn elsewhere_order(self: &ShellController) -> QList_i32;
        /// The focused tile of each row, `count` for the one after its games.
        fn elsewhere_row_focuses(self: &ShellController) -> QList_i32;
        /// The focused row; -1 in a grid.
        fn elsewhere_row(self: &ShellController) -> i32;
        /// The focused tile, in its row or in the grid; -1 without one.
        fn elsewhere_focus(self: &ShellController) -> i32;
        /// The focused game, `{ name: string, cover: url, system: System, systemName: string, standing:
        /// ElsewhereStanding, holder: { name: string, on: bool, server: bool }, size: real,
        /// versions: [{ size: real, added: int, holder: map, standing: ElsewhereStanding }],
        /// playedOn: string, lastPlayed: int, playSeconds: real, transfer: map }`: without the
        /// three of its play for one that the player never started, and `transfer` as in
        /// `transfers`, while it is there. `system` is -1 for one that is not known, and `systemName` as in
        /// `optionTitle`.
        fn elsewhere_game(self: &ShellController) -> QMap_QString_QVariant;
        /// Whether the page of a game shows over the page.
        fn elsewhere_details_open(self: &ShellController) -> bool;
        /// Whether the player is asked which version of a game to bring.
        fn elsewhere_versions_open(self: &ShellController) -> bool;
        /// The focused one of them.
        fn elsewhere_version_focus(self: &ShellController) -> i32;
        /// The game that both are about, or were last, as `elsewhereGame`.
        fn elsewhere_opened(self: &ShellController) -> QMap_QString_QVariant;
        /// The rows of "My devices", each `{ row: HomeRow, device: map, player: map, on:
        /// bool }`: `device` as `homeDevice`, `player` as `unknownPlayer`, each empty but for the
        /// rows that they are for. The name of this console is that of the device of its row.
        fn my_devices(self: &ShellController) -> QList_QVariant;
        /// The devices taken out that some still accept, each `{ name: string, acceptedBy:
        /// list<string> }`.
        fn removed_devices(self: &ShellController) -> QList_QVariant;
        /// The device of the page open, or that of the last one, `{ name: string, seen: real,
        /// server: bool, undecided: bool, friend: bool, addedBy: string }`: `seen` is in
        /// milliseconds since the Unix epoch, 0 for now and -1 for never.
        fn home_device(self: &ShellController) -> QMap_QString_QVariant;
        /// The rows of its page, as `HomeDeviceAction`.
        fn home_device_rows(self: &ShellController) -> QList_i32;
        /// The devices that it had added, each `{ device: map, stays: bool }`.
        fn added_devices(self: &ShellController) -> QList_QVariant;
        /// How far the stage that adds a device is, `{ step: AddingDeviceStep, name: string,
        /// server: bool, digits: string, failure: AddingDeviceFailure }`.
        fn adding_device(self: &ShellController) -> QMap_QString_QVariant;
        /// What the player chooses from on it, each `{ choice: AddingDeviceChoice, name: string
        /// }`.
        fn adding_choices(self: &ShellController) -> QList_QVariant;
        /// The player that the page open asks about, `{ profile: map, playsHere: bool,
        /// playsOn: string }`: `playsOn` is empty for another console that nothing names.
        fn unknown_player(self: &ShellController) -> QMap_QString_QVariant;
        /// Who they may be, each `{ answer: UnknownPlayerAnswer, profile: map }`.
        fn player_answers(self: &ShellController) -> QList_QVariant;
        /// The saves of the dialog that asks which one to go on from, each `{ holder: string,
        /// written: int, played: int }`: `holder` is empty for this console, `written` in
        /// milliseconds since the Unix epoch and `played` in seconds.
        fn saves_to_choose(self: &ShellController) -> QList_QVariant;
        /// The consoles that a dialog offers to send the game to, each `{ name: string, seen: int
        /// }`, with `seen` as in `homeDevice`.
        fn receivers(self: &ShellController) -> QList_QVariant;
        /// The game that another console sends and that a dialog asks about, as `{ console:
        /// string, title: string, cover: string, size: double }`.
        fn proposed_game(self: &ShellController) -> QMap_QString_QVariant;
        /// Whether the page of the earlier saves of a game is open over its own.
        fn earlier_saves_open(self: &ShellController) -> bool;
        /// A position in `earlierSaves`; -1 while their page is closed.
        fn earlier_saves_focus(self: &ShellController) -> i32;
        /// Those of the current player, each as in `savesToChoose`, the last one replaced first.
        fn earlier_saves(self: &ShellController) -> QList_QVariant;
        /// The one that `ReturnToSaveDialog` is about; it stands while that fades out.
        fn save_to_return_to(self: &ShellController) -> QMap_QString_QVariant;
        /// Whether the current profile turned achievements on.
        fn shows_achievements(self: &ShellController) -> bool;
        /// Whether the page of the achievements of all the games is open, or the list of one of
        /// them over it.
        fn achievements_open(self: &ShellController) -> bool;
        /// 0 for all the games, then a position in `achievementGames` plus 1.
        fn achievements_focus(self: &ShellController) -> i32;
        /// Those of the focused game or of all of them, the last one first, each as in
        /// `achievementList` with its `game`.
        fn latest_unlocks(self: &ShellController) -> QList_QVariant;
        /// Whether what follows was read, up to `achievementsSigningIn`.
        fn achievements_known(self: &ShellController) -> bool;
        /// Of all the games: `{ unlocked: int, total: int, finished: int }`, with the number of
        /// games whose achievements are all unlocked.
        fn achievement_counts(self: &ShellController) -> QMap_QString_QVariant;
        /// The games that have achievements, the last played first, each `{ game: int, system:
        /// System, systemName: string, unlocked: int, total: int }`.
        fn achievement_games(self: &ShellController) -> QList_QVariant;
        /// The picture of the profile whose achievements show, as `avatarSource` takes it.
        fn achievements_avatar(self: &ShellController) -> QString;
        /// The name of the account that a profile has its achievements with; empty without one.
        fn achievements_account(self: &ShellController) -> QString;
        /// Whether the service no longer takes that account.
        fn achievements_account_refused(self: &ShellController) -> bool;
        fn achievements_signing_in(self: &ShellController) -> bool;
        /// Whether the achievements of one game show, over its page or that of all of them.
        fn achievement_list_open(self: &ShellController) -> bool;
        fn achievement_list_game(self: &ShellController) -> i32;
        /// Each `{ title: string, description: string, picture: url, locked: bool, unlocked:
        /// double, value: int, target: int }`: `unlocked` is in milliseconds since the Unix
        /// epoch, 0 when unknown, and `target` 0 when nothing tells how far the player is.
        fn achievement_list(self: &ShellController) -> QList_QVariant;
        /// Of the game whose page is open: `{ unlocked: int, total: int }`.
        fn game_achievement_counts(self: &ShellController) -> QMap_QString_QVariant;
        /// A position in `achievementList`; -1 while it is closed.
        fn achievement_focus(self: &ShellController) -> i32;
        fn starts_without_save(self: &ShellController) -> bool;
        fn further_console(self: &ShellController) -> QString;
        fn import_open(self: &ShellController) -> bool;
        fn import_step(self: &ShellController) -> ImportStep;
        fn import_drives(self: &ShellController) -> QList_QVariant;
        fn import_drive(self: &ShellController) -> QString;
        fn import_checked(self: &ShellController) -> i32;
        fn import_scan(self: &ShellController) -> i32;
        fn import_found(self: &ShellController) -> i32;
        fn import_new(self: &ShellController) -> i32;
        fn import_included(self: &ShellController) -> QList_bool;
        fn import_focus(self: &ShellController) -> i32;
        fn import_selected(self: &ShellController) -> i32;
        fn import_selected_bytes(self: &ShellController) -> f64;
        fn import_needed_bytes(self: &ShellController) -> f64;
        fn import_free_bytes(self: &ShellController) -> f64;
        fn import_fits(self: &ShellController) -> bool;
        fn import_games(self: &ShellController) -> i32;
        fn import_copying(self: &ShellController) -> i32;
        fn import_index(self: &ShellController) -> i32;
        fn import_copied_bytes(self: &ShellController) -> f64;
        fn import_total_bytes(self: &ShellController) -> f64;
        fn import_remaining_seconds(self: &ShellController) -> i32;
        /// Whether the row that makes room for the games shows.
        fn import_manages_storage(self: &ShellController) -> bool;
        fn import_storage_focused(self: &ShellController) -> bool;
        fn imports_to_drive(self: &ShellController) -> bool;
        fn import_lost_drive(self: &ShellController) -> bool;
        fn import_imported(self: &ShellController) -> i32;
        /// The games of the console that changed, when nothing else was imported.
        fn import_updated(self: &ShellController) -> i32;
        fn import_already(self: &ShellController) -> i32;
        /// The games that joined the transfers to wait for the player.
        fn import_held(self: &ShellController) -> i32;
        fn import_failures(self: &ShellController) -> i32;
        fn import_first_line(self: &ShellController) -> i32;
        /// What the console has of the program of each recipe listed, as
        /// `ProgramStanding`.
        fn import_programs(self: &ShellController) -> QList_i32;
        /// The catalogues that the drive gives the address of, each `{ address: string, added:
        /// bool }`.
        fn import_catalogues(self: &ShellController) -> QList_QVariant;
        /// The game of the library that each game found goes into; -1 for a new game.
        fn import_goes_into(self: &ShellController) -> QList_i32;
        /// Whether the player may say which game the focused game found is for.
        fn found_may_go_into_a_game(self: &ShellController) -> bool;
        /// The game found that `destinations` is about.
        fn destination_find(self: &ShellController) -> i32;
        /// The games that it may go into, and -1 for a new one.
        fn destinations(self: &ShellController) -> QList_i32;
        fn destination_focus(self: &ShellController) -> i32;
        /// The recipe whose page is open, or was last: `{ title: string, app: bool,
        /// ofBathynomos: bool, catalogue: string, version: string, licence: string, build: ProgramBuild,
        /// builder: string, publishers: string, network: bool, drives: bool,
        /// playerName: bool, bytes: real, installed: bool, updates: bool, older: bool,
        /// refusal: NoticeKind, refusalName: string, said: string, choosing: string }`.
        /// `ofBathynomos` tells one of BathynomOS's own apps, `catalogue` is the name of the one
        /// that offers it, empty for another origin, `licence` is empty for several,
        /// `refusal` is -1 when the program can be installed, and `choosing` is the
        /// label of the file whose list is open.
        fn recipe(self: &ShellController) -> QMap_QString_QVariant;
        /// The files that the player supplies: `{ label: string, name: string,
        /// optional: bool, offered: bool }`. `name` is empty until one is chosen, and
        /// `offered` tells whether there is any to choose.
        fn recipe_files(self: &ShellController) -> QList_QVariant;
        /// What can be supplied for the file whose list is open: `{ name: string, from:
        /// SupplyFrom, game: string, checked: bool }`.
        fn recipe_supplies(self: &ShellController) -> QList_QVariant;
        /// On the page 0 for the button and then the files, or a position in the list
        /// that is open.
        fn recipe_focus(self: &ShellController) -> i32;
        /// The profiles, oldest first, each `{ number: int, name: string, avatar:
        /// string }`: `number` is that of a default name, 0 for a `name` the
        /// player chose; `avatar` names its picture, for `avatarSource`, and is
        /// empty without one.
        fn profiles(self: &ShellController) -> QList_QVariant;
        /// The current one's place in `profiles`.
        fn current_profile(self: &ShellController) -> i32;
        /// Whether the Profiles screen shows, under quick access or not.
        fn profiles_open(self: &ShellController) -> bool;
        fn profiles_place(self: &ShellController) -> ProfilesPlace;
        /// The focused tile: a place in `profiles`, or their number for "Add a
        /// profile".
        fn profile_focus(self: &ShellController) -> i32;
        /// The profile whose tile shows the spinner, while the change to it
        /// waits for a game to end; -1 for none.
        fn profile_spinner(self: &ShellController) -> i32;
        /// Whether the row of profiles ends with "Add a profile".
        fn add_profile_tile(self: &ShellController) -> bool;
        /// The profile that the page, the pictures or the dialog is about, as in
        /// `profiles`; it stands while they fade out.
        fn chosen_profile(self: &ShellController) -> QMap_QString_QVariant;
        /// The rows of its page, as `ProfileRow` values.
        fn profile_rows(self: &ShellController) -> QList_i32;
        /// The focused row of `profileRows`.
        fn profile_row_focus(self: &ShellController) -> i32;
        /// The tabs of the pictures, by the names of their collections.
        fn avatar_tabs(self: &ShellController) -> QStringList;
        /// The one that shows: a place in `avatarTabs`.
        fn avatar_tab(self: &ShellController) -> i32;
        /// The focused picture: a place in the pictures of `avatarTab`.
        fn avatar_focus(self: &ShellController) -> i32;
        /// The name of the picture that has the mark, the one the profile has or
        /// the one chosen for a new profile; empty for none.
        fn avatar_marked(self: &ShellController) -> QString;
        /// Where the focus is on the Settings screen.
        fn settings_place(self: &ShellController) -> SettingsPlace;
        fn update_step(self: &ShellController) -> UpdateStep;
        /// The version offered, being applied or ready.
        fn update_version(self: &ShellController) -> QString;
        /// How far the update is; -1 unless it is being applied.
        fn update_percent(self: &ShellController) -> i32;
        /// Whether the battery is too low to start an update.
        fn update_needs_charger(self: &ShellController) -> bool;
        /// Whether the only update there is, on a drive, is damaged.
        fn update_damaged(self: &ShellController) -> bool;
        /// Whether the update offered or being applied comes from the network.
        fn update_online(self: &ShellController) -> bool;
        fn update_search(self: &ShellController) -> UpdateSearch;
        fn update_end(self: &ShellController) -> UpdateEnd;
        /// The section whose rows show.
        fn settings_section(self: &ShellController) -> SettingsSection;
        /// The rows of that section, as `SettingsRow` values.
        fn settings_rows(self: &ShellController) -> QList_i32;
        /// The row of `settingsRows` that has the focus, or takes it when the
        /// focus enters the rows; -1 for none.
        fn settings_focus(self: &ShellController) -> i32;
        /// The focused row of the page that shows, one of `languages` or a
        /// `ClockRow`, that of the connection or the one that forgets of a
        /// network, or button of a stage, from 0; -1 on a page without any and
        /// off the pages.
        fn settings_page_focus(self: &ShellController) -> i32;
        /// The "Interface size" setting.
        fn interface_size(self: &ShellController) -> InterfaceSize;
        /// Its factor, the `uiScale` of every window's `Metrics`.
        fn ui_scale(self: &ShellController) -> f64;
        /// The "Screen off after" setting, in minutes; 0 for never.
        fn screen_off_minutes(self: &ShellController) -> i32;
        /// How long before the console sleeps while its own screen shows the
        /// picture, in minutes; 0 for never.
        fn sleep_minutes(self: &ShellController) -> i32;
        /// The same, while an external display shows it.
        fn sleep_on_tv_minutes(self: &ShellController) -> i32;
        /// How games' pixels are drawn.
        fn picture(self: &ShellController) -> Picture;
        /// What fills the screen around a game's picture.
        fn surround(self: &ShellController) -> Surround;
        /// Whether a game's picture is stretched to the whole screen.
        fn fill_screen(self: &ShellController) -> bool;
        /// What text entry asks for, or asked for last once it is closed.
        fn text_subject(self: &ShellController) -> TextSubject;
        /// Which button confirms, as the player chose it.
        fn confirm_choice(self: &ShellController) -> ConfirmChoice;
        /// Where a console's buttons are on the player's controller.
        fn buttons_in_games(self: &ShellController) -> ButtonLayout;
        /// Whether the interface has sounds.
        fn interface_sounds(self: &ShellController) -> bool;
        /// What players call the arrangement of the on-screen keyboard.
        fn keyboard_layout(self: &ShellController) -> QString;
        /// The physical keyboard the player named.
        fn physical_keyboard(self: &ShellController) -> PhysicalKeyboard;
        /// The choices of the list of physical keyboards, in their order.
        fn physical_keyboards(self: &ShellController) -> QList_i32;
        /// The layout that physical keyboards type, and its variant, as
        /// xkeyboard-config names them.
        fn xkb_layout(self: &ShellController) -> QString;
        fn xkb_variant(self: &ShellController) -> QString;
        /// The letters of the on-screen keyboard, a string for each row.
        fn keyboard_letters(self: &ShellController) -> QStringList;
        /// Whether games may make controllers vibrate.
        fn vibration(self: &ShellController) -> bool;
        /// Whether the player wants the built-in keyboard off while it is
        /// folded back.
        fn turn_off_folded_keyboard(self: &ShellController) -> bool;
        /// Whether the built-in keyboards are off.
        fn built_in_keyboards_off(self: &ShellController) -> bool;
        /// Whether the interface fades where it would move.
        fn reduced_motion(self: &ShellController) -> bool;
        /// Whether the console looks for updates online by itself.
        fn look_for_updates(self: &ShellController) -> bool;
        /// The sections of the Settings screen, as `SettingsSection` values.
        fn settings_sections(self: &ShellController) -> QList_i32;
        /// Whether the wired connection is on.
        fn wired_on(self: &ShellController) -> bool;
        /// Whether a cable connects the console.
        fn wired_connected(self: &ShellController) -> bool;
        fn wifi_on(self: &ShellController) -> bool;
        /// Whether a switch of the device keeps Wi-Fi off.
        fn wifi_blocked(self: &ShellController) -> bool;
        /// Whether there is no Wi-Fi for want of the files that only ChromeOS has.
        fn wifi_lacks_files(self: &ShellController) -> bool;
        /// Whether the console is connected by Wi-Fi.
        fn wifi_connected(self: &ShellController) -> bool;
        /// The networks of the rows, in their order, as maps: `name`,
        /// `signal` from 1 to 3 (0 out of range), `standing` (a
        /// `NetworkStanding`), `known` and `secured`.
        fn networks(self: &ShellController) -> QList_QVariant;
        fn network_search(self: &ShellController) -> NetworkSearch;
        /// The name of the network that the player joins, or joined last.
        fn joined_network(self: &ShellController) -> QString;
        /// Whether the join under way still looks for the name typed.
        fn looks_for_name(self: &ShellController) -> bool;
        /// Why the join failed.
        fn join_error(self: &ShellController) -> JoinError;
        /// The games on the console, the largest first.
        fn storage_games(self: &ShellController) -> QList_i32;
        /// The games, of the console or of a drive, that nothing on the console runs.
        fn unrun_games(self: &ShellController) -> QList_i32;
        /// What each of them takes, in bytes.
        fn storage_games_sizes(self: &ShellController) -> QList_f64;
        /// What the saves take, what the rest does, what is free, and the size of
        /// the storage, in bytes; -1 until it is measured.
        fn storage_saves(self: &ShellController) -> f64;
        fn storage_other(self: &ShellController) -> f64;
        /// What the saves carried for the other devices of the home take, in bytes.
        fn storage_carried(self: &ShellController) -> f64;
        fn storage_free(self: &ShellController) -> f64;
        fn storage_total(self: &ShellController) -> f64;
        fn storage_room(self: &ShellController) -> StorageRoom;
        /// The saves of the games that are not on the console, as maps: `title`,
        /// empty when it is lost, `size` and `profile`, as in `profiles`.
        fn kept_saves(self: &ShellController) -> QList_QVariant;
        /// The one that `DeleteSaveDialog` is about; it stands while that fades
        /// out.
        fn asked_save(self: &ShellController) -> QMap_QString_QVariant;
        /// Whether that save may be deleted on the other devices of the home too.
        fn asked_save_is_shared(self: &ShellController) -> bool;
        /// The games whose drive is not connected.
        fn away_games(self: &ShellController) -> QList_i32;
        /// The drives that keep games, as maps: `name`, empty when it is not known,
        /// `size`, `connected`, `damaged`, `free`, -1 until it is known, `action`, a
        /// `DriveAction`, and `games`, the largest first.
        fn games_drives(self: &ShellController) -> QList_QVariant;
        /// The one whose page shows, which stands while that fades out; -1 for none.
        fn page_drive(self: &ShellController) -> i32;
        /// The one that new games go to; -1 for the console.
        fn new_games_drive(self: &ShellController) -> i32;
        /// The disks that can be erased to keep games, as maps: `name` and `size`,
        /// as for the drives, `preparing`, and `foreign`, whether it holds games that the
        /// console does not know.
        fn disks(self: &ShellController) -> QList_QVariant;
        /// The one that `PrepareDriveDialog` is about; it stands while that fades
        /// out.
        fn asked_disk(self: &ShellController) -> QMap_QString_QVariant;
        /// `name` and `size` of the drive that `ForgetDriveDialog` is about, which
        /// stands likewise.
        fn forgotten_drive(self: &ShellController) -> QMap_QString_QVariant;
        fn developer_mode(self: &ShellController) -> bool;
        /// The engines that the player installed, as maps: `name`, `systems`, a list of
        /// maps of a `system` and the `name` that the engine gives it, empty for one that
        /// BathynomOS knows, `network`, whether it uses the network, `problem` (an
        /// `EngineProblem`), and `other`, the engine that takes the same games, for that
        /// problem.
        fn engines(self: &ShellController) -> QList_QVariant;
        /// The systems that several engines run, as maps: `system`, and `engine`, the name
        /// of the one that runs its games, empty for BathynomOS's own.
        fn chosen_engines(self: &ShellController) -> QList_QVariant;
        /// Those on the USB drives, as maps: `name` and `systems`, as above, `size` in
        /// bytes, `failure` (an `ImportFailure`), or -1 when it can be added, `copied` and
        /// `total`, in bytes, or -1 unless it is copied, and `held`, whether the open game
        /// keeps it from replacing the one installed.
        fn found_engines(self: &ShellController) -> QList_QVariant;
        fn engine_drives(self: &ShellController) -> EngineDrives;
        /// The engine whose page shows, as in `engines`, with `size`, in bytes or -1
        /// until it is measured, `measurable`, false once that failed, `held`, whether the
        /// open game keeps it, `takesFiles`, and `copied` and `total`, in bytes, or -1
        /// unless files are copied for it.
        fn shown_engine(self: &ShellController) -> QMap_QString_QVariant;
        fn engine_files_page(self: &ShellController) -> EngineFilesPage;
        /// The name of the folder shown; empty for that of a drive without a name, or
        /// without a folder.
        fn engine_folder(self: &ShellController) -> QString;
        /// The drives, or what the folder holds, as maps: `name`, which may be empty for a
        /// drive, `folder`, `size` in bytes or -1, `chosen`, and `failure` (an
        /// `ImportFailure`), why the last import left the file out, or -1.
        fn engine_files(self: &ShellController) -> QList_QVariant;
        /// That in focus; empty when none is.
        fn focused_file(self: &ShellController) -> QMap_QString_QVariant;
        fn chosen_files(self: &ShellController) -> i32;
        fn chosen_files_size(self: &ShellController) -> f64;
        /// What `EngineDialog` asks, and the engine it is about; they stand while it
        /// fades out.
        fn engine_question(self: &ShellController) -> EngineQuestion;
        fn asked_engine(self: &ShellController) -> QString;
        /// Whether that engine, one that is added or replaces another, uses the network.
        fn asked_engine_network(self: &ShellController) -> bool;
        /// Whether the album or its player shows, under quick access or not.
        fn album_open(self: &ShellController) -> bool;
        fn album_state(self: &ShellController) -> AlbumState;
        /// How many pictures the album holds.
        fn album_pictures(self: &ShellController) -> i32;
        fn album_bytes(self: &ShellController) -> f64;
        /// Another number each time the pictures change: what the functions below return
        /// for a picture may then differ.
        fn album_revision(self: &ShellController) -> i32;
        /// The focused picture, which the player shows.
        fn album_focus(self: &ShellController) -> i32;
        /// Whether the player selects pictures.
        fn album_selecting(self: &ShellController) -> bool;
        /// For each picture, whether it is picked; empty unless the player selects.
        fn album_picked(self: &ShellController) -> QList_bool;
        /// How many pictures the options and the dialogs are about.
        fn album_targets(self: &ShellController) -> i32;
        /// The focused row of the options, "Copy" then "Delete"; -1 while they are
        /// closed.
        fn album_option_focus(self: &ShellController) -> i32;
        /// Why no picture can be copied, as the `NoticeKind` that says it; -1 when
        /// some can.
        fn album_copy_refusal(self: &ShellController) -> i32;
        /// The USB drives to copy to, as maps: `label`, which may be empty, and
        /// `bytes`.
        fn album_drives(self: &ShellController) -> QList_QVariant;
        /// The focused one of the list of drives; -1 while it is closed.
        fn album_drive_focus(self: &ShellController) -> i32;
        /// Whether the player shows a picture.
        fn picture_open(self: &ShellController) -> bool;
        /// Whether it shows the name of the picture and the hints.
        fn picture_controls(self: &ShellController) -> bool;
        /// The copy, whose end stands while its dialog fades out.
        fn album_copy_state(self: &ShellController) -> AlbumCopyState;
        fn album_copy_pictures(self: &ShellController) -> i32;
        fn album_copied_bytes(self: &ShellController) -> f64;
        /// The bytes to copy; 0 until the drive is ready.
        fn album_copy_bytes(self: &ShellController) -> f64;
        /// Whether the drive of a copy that ended cannot be removed yet.
        fn album_drive_in_use(self: &ShellController) -> bool;
        fn airplane_mode(self: &ShellController) -> bool;
        /// Whether Bluetooth is to be on, which only airplane mode changes.
        fn bluetooth_on(self: &ShellController) -> bool;
        /// Whether the player acts through Bluetooth, which stays on then.
        fn bluetooth_needed(self: &ShellController) -> bool;
        /// The controllers and keyboards paired, in the order of their rows,
        /// as maps: `name`, `kind` (a `DeviceKind`), `connected`, and `player`,
        /// the number of a controller that plays, or 0.
        fn devices(self: &ShellController) -> QList_QVariant;
        /// The headphones and speakers paired, likewise.
        fn headphones(self: &ShellController) -> QList_QVariant;
        /// The devices in pairing mode, as maps: `name`, `kind` (a
        /// `DeviceKind`) and `state` (a `FoundState`).
        fn found_devices(self: &ShellController) -> QList_QVariant;
        /// The place in it of the focused one; -1 for none.
        fn found_focus(self: &ShellController) -> i32;
        fn pairing_hint(self: &ShellController) -> PairingHint;
        /// The name of the device whose pairing asks for a code, and the code.
        fn coded_device(self: &ShellController) -> QString;
        fn pairing_code(self: &ShellController) -> QString;
        /// The controllers connected otherwise than as a paired device, in the
        /// order of their rows, as maps: `player`, `name`, `battery` in
        /// percent, or -1, and `labels` (a `ButtonLabels`).
        fn unpaired_controllers(self: &ShellController) -> QList_QVariant;
        /// `ControllerPageRow` values, those of the page of the focused
        /// controller or device.
        fn controller_page_rows(self: &ShellController) -> QList_i32;
        /// The controller of the focused row, or that its device is, as one of
        /// them; empty for none.
        fn focused_controller(self: &ShellController) -> QMap_QString_QVariant;
        /// The game to close before a controller can be tested or that game
        /// removed, -1 without one, and whether it is closing.
        fn blocker(self: &ShellController) -> i32;
        fn blocker_closes(self: &ShellController) -> bool;
        /// How many numbers the order being chosen gives; 0 while none is.
        fn player_order_length(self: &ShellController) -> i32;
        /// The names of the controllers that took the first ones.
        fn player_order(self: &ShellController) -> QStringList;
        /// The buttons that the controller tested holds, as
        /// `ControllerButton` values.
        fn test_held(self: &ShellController) -> QList_i32;
        /// In percent: the left stick across, positive to the right, and up,
        /// then the right one, L2 and R2.
        fn test_axes(self: &ShellController) -> QList_i32;
        /// The version of the system; empty when unknown.
        fn console_version(self: &ShellController) -> QString;
        /// What the console is made of, `{ name: string, licences: list<string> }` each,
        /// once its list was opened.
        fn components(self: &ShellController) -> QList_QVariant;
        /// The paragraphs of the licences that show; an empty one is between two texts.
        fn licence_text(self: &ShellController) -> QStringList;
        /// The processor's name; empty when unknown.
        fn processor(self: &ShellController) -> QString;
        /// The memory as sold; 0 when unknown.
        fn memory_gb(self: &ShellController) -> i32;
        /// Text entry over home, and whether it is open.
        fn text_entry(self: &ShellController) -> *mut TextEntryView;
        /// The keyboard over a program, and whether it is open.
        fn program_keyboard(self: &ShellController) -> *mut TextEntryView;
        /// Whether it is at the top of the screen.
        fn program_keyboard_at_top(self: &ShellController) -> bool;

        #[qsignal]
        fn program_keyboard_at_top_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn screen_changed(self: Pin<&mut ShellController>);
        /// `locale` and `translation` changed.
        #[qsignal]
        fn language_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn theme_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn recent_games_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn coming_games_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn transfer_speeds_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn download_share_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn free_space_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn recent_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn recent_slots_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_tile_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_games_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_apps_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_tabs_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_tab_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_order_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn library_total_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn platforms_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn sorting_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn components_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn licence_text_changed(self: Pin<&mut ShellController>);
        /// `Effect::ScrollText`: by a page, or else by a line.
        #[qsignal]
        fn text_scroll_requested(self: Pin<&mut ShellController>, page: bool, forward: bool);
        /// `Effect::ShowLetter`.
        #[qsignal]
        fn letter_reached(self: Pin<&mut ShellController>, letter: &QString);
        #[qsignal]
        fn library_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn suspended_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn session_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn session_installer_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn save_error_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn launched_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn spinner_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn launch_is_long_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn launch_cancellable_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn home_dialog_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn home_dialog_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn menu_dialog_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn menu_dialog_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn dialog_target_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn options_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn options_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn option_entries_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn option_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn option_title_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn additions_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn buttons_page_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn menu_over_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn menu_entries_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn menu_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn discs_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn request_pending_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn writing_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn power_rows_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn power_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn critical_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn system_layer_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn critical_in_front_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn critical_seconds_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn critical_request_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn critical_over_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn lost_dialog_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn lost_dialog_over_power_menu_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn lost_players_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn layers_over_game_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn system_layers_take_touch_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn volume_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn muted_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn battery_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn brightness_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn session_seconds_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn played_seconds_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn screen_choice_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn screen_layout_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn built_in_panels_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn display_mode_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn notices_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn indicator_level_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn indicator_percent_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn indicator_muted_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn indicator_shown_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn eye_phase_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn players_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn no_controller_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn touch_dismisses_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn touch_acts_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn focus_hidden_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn controller_prompt_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn prompted_controller_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn button_labels_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn controller_drawing_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn confirms_right_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn text_subject_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn confirm_choice_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn system_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn first_boot_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn first_boot_step_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn first_boot_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn first_boot_games_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn first_boot_help_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn installer_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn controllers_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn time_zone_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn network_sets_clock_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn twelve_hour_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn zone_regions_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn zone_region_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn zone_cities_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn zone_city_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn zone_current_city_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn edited_field_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn edited_values_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn year_first_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_open_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn add_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn catalogues_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn catalogue_offers_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn my_devices_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn saves_to_choose_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn earlier_saves_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn achievements_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn achievements_place_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn achievement_list_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn achievement_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn sending_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn elsewhere_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn elsewhere_games_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn elsewhere_marks_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn elsewhere_order_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn starts_without_save_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn further_console_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn import_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn profiles_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_place_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn update_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_section_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_rows_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_sections_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn devices_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn connected_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn test_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn storage_changed(self: Pin<&mut ShellController>);

        #[qsignal]
        fn drives_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn engines_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn engine_files_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn album_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn network_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn settings_page_focus_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn interface_size_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn ui_scale_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn screen_off_minutes_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn sleep_minutes_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn sleep_on_tv_minutes_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn picture_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn surround_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn fill_screen_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn buttons_in_games_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn interface_sounds_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn keyboard_layout_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn physical_keyboard_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn xkb_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn vibration_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn turn_off_folded_keyboard_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn built_in_keyboards_off_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn reduced_motion_changed(self: Pin<&mut ShellController>);
        #[qsignal]
        fn look_for_updates_changed(self: Pin<&mut ShellController>);

        /// The focused element was pressed and acts. Comes before the change
        /// it makes, while the element still has the focus.
        #[qsignal]
        fn element_pressed(self: Pin<&mut ShellController>);
        /// `Effect::Boundary`.
        #[qsignal]
        fn boundary_reached(self: Pin<&mut ShellController>, direction: Direction);
        /// `Effect::LevelBoundary`.
        #[qsignal]
        fn level_boundary_reached(self: Pin<&mut ShellController>, direction: Direction);
        /// `Effect::ShowHome`.
        #[qsignal]
        fn home_requested(self: Pin<&mut ShellController>);
        /// `Effect::ShowGame`.
        #[qsignal]
        fn game_requested(self: Pin<&mut ShellController>, instance: &QString);
        /// `Effect::MapMenu` (true) and `Effect::UnmapMenu` (false).
        #[qsignal]
        fn menu_requested(self: Pin<&mut ShellController>, mapped: bool);
        /// `Effect::MapNoController` (true) and `Effect::UnmapNoController`
        /// (false).
        #[qsignal]
        fn no_controller_requested(self: Pin<&mut ShellController>, mapped: bool);
        /// `Effect::MapKeyboard` (true) and `Effect::UnmapKeyboard` (false).
        #[qsignal]
        fn keyboard_requested(self: Pin<&mut ShellController>, mapped: bool);
        /// A press of `Effect::Type`: the key of `keymap` that does it, by its
        /// evdev code, and the character it types, if any.
        #[qsignal]
        fn typed(self: Pin<&mut ShellController>, character: &QString, code: u32, shift: bool);
        /// `Effect::MapNotices` (true) and `Effect::UnmapNotices` (false).
        #[qsignal]
        fn notices_requested(self: Pin<&mut ShellController>, mapped: bool);
        /// `Effect::ConfigureDisplays`.
        #[qsignal]
        fn displays_requested(
            self: Pin<&mut ShellController>,
            serial: u32,
            enabled: &QList_u32,
            primary: u32,
        );
        /// `Effect::ArrangeScreens`: how the screens of a game share one
        /// display, the first one there, and the first one of two displays.
        #[qsignal]
        fn game_screens_requested(
            self: Pin<&mut ShellController>,
            instance: &QString,
            layout: ScreenLayout,
            first_together: u32,
            first_apart: u32,
        );
        /// `Effect::LightDisplay`.
        #[qsignal]
        fn light_requested(
            self: Pin<&mut ShellController>,
            display: u32,
            light: DisplayLight,
            undimmed: bool,
        );
        /// What games see for each button of the controllers with `labels`
        /// changed: `GameButton` values, one per button.
        #[qsignal]
        fn game_buttons_requested(
            self: Pin<&mut ShellController>,
            labels: ButtonLabels,
            buttons: &QList_u32,
        );
        /// `Effect::StopVibration`.
        #[qsignal]
        fn vibration_stop_requested(self: Pin<&mut ShellController>);
        /// `Effect::StartTest`.
        #[qsignal]
        fn test_requested(self: Pin<&mut ShellController>, controller: u32);
        /// `Effect::StopTest`.
        #[qsignal]
        fn test_over(self: Pin<&mut ShellController>);
        /// `Effect::SetPlayerOrder`.
        #[qsignal]
        fn player_order_requested(self: Pin<&mut ShellController>, controllers: &QList_u32);
        /// The next `Input::Tick` is due in `delay_ms`.
        #[qsignal]
        fn tick_scheduled(self: Pin<&mut ShellController>, delay_ms: i32);
        /// No `Input::Tick` is due.
        #[qsignal]
        fn tick_cancelled(self: Pin<&mut ShellController>);
        /// Before `Input::Tick`, while a button is held.
        #[qsignal]
        fn input_sync_requested(self: Pin<&mut ShellController>);
        /// `Effect::LoadScreens`.
        #[qsignal]
        fn library_opened(self: Pin<&mut ShellController>);
        /// The library cannot be opened: the shell has nothing to offer.
        #[qsignal]
        fn start_failed(self: Pin<&mut ShellController>);

        /// The title of the game of this index.
        #[qinvokable]
        fn title_name(self: &ShellController, game: i32) -> QString;
        /// Whether the game of this index is an app, which has words of its own.
        #[qinvokable]
        fn title_is_app(self: &ShellController, game: i32) -> bool;
        /// The bytes that the game of this index takes.
        #[qinvokable]
        fn title_size(self: &ShellController, game: i32) -> f64;
        /// The cover of the game of this index, a local file; empty for a
        /// game without one.
        #[qinvokable]
        fn title_cover(self: &ShellController, game: i32) -> QUrl;
        /// The names of the pictures of a tab, in the order they show.
        #[qinvokable]
        fn avatars_of(self: &ShellController, tab: i32) -> QStringList;
        /// The file of the picture of this name; empty for a name that this
        /// version does not know.
        #[qinvokable]
        fn avatar_source(self: &ShellController, name: &QString) -> QUrl;
        /// The file of the picture of a theme, by its place in `themes`; empty for
        /// one without a picture.
        #[qinvokable]
        fn theme_source(self: &ShellController, theme: i32) -> QUrl;
        /// Whether the interface is light with that theme.
        #[qinvokable]
        fn theme_is_light(self: &ShellController, theme: i32) -> bool;
        /// The opacity of that picture over the background of the screens.
        #[qinvokable]
        fn theme_opacity(self: &ShellController, theme: i32) -> f64;
        /// The columns the view lays out in the library grid, and the rows that
        /// show in full.
        #[qinvokable]
        fn set_library_grid(self: Pin<&mut ShellController>, columns: i32, rows: i32);
        /// Whether the interface has the layout of a narrow screen, on which the
        /// focus moves otherwise.
        #[qinvokable]
        fn set_narrow(self: Pin<&mut ShellController>, narrow: bool);
        /// `Input::Portrait`.
        #[qinvokable]
        fn set_portrait(self: Pin<&mut ShellController>, portrait: bool);
        /// The places in `platforms` of those that have a name, in the order of their names.
        #[qinvokable]
        fn set_platform_order(self: Pin<&mut ShellController>, platforms: &QList_i32);
        /// The name of the component of this index.
        #[qinvokable]
        fn component_name(self: &ShellController, component: i32) -> QString;
        /// The licences of the component of this index.
        #[qinvokable]
        fn component_licences(self: &ShellController, component: i32) -> QStringList;
        /// Whether each end of the page of text open shows, once the view laid it out or
        /// scrolled it.
        #[qinvokable]
        fn text_scrolled(self: Pin<&mut ShellController>, start: bool, end: bool);
        /// The number of columns the view lays out in the grid of pictures.
        #[qinvokable]
        fn set_avatar_columns(self: Pin<&mut ShellController>, columns: i32);
        /// The columns of the grid of the album, and the rows it shows whole.
        #[qinvokable]
        fn set_album_layout(self: Pin<&mut ShellController>, columns: i32, rows: i32);
        /// The title of the game of a picture; empty when nothing tells it.
        #[qinvokable]
        fn album_title(self: &ShellController, picture: i32) -> QString;
        /// When a picture was taken, in milliseconds since 1970.
        #[qinvokable]
        fn album_moment(self: &ShellController, picture: i32) -> f64;
        /// The file of the small version of a picture, which may be missing.
        #[qinvokable]
        fn album_thumbnail(self: &ShellController, picture: i32) -> QUrl;
        /// The file of a picture.
        #[qinvokable]
        fn album_picture(self: &ShellController, picture: i32) -> QUrl;
        /// How the view words the name of a player who chose none, `%1` its
        /// number.
        #[qinvokable]
        fn set_default_name(self: Pin<&mut ShellController>, wording: &QString);
        /// The title of a game found on the drive.
        #[qinvokable]
        fn found_title(self: &ShellController, found: i32) -> QString;
        #[qinvokable]
        fn found_kind(self: &ShellController, found: i32) -> TitleKind;
        /// The place of the game found on the drive that an update or an add-on found there
        /// is for; -1 for none.
        #[qinvokable]
        fn found_with(self: &ShellController, found: i32) -> i32;
        /// The bytes of a game found on the drive.
        #[qinvokable]
        fn found_bytes(self: &ShellController, found: i32) -> f64;
        /// Whether a game found on the drive is on the console already.
        #[qinvokable]
        fn found_on_console(self: &ShellController, found: i32) -> bool;
        /// Whether the console runs a game found on the drive, as far as is known.
        #[qinvokable]
        fn found_runs(self: &ShellController, found: i32) -> bool;
        /// The address of the cover of a game found on the drive; empty
        /// without one.
        #[qinvokable]
        fn found_cover(self: &ShellController, found: i32) -> QString;
        /// The title of the program of a recipe found on the drive.
        #[qinvokable]
        fn program_title(self: &ShellController, found: i32) -> QString;
        /// The bytes of its downloads.
        #[qinvokable]
        fn program_bytes(self: &ShellController, found: i32) -> f64;
        /// The address of its cover; empty without one.
        #[qinvokable]
        fn program_cover(self: &ShellController, found: i32) -> QString;
        /// The name of a file that was not imported.
        #[qinvokable]
        fn failure_name(self: &ShellController, failure: i32) -> QString;
        /// For a game in an archive, its name there.
        #[qinvokable]
        fn failure_entry(self: &ShellController, failure: i32) -> QString;
        #[qinvokable]
        fn failure_reason(self: &ShellController, failure: i32) -> ImportFailure;
        /// The title of the game that it was for; empty for a game of its own.
        #[qinvokable]
        fn failure_game(self: &ShellController, failure: i32) -> QString;
        /// The number of lines the view shows at once of what was added to a game.
        #[qinvokable]
        fn set_addition_lines(self: Pin<&mut ShellController>, lines: i32);
        /// The number of lines the view shows at once of the files that were
        /// not imported.
        #[qinvokable]
        fn set_import_lines(self: Pin<&mut ShellController>, lines: i32);

        /// The first screen is loaded, and can show.
        fn screen_ready(self: Pin<&mut ShellController>);
        /// The boot scene covers the primary output, now that the console
        /// restarts or powers off.
        fn scene_shown(self: Pin<&mut ShellController>);
        /// A finger on the on-screen keyboard, whose sides are 0 and 1.
        #[qinvokable]
        fn touch_keyboard(
            self: Pin<&mut ShellController>,
            finger: i32,
            phase: TouchPhase,
            x: f64,
            y: f64,
        );
        /// A finger on the field of text entry: `position` counts UTF-16
        /// units of the text shown.
        #[qinvokable]
        fn place_text_caret(self: Pin<&mut ShellController>, position: i32);
        /// A finger on the Cancel button of text entry.
        #[qinvokable]
        fn cancel_text(self: Pin<&mut ShellController>);
        /// The first finger down on home, or on a layer over it, landed;
        /// `finger` is the id of its point.
        #[qinvokable]
        fn touch_landed(self: Pin<&mut ShellController>, finger: i32);
        /// It moved further than a tap does.
        #[qinvokable]
        fn touch_moved(self: Pin<&mut ShellController>, finger: i32);
        /// It tapped the element at `index` of `list`.
        #[qinvokable]
        fn touch_tapped(
            self: Pin<&mut ShellController>,
            finger: i32,
            list: TouchedList,
            index: i32,
        );
        /// It tapped the hint of B.
        #[qinvokable]
        fn touch_back(self: Pin<&mut ShellController>, finger: i32);
        /// It tapped the no-controller layer.
        #[qinvokable]
        fn touch_dismissed(self: Pin<&mut ShellController>, finger: i32);
        /// It scrolls the row or the grid of home, or that one stopped.
        #[qinvokable]
        fn touch_scrolled(self: Pin<&mut ShellController>, list: TouchedList, shows_focus: bool);
        /// The locale of the interface's language, such as "en_GB".
        fn locale(self: &ShellController) -> QString;
        /// The translation into it, which lives as long as the process.
        fn translation(self: &ShellController) -> &[u8];
        /// Once, on the first frame of the first screen.
        fn started(self: Pin<&mut ShellController>);
        /// On each tick of the watchdog timer.
        fn alive(self: &ShellController);

        /// `bathynomos_shell_v1.action`.
        fn action(self: Pin<&mut ShellController>, action: ShellAction, pressed: bool, time: u32);
        /// An action of the controller `id`.
        #[cxx_name = "controllerAction"]
        fn controller_action(
            self: Pin<&mut ShellController>,
            id: u32,
            action: ShellAction,
            pressed: bool,
            time: u32,
        );
        /// A key of a keyboard, without auto-repeat, and the text it types.
        fn key(self: Pin<&mut ShellController>, key: Key, text: &QString, pressed: bool, time: u32);
        /// `bathynomos_shell_v1.system_key`.
        fn system_key(self: Pin<&mut ShellController>, key: SystemKey, pressed: bool, time: u32);
        /// `bathynomos_shell_v1.foreground`.
        fn foreground(self: Pin<&mut ShellController>, instance: &QString);
        /// `bathynomos_shell_v1.button_labels`.
        fn set_button_labels(self: Pin<&mut ShellController>, labels: ButtonLabels);
        /// `bathynomos_shell_v1.controller_sheet`.
        fn controller_sheet(self: Pin<&mut ShellController>, name: &QString);
        /// `bathynomos_shell_v1.confirm_button`.
        fn set_confirms_right(self: Pin<&mut ShellController>, right: bool);
        /// `ext_idle_notification_v1`, of input alone.
        fn input_idle(self: Pin<&mut ShellController>, idle: bool);
        /// `zwp_input_method_v2.activate` (true) and `deactivate` (false).
        fn program_field(self: Pin<&mut ShellController>, enabled: bool);
        /// The keymap of the keys of `typed`, in the text format of XKB.
        fn keymap(self: &ShellController) -> QString;
        /// `bathynomos_shell_v1.app_plays`.
        fn app_plays(self: Pin<&mut ShellController>, plays: bool);
        /// `bathynomos_shell_v1.game_mapped`.
        fn game_mapped(self: Pin<&mut ShellController>, instance: &QString);
        /// `bathynomos_shell_v1.game_gone`.
        fn game_gone(self: Pin<&mut ShellController>, instance: &QString);
        /// `bathynomos_shell_v1.controller`.
        fn controller_connected(self: Pin<&mut ShellController>, id: u32);
        /// `bathynomos_controller_v1.name`.
        fn controller_named(self: Pin<&mut ShellController>, id: u32, name: &QString);
        /// `bathynomos_controller_v1.connection`.
        fn controller_connection(
            self: Pin<&mut ShellController>,
            id: u32,
            connection: ControllerConnection,
        );
        /// `bathynomos_controller_v1.device`.
        fn controller_device(self: Pin<&mut ShellController>, id: u32, syspath: &QString);
        /// `bathynomos_controller_v1.button_labels`.
        fn controller_labels(self: Pin<&mut ShellController>, id: u32, labels: ButtonLabels);
        /// The events of a `bathynomos_controller_input_v1`.
        fn test_confirms_right(self: Pin<&mut ShellController>, right: bool);
        fn test_button(self: Pin<&mut ShellController>, button: RawButton, pressed: bool);
        fn test_axis(self: Pin<&mut ShellController>, axis: RawAxis, value: f64);
        fn test_ended(self: Pin<&mut ShellController>);
        /// `bathynomos_controller_v1.active`.
        fn controller_active(self: Pin<&mut ShellController>, id: u32);
        /// `bathynomos_controller_v1.player`.
        fn controller_player(self: Pin<&mut ShellController>, id: u32, number: u32);
        /// `bathynomos_controller_v1.removed`.
        fn controller_removed(self: Pin<&mut ShellController>, id: u32);
        /// `bathynomos_shell_v1.controllers_interrupted`.
        fn controllers_interrupted(self: Pin<&mut ShellController>);
        /// `bathynomos_shell_v1.controllers_done`.
        fn controllers_done(self: Pin<&mut ShellController>);
        /// `bathynomos_shell_v1.keyboard`.
        fn keyboard_connected(
            self: Pin<&mut ShellController>,
            id: u32,
            syspath: &QString,
            built_in: bool,
        );
        /// `bathynomos_shell_v1.keyboard_removed`.
        fn keyboard_removed(self: Pin<&mut ShellController>, id: u32);
        /// `bathynomos_shell_v1.posture`; `folded` means nothing unless it is
        /// `known`.
        fn posture_changed(self: Pin<&mut ShellController>, known: bool, folded: bool);
        /// `bathynomos_shell_v1.primary_touch`.
        fn primary_touch(self: Pin<&mut ShellController>, present: bool);
        /// `bathynomos_shell_v1.display`, with the events of its object.
        fn display_connected(self: Pin<&mut ShellController>, display: &DisplayInfo);
        /// `bathynomos_display_v1.removed`.
        fn display_removed(self: Pin<&mut ShellController>, id: u32);
        /// `bathynomos_shell_v1.output_configuration`; `primary` is 0 for none.
        fn displays_configured(
            self: Pin<&mut ShellController>,
            serial: u32,
            enabled: &QList_u32,
            primary: u32,
        );
        /// The time announced by `tick_scheduled` has come.
        fn tick(self: Pin<&mut ShellController>);
        /// Every input received before `input_sync_requested` was given.
        fn input_synced(self: Pin<&mut ShellController>);

        #[cxx_override]
        #[rust_name = "row_count"]
        fn rowCount(self: &ShellController, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &ShellController, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[rust_name = "role_names"]
        fn roleNames(self: &ShellController) -> QHash_i32_QByteArray;

        #[inherit]
        fn begin_insert_rows(
            self: Pin<&mut ShellController>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        fn end_insert_rows(self: Pin<&mut ShellController>);
        #[inherit]
        fn begin_remove_rows(
            self: Pin<&mut ShellController>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        fn end_remove_rows(self: Pin<&mut ShellController>);
        #[inherit]
        fn index(
            self: &ShellController,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut ShellController>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Constructor<(ShellSetup,), NewArguments = (ShellSetup,)> for ShellController {}

    impl cxx_qt::Threading for ShellController {}
}

pub use ffi::{ShellController, ShellSetup};
