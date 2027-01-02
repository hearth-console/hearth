//! The vendored Phosphor icons, as the path data the view fills.
//!
//! Each icon is one SVG path in a 256-unit view box (`assets/phosphor/`). The
//! files are embedded at build time; the view draws the path itself, in the
//! colour of the text beside it, so no image is decoded and tinted.

use crate::svg::attribute;

/// Phosphor names and their files, in the style that
/// `docs/design/design-system.md` gives each: fill, or bold for a glyph that
/// is only lines. An icon in both styles names its other one.
const ICONS: [(&str, &str); 88] = [
    (
        "airplane",
        include_str!("../assets/phosphor/airplane-fill.svg"),
    ),
    (
        "arrow-clockwise",
        include_str!("../assets/phosphor/arrow-clockwise-bold.svg"),
    ),
    (
        "arrow-counter-clockwise",
        include_str!("../assets/phosphor/arrow-counter-clockwise-bold.svg"),
    ),
    (
        "arrow-fat-line-up",
        include_str!("../assets/phosphor/arrow-fat-line-up-fill.svg"),
    ),
    (
        "arrow-fat-up",
        include_str!("../assets/phosphor/arrow-fat-up-fill.svg"),
    ),
    (
        "arrow-fat-up-bold",
        include_str!("../assets/phosphor/arrow-fat-up-bold.svg"),
    ),
    (
        "arrow-left",
        include_str!("../assets/phosphor/arrow-left-bold.svg"),
    ),
    (
        "arrow-right",
        include_str!("../assets/phosphor/arrow-right-bold.svg"),
    ),
    (
        "arrows-down-up",
        include_str!("../assets/phosphor/arrows-down-up-bold.svg"),
    ),
    (
        "arrows-out-line-horizontal",
        include_str!("../assets/phosphor/arrows-out-line-horizontal-bold.svg"),
    ),
    (
        "backspace",
        include_str!("../assets/phosphor/backspace-fill.svg"),
    ),
    (
        "battery-charging",
        include_str!("../assets/phosphor/battery-charging-fill.svg"),
    ),
    (
        "battery-full",
        include_str!("../assets/phosphor/battery-full-fill.svg"),
    ),
    (
        "battery-low",
        include_str!("../assets/phosphor/battery-low-fill.svg"),
    ),
    (
        "book-open",
        include_str!("../assets/phosphor/book-open-fill.svg"),
    ),
    ("books", include_str!("../assets/phosphor/books-fill.svg")),
    (
        "cards-three",
        include_str!("../assets/phosphor/cards-three-bold.svg"),
    ),
    ("camera", include_str!("../assets/phosphor/camera-fill.svg")),
    (
        "caret-left",
        include_str!("../assets/phosphor/caret-left-bold.svg"),
    ),
    (
        "caret-left-fill",
        include_str!("../assets/phosphor/caret-left-fill.svg"),
    ),
    (
        "caret-right",
        include_str!("../assets/phosphor/caret-right-bold.svg"),
    ),
    (
        "caret-right-fill",
        include_str!("../assets/phosphor/caret-right-fill.svg"),
    ),
    ("check", include_str!("../assets/phosphor/check-bold.svg")),
    (
        "circle-notch",
        include_str!("../assets/phosphor/circle-notch-bold.svg"),
    ),
    (
        "clock-counter-clockwise",
        include_str!("../assets/phosphor/clock-counter-clockwise-bold.svg"),
    ),
    (
        "columns",
        include_str!("../assets/phosphor/columns-bold.svg"),
    ),
    (
        "device-tablet",
        include_str!("../assets/phosphor/device-tablet-fill.svg"),
    ),
    (
        "devices",
        include_str!("../assets/phosphor/devices-fill.svg"),
    ),
    ("disc", include_str!("../assets/phosphor/disc-fill.svg")),
    (
        "dots-three",
        include_str!("../assets/phosphor/dots-three-bold.svg"),
    ),
    (
        "download-simple",
        include_str!("../assets/phosphor/download-simple-bold.svg"),
    ),
    ("eye", include_str!("../assets/phosphor/eye-fill.svg")),
    (
        "eye-slash",
        include_str!("../assets/phosphor/eye-slash-fill.svg"),
    ),
    ("file", include_str!("../assets/phosphor/file-fill.svg")),
    (
        "film-strip",
        include_str!("../assets/phosphor/film-strip-fill.svg"),
    ),
    (
        "folder",
        include_str!("../assets/phosphor/folder-simple-fill.svg"),
    ),
    (
        "game-controller",
        include_str!("../assets/phosphor/game-controller-fill.svg"),
    ),
    ("gauge", include_str!("../assets/phosphor/gauge-bold.svg")),
    (
        "gear-six",
        include_str!("../assets/phosphor/gear-six-fill.svg"),
    ),
    ("globe", include_str!("../assets/phosphor/globe-bold.svg")),
    (
        "hard-drive",
        include_str!("../assets/phosphor/hard-drive-fill.svg"),
    ),
    (
        "headphones",
        include_str!("../assets/phosphor/headphones-fill.svg"),
    ),
    ("house", include_str!("../assets/phosphor/house-fill.svg")),
    ("images", include_str!("../assets/phosphor/images-fill.svg")),
    (
        "keyboard",
        include_str!("../assets/phosphor/keyboard-fill.svg"),
    ),
    (
        "lightning",
        include_str!("../assets/phosphor/lightning-fill.svg"),
    ),
    (
        "list-bullets",
        include_str!("../assets/phosphor/list-bullets-bold.svg"),
    ),
    (
        "lock-simple",
        include_str!("../assets/phosphor/lock-simple-fill.svg"),
    ),
    (
        "microphone",
        include_str!("../assets/phosphor/microphone-fill.svg"),
    ),
    (
        "microphone-stage",
        include_str!("../assets/phosphor/microphone-stage-bold.svg"),
    ),
    (
        "monitor",
        include_str!("../assets/phosphor/monitor-fill.svg"),
    ),
    (
        "monitor-play",
        include_str!("../assets/phosphor/monitor-play-fill.svg"),
    ),
    ("moon", include_str!("../assets/phosphor/moon-fill.svg")),
    (
        "music-notes",
        include_str!("../assets/phosphor/music-notes-fill.svg"),
    ),
    (
        "network",
        include_str!("../assets/phosphor/network-fill.svg"),
    ),
    (
        "paper-plane-tilt",
        include_str!("../assets/phosphor/paper-plane-tilt-fill.svg"),
    ),
    ("pause", include_str!("../assets/phosphor/pause-fill.svg")),
    (
        "pencil-simple",
        include_str!("../assets/phosphor/pencil-simple-fill.svg"),
    ),
    ("play", include_str!("../assets/phosphor/play-fill.svg")),
    ("plus", include_str!("../assets/phosphor/plus-bold.svg")),
    ("power", include_str!("../assets/phosphor/power-bold.svg")),
    ("queue", include_str!("../assets/phosphor/queue-bold.svg")),
    ("repeat", include_str!("../assets/phosphor/repeat-bold.svg")),
    (
        "repeat-once",
        include_str!("../assets/phosphor/repeat-once-bold.svg"),
    ),
    ("scroll", include_str!("../assets/phosphor/scroll-bold.svg")),
    (
        "shuffle",
        include_str!("../assets/phosphor/shuffle-bold.svg"),
    ),
    (
        "skip-back",
        include_str!("../assets/phosphor/skip-back-fill.svg"),
    ),
    (
        "skip-forward",
        include_str!("../assets/phosphor/skip-forward-fill.svg"),
    ),
    (
        "speaker-high",
        include_str!("../assets/phosphor/speaker-high-fill.svg"),
    ),
    (
        "speaker-x",
        include_str!("../assets/phosphor/speaker-x-fill.svg"),
    ),
    (
        "squares-four",
        include_str!("../assets/phosphor/squares-four-fill.svg"),
    ),
    ("star", include_str!("../assets/phosphor/star-fill.svg")),
    (
        "subtitles",
        include_str!("../assets/phosphor/subtitles-fill.svg"),
    ),
    ("sun", include_str!("../assets/phosphor/sun-fill.svg")),
    ("swap", include_str!("../assets/phosphor/swap-fill.svg")),
    (
        "text-aa",
        include_str!("../assets/phosphor/text-aa-bold.svg"),
    ),
    ("trash", include_str!("../assets/phosphor/trash-fill.svg")),
    ("trophy", include_str!("../assets/phosphor/trophy-fill.svg")),
    ("usb", include_str!("../assets/phosphor/usb-fill.svg")),
    ("user", include_str!("../assets/phosphor/user-fill.svg")),
    (
        "warning",
        include_str!("../assets/phosphor/warning-fill.svg"),
    ),
    (
        "warning-circle",
        include_str!("../assets/phosphor/warning-circle-fill.svg"),
    ),
    (
        "waveform",
        include_str!("../assets/phosphor/waveform-bold.svg"),
    ),
    (
        "wifi-high",
        include_str!("../assets/phosphor/wifi-high-bold.svg"),
    ),
    (
        "wifi-low",
        include_str!("../assets/phosphor/wifi-low-bold.svg"),
    ),
    (
        "wifi-medium",
        include_str!("../assets/phosphor/wifi-medium-bold.svg"),
    ),
    (
        "wifi-none",
        include_str!("../assets/phosphor/wifi-none-bold.svg"),
    ),
    ("x", include_str!("../assets/phosphor/x-bold.svg")),
];

/// The side of every icon's square view box, whose origin is its top left.
pub const VIEW_BOX_SIZE: i32 = 256;

/// The SVG path data of the icon called `name`.
pub fn path(name: &str) -> Option<&'static str> {
    let (_, svg) = ICONS.iter().find(|(icon, _)| *icon == name)?;
    attribute(svg, "d")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_one_path_in_the_shared_view_box() {
        let view_box = format!("0 0 {VIEW_BOX_SIZE} {VIEW_BOX_SIZE}");
        for (name, svg) in ICONS {
            assert_eq!(attribute(svg, "viewBox"), Some(view_box.as_str()), "{name}");
            assert_eq!(svg.matches("<path").count(), 1, "{name}");
            assert!(
                path(name).is_some_and(|data| data.starts_with('M')),
                "{name}"
            );
        }
    }

    #[test]
    fn an_unknown_icon_has_no_path() {
        assert_eq!(path("unknown"), None);
    }
}
