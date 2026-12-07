import SwiftUI

/// The first screen: a golden-hour render of Vice City from our own 3D world,
/// the wordmark, and the four things people come for as a numbered index,
/// all in the bottom half where a thumb reaches.
struct LandingView: View {
    @Environment(AppModel.self) private var model
    @State private var tapped: Intent?

    var body: some View {
        ZStack(alignment: .bottom) {
            hero
            VStack(alignment: .leading, spacing: 0) {
                Spacer(minLength: 0)
                header
                    .padding(.bottom, 22)
                searchButton
                    .padding(.bottom, 10)
                VStack(spacing: 0) {
                    ForEach(Array(Intent.allCases.enumerated()), id: \.element) { n, intent in
                        IntentRow(number: n + 1, intent: intent, subtitle: subtitle(intent)) {
                            tapped = intent
                            model.open(intent: intent)
                        }
                        if n < Intent.allCases.count - 1 { Rectangle().fill(Theme.rule).frame(height: 0.5).padding(.leading, 52) }
                    }
                }
                Button {
                    model.enterMap(detent: SheetHeight.peek)
                } label: {
                    HStack(spacing: 6) {
                        Text("Explore the map")
                        Image(systemName: "arrow.right")
                    }
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Theme.accent)
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .padding(.top, 6)
            }
            .padding(.horizontal, 22)
            .padding(.bottom, 4)
        }
        .background(Theme.ink)
        .sensoryFeedback(.impact(flexibility: .soft), trigger: tapped)
    }

    private var hero: some View {
        GeometryReader { geo in
            Image("Hero")
                .resizable()
                .scaledToFill()
                .frame(width: geo.size.width, height: geo.size.height * 0.62, alignment: .top)
                .clipped()
                .overlay {
                    LinearGradient(stops: [
                        .init(color: .black.opacity(0.3), location: 0),
                        .init(color: .clear, location: 0.25),
                        .init(color: Theme.ink.opacity(0.55), location: 0.7),
                        .init(color: Theme.ink, location: 1),
                    ], startPoint: .top, endPoint: .bottom)
                }
                .frame(maxHeight: .infinity, alignment: .top)
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            AtlasMark(size: 22)
            Text("Leonida\nAtlas")
                .display(46, weight: 900, width: 125, relativeTo: .largeTitle)
                .textCase(.uppercase)
                .lineSpacing(-6)
                .foregroundStyle(.white)
                .minimumScaleFactor(0.6)
            Text("Every known place in GTA VI, with its source.")
                .font(.callout)
                .foregroundStyle(.white.opacity(0.7))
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
                Spacer()
            }
            .foregroundStyle(.white.opacity(0.6))
            .padding(.horizontal, 14)
            .frame(minHeight: 50)
            .background(Theme.raised, in: .rect(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).stroke(Theme.rule, lineWidth: 0.5) }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Search Leonida")
    }

    private func subtitle(_ intent: Intent) -> String {
        guard intent == .flamingos else { return intent.subtitle }
        let found = model.huntProgress.found
        return found > 0 ? "\(found) of \(Hunt.flamingoTotal) found" : intent.subtitle
    }
}

/// One of the four intents as an index line: a big numeral, the title, what it gives you.
struct IntentRow: View {
    let number: Int
    let intent: Intent
    let subtitle: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(alignment: .firstTextBaseline, spacing: 14) {
                Text(String(format: "%02d", number))
                    .display(15, weight: 700, width: 112, relativeTo: .subheadline)
                    .foregroundStyle(Theme.accent)
                    .frame(width: 38, alignment: .leading)
                VStack(alignment: .leading, spacing: 2) {
                    Text(intent.title)
                        .display(21, weight: 760, width: 112, relativeTo: .title3)
                        .foregroundStyle(.white)
                    Text(subtitle)
                        .font(.footnote)
                        .foregroundStyle(.white.opacity(0.55))
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.white.opacity(0.35))
            }
            .padding(.vertical, 13)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(intent.title), \(subtitle)")
        .accessibilityAddTraits(.isButton)
    }
}
