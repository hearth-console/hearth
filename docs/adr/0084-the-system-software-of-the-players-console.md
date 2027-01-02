# 0084: The system software of the player's console

Status: accepted (2026-12-25), amended (2027-01-02: where a game says what it lacks, one row in Storage, what the core tells of a disc and of a save). Amends [0018](0018-game-library.md) (the scan finds it), [0022](0022-libretro-cores.md) (firmware, and the acceptance of a core that needs it) and [0070](0070-one-home-of-paired-devices.md) (a game that lacks it can still be asked for).

## Context
Every console so far starts its games without a file copied from a console: the cores bring free replacements ([0022](0022-libretro-cores.md#firmware-and-keys)). The PlayStation 2 has none that runs its games: LRPS2, its core, refuses every game without the software in the memory of a console, its BIOS.

BathynomOS ships no such file. 0022 lets a player bring their own, has BathynomOS name the file a game needs, and left the way to bring it to this record.

[0020](0020-offline-first-and-player-engines.md) rejects recognising files brought for a player engine, because they may be keys that open a protection, for an engine BathynomOS knows nothing about. This record is about something else: the software of a console whose core BathynomOS ships. Keys stay as 0020 and 0022 have them: BathynomOS never recognises one, nor asks for one.

## Decision
- **The words.** BathynomOS says "the system software of a PlayStation 2", never BIOS or firmware. The console is named where the player has to know which one: in the game's details, which name it already, in the import, in its help, in the entry of its copy in Downloads and in Storage. The last four are a new exception to the first principle of [experience.md](../design/experience.md#principles).
- **The player copies it to the drive like a game**, anywhere on it, under any name, by itself or in a ZIP archive, as 0018 has it for games.
- **It is recognised by its structure**, as a disc is. For the PlayStation 2: a file of 4 to 8 MiB, both included, whose first 512 KiB hold the table of files that starts with `RESET` and `ROMDIR`, and a `ROMVER`, which gives its region and version. The scan opens only files of that size whose extension is not one of another kind of game, picture, sound or film. A file that does not match is ignored, as any file that is no game. BathynomOS keeps no list of known copies, and does not judge the one it finds. Another console that needs its software gets its own rule in the record of its core.
- **In the import** it has a row above the games, selected, and is copied before them. A drive that holds nothing else to import is a drive with something to import: the list then has that row alone, and its texts say "system software" where they count games ([content.md](../design/content.md#import)).
- **One per console and region.** A new one replaces the one of its region, so a damaged copy is repaired by bringing another. The import says "Already on the console" for the same file.
- **A game that lacks it is imported all the same.** The software may come later, and nobody should import a game twice. Its page says "Needs the system software of its console", and has a button that opens the import in place of Play. A on its tile opens that page, before any question on who plays or on a suspended game. Anywhere else that would start it, a notice says what it needs ([content.md](../design/content.md#games-that-need-system-software)). All of it goes as soon as the software is there.
- **The player chooses nothing.** The game's region is read, at its import, from the serial that its disc gives in `SYSTEM.CNF`, and kept in a file `region` beside the game's own, so that a launch reads no disc. The software of that region is used, or else any other: that a game starts with the software of another region is unverified. The console's own opening and menus do not show.
- **It belongs to the console, not to a profile.** It is kept on the internal drive, even when the games are on [another](0057-games-on-a-second-drive.md), as `system-software/<system id>/<region>` beside the library, written whole or not at all, as a game is, and within the space that an import leaves free. Its region and version are read from the file, so that the database holds nothing about it. A factory reset deletes it. A previous version of BathynomOS leaves it where it is, unused, and has no games that need it.
- **BathynomOS never sends it anywhere**: not to a paired device, not with a backup, not in a report. Each console gets it from a drive. A game that lacks it can still be asked for from another device, unlike one that the machine cannot run ([0070](0070-one-home-of-paired-devices.md)), and says what it needs once it is on the console.
- **Settings > Storage** has one row, "System software", with the consoles whose software is there and its size, which removes it after a question. Only one console needs it today: a row for each comes with a list long enough to choose from. A game that runs goes on: it has its own copy.
- **The engine manifest says that a system needs it**, with the placeholder `{system_software}` in its command line, which the game's unit then sees read-only. `bathynomos-emu` takes it with the place where its core looks for it: `"--system-software", "{system_software}", "--system-software-path", "pcsx2/bios/system.bin"`. The host copies it there, in the empty system directory it makes for the unit (0022), since the core writes beside it; that directory goes with the unit. A core with data files of its own, whose system directory is read-only, needs another way, to be found with the first one. The settings that a PlayStation 2 keeps when it is off, its language among them, go with it too: they are those of a new console at each start, and which language a game that asks for it then speaks is unverified.
- **BathynomOS says where it comes from, the player's own console, and nothing more.** No page, help text or document points to a file or to a tool that copies one.

## Tests
No test uses a file from a console. The game written for the tests comes with system software written for them, in the machine code of the console: it reads the game from the disc and starts it. LRPS2 runs both in the tests of the cores, which also read its save, its two discs and its memory.

That says nothing of the games that were sold, which call functions of the console's own software. They stay unverified until a player tries.

## Alternatives rejected
- **A page in Settings to add the file.** It is a second place to find, for a file that comes on the same drive as the games.
- **Refusing the games that lack it.** The player would bring them twice, and see "Not a recognised game" for a good one.
- **A list of the checksums of known copies.** It would catch a damaged copy, but refuse a good one it lacks, and make BathynomOS the judge of what the player owns.
- **Leaving the PlayStation 2 to player engines.** Its games would need developer mode, and a player who knows which file goes where.
- **Shipping an old free replacement.** The one the core's authors once wrote (FPS2BIOS) is no longer developed, and starts few games (both unverified).

## Consequences
- These changed with it: the import, its notices and its help, the page of a game, Storage and their texts in [content.md](../design/content.md), the principle in [experience.md](../design/experience.md#principles), the [review checklist](../design/review-checklist.md), the navigation graph and the engine manifest's document.
- A damaged copy whose table can be read is accepted. LRPS2 does not check it, so its games may stop, or show a black picture without stopping. Nothing tells the player why: a new copy replaces it.

## What would change this
A free replacement that runs the games: the core ships it, and nothing is asked of the player.
