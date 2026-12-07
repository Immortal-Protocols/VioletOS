// The look, drawn from four references measured with extract-taste (companion/mac/taste): gentle.systems and
// 1x.tech/neo for the ground, the ink and the pills, truffle.net for the one dark key and its hover, apple.com for
// the type and the material; and from ChatGPT's own app (taste/chatgpt-study.md, read with REA) for the chat's
// proportions and springs. Apple's calm, Teenage Engineering's small caps and one orange.
import CoreText
import SwiftUI

enum Violet {
    // ground: aluminium, never pure white (gentle #f6f6f6, neo #f7f7f7)
    static let ground = Color(white: 0.969)
    /// a raised surface: the composer, cards (truffle, gentle #ffffff)
    static let raised = Color.white
    /// pills and your messages: black at 4% over the ground (gentle #eeeeee)
    static let fill = Color.black.opacity(0.045)
    static let fillHover = Color.black.opacity(0.075)
    // ink: black by alpha, never a grey hex (neo 72% / 44%, truffle 80% / 60%)
    static let ink = Color.black.opacity(0.84)
    static let inkSoft = Color.black.opacity(0.52)
    static let inkFaint = Color.black.opacity(0.34)
    static let line = Color.black.opacity(0.07)
    /// the one dark object: the send key (truffle rgba(0,0,0,.8))
    static let key = Color.black.opacity(0.84)
    /// one orange, Teenage Engineering's, only where something is live (neo #ff5c00)
    static let live = Color(red: 1, green: 0.36, blue: 0)

    // shapes
    static let card: CGFloat = 24        // neo cards
    static let bubble: CGFloat = 20      // your message (ChatGPT 16, gentle 15, a little rounder for the larger type)
    static let composer: CGFloat = 26    // ChatGPT 28, 22 when one line
    static let column: CGFloat = 700     // ChatGPT 42–48 rem

    // motion: springs that start from where things are, so everything can be caught mid-way (Apple, ChatGPT)
    /// the default: critically damped, ≈ 350 ms
    static let spring = Animation.spring(response: 0.36, dampingFraction: 1)
    /// something picked up and put down (your message leaving the composer): a little give
    static let lift = Animation.spring(response: 0.42, dampingFraction: 0.82)
    /// large moves (the composer gliding from the middle to the bottom)
    static let glide = Animation.spring(response: 0.55, dampingFraction: 0.9)
    /// words resolving out of a blur: neo's overdamped spring, ≈ 750 ms in
    static let resolve = Animation.spring(response: 0.5, dampingFraction: 1.15)
    /// a fill fading in under the pointer (truffle 250 ms (.16,1,.3,1))
    static let hover = Animation.timingCurve(0.16, 1, 0.3, 1, duration: 0.25)
    /// a key pressed: to 0.98 in 160 ms (truffle)
    static let press = Animation.timingCurve(0.22, 1, 0.36, 1, duration: 0.16)

    // type: SF Pro at one weight for what is read; Space Grotesk Light, the agent's own face on the phone and the
    // site, for the few large words; small caps for labels (TE)
    static func text(_ size: CGFloat = 15) -> Font { .system(size: size, weight: .regular) }
    static func display(_ size: CGFloat) -> Font { .custom("SpaceGrotesk-Light", size: size) }

    /// Registers the bundled Space Grotesk (SIL Open Font License, Fonts/) for this process.
    static func registerFonts() {
        for url in Bundle.main.urls(forResourcesWithExtension: "ttf", subdirectory: nil) ?? [] {
            CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        }
    }
}

/// A label in small capitals, tracked out, as on a Teenage Engineering panel.
struct Caps: View {
    let text: String
    var color: Color = Violet.inkSoft
    init(_ text: String, color: Color = Violet.inkSoft) { self.text = text; self.color = color }
    var body: some View {
        Text(text.uppercased())
            .font(.system(size: 10.5, weight: .medium))
            .tracking(0.9)
            .foregroundStyle(color)
    }
}

/// A pill, 26 high: the one shape of every small control and label (gentle.systems). Its fill fades in under the
/// pointer and it goes to 0.98 when pressed.
struct Pill: ButtonStyle {
    enum Kind { case plain, dark, raised }
    var kind: Kind = .plain
    var height: CGFloat = 28

    func makeBody(configuration: Configuration) -> some View {
        PillBody(configuration: configuration, kind: kind, height: height)
    }

    private struct PillBody: View {
        let configuration: Configuration
        let kind: Kind
        let height: CGFloat
        @State private var hover = false
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            configuration.label
                .font(Violet.text(13))
                .lineLimit(1)
                .padding(.horizontal, 13)
                .frame(height: height)
                .foregroundStyle(kind == .dark ? Color.white : Violet.ink)
                .background(Capsule(style: .continuous).fill(fill))
                .contentShape(Capsule(style: .continuous))
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .opacity(enabled ? 1 : 0.4)
                .animation(Violet.press, value: configuration.isPressed)
                .animation(Violet.hover, value: hover)
                .onHover { hover = $0 }
        }

        private var fill: Color {
            switch kind {
            case .plain: return hover ? Color.white : Violet.fill
            case .raised: return hover ? Violet.fill : Color.white
            case .dark: return hover ? Color.black : Violet.key
            }
        }
    }
}

/// A round key with one symbol: send, stop.
struct RoundKey: ButtonStyle {
    var dark = true
    var size: CGFloat = 32

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: size * 0.44, weight: .semibold))
            .foregroundStyle(dark ? Color.white : Violet.inkSoft)
            .frame(width: size, height: size)
            .background(Circle().fill(dark ? Violet.key : Violet.fill))
            .contentShape(Circle())
            .scaleEffect(configuration.isPressed ? 0.94 : 1)
            .animation(Violet.press, value: configuration.isPressed)
    }
}

extension View {
    /// Apple's material where the system has it (Liquid Glass, macOS 26), a frosted raised surface where it does not.
    @ViewBuilder func glass(radius: CGFloat) -> some View {
        if #available(macOS 26.0, *) {
            self.glassEffect(.regular.interactive(), in: RoundedRectangle(cornerRadius: radius, style: .continuous))
        } else {
            self.background(.regularMaterial, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
        }
    }

    /// The text resolving out of a 2 px blur, as on neo: opacity and blur only, nothing moves.
    func resolving(_ shown: Bool) -> some View {
        self.blur(radius: shown ? 0 : 2.5).opacity(shown ? 1 : 0)
    }
}

/// Entering by resolving out of a blur (neo), for words and replies.
struct ResolveModifier: ViewModifier {
    let shown: Bool
    func body(content: Content) -> some View { content.resolving(shown) }
}

extension AnyTransition {
    static var resolve: AnyTransition {
        .modifier(active: ResolveModifier(shown: false), identity: ResolveModifier(shown: true))
    }
    /// Your message lifting out of the composer: up from below, a touch small, then settled.
    static var lift: AnyTransition {
        .asymmetric(insertion: .modifier(active: LiftModifier(on: false), identity: LiftModifier(on: true)), removal: .opacity)
    }
}

struct LiftModifier: ViewModifier {
    let on: Bool
    func body(content: Content) -> some View {
        content.offset(y: on ? 0 : 26).scaleEffect(on ? 1 : 0.94, anchor: .bottomTrailing).opacity(on ? 1 : 0)
    }
}
