// Which files the Mac may send to the phone as a built app: only what a build left in the
// workspace's target directory. Foundation alone, so Tests/BuildOutputTest.swift checks it on the host.
import Foundation

enum BuildOutput {
    /// A program this small cannot be an app: the build wrote nothing useful.
    static let smallest = 64

    /// The file at `path` with links resolved, if it is inside the workspace's target directory
    /// once the links in both are resolved (the builder reports resolved paths, and a workspace
    /// may be reached through a link); nil for anything outside it.
    static func file(_ path: String, workspace: URL) -> URL? {
        guard !path.isEmpty else { return nil }
        let file = URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath()
        let target = workspace.appendingPathComponent("target").standardizedFileURL.resolvingSymlinksInPath()
        return file.path.hasPrefix(target.path + "/") ? file : nil
    }

    /// Why `program` cannot be installed, or nil. `program` is nil when the file could not be read.
    static func problem(_ program: Data?, at path: String) -> String? {
        let name = URL(fileURLWithPath: path).lastPathComponent
        guard let program else { return "The build left no program at \(name), so nothing was installed." }
        if program.count < smallest {
            return "The built program \(name) is \(program.isEmpty ? "empty" : "only \(program.count) bytes"), so nothing was installed."
        }
        return nil
    }
}
