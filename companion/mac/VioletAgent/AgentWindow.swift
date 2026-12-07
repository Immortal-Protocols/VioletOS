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
        ZStack(alignment: .top) {
            Violet.ground.ignoresSafeArea()
            if let phone, let model = host.tenants[phone.key] {
                LiveConversation(model: model, discreet: phone.discreet, draft: Binding(
                    get: { drafts[phone.key, default: ""] },
                    set: { drafts[phone.key] = $0 }))
                    .id(phone.key)
                    .onAppear { model.start() }
                TopBar(model: model, phone: phone, appearance: $appearance, pair: { pairing = true })
                    .padding(.top, 9)
            } else {
                AgentScreen(state: Self.unpaired, actions: ConversationActions(), draft: .constant(""))
                HStack(spacing: 8) {
                    Button("Pair your phone") { pairing = true }
                        .buttonStyle(Pill(kind: .dark))
                        .disabled(!host.pairingKeysAvailable)
                    AppearanceKey(appearance: $appearance)
                }
                .padding(.top, 9)
            }
        }
        .frame(minWidth: 640, minHeight: 560)
        .ignoresSafeArea()
        .preferredColorScheme(appearance.scheme)
        .sheet(isPresented: $pairing) { PairSheet(host: host, close: { pairing = false }) }
        .onChange(of: host.saved.phones.count) { old, now in if now > old { pairing = false } }
    }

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

/// The top of the window: which model, which phone and how it is, and light or dark, as one piece of glass that
/// gives under the pointer (Liquid Glass on macOS 26).
struct TopBar: View {
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    @Binding var appearance: Appearance
    let pair: () -> Void

    var body: some View {
        GlassGroup {
            HStack(spacing: 8) {
                ModelMenu(model: model)
                StatusPill(model: model, phone: phone, pair: pair)
                AppearanceKey(appearance: $appearance)
            }
        }
    }
}

/// Several glass pieces that flow into each other when they come close (GlassEffectContainer), where the system has it.
struct GlassGroup<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        if #available(macOS 26.0, *) {
            GlassEffectContainer(spacing: 14) { content }
        } else {
            content
        }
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

/// Which mind the agent uses, as ChatGPT's picker sets it out (read with REA): each a name and one plain line.
struct ModelMenu: View {
    @ObservedObject var model: AgentModel
    @State private var open = false

    private struct Choice: Identifiable {
        let id: String, name: String, line: String, selected: Bool, pick: () -> Void
    }

    private var choices: [Choice] {
        let signedIn = model.codexSignIn == .signedIn
        return [
            Choice(id: "local", name: "Violet", line: "Inkling 2 Mini on this Mac. Private and quick; no account.",
                   selected: model.backendKind == .local && !signedIn) { model.setBackend(.local) },
            Choice(id: "codex", name: "Violet with ChatGPT", line: "Harder turns and builds go to GPT 6.1 Terra Fast, on your ChatGPT plan.",
                   selected: model.backendKind == .local && signedIn) {
                model.setBackend(.local)
                if !signedIn { model.signInToCodex() }
            },
            Choice(id: "bro", name: "Bro", line: "The Pixel Voice server on this Mac: audio straight through, no local model.",
                   selected: model.backendKind == .bro) { model.setBackend(.bro) },
        ]
    }

    private var current: String { choices.first { $0.selected }?.name ?? "Violet" }

    var body: some View {
        Button { open.toggle() } label: {
            HStack(spacing: 5) {
                Text(current)
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(Violet.inkSoft)
            }
        }
        .buttonStyle(GlassPill())
        .popover(isPresented: $open, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 2) {
                Caps("Model").padding(.horizontal, 12).padding(.bottom, 6)
                ForEach(choices) { c in
                    Button {
                        c.pick()
                        open = false
                    } label: {
                        HStack(alignment: .top, spacing: 10) {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(c.name).font(Violet.text(14)).foregroundStyle(Violet.ink)
                                Text(c.line).font(Violet.text(12)).foregroundStyle(Violet.inkSoft)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer(minLength: 8)
                            Image(systemName: "checkmark").font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(Violet.ink).opacity(c.selected ? 1 : 0)
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 9)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(MenuRow())
                }
                if model.codexSignIn == .inTerminal {
                    Text("Finish signing in to ChatGPT in Terminal.").font(Violet.text(12)).foregroundStyle(Violet.inkSoft)
                        .padding(.horizontal, 12).padding(.top, 6)
                }
            }
            .padding(10)
            .frame(width: 320)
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
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(hover || configuration.isPressed ? Violet.fill : .clear))
                .animation(Violet.hover, value: hover)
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

/// Which phone, whether it is there, and what the agent is doing; click for more.
struct StatusPill: View {
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    let pair: () -> Void
    @State private var open = false

    var body: some View {
        Button { open.toggle() } label: {
            HStack(spacing: 7) {
                Circle().fill(dot).frame(width: 6, height: 6)
                Text(phone.displayName).foregroundStyle(Violet.ink)
                Text(state).foregroundStyle(Violet.inkSoft)
            }
            .contentTransition(.opacity)
            .animation(Violet.spring, value: state)
        }
        .buttonStyle(GlassPill())
        .popover(isPresented: $open, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 12) {
                Caps("Your phone")
                Text(phone.displayName).font(Violet.text(16))
                row("Connection", model.online ? (model.directPath == nil ? "Through the relay" : "Direct") : "Offline")
                if let arch = model.phoneArch { row("System", arch) }
                row("On this Mac", model.localModelsSummary.shortLabel)
                row("ChatGPT", model.codexSignIn == .signedIn ? "Signed in" : "Not signed in")
                HStack(spacing: 6) {
                    if model.codexSignIn != .signedIn {
                        Button("Sign in to ChatGPT", action: model.signInToCodex).buttonStyle(Pill())
                    }
                    Button("Pair another phone") { open = false; pair() }.buttonStyle(Pill())
                }
                .padding(.top, 4)
            }
            .padding(18)
            .frame(width: 300, alignment: .leading)
        }
    }

    private func row(_ name: String, _ value: String) -> some View {
        HStack { Text(name).foregroundStyle(Violet.inkSoft); Spacer(); Text(value) }.font(Violet.text(13))
    }

    private var working: Bool { model.buildingApp || model.textTurnStatus != .idle && model.textTurnStatus != .interrupted }
    private var dot: Color { working ? Violet.live : (model.online ? Violet.ink : Violet.inkFaint) }
    private var state: String {
        if model.buildingApp { return "building" }
        if working { return "thinking" }
        return model.online ? "here" : "away"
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
            Caps("Pair your phone", color: Violet.live)
            Text("Scan this with your phone").font(Violet.display(26)).tracking(-0.6).foregroundStyle(Violet.ink)
            ZStack {
                RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Color.white)
                if let code = host.showingCode ?? (preview ? "violet-agent:preview" : nil),
                   let png = qrPNG(code), let image = NSImage(data: png) {
                    Image(nsImage: image).interpolation(.none).resizable().padding(18)
                        .opacity(relayDown ? 0.15 : 1)
                        .transition(.resolve)
                } else {
                    ProgressView().controlSize(.small)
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
