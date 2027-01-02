//! Test support: a game for the PlayStation 2, written for the tests in the machine code of its
//! two processors, and the system software that starts it, which holds nothing of a console's
//! own. The game plays a tone, keeps a save, shows what its controllers tell and makes the first
//! one vibrate.

mod code;
mod data;
mod disc;

/// A colour of the picture, in red, green and blue.
pub type Rgb = [u8; 3];

/// What the game writes at the start of its save.
pub const SIGNATURE: [u8; 4] = *b"HRTH";

/// Where the save is in the file of a memory card, in bytes: each page of the card has 16 bytes
/// more than its 512.
pub const SAVE_AT: usize = data::PAGE as usize * (512 + 16);

/// The upper part of the picture, in lines: one colour tells whether the game found its save.
pub const TOP: u32 = 96;

/// The colour of that part in a first run, and in one that finds the save.
pub const FIRST: Rgb = [0xFF, 0, 0];
pub const AGAIN: Rgb = [0, 0, 0xFF];

/// The two, in that order.
pub const TOP_COLOURS: [Rgb; 2] = [FIRST, AGAIN];

/// Under it, a column for each player holds what their controller tells, three bytes in a
/// colour, from top to bottom, as the bus gives it: the answer, what the controller is, its
/// buttons, its sticks and how far each button is pressed.
pub const PLAYERS: usize = 2;
pub const COLOURS: usize = 8;
pub const COLOUR_LINES: u32 = 44;

/// Which byte of the first column is the number of the disc in the drive, and what it is when
/// there is none.
pub const DISC_AT: usize = 23;
pub const NO_DISC: u8 = 0xFF;

/// Where the program is in the memory of the console's first processor.
pub const PROGRAM_AT: u32 = data::GAME_ADDRESS;

/// Where a game is sold, which sets the speed of its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// 59.94 pictures in a second.
    America,
    /// 50 pictures in a second.
    Europe,
}

impl Region {
    /// The size of the picture. In Europe, the lines past those of the players keep the colour
    /// of the top.
    pub const fn picture(self) -> (u32, u32) {
        match self {
            Self::America => (640, 448),
            Self::Europe => (640, 512),
        }
    }
}

/// The game, for one region.
#[derive(Clone, Copy, Debug)]
pub struct Game {
    pub region: Region,
    /// Which of the discs of the game it is, from 0.
    pub disc: u8,
    /// How much the colour of the top goes up by at each picture: red in the lowest byte, then
    /// green and blue.
    pub step: u32,
    /// Whether the game writes its save when it finds none.
    pub saves: bool,
}

impl Game {
    pub const fn new() -> Game {
        Game {
            region: Region::America,
            disc: 0,
            step: 0,
            saves: true,
        }
    }

    /// Its disc: a CD whose sectors hold nothing but their data.
    pub fn disc(self) -> Vec<u8> {
        disc::iso(self.region, self.disc, &data::executable(self))
    }

    /// What the console's first processor has at [`PROGRAM_AT`] when the game starts.
    pub fn program(self) -> Vec<u8> {
        data::first_part(self)
    }
}

impl Default for Game {
    fn default() -> Game {
        Game::new()
    }
}

/// The system software that starts the game, and any made as it is.
pub fn system_software() -> Vec<u8> {
    data::system_software()
}
