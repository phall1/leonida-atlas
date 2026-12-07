import Foundation
import Observation
import SwiftUI

/// A screen in the sheet's navigation stack.
enum Screen: Hashable, Sendable {
    case intent(Intent)
    case entity(String)
    case place(String)
    case category(String)
    case results(String)
}

/// The sheet's three heights: the search bar, half the screen, all of it.
enum SheetHeight {
    static let peek = PresentationDetent.height(92)
    static let all: Set<PresentationDetent> = [peek, .medium, .large]
}

/// A place held under a finger on the map: a peek, without leaving the map.
struct Peek: Equatable, Sendable {
    let place: MapPlaceRef
}

/// What the map should show, derived from the screen. `RootView` sends the
/// difference over the bridge.
struct MapState: Equatable, Sendable {
    var markers: [MapMarker] = []
    var route: [[Double]] = []
    var found: [String] = []
    var selected: String?
    var dim = false
    var me: MapPoint?
    var layers: [String]?
}

/// The app's state and everything that changes it. Views read it; map events
/// and taps call its methods; requests run as structured tasks owned by views.
@Observable
@MainActor
final class AppModel {
    enum Stage { case landing, map }

    // Navigation
    var stage: Stage = .landing
    var detent: PresentationDetent = .medium
    var path: [Screen] = []
    var query = ""
    var searchFocused = false

    // Saved on the phone
    private(set) var saved = Saved.load()

    // Data
    let client: AtlasClient
    private(set) var index: SearchIndex?
    private(set) var catalog: Catalog?
    private(set) var rankings: [Intent: Loadable<RankingBundle>] = [:]
    private(set) var plans: [Int: Loadable<PlannerResult>] = [:]
    private(set) var hunt: Loadable<[PlaceHit]> = .idle
    private(set) var entities: [String: Loadable<EntityDetail>] = [:]
    private(set) var places: [String: Loadable<PlaceDetail>] = [:]
    private(set) var placeEntities: [String: [EntityDetail]] = [:]
    private(set) var categoryPlaces: [String: Loadable<[PlaceHit]>] = [:]
    private(set) var results: [String: Loadable<SearchResult>] = [:]

    // Map
    let map: MapController
    var hiddenLayers: Set<String> = []
    private(set) var tilted = false
    private(set) var mapReady = false
    private(set) var route: (target: Position, route: Route)?
    var peek: Peek?
    /// A route asked for before the player said where they are.
    private var routeWaiting: Position?

    // Feedback
    var toast: String?
    private(set) var foundPulse = 0
    private(set) var pressPulse = 0
    private(set) var settlePulse = 0

    init(client: AtlasClient = AtlasClient(), map: MapController? = nil) {
        self.client = client
        self.map = map ?? MapController()
    }

    // MARK: Start-up

    func start() async {
        async let index = Self.loadIndex()
        async let catalog = try? client.get(API.catalog, policy: .fresh(for: 86400))
        self.index = await index
        self.catalog = await catalog
    }

    private nonisolated static func loadIndex() async -> SearchIndex? {
        guard let url = BundledData.directory?.appending(path: "search.json"), let data = try? Data(contentsOf: url) else { return nil }
        return try? SearchIndex(json: data)
    }

    // MARK: Saved state

    var found: Set<String> { saved.found }
    var me: Position? { saved.me }
    var chapter: Int { saved.chapter }
    var recents: [String] { saved.recents }

    private func update(_ change: (inout Saved) -> Void) {
        change(&saved)
        saved.save()
    }

    func isFound(_ id: String) -> Bool { saved.found.contains(id) }

    func toggleFound(_ id: String) {
        let now = !isFound(id)
        update { if now { $0.found.insert(id) } else { $0.found.remove(id) } }
        if now {
            foundPulse += 1
            let count = huntProgress.found
            toast = "Found \(count) of \(Hunt.flamingoTotal)"
        }
    }

    func setMe(_ p: Position?) {
        update { $0.me = p }
        if let p, case let .loaded(hits) = hunt { hunt = .loaded(Self.measure(hits, from: p)) }
        if let p, let target = routeWaiting {
            routeWaiting = nil
            Task { await self.routeTo(target, from: p) }
        }
    }

    func setChapter(_ chapter: Int) {
        update { $0.chapter = chapter }
        settlePulse += 1
    }

    func forgetRecent(_ query: String) { update { $0.recents.removeAll { $0 == query } } }

    // MARK: Navigation

    var screen: Screen? { path.last }

    func enterMap(_ screen: Screen? = nil, detent: PresentationDetent = .medium) {
        withAnimation(.smooth(duration: 0.45)) { stage = .map }
        path = screen.map { [$0] } ?? []
        self.detent = detent
    }

    func goHome() {
        path = []
        query = ""
        route = nil
        peek = nil
        withAnimation(.smooth(duration: 0.45)) { stage = .landing }
        map.send(.reset)
    }

    func open(_ screen: Screen) {
        if stage == .landing { enterMap(screen); return }
        if path.last == screen { return }
        path.append(screen)
        if detent == SheetHeight.peek { detent = .medium }
    }

    func open(intent: Intent) {
        query = ""
        open(.intent(intent))
    }

    /// Submitting a query: an intent if it names one, otherwise the atlas's search.
    func submit(_ text: String) {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return }
        update { $0.remember(q) }
        searchFocused = false
        if let intent = Words.intent(q) {
            open(intent: intent)
        } else {
            open(.results(q))
        }
    }

    func local(_ text: String) -> Found? {
        guard let index, !text.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        return index.find(text)
    }

    // MARK: Loading (each returns at once if already loaded)

    func loadRanking(_ intent: Intent) async {
        if rankings[intent]?.value != nil || rankings[intent]?.isLoading == true { return }
        if let bundle = BundledData.ranking(intent) {
            rankings[intent] = .loaded(bundle)
            for detail in bundle.previews { entities[detail.id] = .loaded(detail) }
            return
        }
        rankings[intent] = .loading
        do {
            let page = try await client.get(IntentQuery.ranking(intent))
            var previews: [EntityDetail] = []
            for item in page.items.prefix(IntentQuery.previews[intent] ?? 6) {
                if let detail = try? await client.get(API.entity(item.id)) {
                    previews.append(detail)
                    entities[detail.id] = .loaded(detail)
                }
            }
            rankings[intent] = .loaded(RankingBundle(page: page, previews: previews))
        } catch {
            rankings[intent] = .failed(error)
        }
    }

    func loadPlan(_ chapter: Int) async {
        if plans[chapter]?.value != nil { return }
        if let bundle = BundledData.plan {
            for c in bundle.chapters { plans[c.chapter] = .loaded(c.plan) }
            if plans[chapter]?.value != nil { return }
        }
        plans[chapter] = .loading
        do { plans[chapter] = .loaded(try await client.get(API.chapterPlan(chapter))) } catch { plans[chapter] = .failed(error) }
    }

    func loadHunt() async {
        if hunt.value != nil || hunt.isLoading { return }
        if let bundle = BundledData.hunt {
            hunt = .loaded(me.map { Self.measure(bundle.hits, from: $0) } ?? bundle.hits)
            return
        }
        hunt = .loading
        do { hunt = .loaded(try await client.get(IntentQuery.hunt(from: me ?? Hunt.centre))) } catch { hunt = .failed(error) }
    }

    func loadEntity(_ id: String) async {
        if entities[id]?.value != nil { return }
        entities[id] = .loading
        do { entities[id] = .loaded(try await client.get(API.entity(id))) } catch { entities[id] = .failed(error) }
    }

    func loadPlace(_ id: String) async {
        if places[id]?.value == nil {
            places[id] = .loading
            do { places[id] = .loaded(try await client.get(API.place(id))) } catch {
                places[id] = .failed(error)
                return
            }
        }
        guard let detail = places[id]?.value, placeEntities[id] == nil else { return }
        // The records that describe this place; ids that don't exist are simply absent.
        let client = client
        let found = await withTaskGroup(of: (Int, EntityDetail?).self) { group in
            for (i, entityId) in detail.entityIds.enumerated() {
                group.addTask { (i, try? await client.get(API.entity(entityId))) }
            }
            var out: [(Int, EntityDetail)] = []
            for await (i, d) in group { if let d { out.append((i, d)) } }
            return out.sorted { $0.0 < $1.0 }.map(\.1)
        }
        placeEntities[id] = found
        for d in found { entities[d.id] = .loaded(d) }
    }

    func loadCategory(_ id: String) async {
        if categoryPlaces[id]?.value != nil { return }
        categoryPlaces[id] = .loading
        let from = me ?? Hunt.centre
        do { categoryPlaces[id] = .loaded(try await client.get(API.nearby(x: from.x, y: from.y, radius: 40000, category: id, limit: 200))) } catch {
            categoryPlaces[id] = .failed(error)
        }
    }

    func loadResults(_ q: String) async {
        if results[q]?.value != nil { return }
        results[q] = .loading
        do { results[q] = .loaded(try await client.get(API.search(q, near: me, limit: 30))) } catch { results[q] = .failed(error) }
    }

    func category(_ id: String) -> Category? { catalog?.categories.first { $0.id == id } }

    // MARK: Hunt

    var huntProgress: (found: Int, total: Int) {
        let ids = hunt.value?.map(\.place.id) ?? []
        return (ids.isEmpty ? saved.found.filter { $0.contains("flamingo") }.count : ids.filter(isFound).count, Hunt.flamingoTotal)
    }

    /// The same hits measured again from the player, nearest first (`measuredFrom` on the web).
    static func measure(_ hits: [PlaceHit], from: Position) -> [PlaceHit] {
        hits.map { hit in
            var hit = hit
            hit.distance = Distance.between(from, hit.place.position).rounded()
            hit.direction = Distance.compass(from: from, to: hit.place.position)
            return hit
        }.sorted { ($0.distance ?? 0) < ($1.distance ?? 0) }
    }

    var nextFlamingo: PlaceHit? { hunt.value?.first { !isFound($0.place.id) } }

    // MARK: Routes

    func requestRoute(to target: Position) async {
        guard let me else {
            routeWaiting = target
            detent = SheetHeight.peek
            toast = "Hold a finger on the map where you are"
            return
        }
        await routeTo(target, from: me)
    }

    private func routeTo(_ target: Position, from: Position) async {
        do {
            let r = try await client.get(API.route(from: from, to: target))
            route = (target, r)
            settlePulse += 1
            map.send(.fit(r.path.map { MapPoint(x: $0[0], y: $0[1]) }, maxZoom: 16.5))
        } catch {
            toast = error.message
        }
    }

    func routeFor(_ target: Position) -> Route? {
        guard let route, route.target == target else { return nil }
        return route.route
    }

    func clearRoute() { route = nil }

    // MARK: Map

    func handle(_ event: MapEvent) {
        switch event {
        case .ready:
            mapReady = true
        case .firstFrame:
            break
        case let .tapPlace(place):
            peek = nil
            open(.place(place.id))
        case .tapMap:
            peek = nil
        case let .longPress(place, at):
            pressPulse += 1
            if let place {
                peek = Peek(place: place)
            } else {
                setMe(at.position)
                toast = "You're here. Distances measure from this pin."
            }
        case .moveStart(byUser: true):
            if detent == .large { detent = .medium }
        case .moveStart:
            break
        case let .camera(_, _, _, tilted):
            self.tilted = tilted
        case .error:
            break
        }
    }

    func toggleTilt() {
        tilted.toggle()
        map.send(.tilt(tilted))
    }

    func toggleLayer(_ id: String) {
        if hiddenLayers.contains(id) { hiddenLayers.remove(id) } else { hiddenLayers.insert(id) }
    }

    /// The map for the current screen.
    var mapState: MapState {
        var state = MapState()
        state.found = Array(saved.found).sorted()
        state.me = me.map(MapPoint.init)
        state.layers = hiddenLayers.isEmpty ? nil : catalog?.layers.map(\.id).filter { !hiddenLayers.contains($0) }
        if let route { state.route = route.route.path }
        guard stage == .map else { return state }
        switch screen {
        case let .intent(intent) where intent == .cars || intent == .scores:
            let previews = rankings[intent]?.value?.previews ?? []
            state.markers = previews.flatMap { d in
                d.places.prefix(12).enumerated().map { i, p in MapMarker(id: p.id, name: d.entity.name, x: p.position.x, y: p.position.y, color: intent.hex, label: i == 0) }
            }
            state.dim = true
        case .intent(.flamingos):
            // Only the nearest is named: 125 labels would hide the island.
            let next = nextFlamingo?.place.id
            state.markers = (hunt.value ?? []).filter { !isFound($0.place.id) }.map { hit in
                var m = marker(hit, color: Intent.flamingos.hex)
                m.label = hit.place.id == next
                return m
            }
            state.dim = true
        case let .entity(id):
            if let d = entities[id]?.value {
                state.markers = d.places.prefix(60).enumerated().map { i, p in MapMarker(id: p.id, name: d.entity.name, x: p.position.x, y: p.position.y, color: Theme.hex(for: d.entity.type), label: i == 0) }
                state.dim = !state.markers.isEmpty
            }
        case let .place(id):
            state.selected = id
            if let hit = places[id]?.value?.hit { state.markers = [marker(hit, color: category(hit.place.category)?.color ?? "#ffb05c")] }
        case let .category(id):
            let color = category(id)?.color ?? "#ffb05c"
            state.markers = (categoryPlaces[id]?.value ?? []).map { marker($0, color: color) }
            state.dim = true
        case let .results(q):
            state.markers = (results[q]?.value?.hits.prefix(20) ?? []).map { marker($0, color: category($0.place.category)?.color ?? "#ffb05c") }
            state.dim = !state.markers.isEmpty
        default:
            if let found = local(query) {
                state.markers = found.places.map { MapMarker(id: $0.id, name: $0.name, x: $0.position.x, y: $0.position.y, color: $0.color, label: true) }
            }
        }
        if let peek { state.selected = peek.place.id }
        return state
    }

    private func marker(_ hit: PlaceHit, color: String) -> MapMarker {
        MapMarker(id: hit.place.id, name: hit.place.name, x: hit.place.position.x, y: hit.place.position.y, color: color, label: true)
    }

    /// Sends what changed, and moves the camera when the set of things shown changes.
    func apply(_ new: MapState, after old: MapState?) {
        map.send(.setLayers(new.layers))
        map.send(.setDim(new.dim))
        map.send(.setFound(new.found))
        map.send(.setMe(new.me))
        map.send(.setRoute(new.route))
        map.send(.setSelected(new.selected))
        map.send(.setMarkers(new.markers))
        guard new.route.isEmpty || old?.route == new.route else { return }
        let ids = new.markers.map(\.id)
        guard ids != old?.markers.map(\.id), !ids.isEmpty else { return }
        if case .place = screen, let m = new.markers.first {
            map.send(.flyTo(MapPoint(x: m.x, y: m.y), zoom: 15.5))
        } else {
            map.send(.fit(new.markers.map { MapPoint(x: $0.x, y: $0.y) } + (new.me.map { [$0] } ?? []), maxZoom: 15))
        }
    }

    func show(_ position: Position, zoom: Double = 16) {
        detent = SheetHeight.peek
        map.send(.flyTo(MapPoint(position), zoom: zoom))
    }

    func showAll(_ points: [Position]) {
        guard !points.isEmpty else { return }
        detent = SheetHeight.peek
        map.send(.fit(points.map(MapPoint.init), maxZoom: 15))
    }
}

extension Theme {
    /// A colour per record type, for markers and badges.
    static func hex(for type: String) -> String {
        ["vehicle": "#ffb05c", "robbery": "#ff6a6a", "collectible": "#ff7cc3", "mission": "#5ad7ff", "property": "#a78bfa", "species": "#34d399", "weapon": "#f87171"][type] ?? "#ffb05c"
    }
}
