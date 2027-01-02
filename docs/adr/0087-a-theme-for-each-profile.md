# 0087: A theme for each profile: light, or a picture behind Home

Status: accepted (2026-12-29). Amends [0029](0029-player-profiles.md), under which no setting depends on the profile; amended by [0105](0105-who-plays-as-the-console-starts.md) (the picture also shows as the console asks who plays).

## Context

BathynomOS has one look: a graphite interface on a flat background, so that the only colour comes from the games. The milestone "Themes" lets each player make it their own, without touching the layout or the navigation, and without the art of a game behind Home. A light interface is the first thing asked of it: a graphite one is hard to read in a bright room, and some prefer white.

BathynomOS makes no art, so a theme can only show existing works under a free licence.

The Switch has two themes, white and black ([Nintendo Support](https://www.nintendo.com/au/support/articles/how-to-change-the-theme/)). The PS5 has none, and its Welcome hub, one page of its home, takes a picture that the player chooses ([PlayStation Support](https://www.playstation.com/en-us/support/account/welcome-hub/)).

Text over a picture is hard to read when the picture is bright or busy there, and the text of Home is at every edge of the screen.

## Decision

- **One list holds the colours and the pictures.** Dark, the first, is the interface of before, and that of every profile whose player chose nothing. Light is the same interface in another palette, on every page. Each of the others is a picture behind Home's recent view, over the dark palette. A theme changes neither an icon nor a sound.
- **Two palettes, one set of names.** `Tokens` holds both, and every component goes on naming what a colour is for. The light palette is white on white: dialogs, the focused row, the panels, the system buttons and their bar have the colour of the background, and stand out by the scrim, the frame of focus or a thin outline. Grey is left for the open tab, the keys and the tiles without art. Its status colours are darker.
- **What belongs to no profile stays dark**: the boot scene, the sleep eye, the recovery client and the self-test drive. So do the black of a launch and the scrims, with what is drawn on them, but for the tile of the game, which goes over the black as it was on Home.
- **A test measures the contrast** of each text and icon of every page, in both palettes, on what is drawn under it: 4.5:1 for text, 3:1 for icons (WCAG 2, level AA).
- **Every other screen stays flat**: the library, Settings, the page of a game, dialogs, quick access and the companion screen. They hold dense text in three greys, and lists that fade into the background at their edges.
- **It belongs to the profile.** Changing profile changes the theme with the games and the avatar. It is chosen in Settings > Display, whose first row, "Theme", opens the list, with a small Home over the focused one at its side. It is the only setting that follows the profile: the others adapt the console to its screen, its room and its controllers, and not to a taste.
- **The library stores it by name**, in a table `themes` of `library.sqlite` (`profile`, `theme`). A profile without a row, or with a name this version does not know, has the first theme. A theme that has shipped is never renamed. Removing a profile deletes its row. The name goes with that of the player to the other consoles of the home ([0070](0070-one-home-of-paired-devices.md)).
- **Each picture lets the background through, enough for the text to be read.** `bathynomos-design` gives each its opacity over `bgBase`. A test computes the contrast of `textPrimary` on the brightest place of every picture, averaged over the width of the stroke of a letter, and refuses less than 4.5:1 (WCAG 2, level AA). All the text and icons over the picture are therefore `textPrimary`, the battery included: its shape and its notice tell that it is low. A tile without art and an empty slot are opaque.
- **The pictures are files that the image installs**, as the avatars are, and not a choice of the player's own. Their sources and licences are in [assets.md](../design/assets.md#themes).

## Alternatives rejected

- **Colours and pictures as two settings.** A picture needs its own opacity in each palette, and a dark one, such as a nebula, has no opacity at which black text can be read and the picture be seen. Two settings would offer pairs that do not work.
- **A pale grey background, with dialogs and the focused row in white**, or **a white one, with those in grey.** The project owner refused both from captures: the covers stand out more on white, and grey surfaces look dull on it.
- **A palette that follows the time of day.** The clock says nothing about the light of the room, and a page that changes colour by itself surprises.
- **The picture behind every screen.** The library and Settings would need a veil so dark that little of the picture would be left, or panels under every list, which is another layout.
- **One opacity for all the pictures.** The brightest one would decide for all, and dark pictures would nearly vanish.
- **A shadow or a gradient under the text.** Nothing in BathynomOS casts a shadow, and a gradient at each edge darkens the picture where it shows most, since the tiles hide its middle.
- **Colours that follow the picture**, as Android's do. The contrast of every pair of colours would depend on the picture, and focus, which is white, would lose its one look.
- **Sounds for each theme.** The sounds tell what a press did. They are the same for everyone on the console, whoever plays.
- **A picture of the player's own**, from a drive. It needs a way to choose and crop with a controller, and an opacity computed on the console. Nothing here prevents it later.
- **The theme in `settings.toml`, by profile id.** The file would refer to rows of a database that profiles leave without it ([0029](0029-player-profiles.md#alternatives-rejected)).

## Consequences

- The image grows by 4 MB. Home holds one picture, at the size of the screen up to 1440 lines, those of the files: 5 MB decoded at 1280x800, 8 MB at 1080p, 15 MB on a 2160-line screen. Like the covers of Home, it stays during a game, so that Home shows at once. The flat themes cost nothing.
- The [design system](../design/design-system.md#colour) no longer has a single background: a test of the pixels of a page sets its theme.
- A new colour needs a value in both palettes, which `Tokens` requires.
- A new picture comes with its licence, its opacity and its name in the interface's languages.

## What would change it

Players who ask for their own pictures, for pictures over the light palette, or for the picture on every screen; a high-contrast setting, which would turn the picture off.
