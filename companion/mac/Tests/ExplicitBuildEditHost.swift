// Explicit card selection joins the real persisted allocation path. No model, compiler, or device runs.
import Foundation

@main
enum ExplicitBuildEditHost {
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("explicit-build-edit-" + UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("workspace")
        try fm.createDirectory(at: workspace, withIntermediateDirectories: true)
        let support = root.appendingPathComponent("support")
        let git = URL(fileURLWithPath: "/usr/bin/git")
        for language in AppLanguagePolicy.Language.allCases {
            let history = BuildCardHistory(support: support, workspace: workspace, gitExecutable: git)
            let firstBuild = UUID()
            let first = try history.prepareCard(buildID: firstBuild, title: "Counter", proposedPackage: "app" + language.rawValue,
                brief: "", replacing: nil, liveLanguage: language, reservedPackages: [])
            let separate = try history.prepareCard(buildID: UUID(), title: "Counter", proposedPackage: first.packageName,
                brief: "", replacing: nil, liveLanguage: nil, reservedPackages: [first.packageName])
            precondition(separate.id != first.id && separate.packageName != first.packageName, "matching title is not an edit")
            var selection = BuildCardActions.EditSelection()
            selection.select(buildID: firstBuild.uuidString, title: "Counter", chat: "one-chat")
            // Recreate the history object as after restart; no live MacBuild or guessed language exists.
            let reopened = BuildCardHistory(support: support, workspace: workspace, gitExecutable: git)
            let editBuild = UUID()
            let edited = try reopened.prepareCard(buildID: editBuild, title: "Renamed Counter", proposedPackage: "wrongslug",
                brief: "Add two per tap", replacing: selection.replacement(explicit: nil, in: "one-chat"),
                liveLanguage: nil, reservedPackages: [first.packageName, separate.packageName])
            precondition(edited.id == first.id && edited.packageName == first.packageName && edited.language.rawValue == language.rawValue,
                         "explicit saved card must retain UUID, package and language across restart")
            selection.accepted(replacing: firstBuild.uuidString, in: "one-chat")
            precondition(selection.replacement(explicit: nil, in: "one-chat") == nil, "successful edit selection is one-shot")
        }
        print("ExplicitBuildEditHost: Rust/Python/C identity, fresh same-title project and restart selection passed")
    }
}
