import Foundation
import Testing
@testable import LeonidaAtlas

@Suite("API decoding against live-shaped answers")
struct APIDecodingTests {
    @Test func catalog() throws {
        let catalog = try Fixture.decode(Catalog.self, "api/catalog.json")
        #expect(catalog.layers.count == 16)
        let flamingos = try #require(catalog.categories.first { $0.id == "cocaine-flamingos" })
        #expect(flamingos.collectible)
        #expect(flamingos.count == 125)
    }

    @Test func entityDetail() throws {
        let detail = try Fixture.decode(EntityDetail.self, "api/entity-thrax.json")
        #expect(detail.entity.id == "vehicle:thrax")
        #expect(detail.entity.name == "Truffade Thrax")
        #expect(detail.entity.number("speedRating") == 8.7)
        #expect(detail.entity.text("vehicleClass") == "Super")
        // A list-valued fact, an unknown fact and a fact's status all survive.
        #expect(detail.entity.fact("mapGroups")?.value == .array([.string("Hyper"), .string("Standout Vehicle")]))
        #expect(detail.entity.facts.first { $0.key == "topSpeed" }?.value == .null)
        #expect(detail.entity.fact("speedRating")?.status == .communityReported)
        #expect(!detail.places.isEmpty)
        #expect(detail.places.allSatisfy { !$0.id.hasPrefix("place:") })
        #expect(Facts.ratings(detail.entity).map(\.label).prefix(2) == ["Speed", "Acceleration"])
    }

    @Test func aVehicleQuotesOneSpawnCount() throws {
        // The Thrax records 4 spawn points; its spawns-at list also holds Andrew Node's
        // Thrax, a variant with a record of its own. The card, the map and the button agree.
        let detail = try Fixture.decode(EntityDetail.self, "api/entity-thrax.json")
        #expect(detail.places.count == 4)
        #expect(detail.places.allSatisfy { $0.name == "Truffade Thrax" })
        #expect(detail.placeCount == 4)
        #expect(detail.placesLabel == "See 4 spawns")
        #expect(detail.vehicleLine == "Truffade · Super car · 2019")
        #expect(detail.spawnGroups == "Hyper, Standout Vehicle")
        #expect(detail.linked.contains { $0.id == "vehicle:andrew-nodes-thrax" })
    }

    @Test func entityPages() throws {
        let cars = try Fixture.decode(EntityPage.self, "api/entities-vehicles.json")
        #expect(cars.items.count == 3)
        #expect(cars.coverage.first?.key == "speedRating")
        let rows = cars.items.map(VehicleRow.init)
        #expect(rows.first?.speed == 9.2)

        let scores = try Fixture.decode(EntityPage.self, "api/entities-robberies.json")
        let top = ScoreRow(scores.items[0])
        #expect(top.take != nil)
    }

    @Test func places() throws {
        let nearby = try Fixture.decode([PlaceHit].self, "api/nearby-flamingos.json")
        #expect(nearby.first?.distance != nil)
        #expect(nearby.first?.direction != nil)

        let place = try Fixture.decode(PlaceDetail.self, "api/place-flamingo.json")
        #expect(place.hit.place.id == "gtavimap:flamingo_045")
        #expect(place.category.collectible)
        #expect(place.entityIds.contains("collectible:cocaine-flamingos"))

        let search = try Fixture.decode(SearchResult.self, "api/search-bank.json")
        #expect(search.hits.allSatisfy { $0.score != nil })
    }

    @Test func routeAndPlan() throws {
        let route = try Fixture.decode(Route.self, "api/route.json")
        #expect(route.path.allSatisfy { $0.count == 2 })
        #expect(route.distance >= route.straight)

        let plan = try Fixture.decode(PlannerResult.self, "api/plan-chapter-2.json")
        #expect(plan.sections.map(\.kind).contains("hypercar"))
        let thrax = try #require(plan.sections.flatMap(\.candidates).first { $0.id == "vehicle:thrax" })
        #expect(thrax.gates.contains { $0.status == "unmet" })
    }

    @Test func declaredErrors() throws {
        let notFound = AtlasError.from(status: 404, body: try Fixture.data("api/error-entity-not-found.json"))
        guard case let .entityNotFound(id, hint) = notFound else { Issue.record("got \(notFound)"); return }
        #expect(id == "vehicle:nope")
        #expect(hint?.contains("vehicle:thrax") == true)

        #expect(AtlasError.from(status: 422, body: try Fixture.data("api/error-no-route.json")) == .noRoute(reason: "No road connects these points."))
        #expect(AtlasError.from(status: 502, body: Data("<html>".utf8)) == .status(502))
    }

    @Test func unknownStatusesReadAsUnknown() throws {
        let fact = try JSONDecoder().decode(Fact.self, from: Data(#"{"key":"k","label":"K","value":3,"status":"rumoured"}"#.utf8))
        #expect(fact.status == .unknown)
        #expect(fact.value == .number(3))
    }

    @Test func formatting() {
        #expect(Money.short(1250) == "$1,250")
        #expect(Money.short(135_000) == "$135k")
        #expect(Money.short(1_200_000) == "$1.2M")
        #expect(Money.short(2_000_000) == "$2M")
        #expect(Distance.text(640) == "640 m")
        #expect(Distance.text(8976) == "9.0 km")
        #expect(Distance.compass(from: Position(x: 0, y: 0), to: Position(x: 10, y: 10)) == "NE")
        #expect(Slug.make("Andrew Node's Garage") == "andrew-node-s-garage")
    }
}

@Suite("The client's contract")
struct ContractTests {
    /// The OpenAPI document of this checkout's `LeonidaApi` (`bun run ios:bundle` writes it).
    @Test func everyEndpointIsInTheContract() throws {
        let spec = try #require(try Fixture.json("generated/openapi.json") as? [String: Any])
        let paths = try #require(spec["paths"] as? [String: [String: Any]])
        for (operation, parameters) in API.all {
            let parts = operation.split(separator: " ", maxSplits: 1).map(String.init)
            let method = parts[0].lowercased()
            let op = try #require(paths[parts[1]]?[method] as? [String: Any], "\(operation) is not in the OpenAPI document")
            let declared = Set(((op["parameters"] as? [[String: Any]]) ?? []).compactMap { $0["name"] as? String })
            for name in parameters {
                #expect(declared.contains(name), "\(operation) has no parameter \(name)")
            }
        }
    }

    @Test func urlsUseTheVersionedPath() {
        let url = API.entity("vehicle:thrax").url(base: AtlasClient.site)
        #expect(url.absoluteString == "https://gta.phall.io/api/v1/entities/vehicle:thrax")
        let search = API.search("gun store", near: Position(x: 1400.6, y: 2800), limit: 5).url(base: AtlasClient.site)
        #expect(search.absoluteString == "https://gta.phall.io/api/v1/search?q=gun%20store&limit=5&x=1400&y=2800")
    }

    @Test func intentBundlesDecode() throws {
        // The same files the app ships (Web/data), decoded with the API's shapes.
        let cars = try #require(BundledData.ranking(.cars), "run `bun run ios:bundle`")
        #expect(cars.page.items.count == 15)
        #expect(!cars.previews.isEmpty)
        let plan = try #require(BundledData.plan)
        #expect(plan.chapters.map(\.chapter) == [1, 2, 3, 4, 5])
        let hunt = try #require(BundledData.hunt)
        #expect(hunt.category == Hunt.flamingoCategory)
        #expect(hunt.hits.count == Hunt.flamingoTotal)
    }

    @Test func cacheServesOfflineAnswers() async throws {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let cache = ResponseCache(directory: dir)
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [OfflineProtocol.self]
        let client = AtlasClient(session: URLSession(configuration: config), cache: cache)
        let endpoint = API.route(from: Position(x: 1400, y: 2800), to: Position(x: -6500, y: 3967))
        // Nothing saved: offline is an error.
        await #expect(throws: AtlasError.offline) { try await client.get(endpoint) }
        // Saved once: offline answers from the cache.
        await cache.write(try Fixture.data("api/route.json"), for: endpoint.url(base: AtlasClient.site))
        let route = try await client.get(endpoint)
        #expect(route.distance == 8976)
    }
}

/// A network that is always down.
final class OfflineProtocol: URLProtocol {
    override class func canInit(with _: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() { client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet)) }
    override func stopLoading() {}
}
