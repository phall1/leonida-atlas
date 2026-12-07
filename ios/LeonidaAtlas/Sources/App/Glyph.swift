import SwiftUI

/// Category glyphs: one line symbol per layer, sharper ones for highlight
/// categories, mirroring the web's `src/web/icons.ts`. DESIGN.md, "Glyphs":
/// outline symbols, monochrome (salt) by default, never on a filled coloured
/// disc; the layer's tone only where it means something (an open card's header).
enum Glyph {
    private static let layers: [String: String] = [
        "collectibles": "star", "stunts": "arrow.up.forward", "robberies": "dollarsign", "crime": "exclamationmark.shield",
        "shops": "bag", "food": "cup.and.saucer", "vehicle-services": "wrench.adjustable", "vehicles": "car",
        "transit": "bus", "activities": "basketball", "racing": "flag.checkered", "encounters": "exclamationmark.triangle",
        "mysteries": "questionmark.circle", "amenities": "mappin", "landmarks": "building.columns", "wildlife": "pawprint",
    ]
    private static let categories: [String: String] = [
        "gun-stores": "scope", "keypad-safes": "lock", "high-end-jewelry-stores": "diamond", "luxury-watches": "diamond",
        "kentons-treasures": "diamond", "landmark-safehouses": "house", "purchasable-garages": "house",
        "landmark-airports": "airplane", "landmark-racetracks": "flag.checkered", "ufo-abduction": "sparkles",
        "presidential-bunkers": "shield",
    ]

    /// The SF Symbol for a category (by id) in a layer.
    static func symbol(layer: String, category: String = "") -> String {
        categories[category] ?? layers[layer] ?? "mappin"
    }
}
