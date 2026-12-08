// Violet with ChatGPT on this Mac: the conversation goes straight to ChatGPT through the signed-in Codex app server
// (the same sign-in the builder uses, on your ChatGPT plan), so the agent talks even with no phone paired and no
// local models. It only talks: a read-only thread with no tools. When a phone's own agent is running, that agent
// answers instead (LiveConversation).
import AppKit
import Combine
import SwiftUI

final class MacChat: ObservableObject {
    struct Line: Identifiable, Equatable {
        let id: String; let user: Bool; let text: String; let at: Date
        var proposal: String? = nil, brief: String? = nil
    }
    enum Status: Equatable { case off, starting, signIn, ready, failed(String) }

    static let shared = MacChat(codexHome: AppDelegate.shared.codexHome,
                                workspace: AppDelegate.shared.support.appendingPathComponent("mac-chat"))

    @Published private(set) var lines: [Line] = []
    @Published private(set) var streaming: String?
    @Published private(set) var thinking: Date?
    @Published private(set) var status: Status = .off
    @Published var queued: [QueuedMessage] = []
    /// the line whose stream just ended, so it takes the streamed words' place without a transition
    @Published private(set) var settledID: String?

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
    tables, no markdown. When they ask for an app for their phone, say briefly what you would make (one screen, what \
    a tap does), then end your answer with one last line of exactly this form, which the app turns into a card with \
    a Build button: BUILD: <short app name> | <one sentence: what it does and how it is played or used>. Write that \
    line only when you propose an app; never explain it. The app builds it on their phone or on the VioletOS \
    emulator once one is paired, so do not say you cannot build. Be warm and direct.
    """

    /// The answer without its build line, and the app it proposes, if any.
    static func split(_ text: String) -> (text: String, proposal: (title: String, brief: String)?) {
        var kept: [Substring] = []
        var proposal: (String, String)?
        for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
            let l = line.trimmingCharacters(in: .whitespaces)
            if l.uppercased().hasPrefix("BUILD:") {
                let parts = l.dropFirst(6).split(separator: "|", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
                if let title = parts.first, !title.isEmpty { proposal = (title, parts.count > 1 ? parts[1] : title) }
            } else { kept.append(line) }
        }
        return (kept.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines), proposal)
    }

    init(codexHome: URL, workspace: URL) {
        self.codexHome = codexHome
        self.workspace = workspace
    }

    var busy: Bool { thinking != nil || streaming != nil }

    /// Starts the ChatGPT thread (once); what was said meanwhile goes when it is ready.
    func start() {
        switch status {
        case .starting, .ready: return
        default: break
        }
        guard let binary = Codex.cloudBinary() else {
            status = .failed("Codex isn’t on this Mac, so ChatGPT can’t answer here.")
            return
        }
        let login = CodexLogin(home: codexHome, binary: binary)
        try? login.prepare()
        try? FileManager.default.createDirectory(at: workspace, withIntermediateDirectories: true)
        let c = Codex("chat", workspace: workspace, instructions: Self.instructions, tools: [], sandbox: "read-only", effort: "low")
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
            self.lines.append(Line(id: item, user: false, text: said, at: Date(), proposal: proposal?.title, brief: proposal?.brief))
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
        c.start(login: login, account: { [weak self] signedIn in
            if !signedIn { self?.status = .signIn }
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
    static var available: Bool { Codex.cloudBinary() != nil }

    func send(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        lines.append(Line(id: UUID().uuidString, user: true, text: text, at: Date()))
        thinking = Date()
        if status == .ready, let codex { codex.say(text) } else { waiting.append(text); start() }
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

    /// `codex login` in Terminal, with the app's Codex home; when it ends well, ChatGPT starts.
    func signIn() {
        guard let binary = Codex.cloudBinary() else { return }
        let login = CodexLogin(home: codexHome, binary: binary)
        guard let command = try? login.terminalCommand() else { return }
        signingIn = command
        NSWorkspace.shared.open(command.script)
        poll?.invalidate()
        poll = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] t in
            guard let self, let command = self.signingIn, let status = command.exitStatus else { return }
            t.invalidate()
            command.cleanUp()
            self.signingIn = nil
            if status == 0 { self.status = .off; self.start() }
        }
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
    var items: [ConversationItem] {
        lines.flatMap { l -> [ConversationItem] in
            var out = [ConversationItem(id: l.id, at: l.at, kind: .message(user: l.user, text: l.text, linkURL: nil, linkLabel: nil))]
            if let title = l.proposal {
                out.append(ConversationItem(id: l.id + "-build", at: l.at.addingTimeInterval(0.001), kind: .proposal(title: title, brief: l.brief ?? title)))
            }
            return out
        }
    }
}

/// The window with no phone's agent: the same conversation, with ChatGPT answering from this Mac.
struct MacConversation: View {
    @ObservedObject var chat: MacChat
    @StateObject private var chats = ChatStore(folder: AppDelegate.shared.support.appendingPathComponent("mac-chat"))
    @State private var draft = ""
    let pair: () -> Void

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
        s.canCompose = chat.status != .signIn
        s.composeHint = "Sign in to ChatGPT to talk here."
        s.items = chat.items
        s.streaming = chat.streaming
        s.live = chat.thinking.map { LiveRun(detail: "Thinking", started: $0, steps: []) }
        s.queued = chat.queued
        s.settledID = chat.settledID
        s.notice = chat.notice
        s.chatGPT = chat.status == .signIn ? false : (chat.status == .ready ? true : nil)
        s.models = [ModelChoice(id: "chatgpt", name: "Violet with ChatGPT", line: "ChatGPT answers from this Mac, on your plan. Pair your phone for its own agent and builds.", selected: true)]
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
        a.addModel = { if chat.status == .signIn { chat.signIn() } else { pair() } }
        if chat.status == .signIn { a.fix = ("Sign in to ChatGPT", { chat.signIn() }) }
        return a
    }
}
