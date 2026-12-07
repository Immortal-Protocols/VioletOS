// The look, drawn from four references measured with extract-taste (companion/mac/taste): gentle.systems and
// 1x.tech/neo for the ground, the ink and the pills, truffle.net for the one dark key and its hover, apple.com for
// the type and the material; and from ChatGPT's own app (taste/chatgpt-study.md, read with REA) for the chat's
// proportions and springs. Apple's calm, Teenage Engineering's small caps and one orange.
import AppKit
import CoreText
import SwiftUI

enum Violet {
    // Each colour has a light and a dark value (dark after ChatGPT's own greys, read with REA: #131313 to #303030).
    private static func pair(_ light: NSColor, _ dark: NSColor) -> Color {
        Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light })
    }
    private static func white(_ w: CGFloat, _ a: CGFloat = 1) -> NSColor { NSColor(white: w, alpha: a) }

    // ground: aluminium, never pure white (gentle #f6f6f6, neo #f7f7f7); in the dark, ChatGPT's #131313
    static let ground = pair(white(0.969), white(0.075))
    /// a raised surface: the composer, cards (truffle, gentle #ffffff; dark #262626)
    static let raised = pair(white(1), white(0.15))
    /// pills, keys at rest and your messages: ink at 5.5% over the ground (gentle #eeeeee)
    static let fill = pair(white(0, 0.055), white(1, 0.08))
    /// under the pointer: clearly more than at rest
    static let fillHover = pair(white(0, 0.095), white(1, 0.13))
    /// the one that is chosen: more again, so chosen, hovered and resting read apart
    static let fillSelected = pair(white(0, 0.11), white(1, 0.15))
    /// the sidebar, a step off the ground
    static let side = pair(white(0.935), white(0.105))
    // ink: by alpha, never a grey hex (neo 72% / 44%, truffle 80% / 60%)
    static let ink = pair(white(0, 0.84), white(1, 0.92))
    static let inkSoft = pair(white(0, 0.52), white(1, 0.6))
    static let inkFaint = pair(white(0, 0.34), white(1, 0.38))
    static let line = pair(white(0, 0.07), white(1, 0.08))
    /// the one dark object: the send key (truffle rgba(0,0,0,.8)); in the dark it turns light
    static let key = pair(white(0, 0.84), white(1, 0.92))
    /// what stands on the key
    static let onKey = pair(white(1), white(0.08))
    /// one colour, only where something is live or is the voice key: a violet, the app's own name, softer than
    /// the orange it replaces (#6c5ce7 in light, lifted to #8b7dff in the dark)
    static let live = pair(NSColor(srgbRed: 0.424, green: 0.361, blue: 0.906, alpha: 1), NSColor(srgbRed: 0.545, green: 0.49, blue: 1, alpha: 1))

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

/// A small label, as written (no capitals): a section's name, a state.
struct Caps: View {
    let text: String
    var color: Color = Violet.inkSoft
    init(_ text: String, color: Color = Violet.inkSoft) { self.text = text; self.color = color }
    var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .medium))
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
                .foregroundStyle(kind == .dark ? Violet.onKey : Violet.ink)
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
            case .plain: return hover ? Violet.raised : Violet.fill
            case .raised: return hover ? Violet.fillHover : Violet.raised
            case .dark: return Violet.key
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
            .foregroundStyle(dark ? Violet.onKey : Violet.inkSoft)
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

/// Light, dark, or as the Mac is: kept in UserDefaults as `appearance` (so `-appearance dark` sets it for one run).
enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }
    var scheme: ColorScheme? { self == .light ? .light : self == .dark ? .dark : nil }
    var symbol: String { self == .light ? "sun.max" : self == .dark ? "moon" : "circle.lefthalf.filled" }
    var next: Appearance { self == .system ? .light : self == .light ? .dark : .system }
    var name: String { self == .system ? "As the Mac is" : self == .light ? "Light" : "Dark" }
}
