// Host tests for HermeticToolchain, EmulatorOSWorkspace, and UserAppWorkspaceHelper:
// 1. Toolchain discovery priority & manifest.json validation
// 2. Toolchain verification (including split Helpers/Resources symlinks)
// 3. Archive installation, SHA-256 verification, and rollback on mismatch/incomplete archive
// 4. Stripped-environment buildEnvironment construction (with and without host Xcode SDK)
// 5. Lazy APFS OS workspace seeding, file read/write/reset, traversal guards, and UserAppWorkspaceHelper
import CryptoKit
import Darwin
import Foundation

@main
enum HermeticToolchainHost {
    private static var checksPassed = 0

    static func main() throws {
        try testManifestValidation()
        try testDiscoveryPriorityAndVerification()
        try testArchiveInstallSHA256AndRollback()
        try testStrippedBuildEnvironment()
        try testOSWorkspaceAndUserAppStudio()
        print("HermeticToolchainHost: \(checksPassed) checks passed")
    }

    // MARK: - Assertions & Temp Fixtures

    private struct AssertionFailure: Error, CustomStringConvertible {
        let message: String
        var description: String { message }
    }

    private static func check(
        _ condition: @autoclosure () throws -> Bool,
        _ message: @autoclosure () -> String,
        file: StaticString = #file,
        line: UInt = #line
    ) throws {
        if try condition() {
            checksPassed += 1
        } else {
            throw AssertionFailure(message: "\(file):\(line): assertion failed: \(message())")
        }
    }

    private static func checkThrows(
        _ message: String,
        file: StaticString = #file,
        line: UInt = #line,
        _ body: () throws -> Void
    ) throws {
        do {
            try body()
        } catch {
            checksPassed += 1
            return
        }
        throw AssertionFailure(message: "\(file):\(line): expected error: \(message)")
    }

    private static func makeTempDir(tag: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("violet-tc-host-\(tag)-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private static func manifestJSON(
        schemaVersion: Any = 1,
        arch: String = "arm64",
        rustVersion: String = "1.91.1",
        llvmVersion: String = "19.0.1",
        pythonVersion: String = "3.12",
        muslVersion: String = "1.2.5",
        tools: [String: String]? = nil,
        paths: [String: String]? = nil
    ) throws -> Data {
        let defaultTools = Dictionary(
            uniqueKeysWithValues: HermeticToolchain.requiredExecutables.map { ($0, "bin/\($0)") }
        )
        var obj: [String: Any] = [
            "schema_version": schemaVersion,
            "arch": arch,
            "rust_version": rustVersion,
            "llvm_version": llvmVersion,
            "python_version": pythonVersion,
            "musl_version": muslVersion,
            "tools": tools ?? defaultTools,
        ]
        if let paths {
            obj["paths"] = paths
        }
        return try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys])
    }

    private static func populateToolchain(at root: URL, rustVersion: String = "1.91.1", includeAll: Bool = true) throws {
        let fm = FileManager.default
        let bin = root.appendingPathComponent("bin", isDirectory: true)
        try fm.createDirectory(at: bin, withIntermediateDirectories: true)
        for name in HermeticToolchain.requiredExecutables {
            let exe = bin.appendingPathComponent(name)
            try Data("#!/bin/sh\nexit 0\n".utf8).write(to: exe)
            try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: exe.path)
        }
        if includeAll {
            let libc = root.appendingPathComponent(HermeticToolchain.muslLibc)
            try fm.createDirectory(at: libc.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("!<arch>\n".utf8).write(to: libc)

            let tbd = root.appendingPathComponent(HermeticToolchain.tbdSystem)
            try fm.createDirectory(at: tbd.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("--- !tapi-tbd\n".utf8).write(to: tbd)

            let cargoHome = root.appendingPathComponent(HermeticToolchain.cargoHome, isDirectory: true)
            try fm.createDirectory(at: cargoHome, withIntermediateDirectories: true)
            try Data("[net]\noffline = true\n".utf8).write(to: cargoHome.appendingPathComponent("config.toml"))
        }
        let manifest = try manifestJSON(rustVersion: rustVersion)
        try manifest.write(to: root.appendingPathComponent("manifest.json"))
    }

    // MARK: - 1. Manifest Validation

    private static func testManifestValidation() throws {
        let valid = try HermeticToolchainManifest.parse(try manifestJSON())
        try check(valid.schemaVersion == 1, "schemaVersion == 1")
        try check(valid.arch == "arm64", "arch == arm64")
        try check(valid.rustVersion == "1.91.1", "rustVersion parsed")
        try check(valid.summary == "Rust 1.91.1 + Clang 19 + musl 1.2.5", "summary matches expected format")

        // Also supports camelCase keys.
        let camelData = try JSONSerialization.data(withJSONObject: [
            "schemaVersion": 1,
            "arch": "arm64",
            "rustVersion": "1.91.1",
            "llvmVersion": "19.0.1",
            "pythonVersion": "3.12.8",
            "muslVersion": "1.2.5",
            "tools": ["clang": "bin/clang"],
        ])
        let camel = try HermeticToolchainManifest.parse(camelData)
        try check(camel.pythonVersion == "3.12.8", "camelCase manifest keys accepted")

        try checkThrows("bad JSON") {
            _ = try HermeticToolchainManifest.parse(Data("{not json".utf8))
        }
        try checkThrows("wrong schemaVersion") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(schemaVersion: 2))
        }
        try checkThrows("boolean schemaVersion") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(schemaVersion: true))
        }
        try checkThrows("wrong arch") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(arch: "x86_64"))
        }
        try checkThrows("traversal in tools path") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(tools: ["clang": "../clang"]))
        }
        try checkThrows("absolute path in tools") {
            _ = try HermeticToolchainManifest.parse(try manifestJSON(tools: ["clang": "/usr/bin/clang"]))
        }
    }

    // MARK: - 2. Discovery Priority & Verification

    private static func testDiscoveryPriorityAndVerification() throws {
        let tmp = try makeTempDir(tag: "discover")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let envRoot = tmp.appendingPathComponent("env-tc", isDirectory: true)
        let bundleURL = tmp.appendingPathComponent("Violet Agent.app", isDirectory: true)
        let bundleTC = bundleURL.appendingPathComponent("Contents/Helpers/toolchain", isDirectory: true)
        let bundleResourcesTC = bundleURL.appendingPathComponent("Contents/Resources/toolchain", isDirectory: true)
        let supportDir = tmp.appendingPathComponent("support", isDirectory: true)
        let supportTC = supportDir.appendingPathComponent("toolchain/active", isDirectory: true)
        let repoDir = tmp.appendingPathComponent("repo", isDirectory: true)
        let repoTC = repoDir.appendingPathComponent("build/toolchain/staged", isDirectory: true)

        try populateToolchain(at: envRoot, rustVersion: "1.91.1-env")
        // Split bundle layout: executables in Helpers, data symlinked into Contents/Resources/toolchain.
        try populateToolchain(at: bundleTC, rustVersion: "1.91.1-bundle", includeAll: false)
        try fm.createDirectory(at: bundleResourcesTC.appendingPathComponent("sysroot/aarch64-unknown-linux-musl/lib"), withIntermediateDirectories: true)
        try Data("!<arch>\n".utf8).write(to: bundleResourcesTC.appendingPathComponent("sysroot/aarch64-unknown-linux-musl/lib/libc.a"))
        try fm.createDirectory(at: bundleResourcesTC.appendingPathComponent("sdk/macosx-tbd/usr/lib"), withIntermediateDirectories: true)
        try Data("--- !tapi-tbd\n".utf8).write(to: bundleResourcesTC.appendingPathComponent("sdk/macosx-tbd/usr/lib/libSystem.B.tbd"))
        try fm.createDirectory(at: bundleResourcesTC.appendingPathComponent("cargo-home"), withIntermediateDirectories: true)
        try fm.createSymbolicLink(atPath: bundleTC.appendingPathComponent("sysroot").path, withDestinationPath: "../../Resources/toolchain/sysroot")
        try fm.createSymbolicLink(atPath: bundleTC.appendingPathComponent("sdk").path, withDestinationPath: "../../Resources/toolchain/sdk")
        try fm.createSymbolicLink(atPath: bundleTC.appendingPathComponent("cargo-home").path, withDestinationPath: "../../Resources/toolchain/cargo-home")

        try populateToolchain(at: supportTC, rustVersion: "1.91.1-support")
        try populateToolchain(at: repoTC, rustVersion: "1.91.1-repo")

        // 1) VIOLET_TOOLCHAIN_DIR wins.
        let tc1 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": envRoot.path],
            bundleURL: bundleURL, support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        let d1 = tc1.discover()
        try check(d1?.source == .environment && d1?.manifest.rustVersion == "1.91.1-env", "env var takes highest priority")
        try check(tc1.verify().ok, "env toolchain verifies cleanly")

        // 2) App bundle Helpers/toolchain wins next (including split symlinked data).
        let tc2 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: bundleURL, support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        let d2 = tc2.discover()
        try check(d2?.source == .appBundle && d2?.manifest.rustVersion == "1.91.1-bundle", "app bundle takes 2nd priority")
        try check(d2?.url.path == bundleTC.standardizedFileURL.path, "bundle root stays under Contents/Helpers/toolchain")
        try check(tc2.verify().ok, "split Helpers/Resources toolchain verifies cleanly")

        // 3) <support>/toolchain/active wins when bundle has no toolchain.
        let tc3 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: tmp.appendingPathComponent("Empty.app"),
            support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        let d3 = tc3.discover()
        try check(d3?.source == .support && d3?.manifest.rustVersion == "1.91.1-support", "support/toolchain/active takes 3rd priority")

        // 4) <repo>/build/toolchain/staged wins only when hasLocalCheckout is true.
        let emptySupport = tmp.appendingPathComponent("empty-support", isDirectory: true)
        let tc4 = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: emptySupport, repo: repoDir, hasLocalCheckout: true
        ))
        try check(tc4.discover()?.source == .repoStaged, "repo staged takes 4th priority when hasLocalCheckout")

        let tcNoCheckout = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: emptySupport, repo: repoDir, hasLocalCheckout: false
        ))
        try check(tcNoCheckout.discover() == nil, "repo staged ignored when hasLocalCheckout == false")

        // VIOLET_HERMETIC_TOOLCHAIN=0 disables discovery.
        let tcDisabled = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_HERMETIC_TOOLCHAIN": "0", "VIOLET_TOOLCHAIN_DIR": envRoot.path],
            bundleURL: bundleURL, support: supportDir, repo: repoDir, hasLocalCheckout: true
        ))
        try check(tcDisabled.discover() == nil, "VIOLET_HERMETIC_TOOLCHAIN=0 disables discovery")

        // Verify reports missing executables and sysroot artifacts accurately.
        try fm.removeItem(at: envRoot.appendingPathComponent("bin/host-cc"))
        try fm.removeItem(at: envRoot.appendingPathComponent(HermeticToolchain.muslLibc))
        let broken = tc1.verify()
        try check(!broken.ok, "verify fails when host-cc and libc.a are missing")
        try check(broken.missing.contains("bin/host-cc"), "missing reports bin/host-cc")
        try check(broken.missing.contains(HermeticToolchain.muslLibc), "missing reports libc.a")
    }

    // MARK: - 3. Archive Install, SHA-256 & Rollback

    private static func testArchiveInstallSHA256AndRollback() throws {
        let tmp = try makeTempDir(tag: "install")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let tc = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: support, repo: nil, hasLocalCheckout: false
        ))

        // Build v1 archive with top-level folder wrapper.
        let srcV1 = tmp.appendingPathComponent("src-v1/toolchain-arm64", isDirectory: true)
        try populateToolchain(at: srcV1, rustVersion: "1.91.1-v1")
        let archiveV1 = tmp.appendingPathComponent("tc-v1.tar.gz")
        let tar1 = HermeticProcess.run("/usr/bin/tar", ["-czf", archiveV1.path, "-C", srcV1.deletingLastPathComponent().path, "toolchain-arm64"])
        try check(tar1.status == 0, "created v1 test tarball")
        let shaV1 = try HermeticToolchain.sha256Hex(of: archiveV1)

        let installedV1 = try tc.installToolchain(fromArchiveURL: archiveV1, expectedSHA256: shaV1)
        try check(installedV1.manifest.rustVersion == "1.91.1-v1", "installed v1 toolchain")
        try check(tc.verify().ok, "installed v1 verifies cleanly")

        // Build v2 archive and reject on wrong SHA-256 while preserving v1.
        let srcV2 = tmp.appendingPathComponent("src-v2", isDirectory: true)
        try populateToolchain(at: srcV2, rustVersion: "1.92.0-v2")
        let archiveV2 = tmp.appendingPathComponent("tc-v2.tar.gz")
        let tar2 = HermeticProcess.run("/usr/bin/tar", ["-czf", archiveV2.path, "-C", srcV2.path, "."])
        try check(tar2.status == 0, "created v2 test tarball")
        let shaV2 = try HermeticToolchain.sha256Hex(of: archiveV2)

        try checkThrows("mismatch sha256 fails install") {
            _ = try tc.installToolchain(fromArchiveURL: archiveV2, expectedSHA256: String(repeating: "0", count: 64))
        }
        try check(tc.discover()?.manifest.rustVersion == "1.91.1-v1", "v1 preserved after checksum mismatch")

        // Build incomplete archive (valid SHA-256, missing libc.a) and verify rollback preserves v1.
        let srcBroken = tmp.appendingPathComponent("src-broken", isDirectory: true)
        try populateToolchain(at: srcBroken, rustVersion: "1.93.0-broken", includeAll: false)
        let archiveBroken = tmp.appendingPathComponent("tc-broken.tar.gz")
        let tarBroken = HermeticProcess.run("/usr/bin/tar", ["-czf", archiveBroken.path, "-C", srcBroken.path, "."])
        try check(tarBroken.status == 0, "created broken test tarball")
        let shaBroken = try HermeticToolchain.sha256Hex(of: archiveBroken)

        try checkThrows("incomplete toolchain fails verification before swap") {
            _ = try tc.installToolchain(fromArchiveURL: archiveBroken, expectedSHA256: shaBroken)
        }
        try check(tc.discover()?.manifest.rustVersion == "1.91.1-v1", "v1 preserved after incomplete archive")

        // Install valid v2 archive atomically.
        let installedV2 = try tc.installToolchain(fromArchiveURL: archiveV2, expectedSHA256: shaV2)
        try check(installedV2.manifest.rustVersion == "1.92.0-v2", "atomic swap upgraded active toolchain to v2")
        try check(tc.discover()?.manifest.rustVersion == "1.92.0-v2", "discover returns v2 after swap")

        // Confirm no leftover staging directories remain.
        let tcDirEntries = try fm.contentsOfDirectory(atPath: support.appendingPathComponent("toolchain").path)
        try check(!tcDirEntries.contains { $0.hasPrefix(".staging-") || $0.hasPrefix(".previous-") }, "no leftover staging directories")

        // Non-https URL rejected.
        try checkThrows("http:// archive URL rejected") {
            _ = try tc.installToolchain(fromArchiveURL: URL(string: "http://example.com/toolchain.tar.xz")!, expectedSHA256: nil)
        }
    }

    // MARK: - 4. Stripped-Env buildEnvironment

    private static func testStrippedBuildEnvironment() throws {
        let tmp = try makeTempDir(tag: "env")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let tcRoot = tmp.appendingPathComponent("tc", isDirectory: true)
        try populateToolchain(at: tcRoot)
        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let workspace = tmp.appendingPathComponent("ws", isDirectory: true)

        // Case A: no host Xcode/CLT SDK -> injects SDKROOT=<tc>/sdk/macosx-tbd.
        let noHostSDK = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil, support: support, repo: nil, hasLocalCheckout: false,
            hostSDKPaths: [tmp.appendingPathComponent("MissingSDK.sdk").path]
        ))
        let envNoSDK = noHostSDK.buildEnvironment(base: ["PATH": "/usr/bin:/bin"], workspace: workspace)
        let tcPath = tcRoot.standardizedFileURL.path
        try check(envNoSDK["VIOLET_TOOLCHAIN_DIR"] == tcPath, "VIOLET_TOOLCHAIN_DIR set")
        try check(envNoSDK["VIOLET_HOST_RUSTC"] == "\(tcPath)/bin/rustc", "VIOLET_HOST_RUSTC set")
        try check(envNoSDK["RUSTC"] == "\(tcPath)/bin/rustc", "RUSTC set")
        try check(envNoSDK["CARGO"] == "\(tcPath)/bin/cargo", "CARGO set")
        try check(envNoSDK["VIOLET_HOST_PYTHON"] == "\(tcPath)/bin/python3", "VIOLET_HOST_PYTHON set")
        try check(envNoSDK["PYTHONDONTWRITEBYTECODE"] == "1", "PYTHONDONTWRITEBYTECODE=1 set")
        try check(envNoSDK["CC_aarch64_unknown_linux_musl"] == "\(tcPath)/bin/clang", "CC_aarch64_unknown_linux_musl set")
        try check(envNoSDK["AR_aarch64_unknown_linux_musl"] == "\(tcPath)/bin/llvm-ar", "AR_aarch64_unknown_linux_musl set")
        try check(envNoSDK["CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER"] == "\(tcPath)/bin/ld.lld", "musl linker set")
        try check(envNoSDK["CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER"] == "\(tcPath)/bin/host-cc", "darwin linker set")
        try check(envNoSDK["VIOLET_TOOLCHAIN_SDK"] == "\(tcPath)/sdk/macosx-tbd", "VIOLET_TOOLCHAIN_SDK set")
        try check(envNoSDK["SDKROOT"] == "\(tcPath)/sdk/macosx-tbd", "SDKROOT set when host SDK missing")
        try check(envNoSDK["VIOLET_AGENT_WORKSPACE"] == workspace.path, "VIOLET_AGENT_WORKSPACE set")
        try check(envNoSDK["PATH"] == "\(tcPath)/bin:/usr/bin:/bin", "tc/bin prepended to existing PATH")
        try check(envNoSDK["VIOLET_CAS_DIR"] == support.appendingPathComponent("build-cas").path, "VIOLET_CAS_DIR set under support")

        // Case B: host SDK exists -> SDKROOT stays untouched while VIOLET_TOOLCHAIN_SDK still points to .tbd stubs.
        let fakeHostSDK = tmp.appendingPathComponent("MacOSX.sdk", isDirectory: true)
        try fm.createDirectory(at: fakeHostSDK, withIntermediateDirectories: true)
        let withHostSDK = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil, support: support, repo: nil, hasLocalCheckout: true,
            hostSDKPaths: [fakeHostSDK.path]
        ))
        let envHostSDK = withHostSDK.buildEnvironment(base: ["PATH": "/usr/bin:/bin"])
        try check(envHostSDK["SDKROOT"] == nil, "SDKROOT not overridden when host SDK exists")
        try check(envHostSDK["VIOLET_TOOLCHAIN_SDK"] == "\(tcPath)/sdk/macosx-tbd", "VIOLET_TOOLCHAIN_SDK still exposed")
        try check(envHostSDK["VIOLET_CAS_DIR"] == nil, "VIOLET_CAS_DIR not injected for local checkout")

        // Case C: no toolchain installed -> returns base untouched.
        let missingTC = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: [:], bundleURL: nil, support: tmp.appendingPathComponent("nope"), repo: nil, hasLocalCheckout: false
        ))
        let base = ["PATH": "/usr/bin:/bin"]
        try check(missingTC.buildEnvironment(base: base) == base, "missing toolchain leaves base env untouched")
    }

    // MARK: - 5. OS Workspace Seeding, Read/Write/Reset & UserAppWorkspaceHelper

    private static func testOSWorkspaceAndUserAppStudio() throws {
        let tmp = try makeTempDir(tag: "workspace")
        defer { try? FileManager.default.removeItem(at: tmp) }
        let fm = FileManager.default

        let tcRoot = tmp.appendingPathComponent("tc", isDirectory: true)
        try populateToolchain(at: tcRoot)

        let stockRuntime = tmp.appendingPathComponent("Resources/violet-runtime", isDirectory: true)
        let homeApp = stockRuntime.appendingPathComponent("apps/open/home", isDirectory: true)
        let settingsApp = stockRuntime.appendingPathComponent("apps/open/settings", isDirectory: true)
        try fm.createDirectory(at: homeApp.appendingPathComponent("src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: settingsApp.appendingPathComponent("src"), withIntermediateDirectories: true)
        try fm.createDirectory(at: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/src"), withIntermediateDirectories: true)
        try Data("// stock home\n".utf8).write(to: homeApp.appendingPathComponent("src/main.rs"))
        try Data("// stock helper\n".utf8).write(to: homeApp.appendingPathComponent("src/widgets.rs"))
        try Data("// stock settings\n".utf8).write(to: settingsApp.appendingPathComponent("src/main.rs"))
        try Data("#!/usr/bin/env python3\n".utf8).write(to: stockRuntime.appendingPathComponent("tools/violet_emu.py"))
        try Data("[package]\nname = \"stopwatch\"\nversion = \"0.1.0\"\n".utf8)
            .write(to: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/Cargo.toml"))
        try Data("Stopwatch\n".utf8)
            .write(to: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/app.txt"))
        try Data("fn main() {}\n".utf8)
            .write(to: stockRuntime.appendingPathComponent("tools/agent-example/stopwatch/src/main.rs"))

        let support = tmp.appendingPathComponent("support", isDirectory: true)
        let tc = HermeticToolchain(fixed: HermeticToolchainContext(
            environment: ["VIOLET_TOOLCHAIN_DIR": tcRoot.path],
            bundleURL: nil,
            support: support,
            repo: stockRuntime,
            hasLocalCheckout: false,
            stockRuntime: stockRuntime,
            workspaceTemplate: nil
        ))
        let os = tc.osWorkspace

        try check(os.canModify, "osWorkspace.canModify is true with stockRuntime")
        try check(!os.isSeeded, "os-workspace is lazily unseeded initially")
        try check(os.components() == ["home", "settings"], "lists editable apps/open components before seeding")
        try check(os.sourceFiles(component: "home") == ["src/main.rs", "src/widgets.rs"], "lists .rs files with src/main.rs first")
        try check(try os.read(component: "home", file: "src/main.rs") == "// stock home\n", "reads stock content lazily")
        try check(!os.isSeeded, "reading alone does not copy os-workspace")

        // Write triggers lazy APFS clone + cargo-home clone without mutating stockRuntime.
        try os.write(component: "home", file: "src/main.rs", contents: "// edited home\n")
        try check(os.isSeeded, "write lazily seeds os-workspace")
        try check(fm.fileExists(atPath: os.root.appendingPathComponent("build/cargo-home/config.toml").path), "cargo-home cloned into os-workspace/build/cargo-home")
        try check(try os.read(component: "home", file: "src/main.rs") == "// edited home\n", "reads edited source from os-workspace")
        try check(try String(contentsOf: homeApp.appendingPathComponent("src/main.rs"), encoding: .utf8) == "// stock home\n",
                  "bundled stock source stays unmodified")

        // Traversal and non-.rs writes blocked.
        try checkThrows("blocks .. traversal in file path") {
            try os.write(component: "home", file: "../evil.rs", contents: "bad")
        }
        try checkThrows("blocks non-.rs files") {
            try os.write(component: "home", file: "Cargo.toml", contents: "bad")
        }
        try checkThrows("blocks invalid component name") {
            try os.write(component: "../home", file: "src/main.rs", contents: "bad")
        }

        // Reset restores stock content cleanly.
        try os.reset(component: "home")
        try check(try os.read(component: "home", file: "src/main.rs") == "// stock home\n", "reset restores stock source")

        // UserAppWorkspaceHelper createApp/read/write.
        let ws = tmp.appendingPathComponent("studio-ws", isDirectory: true)
        try fm.createDirectory(at: ws, withIntermediateDirectories: true)
        try Data("[workspace]\nmembers = [\"apps/*\"]\n".utf8).write(to: ws.appendingPathComponent("Cargo.toml"))
        let studio = tc.userAppStudio
        let created = try studio.createApp(name: "counter", title: "Counter", in: ws)
        try check(created.name == "counter" && created.title == "Counter", "created counter app from template")
        try check(UserAppWorkspaceHelper.apps(in: ws).map(\.name) == ["counter"], "lists created studio app")
        let toml = try String(contentsOf: created.folder.appendingPathComponent("Cargo.toml"), encoding: .utf8)
        try check(toml.contains("name = \"counter\""), "Cargo.toml package name rewritten")
        try studio.writeMain(created, contents: "fn main() { /* counter */ }\n")
        try check(try studio.readMain(created) == "fn main() { /* counter */ }\n", "studio readMain/writeMain round-trip")
        try checkThrows("rejects duplicate app name") {
            _ = try studio.createApp(name: "counter", title: "Dup", in: ws)
        }
        try checkThrows("rejects invalid app name") {
            _ = try studio.createApp(name: "Bad Name!", title: "Bad", in: ws)
        }
    }
}
