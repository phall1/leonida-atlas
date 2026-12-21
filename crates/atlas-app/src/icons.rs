//! Category glyphs (port of `src/web/icons.ts`): one set of 24-unit line drawings, stroked in the
//! element's colour. Plus the few interface icons the panel uses.
use rune::Icon;
macro_rules! glyph {
    ($name:ident, $id:literal, $d:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 24.0, body: concat!(r#"<path fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" d=""#, $d, r#""/>"#) };
    };
}
glyph!(
    STAR,
    "star",
    "M12 3.6l2.5 5.3 5.8.7-4.3 4 1.1 5.8L12 16.6l-5.1 2.8 1.1-5.8-4.3-4 5.8-.7z"
);
glyph!(
    ROCKET,
    "rocket",
    "M12 3c2.6 2 4 5 4 8.2V15l2 2v3l-3.5-1.5h-5L6 20v-3l2-2v-3.8C8 8 9.4 5 12 3zM12 8.6a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2z"
);
glyph!(
    DOLLAR,
    "dollar",
    "M15.6 8.2c-.7-1.3-2-2-3.6-2-2 0-3.6 1.1-3.6 2.7 0 3.7 7.5 2 7.5 5.8 0 1.8-1.7 3-4 3-1.7 0-3.1-.7-3.8-2.1M12 3.8v2.4M12 17.7v2.5"
);
glyph!(
    SKULL,
    "skull",
    "M12 3.5a7.5 7.5 0 0 0-7.5 7.5c0 2.4 1.1 4.2 2.8 5.3V20h9.4v-3.7c1.7-1.1 2.8-2.9 2.8-5.3A7.5 7.5 0 0 0 12 3.5zM8.2 11.6a1.3 1.3 0 1 0 2.6 0 1.3 1.3 0 1 0-2.6 0zM13.2 11.6a1.3 1.3 0 1 0 2.6 0 1.3 1.3 0 1 0-2.6 0zM10.5 20v-2M13.5 20v-2"
);
glyph!(BAG, "bag", "M5.2 8h13.6l-1 12H6.2zM9 10V7a3 3 0 0 1 6 0v3");
glyph!(
    CUP,
    "cup",
    "M5 8h11v5a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 9.5h1.5a2.5 2.5 0 0 1 0 5H16M4 20.2h13"
);
glyph!(
    WRENCH,
    "wrench",
    "M14.6 4a5 5 0 0 0-4.7 6.8L4 16.7 7.3 20l5.9-5.9A5 5 0 0 0 20 9.4l-3 3-2.7-.7-.7-2.7 3-3a5 5 0 0 0-2-.6z"
);
glyph!(
    CAR,
    "car",
    "M4 16.5v-4l2-4.5h12l2 4.5v4zM4 16.5v2.2h2.6v-2.2M17.4 16.5v2.2H20v-2.2M4 12.5h16M7.6 14.6h.01M16.4 14.6h.01"
);
glyph!(
    BUS,
    "bus",
    "M6 3.5h12a1 1 0 0 1 1 1V17H5V4.5a1 1 0 0 1 1-1zM5 11h14M7.6 17v2.6M16.4 17v2.6M8.4 14h.01M15.6 14h.01"
);
glyph!(
    BALL,
    "ball",
    "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM3.5 12h17M12 3.5c2.4 2.3 3.6 5.3 3.6 8.5s-1.2 6.2-3.6 8.5M12 3.5C9.6 5.8 8.4 8.8 8.4 12s1.2 6.2 3.6 8.5"
);
glyph!(FLAG, "flag", "M6 21V3.8M6 4.5h11.5L15 8.7l2.5 4.2H6");
glyph!(ALERT, "alert", "M12 4l8.8 15.4H3.2zM12 10v4.4M12 17h.01");
glyph!(
    QUESTION,
    "question",
    "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM9.6 9.6a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1.1 1-1.1 1.8v.4M12 16.6h.01"
);
glyph!(
    PIN,
    "pin",
    "M12 21s-6.5-6.1-6.5-11a6.5 6.5 0 0 1 13 0c0 4.9-6.5 11-6.5 11zM12 7.6a2.4 2.4 0 1 0 0 4.8 2.4 2.4 0 0 0 0-4.8z"
);
glyph!(
    COLUMNS,
    "columns",
    "M3.5 9.5L12 4.2l8.5 5.3zM6.5 10v7.5M10 10v7.5M14 10v7.5M17.5 10v7.5M4.5 17.5h15M3.5 20.5h17"
);
glyph!(
    PAW,
    "paw",
    "M12 12.6c-2.7 0-4.8 2.9-4.8 4.9 0 1.5 1.2 2.4 2.7 2.4.9 0 1.3-.5 2.1-.5s1.2.5 2.1.5c1.5 0 2.7-.9 2.7-2.4 0-2-2.1-4.9-4.8-4.9zM4 10.6a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0zM7.8 6.2a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0zM13 6.2a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0zM16.8 10.6a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0z"
);
glyph!(
    CROSSHAIR,
    "crosshair",
    "M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM12 2.5v5M12 16.5v5M2.5 12h5M16.5 12h5"
);
glyph!(
    HOUSE,
    "house",
    "M3.8 11.2L12 4l8.2 7.2M6 9.5V20h12V9.5M10 20v-5.5h4V20"
);
glyph!(
    PLANE,
    "plane",
    "M10.4 3.8a1.6 1.6 0 0 1 3.2 0V9l7 4.4v2l-7-2.1v4.1l2 1.5v1.6L12 19.6l-3.6.9v-1.6l2-1.5v-4.1l-7 2.1v-2l7-4.4z"
);
glyph!(
    SAFE,
    "safe",
    "M4 4h16v13.5H4zM6.5 17.5V20M17.5 17.5V20M12 7.3a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM12 10.8h.01"
);
glyph!(
    GEM,
    "gem",
    "M6.5 4h11l3.5 5-9 11L3 9zM3 9h18M9.6 4L8.2 9 12 20l3.8-11-1.4-5"
);
glyph!(
    UFO,
    "ufo",
    "M12 6.5a4.5 4.5 0 0 0-4.4 3.6C4.8 10.7 3 11.8 3 13c0 2 4 3.5 9 3.5s9-1.5 9-3.5c0-1.2-1.8-2.3-4.6-2.9A4.5 4.5 0 0 0 12 6.5zM7.2 19.8l1-2.2M16.8 19.8l-1-2.2"
);

// Interface icons.
glyph!(
    SEARCH,
    "search",
    "M10.5 4a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13zM15.5 15.5 20 20"
);
glyph!(CLOSE, "close", "M6 6l12 12M18 6 6 18");
glyph!(
    SHARE,
    "share",
    "M12 3.5v11M7.8 7.6 12 3.4l4.2 4.2M5.5 11.5v6.6a2.4 2.4 0 0 0 2.4 2.4h8.2a2.4 2.4 0 0 0 2.4-2.4v-6.6"
);
glyph!(BACK, "back", "M15 5l-7 7 7 7");
glyph!(CHEVRON, "chevron", "M9 5l7 7-7 7");
glyph!(
    LOCATE,
    "locate",
    "M12 4v3M12 17v3M4 12h3M17 12h3M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z"
);
glyph!(
    CUBE,
    "cube",
    "M12 3.5l7.5 4.2v8.6L12 20.5l-7.5-4.2V7.7zM12 12l7.5-4.3M12 12v8.5M12 12 4.5 7.7"
);
glyph!(
    MAP,
    "map",
    "M9 4.5 3.5 6.5v13l5.5-2 6 2 5.5-2v-13l-5.5 2zM9 4.5v13M15 6.5v13"
);
glyph!(
    ROUTE,
    "route",
    "M6 18.5a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM18 9.5a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 16.5h6.5a3 3 0 0 0 0-6h-5a3 3 0 0 1 0-6H16"
);
glyph!(CHECK, "check", "M5 12.5l4.5 4.5L19 7.5");
glyph!(FILTER, "filter", "M4 7h16M7 12h10M10 17h4");
glyph!(PLUS, "plus", "M12 5.5v13M5.5 12h13");
glyph!(
    COMPARE,
    "compare",
    "M4.5 5h6v14h-6zM13.5 5h6v14h-6zM6.5 9h2M15.5 9h2M6.5 12.5h2M15.5 12.5h2"
);
glyph!(
    LIST,
    "list",
    "M8.5 6.5h11M8.5 12h11M8.5 17.5h11M4.5 6.5h.5M4.5 12h.5M4.5 17.5h.5"
);
glyph!(
    COMMAND,
    "command",
    "M9 9V6.5A2.5 2.5 0 1 0 6.5 9H9zm0 0h6m-6 0v6m6-6V6.5A2.5 2.5 0 1 1 17.5 9H15zm0 0v6m0 0h2.5a2.5 2.5 0 1 1-2.5 2.5V15zm0 0H9m0 0v2.5A2.5 2.5 0 1 1 6.5 15H9z"
);
glyph!(
    LAYERS,
    "layers",
    "M12 4 3.5 8.5 12 13l8.5-4.5zM3.5 12.5 12 17l8.5-4.5M3.5 16.5 12 21l8.5-4.5"
);
glyph!(
    CLOCK,
    "clock",
    "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM12 7.5V12l3 2"
);

/// A category's glyph: a sharper one for highlight categories, else its layer's.
pub fn glyph_for(category: &str, layer: &str) -> &'static Icon {
    match category {
        "gun-stores" => &CROSSHAIR,
        "keypad-safes" => &SAFE,
        "high-end-jewelry-stores" | "luxury-watches" | "kentons-treasures" => &GEM,
        "landmark-safehouses" | "purchasable-garages" => &HOUSE,
        "landmark-airports" => &PLANE,
        "landmark-racetracks" => &FLAG,
        "ufo-abduction" => &UFO,
        "presidential-bunkers" => &SKULL,
        _ => layer_glyph(layer),
    }
}

pub fn layer_glyph(layer: &str) -> &'static Icon {
    match layer {
        "collectibles" => &STAR,
        "stunts" => &ROCKET,
        "robberies" => &DOLLAR,
        "crime" => &SKULL,
        "shops" => &BAG,
        "food" => &CUP,
        "vehicle-services" => &WRENCH,
        "vehicles" => &CAR,
        "transit" => &BUS,
        "activities" => &BALL,
        "racing" => &FLAG,
        "encounters" => &ALERT,
        "mysteries" => &QUESTION,
        "landmarks" => &COLUMNS,
        "wildlife" => &PAW,
        _ => &PIN,
    }
}

/// The glyph of an answer ("Fastest cars", "Plan by chapter"), wherever it is offered.
pub fn intent_glyph(intent: crate::route::Intent) -> &'static Icon {
    use crate::route::Intent;
    match intent {
        Intent::Cars | Intent::BestCar => &CAR,
        Intent::Scores => &DOLLAR,
        Intent::Flamingos => &STAR,
        Intent::Plan => &FLAG,
    }
}
