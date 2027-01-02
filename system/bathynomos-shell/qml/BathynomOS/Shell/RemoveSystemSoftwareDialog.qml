import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// Removing the system software that the player brought, over Settings.
QuestionDialog {
    id: root

    shown: shell.homeDialog === Shell.RemoveSystemSoftwareDialog
    focusIndex: shell.homeDialogFocus
    //: A button: removes the system software of a console.
    confirmation: qsTr("Remove")

    DialogHeader {
        width: parent.width
        metrics: root.metrics
        title: qsTr("Remove the system software?")
        subtitle: Strings.consoles(root.shell.systemSoftware)
    }

    UiText {
        width: parent.width
        metrics: root.metrics
        color: Tokens.textSecondary
        wrapMode: Text.Wrap
        text: qsTr("The games that need it won't start until you copy it from your own console again.")
    }
}
