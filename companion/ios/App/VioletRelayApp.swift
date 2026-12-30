import SwiftUI
import UniformTypeIdentifiers

@main
struct VioletRelayApp: App {
    @StateObject private var model = RelayModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            StatusView(model: model)
                .onAppear { model.start() }
                .onChange(of: scenePhase) { _, phase in
                    if phase == .active { model.becameActive() }
                }
        }
    }
}

struct StatusView: View {
    @ObservedObject var model: RelayModel
    @State private var code = RelayConfig.pairing?.grouped ?? ""
    @FocusState private var enteringCode: Bool

    private var joinLabel: String {
        if let saved = RelayConfig.pairing, RelayPairing.read(code) == .pairing(saved) {
            return "Reconnect"
        }
        return model.selectedNetwork == nil ? "Join by code" : "Connect relay"
    }

    var body: some View {
        let s = model.status
        List {
            if RelayConfig.pairAgain {
                Section {
                    Label("Pair with VioletOS again", systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("pair-again")
                } footer: {
                    Text("Phone Internet is now encrypted. The code you had was for an open network and no longer works. Update VioletOS, turn on Phone Internet, then enter the new code.")
                }
            }
            Section {
                Button("Find Violet networks", systemImage: "wifi") { model.findNetworks() }
                    .disabled(!model.canFindNetworks)
                if !model.knownNetworks.isEmpty {
                    Menu("Previously selected networks") {
                        ForEach(model.knownNetworks, id: \.self) { network in
                            Button(network) { model.selectNetwork(network) }
                        }
                    }
                }
                if let network = model.selectedNetwork {
                    row("Selected Wi-Fi", network, id: "selected-network")
                }
                TextField("Pairing code", text: $code)
                    .font(.title3.monospaced())
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .focused($enteringCode)
                    .accessibilityIdentifier("pairing-code")
                Button(joinLabel) {
                    if model.pair(code: code) { enteringCode = false }
                }
                    .disabled(model.isJoining || RelayPairing.read(code) == .invalid)
                    .accessibilityIdentifier("join")
                row("Network", RelayConfig.pairing?.ssid ?? "not paired", id: "network")
                if let pairing = RelayConfig.pairing {
                    Button("Copy Wi-Fi Password", systemImage: "doc.on.doc") {
                        UIPasteboard.general.setItems([[UTType.plainText.identifier: pairing.passphrase]],
                                                      options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(300)])
                    }
                    .accessibilityIdentifier("copy-wifi-password")
                }
                row("Wi-Fi", s.hotspot ?? "—", id: "hotspot")
                row("Background", s.background ?? "—", id: "background")
            } header: {
                Text("VioletOS")
            } footer: {
                Text("Turn on Phone Internet in VioletOS Settings › Phone Link and enter the code here. The network is encrypted with a password made from the code. iOS saves it and rejoins by itself. If it does not, copy the password and join the network in iPhone Wi-Fi Settings.")
            }
            Section("SOCKS5 relay") {
                row("Listener", s.port == 0 ? s.listenerState : "\(s.listenerState) :\(s.port)", id: "listener-state")
                row("Wi-Fi IPv4 (en0)", s.wifiIPv4.isEmpty ? "none" : s.wifiIPv4.joined(separator: ", "), id: "wifi-ip")
                row("Cellular", s.cellularAvailable ? "available" : "unavailable", id: "cellular")
                Text("The relay uses silent audio to stay active with the screen locked. Playing other audio or video can pause it.")
                    .font(.footnote)
            }
            Section("Traffic") {
                row("Active connections", "\(s.activeConnections)", id: "active")
                row("Total / failed", "\(s.totalConnections) / \(s.failedConnections)", id: "total")
                row("Auth failures", "\(s.authFailures)", id: "auth-failures")
                row("Up (to internet)", Self.bytes(s.bytesUp), id: "bytes-up")
                row("Down (to client)", Self.bytes(s.bytesDown), id: "bytes-down")
            }
            Section("Last error") {
                Text(s.lastError ?? "none")
                    .font(.footnote.monospaced())
                    .accessibilityIdentifier("last-error")
            }
        }
        .onChange(of: model.selectedNetwork) { _, network in
            if let network, case .pairing(let typed) = RelayPairing.read(code), typed.ssid != network {
                code = ""
            }
        }
        .navigationTitle("Violet Relay")
    }

    private func row(_ label: String, _ value: String, id: String) -> some View {
        HStack {
            Text(label)
            Spacer()
            Text(value).monospacedDigit().foregroundStyle(.secondary).accessibilityIdentifier(id)
        }
    }

    static func bytes(_ n: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(n), countStyle: .binary)
    }
}
