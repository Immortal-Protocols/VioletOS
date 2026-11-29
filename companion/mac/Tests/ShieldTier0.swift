// Compile alongside ShieldWindows.swift and run the resulting host executable
// (companion/mac/Tests/shield_host.sh, part of make test-unit on macOS).
import Foundation

@main
enum ShieldTier0Test {
    /// A window of one write, with the phone's flags (2 cross-app, 4 new program).
    static func write(_ app: String, _ path: String, flags: Int) -> TelemetryWindow {
        let track = AppTrack(pid: 1, name: app, sha8: "12345678")
        track.add(SentinelRecord(line: "1\t1\t\(app)\t12345678\tOPEN_W\t\(flags)\t0\t\(path)\t")!)
        return track.window(unreported: []) { _ in nil }
    }

    static func main() {
        // The image's installer staging a program: the phone leaves it unmarked, so no tier-0 report.
        precondition(tier0Rule(app: "agent", write("agent", "/apps/.agent-install", flags: 1)) == nil)
        // Anyone else's write there, a marked one, or one by a new program named agent: still reported.
        precondition(tier0Rule(app: "voicechat", write("voicechat", "/apps/.agent-install", flags: 2)) != nil)
        precondition(tier0Rule(app: "voicechat", write("voicechat", "/apps/.agent-install", flags: 0)) != nil)
        precondition(tier0Rule(app: "agent", write("agent", "/apps/.agent-install", flags: 2)) != nil)
        precondition(tier0Rule(app: "agent", write("agent", "/apps/.agent-install", flags: 4)) != nil)
        // The installer's other writes under /apps, and system files, as before.
        precondition(tier0Rule(app: "agent", write("agent", "/apps/home/main", flags: 2)) != nil)
        precondition(tier0Rule(app: "agent", write("agent", "/bin/sh", flags: 0)) != nil)
        precondition(tier0Rule(app: "notes", write("notes", "/apps/notes/main.py", flags: 0)) == nil)
        print("ShieldTier0: ok")
    }
}
