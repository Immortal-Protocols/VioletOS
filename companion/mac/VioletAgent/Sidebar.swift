// The shell: a sidebar flush against the window's left edge, and at the right a bar on top (Agent and Violet phone,
// the ring's place, light or dark) over the place that is open. The sidebar holds New chat (the way home), the
// chats, and the builders: the apps your agent is making or has made, each with a page of its own.
import AppKit
import SwiftUI

/// What the window shows of the phone, for the Violet phone tab.
struct SidebarPhone {
    var name: String
    var online: Bool
    var state: String
    var working: Bool
}

enum ShellTab: String, CaseIterable, Identifiable {
    case agent = "Agent", phone = "Violet phone"
    var id: String { rawValue }
}

/// Where the agent's ring stands in a conversation; three ways to compare.
enum RingPlace: String, CaseIterable, Identifiable {
    case beside, above, named
    var id: String { rawValue }
    var name: String {
        switch self {
        case .beside: return "Beside the reply, on the left"
        case .above: return "Above the reply"
        case .named: return "Above, with the agent’s name"
        }
    }
    var short: String { self == .beside ? "Beside" : self == .above ? "Above" : "With name" }
}

struct AgentShell<PhonePage: View>: View {
    let state: ConversationState
    let actions: ConversationActions
    @ObservedObject var chats: ChatStore
    @Binding var draft: String
    let phone: SidebarPhone?
    let pair: () -> Void
    var start: AgentPlace = .current
    var startTab: ShellTab = .agent
    @ViewBuilder var phonePage: PhonePage

    @State private var place = AgentPlace.current
    @State private var tab = ShellTab.agent
    @AppStorage("sidebar") private var sidebar = true
    @AppStorage("appearance") private var appearance: Appearance = .system
    @AppStorage("ringPlace") private var ringPlace: RingPlace = .beside
    @AppStorage("look") private var look: Look = .studio
    @AppStorage("keyTone") private var keyTone: KeyTone = .black
    @AppStorage("theme") private var theme: Theme = .aluminium
    @AppStorage("texture") private var texture: Texture = .none
    @State private var settings = false
    @State private var phonePanel = false
    /// the phone beside the conversation; the Violet phone tab already shows the phone itself, so not there
    private var panelShown: Bool { phonePanel && tab == .agent }
    @ObservedObject private var emulator = Emulator.shared
    @ObservedObject private var updater = AppUpdater.shared

    /// the build running now, if any
    private var runningBuild: BuilderSummary? { builders.first { $0.build.status == .running || $0.build.status == .queued } }

    private func showPhone() {
        withAnimation(Violet.glide) { phonePanel = true }
        if !emulator.on && Snapshot.directory == nil { emulator.start() }
    }

    /// the current chat: what was said since the last New chat
    private var current: ConversationState {
        var s = state
        s.items = state.items.filter { $0.at >= chats.since }
        s.mission = chats.mission.flatMap(Mission.named)
        return s
    }

    private var builders: [BuilderSummary] { BuilderSummary.from(state.items) }

    var body: some View {
        HStack(spacing: 0) {
            shell
        }
        // the look and the key colour are read as the views draw: a change redraws everything
        // the texture lies over the window at a few percent, so the grounds read as surfaces
        .overlay { TextureLayer() }
        .id("\(look.rawValue)-\(keyTone.rawValue)-\(theme.rawValue)-\(texture.rawValue)")
        .background(Violet.ground)
        .background(WindowChrome())
        .preferredColorScheme(appearance.scheme)
        .environment(\.ringPlace, ringPlace)
        .environment(\.showPhone, showPhone)
        // when your agent starts building, the phone opens on the right to watch it arrive
        .onChange(of: runningBuild?.id) { _, id in if id != nil { showPhone() } }
        .onAppear {
            place = start
            tab = startTab
            if CommandLine.arguments.contains("--emulator") { phonePanel = true }
        }
        .onChange(of: builders.map(\.id)) { _, ids in
            if case .builder(let id) = place, !ids.contains(id) { place = .current }
        }
        .sheet(isPresented: $settings) {
            SettingsSheet(look: $look, keyTone: $keyTone, appearance: $appearance, ringPlace: $ringPlace, theme: $theme, texture: $texture, updater: updater, openUpdate: {
                settings = false
                updater.beginInstallFromSidebar()
            }) { settings = false }
                .preferredColorScheme(appearance.scheme)
        }
        .sheet(isPresented: $updater.showUpdateSheet) {
            UpdateSheet(updater: updater)
                .preferredColorScheme(appearance.scheme)
        }
    }

    @ViewBuilder private var shell: some View {
            if sidebar {
                Sidebar(chats: chats.chats, hasCurrent: !current.items.isEmpty,
                        currentTitle: current.mission?.name ?? ChatStore.title(of: current.items) ?? "This chat",
                        currentMission: current.mission, builders: builders, place: $place,
                        newChat: newChat, hide: toggle, rename: { chats.rename($0, to: $1) },
                        delete: { id in withAnimation(Violet.spring) { chats.delete(id); if place == .chat(id) { place = .current } } },
                        open: { tab = .agent },
                        account: AccountLine(signedIn: state.chatGPT, fix: actions.fix, name: actions.accountName,
                                             signIn: actions.signIn, signOut: actions.signOut),
                        settings: { settings = true }, appearance: $appearance, updater: updater)
                    .transition(.move(edge: .leading))
            }
            ZStack(alignment: .top) {
                Group {
                    switch tab {
                    case .agent: content.id(place)
                    case .phone: phoneTab
                    }
                }
                .transition(.opacity)
                topBar
            }
            // the conversation gives way when the phone opens beside it: the panel takes the window's right edge and
            // the conversation the room left, so nothing is ever pushed off the window
            .padding(.trailing, panelShown ? 340 : 0)
            // the room the panel leaves (or takes) changes on the panel's own glide, also when a tab hides it
            .animation(Violet.glide, value: panelShown)
            .frame(minWidth: 0, maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
            .overlay(alignment: .trailing) {
                // on Violet phone the phone is the page itself, so the panel slides away; back on Agent it slides in
                ZStack {
                    if panelShown {
                        PhonePanel(emulator: emulator, building: runningBuild, close: { withAnimation(Violet.glide) { phonePanel = false } })
                            .transition(.move(edge: .trailing).combined(with: .opacity))
                    }
                }
                .animation(Violet.glide, value: panelShown)
            }
            .animation(.easeOut(duration: 0.18), value: place)
            .animation(.easeOut(duration: 0.18), value: tab)
    }

    // MARK: the bar on top

    private var topBar: some View {
        // the tabs in the true middle, the keys laid over the sides (so unequal sides never push them off centre)
        ZStack {
            Tabs(selection: $tab)
            topKeys
        }
        .padding(.horizontal, 12)
        .frame(height: 52)
        // what scrolls up goes softly under the bar instead of running into it
        .background(alignment: .top) {
            ZStack {
                if Look.current != .studio { Rectangle().fill(.ultraThinMaterial) }
                LinearGradient(colors: [Violet.ground, Violet.ground.opacity(0.4)], startPoint: .top, endPoint: .bottom)
            }
            .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.45),
                                         .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
            .frame(height: 62)
            .allowsHitTesting(false)
        }
        .animation(Violet.spring, value: sidebar)
    }

    private var topKeys: some View {
        HStack(spacing: 8) {
            if !sidebar {
                HStack(spacing: 6) {
                    Button(action: toggle) { Image(systemName: "sidebar.left") }.help("Show the sidebar  ⌃⌘S")
                        .keyboardShortcut("s", modifiers: [.command, .control])
                    Button(action: newChat) { Image(systemName: "square.and.pencil") }.help("New chat  ⌘N")
                }
                .buttonStyle(RoundKey(dark: false, size: 30))
                .padding(.leading, 88)
                .transition(.opacity)
            }
            Spacer(minLength: 8)
            Button { if phonePanel { withAnimation(Violet.glide) { phonePanel = false } } else { showPhone() } } label: {
                Image(systemName: "iphone")
            }
            .buttonStyle(RoundKey(dark: false, size: 30))
            .help(phonePanel ? "Hide the phone  ⌘3" : "Show the phone  ⌘3")
            .keyboardShortcut("3", modifiers: .command)
            .opacity(phonePanel ? 0 : 1)
            Button { settings = true } label: { Image(systemName: "gearshape") }
                .buttonStyle(RoundKey(dark: false, size: 30))
                .help("Settings  ⌘,")
                .keyboardShortcut(",", modifiers: .command)
        }
    }

    // MARK: places

    @ViewBuilder private var content: some View {
        switch place {
        case .current:
            AgentScreen(state: current, actions: actions, draft: $draft, newChat: newChat, takeOn: takeOn)
                // a new chat is a new page: it appears, nothing slides across
                .id(chats.since)
                .transition(.opacity)
        case .chat(let id):
            if let record = chats.chats.first(where: { $0.id == id }) {
                if actions.resume != nil {
                    // an earlier chat you can write in: your message takes it up again, where it left off
                    AgentScreen(state: writable(record), actions: takingUp(record), draft: $draft, newChat: newChat)
                } else {
                    AgentScreen(state: record.state, actions: ConversationActions(), draft: .constant(""), newChat: newChat)
                }
            }
        case .missions:
            MissionsPage(takeOn: takeOn)
        case .apps:
            AppsPage(builders: builders, open: { place = .builder($0) }, missions: { place = .missions })
        case .builder(let id):
            if let b = builders.first(where: { $0.id == id }) {
                BuilderView(builder: b,
                            stop: { actions.stopBuild(id) },
                            retry: { actions.retryBuild(id) },
                            share: { draft = "Share \(b.build.title) to the store"; place = .current })
            }
        }
    }

    /// Violet phone: the phone itself, live on the left (the emulator on this Mac); on the right how it is connected,
    /// what your agent put on it, and what keeps it safe.
    private var phoneTab: some View {
        ScrollView {
            if phone == nil || emulatorOnly {
                // no phone in your hand yet: the code and the two keys to press first; the emulator is the other way
                // (connected, when it is the one paired)
                PairingGuide(host: AppDelegate.shared, emulator: emulator, preview: PreviewScreen.requested != nil, showPhone: showPhone,
                             askAgent: { prompt in newChat(); actions.send(prompt) }, emulatorPaired: emulatorOnly)
                    .padding(.top, 110)
                    .padding(.bottom, 60)
                    .padding(.horizontal, 40)
            } else {
                pairedPhone
            }
        }
        .scrollIndicators(.never)
        .background(Violet.ground)
    }

    /// the phone paired is the emulator on this Mac, not a phone in your hand
    private var emulatorOnly: Bool { phone?.name.localizedCaseInsensitiveContains("emulator") == true }

    private var pairedPhone: some View {
            HStack(alignment: .top, spacing: 48) {
                EmulatorScreen(emulator: emulator)
                    .frame(width: 290, height: 620)
                VStack(alignment: .leading, spacing: 0) {
                    Text(phone?.name ?? "Violet phone").font(Violet.display(34)).tracking(-0.34).foregroundStyle(Violet.ink)
                    HStack(spacing: 8) {
                        Circle().fill(phone?.online == true || emulator.state == .running ? Violet.ink : Violet.inkFaint).frame(width: 7, height: 7)
                        Text(statusLine).font(Violet.text(14)).foregroundStyle(Violet.inkSoft)
                    }
                    .padding(.top, 8)
                    Text("Your phone, with your agent on it. Try what it builds here on the emulator, then on the phone in your hand.")
                        .font(Violet.text(14.5)).foregroundStyle(Violet.inkSoft).lineSpacing(3)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 14)
                    HStack(spacing: 6) {
                        if phone == nil { Button("Pair your phone", action: pair).buttonStyle(Pill(kind: .dark, height: 34)) }
                        if emulator.on {
                            Button("Turn the emulator off") { emulator.stop() }.buttonStyle(Pill(height: 34))
                        } else {
                            Button("Start the emulator") { emulator.start() }.buttonStyle(Pill(kind: phone == nil ? .plain : .dark, height: 34))
                        }
                    }
                    .padding(.top, 18)
                    section("On it") {
                        let made = builders.filter { $0.build.status == .done }
                        if made.isEmpty {
                            Text("Nothing your agent made yet. Ask for an app, or take on a mission.").font(Violet.text(13.5)).foregroundStyle(Violet.inkSoft)
                        } else {
                            LazyVGrid(columns: [GridItem(.adaptive(minimum: 64), spacing: 14, alignment: .leading)], alignment: .leading, spacing: 14) {
                                ForEach(made) { b in
                                    Button { place = .builder(b.id); tab = .agent } label: {
                                        VStack(spacing: 6) {
                                            Text(String(b.build.title.prefix(1))).font(Violet.display(24)).foregroundStyle(Violet.onChosenTile)
                                                .frame(width: 52, height: 52)
                                                .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(Violet.chosenTile))
                                            Text(b.build.title).font(Violet.text(11.5)).foregroundStyle(Violet.inkSoft).lineLimit(1)
                                        }
                                        .frame(width: 64)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                    }
                    section("Connection") { phonePage }
                    section("Shield") {
                        Text("Rules on the phone say what each app may touch; a model on this Mac watches what apps do and tells you when something is off.")
                            .font(Violet.text(13.5)).foregroundStyle(Violet.inkSoft).lineSpacing(2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: 440, alignment: .leading)
            }
            .padding(.top, 84)
            .padding(.bottom, 40)
            .padding(.horizontal, 40)
            .frame(maxWidth: .infinity)
    }

    private var statusLine: String {
        if let phone { return phone.online ? "Connected · \(phone.state)" : "Not connected" }
        switch emulator.state {
        case .running: return "Not paired · the emulator is running"
        case .starting: return "Not paired · the emulator is starting"
        default: return "Not paired yet"
        }
    }

    private func section<C: View>(_ title: String, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title).font(Violet.text(12).weight(.medium)).foregroundStyle(Violet.inkSoft)
            content()
        }
        .padding(.top, 30)
    }

    private func toggle() { withAnimation(Violet.glide) { sidebar.toggle() } }

    /// A mission taken on: a chat of its own starts with it, and the agent is told what it is.
    private func takeOn(_ m: Mission) {
        withAnimation(.easeOut(duration: 0.18)) {
            if !current.items.isEmpty { chats.newChat(from: current.items); actions.newChat() }
            chats.takeOn(m.id)
            draft = ""
            place = .current
            tab = .agent
        }
        actions.send(m.brief)
        // an app mission is built at once where a phone can build it (your phone, or the emulator paired)
        if m.kind == .apps, !m.openEnded, let build = actions.build {
            build(m.appTitle, m.text + " " + m.more)
            showPhone()
        }
    }

    private func writable(_ record: ChatRecord) -> ConversationState {
        var s = record.state
        s.readOnly = false
        s.canCompose = true
        s.chatGPT = current.chatGPT
        return s
    }

    /// The actions of an earlier chat: whatever you send first makes it the current chat again, then is sent.
    private func takingUp(_ record: ChatRecord) -> ConversationActions {
        var a = actions
        let resume = { [actions] in
            if !current.items.isEmpty { chats.newChat(from: current.items); actions.newChat() }
            if let r = chats.reopen(record.id) { actions.resume?(r.lines) }
            place = .current
        }
        a.send = { text in resume(); actions.send(text) }
        a.queue = { text in resume(); actions.send(text) }
        return a
    }

    private func newChat() {
        withAnimation(.easeOut(duration: 0.18)) {
            if !current.items.isEmpty { chats.newChat(from: current.items) }
            actions.newChat()
            draft = ""
            place = .current
            tab = .agent
        }
    }
}

/// Agent | Violet phone: a capsule with the chosen one lifted out of it; the lift slides across.
struct Tabs: View {
    @Binding var selection: ShellTab
    @State private var over: ShellTab?

    var body: some View {
        HStack(spacing: 2) {
            ForEach(ShellTab.allCases) { t in
                Button {
                    selection = t
                } label: {
                    Text(t.rawValue)
                        .font(Violet.text(13))
                        .foregroundStyle(selection == t ? Violet.ink : Violet.inkSoft)
                        .padding(.horizontal, 14)
                        .frame(height: 28)
                        .background {
                            if selection == t {
                                Violet.pill.fill(Violet.chosen)
                                    .shadow(color: .black.opacity(Look.current == .liquid ? 0.06 : 0), radius: 2, y: 1)
                            }
                        }
                        .contentShape(Violet.pill)
                }
                .buttonStyle(.plain)
                .keyboardShortcut(t == .agent ? "1" : "2", modifiers: .command)
            }
        }
        .padding(3)
        // solid: the ground under the fill, so the conversation scrolling beneath never shows through
        .background(Violet.pill.fill(Violet.ground).overlay(Violet.pill.fill(Violet.fill)))
    }
}

struct Sidebar: View {
    let chats: [ChatRecord]
    let hasCurrent: Bool
    let currentTitle: String
    var currentMission: Mission? = nil
    let builders: [BuilderSummary]
    @Binding var place: AgentPlace
    let newChat: () -> Void
    let hide: () -> Void
    let rename: (UUID, String) -> Void
    let delete: (UUID) -> Void
    let open: () -> Void
    var account: AccountLine = AccountLine()
    var settings: () -> Void = {}
    @Binding var appearance: Appearance
    @ObservedObject var updater: AppUpdater = .shared
    @State private var renaming: ChatRecord?
    @State private var overNew = false
    @State private var newTitle = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // the window's own buttons sit at the left of this row
            HStack {
                Spacer()
                Button(action: hide) { Image(systemName: "sidebar.left") }
                    .buttonStyle(RoundKey(dark: false, size: 28))
                    .help("Hide the sidebar  ⌃⌘S")
                    .keyboardShortcut("s", modifiers: [.command, .control])
            }
            .frame(height: 52)
            row(selected: place == .current && !hasCurrent, action: newChat) {
                Image(systemName: "square.and.pencil").font(.system(size: 13)).frame(width: 16)
                Text("New chat")
                Spacer()
                Shortcut("⌘N").opacity(overNew ? 1 : 0)
            }
            .onHover { over in withAnimation(Violet.hover) { overNew = over } }
            .keyboardShortcut("n", modifiers: .command)
            row(selected: place == .missions, action: { place = .missions }) {
                Image(systemName: "flag").font(.system(size: 12.5)).frame(width: 16)
                Text("Missions")
            }
            row(selected: place == .apps, action: { place = .apps }) {
                Image(systemName: "square.grid.2x2").font(.system(size: 12.5)).frame(width: 16)
                Text("Your apps")
                Spacer(minLength: 4)
                if !builders.isEmpty {
                    Text("\(builders.count)").font(Violet.text(12).monospacedDigit()).foregroundStyle(Violet.inkFaint)
                }
            }
            // what is being made now, or needs you, stands under it; the rest is on its page
            ForEach(builders.filter { $0.build.status != .done && $0.build.status != .stopped }) { b in
                row(selected: place == .builder(b.id), action: { place = .builder(b.id) }) {
                    VStack(alignment: .leading, spacing: 5) {
                        HStack(spacing: 6) {
                            Text(b.build.title).lineLimit(1)
                            Spacer(minLength: 6)
                            BuilderGlyph(status: b.build.status)
                        }
                        if b.build.status == .running || b.build.status == .queued {
                            BuildProgress(position: b.build.position)
                            Text(b.stage).font(Violet.text(11.5)).lineLimit(1).foregroundStyle(Violet.inkFaint)
                        }
                    }
                    .padding(.leading, 26)
                }
                .help("Open it to follow it, stop it or try again.")
                .transition(.opacity)
            }
            Spacer().frame(height: 16)
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Chats").font(Violet.text(12).weight(.medium)).foregroundStyle(Violet.inkSoft)
                        .padding(.horizontal, 12).padding(.bottom, 4)
                    if hasCurrent {
                        row(selected: place == .current, action: { place = .current }) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(currentTitle).lineLimit(1)
                                Text(currentMission == nil ? "Now" : "Mission · now").font(Violet.text(11.5)).foregroundStyle(Violet.inkFaint)
                            }
                            Spacer(minLength: 0)
                            if currentMission != nil { Image(systemName: "flag").font(.system(size: 10.5)).foregroundStyle(Violet.inkSoft) }
                        }
                    }
                    ForEach(chats) { chat in
                        row(selected: place == .chat(chat.id), action: { place = .chat(chat.id) }) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(chat.title).lineLimit(1)
                                Text((chat.mission != nil ? "Mission · " : "") + chat.ended.formatted(.relative(presentation: .named)))
                                    .font(Violet.text(11.5)).foregroundStyle(Violet.inkFaint)
                            }
                            Spacer(minLength: 0)
                            if chat.mission != nil { Image(systemName: "flag").font(.system(size: 10.5)).foregroundStyle(Violet.inkSoft) }
                        }
                        .contextMenu {
                            Button("Rename…") { newTitle = chat.title; renaming = chat }
                            Button("Delete chat", role: .destructive) { delete(chat.id) }
                        }
                    }
                    if !hasCurrent && chats.isEmpty {
                        Text("Your chats with the agent stand here.").font(Violet.text(12)).foregroundStyle(Violet.inkFaint)
                            .padding(.horizontal, 12).padding(.vertical, 4)
                    }
                }
            }
            .scrollIndicators(.never)
            // small update item above the foot, only when a newer compatible build is available
            SidebarUpdateItem(updater: updater)
            // you, and light or dark, at the foot
            SidebarFoot(account: account, settings: settings, appearance: $appearance)
        }
        .padding(.horizontal, 10)
        .frame(width: 248)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Violet.side)
        .overlay(alignment: .trailing) { Rectangle().fill(Violet.line).frame(width: 1) }
        .alert("Rename chat", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Name", text: $newTitle)
            Button("Rename") { if let c = renaming { rename(c.id, newTitle) }; renaming = nil }
            Button("Cancel", role: .cancel) { renaming = nil }
        }
    }

    /// A row; the chosen one carries a fill that slides from row to row.
    private func row<Label: View>(selected: Bool, action: @escaping () -> Void, @ViewBuilder label: () -> Label) -> some View {
        Button {
            // the place changes at once: the fill turns on where you clicked, nothing slides
            action(); open()
        } label: {
            HStack(spacing: 10) { label() }
                // moves as one when rows above it come or go
                .geometryGroup()
                .font(Violet.text(13.5))
                .foregroundStyle(Violet.ink)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background {
                    if selected {
                        RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Violet.fillSelected)
                    }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(SidebarRow())
    }
}

/// A list row: nothing at rest, a fill under the pointer, 0.98 when pressed.
private struct SidebarRow: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { RowBody(configuration: configuration) }
    private struct RowBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                // the hover's animation on the tint alone, never on the row's words
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(hover ? (Look.current == .studio ? Violet.hoverTint : Violet.fill) : .clear)
                    .animation(Violet.hover, value: hover))
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .onHover { hover = $0 }
        }
    }
}

/// A row that is a key: a fill at rest, a stronger one under the pointer.
struct FilledRow: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { RowBody(configuration: configuration) }
    private struct RowBody: View {
        let configuration: Configuration
        @State private var hover = false
        var body: some View {
            configuration.label
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(hover ? Violet.fillHover : Violet.fill)
                    .animation(Violet.hover, value: hover))
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .animation(Violet.press, value: configuration.isPressed)
                .onHover { hover = $0 }
        }
    }
}

/// How far a build has come, from what you said to on your phone: a thin bar that fills as it goes.
struct BuildProgress: View {
    let position: Double
    var body: some View {
        GeometryReader { g in
            Capsule().fill(Violet.fill).overlay(alignment: .leading) {
                Capsule().fill(Violet.live).frame(width: max(4, g.size.width * min(max(position, 0.3), 4.6) / 4.6))
            }
        }
        .frame(height: 3)
        .animation(Violet.glide, value: position)
    }
}

/// A builder's state: the ring's comet while it runs, a check when done, a dot when it needs you.
struct BuilderGlyph: View {
    let status: BuildCardState.Status
    var body: some View {
        switch status {
        case .running, .queued: AgentRing(mode: .build).frame(width: 20, height: 20)
        case .done: Image(systemName: "checkmark").font(.system(size: 10, weight: .semibold)).foregroundStyle(Violet.inkSoft).frame(width: 20)
        case .failed:
            Text("Needs you").font(Violet.text(11))
                .foregroundStyle(Look.current == .studio ? Violet.ink : Violet.onLive)
                .padding(.horizontal, 7).frame(height: 18)
                .background(Violet.pill.fill(Look.current == .studio ? Violet.chosenTile : Violet.live))
        case .stopped: Image(systemName: "pause").font(.system(size: 9, weight: .semibold)).foregroundStyle(Violet.inkFaint).frame(width: 20)
        }
    }
}

private struct RingPlaceKey: EnvironmentKey { static let defaultValue = RingPlace.beside }
extension EnvironmentValues {
    var ringPlace: RingPlace {
        get { self[RingPlaceKey.self] }
        set { self[RingPlaceKey.self] = newValue }
    }
}

/// Violet's settings: the look, the talk key's colour, light or dark, and where the ring stands.
struct SettingsSheet: View {
    @Binding var look: Look
    @Binding var keyTone: KeyTone
    @Binding var appearance: Appearance
    @Binding var ringPlace: RingPlace
    @Binding var theme: Theme
    @Binding var texture: Texture
    @ObservedObject var updater: AppUpdater = .shared
    var openUpdate: () -> Void = {}
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            Text("Settings").font(Violet.display(26)).foregroundStyle(Violet.ink)
            choice("Ground", "The colour of the window: aluminium, or one taken from a photograph. The last four came from dark photographs and are at their best in the dark.") {
                HStack(spacing: 8) {
                    ForEach(Theme.allCases) { th in
                        Button { theme = th } label: {
                            VStack(spacing: 5) {
                                Circle().fill(th.swatch).frame(width: 30, height: 30)
                                    .overlay(Circle().strokeBorder(theme == th ? Violet.ink : Violet.line, lineWidth: theme == th ? 2 : 1))
                                Text(th.name).font(Violet.text(11.5)).foregroundStyle(theme == th ? Violet.ink : Violet.inkSoft)
                            }
                        }
                        .buttonStyle(PressScale())
                    }
                }
            }
            choice("Texture", "A fine grain or a felt-like pile over the ground, as in the photographs.") {
                Picker("", selection: $texture) { ForEach(Texture.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented).labelsHidden()
            }
            choice("Look", "Liquid glass is rounded and lets the window show through; Violet is the brand’s: tight corners, solid surfaces, hairlines.") {
                Picker("", selection: $look) { ForEach(Look.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented).labelsHidden()
            }
            choice("Talk key", "The colour of the voice chat key, and of what is live.") {
                Picker("", selection: $keyTone) { ForEach(KeyTone.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented).labelsHidden()
            }
            choice("Appearance", nil) {
                Picker("", selection: $appearance) { ForEach(Appearance.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented).labelsHidden()
            }
            choice("The ring", "Where the agent’s ring stands beside its latest reply.") {
                Picker("", selection: $ringPlace) { ForEach(RingPlace.allCases) { Text($0.short).tag($0) } }.pickerStyle(.segmented).labelsHidden()
            }
            UpdateSettingsSection(updater: updater, onOpenUpdate: openUpdate)
            HStack { Spacer(); Button("Done", action: close).buttonStyle(Pill(kind: .dark)).keyboardShortcut(.defaultAction) }
        }
        .padding(26)
        .frame(width: 500)
        .background(Violet.ground)
    }

    private func choice<C: View>(_ title: String, _ line: String?, @ViewBuilder _ control: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(Violet.text(14).weight(.medium)).foregroundStyle(Violet.ink)
            if let line { Text(line).font(Violet.text(12.5)).foregroundStyle(Violet.inkSoft).fixedSize(horizontal: false, vertical: true) }
            control()
        }
    }
}

/// A keyboard shortcut, shown quietly beside what it does.
struct Shortcut: View {
    let keys: String
    init(_ keys: String) { self.keys = keys }
    var body: some View {
        Text(keys).font(.system(size: 11.5)).foregroundStyle(Violet.inkFaint).monospacedDigit()
    }
}


/// Who you are here, for the sidebar's foot: ChatGPT signed in or not, and what would fix it.
struct AccountLine {
    var signedIn: Bool?
    var fix: (label: String, run: () -> Void)?
    /// the ChatGPT account, when signed in
    var name: String? = nil
    var signIn: (() -> Void)? = nil
    var signOut: (() -> Void)? = nil
}

/// The sidebar's foot: you (your ChatGPT account and the settings) and light, dark or as the Mac is.
private struct SidebarFoot: View {
    let account: AccountLine
    let settings: () -> Void
    @Binding var appearance: Appearance

    var body: some View {
        HStack(spacing: 6) {
            Menu {
                if account.signedIn == true {
                    if let name = account.name { Text("ChatGPT: \(name)") }
                    if let signOut = account.signOut { Button("Sign out of ChatGPT", action: signOut) }
                } else if let signIn = account.signIn {
                    Button("Sign in with ChatGPT…", action: signIn)
                }
                Divider()
                Button("Settings…", action: settings)
                if let fix = account.fix, account.signedIn != false || account.signIn == nil { Button(fix.label, action: fix.run) }
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: "person.crop.circle").font(.system(size: 20, weight: .light)).foregroundStyle(Violet.ink)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("You").font(Violet.text(13.5)).foregroundStyle(Violet.ink)
                        Text(line).font(Violet.text(11.5)).foregroundStyle(Violet.inkFaint).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 10)
                .frame(height: 46)
                .contentShape(Rectangle())
            }
            .menuStyle(.button)
            .buttonStyle(SidebarRow())
            .menuIndicator(.hidden)
            Button {
                appearance = appearance.next
            } label: {
                Image(systemName: appearance.symbol).contentTransition(.symbolEffect(.replace))
            }
            .buttonStyle(RoundKey(dark: false, size: 30))
            .help("Appearance: \(appearance.name)")
        }
        .padding(.vertical, 8)
        .overlay(alignment: .top) { Rectangle().fill(Violet.line).frame(height: 1).padding(.horizontal, -10) }
    }

    private var line: String {
        switch account.signedIn {
        case true?: return account.name.map { "ChatGPT · \($0)" } ?? "ChatGPT · signed in"
        case false?: return "ChatGPT · not signed in"
        default: return "Account and settings"
        }
    }
}
