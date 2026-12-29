import Foundation

@main enum ProjectSourceSeedHost {
    struct Failed: Error { let detail: String }
    static let fm = FileManager.default
    static func check(_ value: @autoclosure () throws -> Bool, _ detail: String) throws {
        if try !value() { throw Failed(detail: detail) }
    }
    static func refused(_ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw Failed(detail: "Unexpectedly replaced or accepted source")
    }
    static func main() throws {
        let git = URL(fileURLWithPath: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "/usr/bin/git")
        for language in AppLanguagePolicy.Language.allCases { try exercise(language, git: git) }
        try largeProject(git: git)
        try pendingImports(git: git)
        print("ProjectSourceSeedHost: all tests passed")
    }

    static func pendingImports(git: URL) throws {
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("pending-import-" + UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("builds"), scratch = root.appendingPathComponent("scratch")
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        let history = BuildCardHistory(support: root, workspace: workspace, gitExecutable: git)
        let digest = String(repeating: "c", count: 64)
        func stage(_ package: String, scratch: URL) throws -> URL {
            let folder = scratch.appendingPathComponent("projects/" + package)
            let leaf = folder.appendingPathComponent("apps/" + package)
            try fm.createDirectory(at: leaf.appendingPathComponent("nested"), withIntermediateDirectories: true)
            try Data("original code".utf8).write(to: leaf.appendingPathComponent("nested/entry.rs"))
            let marker = ["package": package, "originalPackage": "example", "privateDerivative": "true",
                          "title": "Example Mod", "originalArtifactSHA256": digest]
            try JSONEncoder().encode(marker).write(to: leaf.appendingPathComponent(".violet-mod.json"))
            try history.prepareMod(workspace: folder, leaf: leaf, package: package, original: "example", title: "Example Mod",
                origin: .init(attribution: "Owner", repository: "owner/example", release: "v1", sourceRevision: "revision"),
                parentWorkspace: nil, requiresPreparation: true)
            return folder
        }
        let package = "mod123456789", folder = try stage(package, scratch: scratch)
        let pending = try history.pendingMod(identity: package, chatScratch: scratch)!
        try check(pending.payload["pendingRegistration"] as? Bool == true, "unknown source is exposed without a language guess")
        try refused { _ = try history.beginToolBuild(workspace: folder, package: package) }
        try check(try history.pendingMod(identity: pending.id.uuidString, chatScratch: scratch)?.id == pending.id, "failed preparation preserves pending identity")
        try refused { _ = try history.pendingMod(identity: pending.id.uuidString, chatScratch: root.appendingPathComponent("other")) }
        let staleScratch = root.appendingPathComponent("old-chat")
        let stale = try stage("mod987654321", scratch: staleScratch)
        try fm.removeItem(at: stale)
        try check(try history.pendingMod(identity: pending.id.uuidString, chatScratch: scratch)?.id == pending.id, "unrelated stale pending source does not block lookup")
        try check(try history.pendingModCandidates(original: "example", sourceDigest: digest, chatScratch: scratch).map(\.id) == [pending.id], "only the originating chat can reuse pending source")
        let source = BuildCardSource(language: .rust, package: package)
        try source.write("fn main() {}", title: "Example Mod", caps: [], in: folder)
        let cargo = folder.appendingPathComponent(source.directory + "/Cargo.toml")
        let correct = try Data(contentsOf: cargo)
        try Data(String(decoding: correct, as: UTF8.self).replacingOccurrences(of: package, with: "example").utf8).write(to: cargo)
        try refused { _ = try history.beginToolBuild(workspace: folder, package: package) }
        try correct.write(to: cargo)
        let build = try history.beginToolBuild(workspace: folder, package: package)!
        try check(build.projectID == pending.id, "first build keeps reserved project identity")
        history.cancelToolBuild(build)
        try check(try history.pendingMod(identity: package, chatScratch: scratch) == nil, "registered source leaves pending lookup")
        let retry = try history.beginToolBuild(workspace: folder, package: package)!
        try check(retry.projectID == pending.id, "compile retry keeps original project")
        history.cancelToolBuild(retry)
        let pythonPackage = "modabcdef123", pythonFolder = try stage(pythonPackage, scratch: scratch)
        let python = BuildCardSource(language: .python, package: pythonPackage)
        try python.write("print('hello')", title: "Example Mod", caps: [], in: pythonFolder)
        let pythonBuild = try history.beginToolBuild(workspace: pythonFolder, package: pythonPackage)!
        try check(pythonBuild.inputs.language == .python, "first build can discover a language in another supported leaf")
        history.cancelToolBuild(pythonBuild)
        let forged = scratch.appendingPathComponent("projects/mod111111111")
        try fm.createDirectory(at: forged, withIntermediateDirectories: true)
        try refused { _ = try history.beginToolBuild(workspace: forged, package: "mod111111111") }
    }

    static func largeProject(git: URL) throws {
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("project-files-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("builds")
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        let history = BuildCardHistory(support: root, workspace: workspace, gitExecutable: git)
        let first = UUID(), edit = UUID()
        let project = try history.prepare(buildID: first, title: "Converter Mod", proposedPackage: "convertmod", language: .rust)
        let source = BuildCardSource(language: .rust, package: project.packageName)
        let initial = workspace.appendingPathComponent("initial")
        let original = "// Original attribution\nfn main() { let _ = \"violet\"; }\n" + String(repeating: "// retained converter implementation\n", count: 8_400)
        try source.write(original, title: "Converter Mod", caps: [], in: initial)
        let artifact = initial.appendingPathComponent("target/program")
        try fm.createDirectory(at: artifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("first".utf8).write(to: artifact)
        let receipt = try history.record(buildID: first, title: "Converter Mod", snapshot: BuildCardHistory.capture(source, in: initial), artifact: artifact, toolchain: "fixture")
        _ = try history.prepare(buildID: edit, title: "Converter Mod", proposedPackage: project.packageName, language: .rust, previousBuildID: first)
        try refused { _ = try history.sourceSeedForBuild(buildID: edit) }
        let seed = try history.sourceSeedForBuild(buildID: edit, includeWriterContext: false)!
        try check(seed.inputs.files[source.entry]!.count > 293_000 && seed.writerContext.utf8.count < 1024, "large projects stay in files instead of the prompt")
        let staged = workspace.appendingPathComponent(project.packageName + "-" + edit.uuidString.prefix(6))
        try fm.createDirectory(at: staged, withIntermediateDirectories: true)
        try history.stageSourceSeed(seed, in: staged)
        let editor = ProjectFileWriter(root: staged, source: source, files: seed.inputs.files)
        let info = try JSONSerialization.jsonObject(with: Data(editor.perform(["operation": "read", "path": source.entry]).utf8)) as! [String: Any]
        try check((info["text"] as! String).utf8.count <= 16_000 && info["complete"] as? Bool == false, "read is bounded and indicates more data")
        let found = try JSONSerialization.jsonObject(with: Data(editor.perform(["operation": "search", "path": source.entry, "query": "let _ ="]).utf8)) as! [String: Any]
        try check((found["matches"] as? [[String: Any]])?.count == 1 && found["complete"] as? Bool == true, "search locates the relevant region without loading all source into context")
        let hash = info["sha256"] as! String
        try refused { try editor.requireChanges() }
        _ = try editor.perform(["operation": "edit", "path": source.entry, "sha256": hash, "oldText": "let _ =", "text": "let _ ="])
        try refused { try editor.requireChanges() }
        _ = try editor.perform(["operation": "edit", "path": source.entry, "sha256": hash, "oldText": "let _ =", "text": "let _converted ="])
        try refused { _ = try editor.perform(["operation": "edit", "path": source.entry, "sha256": hash, "oldText": "let _ =", "text": "bad"]) }
        try refused { _ = try editor.perform(["operation": "read", "path": "../initial/" + source.entry]) }
        try refused { _ = try editor.perform(["operation": "write", "path": "AGENTS.md", "sha256": "", "text": "escape"]) }
        try refused { _ = try editor.perform(["operation": "write", "path": source.directory + "/saves/progress.txt", "sha256": "", "text": "save"]) }
        let linked = staged.appendingPathComponent(source.directory + "/linked.rs")
        try fm.createSymbolicLink(at: linked, withDestinationURL: project.sourceFolder.appendingPathComponent(source.entry))
        try refused { _ = try editor.perform(["operation": "write", "path": source.directory + "/linked.rs", "sha256": hash, "text": "overwrite"]) }
        try fm.removeItem(at: linked)
        try fm.linkItem(at: project.sourceFolder.appendingPathComponent(source.entry), to: linked)
        try refused { _ = try editor.perform(["operation": "write", "path": source.directory + "/linked.rs", "sha256": hash, "text": "overwrite"]) }
        try fm.removeItem(at: linked)
        let extra = source.directory + "/src/units.rs"
        _ = try editor.perform(["operation": "write", "path": extra, "sha256": "", "text": "pub const UNIT: u32 = 1;\n"])
        try editor.requireChanges()
        let expected = original.replacingOccurrences(of: "let _ =", with: "let _converted =")
        try check(try Data(contentsOf: staged.appendingPathComponent(source.entry)) == Data(expected.utf8), "a small exact edit preserves every other byte")
        try check(try Data(contentsOf: project.sourceFolder.appendingPathComponent(source.entry)) == Data(original.utf8), "generation never writes canonical source")
        let built = staged.appendingPathComponent("target/program")
        try fm.createDirectory(at: built.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("edited artifact".utf8).write(to: built)
        let inputs = try history.captureCurrentInputs(buildID: edit, in: staged)
        try check(inputs.files[extra] != nil, "new source files participate in the checkpoint")
        let edited = try history.record(buildID: edit, title: "Converter Mod", snapshot: inputs, artifact: built, toolchain: "fixture")
        try check(edited.projectID == receipt.projectID && edited.checkpoint != receipt.checkpoint, "the same project receives the next source revision")
        try check(try Data(contentsOf: project.sourceFolder.appendingPathComponent(source.entry)) == Data(expected.utf8), "successful build advances the authoritative source")
    }

    static func exercise(_ language: AppLanguagePolicy.Language, git: URL) throws {
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("project-seed-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("mac-builds")
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        let helper = BuildCardHistory(support: root, workspace: workspace, gitExecutable: git)
        let firstID = UUID(), secondID = UUID()
        let project = try helper.prepare(buildID: firstID, title: "Seed", proposedPackage: "seed" + language.rawValue, language: language)
        let source = BuildCardSource(language: language, package: project.packageName)
        func code(_ number: Int, pending: Bool = false) -> String {
            let note = pending ? (language == .python ? "\n# OWNER_PENDING" : "\n// OWNER_PENDING") : ""
            switch language {
            case .python: return "import violet\ncount = \(number)" + note
            case .rust: return "fn main() { let _count = \(number); }" + note
            case .c: return "int main(void) { return \(number); }" + note
            }
        }
        func fixture(_ job: UUID, _ number: Int, previous: UUID?) throws -> BuildCardHistory.Receipt {
            if let previous { _ = try helper.prepare(buildID: job, title: "Seed", proposedPackage: project.packageName, language: language, previousBuildID: previous) }
            let folder = workspace.appendingPathComponent("fixture-" + job.uuidString)
            try source.write(code(number), title: "Seed", caps: ["net"], in: folder)
            let manifest = folder.appendingPathComponent(source.directory + "/manifest.txt")
            var text = try String(contentsOf: manifest, encoding: .utf8)
            text += "data: progress\n# Owner metadata\n"
            try text.write(to: manifest, atomically: true, encoding: .utf8)
            if language == .rust {
                let cargo = folder.appendingPathComponent(source.directory + "/Cargo.toml")
                var package = try String(contentsOf: cargo, encoding: .utf8)
                package += "\n[features]\nowner_feature = []\n"
                try package.write(to: cargo, atomically: true, encoding: .utf8)
                try Data("version = 4\n# dependency lock \(number)\n".utf8).write(to: folder.appendingPathComponent("Cargo.lock"))
            }
            let artifact = folder.appendingPathComponent("target/program")
            try fm.createDirectory(at: artifact.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("fixture artifact \(number)".utf8).write(to: artifact)
            return try helper.record(buildID: job, title: "Seed", snapshot: helper.captureCurrentInputs(buildID: job, in: folder), artifact: artifact, toolchain: "fixture toolchain")
        }
        let first = try fixture(firstID, 1, previous: nil)
        let second = try fixture(secondID, 2, previous: firstID)
        try helper.recordInstalled(buildID: secondID, device: "unchanged-installed-phone")
        let installed = root.appendingPathComponent("old-installed-source.txt")
        try Data(code(99).utf8).write(to: installed)
        let restore = ProjectSourceRestore(history: helper)
        let restored = try restore.restore(projectID: project.id, checkpoint: first.checkpoint, expectedCurrent: second.checkpoint)
        let current = try helper.projectForBuild(buildID: secondID)
        let canonical = current.sourceFolder.appendingPathComponent(source.entry)
        try check(try Data(contentsOf: canonical) == Data(code(1).utf8), "restored canonical source is version one")
        // Uncommitted edits are the current working base, not an excuse to use installed v99.
        try Data(code(1, pending: true).utf8).write(to: canonical)
        let thirdID = UUID()
        _ = try helper.prepare(buildID: thirdID, title: "Seed", proposedPackage: project.packageName, language: language, previousBuildID: secondID)
        let seed = try helper.sourceSeedForBuild(buildID: thirdID)!
        try check(seed.checkpoint == restored.currentCheckpoint && seed.hasPendingEdits && seed.writerContext.contains(code(1, pending: true)), "cloud and local receive current restored source plus owner edits")
        try check(!seed.writerContext.contains(code(99)), "old installed code is never substituted")
        let fresh = workspace.appendingPathComponent(project.packageName + "-" + thirdID.uuidString.prefix(6))
        try fm.createDirectory(at: fresh, withIntermediateDirectories: true)
        try helper.stageSourceSeed(seed, in: fresh)
        try check(try Data(contentsOf: fresh.appendingPathComponent(source.entry)) == Data(code(1, pending: true).utf8), "Inkling override workspace receives the same source as cloud context")
        try refused { try helper.stageSourceSeed(seed, in: fresh) }
        try refused { try helper.stageSourceSeed(seed, in: current.sourceFolder) }
        try check(try Data(contentsOf: canonical) == Data(code(1, pending: true).utf8), "seeding never rewrites owner canonical work")
        let cargoBefore = language == .rust ? try Data(contentsOf: fresh.appendingPathComponent(source.directory + "/Cargo.toml")) : nil
        try source.write(code(3, pending: true), title: "Unrequested title", caps: ["audio-out"], in: fresh, preservingProjectMetadata: true)
        let metadata = try String(contentsOf: fresh.appendingPathComponent(source.directory + "/manifest.txt"), encoding: .utf8)
        try check(metadata.contains("data: progress") && metadata.contains("# Owner metadata") && metadata.contains("net") && metadata.contains("audio-out"), "writer retains data declarations and owner metadata while adding capabilities")
        if let cargoBefore { try check(try Data(contentsOf: fresh.appendingPathComponent(source.directory + "/Cargo.toml")) == cargoBefore, "writer preserves existing package and dependency settings") }
        let artifact = fresh.appendingPathComponent("target/rebuilt")
        try fm.createDirectory(at: artifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("rebuilt source three".utf8).write(to: artifact)
        let third = try helper.record(buildID: thirdID, title: "Seed", snapshot: helper.captureCurrentInputs(buildID: thirdID, in: fresh), artifact: artifact, toolchain: "current compiler")
        try check(!third.preservedPendingSource && (try Data(contentsOf: canonical)) == Data(code(3, pending: true).utf8), "unchanged selected owner edits advance together with the successful requested change")
        let fourthID = UUID(), queuedID = UUID()
        _ = try helper.prepare(buildID: fourthID, title: "Seed", proposedPackage: project.packageName, language: language, previousBuildID: thirdID)
        _ = try helper.prepare(buildID: queuedID, title: "Seed", proposedPackage: project.packageName, language: language, previousBuildID: thirdID)
        let fourthSeed = try helper.sourceSeedForBuild(buildID: fourthID)!
        let fourthFolder = workspace.appendingPathComponent(project.packageName + "-" + fourthID.uuidString.prefix(6))
        try fm.createDirectory(at: fourthFolder, withIntermediateDirectories: true)
        try helper.stageSourceSeed(fourthSeed, in: fourthFolder)
        try Data(code(77, pending: true).utf8).write(to: canonical)
        try source.write(code(4, pending: true), title: "Seed", caps: [], in: fourthFolder, preservingProjectMetadata: true)
        let fourthArtifact = fourthFolder.appendingPathComponent("target/four")
        try fm.createDirectory(at: fourthArtifact.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("four".utf8).write(to: fourthArtifact)
        let fourth = try helper.record(buildID: fourthID, title: "Seed", snapshot: helper.captureCurrentInputs(buildID: fourthID, in: fourthFolder), artifact: fourthArtifact, toolchain: "compiler")
        try check(fourth.preservedPendingSource && (try Data(contentsOf: canonical)) == Data(code(77, pending: true).utf8), "newer edits made during generation are preserved")
        let queued = try helper.sourceSeedForBuild(buildID: queuedID)!
        try check(queued.checkpoint == fourth.checkpoint && queued.writerContext.contains(code(77, pending: true)), "queued edits bind current source when generation starts")
        try check(try Data(contentsOf: installed) == Data(code(99).utf8), "source seeding never modifies installed source")
        try check(try helper.projectForBuild(buildID: queuedID).installedRevisions == ["unchanged-installed-phone": second.checkpoint], "seeding and rebuilds do not invent installs")
    }
}
