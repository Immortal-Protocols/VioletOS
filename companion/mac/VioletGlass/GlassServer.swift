import Darwin
import Foundation
import zlib

// MARK: - HTTP Request / Response Types

private struct HTTPRequest {
    let method: String
    let path: String
    let version: String
    let query: [String: String]
    let headers: [String: String]
    let body: Data

    var acceptsGzip: Bool {
        guard let ae = headers["accept-encoding"] else { return false }
        return ae.lowercased().contains("gzip")
    }

    var wantsKeepAlive: Bool {
        if let conn = headers["connection"]?.lowercased() {
            if conn.contains("close") { return false }
            if conn.contains("keep-alive") { return true }
        }
        return version != "HTTP/1.0"
    }
}

private struct HTTPResponse {
    let status: Int
    let reason: String
    let contentType: String
    let body: Data
    let compressible: Bool
    let extraHeaders: [(String, String)]

    init(
        status: Int,
        reason: String,
        contentType: String,
        body: Data,
        compressible: Bool,
        extraHeaders: [(String, String)] = []
    ) {
        self.status = status
        self.reason = reason
        self.contentType = contentType
        self.body = body
        self.compressible = compressible
        self.extraHeaders = extraHeaders
    }

    static func json(_ status: Int, _ reason: String, body: Data) -> HTTPResponse {
        HTTPResponse(status: status, reason: reason, contentType: "application/json; charset=utf-8", body: body, compressible: true)
    }

    static func error(_ status: Int, _ reason: String, code: String, detail: String? = nil) -> HTTPResponse {
        var obj: [String: Any] = ["error": code]
        if let d = detail { obj["detail"] = d }
        let data = (try? JSONSerialization.data(withJSONObject: obj, options: [])) ?? Data("{\"error\":\"internal\"}".utf8)
        return json(status, reason, body: data)
    }
}

// MARK: - Request Payloads

private struct OpenRequest: Decodable {
    let session: String
    let url: String
    let w: Int?
    let h: Int?
    let dpr: Double?
    let mode: String?
    let dark: Bool?
}

private struct TapRequest: Decodable {
    let session: String
    let x: Double
    let y: Double
    let scroll_y: Double?
}

private struct ScrollRequest: Decodable {
    let session: String
    let scroll_y: Double
}

private struct ScrollFrameRequest: Decodable {
    let session: String
    let scroll_y: Double
    let quality: String?
    let codec: String?
    let keyframe: Bool?
}

private struct RefreshRequest: Decodable {
    let session: String
}

private struct InputRequest: Decodable {
    let session: String
    let id: String
    let value: String
    let submit: Bool?
}

private struct CloseRequest: Decodable {
    let session: String
}

// MARK: - RFC 1952 Gzip Compression (via system libz)

private func gzipCompress(_ input: Data) -> Data? {
    guard !input.isEmpty else { return Data() }
    var stream = z_stream()
    let initStatus = deflateInit2_(
        &stream,
        Z_DEFAULT_COMPRESSION,
        Z_DEFLATED,
        MAX_WBITS + 16, // +16 writes standard RFC 1952 gzip header + CRC32 trailer
        MAX_MEM_LEVEL,
        Z_DEFAULT_STRATEGY,
        ZLIB_VERSION,
        Int32(MemoryLayout<z_stream>.size)
    )
    guard initStatus == Z_OK else { return nil }
    defer { deflateEnd(&stream) }

    var output = Data(count: max(128, input.count / 2 + 64))
    var totalOut = 0

    let status: Int32 = input.withUnsafeBytes { rawIn in
        guard let inPtr = rawIn.bindMemory(to: Bytef.self).baseAddress else { return Z_DATA_ERROR }
        stream.next_in = UnsafeMutablePointer(mutating: inPtr)
        stream.avail_in = uInt(input.count)

        var ret: Int32 = Z_OK
        repeat {
            if totalOut >= output.count {
                output.count += max(1024, output.count / 2)
            }
            let currentOut = totalOut
            let avail = output.count - currentOut
            ret = output.withUnsafeMutableBytes { rawOut in
                guard let outBase = rawOut.bindMemory(to: Bytef.self).baseAddress else { return Z_MEM_ERROR }
                stream.next_out = outBase.advanced(by: currentOut)
                stream.avail_out = uInt(avail)
                return deflate(&stream, Z_FINISH)
            }
            totalOut = Int(stream.total_out)
        } while ret == Z_OK
        return ret
    }

    guard status == Z_STREAM_END else { return nil }
    output.count = totalOut
    return output
}

// MARK: - Constant-Time Token Check

private func constantTimeEquals(_ a: String, _ b: String) -> Bool {
    let aBytes = Array(a.utf8)
    let bBytes = Array(b.utf8)
    if aBytes.count != bBytes.count { return false }
    var diff: UInt8 = 0
    for i in 0..<aBytes.count {
        diff |= aBytes[i] ^ bBytes[i]
    }
    return diff == 0
}

// MARK: - Glass HTTP/1.1 Server

final class GlassServer {
    let bindAddress: String
    let port: UInt16
    private(set) var boundPort: UInt16
    let authToken: String?
    let ssrfGuard: SSRFGuard
    let sessionManager: GlassSessionManager

    private var listenFd: Int32 = -1
    private var running: Bool = false
    private let acceptQueue = DispatchQueue(label: "violet.glass.accept", qos: .userInitiated)
    private let sessionLock = NSLock()
    private var sessionQueues: [String: DispatchQueue] = [:]
    private var sessionOpenEpochs: [String: UInt64] = [:]

    init(
        bindAddress: String,
        port: UInt16,
        authToken: String?,
        ssrfGuard: SSRFGuard,
        sessionManager: GlassSessionManager
    ) {
        self.bindAddress = bindAddress
        self.port = port
        self.boundPort = port
        self.authToken = authToken
        self.ssrfGuard = ssrfGuard
        self.sessionManager = sessionManager
    }

    func start() throws {
        signal(SIGPIPE, SIG_IGN)

        let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw NSError(domain: NSPOSIXErrorDomain, code: Int(errno), userInfo: [NSLocalizedDescriptionKey: "socket() failed"])
        }

        var reuse: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, socklen_t(MemoryLayout<Int32>.size))

        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = port.bigEndian

        let bindIP = (bindAddress == "localhost") ? "127.0.0.1" : bindAddress
        guard inet_pton(AF_INET, bindIP, &addr.sin_addr) == 1 else {
            Darwin.close(fd)
            throw NSError(domain: "VioletGlass", code: 1, userInfo: [NSLocalizedDescriptionKey: "Invalid IPv4 bind address: \(bindAddress)"])
        }

        let bindResult = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bindResult == 0 else {
            let err = errno
            Darwin.close(fd)
            throw NSError(domain: NSPOSIXErrorDomain, code: Int(err), userInfo: [NSLocalizedDescriptionKey: "bind(\(bindIP):\(port)) failed: \(String(cString: strerror(err)))"])
        }

        guard Darwin.listen(fd, 64) == 0 else {
            let err = errno
            Darwin.close(fd)
            throw NSError(domain: NSPOSIXErrorDomain, code: Int(err), userInfo: [NSLocalizedDescriptionKey: "listen() failed"])
        }

        var bound = sockaddr_in()
        var boundLen = socklen_t(MemoryLayout<sockaddr_in>.size)
        let gsRes = withUnsafeMutablePointer(to: &bound) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.getsockname(fd, $0, &boundLen)
            }
        }
        guard gsRes == 0 else {
            let err = errno
            Darwin.close(fd)
            throw NSError(domain: NSPOSIXErrorDomain, code: Int(err), userInfo: [NSLocalizedDescriptionKey: "getsockname() failed"])
        }
        self.boundPort = UInt16(bigEndian: bound.sin_port)

        self.listenFd = fd
        self.running = true

        acceptQueue.async { [weak self] in
            self?.acceptLoop()
        }
    }

    func stop() {
        running = false
        if listenFd >= 0 {
            Darwin.shutdown(listenFd, SHUT_RDWR)
            Darwin.close(listenFd)
            listenFd = -1
        }
    }

    private func queueForSession(_ id: String) -> DispatchQueue {
        sessionLock.lock()
        defer { sessionLock.unlock() }
        if let q = sessionQueues[id] { return q }
        let q = DispatchQueue(label: "violet.glass.session.\(id)", qos: .userInitiated)
        sessionQueues[id] = q
        return q
    }

    private func removeQueueForSession(_ id: String) {
        sessionLock.lock()
        sessionQueues.removeValue(forKey: id)
        sessionLock.unlock()
    }

    private func nextOpenEpoch(for id: String) -> UInt64 {
        sessionLock.lock()
        defer { sessionLock.unlock() }
        if sessionOpenEpochs.count > 256 {
            sessionOpenEpochs = sessionOpenEpochs.filter { sessionQueues[$0.key] != nil }
        }
        let next = (sessionOpenEpochs[id] ?? 0) &+ 1
        sessionOpenEpochs[id] = next
        return next
    }

    private func currentOpenEpoch(for id: String) -> UInt64 {
        sessionLock.lock()
        defer { sessionLock.unlock() }
        return sessionOpenEpochs[id] ?? 0
    }

    private func acceptLoop() {
        while running && listenFd >= 0 {
            var clientAddr = sockaddr_in()
            var clientLen = socklen_t(MemoryLayout<sockaddr_in>.size)
            let clientFd = withUnsafeMutablePointer(to: &clientAddr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    Darwin.accept(listenFd, $0, &clientLen)
                }
            }
            if clientFd < 0 {
                if !running { break }
                if errno == EINTR { continue }
                usleep(10_000)
                continue
            }

            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.handleClient(fd: clientFd)
            }
        }
    }

    private func handleClient(fd: Int32) {
        defer { Darwin.close(fd) }

        var rcvTv = timeval(tv_sec: 30, tv_usec: 0)
        var sndTv = timeval(tv_sec: 15, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &rcvTv, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &sndTv, socklen_t(MemoryLayout<timeval>.size))
        var noSigPipe: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
        var noDelay: Int32 = 1
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &noDelay, socklen_t(MemoryLayout<Int32>.size))

        let maxRequestsPerConn = 200
        var pendingBuffer = Data()
        for reqIndex in 0..<maxRequestsPerConn {
            guard let request = readHTTPRequest(fd: fd, buffer: &pendingBuffer) else {
                break
            }
            let keepAlive = request.wantsKeepAlive && (reqIndex + 1 < maxRequestsPerConn)
            let response = route(request: request)
            let wroteOk = writeHTTPResponse(fd: fd, response: response, allowGzip: request.acceptsGzip, keepAlive: keepAlive)
            if !wroteOk || !keepAlive {
                break
            }
        }
    }

    private func readHTTPRequest(fd: Int32, buffer: inout Data) -> HTTPRequest? {
        let maxHeaderBytes = 16 * 1024
        let maxBodyBytes = 128 * 1024
        var chunk = [UInt8](repeating: 0, count: 4096)
        let separator = Data([13, 10, 13, 10]) // \r\n\r\n

        var headerRange: Range<Data.Index>? = buffer.range(of: separator)
        while headerRange == nil {
            let n = Darwin.read(fd, &chunk, chunk.count)
            if n <= 0 { return nil }
            buffer.append(chunk, count: n)
            if let range = buffer.range(of: separator) {
                headerRange = range
                break
            }
            if buffer.count > maxHeaderBytes {
                return nil
            }
        }

        guard let hRange = headerRange else { return nil }
        let headerData = buffer[..<hRange.lowerBound]
        guard let headerText = String(data: headerData, encoding: .utf8) else { return nil }
        let lines = headerText.components(separatedBy: "\r\n")
        guard let requestLine = lines.first else { return nil }

        let parts = requestLine.split(separator: " ", maxSplits: 2)
        guard parts.count >= 2 else { return nil }
        let method = String(parts[0]).uppercased()
        let rawTarget = String(parts[1])
        let version = parts.count >= 3 ? String(parts[2]).uppercased() : "HTTP/1.1"

        // Split path & query
        let path: String
        var query: [String: String] = [:]
        if let qIdx = rawTarget.firstIndex(of: "?") {
            path = String(rawTarget[..<qIdx])
            let qStr = String(rawTarget[rawTarget.index(after: qIdx)...])
            for pair in qStr.split(separator: "&") {
                let kv = pair.split(separator: "=", maxSplits: 1)
                if let k = String(kv[0]).removingPercentEncoding {
                    let v = (kv.count > 1 ? String(kv[1]).removingPercentEncoding : "") ?? ""
                    query[k] = v
                }
            }
        } else {
            path = rawTarget
        }

        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            if let colon = line.firstIndex(of: ":") {
                let k = line[..<colon].trimmingCharacters(in: .whitespaces).lowercased()
                let v = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
                headers[k] = v
            }
        }

        let contentLength = Int(headers["content-length"] ?? "0") ?? 0
        if contentLength < 0 || contentLength > maxBodyBytes {
            return nil
        }

        // Consume headers from buffer
        buffer.removeSubrange(..<hRange.upperBound)

        while buffer.count < contentLength {
            let remaining = contentLength - buffer.count
            let n = Darwin.read(fd, &chunk, min(chunk.count, remaining))
            if n <= 0 { return nil }
            buffer.append(chunk, count: n)
        }

        let body: Data
        if contentLength > 0 {
            body = Data(buffer.prefix(contentLength))
            buffer.removeFirst(contentLength)
        } else {
            body = Data()
        }

        return HTTPRequest(method: method, path: path, version: version, query: query, headers: headers, body: body)
    }

    private func writeHTTPResponse(fd: Int32, response: HTTPResponse, allowGzip: Bool, keepAlive: Bool) -> Bool {
        var finalBody = response.body
        var isGzipped = false
        if response.compressible && allowGzip && finalBody.count >= 256 {
            if let gz = gzipCompress(finalBody), gz.count < finalBody.count {
                finalBody = gz
                isGzipped = true
            }
        }

        var header = "HTTP/1.1 \(response.status) \(response.reason)\r\n"
        header += "Content-Type: \(response.contentType)\r\n"
        header += "Content-Length: \(finalBody.count)\r\n"
        header += "Cache-Control: no-store\r\n"
        header += "X-Content-Type-Options: nosniff\r\n"
        for (k, v) in response.extraHeaders {
            header += "\(k): \(v)\r\n"
        }
        if isGzipped {
            header += "Content-Encoding: gzip\r\n"
            header += "Vary: Accept-Encoding\r\n"
        }
        if keepAlive {
            header += "Connection: keep-alive\r\n"
            header += "Keep-Alive: timeout=30, max=200\r\n\r\n"
        } else {
            header += "Connection: close\r\n\r\n"
        }

        var wire = Data(header.utf8)
        wire.append(finalBody)

        var ok = true
        wire.withUnsafeBytes { raw in
            guard let ptr = raw.bindMemory(to: UInt8.self).baseAddress else {
                ok = false
                return
            }
            var sent = 0
            while sent < wire.count {
                let n = Darwin.write(fd, ptr.advanced(by: sent), wire.count - sent)
                if n <= 0 {
                    if errno == EINTR { continue }
                    ok = false
                    break
                }
                sent += n
            }
        }
        return ok
    }

    // MARK: - Routing & Auth

    private func isValidSessionId(_ id: String) -> Bool {
        guard !id.isEmpty && id.count <= 64 else { return false }
        return id.unicodeScalars.allSatisfy { sc in
            (sc >= "a" && sc <= "z") || (sc >= "A" && sc <= "Z") || (sc >= "0" && sc <= "9") || sc == "-" || sc == "_" || sc == "."
        }
    }

    private func checkAuth(_ request: HTTPRequest) -> Bool {
        guard let expected = authToken, !expected.isEmpty else {
            return true
        }
        guard let header = request.headers["authorization"] else {
            return false
        }
        let prefix = "Bearer "
        guard header.hasPrefix(prefix) else { return false }
        let provided = String(header.dropFirst(prefix.count))
        return constantTimeEquals(provided, expected)
    }

    private func route(request: HTTPRequest) -> HTTPResponse {
        if request.method == "GET" && request.path == "/health" {
            let body = Data("{\"ok\":true,\"engine\":\"wkwebview\",\"sandbox\":\"non-persistent\"}".utf8)
            return HTTPResponse.json(200, "OK", body: body)
        }

        if request.path.hasPrefix("/v1/") {
            guard checkAuth(request) else {
                return HTTPResponse.error(401, "Unauthorized", code: "unauthorized", detail: "Missing or invalid Bearer token")
            }
        }

        switch (request.method, request.path) {
        case ("POST", "/v1/open"):
            return handleOpen(request)
        case ("POST", "/v1/tap"):
            return handleTap(request)
        case ("POST", "/v1/scroll"):
            return handleScroll(request)
        case ("POST", "/v1/scroll-frame"):
            return handleScrollFrame(request)
        case ("POST", "/v1/refresh"):
            return handleRefresh(request)
        case ("POST", "/v1/input"), ("POST", "/v1/type"):
            return handleInput(request)
        case ("GET", "/v1/tile"):
            return handleTile(request)
        case ("GET", "/v1/frame"):
            return handleFrame(request)
        case ("POST", "/v1/close"):
            return handleClose(request)
        default:
            return HTTPResponse.error(404, "Not Found", code: "not_found")
        }
    }

    // MARK: - Endpoint Handlers

    private func handleOpen(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(OpenRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        guard isValidSessionId(payload.session) else {
            return HTTPResponse.error(400, "Bad Request", code: "invalid_session", detail: "Invalid session identifier")
        }

        // Pre-navigation DNS-resolving SSRF firewall check (runs on background thread!)
        let validatedURL: URL
        switch ssrfGuard.validate(urlString: payload.url) {
        case .success(let u):
            validatedURL = u
        case .failure(let err):
            return HTTPResponse.error(403, "Forbidden", code: "ssrf_blocked", detail: err.description)
        }

        let w = payload.w ?? 360
        let h = payload.h ?? 636
        let dpr = payload.dpr ?? 2.0
        let mode = payload.mode ?? "auto"
        let dark = payload.dark ?? false

        // Supersede any stuck/abandoned in-flight load on this session immediately
        // instead of head-of-line blocking up to 25s on the per-session serial queue.
        let myEpoch = nextOpenEpoch(for: payload.session)
        DispatchQueue.main.async {
            self.sessionManager.existingSession(id: payload.session)?.cancelInFlightLoad(reason: "Superseded by new open")
        }

        return runSerialized(sessionId: payload.session) {
            guard self.currentOpenEpoch(for: payload.session) == myEpoch else {
                return HTTPResponse.error(409, "Conflict", code: "superseded", detail: "Superseded by newer open or close")
            }
            let result = self.runOnMain(timeoutSeconds: 25) { done in
                guard self.currentOpenEpoch(for: payload.session) == myEpoch else {
                    done(.failure(.navigationFailed("Superseded by newer open or close")))
                    return
                }
                do {
                    let session = try self.sessionManager.getOrCreateSession(
                        id: payload.session,
                        width: w,
                        height: h,
                        dpr: dpr,
                        darkMode: dark
                    )
                    session.open(url: validatedURL, mode: mode, completion: done)
                } catch let err as GlassSessionError {
                    done(.failure(err))
                } catch {
                    done(.failure(.navigationFailed(error.localizedDescription)))
                }
            }
            return self.encodeVdsResult(result)
        }
    }

    private func handleTap(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(TapRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        return runSerialized(sessionId: payload.session) {
            let result = self.runOnMain(timeoutSeconds: 20) { done in
                guard let session = self.sessionManager.existingSession(id: payload.session) else {
                    done(.failure(.sessionNotFound(payload.session)))
                    return
                }
                session.tap(x: payload.x, y: payload.y, scrollY: payload.scroll_y, completion: done)
            }
            return self.encodeVdsResult(result)
        }
    }

    private func handleScroll(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(ScrollRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        return runSerialized(sessionId: payload.session) {
            let result = self.runOnMain(timeoutSeconds: 15) { done in
                guard let session = self.sessionManager.existingSession(id: payload.session) else {
                    done(.failure(.sessionNotFound(payload.session)))
                    return
                }
                session.scroll(to: payload.scroll_y, completion: done)
            }
            return self.encodeVdsResult(result)
        }
    }

    private func handleScrollFrame(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(ScrollFrameRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        let quality = payload.quality ?? "draft"
        let codec = payload.codec ?? "jpeg"
        let forceKeyframe = payload.keyframe ?? false
        return runSerialized(sessionId: payload.session) {
            let result = self.runOnMainGeneric(timeoutSeconds: 12) { (done: @escaping (Result<ScrollFrameResult, GlassSessionError>) -> Void) in
                guard let session = self.sessionManager.existingSession(id: payload.session) else {
                    done(.failure(.sessionNotFound(payload.session)))
                    return
                }
                session.scrollFrame(
                    to: payload.scroll_y,
                    quality: quality,
                    codec: codec,
                    forceKeyframe: forceKeyframe,
                    completion: done
                )
            }
            switch result {
            case .success(let frame):
                let scrollYStr = String(format: "%.1f", frame.scrollY)
                return HTTPResponse(
                    status: 200,
                    reason: "OK",
                    contentType: frame.contentType,
                    body: frame.payload,
                    compressible: false,
                    extraHeaders: [
                        ("X-Glass-Scroll-Y", scrollYStr),
                        ("X-Glass-Seq", "\(frame.seq)"),
                        ("X-Glass-H", "\(frame.totalHeight)"),
                        ("X-Glass-Mode", frame.mode),
                        ("X-Glass-Width", "\(frame.width)"),
                        ("X-Glass-Height", "\(frame.height)"),
                        ("X-Glass-Sticky", frame.stickyCanvas ? "1" : "0"),
                        ("X-Glass-Keyframe", frame.isKeyframe ? "1" : "0"),
                        ("X-Glass-Codec", frame.codec)
                    ]
                )
            case .failure(let err):
                return self.encodeSessionError(err)
            }
        }
    }

    private func handleRefresh(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(RefreshRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        return runSerialized(sessionId: payload.session) {
            let result = self.runOnMain(timeoutSeconds: 15) { done in
                guard let session = self.sessionManager.existingSession(id: payload.session) else {
                    done(.failure(.sessionNotFound(payload.session)))
                    return
                }
                session.refresh(completion: done)
            }
            return self.encodeVdsResult(result)
        }
    }

    private func handleTile(_ req: HTTPRequest) -> HTTPResponse {
        guard let sessionId = req.query["session"], !sessionId.isEmpty,
              let idxStr = req.query["idx"], let idx = Int(idxStr)
        else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Missing session or idx query parameter")
        }
        guard idx >= 0 && idx < GlassSession.maxTileCount else {
            return HTTPResponse.error(404, "Not Found", code: "tile_out_of_range", detail: "Tile idx out of range")
        }
        let reqSeq: Int? = req.query["seq"].flatMap(Int.init)

        let result = self.runOnMainGeneric(timeoutSeconds: 15) { (done: @escaping (Result<TileResult, GlassSessionError>) -> Void) in
            guard let session = self.sessionManager.existingSession(id: sessionId) else {
                done(.failure(.sessionNotFound(sessionId)))
                return
            }
            session.fetchTile(idx: idx, expectedSeq: reqSeq, completion: done)
        }

        switch result {
        case .success(let tile):
            return HTTPResponse(
                status: 200,
                reason: "OK",
                contentType: "image/jpeg",
                body: tile.jpeg,
                compressible: false,
                extraHeaders: [
                    ("X-Glass-Tile-Idx", "\(tile.idx)"),
                    ("X-Glass-Tile-Y", "\(tile.tileY)"),
                    ("X-Glass-Tile-H", "\(tile.tileH)"),
                    ("X-Glass-Doc-H", "\(tile.docH)"),
                    ("X-Glass-Seq", "\(tile.seq)")
                ]
            )
        case .failure(let err):
            return self.encodeSessionError(err)
        }
    }

    private func handleInput(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(InputRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        return runSerialized(sessionId: payload.session) {
            let result = self.runOnMain(timeoutSeconds: 20) { done in
                guard let session = self.sessionManager.existingSession(id: payload.session) else {
                    done(.failure(.sessionNotFound(payload.session)))
                    return
                }
                session.input(id: payload.id, value: payload.value, submit: payload.submit ?? false, completion: done)
            }
            return self.encodeVdsResult(result)
        }
    }

    private func handleFrame(_ req: HTTPRequest) -> HTTPResponse {
        guard let sessionId = req.query["session"],
              let seqStr = req.query["seq"],
              let seq = Int(seqStr)
        else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Missing session or seq query parameter")
        }
        let canvasId = req.query["id"]

        var frameData: Data?
        let sem = DispatchSemaphore(value: 0)
        DispatchQueue.main.async {
            if let session = self.sessionManager.existingSession(id: sessionId) {
                frameData = session.getFrame(seq: seq, canvasId: canvasId)
            }
            sem.signal()
        }
        _ = sem.wait(timeout: .now() + 5)

        guard let jpeg = frameData else {
            return HTTPResponse.error(404, "Not Found", code: "frame_not_found")
        }
        return HTTPResponse(status: 200, reason: "OK", contentType: "image/jpeg", body: jpeg, compressible: false)
    }

    private func handleClose(_ req: HTTPRequest) -> HTTPResponse {
        guard let payload = try? JSONDecoder().decode(CloseRequest.self, from: req.body) else {
            return HTTPResponse.error(400, "Bad Request", code: "bad_request", detail: "Invalid JSON body")
        }
        // Never block /v1/close behind an in-flight /v1/open or /v1/tap on the
        // session serial queue: bump the open epoch (so any queued open aborts
        // without resurrecting the session) and tear down immediately on main.
        _ = nextOpenEpoch(for: payload.session)
        var closed = false
        let sem = DispatchSemaphore(value: 0)
        DispatchQueue.main.async {
            closed = self.sessionManager.closeSession(id: payload.session)
            sem.signal()
        }
        _ = sem.wait(timeout: .now() + 5)
        removeQueueForSession(payload.session)
        let obj: [String: Any] = ["ok": true, "closed": payload.session, "existed": closed]
        let data = (try? JSONSerialization.data(withJSONObject: obj, options: [])) ?? Data("{\"ok\":true}".utf8)
        return HTTPResponse.json(200, "OK", body: data)
    }

    // MARK: - Helpers

    private func runSerialized(sessionId: String, work: () -> HTTPResponse) -> HTTPResponse {
        let q = queueForSession(sessionId)
        return q.sync { work() }
    }

    private func runOnMain(
        timeoutSeconds: Double,
        block: @escaping (@escaping (Result<VdsPage, GlassSessionError>) -> Void) -> Void
    ) -> Result<VdsPage, GlassSessionError> {
        return runOnMainGeneric(timeoutSeconds: timeoutSeconds, block: block)
    }

    private func runOnMainGeneric<T>(
        timeoutSeconds: Double,
        block: @escaping (@escaping (Result<T, GlassSessionError>) -> Void) -> Void
    ) -> Result<T, GlassSessionError> {
        let sem = DispatchSemaphore(value: 0)
        var outcome: Result<T, GlassSessionError> = .failure(.timeout("Request timed out"))
        var completed = false
        let lock = NSLock()

        DispatchQueue.main.async {
            block { res in
                lock.lock()
                if !completed {
                    completed = true
                    outcome = res
                    lock.unlock()
                    sem.signal()
                } else {
                    lock.unlock()
                }
            }
        }

        let waitResult = sem.wait(timeout: .now() + timeoutSeconds)
        if waitResult == .timedOut {
            return .failure(.timeout("Operation exceeded \(timeoutSeconds)s"))
        }
        return outcome
    }

    private func encodeSessionError(_ err: GlassSessionError) -> HTTPResponse {
        switch err {
        case .ssrfBlocked(let msg):
            return HTTPResponse.error(403, "Forbidden", code: "ssrf_blocked", detail: msg)
        case .sessionNotFound(let id):
            return HTTPResponse.error(404, "Not Found", code: "session_not_found", detail: id)
        case .tileOutOfRange(let msg):
            return HTTPResponse.error(404, "Not Found", code: "tile_out_of_range", detail: msg)
        case .tooManySessions(let max):
            return HTTPResponse.error(429, "Too Many Requests", code: "too_many_sessions", detail: "Max \(max) sessions")
        case .timeout(let msg):
            return HTTPResponse.error(504, "Gateway Timeout", code: "timeout", detail: msg)
        case .navigationFailed(let msg), .extractionFailed(let msg):
            return HTTPResponse.error(502, "Bad Gateway", code: "render_error", detail: msg)
        }
    }

    private func encodeVdsResult(_ result: Result<VdsPage, GlassSessionError>) -> HTTPResponse {
        switch result {
        case .success(let page):
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.withoutEscapingSlashes]
            guard let data = try? encoder.encode(page) else {
                return HTTPResponse.error(500, "Internal Server Error", code: "encode_error")
            }
            return HTTPResponse.json(200, "OK", body: data)
        case .failure(let err):
            return encodeSessionError(err)
        }
    }
}
