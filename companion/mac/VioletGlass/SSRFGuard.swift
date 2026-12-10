import Foundation
import WebKit
import Darwin

enum SSRFError: Error, CustomStringConvertible {
    case invalidURL(String)
    case disallowedScheme(String)
    case disallowedPort(UInt16)
    case disallowedHost(String)
    case dnsResolutionFailed(String, Int32)
    case disallowedAddress(String, String)

    var description: String {
        switch self {
        case .invalidURL(let s):
            return "Invalid URL: \(s)"
        case .disallowedScheme(let s):
            return "Disallowed URL scheme: \(s)"
        case .disallowedPort(let p):
            return "Disallowed port: \(p)"
        case .disallowedHost(let h):
            return "Disallowed host: \(h)"
        case .dnsResolutionFailed(let h, let code):
            let msg = String(cString: gai_strerror(code))
            return "DNS resolution failed for \(h): \(msg)"
        case .disallowedAddress(let h, let ip):
            return "Disallowed resolved address \(ip) for host \(h)"
        }
    }
}

final class SSRFGuard: @unchecked Sendable {
    let allowTestPorts: Set<UInt16>
    private let cacheLock = NSLock()
    /// Caches ONLY validated-public (host:port) verdicts for 60s; blocked hosts/schemes/ports are NEVER cached.
    private var dnsCache: [String: Date] = [:]
    private let dnsCacheTTL: TimeInterval = 60.0
    private let dnsCacheMaxEntries = 256

    init(allowTestPorts: Set<UInt16> = []) {
        self.allowTestPorts = allowTestPorts
    }

    func validate(urlString: String) -> Result<URL, SSRFError> {
        let trimmed = urlString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = URL(string: trimmed) else {
            return .failure(.invalidURL(trimmed))
        }
        return validate(url: url)
    }

    func validate(url: URL) -> Result<URL, SSRFError> {
        guard let scheme = url.scheme?.lowercased() else {
            return .failure(.disallowedScheme("<missing>"))
        }
        guard scheme == "http" || scheme == "https" else {
            return .failure(.disallowedScheme(scheme))
        }

        guard let rawHost = url.host, !rawHost.isEmpty else {
            return .failure(.disallowedHost("<missing>"))
        }

        // Normalize host: lowercase, strip IPv6 brackets and trailing dots
        var host = rawHost.lowercased()
        if host.hasPrefix("[") && host.hasSuffix("]") {
            host = String(host.dropFirst().dropLast())
        }
        while host.hasSuffix(".") {
            host.removeLast()
        }
        guard !host.isEmpty else {
            return .failure(.disallowedHost(rawHost))
        }

        // Port check: only 80, 443, or explicitly allowed test ports
        let effectivePort: UInt16
        if let explicitPort = url.port {
            guard explicitPort > 0 && explicitPort <= 65535 else {
                return .failure(.disallowedPort(0))
            }
            effectivePort = UInt16(explicitPort)
        } else {
            effectivePort = (scheme == "https") ? 443 : 80
        }

        let isTestPort = allowTestPorts.contains(effectivePort)
        if effectivePort != 80 && effectivePort != 443 && !isTestPort {
            return .failure(.disallowedPort(effectivePort))
        }

        // Hostname blocklist (unless explicitly targeting loopback on an allowed test port)
        let isLocalhostName = (host == "localhost" || host.hasSuffix(".localhost"))
        if !isTestPort {
            if isLocalhostName
                || host == "local"
                || host.hasSuffix(".local")
                || host.hasSuffix(".internal")
                || host.hasSuffix(".home.arpa")
                || host == "ip6-localhost"
                || host == "ip6-loopback"
                || host == "metadata.google.internal"
            {
                return .failure(.disallowedHost(host))
            }
        } else if host.hasSuffix(".local") || host.hasSuffix(".internal") {
            return .failure(.disallowedHost(host))
        }

        // Fast path: 60s TTL cache for previously validated public (host, port) pairs
        let cacheKey = "\(host):\(effectivePort)"
        let now = Date()
        cacheLock.lock()
        if let expiry = dnsCache[cacheKey], expiry > now {
            cacheLock.unlock()
            return .success(url)
        }
        cacheLock.unlock()

        // Resolve via getaddrinfo (checks both IPv4 & IPv6, and catches numeric/octal/hex IP encodings)
        var hints = addrinfo()
        hints.ai_family = AF_UNSPEC
        hints.ai_socktype = SOCK_STREAM
        var resultPtr: UnsafeMutablePointer<addrinfo>?
        let status = getaddrinfo(host, String(effectivePort), &hints, &resultPtr)
        guard status == 0, let first = resultPtr else {
            return .failure(.dnsResolutionFailed(host, status))
        }
        defer { freeaddrinfo(first) }

        var sawAddress = false
        var cursor: UnsafeMutablePointer<addrinfo>? = first
        while let current = cursor {
            let info = current.pointee
            if let sa = info.ai_addr {
                if info.ai_family == AF_INET {
                    sawAddress = true
                    let sin = sa.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee }
                    let ipHostOrder = UInt32(bigEndian: sin.sin_addr.s_addr)
                    let ipString = Self.formatIPv4(ipHostOrder)
                    if Self.isBlockedIPv4(ipHostOrder, allowLoopback: isTestPort) {
                        return .failure(.disallowedAddress(host, ipString))
                    }
                } else if info.ai_family == AF_INET6 {
                    sawAddress = true
                    let sin6 = sa.withMemoryRebound(to: sockaddr_in6.self, capacity: 1) { $0.pointee }
                    var addr = sin6.sin6_addr
                    let bytes = withUnsafeBytes(of: &addr) { Array($0) }
                    let ipString = Self.formatIPv6(addr)
                    if Self.isBlockedIPv6(bytes, allowLoopback: isTestPort) {
                        return .failure(.disallowedAddress(host, ipString))
                    }
                }
            }
            cursor = info.ai_next
        }

        guard sawAddress else {
            return .failure(.dnsResolutionFailed(host, EAI_NONAME))
        }

        cacheLock.lock()
        if dnsCache.count >= dnsCacheMaxEntries {
            let cutoff = Date()
            dnsCache = dnsCache.filter { $0.value > cutoff }
            if dnsCache.count >= dnsCacheMaxEntries {
                dnsCache.removeAll(keepingCapacity: true)
            }
        }
        dnsCache[cacheKey] = Date().addingTimeInterval(dnsCacheTTL)
        cacheLock.unlock()

        return .success(url)
    }

    static func isBlockedIPv4(_ ip: UInt32, allowLoopback: Bool = false) -> Bool {
        // 127.0.0.0/8 (Loopback)
        if (ip & 0xFF00_0000) == 0x7F00_0000 {
            return !allowLoopback
        }
        // 0.0.0.0/8 ("This host")
        if (ip & 0xFF00_0000) == 0x0000_0000 { return true }
        // 10.0.0.0/8 (RFC 1918)
        if (ip & 0xFF00_0000) == 0x0A00_0000 { return true }
        // 100.64.0.0/10 (RFC 6598 CGNAT / Tailscale!)
        if (ip & 0xFFC0_0000) == 0x6440_0000 { return true }
        // 169.254.0.0/16 (Link-local / cloud metadata)
        if (ip & 0xFFFF_0000) == 0xA9FE_0000 { return true }
        // 172.16.0.0/12 (RFC 1918)
        if (ip & 0xFFF0_0000) == 0xAC10_0000 { return true }
        // 192.0.0.0/24 (IETF protocol assignments)
        if (ip & 0xFFFF_FF00) == 0xC000_0000 { return true }
        // 192.168.0.0/16 (RFC 1918)
        if (ip & 0xFFFF_0000) == 0xC0A8_0000 { return true }
        // 198.18.0.0/15 (Benchmarking)
        if (ip & 0xFFFE_0000) == 0xC612_0000 { return true }
        // 224.0.0.0/4 (Multicast) & 240.0.0.0/4 (Reserved / Broadcast)
        if (ip & 0xE000_0000) == 0xE000_0000 { return true }
        return false
    }

    static func isBlockedIPv6(_ b: [UInt8], allowLoopback: Bool = false) -> Bool {
        guard b.count == 16 else { return true }

        // :: (unspecified)
        if b.allSatisfy({ $0 == 0 }) { return true }

        // ::1 (loopback)
        if b[0..<15].allSatisfy({ $0 == 0 }) && b[15] == 1 {
            return !allowLoopback
        }

        // ::ffff:0:0/96 (IPv4-mapped IPv6)
        if b[0..<10].allSatisfy({ $0 == 0 }) && b[10] == 0xFF && b[11] == 0xFF {
            let v4 = (UInt32(b[12]) << 24) | (UInt32(b[13]) << 16) | (UInt32(b[14]) << 8) | UInt32(b[15])
            return isBlockedIPv4(v4, allowLoopback: allowLoopback)
        }

        // 64:ff9b::/96 (NAT64 well-known prefix)
        if b[0] == 0x00 && b[1] == 0x64 && b[2] == 0xFF && b[3] == 0x9B && b[4..<12].allSatisfy({ $0 == 0 }) {
            let v4 = (UInt32(b[12]) << 24) | (UInt32(b[13]) << 16) | (UInt32(b[14]) << 8) | UInt32(b[15])
            return isBlockedIPv4(v4, allowLoopback: allowLoopback)
        }

        // fc00::/7 (Unique Local Address)
        if (b[0] & 0xFE) == 0xFC { return true }

        // fe80::/10 (Link-Local)
        if b[0] == 0xFE && (b[1] & 0xC0) == 0x80 { return true }

        // fec0::/10 (Deprecated Site-Local)
        if b[0] == 0xFE && (b[1] & 0xC0) == 0xC0 { return true }

        // ff00::/8 (Multicast)
        if b[0] == 0xFF { return true }

        // 100::/64 (Discard-only)
        if b[0] == 0x01 && b[1] == 0x00 && b[2..<8].allSatisfy({ $0 == 0 }) { return true }

        return false
    }

    private static func formatIPv4(_ ip: UInt32) -> String {
        let a = (ip >> 24) & 0xFF
        let b = (ip >> 16) & 0xFF
        let c = (ip >> 8) & 0xFF
        let d = ip & 0xFF
        return "\(a).\(b).\(c).\(d)"
    }

    private static func formatIPv6(_ addr: in6_addr) -> String {
        var copy = addr
        var buf = [CChar](repeating: 0, count: Int(INET6_ADDRSTRLEN))
        guard inet_ntop(AF_INET6, &copy, &buf, socklen_t(INET6_ADDRSTRLEN)) != nil else {
            return "<ipv6>"
        }
        return String(cString: buf)
    }

    /// Compiled WKContentRuleList blocking major trackers + subresource literal SSRF targets.
    static func compileContentRuleList(allowTestPorts: Set<UInt16>, completion: @escaping (WKContentRuleList?) -> Void) {
        let trackerDomains = [
            "doubleclick\\.net",
            "googlesyndication\\.com",
            "google-analytics\\.com",
            "googletagmanager\\.com",
            "connect\\.facebook\\.net",
            "scorecardresearch\\.com",
            "taboola\\.com",
            "outbrain\\.com"
        ]

        var rules: [[String: Any]] = trackerDomains.map { domain in
            [
                "trigger": [
                    "url-filter": "^https?://([^/]+\\.)?\(domain)[/:]",
                    "load-type": ["third-party", "first-party"]
                ],
                "action": ["type": "block"]
            ]
        }

        // Subresource SSRF defense-in-depth (WebKit content-blocker subset: no disjunctions)
        var literalSSRFPatterns = [
            "^https?://0\\.",
            "^https?://10\\.",
            "^https?://192\\.168\\.",
            "^https?://169\\.254\\.",
            "^https?://172\\.1[6-9]\\.",
            "^https?://172\\.2[0-9]\\.",
            "^https?://172\\.3[0-1]\\.",
            "^https?://100\\.6[4-9]\\.",
            "^https?://100\\.[7-9][0-9]\\.",
            "^https?://100\\.1[0-1][0-9]\\.",
            "^https?://100\\.12[0-7]\\.",
            "^https?://\\[f[cd][0-9a-f][0-9a-f]:",
            "^https?://\\[fe[89ab][0-9a-f]:",
            "^https?://[^/]+\\.local[/:]"
        ]
        if allowTestPorts.isEmpty {
            literalSSRFPatterns.append("^https?://127\\.")
            literalSSRFPatterns.append("^https?://localhost[/:]")
            literalSSRFPatterns.append("^https?://\\[::1\\][/:]")
        }

        for pattern in literalSSRFPatterns {
            rules.append([
                "trigger": ["url-filter": pattern],
                "action": ["type": "block"]
            ])
        }

        guard let jsonData = try? JSONSerialization.data(withJSONObject: rules, options: []),
              let jsonString = String(data: jsonData, encoding: .utf8)
        else {
            completion(nil)
            return
        }

        let identifier = allowTestPorts.isEmpty ? "violet-glass-rules-v1" : "violet-glass-rules-test-v1"
        WKContentRuleListStore.default().compileContentRuleList(
            forIdentifier: identifier,
            encodedContentRuleList: jsonString
        ) { list, error in
            if let error = error {
                fputs("[VioletGlass] WKContentRuleList compile warning: \(error.localizedDescription)\n", stderr)
            }
            completion(list)
        }
    }
}
