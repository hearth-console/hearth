# Engines and game units

An engine is a program that runs a game: `bathynomos-emu` for the consoles,
`bathynomos-pc` for Windows games
([ADR 0037](../docs/adr/0037-the-engine-for-windows-games.md)), `bathynomos-native`
for native games and apps ([ADR 0041](../docs/adr/0041-recipes.md)),
`bathynomos-remote` for the games of a paired computer
([ADR 0066](../docs/adr/0066-games-of-a-computer.md)).
Each engine is described by `/usr/share/bathynomos/engines/<id>.toml`, where the
file stem is the engine id. The shell never names an engine in code.

```toml
systems = ["gba"]
exec = [
    "/usr/bin/bathynomos-emu",
    "--core", "/usr/lib/libretro/mgba_libretro.so",
    "--system", "{system}",
    "--save-dir", "{save_dir}",
    "--picture", "{picture}",
    "--surround", "{surround}",
    "--fill-screen", "{fill_screen}",
    "--vibration", "{vibration}",
    "--dpad-stick", "left",
    "--achievements", "{achievements}",
    "{content}",
]
```

This is the manifest of mGBA, `cores/mgba/engine.toml` in the repository
without its `[saves]` and `[buttons]` tables; the manifests of the cores BathynomOS ships are
there, one per core, and the image installs each as
`/usr/share/bathynomos/engines/<core>.toml`
([ADR 0022](../docs/adr/0022-libretro-cores.md)). That of Windows games is
`image/proton/engine.toml`, and that of native programs
`image/native/engine.toml`.

A manifest, whoever wrote it, is at most 64 KiB and has at most two inline
tables in one another; the shell refuses any other.

| Key | Type | Meaning |
|---|---|---|
| `systems` | array of system ids | Systems the engine runs. Two manifests claiming the same system are an error: the shell refuses both. |
| `exec` | array of strings | Command line. An argument that is exactly a placeholder is replaced; any other argument is passed unchanged. |
| `arguments` | table of arrays | Optional. What follows `exec` for the games of one system, by system id; the placeholders are the same. A system the engine does not list is an error. |
| `install` | array of strings | Optional. Command line of the program that runs the installer of a game; see [Installing a game](#installing-a-game). |
| `update` | array of strings | Optional. Command line of the program that runs an installer over a game; see [Updating a game](#updating-a-game). |
| `requires` | table | Optional. What the engine cannot do without; see [Requirements](#requirements). |
| `saves` | table of tables | How each system keeps its saves; see [Saves](#saves). |
| `buttons` | table of tables | Where each system's buttons are; see [Buttons](#buttons). |
| `control` | string | `game1` (default): the engine serves [`org.bathynomos.Game1`](dbus/org.bathynomos.Game1.xml). `none`: it is a program that knows nothing of BathynomOS; see [Programs that know nothing of BathynomOS](#programs-that-know-nothing-of-bathynomos). |

| Placeholder | Value |
|---|---|
| `{content}` | Absolute path of the game file; for a game of several files, of the one to open, in the directory that holds them all. |
| `{content_dir}` | Absolute path of the directory that holds the files of the game, which is all that the game sees of the console's games; `{content}` for a game of one file. |
| `{installed}` | `true` when an installer wrote that directory, `false` when it holds the files the player brought. |
| `{system}` | System id, from the table below. |
| `{save_dir}` | Absolute directory for the playing profile's saves of the game, created by the library; its content belongs to the engine. |
| `{picture}` | The shell's setting "Picture": `sharp`, `soft` or `original`. |
| `{surround}` | The shell's setting "Around the picture": `black` or `blurred`. |
| `{fill_screen}` | The shell's setting "Fill the screen": `true` or `false`. |
| `{vibration}` | The shell's setting "Vibration": `true` or `false`. |
| `{gpu}` | What the GPU and its driver call themselves, as `bathynomos-machine` read it, or `unknown`. |
| `{gpu_power}` | The raw power of the GPU in billions of operations a second, as `bathynomos-machine` read it from the driver, or `unknown`. |
| `{vulkan}` | Whether a driver offers Vulkan 1.1 or later, `true` or `false` as `bathynomos-machine` found, or `unknown`. |
| `{language}` | The language of the shell, as a code such as `fr`, or `zh-CN` and `zh-TW`, for simplified and traditional Chinese. |
| `{interface_size}` | The shell's setting "Interface size": `standard`, `large` or `larger`, which it draws at 1, 1.15 and 1.3 times. |
| `{reduced_motion}` | The shell's setting "Reduced motion": `true` or `false`. |
| `{button_labels}` | The marks of the controller last used: `position` when they are not known, `xbox`, `playstation` or `nintendo`. |
| `{confirm_button}` | The button that confirms on it: `bottom` or `right` ([ADR 0044](../docs/adr/0044-confirm-follows-the-controller.md)). |
| `{player}` | The name of the profile that plays, as the player typed it. |
| `{achievements}` | Absolute path of the [file of the achievements](achievements.md) to watch, or `none`. |
| `{computer}` | Absolute path of the directory of the paired computer that the game is on, which the unit sees read-only; for the games of `remote` alone. It sees no other computer. |

`{picture}`, `{surround}` and `{fill_screen}` are the picture settings
([ADR 0016](../docs/adr/0016-game-host-draws-around-the-picture.md)): their
values at launch, so that the engine's first frame already has them. An
engine that does not take them omits the placeholders. `bathynomos-emu` takes
them as `--picture`, `--surround` and `--fill-screen`, as in
`"--picture", "{picture}", "--surround", "{surround}", "--fill-screen", "{fill_screen}"`.
A change reaches a running engine through the properties of the same names
of [`org.bathynomos.Game1`](dbus/org.bathynomos.Game1.xml).

With `original` the engine draws the screen the game's system was made for
([ADR 0024](../docs/adr/0024-original-screen.md)); `bathynomos-emu` does for the
systems `nes`, `snes`, `md`, `sms`, `ps1` (a television), `gb`, `gbc`, `gba`,
`gg` and `nds` (an LCD), and draws `soft` for the others. It settles that rendering from
the output the compositor says the game is on and from a short measurement of
the GPU, before it reports ready if the launch value is `original`, and at the
first write of `original` otherwise. It settles it again when what it depends on
changes, such as the output the game is on. The levels of the television are in
the log line `original screen settled`.

`{vibration}` is the setting "Vibration" (default on): whether the game may
make controllers vibrate. `bathynomos-emu` takes it as `--vibration`, as in
`"--vibration", "{vibration}"` (default `true`), and the property `Vibration`
changes it in a running engine. The compositor applies the setting to every
engine, whether it takes the placeholder or not
([ADR 0037](../docs/adr/0037-the-engine-for-windows-games.md)).

`{language}` also goes to the consoles that have a language of their own. `bathynomos-emu` takes
it as `--language`, as in `"--language", "{language}"` (default `en`), and tells it to the core
when the core asks (`GET_LANGUAGE`); a language that no console has is English.

A core's own options are fixed by the manifest, never by the player: `exec`
carries `"--option", "<key>=<value>"` for each option of the core whose value
the engine must set (the others keep the core's default), as in
`"--option", "mesen_overscan_up=8px", "--option", "mesen_overscan_down=8px"`.
`bathynomos-emu` takes `--option` any number of times, the last one for a key
winning, and gives the core that value when it asks for the option. A key the
core does not declare, or a value it does not list for the key, is logged as a
warning that names it, and the core's default applies: a core update that
renames an option must not stop games from starting, and the core's level 2
test runs with the manifest's options and fails on that warning. The host
checks the options each time the core declares them (`SET_VARIABLES`) and when
the core asks for an option it has not declared, so a core must declare its
options before its first frame: later declarations are checked, but a core
that asked earlier has already received its default.

The size at which a core draws a 3D game is the exception: the manifest lists the
sizes it can draw, and `bathynomos-emu` picks one for the machine
([ADR 0048](../docs/adr/0048-what-a-machine-can-run.md)):

- `"--level", "<scale>:<key>=<value>"`, once for each size: the option that makes
  the core draw `<scale>` times the console's pixels in both directions. `exec` sets
  no value for that option otherwise. The core must take a lighter one in play, at its
  next picture.
- `"--pixel-power", "<number>"`: the power that a pixel of the game's picture takes, in
  thousands of operations a second. One number per system, measured on a real GPU
  or, until then, estimated.
- `"--gpu-power", "{gpu_power}"`.
- `"--console-size", "<width>x<height>"`: the console's screen in its own pixels.
  That of a console with two is in `--screen`, below.

`bathynomos-emu` reads the size of its windows before it loads the core. A game
starts at the level that its last starts call for, or, when it was never played,
the last games of its system. When nothing was measured, it starts at the
richest level that needs at most a quarter of the GPU's power, or at the
lightest when the power is unknown or no level fits. It never starts at one
richer than the smallest that covers the picture on every screen. The log line
`level chosen` tells which level it is.

As the game is played, `bathynomos-emu` measures how many of its frames were shown
and the time that the GPU took for each, and picks the level of the next start
from them. A game goes down in play when it comes back from a pause, or at once
when it is far behind because of the GPU; the log line is then `level lowered in
play`. `bathynomos-emu` keeps its measurements per game, `BATHYNOMOS_GAME`, in the
directory `levels` of `$CACHE_DIRECTORY`, in a file for each system, GPU,
driver, build of the core and size of the picture.

`bathynomos-pc` picks the size of the display that a Windows game is offered in the
same way: 720, 1080, 1440 or 2160 lines, or the real display. It takes
`"--gpu", "{gpu}"`, under which it keeps its measurements, `--gpu-power`,
`--pixel-power`, and `"--vulkan", "{vulkan}"`: with `false`, Proton draws Direct3D with OpenGL.
The log line is `size of display chosen`.

The place of the game's buttons on the player's controller is fixed too. A core puts
them on libretro's RetroPad, and `bathynomos-emu` presses the RetroPad button of
the same position unless the manifest says otherwise:

- `"--button", "<position>=<RetroPad button>"`, any number of times, the last
  one for a position winning. Positions: `south`, `east`, `west`, `north`,
  `l1`, `r1`, `l2`, `r2`, `l3`, `r3`, `select`, `start`. RetroPad buttons, in
  the same order: `b`, `a`, `y`, `x`, `l`, `r`, `l2`, `r2`, `l3`, `r3`,
  `select`, `start`; or `none`, for a position the console has no button for and
  the core uses for something else. BlastEm's manifest uses it: its A, B, C are the left,
  bottom and right face buttons, and X, Y, Z the left shoulder, the top face
  button and the right shoulder, as
  [Genesis Plus GX](https://docs.libretro.com/library/genesis_plus_gx/) places
  them. A trigger tells how far it is pressed to a core that asks for it,
  whichever RetroPad button it presses; any other button is pressed to its end.
- `"--dpad-stick", "left"` lets the left stick move the D-pad too, in eight
  directions, for the consoles whose controller has no stick; `"right"` lets the
  right one, for those that have a single stick, such as the PSP. A direction
  held on the D-pad wins over the stick. The stick's own position is still
  reported to a core that asks for it.

And so are the controllers of the emulated console:

- `"--controller", "<player>=<device>"`, any number of times, the last one for
  a player winning, connects a controller other than the core's default. The
  first player is 1; `<device>` is the number libretro gives the controller,
  the core's own when it has several (`256 * (n + 1) + <base device>` for its
  variant `n`). `bathynomos-emu` connects them once the game is loaded and before
  its first frame. A controller the core does not declare for the player
  (`SET_CONTROLLER_INFO`) is not connected, and logged as a warning that names
  it, as an option is.
- `"--joining-controller", "<device>"` is for a core that connects no controller
  by itself, and whose games see which ones are there: the first player has the
  controller `<device>` from the start, and each of the next three from the moment
  they bring theirs. It stays connected from there on, as a controller that is
  away comes back to its player.

SwanStation's manifest uses the first for two DualShocks (device 261). A DualShock
starts in digital mode, where it answers as the first PlayStation controller
does, and a game that knows it switches it to analog mode. So a game for the
first controller, which may ignore one in analog mode, works, and so does a
game that switches the mode itself. In digital mode the core lets the left
stick move the D-pad. A game that reads the sticks but expects the player to
press the controller's Analog button is played with the D-pad: BathynomOS has no
such button, and analog mode from the start would leave the older games without
a controller.

`"--system-dir", "<path>"` names the directory of the files a core reads beside
its library, `/usr/share/bathynomos/cores/<core>` for the cores BathynomOS ships (the
`[data]` of `cores/<core>/recipe.toml` in the repository). The core cannot write
there. Without it a core gets an empty directory, in which it can.

For more than two players, `"--multitaps", "<path>"` names the file of the games
made for an adapter that connects more than two controllers,
`/usr/share/bathynomos/multitaps/<core>.toml` for the cores BathynomOS ships
(`cores/<core>/multitaps.toml` in the repository):

```toml
[[multitap]]
devices = [257, 513] # the libretro device of each port, from the first

[multitap.games]     # SHA-1 of the whole game file, and its title
5670308f143087f1ca6e19978e3fe1e776cdf249 = "Bakukyuu Renpatsu!! Super B-Daman (Japan)"
```

`bathynomos-emu` connects these devices when it starts one of the games, in place of
those of `--controller`, and leaves the ports of any other game as they are. The
player is told nothing: each controller is a player, in the order the
controllers were connected. A file that cannot be read is logged, and the game
starts without an adapter.

A core draws the two screens of a console as one picture, one above the other.
The manifest says where each is in it, and `bathynomos-emu` shows each in a
toplevel of its own, which the compositor places
([`bathynomos-game-v1`](wayland/bathynomos-game-v1.xml)):

- `"--screen", "<x>,<y>,<width>x<height>"`, given twice: screen 0, then screen
  1, which is the touch screen. The unit is the console's own pixel, so the
  picture must be as large as the rectangle that the two screens span, or a
  whole number of times larger. An engine whose core declares another size ends
  at launch with status 1; a later frame of another size is logged and not
  shown. Without `--screen` the whole picture is one screen.
  The Nintendo DS's are
  `"--screen", "0,0,256x192", "--screen", "0,192,256x192"`; those of the
  Nintendo 3DS, whose lower screen is narrower and centred, are
  `"--screen", "0,0,400x240", "--screen", "40,240,320x240"`.
- `"--stylus", "<position>"`, a position as for `--button`, lets any
  controller use the touch screen without touching: the right stick moves a
  stylus that `bathynomos-emu` draws, and the button at that position touches
  with it. The button presses nothing else, and the game sees the right stick centred.
- `"--stylus-shares-stick", "true"` (default `false`) is for a console with a
  stick of its own at the right, such as the C-stick of a New Nintendo 3DS. The
  game has the stick until the button of `--stylus` or a click of the stick
  takes the stylus out, and has it again once the stylus is away, which another
  click does at once. The click presses nothing else. That console also has the
  triggers, so its button is the left stick's:
  `"--stylus", "l3", "--stylus-shares-stick", "true"`.

[Engine input](engine-input.md#touch) says how touch behaves. The core's own
cursor, layouts and touch shortcuts must be off, with `--option` and
`--button <position>=none`.

Unknown keys and placeholders are errors: the shell refuses the manifest and
logs why. Every engine BathynomOS ships implements [`org.bathynomos.Game1`](dbus/org.bathynomos.Game1.xml)
and reads controllers as described in [engine input](engine-input.md).

## Player engines

In developer mode the player adds engines of their own
([ADR 0020](../docs/adr/0020-offline-first-and-player-engines.md#player-engines),
[ADR 0073](../docs/adr/0073-what-a-player-engine-may-declare.md)). Each has its
files and its manifest, `engine.toml`, in `/var/lib/bathynomos/engines/<id>/`. They
come from a USB drive, all in one `.bathynomos-engine` archive, or from a drive or a
[catalogue](recipe-index.md), put together from a [recipe](recipe.md#engines) and its
downloads, by the same manifest:

```toml
format = 1
id = "example-runner"
name = "Example Runner"
control = "none"
import_dir = "user"
systems = ["x-example"]
exec = ["{engine_dir}/bin/runner", "--data={engine_data}", "--saves", "{save_dir}", "--language={language}", "{content}"]

[system.x-example]
name = "Example System"
extensions = ["exa"]

[settings.language]
other = "english"
fr = "french"
```

It takes the keys above but `arguments`, `install`, `prepare` and the `shared` of `saves`, and these, which a
manifest of BathynomOS cannot have:

| Key | Type | Meaning |
|---|---|---|
| `format` | integer | `1`. A larger value needs a newer BathynomOS. |
| `id` | string | The engine id, 1 to 32 lowercase letters, digits and `-`. It is the name of the engine's directory, and not the id of an engine of BathynomOS. |
| `name` | string | The name shown in developer settings, at most 60 characters. |
| `network` | boolean | `false` by default. With `true`, the games of the engine reach the internet and the home network; see [Engines with a network](#engines-with-a-network). |
| `import_dir` | string | Optional. Where the files that the player imports for the engine go, a plain relative path under `{engine_data}`. |
| `system` | table of tables | The systems that BathynomOS does not know, one table for each `x-` system of `systems`. |
| `settings` | table of tables | Optional. `[settings.language]`, and no other: the engine's word for each language, and `other` for any language not listed, which it must have. |

A declared system has an id of at most 32 characters that starts with `x-`, a
`name` of at most 60, and `extensions`: those of its games, 1 to 16 lowercase
letters and digits each, none of which BathynomOS uses. `systems` may also list
systems that BathynomOS knows, except `native`.

`exec` takes the placeholders above and two more. They can be a part of an
argument. One that has `{player}` starts with neither it nor `{language}`, since
the player may have typed an option. With `[settings.language]`, `{language}` is
the engine's word for the language of the console, as in [a recipe](recipe.md#placeholders):

| Placeholder | Value |
|---|---|
| `{engine_dir}` | Absolute path of the engine's own files, read-only. The program, first in `exec`, is one of them. |
| `{engine_data}` | Absolute directory for what the engine keeps whatever the game, `/var/lib/bathynomos/engine-data/<id>/`. BathynomOS never reads it. |

Two player engines that declare one system or one extension are both refused.
A system that BathynomOS knows is run by BathynomOS's engine unless the player chooses
another.

What an engine keeps goes with it: removing it deletes `{engine_dir}`,
`{engine_data}` and its cache, and never the saves of its games. Replacing it
keeps `{engine_data}` and the saves.

An engine brings the libraries it needs: those of the image can change with any
update, but for [those that recipes count on](recipe-offers.txt). It starts the
game it is given without a menu of its own, and reads controllers as described
in [engine input](engine-input.md): one that needs a keyboard or a mouse cannot
be used on BathynomOS.

## System ids

| Id | System | Screens | Milestone |
|---|---|---|---|
| `gba` | Game Boy Advance | 1 | One game |
| `gb` | Game Boy | 1 | Breadth and dual screen |
| `gbc` | Game Boy Color | 1 | Breadth and dual screen |
| `nes` | NES | 1 | Library and import |
| `snes` | Super NES | 1 | Library and import |
| `md` | Mega Drive / Genesis | 1 | Library and import |
| `sms` | Master System | 1 | More consoles |
| `gg` | Game Gear | 1 | More consoles |
| `ps1` | PlayStation | 1 | Breadth and dual screen |
| `nds` | Nintendo DS | 2 | Breadth and dual screen |
| `3ds` | Nintendo 3DS | 2 | Breadth and dual screen |
| `psp` | PlayStation Portable | 1 | Breadth and dual screen |
| `gc` | GameCube | 1 | More consoles |
| `wii` | Wii | 1 | More consoles |
| `dc` | Dreamcast | 1 | More consoles |
| `pc` | PC (Windows) | 1 | PC games, offline |
| `native` | Native games and apps, from [recipes](recipe.md) | 1 | Developer mode and polish |
| `remote` | [Games of a computer](#games-of-a-computer) | 1 | Games of a computer |

## Buttons

Where the buttons of each system's own controller are on the player's, for the
shell: what the setting "Buttons in games" moves
([ADR 0034](../docs/adr/0034-button-layouts-of-games.md)). The engine always
reads the original layout, and never learns of another: the compositor has
InputPlumber present the buttons moved. A table per system id the engine runs;
the games of a system without one keep their buttons where they are. A table
for a system the engine does not list is an error.

```toml
[buttons.md.original]
a = "west"
b = "south"
c = "east"
x = "l1"
y = "north"
z = "r1"
mode = "select"
start = "start"

[buttons.md.matching]
c = "r1"
z = "l1"
```

| Key | Meaning |
|---|---|
| `original` | The position at which the engine reads each button, as `exec` places it. |
| `matching` | Optional. Where the matching layout has the buttons whose mark no controller has, when it is not their original position. Those that controllers mark go to the button with the same mark and are not listed. |

Buttons: `1`, `2`, `a`, `b`, `c`, `x`, `y`, `z`, `l`, `r`, `mode`, `pause`,
`cross`, `circle`, `square`, `triangle`, `l1`, `r1`, `l2`, `r2`, `l3`, `r3`,
`select`, `start`, `plus`, `minus`, and the movements that a button stands for:
`shake` and `shake-nunchuk`, of the Wii Remote and of its Nunchuk.
Positions are those of `--button`. Two buttons at one position, in the original
layout or in the matching one of a family of controllers, are an error. The
D-pad and the sticks are not listed: they never move. `cargo xtask cores check`
asks for the table of every system of the cores BathynomOS ships, and the cores'
controls test compares it with what a game reads.

## Requirements

```toml
[requires]
opengl-es = "3.2"
processor.x86_64 = ["sse4_1", "sse4_2"]
```

| Key | Meaning |
|---|---|
| `opengl-es` | The oldest version of OpenGL ES with which the engine draws. |
| `processor` | By architecture, as Rust names it: the extensions of the processor that the engine is compiled for, as `/proc/cpuinfo` names them. |

`bathynomos-machine` asks the driver and the kernel what the console has
([ADR 0048](../docs/adr/0048-what-a-machine-can-run.md)). When something is
missing, the shell says that the console cannot run the games of these systems
and starts none. What could not be read refuses nothing. An engine lists only
what it fails without on every game.

## Saves

How each system keeps its saves, for the shell: what a crash notice can
promise, and, later, whether a game can be resumed where it was left. A
table per system id the engine runs; a system without one has no promise
made about its saves. A table for a system the engine does not list is an
error, as is an empty `media`.

```toml
[saves.gba]
media = ["battery-ram", "command-chip"]
resume_points = false
```

| Key | Values | Meaning |
|---|---|---|
| `media` | array of `battery-ram`, `command-chip`, `memory-card`, `system-storage` | The save media the system's games use; each game uses one or more of them. Battery RAM is written byte by byte (NES, SNES, Mega Drive, Master System, Game Gear, Game Boy, GBA SRAM games); a chip is written by commands (GBA flash and EEPROM games, a few NES, Game Gear and Game Boy Color games, N64, DS); a memory card (PlayStation, GameCube, Dreamcast); the console's own storage (Nintendo 3DS, PSP, Wii). |
| `resume_points` | boolean | Whether the engine can save a resume point for the system. `false` for every system in v1. |
| `shared` | boolean | Optional, `false` by default. Whether a game sees what the player saved in the others of the system, as on a console that keeps the saves of all its games together. |

With `shared`, `CONSOLE_SAVES` is the path of a directory that holds, read-only and each under a
number, the save directories of the other games of the system that the profile played with an engine
of BathynomOS. The engine shows its game the saves in them beside the game's own, which win over one of the
same name, then the one written last, and never offers to change them
([ADR 0115](../docs/adr/0115-games-that-read-the-saves-of-others.md)).

Each profile has its own save directory for a game,
`/var/lib/bathynomos/saves/<profile id>/<game id>/`
([ADR 0029](../docs/adr/0029-player-profiles.md)); an engine needs to know
nothing of profiles, and keeps there everything a game keeps for a player. A
player engine has its own beside it, `<game id>.<engine id>/`
([ADR 0073](../docs/adr/0073-what-a-player-engine-may-declare.md)): it never sees
the saves of another engine.
The directory's content belongs to the engine; the library creates the
directory and reads the sizes and dates of the files in it, never their
contents, unless it copies or compares whole saves. Names that begin with a point,
at the top of it, are reserved for the library
([ADR 0046](../docs/adr/0046-saves-and-profiles-across-consoles.md)): an engine
neither writes nor removes them. What an engine calls `<name>.work` there is worth
nothing once it has exited, and is left out of a copy. `bathynomos-emu` keeps there one container
per game and a `core/` directory for files a core writes itself
([ADR 0013](../docs/adr/0013-game-saves.md)). A save the core exposes as
memory is durable within 5 seconds of the game writing it; a file the core
writes is durable once the core closes it. Both are durable before
`Pause()` returns.

`pc` has no table: a Windows game writes files of its own, whenever it wants.
`bathynomos-pc` keeps in the save directory what the game changed in its own
directory and in its Windows environment. What the game has written is durable
within 5 seconds, and before `Pause()` returns, but nothing tells whether the
game had finished writing it. The same goes for `native`: `bathynomos-native` keeps
there what the program changed in its home and in its own directory.

## Native programs

The `{content}` of a game of `native` is its `recipe.toml`, and `{content_dir}`
the directory of what was installed, which `bathynomos-native` stacks as
[ADR 0041](../docs/adr/0041-recipes.md#the-engine-bathynomos-native) says:

| Path | Holds |
|---|---|
| `recipe.toml` | the recipe |
| `content/home/`, `content/program/` | what the recipe and its downloads bring; both are always there |
| `files/home/`, `files/program/` | the player's files that have a `place` |
| `files/given/` | the player's other files, each named by its id and its extension |
| `setup/home/`, `setup/program/` | what the preparation wrote |

The program sees none of these directories, nor `{save_dir}`, the engine's
cache or the unit's runtime directory: `bathynomos-native` covers them in the
program's view with empty ones. So it cannot take the place of the control
socket.

## Games of a computer

The `{content}` of a game of `remote` names it on a paired computer
([ADR 0066](../docs/adr/0066-games-of-a-computer.md)):

```toml
computer = "0f3a1c5e7b9d2f4a6c8e0b1d3f5a7c9e"
number = 881448767
title = "Rocket League"
```

| Key | Type | Meaning |
|---|---|---|
| `computer` | string | The id of the computer, which is the name of its directory. |
| `number` | integer | The number that the computer gives the game. It changes with the title or the cover. |
| `title` | string | The title there, by which the engine finds the game again when no game has this number, and one alone has the title. |

`{computer}` is `/var/lib/bathynomos/computers/<id>/`, which `bathynomos-computer pair`
wrote. The unit has a [network](#sandbox), which the engine asks for before it
opens the game. It reports ready with the first picture of the game.

## Game ids

A game id is the SHA-256 of the content file, in lowercase hexadecimal, or, for
a game of several files, a digest over its data files
([ADR 0031](../docs/adr/0031-games-of-several-files.md)). The library keys games
by it.

## Profile ids

A profile id is a random UUID (version 4) in 32 lowercase hexadecimal digits.
The library gives one to each profile and never reuses it. A game belongs to
the profile that started it until its unit ends.

## Installing a game

An engine whose manifest has `install` runs the installers of the games of its
systems ([ADR 0054](../docs/adr/0054-installers-of-windows-games.md)):

```toml
install = [
    "/usr/bin/bathynomos-pc", "install",
    "--proton", "/usr/lib/bathynomos/proton",
    "--kind", "{installer_kind}",
    "--staging-dir", "{staging_dir}",
    "{installer}",
]
```

| Placeholder | Value |
|---|---|
| `{installer}` | Absolute path of the installer, in a directory that holds the files it needs and nothing else. |
| `{installer_kind}` | The tool that made it: `nsis`, `inno` or `msi`. |
| `{staging_dir}` | Absolute path of a directory in which the program creates `setup/`, with everything the installer writes, and `programs.toml`. |

It runs in a unit of its own, `bathynomos-install-<uuid>.service`, of
`Type=exec`, with the [sandbox](#sandbox) of a game but for the display, the
sound, the controllers and the GPU, none of which it reaches. It then runs the
installer unattended. With `WAYLAND_DISPLAY`, it shows it to the player instead,
who answers it ([ADR 0056](../docs/adr/0056-a-pointer-moved-by-the-controller.md)):
the unit has the socket of a [security context](#starting-a-game) of sandbox
engine `org.bathynomos.pointer`, is frozen when the player goes home, and says
nothing of how far it is. The files of the installer are the only ones of their
directory that it sees, read-only, in `/run/bathynomos-installer`; the staging
directory is read-write.

- It says how far it is with `STATUS=<thousandths>`, through `NOTIFY_SOCKET`.
- It exits with status 0 once the game is installed and what it wrote is
  durable, 2 if the installer cannot be read, 3 if the installer failed, 5 if
  it waits for an answer that nobody can give. Any other status, or a signal,
  is a crash. Unless the status is 0, the staging directory is deleted.
- It is ended with SIGKILL, when the player stops or closes it or the drive
  goes, and by a shell that starts, for the installations of the one before.
- A game that runs meanwhile comes first: the unit is in the games' slice with
  `CPUWeight=idle`, in the idle I/O class, and the first the kernel ends when
  the memory is full.

The library then keeps `setup/` in the directory of the game, whose
`{content_dir}` it is.

`programs.toml` says which programs installers registered for Windows' list of
programs. `folder` is below `setup/`, or below the environment when no
installer of the game wrote there; `version` and `folder` are missing when they
are not known.

```toml
[[programs]]
name = "Quest"
version = "1.2"
folder = "drive_c/Program Files (x86)/Quest"
```

### Updating a game

An engine whose manifest has `update` runs the installers that change a game
which others installed
([ADR 0055](../docs/adr/0055-updates-and-add-ons-of-imported-games.md)):

```toml
update = [
    "/usr/bin/bathynomos-pc", "install",
    "--proton", "/usr/lib/bathynomos/proton",
    "--kind", "{installer_kind}",
    "--staging-dir", "{staging_dir}",
    "--content-dir", "{content_dir}",
    "{installer}",
]
```

It has the placeholders of `install`, and `{content_dir}`, the `setup/` of the
game. All the rest is as for `install`, but for what the unit sees and what it
leaves:

- The unit sees `{content_dir}`, read-only, and the installer finds the game
  where the game runs.
- `setup/` in the staging directory is a layer of overlayfs over
  `{content_dir}`, with the marks of its `userxattr` option: what the installer
  wrote, and what hides the files that it deleted. The library puts the two
  together.
- It holds `registry.toml`, the changes that every installer of the game made
  to the registry. The engine reads it when the game starts, and brings the
  registry of a player who has one already to that of the game. In
  `{save_dir}`, it keeps a `registry.toml` of its own, the list that the
  player's registry was last settled with.

What a recipe downloads is unpacked in such a unit too, without an engine: it
sees the archive and an empty directory, and may create no socket but
`AF_UNIX` ones. `bsdtar` or `unsquashfs` reads the archive.

`curl` downloads each file in such a unit, without an engine either. It is the
one unit with the network of the console: it may create `AF_INET`, `AF_INET6`
and `AF_NETLINK` sockets, and sees the resolver file of the network service. Of
the player's files, it sees the directory it writes in, and nothing else.
`LimitFSIZE` stops it at the most bytes that the file may have. What came of the
file stays when the download fails or is stopped, and the next one goes on with
it, unless the server does not give the rest alone: the file is then asked for
anew.

An engine whose manifest has `prepare` has the programs of its systems prepare
the player's files, when a recipe says so:

```toml
prepare = [
    "/usr/bin/bathynomos-native", "prepare",
    "--content-dir", "{content_dir}",
    "{content}",
]
```

Both placeholders are those of `exec`, for what is about to be installed. It
runs in such a unit too, without the engine's cache. It sees `{content_dir}`
read-only but for `setup/`, empty at first, and says how far it is as an
installer does. It exits with status 0 once the files are prepared, 2 if the
recipe or what it installs cannot be used, and 3 if the program refused the
files: `setup/output` then has the end of what it said.

## Exit statuses

| Status | Meaning |
|---|---|
| 0 | Normal exit, save written: SIGTERM, or the game turned its console off. |
| 2 | Content unreadable or not recognized. |
| 4 | GPU or EGL failed. |
| 6 | Wayland connection lost; save written. |
| 7 | The game ended and its save could not be written, or it did not start because the storage is full. |
| 8 | The game did not start because its save could not be read or kept safe. |

The engine of the [games of a computer](#games-of-a-computer) has more:

| Status | Meaning |
|---|---|
| 0 | The game ended by itself, or was closed on the computer, too. |
| 9 | The computer does not answer. |
| 10 | The computer no longer knows the console, which has to be paired again. |
| 11 | The computer cannot show the game, or could not start it. |
| 12 | The connection was lost for more than 10 s. The game is still open on the computer. |
| 13 | On the return from home, the game was no longer open on the computer. |
| 14 | Another game is open on the computer. |

Any other status, or a signal, is a crash.

## Starting a game

The shell drives game units through the `bathynomos-games` library.

1. The shell creates a Wayland security context (`wp_security_context_v1`)
   with sandbox engine `org.bathynomos`, `org.bathynomos.app` for an app
   ([recipe](recipe.md)) or `org.bathynomos.pointer` for a program with a pointer
   ([ADR 0056](../docs/adr/0056-a-pointer-moved-by-the-controller.md)), app id
   the engine id, and instance id the unit name, listening on
   `$XDG_RUNTIME_DIR/bathynomos-games/<unit name>.wayland`.
   It keeps the context's `close_fd` open until the unit has ended, or until
   it stops tracking the game, then deletes the socket. When there are
   achievements to watch and the manifest has `{achievements}`, their file is
   beside the socket for as long, `<unit name>.achievements`, readable by the
   user alone. One that cannot be written keeps no game from starting.
2. It calls `Manager.Subscribe`, then starts a transient user unit with
   `org.freedesktop.systemd1.Manager.StartTransientUnit`, named
   `bathynomos-game-<uuid>.service`, mode `fail`, and waits for `JobRemoved` of
   the returned job. Unit properties:
   - `ExecStartEx`: the manifest command, placeholders replaced, with the
     `no-env-expand` flag, so a `$` in a content path reaches the engine
     unchanged;
   - `Type=notify`, `NotifyAccess=main`, `KillMode=mixed`,
     `TimeoutStartSec=60`, `TimeoutStopSec=5`, `Slice=bathynomos-games.slice`;
   - `WatchdogSignal=SIGKILL`, for an engine that asks to be watched, below;
   - `After=bathynomos-compositor.service`: when the session ends, the game stops
     first and writes its save with its display still there;
   - `AddRef=yes`: the unit stays loaded, with its exit status, until the
     shell has read it and calls `Unref` (and `ResetFailedUnit` if it failed),
     or until the shell leaves the bus;
   - `RuntimeDirectory=<unit name>` for the control socket and the empty
     `system` directory given to a core whose manifest has no `--system-dir`;
   - `CacheDirectory=bathynomos/engines/<engine id>`, which systemd creates under
     the user manager's cache root and names in `$CACHE_DIRECTORY`;
   - `Environment`: `WAYLAND_DISPLAY=<absolute path of the security context
     socket>`, `BATHYNOMOS_GAME=<game id>`, `BATHYNOMOS_PROFILE=<profile id>`,
     `BATHYNOMOS_ENGINE=<engine id>`, and `BATHYNOMOS_ACHIEVEMENTS`, for an engine
     that watches some, which says [whose they are](achievements.md), and
     `BATHYNOMOS_HISTORY=off`, for an app of a player who keeps no history;
   - `LogExtraFields=BATHYNOMOS_ENGINE=<engine id>`, for its journal entries;
   - the sandbox below.
3. The engine listens on `$RUNTIME_DIRECTORY/game.sock`, then sends `READY=1`
   through `NOTIFY_SOCKET`. The start job therefore completes once the control
   socket accepts connections, and the shell connects to it within 2 s. A
   start that fails, or that the shell abandons, stops the unit.

The engine is PID 1 of its own PID namespace: it installs a SIGTERM handler,
since the default action does not apply to PID 1, and reaps any process it
starts. On SIGTERM it ends the game, sends `STOPPING=1`, then
`EXTEND_TIMEOUT_USEC=` with one minute, writes its save and exits with status 0.
The time is for the storage, which may first have to take everything else that
is pending on it, such as a game being imported; without it, systemd kills the
unit 5 s after the stop. An engine gets no more than that minute: however often
it asks again, a unit still there 65 s after it was told to stop, or after it
said by itself that it is stopping, is killed. The engine does the same by
itself when the game turns its console off, as a Nintendo DS game can, or goes
back to the console's menu, as a Nintendo 3DS game can (`RETRO_ENVIRONMENT_SHUTDOWN`): the player is back where closing the
game leads. A core that fails must crash instead, so that the player is told. It
sends both before every exit that writes a save.

An engine that can tell that it still runs asks systemd to watch it: with
`READY=1` it sends `WATCHDOG_USEC=<microseconds>`, then `WATCHDOG=1` from its
main loop at least twice in that time. When the signs of life stop, systemd
kills the unit, which is a crash. It does not count the time the unit is
frozen (systemd 258 or later, by its source; the image has 262), and starts
again from zero when the unit is thawed. An engine that asks for nothing is
never ended this way. `bathynomos-emu` asks for 10 s, since a crashed game can keep
its core in a frame for ever, and gives a sign of life every second. The
compositor's own watchdog is 5 s, so a compositor that hangs is ended before the
game that waits for it.

The engine opens exactly one Wayland connection and never reconnects. On
disconnect (for example when the compositor restarts), it writes its save and
exits with status 6. `bathynomos-pc` and `bathynomos-native` do the same with a
connection of their own; each process of the game opens one besides, so the end
of one says nothing of the game, which is gone when its unit has ended.

### Programs that know nothing of BathynomOS

The unit of an engine whose manifest has `control = "none"` differs in this:

- It runs `/usr/bin/catatonit -- <exec>`. `catatonit` is PID 1 in place of the
  program: it passes SIGTERM on and reaps the processes that end.
- It is of `Type=exec`: there is no control socket, no `NOTIFY_SOCKET` and no
  sign that the game is ready, but its first window.
- `BATHYNOMOS_CONTROL=none` is in its environment, so that a shell that starts
  again knows how to treat it without the manifest.
- A pause is the freeze alone, and nothing is known of the save. A change of
  settings waits for the next start.
- An end that the shell asked for is a normal one, whatever the status, and
  so is one by SIGTERM. Any other is a crash unless the status is 0: the [exit statuses](#exit-statuses)
  mean nothing.

### Engines with a network

A player engine with `network = true` is started by `/usr/bin/bathynomos-engine-init -- <exec>`,
with `control = "none"` in place of `catatonit`, and with `control = "game1"`
too ([ADR 0083](../docs/adr/0083-the-network-of-a-program.md#engines-of-the-player)).
It is PID 1 of the unit, and:

- it has the network of the unit joined to the console's, for 5 s at most, then
  starts the engine, without a network if that failed;
- it covers the socket through which it asked;
- it passes SIGTERM on, and ends when the engine does, with its status, or 128
  and the number of the signal that ended it.

What the engine writes on its output bears the name `bathynomos-engine-init` in the
journal, where it would bear that of `catatonit`, or of the engine. The
unit of one with `control = "game1"` has `NotifyAccess=all`, since the engine is
not its main process.

The engine finds the network as any program does: its interface, its routes and
its resolver are there when it starts. It may start on a console that has no
network yet, or never has one.

## Sandbox

A game unit reaches only what it needs: it cannot open the compositor's main
socket, the session or system bus, the network, another process's files
through `/proc`, or any user file but its content, its saves and, for a player engine,
the engine's own files and data, and it cannot
write to any cgroup file but its own `memory.pressure`. The
`bathynomos-games` systemd checks verify this in CI, against a stock systemd user
manager and, in the VM `games` scenario, on BathynomOS's image against its
compositor. A missing GPU, input directory or sound server
does not stop the unit from starting: the engine reports it through its exit
status. Paths are absolute: systemd does not expand specifiers such as `%t` in
properties passed to `StartTransientUnit`, so the shell substitutes
`$XDG_RUNTIME_DIR` itself. Content and save paths must be UTF-8.

| Resource | Access |
|---|---|
| User namespace | `PrivateUsers=yes`, which user units need for the options below; the image must not restrict unprivileged user namespaces |
| Processes | its own only (`PrivatePIDs=yes`, systemd 257 or later): `/proc` shows no other process, so no other mount namespace is reachable through `/proc/<pid>/root` |
| `/usr` | read-only (`ProtectSystem=strict`) |
| `/tmp`, `/var/tmp` | private (`PrivateTmp=yes`) |
| System V IPC, POSIX message queues | private (`PrivateIPC=yes`) |
| `/run` | empty (`TemporaryFileSystem=`), which hides the session and system buses and every system socket; only the entries listed under `$XDG_RUNTIME_DIR` and, if present, `/run/systemd/journal/socket` are bound back in. Through the journal socket the engine logs structured entries. A game can write entries there with any field, but journald itself sets the fields that start with `_`, so `_SYSTEMD_USER_UNIT` still tells which unit wrote an entry |
| `/sys/fs/cgroup` | read-only (`ProtectControlGroups=yes`): a game cannot freeze, kill or thaw a unit, nor leave its own cgroup. systemd leaves one file writable, the unit's own `memory.pressure` (`MemoryPressureWatch=`), through which a process only asks to be told of memory pressure |
| New namespaces | all but the cgroup namespace (`RestrictNamespaces=~cgroup`), in which a game could mount its cgroup again, writable. The others are allowed for the container tools of player engines, such as Proton's |
| `/var` | empty (`TemporaryFileSystem=`) but for a private `/var/tmp` and the entries of this table that lie in it: the journal and the core dumps, which the player's user can read, are hidden |
| `/media` | empty (`TemporaryFileSystem=`): the drives for games are mounted there, with the files of other games ([ADR 0057](../docs/adr/0057-games-on-a-second-drive.md)) |
| Content file | read-only (`BindReadOnlyPaths=`) |
| `{achievements}` | read-only, `/run/bathynomos-achievements.toml` (`BindReadOnlyPaths=`) |
| `{save_dir}` | read-write (`BindPaths=`) |
| `{engine_dir}`, `{engine_data}` | of its own engine only, for a game of a player engine: read-only (`BindReadOnlyPaths=`) and read-write (`BindPaths=`) |
| `/run/media`, the mounted USB drives | none, but for an app whose recipe has `drives`: read-only, in `/run/bathynomos/drives` (`BindReadOnlyPaths=`). A drive plugged in later comes there too, with the options of its mount, which are read-only |
| `$CACHE_DIRECTORY` | a cache the engine may lose at any time; shared by every game of that engine, never with another engine. What an engine keeps there for one game and one player alone goes in `programs/$BATHYNOMOS_GAME/$BATHYNOMOS_PROFILE`, which BathynomOS deletes once the game or the player is gone. It is read-write (`CacheDirectory=` and `BindPaths=`), and the directory of every engine's cache is empty (`TemporaryFileSystem=`) but for this one, wherever the user manager's cache root (`$XDG_CACHE_HOME`, else `$HOME/.cache`) lies |
| `$XDG_RUNTIME_DIR` | empty, with these entries bound in, and one more for a program with a network (see Network): the security context socket, the service manager's notification socket `systemd/notify` (not with `control = "none"`), the unit's runtime directory and, if present, `pipewire-0`, which is the socket that the image keeps for games. A client of that socket plays on the outputs, which it sees; it can neither record from a microphone, nor see another client, nor change the volume of an output. Its nodes are streams that play: WirePlumber removes one that records, even what an output plays, that is an output, a microphone or a filter for the console, or that asks for an output for itself alone. A bound socket is bound by inode: a game started before a PipeWire restart keeps the old socket and loses sound until it restarts. |
| `/dev` | pseudo-devices (`PrivateDevices=yes`) with an empty `/dev/shm` (`TemporaryFileSystem=`), plus, if present, `/dev/input` and the GPUs' render nodes, `/dev/dri/renderD*`, as they are at launch (`BindPaths=` and `DeviceAllow=`; GPU and controller access from the sandbox unverified until level 3). The primary nodes, `/dev/dri/card*`, are left out: a game that opened one while the compositor is away would take the screen. Mesa's Wayland EGL needs only the render node, which the compositor names as the main device of its dmabuf feedback. On a GPU without a render node, games are drawn in software |
| Network | none (`PrivateNetwork=yes`, `RestrictAddressFamilies=AF_UNIX`). A game of `pc`, of `native` or of a player engine may also create `AF_NETLINK` sockets, without which Proton and SDL see no controller, and `AF_INET` and `AF_INET6` ones, which reach only the local address of its own network: Windows programs talk to each other through it. For a recipe or a player engine with `network`, and a game of `remote`, `$XDG_RUNTIME_DIR` also has the socket `bathynomos-app-network`. An engine that connects to it gets one byte once its network is joined to the console's, for as long as the connection is open, and must do so before it enters a user namespace of its own. `bathynomos-native` and `bathynomos-engine-init` do so, then cover the socket, so no program reaches it. The internet and the home network are then in reach, by connections made from the sandbox; the loopback addresses and the abstract sockets of the console are not ([ADR 0083](../docs/adr/0083-the-network-of-a-program.md)). `/run/systemd/resolve/stub-resolv.conf`, where `/etc/resolv.conf` leads, then names the resolver |
| Home directory | none (`ProtectHome=tmpfs`) |
| Player data, `/var/lib/bathynomos` | empty (`TemporaryFileSystem=`): other games' saves and the library are hidden; only the content file, or the directory of a game of several files, and `{save_dir}`, and the engine's own `{engine_dir}` and `{engine_data}`, are bound back in; the content is read-only ([ADR 0020](../docs/adr/0020-offline-first-and-player-engines.md)) |

## After a shell restart

The unit is the only record of a running game. The shell lists units with
`ListUnitsByPatterns([], ["bathynomos-game-*.service"])` and keeps every one that
is not `inactive`, taking a reference on each with `Ref`. For each, it reads
`BATHYNOMOS_GAME`, `BATHYNOMOS_PROFILE`, `BATHYNOMOS_ENGINE`, `BATHYNOMOS_CONTROL` and
`BATHYNOMOS_ACHIEVEMENTS` from the service's `Environment` property and waits for a starting or stopping unit to settle. A
unit that has ended gives its `ExecMainCode`/`ExecMainStatus` and is released;
a unit that ended with status 0 while no shell held a reference has been
collected and is not reported. A running unit
gets its control socket reconnected; a frozen one is thawed for as long as it
takes to reconnect and call `Pause`, then frozen again. A running unit whose
engine reports `State` `paused`, left by a shell that ended between `Pause`
and the freeze, is paused again and frozen; so is one whose engine does not
answer `State` within 2 s. A unit with `BATHYNOMOS_CONTROL=none` is left as it is
found, running or frozen. A unit that cannot be
recovered is stopped. Security context sockets and files of achievements of
units that are gone are deleted. The compositor resends `game_mapped` and
`foreground` on bind.
