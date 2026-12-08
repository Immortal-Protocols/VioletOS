// The agent's ring: the agent as dust on a circle, dense on the line and thinning away from it, each grain on its
// own slow orbit. A voice enters at the top and runs round both sides; thinking, a comet goes round.
// Ported from ring() in violet-site/src/osagent.js (the same seed and grains). On the Mac the grains are round, the
// ring breathes on two slow rhythms, and modes blend into each other over a few tenths of a second instead of
// switching, so nothing in it ever jumps.
import SwiftUI

final class RingEngine {
    enum Mode { case idle, listen, think, speak }

    private struct Grain { let a, o, s, v, ph, k, faint, rate: Double }
    /// A grain of the ink: on the band (strand -1), or along one of the strands that reach out of it, as ink in
    /// water. `s` is how far along its strand (0 at the ring), `branch` which way it forks, `u` where across the band.
    private struct Ink { let a, u, s, branch, size, alpha, ph: Double; let strand: Int }

    var mode: Mode = .idle
    private var level = 0.0, eased = 0.0, spin = 0.0, acc = 0.0, t = 0.0
    /// how much of each mode is showing, each eased towards 0 or 1
    private var thinkMix = 0.0, idleMix = 1.0, spinRate = 0.2
    /// how much of the ink is showing: 0 at rest and speaking, 1 while it thinks or listens
    private var inkMix = 0.0, listenMix = 0.0
    /// where the ink's strands stand round the ring; they travel while it thinks
    private var inkTurn = 0.0
    private var ink: [Ink] = []
    /// strand k's length now, 0 to 1, eased
    private var reach = [Double](repeating: 0, count: 5)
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
        // the ink: a band of fine grains round the circle, thick and thin, and five strands that reach out of it
        for i in 0..<Int(Double(points) * 5) {
            let onStrand = i % 10 < 5
            let gauss = (rnd() + rnd() + rnd() + rnd() - 2) / 2       // about -1 to 1, most near 0
            ink.append(Ink(a: rnd() * tau, u: gauss, s: onStrand ? pow(rnd(), 0.45) : 0,
                           branch: onStrand ? (rnd() < 0.5 ? -1 : 1) * pow(rnd(), 1.6) : 0,
                           size: 0.35 + pow(rnd(), 3) * 1.1, alpha: 0.18 + rnd() * 0.5, ph: rnd() * tau,
                           strand: onStrand ? Int(rnd() * 5) % 5 : -1))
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
        listenMix += ((mode == .listen ? 1 : 0) - listenMix) * blend
        // the ink comes in a little slower than the modes change, and goes a little slower still: it gathers
        let wantInk = (mode == .think || mode == .listen) ? 1.0 : 0.0
        inkMix += (wantInk - inkMix) * (1 - exp(-dt * (wantInk > inkMix ? 2.2 : 1.6)))
        inkTurn += dt * (0.32 * thinkMix + (0.06 + 0.5 * eased) * listenMix)
        for k in reach.indices {
            // thinking: each strand grows and draws back on its own slow breath; listening: they reach with the voice
            let breath = 0.5 + 0.5 * sin(t * (0.42 + 0.11 * Double(k)) + Double(k) * 1.9)
            let want = inkMix * (thinkMix * (0.25 + 0.75 * breath) + listenMix * min(1, 0.18 + 0.35 * breath + 1.4 * eased))
            reach[k] += (want - reach[k]) * (1 - exp(-dt * (want > reach[k] ? 3.0 : 1.4)))
        }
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
                   with: .color(colour.opacity(op * (1 - inkMix))))
        }
        if inkMix > 0.004 { drawInk(&g, centre: centre, R: R, px: px, size: size, colour: colour, alpha: alpha) }
    }

    /// The ink: the circle drawn as one stroke of ink that swells and thins as it goes round, and strands that leave
    /// it, curl, taper and fork at their ends, with fine grains along them like ink lifting into water. It gathers
    /// when the ring starts thinking or listening and fades when it stops.
    private func drawInk(_ g: inout GraphicsContext, centre: CGPoint, R: Double, px: Double, size: Double, colour: Color, alpha: Double) {
        let tau = Double.pi * 2
        let ink = colour.opacity(alpha * inkMix)
        let roots = (0..<5).map { k in Double(k) * 1.31 + 0.4 * sin(t * 0.13 + Double(k)) + inkTurn * (k % 2 == 0 ? 1 : 0.7) }
        func near(_ a: Double, _ root: Double) -> Double {
            var d = (a - root).truncatingRemainder(dividingBy: tau)
            if d > Double.pi { d -= tau } else if d < -Double.pi { d += tau }
            return d
        }
        // how thick the stroke is at an angle, as a share of R: thin, swelling twice round, heavy where a strand leaves
        func thick(_ a: Double) -> Double {
            var w = 0.010 + 0.024 * pow(0.5 + 0.5 * sin(3 * a + t * 0.55), 2) + 0.018 * pow(0.5 + 0.5 * sin(7 * a - t * 0.8), 3)
            for (k, root) in roots.enumerated() {
                let d = near(a, root)
                w += 0.075 * reach[k] * exp(-d * d / 0.035)
            }
            return w * (0.35 + 0.65 * inkMix)
        }
        let lineMin = max(0.6, px * 0.35)
        func wobble(_ a: Double) -> Double {
            R * (1 + 0.012 * sin(2 * a + t * 0.35) + 0.008 * sin(5 * a + t * 0.9) + 0.004 * sin(11 * a - t * 1.3))
        }
        // The band: one filled shape between an outer and an inner edge that sit as far apart as the ink is thick,
        // so its edge is smooth (nothing overlaps); wider, fainter copies of it under it are the ink's soft halo.
        let n = size < 48 ? 90 : 220
        func band(_ spread: Double) -> Path {
            var outer: [CGPoint] = [], inner: [CGPoint] = []
            for i in 0...n {
                let a = Double(i) / Double(n) * tau
                let r = wobble(a), w = max(lineMin, R * thick(a)) * spread / 2
                outer.append(CGPoint(x: centre.x + cos(a) * (r + w), y: centre.y + sin(a) * (r + w)))
                inner.append(CGPoint(x: centre.x + cos(a) * (r - w), y: centre.y + sin(a) * (r - w)))
            }
            var p = Path()
            p.addLines(outer)
            p.addLines(inner.reversed())
            p.closeSubpath()
            return p
        }
        for (spread, op) in [(3.2, 0.05), (2.0, 0.12), (1.0, 0.8)] {
            g.fill(band(spread), with: .color(colour.opacity(alpha * inkMix * op)))
        }
        // The strands: each a filled shape that tapers from the band to a point, curling, with forks past halfway
        for k in 0..<5 where reach[k] > 0.02 {
            let side = k == 3 ? -0.5 : 1.0                         // one reaches in, the others out
            let len = R * 0.6 * reach[k] * (k == 3 ? 0.65 : 1)
            let curl = (k % 2 == 0 ? 1.0 : -1.0) * (0.35 + 0.2 * sin(t * 0.3 + Double(k)))
            let root = max(lineMin, R * thick(roots[k]))
            func point(_ s: Double, _ fork: Double) -> CGPoint {
                let a = roots[k] + curl * s * s * reach[k] + fork * 0.5 * pow(max(0, s - 0.3), 1.2) * reach[k]
                    + 0.025 * s * sin(t * 1.3 + Double(k) * 2 + s * 4)
                let r = wobble(roots[k]) + side * len * s
                return CGPoint(x: centre.x + cos(a) * r, y: centre.y + sin(a) * r)
            }
            // each strand forks its own way: how many, how wide and where they start differ from strand to strand
            let forks: [Double] = [[0, -1.1, 0.7, -0.4], [0, 0.9, -0.6], [0, -0.8, 1.2, 0.35, -0.3], [0, 0.6], [0, -1.0, 0.5, 1.4]][k]
            for (fi, fork) in forks.enumerated() {
                let from = fork == 0 ? 0.0 : 0.3 + 0.12 * Double(fi) + 0.05 * sin(t * 0.4 + Double(k + fi))
                let steps = 20
                var left: [CGPoint] = [], right: [CGPoint] = []
                for j in 0...steps {
                    let s = from + (1 - from) * Double(j) / Double(steps)
                    let p = point(s, fork), q = point(min(1, s + 0.02), fork)
                    var nx = -(q.y - p.y), ny = q.x - p.x
                    let l = max(0.0001, (nx * nx + ny * ny).squareRoot()); nx /= l; ny /= l
                    // half as wide as the band at the root, to a point at the end; a fork starts thinner
                    let hw = max(0.25, root * 0.55 * pow(1 - s, 1.3) * (fork == 0 ? 1 : 0.5))
                    left.append(CGPoint(x: p.x + nx * hw, y: p.y + ny * hw))
                    right.append(CGPoint(x: p.x - nx * hw, y: p.y - ny * hw))
                }
                var shape = Path()
                shape.addLines(left)
                shape.addLines(right.reversed())
                shape.closeSubpath()
                // a soft halo under the stroke, as ink spreads a little into water round where it is thick
                var halo = Path()
                let mid = left.indices.map { CGPoint(x: (left[$0].x + right[$0].x) / 2, y: (left[$0].y + right[$0].y) / 2) }
                halo.addLines(left.indices.map { i in CGPoint(x: mid[i].x + (left[i].x - mid[i].x) * 2.6, y: mid[i].y + (left[i].y - mid[i].y) * 2.6) })
                halo.addLines(right.indices.reversed().map { i in CGPoint(x: mid[i].x + (right[i].x - mid[i].x) * 2.6, y: mid[i].y + (right[i].y - mid[i].y) * 2.6) })
                halo.closeSubpath()
                g.fill(halo, with: .color(colour.opacity(alpha * inkMix * 0.08)))
                g.fill(shape, with: .color(colour.opacity(alpha * inkMix * (fork == 0 ? 0.78 : 0.5))))
            }
        }
        // smoke: fine grains lifting off the band and the strands
        let every = size < 48 ? 4 : size < 96 ? 2 : 1
        for (i, d) in self.ink.enumerated() where i % every == 0 {
            var x: Double, y: Double, op = d.alpha * 0.5
            if d.strand < 0 {
                let a = d.a + 0.02 * sin(t * 0.4 + d.ph)
                let r = R * (1 + thick(a) * d.u * 1.8 + 0.01 * sin(t * 0.7 + d.ph))
                x = cos(a) * r; y = sin(a) * r
                op *= 1 - abs(d.u) * 0.6
            } else {
                let k = d.strand
                let side = k == 3 ? -0.5 : 1.0
                let len = R * 0.6 * reach[k] * (k == 3 ? 0.65 : 1)
                let curl = (k % 2 == 0 ? 1.0 : -1.0) * (0.35 + 0.2 * sin(t * 0.3 + Double(k)))
                // past the strand's end the grains fan and drift: the ink fraying into smoke
                let fray = max(0, d.s - 0.55)
                let a = roots[k] + curl * d.s * d.s * reach[k] + d.branch * (0.5 + 1.2 * fray) * pow(d.s, 1.2) * reach[k]
                    + 0.04 * d.u + fray * 0.15 * sin(t * 0.9 + d.ph)
                let r = R + side * len * d.s * (1 + 0.35 * fray) + R * (0.02 + 0.08 * fray) * d.u
                x = cos(a) * r; y = sin(a) * r
                op *= (0.5 + 0.9 * d.s) * min(1, reach[k] * 2.5)
            }
            let sz = max(0.4, px * d.size * 0.55)
            g.fill(Path(ellipseIn: CGRect(x: centre.x + x - sz / 2, y: centre.y + y - sz / 2, width: sz, height: sz)),
                   with: .color(colour.opacity(alpha * op * inkMix)))
        }
        _ = ink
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

/// `--ring-frames DIR`: the ring stepped through its modes in simulated time, saved as frames to look at.
enum RingFrames {
    @MainActor static func write(to folder: URL) {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let e = RingEngine()
        var now = Date(timeIntervalSinceReferenceDate: 0)
        var n = 0
        // (seconds into the run, mode, voice level pushed each frame) and when to save a frame
        let script: [(Double, RingEngine.Mode, Double)] = [(1.5, .idle, 0), (4.5, .think, 0), (2.0, .idle, 0), (4.0, .listen, 0.0)]
        let saves: Set<Int> = [60, 110, 150, 200, 290, 330, 400, 470, 540, 600, 680, 720]
        var frame = 0
        for (seconds, mode, _) in script {
            e.mode = mode
            for _ in 0..<Int(seconds * 60) {
                frame += 1
                now = now.addingTimeInterval(1.0 / 60)
                // listening: a voice in bursts
                if mode == .listen, frame % 40 < 22 { e.push(0.45 + 0.4 * abs(sin(Double(frame) * 0.21))) }
                e.step(to: now)
                // VIOLET_RING_EVERY=N: every Nth frame instead of the chosen ones (for a moving preview)
                let every = Int(ProcessInfo.processInfo.environment["VIOLET_RING_EVERY"] ?? "") ?? 0
                if every > 0 ? frame % every == 0 : saves.contains(frame) {
                    let view = Canvas { g, size in
                        g.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
                        e.draw(&g, centre: CGPoint(x: size.width / 2, y: size.height / 2), size: size.width, colour: .black)
                    }
                    .frame(width: 360, height: 360)
                    let r = ImageRenderer(content: view)
                    r.scale = every > 0 ? 1 : 2
                    if let image = r.cgImage, let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) {
                        try? png.write(to: folder.appendingPathComponent(String(format: "f%04d-%@.png", n, "\(mode)")))
                        n += 1
                    }
                }
            }
        }
    }
}
