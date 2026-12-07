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

/// The sheet over the map: search at its root, answers and cards pushed on top.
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

/// The sheet's root: one search field. Raised or focused, recent searches, then the four
/// answers as plain suggestions; typing, the instant results.
struct SheetHome: View {
    @Environment(AppModel.self) private var model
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
                } else if focused || model.detent != SheetHeight.peek {
                    Suggestions()
                }
            }
            .listStyle(.plain)
            .listRowSeparatorTint(Theme.rule)
            .listSectionSeparator(.hidden)
            .scrollContentBackground(.hidden)
            .background(Theme.asphalt)
            .scrollDismissesKeyboard(.immediately)
            .contentMargins(.top, 0, for: .scrollContent)
        }
        .onChange(of: focused) { _, now in
            model.searchFocused = now
            if now { model.detent = .large }
        }
        .onChange(of: model.searchFocused, initial: true) { _, now in if focused != now { focused = now } }
    }
}

/// Recent searches, then the four answers, then the atlas's own links.
struct Suggestions: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards

    var body: some View {
        if !model.recents.isEmpty {
            Section {
                ForEach(model.recents, id: \.self) { q in
                    SuggestionRow(label: q) { model.query = q; model.submit(q) }
                        .swipeActions { Button("Forget", systemImage: "trash", role: .destructive) { model.forgetRecent(q) } }
                }
            } header: {
                SectionLabel("Recent")
            }
            .listRowBackground(Theme.asphalt)
        }

        Section {
            ForEach(Intent.allCases) { intent in
                SuggestionRow(label: intent.suggestion(found: model.huntProgress.found)) { model.open(intent: intent) }
                    .cardSource(.intent(intent), in: cards)
            }
        } header: {
            SectionLabel("Suggestions")
        }
        .listRowBackground(Theme.asphalt)

        ThemePicker()

        Section {
            Link("About the atlas and its sources", destination: URL(string: "https://gta.phall.io/about")!)
            Link("Open data API", destination: URL(string: "https://gta.phall.io/api/docs")!)
        } footer: {
            Text("A fan project. Not affiliated with Rockstar Games or Take-Two Interactive. Facts carry their source; unknown means no source says.")
        }
        .archivo(.text(weight: 400), 14, relativeTo: .footnote)
        .foregroundStyle(Theme.salt)
        .listRowBackground(Theme.asphalt)
    }
}

/// The theme: one quiet row of names; the map and the chrome follow at once.
struct ThemePicker: View {
    @State private var store = ThemeStore.shared

    var body: some View {
        Section {
            Picker("Theme", selection: $store.id) {
                ForEach(Palette.all) { Text($0.name).tag($0.id) }
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("theme-picker")
        } header: {
            SectionLabel("Theme")
        }
        .listRowBackground(Theme.asphalt)
    }
}

/// A plain text row: Text 16 in bleach, on a hairline rule.
struct SuggestionRow: View {
    let label: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(label)
                .archivo(.text(weight: 400), 16, relativeTo: .body)
                .foregroundStyle(Theme.bleach)
                .lineLimit(1)
                .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 0, trailing: 16))
    }
}

/// A list section's name, small and quiet.
struct SectionLabel: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .archivo(.text(weight: 600), 13, relativeTo: .footnote)
            .foregroundStyle(Theme.salt)
    }
}

struct SearchField: View {
    @Binding var text: String
    var focused: FocusState<Bool>.Binding
    let submit: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary).font(.body.weight(.semibold))
            TextField("Search Leonida", text: $text)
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
        .background(Theme.kerb, in: .rect(cornerRadius: Theme.Radius.plate))
        .overlay { RoundedRectangle(cornerRadius: Theme.Radius.plate).stroke(Theme.rule, lineWidth: 1) }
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
                SuggestionRow(label: intent.suggestion(found: model.huntProgress.found)) { model.open(intent: intent) }
                    .cardSource(.intent(intent), in: cards)
            }
            .listRowBackground(Theme.asphalt)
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
                            Image(systemName: EntityType.symbol(thing.type)).foregroundStyle(Theme.salt)
                        }
                    }
                    .cardSource(.entity(thing.id), in: cards)
                }
            }
            .listRowBackground(Theme.asphalt)
        }
        if !found.places.isEmpty {
            Section("Places") {
                ForEach(found.places) { place in
                    NavigationLink(value: Screen.place(place.id)) {
                        PlaceRowLabel(name: place.name, detail: [place.categoryName, place.area].compactMap { $0 }.joined(separator: " · "),
                                      glyph: Glyph.symbol(layer: place.layer, category: place.category), trailing: place.count > 1 ? "\(place.count)×" : nil)
                    }
                    .cardSource(.place(place.id), in: cards)
                    .swipeActions(edge: .leading) {
                        Button("Map", systemImage: "map") { model.show(place.position) }.tint(.blue)
                    }
                }
            }
            .listRowBackground(Theme.asphalt)
        }
        if !found.categories.isEmpty {
            Section("Kinds of place") {
                ForEach(found.categories) { cat in
                    NavigationLink(value: Screen.category(cat.id)) {
                        PlaceRowLabel(name: cat.name, detail: "\(cat.count) on the map", glyph: Glyph.symbol(layer: cat.layer, category: cat.id), trailing: nil)
                    }
                }
            }
            .listRowBackground(Theme.asphalt)
        }
        Section {
            Button { model.submit(found.query) } label: {
                Label("Search the atlas for “\(found.query)”", systemImage: "text.magnifyingglass")
            }
        }
        .listRowBackground(Theme.asphalt)
    }
}
