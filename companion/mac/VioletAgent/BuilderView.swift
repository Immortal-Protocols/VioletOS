// A builder: one build or task your agent runs, on a page of its own. Its ring (the comet while it runs), its name
// and time, every step it has taken as a pill, the one it is on, and the one thing to do next.
import SwiftUI

struct BuilderView: View {
    let builder: BuilderSummary
    let stop: () -> Void
    let retry: () -> Void
    let share: () -> Void

    private var build: BuildCardState { builder.build }
    private var running: Bool { build.status == .running || build.status == .queued }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .center, spacing: 18) {
                    AgentRing(mode: running ? .think : .idle)
                        .frame(width: 84, height: 84)
                        .opacity(running ? 1 : 0.55)
                    VStack(alignment: .leading, spacing: 6) {
                        Caps(builder.stage, color: running ? Violet.live : Violet.inkSoft)
                        Text(build.title).font(Violet.display(36)).tracking(-1).foregroundStyle(Violet.ink)
                        time
                    }
                }
                .padding(.bottom, 26)
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(build.steps.enumerated()), id: \.offset) { _, step in
                        StepPill(text: step, done: true).transition(.resolve)
                    }
                    if running {
                        StepPill(text: build.detail.isEmpty ? "Working" : build.detail, done: false).transition(.resolve)
                    }
                    if build.status == .done {
                        StepPill(text: "On your phone, with its own tile on Home", done: true)
                    }
                }
                .animation(Violet.spring, value: build)
                if (build.status == .failed || build.status == .stopped), !build.detail.isEmpty {
                    Text(build.detail).font(Violet.text(14)).foregroundStyle(Violet.inkSoft).padding(.top, 14)
                }
                HStack(spacing: 6) {
                    switch build.status {
                    case .done: Button("Share to the store", action: share).buttonStyle(Pill(kind: .dark))
                    case .failed, .stopped:
                        if let label = build.retryLabel { Button(label.prefix(1).uppercased() + label.dropFirst(), action: retry).buttonStyle(Pill(kind: .dark)) }
                    case .running, .queued:
                        if build.canStop { Button("Stop", action: stop).buttonStyle(Pill()) }
                    }
                }
                .padding(.top, 18)
            }
            .padding(.top, 64)
            .padding(.horizontal, textInset)
            .frame(maxWidth: Violet.column, alignment: .leading)
            .padding(.horizontal, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
    }

    @ViewBuilder private var time: some View {
        if running, let started = build.started {
            TimelineView(.periodic(from: .now, by: 1)) { t in
                Text(ThinkingLine.time(t.date.timeIntervalSince(started))).font(Violet.text(13).monospacedDigit()).foregroundStyle(Violet.inkFaint)
            }
        } else if let s = build.seconds {
            Text("Took " + ThinkingLine.time(s)).font(Violet.text(13).monospacedDigit()).foregroundStyle(Violet.inkFaint)
        }
    }
}
