// Violet with ChatGPT on this Mac: the conversation goes straight to ChatGPT through the signed-in Codex app server
// (the same sign-in the builder uses, on your ChatGPT plan), so the agent talks even with no phone paired and no
// local models. It only talks: a read-only thread with no tools. When a phone's own agent is running, that agent
// answers instead (LiveConversation).
import AppKit
import Combine
import SwiftUI

final class MacChat: ObservableObject {
    struct Line: Identifiable, Equatable, Codable {
        let id: String; let user: Bool; let text: String; let at: Date
        var proposal: String? = nil, brief: String? = nil
        var plan: [String]? = nil
    }
    enum Status: Equatable { case off, starting, signIn, ready, failed(String) }

    static let shared = MacChat(codexHome: AppDelegate.shared.codexHome,
                                workspace: AppDelegate.shared.support.appendingPathComponent("mac-chat"))

    /// the current chat's words, kept on disk so quitting the app never loses them
    @Published private(set) var lines: [Line] = [] { didSet { if lines != oldValue { saveLines() } } }
    /// the ChatGPT account this Mac is signed in with (its email), once ChatGPT has started
    @Published private(set) var account: String?
    /// an earlier chat taken up again: what was said, for ChatGPT with the next message
    private var earlier: String?
    @Published private(set) var streaming: String?
    @Published private(set) var thinking: Date?
    @Published private(set) var status: Status = .off
    /// The sign-in opened from here: open in the browser, or ended without signing in.
    enum SignInPhase: Equatable { case idle, waiting, failed }
    @Published private(set) var signInPhase: SignInPhase = .idle
    /// ChatGPT made up for previews and tests: nothing is started and no Terminal opens
    private let fixture = ChatGPTFixture.from(ProcessInfo.processInfo.environment)
    @Published var queued: [QueuedMessage] = []
    /// the line whose stream just ended, so it takes the streamed words' place without a transition
    @Published private(set) var settledID: String?

    /// One of the account's models, for the picker.
    struct ChatModel: Identifiable, Equatable {
        let id: String
        let name: String
        let line: String
        /// the thinking levels it offers, lightest first
        let efforts: [String]
    }
    /// the account's models (from ChatGPT, once it has started), and the one and the thinking level chosen
    @Published private(set) var models: [ChatModel] = []
    @Published private(set) var model = AgentIsolation.defaults.string(forKey: "violet.chat.model") ?? "gpt-6.2-sol"
    @Published private(set) var effort = AgentIsolation.defaults.string(forKey: "violet.chat.effort") ?? "high"
    /// the thinking levels the picker offers ("ultra" hands work to other agents, which a chat without tools has none of)
    static let efforts = ["low", "medium", "high", "xhigh", "max"]
    static func effortName(_ e: String) -> String {
        ["low": "Low", "medium": "Medium", "high": "High", "xhigh": "Extra high", "max": "Max"][e] ?? e.capitalized
    }
    static func effortLine(_ e: String) -> String {
        ["low": "Quick answers, light thinking.", "medium": "Balanced, for everyday questions.",
         "high": "Thinks it through. The default.", "xhigh": "More depth for hard questions.",
         "max": "Thinks longest. The slowest."][e] ?? ""
    }

    /// Answers with this model from the next message on (the chat carries on).
    func choose(model id: String) {
        model = id
        AgentIsolation.defaults.set(id, forKey: "violet.chat.model")
        codex?.use(model: id)
        // a level the new model does not offer falls to the nearest one it does
        if let m = models.first(where: { $0.id == id }), !m.efforts.contains(effort),
           let near = m.efforts.last(where: { (Self.efforts.firstIndex(of: $0) ?? 0) <= (Self.efforts.firstIndex(of: effort) ?? 2) }) ?? m.efforts.first {
            choose(effort: near)
        }
    }

    /// Thinks this hard from the next message on.
    func choose(effort e: String) {
        effort = e
        AgentIsolation.defaults.set(e, forKey: "violet.chat.effort")
        codex?.effort = e
    }

    /// The model menu's entries: the account's models (once ChatGPT has started), the chosen one ticked.
    var pickerModels: [ModelChoice] {
        models.isEmpty
            ? [ModelChoice(id: model, name: model.split(separator: "-").map { $0 == "gpt" ? "GPT" : $0.prefix(1).uppercased() + $0.dropFirst() }.joined(separator: "-"), line: "", selected: true)]
            : models.map { ModelChoice(id: $0.id, name: $0.name, line: $0.line, selected: $0.id == model) }
    }

    /// The thinking slider: the levels the chosen model offers, and the one chosen.
    var thinkingChoice: ThinkingChoice {
        let offered = models.first(where: { $0.id == model })?.efforts ?? Self.efforts
        return ThinkingChoice(levels: offered.map { .init(id: $0, name: Self.effortName($0), line: Self.effortLine($0)) },
                              selected: effort, pick: { [weak self] in self?.choose(effort: $0) })
    }

    private let codexHome: URL
    private let workspace: URL
    private var codex: Codex?
    private var waiting: [String] = []
    private var partial: [String: String] = [:]
    private var signingIn: CodexLogin.TerminalCommand?
    /// someone else shows the answer (the preview): the words so far, then the whole answer
    private var listener: ((_ partial: String?, _ final: String?) -> Void)?
    private var poll: Timer?

    static let instructions = """
    You are Violet, the agent of the Violet phone (VioletOS, an open phone system on seL4). You are talking in the \
    Violet app on the user's Mac. Answer in a few plain sentences, as you would say them aloud: no headings, no \
    tables, no markdown. Think it through before you answer: a good answer matters more than a fast one.

    Building apps: the app shows a card with a Build button only for a line of exactly this form, as the last line \
    of your answer: BUILD: <short app name> | <one sentence: what it does and how it is used>. Without that line \
    there is no button, so never say "tap Build" or offer to build without it. Write it when you propose a new app \
    for their phone (one screen, what a tap does), when they change what an app you proposed should be (with the \
    new description), when they ask you to build one, and in your first answer to a message that starts with \
    "Mission:" for an app mission (for their own idea, choose one small, useful app yourself). Do not write it in \
    answers that only discuss, ask or chat, and never explain the line. The app builds on their phone or on the \
    VioletOS emulator, so never say you cannot build.

    Plans: when you plan work with them (a mission that is not an app, or when they ask how something would be \
    done), end with one line of this form, which the app shows as a plan: PLAN: <step> | <step> | <step> (three to \
    seven short steps, each a few words, in the order you would do them). Never both a BUILD and a PLAN line. \
    Be warm and direct.

    Emulator & OS control: you have direct in-app tools (`emulator_status`, `emulator_screenshot`, `emulator_input`, \
    `emulator_logs`, `emulator_apps`, `emulator_hotswap`, `emulator_os_patch_initfs`, `emulator_os_reset`, `emulator_reboot`) to inspect, \
    drive, and modify the live VioletOS emulator without touching the signed `.app` bundle. When you have write access \
    to a VioletOS checkout (check `emulator_status` for `repoPath`), you can edit built-in OS apps such as \
    `apps/open/home`, rebuild one app quickly with `python3 tools/violet_emu.py build-app <name> --offline`, apply the \
    built AArch64 PIE binary live in tens of milliseconds without rebooting using `emulator_hotswap` (falling back to \
    `emulator_os_patch_initfs` + reboot when VHSP is unavailable or changing non-app assets), and verify visually with `emulator_screenshot`.
    """

    private static let emulatorTools: [[String: Any]] = [
        ["type": "function", "name": "emulator_status",
         "description": "Get live status of the Mac VioletOS emulator (running state, OS layer stock/override/checkout, boot health, paired status, supportDir, control socket, and local VioletOS repoPath if available).",
         "inputSchema": ["type": "object", "properties": [String: Any]()]],
        ["type": "function", "name": "emulator_screenshot",
         "description": "Capture a live 720x1600 PNG screenshot from the running VioletOS emulator framebuffer and save it to a file path (returned in JSON).",
         "inputSchema": ["type": "object", "properties": [
            "outputPath": ["type": "string", "description": "Optional absolute output PNG path (defaults to a temp file in the workspace)"]],
                         "required": [String]()]],
        ["type": "function", "name": "emulator_input",
         "description": "Send touch or hardware key input to the running VioletOS emulator.",
         "inputSchema": ["type": "object", "properties": [
            "action": ["type": "string", "enum": ["tap", "swipe", "home", "power_key", "wake"]],
            "x": ["type": "integer", "description": "X pixel (0..719) for tap"],
            "y": ["type": "integer", "description": "Y pixel (0..1599) for tap"],
            "x1": ["type": "integer", "description": "Start X pixel for swipe"],
            "y1": ["type": "integer", "description": "Start Y pixel for swipe"],
            "x2": ["type": "integer", "description": "End X pixel for swipe"],
            "y2": ["type": "integer", "description": "End Y pixel for swipe"],
            "durationMs": ["type": "integer", "description": "Duration in ms for swipe or hold"]],
                         "required": ["action"]]],
        ["type": "function", "name": "emulator_logs",
         "description": "Read recent emulator logs (serial, runtime, qemu, host, or agent).",
         "inputSchema": ["type": "object", "properties": [
            "source": ["type": "string", "enum": ["serial", "runtime", "qemu", "host", "agent"]],
            "tail": ["type": "integer", "description": "Number of lines to return (default 100)"]],
                         "required": ["source"]]],
        ["type": "function", "name": "emulator_hotswap",
         "description": "Live RAM hot-swap a built-in VioletOS app ELF via the 16 MiB VHSP window (zero reboot) and persist to initfs override asynchronously.",
         "inputSchema": ["type": "object", "properties": [
            "name": ["type": "string", "description": "Built-in app name (e.g. home, arcade)"],
            "binaryPath": ["type": "string", "description": "Absolute path to rebuilt AArch64 PIE ELF binary"],
            "title": ["type": "string", "description": "Optional display title override"],
            "launch": ["type": "boolean", "description": "Relaunch app immediately after swapping (default true)"],
            "persist": ["type": "boolean", "description": "Persist patched binary to override/initfs.cpio in background (default true)"]],
                         "required": ["name", "binaryPath"]]],
        ["type": "function", "name": "emulator_os_patch_initfs",
         "description": "Patch the mutable initfs.cpio OS override (e.g. replace apps/home with a newly built AArch64 ELF binary) and reboot the emulator cleanly.",
         "inputSchema": ["type": "object", "properties": [
            "path": ["type": "string", "description": "Entry path inside initfs.cpio, e.g. apps/home"],
            "sourcePath": ["type": "string", "description": "Absolute path to the built binary or file on disk"],
            "base": ["type": "string", "enum": ["active", "stock"], "description": "Base initfs to patch (default active)"],
            "reboot": ["type": "boolean", "description": "Reboot emulator immediately (default true)"]],
                         "required": ["path", "sourcePath"]]],
        ["type": "function", "name": "emulator_os_reset",
         "description": "Reset the emulator OS override back to bundled Stock OS (preserving /data and installed user apps) and reboot.",
         "inputSchema": ["type": "object", "properties": [
            "reboot": ["type": "boolean", "description": "Reboot emulator immediately (default true)"]]]],
        ["type": "function", "name": "emulator_reboot",
         "description": "Start or cleanly reboot the VioletOS emulator.",
         "inputSchema": ["type": "object", "properties": [String: Any]()]],
        ["type": "function", "name": "emulator_apps",
         "description": "List, install, hotswap, rollback, launch, or uninstall apps on the VioletOS emulator.",
         "inputSchema": ["type": "object", "properties": [
            "action": ["type": "string", "enum": ["list", "install", "hotswap", "rollback", "launch", "uninstall"]],
            "name": ["type": "string", "description": "App package name"],
            "title": ["type": "string", "description": "Optional display title for install/hotswap"],
            "binaryPath": ["type": "string", "description": "Absolute path to built ELF/script/VBDL1 file for install/hotswap"],
            "launch": ["type": "boolean", "description": "Launch immediately after install/hotswap"],
            "persist": ["type": "boolean", "description": "Persist hotswap to override/initfs.cpio (default true)"],
            "toStock": ["type": "boolean", "description": "For rollback: revert to bundled stock (default true) instead of last-known-good"]],
                         "required": ["action"]]],
    ]

    /// The answer without its build line, and the app it proposes, if any.
    static func split(_ text: String) -> (text: String, proposal: (title: String, brief: String)?) {
        var kept: [Substring] = []
        var proposal: (String, String)?
        for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
            let l = line.trimmingCharacters(in: .whitespaces)
            if l.uppercased().hasPrefix("PLAN:") { continue }
            if l.uppercased().hasPrefix("BUILD:") {
                let parts = l.dropFirst(6).split(separator: "|", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
                if let title = parts.first, !title.isEmpty { proposal = (title, parts.count > 1 ? parts[1] : title) }
            } else { kept.append(line) }
        }
        return (kept.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines), proposal)
    }

    /// The plan an answer ends with (its PLAN line), if any.
    static func plan(_ text: String) -> [String]? {
        guard let line = text.split(separator: "\n").last(where: { $0.trimmingCharacters(in: .whitespaces).uppercased().hasPrefix("PLAN:") }) else { return nil }
        let steps = line.trimmingCharacters(in: .whitespaces).dropFirst(5).split(separator: "|")
            .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        return steps.isEmpty ? nil : steps
    }

    init(codexHome: URL, workspace: URL) {
        self.codexHome = codexHome
        self.workspace = workspace
        // the chat that was open when the app last quit: its words again, and ChatGPT hears them with the next message
        if let data = try? Data(contentsOf: linesFile), let saved = try? JSONDecoder().decode([Line].self, from: data), !saved.isEmpty {
            lines = saved
            earlier = saved.map { ($0.user ? "Me: " : "You: ") + $0.text }.joined(separator: "\n")
        }
    }

    private var linesFile: URL { workspace.appendingPathComponent("current-chat.json") }

    private func saveLines() {
        try? FileManager.default.createDirectory(at: workspace, withIntermediateDirectories: true)
        try? JSONEncoder().encode(lines).write(to: linesFile, options: .atomic)
    }

    var busy: Bool { thinking != nil || streaming != nil }

    /// Starts the ChatGPT thread (once); what was said meanwhile goes when it is ready.
    func start() {
        switch status {
        case .starting, .ready: return
        default: break
        }
        if let fixture {
            switch fixture {
            case .signedIn: account = "you@example.com"; status = .ready
            case .missing: status = .failed("Codex isn’t on this Mac, so ChatGPT can’t answer here.")
            default: if status != .ready { account = nil; status = .signIn }
            }
            return
        }
        guard let binary = Codex.cloudBinary() else {
            status = .failed("Codex isn’t on this Mac, so ChatGPT can’t answer here.")
            return
        }
        let login = CodexLogin(home: codexHome, binary: binary)
        try? login.prepare()
        try? FileManager.default.createDirectory(at: workspace, withIntermediateDirectories: true)
        let localRepo: URL? = AppDelegate.shared.hasLocalCheckout ? AppDelegate.shared.repo : Emulator.shared.root
        let chatWorkspace = localRepo ?? workspace
        let chatSandbox = localRepo != nil ? "workspace-write" : "read-only"
        // the model and thinking level chosen in the picker (by default ChatGPT's newest, thinking it through on the
        // standard tier: a real answer, not an instant one); a change applies from the next message
        let c = Codex("chat", workspace: chatWorkspace, instructions: Self.instructions, tools: Self.emulatorTools, sandbox: chatSandbox, effort: effort, fast: false)
        c.onTool = { [weak self] name, args, done in
            self?.handleEmulatorTool(name: name, args: args, localRepo: localRepo, done: done)
        }
        c.use(model: model)
        c.modelPerTurn = true
        c.onModels = { [weak self] list in
            guard let self else { return }
            self.models = list.compactMap { m in
                guard let id = m["id"] as? String else { return nil }
                let offered = ((m["supportedReasoningEfforts"] as? [[String: Any]]) ?? []).compactMap { $0["reasoningEffort"] as? String }
                return ChatModel(id: id, name: m["displayName"] as? String ?? id, line: m["description"] as? String ?? "",
                                 efforts: Self.efforts.filter { offered.isEmpty || offered.contains($0) })
            }
            // a model kept from before that the account no longer offers gives way to the one ChatGPT chose
            if !self.models.contains(where: { $0.id == self.model }) { self.model = c.model }
        }
        c.onDelta = { [weak self] item, delta in
            guard let self else { return }
            self.partial[item, default: ""] += delta
            // the build line is for the app, not for reading: it never shows while the answer streams
            let shown = Self.split(self.partial[item] ?? "").text
            if let listener = self.listener { listener(shown, nil); return }
            self.thinking = nil
            self.streaming = shown
        }
        c.onMessage = { [weak self] item, text in
            guard let self else { return }
            self.partial.removeValue(forKey: item)
            if let listener = self.listener { self.listener = nil; listener(nil, text); return }
            self.settledID = item
            self.streaming = nil
            self.thinking = nil
            let (said, proposal) = Self.split(text)
            self.lines.append(Line(id: item, user: false, text: said, at: Date(), proposal: proposal?.title, brief: proposal?.brief,
                                   plan: proposal == nil ? Self.plan(text) : nil))
        }
        c.onTurnEnd = { [weak self] ok in
            guard let self else { return }
            if let listener = self.listener {
                self.listener = nil
                listener(nil, self.partial.values.first ?? (ok ? "" : "ChatGPT didn’t finish that answer."))
                self.partial = [:]
                return
            }
            self.thinking = nil
            if let left = self.streaming {
                // a stream that ended without its message: keep what came
                self.streaming = nil
                self.lines.append(Line(id: UUID().uuidString, user: false, text: left, at: Date()))
            }
            self.sendNext()
        }
        c.onStop = { [weak self] in
            guard let self, self.codex === c else { return }
            self.codex = nil
            self.thinking = nil
            if self.status == .ready || self.status == .starting { self.status = .failed("ChatGPT stopped on this Mac. Send again to restart it.") }
        }
        codex = c
        status = .starting
        c.start(login: login, account: { [weak self, weak c] signedIn in
            if !signedIn { self?.status = .signIn; self?.account = nil } else { self?.account = c?.accountEmail }
        }, ready: { [weak self] error in
            guard let self, self.codex === c else { return }
            if let error {
                if self.status != .signIn { self.status = .failed(error) }
                if let listener = self.listener {
                    self.listener = nil
                    listener(nil, self.status == .signIn ? "Sign in to ChatGPT first: the model menu has Sign in." : "ChatGPT couldn’t start here: \(error)")
                }
                self.thinking = nil
                c.stop()
                self.codex = nil
                return
            }
            self.status = .ready
            let said = self.waiting
            self.waiting = []
            for text in said { c.say(text) }
        })
    }

    /// An answer from ChatGPT shown by someone else (the preview); nothing is added to this chat's lines.
    func ask(_ text: String, _ update: @escaping (_ partial: String?, _ final: String?) -> Void) {
        listener = update
        if status == .ready, let codex { codex.say(text) } else { waiting.append(text); start() }
    }

    /// whether ChatGPT can answer here (Codex is on this Mac)
    static var available: Bool {
        if let fixture = ChatGPTFixture.from(ProcessInfo.processInfo.environment) { return fixture != .missing }
        return Codex.cloudBinary() != nil
    }

    func send(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        // always after what stands (a chat taken up again is dated from the moment it was)
        let at = max(Date(), (lines.last?.at ?? .distantPast).addingTimeInterval(0.001))
        lines.append(Line(id: UUID().uuidString, user: true, text: text, at: at))
        thinking = Date()
        // a chat taken up again: ChatGPT gets what was said before with the first new message
        let said = earlier.map { "Earlier in this chat:\n\($0)\n\nNow: \(text)" } ?? text
        earlier = nil
        if status == .ready, let codex { codex.say(said) } else { waiting.append(said); start() }
    }

    /// Cmd-Return: after the answer being written
    func queue(_ text: String) {
        if busy { queued.append(QueuedMessage(text: text)) } else { send(text) }
    }

    func sendNow(_ id: UUID) {
        guard let i = queued.firstIndex(where: { $0.id == id }) else { return }
        send(queued.remove(at: i).text)
    }

    func remove(_ id: UUID) { queued.removeAll { $0.id == id } }

    private func sendNext() {
        guard !busy, !queued.isEmpty else { return }
        send(queued.removeFirst().text)
    }

    func newChat() {
        codex?.interrupt()
        codex?.stop()
        codex = nil
        status = .off
        lines = []
        streaming = nil
        thinking = nil
        queued = []
        partial = [:]
    }

    /// Takes up an earlier chat: its words stand again and the next message carries them to ChatGPT.
    func resume(_ saved: [SavedLine]) {
        newChat()
        let now = Date()
        // dated from now, in their order: the current chat shows what was said since it began
        lines = saved.enumerated().map { i, l in Line(id: UUID().uuidString, user: l.user, text: l.text, at: now.addingTimeInterval(Double(i + 1) * 0.001)) }
        earlier = saved.map { ($0.user ? "Me: " : "You: ") + $0.text }.joined(separator: "\n")
    }

    private func handleEmulatorTool(
        name: String,
        args: [String: Any],
        localRepo: URL?,
        done: @escaping ([String: Any]) -> Void
    ) {
        func reply(_ ok: Bool, _ payload: [String: Any]) {
            let text: String
            if let data = try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys]),
               let str = String(data: data, encoding: .utf8) {
                text = str
            } else {
                text = ok ? "{\"ok\":true}" : "{\"ok\":false}"
            }
            DispatchQueue.main.async {
                done(["success": ok, "contentItems": [["type": "inputText", "text": text]]])
            }
        }

        Task { @MainActor in
            let emu = Emulator.shared
            do {
                switch name {
                case "emulator_status":
                    let os = emu.currentOSStatus()
                    var out: [String: Any] = [
                        "ok": true,
                        "running": emu.state == .running,
                        "on": emu.on,
                        "emulatorPaired": AppDelegate.shared.emulatorTenant != nil,
                        "emulatorOnline": AppDelegate.shared.emulatorTenant?.online ?? false,
                        "ramAttached": emu.ramInspector.isAttached,
                        "vhspReady": emu.vhspReady,
                        "layer": os.layer.rawValue,
                        "overrideActive": os.overrideActive,
                        "bootVerified": os.bootState.verified,
                        "shm": emu.ramInspector.shmRing.statsSnapshot(),
                        "supportDir": emu.supportDirectory.path,
                        "socketPath": EmulatorControlServer.shared.socketPath ?? "",
                    ]
                    if let localRepo {
                        out["repoPath"] = localRepo.path
                        out["canModifyOS"] = true
                    } else {
                        out["canModifyOS"] = false
                    }
                    reply(true, out)

                case "emulator_screenshot":
                    guard let png = emu.captureScreenshotPNG() else {
                        reply(false, ["ok": false, "error": "Emulator is not running or framebuffer unavailable."])
                        return
                    }
                    let target: URL
                    if let raw = args["outputPath"] as? String, !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        target = URL(fileURLWithPath: raw)
                    } else {
                        target = FileManager.default.temporaryDirectory
                            .appendingPathComponent("violet-emu-shot-\(UUID().uuidString.prefix(8)).png")
                    }
                    try FileManager.default.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
                    try png.write(to: target, options: .atomic)
                    reply(true, ["ok": true, "path": target.path, "bytes": png.count, "width": Emulator.width, "height": Emulator.height])

                case "emulator_input":
                    let action = (args["action"] as? String ?? "").lowercased()
                    switch action {
                    case "tap":
                        let x = args["x"] as? Int ?? 360
                        let y = args["y"] as? Int ?? 800
                        let hold = args["durationMs"] as? Int ?? 60
                        try await emu.tap(x: x, y: y, holdMs: hold)
                        reply(true, ["ok": true, "action": "tap", "x": x, "y": y])
                    case "swipe":
                        let x1 = args["x1"] as? Int ?? 360
                        let y1 = args["y1"] as? Int ?? 1200
                        let x2 = args["x2"] as? Int ?? 360
                        let y2 = args["y2"] as? Int ?? 400
                        let dur = args["durationMs"] as? Int ?? 320
                        try await emu.swipe(x1: x1, y1: y1, x2: x2, y2: y2, durationMs: dur)
                        reply(true, ["ok": true, "action": "swipe"])
                    case "home":
                        try await emu.homeGesture()
                        reply(true, ["ok": true, "action": "home"])
                    case "power_key":
                        let hold = args["durationMs"] as? Int ?? 120
                        let ok = emu.pressPowerKey(holdMs: hold)
                        reply(ok, ["ok": ok, "action": "power_key"])
                    case "wake":
                        let ok = emu.wake()
                        reply(ok, ["ok": ok, "action": "wake"])
                    case "text":
                        guard let text = args["text"] as? String else {
                            reply(false, ["ok": false, "error": "Missing 'text' argument."])
                            return
                        }
                        let res = try await emu.sendText(text)
                        reply(res.ok, ["ok": res.ok, "action": "text", "events": res.arg0, "roundTripUs": res.roundTripUs])
                    case "key":
                        let code = UInt16(clamping: max(0, args["code"] as? Int ?? Int(EmulatorShmRing.keyHome)))
                        let actionVal = UInt32(args["keyAction"] as? Int ?? 2)
                        let res = try await emu.sendKey(code: code, action: actionVal)
                        reply(res.ok, ["ok": res.ok, "action": "key", "code": code, "roundTripUs": res.roundTripUs])
                    case "multitouch":
                        let rawContacts = (args["contacts"] as? [[String: Any]]) ?? []
                        let contacts: [ShmTouchContact] = rawContacts.prefix(EmulatorShmRing.maxContacts).compactMap { c in
                            guard let x = c["x"] as? Int, let y = c["y"] as? Int else { return nil }
                            let slot = UInt8(clamping: max(0, min(15, c["slot"] as? Int ?? 0)))
                            let st = UInt8(clamping: max(1, min(3, c["state"] as? Int ?? 2)))
                            return ShmTouchContact(x: x, y: y, slotId: slot, state: st)
                        }
                        let sent = emu.sendMultiTouch(contacts: contacts, resetAll: contacts.isEmpty)
                        reply(sent.ok, ["ok": sent.ok, "action": "multitouch", "seq": sent.seq])
                    default:
                        reply(false, ["ok": false, "error": "Unsupported input action: \(action)"])
                    }

                case "emulator_logs":
                    let source = (args["source"] as? String ?? "runtime").lowercased()
                    let tail = max(1, min(1000, args["tail"] as? Int ?? 100))
                    let logs = try emu.readLogs(source: source, tail: tail)
                    reply(true, ["ok": true, "source": source, "path": logs.path, "text": logs.text])

                case "emulator_hotswap":
                    guard let appName = args["name"] as? String, !appName.isEmpty,
                          let binaryPath = args["binaryPath"] as? String, !binaryPath.isEmpty else {
                        reply(false, ["ok": false, "error": "Missing required 'name' or 'binaryPath'."])
                        return
                    }
                    let data = try Data(contentsOf: URL(fileURLWithPath: binaryPath), options: .mappedIfSafe)
                    let title = args["title"] as? String
                    let launch = (args["launch"] as? Bool) ?? true
                    let persist = (args["persist"] as? Bool) ?? true
                    let res = try await emu.hotSwapApp(
                        name: appName,
                        binaryData: data,
                        title: title,
                        launch: launch,
                        persist: persist
                    )
                    reply(res.ok && !res.rolledBack, [
                        "ok": res.ok,
                        "appName": res.appName,
                        "rolledBack": res.rolledBack,
                        "status": Int(res.status),
                        "statusLabel": res.statusLabel,
                        "newPID": Int(res.newPID),
                        "rollbackSeq": Int(res.rollbackSeq),
                        "hostMs": res.hostMs,
                        "guestSwapMs": res.guestSwapMs,
                        "guestFirstFrameMs": res.guestFirstFrameMs,
                        "frameAdvanced": res.frameAdvanced,
                        "persisted": res.persisted,
                        "detail": res.detail,
                    ])

                case "emulator_os_patch_initfs":
                    guard let entryPath = args["path"] as? String, !entryPath.isEmpty,
                          let sourcePath = args["sourcePath"] as? String, !sourcePath.isEmpty else {
                        reply(false, ["ok": false, "error": "Missing required 'path' or 'sourcePath'."])
                        return
                    }
                    let base = (args["base"] as? String) ?? "active"
                    let reboot = (args["reboot"] as? Bool) ?? true
                    let data = try Data(contentsOf: URL(fileURLWithPath: sourcePath))
                    let mode: UInt32 = entryPath.hasPrefix("apps/") && !entryPath.hasPrefix("apps/.") ? 0o100755 : 0o100644
                    let op = EmulatorCPIO.PatchOperation(setFiles: [(path: entryPath, data: data, mode: mode)])
                    let res = try await emu.patchInitfs(base: base, operation: op, rebootIfRunning: reboot)
                    reply(true, [
                        "ok": true,
                        "layer": res.status.layer.rawValue,
                        "entryCount": res.entryCount,
                        "byteCount": res.byteCount,
                        "rebooted": res.rebooted,
                    ])

                case "emulator_os_reset":
                    let reboot = (args["reboot"] as? Bool) ?? true
                    let res = try await emu.resetOS(rebootIfRunning: reboot)
                    reply(true, ["ok": true, "layer": res.status.layer.rawValue, "rebooted": res.rebooted])

                case "emulator_reboot":
                    if emu.on {
                        try await emu.reboot()
                    } else {
                        try await emu.startAndReport()
                    }
                    reply(true, ["ok": true, "state": emu.state == .running ? "running" : "starting"])

                case "emulator_apps":
                    let action = (args["action"] as? String ?? "list").lowercased()
                    switch action {
                    case "list":
                        let inv = emu.listApps()
                        reply(true, [
                            "ok": true,
                            "online": inv.online,
                            "apps": inv.apps.map { ["name": $0.name, "title": $0.title, "builtIn": $0.builtIn] },
                            "initfsApps": inv.initfsApps.map { ["name": $0.name, "title": $0.title] },
                            "initfsAppNames": emu.listInitfsAppNames(),
                        ])
                    case "install":
                        guard let appName = args["name"] as? String, !appName.isEmpty,
                              let binaryPath = args["binaryPath"] as? String, !binaryPath.isEmpty else {
                            reply(false, ["ok": false, "error": "Missing 'name' or 'binaryPath'."])
                            return
                        }
                        let raw = try Data(contentsOf: URL(fileURLWithPath: binaryPath))
                        let isVBDL = raw.starts(with: Data("VBDL1\0\0\0".utf8))
                        let title = args["title"] as? String
                        let launch = (args["launch"] as? Bool) ?? true
                        let res = try await emu.installApp(
                            name: appName,
                            title: title,
                            bundleData: isVBDL ? raw : nil,
                            binaryData: isVBDL ? nil : raw,
                            manifestText: nil,
                            launch: launch
                        )
                        reply(true, ["ok": true, "method": res.method, "rebooted": res.rebooted, "launched": res.launched])
                    case "hotswap":
                        guard let appName = args["name"] as? String, !appName.isEmpty,
                              let binaryPath = args["binaryPath"] as? String, !binaryPath.isEmpty else {
                            reply(false, ["ok": false, "error": "Missing 'name' or 'binaryPath'."])
                            return
                        }
                        let raw = try Data(contentsOf: URL(fileURLWithPath: binaryPath), options: .mappedIfSafe)
                        let title = args["title"] as? String
                        let launch = (args["launch"] as? Bool) ?? true
                        let persist = (args["persist"] as? Bool) ?? true
                        let res = try await emu.hotSwapApp(
                            name: appName,
                            binaryData: raw,
                            title: title,
                            launch: launch,
                            persist: persist
                        )
                        reply(res.ok && !res.rolledBack, [
                            "ok": res.ok,
                            "appName": res.appName,
                            "rolledBack": res.rolledBack,
                            "status": Int(res.status),
                            "statusLabel": res.statusLabel,
                            "newPID": Int(res.newPID),
                            "rollbackSeq": Int(res.rollbackSeq),
                            "hostMs": res.hostMs,
                            "guestSwapMs": res.guestSwapMs,
                            "guestFirstFrameMs": res.guestFirstFrameMs,
                            "frameAdvanced": res.frameAdvanced,
                            "persisted": res.persisted,
                            "detail": res.detail,
                        ])
                    case "rollback":
                        let toStock = (args["toStock"] as? Bool) ?? true
                        let res = try await emu.rollbackHotSwap(name: args["name"] as? String, toStock: toStock)
                        reply(true, [
                            "ok": res.ok,
                            "appName": res.appName,
                            "rolledBack": res.rolledBack,
                            "status": Int(res.status),
                            "persisted": res.persisted,
                            "detail": res.detail,
                        ])
                    case "launch":
                        guard let appName = args["name"] as? String, !appName.isEmpty else {
                            reply(false, ["ok": false, "error": "Missing 'name'."])
                            return
                        }
                        let pkg = try await emu.launchApp(name: appName)
                        reply(true, ["ok": true, "launched": pkg ?? appName])
                    case "uninstall":
                        guard let appName = args["name"] as? String, !appName.isEmpty else {
                            reply(false, ["ok": false, "error": "Missing 'name'."])
                            return
                        }
                        let msg = try await emu.uninstallApp(name: appName)
                        reply(true, ["ok": true, "message": msg])
                    default:
                        reply(false, ["ok": false, "error": "Unsupported apps action: \(action)"])
                    }

                default:
                    reply(false, ["ok": false, "error": "Unknown emulator tool '\(name)'."])
                }
            } catch {
                reply(false, ["ok": false, "error": error.localizedDescription])
            }
        }
    }

    /// Signs this Mac out of ChatGPT (`codex logout` with the app's Codex home).
    func signOut() {
        codex?.stop()
        codex = nil
        if fixture != nil { account = nil; status = .signIn; return }
        guard let binary = Codex.cloudBinary() else { return }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: binary)
        p.arguments = ["logout"]
        p.environment = ProcessInfo.processInfo.environment.merging(["CODEX_HOME": codexHome.path]) { _, new in new }
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try? p.run()
        p.waitUntilExit()
        account = nil
        status = .signIn
    }

    /// `codex login` in Terminal, with the app's Codex home; when it ends well, ChatGPT starts.
    func signIn() {
        // asked again while one is open (its browser tab was lost): that one ends and a new one starts
        if signInPhase == .waiting { cancelSignIn() }
        if let fixture {
            signInPhase = .waiting
            guard [.succeeds, .cancels, .fails].contains(fixture) else { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
                guard let self, self.signInPhase == .waiting else { return }
                if fixture == .succeeds {
                    AppDelegate.shared.onboarding.connectedChatGPT()
                    self.signInPhase = .idle
                    self.account = "you@example.com"
                    self.status = .ready
                } else {
                    self.signInPhase = fixture == .fails ? .failed : .idle
                }
            }
            return
        }
        guard let binary = Codex.cloudBinary() else { signInPhase = .failed; return }
        let login = CodexLogin(home: codexHome, binary: binary)
        try? login.prepare()
        guard let command = try? login.terminalCommand() else { signInPhase = .failed; return }
        signingIn = command
        signInPhase = .waiting
        NSWorkspace.shared.open(command.script)
        poll?.invalidate()
        // a sign-in nobody finishes (the Terminal window closed, the browser tab left) does not wait for ever
        let deadline = Date().addingTimeInterval(15 * 60)
        poll = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] t in
            guard let self, let command = self.signingIn else { t.invalidate(); return }
            guard let status = command.exitStatus else {
                if Date() > deadline { self.cancelSignIn(); self.signInPhase = .failed }
                return
            }
            t.invalidate()
            command.cleanUp()
            self.signingIn = nil
            if status == 0 {
                self.signInPhase = .idle
                self.status = .off
                AppDelegate.shared.onboarding.connectedChatGPT()
                self.start()
            } else {
                // 130: the user stopped it (here or in Terminal), which is not a failure to report
                self.signInPhase = status == 130 ? .idle : .failed
            }
        }
    }

    /// Stops a sign-in that is open (its Terminal script ends when it sees the cancel file).
    func cancelSignIn() {
        poll?.invalidate()
        poll = nil
        if let command = signingIn {
            try? command.cancel()
            // the script reads the cancel file within a second or two; then its folder goes
            DispatchQueue.main.asyncAfter(deadline: .now() + 5) { command.cleanUp() }
        }
        signingIn = nil
        signInPhase = .idle
    }

    // MARK: building without a phone

    /// An app written on this Mac while no phone can build it: Codex writes its real source in a folder of its own,
    /// and the chat shows each step and the code as it is written. It goes on the phone (or the emulator) once one
    /// is paired, built there by the phone's own builder.
    struct MacBuild: Identifiable {
        let id: String
        let title: String
        let brief: String
        let started: Date
        let folder: URL
        var steps: [String] = []
        var detail = "Starting the writer"
        var status: BuildCardState.Status = .running
        var position: Double = 1
        /// the source as it streams in
        var code = ""
        /// the app's folder name (python/NAME)
        var name = "app"
        /// how often the writer was asked to fix a failed check
        var fixes = 0
        /// on a phone at the end
        var installed = false
        /// paired phone key this build belongs to (nil when started before a phone was paired)
        var phoneKey: String? = nil
    }

    @Published private(set) var builds: [MacBuild] = []
    private var writers: [String: Codex] = [:]

    /// installs a checked app on a paired phone: name, title, the folder it was written in, and the answer
    typealias Installer = (_ name: String, _ title: String, _ folder: URL, _ done: @escaping (Bool, String) -> Void) -> Void

    func build(title: String, brief: String, phoneKey: String? = nil, install: Installer? = nil) {
        guard !builds.contains(where: { $0.title == title && $0.status == .running }) else { return }
        guard let binary = Codex.cloudBinary() else { status = .failed("Codex isn’t on this Mac, so nothing can be written here."); return }
        let id = UUID().uuidString
        let slug = String(title.lowercased().filter { $0.isLetter || $0.isNumber }.prefix(12))
        let name = slug.isEmpty ? "app" : slug
        let folder = workspace.deletingLastPathComponent().appendingPathComponent("mac-builds/\(name)-\(id.prefix(6))")
        try? FileManager.default.createDirectory(at: folder.deletingLastPathComponent(), withIntermediateDirectories: true)
        // the phone builder's workspace, as it starts (its guide, build script and examples): a clone, so it costs nothing
        let template = AppDelegate.shared.workspaceTemplate
        if (try? FileManager.default.copyItem(at: template, to: folder)) == nil {
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        }
        // the text atlas, so the check here draws the app's words as the phone will
        let atlas = AppDelegate.shared.repo.appendingPathComponent("build/violet-font.bin")
        let pylib = folder.appendingPathComponent("pylib/violet_font.bin")
        if FileManager.default.fileExists(atPath: atlas.path) {
            try? FileManager.default.removeItem(at: pylib)
            try? FileManager.default.copyItem(at: atlas, to: pylib)
        }
        var b = MacBuild(id: id, title: title, brief: brief, started: Date(), folder: folder)
        b.name = name
        b.phoneKey = phoneKey
        builds.append(b)
        installers[id] = install
        let login = CodexLogin(home: codexHome, binary: binary)
        try? login.prepare()
        // A Python app: it needs no compiler, ./build checks it on this Mac, and the writer answers in text, so none of
        // Codex's tools are needed. The guide's Python part and its working example go in with the request.
        let agents = (try? String(contentsOf: folder.appendingPathComponent("AGENTS.md"), encoding: .utf8))
            ?? (try? String(contentsOf: AppDelegate.shared.repo.appendingPathComponent("tools/agent-workspace/AGENTS.md"), encoding: .utf8)) ?? ""
        let recipe = agents.range(of: "## Python recipe").map { String(agents[$0.lowerBound...].prefix(2500)) } ?? ""
        let guide = agents.range(of: "### The phone, from Python").map { String(agents[$0.lowerBound...].prefix(3500)) } ?? ""
        let example = (try? String(contentsOf: folder.appendingPathComponent("python/tally/main.py"), encoding: .utf8))
            ?? (try? String(contentsOf: AppDelegate.shared.repo.appendingPathComponent("tools/agent-workspace/pyexample/main.py"), encoding: .utf8)) ?? ""
        // Violet's look and the rules every app keeps (tools/agent-workspace/DESIGN.md), so no app comes out in the
        // old dark default
        let design = (try? String(contentsOf: folder.appendingPathComponent("DESIGN.md"), encoding: .utf8))
            ?? (try? String(contentsOf: AppDelegate.shared.repo.appendingPathComponent("tools/agent-workspace/DESIGN.md"), encoding: .utf8)) ?? ""
        // the design skill (the order to apply DESIGN.md in, and the worst cases to check): the writer has no tools
        // to open it, so it goes in with the request, without its front matter
        let skillPath = ".agents/skills/violet-app-design/SKILL.md"
        let skillText = (try? String(contentsOf: folder.appendingPathComponent(skillPath), encoding: .utf8))
            ?? (try? String(contentsOf: AppDelegate.shared.repo.appendingPathComponent("tools/agent-workspace/" + skillPath), encoding: .utf8)) ?? ""
        let skill = skillText.components(separatedBy: "\n---\n").dropFirst().joined(separator: "\n---\n")
        // the brief skill comes first: what the app is for, how the best apps of its kind show the same things,
        // and how that becomes a Violet screen (it is written into main.py's docstring)
        let briefPath = ".agents/skills/violet-app-brief/SKILL.md"
        let briefText = (try? String(contentsOf: folder.appendingPathComponent(briefPath), encoding: .utf8))
            ?? (try? String(contentsOf: AppDelegate.shared.repo.appendingPathComponent("tools/agent-workspace/" + briefPath), encoding: .utf8)) ?? ""
        let brief = briefText.components(separatedBy: "\n---\n").dropFirst().joined(separator: "\n---\n")
        let c = Codex("writer", workspace: folder, instructions: """
        You write one small app for VioletOS, an open phone system, as one Python file (main.py) for its phone. \
        Answer with the complete contents of main.py and nothing else: no prose, no markdown fences, no tools. \
        One screen, readable, with short comments. Use only what the guide and the working example below use. \
        It must look and behave as DESIGN.md says (its values, tiles, the one round key, pressed tiles, kept data, \
        empty states, undo): never the violet module's old dark colours (BACKGROUND, PANEL, ACCENT). \
        If it needs the internet or the Mac's model, make its first line `# caps: net` (or `# caps: llm`, or both: \
        `# caps: net llm`; the other words are audio-out, mic, camera, bluetooth), ask with violet.ask first, and \
        show a failed request on screen: the check on the Mac has no network.

        First, the brief (its result is main.py's docstring):
        \(brief)

        \(design)

        Work through this before you answer:
        \(skill)

        \(recipe)

        \(guide)

        The working example, python/tally/main.py:
        \(example)
        """, tools: [], sandbox: "read-only", effort: "high", fast: false)
        c.onActivity = { [weak self] a in
            if a == "thinking" { self?.updateBuild(id) { if $0.code.isEmpty { $0.detail = "Thinking it through" } } }
        }
        // The code arrives a few characters at a time. It reaches the window at most ten times a second, as whole
        // pieces, so the window draws what was written, not every token as it comes.
        c.onDelta = { [weak self] _, delta in
            guard let self else { return }
            self.pendingCode[id, default: ""] += delta
            guard self.flushing.insert(id).inserted else { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in self?.flushCode(id) }
        }
        c.onMessage = { [weak self] _, text in
            self?.pendingCode[id] = nil
            self?.updateBuild(id) { $0.code = text }
        }
        c.onTurnEnd = { [weak self] ok in
            guard let self else { return }
            Task { @MainActor in await self.check(id, ok: ok) }
        }
        writers[id] = c
        c.start(login: login, account: { _ in }, ready: { [weak self, weak c] error in
            guard let self else { return }
            if let error {
                self.updateBuild(id) { $0.status = .failed; $0.detail = error }
                return
            }
            self.updateBuild(id) { $0.detail = "Thinking it through" }
            c?.say("Write this app: \(title). \(brief)")
        })
    }

    private var installers: [String: Installer] = [:]
    private var pendingCode: [String: String] = [:]
    private var flushing: Set<String> = []

    private func flushCode(_ id: String) {
        flushing.remove(id)
        guard let more = pendingCode.removeValue(forKey: id), !more.isEmpty else { return }
        updateBuild(id) { b in
            if b.code.isEmpty {
                b.detail = "Writing main.py"
                b.position = 2
            }
            b.code += more
        }
    }

    /// Saves what was written, builds and checks it here; a failed check goes back to the writer (twice at most);
    /// a good one is installed on the phone when there is one.
    @MainActor private func check(_ id: String, ok: Bool) async {
        guard let b = builds.first(where: { $0.id == id }) else { return }
        let source = Self.unfenced(b.code)
        guard ok, source.contains("violet") else {
            finishWriter(id)
            return updateBuild(id) { $0.status = .failed; $0.detail = ok ? "The answer wasn’t a whole app. Try again." : "ChatGPT didn’t finish writing it. Try again." }
        }
        let lines = source.split(separator: "\n", omittingEmptySubsequences: false).count
        let app = b.folder.appendingPathComponent("python/\(b.name)")
        try? FileManager.default.createDirectory(at: app, withIntermediateDirectories: true)
        try? source.write(to: app.appendingPathComponent("main.py"), atomically: true, encoding: .utf8)
        try? b.title.write(to: app.appendingPathComponent("app.txt"), atomically: true, encoding: .utf8)
        // what the app may use, from a `# caps: net llm` line at its top, into the manifest ./build reads
        try? FileManager.default.removeItem(at: app.appendingPathComponent("manifest.txt"))
        if let caps = Self.caps(in: source) {
            try? "caps: \(caps.joined(separator: " "))\n".write(to: app.appendingPathComponent("manifest.txt"), atomically: true, encoding: .utf8)
        }
        updateBuild(id) { b in
            b.code = source
            if !b.steps.contains(where: { $0.hasPrefix("Wrote it") }) { b.steps.append("Wrote it: \(lines) lines of Python") }
            b.detail = "Checking it on this Mac"
            b.position = 3
        }
        let built = await MacAppBuild.run(b.name, in: b.folder)
        guard built.ok else {
            if b.fixes < 2, let writer = writers[id] {
                // the error goes back to the writer once or twice: it answers with the whole file again
                updateBuild(id) { b in b.fixes += 1; b.code = ""; b.steps.append("Fixing what the check found"); b.detail = "Fixing it" }
                writer.say("The build failed with this. Answer with the corrected main.py only.\n\n\(built.error)")
                return
            }
            finishWriter(id)
            return updateBuild(id) { $0.status = .failed; $0.detail = "It didn’t pass its check: " + String(built.error.suffix(300)) }
        }
        finishWriter(id)
        updateBuild(id) { b in
            b.steps.append("Checked it on this Mac")
            b.detail = ""
        }
        guard let install = installers[id] else {
            return updateBuild(id) { $0.status = .done; $0.position = 3 }
        }
        updateBuild(id) { $0.detail = "Putting it on your phone"; $0.position = 3.6 }
        install(b.name, b.title, b.folder) { [weak self] ok, text in
            DispatchQueue.main.async {
                self?.updateBuild(id) { b in
                    b.status = ok ? .done : .failed
                    b.position = ok ? 4 : 3.6
                    b.installed = ok
                    b.detail = ok ? "" : text
                }
            }
        }
    }

    private func finishWriter(_ id: String) {
        writers[id]?.stop()
        writers[id] = nil
    }

    /// The source without the fences a model sometimes adds anyway.
    /// The powers a written app asks for, from a `# caps: net llm` line in its first lines: only the words the
    /// phone knows, so a stray word cannot fail the build.
    static func caps(in source: String) -> [String]? {
        let known = ["net", "audio-out", "mic", "camera", "bluetooth", "llm"]
        for line in source.split(separator: "\n").prefix(8) {
            let t = line.trimmingCharacters(in: .whitespaces)
            guard t.hasPrefix("#"), let r = t.range(of: "caps:") else { continue }
            let words = t[r.upperBound...].split(whereSeparator: { $0 == " " || $0 == "," }).map(String.init).filter(known.contains)
            return words.isEmpty ? nil : words
        }
        return nil
    }

    static func unfenced(_ text: String) -> String {
        var lines = text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        if lines.first?.hasPrefix("```") == true { lines.removeFirst() }
        if lines.last?.trimmingCharacters(in: .whitespaces).hasPrefix("```") == true { lines.removeLast() }
        return lines.joined(separator: "\n")
    }

    private var handed: Set<String> = []

    /// Installs the apps checked here before a phone was paired, once each.
    func handOff(_ install: @escaping Installer, phoneKey: String? = nil) {
        for b in builds where b.status == .done && !b.installed && !handed.contains(b.id)
            && (b.phoneKey == nil || b.phoneKey == phoneKey) {
            handed.insert(b.id)
            let id = b.id
            updateBuild(id) {
                $0.detail = "Putting it on your phone"
                $0.status = .running
                $0.position = 3.6
                if let phoneKey { $0.phoneKey = phoneKey }
            }
            install(b.name, b.title, b.folder) { [weak self] ok, text in
                DispatchQueue.main.async {
                    self?.updateBuild(id) { b in
                        b.status = ok ? .done : .failed
                        b.installed = ok
                        b.position = ok ? 4 : 3.6
                        b.detail = ok ? "" : text
                    }
                }
            }
        }
    }

    func stopBuild(_ id: String) {
        writers[id]?.interrupt()
        writers[id]?.stop()
        writers[id] = nil
        updateBuild(id) { $0.status = .stopped; $0.detail = "Stopped." }
    }

    private func updateBuild(_ id: String, _ change: (inout MacBuild) -> Void) {
        guard let i = builds.firstIndex(where: { $0.id == id }) else { return }
        change(&builds[i])
    }

    /// what to say under the composer, if anything
    var notice: String? {
        switch status {
        case .signIn: return "Sign in to ChatGPT to talk to Violet on this Mac."
        case .failed(let why): return why
        default: return nil
        }
    }

    /// The conversation's items, for the view.
    var items: [ConversationItem] { items(forPhoneKey: nil) }

    /// The conversation's items scoped to a selected paired phone (or unpaired when `phoneKey == nil`).
    func items(forPhoneKey phoneKey: String?) -> [ConversationItem] {
        let scopedBuilds = builds.filter { b in
            guard let key = b.phoneKey else { return true }
            return key == phoneKey
        }
        // only the latest proposal of each app stands in the chat, and none once that app is being built
        let latest = Dictionary(lines.compactMap { l in l.proposal.map { ($0, l.id) } }, uniquingKeysWith: { _, b in b })
        let building = Set(scopedBuilds.map(\.title))
        var out: [ConversationItem] = []
        for l in lines {
            out.append(ConversationItem(id: l.id, at: l.at, kind: .message(user: l.user, text: l.text, linkURL: nil, linkLabel: nil)))
            if let steps = l.plan {
                out.append(ConversationItem(id: l.id + "-plan", at: l.at.addingTimeInterval(0.001), kind: .plan(steps)))
            }
            if let title = l.proposal, latest[title] == l.id, !building.contains(title) {
                out.append(ConversationItem(id: l.id + "-build", at: l.at.addingTimeInterval(0.001), kind: .proposal(title: title, brief: l.brief ?? title)))
            }
        }
        for b in scopedBuilds {
            var card = BuildCardState(title: b.title, status: b.status, position: b.position, detail: b.detail, steps: b.steps,
                                      seconds: b.status == .running ? nil : Date().timeIntervalSince(b.started),
                                      started: b.status == .running ? b.started : nil, canStop: b.status == .running,
                                      retryLabel: b.status == .failed || b.status == .stopped ? "try again" : nil)
            card.code = b.code.isEmpty ? nil : Self.unfenced(b.code)
            card.installed = b.installed
            card.appName = b.name
            card.deviceID = b.phoneKey
            // the checked app, as ./build wrote it (the program with its manifest): one file a friend can install
            let built = b.folder.appendingPathComponent("target/python/\(b.name)")
            if b.status == .done, FileManager.default.fileExists(atPath: built.path) { card.file = built }
            out.append(ConversationItem(id: b.id, at: b.started, kind: .build(card)))
        }
        return out.sorted { $0.at < $1.at }
    }
}

/// The window with no phone's agent: the same conversation, with ChatGPT answering from this Mac.
struct MacConversation: View {
    @ObservedObject var chat: MacChat
    @StateObject private var chats = ChatStore(folder: AppDelegate.shared.support.appendingPathComponent("mac-chat"))
    @ObservedObject private var onboarding = AppDelegate.shared.onboarding
    @ObservedObject private var host = AppDelegate.shared
    @State private var draft = ""
    let pair: () -> Void

    /// Local models alone were chosen at setup: ChatGPT does not answer here, and nothing asks for it. What stands
    /// in the chat's place is the wait: the download, then a phone (or the emulator) for the local chat to run through.
    private var localWait: (hint: String, fix: (label: String, run: () -> Void))? {
        guard onboarding.record.path == .local else { return nil }
        if host.modelInstallSnapshot.localVoiceGroup.phase.isTerminalReady {
            return (LocalWait.needsPhone, (LocalWait.startEmulator, { ShellRouter.shared.pending = .emulator }))
        }
        let wait = LocalWait.waiting(host.modelInstallSnapshot)
        return (wait.hint, (wait.label, { ShellRouter.shared.pending = .models }))
    }

    var body: some View {
        AgentShell(state: state, actions: actions, chats: chats, draft: $draft, phone: nil, pair: pair) {
            Text("No phone paired yet. Until it is, ChatGPT answers from this Mac, on your plan.")
                .font(Violet.text(13.5)).foregroundStyle(Violet.inkSoft)
        }
            .onAppear { chat.start() }
    }

    private var state: ConversationState {
        var s = ConversationState()
        s.phoneName = "this Mac"
        s.online = true
        if !MacChat.available {
            s.canCompose = false
            s.composeHint = "ChatGPT is unavailable on this Mac. Set up local models in Settings → Models."
        } else if case .failed(let why) = chat.status {
            s.canCompose = false
            s.composeHint = why
        } else if chat.status == .ready {
            s.canCompose = true
            s.composeHint = ""
        } else if chat.status == .signIn {
            s.canCompose = false
            s.composeHint = "Sign in to ChatGPT to talk here."
        } else {
            s.canCompose = false
            s.composeHint = "Connecting to ChatGPT…"
        }
        s.chatReady = chat.status == .ready
        if let localWait {
            s.canCompose = false
            s.chatReady = false
            s.composeHint = localWait.hint
        }
        s.items = chat.items
        s.streaming = chat.streaming
        s.live = chat.thinking.map { LiveRun(detail: "Thinking", started: $0, steps: []) }
        s.queued = chat.queued
        s.settledID = chat.settledID
        s.notice = chat.notice
        s.chatGPT = chat.status == .signIn ? false : (chat.status == .ready ? true : nil)
        // no phone: ChatGPT is the one provider here; its models under it, and how hard it thinks
        s.models = [ModelChoice(id: "chatgpt", name: "ChatGPT", line: "Answers on your ChatGPT plan.", selected: true)]
        s.modelOptions = ModelOptions(models: chat.pickerModels, pick: { chat.choose(model: $0) })
        s.thinking = chat.thinkingChoice
        if localWait != nil {
            // local models alone were chosen: the picker names them, not ChatGPT
            s.models = [ModelChoice(id: "local", name: "Local", line: "Runs on this Mac.", selected: true)]
            s.modelOptions = nil
            s.thinking = nil
        }
        return s
    }

    private var actions: ConversationActions {
        var a = ConversationActions()
        a.send = { chat.send($0) }
        a.queue = { chat.queue($0) }
        a.sendNow = { chat.sendNow($0) }
        a.removeQueued = { chat.remove($0) }
        a.newChat = { chat.newChat() }
        a.pair = pair
        // no phone: the app is written on this Mac, with the emulator started for when it connects
        a.build = { title, brief in
            chat.build(title: title, brief: brief)
            if !Emulator.shared.on { Emulator.shared.start() }
        }
        a.stopBuild = { chat.stopBuild($0) }
        a.resume = { chat.resume($0) }
        a.signIn = { chat.signIn() }
        a.signOut = { chat.signOut() }
        a.accountName = chat.account
        a.retryBuild = { id in if let b = chat.builds.first(where: { $0.id == id }) { chat.build(title: b.title, brief: b.brief) } }
        a.addModel = { if chat.status == .signIn { chat.signIn() } else { pair() } }
        if chat.status == .signIn { a.fix = ("Sign in to ChatGPT", { chat.signIn() }) }
        if let localWait { a.fix = localWait.fix }
        return a
    }
}
