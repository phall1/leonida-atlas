import Foundation
import Testing
@testable import LeonidaAtlas

@Suite("Map bridge messages")
struct BridgeTests {
    /// In the order of `Fixtures/bridge.json` "commands"; the web's `test/embed.test.ts` decodes the same file.
    static let commands: [MapCommand] = [
        .flyTo(MapPoint(x: -3855, y: 1346), zoom: 15.5),
        .flyTo(MapPoint(x: 100, y: -200), zoom: nil),
        .fit([MapPoint(x: 0, y: 0), MapPoint(x: 1200.5, y: -340)], maxZoom: 15),
        .reset,
        .setMarkers([MapMarker(id: "gtavimap:flamingo_045", name: "Cocaine Flamingo", x: -3854.94, y: 1346.3, color: "#ff7cc3", label: true)]),
        .setMarkers([MapMarker(id: "gtavimap:flamingo_046", name: "Cocaine Flamingo", x: -3800, y: 1300, label: false)]),
        .setRoute([[1397.4, 2792], [1358.7, 2759.5]]),
        .setFound(["gtavimap:flamingo_045", "gtavimap:flamingo_046"]),
        .setLayers(["collectibles", "robberies"]),
        .setLayers(nil),
        .setSelected("gtavimap:flamingo_045"),
        .setSelected(nil),
        .setDim(true),
        .setMe(MapPoint(x: 1400, y: 2800)),
        .setMe(nil),
        .tilt(true),
        .setInsets(MapInsets(top: 111, right: 8, bottom: 400, left: 8)),
        .setTheme("day"),
    ]

    static let flamingo = MapPlaceRef(id: "gtavimap:flamingo_045", name: "Cocaine Flamingo", category: "cocaine-flamingos",
                                      categoryName: "Cocaine Flamingos", layer: "collectibles", color: "#f5b942", x: -3855, y: 1346)

    static let events: [MapEvent] = [
        .ready(version: 1),
        .firstFrame,
        .tapPlace(flamingo),
        .tapMap(MapPoint(x: 12, y: -40)),
        .longPress(place: nil, at: MapPoint(x: 1400, y: 2800)),
        .longPress(place: flamingo, at: MapPoint(x: -3855, y: 1346)),
        .moveStart(byUser: true),
        .camera(MapPoint(x: -3584, y: 768), zoom: 12.25, pitch: 0.95, tilted: true),
        .error("The map packs did not load"),
    ]

    private static func fixture() throws -> [String: Any] {
        try #require(try Fixture.json("bridge.json") as? [String: Any])
    }

    @Test func commandsEncodeAsThePageExpects() throws {
        let expected = try #require(try Self.fixture()["commands"] as? [[String: Any]])
        try #require(expected.count == Self.commands.count)
        for (command, want) in zip(Self.commands, expected) {
            let got = try JSONSerialization.jsonObject(with: Data(try command.json().utf8)) as? NSDictionary
            #expect(got == want as NSDictionary, "\(command.type)")
        }
    }

    @Test func everyCommandHasAnExample() {
        let types = Set(Self.commands.map(\.type))
        #expect(types == ["flyTo", "fit", "reset", "setMarkers", "setRoute", "setFound", "setLayers", "setSelected", "setDim", "setMe", "tilt", "setInsets", "setTheme"])
    }

    @Test func eventsDecodeFromThePage() throws {
        let bodies = try #require(try Self.fixture()["events"] as? [[String: Any]])
        try #require(bodies.count == Self.events.count)
        for (body, want) in zip(bodies, Self.events) {
            #expect(MapEvent.from(body: body) == want)
        }
    }

    @Test func unknownEventsAreIgnored() {
        #expect(MapEvent.from(body: ["type": "teleport"]) == nil)
        #expect(MapEvent.from(body: ["type": "tapMap", "x": "east"]) == nil)
        #expect(MapEvent.from(body: "not a dictionary") == nil)
    }

    @Test func protocolVersionsAgree() throws {
        let embed = try String(contentsOf: URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../src/embed/protocol.ts"), encoding: .utf8)
        #expect(embed.contains("export const PROTOCOL_VERSION = \(MapBridge.version)"))
    }

    @MainActor @Test func huntShowsWhatIsLeftToFind() async throws {
        let model = AppModel(map: MapController())
        model.query = ""
        let state = model.mapState
        #expect(state.markers.isEmpty)
        #expect(state.layers == nil)
        // The map shows nothing extra until the player picks something.
        model.open(intent: .flamingos)
        await model.loadHunt()
        #expect(model.path == [.intent(.flamingos)])
        #expect(model.mapState.markers.count == Hunt.flamingoTotal - model.found.count)
        #expect(model.mapState.dim)
    }
}
