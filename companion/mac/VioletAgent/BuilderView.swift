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
                        Text(build.title).font(Violet.display(36)).foregroundStyle(Violet.ink)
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

/// Your apps: everything your agent made or is making for your phone, as tiles; open one for its page.
struct AppsPage: View {
    let builders: [BuilderSummary]
    let open: (String) -> Void
    let missions: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Your apps").font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
                Text("What your agent made for your phone, and what it is making now. Open one to follow it, try it again or share it to the store.")
                    .font(Violet.text(14.5)).foregroundStyle(Violet.inkSoft).lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8).padding(.bottom, 24)
                if builders.isEmpty {
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Nothing yet. Ask your agent for an app, or take on a mission and earn points for it.")
                            .font(Violet.text(14)).foregroundStyle(Violet.inkSoft)
                        Button("See the missions", action: missions).buttonStyle(Pill(kind: .dark, height: 34))
                    }
                } else {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 196), spacing: 12)], alignment: .leading, spacing: 12) {
                        ForEach(builders) { b in
                            Button { open(b.id) } label: { AppCard(builder: b) }.buttonStyle(CardPress())
                        }
                    }
                }
            }
            .padding(.top, 72)
            .padding(.horizontal, textInset)
            .frame(maxWidth: Violet.column, alignment: .leading)
            .padding(.horizontal, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
    }
}

/// One app as a card: its tile, as it stands on the phone's Home, its name and where it is.
private struct AppCard: View {
    let builder: BuilderSummary
    private var build: BuildCardState { builder.build }
    private var running: Bool { build.status == .running || build.status == .queued }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top) {
                ZStack {
                    RoundedRectangle(cornerRadius: 12, style: .continuous).fill(running ? Violet.fill : Violet.key)
                    if running {
                        AgentRing(mode: .think).frame(width: 30, height: 30)
                    } else {
                        Text(String(build.title.prefix(1))).font(Violet.display(24)).foregroundStyle(Violet.onKey)
                    }
                }
                .frame(width: 48, height: 48)
                Spacer()
                BuilderGlyph(status: build.status)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(build.title).font(Violet.text(15)).foregroundStyle(Violet.ink).lineLimit(1)
                Text(running ? builder.stage : builder.line).font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft).lineLimit(1)
            }
            if running { BuildProgress(position: build.position) }
        }
        .padding(16)
        .frame(maxWidth: .infinity, minHeight: 150, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).fill(Violet.raised))
        .contentShape(RoundedRectangle(cornerRadius: Violet.card, style: .continuous))
    }
}

/// A card that is a key: 0.98 when pressed, a touch lighter under the pointer.
struct CardPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { PressBody(configuration: configuration) }
    private struct PressBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .overlay(RoundedRectangle(cornerRadius: Violet.card, style: .continuous).strokeBorder(Violet.line.opacity(hover ? 2 : 0), lineWidth: 1))
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .animation(Violet.hover, value: hover)
                .onHover { hover = $0 }
        }
    }
}
