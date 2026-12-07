import SwiftUI

/// One place: what it is, where, the records that describe it, what's near, and a route there.
struct PlaceCard: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    let id: String

    var body: some View {
        Group {
            switch model.places[id] ?? .idle {
            case let .loaded(detail): content(detail)
            case let .failed(error): FailureView(error: error) { await model.loadPlace(id) }
            default: ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .navigationBarTitleDisplayMode(.large)
        .task(id: id) { await model.loadPlace(id) }
    }

    private func content(_ detail: PlaceDetail) -> some View {
        let p = detail.hit.place
        let color = Color(hex: Theme.Tone.hex(detail.category.tone, fallback: detail.category.color))
        let route = model.routeFor(p.position)
        return List {
            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Label(detail.category.name, systemImage: Glyph.symbol(layer: detail.category.layer, category: detail.category.id))
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(color)
                    if !p.area.isEmpty {
                        Text(p.area.joined(separator: ", ")).font(.subheadline).foregroundStyle(.secondary)
                    }
                    if let text = p.description ?? p.hint {
                        Text(text).font(.body).padding(.top, 2)
                    }
                    HStack(spacing: 14) {
                        if let me = model.me {
                            let d = Distance.between(me, p.position)
                            Label("\(Distance.text(d)) \(Distance.compass(from: me, to: p.position))", systemImage: "location.north.line")
                        }
                        if let route {
                            Label("\(Distance.text(route.distance)) by road, \(Distance.time(route.seconds))", systemImage: "car")
                        }
                    }
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.secondary)
                }
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets(top: 4, leading: 20, bottom: 12, trailing: 20))
                .listRowSeparator(.hidden)
            }
            .listRowBackground(Theme.asphalt)

            if let described = model.placeEntities[id], !described.isEmpty {
                Section("About it") {
                    ForEach(described) { d in
                        NavigationLink(value: Screen.entity(d.id)) {
                            VStack(alignment: .leading, spacing: 4) {
                                Label(d.entity.name, systemImage: EntityType.symbol(d.entity.type)).font(.body.weight(.semibold))
                                let lines = Facts.lines(d.entity).prefix(3)
                                ForEach(lines) { line in
                                    HStack(spacing: 6) {
                                        StatusDot(status: line.status)
                                        Text(line.label).foregroundStyle(.secondary)
                                        Spacer()
                                        Text(line.value)
                                    }
                                    .font(.footnote)
                                }
                            }
                        }
                        .cardSource(.entity(d.id), in: cards)
                    }
                }
                .listRowBackground(Theme.asphalt)
            }

            if !detail.nearby.isEmpty {
                Section("Nearby") {
                    ForEach(detail.nearby.prefix(6)) { hit in
                        NavigationLink(value: Screen.place(hit.place.id)) {
                            PlaceRowLabel(name: hit.place.name, detail: hit.categoryName, glyph: Glyph.symbol(layer: hit.layer, category: hit.place.category),
                                          trailing: hit.distance.map { "\(Distance.text($0)) \(hit.direction ?? "")" })
                        }
                    }
                }
                .listRowBackground(Theme.asphalt)
            }

            Section {
                LabeledContent("Position", value: "\(Int(p.position.x)), \(Int(p.position.y))")
                LabeledContent("Sources", value: p.sources.joined(separator: ", "))
                LabeledContent("Confidence", value: p.confidence)
            }
            .listRowBackground(Theme.asphalt)
            .font(.footnote)
        }
        .sheetList()
        .navigationTitle(p.name)
        .safeAreaInset(edge: .bottom) { dock(detail) }
        .onDisappear { if model.screen != .place(id) { model.clearRoute() } }
    }

    private func dock(_ detail: PlaceDetail) -> some View {
        let p = detail.hit.place
        let found = model.isFound(p.id)
        return Dock {
            Button {
                Task { await model.requestRoute(to: p.position) }
            } label: {
                Label(model.routeFor(p.position) == nil ? "Route" : "Route shown", systemImage: "car").dockButton()
            }
            .primaryAction()
            if detail.category.collectible {
                Button {
                    model.toggleFound(p.id)
                } label: {
                    Label(found ? "Found" : "Mark found", systemImage: found ? "checkmark.circle" : "circle").dockButton()
                }
                .secondaryAction()
                .tint(found ? .green : nil)
                .accessibilityAddTraits(found ? .isSelected : [])
            }
            if let url = URL(string: detail.hit.url) {
                ShareLink(item: url, subject: Text(p.name)) {
                    Image(systemName: "square.and.arrow.up").font(.body.weight(.semibold)).frame(width: 28)
                }
                .secondaryAction()
                .accessibilityLabel("Share \(p.name)")
            }
        }
    }
}

/// Every place of one kind, nearest first.
struct CategoryView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    let id: String

    var body: some View {
        let cat = model.category(id)
        List {
            if let cat {
                Section { Text(cat.description).font(.subheadline).foregroundStyle(.secondary) }
                .listRowBackground(Theme.asphalt)
            }
            switch model.categoryPlaces[id] ?? .idle {
            case let .loaded(hits):
                Section("\(hits.count) places") {
                    ForEach(hits) { hit in
                        NavigationLink(value: Screen.place(hit.place.id)) {
                            PlaceRowLabel(name: hit.place.name, detail: hit.place.area.first ?? "", glyph: Glyph.symbol(layer: hit.layer, category: hit.place.category),
                                          trailing: hit.distance.map { Distance.text($0) })
                        }
                        .cardSource(.place(hit.place.id), in: cards)
                        .listRowBackground(Theme.asphalt)
                        .swipeActions(edge: .trailing) {
                            Button("Map", systemImage: "map") { model.show(hit.place.position) }.tint(.blue)
                        }
                    }
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadCategory(id) }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle(cat?.name ?? "Places")
        .navigationBarTitleDisplayMode(.large)
        .task(id: id) { await model.loadCategory(id) }
    }
}

/// The atlas's own search, for what the instant index didn't settle.
struct ResultsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    let query: String

    var body: some View {
        List {
            switch model.results[query] ?? .idle {
            case let .loaded(result):
                if !result.categories.isEmpty {
                    Section("Kinds of place") {
                        ForEach(result.categories.prefix(4)) { cat in
                            NavigationLink(value: Screen.category(cat.id)) {
                                PlaceRowLabel(name: cat.name, detail: "\(Int(cat.count)) on the map", glyph: Glyph.symbol(layer: cat.layer, category: cat.id), trailing: nil)
                            }
                        }
                    }
                    .listRowBackground(Theme.asphalt)
                }
                Section(result.hits.isEmpty ? "Nothing found" : "\(Int(result.total)) places") {
                    ForEach(result.hits) { hit in
                        NavigationLink(value: Screen.place(hit.place.id)) {
                            PlaceRowLabel(name: hit.place.name, detail: [hit.categoryName, hit.place.area.first].compactMap { $0 }.joined(separator: " · "),
                                          glyph: Glyph.symbol(layer: hit.layer, category: hit.place.category), trailing: hit.distance.map { Distance.text($0) })
                        }
                        .cardSource(.place(hit.place.id), in: cards)
                        .listRowBackground(Theme.asphalt)
                    }
                }
                if let things = model.local(query)?.things, !things.isEmpty {
                    Section("Records") {
                        ForEach(things) { t in
                            NavigationLink(value: Screen.entity(t.id)) {
                                Label(t.name, systemImage: EntityType.symbol(t.type))
                            }
                        }
                    }
                    .listRowBackground(Theme.asphalt)
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadResults(query) }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle("“\(query)”")
        .navigationBarTitleDisplayMode(.large)
        .task(id: query) { await model.loadResults(query) }
    }
}
