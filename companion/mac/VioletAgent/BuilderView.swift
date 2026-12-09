// A builder: one build or task your agent runs, on a page of its own. Its ring (the comet while it runs), its name
// and time, every step it has taken as a pill, the one it is on, and the one thing to do next.
import SwiftUI

struct BuilderView: View {
    let builder: BuilderSummary
    var canOpenOnPhone: Bool = true
    var phoneName: String = "your phone"
    var openOnPhone: (() -> Void)? = nil
    var canSendToViolet: Bool = false
    var physicalVioletName: String? = nil
    var physicalVioletOnline: Bool = false
    var sendToViolet: ((@escaping (Bool, String) -> Void) -> Void)? = nil
    let stop: () -> Void
    let retry: () -> Void
    let share: () -> Void

    @State private var sendingToViolet = false
    @State private var sendNotice: String?

    private var build: BuildCardState { builder.build }
    private var running: Bool { build.status == .running || build.status == .queued }
    private var originLabel: String { builder.origin.displayLabel }
    @Environment(\.showPhone) private var showPhone

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .center, spacing: 18) {
                    AgentRing(mode: running ? .build : .idle)
                        .frame(width: 84, height: 84)
                        .opacity(running ? 1 : 0.55)
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 8) {
                            Caps(builder.stage, color: running ? Violet.live : Violet.inkSoft)
                            Text("· \(originLabel)")
                                .font(Violet.text(12).weight(.medium))
                                .foregroundStyle(Violet.inkSoft)
                        }
                        Text(build.title).font(Violet.display(36)).foregroundStyle(Violet.ink)
                        time
                    }
                }
                .padding(.bottom, 26)
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(build.steps.enumerated()), id: \.offset) { _, step in
                        StepPill(text: step, done: true).transition(.resolve)
                    }
                    if running {
                        StepPill(text: build.detail.isEmpty ? "Working" : build.detail, done: false).transition(.resolve)
                    }
                    if build.status == .done {
                        StepPill(text: builder.isOfflineCached
                                 ? "Installed on \(originLabel) (currently offline)"
                                 : "On \(originLabel), with its own tile on Home",
                                 done: true)
                    }
                }
                .animation(Violet.spring, value: build)
                if (build.status == .failed || build.status == .stopped), !build.detail.isEmpty {
                    Text(build.detail).font(Violet.text(14)).foregroundStyle(Violet.inkSoft).padding(.top, 14)
                }
                // the keys at the full 40 of the chat's keys: test it, share it to the store, send it to a friend
                HStack(spacing: 8) {
                    switch build.status {
                    case .done:
                        if build.installed, let openOnPhone {
                            Button(action: openOnPhone) {
                                Label(canOpenOnPhone ? "Open on \(originLabel)" : "\(originLabel) is offline", systemImage: "iphone")
                            }
                            .buttonStyle(Pill(kind: .dark, height: 40))
                            .disabled(!canOpenOnPhone)
                        } else {
                            Button(action: showPhone) { Label("Test it", systemImage: "iphone") }.buttonStyle(Pill(kind: .dark, height: 40))
                        }
                        if canSendToViolet, let sendToViolet {
                            let targetName = physicalVioletName ?? "Violet"
                            Button {
                                sendingToViolet = true
                                sendNotice = nil
                                sendToViolet { ok, msg in
                                    sendingToViolet = false
                                    sendNotice = ok ? "Sent to \(targetName)." : msg
                                }
                            } label: {
                                Label(sendingToViolet ? "Sending…" : (physicalVioletOnline ? "Send to Violet" : "\(targetName) is offline"),
                                      systemImage: "arrow.up.forward.app")
                            }
                            .buttonStyle(Pill(kind: .raised, height: 40))
                            .disabled(!physicalVioletOnline || sendingToViolet)
                            .help(physicalVioletOnline ? "Install \(build.title) on \(targetName)" : "Connect \(targetName) to send this app to it")
                        }
                        Button(action: share) { Label("Share to the store", systemImage: "bag") }.buttonStyle(Pill(kind: .raised, height: 40))
                        ShareWithFriend(build: build)
                    case .failed, .stopped:
                        if let label = build.retryLabel { Button(label.prefix(1).uppercased() + label.dropFirst(), action: retry).buttonStyle(Pill(kind: .dark, height: 40)) }
                    case .running, .queued:
                        Button(action: showPhone) { Label("Watch it on the phone", systemImage: "iphone") }.buttonStyle(Pill(kind: .dark, height: 40))
                        if build.canStop { Button("Stop", action: stop).buttonStyle(Pill(height: 40)) }
                    }
                }
                .padding(.top, 18)
                if let sendNotice {
                    Text(sendNotice)
                        .font(Violet.text(13))
                        .foregroundStyle(Violet.inkSoft)
                        .padding(.top, 10)
                }
            }
            .padding(.top, 64)
            .padding(.horizontal, textInset)
            .frame(maxWidth: Violet.column, alignment: .leading)
            .padding(.horizontal, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
    }

    @ViewBuilder private var time: some View {
        if running, let started = build.started {
            TimelineView(.periodic(from: .now, by: 1)) { t in
                Text(ThinkingLine.time(t.date.timeIntervalSince(started))).font(Violet.text(13).monospacedDigit()).foregroundStyle(Violet.inkFaint)
            }
        } else if let s = build.seconds {
            Text("Took " + ThinkingLine.time(s)).font(Violet.text(13).monospacedDigit()).foregroundStyle(Violet.inkFaint)
        }
    }
}

/// Your apps: everything your agent made or is making for your phone, as tiles; open one for its page.
struct AppsPage: View {
    let builders: [BuilderSummary]
    var emptyState: YourAppsCatalog.EmptyState = .nothingYet
    var isOfflineCached: Bool = false
    var canOpenOnPhone: Bool = true
    var phoneName: String = "your phone"
    var physicalVioletName: String? = nil
    var physicalVioletOnline: Bool = false
    let open: (String) -> Void
    var openApp: ((String) -> Void)? = nil
    var openBuilderApp: ((BuilderSummary) -> Void)? = nil
    var sendBuilderToViolet: ((BuilderSummary) -> Void)? = nil
    let missions: () -> Void
    @Environment(\.showPhone) private var showPhone

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Your apps").font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
                Text("Every app on your phone: the ones your agent made, and the ones Violet comes with. Open one your agent made to follow it, test it or share it to the store; any of them opens on the phone.")
                    .font(Violet.text(14.5)).foregroundStyle(Violet.inkSoft).lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8).padding(.bottom, 24)
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text("Made by your agent").font(Violet.text(12).weight(.medium)).foregroundStyle(Violet.inkSoft)
                    if isOfflineCached && !builders.isEmpty {
                        Text("· Showing last synced apps (\(phoneName) is offline)")
                            .font(Violet.text(12)).foregroundStyle(Violet.inkFaint)
                    }
                }
                .padding(.bottom, 10)
                if builders.isEmpty {
                    VStack(alignment: .leading, spacing: 12) {
                        switch emptyState {
                        case .syncing:
                            HStack(spacing: 8) {
                                ProgressView().controlSize(.small)
                                Text("Checking apps on \(phoneName)…")
                                    .font(Violet.text(14)).foregroundStyle(Violet.inkSoft)
                            }
                        case .unavailable:
                            Text("Connect \(phoneName) to see the apps installed on it.")
                                .font(Violet.text(14)).foregroundStyle(Violet.inkSoft)
                            Button("See the missions", action: missions).buttonStyle(Pill(kind: .dark, height: 34))
                        case .nothingYet, .none:
                            Text("Nothing yet. Ask your agent for an app, or take on a mission and earn points for it.")
                                .font(Violet.text(14)).foregroundStyle(Violet.inkSoft)
                            Button("See the missions", action: missions).buttonStyle(Pill(kind: .dark, height: 34))
                        }
                    }
                } else {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 196), spacing: 12)], alignment: .leading, spacing: 12) {
                        ForEach(builders) { b in
                            Button { open(b.id) } label: { AppCard(builder: b) }
                                .buttonStyle(CardPress())
                                .contextMenu {
                                    if b.build.installed, let pkg = b.build.appName {
                                        if let openBuilderApp {
                                            Button("Open on \(b.origin.displayLabel)") { openBuilderApp(b) }
                                                .disabled(!b.canOpen)
                                        } else if let openApp {
                                            Button("Open on \(phoneName)") { openApp(pkg) }
                                                .disabled(!canOpenOnPhone)
                                        }
                                        if b.origin.isEmulator, let sendBuilderToViolet, physicalVioletName != nil {
                                            Button("Send to Violet") { sendBuilderToViolet(b) }
                                                .disabled(!physicalVioletOnline)
                                        }
                                    }
                                }
                        }
                    }
                }
                Text("On your phone").font(Violet.text(12).weight(.medium)).foregroundStyle(Violet.inkSoft)
                    .padding(.top, 30).padding(.bottom, 12)
                // the phone's apps as its Home draws them: a tile each, the name at top left, the mark at bottom left
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 4), spacing: 6) {
                    ForEach(BuiltInApp.all) { app in
                        Button {
                            if canOpenOnPhone, let openApp {
                                openApp(app.packageName)
                            } else {
                                showPhone()
                            }
                        } label: { HomeTile(app: app) }
                            .buttonStyle(PressScale())
                            .help(canOpenOnPhone ? "Open \(app.name) on \(phoneName)" : "Open the phone to try \(app.name)")
                    }
                }
            }
            .padding(.top, 72)
            .padding(.bottom, 96)
            .padding(.horizontal, textInset)
            .frame(maxWidth: Violet.column, alignment: .leading)
            .padding(.horizontal, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
    }
}

/// One app as a card: its tile, as it stands on the phone's Home, its name and where it is.
private struct AppCard: View {
    let builder: BuilderSummary
    private var build: BuildCardState { builder.build }
    private var running: Bool { build.status == .running || build.status == .queued }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top) {
                ZStack {
                    RoundedRectangle(cornerRadius: 12, style: .continuous).fill(running ? Violet.fill : Violet.chosenTile)
                    if running {
                        AgentRing(mode: .build).frame(width: 30, height: 30)
                    } else {
                        Text(String(build.title.prefix(1))).font(Violet.display(24)).foregroundStyle(Violet.onChosenTile)
                    }
                }
                .frame(width: 48, height: 48)
                Spacer()
                BuilderGlyph(status: build.status)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(build.title).font(Violet.text(15)).foregroundStyle(Violet.ink).lineLimit(1)
                HStack(spacing: 4) {
                    Text(builder.origin.displayLabel)
                        .font(Violet.text(11.5).weight(.medium))
                        .foregroundStyle(Violet.inkSoft)
                    Text("·")
                        .font(Violet.text(11.5))
                        .foregroundStyle(Violet.inkFaint)
                    Text(running ? builder.stage : (builder.isOfflineCached ? "Offline cache" : builder.line))
                        .font(Violet.text(12))
                        .foregroundStyle(Violet.inkSoft)
                        .lineLimit(1)
                }
            }
        }
        // the same space at the top and the sides; at the foot a lane for a build's progress, the same on every card
        // so the grid's rows line up, with the bar in its middle and clear of the words above
        .padding([.top, .horizontal], 18)
        .padding(.bottom, 36)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .overlay(alignment: .bottom) {
            if running { BuildProgress(position: build.position).padding(.horizontal, 18).padding(.bottom, 16) }
        }
        .background(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Violet.raised))
        .contentShape(RoundedRectangle(cornerRadius: Violet.card, style: .continuous))
    }
}

/// A card that is a key: 0.98 when pressed, a touch lighter under the pointer.
struct CardPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { PressBody(configuration: configuration) }
    private struct PressBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .overlay(RoundedRectangle(cornerRadius: Violet.card, style: .continuous)
                    .fill(Look.current == .studio && hover ? Violet.hoverTint : .clear)
                    .animation(Violet.hover, value: hover))
                .overlay(RoundedRectangle(cornerRadius: Violet.card, style: .continuous)
                    .strokeBorder(Look.current == .studio ? .clear : Violet.line.opacity(hover ? 2 : 0), lineWidth: 1)
                    .animation(Violet.hover, value: hover))
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .onHover { hover = $0 }
        }
    }
}


/// The apps Violet comes with (apps/open), as they stand on the phone's Home.
struct BuiltInApp: Identifiable {
    let name: String
    let symbol: String
    var id: String { name }
    var packageName: String { name == "Browser" ? "ladybird" : name.lowercased() }

    static let all: [BuiltInApp] = [
        // (the agent is not a tile: it is the Ask the agent bar on Home)
        BuiltInApp(name: "Music", symbol: "music.note"),
        BuiltInApp(name: "Recorder", symbol: "waveform"), BuiltInApp(name: "Compass", symbol: "location.north.circle"),
        BuiltInApp(name: "Calculator", symbol: "plus.forwardslash.minus"), BuiltInApp(name: "Notes", symbol: "note.text"),
        BuiltInApp(name: "Maps", symbol: "map"), BuiltInApp(name: "Health", symbol: "heart"),
        BuiltInApp(name: "Chess", symbol: "checkerboard.rectangle"), BuiltInApp(name: "Arcade", symbol: "gamecontroller"),
        BuiltInApp(name: "Browser", symbol: "globe"), BuiltInApp(name: "Pixels", symbol: "square.grid.3x3"),
        BuiltInApp(name: "Store", symbol: "bag"), BuiltInApp(name: "Missions", symbol: "flag"),
        BuiltInApp(name: "Settings", symbol: "gearshape"),
    ]
}


/// One app as the phone's Home tile: its name at the top, its mark at the bottom, on a flat tile that darkens a
/// little under the pointer.
private struct HomeTile: View {
    let app: BuiltInApp
    @State private var hover = false
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(app.name).font(Violet.text(14)).foregroundStyle(Violet.ink).lineLimit(1)
            Spacer(minLength: 18)
            Image(systemName: app.symbol).font(.system(size: 20, weight: .light)).foregroundStyle(Violet.inkSoft)
        }
        .padding(16)
        .frame(maxWidth: .infinity, minHeight: 104, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).fill(Violet.raised))
        .overlay(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).fill(hover ? Violet.hoverTint : .clear)
            .animation(Violet.hover, value: hover))
        .contentShape(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous))
        .onHover { hover = $0 }
    }
}
