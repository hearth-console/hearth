//! The jump by letter or by page, on L2 and R2, in the library, in the cities of a
//! time zone, in the list of the licences and in a page of text
//! (`docs/design/navigation.md`, "Button grammar").

use bathynomos_design::sounds::Sound;

use super::about::ScrollStep;
use super::{Direction, Effect, Shell};
use crate::library::initial;
use crate::settings::LibrarySort;

impl Shell {
    /// L2 and R2 in the library: the first game of the letter before or after,
    /// by name, and otherwise a page of the grid. In the cities of a time zone and
    /// in the list of the licences, the first of that letter. In a text, a page. "All my
    /// games" does as the library.
    pub(super) fn jump(&mut self, forward: bool, repeat: bool) -> Vec<Effect> {
        if self.text_in_front() {
            let scroll = self.scroll_text(ScrollStep::Page, forward);
            let moved = scroll.is_some();
            return self.jumped(scroll, moved, forward, repeat);
        }
        let (moved, letter) = if self.cities_in_front() {
            let letter = self
                .zone_lists
                .as_mut()
                .and_then(|lists| lists.jump(forward));
            (letter.is_some(), letter)
        } else if self.elsewhere_grid_in_front() {
            self.jump_elsewhere(forward)
        } else if let Some(from) = self.licence_in_front() {
            let letter = self.jump_in_licences(from, forward);
            (letter.is_some(), letter)
        } else if self.library_in_front() {
            self.jump_in_library(forward)
        } else if self.album_grid_in_front() {
            (self.album.turn_page(forward), None)
        } else {
            return Vec::new();
        };
        self.jumped(letter.map(Effect::ShowLetter), moved, forward, repeat)
    }

    /// The sound of a jump, with its `effect`, or the end that it met.
    fn jumped(
        &mut self,
        effect: Option<Effect>,
        moved: bool,
        forward: bool,
        repeat: bool,
    ) -> Vec<Effect> {
        if moved {
            self.sound = self.move_sound(repeat);
            effect.into_iter().collect()
        } else {
            self.sound = (!repeat).then_some(Sound::Boundary);
            let direction = if forward {
                Direction::Down
            } else {
                Direction::Up
            };
            self.boundary(Some(direction), repeat)
        }
    }

    /// Whether the focus moved, and the letter it reached by name.
    fn jump_in_library(&mut self, forward: bool) -> (bool, Option<String>) {
        let titles = self.in_tab();
        let by_letter =
            self.home.library_tab.is_sorted() && self.preferences.library_sort == LibrarySort::Name;
        if !by_letter {
            return (self.home.turn_page(forward, titles.len()), None);
        }
        let letters = titles
            .iter()
            .map(|&game| initial(&self.library.get(game)?.title));
        let Some((place, letter)) = first_of_letter(letters, self.home.library_focus, forward)
        else {
            return (false, None);
        };
        self.home.library_focus = place;
        (true, Some(letter))
    }
}

/// The place of the first of a sorted list, by its `letters`, under the one before or after
/// that of `from`, and this letter; none past the last one.
pub(super) fn first_of_letter(
    letters: impl Iterator<Item = Option<String>>,
    from: usize,
    forward: bool,
) -> Option<(usize, String)> {
    let mut letters: Vec<_> = letters.collect();
    let place = first_of_next(&letters, from, forward)?;
    let letter = letters.swap_remove(place);
    Some((place, letter.unwrap_or_else(|| "#".to_owned())))
}

/// The first place of the run of equal elements after the one that holds
/// `from`, or before it; none past the last one.
fn first_of_next<T: PartialEq>(runs: &[T], from: usize, forward: bool) -> Option<usize> {
    let current = runs.get(from)?;
    if forward {
        (from..runs.len()).find(|&place| runs[place] != *current)
    } else {
        let last = (0..from).rev().find(|&place| runs[place] != *current)?;
        let before = (0..last).rev().find(|&place| runs[place] != runs[last]);
        Some(before.map_or(0, |place| place + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_lands_on_the_first_of_the_next_letter() {
        let letters = ["#", "A", "A", "A", "C", "C"];
        let jumps = [
            (0, true, Some(1)),
            (2, true, Some(4)),
            (4, true, None),
            (5, false, Some(1)),
            (3, false, Some(0)),
            (0, false, None),
        ];
        for (from, forward, to) in jumps {
            assert_eq!(first_of_next(&letters, from, forward), to);
        }
        assert_eq!(first_of_next::<u8>(&[], 0, true), None);
    }
}
