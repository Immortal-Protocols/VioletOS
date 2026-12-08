// Building a Violet app on this Mac without Codex's tools: `./build NAME` in an app workspace (tools/agent_build.py),
// which for a Python app checks the script, runs it once against a fake screen with taps across it, and writes the
// one file the phone installs, plus a picture of the screen it drew. The Mac's chat uses it to check what ChatGPT
// wrote; a paired phone's model uses it to build the app in its own workspace before installing it.
import AppKit
import Foundation

enum MacAppBuild {
    struct Result { let ok: Bool; let path: String?; let seconds: Double; let check: String; let error: String }

    /// a Python new enough for the build tools (the checkout's venv first, then uv's or Homebrew's)
    static var python: String? { Emulator.python(in: AppDelegate.shared.repo) }

    /// `./build NAME` in `folder`, off the main thread
    static func run(_ name: String, in folder: URL) async -> Result {
        await withCheckedContinuation { done in
            DispatchQueue.global(qos: .userInitiated).async {
                let p = Process()
                p.executableURL = URL(fileURLWithPath: "/bin/sh")
                p.arguments = [folder.appendingPathComponent("build").path, name]
                p.currentDirectoryURL = folder
                var env = ProcessInfo.processInfo.environment
                if let python { env["VIOLET_HOST_PYTHON"] = python }
                env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:" + (env["PATH"] ?? "/usr/bin:/bin")
                p.environment = env
                let out = Pipe()
                p.standardOutput = out
                p.standardError = out
                do { try p.run() } catch {
                    return done.resume(returning: Result(ok: false, path: nil, seconds: 0, check: "", error: error.localizedDescription))
                }
                let data = out.fileHandleForReading.readDataToEndOfFile()
                p.waitUntilExit()
                let text = String(decoding: data, as: UTF8.self)
                let last = text.split(separator: "\n").last.map(String.init) ?? ""
                if let json = try? JSONSerialization.jsonObject(with: Data(last.utf8)) as? [String: Any], json["ok"] as? Bool == true {
                    done.resume(returning: Result(ok: true, path: json["path"] as? String, seconds: json["seconds"] as? Double ?? 0,
                                                  check: json["check"] as? String ?? "", error: ""))
                } else {
                    done.resume(returning: Result(ok: false, path: nil, seconds: 0, check: "", error: String(text.suffix(1500))))
                }
            }
        }
    }

    /// the screen the check drew (target/python/NAME.ppm), as a picture
    static func preview(_ name: String, in folder: URL) -> NSImage? {
        guard let data = try? Data(contentsOf: folder.appendingPathComponent("target/python/\(name).ppm")) else { return nil }
        // P6: "P6\nW H\n255\n" then RGB bytes
        var fields: [String] = []
        var i = 0
        while fields.count < 4, i < data.count {
            while i < data.count, [0x20, 0x0a, 0x0d, 0x09].contains(data[i]) { i += 1 }
            if i < data.count, data[i] == 0x23 { while i < data.count, data[i] != 0x0a { i += 1 }; continue }
            var token = ""
            while i < data.count, ![0x20, 0x0a, 0x0d, 0x09].contains(data[i]) { token.append(Character(UnicodeScalar(data[i]))); i += 1 }
            fields.append(token)
        }
        i += 1
        guard fields.count == 4, fields[0] == "P6", let w = Int(fields[1]), let h = Int(fields[2]), data.count - i >= w * h * 3,
              let provider = CGDataProvider(data: data.subdata(in: i..<(i + w * h * 3)) as CFData),
              let cg = CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 24, bytesPerRow: w * 3,
                               space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: 0),
                               provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent) else { return nil }
        return NSImage(cgImage: cg, size: NSSize(width: w, height: h))
    }
}
