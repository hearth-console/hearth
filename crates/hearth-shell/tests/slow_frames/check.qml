import QtQuick
import Hearth.Design

// Fades the boot scene in as the console stops, on a machine that takes far
// longer than a refresh of the screen for each frame, then exits with 0 if
// the scene covered the window in the time of the fade.
Window {
    id: root

    readonly property int frameTime: 300
    property int frames: 0

    width: 1280
    height: 720
    visible: true

    onAfterAnimating: {
        if (!scene.leaving)
            return;
        frames += 1;
        const start = Date.now();
        while (Date.now() - start < frameTime) {}
    }

    Metrics {
        id: metrics

        viewHeight: root.height
        uiScale: 1
    }

    BootScene {
        id: scene

        anchors.fill: parent
        metrics: metrics
        showing: leaving
        fades: true
        onOpacityChanged: {
            if (opacity < 1)
                return;
            // The frame that the fade begins in, and the one that ends it.
            const most = 1 + Math.ceil(Tokens.durationSlow / root.frameTime);
            console.info("covered after", root.frames, "frames, of", most, "at most");
            Qt.exit(root.frames <= most ? 0 : 1);
        }
    }

    Timer {
        interval: 500
        running: true
        onTriggered: scene.leaving = true
    }

    Timer {
        interval: 10000
        running: true
        onTriggered: {
            console.error("never covered");
            Qt.exit(1);
        }
    }
}
