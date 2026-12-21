//! The app's state and everything that changes it. Every query runs here, against the atlas in
//! memory; the view only reads. Handlers call these methods, so they are tested natively.

use std::sync::Arc;

use atlas_core::Atlas;
use atlas_core::model::{Category, Layer, Point};
use atlas_core::planner::{PlannerParams, PlannerResult, PlayerState};
use atlas_core::queries::PlaceHit;
use atlas_core::queries::entities::{EntityDetail, EntityPage, EntityQuery};
use atlas_core::queries::places::{NearbyParams, PlaceDetail};
use atlas_core::queries::route::{Route as Drive, RouteParams};
use atlas_core::queries::search::{SearchParams, SearchResult};
use atlas_core::queries::suggest::{SuggestParams, SuggestResult};
use atlas_map::{Bounds, Camera, Hit, MapEvent, MapLine, MapModel, Marker, Padding};
use atlas_theme::Theme;
use atlas_world::handoff::{self, MapCamera2D};
use atlas_world::{DOWNTOWN, WorldControls};
use rune::TextEdit;

use crate::format::{intent_for, places_of};
use crate::lists::{Compare, ListView, Palette};
use crate::platform::{self, keys};
use crate::route::{Intent, Route};
use crate::scene::MapData;
use crate::sheet::Snap;

/// Below this width the panel is a bottom sheet.
pub const DESKTOP_MIN_WIDTH: f32 = 640.0;
/// The desktop panel's width and margin.
pub const PANEL_W: f32 = 400.0;
pub const PANEL_MARGIN: f32 = 12.0;
/// The widest a comparison's panel grows (four columns), so the map keeps most of the screen.
const COMPARE_MAX_W: f32 = 880.0;
/// Recent searches kept.
const RECENT_MAX: usize = 6;
/// Collectible sets listed before "All".
pub const SETS_SHOWN: usize = 5;
pub const FLAMINGOS: &str = "cocaine-flamingos";
/// Planner rows per section.
const PLAN_LIMIT: f64 = 5.0;
/// How close and how tilted "See in 3D" opens the world over a record's place.
const SEE_IN_3D_ZOOM: f64 = 16.2;
const SEE_IN_3D_PITCH: f64 = 0.95;
/// How many of a ranking load in full, for their places on the map.
const PREVIEWS: usize = 8;
/// The middle of the island: a hunt is measured from here until the player says where they are.
const CENTRE: Point = Point {
    x: -3584.0,
    y: 768.0,
};

/// A piece of the work done ahead (`State::warm_step`).
enum Warm {
    /// Every name folded for matching (`State::entity_names`).
    Names,
    Letter(char),
    Records(&'static str),
}

impl Warm {
    /// The `i`th piece: the names, every list, then each letter and digit.
    fn nth(i: usize) -> Option<Warm> {
        const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
        let lists = crate::browse::LISTS;
        match i.checked_sub(1) {
            None => Some(Warm::Names),
            Some(l) if l < lists.len() => Some(Warm::Records(lists[l].kind)),
            Some(l) => LETTERS.chars().nth(l - lists.len()).map(Warm::Letter),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Map,
    World,
}

/// What the data is doing.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum Load {
    Loading(&'static str),
    Failed(String),
    Ready,
}

/// A place as its card shows it: the place, the entities that describe it, and a route there.
#[derive(Clone, Debug)]
pub struct PlaceSheet {
    pub detail: PlaceDetail,
    pub entities: Vec<EntityDetail>,
    pub preview: Option<Drive>,
}

/// A ranking: its page and the leaders in full (their places light the map).
#[derive(Clone, Debug)]
pub struct Ranking {
    pub intent: Intent,
    pub page: EntityPage,
    pub leaders: Vec<EntityDetail>,
}

/// What the panel shows.
#[derive(Clone, Debug)]
pub enum Panel {
    Home,
    Results,
    Place(Box<PlaceSheet>),
    Entity(Box<EntityDetail>),
    Ranking(Box<Ranking>),
    Plan(Box<PlannerResult>),
    Hunt,
    /// A whole type, filtered and sorted.
    List(Box<ListView>),
    /// Records side by side.
    Compare(Box<Compare>),
}

impl Panel {
    pub fn is_card(&self) -> bool {
        matches!(self, Panel::Place(_) | Panel::Entity(_))
    }
}

/// The answer to what is being typed, refreshed on every keystroke.
#[derive(Clone, Debug)]
pub struct Live {
    pub query: String,
    pub intent: Option<Intent>,
    pub search: SearchResult,
    pub suggest: SuggestResult,
    /// "… near me": sorted by distance from the player.
    pub near_me: bool,
    /// The lines the sidebar shows, ranked (`command::live_items`), and the focused row.
    pub items: Vec<crate::command::Item>,
    pub focus: usize,
}

pub struct State {
    pub theme: &'static Theme,
    pub load: Load,
    pub atlas: Option<Arc<Atlas>>,
    pub map_data: Option<Arc<MapData>>,
    /// Every record's name, folded once (the first search) for matching what is typed.
    pub entity_names: std::cell::OnceCell<Arc<[crate::fuzzy::Name]>>,
    pub map: MapModel,
    pub world: WorldControls,
    pub mode: Mode,
    pub search: TextEdit,
    pub live: Option<Live>,
    /// The answers to the last few queries, newest last, with where the player was: typing back
    /// over a query, or a letter typed again, answers without searching again.
    pub answered: Vec<(Option<Point>, Live)>,
    /// How far the work done ahead has got (`warm_step`).
    pub warmed: usize,
    pub panel: Panel,
    pub back: Vec<Panel>,
    pub sheet: Snap,
    /// The sheet's offset while a finger drags it (points from its resting place).
    pub sheet_drag: Option<f32>,
    pub found: Vec<String>,
    pub me: Option<Point>,
    pub picking_me: bool,
    pub route: Option<Drive>,
    /// The collectible set being hunted, its places by distance, and the one being routed to.
    pub hunt: Option<String>,
    pub hunt_hits: Vec<PlaceHit>,
    pub hunt_target: Option<String>,
    pub hidden: Vec<String>,
    pub chapter: u8,
    pub recent: Vec<String>,
    pub all_sets: bool,
    pub toast: Option<(String, f64)>,
    /// A deep link that waits for the data.
    pub pending: Option<Route>,
    pub window: [f32; 2],
    /// The island view last framed, while nothing has moved the map since (a resize reframes it).
    pub island: Option<Camera>,
    /// Whether the island may still be framed: false once a link placed the camera.
    pub frame_island: bool,
    /// The map size the island was last framed for.
    pub framed_for: Option<[f64; 2]>,
    /// Set by actions that move the address bar; the next handler turn pushes or replaces it.
    pub url: Option<(String, bool)>,
    /// A list's own filter field.
    pub list_search: TextEdit,
    /// Whether a list's filters are open (beside the list on desktop, in its place on phones).
    pub filters_open: bool,
    /// Records picked to compare (ids, one type).
    pub picked: Vec<String>,
    /// The record a list row is hovered or focused on: its places are picked out on the map.
    pub hover: Option<String>,
    /// The command palette, when open.
    pub palette: Option<Box<Palette>>,
    /// The palette's field.
    pub palette_edit: TextEdit,
    /// The palette's recent items, newest first: (title, sub, action key).
    pub palette_recent: Vec<(String, String, String)>,
    /// Each list's records and facets, built once.
    pub records: std::collections::HashMap<String, crate::lists::Records>,
    /// An action that waits for the player's position ("Route to the nearest ATM").
    pub after_me: Option<crate::command::Action>,
    /// The chrome's own state (`ui::chrome`).
    pub chrome: crate::ui::chrome::Chrome,
    /// A hunt's "Next" or the best car's route, waiting for the player's position.
    pub next_after_me: Option<crate::hunt::AfterMe>,
    /// Disclosures on cards that are open (their keys: "unknown/<id>", "sources/<id>").
    pub disclosed: Vec<String>,
    #[cfg(target_arch = "wasm32")]
    pub handle: Option<rune::AppHandle<State>>,
}

impl State {
    pub fn new(theme: &'static Theme, route: Route) -> State {
        let found: Vec<String> = platform::load_json(keys::FOUND, Vec::new());
        let me: Option<Point> = platform::load_json(keys::ME, None);
        let mut s = State {
            theme,
            load: Load::Loading("Loading the atlas"),
            atlas: None,
            map_data: None,
            entity_names: std::cell::OnceCell::new(),
            map: MapModel::default(),
            world: WorldControls::new(DOWNTOWN, handoff::DEFAULT_HOURS, Default::default()),
            mode: Mode::Map,
            search: TextEdit::new(""),
            live: None,
            answered: Vec::new(),
            warmed: 0,
            panel: Panel::Home,
            back: Vec::new(),
            sheet: Snap::Peek,
            sheet_drag: None,
            found,
            me,
            picking_me: false,
            route: None,
            hunt: None,
            hunt_hits: Vec::new(),
            hunt_target: None,
            hidden: platform::load_json(keys::HIDDEN, Vec::new()),
            chapter: platform::load_json(keys::CHAPTER, 1u8).clamp(1, 5),
            recent: platform::load_json(keys::RECENT, Vec::new()),
            all_sets: false,
            toast: None,
            pending: None,
            window: [1280.0, 800.0],
            island: None,
            frame_island: true,
            framed_for: None,
            url: None,
            list_search: TextEdit::new(""),
            filters_open: false,
            picked: Vec::new(),
            hover: None,
            palette: None,
            palette_edit: TextEdit::new(""),
            palette_recent: platform::load_json(keys::PALETTE, Vec::new()),
            records: std::collections::HashMap::new(),
            after_me: None,
            chrome: crate::ui::chrome::Chrome::default(),
            next_after_me: None,
            disclosed: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            handle: None,
        };
        s.map.scene.palette = crate::palette::map_palette(theme);
        s.map.scene.fonts = crate::palette::map_fonts(theme);
        s.open_route(route);
        s
    }

    pub fn is_desktop(&self) -> bool {
        self.window[0] >= DESKTOP_MIN_WIDTH
    }

    /// The desktop panel's width: wider for a comparison (a column per record), and with the
    /// filters beside a list, the room they take too (so the map keeps clear of both).
    pub fn panel_width(&self) -> f32 {
        match &self.panel {
            Panel::Compare(c) => (232.0 + 168.0 * c.items.len() as f32)
                .min(COMPARE_MAX_W)
                .min(self.window[0] - 2.0 * PANEL_MARGIN - 260.0)
                .max(PANEL_W),
            _ => PANEL_W,
        }
    }

    /// What the desktop's panels cover from the left, filters included.
    pub fn covered_width(&self) -> f32 {
        let filters = matches!(self.panel, Panel::List(_)) && self.filters_open;
        self.panel_width()
            + 2.0 * PANEL_MARGIN
            + if filters {
                crate::ui::list::FILTERS_W + PANEL_MARGIN
            } else {
                0.0
            }
    }

    // ------------------------------------------------------------ data

    /// The atlas arrived: build the map's data, then open whatever the link asked for.
    pub fn land(&mut self, atlas: Atlas) {
        let data = MapData::new(&atlas, self.theme);
        self.map.scene.points = Arc::clone(&data.points);
        self.map.scene.glyphs = Arc::clone(&data.glyphs);
        self.map.scene.regions = Arc::clone(&data.regions);
        self.map.scene.layers = data.layer_mask(&self.hidden);
        self.map.scene.early = self.early_mask();
        self.map_data = Some(Arc::new(data));
        self.atlas = Some(Arc::new(atlas));
        self.entity_names = std::cell::OnceCell::new();
        self.answered.clear();
        self.load = Load::Ready;
        if let Some(route) = self.pending.take() {
            self.open_route(route);
        }
        self.sync_map();
        self.warmed = 0;
        self.warm_later();
    }

    /// Queues the next piece of the work done ahead for a later turn of the event loop, so the
    /// pieces never share a task with each other or with what the player does.
    fn warm_later(&self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(handle) = &self.handle {
            // The pieces fill caches the view doesn't read: nothing to draw.
            handle.update_if(|s: &mut State, _| {
                s.warm_step();
                false
            });
        }
    }

    /// One piece of what the first search and the first list would otherwise do while the
    /// player waits: every name folded, a list's records, or a one-letter search (the costliest
    /// keystroke: thousands match). Each piece is a task of its own, well under a frame natively.
    /// Returns whether it did one; on the web the next is queued.
    pub fn warm_step(&mut self) -> bool {
        let Some(atlas) = self.atlas() else {
            return false;
        };
        let Some(piece) = Warm::nth(self.warmed) else {
            return false;
        };
        self.warmed += 1;
        match piece {
            Warm::Names => {
                self.entity_names();
            }
            Warm::Letter(c) => {
                self.answer(&atlas, &c.to_string());
            }
            Warm::Records(kind) => {
                self.records_for(kind);
            }
        }
        self.warm_later();
        true
    }

    pub fn land_basemap(&mut self, bytes: &[u8]) {
        match atlas_map::Basemap::from_bytes(bytes) {
            Ok(map) => {
                self.map.set_basemap(Arc::new(map));
                if matches!(self.panel, Panel::Home) {
                    self.reframe_island();
                } else {
                    self.refocus();
                }
            }
            Err(e) => platform::log(&format!("basemap: {e}")),
        }
    }

    /// Frames the whole island beside the panel, unless a link or the player has moved the map.
    fn reframe_island(&mut self) {
        let untouched = self.island.is_none_or(|i| same_view(&i, &self.map.camera));
        if !self.frame_island || !untouched || self.map.camera.width < 2.0 {
            return;
        }
        let Some(bounds) = self.map.scene.basemap.as_ref().map(|b| b.bounds) else {
            return;
        };
        let camera = self.map.camera.fit(&bounds, self.map.padding, 19.5);
        self.map.jump(camera);
        self.island = Some(self.map.camera);
    }

    /// Frames what is open, for when the map arrives after the card.
    fn refocus(&mut self) {
        if let Panel::Place(p) = &self.panel {
            let at = p.detail.hit.place.position.xy();
            let zoom = self.map.camera.zoom.max(15.0);
            self.map.padding = self.padding();
            self.map.fly_to(at.x, at.y, zoom, 0.0);
        } else {
            self.fit_markers();
        }
    }

    pub fn fail(&mut self, why: String) {
        platform::log(&why);
        self.load = Load::Failed(why);
    }

    pub(crate) fn atlas(&self) -> Option<Arc<Atlas>> {
        self.atlas.clone()
    }

    pub fn layers(&self) -> &[Layer] {
        self.atlas.as_ref().map_or(&[], |a| &a.data().layers)
    }

    pub fn categories(&self) -> &[Category] {
        self.atlas.as_ref().map_or(&[], |a| &a.data().categories)
    }

    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories().iter().find(|c| c.id == id)
    }

    pub fn layer(&self, id: &str) -> Option<&Layer> {
        self.layers().iter().find(|l| l.id == id)
    }

    // ------------------------------------------------------------ routes

    /// Opens what a URL names. Before the data is in, it waits.
    pub fn open_route(&mut self, route: Route) {
        if let Route::World { hash } = &route {
            let ground = self.world.ground.clone();
            self.world = WorldControls::from_hash(hash, DOWNTOWN, handoff::DEFAULT_HOURS, ground);
            self.mode = Mode::World;
            return;
        }
        self.mode = Mode::Map;
        if let Route::Map { at: Some(at) } = &route {
            self.map.jump(camera_of(at));
            self.frame_island = false;
        }
        if self.atlas.is_none() {
            self.pending = Some(route);
            return;
        }
        match route {
            Route::Map { .. } | Route::World { .. } => self.home(),
            Route::Place { id } => self.open_place(&id),
            Route::Entity { id } => self.open_entity(&id),
            Route::Search { q } => {
                self.search = TextEdit::new(&q);
                self.submit();
            }
            Route::Intent { intent, chapter } => {
                if let Some(c) = chapter {
                    self.chapter = c;
                }
                self.pick_intent(intent);
            }
            Route::List { query, sel } => {
                self.open_list(query);
                if let Some(id) = sel {
                    self.open_entity(&id);
                }
            }
            Route::Compare { ids } => {
                self.picked = ids;
                self.open_compare();
            }
        }
        self.url = None;
    }

    /// The route for what is open now.
    pub fn current_route(&self) -> Route {
        if self.mode == Mode::World {
            return Route::World {
                hash: self.world.hash().trim_start_matches('#').to_owned(),
            };
        }
        match &self.panel {
            Panel::Place(p) => Route::Place {
                id: p.detail.hit.place.id.clone(),
            },
            Panel::Entity(e) => match self.back.last() {
                Some(Panel::List(l)) => Route::List {
                    query: l.query.clone(),
                    sel: Some(e.entity.id.clone()),
                },
                _ => Route::Entity {
                    id: e.entity.id.clone(),
                },
            },
            Panel::List(l) => Route::List {
                query: l.query.clone(),
                sel: None,
            },
            Panel::Compare(c) => Route::Compare {
                ids: c.items.iter().map(|d| d.entity.id.clone()).collect(),
            },
            Panel::Ranking(r) => Route::Intent {
                intent: r.intent,
                chapter: r.intent.takes_chapter().then_some(self.chapter),
            },
            Panel::Plan(_) => Route::Intent {
                intent: Intent::Plan,
                chapter: Some(self.chapter),
            },
            Panel::Hunt if self.hunt.as_deref() == Some(FLAMINGOS) => Route::Intent {
                intent: Intent::Flamingos,
                chapter: None,
            },
            Panel::Results if !self.query().is_empty() => Route::Search { q: self.query() },
            _ => Route::Map { at: None },
        }
    }

    pub(crate) fn mark_url(&mut self, push: bool) {
        self.url = Some((self.current_route().to_url(), push));
    }

    // ------------------------------------------------------------ the panel

    pub(crate) fn show(&mut self, panel: Panel) {
        let previous = std::mem::replace(&mut self.panel, panel);
        if !matches!(previous, Panel::Home) {
            self.back.push(previous);
            self.back.truncate(16);
        }
        if !self.is_desktop() && self.sheet == Snap::Peek {
            self.sheet = Snap::Half;
        }
        self.sync_map();
    }

    pub fn home(&mut self) {
        self.panel = Panel::Home;
        self.hover = None;
        self.back.clear();
        self.live = None;
        self.search = TextEdit::new("");
        self.hunt = None;
        self.hunt_hits.clear();
        self.hunt_target = None;
        self.route = None;
        self.picking_me = false;
        self.sheet = Snap::Peek;
        self.sync_map();
        self.mark_url(false);
    }

    /// Escape, the edge swipe, a card's close: one step back.
    pub fn go_back(&mut self) -> bool {
        if self.palette.is_some() {
            self.palette = None;
            return true;
        }
        if self.picking_me {
            self.picking_me = false;
            return true;
        }
        if let Some(previous) = self.back.pop() {
            self.panel = previous;
            self.hover = None;
            self.sync_map();
            self.mark_url(false);
            return true;
        }
        if !matches!(self.panel, Panel::Home)
            || self.route.is_some()
            || self.hunt.is_some()
            || !self.query().is_empty()
        {
            self.home();
            return true;
        }
        false
    }

    pub fn can_go_back(&self) -> bool {
        self.picking_me
            || !self.back.is_empty()
            || !matches!(self.panel, Panel::Home)
            || self.route.is_some()
    }

    // ------------------------------------------------------------ search

    /// Every record's name, folded for matching (made the first time something is typed).
    pub(crate) fn entity_names(&self) -> &Arc<[crate::fuzzy::Name]> {
        self.entity_names.get_or_init(|| {
            self.atlas.as_ref().map_or_else(
                || Arc::from([]),
                |a| {
                    a.data()
                        .entities
                        .iter()
                        .map(|e| crate::fuzzy::Name::new(&e.name))
                        .collect()
                },
            )
        })
    }

    pub fn query(&self) -> String {
        self.search.text.trim().to_owned()
    }

    /// The text changed: answer it locally, at once.
    pub fn typed(&mut self) {
        let raw = self.search.text.clone();
        if raw.trim().is_empty() {
            self.live = None;
            if matches!(self.panel, Panel::Results) {
                self.panel = Panel::Home;
            }
            self.sync_map();
            return;
        }
        if self.live.as_ref().is_some_and(|l| l.query == raw) {
            return;
        }
        let Some(atlas) = self.atlas() else { return };
        self.live = Some(self.answer(&atlas, &raw));
        if !matches!(self.panel, Panel::Results) {
            self.back.clear();
            self.panel = Panel::Results;
        }
        if !self.is_desktop() && self.sheet == Snap::Peek {
            self.sheet = Snap::Half;
        }
        self.sync_map();
    }

    /// What `raw` answers where the player is: remembered when it was asked lately.
    fn answer(&mut self, atlas: &Atlas, raw: &str) -> Live {
        const KEPT: usize = 72;
        let me = self.me;
        if let Some(at) = self
            .answered
            .iter()
            .position(|(at, l)| *at == me && l.query == raw)
        {
            let kept = self.answered.remove(at);
            let answer = kept.1.clone();
            self.answered.push(kept);
            return answer;
        }
        let names = Arc::clone(self.entity_names());
        let answer = live(atlas, Some(&names), raw, me);
        if self.answered.len() == KEPT {
            // One letter is the costliest to answer again: those stay longest.
            let oldest = self
                .answered
                .iter()
                .position(|(_, l)| l.query.chars().count() > 1);
            self.answered.remove(oldest.unwrap_or(0));
        }
        self.answered.push((me, answer.clone()));
        answer
    }

    /// Enter: an answer when the words name one, else the results, remembered.
    pub fn submit(&mut self) {
        let q = self.query();
        if q.is_empty() {
            return;
        }
        if let Some(intent) = intent_for(&q) {
            self.pick_intent(intent);
            return;
        }
        if is_near_me(&q) && self.me.is_none() {
            self.picking_me = true;
            return;
        }
        self.remember(&q);
        self.typed();
        self.panel = Panel::Results;
        self.mark_url(false);
        self.fit_markers();
    }

    pub fn pick_recent(&mut self, q: &str) {
        self.search = TextEdit::new(q);
        self.submit();
    }

    fn remember(&mut self, q: &str) {
        let q = q.trim();
        if q.is_empty() {
            return;
        }
        self.recent.retain(|r| !r.eq_ignore_ascii_case(q));
        self.recent.insert(0, q.to_owned());
        self.recent.truncate(RECENT_MAX);
        platform::save_json(keys::RECENT, &self.recent);
    }

    // ------------------------------------------------------------ cards

    pub fn open_place(&mut self, id: &str) {
        let Some(atlas) = self.atlas() else { return };
        let Ok(detail) = atlas.place(id) else {
            self.toast(format!("No place {id}"));
            return;
        };
        if let Panel::Results = self.panel {
            let q = self.query();
            self.remember(&q);
        }
        let entities = entity_ids_for(&detail)
            .iter()
            .filter_map(|e| atlas.entity(e).ok())
            .collect();
        let p = detail.hit.place.position.xy();
        let preview = self
            .me
            .and_then(|me| atlas.route(&RouteParams { from: me, to: p }).ok());
        self.show(Panel::Place(Box::new(PlaceSheet {
            detail,
            entities,
            preview,
        })));
        let zoom = self.map.camera.zoom.max(15.0);
        self.map.padding = self.padding();
        self.map.fly_to(p.x, p.y, zoom, 0.9);
        self.mark_url(true);
    }

    pub fn open_entity(&mut self, id: &str) {
        let Some(atlas) = self.atlas() else { return };
        let Ok(detail) = atlas.entity(id) else {
            self.toast("Not in the atlas yet".to_owned());
            return;
        };
        self.show(Panel::Entity(Box::new(detail)));
        self.fit_markers();
        self.mark_url(true);
    }

    pub fn close_card(&mut self) {
        self.go_back();
    }

    /// Opens a card's disclosure, or shuts it.
    pub fn toggle_disclosed(&mut self, key: &str) {
        match self.disclosed.iter().position(|d| d == key) {
            Some(i) => {
                self.disclosed.remove(i);
            }
            None => self.disclosed.push(key.to_owned()),
        }
    }

    pub fn is_disclosed(&self, key: &str) -> bool {
        self.disclosed.iter().any(|d| d == key)
    }

    /// Opens the 3D world over a place: tilted, a few blocks across, at the world's hour, so the
    /// record stands among the recorded buildings. Back returns to the card.
    pub fn see_in_3d(&mut self, at: Point) {
        let height = f64::from(self.window[1]);
        let pose = handoff::world_view_of(
            &MapCamera2D {
                x: at.x,
                y: at.y,
                zoom: SEE_IN_3D_ZOOM,
                pitch: SEE_IN_3D_PITCH,
                bearing: self.map.camera.bearing,
            },
            height,
        );
        let hash = handoff::world_hash(&pose, self.world.hours);
        self.open_route(Route::World {
            hash: hash.trim_start_matches('#').to_owned(),
        });
        self.mark_url(true);
    }

    // ------------------------------------------------------------ answers

    pub fn pick_intent(&mut self, intent: Intent) {
        let Some(atlas) = self.atlas() else { return };
        self.live = None;
        self.search = TextEdit::new("");
        self.back.clear();
        match intent {
            Intent::Flamingos => {
                self.start_hunt(FLAMINGOS);
                return;
            }
            Intent::Plan => {
                let plan = plan(&atlas, self.chapter);
                self.panel = Panel::Home;
                self.show(Panel::Plan(Box::new(plan)));
                self.fit_markers();
            }
            Intent::BestCar => {
                let ranking = crate::best::ranking(&atlas, self.chapter);
                self.panel = Panel::Home;
                self.show(Panel::Ranking(Box::new(ranking)));
                self.fit_markers();
            }
            Intent::Cars | Intent::Scores => {
                let ranking = ranking(&atlas, intent);
                self.panel = Panel::Home;
                self.show(Panel::Ranking(Box::new(ranking)));
                self.fit_markers();
            }
        }
        self.mark_url(false);
    }

    pub fn pick_chapter(&mut self, chapter: u8) {
        let Some(atlas) = self.atlas() else { return };
        self.chapter = chapter.clamp(1, 5);
        platform::save_json(keys::CHAPTER, &self.chapter);
        match &mut self.panel {
            Panel::Plan(p) => **p = plan(&atlas, self.chapter),
            Panel::Ranking(r) if r.intent == Intent::BestCar => {
                **r = crate::best::ranking(&atlas, self.chapter);
            }
            _ => {}
        }
        self.sync_map();
        self.mark_url(false);
    }

    // ------------------------------------------------------------ hunts

    pub fn start_hunt(&mut self, category: &str) {
        let Some(atlas) = self.atlas() else { return };
        let from = self.me.unwrap_or(CENTRE);
        self.hunt_hits = atlas.nearby(&NearbyParams {
            x: from.x,
            y: from.y,
            radius: Some(40000.0),
            layer: None,
            category: Some(category.to_owned()),
            limit: Some(200.0),
        });
        self.hunt = Some(category.to_owned());
        self.hunt_target = None;
        self.route = None;
        self.panel = Panel::Home;
        self.back.clear();
        self.show(Panel::Hunt);
        self.fit_markers();
        self.mark_url(false);
    }

    pub fn is_found(&self, id: &str) -> bool {
        self.found
            .iter()
            .any(|f| f.rsplit_once('|').is_some_and(|(_, p)| p == id))
    }

    pub fn found_in(&self, category: &str) -> usize {
        self.found
            .iter()
            .filter(|f| f.split_once('|').is_some_and(|(c, _)| c == category))
            .count()
    }

    pub fn toggle_found(&mut self, id: &str, category: &str) {
        let entry = format!("{category}|{id}");
        if let Some(i) = self.found.iter().position(|f| *f == entry) {
            self.found.remove(i);
        } else {
            self.found.push(entry);
            if self.hunt_target.as_deref() == Some(id) {
                self.hunt_target = None;
                self.route = None;
                self.next_after_found(id);
            }
        }
        platform::save_json(keys::FOUND, &self.found);
        self.sync_map();
    }

    /// Routes to the nearest place of the hunt not yet found.
    pub fn hunt_nearest(&mut self) {
        let Some(me) = self.me else {
            self.next_after_me = Some(crate::hunt::AfterMe::HuntNext);
            self.picking_me = true;
            self.toast("Tap the map where you are".to_owned());
            return;
        };
        let next = self
            .hunt_hits
            .iter()
            .filter(|h| !self.is_found(&h.place.id))
            .min_by(|a, b| {
                dist(a.place.position.xy(), me).total_cmp(&dist(b.place.position.xy(), me))
            });
        let Some(next) = next.map(|h| (h.place.id.clone(), h.place.position.xy())) else {
            return;
        };
        self.hunt_target = Some(next.0);
        self.route_to(next.1);
    }

    // ------------------------------------------------------------ position and routes

    pub fn toggle_pick_me(&mut self) {
        self.picking_me = !self.picking_me;
    }

    pub fn place_me(&mut self, at: Point) {
        self.me = Some(at);
        self.picking_me = false;
        platform::save_json(keys::ME, &self.me);
        if let Some(category) = self.hunt.clone() {
            self.start_hunt(&category);
        }
        if let Some(action) = self.after_me.take() {
            self.run_action(action);
        }
        self.resume_after_me();
        if let Some(live) = &self.live
            && live.near_me
        {
            let q = self.search.text.clone();
            self.live = None;
            self.search = TextEdit::new(&q);
            self.typed();
        }
        self.sync_map();
    }

    pub fn route_to(&mut self, to: Point) {
        let Some(atlas) = self.atlas() else { return };
        let Some(me) = self.me else {
            self.picking_me = true;
            self.toast("Tap the map where you are".to_owned());
            return;
        };
        match atlas.route(&RouteParams { from: me, to }) {
            Ok(r) => {
                let ends = [me, to].into_iter();
                let b = bounds_of(ends.chain(r.path.iter().map(|v| Point { x: v.0, y: v.1 })));
                self.route = Some(r);
                self.sync_map();
                self.map.padding = self.padding();
                self.map.fit(&b, 200.0, 16.5, 1.0);
            }
            Err(e) => {
                self.toast(e.to_string());
                self.sync_map();
            }
        }
    }

    pub fn end_route(&mut self) {
        self.route = None;
        self.hunt_target = None;
        self.sync_map();
    }

    // ------------------------------------------------------------ layers and theme

    pub fn toggle_layer(&mut self, id: &str) {
        if let Some(i) = self.hidden.iter().position(|h| h == id) {
            self.hidden.remove(i);
        } else {
            self.hidden.push(id.to_owned());
        }
        self.store_layers();
    }

    pub fn set_all_layers(&mut self, on: bool) {
        self.hidden = if on {
            Vec::new()
        } else {
            self.layers().iter().map(|l| l.id.clone()).collect()
        };
        self.store_layers();
    }

    fn store_layers(&mut self) {
        platform::save_json(keys::HIDDEN, &self.hidden);
        if let Some(data) = &self.map_data {
            self.map.scene.layers = data.layer_mask(&self.hidden);
        }
        self.map.scene.early = self.early_mask();
    }

    /// When the player narrowed the map to a few layers, their places show from the island view.
    fn early_mask(&self) -> u32 {
        if self.hidden.is_empty() {
            0
        } else {
            self.map.scene.layers
        }
    }

    pub fn pick_theme(&mut self, id: &str) {
        let Some(theme) = Theme::by_id(id) else {
            return;
        };
        self.theme = theme;
        self.chrome.theme_explicit = true;
        platform::save(keys::THEME, id);
        self.map.scene.palette = crate::palette::map_palette(theme);
        self.map.scene.fonts = crate::palette::map_fonts(theme);
        if let Some(atlas) = &self.atlas {
            let data = MapData::new(atlas, theme);
            self.map.scene.points = Arc::clone(&data.points);
            self.map.scene.glyphs = Arc::clone(&data.glyphs);
            self.map_data = Some(Arc::new(data));
        }
    }

    /// Shares a link (the system sheet where there is one, else the clipboard) and says so.
    pub fn share(&mut self, title: &str, path: &str) {
        let url = format!("{}{path}", platform::origin());
        #[cfg(target_arch = "wasm32")]
        {
            let Some(handle) = self.handle.clone() else {
                return;
            };
            platform::share(title, &url, move |said| {
                handle.update(move |s: &mut State, _| s.toast(said.to_owned()))
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        platform::share(title, &url, |_| {});
    }

    pub fn toast(&mut self, text: String) {
        self.toast = Some((text, platform::now_ms() + 2400.0));
    }

    // ------------------------------------------------------------ the map

    /// Lands the map's taps.
    pub fn map_events(&mut self, events: Vec<MapEvent>) -> bool {
        let mut changed = false;
        for event in events {
            let MapEvent::Tap { hit, x, y } = event else {
                continue;
            };
            changed = true;
            if self.picking_me {
                self.place_me(Point { x, y });
                continue;
            }
            match hit {
                Some(Hit::Point(id) | Hit::Marker(id)) => self.open_index(id),
                Some(Hit::Disc(b)) => self.map.fit(&b, 120.0, 17.0, 0.8),
                None => {}
            }
        }
        changed
    }

    fn open_index(&mut self, index: u32) {
        let Some(id) = self
            .atlas
            .as_ref()
            .and_then(|a| a.data().places.get(index as usize))
            .map(|p| p.id.clone())
        else {
            return;
        };
        self.open_place(&id);
    }

    /// The camera keeps what the panel covers clear: the side panel on desktop, the sheet on phones.
    pub fn set_window(&mut self, w: f32, h: f32) {
        self.window = [w, h];
        self.frame();
    }

    /// The map's padding for the panel as it stands: the side panel, or the sheet up to half.
    fn padding(&self) -> Padding {
        if self.is_desktop() {
            return Padding::new(28.0, 28.0, 28.0, f64::from(self.covered_width() + 16.0));
        }
        let snap = if self.sheet == Snap::Peek {
            Snap::Peek
        } else {
            Snap::Half
        };
        Padding::new(
            64.0,
            6.0,
            f64::from(crate::sheet::visible(
                snap,
                self.window[1],
                crate::sheet::PEEK,
            )) + 12.0,
            6.0,
        )
    }

    /// Every frame: keeps the padding in step with the panel, and the island framed in it until
    /// something moves the map. Returns whether anything changed.
    pub fn frame(&mut self) -> bool {
        let padding = self.padding();
        let size = [self.map.camera.width, self.map.camera.height];
        if self.map.padding == padding && self.framed_for == Some(size) {
            return false;
        }
        self.map.padding = padding;
        if matches!(self.panel, Panel::Home) {
            self.reframe_island();
        }
        self.framed_for = Some(size);
        true
    }

    /// What the map marks, from what is open: the place, an entity's places, a ranking's leaders,
    /// the results, or the hunt. All are what the player asked for, so all are in the signal colour.
    pub fn sync_map(&mut self) {
        let markers = self.markers();
        self.map.scene.dim =
            !markers.is_empty() || self.route.is_some() || matches!(self.panel, Panel::Plan(_));
        self.map.scene.selected = match &self.panel {
            Panel::Place(p) => self.index_of(&p.detail.hit.place.id),
            _ => self.hover_place(),
        };
        self.map.scene.markers = markers.into();
        let routes = self.route_lines();
        if *self.map.scene.routes != *routes {
            self.map.scene.routes = routes.into();
        }
    }

    /// The planned route's path as the map's line (the hunt's route to the nearest is the same
    /// route); none when nothing is routed.
    fn route_lines(&self) -> Vec<MapLine> {
        let Some(route) = self.route.as_ref().filter(|r| r.path.len() > 1) else {
            return Vec::new();
        };
        vec![MapLine::route(
            route.path.iter().map(|v| [v.0, v.1]).collect::<Vec<_>>(),
        )]
    }

    pub(crate) fn index_of(&self, id: &str) -> Option<u32> {
        self.map_data.as_ref()?.index.get(id).copied()
    }

    pub(crate) fn marker(
        &self,
        id: &str,
        name: &str,
        x: f64,
        y: f64,
        label: bool,
    ) -> Option<Marker> {
        let id = self.index_of(id)?;
        Some(Marker {
            id,
            x,
            y,
            label: label.then(|| Arc::from(name)),
            color: None,
        })
    }

    fn markers(&self) -> Vec<Marker> {
        let mut out: Vec<Marker> = match &self.panel {
            Panel::Place(p) => {
                let pl = &p.detail.hit.place;
                self.marker(
                    &pl.id,
                    &pl.name,
                    pl.position.x.get(),
                    pl.position.y.get(),
                    true,
                )
                .into_iter()
                .collect()
            }
            Panel::Entity(e) => places_of(e)
                .iter()
                .take(60)
                .enumerate()
                .filter_map(|(i, p)| self.marker(&p.id, &e.entity.name, p.x, p.y, i == 0))
                .collect(),
            Panel::Ranking(r) => r
                .leaders
                .iter()
                .flat_map(|d| {
                    places_of(d)
                        .into_iter()
                        .take(12)
                        .enumerate()
                        .map(move |(i, p)| (d.entity.name.clone(), p, i == 0))
                })
                .filter_map(|(name, p, label)| self.marker(&p.id, &name, p.x, p.y, label))
                .collect(),
            Panel::Results => self
                .result_hits()
                .iter()
                .filter_map(|h| self.hit_marker(h))
                .collect(),
            Panel::Hunt => self
                .hunt_hits
                .iter()
                .filter(|h| !self.is_found(&h.place.id))
                .filter_map(|h| {
                    let at = h.place.position.xy();
                    self.marker(&h.place.id, &h.place.name, at.x, at.y, false)
                })
                .collect(),
            Panel::List(l) => self.list_markers(l),
            Panel::Compare(c) => self.compare_markers(c),
            Panel::Plan(p) => {
                let mut m = self.plan_markers(p);
                m.extend(self.unlock_markers());
                m
            }
            Panel::Home => Vec::new(),
        };
        let mut seen = std::collections::HashSet::new();
        out.retain(|m| seen.insert(m.id));
        out
    }

    /// A comparison's places, each record's in its column's tone.
    fn compare_markers(&self, c: &Compare) -> Vec<Marker> {
        let mut out = Vec::new();
        for (i, d) in c.items.iter().enumerate() {
            let tone = crate::scene::tone_rgba(self.theme, Compare::tone(i));
            let places = places_of(d).into_iter().take(12).enumerate();
            out.extend(places.filter_map(|(j, p)| {
                let m = self.marker(&p.id, &d.entity.name, p.x, p.y, j == 0)?;
                Some(Marker {
                    color: Some(tone),
                    ..m
                })
            }));
        }
        out
    }

    fn hit_marker(&self, h: &PlaceHit) -> Option<Marker> {
        let p = &h.place;
        self.marker(&p.id, &p.name, p.position.x.get(), p.position.y.get(), true)
    }

    /// A search's places for the map: the goal's suggestions when it had any (what was meant),
    /// else the best name matches.
    pub fn result_hits(&self) -> Vec<&PlaceHit> {
        let Some(live) = &self.live else {
            return Vec::new();
        };
        let suggested: Vec<&PlaceHit> = live
            .suggest
            .options
            .iter()
            .flat_map(|o| o.places.iter().take(3))
            .collect();
        if !suggested.is_empty() {
            return suggested;
        }
        live.search.hits.iter().take(20).collect()
    }

    /// Frames what the map marks.
    pub fn fit_markers(&mut self) {
        self.map.padding = self.padding();
        let markers = Arc::clone(&self.map.scene.markers);
        if markers.is_empty() {
            return;
        }
        let b = bounds_of(markers.iter().map(|m| Point { x: m.x, y: m.y }));
        self.map.fit(&b, 400.0, 15.5, 0.9);
    }

    // ------------------------------------------------------------ 2D and 3D

    /// Switches between the map and the world, keeping the view over the same ground.
    pub fn toggle_world(&mut self) {
        let height = f64::from(self.window[1]);
        match self.mode {
            Mode::Map => {
                let c = self.map.camera;
                let pose = handoff::world_view_of(
                    &MapCamera2D {
                        x: c.x,
                        y: c.y,
                        zoom: c.zoom,
                        pitch: c.pitch,
                        bearing: c.bearing,
                    },
                    height,
                );
                let hash = handoff::world_hash(&pose, self.world.hours);
                let ground = self.world.ground.clone();
                self.world = WorldControls::from_hash(&hash, DOWNTOWN, self.world.hours, ground);
                self.mode = Mode::World;
            }
            Mode::World => {
                let at =
                    handoff::map_view_of(&handoff::WorldPose::of(&self.world.shareable()), height);
                self.map.jump(camera_of(&at));
                self.mode = Mode::Map;
            }
        }
        self.mark_url(true);
    }
}

fn camera_of(at: &MapCamera2D) -> Camera {
    Camera::new(at.x, at.y, at.zoom, 1.0, 1.0)
        .with_bearing(at.bearing)
        .with_pitch(at.pitch)
}

/// Whether two cameras show the same ground (their sizes aside).
fn same_view(a: &Camera, b: &Camera) -> bool {
    (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0 && (a.zoom - b.zoom).abs() < 1e-3
}

pub(crate) fn dist(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

pub fn distance_from(me: Option<Point>, p: Point) -> Option<f64> {
    me.map(|m| dist(m, p))
}

pub(crate) fn bounds_of(points: impl Iterator<Item = Point>) -> Bounds {
    let mut b = Bounds {
        min_x: f64::INFINITY,
        min_y: f64::INFINITY,
        max_x: f64::NEG_INFINITY,
        max_y: f64::NEG_INFINITY,
    };
    for p in points {
        b.min_x = b.min_x.min(p.x);
        b.min_y = b.min_y.min(p.y);
        b.max_x = b.max_x.max(p.x);
        b.max_y = b.max_y.max(p.y);
    }
    b
}

pub fn is_near_me(q: &str) -> bool {
    q.to_lowercase().contains("near me")
}

/// Everything a few typed words answer: the places, the goal behind them, the records.
pub fn live(
    atlas: &Atlas,
    names: Option<&[crate::fuzzy::Name]>,
    raw: &str,
    me: Option<Point>,
) -> Live {
    let near_me = is_near_me(raw) && me.is_some();
    let q = if near_me {
        raw.to_lowercase().replace("near me", " ").trim().to_owned()
    } else {
        raw.trim().to_owned()
    };
    let near = if near_me { me } else { None };
    let search = if q.is_empty() && near_me {
        let me = me.expect("near me");
        let hits = atlas.nearby(&NearbyParams {
            x: me.x,
            y: me.y,
            radius: Some(600.0),
            layer: None,
            category: None,
            limit: Some(40.0),
        });
        SearchResult {
            query: raw.to_owned(),
            total: hits.len() as u64,
            hits,
            categories: Vec::new(),
            regions: Vec::new(),
        }
    } else {
        atlas.search(&SearchParams {
            q: q.clone(),
            layer: None,
            category: None,
            near,
            limit: Some(30.0),
        })
    };
    let suggest = atlas.suggest(&SuggestParams {
        goal: q.clone(),
        near: me,
        limit: Some(4.0),
    });
    Live {
        query: raw.to_owned(),
        intent: intent_for(raw),
        items: crate::command::live_items(atlas, names, &q, &search, &suggest),
        search,
        suggest,
        near_me,
        focus: 0,
    }
}

/// The entity ids that may describe a place, most specific first (`Entities.ts`).
pub fn entity_ids_for(detail: &PlaceDetail) -> Vec<String> {
    let p = &detail.hit.place;
    let mut ids = Vec::new();
    if let Some(key) = p.id.strip_prefix("gtavimap:")
        && (detail.hit.layer == "crime" || detail.hit.layer == "robberies")
    {
        ids.push(format!("robbery:{key}"));
    }
    if ["purchasable-garages", "garages", "landmark-safehouses"].contains(&p.category.as_str()) {
        ids.push(format!("property:{}", slug(&p.name)));
    }
    if let Some(v) = &detail.vehicle {
        ids.push(format!("vehicle:{}", v.id));
    }
    if let Some(atlas_core::wire::Scalar::Str(species)) = p.attributes.get("speciesId") {
        ids.push(format!("species:{species}"));
    }
    if detail.category.collectible {
        ids.push(format!("collectible:{}", p.category));
    } else if detail.hit.layer == "crime" {
        ids.push(format!("business:{}", p.category));
    }
    ids
}

/// `slug` from `Entities.ts`: lower case, diacritics off, runs of anything else as one dash.
pub fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        let ascii = if c.is_ascii() {
            c.is_ascii_alphanumeric().then(|| c.to_string())
        } else {
            atlas_core::fold::ascii_form(c).map(str::to_owned)
        };
        match ascii {
            Some(a) => out.push_str(&a),
            None if !out.ends_with('-') => out.push('-'),
            None => {}
        }
    }
    out.trim_matches('-').to_owned()
}

pub fn ranking(atlas: &Atlas, intent: Intent) -> Ranking {
    let (kind, sort) = if intent == Intent::Cars {
        ("vehicle", "speedRating")
    } else {
        ("robbery", "payoutMax")
    };
    let page = atlas.entities(&EntityQuery {
        kind: Some(kind.into()),
        sort: Some(sort.into()),
        limit: Some(15.0),
        ..EntityQuery::default()
    });
    let leaders = page
        .items
        .iter()
        .take(PREVIEWS)
        .filter_map(|e| atlas.entity(&e.id).ok())
        .collect();
    Ranking {
        intent,
        page,
        leaders,
    }
}

pub fn plan(atlas: &Atlas, chapter: u8) -> PlannerResult {
    let state = PlayerState {
        chapter: Some(f64::from(chapter)),
        ..PlayerState::default()
    };
    atlas.plan(&PlannerParams {
        goal: "chapter-plan".into(),
        state: Some(state),
        limit: Some(PLAN_LIMIT),
        ..PlannerParams::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real bundle, when it has been built (`dist/data/atlas.bin`); the tests skip without it.
    fn atlas() -> Option<Atlas> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let bytes = std::fs::read(path).ok()?;
        Atlas::from_bytes(&bytes).ok()
    }

    fn state(route: Route) -> Option<State> {
        let atlas = atlas()?;
        let mut s = State::new(Theme::fallback(), route);
        s.land(atlas);
        Some(s)
    }

    #[test]
    fn a_deep_link_waits_for_the_data_then_opens() {
        let Some(s) = state(Route::parse("/?intent=cars")) else {
            return;
        };
        let Panel::Ranking(r) = &s.panel else {
            panic!("not a ranking: {:?}", s.panel)
        };
        assert_eq!(r.intent, Intent::Cars);
        assert!(!r.page.items.is_empty());
        assert!(
            !s.map.scene.markers.is_empty(),
            "the leaders' spawns are marked"
        );
    }

    #[test]
    fn answers_kept_or_worked_out_ahead_are_the_answers() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        let mut pieces = 0;
        while s.warm_step() {
            pieces += 1;
        }
        assert_eq!(pieces, 1 + crate::browse::LISTS.len() + 36);
        assert!(
            crate::browse::LISTS
                .iter()
                .all(|l| s.records.contains_key(l.kind))
        );
        let atlas = s.atlas().expect("landed");
        let names = Arc::clone(s.entity_names());
        for q in ["s", "gu", "gun", "gu", "7", "s"] {
            s.search = TextEdit::new(q);
            s.typed();
            let fresh = live(&atlas, Some(&names), q, s.me);
            assert_eq!(s.live.as_ref().map(|l| &l.items), Some(&fresh.items), "{q}");
        }
        // Where the player is changes the answer: the one kept from before isn't reused.
        s.place_me(Point {
            x: -3000.0,
            y: 900.0,
        });
        for q in ["", "s"] {
            s.search = TextEdit::new(q);
            s.typed();
        }
        let near = live(&atlas, Some(&names), "s", s.me);
        assert_eq!(s.live.as_ref().map(|l| &l.items), Some(&near.items));
    }

    #[test]
    fn typing_answers_locally_and_enter_remembers() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        s.search = TextEdit::new("gun store");
        s.typed();
        assert!(matches!(s.panel, Panel::Results));
        let live = s.live.as_ref().expect("live results");
        assert!(live.search.total > 0 || !live.suggest.options.is_empty());
        s.submit();
        assert_eq!(s.recent.first().map(String::as_str), Some("gun store"));
        assert!(s.go_back());
        assert!(matches!(s.panel, Panel::Home));
    }

    #[test]
    fn places_and_entities_open_as_cards_and_go_back() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        let id = s.atlas.as_ref().unwrap().data().places[0].id.clone();
        s.open_place(&id);
        let Panel::Place(p) = &s.panel else {
            panic!("no place card")
        };
        assert_eq!(p.detail.hit.place.id, id);
        assert_eq!(s.map.scene.selected, Some(0));
        assert_eq!(
            s.url.as_ref().map(|u| u.1),
            Some(true),
            "opening a card pushes history"
        );
        let entity = s
            .atlas
            .as_ref()
            .unwrap()
            .data()
            .entities
            .first()
            .map(|e| e.id.clone())
            .unwrap();
        s.open_entity(&entity);
        assert!(matches!(s.panel, Panel::Entity(_)));
        assert!(s.go_back());
        assert!(matches!(s.panel, Panel::Place(_)));
    }

    #[test]
    fn a_hunt_counts_what_is_found() {
        let Some(mut s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        assert!(matches!(s.panel, Panel::Hunt));
        assert!(!s.hunt_hits.is_empty());
        let first = s.hunt_hits[0].place.id.clone();
        let before = s.map.scene.markers.len();
        s.toggle_found(&first, FLAMINGOS);
        assert!(s.is_found(&first));
        assert_eq!(s.found_in(FLAMINGOS), 1);
        assert_eq!(
            s.map.scene.markers.len(),
            before - 1,
            "a found place leaves the map"
        );
        s.toggle_found(&first, FLAMINGOS);
        assert_eq!(s.found_in(FLAMINGOS), 0);
    }

    #[test]
    fn the_planner_and_routes_answer() {
        let Some(mut s) = state(Route::parse("/?intent=plan&chapter=2")) else {
            return;
        };
        let Panel::Plan(p) = &s.panel else {
            panic!("no plan")
        };
        assert!(!p.sections.is_empty());
        assert_eq!(s.chapter, 2);
        s.map.resize(1280.0, 800.0);
        s.place_me(Point {
            x: -1200.0,
            y: 1500.0,
        });
        s.route_to(Point {
            x: -2500.0,
            y: -400.0,
        });
        let route = s.route.as_ref().expect("a route");
        assert!(route.distance > 0);
        let path: Vec<[f64; 2]> = route.path.iter().map(|v| [v.0, v.1]).collect();
        assert_eq!(s.map.scene.routes.len(), 1, "the route draws on the map");
        assert_eq!(&*s.map.scene.routes[0].points, &path[..]);
        s.map.step(0.0);
        s.map.step(100.0);
        let to = s.map.camera;
        let framed = s.map.scene.route_bounds().expect("bounds");
        let view = to.footprint(0.0);
        assert!(
            view.contains(framed.min_x, framed.min_y) && view.contains(framed.max_x, framed.max_y),
            "the camera frames the route: {view:?} {framed:?}"
        );
        assert!(to.zoom > 12.0, "and comes close to it: {}", to.zoom);
        let held = Arc::clone(&s.map.scene.routes);
        s.sync_map();
        assert!(
            Arc::ptr_eq(&held, &s.map.scene.routes),
            "an unchanged route isn't uploaded again"
        );
        s.end_route();
        assert!(s.map.scene.routes.is_empty());
    }

    #[test]
    fn the_hunts_route_to_the_nearest_draws() {
        let Some(mut s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        s.place_me(Point {
            x: -1200.0,
            y: 1500.0,
        });
        s.hunt_nearest();
        assert!(s.hunt_target.is_some());
        assert_eq!(s.map.scene.routes.len(), 1);
        let target = s.hunt_target.clone().unwrap();
        s.toggle_found(&target, FLAMINGOS);
        assert_ne!(
            s.hunt_target.as_deref(),
            Some(target.as_str()),
            "finding the target routes on to the next"
        );
        assert_eq!(s.map.scene.routes.len(), 1);
        s.end_route();
        assert!(s.map.scene.routes.is_empty());
    }

    #[test]
    fn layers_hide_and_narrowed_layers_show_early() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        let all = s.map.scene.layers;
        let first = s.layers()[0].id.clone();
        s.toggle_layer(&first);
        assert_ne!(s.map.scene.layers, all);
        assert_eq!(s.map.scene.early, s.map.scene.layers);
        s.set_all_layers(true);
        assert_eq!(s.map.scene.layers, all);
        assert_eq!(s.map.scene.early, 0);
    }

    #[test]
    fn the_world_round_trips_through_its_hash() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        s.toggle_world();
        assert_eq!(s.mode, Mode::World);
        assert!(s.current_route().to_url().starts_with("/3d/#"));
        s.toggle_world();
        assert_eq!(s.mode, Mode::Map);
    }

    #[test]
    fn see_in_3d_opens_the_world_over_the_record_and_back_keeps_the_card() {
        let Some(mut s) = state(Route::Entity {
            id: "vehicle:thrax".into(),
        }) else {
            return;
        };
        let at = Point {
            x: -1191.0,
            y: 702.0,
        };
        s.see_in_3d(at);
        assert_eq!(s.mode, Mode::World);
        let url = s.url.clone().expect("a URL").0;
        assert!(url.starts_with("/3d/#"), "{url}");
        let back = handoff::map_view_of(
            &handoff::WorldPose::of(&s.world.shareable()),
            f64::from(s.window[1]),
        );
        assert!((back.x - at.x).abs() < 2.0 && (back.y - at.y).abs() < 2.0);
        s.toggle_world();
        assert!(matches!(s.panel, Panel::Entity(_)));
    }

    #[test]
    fn a_tap_opens_the_place_or_places_the_player() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        assert!(s.map_events(vec![MapEvent::Tap {
            hit: Some(Hit::Point(3)),
            x: 0.0,
            y: 0.0
        }]));
        let Panel::Place(p) = &s.panel else {
            panic!("no card")
        };
        assert_eq!(
            p.detail.hit.place.id,
            s.atlas.as_ref().unwrap().data().places[3].id
        );
        s.toggle_pick_me();
        s.map_events(vec![MapEvent::Tap {
            hit: None,
            x: -100.0,
            y: 200.0,
        }]);
        assert_eq!(
            s.me,
            Some(Point {
                x: -100.0,
                y: 200.0
            })
        );
        assert!(!s.picking_me);
    }

    #[test]
    fn slugs_match_the_web_client() {
        assert_eq!(slug("Café Ñandú's Garage"), "cafe-nandu-s-garage");
        assert_eq!(slug("  The 24/7 "), "the-24-7");
    }
}
