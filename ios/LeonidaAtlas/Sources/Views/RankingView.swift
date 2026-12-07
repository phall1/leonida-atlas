import SwiftUI

/// Fastest cars or biggest scores, ranked, each row opening its card.
struct RankingView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    let intent: Intent

    var body: some View {
        List {
            switch model.rankings[intent] ?? .idle {
            case let .loaded(bundle):
                Section {
                    if intent == .cars {
                        ForEach(Array(uniqueByName(bundle.page.items.map(VehicleRow.init), name: \.name).enumerated()), id: \.element.id) { rank, row in
                            link(row.id, name: row.name) { VehicleRowView(rank: rank + 1, row: row) }
                        }
                    } else {
                        ForEach(Array(uniqueByName(bundle.page.items.map(ScoreRow.init), name: \.name).enumerated()), id: \.element.id) { rank, row in
                            link(row.id, name: row.name) { ScoreRowView(rank: rank + 1, row: row) }
                        }
                    }
                } footer: {
                    if let note = bundle.page.coverage.first?.note { Text(note) }
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadRanking(intent) }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle(intent.title)
        .navigationBarTitleDisplayMode(.inline)
        .task { await model.loadRanking(intent) }
    }

    private func link(_ id: String, name: String, @ViewBuilder label: () -> some View) -> some View {
        let detail = model.entities[id]?.value
        let places = detail?.places ?? []
        let url = detail.map { URL(string: $0.entity.url) } ?? model.rankings[intent]?.value?.page.items.first { $0.id == id }.flatMap { URL(string: $0.url) }
        return NavigationLink(value: Screen.entity(id), label: label)
            .cardSource(.entity(id), in: cards)
            .swipeActions(edge: .trailing) {
                if !places.isEmpty {
                    Button("Map", systemImage: "map") { model.showAll(places.map(\.position)) }.tint(.blue)
                }
                if let url { ShareLink(item: url) { Label("Share", systemImage: "square.and.arrow.up") }.tint(.gray) }
            }
            .contextMenu {
                if !places.isEmpty {
                    Button("Show on the map", systemImage: "map") { model.showAll(places.map(\.position)) }
                }
                if let url { ShareLink(item: url, subject: Text(name)) }
                Button("Copy name", systemImage: "doc.on.doc") { UIPasteboard.general.string = name }
            } preview: {
                EntityPeekView(id: id, fallbackName: name)
                    .environment(model)
            }
    }
}

struct VehicleRowView: View {
    let rank: Int
    let row: VehicleRow

    var body: some View {
        HStack(spacing: 12) {
            RankNumber(rank: rank, color: Intent.cars.color)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(row.name).font(.body.weight(.semibold)).lineLimit(1)
                    ChapterBadge(chapter: row.chapter)
                }
                Text([row.kind, row.spawns.map { "\(Int($0)) \($0 == 1 ? "spawn" : "spawns")" }].compactMap { $0 }.joined(separator: " · "))
                    .font(.footnote).foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            if let speed = row.speed {
                VStack(alignment: .trailing, spacing: 4) {
                    Text(String(format: "%.1f", speed)).font(.system(.headline, design: .rounded).monospacedDigit())
                    RatingBar(value: speed, color: Intent.cars.color).frame(width: 56)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Speed \(String(format: "%.1f", speed)) out of 10")
            }
        }
        .padding(.vertical, 2)
    }
}

struct ScoreRowView: View {
    let rank: Int
    let row: ScoreRow

    var body: some View {
        HStack(spacing: 12) {
            RankNumber(rank: rank, color: Intent.scores.color)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(row.name).font(.body.weight(.semibold)).lineLimit(1)
                    ChapterBadge(chapter: row.chapter)
                }
                HStack(spacing: 6) {
                    if let security = row.security {
                        Text("\(security.rawValue.capitalized) security")
                            .foregroundStyle(security.color)
                    }
                    if let kind = row.kind { Text(kind).foregroundStyle(.secondary) }
                }
                .font(.footnote)
            }
            Spacer(minLength: 8)
            if let take = row.take {
                Text(take)
                    .font(.system(.headline, design: .rounded).monospacedDigit())
                    .foregroundStyle(Intent.scores.color)
                    .accessibilityLabel("Take \(take)")
            }
        }
        .padding(.vertical, 2)
    }
}

/// A long-press preview of a record: enough to decide without opening it.
struct EntityPeekView: View {
    @Environment(AppModel.self) private var model
    let id: String
    let fallbackName: String

    var body: some View {
        let detail = model.entities[id]?.value
        VStack(alignment: .leading, spacing: 10) {
            Text(detail?.entity.name ?? fallbackName).font(.title3.weight(.bold))
            if let e = detail?.entity {
                Text(e.summary).font(.subheadline).foregroundStyle(.secondary).lineLimit(3)
                let ratings = Facts.ratings(e)
                ForEach(ratings.prefix(4)) { r in
                    HStack {
                        Text(r.label).font(.footnote).frame(width: 96, alignment: .leading)
                        RatingBar(value: r.value)
                        Text(String(format: "%.1f", r.value)).font(.footnote.monospacedDigit())
                    }
                }
                if ratings.isEmpty {
                    ForEach(Facts.lines(e).prefix(4)) { line in
                        HStack {
                            Text(line.label).font(.footnote).foregroundStyle(.secondary)
                            Spacer()
                            Text(line.value).font(.footnote.weight(.semibold))
                        }
                    }
                }
            }
        }
        .padding(18)
        .frame(width: 320, alignment: .leading)
        .task { await model.loadEntity(id) }
    }
}
