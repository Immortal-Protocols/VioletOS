import Foundation
import Network
import os

let relayLog = Logger(subsystem: "com.immortal.violet.relay", category: "relay")

/// Counters shared by all sessions. Touched only on `RelayServer.queue`.
final class RelayCounters {
    var activeConnections = 0
    var totalConnections = 0
    var failedConnections = 0
    var authFailures = 0
    var bytesUp: UInt64 = 0     // client -> internet
    var bytesDown: UInt64 = 0   // internet -> client
    var lastError: String?
    var lastErrorAt: Date?
    var listenerState = "stopped"
    var boundPort: UInt16?
    var recentErrors: [String] = []
    /// Why VioletOS was last turned away, until it gets in.
    var clientProblem: ClientProblem?

    /// `message` is public: it goes to the log and to the app's shared Documents. What VioletOS
    /// visits is not for either, so a host belongs in `target`, which only the private log gets.
    func noteError(_ message: String, target: String = "") {
        lastError = message
        lastErrorAt = Date()
        recentErrors.append("\(ISO8601DateFormatter().string(from: Date())) \(message)")
        if recentErrors.count > 20 { recentErrors.removeFirst(recentErrors.count - 20) }
        relayLog.error("\(message, privacy: .public) \(target, privacy: .private)")
    }
}

/// Why a client was turned away before it said what it wants.
enum ClientProblem: Equatable {
    /// VioletOS is from before the encrypted link, or this app is.
    case oldPhone, oldApp
    /// VioletOS has another pairing code.
    case wrongCode
    case cut

    var message: String {
        switch self {
        case .oldPhone: return "This VioletOS is too old for the encrypted connection. Update VioletOS, then enter the new code it shows."
        case .oldApp: return "VioletOS is newer than this app. Update Violet Relay on this iPhone."
        case .wrongCode: return "VioletOS has another pairing code. Enter the code it shows now."
        case .cut: return "a client left during the handshake"
        }
    }
}

/// A client's connection as its session reads and writes it: encrypted (RelayLink.swift) or, on a
/// computer's own loopback, as it is.
protocol ClientStream: AnyObject {
    func open(queue: DispatchQueue, closed: @escaping (String?) -> Void, ready: @escaping (ClientProblem?) -> Void)
    /// The bytes, whether they are the last, and what went wrong.
    func receive(atLeast: Int, atMost: Int, _ then: @escaping (Data?, Bool, String?) -> Void)
    func send(_ data: Data, _ then: @escaping (String?) -> Void)
    /// Say that no more bytes follow; the other direction stays open.
    func finish()
    func cancel()
}

final class PlainStream: ClientStream {
    let connection: NWConnection
    init(_ connection: NWConnection) { self.connection = connection }

    func open(queue: DispatchQueue, closed: @escaping (String?) -> Void, ready: @escaping (ClientProblem?) -> Void) {
        connection.stateUpdateHandler = { state in
            if case .failed(let error) = state { closed("client failed: \(error)") }
            if case .cancelled = state { closed(nil) }
        }
        connection.start(queue: queue)
        ready(nil)
    }
    func receive(atLeast: Int, atMost: Int, _ then: @escaping (Data?, Bool, String?) -> Void) {
        connection.receive(minimumIncompleteLength: atLeast, maximumLength: atMost) { data, _, complete, error in
            then(data, complete, error.map { "\($0)" })
        }
    }
    func send(_ data: Data, _ then: @escaping (String?) -> Void) {
        connection.send(content: data, completion: .contentProcessed { error in then(error.map { "\($0)" }) })
    }
    func finish() {
        connection.send(content: nil, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in })
    }
    func cancel() {
        connection.stateUpdateHandler = nil
        connection.cancel()
    }
}

// A snapshot travels over the authenticated proxy connection selected by the runtime.
// Ages use the proxy's monotonic clock, so the three devices need no shared wall clock.
struct RelayFlowSnapshot: Codable {
    struct Flow: Codable {
        let id: Int
        let target: String
        let ageMs: Int
        let up: UInt64
        let down: UInt64
        let endedMsAgo: Int?
        // TelemetryEvent stores the first 40 UTF-8 bytes of the host.
        var kernelTarget: String {
            guard let colon = target.lastIndex(of: ":") else { return target }
            return String(decoding: target[..<colon].utf8.prefix(40), as: UTF8.self) + target[colon...]
        }
    }
    let source: String
    let complete: Bool
    let flows: [Flow]

    func observation(for target: String, eventMs: Int64, sessionMs: Int64, sampleMs: Int64) -> Bool? {
        // Allow for the SOCKS handshake and the bounded snapshot round trip.
        let grace: Int64 = 2000
        guard eventMs >= sessionMs, eventMs >= sampleMs - 175_000, eventMs <= sampleMs + grace else { return nil }
        for flow in flows where flow.kernelTarget == target.lowercased() {
            let started = sampleMs - Int64(flow.ageMs)
            if started > eventMs + grace { continue }
            if let ended = flow.endedMsAgo, sampleMs - Int64(ended) + grace < eventMs { continue }
            return true
        }
        return complete && eventMs <= sampleMs - grace ? false : nil
    }
}

/// Where VioletOS's network has this iPhone: the listener's only address, on its only interface.
struct RelayReach: Equatable {
    let address: IPv4Address
    let interface: NWInterface

    /// Nil when there is no such interface.
    init?(address: String, interface: String) {
        guard let scoped = IPv4Address("\(address)%\(interface)"), let on = scoped.interface,
              let plain = IPv4Address(address) else { return nil }
        self.address = plain
        self.interface = on
    }
}

/// SOCKS5 server (RFC 1928 CONNECT) that dials out over cellular only. Its clients come either over the
/// encrypted link, which has already shown that they know the pairing code, or from this computer's own
/// loopback with a password (RFC 1929). There is no third way in: a password never crosses a network.
final class RelayServer {
    let queue = DispatchQueue(label: "com.immortal.violet.relay.net")
    let counters = RelayCounters()
    /// The Moto dials a fixed port. Only the Mac's loopback relay can publish an alternate.
    let port: UInt16
    private var tryPort: UInt16
    private var listener: NWListener?
    private var stopped = false
    /// Nil while this iPhone is not on VioletOS's network: then nothing listens and nothing is advertised.
    private var reach: RelayReach?
    /// Its name in Bonjour.
    var serviceName = "Violet Relay"
    private var sessions: [ObjectIdentifier: Socks5Session] = [:]
    private enum Access {
        case password(user: String, pass: String)
        case link((NWConnection) -> ClientStream)
    }
    private var access: Access
    let loopbackOnly: Bool
    let localInvitation: ((@escaping (String?) -> Void) -> Void)?
    var onReady: ((UInt16) -> Void)?
    var anyUpstream: Bool { loopbackOnly || UserDefaults.standard.string(forKey: "upstream") == "any" }

    /// For programs on this computer: listens on 127.0.0.1 alone.
    init(loopbackPort port: UInt16, username: String, password: String,
         localInvitation: ((@escaping (String?) -> Void) -> Void)? = nil) {
        loopbackOnly = true
        self.localInvitation = localInvitation
        self.port = port
        tryPort = port
        access = .password(user: username, pass: password)
    }

    /// For VioletOS, over the link that `link` makes of a connection. It listens once `listen(on:)` says where.
    init(port: UInt16, link: @escaping (NWConnection) -> ClientStream) {
        loopbackOnly = false
        localInvitation = nil
        self.port = port
        tryPort = port
        access = .link(link)
    }

    private struct ObservedFlow {
        let peer: NWEndpoint.Host
        let target: String
        let start = ProcessInfo.processInfo.systemUptime
        var ended: TimeInterval?
        var up: UInt64 = 0
        var down: UInt64 = 0
    }
    private var observed: [Int: ObservedFlow] = [:]
    private var nextFlow = 0
    private var incompleteUntil: TimeInterval = 0

    fileprivate func beginFlow(peer: NWEndpoint.Host, target: String) -> Int {
        let now = ProcessInfo.processInfo.systemUptime
        observed = observed.filter { $0.value.ended.map { now - $0 < 180 } ?? true }
        if observed.count >= 256, let oldest = observed.keys.min() {
            observed.removeValue(forKey: oldest)
            incompleteUntil = now + 180
        }
        nextFlow += 1
        observed[nextFlow] = ObservedFlow(peer: peer, target: target.lowercased())
        return nextFlow
    }

    fileprivate func transfer(_ id: Int, bytes: Int, up: Bool) {
        if up { observed[id]?.up += UInt64(bytes) } else { observed[id]?.down += UInt64(bytes) }
    }

    fileprivate func endFlow(_ id: Int) {
        let now = ProcessInfo.processInfo.systemUptime
        if observed[id] == nil { incompleteUntil = now + 180 }
        observed[id]?.ended = now
    }

    fileprivate func evidence(for peer: NWEndpoint.Host) -> Data {
        let now = ProcessInfo.processInfo.systemUptime
        #if os(iOS)
        let source = "iPhone"
        #else
        let source = "Mac"
        #endif
        var flows = observed.compactMap { id, f -> RelayFlowSnapshot.Flow? in
            guard f.peer == peer, f.ended.map({ now - $0 < 180 }) ?? true else { return nil }
            return .init(id: id, target: f.target, ageMs: Int((now - f.start) * 1000),
                         up: f.up, down: f.down, endedMsAgo: f.ended.map { Int((now - $0) * 1000) })
        }.sorted { $0.id > $1.id }
        var complete = now >= incompleteUntil && !sessions.values.contains { session in
            session.peer == peer && session.observationID.map { observed[$0] == nil } == true
        }
        while true {
            let snapshot = RelayFlowSnapshot(source: source, complete: complete, flows: flows)
            if let data = try? JSONEncoder().encode(snapshot), data.count <= 3000 { return data }
            guard !flows.isEmpty else { return Data() }
            flows.removeLast(max(1, flows.count / 4))
            complete = false
        }
    }

    func start() {
        queue.async { self.startListener() }
    }

    /// Listen and advertise at this one place, or nowhere. Connections made at another end.
    func listen(on place: RelayReach?) {
        queue.async {
            guard !self.loopbackOnly, !self.stopped, place != self.reach else { return }
            self.reach = place
            self.listener?.cancel()
            self.listener = nil
            self.counters.boundPort = nil
            self.counters.listenerState = "waiting for VioletOS"
            for session in Array(self.sessions.values) { session.abort("left VioletOS's network") }
            self.startListener()
        }
    }

    func stop() {
        queue.async {
            self.stopped = true
            self.listener?.cancel()
            self.listener = nil
            for session in Array(self.sessions.values) { session.abort("relay stopped") }
        }
    }

    private func startListener() {
        guard !stopped, listener == nil, loopbackOnly || reach != nil else { return }
        let params = NWParameters.tcp
        params.allowLocalEndpointReuse = true
        if let tcp = params.defaultProtocolStack.transportProtocol as? NWProtocolTCP.Options {
            tcp.noDelay = true
            tcp.enableKeepalive = true
            tcp.keepaliveIdle = 60
        }
        let bindPort = NWEndpoint.Port(rawValue: tryPort) ?? .any
        if let reach {
            // Bonjour advertises on the required interface alone, too.
            params.requiredInterface = reach.interface
            params.requiredLocalEndpoint = .hostPort(host: .ipv4(reach.address), port: bindPort)
        } else {
            params.requiredInterfaceType = .loopback
            params.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: bindPort)
        }
        let listenPort = tryPort
        do {
            let l = try NWListener(using: params, on: bindPort)
            l.stateUpdateHandler = { [weak self] state in
                guard let self, !self.stopped, self.listener === l else { return }
                switch state {
                case .ready:
                    self.counters.listenerState = "listening"
                    self.counters.boundPort = l.port?.rawValue ?? listenPort
                    let bound = self.counters.boundPort ?? listenPort
                    relayLog.info("listener ready on port \(bound)")
                    self.onReady?(bound)
                case .waiting(let err):
                    self.counters.listenerState = "waiting"
                    self.counters.noteError("listener waiting on \(listenPort): \(err)")
                case .failed(let err):
                    self.counters.listenerState = "failed"
                    self.counters.boundPort = nil
                    l.cancel()
                    self.listener = nil
                    if case .posix(.EADDRINUSE) = err, self.loopbackOnly, listenPort < UInt16.max,
                       Int(listenPort) < Int(self.port) + 9 {
                        self.tryPort = listenPort + 1
                        self.counters.noteError("port \(listenPort) in use; trying \(self.tryPort)")
                        self.startListener()
                    } else {
                        self.counters.noteError("listener on \(listenPort) failed: \(err); restarting in 2s")
                        if case .posix(.EADDRINUSE) = err { self.tryPort = self.port }
                        self.queue.asyncAfter(deadline: .now() + 2) { self.startListener() }
                    }
                default:
                    break
                }
            }
            // Advertising over Bonjour lets VioletOS discover the relay and triggers the Local Network prompt early.
            if !loopbackOnly {
                l.service = NWListener.Service(name: serviceName, type: "_violetrelay._tcp")
            }
            l.newConnectionHandler = { [weak self] conn in self?.accept(conn) }
            listener = l
            l.start(queue: queue)
        } catch {
            counters.listenerState = "failed"
            counters.noteError("cannot create listener: \(error)")
        }
    }

    private func accept(_ conn: NWConnection) {
        let session: Socks5Session
        switch access {
        case .password: session = Socks5Session(client: PlainStream(conn), endpoint: conn.endpoint, needsPassword: true, server: self)
        case .link(let make): session = Socks5Session(client: make(conn), endpoint: conn.endpoint, needsPassword: false, server: self)
        }
        let id = ObjectIdentifier(session)
        sessions[id] = session
        counters.activeConnections += 1
        counters.totalConnections += 1
        session.onFinish = { [weak self] in
            guard let self else { return }
            if self.sessions.removeValue(forKey: id) != nil {
                self.counters.activeConnections -= 1
            }
        }
        session.start()
    }

    func checkCredentials(user: String, pass: String) -> Bool {
        guard case .password(let expectedUser, let expectedPass) = access else { return false }
        return user == expectedUser && pass == expectedPass
    }

    /// A new pairing starts a fresh observation history. Existing data streams can finish.
    func setLink(_ link: @escaping (NWConnection) -> ClientStream) {
        queue.async {
            guard case .link = self.access else { return }
            for session in Array(self.sessions.values) { session.pairingChanged() }
            self.observed.removeAll()
            self.incompleteUntil = 0
            self.counters.clientProblem = nil
            self.access = .link(link)
        }
    }
}

/// One SOCKS5 client connection and its cellular upstream.
final class Socks5Session {
    private enum Reply: UInt8 {
        case succeeded = 0x00, generalFailure = 0x01, notAllowed = 0x02, networkUnreachable = 0x03,
             hostUnreachable = 0x04, connectionRefused = 0x05, ttlExpired = 0x06,
             commandNotSupported = 0x07, addressTypeNotSupported = 0x08
    }

    static let handshakeTimeout: TimeInterval = 15
    static let connectTimeout: TimeInterval = 20
    static let idleTimeout: TimeInterval = 600
    static let chunk = 64 * 1024

    private let client: ClientStream
    private let endpoint: NWEndpoint
    private let needsPassword: Bool
    private var upstream: PlainStream?
    private unowned let server: RelayServer
    private var queue: DispatchQueue { server.queue }
    private var counters: RelayCounters { server.counters }
    private var finished = false
    private var lastActivity = Date()
    private var timer: DispatchSourceTimer?
    private var phase = "handshake"
    private var target = "?"
    private(set) var targetHost = ""
    #if os(macOS)
    private var flowId: Int?
    #endif
    private var currentPairing = false
    fileprivate var observationID: Int?
    fileprivate var peer: NWEndpoint.Host? {
        if case .hostPort(let host, _) = endpoint { return host }
        return nil
    }
    private var upDone = false, downDone = false
    var onFinish: (() -> Void)?

    init(client: ClientStream, endpoint: NWEndpoint, needsPassword: Bool, server: RelayServer) {
        self.client = client
        self.endpoint = endpoint
        self.needsPassword = needsPassword
        self.server = server
    }

    func start() {
        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now() + 1, repeating: 1)
        t.setEventHandler { [weak self] in self?.tick() }
        t.resume()
        timer = t
        client.open(queue: queue, closed: { [weak self] error in self?.finish(error) }) { [weak self] problem in
            guard let self, !self.finished else { return }
            if let problem {
                if problem != .cut {
                    self.counters.authFailures += 1
                    self.counters.clientProblem = problem
                }
                return self.finish(problem.message)
            }
            self.lastActivity = Date()
            if !self.needsPassword {
                self.counters.clientProblem = nil
                self.currentPairing = true
            }
            self.readGreeting()
        }
    }

    private func tick() {
        let idle = Date().timeIntervalSince(lastActivity)
        switch phase {
        case "handshake" where idle > Self.handshakeTimeout:
            finish("handshake timeout")
        case "connecting" where idle > Self.connectTimeout:
            fail(.ttlExpired, "connect timed out")
        case "evidence" where idle > Self.handshakeTimeout, "relay" where idle > Self.idleTimeout:
            finish(nil)  // quiet idle close
        default:
            break
        }
    }

    // MARK: - Handshake

    private func read(_ n: Int, _ then: @escaping (Data) -> Void) {
        client.receive(atLeast: n, atMost: n) { [weak self] data, isComplete, error in
            guard let self, !self.finished else { return }
            if let error { return self.finish("client read error: \(error)") }
            guard let data, data.count == n else { return self.finish(isComplete ? nil : "short read") }
            self.lastActivity = Date()
            then(data)
        }
    }

    private func write(_ bytes: [UInt8], then: (() -> Void)? = nil) {
        client.send(Data(bytes)) { [weak self] error in
            guard let self, !self.finished else { return }
            if let error { return self.finish("client write error: \(error)") }
            then?()
        }
    }

    private func readGreeting() {
        read(2) { head in
            guard head[0] == 0x05 else { return self.finish("not SOCKS5 (version \(head[0]))") }
            let n = Int(head[1])
            guard n > 0 else { return self.write([0x05, 0xFF]) { self.finish("no auth methods") } }
            self.read(n) { methods in
                if !self.needsPassword {
                    guard methods.contains(0x00) else { return self.write([0x05, 0xFF]) { self.finish("no auth method for the link") } }
                    return self.write([0x05, 0x00]) { self.readRequest() }
                }
                guard methods.contains(0x02) else {
                    self.counters.authFailures += 1
                    return self.write([0x05, 0xFF]) { self.finish("client does not offer username/password auth") }
                }
                self.write([0x05, 0x02]) { self.readAuth() }
            }
        }
    }

    private func readAuth() {
        read(2) { head in
            guard head[0] == 0x01 else { return self.finish("bad auth version \(head[0])") }
            self.read(Int(head[1])) { user in
                self.read(1) { plen in
                    let passLen = Int(plen[0])
                    let check: (Data) -> Void = { pass in
                        let u = String(decoding: user, as: UTF8.self)
                        let p = String(decoding: pass, as: UTF8.self)
                        if self.server.checkCredentials(user: u, pass: p) {
                            self.currentPairing = true
                            self.write([0x01, 0x00]) { self.readRequest() }
                        } else {
                            self.counters.authFailures += 1
                            self.write([0x01, 0x01]) { self.finish("auth rejected for user '\(u)'") }
                        }
                    }
                    if passLen == 0 { check(Data()) } else { self.read(passLen, check) }
                }
            }
        }
    }

    private func readRequest() {
        read(4) { head in
            guard head[0] == 0x05 else { return self.finish("bad request version") }
            let cmd = head[1], atyp = head[3]
            let withHost: (NWEndpoint.Host) -> Void = { host in
                self.read(2) { p in
                    let port = UInt16(p[0]) << 8 | UInt16(p[1])
                    guard cmd == 0x01 else { return self.fail(.commandNotSupported, "command \(cmd) not supported") }
                    if case .name(let name, _) = host, name.lowercased() == "shield-flows.violet" {
                        guard port == 7001, self.currentPairing, self.peer != nil else { return self.fail(.notAllowed, nil) }
                        self.phase = "evidence"
                        return self.write([5, 0, 0, 1, 0, 0, 0, 0, 0, 0]) { self.readEvidenceRequest() }
                    }
                    if case .name("time.violet", _) = host { return self.sendTime() }
                    if case .name(let name, _) = host,
                       name.lowercased() == "sentinel.violet" || name.lowercased() == "sentinel.violet." {
                        #if os(macOS)
                        return self.handOffToSentinel()
                        #else
                        return self.fail(.hostUnreachable, nil)
                        #endif
                    }
                    if case .name("agent-pair.violet", _) = host, let invitation = self.server.localInvitation {
                        return self.sendInvitation(invitation)
                    }
                    self.connect(host: host, port: port)
                }
            }
            switch atyp {
            case 0x01:
                self.read(4) { a in withHost(.ipv4(IPv4Address(a)!)) }
            case 0x04:
                self.read(16) { a in withHost(.ipv6(IPv6Address(a)!)) }
            case 0x03:
                self.read(1) { len in
                    guard len[0] > 0 else { return self.fail(.hostUnreachable, "empty domain") }
                    self.read(Int(len[0])) { name in withHost(.name(String(decoding: name, as: UTF8.self), nil)) }
                }
            default:
                self.fail(.addressTypeNotSupported, "address type \(atyp) not supported")
            }
        }
    }

    // MARK: - Upstream

    private func connect(host: NWEndpoint.Host, port: UInt16) {
        target = "\(host):\(port)"
        targetHost = Self.name(of: host)
        if currentPairing, let peer { observationID = server.beginFlow(peer: peer, target: "\(targetHost):\(port)") }
        #if os(macOS)
        flowId = Shield.shared.flowStarted(host: targetHost, port: port)
        #endif
        phase = "connecting"
        lastActivity = Date()
        // Demos only: send named test hosts to local stand-ins (-hostMap JSON): a host:port
        // (the Mac, from the Simulator) or standin:sink / standin:web on this phone's loopback.
        var host = host, port = port
        var local = false
        #if os(iOS)
        if let mapped = RelayConfig.hostMap[targetHost.lowercased()] {
            if let (h, p) = StandIns.shared.resolve(mapped) {
                host = .name(h, nil)
                port = p
                local = true
            } else {
                let parts = mapped.split(separator: ":")
                host = .name(String(parts[0]), nil)
                port = parts.count > 1 ? UInt16(parts[1]) ?? port : port
            }
        }
        #endif
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        tcp.connectionTimeout = Int(Self.connectTimeout)
        tcp.enableKeepalive = true
        tcp.keepaliveIdle = 60
        let params = NWParameters(tls: nil, tcp: tcp)
        // Always leave over cellular, even if Wi-Fi has internet. `-upstream any` exists only to
        // measure the relay's own overhead (Wi-Fi in, Wi-Fi out) for comparison.
        if local {
            params.requiredInterfaceType = .loopback
        } else if !server.anyUpstream {
            params.requiredInterfaceType = .cellular
        }
        params.prohibitExpensivePaths = false
        params.prohibitConstrainedPaths = false
        let up = NWConnection(host: host, port: NWEndpoint.Port(rawValue: port)!, using: params)
        let stream = PlainStream(up)
        upstream = stream
        up.stateUpdateHandler = { [weak self] state in
            guard let self, !self.finished else { return }
            switch state {
            case .ready:
                guard self.phase == "connecting" else { return }
                relayLog.info("connected \(self.target, privacy: .private) via \(up.currentPath?.availableInterfaces.first?.name ?? "?", privacy: .public)")
                self.phase = "relay"
                self.write(self.successReply(up)) {
                    self.pump(from: self.client, to: stream, up: true)
                    self.pump(from: stream, to: self.client, up: false)
                }
            case .waiting(let err):
                // .waiting means NWConnection will retry; give up now on definitive errors.
                if self.phase == "connecting", let code = Self.definitiveReply(err) {
                    self.fail(code, "connect: \(err)")
                }
            case .failed(let err):
                // Once it relays, pump hears of this in its turn, after the last bytes. A connection that has ended
                // both ways also "fails" (ENETDOWN), while VioletOS is still being sent the rest.
                if self.phase == "connecting" {
                    self.fail(Self.definitiveReply(err) ?? .hostUnreachable, "connect: \(err)")
                }
            default:
                break
            }
        }
        up.start(queue: queue)
    }

    static func name(of host: NWEndpoint.Host) -> String {
        switch host {
        case .name(let n, _): return n
        case .ipv4(let a): return a.rawValue.map(String.init).joined(separator: ".")
        case .ipv6(let a): return "\(a)"
        @unknown default: return "\(host)"
        }
    }

    private func readEvidenceRequest() {
        read(1) { request in
            guard request[0] == 1, let peer = self.peer else { return self.finish("invalid flow request") }
            let data = self.server.evidence(for: peer)
            let size = data.count
            self.write([UInt8(truncatingIfNeeded: size), UInt8(size >> 8)] + data) { self.readEvidenceRequest() }
        }
    }

    private func sendInvitation(_ invitation: (@escaping (String?) -> Void) -> Void) {
        invitation { [weak self] code in
            guard let self else { return }
            self.queue.async {
                let success: [UInt8] = [0x05, Reply.succeeded.rawValue, 0, 0x01, 0, 0, 0, 0, 0, 0]
                let message = code ?? "This Mac already has a phone or is showing a pairing code"
                self.write(success + Array((message + "\n").utf8)) { self.finish(nil) }
            }
        }
    }

    #if os(macOS)
    /// Transfer the authenticated local connection to the Mac's Shield.
    private func handOffToSentinel() {
        phase = "sentinel"
        let reply: [UInt8] = [0x05, Reply.succeeded.rawValue, 0x00, 0x01, 0, 0, 0, 0, 0, 0]
        write(reply) {
            self.timer?.cancel()
            self.timer = nil
            self.finished = true
            if let client = self.client as? PlainStream {
                client.connection.stateUpdateHandler = nil
                Shield.shared.attachSentinel(client.connection)
            }
            let done = self.onFinish
            self.onFinish = nil
            done?()
        }
    }
    #endif

    fileprivate func pairingChanged() {
        currentPairing = false
        observationID = nil
        if phase == "evidence" { finish(nil) }
    }

    func abort(_ why: String) {
        finish(why)
    }

    private static func definitiveReply(_ err: NWError) -> Reply? {
        switch err {
        case .posix(let code):
            switch code {
            case .ECONNREFUSED: return .connectionRefused
            case .ENETUNREACH, .ENETDOWN: return .networkUnreachable
            case .EHOSTUNREACH, .EHOSTDOWN: return .hostUnreachable
            case .ETIMEDOUT: return .ttlExpired
            default: return nil
            }
        case .dns: return .hostUnreachable
        default: return nil
        }
    }

    /// VioletOS has no clock of its own: "time.violet" answers with the phone's Unix
    /// time as four big-endian bytes, then closes.
    private func sendTime() {
        phase = "time"
        let now = UInt32(Date().timeIntervalSince1970)
        let reply: [UInt8] = [0x05, Reply.succeeded.rawValue, 0x00, 0x01, 0, 0, 0, 0, 0, 0,
                              UInt8(now >> 24), UInt8(now >> 16 & 0xFF), UInt8(now >> 8 & 0xFF), UInt8(now & 0xFF)]
        write(reply) { self.finish(nil) }
    }

    private func successReply(_ up: NWConnection) -> [UInt8] {
        var reply: [UInt8] = [0x05, Reply.succeeded.rawValue, 0x00]
        if case .hostPort(let host, let port)? = up.currentPath?.localEndpoint {
            switch host {
            case .ipv4(let a): reply += [0x01] + [UInt8](a.rawValue)
            case .ipv6(let a): reply += [0x04] + [UInt8](a.rawValue)
            default: reply += [0x01, 0, 0, 0, 0]
            }
            reply += [UInt8(port.rawValue >> 8), UInt8(port.rawValue & 0xFF)]
        } else {
            reply += [0x01, 0, 0, 0, 0, 0, 0]
        }
        return reply
    }

    private func fail(_ code: Reply, _ message: String?) {
        guard !finished else { return }
        if let message {
            counters.failedConnections += 1
            counters.noteError(message, target: target)
        }
        phase = "failed"
        client.send(Data([0x05, code.rawValue, 0x00, 0x01, 0, 0, 0, 0, 0, 0])) { [weak self] _ in self?.finish(nil) }
    }

    // MARK: - Relay

    /// Copy bytes `from` -> `to`; the next receive is issued only after the send completes (backpressure).
    private func pump(from src: ClientStream, to dst: ClientStream, up: Bool) {
        src.receive(atLeast: 1, atMost: Self.chunk) { [weak self] data, isComplete, error in
            guard let self, !self.finished else { return }
            if let data, !data.isEmpty {
                self.lastActivity = Date()
                if let id = self.observationID { self.server.transfer(id, bytes: data.count, up: up) }
                if up { self.counters.bytesUp += UInt64(data.count) } else { self.counters.bytesDown += UInt64(data.count) }
                #if os(macOS)
                if let id = self.flowId { Shield.shared.flowBytes(id, up: up ? data.count : 0, down: up ? 0 : data.count) }
                #endif
                dst.send(data) { [weak self] sendErr in
                    guard let self, !self.finished else { return }
                    if let sendErr { return self.finish("send error (\(up ? "up" : "down")): \(sendErr)") }
                    if isComplete { self.halfClose(dst, up: up) } else { self.pump(from: src, to: dst, up: up) }
                }
                return
            }
            if let error { return self.finish("receive error (\(up ? "up" : "down")): \(error)") }
            if isComplete { self.halfClose(dst, up: up) } else { self.pump(from: src, to: dst, up: up) }
        }
    }

    /// Forward a FIN; tear the pair down once both directions are finished.
    private func halfClose(_ dst: ClientStream, up: Bool) {
        dst.finish()
        if up { upDone = true } else { downDone = true }
        if upDone && downDone {
            queue.asyncAfter(deadline: .now() + 1) { [weak self] in self?.finish(nil) }
        }
    }

    private func finish(_ error: String?) {
        guard !finished else { return }
        finished = true
        if let id = observationID { server.endFlow(id) }
        if let error { counters.noteError(error, target: target) }
        #if os(macOS)
        if let id = flowId { Shield.shared.flowEnded(id) }
        #endif
        timer?.cancel()
        timer = nil
        upstream?.cancel()
        client.cancel()
        let done = onFinish
        onFinish = nil
        done?()
    }
}
