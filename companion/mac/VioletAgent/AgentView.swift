// The agent, and nothing else. Home is the ring and a greeting with the composer in the middle of the window; the
// first message sends it gliding to the bottom as the conversation opens above it. Your words lift out of the
// composer; while the agent thinks and speaks its ring stands in the margin beside it, and when the reply is done
// the ring settles over it and fades instead of being taken away. Every move is a spring from where things are.
import AppKit
import SwiftUI

struct AgentScreen: View {
    let state: ConversationState
    let actions: ConversationActions
    @Binding var draft: String

    @Namespace private var space
    @FocusState private var focused: Bool
    @State private var revealed: String?
    @StateObject private var dictation = Dictation()
    /// the agent's one ring in the conversation: thinking, speaking and settling are the same ring
    @State private var presence = RingEngine()
    /// the draft as it was when dictation began, so what is said is added to it
    @State private var dictationBase = ""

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
        .onAppear { focused = true }
        .onChange(of: dictation.text) { _, said in
            guard dictation.listening || !said.isEmpty else { return }
            draft = dictationBase.isEmpty ? said : dictationBase + " " + said
        }
    }

    // MARK: home

    private func homeView(height: CGFloat) -> some View {
        VStack(spacing: 0) {
            Spacer().frame(height: max(60, height * 0.15))
            VStack(spacing: 6) {
                AgentRing(mode: dictation.listening || !state.heard.isEmpty || !draft.isEmpty ? .listen : .idle,
                          pulse: draft.count + state.heard.count,
                          level: dictation.listening ? dictation.level : nil)
                    .frame(width: 176, height: 176)
                Text("What should we make?")
                    .font(Violet.display(42))
                    .tracking(-1.3)
                    .foregroundStyle(Violet.ink)
            }
            .padding(.bottom, 26)
            composer.frame(maxWidth: Violet.column - 80)
            HStack(spacing: 6) {
                ForEach(["A scorekeeper", "Dice I can shake", "A habit tracker", "A moon lander"], id: \.self) { idea in
                    Button(idea) {
                        draft = "Make me " + idea.prefix(1).lowercased() + idea.dropFirst()
                        focused = true
                    }
                    .buttonStyle(Pill())
                    .disabled(!state.canCompose)
                }
            }
            .padding(.top, 16)
            if !state.canCompose {
                Text(state.composeHint).font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft).padding(.top, 18)
            }
            Spacer()
        }
        .padding(.horizontal, 40)
        .frame(maxWidth: .infinity)
    }

    // MARK: thread

    private var speaking: Bool { state.live != nil || state.streaming != nil }

    private var threadView: some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 22) {
                        ForEach(Array(state.items.enumerated()), id: \.element.id) { _, item in
                            row(item).id(item.id)
                        }
                        if speaking {
                            PresenceRow(live: state.live, streaming: state.streaming, engine: presence)
                                .transition(.asymmetric(insertion: .resolve, removal: .identity))
                        }
                        if !state.heard.isEmpty && !state.discreet {
                            HeardRow(text: state.heard).transition(.resolve)
                        }
                        Color.clear.frame(height: 4).id("end")
                    }
                    .animation(Violet.lift, value: state.items.count)
                    .animation(Violet.spring, value: state.live)
                    .padding(.horizontal, 48)
                    .padding(.top, 60)
                    .padding(.bottom, 24)
                    .frame(maxWidth: Violet.column + 32)
                    .frame(maxWidth: .infinity)
                }
                .scrollIndicators(.never)
                .modifier(SoftEdges())
                .onChange(of: state.items.count) { _, _ in withAnimation(Violet.spring) { proxy.scrollTo("end", anchor: .bottom) } }
                .onChange(of: state.streaming) { _, _ in proxy.scrollTo("end", anchor: .bottom) }
                .onChange(of: state.live) { _, _ in withAnimation(Violet.spring) { proxy.scrollTo("end", anchor: .bottom) } }
                .onAppear { proxy.scrollTo("end", anchor: .bottom) }
            }
            VStack(spacing: 8) {
                ForEach(state.queued) { q in
                    QueuedPill(message: q, sendNow: { actions.sendNow(q.id) }, remove: { actions.removeQueued(q.id) })
                        .transition(.lift)
                }
                composer
                if let notice = state.notice ?? dictation.problem {
                    Text(notice).font(Violet.text(12)).foregroundStyle(Violet.inkSoft).transition(.resolve)
                }
            }
            .animation(Violet.lift, value: state.queued)
            .padding(.horizontal, 32)
            .padding(.bottom, 18)
            .frame(maxWidth: Violet.column)
            .frame(maxWidth: .infinity)
        }
    }

    @ViewBuilder
    private func row(_ item: ConversationItem) -> some View {
        switch item.kind {
        case .message(let user, let text, let url, let label):
            if state.discreet && revealed != item.id {
                HiddenRow(user: user) { withAnimation(Violet.spring) { revealed = item.id } }
            } else if user {
                YourMessage(text: text).transition(.lift)
            } else if item.id == state.settledID {
                // the streamed words become this message in place; the ring that spoke it settles and fades
                AgentMessage(text: text, linkURL: url, linkLabel: label, settling: presence).transition(.identity)
            } else {
                AgentMessage(text: text, linkURL: url, linkLabel: label).transition(.resolve)
            }
        case .run(let seconds, let steps, let stopped):
            WorkedRow(seconds: seconds, steps: steps, stopped: stopped).transition(.resolve)
        case .build(let build):
            BuildRow(build: build,
                     stop: { actions.stopBuild(item.id) },
                     retry: { actions.retryBuild(item.id) },
                     share: { draft = "Share \(build.title) to the store"; focused = true })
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

    private var empty: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    private var stoppable: Bool {
        empty && state.items.contains { if case .build(let b) = $0.kind { return b.canStop && b.status == .running }; return false }
    }

    private var composer: some View {
        HStack(alignment: .bottom, spacing: 6) {
            ZStack(alignment: .topLeading) {
                if dictation.listening && draft.isEmpty {
                    Text("Listening…").font(Violet.text(15.5)).foregroundStyle(Violet.inkFaint).padding(.vertical, 7)
                }
                TextField(state.canCompose ? "Ask \(state.agentName)" : "", text: $draft, axis: .vertical)
                    .textFieldStyle(.plain)
                    .font(Violet.text(15.5))
                    .foregroundStyle(Violet.ink)
                    .lineLimit(1...10)
                    .focused($focused)
                    .disabled(!state.canCompose)
                    .padding(.vertical, 7)
                    // Return sends; Shift-Return (or Option-Return) starts a new line
                    .onKeyPress(.return, phases: .down) { press in
                        if press.modifiers.contains(.shift) || press.modifiers.contains(.option) {
                            draft.append("\n")
                        } else {
                            send()
                        }
                        return .handled
                    }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button {
                withAnimation(Violet.spring) {
                    if !dictation.listening { dictationBase = draft.trimmingCharacters(in: .whitespaces) }
                    dictation.toggle()
                }
            } label: {
                ZStack {
                    if dictation.listening {
                        AgentRing(mode: .listen, level: dictation.level).frame(width: 30, height: 30)
                            .transition(.scale(scale: 0.6).combined(with: .opacity))
                    } else {
                        Image(systemName: "mic").transition(.scale(scale: 0.6).combined(with: .opacity))
                    }
                }
            }
            .buttonStyle(RoundKey(dark: false))
            .disabled(!state.canCompose)
            .help(dictation.listening ? "Stop dictating" : "Dictate")
            .accessibilityLabel(dictation.listening ? "Stop dictating" : "Dictate")
            Button(action: stoppable ? stopRunning : send) {
                Image(systemName: stoppable ? "stop.fill" : "arrow.up")
                    .contentTransition(.symbolEffect(.replace))
            }
            .buttonStyle(RoundKey(dark: stoppable || (!empty && state.canCompose)))
            .disabled(!stoppable && (empty || !state.canCompose))
            .animation(Violet.spring, value: stoppable)
            .animation(Violet.spring, value: empty)
            .accessibilityLabel(stoppable ? "Stop" : (speaking ? "Queue message" : "Send"))
        }
        .padding(.leading, 20)
        .padding(.trailing, 9)
        .padding(.vertical, 9)
        .frame(minHeight: 52)
        .background(RoundedRectangle(cornerRadius: Violet.composer, style: .continuous).fill(Violet.raised))
        .glass(radius: Violet.composer)
        .shadow(color: .black.opacity(0.04), radius: 4, y: 3)
        .shadow(color: .black.opacity(0.05), radius: 10)
        .matchedGeometryEffect(id: "composer", in: space)
        .contentShape(Rectangle())
        .onTapGesture { focused = true }
    }

    private func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, state.canCompose else { return }
        if dictation.listening { dictation.stop() }
        withAnimation(Violet.lift) { draft = "" }
        dictationBase = ""
        actions.send(text)
    }

    private func stopRunning() {
        if let item = state.items.last(where: { if case .build(let b) = $0.kind { return b.canStop && b.status == .running }; return false }) {
            actions.stopBuild(item.id)
        }
    }
}

/// The agent at work: the ring in the margin (thinking: a comet; speaking: it pulses with the words), and beside it
/// what it is doing, or the reply as it is written. The ring is one engine from first thought to last word.
private struct PresenceRow: View {
    let live: LiveRun?
    let streaming: String?
    let engine: RingEngine

    var body: some View {
        ZStack(alignment: .topLeading) {
            if let streaming {
                StreamingWords(text: streaming).padding(.trailing, 48).transition(.resolve)
            } else if let live {
                ThinkingLine(run: live).transition(.resolve)
            }
        }
        .frame(minHeight: 22, alignment: .topLeading)
        .overlay(alignment: .topLeading) {
            AgentRing(mode: streaming != nil ? .speak : .think, pulse: streaming?.count ?? 0, engine: engine)
                .frame(width: 34, height: 34)
                .offset(x: -42, y: -6)
        }
        .animation(Violet.resolve, value: streaming == nil)
    }
}

// MARK: words

private struct YourMessage: View {
    let text: String
    var body: some View {
        HStack {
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
    /// the ring that spoke this reply, settling over it and fading
    var settling: RingEngine? = nil
    @State private var settled = false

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
        }
        .padding(.trailing, 48)
        .overlay(alignment: .topLeading) {
            if let settling {
                AgentRing(mode: .idle, engine: settling)
                    .frame(width: 34, height: 34)
                    .offset(x: -42, y: -6)
                    .scaleEffect(settled ? 0.55 : 1, anchor: UnitPoint(x: -0.75, y: 0.3))
                    .blur(radius: settled ? 3 : 0)
                    .opacity(settled ? 0 : 1)
                    .onAppear { withAnimation(.easeOut(duration: 1.4).delay(0.25)) { settled = true } }
            }
        }
    }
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

private struct HeardRow: View {
    let text: String
    var body: some View {
        HStack(spacing: 8) {
            Spacer(minLength: 120)
            AgentRing(mode: .listen, pulse: text.count).frame(width: 26, height: 26)
            Text(text).font(Violet.text(15)).foregroundStyle(Violet.inkSoft)
        }
        .accessibilityLabel("Heard on the phone: \(text)")
    }
}

// MARK: work

/// While it thinks: what it is doing, with a light band passing across the words (ChatGPT's 2 s shimmer), and the time.
private struct ThinkingLine: View {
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
private struct LiveDot: View {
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
private struct StepPill: View {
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
        .background(Capsule(style: .continuous).fill(done ? Violet.fill : Violet.raised))
        .frame(maxWidth: 440, alignment: .leading)
    }
}

/// A build: its name, the steps it has taken as pills, the one it is on live, and the one thing to do next.
private struct BuildRow: View {
    let build: BuildCardState
    let stop: () -> Void
    let retry: () -> Void
    let share: () -> Void

    var body: some View {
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

private struct QueuedPill: View {
    let message: QueuedMessage
    let sendNow: () -> Void
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Text("Next").foregroundStyle(Violet.inkFaint)
            Text(message.text).foregroundStyle(Violet.inkSoft).lineLimit(1)
            Spacer(minLength: 6)
            Button("Send now", action: sendNow).buttonStyle(Pill(kind: .raised, height: 24))
            Button(action: remove) { Image(systemName: "xmark") }
                .buttonStyle(RoundKey(dark: false, size: 24))
                .accessibilityLabel("Remove")
        }
        .font(Violet.text(13))
        .padding(.leading, 14)
        .padding(.trailing, 4)
        .frame(height: 32)
        .background(Capsule(style: .continuous).fill(Violet.fill))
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
