//! One wrong byte in a game of this console, as a failing disk leaves it: the file has the same
//! length and the same date.

use std::fs::{self, File};
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub struct Damage {
    path: PathBuf,
}

impl Damage {
    /// Changes the first byte of the file at `path`.
    pub fn make(path: PathBuf) -> Result<Self> {
        flip_first_byte(&path)?;
        Ok(Self { path })
    }

    /// Puts the byte back as it was.
    pub fn repair(self) -> Result<()> {
        flip_first_byte(&self.path)
    }
}

fn flip_first_byte(path: &Path) -> Result<()> {
    let flip = || {
        let modified = fs::metadata(path)?.modified()?;
        let file = File::options().read(true).write(true).open(path)?;
        let mut byte = [0];
        file.read_exact_at(&mut byte, 0)?;
        file.write_all_at(&[!byte[0]], 0)?;
        file.set_modified(modified)
    };
    flip().with_context(|| format!("changing a byte of {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_byte_changes_and_comes_back() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("game");
        fs::write(&path, [1, 2, 3])?;
        let modified = fs::metadata(&path)?.modified()?;
        let damage = Damage::make(path.clone())?;
        assert_eq!(fs::read(&path)?, [0xfe, 2, 3]);
        assert_eq!(fs::metadata(&path)?.modified()?, modified);
        damage.repair()?;
        assert_eq!(fs::read(&path)?, [1, 2, 3]);
        Ok(())
    }
}
