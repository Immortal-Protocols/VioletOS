// Stand-ins for what bitchat iOS's NoiseProtocol.swift imports from its own packages (make_vectors.sh).
import Foundation
import CryptoKit
enum LogCategory { case encryption, security, session, noise, general }
enum SecureLogger {
    static func debug(_ s: @autoclosure () -> String, category: LogCategory = .general) {}
    static func info(_ s: @autoclosure () -> String, category: LogCategory = .general) {}
    static func warning(_ s: @autoclosure () -> String, category: LogCategory = .general) {}
    static func error(_ s: @autoclosure () -> String, category: LogCategory = .general) {}
    static func error(_ e: Error, context: String = "", category: LogCategory = .general) {}
}
protocol KeychainManagerProtocol { func secureClear(_ data: inout Data) }
struct Keychain: KeychainManagerProtocol { func secureClear(_ data: inout Data) { data.resetBytes(in: 0..<data.count) } }
extension Data { func sha256Hash() -> Data { Data(SHA256.hash(data: self)) } }
enum SecurityEvent { case authenticationFailed(peerID: String) }
extension SecureLogger { static func error(_ e: SecurityEvent, category: LogCategory = .general) {} }
