// Studio-styled emulator controls integrated into PhonePanel + the Controls inspector sheet
// (OS layer badge & swap, stock reset, factory disk reset, tabbed live logs, and control socket info).
import AppKit
import Combine
import SwiftUI
import UniformTypeIdentifiers

struct EmulatorLayerBadge: View {
    let status: EmulatorOSStatus

    private var label: String {
        switch status.layer {
        case .stock: return "Stock OS"
        case .override: return "Custom OS"
        case .checkout: return "Checkout"
        }
    }

    private var fill: Color {
        switch status.layer {
        case .stock: return Violet.fill
        case .override: return Violet.chosenTile
        case .checkout: return Violet.fill
        }
    }

    var body: some View {
        HStack(spacing: 4) {
            if status.stockUpdateAvailable {
                Circle()
                    .fill(Violet.live)
                    .frame(width: 5, height: 5)
            }
            Text(label)
                .font(Violet.text(10.5).weight(.medium))
                .foregroundStyle(status.layer == .override ? Violet.onChosenTile : Violet.inkSoft)
        }
        .padding(.horizontal, 7)
        .frame(height: 18)
        .background(Violet.pill.fill(fill))
        .help(status.stockUpdateAvailable ? "A newer bundled Stock OS is available in this app." : label)
    }
}

struct EmulatorFallbackBanner: View {
    let reason: String
    let dismiss: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 12))
                .foregroundStyle(Violet.problemInk)
                .padding(.top, 1)
            VStack(alignment: .leading, spacing: 2) {
                Text("Reverted to Safe OS")
                    .font(Violet.text(11.5).weight(.medium))
                    .foregroundStyle(Violet.problemInk)
                Text(reason)
                    .font(Violet.text(11))
                    .foregroundStyle(Violet.ink)
                    .lineLimit(2)
            }
            Spacer(minLength: 4)
            Button(action: dismiss) {
                Image(systemName: "xmark")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Violet.problemInk)
            }
            .buttonStyle(.plain)
            .help("Dismiss notice")
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Violet.problemTile)
        )
    }
}

struct EmulatorQuickControlsRow: View {
    @ObservedObject var emulator: Emulator
    let openControls: () -> Void
    @State private var copiedToast = false

    var body: some View {
        HStack(spacing: 6) {
            Button {
                if emulator.on { emulator.stop() } else { emulator.start() }
            } label: {
                Image(systemName: emulator.on ? "stop.fill" : "play.fill")
            }
            .buttonStyle(RoundKey(dark: false, size: 28))
            .help(emulator.on ? "Stop emulator" : "Start emulator")

            Button {
                Task { try? await emulator.reboot() }
            } label: {
                Image(systemName: "arrow.clockwise")
            }
            .buttonStyle(RoundKey(dark: false, size: 28))
            .disabled(!emulator.on)
            .help("Reboot emulator")

            Button {
                Task { try? await emulator.homeGesture() }
            } label: {
                Image(systemName: "house")
            }
            .buttonStyle(RoundKey(dark: false, size: 28))
            .disabled(!emulator.on)
            .help("Home gesture")

            Button {
                _ = emulator.pressPowerKey(holdMs: 120)
            } label: {
                Image(systemName: "lock.iphone")
            }
            .buttonStyle(RoundKey(dark: false, size: 28))
            .disabled(!emulator.on)
            .help("Press power key")

            Menu {
                Button("Copy Screenshot PNG") { copyScreenshot() }
                Button("Save Screenshot PNG…") { saveScreenshot() }
            } label: {
                Image(systemName: copiedToast ? "checkmark" : "camera")
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundStyle(Violet.inkSoft)
                    .frame(width: 28, height: 28)
                    .background(Violet.round.fill(Violet.fill))
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(emulator.frame == nil)
            .help("Copy or save screenshot")

            Spacer(minLength: 4)

            Button(action: openControls) {
                HStack(spacing: 5) {
                    Image(systemName: "slider.horizontal.3")
                        .font(.system(size: 11.5, weight: .medium))
                    Text("Controls…")
                }
            }
            .buttonStyle(Pill(kind: .plain, height: 28))
            .help("Open OS layer, logs & developer controls")
        }
    }

    private func copyScreenshot() {
        guard let png = emulator.captureScreenshotPNG() else { return }
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setData(png, forType: .png)
        copiedToast = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) {
            copiedToast = false
        }
    }

    private func saveScreenshot() {
        guard let png = emulator.captureScreenshotPNG() else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.png]
        panel.nameFieldStringValue = "violet-emulator.png"
        panel.canCreateDirectories = true
        guard panel.runModal() == .OK, let dest = panel.url else { return }
        try? png.write(to: dest)
    }
}

struct EmulatorControlsView: View {
    enum LogTab: String, CaseIterable, Identifiable {
        case serial, runtime, qemu, host, agent
        var id: String { rawValue }
        var label: String {
            switch self {
            case .serial: return "Serial"
            case .runtime: return "Runtime"
            case .qemu: return "QEMU"
            case .host: return "Host"
            case .agent: return "Agent"
            }
        }
    }

    @ObservedObject var emulator: Emulator
    let close: () -> Void

    @State private var selectedLog: LogTab = .serial
    @State private var logText = ""
    @State private var actionStatus: String?
    @State private var actionIsError = false
    @State private var busy = false
    @State private var confirmFactoryReset = false
    @State private var copiedSocket = false
    @State private var autoRefreshLogs = true
    @State private var toolchainStatusText = HermeticToolchain.shared.statusLine
    @State private var osComponents: [String] = []
    @State private var selectedComponent = "home"
    @State private var osFiles: [String] = []
    @State private var selectedFile = "src/main.rs"
    @State private var componentSource = ""
    @State private var loadedComponentSource = ""
    private let logTimer = Timer.publish(every: 1.5, on: .main, in: .common).autoconnect()

    private var status: EmulatorOSStatus { emulator.osStatus }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            header

            if let fallback = status.bootState.lastFallbackReason, !emulator.watchdogBannerDismissed {
                EmulatorFallbackBanner(reason: fallback) {
                    emulator.watchdogBannerDismissed = true
                }
            }

            if let actionStatus {
                HStack(spacing: 8) {
                    Image(systemName: actionIsError ? "exclamationmark.circle.fill" : "checkmark.circle.fill")
                        .foregroundStyle(actionIsError ? Violet.problemInk : Violet.live)
                    Text(actionStatus)
                        .font(Violet.text(12.5))
                        .foregroundStyle(actionIsError ? Violet.problemInk : Violet.ink)
                        .lineLimit(2)
                    Spacer()
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(actionIsError ? Violet.problemTile : Violet.fill)
                )
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    osLayerCard
                    osComponentStudioCard
                    logsCard
                    developerSocketCard
                }
                .padding(.bottom, 4)
            }
        }
        .padding(22)
        .frame(width: 680, height: 740)
        .background(Violet.ground)
        .onAppear {
            emulator.refreshOSStatus()
            toolchainStatusText = HermeticToolchain.shared.statusLine
            loadOSStudio()
            reloadLogs()
        }
        .onChange(of: selectedComponent) { _, _ in loadFilesForSelectedComponent() }
        .onChange(of: selectedFile) { _, _ in loadSelectedFileSource() }
        .onChange(of: selectedLog) { _, _ in reloadLogs() }
        .onReceive(logTimer) { _ in
            if autoRefreshLogs { reloadLogs() }
        }
        .alert("Factory Reset Emulator Disk?", isPresented: $confirmFactoryReset) {
            Button("Factory Reset Disk", role: .destructive) {
                runAction {
                    _ = try await emulator.factoryResetDisk(restartIfWasRunning: false)
                    return "Emulator disk, installed apps, and /data were reset. Start the emulator to re-provision."
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("This permanently erases emulator.disk, installed user apps, /data, and emulator pairing keys. Custom OS overrides in os/override are kept.")
        }
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 8) {
                    Text("Emulator Controls")
                        .font(Violet.display(22))
                        .foregroundStyle(Violet.ink)
                    EmulatorLayerBadge(status: status)
                }
                HStack(spacing: 8) {
                    Circle()
                        .fill(emulator.state == .running ? Color.green : (emulator.on ? Violet.live : Violet.inkFaint))
                        .frame(width: 7, height: 7)
                    Text("State: \(emulator.stateName)")
                        .font(Violet.text(12))
                        .foregroundStyle(Violet.inkSoft)
                    if let pw = emulator.powerState {
                        Text("· Battery \(pw.batteryPercent)%")
                            .font(Violet.text(12).monospacedDigit())
                            .foregroundStyle(Violet.inkSoft)
                    }
                    if let cmps = emulator.compositorTelemetry, cmps.frames > 0 {
                        Text("· \(cmps.frames) frames (\(cmps.overBudget) over 8ms)")
                            .font(Violet.text(12).monospacedDigit())
                            .foregroundStyle(Violet.inkSoft)
                    }
                }
            }
            Spacer()
            if busy {
                ProgressView().controlSize(.small)
            }
            Button("Done", action: close)
                .buttonStyle(Pill(kind: .dark, height: 30))
                .keyboardShortcut(.cancelAction)
        }
    }

    private var osLayerCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Caps("OS LAYER & FIRMWARE")
                Spacer()
                Text(verificationBadge)
                    .font(Violet.text(11.5))
                    .foregroundStyle(Violet.inkSoft)
            }

            VStack(alignment: .leading, spacing: 6) {
                kvRow("Active Layer", layerDescription)
                if let ver = status.stockVersion, !ver.isEmpty {
                    kvRow("Stock Version", ver)
                }
                if let initPath = status.activeInitfsPath {
                    kvRow(
                        "initfs.cpio",
                        "\(URL(fileURLWithPath: initPath).lastPathComponent) · \(formatBytes(status.activeInitfsBytes)) · \(shortHash(status.activeInitfsSha256))"
                    )
                }
                if let imgPath = status.activeImagePath {
                    kvRow(
                        "qemu64.bin",
                        "\(URL(fileURLWithPath: imgPath).lastPathComponent) · \(formatBytes(status.activeImageBytes)) · \(shortHash(status.activeImageSha256))"
                    )
                }
                if let desc = status.overrideDescription, !desc.isEmpty {
                    kvRow("Override", desc)
                }
                if status.appsBound {
                    kvRow("Verified Boot", "/apps hash bound in VBM1")
                }
                HStack(alignment: .center, spacing: 8) {
                    Text("Toolchain")
                        .font(Violet.text(12))
                        .foregroundStyle(Violet.inkSoft)
                        .frame(width: 96, alignment: .leading)
                    Text(toolchainStatusText)
                        .font(Violet.text(12).monospacedDigit())
                        .foregroundStyle(Violet.ink)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .accessibilityIdentifier("toolchainStatusText")
                    Spacer()
                    Button("Verify") { verifyToolchain() }
                        .buttonStyle(Pill(kind: .plain, height: 24))
                        .disabled(busy)
                        .accessibilityLabel("Verify Toolchain")
                        .accessibilityIdentifier("verifyToolchainButton")
                }
                if status.stockUpdateAvailable {
                    Text("A newer Stock OS version is bundled in this app. Reset OS to Stock when ready to switch.")
                        .font(Violet.text(11.5))
                        .foregroundStyle(Violet.live)
                        .padding(.top, 2)
                }
            }

            HStack(spacing: 8) {
                Button("Apply initfs.cpio / OS Image…") { pickAndApplyOS() }
                    .buttonStyle(Pill(kind: .raised, height: 28))
                    .disabled(busy)

                Button("Reset OS to Stock") {
                    runAction {
                        let res = try await emulator.resetOS(rebootIfRunning: true)
                        return res.rebooted ? "Reset OS to Stock and rebooted emulator." : "Reset OS to Stock (kept /data and user apps)."
                    }
                }
                .buttonStyle(Pill(kind: .plain, height: 28))
                .disabled(busy || (!status.overrideActive && status.layer == .stock))

                Button("Hard Reset") {
                    runAction {
                        try await emulator.hardReset()
                        return "Issued QMP system_reset."
                    }
                }
                .buttonStyle(Pill(kind: .plain, height: 28))
                .disabled(busy || !emulator.on)

                Spacer()

                Button("Factory Reset Disk…") { confirmFactoryReset = true }
                    .buttonStyle(Pill(kind: .plain, height: 28))
                    .disabled(busy)
            }
            .padding(.top, 2)
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).fill(Violet.raised))
        .overlay(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).strokeBorder(Violet.edge, lineWidth: 1))
    }

    private var componentSourceDirty: Bool {
        componentSource != loadedComponentSource
    }

    private var osComponentStudioCard: some View {
        let canEdit = HermeticToolchain.shared.osWorkspace.canModify
        return VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Caps("OS COMPONENT STUDIO")
                if componentSourceDirty {
                    Text("Edited")
                        .font(Violet.text(11).weight(.medium))
                        .foregroundStyle(Violet.live)
                }
                Spacer()
                if !osComponents.isEmpty, !selectedComponent.isEmpty, !selectedFile.isEmpty {
                    Text("\(selectedComponent)/\(selectedFile)")
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Violet.inkSoft)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }

            if !canEdit || osComponents.isEmpty {
                Text("No editable VioletOS component sources are available here. Attach a VioletOS checkout or use a full Violet Agent bundle.")
                    .font(Violet.text(12))
                    .foregroundStyle(Violet.inkSoft)
            } else {
                HStack(spacing: 10) {
                    Picker("Component", selection: $selectedComponent) {
                        ForEach(osComponents, id: \.self) { comp in
                            Text(comp).tag(comp)
                        }
                    }
                    .frame(maxWidth: 220)
                    .accessibilityLabel("OS Component")
                    .accessibilityIdentifier("osStudioComponentPicker")

                    Picker("File", selection: $selectedFile) {
                        ForEach(osFiles, id: \.self) { file in
                            Text(file).tag(file)
                        }
                    }
                    .frame(maxWidth: 300)
                    .accessibilityLabel("OS Component File")
                    .accessibilityIdentifier("osStudioFilePicker")

                    Spacer()
                }

                TextEditor(text: $componentSource)
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundStyle(Violet.ink)
                    .scrollContentBackground(.hidden)
                    .padding(8)
                    .frame(height: 200)
                    .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Violet.fill))
                    .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Violet.edge, lineWidth: 1))
                    .accessibilityLabel("OS Component Source")
                    .accessibilityIdentifier("osStudioSourceEditor")

                HStack(spacing: 8) {
                    Button("Rebuild & Apply") { rebuildAndApplyComponent() }
                        .buttonStyle(Pill(kind: .dark, height: 28))
                        .disabled(busy || selectedComponent.isEmpty || selectedFile.isEmpty)
                        .accessibilityLabel("Rebuild & Apply")
                        .accessibilityIdentifier("osStudioRebuildButton")

                    Button("Save Source") { saveComponentSource() }
                        .buttonStyle(Pill(kind: .raised, height: 28))
                        .disabled(busy || !componentSourceDirty || selectedComponent.isEmpty || selectedFile.isEmpty)
                        .accessibilityLabel("Save Source")
                        .accessibilityIdentifier("osStudioSaveButton")

                    Spacer()

                    Button("Reset Source") { resetComponentSource() }
                        .buttonStyle(Pill(kind: .plain, height: 28))
                        .disabled(busy || selectedComponent.isEmpty)
                        .accessibilityLabel("Reset Source")
                        .accessibilityIdentifier("osStudioResetButton")
                }
            }
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).fill(Violet.raised))
        .overlay(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).strokeBorder(Violet.edge, lineWidth: 1))
    }

    private var logsCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Caps("LIVE LOGS")
                Picker("Log source", selection: $selectedLog) {
                    ForEach(LogTab.allCases) { tab in
                        Text(tab.label).tag(tab)
                    }
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .frame(maxWidth: 320)

                Spacer()

                Toggle("Live", isOn: $autoRefreshLogs)
                    .toggleStyle(.checkbox)
                    .font(Violet.text(11.5))
                    .foregroundStyle(Violet.inkSoft)

                Button { reloadLogs() } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(RoundKey(dark: false, size: 24))
                .help("Refresh log")

                Button("Copy") {
                    let pb = NSPasteboard.general
                    pb.clearContents()
                    pb.setString(logText, forType: .string)
                    actionStatus = "Copied \(selectedLog.label) log to clipboard."
                    actionIsError = false
                }
                .buttonStyle(Pill(kind: .plain, height: 24))
                .disabled(logText.isEmpty)
            }

            ScrollView {
                Text(logText.isEmpty ? "No \(selectedLog.label.lowercased()) output yet." : logText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(logText.isEmpty ? Violet.inkFaint : Violet.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.enabled)
                    .padding(10)
            }
            .frame(height: 190)
            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Violet.fill))
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).fill(Violet.raised))
        .overlay(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).strokeBorder(Violet.edge, lineWidth: 1))
    }

    private var developerSocketCard: some View {
        let sockPath = EmulatorControlServer.shared.socketPath ?? emulator.controlSocketURL.path
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Caps("DEVELOPER & AGENT CONTROL SOCKET")
                Spacer()
                let glass = VioletGlassDaemon.shared.statusSnapshot
                Text(glass.ready ? "Glass :\(glass.port)" : (glass.running ? "Glass starting" : "Glass off"))
                    .font(Violet.text(11).monospacedDigit())
                    .foregroundStyle(Violet.inkSoft)
            }
            Text(sockPath)
                .font(.system(size: 11.5, design: .monospaced))
                .foregroundStyle(Violet.ink)
                .textSelection(.enabled)
                .lineLimit(2)
            HStack(spacing: 8) {
                Button(copiedSocket ? "Copied" : "Copy Socket Path") {
                    let pb = NSPasteboard.general
                    pb.clearContents()
                    pb.setString(sockPath, forType: .string)
                    copiedSocket = true
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { copiedSocket = false }
                }
                .buttonStyle(Pill(kind: .plain, height: 26))

                Button("Reveal in Finder") {
                    let target = FileManager.default.fileExists(atPath: sockPath)
                        ? URL(fileURLWithPath: sockPath)
                        : emulator.supportDirectory.appendingPathComponent("emulator", isDirectory: true)
                    NSWorkspace.shared.activateFileViewerSelecting([target])
                }
                .buttonStyle(Pill(kind: .plain, height: 26))

                Spacer()
            }
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).fill(Violet.raised))
        .overlay(RoundedRectangle(cornerRadius: Violet.tile, style: .continuous).strokeBorder(Violet.edge, lineWidth: 1))
    }

    private var verificationBadge: String {
        if status.bootState.pendingVerify {
            return "Pending boot verify (attempt \(status.bootState.attempts + 1))"
        }
        return status.bootState.verified ? "Boot verified" : "Unverified"
    }

    private var layerDescription: String {
        switch status.layer {
        case .stock: return "Stock bundled OS"
        case .override: return "Custom OS override (os/override)"
        case .checkout: return status.checkoutRoot.map { "Local checkout (\($0))" } ?? "Local checkout"
        }
    }

    private func kvRow(_ key: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(key)
                .font(Violet.text(12))
                .foregroundStyle(Violet.inkSoft)
                .frame(width: 96, alignment: .leading)
            Text(value)
                .font(Violet.text(12).monospacedDigit())
                .foregroundStyle(Violet.ink)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer()
        }
    }

    private func formatBytes(_ count: Int?) -> String {
        guard let count else { return "—" }
        let mb = Double(count) / (1024.0 * 1024.0)
        return String(format: "%.2f MiB", mb)
    }

    private func shortHash(_ hex: String?) -> String {
        guard let hex, !hex.isEmpty else { return "—" }
        return String(hex.prefix(12))
    }

    private func reloadLogs() {
        if let res = try? emulator.readLogs(source: selectedLog.rawValue, tail: 300) {
            logText = res.text
        }
    }

    private func verifyToolchain() {
        toolchainStatusText = HermeticToolchain.shared.statusLine
        let check = HermeticToolchain.shared.verify()
        if check.ok, let root = check.root {
            actionStatus = "Toolchain verified (\(root.path))."
            actionIsError = false
        } else {
            actionStatus = "Toolchain check failed: missing \(check.missing.joined(separator: ", "))."
            actionIsError = true
        }
    }

    private func loadOSStudio() {
        let components = HermeticToolchain.shared.osWorkspace.components()
        osComponents = components
        if !components.contains(selectedComponent) {
            selectedComponent = components.contains("home") ? "home" : (components.first ?? "")
        }
        loadFilesForSelectedComponent()
    }

    private func loadFilesForSelectedComponent() {
        guard !selectedComponent.isEmpty else {
            osFiles = []
            selectedFile = ""
            componentSource = ""
            loadedComponentSource = ""
            return
        }
        let files = HermeticToolchain.shared.osWorkspace.sourceFiles(component: selectedComponent)
        osFiles = files
        if !files.contains(selectedFile) {
            selectedFile = files.contains("src/main.rs") ? "src/main.rs" : (files.first ?? "")
        }
        loadSelectedFileSource()
    }

    private func loadSelectedFileSource() {
        guard !selectedComponent.isEmpty, !selectedFile.isEmpty else {
            componentSource = ""
            loadedComponentSource = ""
            return
        }
        do {
            let text = try HermeticToolchain.shared.osWorkspace.read(component: selectedComponent, file: selectedFile)
            loadedComponentSource = text
            componentSource = text
        } catch {
            loadedComponentSource = ""
            componentSource = ""
            actionStatus = error.localizedDescription
            actionIsError = true
        }
    }

    private func saveComponentSource() {
        guard !selectedComponent.isEmpty, !selectedFile.isEmpty else { return }
        do {
            try HermeticToolchain.shared.osWorkspace.write(
                component: selectedComponent,
                file: selectedFile,
                contents: componentSource
            )
            loadedComponentSource = componentSource
            actionStatus = "Saved \(selectedComponent)/\(selectedFile)."
            actionIsError = false
        } catch {
            actionStatus = error.localizedDescription
            actionIsError = true
        }
    }

    private func rebuildAndApplyComponent() {
        let comp = selectedComponent
        let file = selectedFile
        let source = componentSource
        let dirty = componentSourceDirty
        runAction {
            if dirty, !file.isEmpty {
                try HermeticToolchain.shared.osWorkspace.write(component: comp, file: file, contents: source)
                loadedComponentSource = source
            }
            let res = try await emulator.rebuildAndApplyOSComponent(name: comp)
            let secs = String(format: "%.1fs", res.build.seconds)
            return res.rebooted
                ? "Rebuilt and applied \(comp) in \(secs) — emulator rebooted."
                : "Rebuilt and applied \(comp) in \(secs) to active OS override."
        }
    }

    private func resetComponentSource() {
        let comp = selectedComponent
        guard !comp.isEmpty else { return }
        runAction {
            try await Task.detached(priority: .userInitiated) {
                try HermeticToolchain.shared.osWorkspace.reset(component: comp)
            }.value
            loadFilesForSelectedComponent()
            return "Reset \(comp) back to stock source."
        }
    }

    private func pickAndApplyOS() {
        let panel = NSOpenPanel()
        panel.title = "Apply initfs.cpio or OS Image"
        panel.message = "Select initfs.cpio, qemu64.bin, qemu64.json, and/or rollback-floor."
        panel.prompt = "Apply"
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = true
        guard panel.runModal() == .OK, !panel.urls.isEmpty else { return }

        var initfsURL: URL?
        var imageURL: URL?
        var planURL: URL?
        var floorURL: URL?

        for url in panel.urls {
            let name = url.lastPathComponent.lowercased()
            if name.hasSuffix(".cpio") {
                initfsURL = url
            } else if name.hasSuffix(".bin") {
                imageURL = url
            } else if name.hasSuffix(".json") {
                planURL = url
            } else if name == "rollback-floor" || name.contains("rollback-floor") {
                floorURL = url
            } else if name.contains("initfs") {
                initfsURL = url
            } else if name.contains("qemu64") {
                imageURL = url
            }
        }

        guard initfsURL != nil || imageURL != nil || planURL != nil || floorURL != nil else {
            actionStatus = "No recognized OS artifact selected (expected .cpio, .bin, .json, or rollback-floor)."
            actionIsError = true
            return
        }

        let summaryNames = [initfsURL, imageURL, planURL, floorURL].compactMap { $0?.lastPathComponent }.joined(separator: ", ")
        runAction {
            let res = try await emulator.applyOS(
                initfsSource: initfsURL,
                imageSource: imageURL,
                planSource: planURL,
                rollbackFloorSource: floorURL,
                description: "Applied \(summaryNames)",
                rebootIfRunning: true
            )
            return res.rebooted
                ? "Applied \(summaryNames) and rebooted emulator."
                : "Applied \(summaryNames) to Custom OS override."
        }
    }

    private func runAction(_ work: @escaping () async throws -> String) {
        busy = true
        actionStatus = nil
        actionIsError = false
        Task { @MainActor in
            defer {
                busy = false
                reloadLogs()
            }
            do {
                let message = try await work()
                actionStatus = message
                actionIsError = false
            } catch {
                actionStatus = error.localizedDescription
                actionIsError = true
            }
        }
    }
}
