import Foundation

/// One API operation, typed by what it answers. `operation` and `parameters`
/// name the OpenAPI operation (`GET /api/entities/{id}`) and the query
/// parameters used; `ContractTests` checks every endpoint here against the
/// OpenAPI document generated from `LeonidaApi`.
struct Endpoint<Response: Decodable & Sendable>: Sendable, Hashable {
    let operation: String
    let path: String
    let query: [URLQueryItem]

    var parameters: [String] { query.map(\.name) }

    /// The versioned URL: `/api/v1/...` is the stable name of `/api/...`.
    func url(base: URL) -> URL {
        var components = URLComponents(url: base, resolvingAgainstBaseURL: false)!
        components.percentEncodedPath = "/api/v1" + path.dropFirst("/api".count)
        components.queryItems = query.isEmpty ? nil : query
        return components.url!
    }
}

private func item(_ name: String, _ value: some CustomStringConvertible) -> URLQueryItem {
    URLQueryItem(name: name, value: value.description)
}

private func segment(_ id: String) -> String {
    id.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed.subtracting(CharacterSet(charactersIn: "/"))) ?? id
}

/// The operations the app uses.
enum API {
    static let catalog = Endpoint<Catalog>(operation: "GET /api/catalog", path: "/api/catalog", query: [])

    static func search(_ q: String, near: Position? = nil, limit: Int = 20) -> Endpoint<SearchResult> {
        var query = [item("q", q), item("limit", limit)]
        if let near { query += [item("x", Int(near.x)), item("y", Int(near.y))] }
        return Endpoint(operation: "GET /api/search", path: "/api/search", query: query)
    }

    static func nearby(x: Double, y: Double, radius: Double, category: String? = nil, limit: Int = 50) -> Endpoint<[PlaceHit]> {
        var query = [item("x", Int(x)), item("y", Int(y)), item("radius", Int(radius)), item("limit", limit)]
        if let category { query.append(item("category", category)) }
        return Endpoint(operation: "GET /api/nearby", path: "/api/nearby", query: query)
    }

    static func place(_ id: String) -> Endpoint<PlaceDetail> {
        Endpoint(operation: "GET /api/places/{id}", path: "/api/places/\(segment(id))", query: [])
    }

    static func route(from: Position, to: Position) -> Endpoint<Route> {
        Endpoint(operation: "GET /api/route", path: "/api/route", query: [
            item("fromX", Int(from.x)), item("fromY", Int(from.y)), item("toX", Int(to.x)), item("toY", Int(to.y)),
        ])
    }

    static func entities(type: String, sort: String? = nil, q: String? = nil, limit: Int = 20) -> Endpoint<EntityPage> {
        var query = [item("type", type), item("limit", limit)]
        if let sort { query.append(item("sort", sort)) }
        if let q { query.append(item("q", q)) }
        return Endpoint(operation: "GET /api/entities", path: "/api/entities", query: query)
    }

    static func entity(_ id: String) -> Endpoint<EntityDetail> {
        Endpoint(operation: "GET /api/entities/{id}", path: "/api/entities/\(segment(id))", query: [])
    }

    static func chapterPlan(_ chapter: Int, limit: Int = 5) -> Endpoint<PlannerResult> {
        Endpoint(operation: "GET /api/plan", path: "/api/plan", query: [
            item("goal", "chapter-plan"), item("chapter", chapter), item("limit", limit),
        ])
    }

    /// Every operation above with representative arguments, for the contract test.
    static var all: [(operation: String, parameters: [String])] {
        let here = Position(x: 0, y: 0)
        return [
            (catalog.operation, catalog.parameters),
            (search("bank", near: here).operation, search("bank", near: here).parameters),
            (nearby(x: 0, y: 0, radius: 1, category: "c").operation, nearby(x: 0, y: 0, radius: 1, category: "c").parameters),
            (place("p").operation, place("p").parameters),
            (route(from: here, to: here).operation, route(from: here, to: here).parameters),
            (entities(type: "vehicle", sort: "s", q: "q").operation, entities(type: "vehicle", sort: "s", q: "q").parameters),
            (entity("vehicle:thrax").operation, entity("vehicle:thrax").parameters),
            (chapterPlan(1).operation, chapterPlan(1).parameters),
        ]
    }
}
