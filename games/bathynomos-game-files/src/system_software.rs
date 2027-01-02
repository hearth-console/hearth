//! The system software of the consoles that start no game without it, which the player copies
//! from their own console
//! ([ADR 0084](../../../docs/adr/0084-the-system-software-of-the-players-console.md)).
//!
//! It is recognised by its structure, on a drive or in a ZIP archive, whatever its name.

use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use bathynomos_id::SystemId;

use crate::cover::ArtFormat;
use crate::files::Found;
use crate::format::{self, GameTypes, PACKAGE_EXTENSION, ZIP_EXTENSION};
use crate::interrupt::Interrupt;
use crate::package::{self, Archive, PackageError};
use crate::region::Region;
use crate::scan::FileName;

/// The consoles whose system software is recognised.
pub const SYSTEMS: [SystemId; 1] = [SystemId::Ps2];

/// The sizes of the memory of a PlayStation 2 that holds it, in bytes.
const SIZES: RangeInclusive<u64> = 4 << 20..=8 << 20;

/// How much of its start holds what tells it, in bytes.
const START: u64 = 512 << 10;

/// Most entries of one archive that are read for it. Each may have to be unpacked as far as
/// [`START`].
const ARCHIVE_READ_LIMIT: usize = 1_000;

/// Extensions of pictures, sounds and films, which are not opened.
const MEDIA: &[&str] = &[
    "aac", "avi", "bmp", "flac", "gif", "jpeg", "jpg", "m4a", "m4v", "mkv", "mov", "mp3", "mp4",
    "mpeg", "mpg", "ogg", "opus", "png", "tif", "tiff", "wav", "webm", "webp", "wma", "wmv",
];

/// A file that holds system software.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SoftwareFile {
    /// The file, or the archive that has it.
    pub path: PathBuf,
    /// Its name in the archive.
    entry: Option<String>,
    pub found: Found,
    pub software: Software,
}

impl SoftwareFile {
    /// Its name on the drive.
    pub fn file_name(&self) -> FileName {
        FileName {
            file: self
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            entry: self
                .entry
                .as_deref()
                .map(|name| format::base_name(name).to_owned()),
        }
    }
}

/// What system software says of itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Software {
    pub system: SystemId,
    pub region: Region,
    /// Its version and its date, whose order is that of their text.
    pub version: String,
}

/// Whether games of `types` may need system software that is recognised.
pub(crate) fn is_looked_for(types: &GameTypes) -> bool {
    SYSTEMS.iter().any(|&system| types.include(system))
}

/// Whether a file of this name may hold it.
fn may_be_named(name: &str) -> bool {
    format::file_type(name).is_none()
        && ArtFormat::of_name(name).is_none()
        && format::extension_of(name).is_none_or(|extension| {
            !MEDIA.contains(&extension.as_str())
                && ![PACKAGE_EXTENSION, ZIP_EXTENSION].contains(&extension.as_str())
        })
}

/// The system software in the file `name` at `path`, if that is what it holds.
pub fn in_file(name: &str, path: &Path) -> Result<Option<SoftwareFile>, PackageError> {
    if !may_be_named(name) {
        return Ok(None);
    }
    let found = Found::on_drive(
        path.to_owned(),
        &fs::metadata(path).map_err(package::from_io)?,
    );
    copy_of(path, None, found, None)
}

/// The system software that the archive at `path` holds, and whether the drive gave all that
/// was read of it.
pub fn in_archive(
    path: &Path,
    archive: &mut Archive,
    interrupt: &Interrupt,
) -> (Vec<SoftwareFile>, bool) {
    let mut copies = Vec::new();
    let mut read = true;
    let entries: Vec<_> = (0..archive.len())
        .filter_map(|index| Some((index, archive.name_for_index(index)?.ok()?.into_owned())))
        .filter(|(_, name)| {
            !name.split(['/', '\\']).any(format::is_system_entry) && may_be_named(name)
        })
        .collect();
    let mut examined = 0;
    for (index, name) in entries {
        if interrupt.get().is_some() || examined == ARCHIVE_READ_LIMIT {
            break;
        }
        // An entry that cannot be read is no game either, and is passed over as one.
        let copy = package::found(archive, index).and_then(|found| {
            examined += usize::from(SIZES.contains(&found.size));
            copy_of(path, Some(name), found, Some(archive))
        });
        match copy {
            Ok(copy) => copies.extend(copy),
            Err(error) => read &= error != PackageError::Unreadable,
        }
    }
    (copies, read)
}

fn copy_of(
    path: &Path,
    entry: Option<String>,
    found: Found,
    archive: Option<&mut Archive>,
) -> Result<Option<SoftwareFile>, PackageError> {
    if !SIZES.contains(&found.size) {
        return Ok(None);
    }
    let start = found.at.read(path, archive, START)?;
    Ok(identify_playstation_2(&start).map(|software| SoftwareFile {
        path: path.to_owned(),
        entry,
        found,
        software,
    }))
}

/// What the system software of a PlayStation 2 that begins with `start` says of itself. It is
/// a run of files, each aligned to 16 bytes; the second is the table of all, whose entries have
/// a name, the size of what is said elsewhere of the file, and its own size.
fn identify_playstation_2(start: &[u8]) -> Option<Software> {
    const ALIGNMENT: usize = 16;
    let (blocks, _) = start.as_chunks::<ALIGNMENT>();
    let entry = |block: &[u8; ALIGNMENT]| {
        let name = block[..10].split(|&byte| byte == 0).next()?;
        let size = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
        let size = usize::try_from(size).ok()?;
        (!name.is_empty()).then(|| (name.to_vec(), size))
    };
    let blocks_of = |size: usize| size.div_ceil(ALIGNMENT);
    let table = blocks.windows(2).enumerate().position(|(at, first)| {
        entry(&first[0]).is_some_and(|(name, size)| name == b"RESET" && blocks_of(size) == at)
            && entry(&first[1]).is_some_and(|(name, _)| name == b"ROMDIR")
    })?;
    let mut at = 0;
    for (name, size) in blocks[table..].iter().map_while(entry) {
        if name == b"ROMVER" {
            return version(start.get(at * ALIGNMENT..)?.get(..size)?);
        }
        at += blocks_of(size);
    }
    None
}

/// Reads "VVVVRTYYYYMMDD": the version, the region, the type of the console, and the date.
fn version(text: &[u8]) -> Option<Software> {
    let (version, rest) = text.split_first_chunk::<4>()?;
    let (&[region, kind], rest) = rest.split_first_chunk::<2>()?;
    let (date, _) = rest.split_first_chunk::<8>()?;
    let is_number = |text: &[u8]| text.iter().all(u8::is_ascii_digit);
    if !is_number(version) || !is_number(date) || !kind.is_ascii_uppercase() {
        return None;
    }
    Some(Software {
        system: SystemId::Ps2,
        region: Region::of_letter(region)?,
        version: [&version[..], date]
            .concat()
            .into_iter()
            .map(char::from)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of system software whose table comes after `reset` bytes.
    fn software(reset: usize, names: [&str; 2], version: &[u8]) -> Vec<u8> {
        let mut table = Vec::new();
        for (name, size) in [
            (names[0], reset),
            (names[1], 5 * 16),
            ("EXTINFO", 3),
            ("ROMVER", version.len()),
        ] {
            let mut entry = name.as_bytes().to_vec();
            entry.resize(12, 0);
            entry.extend((size as u32).to_le_bytes());
            table.extend(entry);
        }
        table.resize(5 * 16, 0);
        let mut start = vec![0; reset.next_multiple_of(16)];
        start.extend(table);
        start.extend([1; 16]);
        start.extend(version);
        start
    }

    #[test]
    fn it_is_known_by_its_table_and_its_version() {
        let names = ["RESET", "ROMDIR"];
        let known = |start: &[u8]| {
            identify_playstation_2(start).map(|it| (it.region.to_string(), it.version))
        };
        for reset in [0x2700, 0x2701] {
            assert_eq!(
                known(&software(reset, names, b"0160EC20020319\n")),
                Some(("E".into(), "016020020319".into()))
            );
        }
        for other in [
            software(0x2700, ["RESET", "OTHER"], b"0160EC20020319\n"),
            software(0x2700, ["RESE", "ROMDIR"], b"0160EC20020319\n"),
            software(0x2700, names, b"0160eC20020319\n"),
            software(0x2700, names, b"01x0EC20020319\n"),
            software(0x2700, names, b"0160EC2002031"),
            // A table that is not where it says.
            [vec![0; 16], software(0x2700, names, b"0160EC20020319\n")].concat(),
            software(0x2700, names, b"0160EC20020319\n")[..0x2700 + 6 * 16].to_vec(),
            Vec::new(),
        ] {
            assert_eq!(known(&other), None);
        }
    }

    #[test]
    fn a_file_of_another_kind_is_not_opened() {
        for name in ["a.bin", "a.rom0", "a", "SCPH.BIN", ".a"] {
            assert!(may_be_named(name), "{name}");
        }
        for name in [
            "a.ISO",
            "a.zip",
            "a.bathynomos",
            "a.png",
            "a.Mp3",
            "a.mkv",
            "a.sfc",
        ] {
            assert!(!may_be_named(name), "{name}");
        }
    }
}
