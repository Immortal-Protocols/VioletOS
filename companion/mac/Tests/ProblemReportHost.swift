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
        precondition(!report.body(currentBuild: nil).contains("Image:") && !report.body(currentBuild: nil).contains("0x"))
        report.area = .phone
        report.code = .memory
        precondition(report.body(currentBuild: "999").contains("V1-M01") && !report.body(currentBuild: nil).contains("EXC"))
        precondition(report.advice.contains("memory"))
        print("ProblemReportHost: ok")
    }
}
