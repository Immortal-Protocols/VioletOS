// A builder: one build or task your agent runs, on a page of its own. Its ring (the comet while it runs), its name
// and time, every step it has taken as a pill, the one it is on, and the one thing to do next.
import SwiftUI

struct BuilderView: View {
    let builder: BuilderSummary
    var canOpenOnPhone: Bool = true
    var phoneName: String = "your phone"
    var openOnPhone: (() -> Void)? = nil
    var studioWorkspace: URL? = nil
    var canSendToViolet: Bool = false
    var physicalVioletName: String? = nil
    var physicalVioletOnline: Bool = false
    var sendToViolet: ((@escaping (Bool, String) -> Void) -> Void)? = nil
    let stop: () -> Void
    let retry: () -> Void
    let share: () -> Void

    @State private var sendingToViolet = false
    @State private var sendNotice: String?
    @State private var showingStudio = false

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
                            .accessibilityIdentifier("builder.open_on_phone")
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
                            .accessibilityIdentifier("builder.send_to_violet")
                            .help(physicalVioletOnline ? "Install \(build.title) on \(targetName)" : "Connect \(targetName) to send this app to it")
                        }
                        Button(action: share) { Label("Share to the store", systemImage: "bag") }.buttonStyle(Pill(kind: .raised, height: 40))
                        ShareWithFriend(build: build)
                        if build.appName != nil {
                            Button { showingStudio = true } label: {
                                Label("Edit & Rebuild…", systemImage: "chevron.left.forwardslash.chevron.right")
                            }
                            .buttonStyle(Pill(kind: .raised, height: 40))
                            .accessibilityLabel("Edit & Rebuild")
                            .accessibilityIdentifier("builderEditRebuildButton")
                        }
                    case .failed, .stopped:
                        if let label = build.retryLabel { Button(label.prefix(1).uppercased() + label.dropFirst(), action: retry).buttonStyle(Pill(kind: .dark, height: 40)) }
                        if build.appName != nil {
                            Button { showingStudio = true } label: {
                                Label("Edit & Rebuild…", systemImage: "chevron.left.forwardslash.chevron.right")
                            }
                            .buttonStyle(Pill(kind: .raised, height: 40))
                            .accessibilityLabel("Edit & Rebuild")
                            .accessibilityIdentifier("builderEditRebuildButton")
                        }
                    case .running, .queued:
                        Button(action: showPhone) { Label("Watch it on the phone", systemImage: "iphone") }.buttonStyle(Pill(kind: .dark, height: 40))
                        if build.canStop { Button("Stop", action: stop).buttonStyle(Pill(height: 40)).accessibilityIdentifier("builder.stop") }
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
        .sheet(isPresented: $showingStudio) {
            AppStudioSheet(
                initialWorkspace: studioWorkspace,
                initialAppName: build.appName,
                startInNewAppMode: false,
                close: { showingStudio = false }
            )
        }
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
    var studioWorkspace: URL? = nil
    let missions: () -> Void
    @Environment(\.showPhone) private var showPhone
    @State private var showingStudio = false
    @State private var studioAppName: String?
    @State private var studioNewAppMode = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Your apps").font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
                Text("Every app on your phone: the ones your agent made, and the ones Violet comes with. Open one your agent made to follow it, test it or share it to the store; any of them opens on the phone.")
                    .font(Violet.text(14.5)).foregroundStyle(Violet.inkSoft).lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8).padding(.bottom, 16)
                HStack(spacing: 8) {
                    Button {
                        studioAppName = nil
                        studioNewAppMode = true
                        showingStudio = true
                    } label: {
                        Label("New App…", systemImage: "plus")
                    }
                    .buttonStyle(Pill(kind: .dark, height: 34))
                    .accessibilityLabel("New App")
                    .accessibilityIdentifier("appsPageNewAppButton")

                    Button {
                        studioAppName = nil
                        studioNewAppMode = false
                        showingStudio = true
                    } label: {
                        Label("App Studio…", systemImage: "hammer")
                    }
                    .buttonStyle(Pill(kind: .raised, height: 34))
                    .accessibilityLabel("App Studio")
                    .accessibilityIdentifier("appsPageAppStudioButton")
                }
                .padding(.bottom, 22)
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
                                        Button("Edit & Rebuild…") {
                                            studioAppName = pkg
                                            studioNewAppMode = false
                                            showingStudio = true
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
                            .accessibilityIdentifier("apps.builtin.\(app.packageName)")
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
        .sheet(isPresented: $showingStudio) {
            AppStudioSheet(
                initialWorkspace: studioWorkspace,
                initialAppName: studioAppName,
                startInNewAppMode: studioNewAppMode,
                close: { showingStudio = false }
            )
        }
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

/// Studio App Editor sheet: create a Rust app or edit an existing workspace app's `src/main.rs`,
/// build it with the hermetic toolchain via `tools/agent_build.py`, install it onto the running
/// emulator via `Emulator.shared.installApp(...)`, and open it directly on the emulator.
struct AppStudioSheet: View {
    let initialWorkspace: URL?
    let initialAppName: String?
    let startInNewAppMode: Bool
    let close: () -> Void

    @ObservedObject private var emulator = Emulator.shared
    @Environment(\.showPhone) private var showPhone

    @State private var workspaceURL: URL?
    @State private var preparingWorkspace = true
    @State private var apps: [StudioUserApp] = []
    @State private var selectedAppName: String = ""
    @State private var creatingNewApp = false
    @State private var newAppName = ""
    @State private var newAppTitle = ""
    @State private var sourceText = ""
    @State private var loadedSourceText = ""
    @State private var busy = false
    @State private var statusMessage: String?
    @State private var statusIsError = false
    @State private var installedOnEmulator = false

    private var helper: UserAppWorkspaceHelper { HermeticToolchain.shared.userAppStudio }
    private var selectedApp: StudioUserApp? { apps.first { $0.name == selectedAppName } }
    private var isDirty: Bool { sourceText != loadedSourceText }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center, spacing: 10) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("App Studio")
                        .font(Violet.display(22))
                        .foregroundStyle(Violet.ink)
                    Text(HermeticToolchain.shared.statusLine)
                        .font(Violet.text(11.5))
                        .foregroundStyle(Violet.inkSoft)
                }
                Spacer()
                if busy || preparingWorkspace {
                    ProgressView().controlSize(.small)
                }
                Button("Done", action: close)
                    .buttonStyle(Pill(kind: .dark, height: 30))
                    .keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("appStudioDoneButton")
            }

            if preparingWorkspace {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("Preparing Rust app workspace…")
                        .font(Violet.text(13))
                        .foregroundStyle(Violet.inkSoft)
                }
                .padding(.vertical, 12)
            } else {
                HStack(spacing: 10) {
                    if !apps.isEmpty {
                        Picker("App", selection: $selectedAppName) {
                            ForEach(apps) { app in
                                Text("\(app.title) (\(app.name))").tag(app.name)
                            }
                        }
                        .frame(maxWidth: 320)
                        .accessibilityLabel("Workspace App")
                        .accessibilityIdentifier("appStudioAppPicker")
                    } else {
                        Text("No Rust apps in workspace yet.")
                            .font(Violet.text(12.5))
                            .foregroundStyle(Violet.inkSoft)
                    }

                    Spacer()

                    Button(creatingNewApp ? "Cancel" : "New App…") {
                        creatingNewApp.toggle()
                    }
                    .buttonStyle(Pill(kind: .raised, height: 28))
                    .disabled(busy)
                    .accessibilityLabel(creatingNewApp ? "Cancel New App" : "New App")
                    .accessibilityIdentifier("appStudioToggleNewAppButton")
                }

                if creatingNewApp {
                    VStack(alignment: .leading, spacing: 8) {
                        Caps("NEW RUST APP")
                        HStack(spacing: 8) {
                            TextField("Folder name (e.g. counter)", text: $newAppName)
                                .textFieldStyle(.roundedBorder)
                                .frame(maxWidth: 210)
                                .accessibilityLabel("App Folder Name")
                                .accessibilityIdentifier("appStudioNewNameField")

                            TextField("Title (e.g. Counter)", text: $newAppTitle)
                                .textFieldStyle(.roundedBorder)
                                .frame(maxWidth: 220)
                                .accessibilityLabel("App Title")
                                .accessibilityIdentifier("appStudioNewTitleField")

                            Button("Create") { createNewApp() }
                                .buttonStyle(Pill(kind: .dark, height: 28))
                                .disabled(busy || newAppName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                                .accessibilityLabel("Create Rust App")
                                .accessibilityIdentifier("appStudioCreateButton")
                        }
                        Text("Lowercase a–z, 0–9, _ or - (up to 12 chars). Uses the Violet Stopwatch Rust template.")
                            .font(Violet.text(11))
                            .foregroundStyle(Violet.inkSoft)
                    }
                    .padding(12)
                    .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Violet.fill))
                }

                if let app = selectedApp {
                    HStack(spacing: 6) {
                        Text("\(app.name)/src/main.rs")
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(Violet.inkSoft)
                        if isDirty {
                            Text("· Edited")
                                .font(Violet.text(11).weight(.medium))
                                .foregroundStyle(Violet.live)
                        }
                        Spacer()
                    }

                    TextEditor(text: $sourceText)
                        .font(.system(size: 11.5, design: .monospaced))
                        .foregroundStyle(Violet.ink)
                        .scrollContentBackground(.hidden)
                        .padding(8)
                        .frame(height: 240)
                        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Violet.fill))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Violet.edge, lineWidth: 1))
                        .accessibilityLabel("App Source Editor")
                        .accessibilityIdentifier("appStudioSourceEditor")
                }
            }

            if let statusMessage {
                HStack(spacing: 8) {
                    Image(systemName: statusIsError ? "exclamationmark.circle.fill" : "checkmark.circle.fill")
                        .foregroundStyle(statusIsError ? Violet.problemInk : Violet.live)
                    Text(statusMessage)
                        .font(Violet.text(12.5))
                        .foregroundStyle(statusIsError ? Violet.problemInk : Violet.ink)
                        .lineLimit(3)
                    Spacer()
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(statusIsError ? Violet.problemTile : Violet.fill)
                )
                .accessibilityIdentifier("appStudioStatusBanner")
            }

            HStack(spacing: 8) {
                Button { buildAndInstall() } label: {
                    Label(busy ? "Building…" : "Build & Install on Emulator", systemImage: "hammer.fill")
                }
                .buttonStyle(Pill(kind: .dark, height: 34))
                .disabled(busy || preparingWorkspace || selectedApp == nil)
                .accessibilityLabel("Build & Install on Emulator")
                .accessibilityIdentifier("appStudioBuildInstallButton")

                Button("Save") { saveCurrentSource() }
                    .buttonStyle(Pill(kind: .plain, height: 34))
                    .disabled(busy || selectedApp == nil || !isDirty)
                    .accessibilityLabel("Save App Source")
                    .accessibilityIdentifier("appStudioSaveButton")

                Spacer()

                Button { openOnEmulator() } label: {
                    Label("Open on Emulator", systemImage: "iphone")
                }
                .buttonStyle(Pill(kind: .raised, height: 34))
                .disabled(busy || selectedApp == nil || !emulator.on)
                .accessibilityLabel("Open on Emulator")
                .accessibilityIdentifier("appStudioOpenButton")
            }
        }
        .padding(22)
        .frame(width: 660)
        .background(Violet.ground)
        .onAppear {
            creatingNewApp = startInNewAppMode
            loadWorkspace()
        }
        .onChange(of: selectedAppName) { _, _ in
            loadSelectedSource()
        }
    }

    private func loadWorkspace() {
        preparingWorkspace = true
        let preferred = initialWorkspace
            ?? AppDelegate.shared.emulatorTenant?.workspace
            ?? AppDelegate.shared.tenants.values.first?.workspace
        Task { @MainActor in
            let resolved: (ok: Bool, workspace: URL, output: String) = await Task.detached(priority: .userInitiated) {
                if let preferred, UserAppWorkspaceHelper.isWorkspace(preferred) {
                    return (true, preferred, "")
                }
                return HermeticToolchain.shared.userAppStudio.ensureStudioWorkspace()
            }.value
            preparingWorkspace = false
            workspaceURL = resolved.workspace
            guard resolved.ok else {
                statusMessage = "Could not prepare app workspace: \(resolved.output.split(separator: "\n").last.map(String.init) ?? "unknown error")"
                statusIsError = true
                return
            }
            reloadApps(selecting: initialAppName)
        }
    }

    private func reloadApps(selecting target: String? = nil) {
        guard let ws = workspaceURL else { return }
        let found = UserAppWorkspaceHelper.apps(in: ws)
        apps = found
        if let target, found.contains(where: { $0.name == target }) {
            selectedAppName = target
        } else if !found.contains(where: { $0.name == selectedAppName }) {
            selectedAppName = found.first?.name ?? ""
        }
        loadSelectedSource()
    }

    private func loadSelectedSource() {
        guard let app = selectedApp else {
            sourceText = ""
            loadedSourceText = ""
            return
        }
        do {
            let text = try helper.readMain(app)
            loadedSourceText = text
            sourceText = text
        } catch {
            loadedSourceText = ""
            sourceText = ""
            statusMessage = error.localizedDescription
            statusIsError = true
        }
    }

    private func saveCurrentSource() {
        guard let app = selectedApp else { return }
        do {
            try helper.writeMain(app, contents: sourceText)
            loadedSourceText = sourceText
            statusMessage = "Saved \(app.name)/src/main.rs."
            statusIsError = false
        } catch {
            statusMessage = error.localizedDescription
            statusIsError = true
        }
    }

    private func createNewApp() {
        guard let ws = workspaceURL else { return }
        let rawName = newAppName.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let rawTitle = newAppTitle.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let created = try helper.createApp(name: rawName, title: rawTitle, in: ws)
            creatingNewApp = false
            newAppName = ""
            newAppTitle = ""
            reloadApps(selecting: created.name)
            statusMessage = "Created \(created.title) (\(created.name)) from template."
            statusIsError = false
        } catch {
            statusMessage = error.localizedDescription
            statusIsError = true
        }
    }

    private func buildAndInstall() {
        guard let ws = workspaceURL, let app = selectedApp else { return }
        busy = true
        statusMessage = nil
        statusIsError = false
        let currentSource = sourceText
        Task { @MainActor in
            defer { busy = false }
            do {
                if currentSource != loadedSourceText {
                    try helper.writeMain(app, contents: currentSource)
                    loadedSourceText = currentSource
                }
                let result = await Task.detached(priority: .userInitiated) {
                    HermeticToolchain.shared.userAppStudio.build(name: app.name, in: ws)
                }.value
                let secs = String(format: "%.1fs", result.seconds)
                guard result.ok, let builtPath = result.path else {
                    statusMessage = "Build failed (\(secs)): \(result.tail)"
                    statusIsError = true
                    return
                }
                let binaryData = try Data(contentsOf: URL(fileURLWithPath: builtPath))
                if emulator.ramInspector.isAttached {
                    let res = try await emulator.installApp(
                        name: app.name,
                        title: app.title,
                        bundleData: nil,
                        binaryData: binaryData,
                        manifestText: nil,
                        launch: false
                    )
                    installedOnEmulator = true
                    statusMessage = "Built \(app.title) in \(secs) and installed on emulator (\(res.method))."
                    statusIsError = false
                } else {
                    installedOnEmulator = false
                    statusMessage = "Built \(app.title) in \(secs). Start the emulator to install it."
                    statusIsError = false
                }
            } catch {
                statusMessage = error.localizedDescription
                statusIsError = true
            }
        }
    }

    private func openOnEmulator() {
        guard let app = selectedApp else { return }
        busy = true
        statusMessage = nil
        statusIsError = false
        showPhone()
        Task { @MainActor in
            defer { busy = false }
            do {
                _ = try await emulator.launchApp(name: app.name)
                statusMessage = "Opened \(app.title) on emulator."
                statusIsError = false
            } catch {
                statusMessage = error.localizedDescription
                statusIsError = true
            }
        }
    }
}
