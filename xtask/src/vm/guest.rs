//! Guest configuration passed to systemd through SMBIOS credentials.

use std::fmt::Write as _;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::json;
use vsock::VMADDR_CID_HOST;

use super::online::{self, Server};
use super::output::Output;
use super::scenario::{
    COMPOSITOR_UNIT, CONFIRM_UNIT, CONSOLES, DATA_IDENTIFIER, DATA_INTACT, DATA_LOST, DATA_UNIT,
    DATA_WRITTEN, FAILURE_UNIT, GAMEPAD_UNIT, GAMES_CHECK_IDENTIFIER, GAMES_CHECK_UNIT,
    INSTALLED_UNIT, MEDIUM_UNIT, Machine, RECOVERY_UNIT, ROUND_TRIPS, SERVICES_UNIT, SHELL_UNIT,
    Scenario, VERSION_IDENTIFIER, VERSION_UNIT, WIRELESS_UNIT,
};
use bathynomos_release::arch::Arch;

/// 9p mount tag of the results share exported by QEMU.
pub const RESULTS_MOUNT_TAG: &str = "bathynomos-results";

/// The mounts of the shares wait until the transport of 9p is loaded: while udev loads it, the
/// kernel already takes a mount, but knows none of the shares.
const RESULTS_MOUNT_UNIT: &str = "\
[Unit]
Description=BathynomOS VM test results share
ConditionPathExists=!/etc/initrd-release
Wants=modprobe@9pnet_virtio.service
After=modprobe@9pnet_virtio.service

[Mount]
What=bathynomos-results
Where=/run/bathynomosvm
Type=9p
Options=trans=virtio,version=9p2000.L,msize=262144
";

/// Guest unit that exports the core dumps when the VM shuts down.
const RESULTS_SERVICE: &str = "bathynomos-vm-results.service";

/// No `ExecStart=`: systemd.service(5) allows that for `Type=oneshot` with
/// `RemainAfterExit=yes` and an `ExecStop=`.
const RESULTS_SERVICE_UNIT: &str = "\
[Unit]
Description=Export core dumps to the VM test host
# systemd.wants= on the kernel command line also applies in the initrd.
ConditionPathExists=!/etc/initrd-release
RequiresMountsFor=/run/bathynomosvm /var/lib/systemd/coredump

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStop=-/usr/bin/cp --recursive --no-preserve=ownership /var/lib/systemd/coredump /run/bathynomosvm/
";

/// Guest unit that writes the state of the kernel to the journal each time the compositor
/// reports a frame that did not reach its output: the interrupts and the time of each CPU, its
/// timers and what it runs, and the blocked tasks. The interrupts are read again a second after
/// the rest: next to the timers due, they tell whether a CPU still takes its timer interrupt.
/// Without huge pages, as every unit here that follows the journal: it would bring them back for
/// journald, whose unit says what they cost, and which nothing follows on a player's console.
pub const LATE_FRAMES_SERVICE: &str = "bathynomos-vm-late-frames.service";

const LATE_FRAMES_SERVICE_UNIT: &str = "\
[Unit]
Description=Report the state of the kernel when a frame is late
# systemd.wants= on the kernel command line also applies in the initrd.
ConditionPathExists=!/etc/initrd-release

[Service]
MemoryTHP=disable
ExecStart=/usr/bin/sh -c '\
journalctl --follow --lines=0 --output=cat _COMM=bathynomos-comp | \
while read -r line; do \
case \"$$line\" in *\"has not reached its output\"*) \
cat /proc/interrupts /proc/stat; \
for key in q w l; do echo $$key > /proc/sysrq-trigger; done; \
sleep 1; cat /proc/interrupts;; \
esac; done'
";

/// User unit of the scenarios that break the compositor from outside.
const CRASH_SERVICE: &str = "bathynomos-vm-crash.service";

/// The compositor is aborted, or stopped so that it misses its watchdog, once the shell is
/// ready on it; in the early crash scenario, as soon as the compositor itself is ready,
/// while the shell starts.
fn crash_unit(scenario: Scenario) -> String {
    let units = match scenario {
        Scenario::EarlyCrash => "bathynomos-compositor.service",
        _ => "bathynomos-compositor.service bathynomos-shell.service",
    };
    let signal = match scenario {
        Scenario::Hang => "SIGSTOP",
        _ => "SIGABRT",
    };
    format!(
        "\
[Unit]
Description=Break the compositor (VM {} scenario)
After={units}
Requisite={units}

[Service]
Type=oneshot
ExecStart=/usr/bin/systemctl --user kill --kill-whom=main --signal={signal} bathynomos-compositor.service
",
        scenario
    )
}

/// System unit of the boot failure scenarios: a boot step that fails, in the initrd
/// or after it, and starts emergency mode as a failed file system does.
fn failure_unit(scenario: Scenario) -> String {
    let (stage, condition) = if scenario == Scenario::InitrdFailure {
        ("in the initrd", "/etc/initrd-release")
    } else {
        ("after the initrd", "!/etc/initrd-release")
    };
    format!(
        "\
[Unit]
Description=Fail boot {stage} (VM {} scenario)
ConditionPathExists={condition}
OnFailure=emergency.target
OnFailureJobMode=replace-irreversibly

[Service]
Type=oneshot
ExecStart=/usr/bin/false
",
        scenario
    )
}

/// File system label of the USB drive that a scenario plugs in.
pub const USB_DRIVE_LABEL: &str = "BATHYNUSB";

/// 9p mount tag of the read-only payload share exported by QEMU.
pub const PAYLOAD_MOUNT_TAG: &str = "bathynomos-payload";

/// File the games scenario expects in the payload: the `bathynomos-games` systemd checks,
/// built from the same Arch snapshot as the image.
pub const GAMES_CHECK_BINARY: &str = "bathynomos-games-systemd";

/// The Windows test game, which it expects there too.
const WINDOWS_GAME: &str = "windows/BathynomOS Test/bathynomos-test.exe";
const WINDOWS_MENUS: &str = "windows/menus.exe";

/// The installer of that game, which the Windows game scenario expects, its patch, and the one
/// that asks a question.
const WINDOWS_INSTALLER: &str = "windows-installer/BathynomOS Test Setup.msi";
const WINDOWS_PATCH: &str = "windows-installer/BathynomOS Test Patch.msi";
const ASKING_INSTALLER: &str = "windows-installer/BathynomOS Asking Setup.msi";

/// The driver those scenarios expect besides: Vulkan on the processor, for Direct3D, from the
/// same Arch snapshot as the image, which has drivers for graphics processors only.
const VULKAN_DRIVER: &str = "libvulkan_lvp.so";

/// Files the controller scenario expects in the payload: the virtual gamepad, built from
/// the same Arch snapshot as the image, and the recording it replays.
const GAMEPAD_BINARY: &str = "bathynomos-test-gamepad";

/// The home service, for its scenario.
const HOME_SERVICE_BINARY: &str = "bathynomos-home";
const GAMEPAD_RECORDING: &str = "every-control.rec";

/// Files the scenarios that play a game expect in the payload besides the virtual
/// gamepad: the recording played in a loop, the tool that imports games into the
/// library, built like the gamepad, and the games to import.
const PLAY_RECORDING: &str = "play.rec";
const LIBRARY_BINARY: &str = "bathynomos-test-library";
pub const TEST_ROM: &str = "games/bathynomos-test.gba";
/// The drive of the import scenario: the same ROM with its cover, a package, and a
/// damaged one.
const IMPORTED_ROM: &str = "import/bathynomos-test.gba";
const IMPORTED_COVER: &str = "import/bathynomos-test.png";
const IMPORTED_PACKAGE: &str = "import/packaged.bathynomos";
const DAMAGED_PACKAGE: &str = "import/damaged.bathynomos";

/// The ROM again, with the games that fill home with it.
const TEST_ROM_ON_A_SHELF: &str = "shelf/bathynomos-test.gba";
const LAST_GAME_OF_THE_SHELF: &str = "shelf/Shelf 12.gba";

const TWO_SCREEN_TEST_ROM: &str = "two-screens/bathynomos-test.nds";
const FIRST_TEST_DISC: &str = "two-discs/bathynomos-test (Disc 1).chd";
const SECOND_TEST_DISC: &str = "two-discs/bathynomos-test (Disc 2).chd";
const DREAMCAST_DISC: &str = "several-consoles/Dreamcast.chd";
const GAME_GEAR_ROM: &str = "several-consoles/Game Gear.gg";
const GAMECUBE_DISC: &str = "several-consoles/GameCube.iso";
const MASTER_SYSTEM_ROM: &str = "several-consoles/Master System.sms";
const WII_DISC: &str = "several-consoles/Wii.iso";
const HEAVY_GAME: &str = "machine-fit/heavy.cso";
const REFUSED_GAME: &str = "machine-fit/refused.3ds";

/// The drive of the native game scenario: its recipe, what the recipe downloads, and the
/// player's file.
const RECIPE: &str = "native-game/test-program.bathynomos-recipe";
const RECIPE_DOWNLOAD: &str = "native-game/bathynomos-test-program.tar.gz";
const PLAYERS_FILE: &str = "native-game/original.dat";

/// The drive of the touch app scenario: its recipe, what the recipe downloads, and the video
/// that the app plays from it.
const APP_RECIPE: &str = "touch-app/test-app.bathynomos-recipe";
const APP_DOWNLOAD: &str = "touch-app/bathynomos-test-program.tar.gz";
const APP_VIDEO: &str = "touch-app/drive.video";

/// The payload of the scenario that installs one of BathynomOS's own apps: what stands for the list
/// of the image, and the release with a newer one.
const BATHYNOMOS_APPS: &str = "bathynomos-app/image";
pub const BATHYNOMOS_APPS_RELEASE: &str = "bathynomos-app/release";
const BATHYNOMOS_APPS_LIST: &str = "bathynomos-app/image/index.toml";
const BATHYNOMOS_APPS_NEWER_LIST: &str = "bathynomos-app/release/index.toml";
const BATHYNOMOS_APPS_DOWNLOAD: &str = "bathynomos-app/release/bathynomos-test-program.tar.gz";

/// The payload of the scenario that adds a catalogue: the drive with its address, and the files
/// of its server.
pub const CATALOGUE_SERVER: &str = "catalogue/server";
const CATALOGUE_ADDRESS: &str = "catalogue/drive/test.bathynomos-source";
const CATALOGUE_INDEX: &str = "catalogue/server/index.toml";
const CATALOGUE_DOWNLOAD: &str = "catalogue/server/bathynomos-test-program.tar.gz";
const CATALOGUE_ENGINE: &str = "catalogue/server/test-engine.tar.gz";
/// The drive of the player engine scenario: the engine, a game that only it runs, and the file
/// that it needs, which is the last one by name.
const PLAYER_ENGINE: &str = "player-engine/engine.bathynomos-engine";
const GAME_OF_ENGINE: &str = "player-engine/game.htst";
const FILE_OF_ENGINE: &str = "player-engine/original.dat";
pub const CATALOGUE_DOWNLOAD_NAME: &str = "bathynomos-test-program.tar.gz";

/// Folders of the payload that hold the games to import, and those of the import, my devices, two
/// screens, two discs, several consoles, machine fit, Windows game, native game, touch app,
/// catalogue and player engine scenarios.
const PAYLOAD_GAMES: &str = "games";
const PAYLOAD_IMPORT: &str = "import";
const PAYLOAD_SHELF: &str = "shelf";
const PAYLOAD_TWO_SCREENS: &str = "two-screens";
const PAYLOAD_TWO_DISCS: &str = "two-discs";
const PAYLOAD_SEVERAL_CONSOLES: &str = "several-consoles";
const PAYLOAD_MACHINE_FIT: &str = "machine-fit";
const PAYLOAD_WINDOWS_INSTALLER: &str = "windows-installer";
const PAYLOAD_NATIVE_GAME: &str = "native-game";
const PAYLOAD_TOUCH_APP: &str = "touch-app";
const PAYLOAD_CATALOGUE: &str = "catalogue/drive";
const PAYLOAD_PLAYER_ENGINE: &str = "player-engine";

/// Files the wireless scenario expects in the payload besides the access point's tools and
/// settings: the checks, built like the gamepad, and for the host the Bluetooth devices with
/// the library they run on.
const RADIOS_BINARY: &str = "radios/bathynomos-test-radios";
pub const RADIOS_BLUETOOTH: &str = "radios/bluetooth.py";
pub const RADIOS_BUMBLE: &str = "radios/bumble.whl";

/// The step that the harness tells once the consoles of the home service scenario are off.
pub const HOME_OVER: &str = "consoles-are-off";

/// Seconds of play in the play scenario, and with both outputs in the two screens scenario.
pub const PLAY_SECONDS: u32 = 600;

/// The files `scenario` needs in the payload; a scenario that needs none takes no
/// payload.
pub fn payload_files(scenario: Scenario) -> &'static [&'static str] {
    match scenario {
        Scenario::Games => &[
            GAMES_CHECK_BINARY,
            WINDOWS_GAME,
            WINDOWS_MENUS,
            VULKAN_DRIVER,
        ],
        Scenario::Controller => &[GAMEPAD_BINARY, GAMEPAD_RECORDING],
        Scenario::Update
        | Scenario::OnlineUpdate
        | Scenario::Rollback
        | Scenario::Install
        | Scenario::FactoryReset
        | Scenario::ResetPowerCut
        | Scenario::Recovery => &[GAMEPAD_BINARY],
        Scenario::Wireless => &[
            RADIOS_BINARY,
            RADIOS_BLUETOOTH,
            RADIOS_BUMBLE,
            "radios/hostapd.conf",
            "radios/hostapd-5ghz.conf",
            "radios/udhcpd.conf",
            "radios/dnsd.conf",
            "radios/hostapd",
            "radios/iw",
            "radios/busybox",
            "radios/btattach",
        ],
        Scenario::Play
        | Scenario::RoundTrips
        | Scenario::ShellKilled
        | Scenario::Profiles
        | Scenario::Achievements
        | Scenario::PowerCuts
        | Scenario::InputPlumberKilled
        | Scenario::EmptyBattery => &[GAMEPAD_BINARY, PLAY_RECORDING, LIBRARY_BINARY, TEST_ROM],
        Scenario::MyDevices => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            LIBRARY_BINARY,
            TEST_ROM_ON_A_SHELF,
            LAST_GAME_OF_THE_SHELF,
        ],
        Scenario::DevicesApart => &[GAMEPAD_BINARY, PLAY_RECORDING],
        Scenario::HomeService
        | Scenario::HomeServer
        | Scenario::HomePairing
        | Scenario::HomeFirstTurn
        | Scenario::HomeSecondTurn => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            LIBRARY_BINARY,
            TEST_ROM,
            HOME_SERVICE_BINARY,
        ],
        Scenario::TwoScreens => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            LIBRARY_BINARY,
            TWO_SCREEN_TEST_ROM,
        ],
        Scenario::Import => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            IMPORTED_ROM,
            IMPORTED_COVER,
            IMPORTED_PACKAGE,
            DAMAGED_PACKAGE,
        ],
        Scenario::GamesDrive => &[GAMEPAD_BINARY, PLAY_RECORDING, TEST_ROM],
        Scenario::WindowsGame => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            WINDOWS_INSTALLER,
            WINDOWS_PATCH,
            ASKING_INSTALLER,
            VULKAN_DRIVER,
        ],
        Scenario::NativeGame => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            RECIPE,
            RECIPE_DOWNLOAD,
            PLAYERS_FILE,
        ],
        Scenario::TouchApp => &[GAMEPAD_BINARY, APP_RECIPE, APP_DOWNLOAD, APP_VIDEO],
        Scenario::Endurance => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            TEST_ROM,
            GAME_GEAR_ROM,
            GAMECUBE_DISC,
            MASTER_SYSTEM_ROM,
            WII_DISC,
            APP_RECIPE,
            APP_DOWNLOAD,
        ],
        Scenario::BathynomosApp => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            BATHYNOMOS_APPS_LIST,
            BATHYNOMOS_APPS_NEWER_LIST,
            BATHYNOMOS_APPS_DOWNLOAD,
        ],
        Scenario::Catalogue => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            CATALOGUE_ADDRESS,
            CATALOGUE_INDEX,
            CATALOGUE_DOWNLOAD,
            CATALOGUE_ENGINE,
        ],
        Scenario::PlayerEngine => &[
            GAMEPAD_BINARY,
            PLAY_RECORDING,
            PLAYER_ENGINE,
            GAME_OF_ENGINE,
            FILE_OF_ENGINE,
        ],
        Scenario::TwoDiscs => &[GAMEPAD_BINARY, FIRST_TEST_DISC, SECOND_TEST_DISC],
        Scenario::SeveralConsoles => &[
            GAMEPAD_BINARY,
            DREAMCAST_DISC,
            GAME_GEAR_ROM,
            GAMECUBE_DISC,
            MASTER_SYSTEM_ROM,
            WII_DISC,
        ],
        Scenario::MachineFit => &[GAMEPAD_BINARY, HEAVY_GAME, REFUSED_GAME],
        Scenario::Boot
        | Scenario::Services
        | Scenario::Crash
        | Scenario::EarlyCrash
        | Scenario::Hang
        | Scenario::InitrdFailure
        | Scenario::SystemFailure
        | Scenario::Rescue
        | Scenario::DamagedSystem
        | Scenario::AlteredKernel
        | Scenario::NoSession
        | Scenario::SelfTest => &[],
    }
}

/// The folders of the payload whose content is on the USB drive of `scenario`, which imports it.
pub fn drive_folders(scenario: Scenario) -> Vec<&'static str> {
    match scenario {
        Scenario::Endurance => vec![PAYLOAD_GAMES, PAYLOAD_SEVERAL_CONSOLES, PAYLOAD_TOUCH_APP],
        _ => vec![games_folder(scenario)],
    }
}

/// The folder of the payload that holds the games `scenario` imports.
pub fn games_folder(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::MyDevices => PAYLOAD_SHELF,
        Scenario::TwoScreens => PAYLOAD_TWO_SCREENS,
        Scenario::TwoDiscs => PAYLOAD_TWO_DISCS,
        Scenario::SeveralConsoles => PAYLOAD_SEVERAL_CONSOLES,
        Scenario::MachineFit => PAYLOAD_MACHINE_FIT,
        Scenario::WindowsGame => PAYLOAD_WINDOWS_INSTALLER,
        Scenario::NativeGame => PAYLOAD_NATIVE_GAME,
        Scenario::TouchApp => PAYLOAD_TOUCH_APP,
        Scenario::Catalogue => PAYLOAD_CATALOGUE,
        Scenario::PlayerEngine => PAYLOAD_PLAYER_ENGINE,
        Scenario::Import => PAYLOAD_IMPORT,
        _ => PAYLOAD_GAMES,
    }
}

/// tmpfiles.d lines that have the shell take the list of the payload for that of the image.
fn bathynomos_apps_tmpfiles() -> String {
    let drop_in = format!(
        "[Service]\nExecStart=\nExecStart=/usr/bin/bathynomos-shell --bathynomos-apps /run/payload/{BATHYNOMOS_APPS}\n"
    );
    file(
        &format!("{RUNTIME_USER_UNITS}/{SHELL_UNIT}.d/50-vm.conf"),
        &drop_in,
    )
}

const PAYLOAD_MOUNT_UNIT: &str = "\
[Unit]
Description=BathynomOS VM test payload share
ConditionPathExists=!/etc/initrd-release
Wants=modprobe@9pnet_virtio.service
After=modprobe@9pnet_virtio.service

[Mount]
What=bathynomos-payload
Where=/run/payload
Type=9p
Options=ro,trans=virtio,version=9p2000.L,msize=262144
";

/// Where the guest runs the checks from, on its root partition: the checks start themselves
/// as the engine of game units, which see `/run`, where the payload is, and `/var` empty.
const GAMES_CHECK_PATH: &str = "/srv/bathynomos-vm/bathynomos-games-systemd";

/// Guest unit that installs the checks at [`GAMES_CHECK_PATH`] before the session starts.
const PAYLOAD_SERVICE: &str = "bathynomos-vm-payload.service";

fn payload_service_unit() -> String {
    format!(
        "\
[Unit]
Description=Install the game unit checks from the VM test payload
ConditionPathExists=!/etc/initrd-release
RequiresMountsFor=/run/payload
Before=bathynomos-session.service

[Service]
Type=oneshot
ExecStart=/usr/bin/install -D --mode=0755 /run/payload/{GAMES_CHECK_BINARY} {GAMES_CHECK_PATH}
"
    )
}

/// Guest unit that installs [`VULKAN_DRIVER`] where games see it, before the session starts.
const VULKAN_SERVICE: &str = "bathynomos-vm-vulkan.service";

/// Where the driver is installed, and where Vulkan's loader is told of it.
const VULKAN_DRIVER_PATH: &str = "/srv/bathynomos-vm/libvulkan_lvp.so";
const VULKAN_DRIVER_MANIFEST: &str = "/etc/vulkan/icd.d/bathynomos-vm.json";

fn vulkan_service_unit() -> String {
    format!(
        "\
[Unit]
Description=Install the Vulkan driver of the VM test payload
ConditionPathExists=!/etc/initrd-release
RequiresMountsFor=/run/payload
Before=bathynomos-session.service

[Service]
Type=oneshot
ExecStart=/usr/bin/install -D --mode=0644 /run/payload/{VULKAN_DRIVER} {VULKAN_DRIVER_PATH}
"
    )
}

/// tmpfiles.d line that tells Vulkan's loader of the driver.
fn vulkan_manifest_tmpfiles() -> String {
    let manifest = json!({
        "file_format_version": "1.0.1",
        "ICD": { "library_path": VULKAN_DRIVER_PATH, "api_version": "1.4.0" },
    });
    file(VULKAN_DRIVER_MANIFEST, &manifest.to_string())
}

/// The wired connection of the image, with the router and the name server that a home network
/// announces, and that QEMU leaves out of a network that leads nowhere. Neither answers, but
/// NetworkManager starts the resolver of the console only for a name server, and a program
/// reaches that resolver through its default route.
fn home_network_tmpfiles() -> String {
    let profile = format!(
        "{WIRED_CONNECTION}\n[ipv4]\nmethod=auto\nroute1=0.0.0.0/0,{ROUTER}\ndns={NAME_SERVER};\n"
    );
    // NetworkManager ignores a profile that others can read.
    format!(
        "d {RUNTIME_CONNECTIONS} 0700 root root -\n\
         f~ {RUNTIME_CONNECTIONS}/bathynomos-wired.nmconnection 0600 root root - {}\n",
        BASE64.encode(profile)
    )
}

const WIRED_CONNECTION: &str = include_str!(
    "../../../image/mkosi.extra/usr/lib/NetworkManager/system-connections/bathynomos-wired.nmconnection"
);
const RUNTIME_CONNECTIONS: &str = "/run/NetworkManager/system-connections";
const ROUTER: &str = "10.0.2.2";
const NAME_SERVER: &str = "10.0.2.3";

/// System unit that imports the payload's games into the player's library, as the
/// player, before the session starts. In the power cuts scenario, only the first boot does: a
/// later one would bring back a game that a cut lost.
const LIBRARY_SERVICE: &str = "bathynomos-vm-library.service";

fn library_unit(scenario: Scenario) -> String {
    let games = games_folder(scenario);
    let condition = match scenario {
        Scenario::PowerCuts => format!("ConditionPathExists=!{FIRST_BOOT_RECORD}\n"),
        _ => String::new(),
    };
    format!(
        "\
[Unit]
Description=Import the VM test payload's games into the library
ConditionPathExists=!/etc/initrd-release
{condition}\
RequiresMountsFor=/run/payload /var/lib/bathynomos
Before=bathynomos-session.service

[Service]
Type=oneshot
User=bathynomos
ExecStart=/run/payload/{LIBRARY_BINARY} /run/payload/{games}
"
    )
}

/// System unit that exports the player's saves and library when the VM shuts down, in the scenarios
/// that play. The game runs under the player's user manager, so the unit starts before
/// that manager and stops after it, once the game has written its save. What an earlier boot
/// exported goes first: its write-ahead log would be read as that of the newer database.
const SAVES_SERVICE: &str = "bathynomos-vm-saves.service";

const SAVES_SERVICE_UNIT: &str = "\
[Unit]
Description=Export the player's saves and library to the VM test host
ConditionPathExists=!/etc/initrd-release
RequiresMountsFor=/run/bathynomosvm /var/lib/bathynomos
Before=bathynomos-session.service user@1000.service

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStop=/usr/bin/rm --recursive --force /run/bathynomosvm/saves /run/bathynomosvm/library
ExecStop=/usr/bin/cp --recursive --no-preserve=ownership /var/lib/bathynomos/saves /var/lib/bathynomos/library /run/bathynomosvm/
";

/// System unit of the scenarios that use a gamepad: plugs a USB gamepad into a virtual host
/// controller of the guest and replays a recording through it or drives the console with it.
/// The gamepad stays plugged in once that is done: like the saves' unit, this one starts before
/// the player's user manager and stops after it. Unplugged while the console stops, it would
/// make the compositor set an intercept mode that InputPlumber refuses without polkit. An
/// update is applied in every boot until the new version starts, but once in rollback.
fn gamepad_unit(scenario: Scenario, machine: Machine<'_>) -> String {
    let mut options = String::new();
    if machine.controllers > 0 {
        options.push_str("--handheld ");
    }
    if machine.emulated {
        options.push_str("--emulated ");
    }
    let mode = match scenario {
        Scenario::Play => format!("play /run/payload/{PLAY_RECORDING} --seconds {PLAY_SECONDS}"),
        Scenario::TwoScreens => {
            format!("two-screens /run/payload/{PLAY_RECORDING} --seconds {PLAY_SECONDS}")
        }
        Scenario::RoundTrips => {
            format!("round-trips /run/payload/{PLAY_RECORDING} --count {ROUND_TRIPS}")
        }
        Scenario::ShellKilled => format!("kill-shell /run/payload/{PLAY_RECORDING}"),
        Scenario::Import => format!("import /run/payload/{PLAY_RECORDING}"),
        Scenario::GamesDrive => format!("games-drive /run/payload/{PLAY_RECORDING}"),
        Scenario::WindowsGame => format!("windows-game /run/payload/{PLAY_RECORDING}"),
        Scenario::NativeGame => format!("native-game /run/payload/{PLAY_RECORDING}"),
        Scenario::EmptyBattery => format!("drain-battery /run/payload/{PLAY_RECORDING}"),
        Scenario::TouchApp => "touch-app".to_owned(),
        Scenario::BathynomosApp => format!("bathynomos-app /run/payload/{PLAY_RECORDING}"),
        Scenario::Catalogue => format!("catalogue /run/payload/{PLAY_RECORDING}"),
        Scenario::PlayerEngine => format!("player-engine /run/payload/{PLAY_RECORDING}"),
        Scenario::TwoDiscs => "two-discs".to_owned(),
        Scenario::SeveralConsoles => {
            let names = CONSOLES.map(|console| console.first_picture);
            format!("several-consoles {}", names.join(" "))
        }
        Scenario::MachineFit => "machine-fit".to_owned(),
        Scenario::Profiles => format!("profiles /run/payload/{PLAY_RECORDING}"),
        Scenario::Achievements => format!("achievements /run/payload/{PLAY_RECORDING}"),
        Scenario::MyDevices => {
            format!("my-devices /run/payload/{PLAY_RECORDING} --console ${{{CONSOLE_VARIABLE}}}")
        }
        Scenario::DevicesApart => {
            format!("devices-apart /run/payload/{PLAY_RECORDING} --console ${{{CONSOLE_VARIABLE}}}")
        }
        Scenario::HomeServer => format!("home-server --until {HOME_OVER}"),
        Scenario::HomePairing => format!("home-pairing --machine ${{{CONSOLE_VARIABLE}}}"),
        Scenario::HomeFirstTurn => format!("home-turn /run/payload/{PLAY_RECORDING}"),
        Scenario::HomeSecondTurn => {
            format!("home-turn /run/payload/{PLAY_RECORDING} --goes-on")
        }
        Scenario::Endurance => {
            format!("endurance /run/payload/{PLAY_RECORDING} --seconds ${{{LENGTH_VARIABLE}}}")
        }
        Scenario::Update | Scenario::Rollback => "update --pictured".to_owned(),
        Scenario::OnlineUpdate => "update --online --pictured".to_owned(),
        // A picture would need the connection to QEMU that an armed cut holds.
        Scenario::PowerCuts => format!("update-with-save /run/payload/{PLAY_RECORDING}"),
        Scenario::Install => "install".to_owned(),
        Scenario::FactoryReset => "factory-reset".to_owned(),
        Scenario::ResetPowerCut => "reset-again".to_owned(),
        Scenario::Recovery => "recover".to_owned(),
        Scenario::InputPlumberKilled => {
            format!("kill-input-plumber /run/payload/{PLAY_RECORDING}")
        }
        _ => format!("replay /run/payload/{GAMEPAD_RECORDING}"),
    };
    let (condition, before) = match scenario {
        Scenario::Endurance => (String::new(), BRIEF_SLEEP.to_owned()),
        Scenario::Update | Scenario::OnlineUpdate | Scenario::PowerCuts => {
            (format!("ConditionPathExists=!{ON_TRIAL}\n"), String::new())
        }
        Scenario::Install => (format!("{ON_THE_MEDIUM}\n"), String::new()),
        Scenario::Rollback => (
            format!("ConditionPathExists=!{UPDATE_APPLIED}\n"),
            format!("ExecStartPre=/usr/bin/touch {UPDATE_APPLIED}\n"),
        ),
        _ => (String::new(), String::new()),
    };
    format!(
        "\
[Unit]
Description=Drive the console with a USB gamepad (VM {} scenario)
ConditionPathExists=!/etc/initrd-release
{condition}RequiresMountsFor=/run/bathynomosvm /run/payload /sys/kernel/config
Before=bathynomos-session.service user@1000.service

[Service]
Type=exec
MemoryTHP=disable
ExecStartPre=/usr/bin/modprobe --all usbip-vudc vhci-hcd libcomposite usb_f_fs
{before}ExecStart=/run/payload/{GAMEPAD_BINARY} {options}{mode}
ExecStop=/run/payload/{GAMEPAD_BINARY} unplug
",
        scenario
    )
}

/// System unit of the empty battery scenario: a battery in use, before anything looks for one. It
/// is the kernel's simulated one, whose charge is a parameter of its module.
const BATTERY_SERVICE: &str = "bathynomos-vm-battery.service";

const BATTERY_UNIT: &str = "\
[Unit]
Description=Battery in use (VM empty battery scenario)
ConditionPathExists=!/etc/initrd-release
Before=bathynomos-session.service upower.service

[Service]
Type=oneshot
ExecStart=/usr/bin/modprobe test_power ac_online=off usb_online=off battery_status=discharging
";

/// System unit of the same scenario, which the sleep brings along: the battery is found empty when
/// the machine wakes, before any program knows that it did.
const EMPTY_BATTERY_SERVICE: &str = "bathynomos-vm-empty-battery.service";

const EMPTY_BATTERY_UNIT: &str = "\
[Unit]
Description=Battery that sleep has emptied (VM empty battery scenario)
DefaultDependencies=no
After=systemd-suspend.service
Before=suspend.target

[Service]
Type=oneshot
ExecStart=/usr/bin/sh -c 'echo 1 > /sys/module/test_power/parameters/battery_capacity'
";

/// The environment variable of [`GAMEPAD_UNIT`] that tells how long the endurance scenario lasts.
const LENGTH_VARIABLE: &str = "BATHYNOMOS_VM_SECONDS";

/// The one that tells which machine of its network this is.
const CONSOLE_VARIABLE: &str = "BATHYNOMOS_VM_CONSOLE";

/// Where the drives of its consoles tell each other how far they are.
const STEPS_MOUNT_UNIT: &str = "\
[Unit]
Description=BathynomOS VM steps of the other consoles
ConditionPathExists=!/etc/initrd-release
Wants=modprobe@9pnet_virtio.service
After=modprobe@9pnet_virtio.service

[Mount]
What=bathynomos-steps
Where=/run/steps
Type=9p
Options=rw,trans=virtio,version=9p2000.L,msize=262144,cache=none
";

/// The unit of the service that docs/home-service.md installs.
const HOME_SERVICE: &str = "bathynomos-home.service";
const HOME_SERVICE_UNIT: &str =
    include_str!("../../../home/bathynomos-home/dist/bathynomos-home.service");

/// What makes this machine the `console` of its number on the network that `scenario` shares
/// with others. In the my devices scenario, the first one alone starts with games.
pub fn console_credentials(scenario: Scenario, console: u32) -> Vec<Credential> {
    let mut credentials = vec![
        Credential::new("systemd.extra-unit.run-steps.mount", STEPS_MOUNT_UNIT),
        Credential::new(
            format!("systemd.unit-dropin.{GAMEPAD_UNIT}"),
            format!(
                "[Unit]\nRequiresMountsFor=/run/steps\n\
                 [Service]\nEnvironment={CONSOLE_VARIABLE}={console}\n"
            ),
        ),
    ];
    if scenario == Scenario::MyDevices && console != 1 {
        credentials.push(Credential::new(
            format!("systemd.unit-dropin.{LIBRARY_SERVICE}"),
            "[Service]\nExecStart=\nExecStart=/usr/bin/true\n",
        ));
    }
    credentials
}

/// Has the kernel stop a sleep once every program is frozen, wait a second and wake up, which it
/// counts as a sleep. The virtual graphics card loses its pictures in a real one, which only the
/// empty battery scenario has, with its screens off. The clock of the watchdogs, which a real
/// sleep stops, runs on: the five seconds that the kernel waits by itself would end the shell.
const BRIEF_SLEEP: &str = "\
ExecStartPre=/usr/bin/sh -c 'echo freezer > /sys/power/pm_test'
ExecStartPre=/usr/bin/sh -c 'echo 1 > /sys/module/suspend/parameters/pm_test_delay'
";

/// What makes the endurance scenario last `length`.
pub fn length_credential(length: Duration) -> Credential {
    Credential::new(
        format!("systemd.unit-dropin.{GAMEPAD_UNIT}"),
        format!(
            "[Service]\nEnvironment={LENGTH_VARIABLE}={}\n",
            length.as_secs()
        ),
    )
}

/// System unit of the services scenario: a sound card with speakers and a headphone jack, before
/// the session starts. It is the kernel's loopback card, with the controls that tell the sound
/// server of both.
const SOUND_CARD_SERVICE: &str = "bathynomos-vm-sound-card.service";

/// The controls, as `alsactl` saves them, and where the guest finds them.
const SOUND_CARD_CONTROLS: &str = include_str!("../../../tests/sound-card/headphones.state");
const SOUND_CARD_CONTROLS_PATH: &str = "/run/bathynomos-vm-sound-card.state";

fn sound_card_unit() -> String {
    format!(
        "\
[Unit]
Description=Sound card with a headphone jack (VM services scenario)
ConditionPathExists=!/etc/initrd-release
Before=bathynomos-session.service

[Service]
Type=oneshot
ExecStart=/usr/bin/modprobe snd-aloop
ExecStart=/usr/bin/alsactl --no-ucm --no-init-fallback --file {SOUND_CARD_CONTROLS_PATH} restore Loopback
"
    )
}

/// Commands of a user unit that wait for the sound card to play through its speakers, then for
/// headphones to take the sound once plugged in, and give it back once unplugged. The image has
/// no grep.
fn use_headphones() -> String {
    let wait_for = |route: &str| {
        format!(
            "ExecStart=/usr/bin/timeout 30 sh -c 'until case $$(pw-cli enum-params alsa_card.platform-snd_aloop.0 Route) in *analog-output-{route}*) ;; *) false ;; esac; do sleep 0.2; done'\n"
        )
    };
    let jack = |plugged: &str| {
        format!(
            "ExecStart=/usr/bin/amixer --quiet --card Loopback cset \"iface=CARD,name='Headphone Jack'\" {plugged}\n"
        )
    };
    [
        wait_for("speaker"),
        jack("on"),
        wait_for("headphones"),
        jack("off"),
        wait_for("speaker"),
    ]
    .concat()
}

/// User unit of the services scenario: does, as the shell will, what the player's session
/// may do without a prompt, and checks that a USB drive cannot be mounted writable. The
/// shell mounts the drive as soon as it sees it: the unit checks that mount, then ends it,
/// once the shell no longer reads the drive, to ask for its own. Last, headphones are plugged
/// in and out.
///
/// systemd would expand `$`, so the shell's own are written `$$`.
fn services_unit() -> String {
    let drive = format!("/dev/disk/by-label/{USB_DRIVE_LABEL}");
    let device_unit = format!("dev-disk-by\\x2dlabel-{USB_DRIVE_LABEL}.device");
    let read_only = format!(
        "/usr/bin/findmnt --source LABEL={USB_DRIVE_LABEL} --options ro,+nosuid,+nodev,+noexec"
    );
    let wait_for_the_mount = wait_for_the_mount();
    let use_headphones = use_headphones();
    format!(
        "\
[Unit]
Description=Use system services as the player's session (VM services scenario)
After=bathynomos-shell.service {device_unit}
Requisite=bathynomos-shell.service
Wants={device_unit}

[Service]
Type=oneshot
ExecStart=/usr/bin/timedatectl --no-ask-password set-timezone Europe/Paris
ExecStart=/usr/bin/localectl --no-ask-password set-locale LANG=fr_FR.UTF-8
{wait_for_the_mount}ExecStart={read_only}
ExecStart=/usr/bin/timeout 30 sh -c 'until udisksctl unmount --no-user-interaction --block-device {drive}; do sleep 0.2; done'
ExecStart=/usr/bin/sh -c 'if out=$$(udisksctl mount --no-user-interaction --block-device {drive} --options rw 2>&1); then exit 1; fi; case $$out in *\"not allowed\"*) ;; *) echo \"$$out\" >&2; exit 1;; esac'
ExecStart=/usr/bin/udisksctl mount --no-user-interaction --block-device {drive}
ExecStart={read_only}
{use_headphones}"
    )
}

/// Command of a user unit that waits until the shell mounted the USB drive.
fn wait_for_the_mount() -> String {
    format!(
        "\
ExecStart=/usr/bin/timeout 30 sh -c 'until findmnt --source LABEL={USB_DRIVE_LABEL} >/dev/null; do sleep 0.2; done'
"
    )
}

/// The shell's record of the first boot.
const FIRST_BOOT_RECORD: &str = "/var/lib/bathynomos/first-boot.toml";

/// Condition of the units of the install scenario that belong to the medium.
const ON_THE_MEDIUM: &str = "ConditionKernelCommandLine=bathynomos.installer";

/// User unit of the install scenario on the medium: the installer refuses the medium itself.
fn medium_unit() -> String {
    format!(
        "\
[Unit]
Description=Check that the installer refuses its medium (VM install scenario)
{ON_THE_MEDIUM}

[Service]
Type=oneshot
ExecStart=/usr/bin/sh -c 'test -b /dev/sda && test ! -e /dev/bathynomos/install/sda && case $$(systemctl --no-ask-password start bathynomos-install@sda.service 2>&1) in *\"Assertion failed\"*) ;; *) exit 1 ;; esac'
"
    )
}

/// User unit of the install scenario on the installed system: it speaks the language chosen
/// in the installer, which its first boot does not ask again, in a file that the player's
/// session owns, and `/usr` with its hash tree comes from the internal disk
/// although the USB drive holds the same.
fn installed_unit() -> String {
    // The image has no grep.
    let holds_line = |line: &str, file: &str| {
        format!(
            "/usr/bin/sh -c 'while read -r line; do test \"$$line\" = \"$$1\" && exit; done <\"$$2\"; \
             exit 1' sh '{line}' {file}"
        )
    };
    let language_chosen = holds_line("completed = \"language\"", FIRST_BOOT_RECORD);
    let in_french = holds_line("LANG=fr_FR.UTF-8", "/etc/locale.conf");
    let [[verity, system], _] = Arch::HOST.slots();
    format!(
        "\
[Unit]
Description=Check the state of the installed system (VM install scenario)
ConditionKernelCommandLine=!bathynomos.installer

[Service]
Type=oneshot
ExecStart=/usr/bin/test -O {FIRST_BOOT_RECORD}
ExecStart={language_chosen}
ExecStart={in_french}
ExecStart=/usr/bin/test -e /sys/block/dm-0/slaves/vda{verity} -a -e /sys/block/dm-0/slaves/vda{system}
"
    )
}

/// System unit of the wireless scenario: an access point on the second and third of three
/// simulated Wi-Fi radios, in a network namespace of its own, so that the console reaches it only
/// over the air. It gives addresses, and the time under the name of the console's server.
const ACCESS_POINT_SERVICE: &str = "bathynomos-vm-access-point.service";

const ACCESS_POINT_SERVICE_UNIT: &str = "\
[Unit]
Description=Wi-Fi networks in range (VM wireless scenario)
ConditionPathExists=!/etc/initrd-release
RequiresMountsFor=/run/payload

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/modprobe mac80211_hwsim radios=3
ExecStart=/usr/bin/ip netns add bathynomos-vm-air
ExecStart=/run/payload/radios/iw phy phy1 set netns name bathynomos-vm-air
ExecStart=/run/payload/radios/iw phy phy2 set netns name bathynomos-vm-air
# The kernel doubts a neighbour that gave no sign for this long, in milliseconds, instead of
# half a minute.
ExecStart=/usr/bin/sh -c 'echo 5000 > /proc/sys/net/ipv4/neigh/wlan0/base_reachable_time_ms'
ExecStart=/usr/bin/ip -n bathynomos-vm-air link add br0 type bridge
ExecStart=/usr/bin/ip -n bathynomos-vm-air address add 10.90.0.1/24 dev br0
ExecStart=/usr/bin/ip -n bathynomos-vm-air link set br0 up
# It gives the time that the clock has now, an hour ahead, whatever the checks do to the
# clock after.
ExecStart=/usr/bin/sh -c 'ip netns exec bathynomos-vm-air /run/payload/radios/bathynomos-test-radios time-server &'
# hostapd derives the addresses of its four networks at 2.4 GHz from this one, which NetworkManager
# may have changed.
ExecStart=/usr/bin/ip -n bathynomos-vm-air link set wlan1 address 02:00:00:00:01:00
# NetworkManager turns every radio of the machine off with the Wi-Fi, this one too.
ExecStart=/usr/bin/sh -c 'until systemctl --quiet is-active NetworkManager.service && [ \"$$(busctl get-property org.freedesktop.NetworkManager /org/freedesktop/NetworkManager org.freedesktop.NetworkManager WirelessEnabled)\" = \"b true\" ]; do sleep 0.2; done'
ExecStart=/usr/bin/ip netns exec bathynomos-vm-air /run/payload/radios/hostapd -B /run/payload/radios/hostapd.conf /run/payload/radios/hostapd-5ghz.conf
ExecStart=/usr/bin/ip netns exec bathynomos-vm-air /run/payload/radios/busybox udhcpd /run/payload/radios/udhcpd.conf
ExecStart=/usr/bin/ip netns exec bathynomos-vm-air /run/payload/radios/busybox dnsd -d -c /run/payload/radios/dnsd.conf
";

/// System units of the wireless scenario: restart NetworkManager when the player's session,
/// which may not, asks for it with a file.
const NETWORK_RESTART: &str = "bathynomos-vm-network-restart";

const NETWORK_RESTART_PATH_UNIT: &str = "\
[Unit]
Description=Wait for a request to restart NetworkManager (VM wireless scenario)
ConditionPathExists=!/etc/initrd-release

[Path]
PathExists=/run/bathynomos/vm-restart-network
";

const NETWORK_RESTART_SERVICE_UNIT: &str = "\
[Unit]
Description=Restart NetworkManager (VM wireless scenario)

[Service]
Type=oneshot
ExecStart=/usr/bin/rm /run/bathynomos/vm-restart-network
ExecStart=/usr/bin/systemctl restart NetworkManager.service
";

/// System units of the wireless scenario: have the access points do what the player's session
/// writes to a file. `lose` makes the console take a wrong counter for the reference of its
/// keys, as a faulty driver does, and drop all that follows until it has new ones. `router-off`
/// leaves the access points without a router behind them, until `router-on`.
const AIR: &str = "bathynomos-vm-air";

const AIR_PATH_UNIT: &str = "\
[Unit]
Description=Wait for a request to the access points (VM wireless scenario)
ConditionPathExists=!/etc/initrd-release

[Path]
PathExists=/run/bathynomos/vm-air
";

const AIR_SERVICE_UNIT: &str = "\
[Unit]
Description=Access points at fault (VM wireless scenario)

[Service]
Type=oneshot
ExecStart=/usr/bin/sh -ec '\
    request=$$(cat /run/bathynomos/vm-air); \
    rm /run/bathynomos/vm-air; \
    count() { for key in /sys/kernel/debug/ieee80211/phy[12]/keys/*; do if [ -e $$key/station ]; then echo $$1 > $$key/tx_spec; fi; done; }; \
    case $$request in \
        lose) count ffffffffff; sleep 2; count 1;; \
        router-off) ip -n bathynomos-vm-air address del 10.90.0.1/24 dev br0;; \
        router-on) ip -n bathynomos-vm-air address add 10.90.0.1/24 dev br0;; \
        *) exit 1;; \
    esac'
";

/// System unit of the wireless scenario: the Bluetooth adapter that `bluetooth.py` emulates on
/// the host, behind a USB serial converter.
const ADAPTER_SERVICE: &str = "bathynomos-vm-bluetooth-adapter.service";

const ADAPTER_SERVICE_UNIT: &str = "\
[Unit]
Description=Bluetooth adapter behind a USB serial converter (VM wireless scenario)
ConditionPathExists=!/etc/initrd-release
RequiresMountsFor=/run/payload

[Service]
Type=exec
ExecStartPre=/usr/bin/udevadm wait --timeout=60 /dev/ttyUSB0
ExecStart=/run/payload/radios/btattach --bredr /dev/ttyUSB0 --protocol h4 --speed 115200
";

/// Drop-in of the network services in the wireless scenario: they start only once the
/// compositor listens, so a session that waited for one of them would never start.
/// The drop-ins also apply in the initrd, which must not start them either.
const LATE_NETWORK_DROPIN: &str = "\
[Service]
ExecStartPre=+/usr/bin/sh -c 'until [ -S /run/user/1000/wayland-bathynomos ]; do sleep 0.2; done'
";

/// User unit of the wireless scenario: drives the networks as the shell does, and pairs headphones.
fn wireless_unit() -> String {
    format!(
        "\
[Unit]
Description=Use a cable, Wi-Fi networks and headphones as the player's session (VM wireless scenario)
After=bathynomos-compositor.service
Requisite=bathynomos-compositor.service

[Service]
Type=oneshot
TimeoutStartSec=infinity
ExecStart=/run/payload/{RADIOS_BINARY}
"
    )
}

/// Set by systemd-boot when it starts a version that is on trial.
const ON_TRIAL: &str =
    "/sys/firmware/efi/efivars/LoaderBootCountPath-4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";

/// The condition of a boot that did not carry out a factory reset.
const NOT_RESET: &str = "!/run/systemd/factory-reset-complete";

/// File among the player's data that tells that the update was applied, or is about to be.
const UPDATE_APPLIED: &str = "/var/lib/bathynomos/.vm-update-applied";

const WRITE_UPDATE_UNIT: &str = "bathynomos-vm-write-update.service";

/// User unit of the factory reset scenario, which the gamepad's drive starts: starts the
/// update that the shell found on the USB drive, and says once it writes to the free slot.
fn write_update_unit() -> String {
    // The system partition that is not running on a disk that was never updated.
    let [_, [_, free_slot]] = Arch::HOST.slots();
    format!(
        "\
[Unit]
Description=Write the update on the USB drive (VM factory reset scenario)

[Service]
Type=oneshot
TimeoutStartSec=90
SyslogIdentifier=bathynomos-vm-write-update
ExecStart=/usr/bin/sh -c 'free=$$(lsblk -no PARTTYPE /dev/vda{free_slot}); test -n \"$$free\" || exit 1; updatectl --no-ask-password update & until [ \"$$(lsblk -no PARTTYPE /dev/vda{free_slot})\" != \"$$free\" ]; do sleep 0.1; done; echo update being written; wait'
"
    )
}

/// User unit of the scenarios that follow the player's data: writes a file among it if there
/// is none, and checks it otherwise, before the shell shows the home from which the gamepad
/// starts.
fn data_unit() -> String {
    format!(
        "\
[Unit]
Description=Check the player's data (VM scenarios)
Before=bathynomos-shell.service

[Service]
Type=oneshot
WorkingDirectory=/var/lib/bathynomos
SyslogIdentifier={DATA_IDENTIFIER}
ExecStart=/usr/bin/sh -c 'if [ -e .vm-data ]; then sha256sum --quiet --check .vm-data.sum && echo {DATA_INTACT} || echo {DATA_LOST}; else head --bytes=16M /dev/urandom >.vm-data && sha256sum .vm-data >.vm-data.sum && sync && echo {DATA_WRITTEN}; fi'
"
    )
}

/// System unit of the update scenarios that logs the version of the system. What an update cut
/// short left on the boot partition stands in its place, which no scenario expects.
fn version_unit() -> String {
    format!(
        "\
[Unit]
Description=Log the version of the system (VM update scenarios)
ConditionPathExists=!/etc/initrd-release

[Service]
Type=oneshot
SyslogIdentifier={VERSION_IDENTIFIER}
ExecStart=/usr/bin/sh -c '. /usr/lib/os-release; set -- /boot/FSCK*; if [ -e \"$$1\" ]; then echo \"$$1 is left\"; else echo $$IMAGE_VERSION; fi'
"
    )
}

/// System unit of the scenarios with a server of the internet: adds the names of the one of the
/// harness to the hosts and its certificate to the authorities of the image, whose own files stay
/// as they are.
const SERVER_SERVICE: &str = "bathynomos-vm-server.service";
const SERVER_CERTIFICATE: &str = "/run/bathynomos-vm-server.crt";

fn server_unit(hosts: &[&str]) -> String {
    let added = |line: &str, to: &str| {
        let whole = format!("/run/bathynomos-vm-{}", to.rsplit('/').next().unwrap_or(to));
        format!(
            "ExecStart=/usr/bin/sh -c '{{ cat {to} && {line}; }} >{whole}'\n\
             ExecStart=/usr/bin/mount --bind {whole} {to}\n"
        )
    };
    let hosts = added(
        &format!("echo {} {}", online::ADDRESS, hosts.join(" ")),
        "/etc/hosts",
    );
    let authorities = added(
        &format!("cat {SERVER_CERTIFICATE}"),
        "/etc/ssl/certs/ca-certificates.crt",
    );
    format!(
        "\
[Unit]
Description=Answer for a server of the internet (VM scenarios)
ConditionPathExists=!/etc/initrd-release
After=systemd-tmpfiles-setup.service
Before=display-manager.service

[Service]
Type=oneshot
RemainAfterExit=yes
{hosts}{authorities}"
    )
}

/// System unit of the update scenario: empties the kernel image of the first update as the
/// guest restarts, which is what a power cut right after the update leaves: systemd-sysupdate
/// renames the file last, and Linux writes the size of a renamed file later on this file
/// system.
const LOSE_UPDATE_SERVICE: &str = "bathynomos-vm-lose-update.service";

fn lose_update_unit() -> String {
    format!(
        "\
[Unit]
Description=Lose the first update (VM update scenario)
ConditionPathExists=!/etc/initrd-release
ConditionPathExists=!{UPDATE_LOST}
# Not RequiresMountsFor=: the automount expires, and would stop this unit with it.
After=boot.automount boot.mount

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/true
ExecStop=/usr/bin/sh -c 'for kernel in /boot/EFI/Linux/%M_*+3*.efi; do [ -s \"$$kernel\" ] && truncate --size=0 \"$$kernel\" && touch {UPDATE_LOST}; done'
"
    )
}

/// File that tells that the first update was lost.
const UPDATE_LOST: &str = "/var/lib/bathynomos/.vm-update-lost";

/// System unit that leaves the shell without a graphics driver, so that it starts and ends
/// before its first frame: while the version is on trial in the rollback scenario, until the
/// factory reset in the recovery one.
const BREAK_SHELL_SERVICE: &str = "bathynomos-vm-break-shell.service";

/// Drop-in that leaves a program without a graphics driver.
const NO_GRAPHICS: &str = "[Service]\nEnvironment=__EGL_VENDOR_LIBRARY_DIRS=/nonexistent\n";

fn break_shell_unit(scenario: Scenario) -> String {
    let condition = if scenario == Scenario::Rollback {
        ON_TRIAL
    } else {
        NOT_RESET
    };
    let drop_in = NO_GRAPHICS.escape_default();
    format!(
        "\
[Unit]
Description=Keep the shell from drawing (VM {scenario} scenario)
ConditionPathExists=!/etc/initrd-release
ConditionPathExists={condition}
After=systemd-factory-reset-complete.service
Before=bathynomos-session.service

[Service]
Type=oneshot
ExecStart=/usr/bin/mkdir --parents /run/systemd/user/bathynomos-shell.service.d
ExecStart=/usr/bin/sh -c 'printf \"{drop_in}\" > /run/systemd/user/bathynomos-shell.service.d/50-vm.conf'
"
    )
}

/// User unit of the games scenario: runs the checks against the compositor once it is
/// ready, with the player's data directory as the one game units must not see.
fn games_check_unit() -> String {
    format!(
        "\
[Unit]
Description=Check game units against the compositor (VM games scenario)
After=bathynomos-compositor.service
Requisite=bathynomos-compositor.service

[Service]
Type=oneshot
SyslogIdentifier={GAMES_CHECK_IDENTIFIER}
ExecStart={GAMES_CHECK_PATH} run --windows-game \"/run/payload/{WINDOWS_GAME}\" --windows-menus /run/payload/{WINDOWS_MENUS} /var/lib/bathynomos
"
    )
}

/// Directory of runtime user units, searched by every user service manager.
const RUNTIME_USER_UNITS: &str = "/run/systemd/user";

/// A systemd credential delivered as an SMBIOS type 11 string.
#[derive(Debug, PartialEq, Eq)]
pub struct Credential {
    pub name: String,
    pub value: String,
}

impl Credential {
    fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    /// The SMBIOS string; the base64 form keeps arbitrary content free of commas.
    pub fn smbios_value(&self) -> String {
        format!(
            "io.systemd.credential.binary:{}={}",
            self.name,
            BASE64.encode(&self.value)
        )
    }
}

/// The service that turns `udev.rules.*` credentials into rules, before udev starts.
const UDEV_CREDENTIALS_SERVICE: &str = "systemd-udev-load-credentials.service";

/// The rules that mark the built-in panels of the machine, as a profile of a real one would
/// where its connector does not tell; none when no output is built in.
fn panel_rules(outputs: &[Output]) -> Option<Credential> {
    let rules: String = outputs
        .iter()
        .filter(|output| output.built_in)
        .map(|output| {
            format!(
                "SUBSYSTEM==\"drm\", KERNEL==\"card*-{}\", ENV{{BATHYNOMOS_BUILT_IN}}=\"1\"\n",
                output.connector
            )
        })
        .collect();
    (!rules.is_empty()).then(|| Credential::new("udev.rules.90-bathynomos-vm-panels", rules))
}

/// The rule that keeps the driver of a slow graphics card from loading for longer than the rest
/// of the system takes to start. Only the firmware's framebuffer is there meanwhile.
fn slow_graphics_rule(late_graphics: bool) -> Option<Credential> {
    late_graphics.then(|| {
        Credential::new(
            "udev.rules.10-bathynomos-vm-slow-graphics",
            "ACTION==\"add\", SUBSYSTEM==\"pci\", ATTR{class}==\"0x030000\", \
             PROGRAM=\"/usr/bin/sleep 8\"\n",
        )
    })
}

/// The programs that systemd restarts when they are slow to start or to answer.
const WATCHED_UNITS: [&str; 3] = [COMPOSITOR_UNIT, SHELL_UNIT, RECOVERY_UNIT];

/// Ten times the limits of the image's units, for a processor that QEMU emulates: it is many
/// times slower than that of any machine the limits are meant for.
const EMULATED_LIMITS: &str =
    "[Unit]\nStartLimitIntervalSec=1500\n[Service]\nWatchdogSec=50\nTimeoutStartSec=300\n";

/// The same for the graphics card, which the session waits for.
const EMULATED_GPU_LIMIT: &str = "[Unit]\nJobRunningTimeoutSec=200\n";

/// The same for the first screen of a version on trial.
const EMULATED_CONFIRMATION_LIMIT: &str = "[Unit]\nJobTimeoutSec=1200\n";

/// The same for how long logind waits for the shell before it powers off.
const EMULATED_INHIBITOR_LIMIT: &str = "[Login]\nInhibitDelayMaxSec=50\n";

/// Settings of logind, which apply after the image's when their file name sorts after its own.
const LOGIND_DROP_INS: &str = "/run/systemd/logind.conf.d";

/// tmpfiles.d lines that give the watched units [`EMULATED_LIMITS`], and logind
/// [`EMULATED_INHIBITOR_LIMIT`].
fn emulated_limits_tmpfiles() -> String {
    let drop_ins = WATCHED_UNITS.map(|unit| {
        let drop_ins = format!("{RUNTIME_USER_UNITS}/{unit}.d");
        directory(&drop_ins) + &file(&format!("{drop_ins}/50-vm-emulated.conf"), EMULATED_LIMITS)
    });
    [
        directory(RUNTIME_USER_UNITS),
        drop_ins.concat(),
        directory(LOGIND_DROP_INS),
        file(
            &format!("{LOGIND_DROP_INS}/60-vm-emulated.conf"),
            EMULATED_INHIBITOR_LIMIT,
        ),
    ]
    .concat()
}

/// All credentials needed to run `scenario` on `outputs`, with the journal forwarded to the host
/// on vsock port `journal_port`.
pub fn credentials(scenario: Scenario, machine: Machine<'_>, journal_port: u32) -> Vec<Credential> {
    let mut credentials = vec![
        Credential::new(
            "journal.forward_to_socket",
            format!("vsock:{VMADDR_CID_HOST}:{journal_port}"),
        ),
        Credential::new(
            "systemd.extra-unit.run-bathynomosvm.mount",
            RESULTS_MOUNT_UNIT,
        ),
        Credential::new(
            format!("systemd.extra-unit.{RESULTS_SERVICE}"),
            RESULTS_SERVICE_UNIT,
        ),
        Credential::new(
            format!("systemd.extra-unit.{LATE_FRAMES_SERVICE}"),
            LATE_FRAMES_SERVICE_UNIT,
        ),
    ];
    credentials.extend(panel_rules(machine.outputs));
    credentials.extend(slow_graphics_rule(machine.late_graphics));
    match scenario {
        Scenario::Boot
        | Scenario::Rescue
        | Scenario::DamagedSystem
        | Scenario::AlteredKernel
        | Scenario::SelfTest => {}
        Scenario::Services => credentials.extend([
            Credential::new(
                format!("systemd.extra-unit.{SOUND_CARD_SERVICE}"),
                sound_card_unit(),
            ),
            Credential::new(
                "tmpfiles.extra",
                file(SOUND_CARD_CONTROLS_PATH, SOUND_CARD_CONTROLS)
                    + &session_unit_tmpfiles(SERVICES_UNIT, &services_unit()),
            ),
        ]),
        Scenario::Update | Scenario::Rollback => {
            credentials.extend([
                Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
                Credential::new(
                    format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                    gamepad_unit(scenario, machine),
                ),
                Credential::new(format!("systemd.extra-unit.{VERSION_UNIT}"), version_unit()),
            ]);
            credentials.push(if scenario == Scenario::Rollback {
                Credential::new(
                    format!("systemd.extra-unit.{BREAK_SHELL_SERVICE}"),
                    break_shell_unit(scenario),
                )
            } else {
                Credential::new(
                    format!("systemd.extra-unit.{LOSE_UPDATE_SERVICE}"),
                    lose_update_unit(),
                )
            });
        }
        Scenario::OnlineUpdate => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
            Credential::new(format!("systemd.extra-unit.{VERSION_UNIT}"), version_unit()),
        ]),
        Scenario::PowerCuts | Scenario::ResetPowerCut => {
            credentials.extend([
                Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
                Credential::new(
                    format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                    gamepad_unit(scenario, machine),
                ),
                Credential::new(format!("systemd.extra-unit.{VERSION_UNIT}"), version_unit()),
                Credential::new(
                    "tmpfiles.extra",
                    session_unit_tmpfiles(DATA_UNIT, &data_unit()),
                ),
            ]);
            if scenario == Scenario::PowerCuts {
                credentials.extend([
                    Credential::new(
                        format!("systemd.extra-unit.{LIBRARY_SERVICE}"),
                        library_unit(scenario),
                    ),
                    Credential::new(
                        format!("systemd.extra-unit.{SAVES_SERVICE}"),
                        SAVES_SERVICE_UNIT,
                    ),
                ]);
            }
        }
        Scenario::FactoryReset => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
            Credential::new(format!("systemd.extra-unit.{VERSION_UNIT}"), version_unit()),
            Credential::new(
                "tmpfiles.extra",
                [
                    session_unit_tmpfiles(DATA_UNIT, &data_unit()),
                    user_unit_tmpfiles(WRITE_UPDATE_UNIT, &write_update_unit()),
                ]
                .concat(),
            ),
        ]),
        Scenario::Recovery => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
            Credential::new(format!("systemd.extra-unit.{VERSION_UNIT}"), version_unit()),
            Credential::new(
                format!("systemd.extra-unit.{BREAK_SHELL_SERVICE}"),
                break_shell_unit(scenario),
            ),
            Credential::new(
                "tmpfiles.extra",
                session_unit_tmpfiles(DATA_UNIT, &data_unit()),
            ),
        ]),
        Scenario::NoSession => {
            let drop_ins: String = [SHELL_UNIT, RECOVERY_UNIT]
                .map(|unit| {
                    let drop_ins = format!("{RUNTIME_USER_UNITS}/{unit}.d");
                    let drop_in = file(&format!("{drop_ins}/50-vm.conf"), NO_GRAPHICS);
                    [directory(&drop_ins), drop_in].concat()
                })
                .concat();
            let user_units = directory(RUNTIME_USER_UNITS);
            credentials.push(Credential::new(
                "tmpfiles.extra",
                [user_units, drop_ins].concat(),
            ));
        }
        Scenario::Install => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
            Credential::new(
                "tmpfiles.extra",
                [
                    session_unit_tmpfiles(MEDIUM_UNIT, &medium_unit()),
                    session_unit_tmpfiles(INSTALLED_UNIT, &installed_unit()),
                ]
                .concat(),
            ),
        ]),
        Scenario::Wireless => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{ACCESS_POINT_SERVICE}"),
                ACCESS_POINT_SERVICE_UNIT,
            ),
            Credential::new(
                format!("systemd.extra-unit.{ADAPTER_SERVICE}"),
                ADAPTER_SERVICE_UNIT,
            ),
            Credential::new(
                format!("systemd.extra-unit.{NETWORK_RESTART}.path"),
                NETWORK_RESTART_PATH_UNIT,
            ),
            Credential::new(
                format!("systemd.extra-unit.{NETWORK_RESTART}.service"),
                NETWORK_RESTART_SERVICE_UNIT,
            ),
            Credential::new(format!("systemd.extra-unit.{AIR}.path"), AIR_PATH_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{AIR}.service"),
                AIR_SERVICE_UNIT,
            ),
            Credential::new(
                "systemd.unit-dropin.NetworkManager.service",
                LATE_NETWORK_DROPIN,
            ),
            Credential::new(
                "systemd.unit-dropin.systemd-resolved.service",
                LATE_NETWORK_DROPIN,
            ),
            Credential::new(
                "tmpfiles.extra",
                session_unit_tmpfiles(WIRELESS_UNIT, &wireless_unit()),
            ),
        ]),
        Scenario::Controller
        | Scenario::TwoDiscs
        | Scenario::SeveralConsoles
        | Scenario::MachineFit => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
        ]),
        Scenario::HomeService | Scenario::HomeServer => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{HOME_SERVICE}"),
                HOME_SERVICE_UNIT,
            ),
            Credential::new(
                format!("systemd.unit-dropin.{HOME_SERVICE}"),
                format!(
                    "[Unit]\nConditionPathExists=!/etc/initrd-release\n\
                     RequiresMountsFor=/run/payload\n\
                     [Service]\nExecStart=\nExecStart=/run/payload/{HOME_SERVICE_BINARY} serve\n"
                ),
            ),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
        ]),
        Scenario::HomePairing => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{LIBRARY_SERVICE}"),
                library_unit(scenario),
            ),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
        ]),
        Scenario::DevicesApart | Scenario::HomeFirstTurn | Scenario::HomeSecondTurn => credentials
            .extend([
                Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
                Credential::new(
                    format!("systemd.extra-unit.{SAVES_SERVICE}"),
                    SAVES_SERVICE_UNIT,
                ),
                Credential::new(
                    format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                    gamepad_unit(scenario, machine),
                ),
            ]),
        Scenario::Endurance => credentials.extend([
            Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
            Credential::new(
                format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                gamepad_unit(scenario, machine),
            ),
            Credential::new("tmpfiles.extra", home_network_tmpfiles()),
        ]),
        Scenario::Play
        | Scenario::TwoScreens
        | Scenario::RoundTrips
        | Scenario::ShellKilled
        | Scenario::Profiles
        | Scenario::Achievements
        | Scenario::MyDevices
        | Scenario::InputPlumberKilled
        | Scenario::EmptyBattery => {
            credentials.extend([
                Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
                Credential::new(
                    format!("systemd.extra-unit.{LIBRARY_SERVICE}"),
                    library_unit(scenario),
                ),
                Credential::new(
                    format!("systemd.extra-unit.{SAVES_SERVICE}"),
                    SAVES_SERVICE_UNIT,
                ),
                Credential::new(
                    format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                    gamepad_unit(scenario, machine),
                ),
            ]);
            if scenario.has_a_cable() {
                add_tmpfiles(&mut credentials, &home_network_tmpfiles());
            }
            if scenario.empties_battery() {
                credentials.extend([
                    Credential::new(
                        format!("systemd.extra-unit.{BATTERY_SERVICE}"),
                        BATTERY_UNIT,
                    ),
                    Credential::new(
                        format!("systemd.extra-unit.{EMPTY_BATTERY_SERVICE}"),
                        EMPTY_BATTERY_UNIT,
                    ),
                    Credential::new(
                        "systemd.unit-dropin.suspend.target",
                        format!("[Unit]\nWants={EMPTY_BATTERY_SERVICE}\n"),
                    ),
                ]);
            }
        }
        Scenario::Import
        | Scenario::GamesDrive
        | Scenario::WindowsGame
        | Scenario::NativeGame
        | Scenario::TouchApp
        | Scenario::BathynomosApp
        | Scenario::Catalogue
        | Scenario::PlayerEngine => {
            credentials.extend([
                Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
                Credential::new(
                    format!("systemd.extra-unit.{SAVES_SERVICE}"),
                    SAVES_SERVICE_UNIT,
                ),
                Credential::new(
                    format!("systemd.extra-unit.{GAMEPAD_UNIT}"),
                    gamepad_unit(scenario, machine),
                ),
            ]);
            if scenario.has_a_cable() {
                add_tmpfiles(&mut credentials, &home_network_tmpfiles());
            }
            if scenario == Scenario::WindowsGame {
                add_tmpfiles(&mut credentials, &vulkan_manifest_tmpfiles());
                credentials.push(Credential::new(
                    format!("systemd.extra-unit.{VULKAN_SERVICE}"),
                    vulkan_service_unit(),
                ));
            }
            if scenario == Scenario::BathynomosApp {
                add_tmpfiles(&mut credentials, &bathynomos_apps_tmpfiles());
                // The shell finds the list there as it starts.
                credentials.push(Credential::new(
                    "systemd.unit-dropin.bathynomos-session.service",
                    "[Unit]\nRequiresMountsFor=/run/payload\n",
                ));
            }
        }
        Scenario::InitrdFailure | Scenario::SystemFailure => credentials.push(Credential::new(
            format!("systemd.extra-unit.{FAILURE_UNIT}"),
            failure_unit(scenario),
        )),
        Scenario::Crash | Scenario::EarlyCrash | Scenario::Hang => {
            credentials.push(Credential::new(
                "tmpfiles.extra",
                session_unit_tmpfiles(CRASH_SERVICE, &crash_unit(scenario)),
            ));
        }
        Scenario::Games => {
            credentials.extend([
                Credential::new("systemd.extra-unit.run-payload.mount", PAYLOAD_MOUNT_UNIT),
                Credential::new(
                    format!("systemd.extra-unit.{PAYLOAD_SERVICE}"),
                    payload_service_unit(),
                ),
                Credential::new(
                    format!("systemd.extra-unit.{VULKAN_SERVICE}"),
                    vulkan_service_unit(),
                ),
                // The checks drive game units as the shell does, so the shell, which
                // would take over the units they start, is masked.
                Credential::new(
                    "tmpfiles.extra",
                    [
                        session_unit_tmpfiles(GAMES_CHECK_UNIT, &games_check_unit()),
                        format!("L {RUNTIME_USER_UNITS}/{SHELL_UNIT} - - - - /dev/null\n"),
                        vulkan_manifest_tmpfiles(),
                    ]
                    .concat(),
                ),
            ]);
        }
    }
    if machine.emulated {
        credentials.push(Credential::new(
            "systemd.unit-dropin.dev-bathynomos-gpu.device~60-vm-emulated",
            EMULATED_GPU_LIMIT,
        ));
        credentials.push(Credential::new(
            format!("systemd.unit-dropin.{CONFIRM_UNIT}~60-vm-emulated"),
            EMULATED_CONFIRMATION_LIMIT,
        ));
        add_tmpfiles(&mut credentials, &emulated_limits_tmpfiles());
    }
    credentials
}

/// Makes the guest take `server` for the one that has its names.
pub fn trust_server(credentials: &mut Vec<Credential>, server: &Server) {
    credentials.push(Credential::new(
        format!("systemd.extra-unit.{SERVER_SERVICE}"),
        server_unit(server.hosts),
    ));
    add_tmpfiles(credentials, &file(SERVER_CERTIFICATE, &server.certificate));
}

/// Adds tmpfiles.d lines to the one credential that holds them.
fn add_tmpfiles(credentials: &mut Vec<Credential>, lines: &str) {
    match credentials
        .iter_mut()
        .find(|credential| credential.name == "tmpfiles.extra")
    {
        Some(tmpfiles) => tmpfiles.value.push_str(lines),
        None => credentials.push(Credential::new("tmpfiles.extra", lines)),
    }
}

/// Extra kernel command line arguments, handed to systemd-stub. `serial_port` takes the
/// kernel's messages.
pub fn kernel_cmdline(serial_port: &str, scenario: Scenario, machine: Machine<'_>) -> String {
    let mut cmdline = format!(
        "console={serial_port} systemd.wants={RESULTS_SERVICE} systemd.wants={LATE_FRAMES_SERVICE}"
    );
    match scenario {
        // The initrd reads only `rd.` options for its own units.
        Scenario::InitrdFailure => {
            let _ = write!(cmdline, " rd.systemd.wants={FAILURE_UNIT}");
        }
        Scenario::SystemFailure => {
            let _ = write!(cmdline, " systemd.wants={FAILURE_UNIT}");
        }
        Scenario::Update => {
            let _ = write!(
                cmdline,
                " systemd.wants={VERSION_UNIT} systemd.wants={LOSE_UPDATE_SERVICE} \
                 systemd.wants={GAMEPAD_UNIT}"
            );
        }
        Scenario::OnlineUpdate => {
            let _ = write!(
                cmdline,
                " systemd.wants={VERSION_UNIT} systemd.wants={SERVER_SERVICE} \
                 systemd.wants={GAMEPAD_UNIT}"
            );
        }
        Scenario::PowerCuts | Scenario::FactoryReset | Scenario::ResetPowerCut => {
            let _ = write!(
                cmdline,
                " systemd.wants={VERSION_UNIT} systemd.wants={GAMEPAD_UNIT}"
            );
            if scenario == Scenario::PowerCuts {
                let _ = write!(
                    cmdline,
                    " systemd.wants={LIBRARY_SERVICE} systemd.wants={SAVES_SERVICE}"
                );
            }
        }
        Scenario::Rollback | Scenario::Recovery => {
            let _ = write!(
                cmdline,
                " systemd.wants={VERSION_UNIT} systemd.wants={BREAK_SHELL_SERVICE} \
                 systemd.wants={GAMEPAD_UNIT}"
            );
        }
        Scenario::Rescue => cmdline.push_str(" systemd.unit=rescue.target"),
        Scenario::Games => {
            let _ = write!(
                cmdline,
                " systemd.wants={PAYLOAD_SERVICE} systemd.wants={VULKAN_SERVICE}"
            );
        }
        Scenario::Services => {
            let _ = write!(cmdline, " systemd.wants={SOUND_CARD_SERVICE}");
        }
        Scenario::Controller
        | Scenario::Install
        | Scenario::TwoDiscs
        | Scenario::SeveralConsoles
        | Scenario::MachineFit
        | Scenario::Endurance => {
            let _ = write!(cmdline, " systemd.wants={GAMEPAD_UNIT}");
        }
        Scenario::HomeService | Scenario::HomeServer => {
            let _ = write!(
                cmdline,
                " systemd.wants={HOME_SERVICE} systemd.wants={GAMEPAD_UNIT}"
            );
        }
        Scenario::HomePairing => {
            let _ = write!(
                cmdline,
                " systemd.wants={LIBRARY_SERVICE} systemd.wants={GAMEPAD_UNIT}"
            );
        }
        Scenario::DevicesApart | Scenario::HomeFirstTurn | Scenario::HomeSecondTurn => {
            let _ = write!(
                cmdline,
                " systemd.wants={SAVES_SERVICE} systemd.wants={GAMEPAD_UNIT}"
            );
        }
        Scenario::Wireless => {
            let _ = write!(
                cmdline,
                " systemd.wants={ACCESS_POINT_SERVICE} systemd.wants={ADAPTER_SERVICE} \
                 systemd.wants={NETWORK_RESTART}.path systemd.wants={AIR}.path"
            );
        }
        Scenario::Play
        | Scenario::TwoScreens
        | Scenario::RoundTrips
        | Scenario::ShellKilled
        | Scenario::Profiles
        | Scenario::Achievements
        | Scenario::MyDevices
        | Scenario::InputPlumberKilled
        | Scenario::EmptyBattery => {
            let _ = write!(
                cmdline,
                " systemd.wants={LIBRARY_SERVICE} systemd.wants={SAVES_SERVICE} \
                 systemd.wants={GAMEPAD_UNIT}"
            );
            if scenario.empties_battery() {
                let _ = write!(cmdline, " systemd.wants={BATTERY_SERVICE}");
            }
            if scenario == Scenario::Achievements {
                let _ = write!(cmdline, " systemd.wants={SERVER_SERVICE}");
            }
        }
        Scenario::Import
        | Scenario::GamesDrive
        | Scenario::WindowsGame
        | Scenario::NativeGame
        | Scenario::TouchApp
        | Scenario::BathynomosApp
        | Scenario::Catalogue
        | Scenario::PlayerEngine => {
            let _ = write!(
                cmdline,
                " systemd.wants={SAVES_SERVICE} systemd.wants={GAMEPAD_UNIT}"
            );
            if scenario == Scenario::WindowsGame {
                let _ = write!(cmdline, " systemd.wants={VULKAN_SERVICE}");
            }
            if matches!(scenario, Scenario::BathynomosApp | Scenario::Catalogue) {
                let _ = write!(cmdline, " systemd.wants={SERVER_SERVICE}");
            }
        }
        Scenario::Boot
        | Scenario::Crash
        | Scenario::EarlyCrash
        | Scenario::Hang
        | Scenario::DamagedSystem
        | Scenario::AlteredKernel
        | Scenario::NoSession
        | Scenario::SelfTest => {}
    }
    if machine.late_graphics || machine.outputs.iter().any(|output| output.built_in) {
        let _ = write!(cmdline, " systemd.wants={UDEV_CREDENTIALS_SERVICE}");
    }
    for output in machine.outputs {
        if let Some(orientation) = output.panel_orientation {
            let _ = write!(
                cmdline,
                " video={}:panel_orientation={}",
                output.connector,
                orientation.as_str()
            );
        }
    }
    cmdline
}

/// tmpfiles.d lines installing the user unit `name`, which the user session starts.
fn session_unit_tmpfiles(name: &str, content: &str) -> String {
    let wants = format!("{RUNTIME_USER_UNITS}/bathynomos-session.target.wants");
    [
        user_unit_tmpfiles(name, content),
        directory(&wants),
        format!("L {wants}/{name} - - - - {RUNTIME_USER_UNITS}/{name}\n"),
    ]
    .concat()
}

/// tmpfiles.d lines installing the user unit `name`.
fn user_unit_tmpfiles(name: &str, content: &str) -> String {
    [
        directory(RUNTIME_USER_UNITS),
        file(&format!("{RUNTIME_USER_UNITS}/{name}"), content),
    ]
    .concat()
}

fn directory(path: &str) -> String {
    format!("d {path} 0755 root root -\n")
}

fn file(path: &str, content: &str) -> String {
    format!("f~ {path} 0644 root root - {}\n", BASE64.encode(content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::output::parse;

    fn decode(encoded: &str) -> String {
        let bytes = BASE64.decode(encoded).unwrap_or_default();
        String::from_utf8(bytes).unwrap_or_default()
    }

    fn machine(outputs: &[Output], controllers: u32) -> Machine<'_> {
        Machine {
            outputs,
            controllers,
            late_graphics: false,
            emulated: false,
        }
    }

    #[test]
    fn smbios_value_is_base64_encoded() {
        let credential = Credential::new("tmpfiles.extra", "a,b\n");
        assert_eq!(
            credential.smbios_value(),
            "io.systemd.credential.binary:tmpfiles.extra=YSxiCg=="
        );
    }

    #[test]
    fn kernel_cmdline_sets_panel_orientations() {
        let outputs = [
            parse("Virtual-1=800x1280:right_side_up"),
            parse("Virtual-2=1920x1080"),
        ];
        assert_eq!(
            kernel_cmdline("ttyS0", Scenario::Boot, machine(&outputs, 0)),
            "console=ttyS0 systemd.wants=bathynomos-vm-results.service \
             systemd.wants=bathynomos-vm-late-frames.service \
             video=Virtual-1:panel_orientation=right_side_up"
        );
        assert!(
            !kernel_cmdline("ttyS0", Scenario::Boot, machine(&outputs[1..], 0)).contains("video=")
        );
        assert!(
            kernel_cmdline("ttyS0", Scenario::Games, machine(&outputs[1..], 0)).ends_with(
                " systemd.wants=bathynomos-vm-payload.service systemd.wants=bathynomos-vm-vulkan.service"
            )
        );
        assert!(
            kernel_cmdline("ttyS0", Scenario::Services, machine(&outputs[1..], 0))
                .ends_with(" systemd.wants=bathynomos-vm-sound-card.service")
        );
    }

    #[test]
    fn built_in_panels_are_marked_through_udev() {
        let mut outputs = [
            parse("Virtual-1=800x1280:right_side_up"),
            parse("Virtual-2=1920x1080"),
        ];
        assert_eq!(panel_rules(&outputs), None);
        assert!(
            !kernel_cmdline("ttyS0", Scenario::Boot, machine(&outputs, 0))
                .contains(UDEV_CREDENTIALS_SERVICE)
        );
        outputs[0].built_in = true;
        let rules = Credential::new(
            "udev.rules.90-bathynomos-vm-panels",
            "SUBSYSTEM==\"drm\", KERNEL==\"card*-Virtual-1\", ENV{BATHYNOMOS_BUILT_IN}=\"1\"\n",
        );
        assert!(credentials(Scenario::Boot, machine(&outputs, 0), 1024).contains(&rules));
        assert!(
            kernel_cmdline("ttyS0", Scenario::Boot, machine(&outputs, 0))
                .contains(UDEV_CREDENTIALS_SERVICE)
        );
    }

    #[test]
    fn a_slow_graphics_card_is_made_by_udev() {
        let outputs = [parse("Virtual-1=1920x1080")];
        for late_graphics in [false, true] {
            let machine = Machine {
                late_graphics,
                ..machine(&outputs, 0)
            };
            let slow = credentials(Scenario::Boot, machine, 1024)
                .iter()
                .any(|credential| credential.name == "udev.rules.10-bathynomos-vm-slow-graphics");
            assert_eq!(slow, late_graphics);
            assert_eq!(
                kernel_cmdline("ttyS0", Scenario::Boot, machine).contains(UDEV_CREDENTIALS_SERVICE),
                late_graphics
            );
        }
    }

    #[test]
    fn kernel_cmdline_makes_boot_fail_only_in_failure_scenarios() {
        let outputs = [parse("Virtual-1=1920x1080")];
        assert!(
            kernel_cmdline("ttyS0", Scenario::InitrdFailure, machine(&outputs, 0))
                .contains(" rd.systemd.wants=bathynomos-vm-failure.service")
        );
        assert!(
            kernel_cmdline("ttyS0", Scenario::SystemFailure, machine(&outputs, 0))
                .contains(" systemd.wants=bathynomos-vm-failure.service")
        );
        assert!(
            kernel_cmdline("ttyS0", Scenario::Rescue, machine(&outputs, 0))
                .ends_with(" systemd.unit=rescue.target")
        );
        for scenario in [Scenario::Boot, Scenario::Crash, Scenario::Games] {
            let cmdline = kernel_cmdline("ttyS0", scenario, machine(&outputs, 0));
            assert!(
                !cmdline.contains("failure") && !cmdline.contains("systemd.unit="),
                "{cmdline}"
            );
        }
    }

    #[test]
    fn failure_unit_runs_only_in_its_boot_stage() {
        assert!(
            failure_unit(Scenario::InitrdFailure)
                .contains("\nConditionPathExists=/etc/initrd-release\n")
        );
        assert!(
            failure_unit(Scenario::SystemFailure)
                .contains("\nConditionPathExists=!/etc/initrd-release\n")
        );
    }

    #[test]
    fn crash_tmpfiles_install_and_enable_the_crash_unit() {
        let crash_unit = crash_unit(Scenario::Crash);
        let tmpfiles = session_unit_tmpfiles(CRASH_SERVICE, &crash_unit);
        let lines: Vec<&str> = tmpfiles.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "d /run/systemd/user 0755 root root -");
        let unit = lines[1]
            .strip_prefix("f~ /run/systemd/user/bathynomos-vm-crash.service 0644 root root - ")
            .unwrap_or_default();
        assert_eq!(decode(unit), crash_unit);
        assert_eq!(
            lines[2],
            "d /run/systemd/user/bathynomos-session.target.wants 0755 root root -"
        );
        assert_eq!(
            lines[3],
            "L /run/systemd/user/bathynomos-session.target.wants/bathynomos-vm-crash.service \
             - - - - /run/systemd/user/bathynomos-vm-crash.service"
        );
    }

    #[test]
    fn an_emulated_machine_gets_more_time_beside_what_the_scenario_installs() {
        for scenario in [Scenario::Boot, Scenario::Crash] {
            let real = credentials(scenario, machine(&[], 0), 1024);
            let emulated = credentials(
                scenario,
                Machine {
                    emulated: true,
                    ..machine(&[], 0)
                },
                1024,
            );
            let tmpfiles = |credentials: &[Credential]| -> Vec<String> {
                credentials
                    .iter()
                    .filter(|credential| credential.name == "tmpfiles.extra")
                    .map(|credential| credential.value.clone())
                    .collect()
            };
            assert_eq!(
                tmpfiles(&emulated),
                [tmpfiles(&real).concat() + &emulated_limits_tmpfiles()]
            );
        }
        let lines = emulated_limits_tmpfiles();
        let shell =
            "f~ /run/systemd/user/bathynomos-shell.service.d/50-vm-emulated.conf 0644 root root - ";
        let content = lines.lines().find_map(|line| line.strip_prefix(shell));
        assert_eq!(content.map(decode).as_deref(), Some(EMULATED_LIMITS));
        let logind = "f~ /run/systemd/logind.conf.d/60-vm-emulated.conf 0644 root root - ";
        let content = lines.lines().find_map(|line| line.strip_prefix(logind));
        assert_eq!(
            content.map(decode).as_deref(),
            Some(EMULATED_INHIBITOR_LIMIT)
        );
    }

    #[test]
    fn credentials_carry_units_and_crash_tmpfiles() {
        let names = |scenario| -> Vec<String> {
            credentials(scenario, machine(&[], 0), 1024)
                .into_iter()
                .map(|credential| credential.name)
                .collect()
        };
        assert_eq!(
            names(Scenario::Boot),
            [
                "journal.forward_to_socket",
                "systemd.extra-unit.run-bathynomosvm.mount",
                "systemd.extra-unit.bathynomos-vm-results.service",
                "systemd.extra-unit.bathynomos-vm-late-frames.service",
            ]
        );
        assert_eq!(
            names(Scenario::Crash).last().map(String::as_str),
            Some("tmpfiles.extra")
        );
        assert_eq!(
            names(Scenario::Games)[4..],
            [
                "systemd.extra-unit.run-payload.mount",
                "systemd.extra-unit.bathynomos-vm-payload.service",
                "systemd.extra-unit.bathynomos-vm-vulkan.service",
                "tmpfiles.extra",
            ]
        );
        assert!(PAYLOAD_MOUNT_UNIT.contains(&format!("What={PAYLOAD_MOUNT_TAG}\n")));
        assert!(services_unit().contains("\nWants=dev-disk-by\\x2dlabel-BATHYNUSB.device\n"));
        assert!(
            gamepad_unit(Scenario::Controller, machine(&[], 0)).contains(&format!(
                "ExecStart=/run/payload/{GAMEPAD_BINARY} replay /run/payload/{GAMEPAD_RECORDING}\n"
            ))
        );
        assert!(gamepad_unit(Scenario::RoundTrips, machine(&[], 1)).contains(&format!(
            "ExecStart=/run/payload/{GAMEPAD_BINARY} --handheld round-trips /run/payload/{PLAY_RECORDING} \
             --count {ROUND_TRIPS}\n"
        )));
        assert!(
            !names(Scenario::Import)
                .iter()
                .any(|name| name.contains(LIBRARY_SERVICE)),
            "the games come from the USB drive alone"
        );
        for (scenario, game) in [
            (Scenario::Play, TEST_ROM),
            (Scenario::Import, IMPORTED_ROM),
            (Scenario::Import, IMPORTED_COVER),
            (Scenario::Import, IMPORTED_PACKAGE),
            (Scenario::Import, DAMAGED_PACKAGE),
            (Scenario::GamesDrive, TEST_ROM),
            (Scenario::TwoScreens, TWO_SCREEN_TEST_ROM),
            (Scenario::TwoDiscs, FIRST_TEST_DISC),
            (Scenario::TwoDiscs, SECOND_TEST_DISC),
            (Scenario::SeveralConsoles, DREAMCAST_DISC),
            (Scenario::SeveralConsoles, GAME_GEAR_ROM),
            (Scenario::SeveralConsoles, GAMECUBE_DISC),
            (Scenario::SeveralConsoles, MASTER_SYSTEM_ROM),
            (Scenario::SeveralConsoles, WII_DISC),
            (Scenario::MachineFit, HEAVY_GAME),
            (Scenario::MachineFit, REFUSED_GAME),
            (Scenario::MyDevices, TEST_ROM_ON_A_SHELF),
            (Scenario::MyDevices, LAST_GAME_OF_THE_SHELF),
            (Scenario::WindowsGame, WINDOWS_INSTALLER),
            (Scenario::WindowsGame, WINDOWS_PATCH),
            (Scenario::WindowsGame, ASKING_INSTALLER),
            (Scenario::NativeGame, RECIPE),
            (Scenario::NativeGame, RECIPE_DOWNLOAD),
            (Scenario::NativeGame, PLAYERS_FILE),
            (Scenario::TouchApp, APP_RECIPE),
            (Scenario::TouchApp, APP_DOWNLOAD),
            (Scenario::TouchApp, APP_VIDEO),
            (Scenario::Endurance, TEST_ROM),
            (Scenario::Endurance, WII_DISC),
            (Scenario::Endurance, APP_RECIPE),
            (Scenario::PlayerEngine, PLAYER_ENGINE),
            (Scenario::PlayerEngine, GAME_OF_ENGINE),
            (Scenario::PlayerEngine, FILE_OF_ENGINE),
        ] {
            assert!(payload_files(scenario).contains(&game));
            assert!(
                drive_folders(scenario)
                    .iter()
                    .any(|folder| game.starts_with(&format!("{folder}/")))
            );
        }
        assert!(
            [PLAYER_ENGINE, GAME_OF_ENGINE]
                .iter()
                .all(|other| *other < FILE_OF_ENGINE)
        );
        assert!(CATALOGUE_DOWNLOAD.ends_with(&format!("/{CATALOGUE_DOWNLOAD_NAME}")));
        for scenario in [Scenario::Play, Scenario::TwoScreens] {
            assert!(library_unit(scenario).contains(&format!(
                "ExecStart=/run/payload/{LIBRARY_BINARY} /run/payload/{}\n",
                games_folder(scenario)
            )));
        }
        let only_first_boot = format!("\nConditionPathExists=!{FIRST_BOOT_RECORD}\nRequires");
        for scenario in [Scenario::Play, Scenario::PowerCuts] {
            let is_first_only = library_unit(scenario).contains(&only_first_boot);
            assert_eq!(is_first_only, scenario == Scenario::PowerCuts);
        }
        assert!(RESULTS_MOUNT_UNIT.contains(&format!("What={RESULTS_MOUNT_TAG}\n")));
    }

    #[test]
    fn the_games_check_runs_from_where_game_units_can_start_it() {
        assert!(payload_service_unit().contains(&format!(" {GAMES_CHECK_PATH}\n")));
        assert!(games_check_unit().contains(&format!("\nExecStart={GAMES_CHECK_PATH} run ")));
        for replaced in ["/home/", "/tmp/", "/var/", "/run/"] {
            assert!(!GAMES_CHECK_PATH.starts_with(replaced), "{replaced}");
        }
    }

    #[test]
    fn journal_is_forwarded_to_the_host_over_vsock() {
        let credentials = credentials(Scenario::Boot, machine(&[], 0), 1024);
        assert_eq!(
            credentials.first(),
            Some(&Credential::new(
                "journal.forward_to_socket",
                "vsock:2:1024"
            ))
        );
    }
}
