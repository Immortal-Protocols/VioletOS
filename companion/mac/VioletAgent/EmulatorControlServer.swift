// Authenticated 0600 Unix domain socket HTTP/1.1 control server (`control.sock` + `control.json`)
// giving agents and local CLI tools total control & observability over the VioletOS emulator
// (never physical paired handsets). Verifies `getpeereid == getuid()` on every connection.
import Darwin
import Foundation

final class EmulatorControlServer {
    static let shared = EmulatorControlServer()

    private struct Manifest: Codable {
        let pid: Int32
        let socketPath: String
        let supportDir: String
        let protocolVersion: Int
        let capabilities: [String]
    }

    private struct HTTPRequest {
        let method: String
        let path: String
        let query: [String: String]
        let body: Data
    }

    private enum ServerError: Error {
        case badRequest(String)
        case payloadTooLarge
    }

    private static let maxHeaderBytes = 64 * 1024
    private static let maxBodyBytes = 24 * 1024 * 1024
    private static let maxCPIOBytes = EmulatorCPIO.maxArchiveBytes
    private static let capabilities = [
        "status", "lifecycle", "accel", "power", "screenshot", "input", "logs",
        "os.status", "os.initfs.list", "os.initfs.patch", "os.apply", "os.reset",
        "disk.reset", "apps", "apps.hotswap", "data.push", "glass.status",
    ]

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
    private weak var emulator: Emulator?
    private var stopping = false

    private init() {}

    deinit {
        stop()
    }

    var socketPath: String? {
        stateLock.lock()
        defer { stateLock.unlock() }
        return boundSocketURL?.path
    }

    func start(emulator: Emulator) {
        stateLock.lock()
        if listenFD >= 0 {
            stateLock.unlock()
            return
        }
        self.emulator = emulator
        let support = emulator.supportDirectory
        self.supportDirectory = support
        stateLock.unlock()

        // Ensure another live Violet Agent does not already own this support directory.
        do {
            let locked = try emulator.processGuard.acquireInstanceLock()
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

        try? fm.createDirectory(at: sockURL.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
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

        let ctlURL = emuDir.appendingPathComponent("control.json")
        let manifest = Manifest(
            pid: getpid(),
            socketPath: sockURL.path,
            supportDir: support.path,
            protocolVersion: 1,
            capabilities: Self.capabilities
        )
        if let encoded = try? Self.encodeJSON(manifest) {
            let tmp = emuDir.appendingPathComponent(".control.\(UUID().uuidString).tmp")
            if fm.createFile(atPath: tmp.path, contents: encoded, attributes: [.posixPermissions: 0o600]) {
                _ = Darwin.rename(tmp.path, ctlURL.path)
            }
        }

        stateLock.lock()
        listenFD = fd
        boundSocketURL = sockURL
        manifestURL = ctlURL
        stopping = false
        stateLock.unlock()

        let acceptThread = Thread { [weak self] in
            self?.acceptLoop(listenFD: fd)
        }
        acceptThread.name = "violet.emulator-control.accept"
        acceptThread.start()
    }

    func stop() {
        stateLock.lock()
        stopping = true
        let fd = listenFD
        let sock = boundSocketURL
        let ctl = manifestURL
        listenFD = -1
        boundSocketURL = nil
        manifestURL = nil
        stateLock.unlock()

        if fd >= 0 {
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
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

            if clientQueue.operationCount >= 64 {
                sendError(fd: clientFD, status: 503, message: "Control server busy; too many concurrent requests.")
                Darwin.close(clientFD)
                continue
            }
            clientQueue.addOperation { [weak self] in
                self?.handleClient(fd: clientFD)
            }
        }
    }

    private func handleClient(fd: Int32) {
        defer { Darwin.close(fd) }
        var rcvTV = timeval(tv_sec: 30, tv_usec: 0)
        var sndTV = timeval(tv_sec: 30, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &rcvTV, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &sndTV, socklen_t(MemoryLayout<timeval>.size))

        do {
            let req = try readRequest(fd: fd)
            let resp = dispatch(req)
            sendResponse(fd: fd, status: resp.status, contentType: resp.contentType, body: resp.body)
        } catch ServerError.payloadTooLarge {
            sendError(fd: fd, status: 413, message: "Request body exceeds 24 MiB limit.")
        } catch ServerError.badRequest(let msg) {
            sendError(fd: fd, status: 400, message: msg)
        } catch {
            sendError(fd: fd, status: 400, message: error.localizedDescription)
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
        return HTTPRequest(method: method, path: comps.path, query: query, body: body)
    }

    // MARK: - Route Dispatch

    private struct HTTPResponse {
        let status: Int
        let contentType: String
        let body: Data
    }

    private func dispatch(_ req: HTTPRequest) -> HTTPResponse {
        stateLock.lock()
        let emulator = self.emulator
        stateLock.unlock()
        guard let emulator else {
            return jsonError(status: 503, message: "Emulator controller not initialized.")
        }

        do {
            switch (req.method, req.path) {
            case ("GET", "/v1/status"):
                return try handleStatus(emulator: emulator)
            case ("POST", "/v1/start"):
                let obj = try optionalJSONDict(req.body)
                let accelOverride = try parseOptionalAccelPolicy(obj["accel"])
                try awaitMain { try await emulator.startAndReport(accelOverride: accelOverride) }
                return try handleStatus(emulator: emulator)
            case ("POST", "/v1/stop"):
                awaitMain { await emulator.stopAndWait(deactivateHost: true) }
                return jsonDict(["ok": true, "state": "off"])
            case ("POST", "/v1/reboot"):
                let obj = try optionalJSONDict(req.body)
                let accelOverride = try parseOptionalAccelPolicy(obj["accel"])
                try awaitMain { try await emulator.reboot(accelOverride: accelOverride) }
                return try handleStatus(emulator: emulator)
            case ("POST", "/v1/accel"):
                return try handleAccel(req: req, emulator: emulator)
            case ("POST", "/v1/hard-reset"):
                try awaitMain { try await emulator.hardReset() }
                return try handleStatus(emulator: emulator)
            case ("POST", "/v1/power"):
                return try handlePower(req: req, emulator: emulator)
            case ("GET", "/v1/screenshot"):
                return try handleScreenshot(req: req, emulator: emulator)
            case ("POST", "/v1/input/touch"):
                return try handleInputTouch(req: req, emulator: emulator)
            case ("POST", "/v1/input/tap"):
                return try handleInputTap(req: req, emulator: emulator)
            case ("POST", "/v1/input/swipe"):
                return try handleInputSwipe(req: req, emulator: emulator)
            case ("POST", "/v1/input/home"):
                try awaitMain { try await emulator.homeGesture() }
                return jsonDict(["ok": true])
            case ("POST", "/v1/input/text"):
                return try handleInputText(req: req, emulator: emulator)
            case ("POST", "/v1/input/key"):
                return try handleInputKey(req: req, emulator: emulator)
            case ("POST", "/v1/input/multitouch"):
                return try handleInputMultiTouch(req: req, emulator: emulator)
            case ("GET", "/v1/shm/stats"):
                return jsonDict(["ok": true, "shm": emulator.ramInspector.shmRing.statsSnapshot()])
            case ("GET", "/v1/logs"):
                let source = req.query["source"] ?? "serial"
                let tail = Int(req.query["tail"] ?? "200") ?? 200
                let res = try emulator.readLogs(source: source, tail: tail)
                return jsonDict([
                    "ok": true,
                    "source": source,
                    "path": res.path,
                    "tail": tail,
                    "lineCount": res.lines.count,
                    "lines": res.lines,
                    "text": res.text,
                ])
            case ("GET", "/v1/os/status"):
                let status = emulator.currentOSStatus()
                return try jsonCombinedWithCodable(["ok": true], codable: status)
            case ("GET", "/v1/os/initfs/list"):
                let base = req.query["base"] ?? "active"
                let listed = try emulator.listInitfs(base: base)
                return try jsonCombinedWithCodable(
                    ["ok": true, "path": listed.path, "entryCount": listed.entries.count],
                    extraKey: "entries",
                    codable: listed.entries
                )
            case ("POST", "/v1/os/initfs/patch"):
                return try handlePatchInitfs(req: req, emulator: emulator)
            case ("POST", "/v1/os/apply"):
                return try handleApplyOS(req: req, emulator: emulator)
            case ("POST", "/v1/os/reset"):
                let obj = try optionalJSONDict(req.body)
                let reboot = (obj["reboot"] as? Bool) ?? true
                let res = try awaitMain { try await emulator.resetOS(rebootIfRunning: reboot) }
                return try jsonCombinedWithCodable(["ok": true, "rebooted": res.rebooted], extraKey: "status", codable: res.status)
            case ("POST", "/v1/disk/reset"):
                let obj = try optionalJSONDict(req.body)
                guard (obj["confirm"] as? Bool) == true else {
                    throw EmulatorControlError.invalidRequest("Factory disk reset requires {\"confirm\": true}.")
                }
                let reboot = (obj["reboot"] as? Bool) ?? false
                let restarted = try awaitMain { try await emulator.factoryResetDisk(restartIfWasRunning: reboot) }
                return jsonDict(["ok": true, "rebooted": restarted])
            case ("GET", "/v1/apps"):
                return handleListApps(emulator: emulator)
            case ("POST", "/v1/apps/install"):
                return try handleInstallApp(req: req, emulator: emulator)
            case ("POST", "/v1/apps/hotswap"):
                return try handleHotSwapApp(req: req, emulator: emulator)
            case ("POST", "/v1/apps/rollback"):
                return try handleRollbackHotSwap(req: req, emulator: emulator)
            case ("POST", "/v1/apps/launch"):
                let obj = try requiredJSONDict(req.body)
                guard let name = obj["name"] as? String, !name.isEmpty else {
                    throw EmulatorControlError.invalidRequest("Missing 'name' field.")
                }
                let pkg = try awaitMain { try await emulator.launchApp(name: name) }
                var out: [String: Any] = ["ok": true, "name": name]
                if let pkg { out["package"] = pkg }
                return jsonDict(out)
            case ("POST", "/v1/apps/uninstall"):
                let obj = try requiredJSONDict(req.body)
                guard let name = obj["name"] as? String, !name.isEmpty else {
                    throw EmulatorControlError.invalidRequest("Missing 'name' field.")
                }
                let message = try awaitMain { try await emulator.uninstallApp(name: name) }
                return jsonDict(["ok": true, "name": name, "message": message])
            case ("POST", "/v1/data/push"):
                return try handleDataPush(req: req, emulator: emulator)
            case ("GET", "/v1/glass/status"):
                let snap = VioletGlassDaemon.shared.statusSnapshot
                var out: [String: Any] = [
                    "ok": true,
                    "running": snap.running,
                    "ready": snap.ready,
                    "port": Int(snap.port),
                ]
                if let base = snap.baseURL { out["baseURL"] = base }
                if let pid = snap.pid { out["pid"] = Int(pid) }
                return jsonDict(out)
            default:
                return jsonError(status: 404, message: "Unknown endpoint \(req.method) \(req.path).")
            }
        } catch let err as EmulatorHotSwapError {
            let status: Int
            switch err {
            case .notAttached, .guestNotReady:
                status = 409
            case .invalidAppName, .payloadTooLarge, .invalidBinary:
                status = 400
            case .timedOut:
                status = 500
            }
            return jsonError(status: status, message: err.localizedDescription)
        } catch let err as EmulatorControlError {
            return jsonError(status: err.httpStatus, message: err.localizedDescription)
        } catch let err as CPIOError {
            return jsonError(status: 400, message: err.localizedDescription)
        } catch let err as EmulatorOSStoreError {
            return jsonError(status: 400, message: err.localizedDescription)
        } catch {
            return jsonError(status: 500, message: error.localizedDescription)
        }
    }

    private func parseOptionalAccelPolicy(_ value: Any?) throws -> EmulatorAccelPolicy? {
        guard let raw = value as? String else {
            if value != nil, !(value is NSNull) {
                throw EmulatorControlError.invalidRequest("Expected string for 'accel' ('auto', 'hvf', or 'tcg').")
            }
            return nil
        }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return nil }
        guard let policy = EmulatorAccelPolicy.parse(trimmed) else {
            throw EmulatorControlError.invalidRequest("Invalid accelerator policy '\(trimmed)'. Expected auto, hvf, or tcg.")
        }
        return policy
    }

    private func handleAccel(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        if (obj["retryHVF"] as? Bool) == true || (obj["action"] as? String) == "retry" {
            try awaitMain { try await emulator.retryWithHVF() }
            return try handleStatus(emulator: emulator)
        }
        if let raw = (obj["policy"] as? String) ?? (obj["accel"] as? String) {
            guard let policy = EmulatorAccelPolicy.parse(raw) else {
                throw EmulatorControlError.invalidRequest("Invalid accelerator policy '\(raw)'. Expected auto, hvf, or tcg.")
            }
            let clearCache = (obj["clearFallbackCache"] as? Bool) ?? true
            let shouldReboot = (obj["reboot"] as? Bool) ?? false
            awaitMain { emulator.setAccelPolicy(policy, clearFallbackCache: clearCache) }
            if shouldReboot {
                try awaitMain { try await emulator.reboot(accelOverride: policy) }
            }
            return try handleStatus(emulator: emulator)
        }
        if (obj["clearFallbackCache"] as? Bool) == true {
            awaitMain {
                emulator.setAccelPolicy(emulator.configuredAccelPolicy, clearFallbackCache: true)
            }
            return try handleStatus(emulator: emulator)
        }
        throw EmulatorControlError.invalidRequest("Provide 'policy' ('auto', 'hvf', or 'tcg') or 'retryHVF'.")
    }

    private func handleStatus(emulator: Emulator) throws -> HTTPResponse {
        let mainSnap = mainSync { () -> (
            state: String,
            on: Bool,
            running: Bool,
            error: String?,
            emuPaired: Bool,
            emuOnline: Bool,
            physPaired: Bool,
            accel: String,
            accelPolicy: String,
            accelFallbackReason: String?,
            pollFPS: Double,
            bootMetrics: EmulatorBootMetrics?,
            vhspReady: Bool,
            lastHotSwap: EmulatorHotSwapResult?,
            hotswapNotice: String?
        ) in
            let host = AppDelegate.shared
            return (
                emulator.stateName,
                emulator.on,
                emulator.state == .running,
                emulator.failureMessage,
                host.emulatorPhone != nil,
                host.emulatorTenant?.online ?? false,
                host.physicalPhone != nil,
                emulator.activeAccelerator.rawValue,
                emulator.configuredAccelPolicy.rawValue,
                emulator.accelFallbackReason,
                emulator.pollFPS,
                emulator.bootMetrics,
                emulator.vhspReady,
                emulator.lastHotSwap,
                emulator.hotswapRollbackNotice
            )
        }
        let os = emulator.currentOSStatus()
        let power = emulator.ramInspector.readPowerState()
        let cmps = emulator.ramInspector.readCompositorTelemetry()
        let vhsp = emulator.ramInspector.readHotSwapState()
        let pidRec = emulator.processGuard.readPIDRecord()
        let glass = VioletGlassDaemon.shared.statusSnapshot
        let vhspReady = mainSnap.vhspReady || (vhsp?.magicValid == true && vhsp?.ready == true)

        var hotswapDict: [String: Any] = [
            "ready": vhspReady,
        ]
        if let vhsp { hotswapDict["state"] = try encodeToJSONObject(vhsp) }
        if let last = mainSnap.lastHotSwap { hotswapDict["last"] = try encodeToJSONObject(last) }
        if let notice = mainSnap.hotswapNotice { hotswapDict["notice"] = notice }

        var dict: [String: Any] = [
            "ok": true,
            "pid": Int(getpid()),
            "supportDir": emulator.supportDirectory.path,
            "socketPath": socketPath ?? emulator.controlSocketURL.path,
            "state": mainSnap.state,
            "on": mainSnap.on,
            "running": mainSnap.running,
            "accel": mainSnap.accel,
            "accelPolicy": mainSnap.accelPolicy,
            "pollFPS": (mainSnap.pollFPS * 10.0).rounded() / 10.0,
            "ramAttached": emulator.ramInspector.isAttached,
            "vhspReady": vhspReady,
            "hotswap": hotswapDict,
            "emulatorPaired": mainSnap.emuPaired,
            "emulatorOnline": mainSnap.emuOnline,
            "physicalPhonePaired": mainSnap.physPaired,
            "os": try encodeToJSONObject(os),
            "shm": emulator.ramInspector.shmRing.statsSnapshot(),
            "glass": [
                "running": glass.running,
                "ready": glass.ready,
                "port": Int(glass.port),
                "baseURL": glass.baseURL as Any,
                "pid": glass.pid.map(Int.init) as Any,
            ],
        ]
        if let err = mainSnap.error { dict["error"] = err }
        if let reason = mainSnap.accelFallbackReason { dict["accelFallbackReason"] = reason }
        if let bm = mainSnap.bootMetrics { dict["bootMetrics"] = try encodeToJSONObject(bm) }
        if let power { dict["power"] = try encodeToJSONObject(power) }
        if let cmps {
            dict["compositor"] = try encodeToJSONObject(cmps)
            dict["compositorMs"] = [
                "lastMs": cmps.lastFrameMs,
                "avgMs": cmps.avgFrameMs,
                "maxMs": cmps.maxFrameMs,
            ]
        }
        if let pidRec { dict["pidRecord"] = try encodeToJSONObject(pidRec) }
        return jsonDict(dict)
    }

    private func handlePower(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let action = (obj["action"] as? String)?.lowercased() else {
            throw EmulatorControlError.invalidRequest("Missing 'action' (key|wake|battery).")
        }
        guard emulator.ramInspector.isAttached else {
            throw EmulatorControlError.conflict("Emulator RAM is not attached.")
        }
        let ok: Bool
        switch action {
        case "key":
            let holdMs = (obj["holdMs"] as? Int) ?? 120
            ok = emulator.pressPowerKey(holdMs: holdMs)
        case "wake":
            ok = emulator.wake()
        case "sleep":
            ok = emulator.ramInspector.shmRing.power(op: 1).ok
        case "toggle":
            ok = emulator.ramInspector.shmRing.power(op: 2).ok
        case "off":
            ok = emulator.ramInspector.shmRing.power(op: 3).ok
        case "reboot":
            ok = emulator.ramInspector.shmRing.power(op: 4).ok
        case "battery":
            guard let pct = obj["percent"] as? Int else {
                throw EmulatorControlError.invalidRequest("Missing integer 'percent' (0...100).")
            }
            ok = emulator.setBattery(percent: pct)
        default:
            throw EmulatorControlError.invalidRequest("Unsupported power action '\(action)'.")
        }
        guard ok else {
            throw EmulatorControlError.conflict("Power register is unavailable.")
        }
        var out: [String: Any] = ["ok": true, "action": action]
        if let pw = emulator.ramInspector.readPowerState() {
            out["power"] = try encodeToJSONObject(pw)
        }
        return jsonDict(out)
    }

    private func handleScreenshot(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let source = (req.query["source"] ?? "ram").lowercased()
        let format = (req.query["format"] ?? "png").lowercased()

        let pngData: Data
        switch source {
        case "ram":
            guard let data = emulator.captureScreenshotPNG() else {
                throw EmulatorControlError.conflict("Emulator framebuffer RAM is not attached.")
            }
            pngData = data
        case "phonelink":
            pngData = try awaitMain { try await emulator.capturePhoneLinkScreenshotPNG() }
        default:
            throw EmulatorControlError.invalidRequest("Unsupported screenshot source '\(source)'. Expected ram|phonelink.")
        }

        if format == "json" {
            return jsonDict([
                "ok": true,
                "format": "png",
                "source": source,
                "width": Emulator.width,
                "height": Emulator.height,
                "imageBase64": pngData.base64EncodedString(),
            ])
        } else if format == "png" {
            return HTTPResponse(status: 200, contentType: "image/png", body: pngData)
        } else {
            throw EmulatorControlError.invalidRequest("Unsupported screenshot format '\(format)'. Expected png|json.")
        }
    }

    private func handleInputTouch(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let x = obj["x"] as? Int, let y = obj["y"] as? Int, let down = obj["down"] as? Bool else {
            throw EmulatorControlError.invalidRequest("Expected {\"x\": Int, \"y\": Int, \"down\": Bool}.")
        }
        guard emulator.touchPixel(x: x, y: y, down: down) else {
            throw EmulatorControlError.conflict("Emulator touch channel is not running.")
        }
        return jsonDict(["ok": true])
    }

    private func handleInputTap(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let x = obj["x"] as? Int, let y = obj["y"] as? Int else {
            throw EmulatorControlError.invalidRequest("Expected {\"x\": Int, \"y\": Int}.")
        }
        let holdMs = (obj["holdMs"] as? Int) ?? 60
        try awaitMain { try await emulator.tap(x: x, y: y, holdMs: holdMs) }
        return jsonDict(["ok": true])
    }

    private func handleInputSwipe(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let x1 = obj["x1"] as? Int,
              let y1 = obj["y1"] as? Int,
              let x2 = obj["x2"] as? Int,
              let y2 = obj["y2"] as? Int else {
            throw EmulatorControlError.invalidRequest("Expected {\"x1\": Int, \"y1\": Int, \"x2\": Int, \"y2\": Int}.")
        }
        let durationMs = (obj["durationMs"] as? Int) ?? 350
        try awaitMain { try await emulator.swipe(x1: x1, y1: y1, x2: x2, y2: y2, durationMs: durationMs) }
        return jsonDict(["ok": true])
    }

    private func handleInputText(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let text = obj["text"] as? String else {
            throw EmulatorControlError.invalidRequest("Expected {\"text\": String}.")
        }
        let res = try awaitMain { try await emulator.sendText(text) }
        var out: [String: Any] = [
            "ok": res.ok,
            "status": Int(res.status),
            "events": Int(res.arg0),
            "roundTripUs": res.roundTripUs,
        ]
        if let err = res.errorMessage, !res.ok { out["error"] = err }
        return HTTPResponse(
            status: res.ok ? 200 : (res.status == -13 ? 423 : 400),
            contentType: "application/json; charset=utf-8",
            body: try JSONSerialization.data(withJSONObject: out, options: [.sortedKeys])
        )
    }

    private func handleInputKey(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        let code: UInt16
        if let rawCode = obj["code"] as? Int {
            code = UInt16(clamping: max(0, rawCode))
        } else if let name = (obj["key"] as? String)?.lowercased() {
            switch name {
            case "vol_up", "volume_up": code = EmulatorShmRing.keyVolUp
            case "vol_down", "volume_down": code = EmulatorShmRing.keyVolDown
            case "home": code = EmulatorShmRing.keyHome
            case "power": code = EmulatorShmRing.keyPower
            case "enter", "return": code = EmulatorShmRing.keyHidBase | 0x28
            case "escape", "esc": code = EmulatorShmRing.keyHidBase | 0x29
            case "backspace", "delete": code = EmulatorShmRing.keyHidBase | 0x2a
            case "tab": code = EmulatorShmRing.keyHidBase | 0x2b
            case "space": code = EmulatorShmRing.keyHidBase | 0x2c
            case "right", "arrow_right": code = EmulatorShmRing.keyHidBase | 0x4f
            case "left", "arrow_left": code = EmulatorShmRing.keyHidBase | 0x50
            case "down", "arrow_down": code = EmulatorShmRing.keyHidBase | 0x51
            case "up", "arrow_up": code = EmulatorShmRing.keyHidBase | 0x52
            default:
                throw EmulatorControlError.invalidRequest("Unknown key '\(name)'.")
            }
        } else {
            throw EmulatorControlError.invalidRequest("Expected 'code' or 'key'.")
        }
        let actionStr = (obj["action"] as? String ?? "tap").lowercased()
        let action: UInt32
        switch actionStr {
        case "up": action = 0
        case "down": action = 1
        case "tap": action = 2
        default:
            throw EmulatorControlError.invalidRequest("Unsupported key action '\(actionStr)' (expected down|up|tap).")
        }
        let res = try awaitMain { try await emulator.sendKey(code: code, action: action) }
        var out: [String: Any] = [
            "ok": res.ok,
            "code": Int(code),
            "action": actionStr,
            "roundTripUs": res.roundTripUs,
        ]
        if let err = res.errorMessage, !res.ok { out["error"] = err }
        return HTTPResponse(
            status: res.ok ? 200 : (res.status == -13 ? 423 : 400),
            contentType: "application/json; charset=utf-8",
            body: try JSONSerialization.data(withJSONObject: out, options: [.sortedKeys])
        )
    }

    private func handleInputMultiTouch(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let rawContacts = obj["contacts"] as? [[String: Any]] else {
            throw EmulatorControlError.invalidRequest("Expected {\"contacts\": [...]}.")
        }
        let contacts: [ShmTouchContact] = rawContacts.prefix(EmulatorShmRing.maxContacts).compactMap { c in
            guard let x = c["x"] as? Int, let y = c["y"] as? Int else { return nil }
            let slot = UInt8(clamping: max(0, min(15, (c["slot"] as? Int) ?? 0)))
            let stateVal: UInt8
            if let sInt = c["state"] as? Int {
                stateVal = UInt8(clamping: max(1, min(3, sInt)))
            } else if let sStr = (c["state"] as? String)?.lowercased() {
                switch sStr {
                case "down": stateVal = 1
                case "move": stateVal = 2
                case "up": stateVal = 3
                default: stateVal = 2
                }
            } else if let dBool = c["down"] as? Bool {
                stateVal = dBool ? 2 : 3
            } else {
                stateVal = 2
            }
            return ShmTouchContact(x: x, y: y, slotId: slot, state: stateVal)
        }
        let resetAll = (obj["resetAll"] as? Bool) ?? contacts.isEmpty
        let sent = emulator.sendMultiTouch(contacts: contacts, resetAll: resetAll)
        guard sent.ok else {
            throw EmulatorControlError.conflict("VSHM Display touch channel is not ready.")
        }
        var out: [String: Any] = ["ok": true, "seq": sent.seq, "count": contacts.count]
        if (obj["waitAck"] as? Bool) == true {
            let timeoutMs = max(1, min(5000, (obj["timeoutMs"] as? Int) ?? 300))
            let ack = emulator.ramInspector.shmRing.waitForDisplayTouchAck(seq: sent.seq, timeoutMs: timeoutMs)
            out["acked"] = ack.acked
            out["displayGuestNs"] = ack.displayGuestNs
            out["roundTripUs"] = ack.roundTripUs
        }
        return jsonDict(out)
    }

    private func handlePatchInitfs(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        let base = (obj["base"] as? String) ?? "active"
        let reboot = (obj["reboot"] as? Bool) ?? true
        let removePaths = (obj["remove"] as? [String]) ?? []
        let titles = (obj["titles"] as? [String: String]) ?? [:]

        var setFiles: [(path: String, data: Data, mode: UInt32)] = []
        if let rawSets = obj["set"] as? [[String: Any]] {
            for item in rawSets {
                guard let guestPath = item["path"] as? String, !guestPath.isEmpty else {
                    throw EmulatorControlError.invalidRequest("Each 'set' item requires 'path'.")
                }
                let data = try loadPayloadData(
                    sourcePath: item["sourcePath"] as? String,
                    base64: item["dataBase64"] as? String,
                    maxBytes: Self.maxCPIOBytes,
                    label: guestPath
                )
                let mode: UInt32
                if let m = item["mode"] as? Int, m > 0 {
                    mode = UInt32(m)
                } else if let m = item["mode"] as? UInt32, m > 0 {
                    mode = m
                } else {
                    let isExec = guestPath.hasPrefix("apps/") && !guestPath.hasPrefix("apps/.")
                    mode = isExec ? 0o100755 : 0o100644
                }
                setFiles.append((path: guestPath, data: data, mode: mode))
            }
        }

        let op = EmulatorCPIO.PatchOperation(setFiles: setFiles, removePaths: removePaths, homeTitles: titles)
        let res = try awaitMain { try await emulator.patchInitfs(base: base, operation: op, rebootIfRunning: reboot) }
        return try jsonCombinedWithCodable(
            [
                "ok": true,
                "entryCount": res.entryCount,
                "byteCount": res.byteCount,
                "rebooted": res.rebooted,
            ],
            extraKey: "status",
            codable: res.status
        )
    }

    private func handleApplyOS(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        let initfsURL = try optionalExistingFileURL(obj["initfsPath"] as? String, label: "initfsPath")
        let imageURL = try optionalExistingFileURL(obj["imagePath"] as? String, label: "imagePath")
        let planURL = try optionalExistingFileURL(obj["planPath"] as? String, label: "planPath")
        let floorURL = try optionalExistingFileURL(obj["rollbackFloorPath"] as? String, label: "rollbackFloorPath")
        let description = obj["description"] as? String
        let reboot = (obj["reboot"] as? Bool) ?? true

        let res = try awaitMain {
            try await emulator.applyOS(
                initfsSource: initfsURL,
                imageSource: imageURL,
                planSource: planURL,
                rollbackFloorSource: floorURL,
                description: description,
                rebootIfRunning: reboot
            )
        }
        return try jsonCombinedWithCodable(
            ["ok": true, "rebooted": res.rebooted],
            extraKey: "status",
            codable: res.status
        )
    }

    private func handleListApps(emulator: Emulator) -> HTTPResponse {
        let snap = mainSync {
            (list: emulator.listApps(), initfsNames: emulator.listInitfsAppNames())
        }
        let appsPayload: [[String: Any]] = snap.list.apps.map { app in
            var row: [String: Any] = [
                "name": app.name,
                "title": app.title,
                "builtIn": app.builtIn,
                "runningOnPhone": app.runningOnPhone,
            ]
            if let bytes = app.bytes { row["bytes"] = bytes }
            return row
        }
        let initfsPayload: [[String: Any]] = snap.list.initfsApps.map {
            ["name": $0.name, "title": $0.title]
        }
        var out: [String: Any] = [
            "ok": true,
            "online": snap.list.online,
            "apps": appsPayload,
            "initfsApps": initfsPayload,
            "initfsAppNames": snap.initfsNames,
        ]
        if let free = snap.list.freeBytes { out["freeBytes"] = free }
        if let py = snap.list.pythonInstalled { out["pythonInstalled"] = py }
        return jsonDict(out)
    }

    private func handleInstallApp(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let name = obj["name"] as? String, !name.isEmpty else {
            throw EmulatorControlError.invalidRequest("Missing 'name' field.")
        }
        let title = obj["title"] as? String
        let launch = (obj["launch"] as? Bool) ?? false
        let forceReboot = (obj["reboot"] as? Bool) ?? false

        let bundleData: Data?
        if let bPath = obj["bundlePath"] as? String, !bPath.isEmpty {
            bundleData = try loadFileData(at: bPath, maxBytes: 128 * 1024 * 1024, label: "bundlePath")
        } else {
            bundleData = nil
        }

        let binaryData: Data?
        if let binPath = obj["binaryPath"] as? String, !binPath.isEmpty {
            binaryData = try loadFileData(at: binPath, maxBytes: Self.maxCPIOBytes, label: "binaryPath")
        } else if let b64 = obj["dataBase64"] as? String, !b64.isEmpty {
            guard let decoded = Data(base64Encoded: b64) else {
                throw EmulatorControlError.invalidRequest("Invalid dataBase64 payload.")
            }
            binaryData = decoded
        } else {
            binaryData = nil
        }

        let manifestText: String?
        if let mPath = obj["manifestPath"] as? String, !mPath.isEmpty {
            let mData = try loadFileData(at: mPath, maxBytes: 1024 * 1024, label: "manifestPath")
            guard let text = String(data: mData, encoding: .utf8) else {
                throw EmulatorControlError.invalidRequest("manifestPath is not valid UTF-8.")
            }
            manifestText = text
        } else {
            manifestText = obj["manifest"] as? String
        }

        let res = try awaitMain {
            try await emulator.installApp(
                name: name,
                title: title,
                bundleData: bundleData,
                binaryData: binaryData,
                manifestText: manifestText,
                launch: launch,
                allowHotSwap: !forceReboot
            )
        }
        return jsonDict([
            "ok": true,
            "name": name,
            "method": res.method,
            "rebooted": res.rebooted,
            "launched": res.launched,
        ])
    }

    private func handleHotSwapApp(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let name = obj["name"] as? String, !name.isEmpty else {
            throw EmulatorControlError.invalidRequest("Missing 'name' field.")
        }
        let title = obj["title"] as? String
        let launch = (obj["launch"] as? Bool) ?? true
        let persist = (obj["persist"] as? Bool) ?? true
        let binaryData = try loadPayloadData(
            sourcePath: obj["binaryPath"] as? String,
            base64: obj["dataBase64"] as? String,
            maxBytes: EmulatorRAMInspector.hotswapMaxPayloadBytes,
            label: "binaryPath"
        )
        let res = try awaitMain {
            try await emulator.hotSwapApp(
                name: name,
                binaryData: binaryData,
                title: title,
                launch: launch,
                persist: persist
            )
        }
        return try jsonCombinedWithCodable(
            [
                "name": res.appName,
                "method": "hotswap",
                "rebooted": false,
                "launched": launch && res.ok,
            ],
            codable: res
        )
    }

    private func handleRollbackHotSwap(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try optionalJSONDict(req.body)
        let name = obj["name"] as? String
        let toStock = (obj["toStock"] as? Bool) ?? true
        let res = try awaitMain {
            try await emulator.rollbackHotSwap(name: name, toStock: toStock)
        }
        return try jsonCombinedWithCodable(
            [
                "name": res.appName,
            ],
            codable: res
        )
    }

    private func handleDataPush(req: HTTPRequest, emulator: Emulator) throws -> HTTPResponse {
        let obj = try requiredJSONDict(req.body)
        guard let relPath = obj["relPath"] as? String, !relPath.isEmpty else {
            throw EmulatorControlError.invalidRequest("Missing 'relPath' field.")
        }
        let data = try loadPayloadData(
            sourcePath: obj["sourcePath"] as? String,
            base64: obj["dataBase64"] as? String,
            maxBytes: Self.maxBodyBytes,
            label: relPath
        )
        let pushedPath = try emulator.pushData(relativePath: relPath, data: data)
        return jsonDict(["ok": true, "path": pushedPath, "bytes": data.count])
    }

    // MARK: - Concurrency & File Helpers

    private func mainSync<T>(_ work: @MainActor @escaping () -> T) -> T {
        if Thread.isMainThread {
            return MainActor.assumeIsolated { work() }
        }
        return DispatchQueue.main.sync {
            MainActor.assumeIsolated { work() }
        }
    }

    private func awaitMain(_ work: @escaping @MainActor () async -> Void) {
        let sem = DispatchSemaphore(value: 0)
        Task { @MainActor in
            await work()
            sem.signal()
        }
        sem.wait()
    }

    private func awaitMain<T>(_ work: @escaping @MainActor () async throws -> T) throws -> T {
        let sem = DispatchSemaphore(value: 0)
        var outcome: Result<T, Error>?
        Task { @MainActor in
            do {
                outcome = .success(try await work())
            } catch {
                outcome = .failure(error)
            }
            sem.signal()
        }
        sem.wait()
        return try outcome!.get()
    }

    private func requiredJSONDict(_ data: Data) throws -> [String: Any] {
        guard !data.isEmpty,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw EmulatorControlError.invalidRequest("Expected JSON object request body.")
        }
        return obj
    }

    private func optionalJSONDict(_ data: Data) throws -> [String: Any] {
        guard !data.isEmpty else { return [:] }
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw EmulatorControlError.invalidRequest("Expected JSON object request body.")
        }
        return obj
    }

    private func optionalExistingFileURL(_ raw: String?, label: String) throws -> URL? {
        guard let raw = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            return nil
        }
        let url = URL(fileURLWithPath: raw).standardizedFileURL
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), !isDir.boolValue else {
            throw EmulatorControlError.notFound("File not found for \(label): \(url.path)")
        }
        return url
    }

    private func loadFileData(at rawPath: String, maxBytes: Int, label: String) throws -> Data {
        let url = URL(fileURLWithPath: rawPath).standardizedFileURL
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), !isDir.boolValue else {
            throw EmulatorControlError.notFound("File not found for \(label): \(url.path)")
        }
        let attrs = try FileManager.default.attributesOfItem(atPath: url.path)
        let size = (attrs[.size] as? NSNumber)?.intValue ?? 0
        guard size <= maxBytes else {
            throw EmulatorControlError.invalidRequest("File for \(label) exceeds \(maxBytes) bytes.")
        }
        return try Data(contentsOf: url, options: .mappedIfSafe)
    }

    private func loadPayloadData(sourcePath: String?, base64: String?, maxBytes: Int, label: String) throws -> Data {
        if let sourcePath, !sourcePath.isEmpty {
            return try loadFileData(at: sourcePath, maxBytes: maxBytes, label: label)
        }
        if let base64 {
            guard let data = Data(base64Encoded: base64), data.count <= maxBytes else {
                throw EmulatorControlError.invalidRequest("Invalid or oversized base64 payload for \(label).")
            }
            return data
        }
        throw EmulatorControlError.invalidRequest("Provide 'sourcePath' or 'dataBase64' for \(label).")
    }

    private func encodeToJSONObject<T: Encodable>(_ value: T) throws -> Any {
        let data = try Self.encodeJSON(value)
        return try JSONSerialization.jsonObject(with: data)
    }

    private func jsonCombinedWithCodable<T: Encodable>(
        _ base: [String: Any],
        extraKey: String? = nil,
        codable: T
    ) throws -> HTTPResponse {
        var dict = base
        let encoded = try encodeToJSONObject(codable)
        if let extraKey {
            dict[extraKey] = encoded
        } else if let obj = encoded as? [String: Any] {
            for (k, v) in obj where dict[k] == nil {
                dict[k] = v
            }
        }
        return jsonDict(dict)
    }

    private func jsonDict(_ dict: [String: Any], status: Int = 200) -> HTTPResponse {
        let data = (try? JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys])) ?? Data("{\"ok\":false}".utf8)
        return HTTPResponse(status: status, contentType: "application/json", body: data)
    }

    private func jsonError(status: Int, message: String) -> HTTPResponse {
        jsonDict(["ok": false, "error": message], status: status)
    }

    private static func encodeJSON<T: Encodable>(_ value: T) throws -> Data {
        let enc = JSONEncoder()
        enc.outputFormatting = [.sortedKeys]
        enc.dateEncodingStrategy = .iso8601
        return try enc.encode(value)
    }

    private func sendError(fd: Int32, status: Int, message: String) {
        let resp = jsonError(status: status, message: message)
        sendResponse(fd: fd, status: resp.status, contentType: resp.contentType, body: resp.body)
    }

    private func sendResponse(fd: Int32, status: Int, contentType: String, body: Data) {
        let reason: String
        switch status {
        case 200: reason = "OK"
        case 400: reason = "Bad Request"
        case 404: reason = "Not Found"
        case 409: reason = "Conflict"
        case 413: reason = "Payload Too Large"
        case 503: reason = "Service Unavailable"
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
