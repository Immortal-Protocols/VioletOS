import Foundation

// Standalone reproduction of the sidebar fields used by ModRequest.
struct BuilderSummary {
    var id = "inventory"
    var rawID: String?
    var build: (name: String, appName: String?)
    var sourceWorkspace: URL?
}

@main enum FreshProjectRegistrationHost {
    enum Failure: Error { case unexpected(String) }
    static func check(_ ok: @autoclosure () throws -> Bool, _ message: String) throws {
        guard try ok() else { throw Failure.unexpected(message) }
    }

    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let mac = root.appendingPathComponent("mac-builds")
        let chat = ChatFolders(chat: root.appendingPathComponent("chats/one"), work: nil)
        try chat.prepare()
        try fm.createDirectory(at: mac, withIntermediateDirectories: true)
        let git = URL(fileURLWithPath: "/usr/bin/git")
        let history = BuildCardHistory(support: root, workspace: mac, gitExecutable: git)
        let catalogFile = root.appendingPathComponent("project-history/catalog.json")
        func coordinator() throws -> ProjectCoordinator {
            try ProjectCoordinator(catalog: ProjectCatalog(file: catalogFile, workspaceRoot: mac),
                history: ProjectHistory(root: root.appendingPathComponent("project-history/git"),
                                        gitExecutable: git, writableRoots: [mac]),
                stagingRoot: mac.appendingPathComponent("project-staging"))
        }
        func seed(_ folder: URL, _ name: String) throws -> URL {
            let app = folder.appendingPathComponent("apps/" + name)
            try fm.createDirectory(at: app.appendingPathComponent("src"), withIntermediateDirectories: true)
            try Data("[package]\nname = \"\(name)\"\n".utf8).write(to: app.appendingPathComponent("Cargo.toml"))
            try Data("fn main() {}\n".utf8).write(to: app.appendingPathComponent("src/main.rs"))
            return app
        }
        func selected(_ folder: URL, _ name: String) throws -> URL {
            guard let path = MacLocalBuildSteps.toolWorkspace(name: name, explicit: folder.path,
                authored: chat.work, scratch: chat.scratch, installed: nil), path.path == folder.path
            else { throw Failure.unexpected("tool workspace selection") }
            return path
        }

        let app = DirectoryApp(repo: "example/clock", owner: "example", package: "clock",
                               title: "Clock", blurb: "", kind: .games, updated: nil)
        let original = try seed(root.appendingPathComponent("fixture"), app.package)
        let origin = ProjectCatalog.Origin(attribution: app.owner, repository: app.repo, release: nil, sourceRevision: nil)
        func build(_ path: URL, _ name: String, title: String? = nil) throws -> ProjectCatalog.Project {
            let intent = title.flatMap { BuildCardHistory.freshSource(in: path, package: name, work: nil, scratch: chat.scratch, title: $0) }
            guard let ticket = try history.beginToolBuild(workspace: path, package: name, fresh: intent)
            else { throw Failure.unexpected("missing ticket for " + name) }
            let artifact = path.appendingPathComponent("fixture.bin")
            try Data(name.utf8).write(to: artifact)
            let receipt = try history.completeToolBuild(ticket, artifact: artifact, toolchain: "host fixture")
            let project = try coordinator().edit(projectID: ticket.projectID)
            try check(receipt.projectID == ticket.projectID && receipt.checkpoint == project.currentCheckpoint,
                      "checkpoint identity")
            try check(history.hasReceipt(buildID: ticket.id), "missing receipt")
            if project.creation == .fork {
                try history.recordInstalled(buildID: ticket.id, device: "paired")
                let active = try history.installedVoiceProject(package: name, phone: "paired",
                    digest: receipt.artifactSHA256, confirmedPromotion: false)
                try check(active?.id == project.id && active?.creation == .fork, "installed fork lost identity")
            }
            return project
        }
        let direct = chat.scratch.appendingPathComponent("new")
        _ = try seed(direct, "fresh")
        try check(try history.beginToolBuild(workspace: direct, package: "fresh") == nil, "implicit adoption")
        try check(!fm.fileExists(atPath: catalogFile.path), "implicit catalog")
        func eligible(_ path: URL, _ name: String) -> Bool {
            BuildCardHistory.freshSource(in: path, package: name, work: nil, scratch: chat.scratch, title: nil) != nil
        }
        try check(eligible(direct, "fresh") && !eligible(original.deletingLastPathComponent().deletingLastPathComponent(), app.package),
                  "workspace scope")
        let fresh = try build(selected(direct, "fresh"), "fresh", title: "Counter")
        try check(fresh.creation == .original && fresh.packageName == "fresh", "direct identity")
        let retried = try build(direct, "fresh")
        try check(retried.id == fresh.id, "retry changed UUID")
        try check(!eligible(direct, "fresh"), "already built folder considered fresh")
        let python = chat.scratch.appendingPathComponent("second")
        try BuildCardSource(language: .python, package: "second").write("print(1)", title: "Counter", caps: [], in: python)
        try check(eligible(python, "second"), "loose python")
        let second = try build(python, "second", title: "Counter")
        try check(second.id != fresh.id && second.language == .python, "same title merged")
        print("PASS Direct Rust and Python checkpointed, same title stayed distinct, retry retained UUID")
        var mod = ModRequest(app)
        let package = mod.id
        let staged = chat.projectWorkspace(package)!
        mod.prepare(support: root, checkout: root, privateWorkspace: staged, fetched: original) { leaf, title in
            try history.registerMod(workspace: staged, leaf: leaf, package: package, original: app.package,
                                    title: title, origin: origin, parentWorkspace: nil)
        }
        guard let leaf = mod.privateSource else { throw Failure.unexpected(mod.sourceNotice) }
        try check(!eligible(staged, package), "Mod treated as fresh direct")
        let fork = try build(selected(staged, package), package)
        try check(fork.packageName == package && fork.trustedUpdateSource == nil && fork.creation == .fork &&
                  fork.origin == origin && fork.parentProjectID == nil, "fork identity")
        try check(try build(staged, package).id == fork.id, "fork retry")
        try check(try String(contentsOf: original.appendingPathComponent("Cargo.toml"), encoding: .utf8).contains("name = \"clock\""), "changed original")
        try check(fm.fileExists(atPath: leaf.appendingPathComponent(".violet-mod.json").path), "missing provenance")
        var privateMod = ModRequest(BuilderSummary(build: ("Counter", "fresh"), sourceWorkspace: direct))
        let childPackage = privateMod.id
        let child = chat.projectWorkspace(childPackage)!
        privateMod.prepare(support: root, checkout: root, privateWorkspace: child) { leaf, title in
            try history.registerMod(workspace: child, leaf: leaf, package: childPackage, original: "fresh",
                                    title: title, origin: origin, parentWorkspace: direct)
        }
        let derived = try build(child, childPackage)
        try check(derived.parentProjectID == fresh.id && derived.id != fresh.id && derived.packageName != fresh.packageName,
                  "parent identity")
        try check(try coordinator().edit(projectID: fresh.id) == retried, "fork changed parent")
        print("PASS Publisher Mod and owned Mod retained package, provenance and distinct history")
        var refused = ModRequest(app)
        let badName = refused.id
        let badRoot = chat.projectWorkspace(badName)!
        refused.prepare(support: root, checkout: root, privateWorkspace: badRoot, fetched: original) { leaf, title in
            try history.registerMod(workspace: badRoot, leaf: leaf, package: badName, original: "wrong",
                                    title: title, origin: origin, parentWorkspace: nil)
        }
        try check(refused.privateSource == nil && !fm.fileExists(atPath: badRoot.appendingPathComponent("apps/" + badName).path)
                  && !fm.fileExists(atPath: root.appendingPathComponent("mod-requests/" + badName + ".txt").path),
                  "refusal failed to unwind")
        try check(try coordinator().projects.count == 4, "failed registration left catalog row")
        print("PASS Mismatched Mod refused and rolled back")
        let work = root.appendingPathComponent("authorized")
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        for (parent, sourceRoot) in [(retried, direct), (second, python)] {
            var request = ModRequest(BuilderSummary(build: (parent.title, parent.packageName), sourceWorkspace: sourceRoot))
            let name = request.id
            let stage = chat.projectWorkspace(name)!
            request.prepare(support: root, checkout: root, privateWorkspace: stage) { leaf, title in
                try history.registerMod(workspace: stage, leaf: leaf, package: name, original: parent.packageName,
                    title: title, origin: origin, parentWorkspace: sourceRoot)
            }
            guard let project = try coordinator().projects.first(where: { $0.packageName == name }),
                  let source = request.privateSource else { throw Failure.unexpected(request.sourceNotice) }
            try check(project.parentProjectID == parent.id && project.currentCheckpoint == nil, "fork selection")
            let model = BuildCardSource(language: parent.language == .rust ? .rust : .python, package: name)
            let entry = stage.appendingPathComponent(model.entry)
            let preview = Data("staged \(name)".utf8)
            try preview.write(to: entry)
            try check(source.path == stage.appendingPathComponent(model.directory).path, "wrong folder")
            do {
                _ = try history.nativeSource(identity: name, editableRoot: work)
                throw Failure.unexpected("unscoped lookup")
            } catch BuildCardHistory.SourceFailure.noCheckpoint {}
            let unrelated = root.appendingPathComponent("other-scratch")
            let impostor = unrelated.appendingPathComponent("projects/" + name)
            try fm.createDirectory(at: impostor.deletingLastPathComponent(), withIntermediateDirectories: true)
            try fm.copyItem(at: stage, to: impostor)
            do {
                _ = try history.nativeSource(identity: name, editableRoot: work, chatScratch: unrelated)
                throw Failure.unexpected("copied marker accepted")
            } catch BuildCardHistory.Failure.unsafePath {}
            guard let first = try history.nativeSource(identity: name, editableRoot: work, chatScratch: chat.scratch)
            else { throw Failure.unexpected("staged Mod missing") }
            try check(first.files[model.entry] == preview && first.checkpoint == nil &&
                      first.payload["checkpoint"] == nil && first.project.id == project.id, "invented baseline")
            try check(first.workspace.path.hasPrefix(work.path + "/project-edits/") &&
                      MacLocalBuildSteps.toolWorkspace(name: name, explicit: first.workspace.path,
                        authored: work, scratch: chat.scratch, installed: nil)?.path == first.workspace.path, "build root")
            let edited = Data((parent.language == .rust ? "fn main() { println!(\"9\"); }" : "print(9)").utf8)
            try edited.write(to: first.workspace.appendingPathComponent(model.entry))
            let pending = try history.nativeSource(identity: project.id.uuidString, editableRoot: work, chatScratch: chat.scratch)
            try check(pending?.files[model.entry] == edited, "pending edit overwritten")
            let built = try build(first.workspace, name)
            try check(built.id == project.id && built.successfulCheckpoints.count == 1, "baseline build required")
            let reopened = try history.nativeSource(identity: name, editableRoot: work)
            try check(reopened?.checkpointFiles[model.entry] == edited, "first edit not committed")
            try check(try coordinator().edit(projectID: parent.id) == parent, "changed parent")
            print("PASS \(parent.language) staged fork, rejected other chat, draft retained, first checkpoint captured edit")

        }
        guard let stale = try history.beginToolBuild(workspace: direct, package: "fresh") else {
            throw Failure.unexpected("missing retry ticket")
        }
        let moved = chat.scratch.appendingPathComponent("previous")
        try fm.moveItem(at: direct, to: moved)
        try fm.copyItem(at: moved, to: direct)
        do {
            _ = try history.completeToolBuild(stale, artifact: direct.appendingPathComponent("fixture.bin"), toolchain: "fixture")
            throw Failure.unexpected("accepted replacement during compile")
        } catch BuildCardHistory.Failure.staleBuild {}
        do {
            _ = try history.beginToolBuild(workspace: direct, package: "fresh")
            throw Failure.unexpected("replacement took over original")
        } catch BuildCardHistory.Failure.unregisteredWorkspace {}
        try check(!history.hasReceipt(buildID: stale.id), "stale build generated receipt")
        print("PASS Replacing the working folder invalidated the ticket and prevented takeover")
        // A normal Mac card uses <package>-<six characters>, not the canonical project directory.
        // Exercise both the scoped sidebar ID and the unscoped saved card ID.
        for language in [AppLanguagePolicy.Language.rust, .python] {
            let id = UUID(), name = "card" + language.rawValue
            let card = mac.appendingPathComponent("\(name)-\(id.uuidString.prefix(6))")
            let owner = try history.prepareCard(buildID: id, title: "Counter", proposedPackage: name,
                brief: "Use " + language.rawValue, replacing: nil, liveLanguage: nil, reservedPackages: [])
            let source = BuildCardSource(language: language, package: name)
            try source.write(language == .rust ? "fn main() {}" : "print(1)", title: "Counter", caps: [], in: card)
            let binary = card.appendingPathComponent("fixture.bin")
            try Data(name.utf8).write(to: binary)
            let receipt = try history.record(buildID: id, title: "Counter", snapshot: BuildCardHistory.capture(source, in: card),
                                             artifact: binary, toolchain: "fixture")
            let before = try coordinator().edit(projectID: owner.id)
            let reopened = BuildCardHistory(support: root, workspace: mac, gitExecutable: git)
            func forkCard(_ folder: URL, _ selected: UUID) throws -> ProjectCatalog.Project? {
                let scoped = language == .python
                var request = ModRequest(BuilderSummary(id: scoped ? "preview:" + selected.uuidString : selected.uuidString,
                    rawID: scoped ? selected.uuidString : nil, build: ("Counter", name), sourceWorkspace: folder))
                let package = request.id, selectedID = request.parentBuildID
                try check(selectedID == selected, "lost selected card ID")
                let stage = chat.projectWorkspace(package)!
                request.prepare(support: root, checkout: root, privateWorkspace: stage) { leaf, title in
                    try reopened.registerMod(workspace: stage, leaf: leaf, package: package, original: name,
                        title: title, origin: origin, parentWorkspace: folder, parentBuildID: selectedID)
                }
                let result = try coordinator().projects.first { $0.packageName == package }
                try check((request.privateSource != nil) == (result != nil), "partial Mod registration")
                return result
            }
            let child = try forkCard(card, id)
            try check(child?.parentProjectID == owner.id && child?.language == owner.language &&
                      child?.packageName != name && child?.trustedUpdateSource == nil, "lost card parent")
            let impostor = root.appendingPathComponent(card.lastPathComponent)
            try fm.copyItem(at: card, to: impostor)
            try check(try forkCard(impostor, id) == nil, "copied folder claimed the receipt")
            let unrelated = try forkCard(impostor, UUID())
            try check(unrelated != nil && unrelated?.parentProjectID == nil, "guessed parent from title or package")
            let movedCard = root.appendingPathComponent("moved-" + name)
            try fm.moveItem(at: card, to: movedCard)
            try fm.copyItem(at: movedCard, to: card)
            try check(try forkCard(card, id) == nil, "replacement folder inherited the card identity")
            try fm.removeItem(at: card)
            try fm.moveItem(at: movedCard, to: card)
            var legacy = receipt
            legacy.sourceFolderIdentity = nil
            let file = root.appendingPathComponent("project-history/builds/\(id.uuidString.lowercased()).json")
            var mismatched = try JSONSerialization.jsonObject(with: JSONEncoder().encode(receipt)) as! [String: Any]
            mismatched["projectID"] = fresh.id.uuidString
            try JSONSerialization.data(withJSONObject: mismatched).write(to: file)
            try check(try forkCard(card, id) == nil, "receipt disagrees with allocation")
            try JSONEncoder().encode(legacy).write(to: file)
            try check(try forkCard(card, id)?.parentProjectID == owner.id, "lost pre-upgrade card parent")
            try check(try forkCard(impostor, id)?.parentProjectID == nil, "legacy path matched outside mac-builds")
            try check(try coordinator().edit(projectID: owner.id) == before, "changed original card project")
            print("PASS \(language) Build card parent, legacy receipt, rejected replacement and independent same-name import")
        }
        // A control project uses the normal card allocation, then the real tool-build path.
        let project = try history.prepareCard(buildID: UUID(), title: "Counter", proposedPackage: "counter",
            brief: "Use Rust", replacing: nil, liveLanguage: .rust, reservedPackages: [])
        _ = try seed(project.sourceFolder, project.packageName)
        guard let ticket = try history.beginToolBuild(workspace: project.sourceFolder, package: project.packageName)
        else { throw Failure.unexpected("missing canonical ticket") }
        let artifact = project.sourceFolder.appendingPathComponent("fixture.bin")
        try Data("fixture artifact".utf8).write(to: artifact)
        let receipt = try history.completeToolBuild(ticket, artifact: artifact, toolchain: "host fixture")
        try check(receipt.projectID == project.id && history.hasReceipt(buildID: ticket.id), "receipt identity")
        try check(try coordinator().edit(projectID: project.id).currentCheckpoint == receipt.checkpoint, "checkpoint")
        guard let copy = try history.nativeSource(identity: project.packageName, editableRoot: chat.work),
              let retry = try history.beginToolBuild(workspace: copy.workspace, package: project.packageName)
        else { throw Failure.unexpected("missing authorized copy ticket") }
        defer { history.cancelToolBuild(retry) }
        try check(retry.projectID == project.id, "lost project identity")
        _ = try seed(direct, project.packageName)
        do {
            _ = try history.beginToolBuild(workspace: direct, package: project.packageName)
            throw Failure.unexpected("unregistered workspace took over package")
        } catch BuildCardHistory.Failure.unregisteredWorkspace {}
        print("PASS Registered canonical build checkpointed, app_source kept UUID, same-name impostor rejected")
    }
}
