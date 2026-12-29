import Foundation

@main enum GameProjectHistoryHost {
    enum Failed: Error { case assertion(String) }
    static let fm = FileManager.default
    static func check(_ value: @autoclosure () throws -> Bool, _ message: String) throws {
        if try !value() { throw Failed.assertion(message) }
    }
    static func refused(_ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw Failed.assertion("unsafe operation succeeded")
    }
    static func main() throws {
        guard CommandLine.arguments.count >= 2 else { fatalError("Pass bundled Git") }
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("game-history-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let support = root.appendingPathComponent("support"), workspace = support.appendingPathComponent("mac-builds")
        let scratch = root.appendingPathComponent("chat/scratch"), editable = root.appendingPathComponent("authorized")
        for path in [workspace, scratch, editable] { try fm.createDirectory(at: path, withIntermediateDirectories: true) }
        let history = BuildCardHistory(support: support, workspace: workspace, gitExecutable: URL(fileURLWithPath: CommandLine.arguments[1]))
        let digest = String(repeating: "a", count: 64)
        // Like Typewriter, a Rust fork reads a WAV at compile time. Use inert bytes only.
        do {
            let package = "mod012345678"
            let original = root.appendingPathComponent("apps/fixture")
            let relative = "src/sounds/key.wav", path = "apps/" + package + "/" + relative
            let bytes = Data([0, 255, 17, 0])
            try BuildCardSource(language: .rust, package: "fixture").write(
                #"fn main() { let _ = include_bytes!("sounds/key.wav"); }"#, title: "Fixture", caps: [], in: root)
            try fm.createDirectory(at: original.appendingPathComponent("src/sounds"), withIntermediateDirectories: true)
            try bytes.write(to: original.appendingPathComponent(relative))
            let scenery = "src/scenery.bin"
            try bytes.write(to: original.appendingPathComponent(scenery))
            let assets = ["build/key.wav", ".hidden/key.wav", "dist/template", "node_modules/vendor/index.js",
                          "package-lock.json", "target/scene", "logs/example", "__pycache__/sample"]
            for name in assets {
                let file = original.appendingPathComponent(name)
                try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
                try bytes.write(to: file)
            }
            let stage = scratch.appendingPathComponent("projects/" + package), leaf = stage.appendingPathComponent("apps/" + package)
            try ModSource.copy(source: original, destination: leaf, package: package, original: "fixture", title: "Fixture Mod",
                attribution: ["originalArtifactSHA256": digest])
            try check(try Data(contentsOf: leaf.appendingPathComponent(relative)) == bytes, "WAV lost during staging")
            try history.registerMod(workspace: stage, leaf: leaf, package: package, original: "fixture", title: "Fixture Mod",
                origin: .init(attribution: "Author", repository: "fixture/game", release: nil, sourceRevision: digest), parentWorkspace: nil)
            let copy = try history.nativeSource(identity: package, editableRoot: editable, chatScratch: scratch)!
            try check(copy.files[path] == bytes, "WAV lost in editable fork")
            let build = try history.beginToolBuild(workspace: copy.workspace, package: package)!
            let artifact = copy.workspace.appendingPathComponent("artifact")
            try Data("fixture success".utf8).write(to: artifact)
            _ = try history.completeToolBuild(build, artifact: artifact, toolchain: "isolated fixture")
            let reopened = try history.nativeSource(identity: package, editableRoot: workspace)!
            try check(try Data(contentsOf: reopened.workspace.appendingPathComponent(path)) == bytes, "WAV lost in history")
            let restored = reopened.workspace.appendingPathComponent("apps/" + package + "/" + scenery)
            try check(try Data(contentsOf: restored) == bytes, "Window Seat scenery lost from editable history")
            for name in assets {
                try check(reopened.files["apps/" + package + "/" + name] == bytes, "asset lost: " + name)
            }
            for bad in ["../key.wav", "secrets/key.wav", ".git/config", "a/../key.bin"] {
                try check(!ProjectHistory.sourcePathAllowed("apps/" + package + "/" + bad), "unsafe asset allowed")
            }
            try check(ProjectHistory.sourcePathAllowed("assets/key.wav"), "attachment rejected by extension")
            try check(!ProjectHistory.sourcePathAllowed("assets/../key.wav"), "attachment escaped its folder")
            try check(ProjectHistory.sourcePathAllowed(String(repeating: "folder/", count: 80) + "app.bin"), "long path rejected")
            let asset = copy.workspace.appendingPathComponent(path)
            try Data(count: (8 << 20) + 1).write(to: asset)
            try refused { _ = try history.beginToolBuild(workspace: copy.workspace, package: package) }
            try fm.removeItem(at: asset)
            try fm.createSymbolicLink(at: asset, withDestinationURL: artifact)
            try refused { _ = try history.beginToolBuild(workspace: copy.workspace, package: package) }
        }
        for (layout, package) in [(BuildCardSource.Layout.deadWest, "mod123456789"), (.roadkill, "modabcdef123")] {
            let source = BuildCardSource(language: .c, package: package, layout: layout)
            let original = root.appendingPathComponent("original-" + layout.rawValue)
            var relative = source.requiredPaths.map { String($0.dropFirst(source.directory.count + 1)) }
            if layout == .deadWest { relative += ["build/bank.ul", "build/timing.z", "build/textures.h", "build/west_art.h", "build/west-art/frame.z", "vendor/header.h"] }
            for path in relative {
                let file = original.appendingPathComponent(path)
                try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
                try Data(("source-" + path).utf8).write(to: file)
            }
            // Optional real source fixture is copied read-only through the same normal ModSource operation.
            if layout == .deadWest, CommandLine.arguments.count == 3 {
                try fm.removeItem(at: original)
                try fm.copyItem(at: URL(fileURLWithPath: CommandLine.arguments[2]), to: original)
            }
            let freshRoot = scratch.appendingPathComponent("fresh-" + layout.rawValue)
            let freshLeaf = freshRoot.appendingPathComponent("apps/fresh")
            try fm.createDirectory(at: freshLeaf.deletingLastPathComponent(), withIntermediateDirectories: true)
            try fm.copyItem(at: original, to: freshLeaf)
            try? fm.removeItem(at: freshLeaf.appendingPathComponent(".violet-mod.json"))
            try check(BuildCardHistory.freshSource(in: freshRoot, package: "fresh", work: nil, scratch: scratch, title: "Game") != nil,
                      "supported fresh game layout was not eligible for explicit registration")
            try Data("ambiguous source".utf8).write(to: freshLeaf.appendingPathComponent("phone.c"))
            try check(BuildCardSource.resolved(package: "fresh", in: freshRoot) == nil, "ambiguous game entry silently selected")
            try fm.removeItem(at: freshLeaf.appendingPathComponent("phone.c"))
            let staged = scratch.appendingPathComponent("projects/" + package), leaf = staged.appendingPathComponent("apps/" + package)
            try ModSource.copy(source: original, destination: leaf, package: package, original: "dead-west", title: "Game Mod",
                attribution: ["originalArtifactSHA256": digest])
            try history.registerMod(workspace: staged, leaf: leaf, package: package, original: "dead-west", title: "Game Mod",
                origin: .init(attribution: "Author", repository: "fixture/game", release: nil, sourceRevision: digest), parentWorkspace: nil)
            guard let native = try history.nativeSource(identity: package, editableRoot: editable, chatScratch: scratch) else { throw Failed.assertion("missing registered source") }
            try check(native.primaryPath == source.entry, "wrong game primary path")
            try check(MacLocalBuildSteps.hasNativeSource(native.workspace, name: package), "managed builder cannot recognize source")
            if layout == .deadWest {
                for path in ["build/west.js", "build/bank.ul", "build/west-art/frame.z"] where fm.fileExists(atPath: leaf.appendingPathComponent(path).path) {
                    try check(native.files[source.directory + "/" + path] == Data(contentsOf: leaf.appendingPathComponent(path)), "source asset lost")
                }
            }
            guard let firstBuild = try history.beginToolBuild(workspace: native.workspace, package: package) else { throw Failed.assertion("no build ticket") }
            try check(firstBuild.inputs.layout == layout, "checkpoint forgot game layout")
            let artifact = native.workspace.appendingPathComponent("artifact")
            try Data("fixture compiler success".utf8).write(to: artifact)
            let first = try history.completeToolBuild(firstBuild, artifact: artifact, toolchain: "isolated fixture")
            let primary = native.workspace.appendingPathComponent(source.entry)
            let old = try Data(contentsOf: primary)
            try (old + Data("\nedit".utf8)).write(to: primary)
            guard let secondBuild = try history.beginToolBuild(workspace: native.workspace, package: package) else { throw Failed.assertion("no second ticket") }
            try Data("fixture compiler revision two".utf8).write(to: artifact)
            let second = try history.completeToolBuild(secondBuild, artifact: artifact, toolchain: "isolated fixture")
            try check(first.projectID == second.projectID && first.checkpoint != second.checkpoint, "edit duplicated project")
            let buildID = UUID()
            let selected = try history.prepareCard(buildID: buildID, title: "Display title can change", proposedPackage: "wrong",
                brief: "Change label", replacing: nil, liveLanguage: nil, reservedPackages: [], editingProjectID: first.projectID, expectedCheckpoint: second.checkpoint)
            try check(selected.id == first.projectID && selected.packageName == package, "explicit project proposal lost identity")
            try refused { _ = try history.prepareCard(buildID: UUID(), title: "Wrong", proposedPackage: "wrong", brief: "Change label", replacing: nil,
                liveLanguage: nil, reservedPackages: [], editingProjectID: first.projectID, expectedCheckpoint: first.checkpoint) }
            try refused { _ = try history.prepareCard(buildID: UUID(), title: "Wrong", proposedPackage: "wrong", brief: "Change label", replacing: nil,
                liveLanguage: nil, reservedPackages: [], editingProjectID: first.projectID, expectedCheckpoint: second.checkpoint, expectedSourceGeneration: UUID()) }
            _ = try ProjectSourceRestore(history: history).restore(projectID: first.projectID, checkpoint: first.checkpoint, expectedCurrent: second.checkpoint)
            guard let restored = try history.nativeSource(identity: package, editableRoot: editable) else { throw Failed.assertion("no restored source") }
            try check(restored.primaryPath == source.entry && restored.files[source.entry] == old, "restored game source differs")
            try check(restored.files.filter { $0.key.contains("/build/") } == firstBuild.inputs.files.filter { $0.key.contains("/build/") }, "restored assets differ")
            let candidates = try history.registeredModCandidates(original: "dead-west", sourceDigest: digest)
            try check(candidates.count == (layout == .deadWest ? 1 : 2), "exact source must return one or explicit ambiguity")
            try check(try history.registeredModCandidates(original: "wrong", sourceDigest: digest).isEmpty, "original package mismatch matched")
            try check(try history.registeredModCandidates(original: "dead-west", sourceDigest: String(repeating: "b", count: 64)).isEmpty,
                      "artifact mismatch matched")
            try check(try history.registeredModCandidates(original: "dead-west", sourceDigest: digest).contains { $0.id == first.projectID }, "restore lost exact provenance")
            print("PASS \(layout.rawValue): normal registration, exact source/assets, managed layout, real Git checkpoints/restore, edit identity, stale refusal")
        }
        try check(!ProjectHistory.sourcePathAllowed("apps/mod123456789/.violet-mod.json"), "mod identity included")
        try check(!ProjectHistory.sourcePathAllowed("apps/mod123456789/build/west-art/../frame.z"), "path escape included")
        let unsupported = scratch.appendingPathComponent("projects/mod000000000"), leaf = unsupported.appendingPathComponent("apps/mod000000000")
        try fm.createDirectory(at: leaf, withIntermediateDirectories: true)
        let marker = ["privateDerivative":"true", "package":"mod000000000", "originalPackage":"dead-west", "title":"Unsupported"]
        try JSONEncoder().encode(marker).write(to: leaf.appendingPathComponent(".violet-mod.json"))
        try refused { try history.registerMod(workspace: unsupported, leaf: leaf, package: "mod000000000", original: "dead-west", title: "Unsupported",
            origin: .init(attribution: "Author", repository: nil, release: nil, sourceRevision: nil), parentWorkspace: nil) }
        try check(try history.registeredModCandidates(original: "dead-west", sourceDigest: digest).count == 2, "ambiguous forks must stay distinct")
        print("PASS unsupported layout refuses registration; identity and path escape excluded; exact provenance ambiguity retained")
    }
}
