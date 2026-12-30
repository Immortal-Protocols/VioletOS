import Foundation

struct BuilderSummary {
    var id = "inventory"
    var rawID: String?
    var build: (name: String, appName: String?)
    var sourceWorkspace: URL?
}

@main enum ModPreparedForkHost {
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("mod-prepared-" + UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let source = root.appendingPathComponent("release")
        try fm.createDirectory(at: source, withIntermediateDirectories: true)
        let code = "#!/bin/python3\nprint('release')\n"
        try Data(code.utf8).write(to: source.appendingPathComponent("main.py"))
        let app = DirectoryApp(repo: "owner/app", owner: "owner", package: "app", title: "Original", blurb: "", kind: .tools, updated: nil)
        var request = ModRequest(app)
        request.verifiedSource = .init(folder: source, repository: app.repo, release: "v1", revision: String(repeating: "a", count: 40), artifactDigest: ModSourceIdentity.hash(Data(code.utf8)))
        let project = root.appendingPathComponent(request.id)
        var registrations = 0
        request.prepare(support: root, checkout: root, privateWorkspace: project, fetched: source) { leaf, _ in
            let marker = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: leaf.appendingPathComponent(".violet-mod.json")))
            precondition(marker["originalPackage"] == "app" && marker["release"] == "v1")
            precondition(marker["sourceRevision"] == String(repeating: "a", count: 40))
            precondition(marker["originalArtifactSHA256"] == ModSourceIdentity.hash(Data(code.utf8)))
            registrations += 1
        }
        precondition(request.privateSource != nil && registrations == 1)
        request.prepare(support: root, checkout: root, privateWorkspace: project, fetched: source) { _, _ in registrations += 1 }
        precondition(registrations == 1, "same operation registered duplicate fork")
        precondition(try! String(contentsOf: source.appendingPathComponent("main.py"), encoding: .utf8) == code)
        var refused = ModRequest(app)
        let refusedProject = root.appendingPathComponent(refused.id)
        refused.prepare(support: root, checkout: root, privateWorkspace: refusedProject, fetched: source) { _, _ in throw CocoaError(.fileWriteUnknown) }
        precondition(refused.privateSource == nil)
        precondition(!fm.fileExists(atPath: refusedProject.appendingPathComponent("python/" + refused.id).path))
        for (label, files, pending) in [
            ("nested", ["violet/Cargo.toml": "[package]\nname = \"app\"\n", "violet/src/main.rs": "fn main() {}", "violet/assets/art.bin": "art"], true),
            ("workspace", ["Cargo.toml": "[workspace]\nmembers = [\"apps/app\"]\n", "apps/app/Cargo.toml": "[package]\nname = \"app\"\n", "apps/app/src/main.rs": "fn main() {}"], true),
            ("package-spelling", ["Cargo.toml": "[package]\nname='app'\n", "src/main.rs": "fn main() {}"], true),
            ("c-entry", ["src/game.c": "int main(void) { return 0; }", "assets/scene.bin": "scene"], true),
            ("regular", ["Cargo.toml": "[package]\nname = \"app\"\n", "src/main.rs": "fn main() {}"], false)
        ] {
            let importRoot = root.appendingPathComponent(label)
            for (name, contents) in files {
                let file = importRoot.appendingPathComponent(name)
                try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
                try Data(contents.utf8).write(to: file)
            }
            var staged = ModRequest(app)
            let stagedRoot = root.appendingPathComponent(staged.id)
            var preparations = 0
            staged.prepare(support: root, checkout: root, privateWorkspace: stagedRoot, fetched: importRoot,
                prepareFork: { leaf, title, requiresPreparation in
                    precondition(requiresPreparation == pending && !title.isEmpty)
                    precondition(fm.fileExists(atPath: leaf.appendingPathComponent(".violet-mod.json").path))
                    preparations += 1
                })
            guard let copy = staged.privateSource else { fatalError(staged.sourceNotice) }
            precondition(staged.requiresPreparation == pending && preparations == 1)
            precondition(staged.prompt.contains("call app_source(name: newPackage)"))
            precondition(staged.prompt.contains("The private copy needs build preparation.") == pending)
            for (name, contents) in files {
                precondition(try! String(contentsOf: importRoot.appendingPathComponent(name), encoding: .utf8) == contents)
                precondition(fm.fileExists(atPath: copy.appendingPathComponent(name).path))
            }
            if pending {
                try Data("pending owner edit".utf8).write(to: copy.appendingPathComponent("owner-edit.txt"))
                staged.prepare(support: root, checkout: root, privateWorkspace: stagedRoot, fetched: importRoot,
                    prepareFork: { _, _, _ in preparations += 1 })
                precondition(preparations == 1)
                precondition(try! String(contentsOf: copy.appendingPathComponent("owner-edit.txt"), encoding: .utf8) == "pending owner edit")
            }
        }
        // A second explicit Mod of an original must never reuse its earlier derivative.
        // The selected item's package and source are authoritative even with matching titles.
        var reserved = Set<String>()
        for package in ["app", "ownapp", "mod123456789", "app"] {
            let selected = root.appendingPathComponent("selected-" + UUID().uuidString)
            try fm.createDirectory(at: selected, withIntermediateDirectories: true)
            let script = "#!/bin/python3\nprint('" + package + "')\n"
            try Data(script.utf8).write(to: selected.appendingPathComponent("main.py"))
            let item = DirectoryApp(repo: "", owner: "owner", package: package, title: "Shared title", blurb: "", kind: .tools, updated: nil)
            var fork = ModRequest(item)
            let folder = root.appendingPathComponent(fork.id)
            fork.prepare(support: root, checkout: root, privateWorkspace: folder, fetched: selected)
            guard let leaf = fork.privateSource else { fatalError(fork.sourceNotice) }
            let marker = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: leaf.appendingPathComponent(".violet-mod.json")))
            precondition(marker["originalPackage"] == package && marker["package"] == fork.id)
            precondition(fork.id != package && reserved.insert(fork.id).inserted)
            precondition(try! String(contentsOf: leaf.appendingPathComponent("main.py"), encoding: .utf8) == script)
            precondition(try! String(contentsOf: selected.appendingPathComponent("main.py"), encoding: .utf8) == script)
        }
        print("ModPreparedForkHost: provenance, regular and unfamiliar layout copies, pending retries, originals and rollback passed")
    }
}
