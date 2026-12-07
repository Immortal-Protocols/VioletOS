// Violet's own look, the website's (violet-site/taste/violet-own): a lab bench at night. Nearly black, one warm
// white in three strengths, things drawn in fine lines, a mono voice for labels, one red mark for where you are.
// Every screen takes its values from here; TileWall and VioletPalette are mapped onto them.
import SwiftUI
import CoreText

enum Violet {
    // ground
    static let ground = Color(hex: 0x050505)
    static let ground2 = Color(hex: 0x0a0e12)
    /// a part filled at most 14%: the site's seen-through fill, as a solid over the ground
    static let fill = Color(hex: 0x111417)
    static let fill2 = Color(hex: 0x1a1d20)
    // ink
    static let ink = Color(hex: 0xf2f1ec)
    static let inkSoft = Color(hex: 0xa3a29b)
    static let inkFaint = Color(hex: 0x6c6b66)
    // lines: 1 px, square corners
    static let line = Color(hex: 0x242424)
    static let lineSeen = Color(hex: 0xf2f1ec).opacity(0.4)
    static let lineStrong = Color(hex: 0xf2f1ec).opacity(0.85)
    /// red: only the mark of where you are, and the one key that matters most
    static let accent = Color(hex: 0xb8291f)

    // motion: 140 to 180 ms on cubic-bezier(0.2, 0, 0, 1); nothing moves more than 4 px
    static let ease = Animation.timingCurve(0.2, 0, 0, 1, duration: 0.16)
    static let easeSlow = Animation.timingCurve(0.2, 0, 0, 1, duration: 0.18)
    static let press = Animation.timingCurve(0.2, 0, 0, 1, duration: 0.14)

    // type: Space Grotesk 300 for display, never above 400; Geist Mono 400 for labels and keys, lowercase
    static func display(_ size: CGFloat) -> Font { .custom("SpaceGrotesk-Light", size: size) }
    static func sans(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        .custom(weight == .light || weight == .thin || weight == .ultraLight ? "SpaceGrotesk-Light" : "SpaceGrotesk-Regular", size: size)
    }
    static func mono(_ size: CGFloat = 12) -> Font { .custom("Geist Mono", size: size) }

    /// Registers the bundled faces (both under the SIL Open Font License, see Fonts/) for this process.
    static func registerFonts() {
        for ext in ["ttf", "woff2"] {
            for url in Bundle.main.urls(forResourcesWithExtension: ext, subdirectory: nil) ?? [] {
                CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
            }
        }
    }
}

extension Color {
    init(hex: UInt32, opacity: Double = 1) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xff) / 255, green: Double((hex >> 8) & 0xff) / 255,
                  blue: Double(hex & 0xff) / 255, opacity: opacity)
    }
}

// MARK: text

/// A label: mono, lowercase, at rest in the faint ink.
struct MonoLabel: View {
    let text: String
    var color: Color = Violet.inkFaint
    var size: CGFloat = 11.5
    init(_ text: String, color: Color = Violet.inkFaint, size: CGFloat = 11.5) {
        self.text = text; self.color = color; self.size = size
    }
    var body: some View {
        Text(text.lowercased()).font(Violet.mono(size)).foregroundStyle(color).tracking(0)
    }
}

/// A headline set as the site sets it: Space Grotesk 300, line height equal to the size, tracking -0.045em.
/// Lines are given, not wrapped, so a headline is never broken short.
struct DisplayLines: View {
    let lines: [String]
    let size: CGFloat
    init(_ text: String, size: CGFloat) { lines = text.components(separatedBy: "\n"); self.size = size }
    var body: some View {
        VStack(alignment: .leading, spacing: -size * 0.26) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(line).violetDisplay(size).lineLimit(1).fixedSize()
            }
        }
        .accessibilityElement(children: .combine)
    }
}

extension View {
    /// A headline: Space Grotesk 300, tight.
    func violetDisplay(_ size: CGFloat) -> some View {
        font(Violet.display(size)).tracking(-size * 0.045).foregroundStyle(Violet.ink)
    }

    /// A box drawn with one line, square corners, nothing opaque behind it but the ground.
    func lineBox(_ color: Color = Violet.lineStrong, fill: Color = .clear, padding: EdgeInsets = EdgeInsets(top: 13, leading: 16, bottom: 14, trailing: 16)) -> some View {
        self.padding(padding)
            .background(fill)
            .overlay(Rectangle().strokeBorder(color, lineWidth: 1))
    }
}

// MARK: keys

/// A key is a pill. `.ink` is the one plain action (ink reversed), `.hot` the one that matters most (red),
/// `.quiet` a second action, `.line` a third. A key goes to 0.97 when pressed; hover lowers it to 0.88.
struct VioletKey: ButtonStyle {
    enum Kind { case hot, ink, quiet, line }
    var kind: Kind = .quiet
    var small = false

    func makeBody(configuration: Configuration) -> some View {
        KeyBody(configuration: configuration, kind: kind, small: small)
    }

    private struct KeyBody: View {
        let configuration: Configuration
        let kind: Kind
        let small: Bool
        @Environment(\.isEnabled) private var enabled
        @State private var hover = false

        var body: some View {
            configuration.label
                .font(Violet.mono(small ? 11.5 : 12.5))
                .textCase(.lowercase)
                .lineLimit(1)
                .padding(.horizontal, small ? 12 : 16)
                .frame(minHeight: small ? 26 : 32)
                .foregroundStyle(foreground)
                .background(Capsule().fill(fill))
                .overlay(Capsule().stroke(kind == .line ? Violet.lineSeen : .clear, lineWidth: 1).padding(0.5))
                .contentShape(Capsule())
                .opacity(enabled ? (hover ? 0.88 : 1) : 0.35)
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .animation(Violet.press, value: hover)
                .onHover { hover = $0 }
        }

        private var fill: Color {
            switch kind {
            case .hot: return Violet.accent
            case .ink: return Violet.ink
            case .quiet: return Color(hex: 0x212121)
            case .line: return .clear
            }
        }

        private var foreground: Color {
            switch kind {
            case .ink: return Violet.ground
            case .hot, .quiet: return Violet.ink
            case .line: return Violet.inkSoft
            }
        }
    }
}

/// A round key holding one icon (send, stop, close).
struct VioletIconKey: ButtonStyle {
    var filled = true
    var size: CGFloat = 30

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: size * 0.42, weight: .medium))
            .frame(width: size, height: size)
            .foregroundStyle(filled ? Violet.ground : Violet.inkSoft)
            .background(Circle().fill(filled ? Violet.ink : Color.clear))
            .overlay(Circle().stroke(filled ? Color.clear : Violet.lineSeen, lineWidth: 1).padding(0.5))
            .contentShape(Circle())
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(Violet.press, value: configuration.isPressed)
    }
}

// MARK: where you are

/// The site's ruler: level lines 1 px and 7 long at 40% between stages, 2 px and 14 long at a stage, and
/// yours three times as long, in red. Horizontal under a build, vertical at a window's edge.
struct StageRuler: View {
    let stages: [String]
    /// where you are, in stages; a fraction lies between two
    let position: Double
    var vertical = false
    var minorPerStage = 3
    var showNames = true
    var doneColor: Color = Violet.ink
    /// room at both ends for the first and last names, which sit centred on their stage
    var inset: CGFloat = 36
    /// the red mark, hidden when where you are is not on this ruler
    var markVisible = true

    var body: some View {
        if vertical { verticalBody } else { horizontalBody }
    }

    private var horizontalBody: some View {
        VStack(alignment: .leading, spacing: 8) {
            GeometryReader { geo in
                let w = geo.size.width
                let step = stages.count > 1 ? w / CGFloat(stages.count - 1) : w
                let minorStep = step / CGFloat(minorPerStage + 1)
                ZStack(alignment: .topLeading) {
                    ForEach(0..<ticks, id: \.self) { k in
                        let isStage = k % (minorPerStage + 1) == 0
                        Rectangle()
                            .fill(isStage ? Violet.ink : Violet.ink.opacity(0.4))
                            .frame(width: isStage ? 2 : 1, height: isStage ? 14 : 7)
                            .offset(x: CGFloat(k) * minorStep - (isStage ? 1 : 0.5), y: 14 - (isStage ? 14 : 7))
                    }
                    Rectangle()
                        .fill(Violet.accent)
                        .frame(width: 2, height: 42)
                        .offset(x: CGFloat(min(position, Double(stages.count - 1))) * step - 1, y: 14 - 42)
                        .opacity(markVisible ? 1 : 0)
                        .animation(Violet.easeSlow, value: position)
                }
            }
            .frame(height: 14)
            .padding(.top, 28)
            if showNames {
                GeometryReader { geo in
                    let step = stages.count > 1 ? geo.size.width / CGFloat(stages.count - 1) : 0
                    ForEach(Array(stages.enumerated()), id: \.offset) { i, name in
                        let here = Int(position.rounded()) == i
                        Text(name.lowercased())
                            .font(Violet.mono(10.5))
                            .foregroundStyle(here ? Violet.ink : (Double(i) < position ? Violet.inkSoft : Violet.inkFaint))
                            .fixedSize()
                            .position(x: CGFloat(i) * step, y: 7)
                    }
                }
                .frame(height: 15)
            }
        }
        .padding(.horizontal, inset)
    }

    private var ticks: Int { (stages.count - 1) * (minorPerStage + 1) + 1 }

    private var verticalBody: some View {
        GeometryReader { geo in
            let h = geo.size.height
            let step = stages.count > 1 ? h / CGFloat(stages.count - 1) : h
            let minorStep = step / CGFloat(minorPerStage + 1)
            ZStack(alignment: .topTrailing) {
                ForEach(0..<ticks, id: \.self) { k in
                    let isStage = k % (minorPerStage + 1) == 0
                    Rectangle()
                        .fill(isStage ? Violet.ink : Violet.ink.opacity(0.4))
                        .frame(width: isStage ? 14 : 7, height: isStage ? 2 : 1)
                        .offset(y: CGFloat(k) * minorStep - (isStage ? 1 : 0.5))
                }
                Rectangle()
                    .fill(Violet.accent)
                    .frame(width: 42, height: 2)
                    .offset(y: CGFloat(position) * step - 1)
                    .opacity(markVisible ? 1 : 0)
                    .animation(Violet.easeSlow, value: position)
                if showNames {
                    ForEach(Array(stages.enumerated()), id: \.offset) { i, name in
                        let here = Int(position.rounded()) == i
                        Text(name.lowercased())
                            .font(Violet.mono(11.5))
                            .foregroundStyle(here ? Violet.ink : Violet.inkFaint)
                            .fixedSize()
                            .offset(x: -54, y: CGFloat(i) * step - 8.5)
                            .animation(Violet.ease, value: here)
                    }
                }
            }
            .frame(width: geo.size.width, alignment: .trailing)
        }
    }
}

/// Lines turning by: the waiting mark. Level lines pass under a still red mark, slowly; still when motion is reduced.
struct TurningLines: View {
    var width: CGFloat = 120
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: reduceMotion)) { timeline in
            Canvas { context, size in
                let t = reduceMotion ? 0 : timeline.date.timeIntervalSinceReferenceDate
                let gap: CGFloat = 5.6
                let shift = CGFloat((t * 14).truncatingRemainder(dividingBy: Double(gap * 4)))
                var k = -8
                while CGFloat(k) * gap - shift < size.width + gap {
                    let x = CGFloat(k) * gap - shift
                    let isStage = ((k % 4) + 4) % 4 == 0
                    let centre = size.width / 2
                    let fade = max(0, 1 - abs(x - centre) / (size.width / 2))
                    let rect = CGRect(x: x, y: isStage ? 0 : size.height - 7, width: isStage ? 2 : 1, height: isStage ? 14 : 7)
                    context.fill(Path(rect), with: .color(Violet.ink.opacity((isStage ? 1 : 0.4) * Double(fade))))
                    k += 1
                }
                context.fill(Path(CGRect(x: size.width / 2 - 1, y: -7, width: 2, height: 21)), with: .color(Violet.accent))
            }
        }
        .frame(width: width, height: 14)
        .accessibilityHidden(true)
    }
}

// MARK: drawn things

/// The handset seen through, drawn only in fine white lines: its boards, chips, screws and battery show through it.
/// Turned a little (0.05 rad) and sheared as on the site. `lit` fills the screen faintly once a phone is paired.
struct HandsetDrawing: View {
    var lit = false
    var lineScale: CGFloat = 1

    var body: some View {
        Canvas { c, size in
            let w: CGFloat = 232, h: CGFloat = 508
            let scale = min(size.width / (w * 1.12), size.height / (h * 1.06))
            c.translateBy(x: size.width / 2, y: size.height / 2)
            c.scaleBy(x: scale, y: scale)
            c.rotate(by: .radians(0.05))
            c.concatenate(CGAffineTransform(a: 1, b: 0.02, c: -0.06, d: 1, tx: 0, ty: 0))
            let lw = lineScale / max(scale, 0.2)
            func stroke(_ p: Path, _ a: Double, _ width: CGFloat = 1) { c.stroke(p, with: .color(Violet.ink.opacity(a)), lineWidth: width * lw) }
            func fill(_ p: Path, _ a: Double) { c.fill(p, with: .color(Violet.ink.opacity(a))) }
            func rr(_ x: CGFloat, _ y: CGFloat, _ ww: CGFloat, _ hh: CGFloat, _ r: CGFloat) -> Path {
                Path(roundedRect: CGRect(x: x, y: y, width: ww, height: hh), cornerRadius: r, style: .continuous)
            }
            let body = rr(-w / 2, -h / 2, w, h, 34)
            c.fill(body, with: .color(Color(hex: 0x080a0c, opacity: 0.5)))
            stroke(body, 0.9, 1.4)
            stroke(rr(-w / 2 + 6, -h / 2 + 6, w - 12, h - 12, 29), 0.45)
            let screen = rr(-w / 2 + 12, -h / 2 + 12, w - 24, h - 24, 24)
            stroke(screen, 0.3)
            if lit { fill(screen, 0.06) }
            func part(_ x: CGFloat, _ y: CGFloat, _ ww: CGFloat, _ hh: CGFloat, _ f: Double = 0.07, _ a: Double = 0.7) {
                let r = Path(CGRect(x: x, y: y, width: ww, height: hh))
                fill(r, f); stroke(r, a)
            }
            func dots(_ x: CGFloat, _ y: CGFloat, _ nx: Int, _ ny: Int, _ s: CGFloat) {
                var p = Path()
                for i in 0..<nx { for j in 0..<ny { p.addRect(CGRect(x: x + CGFloat(i) * s, y: y + CGFloat(j) * s, width: 1.3, height: 1.3)) } }
                fill(p, 0.6)
            }
            part(-86, -224, 86, 70, 0.1); dots(-78, -216, 13, 10, 5.6)
            part(6, -224, 40, 52); dots(12, -218, 6, 8, 5)
            part(-86, -146, 60, 44); dots(-80, -140, 9, 6, 5.6)
            part(-20, -146, 44, 44, 0.12); dots(-14, -140, 6, 6, 5.6)
            for k in 0..<4 { part(74, -150 + CGFloat(k) * 24, 15, 17, 0.04, 0.6) }
            for (r, a) in [(24.0, 0.8), (15.0, 0.5), (7.0, 0.5)] {
                stroke(Path(ellipseIn: CGRect(x: 76 - r, y: -196 - r, width: r * 2, height: r * 2)), a)
            }
            part(-88, -86, 176, 250, 0.05, 0.55)
            var battery = Path()
            var x: CGFloat = -84
            while x < 86 { battery.move(to: CGPoint(x: x, y: -82)); battery.addLine(to: CGPoint(x: x, y: 160)); x += 4 }
            stroke(battery, 0.14)
            part(-88, 176, 78, 52, 0.08); part(4, 176, 84, 52, 0.05)
            stroke(Path(ellipseIn: CGRect(x: -66, y: 186, width: 32, height: 32)), 0.7)
            dots(14, 186, 9, 5, 5)
            for (sx, sy) in [(-100.0, -236.0), (100, -236), (-100, -96), (100, -96), (-100, 96), (100, 96), (-100, 238), (100, 238)] {
                stroke(Path(ellipseIn: CGRect(x: sx - 5.5, y: sy - 5.5, width: 11, height: 11)), 0.85)
                stroke(Path(ellipseIn: CGRect(x: sx - 2.4, y: sy - 2.4, width: 4.8, height: 4.8)), 0.85)
            }
            for k in 0..<6 { stroke(Path(CGRect(x: -96.5, y: -238.5 + CGFloat(k) * 80, width: 193, height: 76)), 0.22) }
        }
        .accessibilityHidden(true)
    }
}

/// A person's mark: five by five dots, the same left and right, made from their name (FNV-1a, as on the site's
/// leaderboard), in place of a photograph.
struct DotFace: View {
    let name: String
    var size: CGFloat = 28
    var plus = false

    var body: some View {
        Canvas { c, s in
            let cell = s.width / 5
            if plus {
                c.fill(Path(CGRect(x: cell * 2.4, y: cell * 1, width: cell * 0.2, height: cell * 3)), with: .color(Violet.inkSoft))
                c.fill(Path(CGRect(x: cell * 1, y: cell * 2.4, width: cell * 3, height: cell * 0.2)), with: .color(Violet.inkSoft))
                return
            }
            var h: UInt32 = 2166136261
            for u in name.unicodeScalars { h ^= UInt32(u.value & 0xffff); h = h &* 16777619 }
            var p = Path()
            for y in 0..<5 {
                for x in 0..<3 where (h >> UInt32(y * 3 + x)) & 1 == 1 || (x == 2 && y == 2) {
                    for xx in Set([x, 4 - x]) {
                        p.addEllipse(in: CGRect(x: (CGFloat(xx) + 0.16) * cell, y: (CGFloat(y) + 0.16) * cell, width: cell * 0.68, height: cell * 0.68))
                    }
                }
            }
            c.fill(p, with: .color(Violet.ink))
        }
        .frame(width: size * 0.62, height: size * 0.62)
        .frame(width: size, height: size)
        .background(Circle().fill(Violet.fill2))
        .accessibilityHidden(true)
    }
}

/// The frame-and-box mark: a part framed in one line, its name over the frame's top edge, and a small solid square
/// on the corner where a line leaves for its words.
struct FramedPart<Content: View>: View {
    let label: String
    var color: Color = Violet.lineStrong
    @ViewBuilder var content: Content

    var body: some View {
        content
            .overlay(Rectangle().strokeBorder(color, lineWidth: 1))
            .overlay(alignment: .topLeading) {
                MonoLabel(label, color: Violet.ink, size: 12)
                    .fixedSize()
                    .offset(y: -20)
            }
            .overlay(alignment: .topTrailing) {
                Rectangle().fill(Violet.ink).frame(width: 5, height: 5).offset(x: 2, y: -2)
            }
            .padding(.top, 20)
    }
}

/// Small helper for a 1 px rule.
struct Hairline: View {
    var vertical = false
    var color: Color = Violet.line
    var body: some View {
        Rectangle().fill(color).frame(width: vertical ? 1 : nil, height: vertical ? nil : 1)
    }
}
