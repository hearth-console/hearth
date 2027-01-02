# 0115: A game reads what the others of its console saved

Status: accepted (2027-01-02). Amends [0013](0013-game-saves.md) (each game saw its own saves alone) and [0022](0022-libretro-cores.md) (one more patch for PPSSPP)

## Context
A PSP keeps the saves of all its games on one memory stick, and games count on it: a sequel takes the hero of the game before, another gives something to who played its demo. BathynomOS gives each game a save directory of its own, so that a save is copied, sent, brought back and deleted with its game. A sequel found nothing there.

## Decision
**On a console that keeps the saves of all its games together, a game reads those of the others, and changes only its own.** The player has nothing to do: the sequel offers what it offered on the console.

- **The manifest of an engine says for which consoles**, by `shared` in `[saves.<system>]` ([engine-manifest.md](../../protocols/engine-manifest.md#saves)). An engine without it gets nothing of the other games, and a player engine cannot have it. It is a property of the console, never of a game: no list of sequels is kept.
- **What a game reads** is the saves of the same profile, for the games of the same system, by an engine of BathynomOS. A game that left the library is among them, since its saves stay. The saves of another profile never are: another player's memory stick is not in the console.
- **Read-only twice**: the unit binds the save directories of the other games read-only, and the engine shows them to the game as saves it cannot change.
- **A game that changes the save of another gets its own copy of it first**, whole on the disk before it takes its place. The first game keeps what it had.
- **The game's own save wins** over one of the same name, then the save written last.
- **Another copy of the same game keeps its saves to itself.** On PSP the names of the saves of a game begin with a code, nearly always that of its disc, and a game never finds those that begin with the code of its own. Two copies of one game are two games in the library, and each continues where it was left.
- **What a game sees is settled as it starts**: it does not see a game played meanwhile.

PSP is the first. The Nintendo 3DS keeps its saves together too, and will follow by the same key. A cartridge or a memory card that the player inserts is another matter: it holds one game's save, which the other game may change, and the player chooses it.

## Alternatives rejected
- **One save directory for the console**: nothing would tell whose a save is, so none could be deleted, sent or brought back alone.
- **Copying the saves into each game's directory**: every game would hold every save, in several versions, and send them to the other consoles.
- **A question before the sequel starts, or an "Import" button**: the game already asks, in its own words.
- **A list of the sequels and what they read**: to be kept for ever, and wrong for what it misses.

## Consequences
- A game that lists every save of the memory stick, to copy or delete some, lists those of the other games. It cannot delete them. One that deletes its own copy of the save of another finds the original again.
- A sequel that takes the save of a game of one region refuses that of another, as on the console.
- As a game starts, the unit has one bind mount for each other game of the system that the profile played, and the engine lists their saves once. In play it costs a lookup by name: no process, no wake-up.

## What would change it
- A game that is confused by the saves of others, where the console showed it the same.
