import SwiftUI
import UIKit

/// Night dispatch (DESIGN.md at the repo root, shared with the web): solid
/// colours, one sodium signal, bleached-paper text. Data colours (layers,
/// verification) stay what they are and only ever appear as small marks.
enum Theme {
    /// The base: the page, the map water's darkest.
    static let night = Color(hex: "#0b1311")
    /// Sheet and panels.
    static let asphalt = Color(hex: "#121b18")
    /// Raised: inputs, pressed rows, secondary buttons.
    static let kerb = Color(hex: "#1b2622")
    /// Hairlines between rows and sections.
    static let rule = Color(hex: "#f1eadc").opacity(0.12)
    /// Text: sun-bleached paper, never pure white.
    static let bleach = Color(hex: "#f1eadc")
    /// Secondary text.
    static let salt = Color(hex: "#9ea89f")
    /// The signature: the primary action, focus, "you". One per view.
    static let sodium = Color(hex: "#ffae1a")
    /// Text on sodium.
    static let inkOnSodium = Color(hex: "#1a1204")
    /// The wordmark over the sunset sky (the web's landing).
    static let dusk = Color(hex: "#22132f")
    /// The map's water, behind the map before it paints.
    static let water = Color(hex: "#0a1416")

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
/// (headlines, numerals, button labels), regular width for text; the wordmark
/// is Expanded Black.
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
    /// Archivo Expanded Black.
    case wordmark

    var axes: (weight: CGFloat, width: CGFloat) {
        switch self {
        case .display: (800, 62)
        case let .text(weight): (weight, 100)
        case .wordmark: (900, 125)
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

/// The Atlas mark: a solid sodium diamond with a night core (`src/web/brand.ts`).
struct AtlasMark: View {
    var size: CGFloat = 28

    var body: some View {
        ZStack {
            Diamond().fill(Theme.sodium)
            Diamond().fill(Theme.night.opacity(0.9)).scaleEffect(0.42)
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

struct Diamond: Shape {
    func path(in rect: CGRect) -> Path {
        Path { p in
            p.move(to: CGPoint(x: rect.midX, y: rect.minY))
            p.addLine(to: CGPoint(x: rect.maxX, y: rect.midY))
            p.addLine(to: CGPoint(x: rect.midX, y: rect.maxY))
            p.addLine(to: CGPoint(x: rect.minX, y: rect.midY))
            p.closeSubpath()
        }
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
