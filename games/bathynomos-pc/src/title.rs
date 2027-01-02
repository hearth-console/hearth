//! What the engine runs: a Windows program of the game's files, or what a
//! recipe starts ([ADR 0114](../../../docs/adr/0114-windows-games-from-recipes.md)).

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, ensure};
use bathynomos_recipe::{Platform, RECIPE, Recipe, SettingValues};
use bathynomos_recipe_run::{Installed, SETUP, read_recipe};

use crate::Run;
use crate::layers::{Content, PLAYER_LAYERS, RECIPE_PLAYER_LAYERS};
use crate::proton::Proton;

/// The header of a DOS program, which every Windows one starts with.
const PROGRAM: &[u8] = b"MZ";

/// The size and the class that start every shortcut of Windows.
const SHORTCUT: &[u8] = &[
    0x4c, 0, 0, 0, 0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46,
];

/// A game, from where its files are to what starts it.
#[derive(Debug)]
pub struct Title {
    /// The program, or the recipe.
    pub path: PathBuf,
    /// The directory of its files.
    pub directory: PathBuf,
    origin: Origin,
}

#[derive(Debug)]
enum Origin {
    /// The files that the player brought.
    Files,
    /// What an installer wrote.
    Installer,
    Recipe(Box<FromRecipe>),
}

#[derive(Debug)]
struct FromRecipe {
    recipe: Recipe,
    installed: Installed,
    settings: SettingValues,
}

impl Title {
    /// What `run` asks for, which is there and can be started.
    pub fn open(run: &Run) -> anyhow::Result<Title> {
        let origin = if run.content == run.content_dir.join(RECIPE) {
            let recipe = read_recipe(&run.content)?;
            ensure!(
                recipe.platform == Platform::Windows,
                "the program of {} is not for Windows",
                recipe.id
            );
            Origin::Recipe(Box::new(FromRecipe {
                recipe,
                installed: Installed::open(&run.content_dir, &[SETUP, "files"])?,
                settings: run.settings.values(),
            }))
        } else {
            ensure!(
                run.content.starts_with(&run.content_dir),
                "{} is not in {}",
                run.content.display(),
                run.content_dir.display()
            );
            check_program(&run.content)?;
            match run.installed {
                true => Origin::Installer,
                false => Origin::Files,
            }
        };
        Ok(Title {
            path: run.content.clone(),
            directory: run.content_dir.clone(),
            origin,
        })
    }

    pub fn is_from_installer(&self) -> bool {
        matches!(self.origin, Origin::Installer)
    }

    /// Whether its programs have the console's network.
    pub fn has_network(&self) -> bool {
        matches!(&self.origin, Origin::Recipe(from) if from.recipe.network)
    }

    /// The layers it writes for its player.
    pub fn player_layers(&self) -> &'static [&'static str] {
        match self.origin {
            Origin::Files | Origin::Installer => PLAYER_LAYERS,
            Origin::Recipe(_) => RECIPE_PLAYER_LAYERS,
        }
    }

    pub fn content(&self) -> Content<'_> {
        match &self.origin {
            Origin::Files => Content::Files(&self.directory),
            Origin::Installer => Content::Setup(&self.directory),
            Origin::Recipe(from) => Content::Recipe(&self.directory, &from.installed),
        }
    }

    /// What runs beside it, if something does.
    pub fn companion(&self) -> Option<bathynomos_recipe::Command> {
        match &self.origin {
            Origin::Files | Origin::Installer => None,
            Origin::Recipe(from) => from
                .recipe
                .companion(from.installed.given(), &from.settings),
        }
    }

    /// The process that starts it in the environment `data`, in the directory of
    /// its program, once the layers are there.
    pub fn start(&self, proton: &Proton, data: &Path) -> anyhow::Result<Command> {
        let mut process = proton.run(data);
        let program = match &self.origin {
            Origin::Files | Origin::Installer => {
                let program = self.content().seen(&self.path);
                process.arg(&program);
                program
            }
            Origin::Recipe(from) => {
                let start = from.recipe.start(from.installed.given(), &from.settings);
                let program = start
                    .arguments
                    .first()
                    .context("the recipe starts nothing")?;
                check_program(Path::new(program))?;
                process.args(&start.arguments).envs(&start.environment);
                PathBuf::from(program)
            }
        };
        process.current_dir(program.parent().context("the program has no directory")?);
        Ok(process)
    }
}

/// The file `path` is a Windows program, or a shortcut to one.
fn check_program(path: &Path) -> anyhow::Result<()> {
    let read = || {
        let mut start = Vec::new();
        File::open(path)?
            .take(SHORTCUT.len() as u64)
            .read_to_end(&mut start)?;
        std::io::Result::Ok(start)
    };
    let start = read().with_context(|| format!("cannot read {}", path.display()))?;
    ensure!(
        start.starts_with(PROGRAM) || start == SHORTCUT,
        "{} is neither a Windows program nor a shortcut",
        path.display()
    );
    Ok(())
}
