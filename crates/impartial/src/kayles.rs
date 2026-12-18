//! Kayles: a row of pins where a move knocks down one pin or two adjacent
//! pins. The reference example of a [`Component`].

use crate::{Component, cancel_pairs};

/// An unbroken row of `n` pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kayles(pub usize);

impl Component for Kayles {
    type Key = usize;

    fn key(&self) -> usize {
        self.0
    }

    fn options(&self) -> Vec<Vec<Self>> {
        let n = self.0;
        let mut options = Vec::new();
        for take in 1..=n.min(2) {
            let rest = n - take;
            // By symmetry the left part never needs to be the longer one.
            for left in 0..=rest / 2 {
                let mut parts: Vec<_> = [left, rest - left]
                    .into_iter()
                    .filter(|&pins| pins > 0)
                    .map(Kayles)
                    .collect();
                cancel_pairs(&mut parts);
                options.push(parts);
            }
        }
        options
    }

    fn weight(&self) -> usize {
        self.0
    }

    fn known_nimber(&self) -> Option<usize> {
        (self.0 <= 2).then_some(self.0)
    }

    fn nimber_bound(&self) -> usize {
        // Every move knocks down a pin, so no play lasts more than `n`
        // moves, and a nimber never exceeds the length of the longest play.
        self.0
    }
}
