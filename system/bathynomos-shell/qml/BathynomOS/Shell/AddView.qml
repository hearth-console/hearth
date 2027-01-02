pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// The page "Add": the places games and apps come from.
Item {
    id: root

    required property ShellController shell
    required property Metrics metrics
    // Whether the focused element is drawn focused.
    required property bool showsFocus
    // Whether the screen has the focus, and its edges answer.
    property bool active: false

    readonly property var hints: [
        {
            button: HintBar.Back,
            label: qsTr("Back")
        },
        {
            button: HintBar.Accept,
            label: qsTr("Choose")
        }
    ]

    // The icons give their place to the labels in a narrow window.
    function icon(row: int): string {
        if (stage.controlWidth < metrics.buttonStackWidth)
            return "";
        switch (row) {
        case Shell.TransfersRow:
            return "download-simple";
        case Shell.BathynomosAppsRow:
            return "squares-four";
        case Shell.AllMyGamesRow:
            return "devices";
        case Shell.CataloguesRow:
            return "books";
        default:
            return "usb";
        }
    }

    function label(row: int): string {
        switch (row) {
        case Shell.TransfersRow:
            return Strings.downloads;
        case Shell.BathynomosAppsRow:
            return Strings.bathynomosApps;
        case Shell.AllMyGamesRow:
            return Strings.allMyGames;
        case Shell.CataloguesRow:
            //: A row of the page "Add": opens the lists of games and apps that other people publish.
            return qsTr("Catalogues");
        default:
            return qsTr("USB drive");
        }
    }

    function value(row: int): string {
        if (row === Shell.TransfersRow)
            return shell.downloadShare >= 0 ? Strings.percent(shell.downloadShare) : "";
        if (row === Shell.AllMyGamesRow)
            return shell.elsewhereGames.length > 0 ? Strings.gameCount(shell.elsewhereGames.length) : "";
        if (row !== Shell.UsbDriveRow)
            return "";
        if (shell.addNewGames < 0)
            return "";
        if (shell.addNewGames === 0 && shell.addSystemSoftware)
            return Strings.systemSoftware;
        if (shell.addNewGames === 0 && shell.addPrograms > 0)
            return Strings.toInstall(shell.addPrograms);
        const catalogues = shell.catalogues.filter(catalogue => catalogue.standing === Shell.CatalogueOnDrive).length;
        if (shell.addNewGames === 0 && catalogues > 0)
            return Strings.toAdd(catalogues);
        return shell.addNewGames === 0 ? qsTr("No new games") : qsTr("%Ln new games", "", shell.addNewGames);
    }

    StageTemplate {
        id: stage

        anchors.fill: parent
        shell: root.shell
        metrics: root.metrics
        active: root.active
        //: The title of the page that brings games to the console.
        title: qsTr("Add")
        body: qsTr("Choose where your games and apps come from.")

        Column {
            y: root.metrics.stageControlY(parent.height, height)

            Repeater {
                model: root.shell.addRows

                delegate: MenuRow {
                    required property int index
                    required property int modelData

                    width: stage.controlWidth
                    metrics: root.metrics
                    icon: root.icon(modelData)
                    text: root.label(modelData)
                    value: root.value(modelData)
                    opensPage: true
                    focused: root.showsFocus && index === root.shell.addFocus
                }
            }
        }
    }
}
