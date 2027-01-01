import Foundation

@main enum BuildCardHistoryHost {
    struct Failed: Error { let message: String }
    static let fm = FileManager.default
    static func check(_ value: @autoclosure () throws -> Bool, _ message: String) throws {
        if try !value() { throw Failed(message: message) }
    }
    static func rejected(_ message: String, _ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw Failed(message: message)
    }
    static func main() throws {
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("card-history-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("mac-builds")
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        let helper = BuildCardHistory(support: root, workspace: workspace, gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        // The capability validator returns realpath (/private/tmp), while Foundation
        // standardizes the checkout and the ticket workspace to /tmp.
        let checkout = URL(fileURLWithPath: "/private/tmp/card-checkout-" + UUID().uuidString)
        defer { try? fm.removeItem(at: checkout) }
        let projectFolder = checkout.appendingPathComponent("trainer")
        let app = projectFolder.appendingPathComponent("apps/trainer")
        try fm.createDirectory(at: app.appendingPathComponent("src"), withIntermediateDirectories: true)
        try Data("[package]\nname = \"trainer\"\n".utf8).write(to: app.appendingPathComponent("Cargo.toml"))
        try Data("fn main() {}".utf8).write(to: app.appendingPathComponent("src/main.rs"))
        let intent = BuildCardHistory.freshSource(in: projectFolder, package: "trainer",
            work: checkout.standardizedFileURL, scratch: root, title: "Trainer")
        guard let ticket = try helper.beginToolBuild(workspace: projectFolder, package: "trainer", fresh: intent)
        else { throw Failed(message: "checkout build lost its registration") }
        helper.cancelToolBuild(ticket)
        let ownerChoice = AppLanguagePolicy.requested(in: "Make a new C app called Coral Tap for Violet Preview.")
        let coral = try helper.prepareCard(buildID: UUID(), title: "Coral Tap", proposedPackage: "coraltap",
            brief: "A C tap counter that starts at zero", replacing: nil, liveLanguage: nil,
            reservedPackages: [], requestedLanguage: ownerChoice)
        try check(coral.language == .c, "preserve owner choice across a paraphrased proposal")
        let firstID = UUID(), otherID = UUID(), retryID = UUID()
        let first = try helper.prepare(buildID: firstID, title: "Counter", proposedPackage: "counter", language: .python)
        let other = try helper.prepare(buildID: otherID, title: "Counter", proposedPackage: "counter", language: .python)
        try check(first.id != other.id && first.packageName != other.packageName, "same title allocates a distinct project and package before generation")
        let retry = try helper.prepare(buildID: retryID, title: "Counter", proposedPackage: "counter", language: .python, previousBuildID: firstID)
        try check(retry.id == first.id && retry.packageName == first.packageName, "explicit retry keeps existing UUID and package")
        let reserved = try helper.prepare(buildID: UUID(), title: "Settings", proposedPackage: "settings", language: .rust, reservedPackages: ["settings"])
        try check(reserved.packageName != "settings", "fresh app cannot replace an existing authored or installed package")
        let old = try helper.prepare(buildID: UUID(), title: "Legacy", proposedPackage: "legacy", language: .python, previousBuildID: UUID(), reservedPackages: ["legacy"])
        try check(old.packageName == "legacy", "explicit legacy retry preserves its existing package")
        try rejected("retry changed its existing source language") {
            _ = try helper.prepare(buildID: UUID(), title: "Counter", proposedPackage: first.packageName, language: .rust, previousBuildID: firstID)
        }
        // Restart between allocation and checkpoint. A matching title and an
        // occupied workspace must never divert retry to a fresh project.
        let failedID = UUID()
        let failed = try helper.prepare(buildID: failedID, title: "Larch Count", proposedPackage: "larchcount", language: .rust)
        let restarted = BuildCardHistory(support: root, workspace: workspace, gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        let againID = UUID()
        let again = try restarted.prepareCard(buildID: againID, title: "Larch Count", proposedPackage: "larchcount",
            brief: "One green Add one button", replacing: failedID.uuidString, liveLanguage: nil, reservedPackages: ["larchcount"])
        try check(!restarted.hasReceipt(buildID: failedID) && again.id == failed.id && again.packageName == "larchcount",
                  "saved failed card keeps its allocation without a live job or receipt")
        let chained = try restarted.prepareCard(buildID: UUID(), title: "Larch Count", proposedPackage: "larchcount",
            brief: "One green Add one button", replacing: againID.uuidString, liveLanguage: nil, reservedPackages: ["larchcount"])
        try check(chained.id == failed.id, "retry of a retry follows the persisted allocation")
        let restoredOther = try restarted.prepareCard(buildID: UUID(), title: "Counter", proposedPackage: "counter",
            brief: "Add one", replacing: otherID.uuidString, liveLanguage: nil, reservedPackages: ["counter"])
        try check(restoredOther.id == other.id && restoredOther.packageName == other.packageName && restoredOther.language == .python,
                  "saved card recovers its generated package and language despite an identical title")
        let unknown = try restarted.prepareCard(buildID: UUID(), title: "Calendar", proposedPackage: "calendar",
            brief: "Add one", replacing: UUID().uuidString, liveLanguage: nil, reservedPackages: ["calendar"])
        try check(unknown.packageName != "calendar", "a title alone cannot claim an occupied legacy package")
        let folder = workspace.appendingPathComponent("first-build")
        let source = BuildCardSource(language: .python, package: first.packageName)
        try source.write("import violet\ncount = 1", title: "Counter", caps: [], in: folder)
        let inputs = try BuildCardHistory.capture(source, in: folder)
        let artifact = folder.appendingPathComponent("target/counter")
        try fm.createDirectory(at: artifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("compiled-one".utf8).write(to: artifact)
        let receipt = try helper.record(buildID: firstID, title: "Counter", snapshot: inputs, artifact: artifact, toolchain: "bundled-toolchain-sha256")
        try check(helper.hasReceipt(buildID: firstID), "successful build receipt is durable")
        // The handset Twin hashes /apps/NAME after transport decompression and VMF1 separation.
        let vmfID = UUID()
        let vmfProject = try helper.prepare(buildID: vmfID, title: "Manifest counter", proposedPackage: "vmfcounter", language: .python)
        let vmfFolder = workspace.appendingPathComponent("manifest-build")
        let vmfSource = BuildCardSource(language: .python, package: vmfProject.packageName)
        try vmfSource.write("print(1)", title: "Manifest counter", caps: [], in: vmfFolder)
        let vmfInputs = try BuildCardHistory.capture(vmfSource, in: vmfFolder)
        let vmfArtifact = vmfFolder.appendingPathComponent("target/program")
        try fm.createDirectory(at: vmfArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        let mounted = Data("#!/bin/python3\nprint(1)\n".utf8), permissions = Data("data: count\n".utf8)
        var envelope = mounted + permissions
        var permissionLength = UInt16(permissions.count).littleEndian
        withUnsafeBytes(of: &permissionLength) { envelope.append(contentsOf: $0) }
        envelope.append(Data("VMF1".utf8))
        try envelope.write(to: vmfArtifact)
        let vmfReceipt = try helper.record(buildID: vmfID, title: "Manifest counter", snapshot: vmfInputs, artifact: vmfArtifact, toolchain: "fixture")
        try helper.recordInstalled(buildID: vmfID, device: "phone")
        try check(vmfReceipt.twinProgramSHA256 != vmfReceipt.artifactSHA256, "receipt keeps full artifact and mounted identity distinct")
        var legacyJSON = try JSONSerialization.jsonObject(with: JSONEncoder().encode(vmfReceipt)) as! [String: Any]
        legacyJSON.removeValue(forKey: "twinProgramSHA256")
        legacyJSON.removeValue(forKey: "phoneBundleSHA256")
        let legacyReceipt = try JSONDecoder().decode(BuildCardHistory.Receipt.self, from: JSONSerialization.data(withJSONObject: legacyJSON))
        try check(legacyReceipt.twinProgramSHA256 == nil && legacyReceipt.artifactSHA256 == vmfReceipt.artifactSHA256,
            "legacy receipt decodes without inventing a mounted digest")

        let twinHash = vmfReceipt.twinProgramSHA256!
        try check(try helper.installedVoiceProject(package: vmfProject.packageName, phone: "phone", digest: twinHash, confirmedPromotion: false)?.id == vmfProject.id,
            "mounted program digest resolves only the acknowledged exact current project")
        let phoneBundle = try EmulatorVBDL1.packSingleApp(name: vmfProject.packageName, binaryData: Data(contentsOf: vmfArtifact))
        try check(vmfReceipt.phoneBundleSHA256 == AppBundleDelivery.hash(phoneBundle), "receipt binds deterministic phone bundle")
        var oldJSON = try JSONSerialization.jsonObject(with: JSONEncoder().encode(vmfReceipt)) as! [String: Any]
        oldJSON.removeValue(forKey: "phoneBundleSHA256")
        let oldFile = root.appendingPathComponent("project-history/builds/" + vmfID.uuidString.lowercased() + ".json")
        try JSONSerialization.data(withJSONObject: oldJSON).write(to: oldFile, options: .atomic)
        try helper.recordInstalled(buildID: vmfID, device: "phone", artifact: envelope)
        let updated = try JSONDecoder().decode(BuildCardHistory.Receipt.self, from: Data(contentsOf: oldFile))
        try check(updated.phoneBundleSHA256 == AppBundleDelivery.hash(phoneBundle) && updated.artifactSHA256 == vmfReceipt.artifactSHA256,
            "resending an older build adds bundle identity without changing source or compiler digest")
        try check(try helper.installedVoiceProject(package: vmfProject.packageName, phone: "phone",
            digest: AppBundleDelivery.hash(phoneBundle), confirmedPromotion: false)?.id == vmfProject.id,
            "bundled phone install retains exact project identity")
        try rejected("full envelope digest was accepted as mounted identity") {
            _ = try helper.installedVoiceProject(package: vmfProject.packageName, phone: "phone", digest: vmfReceipt.artifactSHA256, confirmedPromotion: false)
        }
        try rejected("mounted digest bypassed device identity") {
            _ = try helper.installedVoiceProject(package: vmfProject.packageName, phone: "other", digest: twinHash, confirmedPromotion: false)
        }
        try rejected("modified mounted program matched receipt") {
            _ = try helper.installedVoiceProject(package: vmfProject.packageName, phone: "phone", digest: String(repeating: "0", count: 64), confirmedPromotion: true)
        }
        let catalogFile = root.appendingPathComponent("project-history/catalog.json")
        var catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace)
        try check(catalog.project(id: first.id)?.currentCheckpoint == receipt.checkpoint && catalog.project(id: first.id)?.installedRevisions.isEmpty == true,
                  "build checkpoints source without inventing an install acknowledgment")
        let canonicalEntry = first.sourceFolder.appendingPathComponent(source.entry)
        try check(try Data(contentsOf: canonicalEntry) == inputs.files[source.entry], "canonical source is kept independently of transient build folders")
        try Data("owner pending edit".utf8).write(to: canonicalEntry)
        let nextFolder = workspace.appendingPathComponent("next-build")
        try source.write("import violet\ncount = 3", title: "Counter", caps: [], in: nextFolder)
        let nextInputs = try BuildCardHistory.capture(source, in: nextFolder)
        let nextArtifact = nextFolder.appendingPathComponent("target/counter")
        try fm.createDirectory(at: nextArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("compiled-three".utf8).write(to: nextArtifact)
        let next = try helper.record(buildID: retryID, title: "Counter", snapshot: nextInputs, artifact: nextArtifact, toolchain: "bundled-toolchain-sha256")
        try check(next.projectID == first.id && next.preservedPendingSource, "successful retry keeps project identity and notices pending source edits")
        try check(try Data(contentsOf: canonicalEntry) == Data("owner pending edit".utf8), "pending edits are never replaced by an older managed copy")
        let reopened = BuildCardHistory(support: root, workspace: workspace, gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        try reopened.recordInstalled(buildID: retryID, device: "actual-phone-key")
        catalog = try ProjectCatalog(file: catalogFile, workspaceRoot: workspace)
        try check(catalog.project(id: first.id)?.installedRevisions == ["actual-phone-key": next.checkpoint], "only an explicit real device acknowledgment records install state")
        let history = try ProjectHistory(root: root.appendingPathComponent("project-history/git"), gitExecutable: URL(fileURLWithPath: "/usr/bin/git"))
        let restored = workspace.appendingPathComponent("restored")
        try history.restore(projectID: first.id, revision: next.checkpoint, to: restored)
        try check(try Data(contentsOf: restored.appendingPathComponent(source.entry)) == nextInputs.files[source.entry], "history records exact successful bytes independently of pending editable source")
        try source.write("import violet\nchanged during compile", title: "Counter", caps: [], in: nextFolder)
        try rejected("changed inputs associated with an unproven artifact") {
            _ = try helper.record(buildID: retryID, title: "Counter", snapshot: nextInputs, artifact: nextArtifact, toolchain: "bundled")
        }
        try rejected("capture accepted a secret or unrelated workspace file") {
            _ = try BuildCardHistory.captured(root: folder, package: first.packageName, language: .python,
                files: [source.entry: Data("source".utf8), ".env": Data("secret".utf8)])
        }
        let outside = root.appendingPathComponent("outside.py")
        try Data("private".utf8).write(to: outside)
        let entry = folder.appendingPathComponent(source.entry)
        try fm.removeItem(at: entry)
        try fm.createSymbolicLink(at: entry, withDestinationURL: outside)
        try rejected("source capture escaped through a link") { _ = try BuildCardHistory.capture(source, in: folder) }
        let localID = UUID()
        let localProject = try helper.prepare(buildID: localID, title: "Local", proposedPackage: "local", language: .rust)
        let localRoot = root.appendingPathComponent("tenant-workspace")
        let localSource = BuildCardSource(language: .rust, package: localProject.packageName)
        try localSource.write("fn main() {}", title: "Local", caps: [], in: localRoot)
        try Data("before dependency resolution".utf8).write(to: localRoot.appendingPathComponent("Cargo.lock"))
        var localFiles = try BuildCardHistory.capture(localSource, in: localRoot).files
        localFiles["Cargo.lock"] = Data("before dependency resolution".utf8)
        let localInputs = try BuildCardHistory.captured(root: localRoot, package: localProject.packageName, language: .rust, files: localFiles)
        try Data("resolved actual dependencies".utf8).write(to: localRoot.appendingPathComponent("Cargo.lock"))
        let localArtifact = localRoot.appendingPathComponent("target/local")
        try fm.createDirectory(at: localArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("native artifact".utf8).write(to: localArtifact)
        let localHelper = BuildCardHistory(support: root, workspace: workspace, gitExecutable: URL(fileURLWithPath: "/usr/bin/git"), additionalSourceRoots: [localRoot])
        let localReceipt = try localHelper.record(buildID: localID, title: "Local", snapshot: localInputs, artifact: localArtifact, toolchain: "local exact toolchain")
        let localRestored = workspace.appendingPathComponent("restored-local")
        try history.restore(projectID: localProject.id, revision: localReceipt.checkpoint, to: localRestored)
        try check(try Data(contentsOf: localRestored.appendingPathComponent("Cargo.lock")) == Data("resolved actual dependencies".utf8), "local callback records the actual resolved dependency lock without guessing source bytes")
        try check(!fm.fileExists(atPath: localProject.sourceFolder.appendingPathComponent("Cargo.lock").path), "generated dependency lock does not replace canonical editable SDK inputs")
        // Native source is resolved by registered identity, then copied into the
        // current provider's existing writable root rather than exposing history.
        let modelRoot = root.appendingPathComponent("authorized-model-workspace")
        try fm.createDirectory(at: modelRoot, withIntermediateDirectories: true)
        let native = try helper.nativeSource(identity: localProject.id.uuidString, editableRoot: modelRoot)!
        try check(native.project.id == localProject.id && native.workspace.path.hasPrefix(modelRoot.path + "/"), "native project UUID resolves to a scoped authorized source copy")
        try check(native.files[localSource.entry] == localInputs.files[localSource.entry] && !native.workingChanged, "native source uses its exact successful checkpoint")
        try check(MacLocalBuildSteps.toolWorkspace(name: localProject.packageName, explicit: native.workspace.path,
            authored: modelRoot, scratch: modelRoot.appendingPathComponent("scratch"), installed: nil)?.path == native.workspace.path,
            "returned native source root is accepted by the managed builder without broader authority")
        try check(MacLocalBuildSteps.canPrepareNativeSDK(native.workspace, name: localProject.packageName), "editable native copy remains apps-only so its SDK can be prepared")
        try check(JSONSerialization.isValidJSONObject(native.payload), "native tool payload is provider-safe JSON")
        let nativeEntry = native.workspace.appendingPathComponent(localSource.entry)
        let pendingNative = Data("fn main() { /* pending +2 */ }".utf8)
        try pendingNative.write(to: nativeEntry)
        let nativeAgain = try helper.nativeSource(identity: localProject.packageName, editableRoot: modelRoot)!
        try check(nativeAgain.workspace == native.workspace && nativeAgain.workingChanged && nativeAgain.files[localSource.entry] == pendingNative,
            "exact package resolves same project and preserves pending model edits")
        let nativeRetryID = UUID()
        _ = try helper.prepare(buildID: nativeRetryID, title: "Local", proposedPackage: localProject.packageName, language: .rust, previousBuildID: localID)
        let nativeNextFolder = workspace.appendingPathComponent("native-next")
        try localSource.write("fn main() { /* newer successful +3 */ }", title: "Local", caps: [], in: nativeNextFolder)
        let nativeNextInputs = try BuildCardHistory.capture(localSource, in: nativeNextFolder)
        let nativeNextArtifact = nativeNextFolder.appendingPathComponent("target/local")
        try fm.createDirectory(at: nativeNextArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("new native artifact".utf8).write(to: nativeNextArtifact)
        let nativeNext = try helper.record(buildID: nativeRetryID, title: "Local", snapshot: nativeNextInputs, artifact: nativeNextArtifact, toolchain: "new native compiler")
        let pendingAfterCheckpoint = try helper.nativeSource(identity: localProject.packageName, editableRoot: modelRoot)!
        try check(pendingAfterCheckpoint.checkpoint == nativeNext.checkpoint && pendingAfterCheckpoint.files[localSource.entry] == pendingNative,
            "new checkpoint never overwrites a newer pending editable copy")
        let secondModelRoot = root.appendingPathComponent("second-authorized-root")
        try fm.createDirectory(at: secondModelRoot, withIntermediateDirectories: true)
        let latestNative = try helper.nativeSource(identity: localProject.packageName, editableRoot: secondModelRoot)!
        try check(latestNative.files[localSource.entry] == nativeNextInputs.files[localSource.entry], "another authorized root receives latest successful source without importing another model's pending copy")
        let canonicalPending = Data("fn main() { /* pending canonical owner edit */ }".utf8)
        try canonicalPending.write(to: localProject.sourceFolder.appendingPathComponent(localSource.entry))
        let canonicalUpdated = try helper.nativeSource(identity: localProject.id.uuidString, editableRoot: secondModelRoot)!
        try check(canonicalUpdated.canonicalWorkingChanged && canonicalUpdated.files[localSource.entry] == canonicalPending,
            "newer canonical owner edits are exported instead of replaced with the older checkpoint")
        try check(try Data(contentsOf: localProject.sourceFolder.appendingPathComponent(localSource.entry)) == canonicalPending, "lookup never rewrites canonical source")
        try check(try helper.nativeSource(identity: "Local", editableRoot: modelRoot) == nil, "display titles never guess a project identity")
        try rejected("unknown explicit UUID guessed another project") { _ = try helper.nativeSource(identity: UUID().uuidString, editableRoot: modelRoot) }
        let cID = UUID()
        let cProject = try helper.prepare(buildID: cID, title: "Native C", proposedPackage: "nativec", language: .c)
        let cRoot = workspace.appendingPathComponent("c-build")
        let cSource = BuildCardSource(language: .c, package: cProject.packageName)
        try cSource.write("int main(void) { return 0; }", title: "Native C", caps: [], in: cRoot)
        let cInputs = try BuildCardHistory.capture(cSource, in: cRoot)
        let cArtifact = cRoot.appendingPathComponent("target/nativec")
        try fm.createDirectory(at: cArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("C artifact".utf8).write(to: cArtifact)
        _ = try helper.record(buildID: cID, title: "Native C", snapshot: cInputs, artifact: cArtifact, toolchain: "C compiler")
        // An update must advance an existing Preview install, leaving other targets alone.
        try helper.recordInstalled(buildID: cID, device: "preview")
        try helper.recordInstalled(buildID: cID, device: "other-target")
        let cLookup = try helper.nativeSource(identity: cProject.packageName, editableRoot: modelRoot)!
        try check(cLookup.project.language == .c && cLookup.primaryPath.hasSuffix("phone.c") &&
            cLookup.files.keys.allSatisfy({ $0.hasPrefix("apps/" + cProject.packageName + "/") }), "C lookup exports only that registered project's source")
        try check(try helper.projectForBuild(buildID: cID).id == cProject.id, "history UI resolves persisted build identity through serialized catalog access")
        let cEntry = cLookup.workspace.appendingPathComponent(cSource.entry)
        try Data("int main(void) { return 2; }".utf8).write(to: cEntry)
        let cHeaderPath = cSource.directory + "/step.h"
        try Data("#define STEP 2".utf8).write(to: cLookup.workspace.appendingPathComponent(cHeaderPath))
        let secret = cLookup.workspace.appendingPathComponent(cSource.directory + "/.env")
        try Data("secret=not-in-history".utf8).write(to: secret)
        let cProjectBefore = try helper.projectForBuild(buildID: cID)
        let tool = try helper.beginToolBuild(workspace: cLookup.workspace, package: cProject.packageName)!
        try rejected("same project allowed overlapping tool snapshots") { _ = try helper.beginToolBuild(workspace: cLookup.workspace, package: cProject.packageName) }
        try rejected("source lookup rewrote files during an active build") { _ = try helper.nativeSource(identity: cProject.packageName, editableRoot: modelRoot) }
        let independent = try helper.beginToolBuild(workspace: latestNative.workspace, package: localProject.packageName)!
        helper.cancelToolBuild(independent)
        let toolArtifact = cLookup.workspace.appendingPathComponent("target/direct-c")
        try fm.createDirectory(at: toolArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("successful direct C artifact".utf8).write(to: toolArtifact)
        let toolReceipt = try helper.completeToolBuild(tool, artifact: toolArtifact, toolchain: "exact bundled compiler")
        let cAfterTool = try helper.projectForBuild(buildID: cID)
        try check(cAfterTool.id == cProject.id && cAfterTool.packageName == cProject.packageName && cAfterTool.currentCheckpoint == toolReceipt.checkpoint,
            "successful direct tool edit appends to the same stable project history")
        try check(cAfterTool.installedRevisions == cProjectBefore.installedRevisions, "direct build does not invent an install acknowledgment")
        let direct = PreviewToolBuild(buildID: toolReceipt.buildID, projectID: toolReceipt.projectID,
            package: toolReceipt.package, checkpoint: toolReceipt.checkpoint, artifactSHA256: toolReceipt.artifactSHA256,
            workspace: cLookup.workspace, artifact: toolArtifact)
        func toolResponse(_ extra: [String: Any], success: Bool = true) throws -> [String: Any] {
            var fields: [String: Any] = direct.fields
            fields["ok"] = true
            fields.merge(extra) { _, new in new }
            let text = String(decoding: try JSONSerialization.data(withJSONObject: fields), as: UTF8.self)
            return ["success": success, "contentItems": [["type": "inputText", "text": text]]]
        }
        let builtResult = PreviewToolBuild.result(try toolResponse([:]), package: direct.package)
        try check(builtResult?.build == direct && builtResult?.installed == false, "tool build result lost its receipt or claimed installation")
        for rejectedResult in try [toolResponse([:], success: false), toolResponse(["ok": false]),
                                   toolResponse(["unverifiedProject": true]), toolResponse(["buildID": "bad"]),
                                   toolResponse(["rolledBack": true]), toolResponse(["name": "other"])] {
            try check(PreviewToolBuild.result(rejectedResult, package: direct.package) == nil, "unconfirmed result could place a card")
        }
        let bytes = try Data(contentsOf: toolArtifact)
        try check(!direct.matches(package: direct.package, file: toolArtifact, binary: bytes + Data([0])) &&
                  !direct.matches(package: "other", file: toolArtifact, binary: bytes) &&
                  !direct.matches(package: direct.package, file: artifact, binary: bytes) &&
                  !direct.matches(package: direct.package, file: nil, binary: bytes), "wrong artifact matched the receipt")
        try check(PreviewToolBuild.confirmedTarget(requested: "phone", before: "preview", after: "preview") == nil &&
                  PreviewToolBuild.confirmedTarget(requested: "preview", before: "preview", after: "other") == nil &&
                  PreviewToolBuild.confirmedTarget(requested: nil, before: nil, after: nil) == nil, "unverified install target")
        try check(PreviewToolBuild.localInstall(requested: nil, before: nil, after: nil, sameGuest: true, stagedID: "draft"),
                  "a staged local RAM install survives an offline PhoneLink")
        for (requested, before, after, sameGuest, draft): (String?, String?, String?, Bool, String?) in [
            ("phone", nil, nil, true, "draft"), (nil, "preview", nil, true, "draft"),
            (nil, nil, "other", true, "draft"), (nil, nil, nil, false, "draft"), (nil, nil, nil, true, nil)
        ] {
            try check(!PreviewToolBuild.localInstall(requested: requested, before: before, after: after,
                sameGuest: sameGuest, stagedID: draft), "invalid local install accepted")
        }
        guard direct.matches(package: direct.package, file: toolArtifact, binary: bytes),
              let target = PreviewToolBuild.confirmedTarget(requested: "preview", before: "preview", after: "preview") else {
            throw Failed(message: "confirmed artifact and Preview did not match")
        }
        try helper.recordInstalled(buildID: direct.buildID, device: target)
        let installed = PreviewToolBuild.result(try toolResponse(["installed": true]), package: direct.package)
        let placed = try reopened.projectForBuild(buildID: direct.buildID)
        try check(installed?.build == direct && installed?.installed == true && placed.id == cProject.id &&
                  placed.installedRevisions[target] == direct.checkpoint && direct.checkpoint != cProjectBefore.currentCheckpoint &&
                  placed.installedRevisions["other-target"] == cProjectBefore.currentCheckpoint, "install, card and saved project must share the actual build")
        let toolRestored = workspace.appendingPathComponent("restored-direct-tool")
        try history.restore(projectID: cProject.id, revision: toolReceipt.checkpoint, to: toolRestored)
        try check(try Data(contentsOf: toolRestored.appendingPathComponent(cSource.entry)) == Data("int main(void) { return 2; }".utf8), "direct tool checkpoint retains exact successful source")
        try check(try Data(contentsOf: toolRestored.appendingPathComponent(cHeaderPath)) == Data("#define STEP 2".utf8) && !fm.fileExists(atPath: toolRestored.appendingPathComponent(cSource.directory + "/.env").path),
            "selected project headers are retained while secret files stay outside history")
        _ = try helper.nativeSource(identity: cProject.packageName, editableRoot: modelRoot)
        let cancel = try helper.beginToolBuild(workspace: cLookup.workspace, package: cProject.packageName)!
        helper.cancelToolBuild(cancel)
        try check(try helper.projectForBuild(buildID: cID).currentCheckpoint == toolReceipt.checkpoint, "failed or cancelled compiler leaves successful history unchanged")
        let changes = try helper.beginToolBuild(workspace: cLookup.workspace, package: cProject.packageName)!
        try Data("int main(void) { return 4; }".utf8).write(to: cEntry)
        try rejected("changed mid-compile input was checkpointed") { _ = try helper.completeToolBuild(changes, artifact: toolArtifact, toolchain: "compiler") }
        try check(try Data(contentsOf: cEntry) == Data("int main(void) { return 4; }".utf8), "failed source proof preserves pending changes")
        let stale = try helper.beginToolBuild(workspace: cLookup.workspace, package: cProject.packageName)!
        let cardAgainID = UUID()
        _ = try helper.prepare(buildID: cardAgainID, title: "Native C", proposedPackage: cProject.packageName, language: .c, previousBuildID: cID)
        let cardAgainRoot = workspace.appendingPathComponent("later-card-C")
        try cSource.write("int main(void) { return 5; }", title: "Native C", caps: [], in: cardAgainRoot)
        let laterInputs = try BuildCardHistory.capture(cSource, in: cardAgainRoot)
        let laterArtifact = cardAgainRoot.appendingPathComponent("target/C")
        try fm.createDirectory(at: laterArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("newer card artifact".utf8).write(to: laterArtifact)
        let laterReceipt = try helper.record(buildID: cardAgainID, title: "Native C", snapshot: laterInputs, artifact: laterArtifact, toolchain: "new compiler")
        try rejected("stale tool completion replaced a newer successful build") { _ = try helper.completeToolBuild(stale, artifact: toolArtifact, toolchain: "compiler") }
        try check(try helper.projectForBuild(buildID: cID).currentCheckpoint == laterReceipt.checkpoint, "newer successful checkpoint survives stale tool completion")
        let guessed = workspace.appendingPathComponent("arbitrary-copy")
        try fm.createDirectory(at: guessed, withIntermediateDirectories: true)
        try rejected("registered package attached history to an unregistered guessed folder") { _ = try helper.beginToolBuild(workspace: guessed, package: cProject.packageName) }
        try check(try helper.beginToolBuild(workspace: guessed, package: "unregistered") == nil, "unregistered fresh tool builds are not assigned an invented project identity")
        let pythonCopy = try helper.nativeSource(identity: first.id.uuidString, editableRoot: modelRoot)!
        try check(pythonCopy.project.language == .python && pythonCopy.primaryPath.hasSuffix("main.py"), "registered Python edits use the same identity-preserving source bridge")
        try fm.removeItem(at: nativeEntry)
        try fm.createSymbolicLink(at: nativeEntry, withDestinationURL: outside)
        try rejected("editable native source followed an external link") { _ = try helper.nativeSource(identity: localProject.packageName, editableRoot: modelRoot) }
        let missing = BuildCardHistory(support: root.appendingPathComponent("no-git"), workspace: workspace,
                                       gitExecutable: root.appendingPathComponent("missing-git"))
        try rejected("missing bundled Git fell back to the system executable") {
            _ = try missing.prepare(buildID: UUID(), title: "No Git", proposedPackage: "nogit", language: .rust)
        }
        try check(BuildCardHistory.bundledGit(in: root.appendingPathComponent("Candidate.app")).path == root.appendingPathComponent("Candidate.app/Contents/Helpers/git").path,
                  "production Git path is absolute inside the app bundle")
        let bundle = root.appendingPathComponent("Candidate.app")
        let bundledManifest = bundle.appendingPathComponent("Contents/Resources/toolchain/manifest.json")
        let helperManifest = bundle.appendingPathComponent("Contents/Helpers/toolchain/manifest.json")
        try fm.createDirectory(at: bundledManifest.deletingLastPathComponent(), withIntermediateDirectories: true)
        try fm.createDirectory(at: helperManifest.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{\"version\":\"exact bundled compiler\"}".utf8).write(to: bundledManifest)
        try fm.createSymbolicLink(atPath: helperManifest.path, withDestinationPath: "../../Resources/toolchain/manifest.json")
        let directDescription = try BuildCardHistory.toolchainDescription(manifest: bundledManifest, version: "candidate", bundle: bundle)
        let aliasDescription = try BuildCardHistory.toolchainDescription(manifest: helperManifest, version: "candidate", bundle: bundle)
        try check(directDescription == aliasDescription, "intended helper alias hashes the exact trusted bundled toolchain manifest")
        let arbitraryAlias = root.appendingPathComponent("untrusted-manifest.json")
        try fm.createSymbolicLink(at: arbitraryAlias, withDestinationURL: bundledManifest)
        try rejected("arbitrary manifest symlink was trusted") {
            _ = try BuildCardHistory.toolchainDescription(manifest: arbitraryAlias, version: "candidate", bundle: bundle)
        }
        try fm.removeItem(at: helperManifest)
        try fm.createSymbolicLink(at: helperManifest, withDestinationURL: outside)
        try rejected("helper manifest escaped its trusted resource target") {
            _ = try BuildCardHistory.toolchainDescription(manifest: helperManifest, version: "candidate", bundle: bundle)
        }
        // Plum Tally: the handset uses a package subtree, not the global
        // workspace lockfile or the mutable Preview edit directory.
        let plum = BuildCardSource(language: .rust, package: "plumtally")
        let phone = root.appendingPathComponent("phones/plum-phone/workspace")
        let lock = phone.appendingPathComponent("Cargo.lock")
        try plum.write("add(1)", title: "Plum Tally", caps: [], in: phone)
        try Data("unrelated".utf8).write(to: lock)
        func plumBuild(_ value: Int, previous: UUID?) throws -> BuildCardHistory.Receipt {
            let id = UUID(), dir = workspace.appendingPathComponent(id.uuidString)
            _ = try helper.prepare(buildID: id, title: "Plum Tally", proposedPackage: plum.package,
                                   language: .rust, previousBuildID: previous)
            try plum.write("add(\(value))", title: "Plum Tally", caps: [], in: dir)
            let file = dir.appendingPathComponent("binary")
            try Data("compiled \(value)".utf8).write(to: file)
            return try helper.record(buildID: id, title: "Plum Tally", snapshot: BuildCardHistory.capture(plum, in: dir),
                                     artifact: file, toolchain: "fixture")
        }
        let one = try plumBuild(1, previous: nil)
        try helper.recordInstalled(buildID: one.buildID, device: "plum-phone")
        let five = try plumBuild(5, previous: one.buildID)
        try rejected("wrong payload") {
            _ = try helper.recordPromotedInstall(buildID: five.buildID, digest: one.artifactSHA256, device: "plum-phone")
        }
        try check(try helper.recordPromotedInstall(buildID: five.buildID, digest: five.artifactSHA256, device: "plum-phone"),
                  "confirmed Rust promotion refreshed clean workspace")
        try rejected("late callback overwrote newer version") {
            _ = try helper.recordPromotedInstall(buildID: one.buildID, digest: one.artifactSHA256, device: "plum-phone")
        }
        try check(try reopened.projectForBuild(buildID: one.buildID).installedRevisions["plum-phone"] == five.checkpoint &&
                  Data(contentsOf: phone.appendingPathComponent(plum.entry)) == Data("add(5)".utf8) &&
                  Data(contentsOf: lock) == Data("unrelated".utf8), "same project and source survive reopen")
        print("BuildCardHistoryHost: all tests passed")
    }
}
