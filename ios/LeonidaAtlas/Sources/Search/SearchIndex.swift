import Foundation

/// Instant search, ported from the web's `src/web/Find.ts` and reading the
/// same index the web build emits (`search.json`): every place name, every
/// record in the knowledge layer and every category. A query matches on every
/// keystroke, tolerates typos and speaks the game's slang ("whip", "score",
/// "bird"). The rankings must match the web's exactly; `SearchTests` checks
/// them against the web's own answers (`search-golden.json`).
struct SearchIndexData: Decodable, Sendable {
    struct Cat: Sendable { let id, name, layer, color, keywords: String; let count: Int }
    /// name, category index, area index (-1: none), x, y, first place id, places with this name
    struct PlaceGroup: Sendable { let name: String; let cat: Int; let area: Int; let x, y: Double; let id: String; let count: Int }
    /// name, type, id, chapter (-1: unknown), extra words to match
    struct Thing: Sendable { let name, type, id: String; let chapter: Int; let alias: String }

    let cats: [Cat]
    let areas: [String]
    let places: [PlaceGroup]
    let things: [Thing]

    private enum Keys: String, CodingKey { case cats, areas, places, things }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        areas = try c.decode([String].self, forKey: .areas)
        var list = try c.nestedUnkeyedContainer(forKey: .cats)
        var cats: [Cat] = []
        while !list.isAtEnd {
            var t = try list.nestedUnkeyedContainer()
            cats.append(Cat(id: try t.decode(String.self), name: try t.decode(String.self), layer: try t.decode(String.self),
                            color: try t.decode(String.self), keywords: try t.decode(String.self), count: try t.decode(Int.self)))
        }
        self.cats = cats
        list = try c.nestedUnkeyedContainer(forKey: .places)
        var places: [PlaceGroup] = []
        places.reserveCapacity(list.count ?? 0)
        while !list.isAtEnd {
            var t = try list.nestedUnkeyedContainer()
            places.append(PlaceGroup(name: try t.decode(String.self), cat: try t.decode(Int.self), area: try t.decode(Int.self),
                                     x: try t.decode(Double.self), y: try t.decode(Double.self), id: try t.decode(String.self), count: try t.decode(Int.self)))
        }
        self.places = places
        list = try c.nestedUnkeyedContainer(forKey: .things)
        var things: [Thing] = []
        while !list.isAtEnd {
            var t = try list.nestedUnkeyedContainer()
            things.append(Thing(name: try t.decode(String.self), type: try t.decode(String.self), id: try t.decode(String.self),
                                chapter: try t.decode(Int.self), alias: try t.decode(String.self)))
        }
        self.things = things
    }

    init(cats: [Cat], areas: [String], places: [PlaceGroup], things: [Thing]) {
        self.cats = cats
        self.areas = areas
        self.places = places
        self.things = things
    }
}

// MARK: Words

enum Words {
    /// Lower case, no accents or apostrophes, words split on anything else.
    static func split(_ text: String) -> [String] {
        var out: [String] = []
        var current = String.UnicodeScalarView()
        for scalar in text.lowercased().decomposedStringWithCanonicalMapping.unicodeScalars {
            let v = scalar.value
            if (0x300...0x36F).contains(v) || v == 0x27 || v == 0x2019 { continue }
            if (0x61...0x7A).contains(v) || (0x30...0x39).contains(v) {
                current.append(scalar)
            } else if !current.isEmpty {
                out.append(String(current))
                current = String.UnicodeScalarView()
            }
        }
        if !current.isEmpty { out.append(String(current)) }
        return out
    }

    /// A light plural fold: "flamingos" and "flamingo" are one word, "class" stays.
    static func stem(_ w: String) -> String {
        let n = w.utf8.count
        if n > 4, w.hasSuffix("ies") { return String(w.dropLast(3)) + "y" }
        if n > 3, w.hasSuffix("s"), !w.hasSuffix("ss") { return String(w.dropLast()) }
        return w
    }

    static let stop: Set<String> = ["the", "a", "an", "of", "in", "to", "for", "and", "where", "is", "find", "me", "my", "some", "on", "at", "best", "near", "nearest", "closest"]

    /// Player words for what the atlas calls something else; each also searches as itself.
    static let slang: [String: [String]] = [
        "whip": ["car", "vehicle"], "ride": ["car", "vehicle"], "wheel": ["car", "vehicle"], "bird": ["flamingo"],
        "score": ["robbery", "heist", "bank", "vault", "safe"], "lick": ["robbery", "heist", "bank"], "heist": ["robbery", "bank", "vault"],
        "rob": ["robbery", "bank", "store"], "strap": ["gun", "weapon"], "piece": ["gun", "weapon"], "gat": ["gun", "weapon"],
        "heat": ["gun", "weapon"], "burner": ["phone", "gun"], "ammo": ["gun", "ammunation"], "crib": ["safehouse", "property", "house"],
        "pad": ["safehouse", "property"], "spot": ["safehouse", "property"], "cop": ["police"], "popo": ["police"],
        "chopper": ["helicopter"], "heli": ["helicopter"], "bike": ["motorcycle", "bicycle"], "drip": ["clothing", "clothes"],
        "fit": ["clothing", "clothes"], "threads": ["clothing", "clothes"], "ink": ["tattoo"], "trim": ["barber"], "haircut": ["barber"],
        "grub": ["restaurant", "food"], "eat": ["restaurant", "food"], "gas": ["fuel", "gas"], "mod": ["customs", "mod"],
        "tune": ["customs", "mod"], "alien": ["ufo"], "gator": ["alligator"], "gem": ["collectible", "treasure"],
        "loot": ["treasure", "safe", "vault"],
    ]

    /// Words that, alone or with a "fast"/"best", ask for one of the landing's intents.
    static let intentSlang: [(Intent, Set<String>)] = [
        (.cars, ["car", "whip", "ride", "supercar", "hypercar", "fastest", "fast", "quickest"]),
        (.scores, ["score", "heist", "lick", "robbery", "biggest", "money", "payout"]),
        (.flamingos, ["flamingo", "bird", "cocaine"]),
        (.plan, ["plan", "chapter", "next", "todo"]),
    ]

    static let qualifiers: Set<String> = ["fast", "fastest", "quickest", "top", "biggest", "big", "pink", "good", "sick"]

    /// The intent a query's words point at, if they are only intent words (and "fast", "best"…).
    static func intent(_ query: String) -> Intent? {
        if query.range(of: #"^\s*what (can|should|do) i do\b"#, options: [.regularExpression, .caseInsensitive]) != nil { return .plan }
        let ws = split(query).map(stem).filter { !stop.contains($0) }
        if ws.isEmpty || ws.count > 3 { return nil }
        return intentSlang.first { _, set in ws.contains(where: set.contains) && ws.allSatisfy { set.contains($0) || qualifiers.contains($0) } }?.0
    }

    /// Damerau-Levenshtein distance, giving up past `max`.
    static func distance(_ a: [UInt8], _ b: [UInt8], max: Int) -> Int {
        if abs(a.count - b.count) > max { return max + 1 }
        var prev2: [Int] = []
        var prev = Array(0...b.count)
        var row = [Int](repeating: 0, count: b.count + 1)
        if a.isEmpty { return b.count }
        for i in 1...a.count {
            row[0] = i
            var best = i
            if b.count > 0 {
                for j in 1...b.count {
                    let cost = a[i - 1] == b[j - 1] ? 0 : 1
                    var v = Swift.min(prev[j] + 1, row[j - 1] + 1, prev[j - 1] + cost)
                    if i > 1, j > 1, a[i - 1] == b[j - 2], a[i - 2] == b[j - 1] { v = Swift.min(v, prev2[j - 2] + 1) }
                    row[j] = v
                    if v < best { best = v }
                }
            }
            if best > max { return max + 1 }
            prev2 = prev
            prev = row
        }
        return prev[b.count]
    }

    static func distance(_ a: String, _ b: String, max: Int) -> Int { distance(Array(a.utf8), Array(b.utf8), max: max) }
}

// MARK: Results

struct FoundPlace: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let category: String
    let categoryName: String
    let layer: String
    let color: String
    let area: String?
    let position: Position
    let count: Int
}

struct FoundThing: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let type: String
    let chapter: Int?
}

struct FoundCategory: Hashable, Identifiable, Sendable {
    let id: String
    let name: String
    let layer: String
    let color: String
    let count: Int
}

struct Found: Sendable, Equatable {
    var query: String
    var intent: Intent?
    var places: [FoundPlace]
    var things: [FoundThing]
    var categories: [FoundCategory]

    static func empty(_ query: String) -> Found { Found(query: query, intent: nil, places: [], things: [], categories: []) }
    var isEmpty: Bool { places.isEmpty && things.isEmpty && categories.isEmpty }
}

/// An insertion-ordered map: the web's rankings depend on `Map` iteration order for ties.
/// A removed key is never added again here, so removal only drops the value.
private struct Ordered<Value> {
    private var keys: [Int] = []
    private var values: [Int: Value] = [:]

    subscript(key: Int) -> Value? {
        get { values[key] }
        set {
            if let newValue {
                if values.updateValue(newValue, forKey: key) == nil { keys.append(key) }
            } else {
                values.removeValue(forKey: key)
            }
        }
    }

    var pairs: [(Int, Value)] { keys.compactMap { key in values[key].map { (key, $0) } } }
}

final class SearchIndex: Sendable {
    private struct Doc: Sendable {
        let kind: UInt8 // 0 place, 1 thing, 2 category
        let i: Int
        let name: String
        let boost: Double
    }

    let data: SearchIndexData
    private let docs: [Doc]
    /// word → documents containing it (`~word` for secondary words: category, area, alias)
    private let postings: [String: [Int]]
    /// every bare word, sorted, for prefix ranges
    private let sorted: [String]
    private let sortedBytes: [[UInt8]]
    /// words by length, for typo matching
    private let byLength: [[String]]

    init(_ data: SearchIndexData) {
        self.data = data
        var docs: [Doc] = []
        var docWords: [[String]] = []
        let unnamed = /^unnamed\b/.ignoresCase().wordBoundaryKind(.simple)
        for (i, p) in data.places.enumerated() {
            let c = data.cats.indices.contains(p.cat) ? data.cats[p.cat] : nil
            let own = Words.split(p.name).map(Words.stem)
            let extra = (Words.split(c?.name ?? "") + (p.area >= 0 && p.area < data.areas.count ? Words.split(data.areas[p.area]) : [])).map(Words.stem)
            let boost = (p.name.firstMatch(of: unnamed) != nil ? -2.0 : 0) + log2(Double(p.count + 1)) * 0.08
            docs.append(Doc(kind: 0, i: i, name: Words.split(p.name).joined(separator: " "), boost: boost))
            docWords.append(own + extra.map { "~\($0)" })
        }
        for (i, t) in data.things.enumerated() {
            docs.append(Doc(kind: 1, i: i, name: Words.split(t.name).joined(separator: " "), boost: 0.35))
            docWords.append(Words.split(t.name).map(Words.stem) + (Words.split(t.alias) + Words.split(t.type)).map { "~\(Words.stem($0))" })
        }
        for (i, c) in data.cats.enumerated() {
            docs.append(Doc(kind: 2, i: i, name: Words.split(c.name).joined(separator: " "), boost: 0.6))
            docWords.append(Words.split(c.name).map(Words.stem) + Words.split(c.keywords).map { "~\(Words.stem($0))" })
        }
        var postings: [String: [Int]] = [:]
        for (d, ws) in docWords.enumerated() {
            var seen = Set<String>()
            for w in ws where seen.insert(w).inserted { postings[w, default: []].append(d) }
        }
        var bare = Set<String>()
        for w in postings.keys { bare.insert(w.hasPrefix("~") ? String(w.dropFirst()) : w) }
        let sortedBytes = bare.map { Array($0.utf8) }.sorted { $0.lexicographicallyPrecedes($1) }
        let sorted = sortedBytes.map { String(decoding: $0, as: UTF8.self) }
        var byLength: [[String]] = []
        for w in sortedBytes {
            while byLength.count <= w.count { byLength.append([]) }
            byLength[w.count].append(String(decoding: w, as: UTF8.self))
        }
        self.docs = docs
        self.postings = postings
        self.sorted = sorted
        self.sortedBytes = sortedBytes
        self.byLength = byLength
    }

    convenience init(json: Data) throws {
        self.init(try JSONDecoder().decode(SearchIndexData.self, from: json))
    }

    private func lowerBound(_ key: [UInt8]) -> Int {
        var lo = 0, hi = sortedBytes.count
        while lo < hi {
            let mid = (lo + hi) >> 1
            if sortedBytes[mid].lexicographicallyPrecedes(key) { lo = mid + 1 } else { hi = mid }
        }
        return lo
    }

    /// Index words a query word matches, with how well: exact 3, prefix 2, one typo 1.4, two 0.9. In the web's order.
    private func matches(_ q: String, last: Bool) -> [(String, Double)] {
        var order: [String] = []
        var score: [String: Double] = [:]
        func add(_ w: String, _ s: Double) {
            if let old = score[w] {
                if old < s { score[w] = s }
            } else {
                score[w] = s
                order.append(w)
            }
        }
        let qb = Array(q.utf8)
        if postings[q] != nil || postings["~\(q)"] != nil { add(q, 3) }
        if qb.count >= (last ? 1 : 3) {
            var k = lowerBound(qb)
            while k < sortedBytes.count, sortedBytes[k].starts(with: qb) {
                let w = sorted[k]
                if w != q { add(w, 2 - min(0.6, Double(sortedBytes[k].count - qb.count) * 0.05)) }
                k += 1
            }
        }
        if qb.count >= 4 {
            let maxD = qb.count >= 8 ? 2 : 1
            for len in (qb.count - maxD)...(qb.count + maxD) where len >= 0 && len < byLength.count {
                for w in byLength[len] where score[w] == nil {
                    let d = Words.distance(qb, Array(w.utf8), max: maxD)
                    if d <= maxD { add(w, d == 1 ? 1.4 : 0.9) }
                }
            }
            // A typo in a word still being typed: compare against the start of longer words.
            if last, qb.count >= 5, qb.count + 2 < byLength.count {
                for len in (qb.count + 2)..<byLength.count {
                    for w in byLength[len] where score[w] == nil {
                        if Words.distance(qb, Array(w.utf8.prefix(qb.count)), max: 1) <= 1 { add(w, 1.1) }
                    }
                }
            }
        }
        return order.map { ($0, score[$0]!) }
    }

    /// Everything the index knows that matches `query`: every word must match
    /// (as typed, as a prefix, with a typo, or through slang), ranked by how well.
    func find(_ query: String, places placeLimit: Int = 8, things thingLimit: Int = 6, categories categoryLimit: Int = 3) -> Found {
        let raw = Words.split(query).map(Words.stem)
        let terms = raw.filter { !Words.stop.contains($0) }
        let ws = terms.isEmpty ? raw : terms
        if ws.isEmpty { return .empty(query) }
        var scores = Ordered<Double>()
        for (n, w) in ws.enumerated() {
            let last = n == ws.count - 1
            var variants: [(String, Double)] = [(w, 1)]
            for alt in Words.slang[w] ?? [] {
                let s = Words.stem(alt)
                if let at = variants.firstIndex(where: { $0.0 == s }) { variants[at].1 = 0.85 } else { variants.append((s, 0.85)) }
            }
            var best = Ordered<Double>()
            for (variant, weight) in variants {
                for (word, s) in matches(variant, last: last) {
                    for (key, factor) in [(word, 1.0), ("~\(word)", 0.55)] {
                        for d in postings[key] ?? [] {
                            let v = s * weight * factor
                            if (best[d] ?? 0) < v { best[d] = v }
                        }
                    }
                }
            }
            if n == 0 {
                scores = best
            } else {
                for (d, v) in scores.pairs {
                    if let add = best[d] { scores[d] = v + add } else { scores[d] = nil }
                }
            }
        }
        let phrase = ws.joined(separator: " ")
        let ranked = scores.pairs.enumerated().map { order, pair in
            let doc = docs[pair.0]
            let bonus: Double = doc.name == phrase ? 4 : doc.name.hasPrefix(phrase) ? 2 : 0
            return (doc: doc, score: pair.1 + bonus + doc.boost, order: order)
        }.sorted { a, b in
            if a.score != b.score { return a.score > b.score }
            if a.doc.name.utf16.count != b.doc.name.utf16.count { return a.doc.name.utf16.count < b.doc.name.utf16.count }
            return a.order < b.order
        }

        var found = Found(query: query, intent: Words.intent(query), places: [], things: [], categories: [])
        for (doc, _, _) in ranked {
            switch doc.kind {
            case 0 where found.places.count < placeLimit:
                let p = data.places[doc.i]
                let c = data.cats[p.cat]
                found.places.append(FoundPlace(id: p.id, name: p.name, category: c.id, categoryName: c.name, layer: c.layer, color: c.color,
                                               area: p.area >= 0 && p.area < data.areas.count ? data.areas[p.area] : nil,
                                               position: Position(x: p.x, y: p.y), count: p.count))
            case 1 where found.things.count < thingLimit:
                let t = data.things[doc.i]
                found.things.append(FoundThing(id: t.id, name: t.name, type: t.type, chapter: t.chapter >= 0 ? t.chapter : nil))
            case 2 where found.categories.count < categoryLimit:
                let c = data.cats[doc.i]
                found.categories.append(FoundCategory(id: c.id, name: c.name, layer: c.layer, color: c.color, count: c.count))
            default: break
            }
            if found.places.count >= placeLimit, found.things.count >= thingLimit, found.categories.count >= categoryLimit { break }
        }
        return found
    }
}
