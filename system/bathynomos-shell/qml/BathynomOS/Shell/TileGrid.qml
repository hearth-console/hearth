import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// A grid of tiles under the status bar and the tabs, with the name of the focused one on
// the line of the hints (`docs/design/templates.md`, T2). On a narrow screen the rows make
// pages, and the name has a line of its own.
Item {
    id: root

    required property ShellController shell
    required property Metrics metrics
    // The left edge of the hints, whose line the name is on.
    required property real hintsLeft
    property alias model: grid.model
    property alias delegate: grid.delegate
    readonly property alias count: grid.count
    required property int focusIndex
    // The name of the focused tile, and what is told of it after its name.
    required property string name
    property string facts: ""
    // Whether there are tabs above.
    required property bool tabbed
    // Whether the grid has the focus, and its edges answer.
    property bool active: false
    // What tells which list a finger moves; null where touch does nothing.
    property FirstFinger finger: null
    // The width that the columns are counted from, and the height of a tile over its width.
    property real tileRoom: metrics.libraryTile
    property real tileShape: 1

    readonly property int columns: metrics.libraryColumns(width, tileRoom)
    readonly property real tile: metrics.libraryTileWidth(width, tileRoom)
    readonly property real tileHeight: tile * tileShape
    readonly property real cellWidth: tile + metrics.libraryGap
    readonly property real cellHeight: tileHeight + metrics.libraryGap
    // The focus ring stays inside the clipped grid, around a tile grown.
    readonly property real ringRoom: metrics.ringRoom(tile)
    // From the top of the first row to the bottom of the last, with the room
    // for their rings.
    readonly property real gridLength: Math.ceil(grid.count / columns) * cellHeight - metrics.libraryGap + 2 * ringRoom
    readonly property real lastScroll: Math.max(0, gridLength - grid.height)
    // Where the grid must end, on a wide screen under the row that is cut.
    readonly property real gridRoom: (metrics.narrow ? metrics.libraryNameTop - metrics.space3 + ringRoom : metrics.contentBottom) - grid.y
    // The rows that show in full.
    readonly property int fullRows: Math.floor((gridRoom - 2 * ringRoom + metrics.libraryGap) / cellHeight)
    // Where the first tile is.
    readonly property real firstTop: grid.y + ringRoom
    readonly property int pageRows: Math.max(1, fullRows)
    readonly property int pages: Math.ceil(grid.count / (columns * pageRows))
    readonly property real pageHeight: pageRows * cellHeight

    // A finger starts to move the grid; it left it, with the focused tile in full view or not.
    signal scrollStarted
    signal scrollEnded(bool showsFocused)

    function itemAt(index: int): Item {
        return grid.itemAtIndex(index);
    }

    // The focused row stays fully visible, with part of the next row
    // showing below it when there is one; or its page.
    function followFocus() {
        // There is no row to scroll to while the window has no size yet.
        if (shell.focusHidden || !isFinite(lastScroll) || grid.width <= 0 || grid.height <= 0)
            return;
        if (metrics.narrow) {
            grid.scroll = Math.floor(focusIndex / (columns * pageRows)) * pageHeight;
            return;
        }
        const top = Math.floor(focusIndex / columns) * cellHeight;
        const bottom = top + tileHeight + 2 * ringRoom;
        const peek = metrics.libraryGap + tileHeight / 2;
        let target = grid.scroll;
        if (bottom + peek - target > grid.height)
            target = bottom + peek - grid.height;
        if (top - target < 0)
            target = top;
        grid.scroll = Math.min(target, lastScroll);
    }

    // A tile added before the focused one may add a grid row.
    onLastScrollChanged: Qt.callLater(followFocus)
    onPageRowsChanged: followFocus()
    onFocusIndexChanged: followFocus()

    Connections {
        target: root.shell

        // A press shows the focus again; a scroll that ends stays there.
        function onFocusHiddenChanged() {
            if (!root.shell.touchActs)
                root.followFocus();
        }
    }

    GridView {
        id: grid

        property real scroll: 0
        readonly property real shownScroll: contentY + topMargin
        property bool scrolled: false

        // The finger moves the grid from where it is, and leaves it there.
        function keepScroll() {
            scrolled = true;
            scroll = shownScroll;
            scrolled = false;
        }

        // The page that shows most of itself.
        function shownPage(): int {
            return Math.max(0, Math.min(root.pages - 1, Math.round(shownScroll / root.pageHeight)));
        }

        y: (root.tabbed || root.metrics.narrow ? root.metrics.tabbedContentTop : root.metrics.marginTop + root.metrics.statusBarHeight + root.metrics.space6) - root.ringRoom
        height: root.metrics.narrow ? root.pageRows * root.cellHeight - root.metrics.libraryGap + 2 * root.ringRoom : root.gridRoom
        anchors.left: parent.left
        anchors.leftMargin: root.metrics.marginX - root.ringRoom
        width: root.columns * root.cellWidth + 2 * root.ringRoom
        leftMargin: root.ringRoom
        topMargin: root.ringRoom
        // The last page of a narrow screen is as high as the others.
        bottomMargin: root.ringRoom - root.metrics.libraryGap + (root.metrics.narrow ? root.pages * root.pageHeight - Math.ceil(count / root.columns) * root.cellHeight : 0)
        clip: true
        interactive: root.active && (root.finger?.scrolls(grid) ?? false)
        boundsBehavior: Flickable.StopAtBounds
        onInteractiveChanged: if (!interactive)
            cancelFlick()
        onMovementStarted: {
            keepScroll();
            root.scrollStarted();
        }
        onMovementEnded: {
            keepScroll();
            if (!root.shell.touchActs)
                return;
            const settled = root.metrics.narrow ? shownPage() * root.pageHeight : scroll;
            const top = Math.floor(root.focusIndex / root.columns) * root.cellHeight;
            scroll = settled;
            root.scrollEnded(top >= settled && top + root.tileHeight + 2 * root.ringRoom <= settled + height);
        }
        cellWidth: root.cellWidth
        cellHeight: root.cellHeight
        currentIndex: root.focusIndex
        highlightFollowsCurrentItem: false
        contentY: scroll - topMargin
        transform: Nudge {
            id: nudge

            metrics: root.metrics
        }

        Behavior on scroll {
            enabled: !Motion.reduced && !grid.scrolled

            SpringAnimation {
                spring: Tokens.scrollSpring
                damping: Tokens.scrollDamping
            }
        }
    }

    Connections {
        target: root.shell
        enabled: root.active

        function onBoundaryReached(direction) {
            nudge.play(direction);
        }

        function onLetterReached(letter) {
            jump.show(letter);
        }
    }

    ScrollFade {
        anchors.bottom: grid.bottom
        width: parent.width
        visible: !root.metrics.narrow
        metrics: root.metrics
        hidden: root.lastScroll - grid.shownScroll
    }

    JumpLetter {
        id: jump

        y: grid.y
        width: parent.width
        height: grid.height
        metrics: root.metrics
    }

    ScrollIndicator {
        visible: !root.metrics.narrow && total > shown
        x: root.width - root.metrics.marginX + root.metrics.space4
        y: grid.y
        height: grid.height
        metrics: root.metrics
        total: root.gridLength
        shown: grid.height
        from: grid.shownScroll
    }

    Row {
        id: line

        readonly property real room: (root.metrics.narrow ? root.width - root.metrics.marginX : root.hintsLeft - root.metrics.space5) - x

        x: root.metrics.marginX
        y: root.metrics.narrow ? root.metrics.libraryNameTop : root.height - root.metrics.marginBottom - (root.metrics.glyphSize + height) / 2
        // What is told of the tile keeps its room beside a long name.
        readonly property real factsRoom: told.text === "" || told.implicitWidth > room / 2 ? 0 : told.implicitWidth + spacing

        spacing: root.metrics.space5

        UiText {
            id: name

            width: Math.min(implicitWidth, line.room - line.factsRoom)
            metrics: root.metrics
            textStyle: root.metrics.narrow ? UiText.Body : UiText.Label
            elide: Text.ElideRight
            text: root.name
        }

        UiText {
            id: told

            anchors.baseline: name.baseline
            // A word cut short tells nothing.
            visible: text !== "" && width >= implicitWidth
            width: Math.min(implicitWidth, line.room - name.width - line.spacing)
            metrics: root.metrics
            textStyle: UiText.Label
            color: Tokens.textSecondary
            elide: Text.ElideRight
            text: root.facts
        }
    }

    UiText {
        visible: root.metrics.narrow && root.pages > 1
        x: root.metrics.marginX
        y: root.height - root.metrics.marginBottom - (root.metrics.glyphSize + height) / 2
        metrics: root.metrics
        textStyle: UiText.Label
        color: Tokens.textSecondary
        //: Games or pictures, in pages: %1 is the one that shows, and %2 how many there are.
        text: qsTr("Page %1 of %2").arg(grid.shownPage() + 1).arg(root.pages)
    }
}
