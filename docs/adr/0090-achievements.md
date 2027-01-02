# 0090: Achievements: a record of BathynomOS's own, filled by RetroAchievements in its casual mode

Status: accepted (2026-12-25). Amends [0018](0018-game-library.md) and [0029](0029-player-profiles.md) (one more thing that a profile holds), and [0036](0036-networkmanager-for-an-optional-network.md) (a console whose player signed in talks to one service by itself). What is not built yet is at the [end](#to-do).

## Context
Players of today's consoles expect achievements: a list for each game, a notice when one is unlocked, a trace of what was done. The games that BathynomOS emulates have none of their own.

[RetroAchievements](https://retroachievements.org) has them for thousands of these games, written by its community. An emulator reads the memory of the game after each frame, evaluates conditions, and tells the service what was unlocked. Its library [`rcheevos`](https://github.com/RetroAchievements/rcheevos) (MIT) holds everything that is common to its clients. What its documents and its source said on 2026-12-25:

| Question | Answer |
|---|---|
| May any emulator use it? | Yes, [in casual mode](https://docs.retroachievements.org/general/hardcore-compliance-requirements#casual-mode-does-not-require-approval), without approval. The hardcore mode is for clients that were public for six months and were reviewed |
| How does a client name itself? | With a [`User-Agent` of its own](https://docs.retroachievements.org/general/hardcore-compliance-requirements#c-identity-and-integrity-of-the-client), the same on every request. One that the service does not know works in casual mode; its author can have it registered |
| Who may have the lists? | Titles and descriptions may be reused. The conditions belong to the community, and may not be "[reused, redistributed, or reproduced without explicit permission](https://retroachievements.org/terms)". The service gives them to a client that is signed in |
| Is offline play foreseen? | In part. A client [must keep](https://docs.retroachievements.org/general/hardcore-compliance-requirements#a-retroachievements-features) what is unlocked without a network and send it later. The [help](https://docs.retroachievements.org/general/faq#can-i-earn-achievements-offline) for players says that a session has to start online |
| How late can an unlock come? | An unlock is sent with its age in seconds. The service [takes 14 days at most](https://github.com/RetroAchievements/RAWeb/blob/f3f983dfb5ee0036296c8199d8ac4ebd0db4b9d2/app/Connect/Actions/AwardAchievementAction.php#L81), and counts an older one as unlocked on the day it arrives, with a mark against the client if the age was sent as it is. No unlock is refused for its age |

Games have no network on BathynomOS ([0020](0020-offline-first-and-player-engines.md)), the console may stay offline for weeks, and a game must never show that it is emulated.

## Decision

### The record
- **BathynomOS keeps the record, not the service.** The library database holds the achievements of each game, and what each profile unlocked and when. The interface reads nothing else, so it is whole without a network, and looks the same whatever filled it. RetroAchievements is the first source; Steam, GOG, Epic, or lists that a player writes with the preparation tool, fill the same tables.
- **What tells things apart is a source's own.** Each has its accounts, one for each profile, the key it knows a game by (a digest, or the number of an app) and the ids of its achievements, which are texts. An id is told from all the others of its source: one that names it only within a game, as Steam's, is kept with that game's key. Conditions are RetroAchievements' alone. What only some sources tell, such as the share of players who have an achievement, is a column that others leave empty.
- **An unlock belongs to a profile and to the account it was made with.** It is written in the database before the player is told, and stays when it was sent. A profile that signs in with another account starts from the unlocks of that one.
- **The date is the console's.** The service may keep another one for an unlock that arrives after two weeks.
- **Progress** ("37 of 100") is written at each pause, which every return to Home is.

### Off until the player turns it on
- **One switch for each profile, off at first**, for every source together, on the page of the profile: the one place that mentions achievements while they are off.
- **While it is off for the current profile**, no page, notice or button mentions them, no game starts evaluated, what a game that was already open unlocks is not recorded, and nothing is downloaded or sent. Turning it off deletes nothing.
- **Accounts come after the switch**, on the same page, one for each source. RetroAchievements gives its lists only to a player who is signed in.
- **Signing out** keeps the unlocks and deletes the token, and the conditions when no other profile is signed in. Unlocks that were not sent wait for the same account.
- **Hardcore mode is not offered**, nor mentioned. Leaderboards, which exist only in it, and the live message about what a player does are left out: BathynomOS tells the service only what was unlocked.

### Seeing them
- **A page for all the games of the profile**, whatever their source: how far the player is in all, the latest unlocks, then each game, the last played first, which opens its own list.
- **It opens from Home**, by a button that is there only while the switch is on, and from the page of the profile. A game's list also opens from the page of the game.

### Playing
- **The engine evaluates, and knows nothing of a service.** `bathynomos-emu` starts with a [file](../../protocols/achievements.md) of ids and conditions, those the player has not unlocked yet. It evaluates them after each frame with the runtime of `rcheevos`, and reports unlocks and progress through [`org.bathynomos.Game1`](../../protocols/dbus/org.bathynomos.Game1.xml). It has no account, no title and no network.
- **The shell records an unlock and shows a notice**, with its picture, its title and nothing to press. Notices are silent over a game, as all are.
- **A shell that restarts misses nothing**: the engine reports every unlock since the game started, and one that is recorded already changes nothing. An unlock is lost only when the game ends in the seconds that the shell takes to restart. The unit of the game says the account and the list it was started with, as it says the profile.
- **The lists of a game can change only between two starts of it**: what arrives while it is open is for the next one. What it unlocks is recorded for the account and the list it was started with, even if the profile or the list changed since.
- **The systems** are those that the service has and whose core shows it the console's memory where it expects it. The others have none, and nothing says so. A test for each core compares what is read with what a program wrote, or with the program itself where the console loads it. A condition that `rcheevos` finds to name memory which the core does not show is not evaluated: zeros in its place could unlock it. Its search [has limits](../../protocols/achievements.md).

| System | Core | Evaluated |
|---|---|---|
| Game Boy Advance, Game Boy, Game Boy Color, NES, Super NES, Nintendo DS, PlayStation, PlayStation 2, PSP, Master System, Game Gear, Dreamcast, GameCube, Wii | those of [0022](0022-libretro-cores.md), with patches that show the scratchpad of a PlayStation, every bank of a Game Boy cartridge, and the RAM of the SA-1 and of the Super FX | Yes |
| Mega Drive | BlastEm | Yes. The service lists the core as [unsupported](https://docs.retroachievements.org/developer-docs/unsupported-emulators-and-cores) for its work RAM, which the test finds where the service has it |
| Nintendo 3DS, Windows and native games | | No: the service has no list |

### Talking to the service
- **One program, `bathynomos-retroachievements`, in a unit of its own for each task**, as downloads are. It never has both the network and the player's files:

| Task | Sees | Network |
|---|---|---|
| `identify` | The files of one game, read-only | No |
| `talk` | One directory, where it writes pictures | Yes |

- **`identify`** computes the digest by which the service knows a game, with `rcheevos`. It is a digest of its own, neither the SHA-256 of [0018](0018-game-library.md) nor the SHA-1 of the catalogue. It parses files that anyone may have made, so it is a process that can only crash itself, like `bathynomos-disc`. The digest is computed once for each game and kept.
- **`talk`** takes a task on its standard input and answers a line for each result on its standard output. So the password and the token are in no command line, environment, file or journal, and what arrived before a cut is kept. Requests are made by `rcheevos`, and `curl`, already in the image, carries them. Answers are read in Rust: the reader of `rcheevos` trusts the service, and an answer of another form has it use memory that it did not write.
- **The password is typed once and kept nowhere.** The service answers with a token, kept in the library database, which no game can read. When the service refuses it, the page of the profile says that the player has to sign in again; the unlocks wait.

### When the console talks
- **After signing in**, for all the games of the library, one request at a time.
- **When a game is added**, for that game.
- **When a game was played**, at most once a day for its list, and at once for its unlocks. Nothing is sent while a game is in front, so that the network and the processor are the game's.
- **When the network comes back**, for what waits.
- **Unlocks first, the oldest first**, then lists, then pictures. A service that answers that it is busy, or not at all, is left alone for a time that doubles, from a minute to a day.
- **An age above 14 days is sent as 14 days**, the most that the service takes.
- **What others see.** The service learns the console's address, its version, and the digest of each game of the library, with the account. The page says so before the player signs in.

## Alternatives rejected
- **`rc_client`, the complete client of `rcheevos`, in the engine**: the engine would need the account and the network, or answers made up for it, and a game that starts offline would have no list.
- **The evaluation in Rust**: the service asks that its conditions be evaluated by its own library, which changes with them.
- **The core of the evaluation in the shell**, from memory shared with the engine: a frame is over before another process has read it.
- **Sending an unlock at once, during play**: the player gains nothing, and loses some of the processor on a small console.
- **Lists shipped with BathynomOS, or passed from one console to another**: their conditions may not be redistributed. "Local sync" shares unlocks between consoles; each asks the service for the lists.
- **A page for each source**: a player asks what they did in a game, not where the list comes from.

## Consequences
- **The conditions are kept on the console for offline play**, which the help for players of the service does not foresee, though its server takes what results from it. They are kept for the account that asked for them and never leave the console. The project owner asks for the service's agreement when registering the client, before the first release that offers achievements.
- `rcheevos` is in the repository, unchanged, in `games/bathynomos-rcheevos/rcheevos/`, at a release. Only what BathynomOS uses is there. It is C that reads files from outside, so finding a digest is apart from everything else. The engine only gives it conditions.
- The tests use lists written for them, never those of the service, and a server of their own that checks requests as the real one does. No test talks to the service. In the scenario `achievements`, a player signs in to such a server with a gamepad, unlocks an achievement in a game, and finds it on the console once the server has it.
- Rewinding, save states or cheats, if they ever come, are allowed in casual mode.

## To do
- A digest for the forms of discs that `rcheevos` does not read by itself.
- An unlock sent to the real service, made with a network, then without one: it must arrive with its date. Tried with the service on 2026-12-31, outside the image: signing in, the list of a game, earlier unlocks and pictures, and the refusal of a wrong password or token.
- A registered `User-Agent`, which the project owner asks for.
- What a frame costs with the largest lists on the weakest machines.

## What would change it
A refusal of the service about lists kept for offline play: games would then have to start online to unlock anything, as elsewhere. A hardcore mode, which would need its approval.
