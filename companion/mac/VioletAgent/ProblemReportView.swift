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

// Pass one fixed area to the single report window. No error strings, paths, build or pairing data.
@Observable @MainActor
private final class ReportRequest {
    static let shared = ReportRequest()
    var pending: ProblemReport.Area?
}

struct ReportProblemButton: View {
    let area: ProblemReport.Area
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Button("Inspect & Report") {
            ReportRequest.shared.pending = area
            openWindow(id: "problem-report")
        }
        .buttonStyle(.link)
        .help("Open a local check for \(area.rawValue) \(area.operation ?? "")")
        .accessibilityLabel("Inspect and report a problem with \(area.rawValue)")
    }
}

struct ProblemReportView: View {
    @State private var report = ProblemReport()
    @State private var notice = ""
    @State private var inspections = ProblemReport.Inspections()
    @State private var matches = 0
    @State private var pending: ProblemReport.Area?
    @State private var restartTask: Task<Void, Never>?
    @State private var restartPrompt = false
    @State private var restarting = false
    @Environment(\.dismiss) private var dismiss

    private var preview: String {
        report.body(currentBuild: Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Picker("Where did it happen?", selection: $report.area) {
                        ForEach(ProblemReport.Area.allCases, id: \.self) { Text($0.rawValue) }
                    }
                    .onChange(of: report.area) { notice = "" }
                    GroupBox {
                        VStack(alignment: .leading, spacing: 8) {
                            Text(report.advice).fixedSize(horizontal: false, vertical: true)
                            actions
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(6)
                    }
                    Text("What happened? Include steps and what you expected.").font(.headline)
                    TextEditor(text: Binding(get: { report.notes }, set: {
                        report.notes = String($0.prefix(ProblemReport.noteLimit))
                        notice = ""
                    }))
                    .font(.body).frame(height: 88)
                    .border(.secondary.opacity(0.3)).accessibilityLabel("Description")
                    if report.notes.count == ProblemReport.noteLimit {
                        Text("Description limit reached. Only the first 4,000 characters are included.").foregroundStyle(.secondary)
                    }
                    Picker("Destination", selection: $report.destination) {
                        ForEach(ProblemReport.Destination.allCases, id: \.self) { Text($0.rawValue) }
                    }.pickerStyle(.segmented)
                    .onChange(of: report.destination) { notice = "" }
                    Text(report.destination.guidance).foregroundStyle(.secondary)
                    if report.area.handset {
                        if report.destination == .email {
                            Toggle("Include technical details from the phone", isOn: $report.includePhone)
                            if report.includePhone { phoneDetails }
                        }
                    } else {
                        HStack {
                            Toggle("Include build", isOn: $report.includeBuild)
                            if report.destination == .email && report.area == .mac && report.includeBuild && report.crash?.offsets.isEmpty == false {
                                Toggle("Include Violet frame offsets", isOn: $report.includeFrames)
                            }
                        }
                    }
                    Text("Report preview").font(.headline)
                    if report.cleanedNotes != report.notes {
                        Text("Some text was removed automatically. Check the preview for anything else you want to keep private.")
                            .foregroundStyle(.secondary)
                    }
                    Text(verbatim: preview).font(.system(.body, design: .monospaced))
                        .textSelection(.enabled).frame(maxWidth: .infinity, minHeight: 100, alignment: .topLeading).padding(8)
                        .background(.quaternary, in: RoundedRectangle(cornerRadius: 6))
                }.padding(3).frame(maxWidth: .infinity, alignment: .leading)
            }
            Text(notice.isEmpty ? "Review the preview for sensitive information. No files are attached." : notice)
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack {
                Button("Discard") { reset(); dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button("Copy Only") { _ = copyReport() }
                if let url = report.destination.url {
                    Button(report.destination == .email ? "Copy & Open Mail" : "Copy & Open GitHub") { openDraft(url) }
                        .buttonStyle(.borderedProminent)
                }
            }
        }
        .padding(22).frame(minWidth: 540, minHeight: 520)
        .onDisappear { reset() }
        .onChange(of: ReportRequest.shared.pending, initial: true) { _, value in
            guard let area = value else { return }
            ReportRequest.shared.pending = nil
            if !report.notes.isEmpty || report.crash != nil || report.phone.hasInput || report.code != nil {
                pending = area
            } else {
                reset()
                report.area = area
            }
        }
        .alert("Replace this draft?", isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
               presenting: pending) { area in
            Button("Keep Draft", role: .cancel) {}
            Button("Replace", role: .destructive) { reset(); report.area = area }
        } message: { area in Text("Start a new report for \(area.rawValue) and discard your current draft.") }
        .alert("Restart Preview?", isPresented: $restartPrompt) {
            Button("Cancel", role: .cancel) {}
            Button("Restart", action: restart)
        } message: { Text("Unsaved changes in running Preview apps may be lost. Installed apps are kept.") }
    }

    private var phoneDetails: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Enter rows from Technical details in order. Spaces between groups are fine. A hash can identify your app.").foregroundStyle(.secondary)
            Picker("Architecture", selection: $report.phone.architecture) {
                Text("aarch64").tag("aarch64")
                Text("aarch32").tag("aarch32")
            }
            TextField("OS 1–4 · optional 40-digit commit", text: $report.phone.commit)
            if let label = report.code?.location {
                TextField("SHA 1–4 · 64 hexadecimal digits", text: $report.phone.sha)
                TextField(label + (report.code == .python ? " · decimal" : " · 0x…"), text: $report.phone.value)
            }
            if report.phone.lines(for: report.code) == nil {
                Text("Technical details omitted. Enter a complete commit or a matching hash and location.").foregroundStyle(.secondary)
            }
        }
    }

    @ViewBuilder private var actions: some View {
        switch report.area {
        case .phone, .app:
            Picker("Runtime code", selection: $report.code) {
                Text("No code").tag(nil as ProblemReport.Code?)
                ForEach(ProblemReport.Code.allCases, id: \.self) { Text($0.rawValue).tag(Optional($0)) }
            }
        case .preview:
            HStack {
                Button("Check Preview") { notice = previewHealth() }
                Button("Restart Preview") { restartPrompt = true }.disabled(restarting || Emulator.shared.previewBuilds > 0)
            }
        case .build:
            Button("Check Build Tools") {
                notice = HermeticToolchain.shared.verify().ok
                    ? "The bundled tools are present. Retry from the build card."
                    : "The toolchain is missing or incomplete. Check for a Violet Agent update before retrying."
            }
        case .mac:
            if let crash = report.crash {
                Text("\(crash.exception) · \(crash.offsets.count) Violet frames")
                if matches > 1 { Text("\(matches) matching files inspected in this window. Only the current file is summarized.") }
                Button("Remove Crash Details") {
                    report.crash = nil
                    report.includeFrames = false
                    inspections = .init()
                    matches = 0
                    notice = ""
                }
            }
            Button(report.crash == nil ? "Inspect Violet Crash File" : "Inspect Another File", action: inspect)
        case .connection, .update:
            EmptyView()
        }
    }

    private func reset() {
        restartTask?.cancel()
        restartTask = nil
        restarting = false
        report = ProblemReport()
        inspections = .init()
        matches = 0
        notice = ""
    }

    private func previewHealth() -> String {
        switch Emulator.shared.state {
        case .off: "Preview is off."
        case .missing: "Preview’s system image is missing. Check for a Violet Agent update."
        case .starting: "Preview is still starting. Check again in a moment."
        case .failed: "Preview could not start. Save your work before restarting."
        case .running: Emulator.shared.vhspReady ? "Preview reports ready. Try the action again." : "Preview is running but has not reported ready."
        }
    }

    private func restart() {
        guard Emulator.shared.previewBuilds == 0 else { notice = "Wait for the current build to finish."; return }
        restarting = true
        report.previewRestartRequested = true
        restartTask = Task {
            do {
                try await Emulator.shared.reboot()
                for _ in 0..<60 where !Emulator.shared.vhspReady && Emulator.shared.on {
                    try await Task.sleep(for: .milliseconds(500))
                }
                guard !Task.isCancelled else { return }
                if report.area == .preview { notice = previewHealth() }
            } catch {
                guard !Task.isCancelled else { return }
                if report.area == .preview { notice = "Preview could not restart. Your report is still available." }
            }
            restarting = false
        }
    }

    private func inspect() {
        let panel = NSOpenPanel()
        panel.directoryURL = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Logs/DiagnosticReports")
        panel.allowedContentTypes = [UTType(filenameExtension: "ips") ?? .data]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        // Never leave the prior file in the preview when a replacement is invalid.
        report.crash = nil
        report.includeFrames = false
        notice = "Choose a Violet Agent .ips crash report up to 4 MB."
        guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
              let file = try? FileHandle(forReadingFrom: url) else { return }
        defer { try? file.close() }
        guard let data = try? file.read(upToCount: ProblemReport.fileLimit + 1),
              let (crash, count) = inspections.inspect(data) else { return }
        matches = count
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
