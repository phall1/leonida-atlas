import SwiftUI

extension EnvironmentValues {
    /// Rows mark themselves as the source of the card they open, which zooms out of them.
    @Entry var cards: Namespace.ID?
}

extension View {
    /// Marks a row as where `screen` zooms from.
    @ViewBuilder func cardSource(_ screen: Screen, in namespace: Namespace.ID?) -> some View {
        if let namespace { matchedTransitionSource(id: screen, in: namespace) } else { self }
    }
}

/// The sheet over the map: search and the four intents at its root, answers and cards pushed on top.
struct SheetRoot: View {
    @Environment(AppModel.self) private var model
    @Namespace private var cards

    var body: some View {
        @Bindable var model = model
        NavigationStack(path: $model.path) {
            SheetHome()
                .toolbar(.hidden, for: .navigationBar)
                .navigationDestination(for: Screen.self) { screen in
                    destination(screen)
                        .navigationTransition(.zoom(sourceID: screen, in: cards))
                }
        }
        .environment(\.cards, cards)
    }

    @ViewBuilder private func destination(_ screen: Screen) -> some View {
        switch screen {
        case let .intent(intent):
            switch intent {
            case .cars, .scores: RankingView(intent: intent)
            case .flamingos: HuntView()
            case .plan: PlannerView()
            }
        case let .entity(id): EntityCard(id: id)
        case let .place(id): PlaceCard(id: id)
        case let .category(id): CategoryView(id: id)
        case let .results(q): ResultsView(query: q)
        }
    }
}

/// Searches people type often (the web's chips).
private let chips: [(label: String, query: String, symbol: String)] = [
    ("Gun stores", "gun store", "scope"), ("Treasure", "treasure", "shippingbox"), ("Legendary animals", "legendary", "pawprint"),
    ("UFOs", "ufo", "sparkles"), ("Stunt jumps", "stunt jumps", "figure.skiing.crosscountry"), ("Mod shops", "mod shop", "wrench.adjustable"),
    ("Luxury watches", "watches", "watch.analog"), ("Safehouses", "safehouse", "house"),
]

struct SheetHome: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    @FocusState private var focused: Bool

    var body: some View {
        @Bindable var model = model
        VStack(spacing: 0) {
            SearchField(text: $model.query, focused: $focused) { model.submit(model.query) }
                .padding(.horizontal, 16)
                .padding(.top, 14)
                .padding(.bottom, 8)
            List {
                if let found = model.local(model.query) {
                    LocalResults(found: found)
                } else {
                    startHere
                }
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .scrollDismissesKeyboard(.immediately)
            .contentMargins(.top, 0, for: .scrollContent)
        }
        .onChange(of: focused) { _, now in
            model.searchFocused = now
            if now { model.detent = .large }
        }
        .onChange(of: model.searchFocused, initial: true) { _, now in if focused != now { focused = now } }
    }

    @ViewBuilder private var startHere: some View {
        Section {
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                ForEach(Intent.allCases) { intent in
                    Button { model.open(intent: intent) } label: {
                        HStack(spacing: 10) {
                            Image(systemName: intent.symbol).font(.title3.weight(.semibold)).foregroundStyle(intent.color).frame(width: 28)
                            Text(intent.title).font(.subheadline.weight(.semibold)).lineLimit(2).multilineTextAlignment(.leading)
                            Spacer(minLength: 0)
                        }
                        .padding(12)
                        .frame(maxWidth: .infinity, minHeight: 62)
                        .background(intent.color.opacity(0.14), in: .rect(cornerRadius: 18))
                        .contentShape(.rect(cornerRadius: 18))
                    }
                    .buttonStyle(.plain)
                    .cardSource(.intent(intent), in: cards)
                }
            }
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        }

        if !model.recents.isEmpty {
            Section("Recent") {
                ForEach(model.recents, id: \.self) { q in
                    Button { model.query = q; model.submit(q) } label: {
                        Label(q, systemImage: "clock.arrow.circlepath").foregroundStyle(.primary)
                    }
                    .swipeActions { Button("Forget", systemImage: "trash", role: .destructive) { model.forgetRecent(q) } }
                }
            }
        }

        Section("Popular") {
            ForEach(chips, id: \.query) { chip in
                Button { model.query = chip.query; model.submit(chip.query) } label: {
                    Label(chip.label, systemImage: chip.symbol).foregroundStyle(.primary)
                }
            }
        }

        Section {
            Link(destination: URL(string: "https://gta.phall.io/about")!) {
                Label("About the atlas and its sources", systemImage: "info.circle")
            }
            Link(destination: URL(string: "https://gta.phall.io/api/docs")!) {
                Label("Open data API and MCP server", systemImage: "curlybraces")
            }
        } footer: {
            Text("A fan project. Not affiliated with Rockstar Games or Take-Two Interactive. Facts carry their source; unknown means no source says.")
        }
    }
}

struct SearchField: View {
    @Binding var text: String
    var focused: FocusState<Bool>.Binding
    let submit: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary).font(.body.weight(.semibold))
            TextField("Search places, cars, scores", text: $text)
                .focused(focused)
                .submitLabel(.search)
                .autocorrectionDisabled()
                .textInputAutocapitalization(.never)
                .onSubmit(submit)
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Clear search")
            }
        }
        .padding(.horizontal, 14)
        .frame(minHeight: 48)
        .glassEffect(.regular.interactive(), in: .capsule)
    }
}

/// What the instant index finds as the player types.
struct LocalResults: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    let found: Found

    var body: some View {
        if let intent = found.intent {
            Section {
                Button { model.open(intent: intent) } label: {
                    HStack {
                        Image(systemName: intent.symbol).foregroundStyle(intent.color).frame(width: 28)
                        VStack(alignment: .leading) {
                            Text(intent.title).font(.headline)
                            Text(intent.subtitle).font(.footnote).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Image(systemName: "chevron.right").foregroundStyle(.tertiary)
                    }
                }
                .foregroundStyle(.primary)
                .cardSource(.intent(intent), in: cards)
            }
        }
        if !found.things.isEmpty {
            Section("Records") {
                ForEach(found.things) { thing in
                    NavigationLink(value: Screen.entity(thing.id)) {
                        Label {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(thing.name).font(.body.weight(.medium))
                                Text([EntityType.name(thing.type), thing.chapter.map { "Chapter \($0)" }].compactMap { $0 }.joined(separator: " · "))
                                    .font(.footnote).foregroundStyle(.secondary)
                            }
                        } icon: {
                            Image(systemName: EntityType.symbol(thing.type)).foregroundStyle(Color(hex: Theme.hex(for: thing.type)))
                        }
                    }
                    .cardSource(.entity(thing.id), in: cards)
                }
            }
        }
        if !found.places.isEmpty {
            Section("Places") {
                ForEach(found.places) { place in
                    NavigationLink(value: Screen.place(place.id)) {
                        PlaceRowLabel(name: place.name, detail: [place.categoryName, place.area].compactMap { $0 }.joined(separator: " · "),
                                      color: place.color, trailing: place.count > 1 ? "\(place.count)×" : nil)
                    }
                    .cardSource(.place(place.id), in: cards)
                    .swipeActions(edge: .leading) {
                        Button("Map", systemImage: "map") { model.show(place.position) }.tint(.blue)
                    }
                }
            }
        }
        if !found.categories.isEmpty {
            Section("Kinds of place") {
                ForEach(found.categories) { cat in
                    NavigationLink(value: Screen.category(cat.id)) {
                        PlaceRowLabel(name: cat.name, detail: "\(cat.count) on the map", color: cat.color, trailing: nil)
                    }
                }
            }
        }
        Section {
            Button { model.submit(found.query) } label: {
                Label("Search the atlas for “\(found.query)”", systemImage: "text.magnifyingglass")
            }
        }
    }
}
