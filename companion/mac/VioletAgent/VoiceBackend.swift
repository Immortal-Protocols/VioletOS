// Common interface implemented by VoiceAgent (local speech + Inkling / optional Codex CLI)
// and BroAgent (pixel-voice / OpenAI Live over loopback WebSocket).
import Foundation
import AVFoundation
import Speech

/// What was understood of somebody who still speaks: the parts that are settled, and the last one, which is told anew each time.
struct HeardText {
    private(set) var settled = ""
    private(set) var open = ""
    var text: String { Self.joined(settled, open) }

    /// The part that is open, as it is understood now.
    mutating func hears(_ part: String) { open = part }
    /// That part will not change any more; the next one begins.
    mutating func settles(_ part: String) { (settled, open) = (Self.joined(settled, part), "") }

    /// The same from a recogniser that tells all of it each time, and begins again after a pause as if nothing had been said: then what
    /// was there is kept. `ended`: it says that the pause has come.
    mutating func hears(all: String, ended: Bool = false) {
        let (old, new) = (Self.words(open), Self.words(all))
        if !old.isEmpty, !new.isEmpty, new.count + 2 < old.count, new.count * 2 <= old.count { settles(open) }
        open = all
        if ended { settles(all) }
    }

    private static func words(_ text: String) -> [Substring] { text.split(whereSeparator: \.isWhitespace) }
    private static func joined(_ a: String, _ b: String) -> String {
        [a, b].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }.joined(separator: " ")
    }
}

/// Writes down what is said to the phone, for the field one writes in there (docs/agent-protocol.md, `dictation`): the words go back as
/// they are understood, all of them each time. On macOS 26 and later with the system's own dictation, which has a word a quarter of a
/// second after it was said, settles them at every pause and has the last one at once; before that with SFSpeechRecognizer. Both on
/// this Mac: no sound of it leaves it.
final class HandsetDictation {
    /// Nobody dictates longer in one go.
    private static let longest = 300.0
    var onStateChange: (() -> Void)?
    var isActive: Bool { id != nil }
    private var id: UInt32?
    private var task: SFSpeechRecognitionTask?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    /// The system's dictation (`LiveDictation`), and what was said before it was there.
    private var live: AnyObject?
    private var early: [AVAudioPCMBuffer] = []
    private var heard = HeardText()
    private var ending = false
    private var reply: ([String: Any]) -> Void = { _ in }
    private let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: false)!

    func statusSnapshot() -> DictationRuntimeSnapshot {
        let auth = SFSpeechRecognizer.authorizationStatus()
        guard auth == .authorized else {
            return DictationRuntimeSnapshot(active: isActive, authorized: false, available: false, supportsOnDevice: false)
        }
        let recognizer = SFSpeechRecognizer()
        return DictationRuntimeSnapshot(
            active: isActive,
            authorized: true,
            available: recognizer?.isAvailable == true,
            supportsOnDevice: recognizer?.supportsOnDeviceRecognition == true
        )
    }

    func cancel() {
        let wasActive = id != nil
        id = nil
        task?.cancel()
        task = nil
        request = nil
        if #available(macOS 26.0, *) { (live as? LiveDictation)?.cancel() }
        live = nil
        early = []
        heard = HeardText()
        ending = false
        reply = { _ in }
        if wasActive { onStateChange?() }
    }

    func cancel(_ token: UInt32) {
        if id == token { cancel() }
    }

    func begin(_ token: UInt32, reply: @escaping ([String: Any]) -> Void) {
        cancel()
        id = token
        self.reply = reply
        onStateChange?()
        if #available(macOS 26.0, *) {
            // (what is said from now on is kept until it is there)
            reply(["t": "dictation", "id": token, "ready": true])
            Task { @MainActor in
                let live = await LiveDictation.make(
                    heard: { [weak self] part, settled in self?.understood(token, part, settled) },
                    done: { [weak self] in self?.finish(token) })
                guard self.id == token else { live?.cancel(); return }
                guard let live else { return self.recognize(token) }
                self.live = live
                self.early.forEach(live.append)
                self.early = []
                if self.ending { live.end() }
            }
        } else {
            recognize(token)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.longest) { [weak self] in self?.finish(token) }
    }

    /// All of it is there.
    private func finish(_ token: UInt32, _ error: String? = nil) {
        guard id == token else { return }
        var packet: [String: Any] = ["t": "dictation", "id": token, "final": true, "text": heard.text]
        if let error, heard.text.isEmpty { packet["error"] = error }
        let reply = reply
        cancel()
        reply(packet)
    }
    private func understood(_ token: UInt32, _ part: String, _ settled: Bool) {
        guard id == token else { return }
        if settled { heard.settles(part) } else { heard.hears(part) }
        reply(["t": "dictation", "id": token, "text": heard.text])
    }

    /// With the recogniser there was before macOS 26, or where the system's dictation has no language yet.
    private func recognize(_ token: UInt32) {
        SFSpeechRecognizer.requestAuthorization { status in
            DispatchQueue.main.async {
                guard self.id == token else { return }
                guard status == .authorized, let recognizer = SFSpeechRecognizer(),
                      recognizer.isAvailable, recognizer.supportsOnDeviceRecognition else {
                    self.finish(token, "On-device dictation is unavailable on this Mac")
                    return
                }
                let request = SFSpeechAudioBufferRecognitionRequest()
                request.requiresOnDeviceRecognition = true
                request.shouldReportPartialResults = true
                self.request = request
                self.task = recognizer.recognitionTask(with: request) { result, error in
                    DispatchQueue.main.async {
                        guard self.id == token else { return }
                        if let result {
                            self.heard.hears(all: result.bestTranscription.formattedString, ended: result.speechRecognitionMetadata != nil && !result.isFinal)
                        }
                        if result?.isFinal == true || error != nil {
                            self.finish(token, error == nil ? nil : "Couldn’t transcribe this recording")
                        } else {
                            self.reply(["t": "dictation", "id": token, "text": self.heard.text])
                        }
                    }
                }
                self.early.forEach(request.append)
                self.early = []
                self.reply(["t": "dictation", "id": token, "ready": true])
                if self.ending { request.endAudio() }
            }
        }
    }

    func append(_ token: UInt32, pcm: Data) {
        guard id == token, !ending, !pcm.isEmpty,
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: UInt32(pcm.count / 2)),
              let dest = buffer.int16ChannelData?.pointee else { return }
        buffer.frameLength = buffer.frameCapacity
        pcm.copyBytes(to: UnsafeMutableRawBufferPointer(start: dest, count: Int(buffer.frameLength) * 2))
        if #available(macOS 26.0, *), let live = live as? LiveDictation { live.append(buffer) }
        else if let request { request.append(buffer) }
        else { early.append(buffer) }
    }

    func end(_ token: UInt32, reply: @escaping ([String: Any]) -> Void) {
        guard id == token, !ending else { return }
        ending = true
        self.reply = reply
        if #available(macOS 26.0, *) { (live as? LiveDictation)?.end() }
        request?.endAudio()
        // Some local recognizers wait for silence after endAudio.
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self] in self?.finish(token) }
    }
}

/// The system's own dictation, fed with the phone's sound.
#if compiler(>=6.2)
@available(macOS 26.0, *)
private final class LiveDictation {
    private let analyzer: SpeechAnalyzer
    private let feed: AsyncStream<AnalyzerInput>.Continuation
    private let format: AVAudioFormat
    private var converter: AVAudioConverter?

    private init(_ analyzer: SpeechAnalyzer, _ feed: AsyncStream<AnalyzerInput>.Continuation, _ format: AVAudioFormat) {
        (self.analyzer, self.feed, self.format) = (analyzer, feed, format)
    }

    /// Nil when this Mac has no words for its own language yet: nothing is downloaded for this. `heard` gets a part each time it is
    /// understood anew, and whether that is settled; `done` comes when all of it is. Both on the main thread.
    static func make(heard: @escaping (String, Bool) -> Void, done: @escaping () -> Void) async -> LiveDictation? {
        let installed = await DictationTranscriber.installedLocales.map { $0.identifier(.bcp47) }
        guard let locale = await DictationTranscriber.supportedLocale(equivalentTo: .current), installed.contains(locale.identifier(.bcp47)) else { return nil }
        let words = DictationTranscriber(locale: locale, contentHints: [], transcriptionOptions: [.punctuation],
                                         reportingOptions: [.volatileResults, .frequentFinalization], attributeOptions: [])
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [words]) else { return nil }
        let analyzer = SpeechAnalyzer(modules: [words])
        let (input, feed) = AsyncStream.makeStream(of: AnalyzerInput.self)
        do { try await analyzer.start(inputSequence: input) } catch { return nil }
        Task {
            do {
                for try await part in words.results {
                    let (text, settled) = (String(part.text.characters), part.isFinal)
                    await MainActor.run { heard(text, settled) }
                }
            } catch {}
            await MainActor.run { done() }
        }
        return LiveDictation(analyzer, feed, format)
    }

    func append(_ sound: AVAudioPCMBuffer) {
        if sound.format == format {
            feed.yield(AnalyzerInput(buffer: sound))
            return
        }
        if converter == nil { converter = AVAudioConverter(from: sound.format, to: format) }
        let room = AVAudioFrameCount(Double(sound.frameLength) * format.sampleRate / sound.format.sampleRate) + 32
        guard let converter, let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return }
        var given = false
        converter.convert(to: out, error: nil) { _, status in
            status.pointee = given ? .noDataNow : .haveData
            given = true
            return sound
        }
        if out.frameLength > 0 { feed.yield(AnalyzerInput(buffer: out)) }
    }

    /// Nothing more is said: the last word, and then it is done.
    func end() {
        feed.finish()
        Task { try? await analyzer.finalizeAndFinishThroughEndOfInput() }
    }
    func cancel() {
        feed.finish()
        Task { await analyzer.cancelAndFinishNow() }
    }
}
#else
/// An Xcode from before macOS 26 (the one of CI) does not know it: the recogniser there was before does it.
@available(macOS 26.0, *)
private final class LiveDictation {
    static func make(heard: @escaping (String, Bool) -> Void, done: @escaping () -> Void) async -> LiveDictation? { nil }
    func append(_ sound: AVAudioPCMBuffer) {}
    func end() {}
    func cancel() {}
}
#endif

/// One mind the agent can use: a name and one plain line (as ChatGPT's picker sets them out, read with REA).
struct ModelChoice: Identifiable, Equatable {
    let id: String
    let name: String
    let line: String
    var selected = false
    /// kept as the choice, but it cannot answer now
    var unavailable = false
}

enum AgentBackendKind: String, Codable, CaseIterable, Identifiable {
    case local
    case codex
    case claude
    case antigravity
    case bro

    var id: String { rawValue }
    var label: String {
        switch self {
        case .local: return "Violet (Local Inkling)"
        case .codex: return "ChatGPT"
        case .claude: return "Claude Code"
        case .antigravity: return "Google Antigravity"
        case .bro: return "Bro (Pixel Voice)"
        }
    }

    static func parse(_ raw: String?) -> AgentBackendKind? {
        switch raw {
        case "local", "rose": return .local
        case "codex": return .codex
        case "claude", "claude-code": return .claude
        case "antigravity", "agy": return .antigravity
        case "bro": return .bro
        default: return nil
        }
    }

    /// Backends offered in this build. A saved Bro route remains recognizable but cannot be selected.
    static func availableCases(hasBroPairToken: Bool = false, chosen: AgentBackendKind? = nil) -> [AgentBackendKind] {
        [.local, .codex, .claude, .antigravity]
    }

    /// Bro stays disabled even if an older installation has a token.
    func canUse(hasBroPairToken: Bool = false) -> Bool { self != .bro }

    /// The shared timeline owns the picker. A disabled legacy route must stay
    /// unavailable until its owner explicitly chooses a supported provider.
    static func conversationBackend(saved: String?, timeline: String?, preferred: String?, fallback: String) -> AgentBackendKind {
        if parse(saved) == .bro || parse(preferred) == .bro { return .bro }
        if let timeline { return timeline == "chatgpt" ? .codex : (parse(timeline) ?? .local) }
        return parse(preferred) ?? parse(saved) ?? parse(fallback) ?? .local
    }

    /// The saved choice as it is. Bro without its pairing stays Bro, shown as unavailable.
    static func resolved(fromStored raw: String?) -> AgentBackendKind { parse(raw) ?? .local }
}

/// Pure model-picker choices and selection mapping for live paired conversations.
enum AgentModelChoices {
    /// Builds the composer choices for the integrations shipped in this build.
    static func liveChoices(
        backendKind: AgentBackendKind,
        signedIn: Bool,
        antigravitySignedIn: Bool = false,
        claudeSignedIn: Bool = false,
        hasBroPairToken: Bool = false
    ) -> [ModelChoice] {
        let choices = [
            ModelChoice(
                id: "local",
                name: "Violet",
                line: signedIn ? "Starts on this Mac. Asks GPT-6.1 Terra when needed." : "On this Mac. Private, no account.",
                selected: backendKind == .local
            ),
            ModelChoice(
                id: "codex",
                name: "ChatGPT",
                line: signedIn ? "Answers on your ChatGPT plan." : "Sign in to use ChatGPT.",
                selected: backendKind == .codex
            ),
            ModelChoice(
                id: "claude",
                name: "Claude",
                line: claudeSignedIn ? "Answers on your Claude Code account." : "Sign in to use Claude Code.",
                selected: backendKind == .claude
            ),
            ModelChoice(
                id: "antigravity",
                name: "Antigravity",
                line: antigravitySignedIn ? "Answers on your Google Antigravity account." : "Sign in to use Google Antigravity.",
                selected: backendKind == .antigravity
            ),
        ]
        return choices
    }

    /// The backend a composer choice names. HostModel says no to one that cannot be used; nothing stands in for it.
    static func pickActionBackend(for choiceID: String) -> AgentBackendKind { AgentBackendKind.parse(choiceID) ?? .local }
}

enum TurnOrigin: String {
    /// Typed in Violet Agent for Mac (or Mac CLI `--say`).
    case macText = "mac_text"
    /// Spoken or typed on the paired VioletOS phone.
    case phone = "phone"
    /// Typed in the handset composer, with a durable request receipt.
    case phoneText = "phone_text"

    /// Who speaks is answered aloud. Who types, there or here, is answered in writing.
    var isSpoken: Bool { self == .phone }
}

/// The device owns the user's voice session, independently of the selected assistant.
/// A hello or reconnect is not permission to open a new cloud voice session.
final class VoiceSession {
    private enum State { case off, listening, muted }
    private var state: State = .off
    /// The phone talks, but its backend was not asked to listen: the model chosen could not be used then.
    private var unheard = false

    /// `allowed`: the model chosen can be used. When not, the phone's wish is kept for when it can.
    func setListening(_ listening: Bool, explicitToggle: Bool, endSession: Bool, allowed: Bool = true, on backend: VoiceBackend) {
        if explicitToggle {
            state = listening ? .listening : (endSession ? .off : .muted)
            unheard = listening && !allowed
        }
        if !unheard { backend.setListening(listening, explicitToggle: explicitToggle, endSession: endSession) }
    }

    func end() { state = .off }

    /// Local speech consumes every PCM frame it receives, so mute/end must gate
    /// input here as well as stopping the handset's microphone. Called only while the model chosen can be used.
    func feed(_ pcm: Data, to backend: VoiceBackend) {
        guard state == .listening else { return }
        if unheard {
            unheard = false
            backend.setListening(true, explicitToggle: true, endSession: false)
        }
        backend.feed(pcm)
    }

    /// Called once after a replacement backend starts, never from its ready event:
    /// Bro emits further ready events when it connects, mutes or unmutes.
    func restore(on backend: VoiceBackend, online: Bool) {
        // one whose model could not be used listens from the first words that may go to it
        guard online, !unheard else { return }
        switch state {
        case .off: break
        case .listening: backend.setListening(true, explicitToggle: true, endSession: false)
        case .muted: backend.setListening(false, explicitToggle: true, endSession: false)
        }
    }
}

/// The tasks a worker runs on the phone, as it reports them. Builds are the Mac's own and outlive it.
enum PhoneTasks {
    static func running(_ tasks: [Int: [String: Any]]) -> Bool { tasks.values.contains(where: isRunning) }
    /// One of them is done on the phone for somebody who asked for it, not in the assistant's own time.
    static func forSomebody(_ tasks: [Int: [String: Any]]) -> Bool {
        tasks.values.contains { isRunning($0) && $0["kind"] as? String == "phone" && $0["background"] as? Bool != true }
    }
    /// They end with the worker that ran them: its word that they did never comes.
    static func ended(_ tasks: [Int: [String: Any]]) -> [Int: [String: Any]] {
        tasks.mapValues { isRunning($0) ? $0.merging(["status": "cancelled"]) { $1 } : $0 }
    }
    private static func isRunning(_ task: [String: Any]) -> Bool {
        task["status"] as? String == "running" && task["kind"] as? String != "build"
    }
}

protocol VoiceBackend: AnyObject {
    var onBus: ([String: Any]) -> Void { get set }
    var onControl: ([String: Any]) -> Void { get set }
    var onPCM: (UInt32, Data) -> Void { get set }
    var onCall: (Int, String, [String: Any]) -> Void { get set }
    var onBuild: (Int, String) -> Void { get set }
    var onBuildUpdate: (Int, String) -> Void { get set }
    var onBuildCancel: (Int) -> Void { get set }
    var onFailed: (String) -> Void { get set }
    var ready: Bool { get }

    func feed(_ pcm: Data)
    func phone(online: Bool)
    func setListening(_ listening: Bool, explicitToggle: Bool, endSession: Bool)
    func client(_ msg: [String: Any])
    func text(_ t: String, origin: TurnOrigin)
    /// Read an answer out that stands on the phone's page. False when this one cannot.
    func readAloud(_ text: String) -> Bool
    /// The answer ends, all of it. Whatever is still on its way of it comes with `late` (AnswerTurns.swift).
    func interrupt()
    /// Only what is said aloud ends; an answer that is being written goes on.
    func hush()
    func rename(_ name: String)
    func answer(_ id: Int, _ result: [String: Any])
    func buildProgress(_ task: Int, _ detail: String)
    func buildDone(_ task: Int, status: String, result: String)
    func terminate()
}

extension VoiceBackend {
    func readAloud(_ text: String) -> Bool { false }
    func hush() { interrupt() }
}
