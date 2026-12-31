import Darwin
import dnssd
import Foundation
import Network
import OSLog

/// The Shield the shared server talks to on a Mac loads no model here.
final class ShieldModel: @unchecked Sendable {
    let computeUnits = "none"
    static func load() async throws -> ShieldModel { throw CancellationError() }
    func tokenIds(_ text: String) -> [Int] { [] }
    func countTokens(_ text: String) -> Int { 0 }
    func embed(_ text: String) throws -> (embedding: [Float], tokens: Int, ms: Double) { throw CancellationError() }
    func score(embedding: [Float], side: [Float]) throws -> (verdict: [Float], action: [Float], tags: [Float]) { throw CancellationError() }
}

/// Phone Internet end to end on this computer: the phone's own C (relay_link.c) against Violet Relay's
/// server (Socks5Server.swift and RelayLink.swift), over loopback.
@main
struct PhoneInternetLinkHost {
    static let key = Data(repeating: 7, count: 32)

    static func check(_ ok: Bool, _ what: String, line: Int = #line) {
        guard !ok else { return }
        FileHandle.standardError.write(Data("PhoneInternetLinkHost.swift:\(line): \(what)\n".utf8))
        exit(1)
    }
    static func wait(_ what: String, line: Int = #line, _ done: () -> Bool) {
        for _ in 0..<500 where !done() { usleep(10_000) }
        check(done(), what, line: line)
    }

    /// A server on the internet's side that sends back what it gets, then its own end. Plain sockets, one thread
    /// a connection.
    final class Echo {
        private let lock = NSLock()
        private var connections = 0
        private(set) var port: UInt16 = 0
        var count: Int { lock.withLock { connections } }
        init() {
            let listener = socket(AF_INET, SOCK_STREAM, 0)
            var address = sockaddr_in(), size = socklen_t(MemoryLayout<sockaddr_in>.size)
            address.sin_family = sa_family_t(AF_INET)
            address.sin_addr.s_addr = UInt32(INADDR_LOOPBACK).bigEndian
            withUnsafeMutablePointer(to: &address) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    check(bind(listener, $0, size) == 0 && listen(listener, 16) == 0 && getsockname(listener, $0, &size) == 0, "no echo server")
                }
            }
            port = UInt16(bigEndian: address.sin_port)
            Thread { [self] in
                while true {
                    let connection = accept(listener, nil, nil)
                    guard connection >= 0 else { return }
                    lock.withLock { connections += 1 }
                    Thread { Self.pass(connection) }.start()
                }
            }.start()
        }
        private static func pass(_ connection: Int32) {
            var one: Int32 = 1, bytes = [UInt8](repeating: 0, count: 65536)
            setsockopt(connection, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
            copy: while true {
                let got = read(connection, &bytes, bytes.count)
                guard got > 0 else { break }
                if bytes.starts(with: Array("reset".utf8)) {
                    var now = linger(l_onoff: 1, l_linger: 0)
                    setsockopt(connection, SOL_SOCKET, SO_LINGER, &now, socklen_t(MemoryLayout<linger>.size))
                    break
                }
                var at = 0
                while at < got {
                    let put = bytes.withUnsafeBytes { write(connection, $0.baseAddress! + at, got - at) }
                    guard put > 0 else { break copy }
                    at += put
                }
            }
            close(connection)
        }
    }

    static func port(of server: RelayServer) -> Int32 {
        wait("the relay did not listen") { server.queue.sync { server.counters.boundPort != nil } }
        return Int32(server.queue.sync { server.counters.boundPort! })
    }
    static func problem(_ server: RelayServer) -> ClientProblem? { server.queue.sync { server.counters.clientProblem } }
    static func connect(_ port: Int32) -> UnsafeMutablePointer<relay_client> {
        let client = relay_client_open(port)
        check(client != nil, "cannot connect")
        return client!
    }
    static func link(_ client: UnsafeMutablePointer<relay_client>, _ key: Data) -> relay_result {
        key.withUnsafeBytes { relay_client_link(client, $0.bindMemory(to: UInt8.self).baseAddress!) }
    }
    static func send(_ client: UnsafeMutablePointer<relay_client>, _ bytes: [UInt8]) { check(relay_client_send(client, bytes, UInt32(bytes.count)) == 1, "cannot send") }
    static func receive(_ client: UnsafeMutablePointer<relay_client>) -> [UInt8]? {
        var out = [UInt8](repeating: 0, count: 4096)
        let n = relay_client_receive(client, &out)
        return n < 0 ? nil : Array(out.prefix(Int(n)))
    }
    static func socks(_ host: String, _ port: UInt16) -> [UInt8] {
        [5, 1, 0, 5, 1, 0, 3, UInt8(host.utf8.count)] + Array(host.utf8) + [UInt8(port >> 8), UInt8(port & 255)]
    }
    static func sent(_ client: UnsafeMutablePointer<relay_client>) -> Data {
        Data(bytes: client.pointee.sent, count: client.pointee.sent_len)
    }

    static func main() {
        // Cellular is the only way out on an iPhone; here any will do.
        UserDefaults.standard.setVolatileDomain(["upstream": "any"], forName: UserDefaults.argumentDomain)
        let echo = Echo()
        let server = RelayServer(port: 0, link: { LinkStream($0, psk: key) })
        reach(server)
        let port = port(of: server)
        exchange(port, echo)
        turnedAway(port, server, echo)
        recorded(port, server, echo)
        // One each from exchange, turnedAway and recorded: nobody else got out, however late.
        check(echo.count == 3, "\(echo.count) connections reached the internet, not 3")
        namesNoHost(port, server, echo)
        leaves(server, port)
        passwordIsForThisComputer(echo)
        print("PhoneInternetLinkHost: passed")
    }

    static func connects(_ host: String, _ port: Int32) -> Bool {
        var hints = addrinfo(), found: UnsafeMutablePointer<addrinfo>?
        hints.ai_socktype = SOCK_STREAM
        hints.ai_flags = AI_NUMERICHOST
        guard getaddrinfo(host, "\(port)", &hints, &found) == 0, let to = found else { return false }
        defer { freeaddrinfo(found) }
        let s = socket(to.pointee.ai_family, SOCK_STREAM, 0)
        defer { close(s) }
        return Darwin.connect(s, to.pointee.ai_addr, to.pointee.ai_addrlen) == 0
    }

    /// This computer's addresses other than 127.0.0.1.
    static func otherAddresses() -> [String] {
        var head: UnsafeMutablePointer<ifaddrs>?, out = ["::1"]
        guard getifaddrs(&head) == 0, let first = head else { return out }
        defer { freeifaddrs(head) }
        for i in sequence(first: first, next: { $0.pointee.ifa_next }) {
            guard let a = i.pointee.ifa_addr, a.pointee.sa_family == UInt8(AF_INET), i.pointee.ifa_flags & UInt32(IFF_UP) != 0 else { continue }
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            getnameinfo(a, socklen_t(a.pointee.sa_len), &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST)
            if String(cString: host) != "127.0.0.1" { out.append(String(cString: host)) }
        }
        return out
    }

    /// Nothing listens before the relay is told where; then it listens and advertises there alone.
    /// Loopback stands for VioletOS's network, and this computer's other interfaces for any other.
    static func reach(_ server: RelayServer) {
        server.start()
        usleep(300_000)
        check(server.queue.sync { server.counters.boundPort } == nil, "it listens on no network of VioletOS's")
        check(RelayReach(address: "127.0.0.1", interface: "none0") == nil, "an interface that is not there")

        let name = "Violet test \(UUID().uuidString.prefix(8))"
        server.serviceName = name
        server.listen(on: RelayReach(address: "127.0.0.1", interface: "lo0")!)
        let port = port(of: server)
        for address in otherAddresses() { check(!connects(address, port), "it listens on \(address)") }

        final class Seen { var name = "", on: Set<UInt32> = [] }
        let seen = Seen(), queue = DispatchQueue(label: "bonjour")
        seen.name = name
        var browser: DNSServiceRef?
        let started = DNSServiceBrowse(&browser, 0, 0, "_violetrelay._tcp", "local.", { _, _, interface, error, name, _, _, context in
            let seen = Unmanaged<Seen>.fromOpaque(context!).takeUnretainedValue()
            if error == 0, let name, String(cString: name) == seen.name { seen.on.insert(interface) }
        }, Unmanaged.passUnretained(seen).toOpaque())
        check(started == 0 && DNSServiceSetDispatchQueue(browser, queue) == 0, "cannot browse")
        wait("it is not advertised") { queue.sync { !seen.on.isEmpty } }
        // The other interfaces' would come with it: give them a second.
        sleep(1)
        // macOS 15 calls loopback's "local only".
        let here: Set<UInt32> = [if_nametoindex("lo0"), UInt32.max]  // kDNSServiceInterfaceIndexLocalOnly
        check(queue.sync { seen.on }.isSubset(of: here), "it is advertised on interfaces \(queue.sync { seen.on })")
        DNSServiceRefDeallocate(browser)
    }

    /// Away from VioletOS's network the listener and its connections end.
    static func leaves(_ server: RelayServer, _ port: Int32) {
        let client = connect(port)
        check(link(client, key) == RELAY_UP, "no link")
        server.listen(on: nil)
        check(receive(client) == nil, "a connection outlived the network")
        relay_client_close(client)
        wait("it still listens") { !connects("127.0.0.1", port) }
        check(server.queue.sync { server.counters.boundPort } == nil, "it still has a port")
    }

    /// Bytes go through both ways and arrive whole, each end is told, and none of it is readable on the way.
    static func exchange(_ port: Int32, _ echo: Echo) {
        let client = connect(port)
        check(link(client, key) == RELAY_UP, "no link")
        send(client, socks("localhost", echo.port))
        var got: [UInt8] = []
        while got.count < 12, let more = receive(client) { got += more }
        check(Array(got.prefix(4)) == [5, 0, 5, 0], "not connected: \(got)")
        got.removeAll()
        var ended = false
        let data = (0..<300_000).map { UInt8(truncatingIfNeeded: $0 &* 31 >> 3) }
        let reader = Thread {
            while true {
                guard let more = receive(client) else { break }
                if more.isEmpty { ended = true; break }
                got += more
            }
            done.signal()
        }
        reader.start()
        // Records of every size the phone makes.
        var at = 0, size = 1
        while at < data.count {
            let end = min(at + size, data.count)
            send(client, Array(data[at..<end]))
            at = end
            size = size * 3 % 4096 + 1
        }
        send(client, [])
        check(done.wait(timeout: .now() + 20) == .success, "the end did not come back")
        check(got == data, "\(got.count) of \(data.count) bytes came back, or others; \(ended ? "ended" : "cut")")
        check(ended, "the connection was cut, not ended")
        let wire = sent(client)
        check(wire.range(of: Data("localhost".utf8)) == nil, "the host's name was sent in the clear")
        check(wire.range(of: Data(data[1000..<1032])) == nil, "data was sent in the clear")
        relay_client_close(client)
    }
    static let done = DispatchSemaphore(value: 0)

    /// Another code, another version and SOCKS5 alone get nowhere, and both sides can say why.
    static func turnedAway(_ port: Int32, _ server: RelayServer, _ echo: Echo) {
        let before = echo.count
        var client = connect(port)
        check(link(client, Data(repeating: 8, count: 32)) == RELAY_WRONG_CODE, "another code was not refused as one")
        check(problem(server) == .wrongCode, "the app does not know of the other code")
        relay_client_close(client)

        // A VioletOS from before the link: SOCKS5 with a password.
        client = connect(port)
        var answer = [UInt8](repeating: 0, count: 16)
        _ = relay_client_write(client, [5, 1, 2] as [UInt8], 3)
        check(relay_client_read(client, &answer, 16) == 2 && answer[0] == 5 && answer[1] == 0xFF, "an old phone was not refused")
        check(problem(server) == .oldPhone, "the app does not say to update VioletOS")
        relay_client_close(client)

        // SOCKS5 that offers to go without a password is no way round it.
        client = connect(port)
        let request = socks("localhost", echo.port)
        _ = relay_client_write(client, request, request.count)
        check(relay_client_read(client, &answer, 16) == 2 && answer[1] == 0xFF, "SOCKS5 without the link was taken")
        relay_client_close(client)

        // A version to come.
        client = connect(port)
        let next = Array("VRLK".utf8) + [3]
        _ = relay_client_write(client, next, next.count)
        check(relay_client_read(client, &answer, 16) == 6 && Array(answer.prefix(6)) == Array("VRLK".utf8) + [2, 2], "a newer phone was not told")
        check(problem(server) == .oldApp, "the app does not say to update itself")
        relay_client_close(client)
        usleep(200_000)
        check(echo.count == before, "somebody who was turned away reached the internet")

        // The phone gets in again, and nothing is left to say.
        client = connect(port)
        check(link(client, key) == RELAY_UP, "no link")
        send(client, socks("localhost", echo.port))
        check(receive(client) != nil && problem(server) == nil, "the problem stayed after it was solved")
        wait("the phone did not get out") { echo.count == before + 1 }
        relay_client_close(client)
    }

    /// What was recorded opens nothing when it is played again.
    static func recorded(_ port: Int32, _ server: RelayServer, _ echo: Echo) {
        let first = echo.count
        var client = connect(port)
        check(link(client, key) == RELAY_UP, "no link")
        send(client, socks("localhost", echo.port))
        wait("the recorded connection did not get out") { echo.count == first + 1 }
        let tape = sent(client), before = echo.count
        relay_client_close(client)
        client = connect(port)
        _ = tape.withUnsafeBytes { relay_client_write(client, $0.baseAddress!, $0.count) }
        var answer = [UInt8](repeating: 0, count: 256), total = 0
        while true {
            let n = relay_client_read(client, &answer, 256)
            check(n >= 0, "the relay keeps a recording's connection")
            if n == 0 { break }
            total += Int(n)
        }
        check(total <= 54, "a recording got more than the handshake's answer")
        usleep(200_000)
        check(echo.count == before, "a recording reached the internet")
        relay_client_close(client)
    }

    /// What VioletOS visits is in no public log line and in no error the app keeps.
    static func namesNoHost(_ port: Int32, _ server: RelayServer, _ echo: Echo) {
        let errors = server.queue.sync { server.counters.recentErrors.count }
        // One that nobody listens for, and one that is reset.
        for (to, data) in [(UInt16(1), nil), (echo.port, Array("reset".utf8))] {
            let client = connect(port)
            check(link(client, key) == RELAY_UP, "no link")
            send(client, socks("localhost", to))
            if let data { send(client, data) }
            while let more = receive(client), !more.isEmpty {}
            relay_client_close(client)
        }
        wait("no two errors") { server.queue.sync { server.counters.recentErrors.count } >= errors + 2 }
        let kept = server.queue.sync { server.counters.recentErrors + [server.counters.lastError ?? ""] }
        for line in kept { check(!line.contains("localhost"), "an error names a host: \(line)") }

        let store = try! OSLogStore(scope: .currentProcessIdentifier)
        let lines = try! store.getEntries(matching: NSPredicate(format: "subsystem == 'com.immortal.violet.relay'")).map(\.composedMessage)
        check(lines.contains { $0.hasPrefix("connected ") } && lines.contains { $0.hasPrefix("connect: ") }
              && lines.contains { $0.hasPrefix("receive error") }, "the log misses what this looks for: \(lines)")
        for line in lines { check(!line.contains("localhost"), "the public log names a host: \(line)") }
    }

    /// The Mac's own relay keeps its password, on loopback. The link's first byte ends the connection there as it
    /// did in Violet Relay 1.0: without a word, which the phone takes as "update Violet Relay" (client.c).
    static func passwordIsForThisComputer(_ echo: Echo) {
        let server = RelayServer(loopbackPort: 0, username: "violet", password: "secret")
        server.start()
        let port = port(of: server)
        var answer = [UInt8](repeating: 0, count: 64)
        var client = connect(port)
        check(link(client, key) == RELAY_SILENT, "a link where there is none")
        relay_client_close(client)
        for (password, taken) in [("secret", true), ("violet-dev", false), ("", false)] {
            client = connect(port)
            let login: [UInt8] = [5, 1, 2, 1, 6] + Array("violet".utf8) + [UInt8(password.utf8.count)] + Array(password.utf8)
            _ = relay_client_write(client, login, login.count)
            var got: [UInt8] = []
            while got.count < 4 {
                let n = relay_client_read(client, &answer, 64)
                if n <= 0 { break }
                got += answer.prefix(Int(n))
            }
            check(got == [5, 2, 1, taken ? 0 : 1], "password '\(password)': \(got)")
            relay_client_close(client)
        }
        server.stop()
    }
}
