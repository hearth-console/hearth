//! The tests of a game of two discs, for the cores whose game shows the number of the disc in
//! the drive.

use std::time::Duration;

use anyhow::{bail, ensure};
use bathynomos_engine::DiscStatus;

use crate::Played;
use crate::discs::{self, Changer, Set};
use crate::machine::Machine;

/// A game of two discs, numbered from 0.
pub struct TwoDiscs {
    pub played: Played<'static>,
    /// Of the files of the discs.
    pub extension: &'static str,
    pub discs: [Vec<u8>; 2],
    /// What the game shows for the disc in the drive, once it shows anything.
    pub shown: fn(&Machine) -> anyhow::Result<Option<u8>>,
    /// What it shows when there is none.
    pub none: u8,
}

impl TwoDiscs {
    /// Starts it with the disc `first`, from 1, in the drive.
    fn start(&self, first: u32) -> anyhow::Result<Running<'_>> {
        let mut machine =
            Machine::load_set(self.played, self.extension, &self.discs, first, Vec::new())?;
        let changer = Changer::new(Set::default(), discs::status(&mut machine.core));
        Ok(Running {
            game: self,
            machine,
            changer,
        })
    }

    /// The game reads the disc that the player changes to.
    pub fn check_change(&self) -> anyhow::Result<()> {
        let mut game = self.start(1)?;
        game.check_status(1, false)?;
        game.run_until_disc(0)?;
        game.changer.choose(2);
        game.run_until_disc(self.none)?;
        game.run_until_disc(1)?;
        game.check_status(2, false)
    }

    /// A disc whose file is gone gives way to the one before.
    pub fn check_gone(&self) -> anyhow::Result<()> {
        let mut game = self.start(1)?;
        game.run_until_disc(0)?;
        let second = format!("2.{}", self.extension);
        std::fs::remove_file(game.machine.save_directory().join(second))?;
        game.changer.choose(2);
        game.run_until_disc(self.none)?;
        game.run_until_disc(0)?;
        game.check_status(1, true)
    }

    /// The game starts with the disc that was left in the drive. Gives it as it runs.
    pub fn check_second_first(&self) -> anyhow::Result<Machine> {
        let mut game = self.start(2)?;
        game.check_status(2, false)?;
        game.run_until_disc(1)?;
        Ok(game.machine)
    }
}

/// The game as it runs, and what changes its discs.
struct Running<'a> {
    game: &'a TwoDiscs,
    machine: Machine,
    changer: Changer,
}

impl Running<'_> {
    /// Runs frames until the game finds the disc `number` in the drive.
    fn run_until_disc(&mut self, number: u8) -> anyhow::Result<()> {
        const LIMIT: usize = 900;
        const FRAME: Duration = Duration::from_nanos(16_683_350);
        let mut shown = None;
        for _ in 0..LIMIT {
            self.changer.before_frame(&mut self.machine.core, FRAME);
            self.machine.run(1)?;
            shown = (self.game.shown)(&self.machine)?;
            if shown == Some(number) {
                return Ok(());
            }
        }
        bail!("no disc {number} within {LIMIT} frames, but {shown:02x?}")
    }

    fn check_status(&self, disc: u32, error: bool) -> anyhow::Result<()> {
        let expected = DiscStatus {
            discs: 2,
            disc,
            error,
        };
        let status = self.changer.status();
        ensure!(status == expected, "{status:?}");
        Ok(())
    }
}
