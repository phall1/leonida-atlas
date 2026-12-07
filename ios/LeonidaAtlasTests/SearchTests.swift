import Foundation
import Testing
@testable import LeonidaAtlas

@Suite("Instant search")
struct SearchTests {
    /// A tiny index in the web's format.
    static let tiny: SearchIndex = {
        let data = SearchIndexData(
            cats: [
                .init(id: "gun-stores", name: "Gun stores", layer: "shops", color: "#38bdf8", keywords: "ammo weapon gun", count: 12),
                .init(id: "cocaine-flamingos", name: "Cocaine Flamingos", layer: "collectibles", color: "#f5b942", keywords: "collect hidden", count: 125),
                .init(id: "landmark-safehouses", name: "Safehouses", layer: "properties", color: "#a78bfa", keywords: "home", count: 6),
            ],
            areas: ["Vice Beach", "Starfish Island"],
            places: [
                .init(name: "Ammu-Nation", cat: 0, area: 0, x: 10, y: 20, id: "p:ammu", count: 4),
                .init(name: "Cocaine Flamingo", cat: 1, area: 1, x: 30, y: 40, id: "p:flamingo", count: 125),
                .init(name: "Unnamed shop", cat: 0, area: -1, x: 0, y: 0, id: "p:unnamed", count: 1),
            ],
            things: [
                .init(name: "Truffade Thrax", type: "vehicle", id: "vehicle:thrax", chapter: 3, alias: "Truffade Super"),
                .init(name: "Mansion Thrax", type: "mission", id: "mission:mansion-thrax", chapter: -1, alias: ""),
            ]
        )
        return SearchIndex(data)
    }()

    @Test func wordsFoldCaseAccentsAndPlurals() {
        #expect(Words.split("Café d’Élan's 2nd-floor") == ["cafe", "delans", "2nd", "floor"])
        #expect(Words.stem("flamingos") == "flamingo")
        #expect(Words.stem("robberies") == "robbery")
        #expect(Words.stem("class") == "class")
    }

    @Test func typoDistance() {
        #expect(Words.distance("thrax", "thraks", max: 2) == 2)
        #expect(Words.distance("flamngo", "flamingo", max: 1) == 1)
        #expect(Words.distance("ab", "ba", max: 1) == 1)
        #expect(Words.distance("abc", "xyz", max: 1) == 2)
    }

    @Test func namesMatchWholeByPrefixAndWithATypo() {
        let index = Self.tiny
        // The shorter name ranks first on a tie, as on the web ("Mansion Thrax" before "Truffade Thrax").
        #expect(index.find("thrax").things.map(\.id) == ["mission:mansion-thrax", "vehicle:thrax"])
        #expect(index.find("thra").things.map(\.id).contains("vehicle:thrax"))
        #expect(index.find("flamngo").categories.map(\.id).contains("cocaine-flamingos"))
        #expect(index.find("gun stor").categories.first?.id == "gun-stores")
    }

    @Test func slangReachesTheAtlasWordsAndIntents() {
        #expect(Words.intent("fast whips") == .cars)
        #expect(Words.intent("big score") == .scores)
        #expect(Words.intent("bird") == .flamingos)
        #expect(Words.intent("What can I do?") == .plan)
        #expect(Words.intent("thrax") == nil)
        #expect(Self.tiny.find("bird").categories.map(\.id).contains("cocaine-flamingos"))
        #expect(Self.tiny.find("strap").categories.map(\.id).contains("gun-stores"))
    }

    @Test func unnamedPlacesRankLast() {
        let found = Self.tiny.find("shop")
        #expect(found.places.last?.id == "p:unnamed")
    }

    @Test func emptyAndStopWordQueries() {
        #expect(Self.tiny.find("").isEmpty)
        #expect(Self.tiny.find("   ").isEmpty)
        #expect(!Self.tiny.find("gun stores near me").places.isEmpty)
    }

    /// The full index the app ships, ranked exactly as the web ranks it.
    @Test func matchesTheWebRanking() throws {
        let url = try #require(BundledData.directory?.appending(path: "search.json"), "run `bun run ios:bundle`")
        let index = try SearchIndex(json: Data(contentsOf: url))
        struct Golden: Decodable {
            let query: String
            let intent: String?
            let places: [String]
            let things: [String]
            let categories: [String]
        }
        let golden = try Fixture.decode([Golden].self, "generated/search-golden.json")
        #expect(golden.count > 20)
        for g in golden {
            let found = index.find(g.query)
            #expect(found.places.map(\.id) == g.places, "places for \(g.query)")
            #expect(found.things.map(\.id) == g.things, "things for \(g.query)")
            #expect(found.categories.map(\.id) == g.categories, "categories for \(g.query)")
            #expect(found.intent?.rawValue == g.intent, "intent for \(g.query)")
        }
    }

    @Test func fullIndexIsFastEnoughToTypeInto() throws {
        let url = try #require(BundledData.directory?.appending(path: "search.json"))
        let data = try Data(contentsOf: url)
        let clock = ContinuousClock()
        var index: SearchIndex?
        let build = clock.measure { index = try? SearchIndex(json: data) }
        let built = try #require(index)
        let query = clock.measure { for q in ["c", "co", "coc", "coca", "cocai", "cocain", "cocaine"] { _ = built.find(q) } }
        // Generous bounds for a simulator under load; a phone is faster.
        #expect(build < .seconds(3))
        #expect(query < .seconds(1))
    }
}
