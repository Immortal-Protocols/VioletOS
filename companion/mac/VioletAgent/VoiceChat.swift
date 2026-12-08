// Voice chat on the Mac: talk, and the agent answers aloud, hands-free. It listens through this Mac's microphone
// (Dictation), sends what you said when you pause, speaks the reply with the Mac's voice, then listens again. The
// ring above the composer is its face: listening to your real level, thinking with its comet, speaking word by word.
// (On the phone the agent already talks; this is the same conversation from the Mac.)
import AVFoundation
import Combine
import SwiftUI

final class VoiceChat: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    enum Phase: Equatable { case off, listening, thinking, speaking }

    @Published private(set) var phase: Phase = .off
    @Published private(set) var muted = false
    /// one more for each word spoken, for the ring
    @Published private(set) var spoken = 0
    /// why voice chat stopped, said plainly
    @Published private(set) var problem: String?
    let ears = Dictation()
    var send: (String) -> Void = { _ in }

    private let mouth = AVSpeechSynthesizer()
    private var watch: AnyCancellable?
    private var relay: AnyCancellable?
    private var trouble: AnyCancellable?
    private var pause: DispatchWorkItem?

    override init() {
        super.init()
        mouth.delegate = self
        watch = ears.$text.dropFirst().sink { [weak self] text in self?.heard(text) }
        // what the ears hear redraws whatever shows the voice chat
        relay = ears.objectWillChange.sink { [weak self] _ in self?.objectWillChange.send() }
        // if the microphone or speech recognition is refused, voice chat ends and says why
        trouble = ears.$problem.compactMap { $0 }.sink { [weak self] p in
            guard let self, self.on else { return }
            self.problem = p
            self.end()
        }
    }

    var on: Bool { phase != .off }

    func start() {
        guard phase == .off else { return }
        muted = false
        problem = nil
        listen()
    }

    func end() {
        pause?.cancel()
        ears.cancel()
        mouth.stopSpeaking(at: .immediate)
        phase = .off
    }

    /// For `--preview … --voice`: voice chat on and listening, muted, without the microphone (to photograph it).
    func pretend() {
        muted = true
        phase = .listening
    }

    func toggleMute() {
        muted.toggle()
        if muted { pause?.cancel(); ears.cancel() } else if phase == .listening { ears.start() }
    }

    private func listen() {
        phase = .listening
        if !muted { ears.start() }
    }

    /// Each new word restarts the wait; 1.1 s of quiet after words means you are done.
    private func heard(_ text: String) {
        guard phase == .listening, !text.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        pause?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.finishTurn() }
        pause = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.1, execute: work)
    }

    private func finishTurn() {
        let said = ears.text.trimmingCharacters(in: .whitespacesAndNewlines)
        ears.cancel()
        guard !said.isEmpty else { listen(); return }
        phase = .thinking
        send(said)
    }

    /// The agent's reply to what was said: spoken aloud, then it listens again.
    func reply(_ text: String) {
        guard phase == .thinking else { return }
        phase = .speaking
        let u = AVSpeechUtterance(string: text)
        u.rate = AVSpeechUtteranceDefaultSpeechRate * 1.02
        mouth.speak(u)
    }

    func speechSynthesizer(_ s: AVSpeechSynthesizer, willSpeakRangeOfSpeechString r: NSRange, utterance: AVSpeechUtterance) {
        DispatchQueue.main.async { self.spoken += 1 }
    }

    func speechSynthesizer(_ s: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        DispatchQueue.main.async { if self.phase == .speaking { self.listen() } }
    }
}
