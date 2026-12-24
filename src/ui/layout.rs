//! Fits the thermostat to whatever tile it is given.
//!
//! Every arrangement below is a complete thermostat; they differ only in where the controls sit
//! and how much labelling they carry. [`Layout::fit`] walks from most to least spacious and takes
//! the first one that still leaves the dial a comfortable size, preferring whichever orientation
//! makes the dial bigger. Nothing on the main screen ever needs to scroll.

use iced::Size;

/// Largest dial worth drawing; past this it only gets harder to take in at a glance.
const MAX_DIAL: f32 = 640.0;
/// Smallest dial that earns the full labelled controls next to it.
const MIN_DIAL_WITH_FULL_DECK: f32 = 190.0;
/// Smallest dial that earns the icon-only controls next to it.
const MIN_DIAL_WITH_ICONS: f32 = 120.0;

/// Unscaled control metrics, shared with the widgets that draw them.
pub const MODE_BAR_HEIGHT: f32 = 50.0;
pub const TILE_HEIGHT: f32 = 66.0;
pub const DECK_GAP: f32 = 10.0;
pub const ICON_CELL: f32 = 42.0;
pub const ICON_GAP: f32 = 6.0;

const FULL_DECK_HEIGHT: f32 = MODE_BAR_HEIGHT + DECK_GAP + TILE_HEIGHT;
const FULL_DECK_MIN_WIDTH: f32 = 264.0;
const ICON_ROW_WIDTH: f32 = 6.0 * ICON_CELL + 5.0 * ICON_GAP;
const ICON_GRID_WIDTH: f32 = 3.0 * ICON_CELL + 2.0 * ICON_GAP;
const ICON_GRID_HEIGHT: f32 = 2.0 * ICON_CELL + ICON_GAP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Controls below the dial.
    Stacked,
    /// Controls to the right of the dial.
    Beside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deck {
    /// Labelled mode bar plus Eco and Fan tiles.
    Full,
    /// Six icon buttons: one row when stacked, a 3×2 grid when beside.
    Icons,
    /// No room: dial with − / + only. The keyboard still reaches everything.
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub direction: Direction,
    pub deck: Deck,
    pub dial: f32,
    pub deck_width: f32,
    pub gap: f32,
    pub scale: f32,
}

impl Layout {
    /// Picks the arrangement for a `space` that excludes the header and window padding.
    pub fn fit(space: Size) -> Self {
        let full = Self::best(space, Self::stacked_full(space), Self::beside_full(space));
        if let Some(layout) = full.filter(|l| l.dial >= MIN_DIAL_WITH_FULL_DECK) {
            return layout;
        }
        let icons = Self::best(space, Self::stacked_icons(space), Self::beside_icons(space));
        if let Some(layout) = icons.filter(|l| l.dial >= MIN_DIAL_WITH_ICONS) {
            return layout;
        }
        Self {
            direction: Direction::Stacked,
            deck: Deck::Hidden,
            dial: space.width.min(space.height).max(0.0),
            deck_width: 0.0,
            gap: 0.0,
            scale: 1.0,
        }
    }

    fn best(space: Size, stacked: Option<Self>, beside: Option<Self>) -> Option<Self> {
        match (stacked, beside) {
            (Some(s), Some(b)) => {
                // On a tie, follow the shape of the tile.
                let beside_wins =
                    b.dial > s.dial || (b.dial == s.dial && space.width > space.height);
                Some(if beside_wins { b } else { s })
            }
            (s, b) => s.or(b),
        }
    }

    fn stacked_full(space: Size) -> Option<Self> {
        let scale = (space.width / 440.0)
            .min(space.height / 640.0)
            .clamp(1.0, 1.3);
        let gap = 18.0 * scale;
        (space.width >= FULL_DECK_MIN_WIDTH).then(|| Self {
            direction: Direction::Stacked,
            deck: Deck::Full,
            dial: space
                .width
                .min(space.height - gap - FULL_DECK_HEIGHT * scale)
                .min(MAX_DIAL),
            deck_width: space.width.min(440.0 * scale),
            gap,
            scale,
        })
    }

    fn beside_full(space: Size) -> Option<Self> {
        let scale = (space.width / 960.0)
            .min(space.height / 560.0)
            .clamp(1.0, 1.3);
        let gap = (space.width * 0.05).clamp(20.0, 72.0);
        let deck_width = (space.width * 0.38).clamp(FULL_DECK_MIN_WIDTH, 380.0 * scale);
        (space.height >= FULL_DECK_HEIGHT * scale).then(|| Self {
            direction: Direction::Beside,
            deck: Deck::Full,
            dial: (space.width - deck_width - gap)
                .min(space.height)
                .min(MAX_DIAL),
            deck_width,
            gap,
            scale,
        })
    }

    fn stacked_icons(space: Size) -> Option<Self> {
        let gap = 10.0;
        (space.width >= ICON_ROW_WIDTH).then(|| Self {
            direction: Direction::Stacked,
            deck: Deck::Icons,
            dial: space.width.min(space.height - gap - ICON_CELL),
            deck_width: ICON_ROW_WIDTH,
            gap,
            scale: 1.0,
        })
    }

    fn beside_icons(space: Size) -> Option<Self> {
        let gap = 16.0;
        (space.height >= ICON_GRID_HEIGHT).then(|| Self {
            direction: Direction::Beside,
            deck: Deck::Icons,
            dial: (space.width - ICON_GRID_WIDTH - gap).min(space.height),
            deck_width: ICON_GRID_WIDTH,
            gap,
            scale: 1.0,
        })
    }

    /// Space the arrangement occupies, used to check that it fits.
    #[cfg(test)]
    fn footprint(&self) -> Size {
        let deck_height = match (self.deck, self.direction) {
            (Deck::Full, _) => FULL_DECK_HEIGHT * self.scale,
            (Deck::Icons, Direction::Stacked) => ICON_CELL,
            (Deck::Icons, Direction::Beside) => ICON_GRID_HEIGHT,
            (Deck::Hidden, _) => 0.0,
        };
        match self.direction {
            Direction::Stacked => Size::new(
                self.dial.max(self.deck_width),
                self.dial + self.gap + deck_height,
            ),
            Direction::Beside => Size::new(
                self.dial + self.gap + self.deck_width,
                self.dial.max(deck_height),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_size_fits_without_overflow() {
        for w in (80..=3840).step_by(20) {
            for h in (80..=2160).step_by(20) {
                let space = Size::new(w as f32, h as f32);
                let layout = Layout::fit(space);
                let used = layout.footprint();
                assert!(
                    used.width <= space.width + 0.5 && used.height <= space.height + 0.5,
                    "{layout:?} overflows {space:?}: {used:?}"
                );
                assert!(layout.dial > 0.0);
            }
        }
    }

    #[test]
    fn orientation_follows_the_tile() {
        let fit = |w, h| Layout::fit(Size::new(w, h));
        assert_eq!(fit(400.0, 600.0).direction, Direction::Stacked);
        assert_eq!(fit(1440.0, 840.0).direction, Direction::Beside);
        assert_eq!(fit(700.0, 380.0).direction, Direction::Beside);
        assert_eq!(fit(700.0, 1300.0).direction, Direction::Stacked);
    }

    #[test]
    fn controls_shed_labels_before_they_disappear() {
        let deck = |w, h| Layout::fit(Size::new(w, h)).deck;
        assert_eq!(deck(400.0, 600.0), Deck::Full);
        assert_eq!(deck(300.0, 280.0), Deck::Icons);
        assert_eq!(deck(330.0, 150.0), Deck::Icons);
        assert_eq!(deck(150.0, 150.0), Deck::Hidden);
    }

    #[test]
    fn a_bigger_tile_never_shrinks_the_controls() {
        // Growing in both directions must never drop back to a sparser deck.
        let rank = |d| match d {
            Deck::Full => 2,
            Deck::Icons => 1,
            Deck::Hidden => 0,
        };
        for ratio in [0.4_f32, 0.7, 1.0, 1.6, 2.5] {
            let mut previous = 0;
            for w in (100..2400).step_by(10) {
                let w = w as f32;
                let now = rank(Layout::fit(Size::new(w, w / ratio)).deck);
                assert!(now >= previous, "deck shrank at {w} wide, ratio {ratio}");
                previous = now;
            }
        }
    }
}
