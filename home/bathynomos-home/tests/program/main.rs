//! The program from outside: how it starts, answers a terminal, serves consoles, and ends.

mod consoles;
mod running;

use std::fs::File;
use std::io::{Cursor, Write as _};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;

use bathynomos_book_files::{BookReader, Task, Unread};
use bathynomos_game_files::format::GameTypes;
use bathynomos_game_files::interrupt::Interrupt;
use bathynomos_game_files::scan::{FoundGame, MAX_DEPTH, Search};
use bathynomos_id::SystemId;
use rustix::process::Signal;

use running::{Outcome, Running, program, status, text};

#[test]
fn a_service_answers_the_terminal_until_it_is_told_to_stop() -> Outcome {
    let root = tempfile::tempdir()?;
    let data = root.path().join("data");
    let games = root.path().join("games");
    let books = root.path().join("books");
    std::fs::create_dir(&games)?;
    std::fs::create_dir(&books)?;
    let mut service = Running::start(
        program(&data, "serve")
            .args(["--name", "Attic", "--allow", "100.64.0.0/10"])
            .env("BATHYNOMOS_HOME_GAMES", &games)
            .env("BATHYNOMOS_HOME_BOOKS", &books),
    )?;

    let answer = status(&data)?;
    assert!(answer.status.success(), "{}", text(&answer.stderr));
    let shown = text(&answer.stdout);
    for expected in [
        "Attic",
        env!("CARGO_PKG_VERSION"),
        &data.display().to_string(),
        &games.display().to_string(),
        &format!("{}, 0 so far", books.display()),
        "100.64.0.0/10",
    ] {
        assert!(shown.contains(expected), "no {expected} in:\n{shown}");
    }

    let answer = program(&data, "books").output()?;
    assert!(answer.status.success(), "{}", text(&answer.stderr));
    assert!(text(&answer.stdout).contains("No book yet"));

    let (ended, log) = service.end(Signal::TERM)?;
    assert_eq!(ended.code(), Some(0), "{log}");
    assert!(log.contains("stops"), "{log}");
    assert!(!data.join("control.sock").exists());

    let answer = status(&data)?;
    assert_eq!(answer.status.code(), Some(1));
    let error = text(&answer.stderr);
    assert!(error.contains("no home service runs on"), "{error}");
    Ok(())
}

#[test]
fn a_second_service_is_refused_and_a_killed_one_is_replaced() -> Outcome {
    let root = tempfile::tempdir()?;
    let mut first = Running::start(&mut program(root.path(), "serve"))?;

    let second = program(root.path(), "serve").output()?;
    assert_eq!(second.status.code(), Some(1));
    let error = text(&second.stderr);
    assert!(error.contains("another home service runs on"), "{error}");
    assert!(status(root.path())?.status.success());

    let (ended, _) = first.end(Signal::KILL)?;
    assert_eq!(ended.signal(), Some(Signal::KILL.as_raw()));
    assert!(root.path().join("control.sock").exists());

    let _second = Running::start(&mut program(root.path(), "serve"))?;
    assert!(status(root.path())?.status.success());
    Ok(())
}

#[test]
fn an_empty_variable_is_not_a_setting() -> Outcome {
    let root = tempfile::tempdir()?;
    let mut serve = program(root.path(), "serve");
    for name in ["GAMES", "BOOKS", "NAME", "ALLOW", "HISTORY_LIMIT"] {
        serve.env(format!("BATHYNOMOS_HOME_{name}"), "");
    }
    let _service = Running::start(&mut serve)?;
    let answer = status(root.path())?;
    let shown = text(&answer.stdout);
    assert!(answer.status.success(), "{}", text(&answer.stderr));
    assert!(!shown.contains("Games:"), "{shown}");
    assert!(!shown.contains("Books:"), "{shown}");
    let answer = program(root.path(), "books").output()?;
    assert!(!answer.status.success());
    assert!(text(&answer.stderr).contains("--books names one"));
    Ok(())
}

#[test]
fn a_wrong_setting_is_explained() -> Outcome {
    let root = tempfile::tempdir()?;
    for (variable, value, expected) in [
        (
            "BATHYNOMOS_HOME_ALLOW",
            "10.8.0.0/24,10.9.0.7/24",
            "10.9.0.0/24",
        ),
        ("BATHYNOMOS_HOME_HISTORY_LIMIT", "lots", "such as 20G"),
        ("BATHYNOMOS_HOME_NAME", " ", "a name has"),
        ("BATHYNOMOS_HOME_GAMES", "/missing", "cannot open /missing"),
    ] {
        let refused = program(root.path(), "serve")
            .env(variable, value)
            .output()?;
        assert!(!refused.status.success(), "{variable}={value}");
        let error = text(&refused.stderr);
        assert!(error.contains(expected), "{variable}={value}: {error}");
    }
    Ok(())
}

#[test]
fn the_program_reads_the_discs_of_the_directory_itself() -> Outcome {
    let root = tempfile::tempdir()?;
    let games = root.path().join("games");
    std::fs::create_dir(&games)?;
    let disc = include_bytes!("../../../../games/bathynomos-library/tests/discs/cdzl.chd");
    std::fs::write(games.join("Disc.chd"), disc)?;
    let search = Search {
        folders: &[games],
        depth: MAX_DEPTH,
        may_be_games: false,
        types: &GameTypes::known(&SystemId::ALL),
        installers: true,
        system_software: false,
        listed: &[],
        disc_reader: Path::new(env!("CARGO_BIN_EXE_bathynomos-home")),
    };
    let found = search
        .run(&Interrupt::new(), |_| {})?
        .ok_or("interrupted")?;
    let games = found.examined.iter().flat_map(|examined| &examined.games);
    let systems: Vec<_> = games.map(FoundGame::system).collect();
    assert_eq!(systems, [SystemId::Ps1]);
    Ok(())
}

#[test]
fn the_program_reads_books_itself() -> Outcome {
    let program = Path::new(env!("CARGO_BIN_EXE_bathynomos-home"));
    let root = tempfile::tempdir()?;
    let path = root.path().join("book");
    let read = |task, content: &[u8]| -> std::io::Result<_> {
        std::fs::write(&path, content)?;
        BookReader { program }.about(task, File::open(&path)?, |time| {
            std::thread::sleep(time);
            false
        })
    };

    let mut book = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    book.start_file("01.bmp", options)?;
    book.write_all(ONE_POINT)?;
    book.start_file("ComicInfo.xml", options)?;
    let sheet = b"<ComicInfo><Series>Lantern</Series><Number>3</Number></ComicInfo>";
    book.write_all(sheet)?;
    let book = book.finish()?.into_inner();
    let about = read(Task::Book, &book)??;
    assert_eq!((&*about.series, &*about.number), ("Lantern", "3"));
    assert_eq!(read(Task::Sheet, sheet)?, Ok(about));
    assert_eq!(read(Task::Sheet, &book)?, Err(Unread::NotABook));

    assert_eq!(read(Task::Book, b"some text")?, Err(Unread::NotABook));
    let cut = &book[..book.len() / 2];
    assert_eq!(read(Task::Book, cut)?, Err(Unread::Damaged));

    let cover = |content: &[u8]| -> std::io::Result<_> {
        std::fs::write(&path, content)?;
        BookReader { program }.cover(File::open(&path)?, |time| {
            std::thread::sleep(time);
            false
        })
    };
    let made = cover(&book)??.ok_or("no cover")?;
    assert!(made.starts_with(b"\xff\xd8\xff"), "not a JPEG");
    assert_eq!(cover(b"%PDF-1.7")?, Ok(None));
    assert_eq!(cover(cut)?, Err(Unread::Damaged));
    assert_eq!(cover(b"some text")?, Err(Unread::NotABook));
    Ok(())
}

/// A BMP of one red point.
const ONE_POINT: &[u8] = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\
    \x01\0\x18\0\0\0\0\0\x04\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\xff\0";
