//! The title of the game that a file of the album holds. A damaged file has none.

use std::io::{self, BufReader, Read, Seek};

use png::{Decoder, DecodingError, Limits};

/// The keyword that the PNG specification gives a title.
pub(crate) const PNG_KEYWORD: &str = "Title";

/// Most memory that reading what precedes the pixels of a picture may take, in bytes.
const PNG_LIMIT: usize = 1 << 20;

/// The title in the `iTXt` chunk before the pixels.
pub(crate) fn of_png(file: impl Read + Seek) -> io::Result<Option<String>> {
    let decoder = Decoder::new_with_limits(BufReader::new(file), Limits { bytes: PNG_LIMIT });
    let reader = match decoder.read_info() {
        Ok(reader) => reader,
        Err(DecodingError::IoError(error)) => return Err(error),
        Err(error) => return Err(io::Error::other(error)),
    };
    let texts = &reader.info().utf8_text;
    let title = texts.iter().find(|text| text.keyword == PNG_KEYWORD);
    Ok(title.and_then(|title| title.get_text().ok()))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn a_damaged_picture_has_no_title() {
        assert!(of_png(Cursor::new(b"\x89PNG\r\n\x1a\n")).is_err());
        assert!(of_png(Cursor::new(b"")).is_err());
    }
}
