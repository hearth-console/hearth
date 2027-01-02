pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// One game or app: its cover, what the console knows of it, and what can be done
// with it.
Item {
    id: root

    required property ShellController shell
    required property Metrics metrics
    // Whether the page has the focus, and its edges answer.
    required property bool active
    // The game whose cover is away from its place; -1 for none.
    required property int away
    readonly property var title: shell.optionTitle
    // Those of the line, without what the game holds under it.
    readonly property list<int> entries: shell.optionEntries.filter(entry => entry !== Shell.AchievementsOption)
    readonly property bool holds: entries.length < shell.optionEntries.length
    readonly property bool inHeld: holds && shell.optionFocus === entries.length
    readonly property alias tile: item.tile
    // What the button does: plays the game, or imports what it needs; none for a game that
    // the console cannot run.
    readonly property bool hasMain: [Shell.PlayOption, Shell.ImportSystemSoftwareOption].includes(entries[0])
    readonly property var hints: {
        const back = {
            button: HintBar.Back,
            label: qsTr("Back")
        };
        return shell.optionFocus < 0 ? [back] : [back,
            {
                button: HintBar.Accept,
                label: actions.hint(shell.optionFocus)
            }
        ];
    }

    // Where the recipe of a program came from.
    function origin(): string {
        if (title.ofBathynomos)
            return "BathynomOS";
        //: Who offers a game or an app: this, "BathynomOS" or the name of a catalogue.
        return title.catalogue === "" ? qsTr("USB drive") : title.catalogue;
    }

    // What the game has to say, if anything.
    function standing(): list<string> {
        if (actions.beyond)
            return [Strings.beyond];
        if (actions.lacksSoftware)
            return [qsTr("Needs the system software of its console")];
        return title.slow === true ? [Strings.slow] : [];
    }

    GameActions {
        id: actions

        shell: root.shell
    }

    ItemPage {
        id: item

        anchors.fill: parent
        metrics: root.metrics
        name: actions.game >= 0 ? root.shell.titleName(actions.game) : ""
        cover: actions.game >= 0 ? root.shell.titleCover(actions.game) : ""
        paused: actions.game >= 0 && actions.game === root.shell.suspendedGame
        unreachable: root.shell.awayGames.includes(actions.game)
        away: actions.game >= 0 && actions.game === root.away
        spinner: actions.game >= 0 && actions.game === root.shell.spinnerGame
        facts: {
            if (actions.game < 0)
                return [];
            // What may be cut short comes last: the address of a catalogue or a version can be long.
            const size = Strings.size(root.title.size);
            //: %1 is the version of a game, as its makers write it.
            const version = root.shell.gameVersion !== "" ? qsTr("Version %1").arg(root.shell.gameVersion) : "";
            const origin = (root.title.program ? [size, root.origin()] : [Strings.platform(root.title.system, root.title.systemName), size, version]).filter(fact => fact !== "").join(" · ");
            const state = root.standing();
            const played = Strings.playedLines(actions.app, root.title.playSeconds, root.title.lastPlayed);
            if (root.metrics.itemBeside)
                return [played.join(" · "), origin, ...state].filter(fact => fact !== "");
            //: %1 is the day a game or an app was added to the console, such as "Today" or "18 Jul 2026".
            const added = qsTr("Added: %1").arg(WallClock.day(root.title.added, WallClock.today));
            // What the game holds takes the height of the last two.
            return [origin, ...state, ...(root.holds ? played.slice(0, 1) : [...played, added])].filter(fact => fact !== "");
        }
        action: root.hasMain ? actions.label(root.entries[0]) : ""
        icon: actions.icon(root.entries[0])
        others: root.entries.slice(root.hasMain ? 1 : 0).map(entry => ({
                    icon: entry === Shell.FavouriteOption && actions.favourite ? "check" : actions.icon(entry),
                    text: actions.label(entry)
                }))
        held: root.holds ? actions.label(Shell.AchievementsOption) : ""
        heldIcon: actions.icon(Shell.AchievementsOption)
        heldValue: root.holds ? Strings.outOf(root.shell.gameAchievementCounts.unlocked, root.shell.gameAchievementCounts.total) : ""
        heldFocused: root.active && root.inHeld
        focusIndex: root.active && !root.inHeld ? root.shell.optionFocus + (root.hasMain ? 0 : 1) : -1
    }

    Connections {
        target: root.shell
        enabled: root.active

        function onBoundaryReached(direction) {
            item.nudge(direction);
        }
    }
}
