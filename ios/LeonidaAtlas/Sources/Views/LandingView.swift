import SwiftUI

/// The first screen, as on the web (DESIGN.md): a golden-hour render of Vice City
/// from our own 3D world with the wordmark in the sky, then a search field, the
/// four answers as a ranked list led by their real numbers, one sodium "Open the
/// map", and text links. Everything you tap is in the bottom half, under a thumb.
struct LandingView: View {
    @Environment(AppModel.self) private var model
    @State private var tapped: Intent?

    var body: some View {
        ZStack(alignment: .top) {
            hero
            VStack(alignment: .leading, spacing: 0) {
                header
                Spacer(minLength: 16)
                searchButton
                    .padding(.bottom, 6)
                VStack(spacing: 0) {
                    ForEach(Intent.allCases) { intent in
                        IntentRow(intent: intent, figure: IntentFigure.all[intent], subtitle: subtitle(intent)) {
                            tapped = intent
                            model.open(intent: intent)
                        }
                        Rectangle().fill(Theme.rule).frame(height: 1)
                    }
                }
                Button("Open the map") { model.enterMap(detent: SheetHeight.peek) }
                    .primaryAction()
                    .padding(.top, 14)
                links
                    .padding(.top, 10)
            }
            .padding(.horizontal, 20)
            .padding(.top, 26)
            .padding(.bottom, 4)
        }
        .background(Theme.night)
        .sensoryFeedback(.impact(flexibility: .soft), trigger: tapped)
    }

    private var hero: some View {
        GeometryReader { geo in
            Image("Hero")
                .resizable()
                .scaledToFill()
                .frame(width: geo.size.width, height: geo.size.height * 0.6, alignment: .top)
                .clipped()
                .overlay {
                    LinearGradient(stops: [
                        .init(color: .clear, location: 0.45),
                        .init(color: Theme.night, location: 1),
                    ], startPoint: .top, endPoint: .bottom)
                }
                .frame(maxHeight: .infinity, alignment: .top)
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }

    /// The wordmark in dusk plum against the sunset sky.
    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Leonida Atlas")
                .archivo(.wordmark, 44, relativeTo: .largeTitle)
                .lineSpacing(-8)
                .foregroundStyle(Theme.dusk)
                .minimumScaleFactor(0.6)
                .fixedSize(horizontal: false, vertical: true)
            Text("Every known place in GTA VI")
                .archivo(.text(weight: 600), 16, relativeTo: .callout)
                .foregroundStyle(Theme.dusk.opacity(0.72))
        }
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
                    .archivo(.text(weight: 400), 16)
                Spacer()
            }
            .foregroundStyle(Theme.salt)
            .padding(.horizontal, 14)
            .frame(minHeight: 52)
            .background(Theme.kerb, in: .rect(cornerRadius: Theme.Radius.plate))
            .overlay { RoundedRectangle(cornerRadius: Theme.Radius.plate).stroke(Theme.rule, lineWidth: 1) }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Search Leonida")
    }

    private var links: some View {
        HStack(spacing: 18) {
            Link("About", destination: URL(string: "https://gta.phall.io/about")!)
            Link("API", destination: URL(string: "https://gta.phall.io/api/docs")!)
            Link("For AI agents", destination: URL(string: "https://gta.phall.io/llms.txt")!)
        }
        .archivo(.text(weight: 400), 14, relativeTo: .footnote)
        .foregroundStyle(Theme.salt)
        .frame(minHeight: 36)
    }

    private func subtitle(_ intent: Intent) -> String {
        guard intent == .flamingos else { return intent.subtitle }
        let found = model.huntProgress.found
        return found > 0 ? "\(found) found" : intent.subtitle
    }
}

/// One answer as a ranked line: its real number set large in the display face,
/// then the title and one line of context.
struct IntentRow: View {
    let intent: Intent
    let figure: Int?
    let subtitle: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(alignment: .firstTextBaseline, spacing: 14) {
                Text(figure.map { $0.formatted(.number.locale(Locale(identifier: "en_US"))) } ?? "")
                    .display(32, relativeTo: .title1)
                    .foregroundStyle(Theme.bleach)
                    .frame(width: 64, alignment: .leading)
                VStack(alignment: .leading, spacing: 2) {
                    Text(intent.title)
                        .archivo(.text(weight: 600), 16, relativeTo: .headline)
                        .foregroundStyle(Theme.bleach)
                    Text(subtitle)
                        .archivo(.text(weight: 400), 14, relativeTo: .subheadline)
                        .foregroundStyle(Theme.salt)
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, 12)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([figure.map(String.init), intent.title, subtitle].compactMap { $0 }.joined(separator: ", "))
        .accessibilityAddTraits(.isButton)
    }
}
