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
                .overlay { Circle().stroke(Theme.night.opacity(0.6), lineWidth: 1) }
            VStack(alignment: .leading, spacing: 2) {
                Text(name).archivo(.text(weight: 600), 16).lineLimit(1)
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
            Text("Chapter \(chapter)")
                .archivo(.text(weight: 600), 12, relativeTo: .caption1)
                .foregroundStyle(Theme.salt)
                .padding(.horizontal, 5)
                .padding(.vertical, 2)
                .background(Theme.kerb, in: .rect(cornerRadius: Theme.Radius.tag))
        }
    }
}

/// A 0–10 rating as a bar.
struct RatingBar: View {
    let value: Double
    var color: Color = Theme.sodium

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Rectangle().fill(Theme.rule)
                Rectangle().fill(color).frame(width: max(4, geo.size.width * min(1, value / 10)))
            }
        }
        .frame(height: 4)
        .clipShape(.rect(cornerRadius: 1))
        .accessibilityHidden(true)
    }
}

/// The rank, set large like a magazine's top ten; the leader larger still.
struct RankNumber: View {
    let rank: Int
    let color: Color

    var body: some View {
        Text("\(rank)")
            .display(rank == 1 ? 44 : 28, relativeTo: rank == 1 ? .largeTitle : .title1)
            .foregroundStyle(rank == 1 ? Theme.bleach : Theme.salt)
            .frame(minWidth: 36, alignment: .leading)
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
                .secondaryAction()
        }
    }
}

/// Placeholder rows while something loads.
struct LoadingRows: View {
    var count = 6

    var body: some View {
        ForEach(0..<count, id: \.self) { _ in
            PlaceRowLabel(name: "Loading a place name", detail: "Category · Area", color: "#3e4a45", trailing: nil)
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
            .padding(.horizontal, 16)
            .padding(.top, 10)
            .padding(.bottom, 6)
            .background(alignment: .top) { Rectangle().fill(Theme.rule).frame(height: 1) }
            .background(Theme.asphalt)
    }
}

extension View {
    /// A dock button's label, filling the width it gets.
    func dockButton() -> some View {
        frame(maxWidth: .infinity)
    }
}

extension View {
    /// A list in the sheet: rows on hairline rules, on asphalt, nothing boxed.
    func sheetList() -> some View {
        listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(Theme.asphalt)
            .listRowSeparatorTint(Theme.rule)
            .listSectionSeparator(.hidden)
            .contentMargins(.top, 4, for: .scrollContent)
    }
}
