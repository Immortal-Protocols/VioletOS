// Common interface implemented by both RoseAgent (local MLX + RoseOS)
// and BroAgent (pixel-voice / OpenAI Live + Codex over loopback WebSocket).
import Foundation

enum AgentBackendKind: String, Codable, CaseIterable, Identifiable {
    case rose
    case bro

    var id: String { rawValue }
    var label: String {
        switch self {
        case .rose: return "Rose (Local MLX)"
        case .bro: return "Bro (Pixel Voice)"
        }
    }
}

protocol VoiceBackend: AnyObject {
    var onBus: ([String: Any]) -> Void { get set }
    var onControl: ([String: Any]) -> Void { get set }
    var onPCM: (UInt32, Data) -> Void { get set }
    var onCall: (Int, String, [String: Any]) -> Void { get set }
    var onBuild: (Int, String) -> Void { get set }
    var onBuildUpdate: (Int, String) -> Void { get set }
    var onBuildCancel: (Int) -> Void { get set }
    var onDashboard: (String) -> Void { get set }
    var onFailed: (String) -> Void { get set }
    var ready: Bool { get }

    func feed(_ pcm: Data)
    func phone(online: Bool)
    func setListening(_ listening: Bool, explicitToggle: Bool, endSession: Bool)
    func client(_ msg: [String: Any])
    func text(_ t: String)
    func interrupt()
    func rename(_ name: String)
    func answer(_ id: Int, _ result: [String: Any])
    func buildProgress(_ task: Int, _ detail: String)
    func buildDone(_ task: Int, status: String, result: String)
    func terminate()
}
