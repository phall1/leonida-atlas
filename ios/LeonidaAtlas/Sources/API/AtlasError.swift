import Foundation

/// Everything that can go wrong asking the atlas, as values: the errors the
/// API declares (by their `_tag`), and the transport's own.
enum AtlasError: Error, Hashable, Sendable {
    /// `EntityNotFound` (404).
    case entityNotFound(id: String, hint: String?)
    /// `PlaceNotFound` (404).
    case placeNotFound(id: String)
    /// `NoRoute` (422): no road joins the two points.
    case noRoute(reason: String)
    /// `AtlasUnavailable` (503): the store is importing or down.
    case unavailable(reason: String)
    /// `BadRequest` (400): a parameter the API refused.
    case badRequest(message: String)
    /// No network and nothing cached for this request.
    case offline
    /// Any other HTTP status.
    case status(Int)
    /// The body did not match the contract.
    case decoding(String)
    case cancelled

    /// One line a person can read.
    var message: String {
        switch self {
        case .entityNotFound: "That record isn't in the atlas."
        case .placeNotFound: "That place isn't in the atlas."
        case let .noRoute(reason): reason
        case .unavailable: "The atlas is updating. Try again in a moment."
        case let .badRequest(message): message
        case .offline: "You're offline, and this hasn't been saved yet."
        case let .status(code): "The atlas answered \(code)."
        case .decoding: "The atlas sent something this version can't read. Update the app."
        case .cancelled: "Cancelled."
        }
    }

    /// Maps an error response (status and `_tag` body) to its case.
    static func from(status: Int, body: Data) -> AtlasError {
        guard let error = try? JSONDecoder().decode(APIErrorBody.self, from: body) else { return .status(status) }
        switch error.tag {
        case "EntityNotFound": return .entityNotFound(id: error.id ?? "", hint: error.hint)
        case "PlaceNotFound": return .placeNotFound(id: error.id ?? "")
        case "NoRoute": return .noRoute(reason: error.reason ?? "No road connects these points.")
        case "AtlasUnavailable": return .unavailable(reason: error.reason ?? "")
        case "BadRequest": return .badRequest(message: error.message ?? "Bad request")
        default: return .status(status)
        }
    }
}
