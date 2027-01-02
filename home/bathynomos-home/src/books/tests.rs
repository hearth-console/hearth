use std::io::Write as _;

use bathynomos_book_files::{Error as BookError, read, read_sheet};
use bathynomos_id::ProfileId;
use bathynomos_peer::{
    BookCover, BookKeeper, BookList, KeptPlace, Place, PlaceMove, Player, PlayerLook, PublicKey,
    StoreError, StoreResult,
};
use bathynomos_save::{Revision, Shared};
use tempfile::TempDir;

use super::*;
use crate::shared::{players, readers};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A service with a directory of books, whose clock is that of the test.
struct Home {
    root: TempDir,
    books: Books,
    now: Instant,
}

/// Reads a book without a process, as the one of the service does.
fn read_book(task: Task, file: File, _: &Interrupt) -> io::Result<Result<About, Unread>> {
    let about = match task {
        Task::Book => read(file),
        Task::Sheet => read_sheet(file),
    };
    Ok(about.map_err(|error| match error {
        BookError::NotABook => Unread::NotABook,
        BookError::Closed(_) => Unread::Closed,
        BookError::Damaged(_) => Unread::Damaged,
        BookError::File(_) => Unread::Unreadable,
    }))
}

/// Gives the title of a comic as its cover, but for one whose title is empty.
fn read_cover(file: File) -> io::Result<Result<Option<Vec<u8>>, Unread>> {
    let about = read_book(Task::Book, file, &Interrupt::new())?;
    Ok(match about {
        Ok(about) if about.title == "Late" => Err(Unread::Unreadable),
        about => about.map(|about| Some(about.title.into_bytes()).filter(|it| !it.is_empty())),
    })
}

impl Home {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        fs::create_dir(root.path().join("books"))?;
        let books = Self::open(&root, Box::new(read_book))?;
        let now = Instant::now();
        Ok(Self { root, books, now })
    }

    fn open(root: &TempDir, read_book: ReadBook) -> crate::database::Result<Books> {
        let data = root.path().join("data");
        let database = Database::open(&data)?;
        let covers = Covers::open(&data, Box::new(read_cover))?;
        let directory = root.path().join("books");
        Ok(Books::new(&directory, read_book, database, covers))
    }

    /// The service stops, and starts again with this reader of books.
    fn restart(self, read_book: ReadBook) -> crate::database::Result<Self> {
        let Self { root, books, now } = self;
        drop(books);
        let books = Self::open(&root, read_book)?;
        Ok(Self { root, books, now })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join("books").join(name)
    }

    /// Writes a comic of this title, whose content depends on `page` too.
    fn write(&self, name: &str, title: &str, page: &str) -> Outcome {
        let path = self.path(name);
        fs::create_dir_all(path.parent().ok_or("no directory")?)?;
        let mut book = zip::ZipWriter::new(File::create(path)?);
        let options = zip::write::SimpleFileOptions::default();
        book.start_file("01.jpg", options)?;
        book.write_all(page.as_bytes())?;
        book.start_file("ComicInfo.xml", options)?;
        write!(book, "<ComicInfo><Title>{title}</Title></ComicInfo>")?;
        book.finish()?;
        Ok(())
    }

    fn look_after(&mut self, time: Duration) -> Result<Duration, Box<dyn std::error::Error>> {
        self.now += time;
        let next = self.books.look_at(self.now, READ_FOR, &Interrupt::new())?;
        Ok(next.ok_or("interrupted")?)
    }

    /// Looks until what changed is read.
    fn look(&mut self) -> Outcome {
        self.look_after(Duration::ZERO)?;
        assert_eq!(self.look_after(SETTLED_AFTER)?, LOOK_EVERY);
        Ok(())
    }

    /// The titles of the books, each with its files.
    fn shown(&self) -> Vec<(String, Vec<String>)> {
        let books = self.books.list().books;
        let files = |book: &Book| {
            let files = book.files.iter();
            files.map(|file| file.path.display().to_string()).collect()
        };
        books
            .iter()
            .map(|book| (book.about.title.clone(), files(book)))
            .collect()
    }

    /// The id of the book in this file.
    fn id(&self, name: &str) -> Result<Digest, Box<dyn std::error::Error>> {
        let files = kept::files(&self.books.database.lock())?;
        let known = files.get(Path::new(name)).ok_or("not known")?;
        Ok(known.book.ok_or("not named")?)
    }
}

fn one(title: &str, file: &str) -> (String, Vec<String>) {
    (title.to_owned(), vec![file.to_owned()])
}

#[test]
fn books_are_found_once_they_stay_the_same() -> Outcome {
    let mut home = Home::new()?;
    home.write("Lantern/01.cbz", "One", "a")?;
    home.write(".hidden/02.cbz", "Hidden", "b")?;
    home.write("@eaDir/03.cbz", "Of the system", "c")?;
    fs::write(home.path("notes.txt"), "notes")?;
    fs::write(home.path("broken.cbz"), "not a book")?;
    std::os::unix::fs::symlink(home.path("Lantern/01.cbz"), home.path("link.cbz"))?;

    assert_eq!(home.look_after(Duration::ZERO)?, SETTLED_AFTER);
    assert_eq!(home.shown(), []);
    home.look_after(SETTLED_AFTER / 2)?;
    home.write("Lantern/01.cbz", "One and a half", "a")?;
    home.look_after(SETTLED_AFTER / 2)?;
    assert_eq!(home.shown(), []);
    assert_eq!(home.look_after(SETTLED_AFTER)?, LOOK_EVERY);
    assert_eq!(home.shown(), [one("One and a half", "Lantern/01.cbz")]);
    Ok(())
}

#[test]
fn a_restart_reads_nothing_again() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    fs::write(home.path("broken.cbz"), "not a book")?;
    home.look()?;
    let mut home = home.restart(Box::new(|_, _, _| Err(io::ErrorKind::Other.into())))?;
    assert_eq!(home.look_after(Duration::ZERO)?, LOOK_EVERY);
    assert_eq!(home.shown(), [one("One", "01.cbz")]);
    Ok(())
}

#[test]
fn a_book_that_is_moved_or_completed_stays_the_same() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.look()?;
    let id = home.id("01.cbz")?;

    fs::create_dir(home.path("Lantern"))?;
    fs::rename(home.path("01.cbz"), home.path("Lantern/1.cbz"))?;
    home.look()?;
    assert_eq!(home.shown(), [one("One", "Lantern/1.cbz")]);
    assert_eq!(home.id("Lantern/1.cbz")?, id);

    home.write("Lantern/1.cbz", "The first", "a")?;
    home.look_after(Duration::ZERO)?;
    // Until it is read again, it is what it was.
    assert_eq!(home.shown(), [one("One", "Lantern/1.cbz")]);
    home.look_after(SETTLED_AFTER)?;
    assert_eq!(home.shown(), [one("The first", "Lantern/1.cbz")]);
    assert_eq!(home.id("Lantern/1.cbz")?, id);

    // It is known by what it became, too.
    fs::rename(home.path("Lantern/1.cbz"), home.path("again.cbz"))?;
    home.look()?;
    assert_eq!(home.id("again.cbz")?, id);
    Ok(())
}

#[test]
fn books_that_change_names_keep_their_ids() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.write("02.cbz", "Two", "b")?;
    home.look()?;
    let (one, two) = (home.id("01.cbz")?, home.id("02.cbz")?);
    assert_ne!(one, two);

    fs::rename(home.path("01.cbz"), home.path("aside"))?;
    fs::rename(home.path("02.cbz"), home.path("01.cbz"))?;
    fs::rename(home.path("aside"), home.path("02.cbz"))?;
    home.look()?;
    assert_eq!((home.id("02.cbz")?, home.id("01.cbz")?), (one, two));

    // A new book under the name of one that moved is not that one.
    fs::rename(home.path("01.cbz"), home.path("03.cbz"))?;
    home.write("01.cbz", "New", "c")?;
    home.look()?;
    assert_eq!(home.id("03.cbz")?, two);
    assert!(![one, two].contains(&home.id("01.cbz")?));
    Ok(())
}

#[test]
fn copies_are_one_book() -> Outcome {
    let mut home = Home::new()?;
    home.write("a.cbz", "One", "a")?;
    fs::copy(home.path("a.cbz"), home.path("b.cbz"))?;
    home.look()?;
    let files = vec!["a.cbz".to_owned(), "b.cbz".to_owned()];
    assert_eq!(home.shown(), [("One".to_owned(), files)]);
    let id = home.id("a.cbz")?;

    // Both corrected in the same way, they still are, and the same one.
    home.write("a.cbz", "First", "a")?;
    fs::copy(home.path("a.cbz"), home.path("b.cbz"))?;
    home.look()?;
    assert_eq!((home.id("a.cbz")?, home.id("b.cbz")?), (id, id));

    // One of them alone becomes another.
    home.write("b.cbz", "Second", "a")?;
    home.look()?;
    assert_eq!(home.id("a.cbz")?, id);
    assert_ne!(home.id("b.cbz")?, id);
    Ok(())
}

#[test]
fn books_that_are_gone_come_back_as_they_were() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.look()?;
    let id = home.id("01.cbz")?;
    let (books, elsewhere) = (home.path(""), home.root.path().join("elsewhere"));
    fs::rename(&books, &elsewhere)?;
    let missing = home.books.look_at(home.now, READ_FOR, &Interrupt::new());
    assert!(matches!(missing, Err(Error::Directory(_))));
    assert_eq!(home.shown(), [one("One", "01.cbz")]);

    // As where a share is mounted, while it is not.
    fs::create_dir(&books)?;
    home.look()?;
    assert_eq!(home.shown(), []);
    fs::remove_dir(&books)?;
    fs::rename(&elsewhere, &books)?;
    assert_eq!(home.look_after(Duration::ZERO)?, LOOK_EVERY);
    assert_eq!(home.shown(), [one("One", "01.cbz")]);
    assert_eq!(home.id("01.cbz")?, id);
    Ok(())
}

#[test]
fn no_book_is_read_where_the_reader_keeps_its_rights() -> Outcome {
    let home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    let mut home = home.restart(Box::new(|_, _, _| Ok(Err(Unread::NotConfined))))?;
    home.look()?;
    assert_eq!(home.shown(), []);
    assert_eq!(home.books.list().refused, Some(Unread::NotConfined));

    let mut home = home.restart(Box::new(read_book))?;
    home.look()?;
    assert_eq!(home.shown(), [one("One", "01.cbz")]);
    assert_eq!(home.books.list().refused, None);
    Ok(())
}

#[test]
fn a_look_that_reads_for_long_goes_on_in_the_next() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.look_after(Duration::ZERO)?;
    home.now += SETTLED_AFTER;
    let look = |time| home.books.look_at(home.now, time, &Interrupt::new());
    assert_eq!(look(Duration::ZERO)?, Some(Duration::ZERO));
    assert_eq!(look(READ_FOR)?, Some(LOOK_EVERY));
    assert_eq!(home.shown(), [one("One", "01.cbz")]);
    Ok(())
}

#[test]
fn a_book_that_is_completed_then_copied_stays_the_same() -> Outcome {
    let mut home = Home::new()?;
    home.write("b.cbz", "One", "a")?;
    home.look()?;
    let id = home.id("b.cbz")?;
    home.write("b.cbz", "First", "a")?;
    fs::copy(home.path("b.cbz"), home.path("a.cbz"))?;
    home.look()?;
    assert_eq!((home.id("a.cbz")?, home.id("b.cbz")?), (id, id));
    Ok(())
}

#[test]
fn a_book_is_not_mistaken_for_one_that_is_still_unread() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.look()?;
    let id = home.id("01.cbz")?;
    fs::rename(home.path("01.cbz"), home.path("03.cbz"))?;
    home.write("01.cbz", "New", "b")?;
    home.look_after(Duration::ZERO)?;
    // The one that moved changes again, so it is read later than the new one.
    File::open(home.path("03.cbz"))?.set_modified(std::time::SystemTime::UNIX_EPOCH)?;
    assert_eq!(home.look_after(SETTLED_AFTER)?, SETTLED_AFTER);
    assert_eq!(home.shown(), [one("New", "01.cbz")]);
    home.look_after(SETTLED_AFTER)?;
    assert_eq!(home.shown(), [one("New", "01.cbz"), one("One", "03.cbz")]);
    assert_eq!(home.id("03.cbz")?, id);
    assert_ne!(home.id("01.cbz")?, id);
    Ok(())
}

#[test]
fn a_file_that_never_settles_does_not_hold_the_others() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.look()?;
    let id = home.id("01.cbz")?;
    home.write("01.cbz", "First", "a")?;
    home.write("02.cbz", "Two", "b")?;
    for size in 0..4 {
        fs::write(home.path("received.cbz"), vec![0; size])?;
        home.look_after(SETTLED_AFTER)?;
    }
    assert_eq!(home.shown(), [one("First", "01.cbz"), one("Two", "02.cbz")]);
    assert!(home.id("02.cbz").is_ok());
    fs::remove_file(home.path("received.cbz"))?;
    home.look()?;
    assert_eq!(home.id("01.cbz")?, id);
    Ok(())
}

#[test]
fn a_file_is_only_a_book_once_it_has_its_content() -> Outcome {
    let mut home = Home::new()?;
    for name in ["a.cbz", "b.cbz"] {
        fs::write(home.path(name), "")?;
    }
    home.look()?;
    home.write("a.cbz", "One", "a")?;
    home.look()?;
    fs::remove_file(home.path("a.cbz"))?;
    home.write("b.cbz", "Two", "b")?;
    home.look()?;
    assert_eq!(home.shown(), [one("Two", "b.cbz")]);
    home.write("a.cbz", "One", "a")?;
    home.look()?;
    assert_ne!(home.id("a.cbz")?, home.id("b.cbz")?);
    Ok(())
}

#[test]
fn a_large_change_is_read_over_several_looks() -> Outcome {
    let mut home = Home::new()?;
    for number in 0..10 {
        home.write(&format!("{number}.cbz"), "Before", &number.to_string())?;
    }
    home.look()?;
    let ids: Vec<Digest> = (0..10)
        .map(|it| home.id(&format!("{it}.cbz")))
        .collect::<Result<_, _>>()?;
    let mut home = home.restart(Box::new(|task, file, interrupt| {
        std::thread::sleep(Duration::from_millis(10));
        read_book(task, file, interrupt)
    }))?;
    for number in 0..10 {
        home.write(&format!("{number}.cbz"), "After", &number.to_string())?;
    }
    home.look_after(Duration::ZERO)?;
    home.now += SETTLED_AFTER;
    let mut looks = 0;
    while home
        .books
        .look_at(home.now, Duration::from_millis(25), &Interrupt::new())?
        == Some(Duration::ZERO)
    {
        looks += 1;
        assert!(looks < 20);
    }
    assert!(looks > 1);
    assert!(home.shown().iter().all(|(title, _)| title == "After"));
    for (number, id) in ids.iter().enumerate() {
        assert_eq!(home.id(&format!("{number}.cbz"))?, *id);
    }
    Ok(())
}

#[test]
fn files_that_moved_are_forgotten_at_their_old_place() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.write("02.cbz", "Two", "b")?;
    home.look()?;
    fs::rename(home.path("01.cbz"), home.path("1.cbz"))?;
    fs::remove_file(home.path("02.cbz"))?;
    home.look()?;
    let known = kept::files(&home.books.database.lock())?;
    let mut known: Vec<_> = known.into_keys().collect();
    known.sort();
    assert_eq!(known, [Path::new("02.cbz"), Path::new("1.cbz")]);
    Ok(())
}

#[test]
fn a_book_that_moves_before_it_is_decided_stays_the_same() -> Outcome {
    let mut home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    home.look()?;
    let id = home.id("01.cbz")?;
    home.write("01.cbz", "First", "a")?;
    for size in 0..3 {
        fs::write(home.path("received.cbz"), vec![0; size])?;
        home.look_after(SETTLED_AFTER)?;
    }
    fs::remove_file(home.path("received.cbz"))?;
    fs::rename(home.path("01.cbz"), home.path("1.cbz"))?;
    home.look()?;
    assert_eq!(home.id("1.cbz")?, id);
    Ok(())
}

#[test]
fn a_file_that_can_never_be_read_does_not_hold_the_others() -> Outcome {
    const CLOSED: &[u8] = b"closed!";
    let home = Home::new()?;
    home.write("01.cbz", "One", "a")?;
    let mut home = home.restart(Box::new(|task, file, interrupt| {
        if file.metadata()?.len() == CLOSED.len() as u64 {
            return Ok(Err(Unread::Unreadable));
        }
        read_book(task, file, interrupt)
    }))?;
    home.look()?;
    let id = home.id("01.cbz")?;
    fs::write(home.path("closed.cbz"), CLOSED)?;
    home.write("01.cbz", "First", "a")?;
    let is_named = |home: &Home| -> Result<bool, Box<dyn std::error::Error>> {
        let files = kept::files(&home.books.database.lock())?;
        Ok(files.get(Path::new("01.cbz")).ok_or("not known")?.is_named)
    };
    home.look()?;
    assert!(!is_named(&home)?);
    for _ in 1..TRIES {
        home.look_after(LOOK_EVERY)?;
    }
    assert!(is_named(&home)?);
    assert_eq!(home.id("01.cbz")?, id);
    Ok(())
}

#[test]
fn books_are_listed_by_series() -> Outcome {
    let mut home = Home::new()?;
    fs::create_dir(home.path("Blake"))?;
    for number in ["10", "2"] {
        home.write(&format!("Blake/Blake T{number}.cbz"), "", number)?;
    }
    home.write("Alone.cbz", "Alone", "a")?;
    home.look()?;
    let List { books, series, .. } = home.books.list();
    let told = series.iter().map(|series| {
        let files = series.books.iter().map(|it| &books[it.index].files);
        let files = files.flatten().map(|file| file.path.display().to_string());
        format!(
            "{}: {}",
            series.heading.title,
            files.collect::<Vec<_>>().join(", ")
        )
    });
    assert_eq!(
        told.collect::<Vec<_>>(),
        [
            "Alone: Alone.cbz",
            "Blake: Blake/Blake T2.cbz, Blake/Blake T10.cbz"
        ]
    );
    Ok(())
}

#[test]
fn a_sheet_beside_a_book_tells_about_it() -> Outcome {
    let mut home = Home::new()?;
    let sheet = |title| format!("<package><metadata><title>{title}</title></metadata></package>");
    home.write("Ada/Kite/Kite.cbz", "x1", "a")?;
    fs::copy(
        home.path("Ada/Kite/Kite.cbz"),
        home.path("Ada/Kite/Kite.zip"),
    )?;
    fs::write(home.path("Ada/Kite/metadata.opf"), sheet("Kite"))?;
    // It tells which of the two it is about.
    for (name, page) in [("Bo/1.cbz", "b"), ("Bo/2.cbz", "c")] {
        home.write(name, "x2", page)?;
    }
    fs::write(home.path("Bo/2.opf"), sheet("Two"))?;
    fs::write(home.path("Bo/metadata.opf"), sheet("Neither"))?;
    home.look()?;
    let titles =
        |home: &Home| -> Vec<String> { home.shown().into_iter().map(|(title, _)| title).collect() };
    assert_eq!(titles(&home), ["Kite", "x2", "Two"]);

    let id = home.id("Bo/2.cbz")?;
    fs::write(home.path("Bo/2.opf"), sheet("Second"))?;
    fs::remove_file(home.path("Ada/Kite/metadata.opf"))?;
    home.look()?;
    assert_eq!(titles(&home), ["x1", "x2", "Second"]);
    assert_eq!(home.id("Bo/2.cbz")?, id);
    Ok(())
}

#[test]
fn comics_that_calibre_arranged_make_the_series_of_their_sheets() -> Outcome {
    let mut home = Home::new()?;
    for (title, number) in [("The Tower", 1), ("The Well", 2)] {
        let directory = format!("Unknown/{title} ({number})");
        home.write(&format!("{directory}/{title}.cbz"), "", title)?;
        let sheet = format!(
            r#"<package><metadata><title>{title}</title><meta name="calibre:series"
            content="Blake"/><meta name="calibre:series_index" content="{number}"/>
            </metadata></package>"#
        );
        fs::write(home.path(&format!("{directory}/metadata.opf")), sheet)?;
    }
    home.look()?;
    let List { series, .. } = home.books.list();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].heading.title, "Blake");
    let names = series[0].books.iter().map(|book| &*book.name.title);
    assert_eq!(names.collect::<Vec<_>>(), ["The Tower", "The Well"]);
    Ok(())
}

#[test]
fn a_sheet_goes_with_its_book_and_is_none() -> Outcome {
    let sheet = "<ComicInfo><Title>Kite</Title></ComicInfo>";
    let mut home = Home::new()?;
    home.write("a/1.cbz", "x", "a")?;
    fs::write(home.path("a/1.xml"), sheet)?;
    home.look()?;
    assert_eq!(home.shown(), [one("Kite", "a/1.cbz")]);
    assert!(home.id("a/1.xml").is_err());
    fs::rename(home.path("a"), home.path("b"))?;
    fs::write(home.path("b/1.xml"), sheet.replace("Kite", "Kites"))?;
    home.look()?;
    assert_eq!(home.shown(), [one("Kites", "b/1.cbz")]);
    assert_eq!(kept::files(&home.books.database.lock())?.len(), 2);
    // One that says nothing any more leaves the book as it was.
    fs::write(home.path("b/1.xml"), "nothing")?;
    home.look()?;
    assert_eq!(home.shown(), [one("x", "b/1.cbz")]);
    Ok(())
}

#[test]
fn a_sheet_that_goes_on_changing_does_not_hold_the_books() -> Outcome {
    let mut home = Home::new()?;
    home.write("1.cbz", "One", "a")?;
    fs::write(home.path("1.xml"), "<ComicInfo/>")?;
    home.look()?;
    let id = home.id("1.cbz")?;
    home.write("1.cbz", "First", "a")?;
    for size in 0..2 {
        fs::write(home.path("1.xml"), vec![b' '; size])?;
        home.look_after(SETTLED_AFTER)?;
    }
    let files = kept::files(&home.books.database.lock())?;
    assert!(files[Path::new("1.cbz")].is_named);
    assert_eq!(home.id("1.cbz")?, id);
    Ok(())
}

/// The numbers of the books of a part of the list.
fn numbers_of(list: &BookList) -> Vec<&str> {
    let books = list.series.iter().flat_map(|series| &series.books);
    books.map(|book| book.number.as_str()).collect()
}

#[test]
fn devices_are_told_of_the_books_and_given_their_files() -> Outcome {
    let mut home = Home::new()?;
    assert_eq!(BookKeeper::list(&home.books, None, 0)?, None);
    home.write("Lantern/01.cbz", "One", "a")?;
    home.write("Lantern/02.cbz", "Two", "b")?;
    home.look()?;
    let list = BookKeeper::list(&home.books, None, 0)?.ok_or("no list")?;
    assert_eq!(numbers_of(&list), ["1", "2"]);
    assert_eq!((&*list.series[0].title, list.next), ("Lantern", None));
    let book = &list.series[0].books[0];
    assert_eq!(book.id, home.id("Lantern/01.cbz")?);
    let mut content = Vec::new();
    home.books
        .open(&book.file.digest)?
        .read_to_end(&mut content)?;
    assert_eq!(content, fs::read(home.path("Lantern/01.cbz"))?);
    assert_eq!(content.len() as u64, book.file.size);
    let title = |id| -> StoreResult<_> { Ok(home.books.details(id)?.map(|it| it.title)) };
    assert_eq!(title(&book.id)?.as_deref(), Some("One"));

    home.look()?;
    let same = BookKeeper::list(&home.books, Some(&list.version), 0)?.ok_or("no list")?;
    assert_eq!((same.version, same.series.len()), (list.version, 0));

    // A file that changed is given to nobody until it is read again.
    home.write("Lantern/01.cbz", "One and a half", "a")?;
    let opened = home.books.open(&book.file.digest);
    assert!(matches!(opened, Err(StoreError::Gone)));
    home.look()?;
    let changed = BookKeeper::list(&home.books, Some(&list.version), 0)?.ok_or("no list")?;
    assert_eq!(numbers_of(&changed), ["1", "2"]);
    let after = &changed.series[0].books[0];
    assert_eq!(after.id, book.id);
    assert_ne!(after.file.digest, book.file.digest);
    Ok(())
}

#[test]
fn a_long_list_is_told_in_parts() -> Outcome {
    const BOOKS: usize = 30;
    let mut home = Home::new()?;
    let title = "x".repeat(400);
    for number in 0..BOOKS {
        let name = format!("{number:02}/1.epub");
        fs::create_dir(home.path(&format!("{number:02}")))?;
        fs::write(home.path(&name), name.as_bytes())?;
    }
    let about = About {
        title,
        authors: vec!["\u{1}".repeat(500); 50],
        ..About::nothing(bathynomos_book_files::Kind::Text)
    };
    home = home.restart(Box::new(move |_, _, _| Ok(Ok(about.clone()))))?;
    home.look()?;
    let mut from = Some(0);
    let mut parts = 0;
    let mut told = 0;
    while let Some(place) = from {
        let part = BookKeeper::list(&home.books, None, place)?.ok_or("no list")?;
        assert!(serde_json::to_vec(&part)?.len() < 2 * told::PART);
        told += numbers_of(&part).len();
        parts += 1;
        from = part.next;
    }
    assert!(parts > 1, "{parts}");
    assert_eq!(told, BOOKS);
    Ok(())
}

fn player(ids: &[ProfileId], name: &str) -> io::Result<Player> {
    let look = PlayerLook {
        name: Some(name.to_owned()),
        number: None,
        avatar: "cat".to_owned(),
        theme: None,
    };
    Ok(Player {
        ids: ids.iter().copied().collect(),
        look: Shared {
            value: look,
            revision: Revision::from_all([])?,
        },
    })
}

/// A console tells of a player.
fn meet(home: &Home, ids: &[ProfileId], name: &str) -> Outcome {
    players::learn(&home.books.database.lock(), &[player(ids, name)?])?;
    Ok(())
}

const PHONE: PublicKey = PublicKey::from_bytes([1; 32]);
const READER: PublicKey = PublicKey::from_bytes([2; 32]);

/// A device that reads one book, and remembers what it was told.
struct Reading {
    device: PublicKey,
    book: Digest,
    held: Option<KeptPlace>,
}

impl Reading {
    fn new(device: PublicKey, book: Digest) -> Self {
        Self {
            device,
            book,
            held: None,
        }
    }

    /// The page that the service tells, once it has a reader for the device.
    fn learn(&mut self, home: &Home) -> Result<Option<u32>, Box<dyn std::error::Error>> {
        let list = home.books.places(&self.device, None)?.ok_or("no reader")?;
        self.held = list.places.first().map(|it| it.kept);
        Ok(self.held.map(|held| held.place.part))
    }

    /// Turns to a page, and gives the one that the service then has.
    fn turn_to(&mut self, home: &Home, to: u32) -> Result<Option<u32>, Box<dyn std::error::Error>> {
        let list = home.books.places(&self.device, None)?.ok_or("no reader")?;
        let asked = PlaceMove {
            reader: list.reader,
            book: self.book,
            from: self.held.map(|held| held.version),
            to: Some(Place {
                part: to,
                share: 0,
                through: to,
                is_finished: false,
            }),
        };
        let moved = home.books.move_place(&self.device, &asked)?;
        let moved = moved.ok_or("another reader")?;
        assert_eq!(moved.is_done, moved.kept.map(|kept| kept.place) == asked.to);
        self.held = moved.kept;
        Ok(self.held.map(|held| held.place.part))
    }
}

fn with_a_book() -> Result<(Home, Digest), Box<dyn std::error::Error>> {
    let mut home = Home::new()?;
    home.write("One.cbz", "One", "a")?;
    home.look()?;
    let book = home.id("One.cbz")?;
    Ok((home, book))
}

#[test]
fn a_place_goes_from_one_device_to_the_other() -> Outcome {
    let (home, book) = with_a_book()?;
    let mut phone = Reading::new(PHONE, book);
    let mut reader = Reading::new(READER, book);
    assert_eq!(phone.learn(&home)?, None);
    assert_eq!(phone.turn_to(&home, 4)?, Some(4));
    let list = home.books.places(&READER, None)?.ok_or("no reader")?;
    let same = home.books.places(&READER, Some(&list.version))?;
    assert_eq!(same.map(|it| it.places.len()), Some(0));

    // It went on reading without the service: its reader says which place is right.
    assert_eq!(reader.turn_to(&home, 9)?, Some(4));
    assert_eq!(reader.turn_to(&home, 9)?, Some(9));
    assert_eq!(phone.turn_to(&home, 5)?, Some(9));

    let home = home.restart(Box::new(read_book))?;
    assert_eq!(phone.learn(&home)?, Some(9));
    let mut elsewhere = Reading::new(PHONE, Digest::of(b"another"));
    assert!(elsewhere.turn_to(&home, 1).is_err());
    Ok(())
}

#[test]
fn a_completed_book_keeps_its_place() -> Outcome {
    let (mut home, book) = with_a_book()?;
    let mut phone = Reading::new(PHONE, book);
    phone.turn_to(&home, 4)?;
    home.write("One.cbz", "One", "a longer page")?;
    home.look()?;
    let list = BookKeeper::list(&home.books, None, 0)?.ok_or("no list")?;
    let file = list.series[0].books[0].file.digest;
    assert_ne!(file, book);
    // A device can name the book by the file that it has.
    let mut reader = Reading::new(READER, file);
    assert_eq!(reader.learn(&home)?, Some(4));
    assert_eq!(reader.turn_to(&home, 5)?, Some(5));
    assert_eq!(phone.learn(&home)?, Some(5));
    Ok(())
}

#[test]
fn the_first_player_takes_over_what_was_read_before() -> Outcome {
    let (home, book) = with_a_book()?;
    let mut phone = Reading::new(PHONE, book);
    phone.turn_to(&home, 4)?;
    let ana = ProfileId::generate();
    meet(&home, &[ana], "Ana")?;
    assert_eq!(phone.turn_to(&home, 5)?, Some(5));
    assert_eq!(Reading::new(READER, book).learn(&home)?, Some(5));

    // Another player changes nothing on the devices that have a reader.
    meet(&home, &[ProfileId::generate()], "Ben")?;
    assert_eq!(phone.learn(&home)?, Some(5));
    assert_eq!(
        home.books.places(&PublicKey::from_bytes([3; 32]), None)?,
        None
    );
    Ok(())
}

#[test]
fn whoever_is_chosen_first_takes_over_too() -> Outcome {
    let (home, book) = with_a_book()?;
    let mut phone = Reading::new(PHONE, book);
    phone.turn_to(&home, 4)?;
    let ids = [ProfileId::generate(), ProfileId::generate()];
    let row = |name: &str| -> Result<i64, Box<dyn std::error::Error>> {
        let known = players::by_row(&home.books.database.lock())?;
        let mut rows = known.into_iter();
        let found = rows.find(|(_, it)| it.look.value.name.as_deref() == Some(name));
        Ok(found.ok_or("no such player")?.0)
    };
    let both = [player(&ids[..1], "Ana")?, player(&ids[1..], "Ben")?];
    players::learn(&home.books.database.lock(), &both)?;
    assert_eq!(phone.learn(&home)?, Some(4));
    let choose = |device, name| -> Outcome {
        let row = row(name)?;
        readers::choose(&home.books.database.lock(), device, row)?;
        Ok(())
    };
    choose(&PHONE, "Ben")?;
    assert_eq!(phone.learn(&home)?, Some(4));
    let before = home.books.places(&PHONE, None)?.ok_or("no reader")?;

    // Another reader has places of their own, and what was meant for the former one is refused.
    choose(&PHONE, "Ana")?;
    assert_eq!(phone.learn(&home)?, None);
    let late = PlaceMove {
        reader: before.reader,
        book,
        from: None,
        to: Some(before.places[0].kept.place),
    };
    assert_eq!(home.books.move_place(&PHONE, &late)?, None);
    choose(&READER, "Ben")?;
    let mut reader = Reading::new(READER, book);
    assert_eq!(reader.learn(&home)?, Some(4));

    // Once they turn out to be one, so are their places.
    phone.turn_to(&home, 7)?;
    meet(&home, &ids, "Ana")?;
    assert_eq!(phone.learn(&home)?, Some(7));
    assert_eq!(reader.learn(&home)?, Some(7));
    Ok(())
}

#[test]
fn what_was_read_on_a_device_that_is_gone_is_not_lost() -> Outcome {
    let (home, book) = with_a_book()?;
    Reading::new(PHONE, book).turn_to(&home, 4)?;
    let ids = [ProfileId::generate(), ProfileId::generate()];
    let both = [player(&ids[..1], "Ana")?, player(&ids[1..], "Ben")?];
    {
        let db = home.books.database.lock();
        players::learn(&db, &both)?;
        readers::forget_devices(&db, |device| *device == PHONE)?;
        let ana = players::by_row(&db)?;
        let (row, _) = ana.first_key_value().ok_or("nobody")?;
        readers::choose(&db, &READER, *row)?;
    }
    assert_eq!(Reading::new(READER, book).learn(&home)?, Some(4));
    Ok(())
}

#[test]
fn a_cover_is_made_once_and_leaves_with_its_file() -> Outcome {
    let picture = |title: &str| BookCover::Picture(title.as_bytes().to_vec());
    let mut home = Home::new()?;
    home.write("1.cbz", "One", "a")?;
    home.write("2.cbz", "", "b")?;
    home.write("3.cbz", "Late", "c")?;
    home.look()?;
    let digest = |home: &Home, name: &str| {
        let books = home.books.list().books;
        let mut files = books.iter().flat_map(|book| &book.files);
        let file = files.find(|file| file.path == Path::new(name));
        file.map(|file| file.digest).ok_or("not known")
    };
    let made = || -> io::Result<HashSet<String>> {
        let made = fs::read_dir(home.root.path().join("data/book-covers"))?;
        made.map(|file| Ok(file?.file_name().to_string_lossy().into_owned()))
            .collect()
    };
    let (one, two) = (digest(&home, "1.cbz")?, digest(&home, "2.cbz")?);
    assert_eq!(home.books.cover(&one)?, picture("One"));
    assert_eq!(home.books.cover(&two)?, BookCover::Missing);
    // It is not the fault of this one, which may be asked for again.
    let late = home.books.cover(&digest(&home, "3.cbz")?)?;
    assert_eq!(late, BookCover::Later);
    assert_eq!(made()?, HashSet::from([one.to_string(), two.to_string()]));
    let unknown = home.books.cover(&Digest::of(b"unknown"));
    assert!(matches!(unknown, Err(StoreError::Gone)));

    // Both are known without the files, until another look.
    fs::remove_file(home.path("2.cbz"))?;
    assert_eq!(home.books.cover(&two)?, BookCover::Missing);
    home.write("1.cbz", "Another", "a")?;
    assert_eq!(home.books.cover(&one)?, picture("One"));

    let data = home.root.path().join("data/book-covers");
    home.look()?;
    assert!(matches!(home.books.cover(&one), Err(StoreError::Gone)));
    // A file that is gone may come back with its drive, and its cover stays.
    let left = fs::read_dir(&data)?.collect::<io::Result<Vec<_>>>()?;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].file_name(), *two.to_string());
    let another = digest(&home, "1.cbz")?;
    assert_eq!(home.books.cover(&another)?, picture("Another"));
    Ok(())
}
