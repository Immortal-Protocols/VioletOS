// The shell: a sidebar of glass at the left and the place it opens at the right. The sidebar holds New chat (the
// way home), the chats, the builders (the builds and tasks your agent runs: running ones first, each with its ring),
// and your phone at the foot. The selection slides from row to row; the sidebar slides away and back.
import AppKit
import SwiftUI

/// What the sidebar shows of the phone.
struct SidebarPhone {
    var name: String
    var online: Bool
    var state: String
    var working: Bool
}

struct AgentShell<PhoneDetails: View>: View {
    let state: ConversationState
    let actions: ConversationActions
    @ObservedObject var chats: ChatStore
    @Binding var draft: String
    let phone: SidebarPhone?
    let pair: () -> Void
    var start: AgentPlace = .current
    @ViewBuilder var phoneDetails: PhoneDetails

    @State private var place = AgentPlace.current
    @AppStorage("sidebar") private var sidebar = true
    @AppStorage("appearance") private var appearance: Appearance = .system

    /// the current chat: what was said since the last New chat
    private var current: ConversationState {
        var s = state
        s.items = state.items.filter { $0.at >= chats.since }
        return s
    }

    private var builders: [BuilderSummary] { BuilderSummary.from(state.items) }

    var body: some View {
        HStack(spacing: 0) {
            if sidebar {
                Sidebar(chats: chats.chats, hasCurrent: !current.items.isEmpty, builders: builders, place: $place,
                        phone: phone, appearance: $appearance, newChat: newChat, hide: toggle, pair: pair,
                        delete: { id in withAnimation(Violet.spring) { chats.delete(id); if place == .chat(id) { place = .current } } },
                        phoneDetails: { phoneDetails })
                    .transition(.move(edge: .leading).combined(with: .opacity))
            }
            ZStack(alignment: .topLeading) {
                content
                    .id(place)
                    .transition(.resolve)
                if !sidebar {
                    HStack(spacing: 6) {
                        Button(action: toggle) { Image(systemName: "sidebar.left") }.help("Show the sidebar")
                        Button(action: newChat) { Image(systemName: "square.and.pencil") }.help("New chat")
                    }
                    .buttonStyle(RoundKey(dark: false, size: 30))
                    .padding(.leading, 82)
                    .padding(.top, 9)
                    .transition(.opacity)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .animation(Violet.spring, value: place)
        }
        .background(Violet.ground)
        .preferredColorScheme(appearance.scheme)
        .onAppear { place = start }
        .onChange(of: builders.map(\.id)) { _, ids in
            if case .builder(let id) = place, !ids.contains(id) { place = .current }
        }
    }

    @ViewBuilder private var content: some View {
        switch place {
        case .current:
            AgentScreen(state: current, actions: actions, draft: $draft, newChat: newChat)
        case .chat(let id):
            if let record = chats.chats.first(where: { $0.id == id }) {
                AgentScreen(state: record.state, actions: ConversationActions(), draft: .constant(""), newChat: newChat)
            }
        case .builder(let id):
            if let b = builders.first(where: { $0.id == id }) {
                BuilderView(builder: b,
                            stop: { actions.stopBuild(id) },
                            retry: { actions.retryBuild(id) },
                            share: { draft = "Share \(b.build.title) to the store"; place = .current })
            }
        }
    }

    private func toggle() { withAnimation(Violet.glide) { sidebar.toggle() } }

    private func newChat() {
        withAnimation(Violet.glide) {
            if !current.items.isEmpty { chats.newChat(from: current.items) }
            draft = ""
            place = .current
        }
    }
}

struct Sidebar<PhoneDetails: View>: View {
    let chats: [ChatRecord]
    let hasCurrent: Bool
    let builders: [BuilderSummary]
    @Binding var place: AgentPlace
    let phone: SidebarPhone?
    @Binding var appearance: Appearance
    let newChat: () -> Void
    let hide: () -> Void
    let pair: () -> Void
    let delete: (UUID) -> Void
    @ViewBuilder var phoneDetails: () -> PhoneDetails

    @Namespace private var selection
    @State private var phoneOpen = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Spacer()
                Button(action: hide) { Image(systemName: "sidebar.left") }
                    .buttonStyle(RoundKey(dark: false, size: 28))
                    .help("Hide the sidebar")
            }
            .frame(height: 34)
            .padding(.top, 6)
            .padding(.bottom, 10)
            row(selected: false, action: newChat) {
                Image(systemName: "square.and.pencil").font(.system(size: 13)).frame(width: 18)
                Text("New chat")
            }
            .padding(.bottom, 14)
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    section("Chats")
                    if hasCurrent || chats.isEmpty {
                        row(selected: place == .current, action: { place = .current }) {
                            Text(hasCurrent ? "This chat" : "No chats yet").foregroundStyle(hasCurrent ? Violet.ink : Violet.inkFaint)
                        }
                    }
                    ForEach(chats) { chat in
                        row(selected: place == .chat(chat.id), action: { place = .chat(chat.id) }) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(chat.title).lineLimit(1)
                                Text(chat.ended.formatted(.relative(presentation: .named)))
                                    .font(Violet.text(11.5)).foregroundStyle(Violet.inkFaint)
                            }
                        }
                        .contextMenu { Button("Delete chat", role: .destructive) { delete(chat.id) } }
                    }
                    section("Builders").padding(.top, 18)
                    if builders.isEmpty {
                        Text("Builds and tasks your agent runs stand here.")
                            .font(Violet.text(12)).foregroundStyle(Violet.inkFaint)
                            .padding(.horizontal, 12).padding(.vertical, 6)
                    }
                    ForEach(builders) { b in
                        row(selected: place == .builder(b.id), action: { place = .builder(b.id) }) {
                            BuilderGlyph(status: b.build.status).frame(width: 18, height: 18)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(b.build.title).lineLimit(1)
                                Text(b.stage).font(Violet.text(11.5)).lineLimit(1)
                                    .foregroundStyle(b.build.status == .running ? Violet.inkSoft : Violet.inkFaint)
                            }
                        }
                    }
                }
                .animation(Violet.spring, value: place)
            }
            .scrollIndicators(.never)
            Spacer(minLength: 8)
            HStack(spacing: 6) {
                if let phone {
                    Button { phoneOpen.toggle() } label: {
                        HStack(spacing: 8) {
                            Circle().fill(phone.working ? Violet.live : (phone.online ? Violet.ink : Violet.inkFaint)).frame(width: 6, height: 6)
                            Text(phone.name).foregroundStyle(Violet.ink).lineLimit(1)
                            Text(phone.state).foregroundStyle(Violet.inkSoft).lineLimit(1)
                        }
                        .font(Violet.text(13))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 12)
                        .frame(height: 34)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(MenuRow())
                    .popover(isPresented: $phoneOpen, arrowEdge: .top) { phoneDetails() }
                } else {
                    Button("Pair your phone", action: pair).buttonStyle(Pill(kind: .dark))
                    Spacer()
                }
                AppearanceKey(appearance: $appearance)
            }
        }
        .padding(.horizontal, 10)
        .padding(.bottom, 10)
        .frame(width: 256)
        .background(panel)
        .padding(8)
    }

    @ViewBuilder private var panel: some View {
        let shape = RoundedRectangle(cornerRadius: 22, style: .continuous)
        if #available(macOS 26.0, *) {
            shape.fill(Violet.raised.opacity(0.35)).glassEffect(.regular, in: shape)
        } else {
            shape.fill(.regularMaterial)
        }
    }

    private func section(_ title: String) -> some View {
        Caps(title).padding(.horizontal, 12).padding(.bottom, 4)
    }

    /// A row; the selected one carries the highlight, which slides from row to row.
    private func row<Label: View>(selected: Bool, action: @escaping () -> Void, @ViewBuilder label: () -> Label) -> some View {
        Button {
            withAnimation(Violet.spring) { action() }
        } label: {
            HStack(spacing: 10) { label() }
                .font(Violet.text(13.5))
                .foregroundStyle(Violet.ink)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background {
                    if selected {
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Violet.fill)
                            .matchedGeometryEffect(id: "selection", in: selection)
                    }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(SidebarRow())
    }
}

/// Hover: a faint fill fades in; press: to 0.98.
private struct SidebarRow: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { RowBody(configuration: configuration) }
    private struct RowBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(hover ? Violet.fill.opacity(0.6) : .clear))
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .animation(Violet.hover, value: hover)
                .onHover { hover = $0 }
        }
    }
}

/// A builder's state: its ring with the comet while it runs, a check when done, a mark when it needs you.
struct BuilderGlyph: View {
    let status: BuildCardState.Status
    var body: some View {
        switch status {
        case .running, .queued: AgentRing(mode: .think)
        case .done: Image(systemName: "checkmark").font(.system(size: 10, weight: .semibold)).foregroundStyle(Violet.inkSoft)
        case .failed: Circle().fill(Violet.live).frame(width: 7, height: 7)
        case .stopped: Image(systemName: "pause").font(.system(size: 9, weight: .semibold)).foregroundStyle(Violet.inkFaint)
        }
    }
}
