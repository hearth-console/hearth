//! Where the pictures of the open game come from.

use std::time::Duration;

use anyhow::Context as _;
use bathynomos_album::Picture;
use bathynomos_capture::picture::{Error, socket, still};

/// The longest that a game may take to draw its first picture.
const FIRST_PICTURE: Duration = Duration::from_secs(2);

/// What shows the games.
pub trait Source: Send + Sync + 'static {
    /// The picture of the open game alone, at the size of the display; none when it shows
    /// nothing, or is gone. Blocks until it is there.
    fn picture(&self) -> anyhow::Result<Option<Picture>>;
}

pub struct Compositor;

impl Source for Compositor {
    fn picture(&self) -> anyhow::Result<Option<Picture>> {
        let picture = match still(&socket()?, None, FIRST_PICTURE) {
            Ok(picture) => picture,
            Err(Error::GameGone) => None,
            Err(error) => return Err(error.into()),
        };
        picture
            .map(|picture| {
                Picture::new(picture.size.width, picture.size.height, picture.rgba)
                    .context("the picture has not the pixels of its size")
            })
            .transpose()
    }
}
