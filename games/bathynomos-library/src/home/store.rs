//! The library as the program that speaks to the other devices sees it.

use std::fs::File;
use std::io;
use std::sync::Arc;

use bathynomos_peer::{
    CoverSize, GameKey, Item, Layout, Marks, Offer, Overview, Player, PublicKey, Reception,
    SaveHead, SaveKey, SaveOffer, Statement, Statements, Store, StoreError, StoreResult,
    digest_as_sent,
};
use bathynomos_save::Digest;
use tracing::warn;

use super::choices::is_lack_of_room;
use super::incoming::Checked;
use super::sources::Sources;
use crate::library::{Error, Library, Result};
use crate::places::Place;

/// What a [`Library`] shares with the other devices of the home.
#[derive(Clone)]
pub struct HomeStore(Arc<Library>);

impl HomeStore {
    pub fn new(library: Arc<Library>) -> Self {
        Self(library)
    }

    /// Where the files of `item` are.
    fn sources(&self, item: &Item) -> StoreResult<Arc<Sources>> {
        present(match item {
            Item::Save(key) => (self.0.save_sources(key)).map(|sources| sources.map(Arc::new)),
            Item::Game(key) => self.0.game_sources(key),
        })
    }
}

fn answer<T>(result: Result<T>) -> StoreResult<T> {
    result.map_err(|error| match error {
        error if is_lack_of_room(&error) => StoreError::NoRoom,
        Error::Io(error) if error.kind() == io::ErrorKind::NotFound => StoreError::Gone,
        Error::Io(error) => StoreError::Io(error),
        error => StoreError::Other(error.to_string()),
    })
}

fn whole(checked: Result<Checked>) -> StoreResult<()> {
    match answer(checked)? {
        Checked::Whole => Ok(()),
        Checked::Damaged => Err(StoreError::Damaged),
        Checked::Unknown => Err(StoreError::Gone),
    }
}

fn present<T>(result: Result<Option<T>>) -> StoreResult<T> {
    answer(result)?.ok_or(StoreError::Gone)
}

impl Library {
    fn overview(&self) -> Result<Overview> {
        Ok(Overview {
            devices: self.devices_digest()?,
            players: digest_as_sent(&self.players_known()?.all())?,
            marks: digest_as_sent(&self.marks()?)?,
            layouts: digest_as_sent(&self.shared_layouts()?)?,
            saves: digest_as_sent(&self.save_heads()?)?,
            wanted: digest_as_sent(&self.wanted_games()?)?,
            games: self.game_revisions()?,
        })
    }

    /// Whether a game is on the console itself, in the version `key`.
    fn keeps(&self, key: &GameKey) -> Result<bool> {
        let place = self.place_of(&key.game)?;
        Ok(place == Some(Place::Console) && self.listed_here(key)?)
    }
}

impl Store for HomeStore {
    fn overview(&self) -> StoreResult<Overview> {
        answer(self.0.overview())
    }

    fn devices(&self) -> StoreResult<Statements> {
        Ok(answer(self.0.device_list())?.statements())
    }

    fn learn_devices(&self, statements: Statements) -> StoreResult<()> {
        answer(self.0.learn_devices(&statements)).map(drop)
    }

    fn players(&self) -> StoreResult<Vec<Player>> {
        Ok(answer(self.0.players_known())?.all())
    }

    fn learn_players(&self, players: Vec<Player>) -> StoreResult<()> {
        answer(self.0.learn_players(players))
    }

    fn marks(&self) -> StoreResult<Vec<Marks>> {
        answer(self.0.marks())
    }

    fn learn_marks(&self, marks: Vec<Marks>) -> StoreResult<()> {
        answer(self.0.learn_marks(marks))
    }

    fn layouts(&self) -> StoreResult<Vec<Layout>> {
        answer(self.0.shared_layouts())
    }

    fn learn_layouts(&self, layouts: Vec<Layout>) -> StoreResult<()> {
        answer(self.0.learn_layouts(layouts))
    }

    fn saves(&self) -> StoreResult<Vec<SaveHead>> {
        answer(self.0.save_heads())
    }

    fn lacking(&self, from: &PublicKey, heads: Vec<SaveHead>) -> StoreResult<Vec<SaveKey>> {
        answer(self.0.lacking_saves(from, heads))
    }

    fn earlier_saves(&self, of: &SaveKey) -> StoreResult<Vec<SaveOffer>> {
        answer(self.0.earlier_offers(of))
    }

    fn games(&self, device: &PublicKey) -> StoreResult<Option<Statement>> {
        answer(self.0.games_of(device))
    }

    fn learn_games(&self, device: &PublicKey, list: Statement) -> StoreResult<()> {
        answer(self.0.learn_games(device, &list))
    }

    fn lacking_covers(&self, device: &PublicKey) -> StoreResult<Vec<GameKey>> {
        answer(self.0.lacking_covers(device))
    }

    fn cover(&self, game: &GameKey, size: CoverSize) -> StoreResult<Option<Vec<u8>>> {
        answer(self.0.cover(game, size))
    }

    fn learn_cover(&self, game: &GameKey, size: CoverSize, image: Vec<u8>) -> StoreResult<()> {
        if !answer(self.0.learn_cover(game, size, &image))? {
            warn!(game = %game.game, "refusing a cover");
            return Err(StoreError::Damaged);
        }
        Ok(())
    }

    fn wanted(&self) -> StoreResult<Vec<GameKey>> {
        answer(self.0.wanted_games())
    }

    /// A console fetches games for itself alone: what the others want is for the home service.
    fn learn_wanted(&self, _: &PublicKey, _: Vec<GameKey>) -> StoreResult<()> {
        Ok(())
    }

    fn offer(&self, item: &Item) -> StoreResult<Option<Offer>> {
        Ok(match item {
            Item::Save(key) => answer(self.0.offer_save(key))?.map(Offer::Save),
            Item::Game(key) => answer(self.0.offer_game(key))?.map(|(offer, _)| Offer::Game(offer)),
        })
    }

    fn source(&self, item: &Item, digest: &Digest) -> StoreResult<File> {
        let sources = self.sources(item)?;
        present(sources.open(digest).map_err(Error::Io))
    }

    fn small_files(&self, item: &Item, digests: &[Digest]) -> StoreResult<Vec<u8>> {
        let sources = self.sources(item)?;
        present(sources.read_small(digests).map_err(Error::Io))
    }

    fn receive(&self, from: &PublicKey, offer: Offer) -> StoreResult<Reception> {
        let reception = answer(match offer {
            Offer::Save(offer) => self.0.receive_save(from, offer),
            Offer::Game(offer) => self.0.receive_game(from, offer),
        });
        match reception {
            Err(StoreError::NoRoom) => Ok(Reception::NoRoom),
            reception => reception,
        }
    }

    fn sink(&self, item: &Item, digest: &Digest) -> StoreResult<File> {
        present(self.0.open_part(item, digest))
    }

    fn received(&self, item: &Item, digest: &Digest) -> StoreResult<()> {
        whole(self.0.check_part(item, digest))
    }

    fn learn_small_files(
        &self,
        item: &Item,
        digests: &[Digest],
        bytes: Vec<u8>,
    ) -> StoreResult<()> {
        whole(self.0.learn_small_files(item, digests, &bytes))
    }

    fn commit(&self, item: &Item) -> StoreResult<()> {
        let incoming = present(self.0.incoming(item))?;
        if !incoming.is_whole()? {
            return Err(StoreError::Gone);
        }
        let is_put = answer(match item {
            Item::Save(_) => self.0.commit_save(&incoming),
            Item::Game(_) => self.0.commit_game(&incoming),
        })?;
        if is_put {
            Ok(())
        } else {
            Err(StoreError::Damaged)
        }
    }

    fn abandon(&self, item: &Item) -> StoreResult<()> {
        answer(self.0.drop_incoming(item))
    }

    fn take_game(&self, from: &PublicKey, game: &GameKey) -> StoreResult<bool> {
        answer(self.0.takes_game(from, game))
    }

    fn keeps_game(&self, game: &GameKey) -> StoreResult<bool> {
        answer(self.0.keeps(game))
    }

    /// The games of a console are its own to delete.
    fn remove_game(&self, _: &GameKey) -> StoreResult<bool> {
        Ok(false)
    }
}
