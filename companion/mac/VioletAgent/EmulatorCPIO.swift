// Pure-Swift CPIO `newc` (`070701`) reader/writer/patcher, AArch64 PIE/W^X ELF validator,
// and chunked VBDL1 bundle packer for incremental VioletOS initfs & app installation.
// Pure Foundation + CryptoKit + Darwin so standalone host tests can compile it directly.
import CryptoKit
import Darwin
import Foundation

struct CPIOEntry: Equatable {
    var path: String
    var mode: UInt32
    var data: Data
    var mtime: UInt32
    var isDirectory: Bool

    init(
        path: String,
        mode: UInt32 = 0o100644,
        data: Data = Data(),
        mtime: UInt32 = 0,
        isDirectory: Bool = false
    ) {
        self.path = path
        self.mode = mode
        self.data = data
        self.mtime = mtime
        self.isDirectory = isDirectory
    }
}

struct CPIOEntrySummary: Codable, Equatable {
    let path: String
    let size: Int
    let mode: UInt32
    let isDirectory: Bool
    let isExecutable: Bool
}

enum CPIOError: Error, LocalizedError, Equatable {
    case invalidMagic
    case truncatedArchive
    case malformedHeader(String)
    case missingTrailer
    case invalidPath(String)
    case archiveTooLarge(Int, Int)
    case invalidELF(String)
    case wxSegment
    case nonPIE
    case emptyInput(String)
    case invalidBundleName(String)

    var errorDescription: String? {
        switch self {
        case .invalidMagic:
            return "Not a CPIO newc (070701) archive."
        case .truncatedArchive:
            return "CPIO archive is truncated."
        case .malformedHeader(let detail):
            return "Malformed CPIO header: \(detail)"
        case .missingTrailer:
            return "CPIO archive is missing TRAILER!!! end marker."
        case .invalidPath(let path):
            return "Unsafe or invalid CPIO path: \(path)"
        case .archiveTooLarge(let actual, let max):
            return "CPIO archive size \(actual) bytes exceeds limit of \(max) bytes."
        case .invalidELF(let detail):
            return "Invalid AArch64 ELF binary: \(detail)"
        case .wxSegment:
            return "ELF contains a PT_LOAD segment that is both writable and executable (W^X violation)."
        case .nonPIE:
            return "ELF is not position-independent (ET_DYN required for VioletOS)."
        case .emptyInput(let detail):
            return detail
        case .invalidBundleName(let name):
            return "Invalid VBDL1 application name: \(name)"
        }
    }
}

enum EmulatorCPIO {
    /// 96 MiB window (`APPS_ROOM = 0x06000000` in `tools/build_initfs.py`).
    static let maxArchiveBytes = 0x0600_0000

    struct PatchOperation {
        let setFiles: [(path: String, data: Data, mode: UInt32)]
        let removePaths: [String]
        let homeTitles: [String: String]

        init(
            setFiles: [(path: String, data: Data, mode: UInt32)] = [],
            removePaths: [String] = [],
            homeTitles: [String: String] = [:]
        ) {
            self.setFiles = setFiles
            self.removePaths = removePaths
            self.homeTitles = homeTitles
        }
    }

    private static let newcMagic = Array("070701".utf8)
    private static let trailerName = "TRAILER!!!"
    private static let sIfDir: UInt32 = 0o040000
    private static let sIfReg: UInt32 = 0o100000
    private static let sIfMt: UInt32 = 0o170000

    static func normalizePath(_ raw: String) throws -> String {
        if raw.contains("\0") || raw.contains("\\") {
            throw CPIOError.invalidPath(raw)
        }
        if raw.hasPrefix("/") {
            throw CPIOError.invalidPath(raw)
        }
        var trimmed = raw
        while trimmed.hasPrefix("./") {
            trimmed.removeFirst(2)
        }
        while trimmed.hasSuffix("/"), trimmed.count > 1 {
            trimmed.removeLast()
        }
        if trimmed == "." {
            return ""
        }
        if trimmed.isEmpty {
            throw CPIOError.invalidPath(raw)
        }
        let segments = trimmed.split(separator: "/", omittingEmptySubsequences: false)
        for seg in segments {
            if seg.isEmpty || seg == "." || seg == ".." {
                throw CPIOError.invalidPath(raw)
            }
        }
        return trimmed
    }

    static func validateArchive(at url: URL) throws -> (entryCount: Int, byteCount: Int) {
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        if data.count > maxArchiveBytes {
            throw CPIOError.archiveTooLarge(data.count, maxArchiveBytes)
        }
        let entries = try parseArchive(data)
        return (entries.count, data.count)
    }

    static func readEntries(from url: URL) throws -> [CPIOEntry] {
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        if data.count > maxArchiveBytes {
            throw CPIOError.archiveTooLarge(data.count, maxArchiveBytes)
        }
        return try parseArchive(data)
    }

    static func summarize(at url: URL) throws -> [CPIOEntrySummary] {
        try summarizeHeaderOnly(at: url)
    }

    static func summarizeHeaderOnly(at url: URL) throws -> [CPIOEntrySummary] {
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        if data.count > maxArchiveBytes {
            throw CPIOError.archiveTooLarge(data.count, maxArchiveBytes)
        }
        var summaries: [CPIOEntrySummary] = []
        try scanArchiveHeaders(data) { norm, mode, mtime, filesize, _ in
            _ = mtime
            let isDir = (mode & sIfMt) == sIfDir
            summaries.append(CPIOEntrySummary(
                path: norm,
                size: filesize,
                mode: mode,
                isDirectory: isDir,
                isExecutable: !isDir && (mode & 0o111) != 0
            ))
        }
        return summaries
    }

    static func readEntry(named targetPath: String, in url: URL) throws -> CPIOEntry? {
        let normalizedTarget = try normalizePath(targetPath)
        guard !normalizedTarget.isEmpty else { return nil }
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        if data.count > maxArchiveBytes {
            throw CPIOError.archiveTooLarge(data.count, maxArchiveBytes)
        }
        var matched: CPIOEntry?
        try scanArchiveHeaders(data) { norm, mode, mtime, filesize, dataStart in
            guard norm == normalizedTarget else { return }
            let isDir = (mode & sIfMt) == sIfDir
            let payload = (!isDir && filesize > 0)
                ? data.subdata(in: dataStart..<(dataStart + filesize))
                : Data()
            matched = CPIOEntry(path: norm, mode: mode, data: payload, mtime: mtime, isDirectory: isDir)
        }
        return matched
    }

    static func write(entries: [CPIOEntry], to destination: URL) throws {
        _ = try writeWithSummary(entries: entries, to: destination)
    }

    @discardableResult
    static func writeWithSummary(entries: [CPIOEntry], to destination: URL) throws -> (entryCount: Int, byteCount: Int) {
        var dirModes: [String: UInt32] = [:]
        var files: [String: CPIOEntry] = [:]

        for entry in entries {
            if entry.path == trailerName || entry.path == "." || entry.path == "./" {
                continue
            }
            let norm = try normalizePath(entry.path)
            if norm.isEmpty || norm == trailerName {
                continue
            }
            let isDir = entry.isDirectory || ((entry.mode & sIfMt) == sIfDir)
            if isDir {
                let mode = (entry.mode & sIfMt) == 0 ? (sIfDir | (entry.mode & 0o7777)) : entry.mode
                dirModes[norm] = mode
            } else {
                let rawPerm = entry.mode & 0o7777
                let mode = (entry.mode & sIfMt) == 0
                    ? (sIfReg | (rawPerm == 0 ? 0o644 : rawPerm))
                    : entry.mode
                files[norm] = CPIOEntry(
                    path: norm,
                    mode: mode,
                    data: entry.data,
                    mtime: entry.mtime,
                    isDirectory: false
                )
            }
        }

        // Ensure every parent directory exists (matching tools/build_initfs.py:966-969).
        var allDirs = Set(dirModes.keys)
        for path in files.keys {
            for parent in parentDirectories(of: path) {
                allDirs.insert(parent)
            }
        }
        for dir in Array(dirModes.keys) {
            for parent in parentDirectories(of: dir) {
                allDirs.insert(parent)
            }
        }

        var blob = Data()
        blob.reserveCapacity(1024 + files.values.reduce(0) { $0 + $1.data.count + 160 })

        for dir in allDirs.sorted() {
            let mode = dirModes[dir] ?? (sIfDir | 0o755)
            appendRecord(to: &blob, name: dir, data: Data(), mode: mode, mtime: 0)
        }
        for path in files.keys.sorted() {
            guard let entry = files[path] else { continue }
            appendRecord(to: &blob, name: entry.path, data: entry.data, mode: entry.mode, mtime: entry.mtime)
            if blob.count > maxArchiveBytes {
                throw CPIOError.archiveTooLarge(blob.count, maxArchiveBytes)
            }
        }
        appendRecord(to: &blob, name: trailerName, data: Data(), mode: 0, mtime: 0)
        if blob.count > maxArchiveBytes {
            throw CPIOError.archiveTooLarge(blob.count, maxArchiveBytes)
        }

        try writeAtomically(blob, to: destination)
        return (allDirs.count + files.count, blob.count)
    }

    static func validateAArch64ELF(_ data: Data, requireELF: Bool = false) throws {
        guard data.count >= 4,
              data[0] == 0x7F, data[1] == 0x45, data[2] == 0x4C, data[3] == 0x46 else {
            // Non-ELF files (scripts, manifests, fonts, data) are allowed in CPIO archives,
            // while live RAM hot-swap requires an actual AArch64 PIE ELF binary.
            if requireELF {
                throw CPIOError.invalidELF("missing 0x7F ELF magic (only AArch64 PIE ELFs are supported)")
            }
            return
        }
        guard data.count >= 64 else {
            throw CPIOError.invalidELF("truncated ELF header")
        }
        guard data[4] == 2 else {
            throw CPIOError.invalidELF("not ELF64")
        }
        guard data[5] == 1 else {
            throw CPIOError.invalidELF("not little-endian")
        }
        let eType = loadLE16(data, at: 16)
        guard eType == 3 else {
            throw CPIOError.nonPIE
        }
        let eMachine = loadLE16(data, at: 18)
        guard eMachine == 183 else {
            throw CPIOError.invalidELF("e_machine \(eMachine) != 183 (EM_AARCH64)")
        }

        let ePhoff = loadLE64(data, at: 32)
        let ePhentsize = UInt64(loadLE16(data, at: 54))
        let ePhnum = UInt64(loadLE16(data, at: 56))
        guard ePhnum > 0 else {
            throw CPIOError.invalidELF("missing program headers")
        }
        guard ePhentsize >= 56 else {
            throw CPIOError.invalidELF("program header entry too small (\(ePhentsize))")
        }
        let (tableBytes, mulOverflow) = ePhentsize.multipliedReportingOverflow(by: ePhnum)
        let (tableEnd, addOverflow) = ePhoff.addingReportingOverflow(tableBytes)
        guard !mulOverflow, !addOverflow, tableEnd <= UInt64(data.count) else {
            throw CPIOError.invalidELF("program header table out of bounds")
        }

        for idx in 0..<Int(ePhnum) {
            let phOffset = Int(ePhoff) + idx * Int(ePhentsize)
            let pType = loadLE32(data, at: phOffset)
            let pFlags = loadLE32(data, at: phOffset + 4)
            let pOffset = loadLE64(data, at: phOffset + 8)
            let pFilesz = loadLE64(data, at: phOffset + 32)
            let pMemsz = loadLE64(data, at: phOffset + 40)

            let (segEnd, segOverflow) = pOffset.addingReportingOverflow(pFilesz)
            guard !segOverflow, segEnd <= UInt64(data.count) else {
                throw CPIOError.invalidELF("program header \(idx) segment exceeds file size")
            }
            if pType == 1 && pMemsz > 0 { // PT_LOAD
                let writable = (pFlags & 2) != 0   // PF_W
                let executable = (pFlags & 1) != 0 // PF_X
                if writable && executable {
                    throw CPIOError.wxSegment
                }
            }
        }
    }

    static func patch(
        baseURL: URL,
        outputURL: URL,
        operation: PatchOperation,
        validateELFs: Bool = true
    ) throws -> (entryCount: Int, byteCount: Int) {
        let existing = try readEntries(from: baseURL)
        var byPath: [String: CPIOEntry] = [:]
        var explicitEmptyDirs: [String: CPIOEntry] = [:]
        for entry in existing {
            if entry.isDirectory {
                explicitEmptyDirs[entry.path] = entry
            } else {
                byPath[entry.path] = entry
            }
        }

        var normalizedRemovals: [String] = []
        for rawRemoval in operation.removePaths {
            let norm = try normalizePath(rawRemoval)
            if !norm.isEmpty {
                normalizedRemovals.append(norm)
            }
        }

        for removal in normalizedRemovals {
            let prefix = removal + "/"
            byPath = byPath.filter { key, _ in
                key != removal && !key.hasPrefix(prefix)
            }
            explicitEmptyDirs = explicitEmptyDirs.filter { key, _ in
                key != removal && !key.hasPrefix(prefix)
            }
        }

        var replacedAppNames = Set<String>()
        for item in operation.setFiles {
            let norm = try normalizePath(item.path)
            guard !norm.isEmpty, norm != trailerName else {
                throw CPIOError.invalidPath(item.path)
            }
            if validateELFs {
                try validateAArch64ELF(item.data)
            }
            let perm = item.mode & 0o7777
            let mode = (item.mode & sIfMt) == 0 ? (sIfReg | (perm == 0 ? 0o644 : perm)) : item.mode
            byPath[norm] = CPIOEntry(path: norm, mode: mode, data: item.data, mtime: 0, isDirectory: false)
            if norm.hasPrefix("apps/") {
                let tail = String(norm.dropFirst("apps/".count))
                if let slash = tail.firstIndex(of: "/") {
                    replacedAppNames.insert(String(tail[..<slash]))
                } else if !tail.hasPrefix(".") {
                    replacedAppNames.insert(tail)
                }
            }
        }

        // Update `apps/.home` if `homeTitles` supplied or an `apps/<name>` was removed without replacement.
        let removedAppNames: Set<String> = Set(normalizedRemovals.compactMap { rem in
            guard rem.hasPrefix("apps/") else { return nil }
            let tail = String(rem.dropFirst("apps/".count))
            guard !tail.isEmpty, !tail.contains("/"), !tail.hasPrefix(".") else { return nil }
            return replacedAppNames.contains(tail) ? nil : tail
        })

        if !operation.homeTitles.isEmpty || !removedAppNames.isEmpty {
            var rows: [(app: String, title: String)] = []
            var seen: [String: Int] = [:]
            if let existingHome = byPath["apps/.home"]?.data,
               let text = String(data: existingHome, encoding: .utf8) {
                for line in text.split(separator: "\n", omittingEmptySubsequences: true) {
                    let parts = line.split(separator: "\t", maxSplits: 1, omittingEmptySubsequences: false)
                    guard parts.count == 2 else { continue }
                    let app = String(parts[0])
                    if removedAppNames.contains(app) { continue }
                    seen[app] = rows.count
                    rows.append((app, String(parts[1])))
                }
            }
            for app in operation.homeTitles.keys.sorted() {
                guard !app.isEmpty, !app.contains("/"), !app.contains("\t"), !app.contains("\n") else {
                    throw CPIOError.invalidPath(app)
                }
                let rawTitle = operation.homeTitles[app] ?? ""
                let cleanTitle = rawTitle
                    .replacingOccurrences(of: "\t", with: " ")
                    .replacingOccurrences(of: "\r", with: "")
                    .replacingOccurrences(of: "\n", with: " ")
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                guard !cleanTitle.isEmpty else {
                    throw CPIOError.emptyInput("Home title for '\(app)' cannot be empty.")
                }
                if let idx = seen[app] {
                    rows[idx].title = cleanTitle
                } else {
                    seen[app] = rows.count
                    rows.append((app, cleanTitle))
                }
            }
            let rendered = rows.map { "\($0.app)\t\($0.title)" }.joined(separator: "\n") + (rows.isEmpty ? "" : "\n")
            byPath["apps/.home"] = CPIOEntry(
                path: "apps/.home",
                mode: sIfReg | 0o644,
                data: Data(rendered.utf8),
                mtime: 0,
                isDirectory: false
            )
        }

        // Preserve explicit directories that still have no child files.
        var combined: [CPIOEntry] = Array(byPath.values)
        for (dirPath, dirEntry) in explicitEmptyDirs {
            let prefix = dirPath + "/"
            if !byPath.keys.contains(where: { $0.hasPrefix(prefix) }) {
                combined.append(dirEntry)
            }
        }
        let summary = try writeWithSummary(entries: combined, to: outputURL)
        if validateELFs {
            return try validateArchive(at: outputURL)
        }
        return summary
    }

    static func readEntry(path rawPath: String, from url: URL) throws -> CPIOEntry? {
        let target = try normalizePath(rawPath)
        return try readEntries(from: url).first { $0.path == target }
    }

    static func validateAArch64PIEELF(_ data: Data) throws {
        try validateAArch64ELF(data, requireELF: true)
    }

    // MARK: - Internal parsing & serialization

    private static func scanArchiveHeaders(
        _ data: Data,
        visitor: (_ normPath: String, _ mode: UInt32, _ mtime: UInt32, _ filesize: Int, _ dataStart: Int) throws -> Void
    ) throws {
        var cursor = 0
        var sawTrailer = false

        while cursor < data.count {
            guard cursor + 110 <= data.count else {
                throw CPIOError.truncatedArchive
            }
            for i in 0..<6 where data[cursor + i] != newcMagic[i] {
                throw CPIOError.invalidMagic
            }
            let mode = try parseHex32(data, at: cursor + 14, field: "c_mode")
            let mtime = try parseHex32(data, at: cursor + 46, field: "c_mtime")
            let filesizeU32 = try parseHex32(data, at: cursor + 54, field: "c_filesize")
            let namesizeU32 = try parseHex32(data, at: cursor + 94, field: "c_namesize")

            let namesize = Int(namesizeU32)
            let filesize = Int(filesizeU32)
            guard namesize >= 1, namesize <= 4096 else {
                throw CPIOError.malformedHeader("invalid c_namesize=\(namesize)")
            }
            guard cursor + 110 + namesize <= data.count else {
                throw CPIOError.truncatedArchive
            }
            let nameEnd = cursor + 110 + namesize
            guard data[nameEnd - 1] == 0 else {
                throw CPIOError.malformedHeader("entry name is not NUL-terminated")
            }
            let nameBytes = data[(cursor + 110)..<(nameEnd - 1)]
            guard let rawName = String(bytes: nameBytes, encoding: .utf8) else {
                throw CPIOError.malformedHeader("entry name is not valid UTF-8")
            }

            let nameAligned = (110 + namesize + 3) & ~3
            let dataStart = cursor + nameAligned
            guard filesize <= maxArchiveBytes, dataStart + filesize <= data.count else {
                throw CPIOError.truncatedArchive
            }
            let dataAligned = (filesize + 3) & ~3
            guard dataStart + dataAligned <= data.count else {
                throw CPIOError.truncatedArchive
            }

            if rawName == trailerName {
                sawTrailer = true
                break
            }

            let norm = try normalizePath(rawName)
            cursor = dataStart + dataAligned
            if norm.isEmpty {
                continue
            }
            try visitor(norm, mode, mtime, filesize, dataStart)
        }

        guard sawTrailer else {
            throw CPIOError.missingTrailer
        }
    }

    private static func parseArchive(_ data: Data) throws -> [CPIOEntry] {
        var entries: [CPIOEntry] = []
        try scanArchiveHeaders(data) { norm, mode, mtime, filesize, dataStart in
            let payload = filesize > 0 ? data.subdata(in: dataStart..<(dataStart + filesize)) : Data()
            let isDir = (mode & sIfMt) == sIfDir
            entries.append(CPIOEntry(path: norm, mode: mode, data: payload, mtime: mtime, isDirectory: isDir))
        }
        return entries
    }

    private static func appendRecord(to blob: inout Data, name: String, data: Data, mode: UInt32, mtime: UInt32) {
        let nameBytes = Array(name.utf8) + [0]
        let nlink: UInt32 = (mode & sIfMt) == sIfDir ? 2 : 1
        let fields: [UInt32] = [
            0, mode, 0, 0, nlink, mtime, UInt32(data.count), 0, 0, 0, 0, UInt32(nameBytes.count), 0,
        ]
        var header = "070701"
        for f in fields {
            header += String(format: "%08x", f)
        }
        blob.append(contentsOf: header.utf8)
        blob.append(contentsOf: nameBytes)
        let headPad = (-blob.count) & 3
        if headPad > 0 {
            blob.append(contentsOf: repeatElement(0, count: headPad))
        }
        if !data.isEmpty {
            blob.append(data)
        }
        let dataPad = (-blob.count) & 3
        if dataPad > 0 {
            blob.append(contentsOf: repeatElement(0, count: dataPad))
        }
    }

    private static func parentDirectories(of path: String) -> [String] {
        var dirs: [String] = []
        var idx = path.startIndex
        while let slash = path[idx...].firstIndex(of: "/") {
            let dir = String(path[..<slash])
            if !dir.isEmpty {
                dirs.append(dir)
            }
            idx = path.index(after: slash)
        }
        return dirs
    }

    private static func parseHex32(_ data: Data, at offset: Int, field: String) throws -> UInt32 {
        var value: UInt32 = 0
        for i in 0..<8 {
            let b = data[offset + i]
            let digit: UInt32
            switch b {
            case 48...57: digit = UInt32(b - 48)
            case 65...70: digit = UInt32(b - 55)
            case 97...102: digit = UInt32(b - 87)
            default:
                throw CPIOError.malformedHeader("non-hex digit in \(field)")
            }
            value = (value << 4) | digit
        }
        return value
    }

    private static func loadLE16(_ data: Data, at offset: Int) -> UInt16 {
        UInt16(data[offset]) | (UInt16(data[offset + 1]) << 8)
    }

    private static func loadLE32(_ data: Data, at offset: Int) -> UInt32 {
        UInt32(data[offset])
            | (UInt32(data[offset + 1]) << 8)
            | (UInt32(data[offset + 2]) << 16)
            | (UInt32(data[offset + 3]) << 24)
    }

    private static func loadLE64(_ data: Data, at offset: Int) -> UInt64 {
        var value: UInt64 = 0
        for i in 0..<8 {
            value |= UInt64(data[offset + i]) << (i * 8)
        }
        return value
    }

    fileprivate static func writeAtomically(_ data: Data, to destination: URL) throws {
        let fm = FileManager.default
        let parent = destination.deletingLastPathComponent()
        try fm.createDirectory(at: parent, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let tmp = parent.appendingPathComponent(".\(destination.lastPathComponent).\(UUID().uuidString).tmp")
        defer { try? fm.removeItem(at: tmp) }
        guard fm.createFile(atPath: tmp.path, contents: data, attributes: [.posixPermissions: 0o644]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if Darwin.rename(tmp.path, destination.path) != 0 {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
    }
}

/// Packs single-file programs (with optional trailing `VMF1` manifest envelope) into
/// deterministic, 64 KiB-chunked `VBDL1` read-only bundles matching `tools/vbundle.py`
/// and `tools/violet_dev.py::pack_vbdl1_bundle` byte-for-byte.
enum EmulatorVBDL1 {
    private static let magic = Array("VBDL1\0\0\0".utf8)
    private static let version: UInt32 = 1
    private static let headerSize = 64
    private static let hdrChunked: UInt32 = 1
    private static let chunkShift: UInt32 = 16
    private static let chunkSize = 1 << 16
    private static let flagExec: UInt16 = 1

    static func packSingleApp(name: String, binaryData: Data, manifestText: String? = nil) throws -> Data {
        guard !name.isEmpty, name.count <= 12,
              name != ".", name != "..",
              !name.contains("/"), !name.contains("\\"), !name.contains("\0"),
              name.utf8.allSatisfy({
                  ($0 >= 97 && $0 <= 122) || ($0 >= 48 && $0 <= 57) || $0 == 95 || $0 == 45
              }) else {
            throw CPIOError.invalidBundleName(name)
        }
        guard !binaryData.isEmpty else {
            throw CPIOError.emptyInput("Program binary for '\(name)' cannot be empty.")
        }

        let (cleanBinary, embeddedManifest) = stripVMF1Trailer(binaryData)
        guard !cleanBinary.isEmpty else {
            throw CPIOError.emptyInput("Program binary for '\(name)' has no executable payload.")
        }

        let finalManifest = manifestText ?? embeddedManifest ?? ""
        let entryRel = "bin/\(name)"
        let entryBytes = Array(entryRel.utf8)
        let manifestBytes = Array(finalManifest.utf8)
        let mode: UInt32 = 0o100755

        let entryPathOffset = headerSize
        let entryPathLen = entryBytes.count
        let manifestOffset = align(entryPathOffset + entryPathLen, to: 4)
        let manifestLen = manifestBytes.count
        let indexOffset = align(manifestOffset + manifestLen, to: 4)
        let indexLen = 16 + align(entryBytes.count, to: 4)

        var tableLen = 0
        var metaEnd = 0
        var payloadStart = 0
        var totalSize = 0
        while true {
            metaEnd = indexOffset + indexLen + tableLen
            payloadStart = align(metaEnd, to: chunkSize)
            totalSize = align(payloadStart + cleanBinary.count, to: chunkSize)
            let neededTable = 32 * ((totalSize - payloadStart) / chunkSize)
            if neededTable == tableLen {
                break
            }
            tableLen = neededTable
        }

        let tableOffset = indexOffset + indexLen
        var out = Data(count: totalSize)
        out.replaceSubrange(0..<8, with: magic)

        let headerWords: [UInt32] = [
            version,
            hdrChunked,
            1, // entry_count
            UInt32(indexOffset),
            UInt32(indexLen),
            UInt32(manifestOffset),
            UInt32(manifestLen),
            UInt32(entryPathOffset),
            UInt32(entryPathLen),
            UInt32(totalSize),
            UInt32(tableOffset),
            UInt32(tableLen),
            chunkShift,
            0,
        ]
        for (idx, word) in headerWords.enumerated() {
            writeLE32(&out, at: 8 + idx * 4, value: word)
        }

        out.replaceSubrange(entryPathOffset..<(entryPathOffset + entryPathLen), with: entryBytes)
        if !manifestBytes.isEmpty {
            out.replaceSubrange(manifestOffset..<(manifestOffset + manifestLen), with: manifestBytes)
        }

        // Index entry: u16 path_len, u16 flags, u32 mode, u32 offset, u32 size, padded path
        writeLE16(&out, at: indexOffset, value: UInt16(entryBytes.count))
        writeLE16(&out, at: indexOffset + 2, value: flagExec)
        writeLE32(&out, at: indexOffset + 4, value: mode)
        writeLE32(&out, at: indexOffset + 8, value: UInt32(payloadStart))
        writeLE32(&out, at: indexOffset + 12, value: UInt32(cleanBinary.count))
        out.replaceSubrange((indexOffset + 16)..<(indexOffset + 16 + entryBytes.count), with: entryBytes)

        out.replaceSubrange(payloadStart..<(payloadStart + cleanBinary.count), with: cleanBinary)

        let chunkCount = (totalSize - payloadStart) / chunkSize
        for k in 0..<chunkCount {
            let chunkStart = payloadStart + k * chunkSize
            let digest = Data(SHA256.hash(data: out[chunkStart..<(chunkStart + chunkSize)]))
            let dst = tableOffset + 32 * k
            out.replaceSubrange(dst..<(dst + 32), with: digest)
        }
        return out
    }

    static func stripVMF1Trailer(_ data: Data) -> (program: Data, manifest: String?) {
        let vmfMagic = Array("VMF1".utf8)
        guard data.count >= 6, Array(data.suffix(4)) == vmfMagic else {
            return (data, nil)
        }
        let lenOffset = data.count - 6
        let manifestLen = Int(UInt16(data[lenOffset]) | (UInt16(data[lenOffset + 1]) << 8))
        guard manifestLen <= lenOffset else {
            return (data, nil)
        }
        let bodyStart = lenOffset - manifestLen
        let bodySlice = data[bodyStart..<lenOffset]
        guard let decoded = String(bytes: bodySlice, encoding: .utf8) else {
            return (data, nil)
        }
        return (Data(data[..<bodyStart]), decoded)
    }

    private static func align(_ n: Int, to boundary: Int) -> Int {
        (n + boundary - 1) & ~(boundary - 1)
    }

    private static func writeLE16(_ data: inout Data, at offset: Int, value: UInt16) {
        data[offset] = UInt8(value & 0xFF)
        data[offset + 1] = UInt8((value >> 8) & 0xFF)
    }

    private static func writeLE32(_ data: inout Data, at offset: Int, value: UInt32) {
        data[offset] = UInt8(value & 0xFF)
        data[offset + 1] = UInt8((value >> 8) & 0xFF)
        data[offset + 2] = UInt8((value >> 16) & 0xFF)
        data[offset + 3] = UInt8((value >> 24) & 0xFF)
    }
}
