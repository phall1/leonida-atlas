import SwiftUI
import UIKit

/// The theme the app is in: the player's choice (Settings, the sheet's "Theme"
/// row), kept across launches. SwiftUI views that read `Theme` redraw when it
/// changes; the map hears it over the bridge (`setTheme`).
@Observable
final class ThemeStore: @unchecked Sendable {
    static let shared = ThemeStore()
    private static let key = "AtlasTheme"

    private(set) var palette: Palette

    init(defaults: UserDefaults = .standard) {
        let saved = defaults.string(forKey: Self.key)
        palette = Palette.all.first { $0.id == saved } ?? .default
    }

    var id: String {
        get { palette.id }
        set {
            guard let next = Palette.all.first(where: { $0.id == newValue }), next != palette else { return }
            palette = next
            UserDefaults.standard.set(next.id, forKey: Self.key)
        }
    }
}

/// The app's colours (DESIGN.md at the repo root, shared with the web), from
/// the theme on: solid surfaces, one signal, paper-coloured text. Data
/// colours (the muted layer tones, verification) only ever appear as small
/// marks. The palettes are generated from src/theme/themes (Theme+Generated.swift).
enum Theme {
    private static var current: Palette { ThemeStore.shared.palette }

    /// The base: the page, the map water's darkest.
    static var night: Color { current.page }
    /// Sheet and panels.
    static var asphalt: Color { current.sheet }
    /// Raised: inputs, pressed rows, secondary buttons.
    static var kerb: Color { current.raised }
    /// Hairlines between rows and sections.
    static var rule: Color { current.rule }
    /// Text: sun-bleached paper at night, ink by day.
    static var bleach: Color { current.text }
    /// Secondary text.
    static var salt: Color { current.muted }
    /// The signature: the primary action, focus, "you". One per view.
    static var sodium: Color { current.signal }
    /// Text on sodium.
    static var inkOnSodium: Color { current.onSignal }
    /// The map's water, behind the map before it paints.
    static var water: Color { current.water }
    /// A fact no source states.
    static var unknown: Color { current.unknown }
    /// The system chrome's scheme for the theme.
    static var scheme: ColorScheme { current.dark ? .dark : .light }

    /// The category palette (DESIGN.md, "Category colour"): seven muted tones of
    /// about the same lightness, as hex. The app uses them only as small marks,
    /// glyph strokes and progress rules.
    enum Tone {
        static var brass: String { current.tones.brass }
        static var clay: String { current.tones.clay }
        static var sea: String { current.tones.sea }
        static var slate: String { current.tones.slate }
        static var sage: String { current.tones.sage }
        static var dusk: String { current.tones.dusk }
        static var bone: String { current.tones.bone }

        /// A layer's or category's tone (the API's `tone`) in the theme; its `color` (the default theme's) when there is none.
        static func hex(_ tone: String?, fallback: String) -> String {
            tone.flatMap { current.tones[$0] } ?? fallback
        }
    }
    /// "Found": a collectible marked, a requirement met.
    static var found: Color { current.found }

    /// Radii by object.
    enum Radius {
        static let sheet: CGFloat = 20
        static let plate: CGFloat = 6
        static let tag: CGFloat = 3
    }
}

/// DESIGN.md motion: `cubic-bezier(.2, .8, .2, 1)`, 180 ms small, 280 ms sheets and pages;
/// with Reduce Motion, short fades only.
enum Motion {
    static let small = Animation.timingCurve(0.2, 0.8, 0.2, 1, duration: 0.18)
    static let page = Animation.timingCurve(0.2, 0.8, 0.2, 1, duration: 0.28)
    static let fade = Animation.easeOut(duration: 0.12)

    static func small(reduced: Bool) -> Animation { reduced ? fade : small }
    static func page(reduced: Bool) -> Animation { reduced ? fade : page }
}

/// Archivo (SIL OFL), one family in two widths: condensed ExtraBold for display
/// (headlines, numerals, button labels), regular width for text.
enum Typeface {
    private static let wght = 0x7767_6874 // 'wght'
    private static let wdth = 0x7764_7468 // 'wdth'

    static func archivo(size: CGFloat, weight: CGFloat, width: CGFloat) -> UIFont {
        let variation: [Int: CGFloat] = [wght: weight, wdth: width]
        let descriptor = UIFontDescriptor(fontAttributes: [
            .family: "Archivo",
            UIFontDescriptor.AttributeName(rawValue: kCTFontVariationAttribute as String): variation,
            .featureSettings: [[
                UIFontDescriptor.FeatureKey.type: kNumberSpacingType,
                UIFontDescriptor.FeatureKey.selector: kMonospacedNumbersSelector,
            ]],
        ])
        return UIFont(descriptor: descriptor, size: size)
    }

    static func scaled(_ font: UIFont, _ style: UIFont.TextStyle, _ category: UIContentSizeCategory) -> Font {
        Font(UIFontMetrics(forTextStyle: style).scaledFont(for: font, compatibleWith: UITraitCollection(preferredContentSizeCategory: category)) as CTFont)
    }

    /// Navigation titles in the display face, in bleach.
    @MainActor static func styleNavigationBars() {
        let bleach = UIColor(Theme.bleach)
        let large = UIFontMetrics(forTextStyle: .largeTitle).scaledFont(for: archivo(size: 36, weight: 800, width: 62))
        let inline = UIFontMetrics(forTextStyle: .headline).scaledFont(for: archivo(size: 20, weight: 800, width: 62))
        let appearance = UINavigationBar.appearance()
        appearance.largeTitleTextAttributes = [.font: large, .foregroundColor: bleach]
        appearance.titleTextAttributes = [.font: inline, .foregroundColor: bleach]
    }
}

enum Face {
    /// Archivo Condensed ExtraBold, tabular figures.
    case display
    /// Archivo at regular width.
    case text(weight: CGFloat)

    var axes: (weight: CGFloat, width: CGFloat) {
        switch self {
        case .display: (800, 62)
        case let .text(weight): (weight, 100)
        }
    }
}

private struct ArchivoFont: ViewModifier {
    @Environment(\.dynamicTypeSize) private var size
    let face: Face
    let points: CGFloat
    let style: UIFont.TextStyle

    func body(content: Content) -> some View {
        let axes = face.axes
        content.font(Typeface.scaled(Typeface.archivo(size: points, weight: axes.weight, width: axes.width), style, UIContentSizeCategory(size)))
    }
}

extension View {
    /// Archivo Condensed ExtraBold at `points`, scaling with Dynamic Type like `style`.
    func display(_ points: CGFloat, relativeTo style: UIFont.TextStyle = .title1) -> some View {
        modifier(ArchivoFont(face: .display, points: points, style: style))
    }

    /// Archivo in `face` at `points`, scaling with Dynamic Type like `style`.
    func archivo(_ face: Face, _ points: CGFloat, relativeTo style: UIFont.TextStyle = .body) -> some View {
        modifier(ArchivoFont(face: face, points: points, style: style))
    }
}

// ---------------------------------------------------------------- buttons

/// Primary: solid sodium, ink-on-sodium label in Display 20. One per view.
struct PrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .display(20, relativeTo: .headline)
            .foregroundStyle(Theme.inkOnSodium)
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: 50)
            .background(Theme.sodium.opacity(configuration.isPressed ? 0.85 : 1), in: .rect(cornerRadius: Theme.Radius.plate))
            .contentShape(.rect)
    }
}

/// Secondary: kerb fill, bleach label in Text 600 16.
struct SecondaryButtonStyle: ButtonStyle {
    var fill = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .archivo(.text(weight: 600), 16, relativeTo: .callout)
            .foregroundStyle(Theme.bleach)
            .padding(.horizontal, 14)
            .frame(maxWidth: fill ? .infinity : nil, minHeight: 50)
            .background(Theme.kerb.opacity(configuration.isPressed ? 0.7 : 1), in: .rect(cornerRadius: Theme.Radius.plate))
            .overlay { RoundedRectangle(cornerRadius: Theme.Radius.plate).stroke(Theme.rule, lineWidth: 1) }
            .contentShape(.rect)
    }
}

/// HUD plate over the map: 44 pt square, asphalt at 94%, a 1 pt rule border; "on" is a sodium icon.
struct PlateButtonStyle: ButtonStyle {
    var on = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(on ? Theme.sodium : Theme.bleach)
            .frame(width: 44, height: 44)
            .plate()
            .opacity(configuration.isPressed ? 0.75 : 1)
    }
}

extension View {
    /// The HUD plate background, for things over the map.
    func plate(radius: CGFloat = Theme.Radius.plate) -> some View {
        background(Theme.asphalt.opacity(0.94), in: .rect(cornerRadius: radius))
            .overlay { RoundedRectangle(cornerRadius: radius).stroke(Theme.rule, lineWidth: 1) }
    }

    func primaryAction() -> some View { buttonStyle(PrimaryButtonStyle()) }
    func secondaryAction(fill: Bool = false) -> some View { buttonStyle(SecondaryButtonStyle(fill: fill)) }
}
