# 0104: What a console keeps of its home, and what it takes from it

Status: accepted (2026-12-28). Applies [0046](0046-saves-and-profiles-across-consoles.md) and [0070](0070-one-home-of-paired-devices.md) in `bathynomos-library`, for "Local sync". Sets the history that 0046 left open.

## Context
0046 and 0070 say what the consoles of a home share. They leave open where a console keeps it, how much, and what it checks of what arrives. The network is hostile, and so is a paired console that was stolen: it has the rights of any other until its removal is known.

## Decision

### Where it is
- **What names the console is a file**, `<data>/home/device.json`, which only the user of the session reads: its two keys, the signed list of devices, the friends, the revision of its list of games. A database repaired in part could lose the removal of a stolen device. One write replaces the file, so a console is in one home or in another, never in between.
- **What can be told again is in tables**: players, favourites, play times, layouts, the lists of games. They are lost with the database without losing a save. A console with no home has nobody to tell it the layouts again: the player chooses them anew.
- **Saves that wait beside the current one, or that are carried for another console, are directories** with the save described in `save.json` and its files under their digests. A link or a mark of an overlay is only a word there, until the save takes its place.
- **An earlier save is a whole save directory**, as 0046 replaced it. Its record goes with it.

### Saves
- **What arrives always waits first**, whole and durable, and what follows is worked out from the records alone. It can so be done again after a power cut at any step.
- **The history of a game** keeps the save of the session before, of the day before and of the week before, or only the first from 100 MB, within 1 GB for all the games. What a choice, a return or an app replaced, and what was played here when a newer save arrived, stays through five more sessions of the game on this console, and no limit of size takes it. Of what one app replaced, ten stay at most: the first, which the player had before it, and the last nine.
- **What another console says of its saves decides nothing about those played here.** The dates and the sessions of a save are the words of whoever sent it, so the ones that arrived, the ones played here and the ones that a crash cut are each counted apart. A stolen console can so push out only what consoles sent. A save of the same content brings its ancestors, and nothing else of what it says.
- **A save is copied to its history once its game ended**, beside what the player does next: the other games start meanwhile. A start copies it only when that was not over, or when the history had no room for it.
- **A deletion everywhere takes what the player saw**: if a save of another console arrived since, nothing is deleted and the player is told.
- **A game that runs keeps its save**, also when the shell starts again beside it: the games that run are in `<data>/home/open.json`, which counts until the machine starts again. What arrives meanwhile waits.
- **Nothing of the home keeps a game from starting**, nor the library from opening: a save that cannot be read, compared or kept is logged, and stays as it is.
- **No word of another console deletes a save.** One that arrived and that a newer one replaces, used here or not, goes to the history. Of those of each console, the first that was replaced on a day stays, for the last seven such days by the clock of this console. A console that sends its save at each pause of a game so leaves one a day. The one that was stolen may be the one that the player played on: its newer saves never erase what it sent before.
- **Over the 1 GB, what arrived goes before what was played here**, the largest first.
- **Each console has a share, and fills no other.** A save has 512 MB at most, or 4 GB for a program made for computers. Of one console, 8 GB can wait, sixteen states of one save, and sixteen saves on their way; over that, the first ones on their way are dropped. It has half of the 512 MB for saves whose game is not here. What is only announced takes no room: each file is received if the engines have what they need after it.
- **The data of an app never leaves**, and takes no part in any of this: it holds sign-ins. A save whose game the library has no trace of stays too, unless it is a container of [0013](0013-game-saves.md).
- **A set of discs with two ids** is one game for saves, favourites and play times, when either id is that of one of its discs, for a disc of one file, or that of all.

### Games
- **Each console signs the list of its games**, since the others pass it on: none can make up that of another.
- **A game is told once its files were read**: the list has the digest of them all. That is worked out once for each game, apart from the interface.
- **Only a game that the player asked for on this console is received**, from the home or from a friend. A stolen console can so fill no disk.
- **A game that another console sends is a question first**: the player there agrees, then the console gets the game as if it had been asked for, no larger than the player was told. One question waits per console, in memory, and goes with that console, which asks a few times in a while at most.
- **A friend gets the games that were sent to it, and no other**: the console keeps their list, so that a transfer goes on after either console started again, until the friend is forgotten. Of the other games a friend learns one thing: whether one that it sends is here already.
- **It passes the checks of an import**: the paths, the sizes, the room, then the type of its files and its id, worked out again from them. A file that no import would have taken with the game refuses it.
- **The id of a game from an installer is taken at its word**: it is the digest of an installer that is not sent. So is that of a game whose files a newer version took the place of: only that version is worked out again.
- **What was added to a game goes with it** ([0055](0055-updates-and-add-ons-of-imported-games.md)), told beside its files rather than among them: the same files with other dates of import are one version. An update that says which game it is for is held against that game, as in an import. The version before stays on its console.
- **What a recipe installs is not sent**, since the recipe gives it again.

## Alternatives rejected
- **The keys and the devices in the database**: as above.
- **The files that two earlier saves share, kept once**: it saves room, and an earlier save is no longer a directory that can take its place in one step.
- **A received save put straight in its place**: a second path for the case where both moved forward, and one more for the power cut between the two.
- **Every game that a paired console offers**: convenient between two consoles of one player, and all it takes to fill the disk of the other.

## Consequences
- A lost `device.json` makes a new console, which is paired again. Saves and games stay.
- A game updated on one console and imported whole at the newer version on another has two ids, and is two games on the page of them all.
- A set whose discs have several files each, completed on one console and imported whole on another, is still two games.
- A stolen console can tell a false time of play for another, which nobody can take back. No save depends on it.
- What a stolen console sends can go on through the others, and then counts as theirs. The saves that they send can so be refused until it leaves the home. No save is lost.
- What a stolen console sends on the day of the theft can push out what it had sent earlier that day, but for the first.
- One lock covers the saves of all games: a game can wait for a save of several gigabytes that arrives to be put in its place.
- After many exchanges with a stolen console, a save can forget which ones it comes from: the player is then asked once more, and no save is lost.

## What would change it
Saves so large that five sessions of them fill a console; players who send many games to one another and tire of accepting each.
