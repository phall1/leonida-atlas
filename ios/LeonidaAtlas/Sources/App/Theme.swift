import SwiftUI
import UIKit

/// The atlas at dusk: harbour ink, paper text, one accent (sunset amber).
/// Colour belongs to the data (a layer, a marker); the chrome stays quiet.
enum Theme {
    static let ink = Color(hex: "#0b1220")
    /// A step up from ink: fields, rules.
    static let raised = Color(hex: "#151d2c")
    static let rule = Color.white.opacity(0.12)
    static let accent = Color(hex: "#ffb05c")
    static let sun = accent
    static let pink = Color(hex: "#ff5a9e")
    static let water = Color(hex: "#0b1727")
}

/// Archivo, the web wordmark's face (SIL OFL), set wide and heavy for display:
/// the wordmark, editorial titles and the big numerals. Body text stays SF.
enum Typeface {
    private static let wght = 0x7767_6874 // 'wght'
    private static let wdth = 0x7764_7468 // 'wdth'

    static func archivo(size: CGFloat, weight: CGFloat, width: CGFloat) -> UIFont {
        let variation: [Int: CGFloat] = [wght: weight, wdth: width]
        let descriptor = UIFontDescriptor(fontAttributes: [
            .family: "Archivo",
            UIFontDescriptor.AttributeName(rawValue: kCTFontVariationAttribute as String): variation,
        ])
        return UIFont(descriptor: descriptor, size: size)
    }

    /// Scaled with Dynamic Type from `style`.
    static func display(size: CGFloat, weight: CGFloat = 800, width: CGFloat = 125, relativeTo style: UIFont.TextStyle, category: UIContentSizeCategory) -> Font {
        let base = archivo(size: size, weight: weight, width: width)
        let scaled = UIFontMetrics(forTextStyle: style).scaledFont(for: base, compatibleWith: UITraitCollection(preferredContentSizeCategory: category))
        return Font(scaled as CTFont)
    }

    /// The navigation bar's titles in the display face.
    @MainActor static func styleNavigationBars() {
        let large = UIFontMetrics(forTextStyle: .largeTitle).scaledFont(for: archivo(size: 30, weight: 800, width: 118))
        let inline = UIFontMetrics(forTextStyle: .headline).scaledFont(for: archivo(size: 17, weight: 700, width: 110))
        let appearance = UINavigationBar.appearance()
        appearance.largeTitleTextAttributes = [.font: large]
        appearance.titleTextAttributes = [.font: inline]
    }
}

private struct DisplayFont: ViewModifier {
    @Environment(\.dynamicTypeSize) private var size
    let points: CGFloat
    let weight: CGFloat
    let width: CGFloat
    let style: UIFont.TextStyle

    func body(content: Content) -> some View {
        content.font(Typeface.display(size: points, weight: weight, width: width, relativeTo: style, category: UIContentSizeCategory(size)))
    }
}

extension View {
    /// Archivo at `points`, scaling with Dynamic Type like `style`.
    func display(_ points: CGFloat, weight: CGFloat = 800, width: CGFloat = 125, relativeTo style: UIFont.TextStyle = .title1) -> some View {
        modifier(DisplayFont(points: points, weight: weight, width: width, style: style))
    }
}

/// The Atlas mark, drawn natively: a diamond lit from the sunset with an ink core.
struct AtlasMark: View {
    var size: CGFloat = 28

    var body: some View {
        ZStack {
            Diamond().fill(LinearGradient(colors: [Theme.pink, Theme.sun], startPoint: .topLeading, endPoint: .bottomTrailing))
            Diamond().fill(Theme.ink.opacity(0.9)).scaleEffect(0.42)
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
