// Phone apps' lines in Violet's voice (VioletAgent/AppSpeech.swift), with a
// fake voice server: checks, the queue, clips cut into 0x25 pieces, the end,
// cancels and a voice server that goes away.
import Foundation

@main
enum AppSpeechHost {
    static func main() {
        let s = AppSpeechService()
        var sent: [[String: Any]] = [], records: [Data] = [], renders: [(Int, [String])] = [], cancels: [Int] = []
        var dropped: [Int] = []
        var ready = true
        s.send = { sent.append($0) }
        s.sendRecord = { records.append($0) }
        s.dropRecords = { dropped.append($0) }
        s.render = { token, lines in
            guard ready else { return false }
            renders.append((token, lines))
            return true
        }
        s.cancelRender = { cancels.append($0) }
        s.mulaw = { pcm in Data(pcm.enumerated().compactMap { $0.offset % 2 == 1 ? $0.element : nil }) }
        s.piece = 4

        // Bad requests are answered at once and never reach the voice server.
        let bad: [Any] = [[String](), ["  "], [String(repeating: "x", count: 241)], Array(repeating: "Go", count: 49),
                          Array(repeating: String(repeating: "x", count: 200), count: 31), [1]]
        for lines in bad {
            s.receive(["t": "tts", "id": 1, "app": "trainer", "lines": lines])
        }
        precondition(sent.count == 6 && sent.allSatisfy { $0["code"] as? String == "invalid" }, "\(sent)")
        precondition(renders.isEmpty)
        sent = []

        // One request at a time; each line's clip goes out in pieces, then its tts_clip.
        s.receive(["t": "tts", "id": 7, "app": "trainer", "lines": ["Ten seconds.", "Go!"]])
        s.receive(["t": "tts", "id": 8, "app": "trainer", "lines": ["Rest."]])
        precondition(renders.count == 1 && renders[0].1 == ["Ten seconds.", "Go!"])
        precondition(sent.count == 1 && sent[0]["t"] as? String == "tts_status" && sent[0]["id"] as? Int == 7)
        let first = renders[0].0
        s.clip(token: first, index: 1, pcm: Data([0, 1])) // out of order: ignored
        precondition(records.isEmpty)
        s.clip(token: first, index: 0, pcm: Data([0, 1, 0, 2, 0, 3, 0, 4, 0, 5]))
        precondition(records.count == 2, "five bytes in pieces of four")
        precondition(records[0] == Data([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4]))
        precondition(records[1] == Data([7, 0, 0, 0, 0, 0, 4, 0, 0, 0, 5]))
        precondition(sent.last?["t"] as? String == "tts_clip" && sent.last?["bytes"] as? Int == 5 && sent.last?["i"] as? Int == 0)
        s.clip(token: first, index: 1, pcm: Data())
        precondition(sent.last?["bytes"] as? Int == 0 && records.count == 2, "an empty clip has no pieces")
        s.ended(token: first, ["ok": true, "count": 2])
        let done = sent.first { $0["t"] as? String == "tts_result" }
        precondition(done?["ok"] as? Bool == true && done?["count"] as? Int == 2 && done?["id"] as? Int == 7)
        precondition(renders.count == 2 && renders[1].1 == ["Rest."] && renders[1].0 != first, "the next request starts")

        // A render that ends short, or fails, is an error for the phone.
        sent = []
        s.ended(token: renders[1].0, ["ok": true, "count": 1])
        precondition(sent.last?["ok"] as? Bool == false && sent.last?["code"] as? String == "failed", "\(sent)")
        s.receive(["t": "tts", "id": 9, "app": "trainer", "lines": ["Go"]])
        s.ended(token: renders[2].0, ["ok": false, "code": "unavailable", "message": "not loaded"])
        precondition(sent.last?["code"] as? String == "unavailable" && sent.last?["error"] as? String == "not loaded")

        // A cancel stops the voice server's render and the pieces not sent yet.
        s.receive(["t": "tts", "id": 10, "app": "trainer", "lines": ["Go"]])
        s.receive(["t": "tts", "id": 11, "app": "trainer", "lines": ["Go"]])
        s.cancel(id: 10)
        precondition(cancels == [renders[3].0] && dropped == [10])
        precondition(renders.count == 5, "the next request starts")
        s.cancel(id: 99)

        // At most four waiting; beyond that the phone hears busy.
        sent = []
        for id in 20..<24 { s.receive(["t": "tts", "id": id, "app": "trainer", "lines": ["Go"]]) }
        precondition(sent.last?["code"] as? String == "busy" && s.queue.count == 4)

        // The voice server goes: every request fails, the running one is cancelled.
        sent = []
        s.stop(code: "unavailable", message: "gone")
        precondition(s.queue.isEmpty && sent.count == 4 && sent.allSatisfy { $0["code"] as? String == "unavailable" })
        ready = false
        s.receive(["t": "tts", "id": 30, "app": "trainer", "lines": ["Go"]])
        precondition(sent.last?["id"] as? Int == 30 && sent.last?["code"] as? String == "unavailable", "no voice server")
        sent = []
        ready = true
        s.receive(["t": "tts", "id": 31, "app": "trainer", "lines": ["Go"]])
        s.stop()
        precondition(sent.count == 1 && s.queue.isEmpty, "a phone that left hears nothing more")
        print("AppSpeechHost: ok")
    }
}
