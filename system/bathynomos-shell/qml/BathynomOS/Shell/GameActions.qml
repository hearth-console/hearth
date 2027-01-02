import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// The icon and the name of each thing that can be done with one game or app.
QtObject {
    id: root

    required property ShellController shell
    readonly property int game: shell.optionsGame
    readonly property var title: shell.optionTitle
    readonly property bool app: shell.titleIsApp(game)
    readonly property bool favourite: title.favourite ?? false
    // Whether the console cannot run it.
    readonly property bool beyond: title.runs === false && game !== shell.suspendedGame

    // Whether it lacks the system software of its console.
    readonly property bool lacksSoftware: title.lacksSystemSoftware === true && !beyond && game !== shell.suspendedGame

    function icon(entry) {
        switch (entry) {
        case Shell.ImportSystemSoftwareOption:
            return "download-simple";
        case Shell.FavouriteOption:
            return "star";
        case Shell.ButtonsOption:
            return "game-controller";
        case Shell.EarlierSavesOption:
            return "clock-counter-clockwise";
        case Shell.SendOption:
            return "paper-plane-tilt";
        case Shell.MoveOption:
            return "hard-drive";
        case Shell.AdditionsOption:
            return "plus";
        case Shell.CloseOption:
            return "x";
        case Shell.RemoveOption:
            return "trash";
        case Shell.AchievementsOption:
            return "trophy";
        default:
            return "play";
        }
    }

    // One or two words: that of a round button is under it.
    function label(entry) {
        switch (entry) {
        case Shell.ImportSystemSoftwareOption:
            //: Opens the import from a USB drive, for the system software that a game needs.
            return qsTr("Import");
        case Shell.FavouriteOption:
            //: On for a game that the player marked as a favourite.
            return qsTr("Favourite");
        case Shell.ButtonsOption:
            //: Where the buttons of a game are on the controller.
            return qsTr("Buttons");
        case Shell.EarlierSavesOption:
            //: The button that opens the page "Earlier saves" of a game.
            return qsTr("Earlier saves");
        case Shell.SendOption:
            //: Sends the game whose page is open to another console.
            return qsTr("Send");
        case Shell.MoveOption:
            //: Moves the game or the app whose page is open to another drive.
            return qsTr("Move");
        case Shell.AdditionsOption:
            //: Opens the list of the updates and add-ons that a game got since it was imported.
            return qsTr("Updates");
        case Shell.CloseOption:
            //: Closes the game or the app whose page is open.
            return qsTr("Close");
        case Shell.RemoveOption:
            //: Removes the game or the app whose page is open from the console.
            return qsTr("Remove");
        case Shell.AchievementsOption:
            return Strings.achievements;
        default:
            return game === shell.suspendedGame ? qsTr("Resume") : app ? qsTr("Open") : qsTr("Play");
        }
    }

    // What A does on the entry at this place of `optionEntries`.
    function hint(index) {
        const entries = shell.optionEntries;
        switch (entries[index]) {
        case Shell.PlayOption:
        case Shell.ImportSystemSoftwareOption:
            return label(entries[index]);
        case Shell.FavouriteOption:
            return favourite ? qsTr("Remove from favourites") : qsTr("Add to favourites");
        case Shell.MoveOption:
            return Strings.moveTo(shell, shell.optionPlaces[index - entries.indexOf(Shell.MoveOption)]);
        default:
            return qsTr("Choose");
        }
    }
}
