// The window: the agent of your phone, and one pill at the top that says which phone and how it is, and opens
// pairing. Nothing else for now.
import AppKit
import SwiftUI

struct AgentWindow: View {
    @ObservedObject var host: HostModel
    @State private var drafts: [String: String] = [:]
    @State private var pairing = false
    @AppStorage("appearance") private var appearance: Appearance = .system
    @ObservedObject private var onboarding = AppDelegate.shared.onboarding

    /// your phone: the primary one, else the first paired
    private var phone: PairedPhone? { host.shownPhone }

    var body: some View {
        Group {
            if onboarding.needed {
                // first run: which models to use, before anything else (never a phone)
                OnboardingView(onboarding: onboarding, chat: .shared, host: host)
            } else if let phone, let model = host.tenants[phone.key] {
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
            row("ChatGPT", model.codexSignIn == .signedIn ? "Signed in" : model.codexSignIn == .inBrowser ? "Signing in…" : "Not signed in")
            if model.codexSignIn != .signedIn, let message = model.codexConnectionMessage {
                Text(message).font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft)
            }
            HStack(spacing: 6) {
                if model.codexSignIn == .inBrowser {
                    Button("Cancel sign-in", action: model.cancelCodexSignIn).buttonStyle(Pill())
                } else if model.codexSignIn != .signedIn {
                    Button("Sign in to ChatGPT", action: model.signInToCodex).buttonStyle(Pill())
                        .accessibilityIdentifier("phone_details.signin_chatgpt")
                }
                Button("Pair another phone", action: pair).buttonStyle(Pill())
                    .accessibilityIdentifier("phone_details.pair_another")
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

/// The two ways to pair Violet with this Mac.
struct PairingGuide: View {
    @ObservedObject var host: HostModel
    var preview = false

    private enum Mode: String, CaseIterable {
        case showCode = "Show QR code"
        case camera = "Use Mac camera"
    }

    @State private var mode = Mode.showCode

    var body: some View {
        VStack(spacing: 24) {
            Picker("Pairing mode", selection: $mode) {
                ForEach(Mode.allCases, id: \.self) { option in
                    Text(option.rawValue).tag(option)
                }
            }
            .labelsHidden()
            .pickerStyle(.segmented)
            .frame(width: 270)

            switch mode {
            case .showCode:
                PairingCode(host: host, preview: preview)
            case .camera:
                ScannerView(onCode: host.pair, onCancel: { mode = .showCode })
            }
        }
        .frame(maxWidth: .infinity)
    }
}

private struct PairingCode: View {
    @ObservedObject var host: HostModel
    let preview: Bool
    @State private var shownAt = Date()
    @State private var now = Date()
    private let tick = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    private var testing: Bool {
        (!host.pairingKeysAvailable && !preview) || CommandLine.arguments.contains("--test-code")
    }
    private var relayDown: Bool { !testing && !preview && !host.relayUp && now.timeIntervalSince(shownAt) > 12 }
    private var code: String? {
        if testing { return "violet-agent:test" }
        return host.showingCode ?? (preview ? "violet-agent:preview" : nil)
    }

    var body: some View {
        VStack(spacing: 18) {
            Text("Scan this with your Violet")
                .font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
            ZStack {
                RoundedRectangle(cornerRadius: 28, style: .continuous).fill(Color.white)
                if let code, let png = qrPNG(code), let image = NSImage(data: png) {
                    Image(nsImage: image).interpolation(.none).resizable().padding(22)
                        .accessibilityLabel(testing ? "Test QR code" : "Pairing QR code")
                        .accessibilityIdentifier("pairing.qr_code")
                        .opacity(relayDown ? 0.12 : 1)
                    if testing {
                        Text("Test").font(Violet.text(11).weight(.medium)).foregroundStyle(Color.white)
                            .padding(.horizontal, 9).frame(height: 22)
                            .background(Capsule().fill(Color.black))
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                            .padding(10)
                    }
                } else {
                    AgentRing(mode: .load, colour: .black).frame(width: 40, height: 40)
                }
            }
            .frame(width: 236, height: 236)
            .animation(.easeOut(duration: 0.25), value: code)

            if relayDown {
                Button("Retry connection") { host.cancelCode(); shownAt = Date(); host.showCode() }
                    .accessibilityIdentifier("pairing.retry")
                    .buttonStyle(Pill(kind: .dark))
            }
        }
        .onAppear { if !preview { shownAt = Date(); if host.showingCode == nil { host.showCode() } } }
        .onDisappear { if !preview { host.cancelCode() } }
        .onReceive(tick) { now = $0 }
    }
}
