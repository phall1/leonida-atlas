//! The phone's bottom sheet as numbers (port of `Sheet.ts` and `Swipe.ts`): three detents, where
//! a throw lands (UIKit's projection), the rubber band past the ends, and when a sideways swipe
//! dismisses. Pure, so it is tested; the view moves the sheet and Rune's springs settle it.

/// Where the sheet rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Snap {
    Peek,
    Half,
    Full,
}

pub const SNAPS: [Snap; 3] = [Snap::Peek, Snap::Half, Snap::Full];
/// Space left above the sheet at full, so the map is still there to grab.
pub const TOP_GAP: f32 = 56.0;
/// The half detent, as a share of the window.
pub const HALF: f32 = 0.56;
/// The visible height at peek: the handle, the search row and one row of suggestions.
pub const PEEK: f32 = 136.0;
/// The peek row's height inside [`PEEK`].
pub const PEEK_ROW: f32 = 44.0;
/// UIScrollView's normal deceleration rate, per millisecond.
const DECELERATION: f32 = 0.998;

/// The sheet's full height in a window `height` points tall.
pub fn sheet_height(height: f32) -> f32 {
    (height - TOP_GAP).max(PEEK)
}

/// How much of the sheet shows at a detent.
pub fn visible(snap: Snap, height: f32, peek: f32) -> f32 {
    let full = sheet_height(height);
    match snap {
        Snap::Full => full,
        Snap::Half => (height * HALF).round().min(full),
        Snap::Peek => peek.min(full),
    }
}

/// The sheet's offset down from full at a detent (what the view translates by).
pub fn offset(snap: Snap, height: f32, peek: f32) -> f32 {
    sheet_height(height) - visible(snap, height, peek)
}

/// Where momentum carries a release at `velocity` (points per second): UIKit's projection.
pub fn project(position: f32, velocity: f32) -> f32 {
    position + velocity / 1000.0 * DECELERATION / (1.0 - DECELERATION)
}

/// The detent a drag released at `position` (offset from full) with `velocity` lands on.
pub fn settle(position: f32, velocity: f32, height: f32, peek: f32) -> Snap {
    let target = project(position, velocity);
    let mut best = Snap::Peek;
    for s in SNAPS {
        if (offset(s, height, peek) - target).abs() < (offset(best, height, peek) - target).abs() {
            best = s;
        }
    }
    best
}

/// Past its ends the sheet gives less and less (`rubberClamp`): `x` beyond `[min, max]` moves
/// as UIKit's rubber band, `0.55` of the overshoot, shrinking with distance.
pub fn rubber(x: f32, min: f32, max: f32, dimension: f32) -> f32 {
    let band =
        |over: f32| (1.0 - 1.0 / (over * 0.55 / dimension.max(1.0) + 1.0)) * dimension.max(1.0);
    if x < min {
        min - band(min - x)
    } else if x > max {
        max + band(x - max)
    } else {
        x
    }
}

/// The next detent a tap on the handle goes to.
pub fn toggle(snap: Snap) -> Snap {
    if snap == Snap::Peek {
        Snap::Half
    } else {
        Snap::Peek
    }
}

/// Whether a sideways swipe of `dx` released at `velocity` (points per second) dismisses a card
/// `width` wide: flung its way, or past a third of the width and not flung back.
pub fn dismisses(dx: f32, velocity: f32, width: f32) -> bool {
    let flung = velocity.abs() > 500.0 && velocity.signum() == dx.signum();
    let far = dx.abs() > width / 3.0 && velocity.signum() != -dx.signum();
    flung || far
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: f32 = 800.0;

    #[test]
    fn detents_stack() {
        assert_eq!(offset(Snap::Full, H, PEEK), 0.0);
        assert!(offset(Snap::Half, H, PEEK) < offset(Snap::Peek, H, PEEK));
        assert_eq!(visible(Snap::Half, H, PEEK), 448.0);
        assert_eq!(visible(Snap::Peek, H, PEEK), PEEK);
    }

    #[test]
    fn a_still_release_lands_on_the_nearest_detent() {
        let half = offset(Snap::Half, H, PEEK);
        assert_eq!(settle(half + 20.0, 0.0, H, PEEK), Snap::Half);
        assert_eq!(settle(10.0, 0.0, H, PEEK), Snap::Full);
    }

    #[test]
    fn a_flick_carries_past_the_nearest() {
        let half = offset(Snap::Half, H, PEEK);
        // Flung down from half: lands at peek though it was released at half.
        assert_eq!(settle(half, 1500.0, H, PEEK), Snap::Peek);
        // Flung up from half: full.
        assert_eq!(settle(half, -1500.0, H, PEEK), Snap::Full);
    }

    #[test]
    fn rubber_band_gives_less_than_the_finger() {
        assert_eq!(rubber(50.0, 0.0, 100.0, 800.0), 50.0);
        let over = rubber(-200.0, 0.0, 100.0, 800.0);
        assert!(over < 0.0 && over > -200.0);
        assert!(rubber(400.0, 0.0, 100.0, 800.0) < 400.0);
    }

    #[test]
    fn swipes() {
        assert!(dismisses(150.0, 0.0, 360.0));
        assert!(dismisses(40.0, 900.0, 360.0));
        assert!(!dismisses(40.0, 100.0, 360.0));
        assert!(!dismisses(150.0, -900.0, 360.0));
        assert_eq!(toggle(Snap::Peek), Snap::Half);
        assert_eq!(toggle(Snap::Full), Snap::Peek);
    }
}
