//! The console a disc is for, told from what it holds.

use std::ffi::OsStr;
use std::fs;
use std::io::Write as _;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use bathynomos_games::SystemId;
use bathynomos_library::{DriveContents, GameTypes, Interrupt, Library, Place, Reason};
use bathynomos_test_playstation2::Game;
use flate2::Compression;
use flate2::write::DeflateEncoder;
use sha1::{Digest as _, Sha1};

mod image;

use image::iso::{SECTORS, VOLUME};
use image::{
    GAMECUBE, Mark, RAW_SECTOR, SECTOR, TRACK, cd_chd, chd, dreamcast, iso, nintendo, playstation,
    raw, with_subchannels, zip,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn psp() -> Vec<u8> {
    iso("PSP GAME", None)
}

fn sheet(kind: &str, start: &str) -> Vec<u8> {
    format!("FILE \"disc.bin\" BINARY\n  TRACK 01 {kind}\n    INDEX 01 {start}\n").into_bytes()
}

/// Blocks of two sectors, all compressed but the first.
fn cso(image: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    const BLOCK: usize = 2 * SECTOR;
    let mut padded = image.to_vec();
    padded.resize(image.len().next_multiple_of(BLOCK), 0);
    let blocks = padded.len() / BLOCK;
    let mut header = b"CISO\x18\0\0\0".to_vec();
    header.extend((padded.len() as u64).to_le_bytes());
    header.extend((BLOCK as u32).to_le_bytes());
    header.extend([1, 0, 0, 0]);
    let mut body = Vec::new();
    let start = header.len() + 4 * (blocks + 1);
    for (index, block) in padded.as_chunks::<BLOCK>().0.iter().enumerate() {
        let stored = if index == 0 { 1 << 31 } else { 0 };
        header.extend(((start + body.len()) as u32 | stored).to_le_bytes());
        if index == 0 {
            body.extend(block);
        } else {
            let mut encoder = DeflateEncoder::new(&mut body, Compression::default());
            encoder.write_all(block)?;
            encoder.finish()?;
        }
    }
    header.extend(((start + body.len()) as u32).to_le_bytes());
    header.extend(body);
    Ok(header)
}

fn open(data: &Path, catalog: &Path) -> bathynomos_library::Result<Library> {
    let disc_reader = Path::new(env!("CARGO_BIN_EXE_bathynomos-disc"));
    Library::open(data, catalog, disc_reader)
}

/// What the library finds on a drive that holds `files`, on a console that plays the games
/// of `systems`, and the systems of the games it then imports.
fn found(
    files: &[(&str, &[u8])],
    systems: &[SystemId],
) -> Result<(DriveContents, Vec<SystemId>), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let [drive, data, catalog] = ["drive", "data", "catalog"].map(|name| dir.path().join(name));
    for dir in [&drive, &data, &catalog] {
        fs::create_dir(dir)?;
    }
    for (name, bytes) in files {
        fs::write(drive.join(name), bytes)?;
    }
    let library = open(&data, &catalog)?;
    let contents = library
        .scan(
            &[drive],
            &GameTypes::known(systems),
            &Interrupt::new(),
            |_| {},
        )?
        .ok_or("interrupted")?;
    let report = library.import(&contents.games, Place::Console, &Interrupt::new(), |_| {});
    assert_eq!(report.not_imported.len(), 0);
    let games = library.games()?.iter().map(|game| game.system).collect();
    Ok((contents, games))
}

const WII: Mark = (0x18, [0x5D, 0x1C, 0x9E, 0xA3]);

/// The consoles whose games are on discs.
const ALL: &[SystemId] = &[
    SystemId::Ps1,
    SystemId::Ps2,
    SystemId::Psp,
    SystemId::Gc,
    SystemId::Wii,
    SystemId::Dc,
];

#[track_caller]
fn assert_system(files: &[(&str, &[u8])], system: Option<SystemId>) -> TestResult {
    let names: Vec<_> = files.iter().map(|(name, _)| name).collect();
    let (contents, games) = found(files, ALL)?;
    assert_eq!(games, Vec::from_iter(system), "{names:?}");
    let refused: Vec<_> = contents.refused.iter().map(|one| one.reason).collect();
    let expected = match system {
        Some(_) => vec![],
        None => vec![Reason::NotRecognised],
    };
    assert_eq!(refused, expected, "{names:?}");
    Ok(())
}

#[test]
fn the_disc_of_a_sheet_is_told_in_every_size_of_sector() -> TestResult {
    let playstation = playstation();
    let raw = raw(&playstation, 2);
    let short: Vec<u8> = raw
        .as_chunks::<RAW_SECTOR>()
        .0
        .iter()
        .flat_map(|sector| &sector[16..])
        .copied()
        .collect();
    let late = [vec![0; 2 * RAW_SECTOR], raw.clone()].concat();
    for (kind, start, track) in [
        ("MODE2/2352", "00:00:00", &raw),
        ("MODE2/2352", "00:00:02", &late),
        ("MODE1/2352", "00:00:00", &self::raw(&playstation, 1)),
        ("MODE1/2048", "00:00:00", &playstation),
        ("MODE2/2336", "00:00:00", &short),
    ] {
        let files: [(&str, &[u8]); 2] = [("disc.cue", &sheet(kind, start)), ("disc.bin", track)];
        assert_system(&files, Some(SystemId::Ps1))?;
    }
    Ok(())
}

#[test]
fn a_disc_of_another_console_is_refused() -> TestResult {
    let bin = |image: Vec<u8>| raw(&image, 1);
    let sheet = sheet("MODE1/2352", "00:00:00");
    for track in [
        bin(iso("SEGA SEGASATURN", None)),
        bin(vec![0; SECTORS * SECTOR]),
        b"short".to_vec(),
    ] {
        assert_system(&[("disc.cue", &sheet), ("disc.bin", &track)], None)?;
    }
    assert_system(&[("disc.iso", &iso("PLAYSTATION", None))], None)?;
    assert_system(&[("disc.iso", b"")], None)?;
    assert_system(&[("disc.cso", b"")], None)?;
    assert_system(&[("disc.cso", &cso(&playstation())?)], None)?;
    let saturn = raw(&iso("SEGA SEGASATURN", None), 1);
    assert_system(&[("disc.chd", &cd_chd(&saturn, RAW_SECTOR, TRACK))], None)?;
    let music = TRACK.replace("MODE2_RAW", "AUDIO");
    assert_system(&[("disc.chd", &cd_chd(&saturn, RAW_SECTOR, &music))], None)
}

/// The first games have no file that names their program.
#[test]
fn an_early_playstation_disc_is_known() -> TestResult {
    let track = raw(&iso("PLAYSTATION", None), 2);
    let sheet = sheet("MODE2/2352", "00:00:00");
    assert_system(
        &[("disc.cue", &sheet), ("disc.bin", &track)],
        Some(SystemId::Ps1),
    )
}

#[test]
fn a_disc_of_the_playstation_2_is_known_in_every_kind_of_file() -> TestResult {
    let image = Game::new().disc();
    let track = raw(&image, 2);
    let frames = image.len() / SECTOR;
    let described = TRACK.replace("FRAMES:19", &format!("FRAMES:{frames}"));
    let cue = sheet("MODE2/2352", "00:00:00");
    let files: [&[(&str, &[u8])]; 6] = [
        &[("disc.iso", &image)],
        &[("disc.cso", &cso(&image)?)],
        &[("disc.cue", &cue), ("disc.bin", &track)],
        &[("cd.chd", &cd_chd(&track, RAW_SECTOR, &described))],
        &[("dvd.chd", &chd(&image, SECTOR, b"DVD ", &[""]))],
        &[("disc.zip", &zip(&[("disc.iso", &image)])?)],
    ];
    for files in files {
        assert_system(files, Some(SystemId::Ps2))?;
    }
    Ok(())
}

#[test]
fn a_psp_disc_is_known_as_it_is_and_compressed() -> TestResult {
    let image = psp();
    assert_system(&[("disc.iso", &image)], Some(SystemId::Psp))?;
    assert_system(&[("disc.cso", &cso(&image)?)], Some(SystemId::Psp))
}

#[test]
fn a_disc_of_the_gamecube_or_the_wii_is_known_in_every_kind_of_file() -> TestResult {
    let at = |start: &[u8], place: usize, disc: &[u8]| {
        let mut file = start.to_vec();
        file.resize(place, 0);
        [&file, disc].concat()
    };
    for (word, number, system) in [(GAMECUBE, 0, SystemId::Gc), (WII, 1, SystemId::Wii)] {
        let disc = nintendo(word, 0);
        let gcz = at(&[0x01, 0xC0, 0x0B, 0xB1, number], 0x40, &[]);
        let files: [(&str, &[u8]); 7] = [
            ("game.iso", &disc),
            ("game.GCM", &disc),
            ("game.ciso", &at(b"CISO", 0x8000, &disc)),
            ("game.wbfs", &wbfs(&disc)),
            ("game.wia", &at(b"WIA\x01", 0x58, &disc)),
            ("game.rvz", &at(b"RVZ\x01", 0x58, &disc)),
            ("game.gcz", &gcz),
        ];
        for file in files {
            assert_system(&[file], Some(system))?;
        }
    }
    Ok(())
}

#[test]
fn a_disc_of_the_dreamcast_is_known_in_every_kind_of_file() -> TestResult {
    let game = raw(&dreamcast(1), 1);
    let first = raw(&iso("", None), 1);
    let music = vec![0; 4 * RAW_SECTOR];
    let gdi = b"3\r\n1 0 4 2352 1.bin 0\r\n2 21 0 2352 2.raw 0\r\n\
        3 45000 4 2352 \"track 3.bin\" 0\r\n";
    let cue = b"REM SINGLE-DENSITY AREA\n\
        FILE 1.bin BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n\
        FILE 2.raw BINARY\n  TRACK 02 AUDIO\n    INDEX 01 00:00:01\n\
        REM HIGH-DENSITY AREA\n\
        FILE \"track 3.bin\" BINARY\n  TRACK 03 MODE1/2352\n    INDEX 01 00:00:00\n";
    let tracks: [(&str, &[u8]); 3] = [("1.bin", &first), ("2.raw", &music), ("track 3.bin", &game)];
    for sheet in [("disc.gdi", &gdi[..]), ("disc.cue", cue)] {
        let files = [&[sheet], &tracks[..]].concat();
        assert_system(&files, Some(SystemId::Dc))?;
        assert_system(&[("disc.zip", &zip(&files)?)], Some(SystemId::Dc))?;
    }

    let track = |number: u32, kind: &str, frames: usize| {
        format!(
            "TRACK:{number} TYPE:{kind} SUBTYPE:NONE FRAMES:{frames} PAD:0 PREGAP:0 \
             PGTYPE:MODE1 PGSUB:NONE POSTGAP:0"
        )
    };
    let size = SECTORS;
    let mut padded = first.clone();
    padded.resize(size.next_multiple_of(4) * RAW_SECTOR, 0);
    let file = chd(
        &with_subchannels(&[&padded[..], &music, &game].concat(), RAW_SECTOR),
        RAW_SECTOR + 96,
        b"CHGD",
        &[
            &track(1, "MODE1_RAW", size),
            &track(2, "AUDIO", 4),
            &track(3, "MODE1_RAW", size),
        ],
    );
    assert_system(&[("disc.chd", &file)], Some(SystemId::Dc))?;
    let cdi = [&game[..], &[0x06, 0, 0, 0x80], &[1, 0, 0, 0]].concat();
    assert_system(&[("disc.cdi", &cdi)], Some(SystemId::Dc))?;
    assert_system(
        &[("disc.zip", &zip(&[("disc.cdi", &cdi)])?)],
        Some(SystemId::Dc),
    )?;
    // Past what is unpacked of an archive, the end of the file is not looked at.
    let large = [vec![0; 16 << 20], cdi.clone()].concat();
    assert_system(
        &[("disc.zip", &zip(&[("disc.cdi", &large)])?)],
        Some(SystemId::Dc),
    )?;
    for damaged in [&cdi[..cdi.len() - 1], &cdi[..4], b"any"] {
        assert_system(&[("disc.cdi", damaged)], None)?;
    }
    // A place in its file that no file has.
    let far = format!(
        "3\n1 0 4 2352 3.bin 0\n2 21 0 2352 3.bin 0\n3 45000 4 2048 3.bin {}",
        u64::MAX
    );
    assert_system(&[("disc.gdi", far.as_bytes()), ("3.bin", &game)], None)
}

#[test]
fn a_gdi_sheet_without_a_disc_of_the_dreamcast_is_refused() -> TestResult {
    let sheet = b"3\n1 0 4 2048 3.bin 0\n2 9 0 2352 3.bin 0\n3 45000 4 2048 3.bin 0\n";
    assert_system(&[("disc.gdi", sheet), ("3.bin", &psp())], None)
}

/// A `.wbfs` file that holds the start of a disc.
fn wbfs(disc: &[u8]) -> Vec<u8> {
    let mut file = b"WBFS\0\0\0\x04\x09".to_vec();
    file.resize(0x200, 0);
    file.extend(disc);
    file.resize(0x800, 0);
    file
}

#[test]
fn a_wii_disc_cut_into_parts_needs_them_all() -> TestResult {
    let file = wbfs(&nintendo(WII, 0));
    let (first, rest) = file.split_at(0x400);
    let (second, third) = rest.split_at(0x200);
    let parts = [
        ("game.wbfs", first),
        ("GAME.WBF1", second),
        ("game.wbf2", third),
    ];
    assert_system(&parts, Some(SystemId::Wii))?;
    for lacking in [&parts[..2], &[parts[0], parts[2]]] {
        let (contents, games) = found(lacking, ALL)?;
        assert_eq!(games, []);
        assert_eq!(contents.refused.len(), 1);
        assert_eq!(contents.refused[0].reason, Reason::Damaged);
    }
    Ok(())
}

#[test]
fn a_file_that_holds_no_disc_of_the_gamecube_or_the_wii_is_refused() -> TestResult {
    let files: [(&str, &[u8]); 9] = [
        ("empty.rvz", b""),
        ("short.gcm", &nintendo(GAMECUBE, 0)[..0x1F]),
        ("other.gcm", &psp()),
        ("plain.rvz", &nintendo(WII, 0)),
        ("cut.wbfs", b"WBFS\0\0\0\0\x09"),
        (
            "endless.wbfs",
            &[b"WBFS\0\0\0\0\xFF", &[0; 0x20][..]].concat(),
        ),
        ("cut.ciso", &[&b"CISO"[..], &[0; 0x20]].concat()),
        (
            "triforce.gcz",
            &[&[0x01, 0xC0, 0x0B, 0xB1, 2][..], &[0; 0x20]].concat(),
        ),
        ("cut.gcz", &[0x01, 0xC0, 0x0B, 0xB1]),
    ];
    for file in files {
        assert_system(&[file], None)?;
    }
    Ok(())
}

#[test]
fn a_chd_file_is_for_the_console_of_its_disc() -> TestResult {
    let track = raw(&playstation(), 2);
    let file = cd_chd(&track, RAW_SECTOR, TRACK);
    assert_system(&[("disc.chd", &file)], Some(SystemId::Ps1))?;

    let gap = TRACK
        .replace("PREGAP:0", "PREGAP:3")
        .replace("PGTYPE:MODE1", "PGTYPE:VMODE2_RAW");
    let late = [vec![0; 3 * RAW_SECTOR], track].concat();
    let file = cd_chd(&late, RAW_SECTOR, &gap);
    assert_system(&[("disc.chd", &file)], Some(SystemId::Ps1))?;

    let data = TRACK.replace("MODE2_RAW", "MODE1");
    let file = cd_chd(&psp(), SECTOR, &data);
    assert_system(&[("disc.chd", &file)], Some(SystemId::Psp))?;
    let file = chd(&psp(), SECTOR, b"DVD ", &[""]);
    assert_system(&[("disc.chd", &file)], Some(SystemId::Psp))
}

/// A disc that `chdman` compressed with each codec, given alone: `createcd` for the sectors
/// of [`playstation`] in mode 2, `createdvd` for [`psp`]. Some of their hunks refer to an
/// earlier one.
const COMPRESSED: [(&str, &[u8], SystemId); 9] = [
    ("cdfl", include_bytes!("discs/cdfl.chd"), SystemId::Ps1),
    ("cdlz", include_bytes!("discs/cdlz.chd"), SystemId::Ps1),
    ("cdzl", include_bytes!("discs/cdzl.chd"), SystemId::Ps1),
    ("cdzs", include_bytes!("discs/cdzs.chd"), SystemId::Ps1),
    ("flac", include_bytes!("discs/flac.chd"), SystemId::Psp),
    ("huff", include_bytes!("discs/huff.chd"), SystemId::Psp),
    ("lzma", include_bytes!("discs/lzma.chd"), SystemId::Psp),
    ("zlib", include_bytes!("discs/zlib.chd"), SystemId::Psp),
    ("zstd", include_bytes!("discs/zstd.chd"), SystemId::Psp),
];

#[test]
fn a_chd_file_is_read_in_every_codec() -> TestResult {
    for (codec, file, system) in COMPRESSED {
        assert_system(&[(&format!("{codec}.chd"), file)], Some(system))?;
    }
    Ok(())
}

#[test]
fn a_damaged_chd_file_is_refused() -> TestResult {
    let whole = cd_chd(&raw(&playstation(), 2), RAW_SECTOR, TRACK);
    for size in [8, whole.len() / 2] {
        let file = whole[..size].to_vec();
        let (contents, games) = found(&[("disc.chd", &file)], ALL)?;
        assert!(games.is_empty());
        assert_eq!(contents.refused[0].reason, Reason::Damaged, "{size}");
    }
    Ok(())
}

/// Any byte of a file may be wrong, and may crash its reader: the library goes on.
#[test]
fn no_byte_of_a_chd_file_stops_the_library() -> TestResult {
    let plain = cd_chd(&raw(&playstation(), 2), RAW_SECTOR, TRACK);
    // The header, the map and the description, then every part of compressed files.
    let mut wrong: Vec<(&str, &[u8], usize)> = vec![("plain", &plain, 260)];
    wrong.extend(
        COMPRESSED
            .iter()
            .filter(|(codec, ..)| ["cdlz", "zstd"].contains(codec))
            .map(|(codec, file, _)| (*codec, *file, file.len())),
    );
    let mut files = Vec::new();
    for (name, whole, end) in wrong {
        for at in 8..end {
            for value in [0, 4, 0xFF] {
                let mut file = whole.to_vec();
                file[at] = value;
                files.push((format!("{name}-{at}-{value}.chd"), file));
            }
        }
    }
    let files: Vec<_> = files
        .iter()
        .map(|(name, file)| (name.as_str(), &file[..]))
        .collect();
    let (contents, _) = found(&files, ALL)?;
    assert_eq!(contents.games.len() + contents.refused.len(), files.len());
    Ok(())
}

#[test]
fn a_disc_is_known_in_an_archive_unless_it_is_a_chd_file() -> TestResult {
    let image = psp();
    for (name, bytes, system) in [
        ("disc.iso", &image, Some(SystemId::Psp)),
        ("disc.cso", &cso(&image)?, Some(SystemId::Psp)),
        ("disc.chd", &chd(&image, SECTOR, b"DVD ", &[""]), None),
    ] {
        assert_system(&[("a.zip", &zip(&[(name, bytes)])?)], system)?;
    }
    Ok(())
}

#[test]
fn a_package_holds_the_disc_of_its_system() -> TestResult {
    let package = |system: &str, name: &str, bytes: &[u8]| {
        let manifest =
            format!("format = 1\ntitle = \"Disc\"\nsystem = \"{system}\"\ngame = \"{name}\"\n");
        zip(&[("bathynomos.toml", manifest.as_bytes()), (name, bytes)])
    };
    let file = package("psp", "disc.iso", &psp())?;
    assert_system(&[("a.bathynomos", &file)], Some(SystemId::Psp))?;
    let file = package("psp", "disc.iso", &playstation())?;
    assert_system(&[("a.bathynomos", &file)], None)?;
    let file = package("ps1", "disc.chd", COMPRESSED[0].1)?;
    assert_system(&[("a.bathynomos", &file)], Some(SystemId::Ps1))
}

#[test]
fn discs_survive_a_lost_database() -> TestResult {
    let image = psp();
    let files = [
        ("a.iso", image.clone(), "psp"),
        ("b.cso", cso(&image)?, "psp"),
        ("c.chd", COMPRESSED[0].1.to_vec(), "ps1"),
    ];
    let dir = tempfile::tempdir()?;
    let [drive, data, catalog] = ["drive", "data", "catalog"].map(|name| dir.path().join(name));
    for dir in [&drive, &catalog] {
        fs::create_dir(dir)?;
    }
    for (name, bytes, system) in &files {
        fs::write(drive.join(name), bytes)?;
        let sha1: String = Sha1::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        writeln!(
            fs::File::options()
                .create(true)
                .append(true)
                .open(catalog.join(format!("{system}.dat")))?,
            "game (\n\tname \"{name}\"\n\trom ( name \"{name}\" size {} sha1 {sha1} )\n)",
            bytes.len()
        )?;
    }
    let library = open(&data, &catalog)?;
    let contents = library
        .scan(&[drive], &GameTypes::known(ALL), &Interrupt::new(), |_| {})?
        .ok_or("interrupted")?;
    library.import(&contents.games, Place::Console, &Interrupt::new(), |_| {});
    // Those added within one second have no order of their own.
    let games = |library: &Library| -> bathynomos_library::Result<Vec<_>> {
        let mut games = library.games()?;
        games.sort_by(|a, b| a.title.cmp(&b.title));
        Ok(games)
    };
    let imported = games(&library)?;
    assert_eq!(imported.len(), files.len());
    let mut dates = Vec::new();
    for game in &imported {
        dates.push(fs::metadata(&game.reachable_files()?.content)?.modified()?);
    }
    dates.dedup();
    assert_eq!(dates.len(), 1, "each file has the date of the import");
    drop(library);
    fs::remove_file(data.join("library/library.sqlite"))?;
    assert_eq!(games(&open(&data, &catalog)?)?, imported);
    Ok(())
}

#[test]
fn a_disc_is_known_whatever_its_file_is_called() -> TestResult {
    let dir = tempfile::tempdir()?;
    let [drive, data, catalog] = ["drive", "data", "catalog"].map(|name| dir.path().join(name));
    fs::create_dir(&drive)?;
    fs::write(drive.join(OsStr::from_bytes(b"\xE9t\xE9.iso")), psp())?;
    let contents = open(&data, &catalog)?
        .scan(&[drive], &GameTypes::known(ALL), &Interrupt::new(), |_| {})?
        .ok_or("interrupted")?;
    assert_eq!(contents.games.len(), 1);
    Ok(())
}

/// Some tools write the first index with one figure, or end the names of the volume
/// descriptor with zeros.
#[test]
fn a_disc_written_otherwise_is_known() -> TestResult {
    let mut image = playstation();
    image[VOLUME * SECTOR + 8..][..32]
        .copy_from_slice(b"PLAYSTATION\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
    let sheet = b"FILE \"disc.bin\" BINARY\n  TRACK 1 MODE2/2352\n    INDEX 1 00:00:00\n";
    assert_system(
        &[("disc.cue", sheet), ("disc.bin", &raw(&image, 2))],
        Some(SystemId::Ps1),
    )
}

/// Each may have to be unpacked far, so a small archive could take hours.
#[test]
fn an_archive_of_endless_discs_is_read_in_part() -> TestResult {
    let image = psp();
    let names: Vec<_> = (0..1_100).map(|n| format!("{n}.iso")).collect();
    let mut entries: Vec<_> = names.iter().map(|name| (&name[..], &image[..])).collect();
    entries.push(("last.sfc", b"game"));
    let file = zip(&entries)?;
    let (contents, _) = found(&[("a.zip", &file)], &[SystemId::Psp, SystemId::Snes])?;
    assert_eq!(contents.games.len(), 1_000 + 1);
    assert_eq!(contents.refused.len(), 1, "the archive, once");
    Ok(())
}

/// What it holds of the disc is only what differs from another file's.
#[test]
fn a_chd_file_that_needs_another_is_not_recognised() -> TestResult {
    const PARENT: usize = 104;
    let mut file = COMPRESSED[0].1.to_vec();
    file[PARENT..][..20].fill(1);
    assert_system(&[("disc.chd", &file)], None)
}

#[test]
fn a_disc_of_a_console_without_an_engine_is_passed_over() -> TestResult {
    let file = chd(&psp(), SECTOR, b"DVD ", &[""]);
    let (contents, _) = found(&[("disc.chd", &file)], &[SystemId::Ps1])?;
    assert!(contents.games.is_empty() && contents.refused.is_empty());
    Ok(())
}
