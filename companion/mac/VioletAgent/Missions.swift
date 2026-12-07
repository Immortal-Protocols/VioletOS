// Missions: what is open to build in Violet, and who has built it. The same list as the website's missions page
// (violet-site/src/content.js, MISSIONS and BUILD.done: the points are the site's proposal, nothing in the project
// sets them yet) and the same leaderboard (GitHub's contributors, points = commits × 25, as the site counts them).
// An app mission can go straight to the agent; every mission can be copied as a prompt for Claude or Codex.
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

struct MissionsView: View {
    /// hands an app mission to the agent
    let build: (Mission) -> Void
    var agentReady = true
    var leaderboardFirst = false

    @ObservedObject private var board = Leaderboard.shared
    @State private var showing = Showing.missions
    @State private var search = ""
    @State private var kinds = Set<Mission.Kind>()
    @State private var status = Status.open
    @State private var ranges = Set<PointRange>()
    @State private var sort = Sort.most
    @State private var copied: String?
    @FocusState private var searching: Bool

    enum Showing { case missions, leaderboard }
    enum Status: String, CaseIterable { case open, completed, all }
    enum PointRange: String, CaseIterable {
        case high = "500 and more", mid = "300 to 499", low = "under 300"
        func holds(_ p: Int) -> Bool {
            switch self { case .high: return p >= 500; case .mid: return p >= 300 && p < 500; case .low: return p < 300 }
        }
    }
    enum Sort: String, CaseIterable { case most = "most points", fewest = "fewest points", name, kind }

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            rail
                .frame(width: 208)
                .padding(.leading, 34)
                .padding(.trailing, 22)
            Hairline(vertical: true)
            Group {
                switch showing {
                case .missions: list
                case .leaderboard: leaderboard
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .background(Violet.ground)
        .onAppear {
            board.refresh()
            if leaderboardFirst { showing = .leaderboard }
        }
    }

    // MARK: rail

    private var rail: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 26) {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Missions.").violetDisplay(44)
                    Text("Point your AI at our open source repo and contribute an app, an OS improvement, or better security.")
                        .font(Violet.sans(14.5))
                        .foregroundStyle(Violet.inkSoft)
                        .lineSpacing(3)
                        .fixedSize(horizontal: false, vertical: true)
                    Link(destination: Mission.repository) { MonoLabel("the repository", color: Violet.ink) }
                }
                HStack(spacing: 6) {
                    chip("missions", on: showing == .missions) { showing = .missions }
                    chip("leaderboard", on: showing == .leaderboard) { showing = .leaderboard }
                }
                if showing == .missions {
                    filterGroup("kind") {
                        ForEach(Mission.Kind.allCases, id: \.self) { kind in
                            filterRow(kind.rawValue, count: count { $0.kind == kind && passes($0, skipKind: true) }, on: kinds.contains(kind)) {
                                if kinds.contains(kind) { kinds.remove(kind) } else { kinds.insert(kind) }
                            }
                        }
                    }
                    filterGroup("status") {
                        ForEach(Status.allCases, id: \.self) { s in
                            filterRow(s.rawValue, count: count { status(s, holds: $0) && passes($0, skipStatus: true) }, on: status == s) { status = s }
                        }
                    }
                    filterGroup("points") {
                        ForEach(PointRange.allCases, id: \.self) { r in
                            filterRow(r.rawValue, count: count { !$0.done && r.holds($0.points) && passes($0, skipPoints: true) }, on: ranges.contains(r)) {
                                if ranges.contains(r) { ranges.remove(r) } else { ranges.insert(r) }
                            }
                        }
                    }
                }
                if showing == .missions { filterGroup("leaders") {
                    ForEach(board.people.prefix(5)) { p in
                        HStack(spacing: 10) {
                            DotFace(name: p.name, size: 20)
                            Text(p.name).font(Violet.sans(13.5)).foregroundStyle(Violet.ink).lineLimit(1)
                            Spacer(minLength: 4)
                            points(p.points, size: 11.5)
                        }
                        .padding(.vertical, 3)
                    }
                    Button("the leaderboard") { withAnimation(Violet.ease) { showing = .leaderboard } }
                        .buttonStyle(VioletKey(kind: .line, small: true))
                        .padding(.top, 6)
                } }
            }
            .padding(.top, 34)
            .padding(.bottom, 30)
        }
        .scrollIndicators(.never)
    }

    private func chip(_ title: String, on: Bool, action: @escaping () -> Void) -> some View {
        Button(title) { withAnimation(Violet.ease) { action() } }
            .buttonStyle(ChipStyle(on: on))
    }

    private func filterGroup<C: View>(_ title: String, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            MonoLabel(title).padding(.bottom, 6)
            content()
        }
    }

    private func filterRow(_ title: String, count: Int, on: Bool, action: @escaping () -> Void) -> some View {
        Button {
            withAnimation(Violet.ease) { action() }
        } label: {
            HStack {
                Text(title).font(Violet.sans(14)).foregroundStyle(on ? Violet.ground : Violet.ink)
                Spacer()
                Text("\(count)").font(Violet.mono(11.5)).foregroundStyle(on ? Violet.ground.opacity(0.7) : Violet.inkFaint)
            }
            .padding(.horizontal, 10)
            .frame(height: 28)
            .background(on ? Violet.ink : Color.clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    // MARK: missions

    private var shown: [Mission] {
        let words = search.lowercased().split(separator: " ").map(String.init)
        let list = Mission.all.filter { m in
            passes(m) && words.allSatisfy { "\(m.name) \(m.text) \(m.kind.rawValue)".lowercased().contains($0) }
        }
        switch sort {
        case .most: return list.sorted { ($0.done ? 1 : 0, -$0.points) < ($1.done ? 1 : 0, -$1.points) }
        case .fewest: return list.sorted { ($0.done ? 1 : 0, $0.points) < ($1.done ? 1 : 0, $1.points) }
        case .name: return list.sorted { $0.name < $1.name }
        case .kind: return list.sorted { (Mission.Kind.allCases.firstIndex(of: $0.kind)!, -$0.points) < (Mission.Kind.allCases.firstIndex(of: $1.kind)!, -$1.points) }
        }
    }

    private func status(_ s: Status, holds m: Mission) -> Bool {
        switch s { case .open: return !m.done; case .completed: return m.done; case .all: return true }
    }

    private func passes(_ m: Mission, skipKind: Bool = false, skipStatus: Bool = false, skipPoints: Bool = false) -> Bool {
        if !skipStatus && !status(status, holds: m) { return false }
        if !skipKind && !kinds.isEmpty && !kinds.contains(m.kind) { return false }
        if !skipPoints && !ranges.isEmpty && (m.done || !ranges.contains { $0.holds(m.points) }) { return false }
        return true
    }

    private func count(_ test: (Mission) -> Bool) -> Int { Mission.all.filter(test).count }

    private var list: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 10) {
                HStack(spacing: 10) {
                    Image(systemName: "magnifyingglass").font(.system(size: 12)).foregroundStyle(Violet.inkFaint)
                    TextField("Search missions", text: $search)
                        .textFieldStyle(.plain)
                        .font(Violet.sans(15))
                        .focused($searching)
                        .onExitCommand { search = "" }
                    if !search.isEmpty {
                        Button { search = "" } label: { Image(systemName: "xmark") }
                            .buttonStyle(VioletIconKey(filled: false, size: 22))
                    }
                }
                .lineBox(searching ? Violet.lineStrong : Violet.lineSeen, padding: EdgeInsets(top: 9, leading: 14, bottom: 9, trailing: 8))
                Menu {
                    ForEach(Sort.allCases, id: \.self) { s in Button(s.rawValue) { sort = s } }
                } label: {
                    HStack(spacing: 6) {
                        MonoLabel("sort")
                        MonoLabel(sort.rawValue, color: Violet.ink)
                        Image(systemName: "chevron.down").font(.system(size: 9)).foregroundStyle(Violet.inkFaint)
                    }
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .fixedSize()
                .padding(.horizontal, 8)
                Button("") { searching = true }.keyboardShortcut("f", modifiers: .command).hidden().frame(width: 0)
            }
            .padding(.horizontal, 32)
            .padding(.top, 34)
            let open = shown.filter { !$0.done }
            HStack(spacing: 8) {
                MonoLabel(summary(open))
                Spacer()
                if !search.isEmpty || !kinds.isEmpty || !ranges.isEmpty || status != .open {
                    Button("clear") { search = ""; kinds = []; ranges = []; status = .open }
                        .buttonStyle(VioletKey(kind: .line, small: true))
                }
            }
            .frame(height: 26)
            .padding(.horizontal, 32)
            .padding(.top, 14)
            columnHeads
                .padding(.horizontal, 32)
                .padding(.top, 14)
                .padding(.bottom, 8)
            Hairline().padding(.horizontal, 32)
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(shown) { m in
                        MissionRow(mission: m, copied: copied == m.id, agentReady: agentReady,
                                   copy: { copy(m) }, build: { build(m) })
                        Hairline().padding(.horizontal, 32)
                    }
                    if shown.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("Nothing matches.").font(Violet.sans(18, .light)).foregroundStyle(Violet.ink)
                            MonoLabel("every word must be in the name, the sentence or the kind")
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(32)
                    }
                }
            }
            .scrollIndicators(.never)
        }
    }

    private func summary(_ open: [Mission]) -> String {
        let n = shown.count
        let pts = open.reduce(0) { $0 + $1.points }
        let missions = n == 1 ? "1 mission" : "\(n) missions"
        return pts > 0 ? "\(missions) · \(pts.formatted()) pt to earn" : missions
    }

    private var columnHeads: some View {
        HStack(spacing: 0) {
            MonoLabel("mission").frame(maxWidth: .infinity, alignment: .leading).padding(.leading, 44)
            MonoLabel("points").frame(width: 92, alignment: .leading)
            Color.clear.frame(width: 206, height: 1)
        }
    }

    private func copy(_ m: Mission) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(m.prompt, forType: .string)
        withAnimation(Violet.ease) { copied = m.id }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
            if copied == m.id { withAnimation(Violet.ease) { copied = nil } }
        }
    }

    // MARK: leaderboard

    private var leaderboard: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 10) {
                    Text("Top contributors.").violetDisplay(40)
                    Text("Everyone who builds a part of Violet earns points for it.")
                        .font(Violet.sans(17))
                        .foregroundStyle(Violet.inkSoft)
                    MonoLabel(board.live ? "from GitHub, now · points are commits × 25" : "as GitHub had them on 4 Dec 2026 · points are commits × 25")
                }
                .padding(.bottom, 26)
                let top = board.people.first?.points ?? 1
                ForEach(Array(board.people.enumerated()), id: \.element.id) { i, p in
                    LeaderRow(person: p, share: Double(p.points) / Double(max(top, 1)), first: i == 0)
                    Hairline()
                }
                HStack(spacing: 16) {
                    DotFace(name: "", size: 34, plus: true)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("you?").font(Violet.sans(19, .light)).foregroundStyle(Violet.ink)
                        Text("Take a mission and your name stands here.").font(Violet.sans(13.5)).foregroundStyle(Violet.inkSoft)
                    }
                    Spacer()
                    Button("be on it") { withAnimation(Violet.ease) { showing = .missions } }
                        .buttonStyle(VioletKey(kind: .hot))
                }
                .padding(.vertical, 18)
            }
            .padding(.horizontal, 36)
            .padding(.top, 34)
            .frame(maxWidth: 820, alignment: .leading)
        }
        .scrollIndicators(.never)
    }
}

private struct ChipStyle: ButtonStyle {
    let on: Bool
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(Violet.mono(11.5))
            .textCase(.lowercase)
            .padding(.horizontal, 11)
            .frame(height: 26)
            .foregroundStyle(on ? Violet.ground : Violet.ink)
            .background(Capsule().fill(on ? Violet.ink : Color(hex: 0x212121)))
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(Violet.press, value: configuration.isPressed)
    }
}

private func points(_ value: Int, size: CGFloat = 13) -> some View {
    HStack(alignment: .firstTextBaseline, spacing: 3) {
        Text(value.formatted()).font(Violet.mono(size)).foregroundStyle(Violet.ink).monospacedDigit()
        Text("pt").font(Violet.mono(size * 0.8)).foregroundStyle(Violet.inkSoft)
    }
}

private struct MissionRow: View {
    let mission: Mission
    let copied: Bool
    let agentReady: Bool
    let copy: () -> Void
    let build: () -> Void
    @State private var hover = false

    var body: some View {
        HStack(spacing: 0) {
            Image(systemName: mission.icon)
                .font(.system(size: 14, weight: .light))
                .foregroundStyle(mission.done ? Violet.inkSoft : Violet.ink)
                .frame(width: 30, height: 30)
                .overlay(Rectangle().strokeBorder(Violet.line, lineWidth: 1))
                .padding(.trailing, 14)
            VStack(alignment: .leading, spacing: 4) {
                Text(mission.name).font(Violet.sans(15.5)).foregroundStyle(mission.done ? Violet.inkSoft : Violet.ink)
                    .lineLimit(2).fixedSize(horizontal: false, vertical: true)
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    MonoLabel(mission.kind.rawValue, color: Violet.inkSoft, size: 10.5).fixedSize()
                    Text(mission.text).font(Violet.sans(13)).foregroundStyle(Violet.inkFaint).lineLimit(1)
                }
            }
            .padding(.trailing, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
            Group {
                if mission.done { MonoLabel("built") } else { points(mission.points, size: 15) }
            }
            .frame(width: 92, alignment: .leading)
            HStack(spacing: 6) {
                if !mission.done {
                    Button(copied ? "copied" : "copy prompt", action: copy)
                        .buttonStyle(VioletKey(kind: .line, small: true))
                        .fixedSize()
                    if mission.kind == .apps {
                        Button("build it", action: build)
                            .buttonStyle(VioletKey(kind: .ink, small: true))
                            .fixedSize()
                            .disabled(!agentReady)
                            .help("Hand this mission to your agent")
                    } else {
                        Link(destination: Mission.repository) {
                            Text("start").font(Violet.mono(11.5)).foregroundStyle(Violet.ink)
                                .padding(.horizontal, 12).frame(height: 26)
                                .background(Capsule().fill(Color(hex: 0x212121)))
                        }
                        .help("Open the repository")
                    }
                }
            }
            .frame(width: 206, alignment: .trailing)
        }
        .padding(.horizontal, 32)
        .padding(.vertical, 13)
        .background(hover ? Violet.fill : Color.clear)
        .onHover { hover = $0 }
        .animation(Violet.press, value: hover)
    }
}

private struct LeaderRow: View {
    let person: Leaderboard.Person
    let share: Double
    let first: Bool

    var body: some View {
        HStack(spacing: 16) {
            DotFace(name: person.name, size: first ? 46 : 34)
            VStack(alignment: .leading, spacing: 8) {
                if let url = person.url {
                    Link(destination: url) {
                        Text(person.name).font(Violet.sans(first ? 30 : 19, .light)).tracking(first ? -1.2 : -0.4).foregroundStyle(Violet.ink)
                    }
                } else {
                    Text(person.name).font(Violet.sans(first ? 30 : 19, .light)).foregroundStyle(Violet.ink)
                }
                GeometryReader { geo in
                    Rectangle().fill(first ? Violet.ink : Violet.ink.opacity(0.4))
                        .frame(width: max(2, geo.size.width * share), height: first ? 2 : 1)
                }
                .frame(height: 2)
            }
            HStack(spacing: 18) {
                MonoLabel(person.commits == 1 ? "1 commit" : "\(person.commits.formatted()) commits")
                points(person.points, size: first ? 17 : 14)
            }
            .frame(width: 230, alignment: .trailing)
        }
        .padding(.vertical, first ? 22 : 15)
    }
}
