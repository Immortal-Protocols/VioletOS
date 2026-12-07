// The first run: welcome, wake the phone, pair (the Mac shows a code, or reads the phone's), name the agent,
// choose who does the work. Each failure is named with the one thing to do about it. The stages stand at the
// window's right edge as the website's ruler, the red mark at the one you are on.
import AppKit
import SwiftUI

enum OnboardingStep: Int, CaseIterable {
    case welcome, phone, code, paired, agents
    var name: String { ["welcome", "the phone", "the code", "paired", "agents"][rawValue] }
}

/// What the pairing panel is showing.
enum PairState: Equatable {
    case keysMissing, connecting, relayDown, waiting, scanning, cameraProblem(String)
}

struct OnboardingView: View {
    @ObservedObject var host: HostModel
    let done: () -> Void
    /// for the design screenshots: a step and a pairing state to show without a phone
    var preview: (step: OnboardingStep, pair: PairState?)? = nil

    @State private var step = OnboardingStep.welcome
    @State private var forward = true
    @State private var emulator = false
    @State private var agentName = ""

    private var pairedPhone: PairedPhone? { host.saved.phones.last }

    var body: some View {
        ZStack(alignment: .topLeading) {
            Violet.ground.ignoresSafeArea()
            HStack(spacing: 0) {
                content
                    .id(step)
                    .transition(.asymmetric(
                        insertion: .opacity.combined(with: .offset(x: forward ? 4 : -4)),
                        removal: .opacity))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                StageRuler(stages: OnboardingStep.allCases.map(\.name), position: Double(step.rawValue), vertical: true)
                    .frame(width: 150, height: 300)
                    .padding(.trailing, 30)
                    .frame(maxHeight: .infinity)
            }
            Text("violet")
                .font(Violet.sans(17))
                .foregroundStyle(Violet.ink)
                .padding(.leading, 40)
                .padding(.top, 34)
        }
        .onAppear {
            if let preview { step = preview.step }
            else if !host.saved.phones.isEmpty { step = .paired }
        }
        .onChange(of: host.saved.phones.count) { old, now in
            if now > old && preview == nil { go(.paired) }
        }
    }

    private func go(_ next: OnboardingStep) {
        forward = next.rawValue >= step.rawValue
        withAnimation(Violet.easeSlow) { step = next }
    }

    @ViewBuilder private var content: some View {
        switch step {
        case .welcome: welcome
        case .phone: phone
        case .code: code
        case .paired: paired
        case .agents: agents
        }
    }

    // MARK: steps

    private func page<Left: View, Right: View>(@ViewBuilder left: () -> Left, @ViewBuilder right: () -> Right) -> some View {
        HStack(alignment: .center, spacing: 40) {
            VStack(alignment: .leading, spacing: 22) { left() }
                .frame(maxWidth: 470, alignment: .leading)
            right()
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(.leading, 64)
        .padding(.vertical, 90)
    }

    private func headline(_ text: String, _ size: CGFloat = 60) -> some View {
        DisplayLines(text, size: size)
    }

    private func lede(_ text: String) -> some View {
        Text(text)
            .font(Violet.sans(18))
            .foregroundStyle(Violet.inkSoft)
            .lineSpacing(5)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var welcome: some View {
        page {
            MonoLabel("violet agent · for this mac")
            headline("Your phone\nlives here.", 66)
            lede("Pair your Violet phone with this Mac once. Then the agent thinks here, builds here, and reaches the phone encrypted end to end, over any network.")
            if host.pairingKeysAvailable || preview != nil && preview?.pair != .keysMissing {
                HStack(spacing: 10) {
                    Button("pair my phone") { emulator = false; go(.phone) }
                        .buttonStyle(VioletKey(kind: .ink))
                        .keyboardShortcut(.defaultAction)
                    Button("the emulator on this mac") { emulator = true; go(.phone) }
                        .buttonStyle(VioletKey(kind: .line))
                }
                .padding(.top, 6)
            } else {
                Failure(title: "This Mac can’t open its pairing keys.",
                        text: "Violet keeps the keys that pair your phone in the login Keychain, and the Keychain said no. Unlock it in Keychain Access, then quit and open Violet Agent again. If you built the app yourself, sign it with your team (see the README); an unsigned build can’t use the Keychain.") {
                    Button("open keychain access") {
                        NSWorkspace.shared.open(URL(fileURLWithPath: "/System/Applications/Utilities/Keychain Access.app"))
                    }
                    .buttonStyle(VioletKey(kind: .ink, small: true))
                    Button("quit") { NSApp.terminate(nil) }.buttonStyle(VioletKey(kind: .line, small: true))
                }
            }
        } right: {
            HandsetDrawing().frame(maxWidth: 380, maxHeight: 600)
        }
    }

    private var phone: some View {
        page {
            headline(emulator ? "Open the\nemulator." : "Wake the\nphone.", 56)
            VStack(alignment: .leading, spacing: 8) {
                if emulator {
                    Check(icon: "terminal", text: "Run make emulator from this checkout of VioletOS.")
                    Check(icon: "app", text: "In the emulator, open Violet Agent.")
                    Check(icon: "link", text: "Click Connect to this Mac. This Mac answers by itself; there is no code to scan.")
                } else {
                    Check(icon: "power", text: "Turn it on and unlock it.")
                    Check(icon: "wifi", text: "Put it on Wi-Fi, or turn on Phone Internet in Settings › Phone Link.")
                    Check(icon: "waveform", text: "Open Agent: double-tap the side key, or tap Agent on Home.")
                }
            }
            MonoLabel(emulator ? "the emulator pairs over this mac’s own loopback, never the internet"
                               : "the phone and this mac don’t need the same network: they meet through an encrypted relay")
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 10) {
                if emulator {
                    HStack(spacing: 12) { TurningLines(width: 56); MonoLabel("waiting for the emulator", color: Violet.inkSoft) }
                } else {
                    Button("show the code") { go(.code) }
                        .buttonStyle(VioletKey(kind: .ink))
                        .keyboardShortcut(.defaultAction)
                }
                Button("back") { go(.welcome) }.buttonStyle(VioletKey(kind: .line))
            }
            .padding(.top, 6)
        } right: {
            FramedPart(label: "your violet phone") {
                HandsetDrawing().frame(width: 230, height: 420).padding(26)
            }
        }
    }

    private var code: some View {
        PairPanel(host: host, preview: preview?.pair, back: { go(.phone) })
            .padding(.leading, 64)
            .padding(.vertical, 90)
    }

    private var paired: some View {
        page {
            MonoLabel(pairedPhone.map { "paired · \($0.displayName)" } ?? "paired")
            headline("Paired.", 66)
            lede("\(pairedPhone?.displayName ?? "Your phone") and this Mac now share a key. From here on they talk encrypted, through the relay, or directly when they find each other on a network.")
            VStack(alignment: .leading, spacing: 8) {
                MonoLabel("what to call your agent")
                TextField("Violet", text: $agentName)
                    .textFieldStyle(.plain)
                    .font(Violet.sans(22, .light))
                    .foregroundStyle(Violet.ink)
                    .lineBox(Violet.lineSeen, padding: EdgeInsets(top: 10, leading: 14, bottom: 10, trailing: 14))
                    .frame(maxWidth: 320)
                    .onSubmit(nameAndGo)
            }
            HStack(spacing: 10) {
                Button("next", action: nameAndGo)
                    .buttonStyle(VioletKey(kind: .ink))
                    .keyboardShortcut(.defaultAction)
            }
            .padding(.top, 4)
        } right: {
            FramedPart(label: (pairedPhone?.displayName ?? "your phone").lowercased()) {
                HandsetDrawing(lit: true).frame(width: 230, height: 420).padding(26)
            }
        }
    }

    private func nameAndGo() {
        let name = agentName.trimmingCharacters(in: .whitespacesAndNewlines)
        if !name.isEmpty, let key = pairedPhone?.key, let tenant = host.tenants[key] { tenant.rename(name) }
        go(.agents)
    }

    private var agents: some View {
        page {
            headline("Who does\nthe work.", 56)
            lede("Your agent thinks on this Mac. It can hand harder work to an agent you already use.")
            AgentConnectionList(model: pairedPhone.flatMap { host.tenants[$0.key] }, compact: true)
            Button("open violet", action: done)
                .buttonStyle(VioletKey(kind: .ink))
                .keyboardShortcut(.defaultAction)
                .padding(.top, 6)
        } right: {
            HandsetDrawing(lit: true).frame(maxWidth: 340, maxHeight: 560)
        }
    }
}

/// One thing to do, in a line box.
private struct Check: View {
    let icon: String
    let text: String
    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: icon).font(.system(size: 13, weight: .light)).foregroundStyle(Violet.ink).frame(width: 18)
            Text(text).font(Violet.sans(15)).foregroundStyle(Violet.ink).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .lineBox(Violet.line, padding: EdgeInsets(top: 12, leading: 14, bottom: 12, trailing: 14))
    }
}

/// What went wrong, and the one thing to do about it.
struct Failure<Actions: View>: View {
    let title: String
    let text: String
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Rectangle().fill(Violet.accent).frame(width: 14, height: 2).alignmentGuide(.firstTextBaseline) { d in d[.bottom] + 6 }
                Text(title).font(Violet.sans(17)).foregroundStyle(Violet.ink)
            }
            Text(text)
                .font(Violet.sans(14))
                .foregroundStyle(Violet.inkSoft)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.leading, 24)
            HStack(spacing: 8) { actions }.padding(.leading, 24).padding(.top, 4)
        }
        .lineBox(Violet.lineSeen, padding: EdgeInsets(top: 14, leading: 14, bottom: 16, trailing: 16))
    }
}

/// Pairing: this Mac shows a code for the phone, or reads the phone's with its camera. Used by the first run and,
/// in a sheet, to pair another phone.
struct PairPanel: View {
    @ObservedObject var host: HostModel
    var preview: PairState? = nil
    var back: (() -> Void)? = nil

    @State private var scanning = false
    @State private var cameraError: String?
    @State private var shownAt = Date()
    @State private var now = Date()
    private let tick = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    private var state: PairState {
        if let preview { return preview }
        if !host.pairingKeysAvailable { return .keysMissing }
        if scanning { return cameraError.map { .cameraProblem($0) } ?? .scanning }
        if host.relayUp && host.showingCode != nil { return .waiting }
        return now.timeIntervalSince(shownAt) > 12 ? .relayDown : .connecting
    }

    var body: some View {
        HStack(alignment: .center, spacing: 56) {
            VStack(alignment: .leading, spacing: 22) {
                DisplayLines(scanningLike ? "Show me the\nphone’s code." : "Scan this with\nthe phone.", size: 54)
                Text(scanningLike ? "On the phone, open Agent and show its pairing code. Hold it about a hand’s width from this Mac’s camera."
                                  : "On the phone, open Agent and tap Scan the Mac’s code. The code works once, and only for this pairing.")
                    .font(Violet.sans(18))
                    .foregroundStyle(Violet.inkSoft)
                    .lineSpacing(5)
                    .fixedSize(horizontal: false, vertical: true)
                status
                HStack(spacing: 10) {
                    Button(scanningLike ? "show this mac’s code instead" : "scan the phone’s code instead") {
                        withAnimation(Violet.ease) { toggleScan() }
                    }
                    .buttonStyle(VioletKey(kind: .line))
                    .disabled(state == .keysMissing)
                    if let back { Button("back", action: back).buttonStyle(VioletKey(kind: .line)) }
                }
            }
            .frame(maxWidth: 470, alignment: .leading)
            art.frame(maxWidth: .infinity)
        }
        .onAppear {
            guard preview == nil else { return }
            shownAt = Date()
            if host.showingCode == nil { host.showCode() }
        }
        .onDisappear { if preview == nil { host.cancelCode() } }
        .onReceive(tick) { now = $0 }
    }

    private var scanningLike: Bool {
        if case .cameraProblem = state { return true }
        return state == .scanning
    }

    private func toggleScan() {
        cameraError = nil
        if scanning {
            scanning = false
            shownAt = Date()
            host.showCode()
        } else {
            host.cancelCode()
            scanning = true
        }
    }

    @ViewBuilder private var status: some View {
        switch state {
        case .connecting:
            HStack(spacing: 12) { TurningLines(width: 56); MonoLabel("reaching the relay", color: Violet.inkSoft) }
        case .waiting:
            HStack(spacing: 12) { TurningLines(width: 56); MonoLabel("waiting for the phone", color: Violet.inkSoft) }
        case .scanning:
            HStack(spacing: 12) { TurningLines(width: 56); MonoLabel("looking for a code", color: Violet.inkSoft) }
        case .relayDown:
            Failure(title: "This Mac can’t reach the relay.",
                    text: "Check this Mac’s internet connection. The phone and the Mac don’t need the same Wi-Fi, but each needs to be online. A VPN or firewall that blocks relay.chariots.sh blocks pairing too.") {
                Button("try again") { retry() }.buttonStyle(VioletKey(kind: .ink, small: true))
            }
        case .keysMissing:
            Failure(title: "This Mac can’t open its pairing keys.",
                    text: "Unlock the login Keychain in Keychain Access, then quit and open Violet Agent again.") {
                Button("quit") { NSApp.terminate(nil) }.buttonStyle(VioletKey(kind: .line, small: true))
            }
        case .cameraProblem(let message):
            Failure(title: "The camera isn’t available.", text: message) {
                Button("open privacy settings") {
                    NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera")!)
                }
                .buttonStyle(VioletKey(kind: .ink, small: true))
            }
        }
    }

    private func retry() {
        host.cancelCode()
        shownAt = Date()
        now = Date()
        host.showCode()
    }

    @ViewBuilder private var art: some View {
        if scanningLike {
            FramedPart(label: "the phone’s code") {
                ZStack {
                    Violet.fill
                    if preview == nil, cameraError == nil {
                        VioletScanner(onCode: { s in
                            if let invitation = Invitation(s), !invitation.fromMac { host.pair(invitation) }
                        }, onError: { cameraError = $0 })
                    }
                    Rectangle().strokeBorder(Violet.lineSeen, lineWidth: 1).padding(70)
                }
                .frame(width: 400, height: 300)
            }
        } else {
            FramedPart(label: "the code") {
                ZStack {
                    Color(hex: 0xf2f1ec)
                    if let code = host.showingCode ?? (preview != nil ? "violet-agent:preview" : nil),
                       let png = qrPNG(code), let image = NSImage(data: png) {
                        Image(nsImage: image).interpolation(.none).resizable().colorMultiply(Violet.ink).padding(14)
                            .opacity(state == .relayDown ? 0.15 : 1)
                    } else {
                        TurningLines(width: 80).colorInvert()
                    }
                }
                .frame(width: 320, height: 320)
            }
        }
    }
}

/// The Mac's camera, looking for a phone's pairing code.
private struct VioletScanner: View {
    let onCode: (String) -> Void
    let onError: (String) -> Void
    @State private var controller = ScannerController()

    var body: some View {
        CameraPreview(session: controller.session)
            .onAppear {
                controller.onCode = onCode
                controller.onError = onError
                controller.start()
            }
            .onDisappear { controller.stop() }
    }
}
