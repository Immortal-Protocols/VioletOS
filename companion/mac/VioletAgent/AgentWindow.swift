// The window: the agent of your phone, and one pill at the top that says which phone and how it is, and opens
// pairing. Nothing else for now.
import AppKit
import SwiftUI

struct AgentWindow: View {
    @ObservedObject var host: HostModel
    @State private var drafts: [String: String] = [:]
    @State private var pairing = false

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
                StatusPill(model: model, phone: phone, pair: { pairing = true })
                    .padding(.top, 10)
            } else {
                AgentScreen(state: Self.unpaired, actions: ConversationActions(), draft: .constant(""))
                Button("Pair your phone") { pairing = true }
                    .buttonStyle(Pill(kind: .dark))
                    .padding(.top, 10)
                    .disabled(!host.pairingKeysAvailable)
            }
        }
        .frame(minWidth: 640, minHeight: 560)
        .ignoresSafeArea()
        .preferredColorScheme(.light)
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
        .buttonStyle(Pill(kind: .raised))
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
