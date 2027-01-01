// Signed rooms on the Mac (docs/agent-protocol.md#signed-rooms): the names every client derives,
// where a link looks for its phone and when it moves on, the room key arriving from the phone,
// and the real RelayLink against tools/chariot-relay/relay.py, over a WebSocket and by polling,
// and against a relay from before signed rooms.
import CryptoKit
import Foundation
import Network

private func check(_ ok: Bool, _ what: String) {
    if !ok {
        FileHandle.standardError.write(Data("FAIL: \(what)\n".utf8))
        exit(1)
    }
}

/// Runs the main queue until `done` or `seconds` pass.
private func spin(_ seconds: TimeInterval, until done: () -> Bool) -> Bool {
    let end = Date().addingTimeInterval(seconds)
    while !done() && Date() < end { RunLoop.main.run(until: Date().addingTimeInterval(0.02)) }
    return done()
}

private final class FakeRelay: PhoneRelay {
    var outgoing = [Data]()
    var updates = [RelayRooms]()
    var signed = false
    let receive: (RelayLink.Event) -> Void
    init(_ receive: @escaping (RelayLink.Event) -> Void) { self.receive = receive }
    func send(_ data: Data) { outgoing.append(data) }
    func stop() {}
    func update(rooms: RelayRooms) { updates.append(rooms) }
    var inSignedRoom: Bool { signed }
}

/// A relay from before signed rooms: 404 for anything under /v2, and it records what was asked.
private final class OldRelay {
    let listener = try! NWListener(using: .tcp, on: .any)
    var paths: [String] = []
    var port: UInt16 = 0
    init() {
        listener.newConnectionHandler = { [weak self] c in
            c.start(queue: .main)
            c.receive(minimumIncompleteLength: 1, maximumLength: 16384) { data, _, _, _ in
                let head = String(decoding: data ?? Data(), as: UTF8.self)
                if let path = head.split(separator: " ").dropFirst().first { self?.paths.append(String(path)) }
                let answer = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                c.send(content: Data(answer.utf8), completion: .contentProcessed { _ in c.cancel() })
            }
        }
        listener.stateUpdateHandler = { [weak self] in
            if case .ready = $0, let p = self?.listener.port { self?.port = p.rawValue }
        }
        listener.start(queue: .main)
    }
}

/// tools/chariot-relay/relay.py on a port of its choosing.
private final class PyRelay {
    let process = Process()
    var port: UInt16 = 0
    init(_ args: [String]) {
        let script = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../../tools/chariot-relay/relay.py").standardized
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["python3", script.path, "--host", "127.0.0.1", "--port", "0"] + args
        let out = Pipe()
        process.standardOutput = out
        try! process.run()
        var text = ""
        let end = Date().addingTimeInterval(10)
        while port == 0 && Date() < end {
            let d = out.fileHandleForReading.availableData
            if d.isEmpty { break }
            text += String(decoding: d, as: UTF8.self)
            if let line = text.split(separator: "\n").first(where: { $0.contains("Violet Agent relay on") }),
               let p = line.split(separator: ":").last.flatMap({ UInt16($0.trimmingCharacters(in: .whitespaces)) }) { port = p }
        }
        check(port != 0, "relay.py did not start: \(text)")
        DispatchQueue.global().async { while !out.fileHandleForReading.availableData.isEmpty {} }
    }
    deinit { process.terminate() }
}

private final class Watch {
    var events: [String] = []
    var messages: [Data] = []
    func on(_ e: RelayLink.Event) {
        switch e {
        case .connected: events.append("connected")
        case .peerUp: events.append("up")
        case .peerDown: events.append("down")
        case .lost(let why): events.append("lost \(why)")
        case .message(let m): messages.append(m)
        }
    }
}

@main enum SignedRoomsHost {
    static let key = Data(0..<32)
    static let midday: UInt64 = 20454 * 86_400 + 43_200

    static func vectors() {
        for (epoch, seed, pub, room) in [
            (UInt64(20454), "4d058df8016a8d7699a87369d0199edfb303649553d54722b131cc0a509fa378",
             "912e70b8ceb24cd62e2bc121a81ab40bd09bf66f45395c31775e4ac8fd046385", "c4931f1f8f9163ca3c1e314acc015166"),
            (20455, "21bea4dedacbc4955bc017348f6226de9dbafce4f21554d65bc18fa144ee8168",
             "6935922ae427c5ced1a8582f58cbf82eb5cad6365ef6b6f0ac1e9fa697b7195e", "3d5b335f27038f1136b747146de1b2b3"),
        ] {
            let s = SignedRooms.seed(key: key, epoch: epoch)
            check(s.hex == seed, "seed for day \(epoch): \(s.hex)")
            check(SignedRooms.publicKey(seed: s).hex == pub, "key for day \(epoch)")
            check(SignedRooms.room(seed: s).hex == room, "room for day \(epoch)")
        }
        // The answer is a valid signature by the room's key over exactly what the relay checks.
        let s = SignedRooms.seed(key: key, epoch: 20454), nonce = Data(repeating: 9, count: 32), room = SignedRooms.room(seed: s)
        let a = SignedRooms.answer(seed: s, nonce: nonce, room: room, role: "mac")
        var m = Data("chariot join v2".utf8)
        m.append(nonce); m.append(room); m.append(UInt8(ascii: "m"))
        let pk = try! Curve25519.Signing.PublicKey(rawRepresentation: Data(hex: a["key"]!)!)
        check(pk.isValidSignature(Data(hex: a["sig"]!)!, for: m), "the challenge answer")
    }

    static func schedule() {
        let legacy = Data(repeating: 1, count: 16)
        func today(_ e: UInt64) -> RelayPlace {
            let s = SignedRooms.seed(key: key, epoch: e)
            return .signed(seed: s, room: SignedRooms.room(seed: s))
        }
        // Without a key: the fixed room, for good (the behaviour before signed rooms).
        let none = RelayRooms(legacy: legacy)
        check(none.candidates(now: midday) == [.fixed(legacy)], "no key: fixed room")
        check(none.place(now: midday, turn: 3).1 == nil, "no key: no moving")
        // A new key: today's signed room and the fixed room in turn, with a dwell there.
        let fresh = RelayRooms(legacy: legacy, key: key)
        check(fresh.candidates(now: midday) == [today(20454), .fixed(legacy)], "new key: both")
        check(fresh.place(now: midday, turn: 0).0 == today(20454) && fresh.place(now: midday, turn: 1).0 == .fixed(legacy), "new key: in turn")
        check(fresh.place(now: midday, turn: 0, jitter: 4).1 == 19, "dwell plus jitter")
        // Met in a signed room: today's alone, until two minutes before midnight.
        let met = RelayRooms(legacy: legacy, key: key, verified: true)
        check(met.candidates(now: midday) == [today(20454)], "verified: signed only")
        check(met.place(now: midday, turn: 5).1 == 43_200 - 120, "verified: stays until near midnight")
        // Near midnight both days, either side of it.
        check(met.candidates(now: 20455 * 86_400 - 60) == [today(20454), today(20455)], "before midnight")
        check(met.candidates(now: 20455 * 86_400 + 60) == [today(20455), today(20454)], "after midnight")
        // A relay without signed rooms.
        check(met.candidates(now: midday, signedOK: false) == [.fixed(legacy)], "old relay: fixed")
    }

    /// The phone's key arrives in the session; the Mac keeps it and says so, and a session in a signed room verifies it.
    static func keyExchange() {
        let mac = Curve25519.Signing.PrivateKey(), phone = Curve25519.Signing.PrivateKey()
        var relays: [FakeRelay] = [], opened: [RelayRooms] = [], kept: [(Data, Bool)] = []
        let link = PhoneLink(identity: mac, openRelay: { _, rooms, receive in
            opened.append(rooms)
            let r = FakeRelay(receive)
            relays.append(r)
            return r
        }) { if case .rooms(let k, let v) = $0 { kept.append((k, v)) } }
        let pk = phone.publicKey.rawRepresentation, mk = mac.publicKey.rawRepresentation
        let room = sessionRoom(phone: pk, mac: mk)
        var paired = PairedPhone(key: pk.hex, name: "Violet phone", relay: "https://example.test")
        link.connect(paired)
        check(opened.last == RelayRooms(legacy: room), "an old pairing: the fixed room alone")
        func handshake(_ r: FakeRelay) -> Session {
            let offer = Offer(identity: phone, role: Wire.phone, mode: Wire.session, room: room, answering: Data(count: 32))
            r.receive(.message(offer.message))
            let answer = Hello(r.outgoing.removeFirst(), room: room)!
            return Session(ours: offer, theirs: answer, role: Wire.phone, room: room, phone: pk, mac: mk)!
        }
        var s = handshake(relays[0])
        link.send(["t": "hello"])
        let hello = s.open(relays[0].outgoing.removeLast()).map { try! JSONSerialization.jsonObject(with: $0.dropFirst()) as! [String: Any] }
        check(hello?["rooms"] as? Int == 2, "the Mac's hello offers signed rooms")
        let roomKey = Data(repeating: 0x5a, count: 32)
        relays[0].receive(.message(s.seal(Data([0x10]) + Data(#"{"t":"rooms","key":"\#(roomKey.hex)"}"#.utf8))))
        check(kept.count == 1 && kept[0].0 == roomKey && !kept[0].1, "the key is kept, not yet verified")
        check(relays[0].updates.last == RelayRooms(legacy: room, key: roomKey), "the relay link uses it")
        let ok = s.open(relays[0].outgoing.removeLast()).map { try! JSONSerialization.jsonObject(with: $0.dropFirst()) as! [String: Any] }
        check(ok?["t"] as? String == "rooms" && ok?["ok"] as? Bool == true && ok?["key"] as? String == roomKey.hex, "acknowledged")
        // Not a 31-byte key, and not from outside the session.
        relays[0].receive(.message(s.seal(Data([0x10]) + Data(#"{"t":"rooms","key":"\#(Data(count: 31).hex)"}"#.utf8))))
        check(kept.count == 1, "a short key is ignored")
        // Next time: from the kept key, and a session in a signed room verifies it.
        paired.roomKey = roomKey.hex
        link.connect(paired)
        check(opened.last == RelayRooms(legacy: room, key: roomKey), "reconnects with the key")
        relays.last!.signed = true
        s = handshake(relays.last!)
        check(kept.count == 2 && kept[1].1, "met in a signed room")
        check(relays.last!.updates.last?.verified == true, "the link stops trying the fixed room")
        _ = s
        // A new pairing with the same phone forgets the key.
        var saved = Saved(seed: "", phones: [paired])
        let again = saved.paired(PairedPhone(key: pk.hex, name: "Violet phone", relay: "https://example.test"))
        check(again.roomKey == nil && again.roomsVerified == nil, "re-pairing drops the room key")
        link.stop()
    }

    static func live() {
        let roomKey = Data((0..<32).map { _ in UInt8.random(in: 0...255) })
        let legacy = Data((0..<16).map { _ in UInt8.random(in: 0...255) })
        let rooms = RelayRooms(legacy: legacy, key: roomKey, verified: true)
        for args in [[], ["--poll-only"]] {
            let relay = PyRelay(args)
            let (p, m) = (Watch(), Watch())
            let url = "http://127.0.0.1:\(relay.port)"
            let phone = RelayLink(relay: url, rooms: rooms, role: "phone", onEvent: p.on, start: false)!
            let mac = RelayLink(relay: url, rooms: rooms, role: "mac", onEvent: m.on, start: false)!
            for l in [phone, mac] { l.now = { midday }; l.start() }
            let mode = args.isEmpty ? "WebSocket" : "polling"
            check(spin(15) { p.events.contains("up") && m.events.contains("up") }, "\(mode): the pair meets: \(p.events) \(m.events)")
            check(phone.inSignedRoom && mac.inSignedRoom, "\(mode): in a signed room")
            phone.send(Data("sealed".utf8))
            check(spin(10) { m.messages.contains(Data("sealed".utf8)) }, "\(mode): forwarded")
            phone.stop(); mac.stop()
        }
        // A relay from before signed rooms: 404, then the fixed room.
        let old = OldRelay()
        check(spin(5) { old.port != 0 }, "old relay listening")
        let w = Watch()
        let link = RelayLink(relay: "http://127.0.0.1:\(old.port)", rooms: rooms, role: "mac", onEvent: w.on, start: false)!
        link.now = { midday }
        link.start()
        check(spin(10) { old.paths.count >= 2 }, "asked again: \(old.paths)")
        check(old.paths[0].hasPrefix("/v2/pipe/") && old.paths[1] == "/v1/pipe/\(legacy.hex)?role=mac", "falls back to the fixed room: \(old.paths)")
        link.stop()
    }

    static func main() {
        vectors()
        schedule()
        keyExchange()
        live()
        print("Signed rooms: vectors, schedule, key exchange, relay.py by WebSocket and polling, old relay fallback passed")
    }
}
