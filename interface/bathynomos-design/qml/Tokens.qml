pragma Singleton
import QtQuick

// Resolution-independent design tokens: colour, type family and weight,
// motion. Sizes depend on the window and live in Metrics; input timing is
// state and lives in the Rust shell.
// Specification: docs/design/design-system.md.
QtObject {
    component Palette: QtObject {
        required property color bgBase
        required property color bgRaised
        required property color bgElevated
        required property color bgControl
        required property color bgOverlay
        // Over the colour of a surface, its outline where it has the colour of what is around it
        required property color edge
        required property color stroke
        required property color strokeStrong
        required property color textPrimary
        required property color textSecondary
        required property color textTertiary
        required property color textDisabled
        required property color focusRing
        required property color danger
        required property color success
        required property color warning
        // `stroke` over `bgBase`, for a tile that a picture must not show through
        readonly property color bgTile: Qt.tint(bgBase, stroke)
    }

    // Colour
    // Set by the program: whether the interface is light.
    property bool light: false
    readonly property Palette palette: light ? lightPalette : darkPalette

    readonly property Palette darkPalette: Palette {
        bgBase: "#101113"
        bgRaised: "#18191c"
        bgElevated: "#222428"
        bgControl: "#222428"
        bgOverlay: "#18191c"
        edge: "transparent"
        stroke: Qt.rgba(1, 1, 1, 0.08)
        strokeStrong: Qt.rgba(1, 1, 1, 0.16)
        textPrimary: "#f2f3f5"
        textSecondary: "#c3c6cc"
        textTertiary: "#9a9ea5"
        textDisabled: "#5a5d63"
        focusRing: "#ffffff"
        danger: "#ff6b6b"
        success: "#5fd38d"
        warning: "#f2c14e"
    }
    readonly property Palette lightPalette: Palette {
        bgBase: "#ffffff"
        bgRaised: "#f3f4f6"
        bgElevated: "#ffffff"
        bgControl: "#eceef1"
        bgOverlay: "#ffffff"
        edge: Qt.rgba(0, 0, 0, 0.2)
        stroke: Qt.rgba(0, 0, 0, 0.08)
        strokeStrong: Qt.rgba(0, 0, 0, 0.2)
        textPrimary: "#17181b"
        textSecondary: "#3d4046"
        textTertiary: "#585c63"
        textDisabled: "#94989f"
        focusRing: "#101113"
        danger: "#c0262d"
        success: "#17703a"
        warning: "#8a5a00"
    }

    // The colours of the palette in use
    readonly property color bgBase: palette.bgBase
    readonly property color bgRaised: palette.bgRaised
    readonly property color bgElevated: palette.bgElevated
    readonly property color bgControl: palette.bgControl
    readonly property color bgOverlay: palette.bgOverlay
    readonly property color edge: palette.edge
    readonly property color bgTile: palette.bgTile
    readonly property color stroke: palette.stroke
    readonly property color strokeStrong: palette.strokeStrong
    readonly property color textPrimary: palette.textPrimary
    readonly property color textSecondary: palette.textSecondary
    readonly property color textTertiary: palette.textTertiary
    readonly property color textDisabled: palette.textDisabled
    readonly property color accent: textPrimary
    readonly property color textOnAccent: bgBase
    readonly property color focusRing: palette.focusRing
    readonly property color focusFill: textPrimary
    readonly property color textOnFocus: bgBase
    readonly property color danger: palette.danger
    readonly property color success: palette.success
    readonly property color warning: palette.warning

    // Dark in both, over a picture or a game, and what is drawn on them
    readonly property color screenBlack: "#000000"
    readonly property color scrim: Qt.rgba(0, 0, 0, 0.6)
    readonly property color scrimLight: Qt.rgba(0, 0, 0, 0.3)
    readonly property color textOverScrim: darkPalette.textPrimary

    // The paper of a novel and its ink, which the reader chooses whatever the theme
    readonly property color paperDark: darkPalette.bgBase
    readonly property color inkDark: darkPalette.textSecondary
    readonly property color paperSepia: "#f1e7d0"
    readonly property color inkSepia: "#3b3022"
    readonly property color paperLight: "#faf8f3"
    readonly property color inkLight: "#1c1b19"

    // Type
    readonly property string fontFamily: "Manrope"
    readonly property int fontWeight: Font.Medium
    // A word that stands for a glyph on a button.
    readonly property int printedWeight: Font.ExtraBold

    // Motion, in milliseconds
    readonly property int durationFast: 100
    readonly property int durationLeave: 90
    readonly property int durationBase: 160
    readonly property int durationSlow: 240
    readonly property int jumpLetterDuration: 600
    readonly property int easingEnter: Easing.OutCubic
    readonly property int easingExit: Easing.InCubic
    readonly property int easingMove: Easing.InOutCubic
    readonly property real idleDimLevel: 0.3
    // The most rows of a long picture in one texture, in pixels of the screen.
    readonly property int pieceHeight: 2048
    // A spinner shows for what takes longer.
    readonly property int waitingDelay: 1000
    // What could not be read is read again after it, then after twice as long each time.
    readonly property int retryDelay: 2000
    readonly property int retryDelayMost: 60000
    readonly property int spinnerPeriod: 1000
    readonly property int blinkInterval: 4000

    // Springs, in the units of SpringAnimation
    readonly property real scrollSpring: 6.7
    readonly property real scrollDamping: 0.54
    readonly property real liftSpring: 9.9
    readonly property real liftDamping: 0.49
    readonly property real liftEpsilon: 0.0005
    readonly property real panelSpring: 9.9
    readonly property real panelDamping: 0.62
    readonly property real nudgeSpring: 14.4
    readonly property real nudgeDamping: 0.48

    // The least part of a cover that shows when it fills a square tile
    readonly property real coverFillShare: 0.9

    // Size of an element that answers the player, over its size at rest
    readonly property real tileFocusScale: 1.04
    readonly property real buttonFocusScale: 1.08
    readonly property real pressScale: 0.96
    readonly property real rowPressScale: 0.985
    readonly property real launchScale: 1.5
    readonly property real dialogScale: 0.94
    readonly property real knobScale: 1.22
    readonly property int pressTime: 75
    readonly property real playerFadeLevel: 0.92

    // The most lines that the picture of a theme is read at, those of its file
    readonly property int themeHeight: 1440
}
