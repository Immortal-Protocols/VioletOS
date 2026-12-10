// Non-blocking Unix domain socket QMP client with monotonic deadlines (sleep/wake safe).
// Pure Darwin + Foundation so standalone host tests can compile it without AppKit.
import Darwin
import Foundation

enum EmulatorQMP {
    /// Gracefully ask QEMU to quit via QMP.
    static func quit(socketURL: URL, timeout: TimeInterval = 1.5) -> Bool {
        guard let result = runCommand(
            command: "quit",
            socketURL: socketURL,
            timeout: timeout,
            acceptCleanEOFOnCommand: true
        ) else {
            return false
        }
        return result.ok
    }

    /// Issue a hard machine reset (`system_reset`) via QMP.
    static func systemReset(socketURL: URL, timeout: TimeInterval = 3.0) -> Bool {
        runCommand(command: "system_reset", socketURL: socketURL, timeout: timeout)?.ok ?? false
    }

    /// Pause vCPUs (`stop`) via QMP.
    static func stop(socketURL: URL, timeout: TimeInterval = 2.0) -> Bool {
        runCommand(command: "stop", socketURL: socketURL, timeout: timeout)?.ok ?? false
    }

    /// Resume vCPUs (`cont`) via QMP.
    static func cont(socketURL: URL, timeout: TimeInterval = 2.0) -> Bool {
        runCommand(command: "cont", socketURL: socketURL, timeout: timeout)?.ok ?? false
    }

    /// Query QEMU run state (`"running"`, `"paused"`, etc.) via `query-status`.
    static func queryStatus(socketURL: URL, timeout: TimeInterval = 2.0) -> String? {
        guard let result = runCommand(command: "query-status", socketURL: socketURL, timeout: timeout),
              result.ok,
              let ret = result.payload as? [String: Any] else {
            return nil
        }
        return ret["status"] as? String
    }

    private struct CommandResult {
        let ok: Bool
        let payload: Any?
    }

    private static func runCommand(
        command: String,
        socketURL: URL,
        timeout: TimeInterval,
        acceptCleanEOFOnCommand: Bool = false
    ) -> CommandResult? {
        let clampedTimeout = max(0.05, timeout)
        let deadline = DispatchTime.now() + clampedTimeout

        let fd = connectNonBlocking(socketURL: socketURL, deadline: deadline)
        guard fd >= 0 else { return nil }
        defer { Darwin.close(fd) }

        var reader = LineReader(fd: fd)

        // 1. Read QMP banner greeting.
        guard let greeting = readJSONLine(reader: &reader, deadline: deadline),
              greeting["QMP"] != nil else {
            return nil
        }

        // 2. Enter QMP command mode.
        guard sendJSONLine(["execute": "qmp_capabilities"], fd: fd, deadline: deadline),
              let capsReply = readCommandReply(reader: &reader, deadline: deadline),
              capsReply["return"] != nil else {
            return nil
        }

        // 3. Execute target command.
        guard sendJSONLine(["execute": command], fd: fd, deadline: deadline) else {
            return nil
        }
        if let reply = readCommandReply(reader: &reader, deadline: deadline) {
            if let ret = reply["return"] {
                return CommandResult(ok: true, payload: ret)
            }
            return CommandResult(ok: false, payload: reply["error"])
        }
        if acceptCleanEOFOnCommand && reader.sawCleanEOF {
            return CommandResult(ok: true, payload: nil)
        }
        return nil
    }

    private static func connectNonBlocking(socketURL: URL, deadline: DispatchTime) -> Int32 {
        let pathBytes = Array(socketURL.path.utf8)
        var addr = sockaddr_un()
        let maxPathBytes = MemoryLayout.size(ofValue: addr.sun_path)
        guard !pathBytes.isEmpty, pathBytes.count < maxPathBytes else {
            return -1
        }
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        addr.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.initializeMemory(as: UInt8.self, repeating: 0)
            for (idx, byte) in pathBytes.enumerated() {
                raw[idx] = byte
            }
        }

        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return -1 }

        _ = Darwin.fcntl(fd, F_SETFD, FD_CLOEXEC)
        var one: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
        let flags = Darwin.fcntl(fd, F_GETFL, 0)
        guard flags >= 0, Darwin.fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0 else {
            Darwin.close(fd)
            return -1
        }

        let rc = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.connect(fd, sa, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        if rc == 0 {
            return fd
        }
        if errno != EINPROGRESS && errno != EINTR {
            Darwin.close(fd)
            return -1
        }
        guard waitReady(fd: fd, events: Int16(POLLOUT), deadline: deadline) else {
            Darwin.close(fd)
            return -1
        }
        var sockErr: Int32 = 0
        var errLen = socklen_t(MemoryLayout<Int32>.size)
        if getsockopt(fd, SOL_SOCKET, SO_ERROR, &sockErr, &errLen) != 0 || sockErr != 0 {
            Darwin.close(fd)
            return -1
        }
        return fd
    }

    private static func waitReady(fd: Int32, events: Int16, deadline: DispatchTime) -> Bool {
        while true {
            let nowNs = DispatchTime.now().uptimeNanoseconds
            let endNs = deadline.uptimeNanoseconds
            if nowNs >= endNs { return false }
            let remMs = Int32(min((endNs - nowNs) / 1_000_000 + 1, UInt64(Int32.max)))
            var pfd = pollfd(fd: fd, events: events, revents: 0)
            let rc = Darwin.poll(&pfd, 1, remMs)
            if rc > 0 {
                let mask = events | Int16(POLLERR) | Int16(POLLHUP) | Int16(POLLNVAL)
                return (pfd.revents & mask) != 0
            }
            if rc == 0 { return false }
            if errno != EINTR { return false }
        }
    }

    private static func sendJSONLine(_ obj: [String: Any], fd: Int32, deadline: DispatchTime) -> Bool {
        guard var data = try? JSONSerialization.data(withJSONObject: obj) else { return false }
        data.append(0x0D)
        data.append(0x0A)
        return data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return true }
            var sent = 0
            while sent < raw.count {
                let n = Darwin.send(fd, base.advanced(by: sent), raw.count - sent, 0)
                if n > 0 {
                    sent += n
                    continue
                }
                if n < 0 && errno == EINTR {
                    continue
                }
                if n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK) {
                    if !waitReady(fd: fd, events: Int16(POLLOUT), deadline: deadline) {
                        return false
                    }
                    continue
                }
                return false
            }
            return true
        }
    }

    private static func readCommandReply(reader: inout LineReader, deadline: DispatchTime) -> [String: Any]? {
        while let dict = readJSONLine(reader: &reader, deadline: deadline) {
            if dict["return"] != nil || dict["error"] != nil {
                return dict
            }
            // Skip asynchronous QMP event lines while waiting for our command response.
        }
        return nil
    }

    private static func readJSONLine(reader: inout LineReader, deadline: DispatchTime) -> [String: Any]? {
        guard let lineData = reader.readLine(deadline: deadline) else { return nil }
        return try? JSONSerialization.jsonObject(with: lineData) as? [String: Any]
    }

    private struct LineReader {
        let fd: Int32
        var buffer = Data()
        var sawCleanEOF = false

        mutating func readLine(deadline: DispatchTime) -> Data? {
            var tmp = [UInt8](repeating: 0, count: 4096)
            while true {
                if let nl = buffer.firstIndex(of: 0x0A) {
                    let line = Data(buffer[..<nl])
                    buffer.removeSubrange(...nl)
                    return line
                }
                if buffer.count > 256 * 1024 {
                    return nil
                }
                let n = Darwin.recv(fd, &tmp, tmp.count, 0)
                if n > 0 {
                    buffer.append(contentsOf: tmp[0..<n])
                    continue
                }
                if n == 0 {
                    sawCleanEOF = true
                    return nil
                }
                if errno == EINTR {
                    continue
                }
                if errno == EAGAIN || errno == EWOULDBLOCK {
                    if !EmulatorQMP.waitReady(fd: fd, events: Int16(POLLIN), deadline: deadline) {
                        return nil
                    }
                    continue
                }
                return nil
            }
        }
    }
}
