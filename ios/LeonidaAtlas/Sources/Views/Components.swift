import SwiftUI

/// A place in a list: its layer's colour, its name, what and where it is.
struct PlaceRowLabel: View {
    let name: String
    let detail: String
    let color: String
    let trailing: String?

    var body: some View {
        HStack(spacing: 12) {
            Circle()
                .fill(Color(hex: color))
                .frame(width: 10, height: 10)
                .overlay { Circle().stroke(.white.opacity(0.25), lineWidth: 1) }
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(.body.weight(.medium)).lineLimit(1)
                if !detail.isEmpty { Text(detail).font(.footnote).foregroundStyle(.secondary).lineLimit(1) }
            }
            Spacer(minLength: 4)
            if let trailing { Text(trailing).font(.footnote.monospacedDigit()).foregroundStyle(.secondary) }
        }
        .accessibilityElement(children: .combine)
    }
}

/// One dot per fact: how it is known, named for VoiceOver.
struct StatusDot: View {
    let status: Verification

    var body: some View {
        Circle()
            .fill(status.color)
            .frame(width: 7, height: 7)
            .accessibilityLabel(status.name)
    }
}

struct ChapterBadge: View {
    let chapter: Int?

    var body: some View {
        if let chapter {
            Text("CH \(chapter)")
                .font(.caption2.weight(.bold).monospacedDigit())
                .tracking(0.6)
                .foregroundStyle(.secondary)
                .accessibilityLabel("Chapter \(chapter)")
        }
    }
}

/// A 0–10 rating as a bar.
struct RatingBar: View {
    let value: Double
    var color: Color = Theme.sun

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(.white.opacity(0.1))
                Capsule().fill(color).frame(width: max(6, geo.size.width * min(1, value / 10)))
            }
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}

/// A big rank number for ranked lists, in the display face.
struct RankNumber: View {
    let rank: Int
    let color: Color

    var body: some View {
        Text("\(rank)")
            .display(26, weight: 850, width: 112, relativeTo: .title2)
            .monospacedDigit()
            .foregroundStyle(rank <= 3 ? color : Color.white.opacity(0.35))
            .frame(minWidth: 34, alignment: .leading)
            .accessibilityHidden(true)
    }
}

/// A failed request, said plainly, with a retry.
struct FailureView: View {
    let error: AtlasError
    let retry: () async -> Void

    var body: some View {
        ContentUnavailableView {
            Label(error == .offline ? "Offline" : "Couldn't load this", systemImage: error == .offline ? "wifi.slash" : "exclamationmark.triangle")
        } description: {
            Text(error.message)
        } actions: {
            Button("Try again") { Task { await retry() } }
                .buttonStyle(.bordered)
        }
    }
}

/// Placeholder rows while something loads.
struct LoadingRows: View {
    var count = 6

    var body: some View {
        ForEach(0..<count, id: \.self) { _ in
            PlaceRowLabel(name: "Loading a place name", detail: "Category · Area", color: "#334155", trailing: nil)
                .redacted(reason: .placeholder)
        }
        .accessibilityLabel("Loading")
    }
}

/// The card's actions, at the bottom where a thumb rests: one primary, the rest quiet.
struct Dock<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        HStack(spacing: 10) { content }
            .controlSize(.large)
            .padding(.horizontal, 16)
            .padding(.top, 10)
            .padding(.bottom, 6)
            .background(alignment: .top) { Rectangle().fill(Theme.rule).frame(height: 0.5) }
            .background(.bar)
    }
}

extension View {
    /// A prominent dock button that fills the width it gets.
    func dockButton() -> some View {
        font(.body.weight(.semibold)).frame(maxWidth: .infinity)
    }
}

extension View {
    /// A list in the sheet: grouped, on the sheet's glass, starting right under the bar.
    func sheetList() -> some View {
        listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .background(Theme.ink)
            .listSectionSpacing(.compact)
            .contentMargins(.top, 4, for: .scrollContent)
    }
}

extension View {
    /// The one primary action on a screen: accent fill, ink text.
    func primaryAction() -> some View {
        buttonStyle(.borderedProminent).tint(Theme.accent).foregroundStyle(Theme.ink)
    }
}
