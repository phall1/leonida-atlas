//! The renderers' palettes from the theme: atlas-theme is the one source of colour, and the
//! renderer crates take their own input types (they do not depend on atlas-theme).

use atlas_map::MapFonts;
use atlas_map::color::Rgba as MapRgba;
use atlas_map::palette::{LabelPaint, LabelPalette, MapPalette, RoadPaint};
use atlas_theme::{Theme, linear_to_srgb};
use atlas_world::WorldPalette;

/// A theme colour (linear light, straight alpha) as atlas-map's sRGB colour.
fn srgb(paint: [f32; 4]) -> MapRgba {
    let [r, g, b, a] = linear_to_srgb(paint);
    MapRgba { r, g, b, a }
}

/// The 2D map's palette in `theme`.
pub fn map_palette(theme: &Theme) -> MapPalette {
    let m = theme.map();
    let label = |p: atlas_theme::LabelPaint<[f32; 4]>| LabelPaint {
        color: srgb(p.color),
        halo: srgb(p.halo),
    };
    MapPalette {
        dark: theme.is_dark(),
        water: srgb(m.water),
        shallows: srgb(m.shallows),
        shoreline: srgb(m.shoreline),
        shoreline_strength: m.shoreline_strength,
        land: srgb(m.land),
        urban: srgb(m.cover.urban),
        vegetation: srgb(m.cover.vegetation),
        sand: srgb(m.cover.sand),
        wetland: srgb(m.cover.wetland),
        coast: srgb(m.coast),
        relief: if theme.is_dark() { 0.9 } else { 0.7 },
        building: MapRgba::hex(0),
        building_edge: MapRgba::hex(0),
        major: RoadPaint {
            color: srgb(m.roads.major.fill),
            casing: srgb(m.roads.major.casing),
        },
        major_glow: m.roads.major_glow,
        minor: RoadPaint {
            color: srgb(m.roads.minor.fill),
            casing: srgb(m.roads.minor.casing),
        },
        track: srgb(m.roads.track),
        path: srgb(m.roads.path),
        route: RoadPaint {
            color: srgb(m.route.fill),
            casing: srgb(m.route.casing),
        },
        labels: LabelPalette {
            city: label(m.labels.city),
            area: label(m.labels.area),
            minor: label(m.labels.minor),
            place: label(m.labels.place),
            result: label(m.labels.result),
        },
        plate: srgb(m.places.plate),
        edge: srgb(m.places.edge),
        rim: srgb(m.places.rim),
        shadow: srgb(m.places.shadow),
        selection: srgb(m.places.selection),
        signal: srgb(m.signal),
        on_signal: srgb(m.on_signal),
    }
    .with_buildings()
}

/// The faces the 2D map's labels are set in, from the theme's typography.
pub fn map_fonts(theme: &Theme) -> MapFonts {
    let ty = theme.typography();
    MapFonts {
        text: ty.text_family(),
        display: ty.display_family(),
    }
}

fn rgb(c: [f32; 4]) -> [f32; 3] {
    [c[0], c[1], c[2]]
}

fn pair(c: [[f32; 4]; 2]) -> [[f32; 3]; 2] {
    [rgb(c[0]), rgb(c[1])]
}

/// The 3D world's surface palette in `theme` (both linear light).
pub fn world_palette(theme: &Theme) -> WorldPalette {
    let w = theme.world();
    let (t, r, b) = (&w.terrain, &w.roads, &w.buildings);
    WorldPalette {
        scrub: pair(t.scrub),
        canopy: pair(t.canopy),
        marsh: pair(t.wetland),
        lawn: rgb(t.lawn),
        paving: pair(t.urban),
        beach: pair(t.sand),
        rock: pair(t.rock),
        shallow: rgb(w.water.shallow),
        deep: rgb(w.water.deep),
        walls: b.walls.map(rgb),
        roof: pair(b.roof),
        interior: rgb(b.interior),
        window_light: rgb(b.lit_window),
        asphalt: [rgb(r.street), rgb(r.highway)],
        dirt: rgb(r.track),
        concrete: rgb(r.structure),
        marking: rgb(r.edge_line),
        centre_line: rgb(r.centre_line),
        city_light: pair(t.city_lights),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_matches_the_maps_own_copy() {
        let ours = map_palette(Theme::by_id("night").unwrap());
        let theirs = MapPalette::night();
        let close = |a: MapRgba, b: MapRgba| {
            (a.r - b.r).abs() < 0.01
                && (a.g - b.g).abs() < 0.01
                && (a.b - b.b).abs() < 0.01
                && (a.a - b.a).abs() < 0.01
        };
        assert!(close(ours.water, theirs.water));
        assert!(close(ours.land, theirs.land));
        assert!(close(ours.major.color, theirs.major.color));
        assert!(close(ours.signal, theirs.signal));
        assert!(
            close(ours.route.color, theirs.route.color)
                && close(ours.route.casing, theirs.route.casing)
        );
        assert!(ours.dark);
        assert!(!map_palette(Theme::by_id("day").unwrap()).dark);
    }

    #[test]
    fn every_theme_converts() {
        for theme in Theme::all() {
            let w = world_palette(theme);
            assert!(w.deep.iter().all(|c| c.is_finite()));
        }
    }
}
