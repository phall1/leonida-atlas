import Foundation
import SwiftUI

/// The landing's four intents (`src/web/shell.ts` INTENTS).
enum Intent: String, CaseIterable, Identifiable, Hashable, Sendable, Codable {
    case cars, scores, flamingos, plan

    var id: String { rawValue }

    var title: String {
        switch self {
        case .cars: "Fastest cars"
        case .scores: "Biggest scores"
        case .flamingos: "Cocaine flamingos"
        case .plan: "What can I do?"
        }
    }

    /// The line under the title with no number to explain.
    var fallbackSubtitle: String {
        switch self {
        case .cars: "Ranked by speed"
        case .scores: "Banks, vaults, safes"
        case .flamingos: "\(Hunt.flamingoTotal) to find"
        case .plan: "Plan by chapter"
        }
    }

    /// The number the row leads with (`IntentFigure`).
    var figure: Int? { IntentFigure.all[self] }

    var subtitle: String { subtitle() }

    /// The line under the title, saying what the number counts (`answerSub` in `src/web/shell.ts`).
    func subtitle(found: Int = 0, chapter: Int? = nil) -> String {
        Self.subtitle(self, figure: figure, found: found, chapter: chapter)
    }

    static func subtitle(_ intent: Intent, figure: Int?, found: Int = 0, chapter: Int? = nil) -> String {
        guard let n = figure else { return intent.fallbackSubtitle }
        switch intent {
        case .cars: return "\(n) cars, ranked by speed"
        case .scores: return "\(n) targets, ranked by take"
        case .flamingos: return "Found \(found) of \(n)"
        case .plan: return chapter.map { "Chapter \($0) of \(n), planned" } ?? "\(n) chapters, planned"
        }
    }

    /// Marks in the chrome are bleach: sodium is kept for the one action per view, and an
    /// intent's own colour (`hex`) marks its places on the map.
    var color: Color { Theme.bleach }

    var hex: String {
        switch self {
        case .cars: "#ffb05c"
        case .scores: "#ff6a6a"
        case .flamingos: "#ff7cc3"
        case .plan: "#5ad7ff"
        }
    }

    var symbol: String {
        switch self {
        case .cars: "gauge.with.dots.needle.67percent"
        case .scores: "lock.square.stack"
        case .flamingos: "bird"
        case .plan: "safari"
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

/// The number each intent leads with on the landing (`intentFigure` in `src/web/shell.ts`):
/// cars ranked, scores ranked, flamingos, chapters planned. Read once from the bundled answers.
enum IntentFigure {
    private struct Total: Decodable {
        struct Page: Decodable { var total: Double }
        var page: Page
    }

    private struct Chapters: Decodable {
        struct Chapter: Decodable { var chapter: Int }
        var chapters: [Chapter]
    }

    static let all: [Intent: Int] = {
        var out: [Intent: Int] = [.flamingos: Hunt.flamingoTotal]
        for intent in [Intent.cars, .scores] {
            if let t = BundledData.load(Total.self, "intent-\(intent.rawValue).json"), t.page.total > 0 { out[intent] = Int(t.page.total) }
        }
        if let c = BundledData.load(Chapters.self, "intent-plan.json"), !c.chapters.isEmpty { out[.plan] = c.chapters.count }
        return out
    }()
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
