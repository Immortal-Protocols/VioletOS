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

    private static func rgb(_ hex: UInt32) -> NSColor {
        NSColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255, blue: CGFloat(hex & 0xff) / 255, alpha: 1)
    }

    // The ground and its tones: aluminium (the default: neutral, never pure white, after gentle #f6f6f6 and neo
    // #f7f7f7; in the dark a neutral charcoal) or one of the four grounds taken from photographs (taste/grounds):
    // each keeps its photo's hue, lifted to a window's lightness, with ink tinted toward the same hue.
    private static var p: Theme.Palette? { Theme.current.palette }

    static var ground: Color { p.map { pair(rgb($0.ground.0), rgb($0.ground.1)) } ?? pair(white(0.969), rgb(0x1c1c1d)) }
    /// a raised surface: the composer, cards
    static var raised: Color { p.map { pair(rgb($0.raised.0), rgb($0.raised.1)) } ?? pair(white(1), rgb(0x2a2a2b)) }
    /// pills, keys at rest and your messages: ink at a few percent over the ground
    static var fill: Color { p.map { inkPair($0, 0.06, 0.08) } ?? pair(white(0, 0.055), white(1, 0.08)) }
    /// under the pointer: clearly more than at rest
    static var fillHover: Color { p.map { inkPair($0, 0.10, 0.13) } ?? pair(white(0, 0.095), white(1, 0.13)) }
    /// the one that is chosen: more again, so chosen, hovered and resting read apart
    static var fillSelected: Color { p.map { inkPair($0, 0.12, 0.15) } ?? pair(white(0, 0.11), white(1, 0.15)) }
    /// the sidebar, a step off the ground
    static var side: Color { p.map { pair(rgb($0.side.0), rgb($0.side.1)) } ?? pair(white(0.935), rgb(0x151516)) }
    // ink: by alpha, never a grey hex (neo 72% / 44%, truffle 80% / 60%); tinted grounds take a tinted ink
    static var ink: Color { p.map { inkPair($0, 1, 1) } ?? pair(white(0, 0.84), white(1, 0.92)) }
    static var inkSoft: Color { p.map { inkPair($0, 0.66, 0.60) } ?? pair(white(0, 0.52), white(1, 0.6)) }
    static var inkFaint: Color { p.map { inkPair($0, 0.51, 0.42) } ?? pair(white(0, 0.34), white(1, 0.38)) }
    static var line: Color { p.map { inkPair($0, 0.08, 0.08) } ?? pair(white(0, 0.07), white(1, 0.08)) }
    /// the one dark object: the send key (truffle rgba(0,0,0,.8)); in the dark it turns light
    static var key: Color { p.map { pair(rgb($0.key), rgb($0.ink.1)) } ?? pair(white(0, 0.84), white(1, 0.92)) }
    /// what stands on the key
    static var onKey: Color { p.map { pair(rgb($0.raised.0), rgb($0.ground.1)) } ?? pair(white(1), white(0.08)) }

    private static func inkPair(_ p: Theme.Palette, _ light: CGFloat, _ dark: CGFloat) -> Color {
        pair(rgb(p.ink.0).withAlphaComponent(light), rgb(p.ink.1).withAlphaComponent(dark))
    }
    /// one colour, only for the talk key and where something is live: black (the default), the brand's red, or orange
    static var live: Color {
        switch KeyTone.current {
        case .black: return key
        case .red: return Color(red: 0.722, green: 0.161, blue: 0.122)      // #b8291f
        case .orange: return Color(red: 0.925, green: 0.357, blue: 0.141)   // #ec5b24
        }
    }
    /// what stands on the talk key
    static var onLive: Color { KeyTone.current == .black ? onKey : .white }

    // shapes: the liquid look rounds them (neo cards 24, ChatGPT's composer 28); the Violet look keeps them tight
    static var card: CGFloat { Look.current == .violet ? 8 : 24 }
    static var bubble: CGFloat { Look.current == .violet ? 8 : 20 }
    static var composer: CGFloat { Look.current == .violet ? 10 : 26 }
    /// the shape of a small control: a capsule, or a tight rounded rectangle in the Violet look
    static var pill: AnyShape { Look.current == .violet ? AnyShape(RoundedRectangle(cornerRadius: 6, style: .continuous)) : AnyShape(Capsule(style: .continuous)) }
    /// the shape of a round key
    static var round: AnyShape { Look.current == .violet ? AnyShape(RoundedRectangle(cornerRadius: 7, style: .continuous)) : AnyShape(Circle()) }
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
    /// the large words: Space Grotesk Light (track them only slightly: -0.01em, so nothing looks squeezed)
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
                .background(Violet.pill.fill(fill))
                // a raised key keeps a hairline, so it reads against the ground as well as on a card
                .overlay { if kind == .raised { Violet.pill.stroke(Violet.line, lineWidth: 1).padding(0.5) } }
                .contentShape(Violet.pill)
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
            .background(Violet.round.fill(dark ? Violet.key : Violet.fill))
            .contentShape(Violet.round)
            .scaleEffect(configuration.isPressed ? 0.94 : 1)
            .animation(Violet.press, value: configuration.isPressed)
    }
}

extension View {
    /// Apple's material where the system has it (Liquid Glass, macOS 26), a frosted raised surface where it does not.
    @ViewBuilder func glass(radius: CGFloat) -> some View {
        if Look.current == .violet || Theme.current != .aluminium {
            // the Violet look, and every coloured ground: a solid surface and one hairline, no glass (glass over a
            // tinted ground reads as a second, muddier colour)
            self.overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(Violet.line, lineWidth: 1))
        } else if #available(macOS 26.0, *) {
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

/// The look: Liquid (rounded, Liquid Glass) or Violet (the brand's: tight corners, solid surfaces, hairlines).
enum Look: String, CaseIterable, Identifiable {
    case liquid, violet
    var id: String { rawValue }
    var name: String { self == .liquid ? "Liquid glass" : "Violet" }
    static var current: Look { Look(rawValue: UserDefaults.standard.string(forKey: "look") ?? "") ?? .liquid }
}

/// The talk key's colour.
enum KeyTone: String, CaseIterable, Identifiable {
    case black, red, orange
    var id: String { rawValue }
    var name: String { rawValue.capitalized }
    static var current: KeyTone { KeyTone(rawValue: UserDefaults.standard.string(forKey: "keyTone") ?? "") ?? .black }
}

/// The window as ChatGPT's and Codex's are: an empty unified toolbar under a hidden title, so the Mac draws its own
/// close, minimise and zoom buttons further in from the corner (centred in the 52-point bar) and rounds the
/// window's corners as it rounds every window with a toolbar.
struct WindowChrome: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async { if let w = view.window { Self.apply(to: w) } }
        return view
    }
    func updateNSView(_ view: NSView, context: Context) {
        DispatchQueue.main.async { if let w = view.window, w.toolbar == nil { Self.apply(to: w) } }
    }

    static func apply(to w: NSWindow) {
        w.styleMask.insert(.fullSizeContentView)
        w.titleVisibility = .hidden
        w.titlebarAppearsTransparent = true
        let bar = NSToolbar(identifier: "violet.window")
        bar.showsBaselineSeparator = false
        bar.displayMode = .iconOnly
        w.toolbar = bar
        w.toolbarStyle = .unified
        w.titlebarSeparatorStyle = .none
    }
}


/// The ground: aluminium, or one taken from a photograph (taste/grounds: measured, then lifted to a window's
/// lightness with the contrast checked: ink 13:1, soft 4.6:1, faint 3:1 on every surface).
enum Theme: String, CaseIterable, Identifiable {
    case aluminium, sage, paper, mist, olive
    var id: String { rawValue }
    var name: String { rawValue.capitalized }
    static var current: Theme { Theme(rawValue: UserDefaults.standard.string(forKey: "theme") ?? "") ?? .aluminium }

    /// light and dark of each tone (the ink's softer levels are its alphas)
    struct Palette {
        let ground: (UInt32, UInt32), raised: (UInt32, UInt32), side: (UInt32, UInt32), ink: (UInt32, UInt32)
        let key: UInt32
    }

    var palette: Palette? {
        switch self {
        case .aluminium: return nil
        case .sage: return Palette(ground: (0xdee9e5, 0x171d1b), raised: (0xeff5f3, 0x222927), side: (0xd3e0db, 0x0f1513), ink: (0x17211d, 0xe4ebe8), key: 0x1c2522)
        case .paper: return Palette(ground: (0xeee9dd, 0x1e1c14), raised: (0xf9f7f0, 0x2a2720), side: (0xe4dfd2, 0x16140d), ink: (0x221e14, 0xece9e2), key: 0x262318)
        case .mist: return Palette(ground: (0xdde9ec, 0x161d1f), raised: (0xeef5f6, 0x22292b), side: (0xd2dfe2, 0x0f1517), ink: (0x162022, 0xe4ebed), key: 0x1b2527)
        case .olive: return Palette(ground: (0xe6e4d3, 0x1e1c13), raised: (0xf2f0e7, 0x29281e), side: (0xdcdac8, 0x16140b), ink: (0x201e12, 0xebeae0), key: 0x252317)
        }
    }

    /// the swatch in settings
    var swatch: Color {
        guard let p = palette else { return Color(white: 0.969) }
        return Color(red: Double((p.ground.0 >> 16) & 0xff) / 255, green: Double((p.ground.0 >> 8) & 0xff) / 255, blue: Double(p.ground.0 & 0xff) / 255)
    }
}
