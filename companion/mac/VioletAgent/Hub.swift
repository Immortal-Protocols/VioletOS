// The hub: where your Violet phone lives. A rail at the left with the phone at the top (drawn in lines, online or
// not), the sections with the red mark at the one you are in, and the agents you have connected at its foot.
import SwiftUI

enum HubSection: String, CaseIterable, Identifiable {
    case phones, agent, apps, missions, shield, music, settings, agents
    var id: String { rawValue }
    var title: String {
        switch self {
        case .phones: return "all phones"
        case .music: return "locomo music"
        default: return rawValue
        }
    }
}

/// What the rail shows of a phone.
struct RailPhone: Identifiable, Equatable {
    let key: String
    let name: String
    let online: Bool
    let direct: Bool
    let busy: String?
    var id: String { key }

    var status: String {
        guard online else { return "offline" }
        if let busy { return busy }
        return direct ? "online · direct" : "online · relay"
    }
}

/// What the rail shows of an agent.
struct RailAgent: Identifiable, Equatable {
    let name: String
    let state: String
    let ready: Bool
    var id: String { name }
}

struct HubRail: View {
    let phones: [RailPhone]
    let selectedPhone: String?
    let sections: [HubSection]
    let section: HubSection
    let agents: [RailAgent]
    let selectPhone: (String) -> Void
    let select: (HubSection) -> Void
    let pairAnother: () -> Void
    var manage: AnyView? = nil

    private let rowHeight: CGFloat = 30

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("violet")
                .font(Violet.sans(17))
                .foregroundStyle(Violet.ink)
                .padding(.top, 44)
                .padding(.bottom, 26)
            VStack(alignment: .leading, spacing: 4) {
                ForEach(phones) { phone in
                    phoneRow(phone)
                }
            }
            .padding(.bottom, 26)
            nav
            Spacer(minLength: 20)
            VStack(alignment: .leading, spacing: 9) {
                Button { select(.agents) } label: {
                    MonoLabel("agents", color: section == .agents ? Violet.ink : Violet.inkFaint)
                }
                .buttonStyle(.plain)
                ForEach(agents) { agent in
                    Button { select(.agents) } label: {
                        HStack(spacing: 9) {
                            Rectangle()
                                .fill(agent.ready ? Violet.ink : Color.clear)
                                .overlay(Rectangle().strokeBorder(agent.ready ? Violet.ink : Violet.inkFaint, lineWidth: 1))
                                .frame(width: 6, height: 6)
                            Text(agent.name).font(Violet.sans(13)).foregroundStyle(Violet.ink)
                            Spacer(minLength: 4)
                            MonoLabel(agent.state, size: 10.5).lineLimit(1)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.trailing, 22)
            .padding(.bottom, 18)
            Button("pair another phone", action: pairAnother)
                .buttonStyle(VioletKey(kind: .line, small: true))
                .padding(.bottom, 22)
        }
        .padding(.leading, 26)
        .padding(.trailing, 0)
        .frame(width: 236, alignment: .leading)
        .background(Violet.ground)
    }

    private func phoneRow(_ phone: RailPhone) -> some View {
        let selected = phone.key == selectedPhone
        return HStack(spacing: 12) {
            Button { selectPhone(phone.key) } label: {
                HStack(spacing: 12) {
                    HandsetDrawing(lit: phone.online, lineScale: 0.9)
                        .frame(width: 30, height: 54)
                        .opacity(selected ? 1 : 0.55)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(phone.name)
                            .font(Violet.sans(15))
                            .foregroundStyle(selected ? Violet.ink : Violet.inkSoft)
                            .lineLimit(1)
                        HStack(spacing: 6) {
                            Circle().fill(phone.online ? Violet.ink : Violet.inkFaint).frame(width: 4, height: 4)
                            MonoLabel(phone.status, size: 10.5).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if selected, let manage { manage.padding(.trailing, 14) }
        }
    }

    private var nav: some View {
        let index = Double(sections.firstIndex(of: section) ?? -10)
        return ZStack(alignment: .topTrailing) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(sections) { item in
                    Button { select(item) } label: {
                        Text(item.title)
                            .font(Violet.mono(12.5))
                            .foregroundStyle(item == section ? Violet.ink : Violet.inkFaint)
                            .frame(maxWidth: .infinity, minHeight: rowHeight, alignment: .leading)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .animation(Violet.ease, value: section)
                }
            }
            if sections.count > 1 {
                StageRuler(stages: sections.map(\.title), position: max(index, 0), vertical: true, minorPerStage: 2,
                           showNames: false, markVisible: index >= 0)
                    .frame(width: 46, height: rowHeight * CGFloat(sections.count - 1))
                    .padding(.top, rowHeight / 2)
            }
        }
    }
}

// MARK: the hub of a real Mac

struct HubView: View {
    @ObservedObject var host: HostModel
    @Binding var selected: String?
    @Binding var section: HubSection
    @Binding var drafts: [String: String]
    @State private var pairing = false

    private var tenant: AgentModel? { selected.flatMap { host.tenants[$0] } }
    private var multi: Bool { host.saved.phones.count > 1 }

    var body: some View {
        HStack(spacing: 0) {
            HubRail(phones: railPhones, selectedPhone: selected, sections: sections, section: section,
                    agents: railAgents,
                    selectPhone: { key in withAnimation(Violet.ease) { selected = key; if section == .phones { section = .agent } } },
                    select: { s in withAnimation(Violet.ease) { section = s } },
                    pairAnother: { pairing = true },
                    manage: tenant.map { t in AnyView(ManageMenu(host: host, model: t)) })
            Hairline(vertical: true)
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Violet.ground)
        .sheet(isPresented: $pairing) {
            VStack(alignment: .trailing, spacing: 0) {
                Button("cancel") { pairing = false }
                    .buttonStyle(VioletKey(kind: .line, small: true))
                    .keyboardShortcut(.cancelAction)
                    .padding(18)
                PairPanel(host: host)
                    .padding(.horizontal, 48)
                    .padding(.bottom, 56)
            }
            .frame(width: 1000, height: 600)
            .background(Violet.ground)
            .environment(\.colorScheme, .dark)
        }
        .onChange(of: host.saved.phones.count) { old, now in if now > old { pairing = false } }
    }

    private var sections: [HubSection] {
        var list: [HubSection] = multi ? [.phones] : []
        list += [.agent, .apps, .missions, .shield]
        if tenant?.locomoApp != nil { list.append(.music) }
        list.append(.settings)
        return list
    }

    private var railPhones: [RailPhone] {
        host.saved.phones.compactMap { phone in
            guard let t = host.tenants[phone.key] else { return nil }
            let busy: String? = t.buildingApp ? "building an app" : (t.locomoRunning ? "making a song" : nil)
            return RailPhone(key: phone.key, name: phone.displayName, online: t.online, direct: t.directPath != nil, busy: busy)
        }
    }

    private var railAgents: [RailAgent] {
        var list: [RailAgent] = []
        if let t = tenant {
            list.append(RailAgent(name: "on this mac", state: t.localModelsSummary.runningCount > 0 ? "running" : "off", ready: t.localModelsSummary.runningCount > 0))
            list.append(RailAgent(name: "codex", state: t.codexSignIn == .signedIn ? "signed in" : "not yet", ready: t.codexSignIn == .signedIn))
        }
        let claude = InstalledAgents.claudeCode != nil
        list.append(RailAgent(name: "claude code", state: claude ? "found" : "not found", ready: claude))
        return list
    }

    @ViewBuilder private var content: some View {
        switch section {
        case .missions:
            MissionsView(build: { mission in
                guard let key = selected else { return }
                drafts[key] = "Make me \(mission.name.prefix(1).lowercased() + mission.name.dropFirst()): \(mission.text)"
                withAnimation(Violet.ease) { section = .agent }
            }, agentReady: tenant != nil)
        case .agents:
            AgentsView(host: host, model: tenant, openMissions: { withAnimation(Violet.ease) { section = .missions } })
        case .phones:
            PhonesOverview(host: host) { key in withAnimation(Violet.ease) { selected = key; section = .agent } }
        default:
            if let key = selected, let t = host.tenants[key], let phone = t.phone {
                PhoneProfile(host: host, model: t, phone: phone, section: section, draft: Binding(
                    get: { drafts[key, default: ""] },
                    set: { drafts[key] = $0 }))
                    .id(key)
            } else {
                PhonesOverview(host: host) { key in selected = key; section = .agent }
            }
        }
    }
}

/// Rename, discreet, publishing, unpair: what you do to the phone itself.
private struct ManageMenu: View {
    @ObservedObject var host: HostModel
    @ObservedObject var model: AgentModel
    @State private var renaming = false
    @State private var label = ""
    @State private var confirmUnpair = false

    var body: some View {
        Menu {
            if let phone = model.phone {
                Button("Rename…") { label = phone.displayName; renaming = true }
                if phone.isPrimary == true {
                    Button("Make discreet on this Mac") { model.updateProfile { $0.isPrimary = false; $0.discreetOnMac = true } }
                } else {
                    Button("Make this my phone on this Mac") { host.makePrimary(phone.key) }
                }
                Toggle("Allow publishing", isOn: Binding(get: { phone.allowPublishing != false }, set: { allowed in
                    model.updateProfile { $0.allowPublishing = allowed }
                }))
                Divider()
                Button("Unpair…", role: .destructive) { confirmUnpair = true }
            }
        } label: {
            Image(systemName: "ellipsis").font(.system(size: 12)).foregroundStyle(Violet.inkSoft)
                .frame(width: 22, height: 22)
                .contentShape(Rectangle())
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel("Manage phone")
        .alert("Rename phone", isPresented: $renaming) {
            TextField("Name on this Mac", text: $label)
            Button("Save") { model.updateProfile { $0.label = label.trimmingCharacters(in: .whitespacesAndNewlines) } }
                .disabled(label.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            Button("Cancel", role: .cancel) {}
        }
        .confirmationDialog("Unpair \(model.phone?.displayName ?? "this phone") from this Mac?", isPresented: $confirmUnpair) {
            Button("Unpair", role: .destructive) { model.unpair() }
            Button("Cancel", role: .cancel) {}
        }
    }
}

/// Every phone on this Mac, when there is more than one.
private struct PhonesOverview: View {
    @ObservedObject var host: HostModel
    let open: (String) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text("Phones on this Mac.").violetDisplay(44).padding(.bottom, 12)
                ForEach(host.saved.phones) { phone in
                    if let t = host.tenants[phone.key] {
                        PhoneLine(model: t, phone: phone, open: { open(phone.key) })
                    }
                }
                if let issue = host.issue { MonoLabel(issue, color: Violet.inkSoft) }
            }
            .padding(44)
            .frame(maxWidth: 820, alignment: .leading)
        }
        .scrollIndicators(.never)
    }
}

private struct PhoneLine: View {
    @ObservedObject var model: AgentModel
    let phone: PairedPhone
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(spacing: 18) {
                HandsetDrawing(lit: model.online).frame(width: 34, height: 62)
                VStack(alignment: .leading, spacing: 4) {
                    Text(phone.displayName).font(Violet.sans(19, .light)).foregroundStyle(Violet.ink)
                    MonoLabel(model.online ? (model.directPath == nil ? "online · relay" : "online · direct") : "offline")
                }
                Spacer()
                if let arch = model.phoneArch { MonoLabel(arch) }
                if phone.isPrimary == true { MonoLabel("my phone", color: Violet.inkSoft) }
                if phone.discreet { Image(systemName: "lock").font(.system(size: 12)).foregroundStyle(Violet.inkSoft) }
            }
            .lineBox(Violet.line, padding: EdgeInsets(top: 12, leading: 16, bottom: 12, trailing: 16))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
