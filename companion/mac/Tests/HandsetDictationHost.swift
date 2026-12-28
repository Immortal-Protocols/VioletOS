// What is dictated on the phone (VoiceBackend.swift): the words of somebody who pauses, and, with a recording at hand, the Mac's own
// dictation from the first sound to the last word: `VIOLET_DICTATE=a.wav` (16 kHz, one channel, 16 bits, as `say` writes it).
import Foundation

@main
struct HandsetDictationHost {
    static func check(_ ok: Bool, _ what: String) {
        guard ok else { print("FAILED: \(what)"); exit(1) }
    }

    static func main() {
        var h = HeardText()
        h.hears("Make a tea")
        h.hears("Make a tea timer")
        check(h.text == "Make a tea timer", "the part that is open is told anew")
        h.settles("Make a tea timer that rings twice.")
        h.hears(" and runs")
        check(h.text == "Make a tea timer that rings twice. and runs" && h.settled.hasSuffix("twice."), "a pause settles it")

        // a recogniser that begins again after a pause
        h = HeardText()
        for all in ["Make", "Make a tea", "Make a tea timer that rings twice", "And", "And runs", "And runs down in the top"] { h.hears(all: all) }
        check(h.text == "Make a tea timer that rings twice And runs down in the top", "nothing that was said is lost: \(h.text)")
        // one that only thinks better of a word or two does not begin again
        h = HeardText()
        for all in ["Mate a tee", "Make a tea timer", "Make a teatime"] { h.hears(all: all) }
        check(h.text == "Make a teatime", h.text)
        h = HeardText()
        h.hears(all: "Tea please", ended: true)
        h.hears(all: "with")
        check(h.text == "Tea please with", "it says itself that the pause has come: \(h.text)")

        guard let path = ProcessInfo.processInfo.environment["VIOLET_DICTATE"], let wav = FileManager.default.contents(atPath: path) else { return print("handset dictation: ok") }
        // the sound as the phone sends it, 100 ms at a time; the first of it comes before anything is ready
        let pcm = wav.dropFirst(wav.range(of: Data("data".utf8)).map { $0.upperBound + 4 } ?? 44)
        let d = HandsetDictation()
        let began = Date()
        var ready = 0, told: [String] = [], over: [String: Any]?, asked: Date?
        let reply: ([String: Any]) -> Void = { m in
            if m["ready"] as? Bool == true { ready += 1 }
            guard let text = m["text"] as? String else { return }
            if told.last != text { print(String(format: "%6.2f s  %@", Date().timeIntervalSince(began), text)) }
            told.append(text)
            if m["final"] as? Bool == true { over = m }
        }
        d.begin(7, reply: reply)
        var at = pcm.startIndex
        let timer = Timer(timeInterval: 0.1, repeats: true) { t in
            let to = min(at + 3200, pcm.endIndex)
            d.append(7, pcm: Data(pcm[at ..< to]))
            at = to
            if at == pcm.endIndex { t.invalidate(); asked = Date(); d.end(7, reply: reply) }
        }
        RunLoop.main.add(timer, forMode: .common)
        while over == nil, Date().timeIntervalSince(began) < 60 { RunLoop.main.run(until: Date().addingTimeInterval(0.02)) }
        check(over != nil && ready == 1 && !d.isActive, "it ends")
        check(told.count > 5 && told.dropLast().contains { !$0.isEmpty && $0.count < told.last!.count / 2 }, "word by word, not at the end")
        print(String(format: "handset dictation: ok, the last word %.2f s after the end", Date().timeIntervalSince(asked!)))
    }
}
