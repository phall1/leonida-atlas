//! The theme contract (port of `test/theme.test.ts`): every theme file decodes against the
//! schema, every category's tone exists in every theme, text and the signal reach WCAG AA in
//! every theme, and the default (night) is the look the site had before themes, value for value.

use std::path::{Path, PathBuf};

use atlas_theme::contrast::{self, AA, AA_GRAPHIC};
use atlas_theme::{DEFAULT_THEME, REGISTRY, Rgba, Scheme, Theme, Tone, linear_to_srgb};
use serde::Deserialize;

fn themes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("themes")
}

fn night_json() -> serde_json::Value {
    serde_json::from_str(REGISTRY[0].1).unwrap()
}

/// `#rrggbb` of a linear-light palette colour.
fn hex(linear: [f32; 4]) -> String {
    let [r, g, b, _] = linear_to_srgb(linear).map(|c| f64::from(c) * 255.0);
    Rgba { r, g, b, a: 1.0 }.to_hex()
}

fn parse_edited(
    edit: impl FnOnce(&mut serde_json::Value),
) -> Result<Theme, atlas_theme::ThemeError> {
    let mut json = night_json();
    edit(&mut json);
    Theme::parse("edited", &json.to_string())
}

mod themes {
    use super::*;

    #[test]
    fn there_is_a_default_and_at_least_a_light_one() {
        let all = Theme::all();
        assert_eq!(all[0].id(), DEFAULT_THEME);
        assert!(all.iter().any(|t| t.scheme() == Scheme::Light));
        let mut ids: Vec<&str> = all.iter().map(Theme::id).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["contrast", "day", "night"]);
    }

    #[test]
    fn the_picker_order_is_the_default_then_by_name() {
        let names: Vec<&str> = Theme::all().iter().map(Theme::name).collect();
        assert_eq!(names, ["Night", "Day", "High contrast"]);
    }

    #[test]
    fn every_file_is_a_registered_valid_theme_named_for_its_id() {
        let mut files: Vec<String> = std::fs::read_dir(themes_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|f| f.ends_with(".json"))
            .collect();
        files.sort();
        let mut registered: Vec<String> = REGISTRY
            .iter()
            .map(|(id, _)| format!("{id}.json"))
            .collect();
        registered.sort();
        assert_eq!(
            files, registered,
            "every themes/*.json needs a line in REGISTRY"
        );
        for (id, json) in REGISTRY {
            let on_disk = std::fs::read_to_string(themes_dir().join(format!("{id}.json"))).unwrap();
            assert_eq!(&on_disk, json);
            assert_eq!(Theme::parse(id, json).unwrap().id(), *id);
        }
    }

    #[test]
    fn by_id_finds_each_and_only_shipped_themes() {
        for (id, _) in REGISTRY {
            assert_eq!(Theme::by_id(id).unwrap().id(), *id);
        }
        assert!(Theme::by_id("nope").is_none());
    }

    #[test]
    fn an_invalid_colour_does_not_decode() {
        let err = parse_edited(|j| j["ui"]["text"] = "papayawhip".into()).unwrap_err();
        assert!(err.to_string().contains("papayawhip"), "{err}");
    }

    #[test]
    fn unknown_and_missing_keys_do_not_decode() {
        assert!(parse_edited(|j| j["ui"]["sparkle"] = "#ffffff".into()).is_err());
        assert!(parse_edited(|j| _ = j["tones"].as_object_mut().unwrap().remove("bone")).is_err());
        assert!(parse_edited(|j| j["tones"]["teal"] = "#82b4af".into()).is_err());
        assert!(parse_edited(|j| _ = j.as_object_mut().unwrap().remove("world")).is_err());
    }

    #[test]
    fn out_of_range_values_do_not_decode() {
        assert!(parse_edited(|j| j["id"] = "Night".into()).is_err());
        assert!(parse_edited(|j| j["map"]["coast"]["opacity"] = 1.5.into()).is_err());
        assert!(parse_edited(|j| j["radius"]["tag"] = 0.into()).is_err());
        assert!(parse_edited(|j| j["motion"]["ease"] = "ease-in".into()).is_err());
        assert!(parse_edited(|j| j["world"]["fog"]["distance"] = 0.into()).is_err());
        assert!(parse_edited(|j| j["world"]["sky"][1]["elevation"] = (-30).into()).is_err());
    }

    #[test]
    fn a_theme_below_wcag_aa_does_not_load() {
        let err = parse_edited(|j| j["ui"]["muted"] = j["ui"]["sheet"].clone()).unwrap_err();
        assert!(err.to_string().contains("muted on sheet"), "{err}");
    }

    #[derive(Deserialize)]
    struct Atlas {
        layers: Vec<Item>,
        categories: Vec<Item>,
    }

    #[derive(Deserialize)]
    struct Item {
        id: String,
        tone: String,
        color: String,
    }

    fn atlas_items() -> Vec<Item> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/atlas.json");
        let atlas: Atlas = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        atlas.layers.into_iter().chain(atlas.categories).collect()
    }

    #[test]
    fn every_category_tone_exists_and_the_api_colour_is_the_tone_in_the_default_theme() {
        let items = atlas_items();
        assert!(!items.is_empty());
        let night = Theme::fallback().spec();
        for item in items {
            let tone = Tone::parse(&item.tone)
                .unwrap_or_else(|| panic!("{}: unknown tone {}", item.id, item.tone));
            assert_eq!(
                item.color.to_lowercase(),
                night.tones.get(tone).to_hex(),
                "{}",
                item.id
            );
        }
    }
}

mod wcag {
    use super::*;

    #[test]
    fn every_theme_reaches_aa() {
        for (id, json) in REGISTRY {
            let spec: atlas_theme::ThemeSpec = serde_json::from_str(json).unwrap();
            let misses: Vec<String> = contrast::shortfalls(&spec)
                .iter()
                .map(ToString::to_string)
                .collect();
            assert!(misses.is_empty(), "{id}: {misses:?}");
        }
    }

    #[test]
    fn text_tiers_on_every_surface() {
        for theme in Theme::all() {
            let ui = &theme.spec().ui;
            for bg in [ui.page, ui.sheet, ui.raised] {
                for fg in [
                    ui.text_strong,
                    ui.text,
                    ui.text2,
                    ui.text3,
                    ui.text_soft,
                    ui.muted,
                ] {
                    assert!(fg.contrast(bg) >= AA, "{}: {fg} on {bg}", theme.id());
                }
            }
            assert!(
                ui.subtle.contrast(ui.page) >= AA && ui.subtle.contrast(ui.sheet) >= AA,
                "{}: subtle",
                theme.id()
            );
        }
    }

    #[test]
    fn map_labels_on_land_and_water_over_their_halo() {
        for theme in Theme::all() {
            let map = &theme.spec().map;
            for (name, label) in map.labels.entries() {
                for ground in [map.land, map.water] {
                    let ratio = label.color.contrast(label.halo.flatten(ground));
                    assert!(ratio >= AA, "{}: {name} label {ratio:.2}", theme.id());
                }
            }
        }
    }

    #[test]
    fn the_signal() {
        for theme in Theme::all() {
            let (ui, map) = (&theme.spec().ui, &theme.spec().map);
            assert!(ui.signal.contrast(ui.page) >= AA, "{}", theme.id());
            assert!(ui.signal.contrast(ui.sheet) >= AA, "{}", theme.id());
            assert!(ui.on_signal.contrast(ui.signal) >= AA, "{}", theme.id());
            assert!(ui.signal.contrast(map.land) >= AA_GRAPHIC, "{}", theme.id());
            assert!(
                ui.signal.contrast(map.water) >= AA_GRAPHIC,
                "{}",
                theme.id()
            );
        }
    }

    #[test]
    fn tones_read_as_category_text_on_the_sheet() {
        for theme in Theme::all() {
            for (tone, color) in theme.spec().tones.iter() {
                assert!(
                    color.contrast(theme.spec().ui.sheet) >= AA_GRAPHIC,
                    "{}: tone {tone}",
                    theme.id()
                );
            }
        }
    }
}

mod night_is_the_look_before_themes {
    use super::*;

    #[test]
    fn the_page_tokens() {
        let json: serde_json::Value =
            serde_json::from_str(&Theme::fallback().rune_theme_json()).unwrap();
        let dark = &json["dark"];
        let want = [
            ("page", "#0b1311"),
            ("sheet", "#121b18"),
            ("raised", "#1b2622"),
            ("text", "#f1eadc"),
            ("muted", "#9ea89f"),
            ("signal", "#ffae1a"),
            ("on-signal", "#1a1204"),
            ("tone-brass", "#c4ab7c"),
            ("map-water", "#0a1416"),
            ("map-land", "#1a211d"),
            ("map-road", "#c79a5b"),
        ];
        for (key, hex) in want {
            assert_eq!(
                dark[key].as_str(),
                Some(format!("{hex}ff").as_str()),
                "{key}"
            );
        }
        assert_eq!(dark["rule"], "#f1eadc1f");
        assert_eq!(json["numbers"]["radius-sheet"], 20.0);
        assert_eq!(json["blend"]["over"], "page");
    }

    #[test]
    fn the_map_palette() {
        let map = Theme::fallback().map();
        let cover = map.cover;
        assert_eq!([hex(map.water), hex(map.land)], ["#0a1416", "#1a211d"]);
        assert_eq!(
            [
                hex(cover.urban),
                hex(cover.vegetation),
                hex(cover.sand),
                hex(cover.wetland)
            ],
            ["#212a26", "#162619", "#3a3527", "#13282a"]
        );
        let r = map.roads;
        assert_eq!(
            [
                hex(map.coast),
                hex(r.path),
                hex(r.track),
                hex(r.minor.fill),
                hex(r.major.fill)
            ],
            ["#3f6f6a", "#313d38", "#454534", "#3e4a45", "#a88450"]
        );
        assert!((map.coast[3] - 0.55).abs() < 1e-6);
        assert_eq!(
            [hex(r.minor.casing), hex(r.major.casing)],
            ["#11171f", "#0d1218"]
        );
        assert!((r.major_glow - 0.07).abs() < 1e-6);
        assert_eq!(
            [hex(map.route.fill), hex(map.route.casing)],
            ["#ffae1a", "#05090c"]
        );
        assert_eq!(hex(map.tone(Tone::Sage)), "#93b394");
        assert_eq!(map.labels.city.halo[3], 0.85);
    }

    #[test]
    fn the_ui_tokens_are_rune_colours() {
        let night = Theme::fallback();
        assert_eq!(night.ui().page, rune::Color::srgb(0x0b1311));
        assert_eq!(night.tone(Tone::Brass), rune::Color::srgb(0xc4ab7c));
        assert!((night.ui().rule.a - 0.12).abs() < 1e-6);
        assert_eq!(night.typography().size(2), 16.0);
        assert_eq!(night.typography().size(99), 72.0);
        assert_eq!(night.motion().ease, [0.2, 0.8, 0.2, 1.0]);
        assert_eq!(night.radii().plate, 6.0);
    }

    #[test]
    fn every_theme_names_the_faces_in_the_font_files() {
        // The families inside static/fonts/atlas-*-2.woff2 (pipeline/fonts/name.py).
        for t in Theme::all() {
            assert_eq!(t.typography().text_face(), "Atlas Text", "{}", t.id());
            assert_eq!(t.typography().display_face(), "Atlas Display", "{}", t.id());
        }
    }
}

mod applying_a_theme {
    use super::*;

    /// Port of the boot-script test: `?theme=`, else the saved choice, else the system's light
    /// preference, else night.
    #[test]
    fn the_start_theme() {
        let pick = |q, saved, light| Theme::pick(q, saved, light).id();
        assert_eq!(pick(None, None, false), "night");
        assert_eq!(pick(None, None, true), "day");
        assert_eq!(pick(None, Some("contrast"), true), "contrast");
        assert_eq!(pick(Some("day"), Some("contrast"), false), "day");
        assert_eq!(pick(Some("nope"), None, false), "night");
    }

    #[test]
    fn the_rune_theme_document_has_one_appearance() {
        for theme in Theme::all() {
            let json: serde_json::Value = serde_json::from_str(&theme.rune_theme_json()).unwrap();
            let (here, other) = if theme.is_dark() {
                ("dark", "light")
            } else {
                ("light", "dark")
            };
            assert!(json[here].as_object().unwrap().len() > 40, "{}", theme.id());
            assert!(json.get(other).is_none());
        }
    }

    #[cfg(feature = "rune-theme")]
    #[test]
    fn the_rune_theme_resolves_every_token() {
        for theme in Theme::all() {
            let rune_theme = theme.rune_theme();
            assert_eq!(rune_theme.authored("page"), Some(theme.ui().page));
            assert!(rune_theme.authored("tone-sage").is_some());
            assert_eq!(rune_theme.num("scale-0"), 12.0);
        }
    }
}

mod world {
    use super::*;

    #[test]
    fn sky_keys_are_hit_exactly_and_blend_between() {
        let world = Theme::fallback().world();
        for key in world.sky {
            let got = world.sky_at(key.elevation).light;
            assert!(
                got.iter().zip(key.light).all(|(a, b)| (a - b).abs() < 1e-6),
                "{got:?} vs {:?}",
                key.light
            );
        }
        let mid = world.sky_at(-5.0);
        assert!(mid.light[0] > world.sky[1].light[0] && mid.light[0] < world.sky[2].light[0]);
        assert_eq!(world.sky_at(-40.0).zenith, world.sky[0].zenith);
        assert_eq!(world.sky_at(120.0).zenith, world.sky[6].zenith);
    }

    #[test]
    fn the_world_is_linear_with_alpha_one() {
        let world = Theme::fallback().world();
        assert_eq!(world.water.deep, [0.003, 0.03, 0.065, 1.0]);
        assert_eq!(world.buildings.lit_window, [1.0, 0.76, 0.46, 1.0]);
        assert!((world.fog.density() - 1.0 / 30000.0).abs() < 1e-12);
    }
}
