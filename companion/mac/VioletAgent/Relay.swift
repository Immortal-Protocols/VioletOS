// The connection to the relay (a Chariot, or a relay on the local network):
// a WebSocket, or, when a proxy refuses the upgrade (a Chariot's does), plain
// HTTP: messages go up in POSTs and come down in GETs the relay holds for up
// to 20 seconds. Reconnects wait 1 to 30 seconds. Events arrive on the main queue.
//
// A pair with a room key meets in a signed room (docs/agent-protocol.md#signed-rooms): the link
// answers the relay's challenge before it counts as connected, and moves between the places
// `RelayRooms.place` names while it is alone there. A relay without signed rooms (404) gets the
// fixed room until the link next loses it.
import Foundation

final class RelayLink: NSObject, URLSessionWebSocketDelegate {
    enum Event {
        case connected
        case peerUp
        case peerDown
        case message(Data)
        case lost(String)
    }

    private let base: String
    private(set) var rooms: RelayRooms
    /// Where this connection is, and which attempt it is.
    private var place: RelayPlace
    private var turn = 0
    /// False once this relay answered 404 to a signed room, until the link next loses it.
    private var signedOK = true
    private var alone: DispatchWorkItem?
    private var peerHere = false
    /// For tests: the clock (seconds since 1970) and the random wait added to a dwell.
    var now: () -> UInt64 = { UInt64(Date().timeIntervalSince1970) }
    var jitter: () -> TimeInterval = { TimeInterval.random(in: 0..<10) }
    private var room: String { place.room.hex }
    var inSignedRoom: Bool { place.isSigned && connected }
    private var connected = false
    private let role: String
    private let onEvent: (Event) -> Void
    private var session: URLSession!
    private var task: URLSessionWebSocketTask?
    private var stopped = false
    private var wait: TimeInterval = 1
    private var pinger: Timer?
    private var generation = 0
    // Polling over HTTP.
    private var polling = false
    private var pollID = ""
    private var outbox = Data()
    private var sending = false
    private var flushScheduled = false
    private var pollMisses = 0

    convenience init?(relay: String, room: Data, role: String, onEvent: @escaping (Event) -> Void) {
        self.init(relay: relay, rooms: RelayRooms(legacy: room), role: role, onEvent: onEvent)
    }

    init?(relay: String, rooms: RelayRooms, role: String, onEvent: @escaping (Event) -> Void, start: Bool = true) {
        base = relay.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard URL(string: base) != nil else { return nil }
        self.rooms = rooms
        place = .fixed(rooms.legacy)
        self.role = role
        self.onEvent = onEvent
        super.init()
        let config = URLSessionConfiguration.default
        config.timeoutIntervalForRequest = 40
        config.waitsForConnectivity = true
        config.httpMaximumConnectionsPerHost = 4
        session = URLSession(configuration: config, delegate: self, delegateQueue: .main)
        if start { connect() }
    }

    /// The pair learned its room key, or met in a signed room: used from the next connection on.
    func update(rooms: RelayRooms) {
        guard rooms != self.rooms else { return }
        self.rooms = rooms
        // Alone, it need not wait for the present place to time out.
        if !peerHere, !stopped, !rooms.candidates(now: now(), signedOK: signedOK).contains(place) { move() }
    }

    /// Start (tests that set `now` first).
    func start() { connect() }

    private func http(_ path: String) -> URL {
        var b = base
        if b.hasPrefix("wss://") { b = "https://" + b.dropFirst(6) }
        if b.hasPrefix("ws://") { b = "http://" + b.dropFirst(5) }
        return URL(string: b + path)!
    }

    private var version: String { place.isSigned ? "v2" : "v1" }

    private func connect() {
        guard !stopped else { return }
        generation += 1
        connected = false
        peerHere = false
        alone?.cancel()
        alone = nil
        place = rooms.place(now: now(), turn: turn, signedOK: signedOK).0
        if polling { return startPolling(generation) }
        var u = http("/\(version)/pipe/\(room)?role=\(role)").absoluteString
        if u.hasPrefix("https://") { u = "wss://" + u.dropFirst(8) } else if u.hasPrefix("http://") { u = "ws://" + u.dropFirst(7) }
        var req = URLRequest(url: URL(string: u)!)
        req.setValue("VioletAgent-Mac/1", forHTTPHeaderField: "User-Agent")
        let t = session.webSocketTask(with: req)
        t.maximumMessageSize = 1 << 20
        task = t
        t.resume()
        receive(t, generation)
    }

    private func receive(_ t: URLSessionWebSocketTask, _ gen: Int) {
        t.receive { [weak self] result in
            guard let self, gen == self.generation else { return }
            switch result {
            case .success(.data(let d)):
                self.onEvent(.message(d))
            case .success(.string(let s)):
                self.control(s)
            case .success:
                break
            case .failure(let e):
                // A proxy that answers the upgrade with an HTTP error: poll instead.
                // Not for a temporary answer: polling lasts as long as this link does.
                if let r = t.response as? HTTPURLResponse, r.statusCode != 101, !self.polling {
                    if RelayLink.temporary(r.statusCode) { return self.fail("relay busy (\(r.statusCode))") }
                    if r.statusCode == 404, self.place.isSigned { return self.noSignedRooms() }
                    NSLog("Violet Agent: the relay refused WebSockets (\(r.statusCode)); polling over HTTP")
                    self.polling = true
                    self.task = nil
                    self.connect()
                    return
                }
                self.fail(e.localizedDescription)
                return
            }
            self.receive(t, gen)
        }
    }

    private func control(_ s: String) {
        if place.isSigned, !connected, !polling, case .signed(let seed, let room) = place {
            // The relay's challenge, then its word that we are in.
            if let o = try? JSONSerialization.jsonObject(with: Data(s.utf8)) as? [String: String],
               let c = o["challenge"], let nonce = Data(hex: c), nonce.count == 32,
               let d = try? JSONSerialization.data(withJSONObject: SignedRooms.answer(seed: seed, nonce: nonce, room: room, role: role)) {
                task?.send(.string(String(decoding: d, as: UTF8.self))) { _ in }
            } else if s.contains("\"auth\"") {
                joined()
            }
            return
        }
        if s.contains("\"up\"") {
            peerHere = true
            alone?.cancel()
            alone = nil
            onEvent(.peerUp)
        }
        if s.contains("\"down\"") {
            peerHere = false
            onEvent(.peerDown)
            // A day gone by (or the room key learned meanwhile): where the peer comes back is elsewhere.
            if !rooms.candidates(now: now(), signedOK: signedOK).contains(place) { return move() }
            waitAlone()
        }
    }

    /// In the room: counts as connected, and moves on if left alone where another place is worth a try.
    private func joined() {
        connected = true
        wait = 1
        onEvent(.connected)
        waitAlone()
    }

    private func waitAlone() {
        alone?.cancel()
        alone = nil
        guard !peerHere, let dwell = rooms.place(now: now(), turn: turn, jitter: jitter(), signedOK: signedOK).1 else { return }
        let gen = generation
        let w = DispatchWorkItem { [weak self] in
            guard let self, gen == self.generation, !self.peerHere else { return }
            self.move()
        }
        alone = w
        DispatchQueue.main.asyncAfter(deadline: .now() + dwell, execute: w)
    }

    /// Leave this place for the next one at once, without reporting the relay lost.
    private func move() {
        task?.cancel(with: .goingAway, reason: nil)
        task = nil
        pinger?.invalidate()
        flushScheduled = false
        pollMisses = 0
        outbox = Data()
        sending = false
        turn += 1
        connect()
    }

    /// This relay has no signed rooms (it answered 404): the fixed room, until the link loses it.
    private func noSignedRooms() {
        NSLog("Violet Agent: the relay has no signed rooms; using the pair's fixed room")
        signedOK = false
        turn = 0
        task = nil
        connect()
    }

    func urlSession(_ session: URLSession, webSocketTask: URLSessionWebSocketTask, didOpenWithProtocol protocol: String?) {
        guard webSocketTask === task else { return }
        if !place.isSigned { joined() }
        pinger?.invalidate()
        pinger = Timer.scheduledTimer(withTimeInterval: 20, repeats: true) { [weak self] _ in
            self?.task?.sendPing { error in
                if let error { DispatchQueue.main.async { self?.fail(error.localizedDescription) } }
            }
        }
    }

    func urlSession(_ session: URLSession, webSocketTask: URLSessionWebSocketTask, didCloseWith closeCode: URLSessionWebSocketTask.CloseCode, reason: Data?) {
        guard webSocketTask === task else { return }
        fail("closed")
    }

    // MARK: polling

    private func startPolling(_ gen: Int) {
        pollID = (0..<8).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined()
        outbox = Data()
        sending = false
        flushScheduled = false
        pollMisses = 0
        let first = { [weak self] in
            guard let self else { return }
            self.post(Data(), gen) { [weak self] ok in
                guard let self, gen == self.generation else { return }
                guard ok else { return self.fail("relay unreachable") }
                self.joined()
                self.poll(gen)
            }
        }
        guard case .signed(let seed, let room) = place else { return first() }
        // A signed room: a challenge, signed and brought back with this connection's id.
        var ask = URLRequest(url: http("/v2/challenge"))
        ask.timeoutInterval = 10
        session.dataTask(with: ask) { [weak self] data, resp, _ in
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
            DispatchQueue.main.async {
                guard let self, gen == self.generation else { return }
                if code == 404 { return self.noSignedRooms() }
                guard code == 200, let data, let nonce = Data(hex: String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)),
                      nonce.count == 32 else { return self.fail("relay answered \(code) to a challenge") }
                var answer = SignedRooms.answer(seed: seed, nonce: nonce, room: room, role: self.role)
                answer["nonce"] = nonce.hex
                var join = URLRequest(url: self.http("/v2/join/\(room.hex)?role=\(self.role)&id=\(self.pollID)"))
                join.httpMethod = "POST"
                join.httpBody = try? JSONSerialization.data(withJSONObject: answer)
                join.timeoutInterval = 10
                self.session.dataTask(with: join) { [weak self] _, resp, _ in
                    let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
                    DispatchQueue.main.async {
                        guard let self, gen == self.generation else { return }
                        guard code == 200 else { return self.fail("the relay refused to sign us in (\(code))") }
                        first()
                    }
                }.resume()
            }
        }.resume()
    }

    private func post(_ body: Data, _ gen: Int, attempt: Int = 0, _ done: @escaping (Bool) -> Void) {
        var req = URLRequest(url: http("/\(version)/send/\(room)?role=\(role)&id=\(pollID)"))
        req.httpMethod = "POST"
        req.httpBody = body
        // Chariot's proxy terminates requests around ~12 s; fail fast and retry at 10 s
        // instead of burning 15 s of an interactive VioletGlass timeout on a wedged socket.
        req.timeoutInterval = 10
        session.dataTask(with: req) { [weak self] _, resp, _ in
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
            DispatchQueue.main.async {
                guard let self, gen == self.generation else { return }
                // A Chariot's front end answers 503 now and then (and a request can fail
                // outright): ask again a few times, as poll does, before giving the link up.
                if (code == 0 || (code >= 500 && code != 501)) && attempt < 5 {
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.3 * Double(attempt + 1)) {
                        self.post(body, gen, attempt: attempt + 1, done)
                    }
                    return
                }
                done(code == 200)
            }
        }.resume()
    }

    private func poll(_ gen: Int) {
        var req = URLRequest(url: http("/\(version)/recv/\(room)?role=\(role)&id=\(pollID)"))
        // Relay holds GET /v1/recv for at most 8 s (Chariot proxy ~12 s); 15 s detects
        // silently stalled sockets in time instead of wedging incoming glass_req for 35 s.
        req.timeoutInterval = 15
        session.dataTask(with: req) { [weak self] data, resp, err in
            DispatchQueue.main.async {
                guard let self, gen == self.generation else { return }
                let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
                if code >= 500 && code != 501 {
                    // A proxy's own timeout or hiccup: ask again.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { self.poll(gen) }
                    return
                }
                if code == 0 {
                    // Transient proxy reset / timeout on long-poll: retry briefly (matching phone link.rs)
                    // instead of tearing down the whole PhoneLink session and dropping in-flight glass_req!
                    self.pollMisses += 1
                    if self.pollMisses < 4 {
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { self.poll(gen) }
                        return
                    }
                }
                guard code == 200, let data else {
                    return self.fail(err?.localizedDescription ?? "relay answered \((resp as? HTTPURLResponse)?.statusCode ?? 0)")
                }
                self.pollMisses = 0
                let b = [UInt8](data)
                var at = 0
                while at + 5 <= b.count {
                    let n = Int(b[at + 1]) << 24 | Int(b[at + 2]) << 16 | Int(b[at + 3]) << 8 | Int(b[at + 4])
                    guard at + 5 + n <= b.count else { break }
                    let m = Data(b[(at + 5)..<(at + 5 + n)])
                    if b[at] == 1 { self.control(String(decoding: m, as: UTF8.self)) } else if !m.isEmpty { self.onEvent(.message(m)) }
                    at += 5 + n
                }
                self.poll(gen)
            }
        }.resume()
    }

    private func flush() {
        flushScheduled = false
        guard polling, !sending, !outbox.isEmpty else { return }
        let gen = generation
        // At most about 512 KB of whole frames a request: the relay refuses a request
        // over 2 MiB (tools/chariot-relay/relay.py), and an app or Python is bigger.
        let b = [UInt8](outbox)
        var end = 0
        while end + 5 <= b.count {
            let n = Int(b[end + 1]) << 24 | Int(b[end + 2]) << 16 | Int(b[end + 3]) << 8 | Int(b[end + 4])
            if end > 0 && end + 5 + n > RelayLink.maxPost { break }
            end += 5 + n
        }
        let body = outbox.prefix(end)
        outbox = Data(outbox.dropFirst(end))
        sending = true
        post(body, gen) { [weak self] ok in
            guard let self, gen == self.generation else { return }
            self.sending = false
            if !ok { return self.fail("relay refused a message") }
            self.flush()
        }
    }

    // MARK: common

    private func fail(_ why: String) {
        let wasPolling = polling && task == nil
        guard task != nil || wasPolling else { return }
        task?.cancel(with: .goingAway, reason: nil)
        task = nil
        generation += 1
        flushScheduled = false
        pollMisses = 0
        pinger?.invalidate()
        alone?.cancel()
        alone = nil
        connected = false
        peerHere = false
        // Try signed rooms again: the relay may have been updated meanwhile.
        signedOK = true
        turn = 0
        guard !stopped else { return }
        onEvent(.lost(why))
        let delay = wait
        wait = min(wait * 2, 30)
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in self?.connect() }
    }

    static let maxPost = 512 * 1024

    /// Whether an answer to the upgrade says "not now" rather than "no WebSockets here":
    /// Cloud Run's 429 while it has no instance to give, or a front end's 5xx.
    /// Matches `temporary` in the phone's link.rs.
    static func temporary(_ code: Int) -> Bool {
        code == 429 || ((500..<600).contains(code) && code != 501)
    }

    func send(_ d: Data) {
        if polling {
            var n = UInt32(d.count).bigEndian
            outbox.append(2)
            outbox.append(Data(bytes: &n, count: 4))
            outbox.append(d)
            // Coalesce what arrives within 30 ms (40 ms microphone chunks, speech, chunked tiles).
            if !flushScheduled && !sending {
                flushScheduled = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.03) { [weak self] in self?.flush() }
            }
            return
        }
        task?.send(.data(d)) { _ in }
    }

    /// Flush queued polling frames immediately (used once a complete interactive
    /// reply such as `glass_resp` or `glass_end` has finished queuing).
    func flushNow() {
        guard polling, !outbox.isEmpty else { return }
        flush()
    }

    func stop() {
        stopped = true
        alone?.cancel()
        alone = nil
        generation += 1
        flushScheduled = false
        pollMisses = 0
        pinger?.invalidate()
        task?.cancel(with: .normalClosure, reason: nil)
        task = nil
        session.invalidateAndCancel()
    }
}
