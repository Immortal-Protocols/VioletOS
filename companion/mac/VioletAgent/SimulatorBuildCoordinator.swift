// SimulatorBuildCoordinator: Unified simulator-first build, verification, and promotion engine.
// Shared entry point for Mac Chat, Missions, Studio, and phone-originated requests.
// - Phone-originated user apps: hidden simulator smoke-test -> auto-deliver to physical phone.
// - Mac-originated user apps & ALL OS edits: verify in Preview -> stage in PromotionService.
import Foundation

enum SimulatorBuildOrigin: Equatable, Sendable {
    case mac
    case physical(phoneKey: String)
}

enum SimulatorBuildTarget: Equatable, Sendable {
    case userApp(name: String, title: String, workspace: URL?, artifactURL: URL?)
    case osOverlay(appName: String, title: String, diffSummary: String?)
    case osFull(targetName: String, title: String, diffSummary: String?)

    var promotionKind: PromotionKind {
        switch self {
        case .userApp: return .app
        case .osOverlay: return .osOverlay
        case .osFull: return .osFull
        }
    }

    var targetName: String {
        switch self {
        case .userApp(let name, _, _, _): return name
        case .osOverlay(let appName, _, _): return appName
        case .osFull(let targetName, _, _): return targetName
        }
    }

    var title: String {
        switch self {
        case .userApp(_, let title, _, _): return title
        case .osOverlay(_, let title, _): return title
        case .osFull(_, let title, _): return title
        }
    }

    var diffSummary: String? {
        switch self {
        case .userApp: return nil
        case .osOverlay(_, _, let diff): return diff
        case .osFull(_, _, let diff): return diff
        }
    }
}

struct SimulatorVerificationOutcome: Equatable, Sendable {
    let ok: Bool
    let screenshotPath: String?
    let summary: String
    let stagedPromotion: StagedPromotion?
    let autoDeliveredPhoneKey: String?
}

final class SimulatorBuildCoordinator {
    let promotionService: PromotionService

    /// Pure policy: only phone-originated user apps auto-deliver after a hidden simulator smoke-test.
    /// Mac-originated apps and ALL OS edits always stage in Preview and require explicit promotion.
    static func shouldAutoDeliver(origin: SimulatorBuildOrigin, kind: PromotionKind) -> Bool {
        switch (origin, kind) {
        case (.physical, .app):
            return true
        case (.mac, .app), (_, .osOverlay), (_, .osFull):
            return false
        }
    }

    /// Unified builder audience used by SimulatorBuildCoordinator callers.
    static func capabilityAudience(canModifyOS: Bool) -> CapabilityAudience {
        CapabilityCatalog.builderAudience(canModifyOS: canModifyOS)
    }

    init(promotionService: PromotionService) {
        self.promotionService = promotionService
    }

    /// Ensures the local HVF Preview simulator is running before executing a build or verification.
    @MainActor
    func ensurePreviewRunning() async {
        let emu = Emulator.shared
        if emu.state == .off {
            emu.start()
        }
        // Wait briefly for the simulator to transition out of `.starting` if needed.
        let deadline = Date().addingTimeInterval(15)
        while emu.state == .starting && Date() < deadline {
            try? await Task.sleep(nanoseconds: 250_000_000)
        }
    }

    /// Captures a verification screenshot from Preview if one was not already provided.
    @MainActor
    func captureVerificationScreenshot(targetName: String, supportDirectory: URL) async -> String? {
        let emu = Emulator.shared
        guard emu.state == .running else { return nil }
        let screenshotsDir = supportDirectory.appendingPathComponent("screenshots", isDirectory: true)
        try? FileManager.default.createDirectory(at: screenshotsDir, withIntermediateDirectories: true)
        let outURL = screenshotsDir.appendingPathComponent("verify-\(targetName)-\(Int(Date().timeIntervalSince1970)).png")
        let ctx = CapabilityExecutionContext(
            caller: .unifiedBuilder,
            supportDirectory: supportDirectory,
            activeWorkspace: AppDelegate.shared.emulatorTenant?.workspace,
            localRepo: AppDelegate.shared.effectiveLocalRepo,
            activePhoneKey: AppDelegate.shared.emulatorPhone?.key,
            isEmulatorTarget: true
        )
        let result = await emu.coordinator.executeCodexTool(
            name: "emulator_screenshot",
            arguments: ["format": "json", "outputPath": outURL.path],
            context: ctx
        )
        if (result["success"] as? Bool) == true, FileManager.default.fileExists(atPath: outURL.path) {
            return outURL.path
        }
        return nil
    }

    /// Unified post-build verification and staging/delivery entry point.
    @MainActor
    func finalizeBuild(
        origin: SimulatorBuildOrigin,
        target: SimulatorBuildTarget,
        summary: String,
        screenshotPath: String? = nil,
        host: HostModel
    ) async -> SimulatorVerificationOutcome {
        // Check for hot-swap watchdog rollback on OS edits before staging.
        if (target.promotionKind == .osOverlay || target.promotionKind == .osFull),
           let rollbackNotice = Emulator.shared.hotswapRollbackNotice, !rollbackNotice.isEmpty {
            return SimulatorVerificationOutcome(
                ok: false,
                screenshotPath: screenshotPath,
                summary: "Preview rolled back the OS change: \(rollbackNotice)",
                stagedPromotion: nil,
                autoDeliveredPhoneKey: nil
            )
        }

        let resolvedScreenshot: String?
        if let screenshotPath, !screenshotPath.isEmpty {
            resolvedScreenshot = screenshotPath
        } else {
            resolvedScreenshot = await captureVerificationScreenshot(
                targetName: target.targetName,
                supportDirectory: host.support
            )
        }

        // Phone-originated user apps: hidden simulator smoke-test passed -> auto-deliver to physical phone.
        if case .physical(let phoneKey) = origin,
           Self.shouldAutoDeliver(origin: origin, kind: target.promotionKind),
           case .userApp(let name, let title, let workspace, let artifactURL) = target {
            if let artifactURL {
                do {
                    try PromotionService.validatePhysicalArtifact(url: artifactURL)
                } catch {
                    return SimulatorVerificationOutcome(
                        ok: false,
                        screenshotPath: resolvedScreenshot,
                        summary: error.localizedDescription,
                        stagedPromotion: nil,
                        autoDeliveredPhoneKey: nil
                    )
                }
            }
            let delivered: (Bool, String) = await withCheckedContinuation { cont in
                host.sendAppToPhysicalViolet(
                    name: name,
                    title: title,
                    fileURL: artifactURL,
                    fromWorkspace: workspace
                ) { ok, msg in
                    cont.resume(returning: (ok, msg))
                }
            }
            return SimulatorVerificationOutcome(
                ok: delivered.0,
                screenshotPath: resolvedScreenshot,
                summary: delivered.0 ? "Verified in Preview and delivered to Violet." : delivered.1,
                stagedPromotion: nil,
                autoDeliveredPhoneKey: delivered.0 ? phoneKey : nil
            )
        }

        // Mac-originated apps and ALL OS edits: stage in PromotionService (single-slot latest draft wins).
        let artifactPath: String?
        let workspacePath: String?
        switch target {
        case .userApp(_, _, let workspace, let artifactURL):
            artifactPath = artifactURL?.path
            workspacePath = workspace?.path
        case .osOverlay, .osFull:
            artifactPath = nil
            workspacePath = host.effectiveLocalRepo?.path ?? Emulator.shared.osWorkspaceURL?.path
        }

        let staged = promotionService.stage(
            kind: target.promotionKind,
            targetName: target.targetName,
            title: target.title,
            summary: summary,
            screenshotPath: resolvedScreenshot,
            artifactPath: artifactPath,
            workspacePath: workspacePath,
            diffSummary: target.diffSummary
        )

        return SimulatorVerificationOutcome(
            ok: true,
            screenshotPath: resolvedScreenshot,
            summary: summary,
            stagedPromotion: staged,
            autoDeliveredPhoneKey: nil
        )
    }

    // MARK: - Physical Phone Release Rebuild & Deploy

    /// Rebuilds a built-in OS app with `--profile release` for the physical phone's exact architecture
    /// using `HermeticToolchain.shared.buildEnvironment(...)`. Never ships `emu-fast` or `VBDL1`.
    static func buildReleaseOSApp(
        name: String,
        targetArch: String,
        localRepo: URL,
        supportDirectory: URL
    ) async throws -> URL {
        let arch = targetArch.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard arch == "aarch64" || arch == "aarch32" else {
            throw PromotionSafetyError.releaseBuildFailed("Unsupported physical phone architecture '\(targetArch)'.")
        }
        let script = localRepo.appendingPathComponent("tools/violet_emu.py")
        guard FileManager.default.fileExists(atPath: script.path) else {
            throw PromotionSafetyError.releaseBuildFailed("tools/violet_emu.py not found in \(localRepo.path).")
        }

        var baseEnv = ProcessInfo.processInfo.environment
        baseEnv["PATH"] = "/opt/homebrew/bin:/usr/local/bin:" + (baseEnv["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin")
        var env = HermeticToolchain.shared.buildEnvironment(
            base: baseEnv,
            workspace: nil,
            support: supportDirectory
        )
        env["VIOLET_RELEASE"] = "1"
        let hermeticPython = env["VIOLET_HOST_PYTHON"].flatMap { FileManager.default.isExecutableFile(atPath: $0) ? $0 : nil }
        let pythonPath = hermeticPython ?? "/usr/bin/python3"

        let result: (exitCode: Int32, stdout: String, stderr: String) = try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async {
                let proc = Process()
                proc.executableURL = URL(fileURLWithPath: pythonPath)
                proc.arguments = [script.path, "build-app", name, "--arch", arch, "--profile", "release"]
                proc.currentDirectoryURL = localRepo
                proc.environment = env
                let outPipe = Pipe()
                let errPipe = Pipe()
                proc.standardOutput = outPipe
                proc.standardError = errPipe
                do {
                    try proc.run()
                    let outData = outPipe.fileHandleForReading.readDataToEndOfFile()
                    let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
                    proc.waitUntilExit()
                    cont.resume(returning: (
                        proc.terminationStatus,
                        String(data: outData, encoding: .utf8) ?? "",
                        String(data: errData, encoding: .utf8) ?? ""
                    ))
                } catch {
                    cont.resume(throwing: error)
                }
            }
        }

        guard result.exitCode == 0 else {
            let tail = (result.stderr.isEmpty ? result.stdout : result.stderr)
                .split(separator: "\n").suffix(4).joined(separator: " ")
            throw PromotionSafetyError.releaseBuildFailed("Release build for '\(name)' (\(arch)) failed: \(tail)")
        }

        let lines = result.stdout.split(whereSeparator: \.isNewline).reversed()
        for rawLine in lines {
            if let data = String(rawLine).data(using: .utf8),
               let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
               let builtPath = json["path"] as? String, !builtPath.isEmpty {
                let builtURL = URL(fileURLWithPath: builtPath)
                try PromotionService.validatePhysicalArtifact(url: builtURL, profile: "release")
                return builtURL
            }
        }
        throw PromotionSafetyError.releaseBuildFailed("Release build for '\(name)' did not return an output artifact path.")
    }

    /// Executes a `--release` target-architecture promotion to the paired physical Violet phone.
    func deployPromotionToPhysicalPhone(
        promotion: StagedPromotion,
        phoneKey: String,
        targetArch: String,
        host: HostModel,
        done: @escaping (Bool, String) -> Void
    ) {
        switch promotion.kind {
        case .app:
            let fileURL = promotion.artifactPath.map { URL(fileURLWithPath: $0) }
            let workspaceURL = promotion.workspacePath.map { URL(fileURLWithPath: $0) }
            do {
                try PromotionService.validatePhysicalArtifact(url: fileURL)
            } catch {
                done(false, error.localizedDescription)
                return
            }
            DispatchQueue.main.async {
                host.sendAppToPhysicalViolet(
                    name: promotion.targetName,
                    title: promotion.title,
                    fileURL: fileURL,
                    fromWorkspace: workspaceURL,
                    done: done
                )
            }

        case .osOverlay:
            Task {
                guard let localRepo = await MainActor.run(body: { host.effectiveLocalRepo ?? Emulator.shared.osWorkspaceURL }) else {
                    await MainActor.run {
                        done(false, "No local VioletOS workspace is available to build a release overlay for '\(promotion.targetName)'.")
                    }
                    return
                }
                do {
                    let releaseBinary = try await Self.buildReleaseOSApp(
                        name: promotion.targetName,
                        targetArch: targetArch,
                        localRepo: localRepo,
                        supportDirectory: host.support
                    )
                    try PromotionService.validatePhysicalArtifact(url: releaseBinary, profile: "release")
                    await MainActor.run {
                        guard let tenant = host.tenants[phoneKey], tenant.online else {
                            done(false, "Violet phone went offline before the release overlay could be sent.")
                            return
                        }
                        let macName = Host.current().localizedName ?? "Your Mac"
                        let payload = PromotionService.makeStagedOfferPayload(for: promotion, macName: macName)
                        tenant.sendPhoneJSON(payload)
                        done(true, "Built release \(targetArch) overlay for \(promotion.title) and sent offer to Violet.")
                    }
                } catch {
                    await MainActor.run {
                        done(false, error.localizedDescription)
                    }
                }
            }

        case .osFull:
            DispatchQueue.main.async {
                guard let tenant = host.tenants[phoneKey], tenant.online else {
                    done(false, "Violet phone is offline. Full OS promotion requires a connected A/B Fogona handset.")
                    return
                }
                guard targetArch == "aarch64" else {
                    done(false, "Full custom OS OTA is only supported on A/B aarch64 handsets (disabled on slot-A-only armv7 devices).")
                    return
                }
                let macName = Host.current().localizedName ?? "Your Mac"
                let payload = PromotionService.makeStagedOfferPayload(for: promotion, macName: macName)
                tenant.sendPhoneJSON(payload)
                done(true, "Sent custom OS offer for \(promotion.title) to Violet.")
            }
        }
    }
}
