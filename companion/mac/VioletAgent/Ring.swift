// The agent's ring: the agent as dust on a circle, many small squares, dense on the line and thinning away from it,
// each on its own slow orbit. A voice enters at the top and runs round both sides; thinking, a comet goes round.
// A faithful port of ring() in violet-site/src/osagent.js (the same seed, the same grains, the same motion), so the
// Mac shows what the phone and the site show.
import SwiftUI

final class RingEngine {
    enum Mode { case idle, listen, think, speak }

    private struct Grain { let a, o, s, v, ph, k, faint: Double }

    var mode: Mode = .idle
    private var level = 0.0, eased = 0.0, spin = 0.0, acc = 0.0, t = 0.0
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
            grains.append(Grain(a: a, o: o, s: s, v: v, ph: ph, k: k, faint: stray ? 0.55 : 1))
        }
    }

    /// How loud the voice is now, 0 to 1.
    func push(_ l: Double) { level = max(0, min(1, l)) }

    /// Steps by the time that has passed since the last frame.
    func step(to now: Date) {
        let dt = min(0.05, last.map { now.timeIntervalSince($0) } ?? 1.0 / 60)
        last = now
        t += dt
        eased += (level - eased) * (1 - exp(-dt * (level > eased ? 20 : 6)))
        acc += dt
        while acc > 1.0 / 60 { history[head] = eased; head = (head + 1) % history.count; acc -= 1.0 / 60 }
        spin += dt * (mode == .think ? 2.2 : mode == .idle ? 0.2 : 0.45 + eased * 1.2)
        level *= exp(-dt * 3)
    }

    private func past(_ u: Double) -> Double {
        let n = history.count
        let back = min(n - 1, max(0, Int((u * Double(n - 1)).rounded())))
        return history[(head - 1 - back + 2 * n) % n]
    }

    /// Draws in a square of `size` about `centre`.
    /// `grain` scales the squares: the site draws on a canvas at twice its size, so on the Mac they are drawn
    /// larger to weigh the same.
    func draw(_ g: inout GraphicsContext, centre: CGPoint, size: Double, colour: Color, alpha: Double = 1, grain: Double = 1.7) {
        let think = mode == .think, tau = Double.pi * 2
        let R = size * 0.33 * (1 + 0.08 * eased), px = max(0.9, size / 170 * grain), comet = t * 4.2
        for d in grains {
            let a = d.a + spin * d.v * 0.5, c = cos(a), s = sin(a)
            let from = abs(atan2(c, -s)) / Double.pi
            let L = think ? 0 : past(from)
            var near = 0.0
            if think {
                var dd = ((a - comet).truncatingRemainder(dividingBy: tau) + tau).truncatingRemainder(dividingBy: tau)
                if dd > Double.pi { dd = tau - dd }
                near = exp(-dd * dd * 1.6)
            }
            let breath = 0.014 * sin(t * 1.3 + d.ph)
            let r = R * (1 + d.o * (1 + 2.4 * L * d.k + 0.5 * eased + 0.8 * near) + 0.18 * L + breath)
            let sz = px * d.s * (0.8 + 0.9 * L + 0.7 * near)
            let base = think ? 0.3 + 0.7 * near : 0.55 + 0.45 * L + (mode == .idle ? -0.1 : 0)
            let op = alpha * min(1, base * d.faint * (1 - min(0.6, abs(d.o) * 1.6)))
            g.fill(Path(CGRect(x: centre.x + c * r - sz / 2, y: centre.y + s * r - sz / 2, width: sz, height: sz)),
                   with: .color(colour.opacity(op)))
        }
    }
}

/// The ring as a view. `mode` and `level` drive it; it keeps its own grains and time.
struct AgentRing: View {
    var mode: RingEngine.Mode = .idle
    /// a voice level, 0 to 1; each new value is a pulse that decays
    var pulse: Int = 0
    var colour: Color = Violet.ink
    @State private var engine = RingEngine()
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        TimelineView(.animation(paused: still && mode == .idle)) { timeline in
            Canvas { g, size in
                engine.mode = mode
                engine.step(to: timeline.date)
                engine.draw(&g, centre: CGPoint(x: size.width / 2, y: size.height / 2),
                            size: min(size.width, size.height), colour: colour)
            }
        }
        .onChange(of: pulse) { _, _ in engine.push(0.45 + Double.random(in: 0...0.35)) }
        .accessibilityHidden(true)
    }
}
