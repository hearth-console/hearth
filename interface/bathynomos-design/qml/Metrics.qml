import QtQml

// Sizes for one window, in that window's logical pixels. Values are designed
// on a 1080-line screen and scale with the window's height; the "Interface
// size" setting multiplies the result.
// Specification: docs/design/design-system.md.
QtObject {
    required property real viewWidth
    required property real viewHeight
    // The height of a built-in panel in millimetres (`Panels.height`), or 0.
    required property real panelHeight
    required property real uiScale

    // The millimetres of a unit on a 7-inch 1280x800 panel, 94.2 high: on a
    // smaller one the text would be too small to read.
    readonly property real handheldUnit: 94.2 / 1080
    // The units that every screen has at least: the layouts need them.
    readonly property int leastWidth: 800
    readonly property int leastHeight: 600
    readonly property real readableUnit: panelHeight > 0 ? handheldUnit * viewHeight / panelHeight : 0
    // An application with layouts of its own for windows of any shape sets this
    // and `narrow` itself.
    property real unit: Math.min(Math.max(viewHeight / 1080, readableUnit) * uiScale, viewHeight / leastHeight, viewWidth / leastWidth)
    // Whether the screen has the layouts of a small one: two columns do not fit
    // side by side, or the others are too high.
    property bool narrow: viewWidth < 1100 * unit || viewHeight < 700 * unit

    // Type styles: pixel size and line height, rounded to whole pixels
    readonly property int displaySize: Math.round(64 * unit)
    readonly property int displayLine: Math.round(72 * unit)
    readonly property int titleSize: Math.round(44 * unit)
    readonly property int titleLine: Math.round(52 * unit)
    readonly property int headingSize: Math.round(38 * unit)
    readonly property int headingLine: Math.round(46 * unit)
    readonly property int bodySize: Math.round(32 * unit)
    readonly property int bodyLine: Math.round(42 * unit)
    readonly property int labelSize: Math.round(30 * unit)
    readonly property int labelLine: Math.round(38 * unit)
    readonly property int captionSize: Math.round(26 * unit)
    readonly property int captionLine: Math.round(32 * unit)

    // Sizes
    readonly property real space1: 4 * unit
    readonly property real space2: 8 * unit
    readonly property real space3: 16 * unit
    readonly property real space4: 24 * unit
    readonly property real space5: 32 * unit
    readonly property real space6: 48 * unit
    readonly property real space7: 64 * unit
    readonly property real marginX: (narrow ? 32 : 64) * unit
    readonly property real marginTop: (narrow ? 24 : 40) * unit
    readonly property real marginBottom: (narrow ? 24 : 36) * unit
    readonly property real radiusSmall: 8 * unit
    readonly property real radiusMedium: 16 * unit
    readonly property real radiusLarge: 22 * unit
    readonly property real radiusDialog: 28 * unit
    readonly property real focusGap: 4 * unit
    readonly property real focusRingWidth: 5 * unit
    readonly property real focusFrameWidth: 4 * unit
    // The outline of a surface, in whole pixels
    readonly property int lineWidth: Math.max(1, Math.round(2 * unit))
    // The cover of the title that home shows: in its row, or over it on a narrow
    // screen, beside its name.
    readonly property real homeTile: narrow ? Math.min(0.46 * viewWidth, viewHeight - 322 * unit) : 360 * unit
    // The cover of a game that takes the screen, in its centre.
    readonly property real launchCover: 0.6 * viewHeight
    readonly property real homeTop: marginTop + statusBarHeight + space3
    readonly property real recentTile: narrow ? 92 * unit : homeTile
    readonly property real homeTileGap: (narrow ? 20 : 28) * unit
    // The page of a title: its cover, and beside it the words and the actions, or
    // only the words where the actions would leave it too little room.
    // 800 is what four round buttons and the main action take, and 440 the height of a name of two lines, its
    // facts and the actions.
    readonly property real itemRoom: viewWidth - 2 * marginX - space7 - 800 * unit
    readonly property bool itemBeside: !narrow && itemRoom >= 440 * unit
    readonly property real itemTop: narrow ? marginTop + space3 : contentTop
    readonly property real itemCover: itemBeside ? Math.min(0.42 * viewWidth, contentBottom - contentTop - space5, itemRoom) : Math.min(0.4 * viewWidth, contentBottom - itemTop - space5 - systemButton - 2 * space3 - labelLine)
    readonly property real homeRowGap: 74 * unit
    readonly property real systemRowBottom: 146 * unit
    // The least width of a tile of the library, or the greatest on a narrow
    // screen, where whole rows make a page.
    readonly property real libraryTile: (narrow ? 182 : 228) * unit
    readonly property real libraryGap: (narrow ? 20 : 32) * unit
    // The least width of the cover of a film or of a book in a grid
    readonly property real uprightTile: 200 * unit
    // The same of a picture in the album
    readonly property real captureTile: (narrow ? 250 : 370) * unit
    readonly property real playerFade: (narrow ? 260 : 420) * unit
    // The line of the focused title, over the hints.
    readonly property real libraryNameTop: viewHeight - 126 * unit
    readonly property real systemButton: (narrow ? 72 : 96) * unit
    readonly property real systemButtonGap: 40 * unit
    readonly property real homeButton: narrow ? 52 * unit : systemButton
    readonly property real homeButtonIcon: narrow ? 36 * unit : systemButtonIcon
    readonly property real homeButtonGap: narrow ? space3 : systemButtonGap
    readonly property real systemButtonIcon: (narrow ? 40 : 52) * unit
    readonly property real profileButton: 52 * unit
    readonly property int profileTile: Math.round(192 * unit)
    readonly property int largeProfileTile: Math.round(288 * unit)
    readonly property int profileTileGap: Math.round(16 * unit)
    readonly property real avatarTile: 144 * unit
    readonly property real avatarGap: 32 * unit
    // Of the disc's width.
    readonly property real avatarIcon: 0.75
    readonly property real profileAvatar: (narrow ? 180 : 360) * unit
    readonly property real rowHeight: (narrow ? 68 : 80) * unit
    // Over and under the text of a frame.
    readonly property real frameRoom: (narrow ? 12 : 16) * unit
    readonly property real touchTarget: 80 * unit
    readonly property int touchSlop: Math.round(24 * unit)
    readonly property real rowPadding: (narrow ? 20 : 28) * unit
    readonly property real iconSize: 48 * unit
    readonly property real glyphSize: 48 * unit
    // The battery of the status bar: the bolt of the charger, the body, then its tip.
    readonly property real batteryBolt: 36 * unit
    readonly property real batteryWidth: 48 * unit
    readonly property real batteryHeight: 28 * unit
    readonly property real batteryRadius: 9 * unit
    readonly property real batteryTipWidth: 4 * unit
    readonly property real batteryTipHeight: 12 * unit
    // Of the page that shows every button of a controller.
    readonly property real testGlyph: (narrow ? 32 : 48) * unit
    readonly property real testGlyphRoom: narrow ? space1 : space2
    // A word printed on a button, whose letters are those of the glyphs.
    readonly property int printedWordSize: Math.round(20 * unit)
    readonly property int printedWordLine: Math.round(24 * unit)
    readonly property int printedWordHeight: Math.round(30 * unit)
    readonly property real iconRow: 44 * unit
    readonly property real chevronSize: 36 * unit
    readonly property real iconGap: 20 * unit
    readonly property real chevronOffset: 12 * unit
    readonly property real panelValueMaxWidth: 230 * unit
    readonly property real emptyStateIcon: 96 * unit
    readonly property real buttonHeight: (narrow ? 68 : 80) * unit
    readonly property real buttonMinWidth: 280 * unit
    readonly property real buttonStackWidth: 440 * unit
    readonly property real buttonPadding: (narrow ? 20 : 40) * unit
    readonly property real overlayPanelWidth: 640 * unit
    readonly property real dialogWidth: Math.min(800 * unit, viewWidth - 2 * marginX)
    readonly property real choiceWidth: Math.min(640 * unit, viewWidth - 2 * marginX)
    readonly property real calloutWidth: (narrow ? 240 : 400) * unit
    readonly property real calloutHeight: 72 * unit
    readonly property real calloutGap: (narrow ? 24 : 96) * unit
    // Of the row beside the title, on a narrow screen.
    readonly property real buttonLayoutWidth: 536 * unit
    // As high as the text of a callout, inside its frame.
    readonly property real calloutGlyph: (narrow ? 40 : 48) * unit
    readonly property real calloutLine: 2 * unit
    readonly property real calloutLineLit: 4 * unit
    readonly property real calloutDot: 14 * unit
    readonly property real panelPaddingX: 32 * unit
    readonly property real panelPaddingY: (narrow ? 24 : 40) * unit
    readonly property real panelFade: 48 * unit
    // Of the width of the screen, for the rows of a list beside what they show.
    readonly property real listShare: 0.46
    // The first header of a list, under its tabs.
    readonly property real settingsTop: contentTop + space4
    readonly property real previewIcon: 150 * unit
    readonly property real previewHeight: Math.min(460 * unit, contentBottom - settingsTop - 260 * unit)
    readonly property real descriptionBottom: (narrow ? 84 : 100) * unit
    readonly property real contentTop: (narrow ? 92 : 132) * unit
    readonly property real contentBottom: viewHeight - (narrow ? 84 : 100) * unit
    readonly property real tabBarTop: narrow ? marginTop : 122 * unit
    readonly property real tabbedContentTop: narrow ? marginTop + 72 * unit : 224 * unit
    readonly property real tabPaddingX: 26 * unit
    readonly property real tabPaddingY: 8 * unit
    readonly property real hintFade: 40 * unit
    readonly property real stageTextWidth: 720 * unit
    readonly property real stageControlWidth: 720 * unit
    readonly property real stageControlOffset: 32 * unit
    // From the edge of a stage's control to what is not a row, which has no
    // padding of its own: under the text of a narrow screen, both are in line.
    readonly property real stageControlInset: narrow ? rowPadding : 0
    readonly property real statusBarHeight: 52 * unit
    readonly property int clockSize: Math.round(40 * unit)
    readonly property real toggleWidth: 64 * unit
    readonly property real toggleHeight: 36 * unit
    readonly property real sliderTrack: 8 * unit
    readonly property real speedGraph: 140 * unit
    readonly property real sliderKnob: 28 * unit
    readonly property real sliderValueWidth: 112 * unit
    readonly property real controlTrack: 240 * unit
    readonly property real stepTrack: 160 * unit
    readonly property real meterHeight: 12 * unit
    readonly property real hintGlyphGap: 12 * unit
    // The most that the words of a hint take, for the names in them.
    readonly property real hintLabelWidth: 0.6 * viewWidth
    readonly property real hintGap: (narrow ? 24 : 36) * unit
    readonly property real noticeHeight: 80 * unit
    readonly property real noticeMaxWidth: Math.min(960 * unit, viewWidth - 2 * marginX)
    readonly property real levelIndicatorWidth: 480 * unit
    readonly property real stepDot: 12 * unit
    readonly property real stepDotActive: 36 * unit
    readonly property real scrollIndicatorWidth: 4 * unit
    readonly property real scrollIndicatorRadius: 2 * unit
    readonly property real scrollIndicatorGap: narrow ? space1 : space4
    readonly property real playerDot: 40 * unit
    readonly property real readingWidth: 1040 * unit
    // The height of the covers of a row of multimedia: on a home that
    // lies, on an upright one and on other pages, and in the first row of an upright home
    readonly property real mediaTile: 170 * unit
    readonly property real mediaTileMiddle: 240 * unit
    readonly property real mediaTileLarge: 340 * unit
    // The ways to the pages of the media
    readonly property real mediumTile: 140 * unit
    readonly property real mediumTileWidth: 400 * unit
    // The pictures of other places, over the bar of a player, and the one that has the focus
    readonly property real playerStrip: 180 * unit
    readonly property real playerStripFocus: 232 * unit
    readonly property real bootMessageWidth: 960 * unit
    readonly property real dialogPadding: (narrow ? 24 : 48) * unit
    readonly property real dialogArt: (narrow ? 96 : 120) * unit
    readonly property real panelArt: (narrow ? 80 : 96) * unit
    readonly property real rowArt: 56 * unit
    // The least width of a column of rows with something beside it.
    readonly property real rowColumn: 560 * unit
    readonly property real jumpLetter: 160 * unit
    readonly property real keyboardMaxWidth: 1600 * unit
    readonly property real keyboardMaxHeight: 520 * unit
    // Of a key that names what it does, beside the glyph of its button.
    readonly property real keyIcon: (narrow ? 32 : 44) * unit
    readonly property real keyGap: 8 * unit
    readonly property real textFieldHeight: (narrow ? 72 : 96) * unit
    readonly property real textFieldWidth: 960 * unit
    readonly property real textFieldZone: (narrow ? 140 : 220) * unit
    readonly property real boundaryNudge: 15 * unit
    readonly property real panelSlide: 110 * unit
    readonly property real noticeDrop: 66 * unit
    readonly property real travelEpsilon: 0.1 * unit
    readonly property real burnInShift: 24 * unit
    readonly property int wordmarkSize: Math.round(44 * unit)
    readonly property int bootLogoSize: Math.round(100 * unit)
    readonly property real bootBallSize: 180 * unit
    readonly property real companionArt: (narrow ? 325 : 420) * unit
    readonly property int companionClockSize: Math.round(120 * unit)

    // Where a stage's control starts: beside the text, in the middle of the
    // room; under it, from the top, with a gap as long as there is room.
    function stageControlY(room: real, height: real): real {
        return narrow ? Math.max(0, Math.min(space4, room - height)) : (room - height) / 2;
    }

    // A grid in a window `width` pixels wide: as many columns of at least
    // `tile`, `gap` apart, as fit between the `marginX` margins, the tiles
    // widened to fill the row. Tiles have no size until the window has one.
    function gridColumns(width: real, tile: real, gap: real): int {
        return tile > 0 ? Math.max(1, Math.floor((width - 2 * marginX + gap) / (tile + gap))) : 1;
    }

    // How far the frame of a tile goes beyond a side, once the focus has made the tile
    // larger; `length` is that of the sides beside it.
    function ringRoom(length: real): real {
        return (focusGap + focusRingWidth) * Tokens.tileFocusScale + length * (Tokens.tileFocusScale - 1) / 2;
    }

    // Between a tile and the words over or under it, which its frame never covers.
    function wordsRoom(length: real): real {
        return ringRoom(length) + space1;
    }

    function gridTileWidth(width: real, tile: real, gap: real): real {
        const columns = gridColumns(width, tile, gap);
        return (width - 2 * marginX - (columns - 1) * gap) / columns;
    }

    // The columns of a grid of whole pages on a narrow screen, where `tile` is the
    // greatest width of a tile.
    function libraryColumns(width: real, tile: real): int {
        return narrow ? Math.ceil((width - 2 * marginX + libraryGap) / (tile + libraryGap)) : gridColumns(width, tile, libraryGap);
    }

    function libraryTileWidth(width: real, tile: real): real {
        const columns = libraryColumns(width, tile);
        return (width - 2 * marginX - (columns - 1) * libraryGap) / columns;
    }

    function avatarColumns(width: real): int {
        return gridColumns(width, avatarTile, avatarGap);
    }

    function avatarTileWidth(width: real): real {
        return gridTileWidth(width, avatarTile, avatarGap);
    }

    // The profiles that a row holds at least.
    readonly property int profilesAcross: narrow ? 4 : 8

    // The column of a profile, narrow enough for `profilesAcross` in `available`.
    function profileTileWidth(available: real): int {
        return Math.min(profileTile, Math.floor((available - (profilesAcross - 1) * profileTileGap) / profilesAcross));
    }

    // The same when the row asks who plays from now on: larger, for as long as
    // `profiles` of them fit.
    function largeProfileTileWidth(available: real, profiles: int): int {
        const across = Math.max(1, Math.min(profiles, profilesAcross));
        return Math.min(largeProfileTile, Math.floor((available - (across - 1) * profileTileGap) / across));
    }

    // The profiles that `available` holds side by side.
    function profileColumns(available: real): int {
        return profileTile > 0 ? Math.max(profilesAcross, Math.floor((available + profileTileGap) / (profileTileWidth(available) + profileTileGap))) : profilesAcross;
    }
}
