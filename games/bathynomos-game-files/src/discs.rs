//! Games on discs: one disc, or a set of several
//! ([ADR 0031](../../../docs/adr/0031-games-of-several-files.md)).
//!
//! A disc is a `.cue` or `.gdi` sheet with its tracks, an image in one file, or a `.wbfs` cut
//! into parts; a `.sbi` file of the same name comes with a disc of the PlayStation when there is
//! one. A set is a `.m3u` that lists its discs, or discs of one folder whose names differ only by
//! "(Disc 1)", "(Disc 2)". Either way the import writes the list the engine opens, so that it
//! always reads the same plain one.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use bathynomos_id::SystemId;

use crate::cue;
use crate::disc::{self, Console, Container, Image};
use crate::files::{self, At, Folder, Found, GameFile};
use crate::format::{self, System};
use crate::gdi;
use crate::package::PackageError;

/// The consoles that have games of several discs, whose engines change them.
pub const SYSTEMS: [SystemId; 4] = [SystemId::Ps1, SystemId::Ps2, SystemId::Gc, SystemId::Dc];

/// The extension of a list of discs.
pub const LIST_EXTENSION: &str = "m3u";

/// The name on the console of the list of a set that came without one.
const LIST_NAME: &str = "game.m3u";

/// Largest list read, in bytes.
const LIST_LIMIT: u64 = 64 * 1024;

/// Most discs a set has.
const DISC_LIMIT: usize = bathynomos_id::DISC_LIMIT as usize;

/// The console and the files of the disc whose image or sheet, `entry`, is at `path`: that
/// one first.
pub fn of_disc(
    image: Image,
    path: &str,
    entry: &Found,
    folder: &mut dyn Folder,
) -> Result<(Console, Vec<GameFile>), PackageError> {
    let mut files = match image {
        Image::Cue => cue::files(path, folder)?,
        Image::Gdi => gdi::files(path, folder)?,
        Image::Iso | Image::Cso | Image::Chd | Image::Cdi | Image::Nintendo(_) => vec![GameFile {
            path: path.to_owned(),
            found: entry.clone(),
            data: true,
        }],
    };
    let console = disc::console(image, entry, &files, folder)?
        .filter(|console| image.systems().contains(&console.system))
        .ok_or(PackageError::NotRecognised)?;
    if image == Image::Nintendo(Container::Wbfs) {
        files.extend(parts(path, entry, folder)?);
    }
    if console.system == SystemId::Ps1
        && let Some((name, _)) = path.rsplit_once('.')
    {
        // The engine looks for the lowercase extension.
        let path = format!("{name}.sbi");
        if let Some(found) = folder.find(&path)? {
            files.push(GameFile {
                path,
                found,
                data: false,
            });
        }
    }
    Ok((console, files))
}

/// The parts that follow the `.wbfs` file `entry`, at `path`: `.wbf1`, `.wbf2` and so on,
/// into which a disc is cut for a drive that holds no file of 4 GB. The first one tells the
/// size of the whole.
fn parts(
    path: &str,
    entry: &Found,
    folder: &mut dyn Folder,
) -> Result<Vec<GameFile>, PackageError> {
    let mut parts = Vec::new();
    for number in 1..=9 {
        // The engine looks for the name of the first with another last letter.
        let path = format!("{}{number}", &path[..path.len() - 1]);
        let Some(found) = folder.find(&path)? else {
            break;
        };
        parts.push(GameFile {
            path,
            found,
            data: true,
        });
    }
    // An archive can give its files any size.
    let size = parts
        .iter()
        .try_fold(entry.size, |sum, part| sum.checked_add(part.found.size));
    if size.is_none() || disc::size_of_wbfs(entry, folder)? != size {
        return Err(PackageError::Damaged);
    }
    Ok(parts)
}

/// The console and the files of the set that the list `name` gives.
pub fn of_list(
    name: &str,
    folder: &mut dyn Folder,
) -> Result<(Console, Vec<GameFile>), PackageError> {
    let (console, discs) = discs_of_list(name, folder)?;
    Ok((console, gather(name, discs)?))
}

/// The console and the files of each disc that the list `name` gives.
pub fn discs_of_list(
    name: &str,
    folder: &mut dyn Folder,
) -> Result<(Console, Vec<Vec<GameFile>>), PackageError> {
    let names = listed(name, folder)?;
    let distinct: HashSet<_> = names.iter().collect();
    if names.len() > DISC_LIMIT || distinct.len() < names.len() {
        return Err(PackageError::NotRecognised);
    }
    let mut discs = Vec::new();
    let mut console: Option<Console> = None;
    for disc in names {
        let Some(System::InDisc(image)) = format::file_type(&disc).map(|kind| kind.system) else {
            return Err(PackageError::NotRecognised);
        };
        let entry = files::locate(folder, &disc)?;
        let (of_disc, files) = of_disc(image, &disc, &entry, folder)?;
        if !SYSTEMS.contains(&of_disc.system)
            || console.get_or_insert(of_disc).system != of_disc.system
        {
            return Err(PackageError::NotRecognised);
        }
        discs.push(files);
    }
    let console = console.ok_or(PackageError::NotRecognised)?;
    Ok((console, discs))
}

/// The files of a set that came without a list, from those of each disc in order.
pub fn of_set(discs: Vec<Vec<GameFile>>) -> Result<Vec<GameFile>, PackageError> {
    gather(LIST_NAME, discs)
}

/// The list of the discs, to be written as `list`, then the files of each, those they share
/// once.
fn gather(list: &str, discs: Vec<Vec<GameFile>>) -> Result<Vec<GameFile>, PackageError> {
    if discs.is_empty() || discs.len() > DISC_LIMIT {
        return Err(PackageError::NotRecognised);
    }
    let text: String = discs
        .iter()
        .filter_map(|files| files.first())
        .map(|entry| format!("{}\n", entry.path))
        .collect();
    let mut files = vec![GameFile {
        path: list.to_owned(),
        found: Found {
            size: text.len() as u64,
            at: At::Written(text),
            version: 0,
        },
        data: false,
    }];
    let mut paths = HashSet::new();
    files.extend(
        discs
            .into_iter()
            .flatten()
            .filter(|file| paths.insert(file.path.clone())),
    );
    files::distinct(files)
}

/// Adds the discs that the list `name` gives to `claimed`: they are not games of their
/// own. False when it lists no disc, such as a list of music, which is no game either.
pub fn claim(name: &str, folder: &mut dyn Folder, claimed: &mut HashSet<At>) -> bool {
    // A list that cannot be read is refused with its reason once examined.
    let Ok(discs) = listed(name, folder) else {
        return true;
    };
    for disc in &discs {
        if let Ok(Some(found)) = folder.find(disc) {
            claimed.insert(found.at);
        }
    }
    !discs.is_empty()
}

/// The files that the list `name` gives, in its order, as far as the first beyond
/// [`DISC_LIMIT`]; none unless a disc is among them.
fn listed(name: &str, folder: &mut dyn Folder) -> Result<Vec<String>, PackageError> {
    let list = files::locate(folder, name)?;
    if list.size > LIST_LIMIT {
        return Ok(Vec::new());
    }
    let text = folder.read_at(&list, 0, LIST_LIMIT)?;
    let text = String::from_utf8_lossy(&text);
    let files: Vec<String> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .take(DISC_LIMIT + 1)
        .map(str::to_owned)
        .collect();
    let is_disc = |file: &String| {
        format::file_type(file).is_some_and(|kind| matches!(kind.system, System::InDisc(_)))
    };
    Ok(if files.iter().any(is_disc) {
        files
    } else {
        Vec::new()
    })
}

/// The numbers of the discs of a game whose engine opens `content`; none unless it is a
/// list, which the import wrote.
pub fn numbers(content: &Path) -> io::Result<Vec<u32>> {
    if content.extension().is_none_or(|it| it != LIST_EXTENSION) {
        return Ok(Vec::new());
    }
    let list = fs::read_to_string(content)?;
    let numbers: Option<Vec<u32>> = list
        .lines()
        .map(|disc| numbered(disc).map(|(_, number)| number))
        .collect();
    Ok(numbers
        .filter(|numbers| numbers.is_sorted_by(|a, b| a < b))
        .unwrap_or_else(|| (1..).zip(list.lines()).map(|(number, _)| number).collect()))
}

/// Discs of one folder whose names make them one game.
#[derive(PartialEq, Eq, Debug)]
pub struct Set {
    /// The name they share, lowercase, with their folder and extension.
    pub name: String,
    /// Which of the names given they are, in the order of the discs.
    pub discs: Vec<usize>,
}

/// The sets among the disc files `names`, whose folders are written with `/`.
pub fn sets(names: &[&str]) -> Vec<Set> {
    let mut sets: HashMap<String, Vec<(u32, usize)>> = HashMap::new();
    for (index, name) in names.iter().enumerate() {
        if let Some((shared, number)) = numbered(name) {
            sets.entry(shared).or_default().push((number, index));
        }
    }
    let mut sets: Vec<_> = sets
        .into_iter()
        .filter_map(|(name, mut discs)| {
            discs.sort_unstable();
            // Two discs of one number leave the order unknown.
            let ordered = discs.windows(2).all(|pair| pair[0].0 != pair[1].0);
            (discs.len() > 1 && ordered).then(|| Set {
                name,
                discs: discs.into_iter().map(|(_, index)| index).collect(),
            })
        })
        .collect();
    sets.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    sets
}

/// The name of a disc of a set, lowercase and without its "(Disc 1)", and its number.
fn numbered(name: &str) -> Option<(String, u32)> {
    let base = format::base_name(name);
    // Such a name would not be read back from the list.
    if base.starts_with(|c: char| c == '#' || c.is_whitespace()) {
        return None;
    }
    let folder = &name[..name.len() - base.len()];
    let base = base.to_lowercase();
    let (before, rest) = base.rsplit_once("(disc ")?;
    let (number, after) = rest.split_once(')')?;
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let shared = format!("{folder}{}{after}", before.trim_end());
    Some((shared, number.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disc in two parts, whose first one starts with these bytes.
    struct Cut<'a> {
        start: &'a [u8],
        second: u64,
    }

    impl Folder for Cut<'_> {
        fn find(&mut self, path: &str) -> Result<Option<Found>, PackageError> {
            Ok((path == "game.wbf1").then(|| entry(1, self.second)))
        }

        fn read_at(&mut self, _: &Found, at: u64, limit: u64) -> Result<Vec<u8>, PackageError> {
            let rest = self.start.get(at as usize..).unwrap_or_default();
            Ok(rest[..rest.len().min(limit as usize)].to_vec())
        }

        fn console_of_chd(&mut self, _: &Found) -> Result<Option<Console>, PackageError> {
            Ok(None)
        }
    }

    fn entry(index: usize, size: u64) -> Found {
        Found {
            at: At::Entry(index),
            size,
            version: 0,
        }
    }

    #[test]
    fn the_parts_of_a_disc_add_up_to_its_size() {
        let two_sectors = b"WBFS\0\0\0\x02\x09";
        for (sizes, whole) in [
            ([1000, 24], true),
            ([1000, 25], false),
            ([u64::MAX, 1025], false),
        ] {
            let mut folder = Cut {
                start: two_sectors,
                second: sizes[1],
            };
            let parts = parts("game.wbfs", &entry(0, sizes[0]), &mut folder);
            assert_eq!(parts.is_ok(), whole, "{sizes:?}");
        }
    }

    #[test]
    fn numbered_discs_of_a_folder_are_one_set() {
        let names = [
            "a/Game (USA) (Disc 2).cue",
            "a/Other (Disc 1).chd",
            "a/game (usa) (disc 1).CUE",
            "b/Game (USA) (Disc 3).cue",
            "a/Game (USA) (Disc 10).cue",
            "a/Game (USA) (Disc 1).chd",
        ];
        let set = Set {
            name: "a/game (usa).cue".into(),
            discs: vec![2, 0, 4],
        };
        assert_eq!(sets(&names), [set]);
    }

    #[test]
    fn discs_that_cannot_be_ordered_stay_apart() {
        for names in [
            ["G (Disc 1).cue", "G (Disc 01).cue"],
            ["G (Disc A).cue", "G (Disc B).cue"],
            ["G (Disc +1).cue", "G (Disc 2).cue"],
            ["G (Disc 1).cue", "G (Disc 2) (Rev 1).cue"],
            ["#G (Disc 1).cue", "#G (Disc 2).cue"],
        ] {
            assert_eq!(sets(&names), [], "{names:?}");
        }
    }

    #[test]
    fn discs_have_the_numbers_of_their_names() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let content = directory.path().join("game.m3u");
        for (list, expected) in [
            ("a/G (Disc 1).cue\na/G (Disc 3).cue\n", &[1, 3][..]),
            ("one.chd\ntwo.chd\nthree.chd\n", &[1, 2, 3]),
            ("G (Disc 1).chd\nbonus.chd\n", &[1, 2]),
            ("G (Disc 2).chd\nG (Disc 1).chd\n", &[1, 2]),
        ] {
            fs::write(&content, list)?;
            assert_eq!(numbers(&content)?, expected, "{list:?}");
        }
        assert!(numbers(&directory.path().join("game.chd"))?.is_empty());
        Ok(())
    }
}
