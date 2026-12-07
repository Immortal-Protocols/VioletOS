// Violet Agent for macOS: pairs with the VioletOS phone by its QR code and
// runs the local voice server (VoiceAgent.swift), which hears the phone, talks,
// and has the apps asked for built and installed. See companion/mac/README.md.
import SwiftUI
import LocalAuthentication

/// Starts the agent when the app launches, whether or not a window appears
/// (macOS may not show one, for example while another copy is running).
final class AppDelegate: NSObject, NSApplicationDelegate {
    static let shared = HostModel()
    func applicationWillTerminate(_ notification: Notification) { AppDelegate.shared.stop() }

    func applicationDidFinishLaunching(_ notification: Notification) {
        AppDelegate.shared.start()
    }
}

@main
struct VioletAgentApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    var body: some Scene {
        Window("Violet Agent", id: "host") {
            HostWindow(host: AppDelegate.shared)
        }
        .defaultSize(width: 1060, height: 820)
        .windowResizability(.contentMinSize)
        Settings { HostPrivacySettings() }
    }
}

/// Only the primary phone may open directly. A shared Mac lands on its overview.
private struct HostWindow: View {
    @ObservedObject var host: HostModel
    @State private var selected: String?
    @State private var showHostOptions = false
    @State private var showHostLocalModels = false
    @State private var drafts: [String: String] = [:]

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                VioletTitleMark()
                Text("Violet").font(.title2.weight(.medium))
                Spacer()
                if selected != nil {
                    Button("Connected Phones") { selected = nil }
                }
                if selected == nil {
                    Button("Advanced Options…", systemImage: "slider.horizontal.3") { showHostOptions = true }
                        .sheet(isPresented: $showHostOptions) {
                            AgentModalPanel(title: "Advanced Options") {
                                VStack(alignment: .leading, spacing: 12) {
                                    if host.saved.phones.isEmpty {
                                        LabeledContent("Chariot", value: "No phone paired")
                                    }
                                    ForEach(host.saved.phones) { phone in
                                        if let model = host.tenants[phone.key] {
                                            ChariotStatusRow(model: model, title: host.saved.phones.count == 1
                                                             ? "Chariot" : "Chariot · " + phone.displayName)
                                        }
                                    }
                                }
                            }
                        }
                }
                Button("Pair Phone…", systemImage: "plus") { host.scanning = true }
                    .disabled(!host.pairingKeysAvailable)
            }
            .buttonStyle(TileWallButton())
            .padding(12)
            Divider()
            HStack(spacing: 0) {
                if host.saved.phones.count > 1 && selected != nil {
                    VStack(alignment: .leading, spacing: 12) {
                        Text("People").font(.headline).padding(.horizontal, 8)
                        ScrollView {
                            VStack(spacing: 6) {
                                ForEach(host.saved.phones) { phone in
                                    Button { selected = phone.key } label: {
                                        Label(phone.displayName, systemImage: phone.isPrimary == true ? "person.crop.circle.fill" : "person.crop.circle")
                                            .lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                                            .padding(9)
                                            .background(selected == phone.key ? TileWall.stone : TileWall.tile, in: TileWall.shape)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                        HostSidebarModelsButton(host: host) {
                            showHostLocalModels = true
                        }
                    }.padding(10).frame(width: 174)
                    Divider()
                }
                if let selected, let tenant = host.tenants[selected], let phone = tenant.phone {
                    PhoneProfile(host: host, model: tenant, phone: phone, draft: Binding(
                        get: { drafts[selected, default: ""] },
                        set: { drafts[selected] = $0 }
                    ))
                    .id(selected)
                } else {
                    VStack(alignment: .leading, spacing: 14) {
                        Text("Connected Phones").font(.largeTitle.weight(.medium))
                        if host.saved.phones.isEmpty {
                            Text("Pair a VioletOS phone to use it with this Mac.")
                                .foregroundStyle(.secondary)
                        }
                        if !host.pairingKeysAvailable { Text("The Mac couldn’t access its pairing keys.") }
                        ScrollView {
                            VStack(spacing: 8) {
                                ForEach(host.saved.phones) { phone in
                                    if let tenant = host.tenants[phone.key] {
                                        Button { selected = phone.key } label: {
                                            PhoneStatus(model: tenant, phone: phone, ui: tenant.shield.ui)
                                                .padding(14).background(TileWall.tile, in: TileWall.shape)
                                        }.buttonStyle(.plain)
                                    }
                                }
                            }
                        }
                        if let issue = host.issue { Text(issue).font(.callout) }
                        HostStatus(host: host, services: host.buildServices, builds: host.buildServices.builds,
                                   songs: LocomoPlugin.generationQueue)
                    }.padding(20).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                }
            }
        }
        .frame(minWidth: host.saved.phones.count > 1 ? 790 : 590, minHeight: 640)
        .background(TileWall.ground)
        .foregroundStyle(TileWall.ink)
        .environment(\.colorScheme, .light)
        .onAppear { openPrimaryChat() }
        .onChange(of: host.saved.phones.map(\.key)) { old, keys in
            for key in old where !keys.contains(key) { drafts.removeValue(forKey: key) }
            if let selected, !keys.contains(selected) { self.selected = nil }
            if old.isEmpty { openPrimaryChat() }
        }
        .sheet(isPresented: $host.scanning) { PairSheet().environmentObject(host) }
        .sheet(isPresented: $showHostLocalModels) {
            AgentModalPanel(title: "Local models", width: 560) {
                HostLocalModelsView(host: host)
            }
        }
    }

    private func openPrimaryChat() {
        guard host.saved.phones.count == 1, let phone = host.saved.phones.first,
              phone.isPrimary == true, !phone.discreet else { return }
        selected = phone.key
    }
}

private struct PhoneStatus: View {
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    @ObservedObject var ui: ShieldUI

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "iphone").font(.title)
            VStack(alignment: .leading, spacing: 3) {
                Text(phone.displayName).font(.headline)
                Text(model.online ? (model.directPath == nil ? "Online · Relay" : "Online · Direct") : "Offline")
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 3) {
                if let arch = model.phoneArch { Text(arch).font(.caption.monospaced()) }
                Text(activity)
            }
            Label(shieldSummary, systemImage: "shield").font(.caption)
        }.frame(maxWidth: .infinity)
    }

    private var activity: String {
        if model.locomoRunning { return "Generating song" }
        if model.buildingApp || model.activity == "building" { return "Building an app" }
        if ["speaking", "thinking", "hearing"].contains(model.activity) { return "Voice active" }
        return "Idle"
    }

    private var shieldSummary: String {
        if ui.snap.modelState == "off" { return "Shield off" }
        if ui.snap.shieldsSent > 0 { return "Warnings · \(ui.snap.shieldsSent)" }
        return ui.snap.linkUp ? "Protected" : "Shield waiting"
    }
}

private struct HostSidebarModelsButton: View {
    @ObservedObject var host: HostModel
    let openDetails: () -> Void

    private var summary: LocalModelsSummary { host.localModelsSummary }

    private var isBusy: Bool {
        host.importingInkling
            || host.hostDownloadingVoiceModels
            || host.hostLocomoInstalling
            || summary.downloadingCount > 0
            || summary.startingCount > 0
    }

    private var dotColor: Color {
        if summary.runningCount > 0 { return .green }
        if summary.loadedCount > 0 { return Color(red: 0.25, green: 0.56, blue: 0.34) }
        return TileWall.muted.opacity(0.5)
    }

    var body: some View {
        Button(action: openDetails) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    if isBusy {
                        ProgressView().controlSize(.mini).scaleEffect(0.75).frame(width: 8, height: 8)
                    } else {
                        Circle().fill(dotColor).frame(width: 7, height: 7)
                    }
                    Text("Local models")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(TileWall.ink)
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right")
                        .font(.caption2)
                        .foregroundStyle(TileWall.muted)
                }
                Text(summary.shortLabel)
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(TileWall.muted)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .padding(9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(TileWall.tile, in: TileWall.shape)
        }
        .buttonStyle(.plain)
        .help(summary.runningNamesSummary ?? summary.shortLabel)
    }
}

private struct HostStatus: View {
    @ObservedObject var host: HostModel
    @ObservedObject var services: HostBuildServices
    @ObservedObject var builds: HostJobQueue
    @ObservedObject var songs: HostJobQueue
    @State private var showLocalModels = false

    private var isBusy: Bool {
        let summary = host.localModelsSummary
        return host.importingInkling
            || host.hostDownloadingVoiceModels
            || host.hostLocomoInstalling
            || summary.downloadingCount > 0
            || summary.startingCount > 0
    }

    private var dotColor: Color {
        let summary = host.localModelsSummary
        if summary.runningCount > 0 { return .green }
        if summary.loadedCount > 0 { return Color(red: 0.25, green: 0.56, blue: 0.34) }
        if summary.startingCount > 0 || summary.downloadingCount > 0 { return TileWall.signal }
        return TileWall.muted.opacity(0.55)
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 3)) { _ in
            let summary = host.localModelsSummary
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    if isBusy {
                        ProgressView().controlSize(.mini)
                    } else {
                        Circle()
                            .fill(dotColor)
                            .frame(width: 7.5, height: 7.5)
                    }
                    Text(summary.shortLabel)
                        .font(.caption.weight(.medium))
                        .foregroundStyle(TileWall.ink)
                        .monospacedDigit()
                        .fixedSize()
                    if let names = summary.runningNamesSummary {
                        Text("·")
                            .font(.caption)
                            .foregroundStyle(TileWall.muted.opacity(0.55))
                        Text(names)
                            .font(.caption)
                            .foregroundStyle(TileWall.muted)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                    Spacer(minLength: 8)
                    Button("Details") { showLocalModels = true }
                        .buttonStyle(TileWallButton())
                        .controlSize(.small)
                }
                HStack(spacing: 14) {
                    Text("Workspace template · " + services.templateState)
                    Text("Queued builds · \(builds.queued)")
                    Text("Queued songs · \(songs.queued)")
                }
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(TileWall.tile, in: TileWall.shape)
        }
        .sheet(isPresented: $showLocalModels) {
            AgentModalPanel(title: "Local models", width: 560) {
                HostLocalModelsView(host: host)
            }
        }
    }
}

private struct PhoneProfile: View {
    @ObservedObject var host: HostModel
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    @Binding var draft: String
    @State private var inspected = false
    @State private var editName = false
    @State private var label = ""
    @State private var confirmUnpair = false
    @State private var authError: String?
    @State private var authentication: LAContext?
    @AppStorage("authenticatePhoneInspection") private var authenticate = false
    private var canView: Bool { !phone.discreet || inspected }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label(phone.displayName, systemImage: "iphone").font(.title3.weight(.medium))
                if canView {
                    Text(model.online ? (model.directPath == nil ? "Online · Relay" : "Online · Direct") : "Offline")
                        .font(.caption).foregroundStyle(.secondary)
                }
                if phone.isPrimary == true { Text("My phone").font(.caption).foregroundStyle(.secondary) }
                Spacer()
                if phone.discreet && inspected { Button("Hide phone", systemImage: "lock", action: lock) }
                Menu("Manage") {
                    Button("Rename…") { label = phone.displayName; editName = true }
                    if canView {
                        if phone.isPrimary == true {
                            Button("Make discreet on this Mac") {
                                model.updateProfile { $0.isPrimary = false; $0.discreetOnMac = true }
                                lock()
                            }
                        } else {
                            Button("Make this my phone on this Mac") { host.makePrimary(phone.key) }
                        }
                    }
                    Toggle("Allow publishing", isOn: Binding(get: { phone.allowPublishing != false }, set: { allowed in
                        model.updateProfile { $0.allowPublishing = allowed }
                    }))
                    Divider()
                    Button("Unpair…", role: .destructive) { confirmUnpair = true }
                }
            }
            .padding(.horizontal, 12)
            .padding(.top, 8)
            if canView {
                PhoneTabs(model: model, discreet: phone.discreet, draft: $draft)
                    .environmentObject(model)
                    .onAppear { model.start() }
            } else {
                PhoneStatus(model: model, phone: phone, ui: model.shield.ui)
                    .padding(14).background(TileWall.tile, in: TileWall.shape).padding(.horizontal, 12)
                ContentUnavailableView {
                    Label("Discreet on this Mac", systemImage: "lock")
                } description: {
                    Text("Inspect this phone to open its conversation, apps and screen.")
                    if let authError { Text(authError) }
                } actions: {
                    Button("Inspect Phone…", action: inspect)
                        .buttonStyle(TileWallButton(primary: true)).disabled(authentication != nil)
                }
            }
        }
        .alert("Rename phone", isPresented: $editName) {
            TextField("Name on this Mac", text: $label)
            Button("Save") { model.updateProfile { $0.label = label.trimmingCharacters(in: .whitespacesAndNewlines) } }
                .disabled(label.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            Button("Cancel", role: .cancel) {}
        }
        .confirmationDialog("Unpair " + phone.displayName + " from this Mac?", isPresented: $confirmUnpair) {
            Button("Unpair", role: .destructive) { model.unpair() }
            Button("Cancel", role: .cancel) {}
        }
        .onDisappear { lock() }
        .onChange(of: phone.discreet) { _, _ in lock() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didResignActiveNotification)) { _ in
            if inspected { lock() }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didMiniaturizeNotification)) { _ in lock() }
        .onChange(of: host.scanning) { _, presenting in if presenting { lock() } }
        .onChange(of: authenticate) { _, _ in lock() }
        .task(id: inspected) { @MainActor in
            guard inspected else { return }
            let clock = ContinuousClock()
            var lastInput = clock.now
            let monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .leftMouseDown, .rightMouseDown, .scrollWheel]) { event in
                lastInput = clock.now
                return event
            }
            defer { if let monitor { NSEvent.removeMonitor(monitor) } }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(5))
                guard !Task.isCancelled else { return }
                if lastInput.duration(to: clock.now) >= .seconds(300) { lock(); return }
            }
        }
    }

    private func inspect() {
        authError = nil
        guard authenticate else { inspected = true; return }
        let context = LAContext()
        authentication = context
        Task { @MainActor in
            do {
                let ok = try await context.evaluatePolicy(.deviceOwnerAuthentication,
                    localizedReason: "Inspect " + phone.displayName + " in Violet Agent.")
                if authentication === context { inspected = ok }
            } catch {
                if authentication === context { authError = error.localizedDescription }
            }
            if authentication === context { authentication = nil }
        }
    }

    private func lock() {
        authentication?.invalidate()
        authentication = nil
        authError = nil
        inspected = false
    }
}

private struct MissionBuildsView: View {
    @ObservedObject var model: AgentModel

    var body: some View {
        if model.missionBuilds.isEmpty, model.missionBuildError == nil {
            ContentUnavailableView("No builds", systemImage: "hammer",
                                   description: Text("Start a mission on your Violet phone."))
        } else {
            List {
                if let error = model.missionBuildError {
                    Label(error, systemImage: "exclamationmark.circle")
                        .foregroundStyle(.secondary)
                }
                ForEach(model.missionBuilds.reversed()) { job in
                    HStack(alignment: .top, spacing: 12) {
                        Image(systemName: job.stage == .installed ? "checkmark.circle.fill" : "square.stack.3d.up")
                            .foregroundStyle(job.stage == .installed ? Color.green : Color.accentColor)
                            .frame(width: 22)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(job.title).font(.headline)
                            Text(job.stage.label).foregroundStyle(.secondary)
                            if !job.detail.isEmpty { Text(job.detail).foregroundStyle(.secondary) }
                        }
                        Spacer()
                        if job.stage == .building || job.stage == .installing {
                            ProgressView().controlSize(.small).accessibilityLabel(job.stage.label)
                        } else if job.stage == .failed {
                            Button(job.artifact == nil ? "Retry Build" : "Retry Install") { model.retryMission(job) }
                        }
                    }
                    .padding(.vertical, 6)
                }
            }
        }
    }
}

private struct PhoneTabs: View {
    @ObservedObject var model: AgentModel
    let discreet: Bool
    @Binding var draft: String
    @State private var tab = Tab.agent
    private enum Tab { case agent, apps, builds, shield, locomo, add, settings }

    var body: some View {
        TabView(selection: $tab) {
            ContentView(discreet: discreet, typed: $draft)
                .tabItem { Label("Agent", systemImage: "waveform") }
                .tag(Tab.agent)
            PhoneAppsView(runner: model.macRunner) {
                tab = .agent
            }
                .tabItem { Label("Apps", systemImage: "square.grid.2x2") }
                .tag(Tab.apps)
            MissionBuildsView(model: model)
                .tabItem { Label("Builds", systemImage: "hammer") }
                .tag(Tab.builds)
            List { ShieldSection(shield: model.shield) }
                .tabItem { Label("Violet Shield", systemImage: "shield") }
                .tag(Tab.shield)
            if model.locomoApp != nil {
                LocomoView {
                    tab = .add
                    model.removeLocomo()
                }
                .tabItem { Label("Locomo Music", systemImage: "music.note") }
                .tag(Tab.locomo)
            }
            CompanionSettingsView()
                .tabItem { Label("Settings", systemImage: "gearshape") }
                .tag(Tab.settings)
            Form {
                Section("Local Plugins") {
                    Label("Locomo Music", systemImage: "music.note")
                    Text("Generate songs on this Mac and play them on your paired device.")
                        .foregroundStyle(.secondary)
                    if model.locomoApp == nil {
                        Button("Set Up Locomo Music") { model.setupLocomo() }
                            .buttonStyle(.borderedProminent)
                            .disabled(model.locomoInstalling)
                        if model.locomoInstalling { ProgressView().controlSize(.small) }
                        Text(model.locomoStatus).foregroundStyle(.secondary)
                    } else {
                        Button("Open Locomo Music Tab") { tab = .locomo }
                    }
                }
            }
            .formStyle(.grouped)
            .tabItem { Text("+").accessibilityLabel("Add Local Plugin") }
            .tag(Tab.add)
        }
            .onChange(of: model.locomoApp) { _, app in
                if app != nil && tab == .add { tab = .locomo }
            }
            .onDisappear { model.macRunner.stop() }
    }
}

struct LocomoView: View {
    @EnvironmentObject var model: AgentModel
    @StateObject private var usbSync = LocomoUsbSync()
    let remove: () -> Void

    var body: some View {
        Form {
            Section("Locomo Music") {
                Text(model.locomoStatus)
                Button("Enable One-Tap Generation…") { LocomoSetup.requestAccessibility() }
                Button("Remove Plugin", action: remove)
                    .disabled(model.locomoRunning)
            }
            Section("Sync over USB") {
                HStack {
                    if usbSync.devices.isEmpty {
                        Label("No Violet phone on USB", systemImage: "cable.connector.slash")
                            .foregroundStyle(.secondary)
                    } else if usbSync.devices.count == 1, let dev = usbSync.devices.first {
                        Label(dev.label, systemImage: "cable.connector")
                    } else {
                        Picker("Phone", selection: $usbSync.selectedDeviceID) {
                            ForEach(usbSync.devices) { dev in
                                Text(dev.label).tag(dev.id)
                            }
                        }
                    }
                    Spacer()
                    Button("Refresh") { usbSync.refreshDevices() }
                        .disabled(usbSync.syncing || usbSync.scanning)
                }
                HStack {
                    Button("Sync Favorites") { usbSync.startSync(all: false) }
                        .buttonStyle(.borderedProminent)
                        .disabled(usbSync.syncing || usbSync.devices.isEmpty)
                    Button("Sync All") { usbSync.startSync(all: true) }
                        .disabled(usbSync.syncing || usbSync.devices.isEmpty)
                    if usbSync.syncing {
                        Button("Stop") { usbSync.cancel() }
                    }
                }
                if usbSync.syncing {
                    if let fraction = usbSync.progress {
                        ProgressView(value: fraction)
                    } else {
                        ProgressView().controlSize(.small)
                    }
                }
                Text(usbSync.error ?? usbSync.status)
                    .font(.callout)
                    .foregroundStyle(usbSync.error == nil ? Color.secondary : Color.red)
            }
        }
        .formStyle(.grouped)
        .onAppear { usbSync.refreshDevices() }
    }
}

struct Pill: View {
    let ok: Bool
    let text: String
    var body: some View {
        HStack(spacing: 8) {
            Circle().fill(ok ? Color.green : Color.orange).frame(width: 9, height: 9)
            Text(text).font(.callout).lineLimit(2)
            Spacer(minLength: 0)
        }
    }
}

/// The agent's name ("Violet" until changed), saved on the Mac and shown on the phone.
struct NameField: View {
    @EnvironmentObject var model: AgentModel
    @State private var editing = false
    @State private var name = ""
    var body: some View {
        if editing {
            TextField("Name", text: $name)
                .textFieldStyle(.plain)
                .padding(.horizontal, 10)
                .frame(width: 140, height: 29)
                .background(TileWall.tile, in: RoundedRectangle(cornerRadius: 7))
                .onSubmit { model.rename(name); editing = false }
        } else {
            Button("Rename…") { name = model.agentName; editing = true }
                .buttonStyle(TileWallButton())
        }
    }
}

private struct ChatTypingBubble: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 24, paused: reduceMotion)) { timeline in
            HStack(spacing: 5) {
                ForEach(0..<3) { index in
                    let phase = timeline.date.timeIntervalSinceReferenceDate * 6 - Double(index) * 1.15
                    let lift = reduceMotion ? 0 : max(0, sin(phase))
                    Circle()
                        .fill(TileWall.muted.opacity(0.55 + lift * 0.35))
                        .frame(width: 6, height: 6)
                        .offset(y: -lift)
                }
            }
            .frame(height: 12)
            .padding(.horizontal, 14)
            .padding(.vertical, 11)
            .background(TileWall.tile, in: TileWall.shape)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Waiting for Bro’s reply")
    }
}

struct ContentView: View {
    @EnvironmentObject var model: AgentModel
    @ObservedObject private var accounts = CompanionAccounts.shared
    @State private var scrolledDown = false
    let discreet: Bool
    @Binding var typed: String
    @State private var revealed: UUID?
    @State private var editingDraft = false
    @State private var advancedOptions = false
    @State private var workspaceError = false
    @FocusState private var composerFocused: Bool

    private var githubConnected: Bool { accounts.github.username != nil }
    private var showGitHubSuggestion: Bool { !githubConnected && !model.githubSharingDismissed }

    var body: some View {
        VStack(alignment: .leading, spacing: TileWall.gap) {
            HStack(spacing: TileWall.gap) {
                VioletTitleMark()
                Text(model.agentName).font(.title2.weight(.medium))
                    .lineLimit(1)
                Spacer()
                NameField()
                Button("Advanced Options…", systemImage: "slider.horizontal.3") {
                    advancedOptions.toggle()
                }
                .buttonStyle(TileWallButton())
                .sheet(isPresented: $advancedOptions) {
                    AgentModalPanel(title: "Advanced Options") {
                        AdvancedAgentOptions().environmentObject(model)
                    }
                }
            }
            .padding(.horizontal, 5)
            .padding(.vertical, 3)

            if scrolledDown && (model.showingCodexBuildOffer || showGitHubSuggestion) {
                setupCards
            }
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: TileWall.gap) {
                        if model.hasMadeFirstApp {
                            if githubConnected {
                                VStack(alignment: .leading, spacing: 8) {
                                    Text("Do more with your apps")
                                        .font(.headline)
                                        .accessibilityAddTraits(.isHeader)
                                    GitHubSharingCard()
                                }
                            }
                        } else {
                            AgentSetupView { idea in
                                editingDraft = true
                                revealed = nil
                                typed = idea
                                composerFocused = true
                            }
                        }
                        ForEach(model.lines) { line in
                            HStack(spacing: 0) {
                                if line.user { Spacer(minLength: 30) }
                                VStack(alignment: .leading, spacing: 6) {
                                    if discreet {
                                        HStack {
                                            Text(line.user ? (model.phone?.displayName ?? "Phone") : model.agentName)
                                                .font(.caption).foregroundStyle(.secondary)
                                            Button(revealed == line.id ? "Hide" : "Reveal") {
                                                editingDraft = false
                                                composerFocused = false
                                                revealed = revealed == line.id ? nil : line.id
                                            }
                                            .accessibilityLabel(revealed == line.id ? "Hide message" : "Reveal message")
                                        }
                                    }
                                    if !discreet || revealed == line.id {
                                        Text(line.text)
                                            .font(.body).fixedSize(horizontal: false, vertical: true)
                                            .textSelection(.enabled)
                                        if let urlString = line.linkURL, let url = URL(string: urlString) {
                                            HStack(spacing: 8) {
                                                Image(systemName: "link")
                                                    .font(.caption)
                                                    .foregroundStyle(.secondary)
                                                Link(line.linkLabel ?? url.host ?? urlString, destination: url)
                                                    .font(.caption.weight(.medium))
                                                    .lineLimit(1)
                                                Spacer(minLength: 4)
                                                Button("Copy URL") {
                                                    NSPasteboard.general.clearContents()
                                                    NSPasteboard.general.setString(urlString, forType: .string)
                                                }
                                                .buttonStyle(.borderless)
                                                .font(.caption)
                                            }
                                            .padding(.horizontal, 10)
                                            .padding(.vertical, 6)
                                            .background(.black.opacity(0.05), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                        }
                                    }
                                }
                                .padding(.horizontal, 14)
                                .padding(.vertical, 11)
                                .background(line.user ? TileWall.stone : TileWall.tile, in: TileWall.shape)
                                if !line.user { Spacer(minLength: 30) }
                            }
                            .id(line.id)
                        }
                        if isWaitingForReply {
                            ChatTypingBubble()
                        }
                        if !discreet && !model.heard.isEmpty {
                            Text(model.heard).italic().foregroundStyle(TileWall.muted)
                                .frame(maxWidth: .infinity, alignment: .trailing)
                        }
                    }
                    .id("chat-bottom")
                }
                .onScrollGeometryChange(for: Bool.self) { geometry in
                    geometry.contentOffset.y + geometry.contentInsets.top > 1
                } action: { _, isScrolledDown in
                    scrolledDown = isScrolledDown
                }
                .onChange(of: model.lines.count) { _, _ in
                    proxy.scrollTo("chat-bottom", anchor: .bottom)
                }
                .onChange(of: isWaitingForReply) { _, waiting in
                    if waiting { proxy.scrollTo("chat-bottom", anchor: .bottom) }
                }
            }
            if let feedback = textTurnFeedback {
                HStack(spacing: 8) {
                    if !feedback.waiting {
                        Image(systemName: "exclamationmark.circle").accessibilityHidden(true)
                    }
                    Text(feedback.text)
                        .font(.callout)
                        .lineLimit(2)
                    Spacer(minLength: 0)
                }
                .foregroundStyle(.secondary)
                .padding(.horizontal, 13)
                .padding(.vertical, 3)
            }
            HStack(spacing: 9) {
                TileWallGlyph.waveform
                    .frame(width: 23, height: 23)
                if discreet && !editingDraft && !typed.isEmpty {
                    Text("Draft hidden").foregroundStyle(.secondary)
                    Spacer()
                    Button("Reveal draft") { editingDraft = true; revealed = nil; composerFocused = true }
                        .buttonStyle(TileWallButton())
                } else {
                    TextField(model.canCompose ? "Type to \(model.agentName)" : "Available when the models are running", text: $typed)
                        .textFieldStyle(.plain)
                        .disabled(!model.canCompose)
                        .focused($composerFocused)
                        .onSubmit(send)
                    Button(action: send) {
                        TileWallGlyph.send
                            .frame(width: 16, height: 16)
                    }
                    .accessibilityLabel("Send")
                    .buttonStyle(TileWallButton())
                    .disabled(typed.isEmpty || !model.canCompose)
                }
            }
            .padding(.horizontal, 13)
            .padding(.vertical, 10)
            .background(TileWall.tile, in: TileWall.shape)
            HStack {
                AgentModelStatusView()
                Spacer()
                if model.codexSignIn == .signedIn, let message = model.codexConnectionMessage {
                    Label(message, systemImage: "checkmark.circle")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                if model.workspaceFailed {
                    Button {
                        workspaceError.toggle()
                    } label: {
                        Label("Workspace error", systemImage: "exclamationmark.circle.fill")
                            .foregroundStyle(.red)
                    }
                    .buttonStyle(.borderless)
                    .sheet(isPresented: $workspaceError) {
                        AgentModalPanel(title: "App workspace") {
                            VStack(alignment: .leading, spacing: 10) {
                                Text(model.workspaceState).foregroundStyle(.secondary)
                                if model.workspaceCanRetry {
                                    HStack {
                                        Button("View log") { NSWorkspace.shared.open(model.setupLog("workspace-setup.log")) }
                                        Button("Retry setup") { workspaceError = false; model.retryWorkspace() }
                                            .buttonStyle(.borderedProminent)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, 5)
        }
        .padding(12)
        .background(TileWall.ground)
        .foregroundStyle(TileWall.ink)
        .tint(TileWall.ink)
        .environment(\.colorScheme, .light)
        .task { await accounts.refreshGitHub() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await accounts.refreshGitHub() }
        }
        .onChange(of: composerFocused) { _, focused in
            editingDraft = focused
            if focused { revealed = nil }
        }
        .onDisappear { revealed = nil; editingDraft = false }
    }

    private var setupCards: some View {
        TileWallRow() {
            if model.showingCodexBuildOffer {
                AgentSetupCard(title: "Build faster with ChatGPT",
                               detail: model.codexConnectionMessage ?? "Violet will use ChatGPT for the apps you build next.",
                               glyph: .codex,
                               dismissLabel: "Dismiss ChatGPT suggestion",
                               dismiss: model.dismissCodexBuildOffer) {
                    Button(model.codexSignIn == .inTerminal ? "Restart sign-in…" : "Sign in with ChatGPT…",
                           action: model.signInToCodex)
                        .buttonStyle(TileWallButton())
                        .disabled(model.codexSignIn == .checking && model.codexInstalled)
                }
            }
            if showGitHubSuggestion {
                GitHubSharingCard(dismiss: model.dismissGitHubSharing)
            }
        }
    }

    private var isWaitingForReply: Bool { textTurnFeedback?.waiting == true }

    private var textTurnFeedback: (text: String, waiting: Bool)? {
        switch model.textTurnStatus {
        case .idle: return nil
        case .connecting: return ("Connecting to Bro…", true)
        case .sending: return ("Sending message…", true)
        case .working(let detail):
            if model.buildingApp { return ("Building an app…", true) }
            let progress = detail.trimmingCharacters(in: .whitespacesAndNewlines)
            return (discreet || progress.isEmpty ? "Working on your message…" : progress, true)
        case .interrupted: return ("Chat disconnected before the reply arrived.", false)
        }
    }

    private func send() {
        let t = typed.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty, model.canCompose else { return }
        typed = ""
        model.userTurn(t)
    }
}

/// Pairing: this Mac shows a code for the phone's camera, or reads the phone's.
struct PairSheet: View {
    @EnvironmentObject var model: HostModel
    @State private var scan = false

    var body: some View {
        VStack(spacing: 12) {
            Picker("", selection: $scan) {
                Text("Show this Mac's code").tag(false)
                Text("Scan the phone's code").tag(true)
            }
            .pickerStyle(.segmented)
            .frame(width: 420)
            .padding(.top, 18)
            if scan {
                ScannerView(onCode: { s in
                    if let inv = Invitation(s), !inv.fromMac { model.pair(inv) } else { model.scanning = false }
                }, onCancel: { model.scanning = false })
            } else {
                CodeView().environmentObject(model)
            }
        }
        .onChange(of: scan) { _, now in if now { model.cancelCode() } }
        .onDisappear { model.cancelCode() }
    }
}

struct CodeView: View {
    @EnvironmentObject var model: HostModel

    var body: some View {
        VStack(spacing: 14) {
            Text("Scan this code with the phone").font(.title2.bold())
            Text("Open Agent on the phone and tap Scan the Mac's code. The code works once.").foregroundStyle(.secondary)
            if let code = model.showingCode, let png = qrPNG(code), let image = NSImage(data: png) {
                Image(nsImage: image).interpolation(.none).resizable().frame(width: 420, height: 420)
                    .padding(16).background(.white, in: RoundedRectangle(cornerRadius: 16))
            } else {
                ProgressView().frame(width: 420, height: 420)
            }
            Pill(ok: model.relayUp, text: model.relayUp ? "Waiting for the phone" : "Connecting to the relay…").frame(width: 300)
            Button("Cancel") { model.scanning = false }.keyboardShortcut(.cancelAction)
        }
        .padding(24)
        .onAppear { if model.showingCode == nil { model.showCode() } }
    }
}
