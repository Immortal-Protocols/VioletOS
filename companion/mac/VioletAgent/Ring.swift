// The agent's ring: the agent as dust on a circle, dense on the line and thinning away from it, each grain on its
// own slow orbit. A voice enters at the top and runs round both sides; thinking, a comet goes round.
// Ported from ring() in violet-site/src/osagent.js (the same seed and grains). On the Mac the grains are round, the
// ring breathes on two slow rhythms, and modes blend into each other over a few tenths of a second instead of
// switching, so nothing in it ever jumps.
import SwiftUI

final class RingEngine {
    enum Mode { case idle, listen, think, speak }

    private struct Grain { let a, o, s, v, ph, k, faint, rate: Double }

    var mode: Mode = .idle
    private var level = 0.0, eased = 0.0, spin = 0.0, acc = 0.0, t = 0.0
    /// how much of each mode is showing, each eased towards 0 or 1
    private var thinkMix = 0.0, idleMix = 1.0, spinRate = 0.2
    private var history = [Double](repeating: 0, count: 40)
    private var head = 0
    private var grains: [Grain] = []
    private var last: Date?

    init(points: Int = 90) {
        // mulberry32, seeded as the site seeds it
        var state = UInt32(truncatingIfNeeded: points * 7 + 3)
        func rnd() -> Double {
            state = state &+ 0x6d2b79f5
            var x = (state ^ (state >> 15)) &* (1 | state)
            x = (x &+ ((x ^ (x >> 7)) &* (61 | x))) ^ x
            return Double(x ^ (x >> 14)) / 4294967296
        }
        let tau = Double.pi * 2
        for _ in 0..<Int(Double(points) * 3.4) {
            let stray = rnd() < 0.2
            let o = stray ? (rnd() < 0.72 ? 1 : -0.7) * (0.07 + pow(rnd(), 2) * 0.3) : (rnd() + rnd() + rnd() - 1.5) * 0.085
            let a = rnd() * tau
            let s = 0.55 + pow(rnd(), 2) * 1.3
            let v = (0.35 + rnd() * 0.9) * (rnd() < 0.85 ? 1 : -0.5)
            let ph = rnd() * tau
            let k = 0.35 + rnd() * 0.9
            grains.append(Grain(a: a, o: o, s: s, v: v, ph: ph, k: k, faint: stray ? 0.55 : 1, rate: 0.7 + 0.9 * Double(abs(ph.truncatingRemainder(dividingBy: 1)))))
        }
    }

    /// How loud the voice is now, 0 to 1 (a real level, or a pulse that decays).
    func push(_ l: Double) { level = max(level, max(0, min(1, l))) }

    /// Steps by the time that has passed since the last frame.
    func step(to now: Date) {
        let dt = min(0.05, last.map { max(0, now.timeIntervalSince($0)) } ?? 1.0 / 60)
        guard dt > 0 || last == nil else { return }
        last = now
        t += dt
        eased += (level - eased) * (1 - exp(-dt * (level > eased ? 14 : 4.5)))
        level *= exp(-dt * 2.6)
        acc += dt
        while acc > 1.0 / 60 { history[head] = eased; head = (head + 1) % history.count; acc -= 1.0 / 60 }
        let blend = 1 - exp(-dt * 5)   // ≈ 0.4 s to change mode
        thinkMix += ((mode == .think ? 1 : 0) - thinkMix) * blend
        idleMix += ((mode == .idle ? 1 : 0) - idleMix) * blend
        let wantSpin = mode == .think ? 2.2 : mode == .idle ? 0.2 : 0.45 + eased * 1.2
        spinRate += (wantSpin - spinRate) * blend
        spin += dt * spinRate
    }

    private func past(_ u: Double) -> Double {
        let n = history.count
        let back = min(n - 1, max(0, Int((u * Double(n - 1)).rounded())))
        return history[(head - 1 - back + 2 * n) % n]
    }

    /// Draws in a square of `size` about `centre`. `grain` scales the dots: the site draws on a canvas at twice its
    /// size, so on the Mac they are drawn larger to weigh the same.
    func draw(_ g: inout GraphicsContext, centre: CGPoint, size: Double, colour: Color, alpha: Double = 1, grain: Double = 1.45) {
        let tau = Double.pi * 2
        // breathing: a slow rhythm and a quicker, smaller one, so it never reads as a metronome
        let breathe = 1 + 0.028 * sin(t * 0.82) + 0.011 * sin(t * 1.93 + 1.3)
        let R = size * 0.33 * (1 + 0.08 * eased) * breathe, px = max(1, size / 170 * grain), comet = t * 4.2
        for d in grains {
            let a = d.a + spin * d.v * 0.5, c = cos(a), s = sin(a)
            let from = abs(atan2(c, -s)) / Double.pi
            let L = past(from) * (1 - thinkMix)
            var near = 0.0
            if thinkMix > 0.001 {
                var dd = ((a - comet).truncatingRemainder(dividingBy: tau) + tau).truncatingRemainder(dividingBy: tau)
                if dd > Double.pi { dd = tau - dd }
                near = exp(-dd * dd * 1.6) * thinkMix
            }
            let breath = 0.02 * sin(t * 1.3 * d.rate + d.ph) + 0.008 * sin(t * 0.6 + d.ph * 2)
            let r = R * (1 + d.o * (1 + 2.4 * L * d.k + 0.5 * eased + 0.8 * near) + 0.18 * L + breath)
            // a voice moves the grains outward and brightens them; it barely grows them, so the ring stays fine
            let sz = min(px * 2.6, px * d.s * (0.85 + 0.28 * L + 0.45 * near) * (1 + 0.06 * sin(t * 1.1 * d.rate + d.ph)))
            let quiet = 0.8 + 0.2 * L - 0.08 * idleMix
            let base = quiet * (1 - thinkMix) + (0.45 + 0.55 * near / max(thinkMix, 0.001)) * thinkMix
            let shimmer = 0.94 + 0.06 * sin(t * 0.9 * d.rate + d.ph * 3)
            let op = alpha * min(1, base * shimmer * (d.faint < 1 ? 0.7 : 1) * (1 - min(0.45, abs(d.o) * 1.2)))
            g.fill(Path(ellipseIn: CGRect(x: centre.x + c * r - sz / 2, y: centre.y + s * r - sz / 2, width: sz, height: sz)),
                   with: .color(colour.opacity(op)))
        }
    }
}

/// The ring as a view. Give it an engine to share one ring between places (it then keeps its motion as it moves).
struct AgentRing: View {
    var mode: RingEngine.Mode = .idle
    /// each change is a pulse of voice that decays
    var pulse: Int = 0
    /// a real level, 0 to 1, when there is one
    var level: Double? = nil
    var colour: Color = Violet.ink
    var engine: RingEngine? = nil
    @State private var own = RingEngine()
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        let e = engine ?? own
        // at rest the ring only breathes: 30 frames a second is smooth for that and halves what it costs
        TimelineView(.animation(minimumInterval: mode == .idle ? 1.0 / 30 : nil, paused: still && mode == .idle)) { timeline in
            Canvas { g, size in
                e.mode = mode
                if let level { e.push(level) }
                e.step(to: timeline.date)
                e.draw(&g, centre: CGPoint(x: size.width / 2, y: size.height / 2),
                       size: min(size.width, size.height), colour: colour)
            }
        }
        // a typed or spoken word is a small pulse; a real voice level comes in through `level`
        .onChange(of: pulse) { _, _ in e.push(0.18 + Double.random(in: 0...0.12)) }
        .accessibilityHidden(true)
    }
}

/// The app's icon: the ring, black dust on a grey gradient tile.
/// `--app-icon DIR` writes it at 1024 px (icon_1024.png); the asset catalog's sizes are scaled from it.
enum RingIcon {
    /// writes agent-<size>.png for every size the asset catalog uses; small sizes get heavier grains to stay legible
    @MainActor static func write(to folder: URL) {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        for side in [16, 32, 64, 128, 256, 512, 1024] {
            let s = Double(side)
            let view = Canvas { g, size in
                // the macOS icon grid: an 824 tile in 1024, with its continuous corners
                let inset = s * 100 / 1024, tile = s - inset * 2
                let rect = CGRect(x: inset, y: inset, width: tile, height: tile)
                // a grey tile, light at the top and darker towards the bottom, as brushed aluminium in soft light
                g.fill(Path(roundedRect: rect, cornerRadius: tile * 0.225, style: .continuous),
                       with: .linearGradient(Gradient(stops: [
                           .init(color: Color(white: 0.95), location: 0),
                           .init(color: Color(white: 0.87), location: 0.5),
                           .init(color: Color(white: 0.72), location: 1),
                       ]), startPoint: CGPoint(x: s / 2, y: inset), endPoint: CGPoint(x: s / 2, y: s - inset)))
                let e = RingEngine(points: side <= 64 ? 70 : 150)
                e.step(to: Date(timeIntervalSinceReferenceDate: 0))
                e.draw(&g, centre: CGPoint(x: s / 2, y: s / 2), size: tile * 1.02, colour: .black,
                       grain: side <= 32 ? 4.2 : side <= 64 ? 3.2 : 2.3)
            }
            .frame(width: s, height: s)
            let r = ImageRenderer(content: view)
            r.scale = 1
            guard let image = r.cgImage else { continue }
            let rep = NSBitmapImageRep(cgImage: image)
            try? rep.representation(using: .png, properties: [:])?.write(to: folder.appendingPathComponent("agent-\(side).png"))
        }
    }
}
