// Phone apps' own lines in Violet's voice (docs/agent-protocol.md, "Apps and
// the model": speak). An app on the phone sends its lines through
// /dev/violet/agent; the phone's Agent sends them here as `tts`. No model
// is involved: the phone's voice server renders each line with the voice the
// user chose for Violet (violet_voice/app_speech.py), and each clip goes back
// as µ-law in 0x25 records, then `tts_clip`, ending with `tts_result`.
// Everything goes on the bulk queue, in order, so the clips never hold up
// Violet's live speech on the direct path.
import Foundation

/// One phone's speech requests, rendered one at a time by its voice server.
final class AppSpeechService {
    struct Job {
        let id: Int
        let app: String
        let lines: [String]
        /// The voice server's id for this render, once it started.
        var token: Int?
        var count = 0
    }

    /// Requests one phone may have waiting, as for the model (AppModelService.maxPerPhone).
    static let maxQueued = 4
    static let maxLines = 48
    static let maxLineCharacters = 240
    static let maxCharacters = 6000
    /// 20 s at 24 kHz: the most of one clip the phone takes.
    static let maxClipSamples = 24000 * 20
    /// How long a render may go without a clip.
    static let idleTimeout: TimeInterval = 60

    /// A JSON message for the phone, on the bulk queue.
    var send: ([String: Any]) -> Void = { _ in }
    /// A 0x25 record's body for the phone, on the bulk queue.
    var sendRecord: (Data) -> Void = { _ in }
    /// Forget the 0x25 records of request `id` that have not left yet.
    var dropRecords: (Int) -> Void = { _ in }
    /// Ask the voice server to render (token, lines); false when none is ready.
    var render: (Int, [String]) -> Bool = { _, _ in false }
    var cancelRender: (Int) -> Void = { _ in }
    /// G.711 µ-law of s16le samples (AgentModel.mulaw).
    var mulaw: (Data) -> Data = { $0 }
    var log: (String) -> Void = { _ in }
    /// µ-law bytes in one 0x25 record.
    var piece = 12 * 1200 - 64 - 10

    private(set) var queue: [Job] = []
    private var nextToken = 0
    private var timer: Timer?

    /// `tts` from the phone.
    func receive(_ o: [String: Any]) {
        guard let id = o["id"] as? Int else { return }
        let fail = { (code: String, message: String) in
            self.send(["t": "tts_result", "id": id, "ok": false, "code": code, "error": message])
        }
        guard let lines = o["lines"] as? [String], !lines.isEmpty, lines.count <= Self.maxLines,
              lines.allSatisfy({ !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && $0.count <= Self.maxLineCharacters }),
              lines.reduce(0, { $0 + $1.count }) <= Self.maxCharacters else {
            return fail("invalid", "The lines could not be spoken.")
        }
        guard !queue.contains(where: { $0.id == id }) else { return }
        guard queue.count < Self.maxQueued else { return fail("busy", "The Mac is speaking for other apps; try again soon.") }
        let app = String((o["app"] as? String ?? "app").prefix(64))
        queue.append(Job(id: id, app: app, lines: lines))
        log("app speech: \(app) asks for \(lines.count) lines")
        pump()
    }

    /// `tts_cancel` from the phone.
    func cancel(id: Int) {
        guard let k = queue.firstIndex(where: { $0.id == id }) else { return }
        if let token = queue[k].token {
            cancelRender(token)
            dropRecords(id)
            timer?.invalidate()
        }
        queue.remove(at: k)
        log("app speech: request \(id) cancelled")
        pump()
    }

    /// Every request ends: with `code` and `message` told to the phone, or
    /// silently when the phone is gone.
    func stop(code: String? = nil, message: String = "") {
        timer?.invalidate()
        if let token = queue.first?.token { cancelRender(token) }
        let ended = queue
        queue = []
        guard let code else { return }
        for job in ended { send(["t": "tts_result", "id": job.id, "ok": false, "code": code, "error": message]) }
    }

    /// A rendered line from the voice server: 24 kHz s16le.
    func clip(token: Int, index: Int, pcm: Data) {
        guard let job = queue.first, job.token == token, index == job.count, index < job.lines.count else { return }
        let data = mulaw(pcm.prefix(Self.maxClipSamples * 2))
        var offset = 0
        while offset < data.count {
            let end = min(offset + piece, data.count)
            var body = Data()
            withUnsafeBytes(of: UInt32(job.id).littleEndian) { body.append(contentsOf: $0) }
            withUnsafeBytes(of: UInt16(index).littleEndian) { body.append(contentsOf: $0) }
            withUnsafeBytes(of: UInt32(offset).littleEndian) { body.append(contentsOf: $0) }
            body.append(data[data.startIndex + offset ..< data.startIndex + end])
            sendRecord(body)
            offset = end
        }
        send(["t": "tts_clip", "id": job.id, "i": index, "bytes": data.count])
        queue[0].count += 1
        arm(token)
    }

    /// The voice server's `render_end`.
    func ended(token: Int, _ e: [String: Any]) {
        guard let job = queue.first, job.token == token else { return }
        if e["ok"] as? Bool == true, job.count == job.lines.count {
            finish(["t": "tts_result", "id": job.id, "ok": true, "count": job.count])
        } else {
            let code = e["code"] as? String ?? "failed"
            finish(["t": "tts_result", "id": job.id, "ok": false, "code": code,
                    "error": e["message"] as? String ?? "Violet's voice could not render the lines."])
        }
    }

    private func pump() {
        guard let job = queue.first, job.token == nil else { return }
        nextToken = nextToken % 0xFFFF_FFFF + 1
        let token = nextToken
        queue[0].token = token
        guard render(token, job.lines) else {
            return finish(["t": "tts_result", "id": job.id, "ok": false, "code": "unavailable",
                           "error": "Violet's voice is not running on the Mac."])
        }
        send(["t": "tts_status", "id": job.id, "message": "Speaking \(job.lines.count) lines in Violet's voice…"])
        arm(token)
    }

    private func arm(_ token: Int) {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: Self.idleTimeout, repeats: false) { [weak self] _ in
            guard let self, let job = self.queue.first, job.token == token else { return }
            self.cancelRender(token)
            self.finish(["t": "tts_result", "id": job.id, "ok": false, "code": "timeout", "error": "Violet's voice took too long."])
        }
    }

    private func finish(_ result: [String: Any]) {
        timer?.invalidate()
        guard let job = queue.first else { return }
        queue.removeFirst()
        send(result)
        log("app speech: \(job.app): \(result["ok"] as? Bool == true ? "\(job.count) clips" : "\(result["code"] ?? "")")")
        pump()
    }
}
