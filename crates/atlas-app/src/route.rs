//! Addresses: what a URL opens, and the URL for what is open. Pure, so it is tested.
//!
//! - `/` the map; `/?at=x,y,zoom,bearing,pitch` the map at a camera (atlas-world `handoff`).
//! - `/3d/` and `/3d/#x,z,distance,heading,pitch,hours` the 3D world.
//! - `/places/<id>` a place; `/<type path>/<key>` an entity (`/vehicles/thrax`).
//! - `/?q=…` a search, `/?intent=cars|scores|flamingos|plan[&chapter=n]` an answer,
//!   `/?place=<id>` the old place link.

use atlas_core::catalogue::{decode_component, path_segment, type_by_path, type_spec};
use atlas_world::handoff::{MapCamera2D, format_at, parse_at};

/// One of the four answers offered under the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Cars,
    Scores,
    Flamingos,
    Plan,
}

impl Intent {
    pub const ALL: [Intent; 4] = [
        Intent::Cars,
        Intent::Scores,
        Intent::Flamingos,
        Intent::Plan,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Intent::Cars => "cars",
            Intent::Scores => "scores",
            Intent::Flamingos => "flamingos",
            Intent::Plan => "plan",
        }
    }

    pub fn parse(id: &str) -> Option<Intent> {
        Intent::ALL.into_iter().find(|i| i.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            Intent::Cars => "Fastest cars",
            Intent::Scores => "Robbery targets",
            Intent::Flamingos => "Flamingos",
            Intent::Plan => "Plan by chapter",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    /// The map, at a camera when the link carries one.
    Map {
        at: Option<MapCamera2D>,
    },
    /// The 3D world; `hash` is the part after `#` (may be empty).
    World {
        hash: String,
    },
    Place {
        id: String,
    },
    /// An entity by id (`vehicle:thrax`).
    Entity {
        id: String,
    },
    Search {
        q: String,
    },
    Intent {
        intent: Intent,
        chapter: Option<u8>,
    },
}

impl Default for Route {
    fn default() -> Self {
        Route::Map { at: None }
    }
}

/// The path, query and hash of a URL, absolute or not.
fn split(url: &str) -> (&str, &str, &str) {
    let rest = url.find("://").map_or(url, |i| {
        let after = &url[i + 3..];
        after.find('/').map_or("/", |j| &after[j..])
    });
    let (rest, hash) = rest.split_once('#').unwrap_or((rest, ""));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    (if path.is_empty() { "/" } else { path }, query, hash)
}

/// A query parameter, decoded (`+` is a space).
pub fn param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('=').or(Some((pair, ""))))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| decode_component(&v.replace('+', " ")))
}

impl Route {
    pub fn parse(url: &str) -> Route {
        let (path, query, hash) = split(url);
        if path == "/3d" || path.starts_with("/3d/") {
            return Route::World {
                hash: hash.to_owned(),
            };
        }
        if let Some(route) = Route::from_path(path) {
            return route;
        }
        Route::from_query(query)
    }

    fn from_path(path: &str) -> Option<Route> {
        let trimmed = path.trim_matches('/');
        let (segment, key) = trimmed.split_once('/')?;
        let key = decode_component(key.trim_end_matches('/'));
        if key.is_empty() {
            return None;
        }
        if segment == "places" {
            return Some(Route::Place { id: key });
        }
        let spec = type_by_path(segment)?;
        Some(Route::Entity {
            id: format!("{}:{key}", spec.kind),
        })
    }

    fn from_query(query: &str) -> Route {
        let get = |k: &str| param(query, k).filter(|v| !v.trim().is_empty());
        if let Some(id) = get("place") {
            return Route::Place { id };
        }
        if let Some(intent) = get("intent").as_deref().and_then(Intent::parse) {
            let chapter = get("chapter")
                .and_then(|c| c.parse::<u8>().ok())
                .filter(|c| (1..=5).contains(c));
            return Route::Intent { intent, chapter };
        }
        if let Some(q) = get("q") {
            return Route::Search { q };
        }
        Route::Map {
            at: parse_at(get("at").as_deref()),
        }
    }

    /// The address bar's path for this route (same origin).
    pub fn to_url(&self) -> String {
        match self {
            Route::Map { at: None } => "/".to_owned(),
            Route::Map { at: Some(at) } => format!("/?at={}", format_at(at)),
            Route::World { hash } if hash.is_empty() => "/3d/".to_owned(),
            Route::World { hash } => format!("/3d/#{hash}"),
            Route::Place { id } => format!("/places/{}", path_segment(id)),
            Route::Entity { id } => entity_path(id),
            Route::Search { q } => format!("/?q={}", path_segment(q)),
            Route::Intent {
                intent: Intent::Plan,
                chapter: Some(c),
            } => format!("/?intent=plan&chapter={c}"),
            Route::Intent { intent, .. } => format!("/?intent={}", intent.id()),
        }
    }

    pub fn is_world(&self) -> bool {
        matches!(self, Route::World { .. })
    }
}

/// `vehicle:thrax` → `/vehicles/thrax`; an id of an unknown type keeps a query link.
pub fn entity_path(id: &str) -> String {
    match id
        .split_once(':')
        .and_then(|(kind, key)| Some((type_spec(kind)?, key)))
    {
        Some((spec, key)) => format!("/{}/{}", spec.path, path_segment(key)),
        None => format!("/?q={}", path_segment(id)),
    }
}

/// An absolute canonical URL (`https://gta.phall.io/vehicles/thrax`) as a same-origin path.
pub fn local_path(url: &str) -> String {
    let (path, query, _) = split(url);
    if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{query}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_and_camera() {
        assert_eq!(Route::parse("/"), Route::Map { at: None });
        assert_eq!(
            Route::parse("https://gta.phall.io/"),
            Route::Map { at: None }
        );
        let Route::Map { at: Some(at) } = Route::parse("/?at=100,-200,12.5,0.3,0.4") else {
            panic!()
        };
        assert_eq!((at.x, at.y, at.zoom), (100.0, -200.0, 12.5));
        assert_eq!(Route::parse("/?at=1,2,nope"), Route::Map { at: None });
        assert_eq!(
            Route::parse(&Route::Map { at: Some(at) }.to_url()),
            Route::Map { at: Some(at) }
        );
    }

    #[test]
    fn world_keeps_its_hash() {
        assert_eq!(
            Route::parse("/3d/#3900,600,1300,1.05,1.32,18.70"),
            Route::World {
                hash: "3900,600,1300,1.05,1.32,18.70".into()
            }
        );
        assert_eq!(
            Route::parse("/3d"),
            Route::World {
                hash: String::new()
            }
        );
        assert_eq!(
            Route::World {
                hash: String::new()
            }
            .to_url(),
            "/3d/"
        );
        assert_eq!(
            Route::World {
                hash: "1,2,3,0,1,12".into()
            }
            .to_url(),
            "/3d/#1,2,3,0,1,12"
        );
    }

    #[test]
    fn entity_and_place_paths() {
        assert_eq!(
            Route::parse("/vehicles/thrax"),
            Route::Entity {
                id: "vehicle:thrax".into()
            }
        );
        assert_eq!(
            Route::parse("https://gta.phall.io/vehicles/thrax/"),
            Route::Entity {
                id: "vehicle:thrax".into()
            }
        );
        assert_eq!(
            Route::parse("/places/gtadb:L12"),
            Route::Place {
                id: "gtadb:L12".into()
            }
        );
        assert_eq!(
            Route::parse("/places/a%20b"),
            Route::Place { id: "a b".into() }
        );
        assert_eq!(Route::Place { id: "a b".into() }.to_url(), "/places/a%20b");
        assert_eq!(
            Route::Entity {
                id: "vehicle:thrax".into()
            }
            .to_url(),
            "/vehicles/thrax"
        );
        // Unknown sections fall back to the map.
        assert_eq!(Route::parse("/nothing/here"), Route::Map { at: None });
        assert_eq!(
            local_path("https://gta.phall.io/robberies/x?y=1#z"),
            "/robberies/x?y=1"
        );
    }

    #[test]
    fn query_links() {
        assert_eq!(
            Route::parse("/?place=gtavimap:1"),
            Route::Place {
                id: "gtavimap:1".into()
            }
        );
        assert_eq!(
            Route::parse("/?q=fast+car"),
            Route::Search {
                q: "fast car".into()
            }
        );
        assert_eq!(
            Route::parse("/?q=caf%C3%A9"),
            Route::Search { q: "café".into() }
        );
        assert_eq!(
            Route::parse("/?intent=plan&chapter=3"),
            Route::Intent {
                intent: Intent::Plan,
                chapter: Some(3)
            }
        );
        assert_eq!(
            Route::parse("/?intent=plan&chapter=9"),
            Route::Intent {
                intent: Intent::Plan,
                chapter: None
            }
        );
        assert_eq!(Route::parse("/?intent=bogus"), Route::Map { at: None });
        assert_eq!(Route::parse("/?q=%20"), Route::Map { at: None });
        assert_eq!(
            Route::Search {
                q: "fast car".into()
            }
            .to_url(),
            "/?q=fast%20car"
        );
        assert_eq!(
            Route::Intent {
                intent: Intent::Plan,
                chapter: Some(2)
            }
            .to_url(),
            "/?intent=plan&chapter=2"
        );
    }
}
