import SwiftUI

/// The atlas at dusk (`src/web/brand.ts`, `src/web/shell.ts`): harbour ink,
/// Vice pink into sunset amber, water under everything.
enum Theme {
    static let ink = Color(hex: "#0b1220")
    static let pink = Color(hex: "#ff5a9e")
    static let sun = Color(hex: "#ffb05c")
    static let water = Color(hex: "#0b1727")
    static let sunset = LinearGradient(colors: [pink, sun], startPoint: .topLeading, endPoint: .bottomTrailing)

    /// The wordmark: wide, heavy, a little tracked.
    static func wordmark(_ style: Font.TextStyle = .largeTitle) -> Font {
        .system(style, design: .default, weight: .black).width(.expanded)
    }
}

/// The Atlas mark, drawn natively: a diamond lit from the sunset with an ink core.
struct AtlasMark: View {
    var size: CGFloat = 28

    var body: some View {
        ZStack {
            Diamond().fill(Theme.sunset)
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

extension View {
    /// A capsule of Liquid Glass, tinted when given a colour.
    func glassCapsule(_ tint: Color? = nil) -> some View {
        var glass = Glass.regular.interactive()
        if let tint { glass = glass.tint(tint.opacity(0.35)) }
        return glassEffect(glass, in: .capsule)
    }
}
