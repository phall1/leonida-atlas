//! The state behind lists, comparisons and the command palette: opening a list, changing its
//! text, filters and sort, picking records to compare, what the map marks for a list and the
//! row under the pointer, and running a palette action. Tested natively with the real bundle.

use std::sync::Arc;

use atlas_core::model::{Entity, Point};
use atlas_core::queries::entities::EntityDetail;
use atlas_core::queries::facets::Facet;
use atlas_core::queries::places::NearbyParams;
use atlas_core::queries::search::SearchParams;
use atlas_map::Marker;
use rune::TextEdit;

use crate::browse::{self, CATEGORY, ListQuery, Outcome};
use crate::command::{self, Action, Item};
use crate::model::{Mode, Panel, State, bounds_of, dist};
use crate::platform::{self, keys};
use crate::route::COMPARE_MAX;

/// A list's records (in name order) and its facets, built once per type.
#[derive(Clone, Debug)]
pub struct Records {
    pub items: Arc<Vec<Entity>>,
    pub facets: Arc<Vec<Facet>>,
    /// The records' names, folded once for matching what is typed.
    pub names: Arc<browse::Names>,
}

/// A list on screen: its query, its records and the answer.
#[derive(Clone, Debug)]
pub struct ListView {
    pub query: ListQuery,
    pub records: Records,
    pub out: Outcome,
    /// The facet whose editor is open.
    pub editing: Option<String>,
    /// The filters panel's counts and histograms for `query`, worked out the first time the
    /// panel draws after the query changes.
    pub stats: std::cell::OnceCell<browse::FacetStats>,
    /// Whether the rows are mounted: false for the frame a list opens in, which lays out the
    /// header and the empty viewport (`ui::list::list_body`), and true from the next.
    pub rows_mounted: bool,
}

impl ListView {
    pub fn kind(&self) -> &'static browse::ListKind {
        browse::list_kind(&self.query.kind).unwrap_or(&browse::LISTS[0])
    }

    pub fn item(&self, row: usize) -> Option<&Entity> {
        let r = self.out.rows.get(row)?;
        self.records.items.get(r.i as usize)
    }

    /// The filters panel's counts and histograms for the query as it stands.
    pub fn stats(&self) -> &browse::FacetStats {
        self.stats
            .get_or_init(|| browse::FacetStats::of(&self.records, &self.query))
    }

    pub fn facet(&self, key: &str) -> Option<&Facet> {
        self.records.facets.iter().find(|f| f.key == key)
    }
}

/// Records side by side.
#[derive(Clone, Debug)]
pub struct Compare {
    pub kind: String,
    pub items: Vec<EntityDetail>,
}

/// The tones a comparison's columns wear, in order, on their heads, bars and pins: four category
/// tones far enough apart to tell at a glance.
const COLUMN_TONES: [&str; 4] = ["sea", "clay", "brass", "dusk"];

impl Compare {
    /// The tone of the `i`th column (and its pins on the map).
    pub fn tone(i: usize) -> &'static str {
        COLUMN_TONES[i % COLUMN_TONES.len()]
    }
}

/// The command palette: its field, its lines and the one the arrows are on.
#[derive(Clone, Debug)]
pub struct Palette {
    pub items: Vec<Item>,
    pub active: usize,
}

/// Markers a list lights on the map at most, from its first rows: the top of what it answers,
/// not every spawn of every record.
const LIST_MARKERS: usize = 240;
const LIST_ROWS_MARKED: usize = 24;

impl State {
    // ------------------------------------------------------------ lists

    /// A type's records and facets, built the first time.
    pub fn records_for(&mut self, kind: &str) -> Option<Records> {
        if let Some(r) = self.records.get(kind) {
            return Some(r.clone());
        }
        let atlas = self.atlas()?;
        let records = if kind == CATEGORY {
            let items = browse::category_records(self.categories(), |layer| {
                self.layer(layer)
                    .map_or_else(|| layer.to_owned(), |l| l.name.clone())
            });
            let facets = browse::category_facets(&items);
            Records {
                names: Arc::new(browse::Names::of(&items)),
                items: Arc::new(items),
                facets: Arc::new(facets),
            }
        } else {
            let items: Vec<Entity> = atlas.entities_of(Some(kind)).into_iter().cloned().collect();
            let list = browse::list_kind(kind)?;
            Records {
                names: Arc::new(browse::Names::of(&items)),
                items: Arc::new(items),
                facets: Arc::new(browse::order_facets(list, atlas.facets(kind))),
            }
        };
        self.records.insert(kind.to_owned(), records.clone());
        Some(records)
    }

    /// Opens a list (over whatever is open, so Back returns to it).
    pub fn open_list(&mut self, query: ListQuery) {
        let Some(records) = self.records_for(&query.kind) else {
            return;
        };
        self.list_search = TextEdit::new(&query.q);
        let out = browse::run_in(&records.items, Some(&records.names), &query);
        // A list opened over itself (a new query of the same type) keeps its rows in place.
        let rows_mounted = matches!(&self.panel,
            Panel::List(v) if v.query.kind == query.kind && v.rows_mounted);
        let view = ListView {
            query,
            records,
            out,
            editing: None,
            stats: std::cell::OnceCell::new(),
            rows_mounted,
        };
        self.live = None;
        self.search = TextEdit::new("");
        self.hover = None;
        if matches!(self.panel, Panel::List(_)) {
            self.panel = Panel::List(Box::new(view));
            self.sync_map();
        } else {
            self.show(Panel::List(Box::new(view)));
        }
        self.fit_markers();
        self.mark_url(false);
    }

    /// Opens a list by type, as it opens.
    pub fn open_list_kind(&mut self, kind: &str) {
        self.open_list(ListQuery::new(kind));
    }

    /// Changes the open list's query and answers it again at once.
    pub fn change_list(&mut self, change: impl FnOnce(&mut ListQuery)) {
        let Panel::List(view) = &mut self.panel else {
            return;
        };
        change(&mut view.query);
        view.out = browse::run_in(&view.records.items, Some(&view.records.names), &view.query);
        view.stats = std::cell::OnceCell::new();
        self.sync_map();
        self.mark_url(false);
    }

    /// The list's field changed.
    pub fn list_typed(&mut self) {
        let text = self.list_search.text.clone();
        if let Panel::List(v) = &self.panel
            && v.query.q == text
        {
            return;
        }
        self.change_list(|q| q.q = text);
    }

    pub fn edit_facet(&mut self, key: Option<String>) {
        if let Panel::List(view) = &mut self.panel {
            view.editing = if view.editing == key { None } else { key };
        }
    }

    pub fn clear_filters(&mut self) {
        self.change_list(|q| {
            q.filters.clear();
            q.unknown = false;
        });
    }

    /// The map's markers for a list: its first rows' places.
    pub(crate) fn list_markers(&self, view: &ListView) -> Vec<Marker> {
        let Some(atlas) = &self.atlas else {
            return Vec::new();
        };
        let places = &atlas.data().places;
        let mut out = Vec::new();
        let hovered_row = view.out.rows.iter().filter(|r| {
            view.records.items.get(r.i as usize).map(|e| e.id.as_str()) == self.hover.as_deref()
        });
        for row in view
            .out
            .rows
            .iter()
            .take(LIST_ROWS_MARKED)
            .chain(hovered_row)
        {
            let Some(e) = view.records.items.get(row.i as usize) else {
                continue;
            };
            let hovered = self.hover.as_deref() == Some(e.id.as_str());
            for (n, id) in place_ids(e).enumerate() {
                let Some(index) = self.index_of(id) else {
                    continue;
                };
                let p = &places[index as usize];
                out.extend(self.marker(
                    id,
                    &e.name,
                    p.position.x.get(),
                    p.position.y.get(),
                    hovered && n < 3,
                ));
                if out.len() >= LIST_MARKERS {
                    return out;
                }
            }
        }
        out
    }

    /// The map place of the record under the pointer.
    pub(crate) fn hover_place(&self) -> Option<u32> {
        let id = self.hover.as_deref()?;
        let e = self.entity_in_view(id)?;
        place_ids(e).find_map(|p| self.index_of(p))
    }

    fn entity_in_view(&self, id: &str) -> Option<&Entity> {
        match &self.panel {
            Panel::List(v) => v.records.items.iter().find(|e| e.id == id),
            _ => None,
        }
    }

    /// A row is hovered or focused (or no longer is): pick out its places on the map.
    pub fn set_hover(&mut self, id: Option<String>) {
        if self.hover == id {
            return;
        }
        self.hover = id;
        self.sync_map();
    }

    /// Opens a list row: a category shows its places, anything else its card.
    pub fn open_record(&mut self, id: &str) {
        if let Some(cat) = id.strip_prefix("category:") {
            let cat = cat.to_owned();
            self.start_hunt(&cat);
            return;
        }
        self.open_entity(id);
    }

    // ------------------------------------------------------------ comparison

    /// Adds a record to the comparison, or takes it out. Another type starts a new one.
    pub fn toggle_pick(&mut self, id: &str) {
        let kind = |id: &str| id.split(':').next().unwrap_or("").to_owned();
        if let Some(i) = self.picked.iter().position(|p| p == id) {
            self.picked.remove(i);
            return;
        }
        if self.picked.first().is_some_and(|p| kind(p) != kind(id)) {
            self.picked.clear();
        }
        if self.picked.len() >= COMPARE_MAX {
            self.toast(format!("Compare up to {COMPARE_MAX} at once"));
            return;
        }
        self.picked.push(id.to_owned());
    }

    pub fn is_picked(&self, id: &str) -> bool {
        self.picked.iter().any(|p| p == id)
    }

    pub fn open_compare(&mut self) {
        self.compare_panel(true);
    }

    /// Redraws the open comparison after a record left it.
    pub fn open_compare_in_place(&mut self) {
        self.compare_panel(false);
    }

    fn compare_panel(&mut self, push: bool) {
        let Some(atlas) = self.atlas() else { return };
        let items: Vec<EntityDetail> = self
            .picked
            .iter()
            .filter_map(|id| atlas.entity(id).ok())
            .collect();
        let Some(first) = items.first() else {
            return;
        };
        let kind = first.entity.kind.clone();
        self.records_for(&kind);
        let panel = Panel::Compare(Box::new(Compare { kind, items }));
        if push || !matches!(self.panel, Panel::Compare(_)) {
            self.show(panel);
        } else {
            self.panel = panel;
            self.sync_map();
        }
        self.fit_markers();
        self.mark_url(push);
    }

    pub fn clear_picked(&mut self) {
        self.picked.clear();
    }

    // ------------------------------------------------------------ the palette

    pub fn open_palette(&mut self) {
        self.palette_edit = TextEdit::new("");
        let mut p = Palette {
            items: Vec::new(),
            active: 0,
        };
        p.items = self.palette_items("");
        self.palette = Some(Box::new(p));
    }

    pub fn toggle_palette(&mut self) {
        if self.palette.is_some() {
            self.palette = None;
        } else {
            self.open_palette();
        }
    }

    fn palette_items(&self, q: &str) -> Vec<Item> {
        let Some(atlas) = &self.atlas else {
            return Vec::new();
        };
        let themes: Vec<(&str, &str)> = atlas_theme::Theme::all()
            .iter()
            .map(|t| (t.id(), t.name()))
            .collect();
        let offers = command::offers(self.categories(), &themes);
        let places = if q.trim().chars().count() >= 2 {
            atlas
                .search(&SearchParams {
                    q: q.trim().to_owned(),
                    layer: None,
                    category: None,
                    near: self.me,
                    limit: Some(8.0),
                })
                .hits
        } else {
            Vec::new()
        };
        let hidden = command::hidden_records(atlas, q);
        command::rank(
            q,
            &command::Sources {
                offers: &offers,
                records: &atlas.data().entities,
                names: Some(self.entity_names()),
                hidden: &hidden,
                places: &places,
                recent: &self.palette_recent,
                wide: false,
            },
        )
    }

    pub fn palette_typed(&mut self) {
        if self.palette.is_none() {
            return;
        }
        let q = self.palette_edit.text.clone();
        let items = self.palette_items(&q);
        if let Some(p) = &mut self.palette {
            p.items = items;
            p.active = 0;
        }
    }

    /// Arrows move the highlight, wrapping.
    pub fn palette_move(&mut self, by: i32) {
        if let Some(p) = &mut self.palette
            && !p.items.is_empty()
        {
            let n = p.items.len() as i32;
            p.active = (p.active as i32 + by).rem_euclid(n) as usize;
        }
    }

    /// Runs a line of the palette (the highlighted one for `None`) and closes it.
    pub fn palette_run(&mut self, index: Option<usize>) {
        let Some(p) = self.palette.take() else { return };
        let Some(item) = p.items.get(index.unwrap_or(p.active)).cloned() else {
            return;
        };
        self.remember_action(&item);
        self.run_action(item.action);
    }

    fn remember_action(&mut self, item: &Item) {
        let key = item.action.key();
        self.palette_recent.retain(|r| r.2 != key);
        self.palette_recent
            .insert(0, (item.title.clone(), item.sub.clone(), key));
        self.palette_recent.truncate(8);
        platform::save_json(keys::PALETTE, &self.palette_recent);
    }

    pub fn run_action(&mut self, action: Action) {
        match action {
            Action::Entity(id) => self.open_entity(&id),
            Action::Place(id) => self.open_place(&id),
            Action::List(kind) => self.open_list_kind(&kind),
            Action::Intent(i) => self.pick_intent(i),
            Action::Hunt(c) => self.start_hunt(&c),
            Action::Nearest(c) => self.route_nearest(&c),
            Action::World(hours) => {
                if self.mode == Mode::Map {
                    self.toggle_world();
                }
                if let Some(h) = hours {
                    self.world.set_hours(h);
                }
            }
            Action::Map => {
                if self.mode == Mode::World {
                    self.toggle_world();
                }
            }
            Action::Theme(id) => self.pick_theme(&id),
            Action::SetPosition => self.picking_me = true,
            Action::Clear => self.home(),
        }
    }

    /// Routes to the nearest place of a category, and opens it. Asks where the player is first.
    pub fn route_nearest(&mut self, category: &str) {
        let Some(atlas) = self.atlas() else { return };
        let Some(me) = self.me else {
            self.after_me = Some(Action::Nearest(category.to_owned()));
            self.picking_me = true;
            self.toast("Tap the map where you are".to_owned());
            return;
        };
        let nearest = atlas.nearby(&NearbyParams {
            x: me.x,
            y: me.y,
            radius: Some(40000.0),
            layer: None,
            category: Some(category.to_owned()),
            limit: Some(1.0),
        });
        let Some(hit) = nearest.first() else {
            self.toast("None on the map".to_owned());
            return;
        };
        let (id, to) = (hit.place.id.clone(), hit.place.position.xy());
        self.open_place(&id);
        self.route_to(to);
    }

    // ------------------------------------------------------------ hunts

    /// The hunt's target was marked found: the player is standing there, so measure from it and
    /// route on to the next nearest one still missing.
    pub(crate) fn next_after_found(&mut self, id: &str) {
        let Some(at) = self
            .hunt_hits
            .iter()
            .find(|h| h.place.id == id)
            .map(|h| h.place.position.xy())
        else {
            return;
        };
        self.me = Some(at);
        platform::save_json(keys::ME, &self.me);
        let next = self
            .hunt_hits
            .iter()
            .filter(|h| !self.is_found(&h.place.id))
            .min_by(|a, b| {
                dist(a.place.position.xy(), at).total_cmp(&dist(b.place.position.xy(), at))
            })
            .map(|h| {
                (
                    h.place.id.clone(),
                    h.place.name.clone(),
                    h.place.position.xy(),
                )
            });
        match next {
            Some((next, name, to)) => {
                self.hunt_target = Some(next);
                self.route_to(to);
                self.toast(format!(
                    "Next: {name}, {}",
                    crate::format::distance(dist(at, to))
                ));
            }
            None => self.toast("Set complete".to_owned()),
        }
    }

    /// Every collectible set's progress: (found, total) over all sets.
    pub fn completion(&self) -> (usize, usize) {
        self.categories()
            .iter()
            .filter(|c| c.collectible && c.layer == "collectibles")
            .fold((0, 0), |(f, t), c| {
                let total = c.total.unwrap_or(c.count).get() as usize;
                (f + self.found_in(&c.id).min(total), t + total)
            })
    }

    /// Frames a set of points (for a list's rows or a comparison).
    pub fn frame_points(&mut self, points: &[Point]) {
        if points.is_empty() {
            return;
        }
        let b = bounds_of(points.iter().copied());
        self.map.fit(&b, 400.0, 15.5, 0.9);
    }
}

/// The places a record points at, by id (without the `place:` prefix).
pub fn place_ids(e: &Entity) -> impl Iterator<Item = &str> {
    e.relations
        .iter()
        .filter_map(|r| r.target.strip_prefix("place:"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::Cond;
    use crate::route::Route;

    fn state(route: Route) -> Option<State> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let atlas = atlas_core::Atlas::from_bytes(&std::fs::read(path).ok()?).ok()?;
        let mut s = State::new(atlas_theme::Theme::fallback(), route);
        s.land(atlas);
        Some(s)
    }

    #[test]
    fn a_list_link_opens_filtered_and_its_url_round_trips() {
        let url = "/?list=vehicles&f=speedRating:7~&sort=-speedRating";
        let Some(s) = state(Route::parse(url)) else {
            return;
        };
        let Panel::List(v) = &s.panel else {
            panic!("not a list: {:?}", s.panel)
        };
        assert!(!v.out.rows.is_empty());
        assert!(v.out.unknown > 0, "vehicles without a rating are counted");
        let speeds: Vec<f64> = (0..v.out.rows.len())
            .filter_map(|i| v.item(i))
            .filter_map(|e| e.fact("speedRating").and_then(|f| f.value.as_num()))
            .collect();
        assert!(speeds.iter().all(|&n| n >= 7.0));
        assert!(speeds.windows(2).all(|w| w[0] >= w[1]), "fastest first");
        assert_eq!(
            s.current_route().to_url(),
            "/?list=vehicles&f=speedRating:7~",
            "Fastest is the list's own sort, so its URL leaves it out"
        );
        assert!(!s.map.scene.markers.is_empty(), "their spawns are marked");
    }

    #[test]
    fn filters_change_live_and_a_card_keeps_the_list_in_the_url() {
        let Some(mut s) = state(Route::parse("/?list=weapons")) else {
            return;
        };
        let total = match &s.panel {
            Panel::List(v) => v.out.rows.len(),
            _ => panic!(),
        };
        s.change_list(|q| q.toggle_value("weaponClass", "Pistols"));
        let Panel::List(v) = &s.panel else { panic!() };
        assert!(v.out.rows.len() < total);
        let first = v.item(0).unwrap().id.clone();
        s.open_record(&first);
        assert!(matches!(s.panel, Panel::Entity(_)));
        let url = s.current_route().to_url();
        assert!(
            url.starts_with("/?list=weapons&f=weaponClass:Pistols"),
            "{url}"
        );
        assert!(url.contains("&sel=weapon"), "{url}");
        assert!(s.go_back());
        assert!(matches!(s.panel, Panel::List(_)));
        s.change_list(|q| {
            q.set(
                "damageRating",
                Some(Cond::Range {
                    min: Some(100.0),
                    max: None,
                }),
            )
        });
        let Panel::List(v) = &s.panel else { panic!() };
        assert!(v.out.rows.is_empty());
    }

    #[test]
    fn picks_compare_one_type_up_to_four() {
        let Some(mut s) = state(Route::parse("/?list=vehicles")) else {
            return;
        };
        let ids: Vec<String> = match &s.panel {
            Panel::List(v) => (0..5)
                .filter_map(|i| v.item(i))
                .map(|e| e.id.clone())
                .collect(),
            _ => panic!(),
        };
        for id in &ids {
            s.toggle_pick(id);
        }
        assert_eq!(s.picked.len(), COMPARE_MAX);
        s.toggle_pick("weapon:anything");
        assert_eq!(s.picked, ["weapon:anything"], "another type starts over");
        s.picked = ids[..2].to_vec();
        s.open_compare();
        let Panel::Compare(c) = &s.panel else {
            panic!()
        };
        assert_eq!(c.items.len(), 2);
        let url = s.current_route().to_url();
        assert!(url.starts_with("/?compare=vehicle:"), "{url}");
        assert!(matches!(Route::parse(&url), Route::Compare { ids } if ids.len() == 2));
    }

    #[test]
    fn the_palette_finds_and_runs() {
        let Some(mut s) = state(Route::Map { at: None }) else {
            return;
        };
        s.open_palette();
        assert!(!s.palette.as_ref().unwrap().items.is_empty());
        s.palette_edit = TextEdit::new("show flamingos");
        s.palette_typed();
        s.palette_run(None);
        assert!(s.palette.is_none());
        assert!(matches!(s.panel, Panel::Hunt));
        assert_eq!(
            s.palette_recent.first().map(|r| r.2.as_str()),
            Some("hunt|cocaine-flamingos")
        );
        s.open_palette();
        s.palette_edit = TextEdit::new("nearest atm");
        s.palette_typed();
        s.palette_run(None);
        assert!(s.picking_me, "asks where the player is first");
        s.place_me(Point {
            x: -1200.0,
            y: 1500.0,
        });
        assert!(matches!(s.panel, Panel::Place(_)), "then opens the nearest");
        assert!(s.route.is_some());
    }

    #[test]
    fn marking_the_target_found_routes_on_to_the_next() {
        let Some(mut s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        s.place_me(Point {
            x: -1200.0,
            y: 1500.0,
        });
        s.hunt_nearest();
        let first = s.hunt_target.clone().unwrap();
        s.toggle_found(&first, crate::model::FLAMINGOS);
        let second = s.hunt_target.clone().expect("a next target");
        assert_ne!(first, second);
        assert!(s.route.is_some());
        let (found, total) = s.completion();
        assert!(found >= 1 && total > found);
    }
}

/// Timings of what a keystroke, a filter or a sort runs, over the real bundle. Run with
/// `cargo test --release -p atlas-app hot_paths -- --nocapture` for the numbers; release builds
/// hold them to a budget.
#[cfg(test)]
mod hot_paths {
    use std::time::Instant;

    use super::*;
    use crate::browse::Cond;
    use crate::route::Route;

    fn state() -> Option<State> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let atlas = atlas_core::Atlas::from_bytes(&std::fs::read(path).ok()?).ok()?;
        let mut s = State::new(atlas_theme::Theme::fallback(), Route::Map { at: None });
        s.land(atlas);
        Some(s)
    }

    /// The median of `f` over a few runs, in ms (a busy machine skews the worst run).
    fn median(mut f: impl FnMut()) -> f64 {
        let mut t: Vec<f64> = (0..7)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        t.sort_by(f64::total_cmp);
        t[t.len() / 2]
    }

    fn budget(what: &str, ms: f64, max: f64) {
        println!("{what}: {ms:.3} ms");
        if !cfg!(debug_assertions) {
            assert!(ms < max, "{what} took {ms:.3} ms (budget {max} ms)");
        }
    }

    /// Each piece of the work done ahead after landing is a task of its own on the web, so the
    /// slowest piece is the longest task it can make.
    #[test]
    fn work_done_ahead_comes_in_small_pieces() {
        let Some(mut s) = state() else { return };
        let mut slowest = 0.0f64;
        loop {
            let t = Instant::now();
            if !s.warm_step() {
                break;
            }
            slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
        }
        budget("work done ahead (slowest piece)", slowest, 8.0);
    }

    #[test]
    fn hot_paths_answer_within_a_frame() {
        let Some(mut s) = state() else { return };
        let atlas = s.atlas().expect("landed");
        let names = Arc::clone(s.entity_names());
        let mut typed = String::new();
        let mut keys = 0.0f64;
        for c in "gun store vice beach".chars() {
            typed.push(c);
            keys = keys.max(median(|| {
                std::hint::black_box(crate::model::live(&atlas, Some(&names), &typed, None));
            }));
        }
        budget("search keystroke (slowest key)", keys, 6.0);
        // One letter matches the most: the worst keystroke there is. The app works these out
        // at idle after landing (`State::warm_step`), so typing one reuses the answer; this
        // holds the cold answer to a frame's budget all the same.
        let mut letter = (0.0f64, ' ');
        for c in ('a'..='z').chain('0'..='9') {
            let ms = median(|| {
                std::hint::black_box(crate::model::live(
                    &atlas,
                    Some(&names),
                    &c.to_string(),
                    None,
                ));
            });
            if ms > letter.0 {
                letter = (ms, c);
            }
        }
        budget(
            &format!("search, one letter (slowest: {})", letter.1),
            letter.0,
            8.0,
        );
        for kind in ["robbery", "vehicle", "weapon"] {
            let records = s.records_for(kind).expect("records");
            let mut q = ListQuery::new(kind);
            budget(
                &format!("{kind}: run"),
                median(|| {
                    std::hint::black_box(browse::run(&records.items, &q));
                }),
                2.0,
            );
            q.q = "a".into();
            budget(
                &format!("{kind}: run with text"),
                median(|| {
                    std::hint::black_box(browse::run(&records.items, &q));
                }),
                2.0,
            );
            let first = records.facets.first().map(|f| f.key.clone());
            if let Some(key) = first {
                q.set(
                    &key,
                    Some(Cond::Range {
                        min: Some(1.0),
                        max: None,
                    }),
                );
            }
            budget(
                &format!("{kind}: facet stats"),
                median(|| {
                    std::hint::black_box(browse::FacetStats::of(&records, &q));
                }),
                2.0,
            );
        }
        let _ = &mut s;
    }
}

#[cfg(test)]
mod facet_stats {
    use super::*;
    use crate::browse::{Cond, FacetStats, HIST_BINS, choice_counts, histogram, is_steps};
    use crate::route::Route;
    use atlas_core::queries::facets::FacetKind;

    #[test]
    fn one_pass_stats_match_each_facets_own_count() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let Some(atlas) = std::fs::read(path)
            .ok()
            .and_then(|b| atlas_core::Atlas::from_bytes(&b).ok())
        else {
            return;
        };
        let mut s = State::new(atlas_theme::Theme::fallback(), Route::Map { at: None });
        s.land(atlas);
        for kind in ["robbery", "vehicle", "weapon", "mission"] {
            let Some(records) = s.records_for(kind) else {
                continue;
            };
            let mut queries = vec![ListQuery::new(kind)];
            let mut q = ListQuery::new(kind);
            q.q = "an".into();
            queries.push(q.clone());
            for f in records.facets.iter().take(3) {
                match &f.kind {
                    FacetKind::Choice { values } if !values.is_empty() => {
                        q.toggle_value(&f.key, &values[0].value)
                    }
                    FacetKind::Range { min, max, .. } => q.set(
                        &f.key,
                        Some(Cond::Range {
                            min: Some((min + max) / 3.0),
                            max: None,
                        }),
                    ),
                    FacetKind::Toggle { .. } => q.set(&f.key, Some(Cond::Is(true))),
                    _ => {}
                }
                queries.push(q.clone());
            }
            q.unknown = true;
            queries.push(q);
            for q in &queries {
                let stats = FacetStats::of(&records, q);
                for f in records.facets.iter() {
                    match &f.kind {
                        FacetKind::Range { min, max, .. } if !is_steps(&f.kind) => assert_eq!(
                            stats.bins(&f.key),
                            Some(
                                histogram(&records.items, q, &f.key, (*min, *max), HIST_BINS)
                                    .as_slice()
                            ),
                            "{kind} {} {q:?}",
                            f.key
                        ),
                        _ => assert_eq!(
                            stats.counts(&f.key),
                            Some(&choice_counts(&records.items, q, &f.key)),
                            "{kind} {} {q:?}",
                            f.key
                        ),
                    }
                }
            }
        }
    }
}
