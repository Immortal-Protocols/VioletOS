// The composer: what you write on top, on the same left edge as the conversation; under it one row of keys. On the
// left, + for files. On the right the model, dictation, and voice chat, which turns into send as soon as there is
// something to send (voice chat is only for an empty composer). While you dictate the row becomes a meter of your
// voice, dots that rise and fall, with ✕ to drop what was heard and ✓ to keep it.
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
    let send: () -> Void
    let pickModel: (String) -> Void
    let startDictation: () -> Void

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
                if dictation.listening && draft.isEmpty {
                    Text("Listening…").font(Violet.text(15.5)).foregroundStyle(Violet.inkFaint)
                }
                TextField(voice.on ? "Voice chat is on" : (state.canCompose ? "Ask \(state.agentName)" : ""), text: $draft, axis: .vertical)
                    .textFieldStyle(.plain)
                    .font(Violet.text(15.5))
                    .foregroundStyle(Violet.ink)
                    .lineLimit(1...10)
                    .focused(focused)
                    .disabled(!state.canCompose || voice.on)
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
            .padding(.horizontal, textInset - 8)
            .padding(.top, 8)
            .padding(.bottom, 2)
            .frame(maxWidth: .infinity, alignment: .leading)
            ZStack {
                if dictation.listening {
                    dictating.transition(.resolve)
                } else {
                    keys.transition(.resolve)
                }
            }
            .animation(Violet.spring, value: dictation.listening)
        }
        .padding(8)
        .background(RoundedRectangle(cornerRadius: Violet.composer, style: .continuous).fill(Violet.raised))
        .glass(radius: Violet.composer)
        .shadow(color: .black.opacity(0.04), radius: 4, y: 3)
        .shadow(color: .black.opacity(0.05), radius: 12)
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
            ModelPill(models: state.models, pick: pickModel)
            Button(action: startDictation) { Image(systemName: "mic") }
                .buttonStyle(RoundKey(dark: false))
                .disabled(!state.canCompose || voice.on)
                .help("Dictate")
                .accessibilityLabel("Dictate")
            // voice chat while the composer is empty; send as soon as there is something to send
            Button {
                if empty { voice.on ? voice.end() : voice.start() } else { send() }
            } label: {
                Image(systemName: empty ? (voice.on ? "xmark" : "waveform") : "arrow.up")
                    .contentTransition(.symbolEffect(.replace))
            }
            .buttonStyle(ActionKey(tone: empty ? (voice.on ? .ink : .live) : .ink))
            .disabled(!state.canCompose)
            .help(empty ? (voice.on ? "End voice chat" : "Voice chat") : "Send")
            .accessibilityLabel(empty ? (voice.on ? "End voice chat" : "Voice chat") : "Send")
            .animation(Violet.spring, value: empty)
        }
    }

    private var dictating: some View {
        HStack(spacing: 8) {
            DictationMeter(history: dictation.history)
                .frame(height: 30)
                .padding(.leading, textInset - 8)
            Button {
                withAnimation(Violet.spring) { dictation.cancel(); draft = "" }
            } label: { Image(systemName: "xmark") }
                .buttonStyle(RoundKey(dark: false))
                .help("Drop what was heard")
            Button {
                withAnimation(Violet.spring) { dictation.stop() }
            } label: { Image(systemName: "checkmark") }
                .buttonStyle(ActionKey(tone: .ink))
                .help("Keep it")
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
            .foregroundStyle(tone == .live ? Color.white : Violet.onKey)
            .frame(width: 32, height: 32)
            .background(Circle().fill(tone == .live ? Violet.live : Violet.key))
            .contentShape(Circle())
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .animation(Violet.press, value: configuration.isPressed)
            .animation(Violet.spring, value: tone == .live)
    }
}

/// Your voice while you dictate: columns of dots that rise and fall with it, newest on the right.
struct DictationMeter: View {
    let history: [Double]
    var body: some View {
        Canvas { g, size in
            let n = history.count
            let step = size.width / CGFloat(n)
            let dot = min(step * 0.42, 3.2)
            let rows = Int(size.height / (dot * 2.1))
            for (i, v) in history.enumerated() {
                let x = (CGFloat(i) + 0.5) * step
                let lit = max(1, Int((Double(rows) * min(1, v * 1.6)).rounded()))
                for r in 0..<lit {
                    let off = (CGFloat(r) - CGFloat(lit - 1) / 2) * dot * 2.1
                    let age = Double(i) / Double(n)
                    g.fill(Path(ellipseIn: CGRect(x: x - dot / 2, y: size.height / 2 + off - dot / 2, width: dot, height: dot)),
                           with: .color(Violet.ink.opacity(0.25 + 0.75 * age)))
                }
            }
        }
        .animation(.linear(duration: 0.05), value: history)
        .accessibilityLabel("Listening")
    }
}

/// The model, in the composer's row: its name, and a menu of the others with a line each.
struct ModelPill: View {
    let models: [ModelChoice]
    let pick: (String) -> Void
    @State private var open = false

    var body: some View {
        Button { open.toggle() } label: {
            HStack(spacing: 4) {
                Text(models.first(where: \.selected)?.name ?? "Violet")
                Image(systemName: "chevron.down").font(.system(size: 8.5, weight: .semibold)).foregroundStyle(Violet.inkSoft)
            }
        }
        .buttonStyle(Pill(height: 32))
        .disabled(models.isEmpty)
        .popover(isPresented: $open, arrowEdge: .top) {
            VStack(alignment: .leading, spacing: 2) {
                Caps("Model").padding(.horizontal, 12).padding(.bottom, 6)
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
            }
            .padding(10)
            .frame(width: 320)
        }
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
        .background(Capsule(style: .continuous).fill(Violet.fill))
    }
}
