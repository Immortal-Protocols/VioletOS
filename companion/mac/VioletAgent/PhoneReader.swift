// Reads an answer out on the phone with this Mac's own voice, for when Violet's is not running: its models are not on this
// Mac, or an assistant answers that has no voice here. Nothing is heard on the Mac.
import AVFoundation
import NaturalLanguage

final class PhoneReader: NSObject {
    /// What the phone's player takes: 24 kHz, one channel, 16 bits.
    static let rate = 24_000.0
    /// The phone holds this much of it at most (seconds), so that Stop is heard as a stop.
    private static let ahead = 1.2
    private static let piece = Int(rate * 0.2) * 2
    /// The first sound comes within this long, or this Mac cannot read it.
    private static let patience = 6.0

    private var synth: AVSpeechSynthesizer?
    private var timer: Timer?
    private var number: UInt32 = 0
    private var sound = Data()
    private var sent = 0
    private var whole = false
    private var asked = Date()
    private var began = Date()
    private var send: ((UInt32, Data) -> Void)?
    private var done: ((Bool) -> Void)?

    var reading: Bool { timer != nil }

    /// Words as they are said: no marks of a page.
    static func said(_ text: String) -> String {
        text.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "`", with: "").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// `send` gets the sound in pieces, a little ahead of what is heard; `done` is told when it was heard to its end (true),
    /// or could not be read (false). Neither is called after `stop`.
    func read(_ text: String, send: @escaping (UInt32, Data) -> Void, done: @escaping (Bool) -> Void) {
        stop()
        let words = Self.said(text)
        guard !words.isEmpty else { return done(false) }
        (self.send, self.done) = (send, done)
        (sound, sent, whole, asked, began) = (Data(), 0, false, Date(), Date())
        let utterance = AVSpeechUtterance(string: words)
        if let language = NLLanguageRecognizer.dominantLanguage(for: words)?.rawValue {
            utterance.voice = AVSpeechSynthesisVoice(language: language)
        }
        let synth = AVSpeechSynthesizer()
        self.synth = synth
        let mine = number
        var converter: AVAudioConverter?
        let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: Self.rate, channels: 1, interleaved: true)!
        synth.write(utterance) { [weak self] buffer in
            guard let pcm = buffer as? AVAudioPCMBuffer else { return }
            if pcm.frameLength == 0 {
                DispatchQueue.main.async { if self?.number == mine { self?.whole = true } }
                return
            }
            if converter == nil { converter = AVAudioConverter(from: pcm.format, to: format) }
            let room = AVAudioFrameCount(Double(pcm.frameLength) * Self.rate / pcm.format.sampleRate) + 64
            guard let converter, let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return }
            var given = false
            converter.convert(to: out, error: nil) { _, status in
                status.pointee = given ? .noDataNow : .haveData
                given = true
                return pcm
            }
            guard out.frameLength > 0, let samples = out.int16ChannelData else { return }
            let data = Data(bytes: samples[0], count: Int(out.frameLength) * 2)
            DispatchQueue.main.async { if self?.number == mine { self?.sound.append(data) } }
        }
        let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in self?.pass() }
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        synth?.stopSpeaking(at: .immediate)
        synth = nil
        // (numbers of its own, far from those of Violet's voice)
        number = 0x7000_0000 | ((number & 0xffff) + 1) & 0xffff
        (send, done) = (nil, nil)
        sound = Data()
    }

    private func pass() {
        let now = Date()
        if sent == 0 {
            // (what is heard is counted from its first sound)
            began = now
            if now.timeIntervalSince(asked) > Self.patience || (whole && sound.isEmpty) { return end(false) }
        }
        while sent < sound.count, seconds(sent) < now.timeIntervalSince(began) + Self.ahead {
            let end = min(sent + Self.piece, sound.count)
            // (less than a piece waits for more, as long as more can come)
            if end - sent < Self.piece, !whole { break }
            send?(number, sound.subdata(in: sent ..< end))
            sent = end
        }
        if whole, sent > 0, sent >= sound.count, now.timeIntervalSince(began) >= seconds(sound.count) + 0.1 { end(true) }
    }
    private func seconds(_ bytes: Int) -> Double { Double(bytes) / 2 / Self.rate }
    private func end(_ heard: Bool) {
        let done = self.done
        stop()
        done?(heard)
    }
}
