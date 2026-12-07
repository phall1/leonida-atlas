import Foundation
import SwiftUI

/// The four answers (`src/web/shell.ts` INTENTS), offered as suggestions under the search field.
enum Intent: String, CaseIterable, Identifiable, Hashable, Sendable, Codable {
    case cars, scores, flamingos, plan

    var id: String { rawValue }

    var title: String {
        switch self {
        case .cars: "Fastest cars"
        case .scores: "Robbery targets"
        case .flamingos: "Flamingos"
        case .plan: "Plan by chapter"
        }
    }

    /// The suggestion row's label; the hunt's carries its progress, "Flamingos (12/125)".
    func suggestion(found: Int) -> String {
        self == .flamingos ? "\(title) (\(found)/\(Hunt.flamingoTotal))" : title
    }

    /// Marks in the chrome are bleach: sodium is kept for the one action per view, and an
    /// intent's muted tone (`hex`) marks its progress; its places are sodium on the map.
    var color: Color { Theme.bleach }

    var hex: String {
        switch self {
        case .cars: Theme.Tone.slate
        case .scores: Theme.Tone.clay
        case .flamingos: Theme.Tone.brass
        case .plan: Theme.Tone.sage
        }
    }
}

enum Hunt {
    static let flamingoCategory = "cocaine-flamingos"
    static let flamingoTotal = 125
    /// The middle of the island, where a hunt is measured from until the player says where they are.
    static let centre = Position(x: (-9600 + 2432) / 2, y: (-7936 + 9472) / 2)
}

/// The intents' answers as the build renders them (`src/web/IntentData.ts`).
struct RankingBundle: Codable, Sendable {
    var page: EntityPage
    var previews: [EntityDetail]
}

struct PlanBundle: Codable, Sendable {
    struct Chapter: Codable, Sendable {
        var chapter: Int
        var plan: PlannerResult
    }

    var chapters: [Chapter]
}

struct HuntBundle: Codable, Sendable {
    var category: String
    var hits: [PlaceHit]
}

/// Reads the precomputed answers shipped in the app (`Web/data`, copied from
/// the web build). Missing files mean the build had none; the app asks the API.
enum BundledData {
    static var directory: URL? { Bundle.main.url(forResource: "Web", withExtension: nil)?.appending(path: "data") }

    static func load<A: Decodable>(_: A.Type, _ name: String) -> A? {
        guard let url = directory?.appending(path: name), let data = try? Data(contentsOf: url) else { return nil }
        return try? JSONDecoder().decode(A.self, from: data)
    }

    static func ranking(_ intent: Intent) -> RankingBundle? { load(RankingBundle.self, "intent-\(intent.rawValue).json") }
    static var plan: PlanBundle? { load(PlanBundle.self, "intent-plan.json") }
    static var hunt: HuntBundle? { load(HuntBundle.self, "intent-flamingos.json") }
}

/// Queries the API answers the same intents with, when nothing was bundled.
enum IntentQuery {
    static func ranking(_ intent: Intent) -> Endpoint<EntityPage> {
        intent == .scores ? API.entities(type: "robbery", sort: "payoutMax", limit: 15) : API.entities(type: "vehicle", sort: "speedRating", limit: 15)
    }

    static let previews: [Intent: Int] = [.cars: 6, .scores: 8]

    static func hunt(from: Position) -> Endpoint<[PlaceHit]> {
        API.nearby(x: from.x, y: from.y, radius: 40000, category: Hunt.flamingoCategory, limit: 200)
    }
}
