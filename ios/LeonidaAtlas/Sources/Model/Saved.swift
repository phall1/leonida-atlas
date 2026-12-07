import Foundation

/// What the app remembers on this phone: found collectibles, where the player
/// said they are, the chapter they're on, and recent searches.
struct Saved: Codable, Equatable, Sendable {
    var found: Set<String> = []
    var me: Position?
    var chapter: Int = 1
    var recents: [String] = []

    private static let key = "atlas.saved.v1"

    static func load(from defaults: UserDefaults = .standard) -> Saved {
        guard let data = defaults.data(forKey: key), let saved = try? JSONDecoder().decode(Saved.self, from: data) else { return Saved() }
        return saved
    }

    func save(to defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(self) { defaults.set(data, forKey: Self.key) }
    }

    mutating func remember(_ query: String) {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return }
        recents.removeAll { $0.caseInsensitiveCompare(q) == .orderedSame }
        recents.insert(q, at: 0)
        recents = Array(recents.prefix(8))
    }
}

/// A value on its way: not asked, loading, here, or failed with a typed error.
enum Loadable<Value: Sendable>: Sendable {
    case idle
    case loading
    case loaded(Value)
    case failed(AtlasError)

    var value: Value? { if case let .loaded(v) = self { v } else { nil } }
    var error: AtlasError? { if case let .failed(e) = self { e } else { nil } }
    var isLoading: Bool { if case .loading = self { true } else { false } }
}
