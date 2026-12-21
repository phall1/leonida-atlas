//! How the marks move between frames: results flying out of a disc that splits and into one
//! that forms, a disc that goes shrinking away, and the selection's pulse. Pure state over
//! time (seconds), so it is tested without a GPU; `SceneGpu` turns it into mark instances.

use std::collections::HashMap;
use std::sync::Arc;

use crate::layout::FrameLayout;
use crate::scene::Marker;

/// Seconds a result takes to fly between its disc and its own place.
pub const SPLIT: f64 = 0.28;
/// Seconds a selection pulses for (three rings), and one ring's period.
pub const PULSE_FOR: f64 = 3.3;
pub const PULSE_PERIOD: f64 = 1.1;
/// Seconds the selection ring takes to settle round a newly opened place.
pub const SETTLE: f64 = 0.22;

/// DESIGN.md's transition curve, `cubic-bezier(.2, .8, .2, 1)`, near enough: a quick start
/// that settles without overshoot.
pub fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Where a result was drawn last frame: in a disc (keyed by its first member) or on its own.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    group: usize,
    at: [f64; 2],
}

/// A mark leaving: a single flying into a disc, or a disc that split, shrinking where it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ghost {
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Radius at the start (CSS px); it shrinks to 40% as it goes.
    pub radius: f64,
    /// Index into the scene's markers, for its colour.
    pub marker: usize,
    pub start: f64,
}

/// A mark to draw: world position (game metres), radius (CSS px) and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub at: [f64; 2],
    pub radius: f64,
    pub alpha: f64,
    pub marker: usize,
}

/// The marks' motion state.
#[derive(Default)]
pub struct MarkMotion {
    source: Option<Arc<[Marker]>>,
    drawn: Vec<Option<Drawn>>,
    /// Results flying from where they were: marker → (from, start).
    flights: HashMap<usize, ([f64; 2], f64)>,
    /// Discs growing in: key → start.
    born: HashMap<usize, f64>,
    ghosts: Vec<Ghost>,
    /// The selected place and since when.
    selected: Option<(u32, f64)>,
}

/// This frame's results: singles and discs where they stand now, ghosts on their way out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkFrame {
    pub singles: Vec<Placed>,
    pub discs: Vec<Placed>,
    pub ghosts: Vec<Placed>,
}

impl MarkMotion {
    /// Whether anything is still moving at `now`.
    pub fn animating(&self, now: f64) -> bool {
        !self.flights.is_empty()
            || !self.born.is_empty()
            || !self.ghosts.is_empty()
            || self
                .selected
                .is_some_and(|(_, since)| now - since < PULSE_FOR)
    }

    /// The selection's steady ring scale (0..1, settling in) and its pulse: a ring's growth
    /// (0..1) and opacity, while it pulses.
    pub fn selection(&mut self, id: Option<u32>, now: f64) -> Option<(f64, Option<(f64, f64)>)> {
        let id = id?;
        let since = match self.selected {
            Some((held, since)) if held == id => since,
            _ => {
                self.selected = Some((id, now));
                now
            }
        };
        let age = now - since;
        let settle = 0.6 + 0.4 * ease_out(age / SETTLE);
        let pulse = (age < PULSE_FOR).then(|| {
            let p = (age % PULSE_PERIOD) / PULSE_PERIOD;
            (ease_out(p), (1.0 - p).powi(2))
        });
        Some((settle, pulse))
    }

    /// Clears the selection's clock when nothing is selected.
    pub fn deselect(&mut self) {
        self.selected = None;
    }

    /// Steps the results to `now` given where this frame's layout puts them.
    pub fn step(&mut self, markers: &Arc<[Marker]>, layout: &FrameLayout, now: f64) -> MarkFrame {
        let fresh = !self
            .source
            .as_ref()
            .is_some_and(|held| Arc::ptr_eq(held, markers));
        if fresh {
            *self = MarkMotion {
                selected: self.selected,
                source: Some(Arc::clone(markers)),
                drawn: vec![None; markers.len()],
                ..MarkMotion::default()
            };
        }
        let own = |i: usize| [markers[i].x, markers[i].y];
        let mut now_drawn: Vec<Option<Drawn>> = vec![None; markers.len()];
        let mut frame = MarkFrame::default();
        let mut discs_now = HashMap::new();
        for d in &layout.markers.discs {
            let key = d.members.iter().copied().min().unwrap_or(0);
            discs_now.insert(key, ([d.x, d.y], d.radius));
            for &m in &d.members {
                now_drawn[m] = Some(Drawn {
                    group: key,
                    at: [d.x, d.y],
                });
            }
        }
        // Singles: fly out from the disc they were in.
        for s in &layout.markers.singles {
            let i = s.index;
            if let Some(prev) = self.drawn.get(i).copied().flatten()
                && (prev.group != i || is_disc(&self.drawn, i))
                && !fresh
            {
                self.flights.insert(i, (prev.at, now));
            }
            let target = own(i);
            let at = match self.flights.get(&i) {
                Some(&(from, start)) => {
                    let k = ease_out((now - start) / SPLIT);
                    [
                        from[0] + (target[0] - from[0]) * k,
                        from[1] + (target[1] - from[1]) * k,
                    ]
                }
                None => target,
            };
            now_drawn[i] = Some(Drawn { group: i, at });
            frame.singles.push(Placed {
                at,
                radius: 1.0,
                alpha: 1.0,
                marker: i,
            });
        }
        // Discs: grow in where they form; whatever was drawn apart before flies in as a ghost.
        let previous_discs: HashMap<usize, [f64; 2]> = self
            .drawn
            .iter()
            .flatten()
            .filter(|d| is_disc(&self.drawn, d.group))
            .map(|d| (d.group, d.at))
            .collect();
        for (&key, &(at, radius)) in &discs_now {
            if !fresh && !previous_discs.contains_key(&key) {
                self.born.entry(key).or_insert(now);
                for (m, prev) in self.drawn.iter().enumerate() {
                    let Some(prev) = prev else { continue };
                    if now_drawn[m].is_some_and(|d| d.group == key) && prev.at != at {
                        self.ghosts.push(Ghost {
                            from: prev.at,
                            to: at,
                            radius: if prev.group == m { 6.5 } else { radius },
                            marker: m,
                            start: now,
                        });
                    }
                }
            }
            let grow = self
                .born
                .get(&key)
                .map_or(1.0, |&start| 0.5 + 0.5 * ease_out((now - start) / SPLIT));
            frame.discs.push(Placed {
                at,
                radius: radius * grow,
                alpha: 1.0,
                marker: key,
            });
        }
        // Discs that split: a ghost shrinks where each stood.
        if !fresh {
            for (&key, &at) in &previous_discs {
                if !discs_now.contains_key(&key) {
                    self.ghosts.push(Ghost {
                        from: at,
                        to: at,
                        radius: 12.0,
                        marker: key,
                        start: now,
                    });
                }
            }
        }
        self.flights
            .retain(|_, &mut (_, start)| now - start < SPLIT);
        self.born.retain(|_, &mut start| now - start < SPLIT);
        self.ghosts.retain(|g| now - g.start < SPLIT);
        frame.ghosts = self
            .ghosts
            .iter()
            .map(|g| {
                let k = ease_out((now - g.start) / SPLIT);
                Placed {
                    at: [
                        g.from[0] + (g.to[0] - g.from[0]) * k,
                        g.from[1] + (g.to[1] - g.from[1]) * k,
                    ],
                    radius: g.radius * (1.0 - 0.6 * k),
                    alpha: 1.0 - k,
                    marker: g.marker,
                }
            })
            .collect();
        self.drawn = now_drawn;
        frame
    }
}

/// Whether `key` was drawn as a disc: some marker other than itself was in its group.
fn is_disc(drawn: &[Option<Drawn>], key: usize) -> bool {
    drawn
        .iter()
        .enumerate()
        .any(|(m, d)| m != key && d.is_some_and(|d| d.group == key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Disc, MarkerLayout, SingleMarker};

    fn markers() -> Arc<[Marker]> {
        (0..3)
            .map(|i| Marker {
                id: i,
                x: f64::from(i) * 100.0,
                y: 0.0,
                label: None,
                color: None,
            })
            .collect()
    }

    fn apart() -> FrameLayout {
        FrameLayout {
            markers: MarkerLayout {
                singles: (0..3)
                    .map(|i| SingleMarker {
                        index: i,
                        at: [0.0; 2],
                    })
                    .collect(),
                discs: vec![],
            },
            hidden: vec![],
        }
    }

    fn together() -> FrameLayout {
        FrameLayout {
            markers: MarkerLayout {
                singles: vec![],
                discs: vec![Disc {
                    members: vec![0, 1, 2],
                    at: [0.0; 2],
                    x: 100.0,
                    y: 0.0,
                    radius: 12.0,
                }],
            },
            hidden: vec![],
        }
    }

    #[test]
    fn a_disc_that_splits_sends_its_members_out_from_where_it_stood() {
        let m = markers();
        let mut motion = MarkMotion::default();
        motion.step(&m, &together(), 0.0);
        let f = motion.step(&m, &apart(), 1.0);
        assert!(motion.animating(1.0));
        // Every member starts at the disc's centre, and a ghost of the disc shrinks there.
        assert!(f.singles.iter().all(|s| s.at == [100.0, 0.0]), "{f:?}");
        assert_eq!(f.ghosts.len(), 1);
        let mid = motion.step(&m, &apart(), 1.0 + SPLIT / 2.0);
        assert!(mid.singles[0].at[0] < 100.0 && mid.singles[0].at[0] > 0.0);
        let end = motion.step(&m, &apart(), 1.0 + SPLIT + 0.01);
        assert_eq!(end.singles[0].at, [0.0, 0.0]);
        assert!(end.ghosts.is_empty() && !motion.animating(1.0 + SPLIT + 0.01));
    }

    #[test]
    fn results_that_gather_fly_into_a_growing_disc() {
        let m = markers();
        let mut motion = MarkMotion::default();
        motion.step(&m, &apart(), 0.0);
        let f = motion.step(&m, &together(), 1.0);
        assert_eq!(f.discs.len(), 1);
        assert!(f.discs[0].radius < 12.0, "it grows in");
        // Members 0 and 2 were apart from the centre; member 1 stood on it.
        assert_eq!(f.ghosts.len(), 2);
        let end = motion.step(&m, &together(), 2.0);
        assert_eq!(end.discs[0].radius, 12.0);
        assert!(end.ghosts.is_empty());
    }

    #[test]
    fn new_results_appear_in_place_and_a_steady_layout_stays_still() {
        let m = markers();
        let mut motion = MarkMotion::default();
        let f = motion.step(&m, &together(), 0.0);
        assert_eq!(f.discs[0].radius, 12.0, "no growth for a fresh set");
        motion.step(&m, &together(), 0.1);
        assert!(!motion.animating(0.1));
    }

    #[test]
    fn a_selection_settles_then_pulses_three_times_then_rests() {
        let mut motion = MarkMotion::default();
        let (settle, pulse) = motion.selection(Some(7), 10.0).unwrap();
        assert_eq!(settle, 0.6);
        assert!(pulse.is_some());
        let (settle, _) = motion.selection(Some(7), 10.5).unwrap();
        assert_eq!(settle, 1.0);
        assert!(motion.animating(12.0));
        let (_, pulse) = motion.selection(Some(7), 10.0 + PULSE_FOR + 0.1).unwrap();
        assert!(pulse.is_none() && !motion.animating(10.0 + PULSE_FOR + 0.1));
        // Another place starts again.
        let (settle, _) = motion.selection(Some(8), 20.0).unwrap();
        assert_eq!(settle, 0.6);
    }
}
