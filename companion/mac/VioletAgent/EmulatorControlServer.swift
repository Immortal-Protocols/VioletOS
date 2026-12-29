// Authenticated 0600 Unix domain socket HTTP/1.1 control server (`control.sock` + `control.json`)
// driven by `CapabilityCatalog` and `CapabilityCoordinator`, decoupled from `Emulator`/`AppDelegate`.
// Pure Foundation + Darwin + Security so standalone host tests compile directly with `swiftc`.
import Darwin
import Foundation
import Security

final class EmulatorControlServer: @unchecked Sendable {
    static let shared = EmulatorControlServer()

    private struct Manifest: Codable {
        let pid: Int32
        let socketPath: String
        let supportDir: String
        let protocolVersion: Int
        let authRequired: Bool
        let authToken: String
        let capabilities: [String]
    }

    private struct HTTPRequest: @unchecked Sendable {
        let method: String
        let path: String
        let query: [String: String]
        let headers: [String: String]
        let body: Data
    }

    private struct HTTPResponse: @unchecked Sendable {
        let status: Int
        let contentType: String
        let body: Data
    }

    private enum ServerError: Error {
        case badRequest(String)
        case payloadTooLarge
    }

    private static let maxHeaderBytes = 64 * 1024
    private static let maxBodyBytes = 24 * 1024 * 1024
    private static let maxCPIOBytes = EmulatorCPIO.maxArchiveBytes
    private static let maxBundleBytes = 128 * 1024 * 1024
    private static let maxOSImageBytes = 256 * 1024 * 1024
    private static let maxClientSlots = 64

    private let stateLock = NSLock()
    private let clientQueue: OperationQueue = {
        let q = OperationQueue()
        q.name = "violet.emulator-control.clients"
        q.qualityOfService = .userInitiated
        q.maxConcurrentOperationCount = 16
        return q
    }()

    private var listenFD: Int32 = -1
    private var boundSocketURL: URL?
    private var manifestURL: URL?
    private var supportDirectory: URL?
    private var coordinator: CapabilityCoordinator?
    private var backend: CapabilityControlBackend?
    private var contextProvider: (@Sendable () -> CapabilityExecutionContext)?
    private var authToken: String?
    private var authRequired = true
    private var starting = false
    private var stopping = false
    private var activeClientCount = 0
    private var acceptGroup: DispatchGroup?
    private var acceptThread: Thread?

    private init() {}

    deinit {
        stop()
    }

    var socketPath: String? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return boundSocketURL?.path
    }

    var manifestPath: String? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return manifestURL?.path
    }

    var isAuthRequired: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return authRequired
    }

    var currentAuthToken: String? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return authToken
    }

    func start(
        coordinator: CapabilityCoordinator,
        backend: CapabilityControlBackend,
        authRequired explicitAuthRequired: Bool? = nil,
        contextProvider: (@Sendable () -> CapabilityExecutionContext)? = nil
    ) {
        let support = backend.supportDirectory.standardizedFileURL
        let resolvedAuthRequired = explicitAuthRequired
            ?? (ProcessInfo.processInfo.environment["VIOLET_CONTROL_ALLOW_NO_AUTH"] != "1")
        let token = Self.generateAuthToken()

        stateLock.lock()
        if listenFD >= 0 || starting {
            stateLock.unlock()
            return
        }
        starting = true
        stopping = false
        self.coordinator = coordinator
        self.backend = backend
        self.supportDirectory = support
        self.contextProvider = contextProvider
        self.authRequired = resolvedAuthRequired
        self.authToken = token
        stateLock.unlock()

        coordinator.authRequired = resolvedAuthRequired

        var started = false
        defer {
            if !started {
                stateLock.lock()
                starting = false
                if listenFD < 0 {
                    self.authToken = nil
                }
                stateLock.unlock()
            }
        }

        // Ensure another live Violet Agent does not already own this support directory.
        do {
            let locked = try backend.acquireInstanceLock()
            guard locked else {
                NSLog("Violet emulator control: another Violet Agent owns %@, skipping control.sock", support.path)
                return
            }
        } catch {
            NSLog("Violet emulator control: instance lock error: %@", error.localizedDescription)
            return
        }

        let fm = FileManager.default
        let emuDir = support.appendingPathComponent("emulator", isDirectory: true)
        try? fm.createDirectory(at: emuDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])

        let ctlURL = emuDir.appendingPathComponent("control.json")
        // Red-Team #4: remove any stale control.json before binding the socket.
        Darwin.unlink(ctlURL.path)

        let sockURL = AgentIsolation.shortSocketURL(
            preferred: emuDir.appendingPathComponent("control.sock"),
            prefix: "va"
        )
        let sockBytes = Array(sockURL.path.utf8)
        var addr = sockaddr_un()
        guard !sockBytes.isEmpty, sockBytes.count < MemoryLayout.size(ofValue: addr.sun_path) else {
            NSLog("Violet emulator control: socket path too long: %@", sockURL.path)
            return
        }

        try? fm.createDirectory(
            at: sockURL.deletingLastPathComponent(),
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        Darwin.unlink(sockURL.path)

        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return }
        AgentIsolation.setCloseOnExec(fd)
        var one: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))

        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        addr.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.initializeMemory(as: UInt8.self, repeating: 0)
            for (i, b) in sockBytes.enumerated() {
                raw[i] = b
            }
        }

        let bindRes = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard bindRes == 0 else {
            Darwin.close(fd)
            NSLog("Violet emulator control: bind(%@) failed errno=%d", sockURL.path, errno)
            return
        }
        Darwin.chmod(sockURL.path, 0o600)
        guard Darwin.listen(fd, 64) == 0 else {
            Darwin.close(fd)
            Darwin.unlink(sockURL.path)
            return
        }

        let manifest = Manifest(
            pid: getpid(),
            socketPath: sockURL.path,
            supportDir: support.path,
            protocolVersion: CapabilityCatalog.protocolVersion,
            authRequired: resolvedAuthRequired,
            authToken: token,
            capabilities: CapabilityID.allCases.map(\.rawValue)
        )
        do {
            let encoded = try Self.encodeJSON(manifest)
            try Self.writeAtomic0600(encoded, to: ctlURL)
        } catch {
            Darwin.close(fd)
            Darwin.unlink(sockURL.path)
            NSLog("Violet emulator control: failed writing control.json: %@", error.localizedDescription)
            return
        }

        let group = DispatchGroup()
        group.enter()
        let thread = Thread { [weak self] in
            defer { group.leave() }
            self?.acceptLoop(listenFD: fd)
        }
        thread.name = "violet.emulator-control.accept"

        stateLock.lock()
        listenFD = fd
        boundSocketURL = sockURL
        manifestURL = ctlURL
        acceptGroup = group
        acceptThread = thread
        starting = false
        stopping = false
        stateLock.unlock()

        started = true
        thread.start()
    }

    func stop() {
        stateLock.lock()
        stopping = true
        let fd = listenFD
        let sock = boundSocketURL
        let ctl = manifestURL
        let group = acceptGroup
        let thread = acceptThread
        listenFD = -1
        boundSocketURL = nil
        manifestURL = nil
        acceptGroup = nil
        acceptThread = nil
        authToken = nil
        stateLock.unlock()

        if fd >= 0 {
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
        }
        if let group, Thread.current != thread {
            _ = group.wait(timeout: .now() + 2.0)
        }
        if let sock {
            Darwin.unlink(sock.path)
        }
        if let ctl,
           let data = try? Data(contentsOf: ctl),
           let decoded = try? JSONDecoder().decode(Manifest.self, from: data),
           decoded.pid == getpid() {
            try? FileManager.default.removeItem(at: ctl)
        }
    }

    // MARK: - Accept & Async Non-Blocking Dispatch (Red-Team #10)

    private func acceptLoop(listenFD fd: Int32) {
        while true {
            var clientAddr = sockaddr_un()
            var clientLen = socklen_t(MemoryLayout<sockaddr_un>.size)
            let clientFD = withUnsafeMutablePointer(to: &clientAddr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    Darwin.accept(fd, $0, &clientLen)
                }
            }
            if clientFD < 0 {
                if errno == EINTR { continue }
                break
            }
            AgentIsolation.setCloseOnExec(clientFD)
            var one: Int32 = 1
            setsockopt(clientFD, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))

            var euid: uid_t = 0
            var egid: gid_t = 0
            guard Darwin.getpeereid(clientFD, &euid, &egid) == 0, euid == Darwin.getuid() else {
                Darwin.close(clientFD)
                continue
            }

            guard acquireClientSlot() else {
                sendCapabilityError(
                    fd: clientFD,
                    error: .unavailable("Control server busy; too many concurrent requests.")
                )
                Darwin.close(clientFD)
                continue
            }

            clientQueue.addOperation { [weak self] in
                guard let self else {
                    Darwin.close(clientFD)
                    return
                }
                self.readAndDispatch(fd: clientFD)
            }
        }
    }

    private func acquireClientSlot() -> Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        if stopping || activeClientCount >= Self.maxClientSlots {
            return false
        }
        activeClientCount += 1
        return true
    }

    private func releaseClientSlot() {
        stateLock.lock()
        activeClientCount = max(0, activeClientCount - 1)
        stateLock.unlock()
    }

    private func readAndDispatch(fd: Int32) {
        var rcvTV = timeval(tv_sec: 30, tv_usec: 0)
        var sndTV = timeval(tv_sec: 60, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &rcvTV, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &sndTV, socklen_t(MemoryLayout<timeval>.size))

        let req: HTTPRequest
        do {
            req = try readRequest(fd: fd)
        } catch ServerError.payloadTooLarge {
            sendCapabilityError(fd: fd, error: .payloadTooLarge("Request body exceeds 16 MiB limit."))
            Darwin.close(fd)
            releaseClientSlot()
            return
        } catch ServerError.badRequest(let msg) {
            sendCapabilityError(fd: fd, error: .invalidArgument(msg))
            Darwin.close(fd)
            releaseClientSlot()
            return
        } catch {
            sendCapabilityError(fd: fd, error: .invalidArgument(error.localizedDescription))
            Darwin.close(fd)
            releaseClientSlot()
            return
        }

        // Hand off async capability execution off clientQueue so slow builds/reboots
        // never block GCD worker threads or starve fast /v1/status and /v1/logs routes.
        Task.detached(priority: .userInitiated) { [weak self] in
            guard let self else {
                Darwin.close(fd)
                return
            }
            defer {
                Darwin.close(fd)
                self.releaseClientSlot()
            }
            let resp = await self.dispatchAsync(req)
            self.sendResponse(fd: fd, status: resp.status, contentType: resp.contentType, body: resp.body)
        }
    }

    private func readRequest(fd: Int32) throws -> HTTPRequest {
        var head = Data()
        let sep = Data("\r\n\r\n".utf8)
        var buf = [UInt8](repeating: 0, count: 8192)
        while head.range(of: sep) == nil {
            let n = Darwin.recv(fd, &buf, buf.count, 0)
            if n < 0 && errno == EINTR { continue }
            if n <= 0 { throw ServerError.badRequest("Incomplete HTTP request.") }
            if head.count + n > Self.maxHeaderBytes { throw ServerError.badRequest("HTTP headers too large.") }
            head.append(contentsOf: buf[0..<n])
        }
        guard let range = head.range(of: sep) else {
            throw ServerError.badRequest("Malformed HTTP headers.")
        }
        let headerString = String(decoding: head[..<range.lowerBound], as: UTF8.self)
        var body = Data(head[range.upperBound...])
        let lines = headerString.components(separatedBy: "\r\n")
        guard let requestLine = lines.first else {
            throw ServerError.badRequest("Missing request line.")
        }
        let parts = requestLine.split(separator: " ")
        guard parts.count >= 2 else {
            throw ServerError.badRequest("Invalid HTTP request line.")
        }
        let method = String(parts[0]).uppercased()
        let rawTarget = String(parts[1])
        guard !rawTarget.contains("\r"), !rawTarget.contains("\n"), !rawTarget.contains("..") else {
            throw ServerError.badRequest("Unsafe request target.")
        }

        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            if let idx = line.firstIndex(of: ":") {
                let k = line[..<idx].trimmingCharacters(in: .whitespaces).lowercased()
                let v = line[line.index(after: idx)...].trimmingCharacters(in: .whitespaces)
                headers[k] = v
            }
        }
        if (headers["transfer-encoding"] ?? "").lowercased().contains("chunked") {
            throw ServerError.badRequest("Chunked transfer encoding is not supported.")
        }
        let contentLength: Int
        if let rawLen = headers["content-length"] {
            guard let parsed = Int(rawLen), parsed >= 0 else {
                throw ServerError.badRequest("Invalid Content-Length.")
            }
            contentLength = parsed
        } else {
            contentLength = 0
        }
        guard contentLength <= Self.maxBodyBytes else {
            throw ServerError.payloadTooLarge
        }
        if body.count > contentLength {
            body = Data(body.prefix(contentLength))
        }
        while body.count < contentLength {
            let remaining = contentLength - body.count
            let n = Darwin.recv(fd, &buf, min(buf.count, remaining), 0)
            if n < 0 && errno == EINTR { continue }
            if n <= 0 { throw ServerError.badRequest("Truncated request body.") }
            body.append(contentsOf: buf[0..<n])
        }

        guard let comps = URLComponents(string: "http://localhost" + rawTarget) else {
            throw ServerError.badRequest("Malformed request URL.")
        }
        var query: [String: String] = [:]
        for item in comps.queryItems ?? [] {
            if let value = item.value {
                query[item.name] = value
            }
        }
        return HTTPRequest(method: method, path: comps.path, query: query, headers: headers, body: body)
    }

    // MARK: - Auth & Catalog-Driven Route Dispatch

    private func verifyAuth(_ headers: [String: String]) -> CapabilityError? {
        stateLock.lock()
        let expected = self.authToken
        let required = self.authRequired
        stateLock.unlock()

        let provided = extractBearerOrHeaderToken(headers)
        if let provided {
            guard let expected, Self.constantTimeEqual(provided, expected) else {
                return .forbidden("Invalid control auth token.")
            }
            return nil
        }
        if required {
            return .forbidden("Missing control auth token.")
        }
        return nil
    }

    private func extractBearerOrHeaderToken(_ headers: [String: String]) -> String? {
        if let auth = headers["authorization"] {
            let trimmed = auth.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.count >= 7 && trimmed.prefix(7).lowercased() == "bearer " {
                return String(trimmed.dropFirst(7)).trimmingCharacters(in: .whitespacesAndNewlines)
            }
            if !trimmed.isEmpty {
                return trimmed
            }
        }
        if let custom = headers["x-violet-control-token"] {
            return custom.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return nil
    }

    private func snapshotDispatchState() -> (
        coordinator: CapabilityCoordinator?,
        backend: CapabilityControlBackend?,
        supportDirectory: URL?,
        contextProvider: (@Sendable () -> CapabilityExecutionContext)?
    ) {
        stateLock.lock()
        defer { stateLock.unlock() }
        return (coordinator, backend, supportDirectory, contextProvider)
    }

    private func dispatchAsync(_ req: HTTPRequest) async -> HTTPResponse {
        if let authErr = verifyAuth(req.headers) {
            return capabilityErrorResponse(authErr)
        }

        let snap = snapshotDispatchState()
        guard let coord = snap.coordinator, let backend = snap.backend, let supportDir = snap.supportDirectory else {
            return capabilityErrorResponse(.unavailable("Emulator controller not initialized."))
        }

        let context = snap.contextProvider?() ?? CapabilityExecutionContext(
            caller: .http,
            supportDirectory: supportDir,
            activeWorkspace: nil,
            localRepo: nil,
            activePhoneKey: nil,
            isEmulatorTarget: true
        )

        do {
            let (spec, argsData) = try resolveSpecAndArguments(req: req, context: context)
            let result = try await coord.execute(capability: spec.id, argumentsData: argsData, context: context)
            switch result {
            case .json(let data):
                return HTTPResponse(status: 200, contentType: "application/json", body: data)
            case .png(let data, _, _, _):
                return HTTPResponse(status: 200, contentType: "image/png", body: data)
            }
        } catch {
            _ = backend
            return capabilityErrorResponse(CapabilityError.from(error))
        }
    }

    private func resolveSpecAndArguments(
        req: HTTPRequest,
        context: CapabilityExecutionContext
    ) throws -> (CapabilitySpec, Data) {
        let method = req.method.uppercased()
        let path = req.path
        let pathCtx = context.pathValidatorContext

        // Special route with action discriminator in JSON body: POST /v1/power
        if method == "POST" && path == "/v1/power" {
            let obj = try requiredJSONDict(req.body)
            guard let action = (obj["action"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(),
                  !action.isEmpty else {
                throw CapabilityError.invalidArgument("Missing 'action' (key|wake|battery|sleep|toggle|off|reboot).")
            }
            let normalizedDiscriminator = (action == "sleep" || action == "toggle" || action == "off" || action == "reboot") ? "key" : action
            guard let spec = CapabilityCatalog.spec(forHTTPMethod: method, path: path, actionDiscriminator: normalizedDiscriminator) else {
                throw CapabilityError.invalidArgument("Unsupported power action '\(action)'.")
            }
            return (spec, req.body)
        }

        guard let spec = CapabilityCatalog.spec(forHTTPMethod: method, path: path) else {
            throw CapabilityError.notFound("Unknown endpoint \(method) \(path).")
        }

        switch spec.id {
        case .status, .osStatus, .appsList, .glassStatus, .capabilitiesList, .shmStats, .uiTree,
             .uiMacWindowScreenshot, .twinStatus, .twinResetStock,
             .stop, .hardReset, .inputHome:
            return (spec, Data())

        case .start, .reboot, .accel, .twinSync:
            let obj = try optionalJSONDict(req.body)
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .screenshot:
            var dict: [String: Any] = [:]
            if let source = req.query["source"] { dict["source"] = source }
            if let format = req.query["format"] { dict["format"] = format }
            if let outputPath = req.query["outputPath"] { dict["outputPath"] = outputPath }
            return (spec, try JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys]))

        case .logs:
            var dict: [String: Any] = [
                "source": req.query["source"] ?? "serial",
            ]
            if let rawTail = req.query["tail"] {
                guard let tailInt = Int(rawTail) else {
                    throw CapabilityError.invalidArgument("Invalid 'tail' integer query parameter.")
                }
                dict["tail"] = tailInt
            } else {
                dict["tail"] = 200
            }
            return (spec, try JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys]))

        case .osInitfsList:
            let dict: [String: Any] = ["base": req.query["base"] ?? "active"]
            return (spec, try JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys]))

        case .osReset, .diskReset:
            let obj = try optionalJSONDict(req.body)
            if spec.id == .diskReset, (obj["confirm"] as? Bool) != true {
                throw CapabilityError.invalidArgument("Factory disk reset requires {\"confirm\": true}.")
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .inputTouch, .inputTap, .inputSwipe, .inputText, .inputKey, .inputMultitouch,
             .uiTap, .uiRegionColor, .uiMacSendChat,
             .appsLaunch, .appsUninstall, .appsRollback:
            _ = try requiredJSONDict(req.body)
            return (spec, req.body)

        case .appsHotswap:
            var obj = try requiredJSONDict(req.body)
            guard let name = obj["name"] as? String else {
                throw CapabilityError.invalidArgument("Missing 'name' field.")
            }
            _ = try CapabilityPathValidator.validateAppName(name)
            if let binPath = obj["binaryPath"] as? String,
               !binPath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let canonical = try CapabilityPathValidator.validateReadableFile(
                    at: binPath,
                    maxBytes: Self.maxBodyBytes,
                    context: pathCtx,
                    label: "binaryPath"
                )
                obj["binaryPath"] = canonical.path
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .osInitfsPatch:
            var obj = try requiredJSONDict(req.body)
            if let rawSets = obj["set"] as? [[String: Any]] {
                var normalizedSets: [[String: Any]] = []
                for var item in rawSets {
                    guard let guestPath = item["path"] as? String, !guestPath.isEmpty else {
                        throw CapabilityError.invalidArgument("Each 'set' item requires 'path'.")
                    }
                    if let sourcePath = item["sourcePath"] as? String,
                       !sourcePath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        let data = try CapabilityPathValidator.readValidatedFile(
                            at: sourcePath,
                            maxBytes: Self.maxCPIOBytes,
                            context: pathCtx,
                            label: guestPath
                        )
                        item["dataBase64"] = data.base64EncodedString()
                        item.removeValue(forKey: "sourcePath")
                    } else if let b64 = item["dataBase64"] as? String {
                        guard let data = Data(base64Encoded: b64), data.count <= Self.maxCPIOBytes else {
                            throw CapabilityError.invalidArgument("Invalid or oversized base64 payload for \(guestPath).")
                        }
                    } else {
                        throw CapabilityError.invalidArgument("Provide 'sourcePath' or 'dataBase64' for \(guestPath).")
                    }
                    normalizedSets.append(item)
                }
                obj["set"] = normalizedSets
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .osApply:
            var obj = try requiredJSONDict(req.body)
            let fileFields: [(key: String, maxBytes: Int)] = [
                ("initfsPath", Self.maxCPIOBytes),
                ("imagePath", Self.maxOSImageBytes),
                ("planPath", 1024 * 1024),
                ("rollbackFloorPath", 64 * 1024),
            ]
            for (key, limit) in fileFields {
                if let raw = obj[key] as? String,
                   !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    let canonicalURL = try CapabilityPathValidator.validateReadableFile(
                        at: raw,
                        maxBytes: limit,
                        context: pathCtx,
                        label: key
                    )
                    obj[key] = canonicalURL.path
                }
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .osBuildApp:
            let obj = try requiredJSONDict(req.body)
            guard let name = obj["name"] as? String else {
                throw CapabilityError.invalidArgument("Missing 'name' field.")
            }
            _ = try CapabilityPathValidator.validateAppName(name)
            return (spec, req.body)

        case .appsBuild:
            var obj = try requiredJSONDict(req.body)
            guard let name = obj["name"] as? String else {
                throw CapabilityError.invalidArgument("Missing 'name' field.")
            }
            _ = try CapabilityPathValidator.validateAppName(name)
            if let wsRaw = obj["workspacePath"] as? String,
               !wsRaw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let canonicalWS = try CapabilityPathValidator.validateWorkspacePath(wsRaw, context: pathCtx)
                obj["workspacePath"] = canonicalWS.path
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .appsInstall:
            var obj = try requiredJSONDict(req.body)
            guard let name = obj["name"] as? String else {
                throw CapabilityError.invalidArgument("Missing 'name' field.")
            }
            _ = try CapabilityPathValidator.validateAppName(name)
            if let bPath = obj["bundlePath"] as? String,
               !bPath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let canonical = try CapabilityPathValidator.validateReadableFile(
                    at: bPath,
                    maxBytes: Self.maxBundleBytes,
                    context: pathCtx,
                    label: "bundlePath"
                )
                obj["bundlePath"] = canonical.path
            }
            if let binPath = obj["binaryPath"] as? String,
               !binPath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let canonical = try CapabilityPathValidator.validateReadableFile(
                    at: binPath,
                    maxBytes: Self.maxCPIOBytes,
                    context: pathCtx,
                    label: "binaryPath"
                )
                obj["binaryPath"] = canonical.path
            }
            if let mPath = obj["manifestPath"] as? String,
               !mPath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let canonical = try CapabilityPathValidator.validateReadableFile(
                    at: mPath,
                    maxBytes: 1024 * 1024,
                    context: pathCtx,
                    label: "manifestPath"
                )
                obj["manifestPath"] = canonical.path
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .dataPush:
            var obj = try requiredJSONDict(req.body)
            guard let relPath = obj["relPath"] as? String, !relPath.isEmpty else {
                throw CapabilityError.invalidArgument("Missing 'relPath' field.")
            }
            if let sourcePath = obj["sourcePath"] as? String,
               !sourcePath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let data = try CapabilityPathValidator.readValidatedFile(
                    at: sourcePath,
                    maxBytes: Self.maxBodyBytes,
                    context: pathCtx,
                    label: relPath
                )
                obj["dataBase64"] = data.base64EncodedString()
                obj.removeValue(forKey: "sourcePath")
            } else if let b64 = obj["dataBase64"] as? String {
                guard let data = Data(base64Encoded: b64), data.count <= Self.maxBodyBytes else {
                    throw CapabilityError.invalidArgument("Invalid or oversized base64 payload for \(relPath).")
                }
            } else {
                throw CapabilityError.invalidArgument("Provide 'sourcePath' or 'dataBase64' for \(relPath).")
            }
            return (spec, try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]))

        case .powerKey, .powerWake, .powerBattery:
            return (spec, req.body)
        }
    }

    // MARK: - JSON, Crypto & Socket Helpers

    private func requiredJSONDict(_ data: Data) throws -> [String: Any] {
        guard !data.isEmpty,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw CapabilityError.invalidArgument("Expected JSON object request body.")
        }
        return obj
    }

    private func optionalJSONDict(_ data: Data) throws -> [String: Any] {
        guard !data.isEmpty else { return [:] }
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw CapabilityError.invalidArgument("Expected JSON object request body.")
        }
        return obj
    }

    private func capabilityErrorResponse(_ error: CapabilityError) -> HTTPResponse {
        HTTPResponse(status: error.httpStatus, contentType: "application/json", body: error.httpJSONData)
    }

    private func sendCapabilityError(fd: Int32, error: CapabilityError) {
        sendResponse(fd: fd, status: error.httpStatus, contentType: "application/json", body: error.httpJSONData)
    }

    private static func encodeJSON<T: Encodable>(_ value: T) throws -> Data {
        let enc = JSONEncoder()
        enc.outputFormatting = [.sortedKeys]
        enc.dateEncodingStrategy = .iso8601
        return try enc.encode(value)
    }

    private static func writeAtomic0600(_ data: Data, to url: URL) throws {
        let fm = FileManager.default
        let parent = url.deletingLastPathComponent()
        try fm.createDirectory(at: parent, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let tmp = parent.appendingPathComponent(".\(url.lastPathComponent).\(UUID().uuidString).tmp")
        defer { try? fm.removeItem(at: tmp) }
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, url.path) != 0 {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
    }

    private static func generateAuthToken() -> String {
        var bytes = [UInt8](repeating: 0, count: 32)
        let status = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        if status != errSecSuccess {
            for i in bytes.indices {
                bytes[i] = UInt8.random(in: 0...255)
            }
        }
        return bytes.map { String(format: "%02x", $0) }.joined()
    }

    private static func constantTimeEqual(_ lhs: String, _ rhs: String) -> Bool {
        let a = Array(lhs.utf8)
        let b = Array(rhs.utf8)
        let maxLen = max(a.count, b.count)
        var diff: UInt8 = UInt8(truncatingIfNeeded: a.count ^ b.count)
        for i in 0..<maxLen {
            let av = i < a.count ? a[i] : 0
            let bv = i < b.count ? b[i] : 0
            diff |= (av ^ bv)
        }
        return diff == 0 && a.count == b.count
    }

    private func sendResponse(fd: Int32, status: Int, contentType: String, body: Data) {
        let reason: String
        switch status {
        case 200: reason = "OK"
        case 400: reason = "Bad Request"
        case 403: reason = "Forbidden"
        case 404: reason = "Not Found"
        case 409: reason = "Conflict"
        case 413: reason = "Payload Too Large"
        case 422: reason = "Unprocessable Content"
        case 500: reason = "Internal Server Error"
        case 503: reason = "Service Unavailable"
        case 504: reason = "Gateway Timeout"
        default: reason = "Internal Server Error"
        }
        let header = "HTTP/1.1 \(status) \(reason)\r\nContent-Type: \(contentType)\r\nContent-Length: \(body.count)\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
        _ = Self.writeAll(fd: fd, data: Data(header.utf8) + body)
    }

    private static func writeAll(fd: Int32, data: Data) -> Bool {
        data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return true }
            var sent = 0
            while sent < raw.count {
                let n = Darwin.send(fd, base.advanced(by: sent), raw.count - sent, 0)
                if n > 0 { sent += n; continue }
                if n < 0 && errno == EINTR { continue }
                return false
            }
            return true
        }
    }
}
