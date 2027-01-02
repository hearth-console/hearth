# 0114: Windows games from recipes, and the program beside them

Status: accepted (2027-01-02). Extends [0041](0041-recipes.md) (recipes of programs for Linux alone) and [0037](0037-the-engine-for-windows-games.md) (the engine for Windows games).

## Context
Some games only play on a server, and their publisher has closed it. Communities write servers that take its place, and a player who still has the game can run one at home. On a console this has to be one game: a tile, a press, and the server comes and goes with it.

Two things are missing. A recipe only starts Linux programs, and these games are for Windows. And nothing in a recipe says that a program must be there before the game, and outlive it: everything of a program gets SIGTERM at once, so a database would go before the server that still writes in it.

The format was checked on paper against three such games:

| Game | Its server | Finds its server by |
|---|---|---|
| An online hunting game | A server in Go and a PostgreSQL database. Tried without the game: ready in 0.5 s, 45 to 63 MB of memory, an export of its data in 0.1 s | the arguments or a file of its launcher |
| World of Warcraft, with [AzerothCore](https://github.com/azerothcore/azerothcore-wotlk) (GPL-2.0) | Two programs and a MySQL database, with maps extracted from the player's copy of the game | a text file beside the game |
| The Crew, with [The Crew Unlimited](https://thecrewunlimited.com/download/) (no licence found) | According to [a guide](https://forum.level1techs.com/t/tcu-the-crew-on-linux-steamdeck/251041), a part of the patched game, which listens on port 443 | its patch |

None of the three was played for this record.

## Decision
**A recipe names the platform of its program**, in `platform`: `linux`, the default, or `windows` ([protocols/recipe.md](../../protocols/recipe.md)). One for Windows is a game, for x86-64 alone ([0050](0050-an-image-for-64-bit-arm.md)).

- **`bathynomos-pc` runs it**, over the layers of 0037 for the Windows environment and those of 0041 for what the recipe installed. Each player has both. The program starts in the directory where it is, as any Windows game does.
- **The library knows it as a program of a recipe**, like any other. Only its start looks at the platform. An engine of the player's for PC games does not run it: it knows nothing of recipes.
- **What else the recipe runs is for Linux**: its preparation, which `bathynomos-native` still does, and its companion.

**A recipe for Windows can have a `[companion]`**, one Linux program that runs beside the game, in the same sandbox, with the same files and the same network.

- **It starts first.** The game starts once the companion has written the line `ready`, within a minute.
- **It ends last.** Once no Windows program is left, whether the player closed the game or the game ended, the companion gets SIGTERM and has 15 s to write what it keeps. Only its first process gets it: a server with a database ends them in the order it needs.
- **It is a part of the game.** A companion that ends before the game ends the game, as a crash. One that ends before it is ready keeps the game from starting.
- **It freezes with the game.** Time does not pass for the one without the other, and the connections between them stay.

A game that plays alone has no `network`: the game and its server talk through the local address of a network that leads nowhere.

**Nothing in BathynomOS knows a game or a server by name.** What one needs is in its recipe.

## What comes later
Each needs its own record:
- **Another server.** The player will choose where to play, and give the address of a server. The companion will be told the address, and have nothing to serve then.
- **Other players.** They will come through the connection between consoles of [0088](0088-play-together.md), never by a port open on the network. The recipe will name the doors of its server.

Already possible: a server whose live database is among the `local` paths of `[saves]`, and which exports it as it ends. The export is then an ordinary save, which goes from a console to another ([0046](0046-saves-and-profiles-across-consoles.md)).

## Alternatives rejected
- **A script that starts all three**, which a recipe can bring: for Linux programs it would work but for the end, where every process is told to go at once. It would also have to start Proton, which is the engine's to know.
- **A companion for Linux games too**: the engine ends with the last process of the program, and could not tell the companion's from the game's. No game asks for it so far.
- **A server as a service of the console**, which several games or players share: it would need an account, updates and a life of its own, for a game that one player opens.
- **A Windows program as the companion**: the end of the game is the end of its last Windows program, and the server would count as one.
- **Servers built into the image**: BathynomOS would choose the games, and answer for each server.

## Consequences
- A game and its server take the memory of both, and the start of the game waits for the server.
- A game frozen for longer than its server allows a silence may be cut as it resumes, if the server measures with a clock that goes on. The author of the recipe sets the server for that, or changes it.
- A companion cannot listen on a port below 1024. The Crew would need one.
- The companion has the variables of `[environment]` too, since a recipe has one table of them.

## What would change it
- A server that only exists for Windows.
- A game for Linux that needs a server.
