import Foundation

// The API's results, as `src/domain` defines them (the `LeonidaApi` contract,
// served at /openapi.json). Optional here means `optionalKey` or `NullOr` there.
// Positions are game metres.

struct Position: Codable, Hashable, Sendable {
    var x: Double
    var y: Double
    var z: Double?
}

/// How a fact is known. Unrecognised statuses read as `.unknown` rather than failing a whole page.
enum Verification: String, Codable, Hashable, Sendable, CaseIterable {
    case confirmed
    case communityReported = "community-reported"
    case estimated
    case speculative
    case unknown

    init(from decoder: Decoder) throws {
        self = Verification(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .unknown
    }
}

struct Layer: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var name: String
    var description: String
    /// The tone in the default theme, as hex; `tone` picks it in the theme on.
    var color: String
    var tone: String?
    var icon: String
    var dense: Bool
    var order: Double
}

struct Category: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var layer: String
    var name: String
    var description: String
    var icon: String
    var color: String
    var tone: String?
    var collectible: Bool
    var total: Double?
    var count: Double
    var keywords: [String]
}

struct Catalog: Codable, Sendable {
    var layers: [Layer]
    var categories: [Category]
}

struct Place: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var name: String
    var category: String
    var position: Position
    var area: [String]
    var description: String?
    var hint: String?
    var tags: [String]
    var attributes: [String: JSONValue]
    var vehicle: String?
    var confidence: String
    var sources: [String]
}

struct PlaceHit: Codable, Hashable, Sendable, Identifiable {
    var place: Place
    var url: String
    var categoryName: String
    var layer: String
    var distance: Double?
    var direction: String?
    var score: Double?

    var id: String { place.id }
}

struct SearchResult: Codable, Sendable {
    var query: String
    var total: Double
    var hits: [PlaceHit]
    var categories: [Category]
}

struct VehicleRef: Codable, Hashable, Sendable {
    var id: String
    var name: String
}

struct PlaceDetail: Codable, Sendable {
    var hit: PlaceHit
    var category: Category
    var vehicle: VehicleRef?
    var nearby: [PlaceHit]
}

struct Route: Codable, Hashable, Sendable {
    var distance: Double
    var straight: Double
    var seconds: Double
    var path: [[Double]]
    var steps: [String]
}

// MARK: Knowledge layer

struct Fact: Codable, Hashable, Sendable {
    var key: String
    var label: String
    var value: JSONValue
    var unit: String?
    var status: Verification
    var source: String?
    var note: String?
}

struct Relation: Codable, Hashable, Sendable {
    var rel: String
    var target: String
    var targetName: String
    var targetUrl: String
    var status: Verification
    var source: String?
    var note: String?
}

struct Entity: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var type: String
    var name: String
    var url: String
    var summary: String
    var facts: [Fact]
    var relations: [Relation]
    var verification: Verification
    var sources: [String]
    var gameVersion: String
    var updatedAt: String
    var position: Position?
    var area: [String]?
    var chapter: Double?
}

struct Coverage: Codable, Hashable, Sendable {
    var key: String
    var known: Double
    var unknown: Double
    var note: String
}

struct EntityPage: Codable, Sendable {
    var total: Double
    var offset: Double
    var limit: Double
    var nextOffset: Double?
    var coverage: [Coverage]
    var items: [Entity]
}

struct RelatedEntity: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var type: String
    var name: String
    var url: String
    var summary: String
    var verification: Verification
    var position: Position?
    var area: [String]?
}

struct Citation: Codable, Hashable, Sendable {
    var id: String
    var name: String
    var url: String
    var license: String
    var retrievedAt: String
}

struct EntityDetail: Codable, Hashable, Sendable, Identifiable {
    struct Reference: Codable, Hashable, Sendable {
        var rel: String
        var from: RelatedEntity
    }

    var entity: Entity
    var related: [RelatedEntity]
    var referencedBy: [Reference]
    var unknown: [String]
    var citations: [Citation]

    var id: String { entity.id }
}

// MARK: Planner

struct PlannerGate: Codable, Hashable, Sendable {
    var id: String
    var requirement: String
    var status: String
    var verification: Verification
    var source: String?
    var url: String
}

struct PlannerCandidate: Codable, Hashable, Sendable, Identifiable {
    struct Context: Codable, Hashable, Sendable {
        var relation: String
        var id: String
        var name: String
        var url: String
    }

    struct PlaceLink: Codable, Hashable, Sendable {
        var id: String
        var name: String
        var url: String
        var status: Verification
        var straightLineMetres: Double?
    }

    var id: String
    var name: String
    var url: String
    var availability: String
    var scope: String
    var gates: [PlannerGate]
    var context: [Context]
    var facts: [Fact]
    var places: [PlaceLink]
}

struct PlannerSection: Codable, Hashable, Sendable, Identifiable {
    var kind: String
    var note: String
    var total: Int
    var candidates: [PlannerCandidate]

    var id: String { kind }
}

struct PlannerResult: Codable, Hashable, Sendable {
    var goal: String
    var sections: [PlannerSection]
    var unknowns: [String]
}

// MARK: Errors the API declares

/// An error body: `{ "_tag": "EntityNotFound", ... }`.
struct APIErrorBody: Codable, Sendable {
    var tag: String
    var id: String?
    var hint: String?
    var reason: String?
    var message: String?

    enum CodingKeys: String, CodingKey {
        case tag = "_tag"
        case id, hint, reason, message
    }
}
