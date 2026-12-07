import SwiftUI

/// The first screen: a golden-hour render of Vice City from our own 3D world,
/// the wordmark, and what people come for, all within a thumb's reach.
struct LandingView: View {
    @Environment(AppModel.self) private var model
    @State private var tapped: Intent?

    private let columns = [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)]

    var body: some View {
        ZStack(alignment: .bottom) {
            hero
            VStack(alignment: .leading, spacing: 14) {
                Spacer()
                header
                Spacer()
                searchButton
                LazyVGrid(columns: columns, spacing: 10) {
                    ForEach(Intent.allCases) { intent in
                        IntentTile(intent: intent, subtitle: subtitle(intent)) {
                            tapped = intent
                            model.open(intent: intent)
                        }
                    }
                }
                Button {
                    model.enterMap(detent: SheetHeight.peek)
                } label: {
                    Label("Explore the map", systemImage: "map")
                        .font(.body.weight(.semibold))
                        .frame(maxWidth: .infinity, minHeight: 50)
                }
                .buttonStyle(.glass)
                .tint(.white)
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 8)
        }
        .sensoryFeedback(.impact(flexibility: .soft), trigger: tapped)
    }

    private var hero: some View {
        GeometryReader { geo in
            Image("Hero")
                .resizable()
                .scaledToFill()
                .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
                .clipped()
                .overlay {
                    LinearGradient(stops: [
                        .init(color: .black.opacity(0.35), location: 0),
                        .init(color: .clear, location: 0.22),
                        .init(color: Theme.ink.opacity(0.25), location: 0.45),
                        .init(color: Theme.ink.opacity(0.92), location: 0.72),
                        .init(color: Theme.ink, location: 1),
                    ], startPoint: .top, endPoint: .bottom)
                }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                AtlasMark(size: 30)
                Text("LEONIDA ATLAS")
                    .font(Theme.wordmark(.title2))
                    .tracking(1.5)
                    .foregroundStyle(.white)
                    .minimumScaleFactor(0.7)
                    .lineLimit(1)
            }
            Text("Every known place in GTA VI")
                .font(.title3.weight(.medium))
                .foregroundStyle(.white.opacity(0.85))
        }
        .shadow(color: .black.opacity(0.4), radius: 12, y: 2)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }

    private var searchButton: some View {
        Button {
            model.enterMap(detent: .large)
            model.searchFocused = true
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass").font(.body.weight(.semibold))
                Text("Search places, cars, scores")
                Spacer()
            }
            .foregroundStyle(.white.opacity(0.75))
            .padding(.horizontal, 18)
            .frame(minHeight: 52)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive(), in: .capsule)
        .accessibilityLabel("Search Leonida")
    }

    private func subtitle(_ intent: Intent) -> String {
        guard intent == .flamingos else { return intent.subtitle }
        let found = model.huntProgress.found
        return found > 0 ? "\(found) of \(Hunt.flamingoTotal) found" : intent.subtitle
    }
}

struct IntentTile: View {
    let intent: Intent
    let subtitle: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 10) {
                Image(systemName: intent.symbol)
                    .font(.title2.weight(.semibold))
                    .foregroundStyle(intent.color)
                    .frame(width: 30, height: 30, alignment: .leading)
                Spacer(minLength: 0)
                VStack(alignment: .leading, spacing: 2) {
                    Text(intent.title)
                        .font(.headline)
                        .foregroundStyle(.white)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                    Text(subtitle)
                        .font(.footnote)
                        .foregroundStyle(.white.opacity(0.65))
                        .lineLimit(1)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, minHeight: 112, alignment: .leading)
            .contentShape(.rect(cornerRadius: 24))
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.tint(intent.color.opacity(0.18)).interactive(), in: .rect(cornerRadius: 24))
        .accessibilityLabel("\(intent.title), \(subtitle)")
    }
}
