// The conversation with your agent. Home is the ring and a greeting with the composer in the middle; the first
// message sends the composer gliding to the bottom as the conversation opens. Everything the agent says sits on the
// composer's text edge, and your messages end on its right edge. The agent's ring stays: it stands at the right of
// its latest reply, thinks and speaks there, and glides down to the next one. In voice chat it rises above the
// composer as the face of the conversation. Every move is a spring from where things are.
import AppKit
import AVFoundation
import SwiftUI

struct AgentScreen: View {
    let state: ConversationState
    let actions: ConversationActions
    @Binding var draft: String
    var newChat: (() -> Void)? = nil
    /// take a mission on: a chat starts with it
    var takeOn: (Mission) -> Void = { _ in }

    @Namespace private var space
    @FocusState private var focused: Bool
    @State private var revealed: String?
    @StateObject private var dictation = Dictation()
    @StateObject private var voice = VoiceChat()
    /// the agent's one ring: thinking, speaking and resting are the same ring
    @State private var presence = RingEngine()
    @State private var dictationBase = ""
    @State private var files: [URL] = []
    @Environment(\.ringPlace) private var ringPlace
    /// whether the end of the conversation is in view; when it is not, a key brings it back
    @State private var atEnd = true

    private var home: Bool { state.items.isEmpty && state.streaming == nil && state.live == nil }

    var body: some View {
        GeometryReader { geo in
            ZStack {
                if home {
                    homeView(height: geo.size.height).transition(.opacity)
                } else {
                    threadView.transition(.opacity)
                }
            }
            .animation(Violet.glide, value: home)
        }
        .background(Violet.ground)
        .onAppear {
            focused = true
            voice.send = { actions.send($0) }
            if PreviewScreen.requested != nil {
                let args = CommandLine.arguments
                if args.contains("--voice") { voice.pretend() }
                if let i = args.firstIndex(of: "--voice-say"), i + 1 < args.count { voice.rehearse(args[i + 1]) }
            }
        }
        .onChange(of: dictation.text) { _, said in
            guard dictation.listening || !said.isEmpty else { return }
            draft = dictationBase.isEmpty ? said : dictationBase + " " + said
        }
        // in voice chat, the agent's reply is spoken (its words, not its id)
        .onChange(of: lastReply?.id) { _, _ in
            if let reply = lastReply, voice.phase == .thinking { voice.reply(reply.text) }
        }
    }

    private var lastReply: (id: String, text: String)? {
        for item in state.items.reversed() {
            if case .message(let user, let text, _, _) = item.kind, !user { return (item.id, text) }
        }
        return nil
    }

    // MARK: home

    private func homeView(height: CGFloat) -> some View {
        VStack(spacing: 0) {
            Spacer().frame(height: max(60, height * 0.15))
            VStack(spacing: 6) {
                AgentRing(mode: voice.on ? ringMode : (dictation.listening || !state.heard.isEmpty || !draft.isEmpty ? .listen : .idle),
                          pulse: draft.count + state.heard.count + voice.spoken,
                          level: voice.on && voice.phase == .listening ? voice.ears.level : (dictation.listening ? dictation.level : nil),
                          engine: presence)
                    .frame(width: 176, height: 176)
                    .matchedGeometryEffect(id: "ring", in: space)
                // the greeting at the largest size that fits on one line
                ViewThatFits(in: .horizontal) {
                    ForEach([42.0, 34, 28, 23], id: \.self) { size in
                        Text("What should we make?").font(Violet.display(size)).tracking(-size * 0.01)
                            .foregroundStyle(Violet.ink).fixedSize()
                    }
                }
            }
            .padding(.bottom, 26)
            composer
            // missions to take on: all three where they fit, fewer where they do not, never cut short
            ViewThatFits(in: .horizontal) {
                missions(3)
                missions(2)
                missions(1)
            }
            .padding(.top, 16)
            if !state.canCompose {
                Text(state.composeHint).font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft).padding(.top, 18)
            }
            if let trouble = voice.problem ?? dictation.problem {
                Text(trouble).font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft).padding(.top, 12).transition(.resolve)
            }
            Spacer()
        }
        .padding(.horizontal, 32)
        .frame(maxWidth: Violet.column + 64)
        .frame(maxWidth: .infinity)
    }

    /// the open app missions, the richest first: one click and a chat starts with it
    private func missions(_ n: Int) -> some View {
        HStack(spacing: 6) {
            ForEach(Array(Mission.all.filter { $0.kind == .apps && !$0.done }.sorted { $0.points > $1.points }.prefix(n))) { m in
                Button { takeOn(m) } label: {
                    HStack(spacing: 7) {
                        Image(systemName: m.icon).font(.system(size: 11.5, weight: .light))
                        Text(m.name)
                        Text("\(m.points) pt").foregroundStyle(Violet.inkFaint).monospacedDigit()
                    }
                }
                .buttonStyle(Pill())
                .fixedSize()
                .help("Take on this mission: \(m.text)")
                .disabled(!state.canCompose)
            }
        }
    }

    // MARK: thread

    private var speaking: Bool { state.live != nil || state.streaming != nil }

    /// where the ring stands: over the composer in voice chat, with the agent at work, else with its latest reply
    private var ringAt: String? {
        if voice.on { return "voice" }
        if speaking { return "presence" }
        for item in state.items.reversed() {
            if case .message(let user, _, _, _) = item.kind, !user { return item.id }
        }
        return nil
    }

    private var ringMode: RingEngine.Mode {
        if state.streaming != nil { return .speak }
        if state.live != nil { return .think }
        switch voice.phase {
        case .listening: return .listen
        case .thinking: return .think
        case .speaking: return .speak
        case .off: return .idle
        }
    }

    private var threadView: some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 22) {
                        if let mission = state.mission {
                            MissionBanner(mission: mission, builds: state.items.compactMap {
                                if case .build(let b) = $0.kind { return b } else { return nil }
                            })
                            .transition(.resolve)
                        }
                        ForEach(Array(state.items.enumerated()), id: \.element.id) { i, item in
                            row(item, firstOfTurn: i == 0 || !Self.isAgentMessage(state.items[i - 1]))
                                .id(item.id)
                        }
                        if speaking {
                            turn(anchor: ringAt == "presence", named: !Self.isAgentMessage(state.items.last)) {
                                PresenceRow(live: state.live, streaming: state.streaming)
                            }
                            .transition(.asymmetric(insertion: .resolve, removal: .identity))
                        }
                        if !state.heard.isEmpty && !state.discreet {
                            HeardRow(text: state.heard).transition(.resolve)
                        }
                        // in voice chat, what you are saying stands in the chat as you say it, and lifts into your
                        // message when you pause
                        if voice.phase == .listening && !saying.isEmpty {
                            SayingRow(text: saying).transition(.resolve)
                        }
                        Color.clear.frame(height: 4).id("end")
                    }
                    .animation(Violet.lift, value: state.items.count)
                    .animation(Violet.spring, value: state.live)
                    .animation(Violet.glide, value: ringAt)
                    .padding(.top, 60)
                    .padding(.bottom, 24)
                    .frame(maxWidth: Violet.column)
                    .padding(.horizontal, 32)
                    .frame(maxWidth: .infinity)
                }
                .scrollIndicators(.never)
                .modifier(SoftEdges())
                .onScrollGeometryChange(for: Bool.self) { g in
                    g.contentOffset.y + g.containerSize.height >= g.contentSize.height - 60
                } action: { _, end in
                    withAnimation(Violet.spring) { atEnd = end }
                }
                .overlay(alignment: .bottom) {
                    if !atEnd {
                        Button {
                            withAnimation(Violet.glide) { proxy.scrollTo("end", anchor: .bottom) }
                        } label: { Image(systemName: "arrow.down") }
                            .buttonStyle(RoundKey(dark: false, size: 32))
                            .background(Violet.round.fill(Violet.raised))
                            .shadow(color: .black.opacity(0.08), radius: 6, y: 2)
                            .padding(.bottom, 10)
                            .help("Jump to the latest")
                            .transition(.scale(scale: 0.7).combined(with: .opacity))
                    }
                }
                .onChange(of: state.items.count) { _, _ in withAnimation(Violet.spring) { proxy.scrollTo("end", anchor: .bottom) } }
                .onChange(of: state.streaming) { _, _ in proxy.scrollTo("end", anchor: .bottom) }
                .onChange(of: saying) { _, _ in proxy.scrollTo("end", anchor: .bottom) }
                .onChange(of: state.live) { _, _ in withAnimation(Violet.spring) { proxy.scrollTo("end", anchor: .bottom) } }
                .onAppear { proxy.scrollTo("end", anchor: .bottom) }
            }
            VStack(spacing: 10) {
                // in voice chat the ring comes down from the reply and sits over the composer, the face of the talk
                if voice.on {
                    ring(96).frame(maxWidth: .infinity).padding(.bottom, 4)
                }
                if state.readOnly {
                    HStack(spacing: 10) {
                        Text("An earlier chat. Your agent still remembers it.").font(Violet.text(13)).foregroundStyle(Violet.inkSoft)
                        Spacer()
                        if let newChat { Button("New chat", action: newChat).buttonStyle(Pill(kind: .dark)) }
                    }
                    .padding(.horizontal, textInset)
                    .frame(height: 52)
                } else {
                    // what waits in line sits on top of the composer, joined to it
                    VStack(spacing: 0) {
                        if !state.queued.isEmpty {
                            QueueTray(queued: state.queued, sendNow: actions.sendNow, remove: actions.removeQueued)
                                .padding(.horizontal, 14)
                                .transition(.move(edge: .bottom).combined(with: .opacity))
                        }
                        composer.zIndex(1)
                    }
                }
                if let notice = state.notice ?? voice.problem ?? dictation.problem {
                    Text(notice).font(Violet.text(12)).foregroundStyle(Violet.inkSoft).transition(.resolve)
                }
            }
            .animation(Violet.lift, value: state.queued)
            .animation(Violet.glide, value: voice.on)
            .padding(.bottom, 18)
            .frame(maxWidth: Violet.column)
            .padding(.horizontal, 32)
            .frame(maxWidth: .infinity)
        }
    }

    /// what you are saying in voice chat, before it is sent
    private var saying: String { voice.on ? voice.ears.text.trimmingCharacters(in: .whitespaces) : "" }

    private func ring(_ size: CGFloat) -> some View {
        AgentRing(mode: ringMode, pulse: (state.streaming?.count ?? 0) + voice.spoken,
                  level: voice.phase == .listening ? voice.ears.level : nil, engine: presence)
            .frame(width: size, height: size)
            .matchedGeometryEffect(id: "ring", in: space)
            .transition(.opacity)
    }

    static func isAgentMessage(_ item: ConversationItem?) -> Bool {
        if case .message(let user, _, _, _)? = item?.kind { return !user }
        return false
    }

    /// One of the agent's turns, with the ring where the chosen placement puts it (when it stands here).
    @ViewBuilder
    private func turn<C: View>(anchor: Bool, named: Bool, @ViewBuilder _ content: () -> C) -> some View {
        switch ringPlace {
        case .beside:
            content().overlay(alignment: .topLeading) {
                if anchor { ring(34).offset(x: textInset - 34 - 8, y: -6) }
            }
        case .above:
            VStack(alignment: .leading, spacing: 4) {
                if anchor { ring(32).padding(.leading, textInset - 7) }
                content()
            }
        case .named:
            VStack(alignment: .leading, spacing: 6) {
                if named || anchor {
                    HStack(spacing: 7) {
                        ZStack {
                            if anchor { ring(24) } else {
                                Image(systemName: "circle.dotted").font(.system(size: 15, weight: .light)).foregroundStyle(Violet.inkFaint)
                            }
                        }
                        .frame(width: 24, height: 24)
                        Text(state.agentName).font(Violet.text(13).weight(.medium)).foregroundStyle(Violet.inkSoft)
                    }
                    .padding(.leading, textInset - 5)
                }
                content()
            }
        }
    }

    @ViewBuilder
    private func row(_ item: ConversationItem, firstOfTurn: Bool) -> some View {
        switch item.kind {
        case .message(let user, let text, let url, let label):
            if state.discreet && revealed != item.id {
                HiddenRow(user: user) { withAnimation(Violet.spring) { revealed = item.id } }
            } else if user {
                YourMessage(text: text).transition(.lift)
            } else {
                turn(anchor: ringAt == item.id, named: firstOfTurn) {
                    AgentMessage(text: text, linkURL: url, linkLabel: label, id: item.id,
                                 retry: state.readOnly || item.id != lastReplyID ? nil : { tryAgain() })
                }
                // the streamed words become this message in place
                .transition(item.id == state.settledID ? .identity : .resolve)
            }
        case .run(let seconds, let steps, let stopped):
            WorkedRow(seconds: seconds, steps: steps, stopped: stopped).padding(.leading, textInset).transition(.resolve)
        case .build(let build):
            BuildRow(build: build, screen: state.screen,
                     stop: { actions.stopBuild(item.id) },
                     retry: { actions.retryBuild(item.id) },
                     share: { draft = "Share \(build.title) to the store"; focused = true })
                .padding(.leading, textInset)
                .transition(.resolve)
        case .approval(let approval):
            ApprovalCard(approval: approval,
                         once: { actions.approve(item.id, false) },
                         always: { actions.approve(item.id, true) },
                         deny: { actions.deny(item.id) })
                .transition(.lift)
        }
    }

    // MARK: composer

    private var composer: some View {
        Composer(state: state, draft: $draft, focused: $focused, dictation: dictation, voice: voice, files: $files,
                 send: send, queue: queueIt, pickModel: actions.pickModel, addModel: actions.addModel, toggleDictation: {
                     withAnimation(Violet.spring) {
                         if dictation.listening {
                             dictation.stop()
                         } else {
                             dictationBase = draft.trimmingCharacters(in: .whitespaces)
                             dictation.start()
                         }
                     }
                 })
            .matchedGeometryEffect(id: "composer", in: space)
    }

    /// the latest reply, which can be tried again
    private var lastReplyID: String? {
        state.items.last { Self.isAgentMessage($0) }?.id
    }

    /// Asks again what you last asked.
    private func tryAgain() {
        for item in state.items.reversed() {
            if case .message(let user, let text, _, _) = item.kind, user { actions.send(text); return }
        }
    }

    private func send() { deliver(actions.send) }
    private func queueIt() { deliver(actions.queue) }

    private func deliver(_ go: (String) -> Void) {
        var text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !files.isEmpty {
            text += (text.isEmpty ? "" : "\n\n") + "Files on this Mac:\n" + files.map { "- " + $0.path }.joined(separator: "\n")
        }
        guard !text.isEmpty, state.canCompose else { return }
        if dictation.listening { dictation.stop() }
        withAnimation(Violet.lift) { draft = ""; files = [] }
        dictationBase = ""
        go(text)
    }
}

/// The agent at work: what it is doing, or the reply as it is written, on the text edge.
private struct PresenceRow: View {
    let live: LiveRun?
    let streaming: String?

    var body: some View {
        ZStack(alignment: .topLeading) {
            if let streaming {
                StreamingWords(text: streaming).transition(.resolve)
            } else if let live {
                ThinkingLine(run: live).transition(.resolve)
            }
        }
        .padding(.leading, textInset)
        .padding(.trailing, 24)
        .frame(maxWidth: .infinity, minHeight: 22, alignment: .topLeading)
        .animation(Violet.resolve, value: streaming == nil)
    }
}

// MARK: words

private struct YourMessage: View {
    let text: String
    var body: some View {
        HStack(spacing: 0) {
            Spacer(minLength: 120)
            Text(text)
                .font(Violet.text(15))
                .foregroundStyle(Violet.ink)
                .lineSpacing(3)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 15)
                .padding(.vertical, 10)
                .background(RoundedRectangle(cornerRadius: Violet.bubble, style: .continuous).fill(Violet.fill))
        }
    }
}

private struct AgentMessage: View {
    let text: String
    var linkURL: String?
    var linkLabel: String?
    var id: String = ""
    /// for the latest reply: ask again
    var retry: (() -> Void)? = nil
    @State private var hover = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(text)
                .font(Violet.text(15.5))
                .foregroundStyle(Violet.ink)
                .lineSpacing(5)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            if let linkURL, let url = URL(string: linkURL) {
                Link(destination: url) {
                    HStack(spacing: 6) {
                        Image(systemName: "arrow.up.right").font(.system(size: 10, weight: .semibold))
                        Text(linkLabel ?? url.host ?? linkURL)
                    }
                }
                .buttonStyle(Pill())
            }
            // under the latest reply: copy, read aloud, try again
            if retry != nil { ReplyActions(text: text, id: id, retry: retry) }
        }
        .padding(.leading, textInset)
        .padding(.trailing, 24)
        .frame(maxWidth: .infinity, alignment: .leading)
        // under an earlier one they come on hover, in the space between messages, so they take no room
        .overlay(alignment: .bottomLeading) {
            if retry == nil {
                ReplyActions(text: text, id: id, retry: nil)
                    .padding(.leading, textInset)
                    .offset(y: 24)
                    .opacity(hover ? 1 : 0)
                    .animation(Violet.hover, value: hover)
            }
        }
        .contentShape(Rectangle())
        .onHover { hover = $0 }
    }
}

/// Copy, read aloud, try again: small quiet keys under a reply (as ChatGPT and Claude keep theirs).
private struct ReplyActions: View {
    let text: String
    let id: String
    let retry: (() -> Void)?
    @ObservedObject private var speaker = Speaker.shared
    @State private var copied = false

    var body: some View {
        HStack(spacing: 2) {
            key(copied ? "checkmark" : "doc.on.doc", copied ? "Copied" : "Copy") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
                withAnimation(Violet.spring) { copied = true }
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { withAnimation(Violet.spring) { copied = false } }
            }
            key(speaker.speaking == id ? "stop.fill" : "speaker.wave.2", speaker.speaking == id ? "Stop reading" : "Read aloud") {
                speaker.toggle(text, id: id)
            }
            if let retry { key("arrow.counterclockwise", "Try again", retry) }
        }
        .padding(.leading, -7)
    }

    private func key(_ symbol: String, _ help: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 11.5)).contentTransition(.symbolEffect(.replace))
                .frame(width: 26, height: 26)
        }
        .buttonStyle(QuietKey())
        .help(help)
        .accessibilityLabel(help)
    }
}

/// A key with nothing around it at rest: its glyph in faint ink, a fill under the pointer.
private struct QuietKey: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { KeyBody(configuration: configuration) }
    private struct KeyBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .foregroundStyle(hover ? Violet.ink : Violet.inkSoft)
                .background(Violet.round.fill(hover ? Violet.fill : .clear))
                .scaleEffect(configuration.isPressed ? 0.92 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .animation(Violet.hover, value: hover)
                .onHover { hover = $0 }
        }
    }
}

/// Reads a reply aloud with the Mac's voice; one at a time.
final class Speaker: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    static let shared = Speaker()
    @Published private(set) var speaking: String?
    private let synth = AVSpeechSynthesizer()
    override init() { super.init(); synth.delegate = self }

    func toggle(_ text: String, id: String) {
        if speaking == id { synth.stopSpeaking(at: .immediate); speaking = nil; return }
        synth.stopSpeaking(at: .immediate)
        speaking = id
        synth.speak(AVSpeechUtterance(string: text))
    }

    func speechSynthesizer(_ s: AVSpeechSynthesizer, didFinish u: AVSpeechUtterance) { DispatchQueue.main.async { self.speaking = nil } }
    func speechSynthesizer(_ s: AVSpeechSynthesizer, didCancel u: AVSpeechUtterance) { DispatchQueue.main.async { self.speaking = nil } }
}

/// A reply as it is written: each new word resolves out of a blur (neo's text swap), nothing moves.
private struct StreamingWords: View {
    let text: String
    var body: some View {
        let words = text.split(separator: " ", omittingEmptySubsequences: false).map(String.init)
        WordFlow(spacing: 4.2, lineSpacing: 5) {
            ForEach(Array(words.enumerated()), id: \.offset) { _, word in
                ResolvingWord(word: word)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(text)
    }
}

private struct ResolvingWord: View {
    let word: String
    @State private var shown = false
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        Text(word)
            .font(Violet.text(15.5))
            .foregroundStyle(Violet.ink)
            .resolving(shown || still)
            .onAppear { withAnimation(Violet.resolve) { shown = true } }
    }
}

/// Lays words out in lines, as text does.
private struct WordFlow: Layout {
    var spacing: CGFloat
    var lineSpacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? 600
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0, widest: CGFloat = 0
        for s in subviews {
            let size = s.sizeThatFits(.unspecified)
            if x > 0 && x + size.width > width { y += line + lineSpacing; x = 0; line = 0 }
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x)
        }
        return CGSize(width: min(width, widest), height: y + line)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX, y = bounds.minY, line: CGFloat = 0
        for s in subviews {
            let size = s.sizeThatFits(.unspecified)
            if x > bounds.minX && x + size.width > bounds.maxX { y += line + lineSpacing; x = bounds.minX; line = 0 }
            s.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(size))
            x += size.width + spacing
            line = max(line, size.height)
        }
    }
}

private struct HiddenRow: View {
    let user: Bool
    let reveal: () -> Void
    var body: some View {
        HStack {
            if user { Spacer() }
            Button("Hidden on this Mac · Reveal", action: reveal).buttonStyle(Pill())
            if !user { Spacer() }
        }
    }
}

/// Your words in voice chat while you are still saying them: your message forming, soft and in italics.
private struct SayingRow: View {
    let text: String
    var body: some View {
        HStack {
            Spacer(minLength: 120)
            Text(text).font(Violet.text(15.5)).italic().foregroundStyle(Violet.inkSoft)
                .lineSpacing(3)
                .padding(.horizontal, 16).padding(.vertical, 10)
                .background(RoundedRectangle(cornerRadius: Violet.bubble, style: .continuous).strokeBorder(Violet.line, lineWidth: 1))
                .animation(Violet.spring, value: text)
        }
        .accessibilityLabel("You are saying: \(text)")
    }
}

private struct HeardRow: View {
    let text: String
    var body: some View {
        HStack(spacing: 8) {
            Spacer(minLength: 120)
            Image(systemName: "waveform").font(.system(size: 11)).foregroundStyle(Violet.inkFaint)
            Text(text).font(Violet.text(15)).foregroundStyle(Violet.inkSoft)
        }
        .accessibilityLabel("Heard on the phone: \(text)")
    }
}

// MARK: work

/// While it thinks: what it is doing, with a light band passing across the words (ChatGPT's 2 s shimmer), and the time.
struct ThinkingLine: View {
    let run: LiveRun
    var body: some View {
        HStack(spacing: 10) {
            Shimmer(text: run.detail.isEmpty || run.detail == "working" ? "Thinking" : run.detail.prefix(1).uppercased() + run.detail.dropFirst())
            TimelineView(.periodic(from: .now, by: 1)) { t in
                Text(Self.time(t.date.timeIntervalSince(run.started)))
                    .font(Violet.text(12.5).monospacedDigit())
                    .foregroundStyle(Violet.inkFaint)
            }
        }
        .padding(.top, 2)
    }

    static func time(_ s: Double) -> String {
        let n = max(0, Int(s.rounded()))
        return n < 60 ? "\(n)s" : "\(n / 60)m \(n % 60)s"
    }
}

/// The orange dot of something live, breathing 1 → 1.25 over 1.25 s (ChatGPT's pulsing dot).
struct LiveDot: View {
    @State private var big = false
    @Environment(\.accessibilityReduceMotion) private var still
    var body: some View {
        Circle().fill(Violet.live).frame(width: 7, height: 7)
            .scaleEffect(big ? 1.25 : 1)
            .onAppear {
                guard !still else { return }
                withAnimation(.easeInOut(duration: 0.625).repeatForever(autoreverses: true)) { big = true }
            }
    }
}

private struct Shimmer: View {
    let text: String
    @Environment(\.accessibilityReduceMotion) private var still
    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: still)) { t in
            let phase = still ? 0.5 : (t.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 2.0)) / 2.0
            let x = phase * 2.2 - 0.6
            Text(text)
                .font(Violet.text(14))
                .foregroundStyle(LinearGradient(stops: [
                    .init(color: Violet.inkFaint, location: 0),
                    .init(color: Violet.ink, location: 0.5),
                    .init(color: Violet.inkFaint, location: 1)],
                    startPoint: UnitPoint(x: x - 0.35, y: 0.5), endPoint: UnitPoint(x: x + 0.35, y: 0.5)))
                .lineLimit(1)
        }
    }
}

/// When it is done: one pill, "Worked for 6s", that opens to the steps.
private struct WorkedRow: View {
    let seconds: Double
    let steps: [String]
    let stopped: Bool
    @State private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button {
                withAnimation(Violet.spring) { open.toggle() }
            } label: {
                HStack(spacing: 6) {
                    Text((stopped ? "Stopped after " : "Worked for ") + ThinkingLine.time(seconds))
                    if !steps.isEmpty {
                        Image(systemName: "chevron.right").font(.system(size: 8.5, weight: .semibold))
                            .rotationEffect(.degrees(open ? 90 : 0))
                    }
                }
                .foregroundStyle(Violet.inkSoft)
            }
            .buttonStyle(Pill())
            .disabled(steps.isEmpty)
            if open {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(steps.enumerated()), id: \.offset) { _, step in StepPill(text: step, done: true) }
                }
                .transition(.resolve)
            }
        }
    }
}

/// One step as a pill: done steps quiet with a check, the live one raised with the orange dot (gentle.systems).
struct StepPill: View {
    let text: String
    var done = true
    var body: some View {
        HStack(spacing: 10) {
            Text(text).lineLimit(1).foregroundStyle(done ? Violet.inkSoft : Violet.ink)
            Spacer(minLength: 8)
            if done {
                Image(systemName: "checkmark").font(.system(size: 9.5, weight: .semibold)).foregroundStyle(Violet.inkFaint)
            } else {
                LiveDot()
            }
        }
        .font(Violet.text(13))
        .padding(.horizontal, 13)
        .frame(height: 28)
        .background(Violet.pill.fill(done ? Violet.fill : Violet.raised))
        .frame(maxWidth: 440, alignment: .leading)
    }
}

/// A build: its name, the steps it has taken as pills, the one it is on live, and the one thing to do next.
private struct BuildRow: View {
    let build: BuildCardState
    var screen: NSImage? = nil
    let stop: () -> Void
    let retry: () -> Void
    let share: () -> Void
    @State private var big = false

    var body: some View {
        // the steps on the left; the phone on the right, where you watch the app arrive
        HStack(alignment: .top, spacing: 22) {
            steps
            if build.status != .failed {
                PhonePeek(build: build, screen: screen, big: big)
                    .onTapGesture { withAnimation(Violet.glide) { big.toggle() } }
                    .help(big ? "Make it small" : "Look closer")
            }
        }
        .frame(maxWidth: 600, alignment: .leading)
    }

    private var steps: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Caps(label, color: build.status == .running ? Violet.live : Violet.inkSoft)
                Text(build.title).font(Violet.text(15)).foregroundStyle(Violet.ink)
                Spacer()
                time
            }
            .padding(.bottom, 4)
            ForEach(Array(shownSteps.enumerated()), id: \.offset) { _, step in
                StepPill(text: step, done: true).transition(.resolve)
            }
            if build.status == .running || build.status == .queued {
                StepPill(text: liveStep, done: false).transition(.resolve)
            }
            if build.status == .done {
                StepPill(text: "On your phone, with its own tile on Home", done: true).transition(.resolve)
            }
            if build.status == .failed || build.status == .stopped, !build.detail.isEmpty {
                Text(build.detail).font(Violet.text(13)).foregroundStyle(Violet.inkSoft).padding(.top, 2)
            }
            HStack(spacing: 6) {
                switch build.status {
                case .done: Button("Share to the store", action: share).buttonStyle(Pill())
                case .failed, .stopped:
                    if let label = build.retryLabel { Button(label.prefix(1).uppercased() + label.dropFirst(), action: retry).buttonStyle(Pill(kind: .dark)) }
                case .running, .queued:
                    if build.canStop { Button("Stop", action: stop).buttonStyle(Pill()) }
                }
            }
            .padding(.top, 2)
        }
        .animation(Violet.spring, value: build)
    }

    private var label: String {
        switch build.status {
        case .queued: return "Waiting"
        case .running: return "Building"
        case .done: return "Built"
        case .failed: return "Needs you"
        case .stopped: return "Stopped"
        }
    }

    private var shownSteps: [String] { Array(build.steps.suffix(3)) }

    private var liveStep: String {
        if build.status == .queued { return "Waiting for the builder" }
        let stage = Int(build.position.rounded())
        let words = ["Listening", "Looking in the store", "Writing it", "Building it", "Putting it on your phone", "Sharing it"]
        let said = build.detail.trimmingCharacters(in: .whitespacesAndNewlines)
        return said.isEmpty ? words[min(max(stage, 0), words.count - 1)] : said
    }

    @ViewBuilder private var time: some View {
        if build.status == .running, let started = build.started {
            TimelineView(.periodic(from: .now, by: 1)) { t in
                Text(ThinkingLine.time(t.date.timeIntervalSince(started))).font(Violet.text(12.5).monospacedDigit()).foregroundStyle(Violet.inkFaint)
            }
        } else if let s = build.seconds {
            Text(ThinkingLine.time(s)).font(Violet.text(12.5).monospacedDigit()).foregroundStyle(Violet.inkFaint)
        }
    }
}

/// A yes the agent needs before it acts: the exact action and three answers.
private struct ApprovalCard: View {
    let approval: ApprovalState
    let once: () -> Void
    let always: () -> Void
    let deny: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Caps("Needs your yes", color: Violet.live)
            Text(approval.title).font(Violet.text(16)).foregroundStyle(Violet.ink)
            Text(approval.detail).font(Violet.text(13.5)).foregroundStyle(Violet.inkSoft)
                .lineSpacing(2).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 6) {
                Spacer()
                Button("Not now", action: deny).buttonStyle(Pill())
                Button("Always on this phone", action: always).buttonStyle(Pill())
                Button("Allow", action: once).buttonStyle(Pill(kind: .dark)).keyboardShortcut(.defaultAction)
            }
            .padding(.top, 6)
        }
        .padding(18)
        .background(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Violet.raised))
    }
}

/// The queue: messages waiting for the agent to finish (Cmd-Return), on a tray joined to the composer's top. Each
/// can go now or be taken out.
private struct QueueTray: View {
    let queued: [QueuedMessage]
    let sendNow: (UUID) -> Void
    let remove: (UUID) -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(queued.enumerated()), id: \.element.id) { i, q in
                if i > 0 { Rectangle().fill(Violet.line).frame(height: 1).padding(.horizontal, 12) }
                HStack(spacing: 10) {
                    Image(systemName: "arrow.turn.down.right").font(.system(size: 10, weight: .medium)).foregroundStyle(Violet.inkFaint)
                    Text(q.text).foregroundStyle(Violet.inkSoft).lineLimit(1)
                    Spacer(minLength: 8)
                    Button("Send now") { sendNow(q.id) }
                        .buttonStyle(.plain)
                        .foregroundStyle(Violet.ink)
                    Button { remove(q.id) } label: {
                        Image(systemName: "xmark").font(.system(size: 9, weight: .semibold)).frame(width: 18, height: 18)
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(Violet.inkFaint)
                    .accessibilityLabel("Take it out of the queue")
                }
                .font(Violet.text(13))
                .padding(.horizontal, 14)
                .frame(height: 34)
                .transition(.opacity)
            }
        }
        .padding(.bottom, 6)
        .background(
            UnevenRoundedRectangle(topLeadingRadius: Look.current == .violet ? 6 : 14, bottomLeadingRadius: 0,
                                   bottomTrailingRadius: 0, topTrailingRadius: Look.current == .violet ? 6 : 14, style: .continuous)
                .fill(Violet.fill)
        )
        .padding(.bottom, -6)
        .animation(Violet.spring, value: queued)
    }
}

/// Content fades under the top of the window instead of a line (Apple's scroll edge, where the system has it).
private struct SoftEdges: ViewModifier {
    func body(content: Content) -> some View {
        if #available(macOS 26.0, *) {
            content.scrollEdgeEffectStyle(.soft, for: .top)
        } else {
            content.mask(LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black, location: 0.06),
                                                .init(color: .black, location: 1)], startPoint: .top, endPoint: .bottom))
        }
    }
}

/// The mission a chat took on, at the top of it: what it is, what it is worth, and where it stands.
private struct MissionBanner: View {
    let mission: Mission
    let builds: [BuildCardState]

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: mission.icon).font(.system(size: 14, weight: .light)).foregroundStyle(Violet.ink)
                .frame(width: 32, height: 32).background(Violet.round.fill(Violet.fill))
            VStack(alignment: .leading, spacing: 2) {
                Text("Mission · \(mission.kind.rawValue) · \(mission.points) pt").font(Violet.text(12)).foregroundStyle(Violet.inkSoft)
                Text(mission.name).font(Violet.text(15)).foregroundStyle(Violet.ink).lineLimit(1)
            }
            Spacer(minLength: 8)
            HStack(spacing: 7) {
                if stage == "Building" { LiveDot() }
                Text(stage).contentTransition(.opacity)
            }
            .font(Violet.text(12.5))
            .foregroundStyle(Violet.ink)
            .padding(.horizontal, 11)
            .frame(height: 26)
            .background(Violet.pill.fill(Violet.fill))
            .animation(Violet.spring, value: stage)
        }
        .padding(.leading, textInset - 4)
        .padding(.trailing, 12)
        .padding(.vertical, 10)
        .background(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Violet.raised))
        .overlay(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).strokeBorder(Violet.line, lineWidth: 1))
    }

    private var stage: String {
        if builds.contains(where: { $0.status == .running || $0.status == .queued }) { return "Building" }
        if builds.contains(where: { $0.status == .done }) { return "Built · share it to earn" }
        if builds.contains(where: { $0.status == .failed }) { return "Needs you" }
        return mission.kind == .apps ? "Taken on" : "Planning"
    }
}

/// The phone beside a build: its Home, where the new app's tile comes up as the build goes, or the phone's own
/// screen when the Mac is mirroring it. Click it to look closer.
private struct PhonePeek: View {
    let build: BuildCardState
    let screen: NSImage?
    let big: Bool

    private var width: CGFloat { big ? 210 : 96 }
    private var running: Bool { build.status == .running || build.status == .queued }

    var body: some View {
        VStack(spacing: 8) {
            ZStack {
                RoundedRectangle(cornerRadius: width * 0.16, style: .continuous).fill(Color(white: 0.06))
                    .overlay(RoundedRectangle(cornerRadius: width * 0.16, style: .continuous).strokeBorder(.white.opacity(0.1), lineWidth: 1))
                Group {
                    if let screen {
                        Image(nsImage: screen).resizable().scaledToFill()
                    } else {
                        home
                    }
                }
                .frame(width: width - 6, height: width * 2.1 - 6)
                .clipShape(RoundedRectangle(cornerRadius: width * 0.14, style: .continuous))
            }
            .frame(width: width, height: width * 2.1)
            .environment(\.colorScheme, .dark)
            .contentShape(Rectangle())
            Text(caption).font(Violet.text(11.5)).foregroundStyle(Violet.inkFaint).fixedSize()
                .contentTransition(.opacity)
        }
        .animation(Violet.glide, value: build.status)
    }

    private var caption: String {
        if screen != nil { return "Your phone, live" }
        switch build.status {
        case .queued, .running: return "Coming to your phone"
        case .done: return "On your phone"
        default: return "Your phone"
        }
    }

    /// Home as the phone draws it: tiles in a grid, the new one last
    private var home: some View {
        let tile = (width - 6 - 4 * gap) / 3
        return ZStack(alignment: .top) {
            Color(white: 0.11)
            VStack(alignment: .leading, spacing: gap) {
                Text("Home").font(.custom("SpaceGrotesk-Light", size: width * 0.11)).foregroundStyle(.white.opacity(0.85))
                    .padding(.bottom, 2)
                ForEach(0..<3, id: \.self) { r in
                    HStack(spacing: gap) {
                        ForEach(0..<3, id: \.self) { c in
                            let i = r * 3 + c
                            if i < 7 {
                                RoundedRectangle(cornerRadius: tile * 0.24, style: .continuous).fill(.white.opacity(0.09))
                                    .frame(width: tile, height: tile)
                            } else if i == 7 {
                                newTile(tile)
                            } else {
                                Color.clear.frame(width: tile, height: tile)
                            }
                        }
                    }
                }
                if big {
                    Text(build.title).font(.system(size: 11)).foregroundStyle(.white.opacity(0.6))
                        .padding(.top, 2).transition(.opacity)
                }
            }
            .padding(.top, width * 0.16)
            .padding(.horizontal, gap)
        }
    }

    private var gap: CGFloat { big ? 9 : 5 }

    /// the new app's place: the ring at work while it is made, its tile once it is on the phone
    @ViewBuilder private func newTile(_ size: CGFloat) -> some View {
        ZStack {
            if build.status == .done {
                RoundedRectangle(cornerRadius: size * 0.24, style: .continuous).fill(.white)
                    .overlay(Text(String(build.title.prefix(1))).font(.custom("SpaceGrotesk-Light", size: size * 0.5)).foregroundStyle(.black))
                    .transition(.scale(scale: 0.6).combined(with: .opacity))
            } else {
                RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
                    .strokeBorder(.white.opacity(0.35), style: StrokeStyle(lineWidth: 1, dash: [3, 3]))
                if running { AgentRing(mode: .think).frame(width: size * 0.7, height: size * 0.7) }
            }
        }
        .frame(width: size, height: size)
    }
}
