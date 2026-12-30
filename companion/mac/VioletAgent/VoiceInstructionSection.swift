import Foundation

struct VoiceInstructionFields: Codable, Equatable {
    var style = ""
    var followUp = ""
    var workflow = ""

    var valid: Bool {
        [style, followUp, workflow].allSatisfy { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && $0.count <= 12_000 }
    }
}

struct VoiceInstructionSnapshot: Decodable, Equatable {
    let sections: VoiceInstructionFields
    let effective: String
    let local: String
    let runtime: String?
    let tools: [String]

    static func profile(repo: URL, profile: URL, name: String, operation: [String: Any]) throws -> Self {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        process.arguments = ["-I", "-B", repo.appendingPathComponent("companion/mac/voice/violet_voice/instructions.py").path, profile.path, name]
        let input = Pipe(), output = Pipe()
        process.standardInput = input
        process.standardOutput = output
        try process.run()
        try input.fileHandleForWriting.write(contentsOf: JSONSerialization.data(withJSONObject: operation))
        try input.fileHandleForWriting.close()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        if let error = (try? JSONDecoder().decode([String: String].self, from: data))?["error"] {
            throw NSError(domain: "VoiceInstructions", code: 1, userInfo: [NSLocalizedDescriptionKey: error])
        }
        return try JSONDecoder().decode(Self.self, from: data)
    }
}
