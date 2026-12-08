// Dictation on the Mac: what you say into this Mac's microphone becomes the message, recognised on the Mac where it
// can be, and its loudness drives the ring. The level is smoothed as ChatGPT smooths its own (0.8 per sample, read
// with REA, taste/chatgpt-study.md). Only while you hold the composer's microphone on.
import AVFoundation
import Combine
import Speech
import SwiftUI

final class Dictation: ObservableObject {
    @Published private(set) var listening = false
    @Published private(set) var text = ""
    /// loudness now, 0 to 1
    @Published private(set) var level: Double = 0
    @Published private(set) var problem: String?
    /// the last second or so of loudness, newest last, for a meter
    @Published private(set) var history = [Double](repeating: 0, count: 44)

    private let engine = AVAudioEngine()
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private let recognizer = SFSpeechRecognizer()
    private var smoothed: Float = 0
    /// which listening this is, so a late answer from an earlier one cannot stop it
    private var session = UUID()
    /// on-device recognition failed before it heard anything: use Apple's server recognition from now on
    private var serverOnly = false
    /// asking for permission or starting the microphone: a second start waits for this one
    private var starting = false

    func toggle() { listening ? stop() : start() }

    func start() {
        guard !listening, !starting else { return }
        starting = true
        problem = nil
        SFSpeechRecognizer.requestAuthorization { status in
            DispatchQueue.main.async {
                guard status == .authorized else {
                    self.starting = false
                    self.problem = "Allow Speech Recognition for Violet Agent in System Settings › Privacy & Security."
                    return
                }
                AVCaptureDevice.requestAccess(for: .audio) { ok in
                    DispatchQueue.main.async {
                        self.starting = false
                        guard ok else {
                            self.problem = "Allow the microphone for Violet Agent in System Settings › Privacy & Security."
                            return
                        }
                        self.begin()
                    }
                }
            }
        }
    }

    private func begin() {
        guard let recognizer, recognizer.isAvailable else { problem = "Dictation isn’t available on this Mac right now."; return }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        let onDevice = recognizer.supportsOnDeviceRecognition && !serverOnly
        request.requiresOnDeviceRecognition = onDevice
        self.request = request
        text = ""
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        input.removeTap(onBus: 0)
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
            self?.request?.append(buffer)
            self?.measure(buffer)
        }
        do {
            engine.prepare()
            try engine.start()
        } catch {
            problem = "The microphone couldn’t start: \(error.localizedDescription)"
            input.removeTap(onBus: 0)
            return
        }
        listening = true
        let now = UUID()
        session = now
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async {
                guard let self, self.session == now else { return }
                if let result { self.text = result.bestTranscription.formattedString }
                if let error, onDevice, self.text.isEmpty {
                    // the Mac could not recognise on the device (its speech model may not be there yet): once more, through Apple
                    NSLog("Violet dictation: on-device recognition failed (%@); trying server recognition", error.localizedDescription)
                    self.serverOnly = true
                    self.finish()
                    self.start()
                    return
                }
                if let error { NSLog("Violet dictation: %@", error.localizedDescription) }
                if error != nil || result?.isFinal == true { self.finish() }
            }
        }
    }

    /// Loudness in decibels, mapped from −80…−10 dB to 0…1 and smoothed.
    private func measure(_ buffer: AVAudioPCMBuffer) {
        guard let data = buffer.floatChannelData?[0] else { return }
        let n = Int(buffer.frameLength)
        guard n > 0 else { return }
        var sum: Float = 0
        for i in 0..<n { sum += data[i] * data[i] }
        let db = 20 * log10(max(sqrt(sum / Float(n)), 0.000_01))
        let raw = max(0, min(1, (db + 80) / 70))
        smoothed = 0.8 * smoothed + 0.2 * raw
        let value = Double(smoothed)
        DispatchQueue.main.async {
            self.level = value
            self.history.removeFirst()
            self.history.append(value)
        }
    }

    /// For rehearsing voice chat: words as if heard.
    func pretend(_ said: String) { text = said }

    func stop() {
        request?.endAudio()
        finish()
    }

    /// Stops and forgets what was heard.
    func cancel() {
        finish()
        text = ""
    }

    private func finish() {
        guard listening else { return }
        session = UUID()
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        task?.finish()
        task = nil
        request = nil
        listening = false
        level = 0
        history = [Double](repeating: 0, count: history.count)
    }
}
