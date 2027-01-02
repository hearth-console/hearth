pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// The pictures taken in games, as a grid under the status bar, the newest first,
// with the game and the time of the focused one under it.
Item {
    id: root

    required property ShellController shell
    required property Metrics metrics
    // Whether the focused tile is drawn focused.
    required property bool showsFocus
    // The left edge of the hints, whose line the title is on.
    required property real hintsLeft
    // Whether the page has the focus, and its edges answer.
    property bool active: false

    readonly property int pictures: shell.albumPictures
    readonly property bool unreadable: shell.albumState === Shell.AlbumUnreadable
    readonly property alias empty: stage.visible
    // What the album says of a picture may change with its contents.
    readonly property int revision: shell.albumRevision
    readonly property var hints: {
        const back = {
            button: HintBar.Back,
            label: shell.albumSelecting ? Strings.cancel : qsTr("Back")
        };
        if (unreadable)
            return [back,
                {
                    button: HintBar.Accept,
                    label: stage.action
                }
            ];
        if (pictures === 0)
            return [back];
        const options = {
            button: HintBar.Menu,
            label: qsTr("Options")
        };
        const accept = {
            button: HintBar.Accept,
            label: !shell.albumSelecting ? qsTr("Open") : shell.albumPicked[shell.albumFocus] ? qsTr("Deselect") : qsTr("Select")
        };
        if (shell.albumSelecting && !shell.albumPicked.includes(true))
            return [back, accept];
        return metrics.narrow ? [options, accept] : [options, back, accept];
    }

    function layOut() {
        shell.setAlbumLayout(grid.columns, grid.pageRows);
    }

    Component.onCompleted: layOut()

    // One more or one less at the end when their number changes: a tile that
    // stays takes its next picture from the one beside it, already read.
    ListModel {
        id: slots

        readonly property int wanted: root.pictures

        function fill() {
            while (count < wanted)
                append({});
            if (count > wanted)
                remove(wanted, count - wanted);
        }

        onWantedChanged: fill()
        Component.onCompleted: fill()
    }

    TileGrid {
        id: grid

        readonly property string when: {
            void root.revision;
            return root.pictures > 0 ? Strings.moment(root.shell.albumMoment(focusIndex)) : "";
        }

        anchors.fill: parent
        visible: !root.empty
        shell: root.shell
        metrics: root.metrics
        hintsLeft: root.hintsLeft
        focusIndex: root.shell.albumFocus
        name: {
            void root.revision;
            const title = root.pictures > 0 ? root.shell.albumTitle(focusIndex) : "";
            return title !== "" ? title : when;
        }
        facts: name !== when ? when : ""
        tabbed: false
        tileRoom: root.metrics.captureTile
        tileShape: 9 / 16
        active: root.active && !root.empty
        onColumnsChanged: root.layOut()
        onPageRowsChanged: root.layOut()
        model: slots

        delegate: Item {
            id: cell

            required property int index

            z: tile.focused ? 1 : 0
            width: grid.cellWidth
            height: grid.cellHeight

            CaptureTile {
                id: tile

                width: grid.tile
                height: grid.tileHeight
                metrics: root.metrics
                picture: {
                    void root.revision;
                    return root.shell.albumThumbnail(cell.index);
                }
                picking: root.shell.albumSelecting
                picked: root.shell.albumPicked[cell.index] ?? false
                focused: root.showsFocus && cell.index === root.shell.albumFocus
                transform: Lift {
                    target: tile
                    focused: tile.focused
                    focusScale: Tokens.tileFocusScale
                }
            }
        }
    }

    // On the line of the title, since the hints have no room for a fourth.
    Row {
        visible: root.pictures > 0 && !root.shell.albumSelecting && root.shell.buttonLabels !== Controller.Remote
        anchors.right: parent.right
        anchors.rightMargin: root.metrics.marginX
        y: root.metrics.marginTop + (root.metrics.statusBarHeight - height) / 2
        spacing: root.metrics.hintGlyphGap

        ControllerGlyph {
            place: Controller.TopButton
            buttonLabels: root.shell.buttonLabels
            size: root.metrics.glyphSize
            color: Tokens.textPrimary
        }

        UiText {
            anchors.verticalCenter: parent.verticalCenter
            metrics: root.metrics
            textStyle: UiText.Label
            //: What a button does: starts choosing several pictures.
            text: qsTr("Select")
        }
    }

    Spinner {
        anchors.centerIn: parent
        visible: root.shell.albumState === Shell.AlbumReadingSlowly
        metrics: root.metrics
    }

    StageTemplate {
        id: stage

        anchors.fill: parent
        visible: root.unreadable || root.shell.albumState === Shell.AlbumRead && root.pictures === 0
        shell: root.shell
        metrics: root.metrics
        active: root.active && visible
        icon: "images"
        title: root.unreadable ? qsTr("The album can't be read") : qsTr("No pictures yet")
        //: R1 is the button above the right trigger of a controller.
        body: root.unreadable ? "" : qsTr("While you play, press the capture button of the controller, press R1 while holding HOME, or hold HOME and choose “Take a picture”.")
        action: root.unreadable ? qsTr("Try again") : ""
        actionFocused: root.showsFocus
    }
}
