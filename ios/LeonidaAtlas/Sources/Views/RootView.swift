import SwiftUI

/// The map, always there, with the landing over it until the player picks
/// something, then the sheet and a few plates over the map.
struct RootView: View {
    @Environment(AppModel.self) private var model
    @State private var safeTop: CGFloat = 59

    var body: some View {
        @Bindable var model = model
        ZStack {
            MapView(controller: model.map)
                .ignoresSafeArea()
                .accessibilityLabel("Map of Leonida")

            if model.stage == .map {
                MapChrome()
                    .transition(.opacity)
            }

            if model.stage == .landing {
                LandingView()
                    .transition(.asymmetric(insertion: .opacity, removal: .opacity.combined(with: .scale(scale: 1.08))))
                    .zIndex(1)
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.top } action: { safeTop = $0 }
        .sheet(isPresented: Binding(get: { model.stage == .map }, set: { if !$0 { model.goHome() } })) {
            SheetRoot()
                .presentationDetents(SheetHeight.all, selection: $model.detent)
                .presentationBackgroundInteraction(.enabled(upThrough: .medium))
                .presentationDragIndicator(.visible)
                .presentationBackground(Theme.asphalt)
                .presentationCornerRadius(Theme.Radius.sheet)
                .interactiveDismissDisabled()
                .onGeometryChange(for: CGFloat.self) { ($0.size.height / 8).rounded() * 8 } action: { height in
                    model.map.send(.setInsets(MapInsets(top: safeTop + 52, right: 60, bottom: min(height, 520), left: 8)))
                }
        }
        .task {
            for await event in model.map.events { model.handle(event) }
        }
        .onChange(of: model.mapState, initial: true) { old, new in
            model.apply(new, after: old == new ? nil : old)
        }
        .sensoryFeedback(.selection, trigger: model.detent)
        .sensoryFeedback(.success, trigger: model.foundPulse)
        .sensoryFeedback(.impact(weight: .medium), trigger: model.pressPulse)
        .sensoryFeedback(.impact(flexibility: .soft), trigger: model.settlePulse)
    }
}

/// Plates over the map (DESIGN.md HUD buttons): home, layers, tilt; a peek at a held place; a toast.
struct MapChrome: View {
    @Environment(AppModel.self) private var model
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 10) {
            HStack(alignment: .top) {
                Button { model.goHome() } label: {
                    AtlasMark(size: 18)
                }
                .buttonStyle(PlateButtonStyle())
                .accessibilityLabel("Home")

                Spacer()

                VStack(spacing: 8) {
                    LayersMenu()
                    Button { model.toggleTilt() } label: {
                        Text("3D").display(17, relativeTo: .callout)
                    }
                    .buttonStyle(PlateButtonStyle(on: model.tilted))
                    .accessibilityLabel(model.tilted ? "Flat map" : "Tilt the map into 3D")
                    .accessibilityAddTraits(model.tilted ? .isSelected : [])
                    Button { model.map.send(.reset) } label: {
                        Image(systemName: "scope").font(.system(size: 17, weight: .semibold))
                    }
                    .buttonStyle(PlateButtonStyle())
                    .accessibilityLabel("Show all of Leonida")
                }
            }

            if let peek = model.peek {
                PeekCard(peek: peek)
                    .transition(reduceMotion ? .opacity : .move(edge: .top).combined(with: .opacity))
            }
            Spacer()
        }
        .padding(.horizontal, 12)
        .overlay(alignment: .top) {
            if let toast = model.toast {
                Toast(text: toast)
                    .padding(.top, 4)
                    .transition(reduceMotion ? .opacity : .move(edge: .top).combined(with: .opacity))
                    .task(id: toast) {
                        try? await Task.sleep(for: .seconds(3.2))
                        withAnimation { model.toast = nil }
                    }
            }
        }
        .animation(Motion.page(reduced: reduceMotion), value: model.peek)
        .animation(Motion.page(reduced: reduceMotion), value: model.toast)
    }
}

struct LayersMenu: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Menu {
            if let layers = model.catalog?.layers.sorted(by: { $0.order < $1.order }) {
                ForEach(layers) { layer in
                    Toggle(isOn: Binding(get: { !model.hiddenLayers.contains(layer.id) }, set: { _ in model.toggleLayer(layer.id) })) {
                        Label(layer.name, systemImage: "circle.fill")
                    }
                }
                if !model.hiddenLayers.isEmpty {
                    Divider()
                    Button("Show every layer") { model.hiddenLayers = [] }
                }
            } else {
                Text("Layers load with the catalog")
            }
        } label: {
            Image(systemName: "square.3.layers.3d")
                .font(.system(size: 17, weight: .semibold))
                .foregroundStyle(model.hiddenLayers.isEmpty ? Theme.bleach : Theme.sodium)
                .frame(width: 44, height: 44)
                .plate()
        }
        .accessibilityLabel("Map layers")
    }
}

struct Toast: View {
    let text: String

    var body: some View {
        Text(text)
            .archivo(.text(weight: 600), 14, relativeTo: .subheadline)
            .foregroundStyle(Theme.bleach)
            .multilineTextAlignment(.center)
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .plate()
            .padding(.horizontal, 64)
            .accessibilityAddTraits(.updatesFrequently)
    }
}

/// A place held under a finger: name, kind, distance, and what to do with it.
struct PeekCard: View {
    @Environment(AppModel.self) private var model
    let peek: Peek

    var body: some View {
        let place = peek.place
        HStack(spacing: 12) {
            Circle().fill(Color(hex: place.color)).frame(width: 12, height: 12)
            VStack(alignment: .leading, spacing: 2) {
                Text(place.name).archivo(.text(weight: 600), 16).foregroundStyle(Theme.bleach).lineLimit(1)
                HStack(spacing: 6) {
                    Text(place.categoryName)
                    if let me = model.me {
                        Text(Distance.text(Distance.between(me, place.position)))
                    }
                }
                .font(.footnote)
                .foregroundStyle(Theme.salt)
            }
            Spacer(minLength: 4)
            Button("Open") {
                model.peek = nil
                model.open(.place(place.id))
            }
            .buttonStyle(PrimaryButtonStyle())
            .fixedSize()
            Button {
                model.peek = nil
            } label: {
                Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Theme.salt).frame(width: 36, height: 44)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close")
        }
        .padding(12)
        .plate(radius: 12)
        .task(id: peek) {
            try? await Task.sleep(for: .seconds(6))
            if model.peek == peek { model.peek = nil }
        }
    }
}
