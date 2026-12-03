// Compile alongside VioletAgent/BuildOutput.swift and run the resulting host executable.
import Foundation

@main
enum BuildOutputTest {
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let workspace = root.appendingPathComponent("real/workspace")
        let target = workspace.appendingPathComponent("target/python")
        try fm.createDirectory(at: target, withIntermediateDirectories: true)
        let app = target.appendingPathComponent("tally")
        try Data(repeating: 1, count: 100).write(to: app)
        let outside = root.appendingPathComponent("secret")
        try Data(repeating: 2, count: 100).write(to: outside)
        let resolved = app.resolvingSymlinksInPath().path

        // The plain case, and the workspace reached through a link while the builder reports
        // the resolved path (and the other way round).
        precondition(BuildOutput.file(app.path, workspace: workspace)?.path == resolved)
        let link = root.appendingPathComponent("link")
        try fm.createSymbolicLink(at: link, withDestinationURL: workspace)
        precondition(BuildOutput.file(resolved, workspace: link)?.path == resolved)
        precondition(BuildOutput.file(link.appendingPathComponent("target/python/tally").path, workspace: workspace)?.path == resolved)

        // The boundary holds: other files, the workspace outside target, "..", a sibling whose
        // name starts with "target", and a link in target that leaves it.
        precondition(BuildOutput.file(outside.path, workspace: workspace) == nil)
        precondition(BuildOutput.file("", workspace: workspace) == nil)
        try Data(repeating: 3, count: 100).write(to: workspace.appendingPathComponent("main.py"))
        precondition(BuildOutput.file(workspace.appendingPathComponent("main.py").path, workspace: link) == nil)
        precondition(BuildOutput.file(target.path + "/../../main.py", workspace: workspace) == nil)
        try fm.createDirectory(at: workspace.appendingPathComponent("target2"), withIntermediateDirectories: true)
        precondition(BuildOutput.file(workspace.appendingPathComponent("target2/x").path, workspace: workspace) == nil)
        let escape = target.appendingPathComponent("escape")
        try fm.createSymbolicLink(at: escape, withDestinationURL: outside)
        precondition(BuildOutput.file(escape.path, workspace: workspace) == nil)
        // A target directory that is itself a link (a shared build cache) still counts.
        let cache = root.appendingPathComponent("cache")
        try fm.createDirectory(at: cache, withIntermediateDirectories: true)
        try Data(repeating: 4, count: 100).write(to: cache.appendingPathComponent("app"))
        let other = root.appendingPathComponent("other")
        try fm.createDirectory(at: other, withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: other.appendingPathComponent("target"), withDestinationURL: cache)
        precondition(BuildOutput.file(other.appendingPathComponent("target/app").path, workspace: other) != nil)

        precondition(BuildOutput.problem(Data(repeating: 1, count: 100), at: app.path) == nil)
        precondition(BuildOutput.problem(nil, at: app.path) == "The build left no program at tally, so nothing was installed.")
        precondition(BuildOutput.problem(Data(), at: app.path) == "The built program tally is empty, so nothing was installed.")
        precondition(BuildOutput.problem(Data("#!/bin/python3\n".utf8), at: app.path) == "The built program tally is only 15 bytes, so nothing was installed.")
    }
}
