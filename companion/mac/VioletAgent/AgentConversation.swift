// The agent, on the Mac. What you say and what it says, and between them the work: a run that shows its steps and
// its time and folds away when it is done, a build drawn as the website's stages with the red mark where it is,
// approvals in the flow with the exact action named, follow-ups queued while it works, what the phone hears as it
// hears it. The view draws a ConversationState; LiveConversation makes one from an AgentModel, and the preview
// (--preview) from a fixture.
import AppKit
import Combine
import SwiftUI

// MARK: state

struct ConversationState {
    var agentName = "Violet"
    var phoneName = "your phone"
    var online = false
    var discreet = false
    var canCompose = false
    var composeHint = "Available when the models are running"
    var items: [ConversationItem] = []
    /// the reply being written now
    var streaming: String?
    var live: LiveRun?
    /// what the phone's microphone is hearing now
    var heard = ""
    var queued: [QueuedMessage] = []
    var notice: String?
}

struct LiveRun: Equatable {
    var detail: String
    var started: Date
    var steps: [String]
}

struct QueuedMessage: Identifiable, Equatable {
    let id = UUID()
    let text: String
}

struct ConversationItem: Identifiable {
    enum Kind {
        case message(user: Bool, text: String, linkURL: String?, linkLabel: String?)
        case run(seconds: Double, steps: [String], stopped: Bool)
        case build(BuildCardState)
        case approval(ApprovalState)
    }
    let id: String
    let at: Date
    let kind: Kind
}

struct BuildCardState: Equatable {
    enum Status: Equatable { case queued, running, done, failed, stopped }
    static let stages = ["you say it", "the store", "it writes it", "it builds it", "on your phone", "you share it"]

    var title: String
    var status: Status
    var position: Double
    var detail: String
    var steps: [String]
    var seconds: Double?
    var started: Date?
    var canStop = false
    var retryLabel: String?
}

struct ApprovalState: Equatable {
    var title: String
    var detail: String
    var reason: String
}

struct ConversationActions {
    var send: (String) -> Void = { _ in }
    var sendNow: (UUID) -> Void = { _ in }
    var removeQueued: (UUID) -> Void = { _ in }
    var stopBuild: (String) -> Void = { _ in }
    var retryBuild: (String) -> Void = { _ in }
    var approve: (String, Bool) -> Void = { _, _ in }
    var deny: (String) -> Void = { _ in }
}

// MARK: the view

struct AgentConversationView: View {
    let state: ConversationState
    let actions: ConversationActions
    @Binding var draft: String
    var footer: AnyView? = nil

    @State private var revealed: String?
    @FocusState private var composerFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 26) {
                        if state.items.isEmpty && state.streaming == nil && state.live == nil {
                            EmptyAgent(state: state) { idea in
                                draft = idea
                                composerFocused = true
                            }
                        }
                        ForEach(Array(state.items.enumerated()), id: \.element.id) { index, item in
                            itemView(item, previous: index > 0 ? state.items[index - 1] : nil)
                                .id(item.id)
                                .transition(.opacity.combined(with: .offset(y: 4)))
                        }
                        if let text = state.streaming {
                            AgentWords(name: state.agentName, text: text, showName: !lastWasAgent, writing: true)
                                .transition(.opacity.combined(with: .offset(y: 4)))
                        }
                        if let live = state.live {
                            LiveRunRow(run: live)
                                .transition(.opacity)
                        }
                        if !state.heard.isEmpty && !state.discreet {
                            HeardRow(text: state.heard)
                                .transition(.opacity)
                        }
                        Color.clear.frame(height: 1).id("end")
                    }
                    .animation(Violet.ease, value: state.items.count)
                    .animation(Violet.ease, value: state.live)
                    .animation(Violet.ease, value: state.streaming == nil)
                    .padding(.horizontal, 44)
                    .padding(.top, 34)
                    .padding(.bottom, 20)
                    .frame(maxWidth: 780, alignment: .leading)
                    .frame(maxWidth: .infinity)
                }
                .scrollIndicators(.never)
                .onChange(of: state.items.count) { _, _ in withAnimation(Violet.ease) { proxy.scrollTo("end", anchor: .bottom) } }
                .onChange(of: state.streaming) { _, _ in proxy.scrollTo("end", anchor: .bottom) }
                .onChange(of: state.live) { _, _ in proxy.scrollTo("end", anchor: .bottom) }
                .onAppear { proxy.scrollTo("end", anchor: .bottom) }
            }
            VStack(alignment: .leading, spacing: 8) {
                if let notice = state.notice {
                    MonoLabel(notice, color: Violet.inkSoft)
                }
                ForEach(state.queued) { q in
                    QueuedRow(message: q, sendNow: { actions.sendNow(q.id) }, remove: { actions.removeQueued(q.id) })
                        .transition(.opacity.combined(with: .offset(y: 4)))
                }
                Composer(state: state, draft: $draft, focused: $composerFocused, send: send)
                if let footer { footer }
            }
            .animation(Violet.ease, value: state.queued)
            .padding(.horizontal, 44)
            .padding(.bottom, 18)
            .frame(maxWidth: 780)
            .frame(maxWidth: .infinity)
        }
        .background(Violet.ground)
    }

    private var lastWasAgent: Bool {
        if case .message(let user, _, _, _)? = state.items.last?.kind { return !user }
        return false
    }

    private func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, state.canCompose else { return }
        draft = ""
        actions.send(text)
    }

    @ViewBuilder
    private func itemView(_ item: ConversationItem, previous: ConversationItem?) -> some View {
        switch item.kind {
        case .message(let user, let text, let url, let label):
            if state.discreet && revealed != item.id {
                HiddenWords(user: user, who: user ? state.phoneName : state.agentName) { revealed = item.id }
            } else if user {
                YourWords(text: text)
            } else {
                AgentWords(name: state.agentName, text: text, showName: !previousIsAgent(previous),
                           linkURL: url, linkLabel: label)
            }
        case .run(let seconds, let steps, let stopped):
            RunRecordRow(seconds: seconds, steps: steps, stopped: stopped)
        case .build(let build):
            BuildCard(build: build,
                      stop: { actions.stopBuild(item.id) },
                      retry: { actions.retryBuild(item.id) },
                      share: { draft = "Share \(build.title) to the store"; composerFocused = true })
        case .approval(let approval):
            ApprovalCard(approval: approval,
                         once: { actions.approve(item.id, false) },
                         always: { actions.approve(item.id, true) },
                         deny: { actions.deny(item.id) })
        }
    }

    private func previousIsAgent(_ previous: ConversationItem?) -> Bool {
        if case .message(let user, _, _, _)? = previous?.kind { return !user }
        return false
    }
}

// MARK: words

private struct YourWords: View {
    let text: String
    var body: some View {
        HStack {
            Spacer(minLength: 90)
            Text(text)
                .font(Violet.sans(15))
                .foregroundStyle(Violet.ink)
                .lineSpacing(4)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .lineBox(Violet.lineSeen, padding: EdgeInsets(top: 11, leading: 15, bottom: 12, trailing: 15))
        }
    }
}

private struct AgentWords: View {
    let name: String
    let text: String
    var showName = true
    var writing = false
    var linkURL: String? = nil
    var linkLabel: String? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if showName { MonoLabel(name) }
            // While it is written, the site's cursor stands after the last word: a small red block.
            (Text(text).foregroundColor(Violet.ink) + Text(writing ? "\u{00A0}\u{258D}" : "").foregroundColor(Violet.accent))
                .font(Violet.sans(16))
                .lineSpacing(6)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            if let linkURL, let url = URL(string: linkURL) {
                HStack(spacing: 10) {
                    Image(systemName: "link").font(.system(size: 11)).foregroundStyle(Violet.inkSoft)
                    Link(linkLabel ?? url.host ?? linkURL, destination: url)
                        .font(Violet.mono(12))
                        .foregroundStyle(Violet.ink)
                    Spacer(minLength: 8)
                    Button("copy") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(linkURL, forType: .string)
                    }
                    .buttonStyle(VioletKey(kind: .line, small: true))
                }
                .lineBox(Violet.line, padding: EdgeInsets(top: 7, leading: 12, bottom: 7, trailing: 8))
                .frame(maxWidth: 480)
            }
        }
        .padding(.trailing, 60)
    }
}

private struct HiddenWords: View {
    let user: Bool
    let who: String
    let reveal: () -> Void
    var body: some View {
        HStack(spacing: 12) {
            if user { Spacer(minLength: 90) }
            MonoLabel(who + " · hidden")
            Button("reveal", action: reveal).buttonStyle(VioletKey(kind: .line, small: true))
            if !user { Spacer() }
        }
    }
}

private struct HeardRow: View {
    let text: String
    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Spacer(minLength: 90)
            Image(systemName: "waveform").font(.system(size: 11)).foregroundStyle(Violet.inkFaint)
            Text(text)
                .font(Violet.sans(15))
                .foregroundStyle(Violet.inkSoft)
                .italic()
        }
        .accessibilityLabel("Heard on the phone: \(text)")
    }
}

// MARK: the work

/// While it works: lines turning by under the red mark, what it is doing, and the time.
private struct LiveRunRow: View {
    let run: LiveRun
    var body: some View {
        HStack(spacing: 14) {
            TurningLines(width: 72)
            MonoLabel(run.detail.isEmpty ? "working" : run.detail, color: Violet.inkSoft, size: 12)
                .lineLimit(1)
            Spacer(minLength: 12)
            TimelineView(.periodic(from: .now, by: 1)) { t in
                MonoLabel(Self.duration(t.date.timeIntervalSince(run.started)), size: 12)
                    .monospacedDigit()
            }
        }
        .accessibilityElement(children: .combine)
    }

    static func duration(_ seconds: Double) -> String {
        let s = max(0, Int(seconds.rounded()))
        return s < 60 ? "\(s) s" : "\(s / 60) min \(s % 60) s"
    }
}

/// When it is done: one line, "worked for 14 s", that opens to the steps.
private struct RunRecordRow: View {
    let seconds: Double
    let steps: [String]
    let stopped: Bool
    @State private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Button {
                withAnimation(Violet.ease) { open.toggle() }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 8.5, weight: .semibold))
                        .rotationEffect(.degrees(open ? 90 : 0))
                        .foregroundStyle(Violet.inkFaint)
                    MonoLabel((stopped ? "stopped after " : "worked for ") + LiveRunRow.duration(seconds))
                    if !steps.isEmpty && !open { MonoLabel("· " + (steps.last ?? "")).lineLimit(1) }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(steps.isEmpty)
            if open {
                StepList(steps: steps)
                    .transition(.opacity)
            }
        }
    }
}

private struct StepList: View {
    let steps: [String]
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                Text(step)
                    .font(Violet.mono(11.5))
                    .foregroundStyle(Violet.inkSoft)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.leading, 14)
        .overlay(alignment: .leading) { Hairline(vertical: true, color: Violet.line) }
        .padding(.leading, 3)
    }
}

/// A build: framed as a part, its name over the frame, the stages under it with the red mark where it is.
private struct BuildCard: View {
    let build: BuildCardState
    let stop: () -> Void
    let retry: () -> Void
    let share: () -> Void
    @State private var open = false

    var body: some View {
        FramedPart(label: label) {
            VStack(alignment: .leading, spacing: 18) {
                HStack(alignment: .firstTextBaseline) {
                    Text(build.title)
                        .violetDisplay(26)
                        .lineLimit(2)
                    Spacer(minLength: 16)
                    timeLabel
                }
                StageRuler(stages: BuildCardState.stages, position: build.position)
                    .padding(.horizontal, -6)
                if !build.detail.isEmpty {
                    Text(build.detail)
                        .font(Violet.mono(12))
                        .foregroundStyle(build.status == .failed ? Violet.ink : Violet.inkSoft)
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack(spacing: 8) {
                    if !build.steps.isEmpty {
                        Button {
                            withAnimation(Violet.ease) { open.toggle() }
                        } label: {
                            HStack(spacing: 7) {
                                Image(systemName: "chevron.right")
                                    .font(.system(size: 8.5, weight: .semibold))
                                    .rotationEffect(.degrees(open ? 90 : 0))
                                MonoLabel(open ? "hide the steps" : "the steps", color: Violet.inkSoft)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(Violet.inkFaint)
                    }
                    Spacer()
                    switch build.status {
                    case .running, .queued:
                        if build.canStop { Button("stop", action: stop).buttonStyle(VioletKey(kind: .line, small: true)) }
                    case .done:
                        Button("share it", action: share).buttonStyle(VioletKey(kind: .quiet, small: true))
                    case .failed, .stopped:
                        if let retryLabel = build.retryLabel {
                            Button(retryLabel, action: retry).buttonStyle(VioletKey(kind: .ink, small: true))
                        }
                    }
                }
                if open { StepList(steps: build.steps).transition(.opacity) }
            }
            .padding(EdgeInsets(top: 18, leading: 20, bottom: 18, trailing: 20))
        }
    }

    private var label: String {
        switch build.status {
        case .queued: return "build · waiting its turn"
        case .running: return "build"
        case .done: return "built"
        case .failed: return "build · needs you"
        case .stopped: return "build · stopped"
        }
    }

    @ViewBuilder private var timeLabel: some View {
        if build.status == .running, let started = build.started {
            TimelineView(.periodic(from: .now, by: 1)) { t in
                MonoLabel(LiveRunRow.duration(t.date.timeIntervalSince(started)), size: 12).monospacedDigit()
            }
        } else if let seconds = build.seconds {
            MonoLabel(LiveRunRow.duration(seconds), size: 12).monospacedDigit()
        }
    }
}

/// A yes the agent needs before it acts: the exact action, why, and three answers.
private struct ApprovalCard: View {
    let approval: ApprovalState
    let once: () -> Void
    let always: () -> Void
    let deny: () -> Void

    var body: some View {
        FramedPart(label: "needs your yes") {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .top, spacing: 12) {
                    Rectangle().fill(Violet.accent).frame(width: 14, height: 2).padding(.top, 10)
                    VStack(alignment: .leading, spacing: 6) {
                        Text(approval.title)
                            .font(Violet.sans(17))
                            .foregroundStyle(Violet.ink)
                            .fixedSize(horizontal: false, vertical: true)
                        Text(approval.detail)
                            .font(Violet.mono(12))
                            .foregroundStyle(Violet.inkSoft)
                            .fixedSize(horizontal: false, vertical: true)
                        if !approval.reason.isEmpty {
                            MonoLabel(approval.reason)
                        }
                    }
                }
                HStack(spacing: 8) {
                    Spacer()
                    Button("not now", action: deny).buttonStyle(VioletKey(kind: .line, small: true))
                    Button("always on this phone", action: always).buttonStyle(VioletKey(kind: .quiet, small: true))
                    Button("allow once", action: once).buttonStyle(VioletKey(kind: .ink, small: true))
                        .keyboardShortcut(.defaultAction)
                }
            }
            .padding(EdgeInsets(top: 16, leading: 18, bottom: 16, trailing: 18))
        }
    }
}

// MARK: the composer

private struct QueuedRow: View {
    let message: QueuedMessage
    let sendNow: () -> Void
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            MonoLabel("next")
            Text(message.text)
                .font(Violet.sans(14))
                .foregroundStyle(Violet.inkSoft)
                .lineLimit(1)
            Spacer(minLength: 8)
            Button("send now", action: sendNow).buttonStyle(VioletKey(kind: .quiet, small: true))
            Button(action: remove) { Image(systemName: "xmark") }
                .buttonStyle(VioletIconKey(filled: false, size: 24))
                .accessibilityLabel("Remove queued message")
        }
        .lineBox(Violet.line, padding: EdgeInsets(top: 6, leading: 12, bottom: 6, trailing: 6))
    }
}

private struct Composer: View {
    let state: ConversationState
    @Binding var draft: String
    var focused: FocusState<Bool>.Binding
    let send: () -> Void

    private var working: Bool { state.live != nil || state.streaming != nil }
    private var empty: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            TextField(state.canCompose ? "Ask \(state.agentName) for an app, or anything" : state.composeHint,
                      text: $draft, axis: .vertical)
                .textFieldStyle(.plain)
                .font(Violet.sans(16))
                .foregroundStyle(Violet.ink)
                .lineLimit(1...7)
                .focused(focused)
                .disabled(!state.canCompose)
                .onSubmit(send)
            HStack(spacing: 10) {
                Circle()
                    .fill(state.online ? Violet.ink : Violet.inkFaint)
                    .frame(width: 5, height: 5)
                MonoLabel(state.online ? "to \(state.agentName) on \(state.phoneName)" : "\(state.phoneName) is offline · typed turns still reach \(state.agentName) on this Mac")
                    .lineLimit(1)
                Spacer(minLength: 8)
                if working && !empty {
                    MonoLabel("it is working: this goes next")
                }
                Button(action: send) { Image(systemName: "arrow.up") }
                    .buttonStyle(VioletIconKey(filled: !empty && state.canCompose))
                    .disabled(empty || !state.canCompose)
                    .accessibilityLabel(working ? "Queue message" : "Send")
            }
        }
        .lineBox(focused.wrappedValue ? Violet.lineStrong : Violet.lineSeen,
                 fill: Violet.ground,
                 padding: EdgeInsets(top: 14, leading: 16, bottom: 10, trailing: 10))
        .animation(Violet.ease, value: focused.wrappedValue)
        .contentShape(Rectangle())
        .onTapGesture { focused.wrappedValue = true }
    }
}

// MARK: empty

private struct EmptyAgent: View {
    let state: ConversationState
    let use: (String) -> Void
    static let picks = ["a simple scorekeeper", "dice I can shake", "a habit tracker", "a moon lander game"]

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            VStack(alignment: .leading, spacing: 14) {
                MonoLabel("\(state.agentName) · on \(state.phoneName)")
                Text("Say what you want.")
                    .violetDisplay(52)
                Text("\(state.agentName) writes it, builds it and puts it on your phone. One more word and it is in the store for everyone.")
                    .font(Violet.sans(18))
                    .foregroundStyle(Violet.inkSoft)
                    .lineSpacing(5)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 520, alignment: .leading)
            }
            StageRuler(stages: BuildCardState.stages, position: 0)
                .frame(maxWidth: 620)
                .padding(.horizontal, -6)
            VStack(alignment: .leading, spacing: 10) {
                MonoLabel("try")
                HStack(spacing: 8) {
                    ForEach(Self.picks, id: \.self) { pick in
                        Button(pick) { use("Make me " + pick) }
                            .buttonStyle(VioletKey(kind: .quiet, small: true))
                            .disabled(!state.canCompose)
                    }
                }
            }
        }
        .padding(.top, 40)
        .padding(.bottom, 20)
    }
}

// MARK: from the model

/// What the view keeps about a phone's conversation that the model does not: finished runs and queued follow-ups.
/// One per phone, so it outlives switching between sections.
final class ConversationLedger: ObservableObject {
    struct Run { let started: Date; let seconds: Double; let steps: [String]; let stopped: Bool }

    @Published private(set) var runs: [Run] = []
    @Published private(set) var live: LiveRun?
    @Published var queued: [QueuedMessage] = []
    private weak var model: AgentModel?
    private var watch: AnyCancellable?
    private static var ledgers: [ObjectIdentifier: ConversationLedger] = [:]

    static func of(_ model: AgentModel) -> ConversationLedger {
        if let ledger = ledgers[ObjectIdentifier(model)] { return ledger }
        let ledger = ConversationLedger(model)
        ledgers[ObjectIdentifier(model)] = ledger
        return ledger
    }

    private init(_ model: AgentModel) {
        self.model = model
        watch = model.$textTurnStatus.removeDuplicates().sink { [weak self] status in self?.update(status) }
    }

    private func update(_ status: AgentModel.TextTurnStatus) {
        switch status {
        case .connecting, .sending:
            if live == nil { live = LiveRun(detail: status == .connecting ? "connecting" : "sending", started: Date(), steps: []) }
        case .working(let detail):
            let text = detail.trimmingCharacters(in: .whitespacesAndNewlines)
            var run = live ?? LiveRun(detail: "", started: Date(), steps: [])
            if !text.isEmpty && run.steps.last != text { run.steps.append(text) }
            run.detail = text.isEmpty ? "working" : text
            live = run
        case .idle, .interrupted:
            if let run = live {
                let seconds = Date().timeIntervalSince(run.started)
                if seconds >= 2 || !run.steps.isEmpty {
                    runs.append(Run(started: run.started, seconds: seconds, steps: run.steps, stopped: status == .interrupted))
                }
            }
            live = nil
            sendNext()
        }
    }

    var busy: Bool { live != nil }

    func send(_ text: String) {
        if busy { queued.append(QueuedMessage(text: text)) } else { model?.userTurn(text) }
    }

    func sendNow(_ id: UUID) {
        guard let i = queued.firstIndex(where: { $0.id == id }) else { return }
        let message = queued.remove(at: i)
        model?.userTurn(message.text)
    }

    func remove(_ id: UUID) { queued.removeAll { $0.id == id } }

    private func sendNext() {
        guard !queued.isEmpty, let model, model.canCompose else { return }
        model.userTurn(queued.removeFirst().text)
    }
}

/// The conversation of a paired phone, drawn from its AgentModel.
struct LiveConversation: View {
    @ObservedObject var model: AgentModel
    @ObservedObject var ledger: ConversationLedger
    let discreet: Bool
    @Binding var draft: String

    init(model: AgentModel, discreet: Bool, draft: Binding<String>) {
        self.model = model
        self.ledger = ConversationLedger.of(model)
        self.discreet = discreet
        self._draft = draft
    }

    var body: some View {
        AgentConversationView(state: state, actions: actions, draft: $draft,
                              footer: AnyView(AgentModelStatusView().environmentObject(model)))
    }

    private var state: ConversationState {
        var s = ConversationState()
        s.agentName = model.agentName
        s.phoneName = model.phone?.displayName ?? "your phone"
        s.online = model.online
        s.discreet = discreet
        s.canCompose = model.canCompose
        s.composeHint = model.speechEnabled ? "Available when the models are running" : "The agent is off on this Mac"
        s.heard = model.heard
        s.streaming = model.streamingReply
        s.live = ledger.live
        s.queued = ledger.queued
        if model.textTurnStatus == .interrupted { s.notice = "The chat disconnected before the reply arrived." }

        var items: [ConversationItem] = model.lines.map {
            ConversationItem(id: $0.id.uuidString, at: $0.at,
                             kind: .message(user: $0.user, text: $0.text, linkURL: $0.linkURL, linkLabel: $0.linkLabel))
        }
        for (i, run) in ledger.runs.enumerated() {
            items.append(ConversationItem(id: "run-\(i)", at: run.started.addingTimeInterval(run.seconds),
                                          kind: .run(seconds: run.seconds, steps: run.steps, stopped: run.stopped)))
        }
        for (id, task) in model.tasks {
            guard let card = Self.card(task, building: model.buildingApp) else { continue }
            let started = (task["started"] as? Double).map { Date(timeIntervalSince1970: $0) } ?? Date()
            items.append(ConversationItem(id: "task-\(id)", at: started, kind: .build(card)))
        }
        for job in model.missionBuilds {
            items.append(ConversationItem(id: "mission-\(job.id)", at: job.created, kind: .build(Self.card(job))))
        }
        s.items = items.sorted { $0.at < $1.at }
        return s
    }

    private var actions: ConversationActions {
        var a = ConversationActions()
        a.send = { ledger.send($0) }
        a.sendNow = { ledger.sendNow($0) }
        a.removeQueued = { ledger.remove($0) }
        a.stopBuild = { _ in model.stopBuilder() }
        a.retryBuild = { id in
            if id.hasPrefix("mission-"), let n = UInt64(id.dropFirst("mission-".count)),
               let job = model.missionBuilds.first(where: { $0.id == n }) {
                model.retryMission(job)
            } else if let title = cardTitle(id) {
                draft = "Try building \(title) again"
            }
        }
        return a
    }

    private func cardTitle(_ id: String) -> String? {
        guard id.hasPrefix("task-"), let n = Int(id.dropFirst("task-".count)), let task = model.tasks[n] else { return nil }
        return task["goal"] as? String
    }

    /// A task from the voice server: builds get the stages; phone tasks a shorter card.
    static func card(_ task: [String: Any], building: Bool) -> BuildCardState? {
        let goal = (task["goal"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard !goal.isEmpty else { return nil }
        let statusText = task["status"] as? String ?? ""
        let detail = (task["detail"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let result = (task["result"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let steps: [String] = (task["steps"] as? [[String: Any]] ?? []).compactMap { step in
            let actions = step["actions"] as? [[String: Any]] ?? []
            let said = actions.compactMap { ($0["result"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
            return said.last ?? (step["what"] as? String)
        }
        let status: BuildCardState.Status
        switch statusText {
        case "running": status = .running
        case "done": status = .done
        case "cancelled": status = .stopped
        case "failed": status = .failed
        default: status = .queued
        }
        let ms = task["ms"] as? Double ?? (task["ms"] as? Int).map(Double.init)
        return BuildCardState(
            title: goal.prefix(1).uppercased() + goal.dropFirst(),
            status: status,
            position: status == .done ? 4 : stage(detail + " " + steps.joined(separator: " ")),
            detail: status == .running ? detail : (result.isEmpty ? detail : result),
            steps: steps,
            seconds: ms.map { $0 / 1000 },
            started: (task["started"] as? Double).map { Date(timeIntervalSince1970: $0) },
            canStop: false,
            retryLabel: status == .failed || status == .stopped ? "try again" : nil)
    }

    /// A build handed over by the phone's Missions app.
    static func card(_ job: MissionBuild) -> BuildCardState {
        let status: BuildCardState.Status
        let position: Double
        switch job.stage {
        case .queued: status = .queued; position = 0
        case .building: status = .running; position = 3
        case .ready: status = .running; position = 3.5
        case .installing: status = .running; position = 3.75
        case .installed: status = .done; position = 4
        case .failed: status = .failed; position = job.artifact == nil ? 3 : 4
        }
        return BuildCardState(title: job.title, status: status, position: position,
                              detail: job.detail.isEmpty ? job.stage.label : job.detail, steps: [],
                              seconds: nil, started: job.stage == .building ? job.created : nil,
                              canStop: job.stage == .building,
                              retryLabel: job.stage == .failed ? (job.artifact == nil ? "build again" : "install again") : nil)
    }

    /// Where a build is, read from what it last said it was doing.
    static func stage(_ text: String) -> Double {
        let t = text.lowercased()
        if t.contains("install") || t.contains("phone") && t.contains("open") { return 3.6 }
        if t.contains("build") || t.contains("compil") || t.contains("cargo") { return 3 }
        if t.contains("writ") || t.contains("edit") || t.contains("code") || t.contains("creat") { return 2 }
        if t.contains("github") || t.contains("store") || t.contains("search") || t.contains("look") { return 1 }
        return 1.5
    }
}
