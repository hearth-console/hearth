<div align="center">

<p>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/name-on-dark.svg">
  <img src="docs/images/name-on-light.svg" width="420" alt="BathynomOS">
</picture>
</p>

**Turn a PC into a game console.**

[Website](https://bathynomos.github.io) · [Trailer](https://www.youtube.com/watch?v=su8ppSibioo) · [Player's guide](docs/guide.md) · [Roadmap](https://github.com/bathynomos/bathynomos/issues/540) · [Documentation](docs/README.md) · [Contributing](CONTRIBUTING.md)

<p><img src="docs/images/home.png" width="860" alt="The home screen of BathynomOS: a row of game covers, with buttons to add games, open the settings and power off below it"></p>

</div>

BathynomOS replaces the operating system of a PC, under a television or in your hands. Turn it on, pick up a controller, play: no desktop, no keyboard, no account, no network needed.

Classic console games and Windows games sit side by side. They start from the home screen, wait for you when you go back to it, and keep their saves. You never have to know what runs them.

> [!NOTE]
> BathynomOS is in development, and there is no version for players yet: the first will be the beta. Until then, you can [build it from source](CONTRIBUTING.md#build-and-test).

## What it does

<table>
<tr>
<td width="50%"><img src="docs/images/game.png" alt="The page of a game: its cover, its play time, and buttons to play it, make it a favourite or remove it"></td>
<td width="50%"><img src="docs/images/import.png" alt="Four new games found on a USB drive, and the button that imports them"></td>
</tr>
<tr>
<td valign="top"><b>Choose a game, and play.</b> There is nothing to set up.</td>
<td valign="top"><b>Add your games from a USB drive.</b> Plug it in, and pick those to copy.</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/first-boot.png" alt="The pictures that a player can choose from for their profile"></td>
<td width="50%"><img src="docs/images/settings.png" alt="The display settings, with a preview of the picture of a game"></td>
</tr>
<tr>
<td valign="top"><b>A profile for each player,</b> with their own saves and recent games.</td>
<td valign="top"><b>Settings in plain words,</b> without a technical menu.</td>
</tr>
</table>

- **A controller is enough** once the PC has started from the USB drive, even to install or to type a name. The buttons on screen are those of the one you hold.
- **HOME always answers.** The game waits where you left it.
- **Offline by design.** You can install, play and update without a network.
- **Games that fit your machine.** The size of the picture follows what the graphics chip can do.
- **Two screens.** Nintendo DS and 3DS games show theirs on one display, or on two.
- **Seventeen languages,** from English to Japanese. Most are translated by machine, and corrections are welcome.
- **Hard to break.** The system is read-only, and an update that does not start gives way to the version before it.

**Consoles:** NES, Super NES, Nintendo DS, Nintendo 3DS, GameCube, Wii, Game Boy, Game Boy Color, Game Boy Advance, Master System, Mega Drive, Game Gear, Dreamcast, PlayStation, PlayStation 2 and PSP. BathynomOS comes without games: you bring your own.

**Computers:** desktops, laptops and handhelds with a 64-bit Intel or AMD processor, UEFI, and AMD or Intel graphics. NVIDIA cards from the GeForce GTX 16 and RTX 20 on are supported, but none has been tried yet.

## Where it stands

| | |
|---|---|
| **Ready** | Installation, updates, first start, library, USB import, the consoles above, Windows games, profiles, saves, Wi-Fi, Bluetooth, two screens, apps, a developer mode |
| **Being finished for the beta** | Saves and games shared between consoles, long trials, a first signed version |
| **Later** | PC game stores, achievements, more consoles |

"Ready" means that it passes automated tests, in which virtual machines start the whole system and play it with a virtual controller. The [guide](docs/guide.md#9-known-issues) lists the known issues, and the [roadmap](https://github.com/bathynomos/bathynomos/issues/540) what comes next.

## Under the hood

An image of Arch Linux, a Wayland compositor of its own written in Rust, and an interface in Qt Quick. Each game runs in its own sandbox, through [libretro](https://www.libretro.com/) cores built from source, or [Proton](https://github.com/CachyOS/proton-cachyos) for Windows games. [ARCHITECTURE.md](ARCHITECTURE.md) explains how the parts fit together.

## Licence

BathynomOS is free software under the [GPL-3.0-or-later](LICENSE). The [cores](docs/adr/0022-libretro-cores.md) and the [typeface, icons and button glyphs](docs/design/assets.md) keep their own licences. The games in the pictures are free, and [credited here](docs/images/README.md).

It is an independent project, not affiliated with any console maker. Product names belong to their owners.
