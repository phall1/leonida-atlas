import Foundation
import SwiftUI

// Reading the knowledge layer for the UI, as the web does it
// (`src/web/Entities.ts`, `src/web/Intents.ts`).

extension Entity {
    func fact(_ key: String) -> Fact? { facts.first { $0.key == key && !$0.value.isNull } }
    func number(_ key: String) -> Double? { fact(key)?.value.number }
    func text(_ key: String) -> String? { fact(key)?.value.string }

    /// The story chapter it opens up in, and how that is known.
    var chapterInfo: (chapter: Int?, status: Verification) {
        let f = facts.first { $0.key == "availableFromChapter" || $0.key == "chapter" }
        if let f, let n = f.value.number { return (Int(n), f.status) }
        if let chapter { return (Int(chapter), f?.status ?? .estimated) }
        return (nil, .unknown)
    }

    /// Payout range as one short figure: "$135k", "$80k–120k", "up to $1.2M".
    var take: String? {
        let min = number("payoutMin"), max = number("payoutMax")
        if let min, let max { return min == max ? Money.short(max) : "\(Money.short(min))–\(Money.short(max).dropFirst())" }
        if let max { return "up to \(Money.short(max))" }
        return nil
    }
}

enum Money {
    /// $1,250 → "$1,250"; $135,000 → "$135k"; $1,200,000 → "$1.2M".
    static func short(_ n: Double) -> String {
        if n >= 1_000_000 {
            let m = n / 1_000_000
            return n.truncatingRemainder(dividingBy: 1_000_000) == 0 ? "$\(Int(m))M" : "$\(String(format: "%.1f", m))M"
        }
        if n >= 10_000 { return "$\(Int((n / 1000).rounded()))k" }
        return "$" + n.formatted(.number.precision(.fractionLength(0)).grouping(.automatic).locale(Locale(identifier: "en_US")))
    }

    static func full(_ n: Double) -> String {
        "$" + n.formatted(.number.precision(.fractionLength(0)).locale(Locale(identifier: "en_US")))
    }
}

enum Distance {
    static func text(_ metres: Double) -> String {
        metres < 1000 ? "\(Int(metres.rounded())) m" : "\(String(format: "%.1f", metres / 1000)) km"
    }

    static func time(_ seconds: Double) -> String {
        seconds < 90 ? "\(Int(seconds.rounded())) s" : "\(Int((seconds / 60).rounded())) min"
    }

    static func between(_ a: Position, _ b: Position) -> Double { hypot(a.x - b.x, a.y - b.y) }

    /// Eight-point compass from `a` towards `b` (y is north).
    static func compass(from a: Position, to b: Position) -> String {
        let degrees = (atan2(b.x - a.x, b.y - a.y) * 180 / .pi + 360).truncatingRemainder(dividingBy: 360)
        return ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][Int((degrees + 22.5) / 45) % 8]
    }
}

/// A ranked vehicle, once per model name.
struct VehicleRow: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let kind: String?
    let speed: Double?
    let spawns: Double?
    let chapter: Int?

    init(_ e: Entity) {
        id = e.id
        name = e.name
        kind = e.text("vehicleClass")
        speed = e.number("speedRating")
        spawns = e.number("spawnCount")
        chapter = e.chapterInfo.chapter
    }
}

enum Security: String, Sendable {
    case high, medium, low

    var color: Color {
        switch self {
        case .high: Color(hex: Theme.Tone.clay)
        case .medium: Color(hex: Theme.Tone.brass)
        case .low: Color(hex: Theme.Tone.sage)
        }
    }
}

struct ScoreRow: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let kind: String?
    let security: Security?
    let take: String?
    let chapter: Int?

    init(_ e: Entity) {
        id = e.id
        name = e.name
        kind = e.text("targetKind")
        security = e.text("securityLevel").flatMap { Security(rawValue: $0.lowercased()) }
        take = e.take
        chapter = e.chapterInfo.chapter
    }
}

/// One row per name, in rank order.
func uniqueByName<A>(_ rows: [A], name: (A) -> String) -> [A] {
    var seen = Set<String>()
    return rows.filter { seen.insert(name($0).lowercased()).inserted }
}

struct Rating: Hashable, Identifiable, Sendable {
    let key: String
    let label: String
    let value: Double
    let status: Verification
    var id: String { key }
}

enum Prose {
    /// "super car" → "Super car".
    static func sentence(_ s: String) -> String {
        guard let first = s.first else { return s }
        return first.uppercased() + s.dropFirst()
    }
}

enum Facts {
    private static let ratings: [(String, String)] = [
        ("speedRating", "Speed"), ("accelerationRating", "Acceleration"), ("brakingRating", "Braking"),
        ("asphaltHandlingRating", "Handling"), ("tractionRating", "Traction"), ("offRoadHandlingRating", "Off-road"),
    ]

    static let ratingKeys = Set(ratings.map(\.0))

    /// 0–10 ratings worth a bar on a vehicle card, in reading order.
    static func ratings(_ e: Entity) -> [Rating] {
        ratings.compactMap { key, label in
            guard let f = e.facts.first(where: { $0.key == key }), let v = f.value.number else { return nil }
            return Rating(key: key, label: label, value: v, status: f.status)
        }
    }

    /// Bookkeeping keys a card leaves out.
    private static let hidden: Set<String> = ["mapped", "targetKind", "sites", "kind", "type", "availableFromChapter", "chapter", "habitats", "storyDependent", "order"]

    struct Line: Hashable, Identifiable, Sendable {
        let key: String
        let label: String
        let value: String
        let status: Verification
        let source: String?
        var id: String { key }
    }

    static func value(_ f: Fact) -> String {
        switch f.value {
        case .null: return "?"
        case let .bool(b): return b ? "Yes" : "No"
        case let .array(a): return a.compactMap(\.string).joined(separator: ", ")
        case let .number(n):
            if f.unit == "$" { return Money.full(n) }
            let text = n.formatted(.number.locale(Locale(identifier: "en_US")))
            guard let unit = f.unit else { return text }
            return unit.hasPrefix("/") ? text + unit : "\(text) \(unit)"
        case let .string(s): return s
        case .object: return "…"
        }
    }

    /// Facts that answer "how do I get it, what's in it", payout ranges merged into one line.
    static func lines(_ e: Entity, skipping skip: Set<String> = []) -> [Line] {
        let shown = e.facts.filter { f in
            if f.value.isNull || hidden.contains(f.key) || skip.contains(f.key) { return false }
            if case let .array(a) = f.value, a.isEmpty { return false }
            return true
        }
        let min = shown.first { $0.key == "payoutMin" }
        let max = shown.first { $0.key == "payoutMax" }
        var out = shown.filter { $0.key != "payoutMin" && $0.key != "payoutMax" }
            .map { Line(key: $0.key, label: $0.label, value: value($0), status: $0.status, source: $0.source) }
        if let min, let max, let a = min.value.number, let b = max.value.number {
            out.insert(Line(key: "payout", label: "Take", value: a == b ? Money.full(b) : "\(Money.full(a))–\(Money.full(b))", status: max.status, source: max.source), at: 0)
        } else if let max {
            out.insert(Line(key: max.key, label: max.label, value: value(max), status: max.status, source: max.source), at: 0)
        }
        return out
    }
}

extension Verification {
    var color: Color {
        switch self {
        case .confirmed: Color(hex: Theme.Tone.sage)
        case .communityReported: Color(hex: Theme.Tone.brass)
        case .estimated: Color(hex: Theme.Tone.slate)
        case .speculative: Color(hex: Theme.Tone.dusk)
        case .unknown: Color(hex: "#5f6a64")
        }
    }

    var name: String {
        switch self {
        case .confirmed: "Confirmed from game files"
        case .communityReported: "Community reported"
        case .estimated: "Estimated"
        case .speculative: "Unconfirmed"
        case .unknown: "Unknown"
        }
    }
}

enum EntityType {
    static func name(_ type: String) -> String {
        [
            "vehicle": "Vehicle", "weapon": "Weapon", "species": "Wildlife", "character": "Character", "robbery": "Robbery",
            "property": "Property", "business": "Operation", "collectible": "Collectible set", "chapter": "Chapter",
            "mission": "Mission", "equipment": "Equipment", "mechanic": "Mechanic", "reward": "Valuable", "region": "Region",
            "place": "Place",
        ][type] ?? type.capitalized
    }

    static func symbol(_ type: String) -> String {
        [
            "vehicle": "car.side", "weapon": "scope", "species": "pawprint", "character": "person", "robbery": "lock.square.stack",
            "property": "house", "business": "building.2", "collectible": "sparkles", "chapter": "book.pages",
            "mission": "flag.checkered", "equipment": "wrench.and.screwdriver", "mechanic": "gearshape", "reward": "diamond",
            "region": "map", "place": "mappin",
        ][type] ?? "circle.hexagongrid"
    }
}

/// A place an entity points at (spawns, sites, habitats), with the bare place id the map uses.
struct MappedPlace: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let area: String?
    let position: Position
}

struct Linked: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let type: String
    let rel: String
}

extension EntityDetail {
    /// Where it is on the map. A vehicle's `spawns-at` list can also hold a variant's
    /// spot (the Thrax lists Andrew Node's Thrax, a record of its own); when the spots
    /// named for the vehicle add up to its recorded spawn count, only those are its spawns.
    var places: [MappedPlace] {
        let all = related.compactMap { r -> MappedPlace? in
            guard r.type == "place", let p = r.position else { return nil }
            return MappedPlace(id: r.id.replacing(/^place:/, with: ""), name: r.name, area: r.area?.first, position: p)
        }
        guard let count = entity.number("spawnCount") else { return all }
        let own = all.filter { $0.name == entity.name }
        return own.count == Int(count) && own.count < all.count ? own : all
    }

    /// How many places it has, as the card quotes it everywhere: the recorded spawn
    /// count when there is one (the API lists at most 25 spawns), else the places listed.
    var placeCount: Int {
        entity.number("spawnCount").map { max(Int($0), places.count) } ?? places.count
    }

    /// "See 4 spawns", "See 25 of 54 spawns", "See 3 on the map".
    var placesLabel: String {
        let shown = places.count, total = placeCount
        let noun = entity.type == "vehicle" ? (total == 1 ? " spawn" : " spawns") : " on the map"
        return shown < total ? "See \(shown) of \(total)\(noun)" : "See \(total)\(noun)"
    }

    /// A vehicle's identity in one line: "Truffade · Super car · 2019".
    var vehicleLine: String? {
        guard entity.type == "vehicle" else { return nil }
        let kind = [entity.text("vehicleClass"), entity.text("type")].compactMap { $0 }.joined(separator: " ")
        let year = entity.number("year").map { String(Int($0)) }
        let parts = [entity.text("make"), kind.isEmpty ? nil : Prose.sentence(kind), year].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// "Hyper, Standout Vehicle".
    var spawnGroups: String? {
        guard case let .array(a)? = entity.fact("mapGroups")?.value else { return nil }
        let names = a.compactMap(\.string)
        return names.isEmpty ? nil : names.joined(separator: ", ")
    }

    /// The summary as a sentence, for records without structured facts to show instead.
    var sentence: String? {
        entity.summary.isEmpty ? nil : Prose.sentence(entity.summary)
    }

    /// Other entities it is linked to, either way round, without duplicates or places.
    var linked: [Linked] {
        var seen: Set<String> = [entity.id]
        var out: [Linked] = []
        for r in related where r.type != "place" && seen.insert(r.id).inserted {
            out.append(Linked(id: r.id, name: r.name, type: r.type, rel: entity.relations.first { $0.target == r.id }?.rel ?? ""))
        }
        for ref in referencedBy where ref.from.type != "place" && seen.insert(ref.from.id).inserted {
            out.append(Linked(id: ref.from.id, name: ref.from.name, type: ref.from.type, rel: ref.rel))
        }
        return out
    }
}

extension PlaceDetail {
    /// The entity ids that may describe this place, most specific first (`entityIdsFor` on the web).
    var entityIds: [String] {
        let p = hit.place
        var ids: [String] = []
        if p.id.hasPrefix("gtavimap:"), hit.layer == "crime" || hit.layer == "robberies" {
            ids.append("robbery:\(p.id.dropFirst("gtavimap:".count))")
        }
        if ["purchasable-garages", "garages", "landmark-safehouses"].contains(p.category) { ids.append("property:\(Slug.make(p.name))") }
        if let vehicle { ids.append("vehicle:\(vehicle.id)") }
        if let species = p.attributes["speciesId"]?.string { ids.append("species:\(species)") }
        if category.collectible { ids.append("collectible:\(p.category)") }
        else if hit.layer == "crime" { ids.append("business:\(p.category)") }
        return ids
    }
}

enum Slug {
    static func make(_ s: String) -> String {
        let folded = s.decomposedStringWithCompatibilityMapping.unicodeScalars.filter { !(0x300...0x36F).contains($0.value) }
        var out = ""
        var dash = false
        for scalar in String(String.UnicodeScalarView(folded)).lowercased().unicodeScalars {
            if ("a"..."z").contains(scalar) || ("0"..."9").contains(scalar) {
                if dash, !out.isEmpty { out.append("-") }
                out.unicodeScalars.append(scalar)
                dash = false
            } else {
                dash = true
            }
        }
        return out
    }
}

enum Planner {
    /// The planner's sections, named for players.
    static func title(_ kind: String) -> String {
        ["missions": "Missions that pay", "gross-takes": "Scores open to you", "hypercar": "Hypercars", "truck": "Trucks", "storage": "Garages"][kind]
            ?? kind.replacingOccurrences(of: "-", with: " ").capitalized
    }

    static func symbol(_ kind: String) -> String {
        ["missions": "flag.checkered", "gross-takes": "lock.square.stack", "hypercar": "car.side", "truck": "truck.box", "storage": "house"][kind] ?? "circle.grid.2x2"
    }

    /// The one number that matters for a candidate, by section.
    static func value(_ kind: String, _ c: PlannerCandidate) -> String? {
        func n(_ key: String) -> Double? { c.facts.first { $0.key == key }?.value.number }
        switch kind {
        case "missions": return n("cashReward").map(Money.short)
        case "gross-takes":
            guard let max = n("payoutMax") else { return nil }
            if let min = n("payoutMin"), min != max { return "\(Money.short(min))–\(Money.short(max).dropFirst())" }
            return Money.short(max)
        case "hypercar": return n("speedRating").map { String(format: "%.1f speed", $0) }
        case "truck": return n("seats").map { "\(Int($0)) seats" }
        case "storage":
            let bays = n("vehicleCapacity").map { "\(Int($0)) \($0 == 1 ? "bay" : "bays")" }
            let price = n("price").map(Money.short)
            let text = [bays, price].compactMap { $0 }.joined(separator: ", ")
            return text.isEmpty ? nil : text
        default: return nil
        }
    }
}

extension Color {
    /// `#rrggbb`.
    init(hex: String) {
        let v = UInt32(hex.trimmingCharacters(in: CharacterSet(charactersIn: "#")), radix: 16) ?? 0xE2E8F0
        self.init(red: Double((v >> 16) & 0xFF) / 255, green: Double((v >> 8) & 0xFF) / 255, blue: Double(v & 0xFF) / 255)
    }
}
