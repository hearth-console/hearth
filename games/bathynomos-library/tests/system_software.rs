//! The system software of a console: found on a drive, kept, chosen for a game and removed.

use std::fs;
use std::path::PathBuf;

use bathynomos_games::SystemId;
use bathynomos_library::{
    DriveContents, FileName, Game, GameTypes, ImportEnd, ImportReport, InstalledSoftware,
    Interrupt, Interruption, Library, Place, Reason, SystemSoftware,
};
use bathynomos_test_playstation2::{Game as TestGame, Region, system_software};
use tempfile::TempDir;

#[allow(dead_code, unused_imports, reason = "the tests of discs use the rest")]
mod image;

use image::{SECTOR, chd, iso, zip};

type Error = Box<dyn std::error::Error>;
type TestResult = Result<(), Error>;
/// The files of a drive, by their names.
type Files<'a> = &'a [(&'a str, &'a [u8])];

const SYSTEMS: [SystemId; 2] = [SystemId::Ps2, SystemId::Gba];

/// System software of `region`, of the version `version`, which has four figures.
fn software(region: char, version: &str) -> Result<Vec<u8>, Error> {
    const VERSION: &[u8] = b"0100PC20261225";
    let mut file = system_software();
    let at = file
        .windows(VERSION.len())
        .position(|text| text == VERSION)
        .ok_or("no version")?;
    file[at..][..4].copy_from_slice(version.as_bytes());
    file[at + 4] = u8::try_from(region)?;
    Ok(file)
}

struct Console {
    dir: TempDir,
    library: Library,
}

impl Console {
    /// A console, and a drive with `files`.
    fn with(files: Files<'_>) -> Result<Self, Error> {
        let dir = tempfile::tempdir()?;
        let library = Library::open(
            &dir.path().join("data"),
            &dir.path().join("catalog"),
            env!("CARGO_BIN_EXE_bathynomos-disc").as_ref(),
        )?;
        let console = Self { dir, library };
        console.swap_drive(files)?;
        Ok(console)
    }

    fn drive(&self) -> PathBuf {
        self.dir.path().join("drive")
    }

    /// The file of the software of `region`.
    fn kept(&self, region: &str) -> PathBuf {
        self.dir
            .path()
            .join("data/system-software/ps2")
            .join(region)
    }

    fn swap_drive(&self, files: Files<'_>) -> TestResult {
        if self.drive().exists() {
            fs::remove_dir_all(self.drive())?;
        }
        fs::create_dir(self.drive())?;
        for (name, bytes) in files {
            fs::write(self.drive().join(name), bytes)?;
        }
        Ok(())
    }

    fn scan(&self) -> Result<DriveContents, Error> {
        self.library
            .scan(
                &[self.drive()],
                &GameTypes::known(&SYSTEMS),
                &Interrupt::new(),
                |_| {},
            )?
            .ok_or_else(|| "interrupted".into())
    }

    fn found(&self) -> Result<SystemSoftware, Error> {
        let mut found = self.scan()?.system_software;
        assert_eq!(found.len(), 1);
        found.pop().ok_or_else(|| "none".into())
    }

    fn import(&self, software: &SystemSoftware) -> ImportReport {
        self.library
            .import_system_software(software, &Interrupt::new(), |_| {})
    }

    fn only_game(&self) -> Result<Game, Error> {
        self.library.import(
            &self.scan()?.games,
            Place::Console,
            &Interrupt::new(),
            |_| {},
        );
        let mut games = self.library.games()?;
        assert_eq!(games.len(), 1);
        games.pop().ok_or_else(|| "no game".into())
    }
}

#[test]
fn it_is_found_whatever_its_name_and_kept_whole() -> TestResult {
    let file = system_software();
    let archive = zip(&[("notes.txt", b"notes"), ("console/dump.rom", &file)])?;
    for on_drive in [
        ("any name", &file),
        ("dump.bin", &file),
        ("both.zip", &archive),
    ] {
        let console = Console::with(&[(on_drive.0, on_drive.1)])?;
        let contents = console.scan()?;
        assert!(contents.games.is_empty() && contents.refused.is_empty());
        assert!(!contents.system_software.is_empty());
        assert_eq!(contents.new_system_software().count(), 1);

        let found = console.found()?;
        assert_eq!(found.system(), SystemId::Ps2);
        assert_eq!(found.size(), file.len() as u64);
        let mut progress = Vec::new();
        let report = console
            .library
            .import_system_software(&found, &Interrupt::new(), |bytes| progress.push(bytes));
        assert_eq!(report.system_software, 1);
        assert_eq!(report.end, ImportEnd::Completed);
        assert_eq!(report.not_imported, []);
        assert_eq!(progress.last(), Some(&found.size()));
        assert!(fs::read(console.kept("P"))? == file, "{}", on_drive.0);
        let incoming = console.dir.path().join("data/library/incoming");
        assert_eq!(fs::read_dir(incoming)?.count(), 0);

        let again = console.found()?;
        assert!(again.already_on_console());
        assert_eq!(console.scan()?.new_system_software().count(), 0);
        let report = console.import(&again);
        assert_eq!(
            (report.system_software, report.system_software_there),
            (0, 1)
        );
    }
    Ok(())
}

#[test]
fn what_is_no_system_software_is_passed_over() -> TestResult {
    let file = system_software();
    let mut long = file.clone();
    long.resize((8 << 20) + 1, 0);
    let console = Console::with(&[
        ("short", &file[..file.len() - 1]),
        ("long", &long),
        ("other", &vec![0; file.len()]),
        ("film.mkv", &file),
        (".hidden", &file),
        (
            "a.zip",
            &zip(&[("__MACOSX/a", &file), ("film.mkv", &file)])?,
        ),
    ])?;
    let contents = console.scan()?;
    assert!(contents.system_software.is_empty() && contents.refused.is_empty());

    console.swap_drive(&[("software", &file)])?;
    let contents = console
        .library
        .scan(
            &[console.drive()],
            &GameTypes::known(&[SystemId::Gba]),
            &Interrupt::new(),
            |_| {},
        )?
        .ok_or("interrupted")?;
    assert!(
        contents.system_software.is_empty(),
        "no game of this console needs it"
    );
    Ok(())
}

#[test]
fn a_drive_brings_the_newest_of_each_region() -> TestResult {
    let [old, new, europe] = [
        software('A', "0120")?,
        software('A', "0230")?,
        software('E', "0160")?,
    ];
    let console = Console::with(&[("1", &old), ("2", &new), ("3", &europe)])?;
    let found = console.found()?;
    let size = new.len() as u64;
    assert_eq!(found.size(), 2 * size);
    assert_eq!(console.import(&found).system_software, 1);
    assert!(fs::read(console.kept("A"))? == new);
    assert!(fs::read(console.kept("E"))? == europe);
    let installed = InstalledSoftware {
        system: SystemId::Ps2,
        size: 2 * size,
    };
    assert_eq!(console.library.system_software()?, [installed]);

    // Another file takes the place of the one of its region, whatever its version.
    console.swap_drive(&[("1", &old), ("3", &europe)])?;
    let found = console.found()?;
    assert!(!found.already_on_console());
    assert_eq!(found.size(), size, "one of the two is there");
    console.import(&found);
    assert!(fs::read(console.kept("A"))? == old);

    console.library.remove_system_software(SystemId::Ps2)?;
    console.library.remove_system_software(SystemId::Ps2)?;
    assert_eq!(console.library.system_software()?, []);
    assert!(!console.found()?.already_on_console());

    // What a scan said before the removal does not keep it from coming back.
    console.import(&found);
    let found = console.found()?;
    assert!(found.already_on_console());
    console.library.remove_system_software(SystemId::Ps2)?;
    let report = console.import(&found);
    assert_eq!(
        (report.system_software, report.system_software_there),
        (1, 0)
    );
    assert!(fs::read(console.kept("A"))? == old);
    Ok(())
}

#[test]
fn a_game_gets_the_software_of_its_region_or_else_another() -> TestResult {
    let disc = |region| {
        TestGame {
            region,
            ..TestGame::new()
        }
        .disc()
    };
    let unknown = iso("PLAYSTATION", Some("BOOT2 = cdrom0:\\HRTH_000.01;1\r\n"));
    let in_chd = chd(&disc(Region::Europe), SECTOR, b"DVD ", &[""]);
    let sheet = b"FILE \"game.bin\" BINARY\n  TRACK 01 MODE1/2048\n    INDEX 01 00:00:00\n";
    let [first, second] = [0, 1].map(|disc| {
        TestGame {
            region: Region::Europe,
            disc,
            ..TestGame::new()
        }
        .disc()
    });
    let games: [(Files<'_>, &str); 6] = [
        (&[("game.iso", &disc(Region::America))], "A"),
        (&[("game.iso", &disc(Region::Europe))], "E"),
        (&[("game.chd", &in_chd)], "E"),
        (
            &[("game.cue", sheet), ("game.bin", &disc(Region::Europe))],
            "E",
        ),
        (
            &[
                ("game (Disc 1).iso", &first),
                ("game (Disc 2).iso", &second),
            ],
            "E",
        ),
        (&[("game.iso", &unknown)], "A"),
    ];
    for (files, region) in games {
        let console = Console::with(files)?;
        let game = console.only_game()?;
        assert_eq!(game.system, SystemId::Ps2);
        let library = &console.library;
        assert_eq!(library.system_software_of(&game)?, None);

        console.swap_drive(&[("j", &software('J', "0100")?)])?;
        console.import(&console.found()?);
        assert_eq!(library.system_software_of(&game)?, Some(console.kept("J")));

        let [america, europe] = [software('A', "0100")?, software('E', "0100")?];
        console.swap_drive(&[("a", &america), ("e", &europe)])?;
        console.import(&console.found()?);
        let chosen = library.system_software_of(&game)?;
        assert_eq!(chosen, Some(console.kept(region)), "{}", files[0].0);
    }
    Ok(())
}

#[test]
fn an_import_cut_short_leaves_what_was_there() -> TestResult {
    let old = software('A', "0120")?;
    let console = Console::with(&[("old", &old)])?;
    console.import(&console.found()?);
    console.swap_drive(&[("new", &software('A', "0230")?)])?;
    let found = console.found()?;

    let interrupt = Interrupt::new();
    let report = console
        .library
        .import_system_software(&found, &interrupt, |_| interrupt.stop());
    assert_eq!(report.end, ImportEnd::Interrupted(Interruption::Stopped));
    assert_eq!((report.system_software, report.not_imported.len()), (0, 0));
    assert!(fs::read(console.kept("A"))? == old);

    fs::write(console.drive().join("new"), b"cut")?;
    let report = console.import(&found);
    assert_eq!(report.end, ImportEnd::Completed);
    let [failure] = &report.not_imported[..] else {
        return Err(format!("{report:?}").into());
    };
    assert_eq!(failure.reason, Reason::Damaged);
    let name = FileName {
        file: "new".into(),
        entry: None,
    };
    assert_eq!(failure.file, name);
    assert!(fs::read(console.kept("A"))? == old);

    fs::remove_dir_all(console.drive())?;
    let report = console.import(&found);
    assert_eq!(
        report.end,
        ImportEnd::Interrupted(Interruption::DriveRemoved)
    );
    let incoming = console.dir.path().join("data/library/incoming");
    assert_eq!(fs::read_dir(incoming)?.count(), 0);
    Ok(())
}
