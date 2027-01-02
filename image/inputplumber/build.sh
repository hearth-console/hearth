#!/bin/sh
# Builds InputPlumber (GPL-3.0-or-later) from a pinned upstream commit with
# BathynomOS's patches applied, and installs it into the image. Called by
# third-party.sh.
#
# Patches. 0006, 0008, 0014 and 0022 are BathynomOS's own, and 0009 says when it
# goes; the others are dropped once an upstream release includes them:
# - 0001: a target device stopped over D-Bus stays in its composite device, so
#   the next suspend or GamepadOrder write leaves the device without a virtual
#   gamepad.
# - 0002: a repeated release of a button sets its bit in the unified gamepad
#   report instead of clearing it.
# - 0003: the triggers of controllers that only have them as buttons, such as the
#   Switch Pro Controller, reach the virtual gamepad as its trigger axes.
# - 0004: a button held while a profile is loaded leaves its target reserved, and
#   no other button can press it any more.
# - 0005: X and Y of the Pro Controller, the Joy-Con and the Super Nintendo
#   controller are exchanged.
# - 0006: the default profile, which InputPlumber loads for every controller,
#   sends the quick button to the compositor in every intercept mode, and never
#   to the virtual gamepad, so that it opens quick access during a game too
#   (ADR 0012).
# - 0007: a D-pad reported as a hat axis that goes straight from one direction
#   to the opposite one never releases the first, whose next press is then
#   dropped.
# - 0008: a Guide press in intercept mode 1 switches the device to mode 3, not 2,
#   so that keyboard events stay on the virtual keyboard: a volume key held
#   meanwhile has its press and its release on the same path (ADR 0011).
# - 0009: the `deck` target, a Steam Deck controller over USB, is removed,
#   because the crate it is built on, virtual-usb, has no licence. The Flydigi
#   Vader 4 Pro, the only device that used it, gets `deck-uhid`, the same
#   controller over UHID (unverified on that controller). A controller on a
#   virtual USB host is then never InputPlumber's own, and is taken like any
#   other: the one of the VM scenarios is there. Dropped once virtual-usb has a
#   licence compatible with the GPL-3.0; the scenarios then need another way.
# - 0010: a request for no rumble leaves the motors of a DualSense at 1 of 255,
#   and the strongest one comes out as 0 or 2.
# - 0011: a stick reads as pushed fully left and up in the unified gamepad
#   report until it moves.
# - 0012: a controller whose failed read comes before udev's removal keeps its
#   virtual gamepad once unplugged, and the console never learns that it went.
# - 0013: every controller and virtual device is polled at a fixed rate, which
#   wakes the processor hundreds of times a second for each controller, touched or
#   not. Those that evdev reads and uinput makes now wait for events; the others
#   still are.
# - 0014: the player order set through GamepadOrder is lost when the system
#   sleeps, and the gamepads come back in the order they were connected in; and
#   of several orders set in a row, the last one may not win.
# - 0015: the 89 device configurations are parsed again for each device that udev
#   lists, which is most of the time that InputPlumber takes to start.
# - 0016: a device has all its attributes, and those of its parents, read from
#   sysfs for each configuration that names one, even of another subsystem.
# - 0017: the virtual consoles are read and looked up again, never to be managed.
# - 0018: udev removes and adds every input device each time InputPlumber starts or
#   stops, even when it had hidden none.
# - 0019: the events of a device are sent from a task each, so a release can come
#   before its press on a busy machine. The button then looks held, and its next
#   press is dropped.
# - 0020: the Flydigi Vader 4 Pro has no mouse, which a profile needs to turn a
#   stick into a pointer.
# - 0021: a button of the virtual mouse held while a profile is loaded stays
#   pressed, and its next press is dropped.
# - 0022: the default profile sends the screenshot button, and the second system
#   button of a handheld, to the compositor as 0006 does the quick button, so
#   that they take a picture of a game that does not see them (ADR 0086).
# - 0023: the capture button of the Switch controllers is the quick button, and
#   the share button of the Xbox Series controller over Bluetooth is not
#   reported.
#
# The source comes from GitHub at build time, and so does the git dependency
# its Cargo.lock pins (evdev); both are checked by their commit hashes.
set -eu

source=https://github.com/ShadowBlip/InputPlumber.git
# v0.86.1
commit=0b3e1f263918e69899469c9720dc230dc3d9dca6

patches="$SRCDIR/image/inputplumber/patches"
work="$BUILDDIR/inputplumber"
rm -rf "$work"
git init --quiet "$work"
cd "$work"
git fetch --quiet --depth 1 "$source" "$commit"
git checkout --quiet FETCH_HEAD
test "$(git rev-parse HEAD)" = "$commit"
git apply "$patches"/*.patch

# Built with BathynomOS's pinned toolchain.
RUSTUP_TOOLCHAIN=$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$SRCDIR/rust-toolchain.toml")
export RUSTUP_TOOLCHAIN
cargo build --release --locked --target-dir "$BUILDDIR/inputplumber-target"

usr="$DESTDIR/usr"
install -D --mode=0755 "$BUILDDIR/inputplumber-target/release/inputplumber" "$usr/bin/inputplumber"
install -D --mode=0644 --target-directory="$usr/share/dbus-1/system.d" rootfs/usr/share/dbus-1/system.d/*
install -D --mode=0644 --target-directory="$usr/share/polkit-1/actions" rootfs/usr/share/polkit-1/actions/*
install -D --mode=0644 --target-directory="$usr/share/polkit-1/rules.d" rootfs/usr/share/polkit-1/rules.d/*
install -D --mode=0644 --target-directory="$usr/lib/modules-load.d" rootfs/usr/lib/modules-load.d/*
install -D --mode=0644 --target-directory="$usr/lib/systemd/system" rootfs/usr/lib/systemd/system/*
install -D --mode=0644 --target-directory="$usr/lib/udev/hwdb.d" rootfs/usr/lib/udev/hwdb.d/*
install -D --mode=0644 --target-directory="$usr/lib/udev/rules.d" rootfs/usr/lib/udev/rules.d/*
for data in devices schema capability_maps profiles; do
    install -D --mode=0644 --target-directory="$usr/share/inputplumber/$data" rootfs/usr/share/inputplumber/$data/*
done
install -D --mode=0644 LICENSE "$usr/share/licenses/inputplumber/LICENSE"
"$XTASK" licenses inputplumber --source "$work" --destdir "$DESTDIR"
