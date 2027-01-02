pragma Singleton

import QtQuick
import BathynomOS.Design
import BathynomOS.Shell

// Interface strings built from state values.
QtObject {
    id: root

    // In percent; empty while there is nothing to adjust.
    function level(percent, muted) {
        if (percent < 0)
            return "";
        return muted ? root.muted : String(percent);
    }

    //: In place of the volume while the sound is off.
    readonly property string muted: qsTr("Muted")
    readonly property string cancel: qsTr("Cancel")
    readonly property string manageStorage: qsTr("Manage storage")
    //: Closes the on-screen keyboard, over a program.
    readonly property string close: qsTr("Close")
    //: The name of a player who chose none: %1 is a number, from 1.
    readonly property string defaultName: qsTr("Profile %1")
    //: The panel, and the button that opens it, for the order and the filters of the library.
    readonly property string sortAndFilter: qsTr("Sort and filter")
    readonly property string whoPlays: qsTr("Who's playing?")
    readonly property string noneMatches: qsTr("No games match these filters.")
    //: The games of all the consoles of the player, that this one does not have.
    readonly property string allMyGames: qsTr("All my games")
    //: A game that needs more than the console has.
    readonly property string beyond: qsTr("Can't run on this console")
    //: An engine that BathynomOS cannot run, or a game that nothing on the console runs.
    readonly property string unusable: qsTr("Can't be used")
    readonly property string slow: qsTr("Runs slower than it should on this console")
    //: What a game rewards the player for, such as "Finish the first level".
    readonly property string achievements: qsTr("Achievements")
    //: The page of all the games and apps.
    readonly property string library: qsTr("Library")
    //: The apps that the makers of the console make for it.
    readonly property string bathynomosApps: qsTr("BathynomOS apps")
    //: The version of an app that a USB drive or a download brings is no longer the one offered.
    readonly property string newerNeeded: qsTr("A newer version is needed")
    //: The makers of the console took back an app that a USB drive or a download brings.
    readonly property string withdrawn: qsTr("No longer offered")
    //: A file or a catalogue is made for a later version of the system of the console.
    readonly property string needsNewerBathynomos: qsTr("Needs a system update")
    //: Of an update or an add-on whose game the player does not have.
    readonly property string gameMissing: qsTr("Its game isn't on the console")
    readonly property string notDownloaded: qsTr("Couldn't be downloaded")
    //: A program that a recipe installs, or an engine that the player adds.
    readonly property string usesNetwork: qsTr("Uses the network.")
    readonly property string enterName: qsTr("Enter a name")
    //: Beside the button that types: held on a letter, it shows its accented forms.
    readonly property string holdForAccents: qsTr("Hold for accents")

    //: Closes the questions that a game asks before it installs, which gives up installing it.
    readonly property string stopInstalling: qsTr("Stop installing")
    // `text` with `values` in place of %1, %2 and so on. Unlike those of
    // arg(), a value stays as it is when it has such a marker itself, as the
    // name of a file or of a device can.
    function filled(text, values) {
        return text.replace(/%([1-9])/g, (marker, place) => values[place - 1] ?? marker);
    }

    //: The page of the console's copyright, warranty and trademarks, in About.
    readonly property string legalNotices: qsTr("Legal notices")
    //: The list, in About, of the software that the console is made of, with their licences.
    readonly property string licences: qsTr("Open-source licences")
    readonly property string severalLicences: qsTr("Several licences")
    //: In place of the name of a licence that no other software uses.
    readonly property string ownLicence: qsTr("Its own licence")

    // The licence of a component, in a word. `licences` are SPDX expressions, which
    // all apply.
    function licence(licences) {
        if (licences.length !== 1 || / (AND|OR) /.test(licences[0]))
            return severalLicences;
        return licences[0].startsWith("LicenseRef-") ? ownLicence : licences[0];
    }

    // All of them.
    function allLicences(licences) {
        return [...new Set(licences.map(terms => terms.replace(/LicenseRef-[\w.-]+/g, ownLicence)))].join(", ");
    }

    // How many achievements of a game are unlocked, or how far the player is in one.
    function outOf(done, total) {
        //: %L1 out of %L2, such as "12 of 40" achievements.
        return qsTr("%L1 of %L2").arg(done).arg(total);
    }

    function number(count) {
        return "%L1".arg(count);
    }

    // The day the player unlocked an achievement; empty when it is not known.
    function unlockDay(achievement) {
        return achievement.unlocked > 0 ? WallClock.day(achievement.unlocked, WallClock.today) : "";
    }

    function gameCount(count) {
        return qsTr("%Ln games", "", count);
    }

    function gamesShown(count) {
        return qsTr("%Ln games shown", "", count);
    }

    // How many of the games of a tab the filters leave.
    function filteredCount(shown, total) {
        //: %L1 is how many games the filters leave, of all those there are.
        return qsTr("%L1 of %Ln games", "", total).arg(shown);
    }

    function titleCount(games, apps) {
        if (apps === 0)
            return gameCount(games);
        if (games === 0)
            return qsTr("%Ln apps", "", apps);
        //: %Ln counts the games and the apps on the console together.
        return qsTr("%Ln games and apps", "", games + apps);
    }

    // Also the title of the options of several pictures.
    function pictureCount(count) {
        return qsTr("%Ln pictures", "", count);
    }

    function picturesCopied(count) {
        return qsTr("%Ln pictures copied", "", count);
    }

    // The name the player chose for a profile, or the one it has by default.
    function profileName(profile) {
        return profile.number > 0 ? defaultName.arg(profile.number) : profile.name;
    }

    // The day and the time of `unixMs`: "Today, 20:15".
    function moment(unixMs) {
        //: %1 is a day, such as "Today" or "18 July 2026", and %2 a time, such as "20:15".
        return qsTr("%1, %2").arg(WallClock.day(unixMs, WallClock.today)).arg(WallClock.timeOf(unixMs));
    }

    // Where and when a game of another console was played last, `unixMs`.
    function startedOn(console, unixMs) {
        const hours = Math.floor((Date.now() - unixMs) / 3600000);
        if (hours < 1)
            //: %1 is the name of the console where a game was played last.
            return qsTr("Started on %1, less than an hour ago").arg(console);
        if (hours < 24)
            //: %1 is the name of the console where a game was played last.
            return qsTr("Started on %1, %Ln hours ago", "", hours).arg(console);
        const days = Math.floor(hours / 24);
        if (days < 31)
            //: %1 is the name of the console where a game was played last.
            return qsTr("Started on %1, %Ln days ago", "", days).arg(console);
        //: %1 is the name of the console where a game was played last, and %2 a day, such as "18 July 2026".
        return qsTr("Started on %1, %2").arg(console).arg(WallClock.day(unixMs, WallClock.today));
    }

    // The name of a device that does not answer, a `holder` of `ShellController.elsewhereGame`.
    function off(holder) {
        if (holder.server)
            //: %1 is the name of a home server.
            return qsTr("%1, which is off", "server").arg(holder.name);
        //: %1 is the name of a console.
        return qsTr("%1, which is off", "console").arg(holder.name);
    }

    // Which device has a game, and whether it answers.
    function holder(holder) {
        //: Where a game is: %1 is the name of a console, or "Bedroom, which is off".
        return qsTr("On %1").arg(holder.on ? holder.name : off(holder));
    }

    // Why a game of another device does not run here; empty for one that does.
    function cannotRunElsewhere(game) {
        switch (game.standing) {
        case Shell.GameCannotRun:
            return beyond;
        case Shell.GameTooRecent:
            return needsNewerBathynomos;
        default:
            return "";
        }
    }

    // What A does on a game of another device.
    function getElsewhere(game) {
        if (cannotRunElsewhere(game) !== "")
            return qsTr("Details");
        const comes = game.standing !== Shell.GameComing;
        //: What a button does on a game that has several versions: shows them.
        return comes && game.versions.length > 1 ? qsTr("Choose a version") : getVersion(game.standing);
    }

    function getVersion(standing) {
        switch (standing) {
        case Shell.GameOnDeviceOff:
            //: What a button does on a game of a console that is off: the game comes once it is on.
            return qsTr("Ask for it");
        case Shell.GameComing:
            //: What a button does, on a game being downloaded: shows how far the download of the focused game is.
            return qsTr("Show");
        default:
            return qsTr("Download");
        }
    }

    // Hours and minutes: "12 h 40 min", "1 h 02 min", "47 min".
    function duration(seconds) {
        const hours = Math.floor(seconds / 3600);
        const minutes = Math.floor(seconds / 60) % 60;
        if (hours === 0) {
            //: A length of time under an hour, in minutes: "47 min".
            return qsTr("%1 min").arg(minutes);
        }
        //: A length of play: %1 hours and %2 minutes, always two digits, "12 h 05 min".
        return qsTr("%L1 h %2 min").arg(hours).arg(String(minutes).padStart(2, "0"));
    }

    // The console that a save comes from.
    function saveHolder(save) {
        //: The console that a save was made on, or that holds it, when it is this one.
        return save.holder === "" ? qsTr("This console") : save.holder;
    }

    // What tells a save from the others of its game: when it was written and how long the game
    // had been played, or that it was deleted.
    function saveFacts(save) {
        if (save.deletion) {
            //: On another console, the save of a game was deleted: %1 is when, such as "Today, 20:15".
            return qsTr("Deleted · %1").arg(moment(save.written));
        }
        return `${moment(save.written)} · ${duration(save.played)}`;
    }

    // How long and when a game was last played, or when an app was last opened,
    // each on its line. `lastPlayed` is undefined for never.
    function playedLines(app, playSeconds, lastPlayed) {
        if (lastPlayed === undefined)
            return [app ? qsTr("Never opened") : qsTr("Never played")];
        const day = WallClock.day(lastPlayed, WallClock.today);
        if (app)
            //: %1 is a day, such as "Today" or "18 Jul 2026".
            return [qsTr("Last opened: %1").arg(day)];
        return [
            //: %1 is the total time a game has been played, such as "12 h 40 min".
            qsTr("Played %1").arg(duration(playSeconds)),
            //: %1 is a day, such as "Today" or "18 Jul 2026".
            qsTr("Last played: %1").arg(day)
        ];
    }

    // "1.4 GB", "384 KB": decimal units, one decimal under 100 unless it is
    // zero.
    function size(bytes) {
        const units = [
            //: A size in kilobytes, of 1000 bytes: "384 KB".
            qsTr("%1 KB"),
            //: A size in megabytes: "36 MB".
            qsTr("%1 MB"),
            //: A size in gigabytes: "1.4 GB".
            qsTr("%1 GB"),
            //: A size in terabytes: "1.8 TB".
            qsTr("%1 TB")
        ];
        let unit = 0;
        let value = Math.max(0.1, bytes / 1000);
        while (value >= 999.5 && unit < units.length - 1) {
            value /= 1000;
            unit += 1;
        }
        const decimals = value < 99.95 && Math.round(value * 10) % 10 !== 0 ? 1 : 0;
        return units[unit].arg(value.toLocaleString(Qt.locale(), "f", decimals));
    }

    // 100 only once all is done.
    function wholePercent(done, total) {
        return total > 0 ? Math.floor(100 * done / total) : 0;
    }

    function speed(bytes) {
        //: A speed; %1 is a size, such as "36 MB", that comes each second.
        return qsTr("%1/s").arg(size(bytes));
    }

    // How far a copy is.
    function copied(done, total) {
        //: Progress of the copy: %L1 is a percentage, %2 the size copied and %3 the whole size.
        return qsTr("%L1 % · %2 of %3").arg(wholePercent(done, total)).arg(size(done)).arg(size(total));
    }

    // How much of a transfer is done.
    function share(done, total) {
        return percent(wholePercent(done, total));
    }

    // How many games and apps a drive brings from recipes.
    function toInstall(count) {
        //: Games and apps on a USB drive that the console can install.
        return qsTr("%Ln to install", "", count);
    }

    // How many catalogues a drive gives the address of.
    function toAdd(count) {
        return qsTr("%Ln catalogues to add", "", count);
    }

    // Where an import comes from.
    function drive(label) {
        //: Where a transfer comes from: %1 is the name of the USB drive.
        return label !== "" ? qsTr("USB drive “%1”").arg(label) : qsTr("USB drive");
    }

    // Where one of `ShellController.transfers` comes from, or where it takes a game.
    function origin(shell, transfer) {
        if (transfer.moves)
            return moveTo(shell, transfer.place);
        return transfer.origin !== "" ? transfer.origin : drive(transfer.drive);
    }

    // The name of what `ShellController.transfers` has.
    function transferTitle(transfer) {
        return transfer.title !== "" ? transfer.title : gameCount(transfer.games);
    }

    // What becomes of a transfer, as `ShellController.transfers` has it.
    function transferState(transfer) {
        switch (transfer.state) {
        case Shell.TransferWaiting:
            //: A download that waits for the one before it.
            return qsTr("Waiting");
        case Shell.TransferWaitingForNetwork:
            return qsTr("Waiting for the network");
        case Shell.TransferWaitingForDevice:
            //: %1 is the name of the console that has the game, which is off.
            return qsTr("Waiting for %1").arg(transfer.origin);
        case Shell.TransferGone:
            return qsTr("No console has it any more");
        case Shell.TransferPaused:
            //: The state of a download that the player paused.
            return qsTr("Paused");
        case Shell.TransferInstalling:
            return qsTr("Installing");
        case Shell.TransferNeedsFiles:
            //: Another set of files than those that the player chose is needed to go on.
            return qsTr("Needs other files");
        case Shell.TransferNeedsDrive:
        case Shell.TransferNeedsInstaller:
            return qsTr("Needs its USB drive");
        case Shell.TransferNeedsGamesDrive:
            //: The drive that keeps games, where a transfer goes or takes a game from.
            return qsTr("Needs the games drive");
        case Shell.TransferDamaged:
            return qsTr("Damaged file");
        case Shell.TransferTooLarge:
            return qsTr("Not enough space");
        case Shell.TransferTooRecent:
            return needsNewerBathynomos;
        case Shell.TransferDriveUnreadable:
            return qsTr("The drive can't be read");
        case Shell.TransferNotDownloaded:
            return notDownloaded;
        case Shell.TransferOutdated:
            return newerNeeded;
        case Shell.TransferWithdrawn:
            return withdrawn;
        case Shell.TransferNotPrepared:
            return transfer.moves ? qsTr("Couldn't be moved") : qsTr("Couldn't be prepared");
        case Shell.TransferOpening:
            //: The questions that a game asks before it installs are about to show.
            return qsTr("Opening");
        case Shell.TransferOpen:
            //: The questions that a game asks before it installs wait behind home.
            return qsTr("Paused");
        case Shell.TransferNeedsAnswer:
            return qsTr("Asks questions");
        case Shell.TransferNotInstalled:
            return qsTr("Couldn't be installed");
        case Shell.TransferDoesNotGoWith:
            //: The state of an update or an add-on.
            return qsTr("Doesn't go with its game");
        case Shell.TransferSameGames:
            //: The state of an engine being added: another one takes the same games.
            return qsTr("Engine conflict");
        case Shell.TransferFinished:
            return WallClock.day(new Date(transfer.added), WallClock.today);
        default:
            if (transfer.moves)
                //: The state of a game that goes to another drive.
                return qsTr("Moving");
            //: The state of what comes from a USB drive.
            return transfer.fromDrive ? qsTr("Copying") : qsTr("Downloading");
        }
    }

    // What a transfer asks of the player, to go on or to go through; empty for
    // nothing.
    function transferHelp(transfer) {
        switch (transfer.state) {
        case Shell.TransferCopying:
            return transfer.fromDrive ? qsTr("Keep the USB drive connected until the end.") : "";
        case Shell.TransferNeedsFiles:
            return qsTr("The files you chose don't match. Connect the drive with the right ones, then continue.");
        case Shell.TransferNeedsDrive:
            return qsTr("Connect the drive again: it goes on by itself.");
        case Shell.TransferNeedsGamesDrive:
            return qsTr("Connect the games drive again: it goes on by itself.");
        case Shell.TransferNeedsInstaller:
            return qsTr("Connect the drive again to install the game.");
        case Shell.TransferNeedsAnswer:
            //: “Answer” is a button.
            return qsTr("Choose “Answer”: the console shows its questions.");
        case Shell.TransferNotInstalled:
            //: “Open” is a button.
            return qsTr("Choose “Open” to see what it has to say.");
        case Shell.TransferDoesNotGoWith:
            //: Of an update or an add-on.
            return qsTr("It is for another game, or another version of it.");
        case Shell.TransferSameGames:
            //: “Settings” is the page. About an engine being added.
            return qsTr("Remove the other engine in Settings, then try again.");
        case Shell.TransferOpen:
            //: Of the questions that a game asks before it installs.
            return qsTr("It waits where you left it.");
        case Shell.TransferDamaged:
            return qsTr("Part of it arrived damaged. Trying again fetches it anew.");
        case Shell.TransferTooLarge:
            return qsTr("Remove a game you no longer play: it goes on by itself.");
        case Shell.TransferTooRecent:
            return qsTr("Update BathynomOS, then try again.");
        case Shell.TransferDriveUnreadable:
            return qsTr("Try another USB port, or another drive.");
        case Shell.TransferNotPrepared:
            if (transfer.moves)
                return qsTr("The game stayed where it was. Try again.");
            return qsTr("Try again. If it fails once more, remove it and add it again.");
        case Shell.TransferNotDownloaded:
            return qsTr("Check that the console is connected, then try again.");
        case Shell.TransferOutdated:
            //: “BathynomOS apps” is a page.
            return qsTr("Remove it, then install the newer version from “BathynomOS apps”.");
        case Shell.TransferWithdrawn:
            return qsTr("It can't be installed any more. Remove it from this list.");
        default:
            return "";
        }
    }

    // What A or an entry of the options does to a transfer, as `TransferOption`.
    function transferOption(option, transfer) {
        switch (option) {
        case Shell.PauseTransfer:
            return qsTr("Pause");
        case Shell.PutTransferFirst:
            //: Puts a download before the others that wait.
            return qsTr("Do this one first");
        case Shell.PauseAllTransfers:
            return qsTr("Pause all");
        case Shell.ResumeAllTransfers:
            return qsTr("Resume all");
        case Shell.FreeSpaceForTransfer:
            //: Opens the list of what takes room on the console.
            return qsTr("Free up space");
        case Shell.RetryTransfer:
            return qsTr("Try again");
        case Shell.RemoveTransfer:
            if (transfer.moves)
                //: Leaves a game that goes to another drive where it is.
                return qsTr("Stop moving");
            //: Takes a transfer off the list.
            return qsTr("Remove");
        case Shell.ContinueTransfer:
            return qsTr("Continue");
        case Shell.AnswerTransfer:
            //: Goes to the questions that a game asks before it installs.
            return qsTr("Answer");
        case Shell.OpenTransfer:
            //: Shows what a game that couldn't be installed has to say.
            return qsTr("Open");
        default:
            return qsTr("Resume");
        }
    }

    function timeLeft(seconds) {
        //: Time left; %1 is a length of time, such as "12 min".
        return qsTr("About %1").arg(duration(60 * Math.max(1, Math.round(seconds / 60))));
    }

    // What was added to a game: a `Shell.TitleKind`, or its name when it does not say.
    function addition(kind, name) {
        switch (kind) {
        case Shell.UpdateTitle:
            //: In the list of what was added to a game.
            return qsTr("Update");
        case Shell.AddOnTitle:
            //: In the list of what was added to a game.
            return qsTr("Add-on");
        default:
            return name;
        }
    }

    // `game` is the title of the game that it was for; empty when that is not known.
    function importFailure(reason, game) {
        switch (reason) {
        case Shell.DamagedFile:
            return qsTr("Damaged file");
        case Shell.NeedsNewerBathynomos:
            return needsNewerBathynomos;
        case Shell.NotForThisConsole:
            return beyond;
        case Shell.EncryptedGame:
            return qsTr("Encrypted game");
        case Shell.DoesNotGoWith:
            //: An update or an add-on that the installed game doesn't take: %1 is its title.
            return game !== "" ? qsTr("Doesn't go with %1").arg(game) : gameMissing;
        case Shell.GameMissing:
            //: Why an update or an add-on was not added: %1 is the title of its game.
            return qsTr("%1 isn't on the console").arg(game);
        case Shell.OlderUpdate:
            //: Why an update or an add-on was not added: its game has a later version of it.
            return qsTr("The console has a newer one");
        case Shell.AfterAnother:
            //: An update that goes over another one, which failed.
            return qsTr("Goes after one that wasn't added");
        case Shell.GameOpen:
            //: What keeps an update from being added: %1 is the title of the game, which is open.
            return qsTr("Close %1 first").arg(game);
        case Shell.ForWhichGame:
            //: What to do with an update or an add-on whose game isn't known.
            return qsTr("Choose which game it's for");
        case Shell.NotInstalled:
            return qsTr("Couldn't be installed");
        case Shell.UnreadableFile:
            return qsTr("Couldn't be read");
        case Shell.NoSpace:
            return qsTr("Not enough space");
        case Shell.NotCopied:
            return qsTr("Couldn't be copied");
        default:
            return qsTr("Not a recognised game");
        }
    }

    // The product's own name, which some regions change; empty for a program made for
    // this console, which has none. `name` is the one that an engine gives it, if it does.
    function platform(system, name) {
        if (name)
            return name;
        switch (system) {
        case Shell.GameBoyAdvance:
            return qsTr("Game Boy Advance");
        case Shell.FirstGameBoy:
            return qsTr("Game Boy");
        case Shell.GameBoyColor:
            return qsTr("Game Boy Color");
        case Shell.Nes:
            return qsTr("NES");
        case Shell.SuperNes:
            return qsTr("Super NES");
        case Shell.MegaDrive:
            return qsTr("Mega Drive");
        case Shell.MasterSystem:
            return qsTr("Master System");
        case Shell.GameGear:
            return qsTr("Game Gear");
        case Shell.FirstPlayStation:
            return qsTr("PlayStation");
        case Shell.NintendoDs:
            return qsTr("Nintendo DS");
        case Shell.Nintendo3ds:
            return qsTr("Nintendo 3DS");
        case Shell.PlayStationPortable:
            return qsTr("PlayStation Portable");
        case Shell.GameCube:
            return qsTr("GameCube");
        case Shell.Wii:
            return qsTr("Wii");
        case Shell.Dreamcast:
            return qsTr("Dreamcast");
        case Shell.Pc:
            return qsTr("PC");
        default:
            return "";
        }
    }

    // The names of what an engine runs, as `ShellController.engines` has them.
    function systems(systems) {
        return systems.map(entry => platform(entry.system, entry.name)).join(", ");
    }

    // Why an engine of a USB drive can't be added.
    function engineFailure(reason) {
        return reason === Shell.NotRecognised ? qsTr("Not an engine that BathynomOS can run") : importFailure(reason);
    }

    // The same for a file that an engine needs.
    function fileFailure(reason) {
        return reason === Shell.NotRecognised ? qsTr("Not a plain file") : importFailure(reason);
    }

    // A size, negative until it is measured.
    function measured(bytes) {
        return bytes < 0 ? qsTr("Calculating…") : size(bytes);
    }

    // Why an update stopped; empty for one that did not.
    function updateEnd(end) {
        switch (end) {
        case Shell.UpdateDriveRemoved:
            return qsTr("The USB drive was removed. This console is unchanged.");
        case Shell.UpdateNotDownloaded:
            return qsTr("The update couldn't be downloaded. This console is unchanged.");
        case Shell.UpdateFilesDamaged:
            return qsTr("The update on this USB drive is damaged. This console is unchanged.");
        case Shell.UpdateNotWritten:
            return qsTr("The update couldn't be written. This console is unchanged.");
        default:
            return "";
        }
    }

    // Which screens are on beside an external display.
    function displayMode(mode) {
        switch (mode) {
        case Shell.ExternalScreen:
            //: The screens in use: the external display alone.
            return qsTr("External");
        case Shell.ThisScreen:
            //: The screens in use: the console's own alone.
            return qsTr("This screen");
        case Shell.BothScreens:
            //: The screens in use: the external display and the console's own.
            return qsTr("Both");
        default:
            return "";
        }
    }

    // How the two screens of a game share one display.
    function screenLayout(layout) {
        switch (layout) {
        case Shell.SideBySide:
            //: The two screens of a game: one beside the other, at the same size.
            return qsTr("Side by side");
        case Shell.Stacked:
            //: The two screens of a game: one above the other, at the same size.
            return qsTr("Stacked");
        case Shell.LargeAndSmall:
            //: The two screens of a game: one large, the other small beside or under it.
            return qsTr("One larger");
        case Shell.OneScreen:
            //: The two screens of a game: one of them alone.
            return qsTr("One screen");
        default:
            return "";
        }
    }

    function interfaceSize(size) {
        switch (size) {
        case Shell.LargeSize:
            //: A size of the interface, above Standard.
            return qsTr("Large");
        case Shell.LargerSize:
            //: The biggest size of the interface, above Large.
            return qsTr("Larger");
        default:
            //: The usual size of the interface, below Large.
            return qsTr("Standard");
        }
    }

    // The city and the offset of the time zone in use, on the Julian day
    // `day`: "Paris (UTC+01:00)", or "UTC" alone.
    function timeZone(shell, day) {
        if (shell.timeZone === "")
            return "";
        if (shell.timeZone === "UTC")
            return zoneRegion(Shell.UtcRegion);
        const city = shell.cityOf(shell.timeZone, day);
        if (city.name === undefined)
            return "";
        //: A time zone: %1 is a city and %2 its offset, "Paris (UTC+01:00)".
        return qsTr("%1 (%2)").arg(city.name).arg(offset(city.offset));
    }

    function hourCycle(twelveHour) {
        return twelveHour ? qsTr("12-hour") : qsTr("24-hour");
    }

    // What the buttons do on the date and the time, at rest and edited.
    function clockHints(editing) {
        return editing ? [
            {
                button: HintBar.UpDown,
                label: qsTr("Adjust")
            },
            {
                button: HintBar.Back,
                label: qsTr("Cancel")
            },
            {
                button: HintBar.Accept,
                //: Keeps the date or the time as edited.
                label: qsTr("Keep")
            }
        ] : [
            {
                button: HintBar.Back,
                label: qsTr("Back")
            },
            {
                button: HintBar.Accept,
                //: Starts changing the date or the time.
                label: qsTr("Edit")
            }
        ];
    }

    // The offset of a time zone, in minutes from UTC: "UTC+01:00".
    function offset(minutes) {
        const twoDigits = number => String(number).padStart(2, "0");
        const size = Math.abs(minutes);
        return "UTC" + (minutes < 0 ? "\u2212" : "+") + twoDigits(Math.floor(size / 60)) + ":" + twoDigits(size % 60);
    }

    // Where the player looks for a time zone first.
    function zoneRegion(region) {
        switch (region) {
        case Shell.Africa:
            return qsTr("Africa");
        case Shell.America:
            return qsTr("America");
        case Shell.Antarctica:
            return qsTr("Antarctica");
        case Shell.Asia:
            return qsTr("Asia");
        case Shell.Atlantic:
            //: The islands of the Atlantic Ocean.
            return qsTr("Atlantic");
        case Shell.Australia:
            return qsTr("Australia");
        case Shell.Europe:
            return qsTr("Europe");
        case Shell.Indian:
            //: The islands of the Indian Ocean.
            return qsTr("Indian Ocean");
        case Shell.Pacific:
            //: The islands of the Pacific Ocean.
            return qsTr("Pacific");
        case Shell.UtcRegion:
            //: Coordinated Universal Time, the time zone of no place.
            return qsTr("UTC");
        default:
            return "";
        }
    }

    // Of a delay before the console acts by itself; 0 is never.
    function delay(minutes) {
        if (minutes === 0)
            return qsTr("Never");
        if (minutes < 60)
            //: A length of time under an hour, in minutes: "47 min".
            return qsTr("%1 min").arg(minutes);
        //: A length of time in hours: "2 h".
        return qsTr("%1 h").arg(minutes / 60);
    }

    function picture(picture) {
        switch (picture) {
        case Shell.SoftPicture:
            //: A look of the picture of games: smoothed.
            return qsTr("Soft");
        case Shell.OriginalPicture:
            //: A look of the picture of games: as on the screen of their time.
            return qsTr("Original screen");
        default:
            //: A look of the picture of games: every pixel crisp.
            return qsTr("Sharp");
        }
    }

    // The name of a theme, one of `ShellController.themes`.
    function theme(name) {
        switch (name) {
        case "light":
            //: A theme: the interface in light colours.
            return qsTr("Light");
        case "ribbons":
            //: A theme: ribbons that cross.
            return qsTr("Ribbons");
        case "canyon":
            //: A theme: the walls of a canyon.
            return qsTr("Canyon");
        case "coast":
            //: A theme: a coast made of coils.
            return qsTr("Coast");
        case "forest":
            //: A theme: fir trees by a lake.
            return qsTr("Forest");
        case "meteors":
            //: A theme: meteors that fall.
            return qsTr("Meteors");
        case "stardust":
            //: A theme: specks of light.
            return qsTr("Stardust");
        case "river":
            //: A theme: a river of coloured tiles.
            return qsTr("River");
        case "honeycomb":
            //: A theme: the cells of a honeycomb.
            return qsTr("Honeycomb");
        case "mountain":
            //: A theme: a mountain at dusk.
            return qsTr("Mountain");
        case "nebula":
            //: A theme: a cloud of gas among stars.
            return qsTr("Nebula");
        case "city-lights":
            //: A theme: cities at night, seen from space.
            return qsTr("City lights");
        case "great-wave":
            //: A theme: the print by Hokusai; use the name that it is known by.
            return qsTr("The Great Wave");
        default:
            //: A theme: the interface in dark colours.
            return qsTr("Dark");
        }
    }

    function surround(surround) {
        return surround === Shell.BlurredPicture ? qsTr("Blurred picture") : qsTr("Black bars");
    }

    readonly property string wifiBlocked: qsTr("Turned off by a switch on this device")
    readonly property string bluetoothOff: qsTr("Bluetooth is off in airplane mode")
    readonly property string bluetoothNeeded: qsTr("The controller you're using needs Bluetooth")
    readonly property string networkSetsClock: qsTr("The network sets the clock")
    readonly property string waitForDevice: qsTr("Wait for the other device")
    //: The page of what is being downloaded or copied to the console.
    readonly property string downloads: qsTr("Downloads")
    readonly property string airplaneMode: qsTr("Airplane mode")
    //: What a network being joined does, or a device being paired.
    readonly property string connecting: qsTr("Connecting…")
    //: What a button does to a setting that is on.
    readonly property string turnOff: qsTr("Turn off")
    //: What a button does to a setting that is off.
    readonly property string turnOn: qsTr("Turn on")

    //: The programs that run games, which the player brings to the console.
    readonly property string engines: qsTr("Engines")
    //: %1 is the name of another engine, which is on the console.
    readonly property string sameGames: qsTr("Remove %1 first: it takes the same games")
    //: %1 is the name of a file that must be on the USB drive.
    readonly property string lacksDownload: qsTr("The USB drive lacks the file %1")
    //: %1 is the address of a catalogue, such as "example.org/games".
    readonly property string fromCatalogue: qsTr("From %1. Not checked by BathynomOS.")
    //: The state of a program in the list of a drive or of BathynomOS's apps: its installation has begun, or waits for its turn.
    readonly property string beingAdded: qsTr("Being added")
    //: The state of a program in a catalogue, in the list of a drive or of BathynomOS's apps: the console has an older version.
    readonly property string hasUpdate: qsTr("Update", "state of a program")
    readonly property string testButtons: qsTr("Test buttons")
    readonly property string changePlayerOrder: qsTr("Change player order")
    readonly property string pairController: qsTr("Pair a controller")
    readonly property string pairHeadphones: qsTr("Pair headphones")

    function controllerNumber(player) {
        //: %1 is the number of a player, from 1.
        return qsTr("Controller %L1").arg(player);
    }

    function percent(value) {
        //: %1 is a percentage.
        return qsTr("%L1 %").arg(value);
    }

    // What tells one of the shell's `unpairedControllers` from its like: its
    // name and its battery.
    function connectedController(controller) {
        const battery = controller.battery ?? -1;
        return [controller.name ?? "", battery >= 0 ? percent(battery) : ""].filter(part => part !== "").join(" · ");
    }

    //: Why the open game can't be removed, or its drive ejected: %1 is its
    //: title.
    readonly property string closeFirst: qsTr("Close %1 first")
    //: Why the buttons of a controller can't be tested: %1 is the title of
    //: the open game.
    readonly property string closeToTest: qsTr("Close %1 to test buttons")
    //: %1 is the title of a game.
    readonly property string gameClosing: qsTr("%1 is closing")

    //: A USB drive that does not say its name.
    readonly property string usbDrive: qsTr("USB drive")

    // For one of the shell's `gamesDrives` or `disks`.
    function driveName(drive) {
        //: A disk that does not say its name.
        return drive?.name || qsTr("Unnamed drive");
    }

    // The place of games at this position of the shell's `gamesDrives`, -1 for the console.
    function gamesPlace(shell, position) {
        return position < 0 ? qsTr("This console") : driveName(shell.gamesDrives[position]);
    }

    function moveTo(shell, position) {
        if (position < 0)
            //: Has a game that is on a drive kept on the console.
            return qsTr("Move to this console");
        //: Has a game kept on another drive; %1 is the name of the drive.
        return qsTr("Move to %1").arg(driveName(shell.gamesDrives[position]));
    }

    // For one of the shell's `devices`, `headphones` or `foundDevices`.
    function deviceIcon(device) {
        switch (device.kind) {
        case Shell.KeyboardDevice:
            return "keyboard";
        case Shell.AudioDevice:
            return "headphones";
        default:
            return "game-controller";
        }
    }

    //: The page of the saves of a game that others took the place of.
    readonly property string earlierSaves: qsTr("Earlier saves")
    //: The page of the consoles and of the server that share games and saves with this one.
    readonly property string myDevices: qsTr("My devices")
    readonly property string addConsole: qsTr("Add a console")
    //: Makes a device the player's no more.
    readonly property string removeDevice: qsTr("Remove this device")
    //: Takes the console out of the devices of the player, which share games and saves.
    readonly property string stopSharing: qsTr("Stop sharing")

    //: The player has to say if a device stays, or who a player is.
    readonly property string waitsForAnswer: qsTr("Waiting for your answer")

    // Of another console, by its name.
    function sendsGame(console) {
        //: Another console offers to copy a game to this one: %1 is its name.
        return qsTr("%1 is sending you a game").arg(console);
    }

    // For a device as the shell's `homeDevice` has it.
    function homeDeviceIcon(device) {
        return device.server ? "hard-drive" : "device-tablet";
    }

    // When such a device last answered.
    function seen(device) {
        if (device.seen === 0)
            //: In place of when a device was last seen: it is on and answers.
            return qsTr("Now");
        //: In place of when a device was last seen.
        return device.seen < 0 ? qsTr("Not seen yet") : moment(device.seen);
    }

    // The same, where nothing else says what it is about.
    function lastSeen(device) {
        if (device.seen > 0)
            //: %1 is a day and a time, such as "Today, 20:15".
            return qsTr("Last seen: %1").arg(moment(device.seen));
        return device.seen === 0 ? qsTr("On now") : seen(device);
    }

    // What such a device is, when it was seen and what added it.
    function homeDeviceFacts(device) {
        const facts = [device.friend ? qsTr("A friend's console") : device.server ? qsTr("Home server") : qsTr("Console"), lastSeen(device)];
        if (device.addedBy !== "")
            //: %1 is the name of the console that added this one.
            facts.push(qsTr("Added by %1").arg(device.addedBy));
        return facts.join(" · ");
    }

    // What A does on a setting that is on or off.
    function switches(on) {
        return on ? turnOff : turnOn;
    }

    // `network` is the name of the network that the player joins.
    function entryTitle(subject, network) {
        switch (subject) {
        case Shell.PasswordText:
            return qsTr("Password");
        case Shell.NetworkPasswordText:
            //: %1 is the name of a Wi-Fi network.
            return qsTr("Password for %1").arg(network);
        case Shell.WrongPasswordText:
            //: %1 is the name of a Wi-Fi network.
            return qsTr("Wrong password for %1").arg(network);
        case Shell.NetworkNameText:
            return qsTr("Network name");
        case Shell.CatalogueAddressText:
            //: The title of the screen where the player types where a list of games and apps is, such as "example.org/games".
            return qsTr("Address of the catalogue");
        case Shell.AccountNameText:
            //: The title of the screen where the player types the name of their account of RetroAchievements.
            return qsTr("RetroAchievements username");
        case Shell.AccountPasswordText:
            return qsTr("RetroAchievements password");
        case Shell.ConsoleNameText:
            return qsTr("Name of this console");
        case Shell.DeviceNameText:
            return qsTr("Name of the device");
        case Shell.GameSearchText:
            //: The title of the page where the player types a part of the name of a game.
            return qsTr("Search");
        case Shell.DeviceAddressText:
            //: The title of the screen where the player types where another console is on the network.
            return qsTr("Address of the other console");
        default:
            //: The title of the screen where the player types a name.
            return qsTr("Name");
        }
    }

    // What a key of the on-screen keyboard without a label reads, empty for
    // one that shows an icon.
    function keyWord(kind, symbols) {
        switch (kind) {
        case TextEntryView.PageKey:
            //: On the key of the on-screen keyboard that shows the letters again.
            return symbols ? qsTr("abc") : "#+=";
        case TextEntryView.SpaceKey:
            //: On the space bar of the on-screen keyboard.
            return qsTr("Space");
        case TextEntryView.DoneKey:
            //: On the key of the on-screen keyboard that accepts the text.
            return qsTr("Done");
        case TextEntryView.EnterKey:
            //: On the key of the on-screen keyboard that does what Enter does in a program.
            return qsTr("Enter");
        default:
            return "";
        }
    }

    // The spoken name of a key that is not a character.
    function keyName(kind, label, shift, symbols, revealed) {
        switch (kind) {
        case TextEntryView.ArrangementKey:
            //: The spoken name of the key that changes where the letters of the on-screen keyboard stand. %1 is where they stand: "AZERTY".
            return qsTr("Keyboard layout: %1").arg(label);
        case TextEntryView.BackspaceKey:
            //: The spoken name of the key that erases the character before.
            return qsTr("Backspace");
        case TextEntryView.ShiftKey:
            if (shift === TextEntryView.ShiftLock)
                //: The spoken name of the Shift key while all letters are capitals.
                return qsTr("Shift, locked");
            if (shift === TextEntryView.ShiftOnce)
                //: The spoken name of the Shift key while the next letter is a capital.
                return qsTr("Shift, on");
            return qsTr("Shift");
        case TextEntryView.PageKey:
            //: The spoken names of the key that changes the page of the keyboard.
            return symbols ? qsTr("Letters") : qsTr("Symbols");
        case TextEntryView.LeftKey:
            //: The spoken name of the key that moves the caret in the text.
            return qsTr("Caret left");
        case TextEntryView.RightKey:
            //: The spoken name of the key that moves the caret in the text.
            return qsTr("Caret right");
        case TextEntryView.RevealKey:
            return revealed ? qsTr("Hide password") : qsTr("Show password");
        case TextEntryView.SideKey:
            //: The spoken name of the key that moves the on-screen keyboard to the other side of the screen: from the bottom to the top, and back.
            return qsTr("Move the keyboard");
        default:
            return keyWord(kind, symbols);
        }
    }

    // Why a text that is too short cannot be given back.
    function atLeast(count) {
        return qsTr("At least %Ln characters", "", count);
    }

    function confirmChoice(choice) {
        return choice === Shell.AlwaysBottom ? qsTr("Bottom button") : qsTr("Follow the controller");
    }

    // What is printed on the keys of a physical keyboard.
    function physicalKeyboard(choice) {
        switch (choice) {
        case Shell.EnglishUsKeyboard:
            return qsTr("English (US)");
        case Shell.EnglishUkKeyboard:
            return qsTr("English (UK)");
        case Shell.FrenchKeyboard:
            return qsTr("French");
        case Shell.FrenchBelgiumKeyboard:
            return qsTr("French (Belgium)");
        case Shell.FrenchCanadaKeyboard:
            return qsTr("French (Canada)");
        case Shell.FrenchSwitzerlandKeyboard:
            return qsTr("French (Switzerland)");
        case Shell.GermanKeyboard:
            return qsTr("German");
        case Shell.GermanSwitzerlandKeyboard:
            return qsTr("German (Switzerland)");
        case Shell.ItalianKeyboard:
            return qsTr("Italian");
        case Shell.SpanishKeyboard:
            return qsTr("Spanish");
        case Shell.SpanishLatinAmericaKeyboard:
            return qsTr("Spanish (Latin America)");
        case Shell.PortugueseKeyboard:
            return qsTr("Portuguese");
        case Shell.PortugueseBrazilKeyboard:
            return qsTr("Portuguese (Brazil)");
        case Shell.SwedishKeyboard:
            return qsTr("Swedish");
        case Shell.NorwegianKeyboard:
            return qsTr("Norwegian");
        case Shell.DanishKeyboard:
            return qsTr("Danish");
        case Shell.FinnishKeyboard:
            return qsTr("Finnish");
        default:
            //: A setting that follows another one by itself.
            return qsTr("Automatic");
        }
    }

    function buttonLayout(layout) {
        return layout === Shell.MatchingLabels ? qsTr("Matching labels") : qsTr("Original layout");
    }

    // A button of a game's own console, as printed on it.
    function gameButton(mark) {
        switch (mark) {
        case Shell.MarkOne:
            return "1";
        case Shell.MarkTwo:
            return "2";
        case Shell.MarkA:
            return "A";
        case Shell.MarkB:
            return "B";
        case Shell.MarkC:
            return "C";
        case Shell.MarkX:
            return "X";
        case Shell.MarkY:
            return "Y";
        case Shell.MarkZ:
            return "Z";
        case Shell.MarkL:
            return "L";
        case Shell.MarkR:
            return "R";
        case Shell.MarkL1:
            return "L1";
        case Shell.MarkR1:
            return "R1";
        case Shell.MarkL2:
            return "L2";
        case Shell.MarkR2:
            return "R2";
        case Shell.MarkL3:
            return "L3";
        case Shell.MarkR3:
            return "R3";
        case Shell.MarkPlus:
            return "+";
        case Shell.MarkMinus:
            return "−";
        case Shell.MarkShake:
            //: What a button does in place of a movement: shaking the Wii Remote.
            return qsTr("Shake");
        case Shell.MarkShakeNunchuk:
            //: What a button does in place of a movement: shaking the Nunchuk of the Wii.
            return qsTr("Shake Nunchuk");
        case Shell.MarkMode:
            return "Mode";
        case Shell.MarkPause:
            return "Pause";
        case Shell.MarkSelect:
            return "Select";
        case Shell.MarkStart:
            return "Start";
        case Shell.MarkCross:
            //: The button of a PlayStation controller marked with a cross.
            return qsTr("Cross");
        case Shell.MarkCircle:
            //: The button of a PlayStation controller marked with a circle.
            return qsTr("Circle");
        case Shell.MarkSquare:
            //: The button of a PlayStation controller marked with a square.
            return qsTr("Square");
        case Shell.MarkTriangle:
            //: The button of a PlayStation controller marked with a triangle.
            return qsTr("Triangle");
        default:
            return "";
        }
    }

    // What closing the open game or app loses; empty for an app whose data is
    // saved.
    function lostByClosing(saveError, name, app) {
        switch (saveError) {
        case Shell.StorageFull:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 couldn't save its data because storage is full. Its latest changes will be lost.").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 couldn't save because storage is full. Progress since its last successful save will be lost.").arg(name);
        case Shell.OtherSaveError:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 couldn't save its data. Its latest changes will be lost.").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 couldn't save. Progress since its last successful save will be lost.").arg(name);
        default:
            return app ? "" : qsTr("Progress since the game's last save will be lost.");
        }
    }

    function catalogueNotDownloaded(address) {
        //: %1 is the address of a catalogue of games and apps, such as "example.org/games".
        return qsTr("The console couldn't download the catalogue of %1.").arg(address);
    }

    function catalogueSilent(address) {
        //: %1 is the address of a catalogue of games and apps, such as "example.org/games".
        return qsTr("The server of %1 doesn't answer.").arg(address);
    }
    // What closing the installation of a game that asks questions undoes.
    readonly property string lostInstallation: qsTr("The game won't be installed. Its questions can be answered again later.")

    // `name` is the game's title, the display's name, the battery's percentage,
    // a version or the name of an engine; `count` and `others` are games, or
    // `count` is a player number or a Shell.ImportFailure.
    function notice(kind, name, app, count, others) {
        switch (kind) {
        case Shell.GamesToImport:
            return count > 0 ? qsTr("USB drive connected · %Ln games to import", "", count) : qsTr("USB drive connected · no new games");
        case Shell.ProgramFound:
            //: %1 is the title of a game or an app that the USB drive installs.
            return qsTr("USB drive connected · %1").arg(name);
        case Shell.ProgramsToInstall:
            //: %1 counts games and apps, such as "3 to install".
            return qsTr("USB drive connected · %1").arg(toInstall(count));
        case Shell.CataloguesToAdd:
            //: %1 counts lists of games and apps, such as "2 catalogues to add".
            return qsTr("USB drive connected · %1").arg(toAdd(count));
        case Shell.NoGamesFound:
            return qsTr("USB drive connected · no games found");
        case Shell.DriveUnreadable:
            return qsTr("This USB drive can't be read");
        case Shell.DriveRemoved:
            return qsTr("USB drive removed");
        case Shell.RemovedDuringImport:
            //: %L1 is how many of the %Ln games are on the console.
            return qsTr("USB drive removed · %L1 of %Ln games imported", "", others).arg(count);
        case Shell.ImportFinished:
            if (others === 0)
                return count > 0 ? qsTr("%Ln games imported", "", count) : qsTr("No games imported");
            if (count === 0)
                return qsTr("%Ln games not imported", "", others);
            //: %Ln games are on the console; %L1 others are not.
            return qsTr("%Ln games imported · %L1 not imported", "", count).arg(others);
        case Shell.GamesUpdated:
            if (others === 0)
                return qsTr("%Ln games updated", "", count);
            //: %Ln games of the console were updated; %L1 files were not imported.
            return qsTr("%Ln games updated · %L1 not imported", "", count).arg(others);
        case Shell.TransferAdded:
            //: %1 is the title of a game or an app that was downloaded: it is on the console.
            return qsTr("%1 was added").arg(name);
        case Shell.TransferNeedsPlayer:
            //: %1 is the title of a game or an app whose installation waits for the player.
            return qsTr("%1 needs you to continue").arg(name);
        case Shell.TransferFailed:
            //: %1 is the title of a game or an app.
            return qsTr("%1 couldn't be added").arg(name);
        case Shell.NotEnoughSpace:
            return qsTr("Not enough space for these games");
        case Shell.NothingSelected:
            return qsTr("Include a game to import it");
        case Shell.GameBeyondConsole:
            return qsTr("This console can't run this game");
        case Shell.RecipeBusy:
            //: A button cannot install a game or an app yet.
            return qsTr("Wait a moment");
        case Shell.RecipeUnreadable:
            //: What installs a game or an app, on a USB drive or on the console.
            return qsTr("It can't be read");
        case Shell.RecipeLacksDownload:
            return lacksDownload.arg(name);
        case Shell.RecipeLacksFile:
            //: %1 describes a file that the player owns, such as "Your copy of the game".
            return qsTr("A file is missing: %1").arg(name);
        case Shell.RecipeUnderWay:
            return qsTr("Already in the downloads");
        case Shell.RecipeInstalled:
            return qsTr("Already on the console");
        case Shell.RecipeOtherKind:
            //: An app cannot take the place of a game, nor a game that of an app.
            return qsTr("It can't replace what the console has under the same name");
        case Shell.RecipeOpen:
            return qsTr("Close it before you replace it");
        case Shell.RecipeNoRoom:
            //: About a game or an app that the player wants to install.
            return qsTr("Not enough space to install it");
        case Shell.RecipeOutdated:
            return newerNeeded;
        case Shell.RecipeWithdrawn:
            return withdrawn;
        case Shell.CatalogueUnanswered:
            return qsTr("The catalogue doesn't answer");
        case Shell.RecipeNotGiven:
            //: The server of a catalogue lacks a game or an app that the catalogue lists.
            return qsTr("The catalogue doesn't give this one");
        case Shell.RecipeTooRecent:
            return needsNewerBathynomos;
        case Shell.RecipeNotDownloaded:
            return notDownloaded;
        case Shell.CatalogueNotAdded:
            return qsTr("The catalogue couldn't be added");
        case Shell.HomeDeviceAdded:
            //: %1 is the name of a device that another console of the player added.
            return qsTr("%1 was added to your devices").arg(name);
        case Shell.HomeDeviceRemoved:
            //: %1 is the name of a device that another console of the player removed.
            return qsTr("%1 was removed from your devices").arg(name);
        case Shell.TakenOutOfHome:
            //: %1 is the name of the device that removed this console.
            return qsTr("%1 removed this console from your devices. It keeps its games and saves.").arg(name);
        case Shell.SaveOnItsWay:
            //: While a game starts: %1 is the name of the console that its newest save comes from.
            return qsTr("Your save is coming from %1").arg(name);
        case Shell.GameComes:
            return sendsGame(name);
        case Shell.GameProposed:
            //: The player sends a game to another console, which asks whether to take it: %1 is its name.
            return qsTr("Accept the game on %1").arg(name);
        case Shell.GameMadeReady:
            //: %1 is the name of the console that the player sends a game to.
            return qsTr("Getting the game ready for %1").arg(name);
        case Shell.GameSent:
            //: %1 is the name of the console that the player sends a game to.
            return qsTr("The game is being sent to %1").arg(name);
        case Shell.GameDeclined:
            //: %1 is the name of the console that the player sent a game to: someone there said no.
            return qsTr("%1 declined the game").arg(name);
        case Shell.GameAlreadyThere:
            //: %1 is the name of the console that the player sent a game to.
            return qsTr("%1 already has this game").arg(name);
        case Shell.GameBeyondReceiver:
            //: %1 is the name of the console that the player sent a game to.
            return qsTr("%1 can't run this game").arg(name);
        case Shell.GameStays:
            return qsTr("This game can't be sent to another console");
        case Shell.GameNotSent:
            //: %1 is the name of the console that the player sent a game to.
            return qsTr("The game couldn't be sent to %1").arg(name);
        case Shell.ReceiverIsOff:
            //: %1 is the name of a console that is off.
            return qsTr("Turn on %1 to send it this game").arg(name);
        case Shell.NoRoomForSave:
            //: %1 is the title of a game.
            return qsTr("There is no room for the newest save of %1. Free up space to go on from it.").arg(name);
        case Shell.NotReturned:
            //: The player chose an earlier save of a game: %1 is its title.
            return qsTr("The save of %1 couldn't be changed").arg(name);
        case Shell.SaveNeedsNewerVersion:
            //: Another console of the player has a newer BathynomOS: %1 is the title of a game.
            return qsTr("Update BathynomOS to use the save of %1 from another console").arg(name);
        case Shell.HomeNotChanged:
            return qsTr("Your devices couldn't be changed");
        case Shell.NothingToSupply:
            return qsTr("There is no such file on the USB drive or the console");
        case Shell.BeingInstalled:
            //: %1 is the title of a game or an app.
            return qsTr("%1 is being updated").arg(name);
        case Shell.BeingMoved:
            //: %1 is the title of a game or an app that goes to another drive.
            return qsTr("%1 is being moved").arg(name);
        case Shell.GameMoved:
            //: %1 is the title of a game or an app, now on another drive.
            return qsTr("%1 was moved").arg(name);
        case Shell.MoveFailed:
            //: %1 is the title of a game or an app.
            return qsTr("%1 couldn't be moved").arg(name);
        case Shell.NoRoomToMove:
            //: %1 is the title of a game or an app.
            return qsTr("Not enough space to move %1").arg(name);
        case Shell.WaitForImport:
            return qsTr("Wait until the import finishes");
        case Shell.WaitForUpdate:
            return qsTr("Wait until the update finishes");
        case Shell.WaitForInstallation:
            return qsTr("Wait until the installation finishes");
        case Shell.WaitForEngine:
            return qsTr("Wait until the engine is added or removed");
        case Shell.WaitForCopy:
            return qsTr("Wait until the copy finishes");
        case Shell.ConnectToUpdate:
            return qsTr("Connect the charger to update");
        case Shell.ConnectToInstall:
            return qsTr("Connect the charger to install");
        case Shell.UpdateFound:
            //: %1 is the version of the system that the update brings.
            return qsTr("Version %1 is on the USB drive, ready to install from Settings\u00a0›\u00a0System").arg(name);
        case Shell.UpdateOnline:
            //: %1 is the version of the system that the update brings.
            return qsTr("Version %1 is available, ready to download from Settings\u00a0›\u00a0System").arg(name);
        case Shell.AppUpdate:
            //: %1 is the title of a game or an app. “Add” is the title of the page that brings games to the console.
            return qsTr("Update available for %1 on the page “Add”").arg(name);
        case Shell.AppUpdates:
            //: “Add” is the title of the page that brings games to the console.
            return qsTr("Updates available for %Ln games and apps on the page “Add”", "", count);
        case Shell.UpdateDamaged:
            return qsTr("The update on this USB drive is damaged");
        case Shell.UpdateReady:
            return qsTr("The system update is ready: restart to finish");
        case Shell.UpdateStopped:
            return qsTr("The system update stopped, and this console is unchanged");
        case Shell.Updated:
            //: %1 is the version of the system that the update brings.
            return qsTr("Updated to version %1").arg(name);
        case Shell.RolledBack:
            //: %1 is the version of the system that the update brings.
            return qsTr("The update to version %1 didn't start, so this console is back on the version before it").arg(name);
        case Shell.Crashed:
            if (app)
                return qsTr("%1 stopped unexpectedly").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 stopped unexpectedly, and your last save is safe").arg(name);
        case Shell.CrashedUnwatched:
            //: %1 is the title of a game or an app.
            return qsTr("%1 stopped unexpectedly").arg(name);
        case Shell.DisplayLost:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 was closed when the display restarted").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 was closed when the display restarted, and its save was kept").arg(name);
        case Shell.SaveFailed:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 was closed because its data couldn't be saved, perhaps because storage is full").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 was closed because its progress couldn't be saved, perhaps because storage is full").arg(name);
        case Shell.SaveUnreadable:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 couldn't start because its data can't be read").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 couldn't start because its save can't be read").arg(name);
        case Shell.NoRoomToStart:
            //: %1 is the title of a game or an app.
            return qsTr("%1 couldn't start, perhaps because storage is full").arg(name);
        case Shell.NotSavedStorageFull:
            if (app)
                //: %1 is the title of an app.
                return qsTr("Couldn't save the data of %1: storage is full, so keep the app open and free some space").arg(name);
            //: %1 is the title of a game.
            return qsTr("Couldn't save %1: storage is full, so keep the game open and free some space").arg(name);
        case Shell.NotSaved:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 couldn't save its data").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 couldn't save").arg(name);
        case Shell.ClosedUnsaved:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 closed without saving its latest data").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 closed without saving its latest progress").arg(name);
        case Shell.CrashedUnsaved:
            if (app)
                //: %1 is the title of an app.
                return qsTr("%1 stopped unexpectedly, and its latest data couldn't be saved").arg(name);
            //: %1 is the title of a game.
            return qsTr("%1 stopped unexpectedly, and its latest progress couldn't be saved").arg(name);
        case Shell.ContentUnreadable:
            //: %1 is the title of a game.
            return qsTr("%1 can't be read and may be damaged").arg(name);
        case Shell.DisplayFailed:
            //: %1 is the title of a game.
            return qsTr("%1 couldn't display its picture").arg(name);
        case Shell.StartFailed:
            //: %1 is the title of a game.
            return qsTr("%1 couldn't start").arg(name);
        case Shell.Unresponsive:
            //: %1 is the title of a game.
            return qsTr("%1 stopped responding and was closed").arg(name);
        case Shell.CloseFailed:
            //: %1 is the title of a game.
            return qsTr("%1 couldn't be closed").arg(name);
        case Shell.NotRemoved:
            //: %1 is the title of a game.
            return qsTr("%1 couldn't be removed").arg(name);
        case Shell.EngineRefused:
            return engineFailure(count);
        case Shell.EngineTakesGamesOf:
            return sameGames.arg(name);
        case Shell.EngineReady:
            //: %1 is the name of an engine.
            return qsTr("%1 is ready").arg(name);
        case Shell.EngineNotAdded:
            //: %1 is the name of an engine, %2 the reason, such as "Not enough space".
            return qsTr("%1 wasn't added · %2").arg(name).arg(engineFailure(count));
        case Shell.EngineDriveRemoved:
            //: %1 is the name of an engine.
            return qsTr("USB drive removed · %1 wasn't added").arg(name);
        case Shell.EngineNotRemoved:
            //: %1 is the name of an engine.
            return qsTr("%1 couldn't be removed").arg(name);
        case Shell.NoFileChosen:
            return qsTr("Include a file to import it");
        case Shell.FilesImported:
            if (others === 0)
                return qsTr("%Ln files imported", "", count);
            if (count === 0)
                return qsTr("%Ln files not imported", "", others);
            //: %Ln files are on the console; %L1 others are not.
            return qsTr("%Ln files imported · %L1 not imported", "", count).arg(others);
        case Shell.FilesInterrupted:
            return qsTr("USB drive removed · %Ln files imported", "", count);
        case Shell.NotWentBack:
            //: %1 is the title of a game.
            return qsTr("%1 couldn't go back to its previous version").arg(name);
        case Shell.PreviousNotDeleted:
            //: %1 is the title of a game.
            return qsTr("The previous version of %1 couldn't be deleted").arg(name);
        case Shell.SaveNotDeleted:
            return qsTr("The save couldn't be deleted");
        case Shell.DriveRemovedInGame:
            //: %1 is the title of a game.
            return qsTr("%1 was closed because its drive was removed").arg(name);
        case Shell.ConnectDrive:
            if (name === "")
                return qsTr("Connect the drive this game is on to play it");
            //: %1 is the name of a drive, such as "Samsung T7".
            return qsTr("Connect the drive %1 to play this game").arg(name);
        case Shell.DriveReady:
            return qsTr("The drive is ready, and new games go to it");
        case Shell.DriveNotPrepared:
            return qsTr("The drive couldn't be prepared for games");
        case Shell.DriveEjected:
            return qsTr("The drive can be removed now");
        case Shell.DriveNotEjected:
            return qsTr("The drive couldn't be ejected");
        case Shell.DriveNotForgotten:
            return qsTr("The drive couldn't be forgotten");
        case Shell.ChargeLimitUnchanged:
            return qsTr("The battery charge limit couldn't be changed");
        case Shell.GamesDriveUnreadable:
            return qsTr("The games on the drive can't be read");
        case Shell.WaitForDrive:
            return qsTr("Wait until the drive is ready");
        case Shell.WaitForMove:
            return qsTr("Wait until the move finishes");
        case Shell.DiscNotChanged:
            //: The player chose another disc of the open game, which could not be read.
            return qsTr("The disc couldn't be changed");
        case Shell.PictureSaved:
            //: A picture of the game was taken.
            return qsTr("Picture saved");
        case Shell.PictureNotSaved:
            return qsTr("The picture couldn't be saved");
        case Shell.PictureNotSavedStorageFull:
            return qsTr("The picture couldn't be saved because storage is full");
        case Shell.PicturesNotDeleted:
            return qsTr("Some pictures couldn't be deleted");
        case Shell.ConnectUsbDrive:
            return qsTr("Connect a USB drive to copy pictures");
        case Shell.PicturesCopied:
            return qsTr("%Ln pictures copied, and the drive can be removed", "", count);
        case Shell.PicturesCopiedDriveInUse:
            return qsTr("%Ln pictures copied, but the drive is still in use: turn the console off before you remove it", "", count);
        case Shell.PicturesNotCopied:
            return qsTr("The pictures couldn't be copied");
        case Shell.PicturesNotCopiedDriveInUse:
            return qsTr("The copy stopped, and the drive is still in use: turn the console off before you remove it");
        case Shell.NoRoomToCopy:
            return qsTr("Not enough space on the drive for these pictures");
        case Shell.DriveReadOnly:
            return qsTr("The drive can't be written to");
        case Shell.DriveBusy:
            return qsTr("The drive is in use");
        case Shell.DriveRemovedDuringCopy:
            return qsTr("The drive was removed before the copy finished");
        case Shell.SleepFailed:
            return qsTr("The console couldn't go to sleep");
        case Shell.RestartFailed:
            return qsTr("The console couldn't restart");
        case Shell.PowerOffFailed:
            return qsTr("The console couldn't power off");
        case Shell.ResetFailed:
            return qsTr("The console couldn't be reset");
        case Shell.ClockFailed:
            return qsTr("The console couldn't set its clock");
        case Shell.LanguageFailed:
            return qsTr("The console couldn't change its language");
        case Shell.NowOnThisScreen:
            return qsTr("Now showing on this screen");
        case Shell.NowOnExternalScreen:
            return qsTr("Now showing on the external display");
        case Shell.NowOnDisplay:
            //: %1 is the name of a display, such as "Samsung S90".
            return qsTr("Now showing on %1").arg(name);
        case Shell.SoundOnSpeakers:
            return qsTr("Sound: console speakers");
        case Shell.SoundOnHeadphones:
            return qsTr("Sound: headphones");
        case Shell.SoundOnTv:
            return qsTr("Sound: TV");
        case Shell.SoundOnDevice:
            //: %1 is the name of the headphones, the speaker or the TV that
            //: the sound comes out of.
            return qsTr("Sound: %1").arg(name);
        case Shell.SwitchFailed:
            return qsTr("The console couldn't switch screens");
        case Shell.ProfileNotAdded:
            return qsTr("The profile couldn't be added");
        case Shell.ProfileNotChanged:
            return qsTr("The profile couldn't be changed");
        case Shell.ProfileNotRemoved:
            return qsTr("The profile couldn't be deleted");
        case Shell.AchievementUnlocked:
            //: %1 is the title of an achievement.
            return qsTr("Achievement unlocked · %1").arg(name);
        case Shell.AccountRefused:
            return qsTr("Wrong name or password");
        case Shell.AccountUnconfirmed:
            //: The service has yet to see that the email address of the account is the player's.
            return qsTr("Confirm the address of the account on RetroAchievements first");
        case Shell.AccountUnanswered:
            return qsTr("RetroAchievements doesn't answer");
        case Shell.AccountNeedsUpdate:
            return qsTr("Update BathynomOS to sign in to RetroAchievements");
        case Shell.AccountNotAdded:
            return qsTr("The account couldn't be added");
        case Shell.BatteryLow:
            //: %1 is a percentage.
            return qsTr("Battery low: %1 %").arg(name);
        case Shell.BatteryAlmostEmpty:
            //: %1 is a percentage.
            return qsTr("Battery almost empty: %1 %").arg(name);
        case Shell.StorageAlmostFull:
            //: %1 is a size, such as "1.4 GB".
            return qsTr("Storage almost full: %1 left").arg(size(Number(name)));
        case Shell.StorageFilled:
            return qsTr("Storage full: remove games in Settings to free space");
        case Shell.Charging:
            //: %1 is a percentage.
            return qsTr("Charging: %1 %").arg(name);
        case Shell.Charged:
            return qsTr("Battery charged");
        case Shell.ControllerConnected:
            //: %1 is the number of a player, from 1.
            return qsTr("Controller %L1 connected").arg(count);
        case Shell.ControllerDisconnected:
            //: %1 is the number of a player, from 1.
            return qsTr("Controller %L1 disconnected").arg(count);
        case Shell.NetworkSetsClock:
            return networkSetsClock;
        case Shell.NetworkNeedsAccount:
            return qsTr("The console can't join a network that needs a user account");
        case Shell.NetworkTooOld:
            return qsTr("The console can't join a network whose protection is too old");
        case Shell.WifiBlocked:
            return wifiBlocked;
        case Shell.WifiLacksFiles:
            return qsTr("Wi-Fi isn't available");
        case Shell.BluetoothOff:
            return bluetoothOff;
        case Shell.BluetoothNeeded:
            return bluetoothNeeded;
        case Shell.DeviceConnecting:
            return connecting;
        case Shell.WaitForDevice:
            return waitForDevice;
        case Shell.DeviceNotForgotten:
            return qsTr("The device couldn't be forgotten");
        case Shell.CloseToTest:
            return closeToTest.arg(name);
        case Shell.CloseFirst:
            return closeFirst.arg(name);
        case Shell.GameClosing:
            return gameClosing.arg(name);
        case Shell.TestFailed:
            return qsTr("The controller's buttons can't be tested right now");
        default:
            return "";
        }
    }
}
