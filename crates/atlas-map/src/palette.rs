//! The map's colours. The app fills a [`MapPalette`] from `atlas-theme`; the defaults here mirror
//! the night and day themes (`src/theme/themes/*.json`, `map` and `ui.signal`) so the renderer
//! and its demo stand alone.

use crate::color::Rgba;

/// A road class's fill and the casing drawn under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadPaint {
    /// Opaque: already flattened over the land (`Rgba::over`).
    pub color: Rgba,
    pub casing: Rgba,
}

/// A label style's text and halo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelPaint {
    pub color: Rgba,
    pub halo: Rgba,
}

/// Label colours by style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelPalette {
    pub city: LabelPaint,
    pub area: LabelPaint,
    pub minor: LabelPaint,
    pub place: LabelPaint,
    pub result: LabelPaint,
}

/// Everything the map paints with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapPalette {
    /// Whether this is a dark palette (labels pick their weight from it).
    pub dark: bool,
    pub water: Rgba,
    /// The sea near land, and the light along the shoreline.
    pub shallows: Rgba,
    pub shoreline: Rgba,
    pub shoreline_strength: f32,
    pub land: Rgba,
    pub urban: Rgba,
    pub vegetation: Rgba,
    pub sand: Rgba,
    pub wetland: Rgba,
    /// The coastline stroke (with its own opacity).
    pub coast: Rgba,
    /// How strongly the terrain's hillshade lights and darkens the land (0 draws none).
    pub relief: f32,
    /// Recorded buildings: the roof (the footprint, seen from above) and the walls' and
    /// outline's colour. [`MapPalette::buildings`] derives them from the land and roads.
    pub building: Rgba,
    pub building_edge: Rgba,
    pub major: RoadPaint,
    /// A faint wide stroke under major roads (alpha; 0 draws none).
    pub major_glow: f32,
    pub minor: RoadPaint,
    pub track: Rgba,
    pub path: Rgba,
    /// A route: the signal, with a casing that parts it from the roads.
    pub route: RoadPaint,
    pub labels: LabelPalette,
    /// A blip's plate, a dot's edge, a marker's rim and shadow, and the selection ring.
    pub plate: Rgba,
    pub edge: Rgba,
    pub rim: Rgba,
    pub shadow: Rgba,
    pub selection: Rgba,
    /// What the player asked for (results, "you"), and text on it.
    pub signal: Rgba,
    pub on_signal: Rgba,
}

impl Default for MapPalette {
    fn default() -> Self {
        MapPalette::night()
    }
}

impl MapPalette {
    /// The night theme's map.
    pub fn night() -> MapPalette {
        let land = Rgba::hex(0x1a211d);
        let halo = |a| Rgba::rgb(8.0, 13.0, 12.0, a);
        MapPalette {
            dark: true,
            water: Rgba::hex(0x0a1416),
            shallows: Rgba::rgb(20.4, 56.1, 56.1, 1.0),
            shoreline: Rgba::rgb(25.5, 56.1, 51.0, 1.0),
            shoreline_strength: 0.42,
            land,
            urban: Rgba::hex(0x212a26),
            vegetation: Rgba::hex(0x162619),
            sand: Rgba::hex(0x3a3527),
            wetland: Rgba::hex(0x13282a),
            coast: Rgba::hexa(0x3f6f6a, 0.55),
            relief: 0.9,
            building: Rgba::hex(0x000000),
            building_edge: Rgba::hex(0x000000),
            major: RoadPaint {
                color: Rgba::hex(0xc79a5b).over(0.82, land),
                casing: Rgba::hex(0x0d1218),
            },
            major_glow: 0.07,
            minor: RoadPaint {
                color: Rgba::hex(0x3e4a45),
                casing: Rgba::hex(0x11171f),
            },
            track: Rgba::hex(0x4a4936).over(0.9, land),
            path: Rgba::hex(0x34403b).over(0.9, land),
            route: RoadPaint {
                color: Rgba::hex(0xffae1a),
                casing: Rgba::hex(0x05090c),
            },
            labels: LabelPalette {
                city: LabelPaint {
                    color: Rgba::hex(0xf1eadc),
                    halo: halo(0.85),
                },
                area: LabelPaint {
                    color: Rgba::hex(0xd9d3c5),
                    halo: halo(0.8),
                },
                minor: LabelPaint {
                    color: Rgba::hex(0x9ea89f),
                    halo: halo(0.74),
                },
                place: LabelPaint {
                    color: Rgba::hex(0xece5d7),
                    halo: halo(0.9),
                },
                result: LabelPaint {
                    color: Rgba::hex(0xf1eadc),
                    halo: halo(0.95),
                },
            },
            plate: Rgba::rgb(18.105, 27.03, 23.97, 1.0),
            edge: Rgba::rgb(6.885, 16.065, 20.91, 1.0),
            rim: Rgba::hex(0x0b1311),
            shadow: Rgba::rgb(4.0, 8.0, 16.0, 1.0),
            selection: Rgba::hex(0xf1eadc),
            signal: Rgba::hex(0xffae1a),
            on_signal: Rgba::hex(0x1a1204),
        }
        .with_buildings()
    }

    /// The day theme's map.
    pub fn day() -> MapPalette {
        let land = Rgba::hex(0xefe9dc);
        let halo = |a| Rgba::rgb(251.0, 248.0, 241.0, a);
        MapPalette {
            dark: false,
            water: Rgba::hex(0xa7c6c8),
            shallows: Rgba::hex(0xc6ddd9),
            shoreline: Rgba::hex(0xffffff),
            shoreline_strength: 0.2,
            land,
            urban: Rgba::hex(0xe3dccd),
            vegetation: Rgba::hex(0xd8e2c8),
            sand: Rgba::hex(0xeee1c0),
            wetland: Rgba::hex(0xcddfd5),
            coast: Rgba::hexa(0x6b9896, 0.7),
            relief: 0.7,
            building: Rgba::hex(0x000000),
            building_edge: Rgba::hex(0x000000),
            major: RoadPaint {
                color: Rgba::hex(0xe8b05a),
                casing: Rgba::hex(0xb88944),
            },
            major_glow: 0.0,
            minor: RoadPaint {
                color: Rgba::hex(0xffffff),
                casing: Rgba::hex(0xcbc2ae),
            },
            track: Rgba::hex(0xc2b48f).over(0.9, land),
            path: Rgba::hex(0xcdc3ae).over(0.9, land),
            route: RoadPaint {
                color: Rgba::hex(0xa14f00),
                casing: Rgba::hex(0xffffff),
            },
            labels: LabelPalette {
                city: LabelPaint {
                    color: Rgba::hex(0x141a17),
                    halo: halo(0.9),
                },
                area: LabelPaint {
                    color: Rgba::hex(0x2b332e),
                    halo: halo(0.85),
                },
                minor: LabelPaint {
                    color: Rgba::hex(0x4f5852),
                    halo: halo(0.8),
                },
                place: LabelPaint {
                    color: Rgba::hex(0x1d2420),
                    halo: halo(0.9),
                },
                result: LabelPaint {
                    color: Rgba::hex(0x0d110f),
                    halo: halo(0.95),
                },
            },
            plate: Rgba::hex(0xfbf8f1),
            edge: Rgba::hex(0xffffff),
            rim: Rgba::hex(0xffffff),
            shadow: Rgba::rgb(60.0, 48.0, 24.0, 1.0),
            selection: Rgba::hex(0x1d2420),
            signal: Rgba::hex(0xa14f00),
            on_signal: Rgba::hex(0xffffff),
        }
        .with_buildings()
    }

    /// Fills `building` and `building_edge` from the urban cover and the minor roads, so a
    /// theme needs no colour of its own for them: at night a roof is a step lighter than the
    /// block it stands on (toward the street's asphalt), by day a step darker (toward the
    /// street's kerb); its outline and walls lean toward the street's casing.
    pub fn with_buildings(mut self) -> MapPalette {
        let (toward, roof) = if self.dark {
            (self.minor.color, 0.62)
        } else {
            (self.minor.casing, 0.5)
        };
        self.building = toward.over(roof, self.urban);
        self.building_edge = self.minor.casing.over(0.55, self.building);
        self
    }

    /// The fill of a landcover class.
    pub fn cover(&self, class: crate::basemap::Cover) -> Rgba {
        use crate::basemap::Cover;
        match class {
            Cover::Urban => self.urban,
            Cover::Vegetation => self.vegetation,
            Cover::Sand => self.sand,
            Cover::Wetland => self.wetland,
        }
    }
}
