import Foundation
@testable import LeonidaAtlas

/// The test bundle's `Fixtures` folder: committed live-shaped API answers and
/// bridge examples, plus `generated/` (written by `bun run ios:bundle`).
enum Fixture {
    private final class Token {}

    static var root: URL {
        Bundle(for: Token.self).url(forResource: "Fixtures", withExtension: nil)!
    }

    static func data(_ path: String) throws -> Data {
        let url = root.appending(path: path)
        guard FileManager.default.fileExists(atPath: url.path(percentEncoded: false)) else {
            throw Missing(path: path)
        }
        return try Data(contentsOf: url)
    }

    static func decode<A: Decodable>(_: A.Type, _ path: String) throws -> A {
        try JSONDecoder().decode(A.self, from: data(path))
    }

    static func json(_ path: String) throws -> Any {
        try JSONSerialization.jsonObject(with: data(path), options: [.fragmentsAllowed])
    }

    struct Missing: Error, CustomStringConvertible {
        let path: String
        var description: String { "Fixtures/\(path) is missing; run `bun run ios:bundle` (or `bun run ios:test`)." }
    }
}
