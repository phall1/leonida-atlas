import CryptoKit
import Foundation

/// Answers kept on disk (Caches/atlas-api), keyed by URL, so anything seen
/// once works offline. The atlas changes with deploys, not by the minute.
actor ResponseCache {
    struct Entry: Sendable {
        let data: Data
        let age: TimeInterval
    }

    private let directory: URL

    init(directory: URL? = nil) {
        let base = directory ?? FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
        self.directory = base.appending(path: "atlas-api", directoryHint: .isDirectory)
        try? FileManager.default.createDirectory(at: self.directory, withIntermediateDirectories: true)
    }

    private func file(for url: URL) -> URL {
        let digest = SHA256.hash(data: Data(url.absoluteString.utf8)).map { String(format: "%02x", $0) }.joined()
        return directory.appending(path: "\(digest.prefix(32)).json")
    }

    func read(_ url: URL) -> Entry? {
        let file = file(for: url)
        guard let data = try? Data(contentsOf: file),
              let modified = (try? FileManager.default.attributesOfItem(atPath: file.path(percentEncoded: false)))?[.modificationDate] as? Date
        else { return nil }
        return Entry(data: data, age: Date.now.timeIntervalSince(modified))
    }

    func write(_ data: Data, for url: URL) {
        try? data.write(to: file(for: url), options: .atomic)
    }
}

/// How a request may use the disk cache.
enum CachePolicy: Sendable {
    /// Ask the network; fall back to the saved answer when it fails.
    case networkFirst
    /// Use a saved answer younger than this; otherwise as `networkFirst`.
    case fresh(for: TimeInterval)
}

/// The typed client for the atlas API (`https://gta.phall.io/api/v1`).
/// Every call returns the contract's type or throws an `AtlasError`.
struct AtlasClient: Sendable {
    static let site = URL(string: "https://gta.phall.io")!

    let base: URL
    let session: URLSession
    let cache: ResponseCache

    init(base: URL = AtlasClient.site, session: URLSession = .shared, cache: ResponseCache = ResponseCache()) {
        self.base = base
        self.session = session
        self.cache = cache
    }

    func get<R>(_ endpoint: Endpoint<R>, policy: CachePolicy = .networkFirst) async throws(AtlasError) -> R {
        let url = endpoint.url(base: base)
        if case let .fresh(maxAge) = policy, let saved = await cache.read(url), saved.age < maxAge,
           let value = try? Self.decode(R.self, from: saved.data) {
            return value
        }
        let data: Data
        do {
            data = try await fetch(url)
        } catch {
            if case .cancelled = error { throw error }
            // Offline or failing: the last answer for this exact request, however old.
            if let saved = await cache.read(url), let value = try? Self.decode(R.self, from: saved.data) { return value }
            throw error
        }
        let value = try Self.decode(R.self, from: data)
        await cache.write(data, for: url)
        return value
    }

    private func fetch(_ url: URL) async throws(AtlasError) -> Data {
        var request = URLRequest(url: url, timeoutInterval: 12)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch let error as URLError where error.code == .cancelled {
            throw .cancelled
        } catch is CancellationError {
            throw .cancelled
        } catch {
            throw .offline
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else { throw AtlasError.from(status: status, body: data) }
        return data
    }

    static func decode<R: Decodable>(_: R.Type, from data: Data) throws(AtlasError) -> R {
        do {
            return try JSONDecoder().decode(R.self, from: data)
        } catch let DecodingError.keyNotFound(key, context) {
            throw .decoding("missing \(key.stringValue) at \(context.codingPath.map(\.stringValue).joined(separator: "."))")
        } catch let DecodingError.typeMismatch(_, context), let DecodingError.valueNotFound(_, context) {
            throw .decoding("\(context.debugDescription) at \(context.codingPath.map(\.stringValue).joined(separator: "."))")
        } catch {
            throw .decoding(String(describing: error))
        }
    }
}
