// BroAgent: bridges Violet Agent.app's Moto audio & control stream into the
// local pixel-voice (Bro) server over wss://127.0.0.1:9443/violet/voice.
//
// Lifecycle:
// - Stays in lightweight Standby when idle (no OpenAI Live session running).
// - Wakes automatically when the Moto sends real speech (non-zero gated PCM)
//   or when the user types a message in the Mac window.
// - When a session ends (session.closed / normal close 1000), returns to
//   Standby with a short echo cooldown instead of auto-restarting.
import Foundation

final class BroAgent: NSObject, VoiceBackend, URLSessionDelegate, URLSessionWebSocketDelegate {
    var onBus: ([String: Any]) -> Void = { _ in }
    var onControl: ([String: Any]) -> Void = { _ in }
    var onPCM: (UInt32, Data) -> Void = { _, _ in }
    var onCall: (Int, String, [String: Any]) -> Void = { _, _, _ in }
    var onBuild: (Int, String) -> Void = { _, _ in }
    var onBuildUpdate: (Int, String) -> Void = { _, _ in }
    var onBuildCancel: (Int) -> Void = { _ in }
    var onDashboard: (String) -> Void = { _ in }
    var onFailed: (String) -> Void = { _ in }
    private(set) var ready = false

    private var session: URLSession?
    private var task: URLSessionWebSocketTask?
    private var wsReady = false
    private var connecting = false
    private var stopped = false
    private var phoneOnline = false
    private var startedAt = Date()
    private var wakeCooldownUntil = Date.distantPast
    private var heartbeatTimer: Timer?
    private var pendingText: String?

    // Audio uplink state: 16 kHz s16le -> AGC -> 24 kHz s16le -> 100 ms chunks (4800 bytes)
    private var recentPeak: Float = 0.01
    private var gain: Float = 8
    private var lastSample: Float = 0
    private var uplinkBuffer = Data()
    private var preRollBuffer = Data()
    private let uplinkChunkBytes = 4800      // 100 ms at 24 kHz mono s16le
    private let maxPreRollBytes = 4800 * 15  // up to 1.5 s buffered while WebSocket connects

    // Transcript & playback state
    private var segment: UInt32 = 1
    private var speaking = false
    private var lastRole = ""
    private var userBuffer = ""
    private var assistantBuffer = ""
    private var replySeq = 0
    private var currentReplyId = "bro-0"

    private let endpointURL: URL = {
        let raw = ProcessInfo.processInfo.environment["BRO_VOICE_URL"] ?? "wss://127.0.0.1:9443/violet/voice"
        return URL(string: raw) ?? URL(string: "wss://127.0.0.1:9443/violet/voice")!
    }()

    private let tokenPath: URL = {
        if let env = ProcessInfo.processInfo.environment["BRO_PAIR_TOKEN_PATH"] {
            return URL(fileURLWithPath: env)
        }
        return URL(fileURLWithPath: NSHomeDirectory() + "/.config/pixel-voice/pair-token")
    }()

    func start() -> Bool {
        stopped = false
        ready = true
        enterStandby(cooldown: 0, note: "Standby — tap Moto orb to start")
        return true
    }

    private func enterStandby(cooldown: TimeInterval, note: String) {
        disconnectSocket()
        wakeCooldownUntil = Date().addingTimeInterval(cooldown)
        ready = !stopped
        onBus(["kind": "ready", "seconds": "0", "backend": "bro", "model": note])
        onBus(["kind": "status", "state": "listening"])
    }

    private func readPairToken() -> String? {
        guard let raw = try? String(contentsOf: tokenPath, encoding: .utf8) else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    private func connect() {
        guard !stopped, !connecting, task == nil else { return }
        guard let token = readPairToken() else {
            onFailed("Missing pixel-voice pair token at \(tokenPath.path)")
            return
        }

        connecting = true
        startedAt = Date()
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 15
        let s = URLSession(configuration: cfg, delegate: self, delegateQueue: .main)
        session = s

        var req = URLRequest(url: endpointURL)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let ws = s.webSocketTask(with: req)
        task = ws
        ws.resume()
        receiveNext()
        startHeartbeat()
    }

    private func disconnectSocket() {
        heartbeatTimer?.invalidate()
        heartbeatTimer = nil
        task?.cancel(with: .normalClosure, reason: nil)
        task = nil
        session?.invalidateAndCancel()
        session = nil
        wsReady = false
        connecting = false
        speaking = false
        uplinkBuffer.removeAll(keepingCapacity: true)
        preRollBuffer.removeAll(keepingCapacity: true)
    }

    private func startHeartbeat() {
        heartbeatTimer?.invalidate()
        heartbeatTimer = Timer.scheduledTimer(withTimeInterval: 4.5, repeats: true) { [weak self] _ in
            guard let self, !self.stopped, let ws = self.task else { return }
            ws.sendPing { error in
                if error != nil {
                    DispatchQueue.main.async { self.handleEnd("Bro WebSocket ping failed", cooldown: 2.5) }
                }
            }
        }
    }

    /// Cleanly ends the active Bro session and returns to Standby (never auto-restarts).
    private func handleEnd(_ why: String, cooldown: TimeInterval) {
        guard !stopped else { return }
        flushUserTurnIfNeeded()
        flushAssistantTurnIfNeeded()
        if speaking {
            speaking = false
            segment &+= 1
            onControl(["type": "stop"])
        }
        enterStandby(cooldown: cooldown, note: "Standby (\(why))")
    }

    private func sendJSON(_ obj: [String: Any]) {
        guard let ws = task, let data = try? JSONSerialization.data(withJSONObject: obj),
              let text = String(data: data, encoding: .utf8) else { return }
        ws.send(.string(text)) { [weak self] error in
            if let error {
                DispatchQueue.main.async { self?.handleEnd(error.localizedDescription, cooldown: 2.5) }
            }
        }
    }

    private func receiveNext() {
        task?.receive { [weak self] result in
            DispatchQueue.main.async {
                guard let self, !self.stopped else { return }
                switch result {
                case .success(let message):
                    switch message {
                    case .string(let text): self.handleMessage(text)
                    case .data(let data):
                        if let text = String(data: data, encoding: .utf8) { self.handleMessage(text) }
                    @unknown default: break
                    }
                    self.receiveNext()
                case .failure(let error):
                    if self.task != nil {
                        self.handleEnd(error.localizedDescription, cooldown: 2.5)
                    }
                }
            }
        }
    }

    private func flushUserTurnIfNeeded() {
        let trimmed = userBuffer.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        userBuffer = ""
        onBus(["kind": "user_turn", "text": trimmed])
    }

    private func flushAssistantTurnIfNeeded(interrupted: Bool = false) {
        let trimmed = assistantBuffer.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        assistantBuffer = ""
        onBus(["kind": "rose_turn", "id": currentReplyId, "text": trimmed, "interrupted": interrupted])
    }

    private func flushUplinkChunks() {
        while uplinkBuffer.count >= uplinkChunkBytes {
            let chunk = uplinkBuffer.prefix(uplinkChunkBytes)
            uplinkBuffer.removeFirst(uplinkChunkBytes)
            sendJSON(["type": "session.input_audio.append", "audio": chunk.base64EncodedString()])
        }
    }

    private func handleMessage(_ text: String) {
        guard let data = text.data(using: .utf8),
              let e = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let type = e["type"] as? String else { return }

        switch type {
        case "watch.ready":
            wsReady = true
            connecting = false
            ready = true
            let elapsed = String(format: "%.1f", Date().timeIntervalSince(startedAt))
            let modelLabel = e["model"] as? String ?? "Bro"
            onBus(["kind": "ready", "seconds": elapsed, "backend": "bro", "model": modelLabel])
            onBus(["kind": "status", "state": "listening"])
            if !preRollBuffer.isEmpty {
                uplinkBuffer.append(preRollBuffer)
                preRollBuffer.removeAll(keepingCapacity: true)
                flushUplinkChunks()
            }
            if let queued = pendingText {
                pendingText = nil
                sendJSON(["type": "violet.text", "text": queued])
            }

        case "session.output_audio.delta":
            guard let encoded = e["delta"] as? String, let pcm24k = Data(base64Encoded: encoded), !pcm24k.isEmpty else { return }
            if !speaking {
                speaking = true
                onBus(["kind": "rose_audio_start"])
            }
            onPCM(segment, pcm24k)

        case "session.input_transcript.delta":
            let delta = e["delta"] as? String ?? ""
            if lastRole != "user" {
                flushAssistantTurnIfNeeded()
                if speaking {
                    speaking = false
                    segment &+= 1
                    onControl(["type": "stop"])
                }
                lastRole = "user"
                userBuffer = ""
                onBus(["kind": "status", "state": "listening"])
            }
            userBuffer += delta
            onBus(["kind": "partial", "text": userBuffer])

        case "session.output_transcript.delta":
            let delta = e["delta"] as? String ?? ""
            if lastRole != "assistant" {
                flushUserTurnIfNeeded()
                lastRole = "assistant"
                assistantBuffer = ""
                replySeq += 1
                currentReplyId = "bro-\(replySeq)"
                segment &+= 1
            }
            assistantBuffer += delta
            onBus(["kind": "rose_partial", "id": currentReplyId, "text": assistantBuffer])

        case "watch.progress":
            flushUserTurnIfNeeded()
            onBus(["kind": "status", "state": "thinking"])

        case "watch.result":
            let state = e["state"] as? String ?? "completed"
            if state == "failed", let txt = e["text"] as? String, !txt.isEmpty {
                onBus(["kind": "warning", "text": txt])
            }

        case "violet.call":
            let id = e["id"] as? Int ?? 0
            let name = e["name"] as? String ?? ""
            let args = e["args"] as? [String: Any] ?? [:]
            onCall(id, name, args)

        case "violet.build":
            let id = e["id"] as? Int ?? 0
            let request = e["request"] as? String ?? ""
            onBuild(id, request)

        case "watch.error":
            let msg = e["message"] as? String ?? "Bro session error"
            handleEnd(msg, cooldown: 2.5)

        case "error":
            let err = e["error"] as? [String: Any]
            let msg = err?["message"] as? String ?? "OpenAI Live error"
            handleEnd(msg, cooldown: 2.5)

        case "session.closed":
            handleEnd("ended", cooldown: 3.0)

        default:
            break
        }
    }

    // MARK: VoiceBackend

    /// Receives 16 kHz mono s16le PCM from Moto. Only forwards audio while a
    /// Bro session is active (started via the Moto orb button or typed text).
    func feed(_ pcm: Data) {
        guard !stopped, (wsReady || connecting), pcm.count >= 2 else { return }
        let sampleCount = pcm.count / 2
        var peak: Float = 0
        let g = gain
        var scaled = [Float](repeating: 0, count: sampleCount)
        pcm.withUnsafeBytes { raw in
            let s = raw.bindMemory(to: Int16.self)
            for i in 0..<sampleCount {
                let v = Float(Int16(littleEndian: s[i]))
                peak = max(peak, abs(v) / 32768)
                scaled[i] = max(-32767, min(32767, v * g))
            }
        }

        recentPeak = max(peak, recentPeak * 0.97)
        gain = min(20, 0.25 / max(recentPeak, 0.0125))

        // Linear 16 kHz -> 24 kHz upsampling (ratio 3/2).
        let outCount = (sampleCount * 3) / 2
        var out = Data(count: outCount * 2)
        out.withUnsafeMutableBytes { dst in
            let d = dst.bindMemory(to: Int16.self)
            for j in 0..<outCount {
                let srcPos = Float(j) * (2.0 / 3.0)
                let idx = Int(srcPos)
                let frac = srcPos - Float(idx)
                let s0 = idx < sampleCount ? scaled[idx] : (scaled.last ?? lastSample)
                let s1 = (idx + 1) < sampleCount ? scaled[idx + 1] : s0
                let interp = s0 + (s1 - s0) * frac
                d[j] = Int16(max(-32767, min(32767, interp))).littleEndian
            }
        }
        if let last = scaled.last { lastSample = last }

        if wsReady {
            uplinkBuffer.append(out)
            flushUplinkChunks()
        } else if connecting {
            preRollBuffer.append(out)
            if preRollBuffer.count > maxPreRollBytes {
                preRollBuffer.removeFirst(preRollBuffer.count - maxPreRollBytes)
            }
        }
    }

    func phone(online: Bool) {
        phoneOnline = online
        if !online, task != nil {
            handleEnd("phone offline", cooldown: 1.0)
        }
    }

    func setListening(_ listening: Bool, explicitToggle: Bool) {
        guard !stopped else { return }
        if !listening {
            if wsReady {
                sendJSON(["type": "session.close"])
            }
            if task != nil || connecting {
                handleEnd("muted", cooldown: 0)
            }
        } else if explicitToggle {
            if task == nil && !connecting {
                connect()
            }
        }
    }

    func client(_ msg: [String: Any]) {
        if msg["type"] as? String == "stopped" || msg["type"] as? String == "drained" {
            if speaking {
                speaking = false
                flushAssistantTurnIfNeeded()
                onBus(["kind": "status", "state": "listening"])
            }
        }
    }

    func text(_ t: String) {
        guard !stopped else { return }
        if wsReady {
            sendJSON(["type": "violet.text", "text": t])
        } else {
            pendingText = t
            connect()
        }
    }

    func interrupt() {
        if wsReady {
            sendJSON(["type": "session.close"])
        }
        speaking = false
        segment &+= 1
        flushAssistantTurnIfNeeded(interrupted: true)
        onControl(["type": "stop"])
        handleEnd("ended", cooldown: 3.0)
    }

    func rename(_ name: String) {
        onBus(["kind": "assistant_name", "name": name])
    }

    func answer(_ id: Int, _ result: [String: Any]) {
        sendJSON(["type": "violet.answer", "id": id, "result": result])
    }

    func buildProgress(_ task: Int, _ detail: String) {
        sendJSON(["type": "violet.build_progress", "id": task, "detail": detail])
    }

    func buildDone(_ task: Int, status: String, result: String) {
        sendJSON(["type": "violet.build_done", "id": task, "status": status, "result": result])
    }

    func terminate() {
        stopped = true
        if wsReady {
            sendJSON(["type": "session.close"])
        }
        disconnectSocket()
    }

    // MARK: URLSessionDelegate (allow loopback self-signed cert on 127.0.0.1 / localhost only)

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        let host = challenge.protectionSpace.host
        if challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
           (host == "127.0.0.1" || host == "localhost"),
           let trust = challenge.protectionSpace.serverTrust {
            completionHandler(.useCredential, URLCredential(trust: trust))
            return
        }
        completionHandler(.performDefaultHandling, nil)
    }

    func urlSession(_ session: URLSession, webSocketTask: URLSessionWebSocketTask,
                    didCloseWith closeCode: URLSessionWebSocketTask.CloseCode, reason: Data?) {
        DispatchQueue.main.async { [weak self] in
            guard let self, self.task != nil else { return }
            self.handleEnd("ended", cooldown: 3.0)
        }
    }
}
