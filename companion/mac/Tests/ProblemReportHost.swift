import Foundation

@main
enum ProblemReportHost {
    static func main() {
        let input = """
        {"bundleID":"com.immortal.violet.agent","slice_uuid":"AABBCCDD-ABCD-4444-A123-FEED12345678","name":"secret"}
        {"exception":{"type":"EXC_BAD_ACCESS","message":"secret"},"faultingThread":0,
         "bundleInfo":{"CFBundleIdentifier":"com.immortal.violet.agent","CFBundleVersion":"32"},
         "usedImages":[{"uuid":"AABBCCDD-ABCD-4444-A123-FEED12345678","arch":"arm64","size":1024,"path":"/Users/secret"},{}],
         "threads":[{"frames":[{"imageIndex":1,"imageOffset":50},{"imageIndex":0,"imageOffset":1024},
                               {"imageIndex":0,"imageOffset":42,"symbol":"secret"}]}],"token":"secret"}
        """
        func parse(_ text: String) -> ProblemReport.Crash? { .init(Data(text.utf8)) }
        let crash = parse(input)!
        precondition(crash.offsets == [42] && crash.build == "32")
        for invalid in ["", "not JSON", input.replacingOccurrences(of: "violet.agent", with: "other"),
                        input.replacingOccurrences(of: "Thread\":0", with: "Thread\":-1"),
                        input.replacingOccurrences(of: "slice_uuid", with: "other")] {
            precondition(parse(invalid) == nil)
        }
        precondition(ProblemReport.Crash(Data(count: ProblemReport.fileLimit + 1)) == nil)
        var report = ProblemReport(crash: crash, notes: "Steps", includeFrames: true)
        let summary = report.body(currentBuild: "999")
        precondition(!summary.contains("secret") && !summary.contains("0x") && !summary.contains("999"))
        precondition(summary.contains("Crashed build: 32") && summary.contains("Steps"))
        precondition(report.destination.url == nil)
        report.destination = .email
        precondition(report.destination.url?.absoluteString == "mailto:bugs@tellviolet.com")
        precondition(report.body(currentBuild: nil).contains("Offsets: 0x2a"))
        report.destination = .github
        precondition(report.destination.url?.absoluteString == ProblemReport.issues)
        precondition(!report.includeFrames && !report.body(currentBuild: nil).contains("0x"))
        report.destination = .email
        precondition(!report.body(currentBuild: nil).contains("0x"))
        report.includeFrames = true
        report.includeBuild = false
        precondition(!report.includeFrames)
        precondition(!report.body(currentBuild: nil).contains("Image:") && !report.body(currentBuild: nil).contains("0x"))
        report.area = .phone
        report.code = .memory
        precondition(report.body(currentBuild: "999").contains("V1-M01") && !report.body(currentBuild: nil).contains("EXC"))
        precondition(report.advice.contains("memory"))
        var inspected = ProblemReport.Inspections()
        precondition(inspected.inspect(Data(input.utf8))?.1 == 1)
        precondition(inspected.inspect(Data(input.utf8))?.1 == 1)
        let second = input.replacingOccurrences(of: "secret", with: "other")
        precondition(inspected.inspect(Data(second.utf8))?.1 == 2)
        precondition(inspected.inspect(Data(second.replacingOccurrences(of: "42", with: "43").utf8))?.1 == 1)
        for area in ProblemReport.Area.allCases {
            report.area = area
            let text = report.body(currentBuild: "999")
            precondition(!report.advice.isEmpty)
            if let operation = area.operation { precondition(text.contains(operation)) }
            precondition(!text.contains("EXC_") && !text.contains("Offsets"))
        }
        let sha = String(repeating: "abcd", count: 16)
        let commit = String(repeating: "a1b2", count: 10)
        report = ProblemReport(area: .app)
        report.code = .python
        report.phone = .init(commit: commit, sha: sha, value: "15")
        report.includePhone = true
        precondition(!report.body(currentBuild: nil).contains(sha))
        report.destination = .email
        let phone = report.body(currentBuild: nil)
        precondition(phone.contains("V1-P01") && phone.contains("Script line: 15") && phone.contains(sha) && phone.contains(commit))
        report.destination = .github
        let shared = report.body(currentBuild: nil)
        precondition(!shared.contains(sha) && !shared.contains(commit) && !shared.contains("line:"))
        report.destination = .email
        precondition(!report.includePhone && !report.body(currentBuild: nil).contains(sha))
        report.code = .panic
        precondition(report.phone.value.isEmpty && report.phone.sha.isEmpty)
        report.phone.sha = sha.prefix(16) + " " + sha.dropFirst(16)
        report.phone.value = "0x1000cc"
        report.includePhone = true
        precondition(report.body(currentBuild: nil).contains("Service PC: 0x1000cc"))
        for invalid in ["0x100000000", "0x1c0000", "0x0", "-1", "0xa\nInjected", "0x", "999"] {
            report.phone.value = invalid
            precondition(report.phone.lines(for: report.code) == nil)
        }
        report.phone.value = "0x1000cc"
        report.phone.sha = String(sha.dropLast())
        precondition(report.phone.lines(for: report.code) == nil)
        report.code = .stall
        precondition(report.phone.lines(for: report.code)?.contains("OS commit: " + commit) == true)
        report.phone.commit = commit + "x"
        precondition(report.phone.lines(for: report.code) == nil)
        report.area = .mac
        report.crash = crash
        report.destination = .github
        report.notes = """
        Reproduction
        name@example.test https://example.test/priv /Users/me/file
        password=priv
        Authorization: Bearer priv
        -----BEGIN PRIVATE KEY-----
        priv
        -----END PRIVATE KEY-----
        \(sha) \(commit) 0xab1234
        """
        let cleaned = report.body(currentBuild: "999")
        for hidden in ["example.test", "priv", "/Users/me", sha, commit, "0xab1234", crash.uuid.uuidString] {
            precondition(!cleaned.contains(hidden))
        }
        precondition(cleaned.contains("Reproduction") && cleaned.contains("[removed]"))
        precondition(report.notes.contains("example.test"))
        print("ProblemReportHost: ok")
    }
}
