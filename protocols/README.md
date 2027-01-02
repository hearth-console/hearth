# Interfaces between components

BathynomOS's processes talk through the interfaces in this directory. Each has
one provider; every change to one is reviewed as an interface change. All
binaries of an image ship together, so there is no version negotiation: a
version number changes only when an interface is replaced, and contract
tests on both sides keep provider and consumers in agreement.

| Interface | Provider | Consumers | Transport | Milestone |
|---|---|---|---|---|
| [`wayland/bathynomos-shell-v1.xml`](wayland/bathynomos-shell-v1.xml) | `bathynomos-compositor` | `bathynomos-shell` | Wayland, clients outside any security context | One game |
| [`wayland/bathynomos-game-v1.xml`](wayland/bathynomos-game-v1.xml) | `bathynomos-compositor` | engines | Wayland, security-context clients only | Breadth and dual screen |
| [`wayland/bathynomos-capture-v1.xml`](wayland/bathynomos-capture-v1.xml) | `bathynomos-compositor` | programs that send or keep the picture of the game, through `bathynomos-capture` | Wayland, a socket of its own | Play on another screen |
| [`dbus/org.bathynomos.Game1.xml`](dbus/org.bathynomos.Game1.xml) | engine (`bathynomos-emu`) | `bathynomos-shell` | peer-to-peer D-Bus on a per-unit socket | One game |
| [`dbus/org.bathynomos.Album1.xml`](dbus/org.bathynomos.Album1.xml) | `bathynomos-album` | `bathynomos-shell` | session bus | Album |
| [`engine-manifest.md`](engine-manifest.md) | image (`/usr/share/bathynomos/engines/`) | `bathynomos-shell` | files, systemd units | One game |
| [`recipe.md`](recipe.md) | authors of recipes | `bathynomos-library` | `.bathynomos-recipe` files | Developer mode and polish |
| [`recipe-index.md`](recipe-index.md) | publishers of recipes | `bathynomos-recipe` | `index.toml` files | Developer mode and polish |
| [`controller-sheet.md`](controller-sheet.md) | image (`/usr/share/bathynomos/controllers/`) | `bathynomos-shell` | files | Library and import |
| [`engine-input.md`](engine-input.md) | InputPlumber, configured by the image; `bathynomos-compositor` for touch | engines | evdev, Wayland (`wl_touch`) | One game |
| [`sync-link.md`](sync-link.md) | `bathynomos-shell` | `bathynomos-sync` | private Unix socket, descriptors | Local sync |

Standard interfaces used instead of private ones:

- `xdg_toplevel` for every window, shell and game; `bathynomos_shell_v1.set_role`
  only labels the shell's toplevels. With Qt Quick, the shell
  (`system/bathynomos-shell/cpp/shell_host.cpp`) sends it for the window's first
  surface right after `QWindow::create()`, since Qt creates that surface in
  the platform window's constructor and emits `wlSurfaceCreated` before any
  handler can be connected, then from a direct-connected handler of
  `QtWaylandClient::QWaylandWindow::wlSurfaceCreated` (Qt private API) for
  every surface Qt creates when a hidden window is shown again. In Qt 6.8.3
  that signal is emitted from `initializeWlSurface()`, before `initWindow()`
  creates the `xdg_toplevel` and commits. Verified with Qt 6.8.3 against a
  stand-in `bathynomos_shell_v1` in Weston (each role arrives before the
  surface's first buffer, including after hide and show); unverified against
  `bathynomos-compositor`.
- `ext-image-copy-capture-v1` for the pictures of the open game;
  `bathynomos_capture_v1` only creates its sources.
- `wp_security_context_v1` to tell game connections from the shell's, and
  those of apps from those of games.
- `idle-inhibit-unstable-v1`, for apps only, and `ext-idle-notify-v1`, for the
  shell only ([ADR 0041](../docs/adr/0041-recipes.md#dimming-and-sleep)).
- `org.freedesktop.systemd1` for game units, freezing and stopping.
- InputPlumber's D-Bus API on the system bus, used by the compositor only
  ([ADR 0011](../docs/adr/0011-input-focus-in-the-compositor.md)).

Compositor obligations that follow from these contracts:

- A client's security context is recorded when it connects; globals check it
  in `can_view`. Clients whose context lacks sandbox engine `org.bathynomos`,
  `org.bathynomos.app` or `org.bathynomos.pointer`, or an instance id get no
  `bathynomos_game_v1`, and their toplevels are not shown.
- A game that is not the foreground receives no frame callbacks and no
  focus, and its toplevels carry the `suspended` state. A frozen game reads
  nothing, so the compositor sends it only what it cannot avoid (configure
  and `wl_output` events). That traffic grows only with foreground changes
  and output hot-plugs, which the kernel socket buffer absorbs, so the
  Wayland server's buffer limit is not raised.
