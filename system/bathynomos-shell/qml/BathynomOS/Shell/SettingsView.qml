pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// The Settings screen: the sections as tabs, over the rows of the open one or
// the page that one of them opened. What has the focus shows beside them, or
// under them on a narrow screen.
Item {
    id: root

    required property ShellController shell
    required property Metrics metrics
    // Of the title of the screen, which the tabs follow.
    required property real titleWidth
    // Whether the focused row is drawn focused.
    required property bool showsFocus
    // Whether the screen has the focus, and its edges answer.
    property bool active: false

    // The lists of the time zones open over the row that asked for them.
    readonly property bool inZones: shell.zoneRegion >= 0
    // Over the rows of a section, one of which has the focus if any takes it.
    readonly property bool inSection: [Shell.AtNoRow, Shell.AtRows].includes(shell.settingsPlace) && !inZones
    readonly property bool inRows: shell.settingsPlace === Shell.AtRows && !inZones
    readonly property bool inThemes: shell.settingsPlace === Shell.AtTheme
    readonly property bool inLanguages: shell.settingsPlace === Shell.AtLanguage
    readonly property bool inPhysicalKeyboards: shell.settingsPlace === Shell.AtPhysicalKeyboard
    readonly property bool inClock: shell.settingsPlace === Shell.AtDateAndTime
    readonly property bool inNetwork: shell.settingsPlace === Shell.AtNetwork
    readonly property bool inStorageGames: shell.settingsPlace === Shell.AtStorageGames
    readonly property bool inKeptSaves: shell.settingsPlace === Shell.AtKeptSaves
    readonly property bool inDrive: shell.settingsPlace === Shell.AtGamesDrive
    readonly property bool inEngines: [Shell.AtEngines, Shell.AtAddEngine, Shell.AtEngine, Shell.AtEngineFiles].includes(shell.settingsPlace)
    readonly property bool inController: shell.settingsPlace === Shell.AtController
    readonly property bool inControllerTest: shell.settingsPlace === Shell.AtControllerTest
    readonly property bool inMyDevices: myDevices.isOpen
    readonly property bool inAbout: shell.settingsPlace === Shell.AtAbout
    readonly property bool inLicences: shell.settingsPlace === Shell.AtLicences
    // A page of text takes the whole width.
    readonly property bool inText: [Shell.AtLegalNotices, Shell.AtLicenceText].includes(shell.settingsPlace)
    readonly property int firstController: shell.settingsRows.indexOf(Shell.ControllerRow)
    // The place of the first row of the list of networks, with "Other
    // network" at its end.
    readonly property int firstNetwork: shell.settingsRows.findIndex(row => row === Shell.NetworkRow || row === Shell.OtherNetworkRow)
    // The network of the focused row, or of the page open from it.
    readonly property var network: networkAt(shell.settingsFocus)
    readonly property int firstDevice: shell.settingsRows.indexOf(Shell.DeviceRow)
    // The place of the first headphones in the rows; -1 for none.
    readonly property int firstHeadphones: shell.settingsRows.indexOf(Shell.HeadphonesRow)
    // The paired device of the focused row, or of the page open from it.
    readonly property var device: deviceAt(shell.settingsFocus)
    readonly property int firstDrive: shell.settingsRows.indexOf(Shell.GamesDriveRow)
    readonly property int firstDisk: shell.settingsRows.indexOf(Shell.DiskRow)
    // The drive for games of the page open.
    readonly property var pageDrive: shell.gamesDrives[shell.pageDrive] ?? null
    readonly property int focusedRow: inRows && shell.settingsFocus >= 0 ? shell.settingsRows[shell.settingsFocus] : -1
    readonly property real contentBottom: height - metrics.descriptionBottom
    // L and R are buttons to try in the test of a controller. An import that lacks
    // room opens one page alone.
    readonly property bool tabsShow: !inControllerTest && !shell.makesRoom
    // Whether the title of the screen shows: it gives way to the tabs when the
    // longest of their names leaves it too little room.
    readonly property bool titleShows: !tabsShow || !metrics.narrow && metrics.marginX + titleWidth + metrics.space5 + tabs.widest <= width - metrics.marginX
    readonly property real contentX: metrics.marginX - metrics.rowPadding
    // Whether what has the focus shows beside the rows.
    readonly property bool previewShows: !inControllerTest && !inText && !metrics.narrow
    readonly property real rowsWidth: previewShows ? Math.round(width * metrics.listShare) - contentX : width - 2 * contentX
    readonly property real rowsTop: metrics.narrow ? metrics.contentTop : metrics.settingsTop
    readonly property real rowsBottom: explanation.visible ? explanation.y - metrics.space4 : contentBottom
    readonly property bool storageKnown: shell.storageTotal > 0
    // The game that stands for all in the settings of their picture: the last one
    // played that has a cover, or -1.
    readonly property int pictureGame: shell.recentGames.find(game => !shell.titleIsApp(game) && shell.titleCover(game).toString() !== "") ?? -1
    readonly property int storedGameFocus: {
        if (inDrive)
            return pageDrive?.games[shell.settingsPageFocus - driveActions(pageDrive).length] ?? -1;
        return inStorageGames ? shell.storageGames[shell.settingsPageFocus] ?? -1 : -1;
    }
    // The name of what has the focus.
    readonly property string focusName: {
        if (inZones) {
            const city = shell.zoneCities[shell.zoneCity];
            return city ? city.name : Strings.zoneRegion(shell.zoneRegions[shell.zoneRegion] ?? -1);
        }
        if (inRows)
            return label(focusedRow, network, device, controllerAt(shell.settingsFocus), driveAt(shell.settingsFocus));
        if (inThemes)
            return Strings.theme(shell.themes[shell.settingsPageFocus] ?? "");
        if (inLanguages)
            return shell.languages[shell.settingsPageFocus] ?? "";
        if (inPhysicalKeyboards)
            return Strings.physicalKeyboard(shell.physicalKeyboards[shell.settingsPageFocus]);
        if (inClock)
            return qsTr("Date and time");
        if (inNetwork)
            return networkPage.focusName;
        if (inController)
            return controllerPage.focusName;
        if (inStorageGames)
            return shell.titleName(storedGameFocus);
        if (inDrive)
            return storedGameFocus >= 0 ? shell.titleName(storedGameFocus) : Strings.driveName(pageDrive);
        if (inAbout)
            return shell.settingsPageFocus === 1 ? Strings.licences : Strings.legalNotices;
        if (inLicences)
            return shell.componentName(shell.settingsPageFocus);
        if (inKeptSaves)
            return keptSave(shell.keptSaves[shell.settingsPageFocus]).text;
        if (inEngines)
            return enginePages.focusName;
        if (inMyDevices)
            return myDevices.focusName;
        return "";
    }
    // What it says of itself.
    readonly property string focusText: {
        if (inRows)
            return description(focusedRow);
        if (inClock)
            return shell.networkSetsClock ? Strings.networkSetsClock : "";
        if (inNetwork)
            return networkPage.focusText;
        if (inAbout && shell.settingsPageFocus === 1)
            return qsTr("The licence text of each open-source component of the console.");
        if (inLicences)
            return Strings.allLicences(shell.componentLicences(shell.settingsPageFocus));
        if (inStorageGames)
            return qsTr("Games, largest first. Choose one to remove it.");
        if (inDrive) {
            if (pageDrive?.damaged)
                return qsTr("This drive can't be read. To use it again, forget it, then erase it.");
            if (!pageDrive?.connected)
                return qsTr("Connect the drive to play its games.");
            return pageDrive.games.length > 0 ? qsTr("Games, largest first. Choose one to remove it.") : "";
        }
        if (inEngines)
            return enginePages.focusText;
        if (inMyDevices)
            return myDevices.focusText;
        return "";
    }
    readonly property Component focusPicture: {
        if (inZones || inClock)
            return clockPicture;
        if (inThemes)
            return themePicture;
        if (inStorageGames || storedGameFocus >= 0)
            return coverPicture;
        if (inController)
            return focusIcon === "game-controller" ? controllerPicture : iconPicture;
        if (inNetwork || inDrive || focusedRow === Shell.MyDevicesRow || inMyDevices && myDevices.focusIcon !== "")
            return iconPicture;
        if (inAbout)
            return wordmarkPicture;
        switch (focusedRow) {
        case Shell.ThemeRow:
            return themePicture;
        case Shell.PictureRow:
        case Shell.SurroundRow:
        case Shell.FillScreenRow:
            return pictureGame >= 0 ? gamePicture : null;
        case Shell.ConfirmButtonRow:
        case Shell.ButtonsInGamesRow:
        case Shell.VibrationRow:
            return controllerPicture;
        case Shell.KeyboardLayoutRow:
            return keyboardPicture;
        case Shell.ZoneRow:
        case Shell.DateAndTimeRow:
        case Shell.HourCycleRow:
            return clockPicture;
        case Shell.DisplayModeRow:
        case Shell.ControllerRow:
        case Shell.DeviceRow:
        case Shell.HeadphonesRow:
        case Shell.NetworkRow:
        case Shell.GamesDriveRow:
        case Shell.DiskRow:
            return iconPicture;
        default:
            return shell.settingsSection === Shell.StorageSection && inSection && storageKnown ? storagePicture : null;
        }
    }
    // The icon that shows what has the focus, where that is its picture.
    readonly property string focusIcon: {
        if (network)
            return signalIcon(network);
        if (device)
            return Strings.deviceIcon(device);
        if (inMyDevices)
            return myDevices.focusIcon;
        if (focusedRow === Shell.MyDevicesRow)
            return "devices";
        if (inDrive || driveAt(shell.settingsFocus) !== null)
            return "hard-drive";
        return "game-controller";
    }
    readonly property var hints: {
        const back = {
            button: HintBar.Back,
            label: qsTr("Back")
        };
        if (inControllerTest)
            return [
                {
                    button: HintBar.Home,
                    //: What a button does when it is held: it opens the menu.
                    label: qsTr("Hold for menu")
                },
                back
            ];
        if (inClock)
            return Strings.clockHints(shell.editedField !== Shell.NoField);
        if (inSection && focusedRow < 0 || inEngines && enginePages.empty)
            return [back];
        if (inMyDevices)
            return [back,
                {
                    button: HintBar.Accept,
                    label: myDevices.choice
                }
            ];
        if (inText)
            return [back,
                {
                    button: HintBar.Jump,
                    //: What L2 and R2 do on a page of text: they scroll it by a page.
                    label: qsTr("Page")
                }
            ];
        const adjust = {
            button: HintBar.LeftRight,
            //: What left and right do on a setting: they go through its choices.
            label: qsTr("Adjust")
        };
        if (inEngines && enginePages.onChoice)
            return [back, adjust];
        if (inZones || inAbout || inLicences || inLanguages || inThemes || inPhysicalKeyboards || inNetwork || inController || inStorageGames || inKeptSaves || inDrive || inEngines || opensPage(focusedRow, driveAt(shell.settingsFocus)) || focusedRow === Shell.DiskRow || focusedRow === Shell.NetworkRow || focusedRow === Shell.OtherNetworkRow)
            return [back,
                {
                    button: HintBar.Accept,
                    label: qsTr("Choose")
                }
            ];
        if (toggles(focusedRow))
            return [back,
                {
                    button: HintBar.Accept,
                    label: Strings.switches(isOn(focusedRow))
                }
            ];
        if (value(focusedRow, network, device, null, null) !== "")
            return [back, adjust];
        return [back];
    }

    // The network of the row at `index`; null for another row.
    function networkAt(index) {
        return shell.settingsRows[index] === Shell.NetworkRow ? shell.networks[index - firstNetwork] ?? null : null;
    }

    // The device of the row at `index`; null for another row.
    function deviceAt(index) {
        switch (shell.settingsRows[index]) {
        case Shell.DeviceRow:
            return shell.devices[index - firstDevice] ?? null;
        case Shell.HeadphonesRow:
            return shell.headphones[index - firstHeadphones] ?? null;
        default:
            return null;
        }
    }

    // The drive for games, or the disk that could be one, of the row at `index`;
    // null for another row.
    function driveAt(index) {
        switch (shell.settingsRows[index]) {
        case Shell.GamesDriveRow:
            return shell.gamesDrives[index - firstDrive] ?? null;
        case Shell.DiskRow:
            return shell.disks[index - firstDisk] ?? null;
        default:
            return null;
        }
    }

    // The controller of the row at `index`; null for another row.
    function controllerAt(index) {
        return shell.settingsRows[index] === Shell.ControllerRow ? shell.unpairedControllers[index - firstController] ?? null : null;
    }

    function signalIcon(network) {
        return ["wifi-none", "wifi-low", "wifi-medium", "wifi-high"][network.signal];
    }

    function standing(network) {
        switch (network.standing) {
        case Shell.KnownNetwork:
            //: A Wi-Fi network that the console joined before.
            return qsTr("Known");
        case Shell.NetworkOutOfRange:
            return qsTr("Out of range");
        case Shell.ConnectingNetwork:
            return Strings.connecting;
        case Shell.ConnectedNetwork:
            return qsTr("Connected");
        case Shell.SilentNetwork:
            //: A Wi-Fi network that the console is on, but from which it receives nothing.
            return qsTr("Not responding");
        case Shell.AccountNetwork:
            //: Why the console cannot join a Wi-Fi network.
            return qsTr("Needs a user account");
        case Shell.OutdatedNetwork:
            //: Why the console cannot join a Wi-Fi network.
            return qsTr("Protection too old");
        default:
            return "";
        }
    }

    // Whether what A does on the row is not possible.
    function isGreyed(row, network) {
        if (row === Shell.WifiRow)
            return shell.wifiBlocked || shell.wifiLacksFiles;
        if (row === Shell.PairControllerRow || row === Shell.PairHeadphonesRow)
            return !shell.bluetoothOn;
        if (row === Shell.BluetoothRow)
            return shell.bluetoothNeeded;
        return row === Shell.NetworkRow && [Shell.AccountNetwork, Shell.OutdatedNetwork].includes(network?.standing);
    }

    function sectionIcon(section) {
        switch (section) {
        case Shell.DisplaySection:
            return "monitor";
        case Shell.SoundSection:
            return "speaker-high";
        case Shell.ControllersSection:
            return "game-controller";
        case Shell.NetworkSection:
            return "network";
        case Shell.StorageSection:
            return "hard-drive";
        case Shell.RegionSection:
            return "globe";
        default:
            return "gear-six";
        }
    }

    function sectionLabel(section) {
        switch (section) {
        case Shell.DisplaySection:
            //: The section of the settings of the picture and the screens.
            return qsTr("Display");
        case Shell.SoundSection:
            return qsTr("Sound");
        case Shell.ControllersSection:
            return qsTr("Controllers");
        case Shell.NetworkSection:
            return qsTr("Network");
        case Shell.StorageSection:
            //: The section of the settings about the room left on the console.
            return qsTr("Storage");
        case Shell.RegionSection:
            return qsTr("Language and region");
        default:
            return qsTr("System");
        }
    }

    function label(row, network, device, controller, drive) {
        switch (row) {
        case Shell.ControllerRow:
            return Strings.controllerNumber(controller?.player ?? 0);
        case Shell.PlayerOrderRow:
            return Strings.changePlayerOrder;
        case Shell.PairControllerRow:
            return Strings.pairController;
        case Shell.PairHeadphonesRow:
            return Strings.pairHeadphones;
        case Shell.DeviceRow:
        case Shell.HeadphonesRow:
            return device?.name ?? "";
        case Shell.AirplaneModeRow:
            return Strings.airplaneMode;
        case Shell.BluetoothRow:
            return qsTr("Bluetooth");
        case Shell.WiredRow:
            return qsTr("Wired connection");
        case Shell.WifiRow:
            return qsTr("Wi-Fi");
        case Shell.NetworkRow:
            return network?.name ?? "";
        case Shell.OtherNetworkRow:
            return qsTr("Other network");
        case Shell.MyDevicesRow:
            return Strings.myDevices;
        case Shell.StorageGamesRow:
            return qsTr("Games on the console");
        case Shell.SavesRow:
            //: The saves of the games, in a list of what fills the storage.
            return qsTr("Saves");
        case Shell.KeptSavesRow:
            //: The saves of the games that were removed from the console.
            return qsTr("Saves without a game");
        case Shell.CarriedSavesRow:
            //: What the saves of the games that only the player's other devices have take on this console, in a list of what fills the storage.
            return qsTr("Saves from your other devices");
        case Shell.SystemSoftwareRow:
            return Strings.systemSoftware;
        case Shell.SystemDataRow:
            return qsTr("System and other data");
        case Shell.FreeSpaceRow:
            return qsTr("Free space");
        case Shell.NewGamesPlaceRow:
            //: Where the games that the player adds are kept: on the console or on a drive.
            return qsTr("New games go to");
        case Shell.GamesDriveRow:
        case Shell.DiskRow:
            return Strings.driveName(drive);
        case Shell.ThemeRow:
            //: The look of the interface that a player chooses.
            return qsTr("Theme");
        case Shell.InterfaceSizeRow:
            return qsTr("Interface size");
        case Shell.ScreenOffRow:
            return qsTr("Screen off after");
        case Shell.SleepAfterRow:
            //: "This screen" is the console's own.
            return qsTr("Sleep after on this screen");
        case Shell.SleepAfterOnTvRow:
            return shell.settingsRows.includes(Shell.SleepAfterRow) ? qsTr("Sleep after on a TV") : qsTr("Sleep after");
        case Shell.PictureRow:
            //: The look of the picture of games.
            return qsTr("Picture");
        case Shell.SurroundRow:
            return qsTr("Around the picture");
        case Shell.FillScreenRow:
            return qsTr("Fill the screen");
        case Shell.DisplayModeRow:
            //: Which screens are on.
            return qsTr("Screen");
        case Shell.ConfirmButtonRow:
            //: The button that chooses in menus.
            return qsTr("Confirm button");
        case Shell.ButtonsInGamesRow:
            return qsTr("Buttons in games");
        case Shell.VolumeSettingRow:
            return qsTr("Volume");
        case Shell.InterfaceSoundsRow:
            return qsTr("Interface sounds");
        case Shell.VibrationRow:
            return qsTr("Vibration");
        case Shell.FoldedKeyboardRow:
            return qsTr("Turn off the keyboard when folded");
        case Shell.LanguageRow:
            return qsTr("Language");
        case Shell.KeyboardLayoutRow:
            return qsTr("Keyboard layout");
        case Shell.PhysicalKeyboardRow:
            return qsTr("Physical keyboard");
        case Shell.ZoneRow:
            return qsTr("Time zone");
        case Shell.DateAndTimeRow:
            return qsTr("Date and time");
        case Shell.HourCycleRow:
            return qsTr("Time format");
        case Shell.ReducedMotionRow:
            return qsTr("Reduced motion");
        case Shell.ChargeLimitRow:
            return qsTr("Charge limit");
        case Shell.SystemUpdateRow:
            return qsTr("System update");
        case Shell.LookForUpdatesRow:
            return qsTr("Look for updates");
        case Shell.AboutRow:
            return qsTr("About");
        case Shell.DeveloperModeRow:
            return qsTr("Developer mode");
        case Shell.EnginesRow:
            return Strings.engines;
        case Shell.FactoryResetRow:
            return qsTr("Factory reset");
        default:
            return "";
        }
    }

    function description(row) {
        switch (row) {
        case Shell.ControllerRow:
            return qsTr("Test its buttons.");
        case Shell.PlayerOrderRow:
            return qsTr("Choose which controller is player 1, 2 and so on.");
        case Shell.PairControllerRow:
            return qsTr("Connects a wireless controller or keyboard by Bluetooth.");
        case Shell.PairHeadphonesRow:
            return qsTr("Connects wireless headphones or a speaker by Bluetooth.");
        case Shell.AirplaneModeRow:
            if (shell.airplaneMode && shell.bluetoothOn)
                return qsTr("Bluetooth stays on for your controller.");
            return qsTr("Turns off Wi-Fi, and Bluetooth unless your controller needs it.");
        case Shell.BluetoothRow:
            return qsTr("Wireless controllers and headphones use Bluetooth.");
        case Shell.WiredRow:
            return shell.wiredConnected ? qsTr("Connected by cable.") : qsTr("Connects when a network cable is plugged in.");
        case Shell.WifiRow:
            if (shell.wifiLacksFiles)
                //: What the player does when the Wi-Fi of the machine lacks its
                //: files. Google's tool puts ChromeOS back on it.
                return qsTr("Wi-Fi isn't available. It needs files that only ChromeOS has. Put ChromeOS back with Google's recovery tool, then install BathynomOS again. A wired connection works right now.");
            return qsTr("The console works without a network.");
        case Shell.OtherNetworkRow:
            return qsTr("Joins a network that doesn't show its name.");
        case Shell.MyDevicesRow:
            return qsTr("The consoles that share games and saves with this one.");
        case Shell.DateAndTimeRow:
            return qsTr("Set here by hand, or by the network while the console is connected.");
        case Shell.DiskRow:
            return qsTr("Erases the drive, then keeps games on it. Saves stay on the console.");
        case Shell.ThemeRow:
            return qsTr("The colours of the interface, and what is behind home. Each profile has its own.");
        case Shell.InterfaceSizeRow:
            return qsTr("Makes text and controls larger on all screens.");
        case Shell.ScreenOffRow:
            return qsTr("The screen dims, then turns off when the console isn't used. Any button wakes it.");
        case Shell.SleepAfterRow:
        case Shell.SleepAfterOnTvRow:
            return qsTr("The console goes to sleep when it isn't used. A paused game stays paused.");
        case Shell.PictureRow:
            //: The choices of the picture are named as in their own strings:
            //: Sharp, Soft and Original screen.
            return qsTr("Sharp keeps every pixel crisp. Soft smooths the picture. Original screen shows each game as it looked on its console's own screen.");
        case Shell.SurroundRow:
            return qsTr("What fills the screen around the picture when its shape differs from the screen's.");
        case Shell.FillScreenRow:
            return qsTr("Stretches the picture to the whole screen.");
        case Shell.DisplayModeRow:
            return qsTr("Chooses which screens are on while an external display is connected.");
        case Shell.ConfirmButtonRow:
            return qsTr("A Nintendo controller confirms with A, on the right. Bottom button confirms at the same place on every controller.");
        case Shell.ButtonsInGamesRow:
            return qsTr("Original layout keeps each button where the game's own controller had it. Matching labels puts A on the button marked A, when your controller has one.");
        case Shell.InterfaceSoundsRow:
            return qsTr("Sounds when you move and choose in menus. Games are not affected.");
        case Shell.VibrationRow:
            return qsTr("Lets games make controllers vibrate.");
        case Shell.FoldedKeyboardRow:
            return qsTr("The keyboard stays off while it is folded back behind the screen.");
        case Shell.KeyboardLayoutRow:
            return qsTr("Where the letters are on the on-screen keyboard.");
        case Shell.PhysicalKeyboardRow:
            return qsTr("What is printed on the keys of your keyboard. Automatic follows Keyboard layout.");
        case Shell.ReducedMotionRow:
            return qsTr("Replaces movement with short fades.");
        case Shell.ChargeLimitRow:
            if (shell.chargeLimit < 0)
                return qsTr("Stops charging before the battery is full, so that it stays in good condition for longer.");
            //: %1 is a charge in percent, such as "80 %".
            return qsTr("Stops charging at %1, so that the battery stays in good condition for longer.").arg(Strings.percent(shell.chargeLimit));
        case Shell.SystemUpdateRow:
            return qsTr("Update online or from a USB drive.");
        case Shell.LookForUpdatesRow:
            return qsTr("Looks online, in your catalogues too, and tells you when there is an update. Nothing is downloaded until you choose to.");
        case Shell.DeveloperModeRow:
            return qsTr("Runs games with engines that you bring.");
        case Shell.EnginesRow:
            return qsTr("Add, remove and choose the engines that you bring.");
        case Shell.FactoryResetRow:
            return qsTr("Erases games, profiles, saves and settings.");
        default:
            return "";
        }
    }

    // The row of a game in the list of those that fill the storage.
    function storedGame(game, size) {
        const blocked = game === shell.blocker;
        const reason = shell.blockerCloses ? Strings.gameClosing : Strings.closeFirst;
        const unrun = shell.unrunGames.includes(game) ? Strings.unusable : "";
        return {
            text: shell.titleName(game),
            detail: blocked ? reason.arg(shell.titleName(game)) : unrun,
            value: Strings.size(size),
            held: blocked
        };
    }

    // The row of a save without a game: whose it is shows with several
    // profiles.
    function keptSave(save) {
        const row = {
            //: A save whose game is not on the console, and whose title is lost.
            text: save.title || qsTr("Unknown game"),
            value: Strings.size(save.size)
        };
        if (shell.profiles.length > 1) {
            row.avatar = shell.avatarSource(save.profile.avatar);
            row.detail = Strings.profileName(save.profile);
        }
        return row;
    }

    // The header over the first row of a group.
    function header(row) {
        switch (row) {
        case Shell.PictureRow:
            return qsTr("Game picture");
        case Shell.ChargeLimitRow:
            return qsTr("Battery");
        case Shell.SystemUpdateRow:
            //: The header of what concerns the system itself.
            return qsTr("Software");
        default:
            return "";
        }
    }

    function value(row, network, device, controller, drive) {
        switch (row) {
        case Shell.ControllerRow:
            return controller ? Strings.connectedController(controller) : "";
        case Shell.DeviceRow:
        case Shell.HeadphonesRow:
            if (!device)
                return "";
            if (device.player > 0)
                return Strings.controllerNumber(device.player);
            return device.connected ? qsTr("Connected") : qsTr("Not connected");
        case Shell.PairControllerRow:
        case Shell.PairHeadphonesRow:
            return shell.bluetoothOn ? "" : Strings.bluetoothOff;
        case Shell.BluetoothRow:
            return shell.bluetoothNeeded ? Strings.bluetoothNeeded : "";
        case Shell.WifiRow:
            if (shell.wifiLacksFiles)
                //: The value of Wi-Fi in Settings.
                return qsTr("Not available");
            return shell.wifiBlocked ? Strings.wifiBlocked : "";
        case Shell.NetworkRow:
            return network ? standing(network) : "";
        case Shell.MyDevicesRow:
            if (shell.myDevices.some(entry => entry.row === Shell.UnknownPlayerRow || entry.device.undecided))
                return Strings.waitsForAnswer;
            return qsTr("%Ln devices", "", shell.myDevices.filter(entry => entry.row === Shell.HomeDeviceRow).length);
        case Shell.StorageGamesRow:
            if (shell.storageGames.length === 0)
                return Strings.gameCount(0);
            {
                const size = shell.storageGamesSizes.reduce((sum, size) => sum + size, 0);
                const apps = shell.storageGames.filter(game => shell.titleIsApp(game)).length;
                //: %1 is the size of the games and apps, such as "42 GB", and %2 how many there are, such as "12 games".
                return qsTr("%1 · %2", "size and count").arg(Strings.size(size)).arg(Strings.titleCount(shell.storageGames.length - apps, apps));
            }
        case Shell.KeptSavesRow:
            //: %1 is the size of the saves, such as "36 MB".
            return qsTr("%Ln saves · %1", "", shell.keptSaves.length).arg(Strings.size(shell.keptSaves.reduce((sum, save) => sum + save.size, 0)));
        case Shell.SavesRow:
            return Strings.measured(shell.storageSaves);
        case Shell.CarriedSavesRow:
            return Strings.size(shell.storageCarried);
        case Shell.SystemSoftwareRow:
            //: %1 is the name of a console, or several, and %2 what its system software takes, such as "4.2 MB".
            return qsTr("%1 · %2", "consoles and size").arg(Strings.consoles(shell.systemSoftware)).arg(Strings.size(shell.systemSoftwareBytes));
        case Shell.SystemDataRow:
            return Strings.measured(shell.storageOther);
        case Shell.FreeSpaceRow:
            return Strings.measured(shell.storageFree);
        case Shell.NewGamesPlaceRow:
            return Strings.gamesPlace(shell, shell.newGamesDrive);
        case Shell.GamesDriveRow:
            return drive ? driveRoom(drive) : "";
        case Shell.DiskRow:
            if (drive?.preparing)
                //: A drive is being erased to keep games.
                return qsTr("Preparing…");
            return Strings.size(drive?.size ?? 0);
        case Shell.ThemeRow:
            return Strings.theme(shell.themes[shell.themeIndex] ?? "");
        case Shell.InterfaceSizeRow:
            return Strings.interfaceSize(shell.interfaceSize);
        case Shell.ScreenOffRow:
            return Strings.delay(shell.screenOffMinutes);
        case Shell.SleepAfterRow:
            return Strings.delay(shell.sleepMinutes);
        case Shell.SleepAfterOnTvRow:
            return Strings.delay(shell.sleepOnTvMinutes);
        case Shell.PictureRow:
            return Strings.picture(shell.picture);
        case Shell.SurroundRow:
            return Strings.surround(shell.surround);
        case Shell.DisplayModeRow:
            return Strings.displayMode(shell.screenChoice);
        case Shell.VolumeSettingRow:
            return Strings.level(shell.volume, shell.muted);
        case Shell.ConfirmButtonRow:
            return Strings.confirmChoice(shell.confirmChoice);
        case Shell.ButtonsInGamesRow:
            return Strings.buttonLayout(shell.buttonsInGames);
        case Shell.LanguageRow:
            return shell.languages[shell.languageIndex] ?? "";
        case Shell.KeyboardLayoutRow:
            return shell.keyboardLayout;
        case Shell.PhysicalKeyboardRow:
            return Strings.physicalKeyboard(shell.physicalKeyboard);
        case Shell.ZoneRow:
            return Strings.timeZone(shell, WallClock.today);
        case Shell.HourCycleRow:
            return Strings.hourCycle(shell.twelveHour);
        default:
            return "";
        }
    }

    // How a drive for games is.
    function driveRoom(drive) {
        if (!drive.connected)
            return drive.damaged ? qsTr("Can't be read") : qsTr("Not connected");
        if (drive.free < 0)
            return qsTr("Calculating…");
        //: %1 is what is free on a drive, such as "42 GB".
        return qsTr("%1 free").arg(Strings.size(drive.free));
    }

    // The rows of the page of a drive over those of its games: what can be done
    // with it.
    function driveActions(drive) {
        switch (drive?.action) {
        case Shell.EjectDrive:
            //: Makes a drive safe to remove.
            return [{ text: qsTr("Eject") }];
        case Shell.ForgetDrive:
            return [{ text: qsTr("Forget this drive") }];
        default:
            return [];
        }
    }

    function driveRows(drive) {
        const games = drive.games.map((game, index) => storedGame(game, drive.gamesSizes[index]));
        if (drive.action === Shell.ForgetDrive)
            games.forEach(game => game.held = true);
        return [...driveActions(drive), ...games];
    }

    // A size of the storage, negative until it is measured.
    function measured(bytes) {
        return bytes < 0 ? qsTr("Calculating…") : Strings.size(bytes);
    }

    // The rows that only tell something.
    function isReadOnly(row) {
        return [Shell.SavesRow, Shell.CarriedSavesRow, Shell.SystemDataRow, Shell.FreeSpaceRow].includes(row) || row === Shell.StorageGamesRow && shell.storageGames.length === 0;
    }

    function toggles(row) {
        return [Shell.FillScreenRow, Shell.InterfaceSoundsRow, Shell.VibrationRow, Shell.FoldedKeyboardRow, Shell.AirplaneModeRow,
            Shell.BluetoothRow, Shell.WiredRow, Shell.WifiRow, Shell.ReducedMotionRow, Shell.LookForUpdatesRow, Shell.ChargeLimitRow,
            Shell.DeveloperModeRow].includes(row);
    }

    function isOn(row) {
        switch (row) {
        case Shell.FillScreenRow:
            return shell.fillScreen;
        case Shell.InterfaceSoundsRow:
            return shell.interfaceSounds;
        case Shell.VibrationRow:
            return shell.vibration;
        case Shell.FoldedKeyboardRow:
            return shell.turnOffFoldedKeyboard;
        case Shell.AirplaneModeRow:
            return shell.airplaneMode;
        case Shell.BluetoothRow:
            return shell.bluetoothOn;
        case Shell.WiredRow:
            return shell.wiredOn;
        case Shell.WifiRow:
            return shell.wifiOn;
        case Shell.ReducedMotionRow:
            return shell.reducedMotion;
        case Shell.LookForUpdatesRow:
            return shell.lookForUpdates;
        case Shell.ChargeLimitRow:
            return shell.chargeLimited;
        case Shell.DeveloperModeRow:
            return shell.developerMode;
        default:
            return false;
        }
    }

    function opensPage(row, drive) {
        if (row === Shell.GamesDriveRow)
            return drive !== null && (drive.action !== Shell.NoDriveAction || drive.games.length > 0);
        if (row === Shell.StorageGamesRow)
            return shell.storageGames.length > 0;
        return [Shell.PairHeadphonesRow, Shell.HeadphonesRow, Shell.KeptSavesRow, Shell.SystemSoftwareRow, Shell.ControllerRow, Shell.PlayerOrderRow, Shell.PairControllerRow, Shell.DeviceRow, Shell.MyDevicesRow,
            Shell.ThemeRow, Shell.LanguageRow, Shell.PhysicalKeyboardRow, Shell.ZoneRow, Shell.DateAndTimeRow, Shell.SystemUpdateRow, Shell.AboutRow, Shell.EnginesRow, Shell.FactoryResetRow].includes(row);
    }

    Component {
        id: themePicture

        ThemePreview {
            shell: root.shell
            metrics: root.metrics
            theme: root.inThemes ? root.shell.settingsPageFocus : root.shell.themeIndex
        }
    }

    Component {
        id: gamePicture

        PicturePreview {
            shell: root.shell
            metrics: root.metrics
            cover: root.shell.titleCover(root.pictureGame)
        }
    }

    Component {
        id: coverPicture

        Item {
            implicitHeight: root.metrics.previewHeight

            GamePicture {
                width: parent.height
                shell: root.shell
                metrics: root.metrics
                game: root.storedGameFocus
            }
        }
    }

    Component {
        id: controllerPicture

        Item {
            readonly property var drawing: root.shell.controllerDrawing

            implicitHeight: Math.min(root.metrics.previewHeight, width * drawing.height / drawing.width)

            ControllerDrawing {
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.height * parent.drawing.width / parent.drawing.height
                drawing: parent.drawing
                litButton: root.focusedRow === Shell.ConfirmButtonRow ? root.shell.confirmsRight ? Controller.RightButton : Controller.BottomButton : -1
            }
        }
    }

    Component {
        id: keyboardPicture

        KeyboardPreview {
            metrics: root.metrics
            letters: root.shell.keyboardLetters
        }
    }

    Component {
        id: clockPicture

        Clock {
            metrics: root.metrics
            font.pixelSize: root.metrics.companionClockSize
            minimumPixelSize: root.metrics.clockSize
            fontSizeMode: Text.HorizontalFit
        }
    }

    Component {
        id: storagePicture

        StorageUsage {
            shell: root.shell
            metrics: root.metrics
        }
    }

    Component {
        id: wordmarkPicture

        Wordmark {
            metrics: root.metrics
        }
    }

    Component {
        id: iconPicture

        Item {
            implicitHeight: root.metrics.previewIcon

            DisplayModeIcon {
                metrics: root.metrics
                size: root.metrics.previewIcon
                mode: root.focusedRow === Shell.DisplayModeRow ? root.shell.screenChoice : Shell.NoChoice
            }

            Icon {
                visible: root.focusedRow !== Shell.DisplayModeRow
                size: root.metrics.previewIcon
                name: root.focusIcon
                color: Tokens.textPrimary
            }
        }
    }

    Tabs {
        id: tabs

        visible: root.tabsShow
        x: root.metrics.marginX + (!root.metrics.narrow && root.titleShows ? root.titleWidth + root.metrics.space5 : 0)
        y: root.metrics.narrow ? root.metrics.tabBarTop : root.metrics.marginTop + (root.metrics.statusBarHeight - height) / 2
        width: parent.width - root.metrics.marginX - x
        buttonLabels: root.shell.buttonLabels
        metrics: root.metrics
        labels: root.shell.settingsSections.map(root.sectionLabel)
        icons: root.shell.settingsSections.map(root.sectionIcon)
        current: root.shell.settingsSections.indexOf(root.shell.settingsSection)
    }

    SettingsPreview {
        x: root.contentX + root.rowsWidth + root.metrics.space6
        y: root.metrics.settingsTop
        width: parent.width - root.metrics.marginX - x
        height: root.contentBottom - y
        visible: root.previewShows
        metrics: root.metrics
        name: root.focusName
        text: root.focusText
        picture: root.focusPicture
    }

    Pages {
        anchors.fill: parent
        page: {
            if (root.shell.zoneRegion >= 0)
                return root.shell.zoneCity < 0 ? "regions" : "cities";
            return root.inSection ? "rows" : `place ${root.shell.settingsPlace}`;
        }

        Item {
            id: content

            x: root.contentX
            width: root.rowsWidth
            height: parent.height
            transform: Nudge {
                id: contentNudge

                metrics: root.metrics
            }

            Item {
                anchors.fill: parent
                visible: root.inSection

                RowList {
                    id: rows

                    // A header's own height, and the space under it.
                    readonly property real headerRoom: root.metrics.captionLine + root.metrics.space2

                    anchors.left: parent.left
                    anchors.right: parent.right
                    y: root.rowsTop
                    height: root.rowsBottom - (usage.visible ? usage.height + root.metrics.space4 : 0) - y
                    metrics: root.metrics
                    focusIndex: root.shell.settingsFocus

                    Repeater {
                        model: root.shell.settingsRows

                        delegate: MenuRow {
                            id: row

                            required property int index
                            required property int modelData
                            readonly property string header: {
                                if (index === root.firstNetwork)
                                    return qsTr("Networks");
                                if (index === root.firstController)
                                    //: The header of the controllers connected to the console.
                                    return qsTr("Connected", "controllers");
                                if (root.firstController >= 0 && modelData === Shell.ConfirmButtonRow)
                                    //: The header of what applies to every controller.
                                    return qsTr("All controllers");
                                if (index === root.firstDevice)
                                    //: The header of the controllers and keyboards paired.
                                    return qsTr("Paired devices");
                                if (index === root.firstHeadphones)
                                    //: The header of the headphones and speakers paired.
                                    return qsTr("Headphones");
                                if (index === root.firstDrive)
                                    return qsTr("Drives for games");
                                if (index === root.firstDisk)
                                    //: The header of the disks that can be erased to keep games.
                                    return qsTr("Keep games on another drive");
                                return root.header(modelData);
                            }
                            readonly property bool headed: header !== ""
                            readonly property var network: root.networkAt(index)
                            readonly property var device: root.deviceAt(index)
                            readonly property var controller: root.controllerAt(index)
                            readonly property var drive: root.driveAt(index)
                            // Whether the search stands in the place of the networks.
                            readonly property bool searches: index === root.firstNetwork && root.shell.networkSearch !== Shell.NoSearch

                            gapAbove: index > 0 && headed ? root.metrics.space4 : 0
                            headerHeight: (index === 0 && !root.metrics.narrow || headed ? rows.headerRoom : 0) + (searches ? root.metrics.rowHeight : 0)
                            y: rows.places[index]?.top ?? 0
                            width: rows.width
                            metrics: root.metrics
                            icon: {
                                if (device)
                                    return Strings.deviceIcon(device);
                                return network ? root.signalIcon(network) : "";
                            }
                            text: root.label(modelData, network, device, controller, drive)
                            textElide: Text.ElideRight
                            // The longest of the labels that the interface chooses.
                            textLines: modelData === Shell.CarriedSavesRow ? 2 : 1
                            value: root.value(modelData, network, device, controller, drive)
                            cycles: value !== "" && !toggles && !opensPage && !network && !drive && !root.isReadOnly(modelData)
                            aligned: network !== null
                            mark: network?.secured ? "lock-simple" : ""
                            held: root.isGreyed(modelData, network)
                            toggles: root.toggles(modelData)
                            on: root.isOn(modelData)
                            opensPage: network ? network.known && !held : root.opensPage(modelData, drive)
                            focused: root.inRows && index === root.shell.settingsFocus && root.showsFocus

                            UiText {
                                x: root.metrics.rowPadding
                                y: -row.headerHeight
                                metrics: root.metrics
                                textStyle: UiText.Caption
                                color: Tokens.textTertiary
                                text: row.header
                            }

                            Row {
                                visible: row.searches
                                x: root.metrics.rowPadding
                                y: -height
                                height: root.metrics.rowHeight
                                spacing: root.metrics.iconGap

                                Spinner {
                                    visible: row.searches && root.shell.networkSearch === Shell.SearchingNetworks
                                    anchors.verticalCenter: parent.verticalCenter
                                    metrics: root.metrics
                                    size: root.metrics.iconRow
                                    color: Tokens.textTertiary
                                }

                                UiText {
                                    anchors.verticalCenter: parent.verticalCenter
                                    metrics: root.metrics
                                    color: Tokens.textTertiary
                                    text: root.shell.networkSearch === Shell.SearchingNetworks ? qsTr("Searching…") : qsTr("No Wi-Fi network in range.")
                                }
                            }
                        }
                    }
                }

                ScrollFade {
                    visible: root.metrics.narrow
                    y: rows.y + rows.height - height
                    width: parent.width
                    metrics: root.metrics
                    hidden: rows.contentHeight - rows.scroll - rows.height
                }

                StorageUsage {
                    id: usage

                    x: root.metrics.rowPadding
                    y: rows.y + Math.min(rows.height, rows.contentHeight) + root.metrics.space4
                    width: parent.width - 2 * x
                    shell: root.shell
                    metrics: root.metrics
                    visible: root.metrics.narrow && root.shell.settingsSection === Shell.StorageSection && root.storageKnown
                }
            }

            Loader {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                // Only the screen that shows builds the lists.
                active: root.visible

                sourceComponent: TimeZonePages {
                    shell: root.shell
                    metrics: root.metrics
                    showsFocus: root.showsFocus
                }
            }

            NetworkPage {
                id: networkPage

                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                network: root.network
                focusIndex: root.inNetwork ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inNetwork
            }

            MyDevicesPages {
                id: myDevices

                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                shell: root.shell
                metrics: root.metrics
                showsFocus: root.showsFocus
                visible: isOpen
            }

            ControllerPage {
                id: controllerPage

                y: root.rowsTop
                width: parent.width
                metrics: root.metrics
                title: root.device?.name ?? Strings.controllerNumber(root.shell.focusedController.player ?? 0)
                rows: root.shell.controllerPageRows
                focusedRow: root.inController ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                testBlocker: {
                    if (root.shell.blocker < 0)
                        return "";
                    const reason = root.shell.blockerCloses ? Strings.gameClosing : Strings.closeToTest;
                    return reason.arg(root.shell.titleName(root.shell.blocker));
                }
                visible: root.inController
            }

            ControllerTestPage {
                y: root.metrics.contentTop
                width: parent.width
                height: root.contentBottom - y
                shell: root.shell
                metrics: root.metrics
                controller: root.shell.focusedController
                visible: root.inControllerTest
            }

            ChoicePage {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                title: qsTr("Theme")
                rows: root.shell.themes.map((name, i) => ({
                            text: Strings.theme(name),
                            checked: i === root.shell.themeIndex
                        }))
                focusIndex: root.inThemes ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inThemes
            }

            ChoicePage {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                title: qsTr("Language")
                rows: root.shell.languages.map((name, i) => ({
                            text: name,
                            checked: i === root.shell.languageIndex
                        }))
                focusIndex: root.inLanguages ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inLanguages
            }

            ChoicePage {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                title: qsTr("Physical keyboard")
                rows: root.shell.physicalKeyboards.map(choice => ({
                            text: Strings.physicalKeyboard(choice),
                            checked: choice === root.shell.physicalKeyboard
                        }))
                focusIndex: root.inPhysicalKeyboards ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inPhysicalKeyboards
            }

            ChoicePage {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                title: qsTr("Games on the console")
                rows: root.inStorageGames ? root.shell.storageGames.map((game, index) => root.storedGame(game, root.shell.storageGamesSizes[index])) : []
                focusIndex: root.inStorageGames ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inStorageGames
            }

            ChoicePage {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                title: qsTr("Saves without a game")
                rows: root.inKeptSaves ? root.shell.keptSaves.map(save => root.keptSave(save)) : []
                focusIndex: root.inKeptSaves ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inKeptSaves
            }

            ChoicePage {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                metrics: root.metrics
                title: Strings.driveName(root.pageDrive)
                rows: root.pageDrive ? root.driveRows(root.pageDrive) : []
                focusIndex: root.inDrive ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inDrive
            }

            EnginePages {
                id: enginePages

                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                shell: root.shell
                metrics: root.metrics
                showsFocus: root.showsFocus
                visible: root.inEngines
            }

            Item {
                y: root.rowsTop
                width: parent.width
                visible: root.inClock

                UiText {
                    x: root.metrics.rowPadding
                    metrics: root.metrics
                    textStyle: UiText.Heading
                    text: qsTr("Date and time")
                }

                Column {
                    y: root.metrics.headingLine + root.metrics.space4
                    width: parent.width

                    DateRow {
                        width: parent.width
                        shell: root.shell
                        metrics: root.metrics
                        focused: root.inClock && root.shell.settingsPageFocus === Shell.DateRow && root.showsFocus
                    }

                    TimeRow {
                        width: parent.width
                        shell: root.shell
                        metrics: root.metrics
                        focused: root.inClock && root.shell.settingsPageFocus === Shell.TimeRow && root.showsFocus
                    }
                }
            }

            AboutPage {
                y: root.rowsTop
                width: parent.width
                shell: root.shell
                metrics: root.metrics
                height: root.rowsBottom - y
                focusIndex: root.inAbout ? root.shell.settingsPageFocus : -1
                showsFocus: root.showsFocus
                visible: root.inAbout
            }

            LicencePages {
                y: root.rowsTop
                width: parent.width
                height: root.rowsBottom - y
                shell: root.shell
                metrics: root.metrics
                showsFocus: root.showsFocus
            }

            UiText {
                id: explanation

                x: root.metrics.rowPadding
                y: root.contentBottom - height
                width: parent.width - 2 * x
                visible: root.metrics.narrow && text !== ""
                opacity: root.showsFocus ? 1 : 0
                metrics: root.metrics
                color: Tokens.textSecondary
                wrapMode: Text.Wrap
                text: root.focusText
            }
        }
    }

    Connections {
        target: root.shell
        enabled: root.active

        function onBoundaryReached(direction) {
            contentNudge.play(direction);
        }
    }
}
