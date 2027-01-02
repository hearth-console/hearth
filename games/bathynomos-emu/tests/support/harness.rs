//! How `bathynomos-emu` is started on a [`Session`].

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub use bathynomos_test_engine::harness::*;

/// What `bathynomos-emu` is started with, as an engine manifest would: the core,
/// the system, the game file and the options.
pub struct Launch<'a> {
    pub core: &'a Path,
    pub system: &'a str,
    /// The game file's name; its extension tells a core what the file is.
    pub file_name: &'a str,
    pub content: &'a [u8],
    /// Command line arguments between the fixed ones and the game file.
    pub options: &'a [&'a str],
    /// The unit's `CACHE_DIRECTORY`, if it has one.
    pub cache: Option<&'a Path>,
    /// The unit's `CONSOLE_SAVES`, for an engine whose games read the saves of each other.
    pub console_saves: Option<&'a Path>,
}

pub trait GameHost {
    /// A fresh save directory, kept across launches of a scenario.
    fn save_dir(&self) -> anyhow::Result<PathBuf>;

    /// Starts the game host as its unit would.
    fn start_game(&self, launch: &Launch<'_>) -> anyhow::Result<Game> {
        self.start_game_with(launch, &[])
    }

    /// Starts the game host on a game of several files: `companions`, by
    /// name, are put beside the game file, which refers to them.
    fn start_game_with(
        &self,
        launch: &Launch<'_>,
        companions: &[(&str, &[u8])],
    ) -> anyhow::Result<Game>;
}

impl GameHost for Session {
    fn save_dir(&self) -> anyhow::Result<PathBuf> {
        let dir = self.dir().join("saves");
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn start_game_with(
        &self,
        launch: &Launch<'_>,
        companions: &[(&str, &[u8])],
    ) -> anyhow::Result<Game> {
        self.start_engine("bathynomos-emu", |unit| {
            let game = unit.join(launch.file_name);
            fs::write(&game, launch.content)?;
            for (name, content) in companions {
                fs::write(unit.join(name), content)?;
            }
            let mut command = Command::new(env!("CARGO_BIN_EXE_bathynomos-emu"));
            command
                .arg("--core")
                .arg(launch.core)
                .args(["--system", launch.system, "--save-dir"])
                .arg(self.save_dir()?)
                .args(launch.options)
                .arg(&game)
                .env("BATHYNOMOS_GAME", launch.file_name)
                .env_remove("CACHE_DIRECTORY")
                .env_remove("CONSOLE_SAVES")
                .envs(launch.cache.map(|cache| ("CACHE_DIRECTORY", cache)))
                .envs(launch.console_saves.map(|saves| ("CONSOLE_SAVES", saves)));
            Ok(command)
        })
    }
}
