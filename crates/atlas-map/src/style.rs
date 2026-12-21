//! How the map draws by zoom, the same in every theme (`src/web/mapStyle.ts`, `engine/gl.ts`):
//! line widths, when each class and tier appears, and how big a place's mark is.

/// Zoom from which each priority tier of places shows (`TIER_ZOOM` in the TS engine).
pub const TIER_ZOOM: [f64; 4] = [12.2, 12.6, 13.2, 14.4];
/// Tier-0 places turn from dots into blips here, a district's view.
pub const ICON_ZOOM: f64 = 13.0;
/// Every tier turns into blips here.
pub const ALL_ICONS_ZOOM: f64 = 15.6;
/// Results closer than this on screen (CSS px) gather into one disc, below [`CLUSTER_ZOOM`].
pub const CLUSTER_PX: f64 = 30.0;
pub const CLUSTER_ZOOM: f64 = 15.5;

/// Line width in CSS px by zoom, growing exponentially between stops like a road on a real map.
pub fn width_at(stops: &[(f64, f64)], zoom: f64) -> f64 {
    let Some(&(z0, w0)) = stops.first() else {
        return 0.0;
    };
    if zoom <= z0 {
        return w0;
    }
    for pair in stops.windows(2) {
        let ((z0, w0), (z1, w1)) = (pair[0], pair[1]);
        if zoom <= z1 {
            return w0 * (w1 / w0).powf((zoom - z0) / (z1 - z0));
        }
    }
    stops.last().map_or(0.0, |s| s.1)
}

/// `smoothstep(a, b, x)`.
pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A class of line: its widths by zoom, when it appears, and its casing.
#[derive(Clone, Copy, Debug)]
pub struct LineStyle {
    pub widths: &'static [(f64, f64)],
    pub min_zoom: f64,
    /// Dash period in CSS px (0 for solid).
    pub dash: f64,
    /// Extra width of the casing drawn under the fill, and the zoom it fades in at.
    pub casing: Option<(f64, f64)>,
    /// Width factor and the zoom of a faint wide glow under the fill.
    pub glow: Option<(f64, f64)>,
}

pub const COAST: LineStyle = LineStyle {
    widths: &[(9.0, 0.7), (14.0, 1.2), (18.0, 2.0)],
    min_zoom: 0.0,
    dash: 0.0,
    casing: None,
    glow: None,
};
/// Footpaths: a fine dash from the street view.
pub const PATH: LineStyle = LineStyle {
    widths: &[(14.5, 0.8), (16.0, 1.1), (18.0, 2.0), (19.5, 3.0)],
    min_zoom: 15.0,
    dash: 5.0,
    casing: None,
    glow: None,
};
pub const TRACK: LineStyle = LineStyle {
    widths: &[(13.5, 0.5), (15.0, 0.9), (17.0, 2.2), (19.5, 8.0)],
    min_zoom: 13.6,
    dash: 0.0,
    casing: None,
    glow: None,
};
/// Streets: hairlines at a district's view, then toward their true width (about 8 m) at the
/// street's (CSS px; a metre is 1.7 px at zoom 17).
pub const MINOR: LineStyle = LineStyle {
    widths: &[
        (12.2, 0.35),
        (13.0, 0.5),
        (14.0, 0.9),
        (15.0, 1.7),
        (16.0, 3.4),
        (17.0, 7.0),
        (18.0, 13.5),
        (19.5, 36.0),
    ],
    min_zoom: 12.4,
    dash: 0.0,
    casing: Some((1.4, 14.8)),
    glow: None,
};
/// Main roads (each carriageway of a divided one is its own line): thin and quiet over the
/// island, so they read as a network rather than spaghetti, then about 10 m wide.
pub const MAJOR: LineStyle = LineStyle {
    widths: &[
        (9.0, 0.45),
        (11.0, 0.6),
        (12.0, 0.8),
        (13.0, 1.2),
        (14.0, 1.8),
        (15.0, 2.8),
        (16.0, 5.2),
        (17.0, 10.0),
        (18.0, 19.0),
        (19.5, 50.0),
    ],
    min_zoom: 0.0,
    dash: 0.0,
    casing: Some((1.8, 13.6)),
    // A faint sodium glow under main roads at a district's view, gone by the street's.
    glow: Some((2.2, 12.0)),
};

/// How much of its full colour a road class shows at a zoom: majors start muted toward the
/// land (a network, not a highlighter) and reach full strength at a district's view; streets
/// follow a step later.
pub fn road_strength(class: crate::basemap::LineClass, zoom: f64) -> f64 {
    use crate::basemap::LineClass as L;
    match class {
        L::Major | L::MajorBridge => 0.5 + 0.5 * smoothstep(11.0, 14.0, zoom),
        L::Minor | L::MinorBridge => 0.55 + 0.45 * smoothstep(13.0, 15.5, zoom),
        _ => 1.0,
    }
}

/// Bridges and overpasses: drawn again over the ground's roads from this zoom, with a casing
/// and a shadow falling to the south-east, away from the light.
pub const BRIDGE_ZOOM: f64 = 12.8;
/// The bridge's shadow: its offset (CSS px, grows with the zoom) and its softness.
pub fn bridge_shadow(zoom: f64) -> (f64, f64) {
    let k = smoothstep(BRIDGE_ZOOM, 18.0, zoom);
    (1.0 + 3.0 * k, 1.5 + 3.0 * k)
}

/// How strongly the hillshade shows: gentle over the whole island, where it would read as
/// texture, fuller from a district's view.
pub fn relief_strength(zoom: f64) -> f64 {
    0.55 + 0.45 * smoothstep(11.5, 14.0, zoom)
}

/// Buildings fade in round this zoom; their outlines are drawn when seen from above.
pub const BUILDING_ZOOM: f64 = 15.0;

/// How far the buildings have faded in.
pub fn building_fade(zoom: f64) -> f64 {
    smoothstep(BUILDING_ZOOM - 0.6, BUILDING_ZOOM + 0.4, zoom)
}

/// How far the walls rise with the tilt (radians): flat footprints straight down, full height
/// from a third of the way to the steepest tilt.
pub fn building_rise(pitch: f64) -> f64 {
    smoothstep(0.08, 0.4, pitch)
}

/// A route: wider than a major road at every zoom so it reads over them, with a casing
/// (the web map drew 5 px over 9 px; this grows with the zoom like the roads).
pub const ROUTE: LineStyle = LineStyle {
    widths: &[
        (9.0, 2.6),
        (12.0, 3.6),
        (15.0, 5.0),
        (16.0, 7.0),
        (17.0, 12.5),
        (18.0, 21.0),
        (19.5, 54.0),
    ],
    min_zoom: 0.0,
    dash: 0.0,
    casing: Some((3.0, 0.0)),
    glow: None,
};

impl LineStyle {
    pub fn width(&self, zoom: f64) -> f64 {
        width_at(self.widths, zoom)
    }

    /// How far the class has faded in at this zoom.
    pub fn appear(&self, zoom: f64) -> f64 {
        smoothstep(self.min_zoom - 0.4, self.min_zoom + 0.1, zoom)
    }

    /// How far the casing has faded in.
    pub fn casing_fade(&self, zoom: f64) -> f64 {
        self.casing
            .map_or(0.0, |(_, at)| smoothstep(at - 0.5, at, zoom))
    }
}

/// The zoom from which a place of this tier shows; `early` tiers 0 and 1 show from the start.
pub fn tier_zoom(tier: u8, early: bool) -> f64 {
    if early && tier <= 1 {
        0.0
    } else {
        TIER_ZOOM[usize::from(tier.min(3))]
    }
}

/// Whether a place of this tier draws as a blip (plate and rim) rather than a dot.
pub fn is_blip(tier: u8, zoom: f64) -> bool {
    (tier == 0 && zoom >= ICON_ZOOM) || zoom > ALL_ICONS_ZOOM
}

/// A place's mark radius in CSS px at its own zoom, as a blip or as a dot, in step with the
/// point shader. A dot stays small at every zoom: it says "something here", the blips name it.
pub fn point_radius(tier: u8, zoom: f64, blip: bool) -> f64 {
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t.clamp(0.0, 1.0);
    match (tier == 0, blip) {
        (true, true) => mix(7.5, 12.5, (zoom - ICON_ZOOM) / 3.5),
        (true, false) => mix(2.6, 4.4, (zoom - 9.5) / 2.5),
        (false, true) => mix(8.0, 11.0, (zoom - ALL_ICONS_ZOOM) / 2.5),
        (false, false) => mix(2.2, 3.6, (zoom - 12.6) / 3.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_hold_at_the_ends_and_grow_between_stops() {
        assert_eq!(MAJOR.width(5.0), 0.45);
        assert_eq!(MAJOR.width(25.0), 50.0);
        assert!((MAJOR.width(12.0) - 0.8).abs() < 1e-9);
        let mid = MAJOR.width(13.5);
        assert!(mid > 1.2 && mid < 2.0);
    }

    #[test]
    fn the_hierarchy_holds_at_every_zoom() {
        for z in [12.5, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.5] {
            assert!(MAJOR.width(z) > MINOR.width(z), "major over minor at {z}");
            if z >= TRACK.min_zoom {
                assert!(MINOR.width(z) > TRACK.width(z), "minor over track at {z}");
            }
        }
        // At the street view a road is about its real width: a main road's carriageway ~6.5 m,
        // a street ~4 m either side of its centre line.
        let px_per_m = crate::camera::scale_at(17.0);
        assert!((MAJOR.width(17.0) / px_per_m - 6.5).abs() < 2.0);
        assert!((MINOR.width(17.0) / px_per_m - 4.2).abs() < 1.5);
        assert!(road_strength(crate::basemap::LineClass::Major, 11.0) < 0.6);
        assert_eq!(road_strength(crate::basemap::LineClass::Major, 15.0), 1.0);
    }

    #[test]
    fn buildings_rise_only_when_tilted_and_fade_in_at_the_street_view() {
        assert_eq!(building_rise(0.0), 0.0);
        assert_eq!(building_rise(0.9), 1.0);
        assert_eq!(building_fade(13.0), 0.0);
        assert_eq!(building_fade(16.0), 1.0);
    }

    #[test]
    fn a_route_is_wider_than_a_major_road_and_grows_with_the_zoom() {
        for zoom in [8.0, 11.0, 14.0, 17.0, 20.0] {
            assert!(ROUTE.width(zoom) > MAJOR.width(zoom), "at {zoom}");
        }
        assert!(ROUTE.width(16.0) > ROUTE.width(12.0));
        assert_eq!(
            ROUTE.casing_fade(9.0),
            1.0,
            "the casing shows from the island view"
        );
    }

    #[test]
    fn tiers_appear_in_order_and_early_layers_show_at_once() {
        assert!(tier_zoom(0, false) < tier_zoom(3, false));
        assert_eq!(tier_zoom(1, true), 0.0);
        assert_eq!(tier_zoom(2, true), TIER_ZOOM[2]);
    }

    #[test]
    fn highlights_become_blips_before_the_rest() {
        assert!(is_blip(0, 13.5) && !is_blip(1, 13.5) && is_blip(2, 16.0));
        assert!(point_radius(0, 14.0, true) > point_radius(2, 14.0, false));
        assert!(point_radius(2, 18.0, false) < 4.0, "a dot stays a dot");
    }
}
