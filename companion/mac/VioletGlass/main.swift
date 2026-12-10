import AppKit
import Foundation

struct GlassConfig {
    var bindAddress: String = "127.0.0.1"
    var port: UInt16 = 7842
    var token: String? = ProcessInfo.processInfo.environment["VIOLET_GLASS_TOKEN"]
    var allowTestPorts: Set<UInt16> = []
    var watchStdin: Bool = false
}

private func printUsage() {
    let usage = """
    VioletGlass — App-Sandboxed macOS WKWebView Split-Renderer for Ladybird

    Usage:
      violet-glass [options]

    Options:
      --bind <addr>             IPv4 bind address (default: 127.0.0.1)
      --port <port>             TCP port (default: 7842, 0 for ephemeral)
      --token <secret>          Bearer auth token (or env VIOLET_GLASS_TOKEN; mandatory for non-loopback bind)
      --allow-test-port <port>  Allow SSRF guard to fetch loopback on <port> (QA testing only, repeatable)
      -h, --help                Show this help
    """
    fputs(usage + "\n", stderr)
}

private func parseArgs() -> GlassConfig {
    var config = GlassConfig()
    let args = CommandLine.arguments
    var i = 1
    while i < args.count {
        let arg = args[i]
        switch arg {
        case "-h", "--help":
            printUsage()
            exit(0)
        case "-v", "--version":
            print("violet-glass 1.0.0")
            exit(0)
        case "--watch-stdin":
            config.watchStdin = true
        case "--bind":
            i += 1
            guard i < args.count else {
                fputs("[VioletGlass] Missing value for --bind\n", stderr)
                exit(2)
            }
            config.bindAddress = args[i]
        case "--port":
            i += 1
            guard i < args.count, let p = UInt16(args[i]) else {
                fputs("[VioletGlass] Invalid value for --port\n", stderr)
                exit(2)
            }
            config.port = p
        case "--token":
            i += 1
            guard i < args.count else {
                fputs("[VioletGlass] Missing value for --token\n", stderr)
                exit(2)
            }
            config.token = args[i]
        case "--allow-test-port":
            i += 1
            guard i < args.count, let p = UInt16(args[i]), p > 0 else {
                fputs("[VioletGlass] Invalid value for --allow-test-port\n", stderr)
                exit(2)
            }
            config.allowTestPorts.insert(p)
        default:
            fputs("[VioletGlass] Unknown argument: \(arg)\n", stderr)
            printUsage()
            exit(2)
        }
        i += 1
    }
    if let tok = config.token, tok.isEmpty {
        config.token = nil
    }
    return config
}

private func isLoopbackBind(_ addr: String) -> Bool {
    return addr == "127.0.0.1" || addr == "localhost" || addr == "::1"
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    let config: GlassConfig
    var sessionManager: GlassSessionManager?
    var server: GlassServer?
    private var sigIntSource: DispatchSourceSignal?
    private var sigTermSource: DispatchSourceSignal?

    init(config: GlassConfig) {
        self.config = config
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let ssrf = SSRFGuard(allowTestPorts: config.allowTestPorts)
        let manager = GlassSessionManager(ssrfGuard: ssrf)
        let srv = GlassServer(
            bindAddress: config.bindAddress,
            port: config.port,
            authToken: config.token,
            ssrfGuard: ssrf,
            sessionManager: manager
        )
        self.sessionManager = manager
        self.server = srv

        do {
            try srv.start()
        } catch {
            fputs("[VioletGlass] Failed to start server: \(error.localizedDescription)\n", stderr)
            NSApplication.shared.terminate(nil)
            exit(1)
        }

        installSignalHandlers()

        if config.watchStdin {
            DispatchQueue.global(qos: .utility).async {
                var buf = [UInt8](repeating: 0, count: 64)
                while read(STDIN_FILENO, &buf, buf.count) > 0 {}
                DispatchQueue.main.async {
                    self.server?.stop()
                    self.sessionManager?.closeAll()
                    NSApplication.shared.terminate(nil)
                    exit(0)
                }
            }
        }

        let activePort = srv.boundPort
        fputs("VIOLET_GLASS_PORT=\(activePort)\n", stdout)
        fflush(stdout)
        let authStatus = (config.token != nil) ? "bearer-required" : "open-loopback"
        let testPorts = config.allowTestPorts.isEmpty ? "none" : config.allowTestPorts.sorted().map(String.init).joined(separator: ",")
        fputs("[VioletGlass] Listening on http://\(config.bindAddress):\(activePort) (auth=\(authStatus), test_ports=\(testPorts), sandbox=non-persistent)\n", stderr)
        fflush(stderr)
    }

    func applicationWillTerminate(_ notification: Notification) {
        server?.stop()
        sessionManager?.closeAll()
    }

    private func installSignalHandlers() {
        signal(SIGINT, SIG_IGN)
        signal(SIGTERM, SIG_IGN)

        let intSrc = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
        intSrc.setEventHandler { [weak self] in
            self?.shutdown()
        }
        intSrc.resume()
        self.sigIntSource = intSrc

        let termSrc = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        termSrc.setEventHandler { [weak self] in
            self?.shutdown()
        }
        termSrc.resume()
        self.sigTermSource = termSrc
    }

    private func shutdown() {
        fputs("[VioletGlass] Shutting down cleanly...\n", stderr)
        server?.stop()
        sessionManager?.closeAll()
        NSApplication.shared.terminate(nil)
    }
}

// MARK: - Entry Point

let config = parseArgs()

if !isLoopbackBind(config.bindAddress) && config.token == nil {
    fputs("[VioletGlass] Security refusal: --token (or VIOLET_GLASS_TOKEN) is mandatory when binding non-loopback address '\(config.bindAddress)'!\n", stderr)
    exit(2)
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let delegate = AppDelegate(config: config)
app.delegate = delegate
app.run()
