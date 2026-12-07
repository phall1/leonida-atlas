import Foundation

/// The map bridge, mirroring `src/embed/protocol.ts`: JSON objects with a
/// `type`, positions in game metres. `BridgeTests` and the web's
/// `test/embed.test.ts` read the same examples (`Fixtures/bridge.json`).
enum MapBridge {
    static let version = 1
    /// The `WKScriptMessageHandler` name the page posts to.
    static let handlerName = "atlas"
}

struct MapPoint: Codable, Hashable, Sendable {
    var x: Double
    var y: Double

    init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }

    init(_ p: Position) { self.init(x: p.x, y: p.y) }
    var position: Position { Position(x: x, y: y) }
}

struct MapInsets: Codable, Hashable, Sendable {
    var top: Double
    var right: Double
    var bottom: Double
    var left: Double
}

struct MapMarker: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var name: String
    var x: Double
    var y: Double
    /// Without a colour the map draws it in the theme's signal.
    var color: String? = nil
    var label: Bool
}

/// Native → map.
enum MapCommand: Encodable, Hashable, Sendable {
    case flyTo(MapPoint, zoom: Double?)
    case fit([MapPoint], maxZoom: Double?)
    case reset
    case setMarkers([MapMarker])
    case setRoute([[Double]])
    case setFound([String])
    case setLayers([String]?)
    case setSelected(String?)
    case setDim(Bool)
    case setMe(MapPoint?)
    case tilt(Bool)
    case setInsets(MapInsets)
    /// The theme on (src/theme/themes), so the map matches the chrome.
    case setTheme(String)

    var type: String {
        switch self {
        case .flyTo: "flyTo"
        case .fit: "fit"
        case .reset: "reset"
        case .setMarkers: "setMarkers"
        case .setRoute: "setRoute"
        case .setFound: "setFound"
        case .setLayers: "setLayers"
        case .setSelected: "setSelected"
        case .setDim: "setDim"
        case .setMe: "setMe"
        case .tilt: "tilt"
        case .setInsets: "setInsets"
        case .setTheme: "setTheme"
        }
    }

    private enum Keys: String, CodingKey {
        case type, x, y, zoom, points, maxZoom, markers, ids, layers, id, dim, me, on, insets, theme
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        try c.encode(type, forKey: .type)
        switch self {
        case let .flyTo(p, zoom):
            try c.encode(p.x, forKey: .x)
            try c.encode(p.y, forKey: .y)
            try c.encode(zoom, forKey: .zoom)
        case let .fit(points, maxZoom):
            try c.encode(points, forKey: .points)
            try c.encode(maxZoom, forKey: .maxZoom)
        case .reset:
            break
        case let .setMarkers(markers):
            try c.encode(markers, forKey: .markers)
        case let .setRoute(points):
            try c.encode(points, forKey: .points)
        case let .setFound(ids):
            try c.encode(ids, forKey: .ids)
        case let .setLayers(layers):
            try c.encode(layers, forKey: .layers)
        case let .setSelected(id):
            try c.encode(id, forKey: .id)
        case let .setDim(dim):
            try c.encode(dim, forKey: .dim)
        case let .setMe(me):
            try c.encode(me, forKey: .me)
        case let .tilt(on):
            try c.encode(on, forKey: .on)
        case let .setInsets(insets):
            try c.encode(insets, forKey: .insets)
        case let .setTheme(theme):
            try c.encode(theme, forKey: .theme)
        }
    }

    /// The command as the JSON text the page receives.
    func json() throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return String(decoding: try encoder.encode(self), as: UTF8.self)
    }
}

/// A place the map reports (a tap or a long press), with the bare place id.
struct MapPlaceRef: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var name: String
    var category: String
    var categoryName: String
    var layer: String
    var color: String
    var x: Double
    var y: Double

    var position: Position { Position(x: x, y: y) }
}

/// Map → native.
enum MapEvent: Decodable, Hashable, Sendable {
    case ready(version: Int)
    case firstFrame
    case tapPlace(MapPlaceRef)
    case tapMap(MapPoint)
    case longPress(place: MapPlaceRef?, at: MapPoint)
    case moveStart(byUser: Bool)
    case camera(MapPoint, zoom: Double, pitch: Double, tilted: Bool)
    case error(String)

    private enum Keys: String, CodingKey {
        case type, version, place, x, y, byUser, zoom, pitch, tilted, message
    }

    struct UnknownEvent: Error {
        let type: String
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        let type = try c.decode(String.self, forKey: .type)
        func point() throws -> MapPoint { MapPoint(x: try c.decode(Double.self, forKey: .x), y: try c.decode(Double.self, forKey: .y)) }
        switch type {
        case "ready": self = .ready(version: try c.decode(Int.self, forKey: .version))
        case "firstFrame": self = .firstFrame
        case "tapPlace": self = .tapPlace(try c.decode(MapPlaceRef.self, forKey: .place))
        case "tapMap": self = .tapMap(try point())
        case "longPress": self = .longPress(place: try c.decodeIfPresent(MapPlaceRef.self, forKey: .place), at: try point())
        case "moveStart": self = .moveStart(byUser: try c.decode(Bool.self, forKey: .byUser))
        case "camera":
            self = .camera(try point(), zoom: try c.decode(Double.self, forKey: .zoom), pitch: try c.decode(Double.self, forKey: .pitch),
                           tilted: try c.decode(Bool.self, forKey: .tilted))
        case "error": self = .error(try c.decode(String.self, forKey: .message))
        default: throw UnknownEvent(type: type)
        }
    }

    /// Decodes what `WKScriptMessage.body` carries (a dictionary from the page's object).
    static func from(body: Any) -> MapEvent? {
        guard JSONSerialization.isValidJSONObject(body), let data = try? JSONSerialization.data(withJSONObject: body) else { return nil }
        return try? JSONDecoder().decode(MapEvent.self, from: data)
    }
}
