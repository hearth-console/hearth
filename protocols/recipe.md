# Recipes

A recipe says where a native game or an app is published, how to start it and
which files the player supplies
([ADR 0041](../docs/adr/0041-recipes.md)). `bathynomos-recipe` reads the format,
`bathynomos-library` the file that holds it, and `bathynomos-native` runs the program,
or `bathynomos-pc` when it is for Windows.
The console installs one from a USB drive, on its page "Add"; no other origin
offers recipes yet (Developer mode and polish). A recipe can also bring an
[engine](#engines) of the player's: it has fewer keys, and is installed
elsewhere.

A `.bathynomos-recipe` file is a ZIP archive of at most 16 MiB, 64 MiB unpacked,
that holds:

- `recipe.toml`, in UTF-8, at most 256 KiB;
- for a game or an app, the cover it names, a still PNG or JPEG image of at most
  8 MiB and 4,096 pixels a side;
- files under `program/` and `home/`, laid over the program and its home
  directory, executable when the archive says so.

Anything else in it, a link, an entry for a directory, or two paths that differ
by case alone, refuses the recipe.

```toml
format = 1
id = "example-quest"
revision = 3
type = "game"
title = { en = "Example Quest", fr = "La Quête" }
version = "1.4.0"
licence = "GPL-2.0-only"
sources = "https://example.org/quest"
build = "official"
processors = ["x86_64"]

exec = ["{program}/bin/quest", "--data", "{file:original}", "--language={language}"]

[[download]]
url = "https://example.org/quest/1.4.0/quest-1.4.0.tar.xz"
size = 20000000
sha256 = "<64 hexadecimal digits>"
kind = "tar"
unpacked = 60000000
root = "quest-1.4.0"

[[file]]
id = "original"
label = "Your copy of Example Quest"
names = ["quest.dat"]

[settings.language]
other = "english"
fr = "french"
```

A key that is not below is an error, so a key added later raises `format`.

- A **text** is a string, or a table by language code (`fr`, `pt-BR`) with at
  least `en`, which a language without a text of its own or of another country gets; each has 1 to 200 characters, without control characters or
  others that do not show.
- A **path** is relative, of plain names with `/` between them.
- An **address** starts with `https://`.
- A **licence** has the syntax of an SPDX expression.
- An **id** is 1 to 64 of `a` to `z`, `0` to `9` and `-`. Those that start
  with `bathynomos-`, and the word "BathynomOS" in `builder` or `from`, are for
  BathynomOS's own apps ([ADR 0052](../docs/adr/0052-bathynomos-own-apps.md)).
- Not more than two **inline tables** are in one another, whatever the format:
  this is checked before the format is read.

## The program

| Key | Meaning |
|---|---|
| `format` | `1`. A larger number needs a newer BathynomOS. |
| `id` | Names the game or app for good: its saves are kept under it. |
| `revision` | From 1; grows with each change of the recipe. |
| `type` | `game` or `app`; or `engine`, for [another kind of recipe](#engines). |
| `title` | A text. |
| `version` | The version of the program, shown in the details. |
| `cover` | Optional. The path of the cover in the file. |
| `network` | Optional, `false` by default. Whether the program has a network: the internet and the home network, by connections that it makes itself. Nothing reaches what it listens on, and multicast does not pass. |
| `drives` | Optional, for apps, `false` by default. Whether it reads the USB drives. |
| `touch` | Optional, for apps, `false` by default. Whether it can be used by touch alone, with a button to quit that a finger reaches from anywhere in it; the program then ends with the status 0 ([ADR 0058](../docs/adr/0058-home-by-touch.md)). |
| `keyboard` | Optional, for apps. `on-request`: the program enables `text-input-v3` only for a field the player chose, and the on-screen keyboard then opens by itself. |
| `licence`, `sources` | The licence of the program, and the address of the sources of this build. |
| `build` | `official`, or `rebuilt` or `modified` with `builder`, the name of who built it. |
| `processors` | The processors its programs are for, at least one: `x86_64`, `aarch64` (64-bit ARM). Each has one or more [downloads](#downloads). |
| `platform` | Optional. `linux`, the default, or `windows`, for a [Windows game](#windows-games). |
| `exec` | The command line. The first element is `{program}/` and a path. |
| `environment` | Optional table of variables, for the program and its companion only. |

BathynomOS sets, and a recipe cannot: `HOME`, `LANG`, `WAYLAND_DISPLAY`, those that
start with `XDG_` or `BATHYNOMOS_`, `SDL_JOYSTICK_DISABLE_UDEV`, `APPDIR` when a
download is an AppImage, the variables of systemd, and those
by which BathynomOS sets Proton: `PROTON_ENABLE_WAYLAND`, `PROTON_USE_WINED3D`, `UMU_ID`,
`WINEDEBUG`, `WINEPREFIX` and those that start with `STEAM_COMPAT_`. It also sets
`GILRS_DISABLE_UDEV`, for programs that read controllers with gilrs. BathynomOS 0.2.0
does not, so a recipe for it may set `GILRS_DISABLE_UDEV = "1"` itself.

An app of a player who turned their history off finds `BATHYNOMOS_HISTORY=off`, and then keeps
none. When the player erases it, BathynomOS removes the files that the applications of its own
keep in `{home}/.local/state/bathynomos-*/activity/`, but for `off`.

The program starts in `{program}`. What it writes there and in `{home}` is
kept for each player apart, over files that never change; what it writes in
`XDG_CACHE_HOME` can go at any time. The program ends with its last process. A first
process that ends with another status than 0, or by a signal, is a crash, and
ends the others. When the player closes it, every process gets SIGTERM, then
SIGKILL after 3 seconds.

## Windows games

With `platform = "windows"`, the program is a Windows one, in a game for `x86_64`
alone ([ADR 0114](../docs/adr/0114-windows-games-from-recipes.md)). It runs in
Proton, and starts in the directory where it is. It sees the files of the
console on its drive `Z:`, so a path such as `{home}/quest.cfg` works as it is for
a program that takes `/` between names. What it writes in its Windows
environment, its registry included, is kept for each player too. The program
ends with its last Windows process, and its status says nothing: a crash is what
Windows calls one.

`[companion]`, optional, for such a game, has the `exec` of a Linux program that
runs beside it, such as the server it plays on:

```toml
[companion]
exec = ["{program}/server/start", "--data", "{home}/server"]
```

- It starts first, and has one minute to write the line `ready` on its standard
  output. The game starts then.
- It has the same files, the same network and the same variables as the game, and
  starts in `{program}`. Without `network`, the game and it reach each other by the
  local address, and nothing else. It cannot listen on a port below 1024.
- Once the game has ended, its first process gets SIGTERM, and has 15 seconds to
  end, and to end what it started. What is left then is killed.
- If it ends before the game, the game ends too, as after a crash.
- It is frozen and resumed with the game.

What a server keeps for one console alone, such as the files of a running
database, goes in the `local` paths of [`[saves]`](#how-it-fits-the-console). What it
writes as it ends, such as an export of that database, can then follow the
player to another console.

## What a program finds

Its processor is one of its `processors`: on another console, a catalogue leaves the
recipe out, and that of a drive is refused
([ADR 0110](../docs/adr/0110-recipes-on-64-bit-arm.md)).

The image offers a program the files that
[recipe-offers.txt](recipe-offers.txt) names, and no other that it can count on:

- the libraries of glibc and of C++, and those for windows, graphics, video,
  fonts and sound, with the graphics drivers behind them;
- `bash`, also as `sh`, and the commands of `coreutils`, `findutils`, `grep` and
  `sed`;
- the certificate authorities.

It also offers the fonts `sans-serif` and `monospace`, through fontconfig, for
the characters of the languages of BathynomOS's interface.

It brings the rest. It draws on Wayland, since there is no X server, and can be
used with a controller alone. It looks for controllers in `/dev/input`: one
that knows them only through udev sees none, and needs another build.

## Downloads

One to 32 `[[download]]` for each processor. Those for the processor of the console are
put together in the directory of the program, and may share directories, but no other path: a file is never where
another has a directory. The files of the recipe
then replace what they bring.

The archives hold files, directories and links, 65,535 in all at most. A link is
relative and stays in its archive, and in the `root` when there is one: `..`
only starts it, and never leads above that directory.

| Key | Meaning |
|---|---|
| `url`, `size`, `sha256` | The address, the size in bytes and the SHA-256 of what is downloaded. |
| `kind` | `tar` (any compression `bsdtar` reads), `zip`, `appimage`, or `file`, kept as it is. |
| `unpacked` | Archives. The bytes it takes once unpacked, at most; with an `inner`, the bytes that either archive takes. |
| `inner` | Optional, `tar` and `zip`. The path of an AppImage in the archive, unpacked in its place. |
| `root` | Optional, archives. The directory whose content is taken; that of the AppImage when there is an `inner`. |
| `name`, `executable` | `file`. Its name, and optionally whether it can be executed. |
| `into` | Optional. The directory of the program it goes in. |
| `processor` | Optional, when the recipe has several `processors`. The one it is for; without it, it is for all of them. |
| `from`, `licence`, `sources` | All or none. Who publishes a part that the project of the program does not, its licence, and the address of its sources, or its page. |

## The player's files

One optional `[[file]]` for each thing the player supplies, 32 at most. No two have the same
`place`, whatever the case, nor is one below another.

| Key | Meaning |
|---|---|
| `id` | Names it in placeholders, and from one revision to the next. |
| `label` | A text that says what is asked. |
| `names` | The files offered: those with one of these names, whatever their case. |
| `extensions` | Or those with one of these extensions, given in lowercase without a dot. |
| `folder_with` | Or the folders that directly hold a file of this name, taken whole; never a whole drive. |
| `optional` | Optional, `false` by default. Whether the player may go on without it. |
| `place` | Optional. Where the program looks for it: `home/<path>` or `program/<path>`. One that ends with `/` goes with `names`, and keeps the name as the recipe spells it. |

`[prepare]`, optional, has the `exec` of a command that runs once after the
installation, without display, sound, devices, drives or network, and `space`,
the bytes it writes at most. Status 0 is success. A line `progress <0 to 1>`
in its output, standard error included, moves the bar. After another status
the player sees the last 20 lines of that output, and can choose other files. It writes 65,535 files, directories and links at most, and its cache
counts but is not kept.

## Placeholders

In any argument or variable, any number of times. A brace has no other use.

| Placeholder | Value |
|---|---|
| `{program}`, `{home}` | `/run/bathynomos/program`, `/run/bathynomos/home` |
| `{file:<id>}` | A file without a `place`: `/run/bathynomos/files/<id>`, with the extension of what the player chose. An argument or a variable that names one the player went without is left out. |
| `{drives}` | `/run/bathynomos/drives`, for an app with `drives` |
| `{language}` | A code such as `fr`, or `zh-CN` and `zh-TW`, for simplified and traditional Chinese |
| `{interface_size}` | `standard`, `large` or `larger`: 1, 1.15 and 1.3 times |
| `{reduced_motion}`, `{fill_screen}`, `{vibration}` | `true` or `false` |
| `{picture}`, `{surround}` | As in the [engine manifest](engine-manifest.md) |
| `{button_labels}` | Apps: `position`, `xbox`, `playstation` or `nintendo` |
| `{confirm_button}` | Apps: `bottom` or `right` |
| `{player}` | The name of the profile. An argument that has it starts with something other than a setting, since the player may have typed an option. |

The settings, and `{drives}`, are not for `prepare`, which also lacks the
variables that use them. They have the values of when the program starts.

`[settings.<name>]`, optional, for any of them but `player`, gives the
program's word for each value, and `other` for any value not listed.

## Engines

A recipe of `type = "engine"` brings a
[player engine](engine-manifest.md#player-engines), a program that opens many
games of the library. Its file holds `engine.toml` too, the manifest of that
engine, which says how to start it, and no cover:

```toml
format = 1
id = "example-runner"
revision = 1
type = "engine"
title = "Example Runner"
version = "2.0"
licence = "GPL-3.0-or-later"
sources = "https://example.org/runner"
build = "official"
processors = ["x86_64", "aarch64"]

[[download]]
url = "https://example.org/runner/2.0/runner-2.0.tar.xz"
size = 30000000
sha256 = "<64 hexadecimal digits>"
kind = "tar"
unpacked = 90000000
root = "runner-2.0"
processor = "x86_64"

[[download]]
url = "https://example.org/runner/2.0/runner-2.0-arm64.tar.xz"
size = 28000000
sha256 = "<64 hexadecimal digits>"
kind = "tar"
unpacked = 85000000
root = "runner-2.0"
processor = "aarch64"
```

- `recipe.toml` has the keys above, with `builder` when the build is not
  official, and no other.
- `id` is the one in `engine.toml`, so at most 32 characters, and `title` its
  `name`, in one language.
- The [downloads](#downloads) for the processor of the console, then the files under `program/`, make
  `{engine_dir}`. `engine.toml` is put there last, in place of one that a
  download brings; the recipe has none under `program/`, and nothing under
  `home/`.
- The program of `exec` is there once all this is in place, and can be executed,
  or the engine is not installed.

The console adds one from a [catalogue](recipe-index.md), or from a USB drive
that also has its downloads, in Settings > System > Engines, while developer mode
is on. It takes the place of an engine
with the same `id`, whatever the `revision` of either, and keeps
`{engine_data}`. Turned off, developer mode hides such recipes
([ADR 0053](../docs/adr/0053-catalogues-for-every-player.md)).

## How it fits the console

| Key | Meaning |
|---|---|
| `marks` | Optional, for games: whose button marks the game shows, `xbox`, `playstation` or `nintendo`. |
| `[[action]]` | Optional, for games: a `name`, a text; `sends`, one to four [positions](engine-manifest.md#buttons) pressed together; optionally `at`, the position of the button it is on at first. No two have the same `sends`, nor the same `at`. |
| `[shared]` | Optional: an `id`, a `title` and a `place` under `home/`, a directory that a player's games with the same `id` share. Nothing the recipe or the player supplies goes there, or is a file where one of its parent directories is. |
| `[saves]` | Optional: `local`, the paths under `home/` or `program/` of what the program keeps for one console alone ([ADR 0046](../docs/adr/0046-saves-and-profiles-across-consoles.md)). |

## What an app can be told

An app finds in `BATHYNOMOS_APP` the path of a Unix stream socket. It has one
connection at a time: a new one closes the one before, and starts afresh, with
`pause-notice` to send again. Each message is a line of UTF-8. The app ignores a line
it does not know: a later BathynomOS may add some. A line the app has no reason to
send, or an app that stops reading, closes the connection.

| From BathynomOS | Meaning |
|---|---|
| `button_labels <value>` | On connection and at each change, the value of `{button_labels}` |
| `confirm_button <value>` | The same for `{confirm_button}` |
| `pause` | For an app that sent `pause-notice`: it is about to be frozen, for HOME, sleep or any other cause. |
| `resume` | For the same app: it runs again. |

| From the app | Meaning |
|---|---|
| `pause-notice` | It wants to know of each pause before it comes. Sent once. |
| `ready` | It is done with what a `pause` asks of it: one for each, even late. BathynomOS waits one second at most for this. |

An app that plays a film says so with the Wayland protocol
`idle-inhibit-unstable-v1`, on a surface it shows. Otherwise the console dims
and goes to sleep once the player has pressed nothing for a while, in the middle
of the film too. After four hours without a press, it does in any case.

## For authors

```sh
cargo run -p bathynomos-recipe-tool -- check <directory>...
cargo run -p bathynomos-recipe-tool -- pack --output <directory> <directory>...
cargo run -p bathynomos-recipe-tool -- index --name <name> --output <directory> <directory>...
```

A recipe is written as a directory, named by its id, that holds what the file
will. `check` says what is wrong with it, without the network. `pack` writes
the file, the same for the same content. `index` writes the files and their
[index](recipe-index.md). None takes a recipe that bears BathynomOS's name, but
`index` with the `--number` of a list of BathynomOS's own apps, which lists apps
alone.
