import SwiftUI

/// One record in full: a vehicle's ratings, a score's take, every fact with
/// how it is known, where it is on the map, what it links to and the sources.
struct EntityCard: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    let id: String

    var body: some View {
        Group {
            switch model.entities[id] ?? .idle {
            case let .loaded(detail): content(detail)
            case let .failed(error): FailureView(error: error) { await model.loadEntity(id) }
            default: ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .navigationBarTitleDisplayMode(.large)
        .task(id: id) { await model.loadEntity(id) }
    }

    private func content(_ detail: EntityDetail) -> some View {
        let e = detail.entity
        let ratings = Facts.ratings(e)
        let places = detail.places
        let lines = Facts.lines(e, skipping: Facts.ratingKeys.union(e.type == "vehicle" ? EntityCard.inHeader : []))
        let color = Color(hex: Theme.hex(for: e.type))
        return List {
            Section {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 8) {
                        Label {
                            Text(EntityType.name(e.type)).foregroundStyle(Theme.salt)
                        } icon: {
                            Image(systemName: EntityType.symbol(e.type)).foregroundStyle(color)
                        }
                        .archivo(.text(weight: 600), 14, relativeTo: .footnote)
                        ChapterBadge(chapter: e.chapterInfo.chapter)
                        Spacer()
                        StatusDot(status: e.verification)
                    }
                    if let line = detail.vehicleLine {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(line).font(.title3.weight(.semibold))
                            Text(spawnSummary(detail))
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                    } else if let sentence = detail.sentence {
                        Text(sentence).font(.body).foregroundStyle(.secondary)
                    }
                    if let take = e.take {
                        Text(take)
                            .display(44, relativeTo: .largeTitle)
                            .foregroundStyle(Theme.bleach)
                            .accessibilityLabel("Take \(take)")
                    }
                }
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets(top: 4, leading: 20, bottom: 12, trailing: 20))
                .listRowSeparator(.hidden)
            }
            .listRowBackground(Theme.asphalt)

            if !ratings.isEmpty {
                Section("Ratings") {
                    ForEach(ratings) { r in
                        HStack(spacing: 12) {
                            Text(r.label).frame(width: 104, alignment: .leading)
                            RatingBar(value: r.value, color: Intent.cars.color)
                            Text(String(format: "%.1f", r.value)).font(.body.monospacedDigit().weight(.semibold)).frame(width: 36, alignment: .trailing)
                            StatusDot(status: r.status)
                        }
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("\(r.label) \(String(format: "%.1f", r.value)) out of 10, \(r.status.name)")
                    }
                }
                .listRowBackground(Theme.asphalt)
            }

            if !places.isEmpty {
                Section {
                    ForEach(places.prefix(6)) { p in
                        Button { model.open(.place(p.id)) } label: {
                            PlaceRowLabel(name: p.name, detail: p.area ?? "", color: Theme.hex(for: e.type),
                                          trailing: model.me.map { Distance.text(Distance.between($0, p.position)) })
                        }
                        .foregroundStyle(.primary)
                    }
                    if places.count > 6 {
                        Button(detail.placesLabel) { model.showAll(places.map(\.position)) }
                    }
                } header: {
                    Text(e.type == "vehicle" ? "Spawns" : "On the map")
                }
                .listRowBackground(Theme.asphalt)
            }

            if !lines.isEmpty {
                Section("Facts") {
                    ForEach(lines) { line in
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            StatusDot(status: line.status)
                            Text(line.label).foregroundStyle(.secondary)
                            Spacer(minLength: 12)
                            Text(line.value).fontWeight(.medium).multilineTextAlignment(.trailing)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                .listRowBackground(Theme.asphalt)
            }

            let linked = detail.linked
            if !linked.isEmpty {
                Section("Linked") {
                    ForEach(linked.prefix(12)) { l in
                        NavigationLink(value: Screen.entity(l.id)) {
                            Label {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(l.name)
                                    Text(EntityType.name(l.type) + (l.rel.isEmpty ? "" : " · \(l.rel.replacingOccurrences(of: "-", with: " "))"))
                                        .font(.footnote).foregroundStyle(.secondary)
                                }
                            } icon: {
                                Image(systemName: EntityType.symbol(l.type)).foregroundStyle(Color(hex: Theme.hex(for: l.type)))
                            }
                        }
                        .cardSource(.entity(l.id), in: cards)
                    }
                }
                .listRowBackground(Theme.asphalt)
            }

            if !detail.unknown.isEmpty {
                Section {
                    Text(detail.unknown.joined(separator: ", "))
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                } header: {
                    Text("No source yet")
                } footer: {
                    Text("These stay unknown until a source records them. Know one? Open a data correction on GitHub.")
                }
                .listRowBackground(Theme.asphalt)
            }

            if !detail.citations.isEmpty {
                Section("Sources") {
                    ForEach(detail.citations, id: \.id) { c in
                        if let url = URL(string: c.url) {
                            Link(destination: url) {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(c.name)
                                    Text(c.license).font(.footnote).foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }
                .listRowBackground(Theme.asphalt)
            }
        }
        .sheetList()
        .navigationTitle(e.name)
        .safeAreaInset(edge: .bottom) { dock(detail) }
    }

    /// Facts a vehicle's header already says.
    static let inHeader: Set<String> = ["make", "vehicleClass", "year", "mapGroups", "spawnCount"]

    /// "4 spawn points · Hyper, Standout Vehicle spawn groups".
    private func spawnSummary(_ detail: EntityDetail) -> String {
        let n = detail.placeCount
        let points = n == 0 ? "No mapped spawns" : "\(n) spawn point\(n == 1 ? "" : "s")"
        guard let groups = detail.spawnGroups else { return points }
        return "\(points) · \(groups) spawn group\(groups.contains(",") ? "s" : "")"
    }

    private func dock(_ detail: EntityDetail) -> some View {
        let e = detail.entity
        let places = detail.places
        return Dock {
            if places.count == 1, let p = places.first {
                let route = model.routeFor(p.position)
                Button {
                    Task { await model.requestRoute(to: p.position) }
                } label: {
                    Label(route.map { "\(Distance.text($0.distance)) · \(Distance.time($0.seconds))" } ?? "Route", systemImage: "car.fill").dockButton()
                }
                .primaryAction()
            } else if places.count > 1 {
                Button {
                    model.showAll(places.map(\.position))
                } label: {
                    Label(detail.placesLabel, systemImage: "map.fill").dockButton()
                }
                .primaryAction()
            }
            if e.type == "collectible", e.id == "collectible:\(Hunt.flamingoCategory)" {
                Button { model.open(intent: .flamingos) } label: { Label("Hunt", systemImage: "bird.fill").dockButton() }
                    .secondaryAction()
            }
            if let url = URL(string: e.url) {
                ShareLink(item: url, subject: Text(e.name)) {
                    Image(systemName: "square.and.arrow.up").font(.body.weight(.semibold)).frame(width: 28)
                }
                .secondaryAction()
                .accessibilityLabel("Share \(e.name)")
            }
        }
    }
}
