// Compile alongside VioletAgent/NanoServer.swift and run the resulting host executable.
import Foundation

/// NanoServer asks RoseAgent only where the Python environment is.
enum RoseAgent {
    static func environment(repo: URL) -> URL? { nil }
}

@main
enum NanoServerTest {
    static func listener(_ family: Int32, port: Int) -> Int32 {
        let fd = socket(family, SOCK_STREAM, 0)
        var bound: Int32 = -1
        if family == AF_INET6 {
            var a = sockaddr_in6()
            a.sin6_len = UInt8(MemoryLayout<sockaddr_in6>.size)
            a.sin6_family = sa_family_t(AF_INET6)
            a.sin6_port = in_port_t(port).bigEndian
            a.sin6_addr = in6addr_any
            bound = withUnsafePointer(to: &a) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in6>.size)) }
            }
        } else {
            var a = sockaddr_in()
            a.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
            a.sin_family = sa_family_t(AF_INET)
            a.sin_port = in_port_t(port).bigEndian
            a.sin_addr.s_addr = INADDR_ANY.bigEndian
            bound = withUnsafePointer(to: &a) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
            }
        }
        precondition(bound == 0 && listen(fd, 1) == 0, "could not listen on the test port")
        return fd
    }

    static func main() {
        // Two lanes need room for two 22 GB workers.
        precondition(NanoServer.laneCount(memory: 128 << 30) == 2 || ProcessInfo.processInfo.environment["VIOLET_INKLING_LANES"] == "1")
        if ProcessInfo.processInfo.environment["VIOLET_INKLING_LANES"] == nil {
            precondition(NanoServer.laneCount(memory: 64 << 30) == 2)
            precondition(NanoServer.laneCount(memory: 48 << 30) == 1)
        }

        // A port another program holds on every address (as most dev servers do) is busy,
        // over IPv4 and over IPv6; a free one is free.
        guard let port = NanoServer.freePort() else { preconditionFailure("no free port") }
        precondition(NanoServer.portIsFree(port))
        for family in [AF_INET, AF_INET6] {
            let fd = listener(family, port: port)
            precondition(!NanoServer.portIsFree(port), "a wildcard listener was not seen (family \(family))")
            close(fd)
        }
        precondition(NanoServer.portIsFree(port))

        // The adapter's metrics, and what counts as a broken lane.
        func answer(_ reply: String, tokens: Int, decode: Double, proposed: Int, accepted: Int) -> NanoServer.Canary {
            NanoServer.measure([
                "choices": [["message": ["content": reply]]], "usage": ["completion_tokens": tokens],
                "nanoattention": ["decode_seconds": decode, "speculative_proposed": proposed, "speculative_accepted": accepted],
            ], seconds: 1)
        }
        let healthy = answer(" Hello! ", tokens: 19, decode: 0.2, proposed: 20, accepted: 12)
        precondition(healthy.reply == "Hello!" && healthy.tokensPerSecond == 95 && healthy.acceptance == 0.6)
        precondition(healthy.problem == nil && !healthy.isSlow)
        // A busy Mac: slow, but the drafter works.
        let busy = answer("Hello!", tokens: 19, decode: 0.6, proposed: 20, accepted: 12)
        precondition(busy.isSlow && busy.problem == nil)
        precondition(answer("Hello!", tokens: 19, decode: 1.1, proposed: 0, accepted: 0).problem?.contains("without its drafter") == true)
        precondition(answer("Hello!", tokens: 19, decode: 1.1, proposed: 20, accepted: 2).problem?.contains("is slow") == true)
        precondition(answer("", tokens: 48, decode: 0.3, proposed: 45, accepted: 41).problem?.contains("empty reply") == true)
        var failed = NanoServer.Canary()
        failed.error = "HTTP 500"
        precondition(failed.problem?.contains("did not answer") == true && !failed.isSlow)
        print("NanoServer tests: passed")
    }
}
