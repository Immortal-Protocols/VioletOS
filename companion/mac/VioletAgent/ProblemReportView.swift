import SwiftUI
import UniformTypeIdentifiers

struct ProblemReportCommands: Commands {
    @Environment(\.openWindow) private var openWindow
    var body: some Commands {
        CommandGroup(after: .help) {
            Button("Report a Problem") { openWindow(id: "problem-report") }
        }
    }
}

struct ProblemReportView: View {
    @State private var report = ProblemReport()
    @State private var notice = ""
    @State private var restartPrompt = false
    @State private var restarting = false
    @Environment(\.dismiss) private var dismiss

    private var preview: String {
        report.body(currentBuild: Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Picker("Where did it happen?", selection: $report.area) {
                ForEach(ProblemReport.Area.allCases, id: \.self) { Text($0.rawValue) }
            }
            .onChange(of: report.area) { notice = "" }
            GroupBox {
                VStack(alignment: .leading, spacing: 8) {
                    Text(report.advice).fixedSize(horizontal: false, vertical: true)
                    switch report.area {
                    case .phone, .app:
                        Picker("Runtime code", selection: $report.code) {
                            Text("No code").tag(nil as ProblemReport.Code?)
                            ForEach(ProblemReport.Code.allCases, id: \.self) { Text($0.rawValue).tag(Optional($0)) }
                        }
                    case .preview:
                        Button("Restart Preview") { restartPrompt = true }.disabled(restarting)
                    case .mac:
                        if let crash = report.crash {
                            Text("\(crash.exception) · \(crash.offsets.count) Violet frames")
                            Button("Remove crash details") {
                                report.crash = nil
                                report.includeFrames = false
                                notice = ""
                            }
                        } else {
                            Button("Inspect Violet Crash File", action: inspect)
                        }
                    }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(6)
            }
            Text("What happened? Include steps and what you expected.").font(.headline)
            TextEditor(text: $report.notes)
                .font(.body).frame(minHeight: 75)
                .border(.secondary.opacity(0.3)).accessibilityLabel("Description")
            Picker("Destination", selection: $report.destination) {
                ForEach(ProblemReport.Destination.allCases, id: \.self) { Text($0.rawValue) }
            }.pickerStyle(.segmented)
            .onChange(of: report.destination) { notice = "" }
            Text(report.destination.guidance)
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if report.area == .mac || report.area == .preview {
                HStack {
                    Toggle("Include build", isOn: $report.includeBuild)
                    if report.destination == .email && report.area == .mac && report.includeBuild && report.crash?.offsets.isEmpty == false {
                        Toggle("Include Violet frame offsets", isOn: $report.includeFrames)
                    }
                }
            }
            Text("Report preview").font(.headline)
            ScrollView {
                Text(verbatim: preview).font(.system(.body, design: .monospaced))
                    .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(8)
            }.frame(minHeight: 115).background(.quaternary, in: RoundedRectangle(cornerRadius: 6))
            Text(notice.isEmpty ? "Review the text and remove anything sensitive. No files are attached." : notice)
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                Button("Discard") { report = ProblemReport(); dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button("Copy Only") { _ = copyReport() }
                if let url = report.destination.url {
                    Button(report.destination == .email ? "Copy & Open Mail" : "Copy & Open GitHub") { openDraft(url) }
                        .buttonStyle(.borderedProminent)
                }
            }
        }
        .padding(22).frame(minWidth: 560, minHeight: 630)
        .onDisappear { report = ProblemReport(); notice = "" }
        .alert("Restart Preview?", isPresented: $restartPrompt) {
            Button("Cancel", role: .cancel) {}
            Button("Restart") {
                restarting = true
                report.previewRestartRequested = true
                Task {
                    defer { restarting = false }
                    do {
                        try await Emulator.shared.reboot()
                        notice = "Restart requested. Check Preview before reporting."
                    } catch { notice = "Preview could not restart. Your report is still available." }
                }
            }
        } message: { Text("Unsaved changes in running Preview apps may be lost. Installed apps are kept.") }
    }

    private func inspect() {
        let panel = NSOpenPanel()
        panel.directoryURL = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Logs/DiagnosticReports")
        panel.allowedContentTypes = [UTType(filenameExtension: "ips") ?? .data]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        notice = "Choose a Violet Agent .ips crash report up to 4 MB."
        guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
              let file = try? FileHandle(forReadingFrom: url) else { return }
        defer { try? file.close() }
        guard let data = try? file.read(upToCount: ProblemReport.fileLimit + 1),
              let crash = ProblemReport.Crash(data) else { return }
        report.crash = crash
        report.includeFrames = false
        notice = "Inspected locally. The original file stays on your Mac."
    }

    private func copyReport() -> Bool {
        let board = NSPasteboard.general
        board.clearContents()
        let copied = board.setString(preview, forType: .string)
        notice = copied ? "Copied the preview. Nothing has been submitted." : "Copy failed. Select the preview to copy it manually."
        return copied
    }

    private func openDraft(_ url: URL) {
        // Keep the report out of URLs, browser history, analytics and mail headers.
        guard copyReport() else { return }
        notice = NSWorkspace.shared.open(url) ? "Paste the copied preview into the draft and review before submitting." :
            "Could not open the draft. The report is on your clipboard."
    }
}
