//! Labels over the world, as data the app draws with its own elements (port of the placement in
//! `src/world/labels.ts`): region names from afar, given way close up, placed greedily by
//! priority so none overlap; and how the building card words a height (`buildingText.ts`).

use crate::camera::{self, MapView, Vec3};
use crate::format::{HeightKind, Manifest};
use crate::scene::to_scene;

/// A box on screen: x, y, width, height in points.
pub type LabelBox = [f64; 4];

/// Empty space kept round every label, points.
const MARGIN: f64 = 3.0;
const REGION_HEIGHT: f64 = 24.0;
const REGION_SIZE: f64 = 13.0;
const REGION_TRACKING: f64 = 0.22;

pub fn overlaps(a: &LabelBox, b: &LabelBox) -> bool {
    a[0] < b[0] + b[2] + MARGIN
        && a[0] + a[2] + MARGIN > b[0]
        && a[1] < b[1] + b[3] + MARGIN
        && a[1] + a[3] + MARGIN > b[1]
}

/// Greedy placement: each candidate, best first, takes its box unless it overlaps one already
/// taken or one of the `blocked` boxes (the HUD).
pub fn declutter<T>(
    sorted: Vec<T>,
    max: usize,
    blocked: &[LabelBox],
    box_of: impl Fn(&T) -> LabelBox,
) -> Vec<T> {
    let mut placed: Vec<T> = Vec::new();
    for c in sorted {
        if placed.len() >= max {
            break;
        }
        let b = box_of(&c);
        if blocked.iter().any(|x| overlaps(&b, x))
            || placed.iter().any(|p| overlaps(&b, &box_of(p)))
        {
            continue;
        }
        placed.push(c);
    }
    placed
}

/// A place to label in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelSource {
    pub id: String,
    pub name: String,
    /// "region", or the place's kind.
    pub kind: String,
    pub rank: f64,
    pub position: Vec3,
}

/// A label placed on screen this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLabel {
    pub id: String,
    pub name: String,
    /// Where its anchor is, points from the slot's top left.
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub bounds: LabelBox,
}

/// The manifest's regions (not the state) as label sources, 30 m up.
pub fn region_labels(manifest: &Manifest) -> Vec<LabelSource> {
    manifest
        .regions
        .iter()
        .filter(|r| r.kind != "state")
        .map(|r| LabelSource {
            id: format!("region:{}", r.name),
            name: r.name.clone(),
            kind: r.kind.clone(),
            rank: r.importance,
            position: to_scene(r.x, r.y, 30.0),
        })
        .collect()
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A region label's width in points, estimated from its upper-case, tracked letters.
fn region_width(name: &str) -> f64 {
    let n = name.chars().count() as f64;
    (n * REGION_SIZE * 0.68 + n * REGION_SIZE * REGION_TRACKING)
        .ceil()
        .min(320.0)
}

/// Places region labels for `view` in a slot of `size` points: they show from afar (fading in
/// from 1.2 to 4 km up) and the lesser ones give way below 9 km; at most `max`, never under a
/// `blocked` box. `shown` are the ids placed last frame, kept ahead so labels don't flicker.
pub fn place_regions(
    sources: &[LabelSource],
    view: &MapView,
    size: [f64; 2],
    max: usize,
    blocked: &[LabelBox],
    shown: &[String],
) -> Vec<PlacedLabel> {
    let altitude = camera::eye(view)[1];
    let eye = camera::eye(view);
    let aspect = size[0] / size[1].max(1.0);
    let mut picked: Vec<(f64, PlacedLabel)> = sources
        .iter()
        .filter_map(|c| {
            let alpha = smooth(1200.0, 4000.0, altitude)
                * if c.rank >= 3.0 {
                    1.0
                } else {
                    smooth(5000.0, 9000.0, altitude)
                };
            if alpha <= 0.02 {
                return None;
            }
            let ([nx, ny], _) = camera::project(view, aspect, c.position)?;
            if nx.abs() > 1.1 || ny.abs() > 1.1 {
                return None;
            }
            let (x, y) = ((nx * 0.5 + 0.5) * size[0], (-ny * 0.5 + 0.5) * size[1]);
            let d = ((c.position[0] - eye[0]).powi(2)
                + (c.position[1] - eye[1]).powi(2)
                + (c.position[2] - eye[2]).powi(2))
            .sqrt();
            let bonus = if shown.contains(&c.id) { 120.0 } else { 0.0 };
            let w = region_width(&c.name);
            let bounds = [x - w / 2.0, y - REGION_HEIGHT / 2.0, w, REGION_HEIGHT];
            Some((
                1000.0 + c.rank * 100.0 - d / 100.0 + bonus,
                PlacedLabel {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    x,
                    y,
                    alpha,
                    bounds,
                },
            ))
        })
        .collect();
    picked.sort_by(|a, b| b.0.total_cmp(&a.0));
    declutter(picked, max, blocked, |p| p.1.bounds)
        .into_iter()
        .map(|p| p.1)
        .collect()
}

/// What the building card says about a building's height, by how it is known.
pub fn height_text(height: f64, kind: HeightKind) -> String {
    let m = if height >= 20.0 {
        format!("{}", height.round())
    } else {
        format!("{}", (height * 10.0).round() / 10.0)
    };
    match kind {
        HeightKind::Recorded => format!("{m} m tall, as recorded with its footprint."),
        HeightKind::Measured => format!("{m} m to the roof, measured in game: a rooftop point triangulated from two views (gtamaplib)."),
        HeightKind::Counterpart => format!("About {m} m: the height of the real building it is modelled on (gtadb's pairing; © OpenStreetMap contributors). An estimate."),
        HeightKind::Places => format!("At least {m} m: a place is recorded that high inside it."),
        HeightKind::Unknown => "Height unknown: no source records it, so it stands one storey, the least any building is.".into(),
    }
}

/// The status shown with a height.
pub fn height_status(kind: HeightKind) -> &'static str {
    match kind {
        HeightKind::Recorded => "recorded",
        HeightKind::Measured => "community-reported",
        HeightKind::Counterpart => "estimated",
        HeightKind::Places => "lower bound",
        HeightKind::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declutter_keeps_the_best_and_skips_overlaps_and_the_hud() {
        let boxes = vec![
            [0.0, 0.0, 50.0, 20.0],
            [10.0, 5.0, 50.0, 20.0],
            [200.0, 0.0, 50.0, 20.0],
            [400.0, 0.0, 50.0, 20.0],
        ];
        let placed = declutter(boxes, 10, &[[390.0, 0.0, 100.0, 100.0]], |b| *b);
        assert_eq!(
            placed,
            vec![[0.0, 0.0, 50.0, 20.0], [200.0, 0.0, 50.0, 20.0]]
        );
        assert_eq!(
            declutter(
                vec![[0.0, 0.0, 1.0, 1.0], [100.0, 0.0, 1.0, 1.0]],
                1,
                &[],
                |b| *b
            )
            .len(),
            1
        );
    }

    #[test]
    fn heights_say_how_they_are_known() {
        assert_eq!(
            height_text(123.4, HeightKind::Recorded),
            "123 m tall, as recorded with its footprint."
        );
        assert!(height_text(12.34, HeightKind::Places).starts_with("At least 12.3 m"));
        assert!(height_text(4.0, HeightKind::Unknown).starts_with("Height unknown"));
        assert_eq!(height_status(HeightKind::Counterpart), "estimated");
    }

    #[test]
    fn regions_show_from_afar_only() {
        let sources = vec![LabelSource {
            id: "region:a".into(),
            name: "Vice City".into(),
            kind: "city".into(),
            rank: 3.0,
            position: [0.0, 30.0, 0.0],
        }];
        let far = MapView {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            distance: 12000.0,
            heading: 0.0,
            pitch: 0.3,
            damping: 0.1,
        };
        assert_eq!(
            place_regions(&sources, &far, [1280.0, 800.0], 10, &[], &[]).len(),
            1
        );
        let near = MapView {
            distance: 300.0,
            ..far
        };
        assert!(place_regions(&sources, &near, [1280.0, 800.0], 10, &[], &[]).is_empty());
    }
}
