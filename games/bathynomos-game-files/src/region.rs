//! Where a console and its games were sold: a game gets the system software of its own region
//! when there is one
//! ([ADR 0084](../../../docs/adr/0084-the-system-software-of-the-players-console.md)).

use std::fmt;
use std::str::FromStr;

/// A region, by the letter that the system software gives for its own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Region(char);

#[derive(Clone, Copy, PartialEq, Eq, Debug, thiserror::Error)]
#[error("not the letter of a region")]
pub struct InvalidRegion;

impl Region {
    const AMERICA: Self = Self('A');
    const EUROPE: Self = Self('E');
    const JAPAN: Self = Self('J');
    /// Korea too.
    const ASIA: Self = Self('H');
    const CHINA: Self = Self('C');

    pub fn of_letter(letter: u8) -> Option<Self> {
        letter.is_ascii_uppercase().then_some(Self(letter.into()))
    }

    /// The region of a game from its serial, such as `SLUS_200.01`: its first four letters say
    /// who published it, and where.
    pub fn of_serial(serial: &str) -> Option<Self> {
        Some(match serial.get(..4)?.to_ascii_uppercase().as_str() {
            "SLUS" | "SCUS" | "PBPX" => Self::AMERICA,
            "SLES" | "SCES" | "SLED" | "SCED" => Self::EUROPE,
            "SLPS" | "SLPM" | "SCPS" | "SCPM" | "PAPX" | "PCPX" => Self::JAPAN,
            "SLAJ" | "SCAJ" | "SLKA" | "SCKA" => Self::ASIA,
            "SCCS" => Self::CHINA,
            _ => return None,
        })
    }
}

impl fmt::Display for Region {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Region {
    type Err = InvalidRegion;

    fn from_str(text: &str) -> Result<Self, InvalidRegion> {
        match text.as_bytes() {
            &[letter] => Self::of_letter(letter),
            _ => None,
        }
        .ok_or(InvalidRegion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_serial_gives_the_region_of_its_game() {
        for (serial, region) in [
            ("SLUS_200.01", Some('A')),
            ("scus_971.01", Some('A')),
            ("SLES_500.01", Some('E')),
            ("SLPM_650.01", Some('J')),
            ("SLKA_250.01", Some('H')),
            ("ABCD_000.01", None),
            ("SLU", None),
            ("SL\u{e9}S_1", None),
        ] {
            assert_eq!(Region::of_serial(serial), region.map(Region), "{serial}");
        }
    }

    #[test]
    fn a_region_reads_back_as_it_was_written() {
        assert_eq!("A".parse(), Ok(Region::AMERICA));
        assert_eq!(Region::JAPAN.to_string(), "J");
        for text in ["", "a", "AB", "..", "\u{c9}"] {
            assert_eq!(text.parse::<Region>(), Err(InvalidRegion), "{text}");
        }
    }
}
