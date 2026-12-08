// Missions: what is open to build in Violet and who has built it, as the website's missions page has them
// (violet-site/src/content.js; the points are the site's proposal) and its leaderboard (GitHub's contributors,
// points = commits × 25). An app mission can go straight to your agent; any mission can be copied as a prompt.
import AppKit
import SwiftUI

struct Mission: Identifiable, Hashable {
    enum Kind: String, CaseIterable { case apps = "Apps", os = "OS", security = "Security" }
    let name: String
    let kind: Kind
    let points: Int
    let text: String
    let icon: String
    var done = false
    var id: String { name }

    static let repository = URL(string: "https://github.com/Immortal-Protocols/VioletOS")!

    var prompt: String {
        "Work on this Violet OS mission: \(name). \(text) The repository is \(Self.repository.absoluteString) . Read its README first, then give me a plan before you write code."
    }

    static let all: [Mission] = [
        Mission(name: "A camera app", kind: .apps, points: 450, text: "An app to take, keep and show pictures.", icon: "camera"),
        Mission(name: "A messages app", kind: .apps, points: 400, text: "Write and read messages, with everyone you write to in one list.", icon: "message"),
        Mission(name: "Whatever you want on it", kind: .apps, points: 300, text: "Your own idea. Open an issue, or just build it.", icon: "hammer"),
        Mission(name: "Offline maps", kind: .apps, points: 280, text: "Maps that are kept on the phone and work without a connection.", icon: "map"),
        Mission(name: "A podcast app", kind: .apps, points: 250, text: "Follow shows, download episodes and listen.", icon: "headphones"),
        Mission(name: "Phone Internet on the Moto G Play", kind: .os, points: 800, text: "The modem, so the phone goes online by itself, without a second phone.", icon: "antenna.radiowaves.left.and.right"),
        Mission(name: "All eight cores", kind: .os, points: 700, text: "The processor has eight cores. Violet should use every one of them.", icon: "cpu"),
        Mission(name: "Bluetooth on the Moto G Play", kind: .os, points: 650, text: "For headphones, keyboards and watches.", icon: "wave.3.right"),
        Mission(name: "Violet on more phones", kind: .os, points: 500, text: "Today it runs on one handset. Bring it to the one in your drawer.", icon: "iphone.gen3"),
        Mission(name: "Verified boot on the handset", kind: .security, points: 600, text: "So the phone starts only software that is signed, from the first instruction on.", icon: "checkmark.shield"),
        Mission(name: "Encrypted storage", kind: .security, points: 550, text: "Everything kept on the phone is encrypted, and opens only with your key.", icon: "lock"),
        Mission(name: "Rules for what an app may do", kind: .security, points: 450, text: "Clear rules for what each app may touch, checked by the system.", icon: "hand.raised"),
        // built already: the same four things, so the list reads as one checklist
        Mission(name: "Violet OS starts on the Moto G Play", kind: .os, points: 0, text: "seL4 and the system above it, on the real handset.", icon: "cpu", done: true),
        Mission(name: "An agent that builds apps", kind: .os, points: 0, text: "You say what you want; it writes it, builds it and installs it.", icon: "waveform", done: true),
        Mission(name: "The open app store", kind: .apps, points: 0, text: "Apps are public repositories; the store lists them within minutes.", icon: "square.grid.2x2", done: true),
        Mission(name: "Pairing with your Mac", kind: .os, points: 0, text: "One code to scan; from then on encrypted end to end.", icon: "qrcode", done: true),
        Mission(name: "Internet through the phone you have", kind: .os, points: 0, text: "Reverse tether: Violet goes online through your other phone.", icon: "personalhotspot", done: true),
        Mission(name: "Violet Shield", kind: .security, points: 0, text: "Rules on the phone, and a model on your Mac that watches what apps do.", icon: "shield", done: true),
        Mission(name: "Twelve apps on Home", kind: .apps, points: 0, text: "Music, maps, notes, a browser, a calculator and more.", icon: "square.grid.3x3", done: true),
    ]
}

/// The people who built it, in the order of their commits.
final class Leaderboard: ObservableObject {
    struct Person: Identifiable, Hashable {
        let name: String
        let commits: Int
        var points: Int { commits * 25 }
        var id: String { name }
        var url: URL? { URL(string: "https://github.com/" + name) }
    }

    static let shared = Leaderboard()
    /// as GitHub had them on 4 Dec 2026; they stand until the answer comes
    @Published private(set) var people: [Person] = [Person(name: "nskpaun", commits: 538), Person(name: "wonderdawg", commits: 9)]
    @Published private(set) var live = false
    private var asked: Date?

    func refresh() {
        if let asked, Date().timeIntervalSince(asked) < 600 { return }
        asked = Date()
        var request = URLRequest(url: URL(string: "https://api.github.com/repos/Immortal-Protocols/VioletOS/contributors?per_page=100")!)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.timeoutInterval = 10
        Task {
            guard let (data, response) = try? await URLSession.shared.data(for: request),
                  (response as? HTTPURLResponse)?.statusCode == 200,
                  let rows = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return }
            let found = rows.compactMap { row -> Person? in
                guard let login = row["login"] as? String, row["type"] as? String != "Bot" else { return nil }
                return Person(name: login, commits: row["contributions"] as? Int ?? 0)
            }
            if !found.isEmpty { await MainActor.run { self.people = found; self.live = true } }
        }
    }
}

/// Missions: what is open to build in Violet, and who has built it (the website's list and leaderboard). An app
/// mission goes straight to your agent; any mission can be copied as a prompt for Claude or Codex.
struct MissionsPage: View {
    let build: (Mission) -> Void
    @ObservedObject private var board = Leaderboard.shared
    @State private var kind: Mission.Kind?
    @State private var copied: String?

    private var open: [Mission] {
        Mission.all.filter { !$0.done && (kind == nil || $0.kind == kind) }.sorted { $0.points > $1.points }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Missions").font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
                Text("Build a part of Violet and earn points. Your agent can build an app mission for you; give the others to Claude or Codex with their prompt.")
                    .font(Violet.text(14.5)).foregroundStyle(Violet.inkSoft).lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8)
                HStack(spacing: 6) {
                    filter(nil, "All")
                    ForEach(Mission.Kind.allCases, id: \.self) { k in filter(k, k.rawValue) }
                    Spacer()
                    Text("\(open.reduce(0) { $0 + $1.points }.formatted()) pt to earn").font(Violet.text(12.5)).foregroundStyle(Violet.inkFaint)
                }
                .padding(.top, 22).padding(.bottom, 10)
                VStack(spacing: 0) {
                    ForEach(Array(open.enumerated()), id: \.element.id) { i, m in
                        if i > 0 { Rectangle().fill(Violet.line).frame(height: 1).padding(.leading, 56) }
                        row(m)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Violet.raised))
                .animation(Violet.spring, value: kind)
                Text("Leaders").font(Violet.text(14).weight(.medium)).foregroundStyle(Violet.ink).padding(.top, 30).padding(.bottom, 4)
                Text(board.live ? "From GitHub, now. Points are commits × 25." : "As GitHub had them on 4 December 2026. Points are commits × 25.")
                    .font(Violet.text(12.5)).foregroundStyle(Violet.inkFaint).padding(.bottom, 10)
                let top = max(board.people.first?.points ?? 1, 1)
                VStack(spacing: 10) {
                    ForEach(board.people.prefix(8)) { p in
                        HStack(spacing: 12) {
                            Text(p.name).font(Violet.text(14)).foregroundStyle(Violet.ink).frame(width: 150, alignment: .leading).lineLimit(1)
                            GeometryReader { g in
                                Violet.pill.fill(Violet.fill).overlay(alignment: .leading) {
                                    Violet.pill.fill(Violet.ink.opacity(0.6)).frame(width: max(6, g.size.width * Double(p.points) / Double(top)))
                                }
                            }
                            .frame(height: 6)
                            Text("\(p.points.formatted()) pt").font(Violet.text(13).monospacedDigit()).foregroundStyle(Violet.inkSoft)
                                .frame(width: 80, alignment: .trailing)
                        }
                    }
                }
                .padding(.bottom, 40)
            }
            .padding(.top, 72)
            .padding(.horizontal, textInset)
            .frame(maxWidth: Violet.column, alignment: .leading)
            .padding(.horizontal, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
        .onAppear { board.refresh() }
    }

    private func filter(_ k: Mission.Kind?, _ title: String) -> some View {
        Button(title) { withAnimation(Violet.spring) { kind = k } }
            .buttonStyle(Pill(kind: kind == k ? .dark : .plain))
    }

    private func row(_ m: Mission) -> some View {
        HStack(alignment: .center, spacing: 14) {
            Image(systemName: m.icon).font(.system(size: 14, weight: .light)).foregroundStyle(Violet.ink)
                .frame(width: 30, height: 30).background(Violet.round.fill(Violet.fill))
            VStack(alignment: .leading, spacing: 3) {
                Text(m.name).font(Violet.text(14.5)).foregroundStyle(Violet.ink).lineLimit(1)
                Text("\(m.kind.rawValue) · \(m.text)").font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft).lineLimit(1)
            }
            Spacer(minLength: 8)
            Text("\(m.points) pt").font(Violet.text(13).monospacedDigit()).foregroundStyle(Violet.ink).fixedSize()
            Button(copied == m.id ? "Copied" : "Copy prompt") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(m.prompt, forType: .string)
                withAnimation(Violet.spring) { copied = m.id }
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { if copied == m.id { withAnimation(Violet.spring) { copied = nil } } }
            }
            .buttonStyle(Pill())
            .fixedSize()
            if m.kind == .apps {
                Button("Build it") { build(m) }.buttonStyle(Pill(kind: .dark)).fixedSize()
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }
}
