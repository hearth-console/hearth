//! Recipes (`protocols/recipe.md`): where a program is published, how to start it and which
//! files the player supplies.
//!
//! [`Recipe::parse`] reads the `recipe.toml` of a native game or an app, and
//! [`EngineRecipe::parse`] that of an engine that runs other games. They check all that can be
//! told from it alone. What an archive holds beside it, and what the downloads bring, is for
//! whoever installs it. [`Index::parse`] reads the list of those that one place publishes.

mod command;
mod index;
mod licence;
mod parse;
mod processor;
mod text;

use std::collections::BTreeMap;

use bathynomos_games::{Position, Words};

pub use command::{Command, FILES, HOME, PROGRAM, SettingValues};
use command::{Setting, Template};
pub use index::{EngineKind, INDEX, INDEX_LIMIT, Index, Listed, ListedEngine};
pub use licence::Licence;
pub use parse::{RecipeError, is_of_an_engine};
pub use processor::Processor;
pub use text::Text;

/// The name of the recipe itself in its archive.
pub const RECIPE: &str = "recipe.toml";

/// The recipe of a native game or an app, as its `recipe.toml` describes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Recipe {
    pub id: String,
    /// Grows with each change of the recipe.
    pub revision: u64,
    pub kind: Kind,
    pub title: Text,
    /// Of the program, as its project writes it.
    pub version: String,
    /// The name of the cover in the archive of the recipe.
    pub cover: Option<String>,
    pub network: bool,
    pub drives: bool,
    /// Whether the program can be used, and quit, by touch alone.
    pub touch: bool,
    /// Whether the program opens the on-screen keyboard itself.
    pub keyboard_on_request: bool,
    pub licence: Licence,
    /// Where the sources of the program are.
    pub sources: String,
    pub build: Build,
    /// Those that its programs are for, each once.
    pub processors: Vec<Processor>,
    pub platform: Platform,
    pub downloads: Vec<Download>,
    /// What the player supplies.
    pub files: Vec<PlayerFile>,
    /// The bytes that the preparation writes at most, for a recipe with one.
    pub preparation_space: Option<u64>,
    /// The marks of the buttons the game shows.
    pub marks: Option<Marks>,
    pub actions: Vec<Action>,
    pub shared: Option<Shared>,
    /// What a program keeps for one console alone, among what it writes.
    pub local: Vec<LayerPath>,
    exec: Vec<Template>,
    companion: Option<Vec<Template>>,
    prepare: Option<Vec<Template>>,
    environment: BTreeMap<String, Template>,
    words: BTreeMap<Setting, Words>,
}

impl Recipe {
    /// The recipe with the downloads for `processor` alone; none when its programs are not for it.
    pub fn on(mut self, processor: Processor) -> Option<Self> {
        self.downloads.retain(|download| download.is_for(processor));
        self.processors.contains(&processor).then_some(self)
    }

    /// What in the recipe says that it is BathynomOS's own, which only BathynomOS's may: an id that
    /// starts with `bathynomos-`, or the name of who built or published a part of it.
    pub fn claim_to_be_bathynomos(&self) -> Option<&str> {
        claim_to_be_bathynomos(self.ids(), &self.build, &self.downloads)
    }

    /// Whether every id in the recipe is one that only BathynomOS's own have.
    pub fn has_ids_of_bathynomos(&self) -> bool {
        self.ids().all(|id| is_id_of_bathynomos(id))
    }

    fn ids(&self) -> impl Iterator<Item = &String> {
        [&self.id]
            .into_iter()
            .chain(self.shared.as_ref().map(|shared| &shared.id))
    }
}

/// The recipe of an engine that the player brings. How to start it is in the manifest of the
/// engine, beside `recipe.toml`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EngineRecipe {
    /// That of the engine.
    pub id: String,
    /// Grows with each change of the recipe.
    pub revision: u64,
    /// The name of the engine.
    pub title: String,
    /// Of the engine, as its project writes it.
    pub version: String,
    pub licence: Licence,
    /// Where the sources of the engine are.
    pub sources: String,
    pub build: Build,
    /// As in [`Recipe`].
    pub processors: Vec<Processor>,
    pub downloads: Vec<Download>,
}

impl EngineRecipe {
    /// As [`Recipe::on`].
    pub fn on(mut self, processor: Processor) -> Option<Self> {
        self.downloads.retain(|download| download.is_for(processor));
        self.processors.contains(&processor).then_some(self)
    }

    /// What in the recipe says that it is BathynomOS's own, which none is, as
    /// [`Recipe::claim_to_be_bathynomos`].
    pub fn claim_to_be_bathynomos(&self) -> Option<&str> {
        claim_to_be_bathynomos([&self.id], &self.build, &self.downloads)
    }

    /// Whether its id is one that only BathynomOS's own have.
    pub fn has_id_of_bathynomos(&self) -> bool {
        is_id_of_bathynomos(&self.id)
    }
}

/// The first of `ids`, or else of the names of who made the program, that is BathynomOS's.
fn claim_to_be_bathynomos<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    build: &'a Build,
    downloads: &'a [Download],
) -> Option<&'a str> {
    let builder = match build {
        Build::Official => None,
        Build::Rebuilt { builder } | Build::Modified { builder } => Some(builder),
    };
    let publishers = downloads
        .iter()
        .filter_map(|download| Some(&download.publisher.as_ref()?.name));
    ids.into_iter()
        .find(|id| is_id_of_bathynomos(id))
        .or_else(|| {
            builder
                .into_iter()
                .chain(publishers)
                .find(|name| is_named_bathynomos(name))
        })
        .map(String::as_str)
}

/// Whether an id is one of those that only BathynomOS's own recipes have.
fn is_id_of_bathynomos(id: &str) -> bool {
    id.starts_with("bathynomos-")
}

/// Whether a name has the word "BathynomOS" for whoever reads it.
fn is_named_bathynomos(name: &str) -> bool {
    name.replace(text::is_ignorable, "")
        .to_lowercase()
        .contains("bathynomos")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Game,
    App,
}

impl Kind {
    /// Its name in a recipe.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::App => "app",
        }
    }
}

/// The system that the program was built for. What else a recipe runs is for Linux.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    #[default]
    Linux,
    Windows,
}

/// Who built the program, according to the recipe.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Build {
    /// Its project.
    Official,
    /// Someone else, from the sources of the project as they are.
    Rebuilt { builder: String },
    /// Someone else, from sources they changed.
    Modified { builder: String },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Download {
    /// The one that it is for, when it is not for all those of the recipe.
    pub processor: Option<Processor>,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
    pub content: Content,
    /// The directory of the program that it goes in, rather than the program's own.
    pub into: Option<String>,
    /// Who publishes it, when it is not a part of what its project publishes.
    pub publisher: Option<Publisher>,
}

impl Download {
    fn is_for(&self, processor: Processor) -> bool {
        self.processor.is_none_or(|own| own == processor)
    }

    /// The name that its address gives the file.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Content {
    /// One file, kept as it is under `name`.
    File { name: String, executable: bool },
    Archive {
        format: ArchiveFormat,
        /// Bytes it takes at most once unpacked.
        unpacked: u64,
        /// The AppImage in the archive that is unpacked in its place.
        inner: Option<String>,
        /// The directory whose content is taken, rather than all that was unpacked.
        root: Option<String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArchiveFormat {
    Tar,
    Zip,
    AppImage,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Publisher {
    pub name: String,
    pub licence: Licence,
    pub sources: String,
}

/// A file, or a folder, that the player supplies.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlayerFile {
    pub id: String,
    pub label: Text,
    pub offered: Offered,
    pub optional: bool,
    /// Where the program looks for it, when it takes no argument.
    pub place: Option<Place>,
}

/// What the player is offered for a [`PlayerFile`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Offered {
    /// The files with one of these names, whatever their case.
    Names(Vec<String>),
    /// The files with one of these extensions, in lowercase.
    Extensions(Vec<String>),
    /// The folders that directly hold a file of this name, whatever its case.
    FolderWith(String),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    At(LayerPath),
    /// In this directory, under the name that the recipe spells; the directory of the
    /// program or of its home when the path is empty.
    In(LayerPath),
}

/// A path below one of the two directories a program writes in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LayerPath {
    pub layer: Layer,
    pub path: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Program,
    Home,
}

impl Layer {
    /// The name of its directory, in a recipe and on the console.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Program => "program",
            Self::Home => "home",
        }
    }
}

/// The family of controllers whose button marks a game shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Marks {
    Xbox,
    PlayStation,
    Nintendo,
}

/// Something the player does in a game with buttons.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Action {
    pub name: Text,
    /// What the game receives: one button, or several pressed together.
    pub sends: Vec<Position>,
    /// The button it is on at first, when it is not the one it sends.
    pub at: Option<Position>,
}

/// Data that a player's games of one series have in common.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shared {
    pub id: String,
    pub title: Text,
    /// Below the home directory.
    pub place: String,
}
