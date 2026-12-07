import SwiftUI

/// The cocaine flamingo hunt: what's left, nearest first, with progress kept on this phone.
struct HuntView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    @State private var showFound = false

    var body: some View {
        let progress = model.huntProgress
        List {
            Section {
                HuntHeader(found: progress.found, total: progress.total, measuredFromMe: model.me != nil)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: 4, leading: 20, bottom: 8, trailing: 20))
                    .listRowSeparator(.hidden)
            }
            .listRowBackground(Theme.asphalt)
            switch model.hunt {
            case let .loaded(hits):
                let open = hits.filter { !model.isFound($0.place.id) }
                let done = hits.filter { model.isFound($0.place.id) }
                Section("To find · \(open.count)") {
                    ForEach(open) { hit in row(hit, found: false).listRowBackground(Theme.asphalt) }
                }
                if !done.isEmpty {
                    Section(isExpanded: $showFound) {
                        ForEach(done) { hit in row(hit, found: true) }
                    } header: {
                        Text("Found · \(done.count)")
                    }
                    .listRowBackground(Theme.asphalt)
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadHunt() }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle("Cocaine flamingos")
        .navigationBarTitleDisplayMode(.large)
        .safeAreaInset(edge: .bottom) {
            if let next = model.nextFlamingo {
                Dock {
                    Button {
                        model.open(.place(next.place.id))
                    } label: {
                        Label(nextLabel(next), systemImage: "location.north.line.fill").dockButton()
                    }
                    .primaryAction()
                    .tint(Intent.flamingos.color)
                }
            }
        }
        .animation(Motion.small, value: model.found)
        .task { await model.loadHunt() }
    }

    private func nextLabel(_ hit: PlaceHit) -> String {
        guard let d = hit.distance else { return "Next flamingo" }
        return "Nearest: \(Distance.text(d))\(hit.direction.map { " \($0)" } ?? "")"
    }

    /// "No. 45 · Vice City": the set number from the id, then the wider area (every flamingo shares one description).
    private func subtitle(_ hit: PlaceHit) -> String {
        let number = hit.place.id.firstMatch(of: /_0*(\d+)$/).map { "No. \($0.1)" }
        return ([number] + hit.place.area.dropFirst().prefix(1).map(Optional.some)).compactMap { $0 }.joined(separator: " · ")
    }

    private func row(_ hit: PlaceHit, found: Bool) -> some View {
        NavigationLink(value: Screen.place(hit.place.id)) {
            HStack(spacing: 12) {
                Image(systemName: found ? "checkmark.circle.fill" : "bird.fill")
                    .foregroundStyle(found ? Color.green : Intent.flamingos.color)
                    .font(.title3)
                    .frame(width: 28)
                VStack(alignment: .leading, spacing: 2) {
                    Text(hit.place.area.first ?? hit.place.name).font(.body.weight(.medium)).lineLimit(1)
                    Text(subtitle(hit)).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 6)
                if let d = hit.distance {
                    VStack(alignment: .trailing, spacing: 0) {
                        Text(Distance.text(d)).font(.subheadline.monospacedDigit().weight(.semibold))
                        if let dir = hit.direction { Text(dir).font(.caption2.weight(.bold)).foregroundStyle(.secondary) }
                    }
                }
            }
            .opacity(found ? 0.6 : 1)
        }
        .cardSource(.place(hit.place.id), in: cards)
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
            Button(found ? "Not found" : "Found", systemImage: found ? "arrow.uturn.backward" : "checkmark") {
                model.toggleFound(hit.place.id)
            }
            .tint(found ? .gray : .green)
        }
        .swipeActions(edge: .trailing) {
            Button("Map", systemImage: "map") { model.show(hit.place.position, zoom: 17) }.tint(.blue)
            Button("Route", systemImage: "car") { Task { await model.requestRoute(to: hit.place.position) } }.tint(Theme.sodium)
        }
        .contextMenu {
            Button(found ? "Mark not found" : "Mark found", systemImage: found ? "arrow.uturn.backward" : "checkmark") { model.toggleFound(hit.place.id) }
            Button("Show on the map", systemImage: "map") { model.show(hit.place.position, zoom: 17) }
            if let url = URL(string: hit.url) { ShareLink(item: url) }
        }
    }
}

struct HuntHeader: View {
    let found: Int
    let total: Int
    let measuredFromMe: Bool

    var body: some View {
        HStack(spacing: 18) {
            ZStack {
                Circle().stroke(Theme.rule, lineWidth: 6)
                Circle()
                    .trim(from: 0, to: CGFloat(found) / CGFloat(max(total, 1)))
                    .stroke(Intent.flamingos.color, style: StrokeStyle(lineWidth: 6, lineCap: .butt))
                    .rotationEffect(.degrees(-90))
                VStack(spacing: 0) {
                    Text("\(found)").display(30, relativeTo: .title1).monospacedDigit().contentTransition(.numericText())
                    Text("of \(total)").font(.caption2.weight(.semibold)).foregroundStyle(.secondary)
                }
            }
            .frame(width: 86, height: 86)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(found) of \(total) found")
            VStack(alignment: .leading, spacing: 6) {
                Text(found == total ? "Every flamingo found." : "\(total - found) left to find")
                    .font(.headline)
                Text(measuredFromMe
                     ? "Nearest first, from your pin. Swipe right on one you've found."
                     : "Nearest first, from the middle of the island. Hold a finger on the map where you are.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 6)
        .padding(.horizontal, 4)
    }
}
