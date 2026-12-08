// The window: the agent of your phone, and one pill at the top that says which phone and how it is, and opens
// pairing. Nothing else for now.
import AppKit
import SwiftUI

struct AgentWindow: View {
    @ObservedObject var host: HostModel
    @State private var drafts: [String: String] = [:]
    @State private var pairing = false
    @AppStorage("appearance") private var appearance: Appearance = .system

    /// your phone: the primary one, else the first paired
    private var phone: PairedPhone? {
        host.saved.phones.first { $0.isPrimary == true } ?? host.saved.phones.first
    }

    var body: some View {
        Group {
            if let phone, let model = host.tenants[phone.key] {
                LiveConversation(model: model, discreet: phone.discreet, draft: Binding(
                    get: { drafts[phone.key, default: ""] },
                    set: { drafts[phone.key] = $0 }), pair: { pairing = true })
                    .id(phone.key)
                    .onAppear { model.start() }
            } else {
                // no phone's agent: ChatGPT answers from this Mac
                MacConversation(chat: .shared, pair: { if host.pairingKeysAvailable { pairing = true } })
            }
        }
        .frame(minWidth: 760, minHeight: 560)
        .ignoresSafeArea()
        .preferredColorScheme(appearance.scheme)
        .sheet(isPresented: $pairing) { PairSheet(host: host, close: { pairing = false }) }
        .onChange(of: host.saved.phones.count) { old, now in if now > old { pairing = false } }
    }

    private static let noChats = ChatStore(preview: [])

    static var unpaired: ConversationState {
        var s = ConversationState()
        s.phoneName = ""
        s.canCompose = false
        s.composeHint = AppDelegate.shared.pairingKeysAvailable
            ? "Pair your Violet phone, and your agent starts here."
            : "This Mac can’t open its pairing keys. Unlock the login Keychain, then open Violet again."
        return s
    }
}

/// A pill of glass: Liquid Glass where the system has it, a raised pill before it.
struct GlassPill: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        GlassPillBody(configuration: configuration)
    }
    private struct GlassPillBody: View {
        let configuration: Configuration
        var body: some View {
            let label = configuration.label
                .font(Violet.text(13))
                .foregroundStyle(Violet.ink)
                .lineLimit(1)
                .padding(.horizontal, 14)
                .frame(height: 30)
                .contentShape(Capsule())
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(Violet.press, value: configuration.isPressed)
            if #available(macOS 26.0, *) {
                label.background(Capsule().fill(Violet.raised.opacity(0.55)))
                    .glassEffect(.regular.interactive(), in: Capsule())
            } else {
                label.background(Capsule().fill(Violet.raised))
            }
        }
    }
}

/// A row in a menu: a fill fades in under the pointer.
struct MenuRow: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { MenuRowBody(configuration: configuration) }
    private struct MenuRowBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(hover || configuration.isPressed ? Violet.fill : .clear)
                    .animation(Violet.hover, value: hover))
                .onHover { hover = $0 }
        }
    }
}

/// Light, dark, or as the Mac is.
struct AppearanceKey: View {
    @Binding var appearance: Appearance
    var body: some View {
        Button {
            withAnimation(Violet.spring) { appearance = appearance.next }
        } label: {
            Image(systemName: appearance.symbol)
                .contentTransition(.symbolEffect(.replace))
                .frame(width: 16)
        }
        .buttonStyle(GlassPill())
        .help("Appearance: \(appearance.name)")
        .accessibilityLabel("Appearance: \(appearance.name)")
    }
}

/// Your phone, on the Violet phone tab: how it is connected, what runs for it, pairing.
struct PhoneDetails: View {
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    let pair: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            row("Connection", model.online ? (model.directPath == nil ? "Through the relay" : "Direct") : "Offline")
            if let arch = model.phoneArch { row("System", arch) }
            row("On this Mac", model.localModelsSummary.shortLabel)
            row("ChatGPT", model.codexSignIn == .signedIn ? "Signed in" : "Not signed in")
            HStack(spacing: 6) {
                if model.codexSignIn != .signedIn {
                    Button("Sign in to ChatGPT", action: model.signInToCodex).buttonStyle(Pill())
                }
                Button("Pair another phone", action: pair).buttonStyle(Pill())
            }
            .padding(.top, 4)
        }
        .padding(18)
        .frame(maxWidth: 440, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Violet.raised))
        .padding(.top, 10)
    }

    private func row(_ name: String, _ value: String) -> some View {
        HStack { Text(name).foregroundStyle(Violet.inkSoft); Spacer(); Text(value) }.font(Violet.text(13.5))
    }
}

/// Pairing: the Mac shows a code, the phone scans it. If the relay can't be reached, it says so.
struct PairSheet: View {
    @ObservedObject var host: HostModel
    let close: () -> Void
    @State private var shownAt = Date()
    @State private var now = Date()
    private let tick = Timer.publish(every: 1, on: .main, in: .common).autoconnect()
    var preview: Bool = false

    private var relayDown: Bool { !preview && !host.relayUp && now.timeIntervalSince(shownAt) > 12 }

    var body: some View {
        VStack(spacing: 18) {
            Text("Scan this with your phone").font(Violet.display(26)).foregroundStyle(Violet.ink)
            ZStack {
                RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Color.white)
                if let code = host.showingCode ?? (preview ? "violet-agent:preview" : nil),
                   let png = qrPNG(code), let image = NSImage(data: png) {
                    Image(nsImage: image).interpolation(.none).resizable().padding(18)
                        .opacity(relayDown ? 0.15 : 1)
                        .transition(.resolve)
                } else {
                    AgentRing(mode: .load, colour: .black).frame(width: 40, height: 40)
                }
            }
            .frame(width: 236, height: 236)
            .animation(Violet.resolve, value: host.showingCode)
            Text(relayDown ? "This Mac can’t reach the relay. Check the internet connection; the phone and the Mac don’t need the same Wi-Fi."
                           : "On the phone, open Agent and tap Scan the Mac’s code. The code works once.")
                .font(Violet.text(13.5))
                .foregroundStyle(relayDown ? Violet.ink : Violet.inkSoft)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: 300)
            HStack(spacing: 6) {
                if relayDown { Button("Try again", action: retry).buttonStyle(Pill(kind: .dark)) }
                Button("Cancel", action: close).buttonStyle(Pill()).keyboardShortcut(.cancelAction)
            }
        }
        .padding(30)
        .frame(width: 400)
        .background(Violet.ground)
        .onAppear { if !preview { shownAt = Date(); if host.showingCode == nil { host.showCode() } } }
        .onDisappear { if !preview { host.cancelCode() } }
        .onReceive(tick) { now = $0 }
    }

    private func retry() {
        host.cancelCode()
        shownAt = Date()
        now = Date()
        host.showCode()
    }
}

/// Pairing, on the Violet phone page when there is no phone yet: the code, one line saying which two keys to press
/// on the phone (in the words the phone shows, apps/open/agent), and the emulator as the other way.
struct PairingGuide: View {
    @ObservedObject var host: HostModel
    @ObservedObject var emulator: Emulator
    var preview = false
    let showPhone: () -> Void
    /// opens a new chat with this prompt sent, so the agent walks you through pairing
    var askAgent: ((String) -> Void)? = nil
    /// the emulator is already paired as your phone
    var emulatorPaired = false
    @State private var shownAt = Date()
    @State private var now = Date()
    private let tick = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    private var code: String? { host.showingCode ?? (preview ? "violet-agent:preview" : nil) }
    private var relayDown: Bool { !testing && !preview && !host.relayUp && now.timeIntervalSince(shownAt) > 12 }
    /// a test build that can't read the pairing keys shows a test code; `--test-code` shows it anywhere
    private var testing: Bool {
        (!host.pairingKeysAvailable && !preview) || CommandLine.arguments.contains("--test-code")
    }

    enum Path: String, CaseIterable { case phone = "Your phone", emulator = "The emulator" }
    @State private var path: Path = .phone

    var body: some View {
        VStack(spacing: 0) {
            Text("Pair your Violet phone").font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
            Text(path == .phone ? "Scan this code with your phone. You do it once." : "The same Violet, as an emulator on this Mac.")
                .font(Violet.text(15)).foregroundStyle(Violet.inkSoft).padding(.top, 8)
            // one way at a time: your phone, or the emulator
            HStack(spacing: 2) {
                ForEach(Path.allCases, id: \.self) { p in
                    Button { path = p } label: {
                        Text(p.rawValue).font(Violet.text(13)).foregroundStyle(path == p ? Violet.ink : Violet.inkSoft)
                            .padding(.horizontal, 14).frame(height: 28)
                            .background { if path == p { Violet.pill.fill(Violet.chosen) } }
                            .contentShape(Violet.pill)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(3)
            .background(Violet.pill.fill(Violet.fill))
            .padding(.top, 26)
            if path == .phone { phone } else { emulatorPath }
            if let askAgent {
                Button { askAgent(path == .phone ? Self.phonePrompt : Self.emulatorPrompt) } label: {
                    HStack(spacing: 8) {
                        AgentRing(mode: .idle).frame(width: 18, height: 18)
                        Text("Let your agent help you")
                    }
                }
                .buttonStyle(Pill(kind: .raised, height: 36))
                .help("Opens a new chat in which your agent walks you through it")
                .padding(.top, 22)
            }
        }
        .frame(maxWidth: .infinity)
        .onAppear { if !preview { shownAt = Date(); if host.showingCode == nil { host.showCode() } } }
        .onDisappear { if !preview { host.cancelCode() } }
        .onReceive(tick) { now = $0 }
    }

    static let phonePrompt = "Help me pair my Violet phone with this Mac. Walk me through it one step at a time: what to open on the phone, how to scan the code on the Violet phone page, and what to check if it doesn’t connect."
    static let emulatorPrompt = "Help me set up the Violet emulator on this Mac and connect it as my phone. Walk me through it one step at a time: starting it, what to press on it to connect, and what to check if it doesn’t connect."

    private var phone: some View {
        VStack(spacing: 0) {
            ZStack {
                RoundedRectangle(cornerRadius: 28, style: .continuous).fill(Color.white)
                if testing, let png = qrPNG("violet-agent:test"), let image = NSImage(data: png) {
                    // a test build can't read the pairing keys: a test code, so the page and the phone's scanner can be tried
                    Image(nsImage: image).interpolation(.none).resizable().padding(22)
                    Text("Test").font(Violet.text(11).weight(.medium)).foregroundStyle(Color.white)
                        .padding(.horizontal, 9).frame(height: 22)
                        .background(Capsule().fill(Color.black))
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                        .padding(10)
                } else if let code, let png = qrPNG(code), let image = NSImage(data: png) {
                    Image(nsImage: image).interpolation(.none).resizable().padding(22)
                        .opacity(relayDown ? 0.12 : 1)
                        .transition(.opacity)
                } else {
                    VStack(spacing: 10) {
                        AgentRing(mode: .load, colour: .black).frame(width: 40, height: 40)
                        Text("Making a code").font(Violet.text(12.5)).foregroundStyle(Color.black.opacity(0.5))
                    }
                }
            }
            .frame(width: 236, height: 236)
            .padding(.top, 30)
            .animation(.easeOut(duration: 0.25), value: code)
            keys("On your phone", ["Ask the agent", "Scan the Mac’s code"]).padding(.top, 24)
            if testing {
                Text("A test code. This build is signed differently, so it can’t read the pairing keys in your Keychain and the code won’t pair. To pair for real, open the Violet you installed, or use the emulator.")
                    .font(Violet.text(12.5)).foregroundStyle(Violet.inkFaint).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 360).padding(.top, 14)
            }
            if relayDown {
                VStack(spacing: 10) {
                    Text("This Mac can’t reach the relay. Check the internet, then try again.")
                        .font(Violet.text(13)).foregroundStyle(Violet.ink)
                    Button("Try again") { host.cancelCode(); shownAt = Date(); host.showCode() }.buttonStyle(Pill(kind: .dark))
                }
                .padding(.top, 16)
            }
        }
    }

    private var emulatorPath: some View {
        VStack(spacing: 0) {
            EmulatorScreen(emulator: emulator, still: !emulator.on).frame(width: 214, height: 462).padding(.top, 30)
            if emulatorPaired && emulator.on {
                HStack(spacing: 8) {
                    Circle().fill(Violet.ink).frame(width: 7, height: 7)
                    Text("Connected · your agent builds on it").font(Violet.text(13.5)).foregroundStyle(Violet.inkSoft)
                }
                .padding(.top, 22)
                Button("Turn the emulator off") { emulator.stop() }.buttonStyle(Pill(height: 36)).padding(.top, 14)
            } else if emulator.on {
                keys("On it", ["Ask the agent", "Connect to this Mac"]).padding(.top, 22)
            } else {
                Button { emulator.start() } label: { Label("Start the emulator", systemImage: "power") }
                    .buttonStyle(Pill(kind: .dark, height: 36)).padding(.top, 22)
            }
        }
    }

    /// "On your phone: [Ask the agent] then [Scan the Mac’s code]": the keys as the phone shows them
    private func keys(_ lead: String, _ names: [String]) -> some View {
        HStack(spacing: 8) {
            Text(lead).font(Violet.text(13.5)).foregroundStyle(Violet.inkSoft)
            ForEach(Array(names.enumerated()), id: \.offset) { i, name in
                if i > 0 { Text("then").font(Violet.text(13.5)).foregroundStyle(Violet.inkFaint) }
                Text(name).font(Violet.text(13.5)).foregroundStyle(Violet.ink)
                    .padding(.horizontal, 11).frame(height: 28)
                    .background(Violet.pill.fill(Violet.fill))
            }
        }
    }
}
