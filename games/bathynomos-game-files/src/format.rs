//! The game files BathynomOS recognises, by system.

use std::borrow::Cow;

use bathynomos_id::SystemId;

use crate::disc::{Console, Container, Image};
use crate::discs;
use crate::installers;
use crate::region::Region;
use crate::windows;

/// File extensions of raw game files, lowercase, and what says the system of such a game.
/// Extensions that say neither the system nor how the file is laid out (`bin`) are not
/// recognised.
const TYPES: &[FileType] = &[
    FileType::of("gba", SystemId::Gba),
    FileType::of("gb", SystemId::Gb),
    FileType::of("gbc", SystemId::Gbc),
    FileType::of("nes", SystemId::Nes),
    FileType::of("sfc", SystemId::Snes),
    FileType::of("smc", SystemId::Snes),
    FileType::of("md", SystemId::Md),
    FileType::of("gen", SystemId::Md),
    FileType::of("sms", SystemId::Sms),
    FileType::of("gg", SystemId::Gg),
    FileType::of("nds", SystemId::Nds),
    FileType::n3ds_title("3ds"),
    FileType::n3ds_title("cci"),
    FileType::n3ds_title("cxi"),
    FileType::n3ds_title("3dsx"),
    FileType {
        extension: Cow::Borrowed("cia"),
        system: System::N3dsInstallable,
    },
    FileType::disc("chd", Image::Chd),
    FileType::disc("cue", Image::Cue),
    FileType::disc("gdi", Image::Gdi),
    FileType::disc("cdi", Image::Cdi),
    FileType::disc("cso", Image::Cso),
    FileType::disc("iso", Image::Iso),
    FileType::disc("gcm", Image::Nintendo(Container::Plain)),
    FileType::disc("ciso", Image::Nintendo(Container::Ciso)),
    FileType::disc("wbfs", Image::Nintendo(Container::Wbfs)),
    FileType::disc("gcz", Image::Nintendo(Container::Gcz)),
    FileType::disc("wia", Image::Nintendo(Container::Rvz)),
    FileType::disc("rvz", Image::Nintendo(Container::Rvz)),
    FileType {
        extension: Cow::Borrowed(discs::LIST_EXTENSION),
        system: System::Set,
    },
];

/// A type of game file, by its extension.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileType {
    extension: Cow<'static, str>,
    pub system: System,
}

/// What says the system of a game file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    /// Its extension.
    Of(SystemId),
    /// Its extension, for the Nintendo 3DS. Its headers say whether its console's keys
    /// protect it.
    N3dsTitle,
    /// Its extension, for a title that a Nintendo 3DS installs: a game, or what goes with
    /// one.
    N3dsInstallable,
    /// The disc it holds.
    InDisc(Image),
    /// The discs it lists.
    Set,
}

impl FileType {
    pub(crate) const fn of(extension: &'static str, system: SystemId) -> Self {
        Self {
            extension: Cow::Borrowed(extension),
            system: System::Of(system),
        }
    }

    const fn n3ds_title(extension: &'static str) -> Self {
        Self {
            extension: Cow::Borrowed(extension),
            system: System::N3dsTitle,
        }
    }

    const fn disc(extension: &'static str, image: Image) -> Self {
        Self {
            extension: Cow::Borrowed(extension),
            system: System::InDisc(image),
        }
    }

    /// Whether such a file may hold a game for one of `systems`.
    pub fn may_be_for(&self, systems: &[SystemId]) -> bool {
        match self.system {
            System::Of(system) => systems.contains(&system),
            System::N3dsTitle | System::N3dsInstallable => systems.contains(&SystemId::N3ds),
            System::InDisc(image) => image.systems().iter().any(|one| systems.contains(one)),
            System::Set => discs::SYSTEMS.iter().any(|one| systems.contains(one)),
        }
    }

    pub fn format(&self, system: SystemId) -> GameFormat {
        GameFormat {
            system,
            extension: self.extension.clone(),
            region: None,
        }
    }
}

/// The game in a title that a Nintendo 3DS installs, as the library keeps it.
pub const N3DS_PROGRAM: GameFormat = GameFormat {
    system: SystemId::N3ds,
    extension: Cow::Borrowed("cxi"),
    region: None,
};

/// Extension of BathynomOS game packages.
pub const PACKAGE_EXTENSION: &str = "bathynomos";

/// Extension of the files that hold a recipe.
pub const RECIPE_EXTENSION: &str = "bathynomos-recipe";

/// Extension of the files that hold an engine for developer mode.
pub const ENGINE_EXTENSION: &str = "bathynomos-engine";

/// Extension of ZIP archives, whose game files are imported like raw files.
pub const ZIP_EXTENSION: &str = "zip";

/// A recognised game file: its system and its extension as written in the table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GameFormat {
    pub system: SystemId,
    pub extension: Cow<'static, str>,
    /// Where the game was sold, when its disc tells it.
    pub region: Option<Region>,
}

impl GameFormat {
    /// A set of discs for `console`, whose entry file is their list.
    pub fn set(console: Console) -> Self {
        Self {
            system: console.system,
            extension: Cow::Borrowed(discs::LIST_EXTENSION),
            region: console.region,
        }
    }

    pub fn is_set(&self) -> bool {
        self.extension == discs::LIST_EXTENSION
    }
}

/// The games that the console takes: those of its engines' systems.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct GameTypes {
    systems: Vec<SystemId>,
    /// The files of the systems that player engines declare.
    declared: Vec<FileType>,
}

impl GameTypes {
    /// The games of `systems`, some of which may be `declared`, each by the extension of its
    /// games and its id.
    pub fn new(
        systems: Vec<SystemId>,
        declared: impl IntoIterator<Item = (String, SystemId)>,
    ) -> Self {
        let declared = declared.into_iter().map(|(extension, system)| FileType {
            extension: Cow::Owned(extension),
            system: System::Of(system),
        });
        Self {
            systems,
            declared: declared.collect(),
        }
    }

    /// The games of `systems`, which BathynomOS knows.
    pub fn known(systems: &[SystemId]) -> Self {
        Self::new(systems.to_vec(), [])
    }

    /// Whether these games include those of `system`.
    pub fn include(&self, system: SystemId) -> bool {
        self.systems.contains(&system)
    }

    /// The type of a game file from its name, one that BathynomOS knows or that an engine
    /// declares.
    pub fn file_type(&self, name: &str) -> Option<FileType> {
        file_type(name).or_else(|| {
            let extension = extension_of(name)?;
            self.declared
                .iter()
                .find(|declared| declared.extension == extension)
                .cloned()
        })
    }

    /// Whether a file of type `kind` may hold one of these games.
    pub fn may_hold(&self, kind: &FileType) -> bool {
        kind.may_be_for(&self.systems)
    }

    /// The extensions of the raw files of these games, for the import help. Packages
    /// (`.bathynomos`) and ZIP archives are not included.
    pub fn extensions(&self) -> Vec<&str> {
        TYPES
            .iter()
            .chain(&self.declared)
            .filter(|kind| self.may_hold(kind))
            .map(|kind| kind.extension.as_ref())
            .collect()
    }
}

/// The type of a game file of a system that BathynomOS knows, from its name (a file name, or a
/// ZIP entry name with `/` or `\` separators), whatever the case of its extension.
pub fn file_type(name: &str) -> Option<FileType> {
    let extension = extension_of(name)?;
    TYPES
        .iter()
        .find(|known| known.extension == extension)
        .cloned()
}

/// Whether a folder or file name on a drive, or a component of a ZIP entry name, is
/// system data rather than the player's: hidden entries (including the `._` metadata
/// files macOS writes beside every file on FAT and exFAT, and its `__MACOSX` folder in
/// archives) and the recycle bin and volume data of Windows.
pub fn is_system_entry(name: &str) -> bool {
    name.starts_with('.')
        || ["__MACOSX", "$RECYCLE.BIN", "System Volume Information"]
            .iter()
            .any(|system| name.eq_ignore_ascii_case(system))
}

/// The last component of a file or entry name.
pub fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// The base name without its extension.
pub fn stem(name: &str) -> &str {
    let base = base_name(name);
    match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    }
}

/// The lowercase extension of a file or entry name.
pub fn extension_of(name: &str) -> Option<String> {
    let base = base_name(name);
    let (stem, extension) = base.rsplit_once('.')?;
    (!stem.is_empty()).then(|| extension.to_ascii_lowercase())
}

/// Extensions with a use beside those of raw game files: archives, the parts of a disc,
/// installers and covers.
const OTHER_EXTENSIONS: [&str; 11] = [
    PACKAGE_EXTENSION,
    RECIPE_EXTENSION,
    ENGINE_EXTENSION,
    ZIP_EXTENSION,
    installers::PART,
    installers::PACKAGE,
    installers::PACKAGE_ARCHIVE,
    windows::PROGRAM_EXTENSION,
    "png",
    "jpg",
    "jpeg",
];

/// Every extension that BathynomOS has a use for, which a player engine cannot take for the games
/// of a system it declares.
pub fn known_extensions() -> Vec<&'static str> {
    TYPES
        .iter()
        .map(|kind| kind.extension.as_ref())
        .chain(OTHER_EXTENSIONS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_extension_is_lowercase_and_unique() {
        for (index, FileType { extension, .. }) in TYPES.iter().enumerate() {
            assert_eq!(extension, &extension.to_ascii_lowercase());
            assert!(
                TYPES[index + 1..]
                    .iter()
                    .all(|other| other.extension != *extension),
                "{extension}"
            );
            assert_ne!(extension, PACKAGE_EXTENSION);
            assert_ne!(extension, ZIP_EXTENSION);
        }
    }

    fn system(name: &str) -> Option<SystemId> {
        match file_type(name)?.system {
            System::Of(system) => Some(system),
            System::N3dsTitle | System::N3dsInstallable => Some(SystemId::N3ds),
            System::InDisc(_) | System::Set => None,
        }
    }

    #[test]
    fn a_file_type_ignores_case_and_folders() {
        assert_eq!(system("a/Game.SFC"), Some(SystemId::Snes));
        assert_eq!(system("a\\b\\game.gen"), Some(SystemId::Md));
        assert_eq!(
            file_type("x.Gba").map(|kind| kind.extension),
            Some("gba".into())
        );
        assert_eq!(system("GAME.NDS"), Some(SystemId::Nds));
        assert_eq!(system("Game.3DSX"), Some(SystemId::N3ds));
        assert_eq!(system("game.bin"), None);
        assert_eq!(system("gba"), None);
        assert_eq!(system(".gba"), None);
        assert_eq!(system("dir.gba/game"), None);
    }

    #[test]
    fn system_entries_are_recognised() {
        for name in [
            "._Game.sfc",
            ".Trashes",
            "__MACOSX",
            "$Recycle.Bin",
            "System Volume Information",
        ] {
            assert!(is_system_entry(name), "{name}");
        }
        assert!(!is_system_entry("Games"));
    }

    #[test]
    fn names_split_on_both_separators() {
        assert_eq!(base_name("a/b\\c.sfc"), "c.sfc");
        assert_eq!(stem("roms\\Zelda (USA).sfc"), "Zelda (USA)");
        assert_eq!(stem("noext"), "noext");
        assert_eq!(stem(".hidden"), ".hidden");
    }

    fn extensions(systems: &[SystemId]) -> Vec<String> {
        let types = GameTypes::known(systems);
        types.extensions().into_iter().map(Into::into).collect()
    }

    #[test]
    fn extensions_follow_the_systems_given() {
        assert_eq!(extensions(&[SystemId::Gba]), ["gba"]);
        assert_eq!(
            extensions(&[SystemId::Md, SystemId::Snes]),
            ["sfc", "smc", "md", "gen"]
        );
        assert_eq!(extensions(&[SystemId::Sms, SystemId::Gg]), ["sms", "gg"]);
        assert_eq!(extensions(&[SystemId::Nds]), ["nds"]);
        assert_eq!(extensions(&[SystemId::Ps1]), ["chd", "cue", "m3u"]);
        assert_eq!(
            extensions(&[SystemId::Gc]),
            ["iso", "gcm", "ciso", "wbfs", "gcz", "wia", "rvz", "m3u"]
        );
        assert_eq!(extensions(&[SystemId::Psp]), ["chd", "cso", "iso"]);
        assert_eq!(
            extensions(&[SystemId::Ps2]),
            ["chd", "cue", "cso", "iso", "m3u"]
        );
    }
}
