//! The console of the disc in a CHD file, the format of MAME. A damaged file can make the
//! crate that reads it panic or take all memory, so a process of its own reads it, the
//! program `bathynomos-disc`, whose crash is the answer that the file is damaged
//! ([ADR 0018](../../../docs/adr/0018-game-library.md)).

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use bathynomos_confined::{Reader, confine, standard_input};
use chd::Chd;
use chd::header::Header;
use chd::map::{CompressionTypeLegacy, CompressionTypeV5, MapEntry};
use chd::metadata::{KnownMetadata, Metadata, MetadataTag as _};
use tracing::error;

use crate::disc::{Console, HEADED_SECTOR, RAW_SECTOR, SECTOR, data, identify};
use crate::interrupt::Interrupt;
use crate::package::{self, PackageError};

/// The program, where the image installs it.
pub const DISC_READER: &str = "/usr/bin/bathynomos-disc";

/// The argument it is started with, by which a program that does more than read discs knows
/// what is asked of it.
pub const READ_DISC: &str = "read-disc";

/// The most memory it takes, in bytes. The map of the largest disc has 25 MB.
const MEMORY: u64 = 256 << 20;

/// The most processor time it takes, in seconds. A disc takes a few hundredths of one.
const WORK: u64 = 10;

/// What it exits with when the file is not one it reads, and when the drive failed. Any
/// other end but a success is that of a damaged file.
const NOT_RECOGNISED: u8 = 3;
const UNREADABLE: u8 = 4;

/// What describes a track, of a CD or of a GD-ROM.
const TRACKS: [KnownMetadata; 4] = [
    KnownMetadata::CdRomTrack,
    KnownMetadata::CdRomTrack2,
    KnownMetadata::GdRomOld,
    KnownMetadata::GdRomTrack,
];

/// How long it may take in all, for a slow drive, after which the file counts as damaged: one
/// that waits takes no processor time.
const DEADLINE: Duration = Duration::from_secs(120);

/// The most it writes, in bytes: the name of a console and a region.
const ANSWER: u64 = 64;

/// The program that reads CHD files, stopped when `interrupt` is set.
#[derive(Clone, Copy)]
pub struct DiscReader<'a> {
    pub program: &'a Path,
    pub interrupt: &'a Interrupt,
}

impl DiscReader<'_> {
    /// The console of the disc in the file at `path`. A program that cannot run, or that is
    /// stopped, has not read the file.
    pub fn console(self, path: &Path) -> Result<Option<Console>, PackageError> {
        let file = File::open(path).map_err(package::from_io)?;
        let reader = Reader {
            program: self.program,
            task: READ_DISC,
            most: ANSWER,
            deadline: DEADLINE,
        };
        let is_stopped = |time| self.interrupt.wait(time).is_some();
        let ended = reader.read(file, is_stopped).map_err(|error| {
            error!(program = %self.program.display(), %error, "cannot run the reader of discs");
            PackageError::Unreadable
        })?;
        if ended.status.success() {
            return Ok(str::from_utf8(&ended.written).ok().and_then(parse));
        }
        Err(match ended.status.code().map(u8::try_from) {
            Some(Ok(NOT_RECOGNISED)) => PackageError::NotRecognised,
            Some(Ok(UNREADABLE)) => PackageError::Unreadable,
            _ if ended.was_killed() || self.interrupt.get().is_some() => PackageError::Unreadable,
            _ => PackageError::Damaged,
        })
    }
}

/// The console that the program wrote.
fn parse(written: &str) -> Option<Console> {
    let mut words = written.split(' ');
    Some(Console {
        system: words.next()?.parse().ok()?,
        region: words.next().and_then(|region| region.parse().ok()),
    })
}

/// The program `bathynomos-disc`: writes the console of the disc in the CHD file that is its
/// standard input, with its region when the disc gives one, or nothing for a disc of none
/// known. It confines the whole process, so another program that is started with
/// [`READ_DISC`] calls it before anything else.
pub fn read_disc() -> ExitCode {
    if let Err(error) = confine(MEMORY, WORK) {
        eprintln!("the reader of discs cannot be confined, so it reads nothing: {error}");
        return UNREADABLE.into();
    }
    match tell() {
        Ok(console) => {
            if let Some(Console { system, region }) = console {
                print!("{system}");
                if let Some(region) = region {
                    print!(" {region}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(
            PackageError::NotRecognised
            | PackageError::NeedsNewerBathynomos
            | PackageError::Encrypted,
        ) => NOT_RECOGNISED.into(),
        Err(PackageError::Unreadable) => UNREADABLE.into(),
        Err(PackageError::Damaged) => ExitCode::FAILURE,
    }
}

fn tell() -> Result<Option<Console>, PackageError> {
    let file = standard_input().map_err(package::from_io)?;
    let Some((mut chd, tracks)) = DiscChd::open(file)? else {
        return Ok(None);
    };
    for track in tracks {
        if let Some(console) = identify(&mut |number| chd.sector(&track, number))? {
            return Ok(Some(console));
        }
    }
    Ok(None)
}

/// A CD or a DVD in a CHD file.
struct DiscChd {
    chd: Chd<Watched>,
    failure: Failure,
    /// The bytes a sector takes in the file.
    unit: usize,
}

/// A track of data.
#[derive(PartialEq, Eq, Debug)]
struct Track {
    /// The bytes of the disc in each of its sectors.
    sector_size: usize,
    /// The sectors stored before its own.
    before: u64,
}

impl DiscChd {
    /// The disc and its tracks of data.
    fn open(file: File) -> Result<Option<(Self, Vec<Track>)>, PackageError> {
        let failure = Failure::default();
        let mut file = Watched {
            file: BufReader::new(file),
            failure: failure.clone(),
        };
        let header = Header::try_read_header(&mut file).map_err(|error| failure.reason(&error))?;
        if header.has_parent() {
            return Ok(None);
        }
        let mut chd = Chd::open(file, None).map_err(|error| failure.reason(&error))?;
        let entries: Vec<Metadata> = chd
            .metadata_refs()
            .try_into()
            .map_err(|error| failure.reason(&error))?;
        let described: Vec<_> = entries
            .iter()
            .filter(|entry| TRACKS.iter().any(|tag| tag.metatag() == entry.metatag))
            .map(|entry| String::from_utf8_lossy(&entry.value))
            .collect();
        let is_dvd = |entry: &Metadata| entry.metatag.to_be_bytes() == *b"DVD ";
        let mut tracks = if described.is_empty() && entries.iter().any(is_dvd) {
            vec![Track {
                sector_size: SECTOR,
                before: 0,
            }]
        } else {
            tracks_of_data(described.iter().map(AsRef::as_ref))
        };
        let unit = header.unit_bytes() as usize;
        tracks.retain(|track| track.sector_size <= unit);
        let disc = Self { chd, failure, unit };
        Ok(Some((disc, tracks)))
    }

    fn sector(&mut self, track: &Track, number: u32) -> Result<Option<Vec<u8>>, PackageError> {
        let hunk_size = u64::from(self.chd.header().hunk_size());
        let offset = (track.before + u64::from(number)) * self.unit as u64;
        let hunk = u32::try_from(offset / hunk_size).unwrap_or(u32::MAX);
        if hunk >= self.chd.header().hunk_count() {
            return Ok(None);
        }
        let hunk = self.stored(hunk)?;
        let mut bytes = self.chd.get_hunksized_buffer();
        let size = self
            .chd
            .hunk(hunk)
            .and_then(|mut hunk| hunk.read_hunk_in(&mut Vec::new(), &mut bytes))
            .map_err(|error| self.failure.reason(&error))?;
        if size < bytes.len() {
            return Err(PackageError::Damaged);
        }
        let start = (offset % hunk_size) as usize;
        Ok(bytes.get(start..start + track.sector_size).and_then(data))
    }

    /// The hunk that holds the bytes of `hunk`, which may be the same as an earlier one's.
    fn stored(&self, mut hunk: u32) -> Result<u32, PackageError> {
        loop {
            let same = match self.chd.map().get_entry(hunk as usize) {
                Some(MapEntry::V5Compressed(entry)) => {
                    let same = matches!(entry.hunk_type(), Ok(CompressionTypeV5::CompressionSelf));
                    same.then(|| entry.block_offset())
                }
                Some(MapEntry::LegacyEntry(entry)) => {
                    let same = matches!(entry.hunk_type(), Ok(CompressionTypeLegacy::SelfHunk));
                    same.then(|| entry.block_offset())
                }
                _ => None,
            };
            let Some(same) = same else {
                return Ok(hunk);
            };
            hunk = u32::try_from(same)
                .ok()
                .filter(|&same| same < hunk)
                .ok_or(PackageError::Damaged)?;
        }
    }
}

/// The tracks of data among those of a disc, from the descriptions of all in order: each gives
/// the type of its sectors and how many the file has for it, those before its start included
/// when their own type starts with `V`. A track is followed by as many as
/// make it a multiple of four.
fn tracks_of_data<'a>(descriptions: impl Iterator<Item = &'a str>) -> Vec<Track> {
    const PADDING: u64 = 4;
    let mut tracks = Vec::new();
    let mut before = 0_u64;
    for description in descriptions {
        let field = |name: &str| {
            description
                .trim_end_matches('\0')
                .split_whitespace()
                .find_map(|field| field.strip_prefix(name)?.strip_prefix(':'))
        };
        let number = |name| field(name).and_then(|number| number.parse::<u32>().ok());
        let sector_size = match field("TYPE") {
            Some("MODE1" | "MODE2_FORM1") => Some(SECTOR),
            Some("MODE1_RAW" | "MODE2_RAW") => Some(RAW_SECTOR),
            Some("MODE2" | "MODE2_FORM_MIX") => Some(HEADED_SECTOR),
            _ => None,
        };
        let gap = match field("PGTYPE") {
            Some(kind) if kind.starts_with('V') => number("PREGAP"),
            _ => Some(0),
        };
        if let (Some(sector_size), Some(gap)) = (sector_size, gap) {
            tracks.push(Track {
                sector_size,
                before: before + u64::from(gap),
            });
        }
        let Some(frames) = number("FRAMES") else {
            break;
        };
        before += u64::from(frames).next_multiple_of(PADDING);
    }
    tracks
}

/// Whether the drive failed, which the errors of the decoder do not tell from a damaged
/// file.
#[derive(Clone, Default)]
struct Failure(Rc<Cell<bool>>);

impl Failure {
    fn reason(&self, error: &chd::Error) -> PackageError {
        match error {
            _ if self.0.get() => PackageError::Unreadable,
            chd::Error::UnsupportedVersion => PackageError::NotRecognised,
            _ => PackageError::Damaged,
        }
    }
}

/// Fills what it is given to read into as far as the file goes, since the decoder takes a
/// short read for the end of the file.
struct Watched {
    file: BufReader<File>,
    failure: Failure,
}

impl Read for Watched {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut read = 0;
        while read < buffer.len() {
            match self.file.read(&mut buffer[read..]) {
                Ok(0) => break,
                Ok(more) => read += more,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    self.failure.0.set(true);
                    return Err(error);
                }
            }
        }
        Ok(read)
    }
}

impl Seek for Watched {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_of_data_comes_after_those_before_it_and_what_pads_them() {
        let track = |sector_size, before| Track {
            sector_size,
            before,
        };
        for (descriptions, tracks) in [
            (
                &[
                    "TRACK:1 TYPE:MODE1_RAW SUBTYPE:NONE FRAMES:5 PAD:0 PREGAP:0 PGTYPE:MODE1",
                    "TRACK:2 TYPE:AUDIO SUBTYPE:NONE FRAMES:4 PAD:9 PREGAP:0 PGTYPE:MODE1",
                    "TRACK:3 TYPE:MODE1 SUBTYPE:NONE FRAMES:9 PAD:0 PREGAP:3 PGTYPE:VMODE1\0",
                ][..],
                vec![track(RAW_SECTOR, 0), track(SECTOR, 15)],
            ),
            (&["TYPE:MODE2", "TYPE:MODE2"], vec![track(HEADED_SECTOR, 0)]),
            (&["TYPE:MODE1 FRAMES:1 PREGAP:-1 PGTYPE:VMODE1"], vec![]),
            (&["TYPE:MODE9 FRAMES:1"], vec![]),
        ] {
            let found = tracks_of_data(descriptions.iter().copied());
            assert_eq!(found, tracks, "{descriptions:?}");
        }
    }

    #[test]
    fn a_program_that_cannot_run_has_not_read_the_file() -> io::Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let reader = DiscReader {
            program: Path::new("/nowhere"),
            interrupt: &Interrupt::new(),
        };
        assert_eq!(reader.console(file.path()), Err(PackageError::Unreadable));
        Ok(())
    }

    #[test]
    fn a_disc_that_nobody_waits_for_is_not_damaged() -> io::Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let interrupt = Interrupt::new();
        interrupt.stop();
        let reader = DiscReader {
            program: Path::new("yes"), // never ends
            interrupt: &interrupt,
        };
        assert_eq!(reader.console(file.path()), Err(PackageError::Unreadable));
        Ok(())
    }
}
