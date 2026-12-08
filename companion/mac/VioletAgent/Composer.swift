// The composer: what you write on top, on the same left edge as the conversation; under it one row of keys. On the
// left, + for files. On the right the model, dictation, and voice chat, which turns into send as soon as there is
// something to send (voice chat is only for an empty composer). Dictated words come in grey and italic until you
// stop; the microphone key is the only control. In voice chat the composer is the voice: what you say appears in it
// as you say it, and its row holds mute, what the agent is doing, and end.
import AppKit
import SwiftUI

/// How far text sits in from the composer's edge; the conversation's text sits the same distance in from the column.
let textInset: CGFloat = 18

struct Composer: View {
    let state: ConversationState
    @Binding var draft: String
    var focused: FocusState<Bool>.Binding
    @ObservedObject var dictation: Dictation
    @ObservedObject var voice: VoiceChat
    @Binding var files: [URL]
    @State private var dropping = false
    let send: () -> Void
    let queue: () -> Void
    let pickModel: (String) -> Void
    let addModel: () -> Void
    let toggleDictation: () -> Void

    private var empty: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && files.isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !files.isEmpty {
                ScrollView(.horizontal) {
                    HStack(spacing: 6) {
                        ForEach(files, id: \.self) { url in FileChip(url: url) { withAnimation(Violet.spring) { files.removeAll { $0 == url } } } }
                    }
                    .padding(.horizontal, textInset - 8)
                }
                .scrollIndicators(.never)
                .transition(.resolve)
            }
            ZStack(alignment: .topLeading) {
                if voice.on {
                    // on an empty chat, what you say, as you say it (in a conversation it stands in the chat);
                    // while the agent speaks, a click stops it and it listens
                    Text(voiceLine).font(Violet.text(15.5)).italic().foregroundStyle(Violet.inkSoft)
                        .lineLimit(1...4)
                        .frame(maxWidth: .infinity, minHeight: 20, alignment: .leading)
                        .contentTransition(.opacity)
                        .animation(Violet.spring, value: voiceLine)
                        .contentShape(Rectangle())
                        .onTapGesture { voice.interrupt() }
                }
                TextField("", text: $draft,
                          prompt: Text(dictation.listening ? "Listening" : (state.canCompose ? "Ask \(state.agentName)" : "")).italic(dictation.listening),
                          axis: .vertical)
                    .textFieldStyle(.plain)
                    .font(Violet.text(15.5))
                    .italic(dictation.listening)
                    .foregroundStyle(dictation.listening ? Violet.inkSoft : Violet.ink)
                    .lineLimit(1...10)
                    .focused(focused)
                    .disabled(!state.canCompose || voice.on)
                    .opacity(voice.on ? 0 : 1)
                    // Return sends; Cmd-Return queues it for when the agent is done; Shift-Return starts a new line
                    .onKeyPress(.return, phases: .down) { press in
                        if press.modifiers.contains(.shift) || press.modifiers.contains(.option) {
                            draft.append("\n")
                        } else if press.modifiers.contains(.command) {
                            queue()
                        } else {
                            send()
                        }
                        return .handled
                    }
            }
            .padding(.horizontal, textInset - 8)
            .padding(.top, 8)
            .padding(.bottom, 2)
            .frame(maxWidth: .infinity, alignment: .leading)
            ZStack {
                if voice.on {
                    voiceKeys.transition(.resolve)
                } else {
                    keys.transition(.resolve)
                }
            }
            .animation(Violet.spring, value: voice.on)
        }
        .padding(8)
        // files dropped on the composer are added, as + does
        .dropDestination(for: URL.self) { urls, _ in
            let new = urls.filter { $0.isFileURL && !files.contains($0) }
            guard !new.isEmpty, state.canCompose else { return false }
            withAnimation(Violet.spring) { files.append(contentsOf: new) }
            return true
        } isTargeted: { over in withAnimation(Violet.hover) { dropping = over } }
        .overlay(RoundedRectangle(cornerRadius: Violet.composer, style: .continuous)
            .strokeBorder(Violet.ink.opacity(dropping ? 0.5 : 0), style: StrokeStyle(lineWidth: 1.5, dash: [5, 4])))
        // Esc stops dictation or voice chat
        .onExitCommand {
            if dictation.listening { withAnimation(Violet.spring) { dictation.stop() } }
            else if voice.on { voice.end() }
        }
        .background(RoundedRectangle(cornerRadius: Violet.composer, style: .continuous).fill(Violet.raised))
        .glass(radius: Violet.composer)
        .shadow(color: .black.opacity(Look.current == .liquid ? 0.04 : 0), radius: 4, y: 3)
        .shadow(color: .black.opacity(Look.current == .liquid ? 0.05 : 0), radius: 12)
        .contentShape(Rectangle())
        .onTapGesture { focused.wrappedValue = true }
        .animation(Violet.spring, value: files)
    }

    // MARK: the row of keys

    private var keys: some View {
        HStack(spacing: 6) {
            Menu {
                Button("Photos and files…", systemImage: "paperclip") { pickFiles() }
            } label: {
                Image(systemName: "plus").font(.system(size: 14, weight: .medium)).frame(width: 32, height: 32)
            }
            .menuStyle(.button)
            .buttonStyle(RoundKey(dark: false))
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(!state.canCompose || voice.on)
            .help("Add photos and files")
            Spacer(minLength: 8)
            ModelPill(models: state.models, thinking: state.thinking, pick: pickModel, add: addModel)
            Button(action: toggleDictation) {
                // dictating, the microphone becomes three bars that move with your voice
                if dictation.listening {
                    VoiceBars(level: dictation.level, live: true).transition(.opacity)
                } else {
                    Image(systemName: "mic").transition(.opacity)
                }
            }
            .buttonStyle(MicKey(on: dictation.listening))
            .disabled(!state.canCompose)
            .help(dictation.listening ? "Stop dictating" : "Dictate")
            .accessibilityLabel(dictation.listening ? "Stop dictating" : "Dictate")
            // voice chat while the composer is empty; send as soon as there is something to send
            Button {
                if empty { voice.start() } else { send() }
            } label: {
                // voice chat wears the same five bars as dictation; send is an arrow
                if empty { VoiceBars().transition(.opacity) } else { Image(systemName: "arrow.up").transition(.opacity) }
            }
            .buttonStyle(ActionKey(tone: empty ? .live : .ink))
            .disabled(!state.canCompose || dictation.listening && empty)
            .help(empty ? "Voice chat" : "Send (Return) · queue it for after (⌘Return)")
            .accessibilityLabel(empty ? "Voice chat" : "Send")
            .animation(Violet.spring, value: empty)
        }
    }

    /// voice chat's row: mute on the left and end on the right (what is happening is the line above)
    private var voiceKeys: some View {
        HStack(spacing: 8) {
            Button { voice.toggleMute() } label: {
                Image(systemName: voice.muted ? "mic.slash" : "mic").contentTransition(.symbolEffect(.replace))
            }
            // muted reads at a glance: the key turns red (as ChatGPT marks it)
            .buttonStyle(MuteKey(muted: voice.muted))
            .help(voice.muted ? "Unmute" : "Mute")
            Spacer()
            Button { voice.end() } label: {
                HStack(spacing: 6) { Image(systemName: "xmark").font(.system(size: 10, weight: .bold)); Text("End") }
            }
            .buttonStyle(Pill(kind: .dark, height: 32))
            .help("End voice chat")
        }
    }

    private var voiceLine: String {
        let said = voice.ears.text
        if !said.isEmpty && state.items.isEmpty { return said }
        switch voice.phase {
        case .listening: return voice.muted ? "Muted · unmute to talk" : (said.isEmpty ? "Talk to \(state.agentName)" : "Pause when you’re done")
        case .thinking: return "\(state.agentName) is thinking"
        case .speaking: return "Click to interrupt"
        case .off: return ""
        }
    }

    private func pickFiles() {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        panel.prompt = "Add"
        guard panel.runModal() == .OK else { return }
        withAnimation(Violet.spring) { files.append(contentsOf: panel.urls.filter { !files.contains($0) }) }
    }
}

/// The key at the right end: orange for voice (the one solid colour, as ChatGPT gives its voice key one), ink to send.
struct ActionKey: ButtonStyle {
    enum Tone { case live, ink }
    let tone: Tone
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 14, weight: .semibold))
            .foregroundStyle(tone == .live ? Violet.onLive : Violet.onKey)
            .frame(width: 32, height: 32)
            .background(Violet.round.fill(tone == .live ? Violet.live : Violet.key))
            .contentShape(Violet.round)
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .animation(Violet.press, value: configuration.isPressed)
            .animation(Violet.spring, value: tone == .live)
    }
}

/// The mute key in voice chat: quiet while it listens, red while muted.
struct MuteKey: ButtonStyle {
    let muted: Bool
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 14, weight: .medium))
            .foregroundStyle(muted ? Color.white : Violet.inkSoft)
            .frame(width: 32, height: 32)
            .background(Violet.round.fill(muted ? Color(red: 0.878, green: 0.18, blue: 0.165) : Violet.fill))
            .contentShape(Violet.round)
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .animation(Violet.press, value: configuration.isPressed)
            .animation(Violet.spring, value: muted)
    }
}

/// The dictate key: quiet at rest; lit in the app's colour while it listens.
struct MicKey: ButtonStyle {
    let on: Bool
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 14, weight: .medium))
            .foregroundStyle(on ? Violet.onKey : Violet.inkSoft)
            .frame(width: 32, height: 32)
            .background(Violet.round.fill(on ? Violet.key : Violet.fill))
            .contentShape(Violet.round)
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .animation(Violet.press, value: configuration.isPressed)
            .animation(Violet.spring, value: on)
    }
}

/// The model, in the composer's row: its name, and a menu of the others with a line each.
struct ModelPill: View {
    let models: [ModelChoice]
    var thinking: ThinkingChoice? = nil
    let pick: (String) -> Void
    var add: () -> Void = {}
    @State private var open = false

    var body: some View {
        Button { open.toggle() } label: {
            HStack(spacing: 4) {
                Text(models.first(where: \.selected)?.name ?? "Violet").lineLimit(1).truncationMode(.tail)
                if let level = thinking?.current {
                    Text(level.name).foregroundStyle(Violet.inkSoft).lineLimit(1).fixedSize()
                }
                Image(systemName: "chevron.down").font(.system(size: 8.5, weight: .semibold)).foregroundStyle(Violet.inkSoft)
            }
        }
        .buttonStyle(Pill(height: 32))
        .disabled(models.isEmpty)
        .popover(isPresented: $open, arrowEdge: .top) {
            VStack(alignment: .leading, spacing: 2) {
                if let thinking {
                    // how hard it thinks: a slider of levels, the chosen one's line under it
                    Text("Thinking").font(Violet.text(12).weight(.medium)).foregroundStyle(Violet.inkSoft).padding(.horizontal, 12).padding(.bottom, 6)
                    ThinkingSlider(thinking: thinking).padding(.horizontal, 8)
                    Text(thinking.current?.line ?? "").font(Violet.text(12)).foregroundStyle(Violet.inkSoft)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 12).padding(.top, 8)
                        .contentTransition(.opacity)
                        .animation(Violet.hover, value: thinking.selected)
                    Rectangle().fill(Violet.line).frame(height: 1).padding(.vertical, 8).padding(.horizontal, 8)
                }
                Text("Model").font(Violet.text(12).weight(.medium)).foregroundStyle(Violet.inkSoft).padding(.horizontal, 12).padding(.bottom, 6)
                ForEach(models) { m in
                    Button {
                        pick(m.id)
                        open = false
                    } label: {
                        HStack(alignment: .top, spacing: 10) {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(m.name).font(Violet.text(14)).foregroundStyle(Violet.ink)
                                Text(m.line).font(Violet.text(12)).foregroundStyle(Violet.inkSoft)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer(minLength: 8)
                            Image(systemName: "checkmark").font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(Violet.ink).opacity(m.selected ? 1 : 0)
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 9)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(MenuRow())
                }
                Rectangle().fill(Violet.line).frame(height: 1).padding(.vertical, 6).padding(.horizontal, 8)
                Button {
                    open = false
                    add()
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "plus").font(.system(size: 11, weight: .semibold))
                        Text("Add a model…")
                        Spacer()
                    }
                    .font(Violet.text(14))
                    .foregroundStyle(Violet.ink)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 9)
                    .contentShape(Rectangle())
                }
                .buttonStyle(MenuRow())
            }
            .padding(10)
            .frame(width: thinking == nil ? 320 : 360)
        }
    }
}

/// The thinking levels as one track with the chosen level as a darker tile that slides to the one you pick.
struct ThinkingSlider: View {
    let thinking: ThinkingChoice
    @Namespace private var space
    @State private var hovered: String?

    var body: some View {
        HStack(spacing: 2) {
            ForEach(thinking.levels) { level in
                let on = level.id == thinking.selected
                Button {
                    withAnimation(Violet.spring) { thinking.pick(level.id) }
                } label: {
                    Text(level.name)
                        .font(Violet.text(12.5))
                        .lineLimit(1)
                        .minimumScaleFactor(0.85)
                        .foregroundStyle(on ? Violet.onChosenTile : Violet.ink)
                        .frame(maxWidth: .infinity)
                        .frame(height: 30)
                        .background {
                            if on {
                                RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Violet.chosenTile)
                                    .matchedGeometryEffect(id: "level", in: space)
                            } else if hovered == level.id {
                                RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Violet.hoverTint)
                            }
                        }
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .onHover { inside in withAnimation(Violet.hover) { hovered = inside ? level.id : (hovered == level.id ? nil : hovered) } }
                .help(level.line)
                .accessibilityLabel("Thinking: \(level.name)")
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(3)
        .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Violet.fill))
    }
}

private struct FileChip: View {
    let url: URL
    let remove: () -> Void
    var body: some View {
        HStack(spacing: 6) {
            Image(nsImage: NSWorkspace.shared.icon(forFile: url.path)).resizable().frame(width: 16, height: 16)
            Text(url.lastPathComponent).lineLimit(1)
            Button(action: remove) { Image(systemName: "xmark").font(.system(size: 8, weight: .bold)) }
                .buttonStyle(.plain)
                .foregroundStyle(Violet.inkSoft)
        }
        .font(Violet.text(12.5))
        .padding(.horizontal, 10)
        .frame(height: 28)
        .background(Violet.pill.fill(Violet.fill))
    }
}


/// Five bars, the one voice mark of the app: on the voice chat key at rest (a small waveform), and on the dictate key
/// while you dictate, where they follow your voice, the middle most, each with a little life of its own.
struct VoiceBars: View {
    var level: Double = 0
    var live = false
    @Environment(\.accessibilityReduceMotion) private var still
    private static let shape: [Double] = [0.38, 0.7, 1, 0.7, 0.38]

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: still || !live)) { t in
            let time = t.date.timeIntervalSinceReferenceDate
            HStack(spacing: 2) {
                ForEach(0..<5, id: \.self) { i in
                    let rest = Self.shape[i]
                    let wobble = (still || !live) ? 0 : 0.22 * (sin(time * (6.5 + Double(i) * 1.9) + Double(i) * 1.3) + 1) / 2
                    let reach = live ? min(1, 0.22 + level * 1.5 * rest + wobble * (0.4 + level)) : rest
                    Capsule().frame(width: 2.2, height: 3 + 11 * reach)
                }
            }
            .frame(height: 15)
            .animation(.easeOut(duration: 0.08), value: level)
        }
    }
}
