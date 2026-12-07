import SwiftUI

/// The map, always there, with the landing over it until the player picks
/// something, then the sheet and a few glass controls.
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
                .presentationBackground(Theme.ink)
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

/// Glass controls over the map: home, layers, tilt; a peek at a held place; a toast.
struct MapChrome: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(spacing: 10) {
            HStack(alignment: .top) {
                Button { model.goHome() } label: {
                    AtlasMark(size: 20)
                        .frame(width: 44, height: 44)
                }
                .glassEffect(.regular.interactive(), in: .circle)
                .accessibilityLabel("Home")

                Spacer()

                GlassEffectContainer(spacing: 8) {
                    VStack(spacing: 8) {
                        LayersMenu()
                        Button { model.toggleTilt() } label: {
                            Text(model.tilted ? "2D" : "3D")
                                .font(.callout.weight(.bold).monospaced())
                                .frame(width: 44, height: 44)
                        }
                        .glassEffect(.regular.interactive(), in: .circle)
                        .accessibilityLabel(model.tilted ? "Flat map" : "Tilt the map into 3D")
                        Button { model.map.send(.reset) } label: {
                            Image(systemName: "scope")
                                .font(.system(size: 17, weight: .semibold))
                                .frame(width: 44, height: 44)
                        }
                        .glassEffect(.regular.interactive(), in: .circle)
                        .accessibilityLabel("Show all of Leonida")
                    }
                }
            }
            .foregroundStyle(.white)

            if let peek = model.peek {
                PeekCard(peek: peek)
                    .transition(.move(edge: .top).combined(with: .opacity))
            }
            Spacer()
        }
        .padding(.horizontal, 12)
        .overlay(alignment: .top) {
            if let toast = model.toast {
                Toast(text: toast)
                    .padding(.top, 4)
                    .transition(.move(edge: .top).combined(with: .opacity))
                    .task(id: toast) {
                        try? await Task.sleep(for: .seconds(3.2))
                        withAnimation { model.toast = nil }
                    }
            }
        }
        .animation(.spring(duration: 0.35), value: model.peek)
        .animation(.spring(duration: 0.35), value: model.toast)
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
            Image(systemName: model.hiddenLayers.isEmpty ? "square.3.layers.3d" : "square.3.layers.3d.top.filled")
                .font(.system(size: 17, weight: .semibold))
                .frame(width: 44, height: 44)
        }
        .glassEffect(.regular.interactive(), in: .circle)
        .accessibilityLabel("Map layers")
    }
}

struct Toast: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.subheadline.weight(.semibold))
            .multilineTextAlignment(.center)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .glassEffect(.regular, in: .capsule)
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
                Text(place.name).font(.headline).lineLimit(1)
                HStack(spacing: 6) {
                    Text(place.categoryName).foregroundStyle(Color(hex: place.color))
                    if let me = model.me {
                        Text(Distance.text(Distance.between(me, place.position))).foregroundStyle(.secondary)
                    }
                }
                .font(.footnote)
            }
            Spacer(minLength: 4)
            Button("Open") {
                model.peek = nil
                model.open(.place(place.id))
            }
            .buttonStyle(.glassProminent)
            Button {
                model.peek = nil
            } label: {
                Image(systemName: "xmark").font(.footnote.weight(.bold))
            }
            .buttonStyle(.glass)
            .accessibilityLabel("Close")
        }
        .padding(12)
        .glassEffect(.regular, in: .rect(cornerRadius: 22))
        .task(id: peek) {
            try? await Task.sleep(for: .seconds(6))
            if model.peek == peek { model.peek = nil }
        }
    }
}
