// Pure Swift loopback WebSocket + HTTP-poll relay matching tools/chariot-relay/relay.py.
// Runs in-process inside Violet Agent so pairing and communicating with the bundled
// VioletOS emulator requires zero Python and zero external processes.
import CryptoKit
import Darwin
import Foundation

final class LocalRelayServer {
    private static let wsGUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
    private static let maxMessage = 1 << 20
    private static let pollWaitSeconds: TimeInterval = 8

    private protocol RoomPeer: AnyObject {
        var room: String { get }
        var role: String { get }
        var isClosed: Bool { get }
        func send(opcode: UInt8, payload: Data)
        func close()
    }

    private final class WSConn: RoomPeer {
        let fd: Int32
        let room: String
        let role: String
        private let sendLock = NSLock()
        private var _closed = false

        var isClosed: Bool {
            sendLock.lock()
            defer { sendLock.unlock() }
            return _closed
        }

        init(fd: Int32, room: String, role: String) {
            self.fd = fd
            self.room = room
            self.role = role
        }

        func send(opcode: UInt8, payload: Data) {
            var frame = Data()
            frame.append(0x80 | opcode)
            let n = payload.count
            if n < 126 {
                frame.append(UInt8(n))
            } else if n < 65536 {
                frame.append(126)
                frame.append(UInt8((n >> 8) & 0xFF))
                frame.append(UInt8(n & 0xFF))
            } else {
                frame.append(127)
                var be = UInt64(n).bigEndian
                withUnsafeBytes(of: &be) { frame.append(contentsOf: $0) }
            }
            frame.append(payload)

            sendLock.lock()
            defer { sendLock.unlock() }
            guard !_closed else { return }
            if !LocalRelayServer.writeAll(fd: fd, data: frame) {
                _closed = true
                Darwin.shutdown(fd, SHUT_RDWR)
            }
        }

        func close() {
            sendLock.lock()
            if _closed {
                sendLock.unlock()
                return
            }
            _closed = true
            sendLock.unlock()
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
        }
    }

    private final class PollConn: RoomPeer {
        let room: String
        let role: String
        let id: String
        private let cond = NSCondition()
        private var queue: [(UInt8, Data)] = []
        private var _closed = false
        var lastSeen = Date()
        var waiting = 0

        var isClosed: Bool {
            cond.lock()
            defer { cond.unlock() }
            return _closed
        }

        init(room: String, role: String, id: String) {
            self.room = room
            self.role = role
            self.id = id
        }

        func send(opcode: UInt8, payload: Data) {
            cond.lock()
            if !_closed {
                queue.append((opcode, payload))
                cond.broadcast()
            }
            cond.unlock()
        }

        func close() {
            cond.lock()
            _closed = true
            cond.broadcast()
            cond.unlock()
        }

        func take(waitSeconds: TimeInterval) -> (Data, Bool) {
            cond.lock()
            defer { cond.unlock() }
            waiting += 1
            let deadline = Date().addingTimeInterval(waitSeconds)
            while queue.isEmpty && !_closed && Date() < deadline {
                cond.wait(until: deadline)
            }
            waiting -= 1
            lastSeen = Date()
            var out = Data()
            var total = 0
            while !queue.isEmpty && total < LocalRelayServer.maxMessage {
                let (op, data) = queue.removeFirst()
                out.append(op)
                var lenBE = UInt32(data.count).bigEndian
                withUnsafeBytes(of: &lenBE) { out.append(contentsOf: $0) }
                out.append(data)
                total += data.count
            }
            return (out, _closed)
        }
    }

    private let lock = NSLock()
    private var rooms: [String: [String: RoomPeer]] = [:]
    private var listenFD: Int32 = -1
    private var stopped = false
    private(set) var port: UInt16 = 0

    func start() throws -> UInt16 {
        lock.lock()
        defer { lock.unlock() }
        guard listenFD < 0 else { return port }

        let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        var one: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, socklen_t(MemoryLayout<Int32>.size))
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))

        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = 0
        addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))

        let bindRes = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bindRes == 0 else {
            let err = errno
            Darwin.close(fd)
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EADDRINUSE)
        }
        guard Darwin.listen(fd, 64) == 0 else {
            let err = errno
            Darwin.close(fd)
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EIO)
        }

        var bound = sockaddr_in()
        var len = socklen_t(MemoryLayout<sockaddr_in>.size)
        let nameRes = withUnsafeMutablePointer(to: &bound) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.getsockname(fd, $0, &len)
            }
        }
        guard nameRes == 0 else {
            let err = errno
            Darwin.close(fd)
            throw POSIXError(POSIXErrorCode(rawValue: err) ?? .EIO)
        }

        let boundPort = UInt16(bigEndian: bound.sin_port)
        listenFD = fd
        port = boundPort
        stopped = false

        let acceptThread = Thread { [weak self] in
            self?.acceptLoop(fd: fd)
        }
        acceptThread.name = "violet.local-relay.accept"
        acceptThread.start()

        return boundPort
    }

    func stop() {
        lock.lock()
        stopped = true
        let fd = listenFD
        listenFD = -1
        port = 0
        let allPeers = rooms.values.flatMap(\.values)
        rooms.removeAll()
        lock.unlock()

        if fd >= 0 {
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
        }
        for peer in allPeers {
            peer.close()
        }
    }

    private func acceptLoop(fd: Int32) {
        while true {
            var clientAddr = sockaddr_in()
            var clientLen = socklen_t(MemoryLayout<sockaddr_in>.size)
            let client = withUnsafeMutablePointer(to: &clientAddr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    Darwin.accept(fd, $0, &clientLen)
                }
            }
            if client < 0 {
                if errno == EINTR { continue }
                break
            }
            var one: Int32 = 1
            setsockopt(client, IPPROTO_TCP, TCP_NODELAY, &one, socklen_t(MemoryLayout<Int32>.size))
            setsockopt(client, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
            let t = Thread { [weak self] in
                self?.serve(fd: client)
            }
            t.name = "violet.local-relay.client"
            t.start()
        }
    }

    private func join(_ conn: RoomPeer) {
        lock.lock()
        var slot = rooms[conn.room] ?? [:]
        let old = slot[conn.role]
        slot[conn.role] = conn
        rooms[conn.room] = slot
        let otherRole = conn.role == "phone" ? "mac" : "phone"
        let other = slot[otherRole]
        lock.unlock()

        old?.close()
        if let other, !other.isClosed {
            let up = Data("{\"peer\":\"up\"}".utf8)
            conn.send(opcode: 1, payload: up)
            other.send(opcode: 1, payload: up)
        }
    }

    private func leave(_ conn: RoomPeer) {
        lock.lock()
        var peer: RoomPeer?
        if var slot = rooms[conn.room], slot[conn.role] === conn {
            slot.removeValue(forKey: conn.role)
            let otherRole = conn.role == "phone" ? "mac" : "phone"
            peer = slot[otherRole]
            if slot.isEmpty {
                rooms.removeValue(forKey: conn.room)
            } else {
                rooms[conn.room] = slot
            }
        }
        lock.unlock()

        if let peer, !peer.isClosed {
            peer.send(opcode: 1, payload: Data("{\"peer\":\"down\"}".utf8))
        }
    }

    private func forward(from conn: RoomPeer, data: Data) {
        lock.lock()
        let otherRole = conn.role == "phone" ? "mac" : "phone"
        let peer = rooms[conn.room]?[otherRole]
        lock.unlock()
        if let peer, !peer.isClosed {
            peer.send(opcode: 2, payload: data)
        }
    }

    private func serve(fd: Int32) {
        var tv = timeval(tv_sec: 60, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))

        var head = Data()
        let sep = Data("\r\n\r\n".utf8)
        var buf = [UInt8](repeating: 0, count: 4096)
        while head.range(of: sep) == nil {
            let n = Darwin.recv(fd, &buf, buf.count, 0)
            if n <= 0 || head.count + n > 16384 {
                Darwin.close(fd)
                return
            }
            head.append(contentsOf: buf[0..<n])
        }
        guard let range = head.range(of: sep) else {
            Darwin.close(fd)
            return
        }
        let headerPart = String(decoding: head[..<range.lowerBound], as: UTF8.self)
        let trailing = Data(head[range.upperBound...])
        let lines = headerPart.components(separatedBy: "\r\n")
        guard let requestLine = lines.first else {
            Darwin.close(fd)
            return
        }
        let parts = requestLine.split(separator: " ")
        guard parts.count >= 2 else {
            Darwin.close(fd)
            return
        }
        let method = String(parts[0])
        let path = String(parts[1])
        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            if let idx = line.firstIndex(of: ":") {
                let k = line[..<idx].trimmingCharacters(in: .whitespaces).lowercased()
                let v = line[line.index(after: idx)...].trimmingCharacters(in: .whitespaces)
                headers[k] = v
            }
        }

        if path == "/health" || path == "/" {
            lock.lock()
            let roomCount = rooms.count
            lock.unlock()
            let body = Data("{\"ok\":true,\"rooms\":\(roomCount)}".utf8)
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: \(body.count)\r\nConnection: close\r\n\r\n"
            _ = Self.writeAll(fd: fd, data: Data(resp.utf8) + body)
            Darwin.close(fd)
            return
        }

        if let (kind, room, role, cid) = parsePollPath(path) {
            var body = trailing
            let want = Int(headers["content-length"] ?? "0") ?? 0
            if want > Self.maxMessage * 2 {
                Darwin.close(fd)
                return
            }
            while body.count < want {
                let n = Darwin.recv(fd, &buf, buf.count, 0)
                if n <= 0 {
                    Darwin.close(fd)
                    return
                }
                body.append(contentsOf: buf[0..<n])
            }
            handlePoll(fd: fd, kind: kind, room: room, role: role, cid: cid, body: body)
            Darwin.close(fd)
            return
        }

        guard method == "GET",
              let (room, role) = parsePipePath(path),
              let wsKey = headers["sec-websocket-key"],
              (headers["upgrade"] ?? "").lowercased().contains("websocket") else {
            let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            _ = Self.writeAll(fd: fd, data: Data(resp.utf8))
            Darwin.close(fd)
            return
        }

        let acceptHash = Insecure.SHA1.hash(data: Data((wsKey + Self.wsGUID).utf8))
        let accept = Data(acceptHash).base64EncodedString()
        let upgrade = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: \(accept)\r\n\r\n"
        guard Self.writeAll(fd: fd, data: Data(upgrade.utf8)) else {
            Darwin.close(fd)
            return
        }

        let conn = WSConn(fd: fd, room: room, role: role)
        join(conn)

        var reader = BufferedReader(fd: fd, initial: trailing)
        var message = Data()
        var messageOpcode: UInt8 = 0
        while let (opcode, fin, payload) = readWSFrame(from: &reader) {
            if opcode == 8 { break }
            if opcode == 9 {
                conn.send(opcode: 10, payload: payload)
                continue
            }
            if opcode == 10 { continue }
            if opcode != 0 {
                messageOpcode = opcode
            }
            message.append(payload)
            if message.count > Self.maxMessage { break }
            if fin {
                if messageOpcode == 2 {
                    forward(from: conn, data: message)
                }
                message.removeAll(keepingCapacity: true)
                messageOpcode = 0
            }
        }
        conn.close()
        leave(conn)
    }

    private func handlePoll(fd: Int32, kind: String, room: String, role: String, cid: String, body: Data) {
        lock.lock()
        let existing = rooms[room]?[role] as? PollConn
        lock.unlock()

        let conn: PollConn
        if let existing, existing.id == cid, !existing.isClosed {
            conn = existing
        } else {
            conn = PollConn(room: room, role: role, id: cid)
            join(conn)
        }

        let out: Data
        if kind == "send" {
            var at = 0
            while at + 5 <= body.count {
                let op = body[at]
                let n = (Int(body[at + 1]) << 24) | (Int(body[at + 2]) << 16) | (Int(body[at + 3]) << 8) | Int(body[at + 4])
                guard n >= 0, at + 5 + n <= body.count else { break }
                if op == 2 {
                    forward(from: conn, data: Data(body[(at + 5)..<(at + 5 + n)]))
                }
                at += 5 + n
            }
            out = Data()
        } else {
            let (taken, closed) = conn.take(waitSeconds: Self.pollWaitSeconds)
            if closed && taken.isEmpty {
                let gone = "HTTP/1.1 410 Gone\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                _ = Self.writeAll(fd: fd, data: Data(gone.utf8))
                return
            }
            out = taken
        }
        let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nContent-Length: \(out.count)\r\nConnection: close\r\n\r\n"
        _ = Self.writeAll(fd: fd, data: Data(resp.utf8) + out)
    }

    private func parsePipePath(_ path: String) -> (String, String)? {
        guard path.hasPrefix("/v1/pipe/") else { return nil }
        let rest = path.dropFirst("/v1/pipe/".count)
        guard let q = rest.firstIndex(of: "?") else { return nil }
        let room = String(rest[..<q])
        guard room.count == 32, room.utf8.allSatisfy(Self.isLowerHex) else { return nil }
        let query = String(rest[rest.index(after: q)...])
        guard query == "role=phone" || query == "role=mac" else { return nil }
        return (room, String(query.dropFirst("role=".count)))
    }

    private func parsePollPath(_ path: String) -> (String, String, String, String)? {
        let kind: String
        let prefix: String
        if path.hasPrefix("/v1/send/") {
            kind = "send"
            prefix = "/v1/send/"
        } else if path.hasPrefix("/v1/recv/") {
            kind = "recv"
            prefix = "/v1/recv/"
        } else {
            return nil
        }
        let rest = path.dropFirst(prefix.count)
        guard let q = rest.firstIndex(of: "?") else { return nil }
        let room = String(rest[..<q])
        guard room.count == 32, room.utf8.allSatisfy(Self.isLowerHex) else { return nil }
        let query = rest[rest.index(after: q)...].split(separator: "&")
        var role: String?
        var cid: String?
        for item in query {
            if item.hasPrefix("role=") { role = String(item.dropFirst(5)) }
            else if item.hasPrefix("id=") { cid = String(item.dropFirst(3)) }
        }
        guard let role, role == "phone" || role == "mac",
              let cid, (8...32).contains(cid.count), cid.utf8.allSatisfy(Self.isLowerHex) else {
            return nil
        }
        return (kind, room, role, cid)
    }

    private static func isLowerHex(_ b: UInt8) -> Bool {
        (48...57).contains(b) || (97...102).contains(b)
    }

    private struct BufferedReader {
        let fd: Int32
        var buffer: Data
        var offset: Int = 0

        init(fd: Int32, initial: Data) {
            self.fd = fd
            self.buffer = initial
        }

        mutating func readExact(_ count: Int) -> Data? {
            if count == 0 { return Data() }
            var out = Data()
            out.reserveCapacity(count)
            while out.count < count {
                if offset < buffer.count {
                    let take = min(count - out.count, buffer.count - offset)
                    out.append(buffer[offset..<(offset + take)])
                    offset += take
                    if offset == buffer.count {
                        buffer.removeAll(keepingCapacity: true)
                        offset = 0
                    }
                } else {
                    var tmp = [UInt8](repeating: 0, count: max(4096, count - out.count))
                    let n = Darwin.recv(fd, &tmp, tmp.count, 0)
                    if n <= 0 { return nil }
                    buffer.append(contentsOf: tmp[0..<n])
                }
            }
            return out
        }
    }

    private func readWSFrame(from reader: inout BufferedReader) -> (UInt8, Bool, Data)? {
        guard let head = reader.readExact(2) else { return nil }
        let fin = (head[0] & 0x80) != 0
        let opcode = head[0] & 0x0F
        let masked = (head[1] & 0x80) != 0
        var length = UInt64(head[1] & 0x7F)
        if length == 126 {
            guard let ext = reader.readExact(2) else { return nil }
            length = (UInt64(ext[0]) << 8) | UInt64(ext[1])
        } else if length == 127 {
            guard let ext = reader.readExact(8) else { return nil }
            length = ext.reduce(UInt64(0)) { ($0 << 8) | UInt64($1) }
        }
        guard length <= UInt64(Self.maxMessage) else { return nil }
        let mask = masked ? reader.readExact(4) : nil
        if masked && mask == nil { return nil }
        guard var payload = reader.readExact(Int(length)) else { return nil }
        if let mask {
            for i in 0..<payload.count {
                payload[i] ^= mask[i & 3]
            }
        }
        return (opcode, fin, payload)
    }

    private static func writeAll(fd: Int32, data: Data) -> Bool {
        data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return true }
            var sent = 0
            while sent < raw.count {
                let n = Darwin.send(fd, base.advanced(by: sent), raw.count - sent, 0)
                if n <= 0 {
                    if n < 0 && errno == EINTR { continue }
                    return false
                }
                sent += n
            }
            return true
        }
    }
}
