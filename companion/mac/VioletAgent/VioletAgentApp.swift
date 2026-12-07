// Violet Agent for macOS: pairs with the VioletOS phone by its QR code and
// runs the local voice server (VoiceAgent.swift), which hears the phone, talks,
// and has the apps asked for built and installed. See companion/mac/README.md.
// The window: the first run until a phone is paired (Onboarding.swift), then the hub (Hub.swift).
import SwiftUI
import LocalAuthentication

/// Starts the agent when the app launches, whether or not a window appears
/// (macOS may not show one, for example while another copy is running).
final class AppDelegate: NSObject, NSApplicationDelegate {
    static let shared = HostModel()
    func applicationWillTerminate(_ notification: Notification) { AppDelegate.shared.stop() }

    func applicationWillFinishLaunching(_ notification: Notification) {
        Violet.registerFonts()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        AppDelegate.shared.start()
        Snapshot.runIfAsked {
            if let screen = PreviewScreen.requested { AnyView(PreviewRoot(host: AppDelegate.shared, first: screen)) }
            else { AnyView(HostWindow(host: AppDelegate.shared)) }
        }
        Snapshot.openPreviewIfNeeded {
            PreviewRoot(host: AppDelegate.shared, first: PreviewScreen.requested ?? .agent)
        }
    }
}

@main
struct VioletAgentApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    var body: some Scene {
        Window("Violet Agent", id: "host") {
            Group {
                if let screen = PreviewScreen.requested {
                    PreviewRoot(host: AppDelegate.shared, first: screen)
                } else {
                    HostWindow(host: AppDelegate.shared)
                }
            }
            .preferredColorScheme(.dark)
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1180, height: 800)
        .windowResizability(.contentMinSize)
        Settings { HostPrivacySettings() }
    }
}

/// The first run until a phone is paired; then the hub. Only the primary phone opens directly.
struct HostWindow: View {
    @ObservedObject var host: HostModel
    @State private var selected: String?
    @State private var section = HubSection.agent
    @State private var drafts: [String: String] = [:]
    @State private var onboarding = false

    var body: some View {
        Group {
            if host.saved.phones.isEmpty || onboarding {
                OnboardingView(host: host) { withAnimation(Violet.easeSlow) { onboarding = false } }
                    .transition(.opacity)
            } else {
                HubView(host: host, selected: $selected, section: $section, drafts: $drafts)
                    .transition(.opacity)
            }
        }
        .frame(minWidth: 980, minHeight: 680)
        .background(Violet.ground)
        .foregroundStyle(Violet.ink)
        .tint(Violet.ink)
        .ignoresSafeArea()
        .onAppear { openPrimary() }
        .onChange(of: host.saved.phones.map(\.key)) { old, keys in
            for key in old where !keys.contains(key) { drafts.removeValue(forKey: key) }
            if let selected, !keys.contains(selected) { self.selected = nil }
            // The first phone paired here goes on to name its agent and choose its agents.
            if old.isEmpty && !keys.isEmpty { onboarding = true }
            openPrimary()
        }
        .onChange(of: host.scanning) { _, scanning in if scanning { section = .agent } }
    }

    private func openPrimary() {
        guard selected == nil else { return }
        let phones = host.saved.phones
        if phones.count > 1 { section = .phones }
        selected = (phones.first { $0.isPrimary == true && !$0.discreet } ?? phones.first)?.key
    }
}

/// One phone's sections. A discreet phone stays locked until inspected, and locks again when you look away.
struct PhoneProfile: View {
    @ObservedObject var host: HostModel
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    let section: HubSection
    @Binding var draft: String
    @State private var inspected = false
    @State private var authError: String?
    @State private var authentication: LAContext?
    @AppStorage("authenticatePhoneInspection") private var authenticate = false
    private var canView: Bool { !phone.discreet || inspected }

    var body: some View {
        Group {
            if canView {
                sectionView
                    .environmentObject(model)
                    .onAppear { model.start() }
            } else {
                locked
            }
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

    @ViewBuilder private var sectionView: some View {
        switch section {
        case .apps:
            PhoneAppsView(runner: model.macRunner) { }
                .onDisappear { model.macRunner.stop() }
        case .shield:
            SectionPage(title: "Shield.", lede: "Rules on the phone, and a model on this Mac that watches what apps send and receive. It warns you on the phone when something is off.") {
                Form { ShieldSection(shield: model.shield) }
                    .formStyle(.grouped)
                    .scrollContentBackground(.hidden)
            }
        case .music:
            LocomoView { model.removeLocomo() }
        case .settings:
            SectionPage(title: "Settings.", lede: "How \(model.agentName) speaks, the accounts it publishes with, and what runs on this Mac for \(phone.displayName).") {
                VStack(alignment: .leading, spacing: 0) {
                    PluginRow(model: model).padding(.horizontal, 20).padding(.top, 10)
                    CompanionSettingsView()
                        .scrollContentBackground(.hidden)
                }
            }
        default:
            LiveConversation(model: model, discreet: phone.discreet, draft: $draft)
        }
    }

    private var locked: some View {
        HStack(spacing: 48) {
            VStack(alignment: .leading, spacing: 18) {
                MonoLabel("\(phone.displayName) · discreet on this mac")
                Text("Locked.").violetDisplay(60)
                Text("Inspect this phone to open its conversation, apps and screen. It locks again when you look away.")
                    .font(Violet.sans(17))
                    .foregroundStyle(Violet.inkSoft)
                    .fixedSize(horizontal: false, vertical: true)
                if let authError { MonoLabel(authError, color: Violet.inkSoft) }
                Button("inspect phone", action: inspect)
                    .buttonStyle(VioletKey(kind: .ink))
                    .disabled(authentication != nil)
            }
            .frame(maxWidth: 420, alignment: .leading)
            HandsetDrawing(lit: model.online).frame(width: 220, height: 420)
        }
        .padding(56)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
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

/// Local plugins: Locomo Music, set up from here (it was the "+" tab).
private struct PluginRow: View {
    @ObservedObject var model: AgentModel
    var body: some View {
        ConnectionRow(name: "Locomo Music", what: "Make songs on this Mac and play them on your phone.",
                      state: model.locomoApp == nil ? model.locomoStatus.lowercased() : "set up · in the rail",
                      ready: model.locomoApp != nil) {
            if model.locomoApp == nil {
                if model.locomoInstalling { TurningLines(width: 48) }
                Button("set up") { model.setupLocomo() }
                    .buttonStyle(VioletKey(kind: .quiet, small: true))
                    .disabled(model.locomoInstalling)
            }
        }
    }
}

/// A section with a headline over a form or list from the older screens.
struct SectionPage<Content: View>: View {
    let title: String
    let lede: String
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                Text(title).violetDisplay(44)
                Text(lede)
                    .font(Violet.sans(16))
                    .foregroundStyle(Violet.inkSoft)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 620, alignment: .leading)
            }
            .padding(.horizontal, 44)
            .padding(.top, 40)
            .padding(.bottom, 12)
            content
                .padding(.horizontal, 24)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Violet.ground)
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
