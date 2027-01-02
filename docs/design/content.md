# Content and settings

The page of a game, sort and filter, updates and add-ons, profiles, import, removal, settings and their pages. Home, library, launch and quick access are in [experience.md](experience.md). Each screen names its [template](templates.md); strings are the English source text; `<title>` is a game title, `<n>` a number. Units are decimal (1 GB = 10^9 bytes) with one decimal under 100 unless it is zero ("1.4 GB", "2 GB", "384 KB"). Durations are written in hours and minutes with a space around the unit, the minutes after an hour in two digits: "12 h 40 min", "1 h 02 min", and "47 min" under an hour. This is the only duration format in the interface. In a string, ">" between names of a settings path ("Settings > Display") is written "›" between no-break spaces. Dates are relative up to a week ("Today", "Yesterday", "Monday"), then "3 November", with the year only when it is not the current one. Where a date stands on its own, as on the [companion](multi-screen.md#secondary-output-home-in-the-foreground), it is written in full with the weekday: "Monday 21 December".

Play time, last played, "Never played", the favourite and the save of a game, and the [theme](#themes) of Home, are the current profile's wherever they show; games, the date each was added, import and the other settings are the console's ([ADR 0029](../adr/0029-player-profiles.md)).

Shared rules:

- **Settings pages.** A row ending with `caret-right` opens a page in the place of the rows of its section; the tabs stay, and the page starts with its name in heading type at `settingsTop`, its rows from `settingsTop` + `headingLine` + `space4`. B returns to the row that opened it. HOME goes home and its hold opens quick access from every screen in this document ([navigation.md](navigation.md#ways-back-and-exceptions)), the controller test included (HOME is not tested; see [Controller test](#controller-test)).
- **Read-only rows** (a label and a value) are not focusable. In a section whose rows are all read-only nothing has the focus; A plays the boundary sound, and L and R go to the other sections ([Within a screen](navigation.md#within-a-screen)).
- **Unavailable rows** are hidden or greyed by the rule of [Unavailable elements](navigation.md#within-a-screen).
- **Lists** longer than the column scroll as in [navigation.md](navigation.md#within-a-screen); no scrollbar in T3 and T4, except the import list, which shows the [ScrollIndicator](design-system.md#components). A list that scrolls under the hint bar (the import list) has a `hintFade` fade above it; one that scrolls under a panel's hints (sort and filter) has a `panelFade` fade above them. A panel scrolls by whole rows ([Panel](design-system.md#components)).

## Game page

[T11 Item](templates.md#t11-item) with a large cover, opened with ≡ on a game tile in the recent row or the library grid; not on the Library tile. A on the tile still plays the game. Milestone: One game (Resume, Play, Close game); Library and import (the rest).

**Facts**, two lines in label type, `textSecondary`: how long and when the current profile played ("Played 31 h 05 min · Last played: 28 November", or "Never played"), then the platform and the size of the game on the console, its [previous version](#updates-and-add-ons-of-a-game) included ("Super Nintendo · 2.1 MB"), and for a Windows or a Nintendo 3DS game its version when it is known ("PC · 1.2 GB · Version 1.4"). For a program that a recipe installed, the size comes first, then who offers it in place of the platform ("734 MB · BathynomOS"): "BathynomOS", "USB drive" or the name of the [catalogue](#catalogues), its address until its server has answered or once it was removed. This page, the filter of the library and [Achievements](#achievements) are the only places of the interface where the name of a platform appears ([experience.md](experience.md#principles)). A third line shows only when the game has something to say: "Runs slower than it should on this console", for a game that the console did not keep up with the last times it was played ([ADR 0048](../adr/0048-what-a-machine-can-run.md)). Where the cover is [not large](templates.md#large-cover), each fact has its line, with the day the game was added last; a game that shows its [achievements](#achievements-of-a-game) there keeps the first lines, down to how long it was played.

**Actions**, in this order, with the icons of the [icon table](design-system.md#icons):

| Game state | Main action | Round buttons |
|---|---|---|
| Suspended (paused) | Resume `play` | Close `x` · Favourite `star` · Buttons `game-controller` · Earlier saves `clock-counter-clockwise` · Updates `plus` · Send `paper-plane-tilt` |
| Not running | Play `play` | Favourite `star` · Buttons `game-controller` · Earlier saves `clock-counter-clockwise` · Updates `plus` · Send `paper-plane-tilt` · Move `hard-drive` · Remove `trash` |

- **Resume** and **Play** do what A does on the tile ([experience.md](experience.md#journeys)). While another game is suspended, Play opens the switch dialog.
- **Close** opens the close dialog of [experience.md](experience.md#close-a-game) over the page; Cancel returns to the page.
- **Favourite** is a toggle: A switches it (hint "Add to favourites" or "Remove from favourites"), its icon becomes `check` while the game is one, and the page stays. It is [hidden](navigation.md#within-a-screen) while the console holds 12 games and apps or fewer, since the Favourites tab cannot show then, and for an app. Stored in the library database, for the current profile.
- **Buttons** opens [Buttons of a game](#buttons-of-a-game); B there returns to the page with the button focused. It is hidden for a game whose engine places no buttons.
- **Earlier saves** opens [the page of that name](#earlier-saves); B there returns to the page with the button focused. It is hidden until the current profile has some of the game.
- **Updates** opens [Updates and add-ons of a game](#updates-and-add-ons-of-a-game); B there returns to the page with the button focused. It is hidden when nothing was added to the game and it has no previous version.
- **Send** [sends the game to another console](#send-a-game). It shows once the console was added to a home with another console, or has that of a friend, on or off. It is hidden for what a recipe installed, which the recipe gives again there, and while the drive of the game is not connected. Milestone: Local sync.
- **Move**, one for each other connected place that keeps games ([Games drives](#games-drives)), whose name the hint gives ("Move to SanDisk", "Move to this console"), closes the page and adds the move to the list of [transfers](#a-game-that-moves). It is hidden while the game is open or changing, while its drive is not connected and while the list has a transfer of the game. Milestone: Developer mode and polish.
- **Remove** is always last and opens [Remove a game](#remove-a-game) over the page. It is hidden while the game is suspended or closing, since a running game is closed first, and while the [drive](#games-drives) of the game is not connected.

The page of an app has the same place and the same actions, with Open for Play.

**Achievements** `trophy`, a [Row](design-system.md#components) under the line of actions, how many the player unlocked as its value ("12 of 40"), `caret-right`: opens the [achievements of the game](#achievements-of-a-game). It is [hidden](navigation.md#within-a-screen) while the current profile's [achievements](#profile-page) are off, and for a game that has none the console knows of. Milestone: Achievements.

### Games beyond the console

A console can lack what every game of a system needs, such as a feature of its graphics chip ([ADR 0048](../adr/0048-what-a-machine-can-run.md)). Such a game stays on the console and in every list, with its saves, for a drive or another console may have brought it. Its page says "Can't run on this console" on the line of what it has to say, and has no Play. A on its tile shows the notice "This console can't run this game" ([feedback.md](feedback.md)). Nothing names the feature, and nothing is said while the console does not know.

### Focus and hints

Focus starts on the first action every time (Resume or Play where one shows). Left and right move along the line; down goes to Achievements and up comes back to the action left. Otherwise up and down meet an edge. Resume clears the stack to Home ([Clearing](navigation.md#navigation-stack)); Play closes the page, and the game [leaves from its cover](experience.md#start-a-game). Hints: B Back, and A with the verb of the main action, "Choose" on a round button and on Achievements. B closes the page and returns focus to the tile; ≡ closes it too, as the button that opened it. HOME closes it and goes to home's recent row; held, quick access over the page ([navigation.md](navigation.md#ways-back-and-exceptions)).

## Sort and filter

T5 Panel from the left, opened with Y in the library (screen action "Sort and filter"), on the tabs All, Favourites and Two screens, which share its values. Milestone: Library and import. Each section header repeats the chosen value of its rows ("Sort by · Last played"); a `panelFade` fade shows under the panel header while the list scrolls and another above the panel's hints. Every choice is a single choice, drawn as everywhere ([Row](design-system.md#components)): the chosen row shows `check` on the right. The one exception is "Never played", a toggle row. No rule lines: a SectionHeader or a `space4` gap separates groups. The panel opens unscrolled, with focus on its first row ("Last played") every time it opens. Y closes it, as the button that opened it.

| Section | Rows | Control | Default |
|---|---|---|---|
| Sort by | Last played · Name · Play time | One choice; A chooses | Last played |
| Filter | Never played | Toggle row; A switches (hint "Turn on" or "Turn off") | Off |
| Original platform | All · then one row per platform that has at least one game, in alphabetical order | One choice | All |
| — | Reset (last, after the sections) | A restores the defaults; shown only when a value differs from its default | — |

- The original platform section exists only when the library holds games of two platforms or more. It is the last section and the only place outside the page of a game where platform names appear ([experience.md](experience.md#principles)). Names are the plain product names of the system table, translated where the product had a regional name (unverified: list of names and the regional rule, such as "Mega Drive" or "Genesis", needs a decision). A native game has no original platform: it shows under "All" alone.
- Changes apply at once; the grid updates behind the panel without moving the focused game if it is still shown, otherwise focus goes to the first tile.
- The count "<n> games shown" is a caption line at the end of the list, after the last section and Reset.
- The status bar count reads "<n> of <total> games" while a filter is active, "<total> games" otherwise; the total is that of the tab.
- The sort persists across restarts (shell settings). Filters reset when the player leaves the library.
- Jump (L2, R2): by letter or by page, as in the [button grammar](navigation.md#button-grammar).
- **No result**: the grid area shows "No games match these filters." in body type, left-aligned at the grid's first column. Nothing is focusable: the hint bar shows B only, and Y, drawn in the library header, reopens sort and filter.

Hints: B Back, A Choose. Back: B closes the panel. HOME closes it and goes home; held, quick access over the panel.

## Send a game

Milestone: Local sync ([ADR 0104](../adr/0104-what-a-console-keeps-of-its-home.md)). A copy of the game, with what was added to it, goes to a console of the home or of a friend. The saves stay: those of the players of the home are shared apart.

"Send", on the [page of the game](#game-page), sends to the only other console at once. With several, it opens a T6 Dialog over the page: the art of the game, "Send to which console?" and the title of the game, then one row per console, those of the home first, with its name and "On now", "Last seen: <day>, <time>" or "Not seen yet". Focus is on the first that is on. A sends the game and closes the dialog. The dialog closes too when one of the consoles leaves the home. Hints: B Cancel, A Choose.

A console is sent a game only while it is on: otherwise the notice says "Turn on <console> to send it this game", and the dialog stays.

What comes of it is told in notices, 6 s, with the icon `paper-plane-tilt`:

| The other console | Notice |
|---|---|
| Is not asked yet: the files of the game, which was just added, are read first | "Getting the game ready for <console>" |
| Asks its player | "Accept the game on <console>" |
| Its player takes the game | "The game is being sent to <console>" |
| Its player does not | "<console> declined the game" |
| Has the game | "<console> already has this game" |
| [Cannot run it](#games-beyond-the-console) | "<console> can't run this game" |
| Does not answer, or failed | "The game couldn't be sent to <console>" |

A game that its player asked for already, from [All my games](#all-my-games), is taken from a console of the home without another question. The few games with files that cannot leave, such as a name that other systems refuse, stay: "This game can't be sent to another console".

### A game that another console sends

Nothing is received before the player says so. Home asks, in a T6 dialog: the cover, "<console> is sending you a game", the title, "It will take up <size> on this console.", "Decline" (focused, and what B does) and "Accept". Accepted, the game joins [Downloads](#downloads).

Anywhere else, a notice says "<console> is sending you a game", 6 s, and Home asks once it shows. Several games are asked about one after the other, one at most from each console: the last that it sent. The question closes when that console goes off, leaves or sends another game, or when the game comes another way, and is not kept when this console turns off. A console asks five times in ten minutes at most, until the player takes one of its games.

## Updates and add-ons of a game

T4 Stage, title "Updates and add-ons", body the title of the game, opened from the [page of the game](#game-page). Milestone: Developer mode and polish. An update or an add-on goes into its game, which keeps its tile, its saves and its play time ([ADR 0055](../adr/0055-updates-and-add-ons-of-imported-games.md)); [Import](#which-game-it-is-for) adds it.

- **Rows**, without icons, under "Previous version", focus on the first: "Go back to it", its value that version, when known, and "Delete it", its value the size this frees. All three are [hidden](navigation.md#within-a-screen) without a previous version, and while the game is open, [closing](navigation.md#end-of-a-game), changing, or [moving](#a-game-that-moves) now or next. The page then has nothing focusable.
- **List**, under "Added to the game": one line for each update or add-on, the oldest first, with its name, or "Update" or "Add-on" for a Nintendo 3DS game, and its version and the day it was added as value. No line is focusable. Past the rows, up and down scroll it by line, with a [ScrollIndicator](design-system.md#components).
- **Go back** asks first, in a T6 dialog: the art, "Go back to the previous version?", subtitle the title and the version, body "What was added last is taken out. Your save is kept, but one made since then may need it to open." With two profiles or more, the second sentence is "Every player's save is kept, but one made since then may need it to open." Buttons Cancel (focused), Go back. The dialog and the page close, and the page of the game shows. What was taken out can be imported again. No notice on success; on failure: notice "<title> couldn't go back to its previous version", 6 s.
- **Delete** asks first too: the art, "Delete the previous version?", subtitle the title, body "The game stays as it is, but you can't go back any more. This frees <size>." Buttons Cancel (focused), Delete. The dialog closes, and the page with it when it has nothing left to show. On failure: notice "The previous version of <title> couldn't be deleted", 6 s.
- **While a game changes**, it cannot be opened, as while a program is installed over the one it replaces.
- Hints: B Back, A Choose on a row.

## Profiles

T2 Grid of one row, status bar title "Profiles". Opened by [Home's profile button](experience.md#home). Milestone: Profiles, keyboard and touch. A profile holds one player's saves, favourites, play time and last played ([ADR 0029](../adr/0029-player-profiles.md)); it has no password.

- **Row**: one [ProfileTile](design-system.md#components) per profile, oldest first, an order that never changes, the current one marked; then the tile "Add a profile", [hidden](navigation.md#within-a-screen) at eight profiles or more. A fresh entry focuses the current profile. Left and right move, stopping at the ends.
- **A on a profile** makes it the current one and clears the stack to Home, its first slot focused: Home, the library and the games' pages then show that player's history. On the current profile, A only returns to Home, the same way, with an open game left suspended and first.
- **A change of profile takes effect once no game's unit is left**, never before, so an open or [closing](navigation.md#end-of-a-game) game always belongs to the current profile. Until then Profiles stays, and the chosen tile shows the [Spinner](design-system.md#components) after 1 s, as a [launch](experience.md#start-a-game) does. The player can go on meanwhile: a change that takes effect once Profiles is off the stack leaves the place on screen, and Home takes its fresh focus, except under what is about one of its games ([its page](#game-page) and what opens from it), where the focus stays on that game. A later choice of profile replaces one that waits; choosing the current profile only drops it.
- **With a game open**, A on another profile first opens a T6 dialog: the game's art, "Close <title>?", "To switch to <name>" with that profile's avatar, "Progress since the game's last save will be lost." (another text while a save has failed, [feedback.md](feedback.md#storage)), buttons Cancel (focused) and "Close and switch". "Close and switch" stops the game as [Close](experience.md#close-a-game) does and returns to Profiles, where the change waits for the game to end. When the stop fails, the change is dropped: the current profile and the place stay, the game suspended again, with the notice "<title> couldn't be closed" ([End of a game](navigation.md#end-of-a-game)).
- **Y**, the screen's one action, "Edit", opens the focused profile's [page](#profile-page). It does nothing on "Add a profile", and shows no hint there.
- **A on "Add a profile"** opens the [pictures](#pictures).
- An import continues across a change of profile: the games it copies are everyone's.

Hints: B Back, Y Edit, A Choose on a profile; B Back, A Open on "Add a profile". Back: B returns to Home with the profile button focused.

A change that the library cannot store leaves everything as it was, with a failure notice, 6 s: "The profile couldn't be added", "The profile couldn't be changed" or "The profile couldn't be deleted".

### Profile page

T3 List without tabs, status bar title "Profile", in two columns: on the left, the profile's name in title type, one line, then the rows; on the right, from x = W / 2 + `space5`, or further where the rows would have less than `rowColumn`, its avatar, `profileAvatar` wide, its top at `contentTop`. Rows are navigation entries with icons; focus starts on the first.

- **Name** `pencil-simple`, the name as its value, `caret-right`: opens [text entry](keyboard.md#text-entry) with the title "Name", the name shown as its starting text, one character at least and 16 at most. The text becomes the name; B, or the name as it was, changes nothing. A name the player wrote is never translated; a [default one](#pictures) follows the interface language. Two profiles may share a name.
- **Picture** `user`, `caret-right`: opens the [pictures](#pictures).
- **Show achievements** `eye`, a toggle, off at first ([ADR 0090](../adr/0090-achievements.md)). Turned off, it calls off a sign-in that waits for its answer. While it is off, nothing in the interface speaks of achievements to this profile, no account is offered and nothing is asked over the network. Milestone: Achievements, as the next three rows, which are [hidden](navigation.md#within-a-screen) while it is off.
- **All achievements** `trophy`, how many the profile unlocked as its value, `caret-right`: opens [Achievements](#achievements). B there returns to this row.
- **Sign in** `globe`, "RetroAchievements" as its value, `caret-right`: opens [text entry](keyboard.md#text-entry) for the name, "RetroAchievements username", then for the password, hidden, "RetroAchievements password". Under the row: "The achievements of your games come from RetroAchievements, which learns this console's internet address, its version, and which games are in its library." While the service answers, the row shows the [Spinner](design-system.md#components) and does nothing. The password is never kept. What went wrong is a [notice](feedback.md#achievements), and the name typed stays for the next try of this profile. When the service no longer takes the account, the row says "Sign in again", with the name of the account, which is typed already, and under it "RetroAchievements asks you to sign in again. What you unlock until then is kept, and sent afterwards."
- **Sign out** `x`, once there is an account, whose name is its value unless Sign in says it already: forgets the account on this console. What was unlocked stays with the profile, and shows again once the same account is back.
- **Keep my history** `clock-counter-clockwise`, a toggle, on at first ([ADR 0109](../adr/0109-each-session-of-a-profile.md)). Turned off, the console no longer keeps what the profile plays; what is kept stays, and the play time of each game goes on.
- **Erase history** `x`: opens [Erase a history](#erase-a-history).
- **Delete profile** `trash`: opens [Delete a profile](#delete-a-profile). [Hidden](navigation.md#within-a-screen) for the last profile, and for the current one while a game is starting, open or [closing](navigation.md#end-of-a-game).

Hints: B Back, A Choose. Back: B returns to Profiles with the profile focused.

### Pictures

T2 Grid, status bar title "Choose a picture": the avatars of [assets.md](assets.md#avatars) as [Avatar](design-system.md#components) discs without a caption (the name of the tab and the place in it are the accessible name).

- **Tabs** (L1, R1): one per collection, "Cubes", "People", "Cuddly", "Birds and cats", "Round animals", "Emoji", "Prints", always all shown. They stop at the ends. A change of tab focuses its first picture.
- **Grid**: columns and sizes follow the library's formula with `avatarTile` and `avatarGap`: at Standard, 9 columns on 16:10 and 10 on 16:9. The largest collections, 40 pictures, fit in view on 16:9 and scroll on 16:10 and at the larger interface sizes, by whole rows: the focused picture is always in full view, with a row of context on each side where there is one.
- **Loading**: a picture is read in the background, at the size it shows, and the tabs next to the one that shows are read ahead. Until a picture is read, its disc is plain.

Hints: B Back, A Choose.

- **From a profile's page**: the tab of the current picture opens, focus on that picture, which has the mark; the first picture of the first tab when the profile has none that this version knows. A applies the picture and returns to the page with Picture focused. B changes nothing.
- **From "Add a profile"**: focus starts on the first picture of the first tab and none has the mark, so a new profile always has the picture that its player chose. A creates the profile: the picture takes the mark, and once the library has stored the profile, text entry opens on its name, over Profiles with the new profile focused. Done names it; B, or the name as it was, keeps the default one, so no step requires typing. The current profile stays. Its default name is "Profile <n>", n being the lowest number from 1 that no profile's default name uses: the library keeps the number, and the shell writes the name in the interface language, so it follows a change of language ([ADR 0029](../adr/0029-player-profiles.md)). When the library cannot store the profile, the pictures stay, to try again. A player who left the pictures before the profile was stored gets no text entry. B adds nothing and returns to "Add a profile".

### Delete a profile

T6 Dialog over the profile's page: its avatar, "Delete <name>?", "Its saves and play history will be deleted. This can't be undone.", buttons Cancel (focused) and Delete, since nothing brings them back, unlike [Remove game](#remove-a-game). Delete closes the dialog and the page: Profiles shows, with focus on the next profile, otherwise the previous one, never on "Add a profile". When the profile was the current one, the oldest one left becomes the current one and takes the mark ([ADR 0029](../adr/0029-player-profiles.md)). Games stay on the console. No notice on success. B or Cancel returns to the page with "Delete profile" focused.

### Erase a history

T6 Dialog over the profile's page: "Erase <name>'s history?", buttons Cancel (focused) and Erase. Erase closes the dialog, with the page's focus on "Erase history". What goes is what the console and the applications of BathynomOS kept of each session; the play time of each game stays. No notice on success. B or Cancel returns to the page.

## Achievements

T3 List without tabs, status bar title "Achievements", with the number of games beside it. What a profile unlocked in all its games together, whatever the source: the page never tells one source from another. Opened by the [button of Home](experience.md#home), for the current profile, or from a [profile's page](#profile-page). Milestone: Achievements.

- **Rows**, on the left, in two columns of equal width: first "All games", with `trophy`, how many games are completed ("3 games completed") and the number of achievements unlocked; then each game that has achievements, the last played first, with its cover, its platform and "12 of 40". Each has a [ProgressBar](design-system.md#components) under its texts, and a completed game `trophy` before its count. Focus starts on "All games".
- **Beside them**, more about the focused row: the avatar or the cover, the number unlocked or the title, the share in heading type over a large bar, then the last four unlocks, or as many as fit, each with its picture, its title, its game on "All games", and its day. An unlock whose day nobody knows has none.
- **A on a game**, with the hint "Choose", opens its [achievements](#achievements-of-a-game). A does nothing on "All games", without a hint.
- **With nothing to list**, T4 Stage: `trophy`, "No achievements". For a profile with an account: "None of your games has achievements yet." For one without: "The achievements of all your games show here." and the button "Add an account", which opens the profile's page on Sign in.

On a [small screen](templates.md#small-screens), and where a column would be narrower than `rowColumn`, the rows alone, as wide as the page.

Back: B returns to the button of Home, or to the row of the profile's page.

### Achievements of a game

T3 List without tabs, in the place of the page that opened it: the [page of the game](#game-page), for the current profile, or [Achievements](#achievements). Status bar title "Achievements", with the title of the game and "4 of 8" beside it.

- **A row** for each achievement, in the order of its source: its picture, dimmed while it is locked, its title, what it asks for, on one line that may be cut, and on the right the day it was unlocked, or how far the player is ("7 of 12") when it is counted.
- **Beside them**, about the focused one: its picture, its title, all of what it asks for, and "Unlocked: 18 July 2026" or its count. On a small screen, only what it asks for, under the list.

An achievement does nothing, so the only hint is B Back. The titles and the texts are those of the source, in its language.

## Buttons of a game

T9 Controller. Status bar title: "Buttons". Opened from the [page of the game](#game-page). Milestone: Library and import. What the buttons of the player's controller do in one game ([ADR 0034](../adr/0034-button-layouts-of-games.md)).

The page starts from the controller in the player's hands, as the Switch, the PlayStation 5 and the Xbox do: the player presses a button they can see, and chooses what it does. The controller last used is [drawn](assets.md#drawings-of-controllers) in the middle, Xbox's for an unknown one, without the signs on its face buttons. A machine with a [sheet](../adr/0071-the-controls-a-machine-has.md) has the buttons that the sheet lists, and no other: back buttons on a Steam Deck, no L3 nor R3 without sticks. A button that has a word on it, as SELECT on an RG35XX, shows that word where the others show a glyph. Any other controller has the twelve of its drawing. When the player takes another controller that lacks the focused button, focus goes to the layout. The press that shows the other controller acts from there.

| Element | Text | Control | Description |
|---|---|---|---|
| Button layout, above the controller | Same as Settings (default) · Original layout · Matching labels · Custom, once the player has made one | Left and right | One line for the layout shown: "The choice of Buttons in games, in Settings." · "Each button is where the game's own controller had it." · "A is on the button marked A, when your controller has one." · "The buttons you chose for this game." |
| One callout for each button of the controller, on its side of the drawing and joined to it by a line. Left: select, L2, L1, L3. Right: start, R2, R1, the face buttons from the top one round to the bottom one, R3. A machine with a sheet has its own order, in which no two lines cross; back buttons are a group of their own | The [glyph](interaction.md#button-glyphs) of the button and what it does in the game, by the mark on the game's own controller: "A", "Start", "Cross"; "–" in `textTertiary` when it does nothing | A opens the list below | The glyph, then "on your controller is A in this game." or "on your controller does nothing in this game." |

The D-pad has a callout too, "Directions", which never takes focus: the directions of the game stay on the D-pad and the left stick. To build: the controls of the stylus of a game with a touch screen say so, instead of "–", and the stick that moves it has a callout ([engine input](../../protocols/engine-input.md#touch)). The four face buttons share one line and the ring around them. The focused button is lit on the drawing, and its line is white.

Up and down move along a side, left and right cross to the callout of the same rank on the other, or its last one; the directions do not count. Up from the first callout goes to the layout, and down from there to the first at the left, or at the right when the left has none. A side too long for its text, as on a Steam Deck with a larger interface size, scrolls by whole callouts with the focus, whichever side has it, and has a ScrollIndicator beside it.

**The list**, a T6 dialog as wide as `choiceWidth`: the glyph of the button, then "acts in this game as", and the buttons of the game's own console, each with the glyph of the one that does it now. It opens on what the button does now, marked "Current", or on the first. The focused row says what choosing it does: "Trades with", as the two buttons trade places so that every button of the console stays within reach, or "Taken from" when the button did nothing. A chooses, B changes nothing. The layout becomes Custom, made from the places on screen, in place of the Custom layout made before, if any.

**A back button** does nothing until the player chooses. Its list starts with "Nothing", and a choice takes nothing from the button that does the same: the row says "Also on" before its glyph. The choice leaves the layout as it is and holds under any of them.

The layout applies at once, to the paused game too, and is kept by game id in the settings file of the console. Custom is kept while another layout is chosen, and holds one place for each button, the same on every controller, while the others follow the marks of each. When the buttons an engine gives a console change, a Custom layout made before no longer fits and the game goes back to Same as Settings.

Hints: Y Reset, unless the layout is Same as Settings and no back button has a choice, which it goes back to; B Back; Adjust on the layout, A Choose on a button. Back: B returns to the page of the game with Buttons focused.

## Earlier saves

T3 List without tabs, status bar title "Earlier saves", in two columns as [a profile's page](#profile-page), with the cover of the game at the right. Opened from the [page of the game](#game-page). Milestone: Local sync. The saves of the current profile that another took the place of ([ADR 0046](../adr/0046-saves-and-profiles-across-consoles.md)), so that nothing chosen by mistake is lost.

Heading: the title of the game. Under it: "When you go on from another save, the one you had is kept here." One row per save, the last one replaced first: "This console", or the name of the one it comes from, and as its value when it was written and how long the game had been played.

A opens a T6 dialog with the art of the game, "Go on from this save?", what tells the save from the others as its subtitle, "The save that you have now is kept in Earlier saves.", Cancel (focused) and "Use this save". That save then takes the place of the one here, on the other devices of the player too, and the one it replaces becomes the first of the list; until it has, A does nothing. While the game is open or closing, the rows are [greyed](navigation.md#within-a-screen): A shows "Close <title> first", or "<title> is closing". When the save cannot be put back, the notice is "The save of <title> couldn't be changed", and nothing changed.

Hints: B Back, A Choose. Back: B returns to the page of the game with Earlier saves focused.

## Album

The pictures that the player took in their games ([ADR 0086](../adr/0086-pictures-and-clips-of-games.md)). Milestone: Album. The files in `/var/lib/bathynomos/album/` are the album, one for the console: removing a game or a profile removes no picture. Clips, with the tabs "All", "Pictures" and "Clips", are to build.

### Taking a picture

| With | How |
|---|---|
| The capture button of the controller, or Print on a keyboard | Released before 500 ms. Held longer, it does nothing yet |
| Any controller | R1 while HOME is held, before quick access opens. That HOME is used up: neither quick access nor Home follows |
| Quick access over a game | "Take a picture". The menu stays open |

The picture is of the game alone, without quick access nor notices. The game goes on, and a [notice](feedback.md#pictures) answers. Over anything else than a game in front, an application among them, these do nothing.

### The page

T2 Grid of [CaptureTiles](design-system.md#components), the newest first, opened by the round button "Album" of [Home](experience.md#home). Beside the title "Album", the number of pictures and their size: "34 items · 412 MB". The title of the game of the focused picture is at the bottom left as in the [library](experience.md#library), with its day and time in `textTertiary`. The title is that of the library while the game is there, else the one written in the file.

- **Read each time it opens.** The page follows a picture taken or deleted meanwhile, with the focus on the same picture, or on the next one, or else on the last. Reading that lasts shows a [Spinner](templates.md#states).
- **Buttons.** A opens the picture. ≡ opens its options. L2 and R2 go up and down by as many rows as show. Y, whose glyph and "Select" are at the right of the title's line, starts a selection. B goes back to Home.
- **Selection.** The title reads "3 selected". A picks the focused picture or puts it back; ≡ opens the options of those picked, and does nothing while none is; B or Y ends the selection.
- **Empty.** T4, icon `images`, "No pictures yet", "While you play, press the capture button of the controller, press R1 while holding HOME, or hold HOME and choose “Take a picture”."
- **Unreadable.** T4, "The album can't be read", with "Try again".

### A picture

T12 Player: the picture fills the screen with its shape kept, on `bgBase`. Left and right, and L1 and R1, show the one before and the next. The title of the game, the day and time and the hints show for 4 s when it opens; up, down or A bring them back, and A sends them away. ≡ opens the options, B goes back to the grid, with the focus on the picture last shown. After a deletion the next one shows, and the page comes back with the last one. A file that cannot be read says "This picture can't be opened".

### Options of pictures

T5 Panel from the left, over the page or a picture. Header: the title of the game with the day and time, or "3 pictures".

| Row | Icon | Action |
|---|---|---|
| "Copy to a USB drive" | `usb` | [Below](#copy-to-a-usb-drive). Greyed without a drive, with "Connect a USB drive to copy pictures", and during another [write](navigation.md#system-events), with its notice. While pictures are copied its value is "Copying…", and A shows how far the copy is |
| "Delete" | `trash` | T6 Dialog "Delete this picture?", "It can't be recovered.", or "Delete 3 pictures?", "They can't be recovered."; buttons "Cancel" (focused) and "Delete" |

### Copy to a USB drive

With several drives, a T6 Dialog "Choose a drive" lists them by name and size. The copy itself is that of [feedback.md](feedback.md#copies-to-a-usb-drive), and counts as a [write in progress](navigation.md#system-events). Its T6 Dialog has the title "Copying 3 pictures", a ProgressBar, "Keep the drive connected." and the button "Stop". B closes it and the copy goes on, as an import does. What was copied before an end that is not a success stays on the drive.

| End | Title | Body |
|---|---|---|
| Done | "3 pictures copied" | |
| Stopped | "Copy stopped" | "The pictures already copied are on the drive." |
| Busy | "The drive is in use" | "Wait a moment, then try again." |
| Not writable | "The drive can't be written to" | "It may be locked, or of a kind that the console can't write to." |
| No room | "Not enough space on the drive" | |
| Pulled out | "The drive was removed" | "The pictures are still in the album. Connect the drive again to copy the rest." |
| Any other | "The pictures couldn't be copied" | "They are still in the album." |

Every end but the removal adds "You can remove the drive.", or, when it could not be mounted read-only again, "The drive is still in use: turn the console off before you remove it.".

## Add

T4 Stage. Milestone: Developer mode and polish. Every place a game can come from, in one list ([ADR 0051](../adr/0051-one-place-to-add-games-and-apps.md)). A row shows once something is behind it, so the page grows with the milestones.

Entry point: Home > Add (system row). Title "Add", body "Choose where your games and apps come from." Focus is on Downloads while something comes to the console, unless a drive holds new games and none is being copied from, otherwise on "USB drive", then on the row that opened the page above it.

| Row | Shown | Value | Opens |
|---|---|---|---|
| Downloads, icon `download-simple` `caret-right` | Always | The share that is done of all that comes ("42 %"); nothing when nothing does | [Downloads](#downloads) |
| USB drive, icon `usb` `caret-right` | Always | "<n> new games" once the drives are read, those that cannot be read aside, "<n> to install" when they hold no new game but [recipes](#recipes-on-a-drive) of programs that the console lacks, "<n> catalogues to add" when they hold neither, otherwise "No new games"; nothing without a readable drive, nor while a copy runs | [Import](#import), in the state the drives lead to |
| All my games, icon `devices` `caret-right` | Once the console keeps a list of [the devices of its home](#my-devices) | "<n> games" | [All my games](#all-my-games) |
| BathynomOS apps, icon `squares-four` `caret-right` | While the list of [BathynomOS's own apps](../adr/0052-bathynomos-own-apps.md) holds one | None | [BathynomOS apps](#bathynomos-apps) |
| Catalogues, icon `books` `caret-right` | Always | None | [Catalogues](#catalogues) |

In a control group narrower than `buttonStackWidth` the rows have no icon. Hints: B Back, A Choose. When the row BathynomOS apps goes while the page shows, the focus on it moves to USB drive.

## All my games

Milestone: Local sync ([ADR 0070](../adr/0070-one-home-of-paired-devices.md)). The games that the other devices of the home have and this console does not, whether those devices are on or not: the console keeps the list, with the covers. Title "All my games", with "<n> games" at the right.

Three tabs, on L1 and R1:

| Tab | Shows |
|---|---|
| Selection | T10 Browse: the rows "Continue" (what the player started on another console, the last one first), "Never played" and "Recently added" (the last added to a console first), of twelve games at most. The last tile of a row, "See all", opens the tab All with the order and the filter of the row |
| All | T2 Grid: every game, by name |
| Available now | The same grid, with the games of the devices that are on |

- **The order, the filters and the search** are those of the library, in its panel ([Sort and filter](#sort-and-filter)), over both grids: Y opens it, on its first row, "Search", which asks for a part of a name in the text entry. "Recently added" is one more order, and "Device" one more filter, with one row per device that has a game. The order is by name at first: nothing was played here. They last until the page closes.
- **The facts of the focused game** are on the line under its name in Selection, and after its name on the line of the hints in a grid: in Selection "Started on <console>, <n> days ago", its play time, then where it is when that is off; elsewhere "On <console>", or "On <console>, which is off"; then its size. The first reason below that applies takes their place.

| The game | Its tile | Facts | A |
|---|---|---|---|
| Is on a device that is on | Nothing | As above | Download: it joins [Downloads](#downloads), and the page stays |
| Is only on devices that are off | `power`, as a mark at the top right | "On <console>, which is off" | Ask for it: the same, and it comes once one of them is on |
| Is on its way | `download-simple`, at the top left, and a bar with what was received | Its state | Show: opens Downloads on it |
| Cannot run here ([ADR 0048](../adr/0048-what-a-machine-can-run.md)) | `warning-circle`, at the top left | "Can't run on this console" or "Needs a system update" | Details, which opens its page: it cannot be asked for |

- **Versions.** The same game with other discs or updates is one tile, whose A is "Choose a version". It opens a T6 Dialog, "Which version do you want?", with the cover, and one choice per version: the console that has it, or "<console>, which is off", then "Added: <day> · <size>". A asks for the focused one.
- **The page of a game** ([T11](templates.md#t11-item)), on ≡, has its cover, its name, its state when it comes or the reason when it cannot run here, when and where it was last played, where it is, its original platform and its size. Its one button does what A does on the tile. A game that cannot run here has none.
- **Nothing to show** is a T4 Stage in place of the content:

| State | Icon | Title | Body | Button |
|---|---|---|---|---|
| No other device | `devices` | "No other console yet" | "Add another console of yours to download its games here." | My devices, which opens [the page](#my-devices) |
| No game that is not here | `game-controller` | "Nothing to download" | "The games that your other devices have and this console doesn't show here." | None |
| None is on, on Available now | `power` | "No console is on" | "The games of your other consoles show here while they are on." | None |

A game that arrives leaves the page and joins the library, and the notice "<title> was added" tells it.

## BathynomOS apps

T4 Stage. Milestone: Developer mode and polish. The apps that BathynomOS makes for the console, from their signed list ([ADR 0052](../adr/0052-bathynomos-own-apps.md)).

Title "BathynomOS apps", body "Made by BathynomOS. They are downloaded when you install them; you can also bring them on a USB drive.", or "Made by BathynomOS. Connect the console to a network, then open this page again to see them." while the console has the list and none of its recipes. Control group: one row per app, as the [recipes on a drive](#recipes-on-a-drive) have theirs, in the order of the list. A on it opens [its page](#the-page-of-a-recipe).

The list shows at once what the console has, without a network. When it has one, or once it does, the page looks for a newer list and for the recipes that the console lacks. They take the place of what is on screen, with the focus on the same app; nothing tells of a look that fails. A drive that is read can bring a newer list too. An app whose recipe the console lacks is left out. If a newer list has no app, the page closes and Add shows. An import that ends meanwhile gives its notice, as when Import is closed.

Hints: B Back, A Choose.

## Catalogues

T4 Stage. Milestone: Developer mode and polish. The lists of games and apps that the player added, which other people publish ([ADR 0053](../adr/0053-catalogues-for-every-player.md)). BathynomOS ships, names and suggests none.

Title "Catalogues", body "Lists of games and apps that other people publish. BathynomOS doesn't check what they offer." Control group: one row per catalogue, in the order of their names: icon `books`, its name, or its address until its server has answered, a value and `caret-right`; then one row per catalogue whose [address is on a connected drive](#recipes-on-a-drive) and that the console lacks: icon `usb`, its address, the value "On the USB drive" and `caret-right`; then "Add a catalogue", icon `plus`. The value is "<n> games and apps" or, for one added without a network whose server has given nothing yet, "Waiting for a network" without one, nothing while the server is asked, then "No answer", "Not found", "Couldn't be downloaded" when the console is at fault, "Needs a system update", or "Not shown" when it passes itself off as BathynomOS's. Player engines are neither listed nor counted: [Add an engine](#add-an-engine) shows them, in developer mode. The servers that never answered are asked when the page opens, and when a network comes while it shows.

With a network, opening the list asks the servers that have never answered. The focus is on the first row, or on the catalogue chosen on the page of a drive.

- **A catalogue's row** opens [its page](#the-page-of-a-catalogue).
- **The row of one on a drive** looks for it ([Adding a catalogue](#adding-a-catalogue)). Without a network it can be added by its address alone.
- **Add a catalogue** opens the [text entry](keyboard.md#text-entry) for its address: title "Address of the catalogue", kind Address, printable ASCII without the space, 1 to 100 characters, empty at first. Its text is looked for ([Adding a catalogue](#adding-a-catalogue)).

Hints: B Back, A Choose.

### Adding a catalogue

T6 Dialogs over Catalogues. `https://` is not needed, and an address with another scheme is no catalogue.

| State | Title | Body | Buttons |
|---|---|---|---|
| Its server is asked | "Looking for the catalogue" | A [Spinner](design-system.md#components) | Cancel (focused) |
| It answered | "Add this catalogue?", then its name | "<address>" or, when that leads to another server, "<address>, which leads to <server>", in caption type; then "BathynomOS doesn't check what it offers, but keeps it apart from the rest of the console." | Cancel (focused), Add |
| It is on a drive, and the console has no network | "Add this catalogue?" | The same, without its name | Cancel (focused), Add |
| The console has it already | None: its page opens | | |
| No catalogue is there, or what is there cannot be read | "No catalogue found" | "Nothing at <address> is a catalogue. Check the address." | Try again (focused), Cancel |
| The console fails to download it | "No catalogue found" | "The console couldn't download the catalogue of <address>." | Try again (focused), Cancel |
| It has the name or the number of BathynomOS's own list | "This catalogue can't be added" | "It passes itself off as BathynomOS's." | Cancel (focused) |
| It is made for a later version of BathynomOS | "This catalogue can't be added" | "It needs a newer BathynomOS." | Cancel (focused) |
| Its server does not answer | "No catalogue found" | "The server of <address> doesn't answer." | Try again (focused), Cancel |
| The console has no network | "No catalogue found" | "The console isn't connected to a network." | Try again (focused), Cancel |

- **Try again** opens the text entry with the address just typed.
- **Add** closes the dialog with the focus on the new catalogue's row. Its order by name can put it anywhere in the list.
- Cancel, B, HOME and sleep end the look, and nothing of it is kept.
- When the console cannot keep the catalogue added, its row goes and a notice says "The catalogue couldn't be added".

### The page of a catalogue

T4 Stage. Title: its name. Body: "From <address>. Not checked by BathynomOS." For one added without a network whose server has given nothing yet: "<address> has not answered yet. Connect the console to a network, then open this page again." without one, "<address> has not answered yet." while the server is asked, then "The server of <address> doesn't answer.", "Nothing at <address> is a catalogue.", "The console couldn't download the catalogue of <address>.", "<address> needs a newer BathynomOS." or "<address> passes itself off as BathynomOS's: what it offers isn't shown." Control group: one row per game or app, in the order of the catalogue: icon `game-controller` or `squares-four`, its title, a value and `caret-right`; then "Remove catalogue", icon `trash`. The value is "Being added" while it is in the [downloads](#downloads), "Already on the console", "Update" when the console has an older version that came from this catalogue, otherwise "Game" or "App". The index of a catalogue has no covers: an icon stands for them.

The page shows at once what the catalogue offered the last time. With a network, opening it asks the server again; a newer index takes the place of what is on screen, with the focus on the same program, and nothing tells of a server that does not answer when the console knows what it offered before.

- **A program's row** opens [the page of its recipe](#the-page-of-a-recipe), which the console downloads the first time: a [Spinner](design-system.md#components) takes the place of the row's value, and A does nothing meanwhile. When it does not come, a notice says why: "The catalogue doesn't answer", or "The catalogue doesn't give this one" for a file that is missing or is not the one of the index, "Couldn't be downloaded" when the console is at fault, or "Needs a system update".
- **Remove catalogue** opens a T6 dialog: "Remove “<name>”?", "What you installed from it stays on the console, without updates.", then "What is still being added from it won't be." when the [downloads](#downloads) has some of it, buttons Cancel (focused), Remove. These transfers go, with what they received. Both the dialog and the page close; focus follows [stable focus](navigation.md#navigation-stack).

Hints: B Back, A Choose.

## Downloads

T3 List, in two columns; T4 Stage while empty. Milestone: Developer mode and polish. What comes to the console, from a drive or over a network, what waits, and what came ([ADR 0051](../adr/0051-one-place-to-add-games-and-apps.md#the-page-of-the-downloads)). An import of several games is one entry.

Entry points: Home > Add > Downloads, the tile of a game that comes on [home](experience.md#home), and [quick access](experience.md#quick-access). Title "Downloads", and after it on the same baseline, in label type, `textTertiary`, "212 GB free": what the downloads leave free on the console, those that lack room aside, read every minute and when something comes or goes. Focus is on the download whose tile was pressed, otherwise on the first entry.

**Left column, the list.** Four groups, each under its name in caption type, `textTertiary`; one without an entry does not show:

| Group | Entries |
|---|---|
| "Needs you" | What failed or needs the player |
| "In progress" | What copies or is installed, the import first |
| "Up next" | What waits or is paused, in the order of their turns |
| "Finished" | The last ten games and apps added to the library, but for those that the other groups have, the last one first |

A row has the cover (`rowArt`), the title ("<n> games" for an import of several) with the percentage at the right, and a line in caption type. Once something of it came, a ProgressBar `sliderTrack` high closes it, in `textDisabled` while the player paused it. The line:

| State | Line |
|---|---|
| Copies over a network | "48 MB/s · About 6 min"; "Downloading" while the speed is not known |
| Copies from a drive | "Copying · About 2 min" |
| For its turn, for its origin, paused | "Waiting", "Waiting for the network" or "Paused", then its size: "Waiting · 12.1 GB" |
| Installing | "Installing", over a bar without a share |
| Needs the player, failed | The reason, in `warning` ([below](#a-download)) |
| Finished | The day it came, then its size: "Yesterday · 940 MB" |

Where both parts of a line do not fit, the first one shows alone.

**Right column, the focused entry**, from the top: its cover (`libraryTile`) with its title and its origin ("USB drive “<label>”" for a drive); the percentage in heading type with the time left at the right, over a ProgressBar; while it copies, its speed, "Last minute", and the graph of its speed ([SpeedGraph](design-system.md#components)); then the rows "Downloaded" ("Copied" from a drive), "28.4 GB of 45.8 GB", and "Size on the console" when that differs. Where the interface is large, the cover is half as wide, and the graph takes the height that is left, or goes. What copies from a drive says under its bar "Keep the USB drive connected until the end." A finished one keeps its cover, its title and its size. On a [small screen](templates.md#small-screens) the list is alone: under it, in label type, `textSecondary`, is what the focused entry [needs from the player](#a-download), and [the options](#a-download) have its origin and its size.

**A** does the likeliest thing at once, and its hint says which: Pause, Resume, Continue, Try again, Free up space or Do this one first, or Options where none applies. On the import it opens Import's Copy, where it is stopped, and on a finished entry it plays, as on home, which then shows that game focused. **≡** opens [the options](#a-download) of a download. Hints: ≡ Options, B Back, then A. B returns to what opened the page.

**Empty** (nothing comes, and the console has no title): icon `download-simple`, title "No downloads", body "The games you add show here, with their progress.", button "Add games", which opens Add.

The list follows what happens. The focus stays on its entry when it changes group; when it ends, the focus goes to the next one, otherwise to the previous one, and to a finished one only when nothing else is left.

### A download

What comes over a network, from a recipe or from [another device](#all-my-games), or a game that [needs its questions answered](#a-game-that-asks-questions). Its states, and what its options hold beside Remove:

| State | Text | Options |
|---|---|---|
| For its turn | "Waiting" | Do this one first, when another over the same carrier comes before it; not for a new version of a program that is open, which waits for its end |
| For its origin | "Waiting for the network"; for a console that is off, "Waiting for <console>"; for a drive, "Needs its USB drive" in `warning` | — |
| Copying | "Downloading", or "Copying" from a drive | Pause (for a server it can go on from) |
| Paused | "Paused" | Resume |
| Installing | "Installing" | — |
| Needs the player | "Needs other files", "Needs its USB drive", or "Needs the games drive" for [one that keeps games](../adr/0057-games-on-a-second-drive.md) | Continue |
| Failed | "Damaged file", "Not enough space", "Needs a system update", "The drive can't be read", "Couldn't be downloaded", "A newer version is needed", "No longer offered", "No console has it any more", "Engine conflict" or "Couldn't be prepared" | Try again, after Free up space when it lacked room |

- **A way out.** In the right column, what needs the player or failed shows its reason beside a `warning` icon, then a sentence that says what to do: "Remove a game you no longer play: it goes on by itself.", "Connect the drive again: it goes on by itself.", and so on, with "Free space", that of the place where it goes, under the sizes when it lacked room.
- **Options.** ≡ opens a T5 Panel from the left, under the cover, the title, the origin and the size, and closes it: Free up space `hard-drive`, Resume and Continue `play`, Try again `arrow-clockwise`, Pause `pause`, Do this one first `arrow-fat-line-up`, then, with several downloads, Pause all `pause` and Resume all `play`, and Remove `trash`. Focus is on the first one. An action closes the panel; an entry that no longer applies leaves it, by stable focus. The panel closes when its download ends.
- **Do this one first** gives it the turn: the one that was copying over the network waits behind it, and goes on from where it was. What cannot be paused keeps its turn, and the download comes next.
- **Free up space** opens Settings > Storage on "Games on the console", or on the drive where the download goes. What lacked room goes on by itself once enough was removed for it, games or saves.
- **Continue** on a download that needs other files opens [the page of its recipe](#the-page-of-a-recipe) when a connected drive has it, or when it came over the network: the console keeps it with the transfer. One that needs its drive, or waits for it, goes on by itself once the drive is back, or another with the same recipe file and the files chosen from it. A program asked for again with other files goes on from what was downloaded for the same recipe. Removing a program from the console removes its download too.
- **Network.** A download waits while the console has no network, and goes on from where it was once it has one. When its server does not answer, it asks again after 10 s, 1, 5 and 15 min, and fails if nothing came in between. One that starts, or goes on, with a drive that has the same recipe file and all that it downloads takes them from the drive, without a network; it downloads them if the drive goes or gives a damaged one.
- **Remove** takes the download off the list at once while nothing was received. Otherwise it asks first, in a T6 dialog: "Stop adding <title>?", "What was already copied is deleted.", buttons Cancel (focused), Remove.
- **Room.** What does not fit, with what the others and a running import have still to write, is refused where it is asked, with the text of [Import](#import)'s Choose.
- **Notices**, Info with the `download-simple` icon, 6 s, none while the page is on screen: "<title> was added". The two that need the player are Warnings: "<title> needs you to continue" and "<title> couldn't be added", except for a game that no console has any more: one may list it again, and the page tells it. A start, a pause or a wait for the network gives none.
- **Power.** Only a copy from a drive and [a game that moves](#a-game-that-moves) are a [write in progress](navigation.md#system-events). A download is interrupted by a sleep, a restart or a power off, and goes on afterwards.

### A game that moves

A game that goes to another place ([ADR 0057](../adr/0057-games-on-a-second-drive.md)) is on the same page, asked for on its [page](#game-page). It differs from a download in this:

- In place of its origin, it says where it goes: "Move to <drive>" or "Move to this console".
- Its state is "Moving" during the copy, "Moving · About 2 min" in its row. The right column has the row "Copied", or "Size" before anything was, and no sentence about the USB drive.
- It is never paused. While one of the two drives is not connected, it reads "Needs the games drive", and it starts again by itself once the drive is back. A failure without a reason of its own reads "Couldn't be moved", with "The game stayed where it was. Try again."
- In place of Remove, its options have "Stop moving" `x`. The dialog asks "Stop moving <title>?", with the body "It stays where it is.", buttons Cancel (focused), Stop.
- The game cannot be opened during the copy: a notice says "<title> is being moved", as it does when the move is asked. A move waits, in its turn, for the game to be closed.
- The end is told by "<title> was moved" (Info), on the page too, since a move leaves the day the game came, which orders the finished ones, or by "<title> couldn't be moved" (Warning). A game that does not fit where it would go is refused at once: "Not enough space to move <title>" (Info).
- Forgetting a drive removes the moves to it and from it. Ejecting it during one shows the notice "Wait until the move finishes", as the power key does during this [write in progress](navigation.md#system-events).

### A game that asks questions

A game whose installer cannot do without the player leaves its import and joins the downloads ([ADR 0056](../adr/0056-a-pointer-moved-by-the-controller.md)). Its entry and its options are those of a download, its origin the drive it came from, with these states:

| State | Text | Options |
|---|---|---|
| It waits for an answer | "Asks questions" | Answer, Remove |
| It failed without a window | "Couldn't be installed" | Open, Remove |
| It lacked room | "Not enough space", then "Asks questions" once there is enough | Free up space, Answer, Remove |
| Any of these, without its drive | "Needs its USB drive" | Remove |
| It does not go with the game that it is for, or that game is gone | "Doesn't go with its game" | Remove |
| It starts, before its first window | "Opening", over a bar without a share | None: A does nothing |
| It is open, behind home; among those that need the player | "Paused" | Resume |
| It goes on without a window, or it has ended and its game is being kept | "Installing" | None: A does nothing |

What to do, beside the reason: "Choose “Answer”: the console shows its questions.", "Choose “Open” to see what it has to say.", "It is for another game, or another version of it.", and "It waits where you left it."

- **Answer and Open** ask first, in a T6 dialog: "Install <title>?", "The left stick moves a pointer. Hold HOME for a keyboard.", then a line with the buttons that act on the pointer, each after its glyph: the confirm button "Click", the left face button "Right click". With a game open, it adds "The open game closes. Progress since its last save will be lost."; with an app open, "The open app closes first."; after a save that failed, what is lost instead; with another installation open, "The installation under way stops first." The title keeps to one line on a narrow screen. Buttons Cancel (focused), Install.
- **Not while the game moves.** The installer of an update or add-on whose game [moves](#a-game-that-moves) does not open; the notice says that the game is being moved.
- **Opening.** The page stays, with the state "Opening". The window comes to the front once it shows, unless the player has left the page: it is then paused behind home, with the notice "<title> needs you to continue".
- **While it is open** it is in front as a game is. HOME goes home and pauses it, and "Resume" goes back to it. [Quick access](experience.md#quick-access) names it, has the keyboard, and "Stop installing" in place of "Close game", from the state "Opening" on, which asks: "Stop installing <title>?", "The game won't be installed. Its questions can be answered again later." The same dialog, with its own button, opens before another game starts in its place.
- **Between two windows,** a second after the last one closed, home shows, and the next window comes to the front by itself, unless the player pressed a button meanwhile: it is then paused behind home, with the same notice as above.
- **At its end** the game joins the library, [where new games go](#games-drives) when it was opened, with the notice "<title> was added". Closed, by the player or by itself, its entry goes back to what it was; when it ended well without a game to keep, it becomes "Couldn't be installed". Without the USB drive it closes at once, with the notice "USB drive removed"; without the drive for games where it goes, with "<title> was closed because its drive was removed".
- **Power.** The console does not go to sleep by itself while the installation is open, unless it waits behind home. It is not a write in progress: a sleep that the player asks for pauses it, a restart or a power off closes it.

## Import

T4 Stage for the steps, notice for drive events. Milestone: Library and import. The drive is mounted read-only by udisks2; the import never writes to it. Three steps (Choose, Copy, Done) carry the step indicator.

Entry points: Home > Add > USB drive, a copy from a drive in [Downloads](#downloads), Settings > Games > Import games, and first boot's "Import <n> games". Each opens the state the drives lead to: the copy while one runs; otherwise, with a drive mounted, Reading, which the result of the scan replaces at once when it has ended (Choose when games were found), or Several drives; with no drive, No drive.

### Drive events (notice layer)

| Event | Text | Duration |
|---|---|---|
| Drive inserted, games found | "USB drive connected · <n> games to import" ("· no new games" when all are on the console) | 6 s |
| Drive inserted, no new game but [recipes](#recipes-on-a-drive) of programs that the console lacks | "USB drive connected · <title>", "USB drive connected · <n> to install" for several | 6 s |
| Drive inserted, neither of these but addresses of [catalogues](#catalogues) that the console lacks | "USB drive connected · <n> catalogues to add" | 6 s |
| Drive inserted, nothing importable and no update; not shown over an app that [reads the drives](../adr/0041-recipes.md#the-drives-an-app-reads) | "USB drive connected · no games found" | 6 s |
| Drive inserted, update newer than the running version found | "Version <v> is on the USB drive, ready to install from Settings > System" ([update](lifecycle.md#update)) | 6 s |
| Drive inserted, update that its signature does not match | "The update on this USB drive is damaged" (Warning class, `warning` icon) | 6 s |
| The drive of a running copy removed, Import off the stack | "USB drive removed · <n> of <total> games imported" | 6 s |
| Copy finished, Import off the stack | "<n> games imported" (followed by "· <k> not imported" when some failed) | 6 s |

All but the damaged update are Info notices with the `download-simple` icon ([feedback.md](feedback.md#notice-rules)). Outside Import, whatever is on screen, a drive opens nothing: it shows its notice, and the player goes to Home > Add or Settings; the last step of the [first boot](lifecycle.md#first-boot) shows a button in place of the notice of a drive with new games. On Import's No drive, a drive that mounts replaces the state with Reading, or Several drives when more than one is mounted, without a notice. A drive holding games and an update shows two notices. The scan starts when the drive is mounted, so the count is known when the notice shows; unreadable drives are [feedback.md](feedback.md#usb-drives)'s. During a game these follow the notice rules of feedback.md.

### States

The states "No drive", "Unreadable drive" and "Nothing found" are empty states: the `download-simple` icon (`emptyStateIcon`, `textSecondary`) above the title. "Drive removed" and "Storage full" are failures and show the icon of their subject in the same place: `usb` and `hard-drive`.

| State | Title | Body | Control group | Hints |
|---|---|---|---|---|
| No drive | "Import games" | "Copy your games onto a USB drive, then plug it into the console." | Button "How to prepare the drive" | B Back, A Open |
| Reading | "Reading the USB drive" | "Keep the USB drive connected." | Progress bar, "<n> files checked" | B Back |
| Unreadable drive | "This USB drive can't be read" | "Prepare it on a computer as described in the help, then copy your games again." | Button "How to prepare the drive" | B Back, A Open |
| Nothing found | "No games found" | "BathynomOS looks for games anywhere on the drive." | Button "How to prepare the drive" | B Back, A Open |
| Several drives | "Choose a USB drive" | "Several USB drives are connected." | One row per drive: the `usb` icon, its label (or "USB drive" without one), value its size | B Back, A Choose |
| Choose (step 1) | "<n> new games" (or "No new games") | "On the USB drive “<label>”. Choose the games to import." ("Choose the games to import from the USB drive." without a label) then "Free space after import: <size>", where new games go; what goes into a game counts at the place of that game, except a folder, whose size only the import knows once the unchanged files are shared | Button "Import <k> games · <size>" (focused; with no new game on the drive, the first recipe or catalogue under the games is), then section "On the drive": one row per game, its cover at the start (`rowArt`, cropped square, radius `radiusSmall`; a game without a cover gets the plain tile of [GameTile](design-system.md#components), without the title the row already shows), then the title, size and a toggle right; games already on the console last, toggle off, value "Already on the console". A new game [beyond the console](#games-beyond-the-console) has its toggle off too, value "Can't run on this console", and can still be included. A on a game row includes or excludes it. While the selection does not fit, the body adds, in `warning` with the `warning` icon, "Not enough space: <size> needed, <size> free. Exclude some games, or remove others to make room." (without ", or remove others to make room" when the row below does not show), the button is greyed ([Unavailable elements](navigation.md#within-a-screen): A on it shows the notice "Not enough space for these games") and a row "Manage storage" `caret-right` follows it, unless the place the games go to holds none ([Unavailable elements](navigation.md#within-a-screen)); the button is enabled, and the row goes, once the selection fits. With no game selected the button reads "Import games" and is greyed too, with the reason line "No game is included" and the notice "Include a game to import it" | B Back, A Import <k> games, Choose on Manage storage or a recipe, or Include / Exclude on a game row |
| Copy (step 2) | "Importing games" | "Keep the USB drive connected until the end. You can go back home and play while games are copied." ("Keep both drives connected until the end. …" when the games go to a [drive](#games-drives)) | The game being copied: its cover (`panelArt`, or a plain tile as in Choose), then its title (heading) and "Game <i> of <k>" beside it; progress bar for the whole import, then one line: "<percent> % · <size> of <size>" at the start and, after 5 s of copying, "About <duration>" at the end, from the measured rate (for example "42 % · 540 MB of 1.3 GB", "About 2 min"); button "Stop importing" | B Back, A Stop importing |
| Done (step 3) | "<n> games imported" (or "No games imported") | "They are at the front of home. You can unplug the USB drive." ("It is at the front of home. …" with one, "You can unplug the USB drive." with none; "Keep the USB drive connected for the games that wait for you." when any does) | Button "OK" (focused); row "Waiting for you in Downloads" with "<n> games" when any [asks questions](#a-game-that-asks-questions); row "Already on the console" with "<n> games" when any; section "Not imported": one row per file, its file name left (ellipsis in the middle), the reason right; no row is focusable, and a list longer than the screen scrolls ([Read-only lists](navigation.md#within-a-screen)) | B OK; L2 R2 Page when the list is longer than the screen |
| Drive removed | "The USB drive was removed" | "<n> of <k> games were imported. Plug the drive back in to import the rest." | Button "OK" | B OK |
| Storage full | "Storage is full" ("The drive for games is full" when the games go to [one](#games-drives)) | "<n> of <k> games were imported.", then "Remove games to make room." when the row shows | Row "Manage storage" `caret-right` (focused; [hidden](navigation.md#within-a-screen) when the place the games go to holds none), then button "OK" | B OK, A Choose on the row |

- **Titles** of raw files are cleaned file names (experience.md rule) until the library knows better; a `.bathynomos` package gives its own title and art. Other games take as cover a PNG or JPEG image with the same name next to them, and otherwise get the plain tile ([ADR 0021](../adr/0021-game-visuals.md)).
- **Already on the console**: before copying, a candidate whose name and size match a game imported earlier is marked "Already on the console" (unverified heuristic, [ADR 0018](../adr/0018-game-library.md)); during the copy the game id (SHA-256) decides. A game found identical after copying is discarded and counted in "Already on the console", not as a failure. Two identical files on one drive are listed once.
- **Copy**: one game at a time, written to a temporary file, verified, then moved into the library; the game appears in the library and on home as soon as it is moved, with its art. A game never appears half-copied.
- **Installers**: the installer of a Windows game is a game like any other in the list, by the name of its file without the words that say it installs, and its size is that of its files. It is run, unattended and without a window, where another game would be copied, with the same progress bar, and the game takes the name its installer gives it ([ADR 0054](../adr/0054-installers-of-windows-games.md)). One that stays blocked, or that fails, joins the [downloads](#downloads), where the player [answers its questions](#a-game-that-asks-questions), and the import goes on.
- **Updates and add-ons** of a Windows game on the console go into it: their rows say so, and the player can correct them ([Which game it is for](#which-game-it-is-for)). They are imported after the new games, in the order of their names. Those of a Nintendo 3DS game say which game they are for: updates come before add-ons, the oldest first.
- **Reasons** for "Not imported", the only place where a file name is shown (exception to [review-checklist](review-checklist.md) item 27: the player must find the file on the drive):

| Cause | Reason text |
|---|---|
| Package fails its integrity check, or file truncated | "Damaged file" |
| Package made by a newer BathynomOS | "Needs a system update" |
| [Recipe](../../protocols/recipe.md) whose programs are for the processor of another console | "Can't run on this console" |
| Not recognised as a game | "Not a recognised game" |
| Nintendo 3DS game its console's keys still protect | "Encrypted game" |
| Installer of a Windows game that leaves no game | "Couldn't be installed" |
| Read error on the drive | "Couldn't be read" |
| Storage filled during the copy | "Not enough space" |
| The console's storage cannot be written | "Couldn't be copied" |
| Update or add-on that does not go with its game | "Doesn't go with <title>", or "Its game isn't on the console" when it was removed meanwhile |
| Update or add-on of a Nintendo 3DS game that is not on the console | "<title> isn't on the console", the name of the missing game |
| Update or add-on of a Nintendo 3DS game that has a newer version of it | "The console has a newer one" |
| Update that follows one of the same import that failed | "Goes after one that wasn't added" |
| Update of a game that is open | "Close <title> first" |
| Installer that leaves no game, and whose name says it adds to one | "Choose which game it's for" |

- **Stop importing** never stops at once: it opens a T6 dialog, "Stop importing?", "Games already copied stay on the console.", buttons Cancel (focused), Stop. Stop discards the game being copied, and Done replaces Copy.
- **Drive removed before the copy**: when it is the drive the state reads (Reading, Unreadable drive, Nothing found, Choose), the import closes to the screen it was opened from, with the notice "USB drive removed" ([feedback.md](feedback.md#usb-drives)). On Several drives the state stays and the list updates, focus by stable focus; when one drive remains, Reading replaces the state for that drive.
- **Drive removed mid-copy**: the partial file is deleted; games already moved stay. For a game of several files, the files already copied are kept, and importing it again goes on from them ([ADR 0031](../adr/0031-games-of-several-files.md)). Plugging the drive back in returns to Choose once it is read, where the imported games are now "Already on the console"; a drive without games shows its notice instead. A drive that was connected before the shell started gives no notice.
- **Leaving during the copy**: B returns to the screen Import was opened from; the copy continues at low I/O priority and ends with a notice, also over BathynomOS apps and the page of a recipe. Opening Import again shows the copy. A game started meanwhile is not slowed perceptibly (unverified, needs measurement on a hardware twin).
- **Back**: the states replace one another on the stack, so B from every state returns to the screen Import was opened from (Add, Downloads, Settings > Games, or Home after first boot); a copy in progress continues. Once a copy has ended on screen, home shows next with the focus on the first game imported, if any. HOME goes home, and a copy continues there too; held, it opens quick access.
- **After Manage storage.** When the player comes back after removing a game, with the import's drive still mounted (`read-drive-mounted`), the drive is read again and Choose follows, also after Storage full, with the games not imported that were chosen still selected. A drive removed meanwhile shows Drive removed instead.
- **Manage storage** is a row wherever it appears. From Import it opens the "Games on the console" page of [Storage](#storage), or the page of the [drive](#games-drives) that the games go to, the same page as in Settings, on the largest game, shown without the tabs of Settings; B returns to Import; removing the import's drive closes it, and the import follows its own drive-removed rule ([Events of a node](navigation.md#navigation-stack)).
- **Power during the copy.** The copy is a [write in progress](navigation.md#system-events): the power key shows the notice "Wait until the import finishes", the sleep timer does not fire, a closed lid lets the copy end before the console sleeps, and the critical battery dialog offers only "OK", never "Stop importing", while the copy continues. At UPower's action level the console powers off ([feedback.md](feedback.md#critical-battery)) and the copy ends as when the drive is removed mid-copy (above).

### Which game it is for

An update, an add-on or a newer version of a Windows game goes into the game of the console that its name points to ([ADR 0055](../adr/0055-updates-and-add-ons-of-imported-games.md#which-game-it-is-for)). It is a guess, which the player can correct. One of a Nintendo 3DS game says which game it is for, and ≡ offers nothing on it.

- **In Choose**, its row has the cover of that game, its name, and "For <title>" in place of its size, a long title elided. That of a Nintendo 3DS game reads "Update for <title>" or "Add-on for <title>", also when the game is a new one of the same drive. When it is on neither, the row has its toggle off and the value "Its game isn't on the console", and can still be included: the result then names what is missing.
- **≡** on a game found that may go into one of the console, hint "Choose its game", opens the list of those it may go into. An installer may go into any game that an installer left, a folder into any that came as a folder. T4 Stage without the step indicator: title "Which game is it for?", body "Choose the game that “<name>” updates or adds to.", then a single choice: "A new game" first, then the games by title. Focus starts on the present choice; A chooses and returns to the row.
- **In Copy**, the cover is that of the game it goes into.
- **In Done**, the title counts what went into a game among the games imported. When nothing else was, it is "<n> games updated", and the body "You can unplug the USB drive." The notices of a copy that ends off the screen follow: "<n> games updated", with "· <k> not imported" when some failed.
- **A game that is open** is left as it was, with the reason "Close <title> first".

### Recipes on a drive

A drive can also hold [recipes](../adr/0041-recipes.md), each of which installs a game or an app. In Choose they come after the games, under the section "Games and apps to install": one row per recipe, its cover at the start as for a game, its title, a value and `caret-right`. The value is the size of its downloads, "Being added" while it is in the [downloads](#downloads), "Update" for a newer version than the one on the console, "Already on the console", or "A newer version is needed" for one of BathynomOS's own apps whose recipe is no longer the one in their list, and "No longer offered" for one that the list has no more. A on the row opens [the page of a recipe](#the-page-of-a-recipe).

A drive with recipes and no game shows Choose too, without the button and the section of the games, and without the step indicator: its title is "Games and apps to install", its body "On the USB drive “<label>”. Choose what to add to the console." ("Choose what to add to the console from the USB drive." without a label), and the first recipe has the focus.

A drive can hold the addresses of [catalogues](#catalogues) too, each in a `.bathynomos-source` file with nothing else in it. Their rows come last, under the section "Catalogues": icon `books`, the address, the value "Already on the console" for one that was added, and `caret-right`. A on the row opens [Catalogues](#catalogues) over Import, with the focus on that one; B there returns to the drive, or to what opened Import once the drive is gone. A drive with nothing else has the title "Catalogues". A file that holds no address is "Not a recognised game" among the files not imported.

The notice of a drive that brings programs the console lacks and no new game reads "USB drive connected · <title>" for one, "USB drive connected · <n> to install" for several. The row USB drive of [Add](#add) then has the value "<n> to install". With none of these but catalogues that the console lacks, the notice reads "USB drive connected · <n> catalogues to add", and the row has the value "<n> catalogues to add".

### The page of a recipe

T4 Stage. Developer mode and polish. What a recipe installs, and the files that the player supplies for it. It opens from the list of a drive, from [BathynomOS apps](#bathynomos-apps) or from [a catalogue](#the-page-of-a-catalogue).

Title: the title of the program, on three lines at most. Body: "Game · version <v>" or "App · version <v>", then, on the lines under it, "The console has a newer version." when it does; "Made by BathynomOS." for one of BathynomOS's own apps, "From <catalogue>, not checked by BathynomOS.", or "From a USB drive, not checked by BathynomOS."; "Uses the network."; for an app, "Can read everything on the USB drives you connect."; "Receives the name of your profile." when the recipe passes it on. Under them, in `warning` with the `warning` icon, what the program said when it refused the files chosen before, until the console restarts.

Control group: the button "Install · <size>", focused, or "Update · <size>" for a newer version than the one on the console; then the section "Your files", one row per file of the recipe: its label, what is chosen as the list of its files names it, and `caret-right`. Without a choice the value is "To choose", "None" for a file that can be left out, or "Not found" when neither the drives nor the console have one: a recipe of a drive looks on that drive, and one that comes over the network on every drive connected, again when one comes or goes. `space4` under the last row, in caption type in `textSecondary`, one line each, shown whole once the last row has the focus: "Licence: <licence>", or "Several licences"; who built the program when its project did not, "Built by <name>, not by the project that makes it." or "Changed and built by <name>, not by the project that makes it."; "Some of its parts are published by <names>." A file that the program already has, or that is the only one offered, is chosen at first.

The button is greyed ([Unavailable elements](navigation.md#within-a-screen)) while something keeps the program from being installed. The reason shows under it and is the notice of A on it, the first of:

| Reason | Text |
|---|---|
| What the console has is being read, or the program was just asked for | "Wait a moment" |
| That cannot be read | "It can't be read" |
| The program is in the downloads, not held back | "Already in the downloads" |
| The console has, or had, an app of the same id and the recipe is of a game, or the other way | "It can't replace what the console has under the same name" |
| A drive has one of BathynomOS's own apps whose recipe is no longer the one in their list, and the console does not have this version | "A newer version is needed", or "No longer offered" when the list has the app no more |
| The drive lacks a download of the recipe | "The USB drive lacks the file <name>" |
| A file that is needed is not chosen | "A file is missing: <label>" |
| The console has this version, with these files, or a newer one of BathynomOS's own apps | "Already on the console" |
| The program is open | "Close it before you replace it" |
| It does not fit, with what the downloads have still to write, but for one held back that it takes the place of | "Not enough space to install it" |

- **Install** asks for the program: it joins the [downloads](#downloads), in place of one held back for the same program, and the page closes on what opened it. One of BathynomOS's own apps is downloaded when it comes from their list, and asks nothing; neither does a program of a catalogue that takes the place of a version from the same catalogue. For any other, when the console has another version of the program, or kept its saves, a T6 dialog asks first: "Install <title>?" or "Update <title>?", then "It takes the place of the version on the console. It will have its saves." ("This version is older than the one on the console, and takes its place. …"; "The console kept its saves from before. This version will have them." when the program was removed; "data" instead of "saves" for an app), buttons Cancel (focused), Install or Update.
- **A file's row** opens the list of what matches it, a T4 page with the label as its title and "Choose what <title> will use." as its body: one row per file: its name, with the drive under it; "The one already used" for the one that the program has; the title of its game for one of the library, followed by the name of the file when that game has several; "On the console" under both; "None" last, for a file that can be left out; a check on the one chosen, which has the focus. A chooses and goes back. For a program that comes over the network, what is chosen from a drive is copied first, as any copy from a drive; the rest then needs that drive no more. With nothing to list, A on the file's row shows the notice "There is no such file on the USB drive or the console".
- **While the program is installed** over another version, its game or app cannot be opened: the notice "<title> is being updated" says so. It can while the transfer waits for its turn or its drive. A transfer waits, in its turn, for the program it replaces to be closed.

Hints: B Back, A Install or Update on the button, Choose on a row.

### Import help

T4 Stage, title "Prepare a USB drive", opened by "How to prepare the drive" here, from Settings > Games and from first boot. The only screen that names file types. Body "BathynomOS takes .bathynomos packages, whole folders or installers of Windows games, and game files: <extension list>. To show a cover, put a PNG or JPEG image with the same name next to a game." The extension list is generated from the systems the console supports ([technical-needs.md](technical-needs.md#supported-file-types)), so it grows with each milestone that adds a system; it is in the body, the shorter column, to leave it room at every screen and interface size. Control group: three numbered rows of body text.

1. "On a computer, format the drive as exFAT or FAT32." (unverified: the list depends on the filesystems the image's udisks2 and kernel mount; NTFS and ext4 likely.)
2. "Copy your games anywhere on the drive."
3. "Plug the drive into the console."

Hints: B Back.

## Remove a game

T6 Dialog over the page that opened it. Milestone: Library and import.

- Art, title "Remove <title>?", subtitle the size on the console.
- Body: "The game will be deleted from the console. Its save is kept and comes back if you add the game again." With two profiles or more, the second sentence is "Every player's save is kept and comes back if you add the game again." For an app: "The app will be deleted from the console. Its data is kept and comes back if you install the app again.", or "Every player's data is kept and comes back if you install the app again."
- Buttons: Cancel (focused), Remove.
- Remove deletes the game's files and its library entry, not its saves (kept by profile and game id), nor any profile's history of it. The dialog and the page of the game close together; the tile disappears and focus follows [stable focus](navigation.md#navigation-stack) on the grid or row. Opened from Settings > Storage, only the dialog closes and the list follows stable focus. No notice on success; on failure: notice "<title> couldn't be removed", 6 s.
- Not offered for a game whose [drive](#games-drives) is not connected, nor for a suspended or [closing](navigation.md#end-of-a-game) game: its page has no Remove for it, and Settings > Storage greys its row ([Storage](#storage)).
- Back: B or Cancel returns to that page with the action focused.

Saves of removed games are listed in [Storage](#storage) ("Saves without a game") and can be deleted there.

## Settings

T3 List, status bar title "Settings". Navigation and value rules are in [experience.md](experience.md#settings). The tabs are the sections, with their icons: Display `monitor`, Sound `speaker-high`, Controllers `game-controller`, Network `network`, Games `squares-four`, Storage `hard-drive`, Language and region `globe`, System `gear-six`. Every value applies immediately, except the Screen row, which applies once its value has rested ([display modes](multi-screen.md#display-modes)). Brightness is not here: it is set in [quick access](experience.md#quick-access). Owner is the component that stores the value; "shell" means the shell's single settings struct ([AGENTS.md](../../AGENTS.md) rule 7). Every value is that of the console, but for the theme, which each profile has. Rows marked † appear only when the condition in their description holds.

### Display

| Row | Control and values | Default | Description under the row | Milestone | Owner |
|---|---|---|---|---|---|
| Theme `caret-right` | Page, [Themes](#themes); value: the name of the current one | Dark | "The colours of the interface, and what is behind home. Each profile has its own." | Themes | library ([ADR 0087](../adr/0087-a-theme-for-each-profile.md)) |
| Interface size | Standard, Large, Larger | Standard | "Makes text and controls larger on all screens." | One game | shell (`uiScale`) |
| Reduced motion | Toggle | Off | "Replaces movement with short fades." | One game | shell |
| Screen off after | 1 min, 2 min, 5 min, 10 min, 30 min, Never | 5 min | "The screen dims, then turns off when the console isn't used. Any button wakes it." | One game | shell, [lifecycle.md](lifecycle.md#idle) |
| Sleep after on this screen † | 1 min, 3 min, 5 min, 10 min, 30 min, Never | 10 min | "The console goes to sleep when it isn't used. A paused game stays paused." (applies while the console's own screen shows the picture; hidden where the device cannot sleep or has no built-in panel) | One game | shell, lifecycle.md |
| Sleep after on a TV † | 1 h, 2 h, 3 h, 6 h, 12 h, Never | 1 h | The same (applies while an external display shows the picture; hidden where the device cannot sleep; named "Sleep after" on a device with no built-in panel) | One game | shell, lifecycle.md |
| Screen † | External, This screen, Both | External for a display never seen | "Chooses which screens are on while an external display is connected." (hidden unless `screen-choice`: an external display is connected, the device has a built-in panel and its lid is not closed); the same setting as the quick access Screen row, applied to the external display in use and remembered per display ([multi-screen.md](multi-screen.md#display-modes)) | Breadth and dual screen | shell |
| *Game picture* (section) | | | | | |
| Picture | Sharp, Soft, Original screen | Sharp | "Sharp keeps every pixel crisp. Soft smooths the picture. Original screen shows each game as it looked on its console's own screen." | One game | shell; applied by the game host ([technical-needs.md](technical-needs.md#picture-settings)) |
| Fill the screen | Toggle | Off | "Stretches the picture to the whole screen." | One game | as above |
| Around the picture † | Black bars, Blurred picture | Black bars | "What fills the screen around the picture when its shape differs from the screen's." (hidden while "Fill the screen" is on) | One game | as above |
| Screen arrangement † `caret-right` | Page, [multi-screen.md](multi-screen.md#arrangement) | — | shown on a device with no built-in panel and two or more outputs | Breadth and dual screen | shell |

The three "Game picture" settings are global; the picture itself is described in [experience.md](experience.md#the-game-picture).

### Themes

T3 List, opened by Settings > Display > Theme: one row per theme, in the order of `interface/bathynomos-design/src/themes.rs`, the current one with the mark and the focus. At the right, where the previews of Settings are, a small Home shows the player's first tiles as the focused theme draws them, then its name. Under it, nothing: the names say what the pictures show. A applies the theme to the current profile and returns to the row; B changes nothing. When the library cannot store it, the notice of a [profile](#profiles) that could not be changed shows.

The first two are the colours of the interface, Dark and Light; the others are pictures behind Home, and behind ["Who's playing?"](experience.md#whos-playing), over the dark colours ([ADR 0087](../adr/0087-a-theme-for-each-profile.md)); the pictures and their sources are in [assets.md](assets.md#themes). On a small screen the list has no preview, as in all of Settings.

### Sound

| Row | Control and values | Default | Description | Milestone | Owner |
|---|---|---|---|---|---|
| Audio output † | One value per output: "Speakers", "Headphones", "TV", "USB headphones", or the device name | the output in use | "Sound plays through this output. Headphones are chosen when plugged in." (shown with two outputs or more) | Library and import | WirePlumber |
| Volume | 0 to 100 in 5 % steps | the output's | None; the same setting as the quick access Volume row, "Muted" while the sound is off; hidden without a sound output | One game | WirePlumber |
| Interface sounds | Toggle | On | "Sounds when you move and choose in menus. Games are not affected." | One game | shell |
| Pair headphones † `caret-right` | Page, [feedback.md](feedback.md#bluetooth-pairing), for headphones and speakers; greyed while Bluetooth is off, as "Pair a controller" is | — | "Connects wireless headphones or a speaker by Bluetooth." (hidden without a Bluetooth adapter) | Network and wireless | BlueZ |
| *Headphones* (section) † | One row per headphones or speaker paired by Bluetooth, by name: icon `headphones`, its name, value "Connected" or "Not connected", `caret-right`; opens [its page](#headphones-page) | — | shown while Bluetooth is on and any is paired; the last rows, since the list grows | Network and wireless | BlueZ |

### Controllers

| Row | Control and values | Default | Description | Milestone | Owner |
|---|---|---|---|---|---|
| *Connected* (section) | One row per connected controller that is not among the paired devices: "Controller <n>", value its name and battery ("8BitDo Pro 2 · 80 %"), `caret-right`; opens the [controller page](#controller-page) | — | "Test its buttons." | One game | InputPlumber (name, player order), UPower (battery) |
| No controller | Read-only text "No controller connected." | — | — | One game | — |
| *All controllers* (section) | Heads the rows that follow, down to the paired devices, while *Connected* shows | — | — | One game | — |
| Button layout `caret-right` | Page | — | "Which button does what in menus." | One game | — |
| Confirm button | Follow the controller, Bottom button | Follow the controller | "A Nintendo controller confirms with A, on the right. Bottom button confirms at the same place on every controller." | Library and import | shell; compositor ([ADR 0044](../adr/0044-confirm-follows-the-controller.md)) |
| Buttons in games | Original layout, Matching labels | Original layout | "Original layout keeps each button where the game's own controller had it. Matching labels puts A on the button marked A, when your controller has one." | Library and import | shell; compositor ([technical-needs.md](technical-needs.md#buttons-games-see)) |
| Vibration | Toggle | On | "Lets games make controllers vibrate." | Library and import, unverified ([technical-needs.md](technical-needs.md#rumble)) | shell; compositor; game host |
| Turn off the keyboard when folded † | Toggle | On | "The keyboard stays off while it is folded back behind the screen." (hidden without a built-in keyboard, and on a machine that does not tell when it is folded) | Profiles, keyboard and touch | shell; compositor ([ADR 0058](../adr/0058-home-by-touch.md)) |
| Change player order † | Opens [Change player order](#change-player-order); shown with two controllers or more | — | "Choose which controller is player 1, 2 and so on." | Library and import; in the image, unverified ([technical-needs.md](technical-needs.md#player-order-request)) | compositor |
| Pair a controller † `caret-right` | Page, [feedback.md](feedback.md#bluetooth-pairing); greyed while airplane mode keeps Bluetooth off, with the reason line "Bluetooth is off in airplane mode", which A shows as a notice | — | "Connects a wireless controller or keyboard by Bluetooth." (hidden without a Bluetooth adapter) | Network and wireless | BlueZ |
| *Paired devices* (section) † | One row per controller or keyboard paired by Bluetooth, by name: the icon of its type, its name, value "Controller <n>" while it plays, "Connected" or "Not connected", `caret-right`; opens its [page](#controller-page) | — | shown while Bluetooth is on and any is paired; the last rows, since the list grows | Network and wireless | BlueZ |

**Confirm button** is about menus only ([interaction.md](interaction.md#confirm-button)). It shows whatever is connected, and applies from the next press.

**Buttons in games** is about games only: menus keep their buttons whatever it says, and so do their glyphs. It applies at once, to the paused game too, on every controller according to its own marks. A controller that has none of the marks of the game's console, or whose family is unknown, keeps the original layout with either value. A console's button whose mark no controller has takes the place its [engine manifest](../../protocols/engine-manifest.md#buttons) gives it: C and Z of a six-button controller go to R and L. The D-pad, the sticks and HOME never move.

See [Controller pages](#controller-pages) for the controller page, the controller test and button layout.

### Network section

Milestone: Network and wireless. Owner of every value: NetworkManager ([technical-needs.md](technical-needs.md#network)). Shown only while the console has a Wi-Fi adapter, a Bluetooth adapter or a network port (`wifi-adapter`, `bluetooth-adapter`, `network-port`), so a console with none has no Network section; a Wi-Fi without its files counts as an adapter here. Pages, strings and failures are in [Network](#network). Airplane mode comes first because it changes the rows under it, and the networks last so that nothing sits under a list that grows.

| Row | Control and values | Default | Description |
|---|---|---|---|
| Airplane mode † | Toggle, see [Airplane mode](#airplane-mode) | Off | "Turns off Wi-Fi, and Bluetooth unless your controller needs it." While it leaves Bluetooth on: "Bluetooth stays on for your controller." (hidden without a radio) |
| Bluetooth † | Toggle | — | "Wireless controllers and headphones use Bluetooth." (shown in airplane mode, with a Bluetooth adapter; outside of it, Bluetooth is always on) |
| Wired connection † | Toggle | On | "Connects when a network cable is plugged in." While connected: "Connected by cable." (hidden without a network port) |
| Wi-Fi † | Toggle; [greyed](navigation.md#within-a-screen) where it [lacks its files](#wi-fi-without-its-files) | Off | "The console works without a network." (hidden without a Wi-Fi adapter, unless it is there and lacks its files) |
| [My devices](#my-devices) `caret-right` | "<n> devices", or "Waiting for your answer" while a player or a device does | — | "The consoles that share games and saves with this one." (shown once the console keeps a list of them) |
| *Networks* (section) † | One row per network, see [The network list](#the-network-list) | — | shown while Wi-Fi is on |
| Other network † | A opens the [text entry](#text-typed-to-join) for the name of a network that does not show its name | — | "Joins a network that doesn't show its name." (shown while Wi-Fi is on; the last row) |

### Games

| Row | Control | Description | Milestone | Owner |
|---|---|---|---|---|
| Import games `caret-right` | Opens [Import](#import) | "Copy games from a USB drive." | Library and import | shell |
| How to prepare a USB drive `caret-right` | Opens [Import help](#import-help) | — | Library and import | shell |

### Storage section

See [Storage](#storage). Milestone: Library and import.

### Language and region

| Row | Control and values | Default | Description | Milestone | Owner |
|---|---|---|---|---|---|
| Language `caret-right` | The current language, in itself. Page: one row per shipped translation, each written in itself, `check` on the right of the current one | the first-boot choice | — | Library and import | system locale, set by the shell through localed `SetLocale` ([technical-needs.md](technical-needs.md#interface-language)) |
| Keyboard layout | QWERTY, AZERTY, QWERTZ: the [arrangement of the letters](keyboard.md) of the on-screen keyboard, the same setting as its Arrangement key; a physical keyboard left on Automatic types the matching layout | from the language | "Where the letters are on the on-screen keyboard." | Profiles, keyboard and touch | shell |
| Physical keyboard † `caret-right` | What is printed on the keys of a keyboard. Page: "Automatic", which follows Keyboard layout (QWERTY types English (US), AZERTY French, QWERTZ German), then the layouts, `check` on the right of the current one | Automatic | "What is printed on the keys of your keyboard. Automatic follows Keyboard layout." (hidden without a keyboard) | Profiles, keyboard and touch | shell, applied by the compositor |
| Time zone `caret-right` | "<city> (UTC±hh:mm)", or "UTC" alone. Page: a list of regions, with UTC, which has no place, as the last one, then a list of the region's cities with their current offset ("Paris · UTC+1"), sorted by name; B from the cities returns to the regions with the region focused. The same structure as in [first boot](lifecycle.md#first-boot) | the first-boot choice; UTC if none was made | — | Library and import | systemd-timedated `SetTimezone` |
| Date and time `caret-right` | Page: the rows "Date" and "Time" only, edited as in [first boot step 3](lifecycle.md#first-boot) | — | "Set here by hand, or by the network while the console is connected." | Library and import; for the network's time, Network and wireless | systemd-timedated `SetTime`; systemd-timesyncd |
| Time format | 24-hour, 12-hour | from the language | — | Library and import | shell |

**Time from the network** (Network and wireless). While the console is connected and its clock follows the network's time (`network-time`), the rows "Date" and "Time" of the Date and time page, and of the first boot, keep their values and are [greyed](navigation.md#within-a-screen), with the description "The network sets the clock", which A shows as a notice. When the connection ends they can be edited again, at once. A field being edited when the network's time arrives closes and keeps nothing. There is no setting for it: Settings > Network decides whether the console has a network, and the time zone stays the player's choice. The clock changes without a notice.

Each page in this section returns to its row with B. A list page (language, physical keyboard, time zone regions and cities) opens with focus on the current value; choosing a language, a layout or a city applies it and returns to its row in this section. The languages are in the order of their names, those in Latin letters first. L2 and R2 jump by letter in the city lists, by the letters that the language sorts under (by sound in simplified Chinese, by strokes in traditional); the languages, nearly one per letter, have no such jump ([button grammar](navigation.md#button-grammar)). The interface changes language at once, without a restart.

### System

| Row | Control | Description | Milestone | Owner |
|---|---|---|---|---|
| *Battery* (section) | Shows with the row under it | | | |
| Charge limit | Toggle, off; shows where UPower says that a battery of the console has a charge limit | "Stops charging at <n> %, so that the battery stays in good condition for longer.", or "Stops charging before the battery is full, so that it stays in good condition for longer." when only the battery knows the level, or two batteries have different ones | Developer mode and polish | UPower, which keeps it |
| *Software* (section) | | | | |
| System update `caret-right` | Opens [the stage of the update](lifecycle.md#update), on the step it is at | "Update online or from a USB drive." | Installable and updatable, then Network and wireless | systemd-sysupdate |
| Look for updates | Toggle, on a console with the hardware for a network | On. "Looks online, in your catalogues too, and tells you when there is an update. Nothing is downloaded until you choose to." | Network and wireless | shell ([lifecycle.md](lifecycle.md#update)) |
| About `caret-right` | [About](#about) | — | One game | — |
| Developer mode | Toggle, off by default, see [Developer mode](#developer-mode) | "Runs games with engines that you bring." | Developer mode and polish | shell |
| Engines `caret-right` † | Opens [Engines](#engines) (shown while developer mode is on) | "Add, remove and choose the engines that you bring." | Developer mode and polish | shell |
| Factory reset `caret-right` | Page, [lifecycle.md](lifecycle.md#factory-reset) | "Erases games, profiles, saves and settings." | Installable and updatable | `/var` reset |

## Controller pages

Pages of Settings > Controllers. T3.

### Controller page

Opened from the row of a controller or of a paired keyboard. Heading, in heading type: the device's name for a paired one, or else "Controller <n>". Rows, focus on the first:

- "Test buttons" `caret-right` (shown while the controller is connected): opens the [controller test](#controller-test).
- "Forget this device" (shown for a paired device): opens [Forget a device](#forget-a-device).

B returns to the row. The page closes with its row: that of a paired device when the device is forgotten or Bluetooth turns off, any other when the controller goes. The row follows a controller that is paired while its page is open. While a game is open, "Test buttons" is [unavailable](navigation.md#within-a-screen): greyed, with the reason line "Close <title> to test buttons", which A shows as a notice; while the game is [closing](navigation.md#end-of-a-game), the line is "<title> is closing". "Forget this device" comes with "Network and wireless".

### Controller test

Opened from "Test buttons". Heading "Test buttons", in heading type; under it, in caption type, the controller: "Controller <n> · <name> · <battery>" ("Controller 2 · 8BitDo Pro 2 · 80 %"). The page has the whole width and no tabs, since L and R are buttons to test. Content, top to bottom, start-aligned:

- A wrapping line of [ButtonGlyph](design-system.md#components) images, one for every button: D-pad up, down, left and right; A, B, X, Y; L, R, L3, R3; menu; view. Each is shown at rest in `bgControl` with `textSecondary`, and lit (`focusFill`) while held.
- Rows "L2" and "R2", each with a ProgressBar without percentage, `controlTrack` wide, and the value in percent in a `sliderValueWidth` box, right-aligned, in tabular figures.
- Rows "Left stick" and "Right stick", with the values "X <n> · Y <n>" in tabular figures.

The four rows share the height left above the description when it is short of `rowHeight` each. Description: "Press the buttons and move the sticks."

- Only events of this controller change the page; other controllers keep navigating.
- B leaves (pressing it proves it works) and returns to the controller page. It is the button that goes back on this controller ([interaction.md](interaction.md#confirm-button)), whichever the hint of the last used one shows. The hints are "HOME Hold for menu" and "B Back", in that order (primary action last). This is the one screen where HOME has a hint, because B may be the button under test. For a controller whose B does not work, HOME is the second way out: a press goes home, a hold opens quick access, so the page never traps a controller. The hint names the hold because a player who presses HOME learns the press at once. Every other button only lights its glyph.
- Controller disconnected while open: the test closes, and the controller page with it unless the device is paired ([opener gone](navigation.md#navigation-stack)), and the notice of [feedback.md](feedback.md#controllers) shows.
- When the compositor cannot read the controller, the test closes with the notice "The controller's buttons can't be tested right now".
- Uses the [raw input of one controller](technical-needs.md#raw-input-of-one-controller). The compositor grants raw input only while no game is open ([ADR 0023](../adr/0023-controllers-in-the-shell-protocol.md)): with a game open, the controller page stays reachable and its "Test buttons" row is greyed ([controller page](#controller-page)).

### Headphones page

Opened from a paired headphones row in Settings > Sound. Heading: the device's name. One row, focused: "Forget this device", which opens [Forget a device](#forget-a-device). B returns to the row. Milestone: Network and wireless.

### Forget a device

T6 Dialog over the controller page or the headphones page. Milestone: Network and wireless. Title "Forget <name>?", body "It will need to be paired again to be used.", buttons "Cancel" (focused) and "Forget". Forget removes the pairing and the trust (BlueZ `RemoveDevice`) on every adapter, closes the dialog and the device page, and returns to the list with focus by [stable focus](navigation.md#navigation-stack). B or Cancel returns to the page with the row focused.

### Change player order

T4 Stage. Opened from the row "Change player order". Title "Change player order". Body: "Press this button on the controller for player 1.", with the glyph of the button that confirms under it, as in [first boot](lifecycle.md#first-boot), then the same for player 2, and so on for each connected controller. The control group lists "Player 1", "Player 2" and so on, one row per connected controller. Each row starts with its [player dot](design-system.md#sizes), assigned or not, and the name of the controller that takes the slot replaces its text once A is pressed on it. A keyboard takes none. A from each controller assigns it the next number. When every controller is assigned, the stage closes itself and returns to the row. Hints: B Back, A Assign. B goes back to the row and keeps the previous order. A controller that connects meanwhile adds a row, one that goes takes its own away, and with fewer than two left the stage closes. Player numbers are otherwise those of [feedback.md](feedback.md#controllers).

### Button layout

Heading "Button layout". Content: each button's [ButtonGlyph](design-system.md#components) with its meaning, as read-only rows:

| Glyph | Meaning |
|---|---|
| A | "Choose" |
| B | "Back" |
| Y | "Screen action, such as sort and filter" |
| Menu | "Options of the selected game" |
| Home | "Home. Hold for the menu" |
| L, R | "Previous and next tab" |
| L2, R2 | "Jump by letter or by page in a long list" |

Unverified: this page restates [interaction.md](interaction.md#button-glyphs), and must change with it.

Hints: B Back.

## Network

Settings > Network and what it opens. Milestone: Network and wireless. The network is optional ([ADR 0020](../adr/0020-offline-first-and-player-engines.md)): only this section and what the player does in it speak of a network, and nothing tells the player that one is missing or lost ([feedback.md](feedback.md#network)). Networks belong to the console, not to a player. A factory reset forgets them.

### Airplane mode

One switch turns off every radio of the console, for a plane or a hospital. It is in Settings > Network on every console with a radio, and in [quick access](experience.md#quick-access) of one with a battery, the only kind that is taken there ([principle 6](experience.md#principles)). Milestone: Network and wireless.

- **On.** Wi-Fi and Bluetooth turn off at once, without a question. A radio plugged in later turns off too. A wired connection stays, as nothing of it is in the air.
- **The controller in use comes first.** Bluetooth stays on when the controller used last, or every controller, needs it: a switch never takes away the means to undo it. When no controller is left in airplane mode, Bluetooth turns back on, so that the player's own can come back ([no controller](feedback.md#no-controller)).
- **Each radio can come back alone**, as planes allow: the Wi-Fi and Bluetooth rows work in airplane mode, which stays on. While the controller in use needs Bluetooth, its row is greyed, with the reason line and the notice "The controller you're using needs Bluetooth".
- **Off.** Bluetooth turns on, and so does Wi-Fi if airplane mode turned it off.
- **It lasts** across sleep and restarts, until the player turns it off. Status: an `airplane` icon in the [status area](experience.md#home).

### Wi-Fi without its files

On some machines the Wi-Fi needs files that only ChromeOS has, and the installer did not find them ([ADR 0068](../adr/0068-the-wifi-firmware-of-a-chromebook.md)). The Wi-Fi row then shows, greyed, with the reason line "Not available" and the description "Wi-Fi isn't available. It needs files that only ChromeOS has. Put ChromeOS back with Google's recovery tool, then install BathynomOS again. A wired connection works right now." A shows the notice "Wi-Fi isn't available". With another Wi-Fi adapter, the row is that adapter's. Nothing else tells of it, the first boot included: it has no step about a network.

### The network list

One row per network, under the header "Networks":

| Part | Content |
|---|---|
| Leading icon | The signal in three steps: `wifi-low` (under 34 %), `wifi-medium` (34 to 66 %), `wifi-high` (67 % and over); `wifi-none` for a known network that is not in range. A step changes only once the signal is 5 points past its limit, so the icon does not flicker |
| Label | The network's name as it reports it, without the characters that nothing shows, elided before the value; a name with nothing to see shows as its bytes in hexadecimal |
| Value | "Connected", "Connecting…" (the console joins a known network by itself), "Not responding" ([a connection that does not hold](#a-connection-that-does-not-hold)), "Known" (joined before), "Out of range" (known, not in range), or nothing (never joined) |
| Lock | `lock-simple` at `chevronSize`, for a network that asks for a password. Its place stays empty on an open one, so the values align |
| Chevron | `caret-right` on a known network, whose row opens [its page](#network-page) |

- **Order.** Set when the section opens: the network in use, the networks in range from the strongest signal to the weakest, then the known ones out of range by name. After that no row moves or goes: a network found later is added after the last one, a change of signal or of connection changes the row in place, and a network no longer found keeps its row, with `wifi-none` (value "Out of range" if it is known). While "Other network" has focus, a network found waits until the focus leaves it. The next opening sorts again. When Wi-Fi has just been turned on, the first search sets the order.
- **Searching.** While no network has been found since the section opened or Wi-Fi was turned on, a [Spinner](design-system.md#components) and "Searching…" in `textTertiary` take the place of the list; after 10 s without any, the known networks are listed, each out of range, or "No Wi-Fi network in range." when the console knows none. The search goes on. The console searches on opening, then every 15 s while the section shows Wi-Fi networks and no [join](#joining-a-network) is in progress.
- **What is listed.** The access points that share a name and a kind of protection are one row, with the strongest signal. A network that does not show its name has no row until "Other network" finds it.
- **A** opens the page of a known network, asks for the password of a new secured one, and joins a new open one at once.
- **Networks the console cannot use** are [greyed](navigation.md#within-a-screen), sorted with the others, with their reason at the value's place; A shows the notice:

  | Network | Reason line | Notice |
  |---|---|---|
  | Asks for a user account (companies, schools) | "Needs a user account" | "The console can't join a network that needs a user account" |
  | Its protection is no longer safe | "Protection too old" | "The console can't join a network whose protection is too old" |

- **Toggles.** Turning Wi-Fi off disconnects at once, without a question, and hides the list; the known networks are kept. Turned on again, the console joins the known networks in range by itself. A device with a switch or a key that turns its radios off greys the Wi-Fi row while they are off, with the reason line "Turned off by a switch on this device" and the same sentence as notice. Turning the wired connection on or off asks nothing either; with both, the cable is used.
- **Hardware removed** (a USB adapter): its rows go, with the pages and dialogs opened from them ([opener gone](navigation.md#navigation-stack)); without any network hardware the section goes too, and the section before it opens.

### Text typed to join

The shell's text entry screen (Profiles, keyboard and touch) opens over the screen that asks and ends with the text or, on B, with nothing, which ends the join.

| Asked for | Title | Kind | Length | Starting text |
|---|---|---|---|---|
| Password of a network | "Password for <name>" | Password, with its show key | 8 to 63 characters | Empty |
| The same, after a wrong one | "Wrong password for <name>" | Password, with its show key | 8 to 63 characters | The password just typed; empty when a saved one was refused |
| Name, from "Other network" | "Network name" | Plain | 1 to 32 bytes | Empty |
| The same, after a name not found | "Network name" | Plain | 1 to 32 bytes | The name just typed |

A typed password is kept in memory until the join ends and is never logged.

### Joining a network

T6 Dialog over the section or the network's page, opened by A on a new open network, by the end of the text entry and by "Connect". One button, "Cancel" (focused).

The strongest access point of a network tells how it is joined. If it takes only WPA3, the network is joined over WPA3 and never over WPA2 afterwards, a new password included, until the player forgets it; a weaker access point that offers only WPA2 changes nothing. With only WPA2 in range, the join fails as Less protected.

| State | Title | Body |
|---|---|---|
| Joining | "Connecting to <name>" | A [Spinner](design-system.md#components) |
| Looking for the name typed in "Other network" | "Looking for <name>" | A Spinner |

| Result | What happens |
|---|---|
| Connected | The dialog and the network's page close; the network's row is focused and reads "Connected", and the Wi-Fi icon shows on Home and in quick access. No notice. The network becomes a known one, joined by itself from then on |
| The name typed is found, and asks for a password | The text entry replaces the dialog, for its password. An open one is joined at once |
| Wrong password | The text entry replaces the dialog, with the title "Wrong password for <name>" and the text typed |
| Any other failure, or 60 s without a result | The dialog "Couldn't connect to <name>" replaces it: a body from the table below, buttons "Try again" (focused) and "Cancel" |

| Failure | Body |
|---|---|
| Out of range | "The network is out of range or turned off." |
| The name typed is not found | "No network with this name was found. Check the name and that the network is turned on." Try again opens the text entry on the name |
| Less protected | "Only a less protected network with this name is in range. If the router was replaced, forget this network, then connect again." |
| No address | "The network accepted the console, then didn't answer. Restarting the router may help." |
| Other | "The network refused the connection or stopped answering." |

- **Try again** joins again with the same password.
- **The join ends with its dialog.** Cancel, B, HOME and sleep all cancel it: nothing of it goes on behind another screen or a game. Quick access over the dialog cancels nothing.
- **A failed or cancelled join leaves no trace.** A new network does not become known, and a known one keeps its saved password until another one has worked, but is not joined by itself again before the next start or the next join. The console stays disconnected from the network it used before the join, which it joins again by itself when it is in range.
- **Connected without use.** A network that lets the console in and leads nowhere, or that waits for a sign-in on a web page (hotels), reads "Connected": BathynomOS does not test what a network reaches.
- Sound: `error` when a join fails, a wrong password included; none on success.

### A connection that does not hold

A Wi-Fi connection can stay up while everything the network sends is lost, from a fault of the adapter's driver or of the router. The console connects again by itself, twice at most, the second time at 2.4 GHz if the network has it ([ADR 0036](../adr/0036-networkmanager-for-an-optional-network.md#a-connection-that-carries-nothing)). Meanwhile the row reads "Connecting…", and a download waits for the network. Nothing else tells of it.

If it still does not hold, the console stops trying: the row reads "Not responding", and the Wi-Fi icon goes. The network's page offers "Connect", with the description "The connection doesn't hold. Restarting the router may help." A network that is silent because its router is off, or that does not reach the Internet, is no such fault and reads "Connected".

### Network page

Opened from a known network's row. T3. Heading: the network's name. Rows, focus on the first:

- "Connect", which opens [Joining a network](#joining-a-network); or, while connected to it, "Disconnect", which closes the page: the row reads "Known", and the console does not join this network by itself until the player connects to it again. Another known network in range may then be joined. Description of Disconnect: "The console stays off this network until you connect again."
- "Forget this network", which opens the dialog below.

When the connection starts or ends while the page shows, the first row changes in place and keeps the focus it had. B returns to the network's row.

**Forget** is a T6 Dialog: title "Forget <name>?", body "The console will need its password to join it again." (an open network: "The console won't join it by itself any more."), buttons "Cancel" (focused) and "Forget". Forget disconnects, deletes the network and its password, and closes the dialog and the page. The network's row stays, as a new network's; one that was out of range goes, and focus follows [stable focus](navigation.md#navigation-stack).

## My devices

Milestone: Local sync ([ADR 0070](../adr/0070-one-home-of-paired-devices.md)). The consoles and the home server that belong to the players of a home share their games and their saves over its own network. The page shows what the console knows without a network. It never speaks of keys, addresses or servers but to type an address.

T3, heading "My devices", opened from its row in [Network](#network-section). Its sections, each under a header, with the focus on the first row:

| Section | Rows |
|---|---|
| New players | One per player that the console and the others have not matched: their name, "Plays on <console>", "Plays on another console" where the home has several, or "Plays on this console", `caret-right`. Opens [the question](#who-a-player-is) |
| At home | One per device, those that wait for an answer first: its icon, its name, "Now" or the day and the time when it last answered, or "Waiting for your answer", `caret-right`. Opens [its page](#the-page-of-a-device). Then "Add a console", which opens [the stage](#adding-a-console) |
| Friends' consoles | One per console of a friend, as above. Nothing is shared with them: games can be sent |
| Removed | Read only: a device taken out that some still accept, "Accepted by <devices> until next turned on" |
| This console | "Name", which opens the text entry; "Show its games", a toggle, on; "Stop sharing", while there is a device |

**Stop sharing** is a T6 Dialog: "Stop sharing with your other devices?", "This console keeps its games and saves. To share again, it has to be added again.", buttons "Cancel" (focused) and "Stop sharing".

### The page of a device

T3. Heading: its name. Under it: "Console", "Home server" or "A friend's console" · "On now", "Last seen: <day>, <time>" or "Not seen yet" · "Added by <device>", the one without which it would not be in the home. Rows: "Name", for a device of the home, which every device then shows; "Remove this device".

- **A removal** asks first about the devices that this one had added, and those that they had added in turn, if there are: a T3 page, "Remove this device", "<name> had added these devices. Turn off those that don't stay.", with a toggle for each, on, then "Remove <name>".
- **The dialog**, T6: "Remove <name>?", "It receives nothing more, and keeps what it has. Your devices that are off refuse it once they are on again. To sign its apps out, change your passwords."; for a friend's console, "It can no longer send games to this console, or ask for them." Buttons "Cancel" (focused) and "Remove".
- **A device that a removed one had added**, when another console removed it: its page says "The device that added it was removed. It receives no game and no save until you keep it.", with the rows "Keep this device" (focused) and "Remove this device".

The page of a device that another one removes closes, with its dialog, and focus follows [stable focus](navigation.md#navigation-stack).

### Adding a console

T4 Stage, in place of the whole screen. Both consoles open it: while it is open, and only then, each looks for the others and can be found. Sleep and HOME end it.

| Step | Title | Body | Control |
|---|---|---|---|
| The search | "Add a console" | "On the other console, open Settings, then Network, “My devices” and “Add a console”." | "Consoles found": one row per console, by its name, then "Type an address", and "Searching…" |
| The meeting | "Add a console" | None | A Spinner, "Connecting to <name>…" |
| The digits, on both, whichever chose the other | "Same digits on both screens?" | "<name> shows six digits too. If they differ, another device is in between: don't add it." | The six digits, at twice the Display size, by threes; "The digits are the same", "They differ" (focused, so that nobody answers without looking) |
| The other player compares | "Answer on <name> too" | "Say there that the digits are the same." | A Spinner |
| What it is | "Add <name> as a console?" | "It will receive the saves of the players you choose."; on the second button, "You will be able to send games to each other. No save is shared." | "My console" (focused), "A friend's console" |
| The console keeps it | "Add a console" | None | A Spinner, "Adding <name>…" |

A home server shows "Add <name> to your devices?", "It will keep the saves of the players you choose, even while your consoles are off.", and the button "Add" alone.

What ends it shows in its place, with `warning-circle` and the button "Try again", which searches again: "The digits differ", "The other device gave up", "Both are the same console", "The other device no longer answers", "Nothing answers at this address", "<name> already shares with other devices", "The device couldn't be added", each with what to do, once: what the other end says after it changes nothing. B gives up a step and searches again; from the search and from a failure it goes back to the page.

### Who a player is

T3. Opens by itself for each new player once a device was added, one after the other, then from their rows: B leaves the question for later, and nothing of the player is shared until it is answered. Heading "Who is <player>?", under it "This player plays on <console>.", "This player plays on another console." or "Your other consoles don't know this player." Rows, with what each does beside them:

| Row | Description |
|---|---|
| "The same as <player>", one per player of this console, or of the others for a player of this one | "Their saves and their play time are put together. No save is lost." |
| "Add this player here", hidden while the console has the 8 profiles that it can keep, or "Add to the other consoles" | "This console gets this profile, with its saves.", or "The other consoles get this profile, with its saves." |
| "Keep only on <console>", "Keep only there" or "Keep only here" | "The saves of this player stay on their console." |

### What the other devices change

Notices, Info with the `devices` icon, 6 s, on every device of the home: "<device> was added to your devices", "<device> was removed from your devices". On a console that another one takes out: "<device> removed this console from your devices. It keeps its games and saves." When a change could not be kept: "Your devices couldn't be changed". A newer save that waits because there is no room to keep both: "There is no room for the newest save of <title>. Free up space to go on from it." A save that only a newer BathynomOS can use, as its game starts: "Update BathynomOS to use the save of <title> from another console".

## Storage

Settings > Storage. T3. Milestone: Library and import. The values describe the console's data partition, but for those of [the drives for games](#games-drives); no path is shown.

| Row | Value | Action |
|---|---|---|
| Games on the console `caret-right` | "<size> · <n> games", "<n> apps" or "<n> games and apps" | Page: every game on the console's own storage, largest first, title left, size right, those that nothing on the console runs among them (their engine removed, refused or off with developer mode), with "Can't be used" as their second line; A opens [Remove a game](#remove-a-game), except on the suspended game, whose row is [greyed](navigation.md#within-a-screen) with the reason line "Close <title> first", or "<title> is closing" while it [closes](navigation.md#end-of-a-game) (A shows the line as a notice); description "Games, largest first. Choose one to remove it." Removing the last game closes the page ([opener gone](navigation.md#navigation-stack)). With no game the row is read-only, value "0 games", without `caret-right` ([Unavailable elements](navigation.md#within-a-screen)) |
| Saves | size, of every profile | read-only |
| Saves without a game `caret-right` † | "<n> saves · <size>" (hidden when none, [Unavailable elements](navigation.md#within-a-screen)) | Page: one row per save, whichever profile it belongs to, the game's last known title ("Unknown game" when it is lost) and size; with two profiles or more, a second line in caption type, `textSecondary`, names the save's profile, its avatar `captionLine` wide `space2` before the name. A opens a T6 dialog "Delete the save of <title>?" ("Delete the save of an unknown game?"), with the profile's avatar and name as its subtitle under the same condition, "It can't be recovered.", Cancel (focused), Delete, which deletes that profile's save only. In a [home](#my-devices) with other devices, there is no body, and the buttons are Cancel (focused), "Delete here" and "Delete everywhere"; on failure, the row comes back with the notice "The save couldn't be deleted", 6 s. Deleting the last save closes the page ([opener gone](navigation.md#navigation-stack)) |
| Saves from your other devices † | size, of the saves of the games that only they have (hidden when none, [Unavailable elements](navigation.md#within-a-screen)) | read-only |
| System and other data | size | read-only: everything else on the partition (settings, logs, caches), and the 512 MB that stay free for saves |
| Free space | size, what games may still take, as in Downloads | read-only |
| New games go to † | "This console" or the name of a drive (hidden with no drive for games connected) | Left and right change it: the console, then each drive for games that is connected. Developer mode and polish |
| (usage bar) | "<used> used of <total>" and a [ProgressBar](design-system.md#components) without percentage for used space, as the picture of the section, beside its rows | — |

- The size of a game, here and on the page of its drive, counts the [previous version](#updates-and-add-ons-of-a-game) that it keeps.
- While sizes are measured, values read "Calculating…"; the bar appears with the first measurement. The page never blocks.
- **Almost full** (threshold in [feedback.md](feedback.md#storage)): a line in label type, in `warning`, with the `warning` icon, under the line of the sizes, "Storage is almost full. Remove games you no longer play." Full: "Storage is full. Games can't save until you make room." ([feedback.md](feedback.md#storage) has what a game does when its save cannot be written).
- Back and HOME as in the shared rules.

### Games drives

Milestone: Developer mode and polish ([ADR 0057](../adr/0057-games-on-a-second-drive.md)). Under the rows above, two groups with a header, each hidden when it is empty. A drive is named by its model, "Unnamed drive" without one.

| Header | Row | Value | Action |
|---|---|---|---|
| Drives for games | each drive that the console prepared, connected or not `caret-right` | "<size> free", "Not connected" or "Can't be read" | The page of the drive; read-only for a drive inside the console that holds no game |
| Keep games on another drive | each other whole drive, inside the console or not, but the one the console runs from | size, or "Preparing…" | The dialog below; description "Erases the drive, then keeps games on it. Saves stay on the console." Greyed during a [write in progress](navigation.md#system-events), whose notice A shows |

**Erase** is a T6 Dialog: title "Erase <drive> to keep games on it?", its size as the subtitle, body "Everything on it will be erased.", after "It holds games that this console doesn't know." when it does, buttons Cancel (focused) and Erase. The drive takes a while: it is a write in progress, its row reads "Preparing…", and the end is a notice, "The drive is ready, and new games go to it" or "The drive couldn't be prepared for games". New games go to it from then on. The dialog closes if the drive is removed.

**The page of a drive** is titled with its name. Its first row is "Eject" while the drive is connected and can be removed, or "Forget this drive" while it is not connected; its games follow, largest first, with their sizes. Those that nothing on the console runs are listed with them, as in "Games on the console".

- **A game** opens [Remove a game](#remove-a-game), as on the page of the console's games. While the drive is not connected the games are greyed, and the description says "Connect the drive to play its games.", or "This drive can't be read. To use it again, forget it, then erase it."
- **Eject** makes the drive safe to remove, then the notice "The drive can be removed now", or "The drive couldn't be ejected". While a game of it is open, A shows the notice "Close <title> first"; while an import copies to it, that of the write in progress.
- **Forget this drive** opens a T6 Dialog: title "Forget <drive>?", its size as the subtitle, body "Its games will be removed from this console. Their saves are kept.", buttons Cancel (focused) and Forget, which closes the dialog and the page. The dialog closes if the drive is connected again.

**A game whose drive is not connected** stays on home and in the library, its art under the scrim with the `hard-drive` icon. A on it shows the notice "Connect the drive <name> to play this game". It has no Remove entry.

**A drive that goes while its game is open** closes the game, with the notice "<title> was closed because its drive was removed". A question about a game of it (to remove it, to close another game for it) closes. An import that copies to it ends, as Done, with the title "The drive for games was removed" and the body "<n> of <k> games were imported. Connect it again to import the rest." Neither costs a save: saves are on the console.

## About

Settings > System > About. T3.

| Row | Value | Source |
|---|---|---|
| Version | "BathynomOS <version>" | `os-release` `IMAGE_VERSION` |
| Released | date | image build date |
| Processor | model name | `/proc/cpuinfo` |
| Graphics | renderer name | OpenGL renderer of the shell's context (unverified: readable names on every driver) |
| Memory | "16 GB" | `/proc/meminfo`, rounded to a marketed size |
| Storage | total size of the system disk | udisks2 |

Section "Legal information":

- **Legal notices** `caret-right`: a text page with BathynomOS's copyright, warranty disclaimer and the statement that product names belong to their owners and that BathynomOS is not affiliated with them. It says where the [sources](../sources.md) are.
- **Open-source licences** `caret-right` (description "The licence text of each open-source component of the console."): a list of every component of the image, which the build makes ([ADR 0039](../adr/0039-licence-notices-from-the-build.md)), name left, licence identifier right ("Qt · LGPL-3.0-only"), alphabetical. "Several licences" stands for more than one or for a choice, and "Its own licence" for one that SPDX does not list; the preview names them all, and in the narrow layout the explanation alone says them. L2 and R2 jump by letter ([button grammar](navigation.md#button-grammar)). A opens the component's licence text, under its name and its licences: the lines that were cut for a terminal are whole again, and a text that the component has twice shows once.

Paragraphs (descriptions, body text, text pages such as legal notices and a licence) are in body type and at most `readingWidth` wide, from the start of the rows; rows are not limited. Up and down scroll by one line with the [navigation repeat](interaction.md#navigation-repeat), L2 and R2 by a page ([button grammar](navigation.md#button-grammar)); the scroll uses the spring tokens, and stops at the last line. These pages have no preview and take its room. Hints: B Back, the L2 and R2 glyphs "Page" (together one hint).

The licence list names components, emulator cores included, by their project names. This is a legal obligation and one of the deliberate exceptions to checklist item 26 ([experience.md](experience.md#principles)); it is reachable only from About.

Back: from a text page to its row; from the list to the About row; from About to the System section.

## Developer mode

Settings > System. T3. Milestone: Developer mode and polish. The player adds engines of their own to the console ([ADR 0020](../adr/0020-offline-first-and-player-engines.md), [ADR 0073](../adr/0073-what-a-player-engine-may-declare.md)). These pages are the only ones that say "engine", and they show an engine by the name its manifest gives, or by its id when BathynomOS refuses to read it. Outside of them its games are games like any other: no screen says which engine runs a game.

**Turning it on** opens a T6 dialog, "Turn on developer mode?", "BathynomOS doesn't check the engines that you add. They run apart from your other games and their saves. Some use the network.", buttons Cancel (focused), Turn on. The toggle moves once Turn on is chosen, and the focus is back on it.

**Turning it off** asks nothing, since nothing is lost. The row Engines goes. The games that only an engine of the player runs leave home and the library, with their files and saves kept, and come back with developer mode; [Storage](#storage) still lists them, since they take room. A game that is open stays open until it ends. The [downloads](#downloads) of engines go, with what they received.

### Engines

Heading: "Engines". The row in Settings says "Add, remove and choose the engines that you bring."

| Row | Shown | Value | Action |
|---|---|---|---|
| Add an engine `caret-right` | Always | — | Opens [Add an engine](#add-an-engine) |
| One row per engine, by name `caret-right` | With any engine | Its systems by name, or "Can't be used" | Opens the [engine page](#engine-page) |
| *Which engine runs* (section) | One row per system that BathynomOS's engine and one of the player's both run, or two of the player's | The name of the engine in use, "BathynomOS" for its own | A choice in place, as any [value](experience.md#settings). Its explanation is "It runs the next game that you start. Each engine keeps its own saves.": an open game keeps its engine, with its buttons, and [ADR 0073](../adr/0073-what-a-player-engine-may-declare.md) has the saves. The choice of an engine that goes stands if it comes back |

### Add an engine

A list of the engine files on the drives, found by the scan that finds games: those that hold an engine whole, and the [recipes](../../protocols/recipe.md#engines) of engines, whose downloads are on the drive too; then the engines of the [catalogues](#catalogues) that the player added. The row that opens it says "From a USB drive or your catalogues. On a drive, the name of its file ends in .bathynomos-engine or .bathynomos-recipe." The recipe of an engine shows on this page only: Import neither lists it nor says that it can't be taken, whether developer mode is on or not.

- A row shows the engine's name, its systems and its size, which is that of its downloads for a recipe. A opens a T6 dialog, "Add <name>?", "BathynomOS doesn't check it. An engine that needs a keyboard or a mouse can't be used.", buttons Cancel (focused), Add. When an engine with the same id is there, the dialog is "Replace <name>?", "Its files, your games and your saves stay.", with the button Replace. Both say on a line under it "Uses the network.", as [the page of a recipe](#the-page-of-a-recipe) does, when the engine asks for one.
- An engine that can't be added is greyed and has its file name, and "Can't be used" in place of its systems. The reason is its explanation, and the notice of A on it: "Damaged file", "Needs a system update", "Can't run on this console", "Not an engine that BathynomOS can run". One that does not fit is refused when it is added, with the notice "<name> wasn't added · Not enough space". An engine that takes the same games as another on the console, under another id, can't be added either, since BathynomOS would use neither: its row has its own name, and the reason is "Remove <name> first: it takes the same games". It is the same for a recipe whose drive lacks one of its downloads, with "The USB drive lacks the file <name>", as [the page of a recipe](#the-page-of-a-recipe) says it. While a game of the engine to replace is open, the row is [greyed](navigation.md#within-a-screen) with "Close <title> first".
- While it is copied its row has the percentage as its value, and B leaves the copy running. Downloads are unpacked after that, at 100 %. A on it opens a T6 dialog, "Stop adding <name>?", "What was copied is deleted.", buttons Cancel (focused), Stop. While it replaces another, a game that the one replaced may run can't start. It is a [write in progress](navigation.md#system-events). It ends with the notice "<name> is ready". If the drive goes, the notice is "USB drive removed · <name> wasn't added", and nothing stays of it.
- The row of an engine of a catalogue shows its name and, in place of its systems, the catalogue, without a size. Its explanation is "From <address>. Not checked by BathynomOS." A downloads its recipe, with a [Spinner](design-system.md#components) as the value, then opens the dialog above, after the same checks; when the recipe does not come, the notice is that of [a program](#the-page-of-a-catalogue). The engine is then one of the [downloads](#downloads), which survive a restart, and its row has the value "Being added". One that replaces another starts once no game that it may run is open, and none of them starts while it copies. It has no tile on home. When an engine that takes the same games came meanwhile, it fails with "Engine conflict". It ends with the notice "<name> is ready". Adding the same engine from a drive, or removing it, takes its download away. No update of an engine is looked for: adding it again replaces it.
- Without an engine to show, a sentence takes the place of the rows: "Plug in a USB drive that holds an engine.", "Reading the USB drive" or "No engine on the USB drive."

### Engine page

Heading: the engine's name, in heading type.

| Row | Shown | Value | Action |
|---|---|---|---|
| Can't be used | When its manifest is refused | The reason: "It needs a newer BathynomOS.", "It takes the same games as <name>. Remove one of them." or "Its description has a mistake." | Read-only. The exact error goes in the journal, for the author of the engine |
| Runs | When it can be used | Its systems by name | Read-only |
| Network | When the engine asks for one | "Used" | Read-only |
| Space used | Always, unless it can't be measured | The size of the engine and of what it keeps, "Calculating…" until it is known | Read-only |
| Import files `caret-right` | When the engine takes files | The percentage, while files are copied | Opens [Import files](#import-files) |
| Remove this engine | Always | — | See below |

**Remove this engine** opens a T6 dialog, "Remove <name>?", "What it keeps on the console is deleted. Its games stay on the console with their saves, and can't be played until another engine runs them.", buttons Cancel (focused), Remove. While one of its games is open the row is greyed, with "Close <title> first".

### Import files

Heading: "Import files", or the name of the folder shown. The folders, then the files, by name; those that are hidden and the links of the drive are left out. BathynomOS doesn't know what an engine needs, and says so: "Choose the files that <name> needs. BathynomOS doesn't look at what they are."

- A folder shows its first 1,000 entries. When it holds more, the explanation is "This folder holds too many files to show them all. Put those that <name> needs in a folder of their own."
- With several drives, or several file systems on one, the page starts with their list, each with its own name; with one, in its folder. A on a folder opens it, with the focus on its first row, and B goes back up with the focus on the folder left, then to the drives if they were listed, then to the engine page.
- A on a file includes or excludes it. The first row is "Import <k> files", with their size. While nothing is chosen it is "Import files", [greyed](navigation.md#within-a-screen) with "Include a file to import it", or with what keeps files from being imported, if something does. The choice is of one folder, and is lost on leaving it.
- While a game that the engine may run is open, the first row is greyed with "Close <title> first".
- While the files are copied, the first row is "Importing files" with the percentage, which the row of the engine page has too, and B leaves the copy running. A on the first row opens a T6 dialog, "Stop importing files?", "The files already copied stay.", buttons Cancel (focused), Stop. It is a [write in progress](navigation.md#system-events), and a game that the engine may run can't start meanwhile.
- Files of the same names are replaced without a question.
- The end is a notice, "<n> files imported", with "· <k> not imported" when some failed. While their folder still shows, each of those has its reason under its name.
- If the drive goes, the page returns to the list of the drives, or to "Plug in the USB drive that holds the files." The notice of a copy is then "USB drive removed · <n> files imported".
- Without a file to show, a sentence takes the place of the files: "Reading the USB drive", "This folder can't be read." or "This folder is empty."

### Games of a declared system

They are imported with the others. A game takes its title from its package or its file name, and has the plain tile. The name the engine gives the system is used wherever the library names a system.

Such a game may take minutes before its first window, since its engine may prepare it: the [launch](experience.md#start-a-game) says that it is long, and nothing ends it but the player.
