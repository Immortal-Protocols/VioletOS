import Foundation

@main enum VoiceBuildHistoryHost {
    static var checks = 0
    static func check(_ value: @autoclosure () throws -> Bool, _ why: String) throws {
        checks += 1; if try !value() { throw NSError(domain: why, code: 1) }
    }
    static func main() throws {
        try check(VoiceAppEdit.diagnostic(.source, .unregistered, turn: 12) ==
            "voice-check turn=12 stage=source reason=unregistered", "diagnostics contain only stage/reason/turn")
        try check(VoiceAppEdit.diagnosticReason(BuildCardHistory.SourceFailure.noCheckpoint) == .noCheckpoint &&
            VoiceAppEdit.diagnosticReason(BuildCardHistory.Failure.changedSource) == .changed,
            "source diagnostic reasons distinguish unregistered and changed source")
        let arbitraryError = NSError(domain: "private request path and credentials", code: 17)
        try check(VoiceAppEdit.diagnostic(.export, VoiceAppEdit.diagnosticReason(arbitraryError)) ==
            "voice-check turn=- stage=export reason=failed", "diagnostics never serialize arbitrary error contents")
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("voice-history-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let work = root.appendingPathComponent("mac-builds")
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        let git = ProcessInfo.processInfo.environment["VIOLET_TEST_GIT"] ?? "/usr/bin/git"
        let history = BuildCardHistory(support: root, workspace: work, gitExecutable: URL(fileURLWithPath: git))
        do {
            _ = try VoiceBuildHistory.requireTrackedInstall(nil, package: "freshvoice", bytes: Data("shell output".utf8),
                support: root, history: history, requiresCheckpoint: true)
            throw NSError(domain: "fresh shell install bypassed absent catalog", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { checks += 1 }
        try check(try !VoiceBuildHistory.requireTrackedInstall(nil, package: "external", bytes: Data("external".utf8),
            support: root, history: history), "external fetch without authoring grant remains separate")
        let nativeRoot = root.appendingPathComponent("os-workspace/project-edits/native")
        try BuildCardSource(language: .rust, package: "rustvoice").write("fn main() {}", title: "Rust", caps: [], in: nativeRoot)
        try check(!MacLocalBuildSteps.ready(nativeRoot) && MacLocalBuildSteps.canPrepareNativeSDK(nativeRoot, name: "rustvoice"),
            "registered native source copy needs SDK preparation before compiler")
        for caller in ["emulatorBuilder", "unifiedBuilder"] {
            let roots = VoiceBuildHistory.nativeSDKRoots(caller: caller, activeWorkspace: nativeRoot, ownFolders: [])
            try check(roots == [nativeRoot] && MacLocalBuildSteps.ownedNativeWorkspace(nativeRoot, name: "rustvoice", roots: roots),
                "voice native compiler can prepare only its active authorized workspace")
            try check(!MacLocalBuildSteps.ownedNativeWorkspace(nativeRoot, name: "rustvoice",
                roots: VoiceBuildHistory.nativeSDKRoots(caller: caller, activeWorkspace: work, ownFolders: [nativeRoot])),
                "voice SDK authority never expands to a different root")
        }
        try check(VoiceBuildHistory.nativeSDKRoots(caller: "http", activeWorkspace: nativeRoot, ownFolders: [nativeRoot]).isEmpty,
            "untrusted callers gain no native SDK authority")
        try check(VoiceBuildHistory.nativeSDKRoots(caller: "macChat", activeWorkspace: nativeRoot, ownFolders: [work]) == [work],
            "typed chat keeps its existing SDK authority")
        for caller in ["macChat", "unifiedBuilder", "emulatorBuilder"] {
            try check(VoiceBuildHistory.tracksTools(caller: caller), "trusted voice/typed builder captures history")
        }
        for caller in ["http", "ui", "unknown"] {
            try check(!VoiceBuildHistory.tracksTools(caller: caller), "no broader history grant")
        }
        let sdk = root.appendingPathComponent("phones/fixture/workspace")
        let old = BuildCardSource(language: .python, package: "earlier")
        try old.write("print(0)", title: "Existing", caps: [], in: sdk)
        try fm.createDirectory(at: sdk.appendingPathComponent("apps/example"), withIntermediateDirectories: true)
        guard let voice = BuildCardHistory.VoiceWorkspace(root: sdk, installed: ["occupied"]) else {
            throw NSError(domain: "workspace", code: 1)
        }
        for name in ["voicecount", "occupied", "mod123456789", "imported"] {
            try BuildCardSource(language: .python, package: name).write("print(1)", title: "Count", caps: [], in: sdk)
        }
        try Data("{}".utf8).write(to: sdk.appendingPathComponent("python/imported/.violet-source.json"))
        for name in ["earlier", "occupied", "mod123456789", "imported"] {
            try check(voice.fresh(in: sdk, package: name, title: nil) == nil, "no migration, collision or import adoption")
        }
        try check(voice.fresh(in: work, package: "voicecount", title: nil) == nil, "no alternate root")
        try check(try history.beginToolBuild(workspace: sdk, package: "voicecount") == nil,
                  "registered edits alone cannot create fresh voice projects")
        let fresh = VoiceBuildHistory.$authoring.withValue(voice) {
            VoiceBuildHistory.freshSource(caller: "unifiedBuilder", workspace: sdk, package: "voicecount", title: "Count")
        }
        try check(VoiceBuildHistory.freshSource(caller: "unifiedBuilder", workspace: sdk, package: "voicecount", title: nil) == nil,
                  "worker grant scoped to tool invocation")
        guard let first = try history.beginToolBuild(workspace: sdk, package: "voicecount", fresh: fresh) else {
            throw NSError(domain: "first voice project", code: 1)
        }
        history.cancelToolBuild(first)
        let retry = try history.beginToolBuild(workspace: sdk, package: "voicecount")!
        try check(first.projectID == retry.projectID, "retry keeps allocation")
        let binary = sdk.appendingPathComponent("target/program")
        try fm.createDirectory(at: binary.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("voice one".utf8).write(to: binary)
        // An existing unregistered workspace package cannot be adopted as new.
        // Inkling must stop before either delivery route sees a program.
        let prior = try BuildCardHistory.capture(old, in: sdk)
        do {
            _ = try VoiceBuildHistory.checkpointLocal(prior, scope: voice, title: "Existing",
                artifact: binary, history: history, toolchain: "fixture")
            throw NSError(domain: "Inkling returned an untracked install candidate", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { checks += 1 }
        let firstReceipt = try history.completeToolBuild(retry, artifact: binary, toolchain: "fixture")
        let gitHistory = try ProjectHistory(root: root.appendingPathComponent("project-history/git"),
            gitExecutable: URL(fileURLWithPath: git), writableRoots: [work])
        try check(try gitHistory.revisions(projectID: first.projectID).map(\.commit) == [firstReceipt.checkpoint],
                  "first verified voice build made a real Git commit")
        let firstOutput = PreviewToolBuild(buildID: firstReceipt.buildID, projectID: firstReceipt.projectID,
            package: firstReceipt.package, checkpoint: firstReceipt.checkpoint, artifactSHA256: firstReceipt.artifactSHA256,
            workspace: sdk, artifact: binary)
        try check(try VoiceBuildHistory.requireTrackedInstall(firstOutput, package: firstReceipt.package,
            bytes: Data(contentsOf: binary), support: root, history: history, requiresCheckpoint: true),
            "fresh cloud registration satisfies the registered install guard")
        do {
            _ = try VoiceBuildHistory.requireTrackedInstall(nil, package: "otherfresh", bytes: Data("shell output".utf8),
                support: root, history: history, requiresCheckpoint: true)
            throw NSError(domain: "fresh shell install bypassed existing catalog", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { checks += 1 }
        let originalVoice = try history.projectForBuild(buildID: retry.id)
        try check(originalVoice.creation == .original && originalVoice.installedRevisions.isEmpty,
                  "build is a new local project, not an install")
        let edited = sdk.appendingPathComponent("python/voicecount/main.py")
        try Data("print(2)".utf8).write(to: edited)
        let next = try history.beginToolBuild(workspace: sdk, package: "voicecount")!
        try Data("voice two".utf8).write(to: binary)
        let nextReceipt = try history.completeToolBuild(next, artifact: binary, toolchain: "fixture")
        try check(nextReceipt.projectID == first.projectID && nextReceipt.checkpoint != firstReceipt.checkpoint &&
                  (try gitHistory.revisions(projectID: first.projectID)).count == 2, "one project across edits")
        let rust = BuildCardSource(language: .rust, package: "voicerust")
        try rust.write("fn main() {}", title: "Count", caps: [], in: sdk)
        let rustInputs = try BuildCardHistory.capture(rust, in: sdk)
        let local = try VoiceBuildHistory.checkpointLocal(rustInputs, scope: voice, title: "Count",
            artifact: binary, history: history, toolchain: "fixture")
        try check(local.projectID != first.projectID, "Inkling creates independent Rust history")
        try check(try VoiceBuildHistory.requireTrackedInstall(local, package: "voicerust", bytes: Data(contentsOf: binary),
            support: root, history: history), "fresh captured Inkling registration satisfies the same install guard")
        do {
            _ = try VoiceBuildHistory.requireTrackedInstall(local, package: "voicerust", bytes: Data("swapped".utf8),
                support: root, history: history, requiresCheckpoint: true)
            throw NSError(domain: "changed Inkling artifact accepted for approval", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { checks += 1 }
        let nativeCopies = root.appendingPathComponent("registered-native-copies")
        try fm.createDirectory(at: nativeCopies, withIntermediateDirectories: true)
        let registeredRust = try history.nativeSource(identity: local.projectID.uuidString, editableRoot: nativeCopies)!
        try check(!MacLocalBuildSteps.ready(registeredRust.workspace) &&
            MacLocalBuildSteps.canPrepareNativeSDK(registeredRust.workspace, name: "voicerust") &&
            MacLocalBuildSteps.ownedNativeWorkspace(registeredRust.workspace, name: "voicerust",
                roots: VoiceBuildHistory.nativeSDKRoots(caller: "unifiedBuilder", activeWorkspace: registeredRust.workspace, ownFolders: [])),
            "actual registered Rust edit copy reaches SDK preparation without widening authority")
        try Data("fn main(){println!(\"changed\");}".utf8).write(to: sdk.appendingPathComponent(rust.entry))
        do {
            _ = try VoiceBuildHistory.checkpointLocal(rustInputs, scope: voice, title: "Count",
                artifact: binary, history: history, toolchain: "fixture")
            throw NSError(domain: "accepted changed source", code: 1)
        } catch BuildCardHistory.Failure.changedSource {}
        try check(try gitHistory.revisions(projectID: local.projectID).count == 1, "no commit for changed inputs")
        let replaced = root.appendingPathComponent("previous")
        try fm.moveItem(at: sdk, to: replaced)
        try old.write("print(0)", title: "Existing", caps: [], in: sdk)
        try BuildCardSource(language: .python, package: "another").write("print(3)", title: "Count", caps: [], in: sdk)
        try check(voice.fresh(in: sdk, package: "another", title: nil) == nil, "replaced workspace loses authority")
        let original = UUID()
        let project = try history.prepare(buildID: original, title: "Mint", proposedPackage: "minttally", language: .python)
        let source = BuildCardSource(language: .python, package: project.packageName)
        let seed = work.appendingPathComponent("seed")
        try source.write("import violet\nstep = 5", title: "Mint", caps: [], in: seed)
        let artifact = seed.appendingPathComponent("target/program")
        try fm.createDirectory(at: artifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("old artifact".utf8).write(to: artifact)
        let oldReceipt = try history.record(buildID: original, title: "Mint", snapshot: BuildCardHistory.capture(source, in: seed), artifact: artifact, toolchain: "fixture")
        try history.recordInstalled(buildID: original, device: "lagging")
        var transferCalls = 0
        func installIfVerified(_ proof: PreviewToolBuild?, package: String, bytes: Data) throws {
            try VoiceBuildHistory.requireTrackedInstall(proof, package: package, bytes: bytes, support: root, history: history)
            transferCalls += 1
        }
        // The actual failing route: a shell produced a new artifact, then called
        // install without managed apps.build. No checkpoint can be inferred later.
        do {
            try installIfVerified(nil, package: project.packageName, bytes: Data("shell result".utf8))
            throw NSError(domain: "untracked registered install was dispatched", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { }
        try check(transferCalls == 0 && history.projectForBuild(buildID: original).successfulCheckpoints.count == 1,
                  "shell build then install is rejected before transfer and cannot fabricate history")
        try check(try !VoiceBuildHistory.requireTrackedInstall(nil, package: "mod123456789", bytes: Data("external copy".utf8),
            support: root, history: history), "unregistered external copy remains separate from original project")
        let editRoot = root.appendingPathComponent("os-workspace")
        try fm.createDirectory(at: editRoot, withIntermediateDirectories: true)
        let editable = try history.nativeSource(identity: project.id.uuidString, editableRoot: editRoot)!
        try Data("import violet\nstep = 10".utf8).write(to: editable.workspace.appendingPathComponent(source.entry))
        let selectedAgain = try history.nativeSource(identity: project.id.uuidString, editableRoot: editRoot)!
        try check(selectedAgain.project.id == editable.project.id && selectedAgain.workspace == editable.workspace &&
            selectedAgain.files[source.entry] == Data("import violet\nstep = 10".utf8),
            "selected voice source lookup preserves the exact workspace and pending edit compiled by routing")
        let ticket = try history.beginToolBuild(workspace: editable.workspace, package: project.packageName)!
        let outputFile = editable.workspace.appendingPathComponent("target/program")
        try fm.createDirectory(at: outputFile.deletingLastPathComponent(), withIntermediateDirectories: true)
        let bytes = Data("new compiled artifact fixture".utf8); try bytes.write(to: outputFile)
        let receipt = try history.completeToolBuild(ticket, artifact: outputFile, toolchain: "fixture")
        let priorDigest = oldReceipt.twinProgramSHA256 ?? oldReceipt.artifactSHA256
        try check(try history.retryReceipt(package: receipt.package, phone: "lagging", installedDigest: priorDigest, bytes: bytes).buildID == receipt.buildID, "retry the newer exact build for an older installed version")
        for (peer, digest, payload) in [("other", priorDigest, bytes), ("lagging", String(repeating: "0", count: 64), bytes), ("lagging", priorDigest, Data("wrong".utf8))] {
            do {
                _ = try history.retryReceipt(package: receipt.package, phone: peer, installedDigest: digest, bytes: payload)
                throw NSError(domain: "accepted mismatched retry", code: 1)
            } catch BuildCardHistory.Failure.staleBuild {}
        }
        try check(try history.projectForBuild(buildID: original).installedRevisions["lagging"] == oldReceipt.checkpoint, "lookup does not claim success")
        let after = try history.projectForBuild(buildID: receipt.buildID)
        try check(after.id == project.id && after.successfulCheckpoints.count == 2, "voice edit adds exactly one checkpoint on existing project")
        do { _ = try history.completeToolBuild(ticket, artifact: outputFile, toolchain: "fixture"); throw NSError(domain: "duplicate completion accepted", code: 1) }
        catch BuildCardHistory.Failure.staleBuild { }
        try check(try history.projectForBuild(buildID: receipt.buildID).successfulCheckpoints.count == 2, "duplicate completion adds no checkpoint")
        let output = PreviewToolBuild(buildID: receipt.buildID, projectID: receipt.projectID, package: receipt.package,
            checkpoint: receipt.checkpoint, artifactSHA256: receipt.artifactSHA256, workspace: editable.workspace, artifact: outputFile)
        try installIfVerified(output, package: project.packageName, bytes: bytes)
        try check(transferCalls == 1, "structured app_source and managed build recover the install path")
        let copy = try history.prepare(buildID: UUID(), title: "External copy", proposedPackage: "mintcopy", language: .python)
        do {
            try installIfVerified(output, package: copy.packageName, bytes: bytes)
            throw NSError(domain: "copy reused original project proof", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { }
        try check(transferCalls == 1 && copy.id != project.id, "registered external copy cannot reuse original project's receipt")
        do {
            try installIfVerified(output, package: project.packageName, bytes: Data("changed after compile".utf8))
            throw NSError(domain: "changed payload dispatched", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { }
        try check(transferCalls == 1, "source proof cannot install another artifact")
        try check(try !VoiceBuildHistory.recordConfirmedInstall(nil, package: receipt.package, bytes: bytes, confirmed: true, before: "phone", after: "phone", history: history), "missing build proof never guesses the latest project")
        let mixed = PreviewToolBuild(buildID: output.buildID, projectID: output.projectID, package: output.package,
            checkpoint: after.successfulCheckpoints.first(where: { $0 != output.checkpoint })!,
            artifactSHA256: output.artifactSHA256, workspace: output.workspace, artifact: output.artifact)
        // Streaming supplies the digest of the opened bundle instead of a second copy of its bytes.
        try check(try VoiceBuildHistory.requireTrackedInstall(output, package: receipt.package, bytes: nil,
            bundleSHA256: receipt.artifactSHA256, support: root, history: history), "streamed artifact matches the receipt")
        for (proof, digest) in [(mixed, receipt.artifactSHA256), (output, String(repeating: "0", count: 64))] {
            do {
                _ = try VoiceBuildHistory.requireTrackedInstall(proof, package: receipt.package, bytes: nil,
                    bundleSHA256: digest, support: root, history: history)
                throw NSError(domain: "streamed artifact accepted a different checkpoint or digest", code: 1)
            } catch VoiceBuildHistory.Failure.managedBuildRequired { checks += 1 }
        }
        try check(try !VoiceBuildHistory.recordConfirmedInstall(mixed, package: receipt.package, bytes: bytes,
            confirmed: true, before: "phone", after: "phone", history: history), "a real checkpoint from a different build cannot be substituted")
        do {
            try installIfVerified(mixed, package: project.packageName, bytes: bytes)
            throw NSError(domain: "mixed revision dispatched", code: 1)
        } catch VoiceBuildHistory.Failure.managedBuildRequired { }
        let wrongProject = PreviewToolBuild(buildID: output.buildID, projectID: UUID(), package: output.package,
            checkpoint: output.checkpoint, artifactSHA256: output.artifactSHA256, workspace: output.workspace, artifact: output.artifact)
        try check(try !VoiceBuildHistory.recordConfirmedInstall(wrongProject, package: receipt.package, bytes: bytes, confirmed: true, before: "phone", after: "phone", history: history), "receipt cannot be redirected to another project")
        try check(try !VoiceBuildHistory.recordConfirmedInstall(output, package: receipt.package, bytes: bytes, confirmed: false, before: "phone", after: "phone", history: history), "failed transfer never marks installed")
        try check(try !VoiceBuildHistory.recordConfirmedInstall(output, package: receipt.package, bytes: Data("wrong".utf8), confirmed: true, before: "phone", after: "phone", history: history), "different bytes rejected")
        try check(try !VoiceBuildHistory.recordConfirmedInstall(output, package: receipt.package, bytes: bytes, confirmed: true, before: "phone", after: "other", history: history), "changed device rejected")
        try check(try VoiceBuildHistory.recordConfirmedInstall(output, package: receipt.package, bytes: bytes, confirmed: true, before: "preview", after: "preview", history: history), "Preview acknowledged independently")
        try check(try history.projectForBuild(buildID: receipt.buildID).installedRevisions["phone"] == nil, "Preview proof never marks physical phone installed")
        try check(try VoiceBuildHistory.recordConfirmedInstall(output, package: receipt.package, bytes: bytes, confirmed: true, before: "phone", after: "phone", history: history), "exact physical install acknowledged")
        _ = try VoiceBuildHistory.recordConfirmedInstall(output, package: receipt.package, bytes: bytes, confirmed: true, before: "phone", after: "phone", history: history)
        let final = try history.projectForBuild(buildID: receipt.buildID)
        try check(final.installedRevisions["phone"] == receipt.checkpoint && final.installedRevisions["preview"] == receipt.checkpoint && final.successfulCheckpoints.count == 2, "duplicate install receipt is idempotent; device pointers stay distinct")
        let meld = [("meld", "Meld"), ("meldnova26", "Meld Neon")]
        let frame = ["status": "ok", "packageName": "meldnova26"]
        let inventory = meld + [("minttally", "Mint Tally")]
        for sentinel in ["home", "apps"] {
            let response = ["status": "ok", "packageName": sentinel]
            let home = VoiceAppEdit.foreground(response, apps: inventory)
            try check(home == .home && home?.package == nil, "unlocked Home has no implicit app")
            try check(VoiceAppEdit.selected("minttally", installed: inventory.map { $0.0 }) &&
                      VoiceAppEdit.permits("minttally", front: home?.package, listed: ["minttally"]), "named Home edit")
            try check(!VoiceAppEdit.permits("minttally", front: home?.package, listed: ["meld"]), "no lookup for this target")
            for status in ["locked", "unavailable", "denied"] {
                try check(VoiceAppEdit.foreground(["status": status, "packageName": sentinel], apps: inventory) == nil,
                          "an error cannot authorize Home")
            }
        }
        try check(VoiceAppEdit.foreground(frame, apps: meld + [meld[1]]) == nil, "ambiguous is not Home")
        try check(VoiceAppEdit.foreground(frame, apps: meld)?.package == "meldnova26", "active fork retained")
        let neon = VoiceAppEdit.screen(frame, apps: meld)
        try check(neon?.package == "meldnova26" && neon?.title == "Meld Neon", "active fork")
        try check(VoiceAppEdit.screen(["status": "unavailable"], apps: meld) == nil, "locked or no front")
        try check(VoiceAppEdit.screen(frame, apps: meld + [meld[1]]) == nil, "duplicate inventory")
        var shot = ["status": "ok", "scope": "phone_display", "packageName": "display", "imageBase64": "AQ=="]
        try check(VoiceAppEdit.display(shot, before: "meldnova26", after: "meldnova26") == Data([1]), "same app")
        try check(VoiceAppEdit.display(shot, before: "meldnova26", after: "meld") == nil, "no stale screen")
        for status in ["denied", "revoked", "locked", "unavailable"] {
            shot["status"] = status
            try check(VoiceAppEdit.display(shot, before: "meldnova26", after: "meldnova26") == nil, "no protected screen")
        }
        try check(VoiceAppEdit.permits("meldnova26", front: "meldnova26", listed: []) &&
                  !VoiceAppEdit.permits("meld", front: "meldnova26", listed: []) &&
                  VoiceAppEdit.permits("meld", front: "meldnova26", listed: ["meld"]), "another app needs a live lookup")
        let installed = meld.map { $0.0 }
        try check(VoiceAppEdit.selected("meldnova26", installed: installed) &&
                  VoiceAppEdit.selected("meld", installed: installed), "model can choose current or different exact ID")
        try check(!VoiceAppEdit.selected("Meldne", installed: installed) &&
                  !VoiceAppEdit.selected("meld", installed: installed + ["meld"]), "partial or duplicate refused")
        try check(try history.installedVoiceProject(package: "meldnova26", phone: "phone",
            digest: receipt.artifactSHA256, confirmedPromotion: false) == nil, "USB copy has no project proof")
        try check(!VoiceAppEdit.permits("meldnova26", front: nil, listed: []) &&
                  !VoiceAppEdit.permits("meld", front: nil, listed: []) &&
                  VoiceAppEdit.permits("meld", front: nil, listed: ["meld"]),
                  "a changed capture authorizes neither implicit target, but an explicit listed app remains available")
        let attempt = UUID()
        try check(VoiceAppEdit.canTransfer(attempt, active: attempt, cancelled: false),
                  "a live build may send after asynchronous preparation")
        try check(!VoiceAppEdit.canTransfer(attempt, active: attempt, cancelled: true) &&
                  !VoiceAppEdit.canTransfer(attempt, active: nil, cancelled: nil) &&
                  !VoiceAppEdit.canTransfer(attempt, active: UUID(), cancelled: false),
                  "no delayed app transfer after cancellation, completion or replacement")
        try check(VoiceAppEdit.canTransfer(nil, active: nil, cancelled: nil),
                  "ordinary non-builder delivery keeps its independent checks")
        let turn = VoiceAppEdit.Request(turn: 7, peer: "phone", words: "Update this app")
        try check(turn.matches(turn: 7, peer: "phone", selected: "phone"), "same phone and turn")
        try check(!turn.matches(turn: 8, peer: "phone", selected: "phone") &&
                  !turn.matches(turn: 7, peer: "other", selected: "phone") &&
                  !turn.matches(turn: 7, peer: "phone", selected: nil), "reject stale turn, peer and selection")
        let owned = try history.installedVoiceProject(package: receipt.package, phone: "phone",
            digest: receipt.artifactSHA256, confirmedPromotion: false)
        try check(owned?.id == project.id, "exact installed artifact selects original")
        let target = VoiceAppEdit.Target(peer: "phone", project: project.id, package: receipt.package,
            folder: editable.workspace, language: "python", title: "Mint", original: receipt.package,
            originalDigest: receipt.artifactSHA256, base: "base")
        try target.verifyDestination(base: "base", originalDigests: [receipt.artifactSHA256],
            destinationDigests: [receipt.artifactSHA256], outputCheckpoint: output.checkpoint, history: history)
        for (base, digests) in [("other", [receipt.artifactSHA256]), ("base", [] as [String])] {
            try stale { try target.verifyDestination(base: base, originalDigests: digests,
                destinationDigests: digests, outputCheckpoint: output.checkpoint, history: history) }
        }
        try check(try target.sourceDirectory(output, data: bytes) == editable.workspace.appendingPathComponent(source.directory),
            "physical validator uses selected source, not the handset workspace")
        do {
            _ = try target.sourceDirectory(wrongProject, data: bytes)
            throw NSError(domain: "validator accepted different project", code: 1)
        } catch BuildCardHistory.Failure.staleBuild { checks += 1 }
        let staged = try target.stage(output, in: work)
        try check(try Data(contentsOf: staged) == bytes, "verified output staged for handset")
        try check(target.matches(output, data: bytes) && !target.matches(wrongProject, data: bytes) &&
                  !target.matches(output, data: Data("altered".utf8)), "host-issued program required")
        try check(!target.accepts(peer: "phone", selected: "phone", name: "other") &&
                  !target.accepts(peer: "other", selected: "other", name: receipt.package), "wrong app or handset refused")
        for (peer, digest, promoted) in [("other", receipt.artifactSHA256, false),
                                         ("phone", String(repeating: "0", count: 64), true),
                                         ("phone", "", false)] {
            do {
                _ = try history.installedVoiceProject(package: receipt.package, phone: peer,
                                                       digest: digest, confirmedPromotion: promoted)
                throw NSError(domain: "unverified ownership", code: 1)
            } catch BuildCardHistory.Failure.staleBuild { checks += 1 }
        }
        try check(try history.installedVoiceProject(package: receipt.package, phone: "other",
            digest: receipt.artifactSHA256, confirmedPromotion: true)?.id == project.id, "physical promotion and exact build")
        try check(try history.installedVoiceProject(package: "unrelated", phone: "phone",
            digest: receipt.artifactSHA256, confirmedPromotion: true) == nil, "no package guessing")
        let selectedInputs = try BuildCardHistory.capture(source, in: editable.workspace)
        let selectedLocal = try VoiceBuildHistory.checkpointLocal(selectedInputs, scope: voice, title: "Mint",
            artifact: outputFile, history: history, toolchain: "fixture")
        try check(selectedLocal.workspace == editable.workspace && selectedLocal.projectID == project.id,
            "Inkling checkpoints the selected project workspace and preserves identity")
        try check(target.matches(selectedLocal, data: bytes), "selected Inkling output passes physical install binding")
        try originalForeground(history, root: root)
        try pendingImport(history, root: root)
        print("VoiceBuildHistoryHost: \(checks) checks passed")
    }

    static func pendingImport(_ history: BuildCardHistory, root: URL) throws {
        let fm = FileManager.default
        let scratch = root.appendingPathComponent("pending-chat/scratch")
        let package = "mod998abcdef", original = "nestedgame"
        let digest = String(repeating: "b", count: 64)
        let folder = scratch.appendingPathComponent("projects/" + package)
        let leaf = folder.appendingPathComponent("apps/" + package)
        let nested = leaf.appendingPathComponent("client/scene.rs")
        try fm.createDirectory(at: nested.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("fn main() {}".utf8).write(to: nested)
        let marker = ["originalPackage": original, "originalArtifactSHA256": digest, "title": "Nested Mod",
                      "privateDerivative": "true", "package": package]
        try JSONEncoder().encode(marker).write(to: leaf.appendingPathComponent(".violet-mod.json"))
        try history.prepareMod(workspace: folder, leaf: leaf, package: package, original: original,
            title: "Nested Mod", origin: .init(attribution: "fixture", repository: "fixture/nested",
                release: "v1", sourceRevision: digest), parentWorkspace: nil, requiresPreparation: true)
        guard let pending = try history.pendingMod(identity: package, chatScratch: scratch) else {
            throw BuildCardHistory.Failure.missingSource
        }
        let source = VoiceAppEdit.Source(pending)
        try check(source.package == package && source.folder.path == folder.path && source.checkpoint == nil &&
                  source.language == "undetermined", "voice can describe pending source without inventing language")
        try check(try history.pendingModCandidates(original: original, sourceDigest: digest,
            chatScratch: scratch).map(\.id) == [source.project], "voice retry reuses the exact pending import")
        let target = VoiceAppEdit.Target(peer: "phone", project: source.project, package: source.package,
            folder: source.folder, language: source.language, title: source.title,
            original: original, originalDigest: digest, base: "base")
        try target.verifyDestination(base: "base", originalDigests: [digest], destinationDigests: [],
                                     outputCheckpoint: "not-built", history: history)
        try stale {
            try target.verifyDestination(base: "base", originalDigests: [digest], destinationDigests: [digest],
                                         outputCheckpoint: "not-built", history: history)
        }
        try BuildCardSource(language: .rust, package: package).write("fn main() {}", title: source.title,
            caps: [], in: folder)
        guard let build = try history.beginToolBuild(workspace: folder, package: package) else {
            throw BuildCardHistory.Failure.missingSource
        }
        let artifact = folder.appendingPathComponent("target/program")
        try fm.createDirectory(at: artifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        let bytes = Data("compiled nested game".utf8)
        try bytes.write(to: artifact)
        let receipt = try history.completeToolBuild(build, artifact: artifact, toolchain: "fixture")
        let output = PreviewToolBuild(buildID: receipt.buildID, projectID: receipt.projectID, package: package,
            checkpoint: receipt.checkpoint, artifactSHA256: receipt.artifactSHA256,
            workspace: folder, artifact: artifact)
        try check(target.matches(output, data: bytes), "pending voice target accepts only its reserved project receipt")
        try check(try target.sourceDirectory(output, data: bytes).path == leaf.path,
                  "pending target resolves prepared source only after matching the registered output")
        try check(try history.projectForBuild(buildID: receipt.buildID).creation == .fork,
                  "pending voice import registers as a private derivative on first build")
    }

    static func stale(_ body: () throws -> Void) throws {
        do { try body() } catch BuildCardHistory.Failure.staleBuild { checks += 1; return }
        throw NSError(domain: "unverified fork destination accepted", code: 1)
    }

    static func originalForeground(_ history: BuildCardHistory, root: URL) throws {
        let original = "west3d", digest = String(repeating: "a", count: 64), package = "mod123abcdef"
        let scratch = root.appendingPathComponent("west-chat/scratch")
        func register(_ name: String) throws {
            let staged = scratch.appendingPathComponent("projects/" + name)
            let source = BuildCardSource(language: .c, package: name, layout: .west3d)
            for path in source.requiredPaths {
                let url = staged.appendingPathComponent(path)
                try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                try Data(path.utf8).write(to: url)
            }
            let leaf = staged.appendingPathComponent(source.directory)
            let marker = ["originalPackage": original, "originalArtifactSHA256": digest, "title": "West Mod",
                          "privateDerivative": "true", "package": name]
            try JSONEncoder().encode(marker).write(to: leaf.appendingPathComponent(".violet-mod.json"))
            try history.registerMod(workspace: staged, leaf: leaf, package: name, original: original, title: "West Mod",
                origin: .init(attribution: "fixture", repository: "fixture/west", release: nil, sourceRevision: digest),
                parentWorkspace: nil)
        }
        try register(package)
        let editable = root.appendingPathComponent("west-edit")
        try FileManager.default.createDirectory(at: editable, withIntermediateDirectories: true)
        guard let source = try history.nativeSource(identity: package, editableRoot: editable, chatScratch: scratch)
        else { throw BuildCardHistory.Failure.missingSource }
        func build(_ value: String) throws -> BuildCardHistory.Receipt {
            try Data(value.utf8).write(to: source.workspace.appendingPathComponent(source.primaryPath))
            guard let ticket = try history.beginToolBuild(workspace: source.workspace, package: package)
            else { throw BuildCardHistory.Failure.missingSource }
            let file = source.workspace.appendingPathComponent("fixture.vbdl")
            try Data(("VBDL1\0\0\0" + value).utf8).write(to: file)
            return try history.completeToolBuild(ticket, artifact: file, toolchain: "fixture")
        }
        let first = try build("first"), old = first.artifactSHA256
        let initial = VoiceAppEdit.Target(peer: "phone", project: first.projectID, package: package, folder: source.workspace,
            language: "c", title: "West Mod", original: original, originalDigest: digest, base: "base", phoneOnly: true)
        func bind(_ target: VoiceAppEdit.Target, _ hashes: [String], checkpoint: String? = nil) throws -> VoiceAppEdit.Target {
            var copy = target
            try copy.bindInstalledFork(digests: hashes, sourceCheckpoint: checkpoint ?? first.checkpoint, history: history)
            return copy
        }
        func verify(_ target: VoiceAppEdit.Target, _ hashes: [String], _ current: String, original: [String]? = nil) throws {
            try target.verifyDestination(base: "base", originalDigests: original ?? [digest], destinationDigests: hashes,
                                         outputCheckpoint: current, history: history)
        }
        try verify(initial, [], first.checkpoint)
        try stale { try verify(initial, [old], first.checkpoint) }
        try stale { _ = try bind(initial, [old]) } // No install receipt on this phone.
        try history.recordInstalled(buildID: first.buildID, device: "other")
        try stale { _ = try bind(initial, [old]) }
        try history.recordInstalled(buildID: first.buildID, device: "phone")
        for hashes in [[], [digest], [old, old]] { try stale { _ = try bind(initial, hashes) } }
        try stale { _ = try bind(initial, [old], checkpoint: "stale") }
        let unrelated = VoiceAppEdit.Target(peer: "phone", project: first.projectID, package: package,
            folder: source.workspace, language: "c", title: "West Mod", original: "dead-west",
            originalDigest: digest, base: "base", phoneOnly: true)
        try stale { _ = try bind(unrelated, [old]) }
        let pinned = try bind(initial, [old])
        let second = try build("second")
        try check(second.projectID == first.projectID && second.checkpoint != first.checkpoint, "same fork advanced")
        try verify(pinned, [old], second.checkpoint)
        for hashes in [[], [digest], [old, old]] { try stale { try verify(pinned, hashes, second.checkpoint) } }
        try stale { try verify(pinned, [old], first.checkpoint) }
        try stale { try verify(pinned, [old], second.checkpoint, original: [old]) }
        try stale { try verify(pinned, [old], second.checkpoint, original: [digest, digest]) }
        try stale { _ = try bind(initial, [old]) }
        try register("mod456abcdef")
        try stale { try verify(pinned, [old], second.checkpoint) }
        try history.recordInstalled(buildID: second.buildID, device: "phone")
        try stale { _ = try bind(initial, [second.artifactSHA256], checkpoint: second.checkpoint) }
    }
}
