pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// Notices, top right of the primary output, newest on top, all as wide as the
// widest, and the level indicator, which replaces them while it shows. The
// window never takes focus. A notice that goes fades out, as the indicator
// does; once nothing shows, `cleared` lets the host hide the window. Around a
// sleep, the ball covers everything here: this layer is the topmost.
Item {
    id: root

    required property ShellController shell
    // Of the panel it is on, in millimetres; 0 on an external screen.
    property real panelHeight: Panels.height(Screen.name, shell.builtInPanels)

    signal cleared

    // A nudge of the indicator still fading in, which plays once it is seen.
    property int nudgeOwed: -1

    // Brings the shown notices in line with the controller's, keyed by the
    // subject, so that a notice whose subject stays changes its text in
    // place.
    function sync() {
        const notices = shell.notices;
        for (let i = shown.count - 1; i >= 0; --i) {
            if (!notices.some(notice => notice.subject === shown.get(i).subject))
                shown.remove(i);
        }
        notices.forEach((notice, i) => {
            let at = -1;
            for (let j = 0; j < shown.count; ++j) {
                if (shown.get(j).subject === notice.subject)
                    at = j;
            }
            if (at < 0) {
                shown.insert(i, {
                    subject: notice.subject,
                    kind: notice.kind,
                    tone: notice.tone,
                    name: notice.name,
                    app: notice.app,
                    count: notice.count,
                    others: notice.others,
                    picture: notice.picture.toString()
                });
                return;
            }
            if (at !== i)
                shown.move(at, i, 1);
            shown.setProperty(i, "kind", notice.kind);
            shown.setProperty(i, "tone", notice.tone);
            shown.setProperty(i, "name", notice.name);
            shown.setProperty(i, "app", notice.app);
            shown.setProperty(i, "count", notice.count);
            shown.setProperty(i, "others", notice.others);
            shown.setProperty(i, "picture", notice.picture.toString());
        });
    }

    function clearIfEmpty() {
        if (shown.count === 0 && list.slots === 0 && indicator.opacity === 0 && !eye.visible && eye.phase === Shell.EyeAway)
            root.cleared();
    }

    Component.onCompleted: sync()
    onStateChanged: {
        if (state !== "level")
            nudgeOwed = -1;
    }

    Connections {
        target: root.shell

        function onNoticesChanged() {
            root.sync();
        }

        function onLevelBoundaryReached(direction) {
            // Quick access nudges its own row.
            if (!root.shell.indicatorShown)
                return;
            if (indicator.opacity < 1)
                root.nudgeOwed = direction;
            else
                nudge.play(direction);
        }
    }

    states: State {
        name: "level"
        when: root.shell.indicatorShown

        PropertyChanges {
            indicator.opacity: 1
            list.opacity: 0
        }
    }
    transitions: [
        Transition {
            to: "level"

            SequentialAnimation {
                NumberAnimation {
                    property: "opacity"
                    duration: Tokens.durationFast
                    easing.type: Tokens.easingEnter
                }
                ScriptAction {
                    script: {
                        if (root.nudgeOwed >= 0)
                            nudge.play(root.nudgeOwed);
                        root.nudgeOwed = -1;
                    }
                }
            }
        },
        Transition {
            from: "level"

            SequentialAnimation {
                ParallelAnimation {
                    NumberAnimation {
                        target: indicator
                        property: "opacity"
                        duration: Tokens.durationBase
                        easing.type: Tokens.easingExit
                    }
                    NumberAnimation {
                        target: list
                        property: "opacity"
                        duration: Tokens.durationBase
                        easing.type: Tokens.easingEnter
                    }
                }
                ScriptAction {
                    script: root.clearIfEmpty()
                }
            }
        }
    ]

    Metrics {
        id: metrics

        viewWidth: root.width
        viewHeight: root.height
        panelHeight: root.panelHeight
        uiScale: root.shell.uiScale
    }

    ListModel {
        id: shown
    }

    ListView {
        id: list

        // The notices on screen, those fading out included: the view destroys
        // the delegate of a removed notice once its transition has ended.
        property int slots: 0

        // Left of quick access while it is open in a panel.
        readonly property real rightEdge: root.width - (root.shell.screen === Shell.QuickAccess && !metrics.narrow ? metrics.overlayPanelWidth + metrics.space4 : metrics.marginX)

        x: rightEdge - width
        y: metrics.marginTop
        width: {
            let widest = 0;
            for (const slot of contentItem.children) {
                if (slot.natural !== undefined)
                    widest = Math.max(widest, slot.natural);
            }
            return widest;
        }
        height: root.height - y
        interactive: false
        spacing: metrics.space2
        model: shown

        remove: Transition {
            NumberAnimation {
                property: "opacity"
                to: 0
                // Under the level indicator it goes unseen.
                duration: root.state === "level" ? 0 : Tokens.durationBase
                easing.type: Tokens.easingExit
            }
        }
        displaced: Transition {
            NumberAnimation {
                property: "y"
                duration: Motion.reduced ? 0 : Tokens.durationBase
                easing.type: Tokens.easingMove
            }
        }

        delegate: Item {
            id: slot

            required property int kind
            required property int tone
            required property string name
            required property int count
            required property int others
            // The file of the picture of an achievement; empty without one.
            required property string picture

            readonly property string iconName: {
                switch (kind) {
                case Shell.Updated:
                    return "check";
                case Shell.AchievementUnlocked:
                    return "trophy";
                case Shell.NowOnThisScreen:
                case Shell.NowOnExternalScreen:
                case Shell.NowOnDisplay:
                case Shell.SwitchFailed:
                    return "monitor";
                case Shell.SoundOnSpeakers:
                case Shell.SoundOnHeadphones:
                case Shell.SoundOnTv:
                case Shell.SoundOnDevice:
                    return "speaker-high";
                case Shell.GameBeyondConsole:
                case Shell.ControllerDisconnected:
                    return "game-controller";
                case Shell.HomeDeviceAdded:
                case Shell.HomeDeviceRemoved:
                case Shell.TakenOutOfHome:
                case Shell.HomeNotChanged:
                case Shell.SaveOnItsWay:
                case Shell.ReceiverIsOff:
                    return "devices";
                case Shell.GameComes:
                case Shell.GameProposed:
                case Shell.GameMadeReady:
                case Shell.GameSent:
                case Shell.GameDeclined:
                case Shell.GameAlreadyThere:
                case Shell.GameBeyondReceiver:
                case Shell.GameNotSent:
                case Shell.GameStays:
                    return "paper-plane-tilt";
                case Shell.NetworkNeedsAccount:
                case Shell.NetworkTooOld:
                case Shell.WifiBlocked:
                case Shell.WifiLacksFiles:
                    return "wifi-high";
                case Shell.PictureSaved:
                    return "images";
                case Shell.WaitForCopy:
                case Shell.ConnectUsbDrive:
                case Shell.PicturesCopied:
                case Shell.PicturesCopiedDriveInUse:
                case Shell.PicturesNotCopied:
                case Shell.PicturesNotCopiedDriveInUse:
                case Shell.NoRoomToCopy:
                case Shell.DriveReadOnly:
                case Shell.DriveBusy:
                case Shell.DriveRemovedDuringCopy:
                    return "usb";
                case Shell.PictureNotSavedStorageFull:
                case Shell.NotSavedStorageFull:
                case Shell.StorageAlmostFull:
                case Shell.StorageFilled:
                case Shell.DriveRemovedInGame:
                case Shell.ConnectDrive:
                case Shell.DriveReady:
                case Shell.DriveNotPrepared:
                case Shell.DriveEjected:
                case Shell.DriveNotEjected:
                case Shell.DriveNotForgotten:
                case Shell.GamesDriveUnreadable:
                case Shell.WaitForDrive:
                case Shell.WaitForMove:
                    return "hard-drive";
                case Shell.GamesToImport:
                case Shell.ProgramFound:
                case Shell.ProgramsToInstall:
                case Shell.CataloguesToAdd:
                case Shell.RecipeBusy:
                case Shell.RecipeUnreadable:
                case Shell.RecipeLacksDownload:
                case Shell.RecipeLacksFile:
                case Shell.RecipeUnderWay:
                case Shell.RecipeInstalled:
                case Shell.RecipeOtherKind:
                case Shell.RecipeOpen:
                case Shell.RecipeNoRoom:
                case Shell.RecipeOutdated:
                case Shell.RecipeWithdrawn:
                case Shell.NothingToSupply:
                case Shell.CatalogueUnanswered:
                case Shell.RecipeNotGiven:
                case Shell.RecipeTooRecent:
                case Shell.RecipeNotDownloaded:
                case Shell.CatalogueNotAdded:
                case Shell.BeingInstalled:
                case Shell.BeingMoved:
                case Shell.GameMoved:
                case Shell.NoRoomToMove:
                case Shell.NoGamesFound:
                case Shell.DriveRemoved:
                case Shell.RemovedDuringImport:
                case Shell.ImportFinished:
                case Shell.GamesUpdated:
                case Shell.TransferAdded:
                case Shell.NotEnoughSpace:
                case Shell.EngineRefused:
                case Shell.NoFileChosen:
                case Shell.FilesImported:
                case Shell.FilesInterrupted:
                case Shell.EngineTakesGamesOf:
                case Shell.EngineReady:
                case Shell.EngineNotAdded:
                case Shell.EngineDriveRemoved:
                case Shell.NothingSelected:
                case Shell.WaitForImport:
                case Shell.WaitForUpdate:
                case Shell.WaitForInstallation:
                case Shell.WaitForEngine:
                case Shell.UpdateFound:
                case Shell.UpdateOnline:
                case Shell.AppUpdate:
                case Shell.AppUpdates:
                case Shell.UpdateReady:
                    return "download-simple";
                case Shell.ConnectToUpdate:
                case Shell.ConnectToInstall:
                case Shell.BatteryLow:
                case Shell.BatteryAlmostEmpty:
                    return "battery-low";
                case Shell.Charging:
                    return "battery-charging";
                case Shell.Charged:
                    return "battery-full";
                default:
                    return tone === Shell.WarningTone ? "warning" : "warning-circle";
                }
            }

            readonly property real natural: Math.min(metrics.noticeMaxWidth, list.rightEdge - metrics.marginX, notice.implicitWidth)

            width: list.width
            height: notice.height

            Component.onCompleted: ++list.slots
            Component.onDestruction: {
                --list.slots;
                root.clearIfEmpty();
            }

            Notice {
                id: notice

                // The list places the slot; the notice drops inside it.
                SpringAnimation on y {
                    running: !Motion.reduced
                    from: -metrics.noticeDrop
                    to: 0
                    spring: Tokens.liftSpring
                    damping: Tokens.liftDamping
                    epsilon: metrics.travelEpsilon
                }
                NumberAnimation on opacity {
                    from: 0
                    to: 1
                    duration: Tokens.durationBase
                    easing.type: Tokens.easingEnter
                }

                width: parent.width
                metrics: metrics
                icon: slot.iconName
                tone: slot.tone
                player: slot.kind === Shell.ControllerConnected ? slot.count : 0
                picture: slot.picture !== "" ? slot.picture : null
                text: Strings.notice(slot.kind, slot.name, slot.app, slot.count, slot.others)
            }
        }
    }

    LevelIndicator {
        id: indicator

        readonly property bool ofVolume: root.shell.indicatorLevel === Shell.VolumeLevel

        x: root.width - metrics.marginX - width
        y: metrics.marginTop
        opacity: 0
        metrics: metrics
        level: root.shell.indicatorPercent
        muted: root.shell.indicatorMuted
        icon: {
            if (!ofVolume)
                return "sun";
            return muted || level <= 0 ? "speaker-x" : "speaker-high";
        }
        transform: Nudge {
            id: nudge

            metrics: metrics
        }
    }

    SleepEye {
        id: eye

        anchors.fill: parent
        metrics: metrics
        phase: root.shell.eyePhase
        onPhaseChanged: root.clearIfEmpty()
        onVisibleChanged: root.clearIfEmpty()
    }
}
