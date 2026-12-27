import Foundation
@main enum ChatProjectProposalHost {
    static func main() throws {
        let root = URL(fileURLWithPath: CommandLine.arguments[1])
        let git = URL(fileURLWithPath: CommandLine.arguments[2])
        let fm = FileManager.default
        var passed = 0
        func check(_ condition: Bool, _ message: String) { precondition(condition, message); passed += 1 }
        for language in AppLanguagePolicy.Language.allCases {
            let support = root.appendingPathComponent(language.rawValue)
            let workspace = support.appendingPathComponent("workspace")
            try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
            let history = BuildCardHistory(support: support, workspace: workspace, gitExecutable: git)
            let request = "Make me a counter app called Plum Steps. Show a big number starting at zero and a purple button labeled Add 3 that adds three per tap."
            let ask = LocalBuildAsk.proposal(in: request)
            check(ask?.brief == request, "Inkling proposes the full owner request")
            let create = ChatProjectProposal.Turn(id: "first", chat: "owner", request: request, selected: nil)
            func local(_ turn: ChatProjectProposal.Turn, selection: Bool = false) -> [String: String] {
                turn.localAskContext(hasEditSelection: selection, emptyCatalog: (try? history.hasEmptyProjectCatalog()) == true)
            }
            let saved = try JSONEncoder().encode(local(create))
            let context = try JSONDecoder().decode([String: String].self, from: saved)
            check(ChatProjectProposal.target(context, chat: "owner") == .newProject, "first direct Inkling card must build")
            check(ChatProjectProposal.target(context, chat: "other") == .clarify, "owner mismatch")
            check(ChatProjectProposal.target(local(create, selection: true), chat: "owner") == .clarify, "unresolved edit")
            check(create.resolve("") == .clarify, "unmarked model response stays ambiguous")
            let catalog = support.appendingPathComponent("project-history/catalog.json")
            try fm.createDirectory(at: catalog.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("invalid".utf8).write(to: catalog)
            check(ChatProjectProposal.target(local(create), chat: "owner") == .clarify, "unreadable catalog")
            try fm.removeItem(at: catalog)
            let firstID = UUID()
            let original = try history.prepareCard(buildID: firstID, title: "Same Title", proposedPackage: "ctr" + language.rawValue,
                brief: "", replacing: nil, liveLanguage: language, reservedPackages: [])
            check(ChatProjectProposal.target(local(create), chat: "owner") == .clarify, "do not duplicate an existing project")
            let descriptor = BuildCardSource(language: language, package: original.packageName)
            func record(_ id: UUID, _ text: String) throws -> BuildCardHistory.Receipt {
                let folder = workspace.appendingPathComponent(id.uuidString)
                try descriptor.write(text, title: "Same Title", caps: [], in: folder)
                let snapshot = try BuildCardHistory.capture(descriptor, in: folder)
                let artifact = folder.appendingPathComponent("artifact")
                try Data("fixture".utf8).write(to: artifact)
                return try history.record(buildID: id, title: "Same Title", snapshot: snapshot, artifact: artifact, toolchain: "fixture")
            }
            let first = try record(firstID, "original")
            try fm.createDirectory(at: workspace.appendingPathComponent("edits"), withIntermediateDirectories: true)
            let native = try history.nativeSource(identity: original.packageName, editableRoot: workspace.appendingPathComponent("edits"))!
            let ref = ChatProjectProposal.Reference(id: native.project.id, package: native.project.packageName,
                language: native.project.language.rawValue, checkpoint: native.checkpoint, generation: native.project.sourceGeneration)
            var turn = ChatProjectProposal.Turn(id: "owner-turn", chat: "owner", request: "Make it count by twos", selected: nil)
            turn.lookup(); turn.record(ref)
            check(turn.resolve("BUILD: Same Title | Add two") == .clarify, "lookup alone must not pick an app")
            let response = "PROJECT_EDIT: \(ref.id.uuidString)\nBUILD: Same Title | Add two"
            let metadata = ChatProjectProposal.metadata(turn.resolve(response), chat: "owner", turn: turn.id)
            let encoded = try JSONEncoder().encode(ChatFile.Line(id: "proposal", user: false, text: "", at: Date(), proposalContext: metadata))
            let restored = try JSONDecoder().decode(ChatFile.Line.self, from: encoded)
            check(ChatProjectProposal.target(restored.proposalContext, chat: "owner") == .edit(ref), "model switch/restart preserves exact proposal identity")
            check(ChatProjectProposal.target(metadata, chat: "other") == .clarify, "owner boundary")
            let pinned = ChatProjectProposal.Turn(id: "peak", chat: "owner",
                request: "Change Peak Score to blue. Do not create a new app.", selected: ref)
            let proposal = "BUILD: Peak Score | Make it blue"
            let pinnedContext = ChatProjectProposal.metadata(pinned.resolve(proposal, chatGPT: true), chat: pinned.chat, turn: pinned.id)
            guard case .edit(let edit) = ChatProjectProposal.target(pinnedContext, chat: "owner") else {
                preconditionFailure("negated new app must not allocate another project")
            }
            check(edit == ref && pinned.resolve(response, chatGPT: true) == .edit(ref), "exact selection wins")
            check(pinned.resolve("PROJECT_NEW\n" + proposal, chatGPT: true) == .clarify, "conflicting creation")
            check(pinned.resolve("PROJECT_EDIT: \(UUID())", chatGPT: true) == .clarify, "conflicting ID")
            let missing = ChatProjectProposal.Turn(id: "missing", chat: "owner", request: "new app", selected: nil, hasSelectedCard: true)
            check(missing.resolve(proposal, chatGPT: true) == .clarify, "missing card cannot become creation")
            let secondID = UUID()
            let second = try history.prepareCard(buildID: secondID, title: "Renamed", proposedPackage: "differenttitle", brief: "",
                replacing: nil, liveLanguage: nil, reservedPackages: [], editingProjectID: edit.id,
                expectedCheckpoint: edit.checkpoint, expectedSourceGeneration: edit.generation)
            check(second.id == original.id && second.packageName == original.packageName && second.language == original.language, "exact edit identity")
            let stage = workspace.appendingPathComponent(second.packageName + "-" + secondID.uuidString.prefix(6))
            try fm.createDirectory(at: stage, withIntermediateDirectories: true)
            let seed = try history.sourceSeedForBuild(buildID: secondID, includeWriterContext: false)!
            try history.stageSourceSeed(seed, in: stage)
            let writer = ProjectFileWriter(root: stage, source: descriptor, files: seed.inputs.files)
            _ = try writer.perform(["operation": "edit", "path": descriptor.entry,
                "sha256": ProjectFileWriter.hash(Data("original".utf8)), "oldText": "original", "text": "edited"])
            try writer.requireChanges()
            let artifact = stage.appendingPathComponent("artifact")
            try Data("edited fixture".utf8).write(to: artifact)
            let edited = try history.record(buildID: secondID, title: "Renamed",
                snapshot: history.captureCurrentInputs(buildID: secondID, in: stage), artifact: artifact, toolchain: "fixture")
            check(edited.checkpoint != first.checkpoint, "new Git checkpoint")
            let gitHistory = try ProjectHistory(root: support.appendingPathComponent("project-history/git"), gitExecutable: git)
            let restoredFolder = workspace.appendingPathComponent("restored")
            try gitHistory.restore(projectID: original.id, revision: edited.checkpoint, to: restoredFolder)
            let restoredSource = try Data(contentsOf: restoredFolder.appendingPathComponent(descriptor.entry))
            check(restoredSource == Data("edited".utf8), "real Git restore retains edited project source")
            do {
                _ = try history.prepareCard(buildID: UUID(), title: "Stale generation", proposedPackage: original.packageName,
                    brief: "", replacing: nil, liveLanguage: nil, reservedPackages: [], editingProjectID: ref.id,
                    expectedCheckpoint: edited.checkpoint, expectedSourceGeneration: UUID())
                preconditionFailure("stale generation accepted")
            } catch { passed += 1 }

            do {
                _ = try history.prepareCard(buildID: UUID(), title: "Stale", proposedPackage: original.packageName, brief: "",
                    replacing: nil, liveLanguage: nil, reservedPackages: [], editingProjectID: ref.id,
                    expectedCheckpoint: ref.checkpoint, expectedSourceGeneration: ref.generation)
                preconditionFailure("stale proposal accepted")
            } catch { passed += 1 }
            var changed = turn
            changed.record(.init(id: ref.id, package: ref.package, language: ref.language, checkpoint: "changed", generation: ref.generation))
            check(changed.resolve(response) == .clarify, "changing source in same turn is ambiguous")
            check(turn.resolve("PROJECT_EDIT: \(UUID())\nBUILD: Nope | Edit") == .clarify, "uninspected exact ID refused")
            let selected = ChatProjectProposal.Turn(id: "selected", chat: "owner", request: "Make it blue", selected: ref)
            check(ChatProjectProposal.target(local(selected, selection: true), chat: "owner") == .edit(ref), "Inkling keeps the selected edit")
            check(selected.resolve("BUILD: Different title | Blue") == .edit(ref), "explicit card captured at request time")
            let fresh = ChatProjectProposal.Turn(id: "fresh", chat: "owner", request: "Make a new game", selected: ref)
            check(fresh.resolve("BUILD: New Game | New") == .newProject, "new project ignores old card selection")
            check(fresh.resolve(response) == .clarify, "new request cannot silently edit")
            check(ChatProjectProposal.target(nil, chat: "owner") == .clarify, "legacy proposal needs clarification")
            let polite = ChatProjectProposal.Turn(id: "polite", chat: "owner", request: "Could you change the counter to blue?", selected: nil)
            check(polite.resolve("BUILD: Counter | Make it blue") == .clarify, "unmarked polite edit must not allocate a new project")
            let ordinary = ChatProjectProposal.Turn(id: "ordinary", chat: "owner", request: "Build a timer", selected: nil)
            check(ordinary.resolve("BUILD: Timer | Timer") == .clarify, "unmarked intent is ambiguous")
            check(ordinary.resolve("PROJECT_NEW\nBUILD: Timer | Timer") == .newProject, "explicit new proposal still works")

            let inkling = ChatProjectProposal.Turn(id: "local", chat: "owner", request: "Make it count by twos",
                                                   selected: ref, selectedTitle: "Same Title")
            let structured = "BUILD: Same Title | Count by twos"
            check(inkling.localTarget(structured, title: "Same Title") == .edit(ref), "verified local proposal")
            check(turn.localTarget(structured, title: "Same Title") == .clarify, "lookup cannot select an Inkling edit")
            for answer in ["I updated it.", structured + "\n" + structured, "BUILD: Same Title |", "BUILD: Other | update",
                           "PROJECT_NEW\n" + structured, "PROJECT_EDIT: " + UUID().uuidString + "\n" + structured] {
                check(inkling.localTarget(answer, title: "Same Title") == .clarify, "incomplete or conflicting local proposal")
            }
            _ = try history.prepareCard(buildID: UUID(), title: "The Same Title", proposedPackage: "second",
                brief: "", replacing: nil, liveLanguage: language, reservedPackages: [])
            let conflicting = try history.allowsLocalProposal(id: ref.id, title: "Same Title", request: "Make The Same Title count by twos")
            let precise = try history.allowsLocalProposal(id: ref.id, title: "Same Title", request: "Make Same Title count by twos")
            check(!conflicting && precise, "a different registered title vetoes the suggestion")
            _ = try history.prepareCard(buildID: UUID(), title: "Same Title", proposedPackage: "third",
                brief: "", replacing: nil, liveLanguage: language, reservedPackages: [])
            let ambiguous = try history.allowsLocalProposal(id: ref.id, title: "Same Title", request: "Make it count by twos")
            check(!ambiguous, "duplicate title cannot identify the approval card")

            let other = ChatProjectProposal.Reference(id: UUID(), package: "other", language: ref.language, checkpoint: nil, generation: nil)
            turn.record(other)
            check(turn.resolve(response) == .edit(ref), "multiple inspected sources need exact marker")
            check(turn.resolve(response + "\nPROJECT_NEW") == .clarify, "conflicting markers")
        }
        print("PASS: \(passed) proposal and real Git identity assertions")
    }
}
