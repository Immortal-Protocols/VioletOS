import AccessorySetupKit
import Foundation
import Network
import NetworkExtension
import UIKit

/// App configuration. Read from launch arguments (`-key value` lands in UserDefaults' argument domain)
/// and persisted so a later plain launch keeps the pairing.
enum RelayConfig {
    // Keep in sync with the Moto's relay clients in targets/moto-g-pure/ip.
    static let handsetPort: UInt16 = 1081
    static var port: UInt16 {
        let v = UserDefaults.standard.integer(forKey: "port")
        return (1...65535).contains(v) ? UInt16(v) : handsetPort
    }

    /// The pairing with VioletOS, from `-pairingCode CODE` or what was saved. There is no fallback:
    /// without a pairing the relay is off.
    static var pairing: RelayPairing? {
        get {
            let d = UserDefaults.standard
            if let given = d.volatileDomain(forName: UserDefaults.argumentDomain)["pairingCode"] as? String,
               case .pairing(let pairing) = RelayPairing.read(given) {
                save(pairing)
                return pairing
            }
            guard let saved = d.string(forKey: "pairing2"), case .pairing(let pairing) = RelayPairing.read(saved) else { return nil }
            return pairing
        }
        set { save(newValue) }
    }

    private static func save(_ pairing: RelayPairing?) {
        UserDefaults.standard.set(pairing?.code, forKey: "pairing2")
        if pairing != nil { pairAgain = false }
    }

    /// The code saved here was for the open network of an older VioletOS. Kept until the iPhone is paired again.
    static var pairAgain: Bool {
        get { UserDefaults.standard.bool(forKey: "pairAgain") }
        set { UserDefaults.standard.set(newValue, forKey: "pairAgain") }
    }

    /// Violet Relay 1.0 kept a 12-character code for an open network and its proxy password.
    /// Neither is used again.
    static func dropOpenPairing(_ d: UserDefaults = .standard) {
        let had = d.persistentDomain(forName: Bundle.main.bundleIdentifier ?? "") ?? [:]
        if had["pairingCode"] != nil || had["pairingSecret"] != nil { d.set(true, forKey: "pairAgain") }
        d.removeObject(forKey: "pairingCode")
        d.removeObject(forKey: "pairingSecret")
    }

    /// Simulator demos: `-hostMapB64 <base64 of {"drop.c2-exfil.test":"127.0.0.1:9999"}>` sends test names to local
    /// stand-ins, so nothing reaches a real address. The relay still logs the name it was asked for.
    static let hostMap: [String: String] = {
        // Launch arguments are parsed as property lists, so JSON object syntax usually arrives as a dictionary.
        // `-hostMapB64` (base64 JSON) avoids the property-list parsing of launch arguments.
        let args = UserDefaults.standard.volatileDomain(forName: UserDefaults.argumentDomain)
        var parsed = args["hostMap"] as? [String: String]
        var json = (args["hostMap"] as? String)?.data(using: .utf8)
        if let b = args["hostMapB64"] as? String { json = Data(base64Encoded: b) }
        if parsed == nil, let d = json {
            parsed = try? JSONSerialization.jsonObject(with: d) as? [String: String]
        }
        guard let m = parsed else { return [:] }
        return Dictionary(uniqueKeysWithValues: m.map { ($0.key.lowercased(), $0.value) })
    }()

    static var forgetSSID: String? {
        UserDefaults.standard.volatileDomain(forName: UserDefaults.argumentDomain)["forgetSSID"] as? String
    }
}

struct RelayStatus: Codable {
    var updatedAt: Date
    var launchedAt: Date
    var listenerState: String
    var port: UInt16          // port actually listening (0 if none)
    var requestedPort: UInt16
    var wifiIPv4: [String]
    var allIPv4: [String: [String]]
    var cellularAvailable: Bool
    var activeConnections: Int
    var totalConnections: Int
    var failedConnections: Int
    var authFailures: Int
    var bytesUp: UInt64
    var bytesDown: UInt64
    var lastError: String?
    var lastErrorAt: Date?
    var hotspot: String?
    var background: String?
    var backgroundEvents: [String] = []
    var recentErrors: [String] = []
}

@MainActor
final class RelayModel: ObservableObject {
    @Published var status: RelayStatus
    @Published private(set) var selectedNetwork: String?
    @Published private(set) var knownNetworks: [String] = []
    @Published private(set) var canFindNetworks = false
    private let server: RelayServer
    private let accessories = ASAccessorySession()
    private var pendingNetwork: String?
    private var pickerOpen = false
    private enum JoinPhase {
        case configuring
        case waiting(ContinuousClock.Instant)
        case needsSettings
        case failed
    }

    private var started = false
    private let clock = ContinuousClock()
    private var targetSSID = RelayConfig.pairing?.ssid
    private var joinPhase: JoinPhase?
    private var currentSSID: String?
    /// The network this iPhone is on has no password: not VioletOS's, whatever its name is.
    private var unencrypted = false
    private var wifiIPv4: [String] = []
    private var wifiRevision = 0
    private var checkingSSID = false
    private var nextSSIDCheck: ContinuousClock.Instant?
    // Every VioletOS access point assigns the same address. When changing
    // targets, a lease already on en0 still belongs to the old connection.
    private var needsNewLease = false
    private let launchedAt = Date()
    private var hotspotMessage: String?
    /// Why VioletOS was turned away, until it gets in.
    private var problem: ClientProblem?
    private var cellularAvailable = false
    private let cellMonitor = NWPathMonitor(requiredInterfaceType: .cellular)
    private var tick = 0
    private let keepAlive = KeepAlive()

    var isJoining: Bool {
        if case .configuring = joinPhase { return true }
        return false
    }

    static var statusURL: URL {
        FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0].appendingPathComponent("status.json")
    }

    init() {
        RelayConfig.dropOpenPairing()
        // Nobody gets in with an empty key: it is replaced before anything listens (`serve`).
        server = RelayServer(port: RelayConfig.port, link: { LinkStream($0, psk: Data()) })
        status = RelayStatus(updatedAt: Date(), launchedAt: launchedAt, listenerState: "stopped", port: 0, requestedPort: RelayConfig.port,
                             wifiIPv4: [], allIPv4: [:], cellularAvailable: false, activeConnections: 0,
                             totalConnections: 0, failedConnections: 0, authFailures: 0, bytesUp: 0, bytesDown: 0)
    }

    func start() {
        guard !started else { return }
        started = true
        accessories.activate(on: .main) { [weak self] event in
            self?.handleAccessoryEvent(event)
        }
        UIApplication.shared.isIdleTimerDisabled = true
        keepAlive.start()
        cellMonitor.pathUpdateHandler = { [weak self] path in
            Task { @MainActor in self?.cellularAvailable = path.status == .satisfied }
        }
        cellMonitor.start(queue: .main)
        StandIns.shared.start(kinds: Set(RelayConfig.hostMap.values.filter { $0.hasPrefix("standin:") }.map { String($0.dropFirst(8)) }))
        forgetNetworks(prefix: RelayPairing.openPrefix)
        if let pairing = RelayConfig.pairing { serve(pairing) }
        if let ssid = RelayConfig.forgetSSID, !ssid.isEmpty {
            if ssid.hasSuffix("*") {
                // "VioletRelay*" removes every configuration this app saved with that prefix.
                forgetNetworks(prefix: String(ssid.dropLast()))
            } else {
                NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: ssid)
                hotspotMessage = "removed configuration for \(ssid)"
            }
        }
        // `-join YES`: the Mac tools join the paired network without a tap.
        if UserDefaults.standard.bool(forKey: "join"), let pairing = RelayConfig.pairing { join(pairing) }
        Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.refresh() }
        }
        refresh()
    }

    private func serve(_ pairing: RelayPairing) {
        let key = pairing.linkKey
        server.setLink { LinkStream($0, psk: key) }
    }

    private var wifiStatus: RelayWiFiStatus? {
        targetSSID.map {
            RelayWiFiStatus.observed(targetSSID: $0, currentSSID: currentSSID, unencrypted: unencrypted,
                                     wifiIPv4: needsNewLease ? [] : wifiIPv4)
        }
    }

    /// Remove the Wi-Fi networks with this prefix that this app saved in iOS.
    private func forgetNetworks(prefix: String) {
        NEHotspotConfigurationManager.shared.getConfiguredSSIDs { ssids in
            for ssid in ssids where ssid.hasPrefix(prefix) {
                NEHotspotConfigurationManager.shared.removeConfiguration(forSSID: ssid)
                relayLog.info("removed the saved network \(ssid, privacy: .public)")
            }
        }
    }

    private func handleAccessoryEvent(_ event: ASAccessoryEvent) {
        switch event.eventType {
        case .activated:
            canFindNetworks = true
            refreshKnownNetworks()
        case .accessoryAdded:
            pendingNetwork = event.accessory?.ssid
            refreshKnownNetworks()
        case .accessoryChanged, .accessoryRemoved:
            refreshKnownNetworks()
        case .pickerDidDismiss:
            pickerOpen = false
            if let pendingNetwork { selectNetwork(pendingNetwork) }
            pendingNetwork = nil
        case .invalidated:
            canFindNetworks = false
            pickerOpen = false
            pendingNetwork = nil
        default:
            break
        }
    }

    private func refreshKnownNetworks() {
        knownNetworks = Set(accessories.accessories.compactMap(\.ssid).filter(RelayPairing.isVioletNetwork)).sorted()
    }

    func findNetworks() {
        guard canFindNetworks, !pickerOpen, let image = UIImage(systemName: "wifi") else { return }
        pickerOpen = true
        pendingNetwork = nil
        let descriptor = ASDiscoveryDescriptor()
        descriptor.ssidPrefix = RelayPairing.ssidPrefix
        let item = ASPickerDisplayItem(name: "VioletOS Phone Internet", productImage: image, descriptor: descriptor)
        accessories.showPicker(for: [item]) { [weak self] error in
            guard let error else { return }
            Task { @MainActor in
                guard let self else { return }
                self.pickerOpen = false
                guard (error as? ASError)?.code != .userCancelled else { return }
                self.hotspotMessage = "Couldn't find Violet networks. Check that Phone Internet is on and VioletOS is up to date, or join by code."
                self.refresh()
            }
        }
    }

    func selectNetwork(_ ssid: String) {
        guard RelayPairing.isVioletNetwork(ssid) else { return }
        selectedNetwork = ssid
        hotspotMessage = "Enter the pairing code shown on VioletOS"
        refresh()
    }

    /// Save a pairing code from VioletOS and join its network. Returns false for a bad code.
    @discardableResult
    func pair(code text: String) -> Bool {
        guard !isJoining else { return false }
        let pairing: RelayPairing
        switch RelayPairing.read(text) {
        case .pairing(let read):
            pairing = read
        case .outdated:
            hotspotMessage = RelayPairing.outdated
            refresh()
            return false
        case .invalid:
            hotspotMessage = "That code isn't the \(RelayPairing.length) letters and numbers VioletOS shows"
            refresh()
            return false
        }
        if let selectedNetwork, selectedNetwork != pairing.ssid {
            hotspotMessage = "That code is for a different Violet network"
            refresh()
            return false
        }
        RelayConfig.pairing = pairing
        serve(pairing)
        join(pairing)
        return true
    }

    /// Recheck immediately on returning from the system picker or Settings.
    func becameActive() {
        nextSSIDCheck = nil
        refresh()
    }

    private func observeSSID() {
        guard UIApplication.shared.applicationState == .active, targetSSID != nil, !checkingSSID,
              nextSSIDCheck.map({ clock.now >= $0 }) ?? true else { return }
        checkingSSID = true
        let revision = wifiRevision
        Task {
            let network = await NEHotspotNetwork.fetchCurrent()
            checkingSSID = false
            if revision == wifiRevision {
                currentSSID = network?.ssid
                unencrypted = network?.securityType == .open
                nextSSIDCheck = clock.now.advanced(by: .seconds(2))
                refresh()
            }
        }
    }

    private var connectionMessage: String? {
        if let hotspotMessage { return hotspotMessage }
        if let problem { return problem.message }
        guard let targetSSID, let wifiStatus else { return nil }
        switch wifiStatus {
        case .unencrypted:
            return "\(targetSSID) is not encrypted, so it is not your VioletOS. Leave it in iPhone Wi-Fi Settings."
        case .connected:
            if !isJoining { joinPhase = nil }
            return "Connected to \(targetSSID)"
        case .awaitingAddress:
            return "Waiting for a Wi-Fi address from VioletOS…"
        case .waitingForNetwork:
            switch joinPhase {
            case .configuring:
                return "Joining \(targetSSID)…"
            case .waiting(let until) where clock.now < until:
                return "Connecting to \(targetSSID)…"
            case .needsSettings:
                return "iOS couldn’t join \(targetSSID). Try Reconnect, or tap Copy Wi-Fi Password and join it in iPhone Wi-Fi Settings."
            case .waiting, .failed:
                return "Still waiting for \(targetSSID). Check Phone Internet on VioletOS, then try Reconnect."
            case nil:
                return "Waiting for \(targetSSID). Tap Reconnect if needed."
            }
        }
    }

    /// Join with a configuration that iOS saves, so it rejoins by itself, also with the screen
    /// locked. The accessory join is the second choice: iOS ends it when the screen locks.
    private func join(_ pairing: RelayPairing) {
        guard !isJoining else { return }
        let ssid = pairing.ssid
        let hasLease = Self.ipv4Addresses()["en0"]?.contains(RelayWiFiStatus.violetLease) == true
        if let targetSSID, targetSSID != ssid, hasLease { needsNewLease = true }
        targetSSID = ssid
        hotspotMessage = nil
        joinPhase = .configuring
        refresh()
        relayLog.info("joining \(ssid, privacy: .public)")
        Task {
            defer { refresh() }
            let currentSSID = await NEHotspotNetwork.fetchCurrent()?.ssid
            let hasLease = Self.ipv4Addresses()["en0"]?.contains(RelayWiFiStatus.violetLease) == true
            if currentSSID == ssid || (currentSSID == nil && hasLease && !needsNewLease) {
                if currentSSID == ssid { needsNewLease = false }
                joinPhase = .waiting(clock.now.advanced(by: .seconds(15)))
                return
            }
            let manager = NEHotspotConfigurationManager.shared
            do {
                let config = NEHotspotConfiguration(ssid: ssid, passphrase: pairing.passphrase, isWEP: false)
                config.joinOnce = false
                do {
                    try await manager.apply(config)
                } catch let error as NSError where error.domain == NEHotspotConfigurationErrorDomain
                    && error.code == NEHotspotConfigurationError.systemDenied.rawValue {
                    guard let accessory = accessories.accessories.first(where: { $0.ssid == ssid }) else { throw error }
                    try await manager.joinAccessoryHotspot(accessory, passphrase: pairing.passphrase)
                }
                joinPhase = .waiting(clock.now.advanced(by: .seconds(15)))
            } catch {
                let error = error as NSError
                switch (error.domain, error.code) {
                case (NEHotspotConfigurationErrorDomain, NEHotspotConfigurationError.alreadyAssociated.rawValue):
                    needsNewLease = false
                    joinPhase = .waiting(clock.now.advanced(by: .seconds(15)))
                case (NEHotspotConfigurationErrorDomain, NEHotspotConfigurationError.systemDenied.rawValue),
                     (NEHotspotConfigurationErrorDomain, NEHotspotConfigurationError.userUnauthorized.rawValue):
                    joinPhase = .needsSettings
                default:
                    joinPhase = .failed
                }
                relayLog.info("hotspot join returned \(error.localizedDescription, privacy: .public) [\(error.code)]")
            }
        }
    }

    func refresh() {
        let snapshot = server.queue.sync { () -> RelayCounters in
            let c = RelayCounters()
            let s = server.counters
            c.activeConnections = s.activeConnections; c.totalConnections = s.totalConnections
            c.failedConnections = s.failedConnections; c.authFailures = s.authFailures
            c.bytesUp = s.bytesUp; c.bytesDown = s.bytesDown
            c.lastError = s.lastError; c.lastErrorAt = s.lastErrorAt; c.listenerState = s.listenerState
            c.recentErrors = s.recentErrors
            c.boundPort = s.boundPort
            c.clientProblem = s.clientProblem
            return c
        }
        let ifs = Self.ipv4Addresses()
        let addresses = (ifs["en0"] ?? []).sorted()
        if addresses != wifiIPv4 {
            wifiIPv4 = addresses
            wifiRevision += 1
            currentSSID = nil
            unencrypted = false
            nextSSIDCheck = nil
        }
        if !wifiIPv4.contains(RelayWiFiStatus.violetLease) || (targetSSID != nil && currentSSID == targetSSID) {
            needsNewLease = false
        }
        observeSSID()
        server.listen(on: wifiStatus?.reach)
        problem = snapshot.clientProblem
        status = RelayStatus(updatedAt: Date(), launchedAt: launchedAt, listenerState: snapshot.listenerState,
                             port: snapshot.boundPort ?? 0, requestedPort: RelayConfig.port, wifiIPv4: wifiIPv4, allIPv4: ifs,
                             cellularAvailable: cellularAvailable,
                             activeConnections: snapshot.activeConnections, totalConnections: snapshot.totalConnections,
                             failedConnections: snapshot.failedConnections, authFailures: snapshot.authFailures,
                             bytesUp: snapshot.bytesUp, bytesDown: snapshot.bytesDown,
                             lastError: snapshot.lastError, lastErrorAt: snapshot.lastErrorAt, hotspot: connectionMessage, background: keepAlive.state, backgroundEvents: keepAlive.events,
                             recentErrors: snapshot.recentErrors)
        tick += 1
        if tick % 4 == 1 { writeStatus() }
    }

    private func writeStatus() {
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted, .sortedKeys]
        enc.dateEncodingStrategy = .iso8601
        if let data = try? enc.encode(status) {
            try? data.write(to: Self.statusURL, options: .atomic)
        }
    }

    /// IPv4 addresses per interface name (en0 is Wi-Fi on iPhone, pdp_ip0 is cellular).
    static func ipv4Addresses() -> [String: [String]] {
        var result: [String: [String]] = [:]
        var head: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&head) == 0, let first = head else { return result }
        defer { freeifaddrs(head) }
        for ptr in sequence(first: first, next: { $0.pointee.ifa_next }) {
            let ifa = ptr.pointee
            guard let addr = ifa.ifa_addr, addr.pointee.sa_family == UInt8(AF_INET),
                  (ifa.ifa_flags & UInt32(IFF_UP)) != 0 else { continue }
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            if getnameinfo(addr, socklen_t(addr.pointee.sa_len), &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 {
                let name = String(cString: ifa.ifa_name)
                result[name, default: []].append(String(cString: host))
            }
        }
        return result
    }
}
