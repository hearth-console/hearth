//! The format of recipes: what a whole one says, and what is refused.

use std::collections::BTreeMap;

use bathynomos_games::Position;
use bathynomos_recipe::{
    ArchiveFormat, Build, Content, Download, EngineRecipe, Kind, Layer, LayerPath, Marks, Offered,
    Place, Platform, Processor, Recipe, RecipeError, SettingValues, is_of_an_engine,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const GAME: &str = include_str!("game.toml");
const APP: &str = include_str!("app.toml");
const ENGINE: &str = include_str!("engine-recipe.toml");

fn settings() -> SettingValues {
    let text = str::to_owned;
    SettingValues {
        language: text("fr"),
        interface_size: text("large"),
        reduced_motion: text("false"),
        button_labels: text("xbox"),
        confirm_button: text("bottom"),
        picture: text("sharp"),
        surround: text("black"),
        fill_screen: text("true"),
        vibration: text("true"),
        player: text("Ana {home}"),
    }
}

fn files(present: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
    present
        .iter()
        .map(|&(id, extension)| (id.to_owned(), extension.map(str::to_owned)))
        .collect()
}

/// The recipe with `from`, which it has once, replaced by `to`.
fn changed(recipe: &str, from: &str, to: &str) -> String {
    assert_eq!(recipe.matches(from).count(), 1, "{from}");
    recipe.replace(from, to)
}

#[test]
fn a_game_is_read_whole() -> TestResult {
    let recipe = Recipe::parse(GAME)?;
    assert_eq!((recipe.id.as_str(), recipe.revision), ("example-quest", 3));
    assert_eq!(recipe.kind, Kind::Game);
    assert_eq!(recipe.title.in_language("fr"), "La Quête");
    assert!(!recipe.network && !recipe.drives && !recipe.touch && !recipe.keyboard_on_request);
    assert_eq!(
        recipe.build,
        Build::Modified {
            builder: "Example Builds".to_owned()
        }
    );
    let [program, data, list] = recipe.downloads.as_slice() else {
        return Err("three downloads".into());
    };
    assert_eq!(
        program.content,
        Content::Archive {
            format: ArchiveFormat::Tar,
            unpacked: 60_000_000,
            inner: None,
            root: Some("quest-1.4.0".to_owned()),
        }
    );
    assert_eq!(program.sha256[..2], [0x01, 0x23]);
    assert_eq!(data.into.as_deref(), Some("data/music"));
    let publisher = data.publisher.as_ref().ok_or("a publisher")?;
    assert_eq!(publisher.name, "Example Music");
    assert_eq!(
        list.content,
        Content::File {
            name: "list.txt".to_owned(),
            executable: false
        }
    );
    let [original, patch, extra] = recipe.files.as_slice() else {
        return Err("three files".into());
    };
    assert_eq!(
        original.offered,
        Offered::FolderWith("quest.dat".to_owned())
    );
    assert!(patch.optional);
    assert_eq!(
        extra.place,
        Some(Place::In(LayerPath {
            layer: Layer::Home,
            path: ".local/share/quest".to_owned()
        }))
    );
    assert_eq!(recipe.preparation_space, Some(300_000_000));
    assert_eq!(recipe.marks, Some(Marks::Xbox));
    assert_eq!(recipe.actions[1].sends, [Position::Select, Position::Start]);
    assert_eq!(recipe.actions[1].at, Some(Position::L3));
    let shared = recipe.shared.as_ref().ok_or("shared data")?;
    assert_eq!(shared.place, ".local/share/heroes");
    assert_eq!(recipe.local[0].path, ".config/quest/video.cfg");
    assert_eq!(recipe.claim_to_be_bathynomos(), None);
    Ok(())
}

#[test]
fn a_command_has_its_placeholders_replaced_once() -> TestResult {
    let recipe = Recipe::parse(GAME)?;
    let both = files(&[("original", None), ("patch", Some("exa"))]);
    let start = recipe.start(&both, &settings());
    assert_eq!(
        start.arguments,
        [
            "/run/bathynomos/program/bin/quest",
            "--data",
            "/run/bathynomos/files/original",
            "--patch=/run/bathynomos/files/patch.exa",
            "--name=Ana {home}",
            "--language=french",
        ]
    );
    assert_eq!(
        start.environment,
        BTreeMap::from(
            [
                ("QUEST_FULL", "true"),
                (
                    "QUEST_LIBS",
                    "/run/bathynomos/program/lib:/run/bathynomos/home/lib"
                ),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
        )
    );
    let mut german = settings();
    german.language = "de".to_owned();
    let start = recipe.start(&files(&[("original", None)]), &german);
    assert_eq!(
        start.arguments[3..],
        ["--name=Ana {home}", "--language=english"]
    );
    let mut canadian = settings();
    canadian.language = "fr-CA".to_owned();
    let start = recipe.start(&files(&[("original", None)]), &canadian);
    assert_eq!(start.arguments[4], "--language=french");
    Ok(())
}

#[test]
fn a_preparation_is_told_nothing_of_the_player() -> TestResult {
    let recipe = Recipe::parse(GAME)?;
    let preparation = recipe
        .preparation(&files(&[("original", None)]))
        .ok_or("a preparation")?;
    assert_eq!(
        preparation.arguments,
        [
            "/run/bathynomos/program/bin/quest",
            "--prepare",
            "/run/bathynomos/files/original"
        ]
    );
    assert_eq!(
        preparation.environment.keys().collect::<Vec<_>>(),
        ["QUEST_LIBS"]
    );
    Ok(())
}

#[test]
fn an_app_reads_the_drives_and_follows_the_buttons() -> TestResult {
    let recipe = Recipe::parse(APP)?;
    assert_eq!(recipe.kind, Kind::App);
    assert!(recipe.network && recipe.drives && recipe.keyboard_on_request);
    assert!(!recipe.touch, "unless it says so");
    assert_eq!(recipe.preparation(&BTreeMap::new()), None);
    let start = recipe.start(&BTreeMap::new(), &settings());
    assert_eq!(
        start.arguments,
        [
            "/run/bathynomos/program/AppRun",
            "--films",
            "/run/bathynomos/drives",
            "--marks=xbox",
            "--confirm=bottom",
        ]
    );
    assert_eq!(
        start.environment,
        BTreeMap::from(
            [
                ("APPDIR", "/run/bathynomos/program"),
                ("FILMS_CACHE", "small"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
        )
    );
    assert_eq!(recipe.claim_to_be_bathynomos(), None);
    Ok(())
}

#[test]
fn a_newer_format_is_told_from_a_wrong_one() {
    let format = |format: &str| Recipe::parse(&changed(GAME, "format = 1", format));
    assert_eq!(format("format = 2"), Err(RecipeError::NewerFormat(2)));
    // Whatever else it holds, which this version cannot know.
    assert_eq!(
        Recipe::parse("format = 2\nnew = true"),
        Err(RecipeError::NewerFormat(2))
    );
    for wrong in ["format = 0", "format = \"1\"", ""] {
        assert!(
            matches!(format(wrong), Err(RecipeError::Invalid(_))),
            "{wrong}"
        );
    }
}

const BOTH: &str = "processors = [\"x86_64\", \"aarch64\"]";
const LIST: &str = "url = \"https://example.org/quest/1.4.0/list.txt\"";
/// The same file as the list, for the other processor.
const OTHER_LIST: &str = r#"
[[download]]
processor = "aarch64"
url = "https://example.org/quest/1.4.0/list-arm.txt"
size = 300
sha256 = "3123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
kind = "file"
name = "list.txt"

[prepare]"#;

fn with_two_lists() -> String {
    let list = changed(GAME, LIST, &format!("processor = \"x86_64\"\n{LIST}"));
    changed(&list, "\n[prepare]", OTHER_LIST)
}

#[test]
fn a_processor_gets_its_downloads_and_those_of_all() -> TestResult {
    let recipe = Recipe::parse(&with_two_lists())?;
    assert_eq!(recipe.processors, [Processor::X86_64, Processor::Aarch64]);
    assert_eq!(recipe.downloads.len(), 4);
    for (processor, list) in [
        (Processor::X86_64, "list.txt"),
        (Processor::Aarch64, "list-arm.txt"),
    ] {
        let recipe = recipe.clone().on(processor).ok_or("not for it")?;
        let names: Vec<_> = recipe.downloads.iter().map(Download::file_name).collect();
        assert_eq!(names, ["quest.tar.xz", "music.zip", list]);
    }

    let one = |recipe: &str| changed(recipe, BOTH, "processors = [\"aarch64\"]");
    let game = Recipe::parse(&one(GAME))?;
    assert!(game.clone().on(Processor::Aarch64).is_some());
    assert!(game.on(Processor::X86_64).is_none());
    let engine = EngineRecipe::parse(&one(ENGINE))?;
    assert!(engine.clone().on(Processor::Aarch64).is_some());
    assert!(engine.on(Processor::X86_64).is_none());
    Ok(())
}

#[test]
fn a_download_says_its_processor_only_to_tell_it_from_another() {
    let both = with_two_lists();
    let only = |processor: &str| changed(&both, BOTH, &format!("processors = [\"{processor}\"]"));
    let for_arm =
        |recipe: &str| recipe.replace("[[download]]", "[[download]]\nprocessor = \"aarch64\"");
    for refused in [
        changed(GAME, BOTH, ""),
        changed(GAME, BOTH, "processors = []"),
        changed(GAME, BOTH, "processors = [\"x86_64\", \"x86_64\"]"),
        changed(GAME, BOTH, "processors = [\"x86_64\", \"riscv64\"]"),
        only("x86_64"),
        only("aarch64"),
        // Twice the same file for one processor, and nothing for the other.
        changed(&both, "processor = \"x86_64\"\n", ""),
        for_arm(GAME),
        for_arm(ENGINE),
    ] {
        let read = if is_of_an_engine(&refused) {
            EngineRecipe::parse(&refused).map(|_| ())
        } else {
            Recipe::parse(&refused).map(|_| ())
        };
        assert!(
            matches!(read, Err(RecipeError::Invalid(_) | RecipeError::Syntax(..))),
            "{read:?} of {refused}"
        );
    }
}

/// The game, for Windows, with a server beside it.
fn with_companion() -> String {
    let game = GAME
        .lines()
        .map(|line| match line.starts_with("processors") {
            true => "processors = [\"x86_64\"]\nplatform = \"windows\"",
            false => line,
        })
        .collect::<Vec<_>>()
        .join("\n");
    game + "\n[companion]\nexec = [\"{program}/server\", \"{file:patch}\", \"--name={player}\"]\n"
}

#[test]
fn a_program_for_windows_may_have_a_companion() -> TestResult {
    let linux = Recipe::parse(GAME)?;
    assert_eq!(linux.platform, Platform::Linux);
    assert_eq!(linux.companion(&files(&[]), &settings()), None);

    let windows = Recipe::parse(&with_companion())?;
    assert_eq!(windows.platform, Platform::Windows);
    let companion = windows
        .companion(&files(&[]), &settings())
        .ok_or("a companion")?;
    assert_eq!(
        companion.arguments,
        ["/run/bathynomos/program/server", "--name=Ana {home}"]
    );
    assert_eq!(
        companion.environment.get("QUEST_FULL").map(String::as_str),
        Some("true")
    );
    Ok(())
}

#[test]
fn what_goes_with_windows_alone_is_refused_elsewhere() {
    let windows = with_companion();
    for (recipe, why) in [
        (
            changed(&windows, "platform = \"windows\"", ""),
            "a companion goes with a program for Windows",
        ),
        (
            changed(
                &windows,
                "processors = [\"x86_64\"]",
                "processors = [\"x86_64\", \"aarch64\"]",
            ),
            "a program for Windows is for x86_64 alone",
        ),
        (
            format!("platform = \"windows\"\n{APP}"),
            "a program for Windows is a game",
        ),
        (
            changed(&windows, "{program}/server", "server"),
            "companion.exec does not start with a program below {program}",
        ),
    ] {
        assert_eq!(
            Recipe::parse(&recipe),
            Err(RecipeError::Invalid(why.to_owned()))
        );
    }
}

#[test]
fn only_an_app_is_used_by_touch() -> TestResult {
    let touch =
        |recipe: &str| Recipe::parse(&changed(recipe, "format = 1", "format = 1\ntouch = true"));
    assert!(touch(APP)?.touch);
    let refused = Err(RecipeError::Invalid("touch is for apps".to_owned()));
    assert_eq!(touch(GAME), refused);
    Ok(())
}

#[test]
fn what_breaks_the_format_is_refused() {
    for (from, to) in [
        ("revision = 3", "revision = 0"),
        ("revision = 3", "revision = 3\nunknown = true"),
        ("id = \"example-quest\"", "id = \"Example\""),
        ("type = \"game\"", "type = \"tool\""),
        ("type = \"game\"", "type = \"game\"\ndrives = true"),
        (
            "type = \"game\"",
            "type = \"game\"\nkeyboard = \"on-request\"",
        ),
        ("version = \"1.4.0\"", "version = \"\""),
        ("cover = \"cover.png\"", "cover = \"../cover.png\""),
        ("licence = \"GPL-2.0-only\"", "licence = \"GPL v2\""),
        ("builder = \"Example Builds\"", ""),
        ("build = \"modified\"", "build = \"official\""),
        (
            "\"{program}/bin/quest\", \"--data\"",
            "\"/usr/bin/sh\", \"--data\"",
        ),
        (
            "\"{program}/bin/quest\", \"--data\"",
            "\"{program}/../sh\", \"--data\"",
        ),
        (
            "\"{program}/bin/quest\", \"--data\"",
            "\"{program}/{language}\", \"--data\"",
        ),
        ("--name={player}", "{player}"),
        ("--name={player}", "--name={unknown}"),
        ("--name={player}", "--name={player"),
        ("--name={player}", "--name=player}"),
        ("--name={player}", "--name={button_labels}"),
        ("--name={player}", "--name={confirm_button}"),
        ("--name={player}", "--name={drives}"),
        ("--patch={file:patch}", "--patch={file:extra}"),
        ("--patch={file:patch}", "--patch={file:absent}"),
        ("\"--prepare\"", "\"--prepare={language}\""),
        ("space = 300000000", "space = 0"),
        ("QUEST_FULL", "HOME"),
        ("QUEST_FULL", "XDG_DATA_HOME"),
        ("QUEST_FULL", "BATHYNOMOS_APP"),
        ("QUEST_FULL", "\"1QUEST\""),
        (
            "https://example.org/quest/1.4.0/quest.tar.xz",
            "http://example.org/quest",
        ),
        (
            "https://example.org/quest/1.4.0/quest.tar.xz",
            "https:///quest",
        ),
        (
            "https://example.org/quest/1.4.0/quest.tar.xz",
            "https://a@example.org/quest",
        ),
        ("unpacked = 60000000", ""),
        (
            "unpacked = 60000000",
            "unpacked = 60000000\nname = \"quest\"",
        ),
        ("root = \"quest-1.4.0\"", "root = \"/quest\""),
        ("into = \"data/music\"", "into = \"data/../..\""),
        ("from = \"Example Music\"", ""),
        ("name = \"list.txt\"", ""),
        ("name = \"list.txt\"", "name = \"a/list.txt\""),
        ("name = \"list.txt\"", "name = \"list.txt\"\nroot = \"a\""),
        ("folder_with = \"quest.dat\"", ""),
        (
            "folder_with = \"quest.dat\"",
            "folder_with = \"quest.dat\"\nnames = [\"a\"]",
        ),
        ("extensions = [\"exa\"]", "extensions = []"),
        ("extensions = [\"exa\"]", "extensions = [\".exa\"]"),
        (
            "extensions = [\"exa\"]",
            "extensions = [\"exa\"]\nplace = \"home/.quest/\"",
        ),
        ("id = \"patch\"", "id = \"original\""),
        ("home/.local/share/quest/", "/home/quest"),
        ("home/.local/share/quest/", "home"),
        ("home/.local/share/quest/", "home/.local/share/heroes/"),
        ("home/.local/share/quest/", "home/.local/share"),
        (
            "[prepare]",
            "[[file]]\nid = \"map\"\nlabel = \"Map\"\nnames = [\"a\"]\nplace = \"program/a\"\n[[file]]\nid = \"text\"\nlabel = \"Text\"\nnames = [\"b\"]\nplace = \"program/A/b\"\n[prepare]",
        ),
        ("other = \"english\"", "other = \"a\\u0000\""),
        ("--name={player}", "{language}{player}"),
        ("QUEST_FULL", "STATE_DIRECTORY"),
        ("[settings.language]", "[settings.button_labels]"),
        (
            "[[file]]\nid = \"patch\"",
            "[[file]]\nid = \"demo\"\nlabel = \"Demo\"\nnames = [\"a\"]\nplace = \"home/.local/share/quest/DEMO.dat\"\n[[file]]\nid = \"patch\"",
        ),
        (
            "[prepare]",
            "[[download]]\nurl = \"https://a.b\"\nsize = 1\nsha256 = \"2123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"\nkind = \"file\"\nname = \"list.txt\"\n[prepare]",
        ),
        ("sends = [\"south\"]", "sends = []"),
        ("sends = [\"south\"]", "sends = [\"south\", \"south\"]"),
        ("sends = [\"south\"]", "sends = [\"start\", \"select\"]"),
        ("sends = [\"south\"]", "sends = [\"south\"]\nat = \"l3\""),
        ("sends = [\"south\"]", "sends = [\"home\"]"),
        (
            "name = { en = \"Jump\", fr = \"Sauter\" }",
            "name = { fr = \"Sauter\" }",
        ),
        ("other = \"english\"", ""),
        ("[settings.language]", "[settings.player]"),
        (
            "place = \"home/.local/share/heroes\"",
            "place = \"program/heroes\"",
        ),
        (
            "local = [\"home/.config/quest/video.cfg\"]",
            "local = [\"home/\"]",
        ),
        (
            "local = [\"home/.config/quest/video.cfg\"]",
            "local = [\"etc/video.cfg\"]",
        ),
    ] {
        let refused = Recipe::parse(&changed(GAME, from, to));
        assert!(
            matches!(
                refused,
                Err(RecipeError::Invalid(_) | RecipeError::Syntax(..))
            ),
            "{from} as {to}: {refused:?}"
        );
    }
    for (from, to) in [
        ("[environment]", "[environment]\nAPPDIR = \"/\""),
        (
            "[environment]",
            "[[action]]\nname = \"Go\"\nsends = [\"south\"]\n[environment]",
        ),
        ("type = \"app\"", "type = \"app\"\nmarks = \"xbox\""),
        ("drives = true", ""),
    ] {
        let refused = Recipe::parse(&changed(APP, from, to));
        assert!(
            matches!(refused, Err(RecipeError::Invalid(_))),
            "{from} as {to}: {refused:?}"
        );
    }
}

#[test]
fn a_file_may_not_take_the_place_of_the_shared_data() {
    let taken = changed(GAME, "home/.local/share/quest/", "home/.local/share/")
        .replace("demo.dat", "heroes");
    assert_eq!(
        Recipe::parse(&taken),
        Err(RecipeError::Invalid(
            "the file extra is in the way of shared.place".to_owned()
        ))
    );
}

#[test]
fn only_bathynomos_own_recipes_may_bear_its_name() -> TestResult {
    for (from, to) in [
        ("id = \"example-quest\"", "id = \"bathynomos-quest\""),
        ("id = \"example-heroes\"", "id = \"bathynomos-heroes\""),
        ("\"Example Builds\"", "\"The BathynomOS Team\""),
        ("\"Example Music\"", "\"BATHYNOMOS\""),
        ("\"Example Music\"", "\"B\u{200d}athynomOS\""),
        ("\"Example Music\"", "\"Bathy\u{fe0f}nomOS\""),
    ] {
        let recipe = Recipe::parse(&changed(GAME, from, to))?;
        assert!(recipe.claim_to_be_bathynomos().is_some(), "{to}");
    }
    Ok(())
}

#[test]
fn an_engine_is_described_by_its_downloads_alone() -> TestResult {
    let recipe = EngineRecipe::parse(ENGINE)?;
    assert_eq!((recipe.id.as_str(), recipe.revision), ("example-runner", 2));
    assert_eq!(recipe.title, "Example Runner");
    assert_eq!(recipe.build, Build::Official);
    let [runner] = recipe.downloads.as_slice() else {
        return Err("one download".into());
    };
    assert_eq!(runner.file_name(), "runner-3.1.tar.xz");
    assert_eq!(recipe.claim_to_be_bathynomos(), None);

    let engine = EngineRecipe::parse(&changed(ENGINE, "example-runner", "bathynomos-runner"))?;
    assert!(engine.claim_to_be_bathynomos().is_some());
    Ok(())
}

#[test]
fn an_engine_leaves_the_rest_to_its_manifest() {
    let engine = "type = \"engine\"";
    for more in [
        "cover = \"cover.png\"",
        "network = false",
        "drives = false",
        "keyboard = \"on-request\"",
        "exec = [\"{program}/runner\"]",
        "environment = { RUNNER = \"1\" }",
        "marks = \"xbox\"",
        "file = []",
        "action = []",
        "prepare = { exec = [\"{program}/runner\"], space = 1 }",
        "settings.language = { other = \"english\" }",
        "shared = { id = \"a\", title = \"A\", place = \"home/a\" }",
        "saves = { local = [\"home/a\"] }",
    ] {
        let refused = EngineRecipe::parse(&changed(ENGINE, engine, &format!("{engine}\n{more}")));
        assert!(
            matches!(refused, Err(RecipeError::Syntax(..))),
            "{more}: {refused:?}"
        );
    }
    let long = "a".repeat(33);
    for (from, to) in [
        ("revision = 2", "revision = 0"),
        ("\"example-runner\"", &format!("{long:?}")),
        (
            "title = \"Example Runner\"",
            "title = { en = \"Example Runner\" }",
        ),
        ("version = \"3.1\"", "version = \"\""),
        ("licence = \"GPL-2.0-or-later\"", ""),
        ("build = \"official\"", "build = \"rebuilt\""),
        (
            ENGINE.split_once("[[download]]").map_or("", |(_, it)| it),
            "",
        ),
    ] {
        let refused = EngineRecipe::parse(&changed(ENGINE, from, to));
        assert!(
            matches!(
                refused,
                Err(RecipeError::Invalid(_) | RecipeError::Syntax(..))
            ),
            "{from} as {to}: {refused:?}"
        );
    }
}

#[test]
fn a_recipe_is_read_as_what_its_type_says() {
    assert!(is_of_an_engine(ENGINE));
    // Even one that this version cannot read.
    assert!(is_of_an_engine("format = 2\ntype = \"engine\"\nnew = true"));
    for other in [GAME, APP, "format = 1", "type = \"engine\"\ntype"] {
        assert!(!is_of_an_engine(other));
        assert!(EngineRecipe::parse(other).is_err());
    }
    assert!(Recipe::parse(ENGINE).is_err());
}
